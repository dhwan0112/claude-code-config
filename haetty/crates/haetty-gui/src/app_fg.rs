use std::time::{Duration, Instant};

use super::app_sidebar::FG_EVERY;
use super::{SidebarEvent, Tab, UserEvent, Win};

const STALE: Duration = Duration::from_secs(30);

fn next_look(scanned: Option<Instant>, busy: bool, now: Instant) -> Option<Instant> {
    match scanned.map(|t| t + FG_EVERY) {
        Some(t) if t > now => Some(t),
        _ if busy => Some(now + FG_EVERY),
        _ => None,
    }
}

impl Win {
    pub(super) fn tab_unintegrated(&self, t: &Tab, live: &[haetty_proto::SessionInfo]) -> bool {
        if t.spec.plain {
            return false;
        }
        if cfg!(windows) {
            return t.outside_integration();
        }
        let pid = live.iter().find(|s| s.id == t.session.id).and_then(|s| s.pid);
        pid.is_some_and(|p| crate::fgproc::unintegrated_of(&[p]) == [true])
    }

    fn fg_targets(&self) -> Vec<(String, u32)> {
        self.tabs
            .iter()
            .filter(|t| t.remote.is_none() && t.claude.is_none())
            .filter(|t| !haetty_cc::settings::is_claude(&t.spec.program))
            .filter_map(|t| Some((t.session.id.clone(), t.shell_pid()?)))
            .collect()
    }

    pub(super) fn fg_scan_tick(&mut self, now: Instant) -> Option<Instant> {
        let due = self.fg_scan_at.is_none_or(|t| now.duration_since(t) >= FG_EVERY);
        if due {
            self.fg_scan(now);
        }
        next_look(self.fg_scan_at, self.fg_scan_busy, now)
    }

    pub(super) fn fg_scan(&mut self, now: Instant) {
        if self.fg_scan_busy && self.fg_scan_at.is_some_and(|t| now.duration_since(t) < STALE) {
            return;
        }
        let targets = self.fg_targets();
        if targets.is_empty() {
            return;
        }
        self.fg_scan_at = Some(now);
        self.fg_scan_busy = true;
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("haetty-fg".into()).spawn(move || {
            let pids: Vec<u32> = targets.iter().map(|(_, p)| *p).collect();
            let found = crate::fgproc::unintegrated_of(&pids);
            let out = targets.into_iter().map(|(id, _)| id).zip(found).collect();
            let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Unintegrated(out)));
        });
        if spawned.is_err() {
            self.fg_scan_busy = false;
        }
    }

    pub(super) fn fg_scanned(&mut self, found: Vec<(String, bool)>) {
        self.fg_scan_busy = false;
        let mut changed = false;
        for (id, fg) in found {
            if let Some(t) = self.tabs.iter_mut().find(|t| t.session.id == id && t.remote.is_none()) {
                let fg = fg.then_some(crate::fgproc::ClaudeKind::Outside);
                if t.fg_claude != fg {
                    t.fg_claude = fg;
                    changed = true;
                }
            }
        }
        if changed && self.session_view.is_some() {
            self.sessions_again();
            self.full = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_look_is_never_due_already() {
        let start = Instant::now();
        for ms in [0, 1, 1999, 2000, 2001, 29_999, 30_000, 600_000] {
            let now = start + Duration::from_millis(ms);
            for busy in [false, true] {
                for scanned in [None, Some(start)] {
                    let next = next_look(scanned, busy, now);
                    assert!(next.is_none_or(|t| t > now), "{ms} ms after the scan, busy {busy}: {next:?}");
                    assert!(!busy || next.is_some(), "a scan that hangs is looked at again");
                }
            }
        }
        assert_eq!(next_look(Some(start), false, start), Some(start + FG_EVERY));
        assert_eq!(next_look(Some(start), false, start + FG_EVERY), None, "no shell tab left: nothing to wake for");
    }
}
