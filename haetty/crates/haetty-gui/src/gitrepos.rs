use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use haetty_cc::gitargs;
use haetty_cc::gitview::{find_top, has_commit, run_git, run_git_input};

pub const AT_ONCE: usize = 4;
const TIME: Duration = Duration::from_secs(3);
const SLOW: Duration = Duration::from_secs(1);
const REFRESH: [&str; 3] = ["update-index", "-q", "--refresh"];
const WRITE: Duration = Duration::from_secs(10);
const COMMIT: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub branch: String,
    pub detached: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub changed: usize,
    pub unmerged: usize,
    pub untracked: usize,
    pub no_commit: bool,
}

impl Status {
    pub fn dirty(&self) -> bool {
        self.changed + self.unmerged + self.untracked > 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub short: String,
    pub parents: Vec<String>,
    pub date: String,
    pub author: String,
    pub refs: String,
    pub subject: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub index: char,
    pub worktree: char,
}

impl Change {
    pub fn unmerged(&self) -> bool {
        matches!((self.index, self.worktree), ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D'))
    }

    pub fn staged(&self) -> bool {
        !self.unmerged() && self.index != ' ' && self.index != '?'
    }

    pub fn not_staged(&self) -> bool {
        self.unmerged() || self.worktree != ' '
    }
}

pub type Key = (Option<String>, PathBuf);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub host: Option<String>,
    pub top: PathBuf,
    pub name: String,
    pub worktree_of: Option<PathBuf>,
}

impl Repo {
    pub fn key(&self) -> Key {
        (self.host.clone(), self.top.clone())
    }

    pub fn remote(host: &str, top: &str, worktree_of: Option<&str>) -> Repo {
        Repo {
            host: Some(host.to_string()),
            top: PathBuf::from(top),
            name: remote_name(top),
            worktree_of: worktree_of.map(PathBuf::from),
        }
    }
}

pub fn remote_name(top: &str) -> String {
    let trimmed = top.trim_end_matches(['/', '\\']);
    trimmed.rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).unwrap_or(trimmed).to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Tab,
    Task,
    Setting,
}

pub fn parse_status(out: &[u8]) -> Status {
    let mut s = Status::default();
    let mut oid = String::new();
    let mut fields = out.split(|&b| b == 0).filter(|e| !e.is_empty());
    while let Some(e) = fields.next() {
        let t = String::from_utf8_lossy(e);
        if let Some(h) = t.strip_prefix("# branch.head ") {
            if h == "(detached)" {
                s.detached = true;
            } else {
                s.branch = h.to_string();
            }
        } else if let Some(o) = t.strip_prefix("# branch.oid ") {
            oid = o.to_string();
        } else if let Some(u) = t.strip_prefix("# branch.upstream ") {
            s.upstream = Some(u.to_string());
        } else if let Some(ab) = t.strip_prefix("# branch.ab ") {
            for w in ab.split_whitespace() {
                if let Some(n) = w.strip_prefix('+') {
                    s.ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = w.strip_prefix('-') {
                    s.behind = n.parse().unwrap_or(0);
                }
            }
        } else if t.starts_with("1 ") {
            s.changed += 1;
        } else if t.starts_with("2 ") {
            s.changed += 1;
            fields.next();
        } else if t.starts_with("u ") {
            s.unmerged += 1;
        } else if t.starts_with("? ") {
            s.untracked += 1;
        }
    }
    s.no_commit = oid == "(initial)";
    if s.detached {
        s.branch = oid.get(..7).unwrap_or_default().to_string();
    }
    s
}

pub fn parse_log(out: &[u8]) -> Vec<Commit> {
    let text = String::from_utf8_lossy(out);
    text.split('\u{1e}')
        .map(|r| r.trim_start_matches(['\n', '\r']))
        .filter(|r| !r.is_empty())
        .filter_map(|r| {
            let f: Vec<&str> = r.splitn(7, '\u{1f}').collect();
            let [id, short, parents, date, author, refs, subject] = f.as_slice() else { return None };
            Some(Commit {
                id: id.to_string(),
                short: short.to_string(),
                parents: parents.split_whitespace().map(str::to_string).collect(),
                date: date.to_string(),
                author: author.to_string(),
                refs: refs.to_string(),
                subject: subject.trim_end().to_string(),
            })
        })
        .collect()
}

fn main_of(top: &Path, gitdir: &Path) -> Option<PathBuf> {
    if gitdir == top.join(".git") {
        return None;
    }
    let common = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
    let common = Path::new(common.trim());
    let common = if common.is_absolute() { common.to_path_buf() } else { gitdir.join(common) };
    let common = std::fs::canonicalize(&common).map_or(common, |c| haetty_cc::winpath::plain_path(&c));
    if common.file_name().is_some_and(|n| n == ".git") {
        common.parent().map(Path::to_path_buf)
    } else {
        None
    }
}

fn name_of(top: &Path) -> String {
    top.file_name().map_or_else(|| top.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(x, y)| x == y)
}

pub fn repos(folders: &[(PathBuf, Source)]) -> (Vec<Repo>, Vec<PathBuf>) {
    let mut found: Vec<Repo> = vec![];
    let mut not_repos = vec![];
    let add = |top: PathBuf, worktree_of: Option<PathBuf>, found: &mut Vec<Repo>| {
        if !found.iter().any(|r| same(&r.top, &top)) {
            found.push(Repo { host: None, name: name_of(&top), top, worktree_of });
        }
    };
    for (dir, from) in folders {
        match find_top(dir) {
            Some((top, gitdir)) => {
                let main = main_of(&top, &gitdir).filter(|m| m.is_dir() && !same(m, &top));
                if let Some(m) = &main {
                    add(m.clone(), None, &mut found);
                }
                add(top, main, &mut found);
            }
            None if *from == Source::Setting => not_repos.push(dir.clone()),
            None => {}
        }
    }
    let key = |r: &Repo| r.name.to_lowercase();
    let mut mains: Vec<Repo> = found.iter().filter(|r| r.worktree_of.is_none()).cloned().collect();
    mains.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.top.cmp(&b.top)));
    let mut out = vec![];
    for m in mains {
        let mut wts: Vec<Repo> =
            found.iter().filter(|r| r.worktree_of.as_deref().is_some_and(|w| same(w, &m.top))).cloned().collect();
        wts.sort_by(|a, b| key(a).cmp(&key(b)).then_with(|| a.top.cmp(&b.top)));
        out.push(m);
        out.extend(wts);
    }
    (out, not_repos)
}

pub fn status(top: &Path) -> Result<Status, String> {
    status_refreshing_after(top, SLOW)
}

fn status_refreshing_after(top: &Path, slow: Duration) -> Result<Status, String> {
    let start = Instant::now();
    let out = run_git(top, &gitargs::STATUS, start + TIME)?;
    if start.elapsed() >= slow {
        let _ = run_git(top, &REFRESH, Instant::now() + TIME);
    }
    Ok(parse_status(&out))
}

pub fn log(top: &Path) -> Result<Vec<Commit>, String> {
    let n = gitargs::LOG_COUNT.to_string();
    match run_git(top, &gitargs::log(n.as_str()), Instant::now() + TIME) {
        Ok(o) => Ok(parse_log(&o)),
        Err(e) if e.contains("does not have any commits") => Ok(vec![]),
        Err(e) => Err(e),
    }
}

pub fn parse_changes(out: &[u8]) -> Vec<Change> {
    let mut found = vec![];
    let mut fields = out.split(|&b| b == 0).filter(|e| !e.is_empty());
    let letter = |c: char| if c == '.' { ' ' } else { c };
    while let Some(e) = fields.next() {
        let t = String::from_utf8_lossy(e);
        let (kind, rest) = (t.get(..2).unwrap_or(""), t.get(2..).unwrap_or(""));
        let xy = |rest: &str| {
            let mut c = rest.chars();
            (letter(c.next().unwrap_or(' ')), letter(c.next().unwrap_or(' ')))
        };
        match kind {
            "1 " => {
                let (index, worktree) = xy(rest);
                if let Some(path) = rest.splitn(8, ' ').nth(7) {
                    found.push(Change { path: path.to_string(), index, worktree });
                }
            }
            "2 " => {
                let (index, worktree) = xy(rest);
                if let Some(path) = rest.splitn(9, ' ').nth(8) {
                    found.push(Change { path: path.to_string(), index, worktree });
                }
                fields.next();
            }
            "u " => {
                let (index, worktree) = xy(rest);
                if let Some(path) = rest.splitn(10, ' ').nth(9) {
                    found.push(Change { path: path.to_string(), index, worktree });
                }
            }
            "? " => found.push(Change { path: rest.to_string(), index: '?', worktree: '?' }),
            _ => {}
        }
    }
    found
}

pub fn changes(top: &Path) -> Result<Vec<Change>, String> {
    run_git(top, &gitargs::CHANGES, Instant::now() + TIME).map(|o| parse_changes(&o))
}

fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

pub fn stage_file(top: &Path, path: &str) -> Result<(), String> {
    let p = literal(path);
    run_git(top, &["add", "--", p.as_str()], Instant::now() + WRITE).map(|_| ())
}

pub fn unstage_file(top: &Path, path: &str) -> Result<(), String> {
    let p = literal(path);
    let deadline = Instant::now() + WRITE;
    let args: Vec<&str> = if has_commit(top, deadline)? {
        vec!["restore", "--staged", "--", p.as_str()]
    } else {
        vec!["rm", "--cached", "-q", "--", p.as_str()]
    };
    run_git(top, &args, deadline).map(|_| ())
}

pub fn stage_all(top: &Path) -> Result<(), String> {
    run_git(top, &["add", "-A"], Instant::now() + WRITE).map(|_| ())
}

pub fn unstage_all(top: &Path) -> Result<(), String> {
    let deadline = Instant::now() + WRITE;
    if has_commit(top, deadline)? {
        run_git(top, &["restore", "--staged", "--", "."], deadline).map(|_| ())
    } else {
        run_git(top, &["rm", "--cached", "-r", "-q", "--", "."], deadline).map(|_| ())
    }
}

pub fn head_message(top: &Path) -> Result<String, String> {
    let out = run_git(top, &["log", "-1", "--no-show-signature", "--format=%B"], Instant::now() + TIME)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

pub fn amend_message(subject: &str, old: &str) -> String {
    let body = old.split_once('\n').map_or("", |(_, rest)| rest).trim_end();
    if body.is_empty() {
        format!("{subject}\n")
    } else {
        format!("{subject}\n{body}\n")
    }
}

fn short_head(top: &Path) -> String {
    run_git(top, &["rev-parse", "--short", "HEAD"], Instant::now() + TIME)
        .map(|o| String::from_utf8_lossy(&o).trim().to_string())
        .unwrap_or_default()
}

pub fn commit(top: &Path, message: &str) -> Result<String, String> {
    run_git_input(top, &["commit", "-q", "-F", "-"], format!("{message}\n").into_bytes(), Instant::now() + COMMIT)?;
    Ok(short_head(top))
}

pub fn amend(top: &Path, subject: &str, unchanged: bool) -> Result<String, String> {
    let deadline = Instant::now() + COMMIT;
    if unchanged {
        run_git(top, &["commit", "-q", "--amend", "--no-edit"], deadline)?;
    } else {
        let old = head_message(top)?;
        let message = amend_message(subject, &old);
        run_git_input(top, &["commit", "-q", "--amend", "-F", "-"], message.into_bytes(), deadline)?;
    }
    Ok(short_head(top))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub current: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub gone: bool,
}

pub fn parse_branches(out: &[u8]) -> Vec<Branch> {
    let text = String::from_utf8_lossy(out);
    let mut found: Vec<Branch> = text
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(4, '\u{1f}').collect();
            let [head, name, upstream, track] = f.as_slice() else { return None };
            let (mut ahead, mut behind) = (0, 0);
            for part in track.split(',') {
                let part = part.trim();
                if let Some(n) = part.strip_prefix("ahead ") {
                    ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = part.strip_prefix("behind ") {
                    behind = n.parse().unwrap_or(0);
                }
            }
            Some(Branch {
                name: name.to_string(),
                current: head.trim() == "*",
                upstream: (!upstream.is_empty()).then(|| upstream.to_string()),
                ahead,
                behind,
                gone: track.trim() == "gone",
            })
        })
        .collect();
    found.sort_by(|a, b| b.current.cmp(&a.current).then_with(|| a.name.cmp(&b.name)));
    found
}

pub fn branches(top: &Path) -> Result<Vec<Branch>, String> {
    run_git(top, &gitargs::BRANCHES, Instant::now() + TIME).map(|o| parse_branches(&o))
}

pub fn check_name(top: &Path, name: &str) -> Result<(), String> {
    let bad = || format!("'{name}' is not a valid branch name");
    if name.is_empty() || name.starts_with('-') || name == "HEAD" {
        return Err(bad());
    }
    match run_git(top, &["check-ref-format", "--branch", name], Instant::now() + TIME) {
        Ok(o) if String::from_utf8_lossy(&o).trim() == name => Ok(()),
        Ok(_) => Err(bad()),
        Err(e) if e.starts_with("git check-ref-format failed") => Err(bad()),
        Err(e) => Err(e),
    }
}

pub fn switch_branch(top: &Path, name: &str) -> Result<(), String> {
    run_git(top, &["switch", name], Instant::now() + WRITE).map(|_| ())
}

pub fn create_branch(top: &Path, name: &str) -> Result<(), String> {
    check_name(top, name)?;
    run_git(top, &["switch", "-c", name], Instant::now() + WRITE).map(|_| ())
}

pub fn rename_branch(top: &Path, old: &str, new: &str) -> Result<(), String> {
    check_name(top, new)?;
    run_git(top, &["branch", "-m", old, new], Instant::now() + WRITE).map(|_| ())
}

pub fn delete_branch(top: &Path, name: &str) -> Result<(), String> {
    run_git(top, &["branch", "-d", name], Instant::now() + WRITE).map(|_| ())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub detached: Option<String>,
    pub locked: bool,
    pub prunable: bool,
    pub main: bool,
}

pub fn parse_worktrees(out: &[u8]) -> Vec<Worktree> {
    let text = String::from_utf8_lossy(out);
    let mut found: Vec<Worktree> = vec![];
    for block in text.split("\n\n") {
        let mut w = Worktree {
            path: PathBuf::new(),
            branch: None,
            detached: None,
            locked: false,
            prunable: false,
            main: false,
        };
        let mut head = String::new();
        for line in block.lines() {
            if let Some(p) = line.strip_prefix("worktree ") {
                w.path = PathBuf::from(p);
            } else if let Some(h) = line.strip_prefix("HEAD ") {
                head = h.to_string();
            } else if let Some(b) = line.strip_prefix("branch ") {
                w.branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).to_string());
            } else if line == "detached" {
                w.detached = Some(head.get(..7).unwrap_or_default().to_string());
            } else if line == "locked" || line.starts_with("locked ") {
                w.locked = true;
            } else if line == "prunable" || line.starts_with("prunable ") {
                w.prunable = true;
            }
        }
        if !w.path.as_os_str().is_empty() {
            w.main = found.is_empty();
            found.push(w);
        }
    }
    found
}

pub fn worktrees(top: &Path) -> Result<Vec<Worktree>, String> {
    run_git(top, &gitargs::WORKTREES, Instant::now() + TIME).map(|o| parse_worktrees(&o))
}

pub fn worktree_path(main: &Path, listed: &[PathBuf], name: &str) -> Result<PathBuf, String> {
    let parent = main.parent().ok_or("the main worktree has no parent folder")?;
    let folder = main.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let leaf = name.replace('/', "-");
    if leaf.is_empty() || leaf.starts_with('.') {
        return Err("not a usable folder name".into());
    }
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    for suffix in ["-wt", "-worktrees"] {
        let base = parent.join(format!("{folder}{suffix}"));
        let inside = listed.iter().any(|w| real(&base).starts_with(real(w)) || base.starts_with(w));
        if inside || (base.exists() && !base.is_dir()) {
            continue;
        }
        let target = base.join(&leaf);
        if target.exists() {
            return Err("that worktree folder exists already".into());
        }
        return Ok(target);
    }
    Err("no safe folder for a new worktree".into())
}

pub fn add_worktree(top: &Path, name: &str, path: &Path) -> Result<(), String> {
    check_name(top, name)?;
    let p = path.to_string_lossy();
    run_git(top, &["worktree", "add", "-q", "-b", name, p.as_ref()], Instant::now() + WRITE).map(|_| ())
}

pub fn remove_worktree(top: &Path, path: &Path) -> Result<(), String> {
    let p = path.to_string_lossy();
    run_git(top, &["worktree", "remove", p.as_ref()], Instant::now() + WRITE).map(|_| ())
}

pub fn read_each<T: Send>(tops: &[PathBuf], read: impl Fn(&Path) -> T + Sync, done: impl Fn(&Path, T) + Sync) {
    read_at(AT_ONCE, tops, read, done);
}

pub fn read_at<T: Send>(
    at_once: usize,
    tops: &[PathBuf],
    read: impl Fn(&Path) -> T + Sync,
    done: impl Fn(&Path, T) + Sync,
) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..at_once.min(tops.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(top) = tops.get(i) else { break };
                let r = read(top);
                done(top, r);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitview::tests::{repo, sh};

    fn stale(top: &Path) -> String {
        let out = run_git(top, &["diff-files", "--name-only"], Instant::now() + TIME).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn a_slow_status_refreshes_the_index_once_and_a_fast_one_writes_nothing() {
        let Some(r) = repo("gitrepos-refresh") else { return };
        std::fs::write(r.join("f.txt"), "one\n").unwrap();
        assert!(sh(&r, &["add", "--", "f.txt"]));
        assert!(sh(&r, &["commit", "-q", "-m", "base"]));
        let old = std::time::SystemTime::now() - Duration::from_secs(7200);
        std::fs::File::options().write(true).open(r.join("f.txt")).unwrap().set_modified(old).unwrap();
        assert_eq!(stale(&r), "f.txt\n");
        let fast = status_refreshing_after(&r, Duration::from_secs(3600)).unwrap();
        assert!(!fast.dirty());
        assert_eq!(stale(&r), "f.txt\n");
        let slow = status_refreshing_after(&r, Duration::ZERO).unwrap();
        assert!(!slow.dirty());
        assert_eq!(stale(&r), "");
        std::fs::write(r.join("f.txt"), "two\n").unwrap();
        let changed = status_refreshing_after(&r, Duration::ZERO).unwrap();
        assert_eq!(changed.changed, 1);
        assert_eq!(stale(&r), "f.txt\n");
    }
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    #[test]
    fn porcelain_v2_gives_the_branch_its_upstream_distance_and_the_counts() {
        let out =
            b"# branch.oid 0123456789abcdef\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 a b src/a.rs\0\
1 A. N... 000000 100644 100644 0 b new.rs\0\
2 R. N... 100644 100644 100644 a b R100 to.rs\0from.rs\0\
u UU N... 100644 100644 100644 100644 a b c both.rs\0\
? notes.txt\0? 1 weird.txt\0! ignored.log\0";
        let s = parse_status(out);
        assert_eq!(s.branch, "main");
        assert_eq!(s.upstream.as_deref(), Some("origin/main"));
        assert_eq!((s.ahead, s.behind), (2, 1));
        assert_eq!((s.changed, s.unmerged, s.untracked), (3, 1, 2));
        assert!(s.dirty() && !s.detached && !s.no_commit);
        let d = parse_status(b"# branch.oid fedcba9876543210\0# branch.head (detached)\0");
        assert!(d.detached && !d.dirty());
        assert_eq!(d.branch, "fedcba9");
        let e = parse_status(b"# branch.oid (initial)\0# branch.head main\0? a\0");
        assert!(e.no_commit && e.upstream.is_none());
        assert_eq!(e.untracked, 1);
    }

    #[test]
    fn porcelain_v2_gives_the_changes_list_with_both_letters_untracked_deleted_and_unmerged() {
        let out = b"# branch.oid 0123\0# branch.head main\0\
1 MM N... 100644 100644 100644 a b src/both.rs\0\
1 .D N... 100644 100644 000000 a b gone.txt\0\
1 D. N... 100644 000000 000000 a b staged gone.txt\0\
1 A. N... 000000 100644 100644 0 b new.rs\0\
u UU N... 100644 100644 100644 100644 a b c clash.rs\0\
u AA N... 100644 100644 100644 100644 a b c twice.rs\0\
? notes with space.txt\0! ignored.log\0";
        let c = parse_changes(out);
        let at = |p: &str| c.iter().find(|x| x.path == p).cloned().unwrap();
        assert_eq!(c.len(), 7);
        let both = at("src/both.rs");
        assert_eq!((both.index, both.worktree), ('M', 'M'));
        assert!(both.staged() && both.not_staged());
        let gone = at("gone.txt");
        assert_eq!((gone.index, gone.worktree), (' ', 'D'));
        assert!(!gone.staged() && gone.not_staged());
        let sgone = at("staged gone.txt");
        assert!(sgone.staged() && !sgone.not_staged());
        assert!(at("new.rs").staged());
        let un = at("notes with space.txt");
        assert_eq!((un.index, un.worktree), ('?', '?'));
        assert!(!un.staged() && un.not_staged());
        for p in ["clash.rs", "twice.rs"] {
            let u = at(p);
            assert!(u.unmerged() && !u.staged() && u.not_staged(), "{u:?}");
        }
        assert!(parse_changes(b"").is_empty());
    }

    #[test]
    fn the_log_format_splits_into_commits_with_parents_and_refs() {
        let out =
            "aaaa\u{1f}aa\u{1f}bbbb cccc\u{1f}2026-12-20\u{1f}Kim\u{1f}HEAD -> main, origin/main\u{1f}Merge x\u{1e}\n\
bbbb\u{1f}bb\u{1f}\u{1f}2026-12-19\u{1f}Kim\u{1f}\u{1f}first: with \u{1f} kept\u{1e}\n";
        let c = parse_log(out.as_bytes());
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].parents, ["bbbb", "cccc"]);
        assert_eq!(c[0].refs, "HEAD -> main, origin/main");
        assert_eq!(c[0].subject, "Merge x");
        assert!(c[1].parents.is_empty() && c[1].refs.is_empty());
        assert_eq!(c[1].subject, "first: with \u{1f} kept");
        assert!(parse_log(b"").is_empty());
    }

    #[test]
    fn real_repositories_their_worktree_and_a_folder_that_is_not_one() {
        let Some(a) = repo("gr-alpha") else { return };
        let Some(b) = repo("gr-beta") else { return };
        std::fs::write(a.join("one.txt"), "1\n").unwrap();
        assert!(sh(&a, &["add", "."]) && sh(&a, &["commit", "-qm", "one"]));
        std::fs::write(a.join("one.txt"), "1\n2\n").unwrap();
        std::fs::write(a.join("new.txt"), "n\n").unwrap();
        let wt = a.parent().unwrap().join("alpha-wt");
        assert!(sh(&a, &["worktree", "add", "-q", "-b", "side", wt.to_str().unwrap()]));
        let plain = a.parent().unwrap().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let folders = vec![
            (wt.join("sub-not-made"), Source::Tab),
            (b.clone(), Source::Setting),
            (plain.clone(), Source::Setting),
            (plain.clone(), Source::Tab),
            (a.clone(), Source::Task),
        ];
        let (list, not) = repos(&folders);
        let names: Vec<(&str, bool)> = list.iter().map(|r| (r.name.as_str(), r.worktree_of.is_some())).collect();
        assert_eq!(list.len(), 3, "{list:?}");
        assert_eq!(list[0].top, a);
        assert_eq!(names[1], ("alpha-wt", true), "{names:?}");
        assert_eq!(list[2].top, b);
        assert_eq!(not, [plain]);
        let sa = status(&a).unwrap();
        assert_eq!((sa.branch.as_str(), sa.changed, sa.untracked, sa.upstream.clone()), ("main", 1, 1, None));
        let sw = status(&list[1].top).unwrap();
        assert_eq!((sw.branch.as_str(), sw.dirty()), ("side", false));
        let sb = status(&b).unwrap();
        assert!(sb.no_commit, "{sb:?}");
        assert_eq!(log(&b).unwrap(), vec![]);
        let la = log(&a).unwrap();
        assert_eq!(la.len(), 1);
        assert_eq!(la[0].subject, "one");
        assert!(la[0].refs.contains("main") && la[0].parents.is_empty(), "{:?}", la[0]);
    }

    fn committed(name: &str) -> Option<PathBuf> {
        let a = repo(name)?;
        std::fs::write(a.join("one.txt"), "1\n").unwrap();
        (sh(&a, &["add", "."]) && sh(&a, &["commit", "-qm", "one"])).then_some(a)
    }

    fn names(b: &[Branch]) -> Vec<&str> {
        b.iter().map(|x| x.name.as_str()).collect()
    }

    #[test]
    fn branch_lines_put_the_current_first_and_read_ahead_behind_gone_and_no_upstream() {
        let out = " \u{1f}zeta\u{1f}\u{1f}\n \u{1f}alpha\u{1f}origin/alpha\u{1f}ahead 2, behind 3\n\
*\u{1f}main\u{1f}origin/main\u{1f}\n \u{1f}beta\u{1f}origin/beta\u{1f}gone\n \u{1f}gamma\u{1f}origin/gamma\u{1f}behind 4\n \u{1f}delta\u{1f}origin/delta\u{1f}ahead 1\n";
        let b = parse_branches(out.as_bytes());
        assert_eq!(names(&b), ["main", "alpha", "beta", "delta", "gamma", "zeta"]);
        assert!(b[0].current && b.iter().filter(|x| x.current).count() == 1);
        assert_eq!((b[0].upstream.as_deref(), b[0].ahead, b[0].behind, b[0].gone), (Some("origin/main"), 0, 0, false));
        assert_eq!((b[1].ahead, b[1].behind, b[1].gone), (2, 3, false));
        assert!(b[2].gone && b[2].upstream.as_deref() == Some("origin/beta"));
        assert_eq!((b[3].ahead, b[3].behind), (1, 0));
        assert_eq!((b[4].ahead, b[4].behind), (0, 4));
        assert_eq!((b[5].upstream.clone(), b[5].ahead, b[5].behind, b[5].gone), (None, 0, 0, false));
        assert!(parse_branches(b"").is_empty());
    }

    #[test]
    fn worktree_blocks_give_main_first_branch_detached_locked_prunable_and_bare() {
        let out = "worktree /w/main\nHEAD 0123456789abcdef\nbranch refs/heads/main\n\n\
worktree /w/main-wt/feat\nHEAD aaaaaaaabbbbbbbb\nbranch refs/heads/feat/x\nlocked\n\n\
worktree /w/main-wt/det\nHEAD fedcba9876543210\ndetached\nlocked being moved\n\n\
worktree /w/gone\nHEAD 1111111122222222\nbranch refs/heads/gone\nprunable gitdir file points to non-existent location\n";
        let w = parse_worktrees(out.as_bytes());
        assert_eq!(w.len(), 4);
        assert!(w[0].main && !w[1].main && !w[2].main && !w[3].main);
        assert_eq!((w[0].path.as_path(), w[0].branch.as_deref()), (Path::new("/w/main"), Some("main")));
        assert_eq!(w[1].branch.as_deref(), Some("feat/x"));
        assert!(w[1].locked && !w[1].prunable && w[1].detached.is_none());
        assert_eq!((w[2].branch.clone(), w[2].detached.as_deref(), w[2].locked), (None, Some("fedcba9"), true));
        assert!(w[3].prunable && !w[3].locked);
        let bare = parse_worktrees(b"worktree /w/bare.git\nbare\n\nworktree /w/other\nHEAD 0123456789\ndetached\n");
        assert_eq!(bare.len(), 2);
        assert!(bare[0].main && bare[0].branch.is_none() && bare[0].detached.is_none());
        assert_eq!(bare[1].detached.as_deref(), Some("0123456"));
        assert!(parse_worktrees(b"").is_empty());
    }

    #[test]
    fn the_worktree_folder_is_beside_the_main_one_and_falls_back_when_the_base_is_unsafe() {
        let Some(root) = repo("gr-path") else { return };
        let main = root.join("app");
        std::fs::create_dir_all(&main).unwrap();
        let listed = vec![main.clone()];
        assert_eq!(worktree_path(&main, &listed, "feat").unwrap(), root.join("app-wt").join("feat"));
        assert_eq!(worktree_path(&main, &listed, "fix/bug-1").unwrap(), root.join("app-wt").join("fix-bug-1"));

        let clash = root.join("app-wt");
        let both = vec![main.clone(), clash.clone()];
        assert_eq!(worktree_path(&main, &both, "feat").unwrap(), root.join("app-worktrees").join("feat"));

        let sibling = vec![main.clone(), clash.join("one")];
        std::fs::create_dir_all(clash.join("one")).unwrap();
        assert_eq!(worktree_path(&main, &sibling, "two").unwrap(), clash.join("two"));
        std::fs::remove_dir_all(&clash).unwrap();

        std::fs::write(&clash, "file").unwrap();
        assert_eq!(worktree_path(&main, &listed, "feat").unwrap(), root.join("app-worktrees").join("feat"));
        std::fs::write(root.join("app-worktrees"), "file").unwrap();
        assert!(worktree_path(&main, &listed, "feat").is_err());
        std::fs::remove_file(&clash).unwrap();
        std::fs::remove_file(root.join("app-worktrees")).unwrap();

        std::fs::create_dir_all(clash.join("taken")).unwrap();
        let e = worktree_path(&main, &listed, "taken").unwrap_err();
        assert!(e.contains("exists"), "{e}");
        assert_eq!(worktree_path(&main, &listed, "free").unwrap(), clash.join("free"));
        assert!(worktree_path(&main, &listed, "..").is_err());
        assert!(worktree_path(&main, &listed, "").is_err());
        assert!(worktree_path(Path::new("/"), &[], "x").is_err());
    }

    #[test]
    fn a_new_worktree_is_never_placed_inside_another_worktree() {
        let Some(root) = repo("gr-nested") else { return };
        let main = root.join("sub").join("app");
        std::fs::create_dir_all(&main).unwrap();
        let wt = root.join("sub").join("app-wt");
        std::fs::create_dir_all(wt.join("deep")).unwrap();
        let listed = vec![main.clone(), wt.join("deep")];
        let p = worktree_path(&main, &listed, "n").unwrap();
        assert_eq!(p, wt.join("n"));
        for w in &listed {
            assert!(!p.starts_with(w), "{p:?} in {w:?}");
        }
        let around = vec![main.clone(), root.join("sub")];
        assert!(worktree_path(&main, &around, "n").is_err());
        let above = vec![main.clone(), wt.clone()];
        let q = worktree_path(&main, &above, "n").unwrap();
        assert_eq!(q, root.join("sub").join("app-worktrees").join("n"));
        assert!(!q.starts_with(&wt));
    }

    #[test]
    fn a_branch_name_is_refused_with_a_message_when_git_empty_head_or_a_dash_says_no() {
        let Some(a) = committed("gr-names") else { return };
        for bad in ["", "HEAD", "-x", "--force", "a b", "a..b", "x.lock", "a~1", "/x", "x/", "@{-1}", "a:b"] {
            let e = check_name(&a, bad).unwrap_err();
            assert!(e.contains("not a valid branch name"), "{bad:?}: {e}");
        }
        for good in ["feat", "fix/bug-1", "v1.2", "ünï"] {
            assert_eq!(check_name(&a, good), Ok(()), "{good}");
        }
        assert!(create_branch(&a, "a b").is_err());
        assert!(add_worktree(&a, "-x", &a.join("nowhere")).is_err());
        assert!(!a.join("nowhere").exists());
        assert!(rename_branch(&a, "main", "a..b").is_err());
        assert_eq!(names(&branches(&a).unwrap()), ["main"]);
    }

    #[test]
    fn a_branch_is_created_switched_to_renamed_and_deleted_when_merged() {
        let Some(a) = committed("gr-branches") else { return };
        let b = branches(&a).unwrap();
        assert_eq!((names(&b), b[0].current), (vec!["main"], true));
        create_branch(&a, "feat/x").unwrap();
        let b = branches(&a).unwrap();
        assert_eq!(names(&b), ["feat/x", "main"]);
        assert!(b[0].current && !b[1].current);
        assert!(create_branch(&a, "feat/x").unwrap_err().contains("feat/x"));
        switch_branch(&a, "main").unwrap();
        assert!(branches(&a).unwrap()[0].name == "main");
        assert!(switch_branch(&a, "nope").is_err());
        rename_branch(&a, "feat/x", "feat/y").unwrap();
        assert_eq!(names(&branches(&a).unwrap()), ["main", "feat/y"]);
        let e = rename_branch(&a, "feat/y", "main").unwrap_err();
        assert!(e.contains("main"), "{e}");
        delete_branch(&a, "feat/y").unwrap();
        assert_eq!(names(&branches(&a).unwrap()), ["main"]);
        assert!(delete_branch(&a, "main").is_err());
    }

    #[test]
    fn an_unmerged_branch_is_not_deleted_and_git_says_why() {
        let Some(a) = committed("gr-unmerged") else { return };
        create_branch(&a, "work").unwrap();
        std::fs::write(a.join("two.txt"), "2\n").unwrap();
        assert!(sh(&a, &["add", "."]) && sh(&a, &["commit", "-qm", "two"]));
        switch_branch(&a, "main").unwrap();
        let e = delete_branch(&a, "work").unwrap_err();
        assert!(e.contains("not fully merged"), "{e}");
        assert!(!e.contains('\n'), "{e}");
        assert_eq!(names(&branches(&a).unwrap()), ["main", "work"]);
    }

    #[test]
    fn a_switch_that_would_overwrite_local_changes_is_refused_and_the_file_stays() {
        let Some(a) = committed("gr-conflict") else { return };
        create_branch(&a, "other").unwrap();
        std::fs::write(a.join("one.txt"), "other\n").unwrap();
        assert!(sh(&a, &["commit", "-qam", "other"]));
        switch_branch(&a, "main").unwrap();
        std::fs::write(a.join("one.txt"), "mine\n").unwrap();
        let e = switch_branch(&a, "other").unwrap_err();
        assert!(e.starts_with("git switch"), "{e}");
        assert!(e.contains("overwritten") || e.contains("local changes"), "{e}");
        assert_eq!(std::fs::read_to_string(a.join("one.txt")).unwrap(), "mine\n");
        assert_eq!(branches(&a).unwrap()[0].name, "main");
    }

    #[test]
    fn a_worktree_is_added_at_the_computed_path_listed_and_removed() {
        let Some(a) = committed("gr-wtops") else { return };
        let list = worktrees(&a).unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].main && list[0].branch.as_deref() == Some("main"));
        let paths: Vec<PathBuf> = list.iter().map(|w| w.path.clone()).collect();
        let want = a.parent().unwrap().join("repo-wt").join("fix-1");
        let p = worktree_path(&a, &paths, "fix/1").unwrap();
        assert_eq!(p, want);
        add_worktree(&a, "fix/1", &p).unwrap();
        assert!(p.join("one.txt").is_file());
        let list = worktrees(&a).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].main && !list[1].main);
        assert_eq!(list[1].branch.as_deref(), Some("fix/1"));
        assert!(same(&list[1].path, &p));
        assert!(worktree_path(&a, &list.iter().map(|w| w.path.clone()).collect::<Vec<_>>(), "fix/1").is_err());
        assert!(add_worktree(&a, "fix/1", &p).is_err());
        remove_worktree(&a, &p).unwrap();
        assert!(!p.exists());
        assert_eq!(worktrees(&a).unwrap().len(), 1);
        assert!(names(&branches(&a).unwrap()).contains(&"fix/1"));
    }

    #[test]
    fn a_dirty_worktree_is_not_removed_and_its_change_stays() {
        let Some(a) = committed("gr-wtdirty") else { return };
        let p = a.parent().unwrap().join("repo-wt").join("d");
        add_worktree(&a, "d", &p).unwrap();
        std::fs::write(p.join("one.txt"), "edited\n").unwrap();
        std::fs::write(p.join("loose.txt"), "loose\n").unwrap();
        let e = remove_worktree(&a, &p).unwrap_err();
        assert!(e.starts_with("git worktree"), "{e}");
        assert!(e.contains("untracked") || e.contains("modified") || e.contains("--force"), "{e}");
        assert_eq!(std::fs::read_to_string(p.join("one.txt")).unwrap(), "edited\n");
        assert_eq!(std::fs::read_to_string(p.join("loose.txt")).unwrap(), "loose\n");
        assert_eq!(worktrees(&a).unwrap().len(), 2);
    }

    #[test]
    fn reads_run_at_most_four_at_a_time_and_each_answers_once() {
        let tops: Vec<PathBuf> = (0..11).map(|i| PathBuf::from(format!("/r{i}"))).collect();
        let now = AtomicUsize::new(0);
        let most = AtomicUsize::new(0);
        let seen = Mutex::new(vec![]);
        read_each(
            &tops,
            |t| {
                let n = now.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(n, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                now.fetch_sub(1, Ordering::SeqCst);
                t.to_path_buf()
            },
            |t, r| {
                assert_eq!(t, r);
                seen.lock().unwrap().push(r);
            },
        );
        let mut seen = seen.into_inner().unwrap();
        seen.sort();
        let mut want = tops.clone();
        want.sort();
        assert_eq!(seen, want);
        assert!(most.load(Ordering::SeqCst) <= AT_ONCE, "{}", most.load(Ordering::SeqCst));
    }

    fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() && !name.starts_with("target") && !name.starts_with('.') {
                sources(&p, out);
            } else if name.ends_with(".rs") {
                out.push(p);
            }
        }
    }

    #[test]
    fn no_code_asks_git_gh_or_glab_for_a_credential() {
        let needles = [
            concat!("auth", " token"),
            concat!("show", "-token"),
            concat!("credential", " fill"),
            concat!("GH", "_TOKEN"),
            concat!("GITLAB", "_TOKEN"),
            concat!("GH_ENTERPRISE", "_TOKEN"),
            concat!("credential", ".helper"),
            concat!(".git", "-credentials"),
            concat!("hosts", ".yml"),
        ];
        let allowed = [("edit.rs", concat!(".git", "-credentials"))];
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = vec![];
        sources(&crates, &mut files);
        assert!(files.len() > 50, "{}", files.len());
        let mut hits = vec![];
        for f in &files {
            let text = std::fs::read_to_string(f).unwrap_or_default();
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            for n in needles {
                if text.contains(n) && !allowed.iter().any(|(a, b)| name == *a && *b == n) {
                    hits.push(format!("{}: {n}", f.display()));
                }
            }
        }
        assert!(hits.is_empty(), "credential calls or files in code: {hits:?}");
    }
}
