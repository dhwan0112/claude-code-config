use crate::model::{Limits, Ms, Op, Seen, State};
use crate::{pick, queue, reconcile, slots};

pub fn step(state: &State, limits: &Limits, seen: &[Seen], alive: &dyn Fn(u32) -> bool, now: Ms) -> Vec<Op> {
    let mut scratch = state.clone();
    let mut ops = Vec::new();
    for op in reconcile::observe(&scratch, seen, limits, now) {
        if queue::apply(&mut scratch, &op).is_ok() {
            ops.push(op);
        }
    }
    for op in slots::reclaim(&scratch, alive, now) {
        if queue::apply(&mut scratch, &op).is_ok() {
            ops.push(op);
        }
    }
    for start in pick::next(&scratch, limits, now).starts {
        let op = Op::Starting { id: start.id, token: start.token, host: start.host, at_ms: now };
        if queue::apply(&mut scratch, &op).is_err() {
            break;
        }
        ops.push(op);
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        Accept, Actor, Base, Grade, Host, ItemId, Need, Spec, StartMode, Status, Stop, Wait, Word, Worker, HOUR_MS,
    };
    use crate::{decide, events, store};
    use std::collections::{BTreeMap, BTreeSet};

    const T0: Ms = 100 * HOUR_MS;

    fn limits() -> Limits {
        Limits {
            active: 2,
            open: 4,
            per_hour: 12,
            resources: vec![("heavy".to_string(), 2)],
            hosts: Vec::new(),
            start_grace_ms: 60_000,
            max_attempts: 3,
        }
    }

    fn send(state: &mut State, actor: &Actor, op: &Op) {
        queue::check(actor, state, op).unwrap_or_else(|e| panic!("{} refused: {e}", op.kind()));
        queue::apply(state, op).unwrap_or_else(|e| panic!("{} not applied: {e}", op.kind()));
    }

    fn add(state: &mut State, spec: Spec) -> ItemId {
        let id = ItemId(state.next_id + 1);
        let op = Op::Add { id, spec, by: "person".to_string(), grade: Grade::Person, at_ms: T0 };
        send(state, &Actor::person(), &op);
        id
    }

    fn needing(title: &str, units: u32) -> Spec {
        let mut spec = Spec::new(title);
        spec.needs = vec![Need { resource: "heavy".to_string(), units }];
        spec
    }

    fn nobody_dies(_pid: u32) -> bool {
        true
    }

    fn run_step(state: &mut State, limits: &Limits, seen: &[Seen], alive: &dyn Fn(u32) -> bool, now: Ms) -> Vec<Op> {
        let ops = step(state, limits, seen, alive, now);
        for op in &ops {
            send(state, &Actor::Runner, op);
        }
        ops
    }

    fn launch(state: &mut State, now: Ms) -> Vec<ItemId> {
        let ops = run_step(state, &limits(), &[], &nobody_dies, now);
        let mut ids = Vec::new();
        for op in ops {
            if let Op::Starting { id, token, .. } = op {
                let started = Op::Started {
                    id,
                    token,
                    task: format!("t{}", id.0),
                    branch: format!("haetty/t{}", id.0),
                    at_ms: now,
                };
                send(state, &Actor::Runner, &started);
                ids.push(id);
            }
        }
        ids
    }

    fn alive(id: ItemId, word: Word) -> Seen {
        Seen { id, worker: Worker::Alive { word, turns: 1 } }
    }

    fn status(state: &State, id: ItemId) -> Status {
        state.item(id).map(|i| i.status).unwrap_or_else(|| panic!("{id} missing"))
    }

    fn kinds(ops: &[Op]) -> Vec<&'static str> {
        ops.iter().map(Op::kind).collect()
    }

    fn starting(id: ItemId, token: u64, at_ms: Ms) -> Op {
        Op::Starting { id, token, host: "local".to_string(), at_ms }
    }

    #[test]
    fn a_step_applies_cleanly_through_the_queue_and_leaves_its_input_alone() {
        let mut state = State::default();
        let one = add(&mut state, Spec::new("one"));
        let two = add(&mut state, Spec::new("two"));
        let three = add(&mut state, Spec::new("three"));
        let before = state.clone();
        let ops = step(&state, &limits(), &[], &nobody_dies, T0 + 10);
        assert_eq!(state, before);
        assert_eq!(ops, vec![starting(one, 1, T0 + 10), starting(two, 2, T0 + 10)]);
        let mut scratch = state.clone();
        for op in &ops {
            send(&mut scratch, &Actor::Runner, op);
        }
        assert_eq!((status(&scratch, one), status(&scratch, two)), (Status::Starting, Status::Starting));
        assert_eq!(status(&scratch, three), Status::Ready);
        assert_eq!((scratch.next_token, scratch.seq), (2, state.seq + 2));
        assert_eq!(scratch.starts_ms, vec![T0 + 10, T0 + 10]);
    }

    #[test]
    fn a_step_gives_observations_then_reclaimed_leases_then_starts() {
        let mut state = State::default();
        let one = add(&mut state, Spec::new("one"));
        let two = add(&mut state, Spec::new("two"));
        let three = add(&mut state, Spec::new("three"));
        assert_eq!(launch(&mut state, T0 + 10), vec![one, two]);
        for pid in [700, 800] {
            let take = slots::take(&state, &limits(), "heavy", 1, None, pid, T0 + 20).unwrap();
            send(&mut state, &Actor::person(), &take);
        }
        let seen = [alive(two, Word::Asks), alive(one, Word::Background)];
        let ops = step(&state, &limits(), &seen, &|pid| pid != 700 && pid != 800, T0 + 30);
        assert_eq!(
            ops,
            vec![
                Op::Observed { id: one, status: Status::Background, at_ms: T0 + 30 },
                Op::Observed { id: two, status: Status::Waiting(Wait::Asks), at_ms: T0 + 30 },
                Op::Give { lease: 1, at_ms: T0 + 30 },
                Op::Give { lease: 2, at_ms: T0 + 30 },
                starting(three, 3, T0 + 30),
            ]
        );
    }

    #[test]
    fn a_reclaimed_lease_frees_its_resource_for_a_start_in_the_same_step() {
        let mut state = State::default();
        let big = add(&mut state, needing("big", 2));
        let take = slots::take(&state, &limits(), "heavy", 1, None, 4242, T0).unwrap();
        send(&mut state, &Actor::person(), &take);
        assert!(step(&state, &limits(), &[], &nobody_dies, T0 + 5).is_empty());
        let ops = step(&state, &limits(), &[], &|pid| pid != 4242, T0 + 5);
        assert_eq!(ops, vec![Op::Give { lease: 1, at_ms: T0 + 5 }, starting(big, 1, T0 + 5)]);
        let mut scratch = state.clone();
        for op in &ops {
            send(&mut scratch, &Actor::Runner, op);
        }
        assert!(scratch.leases.is_empty());
        assert_eq!(scratch.used("heavy"), 2);
    }

    #[test]
    fn a_background_observation_frees_an_active_slot_for_a_ready_item_in_the_same_step() {
        let mut state = State::default();
        let one = add(&mut state, Spec::new("one"));
        let two = add(&mut state, Spec::new("two"));
        let three = add(&mut state, Spec::new("three"));
        assert_eq!(launch(&mut state, T0 + 10), vec![one, two]);
        let busy = [alive(one, Word::Running), alive(two, Word::Running)];
        assert_eq!(kinds(&run_step(&mut state, &limits(), &busy, &nobody_dies, T0 + 20)), vec!["observed", "observed"]);
        assert_eq!(state.active(None), 2);
        let quiet = [alive(one, Word::Running), alive(two, Word::Background)];
        let ops = step(&state, &limits(), &quiet, &nobody_dies, T0 + 30);
        assert_eq!(
            ops,
            vec![Op::Observed { id: two, status: Status::Background, at_ms: T0 + 30 }, starting(three, 3, T0 + 30)]
        );
    }

    #[test]
    fn a_brake_lets_observations_and_reclaims_through_but_starts_nothing() {
        let mut state = State::default();
        let one = add(&mut state, Spec::new("one"));
        let two = add(&mut state, Spec::new("two"));
        let three = add(&mut state, Spec::new("three"));
        assert_eq!(launch(&mut state, T0 + 10), vec![one, two]);
        let pause =
            Op::Pause { grade: Grade::Person, by: "person".to_string(), reason: "lunch".to_string(), at_ms: T0 + 15 };
        send(&mut state, &Actor::person(), &pause);
        let take = slots::take(&state, &limits(), "heavy", 1, Some(one), 99, T0 + 15).unwrap();
        send(&mut state, &Actor::person(), &take);
        let seen = [alive(one, Word::Background), alive(two, Word::Running)];
        let ops = step(&state, &limits(), &seen, &|pid| pid != 99, T0 + 20);
        assert_eq!(
            ops,
            vec![
                Op::Observed { id: one, status: Status::Background, at_ms: T0 + 20 },
                Op::Observed { id: two, status: Status::Running, at_ms: T0 + 20 },
                Op::Give { lease: 1, at_ms: T0 + 20 },
            ]
        );
        for op in &ops {
            send(&mut state, &Actor::Runner, op);
        }
        assert_eq!(status(&state, three), Status::Ready);
        send(&mut state, &Actor::person(), &Op::Resume { grade: Grade::Person, at_ms: T0 + 25 });
        assert_eq!(step(&state, &limits(), &seen, &nobody_dies, T0 + 30), vec![starting(three, 3, T0 + 30)]);
    }

    #[test]
    fn a_verified_item_releases_its_dependent_which_starts_in_the_same_step() {
        let mut state = State::default();
        let one = add(&mut state, Spec::new("one"));
        let mut spec = Spec::new("two");
        spec.after = vec![one];
        spec.base = Base::After(one);
        let two = add(&mut state, spec);
        assert_eq!(launch(&mut state, T0 + 10), vec![one]);
        assert_eq!(status(&state, two), Status::Pending);
        let ops = step(&state, &limits(), &[alive(one, Word::Verified)], &nobody_dies, T0 + 20);
        assert_eq!(
            ops,
            vec![Op::Observed { id: one, status: Status::Done, at_ms: T0 + 20 }, starting(two, 2, T0 + 20)]
        );
        let mut scratch = state.clone();
        for op in &ops {
            send(&mut scratch, &Actor::Runner, op);
        }
        assert_eq!(status(&scratch, two), Status::Starting);
    }

    #[test]
    fn a_lost_worker_restored_by_the_person_and_verified_becomes_done() {
        let mut state = State::default();
        let one = add(&mut state, Spec::new("one"));
        assert_eq!(launch(&mut state, T0 + 10), vec![one]);
        run_step(&mut state, &limits(), &[Seen { id: one, worker: Worker::Gone }], &nobody_dies, T0 + 20);
        assert_eq!(status(&state, one), Status::Stopped(Stop::Lost));
        let ops = run_step(&mut state, &limits(), &[alive(one, Word::Verified)], &nobody_dies, T0 + 30);
        assert_eq!(ops, vec![Op::Observed { id: one, status: Status::Done, at_ms: T0 + 30 }]);
        assert_eq!(status(&state, one), Status::Done);
    }

    #[test]
    fn a_repeated_step_with_the_same_observations_changes_nothing() {
        let mut state = State::default();
        let one = add(&mut state, Spec::new("one"));
        let two = add(&mut state, Spec::new("two"));
        let three = add(&mut state, Spec::new("three"));
        launch(&mut state, T0 + 10);
        let seen = [alive(one, Word::Blocked), alive(two, Word::Running)];
        let ops = run_step(&mut state, &limits(), &seen, &nobody_dies, T0 + 20);
        assert_eq!(kinds(&ops), vec!["observed", "observed", "starting"]);
        assert_eq!(ops.last().and_then(Op::item), Some(three));
        assert!(step(&state, &limits(), &seen, &nobody_dies, T0 + 30).is_empty());
    }

    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % n
        }

        fn chance(&mut self, percent: u64) -> bool {
            self.below(100) < percent
        }

        fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
            if from.is_empty() {
                return None;
            }
            let n = u64::try_from(from.len()).unwrap();
            from.get(usize::try_from(self.below(n)).unwrap()).copied()
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Life {
        Alive(Word, u32),
        Gone,
    }

    #[derive(Default)]
    struct Counts {
        starts: u32,
        recoveries: u32,
        decisions: u32,
        done: u32,
    }

    struct Run {
        rng: Rng,
        limits: Limits,
        state: State,
        journal: Vec<Op>,
        workers: BTreeMap<ItemId, Life>,
        pids: BTreeMap<u32, bool>,
        now: Ms,
        next_pid: u32,
        counts: Counts,
    }

    fn started(status: Status) -> bool {
        !matches!(status, Status::Pending | Status::Ready) && !status.is_final()
    }

    fn unchanged_worker(status: Status) -> Worker {
        let word = match status {
            Status::Running => Word::Running,
            Status::Background => Word::Background,
            Status::Waiting(Wait::Asks) => Word::Asks,
            Status::Waiting(Wait::Held) => Word::Held,
            Status::Waiting(Wait::Blocked) => Word::Blocked,
            Status::Waiting(Wait::NeedsReview) => Word::NeedsReview,
            Status::Waiting(Wait::NoReport) => return Worker::Alive { word: Word::NoReport, turns: 3 },
            Status::Waiting(Wait::NoTurnYet) => return Worker::Alive { word: Word::NoReport, turns: 0 },
            Status::Stopped(Stop::Lost) => return Worker::Gone,
            _ => return Worker::NoRecord,
        };
        Worker::Alive { word, turns: 2 }
    }

    impl Run {
        fn new(seed: u64) -> Run {
            let limits = Limits {
                active: 2,
                open: 4,
                per_hour: 6,
                resources: vec![("heavy".to_string(), 2)],
                hosts: vec![("gpu1".to_string(), 1)],
                start_grace_ms: 120_000,
                max_attempts: 3,
            };
            Run {
                rng: Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).wrapping_add(17)),
                limits,
                state: State::default(),
                journal: Vec::new(),
                workers: BTreeMap::new(),
                pids: BTreeMap::new(),
                now: T0,
                next_pid: 1000,
                counts: Counts::default(),
            }
        }

        fn send(&mut self, actor: &Actor, op: Op) {
            queue::check(actor, &self.state, &op).unwrap_or_else(|e| panic!("{} refused: {e}", op.kind()));
            let before = self.state.clone();
            queue::apply(&mut self.state, &op).unwrap_or_else(|e| panic!("{} not applied: {e}", op.kind()));
            let moved =
                self.state.items.iter().filter(|i| before.item(i.id).is_some_and(|b| b.status != i.status)).count();
            let events = events::of(&before, &op, &self.state);
            assert_eq!(events.iter().filter(|e| e.kind == "orch_status").count(), moved);
            self.journal.push(op);
        }

        fn try_send(&mut self, op: Op) {
            if queue::check(&Actor::person(), &self.state, &op).is_ok() {
                self.send(&Actor::person(), op);
            }
        }

        fn ids(&self, f: impl Fn(Status) -> bool) -> Vec<ItemId> {
            self.state.items.iter().filter(|i| f(i.status)).map(|i| i.id).collect()
        }

        fn seen(&self) -> Vec<Seen> {
            self.state
                .items
                .iter()
                .filter(|i| started(i.status))
                .map(|i| Seen {
                    id: i.id,
                    worker: match self.workers.get(&i.id) {
                        None => Worker::NoRecord,
                        Some(Life::Gone) => Worker::Gone,
                        Some(Life::Alive(word, turns)) => Worker::Alive { word: *word, turns: *turns },
                    },
                })
                .collect()
        }

        fn alive_pid(&self, pid: u32) -> bool {
            self.pids.get(&pid).copied().unwrap_or(false)
        }

        fn add(&mut self) {
            let n = self.state.next_id + 1;
            let mut spec = Spec::new(&format!("item {n}"));
            let existing = self.ids(|_| true);
            for _ in 0..self.rng.below(3) {
                if let Some(dep) = self.rng.pick(&existing) {
                    if !spec.after.contains(&dep) {
                        spec.after.push(dep);
                    }
                }
            }
            if let Some(&first) = spec.after.first() {
                if self.rng.chance(40) {
                    spec.base = Base::After(first);
                }
            }
            if self.rng.chance(30) {
                spec.needs.push(Need { resource: "heavy".to_string(), units: 1 + u32::from(self.rng.chance(30)) });
            }
            if self.rng.chance(25) {
                spec.host = Host::Named("gpu1".to_string());
            }
            spec.priority = i32::try_from(self.rng.below(3)).unwrap() - 1;
            if self.rng.chance(30) {
                spec.accept = Accept::Review;
            }
            if self.rng.chance(15) {
                spec.start = StartMode::Held;
            }
            let op = Op::Add { id: ItemId(n), spec, by: "person".to_string(), grade: Grade::Person, at_ms: self.now };
            self.send(&Actor::person(), op);
        }

        fn person_acts(&mut self) {
            let now = self.now;
            match self.rng.below(10) {
                0..=2 => self.add(),
                3 => {
                    let open = self.ids(|s| !s.is_final());
                    if let Some(id) = self.rng.pick(&open) {
                        self.try_send(Op::Cancel { id, at_ms: now });
                    }
                }
                4 => {
                    let theirs = self.ids(Status::for_person);
                    if let Some(id) = self.rng.pick(&theirs) {
                        self.try_send(Op::Accept { id, at_ms: now });
                    }
                }
                5 => {
                    let stopped = self.ids(|s| matches!(s, Status::Stopped(_)));
                    if let Some(id) = self.rng.pick(&stopped) {
                        if !matches!(self.workers.get(&id), Some(Life::Alive(..))) {
                            self.workers.remove(&id);
                            self.try_send(Op::Requeue { id, max_attempts: u32::MAX, at_ms: now });
                        }
                    }
                }
                6 => {
                    if self.state.brake.is_some() {
                        self.try_send(Op::Resume { grade: Grade::Person, at_ms: now });
                    } else if self.rng.chance(30) {
                        let by = "person".to_string();
                        self.try_send(Op::Pause { grade: Grade::Person, by, reason: "look".to_string(), at_ms: now });
                    }
                }
                7 => {
                    let pid = self.next_pid;
                    self.next_pid += 1;
                    let open = self.ids(Status::holds_open);
                    let item = self.rng.pick(&open);
                    if let Ok(op) = slots::take(&self.state, &self.limits, "heavy", 1, item, pid, now) {
                        self.pids.insert(pid, true);
                        self.send(&Actor::person(), op);
                    }
                }
                8 => {
                    let live: Vec<u32> = self.pids.iter().filter(|(_, a)| **a).map(|(p, _)| *p).collect();
                    if let Some(pid) = self.rng.pick(&live) {
                        self.pids.insert(pid, false);
                    }
                }
                _ => {}
            }
        }

        fn workers_move(&mut self) {
            let ids: Vec<ItemId> = self.workers.keys().copied().collect();
            for id in ids {
                let Some(life) = self.workers.get(&id).copied() else { continue };
                let next = match life {
                    Life::Alive(..) if self.rng.chance(6) => Life::Gone,
                    Life::Alive(word, turns) if self.rng.chance(35) => {
                        let word = self.rng.pick(&Word::ALL).unwrap_or(word);
                        Life::Alive(word, turns + u32::from(self.rng.chance(80)))
                    }
                    Life::Gone if self.rng.chance(5) => {
                        Life::Alive(self.rng.pick(&Word::ALL).unwrap_or(Word::Running), 1)
                    }
                    other => other,
                };
                self.workers.insert(id, next);
            }
        }

        fn check_decisions(&mut self) {
            let consistent: Vec<Seen> = self
                .state
                .items
                .iter()
                .filter(|i| started(i.status) && !(i.status == Status::Starting && i.task.is_some()))
                .map(|i| Seen { id: i.id, worker: unchanged_worker(i.status) })
                .collect();
            let listed = decide::list(&self.state, &self.limits, self.now);
            let ops = step(&self.state, &self.limits, &consistent, &|pid| self.alive_pid(pid), self.now);
            assert!(ops.iter().all(|op| op.kind() != "observed"), "unchanged observations moved an item: {ops:?}");
            let moved: BTreeSet<ItemId> = ops.iter().filter_map(Op::item).collect();
            for d in &listed {
                assert!(d.item.is_none_or(|id| !moved.contains(&id)), "{d:?} is listed but the step moves it");
            }
            let mut after = self.state.clone();
            for op in &ops {
                queue::apply(&mut after, op).unwrap_or_else(|e| panic!("{e}"));
            }
            let later = decide::list(&after, &self.limits, self.now);
            for d in &listed {
                assert!(later.contains(d), "{d:?} left the list after a step: {later:?}");
            }
            self.counts.decisions += u32::try_from(listed.len()).unwrap();
        }

        fn recover(&mut self) {
            self.counts.recoveries += 1;
            let seen = self.seen();
            for op in reconcile::recover(&self.state, &seen, &self.limits, self.now) {
                self.send(&Actor::Runner, op);
            }
        }

        fn launch(&mut self, id: ItemId, token: u64) -> bool {
            assert!(!matches!(self.workers.get(&id), Some(Life::Alive(..))), "{id} would get a second worker");
            self.counts.starts += 1;
            let held = self.state.item(id).is_some_and(|i| i.spec.start == StartMode::Held);
            let at_ms = self.now;
            match self.rng.below(20) {
                0 => {
                    self.recover();
                    false
                }
                1 => {
                    self.workers.insert(id, Life::Alive(Word::NoReport, 0));
                    self.recover();
                    false
                }
                2 => {
                    let why = "no worktree".to_string();
                    self.send(&Actor::Runner, Op::StartRefused { id, token, why, at_ms });
                    true
                }
                _ => {
                    let word = if held { Word::Held } else { Word::Running };
                    self.workers.insert(id, Life::Alive(word, 0));
                    let task = format!("t{}", self.counts.starts);
                    let branch = format!("haetty/{task}");
                    self.send(&Actor::Runner, Op::Started { id, token, task, branch, at_ms });
                    true
                }
            }
        }

        fn runner_ticks(&mut self) {
            let seen = self.seen();
            let ops = step(&self.state, &self.limits, &seen, &|pid| self.alive_pid(pid), self.now);
            let observed = reconcile::observe(&self.state, &seen, &self.limits, self.now);
            let reclaimed = slots::reclaim(&self.state, &|pid| self.alive_pid(pid), self.now);
            assert_eq!(ops.iter().filter(|op| op.kind() == "observed").count(), observed.len());
            assert_eq!(ops.iter().filter(|op| op.kind() == "give").count(), reclaimed.len());
            let mut scratch = self.state.clone();
            for op in ops.iter().filter(|op| op.kind() != "starting") {
                queue::apply(&mut scratch, op).unwrap_or_else(|e| panic!("{e}"));
            }
            let chosen = pick::next(&scratch, &self.limits, self.now).starts.len();
            assert_eq!(ops.iter().filter(|op| op.kind() == "starting").count(), chosen);
            for op in ops {
                let start = match &op {
                    Op::Starting { id, token, .. } => Some((*id, *token)),
                    _ => None,
                };
                self.send(&Actor::Runner, op);
                if let Some((id, token)) = start {
                    if !self.launch(id, token) {
                        return;
                    }
                }
            }
        }

        fn tick(&mut self) {
            self.now += 1 + self.rng.below(15 * 60_000);
            for _ in 0..self.rng.below(3) {
                self.person_acts();
            }
            self.workers_move();
            self.check_decisions();
            self.runner_ticks();
        }
    }

    #[test]
    fn decisions_stay_listed_after_a_step_with_unchanged_observations_and_a_run_replays_to_its_state() {
        let mut totals = Counts::default();
        for seed in 0..40 {
            let mut run = Run::new(seed);
            for _ in 0..150 {
                run.tick();
            }
            let mut replayed = State::default();
            let notes = queue::replay(&mut replayed, &run.journal);
            assert!(notes.is_empty(), "seed {seed}: {notes:?}");
            assert_eq!(replayed, run.state, "seed {seed}");
            assert_eq!(run.state.seq, u64::try_from(run.journal.len()).unwrap());
            for (n, op) in run.journal.iter().enumerate() {
                let seq = u64::try_from(n).unwrap() + 1;
                assert_eq!(store::decode_op(&store::encode_op(seq, op)), Ok((seq, op.clone())));
            }
            assert_eq!(store::decode_state(&store::encode_state(&run.state)), Ok(run.state.clone()));
            totals.starts += run.counts.starts;
            totals.recoveries += run.counts.recoveries;
            totals.decisions += run.counts.decisions;
            totals.done += u32::try_from(run.state.items.iter().filter(|i| i.status == Status::Done).count()).unwrap();
        }
        assert!(totals.starts > 500, "starts {}", totals.starts);
        assert!(totals.recoveries > 30, "recoveries {}", totals.recoveries);
        assert!(totals.decisions > 1000, "decisions {}", totals.decisions);
        assert!(totals.done > 200, "done {}", totals.done);
    }
}
