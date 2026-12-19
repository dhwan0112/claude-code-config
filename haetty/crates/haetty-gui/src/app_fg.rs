use std::time::{Duration, Instant};

use super::{SidebarEvent, Tab, UserEvent, Win};

const STALE: Duration = Duration::from_secs(30);

impl Win {
    pub(super) fn tab_unintegrated(&self, t: &Tab, live: &[haetty_proto::SessionInfo]) -> bool {
        if cfg!(windows) {
            return t.unintegrated;
        }
        let pid = live.iter().find(|s| s.id == t.session.id).and_then(|s| s.pid);
        pid.is_some_and(|p| crate::fgproc::unintegrated_of(&[p]) == [true])
    }

    fn fg_targets(&self) -> Vec<(String, u32)> {
        self.tabs
            .iter()
            .filter(|t| t.remote.is_none() && t.exited.is_none() && t.claude.is_none())
            .filter(|t| !haetty_cc::settings::is_claude(&t.spec.program))
            .filter_map(|t| Some((t.session.id.clone(), t.session.handle.pid()?)))
            .collect()
    }

    pub(super) fn fg_scan_tick(&mut self, now: Instant) -> Option<Instant> {
        let due = self.fg_scan_at.is_none_or(|t| now.duration_since(t) >= super::app_sidebar::FG_EVERY);
        if due {
            self.fg_scan(now);
        }
        self.fg_scan_at.map(|t| t + super::app_sidebar::FG_EVERY)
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
                if t.unintegrated != fg {
                    t.unintegrated = fg;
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
