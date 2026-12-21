use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::wire::{Secret, SessionId};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Query {
    ListTasks,
    ListConversations { since: u64 },
    GetToolset { session: SessionId },
    GetGitDiff { session: SessionId, scope: GitScope },
    GetLessons { session: SessionId, known: u64 },
    GetTokens { session: SessionId },
    ListProcesses { session: SessionId },
}

impl Query {
    pub fn name(&self) -> &'static str {
        match self {
            Query::ListTasks => "ListTasks",
            Query::ListConversations { .. } => "ListConversations",
            Query::GetToolset { .. } => "GetToolset",
            Query::GetGitDiff { .. } => "GetGitDiff",
            Query::GetLessons { .. } => "GetLessons",
            Query::GetTokens { .. } => "GetTokens",
            Query::ListProcesses { .. } => "ListProcesses",
        }
    }

    pub fn session(&self) -> Option<&str> {
        match self {
            Query::ListTasks | Query::ListConversations { .. } => None,
            Query::GetToolset { session }
            | Query::GetGitDiff { session, .. }
            | Query::GetLessons { session, .. }
            | Query::GetTokens { session }
            | Query::ListProcesses { session } => Some(session),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum GitScope {
    Summary,
    Head { file: String },
    Tree { dir: Option<String> },
    Base { dir: Option<String>, base: String },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Answer {
    Tasks(Vec<Task>),
    Conversations { since: u64, index: Secret<String>, read: IndexRead },
    Toolset { session: SessionId, folder: String, toolset: Box<Toolset> },
    GitDiff { session: SessionId, scope: GitScope, result: Result<GitAnswer, String> },
    Lessons { session: SessionId, lessons: Option<Box<Lessons>> },
    Tokens { session: SessionId, tokens: Option<TokenTotals> },
    Processes { session: SessionId, top: u32, rows: Vec<ProcessRow> },
    Refused { query: Query, why: String },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProcessRow {
    pub pid: u32,
    pub ppid: u32,
    pub start: u64,
    pub name: String,
    pub command: Option<Secret<String>>,
    pub cpu_ms: u64,
    pub rss_kb: u64,
    pub left: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IndexRead {
    pub files: u64,
    pub read: u64,
    pub reread: u64,
    pub bytes: u64,
    pub took_ms: u64,
    pub cut: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum GitAnswer {
    Summary { summary: GitSummary, branch: Option<String> },
    Files(Box<Collected>),
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct GitSummary {
    pub top: String,
    pub files: Vec<(String, u64, u64)>,
    pub untracked: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub why: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Collected {
    pub top: PathBuf,
    pub files: Vec<FileDiff>,
    pub changed: usize,
    pub notes: Vec<String>,
    pub elapsed: Duration,
    pub bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Lessons {
    pub path: String,
    pub root: Option<String>,
    pub book: Secret<String>,
    pub rules: Option<RuleCounts>,
    pub stamp: u64,
    pub unchanged: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuleCounts {
    pub total: usize,
    pub none: usize,
    pub partial: usize,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenTotals {
    pub responses: u64,
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub context: u64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Local,
    Project,
    User,
}

impl Scope {
    pub fn name(self) -> &'static str {
        match self {
            Scope::Local => "local",
            Scope::Project => "project",
            Scope::User => "user",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub scope: Scope,
    pub transport: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Toolset {
    pub root: PathBuf,
    pub servers: Vec<Server>,
    pub skills: usize,
    pub commands: usize,
    pub agents: usize,
    pub plugins: usize,
    pub hooks: Vec<(String, usize)>,
    pub unreadable: Vec<PathBuf>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub description: String,
    pub scope: String,
    pub related: String,
    pub model: String,
    pub effort: String,
    pub repo: String,
    pub base: String,
    pub branch: String,
    pub worktree: String,
    pub briefing: String,
    pub created_ms: u64,
    pub session: String,
    pub parent: String,
    pub lesson: String,
    pub by: String,
}

impl Task {
    pub fn is_folder(&self, folder: &str) -> bool {
        fn t(s: &str) -> &str {
            s.trim_end_matches(['/', '\\'])
        }
        !self.worktree.is_empty() && crate::paths::same_folder_spelling(t(folder), t(&self.worktree))
    }

    pub fn owns(&self, folder: &str, session: &str) -> bool {
        if self.session.is_empty() {
            self.is_folder(folder)
        } else {
            self.session == session
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t").replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

pub fn format_task(t: &Task) -> String {
    let mut s = String::from("# haetty task (DESIGN.md §8)\n");
    for (k, v) in [
        ("id", &t.id),
        ("title", &t.title),
        ("description", &t.description),
        ("scope", &t.scope),
        ("related", &t.related),
        ("model", &t.model),
        ("effort", &t.effort),
        ("repo", &t.repo),
        ("base", &t.base),
        ("branch", &t.branch),
        ("worktree", &t.worktree),
        ("briefing", &t.briefing),
        ("created_ms", &t.created_ms.to_string()),
        ("session", &t.session),
        ("parent", &t.parent),
        ("lesson", &t.lesson),
        ("by", &t.by),
    ] {
        s.push_str(&format!("{k}={}\n", esc(v)));
    }
    s
}

pub fn parse_task(text: &str) -> Option<Task> {
    let mut t = Task::default();
    for l in text.lines().filter(|l| !l.starts_with('#')) {
        let Some((k, v)) = l.split_once('=') else { continue };
        let v = unesc(v);
        match k {
            "id" => t.id = v,
            "title" => t.title = v,
            "description" => t.description = v,
            "scope" => t.scope = v,
            "related" => t.related = v,
            "model" => t.model = v,
            "effort" => t.effort = v,
            "briefing" => t.briefing = v,
            "repo" => t.repo = v,
            "base" => t.base = v,
            "branch" => t.branch = v,
            "worktree" => t.worktree = v,
            "created_ms" => t.created_ms = v.parse().unwrap_or(0),
            "session" => t.session = v,
            "parent" => t.parent = v,
            "lesson" => t.lesson = v,
            "by" => t.by = v,
            _ => {}
        }
    }
    (!t.id.is_empty() && (!t.worktree.is_empty() || !t.session.is_empty())).then_some(t)
}

pub fn task_number(id: &str) -> u64 {
    id.strip_prefix('t').and_then(|n| n.parse().ok()).unwrap_or(0)
}

pub fn load_tasks(dir: &Path) -> Vec<Task> {
    let mut v: Vec<Task> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "task"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok().and_then(|s| parse_task(&s)))
        .collect();
    v.sort_by(|a, b| task_number(&a.id).cmp(&task_number(&b.id)).then_with(|| a.id.cmp(&b.id)));
    v
}
