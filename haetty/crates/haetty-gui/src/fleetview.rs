use std::collections::{HashMap, HashSet, VecDeque};

use haetty_cc::json::Json;
use haetty_cc::orch::WorkerState;
use haetty_core::Cell;
use haetty_proto::query::Task;
use haetty_proto::wire::{Attention, ProgramState, SessionInfo, SessionState};

use crate::cli::json_str;
use crate::ui::{blank, fit, put, width, Greys};

pub const EVERY_MS: u64 = 2000;
pub const GIVE_UP_MS: u64 = 5000;
pub const MAX_ROWS: usize = 200;
const WHY_MAX: usize = 160;
const WORD_W: usize = 12;

#[cfg(test)]
thread_local! {
    pub static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Asks,
    NeedsReview,
    Blocked,
    Running,
    Background,
    NoReport,
    Verified,
    Ended,
}

impl State {
    pub fn key(self) -> &'static str {
        match self {
            State::Asks => "asks",
            State::NeedsReview => "needs_review",
            State::Blocked => "blocked",
            State::Running => "running",
            State::Background => "background",
            State::NoReport => "no_report",
            State::Verified => "verified",
            State::Ended => "ended",
        }
    }

    pub fn parse(key: &str) -> Option<State> {
        [
            State::Asks,
            State::NeedsReview,
            State::Blocked,
            State::Running,
            State::Background,
            State::NoReport,
            State::Verified,
            State::Ended,
        ]
        .into_iter()
        .find(|s| s.key() == key)
    }

    pub fn word(self) -> &'static str {
        match self {
            State::Asks => "asks you",
            State::NeedsReview => "needs review",
            State::Blocked => "blocked",
            State::Running => "working",
            State::Background => "background",
            State::NoReport => "idle",
            State::Verified => "done",
            State::Ended => "ended",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            State::Asks => "?",
            State::NeedsReview => "◇",
            State::Blocked => "✗",
            State::Running => "…",
            State::Background => "◌",
            State::NoReport => "–",
            State::Verified => "✓",
            State::Ended => "·",
        }
    }

    pub fn waiting(self) -> bool {
        matches!(self, State::Asks | State::NeedsReview)
    }
}

pub fn program_state(state: ProgramState) -> State {
    match state {
        ProgramState::Asking => State::Asks,
        ProgramState::Working => State::Running,
        ProgramState::Waiting => State::NoReport,
        ProgramState::Done => State::Verified,
        ProgramState::Error => State::Blocked,
    }
}

pub fn state_of(s: Option<&SessionInfo>, asked: bool) -> State {
    let alive = s.is_some_and(|s| s.state == SessionState::Running);
    if alive && (asked || s.is_some_and(|s| s.attention == Attention::Ask)) {
        return State::Asks;
    }
    if let Some(mark) = s.filter(|_| alive).filter(|s| !claude_state(s)).and_then(|s| s.program_mark) {
        return program_state(mark.state);
    }
    match crate::coord::task_state(s) {
        WorkerState::Running => State::Running,
        WorkerState::Verified => State::Verified,
        WorkerState::Blocked => State::Blocked,
        WorkerState::NeedsReview => State::NeedsReview,
        WorkerState::Background => State::Background,
        WorkerState::NoReport if alive => State::NoReport,
        WorkerState::NoReport => State::Ended,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub session: String,
    pub task: String,
    pub title: String,
    pub state: State,
    pub why: String,
    pub cwd: String,
    pub question: String,
    pub summary: String,
    pub observable: bool,
    pub program: String,
    pub queue: String,
    pub hint: String,
}

impl Row {
    pub fn waiting(&self) -> bool {
        self.state.waiting() || !self.queue.is_empty()
    }

    pub fn glyph(&self) -> &'static str {
        if self.queue.is_empty() || self.state == State::Asks {
            self.state.glyph()
        } else {
            State::NeedsReview.glyph()
        }
    }

    fn word(&self) -> &str {
        if self.id.is_empty() {
            self.state.word()
        } else {
            "queue"
        }
    }

    pub fn id(&self) -> String {
        if !self.id.is_empty() {
            self.id.clone()
        } else if self.task.is_empty() {
            self.session.clone()
        } else {
            format!("task:{}", self.task)
        }
    }

    pub fn tab(session: &str, title: &str, state: State, cwd: &str) -> Row {
        Row {
            id: String::new(),
            session: session.into(),
            task: String::new(),
            title: title.into(),
            state,
            why: String::new(),
            cwd: cwd.into(),
            question: String::new(),
            summary: String::new(),
            observable: true,
            program: String::new(),
            queue: String::new(),
            hint: String::new(),
        }
    }
}

fn claude_state(s: &SessionInfo) -> bool {
    !s.claude_session.is_empty() || s.attention != Attention::None || s.report.is_some()
}

fn is_claude(s: &SessionInfo) -> bool {
    claude_state(s) || s.program_mark.is_some()
}

fn cut(text: &str) -> String {
    let line = haetty_cc::msg::first_line(text);
    if line.chars().count() <= WHY_MAX {
        return line;
    }
    let mut s: String = line.chars().take(WHY_MAX - 1).collect();
    s.push('…');
    s
}

fn summary_of(s: Option<&SessionInfo>, t: Option<&Task>) -> String {
    let mut parts = vec![];
    if let Some(r) = s.and_then(|s| s.report.as_ref()) {
        for (k, v) in [("artifact", &r.artifact.0), ("blockers", &r.blockers.0), ("next", &r.next_action.0)] {
            let l = cut(v);
            if !l.is_empty() {
                parts.push(format!("{k}: {l}"));
            }
        }
    }
    if parts.is_empty() {
        if let Some(t) = t {
            return cut(&t.briefing);
        }
    }
    parts.join(" · ")
}

fn make(s: Option<&SessionInfo>, t: Option<&Task>, asks: &HashMap<String, String>) -> Row {
    let question = s.and_then(|s| asks.get(&s.id)).cloned();
    let state = state_of(s, question.is_some());
    let title = t
        .map(|t| t.title.clone())
        .or_else(|| s.map(|s| s.title.clone()))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "(no title)".into());
    let why = match (state, s.and_then(|s| s.report.as_ref())) {
        (State::Blocked, Some(r)) => cut(&r.blockers.0),
        _ => String::new(),
    };
    Row {
        id: String::new(),
        session: s.map(|s| s.id.clone()).unwrap_or_default(),
        task: t.map(|t| t.id.clone()).unwrap_or_default(),
        title,
        state,
        why,
        cwd: s.map(|s| s.cwd.clone()).or_else(|| t.map(|t| t.worktree.clone())).unwrap_or_default(),
        question: question.unwrap_or_default(),
        summary: summary_of(s, t),
        observable: s.is_none_or(|s| s.observable),
        program: s
            .filter(|s| !claude_state(s))
            .and_then(|s| s.program_mark)
            .map(|m| m.program.name().to_string())
            .unwrap_or_default(),
        queue: String::new(),
        hint: String::new(),
    }
}

pub fn rows(sessions: &[SessionInfo], tasks: &[Task], asks: &HashMap<String, String>) -> Vec<Row> {
    let mut out = vec![];
    let mut used = HashSet::new();
    for t in tasks {
        let s = crate::coord::task_session(t, sessions);
        if let Some(s) = s {
            used.insert(s.id.clone());
        }
        out.push(make(s, Some(t), asks));
    }
    for s in sessions.iter().filter(|s| !used.contains(&s.id) && s.state == SessionState::Running && is_claude(s)) {
        out.push(make(Some(s), None, asks));
    }
    sort(&mut out);
    out
}

pub fn sort(rows: &mut [Row]) {
    rows.sort_by(|a, b| (!a.waiting(), a.state, &a.title, a.id()).cmp(&(!b.waiting(), b.state, &b.title, b.id())));
}

pub fn observable_only(mut rows: Vec<Row>) -> Vec<Row> {
    rows.retain(|r| r.observable);
    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Local,
    Connected,
    AsOf(u64),
    Unknown,
    Tabs,
}

impl Link {
    fn key(self) -> &'static str {
        match self {
            Link::Local => "local",
            Link::Connected => "connected",
            Link::AsOf(_) => "as_of",
            Link::Unknown => "unknown",
            Link::Tabs => "tabs",
        }
    }

    fn live(self) -> bool {
        matches!(self, Link::Local | Link::Connected | Link::Tabs)
    }
}

pub fn clock(ms: u64) -> String {
    let s = (ms / 1000) % 86_400;
    format!("{:02}:{:02} UTC", s / 3600, s % 3600 / 60)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    pub host: Option<String>,
    pub name: String,
    pub link: Link,
    pub protocol: u32,
    pub rows: Vec<Row>,
    pub more: usize,
    pub not_now: Option<String>,
    pub unreached: Option<String>,
}

impl Machine {
    pub fn new(host: Option<String>, link: Link, protocol: u32, mut rows: Vec<Row>) -> Machine {
        let more = rows.len().saturating_sub(MAX_ROWS);
        rows.truncate(MAX_ROWS);
        let name = match &host {
            None => "this machine".to_string(),
            Some(h) => crate::hosts::short(h).to_string(),
        };
        Machine { host, name, link, protocol, rows, more, not_now: None, unreached: None }
    }

    pub fn unreached(name: &str, text: String) -> Machine {
        let mut m = Machine::new(Some(name.to_string()), Link::Unknown, 0, vec![]);
        m.unreached = Some(text);
        m
    }

    pub fn with_not_now(mut self, reason: Option<String>) -> Machine {
        self.not_now = reason;
        self
    }

    fn note(&self) -> Option<String> {
        self.not_now.as_ref().map(|r| format!("{}: not now ({r})", self.name))
    }

    fn heading(&self) -> String {
        if let Some(t) = &self.unreached {
            return format!("{} · {t}", self.name);
        }
        let state = match self.link {
            Link::Local => String::new(),
            Link::Connected => " · connected".into(),
            Link::AsOf(ms) => format!(" · as of {}", clock(ms)),
            Link::Unknown => " · not connected, no list yet".into(),
            Link::Tabs => " · no daemon: open tabs only".into(),
        };
        let protocol = if self.protocol > 0 && self.link != Link::Tabs {
            format!(" · protocol {}", self.protocol)
        } else {
            String::new()
        };
        let n = self.rows.len() + self.more;
        format!("{}{state}{protocol} · {n} {}", self.name, if n == 1 { "row" } else { "rows" })
    }
}

fn row_json(r: &Row, why: bool) -> String {
    let why = if why { r.why.as_str() } else { "" };
    let program = if r.program.is_empty() { String::new() } else { format!(r#","program":{}"#, json_str(&r.program)) };
    format!(
        r#"{{"session":{},"task":{},"title":{},"state":{},"why":{},"cwd":{}{program}}}"#,
        json_str(&r.session),
        json_str(&r.task),
        json_str(&r.title),
        json_str(r.state.key()),
        json_str(why),
        json_str(&r.cwd)
    )
}

fn rows_json(m: &Machine, why: bool) -> String {
    m.rows.iter().map(|r| row_json(r, why)).collect::<Vec<_>>().join(",")
}

fn opt_json(v: Option<&str>) -> String {
    v.map_or("null".into(), json_str)
}

pub fn waiting(machines: &[Machine]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    for (mi, m) in machines.iter().enumerate().filter(|(_, m)| m.link.live()) {
        for (ri, _) in m.rows.iter().enumerate().filter(|(_, r)| r.waiting()) {
            out.push((mi, ri));
        }
    }
    out
}

pub fn json(machines: &[Machine]) -> String {
    json_with(machines, None)
}

pub fn json_with(machines: &[Machine], unreached: Option<&str>) -> String {
    let hosts: Vec<String> = machines
        .iter()
        .map(|m| {
            let as_of = match m.link {
                Link::AsOf(ms) => ms.to_string(),
                _ => "null".into(),
            };
            let name = if m.host.is_none() { "local" } else { m.name.as_str() };
            format!(
                r#"{{"name":{},"host":{},"state":"{}","as_of":{as_of},"protocol":{},"workers":[{}],"more":{},"not_now":{}}}"#,
                json_str(name),
                opt_json(m.host.as_deref()),
                m.link.key(),
                m.protocol,
                rows_json(m, true),
                m.more,
                opt_json(m.not_now.as_deref())
            )
        })
        .collect();
    let waits: Vec<String> = waiting(machines)
        .into_iter()
        .map(|(mi, ri)| {
            let (m, r) = (&machines[mi], &machines[mi].rows[ri]);
            format!(
                r#"{{"host":{},"session":{},"task":{},"title":{},"state":{}}}"#,
                opt_json(m.host.as_deref()),
                json_str(&r.session),
                json_str(&r.task),
                json_str(&r.title),
                json_str(r.state.key())
            )
        })
        .collect();
    let extra = unreached.map(|u| format!(r#","tailnet_unreached":{u}"#)).unwrap_or_default();
    format!(r#"{{"hosts":[{}],"waiting":[{}]{extra}}}"#, hosts.join(","), waits.join(","))
}

pub fn file_text(m: &Machine, at: u64, connected: bool) -> String {
    format!(
        r#"{{"host":{},"as_of":{at},"connected":{connected},"protocol":{},"workers":[{}],"more":{}}}"#,
        opt_json(m.host.as_deref()),
        m.protocol,
        rows_json(m, false),
        m.more
    )
}

pub const HEARTBEAT_MS: u64 = 30_000;
pub const FRESH_MS: u64 = 75_000;

pub fn from_file(text: &str, now: Option<u64>) -> Option<Machine> {
    let j = Json::parse(text).ok()?;
    let host = j.get("host")?.str()?.to_string();
    let at = j.get("as_of")?.num()? as u64;
    let protocol = j.get("protocol").and_then(Json::num).unwrap_or(0.0) as u32;
    let text = |r: &Json, k: &str| r.get(k).and_then(Json::str).unwrap_or("").to_string();
    let rows = j
        .get("workers")?
        .arr()?
        .iter()
        .filter_map(|r| {
            Some(Row {
                id: String::new(),
                session: text(r, "session"),
                task: text(r, "task"),
                title: text(r, "title"),
                state: State::parse(r.get("state")?.str()?)?,
                why: String::new(),
                cwd: text(r, "cwd"),
                question: String::new(),
                summary: String::new(),
                observable: true,
                program: text(r, "program"),
                queue: String::new(),
                hint: String::new(),
            })
        })
        .collect();
    let flag = j.get("connected").and_then(Json::bool).unwrap_or(false);
    let fresh = now.is_some_and(|n| n.saturating_sub(at) <= FRESH_MS);
    let link = if flag && fresh { Link::Connected } else { Link::AsOf(at) };
    let mut m = Machine::new(Some(host), link, protocol, rows);
    m.more = j.get("more").and_then(Json::num).unwrap_or(0.0) as usize;
    Some(m)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub host: Option<String>,
    pub session: String,
    pub task: String,
    pub hint: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    Go(Target),
    New(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sel {
    Waiting,
    Head(Option<String>),
    Row(Option<String>, String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Waiting,
    Gap,
    Head(usize),
    Row(usize, usize),
    More(usize),
    Empty(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Tasks,
    Sessions,
    Procs(String),
}

impl What {
    pub fn name(&self) -> &'static str {
        match self {
            What::Tasks => "tasks",
            What::Sessions => "sessions",
            What::Procs(_) => "processes",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub host: Option<String>,
    pub what: What,
}

#[derive(Default)]
struct Slot {
    cur: Option<(What, u64)>,
    queue: VecDeque<What>,
    cycle_at: Option<u64>,
}

pub struct FleetView {
    machines: Vec<Machine>,
    sel: Sel,
    scroll: usize,
    folded: HashSet<Option<String>>,
    procs: HashMap<(Option<String>, String), u32>,
    note: Option<String>,
    wait_at: usize,
    told: Option<(usize, usize)>,
    slots: HashMap<Option<String>, Slot>,
    pub reads: u32,
}

impl FleetView {
    pub fn new(machines: Vec<Machine>) -> FleetView {
        let mut v = FleetView {
            machines: vec![],
            sel: Sel::Waiting,
            scroll: 0,
            folded: HashSet::new(),
            procs: HashMap::new(),
            note: None,
            wait_at: 0,
            told: None,
            slots: HashMap::new(),
            reads: 0,
        };
        v.set_machines(machines);
        v
    }

    pub fn machines(&self) -> &[Machine] {
        &self.machines
    }

    pub fn set_machines(&mut self, machines: Vec<Machine>) {
        self.machines = machines;
        let waits = waiting(&self.machines).len();
        if waits > 0 {
            self.wait_at %= waits;
        } else {
            self.wait_at = 0;
        }
        if !self.valid(&self.sel) {
            self.sel = self.first();
        }
        let live: HashSet<(Option<String>, String)> = self
            .machines
            .iter()
            .filter(|m| m.link.live())
            .flat_map(|m| {
                m.rows
                    .iter()
                    .filter(|r| r.state != State::Ended && !r.session.is_empty())
                    .map(|r| (m.host.clone(), r.session.clone()))
            })
            .collect();
        self.procs.retain(|k, _| live.contains(k));
    }

    fn first(&self) -> Sel {
        self.lines().iter().find_map(|l| self.sel_of(l)).unwrap_or(Sel::Waiting)
    }

    fn valid(&self, sel: &Sel) -> bool {
        self.lines().iter().any(|l| self.sel_of(l).as_ref() == Some(sel))
    }

    fn lines(&self) -> Vec<Line> {
        let mut v = vec![Line::Waiting];
        for (mi, m) in self.machines.iter().enumerate() {
            v.push(Line::Gap);
            v.push(Line::Head(mi));
            if self.folded.contains(&m.host) {
                continue;
            }
            if m.unreached.is_some() {
                continue;
            }
            if m.rows.is_empty() {
                v.push(Line::Empty(mi));
            }
            v.extend((0..m.rows.len()).map(|ri| Line::Row(mi, ri)));
            if m.more > 0 {
                v.push(Line::More(mi));
            }
        }
        v
    }

    fn sel_of(&self, l: &Line) -> Option<Sel> {
        match l {
            Line::Waiting if !waiting(&self.machines).is_empty() => Some(Sel::Waiting),
            Line::Head(mi) => Some(Sel::Head(self.machines[*mi].host.clone())),
            Line::Row(mi, ri) => {
                let m = &self.machines[*mi];
                Some(Sel::Row(m.host.clone(), m.rows[*ri].id()))
            }
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn selected(&self) -> &Sel {
        &self.sel
    }

    pub fn count(&self) -> usize {
        self.machines.iter().map(|m| m.rows.len()).sum()
    }

    fn pickable(&self) -> Vec<Sel> {
        self.lines().iter().filter_map(|l| self.sel_of(l)).collect()
    }

    fn target_of(&self, sel: &Sel) -> Option<Target> {
        match sel {
            Sel::Waiting => {
                let w = waiting(&self.machines);
                let (mi, ri) = *w.get(self.wait_at)?;
                self.target_at(mi, ri)
            }
            Sel::Head(h) => {
                Some(Target { host: h.clone(), session: String::new(), task: String::new(), hint: String::new() })
            }
            Sel::Row(h, id) => {
                let m = self.machines.iter().find(|m| m.host == *h)?;
                let ri = m.rows.iter().position(|r| r.id() == *id)?;
                self.target_at(self.machines.iter().position(|x| x.host == *h)?, ri)
            }
        }
    }

    fn target_at(&self, mi: usize, ri: usize) -> Option<Target> {
        let m = self.machines.get(mi)?;
        let r = m.rows.get(ri)?;
        Some(Target { host: m.host.clone(), session: r.session.clone(), task: r.task.clone(), hint: r.hint.clone() })
    }

    pub fn key(&mut self, key: &str, rows: usize) -> Key {
        self.note = None;
        let pick = self.pickable();
        let at = pick.iter().position(|s| *s == self.sel).unwrap_or(0);
        let last = pick.len().saturating_sub(1);
        let to = |i: usize| pick.get(i).cloned();
        let moved = match key {
            "escape" | "q" => return Key::Close,
            "down" | "j" => to((at + 1).min(last)),
            "up" | "k" => to(at.saturating_sub(1)),
            "home" => to(0),
            "end" => to(last),
            "pagedown" => to((at + rows.max(1)).min(last)),
            "pageup" => to(at.saturating_sub(rows.max(1))),
            "enter" => {
                return match self.target_of(&self.sel) {
                    Some(t) => Key::Go(t),
                    None => Key::Stay,
                };
            }
            "n" => match self.new_tab_on() {
                Ok(host) => return Key::New(host),
                Err(why) => {
                    self.note = Some(why);
                    None
                }
            },
            "w" => {
                self.wait_at += 1;
                self.set_machines(self.machines.clone());
                None
            }
            "s" => {
                self.note = Some(self.summary());
                None
            }
            "z" => {
                self.fold();
                None
            }
            _ => None,
        };
        if let Some(s) = moved {
            self.sel = s;
        }
        self.follow(rows);
        Key::Stay
    }

    fn new_tab_on(&self) -> Result<String, String> {
        let Some(host) = self.target_of(&self.sel).and_then(|t| t.host) else {
            return Err("n opens a tab on another machine: select one first".into());
        };
        let m = self.machines.iter().find(|m| m.host.as_ref() == Some(&host));
        match m {
            Some(m) if m.link == Link::Connected && m.unreached.is_none() => Ok(host),
            Some(m) if m.link == Link::Tabs => Err(format!("{} has no daemon", crate::hosts::short(&host))),
            _ => Err(format!("{} is not connected", crate::hosts::short(&host))),
        }
    }

    fn summary(&self) -> String {
        let row = match &self.sel {
            Sel::Row(h, id) => {
                self.machines.iter().find(|m| m.host == *h).and_then(|m| m.rows.iter().find(|r| r.id() == *id))
            }
            Sel::Waiting => {
                let (mi, ri) = waiting(&self.machines).get(self.wait_at).copied().unwrap_or((0, 0));
                self.machines.get(mi).and_then(|m| m.rows.get(ri))
            }
            Sel::Head(_) => None,
        };
        match row {
            Some(r) if !r.summary.is_empty() => r.summary.clone(),
            Some(r) if !r.question.is_empty() => format!("asks: {}", r.question),
            Some(r) if !r.hint.is_empty() => r.hint.clone(),
            Some(_) => "no summary is kept for this row".into(),
            None => "select a session or worker first".into(),
        }
    }

    fn fold(&mut self) {
        let host = match &self.sel {
            Sel::Waiting => return,
            Sel::Head(h) | Sel::Row(h, _) => h.clone(),
        };
        if !self.folded.remove(&host) {
            self.folded.insert(host.clone());
            self.sel = Sel::Head(host);
        }
    }

    fn follow(&mut self, rows: usize) {
        let rows = rows.max(1);
        let Some(at) = self.sel_index() else { return };
        if at < self.scroll {
            self.scroll = at;
        } else if at >= self.scroll + rows {
            self.scroll = at + 1 - rows;
        }
    }

    fn sel_index(&self) -> Option<usize> {
        self.lines().iter().position(|l| self.sel_of(l).as_ref() == Some(&self.sel))
    }

    fn running(&self, host: &Option<String>) -> Vec<String> {
        let Some(m) = self.machines.iter().find(|m| m.host == *host) else { return vec![] };
        m.rows.iter().filter(|r| !r.session.is_empty() && r.state != State::Ended).map(|r| r.session.clone()).collect()
    }

    pub fn plan(&mut self, now: u64, up: &[Option<String>]) -> Vec<Ask> {
        let mut out = vec![];
        self.slots.retain(|h, _| up.contains(h));
        for h in up {
            let slot = self.slots.entry(h.clone()).or_default();
            if slot.cur.as_ref().is_some_and(|(_, at)| now >= at + GIVE_UP_MS) {
                slot.cur = None;
            }
            if slot.cur.is_some() {
                continue;
            }
            if slot.queue.is_empty() {
                if slot.cycle_at.is_some_and(|c| now < c + EVERY_MS) {
                    continue;
                }
                slot.cycle_at = Some(now);
                slot.queue.push_back(What::Tasks);
                slot.queue.push_back(What::Sessions);
            }
            if let Some(what) = slot.queue.pop_front() {
                slot.cur = Some((what.clone(), now));
                self.reads += 1;
                #[cfg(test)]
                ASKED.with(|c| c.set(c.get() + 1));
                out.push(Ask { host: h.clone(), what });
            }
        }
        out
    }

    pub fn done(&mut self, host: &Option<String>, what: &What) -> bool {
        let running = if *what == What::Sessions { self.running(host) } else { vec![] };
        match self.slots.get_mut(host) {
            Some(slot) if slot.cur.as_ref().is_some_and(|(w, _)| w == what) => {
                slot.cur = None;
                slot.queue.extend(running.into_iter().map(What::Procs));
                true
            }
            _ => false,
        }
    }

    pub fn changed_summary(&mut self) -> Option<String> {
        let now = (self.count(), waiting(&self.machines).len());
        if self.told == Some(now) {
            return None;
        }
        self.told = Some(now);
        Some(format!("fleet: {} row(s), {} waiting", now.0, now.1))
    }

    pub fn note(&mut self, text: String) {
        self.note = Some(text);
    }

    pub fn next_ms(&self, now: u64) -> u64 {
        self.slots
            .values()
            .map(|s| match (&s.cur, s.queue.is_empty()) {
                (Some((_, at)), _) => at + GIVE_UP_MS,
                (None, false) => now,
                (None, true) => s.cycle_at.map_or(now, |c| c + EVERY_MS),
            })
            .min()
            .unwrap_or(now + EVERY_MS)
    }

    pub fn set_procs(&mut self, host: &Option<String>, session: &str, n: Option<u32>) -> bool {
        let key = (host.clone(), session.to_string());
        match n {
            Some(n) => self.procs.insert(key, n) != Some(n),
            None => self.procs.remove(&key).is_some(),
        }
    }

    fn waiting_text(&self) -> String {
        let w = waiting(&self.machines);
        let Some((mi, ri)) = w.get(self.wait_at).copied() else { return "Waiting for you · nothing".into() };
        let (m, r) = (&self.machines[mi], &self.machines[mi].rows[ri]);
        let more = if w.len() > 1 { format!(" · w: next ({}/{})", self.wait_at + 1, w.len()) } else { String::new() };
        if !r.id.is_empty() {
            return format!("Waiting for you · {} · {}: {}{more}", w.len(), m.name, r.title);
        }
        format!(
            "Waiting for you · {} · {}: {} ({}){more}",
            w.len(),
            m.name,
            r.title,
            if r.queue.is_empty() { r.state.word() } else { &r.queue }
        )
    }

    fn head_parts(&self, mi: usize) -> (String, Option<String>) {
        let m = &self.machines[mi];
        (format!("{} {}", if self.folded.contains(&m.host) { "▸" } else { "▾" }, m.heading()), m.note())
    }

    fn row_text(&self, m: &Machine, r: &Row) -> String {
        let known = r.queue.is_empty() || !r.id.is_empty() || r.queue == r.state.word();
        let first = if known { String::new() } else { format!("{} · ", r.queue) };
        let mut t = format!("  {} {:<WORD_W$} {first}{}", r.glyph(), r.word(), r.title);
        if !r.program.is_empty() {
            t.push_str(&format!(" · {}", r.program));
        }
        if let Some(n) = self.procs.get(&(m.host.clone(), r.session.clone())) {
            t.push_str(&format!(" · {n} proc"));
        }
        if !r.question.is_empty() {
            t.push_str(&format!(" · asks: {}", r.question));
        } else if !r.why.is_empty() {
            t.push_str(&format!(" · why: {}", r.why));
        }
        t
    }

    fn line_text(&self, l: &Line) -> String {
        match l {
            Line::Waiting => self.waiting_text(),
            Line::Gap => String::new(),
            Line::Head(mi) => match self.head_parts(*mi) {
                (h, Some(n)) => format!("{h}  {n}"),
                (h, None) => h,
            },
            Line::Row(mi, ri) => self.row_text(&self.machines[*mi], &self.machines[*mi].rows[*ri]),
            Line::More(mi) => format!("  … {} more not shown", self.machines[*mi].more),
            Line::Empty(mi) => match self.machines[*mi].link {
                Link::AsOf(_) | Link::Unknown => "  nothing listed; it is not connected".into(),
                _ => "  no session or worker".into(),
            },
        }
    }

    fn head(&self) -> String {
        let n = self.machines.iter().filter(|m| m.unreached.is_none()).count();
        format!("Fleet · {n} machine{} · {} rows", if n == 1 { "" } else { "s" }, self.count())
    }

    pub fn plain(machines: &[Machine]) -> String {
        let mut out = String::new();
        for m in machines {
            match m.note() {
                Some(n) => out.push_str(&format!("{}  {n}\n", m.heading())),
                None => out.push_str(&format!("{}\n", m.heading())),
            }
            for r in &m.rows {
                let why = if r.why.is_empty() { String::new() } else { format!(" · why: {}", r.why) };
                let program = if r.program.is_empty() { String::new() } else { format!(" · {}", r.program) };
                out.push_str(&format!("  {} {:<WORD_W$} {}{program}{why}\n", r.state.glyph(), r.state.word(), r.title));
            }
            if m.more > 0 {
                out.push_str(&format!("  … {} more not shown\n", m.more));
            }
        }
        out.trim_end().to_string()
    }

    #[cfg(test)]
    pub fn list(&self) -> Vec<String> {
        self.lines().iter().map(|l| self.line_text(l)).collect()
    }

    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut out = vec![vec![blank(g.normal, g.bg); w]; h];
        let inner = w.saturating_sub(4);
        text(&mut out, 0, &self.head(), g.strong, true, g, inner);
        text(
            &mut out,
            1,
            "↑/↓ select · Enter goes there · s summary · z fold · w next waiting · n new tab · Esc",
            g.dim,
            false,
            g,
            inner,
        );
        if let Some(n) = &self.note {
            text(&mut out, 2, n, g.normal, false, g, inner);
        }
        let room = h.saturating_sub(4);
        let lines = self.lines();
        let cur = self.sel_index();
        let mut start = self.scroll.min(lines.len().saturating_sub(room));
        if let Some(c) = cur {
            if c < start {
                start = c;
            } else if c >= start + room {
                start = c + 1 - room;
            }
        }
        for (i, l) in lines.iter().enumerate().skip(start).take(room) {
            let y = 3 + i - start;
            let sel = cur == Some(i);
            let (fg, bold) = match l {
                Line::Head(_) => (g.strong, true),
                Line::Waiting => (if waiting(&self.machines).is_empty() { g.dim } else { g.strong }, true),
                Line::Row(mi, ri) if self.machines[*mi].rows[*ri].waiting() => (g.strong, sel),
                Line::Row(mi, ri) => match self.machines[*mi].rows[*ri].state {
                    State::Ended => (g.dim, sel),
                    _ => (if sel { g.strong } else { g.normal }, sel),
                },
                _ => (g.dim, false),
            };
            if sel {
                if let Some(row) = out.get_mut(y) {
                    put(row, 0, "›", g.normal, g.bg, false);
                }
            }
            if let Line::Head(mi) = l {
                let (head, note) = self.head_parts(*mi);
                text(&mut out, y, &head, fg, bold, g, inner);
                if let (Some(n), Some(row)) = (note, out.get_mut(y)) {
                    let x = 2 + width(&fit(&head, inner)) + 2;
                    let room = (2 + inner).saturating_sub(x);
                    if room > 0 {
                        put(row, x, &fit(&n, room), g.dim, g.bg, false);
                    }
                }
                continue;
            }
            let t = self.line_text(l);
            text(&mut out, y, &t, fg, bold, g, inner);
        }
        out
    }
}

fn text(rows: &mut [Vec<Cell>], y: usize, t: &str, fg: haetty_core::Rgb, bold: bool, g: Greys, inner: usize) {
    if let Some(row) = rows.get_mut(y) {
        put(row, 2, &fit(t, inner), fg, g.bg, bold);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{ProgramKind, ProgramMark, ProgramSource, Secret, WorkerReport};

    fn info(id: &str, attention: Attention, busy: bool) -> SessionInfo {
        let mut s = SessionInfo::reduced(id.into());
        s.title = format!("tab {id}");
        s.cwd = format!("/w/{id}");
        s.state = SessionState::Running;
        s.claude_session = format!("c-{id}");
        s.attention = attention;
        s.busy = busy;
        s.observable = true;
        s
    }

    fn task(id: &str, title: &str, session: &str) -> Task {
        Task { id: id.into(), title: title.into(), session: session.into(), ..Task::default() }
    }

    fn reported(id: &str, status: &str, blockers: &str) -> SessionInfo {
        let mut s = info(id, Attention::None, false);
        s.report = Some(WorkerReport {
            status: status.into(),
            blockers: Secret(blockers.into()),
            evidence: Secret("cargo test: 3 passed".into()),
            ..WorkerReport::default()
        });
        s
    }

    fn local(rows: Vec<Row>) -> Machine {
        Machine::new(None, Link::Local, 29, rows)
    }

    fn pauli(link: Link, rows: Vec<Row>) -> Machine {
        Machine::new(Some("kim@pauli".into()), link, 29, rows)
    }

    fn marked() -> Machine {
        pauli(Link::Connected, vec![]).with_not_now(Some("a worker did not start: t7".into()))
    }

    fn program_session(id: &str, kind: ProgramKind, state: ProgramState) -> SessionInfo {
        let mut s = SessionInfo::reduced(id.into());
        s.title = format!("tab {id}");
        s.cwd = format!("/w/{id}");
        s.state = SessionState::Running;
        s.observable = true;
        s.program_mark = Some(ProgramMark { program: kind, state, source: ProgramSource::Hooks, since_ms: 5 });
        s
    }

    #[test]
    fn a_program_session_is_listed_like_a_claude_session_with_its_state_mapped() {
        let cases = [
            (ProgramState::Asking, State::Asks),
            (ProgramState::Working, State::Running),
            (ProgramState::Waiting, State::NoReport),
            (ProgramState::Done, State::Verified),
            (ProgramState::Error, State::Blocked),
        ];
        for (state, want) in cases {
            let s = program_session("p1", ProgramKind::Codex, state);
            assert_eq!(state_of(Some(&s), false), want, "{state:?}");
            let rows = rows(&[s], &[], &HashMap::new());
            assert_eq!(rows.len(), 1, "{state:?}");
            assert_eq!((rows[0].state, rows[0].program.as_str()), (want, "codex"));
        }
        let mut ended = program_session("p2", ProgramKind::Agy, ProgramState::Asking);
        ended.state = SessionState::Exited { code: Some(0) };
        assert_eq!(state_of(Some(&ended), false), State::Ended);
        let plain = SessionInfo::reduced("p3".into());
        assert!(rows(&[plain], &[], &HashMap::new()).is_empty(), "a tab with no state is still not listed");
    }

    #[test]
    fn a_claude_state_wins_over_a_program_mark_and_a_claude_row_has_no_program() {
        let mut both = info("c1", Attention::None, true);
        both.program_mark = Some(ProgramMark {
            program: ProgramKind::Agy,
            state: ProgramState::Done,
            source: ProgramSource::Hooks,
            since_ms: 1,
        });
        let r = &rows(&[both], &[], &HashMap::new())[0];
        assert_eq!((r.state, r.program.as_str()), (State::Running, ""));
        let json = rows_json(&local(vec![r.clone()]), true);
        assert!(!json.contains("program"), "{json}");
    }

    #[test]
    fn a_program_row_carries_its_program_in_the_json_the_file_the_text_and_the_waiting_list() {
        let asking = program_session("p1", ProgramKind::Codex, ProgramState::Asking);
        let working = program_session("p2", ProgramKind::OpenCode, ProgramState::Working);
        let list = rows(&[asking, working], &[], &HashMap::new());
        let m = local(list);
        let j = Json::parse(&json(std::slice::from_ref(&m))).unwrap();
        let workers =
            j.at(&["hosts"]).and_then(Json::arr).unwrap()[0].get("workers").and_then(Json::arr).unwrap().to_vec();
        let programs: Vec<(String, String)> = workers
            .iter()
            .map(|w| {
                let f = |k| w.get(k).and_then(Json::str).unwrap_or("").to_string();
                (f("session"), f("program"))
            })
            .collect();
        assert_eq!(programs, vec![("p1".to_string(), "codex".to_string()), ("p2".to_string(), "opencode".to_string())]);
        let waits = j.get("waiting").and_then(Json::arr).unwrap();
        assert_eq!(waits.len(), 1, "Waiting for you includes an asking program row only");
        assert_eq!(waits[0].get("session").and_then(Json::str), Some("p1"));
        let kept = from_file(&file_text(&pauli(Link::Connected, m.rows.clone()), 1_000, true), Some(1_000)).unwrap();
        assert_eq!(kept.rows.iter().map(|r| r.program.as_str()).collect::<Vec<_>>(), ["codex", "opencode"]);
        let text = FleetView::plain(std::slice::from_ref(&m));
        assert!(text.contains("asks you") && text.contains("· codex") && text.contains("· opencode"), "{text}");
        assert!(FleetView::new(vec![m]).list().iter().any(|l| l.contains("tab p1 · codex")));
    }

    #[test]
    fn a_not_now_mark_follows_the_heading_on_the_same_line_and_nothing_moves() {
        let plain = FleetView::new(vec![local(vec![]), pauli(Link::Connected, vec![])]);
        let with = FleetView::new(vec![local(vec![]), marked()]);
        assert_eq!(plain.list().len(), with.list().len(), "no line is added");
        let head = with.list().into_iter().find(|l| l.contains("pauli")).unwrap();
        assert!(head.ends_with("  pauli: not now (a worker did not start: t7)"), "{head}");
        assert!(plain.list().iter().all(|l| !l.contains("not now")));
        assert!(FleetView::plain(&[marked()])
            .lines()
            .next()
            .unwrap()
            .ends_with("pauli: not now (a worker did not start: t7)"));
        assert!(!FleetView::plain(&[pauli(Link::Connected, vec![])]).contains("not now"));
    }

    #[test]
    fn a_device_that_did_not_answer_is_one_heading_line_with_no_rows_and_no_machine_count() {
        let v = FleetView::new(vec![
            local(vec![]),
            Machine::unreached("laptop", "not allowed · on laptop: haetty tailnet allow winpc".into()),
            Machine::unreached("planck", "no haetty answered on the tailnet".into()),
        ]);
        let list = v.list();
        assert!(list.iter().any(|l| l == "▾ laptop · not allowed · on laptop: haetty tailnet allow winpc"));
        assert!(list.iter().any(|l| l == "▾ planck · no haetty answered on the tailnet"));
        assert_eq!(list.len(), 8);
        assert!(v.head().starts_with("Fleet · 1 machine ·"));
        assert!(!FleetView::plain(&[local(vec![])]).contains("tailnet"));
    }

    #[test]
    fn the_not_now_text_is_dim_and_cut_at_the_width_and_never_moves_the_heading() {
        let g = Greys::from(haetty_core::Rgb { r: 220, g: 220, b: 220 }, haetty_core::Rgb { r: 10, g: 10, b: 10 });
        let v = FleetView::new(vec![marked()]);
        let row_of = |w: usize| -> (Vec<Cell>, usize) {
            let grid = v.draw(w, 8, g);
            let y = (0..grid.len())
                .find(|&y| grid[y].iter().map(|c| c.text.clone()).collect::<String>().contains("pauli"))
                .unwrap();
            (grid[y].clone(), y)
        };
        let (wide, y) = row_of(150);
        let line: String = wide.iter().map(|c| c.text.clone()).collect();
        assert!(line.contains("pauli: not now (a worker did not start: t7)"), "{line}");
        let col = wide.iter().position(|c| c.text == ":").unwrap();
        assert_eq!(wide[col].fg, Some(g.dim));
        assert_eq!(wide[2].fg, Some(g.strong), "the heading keeps its own colour");
        for w in [40usize, 60, 80] {
            let (r, y2) = row_of(w);
            assert_eq!(y2, y, "the heading line keeps its place");
            assert!(r.iter().map(|c| c.text.clone()).collect::<String>().trim_end().chars().count() <= w);
        }
        let (narrow, _) = row_of(40);
        assert!(!narrow
            .iter()
            .map(|c| c.text.clone())
            .collect::<String>()
            .contains("not now (a worker did not start: t7)"));
    }

    #[test]
    fn the_json_has_a_not_now_field_for_each_host() {
        let j = json(&[local(vec![]), marked(), pauli(Link::Connected, vec![])]);
        assert!(j.contains(r#""more":0,"not_now":null}"#), "{j}");
        assert!(j.contains(r#""not_now":"a worker did not start: t7""#), "{j}");
        assert_eq!(j.matches("\"not_now\"").count(), 3);
    }

    #[test]
    fn rows_name_the_state_and_put_what_waits_for_the_person_first() {
        let list = vec![
            info("s1", Attention::None, true),
            info("s2", Attention::Ask, false),
            reported("s3", "blocked", "needs the API key\nsecond line"),
            reported("s4", "verified", ""),
        ];
        let tasks = vec![task("t1", "fix parser", "s1"), task("t2", "release notes", "s4")];
        let r = rows(&list, &tasks, &HashMap::new());
        let words: Vec<(&str, &str)> = r.iter().map(|r| (r.title.as_str(), r.state.key())).collect();
        assert_eq!(
            words,
            [("tab s2", "asks"), ("tab s3", "blocked"), ("fix parser", "running"), ("release notes", "verified")]
        );
        assert_eq!(r[1].why, "needs the API key");
        assert!(r[0].why.is_empty());
    }

    #[test]
    fn a_task_without_a_session_and_a_shell_session_are_told_apart() {
        let mut shell = SessionInfo::reduced("sh".into());
        shell.state = SessionState::Running;
        shell.observable = true;
        let r = rows(&[shell], &[task("t9", "later", "")], &HashMap::new());
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].state, r[0].session.as_str(), r[0].task.as_str()), (State::Ended, "", "t9"));
        assert_eq!(r[0].id(), "task:t9");
    }

    #[test]
    fn an_ask_to_the_person_makes_a_quiet_session_ask_and_shows_the_question() {
        let list = vec![info("s1", Attention::None, false)];
        let asks = HashMap::from([("s1".to_string(), "may I delete the cache?".to_string())]);
        let r = rows(&list, &[], &asks);
        assert_eq!((r[0].state, r[0].question.as_str()), (State::Asks, "may I delete the cache?"));
        let v = FleetView::new(vec![local(r)]);
        assert!(v.list().iter().any(|l| l.contains("asks: may I delete the cache?")), "{:?}", v.list());
    }

    #[test]
    fn rows_are_cut_at_200_for_each_machine_and_the_rest_is_counted() {
        let many: Vec<SessionInfo> = (0..230).map(|i| info(&format!("s{i:03}"), Attention::None, true)).collect();
        let m = pauli(Link::Connected, rows(&many, &[], &HashMap::new()));
        assert_eq!((m.rows.len(), m.more), (200, 30));
        let v = FleetView::new(vec![m]);
        assert!(v.list().iter().any(|l| l.contains("30 more not shown")));
    }

    #[test]
    fn the_waiting_line_names_machine_and_tab_and_w_goes_to_the_next() {
        let here = rows(&[info("a1", Attention::Ask, false)], &[], &HashMap::new());
        let there =
            rows(&[info("b1", Attention::None, false), reported("b2", "needs_review", "")], &[], &HashMap::new());
        let mut v = FleetView::new(vec![local(here), pauli(Link::Connected, there)]);
        let line = &v.list()[0];
        assert!(line.starts_with("Waiting for you · 2 · this machine: tab a1 (asks you)"), "{line}");
        assert_eq!(v.selected(), &Sel::Waiting);
        assert_eq!(
            v.key("enter", 20),
            Key::Go(Target { host: None, session: "a1".into(), task: String::new(), hint: String::new() })
        );
        v.key("w", 20);
        assert!(v.list()[0].contains("pauli: tab b2 (needs review) · w: next (2/2)"), "{}", v.list()[0]);
        assert_eq!(
            v.key("enter", 20),
            Key::Go(Target {
                host: Some("kim@pauli".into()),
                session: "b2".into(),
                task: String::new(),
                hint: String::new()
            })
        );
        v.key("w", 20);
        assert!(v.list()[0].contains("this machine: tab a1"));
    }

    #[test]
    fn n_asks_for_a_new_tab_on_the_connected_machine_of_the_selected_line_only() {
        let here = || local(rows(&[info("a1", Attention::None, true)], &[], &HashMap::new()));
        let there = |link| pauli(link, rows(&[info("b1", Attention::None, true)], &[], &HashMap::new()));
        let on = |v: &mut FleetView, sel: Sel| {
            v.sel = sel;
            (v.key("n", 20), v.note.clone())
        };
        let host = || Some("kim@pauli".to_string());
        let mut v = FleetView::new(vec![here(), there(Link::Connected)]);
        for sel in [Sel::Head(host()), Sel::Row(host(), "b1".into())] {
            assert_eq!(on(&mut v, sel), (Key::New("kim@pauli".into()), None));
        }
        for sel in [Sel::Head(None), Sel::Row(None, "a1".into())] {
            let why = "n opens a tab on another machine: select one first";
            assert_eq!(on(&mut v, sel), (Key::Stay, Some(why.into())));
        }
        for (link, why) in [
            (Link::AsOf(0), "pauli is not connected"),
            (Link::Unknown, "pauli is not connected"),
            (Link::Tabs, "pauli has no daemon"),
        ] {
            let mut v = FleetView::new(vec![here(), there(link)]);
            assert_eq!(on(&mut v, Sel::Head(host())), (Key::Stay, Some(why.into())), "{link:?}");
        }
        let asks = pauli(Link::Connected, rows(&[info("b1", Attention::Ask, false)], &[], &HashMap::new()));
        let mut v = FleetView::new(vec![here(), asks]);
        assert_eq!(on(&mut v, Sel::Waiting), (Key::New("kim@pauli".into()), None), "the machine the line names");
    }

    #[test]
    fn rows_of_a_machine_that_is_not_connected_do_not_make_the_person_wait() {
        let stale = rows(&[info("b1", Attention::Ask, false)], &[], &HashMap::new());
        let v = FleetView::new(vec![pauli(Link::AsOf(14 * 3_600_000 + 2 * 60_000), stale)]);
        assert_eq!(v.list()[0], "Waiting for you · nothing");
        assert_eq!(v.selected(), &Sel::Head(Some("kim@pauli".into())));
        assert!(v.list()[2].contains("pauli · as of 14:02 UTC · protocol 29 · 1 row"), "{}", v.list()[2]);
    }

    #[test]
    fn z_folds_a_machine_and_moves_the_selection_to_its_heading() {
        let a = rows(&[info("a1", Attention::None, true), info("a2", Attention::None, true)], &[], &HashMap::new());
        let b = rows(&[info("b1", Attention::None, true)], &[], &HashMap::new());
        let mut v = FleetView::new(vec![local(a), pauli(Link::Connected, b)]);
        v.key("down", 20);
        v.key("down", 20);
        assert!(matches!(v.selected(), Sel::Row(None, id) if id == "a2"));
        v.key("z", 20);
        assert_eq!(v.selected(), &Sel::Head(None));
        let text = v.list().join("\n");
        assert!(text.contains("▸ this machine"), "{text}");
        assert!(!text.contains("tab a1") && text.contains("tab b1"), "{text}");
        v.key("z", 20);
        assert!(v.list().join("\n").contains("tab a1"));
    }

    #[test]
    fn the_selection_stays_on_its_row_when_the_rows_change() {
        let one = |ids: &[&str]| {
            let l: Vec<SessionInfo> = ids.iter().map(|i| info(i, Attention::None, true)).collect();
            vec![local(rows(&l, &[], &HashMap::new()))]
        };
        let mut v = FleetView::new(one(&["a1", "a2", "a3"]));
        v.key("down", 20);
        v.key("down", 20);
        v.set_machines(one(&["a0", "a2", "a3"]));
        assert!(matches!(v.selected(), Sel::Row(None, id) if id == "a2"), "{:?}", v.selected());
        v.set_machines(one(&["a0"]));
        assert!(matches!(v.selected(), Sel::Row(None, _) | Sel::Head(None)));
    }

    #[test]
    fn s_shows_the_summary_of_the_selected_row_or_says_there_is_none() {
        let mut s = reported("b1", "blocked", "needs the API key");
        s.report.as_mut().unwrap().next_action = Secret("ask for it".into());
        let mut v = FleetView::new(vec![local(rows(&[s], &[], &HashMap::new()))]);
        v.key("s", 20);
        assert_eq!(v.note.as_deref(), Some("select a session or worker first"));
        v.key("down", 20);
        v.key("s", 20);
        assert_eq!(v.note.as_deref(), Some("blockers: needs the API key · next: ask for it"));
    }

    #[test]
    fn enter_on_a_heading_names_the_machine_only() {
        let mut v = FleetView::new(vec![pauli(Link::Unknown, vec![])]);
        assert!(v.list().iter().any(|l| l.contains("nothing listed; it is not connected")));
        assert_eq!(
            v.key("enter", 20),
            Key::Go(Target {
                host: Some("kim@pauli".into()),
                session: String::new(),
                task: String::new(),
                hint: String::new()
            })
        );
        assert_eq!(v.key("escape", 20), Key::Close);
    }

    #[test]
    fn a_host_is_asked_one_thing_at_a_time_in_a_fixed_order_and_nothing_while_closed() {
        let before = ASKED.with(|c| c.get());
        let host = Some("kim@pauli".to_string());
        let list = vec![info("b1", Attention::None, true), info("b2", Attention::None, true)];
        let m = pauli(Link::Connected, rows(&list, &[], &HashMap::new()));
        let mut v = FleetView::new(vec![local(vec![]), m]);
        let up = [None, host.clone()];
        let first = v.plan(1000, &up);
        assert_eq!(first, [Ask { host: None, what: What::Tasks }, Ask { host: host.clone(), what: What::Tasks }]);
        assert!(v.plan(1100, &up).is_empty());
        assert!(v.done(&host, &What::Tasks));
        assert!(!v.done(&host, &What::Tasks));
        assert_eq!(v.plan(1200, &up), [Ask { host: host.clone(), what: What::Sessions }]);
        v.done(&host, &What::Sessions);
        assert_eq!(v.plan(1300, &up), [Ask { host: host.clone(), what: What::Procs("b1".into()) }]);
        v.done(&host, &What::Procs("b1".into()));
        assert_eq!(v.plan(1400, &up), [Ask { host: host.clone(), what: What::Procs("b2".into()) }]);
        v.done(&host, &What::Procs("b2".into()));
        assert!(v.plan(1500, &up).is_empty());
        assert!(v.plan(2999, &up).is_empty());
        assert_eq!(v.plan(3000, &up).len(), 1);
        assert_eq!(ASKED.with(|c| c.get()) - before, v.reads as usize);
        assert_eq!(v.reads, 6);
    }

    #[test]
    fn an_unanswered_question_is_given_up_after_5_s_and_a_host_that_dropped_is_not_asked() {
        let host = Some("kim@pauli".to_string());
        let mut v = FleetView::new(vec![pauli(Link::Connected, vec![])]);
        let up = [host.clone()];
        assert_eq!(v.plan(0, &up).len(), 1);
        assert!(v.plan(4999, &up).is_empty());
        assert_eq!(v.plan(5000, &up), [Ask { host: host.clone(), what: What::Sessions }]);
        assert!(v.plan(6000, &[]).is_empty());
        assert_eq!(v.plan(6001, &up), [Ask { host, what: What::Tasks }]);
    }

    #[test]
    fn json_and_the_file_form_carry_the_same_rows_and_the_file_reads_back_as_of() {
        let list = vec![info("b1", Attention::Ask, false), reported("b2", "blocked", "no key")];
        let m = pauli(Link::Connected, rows(&list, &[task("t1", "fix \"parser\"", "b2")], &HashMap::new()));
        let j = json(&[local(vec![]), m.clone()]);
        let parsed = Json::parse(&j).unwrap();
        let hosts = parsed.get("hosts").and_then(Json::arr).unwrap();
        assert_eq!(hosts[0].get("name").and_then(Json::str), Some("local"));
        assert_eq!(hosts[1].get("state").and_then(Json::str), Some("connected"));
        let w = hosts[1].get("workers").and_then(Json::arr).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[1].get("title").and_then(Json::str), Some("fix \"parser\""));
        assert_eq!(parsed.get("waiting").and_then(Json::arr).map(<[_]>::len), Some(1));
        let text = file_text(&m, 5_000, false);
        assert!(!text.contains("no key"), "{text}");
        let back = from_file(&text, None).unwrap();
        assert_eq!(back.link, Link::AsOf(5_000));
        assert_eq!(back.rows.len(), 2);
        assert!(back.rows.iter().all(|r| r.why.is_empty()));
        assert_eq!((back.host.as_deref(), back.protocol), (Some("kim@pauli"), 29));
        let after = json(&[back]);
        assert!(after.contains(r#""state":"as_of","as_of":5000"#), "{after}");
        assert!(after.contains(r#""waiting":[]"#), "{after}");
    }

    #[test]
    fn a_host_file_says_connected_only_while_the_flag_is_true_and_the_time_is_fresh() {
        let list = vec![info("b1", Attention::Ask, false)];
        let m = pauli(Link::Connected, rows(&list, &[], &HashMap::new()));
        let live = file_text(&m, 1_000_000, true);
        let at = |now: u64| from_file(&live, Some(now)).unwrap();
        assert_eq!(at(1_000_000 + FRESH_MS).link, Link::Connected);
        assert_eq!(at(1_000_000 + FRESH_MS + 1).link, Link::AsOf(1_000_000));
        assert_eq!(from_file(&live, None).unwrap().link, Link::AsOf(1_000_000));
        let gone = file_text(&m, 1_000_000, false);
        assert_eq!(from_file(&gone, Some(1_000_001)).unwrap().link, Link::AsOf(1_000_000));
        let fresh = json(&[local(vec![]), at(1_000_100)]);
        assert!(
            fresh.contains(r#""state":"connected""#) && fresh.contains(r#""waiting":[{"host":"kim@pauli""#),
            "{fresh}"
        );
        let stale = json(&[local(vec![]), from_file(&gone, Some(1_000_001)).unwrap()]);
        assert!(stale.contains(r#""state":"as_of""#) && stale.contains(r#""waiting":[]"#), "{stale}");
    }

    #[test]
    fn a_task_row_keeps_its_selection_when_it_gets_a_session() {
        let t = task("t1", "fix parser", "");
        let before = rows(&[], std::slice::from_ref(&t), &HashMap::new());
        let mut v = FleetView::new(vec![local(before)]);
        assert!(matches!(v.selected(), Sel::Head(None)));
        v.key("down", 20);
        assert!(matches!(v.selected(), Sel::Row(None, id) if id == "task:t1"));
        let sel = v.selected().clone();
        let t = task("t1", "fix parser", "s7");
        let after = rows(&[info("s7", Attention::None, true)], std::slice::from_ref(&t), &HashMap::new());
        v.set_machines(vec![local(after)]);
        assert_eq!(v.selected(), &sel);
    }

    #[test]
    fn process_counts_of_rows_that_ended_or_left_are_dropped() {
        let both = rows(&[info("a1", Attention::None, true), info("a2", Attention::None, true)], &[], &HashMap::new());
        let mut v = FleetView::new(vec![
            local(both),
            pauli(Link::Connected, rows(&[info("b1", Attention::None, true)], &[], &HashMap::new())),
        ]);
        assert!(v.set_procs(&None, "a1", Some(2)));
        assert!(!v.set_procs(&None, "a1", Some(2)));
        v.set_procs(&None, "a2", Some(1));
        v.set_procs(&Some("kim@pauli".into()), "b1", Some(4));
        let one = rows(&[info("a1", Attention::None, true)], &[], &HashMap::new());
        v.set_machines(vec![
            local(one),
            pauli(Link::AsOf(1), rows(&[info("b1", Attention::None, true)], &[], &HashMap::new())),
        ]);
        let text = v.list().join("\n");
        assert!(text.contains("tab a1 · 2 proc"), "{text}");
        assert!(!text.contains("1 proc") && !text.contains("4 proc"), "{text}");
        let mut gone = info("a1", Attention::None, false);
        gone.state = SessionState::Exited { code: Some(0) };
        gone.report = Some(WorkerReport::default());
        v.set_machines(vec![local(rows(&[gone], &[task("t1", "x", "a1")], &HashMap::new()))]);
        assert!(!v.list().join("\n").contains("proc"));
    }

    #[test]
    fn processes_are_counted_per_session_only_after_an_answer() {
        let r = rows(&[info("a1", Attention::None, true)], &[], &HashMap::new());
        let mut v = FleetView::new(vec![local(r)]);
        assert!(!v.list().join("\n").contains("proc"));
        v.set_procs(&None, "a1", Some(3));
        assert!(v.list().join("\n").contains("tab a1 · 3 proc"), "{:?}", v.list());
        v.set_procs(&None, "a1", None);
        assert!(!v.list().join("\n").contains("proc"));
    }

    #[test]
    fn draw_puts_the_marker_on_the_selected_row_and_fits_the_width() {
        use haetty_core::Rgb;
        let g = Greys::from(Rgb { r: 220, g: 220, b: 220 }, Rgb { r: 30, g: 30, b: 30 });
        let r = rows(&[info("a1", Attention::Ask, false), info("a2", Attention::None, true)], &[], &HashMap::new());
        let mut v = FleetView::new(vec![local(r)]);
        v.key("down", 10);
        v.key("down", 10);
        let cells = v.draw(40, 10, g);
        assert_eq!(cells.len(), 10);
        assert!(cells.iter().all(|row| row.len() == 40));
        let marked: Vec<usize> = (0..10).filter(|&y| cells[y][0].text == "›").collect();
        assert_eq!(marked, [6]);
    }
}
