//! `haetty bridge` (stage R1, design/14 §14.4–§14.5, §14.9): a client speaks the daemon protocol through the bridge,
//! first in process over two pipes (no ssh), then through an isolated sshd on 127.0.0.1 whose "remote" is a second
//! haetty instance with its own socket, state and `HOME` (the same build): attach, input, a 2000-row firehose, the
//! remote login's environment for new sessions, `--observe` refusing Control, Report refused, a client of another
//! protocol version refused with both versions, and no ssh started for a host without `ssh-host.NAME.daemon = yes`.
//! The person's real `~/.ssh` is never read: ssh gets `-F` and every file it needs is in the run folder.
#![cfg(unix)]

mod common;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::*;
use haetty_core::SessionEvent;
use haetty_proto::bridge::{serve, End};
use haetty_proto::client::{version_refusal, ConnectError, Spawned};
use haetty_proto::paths::Endpoint;
use haetty_proto::transport::Stream;
use haetty_proto::wire::{read_msg, DaemonMsg, Origin, Role, MAGIC};
use haetty_proto::{Client, ObserverClient, RemoteSession};

/// A protocol-24 `Hello` (0.7.x: no `via`) as postcard writes it: variant 0, the magic, version 24, `Control`, "old".
fn hello_of_24() -> Vec<u8> {
    let mut body = vec![0u8];
    body.extend_from_slice(&MAGIC);
    body.extend_from_slice(&[24, 0, 3]);
    body.extend_from_slice(b"old");
    let mut frame = (body.len() as u32).to_le_bytes().to_vec();
    frame.extend_from_slice(&body);
    frame
}

fn path_env() -> Vec<(String, String)> {
    vec![("PATH".into(), std::env::var("PATH").unwrap_or_default())]
}

/// A bridge on a thread, joined to the returned stream by two pipes.
fn in_process(ep: &Endpoint, observe: bool, start: bool) -> (Stream, std::thread::JoinHandle<std::io::Result<End>>) {
    let (client_r, bridge_w) = std::io::pipe().unwrap();
    let (bridge_r, client_w) = std::io::pipe().unwrap();
    let ep = ep.clone();
    let t = std::thread::spawn(move || serve(bridge_r, bridge_w, &ep, observe, path_env(), start));
    (Stream::pipes(client_r, client_w), t)
}

fn wait_text(s: &RemoteSession, needles: &[&str]) -> String {
    let end = Instant::now() + Duration::from_secs(20);
    let mut text = String::new();
    while Instant::now() < end {
        if let Ok(SessionEvent::Exited(_)) = s.events.recv_timeout(Duration::from_millis(100)) {
            break;
        }
        if let Some(snap) = s.handle.snapshot() {
            text = snap.text();
            if needles.iter().all(|n| text.contains(n)) {
                return text;
            }
        }
    }
    panic!("{needles:?} not on the screen: {text}");
}

/// Attach, typed input and a 2000-row firehose through whatever `c` is connected through; returns a session id.
fn exercise(c: &Client) -> String {
    let id = c.create(spec("sh", &["-c", "cat"])).unwrap();
    let s = c.attach(&id, None).unwrap();
    s.handle.write(Origin::Human, b"typed-through-the-bridge\n".to_vec());
    wait_text(&s, &["typed-through-the-bridge"]);
    let fire = c.create(spec("sh", &["-c", "seq 1 2000; echo END-OF-FIREHOSE; exec sleep 60"])).unwrap();
    let f = c.attach(&fire, None).unwrap();
    let text = wait_text(&f, &["END-OF-FIREHOSE"]);
    assert!(text.contains("2000"), "the last rows of the firehose: {text}");
    let _ = c.close(&fire);
    id
}

#[test]
fn a_client_through_an_in_process_bridge_attaches_types_and_follows_a_firehose() {
    let dir = haetty_testkit::run_dir("bridge-pipes");
    let ep = endpoint(&dir, "bridge-pipes");
    let _d = daemon(&dir, &ep);
    connect(&ep, "wait-for-daemon");

    let (stream, t) = in_process(&ep, false, false);
    let c = Client::over(stream, Role::Control, "gui").unwrap();
    let id = exercise(&c);
    drop(c);
    assert!(matches!(t.join().unwrap().unwrap(), End::Closed { up, down } if up > 0 && down > 0));
    let local = connect(&ep, "after");
    assert!(local.list_sessions().unwrap().iter().any(|s| s.id == id), "the session outlives the bridge");

    let (stream, _t) = in_process(&ep, true, false);
    match Client::over(stream, Role::Control, "gui") {
        Err(ConnectError::Refused(r)) => assert!(r.contains("Observe only"), "{r}"),
        other => panic!("bridge --observe let Control in: {:?}", other.map(|_| ())),
    }
    let (stream, _t) = in_process(&ep, true, false);
    let mut o = ObserverClient::over(stream, "tool").unwrap();
    let list = o.sessions().unwrap();
    assert!(list.iter().any(|s| s.id == id && !s.observable && s.program.is_empty()), "{list:?}");
    for observe in [false, true] {
        let (stream, _t) = in_process(&ep, observe, false);
        match Client::over(stream, Role::Report, "hook") {
            Err(ConnectError::Refused(r)) => assert!(r.contains("Report"), "{r}"),
            other => panic!("a bridge carried Report: {:?}", other.map(|_| ())),
        }
    }
    close_sessions(&local);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_client_of_another_protocol_version_is_refused_by_the_bridge_itself() {
    let dir = haetty_testkit::run_dir("bridge-version");
    let ep = endpoint(&dir, "bridge-version");
    let (mut s, t) = in_process(&ep, false, false);
    s.write_all(&hello_of_24()).unwrap();
    match read_msg::<DaemonMsg>(&mut s).unwrap() {
        DaemonMsg::Refused { reason } => assert_eq!(reason, version_refusal()),
        m => panic!("{m:?}"),
    }
    assert_eq!(t.join().unwrap().unwrap(), End::Refused(version_refusal()), "answered without any daemon");
    assert!(!ep.0.exists(), "no daemon was started for a refused client");
    haetty_testkit::remove_dir_all(&dir);
}

struct Sshd {
    pid: u32,
    child: std::process::Child,
    config: PathBuf,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// An sshd of the test's own on a free port, and an ssh config naming it `test-r` (and `test-no`, the same machine).
/// The remote login's `HOME`, socket, state and runtime folder are inside `dir`. `None` without sshd.
fn sshd(dir: &Path) -> Option<Sshd> {
    let daemon = Path::new("/usr/sbin/sshd");
    if !daemon.exists() {
        eprintln!("SKIP: no /usr/sbin/sshd");
        return None;
    }
    for d in ["k", "rhome/.local/bin", "rrt", "rstate", "rcfg"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    for d in ["k", "rrt"] {
        std::fs::set_permissions(dir.join(d), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    }
    std::os::unix::fs::symlink(bin(), dir.join("rhome/.local/bin/haetty")).unwrap();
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
             SetEnv HOME={d}/rhome ZDOTDIR={d}/rhome SHELL=/bin/sh ENV= HAETTY_INSTANCE=dev \
             HAETTY_SOCKET={d}/rrt/d.sock HAETTY_STATE_DIR={d}/rstate HAETTY_CONFIG_DIR={d}/rcfg XDG_RUNTIME_DIR={d}/rrt\n"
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
    let end = Instant::now() + Duration::from_secs(10);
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
            "Host test-r test-no\n  HostName 127.0.0.1\n  Port {port}\nHost *\n  IdentityFile {d}/k/user\n\
             IdentitiesOnly yes\n  UserKnownHostsFile {d}/known_hosts\n  GlobalKnownHostsFile /dev/null\n\
             StrictHostKeyChecking yes\n  BatchMode yes\n  ControlMaster no\n  ControlPath none\n"
        ),
    )
    .unwrap();
    Some(Sshd { pid: child.id(), child, config })
}

fn ssh_bridge(s: &Sshd, observe: bool) -> Command {
    let opt = if observe { " --observe" } else { "" };
    let mut c = Command::new("ssh");
    c.arg("-F").arg(&s.config).args(["-T", "--", "test-r"]);
    c.arg(format!("h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" bridge{opt}"));
    c
}

fn stop(pid: u32) {
    let _ = Command::new("kill").arg(pid.to_string()).status();
    let end = Instant::now() + Duration::from_secs(10);
    while alive(pid) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn through_an_isolated_sshd_the_bridge_serves_a_second_instance() {
    let dir = haetty_testkit::run_dir("bridge-ssh");
    let Some(s) = sshd(&dir) else {
        haetty_testkit::remove_dir_all(&dir);
        return;
    };
    let c = Client::connect_command(ssh_bridge(&s, false), Role::Control, "gui").unwrap();
    let remote_daemon = c.daemon_pid;
    assert!(remote_daemon != std::process::id() && alive(remote_daemon), "the bridge started the remote's daemon");
    let id = exercise(&c);

    let out = dir.join("env.txt");
    let script = format!(
        "echo \"L=${{HAETTY_TEST_LOCAL_ONLY:-none}} H=$HOME T=$TERM_PROGRAM\" > '{}'; exec sleep 60",
        out.display()
    );
    let mut sp = spec("sh", &["-c", &script]);
    sp.env = vec![("HAETTY_TEST_LOCAL_ONLY".into(), "local".into()), ("HOME".into(), "/local/home".into())];
    let envs = c.create(sp).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    while !std::fs::read_to_string(&out).is_ok_and(|t| t.ends_with('\n')) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        std::fs::read_to_string(&out).unwrap().trim(),
        format!("L=none H={}/rhome T=haetty", dir.display()),
        "a remote session has the remote login's environment, none of the client's"
    );

    let list = c.list_sessions().unwrap();
    assert!(list.iter().any(|x| x.id == id) && list.iter().any(|x| x.id == envs));
    drop(c);
    let again = Client::connect_command(ssh_bridge(&s, false), Role::Control, "gui").unwrap();
    assert_eq!(again.daemon_pid, remote_daemon);
    let ids: Vec<String> = again.list_sessions().unwrap().into_iter().map(|x| x.id).collect();
    assert!(ids.contains(&id), "the remote session outlived the connection: {ids:?}");
    close_sessions(&again);
    drop(again);

    match Client::connect_command(ssh_bridge(&s, true), Role::Control, "gui") {
        Err(ConnectError::Remote(r)) => assert!(r.contains("Observe only"), "{r}"),
        other => panic!("bridge --observe let Control in: {:?}", other.map(|_| ())),
    }
    match Client::connect_command(ssh_bridge(&s, false), Role::Report, "hook") {
        Err(ConnectError::Remote(r)) => assert!(r.contains("Report is not accepted"), "{r}"),
        other => panic!("a bridge carried Report: {:?}", other.map(|_| ())),
    }
    let mut old = Spawned::start(ssh_bridge(&s, false)).unwrap();
    old.stream.write_all(&hello_of_24()).unwrap();
    match read_msg::<DaemonMsg>(&mut old.stream).unwrap() {
        DaemonMsg::Refused { reason } => {
            assert_eq!(reason, version_refusal());
            let shown = old.why(ConnectError::Refused(reason)).to_string();
            assert!(shown.starts_with("remote haetty ") && shown.contains(", here haetty "), "{shown}");
        }
        m => panic!("{m:?}"),
    }
    drop(old);

    let local_cfg = dir.join("cfg");
    let wrapped = dir.join("bin");
    std::fs::create_dir_all(&local_cfg).unwrap();
    std::fs::create_dir_all(&wrapped).unwrap();
    std::fs::write(local_cfg.join("config"), "ssh-host.test-r.daemon = yes\n").unwrap();
    let real = String::from_utf8(Command::new("sh").args(["-c", "command -v ssh"]).output().unwrap().stdout).unwrap();
    let mut w = std::fs::File::create(wrapped.join("ssh")).unwrap();
    writeln!(w, "#!/bin/sh\necho \"$@\" >> '{}/ssh-calls'\nexec {} \"$@\"", dir.display(), real.trim()).unwrap();
    drop(w);
    std::fs::set_permissions(wrapped.join("ssh"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", wrapped.display(), std::env::var("PATH").unwrap_or_default());
    let check = |host: &str| {
        let o = Command::new(bin())
            .args(["remote", "check", host])
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_SOCKET", dir.join("unused.sock"))
            .env("HAETTY_CONFIG_DIR", &local_cfg)
            .env("HAETTY_SSH_CONFIG", &s.config)
            .env("PATH", &path)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
    };
    let (code, text) = check("test-no");
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("ssh-host.test-no.daemon = yes"), "{text}");
    assert!(!dir.join("ssh-calls").exists(), "no ssh at all for a host without daemon = yes");
    let (code, text) = check("test-r");
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains(&format!("test-r: haetty daemon (protocol {}", haetty_proto::wire::VERSION))
            && text.contains(&format!("pid {remote_daemon}")),
        "{text}"
    );
    let calls = std::fs::read_to_string(dir.join("ssh-calls")).unwrap();
    assert!(calls.lines().all(|l| l.contains("test-r")) && calls.contains("bridge --observe"), "{calls}");

    stop(remote_daemon);
    stop(s.pid);
    drop(s);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_remote_that_ends_without_answering_is_named_by_its_last_line() {
    let mut old = Command::new("sh");
    old.args(["-c", "cat > /dev/null & echo 'haetty: event loop: no display is set' >&2; exit 1"]);
    let sp = Spawned::start(old).unwrap();
    let err = match Client::over(sp.stream.try_clone().unwrap(), Role::Control, "gui") {
        Err(e) => sp.why(e).to_string(),
        Ok(_) => panic!("a remote without a bridge answered"),
    };
    assert!(err.starts_with("haetty: event loop: no display is set ("), "{err}");
    assert!(err.contains("older than 0.8.0 has no `haetty bridge`"), "{err}");
}
