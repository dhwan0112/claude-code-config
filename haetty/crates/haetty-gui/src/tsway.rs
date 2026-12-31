use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use haetty_proto::client::{version_refusal, ConnectError};
use haetty_proto::transport::Stream;
use haetty_proto::wire::SessionInfo;
use haetty_proto::{Client, Role};

pub const CONNECT_WITHIN: Duration = Duration::from_secs(2);
pub const ANSWER_WITHIN: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Ssh,
    Ts,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub addr: Ipv4Addr,
    pub port: u16,
}

impl Target {
    pub fn parse(addr: &str, port: u16) -> Option<Target> {
        Some(Target { addr: addr.trim().parse().ok()?, port })
    }
}

pub fn first_ipv4(ips: &[String]) -> Option<Ipv4Addr> {
    ips.iter().find_map(|s| s.parse::<Ipv4Addr>().ok())
}

pub fn host_mark(host: &str, ts: bool, view: bool) -> String {
    match (ts, view) {
        (true, true) => format!("{host} ts view"),
        (true, false) => format!("{host} ts"),
        (false, _) => host.to_string(),
    }
}

pub fn view_hint(host: &str, me: &str) -> String {
    let me = if me.is_empty() { "THIS" } else { me };
    let short = crate::hosts::short(host);
    let name = if short.parse::<std::net::IpAddr>().is_ok() { short } else { short.split('.').next().unwrap_or(short) };
    format!("view only · on {name}: haetty tailnet allow {me} --input")
}

pub fn retry_as_view(reason: &str) -> bool {
    reason == haetty_daemon::tailnet::VIEW_ONLY || reason == haetty_daemon::tailnet::OBSERVE_ONLY
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Refused(String),
    NoAnswer(String),
}

pub fn connect(target: &Target) -> Result<Client, Failure> {
    match connect_as(target, Role::Control) {
        Err(Failure::Refused(r)) if retry_as_view(&r) => connect_as(target, Role::View),
        other => other,
    }
}

fn connect_as(target: &Target, role: Role) -> Result<Client, Failure> {
    connect_as_within(target, role, ANSWER_WITHIN)
}

fn connect_as_within(target: &Target, role: Role, answer_within: Duration) -> Result<Client, Failure> {
    let addr = SocketAddr::from((target.addr, target.port));
    let tcp = TcpStream::connect_timeout(&addr, CONNECT_WITHIN).map_err(|e| Failure::NoAnswer(io_words(&e)))?;
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(answer_within));
    let sock = std::sync::Arc::new(tcp);
    let stream = Stream::tcp_shared(sock.clone());
    match Client::over(stream, role, "gui") {
        Ok(client) => {
            let _ = sock.set_read_timeout(None);
            Ok(client)
        }
        Err(ConnectError::Refused(r)) => Err(Failure::Refused(r)),
        Err(ConnectError::Io(e)) => Err(Failure::NoAnswer(io_words(&e))),
        Err(other) => Err(Failure::NoAnswer(other.to_string())),
    }
}

pub fn dial(target: &Target) -> Result<(Client, Vec<SessionInfo>), Failure> {
    let client = connect(target)?;
    let live = client.list_sessions().map_err(|e| Failure::NoAnswer(e.to_string()))?;
    Ok((client, live))
}

pub struct Tried(pub Result<(Client, Vec<SessionInfo>), Failure>);

impl std::fmt::Debug for Tried {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Ok(_) => f.write_str("Tried(connected)"),
            Err(e) => write!(f, "Tried({e:?})"),
        }
    }
}

fn io_words(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        ConnectionRefused => "connection refused".into(),
        TimedOut | WouldBlock => "timed out".into(),
        UnexpectedEof | ConnectionReset | BrokenPipe | ConnectionAborted => "the connection ended".into(),
        _ => e.to_string(),
    }
}

pub fn stops(reason: &str) -> bool {
    let fixed = ["tagged", "shared", "other user", "not allowed"];
    fixed.contains(&reason)
        || reason.starts_with("remote haetty ")
        || reason.starts_with("this daemon carries Observe and View only")
        || reason.starts_with("Report is not accepted")
}

pub fn failure_text(host: &str, f: &Failure) -> String {
    let h = crate::hosts::short(host);
    match f {
        Failure::Refused(r) if r.starts_with("remote haetty ") => {
            format!("{r}, here {}", &version_refusal()["remote ".len()..])
        }
        Failure::Refused(r) => format!("refused by {h}: {r}"),
        Failure::NoAnswer(why) => format!("no answer from {h} on the tailnet ({why})"),
    }
}

pub fn text_stops(text: &str) -> Option<bool> {
    let rest = text.trim().strip_prefix("refused by ")?;
    let reason = rest.split_once(": ").map_or(rest, |(_, r)| r);
    Some(stops(reason))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum First {
    Ts(Target),
    Ssh,
    Plain,
}

pub fn first(online: Option<bool>, addr: Option<Ipv4Addr>, port: u16, ssh_daemon: bool) -> First {
    match (online, addr) {
        (Some(true), Some(addr)) => First::Ts(Target { addr, port }),
        _ if ssh_daemon => First::Ssh,
        _ => First::Plain,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    Ssh,
    Plain,
    Line(String),
}

pub fn then(host: &str, f: &Failure, ssh_daemon: bool) -> Then {
    match f {
        _ if ssh_daemon => Then::Ssh,
        Failure::NoAnswer(_) => Then::Plain,
        Failure::Refused(_) => Then::Line(failure_text(host, f)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn the_first_tailscale_ipv4_is_taken_and_nothing_else() {
        let ips = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(first_ipv4(&ips(&["fd7a:115c:a1e0::2", "100.64.0.2", "100.100.0.9"])), Some(addr("100.64.0.2")));
        assert_eq!(first_ipv4(&ips(&["fd7a:115c:a1e0::2", "nonsense"])), None);
        assert_eq!(first_ipv4(&ips(&["fd7a:115c:a1e0::2"])), None);
        assert_eq!(first_ipv4(&[]), None);
    }

    #[test]
    fn enter_tries_the_tailnet_first_for_an_online_device_with_an_address_only() {
        let a = Some(addr("100.64.0.2"));
        let t = First::Ts(Target { addr: addr("100.64.0.2"), port: 47501 });
        assert_eq!(first(Some(true), a, 47501, true), t);
        assert_eq!(first(Some(true), a, 47501, false), t);
        assert_eq!(first(Some(false), a, 47501, true), First::Ssh);
        assert_eq!(first(Some(false), a, 47501, false), First::Plain);
        assert_eq!(first(None, None, 47501, true), First::Ssh);
        assert_eq!(first(Some(true), None, 47501, false), First::Plain);
    }

    #[test]
    fn after_a_failed_tailnet_way_ssh_comes_when_the_host_has_it() {
        let no = Failure::NoAnswer("connection refused".into());
        let refused = Failure::Refused("not allowed".into());
        assert_eq!(then("pauli", &no, true), Then::Ssh);
        assert_eq!(then("pauli", &refused, true), Then::Ssh);
        assert_eq!(then("pauli", &no, false), Then::Plain);
        assert_eq!(then("kim@pauli", &refused, false), Then::Line("refused by pauli: not allowed".into()));
    }

    #[test]
    fn the_lines_name_the_refusal_and_the_versions() {
        let r = |s: &str| failure_text("kim@pauli", &Failure::Refused(s.into()));
        assert_eq!(r("not allowed"), "refused by pauli: not allowed");
        assert_eq!(r("whois failed"), "refused by pauli: whois failed");
        let version = r(&version_refusal());
        assert!(version.starts_with("remote haetty ") && version.contains(", here haetty "), "{version}");
        assert_eq!(
            failure_text("pauli", &Failure::NoAnswer("timed out".into())),
            "no answer from pauli on the tailnet (timed out)"
        );
    }

    #[test]
    fn refusals_that_will_not_change_stop_the_retries_and_the_others_do_not() {
        for s in ["tagged", "shared", "other user", "not allowed", "remote haetty 0.7.0 (protocol 24)"] {
            assert!(stops(s), "{s}");
        }
        assert!(stops("this daemon carries Observe and View only on the tailnet (tailnet-listen = observe)"));
        assert!(stops("Report is not accepted through the tailnet"));
        for s in ["whois failed", "own address", "expected Hello", "view only", ""] {
            assert!(!stops(s), "{s}");
        }
        assert_eq!(text_stops("refused by pauli: not allowed"), Some(true));
        assert_eq!(text_stops("refused by pauli: whois failed"), Some(false));
        assert_eq!(text_stops("no answer from pauli on the tailnet (timed out)"), None);
    }

    fn listening() -> (std::net::TcpListener, Target) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let t = Target { addr: addr("127.0.0.1"), port: l.local_addr().unwrap().port() };
        (l, t)
    }

    fn answer(l: std::net::TcpListener, with: haetty_proto::DaemonMsg) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let hello: haetty_proto::ClientMsg = haetty_proto::wire::read_msg(&mut s).unwrap();
            assert!(matches!(hello, haetty_proto::ClientMsg::Hello { role: Role::Control, .. }));
            haetty_proto::wire::write_msg(&mut s, &with).unwrap();
            let mut rest = [0u8; 64];
            let _ = std::io::Read::read(&mut s, &mut rest);
        })
    }

    #[test]
    fn a_welcome_gives_a_client_and_a_refusal_gives_its_reason() {
        let (l, t) = listening();
        let h = answer(l, haetty_proto::DaemonMsg::Welcome { version: haetty_proto::wire::VERSION, daemon_pid: 7 });
        let c = connect(&t).expect("welcome");
        assert_eq!(c.daemon_pid, 7);
        drop(c);
        h.join().unwrap();
        let (l, t) = listening();
        let h = answer(l, haetty_proto::DaemonMsg::Refused { reason: "not allowed".into() });
        assert_eq!(connect(&t).err(), Some(Failure::Refused("not allowed".into())));
        h.join().unwrap();
    }

    #[test]
    fn nothing_listening_or_no_answer_is_no_answer() {
        let (taken, t) = listening();
        let nobody = Target { addr: addr("127.0.0.2"), ..t };
        let got = connect(&nobody).err();
        assert!(matches!(got, Some(Failure::NoAnswer(_))), "{got:?}");
        drop(taken);
        let (l, t) = listening();
        let started = std::time::Instant::now();
        let h = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            std::thread::sleep(ANSWER_WITHIN + Duration::from_millis(500));
            drop(s);
        });
        assert_eq!(connect(&t).err(), Some(Failure::NoAnswer("timed out".into())));
        assert!(started.elapsed() < ANSWER_WITHIN + Duration::from_millis(400));
        h.join().unwrap();
    }

    fn scripted(
        l: std::net::TcpListener,
        script: impl FnOnce(&mut std::net::TcpStream) + Send + 'static,
    ) -> std::thread::JoinHandle<()> {
        use haetty_proto::wire::{read_msg, write_msg};
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let _: haetty_proto::ClientMsg = read_msg(&mut s).unwrap();
            write_msg(&mut s, &welcome_msg()).unwrap();
            script(&mut s);
        })
    }

    fn welcome_msg() -> haetty_proto::DaemonMsg {
        haetty_proto::DaemonMsg::Welcome { version: haetty_proto::wire::VERSION, daemon_pid: 5 }
    }

    fn a_spec() -> haetty_proto::wire::CreateSpec {
        haetty_proto::wire::CreateSpec {
            program: "sh".into(),
            args: vec![],
            cwd: None,
            env: vec![],
            size: haetty_proto::wire::Grid { cols: 80, rows: 24, cell_width: 9, cell_height: 18 },
            scrollback_limit: 1000,
            default_fg: [0, 0, 0],
            default_bg: [0, 0, 0],
            palette: vec![],
            cursor_color: None,
            claude_integration: false,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        }
    }

    fn next_msg(s: &mut std::net::TcpStream) -> haetty_proto::ClientMsg {
        haetty_proto::wire::read_msg(s).unwrap()
    }

    fn said(s: &mut std::net::TcpStream, m: haetty_proto::DaemonMsg) {
        haetty_proto::wire::write_msg(s, &m).unwrap();
    }

    #[test]
    fn a_link_that_ends_right_after_the_welcome_is_no_answer_at_once() {
        let (l, t) = listening();
        let h = scripted(l, |_| {});
        let started = std::time::Instant::now();
        let got = dial(&t);
        assert!(matches!(got, Err(Failure::NoAnswer(_))), "{:?}", got.err());
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
        h.join().unwrap();
    }

    #[test]
    fn a_link_that_ends_during_create_fails_the_create_at_once_and_marks_the_client_and_its_tabs_lost() {
        let (l, t) = listening();
        let h = scripted(l, |s| {
            assert!(matches!(next_msg(s), haetty_proto::ClientMsg::ListSessions));
            said(s, haetty_proto::DaemonMsg::Sessions(vec![]));
            assert!(matches!(next_msg(s), haetty_proto::ClientMsg::Attach { .. }));
            assert!(matches!(next_msg(s), haetty_proto::ClientMsg::Create { .. }));
        });
        let (c, live) = dial(&t).expect("welcome");
        assert!(live.is_empty() && !c.is_lost());
        let tab = c.attach("s1", None).unwrap();
        let started = std::time::Instant::now();
        let made = c.create(a_spec());
        assert!(made.is_err(), "{made:?}");
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
        h.join().unwrap();
        let end = std::time::Instant::now() + Duration::from_secs(10);
        while !c.is_lost() && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(c.is_lost());
        let mut events = vec![];
        while let Ok(e) = tab.events.recv_timeout(Duration::from_secs(5)) {
            let done = matches!(e, haetty_core::SessionEvent::Exited(_));
            events.push(e);
            if done {
                break;
            }
        }
        assert!(matches!(events.first(), Some(haetty_core::SessionEvent::Error(_))), "{events:?}");
        assert!(matches!(events.last(), Some(haetty_core::SessionEvent::Exited(_))), "{events:?}");
        let started = std::time::Instant::now();
        assert!(c.list_sessions().is_err());
        assert!(c.create(a_spec()).is_err());
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }

    #[test]
    fn the_tab_bar_marks_a_host_reached_through_the_tailnet() {
        assert_eq!(host_mark("pauli", true, false), "pauli ts");
        assert_eq!(host_mark("pauli", false, false), "pauli");
    }

    #[test]
    fn a_view_only_tab_has_view_after_ts_and_nothing_without_the_tailnet() {
        assert_eq!(host_mark("pauli", true, true), "pauli ts view");
        assert_eq!(host_mark("pauli", false, true), "pauli");
    }

    #[test]
    fn the_hint_of_a_view_only_tab_names_the_host_and_the_command_to_run_there() {
        assert_eq!(
            view_hint("kim@pauli.tail1.ts.net", "winpc"),
            "view only · on pauli: haetty tailnet allow winpc --input"
        );
        assert_eq!(view_hint("pauli", ""), "view only · on pauli: haetty tailnet allow THIS --input");
    }

    #[test]
    fn only_view_only_and_the_observe_mode_text_make_the_window_ask_again_as_view() {
        assert!(retry_as_view("view only"));
        assert!(retry_as_view(haetty_daemon::tailnet::OBSERVE_ONLY));
        for r in ["not allowed", "tagged", "other user", "whois failed", "View only", "view only ", ""] {
            assert!(!retry_as_view(r), "{r:?}");
        }
    }

    type Seen = std::sync::Arc<std::sync::Mutex<Vec<Role>>>;

    fn serve(l: std::net::TcpListener, answers: Vec<haetty_proto::DaemonMsg>) -> (Seen, std::thread::JoinHandle<()>) {
        let seen: Seen = Default::default();
        let log = seen.clone();
        let h = std::thread::spawn(move || {
            for with in answers {
                let (mut s, _) = l.accept().unwrap();
                let hello: haetty_proto::ClientMsg = haetty_proto::wire::read_msg(&mut s).unwrap();
                let haetty_proto::ClientMsg::Hello { role, .. } = hello else { panic!("no Hello") };
                log.lock().unwrap().push(role);
                haetty_proto::wire::write_msg(&mut s, &with).unwrap();
                let mut rest = [0u8; 64];
                let _ = std::io::Read::read(&mut s, &mut rest);
            }
        });
        (seen, h)
    }

    fn welcome() -> haetty_proto::DaemonMsg {
        haetty_proto::DaemonMsg::Welcome { version: haetty_proto::wire::VERSION, daemon_pid: 9 }
    }

    fn refused(why: &str) -> haetty_proto::DaemonMsg {
        haetty_proto::DaemonMsg::Refused { reason: why.into() }
    }

    #[test]
    fn a_daemon_that_says_view_only_is_asked_again_once_as_view() {
        let (l, t) = listening();
        let (seen, h) = serve(l, vec![refused("view only"), welcome()]);
        let c = connect(&t).expect("welcome as View");
        assert_eq!((c.role, c.daemon_pid), (Role::View, 9));
        drop(c);
        h.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), [Role::Control, Role::View]);
    }

    #[test]
    fn a_daemon_in_observe_mode_is_asked_again_as_view_too() {
        let (l, t) = listening();
        let (seen, h) = serve(l, vec![refused(haetty_daemon::tailnet::OBSERVE_ONLY), welcome()]);
        let c = connect(&t).expect("welcome as View");
        assert_eq!(c.role, Role::View);
        drop(c);
        h.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), [Role::Control, Role::View]);
    }

    #[test]
    fn the_second_ask_is_the_last_and_its_refusal_is_the_answer() {
        let (l, t) = listening();
        let (seen, h) = serve(l, vec![refused("view only"), refused("view only")]);
        assert_eq!(connect(&t).err(), Some(Failure::Refused("view only".into())));
        h.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), [Role::Control, Role::View], "never a third connection");
    }

    #[test]
    fn a_daemon_that_welcomes_control_or_refuses_for_another_reason_is_asked_once() {
        let (l, t) = listening();
        let (seen, h) = serve(l, vec![welcome()]);
        let c = connect(&t).expect("welcome as Control");
        assert_eq!(c.role, Role::Control);
        drop(c);
        h.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), [Role::Control]);
        let (l, t) = listening();
        let (seen, h) = serve(l, vec![refused("not allowed")]);
        assert_eq!(connect(&t).err(), Some(Failure::Refused("not allowed".into())));
        h.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), [Role::Control]);
    }

    #[test]
    fn an_idle_tailnet_client_does_not_drop_after_the_handshake_limit() {
        let (l, t) = listening();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let hello: haetty_proto::ClientMsg = haetty_proto::wire::read_msg(&mut s).unwrap();
            assert!(matches!(hello, haetty_proto::ClientMsg::Hello { role: Role::Control, .. }));
            haetty_proto::wire::write_msg(&mut s, &welcome()).unwrap();
            std::thread::sleep(Duration::from_millis(350));
            let msg: haetty_proto::ClientMsg = haetty_proto::wire::read_msg(&mut s).unwrap();
            assert!(matches!(msg, haetty_proto::ClientMsg::ListSessions));
            haetty_proto::wire::write_msg(&mut s, &haetty_proto::DaemonMsg::Sessions(vec![])).unwrap();
        });
        let c = connect_as_within(&t, Role::Control, Duration::from_millis(100)).expect("welcome");
        std::thread::sleep(Duration::from_millis(250));
        let sessions = c.list_sessions().expect("idle connection stays open past the handshake read limit");
        assert!(sessions.is_empty());
        drop(c);
        h.join().unwrap();
    }

    #[test]
    fn a_target_needs_an_ipv4_address() {
        assert_eq!(Target::parse("100.64.0.2", 47501), Some(Target { addr: addr("100.64.0.2"), port: 47501 }));
        assert_eq!(Target::parse("pauli", 47501), None);
        assert_eq!(Target::parse("fd7a::2", 47501), None);
    }
}
