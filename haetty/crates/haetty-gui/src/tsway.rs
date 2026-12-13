//! The tailnet way to a remote daemon (design/14 §14.14.5, stage TS): a TCP connection to the device's first Tailscale
//! IPv4 address on `tailnet-port`, then the usual `Hello`. The daemon on the other side asks tailscaled who the peer is
//! and answers `Welcome` or `Refused` with its reason. Nothing is sent before the person's Enter (or a tab set's
//! reopen): no probing of devices in the background. A way that is refused or does not answer within a few seconds
//! gives way to the ssh bridge when the host has one (decision 33b).

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use haetty_proto::client::{version_refusal, ConnectError};
use haetty_proto::transport::Stream;
use haetty_proto::{Client, Role};

pub const CONNECT_WITHIN: Duration = Duration::from_secs(2);
pub const ANSWER_WITHIN: Duration = Duration::from_secs(3);

/// What a link connected through, for the tab's `ts` mark and the tab set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Ssh,
    Ts,
}

/// A device's address and the daemon's port there.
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

/// Why the tailnet way did not give a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The daemon answered `Refused` with this reason.
    Refused(String),
    /// Nothing listened, nothing answered in time, or the connection ended before an answer.
    NoAnswer(String),
}

/// Connects to `target` and says `Hello` as a Control client. The connect waits [`CONNECT_WITHIN`], the answer
/// [`ANSWER_WITHIN`] (the daemon asks tailscaled before it reads the `Hello`).
pub fn connect(target: &Target) -> Result<Client, Failure> {
    let addr = SocketAddr::from((target.addr, target.port));
    let tcp = TcpStream::connect_timeout(&addr, CONNECT_WITHIN).map_err(|e| Failure::NoAnswer(io_words(&e)))?;
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(ANSWER_WITHIN));
    let control = tcp.try_clone().map_err(|e| Failure::NoAnswer(io_words(&e)))?;
    let stream = Stream::tcp(tcp).map_err(|e| Failure::NoAnswer(io_words(&e)))?;
    match Client::over(stream, Role::Control, "gui") {
        Ok(client) => {
            let _ = control.set_read_timeout(None);
            Ok(client)
        }
        Err(ConnectError::Refused(r)) => Err(Failure::Refused(r)),
        Err(ConnectError::Io(e)) => Err(Failure::NoAnswer(io_words(&e))),
        Err(other) => Err(Failure::NoAnswer(other.to_string())),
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

/// The reason of a refusal that will not change until the person acts: another user's device, a tagged or shared
/// one, one `tailnet-allow` does not name, a daemon of another version or one that carries Observe only.
pub fn stops(reason: &str) -> bool {
    let fixed = ["tagged", "shared", "other user", "not allowed"];
    fixed.contains(&reason)
        || reason.starts_with("remote haetty ")
        || reason.starts_with("this daemon carries Observe only")
        || reason.starts_with("Report is not accepted")
}

/// The words a failed tailnet way leaves on the tab's line and in the link's state: the daemon's reason as
/// `refused by HOST: REASON` (a version refusal as the bridge says it, with both versions), else that nothing
/// answered.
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

/// Whether a failure text of [`failure_text`] stops the retries.
pub fn text_stops(text: &str) -> Option<bool> {
    let rest = text.trim().strip_prefix("refused by ")?;
    let reason = rest.split_once(": ").map_or(rest, |(_, r)| r);
    Some(stops(reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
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
        assert!(stops("this daemon carries Observe only on the tailnet (tailnet-listen = observe)"));
        assert!(stops("Report is not accepted through the tailnet"));
        for s in ["whois failed", "own address", "expected Hello", ""] {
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
        let (l, t) = listening();
        drop(l);
        assert!(matches!(connect(&t), Err(Failure::NoAnswer(_))));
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

    #[test]
    fn a_target_needs_an_ipv4_address() {
        assert_eq!(Target::parse("100.64.0.2", 47501), Some(Target { addr: addr("100.64.0.2"), port: 47501 }));
        assert_eq!(Target::parse("pauli", 47501), None);
        assert_eq!(Target::parse("fd7a::2", 47501), None);
    }
}
