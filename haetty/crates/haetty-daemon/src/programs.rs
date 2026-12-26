use haetty_cc::programs::codex::codex_step;
use haetty_cc::programs::{self, Step};
use haetty_cc::Json;
use haetty_core::{ProgramStatus, StatusApp};
use haetty_proto::wire::{DaemonMsg, ProgramKind, ProgramMark, ProgramSource};

use crate::{now_ms, Daemon};

fn hook_kind(prefix: &str) -> Option<ProgramKind> {
    ProgramKind::from_name(prefix).filter(|k| matches!(k, ProgramKind::Agy | ProgramKind::Codex))
}

fn osc_kind(app: Option<StatusApp>) -> Option<ProgramKind> {
    match app {
        Some(StatusApp::OpenCode) => Some(ProgramKind::OpenCode),
        Some(StatusApp::Other) | None => None,
    }
}

impl Daemon {
    pub(crate) fn program_report(&mut self, sid: &str, what: &str, json: &str, now: u64) {
        let (prefix, named) = what.split_once(':').unwrap_or((what, ""));
        if let Some(s) = self.sessions.get_mut(sid).filter(|s| s.claude.is_none()) {
            s.hook_mode = None;
        }
        let Some(kind) = hook_kind(prefix) else {
            log::debug!("{what} for session {sid}: not a program that reports through hooks");
            return;
        };
        let j = match Json::parse(json) {
            Ok(j) => j,
            Err(e) => {
                log::warn!("{what} for {sid}: payload is not JSON ({} bytes): {e}", json.len());
                return;
            }
        };
        let event = if named.is_empty() { programs::event_name(&j).unwrap_or_default() } else { named };
        let Some(s) = self.sessions.get_mut(sid) else { return };
        let prev = s.info.program_mark.filter(|m| m.program == kind).map(|m| m.state);
        let step = match kind {
            ProgramKind::Codex => codex_step(&mut s.codex_turn, prev, event, &j),
            _ => programs::next(kind, ProgramSource::Hooks, prev, event, &j),
        };
        self.apply_program(sid, kind, ProgramSource::Hooks, step, now);
    }

    pub(crate) fn program_osc(&mut self, sid: &str, status: ProgramStatus) {
        let Some(s) = self.sessions.get(sid).filter(|s| s.claude.is_none()) else { return };
        let step = programs::osc_step(status);
        let kind = match (osc_kind(status.app), step) {
            (Some(k), _) => k,
            (None, Step::Clear) => match s.info.program_mark.filter(|m| m.source == ProgramSource::Osc) {
                Some(m) => m.program,
                None => return,
            },
            (None, _) => return,
        };
        self.apply_program(sid, kind, ProgramSource::Osc, step, now_ms());
    }

    pub(crate) fn program_exited(&mut self, sid: &str) {
        let Some(m) = self.mark_of(sid) else { return };
        self.apply_program(sid, m.program, m.source, Step::Clear, now_ms());
    }

    fn mark_of(&self, sid: &str) -> Option<ProgramMark> {
        self.sessions.get(sid).and_then(|s| s.info.program_mark)
    }

    pub(crate) fn apply_program(&mut self, sid: &str, kind: ProgramKind, source: ProgramSource, step: Step, now: u64) {
        let old = self.mark_of(sid);
        let new = match step {
            Step::Keep => return,
            Step::Clear => None,
            Step::Set(state) => {
                let same = old.filter(|m| m.program == kind && m.source == source && m.state == state);
                Some(ProgramMark { program: kind, state, source, since_ms: same.map_or(now, |m| m.since_ms) })
            }
        };
        if old == new {
            return;
        }
        let Some(s) = self.sessions.get_mut(sid) else { return };
        s.info.program_mark = new;
        let state = new.map_or("clear", |m| m.state.word());
        self.event("program", sid, &[("program", kind.name()), ("state", state), ("source", source.name())]);
        for c in self.clients.values() {
            if c.subs.contains_key(sid) {
                let _ = c.tx.send(DaemonMsg::Program { session: sid.to_string(), mark: new });
            }
        }
    }
}
