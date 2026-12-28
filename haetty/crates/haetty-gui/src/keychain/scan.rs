use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use super::store::HostKey;

pub const SSH: &str = "ssh.exe";
const KEYSCAN: &str = "ssh-keyscan.exe";
const ASK_FOR: &str = "10";
const LIMIT: Duration = Duration::from_secs(25);
const MAX_OUT: u64 = 64 * 1024;
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanError {
    NoProgram,
    NoAnswer,
    OnlyRsa,
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ScanError::NoProgram => "this machine has no system ssh-keyscan, so no host key can be asked for",
            ScanError::NoAnswer => {
                "the host gave no key: use a name or address this PC resolves by itself (a short name from ~/.ssh/config does not work), and check the port"
            }
            ScanError::OnlyRsa => "the host offers only an RSA key, and haetty binds ED25519 or ECDSA only",
        })
    }
}

#[cfg(windows)]
pub fn system_dir() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut buf = [0u16; 512];
    // SAFETY: a plain Win32 call that writes at most `buf.len()` characters into `buf`.
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32)
    } as usize;
    (n > 0 && n < buf.len()).then(|| PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])))
}

#[cfg(not(windows))]
pub fn system_dir() -> Option<PathBuf> {
    None
}

pub fn program(name: &str) -> Option<PathBuf> {
    let path = system_dir()?.join("OpenSSH").join(name);
    path.is_file().then_some(path)
}

pub fn environment(cmd: &mut Command) {
    cmd.env_clear();
    if let Some(sys) = system_dir() {
        if let Some(root) = sys.parent() {
            cmd.env("SystemRoot", root);
        }
        if let Some(drive) = sys.ancestors().last() {
            cmd.env("ProgramData", drive.join("ProgramData"));
        }
    }
    cmd.env("SSH_ASKPASS_REQUIRE", "never");
}

pub fn hidden(cmd: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd, windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    #[cfg(not(windows))]
    let _ = cmd;
}

pub fn known_name(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    }
}

pub fn b64(bytes: &[u8], pad: bool) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, b| (n << 8) | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else if pad {
                out.push('=');
            }
        }
    }
    out
}

fn unb64(text: &str) -> Option<Vec<u8>> {
    let body = text.trim_end_matches('=');
    if text.len() - body.len() > 2 || !text.len().is_multiple_of(4) || body.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() / 4 * 3 + 2);
    for chunk in body.as_bytes().chunks(4) {
        let mut n = 0u32;
        for c in chunk {
            n = (n << 6) | B64.iter().position(|b| b == c)? as u32;
        }
        n <<= 6 * (4 - chunk.len());
        out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
    }
    Some(out)
}

pub fn fingerprint(key: &HostKey) -> String {
    format!("SHA256:{}", b64(ring::digest::digest(&ring::digest::SHA256, key.blob()).as_ref(), false))
}

pub fn shown(host: &str, port: u16, key: &HostKey) -> String {
    let kind = if key.kind() == "ssh-ed25519" { "ED25519" } else { "ECDSA" };
    format!("{host} · port {port} · {kind} · {}", fingerprint(key))
}

fn arguments(host: &str, port: u16) -> Vec<String> {
    ["-T", ASK_FOR, "-t", "ed25519,ecdsa,rsa", "-p", &port.to_string(), "--", host].map(str::to_string).to_vec()
}

fn pick(out: &str, name: &str) -> Result<HostKey, ScanError> {
    let mut best: Option<HostKey> = None;
    let mut rsa = false;
    for line in out.lines() {
        let mut words = line.split_ascii_whitespace();
        let (Some(named), Some(kind), Some(text), None) = (words.next(), words.next(), words.next(), words.next())
        else {
            continue;
        };
        if named != name {
            continue;
        }
        if kind == "ssh-rsa" {
            rsa = true;
            continue;
        }
        let Some(key) = unb64(text).and_then(|blob| HostKey::new(kind, blob)) else { continue };
        if best.as_ref().is_none_or(|b| b.kind() != "ssh-ed25519" && key.kind() == "ssh-ed25519") {
            best = Some(key);
        }
    }
    best.ok_or(if rsa { ScanError::OnlyRsa } else { ScanError::NoAnswer })
}

fn asked(mut cmd: Command, name: &str) -> Result<HostKey, ScanError> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|_| ScanError::NoProgram)?;
    let (tx, rx) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = out.take(MAX_OUT).read_to_string(&mut text);
            let _ = tx.send(text);
        });
    }
    let text = rx.recv_timeout(LIMIT);
    let _ = child.kill();
    let _ = child.wait();
    pick(&text.unwrap_or_default(), name)
}

pub fn scan(host: &str, port: u16) -> Result<HostKey, ScanError> {
    let mut cmd = Command::new(program(KEYSCAN).ok_or(ScanError::NoProgram)?);
    cmd.args(arguments(host, port));
    environment(&mut cmd);
    hidden(&mut cmd);
    asked(cmd, &known_name(host, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(kind: &str, fill: u8) -> HostKey {
        let mut blob = (kind.len() as u32).to_be_bytes().to_vec();
        blob.extend_from_slice(kind.as_bytes());
        blob.extend_from_slice(&[0, 0, 0, 32]);
        blob.extend_from_slice(&[fill; 32]);
        HostKey::new(kind, blob).expect("a host key")
    }

    fn line(name: &str, key: &HostKey) -> String {
        format!("{name} {} {}\n", key.kind(), b64(key.blob(), true))
    }

    #[test]
    fn base64_is_the_standard_one_both_ways() {
        let pairs = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, coded) in pairs {
            assert_eq!(b64(plain.as_bytes(), true), coded);
            assert_eq!(b64(plain.as_bytes(), false), coded.trim_end_matches('='));
            assert_eq!(unb64(coded).as_deref(), Some(plain.as_bytes()), "{coded}");
        }
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(unb64(&b64(&all, true)), Some(all));
        for bad in ["Zg", "Zg=", "Z===", "Zm9v=", "Zm 9", "Zm9*", "=Zg="] {
            assert_eq!(unb64(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_fingerprint_is_the_one_ssh_keygen_prints() {
        let k = key("ssh-ed25519", 0x11);
        assert_eq!(b64(k.blob(), true), "AAAAC3NzaC1lZDI1NTE5AAAAIBERERERERERERERERERERERERERERERERERERERERER");
        assert_eq!(fingerprint(&k), "SHA256:SQfC+vTbLURn9cTkVxIS8fGQ3FKNAJWeB0o139+gV4M");
        assert_eq!(shown("testhost", 2222, &k), format!("testhost · port 2222 · ED25519 · {}", fingerprint(&k)));
        assert!(
            shown("testhost", 22, &key("ecdsa-sha2-nistp256", 1)).starts_with("testhost · port 22 · ECDSA · SHA256:")
        );
    }

    #[test]
    fn the_name_in_a_known_hosts_line_carries_the_port_only_when_it_is_not_22() {
        assert_eq!(known_name("testhost", 22), "testhost");
        assert_eq!(known_name("testhost", 2222), "[testhost]:2222");
        assert_eq!(known_name("fe80::1", 22), "fe80::1");
        assert_eq!(known_name("fe80::1", 2222), "[fe80::1]:2222");
    }

    #[test]
    fn ed25519_is_taken_before_ecdsa_and_rsa_alone_is_said_and_not_bound() {
        let (ed, ec) = (key("ssh-ed25519", 3), key("ecdsa-sha2-nistp256", 4));
        let rsa = "testhost ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAAAgQC7\n";
        for out in [
            [line("testhost", &ec), line("testhost", &ed)].concat(),
            [line("testhost", &ed), line("testhost", &ec)].concat(),
            [rsa.to_string(), line("testhost", &ed)].concat(),
        ] {
            assert_eq!(pick(&out, "testhost"), Ok(ed.clone()));
        }
        assert_eq!(pick(&[rsa.to_string(), line("testhost", &ec)].concat(), "testhost"), Ok(ec.clone()));
        assert_eq!(pick(rsa, "testhost"), Err(ScanError::OnlyRsa));
        assert_eq!(pick("", "testhost"), Err(ScanError::NoAnswer));
        assert_eq!(pick("# testhost:22 SSH-2.0-OpenSSH_9.6\n", "testhost"), Err(ScanError::NoAnswer));
        assert_eq!(pick(&line("otherhost", &ed), "testhost"), Err(ScanError::NoAnswer), "a line for another name");
        assert_eq!(pick(&line("testhost", &ed), "[testhost]:2222"), Err(ScanError::NoAnswer), "another port");
        assert_eq!(pick(&line("[testhost]:2222", &ed), "[testhost]:2222"), Ok(ed.clone()));
        let named_wrongly = format!("testhost ssh-ed25519 {}\n", b64(ec.blob(), true));
        assert_eq!(pick(&named_wrongly, "testhost"), Err(ScanError::NoAnswer), "the bytes name another kind");
        assert_eq!(pick("testhost ssh-ed25519 not*base64\n", "testhost"), Err(ScanError::NoAnswer));
        assert_eq!(
            pick(&format!("{} trailing\n", line("testhost", &ed).trim_end()), "testhost"),
            Err(ScanError::NoAnswer)
        );
    }

    #[test]
    fn the_scan_asks_for_three_kinds_with_its_own_time_limit_and_names_the_host_last() {
        assert_eq!(
            arguments("testhost", 2222),
            ["-T", "10", "-t", "ed25519,ecdsa,rsa", "-p", "2222", "--", "testhost"],
            "the options end before the host, so a host word is never read as one"
        );
    }

    fn bash() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            let launcher = haetty_testkit::fake::git_bash()?;
            let real = launcher.parent()?.parent()?.join("usr").join("bin").join("bash.exe");
            real.is_file().then_some(real)
        }
        #[cfg(not(windows))]
        {
            ["/bin/bash", "/usr/bin/bash"].iter().map(PathBuf::from).find(|p| p.is_file())
        }
    }

    const FAKE_KEYSCAN: &str = r##"PATH=/usr/bin:/bin
printf '%s\n' "$*" > "$FAKE_DIR/keyscan.args"
env > "$FAKE_DIR/keyscan.env"
cat "$FAKE_DIR/keyscan.out"
"##;

    #[test]
    fn a_fake_keyscan_s_answer_is_read_and_the_child_gets_a_built_environment() {
        let Some(bash) = bash() else { return };
        let d = haetty_testkit::run_dir("keychain-scan");
        let script = d.join("keyscan.sh");
        std::fs::write(&script, FAKE_KEYSCAN).expect("the fake");
        let ed = key("ssh-ed25519", 9);
        std::fs::write(d.join("keyscan.out"), line("[testhost]:2222", &ed)).expect("the answer");
        let mut cmd = Command::new(bash);
        cmd.arg(&script).args(arguments("testhost", 2222));
        environment(&mut cmd);
        cmd.env("FAKE_DIR", d.to_string_lossy().replace('\\', "/"));
        assert_eq!(asked(cmd, &known_name("testhost", 2222)), Ok(ed));
        let args = std::fs::read_to_string(d.join("keyscan.args")).expect("the arguments");
        assert_eq!(args.trim_end(), "-T 10 -t ed25519,ecdsa,rsa -p 2222 -- testhost");
        let env = std::fs::read_to_string(d.join("keyscan.env")).expect("the environment");
        assert!(env.lines().any(|l| l == "SSH_ASKPASS_REQUIRE=never"));
        for absent in ["SSH_ASKPASS=", "SSH_AUTH_SOCK=", "SSH_SK_PROVIDER=", "HAETTY_", "DISPLAY="] {
            assert!(!env.lines().any(|l| l.starts_with(absent)), "{absent} reached the child");
        }
        let mut gone = Command::new(d.join("no-such-program"));
        environment(&mut gone);
        assert_eq!(asked(gone, "testhost"), Err(ScanError::NoProgram));
        haetty_testkit::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn the_programs_come_from_the_system_folder_windows_names_and_from_no_variable() {
        let sys = system_dir().expect("the system directory");
        assert!(sys.is_absolute() && sys.join("kernel32.dll").is_file(), "{sys:?}");
        for name in [SSH, KEYSCAN] {
            if let Some(p) = program(name) {
                assert_eq!(p, sys.join("OpenSSH").join(name));
            }
        }
        assert_eq!(program("no-such-program.exe"), None);
        let code = include_str!("scan.rs");
        let shipped = code.split("#[cfg(test)]\nmod tests").next().expect("the shipped part");
        assert!(!shipped.contains("env::var") && !shipped.contains("env_os") && !shipped.contains("PATH"));
        let mut cmd = Command::new("x");
        environment(&mut cmd);
        let names: Vec<String> = cmd.get_envs().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["ProgramData", "SSH_ASKPASS_REQUIRE", "SystemRoot"]);
    }
}
