use std::collections::HashMap;
use std::path::{Path, PathBuf};

use haetty_core::Cell;
use haetty_proto::query::Collected;

use crate::diffview::{self, DiffLayoutPref, DiffView, Layout, Rect};
use crate::gitconflict::{self, ConflictFile, ConflictKey, ConflictView};
use crate::gitgraph;
use crate::githubs::{self, Fail, Hub, Item, Kind};
use crate::gitops::{Op, Outcome};
use crate::gitrepos::{self, Branch, Change, Commit, Key as RepoKey, Repo, Status, Worktree};
use crate::ui::{blank, fit, put, Greys};

#[derive(Debug)]
pub enum Event {
    Status(u64, RepoKey, Result<Status, String>),
    Log(u64, RepoKey, Result<Vec<Commit>, String>),
    Diff(u64, What, Result<Collected, String>),
    Done(u64),
    Changes(u64, RepoKey, Result<Vec<Change>, String>),
    FileDiff(u64, Target, Result<Collected, String>, bool),
    Wrote(u64, Wrote, Result<(), String>),
    Hunk(u64, bool, Result<(), String>),
    Message(u64, Result<String, String>),
    Saved(bool, Result<String, String>),
    Branches(u64, RepoKey, Result<Vec<Branch>, String>),
    Worktrees(u64, RepoKey, Result<Vec<Worktree>, String>),
    Repos(u64, Vec<Repo>),
    RemoteRepos(u64, String, Result<Vec<Repo>, String>),
    RemoteDone(u64, String, usize),
    Linked(u64, String, Box<Event>),
    Did(Did, Result<(), String>),
    Ops(u64, PathBuf, Option<Op>),
    Unmerged(u64, PathBuf, Result<Vec<String>, String>),
    Ran(u64, Ran, PathBuf, Outcome),
    Aborted(u64, PathBuf, Result<(), String>),
    Conflict(u64, PathBuf, Result<ConflictFile, String>),
    Hub(u64, PathBuf, Vec<Hub>, usize, Kind, Result<Vec<Item>, Fail>),
    HubDone(u64, PathBuf, Result<(), Fail>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    Merge,
    Rebase,
    Continue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Switched,
    Created,
    Renamed,
    Deleted,
    Added,
    Removed,
}

impl Did {
    pub fn worktree(self) -> bool {
        matches!(self, Did::Added | Did::Removed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Branch(String),
    Worktree(PathBuf),
    Merge { name: String, current: String },
    Rebase { name: String, current: String },
    Push { remote: String, branch: String, args: Vec<String> },
    Abort(Op),
    Checkout(Hub, u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    Commit,
    Branch,
    Rename(String),
    Worktree,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrote {
    Staged,
    Unstaged,
    StagedAll,
    UnstagedAll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub top: PathBuf,
    pub path: String,
    pub staged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Group(String),
    File { path: String, staged: bool, letter: char },
}

pub fn lines(items: &[Change]) -> Vec<Line> {
    let staged: Vec<&Change> = items.iter().filter(|c| c.staged()).collect();
    let open: Vec<&Change> = items.iter().filter(|c| c.not_staged()).collect();
    let mut out = vec![];
    if !staged.is_empty() {
        out.push(Line::Group(format!("Staged ({})", staged.len())));
        for c in staged {
            out.push(Line::File { path: c.path.clone(), staged: true, letter: c.index });
        }
    }
    if !open.is_empty() {
        out.push(Line::Group(format!("Not staged ({})", open.len())));
        for c in open {
            let letter = if c.unmerged() { 'U' } else { c.worktree };
            out.push(Line::File { path: c.path.clone(), staged: false, letter });
        }
    }
    out
}

fn file_rows(lines: &[Line]) -> Vec<usize> {
    lines.iter().enumerate().filter(|(_, l)| matches!(l, Line::File { .. })).map(|(i, _)| i).collect()
}

pub struct ChangeList {
    pub host: Option<String>,
    pub top: PathBuf,
    pub items: Option<Result<Vec<Change>, String>>,
    pub at: usize,
    scroll: usize,
}

impl ChangeList {
    fn lines(&self) -> Vec<Line> {
        match &self.items {
            Some(Ok(i)) => lines(i),
            _ => vec![],
        }
    }

    pub fn selected(&self) -> Option<(String, bool)> {
        match self.lines().get(self.at) {
            Some(Line::File { path, staged, .. }) => Some((path.clone(), *staged)),
            _ => None,
        }
    }

    pub fn counts(&self) -> (usize, usize) {
        match &self.items {
            Some(Ok(i)) => (i.iter().filter(|c| c.staged()).count(), i.iter().filter(|c| c.not_staged()).count()),
            _ => (0, 0),
        }
    }

    fn move_by(&mut self, to: isize) {
        let rows = file_rows(&self.lines());
        if rows.is_empty() {
            return;
        }
        let pos = rows.iter().position(|r| *r == self.at).unwrap_or(0) as isize;
        self.at = rows[(pos + to).clamp(0, rows.len() as isize - 1) as usize];
    }
}

pub struct BranchList {
    pub host: Option<String>,
    pub top: PathBuf,
    pub items: Option<Result<Vec<Branch>, String>>,
    pub at: usize,
    scroll: usize,
}

pub struct WorktreeList {
    pub host: Option<String>,
    pub top: PathBuf,
    pub items: Option<Result<Vec<Worktree>, String>>,
    pub at: usize,
    scroll: usize,
}

pub struct ConflictList {
    pub top: PathBuf,
    pub files: Option<Result<Vec<String>, String>>,
    pub at: usize,
    scroll: usize,
}

pub enum HubItems {
    Reading,
    None,
    List(Vec<Item>),
    Failed(Fail),
}

pub struct HubView {
    pub top: PathBuf,
    pub hubs: Vec<Hub>,
    pub at: usize,
    pub kind: Kind,
    pub items: HubItems,
    pub selected: usize,
    scroll: usize,
}

impl HubView {
    fn hub(&self) -> Option<&Hub> {
        self.hubs.get(self.at)
    }

    fn list(&self) -> &[Item] {
        match &self.items {
            HubItems::List(l) => l,
            _ => &[],
        }
    }

    fn item(&self) -> Option<&Item> {
        self.list().get(self.selected)
    }

    fn move_by(&mut self, to: isize) {
        let n = self.list().len();
        if n > 0 {
            self.selected = (self.selected as isize + to).clamp(0, n as isize - 1) as usize;
        }
    }

    fn kind_word(&self) -> &'static str {
        self.hub().map_or(githubs::Tool::Gh, |h| h.tool).kind_word(self.kind)
    }
}

pub struct OpenConflict {
    pub top: PathBuf,
    pub view: ConflictView,
    pub disk: String,
}

pub struct Typing {
    pub kind: Typed,
    pub amend: bool,
    pub text: String,
    pub orig: String,
    pub busy: bool,
}

const MAX_MESSAGE: usize = 500;
pub const FILE_KEYS_STAGE: &str = "s: stage this hunk · j/k · space/b · ]/[ hunk · v layout · esc: back to the changes";
pub const FILE_KEYS_UNSTAGE: &str =
    "u: unstage this hunk · j/k · space/b · ]/[ hunk · v layout · esc: back to the changes";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Tree,
    Commit(String, Commit),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    Refresh,
    Log(PathBuf),
    Commit(PathBuf, Commit),
    Tree(PathBuf),
    Tab(PathBuf),
    Fetch(PathBuf),
    Changes(PathBuf),
    Stage(PathBuf, String),
    Unstage(PathBuf, String),
    StageAll(PathBuf),
    UnstageAll(PathBuf),
    FileDiff(Target),
    Hunk(Target, usize),
    HeadMessage(PathBuf),
    Save(PathBuf, String),
    Amend(PathBuf, String, bool),
    Branches(PathBuf),
    Switch(PathBuf, String),
    NewBranch(PathBuf, String),
    RenameBranch(PathBuf, String, String),
    DeleteBranch(PathBuf, String),
    Worktrees(PathBuf),
    AddWorktree(PathBuf, String, PathBuf),
    RemoveWorktree(PathBuf, PathBuf),
    Adopted(PathBuf),
    Pull(PathBuf),
    Push(PathBuf),
    PushTab(PathBuf, Vec<String>),
    Merge(PathBuf, String),
    Rebase(PathBuf, String),
    Conflicts(PathBuf),
    ReadConflict(PathBuf, String),
    Chose(PathBuf),
    Resolve(PathBuf),
    Edit(PathBuf, String),
    Abort(PathBuf, Op),
    Continue(PathBuf, Op),
    Hubs(PathBuf),
    HubRead(PathBuf, Hub, Kind),
    HubOpen(String),
    HubCheckout(PathBuf, Hub, u64),
    HubNew(PathBuf, githubs::Tool),
    HubLog(&'static str),
    Remote(String, PathBuf, Go),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Go {
    Log,
    Changes,
    Branches,
    Worktrees,
    Tree,
    Commit(Commit),
    Fetch,
    Pull,
    Tab,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostRow {
    pub host: String,
    pub line: Option<String>,
    pub reading: bool,
}

enum Row {
    Host(usize),
    Repo(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Repos,
    Log,
    Changes,
    Branches,
    Worktrees,
    Conflicts,
    Hubs,
}

pub struct Look {
    pub pref: DiffLayoutPref,
    pub split_cols: usize,
    pub syntax: bool,
}

pub struct GitScreen {
    pub repos: Vec<Repo>,
    pub hosts: Vec<HostRow>,
    pub status: HashMap<RepoKey, Result<Status, String>>,
    pub logs: HashMap<RepoKey, Result<Vec<Commit>, String>>,
    pub graphs: HashMap<RepoKey, Vec<String>>,
    pub changes: Option<ChangeList>,
    pub typing: Option<Typing>,
    pub branches: Option<BranchList>,
    pub worktrees: Option<WorktreeList>,
    pub ops: HashMap<PathBuf, Option<Op>>,
    pub conflicts: Option<ConflictList>,
    pub hub: Option<HubView>,
    pub open: Option<OpenConflict>,
    pub working: Option<String>,
    pub confirm: Option<Ask>,
    pub extra: Vec<PathBuf>,
    pub file: Option<Target>,
    size: (usize, usize),
    pub not_repos: Vec<PathBuf>,
    pub selected: usize,
    pub focus: Focus,
    pub commit: usize,
    want: Option<String>,
    repo_scroll: usize,
    log_scroll: usize,
    pub note: Option<String>,
    pub diff: Option<DiffView>,
    pub waiting_diff: Option<String>,
    pub look: Look,
    pub gen: u64,
    pub reading: bool,
}

const LIST_TOP: usize = 3;
pub const FETCH_ARGS: [&str; 3] = ["fetch", "--all", "--prune"];
pub const HUB_KEYS: &str =
    "↑↓ · Enter: browser · C: checkout · n: new in a tab · i: pulls/issues · s: next remote · r: read again · ←: back";
pub const DIFF_KEYS: &str = "j/k · space/b · g/G · n/p file · ]/[ hunk · v layout · esc: back to the list";

pub fn safe_push_args(args: &[String]) -> bool {
    let name = |a: &str| !a.is_empty() && !a.starts_with('-') && !a.starts_with('+') && !a.contains(['+', ':', ' ']);
    match args {
        [push, remote, spec] if push == "push" => match spec.split_once(':') {
            Some((b, u)) => name(remote) && name(b) && name(u),
            None => false,
        },
        [push, flag, remote, branch] if push == "push" && flag == "-u" => name(remote) && name(branch),
        _ => false,
    }
}

fn short(p: &Path) -> String {
    crate::sessionview::home_short(&p.to_string_lossy())
}

pub fn status_text(s: Option<&Result<Status, String>>) -> String {
    let s = match s {
        None => return "…".into(),
        Some(Err(e)) => return format!("not read: {e}"),
        Some(Ok(s)) => s,
    };
    let mut t = if s.detached { format!("detached {}", s.branch) } else { s.branch.clone() };
    if s.ahead > 0 {
        t.push_str(&format!(" ↑{}", s.ahead));
    }
    if s.behind > 0 {
        t.push_str(&format!(" ↓{}", s.behind));
    }
    let mut parts = vec![];
    if s.changed > 0 {
        parts.push(format!("{} changed", s.changed));
    }
    if s.unmerged > 0 {
        parts.push(format!("{} unmerged", s.unmerged));
    }
    if s.untracked > 0 {
        parts.push(format!("{} untracked", s.untracked));
    }
    if s.no_commit {
        parts.push("no commit yet".into());
    }
    if parts.is_empty() {
        parts.push("clean".into());
    }
    format!("{t} · {}", parts.join(" · "))
}

pub fn branch_line(b: &Branch) -> String {
    let mark = if b.current { '*' } else { ' ' };
    let mut t = format!("{mark} {}", b.name);
    if let Some(u) = &b.upstream {
        t.push_str(&format!("  {u}"));
        if b.gone {
            t.push_str(" gone");
        }
        if b.ahead > 0 {
            t.push_str(&format!(" ↑{}", b.ahead));
        }
        if b.behind > 0 {
            t.push_str(&format!(" ↓{}", b.behind));
        }
    }
    t
}

fn worktree_text(w: &Worktree, remote: bool) -> String {
    let label = match (&w.branch, &w.detached) {
        (Some(b), _) => b.clone(),
        (None, Some(d)) => format!("detached {d}"),
        _ => "no branch".to_string(),
    };
    let place = if remote { w.path.to_string_lossy().into_owned() } else { short(&w.path) };
    let mut t = format!("{label}  {place}");
    for (on, word) in [(w.main, "main"), (w.locked, "locked"), (w.prunable, "prunable")] {
        if on {
            t.push_str(&format!(" · {word}"));
        }
    }
    t
}

pub fn item_line(i: &Item, kind: Kind) -> String {
    let draft = if i.draft { "draft · " } else { "" };
    let mut t = format!("#{} {draft}{}", i.number, i.title);
    let mut tail = vec![&i.author];
    if kind == Kind::Pulls {
        tail.push(&i.branch);
    }
    for part in tail.into_iter().filter(|p| !p.is_empty()) {
        t.push_str(&format!(" · {part}"));
    }
    t
}

pub fn commit_line(c: &Commit) -> String {
    let refs = if c.refs.is_empty() { String::new() } else { format!("  [{}]", c.refs) };
    format!("{}  {}  {}{refs}", c.short, c.date, c.subject)
}

pub fn commit_header(repo: &str, c: &Commit, files: usize) -> String {
    format!("[commit {}] {repo} · {} · {} · {files} file(s)", c.short, c.date, c.subject)
}

impl GitScreen {
    pub fn new(repos: Vec<Repo>, not_repos: Vec<PathBuf>, look: Look) -> GitScreen {
        GitScreen {
            repos,
            hosts: vec![],
            status: HashMap::new(),
            logs: HashMap::new(),
            graphs: HashMap::new(),
            changes: None,
            typing: None,
            branches: None,
            worktrees: None,
            ops: HashMap::new(),
            conflicts: None,
            hub: None,
            open: None,
            working: None,
            confirm: None,
            extra: vec![],
            file: None,
            size: (120, 30),
            not_repos,
            selected: 0,
            focus: Focus::Repos,
            commit: 0,
            want: None,
            repo_scroll: 0,
            log_scroll: 0,
            note: None,
            diff: None,
            waiting_diff: None,
            look,
            gen: 0,
            reading: false,
        }
    }

    pub fn current(&self) -> Option<&Repo> {
        self.repos.get(self.selected)
    }

    fn log(&self) -> Option<&Result<Vec<Commit>, String>> {
        self.logs.get(&self.current()?.key())
    }

    fn commits(&self) -> &[Commit] {
        match self.log() {
            Some(Ok(c)) => c,
            _ => &[],
        }
    }

    pub fn dirty_count(&self) -> usize {
        self.status.values().filter(|s| matches!(s, Ok(s) if s.dirty())).count()
    }

    pub fn read_count(&self) -> usize {
        self.status.len()
    }

    pub fn needs_log(&self) -> Option<RepoKey> {
        let r = self.current()?;
        (!self.logs.contains_key(&r.key())).then(|| r.key())
    }

    pub fn log_action(&mut self, k: RepoKey) -> Key {
        match k {
            (None, top) => Key::Log(top),
            (Some(host), top) => self.remote_go(host, top, Go::Log),
        }
    }

    pub fn host_line(&self, host: &str) -> Option<&str> {
        self.hosts.iter().find(|h| h.host == host).and_then(|h| h.line.as_deref())
    }

    fn remote_go(&mut self, host: String, top: PathBuf, go: Go) -> Key {
        match self.host_line(&host).map(str::to_string) {
            Some(line) => {
                self.note = Some(line);
                Key::Stay
            }
            None => Key::Remote(host, top, go),
        }
    }

    fn current_remote(&self) -> Option<(String, PathBuf)> {
        let r = self.current()?;
        r.host.clone().map(|h| (h, r.top.clone()))
    }

    pub fn remote_repos(&self) -> Vec<Repo> {
        self.repos.iter().filter(|r| r.host.is_some()).cloned().collect()
    }

    pub fn set_hosts(&mut self, mut hosts: Vec<HostRow>, repos: Vec<Repo>) {
        hosts.sort_by(|a, b| a.host.cmp(&b.host));
        let keep = self.current().map(Repo::key);
        let mut remote: Vec<Repo> =
            repos.into_iter().filter(|r| r.host.as_ref().is_some_and(|h| hosts.iter().any(|x| &x.host == h))).collect();
        remote.sort_by(|a, b| a.host.cmp(&b.host));
        self.repos.retain(|r| r.host.is_none());
        self.repos.extend(remote);
        self.hosts = hosts;
        let listed: Vec<RepoKey> = self.repos.iter().map(Repo::key).collect();
        let gone = |k: &RepoKey| k.0.is_some() && !listed.contains(k);
        self.status.retain(|k, _| !gone(k));
        self.logs.retain(|k, _| !gone(k));
        self.graphs.retain(|k, _| !gone(k));
        self.selected = keep.and_then(|k| listed.iter().position(|l| *l == k)).unwrap_or(self.selected);
        self.selected = self.selected.min(self.repos.len().saturating_sub(1));
    }

    pub fn set_host_reading(&mut self, host: &str, reading: bool) {
        if let Some(h) = self.hosts.iter_mut().find(|h| h.host == host) {
            h.reading = reading;
        }
    }

    fn rows_list(&self) -> Vec<Row> {
        let mut rows: Vec<Row> =
            (0..self.repos.len()).filter(|i| self.repos[*i].host.is_none()).map(Row::Repo).collect();
        for (j, h) in self.hosts.iter().enumerate() {
            rows.push(Row::Host(j));
            rows.extend(
                (0..self.repos.len())
                    .filter(|i| self.repos[*i].host.as_deref() == Some(h.host.as_str()))
                    .map(Row::Repo),
            );
        }
        rows
    }

    fn selected_row(&self) -> usize {
        self.rows_list().iter().position(|r| matches!(r, Row::Repo(i) if *i == self.selected)).unwrap_or(0)
    }

    fn host_head(&self, h: &HostRow) -> String {
        let short = crate::hosts::short(&h.host);
        match &h.line {
            Some(l) if l.starts_with(short) => l.clone(),
            Some(l) => format!("{short} · {l}"),
            None if h.reading => format!("{short} · connected · reading"),
            None => format!("{short} · connected"),
        }
    }

    fn is_down(&self, r: &Repo) -> bool {
        r.host.as_deref().is_some_and(|h| self.host_line(h).is_some())
    }

    fn place(&self, r: &Repo) -> String {
        if r.host.is_some() {
            r.top.to_string_lossy().into_owned()
        } else {
            short(&r.top)
        }
    }

    pub fn head(&self) -> String {
        let n = self.repos.len();
        let mut t = format!("Git · {n} repositor{}", if n == 1 { "y" } else { "ies" });
        if self.reading {
            t.push_str(&format!(" · reading {} of {n}", self.read_count()));
        } else {
            t.push_str(&format!(" · {} with changes", self.dirty_count()));
        }
        if !self.not_repos.is_empty() {
            let k = self.not_repos.len();
            t.push_str(&format!(" · git-repos: {k} folder{} not in a repository", if k == 1 { "" } else { "s" }));
        }
        t
    }

    pub fn keys_line(&self) -> &'static str {
        if self.diff.is_some() || self.typing.is_some() {
            return "";
        }
        if self.current().is_some_and(|r| r.host.is_some()) {
            return match self.focus {
                Focus::Repos => {
                    "Enter: log · c: changes · b: branches · w: worktrees · d: tree · f: fetch · p: pull · t: tab there · Esc"
                }
                Focus::Log => {
                    "Enter: diff · c: changes · b: branches · w: worktrees · d: tree · f: fetch · p: pull · t: tab there · ←"
                }
                Focus::Changes => "↑↓ · b: branches · w: worktrees · d: tree · f: fetch · p: pull · t: tab there · ←: back",
                Focus::Branches => "↑↓ · c: changes · w: worktrees · d: tree · f: fetch · p: pull · t: tab there · ←: back",
                Focus::Worktrees => "↑↓ · t: tab there · c: changes · b: branches · d: tree · f: fetch · p: pull · ←: back",
                Focus::Conflicts | Focus::Hubs => "",
            };
        }
        match self.focus {
            Focus::Repos => {
                "Enter: log · c: changes · b: branches · w: trees · d: tree · f: fetch · p/P: pull/push · x: merge · t: tab · H: hubs"
            }
            Focus::Log => {
                "Enter: diff · c: changes · b: branches · w: worktrees · d: tree · f: fetch · p/P: pull/push · x: merge · t: tab · ←"
            }
            Focus::Changes => {
                "↑↓ Space: toggle · +/-: all · Enter: diff · c: commit · a: amend · b: branches · p/P: pull/push · x: merge · ←: back"
            }
            Focus::Branches => {
                "↑↓ Enter: switch · n: new · m: rename · D: delete · M: merge · R: rebase · p/P: pull/push · x: merge · w · ←: back"
            }
            Focus::Worktrees => {
                "↑↓ Enter: select · t: tab there · n: new · D: remove · b: branches · p/P: pull/push · x: merge · c · ←: back"
            }
            Focus::Conflicts => {
                "↑↓ Enter: open · A: abort · C: continue · b: branches · c: changes · p/P: pull/push · w: worktrees · ←: back"
            }
            Focus::Hubs => HUB_KEYS,
        }
    }

    fn page(height: usize) -> usize {
        height.saturating_sub(LIST_TOP + 2).max(1)
    }

    fn move_repo(&mut self, to: isize) -> Key {
        if self.repos.is_empty() {
            return Key::Stay;
        }
        let at = (self.selected as isize + to).clamp(0, self.repos.len() as isize - 1) as usize;
        if at != self.selected {
            self.selected = at;
            self.commit = 0;
            self.want = None;
            self.log_scroll = 0;
            self.changes = None;
            self.branches = None;
            self.worktrees = None;
            self.conflicts = None;
            self.hub = None;
        }
        match self.needs_log() {
            Some(k) => self.log_action(k),
            None => Key::Stay,
        }
    }

    fn move_commit(&mut self, to: isize) {
        let n = self.commits().len();
        if n > 0 {
            self.commit = (self.commit as isize + to).clamp(0, n as isize - 1) as usize;
        }
    }

    pub fn key(&mut self, key: &str, shift: bool, w: usize, h: usize) -> Key {
        self.size = (w, h);
        if self.typing.is_some() {
            return self.typing_key(key);
        }
        if self.open.is_some() {
            return self.conflict_key(key, shift, h);
        }
        if let Some(d) = self.diff.as_mut() {
            let layout = d.layout(w, self.look.pref, self.look.split_cols);
            d.set_flash(None);
            if let Some(t) = self.file.clone() {
                if matches!((key, shift, t.staged), ("s", false, false) | ("u", false, true)) {
                    return match d.selected_hunk() {
                        Some(k) => Key::Hunk(t, k),
                        None => {
                            d.set_flash(Some("no change in this view".into()));
                            Key::Stay
                        }
                    };
                }
            }
            let key = match key {
                "n" => "]",
                "p" => "[",
                k => k,
            };
            match d.key(key, shift, h, layout) {
                diffview::Key::Close => {
                    self.diff = None;
                    self.file = None;
                }
                diffview::Key::ToggleLayout => {
                    let (next, pref) = match layout {
                        Layout::Split => (Layout::Stacked, DiffLayoutPref::Stacked),
                        Layout::Stacked => (Layout::Split, DiffLayoutPref::Split),
                    };
                    self.look.pref = pref;
                    d.key("", false, h, next);
                }
                _ => {}
            }
            return Key::Stay;
        }
        if let Some(ask) = self.confirm.take() {
            return self.answer(ask, key);
        }
        if let Some(k) = self.remote_gate(key, shift) {
            self.keep_in_view(h);
            return k;
        }
        let own = match self.focus {
            Focus::Changes => self.changes_key(key, shift, h),
            Focus::Branches => self.branches_key(key, shift, h),
            Focus::Worktrees => self.worktrees_key(key, shift, h),
            Focus::Conflicts => self.conflicts_key(key, shift, h),
            Focus::Hubs => self.hubs_key(key, shift, h),
            _ => None,
        };
        if let Some(k) = own {
            self.keep_in_view(h);
            return k;
        }
        let page = Self::page(h) as isize;
        let top = self.current().map(|r| r.top.clone());
        let k = match (self.focus, key, shift) {
            (Focus::Repos, "escape", _) | (Focus::Repos, "q", false) => Key::Close,
            (Focus::Log, "escape", _) | (Focus::Log, "left", _) | (Focus::Log, "h", false) => {
                self.focus = Focus::Repos;
                Key::Stay
            }
            (Focus::Repos | Focus::Log | Focus::Branches | Focus::Worktrees | Focus::Conflicts, "c", false) => {
                self.open_changes()
            }
            (_, "p", false) => top.map_or(Key::Stay, Key::Pull),
            (_, "p", true) => top.map_or(Key::Stay, Key::Push),
            (_, "x", false) => self.open_conflicts(),
            (_, "b", false) => self.open_branches(),
            (_, "w", false) => self.open_worktrees(),
            (_, "tab", _) => match self.focus {
                Focus::Repos => {
                    self.focus = Focus::Log;
                    Key::Stay
                }
                Focus::Log => self.open_changes(),
                Focus::Changes | Focus::Branches | Focus::Worktrees | Focus::Conflicts | Focus::Hubs => {
                    self.focus = Focus::Repos;
                    Key::Stay
                }
            },
            (Focus::Repos, "h", true) => self.open_hubs(),
            (_, "r", false) => Key::Refresh,
            (_, "d", false) => top.map_or(Key::Stay, Key::Tree),
            (_, "t", false) => top.map_or(Key::Stay, Key::Tab),
            (_, "f", false) => top.map_or(Key::Stay, Key::Fetch),
            (Focus::Repos, "down" | "j", _) => self.move_repo(1),
            (Focus::Repos, "up" | "k", _) => self.move_repo(-1),
            (Focus::Repos, "pagedown", _) => self.move_repo(page),
            (Focus::Repos, "pageup", _) => self.move_repo(-page),
            (Focus::Repos, "home", _) => self.move_repo(-(self.repos.len() as isize)),
            (Focus::Repos, "end", _) => self.move_repo(self.repos.len() as isize),
            (Focus::Repos, "enter" | "right" | "l", _) => {
                if !self.commits().is_empty() {
                    self.focus = Focus::Log;
                }
                Key::Stay
            }
            (Focus::Log, "down" | "j", _) => {
                self.move_commit(1);
                Key::Stay
            }
            (Focus::Log, "up" | "k", _) => {
                self.move_commit(-1);
                Key::Stay
            }
            (Focus::Log, "pagedown", _) => {
                self.move_commit(page);
                Key::Stay
            }
            (Focus::Log, "pageup", _) => {
                self.move_commit(-page);
                Key::Stay
            }
            (Focus::Log, "home", _) => {
                self.commit = 0;
                Key::Stay
            }
            (Focus::Log, "end", _) => {
                self.move_commit(self.commits().len() as isize);
                Key::Stay
            }
            (Focus::Log, "enter", _) => match (top, self.commits().get(self.commit)) {
                (Some(t), Some(c)) => Key::Commit(t, c.clone()),
                _ => Key::Stay,
            },
            _ => Key::Stay,
        };
        self.keep_in_view(h);
        k
    }

    fn remote_gate(&mut self, key: &str, shift: bool) -> Option<Key> {
        let (host, top) = self.current_remote()?;
        let read_only = |s: &mut GitScreen| {
            s.note = Some(crate::gitremote::read_only_note(&host));
            Key::Stay
        };
        let write = match self.focus {
            Focus::Changes => matches!(key, "space" | "+" | "=" | "-" | "c" | "a"),
            Focus::Branches => matches!(key, "enter" | "n" | "m") || (shift && matches!(key, "r" | "d")),
            Focus::Worktrees => key == "n" || (shift && key == "d"),
            _ => false,
        };
        if write || key == "x" || (shift && matches!(key, "p" | "h")) {
            return Some(read_only(self));
        }
        match (self.focus, key, shift) {
            (Focus::Changes, "enter", _) => {
                self.note = Some(crate::gitremote::FILE_DIFF_NOTE.into());
                Some(Key::Stay)
            }
            (Focus::Worktrees, "enter", _) => Some(Key::Stay),
            (Focus::Log, "enter", _) => Some(match self.commits().get(self.commit).cloned() {
                Some(c) => self.remote_go(host, top, Go::Commit(c)),
                None => Key::Stay,
            }),
            (Focus::Worktrees, "t", false) => Some(match self.selected_worktree() {
                Some(w) => self.remote_go(host, w.path, Go::Tab),
                None => Key::Stay,
            }),
            (_, "p", false) => Some(self.remote_go(host, top, Go::Pull)),
            (_, "f", false) => Some(self.remote_go(host, top, Go::Fetch)),
            (_, "d", false) => Some(self.remote_go(host, top, Go::Tree)),
            (_, "t", false) => Some(self.remote_go(host, top, Go::Tab)),
            _ => None,
        }
    }

    fn open_changes(&mut self) -> Key {
        let Some(top) = self.current().map(|r| r.top.clone()) else { return Key::Stay };
        let host = self.current().and_then(|r| r.host.clone());
        self.focus = Focus::Changes;
        let keep = self.changes.take().filter(|c| c.host == host && c.top == top);
        self.changes = Some(match keep {
            Some(c) => c,
            None => ChangeList { host: host.clone(), top: top.clone(), items: None, at: 0, scroll: 0 },
        });
        match host {
            Some(h) => self.remote_go(h, top, Go::Changes),
            None => Key::Changes(top),
        }
    }

    fn changes_key(&mut self, key: &str, shift: bool, h: usize) -> Option<Key> {
        let page = Self::page(h) as isize;
        let top = self.current().map(|r| r.top.clone())?;
        let sel = self.changes.as_ref().and_then(ChangeList::selected);
        let go = |s: &mut GitScreen, by: isize| {
            if let Some(c) = s.changes.as_mut() {
                c.move_by(by);
            }
            Key::Stay
        };
        let k = match (key, shift) {
            ("escape" | "left" | "h", _) => {
                self.focus = Focus::Repos;
                Key::Stay
            }
            ("down" | "j", _) => go(self, 1),
            ("up" | "k", _) => go(self, -1),
            ("pagedown", _) => go(self, page),
            ("pageup", _) => go(self, -page),
            ("home", _) => go(self, -1_000_000),
            ("end", _) => go(self, 1_000_000),
            ("space", false) => match sel {
                Some((path, true)) => Key::Unstage(top, path),
                Some((path, false)) => Key::Stage(top, path),
                None => Key::Stay,
            },
            ("+" | "=", _) => Key::StageAll(top),
            ("-", false) => Key::UnstageAll(top),
            ("enter", _) => match sel {
                Some((path, staged)) => Key::FileDiff(Target { top, path, staged }),
                None => Key::Stay,
            },
            ("c", false) => {
                self.start_commit();
                Key::Stay
            }
            ("a", false) => self.start_amend(top),
            _ => return None,
        };
        Some(k)
    }

    fn open_branches(&mut self) -> Key {
        let Some(top) = self.current().map(|r| r.top.clone()) else { return Key::Stay };
        let host = self.current().and_then(|r| r.host.clone());
        self.focus = Focus::Branches;
        let keep = self.branches.take().filter(|c| c.host == host && c.top == top);
        self.branches = Some(match keep {
            Some(c) => c,
            None => BranchList { host: host.clone(), top: top.clone(), items: None, at: 0, scroll: 0 },
        });
        match host {
            Some(h) => self.remote_go(h, top, Go::Branches),
            None => Key::Branches(top),
        }
    }

    fn open_worktrees(&mut self) -> Key {
        let Some(top) = self.current().map(|r| r.top.clone()) else { return Key::Stay };
        let host = self.current().and_then(|r| r.host.clone());
        self.focus = Focus::Worktrees;
        let keep = self.worktrees.take().filter(|c| c.host == host && c.top == top);
        self.worktrees = Some(match keep {
            Some(c) => c,
            None => WorktreeList { host: host.clone(), top: top.clone(), items: None, at: 0, scroll: 0 },
        });
        match host {
            Some(h) => self.remote_go(h, top, Go::Worktrees),
            None => Key::Worktrees(top),
        }
    }

    fn selected_branch(&self) -> Option<Branch> {
        let l = self.branches.as_ref()?;
        match l.items.as_ref()? {
            Ok(items) => items.get(l.at).cloned(),
            Err(_) => None,
        }
    }

    fn selected_worktree(&self) -> Option<Worktree> {
        let l = self.worktrees.as_ref()?;
        match l.items.as_ref()? {
            Ok(items) => items.get(l.at).cloned(),
            Err(_) => None,
        }
    }

    fn branches_key(&mut self, key: &str, shift: bool, h: usize) -> Option<Key> {
        let page = Self::page(h) as isize;
        let top = self.current().map(|r| r.top.clone())?;
        let sel = self.selected_branch();
        let go = |s: &mut GitScreen, by: isize| {
            if let Some(l) = s.branches.as_mut() {
                let n = match &l.items {
                    Some(Ok(i)) => i.len(),
                    _ => 0,
                };
                if n > 0 {
                    l.at = (l.at as isize + by).clamp(0, n as isize - 1) as usize;
                }
            }
            Key::Stay
        };
        let k = match (key, shift) {
            ("escape" | "left" | "h", _) => {
                self.focus = Focus::Repos;
                Key::Stay
            }
            ("down" | "j", _) => go(self, 1),
            ("up" | "k", _) => go(self, -1),
            ("pagedown", _) => go(self, page),
            ("pageup", _) => go(self, -page),
            ("home", _) => go(self, -1_000_000),
            ("end", _) => go(self, 1_000_000),
            ("enter", _) => match sel {
                Some(b) if b.current => {
                    self.note = Some("already on this branch".into());
                    Key::Stay
                }
                Some(b) => Key::Switch(top, b.name),
                None => Key::Stay,
            },
            ("n", false) => {
                self.typing = Some(Typing {
                    kind: Typed::Branch,
                    amend: false,
                    text: String::new(),
                    orig: String::new(),
                    busy: false,
                });
                Key::Stay
            }
            ("m", false) => {
                if let Some(b) = sel {
                    self.typing = Some(Typing {
                        kind: Typed::Rename(b.name.clone()),
                        amend: false,
                        text: b.name.clone(),
                        orig: b.name,
                        busy: false,
                    });
                }
                Key::Stay
            }
            ("m", true) => self.ask_merge(sel, false),
            ("r", true) => self.ask_merge(sel, true),
            ("d", true) => {
                match sel {
                    Some(b) if b.current => self.note = Some("the current branch cannot be deleted".into()),
                    Some(b) => self.confirm = Some(Ask::Branch(b.name)),
                    None => {}
                }
                Key::Stay
            }
            _ => return None,
        };
        Some(k)
    }

    fn worktrees_key(&mut self, key: &str, shift: bool, h: usize) -> Option<Key> {
        let page = Self::page(h) as isize;
        self.current()?;
        let sel = self.selected_worktree();
        let go = |s: &mut GitScreen, by: isize| {
            if let Some(l) = s.worktrees.as_mut() {
                let n = match &l.items {
                    Some(Ok(i)) => i.len(),
                    _ => 0,
                };
                if n > 0 {
                    l.at = (l.at as isize + by).clamp(0, n as isize - 1) as usize;
                }
            }
            Key::Stay
        };
        let k = match (key, shift) {
            ("escape" | "left" | "h", _) => {
                self.focus = Focus::Repos;
                Key::Stay
            }
            ("down" | "j", _) => go(self, 1),
            ("up" | "k", _) => go(self, -1),
            ("pagedown", _) => go(self, page),
            ("pageup", _) => go(self, -page),
            ("home", _) => go(self, -1_000_000),
            ("end", _) => go(self, 1_000_000),
            ("enter", _) => sel.map_or(Key::Stay, |w| self.adopt(w.path)),
            ("t", false) => sel.map_or(Key::Stay, |w| Key::Tab(w.path)),
            ("n", false) => {
                self.typing = Some(Typing {
                    kind: Typed::Worktree,
                    amend: false,
                    text: String::new(),
                    orig: String::new(),
                    busy: false,
                });
                Key::Stay
            }
            ("d", true) => {
                match sel {
                    Some(w) if w.main => self.note = Some("the main worktree cannot be removed".into()),
                    Some(w) => self.confirm = Some(Ask::Worktree(w.path)),
                    None => {}
                }
                Key::Stay
            }
            _ => return None,
        };
        Some(k)
    }

    fn current_branch(&self) -> Option<String> {
        let l = self.branches.as_ref()?;
        match l.items.as_ref()? {
            Ok(items) => items.iter().find(|b| b.current).map(|b| b.name.clone()),
            Err(_) => None,
        }
    }

    fn op_of(&self, top: &Path) -> Option<Op> {
        self.ops.get(top).copied().flatten()
    }

    fn busy(&mut self) -> bool {
        if self.working.is_some() {
            self.note = Some("still working".into());
            return true;
        }
        false
    }

    fn ask_merge(&mut self, sel: Option<Branch>, rebase: bool) -> Key {
        let Some(top) = self.current().map(|r| r.top.clone()) else { return Key::Stay };
        if self.busy() {
            return Key::Stay;
        }
        let Some(b) = sel else { return Key::Stay };
        if self.op_of(&top).is_some() {
            self.note = Some("a merge or rebase is open already: x opens its conflicts".into());
            return Key::Stay;
        }
        let Some(current) = self.current_branch() else {
            self.note = Some("no current branch: HEAD is detached".into());
            return Key::Stay;
        };
        if b.current {
            self.note = Some("that is the current branch".into());
            return Key::Stay;
        }
        let name = b.name;
        self.confirm = Some(if rebase { Ask::Rebase { name, current } } else { Ask::Merge { name, current } });
        Key::Stay
    }

    fn open_conflicts(&mut self) -> Key {
        let Some(top) = self.current().map(|r| r.top.clone()) else { return Key::Stay };
        if self.op_of(&top).is_none() {
            self.note = Some("no merge or rebase in progress".into());
            return Key::Stay;
        }
        self.show_conflicts(&top);
        Key::Conflicts(top)
    }

    pub fn show_conflicts(&mut self, top: &Path) {
        self.focus = Focus::Conflicts;
        let keep = self.conflicts.take().filter(|c| c.top == top);
        self.conflicts = Some(keep.unwrap_or(ConflictList { top: top.to_path_buf(), files: None, at: 0, scroll: 0 }));
    }

    fn conflict_files(&self) -> &[String] {
        match self.conflicts.as_ref().and_then(|c| c.files.as_ref()) {
            Some(Ok(f)) => f,
            _ => &[],
        }
    }

    fn conflicts_key(&mut self, key: &str, shift: bool, h: usize) -> Option<Key> {
        let page = Self::page(h) as isize;
        let top = self.current().map(|r| r.top.clone())?;
        let go = |s: &mut GitScreen, by: isize| {
            let n = s.conflict_files().len();
            if let Some(l) = s.conflicts.as_mut() {
                if n > 0 {
                    l.at = (l.at as isize + by).clamp(0, n as isize - 1) as usize;
                }
            }
            Key::Stay
        };
        let k = match (key, shift) {
            ("escape" | "left" | "h", _) => {
                self.focus = Focus::Repos;
                Key::Stay
            }
            ("down" | "j", _) => go(self, 1),
            ("up" | "k", _) => go(self, -1),
            ("pagedown", _) => go(self, page),
            ("pageup", _) => go(self, -page),
            ("home", _) => go(self, -1_000_000),
            ("end", _) => go(self, 1_000_000),
            ("enter", _) => {
                let at = self.conflicts.as_ref().map_or(0, |c| c.at);
                match self.conflict_files().get(at) {
                    Some(path) => Key::ReadConflict(top, path.clone()),
                    None => Key::Stay,
                }
            }
            ("a", true) => {
                match (self.busy(), self.op_of(&top)) {
                    (true, _) => {}
                    (false, Some(op)) => self.confirm = Some(Ask::Abort(op)),
                    (false, None) => self.note = Some("no merge or rebase in progress".into()),
                }
                Key::Stay
            }
            ("c", true) => {
                if self.busy() {
                    return Some(Key::Stay);
                }
                let Some(op) = self.op_of(&top) else {
                    self.note = Some("no merge or rebase in progress".into());
                    return Some(Key::Stay);
                };
                let files = self.conflicts.as_ref().and_then(|c| c.files.as_ref());
                match files {
                    None => {
                        self.note = Some("the files are not read yet".into());
                        Key::Stay
                    }
                    Some(Ok(f)) if !f.is_empty() => {
                        self.note = Some(format!("{} file(s) still in conflict", f.len()));
                        Key::Stay
                    }
                    Some(_) => {
                        self.working = Some("continuing…".into());
                        Key::Continue(top, op)
                    }
                }
            }
            _ => return None,
        };
        Some(k)
    }

    fn open_hubs(&mut self) -> Key {
        let Some(top) = self.current().map(|r| r.top.clone()) else { return Key::Stay };
        self.focus = Focus::Hubs;
        self.hub = Some(HubView {
            top: top.clone(),
            hubs: vec![],
            at: 0,
            kind: Kind::Pulls,
            items: HubItems::Reading,
            selected: 0,
            scroll: 0,
        });
        Key::Hubs(top)
    }

    fn hubs_key(&mut self, key: &str, shift: bool, h: usize) -> Option<Key> {
        let page = Self::page(h) as isize;
        let top = self.current().map(|r| r.top.clone())?;
        let busy = self.working.is_some();
        let Some(v) = self.hub.as_mut() else {
            self.focus = Focus::Repos;
            return Some(Key::Stay);
        };
        let k = match (key, shift) {
            ("escape" | "left" | "h", false) => {
                self.focus = Focus::Repos;
                Key::Stay
            }
            ("down" | "j", _) => {
                v.move_by(1);
                Key::Stay
            }
            ("up" | "k", _) => {
                v.move_by(-1);
                Key::Stay
            }
            ("pagedown", _) => {
                v.move_by(page);
                Key::Stay
            }
            ("pageup", _) => {
                v.move_by(-page);
                Key::Stay
            }
            ("home", _) => {
                v.move_by(-1_000_000);
                Key::Stay
            }
            ("end", _) => {
                v.move_by(1_000_000);
                Key::Stay
            }
            ("enter" | "o", false) => {
                let url = v.item().map(|i| i.url.clone());
                match (url, v.hub().cloned()) {
                    (Some(u), Some(hub)) => match githubs::url_ok(&u, &hub) {
                        Ok(()) => Key::HubOpen(u),
                        Err(e) => {
                            self.note = Some(e);
                            Key::HubLog("hub, browser refused")
                        }
                    },
                    _ => Key::Stay,
                }
            }
            ("c", true) => {
                if v.kind == Kind::Issues {
                    self.note = Some("issues cannot be checked out".into());
                    return Some(Key::Stay);
                }
                if busy {
                    self.note = Some("still working".into());
                    return Some(Key::Stay);
                }
                let dirty = matches!(self.status.get(&(None, top.clone())), Some(Ok(s)) if s.dirty());
                if dirty {
                    self.note = Some("commit or stash your changes first".into());
                    return Some(Key::HubLog("hub, checkout refused"));
                }
                if let (Some(hub), Some(item)) = (v.hub().cloned(), v.item()) {
                    self.confirm = Some(Ask::Checkout(hub, item.number));
                }
                Key::Stay
            }
            ("n", false) => match (v.kind, v.hub()) {
                (Kind::Issues, _) => {
                    self.note = Some("new works on pull and merge requests".into());
                    Key::Stay
                }
                (Kind::Pulls, Some(hub)) => Key::HubNew(top, hub.tool),
                (Kind::Pulls, None) => Key::Stay,
            },
            ("i", false) => {
                let Some(hub) = v.hub().cloned() else { return Some(Key::Stay) };
                v.kind = if v.kind == Kind::Pulls { Kind::Issues } else { Kind::Pulls };
                v.items = HubItems::Reading;
                v.selected = 0;
                v.scroll = 0;
                Key::HubRead(top, hub, v.kind)
            }
            ("s", false) => {
                if v.hubs.is_empty() && matches!(v.items, HubItems::Reading) {
                    self.note = Some("still reading".into());
                    return Some(Key::Stay);
                }
                if v.hubs.len() < 2 {
                    self.note = Some("one hub remote".into());
                    return Some(Key::Stay);
                }
                v.at = (v.at + 1) % v.hubs.len();
                v.items = HubItems::Reading;
                v.selected = 0;
                v.scroll = 0;
                match v.hub().cloned() {
                    Some(hub) => Key::HubRead(top, hub, v.kind),
                    None => Key::Stay,
                }
            }
            ("r", false) => {
                let hub = v.hub().cloned();
                v.items = HubItems::Reading;
                match hub {
                    Some(hub) => Key::HubRead(top, hub, v.kind),
                    None => Key::Hubs(top),
                }
            }
            _ => Key::Stay,
        };
        Some(k)
    }

    pub fn set_hubs(
        &mut self,
        top: &Path,
        hubs: Vec<Hub>,
        at: usize,
        kind: Kind,
        r: Result<Vec<Item>, Fail>,
    ) -> Option<String> {
        let v = self.hub.as_mut().filter(|v| v.top == top && v.kind == kind)?;
        if !v.hubs.is_empty() && v.at != at {
            return None;
        }
        let empty = hubs.is_empty();
        v.hubs = hubs;
        v.at = at.min(v.hubs.len().saturating_sub(1));
        let word = v.kind_word();
        let line = match r {
            Ok(_) if empty => {
                v.items = HubItems::None;
                "hub, no remote".to_string()
            }
            Ok(items) => {
                let n = items.len();
                v.selected = 0;
                v.scroll = 0;
                v.items = HubItems::List(items);
                format!("hub, {word}, {n}")
            }
            Err(f) => {
                let line = match &f {
                    Fail::Missing(_) => "hub, tool missing",
                    Fail::Login(_) => "hub, needs a login",
                    Fail::Timeout(..) | Fail::Refused(_) => "hub, not read",
                };
                v.items = HubItems::Failed(f);
                line.to_string()
            }
        };
        Some(line)
    }

    pub fn hub_done(&mut self, top: &Path, r: Result<(), Fail>) -> &'static str {
        self.working = None;
        let here = self.current().is_some_and(|c| c.top == top);
        match r {
            Ok(()) => {
                if here {
                    self.note = Some("checked out".into());
                }
                "hub, checked out"
            }
            Err(f) => {
                if here {
                    self.note = Some(githubs::fail_line(&f, Kind::Pulls));
                }
                "hub, checkout refused"
            }
        }
    }

    pub fn hub_note(&mut self, r: Result<(), String>) -> &'static str {
        match r {
            Ok(()) => {
                self.note = Some("opened in the browser".into());
                "hub, opened in the browser"
            }
            Err(e) => {
                self.note = Some(e);
                "hub, browser refused"
            }
        }
    }

    pub fn hub_line(&self) -> Option<String> {
        if self.focus != Focus::Hubs {
            return None;
        }
        let v = self.hub.as_ref()?;
        Some(match &v.items {
            HubItems::Reading => format!("reading {}…", v.kind_word()),
            HubItems::None => "no GitHub or GitLab remote: nothing to list".into(),
            HubItems::List(l) if l.is_empty() => format!("no open {}", v.kind_word()),
            HubItems::List(_) => return None,
            HubItems::Failed(f) => githubs::fail_line(f, v.kind),
        })
    }

    pub fn hub_banner(&self) -> String {
        let Some(v) = self.hub.as_ref() else { return String::new() };
        let Some(hub) = v.hub() else {
            return match v.items {
                HubItems::Reading => "reading the remotes…".into(),
                _ => "no hub remote".into(),
            };
        };
        let mut t = format!("{} · {}", hub.tool.hub(), v.kind_word());
        if let HubItems::List(l) = &v.items {
            t.push_str(&format!(" · {}", l.len()));
        }
        if v.hubs.len() > 1 {
            t.push_str(&format!(" · {}/{} remotes", v.at + 1, v.hubs.len()));
        }
        t
    }

    fn conflict_key(&mut self, key: &str, shift: bool, h: usize) -> Key {
        let Some(o) = self.open.as_mut() else { return Key::Stay };
        let top = o.top.clone();
        match o.view.key(key, shift, h) {
            ConflictKey::Stay => Key::Stay,
            ConflictKey::Close => {
                self.open = None;
                Key::Stay
            }
            ConflictKey::Chose => Key::Chose(top),
            ConflictKey::Resolve => Key::Resolve(top),
            ConflictKey::Edit => Key::Edit(top, o.view.file().path.clone()),
        }
    }

    pub fn open_conflict(&mut self, top: PathBuf, r: Result<ConflictFile, String>) {
        match r {
            Ok(f) => {
                let disk = gitconflict::render(&f);
                self.open = Some(OpenConflict { top, view: ConflictView::new(f), disk });
            }
            Err(e) => self.note = Some(format!("no conflict view: {e}")),
        }
    }

    pub fn conflict_note(&mut self, note: Option<String>) {
        if let Some(o) = self.open.as_mut() {
            o.view.set_note(note);
        }
    }

    fn unchanged(o: &OpenConflict) -> Result<(), String> {
        match gitconflict::disk_text(&o.top, &o.view.file().path) {
            Ok(t) if t == o.disk => Ok(()),
            Ok(_) => Err("the file changed: read again (Esc, Enter)".into()),
            Err(e) => Err(e),
        }
    }

    pub fn conflict_write(&mut self) -> Result<(), String> {
        let Some(o) = self.open.as_ref() else { return Err("no conflict open".into()) };
        let r = Self::unchanged(o).and_then(|()| gitconflict::write(&o.top, o.view.file()));
        if r.is_ok() {
            if let Some(o) = self.open.as_mut() {
                o.disk = gitconflict::render(o.view.file());
            }
        }
        self.conflict_note(r.as_ref().err().cloned());
        r
    }

    pub fn conflict_resolve(&mut self) -> Result<(), String> {
        let Some(o) = self.open.as_ref() else { return Err("no conflict open".into()) };
        let r = Self::unchanged(o).and_then(|()| gitconflict::mark_resolved(&o.top, &o.view.file().path));
        match &r {
            Ok(()) => self.open = None,
            Err(e) => self.conflict_note(Some(e.clone())),
        }
        r
    }

    pub fn set_op(&mut self, top: PathBuf, op: Option<Op>) {
        self.ops.insert(top, op);
    }

    pub fn set_unmerged(&mut self, top: &Path, r: Result<Vec<String>, String>) {
        let Some(c) = self.conflicts.as_mut().filter(|c| c.top == top) else { return };
        let old = match &c.files {
            Some(Ok(f)) => f.get(c.at).cloned(),
            _ => None,
        };
        let n = r.as_ref().map_or(0, Vec::len);
        c.at = match (&r, old) {
            (Ok(f), Some(p)) => f.iter().position(|x| *x == p).unwrap_or(c.at.min(n.saturating_sub(1))),
            _ => 0,
        };
        c.files = Some(r);
    }

    pub fn ask_push(&mut self, remote: String, branch: String, args: Vec<String>) {
        self.confirm = Some(Ask::Push { remote, branch, args });
    }

    pub fn ran(&mut self, ran: Ran, top: PathBuf, o: Outcome) -> String {
        self.working = None;
        match (ran, o) {
            (Ran::Merge, Outcome::Done) => {
                self.note = Some("merged".into());
                "merged".into()
            }
            (Ran::Rebase, Outcome::Done) => {
                self.note = Some("rebased".into());
                "rebased".into()
            }
            (Ran::Continue, Outcome::Done) => {
                self.note = Some("continued".into());
                self.ops.insert(top.clone(), None);
                if self.focus == Focus::Conflicts && self.current().is_some_and(|r| r.top == top) {
                    self.focus = Focus::Repos;
                    self.conflicts = None;
                }
                "continued".into()
            }
            (r, Outcome::Refused(e)) => {
                self.note = Some(e);
                match r {
                    Ran::Merge => "merge refused",
                    Ran::Rebase => "rebase refused",
                    Ran::Continue => "continue refused",
                }
                .into()
            }
            (r, Outcome::Conflicts(n)) => {
                self.note = Some(format!("{n} file(s) in conflict"));
                let op = match r {
                    Ran::Merge => Some(Op::Merge),
                    Ran::Rebase => Some(Op::Rebase),
                    Ran::Continue => self.op_of(&top),
                };
                self.ops.insert(top.clone(), op);
                if self.current().is_some_and(|c| c.top == top) {
                    self.show_conflicts(&top);
                }
                format!("conflicts, {n}")
            }
        }
    }

    pub fn aborted(&mut self, top: PathBuf, r: Result<(), String>) -> &'static str {
        self.working = None;
        match r {
            Ok(()) => {
                self.note = Some("aborted".into());
                self.ops.insert(top.clone(), None);
                if self.focus == Focus::Conflicts && self.current().is_some_and(|r| r.top == top) {
                    self.focus = Focus::Repos;
                    self.conflicts = None;
                }
                "aborted"
            }
            Err(e) => {
                self.note = Some(e);
                "abort refused"
            }
        }
    }

    fn adopt(&mut self, path: PathBuf) -> Key {
        let same = |a: &Path, b: &Path| {
            a == b || std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(x, y)| x == y)
        };
        if let Some(i) = self.repos.iter().position(|r| r.host.is_none() && same(&r.top, &path)) {
            self.selected = i;
        } else {
            let main = self.worktrees.as_ref().and_then(|l| match &l.items {
                Some(Ok(items)) => items.first().map(|w| w.path.clone()),
                _ => None,
            });
            let name = path
                .file_name()
                .map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
            let at = main
                .as_ref()
                .and_then(|m| self.repos.iter().position(|r| r.host.is_none() && same(&r.top, m)))
                .map(|i| {
                    let mut end = i + 1;
                    while self
                        .repos
                        .get(end)
                        .is_some_and(|r| r.host.is_none() && r.worktree_of.as_deref() == main.as_deref())
                    {
                        end += 1;
                    }
                    end
                })
                .unwrap_or_else(|| self.repos.iter().filter(|r| r.host.is_none()).count());
            self.repos.insert(at, Repo { host: None, top: path.clone(), name, worktree_of: main });
            self.extra.push(path.clone());
            self.selected = at;
        }
        self.commit = 0;
        self.log_scroll = 0;
        self.focus = Focus::Repos;
        let missing = !self.status.contains_key(&(None, path.clone()));
        if missing {
            Key::Adopted(path)
        } else {
            match self.needs_log() {
                Some(k) => self.log_action(k),
                None => Key::Stay,
            }
        }
    }

    fn answer(&mut self, ask: Ask, key: &str) -> Key {
        let Some(top) = self.current().map(|r| r.top.clone()) else { return Key::Stay };
        if key != "y" {
            return Key::Stay;
        }
        match ask {
            Ask::Branch(name) => Key::DeleteBranch(top, name),
            Ask::Worktree(path) => Key::RemoveWorktree(top, path),
            Ask::Merge { name, .. } => {
                self.working = Some("merging…".into());
                Key::Merge(top, name)
            }
            Ask::Rebase { name, .. } => {
                self.working = Some("rebasing…".into());
                Key::Rebase(top, name)
            }
            Ask::Push { args, .. } => Key::PushTab(top, args),
            Ask::Abort(op) => {
                self.working = Some("aborting…".into());
                Key::Abort(top, op)
            }
            Ask::Checkout(hub, n) => {
                self.working = Some("checking out…".into());
                Key::HubCheckout(top, hub, n)
            }
        }
    }

    pub fn confirm_line(&self) -> Option<String> {
        Some(match self.confirm.as_ref()? {
            Ask::Branch(n) => format!("delete branch {n}? y: delete · other key: cancel"),
            Ask::Worktree(p) => format!("remove worktree {}? y: remove · other key: cancel", short(p)),
            Ask::Merge { name, current } => format!("merge {name} into {current}? y: merge · other key: cancel"),
            Ask::Rebase { name, current } => format!("rebase {current} onto {name}? y: rebase · other key: cancel"),
            Ask::Push { remote, branch, .. } => {
                format!("push {branch} to {remote} and set it as upstream? y: push · other key: cancel")
            }
            Ask::Checkout(hub, n) => {
                let what = match hub.tool {
                    githubs::Tool::Gh => "pull request",
                    githubs::Tool::Glab => "merge request",
                };
                let branch = githubs::checkout_branch(hub.tool, *n);
                format!("check out {what} {n} into branch {branch}? y: check out · other key: cancel")
            }
            Ask::Abort(Op::Merge) => {
                "abort the merge? edits in the files in conflict are lost · y: abort · other key: cancel".into()
            }
            Ask::Abort(Op::Rebase) => {
                "abort the rebase? edits in the files in conflict are lost · y: abort · other key: cancel".into()
            }
        })
    }

    pub fn worktree_target(&self, name: &str) -> Result<PathBuf, String> {
        let items = match self.worktrees.as_ref().and_then(|l| l.items.as_ref()) {
            Some(Ok(i)) => i,
            _ => return Err("the worktrees are not read yet".into()),
        };
        let main = items.first().map(|w| w.path.clone()).ok_or("no main worktree")?;
        let listed: Vec<PathBuf> = items.iter().map(|w| w.path.clone()).collect();
        gitrepos::worktree_path(&main, &listed, name)
    }

    pub fn set_branches(&mut self, key: &RepoKey, r: Result<Vec<Branch>, String>) -> Option<usize> {
        let l = self.branches.as_mut().filter(|l| l.host == key.0 && l.top == key.1)?;
        let old = match &l.items {
            Some(Ok(i)) => i.get(l.at).map(|b| b.name.clone()),
            _ => None,
        };
        let n = r.as_ref().map_or(0, Vec::len);
        l.at = match (&r, old) {
            (Ok(items), Some(name)) => {
                items.iter().position(|b| b.name == name).unwrap_or(l.at.min(n.saturating_sub(1)))
            }
            _ => 0,
        };
        l.items = Some(r);
        Some(n)
    }

    pub fn set_worktrees(&mut self, key: &RepoKey, r: Result<Vec<Worktree>, String>) -> Option<usize> {
        let l = self.worktrees.as_mut().filter(|l| l.host == key.0 && l.top == key.1)?;
        let old = match &l.items {
            Some(Ok(i)) => i.get(l.at).map(|w| w.path.clone()),
            _ => None,
        };
        let n = r.as_ref().map_or(0, Vec::len);
        l.at = match (&r, old) {
            (Ok(items), Some(path)) => {
                items.iter().position(|w| w.path == path).unwrap_or(l.at.min(n.saturating_sub(1)))
            }
            _ => 0,
        };
        l.items = Some(r);
        Some(n)
    }

    pub fn set_repos(&mut self, mut repos: Vec<Repo>) {
        let keep = self.current().map(Repo::key);
        self.extra.retain(|e| repos.iter().any(|r| &r.top == e));
        repos.extend(self.remote_repos());
        self.selected = keep.and_then(|k| repos.iter().position(|r| r.key() == k)).unwrap_or(self.selected);
        self.selected = self.selected.min(repos.len().saturating_sub(1));
        self.repos = repos;
    }

    pub fn did(&mut self, r: Result<(), String>) {
        self.typing = None;
        self.confirm = None;
        if let Err(e) = r {
            self.note = Some(e);
        }
    }

    fn start_commit(&mut self) {
        let staged = self.changes.as_ref().map_or(0, |c| c.counts().0);
        if staged == 0 {
            self.note = Some("nothing staged".into());
            return;
        }
        self.typing =
            Some(Typing { kind: Typed::Commit, amend: false, text: String::new(), orig: String::new(), busy: false });
    }

    fn start_amend(&mut self, top: PathBuf) -> Key {
        if matches!(self.status.get(&(None, top.clone())), Some(Ok(s)) if s.no_commit) {
            self.note = Some("no commit to amend".into());
            return Key::Stay;
        }
        Key::HeadMessage(top)
    }

    pub fn begin_amend(&mut self, r: Result<String, String>) {
        match r {
            Ok(m) => {
                let first = m.lines().next().unwrap_or_default().to_string();
                self.typing =
                    Some(Typing { kind: Typed::Commit, amend: true, text: first.clone(), orig: first, busy: false });
            }
            Err(e) => self.note = Some(format!("no amend: {e}")),
        }
    }

    pub fn typing_open(&self) -> bool {
        self.typing.is_some()
    }

    pub fn type_text(&mut self, t: &str) {
        if let Some(ty) = self.typing.as_mut().filter(|t| !t.busy) {
            for c in t.chars().filter(|c| !c.is_control()) {
                if ty.text.chars().count() < MAX_MESSAGE {
                    ty.text.push(c);
                }
            }
        }
    }

    fn typing_key(&mut self, key: &str) -> Key {
        let Some(ty) = self.typing.as_mut() else { return Key::Stay };
        if ty.busy {
            return Key::Stay;
        }
        match key {
            "escape" => self.typing = None,
            "backspace" => {
                ty.text.pop();
            }
            "enter" => return self.send_message(),
            _ => {}
        }
        Key::Stay
    }

    fn send_message(&mut self) -> Key {
        let Some((amend, text, orig, kind)) =
            self.typing.as_ref().map(|t| (t.amend, t.text.trim().to_string(), t.orig.clone(), t.kind.clone()))
        else {
            return Key::Stay;
        };
        let Some(top) = self.current().map(|r| r.top.clone()) else { return Key::Stay };
        if text.is_empty() {
            return Key::Stay;
        }
        match kind {
            Typed::Commit => {}
            Typed::Branch => return self.start_work(Key::NewBranch(top, text)),
            Typed::Rename(old) => {
                if text == old {
                    self.typing = None;
                    return Key::Stay;
                }
                return self.start_work(Key::RenameBranch(top, old, text));
            }
            Typed::Worktree => {
                return match self.worktree_target(&text) {
                    Ok(path) => self.start_work(Key::AddWorktree(top, text, path)),
                    Err(e) => {
                        self.typing = None;
                        self.note = Some(e);
                        Key::Stay
                    }
                };
            }
        }
        if !amend && self.changes.as_ref().is_none_or(|c| c.counts().0 == 0) {
            self.typing = None;
            self.note = Some("nothing staged".into());
            return Key::Stay;
        }
        if let Some(t) = self.typing.as_mut() {
            t.busy = true;
        }
        if amend {
            let same = text == orig;
            Key::Amend(top, text, same)
        } else {
            Key::Save(top, text)
        }
    }

    fn start_work(&mut self, k: Key) -> Key {
        if let Some(t) = self.typing.as_mut() {
            t.busy = true;
        }
        k
    }

    pub fn saved(&mut self, amend: bool, r: Result<String, String>) {
        self.typing = None;
        self.note = Some(match r {
            Ok(short) => format!("{} {short}", if amend { "amended" } else { "committed" }),
            Err(e) => {
                let e = e.strip_prefix("git commit: ").unwrap_or(&e).to_string();
                format!("{} failed: {e}", if amend { "amend" } else { "commit" })
            }
        });
    }

    pub fn set_log(&mut self, key: RepoKey, r: Result<Vec<Commit>, String>) {
        match &r {
            Ok(c) => {
                self.graphs.insert(key.clone(), gitgraph::graph(c));
            }
            Err(_) => {
                self.graphs.remove(&key);
            }
        }
        self.logs.insert(key, r);
        self.take_want();
    }

    pub fn select_commit(&mut self, id: &str) {
        self.want = Some(id.to_string());
        self.take_want();
    }

    fn take_want(&mut self) {
        let at = match (self.want.as_deref(), self.log()) {
            (Some(id), Some(Ok(c))) => c.iter().position(|cm| cm.id == id),
            (Some(_), Some(Err(_))) => None,
            _ => return,
        };
        self.want = None;
        if let Some(i) = at {
            self.commit = i;
            self.focus = Focus::Log;
        }
    }

    pub fn forget_reads(&mut self, rereading: &[String]) {
        let keep = |k: &RepoKey| k.0.as_ref().is_some_and(|h| !rereading.contains(h));
        self.status.retain(|k, _| keep(k));
        self.logs.retain(|k, _| keep(k));
        self.graphs.retain(|k, _| keep(k));
    }

    pub fn set_changes(&mut self, key: &RepoKey, r: Result<Vec<Change>, String>) {
        let Some(c) = self.changes.as_mut().filter(|c| c.host == key.0 && c.top == key.1) else { return };
        let old = c.selected();
        let old_at = c.at;
        c.items = Some(r);
        let lines = c.lines();
        let find = |want: Option<(&str, bool)>| {
            lines.iter().position(|l| match (l, want) {
                (Line::File { path, staged, .. }, Some((p, s))) => path == p && *staged == s,
                _ => false,
            })
        };
        let same_path = |p: &str| lines.iter().position(|l| matches!(l, Line::File { path, .. } if path == p));
        let nearest = file_rows(&lines).into_iter().min_by_key(|r| r.abs_diff(old_at));
        c.at = old.as_ref().and_then(|(p, s)| find(Some((p, *s))).or_else(|| same_path(p))).or(nearest).unwrap_or(0);
    }

    pub fn open_file_diff(&mut self, t: Target, c: Result<Collected, String>, replace: bool) {
        self.waiting_diff = None;
        let (w, h) = self.size;
        let label = if t.staged { "staged" } else { "not staged" };
        let mut v = match c {
            Ok(c) => DiffView::git(diffview::Mode::Head, Ok(c)),
            Err(e) => {
                self.note = Some(format!("no diff: {e}"));
                return;
            }
        };
        v.set_header(format!("[{label}] {}", t.path));
        v.set_label(label.into());
        v.set_syntax(self.look.syntax);
        v.set_keys(if t.staged { FILE_KEYS_UNSTAGE } else { FILE_KEYS_STAGE });
        v.set_stageable(true);
        let layout = v.layout(w, self.look.pref, self.look.split_cols);
        if replace {
            if v.hunk_count(layout) == 0 {
                self.diff = None;
                self.file = None;
                return;
            }
            if let Some(old) = self.diff.as_ref() {
                v.keep_scroll(old, h, layout);
                v.select_hunk(old.selected_hunk().unwrap_or(0));
            }
        }
        self.diff = Some(v);
        self.file = Some(t);
    }

    pub fn refuse(&mut self, why: String) {
        if let Some(d) = self.diff.as_mut() {
            d.set_flash(Some(why.clone()));
        }
        self.note = Some(why);
    }

    fn keep_in_view(&mut self, h: usize) {
        let room = h.saturating_sub(LIST_TOP + 1).max(1);
        let follow = |at: usize, scroll: &mut usize| {
            if at < *scroll {
                *scroll = at;
            } else if at >= *scroll + room {
                *scroll = at + 1 - room;
            }
        };
        if let Some(l) = self.branches.as_mut() {
            follow(l.at, &mut l.scroll);
        }
        if let Some(l) = self.worktrees.as_mut() {
            follow(l.at, &mut l.scroll);
        }
        if let Some(l) = self.conflicts.as_mut() {
            let room = room.saturating_sub(1).max(1);
            if l.at < l.scroll {
                l.scroll = l.at;
            } else if l.at >= l.scroll + room {
                l.scroll = l.at + 1 - room;
            }
        }
        if let Some(l) = self.hub.as_mut() {
            let room = room.saturating_sub(1).max(1);
            if l.selected < l.scroll {
                l.scroll = l.selected;
            } else if l.selected >= l.scroll + room {
                l.scroll = l.selected + 1 - room;
            }
        }
        if let Some(c) = self.changes.as_mut() {
            let room = h.saturating_sub(LIST_TOP + 1).max(1);
            if c.at < c.scroll {
                c.scroll = c.at;
            } else if c.at >= c.scroll + room {
                c.scroll = c.at + 1 - room;
            }
        }
        let room = h.saturating_sub(LIST_TOP).max(1);
        let at = self.selected_row();
        if at < self.repo_scroll {
            self.repo_scroll = at;
        } else if at >= self.repo_scroll + room {
            self.repo_scroll = at + 1 - room;
        }
        let room = h.saturating_sub(LIST_TOP + 1).max(1);
        if self.commit < self.log_scroll {
            self.log_scroll = self.commit;
        } else if self.commit >= self.log_scroll + room {
            self.log_scroll = self.commit + 1 - room;
        }
    }

    pub fn set_diff(&mut self, what: What, c: Result<Collected, String>) {
        self.waiting_diff = None;
        let mut v = match (what, c) {
            (What::Commit(name, cm), Ok(c)) => {
                let header = commit_header(&name, &cm, c.changed);
                if c.files.is_empty() {
                    DiffView::note_only(diffview::Mode::Tree, header, "The commit changes no file.".into())
                } else {
                    let mut v = DiffView::git(diffview::Mode::Tree, Ok(c));
                    v.set_header(header);
                    v.set_label(format!("commit {}", cm.short));
                    v
                }
            }
            (What::Commit(name, cm), Err(e)) => DiffView::note_only(
                diffview::Mode::Tree,
                format!("[commit {}] {name}", cm.short),
                format!("No diff: {e}."),
            ),
            (What::Tree, r) => DiffView::git(diffview::Mode::Tree, r),
        };
        v.set_syntax(self.look.syntax);
        v.set_keys(DIFF_KEYS);
        self.diff = Some(v);
    }

    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
        if let Some(d) = &self.diff {
            d.draw(&mut rows, Rect { x: 0, y: 0, w, h }, g, self.look.pref, self.look.split_cols);
            return rows;
        }
        if let Some(o) = &self.open {
            o.view.draw(&mut rows, Rect { x: 0, y: 0, w, h }, g);
            return rows;
        }
        let inner = w.saturating_sub(4);
        let text = |rows: &mut [Vec<Cell>], x: usize, y: usize, t: &str, width: usize, fg, bold| {
            if let Some(row) = rows.get_mut(y) {
                put(row, x, &fit(t, width), fg, g.bg, bold);
            }
        };
        text(&mut rows, 2, 0, &self.head(), inner, g.strong, true);
        text(&mut rows, 2, 1, self.keys_line(), inner, g.dim, false);
        let note = self
            .typing_line(inner)
            .or_else(|| self.confirm_line())
            .or_else(|| self.working.clone())
            .or_else(|| self.waiting_diff.clone())
            .or_else(|| self.note.clone())
            .or_else(|| self.hub_line());
        if let Some(n) = note {
            text(&mut rows, 2, 2, &n, inner, g.normal, false);
        }
        if self.repos.is_empty() && self.hosts.is_empty() {
            let t = "No repository: open a tab in one, or list folders in the git-repos setting.";
            text(&mut rows, 2, LIST_TOP, t, inner, g.dim, false);
            return rows;
        }
        let narrow = w < 72;
        let left = if narrow { w } else { (w * 2 / 5).clamp(30, 56) };
        let show_left = !narrow || self.focus == Focus::Repos;
        let show_right = !narrow || self.focus != Focus::Repos;
        if show_left {
            let room = h.saturating_sub(LIST_TOP);
            let list = self.rows_list();
            for (k, row) in list.iter().enumerate().skip(self.repo_scroll).take(room) {
                let y = LIST_TOP + k - self.repo_scroll;
                let i = match row {
                    Row::Host(j) => {
                        let head = self.host_head(&self.hosts[*j]);
                        text(&mut rows, 2, y, &head, left.saturating_sub(4), g.dim, true);
                        continue;
                    }
                    Row::Repo(i) => *i,
                };
                let r = &self.repos[i];
                let sel = i == self.selected;
                let indent = if r.worktree_of.is_some() { "  " } else { "" };
                let op = match r.host.is_none().then(|| self.op_of(&r.top)).flatten() {
                    Some(Op::Merge) => "merging · ",
                    Some(Op::Rebase) => "rebasing · ",
                    None => "",
                };
                let read = self.status.get(&r.key());
                let down = self.is_down(r) && matches!(read, Some(Ok(_)));
                let when = if down { "as of " } else { "" };
                let line = format!("{indent}{}  {op}{when}{}", r.name, status_text(read));
                let fg = if sel {
                    g.strong
                } else if r.worktree_of.is_some() || self.is_down(r) {
                    g.dim
                } else {
                    g.normal
                };
                if sel {
                    let mark = if self.focus == Focus::Repos { "›" } else { "·" };
                    text(&mut rows, 0, y, mark, 1, g.normal, false);
                }
                text(&mut rows, 2, y, &line, left.saturating_sub(4), fg, sel && self.focus == Focus::Repos);
            }
        }
        if !narrow {
            for row in rows.iter_mut().skip(LIST_TOP).take(h.saturating_sub(LIST_TOP)) {
                put(row, left - 1, "│", g.dim, g.bg, false);
            }
        }
        if show_right {
            let x = if narrow { 2 } else { left + 1 };
            let width = w.saturating_sub(x + 2);
            if let Some(r) = self.current() {
                let when = if self.is_down(r) { " · as of the last read" } else { "" };
                let head = format!("{} · {}{when}", r.name, self.place(r));
                text(&mut rows, x, LIST_TOP, &head, width, g.dim, false);
            }
            let y0 = LIST_TOP + 1;
            if self.focus == Focus::Changes {
                if let (Some(r), Some(c)) = (self.current(), self.changes.as_ref()) {
                    let head = format!("{} · {} · changes", r.name, self.place(r));
                    text(&mut rows, x, LIST_TOP, &head, width, g.dim, false);
                    self.draw_changes(&mut rows, c, (x, y0, width, h), g);
                }
                return rows;
            }
            if self.focus == Focus::Conflicts {
                if let Some(r) = self.current() {
                    let head = format!("{} · {} · conflicts", r.name, self.place(r));
                    text(&mut rows, x, LIST_TOP, &head, width, g.dim, false);
                    self.draw_conflicts(&mut rows, (x, y0, width, h), g);
                }
                return rows;
            }
            if self.focus == Focus::Hubs {
                if let Some(r) = self.current() {
                    let head = format!("{} · {} · hubs", r.name, short(&r.top));
                    text(&mut rows, x, LIST_TOP, &head, width, g.dim, false);
                    self.draw_hubs(&mut rows, (x, y0, width, h), g);
                }
                return rows;
            }
            if self.focus == Focus::Branches || self.focus == Focus::Worktrees {
                if let Some(r) = self.current() {
                    let kind = if self.focus == Focus::Branches { "branches" } else { "worktrees" };
                    let head = format!("{} · {} · {kind}", r.name, self.place(r));
                    text(&mut rows, x, LIST_TOP, &head, width, g.dim, false);
                    self.draw_lists(&mut rows, (x, y0, width, h), g);
                }
                return rows;
            }
            if self.current().is_none() {
                return rows;
            }
            match self.log() {
                None => text(&mut rows, x, y0, "reading the log…", width, g.dim, false),
                Some(Err(e)) => text(&mut rows, x, y0, &format!("log not read: {e}"), width, g.dim, false),
                Some(Ok(c)) if c.is_empty() => text(&mut rows, x, y0, "no commit yet", width, g.dim, false),
                Some(Ok(c)) => {
                    let room = h.saturating_sub(y0);
                    let graph = self.current().and_then(|r| self.graphs.get(&r.key()));
                    for (i, cm) in c.iter().enumerate().skip(self.log_scroll).take(room) {
                        let y = y0 + i - self.log_scroll;
                        let sel = self.focus == Focus::Log && i == self.commit;
                        if sel {
                            text(&mut rows, x.saturating_sub(1), y, "›", 1, g.normal, false);
                        }
                        let fg = if sel { g.strong } else { g.normal };
                        let lane = graph.and_then(|gr| gr.get(i)).map_or("", String::as_str);
                        let lane_w = lane.chars().count();
                        text(&mut rows, x + 1, y, lane, width.saturating_sub(1), g.dim, false);
                        let rest = width.saturating_sub(1 + lane_w);
                        text(&mut rows, x + 1 + lane_w, y, &commit_line(cm), rest, fg, sel);
                    }
                }
            }
        }
        rows
    }

    fn typing_line(&self, inner: usize) -> Option<String> {
        let ty = self.typing.as_ref()?;
        if ty.busy {
            return Some(
                match ty.kind {
                    Typed::Commit if ty.amend => "amending…",
                    Typed::Commit => "committing…",
                    _ => "working…",
                }
                .into(),
            );
        }
        let (what, enter) = match &ty.kind {
            Typed::Commit if ty.amend => ("amend message".to_string(), "amend".to_string()),
            Typed::Commit => ("commit message".to_string(), "commit".to_string()),
            Typed::Branch => ("new branch".to_string(), "create and switch".to_string()),
            Typed::Rename(_) => ("rename branch".to_string(), "rename".to_string()),
            Typed::Worktree => {
                let at = match self.worktree_target(ty.text.trim()) {
                    Ok(p) if !ty.text.trim().is_empty() => format!("add at {}", short(&p)),
                    Ok(_) => "add".to_string(),
                    Err(e) => format!("add: {e}"),
                };
                ("new worktree branch".to_string(), at)
            }
        };
        let tail = format!("▏ · Enter: {enter} · Esc: cancel");
        let head = format!("{what}: ");
        let room = inner.saturating_sub(head.chars().count() + tail.chars().count()).max(8);
        let n = ty.text.chars().count();
        let shown: String = ty.text.chars().skip(n.saturating_sub(room)).collect();
        Some(format!("{head}{shown}{tail}"))
    }

    fn draw_lists(&self, rows: &mut [Vec<Cell>], area: (usize, usize, usize, usize), g: Greys) {
        let (x, y0, width, h) = area;
        let (lines, at, scroll, empty): (Result<Vec<String>, String>, usize, usize, &str) =
            if self.focus == Focus::Branches {
                let Some(l) = self.branches.as_ref() else { return };
                let lines = match &l.items {
                    None => Err("reading the branches…".into()),
                    Some(Err(e)) => Err(format!("branches not read: {e}")),
                    Some(Ok(i)) => Ok(i.iter().map(branch_line).collect()),
                };
                (lines, l.at, l.scroll, "no branch yet")
            } else {
                let Some(l) = self.worktrees.as_ref() else { return };
                let lines = match &l.items {
                    None => Err("reading the worktrees…".into()),
                    Some(Err(e)) => Err(format!("worktrees not read: {e}")),
                    Some(Ok(i)) => {
                        let remote = self.current().is_some_and(|r| r.host.is_some());
                        Ok(i.iter().map(|w| worktree_text(w, remote)).collect())
                    }
                };
                (lines, l.at, l.scroll, "no worktree")
            };
        let mut put_text = |y: usize, x: usize, t: &str, w: usize, fg, bold| {
            if let Some(row) = rows.get_mut(y) {
                put(row, x, &fit(t, w), fg, g.bg, bold);
            }
        };
        let lines = match lines {
            Err(t) => return put_text(y0, x, &t, width, g.dim, false),
            Ok(l) if l.is_empty() => return put_text(y0, x, empty, width, g.dim, false),
            Ok(l) => l,
        };
        for (i, t) in lines.iter().enumerate().skip(scroll).take(h.saturating_sub(y0)) {
            let y = y0 + i - scroll;
            let sel = i == at;
            if sel {
                put_text(y, x.saturating_sub(1), "›", 1, g.normal, false);
            }
            put_text(y, x + 1, t, width.saturating_sub(1), if sel { g.strong } else { g.normal }, sel);
        }
    }

    pub fn conflicts_banner(&self) -> String {
        let Some(top) = self.current().map(|r| r.top.clone()) else { return String::new() };
        let word = match self.op_of(&top) {
            Some(Op::Merge) => "merging",
            Some(Op::Rebase) => "rebasing",
            None => return "no merge or rebase in progress".into(),
        };
        match self.conflicts.as_ref().and_then(|c| c.files.as_ref()) {
            None => format!("{word}: reading the files…"),
            Some(Err(e)) => format!("{word}: files not read: {e}"),
            Some(Ok(f)) => format!("{word}: {} file(s) in conflict", f.len()),
        }
    }

    fn draw_conflicts(&self, rows: &mut [Vec<Cell>], area: (usize, usize, usize, usize), g: Greys) {
        let (x, y0, width, h) = area;
        let Some(c) = self.conflicts.as_ref() else { return };
        let mut put_text = |y: usize, x: usize, t: &str, w: usize, fg, bold| {
            if let Some(row) = rows.get_mut(y) {
                put(row, x, &fit(t, w), fg, g.bg, bold);
            }
        };
        put_text(y0, x, &self.conflicts_banner(), width, g.dim, true);
        let Some(Ok(files)) = c.files.as_ref() else { return };
        let room = h.saturating_sub(y0 + 1);
        for (i, f) in files.iter().enumerate().skip(c.scroll).take(room) {
            let y = y0 + 1 + i - c.scroll;
            let sel = i == c.at;
            if sel {
                put_text(y, x.saturating_sub(1), "›", 1, g.normal, false);
            }
            put_text(
                y,
                x + 1,
                &format!("  U {f}"),
                width.saturating_sub(1),
                if sel { g.strong } else { g.normal },
                sel,
            );
        }
    }

    fn draw_hubs(&self, rows: &mut [Vec<Cell>], area: (usize, usize, usize, usize), g: Greys) {
        let (x, y0, width, h) = area;
        let Some(v) = self.hub.as_ref() else { return };
        let mut put_text = |y: usize, x: usize, t: &str, w: usize, fg, bold| {
            if let Some(row) = rows.get_mut(y) {
                put(row, x, &fit(t, w), fg, g.bg, bold);
            }
        };
        put_text(y0, x, &self.hub_banner(), width, g.dim, true);
        let room = h.saturating_sub(y0 + 1);
        for (i, it) in v.list().iter().enumerate().skip(v.scroll).take(room) {
            let y = y0 + 1 + i - v.scroll;
            let sel = i == v.selected;
            if sel {
                put_text(y, x.saturating_sub(1), "›", 1, g.normal, false);
            }
            put_text(
                y,
                x + 1,
                &item_line(it, v.kind),
                width.saturating_sub(1),
                if sel { g.strong } else { g.normal },
                sel,
            );
        }
    }

    fn draw_changes(&self, rows: &mut [Vec<Cell>], c: &ChangeList, area: (usize, usize, usize, usize), g: Greys) {
        let (x, y0, width, h) = area;
        let mut put_text = |y: usize, x: usize, t: &str, w: usize, fg, bold| {
            if let Some(row) = rows.get_mut(y) {
                put(row, x, &fit(t, w), fg, g.bg, bold);
            }
        };
        let items = match &c.items {
            None => return put_text(y0, x, "reading the changes…", width, g.dim, false),
            Some(Err(e)) => return put_text(y0, x, &format!("changes not read: {e}"), width, g.dim, false),
            Some(Ok(i)) => i,
        };
        let lines = lines(items);
        if lines.is_empty() {
            return put_text(y0, x, "nothing to commit, the working tree is clean", width, g.dim, false);
        }
        let room = h.saturating_sub(y0);
        for (i, l) in lines.iter().enumerate().skip(c.scroll).take(room) {
            let y = y0 + i - c.scroll;
            match l {
                Line::Group(t) => put_text(y, x + 1, t, width.saturating_sub(1), g.dim, true),
                Line::File { path, letter, .. } => {
                    let sel = i == c.at;
                    if sel {
                        put_text(y, x.saturating_sub(1), "›", 1, g.normal, false);
                    }
                    let fg = if sel { g.strong } else { g.normal };
                    put_text(y, x + 1, &format!("  {letter} {path}"), width.saturating_sub(1), fg, sel);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use haetty_core::Rgb;
    use haetty_proto::query::FileDiff;

    fn greys() -> Greys {
        let mut p = [Rgb { r: 0, g: 0, b: 0 }; 16];
        p[1] = Rgb { r: 200, g: 0, b: 0 };
        p[2] = Rgb { r: 0, g: 200, b: 0 };
        Greys::new(Rgb { r: 206, g: 206, b: 206 }, Rgb { r: 20, g: 20, b: 20 }, &p)
    }

    pub fn commit(id: &str, date: &str, refs: &str, subject: &str, parents: &[&str]) -> Commit {
        Commit {
            id: id.repeat(8),
            short: id.repeat(2),
            parents: parents.iter().map(|p| p.repeat(8)).collect(),
            date: date.into(),
            author: "Kim".into(),
            refs: refs.into(),
            subject: subject.into(),
        }
    }

    pub fn sample() -> GitScreen {
        let repo = |top: &str, of: Option<&str>| Repo {
            host: None,
            top: PathBuf::from(top),
            name: Path::new(top).file_name().unwrap().to_string_lossy().into_owned(),
            worktree_of: of.map(PathBuf::from),
        };
        let repos = vec![
            repo("/home/p/src/api", None),
            repo("/home/p/src/api-wt/task-7", Some("/home/p/src/api")),
            repo("/home/p/src/notes", None),
            repo("/home/p/src/web", None),
        ];
        let look = Look { pref: DiffLayoutPref::Auto, split_cols: 120, syntax: false };
        let mut v = GitScreen::new(repos, vec![], look);
        let st = |branch: &str, up: bool, ahead, behind, changed, untracked| Status {
            branch: branch.into(),
            upstream: up.then(|| format!("origin/{branch}")),
            ahead,
            behind,
            changed,
            untracked,
            ..Status::default()
        };
        v.status.insert((None, "/home/p/src/api".into()), Ok(st("main", true, 2, 0, 3, 1)));
        v.status.insert((None, "/home/p/src/api-wt/task-7".into()), Ok(st("task-7", false, 0, 0, 0, 0)));
        v.status.insert((None, "/home/p/src/notes".into()), Err("time limit".into()));
        v.status.insert((None, "/home/p/src/web".into()), Ok(st("dev", true, 0, 4, 0, 0)));
        v.set_log(
            (None, "/home/p/src/api".into()),
            Ok(vec![
                commit("a1", "2026-12-23", "HEAD -> main", "Parse the new header", &["b2"]),
                commit("b2", "2026-12-22", "origin/main", "Merge branch 'task-6'", &["c3", "d4"]),
                commit("c3", "2026-12-21", "", "Keep the old reader for one release", &["e5"]),
                commit("d4", "2026-12-21", "tag: v0.4.0", "Count retries per host", &["e5"]),
                commit("e5", "2026-12-20", "", "First commit", &[]),
            ]),
        );
        v
    }

    fn remote_key(top: &str) -> RepoKey {
        (Some("pauli".to_string()), PathBuf::from(top))
    }

    pub fn remote_sample() -> GitScreen {
        let mut v = sample();
        let rows = vec![HostRow { host: "pauli".into(), line: None, reading: false }];
        let repos = vec![
            Repo::remote("pauli", "/srv/notes", None),
            Repo::remote("pauli", "/srv/rapid", None),
            Repo::remote("pauli", "/srv/rapid-wt/step-3", Some("/srv/rapid")),
        ];
        v.set_hosts(rows, repos);
        let st = |branch: &str, changed, untracked| Status {
            branch: branch.into(),
            upstream: Some(format!("origin/{branch}")),
            changed,
            untracked,
            ..Status::default()
        };
        v.status.insert(remote_key("/srv/notes"), Ok(st("main", 0, 0)));
        v.status.insert(remote_key("/srv/rapid"), Ok(st("main", 2, 1)));
        v.status.insert(remote_key("/srv/rapid-wt/step-3"), Ok(st("step-3", 0, 0)));
        v.selected = 5;
        v.set_log(
            remote_key("/srv/rapid"),
            Ok(vec![
                commit("a1", "2026-12-24", "HEAD -> main", "Read the host list", &["b2"]),
                commit("b2", "2026-12-22", "origin/main", "First commit", &[]),
            ]),
        );
        v
    }

    pub fn remote_down_sample() -> GitScreen {
        let mut v = remote_sample();
        let repos = v.remote_repos();
        let rows =
            vec![HostRow {
                host: "pauli".into(), line: Some("connection lost · reconnecting".into()), reading: false
            }];
        v.set_hosts(rows, repos);
        v
    }

    pub fn changes_sample() -> GitScreen {
        let mut v = sample();
        v.key("c", false, 120, 14);
        let ch = |path: &str, index, worktree| Change { path: path.into(), index, worktree };
        v.set_changes(
            &(None, PathBuf::from("/home/p/src/api")),
            Ok(vec![
                ch("README.md", ' ', 'M'),
                ch("notes.txt", '?', '?'),
                ch("old.txt", ' ', 'D'),
                ch("src/host.rs", 'A', ' '),
                ch("src/retry.rs", 'M', ' '),
            ]),
        );
        v.key("down", false, 120, 14);
        v.key("down", false, 120, 14);
        v
    }

    pub fn hunk_sample() -> GitScreen {
        let mut v = changes_sample();
        let before = "fn retries() -> u32 {\n    3\n}\n\nfn wait() -> u32 {\n    10\n}\n\nfn limit() -> u32 {\n    5\n}\n\nfn done() {}\n";
        let after = before.replace("    3\n", "    4\n").replace("fn done() {}\n", "fn done() {\n    log();\n}\n");
        let col = Collected {
            top: "/home/p/src/api".into(),
            files: vec![FileDiff {
                path: "src/retry.rs".into(),
                before: Some(before.into()),
                after: Some(after),
                why: None,
            }],
            changed: 1,
            ..Collected::default()
        };
        let t = Target { top: "/home/p/src/api".into(), path: "src/retry.rs".into(), staged: false };
        v.open_file_diff(t, Ok(col), false);
        v.key("]", false, 120, 14);
        v
    }

    pub fn commit_sample() -> GitScreen {
        let mut v = sample();
        let c = commit("b2", "2026-12-22", "origin/main", "Merge branch 'task-6'", &["c3", "d4"]);
        let f = |path: &str, before: &str, after: &str| FileDiff {
            path: path.into(),
            before: Some(before.into()),
            after: Some(after.into()),
            why: None,
        };
        let files = vec![
            f(
                "src/retry.rs",
                "fn retries() -> u32 {\n    3\n}\n",
                "fn retries(host: &str) -> u32 {\n    per_host(host).unwrap_or(3)\n}\n",
            ),
            f("README.md", "Retries: 3.\n", "Retries: 3, or per host.\n"),
        ];
        let col = Collected { top: "/home/p/src/api".into(), changed: 2, files, ..Collected::default() };
        v.set_diff(What::Commit("api".into(), c), Ok(col));
        v
    }

    fn changed() -> GitScreen {
        let mut v = sample();
        assert_eq!(v.key("c", false, 120, 30), Key::Changes("/home/p/src/api".into()));
        let ch = |path: &str, index, worktree| Change { path: path.into(), index, worktree };
        v.set_changes(
            &(None, PathBuf::from("/home/p/src/api")),
            Ok(vec![ch("b.txt", ' ', 'M'), ch("new.txt", '?', '?'), ch("src/a.rs", 'M', 'M'), ch("z.rs", 'A', ' ')]),
        );
        v
    }

    fn text_of(rows: &[Vec<Cell>], y: usize) -> String {
        rows[y].iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn a_commit_asked_for_is_selected_now_or_when_its_log_arrives() {
        let mut v = sample();
        v.select_commit(&"c3".repeat(8));
        assert_eq!((v.commit, v.focus), (2, Focus::Log));

        let mut v = sample();
        v.selected = 3;
        v.select_commit(&"f6".repeat(8));
        assert_eq!((v.commit, v.focus), (0, Focus::Repos), "no log yet: the request waits");
        v.set_log((None, "/home/p/src/notes".into()), Ok(vec![commit("f6", "2026-12-24", "", "x", &[])]));
        assert_eq!(v.focus, Focus::Repos, "another repository's log does not answer it");
        v.set_log(
            (None, "/home/p/src/web".into()),
            Ok(vec![commit("g7", "2026-12-24", "", "y", &["f6"]), commit("f6", "2026-12-23", "", "x", &[])]),
        );
        assert_eq!((v.commit, v.focus), (1, Focus::Log));
    }

    #[test]
    fn a_commit_missing_from_the_log_or_a_moved_selection_drops_the_request() {
        let mut v = sample();
        v.select_commit(&"zz".repeat(8));
        assert_eq!((v.commit, v.focus), (0, Focus::Repos));

        let mut v = sample();
        v.selected = 3;
        v.select_commit(&"g7".repeat(8));
        let _ = v.key("up", false, 120, 30);
        v.set_log((None, "/home/p/src/notes".into()), Ok(vec![commit("g7", "2026-12-24", "", "y", &[])]));
        assert_eq!((v.commit, v.focus), (0, Focus::Repos), "the person moved: the request is gone");
    }

    #[test]
    fn the_merge_row_of_the_log_shows_the_hollow_dot_in_the_dim_grey() {
        let g = greys();
        let rows = sample().draw(120, 12, g);
        assert!(text_of(&rows, 4).contains("●"), "{}", text_of(&rows, 4));
        assert!(text_of(&rows, 5).contains("○"), "{}", text_of(&rows, 5));
        assert!(text_of(&rows, 5).contains("Merge branch 'task-6'"));
        let dot = rows[5].iter().find(|c| c.text == "○").unwrap();
        assert_eq!(dot.fg, Some(g.dim));
        let mut v = sample();
        v.focus = Focus::Log;
        v.commit = 1;
        let rows = v.draw(120, 12, g);
        let cell = rows[5].iter().skip(48).find(|c| c.text == "M").unwrap();
        assert_eq!(cell.fg, Some(g.strong));
        assert!(rows[5].iter().any(|c| c.text == "›"));
        assert_eq!(v.graphs.get(&(None, PathBuf::from("/home/p/src/api"))).map(Vec::len), Some(5));
    }

    #[test]
    fn the_keys_lines_fit_the_wide_test_frame_and_name_every_key() {
        let mut v = sample();
        let all: [(Focus, &[&str]); 6] = [
            (
                Focus::Repos,
                &[
                    "Enter: log",
                    "c: changes",
                    "b: branches",
                    "w: trees",
                    "d: tree",
                    "f: fetch",
                    "p/P: pull/push",
                    "x: merge",
                    "t: tab",
                    "H: hubs",
                ],
            ),
            (
                Focus::Log,
                &[
                    "Enter: diff",
                    "c: changes",
                    "b: branches",
                    "w: worktrees",
                    "d: tree",
                    "f: fetch",
                    "p/P: pull/push",
                    "x: merge",
                    "t: tab",
                    "←",
                ],
            ),
            (
                Focus::Changes,
                &[
                    "↑↓",
                    "Space: toggle",
                    "+/-: all",
                    "Enter: diff",
                    "c: commit",
                    "a: amend",
                    "b: branches",
                    "p/P: pull/push",
                    "x: merge",
                    "←: back",
                ],
            ),
            (
                Focus::Branches,
                &[
                    "↑↓",
                    "Enter: switch",
                    "n: new",
                    "m: rename",
                    "D: delete",
                    "M: merge",
                    "R: rebase",
                    "p/P: pull/push",
                    "x: merge",
                    "w",
                    "←: back",
                ],
            ),
            (
                Focus::Worktrees,
                &[
                    "↑↓",
                    "Enter: select",
                    "t: tab there",
                    "n: new",
                    "D: remove",
                    "b: branches",
                    "p/P: pull/push",
                    "x: merge",
                    "c",
                    "←: back",
                ],
            ),
            (
                Focus::Conflicts,
                &[
                    "↑↓",
                    "Enter: open",
                    "A: abort",
                    "C: continue",
                    "b: branches",
                    "c: changes",
                    "p/P: pull/push",
                    "w: worktrees",
                    "←: back",
                ],
            ),
        ];
        for (focus, keys) in all {
            v.focus = focus;
            let line = v.keys_line();
            assert!(line.chars().count() <= 116, "{} {line}", line.chars().count());
            for k in keys {
                assert!(line.contains(k), "{k} in {line}");
            }
        }
    }

    #[test]
    fn the_changes_column_groups_staged_and_not_staged_and_the_arrows_skip_the_group_lines() {
        let mut v = changed();
        assert_eq!(v.focus, Focus::Changes);
        let c = v.changes.as_ref().unwrap();
        assert_eq!(c.counts(), (2, 3));
        let l = lines(match c.items.as_ref().unwrap() {
            Ok(i) => i,
            Err(_) => panic!("read"),
        });
        assert_eq!(l.len(), 7);
        assert_eq!(l[0], Line::Group("Staged (2)".into()));
        assert_eq!(l[3], Line::Group("Not staged (3)".into()));
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("src/a.rs".into(), true)));
        v.key("down", false, 120, 30);
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("z.rs".into(), true)));
        v.key("down", false, 120, 30);
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("b.txt".into(), false)));
        v.key("up", false, 120, 30);
        v.key("up", false, 120, 30);
        v.key("up", false, 120, 30);
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("src/a.rs".into(), true)));
        v.key("end", false, 120, 30);
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("src/a.rs".into(), false)));
        v.key("home", false, 120, 30);
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("src/a.rs".into(), true)));
        v.key("pagedown", false, 120, 30);
        assert_eq!(v.changes.as_ref().unwrap().selected().map(|s| s.1), Some(false));
        v.key("pageup", false, 120, 30);
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("src/a.rs".into(), true)));
    }

    #[test]
    fn space_plus_minus_and_enter_give_the_keys_for_the_staged_and_the_not_staged_group() {
        let mut v = changed();
        let top = PathBuf::from("/home/p/src/api");
        assert_eq!(v.key("space", false, 120, 30), Key::Unstage(top.clone(), "src/a.rs".into()));
        v.key("end", false, 120, 30);
        let last = v.changes.as_ref().unwrap().selected().unwrap();
        assert_eq!(last, ("src/a.rs".into(), false));
        assert_eq!(v.key("space", false, 120, 30), Key::Stage(top.clone(), "src/a.rs".into()));
        assert_eq!(v.key("+", false, 120, 30), Key::StageAll(top.clone()));
        assert_eq!(v.key("=", true, 120, 30), Key::StageAll(top.clone()));
        assert_eq!(v.key("-", false, 120, 30), Key::UnstageAll(top.clone()));
        assert_eq!(
            v.key("enter", false, 120, 30),
            Key::FileDiff(Target { top: top.clone(), path: "src/a.rs".into(), staged: false })
        );
        assert_eq!(v.key("d", false, 120, 30), Key::Tree(top.clone()));
        assert_eq!(v.key("r", false, 120, 30), Key::Refresh);
        assert_eq!(v.key("escape", false, 120, 30), Key::Stay);
        assert_eq!(v.focus, Focus::Repos);
        assert_eq!(v.key("tab", false, 120, 30), Key::Stay);
        assert_eq!(v.focus, Focus::Log);
        assert_eq!(v.key("tab", false, 120, 30), Key::Changes(top));
        assert_eq!(v.focus, Focus::Changes);
        v.key("tab", false, 120, 30);
        assert_eq!(v.focus, Focus::Repos);
    }

    #[test]
    fn reading_the_changes_again_keeps_the_selected_path_or_the_nearest_row() {
        let mut v = changed();
        v.key("end", false, 120, 30);
        let ch = |path: &str, index, worktree| Change { path: path.into(), index, worktree };
        let top = Path::new("/home/p/src/api");
        v.set_changes(
            &(None, top.to_path_buf()),
            Ok(vec![ch("b.txt", ' ', 'M'), ch("new.txt", '?', '?'), ch("src/a.rs", ' ', 'M')]),
        );
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("src/a.rs".into(), false)));
        v.set_changes(&(None, top.to_path_buf()), Ok(vec![ch("b.txt", ' ', 'M'), ch("new.txt", '?', '?')]));
        assert_eq!(v.changes.as_ref().unwrap().selected(), Some(("new.txt".into(), false)));
        v.set_changes(&(None, top.to_path_buf()), Ok(vec![]));
        assert_eq!(v.changes.as_ref().unwrap().selected(), None);
        let rows = v.draw(120, 12, greys());
        assert!(text_of(&rows, 4).contains("nothing to commit, the working tree is clean"), "{}", text_of(&rows, 4));
        assert_eq!(v.key("space", false, 120, 30), Key::Stay);
    }

    #[test]
    fn the_changes_column_draws_groups_letters_and_stays_grey() {
        let v = changed();
        let g = greys();
        let rows = v.draw(120, 14, g);
        assert!(
            text_of(&rows, 3).contains("api · ") && text_of(&rows, 3).contains("src/api · changes"),
            "{}",
            text_of(&rows, 3)
        );
        let all: Vec<String> = (4..11).map(|y| text_of(&rows, y)).collect();
        assert!(all[0].contains("Staged (2)"), "{all:?}");
        assert!(all[1].contains("›") && !all[2].contains("›"));
        assert!(all[1].contains("  M src/a.rs"), "{all:?}");
        assert!(all[2].contains("  A z.rs"), "{all:?}");
        assert!(all[3].contains("Not staged (3)"), "{all:?}");
        assert!(
            all[4].contains("  M b.txt") && all[5].contains("  ? new.txt") && all[6].contains("  M src/a.rs"),
            "{all:?}"
        );
        let greys = [g.bg, g.bar, g.dim, g.normal, g.strong];
        for c in rows.iter().flatten() {
            assert!(c.fg.is_none_or(|f| greys.contains(&f)) && c.bg.is_none_or(|b| greys.contains(&b)), "{c:?}");
        }
    }

    #[test]
    fn c_types_a_message_and_enter_sends_it_while_esc_cancels_and_an_empty_message_does_nothing() {
        let mut v = changed();
        let top = PathBuf::from("/home/p/src/api");
        assert_eq!(v.key("c", false, 120, 30), Key::Stay);
        assert!(v.typing_open());
        assert_eq!(v.keys_line(), "");
        assert_eq!(v.key("enter", false, 120, 30), Key::Stay);
        assert!(v.typing_open() && !v.typing.as_ref().unwrap().busy);
        assert_eq!(v.key("d", false, 120, 30), Key::Stay, "other keys do not act while typing");
        v.type_text("Fix ");
        v.type_text("the é\nbug");
        v.key("backspace", false, 120, 30);
        let line = text_of(&v.draw(120, 12, greys()), 2);
        assert!(line.contains("commit message: Fix the ébu▏ · Enter: commit · Esc: cancel"), "{line}");
        assert_eq!(v.key("escape", false, 120, 30), Key::Stay);
        assert!(!v.typing_open() && v.focus == Focus::Changes);
        v.key("c", false, 120, 30);
        v.type_text("msg");
        assert_eq!(v.key("enter", false, 120, 30), Key::Save(top, "msg".into()));
        assert!(v.typing.as_ref().unwrap().busy);
        assert!(text_of(&v.draw(120, 12, greys()), 2).contains("committing…"));
        assert_eq!(v.key("escape", false, 120, 30), Key::Stay);
        assert!(v.typing_open());
        v.saved(false, Ok("abc1234".into()));
        assert!(!v.typing_open());
        assert_eq!(v.note.as_deref(), Some("committed abc1234"));
        v.saved(false, Err("git commit: hook failed".into()));
        assert_eq!(v.note.as_deref(), Some("commit failed: hook failed"));
    }

    #[test]
    fn nothing_staged_refuses_a_commit_and_amend_prefills_the_subject() {
        let mut v = changed();
        let top = PathBuf::from("/home/p/src/api");
        let ch = |path: &str, index, worktree| Change { path: path.into(), index, worktree };
        v.set_changes(&(None, top.clone()), Ok(vec![ch("b.txt", ' ', 'M')]));
        v.key("c", false, 120, 30);
        assert!(!v.typing_open());
        assert_eq!(v.note.as_deref(), Some("nothing staged"));
        assert_eq!(v.key("a", false, 120, 30), Key::HeadMessage(top.clone()));
        v.begin_amend(Ok("Old subject\n\nBody\n".into()));
        assert_eq!(v.typing.as_ref().unwrap().text, "Old subject");
        assert!(text_of(&v.draw(120, 12, greys()), 2).contains("amend message: Old subject▏ · Enter: amend"));
        assert_eq!(v.key("enter", false, 120, 30), Key::Amend(top.clone(), "Old subject".into(), true));
        v.saved(true, Ok("def5678".into()));
        v.begin_amend(Ok("Old subject\n".into()));
        v.type_text("!");
        assert_eq!(v.key("enter", false, 120, 30), Key::Amend(top.clone(), "Old subject!".into(), false));
        v.saved(true, Ok("def5678".into()));
        assert_eq!(v.note.as_deref(), Some("amended def5678"));
        v.status.insert((None, top), Ok(Status { no_commit: true, ..Status::default() }));
        v.key("a", false, 120, 30);
        assert_eq!(v.note.as_deref(), Some("no commit to amend"));
        assert!(!v.typing_open());
    }

    fn short_file() -> (String, String) {
        let before: String = (1..=14).map(|i| format!("line {i}\n")).collect();
        let after = before.replace("line 2\n", "two\n").replace("line 13\n", "thirteen\n");
        (before, after)
    }

    #[test]
    fn with_two_short_hunks_on_screen_the_bracket_picks_the_second_and_s_stages_only_it() {
        use crate::gitview::tests::{repo, sh};
        let Some(r) = repo("gs-pick-hunk") else { return };
        let (before, after) = short_file();
        std::fs::write(r.join("f.txt"), &before).unwrap();
        assert!(sh(&r, &["add", "f.txt"]) && sh(&r, &["commit", "-qm", "base"]));
        std::fs::write(r.join("f.txt"), &after).unwrap();
        let mut v = sample();
        let t = Target { top: r.clone(), path: "f.txt".into(), staged: false };
        v.open_file_diff(t.clone(), crate::gitpatch::collected(&r, "f.txt", false), false);
        let d = v.diff.as_ref().unwrap();
        assert_eq!(d.selected_hunk(), Some(0));
        let rows = v.draw(120, 30, greys());
        assert!(text_of(&rows, 29).contains("hunk 1 of 2"), "{}", text_of(&rows, 29));
        assert_eq!(v.key("]", false, 120, 30), Key::Stay);
        assert_eq!(v.diff.as_ref().unwrap().scroll, 0, "both hunks are on screen: the view stays");
        assert_eq!(v.diff.as_ref().unwrap().selected_hunk(), Some(1));
        assert!(text_of(&v.draw(120, 30, greys()), 29).contains("hunk 2 of 2"));
        let k = v.key("s", false, 120, 30);
        assert_eq!(k, Key::Hunk(t.clone(), 1));
        crate::gitpatch::apply_hunk(&r, "f.txt", false, 1).unwrap();
        let out = haetty_cc::gitview::run_git(
            &r,
            &["diff", "--cached", "--no-color"],
            std::time::Instant::now() + std::time::Duration::from_secs(5),
        )
        .unwrap();
        let staged = String::from_utf8_lossy(&out).into_owned();
        assert!(staged.contains("-line 13\n+thirteen\n") && !staged.contains("two"), "{staged}");
        v.open_file_diff(t.clone(), crate::gitpatch::collected(&r, "f.txt", false), true);
        assert_eq!(v.diff.as_ref().unwrap().selected_hunk(), Some(0), "the index is clamped to the one hunk left");
        assert!(text_of(&v.draw(120, 30, greys()), 29).contains("hunk 1 of 1"));
        assert_eq!(v.key("[", false, 120, 30), Key::Stay);
        assert_eq!(v.key("s", false, 120, 30), Key::Hunk(t, 0));
    }

    #[test]
    fn the_selected_hunk_is_marked_in_grey_and_the_bracket_moves_the_mark_back() {
        let mut v = changed();
        let (before, after) = short_file();
        let top = PathBuf::from("/home/p/src/api");
        let col = Collected {
            top: top.clone(),
            files: vec![FileDiff { path: "f.txt".into(), before: Some(before), after: Some(after), why: None }],
            changed: 1,
            ..Collected::default()
        };
        let t = Target { top, path: "f.txt".into(), staged: true };
        v.open_file_diff(t, Ok(col), false);
        let g = greys();
        let marks = |rows: &[Vec<Cell>]| -> Vec<usize> { (1..29).filter(|y| rows[*y][0].text == "›").collect() };
        let rows = v.draw(120, 30, g);
        let first = marks(&rows);
        assert_eq!(first.len(), 1);
        assert_eq!(rows[first[0]][0].fg, Some(g.strong));
        assert!(
            text_of(&rows, first[0]).contains("line 1"),
            "no @@ row before the first hunk: the first row is marked"
        );
        v.key("]", false, 120, 30);
        let rows = v.draw(120, 30, g);
        let second = marks(&rows);
        assert_eq!(second.len(), 1);
        assert!(second[0] > first[0]);
        assert!(text_of(&rows, second[0]).contains("@@"), "{}", text_of(&rows, second[0]));
        assert_eq!(rows[second[0]][2].fg, Some(g.strong));
        v.key("[", false, 120, 30);
        assert_eq!(marks(&v.draw(120, 30, g)), first);
        let greys = [g.bg, g.bar, g.dim, g.normal, g.strong];
        for c in v.draw(120, 30, g).iter().flatten() {
            let ink =
                |c: Option<haetty_core::Rgb>| c.is_none_or(|x| greys.contains(&x) || x == g.added || x == g.removed);
            assert!(ink(c.fg), "{c:?}");
        }
    }

    #[test]
    fn scrolling_moves_the_selection_only_when_the_selected_hunk_left_the_view() {
        let mut v = changed();
        let before: String = (1..=60).map(|i| format!("line {i}\n")).collect();
        let after = before.replace("line 3\n", "three\n").replace("line 50\n", "fifty\n");
        let top = PathBuf::from("/home/p/src/api");
        let col = Collected {
            top: top.clone(),
            files: vec![FileDiff { path: "f.txt".into(), before: Some(before), after: Some(after), why: None }],
            changed: 1,
            ..Collected::default()
        };
        v.open_file_diff(Target { top, path: "f.txt".into(), staged: false }, Ok(col), false);
        let sel = |v: &GitScreen| v.diff.as_ref().unwrap().selected_hunk();
        v.key("j", false, 120, 6);
        assert_eq!(sel(&v), Some(0), "the top hunk is still the first");
        v.key("g", true, 120, 6);
        assert_eq!(sel(&v), Some(1), "at the end the second hunk is at the top and the first left");
        v.key("g", false, 120, 6);
        assert_eq!(sel(&v), Some(0));
    }

    #[test]
    fn a_plain_git_view_draws_as_before_without_marks_or_hunk_count() {
        let (before, after) = short_file();
        let col = || Collected {
            top: "/home/p/src/api".into(),
            files: vec![FileDiff {
                path: "f.txt".into(),
                before: Some(before.clone()),
                after: Some(after.clone()),
                why: None,
            }],
            changed: 1,
            ..Collected::default()
        };
        let draw = |v: &DiffView| {
            let mut rows = vec![vec![blank(greys().normal, greys().bg); 120]; 30];
            v.draw(&mut rows, Rect { x: 0, y: 0, w: 120, h: 30 }, greys(), DiffLayoutPref::Auto, 120);
            rows
        };
        let plain = DiffView::git(diffview::Mode::Tree, Ok(col()));
        let mut off = DiffView::git(diffview::Mode::Tree, Ok(col()));
        off.set_stageable(false);
        off.select_hunk(1);
        assert_eq!(draw(&plain), draw(&off));
        assert!(plain.selected_hunk().is_none());
        let rows = draw(&plain);
        assert!(rows.iter().all(|r| r[0].text != "›"));
        assert!(!text_of(&rows, 29).contains("hunk 1 of"));
    }

    #[test]
    fn a_file_diff_offers_its_hunk_key_and_a_refusal_shows_on_the_footer_and_the_note() {
        let mut v = changed();
        let top = PathBuf::from("/home/p/src/api");
        let before: String = (1..=30).map(|i| format!("line {i}\n")).collect();
        let after = before.replace("line 3\n", "three\n").replace("line 27\n", "twenty-seven\n");
        let col = |b: &str, a: &str| Collected {
            top: top.clone(),
            files: vec![FileDiff { path: "f.txt".into(), before: Some(b.into()), after: Some(a.into()), why: None }],
            changed: 1,
            ..Collected::default()
        };
        let t = Target { top: top.clone(), path: "f.txt".into(), staged: false };
        v.open_file_diff(t.clone(), Ok(col(&before, &after)), false);
        assert!(v.diff.is_some());
        let rows = v.draw(120, 6, greys());
        assert!(text_of(&rows, 5).contains("s: stage this hunk"), "{}", text_of(&rows, 5));
        assert!(text_of(&rows, 0).contains("not staged"), "{}", text_of(&rows, 0));
        assert_eq!(v.key("s", false, 120, 6), Key::Hunk(t.clone(), 0));
        v.key("]", false, 120, 6);
        assert_eq!(v.key("s", false, 120, 6), Key::Hunk(t.clone(), 1));
        assert_eq!(v.key("u", false, 120, 6), Key::Stay);
        v.refuse("untracked: stage the whole file: Space".into());
        let rows = v.draw(120, 6, greys());
        assert!(text_of(&rows, 5).contains("untracked: stage the whole file: Space"));
        v.key("j", false, 120, 6);
        assert!(text_of(&v.draw(120, 6, greys()), 5).contains("s: stage this hunk"));
        let scroll = v.diff.as_ref().unwrap().scroll;
        let one = before.replace("line 27\n", "twenty-seven\n");
        v.open_file_diff(t.clone(), Ok(col(&before, &one)), true);
        assert!(v.diff.is_some() && v.diff.as_ref().unwrap().scroll <= scroll);
        v.open_file_diff(t.clone(), Ok(col(&before, &before)), true);
        assert!(v.diff.is_none() && v.file.is_none());
        let st = Target { staged: true, ..t };
        v.open_file_diff(st.clone(), Ok(col(&before, &after)), false);
        assert!(text_of(&v.draw(120, 6, greys()), 5).contains("u: unstage this hunk"));
        assert_eq!(v.key("u", false, 120, 6), Key::Hunk(st, 0));
        assert_eq!(v.key("escape", false, 120, 6), Key::Stay);
        assert!(v.diff.is_none() && v.file.is_none() && v.focus == Focus::Changes);
    }

    pub fn branches_sample() -> GitScreen {
        let mut v = sample();
        v.key("b", false, 120, 14);
        let br = |name: &str, current, up: Option<&str>, ahead, behind, gone| Branch {
            name: name.into(),
            current,
            upstream: up.map(str::to_string),
            ahead,
            behind,
            gone,
        };
        v.set_branches(
            &(None, PathBuf::from("/home/p/src/api")),
            Ok(vec![
                br("main", true, Some("origin/main"), 2, 0, false),
                br("old-fix", false, Some("origin/old-fix"), 0, 0, true),
                br("task-6", false, None, 0, 0, false),
                br("task-7", false, Some("origin/task-7"), 0, 4, false),
            ]),
        );
        v.key("down", false, 120, 14);
        v
    }

    fn worktrees_sample() -> GitScreen {
        let mut v = sample();
        v.key("w", false, 120, 14);
        let wt = |path: &str, branch: Option<&str>, locked, main| Worktree {
            path: path.into(),
            branch: branch.map(str::to_string),
            detached: branch.is_none().then(|| "abc1234".to_string()),
            locked,
            prunable: false,
            main,
        };
        v.set_worktrees(
            &(None, PathBuf::from("/home/p/src/api")),
            Ok(vec![
                wt("/home/p/src/api", Some("main"), false, true),
                wt("/home/p/src/api-wt/task-7", Some("task-7"), false, false),
                wt("/home/p/src/api-wt/spare", None, true, false),
            ]),
        );
        v
    }

    #[test]
    fn b_opens_the_branches_and_the_keys_switch_create_rename_and_delete_with_a_confirmation() {
        let top = PathBuf::from("/home/p/src/api");
        let mut v = sample();
        assert_eq!(v.key("b", false, 120, 14), Key::Branches(top.clone()));
        assert_eq!(v.focus, Focus::Branches);
        let mut v = branches_sample();
        assert_eq!(v.selected_branch().unwrap().name, "old-fix");
        assert_eq!(v.key("enter", false, 120, 14), Key::Switch(top.clone(), "old-fix".into()));
        v.key("up", false, 120, 14);
        assert_eq!(v.key("enter", false, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("already on this branch"));
        v.key("d", true, 120, 14);
        assert_eq!(v.note.as_deref(), Some("the current branch cannot be deleted"));
        assert!(v.confirm.is_none());
        v.key("end", false, 120, 14);
        assert_eq!(v.key("d", true, 120, 14), Key::Stay);
        assert_eq!(v.confirm_line().as_deref(), Some("delete branch task-7? y: delete · other key: cancel"));
        assert!(text_of(&v.draw(120, 14, greys()), 2).contains("delete branch task-7? y: delete · other key: cancel"));
        assert_eq!(v.key("x", false, 120, 14), Key::Stay);
        assert!(v.confirm.is_none());
        v.key("d", true, 120, 14);
        assert_eq!(v.key("y", false, 120, 14), Key::DeleteBranch(top.clone(), "task-7".into()));
        v.key("n", false, 120, 14);
        v.type_text("g2/new");
        assert!(text_of(&v.draw(120, 14, greys()), 2)
            .contains("new branch: g2/new▏ · Enter: create and switch · Esc: cancel"));
        assert_eq!(v.key("enter", false, 120, 14), Key::NewBranch(top.clone(), "g2/new".into()));
        v.did(Err("'x y' is not a valid branch name".into()));
        assert!(!v.typing_open());
        assert_eq!(v.note.as_deref(), Some("'x y' is not a valid branch name"));
        v.key("m", false, 120, 14);
        assert_eq!(v.typing.as_ref().unwrap().text, "task-7");
        assert!(text_of(&v.draw(120, 14, greys()), 2).contains("rename branch: task-7▏ · Enter: rename"));
        assert_eq!(v.key("enter", false, 120, 14), Key::Stay, "an unchanged name renames nothing");
        assert!(!v.typing_open());
        v.key("m", false, 120, 14);
        v.type_text("2");
        assert_eq!(v.key("enter", false, 120, 14), Key::RenameBranch(top, "task-7".into(), "task-72".into()));
        assert_eq!(v.key("escape", false, 120, 14), Key::Stay);
        assert!(v.typing_open(), "busy: keys are ignored");
        v.did(Ok(()));
        assert_eq!(v.key("escape", false, 120, 14), Key::Stay);
        assert_eq!(v.focus, Focus::Repos);
    }

    #[test]
    fn the_branch_and_worktree_columns_draw_marks_and_stay_grey() {
        let g = greys();
        let rows = branches_sample().draw(120, 14, g);
        assert!(
            text_of(&rows, 3).contains("api · ") && text_of(&rows, 3).contains("· branches"),
            "{}",
            text_of(&rows, 3)
        );
        let lines: Vec<String> = (4..8).map(|y| text_of(&rows, y)).collect();
        assert!(lines[0].contains("* main  origin/main ↑2"), "{lines:?}");
        assert!(lines[1].contains("›") && lines[1].contains("  old-fix  origin/old-fix gone"), "{lines:?}");
        assert!(lines[3].contains("task-7  origin/task-7 ↓4"), "{lines:?}");
        let greys = [g.bg, g.bar, g.dim, g.normal, g.strong];
        for c in rows.iter().flatten() {
            assert!(c.fg.is_none_or(|f| greys.contains(&f)) && c.bg.is_none_or(|b| greys.contains(&b)), "{c:?}");
        }
        let rows = worktrees_sample().draw(120, 14, g);
        assert!(text_of(&rows, 3).contains("· worktrees"));
        let lines: Vec<String> = (4..7).map(|y| text_of(&rows, y)).collect();
        assert!(lines[0].contains("main  ") && lines[0].contains("· main"), "{lines:?}");
        assert!(lines[1].contains("task-7  ") && !lines[1].contains("· main"), "{lines:?}");
        assert!(lines[2].contains("detached abc1234") && lines[2].contains("· locked"), "{lines:?}");
        for c in rows.iter().flatten() {
            assert!(c.fg.is_none_or(|f| greys.contains(&f)) && c.bg.is_none_or(|b| greys.contains(&b)), "{c:?}");
        }
    }

    #[test]
    fn w_opens_the_worktrees_and_enter_lists_and_selects_one_while_t_opens_a_tab() {
        let top = PathBuf::from("/home/p/src/api");
        let mut v = sample();
        assert_eq!(v.key("w", false, 120, 14), Key::Worktrees(top.clone()));
        let mut v = worktrees_sample();
        assert_eq!(v.key("enter", false, 120, 14), Key::Stay, "the main worktree is listed: it is selected");
        assert_eq!((v.selected, v.focus), (0, Focus::Repos));
        let mut v = worktrees_sample();
        v.key("down", false, 120, 14);
        assert_eq!(v.key("enter", false, 120, 14), Key::Log("/home/p/src/api-wt/task-7".into()));
        assert_eq!(v.current().unwrap().top, PathBuf::from("/home/p/src/api-wt/task-7"));
        let mut v = worktrees_sample();
        v.key("end", false, 120, 14);
        assert_eq!(v.key("t", false, 120, 14), Key::Tab("/home/p/src/api-wt/spare".into()));
        let n = v.repos.len();
        let k = v.key("enter", false, 120, 14);
        assert_eq!(k, Key::Adopted("/home/p/src/api-wt/spare".into()));
        assert_eq!(v.repos.len(), n + 1);
        assert_eq!(v.current().unwrap().name, "spare");
        assert_eq!(v.current().unwrap().worktree_of, Some(PathBuf::from("/home/p/src/api")));
        assert_eq!(v.extra, [PathBuf::from("/home/p/src/api-wt/spare")]);
        assert_eq!(v.repos[2].name, "spare", "right after the worktrees of its repository");
    }

    #[test]
    fn a_worktree_is_added_at_the_computed_path_and_removed_after_a_confirmation() {
        let top = PathBuf::from("/home/p/src/api");
        let mut v = worktrees_sample();
        v.key("n", false, 120, 14);
        v.type_text("g2-w");
        let line = text_of(&v.draw(120, 14, greys()), 2);
        assert!(line.contains("new worktree branch: g2-w▏ · Enter: add at "), "{line}");
        assert!(line.contains(&format!("api-wt{}g2-w", std::path::MAIN_SEPARATOR)), "{line}");
        let k = v.key("enter", false, 120, 14);
        assert_eq!(k, Key::AddWorktree(top.clone(), "g2-w".into(), "/home/p/src/api-wt/g2-w".into()));
        v.did(Ok(()));
        v.key("d", true, 120, 14);
        assert_eq!(v.note.as_deref(), Some("the main worktree cannot be removed"));
        v.key("down", false, 120, 14);
        v.key("d", true, 120, 14);
        assert!(text_of(&v.draw(120, 14, greys()), 2).contains("remove worktree "));
        assert!(text_of(&v.draw(120, 14, greys()), 2).contains("task-7? y: remove · other key: cancel"));
        assert_eq!(v.key("n", false, 120, 14), Key::Stay);
        assert!(v.confirm.is_none() && !v.typing_open());
        v.key("d", true, 120, 14);
        assert_eq!(v.key("y", false, 120, 14), Key::RemoveWorktree(top, "/home/p/src/api-wt/task-7".into()));
    }

    #[test]
    fn the_repository_rows_name_branch_distance_and_counts() {
        let v = sample();
        assert_eq!(
            status_text(v.status.get(&(None, PathBuf::from("/home/p/src/api")))),
            "main ↑2 · 3 changed · 1 untracked"
        );
        assert_eq!(status_text(v.status.get(&(None, PathBuf::from("/home/p/src/api-wt/task-7")))), "task-7 · clean");
        assert_eq!(status_text(v.status.get(&(None, PathBuf::from("/home/p/src/notes")))), "not read: time limit");
        assert_eq!(status_text(v.status.get(&(None, PathBuf::from("/home/p/src/web")))), "dev ↓4 · clean");
        assert_eq!(status_text(None), "…");
        let d = Status { detached: true, branch: "abc1234".into(), no_commit: false, ..Status::default() };
        assert_eq!(status_text(Some(&Ok(d))), "detached abc1234 · clean");
        assert_eq!(v.head(), "Git · 4 repositories · 1 with changes");
        let mut r = sample();
        r.reading = true;
        r.not_repos = vec!["/x".into()];
        assert_eq!(r.head(), "Git · 4 repositories · reading 4 of 4 · git-repos: 1 folder not in a repository");
    }

    #[test]
    fn keys_move_between_repositories_and_the_log_and_ask_for_what_is_missing() {
        let mut v = sample();
        assert_eq!(v.needs_log(), None);
        assert_eq!(v.key("down", false, 120, 30), Key::Log("/home/p/src/api-wt/task-7".into()));
        assert_eq!(v.key("up", false, 120, 30), Key::Stay);
        assert_eq!(v.key("enter", false, 120, 30), Key::Stay);
        assert_eq!(v.focus, Focus::Log);
        assert!(v.keys_line().starts_with("Enter: diff"));
        v.key("down", false, 120, 30);
        v.key("down", false, 120, 30);
        assert_eq!(v.commit, 2);
        match v.key("enter", false, 120, 30) {
            Key::Commit(top, c) => {
                assert_eq!(top, PathBuf::from("/home/p/src/api"));
                assert_eq!(c.subject, "Keep the old reader for one release");
            }
            k => panic!("{k:?}"),
        }
        v.key("end", false, 120, 30);
        assert_eq!(v.commit, 4);
        assert_eq!(v.key("d", false, 120, 30), Key::Tree("/home/p/src/api".into()));
        assert_eq!(v.key("t", false, 120, 30), Key::Tab("/home/p/src/api".into()));
        assert_eq!(v.key("r", false, 120, 30), Key::Refresh);
        assert_eq!(v.key("f", false, 120, 30), Key::Fetch("/home/p/src/api".into()));
        assert!(v.keys_line().contains("f: fetch"));
        assert_eq!(v.key("escape", false, 120, 30), Key::Stay);
        assert_eq!(v.focus, Focus::Repos);
        v.key("end", false, 120, 30);
        assert_eq!(v.selected, 3);
        assert_eq!(v.commit, 0);
        assert_eq!(v.key("enter", false, 120, 30), Key::Stay);
        assert_eq!(v.focus, Focus::Repos, "no log read yet: the focus stays on the repositories");
        assert_eq!(v.key("escape", false, 120, 30), Key::Close);
        assert!(v.keys_line().contains("f: fetch"));
        let empty = GitScreen::new(vec![], vec![], Look { pref: DiffLayoutPref::Auto, split_cols: 120, syntax: false });
        let mut e = empty;
        assert_eq!(e.key("f", false, 120, 30), Key::Stay, "no repository: nothing to fetch");
    }

    #[test]
    fn fetch_is_git_s_own_fetch_of_every_remote_and_never_forced_or_pushed() {
        assert_eq!(FETCH_ARGS, ["fetch", "--all", "--prune"]);
        assert!(!FETCH_ARGS.iter().any(|a| a.contains("force") || *a == "push" || *a == "pull"));
    }

    #[test]
    fn a_commit_diff_shows_its_header_and_esc_goes_back_to_the_list() {
        let mut v = sample();
        let c = commit("a1", "2026-12-23", "HEAD -> main", "Parse the new header", &["b2"]);
        let files = vec![FileDiff {
            path: "src/head.rs".into(),
            before: Some("fn a() {}\n".into()),
            after: Some("fn a() {}\nfn b() {}\n".into()),
            why: None,
        }];
        let col = Collected { top: "/home/p/src/api".into(), changed: 1, files, ..Collected::default() };
        v.set_diff(What::Commit("api".into(), c.clone()), Ok(col));
        let d = v.diff.as_ref().unwrap();
        assert_eq!(d.file_count(), 1);
        assert_eq!(v.keys_line(), "");
        let rows = v.draw(100, 12, greys());
        let top: String = rows[0].iter().map(|c| c.text.as_str()).collect();
        assert!(top.contains("1/1 src/head.rs  +1 -0  commit a1a1 "), "{top}");
        let foot: String = rows[11].iter().map(|c| c.text.as_str()).collect();
        assert!(foot.contains("esc: back to the list") && !foot.contains("m view"), "{foot}");
        assert_eq!(v.key("escape", false, 100, 12), Key::Stay);
        assert!(v.diff.is_none());
        v.set_diff(What::Commit("api".into(), c.clone()), Ok(Collected::default()));
        assert!(v.diff.is_some());
        v.key("q", false, 100, 12);
        v.set_diff(What::Tree, Err("not in a git repository".into()));
        assert!(v.diff.is_some());
    }

    #[test]
    fn the_list_is_grey_only_and_a_narrow_window_shows_the_focused_column() {
        let v = sample();
        let g = greys();
        let rows = v.draw(120, 12, g);
        let line = |r: &Vec<Cell>| r.iter().map(|c| c.text.as_str()).collect::<String>();
        assert!(line(&rows[3]).contains("api  main ↑2 · 3 changed · 1 untracked"), "{}", line(&rows[3]));
        assert!(line(&rows[4]).contains("  task-7  task-7 · clean"), "{}", line(&rows[4]));
        assert!(line(&rows[4]).contains("Parse the new header  [HEAD -> main]"), "{}", line(&rows[4]));
        let greys = [g.bg, g.bar, g.dim, g.normal, g.strong];
        for c in rows.iter().flatten() {
            assert!(c.fg.is_none_or(|f| greys.contains(&f)) && c.bg.is_none_or(|b| greys.contains(&b)), "{c:?}");
        }
        let narrow = v.draw(60, 12, g);
        assert!(!line(&narrow[4]).contains("Parse the new header"), "{}", line(&narrow[4]));
        let mut l = sample();
        l.focus = Focus::Log;
        let narrow = l.draw(60, 12, g);
        assert!(line(&narrow[4]).contains("Parse the new header"), "{}", line(&narrow[4]));
        let empty = GitScreen::new(vec![], vec![], Look { pref: DiffLayoutPref::Auto, split_cols: 120, syntax: false });
        assert!(line(&empty.draw(100, 6, g)[3]).contains("No repository"));
    }

    pub fn conflicts_sample() -> GitScreen {
        let mut v = sample();
        v.set_op("/home/p/src/api".into(), Some(Op::Merge));
        v.key("x", false, 120, 14);
        v.set_unmerged(Path::new("/home/p/src/api"), Ok(vec!["src/config.rs".into(), "src/retry.rs".into()]));
        v
    }

    fn pull(number: u64, title: &str, author: &str, branch: &str, draft: bool) -> Item {
        Item {
            number,
            title: title.into(),
            author: author.into(),
            branch: branch.into(),
            draft,
            updated: "2026-12-22T10:00:00Z".into(),
            url: format!("https://github.com/example/api/pull/{number}"),
        }
    }

    fn gh() -> Hub {
        Hub { tool: githubs::Tool::Gh, host: "github.com".into(), path: "example/api".into() }
    }

    fn gl() -> Hub {
        Hub { tool: githubs::Tool::Glab, host: "gitlab.com".into(), path: "grp/sub/api".into() }
    }

    pub fn hubs_sample() -> GitScreen {
        let mut v = sample();
        v.key("H", true, 120, 14);
        v.key("h", true, 120, 14);
        v.set_hubs(
            Path::new("/home/p/src/api"),
            vec![gh()],
            0,
            Kind::Pulls,
            Ok(vec![
                pull(12, "Retry per host", "kim", "task-7", false),
                pull(9, "Rework the reader", "ana", "reader", true),
                pull(4, "Fix the header parse", "bo", "header", false),
            ]),
        );
        v
    }

    fn two_hubs() -> GitScreen {
        let mut v = hubs_sample();
        v.set_hubs(
            Path::new("/home/p/src/api"),
            vec![gh(), gl()],
            0,
            Kind::Pulls,
            Ok(vec![pull(12, "Retry per host", "kim", "task-7", false), pull(9, "Rework", "ana", "reader", true)]),
        );
        v
    }

    fn hub_line_of(v: &GitScreen) -> String {
        text_of(&v.draw(120, 14, greys()), 2)
    }

    #[test]
    fn h_opens_the_hubs_column_from_the_list_only_and_the_repos_line_names_it() {
        let mut v = sample();
        assert_eq!(v.key("h", true, 120, 14), Key::Hubs(api()));
        assert_eq!(v.focus, Focus::Hubs);
        assert!(v.hub.is_some());
        assert_eq!(v.key("h", false, 120, 14), Key::Stay);
        assert_eq!(v.focus, Focus::Repos);
        let mut v = sample();
        v.focus = Focus::Log;
        assert_eq!(v.key("h", true, 120, 14), Key::Stay);
        assert_eq!(v.focus, Focus::Log);
        let mut v = sample();
        assert_eq!(
            v.keys_line(),
            "Enter: log · c: changes · b: branches · w: trees · d: tree · f: fetch · p/P: pull/push · x: merge · t: tab · H: hubs"
        );
        v.key("h", true, 120, 14);
        assert_eq!(v.keys_line(), HUB_KEYS);
        v.key("escape", false, 120, 14);
        assert_eq!(v.focus, Focus::Repos);
        v.key("h", true, 120, 14);
        v.key("left", false, 120, 14);
        assert_eq!(v.focus, Focus::Repos);
    }

    #[test]
    fn the_hubs_line_fits_and_names_every_key() {
        let line = HUB_KEYS;
        assert!(line.chars().count() <= 116, "{}", line.chars().count());
        for k in [
            "↑↓",
            "Enter: browser",
            "C: checkout",
            "n: new in a tab",
            "i: pulls/issues",
            "s: next remote",
            "r: read again",
            "←: back",
        ] {
            assert!(line.contains(k), "{k}");
        }
        assert!(!line.contains("p/P") && !line.contains("w:"));
    }

    #[test]
    fn the_arrows_page_keys_home_and_end_move_the_row() {
        let mut v = hubs_sample();
        let at = |v: &GitScreen| v.hub.as_ref().unwrap().selected;
        assert_eq!(at(&v), 0);
        v.key("down", false, 120, 14);
        assert_eq!(at(&v), 1);
        v.key("j", false, 120, 14);
        v.key("j", false, 120, 14);
        assert_eq!(at(&v), 2);
        v.key("k", false, 120, 14);
        assert_eq!(at(&v), 1);
        v.key("up", false, 120, 14);
        v.key("up", false, 120, 14);
        assert_eq!(at(&v), 0);
        v.key("end", false, 120, 14);
        assert_eq!(at(&v), 2);
        v.key("home", false, 120, 14);
        assert_eq!(at(&v), 0);
        v.key("pagedown", false, 120, 14);
        assert_eq!(at(&v), 2);
        v.key("pageup", false, 120, 14);
        assert_eq!(at(&v), 0);
    }

    #[test]
    fn enter_and_o_open_the_url_and_a_file_url_is_refused() {
        let mut v = hubs_sample();
        let url = "https://github.com/example/api/pull/12".to_string();
        assert_eq!(v.key("enter", false, 120, 14), Key::HubOpen(url.clone()));
        assert_eq!(v.key("o", false, 120, 14), Key::HubOpen(url));
        v.key("down", false, 120, 14);
        assert_eq!(v.key("enter", false, 120, 14), Key::HubOpen("https://github.com/example/api/pull/9".into()));
        if let Some(HubItems::List(l)) = v.hub.as_mut().map(|h| &mut h.items) {
            l[1].url = "file:///etc/passwd".into();
        }
        assert_eq!(v.key("enter", false, 120, 14), Key::HubLog("hub, browser refused"));
        assert_eq!(v.note.as_deref(), Some("not opened"));
        if let Some(HubItems::List(l)) = v.hub.as_mut().map(|h| &mut h.items) {
            l[1].url = "https://example.invalid/example/api/pull/9".into();
        }
        assert_eq!(v.key("enter", false, 120, 14), Key::HubLog("hub, browser refused"));
        assert_eq!(v.note.as_deref(), Some("the link is not on this hub"));
        assert_eq!(v.hub_note(Ok(())), "hub, opened in the browser");
        assert_eq!(v.note.as_deref(), Some("opened in the browser"));
        assert_eq!(v.hub_note(Err("not opened (control characters in it)".into())), "hub, browser refused");
        assert_eq!(v.note.as_deref(), Some("not opened (control characters in it)"));
    }

    #[test]
    fn shift_c_asks_and_y_checks_out_while_any_other_key_cancels() {
        let mut v = hubs_sample();
        v.status.insert((None, api()), Ok(Status { branch: "main".into(), ..Status::default() }));
        v.key("down", false, 120, 14);
        assert_eq!(v.key("c", true, 120, 14), Key::Stay);
        assert_eq!(v.confirm, Some(Ask::Checkout(gh(), 9)));
        assert_eq!(
            v.confirm_line().as_deref(),
            Some("check out pull request 9 into branch hub-pr-9? y: check out · other key: cancel")
        );
        assert!(
            hub_line_of(&v).contains("check out pull request 9 into branch hub-pr-9? y: check out · other key: cancel")
        );
        assert_eq!(v.key("y", false, 120, 14), Key::HubCheckout(api(), gh(), 9));
        assert_eq!(v.working.as_deref(), Some("checking out…"));
        assert!(hub_line_of(&v).contains("checking out…"));
        v.working = None;
        for other in ["n", "escape", "x", "enter"] {
            v.key("c", true, 120, 14);
            assert_eq!(v.key(other, false, 120, 14), Key::Stay, "{other}");
            assert!(v.confirm.is_none(), "{other}");
            assert_eq!(v.focus, Focus::Hubs);
        }
    }

    #[test]
    fn a_glab_checkout_names_the_merge_request_and_its_branch() {
        let mut v = two_hubs();
        v.status.insert((None, api()), Ok(Status::default()));
        v.key("s", false, 120, 14);
        v.set_hubs(&api(), vec![gh(), gl()], 1, Kind::Pulls, Ok(vec![pull(5, "Mr", "ana", "x", false)]));
        v.key("c", true, 120, 14);
        assert_eq!(
            v.confirm_line().as_deref(),
            Some("check out merge request 5 into branch hub-mr-5? y: check out · other key: cancel")
        );
    }

    #[test]
    fn a_dirty_repository_refuses_the_checkout_before_asking() {
        let mut v = hubs_sample();
        assert!(v.status.get(&(None, api())).is_some_and(|s| matches!(s, Ok(s) if s.dirty())));
        assert_eq!(v.key("c", true, 120, 14), Key::HubLog("hub, checkout refused"));
        assert!(v.confirm.is_none());
        assert_eq!(v.note.as_deref(), Some("commit or stash your changes first"));
        for (changed, unmerged, untracked) in [(1, 0, 0), (0, 1, 0), (0, 0, 2)] {
            let mut v = hubs_sample();
            v.status.insert((None, api()), Ok(Status { changed, unmerged, untracked, ..Status::default() }));
            assert_eq!(
                v.key("c", true, 120, 14),
                Key::HubLog("hub, checkout refused"),
                "{changed}{unmerged}{untracked}"
            );
            assert!(v.confirm.is_none());
        }
        v.status.insert((None, api()), Ok(Status::default()));
        assert_eq!(v.key("c", true, 120, 14), Key::Stay);
        assert!(v.confirm.is_some());
    }

    #[test]
    fn a_failure_is_worded_with_the_kind_at_checkout_time() {
        let mut v = hubs_sample();
        v.hub.as_mut().unwrap().kind = Kind::Issues;
        assert_eq!(v.hub_done(&api(), Err(Fail::Missing(githubs::Tool::Glab))), "hub, checkout refused");
        assert_eq!(v.note.as_deref(), Some("`glab` is not installed: GitLab merge requests are not shown"));
    }

    #[test]
    fn s_while_the_first_read_runs_says_still_reading() {
        let mut v = sample();
        v.key("h", true, 120, 14);
        assert_eq!(v.key("s", false, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("still reading"));
        let mut v = hubs_sample();
        v.key("s", false, 120, 14);
        assert_eq!(v.note.as_deref(), Some("one hub remote"));
    }

    #[test]
    fn checkout_ends_with_a_note_or_the_tools_line() {
        let mut v = hubs_sample();
        v.working = Some("checking out…".into());
        assert_eq!(v.hub_done(&api(), Ok(())), "hub, checked out");
        assert!(v.working.is_none());
        assert_eq!(v.note.as_deref(), Some("checked out"));
        assert_eq!(
            v.hub_done(&api(), Err(Fail::Refused("error: Your local changes would be overwritten".into()))),
            "hub, checkout refused"
        );
        assert_eq!(v.note.as_deref(), Some("error: Your local changes would be overwritten"));
        assert_eq!(v.hub_done(&api(), Err(Fail::Login(githubs::Tool::Gh))), "hub, checkout refused");
        assert_eq!(v.note.as_deref(), Some("`gh` needs a login: run `gh auth login` in a tab"));
    }

    #[test]
    fn checkout_and_new_refuse_on_issues_and_the_issues_toggle_reads_again() {
        let mut v = hubs_sample();
        assert_eq!(v.key("i", false, 120, 14), Key::HubRead(api(), gh(), Kind::Issues));
        assert_eq!(v.hub.as_ref().unwrap().kind, Kind::Issues);
        assert!(hub_line_of(&v).contains("reading issues…"));
        let issue = pull(3, "Slow start", "ana", "", false);
        assert_eq!(v.set_hubs(&api(), vec![gh()], 0, Kind::Issues, Ok(vec![issue])).as_deref(), Some("hub, issues, 1"));
        assert_eq!(v.key("c", true, 120, 14), Key::Stay);
        assert!(v.confirm.is_none());
        assert_eq!(v.note.as_deref(), Some("issues cannot be checked out"));
        assert_eq!(v.key("n", false, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("new works on pull and merge requests"));
        let rows = v.draw(120, 14, greys());
        assert!(text_of(&rows, 4).contains("GitHub · issues · 1"), "{}", text_of(&rows, 4));
        assert!(
            text_of(&rows, 5).contains("#3 Slow start · ana") && !text_of(&rows, 5).contains("task"),
            "{}",
            text_of(&rows, 5)
        );
        assert_eq!(v.key("i", false, 120, 14), Key::HubRead(api(), gh(), Kind::Pulls));
    }

    #[test]
    fn n_makes_a_pull_or_merge_request_in_a_tab() {
        let mut v = hubs_sample();
        assert_eq!(v.key("n", false, 120, 14), Key::HubNew(api(), githubs::Tool::Gh));
        let mut v = two_hubs();
        v.key("s", false, 120, 14);
        assert_eq!(v.key("n", false, 120, 14), Key::HubNew(api(), githubs::Tool::Glab));
    }

    #[test]
    fn s_wraps_over_the_hub_remotes_and_is_a_note_with_one() {
        let mut v = hubs_sample();
        assert_eq!(v.key("s", false, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("one hub remote"));
        let mut v = two_hubs();
        assert_eq!(v.key("s", false, 120, 14), Key::HubRead(api(), gl(), Kind::Pulls));
        assert_eq!(v.hub.as_ref().unwrap().at, 1);
        assert!(hub_line_of(&v).contains("reading merge requests…"));
        assert_eq!(v.key("s", false, 120, 14), Key::HubRead(api(), gh(), Kind::Pulls));
        assert_eq!(v.hub.as_ref().unwrap().at, 0);
    }

    #[test]
    fn r_reads_again_and_the_selection_is_row_zero() {
        let mut v = hubs_sample();
        v.key("down", false, 120, 14);
        assert_eq!(v.key("r", false, 120, 14), Key::HubRead(api(), gh(), Kind::Pulls));
        assert!(matches!(v.hub.as_ref().unwrap().items, HubItems::Reading));
        let items = vec![pull(30, "New", "kim", "n", false), pull(9, "Rework the reader", "ana", "reader", true)];
        assert_eq!(v.set_hubs(&api(), vec![gh()], 0, Kind::Pulls, Ok(items)).as_deref(), Some("hub, pull requests, 2"));
        assert_eq!(v.hub.as_ref().unwrap().selected, 0);
        assert_eq!(v.set_hubs(&api(), vec![gh()], 0, Kind::Issues, Ok(vec![])), None);
        let mut closed = sample();
        assert_eq!(closed.set_hubs(&api(), vec![gh()], 0, Kind::Pulls, Ok(vec![])), None);
    }

    #[test]
    fn other_keys_do_nothing_in_the_hubs_column() {
        for (k, shift) in [
            ("p", false),
            ("p", true),
            ("b", false),
            ("w", false),
            ("x", false),
            ("t", false),
            ("f", false),
            ("d", false),
            ("tab", false),
            ("c", false),
        ] {
            let mut v = hubs_sample();
            assert_eq!(v.key(k, shift, 120, 14), Key::Stay, "{k}");
            assert_eq!(v.focus, Focus::Hubs, "{k}");
        }
    }

    #[test]
    fn every_reserved_line_text_is_shown_and_the_column_stays() {
        let mut v = sample();
        v.key("h", true, 120, 14);
        assert!(hub_line_of(&v).contains("reading pull requests…"));
        assert_eq!(v.set_hubs(&api(), vec![], 0, Kind::Pulls, Ok(vec![])).as_deref(), Some("hub, no remote"));
        assert!(hub_line_of(&v).contains("no GitHub or GitLab remote: nothing to list"));
        assert!(text_of(&v.draw(120, 14, greys()), 4).contains("no hub remote"));
        let mut v = hubs_sample();
        let cases = [
            (
                Fail::Missing(githubs::Tool::Gh),
                "`gh` is not installed: GitHub pull requests are not shown",
                "hub, tool missing",
            ),
            (Fail::Login(githubs::Tool::Gh), "`gh` needs a login: run `gh auth login` in a tab", "hub, needs a login"),
            (Fail::Timeout(githubs::Tool::Gh, 20), "gh did not answer in 20 s", "hub, not read"),
            (Fail::Refused("HTTP 500".into()), "HTTP 500", "hub, not read"),
        ];
        for (f, text, log) in cases {
            assert_eq!(v.set_hubs(&api(), vec![gh()], 0, Kind::Pulls, Err(f)).as_deref(), Some(log));
            assert!(hub_line_of(&v).contains(text), "{} in {}", text, hub_line_of(&v));
            assert_eq!(v.focus, Focus::Hubs);
            assert_eq!(v.key("down", false, 120, 14), Key::Stay);
        }
        v.set_hubs(&api(), vec![gh()], 0, Kind::Pulls, Ok(vec![]));
        assert!(hub_line_of(&v).contains("no open pull requests"));
        let mut v = two_hubs();
        v.key("s", false, 120, 14);
        v.set_hubs(&api(), vec![gh(), gl()], 1, Kind::Pulls, Ok(vec![]));
        assert!(hub_line_of(&v).contains("no open merge requests"));
        assert!(text_of(&v.draw(120, 14, greys()), 4).contains("GitLab · merge requests · 0 · 2/2 remotes"));
    }

    #[test]
    fn a_note_wins_over_the_state_line_and_a_new_repository_clears_the_column() {
        let mut v = hubs_sample();
        v.note = Some("opened in the browser".into());
        assert!(hub_line_of(&v).contains("opened in the browser"));
        v.focus = Focus::Repos;
        v.key("j", false, 120, 14);
        assert!(v.hub.is_none());
        let mut v = hubs_sample();
        v.focus = Focus::Repos;
        assert!(!hub_line_of(&v).contains("reading"));
    }

    #[test]
    fn the_hubs_column_draws_rows_with_the_draft_mark_and_stays_grey_at_every_width() {
        let g = greys();
        let v = hubs_sample();
        let rows = v.draw(120, 14, g);
        assert!(text_of(&rows, 3).contains("api · ") && text_of(&rows, 3).contains("· hubs"), "{}", text_of(&rows, 3));
        assert!(text_of(&rows, 4).contains("GitHub · pull requests · 3"), "{}", text_of(&rows, 4));
        assert!(text_of(&rows, 5).contains("#12 Retry per host · kim · task-7"), "{}", text_of(&rows, 5));
        assert!(text_of(&rows, 6).contains("#9 draft · Rework the reader · ana · reader"), "{}", text_of(&rows, 6));
        assert!(text_of(&rows, 5).contains("›") && !text_of(&rows, 6).contains("›"));
        assert!(text_of(&rows, 1).contains("Enter: browser · C: checkout"));
        for w in [40, 60, 72, 100, 120, 200] {
            let rows = hubs_sample().draw(w, 14, g);
            all_greys(&rows, g);
            assert!(rows.iter().all(|r| r.len() == w));
        }
        let narrow = hubs_sample().draw(60, 14, g);
        assert!(text_of(&narrow, 4).contains("GitHub · pull requests · 3"), "{}", text_of(&narrow, 4));
        let mut c = hubs_sample();
        c.key("c", true, 120, 14);
        all_greys(&c.draw(120, 14, g), g);
    }

    #[test]
    fn the_selected_row_scrolls_into_view() {
        let mut v = hubs_sample();
        let items: Vec<Item> = (1..=20).map(|n| pull(n, &format!("Title {n}"), "kim", "b", false)).collect();
        v.set_hubs(&api(), vec![gh()], 0, Kind::Pulls, Ok(items));
        v.key("end", false, 120, 8);
        let rows = v.draw(120, 8, greys());
        let all: String = (0..8).map(|y| text_of(&rows, y)).collect();
        assert!(all.contains("#20 Title 20") && !all.contains("#1 Title 1 "), "{all}");
    }

    fn api() -> PathBuf {
        PathBuf::from("/home/p/src/api")
    }

    fn all_greys(rows: &[Vec<Cell>], g: Greys) {
        let ok = [g.bg, g.bar, g.dim, g.normal, g.strong];
        for c in rows.iter().flatten() {
            assert!(c.fg.is_none_or(|f| ok.contains(&f)) && c.bg.is_none_or(|b| ok.contains(&b)), "{c:?}");
        }
    }

    #[test]
    fn p_pulls_and_shift_p_pushes_from_every_column() {
        for focus in [Focus::Repos, Focus::Log, Focus::Changes, Focus::Branches, Focus::Worktrees, Focus::Conflicts] {
            let mut v = sample();
            v.focus = focus;
            assert_eq!(v.key("p", false, 120, 30), Key::Pull(api()), "{focus:?}");
            v.focus = focus;
            assert_eq!(v.key("p", true, 120, 30), Key::Push(api()), "{focus:?}");
        }
    }

    #[test]
    fn a_push_without_an_upstream_asks_and_only_y_opens_the_tab() {
        let mut v = sample();
        let args: Vec<String> = ["push", "-u", "origin", "task-7"].iter().map(|a| a.to_string()).collect();
        v.ask_push("origin".into(), "task-7".into(), args.clone());
        assert_eq!(
            v.confirm_line().as_deref(),
            Some("push task-7 to origin and set it as upstream? y: push · other key: cancel")
        );
        assert!(text_of(&v.draw(120, 12, greys()), 2).contains("set it as upstream? y: push"));
        assert_eq!(v.key("y", false, 120, 30), Key::PushTab(api(), args.clone()));
        v.ask_push("origin".into(), "task-7".into(), args);
        assert_eq!(v.key("n", false, 120, 30), Key::Stay);
        assert!(v.confirm.is_none());
    }

    #[test]
    fn only_a_plain_push_of_one_branch_passes_the_guard() {
        let a = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<String>>();
        assert!(safe_push_args(&a(&["push", "origin", "main:main"])));
        assert!(safe_push_args(&a(&["push", "-u", "origin", "main"])));
        for bad in [
            &["push", "--force", "origin", "main"][..],
            &["push", "--force-with-lease", "origin", "main"],
            &["push", "-f", "origin", "main"],
            &["push", "origin", "+main:main"],
            &["push", "origin", "main:+main"],
            &["push", "--delete", "origin", "main"],
            &["pull", "--ff-only"],
            &["push", "origin", "main"],
            &["push", "origin", ":main"],
            &["push", "origin", "main:"],
            &["push", "origin", ":"],
            &["push", "", "main:main"],
            &["push", "-x", "origin", "main"],
            &["push", "-u", "origin", "-f"],
            &["push", "-u", "origin", "+main"],
            &["push", "-u", "origin", "main", "extra"],
            &["push", "-u", "-origin", "main"],
            &["push", "-origin", "main:main"],
            &["push", "origin", "main:-x"],
            &[],
        ] {
            assert!(!safe_push_args(&a(bad)), "{bad:?}");
        }
    }

    #[test]
    fn m_and_r_in_the_branches_ask_and_y_runs_them() {
        let mut v = branches_sample();
        assert_eq!(v.key("m", true, 120, 14), Key::Stay);
        assert_eq!(v.confirm_line().as_deref(), Some("merge old-fix into main? y: merge · other key: cancel"));
        assert_eq!(v.key("y", false, 120, 14), Key::Merge(api(), "old-fix".into()));
        assert_eq!(v.working.as_deref(), Some("merging…"));
        assert!(text_of(&v.draw(120, 12, greys()), 2).contains("merging…"));
        assert_eq!(v.key("m", true, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("still working"));
        v.working = None;
        v.note = None;
        assert_eq!(v.key("r", true, 120, 14), Key::Stay);
        assert_eq!(v.confirm_line().as_deref(), Some("rebase main onto old-fix? y: rebase · other key: cancel"));
        assert_eq!(v.key("y", false, 120, 14), Key::Rebase(api(), "old-fix".into()));
        assert_eq!(v.working.as_deref(), Some("rebasing…"));
        v.working = None;
        assert_eq!(v.key("r", true, 120, 14), Key::Stay);
        assert_eq!(v.key("escape", false, 120, 14), Key::Stay);
        assert!(v.confirm.is_none() && v.working.is_none());
    }

    #[test]
    fn merging_the_current_branch_or_while_an_operation_is_open_only_sets_a_note() {
        let mut v = branches_sample();
        v.key("up", false, 120, 14);
        v.key("m", true, 120, 14);
        assert_eq!(v.note.as_deref(), Some("that is the current branch"));
        assert!(v.confirm.is_none());
        let mut v = branches_sample();
        v.set_op(api(), Some(Op::Rebase));
        v.key("m", true, 120, 14);
        assert!(v.confirm.is_none());
        assert!(v.note.as_deref().unwrap_or_default().contains("open already"));
    }

    #[test]
    fn x_needs_an_operation_and_opens_the_conflicts_column() {
        let mut v = sample();
        assert_eq!(v.key("x", false, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("no merge or rebase in progress"));
        assert_eq!(v.focus, Focus::Repos);
        let v = conflicts_sample();
        assert_eq!(v.focus, Focus::Conflicts);
        assert_eq!(v.conflicts_banner(), "merging: 2 file(s) in conflict");
        let mut v = v;
        v.set_op(api(), Some(Op::Rebase));
        assert_eq!(v.conflicts_banner(), "rebasing: 2 file(s) in conflict");
        v.set_op(api(), None);
        assert_eq!(v.conflicts_banner(), "no merge or rebase in progress");
    }

    #[test]
    fn the_repository_row_says_merging_or_rebasing() {
        let g = greys();
        let mut v = sample();
        assert!(!text_of(&v.draw(120, 12, g), 3).contains("merging"));
        v.set_op(api(), Some(Op::Merge));
        assert!(text_of(&v.draw(120, 12, g), 3).contains("merging · "));
        v.set_op(api(), Some(Op::Rebase));
        assert!(text_of(&v.draw(120, 12, g), 3).contains("rebasing · "));
    }

    #[test]
    fn the_conflicts_column_lists_files_and_enter_opens_the_selected_one() {
        let g = greys();
        let mut v = conflicts_sample();
        let rows = v.draw(120, 14, g);
        assert!(text_of(&rows, 3).contains("conflicts"), "{}", text_of(&rows, 3));
        assert!(text_of(&rows, 4).contains("merging: 2 file(s) in conflict"));
        assert!(text_of(&rows, 5).contains("U src/config.rs"));
        assert!(text_of(&rows, 6).contains("U src/retry.rs"));
        assert_eq!(v.key("enter", false, 120, 14), Key::ReadConflict(api(), "src/config.rs".into()));
        v.key("down", false, 120, 14);
        assert_eq!(v.key("enter", false, 120, 14), Key::ReadConflict(api(), "src/retry.rs".into()));
        v.key("down", false, 120, 14);
        assert_eq!(v.conflicts.as_ref().map(|c| c.at), Some(1));
        v.key("up", false, 120, 14);
        v.key("up", false, 120, 14);
        assert_eq!(v.conflicts.as_ref().map(|c| c.at), Some(0));
        assert_eq!(v.key("left", false, 120, 14), Key::Stay);
        assert_eq!(v.focus, Focus::Repos);
    }

    #[test]
    fn a_asks_to_abort_and_c_continues_only_when_no_file_is_left() {
        let mut v = conflicts_sample();
        assert_eq!(v.key("a", true, 120, 14), Key::Stay);
        assert_eq!(
            v.confirm_line().as_deref(),
            Some("abort the merge? edits in the files in conflict are lost · y: abort · other key: cancel")
        );
        assert_eq!(v.key("x", false, 120, 14), Key::Stay);
        assert!(v.confirm.is_none() && v.working.is_none());
        assert_eq!(v.key("c", true, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("2 file(s) still in conflict"));
        v.set_unmerged(Path::new("/home/p/src/api"), Ok(vec![]));
        assert_eq!(v.key("c", true, 120, 14), Key::Continue(api(), Op::Merge));
        assert_eq!(v.working.as_deref(), Some("continuing…"));
        v.working = None;
        v.set_op(api(), Some(Op::Rebase));
        v.key("a", true, 120, 14);
        assert_eq!(
            v.confirm_line().as_deref(),
            Some("abort the rebase? edits in the files in conflict are lost · y: abort · other key: cancel")
        );
        assert_eq!(v.key("y", false, 120, 14), Key::Abort(api(), Op::Rebase));
        assert_eq!(v.working.as_deref(), Some("aborting…"));
    }

    #[test]
    fn what_ran_sets_the_note_the_log_word_and_the_column() {
        let mut v = branches_sample();
        assert_eq!(v.ran(Ran::Merge, api(), Outcome::Done), "merged");
        assert_eq!(v.note.as_deref(), Some("merged"));
        assert_eq!(v.ran(Ran::Rebase, api(), Outcome::Done), "rebased");
        assert_eq!(v.ran(Ran::Merge, api(), Outcome::Refused("dirty".into())), "merge refused");
        assert_eq!(v.note.as_deref(), Some("dirty"));
        assert_eq!(v.ran(Ran::Rebase, api(), Outcome::Refused("x".into())), "rebase refused");
        assert_eq!(v.ran(Ran::Continue, api(), Outcome::Refused("x".into())), "continue refused");
        assert_eq!(v.focus, Focus::Branches);
        assert_eq!(v.ran(Ran::Merge, api(), Outcome::Conflicts(3)), "conflicts, 3");
        assert_eq!(v.focus, Focus::Conflicts);
        assert_eq!(v.ops.get(&api()), Some(&Some(Op::Merge)));
        assert_eq!(v.ran(Ran::Continue, api(), Outcome::Done), "continued");
        assert_eq!(v.focus, Focus::Repos);
        assert_eq!(v.ops.get(&api()), Some(&None));
        v.set_op(api(), Some(Op::Rebase));
        v.show_conflicts(&api());
        assert_eq!(v.aborted(api(), Err("no".into())), "abort refused");
        assert_eq!(v.focus, Focus::Conflicts);
        assert_eq!(v.aborted(api(), Ok(())), "aborted");
        assert_eq!(v.focus, Focus::Repos);
        assert_eq!(v.ops.get(&api()), Some(&None));
    }

    #[test]
    fn the_open_conflict_view_maps_o_t_a_e_and_esc_and_covers_the_screen() {
        let g = greys();
        let mut v = conflicts_sample();
        v.open_conflict(api(), Ok(crate::gitconflict::tests::sample().file().clone()));
        assert!(v.open.is_some());
        let rows = v.draw(120, 14, g);
        assert!(text_of(&rows, 0).contains("src/config.rs"), "{}", text_of(&rows, 0));
        all_greys(&rows, g);
        assert_eq!(v.key("o", false, 120, 14), Key::Chose(api()));
        assert_eq!(v.key("t", false, 120, 14), Key::Chose(api()));
        assert_eq!(v.key("a", false, 120, 14), Key::Resolve(api()));
        assert_eq!(v.key("e", false, 120, 14), Key::Edit(api(), "src/config.rs".into()));
        assert_eq!(v.key("escape", false, 120, 14), Key::Stay);
        assert!(v.open.is_none());
        assert_eq!(v.focus, Focus::Conflicts);
        v.open_conflict(api(), Err("gone".into()));
        assert!(v.open.is_none());
        assert_eq!(v.note.as_deref(), Some("no conflict view: gone"));
    }

    #[test]
    fn the_conflicts_column_is_grey_only_and_fits_every_width() {
        let g = greys();
        for w in [40, 60, 72, 100, 120, 200] {
            let rows = conflicts_sample().draw(w, 14, g);
            all_greys(&rows, g);
            assert!(rows.iter().all(|r| r.len() == w));
        }
        let mut v = conflicts_sample();
        v.confirm = Some(Ask::Abort(Op::Merge));
        all_greys(&v.draw(120, 14, g), g);
    }

    fn real_conflict(name: &str) -> Option<PathBuf> {
        use crate::gitview::tests::{repo, sh};
        let top = repo(name)?;
        std::fs::write(top.join("f.txt"), "a\nb\nc\n").ok()?;
        let ok = sh(&top, &["add", "f.txt"]) && sh(&top, &["commit", "-q", "-m", "base"]);
        std::fs::write(top.join("f.txt"), "a\nours\nc\n").ok()?;
        let ok = ok && sh(&top, &["checkout", "-q", "-b", "topic", "HEAD"]);
        let ok = ok && sh(&top, &["checkout", "-q", "main"]);
        let ok = ok && sh(&top, &["commit", "-q", "-am", "ours"]);
        let ok = ok && sh(&top, &["checkout", "-q", "topic"]);
        std::fs::write(top.join("f.txt"), "a\ntheirs\nc\n").ok()?;
        let ok = ok && sh(&top, &["commit", "-q", "-am", "theirs"]);
        let ok = ok && sh(&top, &["checkout", "-q", "main"]);
        let _ = sh(&top, &["merge", "-q", "--no-edit", "topic"]);
        ok.then_some(top)
    }

    #[test]
    fn a_file_changed_on_disk_since_the_view_was_read_is_refused_and_left_alone() {
        let Some(top) = real_conflict("g3u-screen-changed") else { return };
        let mut v = sample();
        v.repos[0].top = top.clone();
        v.set_op(top.clone(), Some(Op::Merge));
        v.open_conflict(top.clone(), crate::gitconflict::read(&top, "f.txt"));
        let edited = "a\nmy own words\nc\n";
        std::fs::write(top.join("f.txt"), edited).unwrap();
        assert_eq!(v.key("t", false, 120, 14), Key::Chose(top.clone()));
        assert_eq!(v.conflict_write(), Err("the file changed: read again (Esc, Enter)".into()));
        assert_eq!(std::fs::read_to_string(top.join("f.txt")).unwrap(), edited);
        assert_eq!(v.conflict_resolve(), Err("the file changed: read again (Esc, Enter)".into()));
        assert!(v.open.is_some());
    }

    #[test]
    fn a_malformed_file_does_not_open_the_view() {
        let mut v = conflicts_sample();
        v.open_conflict(api(), crate::gitconflict::parse("f.txt", "a\n<<<<<<< H\nx\n=======\ny\n=======\n>>>>>>> t\n"));
        assert!(v.open.is_none());
        assert_eq!(v.note.as_deref(), Some("no conflict view: malformed conflict markers"));
    }

    #[test]
    fn choosing_writes_the_file_and_marking_resolved_goes_back_to_the_list() {
        let Some(top) = real_conflict("g3u-screen-conflict") else { return };
        let mut v = sample();
        v.repos[0].top = top.clone();
        v.set_op(top.clone(), Some(Op::Merge));
        v.open_conflict(top.clone(), crate::gitconflict::read(&top, "f.txt"));
        assert!(v.open.is_some());
        assert!(v.conflict_resolve().is_err());
        assert!(v.open.is_some());
        assert_eq!(v.key("down", false, 120, 14), Key::Stay);
        assert_eq!(v.key("t", false, 120, 14), Key::Chose(top.clone()));
        assert_eq!(v.conflict_write(), Ok(()));
        assert_eq!(std::fs::read_to_string(top.join("f.txt")).unwrap_or_default(), "a\ntheirs\nc\n");
        assert_eq!(v.key("a", false, 120, 14), Key::Resolve(top.clone()));
        assert_eq!(v.conflict_resolve(), Ok(()));
        assert!(v.open.is_none());
        assert_eq!(crate::gitops::unmerged(&top), Ok(vec![]));
    }

    fn all_grey(rows: &[Vec<Cell>], g: Greys) {
        let greys = [g.bg, g.bar, g.dim, g.normal, g.strong];
        for c in rows.iter().flatten() {
            assert!(c.fg.is_none_or(|f| greys.contains(&f)) && c.bg.is_none_or(|b| greys.contains(&b)), "{c:?}");
        }
    }

    #[test]
    fn without_a_host_the_rows_are_the_local_repositories_alone() {
        let v = sample();
        assert!(v.hosts.is_empty());
        assert_eq!(v.rows_list().len(), v.repos.len());
        let rows = v.draw(120, 14, greys());
        assert!(text_of(&rows, 3).contains("api  main ↑2"), "{}", text_of(&rows, 3));
        assert!(text_of(&rows, 6).contains("web  dev ↓4"), "{}", text_of(&rows, 6));
        assert!(!text_of(&rows, 7).contains("connected"));
        let mut v = sample();
        v.set_hosts(vec![], vec![]);
        assert_eq!(text_of(&v.draw(120, 14, greys()), 7), text_of(&rows, 7));
        assert!(v.keys_line().contains("p/P: pull/push"));
    }

    #[test]
    fn a_connected_host_has_a_header_row_and_its_repositories_below_like_worktrees_in_greys_only() {
        let g = greys();
        let v = remote_sample();
        let rows = v.draw(120, 14, g);
        assert!(text_of(&rows, 7).contains("pauli · connected"), "{}", text_of(&rows, 7));
        assert!(text_of(&rows, 8).contains("notes  main · clean"), "{}", text_of(&rows, 8));
        assert!(text_of(&rows, 9).contains("rapid  main · 2 changed · 1 untracked"), "{}", text_of(&rows, 9));
        assert!(text_of(&rows, 10).contains("  step-3  step-3 · clean"), "{}", text_of(&rows, 10));
        let head = rows[7].iter().find(|c| c.text == "p").unwrap();
        assert_eq!(head.fg, Some(g.dim));
        assert!(text_of(&rows, 3).contains("rapid · /srv/rapid"), "{}", text_of(&rows, 3));
        assert!(text_of(&rows, 4).contains("Read the host list"), "{}", text_of(&rows, 4));
        assert!(!text_of(&rows, 3).contains("as of"));
        all_grey(&rows, g);
        assert_eq!(v.current().map(|r| r.key()), Some(remote_key("/srv/rapid")));
        assert!(v.keys_line().contains("t: tab there") && !v.keys_line().contains("P"));
    }

    #[test]
    fn the_narrow_screen_shows_the_host_list_then_the_log_in_greys_only() {
        let g = greys();
        let mut v = remote_sample();
        let rows = v.draw(60, 14, g);
        assert!(text_of(&rows, 7).contains("pauli · connected"), "{}", text_of(&rows, 7));
        all_grey(&rows, g);
        v.key("enter", false, 60, 14);
        let rows = v.draw(60, 14, g);
        assert!(text_of(&rows, 4).contains("Read the host list"), "{}", text_of(&rows, 4));
        all_grey(&rows, g);
    }

    #[test]
    fn a_host_header_is_not_selectable_and_the_selection_walks_over_it() {
        let mut v = remote_sample();
        v.selected = 3;
        assert_eq!(v.key("down", false, 120, 14), Key::Remote("pauli".into(), PathBuf::from("/srv/notes"), Go::Log));
        assert_eq!(v.current().map(|r| r.name.clone()), Some("notes".to_string()));
        assert_eq!(v.key("up", false, 120, 14), Key::Log(PathBuf::from("/home/p/src/web")));
        assert_eq!(v.current().map(|r| r.name.clone()), Some("web".to_string()));
    }

    #[test]
    fn a_remote_repository_answers_every_write_key_with_the_read_only_note() {
        let mut v = remote_sample();
        let note = crate::gitremote::read_only_note("pauli");
        assert_eq!(note, "pauli: read only here · t: open a tab there");
        for (key, shift) in [("p", true), ("x", false), ("h", true)] {
            v.note = None;
            assert_eq!(v.key(key, shift, 120, 14), Key::Stay, "{key}");
            assert_eq!(v.note.as_deref(), Some(note.as_str()), "{key}");
            assert_eq!(v.focus, Focus::Repos, "{key}");
            assert!(v.hub.is_none(), "{key}");
        }
        assert_eq!(v.key("c", false, 120, 14), Key::Remote("pauli".into(), PathBuf::from("/srv/rapid"), Go::Changes));
        let ch = |path: &str, index, worktree| Change { path: path.into(), index, worktree };
        v.set_changes(&remote_key("/srv/rapid"), Ok(vec![ch("a.rs", ' ', 'M'), ch("b.rs", 'M', ' ')]));
        v.key("down", false, 120, 14);
        for (key, shift) in [("space", false), ("+", false), ("-", false), ("c", false), ("a", false)] {
            v.note = None;
            assert_eq!(v.key(key, shift, 120, 14), Key::Stay, "{key}");
            assert_eq!(v.note.as_deref(), Some(note.as_str()), "{key}");
        }
        v.note = None;
        assert_eq!(v.key("enter", false, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("file diffs: use the working-tree diff"));
        let rows = v.draw(120, 14, greys());
        assert!(text_of(&rows, 2).contains("file diffs: use the working-tree diff"));
        v.key("escape", false, 120, 14);
        assert_eq!(v.key("b", false, 120, 14), Key::Remote("pauli".into(), PathBuf::from("/srv/rapid"), Go::Branches));
        let br = |name: &str, current| Branch {
            name: name.into(),
            current,
            upstream: None,
            ahead: 0,
            behind: 0,
            gone: false,
        };
        v.set_branches(&remote_key("/srv/rapid"), Ok(vec![br("main", true), br("topic", false)]));
        v.key("down", false, 120, 14);
        for (key, shift) in [("enter", false), ("n", false), ("m", false), ("m", true), ("r", true), ("d", true)] {
            v.note = None;
            assert_eq!(v.key(key, shift, 120, 14), Key::Stay, "{key} {shift}");
            assert_eq!(v.note.as_deref(), Some(note.as_str()), "{key} {shift}");
        }
        assert!(v.typing.is_none() && v.confirm.is_none());
        let rows = v.draw(120, 14, greys());
        assert!(text_of(&rows, 2).contains("pauli: read only here · t: open a tab there"));
        v.key("escape", false, 120, 14);
        assert_eq!(v.key("w", false, 120, 14), Key::Remote("pauli".into(), PathBuf::from("/srv/rapid"), Go::Worktrees));
        for (key, shift) in [("n", false), ("d", true)] {
            v.note = None;
            assert_eq!(v.key(key, shift, 120, 14), Key::Stay, "{key}");
            assert_eq!(v.note.as_deref(), Some(note.as_str()), "{key}");
        }
    }

    #[test]
    fn the_read_keys_of_a_remote_repository_go_to_its_host() {
        let mut v = remote_sample();
        let top = PathBuf::from("/srv/rapid");
        let go = |g: Go| Key::Remote("pauli".into(), top.clone(), g);
        assert_eq!(v.key("f", false, 120, 14), go(Go::Fetch));
        assert_eq!(v.key("p", false, 120, 14), go(Go::Pull));
        assert_eq!(v.key("d", false, 120, 14), go(Go::Tree));
        assert_eq!(v.key("t", false, 120, 14), go(Go::Tab));
        assert_eq!(v.key("r", false, 120, 14), Key::Refresh);
        v.key("enter", false, 120, 14);
        assert_eq!(v.focus, Focus::Log);
        let first = v.commits()[0].clone();
        assert_eq!(v.key("enter", false, 120, 14), go(Go::Commit(first)));
    }

    #[test]
    fn a_remote_worktree_opens_a_tab_there_and_cannot_be_adopted_or_changed() {
        let mut v = remote_sample();
        v.key("w", false, 120, 14);
        let w = |path: &str, main| Worktree {
            path: PathBuf::from(path),
            branch: Some("main".into()),
            detached: None,
            locked: false,
            prunable: false,
            main,
        };
        v.set_worktrees(&remote_key("/srv/rapid"), Ok(vec![w("/srv/rapid", true), w("/srv/rapid-wt/step-3", false)]));
        v.key("down", false, 120, 14);
        assert_eq!(
            v.key("t", false, 120, 14),
            Key::Remote("pauli".into(), PathBuf::from("/srv/rapid-wt/step-3"), Go::Tab)
        );
        assert_eq!(v.key("enter", false, 120, 14), Key::Stay);
        assert_eq!(v.repos.len(), 7);
        assert!(v.extra.is_empty());
        let rows = v.draw(120, 14, greys());
        assert!(text_of(&rows, 5).contains("/srv/rapid-wt/step-3"), "{}", text_of(&rows, 5));
    }

    #[test]
    fn a_host_whose_link_is_down_keeps_its_rows_dimmed_with_as_of_and_asks_nothing() {
        let g = greys();
        let mut v = remote_down_sample();
        let rows = v.draw(120, 14, g);
        assert!(text_of(&rows, 7).contains("pauli · connection lost · reconnecting"), "{}", text_of(&rows, 7));
        assert!(text_of(&rows, 8).contains("notes  as of main · clean"), "{}", text_of(&rows, 8));
        assert!(text_of(&rows, 9).contains("as of main"), "{}", text_of(&rows, 9));
        assert!(text_of(&rows, 3).contains("rapid · /srv/rapid · as of the last read"), "{}", text_of(&rows, 3));
        let dim = rows[8].iter().find(|c| c.text == "n").unwrap();
        assert_eq!(dim.fg, Some(g.dim));
        assert!(text_of(&rows, 3).contains("api"));
        all_grey(&rows, g);
        for k in ["f", "p", "d", "t", "c", "b", "w"] {
            v.focus = Focus::Repos;
            v.note = None;
            assert_eq!(v.key(k, false, 120, 14), Key::Stay, "{k}");
            assert_eq!(v.note.as_deref(), Some("connection lost · reconnecting"), "{k}");
        }
        v.focus = Focus::Repos;
        v.selected = 3;
        v.note = None;
        assert_eq!(v.key("down", false, 120, 14), Key::Stay);
        assert_eq!(v.note.as_deref(), Some("connection lost · reconnecting"));
        let rows = v.draw(60, 14, g);
        all_grey(&rows, g);
        assert!(text_of(&rows, 7).contains("connection lost"), "{}", text_of(&rows, 7));
    }

    #[test]
    fn the_same_path_on_two_hosts_and_here_are_three_repositories() {
        let a: RepoKey = (None, PathBuf::from("/srv/x"));
        let b: RepoKey = (Some("pauli".into()), PathBuf::from("/srv/x"));
        let c: RepoKey = (Some("web".into()), PathBuf::from("/srv/x"));
        assert!(a != b && b != c && a != c);
        let mut v = remote_sample();
        let rows = vec![
            HostRow { host: "pauli".into(), line: None, reading: false },
            HostRow { host: "web".into(), line: None, reading: false },
        ];
        v.set_hosts(rows, vec![Repo::remote("pauli", "/srv/x", None), Repo::remote("web", "/srv/x", None)]);
        v.status.insert(b.clone(), Ok(Status { branch: "main".into(), ..Status::default() }));
        v.status.insert(c.clone(), Ok(Status { branch: "dev".into(), ..Status::default() }));
        assert_eq!(status_text(v.status.get(&b)), "main · clean");
        assert_eq!(status_text(v.status.get(&c)), "dev · clean");
        assert_eq!(status_text(v.status.get(&a)), "…");
        assert_eq!(v.repos.iter().filter(|r| r.top == Path::new("/srv/x")).count(), 2);
    }

    #[test]
    fn relisting_a_host_drops_the_rows_and_reads_of_repositories_it_no_longer_lists() {
        let mut v = remote_sample();
        let rows = v.hosts.clone();
        v.set_hosts(rows.clone(), vec![Repo::remote("pauli", "/srv/rapid", None)]);
        assert_eq!(v.remote_repos().len(), 1);
        assert_eq!(v.current().map(|r| r.key()), Some(remote_key("/srv/rapid")));
        assert!(!v.status.contains_key(&remote_key("/srv/notes")));
        assert!(v.status.contains_key(&remote_key("/srv/rapid")));
        assert!(v.logs.contains_key(&remote_key("/srv/rapid")));
        v.set_hosts(vec![], v.remote_repos());
        assert!(v.remote_repos().is_empty());
        assert_eq!(v.repos.len(), 4);
        assert!(v.selected < 4);
        assert!(v.status.keys().all(|k| k.0.is_none()));
    }

    #[test]
    fn a_new_read_forgets_the_reads_of_hosts_it_asks_again_and_keeps_those_of_a_host_that_is_down() {
        let mut v = remote_sample();
        v.forget_reads(&["other".to_string()]);
        assert!(v.status.keys().all(|k| k.0.is_some()));
        assert_eq!(v.status.len(), 3);
        assert!(v.logs.contains_key(&remote_key("/srv/rapid")));
        v.forget_reads(&["pauli".to_string()]);
        assert!(v.status.is_empty() && v.logs.is_empty() && v.graphs.is_empty());
    }

    #[test]
    fn a_remote_set_relisted_by_the_local_list_keeps_its_rows_and_selection() {
        let mut v = remote_sample();
        let local: Vec<Repo> = v.repos.iter().filter(|r| r.host.is_none()).cloned().collect();
        v.set_repos(local[..2].to_vec());
        assert_eq!(v.repos.len(), 5);
        assert_eq!(v.current().map(|r| r.key()), Some(remote_key("/srv/rapid")));
    }

    #[test]
    fn a_windows_style_path_on_a_host_keeps_its_name_and_is_shown_as_it_is() {
        let mut v = remote_sample();
        let rows = v.hosts.clone();
        v.set_hosts(rows, vec![Repo::remote("pauli", "C:\\work\\api", None)]);
        v.selected = 4;
        assert_eq!(v.current().map(|r| r.name.clone()), Some("api".to_string()));
        let rows = v.draw(120, 14, greys());
        assert!(text_of(&rows, 3).contains("api · C:\\work\\api"), "{}", text_of(&rows, 3));
        assert_eq!(crate::gitrepos::remote_name("/srv/rapid/"), "rapid");
        assert_eq!(crate::gitrepos::remote_name("C:\\work\\"), "work");
    }
}
