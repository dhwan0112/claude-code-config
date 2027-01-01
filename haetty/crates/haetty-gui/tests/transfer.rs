mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::*;

const LIMIT: Duration = Duration::from_secs(90);

struct Sshd {
    child: std::process::Child,
    config: PathBuf,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
fn programs() -> Option<(PathBuf, PathBuf)> {
    let daemon = Path::new("/usr/sbin/sshd");
    daemon.exists().then(|| (daemon.to_path_buf(), "ssh-keygen".into()))
}

#[cfg(windows)]
fn programs() -> Option<(PathBuf, PathBuf)> {
    let git = haetty_testkit::fake::git_bash()?.parent()?.parent()?.join(r"usr\bin");
    let (daemon, keygen) = (git.join("sshd.exe"), git.join("ssh-keygen.exe"));
    (daemon.is_file() && keygen.is_file()).then_some((daemon, keygen))
}

#[cfg(unix)]
fn there(p: &Path) -> String {
    p.to_str().unwrap().to_string()
}

#[cfg(windows)]
fn there(p: &Path) -> String {
    let t = p.to_str().unwrap().replace('\\', "/");
    let (drive, rest) = t.split_once(':').expect("a path with a drive letter");
    format!("/{}{rest}", drive.to_ascii_lowercase())
}

#[cfg(unix)]
fn only_mine(_: &Path) {}

#[cfg(windows)]
fn only_mine(key: &Path) {
    let system = system32();
    let who = Command::new(system.join("whoami.exe")).args(["/user", "/fo", "csv", "/nh"]).output().unwrap();
    let who = String::from_utf8_lossy(&who.stdout).into_owned();
    let sid = who.trim().rsplit(',').next().unwrap().trim_matches('"').to_string();
    assert!(sid.starts_with("S-1-"), "whoami gave no SID");
    let out = Command::new(system.join("icacls.exe"))
        .arg(haetty_testkit::check(key))
        .args(["/inheritance:r", "/grant:r", &format!("*{sid}:(F)")])
        .output()
        .unwrap();
    assert!(out.status.success(), "icacls: {}", String::from_utf8_lossy(&out.stderr));
}

#[cfg(windows)]
fn system32() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").expect("SystemRoot")).join("System32")
}

#[cfg(unix)]
fn contained<'a>(c: &'a mut Command, _: &Path) -> &'a mut Command {
    c
}

#[cfg(windows)]
fn contained<'a>(c: &'a mut Command, dir: &Path) -> &'a mut Command {
    let system = system32();
    let root = system.parent().unwrap().to_path_buf();
    let git = programs().unwrap().0.parent().unwrap().to_path_buf();
    let home = dir.join("rhome");
    let path = std::env::join_paths([git, system.clone(), root.clone()]).unwrap();
    c.env_clear()
        .env("SystemRoot", &root)
        .env("windir", &root)
        .env("ComSpec", system.join("cmd.exe"))
        .env("PATH", path)
        .env("HAETTY_INSTANCE", "dev");
    for k in ["HOME", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "TEMP", "TMP", "ProgramFiles"] {
        c.env(k, &home);
    }
    std::os::windows::process::CommandExt::creation_flags(c, CREATE_NO_WINDOW)
}

#[cfg(unix)]
fn server_lines(d: &str) -> String {
    format!("UsePAM no\nSetEnv HOME={d}/rhome ZDOTDIR={d}/rhome SHELL=/bin/sh ENV= HAETTY_INSTANCE=dev\n")
}

#[cfg(windows)]
fn server_lines(_: &str) -> String {
    "AddressFamily inet\nPermitUserRC no\nPermitUserEnvironment no\nSetEnv SHELL=/usr/bin/bash HAETTY_INSTANCE=dev\n"
        .into()
}

#[cfg(unix)]
fn login_name(_: &Path) -> String {
    String::new()
}

#[cfg(windows)]
fn login_name(dir: &Path) -> String {
    let id = programs().unwrap().0.with_file_name("id.exe");
    let out = contained(&mut Command::new(id), dir).arg("-un").output().unwrap();
    let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(!name.is_empty(), "id -un gave no name");
    format!("  User {name}\n")
}

fn sshd(dir: &Path) -> Option<Sshd> {
    let Some((daemon, keygen)) = programs() else {
        eprintln!("SKIP: no sshd (/usr/sbin/sshd, on Windows the one of Git for Windows)");
        return None;
    };
    for d in ["k", "rhome"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    #[cfg(unix)]
    std::fs::set_permissions(dir.join("k"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    for k in ["host", "user"] {
        let key = dir.join("k").join(k);
        let st = contained(&mut Command::new(&keygen), dir)
            .args(["-q", "-t", "ed25519", "-N", "", "-C", k, "-f"])
            .arg(there(&key))
            .status()
            .unwrap();
        assert!(st.success());
        only_mine(&key);
    }
    std::fs::copy(dir.join("k/user.pub"), dir.join("k/authorized_keys")).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let d = there(dir);
    std::fs::write(
        dir.join("sshd_config"),
        format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/k/host\nPidFile {d}/sshd.pid\n\
             AuthorizedKeysFile {d}/k/authorized_keys\nStrictModes no\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nPubkeyAuthentication yes\nPrintMotd no\nPrintLastLog no\n\
             AllowTcpForwarding no\nAllowAgentForwarding no\nX11Forwarding no\n\
             Subsystem sftp internal-sftp -d {d}/rhome\n{}",
            server_lines(&d)
        ),
    )
    .unwrap();
    let log = std::fs::File::create(dir.join("sshd.log")).unwrap();
    let child = contained(&mut Command::new(daemon), dir)
        .args(["-D", "-e", "-f"])
        .arg(there(&dir.join("sshd_config")))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    let config = dir.join("ssh_config");
    let sshd = Sshd { child, config };
    let end = Instant::now() + Duration::from_secs(30);
    while !std::fs::read_to_string(dir.join("sshd.log")).unwrap_or_default().contains("Server listening") {
        assert!(Instant::now() < end, "sshd: {}", std::fs::read_to_string(dir.join("sshd.log")).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(50));
    }
    let host_key = std::fs::read_to_string(dir.join("k/host.pub")).unwrap();
    let host_key: Vec<&str> = host_key.split_whitespace().take(2).collect();
    std::fs::write(dir.join("known_hosts"), format!("[127.0.0.1]:{port} {}\n", host_key.join(" "))).unwrap();
    std::fs::write(dir.join("known_hosts_global"), "").unwrap();
    let here = dir.to_str().unwrap().replace('\\', "/");
    std::fs::write(
        &sshd.config,
        format!(
            "Host test-t\n  HostName 127.0.0.1\n  Port {port}\n{}Host test-refused\n  HostName 127.0.0.1\n  Port {port}\n\
             \x20 User haetty-test-nobody\nHost *\n  IdentityFile {here}/k/user\n  IdentitiesOnly yes\n  IdentityAgent none\n\
             \x20 UserKnownHostsFile {here}/known_hosts\n  GlobalKnownHostsFile {here}/known_hosts_global\n\
             \x20 StrictHostKeyChecking yes\n  ControlMaster no\n  ControlPath none\n",
            login_name(dir)
        ),
    )
    .unwrap();
    #[cfg(windows)]
    uses_only(&sshd.config, dir);
    Some(sshd)
}

#[cfg(windows)]
fn uses_only(config: &Path, dir: &Path) {
    let dir = dir.to_str().unwrap().replace('\\', "/").to_lowercase();
    for host in ["test-t", "test-refused"] {
        let out = Command::new(system32().join(r"OpenSSH\ssh.exe"))
            .arg("-F")
            .arg(config)
            .args(["-G", host])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).replace('\\', "/").to_lowercase();
        let of = |k: &str| -> Vec<String> {
            text.lines()
                .filter_map(|l| l.split_once(' '))
                .filter(|(w, _)| *w == k)
                .flat_map(|(_, v)| v.split_whitespace().map(String::from))
                .collect()
        };
        for k in ["identityfile", "userknownhostsfile", "globalknownhostsfile"] {
            let files = of(k);
            assert!(
                !files.is_empty() && files.iter().all(|f| f.starts_with(&dir)),
                "refusing: ssh would use {k} {files:?}"
            );
        }
        assert_eq!((of("hostname"), of("identityagent")), (vec!["127.0.0.1".into()], vec!["none".into()]));
    }
}

#[cfg(unix)]
fn found(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("no {name} on PATH"))
}

#[cfg(unix)]
fn without_rsync(dir: &Path) -> String {
    let bin = dir.join("bin-scp");
    std::fs::create_dir_all(&bin).unwrap();
    for p in ["ssh", "scp"] {
        std::os::unix::fs::symlink(found(p), bin.join(p)).unwrap();
    }
    bin.display().to_string()
}

#[cfg(unix)]
fn rsync_on_path() -> bool {
    let out = Command::new("rsync").arg("--version").stdin(Stdio::null()).output();
    out.is_ok_and(|o| cfg!(not(target_os = "macos")) || o.stdout.starts_with(b"rsync "))
}

#[cfg(unix)]
fn tools_path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

#[cfg(windows)]
fn tools_path() -> String {
    system32().join("OpenSSH").display().to_string()
}

#[cfg(windows)]
fn without_rsync(_: &Path) -> String {
    let path = tools_path();
    assert!(!Path::new(&path).join("rsync.exe").exists());
    path
}

fn haetty(s: &Sshd, dir: &Path, path: &str, args: &[&str]) -> Command {
    let mut c = Command::new(bin());
    c.arg("transfer")
        .args(args)
        .env("HAETTY_SSH_CONFIG", &s.config)
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_CONFIG_DIR", dir.join("cfg"))
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("PATH", path)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    haetty_testkit::isolated(&mut c, dir);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    c
}

fn transfer(s: &Sshd, dir: &Path, path: &str, args: &[&str]) -> (i32, String, String) {
    let child = haetty(s, dir, path, args).spawn().unwrap();
    let Output { status, stdout, stderr } = haetty_testkit::output_within(child, LIMIT, "haetty transfer");
    let (out, err) = (String::from_utf8_lossy(&stdout).into_owned(), String::from_utf8_lossy(&stderr).into_owned());
    println!("haetty transfer {}: {:?}\n{out}{err}", args.join(" "), status.code());
    (status.code().unwrap_or(-1), out, err)
}

fn transfer_answering(s: &Sshd, dir: &Path, path: &str, args: &[&str], answers: &str) -> (i32, String, String) {
    let mut c = haetty(s, dir, path, args);
    c.stdin(Stdio::piped());
    let mut child = c.spawn().unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), answers.as_bytes()).unwrap();
    drop(child.stdin.take());
    let Output { status, stdout, stderr } = haetty_testkit::output_within(child, LIMIT, "haetty transfer --ask");
    let (out, err) = (String::from_utf8_lossy(&stdout).into_owned(), String::from_utf8_lossy(&stderr).into_owned());
    println!("haetty transfer {} <<< {answers:?}: {:?}\n{out}{err}", args.join(" "), status.code());
    (status.code().unwrap_or(-1), out, err)
}

fn read(p: impl AsRef<Path>) -> String {
    std::fs::read_to_string(p.as_ref()).unwrap_or_else(|e| panic!("{}: {e}", p.as_ref().display()))
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn sources(dir: &Path) -> PathBuf {
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("folder/sub")).unwrap();
    std::fs::write(src.join("a.txt"), "a").unwrap();
    std::fs::write(src.join("c.txt"), "c").unwrap();
    std::fs::write(src.join("folder/sub/b.txt"), "b").unwrap();
    src
}

fn send_get_keep_replace_create(tool: &str, path: &str) {
    let dir = haetty_testkit::run_dir(&format!("transfer-{tool}"));
    let Some(sshd) = sshd(&dir) else { return };
    let src = sources(&dir);
    let r = dir.join("remote");
    std::fs::create_dir_all(&r).unwrap();
    let (a, folder, c) = (src.join("a.txt"), src.join("folder"), src.join("c.txt"));

    let (code, out, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&folder), &there(&r)]);
    assert_eq!(code, 0);
    assert!(out.contains(&format!("tool: {tool}")), "{out}");
    assert!(out.lines().last().unwrap().starts_with("sent "), "{out}");
    assert_eq!(read(r.join("a.txt")), "a");
    assert_eq!(read(r.join("folder/sub/b.txt")), "b");

    let (code, _, err) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&c), &there(&r)]);
    assert_eq!(code, 3, "an existing name is never replaced unasked");
    assert!(err.contains("1 of 2 exist in test-t:") && err.contains(": a.txt (--replace"), "{err}");
    assert!(!r.join("c.txt").exists(), "nothing was copied");

    std::fs::write(&a, "new").unwrap();
    let (code, _, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&c), &there(&r), "--keep"]);
    assert_eq!(code, 0);
    assert_eq!(read(r.join("a.txt")), "a", "--keep keeps it");
    assert_eq!(read(r.join("c.txt")), "c", "and copies the rest");
    let (code, _, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), &there(&r), "--replace"]);
    assert_eq!(code, 0);
    assert_eq!(read(r.join("a.txt")), "new", "--replace replaces it");
    assert_eq!(read(r.join("c.txt")), "c", "nothing else is touched");

    let deep = r.join("missing/deeper");
    let (code, _, err) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), &there(&deep)]);
    assert_eq!(code, 3);
    assert!(err.contains("does not exist (--create creates it)"), "{err}");
    assert!(!deep.exists());
    let (code, out, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), &there(&deep), "--create"]);
    assert_eq!(code, 0);
    assert!(out.contains("created test-t:"), "{out}");
    assert_eq!(read(deep.join("a.txt")), "new");

    let g = dir.join("got");
    let (code, _, err) = transfer(&sshd, &dir, path, &["get", "test-t", &there(&r.join("c.txt")), s(&g)]);
    assert_eq!(code, 3, "a missing local folder is asked for too: {err}");
    let (code, out, _) = transfer(
        &sshd,
        &dir,
        path,
        &["get", "test-t", &there(&r.join("c.txt")), &there(&r.join("folder")), s(&g), "--create"],
    );
    assert_eq!(code, 0);
    assert!(out.lines().last().unwrap().starts_with("got "), "{out}");
    assert!(!out.lines().last().unwrap().starts_with("got 0 B"), "the tool's progress was read: {out}");
    assert_eq!(read(g.join("c.txt")), "c");
    assert_eq!(read(g.join("folder/sub/b.txt")), "b");
    let (code, _, err) = transfer(&sshd, &dir, path, &["get", "test-t", &there(&r.join("c.txt")), s(&g)]);
    assert_eq!(code, 3);
    assert!(err.contains("1 of 1 exist in") && err.contains("c.txt"), "{err}");
    let (code, _, err) = transfer(&sshd, &dir, path, &["get", "test-t", &there(&r.join("nothing-here")), s(&g)]);
    assert_eq!(code, 1);
    assert!(err.contains("not on test-t:"), "{err}");

    let spaced = r.join("my runs");
    std::fs::create_dir_all(&spaced).unwrap();
    let (code, _, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&c), &there(&spaced)]);
    assert_eq!(code, 0, "a remote folder with a space");
    assert_eq!(read(spaced.join("c.txt")), "c");
    let (code, _, _) = transfer(
        &sshd,
        &dir,
        path,
        &["get", "test-t", &there(&spaced.join("c.txt")), s(&dir.join("got2")), "--create"],
    );
    assert_eq!(code, 0);
    assert_eq!(read(dir.join("got2/c.txt")), "c");

    std::fs::write(&a, "asked").unwrap();
    let d = src.join("d.txt");
    std::fs::write(&d, "d").unwrap();
    let (code, _, err) = transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&a), &there(&r)], "\n");
    assert_eq!(code, 3, "Enter stops: {err}");
    assert_eq!(read(r.join("a.txt")), "new");
    let (code, out, _) =
        transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&a), s(&d), &there(&r)], "n\n");
    assert_eq!(code, 0);
    assert!(out.contains("1 of 2 exist in") && out.lines().last().unwrap() == "sent", "{out}");
    assert_eq!(read(r.join("a.txt")), "new", "n keeps it");
    assert_eq!(read(r.join("d.txt")), "d", "and copies the rest");
    let (code, _, _) = transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&a), &there(&r)], "y\n");
    assert_eq!(code, 0);
    assert_eq!(read(r.join("a.txt")), "asked", "y replaces it");
    let fresh = r.join("asked-for");
    let (code, out, _) =
        transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&a), &there(&fresh)], "y\n");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("does not exist: create it?") && out.contains("created test-t:"), "{out}");
    assert_eq!(read(fresh.join("a.txt")), "asked");

    std::fs::write(folder.join("sub/b.txt"), "b, changed").unwrap();
    std::fs::write(folder.join("new.txt"), "new").unwrap();
    let (code, out, _) =
        transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&folder), &there(&r)], "y\n");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("1 of 1 exist in") && out.contains("folder/"), "{out}");
    if tool == "rsync" {
        assert!(out.contains("(y replaces 1 file)"), "the dry run counts the changed file, not the new one: {out}");
    } else {
        assert!(!out.contains("y replaces"), "scp has no dry run: {out}");
    }
    assert_eq!(read(r.join("folder/sub/b.txt")), "b, changed");
    assert_eq!(read(r.join("folder/new.txt")), "new");
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn rsync_sends_and_gets_files_and_folders_and_asks_before_replacing() {
    if !rsync_on_path() {
        eprintln!("SKIP: no rsync haetty uses on this machine");
        return;
    }
    send_get_keep_replace_create("rsync", &std::env::var("PATH").unwrap_or_default());
}

#[test]
fn scp_alone_sends_and_gets_files_and_folders_and_asks_before_replacing() {
    let dir = haetty_testkit::run_dir("transfer-scp-path");
    let path = without_rsync(&dir);
    send_get_keep_replace_create("scp", &path);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_refused_login_ends_at_once_with_a_clear_line() {
    let dir = haetty_testkit::run_dir("transfer-refused");
    let Some(sshd) = sshd(&dir) else { return };
    let src = sources(&dir);
    let t0 = Instant::now();
    let (code, _, err) = transfer(&sshd, &dir, &tools_path(), &["send", "test-refused", s(&src.join("a.txt")), "/tmp"]);
    assert_eq!(code, 1);
    assert!(err.contains("failed: the login was refused"), "{err}");
    assert!(t0.elapsed() < Duration::from_secs(30), "BatchMode: no question waits: {:?}", t0.elapsed());
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn sigterm_ends_a_large_transfer_and_its_children_within_ten_seconds() {
    let dir = haetty_testkit::run_dir("transfer-cancel");
    let Some(sshd) = sshd(&dir) else { return };
    if !rsync_on_path() {
        eprintln!("SKIP: no rsync haetty uses on this machine");
        return;
    }
    let big = dir.join("big.bin");
    std::fs::File::create(&big).unwrap().set_len(200 << 20).unwrap();
    let r = dir.join("remote");
    std::fs::create_dir_all(&r).unwrap();
    let wrapped = dir.join("slow");
    std::fs::create_dir_all(&wrapped).unwrap();
    let pids = dir.join("pids");
    haetty_testkit::executable_script(
        wrapped.join("ssh"),
        format!(
            "#!/bin/sh\ncase \"$*\" in *\"rsync --server\"*) echo \"$PPID $$\" > {}; exec sleep 60 ;; esac\nexec {} \"$@\"\n",
            pids.display(),
            found("ssh").display()
        ),
    );
    let path = format!("{}:{}", wrapped.display(), std::env::var("PATH").unwrap_or_default());
    let mut child = haetty(&sshd, &dir, &path, &["send", "test-t", s(&big), s(&r)]).spawn().unwrap();
    let cli = child.id();
    let listed: Vec<u32> = haetty_testkit::wait_for("rsync started its ssh", Duration::from_secs(60), || {
        let t = std::fs::read_to_string(&pids).ok()?;
        let v: Vec<u32> = t.split_whitespace().filter_map(|p| p.parse().ok()).collect();
        (v.len() == 2).then_some(v)
    });
    assert!(listed.iter().all(|p| alive(*p)), "{listed:?}");
    assert!(children(cli).contains(&listed[0]), "rsync is the CLI's child");
    let t0 = Instant::now();
    assert!(Command::new("kill").args(["-s", "TERM", &cli.to_string()]).status().unwrap().success());
    let code = ended(&mut child, Duration::from_secs(10));
    assert_eq!(code, Some(143), "ended within 10 s after {:?}", t0.elapsed());
    let mut err = String::new();
    std::io::Read::read_to_string(child.stderr.as_mut().unwrap(), &mut err).unwrap();
    assert!(err.contains("cancelled"), "{err}");
    haetty_testkit::wait_until("rsync and its ssh ended", Duration::from_secs(5), || listed.iter().all(|p| !alive(*p)));
    assert!(!r.join("big.bin").exists(), "nothing arrived");
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn sigterm_during_the_check_ends_its_ssh_and_exits_as_cancelled() {
    let dir = haetty_testkit::run_dir("transfer-cancel-check");
    let Some(sshd) = sshd(&dir) else { return };
    let src = sources(&dir);
    let wrapped = dir.join("slow");
    std::fs::create_dir_all(&wrapped).unwrap();
    let pids = dir.join("pids");
    haetty_testkit::executable_script(
        wrapped.join("ssh"),
        format!(
            "#!/bin/sh\ncase \"$*\" in *\"echo end\"*) echo $$ > {}; exec sleep 60 ;; esac\nexec {} \"$@\"\n",
            pids.display(),
            found("ssh").display()
        ),
    );
    let path = format!("{}:{}", wrapped.display(), std::env::var("PATH").unwrap_or_default());
    let mut child = haetty(&sshd, &dir, &path, &["send", "test-t", s(&src.join("a.txt")), s(&dir)]).spawn().unwrap();
    let check: u32 = haetty_testkit::wait_for("the check's ssh started", Duration::from_secs(30), || {
        std::fs::read_to_string(&pids).ok()?.trim().parse().ok()
    });
    let t0 = Instant::now();
    assert!(Command::new("kill").args(["-s", "TERM", &child.id().to_string()]).status().unwrap().success());
    let code = ended(&mut child, Duration::from_secs(5));
    assert_eq!(code, Some(143), "cancelled within 5 s, not after the check's 32 s: {:?}", t0.elapsed());
    haetty_testkit::wait_until("the check's ssh ended", Duration::from_secs(5), || !alive(check));
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn an_rsync_on_a_windows_path_is_not_used() {
    let dir = haetty_testkit::run_dir("transfer-rsync-here");
    let Some(sshd) = sshd(&dir) else { return };
    let (src, r, fake) = (sources(&dir), dir.join("remote"), dir.join("bin-rsync"));
    for d in [&r, &fake] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(
        fake.join("rsync.exe"),
        haetty_testkit::fake::printing_exe("rsync  version 3.2.7  protocol version 31"),
    )
    .unwrap();
    let path = format!("{};{}", fake.display(), tools_path());
    for (tool, name) in [("auto", "a.txt"), ("rsync", "c.txt")] {
        let (code, out, _) =
            transfer(&sshd, &dir, &path, &["send", "test-t", s(&src.join(name)), &there(&r), "--tool", tool]);
        assert_eq!(code, 0);
        assert!(out.contains("tool: scp"), "{out}");
        assert!(r.join(name).is_file());
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(windows)]
fn large(dir: &Path, mib: u64) -> PathBuf {
    let big = dir.join("big");
    std::fs::create_dir_all(big.join("sub")).unwrap();
    for f in ["one.bin", "sub/two.bin"] {
        std::fs::File::create(big.join(f)).unwrap().set_len((mib / 2) << 20).unwrap();
    }
    big
}

#[cfg(windows)]
#[test]
fn the_meter_of_a_large_folder_moves_through_conpty() {
    let dir = haetty_testkit::run_dir("transfer-meter");
    let Some(sshd) = sshd(&dir) else { return };
    let (big, r) = (large(&dir, 600), dir.join("remote"));
    std::fs::create_dir_all(&r).unwrap();
    let (code, out, _) = transfer(&sshd, &dir, &tools_path(), &["send", "test-t", s(&big), &there(&r)]);
    assert_eq!(code, 0);
    let rows: Vec<(u32, &str)> = out
        .lines()
        .filter(|l| l.contains(" of 600 MB") && l.contains("B/s"))
        .filter_map(|l| Some((l.split_once('%')?.0.parse().ok()?, l)))
        .collect();
    assert!(rows.windows(2).all(|w| w[0].0 <= w[1].0), "the percentage never goes back: {out}");
    let between = rows.iter().filter(|(pct, l)| (1..100).contains(pct) && !l.contains("  0 B/s"));
    assert!(between.count() >= 1, "a percentage, bytes and a speed on the way: {out}");
    assert_eq!(rows.last().map(|r| r.0), Some(100), "{out}");
    assert!(out.lines().last().unwrap().starts_with("sent 600 MB"), "{out}");
    for f in ["one.bin", "sub/two.bin"] {
        assert_eq!(std::fs::metadata(r.join("big").join(f)).unwrap().len(), 300 << 20, "{f}");
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn ending_haetty_transfer_ends_scp_and_its_ssh() {
    let dir = haetty_testkit::run_dir("transfer-end");
    let Some(sshd) = sshd(&dir) else { return };
    let (big, r) = (large(&dir, 2048), dir.join("remote"));
    std::fs::create_dir_all(&r).unwrap();
    let mut child = haetty(&sshd, &dir, &tools_path(), &["send", "test-t", s(&big), &there(&r)]).spawn().unwrap();
    let tree = haetty_testkit::wait_for("scp and its ssh run", Duration::from_secs(60), || {
        let t = below(child.id(), &processes());
        let has = |n: &str| t.iter().any(|p| p.name.eq_ignore_ascii_case(n));
        (has("scp.exe") && has("ssh.exe")).then_some(t)
    });
    println!("{tree:?}");
    child.kill().unwrap();
    child.wait().unwrap();
    haetty_testkit::wait_until("the whole tree ended", Duration::from_secs(10), || {
        let now = processes();
        tree.iter().all(|p| !now.contains(p))
    });
    haetty_testkit::remove_dir_all(&dir);
}
