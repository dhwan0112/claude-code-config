use std::collections::HashMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use haetty_cc::gitargs;
use haetty_cc::gitview::{self, run_git, Limits};
use haetty_proto::query::{load_tasks, Answer, GitOp, GitReply, RepoRef};
use haetty_proto::wire::Secret;

use crate::queries::Job;

pub const GATED: [&str; 4] = ["status", "log", "for-each-ref", "worktree"];
#[cfg(test)]
pub const VIA_VIEW: [&str; 4] = ["status", "rev-parse", "diff-tree", "cat-file"];
pub const MAX_REPOS: usize = 200;
pub const LISTED_FOR: Duration = Duration::from_secs(5);
pub const EXPAND_BUDGET: Duration = Duration::from_secs(3);
pub const FOLDERS_FOR: Duration = Duration::from_secs(2);
const CONFIG_CAP: u64 = 64 << 10;
const MAX_DIR: usize = 4096;
const TIME: Duration = Duration::from_secs(3);
const GUARD: [&str; 2] = ["-c", "core.fsmonitor=false"];
const NOT_LISTED: &str = "not a listed repository";
const OUT_OF_TIME: &str = "time limit";
const NEEDS_CONTROL: &str = "needs the control role";
const KEYS: [&str; 2] = ["git-repos", "mcp-task-repos"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub tops: Vec<PathBuf>,
    pub worktree_of: HashMap<PathBuf, PathBuf>,
    pub cut: bool,
}

#[derive(Clone, Copy)]
struct Waits {
    list: Duration,
    git: Duration,
}

const WAITS: Waits = Waits { list: EXPAND_BUDGET, git: TIME };

pub fn config_list(text: &str, key: &str) -> Vec<String> {
    let mut found = vec![];
    for (_, kv) in haetty_core::theme::lines(text) {
        let Ok((k, v)) = kv else { continue };
        if k == key {
            found = v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect();
        }
    }
    found
}

fn read_capped(path: &Path) -> String {
    let Ok(f) = std::fs::File::open(path) else { return String::new() };
    let mut b = vec![];
    let _ = f.take(CONFIG_CAP).read_to_end(&mut b);
    String::from_utf8_lossy(&b).into_owned()
}

fn plain(p: PathBuf) -> PathBuf {
    if cfg!(windows) {
        let s = p.to_string_lossy().into_owned();
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            if !rest.starts_with("UNC\\") {
                return PathBuf::from(rest);
            }
        }
    }
    p
}

fn locate(folder: &str) -> Option<(PathBuf, PathBuf)> {
    let p = Path::new(folder);
    if folder.len() > MAX_DIR || !p.is_absolute() {
        return None;
    }
    let canon = plain(std::fs::canonicalize(p).ok()?);
    let (top, _) = gitview::find_top(&canon)?;
    let top = plain(top);
    canon.to_str()?;
    top.to_str()?;
    Some((canon, top))
}

fn top_of(folder: &str) -> Option<PathBuf> {
    locate(folder).map(|(_, top)| top)
}

fn exact_top(path: &str) -> Option<PathBuf> {
    locate(path).filter(|(canon, top)| canon == top).map(|(_, top)| top)
}

fn base(state_dir: &Path, config_dir: &Path, session_folders: &[String]) -> Listed {
    let text = read_capped(&config_dir.join("config"));
    let mut seeds: Vec<String> = KEYS.iter().flat_map(|k| config_list(&text, k)).collect();
    for t in load_tasks(&state_dir.join("tasks")) {
        seeds.extend([t.repo, t.worktree].into_iter().filter(|s| !s.is_empty()));
    }
    seeds.extend(session_folders.iter().filter(|s| !s.is_empty()).cloned());
    let mut out = Listed::default();
    for s in seeds {
        if out.tops.len() >= MAX_REPOS {
            break;
        }
        if let Some(t) = top_of(&s) {
            if !out.tops.contains(&t) {
                out.tops.push(t);
            }
        }
    }
    out
}

type Paths = (Instant, Option<Vec<Option<String>>>);

#[derive(Default)]
pub struct Cache {
    worktrees: Mutex<HashMap<PathBuf, Paths>>,
    runs: AtomicUsize,
}

impl Cache {
    #[cfg(test)]
    fn runs(&self) -> usize {
        self.runs.load(Ordering::Relaxed)
    }

    fn worktree_paths(&self, top: &Path, wait: Duration) -> Result<Vec<Option<String>>, String> {
        let now = Instant::now();
        let fresh = {
            let g = self.worktrees.lock().unwrap_or_else(|p| p.into_inner());
            g.get(top).filter(|(at, _)| now.duration_since(*at) < LISTED_FOR).map(|(_, v)| v.clone())
        };
        if let Some(v) = fresh {
            return v.ok_or_else(|| OUT_OF_TIME.into());
        }
        self.runs.fetch_add(1, Ordering::Relaxed);
        let (at, found) = match run_for(top, &gitargs::WORKTREES, wait) {
            Ok(out) => {
                let paths = out.split(|&b| b == b'\n').filter_map(|l| l.strip_prefix(b"worktree "));
                (now, Some(paths.map(|p| std::str::from_utf8(p).ok().map(str::to_string)).collect()))
            }
            Err(e) if e == OUT_OF_TIME => (Instant::now(), None),
            Err(e) => return Err(e),
        };
        let mut g = self.worktrees.lock().unwrap_or_else(|p| p.into_inner());
        g.retain(|_, (at, _)| now.duration_since(*at) < LISTED_FOR);
        if g.len() < MAX_REPOS {
            g.insert(top.to_path_buf(), (at, found.clone()));
        }
        found.ok_or_else(|| OUT_OF_TIME.into())
    }
}

#[derive(Default)]
pub struct Folders {
    at: Option<Instant>,
    list: Vec<String>,
}

impl Folders {
    pub fn get(&mut self, now: Instant, ttl: Duration, fill: impl FnOnce() -> Vec<String>) -> Vec<String> {
        if self.at.is_none_or(|t| now.duration_since(t) >= ttl) {
            self.list = fill();
            self.at = Some(now);
        }
        self.list.clone()
    }
}

fn expand(cache: &Cache, mut l: Listed, waits: Waits) -> Listed {
    let until = Instant::now() + waits.list;
    for seed in l.tops.clone() {
        if Instant::now() >= until {
            l.cut = true;
            break;
        }
        let paths = match cache.worktree_paths(&seed, waits.git) {
            Ok(paths) => paths,
            Err(e) => {
                l.cut |= e == OUT_OF_TIME;
                continue;
            }
        };
        let main = paths.first().and_then(|m| m.as_deref()).and_then(exact_top);
        for w in paths.iter().filter_map(|p| p.as_deref()).filter_map(exact_top) {
            if !l.tops.contains(&w) {
                l.tops.push(w.clone());
            }
            if let Some(m) = main.as_ref().filter(|m| **m != w) {
                l.worktree_of.insert(w, m.clone());
            }
        }
    }
    l.tops.truncate(MAX_REPOS);
    l
}

pub fn listed(cache: &Cache, state_dir: &Path, config_dir: &Path, session_folders: &[String]) -> Listed {
    expand(cache, base(state_dir, config_dir, session_folders), WAITS)
}

pub fn resolve(dir: &str, listed: &Listed) -> Result<PathBuf, &'static str> {
    let p = Path::new(dir);
    if dir.len() > MAX_DIR || !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(NOT_LISTED);
    }
    let canon = std::fs::canonicalize(p).map_err(|_| NOT_LISTED)?;
    let (top, _) = gitview::find_top(&canon).ok_or(NOT_LISTED)?;
    let top = plain(top);
    if top.to_str().is_none() {
        return Err(NOT_LISTED);
    }
    if listed.tops.contains(&top) {
        Ok(top)
    } else {
        Err(NOT_LISTED)
    }
}

fn guarded<'a>(args: &[&'a str]) -> Vec<&'a str> {
    GUARD.into_iter().chain(args.iter().copied()).collect()
}

fn run(top: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    run_for(top, args, TIME)
}

fn run_for(top: &Path, args: &[&str], wait: Duration) -> Result<Vec<u8>, String> {
    if !args.first().is_some_and(|a| GATED.contains(a)) {
        return Err("not a read".into());
    }
    let full = guarded(args);
    run_git(top, &full, Instant::now() + wait)
}

fn text(top: &Path, args: &[&str]) -> Result<GitReply, String> {
    run(top, args).map(|b| GitReply::Text(Secret(b)))
}

fn reply(dir: &str, op: &GitOp, result: Result<GitReply, String>) -> Answer {
    Answer::Git { dir: dir.to_string(), op: op.clone(), result }
}

fn refused(job: &Job, why: &str) -> Answer {
    Answer::Refused { query: job.query.clone(), why: why.into() }
}

fn repos(l: &Listed) -> Vec<RepoRef> {
    l.tops
        .iter()
        .take(MAX_REPOS)
        .filter_map(|t| {
            Some(RepoRef {
                top: t.to_str()?.to_string(),
                worktree_of: l.worktree_of.get(t).and_then(|m| m.to_str()).map(str::to_string),
            })
        })
        .collect()
}

fn read(top: &Path, op: &GitOp) -> Result<GitReply, String> {
    let dir = top.to_str().ok_or(NOT_LISTED)?;
    let limits = Limits::default();
    match op {
        GitOp::Status => text(top, &gitargs::STATUS),
        GitOp::Log => {
            let n = gitargs::LOG_COUNT.to_string();
            match text(top, &gitargs::log(&n)) {
                Err(e) if e.contains("does not have any commits") => Ok(GitReply::Text(Secret(vec![]))),
                other => other,
            }
        }
        GitOp::Changes => text(top, &gitargs::CHANGES),
        GitOp::Branches => text(top, &gitargs::BRANCHES),
        GitOp::Worktrees => text(top, &gitargs::WORKTREES),
        GitOp::Tree => gitview::tree(dir, &limits).map(|c| GitReply::Files(Box::new(c))),
        GitOp::Commit { rev, parent } => {
            gitview::commit(dir, rev, parent.as_deref(), &limits).map(|c| GitReply::Files(Box::new(c)))
        }
        GitOp::Repos => Err("no folder".into()),
    }
}

pub fn answer(cache: &Cache, state_dir: &Path, config_dir: &Path, job: &Job, dir: &str, op: &GitOp) -> Answer {
    if !job.commands {
        return refused(job, NEEDS_CONTROL);
    }
    if *op == GitOp::Repos {
        let l = listed(cache, state_dir, config_dir, &job.folders);
        return reply(dir, op, Ok(GitReply::Repos(repos(&l))));
    }
    match find(cache, base(state_dir, config_dir, &job.folders), dir, WAITS) {
        Ok(t) => reply(dir, op, read(&t, op)),
        Err(OUT_OF_TIME) => reply(dir, op, Err(OUT_OF_TIME.into())),
        Err(why) => refused(job, why),
    }
}

fn find(cache: &Cache, quick: Listed, dir: &str, waits: Waits) -> Result<PathBuf, &'static str> {
    resolve(dir, &quick).or_else(|_| {
        let all = expand(cache, quick, waits);
        resolve(dir, &all).map_err(|why| if all.cut { OUT_OF_TIME } else { why })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::query::{format_task, Query, Task};
    use std::process::{Command, Stdio};

    const PATIENT: Duration = Duration::from_secs(60);

    fn answer(cache: &Cache, state_dir: &Path, config_dir: &Path, job: &Job, dir: &str, op: &GitOp) -> Answer {
        let end = Instant::now() + PATIENT;
        loop {
            match super::answer(cache, state_dir, config_dir, job, dir, op) {
                Answer::Git { result: Err(e), .. } if e == "time limit" && Instant::now() < end => {}
                other => return other,
            }
        }
    }

    fn sh(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn repo(base: &Path, name: &str) -> Option<PathBuf> {
        let r = base.join(name);
        std::fs::create_dir_all(&r).ok()?;
        let r = std::fs::canonicalize(&r).ok().map(plain)?;
        let ok = sh(&r, &["init", "-q", "-b", "main"])
            && std::fs::write(r.join("a.txt"), "one\n").is_ok()
            && sh(&r, &["add", "."])
            && sh(&r, &["commit", "-qm", "first"]);
        ok.then_some(r)
    }

    fn job(commands: bool, folders: Vec<String>) -> Job {
        let (reply, _rx) = crossbeam_channel::unbounded();
        Job {
            req: 1,
            query: Query::GetGit { dir: String::new(), op: GitOp::Status },
            session: None,
            visible: None,
            commands,
            folders,
            reply,
        }
    }

    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    fn ok(a: Answer) -> GitReply {
        match a {
            Answer::Git { result: Ok(r), .. } => r,
            other => panic!("{other:?}"),
        }
    }

    fn put_config(dir: &Path, text: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("config"), text).unwrap();
    }

    fn link_dir(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            let out =
                std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output().unwrap();
            assert!(out.status.success(), "mklink /J: {out:?}");
        }
    }

    fn unlink_dir(link: &Path) {
        #[cfg(unix)]
        let _ = std::fs::remove_file(link);
        #[cfg(windows)]
        let _ = std::fs::remove_dir(link);
    }

    #[test]
    fn a_list_key_takes_its_last_line_trimmed_without_empties_and_ignores_other_keys() {
        let t = "git-repos = /a, /b\nmcp-task-repos = /m\ngit-repos =  /c ,, /d ,\nfont = /x, /y\n";
        assert_eq!(config_list(t, "git-repos"), ["/c", "/d"]);
        assert_eq!(config_list(t, "mcp-task-repos"), ["/m"]);
        assert!(config_list(t, "nothing").is_empty());
        assert!(config_list("", "git-repos").is_empty());
    }

    #[test]
    fn a_list_value_is_read_as_the_window_reads_it_with_one_pair_of_quotes_and_comments_dropped() {
        assert_eq!(config_list("git-repos = \"/a, /b\"\n", "git-repos"), ["/a", "/b"]);
        assert_eq!(config_list("git-repos=\"/a\",\"/b\"\n", "git-repos"), ["/a\"", "\"/b"]);
        assert_eq!(config_list("# git-repos = /x\ngit-repos = /y\n", "git-repos"), ["/y"]);
        assert_eq!(config_list("git-repos = \"/a\nmcp-task-repos = /m\n", "git-repos"), ["\"/a"]);
    }

    #[test]
    fn four_read_subcommands_are_gated_the_two_views_run_three_more_and_every_git_is_guarded_against_fsmonitor() {
        let n = gitargs::LOG_COUNT.to_string();
        let lists: Vec<Vec<&str>> = vec![
            guarded(&gitargs::STATUS),
            guarded(&gitargs::log(&n)),
            guarded(&gitargs::CHANGES),
            guarded(&gitargs::BRANCHES),
            guarded(&gitargs::WORKTREES),
        ];
        for l in &lists {
            assert_eq!(l[..2], ["-c", "core.fsmonitor=false"], "{l:?}");
            assert!(GATED.contains(&l[2]), "{l:?}");
            assert_eq!(l.iter().filter(|a| **a == "-c").count(), 1, "{l:?}");
            for bad in ["fetch", "pull", "push", "clone", "remote", "--upload-pack", "--exec"] {
                assert!(!l.contains(&bad), "{l:?}");
            }
        }
        assert_eq!(GATED, ["status", "log", "for-each-ref", "worktree"]);
        assert_eq!(VIA_VIEW, ["status", "rev-parse", "diff-tree", "cat-file"]);
        for w in ["fetch", "pull", "push", "clone", "remote", "checkout", "commit", "config"] {
            assert!(!GATED.contains(&w) && !VIA_VIEW.contains(&w), "{w}");
        }
        let gone = std::env::temp_dir().join("haetty-gitq-no-such-folder");
        for not_gated in ["rev-parse", "diff-tree", "cat-file", "fetch", "config", ""] {
            assert_eq!(run(&gone, &[not_gated]), Err("not a read".to_string()), "{not_gated}");
        }
        assert_eq!(run(&gone, &[]), Err("not a read".to_string()));
    }

    #[test]
    fn the_path_rule_lists_one_answer_for_everything_that_is_not_a_listed_repository() {
        let base_dir = haetty_testkit::run_dir("gitq-resolve");
        let Some(r) = repo(&base_dir, "repo") else { return };
        let Some(other) = repo(&base_dir, "repo2") else { return };
        std::fs::create_dir_all(r.join("src/deep")).unwrap();
        let l = Listed { tops: vec![r.clone()], ..Listed::default() };
        assert_eq!(resolve(&s(&r), &l), Ok(r.clone()));
        assert_eq!(resolve(&s(&r.join("src/deep")), &l), Ok(r.clone()), "a subfolder resolves to its top");
        let same = Err(NOT_LISTED);
        assert_eq!(resolve(&s(&other), &l), same, "a sibling with the same prefix");
        assert_eq!(resolve(&format!("{}/../repo2", s(&r)), &l), same, "a parent step");
        assert_eq!(resolve(&format!("{}/src/..", s(&r)), &l), same, "a parent step even inside");
        assert_eq!(resolve("repo", &l), same, "a relative path");
        assert_eq!(resolve("", &l), same);
        assert_eq!(resolve(&s(&base_dir.join("missing")), &l), same, "a folder that does not exist");
        assert_eq!(resolve(&s(&base_dir), &l), same, "no repository");
        assert_eq!(resolve(&"/a".repeat(3000), &l), same, "too long");
        let out = r.join("out");
        link_dir(&other, &out);
        assert_eq!(resolve(&s(&out), &l), same, "a symlink out of the repository");
        let link = base_dir.join("alias");
        link_dir(&r, &link);
        assert_eq!(resolve(&s(&link), &l), Ok(r.clone()), "a symlink to the listed repository resolves to it");
        unlink_dir(&out);
        unlink_dir(&link);
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn the_list_is_the_config_the_task_records_the_session_folders_and_their_worktrees() {
        let base_dir = haetty_testkit::run_dir("gitq-listed");
        let (Some(a), Some(b), Some(c), Some(d)) =
            (repo(&base_dir, "a"), repo(&base_dir, "b"), repo(&base_dir, "c"), repo(&base_dir, "d"))
        else {
            return;
        };
        let Some(e) = repo(&base_dir, "e") else { return };
        let wt = base_dir.join("a-wt");
        assert!(sh(&a, &["worktree", "add", "-q", "-b", "side", &s(&wt)]));
        let wt = std::fs::canonicalize(&wt).map(plain).unwrap();
        let (state, conf) = (base_dir.join("state"), base_dir.join("conf"));
        std::fs::create_dir_all(state.join("tasks")).unwrap();
        put_config(&conf, &format!("git-repos = {}\nmcp-task-repos = {}\n", s(&a), s(&b)));
        let task = Task { id: "t1".into(), repo: s(&c), worktree: s(&d.join("src")), ..Task::default() };
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(state.join("tasks/t1.task"), format_task(&task)).unwrap();
        let l = listed(&Cache::default(), &state, &conf, &[s(&e.join("sub-not-there")), s(&e)]);
        for top in [&a, &b, &c, &d, &e, &wt] {
            assert!(l.tops.contains(top), "{top:?} in {:?}", l.tops);
        }
        assert_eq!(l.tops.len(), 6);
        assert_eq!(l.worktree_of.get(&wt), Some(&a));
        assert_eq!(l.worktree_of.len(), 1);
        let none = listed(&Cache::default(), &state, &base_dir.join("no-conf"), &[]);
        assert_eq!(none.tops.len(), 2, "only the task records: {:?}", none.tops);
        let seeds = base(&state, &conf, &[]);
        assert!(!seeds.tops.contains(&wt), "worktrees are added by git, not by the lists");
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn an_observer_is_refused_and_nothing_of_the_folder_is_named() {
        let base_dir = haetty_testkit::run_dir("gitq-observe");
        let Some(r) = repo(&base_dir, "repo") else { return };
        let conf = base_dir.join("conf");
        put_config(&conf, &format!("git-repos = {}\n", s(&r)));
        let a = answer(&Cache::default(), &base_dir.join("state"), &conf, &job(false, vec![]), &s(&r), &GitOp::Status);
        assert!(matches!(&a, Answer::Refused { why, .. } if why == "needs the control role"), "{a:?}");
        let a = answer(&Cache::default(), &base_dir.join("state"), &conf, &job(false, vec![]), "", &GitOp::Repos);
        assert!(matches!(a, Answer::Refused { .. }));
        let a = answer(
            &Cache::default(),
            &base_dir.join("state"),
            &conf,
            &job(true, vec![]),
            &s(&base_dir),
            &GitOp::Status,
        );
        assert!(matches!(&a, Answer::Refused { why, .. } if why == "not a listed repository"), "{a:?}");
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn repos_lists_a_repository_and_its_worktree_and_the_reads_equal_git_by_hand() {
        let base_dir = haetty_testkit::run_dir("gitq-reads");
        let Some(r) = repo(&base_dir, "repo") else { return };
        let wt = base_dir.join("repo-wt");
        assert!(sh(&r, &["worktree", "add", "-q", "-b", "side", &s(&wt)]));
        let wt = std::fs::canonicalize(&wt).map(plain).unwrap();
        std::fs::write(r.join("new.txt"), "x\n").unwrap();
        let (state, conf) = (base_dir.join("state"), base_dir.join("conf"));
        put_config(&conf, &format!("git-repos = {}\n", s(&r)));
        let j = job(true, vec![]);
        let GitReply::Repos(found) = ok(answer(&Cache::default(), &state, &conf, &j, "", &GitOp::Repos)) else {
            panic!()
        };
        assert_eq!(
            found,
            vec![RepoRef { top: s(&r), worktree_of: None }, RepoRef { top: s(&wt), worktree_of: Some(s(&r)) }]
        );
        let by_hand = |args: &[&str]| run_git(&r, args, Instant::now() + PATIENT).unwrap();
        let want = [
            (GitOp::Status, by_hand(&gitargs::STATUS)),
            (GitOp::Log, by_hand(&gitargs::log("200"))),
            (GitOp::Changes, by_hand(&gitargs::CHANGES)),
            (GitOp::Branches, by_hand(&gitargs::BRANCHES)),
            (GitOp::Worktrees, by_hand(&gitargs::WORKTREES)),
        ];
        for (op, bytes) in want {
            let GitReply::Text(Secret(got)) = ok(answer(&Cache::default(), &state, &conf, &j, &s(&r), &op)) else {
                panic!("{op:?}")
            };
            assert_eq!(got, bytes, "{op:?}");
            assert!(!got.is_empty(), "{op:?}");
        }
        let in_wt = ok(answer(&Cache::default(), &state, &conf, &j, &s(&wt), &GitOp::Status));
        let GitReply::Text(Secret(t)) = in_wt else { panic!() };
        assert!(String::from_utf8_lossy(&t).contains("branch.head side"), "a listed worktree is read");
        let GitReply::Files(c) = ok(answer(&Cache::default(), &state, &conf, &j, &s(&r), &GitOp::Tree)) else {
            panic!()
        };
        assert_eq!(c.files.len(), 1);
        assert_eq!(c.files[0].path, "new.txt");
        let a = answer(
            &Cache::default(),
            &state,
            &conf,
            &j,
            &s(&r),
            &GitOp::Commit { rev: "--output=x".into(), parent: None },
        );
        assert!(matches!(a, Answer::Git { result: Err(e), .. } if e == "not a commit id"));
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn a_commit_that_is_listed_gives_its_files() {
        let base_dir = haetty_testkit::run_dir("gitq-commit");
        let Some(r) = repo(&base_dir, "repo") else { return };
        let conf = base_dir.join("conf");
        put_config(&conf, &format!("git-repos = {}\n", s(&r)));
        let id = String::from_utf8(run_git(&r, &["rev-parse", "HEAD"], Instant::now() + PATIENT).unwrap()).unwrap();
        let op = GitOp::Commit { rev: id.trim().into(), parent: None };
        let GitReply::Files(c) =
            ok(answer(&Cache::default(), &base_dir.join("state"), &conf, &job(true, vec![]), &s(&r), &op))
        else {
            panic!()
        };
        assert_eq!(c.files.len(), 1);
        assert_eq!(c.files[0].after.as_deref(), Some("one\n"));
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn a_session_folder_is_listed_for_the_question_that_carries_it() {
        let base_dir = haetty_testkit::run_dir("gitq-session");
        let Some(r) = repo(&base_dir, "repo") else { return };
        let (state, conf) = (base_dir.join("state"), base_dir.join("conf"));
        let a = answer(&Cache::default(), &state, &conf, &job(true, vec![]), &s(&r), &GitOp::Status);
        assert!(matches!(a, Answer::Refused { .. }));
        let a = answer(&Cache::default(), &state, &conf, &job(true, vec![s(&r.join("sub"))]), &s(&r), &GitOp::Status);
        assert!(matches!(a, Answer::Refused { .. }), "a folder that does not exist lists nothing");
        std::fs::create_dir_all(r.join("sub")).unwrap();
        let a = answer(&Cache::default(), &state, &conf, &job(true, vec![s(&r.join("sub"))]), &s(&r), &GitOp::Status);
        assert!(matches!(a, Answer::Git { result: Ok(_), .. }), "{a:?}");
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn a_list_of_changes_over_one_mebibyte_is_a_size_limit_not_a_cut_answer() {
        let base_dir = haetty_testkit::run_dir("gitq-size");
        let Some(r) = repo(&base_dir, "repo") else { return };
        let conf = base_dir.join("conf");
        put_config(&conf, &format!("git-repos = {}\n", s(&r)));
        let pad = "n".repeat(200);
        let dir = r.join("many");
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..8000 {
            std::fs::write(dir.join(format!("{pad}{i:05}")), "").unwrap();
        }
        let a = answer(&Cache::default(), &base_dir.join("state"), &conf, &job(true, vec![]), &s(&r), &GitOp::Changes);
        assert!(matches!(&a, Answer::Git { result: Err(e), .. } if e == "size limit"), "{a:?}");
        haetty_testkit::remove_dir_all(&base_dir);
    }

    fn snapshot(root: &Path) -> Vec<(String, Vec<u8>)> {
        let mut out = vec![];
        let mut todo = vec![root.join(".git")];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    out.push((s(p.strip_prefix(root).unwrap()), std::fs::read(&p).unwrap_or_default()));
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn no_operation_writes_to_the_repository_or_fetches() {
        let base_dir = haetty_testkit::run_dir("gitq-readonly");
        let Some(r) = repo(&base_dir, "repo") else { return };
        std::fs::write(r.join("u.txt"), "u\n").unwrap();
        let conf = base_dir.join("conf");
        put_config(&conf, &format!("git-repos = {}\n", s(&r)));
        let before = snapshot(&r);
        let j = job(true, vec![]);
        let id = String::from_utf8(run_git(&r, &["rev-parse", "HEAD"], Instant::now() + PATIENT).unwrap()).unwrap();
        for op in [
            GitOp::Repos,
            GitOp::Status,
            GitOp::Log,
            GitOp::Changes,
            GitOp::Branches,
            GitOp::Worktrees,
            GitOp::Tree,
            GitOp::Commit { rev: id.trim().into(), parent: None },
        ] {
            let a = answer(&Cache::default(), &base_dir.join("state"), &conf, &j, &s(&r), &op);
            assert!(matches!(a, Answer::Git { result: Ok(_), .. }), "{op:?}: {a:?}");
        }
        assert_eq!(snapshot(&r), before);
        assert!(!r.join(".git/FETCH_HEAD").exists());
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn git_that_cannot_run_is_an_error_text_and_not_a_panic() {
        let gone = std::env::temp_dir().join("haetty-gitq-no-such-folder");
        let e = run(&gone, &gitargs::STATUS).unwrap_err();
        assert!(!e.is_empty() && !e.contains('\n'), "{e}");
        assert!(e.starts_with("git status"), "the subcommand is named, not the guard: {e}");
    }

    #[test]
    fn status_changes_and_tree_never_run_the_repositorys_fsmonitor_program() {
        let base_dir = haetty_testkit::run_dir("gitq-fsmonitor");
        let Some(r) = repo(&base_dir, "repo") else { return };
        let marker = base_dir.join("fsmonitor-ran");
        #[cfg(unix)]
        let hook = {
            let hook = base_dir.join("hook.sh");
            haetty_testkit::executable_script(
                &hook,
                format!("#!/bin/sh\necho ran >> '{}'\nprintf '\\0'\n", marker.display()),
            );
            hook
        };
        #[cfg(windows)]
        let hook = {
            let hook = base_dir.join("hook.exe");
            let script = format!(
                "[IO.File]::WriteAllText('{}', 'ran')\n[Console]::OpenStandardOutput().WriteByte(0)\n",
                marker.display()
            );
            haetty_testkit::fake::named(&hook, &script);
            hook
        };
        let hook_cfg = s(&hook).replace('\\', "/");
        assert!(sh(&r, &["config", "core.fsmonitor", &hook_cfg]));
        std::fs::write(r.join("a.txt"), "two\n").unwrap();
        let _ = run_git(&r, &["status", "--porcelain=v1"], Instant::now() + 2 * PATIENT);
        assert!(marker.exists(), "the repository's own setting does start the program");
        std::fs::remove_file(&marker).unwrap();
        let conf = base_dir.join("conf");
        put_config(&conf, &format!("git-repos = {}\n", s(&r)));
        let j = job(true, vec![]);
        for op in [GitOp::Status, GitOp::Changes, GitOp::Tree] {
            let a = answer(&Cache::default(), &base_dir.join("state"), &conf, &j, &s(&r), &op);
            assert!(matches!(a, Answer::Git { result: Ok(_), .. }), "{op:?}: {a:?}");
            assert!(!marker.exists(), "{op:?} started the repository's fsmonitor program");
        }
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn a_stale_worktree_entry_that_now_holds_another_repository_is_not_listed() {
        let base_dir = haetty_testkit::run_dir("gitq-stale");
        let Some(a) = repo(&base_dir, "a") else { return };
        let Some(b) = repo(&base_dir, "b") else { return };
        let inner = b.join("wt");
        assert!(sh(&a, &["worktree", "add", "-q", "-b", "side", &s(&inner)]));
        haetty_testkit::remove_dir_all(&inner);
        std::fs::create_dir_all(&inner).unwrap();
        let seed = Listed { tops: vec![a.clone()], ..Listed::default() };
        let l = expand(&Cache::default(), seed, WAITS);
        assert_eq!(l.tops, vec![a]);
        assert!(l.worktree_of.is_empty(), "{:?}", l.worktree_of);
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn a_second_expansion_within_the_cache_time_runs_no_git_and_a_spent_budget_expands_nothing() {
        let base_dir = haetty_testkit::run_dir("gitq-cache");
        let Some(a) = repo(&base_dir, "a") else { return };
        let wt = base_dir.join("a-wt");
        assert!(sh(&a, &["worktree", "add", "-q", "-b", "side", &s(&wt)]));
        let wt = std::fs::canonicalize(&wt).map(plain).unwrap();
        let seed = || Listed { tops: vec![a.clone()], ..Listed::default() };
        let cache = Cache::default();
        let first = expand(&cache, seed(), WAITS);
        assert_eq!(cache.runs(), 1);
        assert_eq!(first.tops, vec![a.clone(), wt.clone()]);
        let second = expand(&cache, seed(), WAITS);
        assert_eq!(cache.runs(), 1, "a second expansion ran git again");
        assert_eq!(second, first);
        let conf = base_dir.join("conf");
        put_config(&conf, &format!("git-repos = {}\n", s(&a)));
        let j = job(true, vec![]);
        let state = base_dir.join("state");
        for _ in 0..3 {
            let got = answer(&cache, &state, &conf, &j, &s(&wt), &GitOp::Status);
            assert!(matches!(got, Answer::Git { result: Ok(_), .. }), "{got:?}");
        }
        assert_eq!(cache.runs(), 1, "queries of a worktree ran git again");
        let spent = Cache::default();
        let none = expand(&spent, seed(), Waits { list: Duration::ZERO, ..WAITS });
        assert_eq!(spent.runs(), 0);
        assert_eq!(none.tops, vec![a]);
        haetty_testkit::remove_dir_all(&base_dir);
    }

    const LONG: Waits = Waits { list: Duration::from_secs(120), git: Duration::from_secs(60) };

    fn with_worktree(base_dir: &Path, name: &str) -> Option<(PathBuf, PathBuf)> {
        let a = repo(base_dir, name)?;
        let wt = base_dir.join(format!("{name}-wt"));
        assert!(sh(&a, &["worktree", "add", "-q", "-b", "side", &s(&wt)]));
        Some((a, std::fs::canonicalize(&wt).map(plain).unwrap()))
    }

    #[test]
    fn a_worktree_list_that_failed_is_asked_for_again_at_the_next_question() {
        let base_dir = haetty_testkit::run_dir("gitq-failed");
        let Some((a, wt)) = with_worktree(&base_dir, "a") else { return };
        let seed = || Listed { tops: vec![a.clone()], ..Listed::default() };
        let cache = Cache::default();
        let head = a.join(".git").join("HEAD");
        let kept = std::fs::read(&head).unwrap();
        std::fs::write(&head, "broken\n").unwrap();
        let broken = expand(&cache, seed(), LONG);
        assert_eq!((broken.tops, broken.cut), (vec![a.clone()], false), "a git error is not a time limit");
        assert_eq!(find(&cache, seed(), &s(&wt), LONG), Err(NOT_LISTED));
        std::fs::write(&head, kept).unwrap();
        let mended = expand(&cache, seed(), LONG);
        assert_eq!((mended.tops, mended.cut), (vec![a.clone(), wt], false));
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn a_list_that_ran_out_of_time_does_not_take_the_time_of_the_next_question() {
        let base_dir = haetty_testkit::run_dir("gitq-slow");
        let Some((slow, slow_wt)) = with_worktree(&base_dir, "slow") else { return };
        let Some((sound, sound_wt)) = with_worktree(&base_dir, "sound") else { return };
        let seed =
            |tops: &[&PathBuf]| Listed { tops: tops.iter().map(|t| (*t).clone()).collect(), ..Listed::default() };
        let cache = Cache::default();
        assert!(expand(&cache, seed(&[&slow]), Waits { git: Duration::ZERO, ..LONG }).cut);
        assert_eq!(cache.runs(), 1);
        let next = expand(&cache, seed(&[&slow, &sound]), LONG);
        assert_eq!(cache.runs(), 2, "the slow list was asked for again at once");
        assert_eq!(next.tops, vec![slow, sound, sound_wt.clone()]);
        assert!(next.cut, "the list still says that it is not whole");
        assert_eq!(resolve(&s(&sound_wt), &next), Ok(sound_wt));
        assert_eq!(resolve(&s(&slow_wt), &next), Err(NOT_LISTED));
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn a_list_cut_by_time_says_time_limit_for_every_folder_it_does_not_hold() {
        let base_dir = haetty_testkit::run_dir("gitq-cut");
        let Some((a, wt)) = with_worktree(&base_dir, "a") else { return };
        let Some(unlisted) = repo(&base_dir, "unlisted") else { return };
        let missing = base_dir.join("missing");
        let seed = || Listed { tops: vec![a.clone()], ..Listed::default() };
        for waits in [Waits { list: Duration::ZERO, ..LONG }, Waits { git: Duration::ZERO, ..LONG }] {
            let cache = Cache::default();
            assert!(expand(&cache, seed(), waits).cut);
            for dir in [s(&wt), s(&unlisted), s(&missing), "a".into(), format!("{}/../unlisted", s(&a))] {
                assert_eq!(find(&cache, seed(), &dir, waits), Err(OUT_OF_TIME), "{dir}");
            }
            assert_eq!(find(&cache, seed(), &s(&a), waits), Ok(a.clone()), "a folder listed by itself needs no list");
        }
        let cache = Cache::default();
        assert_eq!(find(&cache, seed(), &s(&wt), LONG), Ok(wt));
        assert_eq!(find(&cache, seed(), &s(&unlisted), LONG), Err(NOT_LISTED));
        assert_eq!(find(&cache, seed(), &s(&missing), LONG), Err(NOT_LISTED));
        haetty_testkit::remove_dir_all(&base_dir);
    }

    #[test]
    fn the_session_folders_are_read_again_only_after_their_time() {
        let mut f = Folders::default();
        let t0 = Instant::now();
        let ttl = Duration::from_secs(2);
        let fills = AtomicUsize::new(0);
        let mut get = |at: Instant| {
            f.get(at, ttl, || {
                fills.fetch_add(1, Ordering::Relaxed);
                vec![format!("/f{}", fills.load(Ordering::Relaxed))]
            })
        };
        assert_eq!(get(t0), ["/f1"]);
        assert_eq!(get(t0 + Duration::from_millis(1999)), ["/f1"]);
        assert_eq!(fills.load(Ordering::Relaxed), 1);
        assert_eq!(get(t0 + ttl), ["/f2"]);
        assert_eq!(fills.load(Ordering::Relaxed), 2);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_repository_whose_path_is_not_utf8_is_not_a_listed_repository() {
        use std::os::unix::ffi::OsStrExt;
        let base_dir = haetty_testkit::run_dir("gitq-utf8");
        let weird = base_dir.join(std::ffi::OsStr::from_bytes(b"w\xffd"));
        std::fs::create_dir_all(&weird).unwrap();
        if !sh(&weird, &["init", "-q", "-b", "main"]) {
            return;
        }
        let link = base_dir.join("alias");
        std::os::unix::fs::symlink(&weird, &link).unwrap();
        let l = Listed { tops: vec![weird.clone()], ..Listed::default() };
        assert_eq!(resolve(&s(&link), &l), Err(NOT_LISTED));
        assert!(top_of(&s(&link)).is_none());
        assert!(repos(&l).is_empty());
        let conf = base_dir.join("conf");
        put_config(&conf, &format!("git-repos = {}\n", s(&link)));
        let state = base_dir.join("state");
        assert!(base(&state, &conf, &[]).tops.is_empty());
        let a = answer(&Cache::default(), &state, &conf, &job(true, vec![s(&link)]), &s(&link), &GitOp::Status);
        assert!(matches!(&a, Answer::Refused { why, .. } if why == NOT_LISTED), "{a:?}");
        haetty_testkit::remove_dir_all(&base_dir);
    }
}
