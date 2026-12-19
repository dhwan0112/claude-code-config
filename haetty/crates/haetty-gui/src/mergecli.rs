use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::gitview;
use crate::tasks::{self, Task};

pub const MERGE_USAGE: &str = "usage: haetty merge TASK";

const ALLOWED: [&str; 5] = ["rebase", "merge", "status", "rev-parse", "rev-list"];
const GIT_TIME: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Rebase,
    Gate,
    FastForward,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoState {
    pub base_dirty: bool,
    pub task_dirty: bool,
    pub base_checked_out: bool,
    pub running: bool,
    pub ahead: u64,
}

pub trait Runner {
    fn git(&mut self, dir: &Path, args: &[&str]) -> Result<String, String>;
    fn gate(&mut self, dir: &Path, command: &str) -> Result<(), String>;
    fn running(&mut self, t: &Task) -> Result<bool, String>;
}

pub fn guarded_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let sub = args.first().copied().unwrap_or_default();
    if !ALLOWED.contains(&sub) {
        return Err(format!("git {sub}: not a step of merge"));
    }
    gitview::run_git(dir, args, Instant::now() + GIT_TIME).map(|b| String::from_utf8_lossy(&b).trim().to_string())
}

pub struct Real;

impl Runner for Real {
    fn git(&mut self, dir: &Path, args: &[&str]) -> Result<String, String> {
        guarded_git(dir, args)
    }

    fn gate(&mut self, dir: &Path, command: &str) -> Result<(), String> {
        let words = crate::config::command_words(command);
        let (program, args) = words.split_first().ok_or("an empty gate command")?;
        let mut c = Command::new(program);
        c.args(args).current_dir(dir);
        crate::hosts::without_console_window(&mut c);
        let status = c.status().map_err(|e| format!("{program}: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{program} ended with {status}"))
        }
    }

    fn running(&mut self, t: &Task) -> Result<bool, String> {
        let list = crate::coord::sessions("merge")?;
        Ok(crate::coord::rows(std::slice::from_ref(t), &list).iter().any(|r| is_busy(r.word())))
    }
}

pub fn is_busy(word: &str) -> bool {
    matches!(word, "running" | "background" | "asks")
}

pub fn parse_merge(args: &[String]) -> Result<String, String> {
    match args {
        [task] if !task.is_empty() && !task.starts_with('-') => Ok(task.clone()),
        _ => Err(MERGE_USAGE.into()),
    }
}

pub fn find_task(dir: &Path, id: &str) -> Result<Task, String> {
    tasks::load_all(dir).into_iter().find(|t| t.id == id).ok_or_else(|| format!("no task {id}"))
}

pub fn inspect(t: &Task, r: &mut dyn Runner) -> Result<RepoState, String> {
    let (repo, worktree) = (Path::new(&t.repo), Path::new(&t.worktree));
    let status = ["status", "--porcelain", "--untracked-files=no"];
    let base_dirty = !r.git(repo, &status)?.is_empty();
    let task_dirty = !r.git(worktree, &status)?.is_empty();
    let base_checked_out = r.git(repo, &["rev-parse", "--abbrev-ref", "HEAD"])? == t.base;
    let range = format!("{}..{}", t.base, t.branch);
    let running = r.running(t)?;
    let ahead = r.git(repo, &["rev-list", "--count", &range])?.parse().map_err(|_| "rev-list: not a number")?;
    Ok(RepoState { base_dirty, task_dirty, base_checked_out, running, ahead })
}

pub fn plan(t: &Task, s: &RepoState, gate: Option<&str>) -> Result<Vec<Step>, String> {
    if t.worktree.is_empty() || t.branch.is_empty() || t.base.is_empty() || t.repo.is_empty() {
        return Err(format!("{}: not a task with a repository, a worktree, a branch and a base", t.id));
    }
    if s.running {
        return Err(format!("{}: its worker is still running; wait for it: haetty wait worker {}", t.id, t.id));
    }
    if s.base_dirty {
        return Err(format!(
            "{}: the base worktree {} has uncommitted changes; commit or stash them there",
            t.id, t.repo
        ));
    }
    if s.task_dirty {
        return Err(format!("{}: its worktree {} has uncommitted changes; commit them first", t.id, t.worktree));
    }
    if !s.base_checked_out {
        return Err(format!("{}: {} is not the branch checked out in {}", t.id, t.base, t.repo));
    }
    if s.ahead == 0 {
        return Err(format!("{}: nothing to merge, {} has no commit beyond {}", t.id, t.branch, t.base));
    }
    let gated = gate.is_some_and(|g| !g.trim().is_empty());
    Ok([Some(Step::Rebase), gated.then_some(Step::Gate), Some(Step::FastForward)].into_iter().flatten().collect())
}

fn rebase(t: &Task, before: &str, r: &mut dyn Runner) -> Result<(), String> {
    let (repo, worktree) = (Path::new(&t.repo), Path::new(&t.worktree));
    let Err(why) = r.git(worktree, &["rebase", &t.base]) else { return Ok(()) };
    if r.git(worktree, &["rev-parse", "-q", "--verify", "REBASE_HEAD"]).is_err() {
        let now = r.git(repo, &["rev-parse", &t.branch]).unwrap_or_default();
        let kept = if now == before { "is as it was" } else { "may have moved: check it" };
        return Err(format!("{}: the rebase onto {} failed: {why}; {} {kept}", t.id, t.base, t.branch));
    }
    if r.git(worktree, &["rebase", "--abort"]).is_err() {
        return Err(format!(
            "{}: conflict while rebasing onto {}, and the rebase could not be aborted: run git rebase --abort in {}",
            t.id, t.base, t.worktree
        ));
    }
    Err(format!(
        "{}: conflict while rebasing {} onto {}; the rebase was aborted, nothing changed",
        t.id, t.branch, t.base
    ))
}

fn short(sha: &str) -> &str {
    sha.get(..9).unwrap_or(sha)
}

fn stands(t: &Task, before: &str, r: &mut dyn Runner) -> String {
    let now = r.git(Path::new(&t.repo), &["rev-parse", &t.branch]).unwrap_or_default();
    if now == before {
        format!("{} is as it was, at {}", t.branch, short(&now))
    } else {
        format!("{} is rebased onto {}, now at {} (was {})", t.branch, t.base, short(&now), short(before))
    }
}

pub fn execute(t: &Task, steps: &[Step], gate: Option<&str>, r: &mut dyn Runner) -> Result<String, String> {
    let (repo, worktree) = (Path::new(&t.repo), Path::new(&t.worktree));
    let before = r.git(repo, &["rev-parse", &t.base])?;
    let branch_before = r.git(repo, &["rev-parse", &t.branch])?;
    for step in steps {
        match step {
            Step::Rebase => rebase(t, &branch_before, r)?,
            Step::Gate => {
                let command = gate.unwrap_or_default();
                if let Err(e) = r.gate(worktree, command) {
                    let stand = stands(t, &branch_before, r);
                    return Err(format!("{}: the gate failed ({e}); {} was not changed; {stand}", t.id, t.base));
                }
            }
            Step::FastForward => {
                if let Err(e) = r.git(repo, &["merge", "--ff-only", &t.branch]) {
                    let stand = stands(t, &branch_before, r);
                    return Err(format!("{}: {e}; {} was not changed; {stand}", t.id, t.base));
                }
            }
        }
    }
    let after = r.git(repo, &["rev-parse", &t.base])?;
    Ok(format!("{}: {} advanced from {} to {}", t.id, t.base, short(&before), short(&after)))
}

pub fn run(id: &str, tasks_dir: &Path, gate: Option<&str>, r: &mut dyn Runner) -> Result<String, String> {
    let task = find_task(tasks_dir, id)?;
    let state = inspect(&task, r)?;
    let steps = plan(&task, &state, gate)?;
    execute(&task, &steps, gate, r)
}

pub fn cli(id: &str) -> (String, i32) {
    let (cfg, _) = crate::config::reread(&[]);
    match run(id, &tasks::dir(), Some(&cfg.merge_gate), &mut Real) {
        Ok(line) => (line, 0),
        Err(e) => (e, 1),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::gitview::tests::{repo, sh};
    use crate::tasks::Draft;

    struct Fake {
        gate_ok: bool,
        busy: bool,
        gates: Vec<String>,
    }

    impl Runner for Fake {
        fn git(&mut self, dir: &Path, args: &[&str]) -> Result<String, String> {
            guarded_git(dir, args)
        }

        fn gate(&mut self, _dir: &Path, command: &str) -> Result<(), String> {
            self.gates.extend([command.to_string()]);
            if self.gate_ok {
                Ok(())
            } else {
                Err("exit 1".into())
            }
        }

        fn running(&mut self, _t: &Task) -> Result<bool, String> {
            Ok(self.busy)
        }
    }

    fn fake(gate_ok: bool) -> Fake {
        Fake { gate_ok, busy: false, gates: vec![] }
    }

    struct Fixture {
        repo: PathBuf,
        tasks: PathBuf,
        task: Task,
    }

    fn fixture(name: &str) -> Option<Fixture> {
        for (k, v) in [
            ("GIT_AUTHOR_NAME", "t"),
            ("GIT_COMMITTER_NAME", "t"),
            ("GIT_AUTHOR_EMAIL", "t@example.invalid"),
            ("GIT_COMMITTER_EMAIL", "t@example.invalid"),
        ] {
            std::env::set_var(k, v);
        }
        let r = repo(name)?;
        std::fs::write(r.join("f.txt"), "one\ntwo\nthree\n").unwrap();
        assert!(sh(&r, &["add", "."]) && sh(&r, &["commit", "-qm", "base"]));
        let tasks = r.parent().unwrap().join("state");
        let draft = Draft { title: "Fix".into(), ..Draft::default() };
        let task = tasks::create(&tasks, &draft, r.to_str().unwrap(), "main").unwrap_or_else(|e| panic!("{e}"));
        Some(Fixture { repo: r, tasks, task })
    }

    fn commit(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
        assert!(sh(dir, &["add", "."]) && sh(dir, &["commit", "-qm", file]));
    }

    fn head(dir: &Path, rev: &str) -> String {
        guarded_git(dir, &["rev-parse", rev]).unwrap()
    }

    fn args(id: &str) -> Vec<String> {
        vec![id.to_string()]
    }

    #[test]
    fn the_command_line_is_one_task() {
        assert_eq!(parse_merge(&args("t3")), Ok("t3".into()));
        for bad in [vec![], args(""), args("--gate"), vec!["t1".to_string(), "t2".to_string()]] {
            assert_eq!(parse_merge(&bad), Err(MERGE_USAGE.into()), "{bad:?}");
        }
    }

    #[test]
    fn the_plan_has_a_gate_step_only_when_there_is_a_gate() {
        let t = Task {
            id: "t1".into(),
            repo: "/r".into(),
            worktree: "/w".into(),
            branch: "task/t1".into(),
            base: "main".into(),
            ..Task::default()
        };
        let ok = RepoState { base_checked_out: true, ahead: 2, ..RepoState::default() };
        assert_eq!(plan(&t, &ok, None), Ok(vec![Step::Rebase, Step::FastForward]));
        assert_eq!(plan(&t, &ok, Some("  ")), Ok(vec![Step::Rebase, Step::FastForward]));
        assert_eq!(plan(&t, &ok, Some("make check")), Ok(vec![Step::Rebase, Step::Gate, Step::FastForward]));
        let busy = RepoState { running: true, ..ok.clone() };
        let e = plan(&t, &busy, Some("make check")).unwrap_err();
        assert!(e.contains("still running") && e.contains("haetty wait worker t1"), "{e}");
        let nothing = RepoState { ahead: 0, ..ok.clone() };
        assert!(plan(&t, &nothing, None).unwrap_err().contains("nothing to merge"));
        let away = RepoState { base_checked_out: false, ..ok.clone() };
        assert!(plan(&t, &away, None).unwrap_err().contains("not the branch checked out"));
        let dirty = RepoState { task_dirty: true, ..ok };
        assert!(plan(&t, &dirty, None).unwrap_err().contains("its worktree"));
        assert!(plan(&Task::default(), &RepoState::default(), None).is_err());
    }

    #[test]
    fn a_clean_task_rebases_and_fast_forwards_the_base() {
        let Some(f) = fixture("merge-ok") else { return };
        commit(&f.repo, "base.txt", "moved on\n");
        commit(Path::new(&f.task.worktree), "task.txt", "work\n");
        let mut r = fake(true);
        let line = run("t1", &f.tasks, Some("make check"), &mut r).unwrap_or_else(|e| panic!("{e}"));
        assert!(line.starts_with("t1: main advanced from "), "{line}");
        assert_eq!(r.gates, ["make check"]);
        assert_eq!(head(&f.repo, "main"), head(Path::new(&f.task.worktree), "HEAD"));
        assert!(f.repo.join("task.txt").exists() && f.repo.join("base.txt").exists());
    }

    #[test]
    fn a_conflict_stops_with_one_line_and_aborts_the_rebase() {
        let Some(f) = fixture("merge-conflict") else { return };
        let wt = PathBuf::from(&f.task.worktree);
        commit(&f.repo, "f.txt", "one\nbase\nthree\n");
        commit(&wt, "f.txt", "one\ntask\nthree\n");
        let (base, branch) = (head(&f.repo, "main"), head(&wt, "HEAD"));
        let mut r = fake(true);
        let e = run("t1", &f.tasks, Some("make check"), &mut r).unwrap_err();
        assert!(!e.contains('\n'), "one line: {e:?}");
        assert!(e.contains("conflict") && e.contains("aborted"), "{e}");
        assert!(r.gates.is_empty(), "the gate never ran");
        assert!(guarded_git(&wt, &["rev-parse", "-q", "--verify", "REBASE_HEAD"]).is_err(), "no rebase in progress");
        assert_eq!(guarded_git(&wt, &["status", "--porcelain"]).unwrap(), "");
        assert_eq!((head(&f.repo, "main"), head(&wt, "HEAD")), (base, branch));
    }

    #[test]
    fn a_dirty_base_worktree_is_refused() {
        let Some(f) = fixture("merge-dirty") else { return };
        let wt = PathBuf::from(&f.task.worktree);
        commit(&wt, "task.txt", "work\n");
        std::fs::write(f.repo.join("f.txt"), "edited and not committed\n").unwrap();
        let (base, branch) = (head(&f.repo, "main"), head(&wt, "HEAD"));
        let mut r = fake(true);
        let e = run("t1", &f.tasks, Some("make check"), &mut r).unwrap_err();
        assert!(e.contains("base worktree") && e.contains("uncommitted"), "{e}");
        assert!(r.gates.is_empty());
        assert_eq!((head(&f.repo, "main"), head(&wt, "HEAD")), (base, branch));
        assert_eq!(std::fs::read_to_string(f.repo.join("f.txt")).unwrap(), "edited and not committed\n");
    }

    #[test]
    fn a_failed_gate_leaves_the_base_where_it_was() {
        let Some(f) = fixture("merge-gate") else { return };
        let wt = PathBuf::from(&f.task.worktree);
        commit(&f.repo, "base.txt", "moved on\n");
        commit(&wt, "task.txt", "work\n");
        let base = head(&f.repo, "main");
        let mut r = fake(false);
        let e = run("t1", &f.tasks, Some("make check"), &mut r).unwrap_err();
        assert!(e.contains("the gate failed") && e.contains("main was not changed"), "{e}");
        assert!(e.contains(&format!("{} is rebased onto main, now at ", f.task.branch)), "{e}");
        assert_eq!(r.gates, ["make check"]);
        assert_eq!(head(&f.repo, &format!("{}~1", f.task.branch)), base, "the branch stands rebased on the base");
        assert_eq!(head(&f.repo, "main"), base);
        assert!(!f.repo.join("task.txt").exists(), "the base worktree has none of the task's files");
    }

    #[test]
    fn a_running_worker_is_refused_before_anything_runs() {
        let Some(f) = fixture("merge-running") else { return };
        let wt = PathBuf::from(&f.task.worktree);
        commit(&wt, "task.txt", "work\n");
        let before = (head(&f.repo, "main"), head(&wt, "HEAD"));
        let mut r = fake(true);
        r.busy = true;
        let e = run("t1", &f.tasks, Some("make check"), &mut r).unwrap_err();
        assert!(e.contains("still running"), "{e}");
        assert!(r.gates.is_empty());
        assert_eq!((head(&f.repo, "main"), head(&wt, "HEAD")), before);
        assert_eq!(run("t9", &f.tasks, None, &mut r), Err("no task t9".into()));
    }

    #[test]
    fn a_task_is_busy_while_it_runs_waits_in_the_background_or_asks() {
        for w in ["running", "background", "asks"] {
            assert!(is_busy(w), "{w}");
        }
        for w in ["verified", "blocked", "needs_review", "no_report"] {
            assert!(!is_busy(w), "{w}");
        }
    }

    #[test]
    fn the_real_runner_runs_a_gate_program_and_reports_its_failure() {
        let dir = std::env::temp_dir();
        assert_eq!(Real.gate(&dir, "git --version"), Ok(()));
        assert!(Real.gate(&dir, "git no-such-subcommand-x").unwrap_err().starts_with("git ended with"));
        assert!(Real.gate(&dir, "  ").is_err());
        assert_eq!(Real.gate(&dir, "git '--version'"), Ok(()), "quotes group words as in worker-command");
        assert!(Real.gate(&dir, "\"git --version\"").unwrap_err().starts_with("git --version:"), "one program name");
        assert!(Real.git(&dir, &["merge", "--no-such-flag"]).is_err());
    }

    #[test]
    fn no_step_ever_pushes() {
        let source = include_str!("mergecli.rs");
        let product = source.split("#[cfg(test)]").next().unwrap();
        let word = ["pu", "sh"].concat();
        assert!(!product.contains(&word), "the merge helper must not contain the word");
        let dir = std::env::temp_dir();
        let e = guarded_git(&dir, &[word.as_str(), "origin"]).unwrap_err();
        assert!(e.contains("not a step of merge"), "{e}");
    }
}
