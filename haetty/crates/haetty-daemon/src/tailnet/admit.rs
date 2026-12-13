//! Who a tailnet connection may be (design/14 §14.14.4, "Who is accepted", steps 1 to 6): a pure function of what
//! tailscaled said and the settings. Step 7, the `Hello` and its version, is the listener's.

use std::net::IpAddr;

use super::localapi::{ApiError, Status, Whois};

/// Why a connection was refused; [`Reason::text`] is what the `Refused` message and the log line say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Tagged,
    Shared,
    OtherUser,
    NotAllowed,
    WhoisFailed,
    OwnAddress,
    Version,
}

impl Reason {
    pub fn text(self) -> &'static str {
        match self {
            Reason::Tagged => "tagged",
            Reason::Shared => "shared",
            Reason::OtherUser => "other user",
            Reason::NotAllowed => "not allowed",
            Reason::WhoisFailed => "whois failed",
            Reason::OwnAddress => "own address",
            Reason::Version => "version",
        }
    }
}

/// A refusal: the reason, and the peer's node name when whois gave one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denied {
    pub reason: Reason,
    pub node: Option<String>,
}

/// What the rule needs besides the peer.
pub struct Policy<'a> {
    pub status: &'a Status,
    pub allow: &'a [String],
    /// The addresses the listener is bound to.
    pub bound: &'a [IpAddr],
    /// Whether the peer must lie in the tailnet's ranges (off only under the test override).
    pub ranges: bool,
}

/// Whether `ip` is one of the tailnet's addresses: `100.64.0.0/10` or `fd7a:115c:a1e0::/48`.
pub fn in_tailnet(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            o[0] == 100 && (64..=127).contains(&o[1])
        }
        IpAddr::V6(a) => a.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

fn denied(reason: Reason, node: Option<&str>) -> Denied {
    Denied { reason, node: node.map(str::to_string) }
}

/// The node name (without the tailnet suffix) of the peer `peer`, which connected to `local`; or why not. `whois` is
/// asked only when step 1 holds.
pub fn admit(
    p: &Policy,
    local: IpAddr,
    peer: IpAddr,
    whois: impl FnOnce() -> Result<Whois, ApiError>,
) -> Result<String, Denied> {
    if !p.bound.contains(&local) {
        return Err(denied(Reason::WhoisFailed, None));
    }
    if p.status.self_ips.contains(&peer) || p.bound.contains(&peer) {
        return Err(denied(Reason::OwnAddress, None));
    }
    if p.ranges && !in_tailnet(peer) {
        return Err(denied(Reason::WhoisFailed, None));
    }
    let w = whois().map_err(|_| denied(Reason::WhoisFailed, None))?;
    let node = Some(w.short_name());
    if w.tagged {
        return Err(denied(Reason::Tagged, node));
    }
    if w.sharer != 0 {
        return Err(denied(Reason::Shared, node));
    }
    let me = p.status.self_user;
    if me == 0 || w.user != me || w.profile != me {
        return Err(denied(Reason::OtherUser, node));
    }
    if !p.allow.iter().any(|a| a == w.short_name() || *a == w.name) {
        return Err(denied(Reason::NotAllowed, node));
    }
    Ok(w.short_name().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn status() -> Status {
        Status {
            backend: "Running".into(),
            tun: true,
            self_user: 7,
            self_tagged: false,
            self_ips: vec![ip("100.64.0.1")],
        }
    }

    fn whois() -> Whois {
        Whois { name: "pauli.tail1.ts.net".into(), tagged: false, sharer: 0, user: 7, profile: 7 }
    }

    fn run(
        st: &Status,
        allow: &[&str],
        local: &str,
        peer: &str,
        w: Result<Whois, ApiError>,
    ) -> (Result<String, Denied>, bool) {
        let allow: Vec<String> = allow.iter().map(|a| a.to_string()).collect();
        let bound = [ip("100.64.0.1")];
        let p = Policy { status: st, allow: &allow, bound: &bound, ranges: true };
        let mut asked = false;
        let r = admit(&p, ip(local), ip(peer), || {
            asked = true;
            w
        });
        (r, asked)
    }

    fn refused(r: (Result<String, Denied>, bool)) -> (Reason, Option<String>) {
        let d = r.0.unwrap_err();
        (d.reason, d.node)
    }

    #[test]
    fn the_person_s_own_allowed_node_is_accepted_by_its_short_name() {
        let (r, asked) = run(&status(), &["pauli"], "100.64.0.1", "100.64.0.2", Ok(whois()));
        assert_eq!(r, Ok("pauli".into()));
        assert!(asked);
        let (r, _) = run(&status(), &["pauli.tail1.ts.net"], "100.64.0.1", "100.64.0.2", Ok(whois()));
        assert_eq!(r, Ok("pauli".into()), "the full name matches too");
    }

    #[test]
    fn step_1_a_peer_that_is_one_of_this_node_s_addresses_is_refused_without_asking_whois() {
        let r = run(&status(), &["pauli"], "100.64.0.1", "100.64.0.1", Ok(whois()));
        assert!(!r.1, "whois is not asked");
        assert_eq!(refused(r), (Reason::OwnAddress, None));
        let mut st = status();
        st.self_ips.push(ip("fd7a:115c:a1e0::1"));
        assert_eq!(refused(run(&st, &["pauli"], "100.64.0.1", "fd7a:115c:a1e0::1", Ok(whois()))).0, Reason::OwnAddress);
    }

    #[test]
    fn step_1_a_peer_outside_the_tailnet_or_a_connection_to_another_address_is_refused() {
        for peer in ["192.168.1.5", "127.0.0.1", "100.128.0.1", "100.63.255.255"] {
            let r = run(&status(), &["pauli"], "100.64.0.1", peer, Ok(whois()));
            assert!(!r.1);
            assert_eq!(refused(r).0, Reason::WhoisFailed, "{peer}");
        }
        assert_eq!(refused(run(&status(), &["pauli"], "100.64.0.9", "100.64.0.2", Ok(whois()))).0, Reason::WhoisFailed);
    }

    #[test]
    fn step_2_whois_that_fails_in_any_way_refuses() {
        for e in [
            ApiError::Http(404),
            ApiError::Http(403),
            ApiError::Timeout,
            ApiError::Bad("x".into()),
            ApiError::Unreachable("NotFound".into()),
            ApiError::Unsupported,
        ] {
            assert_eq!(
                refused(run(&status(), &["pauli"], "100.64.0.1", "100.64.0.2", Err(e))),
                (Reason::WhoisFailed, None)
            );
        }
    }

    #[test]
    fn step_3_a_tagged_node_is_refused_even_when_its_user_is_mine() {
        let mut w = whois();
        w.tagged = true;
        assert_eq!(
            refused(run(&status(), &["pauli"], "100.64.0.1", "100.64.0.2", Ok(w))),
            (Reason::Tagged, Some("pauli".into()))
        );
    }

    #[test]
    fn step_4_a_shared_node_is_refused() {
        let mut w = whois();
        w.sharer = 9;
        assert_eq!(refused(run(&status(), &["pauli"], "100.64.0.1", "100.64.0.2", Ok(w))).0, Reason::Shared);
    }

    #[test]
    fn step_5_another_user_is_refused_by_node_user_or_profile_and_nobody_matches_user_zero() {
        let mut w = whois();
        w.user = 8;
        assert_eq!(refused(run(&status(), &["pauli"], "100.64.0.1", "100.64.0.2", Ok(w))).0, Reason::OtherUser);
        let mut w = whois();
        w.profile = 8;
        assert_eq!(refused(run(&status(), &["pauli"], "100.64.0.1", "100.64.0.2", Ok(w))).0, Reason::OtherUser);
        let mut st = status();
        st.self_user = 0;
        let mut w = whois();
        (w.user, w.profile) = (0, 0);
        assert_eq!(refused(run(&st, &["pauli"], "100.64.0.1", "100.64.0.2", Ok(w))).0, Reason::OtherUser);
    }

    #[test]
    fn step_6_a_node_not_in_the_allow_list_is_refused_and_an_empty_list_accepts_nobody() {
        assert_eq!(
            refused(run(&status(), &["dirac"], "100.64.0.1", "100.64.0.2", Ok(whois()))),
            (Reason::NotAllowed, Some("pauli".into()))
        );
        assert_eq!(refused(run(&status(), &[], "100.64.0.1", "100.64.0.2", Ok(whois()))).0, Reason::NotAllowed);
    }

    #[test]
    fn the_steps_apply_in_their_order() {
        let mut w = whois();
        (w.tagged, w.sharer, w.user) = (true, 9, 8);
        assert_eq!(refused(run(&status(), &[], "100.64.0.1", "100.64.0.2", Ok(w.clone()))).0, Reason::Tagged);
        w.tagged = false;
        assert_eq!(refused(run(&status(), &[], "100.64.0.1", "100.64.0.2", Ok(w.clone()))).0, Reason::Shared);
        w.sharer = 0;
        assert_eq!(refused(run(&status(), &[], "100.64.0.1", "100.64.0.2", Ok(w))).0, Reason::OtherUser);
    }

    #[test]
    fn the_test_override_skips_the_range_check_only() {
        let st = status();
        let allow = vec!["pauli".to_string()];
        let bound = [ip("127.0.0.2")];
        let p = Policy { status: &st, allow: &allow, bound: &bound, ranges: false };
        assert_eq!(admit(&p, ip("127.0.0.2"), ip("127.0.0.3"), || Ok(whois())), Ok("pauli".into()));
        assert_eq!(refused_of(admit(&p, ip("127.0.0.2"), ip("127.0.0.2"), || Ok(whois()))), Reason::OwnAddress);
    }

    fn refused_of(r: Result<String, Denied>) -> Reason {
        r.unwrap_err().reason
    }

    #[test]
    fn the_reasons_read_as_the_design_names_them() {
        let all = [
            Reason::Tagged,
            Reason::Shared,
            Reason::OtherUser,
            Reason::NotAllowed,
            Reason::WhoisFailed,
            Reason::OwnAddress,
            Reason::Version,
        ];
        let texts: Vec<&str> = all.iter().map(|r| r.text()).collect();
        assert_eq!(texts, ["tagged", "shared", "other user", "not allowed", "whois failed", "own address", "version"]);
    }
}
