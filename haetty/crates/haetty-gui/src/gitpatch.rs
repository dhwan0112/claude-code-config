use std::path::Path;
use std::time::{Duration, Instant};

use haetty_cc::edit::looks_secret;
use haetty_cc::gitview::{blob_text, run_git, run_git_input, worktree_text, Limits};
use haetty_cc::similar::TextDiff;
use haetty_proto::query::{Collected, FileDiff};

const WRITE: Duration = Duration::from_secs(10);

pub type Sides = (Option<String>, Option<String>);

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

pub fn hunk_patch(path: &str, before: &str, after: &str, k: usize) -> Option<String> {
    let (before, after) = (lf(before), lf(after));
    let diff = TextDiff::configure().timeout(Duration::from_millis(500)).diff_lines(&before, &after);
    let mut unified = diff.unified_diff();
    unified.context_radius(3);
    let hunk = unified.iter_hunks().nth(k)?;
    Some(format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n{hunk}"))
}

fn whole(staged: bool) -> &'static str {
    if staged {
        "unstage the whole file: Space"
    } else {
        "stage the whole file: Space"
    }
}

pub fn refusal(path: &str, staged: bool, sides: &Sides) -> Option<String> {
    let advice = whole(staged);
    if looks_secret(path) {
        return Some(format!("credential-like file, never read: {advice}"));
    }
    let (before, after) = sides;
    let Some(after) = after else {
        return Some(format!("deleted: {advice}"));
    };
    let Some(before) = before else {
        return Some(if staged { format!("not in HEAD: {advice}") } else { format!("untracked: {advice}") });
    };
    let (index, other) = if staged { (after, before) } else { (before, after) };
    if index.contains('\r') {
        return Some(format!("CRLF in the index: {advice}"));
    }
    if other.contains('\r') {
        return Some(format!("{CRLF_IN_FILE}: {advice}"));
    }
    None
}

const CRLF_IN_FILE: &str = "CRLF in the file";

fn git_stores_lf(top: &Path, path: &str, text: &str) -> bool {
    let deadline = Instant::now() + WRITE;
    let stored = run_git(top, &["hash-object", "-w", "--", path], deadline);
    let as_lf = run_git_input(top, &["hash-object", "--no-filters", "--stdin"], lf(text).into_bytes(), deadline);
    matches!((stored, as_lf), (Ok(a), Ok(b)) if !a.is_empty() && a == b)
}

pub fn texts(top: &Path, path: &str, staged: bool) -> Result<Sides, String> {
    let l = Limits::default();
    let deadline = Instant::now() + WRITE;
    let why = |e: String| format!("{e}: {}", whole(staged));
    if staged {
        let before = blob_text(top, "HEAD", path, &l, deadline).map_err(why)?;
        let after = blob_text(top, "", path, &l, deadline).map_err(why)?;
        Ok((before, after))
    } else {
        let before = blob_text(top, "", path, &l, deadline).map_err(why)?;
        let after = worktree_text(top, path, &l).map_err(why)?;
        Ok((before, after))
    }
}

pub fn collected(top: &Path, path: &str, staged: bool) -> Result<Collected, String> {
    let t0 = Instant::now();
    let file = if looks_secret(path) {
        FileDiff { path: path.into(), before: None, after: None, why: Some("credential-like: never read".into()) }
    } else {
        match texts(top, path, staged) {
            Ok((before, after)) => FileDiff {
                path: path.into(),
                before: Some(before.unwrap_or_default()),
                after: Some(after.unwrap_or_default()),
                why: None,
            },
            Err(e) => FileDiff { path: path.into(), before: None, after: None, why: Some(e) },
        }
    };
    Ok(Collected {
        top: top.to_path_buf(),
        files: vec![file],
        changed: 1,
        elapsed: t0.elapsed(),
        ..Collected::default()
    })
}

pub fn apply_hunk(top: &Path, path: &str, staged: bool, k: usize) -> Result<(), String> {
    if looks_secret(path) {
        return Err(refusal(path, staged, &(None, None)).unwrap_or_default());
    }
    let sides = texts(top, path, staged)?;
    if let Some(r) = refusal(path, staged, &sides) {
        let only_ends = !staged && r.starts_with(CRLF_IN_FILE);
        if !only_ends || !git_stores_lf(top, path, sides.1.as_deref().unwrap_or_default()) {
            return Err(r);
        }
    }
    let (before, after) = (sides.0.unwrap_or_default(), sides.1.unwrap_or_default());
    let patch = hunk_patch(path, &before, &after, k).ok_or("no such hunk")?;
    let args: &[&str] = if staged {
        &["apply", "--cached", "-R", "--whitespace=nowarn", "-"]
    } else {
        &["apply", "--cached", "--whitespace=nowarn", "-"]
    };
    run_git_input(top, args, patch.into_bytes(), Instant::now() + WRITE).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gitrepos;
    use crate::gitview::tests::{repo, sh};
    use std::path::PathBuf;

    fn hunk_count(before: &str, after: &str) -> usize {
        let (before, after) = (lf(before), lf(after));
        let diff = TextDiff::configure().timeout(Duration::from_millis(500)).diff_lines(&before, &after);
        let mut unified = diff.unified_diff();
        unified.context_radius(3);
        unified.iter_hunks().count()
    }

    fn lines(n: usize) -> String {
        (1..=n).map(|i| format!("line {i}\n")).collect()
    }

    fn two_hunks() -> (String, String) {
        let before = lines(30);
        let after = before.replace("line 3\n", "three\n").replace("line 27\n", "twenty-seven\n");
        (before, after)
    }

    fn cached(top: &Path) -> String {
        let out = run_git(top, &["diff", "--cached", "--no-color"], Instant::now() + WRITE).unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    fn identity(top: &Path) {
        assert!(sh(top, &["config", "user.name", "t"]));
        assert!(sh(top, &["config", "user.email", "t@example.invalid"]));
        assert!(sh(top, &["config", "commit.gpgsign", "false"]));
    }

    fn with_file(name: &str, committed: &str, now: &str) -> Option<PathBuf> {
        let r = repo(name)?;
        identity(&r);
        std::fs::write(r.join("f.txt"), committed).unwrap();
        assert!(sh(&r, &["add", "f.txt"]) && sh(&r, &["commit", "-qm", "base"]));
        std::fs::write(r.join("f.txt"), now).unwrap();
        Some(r)
    }

    #[test]
    fn the_patch_of_one_hunk_has_git_headers_and_only_that_hunk() {
        let (b, a) = two_hunks();
        assert_eq!(hunk_count(&b, &a), 2);
        let p = hunk_patch("f.txt", &b, &a, 1).unwrap();
        assert!(p.starts_with("diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -24,7 +24,7 @@\n"), "{p}");
        assert!(p.contains("-line 27\n+twenty-seven\n") && !p.contains("three"), "{p}");
        assert!(hunk_patch("f.txt", &b, &a, 2).is_none());
        assert!(hunk_patch("f.txt", &b, &b, 0).is_none());
    }

    #[test]
    fn a_missing_final_newline_keeps_git_s_hint() {
        let p = hunk_patch("f.txt", "a\nb", "a\nc", 0).unwrap();
        assert!(p.contains("-b\n\\ No newline at end of file\n+c\n\\ No newline at end of file\n"), "{p}");
    }

    #[test]
    fn refusals_name_the_whole_file_key() {
        let t = |s: &str| Some(s.to_string());
        let r = |path: &str, staged, b: Option<String>, a: Option<String>| refusal(path, staged, &(b, a));
        assert_eq!(r("f", false, None, t("x")).unwrap(), "untracked: stage the whole file: Space");
        assert_eq!(r("f", true, None, t("x")).unwrap(), "not in HEAD: unstage the whole file: Space");
        assert_eq!(r("f", false, t("x"), None).unwrap(), "deleted: stage the whole file: Space");
        assert_eq!(r("f", false, t("a\r\n"), t("b\n")).unwrap(), "CRLF in the index: stage the whole file: Space");
        assert_eq!(r("f", true, t("a\n"), t("b\r\n")).unwrap(), "CRLF in the index: unstage the whole file: Space");
        assert_eq!(r("f", false, t("a\n"), t("b\r\n")).unwrap(), "CRLF in the file: stage the whole file: Space");
        assert!(r(".env", false, t("a\n"), t("b\n")).unwrap().starts_with("credential-like file, never read"));
        assert!(r("f", false, t("a\n"), t("b\n")).is_none());
    }

    #[test]
    fn one_of_two_hunks_is_staged_and_unstaged_again() {
        let (b, a) = two_hunks();
        let Some(r) = with_file("gp-two-hunks", &b, &a) else { return };
        apply_hunk(&r, "f.txt", false, 1).unwrap();
        let staged = cached(&r);
        assert!(staged.contains("-line 27\n+twenty-seven\n"), "{staged}");
        assert!(!staged.contains("three"), "{staged}");
        assert_eq!(staged.matches("\n@@ ").count(), 1, "{staged}");
        let left = collected(&r, "f.txt", false).unwrap();
        let f = &left.files[0];
        assert_eq!(hunk_count(f.before.as_deref().unwrap(), f.after.as_deref().unwrap()), 1);
        apply_hunk(&r, "f.txt", true, 0).unwrap();
        assert_eq!(cached(&r), "");
        assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), a);
    }

    #[test]
    fn the_first_hunk_goes_alone_and_the_second_follows() {
        let (b, a) = two_hunks();
        let Some(r) = with_file("gp-first-hunk", &b, &a) else { return };
        apply_hunk(&r, "f.txt", false, 0).unwrap();
        let staged = cached(&r);
        assert!(staged.contains("-line 3\n+three\n") && !staged.contains("twenty"), "{staged}");
        apply_hunk(&r, "f.txt", false, 0).unwrap();
        let staged = cached(&r);
        assert!(staged.contains("three") && staged.contains("twenty-seven"), "{staged}");
        assert_eq!(hunk_count(&texts(&r, "f.txt", false).unwrap().0.unwrap(), &a), 0);
    }

    #[test]
    fn a_file_without_a_final_newline_stages_a_hunk() {
        let Some(r) = with_file("gp-no-newline", "a\nb", "a\nc") else { return };
        apply_hunk(&r, "f.txt", false, 0).unwrap();
        let staged = cached(&r);
        assert!(staged.contains("-b\n\\ No newline at end of file\n+c\n\\ No newline at end of file"), "{staged}");
        apply_hunk(&r, "f.txt", true, 0).unwrap();
        assert_eq!(cached(&r), "");
    }

    #[test]
    fn untracked_deleted_crlf_and_secret_files_are_refused_and_nothing_is_staged() {
        let Some(r) = with_file("gp-refusals", "a\nb\n", "a\nc\n") else { return };
        std::fs::write(r.join("new.txt"), "n\n").unwrap();
        let e = apply_hunk(&r, "new.txt", false, 0).unwrap_err();
        assert_eq!(e, "untracked: stage the whole file: Space");
        std::fs::write(r.join(".env"), "KEY=1\n").unwrap();
        assert!(apply_hunk(&r, ".env", false, 0).unwrap_err().starts_with("credential-like"));
        std::fs::remove_file(r.join("f.txt")).unwrap();
        assert_eq!(apply_hunk(&r, "f.txt", false, 0).unwrap_err(), "deleted: stage the whole file: Space");
        assert_eq!(cached(&r), "");
        let Some(c) = with_file("gp-crlf", "a\r\nb\r\n", "a\r\nc\r\n") else { return };
        assert!(sh(&c, &["config", "core.autocrlf", "false"]));
        let e = apply_hunk(&c, "f.txt", false, 0).unwrap_err();
        assert!(e.starts_with("CRLF in the index"), "{e}");
        assert_eq!(cached(&c), "");
    }

    fn crlf_file(name: &str, autocrlf: &str) -> Option<(PathBuf, String)> {
        let (b, a) = two_hunks();
        let r = with_file(name, &b, &a)?;
        assert!(sh(&r, &["config", "core.autocrlf", autocrlf]));
        let now = a.replace('\n', "\r\n");
        std::fs::write(r.join("f.txt"), &now).unwrap();
        Some((r, now))
    }

    #[test]
    fn one_hunk_of_a_crlf_file_is_staged_where_git_stores_lf_anyway() {
        for (name, autocrlf) in [("gp-autocrlf-true", "true"), ("gp-autocrlf-input", "input")] {
            let Some((r, now)) = crlf_file(name, autocrlf) else { return };
            apply_hunk(&r, "f.txt", false, 1).unwrap();
            let staged = cached(&r);
            assert!(staged.contains("-line 27\n+twenty-seven\n") && !staged.contains("three"), "{staged}");
            assert!(!staged.contains('\r'), "{staged:?}");
            assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), now, "the file itself stays as it is");
            apply_hunk(&r, "f.txt", false, 0).unwrap();
            let index = run_git(&r, &["rev-parse", ":f.txt"], Instant::now() + WRITE).unwrap();
            assert!(sh(&r, &["add", "f.txt"]));
            let whole = run_git(&r, &["rev-parse", ":f.txt"], Instant::now() + WRITE).unwrap();
            assert_eq!(index, whole, "both hunks one by one store what the whole file does");
        }
    }

    #[test]
    fn one_hunk_of_a_crlf_file_is_refused_where_git_would_store_the_crlf() {
        let Some((r, _)) = crlf_file("gp-autocrlf-false", "false") else { return };
        assert_eq!(apply_hunk(&r, "f.txt", false, 1).unwrap_err(), "CRLF in the file: stage the whole file: Space");
        assert_eq!(cached(&r), "");
        std::fs::write(r.join(".gitattributes"), "*.txt text=auto\n").unwrap();
        apply_hunk(&r, "f.txt", false, 1).unwrap();
        assert!(cached(&r).contains("+twenty-seven\n"));
    }

    #[test]
    fn one_hunk_is_refused_where_safecrlf_refuses_the_file() {
        for (name, autocrlf, mixed) in
            [("gp-safe-input", "input", false), ("gp-safe-mixed", "true", true), ("gp-safe-mixed-input", "input", true)]
        {
            let Some((r, now)) = crlf_file(name, autocrlf) else { return };
            assert!(sh(&r, &["config", "core.safecrlf", "true"]));
            if mixed {
                std::fs::write(r.join("f.txt"), now.replacen("\r\n", "\n", 10)).unwrap();
            }
            assert_eq!(apply_hunk(&r, "f.txt", false, 1).unwrap_err(), "CRLF in the file: stage the whole file: Space");
            assert_eq!(cached(&r), "");
            assert!(gitrepos::stage_file(&r, "f.txt").is_err(), "{name}: git refuses the whole file too");
        }
        let Some((r, _)) = crlf_file("gp-safe-true", "true") else { return };
        assert!(sh(&r, &["config", "core.safecrlf", "true"]));
        apply_hunk(&r, "f.txt", false, 1).unwrap();
        assert!(cached(&r).contains("+twenty-seven\n"), "nothing is lost there, so git takes it");
    }

    #[test]
    fn mixed_line_ends_and_attributes_follow_what_git_would_store() {
        for (name, autocrlf, attributes, mixed, taken) in [
            ("gp-mixed-true", "true", "", true, true),
            ("gp-mixed-false", "false", "", true, false),
            ("gp-minus-text", "true", "*.txt -text\n", false, false),
            ("gp-eol-crlf", "false", "*.txt eol=crlf\n", false, true),
        ] {
            let Some((r, now)) = crlf_file(name, autocrlf) else { return };
            let now = if mixed { now.replacen("\r\n", "\n", 10) } else { now };
            std::fs::write(r.join("f.txt"), &now).unwrap();
            std::fs::write(r.join(".gitattributes"), attributes).unwrap();
            let done = apply_hunk(&r, "f.txt", false, 1);
            assert_eq!(done.is_ok(), taken, "{name}: {done:?}");
            assert_eq!(cached(&r).contains("+twenty-seven\n"), taken, "{name}");
            assert!(!cached(&r).contains('\r') && !cached(&r).contains("+three"), "{name}");
            assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), now, "{name}: the file itself stays");
        }
    }

    #[test]
    fn unstaging_a_hunk_of_a_new_file_is_refused() {
        let Some(r) = repo("gp-not-in-head") else { return };
        identity(&r);
        std::fs::write(r.join("a.txt"), "x\n").unwrap();
        assert!(sh(&r, &["add", "a.txt"]));
        let e = apply_hunk(&r, "a.txt", true, 0).unwrap_err();
        assert_eq!(e, "not in HEAD: unstage the whole file: Space");
        assert!(cached(&r).contains("+x"));
    }

    #[test]
    fn whole_files_are_staged_and_unstaged_also_before_the_first_commit() {
        let Some(r) = repo("gp-whole-file") else { return };
        identity(&r);
        std::fs::write(r.join("a b.txt"), "x\n").unwrap();
        std::fs::write(r.join("c.txt"), "y\n").unwrap();
        gitrepos::stage_file(&r, "a b.txt").unwrap();
        let list = gitrepos::changes(&r).unwrap();
        assert!(list.iter().any(|c| c.path == "a b.txt" && c.index == 'A' && c.worktree == ' '), "{list:?}");
        assert!(list.iter().any(|c| c.path == "c.txt" && c.index == '?'), "{list:?}");
        gitrepos::unstage_file(&r, "a b.txt").unwrap();
        assert_eq!(cached(&r), "");
        gitrepos::stage_all(&r).unwrap();
        assert!(cached(&r).contains("+y") && cached(&r).contains("+x"));
        gitrepos::unstage_all(&r).unwrap();
        assert_eq!(cached(&r), "");
        assert!(gitrepos::changes(&r).unwrap().iter().all(|c| c.index == '?'));
        gitrepos::stage_all(&r).unwrap();
        assert!(sh(&r, &["commit", "-qm", "first"]));
        std::fs::write(r.join("c.txt"), "y\nz\n").unwrap();
        gitrepos::stage_file(&r, "c.txt").unwrap();
        assert!(cached(&r).contains("+z"));
        gitrepos::unstage_file(&r, "c.txt").unwrap();
        assert_eq!(cached(&r), "");
        gitrepos::stage_file(&r, "c.txt").unwrap();
        gitrepos::unstage_all(&r).unwrap();
        assert_eq!(cached(&r), "");
        std::fs::remove_file(r.join("a b.txt")).unwrap();
        gitrepos::stage_file(&r, "a b.txt").unwrap();
        assert!(cached(&r).contains("deleted file"), "{}", cached(&r));
    }

    #[test]
    fn a_commit_takes_its_message_from_stdin_and_an_amend_changes_only_what_was_asked() {
        let Some(r) = repo("gp-commit") else { return };
        identity(&r);
        std::fs::write(r.join("a.txt"), "x\n").unwrap();
        gitrepos::stage_all(&r).unwrap();
        let short = gitrepos::commit(&r, "Add a: first line \"quoted\"").unwrap();
        assert!(!short.is_empty());
        assert_eq!(gitrepos::head_message(&r).unwrap(), "Add a: first line \"quoted\"\n\n");
        let long = "Subject\n\nBody line one.\nBody line two.\n";
        std::fs::write(r.join("a.txt"), "x\ny\n").unwrap();
        gitrepos::stage_all(&r).unwrap();
        assert!(gitrepos::commit(&r, long).is_ok());
        assert_eq!(gitrepos::head_message(&r).unwrap().lines().next(), Some("Subject"));
        let before = gitrepos::head_message(&r).unwrap();
        gitrepos::amend(&r, "Subject", true).unwrap();
        assert_eq!(gitrepos::head_message(&r).unwrap(), before);
        gitrepos::amend(&r, "A new subject", false).unwrap();
        assert_eq!(gitrepos::head_message(&r).unwrap().trim_end(), "A new subject\n\nBody line one.\nBody line two.");
        let count = run_git(&r, &["rev-list", "--count", "HEAD"], Instant::now() + WRITE).unwrap();
        assert_eq!(String::from_utf8_lossy(&count).trim(), "2");
    }

    #[test]
    fn an_empty_commit_fails_with_git_s_own_line_and_the_amend_message_keeps_the_body() {
        let Some(r) = repo("gp-nothing") else { return };
        identity(&r);
        assert!(gitrepos::commit(&r, "nothing").is_err());
        assert_eq!(gitrepos::amend_message("S", "Old\n\nB1\nB2\n\n"), "S\n\nB1\nB2\n");
        assert_eq!(gitrepos::amend_message("S", "Old\n"), "S\n");
    }
}
