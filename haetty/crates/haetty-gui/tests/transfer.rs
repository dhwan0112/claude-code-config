mod common;

#[cfg(unix)]
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::{Command, Output, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use common::*;

#[cfg(unix)]
const LIMIT: Duration = Duration::from_secs(90);

#[cfg(unix)]
struct Sshd {
    child: std::process::Child,
    config: PathBuf,
}

#[cfg(unix)]
impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
fn sshd(dir: &Path) -> Option<Sshd> {
    let daemon = Path::new("/usr/sbin/sshd");
    if !daemon.exists() {
        eprintln!("SKIP: no /usr/sbin/sshd");
        return None;
    }
    for d in ["k", "rhome"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::set_permissions(dir.join("k"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    for k in ["host", "user"] {
        let st = Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", k, "-f"])
            .arg(dir.join("k").join(k))
            .status()
            .unwrap();
        assert!(st.success());
    }
    std::fs::copy(dir.join("k/user.pub"), dir.join("k/authorized_keys")).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let d = dir.display();
    std::fs::write(
        dir.join("sshd_config"),
        format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {d}/k/host\nPidFile {d}/sshd.pid\n\
             AuthorizedKeysFile {d}/k/authorized_keys\nStrictModes no\nUsePAM no\nPasswordAuthentication no\n\
             KbdInteractiveAuthentication no\nPubkeyAuthentication yes\nPrintMotd no\nPrintLastLog no\n\
             AllowTcpForwarding no\nAllowAgentForwarding no\nX11Forwarding no\n\
             Subsystem sftp internal-sftp -d {d}/rhome\n\
             SetEnv HOME={d}/rhome ZDOTDIR={d}/rhome SHELL=/bin/sh ENV= HAETTY_INSTANCE=dev\n"
        ),
    )
    .unwrap();
    let log = std::fs::File::create(dir.join("sshd.log")).unwrap();
    let child = Command::new(daemon)
        .args(["-D", "-e", "-f"])
        .arg(dir.join("sshd_config"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    while !std::fs::read_to_string(dir.join("sshd.log")).unwrap_or_default().contains("Server listening") {
        assert!(Instant::now() < end, "sshd: {}", std::fs::read_to_string(dir.join("sshd.log")).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(50));
    }
    let host_key = std::fs::read_to_string(dir.join("k/host.pub")).unwrap();
    let host_key: Vec<&str> = host_key.split_whitespace().take(2).collect();
    std::fs::write(dir.join("known_hosts"), format!("[127.0.0.1]:{port} {}\n", host_key.join(" "))).unwrap();
    let config = dir.join("ssh_config");
    std::fs::write(
        &config,
        format!(
            "Host test-t\n  HostName 127.0.0.1\n  Port {port}\nHost test-refused\n  HostName 127.0.0.1\n  Port {port}\n\
             User haetty-test-nobody\nHost *\n  IdentityFile {d}/k/user\n  IdentitiesOnly yes\n\
             UserKnownHostsFile {d}/known_hosts\n  GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking yes\n\
             ControlMaster no\n  ControlPath none\n"
        ),
    )
    .unwrap();
    Some(Sshd { child, config })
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
    c
}

#[cfg(unix)]
fn transfer(s: &Sshd, dir: &Path, path: &str, args: &[&str]) -> (i32, String, String) {
    let child = haetty(s, dir, path, args).spawn().unwrap();
    let Output { status, stdout, stderr } = haetty_testkit::output_within(child, LIMIT, "haetty transfer");
    let (out, err) = (String::from_utf8_lossy(&stdout).into_owned(), String::from_utf8_lossy(&stderr).into_owned());
    println!("haetty transfer {}: {:?}\n{out}{err}", args.join(" "), status.code());
    (status.code().unwrap_or(-1), out, err)
}

#[cfg(unix)]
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

#[cfg(unix)]
fn read(p: impl AsRef<Path>) -> String {
    std::fs::read_to_string(p.as_ref()).unwrap_or_else(|e| panic!("{}: {e}", p.as_ref().display()))
}

#[cfg(unix)]
fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[cfg(unix)]
fn sources(dir: &Path) -> PathBuf {
    let src = dir.join("src");
    std::fs::create_dir_all(src.join("folder/sub")).unwrap();
    std::fs::write(src.join("a.txt"), "a").unwrap();
    std::fs::write(src.join("c.txt"), "c").unwrap();
    std::fs::write(src.join("folder/sub/b.txt"), "b").unwrap();
    src
}

#[cfg(unix)]
fn send_get_keep_replace_create(tool: &str, path: &str) {
    let dir = haetty_testkit::run_dir(&format!("transfer-{tool}"));
    let Some(sshd) = sshd(&dir) else { return };
    let src = sources(&dir);
    let r = dir.join("remote");
    std::fs::create_dir_all(&r).unwrap();
    let (a, folder, c) = (src.join("a.txt"), src.join("folder"), src.join("c.txt"));

    let (code, out, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&folder), s(&r)]);
    assert_eq!(code, 0);
    assert!(out.contains(&format!("tool: {tool}")), "{out}");
    assert!(out.lines().last().unwrap().starts_with("sent "), "{out}");
    assert_eq!(read(r.join("a.txt")), "a");
    assert_eq!(read(r.join("folder/sub/b.txt")), "b");

    let (code, _, err) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&c), s(&r)]);
    assert_eq!(code, 3, "an existing name is never replaced unasked");
    assert!(err.contains("1 of 2 exist in test-t:") && err.contains(": a.txt (--replace"), "{err}");
    assert!(!r.join("c.txt").exists(), "nothing was copied");

    std::fs::write(&a, "new").unwrap();
    let (code, _, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&c), s(&r), "--keep"]);
    assert_eq!(code, 0);
    assert_eq!(read(r.join("a.txt")), "a", "--keep keeps it");
    assert_eq!(read(r.join("c.txt")), "c", "and copies the rest");
    let (code, _, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&r), "--replace"]);
    assert_eq!(code, 0);
    assert_eq!(read(r.join("a.txt")), "new", "--replace replaces it");
    assert_eq!(read(r.join("c.txt")), "c", "nothing else is touched");

    let deep = r.join("missing/deeper");
    let (code, _, err) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&deep)]);
    assert_eq!(code, 3);
    assert!(err.contains("does not exist (--create creates it)"), "{err}");
    assert!(!deep.exists());
    let (code, out, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&a), s(&deep), "--create"]);
    assert_eq!(code, 0);
    assert!(out.contains("created test-t:"), "{out}");
    assert_eq!(read(deep.join("a.txt")), "new");

    let g = dir.join("got");
    let (code, _, err) = transfer(&sshd, &dir, path, &["get", "test-t", s(&r.join("c.txt")), s(&g)]);
    assert_eq!(code, 3, "a missing local folder is asked for too: {err}");
    let (code, out, _) =
        transfer(&sshd, &dir, path, &["get", "test-t", s(&r.join("c.txt")), s(&r.join("folder")), s(&g), "--create"]);
    assert_eq!(code, 0);
    assert!(out.lines().last().unwrap().starts_with("got "), "{out}");
    assert!(!out.lines().last().unwrap().starts_with("got 0 B"), "the tool's progress was read: {out}");
    assert_eq!(read(g.join("c.txt")), "c");
    assert_eq!(read(g.join("folder/sub/b.txt")), "b");
    let (code, _, err) = transfer(&sshd, &dir, path, &["get", "test-t", s(&r.join("c.txt")), s(&g)]);
    assert_eq!(code, 3);
    assert!(err.contains("1 of 1 exist in") && err.contains("c.txt"), "{err}");
    let (code, _, err) = transfer(&sshd, &dir, path, &["get", "test-t", s(&r.join("nothing-here")), s(&g)]);
    assert_eq!(code, 1);
    assert!(err.contains("not on test-t:"), "{err}");

    let spaced = r.join("my runs");
    std::fs::create_dir_all(&spaced).unwrap();
    let (code, _, _) = transfer(&sshd, &dir, path, &["send", "test-t", s(&c), s(&spaced)]);
    assert_eq!(code, 0, "a remote folder with a space");
    assert_eq!(read(spaced.join("c.txt")), "c");
    let (code, _, _) =
        transfer(&sshd, &dir, path, &["get", "test-t", s(&spaced.join("c.txt")), s(&dir.join("got2")), "--create"]);
    assert_eq!(code, 0);
    assert_eq!(read(dir.join("got2/c.txt")), "c");

    std::fs::write(&a, "asked").unwrap();
    let d = src.join("d.txt");
    std::fs::write(&d, "d").unwrap();
    let (code, _, err) = transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&a), s(&r)], "\n");
    assert_eq!(code, 3, "Enter stops: {err}");
    assert_eq!(read(r.join("a.txt")), "new");
    let (code, out, _) =
        transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&a), s(&d), s(&r)], "n\n");
    assert_eq!(code, 0);
    assert!(out.contains("1 of 2 exist in") && out.lines().last().unwrap() == "sent", "{out}");
    assert_eq!(read(r.join("a.txt")), "new", "n keeps it");
    assert_eq!(read(r.join("d.txt")), "d", "and copies the rest");
    let (code, _, _) = transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&a), s(&r)], "y\n");
    assert_eq!(code, 0);
    assert_eq!(read(r.join("a.txt")), "asked", "y replaces it");
    let fresh = r.join("asked-for");
    let (code, out, _) = transfer_answering(&sshd, &dir, path, &["send", "--ask", "test-t", s(&a), s(&fresh)], "y\n");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("does not exist: create it?") && out.contains("created test-t:"), "{out}");
    assert_eq!(read(fresh.join("a.txt")), "asked");
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn rsync_sends_and_gets_files_and_folders_and_asks_before_replacing() {
    if !Path::new("/usr/bin/rsync").exists()
        && !std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|d| d.join("rsync").is_file())
    {
        eprintln!("SKIP: no rsync on this machine");
        return;
    }
    send_get_keep_replace_create("rsync", &std::env::var("PATH").unwrap_or_default());
}

#[cfg(unix)]
#[test]
fn scp_alone_sends_and_gets_files_and_folders_and_asks_before_replacing() {
    let dir = haetty_testkit::run_dir("transfer-scp-path");
    let path = without_rsync(&dir);
    send_get_keep_replace_create("scp", &path);
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_refused_login_ends_at_once_with_a_clear_line() {
    let dir = haetty_testkit::run_dir("transfer-refused");
    let Some(sshd) = sshd(&dir) else { return };
    let src = sources(&dir);
    let t0 = Instant::now();
    let (code, _, err) = transfer(
        &sshd,
        &dir,
        &std::env::var("PATH").unwrap_or_default(),
        &["send", "test-refused", s(&src.join("a.txt")), "/tmp"],
    );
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
    if std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).all(|d| !d.join("rsync").is_file()) {
        eprintln!("SKIP: no rsync on this machine");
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
fn transfers_through_a_test_sshd_are_checked_on_unix() {
    println!("SKIP: the test sshd of tests/transfer.rs is /usr/sbin/sshd; Windows runs the unit tests of transfer*.rs");
}
