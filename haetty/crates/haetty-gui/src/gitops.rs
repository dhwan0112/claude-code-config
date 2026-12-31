use std::path::Path;
use std::time::{Duration, Instant};

use haetty_cc::gitview::{run_git, run_git_env};

const QUICK: Duration = Duration::from_secs(5);
const LONG: Duration = Duration::from_secs(120);
const QUIET: [(&str, &str); 2] = [("GIT_EDITOR", "true"), ("GIT_MERGE_AUTOEDIT", "no")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Merge,
    Rebase,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PushPlan {
    Tracked { args: Vec<String> },
    NeedsUpstream { remote: String, branch: String, args: Vec<String> },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Conflicts(usize),
    Refused(String),
}

fn text(top: &Path, args: &[&str]) -> Result<String, String> {
    let out = run_git(top, args, Instant::now() + QUICK)?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

fn exists(top: &Path, what: &str) -> bool {
    match text(top, &["rev-parse", "--git-path", what]) {
        Ok(p) if !p.is_empty() => top.join(p).exists(),
        _ => false,
    }
}

pub fn in_progress(top: &Path) -> Option<Op> {
    if exists(top, "MERGE_HEAD") {
        Some(Op::Merge)
    } else if exists(top, "rebase-merge") || exists(top, "rebase-apply") {
        Some(Op::Rebase)
    } else {
        None
    }
}

fn current_branch(top: &Path) -> Result<String, String> {
    match text(top, &["symbolic-ref", "--short", "-q", "HEAD"]) {
        Ok(b) if !b.is_empty() => Ok(b),
        _ => Err("detached HEAD".into()),
    }
}

fn config(top: &Path, key: &str) -> Option<String> {
    text(top, &["config", "--get", key]).ok().filter(|v| !v.is_empty())
}

fn upstream(top: &Path, branch: &str) -> Option<(String, String)> {
    let remote = config(top, &format!("branch.{branch}.remote"))?;
    let merge = config(top, &format!("branch.{branch}.merge"))?;
    let name = merge.strip_prefix("refs/heads/").unwrap_or(&merge).to_string();
    Some((remote, name))
}

pub fn push_plan(top: &Path) -> Result<PushPlan, String> {
    let branch = current_branch(top)?;
    let remotes: Vec<String> =
        text(top, &["remote"])?.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    if remotes.is_empty() {
        return Err("no remotes".into());
    }
    if let Some((remote, name)) = upstream(top, &branch) {
        let spec = format!("{branch}:{name}");
        return Ok(PushPlan::Tracked { args: vec!["push".into(), remote, spec] });
    }
    let remote = match remotes.as_slice() {
        [only] => only.clone(),
        many if many.iter().any(|r| r == "origin") => "origin".to_string(),
        _ => return Err("several remotes and no origin".into()),
    };
    let args = vec!["push".into(), "-u".into(), remote.clone(), branch.clone()];
    Ok(PushPlan::NeedsUpstream { remote, branch, args })
}

pub fn pull_args(top: &Path) -> Result<Vec<String>, String> {
    let branch = current_branch(top)?;
    upstream(top, &branch).ok_or("no upstream")?;
    Ok(vec!["pull".into(), "--ff-only".into()])
}

pub fn unmerged(top: &Path) -> Result<Vec<String>, String> {
    let out = run_git(top, &["diff", "--name-only", "--diff-filter=U", "-z"], Instant::now() + QUICK)?;
    Ok(String::from_utf8_lossy(&out).split('\0').filter(|p| !p.is_empty()).map(String::from).collect())
}

fn strip_git(e: String, verb: &str) -> String {
    e.strip_prefix(&format!("git {verb}: ")).map(String::from).unwrap_or(e)
}

fn outcome(top: &Path, r: Result<Vec<u8>, String>, verb: &str) -> Outcome {
    match r {
        Ok(_) => Outcome::Done,
        Err(e) => match unmerged(top) {
            Ok(files) if !files.is_empty() => Outcome::Conflicts(files.len()),
            _ if e == "time limit" && in_progress(top).is_some() => {
                Outcome::Refused("time limit; the operation may still be open: x".into())
            }
            _ => Outcome::Refused(strip_git(e, verb)),
        },
    }
}

fn plain_name(name: &str) -> Result<(), Outcome> {
    if name.is_empty() || name.starts_with('-') {
        Err(Outcome::Refused("not a branch name".into()))
    } else {
        Ok(())
    }
}

const OPEN: &str = "a merge or rebase is already open";

pub fn merge(top: &Path, branch: &str) -> Outcome {
    if let Err(o) = plain_name(branch) {
        return o;
    }
    if in_progress(top).is_some() {
        return Outcome::Refused(OPEN.into());
    }
    let r = run_git_env(top, &["merge", "--no-edit", branch], &QUIET, Instant::now() + LONG);
    outcome(top, r, "merge")
}

pub fn rebase(top: &Path, onto: &str) -> Outcome {
    if let Err(o) = plain_name(onto) {
        return o;
    }
    if in_progress(top).is_some() {
        return Outcome::Refused(OPEN.into());
    }
    let r = run_git_env(top, &["rebase", onto], &QUIET, Instant::now() + LONG);
    outcome(top, r, "rebase")
}

pub fn abort(top: &Path, op: Op) -> Result<(), String> {
    let (verb, args) = match op {
        Op::Merge => ("merge", ["merge", "--abort"]),
        Op::Rebase => ("rebase", ["rebase", "--abort"]),
    };
    run_git_env(top, &args, &QUIET, Instant::now() + LONG).map(|_| ()).map_err(|e| strip_git(e, verb))
}

pub fn continue_op(top: &Path, op: Op) -> Outcome {
    match unmerged(top) {
        Ok(files) if !files.is_empty() => {
            return Outcome::Refused(format!("{} file(s) still in conflict", files.len()))
        }
        Err(e) => return Outcome::Refused(e),
        Ok(_) => {}
    }
    let (verb, args): (&str, &[&str]) = match op {
        Op::Merge => ("commit", &["commit", "--no-edit"]),
        Op::Rebase => ("rebase", &["rebase", "--continue"]),
    };
    let r = run_git_env(top, args, &QUIET, Instant::now() + LONG);
    outcome(top, r, verb)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitview::tests::{repo, sh};
    use std::path::PathBuf;

    fn put(top: &Path, name: &str, body: &str) {
        std::fs::write(top.join(name), body).unwrap();
    }

    fn commit(top: &Path, name: &str, body: &str, msg: &str) {
        put(top, name, body);
        assert!(sh(top, &["add", "--", name]));
        assert!(sh(top, &["commit", "-q", "-m", msg]));
    }

    fn rev(top: &Path, what: &str) -> String {
        text(top, &["rev-parse", what]).unwrap()
    }

    fn who(top: &Path) {
        assert!(sh(top, &["config", "user.name", "t"]));
        assert!(sh(top, &["config", "user.email", "t@example.invalid"]));
        assert!(sh(top, &["config", "commit.gpgsign", "false"]));
    }

    fn quiet(top: &Path, name: &str) -> Option<PathBuf> {
        let r = repo(name)?;
        who(&r);
        commit(&r, "f.txt", "one\ntwo\nthree\n", "base");
        let _ = top;
        Some(r)
    }

    fn clashing(name: &str) -> Option<PathBuf> {
        let r = quiet(Path::new(""), name)?;
        assert!(sh(&r, &["checkout", "-q", "-b", "side"]));
        commit(&r, "f.txt", "one\nSIDE\nthree\n", "side");
        assert!(sh(&r, &["checkout", "-q", "main"]));
        commit(&r, "f.txt", "one\nMAIN\nthree\n", "main");
        Some(r)
    }

    fn with_remote(name: &str) -> Option<(PathBuf, PathBuf)> {
        let r = quiet(Path::new(""), name)?;
        let bare = r.parent()?.join("origin.git");
        assert!(sh(r.parent()?, &["init", "-q", "--bare", "-b", "main", bare.to_str()?]));
        assert!(sh(&r, &["remote", "add", "origin", bare.to_str()?]));
        Some((r, bare))
    }

    #[test]
    fn a_branch_with_an_upstream_pushes_to_it_and_pulls_fast_forward_only() {
        let Some((r, bare)) = with_remote("g3o-tracked") else { return };
        assert!(sh(&r, &["push", "-q", "-u", "origin", "main"]));
        assert_eq!(
            push_plan(&r),
            Ok(PushPlan::Tracked { args: vec!["push".into(), "origin".into(), "main:main".into()] })
        );
        assert_eq!(pull_args(&r), Ok(vec!["pull".into(), "--ff-only".into()]));
        assert_eq!(rev(&bare, "main"), rev(&r, "HEAD"));
    }

    #[test]
    fn an_upstream_with_another_name_keeps_that_name() {
        let Some((r, _)) = with_remote("g3o-renamed") else { return };
        assert!(sh(&r, &["checkout", "-q", "-b", "work"]));
        assert!(sh(&r, &["push", "-q", "origin", "work:topic"]));
        assert!(sh(&r, &["config", "branch.work.remote", "origin"]));
        assert!(sh(&r, &["config", "branch.work.merge", "refs/heads/topic"]));
        assert_eq!(
            push_plan(&r),
            Ok(PushPlan::Tracked { args: vec!["push".into(), "origin".into(), "work:topic".into()] })
        );
    }

    #[test]
    fn a_branch_without_an_upstream_asks_with_the_only_remote_or_origin() {
        let Some((r, _)) = with_remote("g3o-noup") else { return };
        let want = PushPlan::NeedsUpstream {
            remote: "origin".into(),
            branch: "main".into(),
            args: vec!["push".into(), "-u".into(), "origin".into(), "main".into()],
        };
        assert_eq!(push_plan(&r), Ok(want.clone()));
        assert_eq!(pull_args(&r), Err("no upstream".into()));
        assert!(sh(&r, &["remote", "add", "zed", "/nonexistent/zed.git"]));
        assert_eq!(push_plan(&r), Ok(want));
        assert!(sh(&r, &["remote", "rename", "origin", "alpha"]));
        assert_eq!(push_plan(&r), Err("several remotes and no origin".into()));
    }

    #[test]
    fn the_only_remote_is_used_whatever_its_name() {
        let Some((r, _)) = with_remote("g3o-onlyone") else { return };
        assert!(sh(&r, &["remote", "rename", "origin", "up"]));
        match push_plan(&r) {
            Ok(PushPlan::NeedsUpstream { remote, .. }) => assert_eq!(remote, "up"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn no_remote_and_a_detached_head_are_refused() {
        let Some(r) = quiet(Path::new(""), "g3o-none") else { return };
        assert_eq!(push_plan(&r), Err("no remotes".into()));
        assert!(sh(&r, &["checkout", "-q", "--detach"]));
        assert_eq!(push_plan(&r), Err("detached HEAD".into()));
        assert_eq!(pull_args(&r), Err("detached HEAD".into()));
    }

    #[test]
    fn a_clean_merge_is_done_without_an_open_operation() {
        let Some(r) = quiet(Path::new(""), "g3o-clean") else { return };
        assert!(sh(&r, &["checkout", "-q", "-b", "side"]));
        commit(&r, "g.txt", "g\n", "g");
        assert!(sh(&r, &["checkout", "-q", "main"]));
        commit(&r, "h.txt", "h\n", "h");
        assert_eq!(merge(&r, "side"), Outcome::Done);
        assert_eq!(in_progress(&r), None);
        assert!(r.join("g.txt").exists());
        assert_eq!(text(&r, &["rev-list", "--parents", "-n1", "HEAD"]).unwrap().split(' ').count(), 3);
    }

    #[test]
    fn a_conflicting_merge_stays_open_and_abort_restores_everything() {
        let Some(r) = clashing("g3o-merge-abort") else { return };
        assert!(sh(&r, &["config", "core.autocrlf", "false"]));
        let before = rev(&r, "HEAD");
        let file = std::fs::read_to_string(r.join("f.txt")).unwrap();
        assert_eq!(merge(&r, "side"), Outcome::Conflicts(1));
        assert_eq!(in_progress(&r), Some(Op::Merge));
        assert_eq!(unmerged(&r), Ok(vec!["f.txt".to_string()]));
        assert!(std::fs::read_to_string(r.join("f.txt")).unwrap().contains("<<<<<<<"));
        assert!(matches!(continue_op(&r, Op::Merge), Outcome::Refused(m) if m.contains("still in conflict")));
        assert_eq!(abort(&r, Op::Merge), Ok(()));
        assert_eq!(in_progress(&r), None);
        assert_eq!(rev(&r, "HEAD"), before);
        assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), file);
    }

    #[test]
    fn a_resolved_merge_continues_into_a_merge_commit() {
        let Some(r) = clashing("g3o-merge-go") else { return };
        assert_eq!(merge(&r, "side"), Outcome::Conflicts(1));
        put(&r, "f.txt", "one\nBOTH\nthree\n");
        assert!(sh(&r, &["add", "--", "f.txt"]));
        assert_eq!(unmerged(&r), Ok(vec![]));
        assert_eq!(continue_op(&r, Op::Merge), Outcome::Done);
        assert_eq!(in_progress(&r), None);
        assert_eq!(text(&r, &["rev-list", "--parents", "-n1", "HEAD"]).unwrap().split(' ').count(), 3);
        assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), "one\nBOTH\nthree\n");
    }

    #[test]
    fn a_conflicting_rebase_stays_open_and_abort_restores_the_branch() {
        let Some(r) = clashing("g3o-rebase-abort") else { return };
        assert!(sh(&r, &["config", "core.autocrlf", "false"]));
        assert!(sh(&r, &["checkout", "-q", "side"]));
        let before = rev(&r, "HEAD");
        assert_eq!(rebase(&r, "main"), Outcome::Conflicts(1));
        assert_eq!(in_progress(&r), Some(Op::Rebase));
        assert_eq!(abort(&r, Op::Rebase), Ok(()));
        assert_eq!(in_progress(&r), None);
        assert_eq!(rev(&r, "HEAD"), before);
        assert_eq!(text(&r, &["symbolic-ref", "--short", "HEAD"]).unwrap(), "side");
        assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), "one\nSIDE\nthree\n");
    }

    #[test]
    fn a_resolved_rebase_continues_to_the_end() {
        let Some(r) = clashing("g3o-rebase-go") else { return };
        assert!(sh(&r, &["checkout", "-q", "side"]));
        assert_eq!(rebase(&r, "main"), Outcome::Conflicts(1));
        assert!(matches!(continue_op(&r, Op::Rebase), Outcome::Refused(_)));
        put(&r, "f.txt", "one\nBOTH\nthree\n");
        assert!(sh(&r, &["add", "--", "f.txt"]));
        assert_eq!(continue_op(&r, Op::Rebase), Outcome::Done);
        assert_eq!(in_progress(&r), None);
        assert_eq!(text(&r, &["symbolic-ref", "--short", "HEAD"]).unwrap(), "side");
        assert_eq!(rev(&r, "HEAD~1"), rev(&r, "main"));
        assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), "one\nBOTH\nthree\n");
    }

    #[test]
    fn a_refused_merge_gives_its_reason_and_not_git_s_line_end_warning() {
        let Some(r) = clashing("g3o-dirty-autocrlf") else { return };
        assert!(sh(&r, &["config", "core.autocrlf", "true"]));
        put(&r, "f.txt", "one\nLOCAL\nthree\n");
        match merge(&r, "side") {
            Outcome::Refused(m) => assert!(m.contains("local changes") && !m.contains("warning"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_merge_over_local_changes_is_refused_with_gits_line_and_nothing_stays_open() {
        let Some(r) = clashing("g3o-dirty") else { return };
        assert!(sh(&r, &["config", "core.autocrlf", "false"]));
        put(&r, "f.txt", "one\nLOCAL\nthree\n");
        match merge(&r, "side") {
            Outcome::Refused(m) => assert!(m.contains("local changes"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(in_progress(&r), None);
        assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), "one\nLOCAL\nthree\n");
    }

    #[test]
    fn an_unknown_branch_and_an_option_lookalike_are_refused() {
        let Some(r) = quiet(Path::new(""), "g3o-unknown") else { return };
        assert!(matches!(merge(&r, "nope"), Outcome::Refused(_)));
        assert!(matches!(rebase(&r, "nope"), Outcome::Refused(_)));
        assert_eq!(merge(&r, "--abort"), Outcome::Refused("not a branch name".into()));
        assert_eq!(rebase(&r, ""), Outcome::Refused("not a branch name".into()));
    }

    #[test]
    fn merge_and_rebase_refuse_while_an_operation_is_open() {
        let Some(r) = clashing("g3o-already-open") else { return };
        assert_eq!(merge(&r, "side"), Outcome::Conflicts(1));
        let want = Outcome::Refused("a merge or rebase is already open".into());
        assert_eq!(merge(&r, "side"), want);
        assert_eq!(rebase(&r, "side"), want);
        assert_eq!(in_progress(&r), Some(Op::Merge));
    }

    #[test]
    fn a_time_limit_reports_conflicts_or_a_possibly_open_operation() {
        let Some(r) = clashing("g3o-time-limit") else { return };
        assert_eq!(outcome(&r, Err("time limit".into()), "merge"), Outcome::Refused("time limit".into()));
        assert_eq!(merge(&r, "side"), Outcome::Conflicts(1));
        assert_eq!(outcome(&r, Err("time limit".into()), "merge"), Outcome::Conflicts(1));
        put(&r, "f.txt", "one\nBOTH\nthree\n");
        assert!(sh(&r, &["add", "--", "f.txt"]));
        assert_eq!(
            outcome(&r, Err("time limit".into()), "merge"),
            Outcome::Refused("time limit; the operation may still be open: x".into())
        );
    }
}
