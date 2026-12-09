//! What a remote tab's sidebar asks (stage R3, design/14 §14.6) answered by the remote's daemon and not by this
//! machine's (stage PW5, item 15): two `haetty daemon` processes, each with its own state, Claude Code folder and
//! repository, different task records, MCP servers, lessons and git changes on each side; the remote one reached
//! through `haetty bridge` on its pipes, as `ssh HOST haetty bridge` would (no ssh: the test sshd's route is
//! `bridge.rs`'s). Each query of the sidebar and the diff overlay is asked of both, and each side answers its own.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use common::*;
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{format_task, Answer, GitAnswer, GitScope, Query, Task};
use haetty_proto::{Client, Role};

const T: Duration = Duration::from_secs(10);

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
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

struct Side {
    name: &'static str,
    dir: PathBuf,
    repo: PathBuf,
    ep: Endpoint,
}

fn side(base: &Path, name: &'static str, tasks: &[&str]) -> Side {
    let dir = base.join(name);
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", name]);
    write(&repo.join("both.txt"), "one\ntwo\n");
    write(&repo.join(".mcp.json"), &format!(r#"{{"mcpServers":{{"server-{name}":{{"command":"x"}}}}}}"#));
    write(&repo.join(".haetty/lessons.tsv"), &format!("# haetty lessons 1\n# {name}\n"));
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    write(&repo.join("both.txt"), &format!("one\n{name}\n"));
    write(&repo.join(format!("{name}.txt")), "new\n");
    std::fs::create_dir_all(dir.join("claude")).unwrap();
    let records = dir.join("state").join("tasks");
    std::fs::create_dir_all(&records).unwrap();
    for t in tasks {
        let worktree = repo.to_string_lossy().into_owned();
        let task = Task { id: (*t).into(), title: format!("title {t}"), worktree, ..Task::default() };
        std::fs::write(records.join(format!("{t}.task")), format_task(&task)).unwrap();
    }
    let ep = endpoint(&dir, &format!("rq-{name}"));
    Side { name, dir, repo, ep }
}

fn start(s: &Side) -> TestDaemon {
    let off = if cfg!(windows) { "NUL" } else { "/dev/null" };
    daemon_env(
        &s.dir,
        &s.ep,
        &[],
        &[
            ("CLAUDE_CONFIG_DIR", s.dir.join("claude").as_os_str()),
            ("GIT_CONFIG_NOSYSTEM", "1".as_ref()),
            ("GIT_CONFIG_GLOBAL", off.as_ref()),
        ],
    )
}

fn bridge_to(s: &Side) -> Command {
    let mut c = Command::new(bin());
    c.arg("bridge")
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &s.ep.0)
        .env("HAETTY_STATE_DIR", s.dir.join("state"))
        .env("CLAUDE_CONFIG_DIR", s.dir.join("claude"));
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", s.dir.join("rt"));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    c
}

fn waiting(cwd: &Path) -> haetty_proto::wire::CreateSpec {
    let mut sp = if cfg!(windows) {
        spec("cmd.exe", &["/c", "ping -n 60 127.0.0.1 >NUL"])
    } else {
        spec("/bin/sh", &["-c", "exec sleep 60"])
    };
    sp.cwd = Some(cwd.to_string_lossy().into_owned());
    sp
}

fn ask(c: &Client, q: Query) -> Answer {
    match c.ask(q.clone(), T) {
        Ok(a) => a,
        Err(e) => panic!("{q:?}: {e}"),
    }
}

fn check(c: &Client, s: &Side, other: &Side, tasks: &[&str], how: &str) {
    let id = c.create(waiting(&s.repo)).unwrap();
    let what = format!("{} ({how})", s.name);
    match ask(c, Query::ListTasks) {
        Answer::Tasks(v) => assert_eq!(v.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), tasks, "{what}"),
        other => panic!("{what}: {other:?}"),
    }
    match ask(c, Query::GetToolset { session: id.clone() }) {
        Answer::Toolset { toolset, folder, .. } => {
            let names: Vec<&str> = toolset.servers.iter().map(|x| x.name.as_str()).collect();
            assert_eq!(names, [format!("server-{}", s.name)], "{what}");
            assert_eq!(folder, s.repo.to_string_lossy(), "{what}");
        }
        other => panic!("{what}: {other:?}"),
    }
    match ask(c, Query::GetLessons { session: id.clone(), known: 0 }) {
        Answer::Lessons { lessons: Some(l), .. } => {
            assert_eq!(l.book.0, format!("# haetty lessons 1\n# {}\n", s.name), "{what}")
        }
        other => panic!("{what}: {other:?}"),
    }
    let git_q = |scope: GitScope| match ask(c, Query::GetGitDiff { session: id.clone(), scope }) {
        Answer::GitDiff { result, .. } => result,
        other => panic!("{what}: {other:?}"),
    };
    let both = s.repo.join("both.txt").to_string_lossy().into_owned();
    match git_q(GitScope::Summary) {
        Ok(GitAnswer::Summary { summary, branch }) => {
            assert_eq!(branch.as_deref(), Some(s.name), "{what}");
            assert_eq!(summary.files, [(both.clone(), 1, 1)], "{what}");
            assert_eq!(summary.untracked, 1, "{what}");
        }
        other => panic!("{what}: {other:?}"),
    }
    match git_q(GitScope::Head { file: both }) {
        Ok(GitAnswer::Files(f)) => {
            assert_eq!(f.files[0].after.as_deref(), Some(format!("one\n{}\n", s.name).as_str()), "{what}")
        }
        other => panic!("{what}: {other:?}"),
    }
    match git_q(GitScope::Tree { dir: None }) {
        Ok(GitAnswer::Files(f)) => {
            let names: Vec<&str> = f.files.iter().map(|x| x.path.as_str()).collect();
            assert_eq!(names, ["both.txt", &format!("{}.txt", s.name)], "{what}");
        }
        other => panic!("{what}: {other:?}"),
    }
    let elsewhere = other.repo.join("both.txt").to_string_lossy().into_owned();
    match ask(c, Query::GetGitDiff { session: id.clone(), scope: GitScope::Head { file: elsewhere } }) {
        Answer::Refused { why, .. } => assert_eq!(why, "outside the session's repository", "{what}"),
        other => panic!("{what}: the other side's file: {other:?}"),
    }
}

#[test]
fn a_remote_tabs_queries_are_answered_by_the_remote_daemon() {
    let base = haetty_testkit::run_dir("remote-queries");
    let here = side(&base, "here", &["here-1", "here-2"]);
    let there = side(&base, "there", &["there-1"]);
    let _d_here = start(&here);
    let _d_there = start(&there);
    let local = connect(&here.ep, "gui");
    let up = connect(&there.ep, "up");
    drop(up);
    let remote = Client::connect_command(bridge_to(&there), Role::Control, "gui").unwrap();
    check(&local, &here, &there, &["here-1", "here-2"], "this machine's daemon");
    check(&remote, &there, &here, &["there-1"], "through haetty bridge");
    close_sessions(&local);
    close_sessions(&remote);
}
