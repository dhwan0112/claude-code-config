use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use haetty_proto::wire::Worker;

use crate::convo::{first_prompt, one_line};
use crate::json::Json;

pub const TITLE_CHARS: usize = 200;
pub const DETAIL_CHARS: usize = 300;
pub const MAX_STEPS: usize = 500;
const MAX_CALLS: usize = 256;
const BIG_LINE: usize = 4 << 20;
const MAX_SCRIPT: usize = 1 << 20;
const MAX_DEPTH: u32 = 32;
const MAX_JOURNAL: usize = 4096;
const MAX_ENDED: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Pending,
    Active,
    Done,
    Failed,
    Blocked,
    Unknown,
}

impl Status {
    pub fn of_todo(s: &str) -> Status {
        match s {
            "pending" => Status::Pending,
            "in_progress" => Status::Active,
            "completed" => Status::Done,
            _ => Status::Unknown,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GoalSource {
    Task,
    CustomTitle,
    Workflow,
    SessionName,
    AiTitle,
    Prompt,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goal {
    pub text: String,
    pub source: GoalSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Tasks,
    Todos,
    Phases,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub active_form: String,
    pub status: Status,
    pub depends_on: Vec<String>,
    pub agent: Option<String>,
    pub inferred: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workflow {
    pub goal: Option<Goal>,
    pub steps: Vec<Step>,
    pub source: Option<Source>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Todo {
    pub id: String,
    pub content: String,
    pub status: Status,
    pub active_form: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub index: usize,
    pub depth: usize,
    pub parent: Option<usize>,
}

impl Workflow {
    pub fn tree(&self) -> Vec<Row> {
        tree(&self.steps)
    }

    pub fn current(&self) -> Option<&Step> {
        self.in_order().find(|s| s.status == Status::Active)
    }

    pub fn next(&self) -> Option<&Step> {
        self.waiting().into_iter().next()
    }

    pub fn waiting(&self) -> Vec<&Step> {
        self.in_order().filter(|s| s.status == Status::Pending).collect()
    }

    pub fn step(&self, id: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.id == id)
    }

    pub fn for_agent(&self, agent: &str) -> Vec<usize> {
        self.steps.iter().enumerate().filter(|(_, s)| s.agent.as_deref() == Some(agent)).map(|(i, _)| i).collect()
    }

    pub fn offer_goal(&mut self, source: GoalSource, text: &str) {
        let text = one_line(text, TITLE_CHARS);
        if text.is_empty() || self.goal.as_ref().is_some_and(|g| g.source <= source) {
            return;
        }
        self.goal = Some(Goal { text, source });
    }

    pub fn attach_workers(&mut self, workers: &[Worker]) {
        let titles: Vec<(&str, String)> =
            workers.iter().map(|w| (w.id.as_str(), one_line(&w.description, TITLE_CHARS))).collect();
        let named: Vec<(&str, &str)> = titles.iter().map(|(id, title)| (*id, title.as_str())).collect();
        link(&mut self.steps, &named);
    }

    fn in_order(&self) -> impl Iterator<Item = &Step> {
        self.tree().into_iter().map(move |r| &self.steps[r.index])
    }
}

fn link(steps: &mut [Step], named: &[(&str, &str)]) {
    for s in steps.iter_mut().filter(|s| s.agent.is_none()) {
        let same = |t: &str| !t.is_empty() && (t == s.title || t == s.active_form);
        let mut hits = named.iter().filter(|(_, t)| same(t));
        let found = match (hits.next(), hits.next()) {
            (Some((id, _)), None) => Some(id.to_string()),
            _ => None,
        };
        if found.is_some() {
            s.agent = found;
            s.inferred = true;
        }
    }
}

pub fn tree(steps: &[Step]) -> Vec<Row> {
    let n = steps.len();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (i, s) in steps.iter().enumerate() {
        at.entry(s.id.as_str()).or_insert(i);
    }
    let deps: Vec<Vec<usize>> = steps
        .iter()
        .map(|s| {
            let mut d: Vec<usize> = s.depends_on.iter().filter_map(|x| at.get(x.as_str()).copied()).collect();
            d.sort_unstable();
            d.dedup();
            d
        })
        .collect();
    let mut users: Vec<Vec<usize>> = vec![vec![]; n];
    for (i, d) in deps.iter().enumerate() {
        for &p in d {
            users[p].push(i);
        }
    }
    let mut left: Vec<usize> = deps.iter().map(Vec::len).collect();
    let mut placed = vec![false; n];
    let mut pos = vec![0; n];
    let mut rows: Vec<Row> = Vec::with_capacity(n);
    let mut stack: Vec<usize> = (0..n).rev().filter(|&i| left[i] == 0).collect();
    let mut scan = 0;
    while rows.len() < n {
        let i = match stack.pop() {
            Some(i) => i,
            None => {
                while placed[scan] {
                    scan += 1;
                }
                scan
            }
        };
        if placed[i] {
            continue;
        }
        placed[i] = true;
        let parent = deps[i].iter().copied().filter(|&p| p != i && placed[p]).max_by_key(|&p| pos[p]);
        let depth = parent.map_or(0, |p| rows[pos[p]].depth + 1);
        pos[i] = rows.len();
        rows.push(Row { index: i, depth, parent });
        for &u in users[i].iter().rev() {
            if !placed[u] {
                left[u] = left[u].saturating_sub(1);
                if left[u] == 0 {
                    stack.push(u);
                }
            }
        }
    }
    rows
}

fn mark_blocked(steps: &mut [Step]) {
    let state: HashMap<String, Status> = steps.iter().map(|s| (s.id.clone(), s.status)).collect();
    for s in steps.iter_mut() {
        if matches!(s.status, Status::Pending | Status::Blocked) {
            let open = s.depends_on.iter().any(|d| state.get(d).is_some_and(|st| *st != Status::Done));
            s.status = if open { Status::Blocked } else { Status::Pending };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    TaskCreate,
    TaskUpdate,
    Agent,
    Workflow,
}

#[derive(Clone, Debug)]
struct Call {
    kind: Kind,
    input: Json,
}

#[derive(Clone, Debug)]
struct Task {
    key: String,
    id: Option<String>,
    subject: String,
    description: String,
    active_form: String,
    status: Status,
    blocked_by: Vec<String>,
}

impl Task {
    fn id(&self) -> &str {
        self.id.as_deref().unwrap_or(&self.key)
    }
}

#[derive(Clone, Debug)]
struct Launch {
    key: String,
    id: Option<String>,
    title: String,
}

#[derive(Clone, Debug, Default)]
struct Phases {
    call: String,
    name: String,
    description: String,
    list: Vec<(String, String)>,
    dir: Option<PathBuf>,
    journal: Journal,
}

#[derive(Clone, Debug, Default)]
struct Journal {
    seen: bool,
    started: Vec<(String, String)>,
    done: HashSet<String>,
}

#[derive(Clone, Debug, Default)]
struct List {
    seq: u64,
    items: Vec<Todo>,
}

#[derive(Default, Debug)]
pub struct Reader {
    custom_title: String,
    ai_title: String,
    prompt: String,
    calls: HashMap<String, Call>,
    tasks: Vec<Task>,
    lists: BTreeMap<String, List>,
    seq: u64,
    phases: Option<Phases>,
    root: Option<PathBuf>,
    ended: Vec<(String, bool)>,
    agents: Vec<Launch>,
    bad_lines: u64,
    big_lines: u64,
}

pub fn read_str(text: &str) -> Reader {
    let mut r = Reader::default();
    for line in text.lines() {
        r.push(line);
    }
    r
}

fn text_at(j: &Json, path: &[&str]) -> String {
    j.at(path).and_then(Json::str).unwrap_or_default().to_string()
}

fn id_of(v: Option<&Json>) -> Option<String> {
    match v? {
        Json::Str(s) if !s.is_empty() => Some(s.clone()),
        Json::Num(n) if n.is_finite() && n.fract() == 0.0 && *n >= 0.0 && *n < 1e15 => Some(format!("{}", *n as u64)),
        _ => None,
    }
}

fn ids_of(v: Option<&Json>) -> Vec<String> {
    v.and_then(Json::arr).unwrap_or_default().iter().filter_map(|x| id_of(Some(x))).collect()
}

fn result_text(content: Option<&Json>) -> String {
    match content {
        Some(Json::Str(s)) => s.clone(),
        Some(Json::Arr(parts)) => parts.iter().filter_map(|p| p.get("text").and_then(Json::str)).collect(),
        _ => String::new(),
    }
}

fn file_stem(path: &str) -> String {
    let name = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("");
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    one_line(stem, TITLE_CHARS)
}

fn tag<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    let open = format!("<{name}>");
    let from = text.find(&open)? + open.len();
    let len = text[from..].find(&format!("</{name}>"))?;
    Some(text[from..from + len].trim())
}

fn created_id(text: &str) -> Option<String> {
    let at = text.find("Task #")? + "Task #".len();
    let digits: String = text[at..].chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

fn todos_of(input: &Json) -> Vec<Todo> {
    input
        .get("todos")
        .and_then(Json::arr)
        .unwrap_or_default()
        .iter()
        .take(MAX_STEPS)
        .enumerate()
        .map(|(i, t)| Todo {
            id: format!("todo:{}", i + 1),
            content: one_line(&text_at(t, &["content"]), TITLE_CHARS),
            status: Status::of_todo(&text_at(t, &["status"])),
            active_form: one_line(&text_at(t, &["activeForm"]), TITLE_CHARS),
        })
        .collect()
}

impl Reader {
    pub fn bad_lines(&self) -> u64 {
        self.bad_lines
    }

    pub fn big_lines(&self) -> u64 {
        self.big_lines
    }

    pub fn push(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        if line.len() > BIG_LINE {
            self.big_lines += 1;
            return;
        }
        if !self.wanted(line) {
            return;
        }
        let Ok(j) = Json::parse(line) else {
            self.bad_lines += 1;
            return;
        };
        match j.get("type").and_then(Json::str) {
            Some("custom-title") => {
                let t = one_line(&text_at(&j, &["customTitle"]), TITLE_CHARS);
                if !t.is_empty() {
                    self.custom_title = t;
                }
            }
            Some("ai-title") => {
                let t = one_line(&text_at(&j, &["aiTitle"]), TITLE_CHARS);
                if !t.is_empty() {
                    self.ai_title = t;
                }
            }
            Some("assistant") => self.assistant(&j),
            Some("user") => self.user(&j),
            Some("queue-operation") => self.notice(&j),
            _ => {}
        }
    }

    fn wanted(&self, line: &str) -> bool {
        line.contains("\"tool_use\"")
            || line.contains("-title\"")
            || line.contains("task-notification")
            || (self.prompt.is_empty() && line.contains("\"user\""))
            || (line.contains("\"tool_result\"") && self.waits_for(line))
    }

    fn waits_for(&self, line: &str) -> bool {
        const KEY: &str = "\"tool_use_id\":";
        if self.calls.is_empty() {
            return false;
        }
        let mut rest = line;
        while let Some(at) = rest.find(KEY) {
            rest = rest[at + KEY.len()..].trim_start();
            let Some(r) = rest.strip_prefix('"') else { continue };
            rest = r;
            if self.calls.contains_key(&rest[..rest.find('"').unwrap_or(rest.len())]) {
                return true;
            }
        }
        false
    }

    fn assistant(&mut self, j: &Json) {
        let owner = text_at(j, &["agentId"]);
        for c in j.at(&["message", "content"]).and_then(Json::arr).unwrap_or_default() {
            if c.get("type").and_then(Json::str) != Some("tool_use") {
                continue;
            }
            let id = text_at(c, &["id"]);
            let name = text_at(c, &["name"]);
            let input = c.get("input").cloned().unwrap_or(Json::Null);
            self.call(&owner, &id, &name, input);
        }
    }

    fn user(&mut self, j: &Json) {
        if self.prompt.is_empty() {
            if let Some(p) = first_prompt(j) {
                self.prompt = p;
            }
        }
        let items = j.at(&["message", "content"]).and_then(Json::arr).unwrap_or_default();
        let results: Vec<&Json> =
            items.iter().filter(|i| i.get("type").and_then(Json::str) == Some("tool_result")).collect();
        let extra = if results.len() == 1 { j.get("toolUseResult") } else { None };
        for r in results {
            let id = text_at(r, &["tool_use_id"]);
            let Some(call) = self.calls.remove(&id) else { continue };
            let failed = r.get("is_error").and_then(Json::bool) == Some(true);
            let text = result_text(r.get("content"));
            self.result(call, &id, extra, &text, failed);
        }
    }

    pub fn hook(&mut self, j: &Json) {
        let event = text_at(j, &["hook_event_name"]);
        let owner = text_at(j, &["agent_id"]);
        let id = text_at(j, &["tool_use_id"]);
        let name = text_at(j, &["tool_name"]);
        match event.as_str() {
            "PreToolUse" | crate::settings::PRE_ALL => {
                self.call(&owner, &id, &name, j.get("tool_input").cloned().unwrap_or(Json::Null));
            }
            "PostToolUse" | "PostToolUseFailure" => {
                self.call(&owner, &id, &name, j.get("tool_input").cloned().unwrap_or(Json::Null));
                if let Some(call) = self.calls.remove(&id) {
                    self.result(call, &id, j.get("tool_response"), "", event == "PostToolUseFailure");
                }
            }
            "SessionStart" if matches!(text_at(j, &["source"]).as_str(), "clear" | "resume" | "startup") => {
                let root = self.root.take();
                *self = Reader::default();
                self.root = root;
            }
            _ => {}
        }
    }

    fn remember(&mut self, id: &str, kind: Kind, input: Json) {
        if id.is_empty() || self.calls.contains_key(id) {
            return;
        }
        if self.calls.len() >= MAX_CALLS {
            self.calls.clear();
        }
        self.calls.insert(id.to_string(), Call { kind, input });
    }

    fn call(&mut self, owner: &str, id: &str, name: &str, input: Json) {
        match name {
            "TodoWrite" => {
                self.seq += 1;
                let items = todos_of(&input);
                self.lists.insert(owner.to_string(), List { seq: self.seq, items });
            }
            "TaskCreate" => {
                if id.is_empty() || self.tasks.iter().any(|t| t.key == id) || self.calls.contains_key(id) {
                    return;
                }
                if self.tasks.len() < MAX_STEPS {
                    self.tasks.push(Task {
                        key: id.to_string(),
                        id: None,
                        subject: one_line(&text_at(&input, &["subject"]), TITLE_CHARS),
                        description: one_line(&text_at(&input, &["description"]), DETAIL_CHARS),
                        active_form: one_line(&text_at(&input, &["activeForm"]), TITLE_CHARS),
                        status: Status::Pending,
                        blocked_by: vec![],
                    });
                }
                self.remember(id, Kind::TaskCreate, Json::Null);
            }
            "TaskUpdate" => self.remember(id, Kind::TaskUpdate, input),
            "Agent" | "Task" => {
                if id.is_empty() || self.agents.iter().any(|a| a.key == id) || self.calls.contains_key(id) {
                    return;
                }
                if self.agents.len() < MAX_STEPS {
                    self.agents.push(Launch {
                        key: id.to_string(),
                        id: None,
                        title: one_line(&text_at(&input, &["description"]), TITLE_CHARS),
                    });
                }
                self.remember(id, Kind::Agent, Json::Null);
            }
            "Workflow" => {
                if id.is_empty() || self.calls.contains_key(id) {
                    return;
                }
                if let Some(mut p) = input.get("script").and_then(Json::str).and_then(meta_of).map(|m| phases_of(&m)) {
                    p.call = id.to_string();
                    self.phases = Some(p);
                }
                let stem = input.get("scriptPath").and_then(Json::str).map(file_stem).unwrap_or_default();
                self.remember(id, Kind::Workflow, Json::Str(stem));
            }
            _ => {}
        }
    }

    fn result(&mut self, call: Call, key: &str, extra: Option<&Json>, text: &str, failed: bool) {
        match call.kind {
            Kind::TaskCreate => {
                let Some(i) = self.tasks.iter().position(|t| t.key == key) else { return };
                if failed {
                    self.tasks.remove(i);
                    return;
                }
                let id = id_of(extra.and_then(|e| e.at(&["task", "id"]))).or_else(|| created_id(text));
                if let Some(id) = id {
                    self.tasks.retain(|t| t.key == key || t.id() != id);
                    if let Some(t) = self.tasks.iter_mut().find(|t| t.key == key) {
                        t.id = Some(id);
                    }
                }
            }
            Kind::TaskUpdate => {
                if !failed {
                    self.update(&call.input);
                }
            }
            Kind::Agent => {
                let Some(i) = self.agents.iter().position(|a| a.key == key) else { return };
                if failed {
                    self.agents.remove(i);
                    return;
                }
                if let Some(id) = extra.and_then(|e| e.get("agentId")).and_then(Json::str).filter(|s| !s.is_empty()) {
                    self.agents[i].id = Some(id.to_string());
                }
            }
            Kind::Workflow => {
                if failed {
                    return;
                }
                let name = extra
                    .and_then(|e| e.get("workflowName"))
                    .and_then(Json::str)
                    .map(|n| one_line(n, TITLE_CHARS))
                    .filter(|n| !n.is_empty())
                    .or_else(|| call.input.str().filter(|n| !n.is_empty()).map(String::from))
                    .unwrap_or_default();
                let dir = self.run_dir(extra);
                match &mut self.phases {
                    Some(p) if p.call == key => {
                        if p.name.is_empty() {
                            p.name = name;
                        }
                        p.dir = dir;
                    }
                    _ => {
                        self.phases = Some(Phases { call: key.to_string(), name, dir, ..Phases::default() });
                    }
                }
            }
        }
    }

    pub fn set_root(&mut self, transcript: &Path) {
        self.root = transcript.parent().filter(|p| p.is_absolute()).map(Path::to_path_buf);
    }

    fn run_dir(&self, extra: Option<&Json>) -> Option<PathBuf> {
        let extra = extra?;
        let dir = Path::new(extra.get("transcriptDir").and_then(Json::str)?);
        let run = extra.get("runId").and_then(Json::str)?;
        let root = self.root.as_deref()?;
        let plain = |c: &Component| matches!(c, Component::Normal(_) | Component::RootDir | Component::Prefix(_));
        let named = !run.is_empty() && !run.contains(['/', '\\']) && run != "." && run != "..";
        let ends = dir.ends_with(Path::new("subagents").join("workflows").join(run));
        (named && ends && dir.is_absolute() && dir.components().all(|c| plain(&c)) && dir.starts_with(root))
            .then(|| dir.to_path_buf())
    }

    fn notice(&mut self, j: &Json) {
        let text = text_at(j, &["content"]);
        let (Some(id), Some(status)) = (tag(&text, "tool-use-id"), tag(&text, "status")) else { return };
        let completed = match status {
            "completed" => true,
            "failed" => false,
            _ => return,
        };
        if self.ended.len() >= MAX_ENDED {
            self.ended.remove(0);
        }
        self.ended.retain(|(i, _)| i != id);
        self.ended.push((id.to_string(), completed));
    }

    pub fn journal_dir(&self) -> Option<&Path> {
        self.phases.as_ref()?.dir.as_deref()
    }

    pub fn run_finished(&self) -> bool {
        self.phases.as_ref().is_some_and(|p| self.outcome(p).is_some())
    }

    fn outcome(&self, p: &Phases) -> Option<bool> {
        self.ended.iter().find(|(id, _)| *id == p.call).map(|(_, completed)| *completed)
    }

    pub fn journal_line(&mut self, line: &str) {
        if line.trim().is_empty() || line.len() > BIG_LINE {
            return;
        }
        let Some(p) = self.phases.as_mut().filter(|p| p.dir.is_some()) else { return };
        let Ok(j) = Json::parse(line) else {
            self.bad_lines += 1;
            return;
        };
        match j.get("type").and_then(Json::str) {
            Some("launched") => p.journal.seen = true,
            Some("started") => {
                let key = text_at(&j, &["key"]);
                if key.is_empty() {
                    return;
                }
                p.journal.seen = true;
                if p.journal.started.len() < MAX_JOURNAL && !p.journal.started.iter().any(|(k, _)| *k == key) {
                    p.journal.started.push((key, one_line(&text_at(&j, &["phase"]), TITLE_CHARS)));
                }
            }
            Some("result") => {
                let key = text_at(&j, &["key"]);
                if !key.is_empty() && p.journal.done.len() < MAX_JOURNAL {
                    p.journal.seen = true;
                    p.journal.done.insert(key);
                }
            }
            _ => {}
        }
    }

    fn phase_status(&self, p: &Phases, title: &str) -> Status {
        let outcome = self.outcome(p);
        if !p.journal.seen {
            return Status::Unknown;
        }
        let mut ran = p.journal.started.iter().filter(|(_, phase)| phase == title).peekable();
        if ran.peek().is_none() {
            return Status::Pending;
        }
        let open = ran.any(|(key, _)| !p.journal.done.contains(key));
        match (open, outcome) {
            (false, _) | (true, Some(true)) => Status::Done,
            (true, None) => Status::Active,
            (true, Some(false)) => Status::Failed,
        }
    }

    fn update(&mut self, input: &Json) {
        let Some(id) = id_of(input.get("taskId")) else { return };
        let status = input.get("status").and_then(Json::str).unwrap_or("");
        if status == "deleted" {
            self.tasks.retain(|t| t.id() != id);
            for t in &mut self.tasks {
                t.blocked_by.retain(|b| *b != id);
            }
            return;
        }
        if !self.tasks.iter().any(|t| t.id() == id) {
            if self.tasks.len() >= MAX_STEPS {
                return;
            }
            self.tasks.push(Task {
                key: format!("task:{id}"),
                id: Some(id.clone()),
                subject: format!("#{id}"),
                description: String::new(),
                active_form: String::new(),
                status: Status::Pending,
                blocked_by: vec![],
            });
        }
        let blocks = ids_of(input.get("addBlocks"));
        let blocked_by = ids_of(input.get("addBlockedBy"));
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id() == id) {
            if !status.is_empty() {
                t.status = Status::of_todo(status);
            }
            let field = |k: &str, max: usize| input.get(k).and_then(Json::str).map(|s| one_line(s, max));
            if let Some(s) = field("subject", TITLE_CHARS).filter(|s| !s.is_empty()) {
                t.subject = s;
            }
            if let Some(s) = field("description", DETAIL_CHARS) {
                t.description = s;
            }
            if let Some(s) = field("activeForm", TITLE_CHARS) {
                t.active_form = s;
            }
            for b in blocked_by {
                if !t.blocked_by.contains(&b) {
                    t.blocked_by.push(b);
                }
            }
        }
        for b in blocks {
            if let Some(t) = self.tasks.iter_mut().find(|t| t.id() == b) {
                if !t.blocked_by.contains(&id) {
                    t.blocked_by.push(id.clone());
                }
            }
        }
    }

    fn list(&self) -> Option<(&str, &List)> {
        if let Some(l) = self.lists.get("").filter(|l| !l.items.is_empty()) {
            return Some(("", l));
        }
        self.lists.iter().filter(|(_, l)| !l.items.is_empty()).max_by_key(|(_, l)| l.seq).map(|(k, l)| (k.as_str(), l))
    }

    pub fn todos(&self) -> Vec<Todo> {
        if !self.tasks.is_empty() {
            return self
                .tasks
                .iter()
                .map(|t| Todo {
                    id: t.id().to_string(),
                    content: t.subject.clone(),
                    status: t.status,
                    active_form: t.active_form.clone(),
                })
                .collect();
        }
        self.list().map(|(_, l)| l.items.clone()).unwrap_or_default()
    }

    pub fn goal(&self) -> Option<Goal> {
        let mut w = Workflow::default();
        w.offer_goal(GoalSource::CustomTitle, &self.custom_title);
        if let Some(p) = &self.phases {
            w.offer_goal(GoalSource::Workflow, if p.description.is_empty() { &p.name } else { &p.description });
        }
        w.offer_goal(GoalSource::AiTitle, &self.ai_title);
        w.offer_goal(GoalSource::Prompt, &self.prompt);
        w.goal
    }

    pub fn workflow(&self) -> Workflow {
        let (source, mut steps) = if !self.tasks.is_empty() {
            (Some(Source::Tasks), self.task_steps())
        } else if let Some((owner, l)) = self.list() {
            let agent = (!owner.is_empty()).then(|| owner.to_string());
            let steps = l
                .items
                .iter()
                .map(|t| Step {
                    id: t.id.clone(),
                    title: t.content.clone(),
                    detail: String::new(),
                    active_form: t.active_form.clone(),
                    status: t.status,
                    depends_on: vec![],
                    agent: agent.clone(),
                    inferred: false,
                })
                .collect();
            (Some(Source::Todos), steps)
        } else if let Some(p) = self.phases.as_ref().filter(|p| !p.list.is_empty()) {
            let steps = p
                .list
                .iter()
                .enumerate()
                .map(|(i, (title, detail))| Step {
                    id: format!("phase:{}", i + 1),
                    title: title.clone(),
                    detail: detail.clone(),
                    active_form: String::new(),
                    status: self.phase_status(p, title),
                    depends_on: vec![],
                    agent: None,
                    inferred: false,
                })
                .collect();
            (Some(Source::Phases), steps)
        } else {
            (None, vec![])
        };
        let named: Vec<(&str, &str)> =
            self.agents.iter().filter_map(|a| a.id.as_deref().map(|id| (id, a.title.as_str()))).collect();
        link(&mut steps, &named);
        mark_blocked(&mut steps);
        Workflow { goal: self.goal(), steps, source }
    }

    fn task_steps(&self) -> Vec<Step> {
        let ids: Vec<&str> = self.tasks.iter().map(Task::id).collect();
        self.tasks
            .iter()
            .map(|t| Step {
                id: t.id().to_string(),
                title: t.subject.clone(),
                detail: t.description.clone(),
                active_form: t.active_form.clone(),
                status: t.status,
                depends_on: t.blocked_by.iter().filter(|b| ids.contains(&b.as_str())).cloned().collect(),
                agent: None,
                inferred: false,
            })
            .collect()
    }
}

fn phases_of(meta: &Json) -> Phases {
    let list = meta
        .get("phases")
        .and_then(Json::arr)
        .unwrap_or_default()
        .iter()
        .take(MAX_STEPS)
        .filter_map(|p| match p {
            Json::Str(s) => Some((one_line(s, TITLE_CHARS), String::new())),
            Json::Obj(_) => {
                Some((one_line(&text_at(p, &["title"]), TITLE_CHARS), one_line(&text_at(p, &["detail"]), DETAIL_CHARS)))
            }
            _ => None,
        })
        .filter(|(t, _)| !t.is_empty())
        .collect();
    Phases {
        call: String::new(),
        name: one_line(&text_at(meta, &["name"]), TITLE_CHARS),
        description: one_line(&text_at(meta, &["description"]), TITLE_CHARS),
        list,
        dir: None,
        journal: Journal::default(),
    }
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

pub fn meta_of(script: &str) -> Option<Json> {
    if script.len() > MAX_SCRIPT {
        return None;
    }
    let cs: Vec<char> = script.chars().collect();
    let word: Vec<char> = "meta".chars().collect();
    let mut scan = Lit { cs: &cs, i: 0, depth: 0 };
    loop {
        scan.space();
        let here = scan.i;
        match scan.peek()? {
            q @ ('\'' | '"' | '`') => {
                scan.string(q)?;
                continue;
            }
            _ => scan.i += 1,
        }
        if cs.get(here..here + word.len()) != Some(&word[..]) {
            continue;
        }
        if here > 0 && (is_ident(cs[here - 1]) || cs[here - 1] == '.') {
            continue;
        }
        if cs.get(here + word.len()).is_some_and(|&c| is_ident(c)) {
            continue;
        }
        let mut p = Lit { cs: &cs, i: here + word.len(), depth: 0 };
        p.space();
        match p.peek() {
            Some('=') if !matches!(p.ahead(1), Some('=' | '>')) => p.i += 1,
            Some(':') => p.i += 1,
            _ => continue,
        }
        p.space();
        if p.peek() != Some('{') {
            continue;
        }
        if let Some(v @ Json::Obj(_)) = p.value() {
            return Some(v);
        }
        scan.i = scan.i.max(p.i);
    }
}

struct Lit<'a> {
    cs: &'a [char],
    i: usize,
    depth: u32,
}

impl Lit<'_> {
    fn peek(&self) -> Option<char> {
        self.cs.get(self.i).copied()
    }

    fn ahead(&self, k: usize) -> Option<char> {
        self.cs.get(self.i + k).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.i += 1;
        Some(c)
    }

    fn space(&mut self) {
        loop {
            match (self.peek(), self.ahead(1)) {
                (Some(c), _) if c.is_whitespace() => self.i += 1,
                (Some('/'), Some('/')) => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
                (Some('/'), Some('*')) => {
                    self.i += 2;
                    while self.peek().is_some() && !(self.peek() == Some('*') && self.ahead(1) == Some('/')) {
                        self.i += 1;
                    }
                    self.i = (self.i + 2).min(self.cs.len());
                }
                _ => return,
            }
        }
    }

    fn value(&mut self) -> Option<Json> {
        if self.depth >= MAX_DEPTH {
            return None;
        }
        self.depth += 1;
        self.space();
        let v = match self.peek()? {
            '{' => self.object(),
            '[' => self.array(),
            q @ ('\'' | '"' | '`') => self.string(q).map(Json::Str),
            c if c.is_ascii_digit() || matches!(c, '-' | '+' | '.') => Some(self.number()),
            c if is_ident(c) => self.word(),
            _ => None,
        };
        self.depth -= 1;
        v
    }

    fn key(&mut self) -> Option<String> {
        match self.peek()? {
            q @ ('\'' | '"' | '`') => self.string(q),
            c if is_ident(c) => {
                let start = self.i;
                while self.peek().is_some_and(is_ident) {
                    self.i += 1;
                }
                Some(self.cs[start..self.i].iter().collect())
            }
            _ => None,
        }
    }

    fn object(&mut self) -> Option<Json> {
        self.bump();
        let mut out = vec![];
        loop {
            self.space();
            match self.peek()? {
                '}' => {
                    self.bump();
                    return Some(Json::Obj(out));
                }
                '.' if self.ahead(1) == Some('.') && self.ahead(2) == Some('.') => {
                    self.i += 3;
                    self.value()?;
                }
                _ => {
                    let k = self.key()?;
                    self.space();
                    let v = if self.peek() == Some(':') {
                        self.bump();
                        self.value()?
                    } else {
                        Json::Null
                    };
                    out.push((k, v));
                }
            }
            self.space();
            match self.peek()? {
                ',' => {
                    self.bump();
                }
                '}' => {}
                _ => return None,
            }
        }
    }

    fn array(&mut self) -> Option<Json> {
        self.bump();
        let mut out = vec![];
        loop {
            self.space();
            match self.peek()? {
                ']' => {
                    self.bump();
                    return Some(Json::Arr(out));
                }
                ',' => {
                    self.bump();
                    continue;
                }
                '.' if self.ahead(1) == Some('.') && self.ahead(2) == Some('.') => {
                    self.i += 3;
                    self.value()?;
                }
                _ => out.push(self.value()?),
            }
            self.space();
            match self.peek()? {
                ',' => {
                    self.bump();
                }
                ']' => {}
                _ => return None,
            }
        }
    }

    fn string(&mut self, q: char) -> Option<String> {
        self.bump();
        let mut out = String::new();
        loop {
            let c = self.bump()?;
            if c == q {
                return Some(out);
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            match self.bump()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' => {
                    let hex: String = (0..4).filter_map(|_| self.bump()).collect();
                    if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                '\n' => {}
                other => out.push(other),
            }
        }
    }

    fn number(&mut self) -> Json {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_')) {
            self.i += 1;
        }
        let text: String = self.cs[start..self.i].iter().filter(|&&c| c != '_').collect();
        text.parse::<f64>().map_or(Json::Null, Json::Num)
    }

    fn word(&mut self) -> Option<Json> {
        let start = self.i;
        while self.peek().is_some_and(|c| is_ident(c) || c == '.') {
            self.i += 1;
        }
        let w: String = self.cs[start..self.i].iter().collect();
        self.space();
        if self.peek() == Some('(') {
            self.group()?;
        }
        Some(match w.as_str() {
            "true" => Json::Bool(true),
            "false" => Json::Bool(false),
            _ => Json::Null,
        })
    }

    fn group(&mut self) -> Option<()> {
        let mut depth = 0u32;
        loop {
            self.space();
            match self.peek()? {
                q @ ('\'' | '"' | '`') => {
                    self.string(q)?;
                }
                '(' | '[' | '{' => {
                    depth += 1;
                    self.bump();
                }
                ')' | ']' | '}' => {
                    self.bump();
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(());
                    }
                }
                _ => {
                    self.bump();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{obj, s};

    fn line(v: Json) -> String {
        v.to_string()
    }

    fn prompt(text: &str) -> String {
        line(obj([
            ("type", s("user")),
            ("isSidechain", Json::Bool(false)),
            ("timestamp", s("2026-12-24T10:00:00.000Z")),
            ("cwd", s("/w")),
            ("message", obj([("role", s("user")), ("content", s(text))])),
        ]))
    }

    fn tool_use(agent: Option<&str>, id: &str, name: &str, input: Json) -> String {
        let mut v = obj([
            ("type", s("assistant")),
            ("isSidechain", Json::Bool(agent.is_some())),
            ("timestamp", s("2026-12-24T10:00:01.000Z")),
            (
                "message",
                obj([
                    ("id", s(format!("msg_{id}"))),
                    ("role", s("assistant")),
                    (
                        "content",
                        Json::Arr(vec![obj([
                            ("type", s("tool_use")),
                            ("id", s(id)),
                            ("name", s(name)),
                            ("input", input),
                        ])]),
                    ),
                ]),
            ),
        ]);
        if let Some(a) = agent {
            v.set("agentId", s(a));
        }
        line(v)
    }

    fn tool_result(id: &str, text: &str, extra: Option<Json>, error: bool) -> String {
        let mut item = obj([("type", s("tool_result")), ("tool_use_id", s(id)), ("content", s(text))]);
        if error {
            item.set("is_error", Json::Bool(true));
        }
        let mut v = obj([
            ("type", s("user")),
            ("timestamp", s("2026-12-24T10:00:02.000Z")),
            ("message", obj([("role", s("user")), ("content", Json::Arr(vec![item]))])),
        ]);
        if let Some(e) = extra {
            v.set("toolUseResult", e);
        }
        line(v)
    }

    fn todo(content: &str, status: &str) -> Json {
        obj([("content", s(content)), ("status", s(status)), ("activeForm", s(format!("{content}ing")))])
    }

    fn todo_write(id: &str, items: Vec<Json>) -> String {
        tool_use(None, id, "TodoWrite", obj([("todos", Json::Arr(items))]))
    }

    fn create(id: &str, subject: &str) -> String {
        tool_use(
            None,
            id,
            "TaskCreate",
            obj([("subject", s(subject)), ("description", s(format!("do {subject}"))), ("activeForm", s(subject))]),
        )
    }

    fn created(id: &str, task: &str, subject: &str) -> String {
        tool_result(
            id,
            &format!("Task #{task} created successfully: {subject}"),
            Some(obj([("task", obj([("id", s(task)), ("subject", s(subject))]))])),
            false,
        )
    }

    fn update(id: &str, input: Json) -> Vec<String> {
        vec![
            tool_use(None, id, "TaskUpdate", input),
            tool_result(id, "Updated task", Some(obj([("success", Json::Bool(true))])), false),
        ]
    }

    fn read(lines: &[String]) -> Reader {
        read_str(&lines.join("\n"))
    }

    fn titles(w: &Workflow) -> Vec<(&str, Status)> {
        w.steps.iter().map(|s| (s.title.as_str(), s.status)).collect()
    }

    #[test]
    fn todo_write_gives_ordered_steps_and_the_latest_call_wins() {
        let mut lines = vec![
            prompt("Fix the parser\nand add tests"),
            todo_write(
                "toolu_1",
                vec![
                    todo("Read the parser", "in_progress"),
                    todo("Fix the bug", "pending"),
                    todo("Add tests", "pending"),
                ],
            ),
            tool_result("toolu_1", "Todos have been modified successfully.", None, false),
        ];
        let w = read(&lines).workflow();
        assert_eq!(w.source, Some(Source::Todos));
        assert_eq!(w.current().map(|s| s.title.as_str()), Some("Read the parser"));
        assert_eq!(w.next().map(|s| s.title.as_str()), Some("Fix the bug"));
        assert_eq!(w.goal, Some(Goal { text: "Fix the parser".into(), source: GoalSource::Prompt }));
        assert_eq!(w.steps[0].active_form, "Read the parsering");
        assert_eq!(w.steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["todo:1", "todo:2", "todo:3"]);
        assert!(w.steps.iter().all(|s| s.depends_on.is_empty() && s.agent.is_none()));
        lines.push(todo_write(
            "toolu_2",
            vec![
                todo("Read the parser", "completed"),
                todo("Fix the bug", "in_progress"),
                todo("Add tests", "pending"),
            ],
        ));
        let w = read(&lines).workflow();
        assert_eq!(
            titles(&w),
            [("Read the parser", Status::Done), ("Fix the bug", Status::Active), ("Add tests", Status::Pending)]
        );
        assert_eq!(w.waiting().len(), 1);
        let todos = read(&lines).todos();
        assert_eq!(todos.len(), 3);
        assert_eq!(todos[1].status, Status::Active);
    }

    #[test]
    fn titles_rank_custom_then_workflow_then_ai_then_prompt() {
        let ai = line(obj([("type", s("ai-title")), ("aiTitle", s("Parser repair")), ("sessionId", s("x"))]));
        let custom = line(obj([("type", s("custom-title")), ("customTitle", s("my name")), ("sessionId", s("x"))]));
        let r = read(&[prompt("hello"), ai.clone()]);
        assert_eq!(r.goal(), Some(Goal { text: "Parser repair".into(), source: GoalSource::AiTitle }));
        let r = read(&[prompt("hello"), ai, custom]);
        assert_eq!(r.goal(), Some(Goal { text: "my name".into(), source: GoalSource::CustomTitle }));
        let mut w = r.workflow();
        w.offer_goal(GoalSource::SessionName, "status line name");
        assert_eq!(w.goal.as_ref().map(|g| g.source), Some(GoalSource::CustomTitle));
        w.offer_goal(GoalSource::Task, "haetty task title");
        assert_eq!(w.goal, Some(Goal { text: "haetty task title".into(), source: GoalSource::Task }));
        w.offer_goal(GoalSource::Task, "");
        assert_eq!(w.goal.map(|g| g.text), Some("haetty task title".into()));
        assert_eq!(read(&[]).goal(), None);
        let tag = prompt("<command-name>/clear</command-name>");
        assert_eq!(read(&[tag, prompt("real one")]).goal().map(|g| g.text), Some("real one".into()));
    }

    #[test]
    fn task_tools_give_ids_dependencies_and_blocked_steps() {
        let mut lines = vec![
            create("toolu_c1", "Parse"),
            created("toolu_c1", "1", "Parse"),
            create("toolu_c2", "Check"),
            created("toolu_c2", "2", "Check"),
            create("toolu_c3", "Ship"),
            tool_result("toolu_c3", "Task #3 created successfully: Ship", None, false),
        ];
        lines.extend(update("toolu_u1", obj([("taskId", s("3")), ("addBlockedBy", Json::Arr(vec![s("1"), s("2")]))])));
        lines.extend(update("toolu_u2", obj([("taskId", s("1")), ("status", s("in_progress"))])));
        lines.push(todo_write("toolu_t", vec![todo("ignored while tasks exist", "pending")]));
        let w = read(&lines).workflow();
        assert_eq!(w.source, Some(Source::Tasks));
        assert_eq!(w.steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["1", "2", "3"]);
        assert_eq!(titles(&w), [("Parse", Status::Active), ("Check", Status::Pending), ("Ship", Status::Blocked)]);
        assert_eq!(w.steps[2].depends_on, ["1", "2"]);
        assert_eq!(w.steps[0].detail, "do Parse");
        assert_eq!(w.current().map(|s| s.id.as_str()), Some("1"));
        assert_eq!(w.next().map(|s| s.id.as_str()), Some("2"));
        lines.extend(update("toolu_u3", obj([("taskId", s("1")), ("status", s("completed"))])));
        lines.extend(update("toolu_u4", obj([("taskId", s("2")), ("status", s("completed"))])));
        let w = read(&lines).workflow();
        assert_eq!(w.steps[2].status, Status::Pending);
        assert_eq!(w.next().map(|s| s.id.as_str()), Some("3"));
        assert_eq!(w.current(), None);
        let todos = read(&lines).todos();
        assert_eq!(todos.iter().map(|t| t.content.as_str()).collect::<Vec<_>>(), ["Parse", "Check", "Ship"]);
        lines.extend(update("toolu_u5", obj([("taskId", s("1")), ("status", s("deleted"))])));
        let w = read(&lines).workflow();
        assert_eq!(w.steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["2", "3"]);
        assert_eq!(w.steps[1].depends_on, ["2"]);
    }

    #[test]
    fn add_blocks_numeric_ids_failures_and_unknown_tasks() {
        let mut lines = vec![
            create("toolu_c1", "A"),
            tool_result("toolu_c1", "x", Some(obj([("task", obj([("id", Json::Num(7.0))]))])), false),
            create("toolu_c2", "B"),
            tool_result("toolu_c2", "boom", None, true),
            create("toolu_c3", "C"),
            created("toolu_c3", "8", "C"),
        ];
        lines.extend(update("toolu_u1", obj([("taskId", s("7")), ("addBlocks", Json::Arr(vec![Json::Num(8.0)]))])));
        lines.push(tool_use(None, "toolu_u2", "TaskUpdate", obj([("taskId", s("8")), ("status", s("completed"))])));
        lines.push(tool_result("toolu_u2", "error", None, true));
        lines.extend(update("toolu_u3", obj([("taskId", s("9")), ("status", s("in_progress"))])));
        let w = read(&lines).workflow();
        assert_eq!(w.steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["7", "8", "9"]);
        assert_eq!(w.steps[1].depends_on, ["7"]);
        assert_eq!(w.steps[1].status, Status::Blocked);
        assert_eq!(w.steps[2].title, "#9");
        assert_eq!(w.steps[2].status, Status::Active);
    }

    #[test]
    fn a_pending_create_keeps_its_call_id_until_the_result() {
        let r = read(&[create("toolu_c1", "Later")]);
        let w = r.workflow();
        assert_eq!(w.steps[0].id, "toolu_c1");
        assert_eq!(w.steps[0].status, Status::Pending);
    }

    #[test]
    fn workflow_meta_phases_and_goal() {
        let script = "import { x } from 'y'\nexport const meta = {\n  name: 'layout',\n  // the summary\n  description: \"Build the \\\"layout\\\"\",\n  phases: [\n    { title: 'Research', detail: 'read code' },\n    { title: `Build`, detail: 'write it', model: pick('opus'), },\n    'Review',\n  ],\n  ...rest,\n}\nawait phase('Research')\n";
        let r = read(&[prompt("go"), tool_use(None, "toolu_w", "Workflow", obj([("script", s(script))]))]);
        let w = r.workflow();
        assert_eq!(w.source, Some(Source::Phases));
        assert_eq!(w.goal, Some(Goal { text: "Build the \"layout\"".into(), source: GoalSource::Workflow }));
        assert_eq!(
            titles(&w),
            [("Research", Status::Unknown), ("Build", Status::Unknown), ("Review", Status::Unknown)]
        );
        assert_eq!(w.steps[1].detail, "write it");
        assert_eq!(w.steps[2].id, "phase:3");
        assert_eq!(w.current(), None);
        assert_eq!(w.next(), None);
        assert!(r.todos().is_empty());
    }

    #[test]
    fn meta_literal_edge_cases() {
        assert_eq!(meta_of("const u = import.meta.url"), None);
        assert_eq!(meta_of("if (meta == {}) {}"), None);
        assert_eq!(meta_of("const meta = { name: 'a'"), None);
        assert_eq!(meta_of("const metadata = { name: 'a' }"), None);
        let m = meta_of("x = { meta: { name: 'n', n: 1_000, f: -2.5, t: true, u: undefined, s: 'a\\u0041' } }");
        let m = m.unwrap();
        assert_eq!(m.get("name").and_then(Json::str), Some("n"));
        assert_eq!(m.get("n").and_then(Json::num), Some(1000.0));
        assert_eq!(m.get("f").and_then(Json::num), Some(-2.5));
        assert_eq!(m.get("t").and_then(Json::bool), Some(true));
        assert_eq!(m.get("u"), Some(&Json::Null));
        assert_eq!(m.get("s").and_then(Json::str), Some("aA"));
        let deep = format!("const meta = {}{}", "{a:".repeat(40), "}".repeat(40));
        assert_eq!(meta_of(&deep), None);
        let late = "const a = meta; /* meta = { name: 'no' } */ export const meta = { name: 'yes' }";
        assert_eq!(meta_of(late).and_then(|m| m.get("name").and_then(Json::str).map(String::from)), Some("yes".into()));
        assert_eq!(meta_of(&"x".repeat(MAX_SCRIPT + 1)), None);
    }

    fn launch(agent: Option<&str>, id: &str, d: &str) -> String {
        tool_use(agent, id, "Agent", obj([("description", s(d)), ("prompt", s("p")), ("subagent_type", s("Explore"))]))
    }

    fn launched(id: &str, agent: &str) -> String {
        tool_result(
            id,
            "Async agent launched successfully.",
            Some(obj([("isAsync", Json::Bool(true)), ("status", s("async_launched")), ("agentId", s(agent))])),
            false,
        )
    }

    #[test]
    fn agent_calls_and_workers_alone_give_no_steps() {
        let lines = vec![
            prompt("look around"),
            launch(None, "toolu_a", "Find the parser"),
            launched("toolu_a", "a4548a9d5345bdbbc"),
            launch(Some("a4548a9d5345bdbbc"), "toolu_b", "Read the tests"),
            launched("toolu_b", "a1a114ea5c6d5e2b4"),
            launch(None, "toolu_c", "Broken"),
            tool_result("toolu_c", "Agent type 'x' not found", None, true),
        ];
        let mut w = read(&lines).workflow();
        assert_eq!((w.source, w.steps.len()), (None, 0));
        assert_eq!(w.goal.as_ref().map(|g| g.text.as_str()), Some("look around"));
        w.attach_workers(&[Worker {
            id: "a4548a9d5345bdbbc".into(),
            description: "Find".into(),
            ..Default::default()
        }]);
        assert_eq!((w.source, w.steps.len()), (None, 0));
    }

    #[test]
    fn a_step_links_to_the_one_agent_launched_under_its_title() {
        let lines = vec![
            prompt("p"),
            todo_write("toolu_1", vec![todo("Find the parser", "in_progress"), todo("Broken", "pending")]),
            launch(None, "toolu_a", "Find the parser"),
            launched("toolu_a", "a4548a9d5345bdbbc"),
            launch(None, "toolu_c", "Broken"),
            tool_result("toolu_c", "Agent type 'x' not found", None, true),
        ];
        let w = read(&lines).workflow();
        assert_eq!(w.source, Some(Source::Todos));
        assert_eq!(
            w.steps.iter().map(|s| (s.agent.as_deref(), s.inferred)).collect::<Vec<_>>(),
            [(Some("a4548a9d5345bdbbc"), true), (None, false)]
        );
        assert_eq!(w.for_agent("a4548a9d5345bdbbc"), [0]);
        let mut twice = lines.clone();
        twice.push(launch(None, "toolu_d", "Find the parser"));
        twice.push(launched("toolu_d", "a0b5cf350d9726498"));
        assert_eq!(read(&twice).workflow().steps[0].agent, None);
        let mut w = read(&lines[..2]).workflow();
        w.attach_workers(&[
            Worker { id: "w1".into(), description: "Broken".into(), ..Default::default() },
            Worker { id: "w2".into(), description: "Other".into(), ..Default::default() },
        ]);
        assert_eq!(w.steps[1].agent.as_deref(), Some("w1"));
        assert!(w.steps[1].inferred);
    }

    #[test]
    fn a_script_path_workflow_gives_its_name_as_the_goal() {
        let inline = "export const meta = { name: 'old', phases: [{ title: 'A' }] }";
        let ran = |id: &str, name: &str| {
            tool_result(
                id,
                "Workflow launched in background.",
                Some(obj([
                    ("runId", s("wf_1")),
                    ("scriptPath", s("/w/scripts/x.js")),
                    ("status", s("async_launched")),
                    ("workflowName", s(name)),
                ])),
                false,
            )
        };
        let mut lines = vec![
            prompt("go"),
            tool_use(None, "toolu_w1", "Workflow", obj([("script", s(inline))])),
            ran("toolu_w1", "ignored"),
        ];
        let w = read(&lines).workflow();
        assert_eq!((w.source, w.goal.map(|g| g.text)), (Some(Source::Phases), Some("old".into())));
        let by_path = |id: &str| {
            tool_use(
                None,
                id,
                "Workflow",
                obj([("scriptPath", s("C:\\w\\scripts\\layout-design-wf_57.js")), ("resumeFromRunId", s("wf_0"))]),
            )
        };
        lines.push(by_path("toolu_w2"));
        lines.push(tool_result("toolu_w2", "no such file", None, true));
        assert_eq!(read(&lines).workflow().source, Some(Source::Phases));
        lines.push(by_path("toolu_w3"));
        lines.push(ran("toolu_w3", "haetty-layout-design"));
        let w = read(&lines).workflow();
        assert_eq!(w.source, None);
        assert_eq!(w.goal, Some(Goal { text: "haetty-layout-design".into(), source: GoalSource::Workflow }));
        lines.push(by_path("toolu_w4"));
        lines.push(tool_result("toolu_w4", "launched", None, false));
        assert_eq!(read(&lines).goal().map(|g| g.text), Some("layout-design-wf_57".into()));
        let mut r = Reader::default();
        let hook = |event: &str, extra: Option<(&str, Json)>| {
            let mut j = obj([
                ("hook_event_name", s(event)),
                ("tool_name", s("Workflow")),
                ("tool_use_id", s("toolu_h")),
                ("tool_input", obj([("scriptPath", s("/s/y.js"))])),
            ]);
            if let Some((k, v)) = extra {
                j.set(k, v);
            }
            j
        };
        r.hook(&hook("PreToolUse", None));
        r.hook(&hook("PostToolUse", Some(("tool_response", obj([("workflowName", s("from-hook"))])))));
        assert_eq!(r.goal().map(|g| g.text), Some("from-hook".into()));
    }

    #[test]
    fn a_new_or_resumed_session_empties_the_hook_reader() {
        for source in ["startup", "resume", "clear"] {
            let mut r = read(&[todo_write("toolu_1", vec![todo("a", "pending")])]);
            r.hook(&obj([("hook_event_name", s("SessionStart")), ("source", s(source))]));
            assert_eq!(r.workflow(), Workflow::default(), "{source}");
        }
        let mut r = read(&[todo_write("toolu_1", vec![todo("a", "pending")])]);
        r.hook(&obj([("hook_event_name", s("SessionStart")), ("source", s("compact"))]));
        assert_eq!(r.workflow().steps.len(), 1);
    }

    #[test]
    fn a_result_is_found_by_its_tool_use_id_only() {
        let mut lines = vec![create("toolu_a", "A"), create("toolu_b", "B")];
        lines.push("{\"type\":\"user\",\"message\":{\"content\":[{\"type\":\"tool_result\",\"tool_use_id\": \"toolu_b\",\"content\":\"Task #4 created successfully: B\"},{\"type\":\"tool_result\",\"tool_use_id\":\"toolu_a\",\"content\":\"Task #3 created successfully: A\"}]}}".into());
        let r = read(&lines);
        assert_eq!(r.bad_lines(), 0);
        assert_eq!(r.workflow().steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["3", "4"]);
        let mut r = read(&[prompt("p")]);
        for i in 0..MAX_CALLS - 1 {
            r.push(&tool_use(None, &format!("toolu_p{i}"), "Agent", obj([("description", s("d"))])));
        }
        assert!(!r.wanted(&tool_result("toolu_none", &"toolu_p1 ".repeat(10), None, false)));
        assert!(r.wanted(&tool_result("toolu_p7", "x", None, false)));
    }

    #[test]
    fn meta_of_is_linear_on_hostile_scripts() {
        let fit = |unit: &str, tail: &str| {
            let n = (MAX_SCRIPT - tail.len()) / unit.len();
            format!("{}{tail}", unit.repeat(n))
        };
        let start = std::time::Instant::now();
        assert_eq!(meta_of(&fit("meta={a:f(", "")), None);
        assert_eq!(meta_of(&fit("meta: { b: g(1, ", "")), None);
        assert_eq!(meta_of(&fit("meta={a:[", "")), None);
        let n = MAX_SCRIPT / 24;
        let closed = format!("{}{} meta = {{ name: 'ok' }}", "meta={a:f(".repeat(n), ")".repeat(2 * n));
        assert!(closed.len() <= MAX_SCRIPT);
        assert_eq!(
            meta_of(&closed).and_then(|m| m.get("name").and_then(Json::str).map(String::from)),
            Some("ok".into())
        );
        assert_eq!(
            meta_of("meta = { a: f(/* ) */ 1), name: 'c' }").map(|m| m.get("name").cloned()),
            Some(Some(s("c")))
        );
        assert!(start.elapsed() < std::time::Duration::from_secs(60), "{:?}", start.elapsed());
    }

    #[test]
    fn workers_never_add_or_replace_steps() {
        let mut w = read(&[todo_write("toolu_1", vec![todo("a", "pending")])]).workflow();
        w.attach_workers(&[Worker { id: "x".into(), ..Default::default() }]);
        assert_eq!((w.steps.len(), w.steps[0].agent.as_deref()), (1, None));
        let mut w = Workflow::default();
        w.attach_workers(&[Worker { id: "x".into(), description: "Look".into(), ..Default::default() }]);
        assert_eq!(w, Workflow::default());
    }

    #[test]
    fn a_subagent_list_is_used_only_without_a_main_list() {
        let sub =
            tool_use(Some("a1"), "toolu_s", "TodoWrite", obj([("todos", Json::Arr(vec![todo("sub", "pending")]))]));
        let w = read(std::slice::from_ref(&sub)).workflow();
        assert_eq!(w.steps[0].agent.as_deref(), Some("a1"));
        let w = read(&[sub.clone(), todo_write("toolu_m", vec![todo("main", "pending")])]).workflow();
        assert_eq!(titles(&w), [("main", Status::Pending)]);
        assert_eq!(w.steps[0].agent, None);
        let w = read(&[todo_write("toolu_m", vec![]), sub]).workflow();
        assert_eq!(titles(&w), [("sub", Status::Pending)]);
    }

    #[test]
    fn lines_that_matter_are_parsed_and_the_rest_skipped() {
        let big = tool_result("toolu_zzz", &"x".repeat(100), None, false);
        let r = read(&[prompt("p"), big, "{\"type\":\"tool_use\"".into(), String::new()]);
        assert_eq!(r.bad_lines(), 1);
        let mut r = Reader::default();
        r.push(&format!("{{\"type\":\"user\",\"x\":\"{}\"}}", "y".repeat(BIG_LINE)));
        assert_eq!(r.big_lines(), 1);
        let w = read(&[prompt("Ünïcode ✓ prompt\twith tab")]).workflow();
        assert_eq!(w.goal.map(|g| g.text), Some("Ünïcode ✓ promptwith tab".into()));
        assert_eq!(read(&[]).workflow(), Workflow::default());
    }

    fn step(id: &str, deps: &[&str]) -> Step {
        Step {
            id: id.into(),
            title: id.into(),
            detail: String::new(),
            active_form: String::new(),
            status: Status::Pending,
            depends_on: deps.iter().map(|d| d.to_string()).collect(),
            agent: None,
            inferred: false,
        }
    }

    fn order(steps: &[Step]) -> Vec<(&str, usize)> {
        tree(steps).iter().map(|r| (steps[r.index].id.as_str(), r.depth)).collect()
    }

    #[test]
    fn tree_is_topological_stable_and_survives_cycles() {
        let s = [step("r0", &[]), step("r1", &[]), step("d2", &["r1"]), step("p3", &["r0"]), step("s4", &["d2", "p3"])];
        assert_eq!(order(&s), [("r0", 0), ("p3", 1), ("r1", 0), ("d2", 1), ("s4", 2)]);
        let s = [step("c", &["b"]), step("a", &[]), step("b", &["a"])];
        assert_eq!(order(&s), [("a", 0), ("b", 1), ("c", 2)]);
        let s = [step("x", &["y"]), step("y", &["x"]), step("z", &[])];
        assert_eq!(order(&s), [("z", 0), ("x", 0), ("y", 1)]);
        let s = [step("me", &["me", "gone", "me"]), step("t", &["me"])];
        assert_eq!(order(&s), [("me", 0), ("t", 1)]);
        let s = [step("a", &[]), step("b", &["a"]), step("c", &["a"]), step("d", &["b", "c"])];
        assert_eq!(order(&s), [("a", 0), ("b", 1), ("c", 1), ("d", 2)]);
        assert!(tree(&[]).is_empty());
        let dup = [step("a", &[]), step("a", &["a"])];
        assert_eq!(tree(&dup).len(), 2);
        let mut blocked = vec![step("x", &["y"]), step("y", &["x"])];
        mark_blocked(&mut blocked);
        assert!(blocked.iter().all(|s| s.status == Status::Blocked));
    }

    #[test]
    fn the_hooks_of_a_real_run_with_agents_only_give_no_steps() {
        let path = format!("{}/tests/data/h0-run1.jsonl", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        let mut r = Reader::default();
        let mut agents = crate::agents::Agents::default();
        let mut workers = vec![];
        for l in text.lines() {
            let rec = Json::parse(l).unwrap();
            if rec.get("kind").and_then(Json::str) != Some("hook") {
                continue;
            }
            let input = rec.get("input").unwrap();
            r.hook(input);
            let event = input.get("hook_event_name").and_then(Json::str).unwrap_or("");
            let t = rec.get("t_ms").and_then(Json::num).unwrap_or(0.0) as u64;
            agents.hook(&mut workers, event, input, t);
        }
        assert!(!workers.is_empty());
        let mut w = r.workflow();
        assert_eq!((w.source, w.steps.len()), (None, 0));
        w.attach_workers(&workers);
        assert!(w.steps.is_empty());
        r.hook(&Json::parse(r#"{"hook_event_name":"SessionStart","source":"clear"}"#).unwrap());
        assert_eq!(r.workflow(), Workflow::default());
    }

    const ROOT: &str = if cfg!(windows) { r"C:\Users\u\.claude\projects\p" } else { "/home/u/.claude/projects/p" };

    fn real_transcript(dir: &str) -> Vec<String> {
        let path = format!("{}/tests/data/workflow-real-transcript.jsonl", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        let escaped = dir.replace('\\', "\\\\");
        text.replace("JOURNAL_DIR", &escaped).replace("SCRIPT_FILE", "/x/flow.js").lines().map(String::from).collect()
    }

    fn real_journal() -> Vec<String> {
        let path = format!("{}/tests/data/workflow-real-journal-mid.jsonl", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(path).unwrap().lines().map(String::from).collect()
    }

    fn run_dir() -> String {
        format!("{ROOT}/s1/subagents/workflows/wf_fixture-001")
    }

    fn with_run(dir: &str) -> Reader {
        let mut r = Reader::default();
        r.set_root(Path::new(&format!("{ROOT}/s1.jsonl")));
        for l in &real_transcript(dir)[..3] {
            r.push(l);
        }
        r
    }

    fn phase_states(r: &Reader) -> Vec<(String, Status)> {
        r.workflow().steps.into_iter().map(|s| (s.title, s.status)).collect()
    }

    fn states(list: &[(&str, Status)]) -> Vec<(String, Status)> {
        list.iter().map(|(t, s)| (t.to_string(), *s)).collect()
    }

    #[test]
    fn a_real_workflow_run_gives_phase_status_from_its_journal() {
        let dir = run_dir();
        let mut r = with_run(&dir);
        assert_eq!(r.journal_dir(), Some(Path::new(&dir)));
        assert!(!r.run_finished());
        let unknown = states(&[("Research", Status::Unknown), ("Build", Status::Unknown), ("Review", Status::Unknown)]);
        assert_eq!(phase_states(&r), unknown);
        let journal = real_journal();
        r.journal_line(&journal[0]);
        assert_eq!(
            phase_states(&r),
            states(&[("Research", Status::Pending), ("Build", Status::Pending), ("Review", Status::Pending)])
        );
        for l in &journal[1..3] {
            r.journal_line(l);
        }
        assert_eq!(
            phase_states(&r),
            states(&[("Research", Status::Active), ("Build", Status::Pending), ("Review", Status::Pending)])
        );
        for l in &journal[3..] {
            r.journal_line(l);
        }
        assert_eq!(
            phase_states(&r),
            states(&[("Research", Status::Done), ("Build", Status::Active), ("Review", Status::Pending)])
        );
        assert!(r.workflow().steps.iter().all(|s| s.agent.is_none()));
        r.push(&real_transcript(&dir)[3]);
        assert!(r.run_finished());
        assert_eq!(
            phase_states(&r),
            states(&[("Research", Status::Done), ("Build", Status::Done), ("Review", Status::Pending)])
        );
    }

    #[test]
    fn a_failed_run_marks_its_running_phases_failed() {
        let dir = run_dir();
        let mut r = with_run(&dir);
        for l in real_journal() {
            r.journal_line(&l);
        }
        let end = real_transcript(&dir)[3].replace("<status>completed</status>", "<status>failed</status>");
        r.push(&end);
        assert!(r.run_finished());
        assert_eq!(
            phase_states(&r),
            states(&[("Research", Status::Done), ("Build", Status::Failed), ("Review", Status::Pending)])
        );
    }

    #[test]
    fn a_notification_of_another_call_or_status_does_not_end_the_run() {
        let dir = run_dir();
        let mut r = with_run(&dir);
        let end = &real_transcript(&dir)[3];
        r.push(&end.replace("toolu_fixture_wf_1", "toolu_other"));
        r.push(&end.replace("<status>completed</status>", "<status>running</status>"));
        assert!(!r.run_finished());
    }

    #[test]
    fn only_a_run_folder_under_the_transcripts_folder_is_followed() {
        let elsewhere = if cfg!(windows) {
            r"C:\elsewhere\s1\subagents\workflows\wf_fixture-001"
        } else {
            "/elsewhere/s1/subagents/workflows/wf_fixture-001"
        };
        let bad = [
            "subagents/workflows/wf_fixture-001".to_string(),
            format!("{ROOT}/s1/subagents/workflows/other"),
            format!("{ROOT}/s1/subagents/workflows/wf_fixture-001/.."),
            format!("{ROOT}/s1/subagents/../subagents/workflows/wf_fixture-001"),
            elsewhere.to_string(),
            format!("{ROOT}/s1/subagents/wf_fixture-001"),
            format!("{ROOT}-x/s1/subagents/workflows/wf_fixture-001"),
        ];
        for dir in bad {
            let r = with_run(&dir);
            assert_eq!(r.journal_dir(), None, "{dir}");
        }
        let mut no_root = Reader::default();
        for l in &real_transcript(&run_dir())[..3] {
            no_root.push(l);
        }
        assert_eq!(no_root.journal_dir(), None);
        no_root.journal_line(&real_journal()[1]);
        assert_eq!(no_root.workflow().steps[0].status, Status::Unknown);
    }

    #[test]
    fn journal_lines_of_results_and_unknown_types_change_nothing_but_the_keys() {
        let dir = run_dir();
        let mut r = with_run(&dir);
        r.journal_line(r#"{"type":"started","key":"k1","agentId":"a1","label":"x","phase":"Build"}"#);
        r.journal_line(r#"{"type":"started","key":"k1","agentId":"a1","label":"x","phase":"Review"}"#);
        r.journal_line(r#"{"type":"started","key":"k2","phase":"Not a phase"}"#);
        r.journal_line(r#"{"type":"other","key":"k1"}"#);
        r.journal_line("not json");
        r.journal_line(r#"{"type":"result","key":"k1","result":{"key":"k9","type":"started"}}"#);
        assert_eq!(
            phase_states(&r),
            states(&[("Research", Status::Pending), ("Build", Status::Done), ("Review", Status::Pending)])
        );
        assert_eq!(r.bad_lines(), 1);
    }

    #[test]
    fn a_new_start_of_the_session_keeps_the_root_and_a_new_run_forgets_the_old_journal() {
        let dir = run_dir();
        let mut r = with_run(&dir);
        for l in real_journal() {
            r.journal_line(&l);
        }
        r.hook(&Json::parse(r#"{"hook_event_name":"SessionStart","source":"clear"}"#).unwrap());
        assert_eq!(r.workflow(), Workflow::default());
        for l in &real_transcript(&dir)[..3] {
            r.push(l);
        }
        assert_eq!(r.journal_dir(), Some(Path::new(&dir)));
        assert_eq!(phase_states(&r)[0].1, Status::Unknown);
    }
}
