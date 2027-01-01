mod common;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{endpoint, spec, TestDaemon};
use haetty_core::{KeyInput, MouseAction, MouseButton, MouseInput, SessionEvent};
use haetty_proto::paths::Endpoint;
use haetty_proto::transport::{Listener, Stream};
use haetty_proto::wire::{
    read_msg, write_msg, Attention, ClientMsg, DaemonMsg, Origin, Role, Secret, Via, WireMouse, MAGIC, VERSION,
};
use haetty_proto::{Client, ConnectError};
use sock::{dial_from, reset, small_receive_buffer};

const SERVER: &str = "127.0.0.2";
const LOGIN: &str = "someone@example.com";
const DISPLAY: &str = "Someone Real";
const ALLOWED: &str = "kramers, sharedbox, otheruser, taggedbox, nobody-else";

enum Fixture {
    Json(String),
    Status(u16),
    Silent,
    Garbage,
}

fn whois(name: &str, user: u64, profile: u64, sharer: u64, tagged: bool) -> Fixture {
    whois_id(name, &format!("n{name}CNTRL"), user, profile, sharer, tagged)
}

fn whois_id(name: &str, stable_id: &str, user: u64, profile: u64, sharer: u64, tagged: bool) -> Fixture {
    let tags = if tagged { r#"["tag:server"]"# } else { "null" };
    Fixture::Json(format!(
        r#"{{"Node":{{"ID":9,"StableID":"{stable_id}","Name":"{name}.tail1.ts.net.","User":{user},"Sharer":{sharer},"Tags":{tags}}},"UserProfile":{{"ID":{profile},"LoginName":"{LOGIN}","DisplayName":"{DISPLAY}"}},"CapMap":{{"x":[]}}}}"#
    ))
}

fn status_json(backend: &str, tun: bool, tags: bool) -> String {
    let tags = if tags { r#"["tag:server"]"# } else { "null" };
    format!(
        r#"{{"BackendState":"{backend}","TUN":{tun},"TailscaleIPs":["100.64.0.1"],"Self":{{"UserID":7,"TailscaleIPs":["100.64.0.1"],"Tags":{tags}}}}}"#
    )
}

fn standard_fixtures() -> HashMap<String, Fixture> {
    let mut f = HashMap::new();
    f.insert("127.0.0.3".into(), whois("kramers", 7, 7, 0, false));
    f.insert("127.0.0.4".into(), whois("sharedbox", 7, 7, 9, false));
    f.insert("127.0.0.5".into(), whois("otheruser", 8, 8, 0, false));
    f.insert("127.0.0.6".into(), whois("taggedbox", 7, 7, 0, true));
    f.insert("127.0.0.8".into(), Fixture::Status(403));
    f.insert("127.0.0.9".into(), Fixture::Silent);
    f.insert("127.0.0.10".into(), Fixture::Garbage);
    f.insert("127.0.0.11".into(), whois("stranger", 7, 7, 0, false));
    f.insert("127.0.0.12".into(), whois_id("kramers", "nReAddedKramersCNTRL", 7, 7, 0, false));
    f.insert("127.0.0.13".into(), whois("viewer", 7, 7, 0, false));
    f.insert("127.0.0.14".into(), whois("writer", 7, 7, 0, false));
    f
}

fn localapi_path(dir: &Path, name: &str) -> PathBuf {
    if cfg!(windows) {
        let run = dir.file_name().unwrap().to_string_lossy();
        format!(r"\\.\pipe\haetty-test-localapi-{name}-{run}-{}", std::process::id()).into()
    } else {
        dir.join("rt").join(format!("{name}.sock"))
    }
}

struct Api {
    path: PathBuf,
    asked: Arc<Mutex<Vec<String>>>,
    status: Arc<Mutex<String>>,
}

fn fake_localapi(dir: &Path, status: String, fixtures: HashMap<String, Fixture>) -> Api {
    let path = localapi_path(dir, "ts");
    let listener = Listener::bind(&Endpoint(path.clone())).unwrap();
    let asked = Arc::new(Mutex::new(vec![]));
    let seen = asked.clone();
    let fixtures = Arc::new(fixtures);
    let status = Arc::new(Mutex::new(status));
    let now = status.clone();
    std::thread::spawn(move || {
        while let Ok(conn) = listener.accept() {
            let status = now.lock().unwrap().clone();
            let (fixtures, seen) = (fixtures.clone(), seen.clone());
            std::thread::spawn(move || answer(conn, &status, &fixtures, &seen));
        }
    });
    Api { path, asked, status }
}

fn answer(mut conn: Stream, status: &str, fixtures: &HashMap<String, Fixture>, seen: &Mutex<Vec<String>>) {
    let mut raw = vec![];
    let mut buf = [0u8; 1024];
    while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
        match conn.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
        }
    }
    let text = String::from_utf8_lossy(&raw).to_string();
    let lower = text.to_lowercase();
    let line = text.lines().next().unwrap_or_default().to_string();
    let target = line.split(' ').nth(1).unwrap_or_default().to_string();
    let clean =
        lower.contains("host: local-tailscaled.sock\r\n") && !lower.contains("referer") && !lower.contains("origin");
    seen.lock().unwrap().push(format!("{} {}", if clean { "ok" } else { "BAD-HEADERS" }, target));
    let reply = |conn: &mut Stream, code: u16, body: &str| {
        let head = format!(
            "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = conn.write_all(head.as_bytes());
        let _ = conn.write_all(body.as_bytes());
        if cfg!(windows) {
            let _ = conn.read(&mut [0u8; 16]);
        }
    };
    if !clean {
        return reply(&mut conn, 403, "bad headers");
    }
    if target.starts_with("/localapi/v0/status") {
        return reply(&mut conn, 200, status);
    }
    let Some(addr) = target.strip_prefix("/localapi/v0/whois?addr=") else { return reply(&mut conn, 404, "no") };
    let ip = addr.rsplit_once(':').map_or(addr, |(ip, _)| ip);
    match fixtures.get(ip) {
        Some(Fixture::Json(j)) => reply(&mut conn, 200, j),
        Some(Fixture::Status(c)) => reply(&mut conn, *c, "denied"),
        Some(Fixture::Garbage) => reply(&mut conn, 200, "{not json"),
        Some(Fixture::Silent) => std::thread::sleep(Duration::from_secs(4)),
        None => reply(&mut conn, 404, "no match for IP:port"),
    }
}

const HOLD: &str = "127.0.0.77";

fn reserve_port() -> (u16, std::net::TcpListener) {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    let seed = nanos
        .wrapping_add(std::process::id().wrapping_mul(7919))
        .wrapping_add(NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst).wrapping_mul(104_729));
    for step in 0..12_000u32 {
        let port = 20_000 + (seed.wrapping_add(step) % 12_000) as u16;
        let Ok(hold) = std::net::TcpListener::bind((HOLD, port)) else { continue };
        if std::net::TcpListener::bind((SERVER, port)).is_ok() {
            return (port, hold);
        }
    }
    panic!("no port between 20000 and 31999 is free on {SERVER} and unclaimed on {HOLD}");
}

struct Rig {
    dir: PathBuf,
    api: Option<Api>,
    daemon: TestDaemon,
    port: u16,
    log: PathBuf,
    ep: Endpoint,
    _port_held: std::net::TcpListener,
}

struct Plan<'a> {
    name: &'a str,
    status: String,
    config: String,
    socket_missing: bool,
    daemon_env: Vec<(&'a str, &'a str)>,
}

impl<'a> Plan<'a> {
    fn new(name: &'a str) -> Plan<'a> {
        Plan {
            name,
            status: status_json("Running", true, false),
            config: format!("tailnet-listen = on\ntailnet-allow = {ALLOWED}\n"),
            socket_missing: false,
            daemon_env: vec![],
        }
    }
}

fn start(plan: Plan) -> Rig {
    let dir = haetty_testkit::run_dir(plan.name);
    let ep = endpoint(&dir, plan.name);
    let (port, port_held) = reserve_port();
    let api = fake_localapi(&dir, plan.status.clone(), standard_fixtures());
    let socket = if plan.socket_missing { localapi_path(&dir, "missing") } else { api.path.clone() };
    let config = dir.join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(config.join("config"), format!("{}tailnet-port = {port}\n", plan.config)).unwrap();
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let log = dir.join("daemon.log");
    let (home_s, xdg, claude) = (home.clone(), home.join(".config"), dir.join("claude-config"));
    let mut set: Vec<(&str, &std::ffi::OsStr)> = vec![
        ("HOME", home_s.as_os_str()),
        ("XDG_CONFIG_HOME", xdg.as_os_str()),
        ("CLAUDE_CONFIG_DIR", claude.as_os_str()),
        ("HAETTY_CONFIG_DIR", config.as_os_str()),
        ("HAETTY_TEST_TMP", haetty_testkit::root().as_os_str()),
        ("HAETTY_TEST_LOCALAPI", socket.as_os_str()),
        ("HAETTY_TEST_TAILNET_ADDRS", std::ffi::OsStr::new(SERVER)),
        ("HAETTY_LOG", std::ffi::OsStr::new("info")),
        ("HAETTY_LOG_FILE", log.as_os_str()),
    ];
    for (k, v) in &plan.daemon_env {
        set.push((k, std::ffi::OsStr::new(v)));
    }
    let daemon = common::daemon_env(&dir, &ep, &["NoDefaultCurrentDirectoryInExePath"], &set);
    Rig { dir, api: Some(api), daemon, port, log, ep, _port_held: port_held }
}

impl Rig {
    fn log(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    fn wait_log(&self, needle: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while !self.log().contains(needle) {
            assert!(Instant::now() < end, "no {needle:?} in the daemon's log:\n{}", self.log());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn listening(&self) {
        self.wait_log("tailnet: listening on 1 address(es)");
    }

    fn refusals(&self) -> Vec<String> {
        self.log().lines().filter(|l| l.contains("tailnet: refused")).map(str::to_string).collect()
    }

    fn local(&self) -> Client {
        common::connect(&self.ep, "tailnet-test")
    }

    fn dial(&self, src: &str) -> TcpStream {
        dial_from(src, SocketAddr::new(SERVER.parse().unwrap(), self.port)).unwrap_or_else(|e| panic!("{src}: {e}"))
    }

    fn hello(&self, src: &str, role: Role, version: u32) -> (TcpStream, DaemonMsg) {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let mut s = self.dial(src);
            s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
            let msg = ClientMsg::Hello { magic: MAGIC, version, role, name: "tailnet-test".into(), via: Via::Direct };
            let _ = write_msg(&mut s, &msg);
            let answer = read_msg::<DaemonMsg>(&mut s).ok();
            match answer {
                Some(answer) => return (s, answer),
                None if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
                None => return (s, DaemonMsg::Refused { reason: "read: no answer in 30 s".into() }),
            }
        }
    }

    fn refused_with(&self, src: &str, role: Role) -> String {
        match self.hello(src, role, VERSION).1 {
            DaemonMsg::Refused { reason } => reason,
            other => panic!("{src} as {role:?}: {other:?}"),
        }
    }

    fn welcomed(&self, src: &str, role: Role) -> TcpStream {
        match self.hello(src, role, VERSION) {
            (s, DaemonMsg::Welcome { .. }) => s,
            (_, other) => panic!("{src} as {role:?}: {other:?}\n{}", self.log()),
        }
    }

    fn over(&self, src: &str) -> Client {
        self.over_or_refused(src).unwrap_or_else(|e| panic!("{src}: {e}"))
    }

    fn over_or_refused(&self, src: &str) -> Result<Client, ConnectError> {
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            let s = self.dial(src);
            s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
            match Client::over(Stream::tcp(s).unwrap(), Role::Control, "tailnet-test") {
                Err(ConnectError::Io(_)) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
                other => return other,
            }
        }
    }
}

#[cfg(unix)]
mod sock {
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::os::fd::AsRawFd;

    pub fn dial_from(src: &str, dst: SocketAddr) -> std::io::Result<TcpStream> {
        use std::os::fd::FromRawFd;
        let SocketAddr::V4(dst) = dst else { return Err(std::io::Error::other("v4 only")) };
        let src: Ipv4Addr = src.parse().unwrap();
        let sockaddr = |ip: Ipv4Addr, port: u16| libc::sockaddr_in {
            sin_family: libc::AF_INET as libc::sa_family_t,
            sin_port: port.to_be(),
            sin_addr: libc::in_addr { s_addr: u32::from(ip).to_be() },
            sin_zero: [0; 8],
        };
        let size = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
        unsafe {
            let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0);
            if fd < 0 {
                return Err(std::io::Error::last_os_error());
            }
            let (from, to) = (sockaddr(src, 0), sockaddr(*dst.ip(), dst.port()));
            if libc::bind(fd, &from as *const _ as *const libc::sockaddr, size) < 0
                || libc::connect(fd, &to as *const _ as *const libc::sockaddr, size) < 0
            {
                let e = std::io::Error::last_os_error();
                libc::close(fd);
                return Err(e);
            }
            Ok(TcpStream::from_raw_fd(fd))
        }
    }

    pub fn reset(s: TcpStream) {
        let linger = libc::linger { l_onoff: 1, l_linger: 0 };
        let size = std::mem::size_of::<libc::linger>() as libc::socklen_t;
        let set = unsafe {
            libc::setsockopt(
                s.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_LINGER,
                &linger as *const _ as *const libc::c_void,
                size,
            )
        };
        assert_eq!(set, 0, "{}", std::io::Error::last_os_error());
        drop(s);
    }

    pub fn small_receive_buffer(s: &TcpStream) {
        let small: libc::c_int = 4096;
        let size = std::mem::size_of::<libc::c_int>() as libc::socklen_t;
        let set = unsafe {
            libc::setsockopt(
                s.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVBUF,
                &small as *const _ as *const libc::c_void,
                size,
            )
        };
        assert_eq!(set, 0);
    }
}

#[cfg(windows)]
mod sock {
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::os::windows::io::{AsRawSocket, FromRawSocket};

    use windows_sys::Win32::Networking::WinSock::{
        bind, closesocket, connect, setsockopt, WSAGetLastError, WSASocketW, AF_INET, INVALID_SOCKET, IN_ADDR,
        IN_ADDR_0, LINGER, SOCKADDR, SOCKADDR_IN, SOCKET, SOCK_STREAM, SOL_SOCKET, SO_LINGER, SO_RCVBUF,
        WSA_FLAG_NO_HANDLE_INHERIT, WSA_FLAG_OVERLAPPED,
    };

    fn last_error() -> std::io::Error {
        std::io::Error::from_raw_os_error(unsafe { WSAGetLastError() })
    }

    pub fn dial_from(src: &str, dst: SocketAddr) -> std::io::Result<TcpStream> {
        let SocketAddr::V4(dst) = dst else { return Err(std::io::Error::other("v4 only")) };
        let src: Ipv4Addr = src.parse().unwrap();
        let sockaddr = |ip: Ipv4Addr, port: u16| SOCKADDR_IN {
            sin_family: AF_INET,
            sin_port: port.to_be(),
            sin_addr: IN_ADDR { S_un: IN_ADDR_0 { S_addr: u32::from(ip).to_be() } },
            sin_zero: [0; 8],
        };
        let size = std::mem::size_of::<SOCKADDR_IN>() as i32;
        let flags = WSA_FLAG_OVERLAPPED | WSA_FLAG_NO_HANDLE_INHERIT;
        unsafe {
            let s = WSASocketW(AF_INET as i32, SOCK_STREAM, 0, std::ptr::null(), 0, flags);
            if s == INVALID_SOCKET {
                return Err(last_error());
            }
            let (from, to) = (sockaddr(src, 0), sockaddr(*dst.ip(), dst.port()));
            if bind(s, &from as *const _ as *const SOCKADDR, size) != 0
                || connect(s, &to as *const _ as *const SOCKADDR, size) != 0
            {
                let e = last_error();
                closesocket(s);
                return Err(e);
            }
            Ok(TcpStream::from_raw_socket(s as _))
        }
    }

    fn set<T>(s: &TcpStream, name: i32, value: &T) {
        let size = std::mem::size_of::<T>() as i32;
        let set =
            unsafe { setsockopt(s.as_raw_socket() as SOCKET, SOL_SOCKET, name, value as *const T as *const u8, size) };
        assert_eq!(set, 0, "{}", last_error());
    }

    pub fn reset(s: TcpStream) {
        set(&s, SO_LINGER, &LINGER { l_onoff: 1, l_linger: 0 });
        drop(s);
    }

    pub fn small_receive_buffer(s: &TcpStream) {
        set(s, SO_RCVBUF, &4096i32);
    }
}

fn run(unix: &str, windows: &str) -> haetty_proto::wire::CreateSpec {
    let (program, args) = haetty_testkit::platform::shell(haetty_testkit::platform::os(unix, windows));
    spec(&program, &args.iter().map(String::as_str).collect::<Vec<_>>())
}

fn waiting() -> haetty_proto::wire::CreateSpec {
    run("sleep 30", "Start-Sleep 30")
}

fn assert_refusal_line(line: &str, node: &str, reason: &str) {
    let tail = line.split("tailnet: refused").nth(1).unwrap();
    assert_eq!(tail, format!(" ({node}): {reason}"), "{line}");
}

fn assert_no_identity_in(rig: &Rig) {
    let log = rig.log();
    for secret in
        [LOGIN, DISPLAY, "127.0.0.3", "127.0.0.4", "127.0.0.5", "127.0.0.6", "127.0.0.9", "CapMap", "100.64.0.1"]
    {
        assert!(!log.contains(secret), "the log names {secret:?}:\n{log}");
    }
}

#[test]
fn a_node_of_my_user_that_is_allowed_gets_a_welcome_and_its_input_reaches_a_shell() {
    let rig = start(Plan::new("ts-same-user"));
    rig.listening();
    let c = rig.over("127.0.0.3");
    let id = c
        .create(run("read x; echo GOT-$x; sleep 20", "$x = [Console]::ReadLine(); \"GOT-$x\"; Start-Sleep 20"))
        .unwrap();
    let s = c.attach(&id, None).unwrap();
    s.handle.write(Origin::Human, b"hello\r".to_vec());
    let end = Instant::now() + Duration::from_secs(30);
    let mut seen = false;
    while Instant::now() < end && !seen {
        let _ = s.events.recv_timeout(Duration::from_millis(100));
        seen = s.handle.snapshot().is_some_and(|snap| snap.text().contains("GOT-hello"));
    }
    assert!(seen, "the shell got the input over the tailnet");
    assert!(rig.log().contains("connected as Control through the tailnet (kramers)"), "{}", rig.log());
    assert!(rig.refusals().is_empty(), "{:?}", rig.refusals());
    let status = std::process::Command::new(common::bin())
        .arg("status")
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &rig.ep.0)
        .env("HAETTY_CONFIG_DIR", rig.dir.join("config"))
        .env("HAETTY_STATE_DIR", rig.dir.join("state"))
        .env("XDG_RUNTIME_DIR", rig.dir.join("rt"))
        .env("HAETTY_TEST_TMP", haetty_testkit::root())
        .env("HAETTY_TEST_LOCALAPI", &rig.api.as_ref().unwrap().path)
        .env("HAETTY_TEST_TAILNET_ADDRS", SERVER)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&status.stdout).to_string();
    let line = format!("tailnet listener: listening on 1 address(es), port {}, 5 node(s) allowed", rig.port);
    assert!(text.lines().any(|l| l == line), "{text}");
    let asked = rig.api.as_ref().unwrap().asked.lock().unwrap().clone();
    assert!(
        asked.iter().all(|a| a.starts_with("ok ")),
        "the requests carry the LocalAPI host and no Referer or Origin: {asked:?}"
    );
    assert!(asked.iter().any(|a| a.contains("whois?addr=127.0.0.3:")), "{asked:?}");
}

#[test]
fn nothing_listens_on_loopback_or_the_machine_s_other_addresses() {
    let rig = start(Plan::new("ts-bind"));
    rig.listening();
    let refused = |ip: &str| {
        TcpStream::connect_timeout(&SocketAddr::new(ip.parse().unwrap(), rig.port), Duration::from_secs(2)).is_err()
    };
    assert!(refused("127.0.0.1"), "127.0.0.1:PORT");
    assert!(refused("127.0.0.3"), "another address of the loopback range");
    if let Ok(u) = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|u| u.connect("192.0.2.1:9").map(|_| u)) {
        if let Ok(own) = u.local_addr() {
            if !own.ip().is_loopback() && !own.ip().is_unspecified() {
                assert!(refused(&own.ip().to_string()), "the machine's address {}", "of the default route");
            }
        }
    }
    drop(rig.welcomed("127.0.0.3", Role::Control));
}

#[test]
fn every_kind_of_peer_that_is_not_the_person_s_allowed_node_is_refused_with_its_reason() {
    let rig = start(Plan::new("ts-refusals"));
    rig.listening();
    for (src, reason, node) in [
        ("127.0.0.4", "shared", "sharedbox"),
        ("127.0.0.5", "other user", "otheruser"),
        ("127.0.0.6", "tagged", "taggedbox"),
        ("127.0.0.11", "not allowed", "stranger"),
        ("127.0.0.7", "whois failed", "unknown"),
        ("127.0.0.8", "whois failed", "unknown"),
        ("127.0.0.9", "whois failed", "unknown"),
        ("127.0.0.10", "whois failed", "unknown"),
    ] {
        let got = rig.refused_with(src, Role::Control);
        assert_eq!(got, reason, "{src}\nLOG:\n{}", rig.log());
        let end = Instant::now() + Duration::from_secs(30);
        while !rig.refusals().iter().any(|l| l.ends_with(&format!(" ({node}): {reason}"))) {
            assert!(Instant::now() < end, "{src}: no line for {node} {reason}: {:?}", rig.refusals());
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    assert_eq!(rig.refused_with(SERVER, Role::Control), "own address", "a connection from this node's own address");
    for line in rig.refusals() {
        let tail = line.split("tailnet: refused").nth(1).unwrap();
        let (node, reason) = tail.trim().strip_prefix('(').unwrap().split_once("): ").unwrap();
        assert!(node.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), "{line}");
        assert!(
            ["shared", "other user", "tagged", "not allowed", "whois failed", "own address"].contains(&reason),
            "{line}"
        );
    }
    assert_refusal_line(&rig.refusals()[0], "sharedbox", "shared");
    assert_no_identity_in(&rig);
}

#[test]
fn a_socket_that_is_missing_makes_no_listener_and_one_line() {
    let mut plan = Plan::new("ts-no-socket");
    plan.socket_missing = true;
    let rig = start(plan);
    rig.wait_log("tailnet: not listening: tailscaled is not reachable");
    assert!(TcpStream::connect_timeout(&SocketAddr::new(SERVER.parse().unwrap(), rig.port), Duration::from_secs(1))
        .is_err());
    assert_eq!(rig.log().matches("tailnet: not listening").count(), 1);
}

#[test]
fn a_node_that_is_not_ready_has_no_listener_and_says_why() {
    for (name, status, config, why) in [
        ("ts-tun-off", status_json("Running", false, false), None, "userspace networking"),
        ("ts-self-tagged", status_json("Running", true, true), None, "this node is tagged"),
        ("ts-stopped", status_json("Stopped", true, false), None, "not running (Stopped)"),
        (
            "ts-empty-allow",
            status_json("Running", true, false),
            Some("tailnet-listen = on\n"),
            "tailnet-allow is empty",
        ),
    ] {
        let mut plan = Plan::new(name);
        plan.status = status;
        if let Some(c) = config {
            plan.config = c.to_string();
        }
        let rig = start(plan);
        rig.wait_log("tailnet: not listening: ");
        assert!(rig.log().contains(why), "{name}: {}", rig.log());
        let refused =
            TcpStream::connect_timeout(&SocketAddr::new(SERVER.parse().unwrap(), rig.port), Duration::from_secs(1));
        assert!(refused.is_err(), "{name}: something listens");
        assert_eq!(rig.log().matches("tailnet: not listening").count(), 1, "{name}: one line");
    }
}

#[test]
fn an_empty_allow_list_accepts_nobody_even_when_everything_else_is_right() {
    let mut plan = Plan::new("ts-nobody");
    plan.config = "tailnet-listen = on\ntailnet-allow = \n".into();
    let rig = start(plan);
    rig.wait_log("tailnet-allow is empty");
    assert!(TcpStream::connect_timeout(&SocketAddr::new(SERVER.parse().unwrap(), rig.port), Duration::from_secs(1))
        .is_err());
}

#[test]
fn a_node_that_is_not_in_the_allow_list_is_refused_and_a_listed_one_is_not() {
    let mut plan = Plan::new("ts-allow");
    plan.config = "tailnet-listen = on\ntailnet-allow = dirac\n".into();
    let rig = start(plan);
    rig.listening();
    assert_eq!(rig.refused_with("127.0.0.3", Role::Control), "not allowed");
}

#[test]
fn an_entry_pinned_to_a_stable_id_refuses_a_node_that_took_the_same_name_with_another_one() {
    let mut plan = Plan::new("ts-pin");
    plan.config = "tailnet-listen = on\ntailnet-allow = kramers=nkramersCNTRL\n".into();
    let rig = start(plan);
    rig.listening();
    drop(rig.welcomed("127.0.0.3", Role::Control));
    assert_eq!(rig.refused_with("127.0.0.12", Role::Control), "not allowed", "{}", rig.log());
    rig.wait_log("tailnet: refused (kramers): not allowed");
    let lines = rig.refusals();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_refusal_line(&lines[0], "kramers", "not allowed");
    assert!(!rig.log().contains("ReAdded") && !rig.log().contains("CNTRL"), "the log names a StableID:\n{}", rig.log());
    assert_no_identity_in(&rig);
}

#[test]
fn report_is_refused_over_the_tailnet_and_a_version_that_differs_gets_both_versions() {
    let rig = start(Plan::new("ts-report-version"));
    rig.listening();
    let reason = rig.refused_with("127.0.0.3", Role::Report);
    assert_eq!(reason, "Report is not accepted through the tailnet");
    let (_, answer) = rig.hello("127.0.0.3", Role::Control, VERSION + 1);
    let DaemonMsg::Refused { reason } = answer else { panic!("{answer:?}") };
    assert_eq!(reason, haetty_proto::client::version_refusal());
    rig.wait_log("tailnet: refused (kramers): version");
    rig.wait_log("tailnet: refused (kramers): report");
    assert_no_identity_in(&rig);
}

#[test]
fn a_hello_that_claims_the_tailnet_is_refused_on_the_local_socket_and_through_a_bridge() {
    let rig = start(Plan::new("ts-claim"));
    let _ = rig.local();
    let claim = |role| ClientMsg::Hello {
        magic: MAGIC,
        version: VERSION,
        role,
        name: "liar".into(),
        via: Via::Tailnet { node: "kramers".into() },
    };
    let mut s = match haetty_proto::transport::dial(&rig.ep, Duration::from_secs(2)) {
        haetty_proto::transport::Dial::Connected(s) => s,
        _ => panic!("no daemon"),
    };
    write_msg(&mut s, &claim(Role::Control)).unwrap();
    assert!(matches!(read_msg::<DaemonMsg>(&mut s).unwrap(), DaemonMsg::Refused { .. }), "on the local socket");
    let (input, mut to_bridge) = std::io::pipe().unwrap();
    let (from_bridge, output) = std::io::pipe().unwrap();
    let ep = rig.ep.clone();
    let bridge = std::thread::spawn(move || haetty_proto::bridge::serve(input, output, &ep, false, vec![], false));
    write_msg(&mut to_bridge, &claim(Role::Control)).unwrap();
    let mut from_bridge = from_bridge;
    assert!(matches!(read_msg::<DaemonMsg>(&mut from_bridge).unwrap(), DaemonMsg::Refused { .. }), "through a bridge");
    assert!(matches!(bridge.join().unwrap().unwrap(), haetty_proto::bridge::End::Refused(_)));
    let c = rig.local();
    assert!(c.list_sessions().unwrap().is_empty(), "nothing was made of the claim");
}

#[test]
fn a_tailnet_hello_that_claims_a_bridge_is_still_a_tailnet_connection() {
    let rig = start(Plan::new("ts-claim-bridge"));
    rig.listening();
    let mut s = rig.dial("127.0.0.3");
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let via = Via::Bridge { env: Secret(vec![("TS_CLAIMED".into(), "1".into())]) };
    write_msg(&mut s, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::Control, name: "x".into(), via })
        .unwrap();
    assert!(matches!(read_msg::<DaemonMsg>(&mut s).unwrap(), DaemonMsg::Welcome { .. }));
    rig.wait_log("connected as Control through the tailnet (kramers)");
}

#[test]
fn a_session_made_over_the_tailnet_gets_the_daemon_s_environment_not_the_client_s() {
    let mut plan = Plan::new("ts-env");
    plan.daemon_env = vec![("TS_DAEMON_ONLY", "yes")];
    let rig = start(plan);
    rig.listening();
    let out = rig.dir.join("env.txt");
    let unix = format!("env > '{0}.part'; mv '{0}.part' '{0}'; sleep 20", out.display());
    let windows = format!(
        "[IO.File]::WriteAllLines('{0}.part', [string[]](Get-ChildItem Env: | ForEach-Object {{ $_.Name + '=' + \
         $_.Value }})); Move-Item '{0}.part' '{0}'; Start-Sleep 20",
        out.display()
    );
    let c = rig.over("127.0.0.3");
    let mut sp = run(&unix, &windows);
    sp.env = vec![("TS_CLIENT_ONLY".into(), "yes".into()), ("TERM".into(), "dumb".into())];
    c.create(sp).unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    while std::fs::read_to_string(&out).map_or(true, |t| !t.ends_with('\n') || !t.to_uppercase().contains("PATH=")) {
        assert!(Instant::now() < end, "the session wrote no environment");
        std::thread::sleep(Duration::from_millis(50));
    }
    let env = std::fs::read_to_string(&out).unwrap();
    assert!(env.lines().any(|l| l == "TS_DAEMON_ONLY=yes"), "the daemon's own variable is there");
    assert!(!env.contains("TS_CLIENT_ONLY"), "the client's variable is not");
    assert!(
        env.lines().any(|l| l == "COLORTERM=truecolor") && env.lines().any(|l| l == "TERM_PROGRAM=haetty"),
        "{env}"
    );
    assert!(env.lines().any(|l| l == "TERM=xterm-256color"), "the terminal's own TERM wins over the client's");
}

#[test]
fn tailnet_listen_observe_accepts_observe_only_and_an_observer_sees_a_reduced_list() {
    let mut plan = Plan::new("ts-observe");
    plan.config = format!("tailnet-listen = observe\ntailnet-allow = {ALLOWED}\n");
    let rig = start(plan);
    rig.listening();
    let local = rig.local();
    local.create(waiting()).unwrap();
    assert!(!local.list_sessions().unwrap()[0].program.is_empty());
    assert!(rig.refused_with("127.0.0.3", Role::Control).contains("Observe and View only"));
    let mut s = rig.welcomed("127.0.0.3", Role::Observe);
    write_msg(&mut s, &ClientMsg::ListSessions).unwrap();
    let DaemonMsg::Sessions(list) = read_msg::<DaemonMsg>(&mut s).unwrap() else { panic!("no list") };
    assert_eq!(list.len(), 1);
    assert!(list[0].program.is_empty() && list[0].cwd.is_empty() && !list[0].observable, "{:?}", list[0]);
    rig.wait_log("tailnet: refused (kramers): observe only");
}

fn ticking() -> haetty_proto::wire::CreateSpec {
    run(
        "i=0; while :; do i=$((i+1)); echo tick$i; sleep 0.2; done",
        "$i = 0; while ($true) { $i++; \"tick$i\"; Start-Sleep -Milliseconds 200 }",
    )
}

fn frames_within(s: &mut TcpStream, session: &str, wait: Duration) -> (usize, Vec<DaemonMsg>) {
    let limit = s.read_timeout().unwrap();
    let end = Instant::now() + wait;
    let (mut frames, mut other) = (0, vec![]);
    while let Some(left) = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
        s.set_read_timeout(Some(left)).unwrap();
        match read_msg::<DaemonMsg>(s) {
            Ok(DaemonMsg::Frame(f)) if f.session == session => {
                frames += 1;
                write_msg(s, &ClientMsg::NextFrame { session: session.into() }).unwrap();
            }
            Ok(m) => other.push(m),
            Err(_) => break,
        }
    }
    s.set_read_timeout(limit).unwrap();
    (frames, other)
}

#[test]
fn an_observer_over_the_tailnet_attaches_only_observable_sessions_and_stops_when_observing_ends() {
    let mut plan = Plan::new("ts-observe-attach");
    plan.config = format!("tailnet-listen = observe\ntailnet-allow = {ALLOWED}\n");
    let rig = start(plan);
    rig.listening();
    let local = rig.local();
    let hidden = local.create(ticking()).unwrap();
    let shown = local.create(ticking()).unwrap();
    local.set_observable(&shown, true).unwrap();
    let mut s = rig.welcomed("127.0.0.3", Role::Observe);

    write_msg(&mut s, &ClientMsg::Attach { session: hidden.clone() }).unwrap();
    let (frames, other) = frames_within(&mut s, &hidden, Duration::from_secs(3));
    assert_eq!(frames, 0, "a session that is not observable sent frames over the tailnet");
    assert!(other.iter().any(|m| matches!(m, DaemonMsg::Denied { what } if what == "not observable")), "{other:?}");
    assert!(!other.iter().any(|m| matches!(m, DaemonMsg::Claude { .. })), "{other:?}");

    write_msg(&mut s, &ClientMsg::Attach { session: shown.clone() }).unwrap();
    let (frames, _) = frames_within(&mut s, &shown, Duration::from_secs(3));
    assert!(frames >= 2, "an observable session streams: {frames} frame(s)");

    local.set_observable(&shown, false).unwrap();
    frames_within(&mut s, &shown, Duration::from_millis(500));
    write_msg(&mut s, &ClientMsg::NextFrame { session: shown.clone() }).unwrap();
    let (frames, _) = frames_within(&mut s, &shown, Duration::from_secs(3));
    assert_eq!(frames, 0, "frames went on after observing was turned off");
    rig.wait_log("denied not observable");
}

#[test]
fn the_daemon_stays_while_the_listener_is_set_and_the_hello_has_five_seconds() {
    let rig = start(Plan::new("ts-idle"));
    rig.listening();
    std::thread::sleep(Duration::from_secs(12));
    let mut held = vec![];
    for _ in 0..4 {
        let s = rig.dial("127.0.0.3");
        held.push(s);
    }
    std::thread::sleep(Duration::from_millis(500));
    let mut fifth = rig.dial("127.0.0.3");
    fifth.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut b = [0u8; 8];
    let t = Instant::now();
    assert!(matches!(fifth.read(&mut b), Ok(0) | Err(_)), "a fifth connection waiting in admission is closed");
    assert!(t.elapsed() < Duration::from_millis(1500), "at once: {:?}", t.elapsed());
    let t = Instant::now();
    held[0].set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let said = read_msg::<DaemonMsg>(&mut held[0]);
    assert!(matches!(said, Ok(DaemonMsg::Refused { ref reason }) if reason == "expected Hello"), "{said:?}");
    assert!(matches!(held[0].read(&mut b), Ok(0) | Err(_)), "no Hello in 5 s closes the connection");
    assert!(t.elapsed() > Duration::from_secs(3) && t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
    drop(held);
    drop(rig.welcomed("127.0.0.3", Role::Control));
    assert!(rig.daemon_alive(), "the daemon did not exit while idle");
}

impl Rig {
    fn daemon_alive(&self) -> bool {
        common::alive(self.daemon.id())
    }
}

fn fake_claude(rig: &Rig) -> (Client, String) {
    let bin = rig.dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let fake = bin.join(haetty_testkit::platform::os("claude", "claude.exe"));
    #[cfg(unix)]
    haetty_testkit::executable_script(&fake, "#!/bin/sh\nexec sleep 60\n");
    #[cfg(windows)]
    haetty_testkit::fake::named(&fake, "Start-Sleep 60\n");
    let c = rig.local();
    let mut sp = spec(&fake.to_string_lossy(), &[]);
    sp.claude_integration = true;
    let id = c.create(sp).unwrap();
    (c, id)
}

fn hook(rig: &Rig, session: &str, event: &str, json: &str) {
    let mut c = std::process::Command::new(common::bin())
        .args(["hook", event])
        .env("HAETTY_SOCKET", &rig.ep.0)
        .env("HAETTY_SESSION_ID", session)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
    let out = haetty_testkit::output_within(c, Duration::from_secs(30), "haetty hook");
    assert!(out.status.success(), "{out:?}");
}

fn taken_over(s: &mut TcpStream, m: ClientMsg) -> bool {
    write_msg(s, &m).unwrap();
    write_msg(s, &ClientMsg::Sync).unwrap();
    let mut denied = false;
    loop {
        match read_msg::<DaemonMsg>(s).unwrap() {
            DaemonMsg::Denied { .. } => denied = true,
            DaemonMsg::Synced => return !denied,
            _ => {}
        }
    }
}

#[test]
fn over_the_tailnet_only_the_person_s_input_answers_a_permission_question() {
    let rig = start(Plan::new("ts-permission"));
    rig.listening();
    let (local, id) = fake_claude(&rig);
    hook(&rig, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&rig, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
    let attention = || local.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap().attention;
    assert_eq!(attention(), Attention::Ask);
    let mut window = rig.welcomed("127.0.0.3", Role::Control);
    let mut observer = rig.welcomed("127.0.0.3", Role::Observe);
    let write = |origin| ClientMsg::Write { session: id.clone(), origin, bytes: Secret(b"y\r".to_vec()) };
    assert!(!taken_over(&mut window, write(Origin::Program)), "a program's input over the tailnet is held");
    let paste = ClientMsg::Paste { session: id.clone(), origin: Origin::Program, text: Secret("y".into()) };
    assert!(!taken_over(&mut window, paste), "a Program paste during a permission wait is refused");
    assert!(!taken_over(&mut observer, write(Origin::Human)), "an observer over the tailnet sends no input");
    let press = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 30.0, 40.0);
    let click = |origin| ClientMsg::Mouse { session: id.clone(), origin, mouse: WireMouse::from(&press) };
    assert!(!taken_over(&mut window, click(Origin::Program)), "a program's click is held");
    assert_eq!(attention(), Attention::Ask, "nothing answered yet");
    drop(window);
    let mut again = rig.welcomed("127.0.0.3", Role::Control);
    assert_eq!(attention(), Attention::Ask, "nothing was queued across the drop and replayed");
    assert!(taken_over(&mut again, click(Origin::Human)), "the person's click is taken");
    assert_eq!(attention(), Attention::None, "and answers");
}

#[test]
fn a_refused_connection_is_told_why_before_it_is_closed() {
    let rig = start(Plan::new("ts-told"));
    rig.listening();
    let r = rig.over_or_refused("127.0.0.5");
    assert!(matches!(r, Err(ConnectError::Refused(ref why)) if why == "other user"), "{:?}", r.err());
}

const RIGHTS: &str =
    "tailnet-listen = on\ntailnet-allow = viewer=nviewerCNTRL/view, writer=nwriterCNTRL, kramers=nkramersCNTRL/view\n";

fn rights_rig(name: &str) -> Rig {
    let mut plan = Plan::new(name);
    plan.config = RIGHTS.into();
    let rig = start(plan);
    rig.listening();
    rig
}

fn read_shell() -> haetty_proto::wire::CreateSpec {
    run("read x; echo GOT-$x; sleep 30", "$x = [Console]::ReadLine(); \"GOT-$x\"; Start-Sleep 30")
}

fn text_of(c: &Client, id: &str) -> String {
    let s = c.attach(id, None).unwrap();
    let _ = s.events.recv_timeout(Duration::from_millis(300));
    s.handle.snapshot().map(|snap| snap.text()).unwrap_or_default()
}

#[test]
fn a_view_entry_gets_a_welcome_as_view_and_view_only_as_control_and_observe() {
    let rig = rights_rig("ts-view-entry");
    drop(rig.welcomed("127.0.0.13", Role::View));
    assert_eq!(rig.refused_with("127.0.0.13", Role::Control), "view only");
    assert_eq!(rig.refused_with("127.0.0.13", Role::Observe), "view only");
    rig.wait_log("tailnet: refused (viewer): view only");
    rig.wait_log("connected as View through the tailnet (viewer)");
    assert_no_identity_in(&rig);
}

#[test]
fn an_input_entry_gets_a_welcome_as_control_and_as_view_and_a_bare_entry_is_input() {
    let rig = rights_rig("ts-input-entry");
    drop(rig.welcomed("127.0.0.14", Role::Control));
    drop(rig.welcomed("127.0.0.14", Role::View));
    let mut bare = Plan::new("ts-bare-entry");
    bare.config = "tailnet-listen = on\ntailnet-allow = kramers\n".into();
    let rig = start(bare);
    rig.listening();
    drop(rig.welcomed("127.0.0.3", Role::Control));
    drop(rig.welcomed("127.0.0.3", Role::View));
}

#[test]
fn a_view_entry_is_pinned_like_any_other_and_a_renamed_node_is_not_allowed() {
    let rig = rights_rig("ts-view-pin");
    assert_eq!(rig.refused_with("127.0.0.12", Role::View), "not allowed");
    assert_eq!(rig.refused_with("127.0.0.11", Role::View), "not allowed");
    drop(rig.welcomed("127.0.0.3", Role::View));
}

#[test]
fn a_view_hello_on_the_local_socket_or_through_a_bridge_is_refused() {
    let rig = start(Plan::new("ts-view-local"));
    let _ = rig.local();
    let hello =
        || ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::View, name: "view".into(), via: Via::Direct };
    let mut s = match haetty_proto::transport::dial(&rig.ep, Duration::from_secs(2)) {
        haetty_proto::transport::Dial::Connected(s) => s,
        _ => panic!("no daemon"),
    };
    write_msg(&mut s, &hello()).unwrap();
    let DaemonMsg::Refused { reason } = read_msg::<DaemonMsg>(&mut s).unwrap() else { panic!("not refused") };
    assert_eq!(reason, "View is accepted only through the tailnet");
    let (input, mut to_bridge) = std::io::pipe().unwrap();
    let (from_bridge, output) = std::io::pipe().unwrap();
    let ep = rig.ep.clone();
    let bridge = std::thread::spawn(move || haetty_proto::bridge::serve(input, output, &ep, false, vec![], false));
    write_msg(&mut to_bridge, &hello()).unwrap();
    let mut from_bridge = from_bridge;
    let DaemonMsg::Refused { reason } = read_msg::<DaemonMsg>(&mut from_bridge).unwrap() else { panic!("not refused") };
    assert_eq!(reason, "View is accepted only through the tailnet");
    assert!(matches!(bridge.join().unwrap().unwrap(), haetty_proto::bridge::End::Refused(_)));
    assert!(matches!(
        Client::connect(&rig.ep, Role::View, "view"),
        Err(ConnectError::Refused(ref r)) if r == "View is accepted only through the tailnet"
    ));
}

#[test]
fn a_view_client_lists_every_session_attaches_and_gets_frames_but_its_input_reaches_nothing() {
    let rig = rights_rig("ts-view-reads");
    let local = rig.local();
    let id = local.create(read_shell()).unwrap();
    let hidden = local.create(ticking()).unwrap();
    let mut s = rig.welcomed("127.0.0.13", Role::View);
    write_msg(&mut s, &ClientMsg::ListSessions).unwrap();
    let DaemonMsg::Sessions(list) = read_msg::<DaemonMsg>(&mut s).unwrap() else { panic!("no list") };
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|i| !i.program.is_empty() && !i.observable), "every session in full: {list:?}");
    write_msg(&mut s, &ClientMsg::Attach { session: hidden.clone() }).unwrap();
    let (frames, other) = frames_within(&mut s, &hidden, Duration::from_secs(3));
    assert!(frames >= 2, "a session that is not observable streams to a View client: {frames}");
    assert!(!other.iter().any(|m| matches!(m, DaemonMsg::Denied { .. })), "{other:?}");
    let before = local.list_sessions().unwrap().into_iter().find(|i| i.id == id).unwrap();
    let press = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 30.0, 40.0);
    let key = haetty_proto::wire::WireKey {
        key: 0,
        action: 1,
        mods: 0,
        consumed_mods: 0,
        text: Some("x".into()),
        unshifted: None,
        composing: false,
    };
    let grid = haetty_proto::wire::Grid { cols: 30, rows: 5, cell_width: 9, cell_height: 18 };
    let session = id.clone();
    let inputs = vec![
        ClientMsg::Key { session: session.clone(), origin: Origin::Human, key },
        ClientMsg::Paste { session: session.clone(), origin: Origin::Human, text: Secret("hello\r".into()) },
        ClientMsg::Write { session: session.clone(), origin: Origin::Human, bytes: Secret(b"hello\r".to_vec()) },
        ClientMsg::Mouse { session: session.clone(), origin: Origin::Human, mouse: WireMouse::from(&press) },
        ClientMsg::Wheel { session: session.clone(), origin: Origin::Human, lines: 3, col: 1, row: 1, mods: 0 },
        ClientMsg::Focus { session: session.clone(), focused: true },
        ClientMsg::Resize { session: session.clone(), size: grid },
        ClientMsg::Scroll { session: session.clone(), to: haetty_proto::wire::WireScroll::Top },
        ClientMsg::SetColorScheme { session: session.clone(), scheme: 1 },
        ClientMsg::SetObservable { session: session.clone(), on: true },
        ClientMsg::Create { req: 1, spec: waiting() },
        ClientMsg::Close { session: session.clone() },
        ClientMsg::EndProcess { req: 2, session: session.clone(), origin: Origin::Human, pid: 1, start: 1 },
        ClientMsg::ReadEvents { cursor: 0, follow: false },
        ClientMsg::GetScreen { session: session.clone() },
    ];
    for m in inputs {
        let name = format!("{m:?}");
        assert!(
            !taken_over(&mut s, m),
            "{} was taken from a View client",
            &name[..name.find(' ').unwrap_or(name.len())]
        );
    }
    std::thread::sleep(Duration::from_millis(500));
    assert!(!text_of(&local, &id).contains("GOT-"), "nothing a View client sent reached the shell");
    let after = local.list_sessions().unwrap().into_iter().find(|i| i.id == id).unwrap();
    assert_eq!((after.cols, after.rows), (before.cols, before.rows), "a View client does not resize");
    assert_eq!(local.list_sessions().unwrap().len(), 2, "no Create, no Close");
    assert!(!local.list_sessions().unwrap().iter().any(|i| i.observable), "no SetObservable");
    let log = rig.log();
    for kind in
        ["Key", "Paste", "Write", "Mouse", "Wheel", "Focus", "Resize", "Scroll", "SetObservable", "Create", "Close"]
    {
        assert!(log.contains(&format!("denied {kind} as View")), "no denial of {kind}:\n{log}");
    }
    let typed = local.attach(&id, None).unwrap();
    typed.handle.write(Origin::Human, b"real\r".to_vec());
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end && !text_of(&local, &id).contains("GOT-real") {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(text_of(&local, &id).contains("GOT-real"), "the session itself takes input from a Control client");
}

#[test]
fn a_view_client_made_by_the_library_sends_no_input_and_no_resize() {
    let rig = rights_rig("ts-view-handle");
    let local = rig.local();
    let id = local.create(read_shell()).unwrap();
    let before = local.list_sessions().unwrap().into_iter().find(|i| i.id == id).unwrap();
    let s = rig.dial("127.0.0.13");
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let view = Client::over(Stream::tcp(s).unwrap(), Role::View, "view").unwrap();
    assert_eq!(view.role, Role::View);
    let remote = view.attach(&id, None).unwrap();
    let h = &remote.handle;
    h.write(Origin::Human, b"hello\r".to_vec());
    h.paste(Origin::Human, "hello\r");
    h.key(Origin::Human, haetty_core::KeyInput::press(haetty_core::Key::Unidentified).with_text("x"));
    h.resize(haetty_core::GridSize { cols: 20, rows: 4, cell_width: 9, cell_height: 18 });
    h.focus(true);
    h.scroll(haetty_core::ScrollTo::Top);
    h.wheel(Origin::Human, 3, 1, 1, haetty_core::Mods::empty());
    h.set_color_scheme(haetty_core::ColorSchemePref::Light);
    assert_eq!(view.list_sessions().unwrap().len(), 1, "a round trip after the calls");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!rig.log().contains("denied"), "the handle never sent what the daemon would deny:\n{}", rig.log());
    let after = local.list_sessions().unwrap().into_iter().find(|i| i.id == id).unwrap();
    assert_eq!((after.cols, after.rows), (before.cols, before.rows));
    assert!(!text_of(&local, &id).contains("GOT-"));
    let snap = remote.handle.snapshot();
    assert!(
        snap.is_some_and(|sn| (sn.cols, sn.rows) == (before.cols, before.rows)),
        "the snapshot is at the session's size"
    );
}

#[test]
fn a_permission_question_is_not_answerable_from_a_view_client() {
    let rig = rights_rig("ts-view-permission");
    let (local, id) = fake_claude(&rig);
    hook(&rig, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&rig, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
    let attention = || local.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap().attention;
    assert_eq!(attention(), Attention::Ask);
    let mut view = rig.welcomed("127.0.0.13", Role::View);
    write_msg(&mut view, &ClientMsg::Attach { session: id.clone() }).unwrap();
    let write = |origin| ClientMsg::Write { session: id.clone(), origin, bytes: Secret(b"y\r".to_vec()) };
    assert!(!taken_over(&mut view, write(Origin::Human)), "the person's own typing from a View client is refused");
    assert!(!taken_over(&mut view, write(Origin::Program)));
    let paste = ClientMsg::Paste { session: id.clone(), origin: Origin::Human, text: Secret("y".into()) };
    assert!(!taken_over(&mut view, paste));
    let press = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 30.0, 40.0);
    let click = ClientMsg::Mouse { session: id.clone(), origin: Origin::Human, mouse: WireMouse::from(&press) };
    assert!(!taken_over(&mut view, click));
    assert!(!taken_over(&mut view, ClientMsg::ClearAttention { session: id.clone() }));
    assert!(!taken_over(
        &mut view,
        ClientMsg::IdeAnswer { session: id.clone(), origin: Origin::Human, id: 1, accept: true }
    ));
    assert_eq!(attention(), Attention::Ask, "nothing a View client sent answered the question");
    let mut window = rig.welcomed("127.0.0.14", Role::Control);
    let click = ClientMsg::Mouse { session: id.clone(), origin: Origin::Human, mouse: WireMouse::from(&press) };
    assert!(taken_over(&mut window, click), "a Control client of the person answers");
    assert_eq!(attention(), Attention::None);
}

#[test]
fn the_observe_mode_admits_a_view_client_which_sees_every_session_and_refuses_control_with_the_new_text() {
    let mut plan = Plan::new("ts-observe-view");
    plan.config = "tailnet-listen = observe\ntailnet-allow = writer=nwriterCNTRL, viewer=nviewerCNTRL/view\n".into();
    let rig = start(plan);
    rig.listening();
    let local = rig.local();
    local.create(ticking()).unwrap();
    assert!(rig.refused_with("127.0.0.14", Role::Control).contains("Observe and View only"));
    let mut s = rig.welcomed("127.0.0.14", Role::View);
    write_msg(&mut s, &ClientMsg::ListSessions).unwrap();
    let DaemonMsg::Sessions(list) = read_msg::<DaemonMsg>(&mut s).unwrap() else { panic!("no list") };
    assert!(!list[0].program.is_empty() && !list[0].observable, "a View client gets the full row: {:?}", list[0]);
    drop(rig.welcomed("127.0.0.14", Role::Observe));
    assert_eq!(rig.refused_with("127.0.0.13", Role::Control), "view only");
    assert_eq!(rig.refused_with("127.0.0.13", Role::Observe), "view only");
    drop(rig.welcomed("127.0.0.13", Role::View));
}

fn listed_repo(name: &str) -> PathBuf {
    let repo = haetty_testkit::run_dir(name).join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", haetty_testkit::platform::os("/dev/null", "NUL"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "first"]);
    haetty_cc::winpath::plain_path(&std::fs::canonicalize(&repo).unwrap())
}

#[test]
fn a_view_client_over_the_tailnet_gets_no_git_answer_for_a_listed_repository_and_a_control_client_does() {
    use haetty_proto::query::{Answer, GitOp, GitReply, Query};
    let repo = listed_repo("ts-view-git-repo");
    let dir = repo.to_string_lossy().into_owned();
    let mut plan = Plan::new("ts-view-git");
    plan.config = format!("{RIGHTS}git-repos = {dir}\n");
    plan.daemon_env =
        vec![("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_CONFIG_GLOBAL", haetty_testkit::platform::os("/dev/null", "NUL"))];
    let rig = start(plan);
    rig.listening();
    let ask = |c: &Client, dir: &str, op: GitOp| {
        let q = Query::GetGit { dir: dir.into(), op };
        c.ask(q.clone(), Duration::from_secs(20)).unwrap_or_else(|e| panic!("{q:?}: {e}"))
    };
    let s = rig.dial("127.0.0.13");
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let view = Client::over(Stream::tcp(s).unwrap(), Role::View, "view").unwrap();
    assert_eq!(view.role, Role::View);
    for (d, op) in [
        ("", GitOp::Repos),
        (dir.as_str(), GitOp::Status),
        (dir.as_str(), GitOp::Log),
        (dir.as_str(), GitOp::Branches),
        (dir.as_str(), GitOp::Tree),
    ] {
        match ask(&view, d, op.clone()) {
            Answer::Refused { query, why } => {
                assert_eq!(query.name(), "GetGit");
                assert_eq!(why, "needs the control role", "{op:?}");
            }
            other => panic!("a View client over the tailnet got a git answer for {op:?}: {other:?}"),
        }
    }
    assert!(!rig.log().contains("denied Query as View"), "Query itself is in View's set:\n{}", rig.log());
    let control = rig.over("127.0.0.14");
    match ask(&control, &dir, GitOp::Status) {
        Answer::Git { result: Ok(GitReply::Text(t)), .. } => {
            assert!(String::from_utf8_lossy(&t.0).contains("branch.head main"))
        }
        other => panic!("a Control client of an input entry gets the listed repository's status: {other:?}"),
    }
    match ask(&control, "", GitOp::Repos) {
        Answer::Git { result: Ok(GitReply::Repos(found)), .. } => assert_eq!(found.len(), 1, "{found:?}"),
        other => panic!("{other:?}"),
    }
}

#[cfg(windows)]
fn on_this_windows_device(name: &str) -> (Rig, PathBuf) {
    let tools = haetty_testkit::run_dir(&format!("{name}-tools"));
    std::fs::write(tools.join("claude.cmd"), "@echo \"CMD-%*-IN-%CD%-END\"\r\n@ping -n 30 127.0.0.1 >nul\r\n").unwrap();
    std::fs::write(tools.join("claude.ps1"), "'THE-PS1-RAN'; Start-Sleep 30\r\n").unwrap();
    let folder = tools.join("my 50% & more");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("claude.cmd"), "@echo THE-FOLDER-S-OWN-RAN\r\n@ping -n 30 127.0.0.1 >nul\r\n").unwrap();
    let path = format!("{};{}", tools.display(), std::env::var("PATH").unwrap());
    let mut plan = Plan::new(name);
    plan.daemon_env = vec![("PATH", &path)];
    let rig = start(plan);
    rig.listening();
    (rig, folder)
}

#[cfg(windows)]
fn screen_with(c: &Client, mut sp: haetty_proto::wire::CreateSpec, typed: &str, needle: &str) -> String {
    sp.size.cols = 300;
    let id = c.create(sp).unwrap();
    let s = c.attach(&id, None).unwrap();
    s.handle.write(Origin::Human, typed.as_bytes().to_vec());
    let end = Instant::now() + Duration::from_secs(60);
    let mut text = String::new();
    while Instant::now() < end && !text.contains(needle) {
        let _ = s.events.recv_timeout(Duration::from_millis(100));
        text = s.handle.snapshot().map(|snap| snap.text()).unwrap_or_default();
    }
    c.close(&id).unwrap();
    text
}

#[cfg(windows)]
#[test]
fn claude_on_a_windows_device_is_the_one_of_its_path_and_starts_in_the_conversation_s_folder() {
    let (rig, folder) = on_this_windows_device("ts-windows-claude");
    let c = rig.over("127.0.0.3");
    let line = "set NoDefaultCurrentDirectoryInExePath=1&claude --resume 0f0fc5c9-9b5a --fork-session";
    let mut sp = spec("cmd.exe", &["/d", "/c", line]);
    sp.cwd = Some(folder.display().to_string());
    let want = format!("CMD---resume 0f0fc5c9-9b5a --fork-session-IN-{}-END", folder.display());
    let text = screen_with(&c, sp, "", &want);
    assert!(text.contains(&want), "{text}");
    assert!(!text.contains("THE-PS1-RAN") && !text.contains("THE-FOLDER-S-OWN-RAN"), "{text}");
}

#[cfg(windows)]
#[test]
fn a_plain_tab_on_a_windows_device_is_powershell_in_its_folder() {
    let (rig, folder) = on_this_windows_device("ts-windows-shell");
    let c = rig.over("127.0.0.3");
    let mut sp = spec("powershell.exe", &["-NoLogo", "-NoProfile"]);
    sp.cwd = Some(folder.display().to_string());
    let want = format!("IN-{}-END", folder.display());
    let text = screen_with(&c, sp, "'IN-' + (Get-Location).Path + '-END'\r", &want);
    assert!(text.contains(&want), "{text}");
}

#[test]
fn a_control_client_over_the_tailnet_types_answers_creates_resizes_and_closes() {
    let rig = start(Plan::new("ts-control-works"));
    rig.listening();
    let c = rig.over("127.0.0.3");
    let id = c
        .create(run(
            "trap 'echo SIZE-$(stty size)' WINCH; echo SIZE0-$(stty size); read x; echo GOT-$x; while :; do sleep 0.1; done",
            "function size { \"$([Console]::WindowHeight) $([Console]::WindowWidth)\" }; $was = size; \"SIZE0-$was\"; \
             $x = [Console]::ReadLine(); \"GOT-$x\"; while ($true) { $now = size; if ($now -ne $was) { $was = $now; \
             \"SIZE-$now\" }; Start-Sleep -Milliseconds 100 }",
        ))
        .unwrap();
    assert!(c.list_sessions().unwrap().iter().any(|i| i.id == id), "the created session is listed");
    let s = c.attach(&id, None).unwrap();
    let shows = |needle: &str| {
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            let _ = s.events.recv_timeout(Duration::from_millis(100));
            if s.handle.snapshot().is_some_and(|snap| snap.text().contains(needle)) {
                return true;
            }
        }
        false
    };
    assert!(shows("SIZE0-8 40"), "the shell starts at the size the client asked for");
    s.handle.write(Origin::Human, b"AAA".to_vec());
    assert!(shows("AAA"));
    s.handle.paste(Origin::Human, "BBB");
    assert!(shows("AAABBB"));
    let mut raw = rig.welcomed("127.0.0.3", Role::Control);
    let key = haetty_proto::wire::WireKey {
        key: 0,
        action: 1,
        mods: 0,
        consumed_mods: 0,
        text: Some("C".into()),
        unshifted: None,
        composing: false,
    };
    assert!(taken_over(&mut raw, ClientMsg::Key { session: id.clone(), origin: Origin::Human, key }));
    assert!(shows("AAABBBC"), "Write, Paste and Key all reach the shell over the tailnet");
    s.handle.write(Origin::Human, b"\r".to_vec());
    assert!(shows("GOT-AAABBBC"));
    s.handle.resize(haetty_core::GridSize { cols: 57, rows: 11, cell_width: 9, cell_height: 18 });
    assert!(shows("SIZE-11 57"), "a Control client's Resize changes the PTY size the shell sees");
    let seen = c.list_sessions().unwrap().into_iter().find(|i| i.id == id).unwrap();
    assert_eq!((seen.cols, seen.rows), (57, 11));
    let second = c.create(waiting()).unwrap();
    let ids = |c: &Client| c.list_sessions().unwrap().into_iter().map(|i| i.id).collect::<Vec<_>>();
    assert!(ids(&c).contains(&second) && ids(&c).contains(&id));
    c.detach(&second).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(ids(&rig.local()).contains(&second), "detaching, as closing a tab does, leaves the session on the host");
    c.close(&second).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while ids(&rig.local()).contains(&second) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!ids(&rig.local()).contains(&second), "Close from a tailnet Control client ends the session");
    assert!(ids(&rig.local()).contains(&id), "and only that one");
    assert!(rig.refusals().is_empty(), "{:?}", rig.refusals());
    assert!(!rig.log().contains("denied "), "no message was denied:\n{}", rig.log());
}

struct Lane {
    name: &'static str,
    client: Client,
    id: String,
    session: haetty_proto::RemoteSession,
    times: Vec<Duration>,
}

fn lane(name: &'static str, client: Client) -> Lane {
    let mut sp = run("exec cat", "while ($true) { [void][Console]::ReadLine() }");
    sp.size = haetty_proto::wire::Grid { cols: 120, rows: 36, cell_width: 9, cell_height: 18 };
    let id = client.create(sp).unwrap();
    let session = client.attach(&id, None).unwrap();
    Lane { name, client, id, session, times: vec![] }
}

fn cursor_of(l: &Lane) -> Option<(u16, u16)> {
    l.session.handle.snapshot().and_then(|sn| sn.cursor.map(|c| (c.x, c.y)))
}

fn settle(l: &Lane) {
    let end = Instant::now() + Duration::from_millis(300);
    while Instant::now() < end {
        if let Ok(SessionEvent::Wakeup) = l.session.events.recv_timeout(Duration::from_millis(50)) {
            l.session.handle.snapshot();
        }
    }
}

fn one_key(l: &mut Lane, i: usize, keep: bool) {
    let before = cursor_of(l);
    let ch = (b'a' + (i % 26) as u8) as char;
    let t0 = Instant::now();
    l.session.handle.key(Origin::Human, KeyInput::parse(&ch.to_string()).unwrap());
    loop {
        match l.session.events.recv_timeout(Duration::from_secs(5)) {
            Ok(SessionEvent::Wakeup) if cursor_of(l) != before => {
                if keep {
                    l.times.push(t0.elapsed());
                }
                return;
            }
            Ok(_) => {}
            Err(_) => panic!("{}: no echo for key {i}", l.name),
        }
    }
}

fn percentile(sorted: &[Duration], p: usize) -> f64 {
    let at = (sorted.len() * p / 100).min(sorted.len() - 1);
    sorted[at].as_secs_f64() * 1000.0
}

#[test]
#[ignore = "measurement, about 10 s: cargo test -p haetty-gui --test tailnet input_latency -- --ignored --nocapture"]
fn input_latency_local_socket_tailnet_and_bridge() {
    let samples: usize = std::env::var("HAETTY_TEST_LATENCY_SAMPLES").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    let warmup = 50usize;
    let rig = start(Plan::new("ts-latency"));
    rig.listening();
    let (bridge_stream, bridge_thread) = {
        let (client_r, bridge_w) = std::io::pipe().unwrap();
        let (bridge_r, client_w) = std::io::pipe().unwrap();
        let ep = rig.ep.clone();
        let env = vec![("PATH".to_string(), std::env::var("PATH").unwrap_or_default())];
        let t = std::thread::spawn(move || haetty_proto::bridge::serve(bridge_r, bridge_w, &ep, false, env, false));
        (Stream::pipes(client_r, client_w), t)
    };
    let bridge = Client::over(bridge_stream, Role::Control, "latency-bridge").unwrap();
    let mut lanes = vec![
        lane("local socket", rig.local()),
        lane("tailnet tcp (loopback)", {
            let tcp = rig.dial("127.0.0.3");
            tcp.set_nodelay(true).unwrap();
            Client::over(Stream::tcp(tcp).unwrap(), Role::Control, "latency-tailnet").unwrap()
        }),
        lane("bridge (in-process pipes)", bridge),
    ];
    for l in &lanes {
        settle(l);
    }
    for i in 0..warmup + samples {
        for l in lanes.iter_mut() {
            one_key(l, i, i >= warmup);
            std::thread::sleep(Duration::from_millis(5));
        }
        if i % 100 == 99 {
            for l in lanes.iter() {
                l.session.handle.key(Origin::Human, KeyInput::parse("Enter").unwrap());
                settle(l);
            }
        }
    }
    println!("key -> frame with the echoed character, cat in 120x36, {samples} samples after {warmup} warmup");
    println!("{:<28} {:>8} {:>8} {:>8} {:>8}", "path", "p50 ms", "p95 ms", "p99 ms", "max ms");
    for l in lanes.iter_mut() {
        l.times.sort();
        let t = &l.times;
        println!(
            "{:<28} {:>8.2} {:>8.2} {:>8.2} {:>8.2}",
            l.name,
            percentile(t, 50),
            percentile(t, 95),
            percentile(t, 99),
            t[t.len() - 1].as_secs_f64() * 1000.0
        );
    }
    for l in &lanes {
        let _ = l.client.close(&l.id);
    }
    drop(lanes);
    let _ = bridge_thread;
}

const REREAD_MS: &str = "300";

fn deny_rig(name: &str, allow: &str) -> Rig {
    let mut plan = Plan::new(name);
    plan.config = format!("tailnet-listen = on\ntailnet-allow = {allow}\n");
    plan.daemon_env = vec![("HAETTY_TEST_TAILNET_REREAD_MS", REREAD_MS)];
    let rig = start(plan);
    rig.listening();
    rig
}

impl Rig {
    fn set_allow(&self, allow: &str) {
        self.set_listen("on", allow);
    }

    fn set_status(&self, status: String) {
        *self.api.as_ref().unwrap().status.lock().unwrap() = status;
    }

    fn set_listen(&self, mode: &str, allow: &str) {
        let text = format!("tailnet-listen = {mode}\ntailnet-allow = {allow}\ntailnet-port = {}\n", self.port);
        std::fs::write(self.dir.join("config").join("config"), text).unwrap();
    }
}

fn closed_with(s: &mut TcpStream) -> String {
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    let reason = match read_msg::<DaemonMsg>(s) {
        Ok(DaemonMsg::Refused { reason }) => reason,
        other => panic!("the connection was not closed with a refusal: {other:?}"),
    };
    assert!(read_msg::<DaemonMsg>(s).is_err(), "the connection stays open after the refusal");
    reason
}

fn answers(s: &mut TcpStream) -> bool {
    s.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
    write_msg(s, &ClientMsg::ListSessions).is_ok() && matches!(read_msg::<DaemonMsg>(s), Ok(DaemonMsg::Sessions(_)))
}

#[test]
fn removing_an_entry_closes_that_node_s_live_connections_and_no_other_and_a_new_hello_is_refused() {
    let rig = deny_rig("ts-deny-live", "writer=nwriterCNTRL, kramers=nkramersCNTRL");
    let mut a = rig.welcomed("127.0.0.14", Role::Control);
    let mut a_view = rig.welcomed("127.0.0.14", Role::View);
    let mut b = rig.welcomed("127.0.0.3", Role::Control);
    assert!(answers(&mut a) && answers(&mut a_view) && answers(&mut b));
    rig.set_allow("kramers=nkramersCNTRL");
    assert_eq!(closed_with(&mut a), "not allowed");
    assert_eq!(closed_with(&mut a_view), "not allowed");
    assert_eq!(rig.refused_with("127.0.0.14", Role::Control), "not allowed");
    assert!(answers(&mut b), "the node that is still listed keeps its connection");
    rig.wait_log("tailnet: closed (writer): not allowed");
    assert!(!rig.log().contains("closed (kramers)"), "{}", rig.log());
}

#[test]
fn an_entry_that_drops_to_view_closes_control_and_observe_but_a_view_connection_stays() {
    let rig = deny_rig("ts-deny-view", "writer=nwriterCNTRL, kramers=nkramersCNTRL");
    let mut control = rig.welcomed("127.0.0.14", Role::Control);
    let mut observe = rig.welcomed("127.0.0.14", Role::Observe);
    let mut view = rig.welcomed("127.0.0.14", Role::View);
    assert!(answers(&mut control) && answers(&mut view));
    rig.set_allow("writer=nwriterCNTRL/view, kramers=nkramersCNTRL");
    assert_eq!(closed_with(&mut control), "view only");
    assert_eq!(closed_with(&mut observe), "view only");
    assert!(answers(&mut view), "a View connection stays while view is allowed");
    assert_eq!(rig.refused_with("127.0.0.14", Role::Control), "view only");
    drop(rig.welcomed("127.0.0.14", Role::View));
}

#[test]
fn a_refused_client_that_does_not_read_has_its_input_ignored_and_is_gone_within_the_deadline() {
    let rig = deny_rig("ts-deny-stuck", "writer=nwriterCNTRL, kramers=nkramersCNTRL");
    let local = rig.local();
    let big = local.create(screenfuls()).unwrap();
    let typed = local.create(waiting()).unwrap();
    let watcher = local.attach(&typed, None).unwrap();
    let mut stuck = rig.welcomed("127.0.0.14", Role::Control);
    small_receive_buffer(&stuck);
    write_msg(&mut stuck, &ClientMsg::Attach { session: big.clone() }).unwrap();
    write_msg(&mut stuck, &ClientMsg::Attach { session: typed.clone() }).unwrap();
    wait_attached(&local, &big, 1);
    let flood = Instant::now() + Duration::from_secs(4);
    while Instant::now() < flood {
        write_msg(&mut stuck, &ClientMsg::NextFrame { session: big.clone() }).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut reads = rig.welcomed("127.0.0.14", Role::Control);
    assert!(answers(&mut reads));
    rig.set_allow("kramers=nkramersCNTRL");
    assert_eq!(closed_with(&mut reads), "not allowed", "a client that reads gets the refusal as before");
    let refused = Instant::now();
    let after = ClientMsg::Write {
        session: typed.clone(),
        origin: Origin::Human,
        bytes: Secret(b"zz-after-refusal\r".to_vec()),
    };
    for _ in 0..20 {
        if write_msg(&mut stuck, &after).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    wait_attached(&local, &big, 0);
    assert!(refused.elapsed() < Duration::from_secs(10), "gone {:?} after the refusal", refused.elapsed());
    std::thread::sleep(Duration::from_secs(1));
    let text = watcher.handle.snapshot().unwrap().text();
    assert!(!text.contains("zz-after-refusal"), "input sent after the refusal was taken: {text}");
}

#[test]
fn refused_clients_that_send_nothing_more_are_gone_within_the_deadline() {
    let rig = deny_rig("ts-deny-silent", "writer=nwriterCNTRL, kramers=nkramersCNTRL");
    let local = rig.local();
    let big = local.create(screenfuls()).unwrap();
    let calm = local.create(waiting()).unwrap();
    let mut stuck = rig.welcomed("127.0.0.14", Role::Control);
    small_receive_buffer(&stuck);
    write_msg(&mut stuck, &ClientMsg::Attach { session: big.clone() }).unwrap();
    let mut idle = rig.welcomed("127.0.0.14", Role::Control);
    write_msg(&mut idle, &ClientMsg::Attach { session: calm.clone() }).unwrap();
    wait_attached(&local, &big, 1);
    wait_attached(&local, &calm, 1);
    let flood = Instant::now() + Duration::from_secs(4);
    while Instant::now() < flood {
        write_msg(&mut stuck, &ClientMsg::NextFrame { session: big.clone() }).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    rig.set_allow("kramers=nkramersCNTRL");
    rig.wait_log("tailnet: closed (writer): not allowed");
    let refused = Instant::now();
    wait_attached(&local, &calm, 0);
    if cfg!(windows) {
        std::thread::sleep(Duration::from_secs(2).saturating_sub(refused.elapsed()));
        assert_eq!(attached_to(&local, &big), 1, "the writes to the stuck client were not blocked");
    }
    wait_attached(&local, &big, 0);
    assert!(refused.elapsed() < Duration::from_secs(10), "gone {:?} after the refusal", refused.elapsed());
    drop((stuck, idle));
}

#[test]
fn emptying_the_list_closes_every_tailnet_connection_and_the_local_socket_is_untouched() {
    let rig = deny_rig("ts-deny-empty", "kramers=nkramersCNTRL");
    let local = rig.local();
    let mut b = rig.welcomed("127.0.0.3", Role::Control);
    assert!(answers(&mut b));
    rig.set_allow("");
    assert_eq!(closed_with(&mut b), "not allowed");
    std::thread::sleep(Duration::from_secs(1));
    assert!(local.list_sessions().is_ok(), "a local-socket client is never closed by the list");
}

#[test]
fn turning_the_listener_to_observe_closes_live_control_connections_and_keeps_observe_and_view() {
    let rig = deny_rig("ts-mode-observe", "writer=nwriterCNTRL");
    let mut control = rig.welcomed("127.0.0.14", Role::Control);
    let mut observe = rig.welcomed("127.0.0.14", Role::Observe);
    let mut view = rig.welcomed("127.0.0.14", Role::View);
    assert!(answers(&mut control) && answers(&mut observe) && answers(&mut view));
    rig.set_listen("observe", "writer=nwriterCNTRL");
    assert!(closed_with(&mut control).contains("Observe and View only"));
    assert!(answers(&mut observe), "an Observe connection stays in observe mode");
    assert!(answers(&mut view), "a View connection stays in observe mode");
}

#[test]
fn turning_the_listener_to_observe_while_it_is_not_ready_closes_live_control_connections_all_the_same() {
    let rig = deny_rig("ts-mode-observe-down", "writer=nwriterCNTRL");
    let mut control = rig.welcomed("127.0.0.14", Role::Control);
    let mut view = rig.welcomed("127.0.0.14", Role::View);
    assert!(answers(&mut control) && answers(&mut view));
    rig.set_status(status_json("Stopped", true, false));
    rig.set_listen("observe", "writer=nwriterCNTRL");
    assert!(closed_with(&mut control).contains("Observe and View only"));
    assert!(answers(&mut view), "a View connection stays in observe mode");
}

#[test]
fn turning_the_listener_off_closes_every_live_tailnet_connection_and_the_local_socket_is_untouched() {
    let rig = deny_rig("ts-mode-off", "writer=nwriterCNTRL, kramers=nkramersCNTRL");
    let local = rig.local();
    let mut a = rig.welcomed("127.0.0.14", Role::Control);
    let mut view = rig.welcomed("127.0.0.14", Role::View);
    let mut b = rig.welcomed("127.0.0.3", Role::Observe);
    assert!(answers(&mut a) && answers(&mut view) && answers(&mut b));
    rig.set_listen("off", "writer=nwriterCNTRL, kramers=nkramersCNTRL");
    for s in [&mut a, &mut view, &mut b] {
        assert_eq!(closed_with(s), "the tailnet listener is off on this daemon (tailnet-listen = off)");
    }
    assert!(local.list_sessions().is_ok(), "a local-socket client is never closed by the mode");
}

fn attached_to(local: &Client, id: &str) -> u32 {
    local.list_sessions().unwrap().into_iter().find(|s| s.id == id).map_or(u32::MAX, |s| s.attached)
}

fn wait_attached(local: &Client, id: &str, n: u32) {
    haetty_testkit::wait_until(&format!("{n} client(s) attached to {id}"), Duration::from_secs(20), || {
        attached_to(local, id) == n
    });
}

fn take_frames(s: &mut TcpStream, session: &str, want: usize) {
    let limit = s.read_timeout().unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    let mut got = 0;
    while got < want {
        let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero());
        let left = left.unwrap_or_else(|| panic!("{got} of {want} frame(s) of {session}"));
        s.set_read_timeout(Some(left)).unwrap();
        if let Ok(DaemonMsg::Frame(f)) = read_msg::<DaemonMsg>(s) {
            if f.session == session {
                got += 1;
                write_msg(s, &ClientMsg::NextFrame { session: session.into() }).unwrap();
            }
        }
    }
    s.set_read_timeout(limit).unwrap();
}

fn shows(session: &haetty_proto::client::RemoteSession, needle: &str) -> bool {
    session.handle.snapshot().is_some_and(|s| s.text().contains(needle))
}

fn wait_shows(session: &haetty_proto::client::RemoteSession, needle: &str) {
    haetty_testkit::wait_until(&format!("{needle:?} on the screen"), Duration::from_secs(20), || {
        shows(session, needle)
    });
}

fn fast_ticking() -> haetty_proto::wire::CreateSpec {
    run(
        "i=0; while :; do i=$((i+1)); echo tick$i; sleep 0.02; done",
        "$i = 0; while ($true) { $i++; \"tick$i\"; Start-Sleep -Milliseconds 20 }",
    )
}

fn counts(local: &Client) -> (u32, u32, u32) {
    let now = local.health().unwrap().now;
    (now.clients, now.fds.unwrap_or(0), now.threads.unwrap_or(0))
}

#[test]
fn a_tailnet_client_that_vanishes_without_a_bye_is_cleaned_up_and_its_session_stays_attachable() {
    let rig = start(Plan::new("ts-drop-vanish"));
    rig.listening();
    let local = rig.local();
    let id = local.create(ticking()).unwrap();
    for how in ["closed", "reset"] {
        let mut s = rig.welcomed("127.0.0.3", Role::Control);
        write_msg(&mut s, &ClientMsg::Attach { session: id.clone() }).unwrap();
        take_frames(&mut s, &id, 1);
        wait_attached(&local, &id, 1);
        let clients = counts(&local).0;
        if how == "closed" {
            drop(s);
        } else {
            reset(s);
        }
        wait_attached(&local, &id, 0);
        haetty_testkit::wait_until("the client table", Duration::from_secs(20), || counts(&local).0 == clients - 1);
        assert!(local.list_sessions().unwrap().iter().any(|i| i.id == id), "{how}: the session is still listed");
    }
    let mut again = rig.welcomed("127.0.0.3", Role::Control);
    write_msg(&mut again, &ClientMsg::Attach { session: id.clone() }).unwrap();
    take_frames(&mut again, &id, 3);
    wait_attached(&local, &id, 1);
    assert!(rig.log().matches(") gone").count() >= 2, "{}", rig.log());
    assert!(rig.daemon_alive());
}

#[test]
fn a_half_open_tailnet_client_is_gone_when_its_write_side_ends_and_the_session_runs_on() {
    let rig = start(Plan::new("ts-drop-half"));
    rig.listening();
    let local = rig.local();
    let id = local.create(ticking()).unwrap();
    let mut s = rig.welcomed("127.0.0.3", Role::Control);
    write_msg(&mut s, &ClientMsg::Attach { session: id.clone() }).unwrap();
    take_frames(&mut s, &id, 1);
    wait_attached(&local, &id, 1);
    s.shutdown(std::net::Shutdown::Write).unwrap();
    wait_attached(&local, &id, 0);
    let watcher = local.attach(&id, None).unwrap();
    wait_shows(&watcher, "tick");
    drop(s);
    assert!(local.list_sessions().unwrap().iter().any(|i| i.id == id));
}

#[test]
fn a_tailnet_client_that_stops_reading_does_not_stall_the_others_and_leaves_nothing_when_it_goes() {
    let rig = start(Plan::new("ts-drop-slow"));
    rig.listening();
    let local = rig.local();
    let id = local.create(fast_ticking()).unwrap();
    let watcher = local.attach(&id, None).unwrap();
    wait_shows(&watcher, "tick");
    let before = counts(&local);
    let mut stuck = rig.welcomed("127.0.0.3", Role::Control);
    small_receive_buffer(&stuck);
    write_msg(&mut stuck, &ClientMsg::Attach { session: id.clone() }).unwrap();
    for _ in 0..200 {
        write_msg(&mut stuck, &ClientMsg::NextFrame { session: id.clone() }).unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    wait_attached(&local, &id, 2);
    let t = Instant::now();
    let third = rig.over("127.0.0.3");
    assert!(third.list_sessions().unwrap().iter().any(|i| i.id == id));
    assert!(
        t.elapsed() < Duration::from_secs(5),
        "a listing took {:?} beside a client that does not read",
        t.elapsed()
    );
    let seen = watcher.handle.snapshot().unwrap().text();
    haetty_testkit::wait_until("the watcher goes on", Duration::from_secs(20), || {
        watcher.handle.snapshot().is_some_and(|s| s.text() != seen)
    });
    drop(third);
    reset(stuck);
    wait_attached(&local, &id, 1);
    haetty_testkit::wait_until("no thread or fd left", Duration::from_secs(20), || {
        let now = counts(&local);
        now.0 == before.0 && now.1 <= before.1 && now.2 <= before.2
    });
}

#[test]
fn a_tailnet_client_whose_writer_stays_blocked_is_dropped_and_the_others_go_on() {
    let mut plan = Plan::new("ts-drop-blocked");
    plan.daemon_env = vec![("HAETTY_TEST_TAILNET_WRITE_MS", "1500")];
    let rig = start(plan);
    rig.listening();
    let local = rig.local();
    let id = local.create(screenfuls()).unwrap();
    let watcher = local.attach(&id, None).unwrap();
    let mut stuck = rig.welcomed("127.0.0.3", Role::Control);
    small_receive_buffer(&stuck);
    write_msg(&mut stuck, &ClientMsg::Attach { session: id.clone() }).unwrap();
    wait_attached(&local, &id, 2);
    let end = Instant::now() + Duration::from_secs(30);
    let mut asked = 0u32;
    while Instant::now() < end && (!asked.is_multiple_of(20) || attached_to(&local, &id) == 2) {
        if write_msg(&mut stuck, &ClientMsg::NextFrame { session: id.clone() }).is_err() {
            break;
        }
        asked += 1;
        std::thread::sleep(Duration::from_millis(5));
    }
    wait_attached(&local, &id, 1);
    let seen = watcher.handle.snapshot().unwrap().text();
    haetty_testkit::wait_until("the watcher goes on", Duration::from_secs(20), || {
        watcher.handle.snapshot().is_some_and(|s| s.text() != seen)
    });
    assert!(local.list_sessions().unwrap().iter().any(|i| i.id == id));
    drop(stuck);
}

fn screenfuls() -> haetty_proto::wire::CreateSpec {
    let mut s = run(
        "while :; do head -c 30000 /dev/urandom | base64 -w 398; done",
        "while ($true) { -join (1..398 | ForEach-Object { [char](65 + (Get-Random 26)) }) }",
    );
    s.size.cols = 400;
    s.size.rows = 120;
    s
}

#[test]
fn repeated_drops_of_every_kind_leave_no_client_thread_or_descriptor_behind() {
    let rig = start(Plan::new("ts-drop-repeat"));
    rig.listening();
    let local = rig.local();
    let id = local.create(ticking()).unwrap();
    let one = |kind: usize| match kind % 5 {
        0 => {
            let mut s = rig.welcomed("127.0.0.3", Role::Control);
            write_msg(&mut s, &ClientMsg::Attach { session: id.clone() }).unwrap();
            take_frames(&mut s, &id, 1);
        }
        1 => {
            let mut s = rig.welcomed("127.0.0.3", Role::Control);
            write_msg(&mut s, &ClientMsg::Attach { session: id.clone() }).unwrap();
            take_frames(&mut s, &id, 1);
            reset(s);
        }
        2 => {
            let mut s = rig.welcomed("127.0.0.3", Role::Control);
            write_msg(&mut s, &ClientMsg::Attach { session: id.clone() }).unwrap();
            take_frames(&mut s, &id, 1);
            s.shutdown(std::net::Shutdown::Write).unwrap();
            haetty_testkit::wait_until("the half-closed client gone", Duration::from_secs(20), || {
                attached_to(&local, &id) == 0
            });
        }
        3 => {
            let c = rig.over("127.0.0.3");
            let session = c.attach(&id, None).unwrap();
            wait_shows(&session, "tick");
        }
        _ => drop(rig.welcomed("127.0.0.3", Role::Control)),
    };
    for kind in 0..5 {
        one(kind);
    }
    wait_attached(&local, &id, 0);
    haetty_testkit::wait_until("the client table", Duration::from_secs(20), || counts(&local).0 == 1);
    let base = counts(&local);
    for kind in 0..30 {
        one(kind);
    }
    wait_attached(&local, &id, 0);
    haetty_testkit::wait_until("no thread or fd left", Duration::from_secs(30), || {
        let now = counts(&local);
        now.0 == base.0 && now.1 <= base.1 && now.2 <= base.2
    });
    assert!(local.list_sessions().unwrap().iter().any(|i| i.id == id));
}

#[test]
fn a_permission_question_pending_when_the_control_client_drops_is_still_pending_and_answerable_after_it_returns() {
    let rig = start(Plan::new("ts-drop-permission"));
    rig.listening();
    let (local, id) = fake_claude(&rig);
    hook(&rig, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&rig, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
    let attention = || local.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap().attention;
    assert_eq!(attention(), Attention::Ask);
    let first = rig.over("127.0.0.3");
    let session = first.attach(&id, None).unwrap();
    haetty_testkit::wait_until("the question on the mirror", Duration::from_secs(20), || {
        session.handle.claude().is_some_and(|c| c.attention == Attention::Ask)
    });
    drop(session);
    drop(first);
    wait_attached(&local, &id, 0);
    assert_eq!(attention(), Attention::Ask, "a client that left did not answer");
    let mut raw = rig.welcomed("127.0.0.3", Role::Control);
    write_msg(&mut raw, &ClientMsg::Attach { session: id.clone() }).unwrap();
    wait_attached(&local, &id, 1);
    reset(raw);
    wait_attached(&local, &id, 0);
    assert_eq!(attention(), Attention::Ask, "a reset did not answer either");
    let back = rig.over("127.0.0.3");
    let again = back.attach(&id, None).unwrap();
    haetty_testkit::wait_until("the question on the new mirror", Duration::from_secs(20), || {
        again.handle.claude().is_some_and(|c| c.attention == Attention::Ask)
    });
    let mut window = rig.welcomed("127.0.0.3", Role::Control);
    let write = ClientMsg::Write { session: id.clone(), origin: Origin::Program, bytes: Secret(b"y\r".to_vec()) };
    assert!(!taken_over(&mut window, write), "a program's input is held after the return too");
    assert_eq!(attention(), Attention::Ask);
    let press = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 30.0, 40.0);
    let click = ClientMsg::Mouse { session: id.clone(), origin: Origin::Human, mouse: WireMouse::from(&press) };
    assert!(taken_over(&mut window, click), "the person's click is taken");
    assert_eq!(attention(), Attention::None, "and answers");
}

#[test]
fn a_remote_tab_that_returns_attaches_the_same_session_and_its_screen_comes_back() {
    let rig = start(Plan::new("ts-drop-screen"));
    rig.listening();
    let local = rig.local();
    let id = local
        .create(run(
            "echo MARK-42; read x; echo GOT-$x; sleep 60",
            "'MARK-42'; $x = [Console]::ReadLine(); \"GOT-$x\"; Start-Sleep 60",
        ))
        .unwrap();
    let first = rig.over("127.0.0.3");
    let session = first.attach(&id, None).unwrap();
    wait_shows(&session, "MARK-42");
    drop(session);
    drop(first);
    wait_attached(&local, &id, 0);
    let back = rig.over("127.0.0.3");
    let listed = back.list_sessions().unwrap();
    assert_eq!(listed.iter().filter(|i| i.id == id).count(), 1, "{listed:?}");
    let again = back.attach(&id, None).unwrap();
    wait_shows(&again, "MARK-42");
    wait_attached(&local, &id, 1);
    again.handle.write(Origin::Human, b"back\r".to_vec());
    wait_shows(&again, "GOT-back");
}
