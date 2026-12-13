//! The Processes overlay in the window (stage TM, design/16 §16.5): opened by the palette, its key or the sidebar's
//! line, it asks the daemon of the active tab's machine for the session's processes once a second while it is open and
//! never otherwise; `x` asks the same daemon to end the selected one, as the person's own key (`Origin::Human`). A child
//! of `app.rs` (it reaches `Win`'s fields); the model and the drawing are `crate::procview`.

use std::time::{Duration, Instant};

use haetty_proto::query::{ProcessRow, Query};
use haetty_proto::Origin;

use super::{now_ms, Win};
use crate::keymap::Chord;
use crate::procview::{Key, ProcView};

impl Win {
    pub(super) fn open_processes(&mut self) {
        let i = self.active;
        if self.tabs[i].exited.is_some() {
            self.show_hint("the tab's program has ended: no processes".into());
            return;
        }
        let t = &self.tabs[i];
        let view = ProcView::new(t.key(), t.session.id.clone(), self.host_of(i), t.name(), cfg!(windows));
        self.proc_view = Some(view);
        self.conn_view = None;
        self.host_view = None;
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        log::info!("processes: opened");
        self.procs_tick(Instant::now());
        self.full = true;
        self.recompose();
    }

    fn close_processes(&mut self) {
        if let Some(v) = self.proc_view.take() {
            log::info!("processes: closed after {} read(s)", v.reads);
        }
        self.full = true;
    }

    pub(super) fn procs_tick(&mut self, now: Instant) -> Option<Instant> {
        let v = self.proc_view.as_ref()?;
        let stale = self.tabs.get(self.active).is_none_or(|t| t.key() != v.key);
        if stale {
            self.close_processes();
            self.recompose();
            return None;
        }
        let ms = now_ms();
        let mut redraw = false;
        if let Some(v) = self.proc_view.as_mut() {
            redraw |= v.expire(ms);
        }
        if ProcView::due_now(self.proc_view.as_ref(), ms) {
            let session = self.tab().session.id.clone();
            let sent = self.ask_tab(self.active, Query::ListProcesses { session });
            if let Some(v) = self.proc_view.as_mut() {
                v.asked(ms);
                if !sent {
                    v.refused("the tab's machine is not connected");
                    redraw = true;
                }
            }
        }
        if redraw {
            self.recompose();
        }
        let next = self.proc_view.as_ref()?.next_ms();
        Some(now + Duration::from_millis(next.saturating_sub(ms)))
    }

    pub(super) fn procs_answered(&mut self, host: Option<String>, session: String, top: u32, rows: Vec<ProcessRow>) {
        let ms = now_ms();
        let Some(v) = self.proc_view.as_mut().filter(|v| v.host == host && v.session == session) else { return };
        let before = v.count();
        let first = !self.procs_last.contains_key(&v.key);
        v.set_rows(top, rows, ms);
        let (key, n) = (v.key.clone(), v.count());
        if first || n != before {
            log::info!("processes: {n} listed");
        }
        self.procs_last.insert(key, (n, ms));
        self.recompose();
    }

    pub(super) fn procs_refused(&mut self, host: &Option<String>, session: &str, why: &str) {
        if let Some(v) = self.proc_view.as_mut().filter(|v| v.host == *host && v.session == session) {
            v.refused(why);
            self.recompose();
        }
    }

    pub(super) fn proc_key(&mut self, chord: &Chord) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.proc_view.as_mut() else { return false };
        let plain = !(chord.ctrl || chord.alt || chord.sup || chord.shift);
        let key = if plain { chord.key.as_str() } else { "" };
        match v.key(key, area.saturating_sub(5)) {
            Key::Stay => {}
            Key::Close => self.close_processes(),
            Key::End(pid, start) => self.end_process(pid, start),
        }
        self.full = true;
        self.recompose();
        true
    }

    fn end_process(&mut self, pid: u32, start: u64) {
        let i = self.active;
        let session = self.tabs[i].session.id.clone();
        let result = match self.client_of(i) {
            Some(c) => c.end_process(&session, Origin::Human, pid, start).map_err(|e| e.to_string()).and_then(|r| r),
            None => Err("the tab's machine is not connected".into()),
        };
        let what = match &result {
            Ok(haetty_proto::wire::EndSignal::Term) => "term",
            Ok(haetty_proto::wire::EndSignal::Kill) => "kill",
            Err(_) => "refused",
        };
        log::info!("processes: end {pid}: {what}");
        if let Some(v) = self.proc_view.as_mut() {
            v.ended(result, now_ms());
            v.again();
        }
        self.procs_tick(Instant::now());
    }

    pub(super) fn procs_line(&self) -> Option<(String, Option<String>)> {
        let key = self.tab().key();
        let (n, at) = *self.procs_last.get(&key)?;
        if self.proc_view.as_ref().is_some_and(|v| v.key == key) {
            return Some((n.to_string(), None));
        }
        Some((n.to_string(), Some(format!("{} ago", crate::sidebar::age(now_ms().saturating_sub(at))))))
    }
}
