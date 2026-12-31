use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use haetty_orch::model::{
    Accept, Actor, Base, Grade, Item, ItemId, Limits, Ms, Need, Op, Seen, Spec, StartMode, State, Status, Stop, Wait,
    Word, Worker, STOP_REASON,
};
use haetty_orch::pick::{self, Why};
use haetty_orch::{decide, events, queue, reconcile, slots, step, store};

use crate::Phase::{Ask, Blocked, Check, Gone, NoReport, Verified, Work};

const TICK: Ms = 1000;
const HEAVY: &str = "heavy";
const LAST_TICK: u64 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Work(u32),
    Check { ticks: u32, dies: bool },
    Ask(u32),
    Held(u32),
    Verified,
    Blocked,
    NoReport,
    Gone,
}

impl Phase {
    fn word(self) -> Option<Word> {
        match self {
            Work(_) => Some(Word::Running),
            Check { .. } => Some(Word::Background),
            Ask(_) => Some(Word::Asks),
            Phase::Held(_) => Some(Word::Held),
            Verified => Some(Word::Verified),
            Blocked => Some(Word::Blocked),
            NoReport => Some(Word::NoReport),
            Gone => None,
        }
    }
}

#[derive(Clone, Debug)]
struct Plan {
    title: &'static str,
    after: Vec<u32>,
    base_after: Option<u32>,
    heavy: u32,
    priority: i32,
    accept: Accept,
    start: StartMode,
    by_person: bool,
    approve_at: Option<u64>,
    attempts: Vec<Option<Vec<Phase>>>,
}

impl Plan {
    fn new(title: &'static str, script: &[Phase]) -> Plan {
        Plan {
            title,
            after: Vec::new(),
            base_after: None,
            heavy: 0,
            priority: 0,
            accept: Accept::Auto,
            start: StartMode::Run,
            by_person: false,
            approve_at: Some(0),
            attempts: vec![Some(script.to_vec())],
        }
    }

    fn after(self, deps: &[u32]) -> Plan {
        Plan { after: deps.to_vec(), ..self }
    }

    fn base_after(self, dep: u32) -> Plan {
        Plan { base_after: Some(dep), ..self }
    }

    fn heavy(self, units: u32) -> Plan {
        Plan { heavy: units, ..self }
    }

    fn priority(self, priority: i32) -> Plan {
        Plan { priority, ..self }
    }

    fn review(self) -> Plan {
        Plan { accept: Accept::Review, ..self }
    }

    fn held(self) -> Plan {
        Plan { start: StartMode::Held, ..self }
    }

    fn by_person(self) -> Plan {
        Plan { by_person: true, ..self }
    }

    fn approved_at(self, tick: Option<u64>) -> Plan {
        Plan { approve_at: tick, ..self }
    }

    fn first_refused(mut self) -> Plan {
        self.attempts.insert(0, None);
        self
    }

    fn first(mut self, script: &[Phase]) -> Plan {
        self.attempts.insert(0, Some(script.to_vec()));
        self
    }

    fn script(&self, earlier_calls: usize) -> Option<Vec<Phase>> {
        let last = self.attempts.len() - 1;
        self.attempts[earlier_calls.min(last)].clone()
    }

    fn spec(&self) -> Spec {
        let mut spec = Spec::new(self.title);
        spec.brief = format!("brief of {}", self.title);
        spec.repo = "repo-sim".to_string();
        spec.after = self.after.iter().map(|&d| ItemId(d)).collect();
        if let Some(dep) = self.base_after {
            spec.base = Base::After(ItemId(dep));
        }
        if self.heavy > 0 {
            spec.needs = vec![Need { resource: HEAVY.to_string(), units: self.heavy }];
        }
        spec.priority = self.priority;
        spec.accept = self.accept;
        spec.start = self.start;
        spec
    }
}

#[derive(Clone, Debug)]
struct FakeWorker {
    id: ItemId,
    token: u64,
    task: String,
    branch: String,
    base: String,
    script: Vec<Phase>,
    at: usize,
    left: u32,
    in_phase: u32,
    alive: bool,
    lease: Option<(u64, u32)>,
}

impl FakeWorker {
    fn phase(&self) -> Phase {
        self.script.get(self.at).copied().unwrap_or(Gone)
    }

    fn enter(&mut self, at: usize) {
        self.at = at;
        self.in_phase = 0;
        self.left = match self.phase() {
            Work(n) => n,
            Check { ticks, .. } => ticks,
            _ => 0,
        };
        if self.phase() == Gone {
            self.alive = false;
        }
    }

    fn next(&mut self) {
        self.enter(self.at + 1);
    }

    fn seen(&self) -> Worker {
        match (self.alive, self.phase().word()) {
            (true, Some(word)) => Worker::Alive { word, turns: u32::try_from(self.at).unwrap() },
            _ => Worker::Gone,
        }
    }
}

#[derive(Clone, Debug)]
struct World {
    plans: Vec<Plan>,
    workers: Vec<FakeWorker>,
    calls: BTreeMap<ItemId, usize>,
    created: BTreeMap<ItemId, u32>,
    next_task: u32,
    next_pid: u32,
    live_pids: BTreeSet<u32>,
}

impl World {
    fn new(plans: Vec<Plan>) -> World {
        World {
            plans,
            workers: Vec::new(),
            calls: BTreeMap::new(),
            created: BTreeMap::new(),
            next_task: 10,
            next_pid: 4200,
            live_pids: BTreeSet::new(),
        }
    }

    fn plan(&self, id: ItemId) -> &Plan {
        &self.plans[usize::try_from(id.0).unwrap() - 1]
    }

    fn record(&self, id: ItemId, token: u64) -> Option<&FakeWorker> {
        self.workers.iter().find(|w| w.id == id && w.token == token)
    }

    fn live(&self, id: ItemId) -> usize {
        self.workers.iter().filter(|w| w.id == id && w.alive).count()
    }

    fn alive(&self, pid: u32) -> bool {
        self.live_pids.contains(&pid)
    }

    fn observe(&self, state: &State) -> Vec<Seen> {
        state
            .items
            .iter()
            .filter(|i| !matches!(i.status, Status::Pending | Status::Ready) && !i.status.is_final())
            .map(|i| Seen {
                id: i.id,
                worker: i.token.and_then(|t| self.record(i.id, t)).map_or(Worker::NoRecord, FakeWorker::seen),
            })
            .collect()
    }

    fn start(&mut self, id: ItemId, token: u64, base: String) -> Result<(String, String), String> {
        assert_eq!(self.live(id), 0, "{id} would get a second live worker");
        let calls = self.calls.entry(id).or_default();
        let earlier = *calls;
        *calls += 1;
        let plan = self.plan(id).clone();
        let Some(mut script) = plan.script(earlier) else {
            return Err(format!("the worktree for {id} could not be created"));
        };
        if plan.start == StartMode::Held {
            script.insert(0, Phase::Held(2));
        }
        self.next_task += 1;
        let task = format!("t{}", self.next_task);
        let branch = format!("task/{task}-{}", plan.title.replace(' ', "-"));
        let mut worker = FakeWorker {
            id,
            token,
            task: task.clone(),
            branch: branch.clone(),
            base,
            script,
            at: 0,
            left: 0,
            in_phase: 0,
            alive: true,
            lease: None,
        };
        worker.enter(0);
        self.workers.push(worker);
        *self.created.entry(id).or_default() += 1;
        Ok((task, branch))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Crash {
    AtTick(u64),
    BeforeWorldStart(u32),
    AfterWorldStart { item: u32, kill: bool },
    AfterAppend(u32),
    BeforeNthStart { item: u32, nth: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Skip(u32),
    Hold(u32),
    Unhold(u32),
    Stop,
    Resume,
}

#[derive(Debug)]
struct Crashed;

#[derive(Clone, Debug, PartialEq, Eq)]
struct StartRecord {
    tick: u64,
    id: ItemId,
    heavy_before: u32,
    active_before: u32,
}

struct Sim {
    dir: PathBuf,
    limits: Limits,
    state: State,
    world: World,
    tick: u64,
    next_tick: u64,
    crashes: Vec<Crash>,
    fired: Vec<Crash>,
    cancel_blocked: bool,
    pause: Option<(u64, u64)>,
    acts: Vec<(u64, Act)>,
    runner_appends: u32,
    starts: BTreeMap<ItemId, u32>,
    requeues: BTreeMap<ItemId, u32>,
    readied: BTreeMap<ItemId, u32>,
    runner_ops: Vec<(u64, Op)>,
    start_log: Vec<StartRecord>,
    statuses: BTreeSet<&'static str>,
    held: Vec<Vec<(ItemId, Why)>>,
    ready: Vec<usize>,
    trace: Vec<String>,
    recoveries: Vec<(u64, Vec<Op>)>,
    died_leases: Vec<u64>,
}

fn plan_actor() -> Actor {
    Actor::Client { grade: Grade::Plan, name: "lead".to_string() }
}

fn check_actor() -> Actor {
    Actor::Client { grade: Grade::Plan, name: "check".to_string() }
}

fn get(map: &BTreeMap<ItemId, u32>, id: ItemId) -> u32 {
    map.get(&id).copied().unwrap_or(0)
}

impl Sim {
    fn new(name: &str, plans: Vec<Plan>, limits: Limits, crashes: Vec<Crash>) -> Sim {
        let specs: Vec<(Spec, bool)> = plans.iter().map(|p| (p.spec(), p.by_person)).collect();
        let mut sim = Sim {
            dir: haetty_testkit::run_dir(name),
            limits,
            state: State::default(),
            world: World::new(plans),
            tick: 0,
            next_tick: 0,
            crashes,
            fired: Vec::new(),
            cancel_blocked: true,
            pause: None,
            acts: Vec::new(),
            runner_appends: 0,
            starts: BTreeMap::new(),
            requeues: BTreeMap::new(),
            readied: BTreeMap::new(),
            runner_ops: Vec::new(),
            start_log: Vec::new(),
            statuses: BTreeSet::new(),
            held: Vec::new(),
            ready: Vec::new(),
            trace: Vec::new(),
            recoveries: Vec::new(),
            died_leases: Vec::new(),
        };
        for (k, (spec, by_person)) in specs.into_iter().enumerate() {
            let id = ItemId(u32::try_from(k + 1).unwrap());
            let actor = if by_person { Actor::person() } else { plan_actor() };
            let (by, grade) = (actor.name().to_string(), actor.grade().unwrap());
            sim.client(&actor, &Op::Add { id, spec, by, grade, at_ms: 0 });
        }
        sim
    }

    fn now(&self) -> Ms {
        self.tick * TICK
    }

    fn take_crash(&mut self, crash: Crash) -> bool {
        match self.crashes.iter().position(|c| *c == crash) {
            Some(k) => {
                self.crashes.remove(k);
                self.fired.push(crash);
                true
            }
            None => false,
        }
    }

    fn put(&mut self, actor: &Actor, op: &Op, may_crash: bool) -> bool {
        if let Err(e) = queue::check(actor, &self.state, op) {
            panic!("tick {}: {} by {} is refused: {e}", self.tick, op.kind(), actor.name());
        }
        store::append(&self.dir, self.state.seq + 1, op).unwrap();
        self.count(op);
        if *actor == Actor::Runner {
            self.runner_ops.push((self.tick, op.clone()));
            self.runner_appends += 1;
            if may_crash && self.take_crash(Crash::AfterAppend(self.runner_appends)) {
                return true;
            }
        }
        queue::apply(&mut self.state, op).unwrap();
        for item in &self.state.items {
            self.statuses.insert(item.status.word());
        }
        false
    }

    fn client(&mut self, actor: &Actor, op: &Op) {
        assert!(!self.put(actor, op, false));
    }

    fn runner(&mut self, op: &Op) -> Result<(), Crashed> {
        if self.put(&Actor::Runner, op, true) {
            Err(Crashed)
        } else {
            Ok(())
        }
    }

    fn count(&mut self, op: &Op) {
        match op {
            Op::Starting { id, .. } => {
                let allowed = 1 + get(&self.requeues, *id) + get(&self.readied, *id);
                let n = self.starts.entry(*id).or_default();
                *n += 1;
                assert!(*n <= allowed, "tick {}: {id} starts for the {} time with {allowed} allowed", self.tick, *n);
            }
            Op::Requeue { id, .. } => *self.requeues.entry(*id).or_default() += 1,
            Op::Observed { id, status: Status::Ready, .. } => *self.readied.entry(*id).or_default() += 1,
            _ => {}
        }
    }

    fn check_start(&self, id: ItemId) {
        let (s, l, now) = (&self.state, &self.limits, self.now());
        assert!(s.active(None) <= l.active, "tick {}: {id} started above the active limit", self.tick);
        assert!(s.open(None) <= l.open, "tick {}: {id} started above the open limit", self.tick);
        assert!(s.starts_within_hour(now) <= l.per_hour, "tick {}: {id} started above the budget", self.tick);
        for need in &s.item(id).unwrap().spec.needs {
            let capacity = l.capacity(&need.resource).unwrap();
            assert!(
                s.used(&need.resource) <= capacity,
                "tick {}: {id} started above {} capacity",
                self.tick,
                need.resource
            );
        }
    }

    fn crash_after_start(&mut self, id: ItemId) -> Option<bool> {
        [false, true].into_iter().find(|&kill| self.take_crash(Crash::AfterWorldStart { item: id.0, kill }))
    }

    fn round(&mut self) -> Result<bool, Crashed> {
        let now = self.now();
        let seen = self.world.observe(&self.state);
        let world = &self.world;
        let ops = step::step(&self.state, &self.limits, &seen, &|pid| world.alive(pid), now);
        let mut refused = false;
        for op in ops {
            let Op::Starting { id, token, .. } = op else {
                self.runner(&op)?;
                continue;
            };
            let item = self.state.item(id).unwrap().clone();
            assert!(self.state.deps_done(&item), "tick {}: {id} starts before its deps are done", self.tick);
            let record = StartRecord {
                tick: self.tick,
                id,
                heavy_before: self.state.used(HEAVY),
                active_before: self.state.active(None),
            };
            self.runner(&op)?;
            self.check_start(id);
            self.start_log.push(record);
            let nth = Crash::BeforeNthStart { item: id.0, nth: get(&self.starts, id) };
            if self.take_crash(Crash::BeforeWorldStart(id.0)) || self.take_crash(nth) {
                return Err(Crashed);
            }
            let base = match &item.spec.base {
                Base::Branch(b) => b.clone(),
                Base::After(dep) => self.state.item(*dep).and_then(|d| d.branch.clone()).unwrap(),
            };
            match self.world.start(id, token, base) {
                Ok((task, branch)) => {
                    if let Some(kill) = self.crash_after_start(id) {
                        if kill {
                            if let Some(w) = self.world.workers.last_mut() {
                                w.alive = false;
                            }
                        }
                        return Err(Crashed);
                    }
                    self.runner(&Op::Started { id, token, task, branch, at_ms: now })?;
                }
                Err(why) => {
                    self.runner(&Op::StartRefused { id, token, why, at_ms: now })?;
                    refused = true;
                }
            }
        }
        Ok(refused)
    }

    fn rounds(&mut self) -> Result<(), Crashed> {
        for _ in 0..20 {
            if !self.round()? {
                return Ok(());
            }
        }
        panic!("tick {}: the runner keeps stepping", self.tick);
    }

    fn recover(&mut self) -> State {
        let now = self.now();
        let (mut s, ops, mut notes) = store::load(&self.dir).unwrap();
        notes.extend(queue::replay(&mut s, &ops));
        assert!(notes.is_empty(), "tick {}: recovery notes {notes:?}", self.tick);
        assert_eq!(s.seq, u64::try_from(ops.len()).unwrap());
        let replayed = s.clone();
        self.state = s;
        let unrecorded: Vec<(ItemId, u64)> = self
            .state
            .items
            .iter()
            .filter(|i| i.status == Status::Starting && i.task.is_none())
            .filter_map(|i| i.token.map(|t| (i.id, t)))
            .collect();
        for (id, token) in unrecorded {
            if let Some(w) = self.world.record(id, token) {
                let op = Op::Started { id, token, task: w.task.clone(), branch: w.branch.clone(), at_ms: now };
                assert!(!self.put(&Actor::Runner, &op, false));
            }
        }
        let seen = self.world.observe(&self.state);
        let ops = reconcile::recover(&self.state, &seen, &self.limits, now);
        for op in &ops {
            assert!(!matches!(op, Op::Starting { .. }));
            assert!(!self.put(&Actor::Runner, op, false));
        }
        self.recoveries.push((self.tick, ops));
        replayed
    }

    fn advance_world(&mut self) {
        let now = self.now();
        for k in 0..self.world.workers.len() {
            if !self.world.workers[k].alive {
                continue;
            }
            self.world.workers[k].in_phase += 1;
            match self.world.workers[k].phase() {
                Work(_) => {
                    let w = &mut self.world.workers[k];
                    w.left = w.left.saturating_sub(1);
                    if w.left == 0 {
                        w.next();
                    }
                }
                Check { dies, .. } => {
                    if let Some((lease, pid)) = self.world.workers[k].lease {
                        let w = &mut self.world.workers[k];
                        w.left = w.left.saturating_sub(1);
                        if w.left == 0 {
                            w.lease = None;
                            w.next();
                            self.world.live_pids.remove(&pid);
                            if dies {
                                self.died_leases.push(lease);
                            } else {
                                let op = slots::give(&self.state, lease, now).unwrap();
                                self.client(&check_actor(), &op);
                            }
                        }
                    }
                }
                _ => {}
            }
            self.try_take(k);
        }
    }

    fn try_take(&mut self, k: usize) {
        let w = &self.world.workers[k];
        if !w.alive || w.lease.is_some() || !matches!(w.phase(), Check { .. }) {
            return;
        }
        let pid = self.world.next_pid + 1;
        if let Ok(op) = slots::take(&self.state, &self.limits, HEAVY, 1, Some(w.id), pid, self.now()) {
            let Op::Take { lease, .. } = op else { panic!("take gave {op:?}") };
            self.world.next_pid = pid;
            self.world.live_pids.insert(pid);
            self.world.workers[k].lease = Some((lease, pid));
            self.client(&check_actor(), &op);
        }
    }

    fn act(&mut self, act: Act) {
        let (now, me) = (self.now(), Actor::person());
        let op = match act {
            Act::Skip(n) => Op::Skip { id: q(n), at_ms: now },
            Act::Hold(n) => Op::Hold { id: q(n), grade: Grade::Person, at_ms: now },
            Act::Unhold(n) => Op::Unhold { id: q(n), grade: Grade::Person, at_ms: now },
            Act::Stop => Op::Pause {
                grade: Grade::Person,
                by: "person".to_string(),
                reason: STOP_REASON.to_string(),
                at_ms: now,
            },
            Act::Resume => Op::Resume { grade: Grade::Person, at_ms: now },
        };
        self.client(&me, &op);
    }

    fn person(&mut self) {
        let acts: Vec<Act> = self.acts.iter().filter(|(t, _)| *t == self.tick).map(|&(_, a)| a).collect();
        for act in acts {
            self.act(act);
        }
        let (now, me) = (self.now(), Actor::person());
        let approvals: Vec<(ItemId, u64)> = self
            .state
            .items
            .iter()
            .filter(|i| !i.approved && !i.status.is_final())
            .filter(|i| self.world.plan(i.id).approve_at.is_some_and(|t| t <= self.tick))
            .map(|i| (i.id, i.version))
            .collect();
        for (id, version) in approvals {
            self.client(&me, &Op::Approve { id, seen: Some(version), at_ms: now });
        }
        if let Some((from, to)) = self.pause {
            if self.tick == from {
                let op = Op::Pause {
                    grade: Grade::Person,
                    by: "person".to_string(),
                    reason: "lunch".to_string(),
                    at_ms: now,
                };
                self.client(&me, &op);
            }
            if self.tick == to {
                self.client(&me, &Op::Resume { grade: Grade::Person, at_ms: now });
            }
        }
        for w in self.world.workers.iter_mut().filter(|w| w.alive) {
            if let Ask(k) | Phase::Held(k) = w.phase() {
                if w.in_phase >= k {
                    w.next();
                }
            }
        }
        let items: Vec<(ItemId, Status, Ms)> = self.state.items.iter().map(|i| (i.id, i.status, i.since_ms)).collect();
        for (id, status, since) in items {
            let waited = now - since;
            let op = match status {
                Status::Waiting(Wait::NeedsReview | Wait::NoReport) if waited >= 2 * TICK => {
                    Op::Accept { id, at_ms: now }
                }
                Status::Stopped(Stop::GaveUp) => continue,
                Status::Stopped(_) if waited >= 2 * TICK => {
                    Op::Requeue { id, max_attempts: self.limits.max_attempts, at_ms: now }
                }
                Status::Waiting(Wait::Blocked) if self.cancel_blocked && waited >= 3 * TICK => {
                    Op::Cancel { id, at_ms: now }
                }
                _ => continue,
            };
            self.client(&me, &op);
        }
    }

    fn alone(&self, item: &Item) -> Option<&'static str> {
        let (s, l) = (&self.state, &self.limits);
        if !item.approved {
            return Some("approval");
        }
        if item.held.is_some() {
            return Some("held");
        }
        if s.starts_within_hour(self.now()) >= l.per_hour {
            return Some("budget");
        }
        if s.active(None) >= l.active {
            return Some("active");
        }
        if s.open(None) >= l.open {
            return Some("open");
        }
        if slots::fits(s, l, &item.spec.needs).is_err() {
            return Some("resource");
        }
        match &item.spec.base {
            Base::After(dep) if s.item(*dep).is_none_or(|d| d.branch.is_none()) => Some("base"),
            _ => None,
        }
    }

    fn invariants(&mut self) {
        let now = self.now();
        for item in &self.state.items {
            assert!(self.world.live(item.id) <= 1, "tick {}: {} has two live workers", self.tick, item.id);
        }
        let choice = pick::next(&self.state, &self.limits, now);
        let active = self.state.active(None);
        let open = self.state.open(None);
        if self.state.brake.is_some() {
            assert!(choice.starts.is_empty());
            assert!(choice.held_back.iter().all(|(_, why)| *why == Why::Paused));
            let listed = decide::list(&self.state, &self.limits, now);
            assert!(listed.iter().any(|d| d.what == decide::PAUSED), "tick {}: the brake is not listed", self.tick);
        } else if active < self.limits.active {
            for item in self.state.items.iter().filter(|i| i.status == Status::Ready) {
                let why = self.alone(item);
                assert!(why.is_some(), "tick {}: an active slot idles while {} could start alone", self.tick, item.id);
            }
            assert!(
                choice.starts.is_empty(),
                "tick {}: an active slot idles while {:?} could start",
                self.tick,
                choice
            );
            let budget_spent = self.state.starts_within_hour(now) >= self.limits.per_hour;
            let open_full = open >= self.limits.open;
            for (id, why) in &choice.held_back {
                let item = self.state.item(*id).unwrap();
                let fair = match why {
                    Why::Budget => budget_spent,
                    Why::OpenFull => open_full && !budget_spent,
                    Why::Resource(_) | Why::UnknownResource(_) | Why::OverCapacity { .. } => {
                        !budget_spent && !open_full && slots::fits(&self.state, &self.limits, &item.spec.needs).is_err()
                    }
                    Why::BaseUnknown(dep) => {
                        !budget_spent && !open_full && self.state.item(*dep).is_some_and(|d| d.branch.is_none())
                    }
                    Why::NotApproved | Why::Held => true,
                    Why::Paused | Why::ActiveFull | Why::HostFull(_) => false,
                };
                assert!(fair, "tick {}: {id} is held back as {} with an active slot free", self.tick, why.text());
            }
        }
        self.held.push(choice.held_back);
        self.ready.push(self.state.items.iter().filter(|i| i.status == Status::Ready).count());
        self.trace.push(format!("{active}{open}{}", self.state.used(HEAVY)));
    }

    fn tick_once(&mut self) {
        self.tick = self.next_tick;
        self.next_tick += 1;
        if self.take_crash(Crash::AtTick(self.tick)) {
            let kept = self.state.clone();
            let replayed = self.recover();
            assert_eq!(replayed, kept, "tick {}: the journal does not replay to the state", self.tick);
        }
        self.advance_world();
        self.person();
        while self.rounds().is_err() {
            self.recover();
        }
        self.invariants();
    }

    fn run_to(&mut self, last: u64) {
        while self.next_tick <= last {
            self.tick_once();
        }
    }

    fn settled(&self) -> bool {
        self.state.items.iter().all(|i| i.status.is_final())
            && self.state.leases.is_empty()
            && self.world.live_pids.is_empty()
    }

    fn run_out(&mut self) {
        while !self.settled() {
            assert!(self.next_tick <= LAST_TICK, "the run does not settle: {:?}", self.outcome());
            self.tick_once();
        }
    }

    fn outcome(&self) -> Vec<(ItemId, Status)> {
        self.state.items.iter().map(|i| (i.id, i.status)).collect()
    }

    fn journal(&self) -> Vec<u8> {
        fs::read(self.dir.join(store::JOURNAL)).unwrap()
    }

    fn clean(&self) {
        haetty_testkit::remove_dir_all(&self.dir);
    }

    fn finish(&self) {
        let now = self.now();
        let (mut s, ops, notes) = store::load(&self.dir).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(u64::try_from(ops.len()).unwrap(), self.state.seq);
        assert!(queue::replay(&mut s, &ops).is_empty());
        assert_eq!(s, self.state);
        let listed = decide::list(&self.state, &self.limits, now);
        let listed_ids: BTreeSet<ItemId> = listed.iter().filter_map(|d| d.item).collect();
        for item in &self.state.items {
            assert!(
                item.status.is_final() || listed_ids.contains(&item.id),
                "{} ends {} and is not listed",
                item.id,
                item.status.word()
            );
        }
        if self.state.items.iter().all(|i| i.status.is_final()) {
            assert!(listed.is_empty(), "{listed:?}");
        }
        for item in &self.state.items {
            let created = self.world.created.get(&item.id).copied().unwrap_or(0);
            assert!(created <= 1 + get(&self.requeues, item.id), "{} got {created} workers", item.id);
        }
    }

    fn ops_at(&self, tick: u64) -> Vec<&Op> {
        self.runner_ops.iter().filter(|(t, _)| *t == tick).map(|(_, op)| op).collect()
    }
}

fn sim_limits() -> Limits {
    Limits {
        active: 3,
        open: 6,
        per_hour: 100,
        resources: vec![(HEAVY.to_string(), 2)],
        hosts: Vec::new(),
        start_grace_ms: 120_000,
        max_attempts: 3,
    }
}

fn ten_items() -> Vec<Plan> {
    vec![
        Plan::new("chain a", &[Work(4), Check { ticks: 4, dies: true }, Work(1), Verified]),
        Plan::new("chain b", &[Work(2), Verified]).after(&[1]).base_after(1),
        Plan::new("chain c", &[Work(2), Verified]).first(&[Work(1), Gone]).after(&[2]).review(),
        Plan::new("diamond top", &[Work(2), Check { ticks: 3, dies: false }, Work(1), Verified]),
        Plan::new("diamond left", &[Work(4), Verified]).after(&[4]).heavy(2),
        Plan::new("diamond right", &[Work(1), Ask(2), Work(2), Verified]).after(&[4]).heavy(1),
        Plan::new("diamond bottom", &[Work(2), Check { ticks: 2, dies: false }, Verified]).after(&[5, 6]),
        Plan::new("held asker", &[Work(1), Ask(3), Work(1), Verified]).held(),
        Plan::new("blocker", &[Work(1), Blocked]),
        Plan::new("refused once", &[Work(2), NoReport]).first_refused().priority(1),
    ]
}

fn q(n: u32) -> ItemId {
    ItemId(n)
}

fn expected_ten() -> Vec<(ItemId, Status)> {
    (1..=10).map(|n| (q(n), if n == 9 { Status::Cancelled } else { Status::Done })).collect()
}

fn run_ten(name: &str, crashes: Vec<Crash>) -> Sim {
    let mut sim = Sim::new(name, ten_items(), sim_limits(), crashes);
    sim.run_out();
    sim.finish();
    sim
}

#[test]
fn ten_items_keep_every_free_active_slot_busy_and_end_done_or_cancelled() {
    let sim = run_ten("orch-sim-a", Vec::new());
    fs::write(sim.dir.join("trace"), sim.trace.join(" ")).unwrap();
    assert_eq!(sim.outcome(), expected_ten());
    assert!(decide::list(&sim.state, &sim.limits, sim.now()).is_empty());
    for word in [
        "starting",
        "running",
        "background",
        "asks",
        "held",
        "blocked",
        "needs_review",
        "no_report",
        "start_refused",
        "lost",
        "done",
        "cancelled",
    ] {
        assert!(sim.statuses.contains(word), "the run never shows {word}");
    }
    assert_eq!(sim.requeues, BTreeMap::from([(q(3), 1), (q(10), 1)]));
    for n in 1..=10 {
        assert_eq!(get(&sim.starts, q(n)), 1 + get(&sim.requeues, q(n)), "q{n}");
    }
    assert_eq!(sim.world.created.get(&q(10)), Some(&1));
    assert_eq!(sim.world.created.get(&q(3)), Some(&2));
    let background_then_start = (0..sim.next_tick).any(|t| {
        let ops = sim.ops_at(t);
        let bg = ops.iter().position(|op| matches!(op, Op::Observed { status: Status::Background, .. }));
        let st = ops.iter().rposition(|op| matches!(op, Op::Starting { .. }));
        matches!((bg, st), (Some(b), Some(s)) if b < s)
    });
    assert!(background_then_start, "no step starts an item in the step that sees a worker go background");
    assert_eq!(sim.died_leases.len(), 1);
    for lease in &sim.died_leases {
        assert!(sim.runner_ops.iter().any(|(_, op)| *op == Op::Give { lease: *lease, at_ms: op.at_ms() }));
    }
    assert!(sim.held.iter().flatten().any(|(_, why)| matches!(why, Why::ActiveFull)));
    let order = |id: ItemId| (std::cmp::Reverse(sim.state.item(id).unwrap().spec.priority), id);
    let backfill = (0..sim.next_tick).any(|t| {
        let started = starting_ids(&sim.ops_at(t));
        sim.held[usize::try_from(t).unwrap()]
            .iter()
            .any(|(held, why)| matches!(why, Why::Resource(_)) && started.iter().any(|s| order(*s) > order(*held)))
    });
    assert!(backfill, "no step starts a later item past one held back for a resource");
    let refused_then_filled = (0..sim.next_tick).any(|t| {
        let ops = sim.ops_at(t);
        let refused = ops.iter().position(|op| matches!(op, Op::StartRefused { .. }));
        matches!(refused, Some(r) if ops[r..].iter().any(|op| matches!(op, Op::Starting { .. })))
    });
    assert!(refused_then_filled, "no slot freed by a refused start is filled in the same tick");
    let q2 = sim.world.workers.iter().find(|w| w.id == q(2)).unwrap();
    assert_eq!(Some(&q2.base), sim.state.item(q(1)).unwrap().branch.as_ref());
    assert!(sim.trace.iter().any(|t| t.starts_with('3')));
    sim.clean();
}

#[test]
fn the_same_run_twice_writes_the_same_journal() {
    let first = run_ten("orch-sim-b1", Vec::new());
    let second = run_ten("orch-sim-b2", Vec::new());
    assert!(!first.journal().is_empty());
    assert_eq!(first.journal(), second.journal());
    assert_eq!(first.state, second.state);
    assert_eq!(first.trace, second.trace);
    first.clean();
    second.clean();
}

fn crash_run(name: &str, crashes: Vec<Crash>) -> Sim {
    let wanted = crashes.len();
    let sim = run_ten(name, crashes.clone());
    assert_eq!(sim.fired.len(), wanted, "{crashes:?}: crashes left {:?}", sim.crashes);
    assert_eq!(sim.recoveries.len(), wanted, "{crashes:?}");
    assert_eq!(sim.outcome(), expected_ten(), "{crashes:?}");
    for (id, workers) in &sim.world.created {
        assert!(*workers <= 1 + get(&sim.requeues, *id), "{crashes:?}: {id} got {workers} workers");
    }
    for (tick, ops) in &sim.recoveries {
        assert!(ops.iter().all(|op| matches!(op, Op::Observed { .. })), "{crashes:?} tick {tick}: {ops:?}");
    }
    sim
}

fn lost_in_recovery(sim: &Sim, id: ItemId) -> bool {
    sim.recoveries
        .iter()
        .flat_map(|(_, ops)| ops)
        .any(|op| matches!(op, Op::Observed { id: lost, status: Status::Stopped(Stop::Lost), .. } if *lost == id))
}

#[test]
fn a_crash_before_the_worker_is_created_makes_the_item_ready_and_it_starts_once() {
    let sim = crash_run("orch-sim-c1", vec![Crash::BeforeWorldStart(1)]);
    assert_eq!(sim.recoveries[0].1, vec![Op::Observed { id: q(1), status: Status::Ready, at_ms: 0 }]);
    assert_eq!(get(&sim.readied, q(1)), 1);
    assert_eq!(sim.world.created.get(&q(1)), Some(&1));
    assert_eq!(sim.state.item(q(1)).unwrap().attempts, 2);
    sim.clean();

    let sim = crash_run("orch-sim-c2", vec![Crash::BeforeWorldStart(10)]);
    assert_eq!(get(&sim.readied, q(10)), 1);
    assert_eq!(get(&sim.requeues, q(10)), 1);
    assert_eq!(sim.world.created.get(&q(10)), Some(&1));
    sim.clean();
}

#[test]
fn a_crash_after_the_worker_is_created_keeps_that_worker_and_records_its_task_on_recovery() {
    let sim = crash_run("orch-sim-c3", vec![Crash::AfterWorldStart { item: 1, kill: false }]);
    assert_eq!(get(&sim.starts, q(1)), 1);
    assert_eq!(get(&sim.requeues, q(1)), 0);
    assert_eq!(sim.world.created.get(&q(1)), Some(&1));
    let q2 = sim.world.workers.iter().find(|w| w.id == q(2)).unwrap();
    assert_eq!(Some(&q2.base), sim.state.item(q(1)).unwrap().branch.as_ref());
    sim.clean();

    let sim = crash_run("orch-sim-c4", vec![Crash::AfterWorldStart { item: 10, kill: false }]);
    assert_eq!(get(&sim.starts, q(10)), 2);
    assert_eq!(sim.world.created.get(&q(10)), Some(&1));
    sim.clean();
}

#[test]
fn a_worker_lost_during_the_crash_ends_lost_until_the_person_requeues_it() {
    let sim = crash_run("orch-sim-c5", vec![Crash::AfterWorldStart { item: 1, kill: true }]);
    assert!(lost_in_recovery(&sim, q(1)));
    assert_eq!(get(&sim.requeues, q(1)), 1);
    assert_eq!(sim.world.created.get(&q(1)), Some(&2));
    sim.clean();

    let sim = crash_run(
        "orch-sim-c6",
        vec![Crash::AtTick(0), Crash::AtTick(6), Crash::AfterWorldStart { item: 8, kill: true }],
    );
    assert!(lost_in_recovery(&sim, q(8)));
    assert_eq!(get(&sim.requeues, q(8)), 1);
    assert_eq!(sim.world.created.get(&q(8)), Some(&2));
    sim.clean();
}

#[test]
fn crashes_after_any_journal_line_or_between_ticks_end_like_the_run_without_them() {
    crash_run(
        "orch-sim-c7",
        vec![Crash::AfterAppend(3), Crash::AfterAppend(11), Crash::AfterAppend(24), Crash::AfterAppend(40)],
    )
    .clean();
    crash_run(
        "orch-sim-c8",
        vec![Crash::AfterWorldStart { item: 5, kill: false }, Crash::BeforeWorldStart(7), Crash::AtTick(15)],
    )
    .clean();
}

#[test]
fn a_brake_stops_every_start_until_resume_while_running_workers_go_on() {
    let mut sim = Sim::new("orch-sim-d", ten_items(), sim_limits(), Vec::new());
    sim.pause = Some((1, 8));
    sim.run_to(1);
    let before: Vec<(ItemId, u64, usize)> = sim.world.workers.iter().map(|w| (w.id, w.token, w.at)).collect();
    assert!(!before.is_empty());
    sim.run_to(7);
    for (id, token, at) in &before {
        let now = sim.world.record(*id, *token).unwrap();
        assert!(now.at >= *at, "{id} went back in its script");
    }
    assert!(sim
        .world
        .workers
        .iter()
        .any(|w| before.iter().any(|(id, t, at)| w.id == *id && w.token == *t && w.at > *at)));
    let paused: Vec<&Op> = (1..=7).flat_map(|t| sim.ops_at(t)).collect();
    assert!(!paused.iter().any(|op| matches!(op, Op::Starting { .. })), "{paused:?}");
    assert!(paused.iter().any(|op| matches!(op, Op::Observed { status: Status::Background, .. })));
    assert!(paused.iter().any(|op| matches!(op, Op::Observed { status: Status::Done, .. })));
    assert!((1..=7).any(|t: usize| sim.ready[t] > 0 && sim.trace[t].starts_with(|c: char| c < '3')));
    assert_eq!(sim.world.workers.len(), before.len());
    sim.run_to(8);
    assert!(sim.ops_at(8).iter().any(|op| matches!(op, Op::Starting { .. })));
    sim.run_out();
    sim.finish();
    assert_eq!(sim.outcome(), expected_ten());
    sim.clean();
}

fn walk_limits() -> Limits {
    Limits { per_hour: 12, ..sim_limits() }
}

fn walk_items() -> Vec<Plan> {
    vec![
        Plan::new("git strip", &[Work(2), Check { ticks: 3, dies: false }, Verified]),
        Plan::new("panel", &[Work(3), Ask(2), Work(2), Verified]),
        Plan::new("panel keys", &[Work(2), Verified]).after(&[2]).base_after(2),
        Plan::new("docs", &[Work(4), Verified]),
        Plan::new("soak", &[Work(2), Verified]).after(&[1]).heavy(1),
        Plan::new("tokens", &[Work(6), Verified]).heavy(1),
    ]
}

fn starting_ids(ops: &[&Op]) -> Vec<ItemId> {
    ops.iter()
        .filter_map(|op| match op {
            Op::Starting { id, .. } => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn a_worker_waiting_for_its_commit_check_lets_the_next_ready_feature_start_in_the_same_step() {
    let mut sim = Sim::new("orch-sim-e", walk_items(), walk_limits(), vec![Crash::BeforeWorldStart(3)]);
    sim.cancel_blocked = false;

    sim.run_to(0);
    assert_eq!(starting_ids(&sim.ops_at(0)), vec![q(1), q(2), q(4)]);
    assert_eq!(sim.held[0], vec![(q(6), Why::ActiveFull)]);
    assert_eq!(sim.state.item(q(3)).unwrap().status, Status::Pending);
    assert_eq!(sim.state.item(q(5)).unwrap().status, Status::Pending);

    sim.run_to(2);
    let ops = sim.ops_at(2);
    assert_eq!(ops[0], &Op::Observed { id: q(1), status: Status::Background, at_ms: 2 * TICK });
    assert_eq!(starting_ids(&ops), vec![q(6)]);
    assert_eq!(sim.state.leases.len(), 1);
    assert_eq!(slots::holders(&sim.state, HEAVY), vec!["q6".to_string(), "pid 4201 (q1)".to_string()]);
    assert!(slots::fits(&sim.state, &sim.limits, &sim.state.item(q(5)).unwrap().spec.needs).is_err());

    sim.run_to(3);
    assert_eq!(sim.state.item(q(2)).unwrap().status, Status::Waiting(Wait::Asks));
    assert_eq!(sim.state.active(None), 2);
    assert!(pick::candidates(&sim.state).is_empty());
    let listed = decide::list(&sim.state, &sim.limits, sim.now());
    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].item, listed[0].what, listed[0].action), (Some(q(2)), "asks", "answer it in its tab"));

    sim.run_to(5);
    assert_eq!(sim.state.item(q(2)).unwrap().status, Status::Running);
    assert_eq!(sim.state.item(q(1)).unwrap().status, Status::Done);
    assert!(sim.state.leases.is_empty());
    let soak = sim.start_log.iter().find(|r| r.id == q(5)).unwrap();
    assert_eq!((soak.tick, soak.heavy_before), (5, 1));
    assert!(decide::list(&sim.state, &sim.limits, sim.now()).is_empty());

    sim.run_to(7);
    assert_eq!(sim.state.item(q(2)).unwrap().status, Status::Done);
    assert_eq!(sim.fired, vec![Crash::BeforeWorldStart(3)]);
    assert_eq!(sim.recoveries, vec![(7, vec![Op::Observed { id: q(3), status: Status::Ready, at_ms: 7 * TICK }])]);
    assert_eq!(starting_ids(&sim.ops_at(7)), vec![q(3), q(3)]);
    let keys = sim.state.item(q(3)).unwrap();
    assert_eq!((keys.status, keys.attempts), (Status::Starting, 2));
    assert_eq!(sim.world.created.get(&q(3)), Some(&1));
    let worker = sim.world.workers.iter().find(|w| w.id == q(3)).unwrap();
    assert_eq!(Some(&worker.base), sim.state.item(q(2)).unwrap().branch.as_ref());
    assert_eq!(worker.base, "task/t12-panel");

    sim.run_out();
    sim.finish();
    assert!(sim.outcome().iter().all(|(_, s)| *s == Status::Done));

    let (_, ops, _) = store::load(&sim.dir).unwrap();
    let mut state = State::default();
    let mut lines = Vec::new();
    for op in &ops {
        let before = state.clone();
        queue::apply(&mut state, op).unwrap();
        lines.extend(events::of(&before, op, &state).iter().map(events::line));
    }
    for kind in ["orch_added", "orch_start", "orch_started", "orch_status", "orch_lease", "orch_release"] {
        assert!(lines.iter().any(|l| l.starts_with(kind)), "no {kind}");
    }
    let mut secret: Vec<String> = walk_items().iter().map(|p| p.title.to_string()).collect();
    secret.extend(walk_items().iter().map(|p| format!("brief of {}", p.title)));
    secret.extend(["main".to_string(), "repo-sim".to_string(), "task/".to_string()]);
    for line in &lines {
        for s in &secret {
            assert!(!line.contains(s.as_str()), "{line:?} shows {s:?}");
        }
    }
    sim.clean();
}

fn starts_of(sim: &Sim, item: ItemId) -> Vec<u64> {
    sim.runner_ops
        .iter()
        .filter(|(_, op)| matches!(op, Op::Starting { id, .. } if *id == item))
        .map(|(t, _)| *t)
        .collect()
}

fn event_lines(sim: &Sim) -> Vec<String> {
    let (_, ops, _) = store::load(&sim.dir).unwrap();
    let mut state = State::default();
    let mut lines = Vec::new();
    for op in &ops {
        let before = state.clone();
        queue::apply(&mut state, op).unwrap();
        lines.extend(events::of(&before, op, &state).iter().map(events::line));
    }
    lines
}

fn approval_items() -> Vec<Plan> {
    vec![
        Plan::new("person first", &[Work(2), Verified]).by_person(),
        Plan::new("llm idea", &[Work(2), Verified]).approved_at(Some(5)),
        Plan::new("person after the idea", &[Work(1), Verified]).by_person().after(&[2]),
    ]
}

#[test]
fn an_item_the_llm_added_waits_for_the_persons_approval_and_is_listed_until_then() {
    let mut sim = Sim::new("orch-sim-f", approval_items(), sim_limits(), Vec::new());
    sim.run_to(4);
    assert_eq!(starting_ids(&sim.ops_at(0)), vec![q(1)]);
    assert!(starts_of(&sim, q(2)).is_empty());
    for (t, held) in sim.held[..=4].iter().enumerate() {
        assert!(held.contains(&(q(2), Why::NotApproved)), "tick {t}: {held:?}");
    }
    assert_eq!(sim.state.item(q(1)).unwrap().status, Status::Done);
    assert!(!sim.state.item(q(2)).unwrap().approved);
    assert!(sim.state.item(q(3)).unwrap().approved);
    let listed = decide::list(&sim.state, &sim.limits, sim.now());
    let got: Vec<(Option<ItemId>, &str, &str)> = listed.iter().map(|d| (d.item, d.what, d.action)).collect();
    assert_eq!(got, vec![(Some(q(2)), decide::APPROVE, decide::APPROVE_ACTION)]);
    sim.run_to(5);
    assert!(sim.state.item(q(2)).unwrap().approved);
    assert_eq!(starting_ids(&sim.ops_at(5)), vec![q(2)]);
    sim.run_out();
    sim.finish();
    assert!(sim.outcome().iter().all(|(_, s)| *s == Status::Done));
    assert!(event_lines(&sim).iter().any(|l| l == "orch_approved\tq2\tversion=1"));
    sim.clean();
}

fn skip_items() -> Vec<Plan> {
    vec![
        Plan::new("slow base", &[Work(30), Verified]).by_person(),
        Plan::new("after base", &[Work(2), Verified]).by_person().after(&[1]),
        Plan::new("also after base", &[Work(2), Verified]).by_person().after(&[1]),
        Plan::new("not needed", &[Work(2), Verified]).by_person().after(&[1]),
    ]
}

#[test]
fn a_skip_releases_its_dependents_at_once_and_the_skipped_worker_goes_on() {
    let mut sim = Sim::new("orch-sim-g", skip_items(), sim_limits(), Vec::new());
    sim.acts = vec![(1, Act::Skip(4)), (3, Act::Skip(1))];
    sim.run_to(2);
    assert_eq!(sim.state.item(q(4)).unwrap().status, Status::Skipped);
    assert_eq!(sim.state.item(q(2)).unwrap().status, Status::Pending);
    assert_eq!(sim.state.item(q(1)).unwrap().status, Status::Running);
    sim.run_to(3);
    let base = sim.state.item(q(1)).unwrap();
    assert_eq!(base.status, Status::Skipped);
    assert_eq!(base.why, "skipped while running: the worker goes on; close it yourself");
    assert_eq!(starting_ids(&sim.ops_at(3)), vec![q(2), q(3)]);
    let left = sim.world.workers.iter().find(|w| w.id == q(1)).unwrap().left;
    sim.run_to(6);
    let worker = sim.world.workers.iter().find(|w| w.id == q(1)).unwrap();
    assert!(worker.alive && worker.left < left);
    sim.run_out();
    sim.finish();
    assert_eq!(
        sim.outcome(),
        vec![(q(1), Status::Skipped), (q(2), Status::Done), (q(3), Status::Done), (q(4), Status::Skipped)]
    );
    assert_eq!(sim.world.created.get(&q(4)), None);
    assert!(sim.world.workers.iter().find(|w| w.id == q(1)).unwrap().alive);
    let lines = event_lines(&sim);
    assert!(lines.iter().any(|l| l == "orch_skipped\tq1"));
    assert!(lines.iter().any(|l| l == "orch_status\tq2\tfrom=pending\tto=ready"));
    sim.clean();
}

fn hold_items() -> Vec<Plan> {
    vec![
        Plan::new("held back", &[Work(2), Verified]).by_person(),
        Plan::new("one", &[Work(2), Verified]).by_person(),
        Plan::new("two", &[Work(2), Verified]).by_person(),
        Plan::new("three", &[Work(2), Verified]).by_person(),
        Plan::new("after the held one", &[Work(1), Verified]).by_person().after(&[1]),
    ]
}

#[test]
fn a_hold_keeps_one_item_back_while_the_rest_of_the_queue_moves() {
    let mut sim = Sim::new("orch-sim-h", hold_items(), sim_limits(), Vec::new());
    sim.acts = vec![(0, Act::Hold(1)), (8, Act::Unhold(1))];
    sim.run_to(7);
    assert_eq!(starting_ids(&sim.ops_at(0)), vec![q(2), q(3), q(4)]);
    for (t, held) in sim.held[..=7].iter().enumerate() {
        assert!(held.contains(&(q(1), Why::Held)), "tick {t}: {held:?}");
    }
    assert!(starts_of(&sim, q(1)).is_empty());
    for n in 2..=4 {
        assert_eq!(sim.state.item(q(n)).unwrap().status, Status::Done, "q{n}");
    }
    assert_eq!(sim.state.item(q(1)).unwrap().status, Status::Ready);
    assert_eq!(sim.state.item(q(5)).unwrap().status, Status::Pending);
    assert!(decide::list(&sim.state, &sim.limits, sim.now()).is_empty());
    sim.run_to(8);
    assert_eq!(starting_ids(&sim.ops_at(8)), vec![q(1)]);
    sim.run_out();
    sim.finish();
    assert!(sim.outcome().iter().all(|(_, s)| *s == Status::Done));
    let lines = event_lines(&sim);
    assert!(lines.iter().any(|l| l == "orch_held\tq1\tgrade=person"));
    assert!(lines.iter().any(|l| l == "orch_unheld\tq1\tgrade=person"));
    sim.clean();
}

fn flaky_items() -> Vec<Plan> {
    vec![Plan::new("flaky", &[Work(1), Gone]).by_person(), Plan::new("steady", &[Work(2), Verified]).by_person()]
}

#[test]
fn an_item_whose_worker_is_lost_three_times_gives_up_and_never_starts_a_fourth_time() {
    let mut sim = Sim::new("orch-sim-i", flaky_items(), sim_limits(), Vec::new());
    sim.run_to(30);
    let flaky = sim.state.item(q(1)).unwrap();
    assert_eq!((flaky.status, flaky.attempts), (Status::Stopped(Stop::GaveUp), 3));
    assert_eq!(flaky.why, "gave up after 3 attempts (orch-max-attempts = 3)");
    assert_eq!(starts_of(&sim, q(1)).len(), 3);
    assert_eq!(sim.world.created.get(&q(1)), Some(&3));
    assert_eq!(get(&sim.requeues, q(1)), 3);
    let listed = decide::list(&sim.state, &sim.limits, sim.now());
    let got: Vec<(Option<ItemId>, &str, &str)> = listed.iter().map(|d| (d.item, d.what, d.action)).collect();
    assert_eq!(got, vec![(Some(q(1)), "gave_up", "cancel, skip, or raise orch-max-attempts and requeue")]);
    let again = Op::Requeue { id: q(1), max_attempts: sim.limits.max_attempts, at_ms: sim.now() };
    let err = queue::check(&Actor::person(), &sim.state, &again).unwrap_err();
    assert!(err.contains("raise orch-max-attempts above 3"), "{err}");
    sim.finish();
    sim.acts = vec![(31, Act::Skip(1))];
    sim.run_out();
    sim.finish();
    assert_eq!(sim.outcome(), vec![(q(1), Status::Skipped), (q(2), Status::Done)]);
    assert_eq!(starts_of(&sim, q(1)).len(), 3);
    assert_eq!(sim.world.created.get(&q(1)), Some(&3));
    sim.clean();
}

#[test]
fn a_third_start_cut_short_by_a_crash_gives_up_on_recovery_instead_of_starting_again() {
    let crash = Crash::BeforeNthStart { item: 1, nth: 3 };
    let mut sim = Sim::new("orch-sim-j", flaky_items(), sim_limits(), vec![crash]);
    sim.run_to(30);
    assert_eq!(sim.fired, vec![crash]);
    let flaky = sim.state.item(q(1)).unwrap();
    assert_eq!((flaky.status, flaky.attempts), (Status::Stopped(Stop::GaveUp), 3));
    assert_eq!(flaky.why, "gave up after 3 attempts; the last start never happened");
    assert_eq!(sim.world.created.get(&q(1)), Some(&2));
    assert_eq!(starts_of(&sim, q(1)).len(), 3);
    assert_eq!(sim.recoveries.len(), 1);
    let (tick, ops) = &sim.recoveries[0];
    assert_eq!(ops, &vec![Op::Observed { id: q(1), status: Status::Stopped(Stop::GaveUp), at_ms: tick * TICK }]);
    sim.finish();
    sim.clean();
}

#[test]
fn a_stop_holds_every_start_until_the_person_resumes_and_the_plan_cannot_lift_it() {
    let mut sim = Sim::new("orch-sim-k", ten_items(), sim_limits(), Vec::new());
    sim.acts = vec![(1, Act::Stop), (8, Act::Resume)];
    sim.run_to(7);
    let brake = sim.state.brake.clone().unwrap();
    assert!(brake.is_stop());
    let stopped: Vec<&Op> = (1..=7).flat_map(|t| sim.ops_at(t)).collect();
    assert!(!stopped.iter().any(|op| matches!(op, Op::Starting { .. })), "{stopped:?}");
    assert!(stopped.iter().any(|op| matches!(op, Op::Observed { status: Status::Done, .. })));
    let listed = decide::list(&sim.state, &sim.limits, sim.now());
    assert!(listed.iter().any(|d| d.what == decide::PAUSED && d.detail == "person: stop"), "{listed:?}");
    for actor in [plan_actor(), check_actor()] {
        let resume = Op::Resume { grade: Grade::Plan, at_ms: sim.now() };
        assert!(queue::check(&actor, &sim.state, &resume).is_err());
        let pause = Op::Pause { grade: Grade::Plan, by: actor.name().to_string(), reason: String::new(), at_ms: 0 };
        assert!(queue::check(&actor, &sim.state, &pause).is_err());
    }
    sim.run_to(8);
    assert_eq!(sim.state.brake, None);
    assert!(sim.ops_at(8).iter().any(|op| matches!(op, Op::Starting { .. })));
    sim.run_out();
    sim.finish();
    assert_eq!(sim.outcome(), expected_ten());
    assert!(event_lines(&sim).iter().any(|l| l == "orch_paused\t\tgrade=person\tstop=true"));
    sim.clean();
}
