mod common;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use common::*;
use haetty_proto::client::{version_refusal, ConnectError, Spawned};
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{Answer, GitOp, GitReply, Query};
use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, Secret, Via, MAGIC, VERSION};
use haetty_proto::{Client, Role};

const T: Duration = Duration::from_secs(15);
const NOT_LISTED: &str = "not a listed repository";

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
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

fn norm(p: &str) -> String {
    let p = p.replace('\\', "/");
    let p = p.strip_prefix("//?/").map_or(p.clone(), str::to_string);
    if cfg!(windows) {
        p.to_lowercase()
    } else {
        p
    }
}

struct Side {
    name: &'static str,
    dir: PathBuf,
    repo: PathBuf,
    ep: Endpoint,
}

fn side(base: &Path, name: &'static str) -> Side {
    let dir = base.join(&name[..1]);
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", name]);
    write(&repo.join("both.txt"), "one\ntwo\n");
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", &format!("first on {name}")]);
    write(&repo.join("both.txt"), &format!("one\n{name}\n"));
    write(&repo.join(format!("{name}.txt")), "new\n");
    let repo = std::fs::canonicalize(&repo).unwrap();
    std::fs::create_dir_all(dir.join("claude")).unwrap();
    write(&dir.join("conf").join("config"), &format!("git-repos = {}\n", repo.display()));
    let run = base.file_name().unwrap().to_string_lossy();
    let ep = endpoint(&dir, &format!("{run}-{name}"));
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
            ("HAETTY_CONFIG_DIR", s.dir.join("conf").as_os_str()),
            ("GIT_CONFIG_NOSYSTEM", "1".as_ref()),
            ("GIT_CONFIG_GLOBAL", off.as_ref()),
        ],
    )
}

fn bridge_to(s: &Side, observe: bool) -> Command {
    let mut c = Command::new(bin());
    c.arg("bridge");
    if observe {
        c.arg("--observe");
    }
    c.env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &s.ep.0)
        .env("HAETTY_STATE_DIR", s.dir.join("state"))
        .env("HAETTY_CONFIG_DIR", s.dir.join("conf"))
        .env("CLAUDE_CONFIG_DIR", s.dir.join("claude"));
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", s.dir.join("rt"));
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    c
}

fn ask(c: &Client, dir: &str, op: GitOp) -> Answer {
    let q = Query::GetGit { dir: dir.into(), op };
    match c.ask(q.clone(), T) {
        Ok(a) => a,
        Err(e) => panic!("{q:?}: {e}"),
    }
}

fn text(a: Answer, what: &str) -> String {
    match a {
        Answer::Git { result: Ok(GitReply::Text(Secret(b))), .. } => String::from_utf8(b).unwrap(),
        other => panic!("{what}: {other:?}"),
    }
}

fn refused(a: &Answer) -> Option<&str> {
    match a {
        Answer::Refused { why, .. } => Some(why.as_str()),
        _ => None,
    }
}

fn check(c: &Client, s: &Side, other: &Side, how: &str) {
    let what = format!("{} ({how})", s.name);
    let repo = s.repo.to_string_lossy().into_owned();
    match ask(c, "", GitOp::Repos) {
        Answer::Git { result: Ok(GitReply::Repos(v)), .. } => {
            let tops: Vec<String> = v.iter().map(|r| norm(&r.top)).collect();
            assert_eq!(tops, [norm(&repo)], "{what}: only its own listed repository");
            assert!(v[0].worktree_of.is_none(), "{what}");
        }
        other => panic!("{what}: {other:?}"),
    }
    let status = text(ask(c, &repo, GitOp::Status), &what);
    assert!(status.contains(&format!("branch.head {}", s.name)), "{what}: {status}");
    assert!(status.contains(&format!("{}.txt", s.name)), "{what}: {status}");
    let log = text(ask(c, &repo, GitOp::Log), &what);
    assert!(log.contains(&format!("first on {}", s.name)), "{what}: {log}");
    assert!(!log.contains(&format!("first on {}", other.name)), "{what}: {log}");
    match ask(c, &repo, GitOp::Tree) {
        Answer::Git { result: Ok(GitReply::Files(f)), .. } => {
            let names: Vec<&str> = f.files.iter().map(|x| x.path.as_str()).collect();
            assert_eq!(names, ["both.txt", &format!("{}.txt", s.name)], "{what}");
            assert_eq!(f.files[0].after.as_deref(), Some(format!("one\n{}\n", s.name).as_str()), "{what}");
        }
        other => panic!("{what}: {other:?}"),
    }
    let elsewhere = other.repo.to_string_lossy().into_owned();
    for op in [GitOp::Status, GitOp::Log, GitOp::Changes, GitOp::Tree] {
        let a = ask(c, &elsewhere, op.clone());
        assert_eq!(refused(&a), Some(NOT_LISTED), "{what}: the other side's folder, {op:?}: {a:?}");
        assert!(refused(&a).is_some_and(|w| !w.contains(&elsewhere)), "{what}: the refusal names the folder: {a:?}");
    }
    let a = ask(c, &s.dir.to_string_lossy(), GitOp::Status);
    assert_eq!(refused(&a), Some(NOT_LISTED), "{what}: a folder that is no repository: {a:?}");
    let a = ask(c, &format!("{repo}{}..{}x", std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR), GitOp::Status);
    assert_eq!(refused(&a), Some(NOT_LISTED), "{what}: a parent step: {a:?}");
}

#[test]
fn each_daemon_answers_git_only_for_its_own_listed_repository_over_the_bridge() {
    let base = haetty_testkit::run_dir("rg");
    let here = side(&base, "here");
    let there = side(&base, "there");
    let _d_here = start(&here);
    let _d_there = start(&there);
    let local = connect(&here.ep, "gui");
    let up = connect(&there.ep, "up");
    drop(up);
    let remote = Client::connect_command(bridge_to(&there, false), Role::Control, "gui").unwrap();
    check(&local, &here, &there, "this machine's daemon");
    check(&remote, &there, &here, "through haetty bridge");
    close_sessions(&local);
    close_sessions(&remote);
    haetty_testkit::remove_dir_all(&base);
}

#[test]
fn a_viewer_through_the_bridge_is_refused_every_git_question_and_the_repository_is_untouched() {
    let base = haetty_testkit::run_dir("rg-observe");
    let there = side(&base, "there");
    let _d = start(&there);
    drop(connect(&there.ep, "up"));
    let watch = Client::connect_command(bridge_to(&there, true), Role::Observe, "watch").unwrap();
    let repo = there.repo.to_string_lossy().into_owned();
    for op in [GitOp::Repos, GitOp::Status, GitOp::Log, GitOp::Tree] {
        let a = ask(&watch, &repo, op.clone());
        assert_eq!(refused(&a), Some("needs the control role"), "{op:?}: {a:?}");
    }
    let control = Client::connect_command(bridge_to(&there, false), Role::Control, "gui").unwrap();
    let a = ask(&control, &repo, GitOp::Status);
    assert!(matches!(a, Answer::Git { result: Ok(_), .. }), "{a:?}");
    assert!(!there.repo.join(".git/FETCH_HEAD").exists());
    haetty_testkit::remove_dir_all(&base);
}

#[test]
fn a_window_of_the_previous_protocol_is_answered_with_the_version_line_and_no_git_question_is_read() {
    let base = haetty_testkit::run_dir("rg-old");
    let there = side(&base, "there");
    let _d = start(&there);
    drop(connect(&there.ep, "up"));
    let mut old = Spawned::start(bridge_to(&there, false)).unwrap();
    let hello = ClientMsg::Hello {
        magic: MAGIC,
        version: VERSION - 1,
        role: Role::Control,
        name: "previous".into(),
        via: Via::Direct,
    };
    write_msg(&mut old.stream, &hello).unwrap();
    old.stream.flush().unwrap();
    match read_msg::<DaemonMsg>(&mut old.stream).unwrap() {
        DaemonMsg::Refused { reason } => {
            assert_eq!(reason, version_refusal());
            assert!(
                reason.starts_with("remote haetty ") && reason.ends_with(&format!("(protocol {VERSION})")),
                "{reason}"
            );
            let shown = old.why(ConnectError::Refused(reason)).to_string();
            assert!(shown.starts_with("remote haetty ") && shown.contains(", here haetty "), "{shown}");
            assert!(shown.contains(&format!("(protocol {VERSION})")), "{shown}");
        }
        m => panic!("{m:?}"),
    }
    haetty_testkit::remove_dir_all(&base);
}
