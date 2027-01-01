mod admit;
mod listener;
mod localapi;
#[cfg(windows)]
mod pipe;

use std::net::IpAddr;

pub use admit::{admit, in_tailnet, Admitted, Denied, Policy, Reason};
pub use listener::Provider;
pub(crate) use listener::{start, Door, Handle};
pub use localapi::{whois, ApiError, Status, Whois};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    On,
    Observe,
}

pub const DEFAULT_PORT: u16 = 47501;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub mode: Mode,
    pub port: u16,
    pub allow: Vec<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { mode: Mode::Off, port: DEFAULT_PORT, allow: vec![] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Right {
    View,
    Input,
}

impl Right {
    pub fn word(self) -> &'static str {
        match self {
            Right::View => "view",
            Right::Input => "input",
        }
    }
}

fn split_right(entry: &str) -> Option<(&str, Right)> {
    match entry.rsplit_once('/') {
        None => Some((entry, Right::Input)),
        Some((rest, w)) if w.eq_ignore_ascii_case("view") => Some((rest, Right::View)),
        Some((rest, w)) if w.eq_ignore_ascii_case("input") => Some((rest, Right::Input)),
        Some(_) => None,
    }
}

pub fn entry_right(entry: &str) -> Right {
    split_right(entry).map_or(Right::Input, |(_, r)| r)
}

fn split_pin(core: &str) -> (&str, Option<&str>) {
    match core.split_once('=') {
        Some((name, id)) => (name, Some(id)),
        None => (core, None),
    }
}

pub fn split_entry(entry: &str) -> (&str, Option<&str>) {
    split_pin(split_right(entry).map_or(entry, |(c, _)| c))
}

pub fn entry_text(name: &str, pin: Option<&str>, right: Right) -> String {
    let mut text = name.to_string();
    if let Some(id) = pin {
        text = format!("{text}={id}");
    }
    if right == Right::View {
        text.push_str("/view");
    }
    text
}

pub fn parse_allow(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(str::trim)
        .filter_map(|word| {
            let (core, right) = split_right(word)?;
            let (name, pin) = split_pin(core);
            let name = name.trim_end_matches('.').to_lowercase();
            match pin {
                _ if name.is_empty() || name.contains('/') => None,
                None => Some(entry_text(&name, None, right)),
                Some(id) if !id.is_empty() && !id.contains(['=', '/']) => Some(entry_text(&name, Some(id), right)),
                Some(_) => None,
            }
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    ViewOnly,
    ObserveOnly,
}

impl Refusal {
    pub fn label(self) -> &'static str {
        match self {
            Refusal::ViewOnly => "view only",
            Refusal::ObserveOnly => "observe only",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Refusal::ViewOnly => VIEW_ONLY,
            Refusal::ObserveOnly => OBSERVE_ONLY,
        }
    }
}

pub const VIEW_ONLY: &str = "view only";
pub const OBSERVE_ONLY: &str = "this daemon carries Observe and View only on the tailnet (tailnet-listen = observe)";

pub fn role_refusal(right: Right, observe_only: bool, role: haetty_proto::Role) -> Option<Refusal> {
    use haetty_proto::Role;
    match role {
        Role::View => None,
        _ if right == Right::View => Some(Refusal::ViewOnly),
        Role::Observe => None,
        _ if observe_only => Some(Refusal::ObserveOnly),
        _ => None,
    }
}

pub(crate) fn test_var(name: &str) -> Option<String> {
    test_var_in(|k| std::env::var(k).ok(), name)
}

fn test_var_in(get: impl Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    get("HAETTY_TEST_TMP")?;
    get(name).filter(|v| !v.is_empty())
}

pub(crate) fn ranges_apply() -> bool {
    test_addrs().is_none()
}

fn test_addrs() -> Option<Vec<IpAddr>> {
    addrs_of(test_var("HAETTY_TEST_TAILNET_ADDRS")?)
}

fn addrs_of(v: String) -> Option<Vec<IpAddr>> {
    Some(v.split([',', ' ']).filter_map(|a| a.trim().parse().ok()).filter(|a: &IpAddr| !a.is_unspecified()).collect())
}

pub fn bind_list(status: &Status) -> Vec<IpAddr> {
    let mut v: Vec<IpAddr> = vec![];
    for ip in &status.self_ips {
        if !ip.is_unspecified() && !ip.is_loopback() && in_tailnet(*ip) && !v.contains(ip) {
            v.push(*ip);
        }
    }
    v
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Readiness {
    Off,
    NotReady(String),
    Ready { addrs: Vec<IpAddr>, status: Status },
}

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

pub fn readiness(settings: &Settings) -> Readiness {
    readiness_of(settings, localapi::status, test_addrs())
}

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
            "the tailnet listener is not on this platform"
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
    fn an_entry_may_carry_the_stable_id_after_an_equals_sign_which_keeps_its_case() {
        assert_eq!(
            parse_allow("Pauli.=nAbC123CNTRL, dirac kramers=nK1CNTRL"),
            ["dirac", "kramers=nK1CNTRL", "pauli=nAbC123CNTRL"]
        );
        assert_eq!(split_entry("pauli=nAbC"), ("pauli", Some("nAbC")));
        assert_eq!(split_entry("pauli"), ("pauli", None));
    }

    #[test]
    fn a_malformed_pin_is_dropped_so_it_never_admits_by_name_alone() {
        assert_eq!(parse_allow("pauli=, =nAbC, a=b=c, dirac"), ["dirac"]);
        assert_eq!(parse_allow("pauli=nA, pauli"), ["pauli", "pauli=nA"]);
    }

    #[test]
    fn an_entry_may_end_in_a_right_and_a_bare_entry_is_input() {
        assert_eq!(
            parse_allow("Pauli/view, dirac=nDirac/VIEW kramers=nK1/input, phone/input, tab"),
            ["dirac=nDirac/view", "kramers=nK1", "pauli/view", "phone", "tab"]
        );
        assert_eq!(split_entry("pauli=nAbC/view"), ("pauli", Some("nAbC")));
        assert_eq!(split_entry("pauli/view"), ("pauli", None));
        assert_eq!(split_entry("pauli/input"), ("pauli", None));
        assert_eq!(entry_right("pauli=nAbC/view"), Right::View);
        assert_eq!(entry_right("pauli=nAbC"), Right::Input);
        assert_eq!(entry_right("pauli/input"), Right::Input);
        assert_eq!(Right::View.word(), "view");
        assert_eq!(Right::Input.word(), "input");
        assert!(Right::View < Right::Input);
    }

    #[test]
    fn an_entry_with_an_unknown_right_or_a_second_one_or_an_empty_name_is_dropped() {
        assert_eq!(parse_allow("pauli/edit, pauli/, /view, a/view/view, a=b/c/view, dirac"), ["dirac"]);
        assert_eq!(parse_allow("pauli=/view, =nA/view, a=b=c/view"), Vec::<String>::new());
    }

    #[test]
    fn the_text_of_an_entry_is_the_one_parse_allow_reads_back() {
        for (name, pin, right) in [
            ("pauli", None, Right::Input),
            ("pauli", None, Right::View),
            ("pauli", Some("nAbC"), Right::Input),
            ("pauli", Some("nAbC"), Right::View),
        ] {
            let text = entry_text(name, pin, right);
            assert_eq!(parse_allow(&text), std::slice::from_ref(&text));
            assert_eq!(split_entry(&text), (name, pin));
            assert_eq!(entry_right(&text), right);
        }
        assert_eq!(entry_text("pauli", Some("nAbC"), Right::View), "pauli=nAbC/view");
        assert_eq!(entry_text("pauli", None, Right::Input), "pauli");
    }

    #[test]
    fn a_view_entry_admits_the_view_role_only_and_an_input_entry_admits_control_and_view() {
        use haetty_proto::Role;
        let some = |r| Some(r);
        for role in [Role::Control, Role::Observe, Role::Report, Role::Task] {
            assert_eq!(role_refusal(Right::View, false, role), some(Refusal::ViewOnly), "{role:?}");
            assert_eq!(role_refusal(Right::View, true, role), some(Refusal::ViewOnly), "{role:?} in observe mode");
        }
        assert_eq!(role_refusal(Right::View, false, Role::View), None);
        assert_eq!(role_refusal(Right::View, true, Role::View), None);
        for role in [Role::Control, Role::Observe, Role::View] {
            assert_eq!(role_refusal(Right::Input, false, role), None, "{role:?}");
        }
    }

    #[test]
    fn the_observe_mode_admits_observe_and_view_and_refuses_control() {
        use haetty_proto::Role;
        assert_eq!(role_refusal(Right::Input, true, Role::Observe), None);
        assert_eq!(role_refusal(Right::Input, true, Role::View), None);
        assert_eq!(role_refusal(Right::Input, true, Role::Control), Some(Refusal::ObserveOnly));
        assert!(Refusal::ObserveOnly.text().contains("Observe and View only"));
        assert_eq!(Refusal::ViewOnly.text(), "view only");
        assert_eq!(Refusal::ViewOnly.label(), "view only");
        assert_eq!(Refusal::ObserveOnly.label(), "observe only");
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
