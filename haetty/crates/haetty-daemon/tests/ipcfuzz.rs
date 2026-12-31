use std::io::{Read, Write};
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::transport::{dial, Dial};
use haetty_proto::wire::{
    read_msg, write_msg, ClientMsg, CreateSpec, DaemonMsg, Grid, Origin, Secret, Via, MAGIC, VERSION,
};
use haetty_proto::{Client, Role};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn frame(body: &[u8]) -> Vec<u8> {
    let mut v = (body.len() as u32).to_le_bytes().to_vec();
    v.extend_from_slice(body);
    v
}

fn hello(role: Role, version: u32, magic: [u8; 4]) -> Vec<u8> {
    let m = ClientMsg::Hello { magic, version, role, name: "fuzz".into(), via: Via::Direct };
    frame(&postcard::to_stdvec(&m).unwrap())
}

enum Ended {
    Found,
    Closed,
    TimedOut,
    Error(String),
}

impl std::fmt::Display for Ended {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ended::Found => f.write_str("found"),
            Ended::Closed => f.write_str("closed"),
            Ended::TimedOut => f.write_str("time over"),
            Ended::Error(e) => write!(f, "error: {e}"),
        }
    }
}

#[cfg(unix)]
fn poke(ep: &Endpoint, bytes: &[u8]) -> Vec<u8> {
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(&ep.0) else { return vec![] };
    let _ = s.set_read_timeout(Some(Duration::from_millis(30)));
    let _ = s.write_all(bytes);
    let mut out = vec![];
    let mut buf = [0u8; 4096];
    while let Ok(n) = s.read(&mut buf) {
        if n == 0 || out.len() > 1 << 20 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
    }
    out
}

#[cfg(unix)]
fn answers(ep: &Endpoint, bytes: &[u8], last: impl Fn(&DaemonMsg) -> bool) -> (Vec<DaemonMsg>, Ended) {
    let mut s = match std::os::unix::net::UnixStream::connect(&ep.0) {
        Ok(s) => s,
        Err(e) => return (vec![], Ended::Error(e.to_string())),
    };
    if let Err(e) = s.write_all(bytes) {
        return (vec![], Ended::Error(e.to_string()));
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut replies = vec![];
    loop {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return (replies, Ended::TimedOut);
        };
        if left.is_zero() {
            return (replies, Ended::TimedOut);
        }
        let _ = s.set_read_timeout(Some(left));
        match read_msg::<DaemonMsg>(&mut s) {
            Ok(m) => {
                let done = last(&m);
                replies.push(m);
                if done {
                    return (replies, Ended::Found);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                return (replies, Ended::Closed);
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                return (replies, Ended::TimedOut);
            }
            Err(e) => return (replies, Ended::Error(e.to_string())),
        }
    }
}

#[cfg(windows)]
fn poke(ep: &Endpoint, bytes: &[u8]) -> Vec<u8> {
    let Dial::Connected(mut s) = dial(ep, Duration::from_secs(5)) else { return vec![] };
    let _ = s.write_all(bytes);
    let Ok(mut r) = s.try_clone() else { return vec![] };
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = r.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut out = vec![];
    while let Ok(chunk) = rx.recv_timeout(Duration::from_millis(30)) {
        out.extend_from_slice(&chunk);
        if out.len() > 1 << 20 {
            break;
        }
    }
    s.shutdown();
    let _ = reader.join();
    out
}

#[cfg(windows)]
fn answers(ep: &Endpoint, bytes: &[u8], last: impl Fn(&DaemonMsg) -> bool) -> (Vec<DaemonMsg>, Ended) {
    let mut s = match dial(ep, Duration::from_secs(5)) {
        Dial::Connected(s) => s,
        other => return (vec![], Ended::Error(format!("dial: {other:?}"))),
    };
    if let Err(e) = s.write_all(bytes) {
        return (vec![], Ended::Error(e.to_string()));
    }
    let mut r = match s.try_clone() {
        Ok(r) => r,
        Err(e) => return (vec![], Ended::Error(e.to_string())),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || loop {
        match read_msg::<DaemonMsg>(&mut r) {
            Ok(m) => {
                if tx.send(Ok(m)).is_err() {
                    break;
                }
            }
            Err(e) => {
                let _ = tx.send(Err(e));
                break;
            }
        }
    });
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut replies = vec![];
    let ended = loop {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            break Ended::TimedOut;
        };
        match rx.recv_timeout(left) {
            Ok(Ok(m)) => {
                let done = last(&m);
                replies.push(m);
                if done {
                    break Ended::Found;
                }
            }
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break Ended::Closed;
            }
            Ok(Err(e)) => break Ended::Error(e.to_string()),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break Ended::TimedOut,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break Ended::Closed,
        }
    };
    drop(rx);
    s.shutdown();
    let _ = reader.join();
    (replies, ended)
}

fn spec() -> CreateSpec {
    let (program, args) = haetty_testkit::platform::shell(haetty_testkit::platform::os(
        "stty -isig raw; i=0; while :; do echo n$i; i=$((i+1)); sleep 0.05; done",
        "[Console]::TreatControlCAsInput = $true; for ($i = 0; ; $i++) { \"n$i\"; Start-Sleep -Milliseconds 50 }",
    ));
    CreateSpec {
        program,
        args,
        cwd: None,
        env: vec![],
        size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
        scrollback_limit: 100_000,
        default_fg: [200, 200, 200],
        default_bg: [20, 20, 20],
        palette: vec![],
        cursor_color: None,
        claude_integration: false,
        shell_integration: false,
        ide_integration: false,
        program_status: false,
        engine: String::new(),
    }
}

fn alive(ep: &Endpoint, s: &haetty_proto::RemoteSession, what: &str) {
    let c = Client::connect(ep, Role::Observe, "check").unwrap_or_else(|e| panic!("{what}: daemon gone: {e}"));
    let list = c.list_sessions().unwrap_or_else(|e| panic!("{what}: list: {e}"));
    assert_eq!(list.iter().filter(|s| s.state != haetty_proto::SessionState::Held).count(), 1, "{what}");
    let before = s.handle.snapshot().map(|x| x.text()).unwrap_or_default();
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let _ = s.events.recv_timeout(Duration::from_millis(50));
        let now = s.handle.snapshot().map(|x| x.text()).unwrap_or_default();
        if now != before {
            return;
        }
        assert!(Instant::now() < end, "{what}: the session's output stopped");
    }
}

#[test]
fn malformed_connections_drop_alone_and_the_daemon_keeps_serving() {
    let dir = haetty_testkit::run_dir("ipcfuzz");
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.join("claude"));
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let _d = haetty_daemon::spawn(cfg);
    let end = Instant::now() + Duration::from_secs(30);
    let victim = loop {
        match Client::connect(&ep, Role::Control, "victim") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    };
    let id = victim.create(spec()).unwrap();
    let s = victim.attach(&id, None).unwrap();
    let mut r = Rng(0x0000_ddb1_a5e5);
    let t0 = Instant::now();

    for len in [u32::MAX, (32 << 20) + 1, 0, 3] {
        poke(&ep, &len.to_le_bytes());
    }
    poke(&ep, &[0x10, 0, 0]);
    alive(&ep, &s, "bad length prefixes");

    for (v, m) in [(VERSION - 1, MAGIC), (VERSION + 1, MAGIC), (u32::MAX, MAGIC), (VERSION, *b"XXXX")] {
        let (replies, ended) = answers(&ep, &hello(Role::Control, v, m), |r| matches!(r, DaemonMsg::Refused { .. }));
        assert!(
            matches!(ended, Ended::Found) && matches!(replies.as_slice(), [DaemonMsg::Refused { .. }]),
            "version {v} ended ({ended}) with {replies:?}"
        );
    }
    alive(&ep, &s, "version mismatch");

    for i in 0..300 {
        let body: Vec<u8> = (0..r.below(2048)).map(|_| r.below(256) as u8).collect();
        let mut bytes = if i % 2 == 0 { vec![] } else { hello(Role::Control, VERSION, MAGIC) };
        bytes.extend(frame(&body));
        poke(&ep, &bytes);
    }
    alive(&ep, &s, "random frames");

    for v in [23u8, 24, 100, 127, 255] {
        let mut bytes = hello(Role::Control, VERSION, MAGIC);
        bytes.extend(frame(&[v, 1, 2, 3]));
        poke(&ep, &bytes);
    }
    let mut cut = hello(Role::Control, VERSION, MAGIC);
    cut.extend_from_slice(&100u32.to_le_bytes());
    cut.extend_from_slice(&[1, 2, 3]);
    poke(&ep, &cut);
    alive(&ep, &s, "unknown kinds and truncated frames");

    let base: Vec<ClientMsg> = vec![
        ClientMsg::Paste { session: id.clone(), text: Secret("hello".into()), origin: Origin::Program },
        ClientMsg::Write { session: id.clone(), bytes: Secret(b"abc".to_vec()), origin: Origin::Program },
        ClientMsg::Resize { session: id.clone(), size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 } },
        ClientMsg::Focus { session: id.clone(), focused: true },
        ClientMsg::Attach { session: id.clone() },
        ClientMsg::Detach { session: id.clone() },
        ClientMsg::GetEdit { session: id.clone(), id: None },
        ClientMsg::ListSessions,
        ClientMsg::Sync,
        ClientMsg::Relay { host: "pauli".into(), on: true },
        ClientMsg::Relay { host: "pauli".into(), on: false },
        ClientMsg::RelayResult { id: 1, result: Ok(2) },
        ClientMsg::RelayResult { id: 1, result: Err("pauli: refused".into()) },
        ClientMsg::SetReceive { session: Some(id.clone()), host: Some("pauli".into()), on: false },
        ClientMsg::SetReceive { session: None, host: None, on: true },
        ClientMsg::SetReceive { session: None, host: Some("pauli".into()), on: false },
        ClientMsg::SendMessage {
            req: 1,
            from: Some(id.clone()),
            from_name: "t1".into(),
            to: Some("t3".into()),
            ask: true,
            text: Secret("hello".into()),
            host: Some("pauli".into()),
            depth: 2,
        },
        ClientMsg::CreateHeld { req: 1, spec: spec(), by: "fuzz".into() },
        ClientMsg::StartHeld { session: id.clone(), origin: Origin::Human },
        ClientMsg::StartHeld { session: id.clone(), origin: Origin::Program },
    ];
    for i in 0..600 {
        let m = &base[i % base.len()];
        let mut body = postcard::to_stdvec(m).unwrap();
        for _ in 0..1 + r.below(6) {
            if body.len() > 1 {
                let at = 1 + r.below(body.len() - 1);
                match r.below(3) {
                    0 => body[at] = r.below(256) as u8,
                    1 => body.insert(at, r.below(256) as u8),
                    _ => body.truncate(at),
                }
            }
        }
        let mut bytes = hello(*[&Role::Control, &Role::Observe, &Role::Task][i % 3], VERSION, MAGIC);
        bytes.extend(frame(&body));
        poke(&ep, &bytes);
    }
    alive(&ep, &s, "mutated messages");
    let hostile: Vec<ClientMsg> = vec![
        ClientMsg::Relay { host: String::new(), on: true },
        ClientMsg::Relay { host: "-x".into(), on: true },
        ClientMsg::Relay { host: "a".repeat(100_000), on: true },
        ClientMsg::Relay { host: "a b\u{1b}".into(), on: false },
        ClientMsg::RelayResult { id: u64::MAX, result: Ok(u64::MAX) },
        ClientMsg::RelayResult { id: 0, result: Err("x".repeat(100_000)) },
        ClientMsg::SetReceive { session: None, host: None, on: false },
        ClientMsg::SetReceive { session: Some(id.clone()), host: Some("pauli".into()), on: true },
        ClientMsg::SetReceive { session: None, host: Some("a".repeat(100_000)), on: false },
        ClientMsg::SetReceive { session: Some("nope".into()), host: None, on: false },
        ClientMsg::SendMessage {
            req: 7,
            from: None,
            from_name: "x".repeat(100_000),
            to: None,
            ask: true,
            text: Secret(String::new()),
            host: Some("pauli".into()),
            depth: u8::MAX,
        },
        ClientMsg::SendMessage {
            req: 8,
            from: Some("nope".into()),
            from_name: String::new(),
            to: Some(String::new()),
            ask: false,
            text: Secret("x".repeat(1 << 20)),
            host: Some("-".into()),
            depth: 0,
        },
        ClientMsg::SendMessage {
            req: 9,
            from: None,
            from_name: "t1".into(),
            to: Some("t3".into()),
            ask: false,
            text: Secret("hi".into()),
            host: Some("pauli".into()),
            depth: 1,
        },
    ];
    for (i, m) in hostile.iter().enumerate() {
        for role in [Role::Control, Role::Observe, Role::Report] {
            let mut bytes = hello(role, VERSION, MAGIC);
            bytes.extend(frame(&postcard::to_stdvec(m).unwrap()));
            bytes.extend(frame(&postcard::to_stdvec(&ClientMsg::Sync).unwrap()));
            let (replies, ended) = answers(&ep, &bytes, |r| matches!(r, DaemonMsg::Synced));
            assert!(
                matches!(ended, Ended::Found) && replies.iter().any(|r| matches!(r, DaemonMsg::Synced)),
                "message {i} as {role:?} ended ({ended}) with {replies:?}"
            );
            if i == 12 && role == Role::Control {
                assert!(
                    matches!(
                        replies.as_slice(),
                        [
                            DaemonMsg::Welcome { .. },
                            DaemonMsg::MessageResult { req: 9, result: Err(_) },
                            DaemonMsg::Synced,
                        ]
                    ),
                    "message {i} as {role:?} order ({ended}): {replies:?}"
                );
            }
        }
    }
    alive(&ep, &s, "hostile messages of the machine-to-machine kind");
    let c = Client::connect(&ep, Role::Control, "sizes").unwrap();
    let h = c.attach(&id, None).unwrap();
    for (cols, rows) in [(0u16, 0u16), (1, 1), (u16::MAX, u16::MAX), (1000, 3)] {
        h.handle.resize(haetty_core::GridSize::new(cols, rows));
    }
    h.handle.resize(haetty_core::GridSize::new(40, 8));
    alive(&ep, &s, "extreme sizes");
    eprintln!("ipcfuzz: {} connections in {:?}", 4 + 1 + 4 + 300 + 6 + 600, t0.elapsed());
    let Dial::Connected(mut ok) = dial(&ep, Duration::from_secs(5)) else { panic!("no connection to the daemon") };
    ok.write_all(&hello(Role::Observe, VERSION, MAGIC)).unwrap();
    let w: DaemonMsg = read_msg(&mut ok).unwrap();
    assert!(matches!(w, DaemonMsg::Welcome { .. }), "{w:?}");
    write_msg(&mut ok, &ClientMsg::ListSessions).unwrap();
    let l: DaemonMsg = read_msg(&mut ok).unwrap();
    assert!(
        matches!(l, DaemonMsg::Sessions(ref v) if v.iter().filter(|s| s.state != haetty_proto::SessionState::Held).count() == 1),
        "{l:?}"
    );
    haetty_testkit::remove_dir_all(&dir);
}
