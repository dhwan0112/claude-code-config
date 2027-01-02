use std::time::Duration;

use haetty_cc::programs::activity::{agy_cli_from_args, agy_note, codex_note, AgyCli};
use haetty_cc::programs::codex::codex_step;
use haetty_cc::programs::{self, Step};
use haetty_cc::Json;
use haetty_core::{ProgramStatus, StatusApp};
use haetty_proto::wire::{
    DaemonMsg, ProgramKind, ProgramMark, ProgramSource, ProgramState, Role, Secret, SessionState,
};

use crate::{now_ms, procs, ClientId, Daemon};

pub(crate) const WATCH_EVERY: Duration = Duration::from_secs(2);
const MISSES_TO_CLEAR: u8 = 2;
const ABSENT_MS: u64 = 1000;

fn program_names(kind: ProgramKind) -> &'static [&'static str] {
    match kind {
        ProgramKind::Agy => &["agy", "agy.exe"],
        ProgramKind::Codex => &["codex", "codex.exe"],
        ProgramKind::OpenCode => &["opencode", "opencode.exe"],
    }
}

fn is_named(kind: ProgramKind, name: &str) -> bool {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    program_names(kind).contains(&base.as_str())
}

fn runs(kind: ProgramKind, procs: &[procs::Proc]) -> bool {
    procs.iter().any(|p| is_named(kind, &p.name))
}

const SHELLS: [&str; 10] = ["sh", "bash", "zsh", "dash", "ksh", "fish", "nu", "pwsh", "powershell", "cmd"];

fn is_shell(name: &str) -> bool {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    SHELLS.contains(&base.trim_start_matches('-').trim_end_matches(".exe"))
}

pub(crate) fn still_there(mark: ProgramMark, pid: Option<u32>) -> bool {
    let Some(root) = pid else { return false };
    let tree = procs::tree(root);
    if runs(mark.program, &tree) {
        return true;
    }
    !watched(mark) && !tree.is_empty() && (tree.len() > 1 || !is_shell(&tree[0].name))
}

fn is_agy_spawn(program: &str) -> bool {
    haetty_cc::programs::agy::is_agy(program)
}

fn agy_cli_of(program: &str, spawn_args: &[String], pid: Option<u32>) -> AgyCli {
    if is_agy_spawn(program) {
        return agy_cli_from_args(spawn_args);
    }
    let Some(root) = pid else { return AgyCli::default() };
    procs::tree(root)
        .into_iter()
        .rev()
        .find(|p| is_named(ProgramKind::Agy, &p.name))
        .and_then(|p| procs::argv(p.pid, p.start))
        .filter(|argv| argv.len() > 1)
        .map(|argv| agy_cli_from_args(&argv[1..]))
        .unwrap_or_default()
}

fn after_check(misses: u8, found: bool) -> (u8, bool) {
    if found {
        return (0, false);
    }
    let n = misses.saturating_add(1);
    (n, n >= MISSES_TO_CLEAR)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    Take,
    Drop,
    Look,
}

fn check(kind: ProgramKind, step: Step, known: bool, shut: bool, absent: Option<u64>, now: u64) -> Check {
    match step {
        _ if known || kind != ProgramKind::Agy => Check::Take,
        Step::Set(_) if !shut && absent.is_none_or(|t| now.saturating_sub(t) >= ABSENT_MS) => Check::Look,
        _ => Check::Drop,
    }
}

fn since(old: Option<ProgramMark>, kind: ProgramKind, state: ProgramState, now: u64) -> u64 {
    old.filter(|m| m.program == kind && m.state == state).map_or(now, |m| m.since_ms)
}

fn watched(m: ProgramMark) -> bool {
    m.program == ProgramKind::Agy || matches!(m.source, ProgramSource::Hooks | ProgramSource::Events)
}

fn hook_kind(prefix: &str) -> Option<ProgramKind> {
    ProgramKind::from_name(prefix).filter(|k| matches!(k, ProgramKind::Agy | ProgramKind::Codex))
}

fn osc_kind(app: Option<StatusApp>) -> Option<ProgramKind> {
    match app {
        Some(StatusApp::Antigravity) => Some(ProgramKind::Agy),
        Some(StatusApp::OpenCode) => Some(ProgramKind::OpenCode),
        Some(StatusApp::Other) | None => None,
    }
}

fn osc_target(app: Option<StatusApp>, step: Step, mark: Option<ProgramMark>) -> Option<ProgramKind> {
    match (osc_kind(app), step) {
        (Some(k), _) => Some(k),
        (None, Step::Clear) => mark.filter(|m| m.program == ProgramKind::OpenCode).map(|m| m.program),
        (None, _) => None,
    }
}

impl Daemon {
    pub(crate) fn program_report(&mut self, sid: &str, what: &str, json: &str, now: u64) {
        let (prefix, named) = what.split_once(':').unwrap_or((what, ""));
        if let Some(s) = self.sessions.get_mut(sid) {
            s.hook_mode = s.claude_mode.clone();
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
        let Some(s) = self.sessions.get_mut(sid).filter(|s| s.claude.is_none()) else { return };
        let prev = s.info.program_mark.filter(|m| m.program == kind).map(|m| m.state);
        let step = match kind {
            ProgramKind::Codex => codex_step(&mut s.codex_turn, prev, event, &j),
            _ => programs::next(kind, ProgramSource::Hooks, prev, event, &j),
        };
        self.apply_program(sid, kind, ProgramSource::Hooks, step, now);
        if matches!(kind, ProgramKind::Agy | ProgramKind::Codex) && self.mark_of(sid).is_some_and(|m| m.program == kind)
        {
            let changed = self
                .sessions
                .get_mut(sid)
                .filter(|s| !matches!(s.info.state, SessionState::Exited { .. }))
                .is_some_and(|s| {
                    let note = match kind {
                        ProgramKind::Codex => codex_note(event, &j),
                        ProgramKind::Agy => {
                            if event == "SessionStart" || s.agy_cli.is_none() {
                                s.agy_cli = Some(agy_cli_of(&s.info.program, &s.spawn_args, s.info.pid));
                            }
                            agy_note(event, &j, s.activity.view(), s.agy_cli.as_ref())
                        }
                        ProgramKind::OpenCode => return false,
                    };
                    s.activity.note(note)
                });
            if changed {
                self.push_program_activity(sid, None);
            }
        }
    }

    pub(crate) fn push_program_activity(&self, sid: &str, to: Option<ClientId>) {
        let Some(s) = self.sessions.get(sid) else { return };
        let a = s.activity.view();
        if a.is_empty() && to.is_some() {
            return;
        }
        for (id, c) in &self.clients {
            if c.role == Role::Control && c.subs.contains_key(sid) && to.is_none_or(|t| t == *id) {
                let _ = c.tx.send(DaemonMsg::ProgramActivity {
                    session: sid.to_string(),
                    model: a.model.clone(),
                    mode: a.mode.clone(),
                    commands: Secret(a.commands.clone()),
                    files: Secret(a.files.clone()),
                });
            }
        }
    }

    pub(crate) fn program_osc(&mut self, sid: &str, status: ProgramStatus) {
        let Some(s) = self.sessions.get(sid).filter(|s| s.claude.is_none()) else { return };
        let step = programs::osc_step(status);
        let Some(kind) = osc_target(status.app, step, s.info.program_mark) else { return };
        let known = s.info.program_mark.is_some_and(|m| m.program == kind);
        let now = now_ms();
        match check(kind, step, known, self.programs_shut(), s.agy_absent_ms, now) {
            Check::Take => {}
            Check::Drop => return,
            Check::Look if s.info.pid.is_some_and(|root| runs(kind, &procs::tree(root))) => {}
            Check::Look => {
                log::debug!("session {sid}: an agy status, but no agy runs on this computer in that tab");
                if let Some(s) = self.sessions.get_mut(sid) {
                    s.agy_absent_ms = Some(now);
                }
                return;
            }
        }
        self.apply_program(sid, kind, ProgramSource::Osc, step, now);
        let Some(s) = self.sessions.get_mut(sid) else { return };
        if let (Step::Set(state), Some(_)) = (step, s.info.program_mark.filter(|m| m.program == kind)) {
            s.osc_asks = state == ProgramState::Asking;
        }
    }

    pub(crate) fn program_exited(&mut self, sid: &str) {
        let Some(m) = self.mark_of(sid) else { return };
        self.apply_program(sid, m.program, m.source, Step::Clear, now_ms());
    }

    pub(crate) fn watching_programs(&self) -> bool {
        self.sessions
            .values()
            .any(|s| s.info.program_mark.is_some_and(watched) && !matches!(s.info.state, SessionState::Exited { .. }))
    }

    pub(crate) fn watch_programs(&mut self) {
        let marked: Vec<(String, ProgramMark, Option<u32>)> = self
            .sessions
            .iter()
            .filter(|(_, s)| !matches!(s.info.state, SessionState::Exited { .. }))
            .filter_map(|(id, s)| Some((id.clone(), s.info.program_mark.filter(|m| watched(*m))?, s.info.pid)))
            .collect();
        for (sid, m, pid) in marked {
            let Some(root) = pid else { continue };
            let found = runs(m.program, &procs::tree(root));
            let Some(s) = self.sessions.get_mut(&sid) else { continue };
            let (misses, clear) = after_check(s.program_misses, found);
            s.program_misses = misses;
            if clear {
                self.apply_program(&sid, m.program, m.source, Step::Clear, now_ms());
            }
        }
    }

    fn programs_shut(&self) -> bool {
        self.programs_gate.as_ref().is_some_and(|open| !open())
    }

    fn mark_of(&self, sid: &str) -> Option<ProgramMark> {
        self.sessions.get(sid).and_then(|s| s.info.program_mark)
    }

    pub(crate) fn apply_program(&mut self, sid: &str, kind: ProgramKind, source: ProgramSource, step: Step, now: u64) {
        let old = self.mark_of(sid);
        let new = match step {
            Step::Keep => return,
            Step::Clear if old.is_some_and(|m| m.program != kind) => return,
            Step::Clear => None,
            Step::Set(_) if self.programs_shut() => return,
            Step::Set(state) => {
                Some(ProgramMark { program: kind, state, source, since_ms: since(old, kind, state, now) })
            }
        };
        if old == new {
            return;
        }
        let Some(s) = self.sessions.get_mut(sid) else { return };
        s.info.program_mark = new;
        s.program_misses = 0;
        let changed = new.map(|m| m.program) != old.map(|m| m.program);
        let dropped = changed && !s.activity.is_empty();
        if changed {
            s.activity = Default::default();
            s.agy_cli = None;
            s.osc_asks = false;
        }
        if new.is_none() {
            s.opencode_session = None;
        }
        let state = new.map_or("clear", |m| m.state.word());
        self.event("program", sid, &[("program", kind.name()), ("state", state), ("source", source.name())]);
        for c in self.clients.values() {
            if c.subs.contains_key(sid) {
                let _ = c.tx.send(DaemonMsg::Program { session: sid.to_string(), mark: new });
            }
        }
        if dropped {
            self.push_program_activity(sid, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(program: ProgramKind, source: ProgramSource) -> Option<ProgramMark> {
        Some(ProgramMark { program, state: ProgramState::Working, source, since_ms: 1 })
    }

    #[test]
    fn an_app_less_clear_ends_an_opencode_mark_of_either_source_and_nothing_else() {
        for source in [ProgramSource::Osc, ProgramSource::Events] {
            let got = osc_target(None, Step::Clear, mark(ProgramKind::OpenCode, source));
            assert_eq!(got, Some(ProgramKind::OpenCode), "{source:?}");
        }
        assert_eq!(osc_target(None, Step::Clear, mark(ProgramKind::Agy, ProgramSource::Hooks)), None);
        assert_eq!(osc_target(None, Step::Clear, None), None);
        assert_eq!(
            osc_target(None, Step::Set(ProgramState::Done), mark(ProgramKind::OpenCode, ProgramSource::Osc)),
            None
        );
    }

    fn proc(name: &str) -> procs::Proc {
        procs::Proc { pid: 1, ppid: 0, start: 0, name: name.into(), command: None, cpu_ms: 0, rss_kb: 0, left: false }
    }

    #[test]
    fn a_program_is_found_by_its_own_names_only() {
        let tree = [proc("zsh"), proc("Codex.EXE"), proc("sleep")];
        assert!(runs(ProgramKind::Codex, &tree));
        assert!(!runs(ProgramKind::Agy, &tree));
        assert!(!runs(ProgramKind::OpenCode, &tree));
        assert!(runs(ProgramKind::Agy, &[proc("C:\\bin\\agy.exe")]));
        assert!(runs(ProgramKind::OpenCode, &[proc("opencode")]));
        assert!(!runs(ProgramKind::Codex, &[proc("codex-helper"), proc("mycodex")]));
        assert!(!runs(ProgramKind::Codex, &[]));
    }

    #[test]
    fn the_processes_are_read_only_for_a_new_agy_state_and_at_most_once_a_second() {
        let (agy, set) = (ProgramKind::Agy, Step::Set(ProgramState::Working));
        assert_eq!(check(agy, set, false, false, None, 5000), Check::Look);
        assert_eq!(check(agy, set, false, true, None, 5000), Check::Drop, "programs = off");
        assert_eq!(check(agy, Step::Clear, false, false, None, 5000), Check::Drop, "nothing to clear");
        assert_eq!(check(agy, set, false, false, Some(4500), 5000), Check::Drop, "just looked");
        assert_eq!(check(agy, set, false, false, Some(4000), 5000), Check::Look);
        assert_eq!(check(agy, Step::Clear, true, true, None, 5000), Check::Take);
        assert_eq!(check(ProgramKind::OpenCode, set, false, false, None, 5000), Check::Take);
    }

    #[test]
    fn the_same_state_from_another_source_keeps_its_time() {
        let hook = mark(ProgramKind::Agy, ProgramSource::Hooks);
        assert_eq!(since(hook, ProgramKind::Agy, ProgramState::Working, 90_000), 1, "a long turn stays long");
        assert_eq!(since(hook, ProgramKind::Agy, ProgramState::Waiting, 90_000), 90_000);
        assert_eq!(since(hook, ProgramKind::Codex, ProgramState::Working, 90_000), 90_000);
        assert_eq!(since(None, ProgramKind::Agy, ProgramState::Working, 90_000), 90_000);
    }

    #[test]
    fn a_mark_is_cleared_only_after_two_checks_in_a_row_that_miss_the_program() {
        assert_eq!(after_check(0, false), (1, false));
        assert_eq!(after_check(1, false), (2, true));
        assert_eq!(after_check(1, true), (0, false));
        assert_eq!(after_check(255, false), (255, true));
    }

    #[test]
    fn marks_that_no_end_report_clears_are_watched() {
        assert!(watched(mark(ProgramKind::Agy, ProgramSource::Osc).unwrap()));
        assert!(watched(mark(ProgramKind::Codex, ProgramSource::Hooks).unwrap()));
        assert!(watched(mark(ProgramKind::OpenCode, ProgramSource::Events).unwrap()));
        assert!(!watched(mark(ProgramKind::OpenCode, ProgramSource::Osc).unwrap()));
    }

    #[test]
    fn a_record_that_names_its_program_targets_it() {
        let step = Step::Set(ProgramState::Working);
        assert_eq!(osc_target(Some(StatusApp::Antigravity), step, None), Some(ProgramKind::Agy));
        assert_eq!(osc_target(Some(StatusApp::OpenCode), step, None), Some(ProgramKind::OpenCode));
        assert_eq!(osc_target(Some(StatusApp::Other), step, None), None);
    }

    #[test]
    fn agy_spawn_recognizes_mixed_case_cmd_and_exe_wrappers() {
        for prog in ["agy", "/usr/local/bin/AGY", r"C:\bin\agy.EXE", r"C:\npm\Agy.Cmd", "AGY.cmd"] {
            assert!(is_agy_spawn(prog), "{prog}");
            let cli = agy_cli_of(prog, &["--mode".into(), "plan".into()], None);
            assert_eq!(cli.mode.as_deref(), Some("plan"), "{prog}");
        }
        for shell in ["powershell.exe", "/bin/zsh", "cmd.exe", "agy-helper"] {
            assert!(!is_agy_spawn(shell), "{shell}");
            assert_eq!(agy_cli_of(shell, &["--mode".into(), "plan".into()], None), AgyCli::default());
        }
    }
}
