//! The daemon on the tailnet (stage TS, design/14 §14.14): the settings, what makes this node ready to listen, and
//! the rule for who is accepted. Off by default.

mod admit;
mod listener;
mod localapi;

use std::net::IpAddr;

pub use admit::{admit, in_tailnet, Denied, Policy, Reason};
pub use listener::Provider;
pub(crate) use listener::{start, Door, Handle};
pub use localapi::{whois, ApiError, Status, Whois};

/// `tailnet-listen`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    /// Control and Observe.
    On,
    /// Observe only.
    Observe,
}

/// The default of `tailnet-port` (decision 33a).
pub const DEFAULT_PORT: u16 = 47501;

/// `tailnet-listen`, `tailnet-port` and `tailnet-allow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    pub port: u16,
    /// Node names, lower case; empty accepts nobody (decision 33c).
    pub allow: Vec<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { mode: Mode::Off, port: DEFAULT_PORT, allow: vec![] }
    }
}

/// `tailnet-allow` as written: names separated by commas or spaces, lower case, without a final dot.
pub fn parse_allow(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|n| n.trim().trim_end_matches('.').to_lowercase())
        .filter(|n| !n.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// An environment variable of the tests, read only when `HAETTY_TEST_TMP` is set.
pub(crate) fn test_var(name: &str) -> Option<String> {
    test_var_in(|k| std::env::var(k).ok(), name)
}

fn test_var_in(get: impl Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    get("HAETTY_TEST_TMP")?;
    get(name).filter(|v| !v.is_empty())
}

/// Whether a peer must lie in the tailnet's ranges (not under the test override of the addresses).
pub(crate) fn ranges_apply() -> bool {
    test_addrs().is_none()
}

/// The addresses a test puts in place of the status's (`HAETTY_TEST_TAILNET_ADDRS`, space or comma separated).
fn test_addrs() -> Option<Vec<IpAddr>> {
    addrs_of(test_var("HAETTY_TEST_TAILNET_ADDRS")?)
}

fn addrs_of(v: String) -> Option<Vec<IpAddr>> {
    Some(v.split([',', ' ']).filter_map(|a| a.trim().parse().ok()).filter(|a: &IpAddr| !a.is_unspecified()).collect())
}

/// The addresses a listener may bind: this node's own that lie in the tailnet's two ranges. Never `0.0.0.0`, `::`,
/// loopback or an address of another interface.
pub fn bind_list(status: &Status) -> Vec<IpAddr> {
    let mut v: Vec<IpAddr> = vec![];
    for ip in &status.self_ips {
        if !ip.is_unspecified() && !ip.is_loopback() && in_tailnet(*ip) && !v.contains(ip) {
            v.push(*ip);
        }
    }
    v
}

/// Whether this node may listen now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Readiness {
    Off,
    /// Why not; one line, without any address or name of a peer.
    NotReady(String),
    Ready {
        addrs: Vec<IpAddr>,
        status: Status,
    },
}

/// The readiness for `settings` given what `fetch` reads from tailscaled: listening needs `tailnet-allow` not empty,
/// `BackendState = Running`, `TUN = true` and an untagged node with an address in the tailnet's ranges. `addrs`
/// replaces the status's addresses (and their range check) under the test override.
pub fn readiness_of(
    settings: &Settings,
    fetch: impl FnOnce() -> Result<Status, ApiError>,
    addrs: Option<Vec<IpAddr>>,
) -> Readiness {
    if settings.mode == Mode::Off {
        return Readiness::Off;
    }
    let not = |why: &str| Readiness::NotReady(why.to_string());
    if settings.allow.is_empty() {
        return not("tailnet-allow is empty, so nobody would be accepted");
    }
    let status = match fetch() {
        Ok(s) => s,
        Err(ApiError::Unsupported) => return not(&ApiError::Unsupported.to_string()),
        Err(e) => return not(&e.to_string()),
    };
    if status.backend != "Running" {
        return Readiness::NotReady(format!("tailscale is not running ({})", status.backend));
    }
    if !status.tun {
        return not("tailscaled is in userspace networking mode (no TUN): a connection would arrive on 127.0.0.1");
    }
    if status.self_tagged {
        return not("this node is tagged, so it has no user to match");
    }
    let addrs = match addrs {
        Some(a) => a,
        None => bind_list(&status),
    };
    if addrs.is_empty() {
        return not("this node has no tailnet address");
    }
    Readiness::Ready { addrs, status }
}

/// [`readiness_of`] with tailscaled's LocalAPI and the test override.
pub fn readiness(settings: &Settings) -> Readiness {
    readiness_of(settings, localapi::status, test_addrs())
}

/// `haetty status`'s line for the listener.
pub fn status_line(settings: &Settings, readiness: &Readiness) -> String {
    match readiness {
        Readiness::Off => "tailnet listener: off".to_string(),
        Readiness::NotReady(why) => format!("tailnet listener: not ready: {why}"),
        Readiness::Ready { addrs, .. } => format!(
            "tailnet listener: listening on {} address(es), port {}, {} node(s) allowed{}",
            addrs.len(),
            settings.port,
            settings.allow.len(),
            if settings.mode == Mode::Observe { ", observe only" } else { "" }
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn status(ips: &[&str]) -> Status {
        Status {
            backend: "Running".into(),
            tun: true,
            self_user: 7,
            self_tagged: false,
            self_ips: ips.iter().map(|s| ip(s)).collect(),
        }
    }

    fn on(allow: &[&str]) -> Settings {
        Settings { mode: Mode::On, port: 47501, allow: allow.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn the_bind_list_has_only_this_node_s_tailnet_addresses() {
        let st = status(&[
            "0.0.0.0",
            "::",
            "127.0.0.1",
            "::1",
            "192.168.1.5",
            "100.63.255.255",
            "100.128.0.0",
            "fd7a:115c:a1e1::1",
            "fe80::1",
            "100.64.0.0",
            "100.127.255.255",
            "100.100.1.1",
            "fd7a:115c:a1e0:ab12::1",
            "100.100.1.1",
        ]);
        assert_eq!(
            bind_list(&st),
            [ip("100.64.0.0"), ip("100.127.255.255"), ip("100.100.1.1"), ip("fd7a:115c:a1e0:ab12::1")]
        );
        assert!(bind_list(&status(&["0.0.0.0", "::", "127.0.0.1", "::1", "10.0.0.1"])).is_empty());
    }

    #[test]
    fn a_node_is_ready_only_when_running_with_tun_untagged_with_an_address_and_someone_allowed() {
        let ok = || Ok(status(&["100.64.0.1", "fd7a:115c:a1e0::1"]));
        let Readiness::Ready { addrs, .. } = readiness_of(&on(&["pauli"]), ok, None) else { panic!("not ready") };
        assert_eq!(addrs, [ip("100.64.0.1"), ip("fd7a:115c:a1e0::1")]);
        assert_eq!(readiness_of(&Settings::default(), ok, None), Readiness::Off);
        let not = |r: Readiness| match r {
            Readiness::NotReady(w) => w,
            other => panic!("{other:?}"),
        };
        assert!(not(readiness_of(&on(&[]), ok, None)).contains("tailnet-allow is empty"));
        let mut st = status(&["100.64.0.1"]);
        st.backend = "Stopped".into();
        assert!(not(readiness_of(&on(&["a"]), || Ok(st), None)).contains("not running (Stopped)"));
        let mut st = status(&["100.64.0.1"]);
        st.tun = false;
        assert!(not(readiness_of(&on(&["a"]), || Ok(st), None)).contains("userspace"));
        let mut st = status(&["100.64.0.1"]);
        st.self_tagged = true;
        assert!(not(readiness_of(&on(&["a"]), || Ok(st), None)).contains("tagged"));
        assert!(not(readiness_of(&on(&["a"]), || Ok(status(&["192.168.1.2"])), None)).contains("no tailnet address"));
        assert!(not(readiness_of(&on(&["a"]), || Err(ApiError::Timeout), None)).contains("did not answer"));
        assert_eq!(
            not(readiness_of(&on(&["a"]), || Err(ApiError::Unsupported), None)),
            "the tailnet listener is not on Windows yet"
        );
    }

    #[test]
    fn the_test_override_replaces_the_status_addresses_but_not_the_other_conditions() {
        let r = readiness_of(&on(&["a"]), || Ok(status(&[])), Some(vec![ip("127.0.0.2")]));
        assert!(matches!(r, Readiness::Ready { ref addrs, .. } if *addrs == [ip("127.0.0.2")]));
        let mut st = status(&[]);
        st.tun = false;
        assert!(matches!(readiness_of(&on(&["a"]), || Ok(st), Some(vec![ip("127.0.0.2")])), Readiness::NotReady(_)));
    }

    #[test]
    fn the_allow_list_is_names_in_lower_case() {
        assert_eq!(
            parse_allow("Pauli, dirac.  kramers.tail1.ts.net. ,pauli"),
            ["dirac", "kramers.tail1.ts.net", "pauli"]
        );
        assert!(parse_allow(" , ").is_empty());
    }

    #[test]
    fn the_status_line_says_what_the_listener_does() {
        let s = on(&["a", "b"]);
        assert_eq!(status_line(&s, &Readiness::Off), "tailnet listener: off");
        assert_eq!(status_line(&s, &Readiness::NotReady("x".into())), "tailnet listener: not ready: x");
        let ready = Readiness::Ready { addrs: vec![ip("100.64.0.1")], status: status(&["100.64.0.1"]) };
        assert_eq!(
            status_line(&s, &ready),
            "tailnet listener: listening on 1 address(es), port 47501, 2 node(s) allowed"
        );
    }

    #[test]
    fn the_test_override_is_read_only_with_the_test_folder_variable() {
        let vars = |with_tmp: bool| {
            move |k: &str| match k {
                "HAETTY_TEST_TMP" if with_tmp => Some("/x".to_string()),
                "HAETTY_TEST_TAILNET_ADDRS" => Some("127.0.0.2, 127.0.0.9, 0.0.0.0, ::".to_string()),
                "HAETTY_TEST_EMPTY" => Some(String::new()),
                _ => None,
            }
        };
        assert_eq!(test_var_in(vars(false), "HAETTY_TEST_TAILNET_ADDRS"), None);
        assert_eq!(test_var_in(vars(true), "HAETTY_TEST_EMPTY"), None);
        let v = test_var_in(vars(true), "HAETTY_TEST_TAILNET_ADDRS").unwrap();
        assert_eq!(addrs_of(v), Some(vec![ip("127.0.0.2"), ip("127.0.0.9")]));
    }
}
