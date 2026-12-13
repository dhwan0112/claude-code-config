//! The read-only queries of a daemon about the files of its own machine (stage R3, design/14 §14.6): task records,
//! the conversation index, the toolset, git, lessons and token totals of a session. A window asks the daemon of each
//! tab's machine, so a tab of another machine shows that machine's files; a local tab asks the local daemon the same
//! way. Asked with `ClientMsg::Query`, answered with `DaemonMsg::Answer` (protocol 27), work done off the daemon's
//! main loop and every answer capped in size.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::wire::{Secret, SessionId};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Query {
    /// The task records of the daemon's state folder (the sidebar's Workers).
    ListTasks,
    /// The conversations of the daemon's machine last active at or after `since` (Unix ms; 0: all), from the index
    /// the daemon keeps of its `~/.claude/projects`.
    ListConversations { since: u64 },
    /// What Claude Code has connected for the session's project.
    GetToolset { session: SessionId },
    /// Git of the session's repository: its changes in numbers, a file against `HEAD`, or the working tree.
    GetGitDiff { session: SessionId, scope: GitScope },
    /// The lessons file and `docs/RULES.md`'s counts of the session's repository; `known` is the stamp of the last
    /// answer (0: none), and an unchanged pair of files is answered without them.
    GetLessons { session: SessionId, known: u64 },
    /// The token totals of the session's Claude Code transcript.
    GetTokens { session: SessionId },
    /// The processes of the session (stage TM, protocol 29): its tree and the processes that left it carrying its
    /// marker. Only Control gets command lines.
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
    /// Changed files in numbers and the branch (a shell tab's sidebar).
    Summary,
    /// One file against `HEAD`; the file must be inside the session's repository or one Claude Code edited.
    Head { file: String },
    /// Every changed and untracked file of the repository of `dir` (the session's folder when `None`).
    Tree { dir: Option<String> },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Answer {
    Tasks(Vec<Task>),
    /// The index in the text form of the state folder's `conversations.idx` (`haetty_cc::convo::Index`), which has
    /// its own version line. Transcript text: never logged.
    Conversations {
        since: u64,
        index: Secret<String>,
        read: IndexRead,
    },
    Toolset {
        session: SessionId,
        folder: String,
        toolset: Box<Toolset>,
    },
    GitDiff {
        session: SessionId,
        scope: GitScope,
        result: Result<GitAnswer, String>,
    },
    Lessons {
        session: SessionId,
        lessons: Option<Box<Lessons>>,
    },
    Tokens {
        session: SessionId,
        tokens: Option<TokenTotals>,
    },
    /// `top` is the id of the session's first program (never a target), 0 when it is gone.
    Processes {
        session: SessionId,
        top: u32,
        rows: Vec<ProcessRow>,
    },
    /// Not answered: the role, an unknown or hidden session, a path outside the session's repository, or busy.
    Refused {
        query: Query,
        why: String,
    },
}

/// One process of a session. `start` is the start time (Linux: ticks since boot; Windows: the creation time), which
/// with `pid` names the process for `EndProcess`. `command` is the command line, only for Control and never logged.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ProcessRow {
    pub pid: u32,
    pub ppid: u32,
    pub start: u64,
    pub name: String,
    pub command: Option<Secret<String>>,
    pub cpu_ms: u64,
    pub rss_kb: u64,
    /// Found by the session's marker, not by the tree: it left the session's process tree.
    pub left: bool,
}

/// What a refresh of the conversation index read.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IndexRead {
    pub files: u64,
    pub read: u64,
    pub reread: u64,
    pub bytes: u64,
    pub took_ms: u64,
    /// Conversations left out by the size cap.
    pub cut: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum GitAnswer {
    Summary { summary: GitSummary, branch: Option<String> },
    Files(Box<Collected>),
}

/// A repository's changes against `HEAD` in numbers (a shell tab's sidebar).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct GitSummary {
    /// The repository's top-level folder; the files are shown relative to it.
    pub top: String,
    /// (full path, added, removed) of tracked changes against HEAD.
    pub files: Vec<(String, u64, u64)>,
    pub untracked: usize,
}

/// One file of a git view. `before`/`after` are `None` when not read; `why` then says why.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    /// Relative to the top-level folder, `/`-separated.
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub why: Option<String>,
}

/// A git view's files (DESIGN.md §3.13). File text: never logged.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Collected {
    pub top: PathBuf,
    pub files: Vec<FileDiff>,
    /// Changed files in all (`files` may hold fewer).
    pub changed: usize,
    /// What a limit cut short.
    pub notes: Vec<String>,
    pub elapsed: Duration,
    /// Bytes read (both sides).
    pub bytes: u64,
}

/// A repository's lessons (stage PL): the lessons file as text (`haetty_cc::lessons::Book`), `docs/RULES.md`'s counts.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Lessons {
    pub path: String,
    pub root: Option<String>,
    pub book: Secret<String>,
    pub rules: Option<RuleCounts>,
    /// Changes when either file changes; `GetLessons`'s `known`.
    pub stamp: u64,
    /// The pair of files is the one `known` named: `book` and `rules` are left empty.
    pub unchanged: bool,
}

/// The counts of docs/RULES.md.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RuleCounts {
    pub total: usize,
    /// Rows whose enforcement is `none`.
    pub none: usize,
    /// Rows whose enforcement starts with `Partial`.
    pub partial: usize,
}

/// A transcript's token totals (`haetty_cc::transcript::Summary`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenTotals {
    pub responses: u64,
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
    pub context: u64,
}

/// Where Claude Code keeps a server (`claude mcp add --scope`).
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
    /// `stdio`, `http`, `sse`, `ws`, or what the file says.
    pub transport: String,
}

/// What Claude Code has connected for a project (stage P5; `haetty_cc::toolset::scan`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Toolset {
    /// The project's root: its git top folder, else the folder itself.
    pub root: PathBuf,
    /// Nearest scope first (local, project, user), each by name; a name in two scopes is listed twice.
    pub servers: Vec<Server>,
    pub skills: usize,
    pub commands: usize,
    pub agents: usize,
    pub plugins: usize,
    /// Hook events and how many handlers each has, in the order first seen.
    pub hooks: Vec<(String, usize)>,
    /// Files that exist but could not be read or parsed.
    pub unreadable: Vec<PathBuf>,
}

/// An orchestrator task (DESIGN.md §8.1): one file `tasks/<id>.task` per task in the state folder (`key=value` lines,
/// `\`, newline and tab escaped).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub description: String,
    /// What the worker may touch (blank: the whole repository).
    pub scope: String,
    /// Files to start from, comma-separated (blank: none named).
    pub related: String,
    /// Claude Code's `--model` (blank: its default).
    pub model: String,
    /// Claude Code's `--effort` (blank: its default).
    pub effort: String,
    /// The repository's top-level folder.
    pub repo: String,
    pub base: String,
    pub branch: String,
    pub worktree: String,
    /// The briefing file, a copy of what the first prompt carries: beside the task record, not in the repository.
    pub briefing: String,
    pub created_ms: u64,
    /// The worker's session when the task has no worktree of its own (`haetty handoff` to a new tab or window).
    pub session: String,
    /// The session that handed over to this one (`haetty handoff`), or that made the task (`haetty task new`).
    pub parent: String,
    /// The lesson group the worker encodes (stage PL, `haetty lesson encode`).
    pub lesson: String,
}

impl Task {
    /// Whether `folder` is this task's worktree: with or without a separator at its end, and on Windows in any
    /// spelling `crate::paths::same_folder_spelling` takes for one folder.
    pub fn is_folder(&self, folder: &str) -> bool {
        fn t(s: &str) -> &str {
            s.trim_end_matches(['/', '\\'])
        }
        !self.worktree.is_empty() && crate::paths::same_folder_spelling(t(folder), t(&self.worktree))
    }

    /// Whether a session in `folder` with the id `session` is this task's worker.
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
            _ => {}
        }
    }
    (!t.id.is_empty() && (!t.worktree.is_empty() || !t.session.is_empty())).then_some(t)
}

pub fn task_number(id: &str) -> u64 {
    id.strip_prefix('t').and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// Every task of `dir` (the state folder's `tasks`), by number.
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
