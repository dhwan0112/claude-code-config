use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use haetty_cc::gitview::{find_top, has_commit, run_git, run_git_input};

pub const LOG_COUNT: usize = 200;
pub const AT_ONCE: usize = 4;
const TIME: Duration = Duration::from_secs(3);
const WRITE: Duration = Duration::from_secs(10);
const COMMIT: Duration = Duration::from_secs(120);
const LOG_FORMAT: &str = "--format=%H%x1f%h%x1f%P%x1f%as%x1f%an%x1f%D%x1f%s%x1e";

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub top: PathBuf,
    pub name: String,
    pub worktree_of: Option<PathBuf>,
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
    let common = std::fs::canonicalize(&common).unwrap_or(common);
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
            found.push(Repo { name: name_of(&top), top, worktree_of });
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
    let args = [
        "status",
        "--porcelain=v2",
        "--branch",
        "-z",
        "--no-renames",
        "--untracked-files=normal",
        "--ignore-submodules=all",
    ];
    run_git(top, &args, Instant::now() + TIME).map(|o| parse_status(&o))
}

pub fn log(top: &Path) -> Result<Vec<Commit>, String> {
    let n = LOG_COUNT.to_string();
    let args = ["log", "-n", n.as_str(), "--no-show-signature", "--no-color", LOG_FORMAT];
    match run_git(top, &args, Instant::now() + TIME) {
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
    let args = ["status", "--porcelain=v2", "-z", "--untracked-files=all", "--no-renames", "--ignore-submodules=all"];
    run_git(top, &args, Instant::now() + TIME).map(|o| parse_changes(&o))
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

pub fn read_each<T: Send>(tops: &[PathBuf], read: impl Fn(&Path) -> T + Sync, done: impl Fn(&Path, T) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE.min(tops.len()) {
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
