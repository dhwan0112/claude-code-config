use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use haetty_proto::wire::{ClientMsg, DaemonMsg, SenderCheck, SessionId, SessionState};

use crate::{procs, ClientId, Daemon};

pub(crate) const CHECKED: bool = cfg!(any(target_os = "linux", target_os = "macos"));

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Peer {
    Unchecked,
    Unknown,
    Line { pids: Vec<u32>, haetty: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Unchecked,
    Unknown,
    Outside,
    Haetty,
    Tab(SessionId),
}

pub(crate) fn of(pid: Option<u32>) -> Peer {
    if !CHECKED {
        return Peer::Unchecked;
    }
    let own = own();
    let Some(pid) = pid else { return Peer::Unknown };
    match procs::line(pid) {
        pids if pids.is_empty() => Peer::Unknown,
        pids => Peer::Line { pids, haetty: own.zip(procs::exe(pid)).is_some_and(|(own, exe)| own.runs(&exe)) },
    }
}

struct Own {
    exe: PathBuf,
    installed: Option<(PathBuf, OsString)>,
}

impl Own {
    fn of(exe: PathBuf) -> Own {
        Own { installed: installed(&exe), exe }
    }

    fn runs(&self, exe: &Path) -> bool {
        self.exe == exe || self.installed.is_some() && self.installed == installed(exe)
    }
}

fn installed(exe: &Path) -> Option<(PathBuf, OsString)> {
    let version = exe.parent().filter(|d| d.join("INSTALLED").is_file())?;
    Some((version.parent()?.to_path_buf(), exe.file_name()?.to_owned()))
}

fn own() -> Option<&'static Own> {
    static OWN: OnceLock<Option<Own>> = OnceLock::new();
    OWN.get_or_init(|| procs::exe(std::process::id()).map(Own::of)).as_ref()
}

fn origin(peer: Peer, tab_of: impl Fn(u32) -> Option<SessionId>) -> Origin {
    match peer {
        Peer::Unchecked => Origin::Unchecked,
        Peer::Unknown => Origin::Unknown,
        Peer::Line { pids, haetty } => {
            let none = if haetty { Origin::Haetty } else { Origin::Outside };
            pids.into_iter().find_map(tab_of).map_or(none, Origin::Tab)
        }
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
        Origin::Unchecked | Origin::Haetty => return None,
        Origin::Outside => "this connection does not come from haetty itself".to_string(),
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
        let by = |line: &[u32], haetty| origin(Peer::Line { pids: line.to_vec(), haetty }, tab_of);
        let at = |line: &[u32]| by(line, false);
        assert_eq!(at(&[9, 20, 30, 40, 1]), tab("s20"));
        assert_eq!(at(&[40]), tab("s40"), "the tab's own program");
        assert_eq!(at(&[9, 30, 1]), Origin::Outside);
        assert_eq!(by(&[9, 30, 1], true), Origin::Haetty);
        assert_eq!(by(&[9, 20, 1], true), tab("s20"), "haetty itself in a tab is that tab's");
        assert_eq!(origin(Peer::Unknown, tab_of), Origin::Unknown);
        assert_eq!(origin(Peer::Unchecked, tab_of), Origin::Unchecked);
    }

    #[test]
    fn a_sender_is_verified_in_its_own_tab_refused_in_another_and_else_not_verified() {
        assert_eq!(check(&tab("s1"), Some("s1")), Ok(Some(SenderCheck::Verified)));
        let e = check(&tab("s1"), Some("s2")).unwrap_err();
        assert!(e.contains("runs in session s1") && e.contains("session s2"), "{e}");
        let not = Ok(Some(SenderCheck::NotVerified));
        for (origin, named) in [
            (tab("s1"), None),
            (Origin::Outside, Some("s1")),
            (Origin::Outside, None),
            (Origin::Haetty, Some("s1")),
            (Origin::Unknown, Some("s1")),
        ] {
            assert_eq!(check(&origin, named), not, "{origin:?} {named:?}");
        }
        assert_eq!(check(&Origin::Unchecked, Some("s1")), Ok(None), "a system without the check says nothing");
    }

    #[test]
    fn a_message_is_taken_only_by_haetty_itself_outside_every_tab() {
        assert_eq!(no_take(&Origin::Haetty), None);
        assert!(no_take(&Origin::Outside).unwrap().contains("does not come from haetty itself"));
        assert_eq!(no_take(&Origin::Unchecked), None);
        assert!(no_take(&tab("s3")).unwrap().contains("session s3"));
        assert!(no_take(&Origin::Unknown).unwrap().contains("cannot tell"));
    }

    #[test]
    fn haetty_itself_is_the_daemons_file_or_the_same_file_of_another_installed_version() {
        let dir = haetty_testkit::run_dir("peer-own");
        let file = |folder: &str, name: &str, installed: bool| {
            let at = dir.join(folder);
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join(name), b"x").unwrap();
            if installed {
                std::fs::write(at.join("INSTALLED"), b"").unwrap();
            }
            at.join(name)
        };
        let old = file("opt/1", "haetty", true);
        let new = file("opt/2", "haetty", true);
        let own = Own::of(old.clone());
        assert!(own.runs(&old) && own.runs(&new), "a window just updated and the daemon that still runs");
        std::fs::remove_dir_all(dir.join("opt/1")).unwrap();
        assert!(own.runs(&new), "also when the old version's folder is gone");
        for other in [
            file("opt/2", "other", true),
            file("opt/3", "haetty", false),
            file("elsewhere/2", "haetty", true),
            file("bin", "haetty", false),
        ] {
            assert!(!own.runs(&other), "{other:?}");
        }
        let built = Own::of(file("build", "haetty", false));
        assert!(!built.runs(&file("build2", "haetty", false)) && !built.runs(&new), "a build is only its own file");
        haetty_testkit::remove_dir_all(&dir);
    }
}
