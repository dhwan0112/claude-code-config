use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use haetty_orch::cell::Cell;
use haetty_orch::model::{
    Actor, Base, Host, Item, ItemId, Limits, Ms, Op, Seen, StartMode, State, Status, Word, Worker,
};
use haetty_orch::{queue, reconcile, step};
use haetty_proto::paths::Endpoint;
use haetty_proto::{Client, ConnectError, Role, SessionInfo, SessionState};

use crate::briefview;
use crate::config::Config;
use crate::orchcli::{now_ms, pid_alive, store_dir, ITEM_ENV, OFF};
use crate::tasks::{self, Task};

pub const STOPPED: &str = "stopped by orch stop";
pub const WAITING: &str = "waiting for the daemon";
pub const EVERY: Duration = Duration::from_secs(2);
pub const SKEW_MS: Ms = 5000;
const NAME: &str = "orch";

pub fn is_on(cfg: &Config) -> bool {
    cfg.orch.on
}

pub fn runner_busy(err: &str) -> String {
    match err.find("(pid ").and_then(|i| err[i..].find(')').map(|j| &err[i..=i + j])) {
        Some(pid) => format!("a runner runs {pid}"),
        None => err.to_string(),
    }
}

pub fn stop_exit(state: &State) -> Option<(String, i32)> {
    state.brake.as_ref().filter(|b| b.is_stop()).map(|_| (STOPPED.to_string(), 0))
}

pub fn started(item: &Item) -> bool {
    !matches!(item.status, Status::Pending | Status::Ready) && !item.status.is_final()
}

pub fn adoptable<'a>(state: &State, item: &Item, tasks: &'a [Task]) -> Option<&'a Task> {
    let prefix = format!("{}: ", item.id);
    let from = item.since_ms.saturating_sub(SKEW_MS);
    tasks
        .iter()
        .filter(|t| t.title.starts_with(&prefix) && t.created_ms >= from)
        .filter(|t| !state.items.iter().any(|i| i.task.as_deref() == Some(t.id.as_str())))
        .max_by_key(|t| t.created_ms)
}

pub fn record_of<'a>(state: &State, item: &Item, tasks: &'a [Task]) -> Option<&'a Task> {
    match &item.task {
        Some(id) => tasks.iter().find(|t| &t.id == id),
        None if item.status == Status::Starting => adoptable(state, item, tasks),
        None => None,
    }
}

pub fn adoptions(state: &State, tasks: &[Task], now: Ms) -> Vec<Op> {
    state
        .items
        .iter()
        .filter(|i| i.status == Status::Starting && i.task.is_none())
        .filter_map(|i| {
            let t = adoptable(state, i, tasks)?;
            Some(Op::Started { id: i.id, token: i.token?, task: t.id.clone(), branch: t.branch.clone(), at_ms: now })
        })
        .collect()
}

fn word_of(t: &Task, s: &SessionInfo) -> Word {
    crate::coord::rows(std::slice::from_ref(t), std::slice::from_ref(s))
        .first()
        .and_then(|r| Word::parse(r.word()))
        .unwrap_or(Word::Running)
}

pub fn worker_of(t: Option<&Task>, sessions: &[SessionInfo]) -> Worker {
    let Some(t) = t else { return Worker::NoRecord };
    match crate::coord::task_session(t, sessions) {
        None => Worker::Gone,
        Some(s) => match s.state {
            SessionState::Exited { .. } => match word_of(t, s) {
                w @ (Word::Verified | Word::Blocked | Word::NeedsReview) if s.report.is_some() => {
                    Worker::Alive { word: w, turns: s.turns }
                }
                _ => Worker::Gone,
            },
            SessionState::Held => Worker::Alive { word: Word::Held, turns: s.turns },
            SessionState::Running => Worker::Alive { word: word_of(t, s), turns: s.turns },
        },
    }
}

pub fn seen(state: &State, tasks: &[Task], sessions: &[SessionInfo]) -> Vec<Seen> {
    state
        .items
        .iter()
        .filter(|i| started(i))
        .map(|i| Seen { id: i.id, worker: worker_of(record_of(state, i, tasks), sessions) })
        .collect()
}

pub fn orchestrated(state: &State, tasks: &[Task], sessions: &[SessionInfo]) -> (bool, usize) {
    let mut records = false;
    let mut live = 0;
    for item in state.items.iter().filter(|i| started(i)) {
        if let Some(t) = record_of(state, item, tasks) {
            records = true;
            if crate::coord::task_session(t, sessions).is_some() {
                live += 1;
            }
        }
    }
    (records, live)
}

pub fn restarted(before: usize, records: bool, live: usize) -> bool {
    before > 0 && live == 0 && records
}

pub fn plan(
    state: &State,
    limits: &Limits,
    tasks: &[Task],
    sessions: &[SessionInfo],
    recover: bool,
    alive: &dyn Fn(u32) -> bool,
    now: Ms,
) -> Vec<Op> {
    let mut scratch = state.clone();
    let mut ops = Vec::new();
    let mut keep = |scratch: &mut State, found: Vec<Op>| {
        for op in found {
            if queue::apply(scratch, &op).is_ok() {
                ops.push(op);
            }
        }
    };
    let adopted = adoptions(&scratch, tasks, now);
    keep(&mut scratch, adopted);
    if recover {
        let recovered = reconcile::recover(&scratch, &seen(&scratch, tasks, sessions), limits, now);
        keep(&mut scratch, recovered);
    }
    let stepped = step::step(&scratch, limits, &seen(&scratch, tasks, sessions), alive, now);
    keep(&mut scratch, stepped);
    ops
}

pub fn base_of(state: &State, base: &Base) -> Result<String, String> {
    match base {
        Base::Branch(b) => Ok(b.clone()),
        Base::After(q) => match state.item(*q) {
            None => Err(format!("base @{q}: no such item")),
            Some(i) => i.branch.clone().ok_or_else(|| format!("base @{q}: {q} has no branch yet")),
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub title: String,
    pub repo: String,
    pub base: String,
    pub description: String,
    pub held: bool,
    pub by: String,
}

pub fn job(state: &State, item: &Item) -> Result<Job, String> {
    if item.spec.host != Host::Local {
        return Err(format!("host {}: only local items in this stage", item.spec.host.text()));
    }
    let repo = item.spec.repo.trim();
    if repo.is_empty() {
        return Err("no repository: give it with orch edit --repo".to_string());
    }
    Ok(Job {
        title: format!("{}: {}", item.id, item.spec.title.trim()),
        repo: repo.to_string(),
        base: base_of(state, &item.spec.base)?,
        description: item.spec.brief_text.clone(),
        held: item.spec.start == StartMode::Held,
        by: item.by.clone(),
    })
}

pub fn make_task(dir: &Path, job: &Job) -> Result<Task, String> {
    let draft = tasks::Draft { title: job.title.clone(), description: job.description.clone(), ..Default::default() };
    tasks::create(dir, &draft, &job.repo, &job.base)
}

pub struct Made {
    pub task: Task,
    pub session: Option<String>,
    pub held: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Halt {
    Back(String),
    Refused(String),
    Gone(String),
}

impl Halt {
    pub fn op(&self, id: ItemId, token: u64, at_ms: Ms) -> Option<Op> {
        match self {
            Halt::Back(_) => Some(Op::Observed { id, status: Status::Ready, at_ms }),
            Halt::Refused(why) => Some(Op::StartRefused { id, token, why: why.clone(), at_ms }),
            Halt::Gone(_) => None,
        }
    }

    pub fn line(&self, id: ItemId) -> String {
        match self {
            Halt::Back(why) => format!("{id} not started: {why}; it is ready again"),
            Halt::Refused(why) => format!("{id} start refused: {why}"),
            Halt::Gone(why) => format!("{id} not started: {why}"),
        }
    }
}

pub fn halt_of(state: &State, id: ItemId, token: u64) -> Result<(), Halt> {
    let Some(item) = state.item(id) else { return Err(Halt::Gone(format!("{id} is no longer in the queue"))) };
    if item.token != Some(token) {
        return Err(Halt::Gone(format!("{id} has another start token than {token}")));
    }
    match item.status {
        Status::Starting => match &state.brake {
            Some(b) if b.is_stop() => Err(Halt::Back(format!("stopped by {} before the start", b.by))),
            Some(b) => Err(Halt::Back(format!("paused by {} before the start", b.by))),
            None => Ok(()),
        },
        Status::Cancelled | Status::Skipped if item.task.is_none() => {
            Err(Halt::Refused(format!("{} before its start", item.status.word())))
        }
        other => Err(Halt::Gone(format!("{id} is {}", other.word()))),
    }
}

fn gate(cell: &Cell, id: ItemId, token: u64) -> Result<(), Halt> {
    let (cfg, _) = crate::config::reread(&[]);
    if !is_on(&cfg) {
        return Err(Halt::Back("orch was turned off before the start".to_string()));
    }
    let snap = cell.read(now_ms()).map_err(|e| Halt::Back(format!("the queue could not be read: {e}")))?;
    halt_of(&snap.state, id, token)
}

fn start(cfg: &Config, state: &State, id: ItemId, gate: &dyn Fn() -> Result<(), Halt>) -> Result<Made, Halt> {
    let refuse = Halt::Refused;
    let item = state.item(id).ok_or_else(|| Halt::Gone(format!("{id}: no such item")))?;
    let job = job(state, item).map_err(refuse)?;
    let words = cfg.worker_words();
    let (program, base_args) = words.split_first().ok_or_else(|| refuse("worker-command is empty".to_string()))?;
    let ep = Endpoint::default_for_user().map_err(|e| refuse(e.to_string()))?;
    let client = match Client::connect(&ep, Role::Control, NAME) {
        Ok(c) => c,
        Err(ConnectError::NotRunning) => return Err(refuse("no haetty daemon runs".to_string())),
        Err(e) => return Err(refuse(e.to_string())),
    };
    let dir = tasks::dir();
    let made = gate().and_then(|()| make_task(&dir, &job).map_err(refuse));
    let t = match made {
        Ok(t) => t,
        Err(h) => {
            client.disconnect();
            return Err(h);
        }
    };
    if let Err(h) = gate() {
        client.disconnect();
        tasks::remove_with_branch(&dir, &t);
        return Err(h);
    }
    let mut args = tasks::worker_args(base_args, &t);
    args.push(tasks::prompt(&t));
    let (mut spec, observe) = crate::coord::spec(cfg, program, args, &t.worktree, None);
    spec.env.retain(|(k, _)| k != ITEM_ENV);
    spec.env.push((ITEM_ENV.to_string(), id.to_string()));
    let made = if job.held { client.create_held(spec, &job.by) } else { client.create(spec) };
    let session = match made {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => None,
        Err(e) => {
            client.disconnect();
            tasks::remove_with_branch(&dir, &t);
            return Err(refuse(format!("the worker could not be made: {e}")));
        }
    };
    if let (true, Some(s)) = (observe, &session) {
        let _ = client.set_observable(s, true);
    }
    client.disconnect();
    Ok(Made { task: t, session, held: job.held })
}

struct Look {
    tasks: Vec<Task>,
    sessions: Vec<SessionInfo>,
}

fn look() -> Result<Option<Look>, String> {
    let Some(sessions) = crate::coord::sessions_if_running(NAME)? else { return Ok(None) };
    Ok(Some(Look { tasks: tasks::load_all(&tasks::dir()), sessions }))
}

struct Memory {
    recover: bool,
    before: usize,
    waiting_said: bool,
    unwritten: Vec<Op>,
}

pub enum Tick {
    Off,
    Stop,
    Waiting,
    Looked { state: State, started: usize, refused: usize },
}

fn say(line: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{}", briefview::value(line, 0, briefview::width()));
}

pub fn still_valid(state: &State, ops: &[Op]) -> (State, Vec<Op>) {
    let mut scratch = state.clone();
    let mut kept = Vec::new();
    for op in ops {
        if queue::check(&Actor::Runner, &scratch, op).is_ok() && queue::apply(&mut scratch, op).is_ok() {
            kept.push(op.clone());
        }
    }
    (scratch, kept)
}

fn started_line(id: ItemId, m: &Made) -> String {
    let session = match &m.session {
        Some(s) => format!("session {s}"),
        None => "session not confirmed (the daemon did not answer in time; the next look sees its worker)".to_string(),
    };
    format!(
        "{id} started: task {} on {}, {session}{}: {}",
        m.task.id,
        m.task.branch,
        if m.held { " (held: the person starts it)" } else { "" },
        m.task.title
    )
}

fn tick(cell: &Cell, mem: &mut Memory) -> Result<Tick, String> {
    let (cfg, _) = crate::config::reread(&[]);
    if !is_on(&cfg) {
        return Ok(Tick::Off);
    }
    let Some(look) = look()? else {
        if stop_exit(&cell.read(now_ms())?.state).is_some() {
            return Ok(Tick::Stop);
        }
        if !mem.waiting_said {
            say(WAITING);
            mem.waiting_said = true;
        }
        mem.recover = true;
        return Ok(Tick::Waiting);
    };
    mem.waiting_said = false;
    let now = now_ms();
    let mut stop = false;
    let mut live_now = 0;
    let mut written = Vec::new();
    let unwritten = std::mem::take(&mut mem.unwritten);
    let wrote = cell.write(&Actor::Runner, now, |state| {
        let (state, mut ops) = still_valid(state, &unwritten);
        if stop_exit(&state).is_some() {
            stop = true;
            return Ok(ops);
        }
        let (records, live) = orchestrated(&state, &look.tasks, &look.sessions);
        live_now = live;
        let recovering = mem.recover || restarted(mem.before, records, live);
        let planned = plan(
            &state,
            &crate::config::limits_from_config(&cfg),
            &look.tasks,
            &look.sessions,
            recovering,
            &pid_alive,
            now,
        );
        written = planned.clone();
        ops.extend(planned);
        Ok(ops)
    });
    let state = match wrote {
        Ok(s) => s,
        Err(e) => {
            mem.unwritten = unwritten;
            return Err(e);
        }
    };
    if stop {
        return Ok(Tick::Stop);
    }
    mem.recover = false;
    mem.before = live_now;
    let mut state = state;
    let (mut started, mut refused) = (0, 0);
    for (id, token) in written.iter().filter_map(|op| match op {
        Op::Starting { id, token, .. } => Some((*id, *token)),
        _ => None,
    }) {
        let (op, line) = match start(&cfg, &state, id, &|| gate(cell, id, token)) {
            Ok(m) => {
                started += 1;
                let op =
                    Op::Started { id, token, task: m.task.id.clone(), branch: m.task.branch.clone(), at_ms: now_ms() };
                (Some(op), started_line(id, &m))
            }
            Err(h) => {
                refused += usize::from(matches!(h, Halt::Refused(_)));
                (h.op(id, token, now_ms()), h.line(id))
            }
        };
        say(&line);
        let Some(op) = op else { continue };
        match cell.write(&Actor::Runner, now_ms(), |_| Ok(vec![op.clone()])) {
            Ok(s) => state = s,
            Err(e) => {
                say(&format!("{id}: not journaled yet ({e}); the next look journals it first"));
                mem.unwritten.push(op);
            }
        }
    }
    Ok(Tick::Looked { state, started, refused })
}

pub fn summary(t: &Tick) -> String {
    match t {
        Tick::Off => OFF.to_string(),
        Tick::Stop => STOPPED.to_string(),
        Tick::Waiting => format!("{WAITING}: nothing observed, nothing started"),
        Tick::Looked { state, started, refused } => {
            let n = state.items.len();
            let count = |f: &dyn Fn(Status) -> bool| state.items.iter().filter(|i| f(i.status)).count();
            let waiting = count(&|s| matches!(s, Status::Pending | Status::Ready));
            let open = count(&|s| s.holds_open());
            let person = count(&|s| s.for_person());
            let done = count(&|s| s.is_final());
            format!(
                "one look: {n} items ({waiting} waiting to start, {open} open, {person} for the person, {done} final); \
                 {started} started, {refused} refused"
            )
        }
    }
}

pub fn run(once: bool) -> (String, i32) {
    let (cfg, _) = crate::config::reread(&[]);
    if !is_on(&cfg) {
        return (OFF.to_string(), 2);
    }
    let cell = match Cell::open(&store_dir()) {
        Ok(c) => c,
        Err(e) => return (format!("haetty orch run: {e}"), 1),
    };
    let _lock = match cell.runner_lock(now_ms()) {
        Ok(l) => l,
        Err(e) => return (runner_busy(&e), 1),
    };
    let mut mem = Memory { recover: true, before: 0, waiting_said: false, unwritten: Vec::new() };
    let mut last_error: Option<String> = None;
    loop {
        match tick(&cell, &mut mem) {
            Ok(Tick::Stop) => return (STOPPED.to_string(), 0),
            Ok(Tick::Off) => return (OFF.to_string(), 2),
            Ok(t) if once => return (summary(&t), 0),
            Err(e) if once => return (format!("haetty orch run: {e}"), 1),
            Err(e) => {
                if last_error.as_deref() != Some(e.as_str()) {
                    let _ =
                        writeln!(std::io::stderr().lock(), "haetty orch run: {e} (nothing starts until this clears)");
                    last_error = Some(e);
                }
            }
            Ok(_) => {
                if last_error.take().is_some() {
                    let _ = writeln!(std::io::stderr().lock(), "haetty orch run: the queue is readable again");
                }
            }
        }
        std::thread::sleep(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_orch::model::{Grade, Spec, Stop, Wait};
    use haetty_proto::wire::{Attention, WorkerReport};

    fn sess(id: &str, cwd: &str, state: SessionState) -> SessionInfo {
        SessionInfo { cwd: cwd.into(), state, created_ms: 1, ..SessionInfo::reduced(id.into()) }
    }

    fn task(id: &str, title: &str, created_ms: Ms) -> Task {
        Task {
            id: id.into(),
            title: title.into(),
            worktree: format!("/w/{id}"),
            branch: format!("task/{id}"),
            created_ms,
            ..Default::default()
        }
    }

    fn add(s: &mut State, title: &str, at: Ms) -> ItemId {
        let id = ItemId(s.next_id + 1);
        let mut spec = Spec::new(title);
        spec.repo = "/r".into();
        let op = Op::Add { id, spec, by: "person".into(), grade: Grade::Person, at_ms: at };
        queue::apply(s, &op).unwrap();
        id
    }

    fn starting(s: &mut State, id: ItemId, at: Ms) -> u64 {
        let token = s.next_token + 1;
        queue::apply(s, &Op::Starting { id, token, host: "local".into(), at_ms: at }).unwrap();
        token
    }

    fn started_as(s: &mut State, id: ItemId, task: &str, at: Ms) {
        let token = starting(s, id, at);
        let op = Op::Started { id, token, task: task.into(), branch: format!("task/{task}"), at_ms: at };
        queue::apply(s, &op).unwrap();
    }

    fn never_dead(_: u32) -> bool {
        true
    }

    #[test]
    fn a_running_held_exited_missing_and_unrecorded_worker_are_seen_as_haetty_workers_sees_them() {
        let mut s = State::default();
        let ids: Vec<ItemId> = (1..=6).map(|n| add(&mut s, &format!("i{n}"), 1)).collect();
        for (n, id) in ids.iter().take(5).enumerate() {
            started_as(&mut s, *id, &format!("t{}", n + 1), 2);
        }
        let tasks: Vec<Task> = (1..=4).map(|n| task(&format!("t{n}"), &format!("q{n}: i{n}"), 2)).collect();
        let mut busy = sess("s1", "/w/t1", SessionState::Running);
        busy.busy = true;
        busy.turns = 2;
        let mut held = sess("s2", "/w/t2", SessionState::Held);
        held.turns = 0;
        let exited = sess("s3", "/w/t3", SessionState::Exited { code: Some(0) });
        let seen = seen(&s, &tasks, &[busy, held, exited]);
        assert_eq!(
            seen,
            vec![
                Seen { id: ids[0], worker: Worker::Alive { word: Word::Running, turns: 2 } },
                Seen { id: ids[1], worker: Worker::Alive { word: Word::Held, turns: 0 } },
                Seen { id: ids[2], worker: Worker::Gone },
                Seen { id: ids[3], worker: Worker::Gone },
                Seen { id: ids[4], worker: Worker::NoRecord },
            ]
        );
    }

    #[test]
    fn a_report_and_a_permission_question_give_the_same_words_as_haetty_workers() {
        let t = task("t1", "q1: x", 1);
        let mut done = sess("s1", "/w/t1", SessionState::Running);
        done.turns = 1;
        done.report = Some(WorkerReport {
            status: "verified".into(),
            evidence: haetty_proto::wire::Secret("ran it".into()),
            ..Default::default()
        });
        assert_eq!(worker_of(Some(&t), &[done.clone()]), Worker::Alive { word: Word::Verified, turns: 1 });
        let mut asks = done;
        asks.attention = Attention::Ask;
        assert_eq!(worker_of(Some(&t), &[asks]), Worker::Alive { word: Word::Asks, turns: 1 });
        let quiet = sess("s2", "/w/t1", SessionState::Running);
        assert_eq!(worker_of(Some(&t), &[quiet]), Worker::Alive { word: Word::NoReport, turns: 0 });
        assert_eq!(worker_of(None, &[]), Worker::NoRecord);
    }

    #[test]
    fn items_not_yet_started_and_final_items_are_not_observed() {
        let mut s = State::default();
        add(&mut s, "a", 1);
        let b = add(&mut s, "b", 1);
        queue::apply(&mut s, &Op::Cancel { id: b, at_ms: 2 }).unwrap();
        assert!(seen(&s, &[task("t1", "q1: a", 1), task("t2", "q2: b", 1)], &[]).is_empty());
    }

    #[test]
    fn a_crashed_start_finds_its_task_by_the_title_prefix_within_five_seconds_before_the_start() {
        let mut s = State::default();
        let q3 = (0..3).map(|_| add(&mut s, "x", 1)).last().unwrap();
        let token = starting(&mut s, q3, 10_000);
        let item = s.item(q3).unwrap().clone();
        let early = task("t1", "q3: x", 4_999);
        let edge = task("t2", "q3: x", 5_000);
        let other = task("t3", "q30: x", 9_000);
        let later = task("t4", "q3: x", 11_000);
        assert_eq!(adoptable(&s, &item, &[early.clone(), other.clone()]), None);
        assert_eq!(
            adoptable(&s, &item, &[early.clone(), edge.clone(), other.clone()]).map(|t| t.id.as_str()),
            Some("t2")
        );
        assert_eq!(adoptable(&s, &item, &[edge.clone(), later.clone()]).map(|t| t.id.as_str()), Some("t4"));
        assert_eq!(
            adoptions(&s, &[early, edge, other], 12_000),
            vec![Op::Started { id: q3, token, task: "t2".into(), branch: "task/t2".into(), at_ms: 12_000 }]
        );
    }

    #[test]
    fn a_task_another_item_already_owns_is_never_taken_by_a_crashed_start() {
        let mut s = State::default();
        let q1 = add(&mut s, "x", 1);
        started_as(&mut s, q1, "t1", 10_000);
        let q2 = add(&mut s, "y", 1);
        starting(&mut s, q2, 10_000);
        let stolen = task("t1", "q2: y", 10_000);
        assert_eq!(adoptable(&s, s.item(q2).unwrap(), std::slice::from_ref(&stolen)), None);
        assert!(adoptions(&s, &[stolen], 11_000).is_empty());
    }

    #[test]
    fn a_daemon_restart_is_seen_only_when_every_orchestrated_session_is_gone_while_records_remain() {
        let mut s = State::default();
        let q1 = add(&mut s, "x", 1);
        started_as(&mut s, q1, "t1", 2);
        let tasks = [task("t1", "q1: x", 2)];
        let live = [sess("s1", "/w/t1", SessionState::Running)];
        assert_eq!(orchestrated(&s, &tasks, &live), (true, 1));
        assert_eq!(orchestrated(&s, &tasks, &[]), (true, 0));
        assert_eq!(orchestrated(&s, &[], &[]), (false, 0));
        assert!(restarted(1, true, 0));
        assert!(!restarted(0, true, 0));
        assert!(!restarted(1, true, 1));
        assert!(!restarted(1, false, 0));
    }

    #[test]
    fn recovery_makes_a_start_cut_short_before_its_task_ready_again_and_the_step_starts_it_anew() {
        let mut s = State::default();
        let q1 = add(&mut s, "x", 1);
        starting(&mut s, q1, 1_000);
        let limits = Limits::default();
        let ops = plan(&s, &limits, &[], &[], true, &never_dead, 200_000);
        assert_eq!(ops[0], Op::Observed { id: q1, status: Status::Ready, at_ms: 200_000 });
        assert!(matches!(ops[1], Op::Starting { id, .. } if id == q1));
        let quiet = plan(&s, &limits, &[], &[], false, &never_dead, 200_000);
        assert!(quiet.is_empty());
    }

    #[test]
    fn a_crashed_start_whose_task_exists_is_journaled_as_started_before_it_is_observed() {
        let mut s = State::default();
        let q1 = add(&mut s, "x", 1);
        let token = starting(&mut s, q1, 10_000);
        let tasks = [task("t7", "q1: x", 10_500)];
        let mut live = sess("s1", "/w/t7", SessionState::Running);
        live.busy = true;
        let ops = plan(&s, &Limits::default(), &tasks, &[live], true, &never_dead, 20_000);
        assert_eq!(
            ops,
            vec![
                Op::Started { id: q1, token, task: "t7".into(), branch: "task/t7".into(), at_ms: 20_000 },
                Op::Observed { id: q1, status: Status::Running, at_ms: 20_000 },
            ]
        );
    }

    #[test]
    fn a_started_item_whose_session_is_gone_after_a_restart_is_lost_and_not_started_again() {
        let mut s = State::default();
        let q1 = add(&mut s, "x", 1);
        started_as(&mut s, q1, "t1", 2);
        let ops = plan(&s, &Limits::default(), &[task("t1", "q1: x", 2)], &[], true, &never_dead, 300_000);
        assert_eq!(ops, vec![Op::Observed { id: q1, status: Status::Stopped(Stop::Lost), at_ms: 300_000 }]);
    }

    #[test]
    fn the_plan_starts_ready_items_up_to_the_active_limit() {
        let mut s = State::default();
        for n in 0..4 {
            add(&mut s, &format!("i{n}"), 1);
        }
        let limits = Limits { active: 2, ..Limits::default() };
        let ops = plan(&s, &limits, &[], &[], true, &never_dead, 10);
        assert_eq!(ops.iter().filter(|o| matches!(o, Op::Starting { .. })).count(), 2);
    }

    #[test]
    fn a_stop_ends_the_runner_with_exit_0_and_a_plain_pause_does_not() {
        let mut s = State::default();
        add(&mut s, "x", 1);
        assert_eq!(stop_exit(&s), None);
        let pause =
            |reason: &str| Op::Pause { grade: Grade::Person, by: "person".into(), reason: reason.into(), at_ms: 2 };
        queue::apply(&mut s, &pause("lunch")).unwrap();
        assert_eq!(stop_exit(&s), None);
        assert!(plan(&s, &Limits::default(), &[], &[], true, &never_dead, 3).is_empty());
        queue::apply(&mut s, &pause(haetty_orch::model::STOP_REASON)).unwrap();
        assert_eq!(stop_exit(&s), Some((STOPPED.to_string(), 0)));
        assert!(plan(&s, &Limits::default(), &[], &[], true, &never_dead, 3).is_empty());
    }

    #[test]
    fn a_base_after_an_item_is_that_items_branch_and_is_refused_before_it_has_one() {
        let mut s = State::default();
        let q1 = add(&mut s, "x", 1);
        assert_eq!(base_of(&s, &Base::Branch("dev".into())), Ok("dev".to_string()));
        assert_eq!(base_of(&s, &Base::After(q1)), Err("base @q1: q1 has no branch yet".to_string()));
        assert_eq!(base_of(&s, &Base::After(ItemId(9))), Err("base @q9: no such item".to_string()));
        started_as(&mut s, q1, "t1", 2);
        assert_eq!(base_of(&s, &Base::After(q1)), Ok("task/t1".to_string()));
    }

    #[test]
    fn a_job_names_the_task_after_its_item_and_keeps_a_held_start_held() {
        let mut s = State::default();
        let q1 = add(&mut s, "  fix it ", 1);
        let item = s.item_mut(q1).unwrap();
        item.spec.brief = "/nowhere/b.md".into();
        item.spec.brief_text = "the text the person approved".into();
        item.spec.start = StartMode::Held;
        let j = job(&s, s.item(q1).unwrap()).unwrap();
        assert_eq!(
            j,
            Job {
                title: "q1: fix it".into(),
                repo: "/r".into(),
                base: "main".into(),
                description: "the text the person approved".into(),
                held: true,
                by: "person".into(),
            }
        );
    }

    #[test]
    fn a_job_without_a_repository_or_on_a_named_host_is_refused() {
        let mut s = State::default();
        let q1 = add(&mut s, "x", 1);
        s.item_mut(q1).unwrap().spec.host = Host::Named("pauli".into());
        assert_eq!(job(&s, s.item(q1).unwrap()).unwrap_err(), "host pauli: only local items in this stage");
        let item = s.item_mut(q1).unwrap();
        item.spec.host = Host::Local;
        item.spec.repo = String::new();
        assert!(job(&s, s.item(q1).unwrap()).unwrap_err().starts_with("no repository"));
    }

    #[test]
    fn a_task_the_runner_makes_has_no_sender_so_it_is_neither_started_at_once_nor_counted_as_a_tools() {
        let Some(r) = crate::gitview::tests::repo("orchrun-task-by") else { return };
        std::fs::write(r.join("a.txt"), "a\n").unwrap();
        assert!(crate::gitview::tests::sh(&r, &["add", "."]));
        assert!(crate::gitview::tests::sh(&r, &["commit", "-qm", "one"]));
        let dir = r.parent().unwrap().join("tasks");
        let j = Job {
            title: "q1: act".into(),
            repo: r.to_string_lossy().into_owned(),
            base: "main".into(),
            description: "do it".into(),
            held: true,
            by: "llm-s1".into(),
        };
        let t = make_task(&dir, &j).unwrap();
        assert_eq!(t.by, "", "the window's mcp-task-start = at-once starts only tasks with a sender");
        assert_eq!(t.description, "do it");
        assert_eq!(tasks::open_by_tools(&dir), 0, "queue tasks do not use up the MCP tools' open limit");
        tasks::remove_with_branch(&dir, &t);
        haetty_testkit::remove_dir_all(r.parent().unwrap());
    }

    #[test]
    fn a_start_goes_on_only_while_its_item_is_starting_with_its_token_and_no_brake() {
        let mut s = State::default();
        let q1 = add(&mut s, "a", 1);
        let q2 = add(&mut s, "b", 1);
        let q3 = add(&mut s, "c", 1);
        let t1 = starting(&mut s, q1, 2);
        let t2 = starting(&mut s, q2, 2);
        let t3 = starting(&mut s, q3, 2);
        assert_eq!(halt_of(&s, q1, t1), Ok(()));
        assert!(matches!(halt_of(&s, q1, t1 + 9), Err(Halt::Gone(_))));
        queue::apply(&mut s, &Op::Cancel { id: q2, at_ms: 3 }).unwrap();
        queue::apply(&mut s, &Op::Skip { id: q3, at_ms: 3 }).unwrap();
        let cancelled = halt_of(&s, q2, t2).unwrap_err();
        assert_eq!(cancelled, Halt::Refused("cancelled before its start".into()));
        assert_eq!(halt_of(&s, q3, t3).unwrap_err(), Halt::Refused("skipped before its start".into()));
        let op = cancelled.op(q2, t2, 4).unwrap();
        assert!(queue::check(&Actor::Runner, &s, &op).is_ok(), "a refusal of a cancelled start is journaled");
        let stop = Op::Pause { grade: Grade::Person, by: "person".into(), reason: "stop".into(), at_ms: 5 };
        queue::apply(&mut s, &stop).unwrap();
        let back = halt_of(&s, q1, t1).unwrap_err();
        assert_eq!(back, Halt::Back("stopped by person before the start".into()));
        let op = back.op(q1, t1, 6).unwrap();
        queue::apply(&mut s, &op).unwrap();
        assert_eq!(s.item(q1).unwrap().status, Status::Ready);
        assert_eq!(back.line(q1), "q1 not started: stopped by person before the start; it is ready again");
    }

    #[test]
    fn an_op_the_runner_could_not_journal_is_kept_for_the_next_look_while_it_still_applies() {
        let mut s = State::default();
        let q1 = add(&mut s, "a", 1);
        let token = starting(&mut s, q1, 2);
        let refused = Op::StartRefused { id: q1, token, why: "x".into(), at_ms: 3 };
        let stale = Op::StartRefused { id: q1, token: token + 1, why: "y".into(), at_ms: 3 };
        let (after, kept) = still_valid(&s, &[refused.clone(), stale]);
        assert_eq!(kept, vec![refused]);
        assert_eq!(after.item(q1).unwrap().status, Status::Stopped(Stop::StartRefused));
        assert_eq!(s.item(q1).unwrap().status, Status::Starting, "the state it was given is not changed");
    }

    #[test]
    fn a_worker_that_reported_and_exited_keeps_its_report_and_one_that_exited_without_one_is_gone() {
        let t = task("t1", "q1: x", 1);
        let mut done = sess("s1", "/w/t1", SessionState::Exited { code: Some(0) });
        done.turns = 1;
        done.report = Some(WorkerReport {
            status: "verified".into(),
            evidence: haetty_proto::wire::Secret("ran it".into()),
            ..Default::default()
        });
        assert_eq!(worker_of(Some(&t), &[done.clone()]), Worker::Alive { word: Word::Verified, turns: 1 });
        let mut blocked = done.clone();
        blocked.report = Some(WorkerReport { status: "blocked".into(), ..Default::default() });
        assert_eq!(worker_of(Some(&t), &[blocked]), Worker::Alive { word: Word::Blocked, turns: 1 });
        let mut odd = done.clone();
        odd.report = Some(WorkerReport { status: "whatever".into(), ..Default::default() });
        assert_eq!(worker_of(Some(&t), &[odd]), Worker::Gone);
        done.report = None;
        assert_eq!(worker_of(Some(&t), &[done]), Worker::Gone);
    }

    #[test]
    fn the_runner_is_off_until_the_config_says_orch_on() {
        let mut c = Config::default();
        assert!(!is_on(&c));
        c.set("orch", "on").unwrap();
        assert!(is_on(&c));
        assert_eq!(OFF, "orch is off (config: orch = on)");
    }

    #[test]
    fn a_busy_runner_lock_names_the_pid_of_the_runner_that_holds_it() {
        assert_eq!(runner_busy("a runner runs: busy (pid 4242)"), "a runner runs (pid 4242)");
        assert_eq!(runner_busy("a runner runs: busy (pid unknown)"), "a runner runs (pid unknown)");
        assert_eq!(runner_busy("disk full"), "disk full");
    }

    #[test]
    fn the_once_summary_counts_the_items_and_the_starts() {
        let mut s = State::default();
        add(&mut s, "a", 1);
        let q2 = add(&mut s, "b", 1);
        started_as(&mut s, q2, "t2", 2);
        queue::apply(&mut s, &Op::Observed { id: q2, status: Status::Waiting(Wait::Blocked), at_ms: 3 }).unwrap();
        let text = summary(&Tick::Looked { state: s, started: 1, refused: 0 });
        assert_eq!(
            text,
            "one look: 2 items (1 waiting to start, 1 open, 1 for the person, 0 final); 1 started, 0 refused"
        );
        assert_eq!(summary(&Tick::Stop), STOPPED);
    }
}
