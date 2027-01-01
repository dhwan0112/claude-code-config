use std::path::Path;

use haetty_orch::model::{Brake, Limits, State, Status, Stop, Wait};
use haetty_orch::{decide, peek};

use crate::fleetview::{self, Row};
use crate::sidebar::WorkerRow;
use crate::tasks::{self, Task};

const TITLE_MAX: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Due {
    pub item: String,
    pub task: String,
    pub what: &'static str,
    pub title: String,
    pub action: String,
    pub by: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Known {
    item: String,
    task: String,
    word: &'static str,
}

#[derive(Default)]
pub struct QueueView {
    read: Option<(peek::Mark, Limits)>,
    due: Vec<Due>,
    known: Vec<Known>,
    told: bool,
}

pub fn words(what: &str) -> &'static str {
    match what {
        decide::APPROVE => "waits for approval",
        decide::STUCK_DEP => "waits for an item that stopped",
        decide::CANNOT_START => "cannot start",
        decide::PAUSED => "the queue is paused",
        decide::OPEN_FULL => "every open slot waits for you",
        w => match Status::parse(w) {
            Some(Status::Waiting(Wait::Asks)) => "asks",
            Some(Status::Waiting(Wait::Held)) => "held",
            Some(Status::Waiting(Wait::NoTurnYet)) => "no turn yet",
            Some(Status::Waiting(Wait::Blocked)) => "blocked",
            Some(Status::Waiting(Wait::NeedsReview)) => "needs review",
            Some(Status::Waiting(Wait::NoReport)) => "no report",
            Some(Status::Stopped(Stop::StartRefused)) => "start refused",
            Some(Status::Stopped(Stop::Lost)) => "lost",
            Some(Status::Stopped(Stop::GaveUp)) => "gave up",
            _ => "waits for you",
        },
    }
}

fn short(what: &str) -> &'static str {
    match what {
        decide::APPROVE => "approve?",
        decide::STUCK_DEP => "stuck",
        decide::CANNOT_START => "can't start",
        w => words(w),
    }
}

fn only_the_queue_knows(status: Status) -> Option<&'static str> {
    match status {
        Status::Waiting(Wait::NoTurnYet) | Status::Stopped(_) => Some(words(status.word())),
        _ => None,
    }
}

fn due_of(state: &State, limits: &Limits) -> Vec<Due> {
    let mut out: Vec<Due> = Vec::new();
    for d in decide::list(state, limits, 0) {
        let id = d.item.map(|i| i.to_string()).unwrap_or_default();
        if !id.is_empty() && out.iter().any(|o| o.item == id) {
            continue;
        }
        let item = d.item.and_then(|i| state.item(i));
        out.push(Due {
            task: item.and_then(|i| i.task.clone()).unwrap_or_default(),
            what: d.what,
            title: item.map(|i| tasks::plain(&i.spec.title).chars().take(TITLE_MAX).collect()).unwrap_or_default(),
            action: crate::orchcli::action_text(&d),
            by: match item {
                Some(i) if i.by.starts_with(decide::OUTSIDE) => tasks::plain(&i.by),
                None if d.what == decide::PAUSED => state.brake.as_ref().map(paused_by).unwrap_or_default(),
                _ => String::new(),
            },
            item: id,
        });
    }
    out
}

fn paused_by(b: &Brake) -> String {
    let (by, why) = (tasks::plain(&b.by), tasks::plain(&b.reason));
    if why.trim().is_empty() || why == crate::orchcli::PAUSE_REASON {
        by
    } else {
        format!("{by}: {why}")
    }
}

fn known_of(state: &State) -> Vec<Known> {
    state
        .items
        .iter()
        .filter_map(|i| {
            let (word, task) = (only_the_queue_knows(i.status)?, i.task.clone()?);
            Some(Known { item: i.id.to_string(), task, word })
        })
        .collect()
}

fn same_job(item: &str, task: &str, t: &Task) -> bool {
    !task.is_empty() && t.id == task && t.title.strip_prefix(item).is_some_and(|rest| rest.starts_with(':'))
}

fn still_so(what: &str, state: fleetview::State) -> bool {
    use fleetview::State as S;
    match Status::parse(what) {
        Some(Status::Waiting(Wait::Blocked)) => state == S::Blocked,
        Some(Status::Waiting(Wait::NoReport | Wait::NoTurnYet | Wait::Held)) => {
            matches!(state, S::NoReport | S::Ended)
        }
        Some(Status::Waiting(Wait::Asks | Wait::NeedsReview)) => false,
        _ => true,
    }
}

impl QueueView {
    pub fn refresh(&mut self, dir: &Path, on: bool, limits: &Limits) -> bool {
        if !on {
            let had = !(self.due.is_empty() && self.known.is_empty());
            *self = QueueView::default();
            return had;
        }
        let key = (peek::mark(dir), limits.clone());
        if self.read.as_ref() == Some(&key) {
            return false;
        }
        let state = match peek::once(dir) {
            Some(Ok(s)) => s,
            Some(Err(peek::Fault::NotRead(e))) => {
                if !std::mem::replace(&mut self.told, true) {
                    log::warn!("work queue: {e}; what was shown stays");
                }
                return false;
            }
            Some(Err(peek::Fault::Damaged(e))) => {
                log::warn!("work queue: {e}");
                State::default()
            }
            None => return false,
        };
        self.told = false;
        self.read = Some(key);
        self.take(&state, limits)
    }

    pub fn take(&mut self, state: &State, limits: &Limits) -> bool {
        let (due, known) = (due_of(state, limits), known_of(state));
        let changed = due != self.due || known != self.known;
        self.due = due;
        self.known = known;
        changed
    }

    pub fn word_of(&self, t: &Task) -> Option<&'static str> {
        self.known.iter().find(|k| same_job(&k.item, &k.task, t)).map(|k| k.word)
    }

    pub fn worker_rows(&self, tasks: &[Task]) -> Vec<WorkerRow> {
        self.due
            .iter()
            .filter(|d| d.in_workers())
            .filter(|d| !tasks.iter().any(|t| same_job(&d.item, &d.task, t)))
            .map(|d| WorkerRow {
                text: if d.item.is_empty() { "◇ queue paused".into() } else { format!("◇ {} ", d.item) },
                held: (!d.item.is_empty()).then(|| (short(d.what).into(), d.title.clone())),
                queue: Some(d.hint()),
                ..Default::default()
            })
            .collect()
    }

    pub fn fleet_rows(&self, rows: &mut Vec<Row>, tasks: &[Task]) {
        for d in &self.due {
            let job = tasks.iter().find(|t| same_job(&d.item, &d.task, t));
            if let Some(r) = job.and_then(|t| rows.iter_mut().find(|r| r.task == t.id)) {
                if still_so(d.what, r.state) {
                    r.queue = words(d.what).into();
                    r.hint = d.hint();
                }
                continue;
            }
            rows.push(Row {
                id: format!("queue:{}", if d.item.is_empty() { d.what } else { &d.item }),
                queue: words(d.what).into(),
                hint: d.hint(),
                ..Row::tab("", &d.name(), fleetview::State::NeedsReview, "")
            });
        }
        fleetview::sort(rows);
    }
}

impl Due {
    fn in_workers(&self) -> bool {
        !self.item.is_empty() || self.what == decide::PAUSED
    }

    fn name(&self) -> String {
        match (self.item.is_empty(), self.what) {
            (true, decide::PAUSED) => format!("paused by {}", self.by),
            (true, what) => words(what).into(),
            (false, what) if self.by.is_empty() => format!("{} {} · {}", self.item, short(what), self.title),
            (false, what) => format!("{} {} {} · {}", self.item, short(what), self.by, self.title),
        }
    }

    fn hint(&self) -> String {
        if self.what == decide::PAUSED {
            format!("work queue: {} · paused by {}", self.action, self.by)
        } else if self.item.is_empty() {
            format!("work queue: {}", self.action)
        } else {
            format!("{}: {}", self.item, self.action)
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use fleetview::State as S;
    use haetty_orch::cell::Cell;
    use haetty_orch::model::{Actor, Grade, ItemId, Op, Spec};
    use std::path::PathBuf;

    pub fn sample() -> (State, Vec<(Task, S)>) {
        let titles = [
            "Fix the parser",
            "Port the tests",
            "Update the docs",
            "Split the module",
            "Cut the release notes",
            "Measure start-up",
        ];
        let adds: Vec<Op> = titles
            .iter()
            .zip(1..)
            .map(|(t, n)| Op::Add { id: ItemId(n), spec: Spec::new(t), by: "llm".into(), grade: Grade::Plan, at_ms: 5 })
            .collect();
        let mut state = State::default();
        haetty_orch::queue::replay(&mut state, &adds);
        running(&mut state, 0, "t1", Status::Running);
        running(&mut state, 1, "t2", Status::Waiting(Wait::NeedsReview));
        running(&mut state, 2, "t3", Status::Waiting(Wait::Blocked));
        running(&mut state, 3, "t4", Status::Stopped(Stop::GaveUp));
        state.items[4].by = "mcp-review".into();
        state.items[5].approved = true;
        let (by, reason) = ("mcp-review".into(), "main is red".into());
        state.brake = Some(Brake { grade: Grade::Propose, by, reason, at_ms: 9 });
        let tasks = vec![
            (task("t1", "q1: Fix the parser"), S::Running),
            (task("t2", "q2: Port the tests"), S::NeedsReview),
            (task("t3", "q3: Update the docs"), S::Blocked),
            (task("t4", "q4: Split the module"), S::Ended),
        ];
        (state, tasks)
    }

    fn queue(name: &str, specs: &[&str]) -> (PathBuf, State) {
        let d = haetty_testkit::run_dir(&format!("queueview-{name}"));
        let by = Actor::Client { grade: Grade::Plan, name: "llm".into() };
        let cell = Cell::open(&d).unwrap();
        for t in specs {
            cell.write(&by, 5, |s| {
                let (id, spec) = (ItemId(s.next_id + 1), Spec::new(t));
                Ok(vec![Op::Add { id, spec, by: "llm".into(), grade: Grade::Plan, at_ms: 5 }])
            })
            .unwrap();
        }
        let state = cell.read(6).unwrap().state;
        (d, state)
    }

    fn running(state: &mut State, n: usize, task: &str, status: Status) {
        let i = &mut state.items[n];
        i.approved = true;
        i.task = Some(task.into());
        i.status = status;
    }

    fn task(id: &str, title: &str) -> Task {
        Task { id: id.into(), title: title.into(), ..Task::default() }
    }

    fn view(state: &State) -> QueueView {
        let mut v = QueueView::default();
        v.take(state, &Limits::default());
        v
    }

    fn row(task: &str, state: S) -> Row {
        Row { task: task.into(), ..Row::tab("s", "row", state, "") }
    }

    #[test]
    fn with_the_queue_off_nothing_is_read_and_what_was_shown_goes() {
        let (d, _) = queue("off", &["one"]);
        let mut v = QueueView::default();
        assert!(!v.refresh(&d, false, &Limits::default()));
        assert!(v.read.is_none() && v.worker_rows(&[]).is_empty());
        assert!(v.refresh(&d, true, &Limits::default()));
        assert_eq!(v.worker_rows(&[]).len(), 1);
        assert!(v.refresh(&d, false, &Limits::default()));
        let mut rows = vec![row("", S::Running)];
        let before = rows.clone();
        v.fleet_rows(&mut rows, &[]);
        assert_eq!(rows, before);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn it_reads_again_only_after_a_change() {
        let (d, _) = queue("again", &["one"]);
        let mut v = QueueView::default();
        assert!(v.refresh(&d, true, &Limits::default()));
        v.due.clear();
        assert!(!v.refresh(&d, true, &Limits::default()));
        assert!(v.due.is_empty(), "the files did not change, so they were not read");
        let more = Limits { open: 1, ..Limits::default() };
        assert!(v.refresh(&d, true, &more), "the limits changed");
        std::fs::write(d.join(haetty_orch::store::SNAPSHOT), b"{").unwrap();
        assert!(v.refresh(&d, true, &more));
        assert!(v.worker_rows(&[]).is_empty(), "a damaged queue shows no line");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_file_that_cannot_be_opened_keeps_the_lines_and_is_tried_again() {
        let (d, _) = queue("unopened", &["one"]);
        let (journal, away) = (d.join(haetty_orch::store::JOURNAL), d.join("away"));
        let mut v = QueueView::default();
        assert!(v.refresh(&d, true, &Limits::default()));
        let seen = v.read.clone();
        std::fs::rename(&journal, &away).unwrap();
        std::fs::create_dir(&journal).unwrap();
        assert!(!v.refresh(&d, true, &Limits::default()));
        assert_eq!(v.worker_rows(&[]).len(), 1, "what waits for the person stays on the screen");
        assert!(v.told && v.read == seen, "the files do not count as read");
        std::fs::remove_dir(&journal).unwrap();
        std::fs::rename(&away, &journal).unwrap();
        v.due.clear();
        v.read = None;
        assert!(v.refresh(&d, true, &Limits::default()));
        assert!(!v.told && v.worker_rows(&[]).len() == 1);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn workers_get_a_line_only_for_an_item_without_a_task_that_needs_the_person() {
        let (d, mut state) = queue("workers", &["new", "ready", "runs"]);
        state.items[1].approved = true;
        running(&mut state, 2, "t6", Status::Waiting(Wait::NeedsReview));
        let v = view(&state);
        let rows = v.worker_rows(&[task("t6", "q3: runs")]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "◇ q1 ");
        assert_eq!(rows[0].held, Some(("approve?".into(), "new".into())), "the title is last and may be cut");
        assert!(rows[0].queue.as_deref().unwrap().contains("haetty orch approve q1"));
        assert_eq!(v.worker_rows(&[]).len(), 2, "its task's record is gone, so the item itself is shown");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_pause_is_one_line_in_workers_and_says_who_and_why_in_fleet_and_when_asked() {
        let (d, mut state) = queue("pause", &["Cut · approved", "stopped"]);
        state.items[0].by = "mcp-review".into();
        state.items[1].approved = true;
        let pause =
            |grade, by: &str, reason: &str| Some(Brake { grade, by: by.into(), reason: reason.into(), at_ms: 9 });
        let titles = |v: &QueueView| {
            let mut rows = Vec::new();
            v.fleet_rows(&mut rows, &[]);
            rows.into_iter().map(|r| r.title).collect::<Vec<_>>()
        };
        state.brake = pause(Grade::Propose, "mcp-review", "main\u{1b}[H is red");
        let v = view(&state);
        let line = v.worker_rows(&[]).into_iter().find(|r| r.text == "◇ queue paused").expect("the pause");
        assert_eq!(line.held, None);
        let hint = line.queue.unwrap();
        assert!(hint.starts_with("work queue: resume · paused by mcp-review: main"), "{hint}");
        let shown = titles(&v);
        assert!(shown.iter().any(|t| t == "q1 approve? mcp-review · Cut · approved"), "{shown:?}");
        assert!(
            shown.iter().any(|t| t.starts_with("paused by mcp-review: main") && !t.contains('\u{1b}')),
            "{shown:?}"
        );
        state.brake = pause(Grade::Person, "person", crate::orchcli::PAUSE_REASON);
        assert!(titles(&view(&state)).contains(&"paused by person".to_string()));
        let paused = |s: &State| view(s).worker_rows(&[]).iter().filter(|r| r.text == "◇ queue paused").count();
        assert_eq!(paused(&state), 1, "the person's own pause");
        state.brake = pause(Grade::Plan, "llm", haetty_orch::model::STOP_REASON);
        assert_eq!(paused(&state), 1, "a stop, whoever made it");
        state.brake = pause(Grade::Plan, "llm", "main is red");
        assert_eq!(view(&state).worker_rows(&[]).len(), 1, "a plan's own pause is not for the person");
        assert_eq!(titles(&view(&state)).len(), 1);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_task_line_takes_a_word_only_when_the_tab_cannot_know_it() {
        let (d, mut state) = queue("words", &["a", "b"]);
        running(&mut state, 0, "t1", Status::Stopped(Stop::GaveUp));
        running(&mut state, 1, "t2", Status::Waiting(Wait::NeedsReview));
        let v = view(&state);
        assert_eq!(v.word_of(&task("t1", "q1: a")), Some("gave up"));
        assert_eq!(v.word_of(&task("t2", "q2: b")), None);
        assert_eq!(v.word_of(&task("t1", "another task with that number")), None);
        assert_eq!(v.word_of(&task("t1", "q10: a")), None);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn fleet_counts_an_item_once_and_not_by_a_word_its_tab_no_longer_has() {
        let (d, mut state) = queue("fleet", &["new", "review", "blocked", "moved on"]);
        running(&mut state, 1, "t2", Status::Waiting(Wait::NeedsReview));
        running(&mut state, 2, "t3", Status::Waiting(Wait::Blocked));
        running(&mut state, 3, "t4", Status::Waiting(Wait::Blocked));
        state.brake = Some(Brake { grade: Grade::Person, by: "person".into(), reason: "lunch".into(), at_ms: 9 });
        let tasks = [task("t2", "q2: review"), task("t3", "q3: blocked"), task("t4", "q4: moved on")];
        let mut rows = vec![row("t2", S::NeedsReview), row("t3", S::Blocked), row("t4", S::Running), row("", S::Asks)];
        view(&state).fleet_rows(&mut rows, &tasks);
        assert_eq!(rows.len(), 6, "only the item without a task and the pause are new");
        let waits: Vec<&str> = rows.iter().filter(|r| r.waiting()).map(|r| r.queue.as_str()).collect();
        assert_eq!(waits.len(), 5, "{waits:?}");
        let glyphs: Vec<&str> = rows.iter().map(Row::glyph).collect();
        assert_eq!(glyphs, ["?", "◇", "◇", "◇", "◇", "…"], "every counted row that does not ask has one mark");
        assert_eq!(rows.iter().find(|r| r.task == "t3").unwrap().queue, "blocked");
        assert!(!rows.iter().find(|r| r.task == "t4").unwrap().waiting(), "it runs again");
        assert!(rows.iter().take(5).all(Row::waiting), "waiting rows come first");
        let ids: std::collections::HashSet<String> =
            rows.iter().filter(|r| r.session.is_empty()).map(Row::id).collect();
        assert_eq!(ids.len(), 2, "{ids:?}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn every_decision_has_words() {
        for s in Status::ALL.into_iter().filter(|s| decide::action_for(*s).is_some()) {
            assert_ne!(words(s.word()), "waits for you", "{}", s.word());
        }
    }
}
