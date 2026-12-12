//! `haetty remote install HOST [--activate]` (stage R5, design/14 §14.8): copies this haetty's own release (its
//! version and commit, the signed manifest checked here with the update's keys) into `~/.local/opt/haetty/<version>-
//! <commit>/` of a host that has `ssh-host.HOST.daemon = yes`, and links `~/.local/bin/haetty` there when no haetty is
//! linked yet or with `--activate`. Only on the person's Enter; no sudo; no daemon is stopped; nothing outside
//! `~/.local/opt/haetty/` and that one link is touched. The ssh runs are the person's own ssh (`hosts::config_args`,
//! no `-o`); their command lines, the files' bytes and any password are never printed or logged.

use std::io::{BufRead, Write};
use std::process::{Command, Stdio};

use haetty_update::exact::{self, Exact};
use haetty_update::flow::Origin;
use haetty_update::layout::{self, Installed};
use haetty_update::manifest::plain_name;

use crate::config::SshHost;

/// The only asset target a remote install copies.
pub const TARGET: &str = "x86_64-linux";

/// What `uname -sm` said.
#[derive(Debug, PartialEq, Eq)]
pub enum Uname {
    LinuxX86,
    Windows,
    Other(String),
}

/// The first line of `uname -sm`'s output.
pub fn parse_uname(out: &str) -> Uname {
    let line = out.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut w = line.split_whitespace();
    let (sys, arch) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
    let lower = sys.to_ascii_lowercase();
    if ["mingw", "msys", "cygwin", "windows"].iter().any(|p| lower.starts_with(p)) {
        return Uname::Windows;
    }
    if sys == "Linux" && arch == "x86_64" && w.next().is_none() {
        return Uname::LinuxX86;
    }
    Uname::Other(line.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Why `host` is not installed to, when it is not.
pub fn refusal(host: &str, u: &Uname) -> Option<String> {
    match u {
        Uname::LinuxX86 => None,
        Uname::Windows => Some(format!("{host}: a Windows remote: not yet (PW)")),
        Uname::Other(s) if s.is_empty() => Some(format!("{host}: `uname -sm` printed nothing: nothing is installed")),
        Uname::Other(s) => Some(format!("{host}: {s}: only Linux x86_64 is installed")),
    }
}

/// `0.8.0-1a2b3c4d5e6f`, the remote's folder.
pub fn folder_name(e: &Exact) -> String {
    layout::version_name(&e.manifest.version.to_string(), &e.manifest.commit)
}

/// What will be done, shown before Enter.
pub fn plan_text(host: &str, e: &Exact, activate: bool) -> String {
    let name = folder_name(e);
    let files = e.asset.files.join(", ");
    let link = if activate {
        "~/.local/bin/haetty will point there (--activate)"
    } else {
        "~/.local/bin/haetty is set only if no haetty is there yet (--activate moves it)"
    };
    format!(
        "haetty remote install {host}\n  host:    {host} (Linux x86_64)\n  release: {name} (this haetty's own, signature checked here)\n  copies:  {files} ({} bytes, sha256 checked on {host})\n  into:    ~/.local/opt/haetty/{name}/\n  link:    {link}\n  No sudo; no daemon on {host} is stopped.\n",
        e.asset.size
    )
}

const OPT: &str = "$HOME/.local/opt/haetty";
const LINK: &str = "$HOME/.local/bin/haetty";

fn safe_word(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// The remote command that tells whether the final folder exists (exit 0).
pub fn cmd_exists(name: &str) -> String {
    format!("test -d \"{OPT}/{name}\"")
}

/// Makes an empty `NAME.part` (an earlier unfinished one is removed).
pub fn cmd_prepare(name: &str) -> String {
    format!(
        "p=\"{OPT}/{name}.part\"; mkdir -p \"{OPT}\" && {{ chmod -R u+w \"$p\" 2>/dev/null; rm -rf \"$p\"; }} && mkdir \"$p\""
    )
}

/// Stores standard input as one file of `NAME.part`.
pub fn cmd_put(name: &str, file: &str) -> String {
    format!("cat > \"{OPT}/{name}.part/{file}\"")
}

/// Makes the files executable.
pub fn cmd_executable(name: &str, files: &[String]) -> String {
    format!("cd \"{OPT}/{name}.part\" && chmod 755 -- {}", files.join(" "))
}

/// `sha256sum` of the files, where they are.
pub fn cmd_sums(name: &str, files: &[String]) -> String {
    format!("cd \"{OPT}/{name}.part\" && sha256sum -- {}", files.join(" "))
}

/// Read-only files and folder as `layout::put_version` leaves them, then the rename into place.
pub fn cmd_finish(name: &str, files: &[String]) -> String {
    format!(
        "d=\"{OPT}/{name}\"; p=\"$d.part\"; cd \"$p\" && chmod 555 -- {} INSTALLED && cd .. && chmod 555 \"$p\" && [ ! -e \"$d\" ] && mv \"$p\" \"$d\"",
        files.join(" ")
    )
}

/// Removes this run's own unfinished folder.
pub fn cmd_discard(name: &str) -> String {
    format!("p=\"{OPT}/{name}.part\"; chmod -R u+w \"$p\" 2>/dev/null; rm -rf \"$p\"")
}

/// The link step; prints `set`, `kept` or `notfile`.
pub fn cmd_link(name: &str, activate: bool) -> String {
    let t = format!("d=\"{OPT}/{name}\"; l=\"{LINK}\"");
    if activate {
        format!(
            "{t}; if [ -d \"$l\" ] && [ ! -L \"$l\" ]; then echo notfile; else mkdir -p \"$HOME/.local/bin\" && ln -sfn \"$d/haetty\" \"$l.new\" && mv -fT \"$l.new\" \"$l\" && echo set; fi"
        )
    } else {
        format!(
            "{t}; if [ -e \"$l\" ] || [ -L \"$l\" ]; then echo kept; else mkdir -p \"$HOME/.local/bin\" && ln -s \"$d/haetty\" \"$l\" && echo set; fi"
        )
    }
}

/// What the `INSTALLED` file of the remote folder says (the layout's own text).
pub fn installed_file(e: &Exact) -> String {
    let name = folder_name(e);
    layout::installed_text(&Installed {
        version: &name,
        reference: &format!("haetty-v{}", e.manifest.version),
        commit: &e.manifest.commit,
        source: "remote-install",
    })
}

/// `sha256sum`'s `hash  name` lines as (name, hash).
pub fn parse_sums(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| {
            let (h, f) = l.split_once(' ')?;
            Some((f.trim_start_matches(['*', ' ']).to_string(), h.to_string()))
        })
        .collect()
}

pub(crate) struct Answer {
    pub(crate) code: i32,
    pub(crate) out: String,
    pub(crate) err: String,
}

pub(crate) fn ssh(host: &str, cmd: &str, input: Option<&[u8]>) -> Result<Answer, String> {
    let mut c = Command::new("ssh");
    c.args(crate::hosts::config_args()).args(["-T", "--", host]).arg(cmd);
    crate::hosts::without_console_window(&mut c);
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| format!("{host}: ssh: {e}"))?;
    if let (Some(bytes), Some(mut si)) = (input, child.stdin.take()) {
        let _ = si.write_all(bytes);
    }
    let o = child.wait_with_output().map_err(|e| format!("{host}: ssh: {e}"))?;
    Ok(Answer {
        code: o.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&o.stdout).into_owned(),
        err: String::from_utf8_lossy(&o.stderr).into_owned(),
    })
}

fn failed(host: &str, what: &str, a: &Answer) -> String {
    let why: String = a.err.lines().next().unwrap_or("").chars().take(120).collect();
    let why = if why.is_empty() { String::new() } else { format!(": {why}") };
    format!("{host}: {what} failed (exit {}){why}", a.code)
}

fn step(host: &str, what: &str, cmd: &str, input: Option<&[u8]>) -> Result<Answer, String> {
    let a = ssh(host, cmd, input)?;
    if a.code == 0 {
        Ok(a)
    } else {
        Err(failed(host, what, &a))
    }
}

/// Whether the person's answer is a bare Enter (`bytes_read` 0 is the end of the input).
pub fn is_enter(line: &str, bytes_read: usize) -> bool {
    bytes_read > 0 && (line == "\n" || line == "\r\n")
}

fn copy(host: &str, e: &Exact, files: &[(String, Vec<u8>)], out: &mut dyn Write) -> Result<(), String> {
    let name = folder_name(e);
    let names: Vec<String> = files.iter().map(|(n, _)| n.clone()).collect();
    if !safe_word(&name) || !names.iter().all(|n| plain_name(n)) {
        return Err(format!("{host}: the release names a file that cannot be copied safely"));
    }
    match ssh(host, &cmd_exists(&name), None)? {
        a if a.code == 0 => {
            let _ = writeln!(out, "{host}: ~/.local/opt/haetty/{name}/ exists already: left alone");
            return Ok(());
        }
        a if a.code != 1 => return Err(failed(host, "the check of the folder", &a)),
        _ => {}
    }
    step(host, "making the folder", &cmd_prepare(&name), None)?;
    let res = (|| {
        for (n, bytes) in files {
            step(host, &format!("copying {n}"), &cmd_put(&name, n), Some(bytes))?;
        }
        step(host, "copying INSTALLED", &cmd_put(&name, "INSTALLED"), Some(installed_file(e).as_bytes()))?;
        step(host, "making the files executable", &cmd_executable(&name, &names), None)?;
        let sums = parse_sums(&step(host, "sha256sum", &cmd_sums(&name, &names), None)?.out);
        for (n, bytes) in files {
            let want = haetty_update::hash::sha256_hex(bytes);
            if !sums.iter().any(|(f, h)| f == n && *h == want) {
                return Err(format!("{host}: {n} does not match its sha256 after the copy"));
            }
        }
        step(host, "moving the folder into place", &cmd_finish(&name, &names), None)?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = ssh(host, &cmd_discard(&name), None);
        return Err(e);
    }
    let _ =
        writeln!(out, "{host}: copied {} files into ~/.local/opt/haetty/{name}/ (sha256 checked there)", files.len());
    Ok(())
}

fn link(host: &str, e: &Exact, activate: bool, out: &mut dyn Write) -> Result<(), String> {
    let name = folder_name(e);
    let a = step(host, "the link", &cmd_link(&name, activate), None)?;
    let msg = match a.out.trim() {
        "set" => format!("{host}: ~/.local/bin/haetty now points at {name}"),
        "kept" => format!(
            "{host}: ~/.local/bin/haetty is there already and stays; `haetty remote install {host} --activate` moves it to {name}"
        ),
        "notfile" => return Err(format!("{host}: ~/.local/bin/haetty is a folder: not touched")),
        other => {
            return Err(format!("{host}: the link step answered {:?}", other.chars().take(40).collect::<String>()))
        }
    };
    let _ = writeln!(out, "{msg}");
    Ok(())
}

/// The command: returns the exit code; every line goes to `out`.
pub fn run(
    host: &str,
    set: &SshHost,
    update_url: &str,
    activate: bool,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> i32 {
    let fail = |out: &mut dyn Write, code: i32, msg: String| {
        let _ = writeln!(out, "{msg}");
        code
    };
    if let Err(m) = crate::remote::bridge_command(host, set, false, false) {
        return fail(out, 2, m);
    }
    if crate::hosts::resolve(host).is_some_and(|r| r.remote_command) {
        return fail(out, 2, format!("{host}: its ssh config sets a RemoteCommand, so ssh cannot run commands there"));
    }
    let u = match ssh(host, "uname -sm", None) {
        Ok(a) if a.code == 0 => parse_uname(&a.out),
        Ok(a) => return fail(out, 1, failed(host, "uname -sm", &a)),
        Err(e) => return fail(out, 1, e),
    };
    if let Some(r) = refusal(host, &u) {
        return fail(out, 2, r);
    }
    let version = crate::updater::current();
    let origin = Origin::of(update_url);
    let https = haetty_update::net::Https::new(origin.hosts(), haetty_update::net::TIMEOUT);
    let keys = haetty_update::sign::trusted();
    let e = match exact::fetch(&https, &origin, &version, env!("HAETTY_BUILD_COMMIT"), TARGET, &keys) {
        Ok(e) => e,
        Err(m) => return fail(out, 1, format!("{host}: no release to install: {}", haetty_update::flow::loggable(&m))),
    };
    let _ = write!(out, "{}", plan_text(host, &e, activate));
    let _ = write!(out, "Enter installs; anything else cancels: ");
    let _ = out.flush();
    let mut line = String::new();
    let n = input.read_line(&mut line).unwrap_or(0);
    if !is_enter(&line, n) {
        return fail(out, 1, format!("\n{host}: cancelled; nothing was run on the host beyond `uname -sm`"));
    }
    let dir = haetty_update::flow::dir(&haetty_proto::paths::state_dir());
    let files = match exact::download(&https, &e, &dir, &mut |_, _| {}) {
        Ok(f) => f,
        Err(m) => {
            return fail(out, 1, format!("{host}: the release did not download: {}", haetty_update::flow::loggable(&m)))
        }
    };
    if !files.iter().any(|(n, _)| n == "haetty") {
        return fail(out, 1, format!("{host}: the release has no haetty file"));
    }
    if let Err(m) = copy(host, &e, &files, out).and_then(|_| link(host, &e, activate, out)) {
        return fail(out, 1, m);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_update::manifest::{Asset, Manifest};
    use haetty_update::version::Version;

    fn exact() -> Exact {
        let asset = Asset {
            target: TARGET.into(),
            file: "haetty-0.8.0-x86_64-linux.tar.gz".into(),
            size: 1234,
            sha256: "a".repeat(64),
            files: vec!["haetty".into(), "haetty-headless".into(), "LICENSE".into()],
        };
        let manifest = Manifest {
            version: Version::parse("0.8.0").unwrap(),
            commit: "1a2b3c4d5e6f0000000000000000000000000000".into(),
            built: String::new(),
            protocol: 27,
            min_update_from: Version::parse("0.0.0").unwrap(),
            assets: vec![asset.clone()],
            notes: String::new(),
            next_keys: vec![],
        };
        Exact { manifest, asset, base: "https://x/".into() }
    }

    #[test]
    fn uname_is_read_from_its_first_line() {
        assert_eq!(parse_uname("Linux x86_64\n"), Uname::LinuxX86);
        assert_eq!(parse_uname("\n  Linux   x86_64  \n"), Uname::LinuxX86);
        assert_eq!(parse_uname("Linux aarch64\n"), Uname::Other("Linux aarch64".into()));
        assert_eq!(parse_uname("Darwin arm64"), Uname::Other("Darwin arm64".into()));
        assert_eq!(parse_uname("Linux x86_64 extra"), Uname::Other("Linux x86_64 extra".into()));
        assert_eq!(parse_uname("MINGW64_NT-10.0-22631 x86_64"), Uname::Windows);
        assert_eq!(parse_uname("MSYS_NT-10.0 x86_64"), Uname::Windows);
        assert_eq!(parse_uname("CYGWIN_NT-10.0 x86_64"), Uname::Windows);
        assert_eq!(parse_uname("Windows_NT x86_64"), Uname::Windows);
        assert_eq!(parse_uname(""), Uname::Other(String::new()));
    }

    #[test]
    fn the_refusals_say_why() {
        assert_eq!(refusal("h", &Uname::LinuxX86), None);
        assert_eq!(refusal("h", &Uname::Windows).unwrap(), "h: a Windows remote: not yet (PW)");
        let a = refusal("h", &parse_uname("Linux aarch64")).unwrap();
        assert!(a.contains("aarch64") && a.contains("only Linux x86_64"), "{a}");
        assert!(refusal("h", &parse_uname("")).unwrap().contains("printed nothing"));
    }

    #[test]
    fn a_host_without_daemon_yes_is_refused_before_anything_runs() {
        let mut out = vec![];
        let code = run("hpc", &SshHost::default(), "", false, &mut std::io::empty(), &mut out);
        assert_eq!(code, 2);
        assert!(String::from_utf8(out).unwrap().contains("ssh-host.hpc.daemon = yes"));
    }

    #[test]
    fn the_plan_names_host_release_folder_and_link() {
        let p = plan_text("pauli", &exact(), false);
        for want in [
            "haetty remote install pauli",
            "Linux x86_64",
            "0.8.0-1a2b3c4d5e6f",
            "~/.local/opt/haetty/0.8.0-1a2b3c4d5e6f/",
            "haetty, haetty-headless, LICENSE",
            "only if no haetty is there yet",
            "No sudo",
        ] {
            assert!(p.contains(want), "{want}: {p}");
        }
        let a = plan_text("pauli", &exact(), true);
        assert!(a.contains("will point there (--activate)") && !a.contains("only if no haetty"), "{a}");
    }

    #[test]
    fn only_a_bare_enter_goes_on() {
        assert!(is_enter("\n", 1));
        assert!(is_enter("\r\n", 2));
        assert!(!is_enter("", 0));
        assert!(!is_enter("y\n", 2));
        assert!(!is_enter(" \n", 2));
        assert!(!is_enter("\n\n", 2));
    }

    #[test]
    fn the_remote_commands_touch_only_the_haetty_folder_and_its_link() {
        let n = "0.8.0-1a2b3c4d5e6f";
        let files = vec!["haetty".to_string(), "LICENSE".to_string()];
        let all = [
            cmd_exists(n),
            cmd_prepare(n),
            cmd_put(n, "haetty"),
            cmd_executable(n, &files),
            cmd_sums(n, &files),
            cmd_finish(n, &files),
            cmd_discard(n),
            cmd_link(n, false),
            cmd_link(n, true),
        ];
        for c in &all {
            assert!(!c.contains("sudo") && !c.contains("kill"), "{c}");
            assert!(c.contains(".local/opt/haetty/0.8.0-1a2b3c4d5e6f") || c.contains("$HOME/.local/bin"), "{c}");
        }
        assert!(cmd_link(n, false).contains("echo kept") && !cmd_link(n, false).contains("mv "));
        assert!(cmd_link(n, true).contains("mv -fT"));
        assert!(cmd_finish(n, &files).contains("[ ! -e \"$d\" ] && mv"));
    }

    #[test]
    fn the_installed_file_is_the_layouts() {
        let t = installed_file(&exact());
        assert!(t.starts_with("version=0.8.0-1a2b3c4d5e6f\nref=haetty-v0.8.0\ncommit=1a2b3c4d5e6f0000"), "{t}");
        assert!(t.contains("\nsource=remote-install\n") && t.contains("installed=20"), "{t}");
    }

    #[test]
    fn sha256sum_lines_are_read() {
        let s = parse_sums("abc123  haetty\ndef456 *LICENSE\n");
        assert_eq!(s, [("haetty".into(), "abc123".into()), ("LICENSE".into(), "def456".into())]);
    }

    #[test]
    fn a_folder_name_with_a_shell_word_is_not_safe() {
        assert!(safe_word("0.8.0-1a2b3c4d5e6f"));
        assert!(!safe_word("0.8.0; rm -rf ~"));
        assert!(!safe_word("-x"));
        assert!(!safe_word(""));
    }
}
