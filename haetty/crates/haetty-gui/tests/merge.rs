mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use haetty_proto::query::{format_task, Task};

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn local_vars() -> Vec<String> {
    let o = Command::new("git").args(["rev-parse", "--local-env-vars"]).output().unwrap();
    String::from_utf8_lossy(&o.stdout).split_whitespace().map(str::to_string).collect()
}

fn git_cmd(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .stdin(Stdio::null());
    for v in local_vars() {
        c.env_remove(v);
    }
    c
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = git_cmd(dir).args(args).output().expect("git");
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

struct Rig {
    dir: PathBuf,
    repo: PathBuf,
    wt: PathBuf,
}

impl Rig {
    fn new(name: &str) -> Rig {
        let dir = haetty_testkit::run_dir(name);
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("f.txt"), "one\ntwo\nthree\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "base"]);
        let wt = dir.join("task wt");
        git(&repo, &["worktree", "add", "-q", "-b", "task/t1", wt.to_str().unwrap()]);
        let task = Task {
            id: "t1".into(),
            title: "Fix".into(),
            repo: repo.to_string_lossy().into_owned(),
            base: "main".into(),
            branch: "task/t1".into(),
            worktree: wt.to_string_lossy().into_owned(),
            ..Task::default()
        };
        let tasks = dir.join("state").join("tasks");
        std::fs::create_dir_all(&tasks).unwrap();
        std::fs::write(tasks.join("t1.task"), format_task(&task)).unwrap();
        std::fs::create_dir_all(dir.join("cfg")).unwrap();
        Rig { dir, repo, wt }
    }

    fn commit(&self, at: &Path, file: &str, text: &str) {
        std::fs::write(at.join(file), text).unwrap();
        git(at, &["add", "."]);
        git(at, &["commit", "-qm", file]);
    }

    #[cfg(unix)]
    fn gate(&self, exit: i32) -> (String, PathBuf) {
        let folder = self.dir.join("gate dir");
        std::fs::create_dir_all(&folder).unwrap();
        let script = folder.join("the gate.sh");
        let log = self.dir.join("gate.log");
        haetty_testkit::executable_script(
            &script,
            format!(
                "#!/bin/sh\npwd -P >> '{log}'\necho \"arg=$1\" >> '{log}'\nls >> '{log}'\nexit {exit}\n",
                log = log.display()
            ),
        );
        (format!("\"{}\" \"with space\"", script.display()), log)
    }

    #[cfg(windows)]
    fn gate(&self, exit: i32) -> (String, PathBuf) {
        let folder = self.dir.join("gate dir");
        std::fs::create_dir_all(&folder).unwrap();
        let script = folder.join("the gate.exe");
        let log = self.dir.join("gate.log");
        let log_ps = log.display().to_string().replace('\'', "''");
        let ps = format!(
            "$lines = @((Get-Location).ProviderPath, \"arg=$($args[0])\") + @(Get-ChildItem -Name)\n\
             [IO.File]::WriteAllLines('{log_ps}', [string[]]$lines, (New-Object Text.UTF8Encoding($false)))\n\
             exit {exit}\n"
        );
        haetty_testkit::fake::named(&script, &ps);
        (format!("\"{}\" \"with space\"", script.display()), log)
    }

    fn merge(&self, config: &str, id: &str) -> Run {
        std::fs::write(self.dir.join("cfg").join("config"), config).unwrap();
        let socket = if cfg!(windows) {
            PathBuf::from(format!(r"\\.\pipe\haetty-merge-none-{}", std::process::id()))
        } else {
            self.dir.join("none.sock")
        };
        let mut c = Command::new(common::bin());
        c.args(["merge", id])
            .env("HAETTY_INSTANCE", "dev")
            .env("HAETTY_STATE_DIR", self.dir.join("state"))
            .env("HAETTY_CONFIG_DIR", self.dir.join("cfg"))
            .env("HAETTY_SOCKET", socket)
            .env_remove("HAETTY_SESSION_ID")
            .env_remove("HAETTY_COORDINATOR")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for v in local_vars() {
            c.env_remove(v);
        }
        haetty_testkit::isolated(&mut c, &self.dir);
        let o = haetty_testkit::output_within(c.spawn().unwrap(), Duration::from_secs(60), "haetty merge");
        Run {
            code: o.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&o.stdout).trim().to_string(),
            err: String::from_utf8_lossy(&o.stderr).trim().to_string(),
        }
    }

    fn heads(&self) -> (String, String) {
        (git(&self.repo, &["rev-parse", "main"]), git(&self.repo, &["rev-parse", "task/t1"]))
    }

    fn no_rebase_left(&self) {
        let dir = git(&self.wt, &["rev-parse", "--git-dir"]);
        let dir = if Path::new(&dir).is_absolute() { PathBuf::from(dir) } else { self.wt.join(dir) };
        assert!(!dir.join("rebase-merge").exists() && !dir.join("rebase-apply").exists(), "a rebase is in progress");
        assert_eq!(git(&self.wt, &["status", "--porcelain"]), "");
    }
}

#[test]
fn a_passing_gate_runs_in_the_task_worktree_after_the_rebase_and_the_base_is_fast_forwarded() {
    let r = Rig::new("merge-gate-pass");
    r.commit(&r.repo, "base.txt", "moved on\n");
    r.commit(&r.wt, "task.txt", "work\n");
    let (gate, log) = r.gate(0);
    let (base, _) = r.heads();
    let run = r.merge(&format!("merge-gate = {gate}\n"), "t1");
    assert_eq!(run.code, 0, "{} / {}", run.out, run.err);
    assert!(run.out.starts_with("t1: main advanced from "), "{}", run.out);
    let (main, branch) = r.heads();
    assert_eq!(main, branch);
    assert_ne!(main, base);
    assert_eq!(git(&r.repo, &["rev-parse", "main~1"]), base, "the task's commit sits on top of the base's");
    let seen = std::fs::read_to_string(&log).unwrap();
    let mut lines = seen.lines();
    assert_eq!(
        Path::new(lines.next().unwrap()).canonicalize().unwrap(),
        r.wt.canonicalize().unwrap(),
        "the worktree is the gate's folder"
    );
    assert_eq!(lines.next(), Some("arg=with space"));
    let listing: Vec<&str> = lines.collect();
    assert!(listing.contains(&"base.txt") && listing.contains(&"task.txt"), "gate saw the rebased tree: {listing:?}");
    assert!(r.repo.join("task.txt").exists(), "the base checkout has the task's file");
    r.no_rebase_left();
}

#[test]
fn a_failing_gate_leaves_the_base_where_it_was_and_says_where_the_branch_stands() {
    let r = Rig::new("merge-gate-fail");
    r.commit(&r.repo, "base.txt", "moved on\n");
    r.commit(&r.wt, "task.txt", "work\n");
    let (gate, log) = r.gate(3);
    let (base, was) = r.heads();
    let run = r.merge(&format!("merge-gate = {gate}\n"), "t1");
    assert_eq!(run.code, 1, "{} / {}", run.out, run.err);
    let code_word = if cfg!(windows) { "exit code: 3" } else { "exit status: 3" };
    assert!(run.err.contains("the gate failed") && run.err.contains(code_word), "{}", run.err);
    assert!(
        run.err.contains("main was not changed") && run.err.contains("task/t1 is rebased onto main"),
        "{}",
        run.err
    );
    assert!(!run.err.contains('\n'), "one line: {}", run.err);
    let (main, branch) = r.heads();
    assert_eq!(main, base, "the base did not move");
    assert_ne!(branch, was, "the branch was rebased before the gate");
    assert_eq!(git(&r.repo, &["rev-parse", "task/t1~1"]), base);
    assert!(run.err.contains(&branch[..9]), "{}", run.err);
    assert!(log.exists(), "the gate ran");
    assert!(!r.repo.join("task.txt").exists());
    r.no_rebase_left();

    let missing = r.merge("merge-gate = /no/such/program --x\n", "t1");
    assert_eq!(missing.code, 1);
    assert!(
        missing.err.contains("/no/such/program") && missing.err.contains("main was not changed"),
        "{}",
        missing.err
    );
    assert_eq!(r.heads().0, base);
}

#[test]
fn a_conflict_aborts_the_rebase_and_leaves_both_branches_as_they_were() {
    let r = Rig::new("merge-conflict");
    r.commit(&r.repo, "f.txt", "one\nbase\nthree\n");
    r.commit(&r.wt, "f.txt", "one\ntask\nthree\n");
    let (gate, log) = r.gate(0);
    let before = r.heads();
    let run = r.merge(&format!("merge-gate = {gate}\n"), "t1");
    assert_eq!(run.code, 1);
    assert!(run.err.contains("conflict") && run.err.contains("aborted"), "{}", run.err);
    assert!(!run.err.contains('\n'), "one line: {}", run.err);
    assert_eq!(r.heads(), before);
    assert!(!log.exists(), "the gate never ran");
    r.no_rebase_left();
}

#[test]
fn a_dirty_base_checkout_is_refused_and_nothing_runs() {
    let r = Rig::new("merge-dirty");
    r.commit(&r.wt, "task.txt", "work\n");
    std::fs::write(r.repo.join("f.txt"), "edited and not committed\n").unwrap();
    let (gate, log) = r.gate(0);
    let before = r.heads();
    let run = r.merge(&format!("merge-gate = {gate}\n"), "t1");
    assert_eq!(run.code, 1);
    assert!(run.err.contains("base worktree") && run.err.contains("uncommitted"), "{}", run.err);
    assert_eq!(r.heads(), before);
    assert!(!log.exists());
    assert_eq!(std::fs::read_to_string(r.repo.join("f.txt")).unwrap(), "edited and not committed\n");
}

#[test]
fn an_empty_merge_gate_runs_no_gate_and_the_base_is_still_fast_forwarded() {
    let r = Rig::new("merge-no-gate");
    r.commit(&r.repo, "base.txt", "moved on\n");
    r.commit(&r.wt, "task.txt", "work\n");
    let (gate, log) = r.gate(1);
    let run = r.merge(&format!("merge-gate = {gate}\nmerge-gate =\n"), "t1");
    assert_eq!(run.code, 0, "{} / {}", run.out, run.err);
    assert_eq!(r.heads().0, r.heads().1);
    assert!(!log.exists(), "the later empty line switched the gate off");
    let again = Rig::new("merge-no-line");
    again.commit(&again.wt, "task.txt", "work\n");
    assert_eq!(again.merge("", "t1").code, 0);
}

#[test]
fn an_unknown_task_and_a_task_with_nothing_to_merge_are_refused() {
    let r = Rig::new("merge-unknown");
    let before = r.heads();
    let run = r.merge("", "t9");
    assert_eq!((run.code, run.err.as_str()), (1, "no task t9"));
    let run = r.merge("", "t1");
    assert_eq!(run.code, 1);
    assert!(run.err.contains("nothing to merge"), "{}", run.err);
    assert_eq!(r.heads(), before);
}
