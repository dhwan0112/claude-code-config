use std::collections::HashMap;
use std::path::{Path, PathBuf};

use haetty_core::Cell;
use haetty_proto::query::Collected;

use crate::diffview::{self, DiffLayoutPref, DiffView, Layout, Rect};
use crate::gitrepos::{Commit, Repo, Status};
use crate::ui::{blank, fit, put, Greys};

#[derive(Debug)]
pub enum Event {
    Status(u64, PathBuf, Result<Status, String>),
    Log(u64, PathBuf, Result<Vec<Commit>, String>),
    Diff(u64, What, Result<Collected, String>),
    Done(u64),
}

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Repos,
    Log,
}

pub struct Look {
    pub pref: DiffLayoutPref,
    pub split_cols: usize,
    pub syntax: bool,
}

pub struct GitScreen {
    pub repos: Vec<Repo>,
    pub status: HashMap<PathBuf, Result<Status, String>>,
    pub logs: HashMap<PathBuf, Result<Vec<Commit>, String>>,
    pub not_repos: Vec<PathBuf>,
    pub selected: usize,
    pub focus: Focus,
    pub commit: usize,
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
pub const DIFF_KEYS: &str = "j/k · space/b · g/G · n/p file · ]/[ hunk · v layout · esc: back to the list";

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
            status: HashMap::new(),
            logs: HashMap::new(),
            not_repos,
            selected: 0,
            focus: Focus::Repos,
            commit: 0,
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
        self.logs.get(&self.current()?.top)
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

    pub fn needs_log(&self) -> Option<PathBuf> {
        let r = self.current()?;
        (!self.logs.contains_key(&r.top)).then(|| r.top.clone())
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
        if self.diff.is_some() {
            return "";
        }
        match self.focus {
            Focus::Repos => "↑↓ repository · Enter: its log · d: working tree · f: fetch in a tab · t: new tab there · r: read again · Esc",
            Focus::Log => "↑↓ commit · Enter: its diff · d: working tree · f: fetch in a tab · t: new tab there · ←: repositories · Esc",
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
            self.log_scroll = 0;
        }
        self.needs_log().map_or(Key::Stay, Key::Log)
    }

    fn move_commit(&mut self, to: isize) {
        let n = self.commits().len();
        if n > 0 {
            self.commit = (self.commit as isize + to).clamp(0, n as isize - 1) as usize;
        }
    }

    pub fn key(&mut self, key: &str, shift: bool, w: usize, h: usize) -> Key {
        if let Some(d) = self.diff.as_mut() {
            let layout = d.layout(w, self.look.pref, self.look.split_cols);
            let key = match key {
                "n" => "]",
                "p" => "[",
                k => k,
            };
            match d.key(key, shift, h, layout) {
                diffview::Key::Close => self.diff = None,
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
        let page = Self::page(h) as isize;
        let top = self.current().map(|r| r.top.clone());
        let k = match (self.focus, key, shift) {
            (Focus::Repos, "escape", _) | (Focus::Repos, "q", false) => Key::Close,
            (Focus::Log, "escape", _) | (Focus::Log, "left", _) | (Focus::Log, "h", false) => {
                self.focus = Focus::Repos;
                Key::Stay
            }
            (_, "tab", _) => {
                self.focus = if self.focus == Focus::Repos { Focus::Log } else { Focus::Repos };
                Key::Stay
            }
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

    fn keep_in_view(&mut self, h: usize) {
        let room = h.saturating_sub(LIST_TOP).max(1);
        if self.selected < self.repo_scroll {
            self.repo_scroll = self.selected;
        } else if self.selected >= self.repo_scroll + room {
            self.repo_scroll = self.selected + 1 - room;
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
        let inner = w.saturating_sub(4);
        let text = |rows: &mut [Vec<Cell>], x: usize, y: usize, t: &str, width: usize, fg, bold| {
            if let Some(row) = rows.get_mut(y) {
                put(row, x, &fit(t, width), fg, g.bg, bold);
            }
        };
        text(&mut rows, 2, 0, &self.head(), inner, g.strong, true);
        text(&mut rows, 2, 1, self.keys_line(), inner, g.dim, false);
        let note = self.waiting_diff.clone().or_else(|| self.note.clone());
        if let Some(n) = note {
            text(&mut rows, 2, 2, &n, inner, g.normal, false);
        }
        if self.repos.is_empty() {
            let t = "No repository: open a tab in one, or list folders in the git-repos setting.";
            text(&mut rows, 2, LIST_TOP, t, inner, g.dim, false);
            return rows;
        }
        let narrow = w < 72;
        let left = if narrow { w } else { (w * 2 / 5).clamp(30, 56) };
        let show_left = !narrow || self.focus == Focus::Repos;
        let show_right = !narrow || self.focus == Focus::Log;
        if show_left {
            let room = h.saturating_sub(LIST_TOP);
            for (i, r) in self.repos.iter().enumerate().skip(self.repo_scroll).take(room) {
                let y = LIST_TOP + i - self.repo_scroll;
                let sel = i == self.selected;
                let indent = if r.worktree_of.is_some() { "  " } else { "" };
                let line = format!("{indent}{}  {}", r.name, status_text(self.status.get(&r.top)));
                let fg = if sel {
                    g.strong
                } else if r.worktree_of.is_some() {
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
                let head = format!("{} · {}", r.name, short(&r.top));
                text(&mut rows, x, LIST_TOP, &head, width, g.dim, false);
            }
            let y0 = LIST_TOP + 1;
            match self.log() {
                None => text(&mut rows, x, y0, "reading the log…", width, g.dim, false),
                Some(Err(e)) => text(&mut rows, x, y0, &format!("log not read: {e}"), width, g.dim, false),
                Some(Ok(c)) if c.is_empty() => text(&mut rows, x, y0, "no commit yet", width, g.dim, false),
                Some(Ok(c)) => {
                    let room = h.saturating_sub(y0);
                    for (i, cm) in c.iter().enumerate().skip(self.log_scroll).take(room) {
                        let y = y0 + i - self.log_scroll;
                        let sel = self.focus == Focus::Log && i == self.commit;
                        if sel {
                            text(&mut rows, x.saturating_sub(1), y, "›", 1, g.normal, false);
                        }
                        let fg = if sel { g.strong } else { g.normal };
                        text(&mut rows, x + 1, y, &commit_line(cm), width.saturating_sub(1), fg, sel);
                    }
                }
            }
        }
        rows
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
        v.status.insert("/home/p/src/api".into(), Ok(st("main", true, 2, 0, 3, 1)));
        v.status.insert("/home/p/src/api-wt/task-7".into(), Ok(st("task-7", false, 0, 0, 0, 0)));
        v.status.insert("/home/p/src/notes".into(), Err("time limit".into()));
        v.status.insert("/home/p/src/web".into(), Ok(st("dev", true, 0, 4, 0, 0)));
        v.logs.insert(
            "/home/p/src/api".into(),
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

    #[test]
    fn the_repository_rows_name_branch_distance_and_counts() {
        let v = sample();
        assert_eq!(status_text(v.status.get(Path::new("/home/p/src/api"))), "main ↑2 · 3 changed · 1 untracked");
        assert_eq!(status_text(v.status.get(Path::new("/home/p/src/api-wt/task-7"))), "task-7 · clean");
        assert_eq!(status_text(v.status.get(Path::new("/home/p/src/notes"))), "not read: time limit");
        assert_eq!(status_text(v.status.get(Path::new("/home/p/src/web"))), "dev ↓4 · clean");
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
        assert!(v.keys_line().starts_with("↑↓ commit"));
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
        assert!(v.keys_line().contains("f: fetch in a tab"));
        assert_eq!(v.key("escape", false, 120, 30), Key::Stay);
        assert_eq!(v.focus, Focus::Repos);
        v.key("end", false, 120, 30);
        assert_eq!(v.selected, 3);
        assert_eq!(v.commit, 0);
        assert_eq!(v.key("enter", false, 120, 30), Key::Stay);
        assert_eq!(v.focus, Focus::Repos, "no log read yet: the focus stays on the repositories");
        assert_eq!(v.key("escape", false, 120, 30), Key::Close);
        assert!(v.keys_line().contains("f: fetch in a tab"));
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
}
