//! `haetty bridge` (stage R1, design/14 §14.4–§14.5, §14.9): a client speaks the daemon protocol through the bridge,
//! first in process over two pipes (no ssh), then through an isolated sshd on 127.0.0.1 whose "remote" is a second
//! haetty instance with its own socket, state and `HOME` (the same build): attach, input, a 2000-row firehose, the
//! remote login's environment for new sessions, `--observe` refusing Control, Report refused, a client of another
//! protocol version refused with both versions, and no ssh started for a host without `ssh-host.NAME.daemon = yes`.
//! The person's real `~/.ssh` is never read: ssh gets `-F` and every file it needs is in the run folder.
//!
//! On both platforms, without ssh: the daemon's endpoint under the bridge (a Unix socket, on Windows the named pipe:
//! a write beside a waiting read, a shutdown ending a waiting read, either end's close ending the other), a stand-in
//! for the daemon that shows what the bridge puts into the `Hello` it hands on and that every byte value passes both
//! ways unchanged, through `serve` in process and through the program itself on pipes (on Windows the console build
//! and a windowed one, as the release build is).
//!
//! Windows: the sshd part is `through_the_test_sshd_on_windows`, run by `scripts\e2e\windows\bridge.ps1`, which owns
//! the test sshd (Git for Windows' MSYS sshd, a POSIX login shell) and hands it over in `HAETTY_TEST_SSHD_*`; without
//! them that test prints one SKIP line. `haetty remote check` starts its ssh without a console when it has no console
//! window: `remote_check_starts_ssh_with_a_console_without_a_window_and_ends_with_ssh_s_line`.

mod common;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use common::*;
use haetty_core::SessionEvent;
use haetty_proto::bridge::{serve, End};
use haetty_proto::client::{version_refusal, ConnectError, Spawned};
use haetty_proto::paths::Endpoint;
use haetty_proto::transport::{dial, Dial, Listener, Stream};
use haetty_proto::wire::{
    read_hello, read_msg, write_msg, ClientMsg, CreateSpec, DaemonMsg, HelloRead, Origin, Role, Secret, Via, MAGIC,
    VERSION,
};
use haetty_proto::{Client, ObserverClient, RemoteSession};

const SOON: Duration = Duration::from_secs(20);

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

type Bridge = std::thread::JoinHandle<std::io::Result<End>>;

/// A bridge on a thread, joined to the returned stream by two pipes.
fn in_process(ep: &Endpoint, observe: bool, start: bool) -> (Stream, Bridge) {
    let (client_r, bridge_w) = std::io::pipe().unwrap();
    let (bridge_r, client_w) = std::io::pipe().unwrap();
    let ep = ep.clone();
    let t = std::thread::spawn(move || serve(bridge_r, bridge_w, &ep, observe, path_env(), start));
    (Stream::pipes(client_r, client_w), t)
}

/// How a bridge on a thread ended; it has to end soon.
fn bridge_end(t: Bridge) -> End {
    let end = Instant::now() + SOON;
    while !t.is_finished() {
        assert!(Instant::now() < end, "the bridge did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
    t.join().unwrap().unwrap()
}

/// What `work` gives, on a thread of its own so that waiting for it has an end.
fn soon<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.recv_timeout(SOON).unwrap_or_else(|_| panic!("{what}: not within {SOON:?}"))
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

/// A program that shows the line typed to it, the line's end as a keyboard sends it, and what the screen has then.
#[cfg(unix)]
fn typed_back() -> (CreateSpec, &'static str, &'static str) {
    (spec("sh", &["-c", "cat"]), "\n", "typed-through-the-bridge")
}

#[cfg(windows)]
fn typed_back() -> (CreateSpec, &'static str, &'static str) {
    let line = "set /p x=& echo got:!x!& ping -n 60 127.0.0.1 >nul";
    (spec("cmd.exe", &["/d", "/v:on", "/c", line]), "\r", "got:typed-through-the-bridge")
}

/// A program that prints 2000 numbered rows and a last line, then stays.
#[cfg(unix)]
fn firehose() -> CreateSpec {
    spec("sh", &["-c", "seq 1 2000; echo END-OF-FIREHOSE; exec sleep 60"])
}

#[cfg(windows)]
fn firehose() -> CreateSpec {
    let line = "(for /L %i in (1,1,2000) do @echo %i) & echo END-OF-FIREHOSE& ping -n 60 127.0.0.1 >nul";
    spec("cmd.exe", &["/d", "/c", line])
}

/// Attach, typed input and a 2000-row firehose through whatever `c` is connected through; returns a session id.
fn exercise(c: &Client) -> String {
    let (program, enter, shown) = typed_back();
    let id = c.create(program).unwrap();
    let s = c.attach(&id, None).unwrap();
    s.handle.write(Origin::Human, format!("typed-through-the-bridge{enter}").into_bytes());
    wait_text(&s, &[shown]);
    let fire = c.create(firehose()).unwrap();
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
    let mut d = daemon(&dir, &ep);
    connect(&ep, "wait-for-daemon");

    let (stream, t) = in_process(&ep, false, false);
    let c = Client::over(stream, Role::Control, "gui").unwrap();
    let id = exercise(&c);
    drop(c);
    assert!(matches!(bridge_end(t), End::Closed { up, down } if up > 0 && down > 0));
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

    let (stream, t) = in_process(&ep, false, false);
    let c = Client::over(stream, Role::Control, "gui").unwrap();
    assert!(c.list_sessions().unwrap().iter().any(|s| s.id == id));
    close_sessions(&local);
    drop(local);
    d.kill().unwrap();
    assert!(
        matches!(bridge_end(t), End::Closed { up, down } if up > 0 && down > 0),
        "the daemon's end ends the bridge as the client's does"
    );
    let end = Instant::now() + SOON;
    while !c.is_lost() {
        assert!(Instant::now() < end, "the client behind the bridge did not see the daemon go");
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(c);
    drop(d);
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
    assert_eq!(bridge_end(t), End::Refused(version_refusal()), "answered without any daemon");
    assert!(
        matches!(dial(&ep, Duration::from_millis(100)), Dial::NotRunning),
        "no daemon was started for a refused client"
    );
    #[cfg(unix)]
    assert!(!ep.0.exists(), "no daemon was started for a refused client");
    haetty_testkit::remove_dir_all(&dir);
}

/// Every byte value, the bytes a text mode would change (CR LF, a lone LF, Ctrl+Z, NUL), and a megabyte without a
/// pattern.
fn payload(seed: u64) -> Vec<u8> {
    let mut v: Vec<u8> = (0..=255u8).collect();
    v.extend_from_slice(b"\r\n\n\r\x1a\0\x1a\n\xff\xfe\r\n");
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    for _ in 0..(1 << 20) {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.push((x >> 24) as u8);
    }
    v.extend((0..=255u8).rev());
    v
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn same(what: &str, got: &[u8], want: &[u8]) {
    let at = got.iter().zip(want).position(|(a, b)| a != b);
    assert!(
        got.len() == want.len() && at.is_none(),
        "{what}: {} bytes arrived of {}, the first difference at {at:?}",
        got.len(),
        want.len()
    );
}

/// What a stand-in for the daemon saw of one bridge: the `Hello` it was handed, the bytes after it, and its end of
/// the connection.
struct Served {
    hello: HelloRead,
    up: Vec<u8>,
    stream: Stream,
}

/// A stand-in for the daemon, listening on `ep` when this returns: it answers the first connection's `Hello` with a
/// `Welcome`, sends `down` and reads `up` bytes at the same time.
fn stand_in(ep: &Endpoint, down: Vec<u8>, up: usize) -> Receiver<Served> {
    let listener = Listener::bind(ep).unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut stream = listener.accept().unwrap();
        let hello = read_hello(&mut stream).unwrap();
        write_msg(&mut stream, &DaemonMsg::Welcome { version: VERSION, daemon_pid: std::process::id() }).unwrap();
        let mut w = stream.try_clone().unwrap();
        let writer = std::thread::spawn(move || w.write_all(&down).and_then(|_| w.flush()));
        let mut got = vec![0u8; up];
        stream.read_exact(&mut got).unwrap();
        writer.join().unwrap().unwrap();
        let _ = tx.send(Served { hello, up: got, stream });
    });
    rx
}

/// What a program writes, read on a thread so that waiting for it has an end.
struct Output {
    chunks: Receiver<Vec<u8>>,
    held: Vec<u8>,
}

impl Output {
    fn of(mut from: impl Read + Send + 'static) -> Output {
        let (tx, chunks) = channel();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 64 << 10];
            while let Ok(n @ 1..) = from.read(&mut buf) {
                if tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Output { chunks, held: vec![] }
    }

    /// The next `n` bytes; fewer when they did not come within `limit` or the program closed its end.
    fn take(&mut self, n: usize, limit: Duration) -> Vec<u8> {
        let end = Instant::now() + limit;
        while self.held.len() < n {
            match self.chunks.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(chunk) => self.held.extend(chunk),
                Err(_) => break,
            }
        }
        let n = n.min(self.held.len());
        self.held.drain(..n).collect()
    }

    /// Everything up to the program's close of its end, when that comes within `limit`.
    fn rest(&mut self, limit: Duration) -> Option<Vec<u8>> {
        let end = Instant::now() + limit;
        loop {
            match self.chunks.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(chunk) => self.held.extend(chunk),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Some(std::mem::take(&mut self.held)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return None,
            }
        }
    }
}

/// A started program that is ended with the test, whatever way the test ends.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A bridge reached through a program's standard input and output, after its `Hello` was answered.
struct Raw {
    program: Running,
    input: Option<std::process::ChildStdin>,
    output: Output,
    errors: Output,
}

impl Raw {
    fn said(&mut self) -> String {
        String::from_utf8_lossy(&self.errors.take(4096, Duration::from_millis(300))).into_owned()
    }
}

/// Starts `cmd` (a bridge on its standard input and output, however it gets there) against the stand-in: a `Hello`
/// that claims a bridge's mark of its own, then `up` one way while `down` comes the other. Both must arrive whole.
fn carried(what: &str, cmd: &mut Command, served: &Receiver<Served>, up: &[u8], down: &[u8]) -> (Served, Raw) {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{what}: {e}"));
    let mut input = child.stdin.take().unwrap();
    let output = Output::of(child.stdout.take().unwrap());
    let errors = Output::of(child.stderr.take().unwrap());
    let mut raw = Raw { program: Running(child), input: None, output, errors };
    let claimed = Via::Bridge { env: Secret(vec![("HAETTY_TEST_CLIENT_SET".into(), "1".into())]) };
    let hello =
        ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::Control, name: "raw".into(), via: claimed };
    write_msg(&mut input, &hello).unwrap_or_else(|e| panic!("{what}: the Hello: {e}; it said: {}", raw.said()));
    let mut frame = raw.output.take(4, SOON);
    let length = frame.first_chunk::<4>().map_or(0, |l| u32::from_le_bytes(*l) as usize);
    frame.extend(raw.output.take(length.min(1 << 16), SOON));
    match read_msg::<DaemonMsg>(&mut frame.as_slice()) {
        Ok(DaemonMsg::Welcome { daemon_pid, .. }) => assert_eq!(daemon_pid, std::process::id(), "{what}"),
        other => panic!("{what}: no Welcome but {other:?} ({} bytes); it said: {}", frame.len(), raw.said()),
    }
    let sent = up.to_vec();
    let writer = std::thread::spawn(move || input.write_all(&sent).and_then(|_| input.flush()).map(|_| input));
    let got = raw.output.take(down.len(), Duration::from_secs(60));
    same(&format!("{what}, from the daemon to the client"), &got, down);
    let seen = served.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| panic!("{what}: the stand-in waits"));
    same(&format!("{what}, from the client to the daemon"), &seen.up, up);
    raw.input = Some(soon(what, move || writer.join().unwrap().unwrap()));
    let HelloRead::Hello { role: Role::Control, name, via: Via::Bridge { env } } = &seen.hello else {
        panic!("{what}: the bridge handed on {:?}", seen.hello)
    };
    let value = |key: &str| env.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    assert_eq!(name, "raw", "{what}");
    assert_eq!(value("HAETTY_TEST_CLIENT_SET"), None, "{what}: the client cannot set the bridge's mark or environment");
    assert_eq!(value("TERM_PROGRAM"), Some("haetty"), "{what}: the terminal's own variables");
    assert_eq!(value("HAETTY_TEST_BRIDGE_SET"), Some("1"), "{what}: the bridge's own environment");
    (seen, raw)
}

/// The builds of the program a test starts: the one cargo built, and on Windows a windowed one as well.
fn programs(dir: &Path) -> Vec<(&'static str, PathBuf)> {
    #[cfg(unix)]
    {
        let _ = dir;
        vec![("the program", bin())]
    }
    #[cfg(windows)]
    {
        let mut v = vec![];
        if subsystem(&bin()) != WINDOWED {
            v.push(("the console build", bin()));
        }
        v.push(("a windowed build", windowed_at(&dir.join("windowed").join("haetty.exe"))));
        v
    }
}

/// `haetty bridge` of `exe` as a dev instance whose daemon would be at `ep`.
fn bridge_program(exe: &Path, ep: &Endpoint, dir: &Path) -> Command {
    let mut c = Command::new(exe);
    c.arg("bridge")
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_TEST_BRIDGE_SET", "1");
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", dir.join("rt"));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    c
}

#[test]
fn the_bridge_hands_on_every_byte_both_ways_and_ends_with_either_side() {
    let dir = haetty_testkit::run_dir("bridge-raw");
    let (up, down) = (payload(1), payload(2));
    println!("up: {} bytes, fnv {:016x}; down: {} bytes, fnv {:016x}", up.len(), fnv(&up), down.len(), fnv(&down));

    for daemon_first in [false, true] {
        let name = if daemon_first { "a" } else { "b" };
        let ep = endpoint(&dir.join(name), &format!("bridge-raw-{name}"));
        let served = stand_in(&ep, down.clone(), up.len());
        let (client_r, bridge_w) = std::io::pipe().unwrap();
        let (bridge_r, mut client_w) = std::io::pipe().unwrap();
        let (at, env) = (ep.clone(), vec![("HAETTY_TEST_BRIDGE_SET".to_string(), "1".to_string())]);
        let t = std::thread::spawn(move || serve(bridge_r, bridge_w, &at, false, env, false));
        let claimed = Via::Bridge { env: Secret(vec![("HAETTY_TEST_CLIENT_SET".into(), "1".into())]) };
        let hello =
            ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::Observe, name: "raw".into(), via: claimed };
        write_msg(&mut client_w, &hello).unwrap();
        let mut output = Output::of(client_r);
        let mut frame = output.take(4, SOON);
        let length = frame.first_chunk::<4>().map_or(0, |l| u32::from_le_bytes(*l) as usize);
        frame.extend(output.take(length.min(1 << 16), SOON));
        assert!(matches!(read_msg::<DaemonMsg>(&mut frame.as_slice()), Ok(DaemonMsg::Welcome { .. })));
        let sent = up.clone();
        let writer = std::thread::spawn(move || client_w.write_all(&sent).map(|_| client_w));
        same("serve, from the daemon to the client", &output.take(down.len(), Duration::from_secs(60)), &down);
        let seen = served.recv_timeout(Duration::from_secs(60)).expect("the stand-in waits");
        same("serve, from the client to the daemon", &seen.up, &up);
        let HelloRead::Hello { role: Role::Observe, via: Via::Bridge { env }, .. } = &seen.hello else {
            panic!("serve handed on {:?}", seen.hello)
        };
        assert_eq!(env.0, [("HAETTY_TEST_BRIDGE_SET".to_string(), "1".to_string())], "the bridge's environment alone");
        let client_w = soon("the client's writes", move || writer.join().unwrap().unwrap());
        let (first, second) = if daemon_first {
            (Box::new(seen.stream) as Box<dyn Send>, Box::new(client_w) as Box<dyn Send>)
        } else {
            (Box::new(client_w) as Box<dyn Send>, Box::new(seen.stream) as Box<dyn Send>)
        };
        drop(first);
        assert_eq!(
            bridge_end(t),
            End::Closed { up: up.len() as u64, down: down.len() as u64 },
            "ended by {}",
            if daemon_first { "the daemon's end" } else { "the client's end" }
        );
        assert_eq!(output.rest(SOON).map(|r| r.len()), Some(0), "the bridge's output ends with it");
        drop(second);
        println!(
            "serve in process: both ways whole; ended by the {} end",
            if daemon_first { "daemon's" } else { "client's" }
        );
    }

    for (n, (what, exe)) in programs(&dir).iter().enumerate() {
        for daemon_first in [false, true] {
            let name = format!("{n}{}", u8::from(daemon_first));
            let ep = endpoint(&dir.join(&name), &format!("bridge-raw-{name}"));
            let served = stand_in(&ep, down.clone(), up.len());
            let (seen, mut raw) = carried(what, &mut bridge_program(exe, &ep, &dir), &served, &up, &down);
            let mut daemon_side = Some(seen.stream);
            if daemon_first {
                drop(daemon_side.take());
            } else {
                drop(raw.input.take());
            }
            let code = ended(&mut raw.program.0, SOON);
            assert_eq!(code, Some(0), "{what}: ends by itself when one side closes; it said: {}", raw.said());
            assert_eq!(raw.output.rest(SOON).map(|r| r.len()), Some(0), "{what}: nothing more on its output");
            if let Some(mut stream) = daemon_side {
                let closed = soon(what, move || stream.read(&mut [0u8; 1]).unwrap_or(0));
                assert_eq!(closed, 0, "{what}: the daemon's side sees the bridge go");
            }
            println!(
                "{what} ({}): both ways whole; ended with 0 by the {} end",
                exe.display(),
                if daemon_first { "daemon's" } else { "client's" }
            );
        }
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn the_daemon_s_endpoint_carries_a_write_beside_a_waiting_read_and_ends_with_either_end() {
    let dir = haetty_testkit::run_dir("bridge-end");
    let waiting = |mut from: Stream| {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut b = [0u8; 4];
            let n = from.read(&mut b).unwrap_or(0);
            let _ = tx.send(b[..n].to_vec());
        });
        std::thread::sleep(Duration::from_millis(200));
        assert!(rx.try_recv().is_err(), "a read with nothing sent has not ended");
        rx
    };
    let pair = |name: &str| {
        let ep = endpoint(&dir.join(name), &format!("bridge-end-{name}"));
        let listener = Listener::bind(&ep).unwrap();
        let Dial::Connected(client) = dial(&ep, Duration::from_secs(5)) else { panic!("no connection") };
        (client, soon("accept", move || listener.accept().unwrap()))
    };

    let (client, mut server) = pair("a");
    let read = waiting(client.try_clone().unwrap());
    let mut writer = client.try_clone().unwrap();
    soon("a write while another clone waits in a read", move || writer.write_all(b"ping").unwrap());
    let got = soon("the other end's read", move || {
        let mut b = [0u8; 4];
        server.read_exact(&mut b).unwrap();
        server.write_all(b"pong").unwrap();
        (b, server)
    });
    assert_eq!(&got.0, b"ping");
    assert_eq!(read.recv_timeout(SOON).unwrap(), b"pong", "the read that waited gets what comes later");

    let read = waiting(client.try_clone().unwrap());
    client.shutdown();
    assert_eq!(read.recv_timeout(SOON).unwrap(), b"", "a shutdown ends a read that was waiting");
    drop(client);
    let mut server = got.1;
    assert_eq!(soon("the other end", move || server.read(&mut [0u8; 4]).unwrap_or(0)), 0, "and the other end sees it");

    let (client, server) = pair("b");
    let read = waiting(client.try_clone().unwrap());
    drop(server);
    assert_eq!(read.recv_timeout(SOON).unwrap(), b"", "the listener's end closing ends the client's waiting read");
    haetty_testkit::remove_dir_all(&dir);
}

/// A stand-in `ssh.exe` that connects nowhere: it notes its console (its window, the processes on it) and its
/// arguments in `<exe>.notes`, answers `-G` with a host's values and otherwise first starts itself again without any
/// flag, as Win32-OpenSSH starts a `ProxyCommand` (that one only notes), then ends with 255 and a line of its own.
#[cfg(windows)]
const CONSOLE_NOTING_SSH: &str = r#"using System; using System.IO; using System.Text; using System.Runtime.InteropServices;
public static class ConsoleNotingSsh {
    [DllImport("kernel32.dll")] static extern IntPtr GetConsoleWindow();
    [DllImport("kernel32.dll")] static extern uint GetConsoleProcessList(uint[] list, uint count);
    public static int Main(string[] a) {
        IntPtr w = GetConsoleWindow();
        uint n = GetConsoleProcessList(new uint[64], 64);
        string self = System.Reflection.Assembly.GetEntryAssembly().Location;
        string line = "window=" + (w == IntPtr.Zero ? "none" : "0x" + w.ToInt64().ToString("x")) + " consoles=" + n + " args=" + string.Join(" ", a);
        File.AppendAllText(self + ".notes", line + "\n", new UTF8Encoding(false));
        if (Array.IndexOf(a, "-G") >= 0) { Console.Out.Write("hostname 127.0.0.1\nuser test\nport 22\n"); return 0; }
        if (a.Length == 1 && a[0] == "--proxy") return 0;
        System.Diagnostics.ProcessStartInfo p = new System.Diagnostics.ProcessStartInfo(self, "--proxy");
        p.UseShellExecute = false;
        System.Diagnostics.Process.Start(p).WaitForExit(10000);
        Console.Error.WriteLine("stand-in ssh: no connection is made");
        return 255;
    }
}
"#;

#[cfg(windows)]
#[test]
fn remote_check_starts_ssh_with_a_console_without_a_window_and_ends_with_ssh_s_line() {
    let dir = haetty_testkit::run_dir("bridge-console");
    let bin_dir = dir.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let (cs, ssh) = (dir.join("ssh.cs"), bin_dir.join("ssh.exe"));
    std::fs::write(&cs, CONSOLE_NOTING_SSH).unwrap();
    let q = |p: &Path| p.display().to_string().replace('\'', "''");
    let built = Command::new(haetty_testkit::fake::powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "Add-Type -TypeDefinition ([IO.File]::ReadAllText('{}')) -OutputAssembly '{}' -OutputType ConsoleApplication",
            q(&cs),
            q(&ssh)
        ))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(ssh.exists(), "the stand-in ssh.exe: {}", String::from_utf8_lossy(&built.stderr));
    let cfg = dir.join("cfg");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(cfg.join("config"), "ssh-host.test-x.daemon = yes\n").unwrap();
    std::fs::write(dir.join("ssh_config"), "Host test-x\n  HostName 127.0.0.1\n  Port 9\n").unwrap();
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    let notes = PathBuf::from(format!("{}.notes", ssh.display()));

    for (what, exe) in programs(&dir) {
        let _ = std::fs::remove_file(&notes);
        let mut c = Command::new(&exe);
        c.args(["remote", "check", "test-x"])
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_SOCKET", &endpoint(&dir, "bridge-console").0)
            .env("HAETTY_STATE_DIR", dir.join("state"))
            .env("HAETTY_CONFIG_DIR", &cfg)
            .env("HAETTY_SSH_CONFIG", dir.join("ssh_config"))
            .env("PATH", std::env::join_paths([&bin_dir, &system]).unwrap())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
        let mut child = Running(c.spawn().unwrap());
        let mut output = Output::of(child.0.stdout.take().unwrap());
        let mut errors = Output::of(child.0.stderr.take().unwrap());
        let code = ended(&mut child.0, SOON);
        let said = |o: &mut Output| String::from_utf8_lossy(&o.rest(SOON).unwrap_or_default()).trim().to_string();
        let text = format!("{}{}", said(&mut output), said(&mut errors));
        assert_eq!(code, Some(1), "{what}: {text}");
        assert!(text.starts_with("test-x: stand-in ssh: no connection is made ("), "{what}: ssh's own line: {text}");
        let seen = std::fs::read_to_string(&notes).unwrap_or_default();
        let lines: Vec<&str> = seen.lines().collect();
        assert_eq!(lines.len(), 3, "{what}: `ssh -G`, the bridge's ssh and the program it started: {seen}");
        assert!(lines[0].contains(" -G -- test-x") && lines[1].contains("bridge --observe"), "{what}: {seen}");
        for l in &lines[..2] {
            assert!(
                l.starts_with("window=none consoles=1 "),
                "{what}: an ssh that shares a console or has a window: {l}"
            );
        }
        assert_eq!(
            lines[2], "window=none consoles=2 args=--proxy",
            "{what}: what ssh starts shares its console: {seen}"
        );
        println!("{what} ({}): {text}; ssh: {}", exe.display(), lines.join(" | "));
    }
    haetty_testkit::remove_dir_all(&dir);
}

/// The test sshd of `scripts\e2e\windows\bridge.ps1` (`sshd.ps1`'s fixture), as that script hands it over in
/// `HAETTY_TEST_SSHD_*`: its client config, a second one whose host sets a `RemoteCommand`, the host, the remote side's
/// daemon endpoint, bin folder and home, the listener's log, the clients' home and the two ssh clients.
#[cfg(windows)]
struct TestSshd {
    config: PathBuf,
    config_rc: PathBuf,
    host: String,
    socket: Endpoint,
    bin: PathBuf,
    home: PathBuf,
    log: PathBuf,
    client_home: PathBuf,
    clients: Vec<(&'static str, PathBuf)>,
}

#[cfg(windows)]
impl TestSshd {
    fn from_env() -> Option<TestSshd> {
        let v =
            |k: &str| std::env::var_os(format!("HAETTY_TEST_SSHD_{k}")).filter(|v| !v.is_empty()).map(PathBuf::from);
        let mut clients = vec![];
        if let Some(w) = v("WINDOWS_SSH") {
            clients.push(("Windows' ssh.exe", w));
        }
        clients.push(("Git's ssh.exe", v("GIT_SSH")?));
        let base = PathBuf::from(std::env::var_os("HAETTY_TEST_TMP")?);
        for p in [v("BIN")?, v("HOME")?] {
            assert!(p.starts_with(&base), "the fixture's {} is outside HAETTY_TEST_TMP", p.display());
        }
        Some(TestSshd {
            config: v("CONFIG")?,
            config_rc: v("CONFIG_RC")?,
            host: v("HOST")?.to_string_lossy().into_owned(),
            socket: Endpoint(v("SOCKET")?),
            bin: v("BIN")?,
            home: v("HOME")?,
            log: v("LOG")?,
            client_home: v("CLIENT_HOME")?,
            clients,
        })
    }

    fn bridge(&self, client: &Path, observe: bool) -> Command {
        let opt = if observe { " --observe" } else { "" };
        let mut c = Command::new(client);
        c.arg("-F")
            .arg(&self.config)
            .args(["-T", "--", &self.host])
            .arg(format!(
                "h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" bridge{opt}"
            ))
            .env("HOME", &self.client_home)
            .env("USERPROFILE", &self.client_home)
            .env_remove("SSH_AUTH_SOCK")
            .env_remove("SSH_ASKPASS")
            .env_remove("DISPLAY");
        std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
        c
    }

    /// `exe` as the remote side's `haetty` (the first on its login's `PATH`), once the one before has ended.
    fn place(&self, exe: &Path) {
        let to = self.bin.join("haetty.exe");
        let end = Instant::now() + SOON;
        while to.exists() && std::fs::remove_file(&to).is_err() {
            assert!(Instant::now() < end, "{} is still in use", to.display());
            std::thread::sleep(Duration::from_millis(100));
        }
        if std::fs::hard_link(exe, &to).is_err() {
            std::fs::copy(exe, &to).unwrap();
        }
    }

    fn connections(&self) -> usize {
        std::thread::sleep(Duration::from_millis(500));
        std::fs::read_to_string(&self.log).unwrap_or_default().matches("Connection from").count()
    }
}

#[cfg(windows)]
fn without_answer(cmd: Command) -> String {
    let sp = Spawned::start(cmd).unwrap();
    let stream = sp.stream.try_clone().unwrap();
    match soon("a remote without a bridge", move || Client::over(stream, Role::Control, "gui").map(|_| ())) {
        Err(e) => sp.why(e).to_string(),
        Ok(()) => panic!("a remote without a bridge answered"),
    }
}

#[cfg(windows)]
#[test]
fn through_the_test_sshd_on_windows() {
    let Some(s) = TestSshd::from_env() else {
        println!("SKIP through_the_test_sshd_on_windows: no test sshd (scripts\\e2e\\windows\\bridge.ps1 runs it)");
        return;
    };
    let dir = haetty_testkit::run_dir("bridge-sshd");
    let (first_name, first) = (s.clients[0].0, s.clients[0].1.clone());

    let err = without_answer(s.bridge(&first, false));
    assert!(err.contains("haetty") && err.contains("No such file"), "{err}");
    println!("{first_name}, no haetty on the remote side: {err}");

    let (up, down) = (payload(3), payload(4));
    let builds = programs(&dir);
    for (client, ssh) in &s.clients {
        for (build, exe) in &builds {
            s.place(exe);
            for daemon_first in [false, true] {
                let what = format!("{client}, {build}");
                let served = stand_in(&s.socket, down.clone(), up.len());
                let (seen, mut raw) = carried(&what, &mut s.bridge(ssh, false), &served, &up, &down);
                let mut daemon_side = Some(seen.stream);
                if daemon_first {
                    drop(daemon_side.take());
                } else {
                    drop(raw.input.take());
                }
                let code = ended(&mut raw.program.0, SOON);
                assert_eq!(code, Some(0), "{what}: ssh ends with 0 when one side closes; it said: {}", raw.said());
                if let Some(mut stream) = daemon_side {
                    let closed = soon(&what, move || stream.read(&mut [0u8; 1]).unwrap_or(0));
                    assert_eq!(closed, 0, "{what}: the daemon's side sees the bridge go");
                }
                println!(
                    "{what} ({}): {} bytes both ways whole through sshd; ended with 0 by the {} end",
                    ssh.display(),
                    up.len(),
                    if daemon_first { "daemon's" } else { "client's" }
                );
            }
        }
    }

    s.place(&bin());
    let c = Client::connect_command(s.bridge(&first, false), Role::Control, "gui").unwrap();
    let remote_daemon = c.daemon_pid;
    assert!(remote_daemon != std::process::id() && alive(remote_daemon), "the bridge started the remote's daemon");
    let id = exercise(&c);

    let out = dir.join("env.txt");
    assert!(!out.to_string_lossy().contains(' '), "{}", out.display());
    let line = format!(
        "set L=none& (if defined HAETTY_TEST_LOCAL_ONLY set L=!HAETTY_TEST_LOCAL_ONLY!)& \
         echo L=!L! U=!USERPROFILE! T=!TERM_PROGRAM!>{}& ping -n 60 127.0.0.1 >nul",
        out.display()
    );
    let mut sp = spec("cmd.exe", &["/d", "/v:on", "/c", &line]);
    sp.env = vec![("HAETTY_TEST_LOCAL_ONLY".into(), "local".into()), ("USERPROFILE".into(), r"C:\local\home".into())];
    let envs = c.create(sp).unwrap();
    let end = Instant::now() + SOON;
    while !std::fs::read_to_string(&out).is_ok_and(|t| t.ends_with('\n')) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        std::fs::read_to_string(&out).unwrap().trim(),
        format!("L=none U={} T=haetty", s.home.display()),
        "a remote session has the remote login's environment, none of the client's"
    );

    let list = c.list_sessions().unwrap();
    assert!(list.iter().any(|x| x.id == id) && list.iter().any(|x| x.id == envs));
    drop(c);
    let again = Client::connect_command(s.bridge(&first, false), Role::Control, "gui").unwrap();
    assert_eq!(again.daemon_pid, remote_daemon);
    let ids: Vec<String> = again.list_sessions().unwrap().into_iter().map(|x| x.id).collect();
    assert!(ids.contains(&id), "the remote session outlived the connection: {ids:?}");
    close_sessions(&again);
    drop(again);

    match Client::connect_command(s.bridge(&first, true), Role::Control, "gui") {
        Err(ConnectError::Remote(r)) => assert!(r.contains("Observe only"), "{r}"),
        other => panic!("bridge --observe let Control in: {:?}", other.map(|_| ())),
    }
    match Client::connect_command(s.bridge(&first, false), Role::Report, "hook") {
        Err(ConnectError::Remote(r)) => assert!(r.contains("Report is not accepted"), "{r}"),
        other => panic!("a bridge carried Report: {:?}", other.map(|_| ())),
    }
    let mut old = Spawned::start(s.bridge(&first, false)).unwrap();
    old.stream.write_all(&hello_of_24()).unwrap();
    match read_msg::<DaemonMsg>(&mut old.stream).unwrap() {
        DaemonMsg::Refused { reason } => {
            assert_eq!(reason, version_refusal());
            let shown = old.why(ConnectError::Refused(reason)).to_string();
            assert!(shown.starts_with("remote haetty ") && shown.contains(", here haetty "), "{shown}");
            println!("{first_name}, a client of protocol 24: {shown}");
        }
        m => panic!("{m:?}"),
    }
    drop(old);
    println!("{first_name}: a second instance served through the bridge (daemon pid {remote_daemon})");

    let linked_bin = s.home.join(".local").join("bin");
    std::fs::create_dir_all(&linked_bin).unwrap();
    let old_haetty = linked_bin.join("haetty");
    std::fs::write(&old_haetty, "#!/bin/sh\necho 'haetty: event loop: no display is set' >&2\nexit 1\n").unwrap();
    let err = without_answer(s.bridge(&first, false));
    std::fs::remove_file(&old_haetty).unwrap();
    assert!(err.starts_with("haetty: event loop: no display is set ("), "{err}");
    assert!(err.contains("older than 0.8.0 has no `haetty bridge`"), "{err}");
    println!("{first_name}, a haetty that ends without answering: {err}");

    if let Some((_, windows_ssh)) = s.clients.iter().find(|(n, _)| n.starts_with("Windows")) {
        let cfg = dir.join("cfg");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(
            cfg.join("config"),
            format!("ssh-host.{}.daemon = yes\nssh-host.test-rc.daemon = yes\nssh-host.test-p.daemon = yes\n", s.host),
        )
        .unwrap();
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let pf = dir.join("pf");
        std::fs::create_dir_all(&pf).unwrap();
        let check = |host: &str, config: &Path| {
            let mut c = Command::new(bin());
            c.args(["remote", "check", host])
                .env("HAETTY_INSTANCE", "dev")
                .env("HAETTY_SOCKET", &endpoint(&dir, "bridge-sshd-local").0)
                .env("HAETTY_STATE_DIR", dir.join("state"))
                .env("HAETTY_CONFIG_DIR", &cfg)
                .env("HAETTY_SSH_CONFIG", config)
                .env("PATH", std::env::join_paths([windows_ssh.parent().unwrap(), system.as_path()]).unwrap())
                .env("ProgramFiles", &pf)
                .env("ProgramW6432", &pf)
                .env("ProgramFiles(x86)", &pf)
                .stdin(Stdio::null());
            std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
            let o = c.output().unwrap();
            (o.status.code(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
        };
        let before = s.connections();
        let (code, text) = check(&s.host, &s.config);
        assert_eq!(code, Some(0), "{text}");
        assert!(
            text.contains(&format!("{}: haetty daemon (protocol {}", s.host, VERSION))
                && text.contains(&format!("pid {remote_daemon}")),
            "{text}"
        );
        let counted = s.connections();
        assert!(counted > before, "the listener's log counts connections ({before} then {counted})");
        println!("remote check {} through {}: {}", s.host, windows_ssh.display(), text.trim());
        let (code, text) = check("test-no", &s.config_rc);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains("ssh-host.test-no.daemon = yes"), "{text}");
        assert_eq!(s.connections(), counted, "no connection for a host without daemon = yes (it names the listener)");
        println!("remote check test-no: {}", text.trim());
        let (code, text) = check("test-rc", &s.config_rc);
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains("RemoteCommand"), "{text}");
        assert_eq!(s.connections(), counted, "no connection for a host whose ssh config sets a RemoteCommand");
        println!("remote check test-rc: {}", text.trim());
        let t0 = Instant::now();
        let (code, text) = check("test-p", &s.config);
        let took = t0.elapsed();
        assert_eq!(code, Some(1), "{text}");
        assert!(text.starts_with("test-p: no answer within 30 s;"), "{text}");
        assert!(took >= Duration::from_secs(29) && took < Duration::from_secs(60), "{took:?}");
        assert!(s.connections() > counted, "ssh did connect to the host whose key asks for a passphrase");
        println!("remote check test-p (a key with a passphrase), after {took:?}: {}", text.trim());
    } else {
        println!("SKIP remote check: no Windows ssh.exe");
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
struct Sshd {
    pid: u32,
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

/// An sshd of the test's own on a free port, and an ssh config naming it `test-r` (and `test-no`, the same machine).
/// The remote login's `HOME`, socket, state and runtime folder are inside `dir`. `None` without sshd.
#[cfg(unix)]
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

#[cfg(unix)]
fn ssh_bridge(s: &Sshd, observe: bool) -> Command {
    let opt = if observe { " --observe" } else { "" };
    let mut c = Command::new("ssh");
    c.arg("-F").arg(&s.config).args(["-T", "--", "test-r"]);
    c.arg(format!("h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" bridge{opt}"));
    c
}

#[cfg(unix)]
fn stop(pid: u32) {
    let _ = Command::new("kill").arg(pid.to_string()).status();
    let end = Instant::now() + Duration::from_secs(10);
    while alive(pid) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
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

/// A command that writes one line on its standard error and ends with 1, as a haetty without `bridge` does.
#[cfg(unix)]
fn ends_with_a_line() -> Command {
    let mut old = Command::new("sh");
    old.args(["-c", "cat > /dev/null & echo 'haetty: event loop: no display is set' >&2; exit 1"]);
    old
}

#[cfg(windows)]
fn ends_with_a_line() -> Command {
    let mut old = Command::new("cmd.exe");
    old.args(["/d", "/c", "echo haetty: event loop: no display is set 1>&2 & exit /b 1"]);
    std::os::windows::process::CommandExt::creation_flags(&mut old, CREATE_NO_WINDOW);
    old
}

#[test]
fn a_remote_that_ends_without_answering_is_named_by_its_last_line() {
    let sp = Spawned::start(ends_with_a_line()).unwrap();
    let err = match Client::over(sp.stream.try_clone().unwrap(), Role::Control, "gui") {
        Err(e) => sp.why(e).to_string(),
        Ok(_) => panic!("a remote without a bridge answered"),
    };
    assert!(err.starts_with("haetty: event loop: no display is set ("), "{err}");
    assert!(err.contains("older than 0.8.0 has no `haetty bridge`"), "{err}");
}
