use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use haetty_cc::json::Json;

use crate::cli::json_str;
use crate::dispatch::Phase;

pub const NOT_NOW_MS: u64 = 10 * 60 * 1000;
pub const GRACE_MS: u64 = 60_000;
pub const MAX_CHOICES: usize = 20;
const LOCK_STALE: Duration = Duration::from_secs(30);
const LOCK_TRIES: u32 = 150;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub task: String,
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostState {
    pub pending: Vec<Entry>,
    pub mark: Option<Entry>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub at: u64,
    pub session: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub hosts: BTreeMap<String, HostState>,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Judged { host: String, seen: Vec<(String, Phase)>, now: u64 },
    Started { host: String, task: String, now: u64 },
    Chose { session: String, text: String, now: u64 },
}

pub fn file() -> PathBuf {
    haetty_proto::paths::state_dir().join("dispatch.json")
}

fn entry_json(e: &Entry) -> String {
    format!(r#"{{"task":{},"at":{}}}"#, json_str(&e.task), e.at)
}

fn entry_of(j: &Json) -> Option<Entry> {
    Some(Entry { task: j.get("task")?.str()?.to_string(), at: j.get("at")?.num()? as u64 })
}

impl State {
    pub fn parse(text: &str) -> Result<State, String> {
        let mut s = State::default();
        if text.trim().is_empty() {
            return Ok(s);
        }
        let j = Json::parse(text)?;
        if !matches!(j, Json::Obj(_)) {
            return Err("not an object".into());
        }
        if let Some(list) = j.get("choices").and_then(Json::arr) {
            s.choices = list
                .iter()
                .filter_map(|c| {
                    Some(Choice {
                        at: c.get("at")?.num()? as u64,
                        session: c.get("session")?.str()?.to_string(),
                        text: c.get("text")?.str()?.to_string(),
                    })
                })
                .collect();
        }
        if let Some(Json::Obj(hosts)) = j.get("hosts") {
            for (name, h) in hosts {
                let pending = h.get("pending").and_then(Json::arr).map(|a| a.iter().filter_map(entry_of).collect());
                let mark = h.get("mark").and_then(entry_of);
                s.hosts.insert(name.clone(), HostState { pending: pending.unwrap_or_default(), mark });
            }
        }
        Ok(s)
    }

    pub fn text(&self) -> String {
        let hosts: Vec<String> = self
            .hosts
            .iter()
            .filter(|(_, h)| !h.pending.is_empty() || h.mark.is_some())
            .map(|(n, h)| {
                let pending: Vec<String> = h.pending.iter().map(entry_json).collect();
                let mark = h.mark.as_ref().map_or("null".to_string(), entry_json);
                format!(r#"{}:{{"pending":[{}],"mark":{mark}}}"#, json_str(n), pending.join(","))
            })
            .collect();
        let choices: Vec<String> = self
            .choices
            .iter()
            .map(|c| format!(r#"{{"at":{},"session":{},"text":{}}}"#, c.at, json_str(&c.session), json_str(&c.text)))
            .collect();
        format!(r#"{{"hosts":{{{}}},"choices":[{}]}}"#, hosts.join(","), choices.join(","))
    }

    pub fn reason(&self, host: &str) -> Option<String> {
        let m = self.hosts.get(host)?.mark.as_ref()?;
        Some(format!("a worker did not start: {}", m.task))
    }

    pub fn mark_text(&self, host: &str) -> Option<String> {
        self.reason(host).map(|r| format!("not now ({r})"))
    }

    pub fn marked(&self) -> Vec<(String, String)> {
        self.hosts.keys().filter_map(|h| Some((h.clone(), self.mark_text(h)?))).collect()
    }

    pub fn started(&mut self, host: &str, task: &str, now: u64) {
        let h = self.hosts.entry(host.to_string()).or_default();
        h.pending.retain(|e| e.task != task);
        h.pending.push(Entry { task: task.to_string(), at: now });
        let extra = h.pending.len().saturating_sub(32);
        h.pending.drain(..extra);
    }

    pub fn chose(&mut self, session: &str, text: &str, now: u64) {
        self.choices.push(Choice { at: now, session: session.to_string(), text: text.to_string() });
        let extra = self.choices.len().saturating_sub(MAX_CHOICES);
        self.choices.drain(..extra);
    }

    pub fn judge(&mut self, host: &str, seen: &[(String, Phase)], now: u64) {
        let Some(h) = self.hosts.get_mut(host) else { return };
        let mut marked = h.mark.clone();
        h.pending.retain(|e| {
            let phase = seen.iter().find(|(t, _)| *t == e.task).map_or(Phase::Missing, |(_, p)| *p);
            let age = now.saturating_sub(e.at);
            match phase {
                Phase::Alive => false,
                Phase::Missing => age < GRACE_MS,
                Phase::Ended => {
                    marked.get_or_insert(e.clone());
                    false
                }
                Phase::Silent if age >= NOT_NOW_MS => {
                    marked.get_or_insert(e.clone());
                    false
                }
                Phase::Silent => true,
            }
        });
        h.mark = marked;
    }

    pub fn apply(&mut self, op: &Op) {
        match op {
            Op::Judged { host, seen, now } => self.judge(host, seen, *now),
            Op::Started { host, task, now } => self.started(host, task, *now),
            Op::Chose { session, text, now } => self.chose(session, text, *now),
        }
    }

    pub fn lift(&mut self, host: &str) -> bool {
        match self.hosts.get_mut(host) {
            Some(h) if h.mark.is_some() || !h.pending.is_empty() => {
                *h = HostState::default();
                true
            }
            _ => false,
        }
    }

    pub fn log_events(&self, session: &str) -> Vec<haetty_proto::wire::LogEvent> {
        self.choices
            .iter()
            .filter(|c| c.session == session)
            .map(|c| haetty_proto::wire::LogEvent {
                seq: 0,
                ms: c.at,
                kind: "dispatch".into(),
                session: session.into(),
                fields: vec![("line".into(), c.text.clone())],
            })
            .collect()
    }
}

pub fn load() -> State {
    load_at(&file())
}

pub fn load_at(path: &Path) -> State {
    load_noting(path, &mut |m| log::warn!("{m}"))
}

pub fn load_noting(path: &Path, note: &mut dyn FnMut(&str)) -> State {
    let Ok(text) = std::fs::read_to_string(path) else { return State::default() };
    match State::parse(&text) {
        Ok(s) => s,
        Err(e) => {
            let bad = path.with_extension("json.bad");
            let moved = std::fs::rename(path, &bad).is_ok();
            let kept = if moved { format!("kept as {}", bad.display()) } else { "could not be moved aside".into() };
            note(&format!("{} is damaged ({e}); {kept}; starting with no marks", path.display()));
            State::default()
        }
    }
}

pub fn save_at(path: &Path, s: &State) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, s.text())?;
    std::fs::rename(&tmp, path)
}

struct Lock(PathBuf);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    Yes,
    Unchanged,
    Busy,
    Failed(String),
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn held_while_deleted(e: &std::io::Error) -> bool {
    cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied
}

fn holder_ended(lock_path: &Path) -> bool {
    let pid = std::fs::read_to_string(lock_path).ok().and_then(|t| t.split_whitespace().next()?.parse::<u32>().ok());
    pid.is_some_and(|p| p != 0 && p != std::process::id() && matches!(crate::wait::pid_ended(p), Ok(true)))
}

fn lock(path: &Path) -> Result<Lock, Saved> {
    use std::io::Write as _;
    let lock_path = path.with_extension("lock");
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Saved::Failed(e.to_string()))?;
    }
    for _ in 0..LOCK_TRIES {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&lock_path) {
            Ok(mut f) => {
                let _ = writeln!(f, "{}", std::process::id());
                return Ok(Lock(lock_path));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists || held_while_deleted(&e) => {
                let age = std::fs::metadata(&lock_path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| SystemTime::now().duration_since(t).ok());
                if age.is_some_and(|a| a > LOCK_STALE) || holder_ended(&lock_path) {
                    let _ = std::fs::remove_file(&lock_path);
                } else {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            Err(e) => return Err(Saved::Failed(e.to_string())),
        }
    }
    Err(Saved::Busy)
}

pub fn change_at(path: &Path, f: impl FnOnce(&mut State) -> bool) -> Saved {
    let _guard = match lock(path) {
        Ok(g) => g,
        Err(why) => return why,
    };
    let mut s = load_at(path);
    if !f(&mut s) {
        return Saved::Unchanged;
    }
    match save_at(path, &s) {
        Ok(()) => Saved::Yes,
        Err(e) => Saved::Failed(e.to_string()),
    }
}

#[cfg(test)]
pub fn update_at(path: &Path, f: impl FnOnce(&mut State) -> bool) -> bool {
    change_at(path, f) == Saved::Yes
}

pub fn change(f: impl FnOnce(&mut State) -> bool) -> Saved {
    change_at(&file(), f)
}

pub fn apply_at(path: &Path, ops: &[Op]) -> Saved {
    change_at(path, |s| {
        let before = s.clone();
        for op in ops {
            s.apply(op);
        }
        *s != before
    })
}

pub fn commit_at(path: &Path, ops: &[Op]) -> bool {
    apply_at(path, ops) == Saved::Yes
}

pub fn not_saved(path: &Path, saved: &Saved) -> Option<String> {
    let lock = path.with_extension("lock");
    match saved {
        Saved::Busy => Some(format!("the dispatch marks were not saved: {} is busy (try again)", lock.display())),
        Saved::Failed(e) => Some(format!("the dispatch marks were not saved: {} ({e})", path.display())),
        Saved::Yes | Saved::Unchanged => None,
    }
}

pub fn lift_note(short: &str, saved: &Saved) -> String {
    match saved {
        Saved::Yes => format!("dispatch to {short} is on again"),
        Saved::Unchanged => format!("{short}: no mark to lift"),
        Saved::Busy => format!("{short}: the dispatch marks are busy, try again"),
        Saved::Failed(e) => format!("{short}: the dispatch marks could not be saved ({e})"),
    }
}

pub fn judge_hosts(hosts: &[(String, Vec<(String, Phase)>)], now: u64) {
    let path = file();
    if !path.exists() {
        return;
    }
    let ops: Vec<Op> = hosts.iter().map(|(h, seen)| Op::Judged { host: h.clone(), seen: seen.clone(), now }).collect();
    commit_at(&path, &ops);
}

pub fn task_of(text: &str) -> Option<String> {
    let t = text.trim();
    let id = match Json::parse(t).ok() {
        Some(j) => j.get("id")?.str()?.to_string(),
        None => t.split_whitespace().next()?.to_string(),
    };
    let digits = id.strip_prefix('t')?;
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())).then_some(id)
}

pub fn cli(args: &[String]) -> (String, i32) {
    cli_at(&file(), args)
}

pub fn cli_at(path: &Path, args: &[String]) -> (String, i32) {
    match args {
        [] => {
            let mut notes = vec![];
            let state = load_noting(path, &mut |m| notes.push(m.to_string()));
            let mut text = list_text(&state);
            for n in notes {
                eprintln!("haetty hosts: {n}");
            }
            if text.is_empty() {
                text = "no host".into();
            }
            (text, 0)
        }
        [f, host] if f == "--dispatch-again" && crate::hostrun::host_ok(host) => {
            let saved = change_at(path, |s| s.lift(host));
            if saved == Saved::Yes {
                (format!("{host}: dispatch is on again; the mark is gone"), 0)
            } else if saved == Saved::Busy {
                (format!("{host}: {} is busy: try again", path.with_extension("lock").display()), 1)
            } else if load_at(path).hosts.get(host.as_str()).is_none_or(|h| h.mark.is_none() && h.pending.is_empty()) {
                (format!("{host}: no \"not now\" mark is set"), 0)
            } else {
                (format!("{host}: the state file could not be written ({})", path.display()), 1)
            }
        }
        _ => ("usage: haetty hosts [--dispatch-again HOST]".into(), 2),
    }
}

fn list_text(state: &State) -> String {
    let (cfg, _) = crate::config::reread(&[]);
    let rows: Vec<String> = cfg
        .ssh_hosts
        .iter()
        .filter(|(_, s)| s.daemon)
        .map(|(n, s)| {
            let max = s.max_workers.map_or("none".to_string(), |m| m.to_string());
            let mark = state.mark_text(n).unwrap_or_else(|| "open for dispatch".into());
            format!("{n}  max-workers {max}  priority {}  {mark}", s.priority)
        })
        .collect();
    if rows.is_empty() {
        "no host has ssh-host.NAME.daemon = yes in the config file".into()
    } else {
        rows.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_000_000;

    fn seen(t: &str, p: Phase) -> Vec<(String, Phase)> {
        vec![(t.to_string(), p)]
    }

    fn pending(host: &str, task: &str) -> State {
        let mut s = State::default();
        s.started(host, task, T0);
        s
    }

    #[test]
    fn a_ledger_reads_back_as_written() {
        let mut s = State::default();
        s.started("pauli", "t7", T0);
        s.started("dirac", "t2", T0 + 5);
        s.hosts.get_mut("dirac").unwrap().mark = Some(Entry { task: "t1".into(), at: 3 });
        s.chose("s-1", "chose pauli: 1 worker, load 0.2", T0);
        assert_eq!(State::parse(&s.text()), Ok(s.clone()));
        assert_eq!(State::parse(""), Ok(State::default()));
        assert_eq!(State::parse("{}"), Ok(State::default()));
        assert!(State::parse("not json").is_err() && State::parse("[1]").is_err());
        assert_eq!(s.mark_text("dirac").as_deref(), Some("not now (a worker did not start: t1)"));
        assert_eq!(s.mark_text("pauli"), None);
        assert_eq!(s.marked(), [("dirac".to_string(), "not now (a worker did not start: t1)".to_string())]);
    }

    #[test]
    fn a_silent_worker_marks_its_host_only_after_ten_minutes() {
        let mut s = pending("pauli", "t7");
        s.judge("pauli", &seen("t7", Phase::Silent), T0 + NOT_NOW_MS - 1);
        assert_eq!(s.mark_text("pauli"), None);
        assert_eq!(s.hosts["pauli"].pending.len(), 1);
        s.judge("pauli", &seen("t7", Phase::Silent), T0 + NOT_NOW_MS);
        assert_eq!(s.mark_text("pauli").as_deref(), Some("not now (a worker did not start: t7)"));
        assert!(s.hosts["pauli"].pending.is_empty());
    }

    #[test]
    fn a_worker_that_showed_any_sign_of_life_started_even_if_it_is_idle_without_a_report_later() {
        let mut s = pending("pauli", "t7");
        s.judge("pauli", &seen("t7", Phase::Alive), T0 + NOT_NOW_MS * 5);
        assert_eq!(s.mark_text("pauli"), None);
        assert!(s.hosts["pauli"].pending.is_empty());
    }

    #[test]
    fn a_session_that_ended_at_once_without_a_sign_counts_as_not_started_within_the_ten_minutes() {
        let mut s = pending("pauli", "t7");
        s.judge("pauli", &seen("t7", Phase::Ended), T0 + 5_000);
        assert_eq!(s.mark_text("pauli").as_deref(), Some("not now (a worker did not start: t7)"));
        assert!(s.hosts["pauli"].pending.is_empty());
    }

    #[test]
    fn only_the_person_lifts_a_mark() {
        let mut s = pending("pauli", "t7");
        s.judge("pauli", &seen("t7", Phase::Ended), T0);
        s.started("pauli", "t8", T0 + 1);
        s.judge("pauli", &seen("t8", Phase::Alive), T0 + NOT_NOW_MS * 3);
        assert_eq!(s.mark_text("pauli").as_deref(), Some("not now (a worker did not start: t7)"));
        s.judge("pauli", &[], T0 + NOT_NOW_MS * 9);
        assert!(s.mark_text("pauli").is_some(), "time does not lift it");
        assert!(s.lift("pauli"));
        assert_eq!(s.mark_text("pauli"), None);
        assert!(!s.lift("pauli") && !s.lift("nowhere"));
    }

    #[test]
    fn a_task_absent_from_the_list_is_forgotten_only_after_a_grace_period() {
        let mut s = pending("pauli", "t7");
        s.judge("pauli", &seen("t1", Phase::Alive), T0 + GRACE_MS - 1);
        assert_eq!(s.hosts["pauli"].pending.len(), 1, "a list read a moment after the start may not have it yet");
        s.judge("pauli", &seen("t1", Phase::Alive), T0 + GRACE_MS);
        assert!(s.hosts["pauli"].pending.is_empty());
        assert_eq!(s.mark_text("pauli"), None);
        s.judge("unknown", &[], T0);
        assert!(!s.hosts.contains_key("unknown"));
    }

    #[test]
    fn the_pending_list_and_the_choices_stay_short() {
        let mut s = State::default();
        for i in 0..100 {
            s.started("p", &format!("t{i}"), T0 + i);
            s.chose("s-1", "x", T0 + i);
        }
        assert_eq!(s.hosts["p"].pending.len(), 32);
        assert_eq!(s.hosts["p"].pending.last().unwrap().task, "t99");
        assert_eq!(s.choices.len(), MAX_CHOICES);
        assert_eq!(s.choices.last().unwrap().at, T0 + 99);
    }

    #[test]
    fn a_choice_is_kept_for_its_tab() {
        let mut s = State::default();
        s.chose("s-1", "chose pauli: 1 worker, load 0.2", T0);
        s.chose("s-2", "chose dirac: 0 workers, load 0.0", T0 + 1);
        let e = s.log_events("s-1");
        assert_eq!((e.len(), e[0].kind.as_str(), e[0].ms), (1, "dispatch", T0));
        assert_eq!(e[0].fields, [("line".to_string(), "chose pauli: 1 worker, load 0.2".to_string())]);
        assert!(s.log_events("s-3").is_empty());
    }

    #[test]
    fn the_task_id_is_read_from_the_remote_s_answer() {
        assert_eq!(task_of("t7 on task/t7-x in /w: session s-1, detached").as_deref(), Some("t7"));
        assert_eq!(task_of(r#"{"id":"t12","branch":"b","session":"s"}"#).as_deref(), Some("t12"));
        for no in ["", "message 5: the session writes", "{\"id\":\"x\"}", "t", "t1x", "{}", "[]"] {
            assert_eq!(task_of(no), None, "{no:?}");
        }
    }

    #[test]
    fn operations_apply_to_the_file_as_it_is_now_so_a_lift_made_meanwhile_stays_lifted() {
        let dir = haetty_testkit::run_dir("dispatch-state-lost-update");
        let path = dir.join("state/dispatch.json");
        let mut marked = pending("pauli", "t7");
        marked.judge("pauli", &seen("t7", Phase::Ended), T0);
        assert!(update_at(&path, |s| {
            *s = marked.clone();
            true
        }));
        let snapshot = load_at(&path);
        assert!(snapshot.mark_text("pauli").is_some());
        assert!(update_at(&path, |s| s.lift("pauli")), "the person lifts it while a dispatch is probing");
        let ops = [
            Op::Judged { host: "pauli".into(), seen: seen("t7", Phase::Ended), now: T0 + 100 },
            Op::Started { host: "dirac".into(), task: "t1".into(), now: T0 + 100 },
        ];
        assert!(commit_at(&path, &ops));
        let now = load_at(&path);
        assert_eq!(now.mark_text("pauli"), None, "a mark the person lifted does not come back");
        assert_eq!(now.hosts["dirac"].pending.len(), 1);
        let other = [Op::Started { host: "pauli".into(), task: "t9".into(), now: T0 + 200 }];
        let mut marked_meanwhile = load_at(&path);
        marked_meanwhile.hosts.entry("dirac".into()).or_default().mark = Some(Entry { task: "t1".into(), at: 1 });
        assert!(update_at(&path, |s| {
            *s = marked_meanwhile.clone();
            true
        }));
        assert!(commit_at(&path, &other));
        let after = load_at(&path);
        assert!(after.mark_text("dirac").is_some(), "a mark set meanwhile is not lost");
        assert_eq!(after.hosts["pauli"].pending.len(), 1);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_lock_file_being_deleted_is_busy_on_windows_and_nothing_else_is() {
        use std::io::{Error, ErrorKind};
        assert_eq!(held_while_deleted(&Error::from(ErrorKind::PermissionDenied)), cfg!(windows));
        assert!(!held_while_deleted(&Error::from(ErrorKind::NotFound)));
        assert!(!held_while_deleted(&Error::from(ErrorKind::AlreadyExists)));
    }

    fn ended_pid() -> u32 {
        let mut gone = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = gone.id();
        gone.wait().unwrap();
        pid
    }

    #[test]
    fn a_lock_left_by_a_holder_that_ended_is_taken_at_once_and_a_live_or_unnamed_one_is_not() {
        let dir = haetty_testkit::run_dir("dispatch-state-dead-holder");
        let path = dir.join("dispatch.json");
        let lock_file = path.with_extension("lock");
        let op = |task: &str| Op::Started { host: "p".into(), task: task.into(), now: T0 };
        std::fs::write(&lock_file, format!("{}\n", ended_pid())).unwrap();
        let t0 = std::time::Instant::now();
        assert_eq!(apply_at(&path, &[op("t1")]), Saved::Yes);
        assert!(t0.elapsed() < Duration::from_secs(2), "taken at once, not after the stale age: {:?}", t0.elapsed());
        assert!(!lock_file.exists(), "the lock is gone after the write");
        let mine = std::process::id().to_string();
        assert_eq!(
            change_at(&path, |_| {
                assert_eq!(std::fs::read_to_string(&lock_file).unwrap().trim(), mine, "the holder names itself");
                false
            }),
            Saved::Unchanged
        );
        std::fs::write(&lock_file, format!("{mine}\n")).unwrap();
        assert_eq!(apply_at(&path, &[op("t2")]), Saved::Busy, "a live holder keeps it");
        std::fs::write(&lock_file, "").unwrap();
        assert_eq!(apply_at(&path, &[op("t3")]), Saved::Busy, "an older haetty's empty lock waits for the 30 s rule");
        assert!(!load_at(&path).hosts["p"].pending.iter().any(|e| e.task == "t2" || e.task == "t3"));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_write_that_was_not_saved_is_said_and_the_window_tells_busy_from_no_mark() {
        let path = Path::new("/s/dispatch.json");
        assert_eq!(not_saved(path, &Saved::Yes), None);
        assert_eq!(not_saved(path, &Saved::Unchanged), None);
        assert_eq!(
            not_saved(path, &Saved::Busy).as_deref(),
            Some("the dispatch marks were not saved: /s/dispatch.lock is busy (try again)")
        );
        assert_eq!(
            not_saved(path, &Saved::Failed("disk full".into())).as_deref(),
            Some("the dispatch marks were not saved: /s/dispatch.json (disk full)")
        );
        assert_eq!(lift_note("pauli", &Saved::Yes), "dispatch to pauli is on again");
        assert_eq!(lift_note("pauli", &Saved::Unchanged), "pauli: no mark to lift");
        assert_eq!(lift_note("pauli", &Saved::Busy), "pauli: the dispatch marks are busy, try again");
    }

    #[test]
    fn two_writers_at_once_lose_nothing_and_a_stale_lock_is_broken() {
        let dir = haetty_testkit::run_dir("dispatch-state-lock");
        let path = dir.join("dispatch.json");
        let threads: Vec<_> = (0..6)
            .map(|i| {
                let p = path.clone();
                std::thread::spawn(move || {
                    for j in 0..5 {
                        let op = Op::Started { host: format!("h{i}"), task: format!("t{j}"), now: T0 };
                        let start = std::time::Instant::now();
                        while !commit_at(&p, std::slice::from_ref(&op)) {
                            assert!(start.elapsed() < Duration::from_secs(60), "commit_at saved nothing for 60 s");
                        }
                        std::thread::sleep(Duration::from_millis(2));
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let s = load_at(&path);
        assert_eq!(s.hosts.len(), 6);
        assert!(s.hosts.values().all(|h| h.pending.len() == 5));
        assert!(!path.with_extension("lock").exists(), "the lock is gone");
        std::fs::write(path.with_extension("lock"), "").unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(120);
        std::fs::File::options().write(true).open(path.with_extension("lock")).unwrap().set_modified(old).unwrap();
        assert!(commit_at(&path, &[Op::Started { host: "late".into(), task: "t1".into(), now: T0 }]));
        assert!(load_at(&path).hosts.contains_key("late"));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_file_is_moved_aside_with_one_line_and_the_work_goes_on_with_no_marks() {
        let dir = haetty_testkit::run_dir("dispatch-state-bad");
        let path = dir.join("dispatch.json");
        std::fs::write(&path, "{\"hosts\": {oops").unwrap();
        let mut notes = vec![];
        let s = load_noting(&path, &mut |m| notes.push(m.to_string()));
        assert_eq!(s, State::default());
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("is damaged") && notes[0].contains("dispatch.json.bad"), "{notes:?}");
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(dir.join("dispatch.json.bad")).unwrap(), "{\"hosts\": {oops");
        assert!(commit_at(&path, &[Op::Started { host: "p".into(), task: "t1".into(), now: T0 }]));
        assert_eq!(load_at(&path).hosts["p"].pending.len(), 1);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn the_person_lifts_the_mark_from_the_command_line() {
        let dir = haetty_testkit::run_dir("dispatch-state-file");
        let path = dir.join("state/dispatch.json");
        assert_eq!(load_at(&path), State::default());
        assert!(commit_at(
            &path,
            &[
                Op::Started { host: "pauli".into(), task: "t7".into(), now: T0 },
                Op::Judged { host: "pauli".into(), seen: seen("t7", Phase::Ended), now: T0 + 1 },
            ]
        ));
        assert_eq!(load_at(&path).mark_text("pauli").as_deref(), Some("not now (a worker did not start: t7)"));
        assert!(!commit_at(&path, &[]), "nothing to write");
        let go = |a: &[&str]| cli_at(&path, &a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let (text, code) = go(&["--dispatch-again", "pauli"]);
        assert_eq!((text.as_str(), code), ("pauli: dispatch is on again; the mark is gone", 0));
        assert_eq!(load_at(&path).mark_text("pauli"), None);
        assert_eq!(go(&["--dispatch-again", "pauli"]).0, "pauli: no \"not now\" mark is set");
        assert_eq!(go(&["--dispatch-again"]).1, 2);
        assert_eq!(go(&["--dispatch-again", "-x"]).1, 2);
        assert_eq!(go(&["pauli"]).1, 2);
        haetty_testkit::remove_dir_all(&dir);
    }
}
