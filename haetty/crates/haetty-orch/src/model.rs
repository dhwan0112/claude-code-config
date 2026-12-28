use std::fmt;

pub type Ms = u64;

pub const HOUR_MS: Ms = 3_600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemId(pub u32);

impl ItemId {
    pub fn parse(s: &str) -> Option<ItemId> {
        let n = s.strip_prefix('q')?;
        if n.is_empty() || n.starts_with('0') || !n.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        n.parse().ok().filter(|&n| n > 0).map(ItemId)
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "q{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Grade {
    Observe,
    Propose,
    Plan,
    Person,
}

impl Grade {
    pub const ALL: [Grade; 4] = [Grade::Observe, Grade::Propose, Grade::Plan, Grade::Person];

    pub fn word(self) -> &'static str {
        match self {
            Grade::Observe => "observe",
            Grade::Propose => "propose",
            Grade::Plan => "plan",
            Grade::Person => "person",
        }
    }

    pub fn parse(s: &str) -> Option<Grade> {
        Grade::ALL.into_iter().find(|g| g.word() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Actor {
    Runner,
    Client { grade: Grade, name: String },
}

impl Actor {
    pub fn person() -> Actor {
        Actor::Client { grade: Grade::Person, name: "person".to_string() }
    }

    pub fn grade(&self) -> Option<Grade> {
        match self {
            Actor::Runner => None,
            Actor::Client { grade, .. } => Some(*grade),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Actor::Runner => "runner",
            Actor::Client { name, .. } => name,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accept {
    Auto,
    Review,
}

impl Accept {
    pub fn word(self) -> &'static str {
        match self {
            Accept::Auto => "auto",
            Accept::Review => "review",
        }
    }

    pub fn parse(s: &str) -> Option<Accept> {
        [Accept::Auto, Accept::Review].into_iter().find(|a| a.word() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartMode {
    Run,
    Held,
}

impl StartMode {
    pub fn word(self) -> &'static str {
        match self {
            StartMode::Run => "run",
            StartMode::Held => "held",
        }
    }

    pub fn parse(s: &str) -> Option<StartMode> {
        [StartMode::Run, StartMode::Held].into_iter().find(|m| m.word() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Base {
    Branch(String),
    After(ItemId),
}

impl Base {
    pub fn text(&self) -> String {
        match self {
            Base::Branch(b) => b.clone(),
            Base::After(id) => format!("@{id}"),
        }
    }

    pub fn parse(s: &str) -> Option<Base> {
        match s.strip_prefix('@') {
            Some(id) => ItemId::parse(id).map(Base::After),
            None if s.is_empty() => None,
            None => Some(Base::Branch(s.to_string())),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    Local,
    Named(String),
}

impl Host {
    pub fn text(&self) -> &str {
        match self {
            Host::Local => "local",
            Host::Named(h) => h,
        }
    }

    pub fn parse(s: &str) -> Option<Host> {
        match s {
            "" => None,
            "local" => Some(Host::Local),
            h => Some(Host::Named(h.to_string())),
        }
    }
}

pub const BRIEF_MAX: usize = 64 << 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub resource: String,
    pub units: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub title: String,
    pub brief: String,
    pub brief_text: String,
    pub repo: String,
    pub base: Base,
    pub host: Host,
    pub after: Vec<ItemId>,
    pub needs: Vec<Need>,
    pub priority: i32,
    pub accept: Accept,
    pub start: StartMode,
}

impl Spec {
    pub fn new(title: &str) -> Spec {
        Spec {
            title: title.to_string(),
            brief: String::new(),
            brief_text: String::new(),
            repo: String::new(),
            base: Base::Branch("main".to_string()),
            host: Host::Local,
            after: Vec::new(),
            needs: Vec::new(),
            priority: 0,
            accept: Accept::Auto,
            start: StartMode::Run,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wait {
    Asks,
    Held,
    NoTurnYet,
    Blocked,
    NeedsReview,
    NoReport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stop {
    StartRefused,
    Lost,
    GaveUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Pending,
    Ready,
    Starting,
    Running,
    Background,
    Waiting(Wait),
    Stopped(Stop),
    Done,
    Cancelled,
    Skipped,
}

impl Status {
    pub const ALL: [Status; 17] = [
        Status::Pending,
        Status::Ready,
        Status::Starting,
        Status::Running,
        Status::Background,
        Status::Waiting(Wait::Asks),
        Status::Waiting(Wait::Held),
        Status::Waiting(Wait::NoTurnYet),
        Status::Waiting(Wait::Blocked),
        Status::Waiting(Wait::NeedsReview),
        Status::Waiting(Wait::NoReport),
        Status::Stopped(Stop::StartRefused),
        Status::Stopped(Stop::Lost),
        Status::Stopped(Stop::GaveUp),
        Status::Done,
        Status::Cancelled,
        Status::Skipped,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Status::Pending => "pending",
            Status::Ready => "ready",
            Status::Starting => "starting",
            Status::Running => "running",
            Status::Background => "background",
            Status::Waiting(Wait::Asks) => "asks",
            Status::Waiting(Wait::Held) => "held",
            Status::Waiting(Wait::NoTurnYet) => "no_turn_yet",
            Status::Waiting(Wait::Blocked) => "blocked",
            Status::Waiting(Wait::NeedsReview) => "needs_review",
            Status::Waiting(Wait::NoReport) => "no_report",
            Status::Stopped(Stop::StartRefused) => "start_refused",
            Status::Stopped(Stop::Lost) => "lost",
            Status::Stopped(Stop::GaveUp) => "gave_up",
            Status::Done => "done",
            Status::Cancelled => "cancelled",
            Status::Skipped => "skipped",
        }
    }

    pub fn parse(s: &str) -> Option<Status> {
        Status::ALL.into_iter().find(|st| st.word() == s)
    }

    pub fn is_final(self) -> bool {
        matches!(self, Status::Done | Status::Cancelled | Status::Skipped)
    }

    pub fn satisfies_deps(self) -> bool {
        matches!(self, Status::Done | Status::Skipped)
    }

    pub fn holds_active(self) -> bool {
        matches!(self, Status::Starting | Status::Running)
    }

    pub fn holds_open(self) -> bool {
        matches!(self, Status::Starting | Status::Running | Status::Background | Status::Waiting(_))
    }

    pub fn holds_needs(self) -> bool {
        matches!(self, Status::Starting | Status::Running | Status::Background | Status::Waiting(Wait::Asks))
    }

    pub fn for_person(self) -> bool {
        matches!(self, Status::Waiting(_) | Status::Stopped(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: ItemId,
    pub spec: Spec,
    pub by: String,
    pub by_grade: Grade,
    pub status: Status,
    pub added_ms: Ms,
    pub since_ms: Ms,
    pub attempts: u32,
    pub token: Option<u64>,
    pub task: Option<String>,
    pub branch: Option<String>,
    pub host_used: Option<String>,
    pub why: String,
    pub approved: bool,
    pub held: Option<Grade>,
    pub version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brake {
    pub grade: Grade,
    pub by: String,
    pub reason: String,
    pub at_ms: Ms,
}

pub const STOP_REASON: &str = "stop";

impl Brake {
    pub fn is_stop(&self) -> bool {
        self.reason == STOP_REASON
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub id: u64,
    pub resource: String,
    pub units: u32,
    pub item: Option<ItemId>,
    pub pid: u32,
    pub since_ms: Ms,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct State {
    pub items: Vec<Item>,
    pub next_id: u32,
    pub next_token: u64,
    pub next_lease: u64,
    pub brake: Option<Brake>,
    pub leases: Vec<Lease>,
    pub starts_ms: Vec<Ms>,
    pub seq: u64,
}

impl State {
    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn item_mut(&mut self, id: ItemId) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.id == id)
    }

    pub fn deps_done(&self, item: &Item) -> bool {
        item.spec.after.iter().all(|d| self.item(*d).is_some_and(|i| i.status.satisfies_deps()))
    }

    pub fn active(&self, host: Option<&str>) -> u32 {
        self.count(host, |s| s.holds_active())
    }

    pub fn open(&self, host: Option<&str>) -> u32 {
        self.count(host, |s| s.holds_open())
    }

    fn count(&self, host: Option<&str>, f: impl Fn(Status) -> bool) -> u32 {
        let n = self
            .items
            .iter()
            .filter(|i| f(i.status))
            .filter(|i| host.is_none_or(|h| i.host_used.as_deref().unwrap_or(i.spec.host.text()) == h))
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    pub fn used(&self, resource: &str) -> u32 {
        let by_items: u32 = self
            .items
            .iter()
            .filter(|i| i.status.holds_needs())
            .flat_map(|i| i.spec.needs.iter())
            .filter(|n| n.resource == resource)
            .map(|n| n.units)
            .sum();
        let by_leases: u32 = self.leases.iter().filter(|l| l.resource == resource).map(|l| l.units).sum();
        by_items.saturating_add(by_leases)
    }

    pub fn starts_within_hour(&self, now: Ms) -> u32 {
        let n = self.starts_ms.iter().filter(|&&t| t.saturating_add(HOUR_MS) > now).count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    pub active: u32,
    pub open: u32,
    pub per_hour: u32,
    pub resources: Vec<(String, u32)>,
    pub hosts: Vec<(String, u32)>,
    pub start_grace_ms: Ms,
    pub max_attempts: u32,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            active: 3,
            open: 6,
            per_hour: 12,
            resources: vec![("heavy".to_string(), 2)],
            hosts: Vec::new(),
            start_grace_ms: 120_000,
            max_attempts: 3,
        }
    }
}

impl Limits {
    pub fn capacity(&self, resource: &str) -> Option<u32> {
        self.resources.iter().find(|(r, _)| r == resource).map(|&(_, n)| n)
    }

    pub fn host_cap(&self, host: &str) -> Option<u32> {
        self.hosts.iter().find(|(h, _)| h == host).map(|&(_, n)| n)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Add { id: ItemId, spec: Spec, by: String, grade: Grade, at_ms: Ms },
    Edit { id: ItemId, spec: Spec, at_ms: Ms },
    Cancel { id: ItemId, at_ms: Ms },
    Accept { id: ItemId, at_ms: Ms },
    Requeue { id: ItemId, max_attempts: u32, at_ms: Ms },
    Approve { id: ItemId, seen: Option<u64>, at_ms: Ms },
    Hold { id: ItemId, grade: Grade, at_ms: Ms },
    Unhold { id: ItemId, grade: Grade, at_ms: Ms },
    Skip { id: ItemId, at_ms: Ms },
    Pause { grade: Grade, by: String, reason: String, at_ms: Ms },
    Resume { grade: Grade, at_ms: Ms },
    Starting { id: ItemId, token: u64, host: String, at_ms: Ms },
    Started { id: ItemId, token: u64, task: String, branch: String, at_ms: Ms },
    StartRefused { id: ItemId, token: u64, why: String, at_ms: Ms },
    Observed { id: ItemId, status: Status, at_ms: Ms },
    Take { lease: u64, resource: String, units: u32, item: Option<ItemId>, pid: u32, at_ms: Ms },
    Give { lease: u64, at_ms: Ms },
}

impl Op {
    pub fn kind(&self) -> &'static str {
        match self {
            Op::Add { .. } => "add",
            Op::Edit { .. } => "edit",
            Op::Cancel { .. } => "cancel",
            Op::Accept { .. } => "accept",
            Op::Requeue { .. } => "requeue",
            Op::Approve { .. } => "approve",
            Op::Hold { .. } => "hold",
            Op::Unhold { .. } => "unhold",
            Op::Skip { .. } => "skip",
            Op::Pause { .. } => "pause",
            Op::Resume { .. } => "resume",
            Op::Starting { .. } => "starting",
            Op::Started { .. } => "started",
            Op::StartRefused { .. } => "start_refused",
            Op::Observed { .. } => "observed",
            Op::Take { .. } => "take",
            Op::Give { .. } => "give",
        }
    }

    pub fn at_ms(&self) -> Ms {
        match self {
            Op::Add { at_ms, .. }
            | Op::Edit { at_ms, .. }
            | Op::Cancel { at_ms, .. }
            | Op::Accept { at_ms, .. }
            | Op::Requeue { at_ms, .. }
            | Op::Approve { at_ms, .. }
            | Op::Hold { at_ms, .. }
            | Op::Unhold { at_ms, .. }
            | Op::Skip { at_ms, .. }
            | Op::Pause { at_ms, .. }
            | Op::Resume { at_ms, .. }
            | Op::Starting { at_ms, .. }
            | Op::Started { at_ms, .. }
            | Op::StartRefused { at_ms, .. }
            | Op::Observed { at_ms, .. }
            | Op::Take { at_ms, .. }
            | Op::Give { at_ms, .. } => *at_ms,
        }
    }

    pub fn item(&self) -> Option<ItemId> {
        match self {
            Op::Add { id, .. }
            | Op::Edit { id, .. }
            | Op::Cancel { id, .. }
            | Op::Accept { id, .. }
            | Op::Requeue { id, .. }
            | Op::Approve { id, .. }
            | Op::Hold { id, .. }
            | Op::Unhold { id, .. }
            | Op::Skip { id, .. }
            | Op::Starting { id, .. }
            | Op::Started { id, .. }
            | Op::StartRefused { id, .. }
            | Op::Observed { id, .. } => Some(*id),
            Op::Take { item, .. } => *item,
            Op::Pause { .. } | Op::Resume { .. } | Op::Give { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Word {
    Running,
    Verified,
    Blocked,
    NeedsReview,
    NoReport,
    Background,
    Asks,
    Held,
}

impl Word {
    pub const ALL: [Word; 8] = [
        Word::Running,
        Word::Verified,
        Word::Blocked,
        Word::NeedsReview,
        Word::NoReport,
        Word::Background,
        Word::Asks,
        Word::Held,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Word::Running => "running",
            Word::Verified => "verified",
            Word::Blocked => "blocked",
            Word::NeedsReview => "needs_review",
            Word::NoReport => "no_report",
            Word::Background => "background",
            Word::Asks => "asks",
            Word::Held => "held",
        }
    }

    pub fn parse(s: &str) -> Option<Word> {
        Word::ALL.into_iter().find(|w| w.word() == s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Worker {
    NoRecord,
    Gone,
    Alive { word: Word, turns: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub id: ItemId,
    pub worker: Worker,
}
