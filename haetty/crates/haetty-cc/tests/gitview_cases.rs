//! The git views (stage R3's answers to a remote tab) with what a Windows machine and odd names give them: names
//! with spaces and Hangul, a rename in the index, CRLF working trees, a repository without a commit, a repository
//! git refuses as owned by someone else, no git at all, and a git that does not end. One test function: it sets
//! `PATH` and git's own variables for this process.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_cc::gitview::{find_top, head, summary, tree, Limits};

fn git(dir: &Path, args: &[&str]) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn must(dir: &Path, args: &[&str]) {
    assert!(git(dir, args), "git {args:?} in {}", dir.display());
}

fn write(p: &Path, s: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

fn new_repo(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    must(dir, &["init", "-q", "-b", "main"]);
    find_top(dir).unwrap().0
}

fn full(top: &Path, rel: &str) -> String {
    top.join(rel).to_string_lossy().into_owned()
}

fn sorted(mut v: Vec<(String, u64, u64)>) -> Vec<(String, u64, u64)> {
    v.sort();
    v
}

#[cfg(unix)]
fn names_windows_forbids(top: &Path) -> Vec<(String, u64, u64)> {
    write(&top.join("tab\there.txt"), b"x\n");
    write(&top.join("quote\"d.txt"), b"x\n");
    must(top, &["add", "tab\there.txt", "quote\"d.txt"]);
    vec![(full(top, "tab\there.txt"), 1, 0), (full(top, "quote\"d.txt"), 1, 0)]
}

#[cfg(windows)]
fn names_windows_forbids(_top: &Path) -> Vec<(String, u64, u64)> {
    vec![]
}

#[test]
fn git_views_with_odd_names_line_endings_and_a_git_that_fails() {
    std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    std::env::set_var("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" });
    if !Command::new("git").arg("--version").stdout(Stdio::null()).status().is_ok_and(|s| s.success()) {
        eprintln!("git is not installed: nothing to check");
        return;
    }
    let dir = haetty_testkit::run_dir("gitview-cases");
    let l = Limits::default();

    let top = new_repo(&dir.join("저장소 repo"));
    write(&top.join("old.txt"), b"1\n2\n3\n");
    write(&top.join("한 글/파일 이름.txt"), b"a\nb\n");
    must(&top, &["add", "."]);
    must(&top, &["commit", "-qm", "one"]);
    std::fs::create_dir_all(top.join("sub")).unwrap();
    must(&top, &["mv", "old.txt", "sub/moved.txt"]);
    write(&top.join("한 글/파일 이름.txt"), b"a\nB\n");
    let mut want = vec![
        (full(&top, "old.txt"), 0, 3),
        (full(&top, "sub/moved.txt"), 3, 0),
        (full(&top, "한 글/파일 이름.txt"), 1, 1),
    ];
    want.extend(names_windows_forbids(&top));
    let (sum, branch) = summary(&top);
    assert_eq!(branch.as_deref(), Some("main"));
    assert_eq!(sorted(sum.files.clone()), sorted(want), "a rename is two files, names are not quoted");
    let t = tree(&top.to_string_lossy(), &l).unwrap();
    let names: Vec<&str> = t.files.iter().map(|f| f.path.as_str()).collect();
    assert!(names.contains(&"한 글/파일 이름.txt"), "{names:?}");
    let h = head(&full(&top, "한 글/파일 이름.txt"), &l).unwrap();
    assert_eq!((h.files[0].before.as_deref(), h.files[0].after.as_deref()), (Some("a\nb\n"), Some("a\nB\n")));

    let crlf = new_repo(&dir.join("crlf"));
    must(&crlf, &["config", "core.autocrlf", "true"]);
    write(&crlf.join("a.txt"), b"one\ntwo\nthree\n");
    write(&crlf.join("kept.txt"), b"x\r\ny\r\n");
    must(&crlf, &["add", "."]);
    must(&crlf, &["commit", "-qm", "one"]);
    std::fs::remove_file(crlf.join("a.txt")).unwrap();
    must(&crlf, &["checkout", "--", "a.txt"]);
    assert_eq!(std::fs::read(crlf.join("a.txt")).unwrap(), b"one\r\ntwo\r\nthree\r\n", "autocrlf checks out CRLF");
    write(&crlf.join("a.txt"), b"one\r\nTWO\r\nthree\r\n");
    let (sum, _) = summary(&crlf);
    assert_eq!(sum.files, [(full(&crlf, "a.txt"), 1, 1)], "git counts one line");
    let h = head(&full(&crlf, "a.txt"), &l).unwrap();
    assert_eq!(
        (h.files[0].before.as_deref(), h.files[0].after.as_deref()),
        (Some("one\ntwo\nthree\n"), Some("one\r\nTWO\r\nthree\r\n")),
        "HEAD's blob as stored, the working tree's file as it is: the diff view compares them without CR"
    );
    must(&crlf, &["config", "core.autocrlf", "false"]);
    write(&crlf.join("raw.txt"), b"p\r\nq\r\n");
    must(&crlf, &["add", "raw.txt"]);
    must(&crlf, &["commit", "-qm", "two"]);
    write(&crlf.join("raw.txt"), b"p\r\nQ\r\n");
    let h = head(&full(&crlf, "raw.txt"), &l).unwrap();
    assert_eq!((h.files[0].before.as_deref(), h.files[0].after.as_deref()), (Some("p\r\nq\r\n"), Some("p\r\nQ\r\n")));

    let unborn = new_repo(&dir.join("unborn"));
    write(&unborn.join("new.txt"), b"n\n");
    let h = head(&full(&unborn, "new.txt"), &l).unwrap();
    assert_eq!((h.files[0].before.as_deref(), h.files[0].after.as_deref()), (Some(""), Some("n\n")), "no HEAD yet");
    assert_eq!(tree(&unborn.to_string_lossy(), &l).unwrap().changed, 1);
    std::env::set_var("GIT_TRACE", "1");
    let h = head(&full(&unborn, "new.txt"), &l);
    let t = tree(&unborn.to_string_lossy(), &l).map(|t| t.changed);
    std::env::remove_var("GIT_TRACE");
    let h = h.unwrap();
    assert_eq!((h.files[0].before.as_deref(), h.files[0].after.as_deref()), (Some(""), Some("n\n")), "git says more");
    assert_eq!(t, Ok(1), "no HEAD yet, while git writes to its error output");

    std::env::set_var("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1");
    if git(&top, &["status"]) {
        eprintln!("this git does not know GIT_TEST_ASSUME_DIFFERENT_OWNER: the dubious-ownership case is not checked");
    } else {
        let t0 = Instant::now();
        let e = tree(&top.to_string_lossy(), &l).unwrap_err();
        assert!(e.contains("dubious ownership"), "{e}");
        let e = head(&full(&top, "한 글/파일 이름.txt"), &l).unwrap_err();
        assert!(!e.is_empty(), "refused, not the whole file as new");
        let (sum, branch) = summary(&top);
        assert!(sum.files.is_empty() && sum.untracked == 0, "{sum:?}");
        assert_eq!(branch.as_deref(), Some("main"), "the branch comes from the files under .git");
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
    }
    std::env::remove_var("GIT_TEST_ASSUME_DIFFERENT_OWNER");

    let path = std::env::var_os("PATH").unwrap_or_default();
    let empty = dir.join("no-git");
    std::fs::create_dir_all(&empty).unwrap();
    std::env::set_var("PATH", &empty);
    let e = head(&full(&top, "한 글/파일 이름.txt"), &l).unwrap_err();
    assert!(e.starts_with("git: "), "no git: {e}");
    assert!(tree(&top.to_string_lossy(), &l).unwrap_err().starts_with("git: "));
    let (sum, branch) = summary(&top);
    assert!(sum.files.is_empty() && branch.as_deref() == Some("main"), "{sum:?}");

    let slow = dir.join("slow-git");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let marks = "': > \"$1/s.$$\"; /bin/sleep 6; : > \"$1/e.$$\"'";
        let script = format!("#!/bin/sh\n/bin/sh -c {marks} fake '{}'\nexit 0\n", slow.display());
        write(&slow.join("git"), script.as_bytes());
        std::fs::set_permissions(slow.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(windows)]
    haetty_testkit::fake::named(
        &slow.join("git.exe"),
        "[IO.File]::WriteAllText(\"$PSScriptRoot\\s.$PID\", '')\nStart-Sleep 6\n[IO.File]::WriteAllText(\"$PSScriptRoot\\e.$PID\", '')\n",
    );
    std::env::set_var("PATH", &slow);
    let t0 = Instant::now();
    let e = tree(&top.to_string_lossy(), &Limits { time: Duration::from_secs(1), ..l }).unwrap_err();
    let took = t0.elapsed();
    assert_eq!(e, "time limit");
    assert!(took < Duration::from_secs(4), "a git whose child keeps its output open still ends at the limit: {took:?}");
    let t0 = Instant::now();
    let (sum, _) = summary(&top);
    let took = t0.elapsed();
    assert!(sum.files.is_empty());
    assert!(took < Duration::from_secs(5), "the summary's 3 s: {took:?}");
    std::env::set_var("PATH", path);
    let count = |p: &str| {
        let names = std::fs::read_dir(&slow).map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>());
        names.unwrap_or_default().iter().filter(|n| n.to_string_lossy().starts_with(p)).count()
    };
    let end = Instant::now() + Duration::from_secs(30);
    while (count("s.") == 0 || count("s.") != count("e.")) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(count("s.") > 0 && count("s.") == count("e."), "the fakes ended: {} of {}", count("e."), count("s."));
    haetty_testkit::remove_dir_all(&dir);
}
