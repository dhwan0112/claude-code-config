use haetty_proto::wire::{ClientMsg, DaemonMsg, SenderCheck, SessionId, SessionState};

use crate::{procs, ClientId, Daemon};

pub(crate) const CHECKED: bool = cfg!(any(target_os = "linux", target_os = "macos"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Peer {
    Unchecked,
    Unknown,
    Line(Vec<u32>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Unchecked,
    Unknown,
    Outside,
    Tab(SessionId),
}

pub(crate) fn of(pid: Option<u32>) -> Peer {
    if !CHECKED {
        return Peer::Unchecked;
    }
    match pid.map(procs::line) {
        Some(line) if !line.is_empty() => Peer::Line(line),
        _ => Peer::Unknown,
    }
}

fn origin(peer: Peer, tab_of: impl Fn(u32) -> Option<SessionId>) -> Origin {
    match peer {
        Peer::Unchecked => Origin::Unchecked,
        Peer::Unknown => Origin::Unknown,
        Peer::Line(line) => line.into_iter().find_map(tab_of).map_or(Origin::Outside, Origin::Tab),
    }
}

fn check(origin: &Origin, named: Option<&str>) -> Result<Option<SenderCheck>, String> {
    match (origin, named) {
        (Origin::Unchecked, _) => Ok(None),
        (Origin::Tab(tab), Some(s)) if tab == s => Ok(Some(SenderCheck::Verified)),
        (Origin::Tab(tab), Some(s)) => {
            Err(format!("this command runs in session {tab}, not in session {s}, which it names; nothing was sent"))
        }
        _ => Ok(Some(SenderCheck::NotVerified)),
    }
}

fn no_take(origin: &Origin) -> Option<String> {
    let why = match origin {
        Origin::Unchecked | Origin::Outside => return None,
        Origin::Unknown => "haetty cannot tell where this connection comes from".to_string(),
        Origin::Tab(tab) => format!("this connection comes from session {tab}"),
    };
    Some(format!("{why}; a message is taken in a haetty window that was not started in a tab"))
}

impl Daemon {
    pub(crate) fn origin_of(&self, peer: Peer) -> Origin {
        origin(peer, |pid| {
            self.sessions
                .iter()
                .find(|(_, s)| s.info.pid == Some(pid) && s.info.state == SessionState::Running)
                .map(|(id, _)| id.clone())
        })
    }

    pub(crate) fn sender_check(&self, c: ClientId, named: Option<&str>) -> Result<Option<SenderCheck>, String> {
        let origin = self.clients.get(&c).map_or(&Origin::Unknown, |cl| &cl.origin);
        check(origin, named)
    }

    pub(crate) fn take_from_a_tab(&self, c: ClientId, m: &ClientMsg) -> Option<DaemonMsg> {
        let ClientMsg::TakeMessage { req, .. } = m else { return None };
        let cl = self.clients.get(&c).filter(|cl| cl.role == haetty_proto::Role::Control && !cl.via.is_remote())?;
        no_take(&cl.origin).map(|why| DaemonMsg::MessageResult { req: *req, result: Err(why) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(s: &str) -> Origin {
        Origin::Tab(s.into())
    }

    #[test]
    fn the_nearest_tab_above_a_process_is_its_tab() {
        let tab_of = |pid: u32| (pid == 20 || pid == 40).then(|| format!("s{pid}"));
        let at = |line: &[u32]| origin(Peer::Line(line.to_vec()), tab_of);
        assert_eq!(at(&[9, 20, 30, 40, 1]), tab("s20"));
        assert_eq!(at(&[40]), tab("s40"), "the tab's own program");
        assert_eq!(at(&[9, 30, 1]), Origin::Outside);
        assert_eq!(origin(Peer::Unknown, tab_of), Origin::Unknown);
        assert_eq!(origin(Peer::Unchecked, tab_of), Origin::Unchecked);
    }

    #[test]
    fn a_sender_is_verified_in_its_own_tab_refused_in_another_and_else_not_verified() {
        assert_eq!(check(&tab("s1"), Some("s1")), Ok(Some(SenderCheck::Verified)));
        let e = check(&tab("s1"), Some("s2")).unwrap_err();
        assert!(e.contains("runs in session s1") && e.contains("session s2"), "{e}");
        let not = Ok(Some(SenderCheck::NotVerified));
        for (origin, named) in
            [(tab("s1"), None), (Origin::Outside, Some("s1")), (Origin::Outside, None), (Origin::Unknown, Some("s1"))]
        {
            assert_eq!(check(&origin, named), not, "{origin:?} {named:?}");
        }
        assert_eq!(check(&Origin::Unchecked, Some("s1")), Ok(None), "a system without the check says nothing");
    }

    #[test]
    fn a_message_is_taken_only_by_a_connection_known_to_come_from_no_tab() {
        assert_eq!(no_take(&Origin::Outside), None);
        assert_eq!(no_take(&Origin::Unchecked), None);
        assert!(no_take(&tab("s3")).unwrap().contains("session s3"));
        assert!(no_take(&Origin::Unknown).unwrap().contains("cannot tell"));
    }
}
