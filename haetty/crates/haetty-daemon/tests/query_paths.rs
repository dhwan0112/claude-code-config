//! The git queries of stage R3 for sessions whose folder is spelled in the ways a Windows machine spells it (stage
//! PW5, item 15): backslashes or forward slashes, a lower-case drive letter, a trailing separator, a subfolder of the
//! repository, a folder with a space and Hangul in its name, a linked worktree. Each is answered, and a file named
//! the other way (the GUI's spelling) is not refused as outside the repository. One test function: it sets git's
//! and Claude Code's variables for the daemon thread of this process.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{Answer, GitAnswer, GitScope, Query};
use haetty_proto::wire::{CreateSpec, Grid};
use haetty_proto::{Client, Role};

const T: Duration = Duration::from_secs(10);

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "git {args:?}");
}

fn write(p: &Path, s: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

fn spec(cwd: &str) -> CreateSpec {
    let (program, args): (&str, Vec<String>) = if cfg!(windows) {
        ("cmd.exe", vec!["/c".into(), "ping -n 60 127.0.0.1 >NUL".into()])
    } else {
        ("/bin/sh", vec!["-c".into(), "exec sleep 60".into()])
    };
    CreateSpec {
        program: program.into(),
        args,
        cwd: Some(cwd.into()),
        env: vec![],
        size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
        scrollback_limit: 1_000_000,
        default_fg: [200, 200, 200],
        default_bg: [20, 20, 20],
        palette: vec![],
        cursor_color: None,
        claude_integration: false,
        shell_integration: false,
        ide_integration: false,
        program_status: false,
        engine: String::new(),
    }
}

fn norm(p: &str) -> String {
    let p = p.replace('\\', "/");
    if cfg!(windows) {
        p.to_lowercase()
    } else {
        p
    }
}

fn other_spelling(p: &str) -> String {
    if cfg!(windows) {
        if p.contains('\\') {
            p.replace('\\', "/")
        } else {
            p.replace('/', "\\")
        }
    } else {
        let p = p.trim_end_matches('/');
        let i = p.rfind('/').unwrap_or(0);
        format!("{}/.{}", &p[..i], &p[i..])
    }
}

#[test]
fn git_queries_answer_for_every_spelling_of_a_sessions_folder() {
    std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    std::env::set_var("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" });
    let dir = haetty_testkit::run_dir("daemon-qpaths");
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.join("claude"));
    let repo = dir.join("저장소 repo");
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    write(&repo.join("a.txt"), "one\ntwo\n");
    write(&repo.join("sub/b.txt"), "b\n");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    let linked = dir.join("linked wt");
    git(&repo, &["worktree", "add", "-q", "-b", "side", &linked.to_string_lossy()]);
    write(&repo.join("a.txt"), "one\nTWO\n");
    write(&linked.join("a.txt"), "one\nSIDE\n");

    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let _daemon = haetty_daemon::spawn(cfg);
    let end = Instant::now() + Duration::from_secs(5);
    let ctl = loop {
        match Client::connect(&ep, Role::Control, "gui") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon did not come up: {e}"),
        }
    };

    let r = repo.to_string_lossy().into_owned();
    let mut folders: Vec<(&str, String, &Path, &str)> = vec![
        ("as the system gives it", r.clone(), &repo, "TWO"),
        ("trailing separator", format!("{r}{}", std::path::MAIN_SEPARATOR), &repo, "TWO"),
        ("a subfolder", repo.join("sub").to_string_lossy().into_owned(), &repo, "TWO"),
        ("a linked worktree", linked.to_string_lossy().into_owned(), &linked, "SIDE"),
    ];
    if cfg!(windows) {
        folders.push(("forward slashes", r.replace('\\', "/"), &repo, "TWO"));
        let lower = format!("{}{}", r[..1].to_lowercase(), &r[1..]);
        folders.push(("lower-case drive letter", lower, &repo, "TWO"));
    }
    for (what, folder, top, line) in folders {
        let id = ctl.create(spec(&folder)).unwrap();
        let ask = |scope: GitScope| match ctl.ask(Query::GetGitDiff { session: id.clone(), scope }, T).unwrap() {
            Answer::GitDiff { result: Ok(a), .. } => a,
            other => panic!("{what} ({folder}): {other:?}"),
        };
        let file = match ask(GitScope::Summary) {
            GitAnswer::Summary { summary, branch } => {
                assert_eq!(branch.as_deref(), Some(if line == "SIDE" { "side" } else { "main" }), "{what}");
                assert_eq!(summary.files.len(), 1, "{what}: {summary:?}");
                assert_eq!(summary.untracked, 0, "{what}");
                let f = summary.files[0].0.clone();
                assert_eq!(norm(&f), norm(&top.join("a.txt").to_string_lossy()), "{what}: {f}");
                eprintln!("{what}: folder {folder} -> top {} file {f}", summary.top);
                f
            }
            other => panic!("{what}: {other:?}"),
        };
        for name in [file.clone(), other_spelling(&file), top.join("a.txt").to_string_lossy().into_owned()] {
            match ask(GitScope::Head { file: name.clone() }) {
                GitAnswer::Files(c) => {
                    assert_eq!(c.files[0].path, "a.txt", "{what}: {name}");
                    assert_eq!(c.files[0].after.as_deref(), Some(format!("one\n{line}\n").as_str()), "{what}: {name}");
                    assert_eq!(c.files[0].before.as_deref(), Some("one\ntwo\n"), "{what}: {name}");
                }
                other => panic!("{what}: {name}: {other:?}"),
            }
        }
        for d in [None, Some(other_spelling(&folder))] {
            match ask(GitScope::Tree { dir: d.clone() }) {
                GitAnswer::Files(c) => {
                    let names: Vec<&str> = c.files.iter().map(|f| f.path.as_str()).collect();
                    assert_eq!(names, ["a.txt"], "{what}: {d:?}");
                }
                other => panic!("{what}: {d:?}: {other:?}"),
            }
        }
        ctl.close(&id).unwrap();
    }
    haetty_testkit::remove_dir_all(&dir);
}
