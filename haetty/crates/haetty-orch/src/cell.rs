use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::events;
use crate::model::{Actor, Ms, Op, State};
use crate::queue;
use crate::store;

pub const EVENTS: &str = "events.log";
pub const RUNNER: &str = "runner";
pub const COMPACT_AFTER: usize = 1000;
pub const LOCK_TRIES: u32 = 300;
pub const LOCK_PAUSE: Duration = Duration::from_millis(50);
pub const RUNNER_TRIES: u32 = 5;

pub struct Cell {
    dir: PathBuf,
}

pub struct Snapshot {
    pub state: State,
    pub notes: Vec<String>,
}

impl Cell {
    pub fn open(dir: &Path) -> Result<Cell, String> {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Cell { dir: dir.to_path_buf() })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn lock(&self, now: Ms) -> Result<store::Lock, String> {
        let mut last = String::new();
        for _ in 0..LOCK_TRIES {
            match store::lock(&self.dir, now) {
                Ok(l) => return Ok(l),
                Err(e) => last = e,
            }
            std::thread::sleep(LOCK_PAUSE);
        }
        Err(format!("the queue is locked: {last}"))
    }

    fn load(&self) -> Result<(State, usize, Vec<String>, bool), String> {
        let store::Loaded { mut state, ops, mut notes, current } = store::read(&self.dir)?;
        let pending = ops.len();
        notes.extend(queue::replay(&mut state, &ops));
        Ok((state, pending, notes, current))
    }

    pub fn read(&self, now: Ms) -> Result<Snapshot, String> {
        let _lock = self.lock(now)?;
        let (state, _, notes, _) = self.load()?;
        Ok(Snapshot { state, notes })
    }

    pub fn write(
        &self,
        actor: &Actor,
        now: Ms,
        make: impl FnOnce(&State) -> Result<Vec<Op>, String>,
    ) -> Result<State, String> {
        let _lock = self.lock(now)?;
        let (state, mut pending, notes, current) = self.load()?;
        if let Some(note) = notes.iter().find(|n| n.contains(store::READ_STOPPED)) {
            return Err(format!("{note}; nothing is written to the queue until that line is repaired or removed"));
        }
        let ops = make(&state)?;
        let upgrade = (!current && !ops.is_empty()).then(|| state.clone());
        let mut after = state;
        let mut checked = Vec::with_capacity(ops.len());
        for op in &ops {
            queue::check(actor, &after, op)?;
            let before = after.clone();
            queue::apply(&mut after, op)?;
            let lines: Vec<String> = events::of(&before, op, &after).iter().map(events::line).collect();
            checked.push((after.seq, lines));
        }
        if let Some(before) = &upgrade {
            store::compact(&self.dir, before)?;
            pending = 0;
        }
        let mut lines = Vec::new();
        for (op, (seq, events)) in ops.iter().zip(checked) {
            if let Err(e) = store::append(&self.dir, seq, op) {
                if !lines.is_empty() {
                    let _ = append_events(&self.dir.join(EVENTS), now, &lines);
                }
                return Err(e);
            }
            lines.extend(events);
            pending += 1;
        }
        if pending > COMPACT_AFTER {
            store::compact(&self.dir, &after)?;
        }
        if !lines.is_empty() {
            append_events(&self.dir.join(EVENTS), now, &lines)?;
        }
        Ok(after)
    }

    pub fn runner_lock(&self, now: Ms) -> Result<store::Lock, String> {
        let dir = self.dir.join(RUNNER);
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut last = String::new();
        for _ in 0..RUNNER_TRIES {
            match store::lock(&dir, now) {
                Ok(l) => return Ok(l),
                Err(e) => last = e,
            }
            std::thread::sleep(LOCK_PAUSE);
        }
        Err(format!("a runner runs: {last}"))
    }

    pub fn runner(&self) -> Option<Option<u32>> {
        store::held(&self.dir.join(RUNNER))
    }
}

fn last_seq(path: &Path) -> u64 {
    let Ok(mut f) = fs::File::open(path) else { return 0 };
    let len = f.metadata().map_or(0, |m| m.len());
    let start = len.saturating_sub(4096);
    if f.seek(SeekFrom::Start(start)).is_err() {
        return 0;
    }
    let mut tail = String::new();
    if f.read_to_string(&mut tail).is_err() {
        return 0;
    }
    tail.lines().rev().filter_map(|l| l.split('\t').next().and_then(|s| s.parse::<u64>().ok())).next().unwrap_or(0)
}

fn ends_a_line(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else { return true };
    let len = f.metadata().map_or(0, |m| m.len());
    if len == 0 {
        return true;
    }
    let mut last = [0u8; 1];
    match f.seek(SeekFrom::Start(len - 1)).and_then(|_| f.read_exact(&mut last)) {
        Ok(()) => last[0] == b'\n',
        Err(_) => true,
    }
}

fn append_events(path: &Path, now: Ms, lines: &[String]) -> Result<(), String> {
    let mut seq = last_seq(path);
    let mut text = String::new();
    for l in lines {
        seq += 1;
        text.push_str(&format!("{seq}\t{now}\t{l}\n"));
    }
    if !ends_a_line(path) {
        text.insert(0, '\n');
    }
    let mut f =
        OpenOptions::new().create(true).append(true).open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Grade, ItemId, Spec, Status};

    fn add(title: &str) -> impl FnOnce(&State) -> Result<Vec<Op>, String> + '_ {
        move |s: &State| {
            Ok(vec![Op::Add {
                id: ItemId(s.next_id + 1),
                spec: Spec::new(title),
                by: "person".to_string(),
                grade: Grade::Person,
                at_ms: 10,
            }])
        }
    }

    #[test]
    fn a_write_is_checked_journaled_and_read_back_with_its_events() {
        let d = haetty_testkit::run_dir("orch-cell-write");
        let c = Cell::open(&d.join("orch")).unwrap();
        c.write(&Actor::person(), 10, add("one")).unwrap();
        c.write(&Actor::person(), 11, add("two")).unwrap();
        let r = c.read(12).unwrap();
        assert_eq!(r.state.items.len(), 2);
        assert_eq!(r.state.items[1].status, Status::Ready);
        let log = fs::read_to_string(d.join("orch").join(EVENTS)).unwrap();
        let seqs: Vec<u64> = log.lines().map(|l| l.split('\t').next().unwrap().parse().unwrap()).collect();
        assert!(!seqs.is_empty());
        assert_eq!(seqs, (1..=seqs.len() as u64).collect::<Vec<_>>());
        assert!(log.lines().all(|l| !l.contains("one") && !l.contains("two")));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_refused_op_writes_nothing() {
        let d = haetty_testkit::run_dir("orch-cell-refused");
        let c = Cell::open(&d.join("orch")).unwrap();
        let observer = Actor::Client { grade: Grade::Observe, name: "x".to_string() };
        assert!(c.write(&observer, 10, add("one")).is_err());
        assert!(c.read(11).unwrap().state.items.is_empty());
        assert!(!d.join("orch").join(EVENTS).exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_second_runner_lock_is_refused_while_the_first_is_held() {
        let d = haetty_testkit::run_dir("orch-cell-runner");
        let c = Cell::open(&d.join("orch")).unwrap();
        let first = c.runner_lock(1).unwrap();
        assert!(c.runner_lock(2).unwrap_err().starts_with("a runner runs"));
        drop(first);
        assert!(c.runner_lock(3).is_ok());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_line_in_the_middle_of_the_journal_refuses_every_write_and_writes_nothing() {
        let d = haetty_testkit::run_dir("orch-cell-damaged");
        let dir = d.join("orch");
        let c = Cell::open(&dir).unwrap();
        c.write(&Actor::person(), 10, add("one")).unwrap();
        c.write(&Actor::person(), 11, add("two")).unwrap();
        let path = dir.join(store::JOURNAL);
        let text = fs::read_to_string(&path).unwrap();
        let mut lines: Vec<&str> = text.lines().collect();
        lines.insert(1, "{\"not\":\"an op\"}");
        let damaged = lines.join("\n") + "\n";
        fs::write(&path, &damaged).unwrap();
        let r = c.read(12).unwrap();
        assert_eq!(r.state.items.len(), 1);
        assert!(r.notes.iter().any(|n| n.contains(store::READ_STOPPED)), "{:?}", r.notes);
        let err = c.write(&Actor::person(), 13, add("three")).unwrap_err();
        assert!(err.contains("line 2 is damaged") && err.contains("nothing is written"), "{err}");
        assert_eq!(fs::read_to_string(&path).unwrap(), damaged, "the journal is left as it was");
        assert!(c.write(&Actor::Runner, 14, |_| Ok(Vec::new())).is_err());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_batch_with_a_refused_op_journals_none_of_its_ops() {
        let d = haetty_testkit::run_dir("orch-cell-batch");
        let dir = d.join("orch");
        let c = Cell::open(&dir).unwrap();
        c.write(&Actor::person(), 10, add("one")).unwrap();
        let journal = fs::read_to_string(dir.join(store::JOURNAL)).unwrap();
        let events = fs::read_to_string(dir.join(EVENTS)).unwrap();
        let err = c
            .write(&Actor::person(), 11, |s| {
                let next = ItemId(s.next_id + 1);
                Ok(vec![
                    Op::Add { id: next, spec: Spec::new("two"), by: "person".into(), grade: Grade::Person, at_ms: 11 },
                    Op::Approve { id: ItemId(1), seen: Some(1), at_ms: 11 },
                ])
            })
            .unwrap_err();
        assert_eq!(err, "q1 is already approved");
        assert_eq!(fs::read_to_string(dir.join(store::JOURNAL)).unwrap(), journal);
        assert_eq!(fs::read_to_string(dir.join(EVENTS)).unwrap(), events);
        assert_eq!(c.read(12).unwrap().state.items.len(), 1);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn an_events_log_with_a_torn_last_line_gets_the_next_lines_on_lines_of_their_own() {
        let d = haetty_testkit::run_dir("orch-cell-torn-events");
        let dir = d.join("orch");
        let c = Cell::open(&dir).unwrap();
        c.write(&Actor::person(), 10, add("one")).unwrap();
        let path = dir.join(EVENTS);
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"99\t10\torch_ad").unwrap();
        drop(f);
        c.write(&Actor::person(), 11, add("two")).unwrap();
        let log = fs::read_to_string(&path).unwrap();
        assert!(log.lines().any(|l| l == "99\t10\torch_ad"), "{log}");
        let after: Vec<&str> = log.lines().skip_while(|l| *l != "99\t10\torch_ad").skip(1).collect();
        assert!(!after.is_empty() && after.iter().all(|l| l.starts_with("100\t11\t")), "{log}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_runner_probe_sees_a_held_runner_lock_and_its_pid() {
        let d = haetty_testkit::run_dir("orch-cell-probe");
        let c = Cell::open(&d.join("orch")).unwrap();
        assert_eq!(c.runner(), None);
        let l = c.runner_lock(1).unwrap();
        assert_eq!(c.runner(), Some(Some(std::process::id())));
        drop(l);
        assert_eq!(c.runner(), None);
        haetty_testkit::remove_dir_all(&d);
    }

    fn snapshot_format(dir: &Path) -> Option<f64> {
        let text = fs::read_to_string(dir.join(store::SNAPSHOT)).ok()?;
        haetty_json::Json::parse(&text).ok()?.get("format").and_then(haetty_json::Json::num)
    }

    #[test]
    fn the_first_write_leaves_a_snapshot_in_this_builds_format_and_journals_its_ops() {
        let d = haetty_testkit::run_dir("orch-cell-first-snapshot");
        let dir = d.join("orch");
        let c = Cell::open(&dir).unwrap();
        assert!(c.write(&Actor::Runner, 9, |_| Ok(Vec::new())).is_ok());
        assert_eq!(snapshot_format(&dir), None, "a write of nothing writes no snapshot");
        c.write(&Actor::person(), 10, add("one")).unwrap();
        assert_eq!(snapshot_format(&dir), Some(store::FORMAT as f64));
        assert_eq!(fs::read_to_string(dir.join(store::JOURNAL)).unwrap().lines().count(), 1);
        c.write(&Actor::person(), 11, add("two")).unwrap();
        assert_eq!(fs::read_to_string(dir.join(store::JOURNAL)).unwrap().lines().count(), 2);
        assert_eq!(c.read(12).unwrap().state.items.len(), 2);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_snapshot_an_older_build_wrote_is_rewritten_before_a_write_so_that_build_cannot_drop_the_versions() {
        let d = haetty_testkit::run_dir("orch-cell-old-snapshot");
        let dir = d.join("orch");
        let c = Cell::open(&dir).unwrap();
        let mut old = State::default();
        let first = add("one")(&old).unwrap();
        for op in &first {
            queue::apply(&mut old, op).unwrap();
        }
        let mut j = store::encode_state(&old);
        j.set("format", haetty_json::Json::Num(1.0));
        if let Some(haetty_json::Json::Arr(items)) = j.get("items").cloned() {
            let stripped = items
                .into_iter()
                .map(|mut i| {
                    if let haetty_json::Json::Obj(m) = &mut i {
                        m.retain(|(k, _)| k != "version");
                    }
                    i
                })
                .collect();
            j.set("items", haetty_json::Json::Arr(stripped));
        }
        let written = j.to_string();
        assert!(!written.contains("version"));
        fs::write(dir.join(store::SNAPSHOT), &written).unwrap();
        let observer = Actor::Client { grade: Grade::Observe, name: "x".to_string() };
        assert!(c.write(&observer, 10, add("two")).is_err());
        assert_eq!(fs::read_to_string(dir.join(store::SNAPSHOT)).unwrap(), written, "a refused write rewrites nothing");
        let edit = |s: &State| {
            let mut spec = s.items[0].spec.clone();
            spec.priority = 3;
            Ok(vec![Op::Edit { id: ItemId(1), spec, at_ms: 11 }])
        };
        c.write(&Actor::person(), 11, edit).unwrap();
        assert_eq!(snapshot_format(&dir), Some(store::FORMAT as f64));
        let snapshot = fs::read_to_string(dir.join(store::SNAPSHOT)).unwrap();
        assert!(snapshot.contains("\"version\":1"), "{snapshot}");
        assert_eq!(fs::read_to_string(dir.join(store::JOURNAL)).unwrap().lines().count(), 1);
        let r = c.read(12).unwrap();
        assert_eq!(r.state.items[0].version, 2);
        assert_eq!(r.state.items[0].spec.priority, 3);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn many_writes_compact_the_journal_and_lose_nothing() {
        let d = haetty_testkit::run_dir("orch-cell-compact");
        let c = Cell::open(&d.join("orch")).unwrap();
        for i in 0..(COMPACT_AFTER + 5) {
            c.write(&Actor::person(), i as Ms, add("x")).unwrap();
        }
        let r = c.read(0).unwrap();
        assert_eq!(r.state.items.len(), COMPACT_AFTER + 5);
        let journal = fs::read_to_string(d.join("orch").join(store::JOURNAL)).unwrap_or_default();
        assert!(journal.lines().count() < COMPACT_AFTER);
        haetty_testkit::remove_dir_all(&d);
    }
}
