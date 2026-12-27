use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use haetty_cc::gitargs;
use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{format_task, Answer, GitOp, GitReply, Query, RepoRef, Task};
use haetty_proto::wire::{CreateSpec, Grid, Secret};
use haetty_proto::{Client, Role};

const T: Duration = Duration::from_secs(20);
const NOT_LISTED: &str = "not a listed repository";
const NEEDS_CONTROL: &str = "needs the control role";

struct Fixture {
    ctl: Client,
    obs: Client,
    listed: PathBuf,
    wt: PathBuf,
    task: PathBuf,
    session: PathBuf,
    unlisted: PathBuf,
    sibling: PathBuf,
    base: PathBuf,
}

fn plain(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy().into_owned();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if cfg!(windows) => PathBuf::from(rest),
        _ => p,
    }
}

fn canon(p: &Path) -> PathBuf {
    plain(std::fs::canonicalize(p).unwrap())
}

fn link_dir(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let out = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output().unwrap();
        assert!(out.status.success(), "mklink /J: {out:?}");
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn norm(p: &str) -> String {
    let p = p.replace('\\', "/");
    if cfg!(windows) {
        p.to_lowercase()
    } else {
        p
    }
}

fn git_cmd(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .env("GIT_OPTIONAL_LOCKS", "0");
    c
}

fn git(dir: &Path, args: &[&str]) {
    let ok = git_cmd(dir).args(args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    assert!(ok, "git {args:?}");
}

fn git_out(dir: &Path, args: &[&str]) -> Vec<u8> {
    let out = git_cmd(dir).args(args).stderr(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "git {args:?}");
    out.stdout
}

fn write(p: &Path, text: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn repo(base: &Path, name: &str) -> PathBuf {
    let r = base.join(name);
    std::fs::create_dir_all(&r).unwrap();
    git(&r, &["init", "-q", "-b", "main"]);
    write(&r.join("a.txt"), "one\ntwo\n");
    write(&r.join("sub/deep/b.txt"), "b\n");
    git(&r, &["add", "."]);
    git(&r, &["commit", "-qm", "first"]);
    write(&r.join("a.txt"), "one\ntwo\nthree\n");
    git(&r, &["commit", "-qam", "second"]);
    canon(&r)
}

fn waiting(cwd: &Path) -> CreateSpec {
    let (program, args): (&str, Vec<String>) = if cfg!(windows) {
        ("cmd.exe", vec!["/c".into(), "ping -n 60 127.0.0.1 >NUL".into()])
    } else {
        ("/bin/sh", vec!["-c".into(), "exec sleep 60".into()])
    };
    CreateSpec {
        program: program.into(),
        args,
        cwd: Some(s(cwd)),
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

fn connect(ep: &Endpoint, role: Role, name: &str) -> Client {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        match Client::connect(ep, role, name) {
            Ok(c) => return c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon did not come up: {e}"),
        }
    }
}

fn fixture() -> &'static Fixture {
    static FIX: OnceLock<Fixture> = OnceLock::new();
    FIX.get_or_init(|| {
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        std::env::set_var("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" });
        let base = canon(&haetty_testkit::run_dir("daemon-gitq"));
        std::env::set_var("CLAUDE_CONFIG_DIR", base.join("claude"));
        let listed = repo(&base, "listed repo");
        let sibling = repo(&base, "listed repo2");
        let unlisted = repo(&base, "unlisted");
        let task = repo(&base, "task repo");
        let session = repo(&base, "session repo");
        git(&listed, &["worktree", "add", "-q", "-b", "side", &s(&base.join("listed wt"))]);
        let wt = canon(&base.join("listed wt"));
        write(&listed.join("a.txt"), "one\ntwo\nthree\nedited\n");
        write(&listed.join("new.txt"), "new\n");
        let conf = base.join("conf");
        write(&conf.join("config"), &format!("git-repos = {}\nfont-size = 12\n", s(&listed)));
        std::env::set_var("HAETTY_CONFIG_DIR", &conf);
        let state = base.join("state");
        std::fs::create_dir_all(state.join("tasks")).unwrap();
        let record = Task { id: "t1".into(), repo: s(&task), worktree: s(&task), ..Task::default() };
        std::fs::write(state.join("tasks/t1.task"), format_task(&record)).unwrap();
        let ep = Endpoint(haetty_testkit::platform::endpoint_path(&base));
        let cfg = Config {
            endpoint: ep.clone(),
            state_dir: state,
            run_dir: base.join("rt"),
            idle_exit: Some(Duration::from_secs(600)),
            health_every: haetty_daemon::HEALTH_EVERY,
        };
        std::mem::forget(haetty_daemon::spawn(cfg));
        link_dir(&unlisted, &listed.join(".git/link-out"));
        let ctl = connect(&ep, Role::Control, "gui");
        let obs = connect(&ep, Role::Observe, "watch");
        ctl.create(waiting(&session.join("sub/deep"))).unwrap();
        Fixture { ctl, obs, listed, wt, task, session, unlisted, sibling, base }
    })
}

fn ask(c: &Client, dir: &str, op: GitOp) -> Answer {
    let q = Query::GetGit { dir: dir.into(), op };
    c.ask(q.clone(), T).unwrap_or_else(|e| panic!("{q:?}: {e}"))
}

fn text(a: Answer) -> Vec<u8> {
    match a {
        Answer::Git { result: Ok(GitReply::Text(Secret(b))), .. } => b,
        other => panic!("{other:?}"),
    }
}

fn is_ok(a: &Answer) -> bool {
    matches!(a, Answer::Git { result: Ok(_), .. })
}

fn refusal(a: &Answer) -> Option<&str> {
    match a {
        Answer::Refused { query, why } => {
            assert_eq!(query.name(), "GetGit");
            Some(why.as_str())
        }
        _ => None,
    }
}

#[test]
fn the_path_rule_answers_a_listed_repository_and_refuses_everything_else_the_same_way() {
    let f = fixture();
    let l = s(&f.listed);
    let sep = std::path::MAIN_SEPARATOR;
    let ok_rows: Vec<(&str, String)> = vec![
        ("the top", l.clone()),
        ("a trailing separator", format!("{l}{sep}")),
        ("a subfolder", s(&f.listed.join("sub/deep"))),
        ("a linked worktree of a listed repository", s(&f.wt)),
        ("a task record's repository", s(&f.task)),
        ("a live session's folder", s(&f.session)),
        ("a live session's own subfolder", s(&f.session.join("sub/deep"))),
    ];
    for (what, dir) in &ok_rows {
        let a = ask(&f.ctl, dir, GitOp::Status);
        assert!(is_ok(&a), "{what}: {a:?}");
    }
    let mut refused_rows: Vec<(&str, String)> = vec![
        ("an unlisted repository", s(&f.unlisted)),
        ("a sibling with the same prefix", s(&f.sibling)),
        ("a parent step to a sibling", format!("{l}{sep}..{sep}listed repo2")),
        ("a parent step that comes back", format!("{l}{sep}sub{sep}..")),
        ("a relative path", "listed repo".into()),
        ("a relative dot", ".".into()),
        ("an empty folder", String::new()),
        ("a folder that does not exist", s(&f.base.join("missing"))),
        ("a folder that is no repository", s(&f.base)),
        ("too long", format!("{l}{}", format!("{sep}x").repeat(3000))),
        ("a nul byte", format!("{l}\0")),
    ];
    if cfg!(windows) {
        refused_rows.push(("another drive's root", "Z:\\".into()));
    }
    let out = f.listed.join(".git/link-out");
    refused_rows.push(("a symlink out of a listed repository", s(&out)));
    let into = f.base.join("alias");
    if !into.exists() {
        link_dir(&f.listed, &into);
    }
    let a = ask(&f.ctl, &s(&into), GitOp::Status);
    assert!(is_ok(&a), "a symlink to a listed repository resolves to it: {a:?}");
    for (what, dir) in &refused_rows {
        for op in [GitOp::Status, GitOp::Tree, GitOp::Log] {
            let a = ask(&f.ctl, dir, op.clone());
            assert_eq!(refusal(&a), Some(NOT_LISTED), "{what} {op:?}: {a:?}");
        }
    }
}

#[test]
fn a_refusal_names_no_folder_and_no_repository() {
    let f = fixture();
    for dir in [s(&f.unlisted), s(&f.base.join("missing"))] {
        let a = ask(&f.ctl, &dir, GitOp::Status);
        let name = dir.rsplit(['/', '\\']).next().unwrap().to_string();
        assert_eq!(refusal(&a), Some(NOT_LISTED), "{a:?}");
        let Answer::Refused { why, .. } = &a else { panic!("{a:?}") };
        assert!(!why.contains(&name) && !why.contains('/') && !why.contains('\\'), "{why}");
    }
}

#[test]
fn an_observer_gets_no_git_answer_for_a_listed_repository_or_for_the_list() {
    let f = fixture();
    for op in [GitOp::Repos, GitOp::Status, GitOp::Log, GitOp::Tree] {
        let a = ask(&f.obs, &s(&f.listed), op.clone());
        assert_eq!(refusal(&a), Some(NEEDS_CONTROL), "{op:?}: {a:?}");
    }
    let a = ask(&f.obs, &s(&f.unlisted), GitOp::Status);
    assert_eq!(refusal(&a), Some(NEEDS_CONTROL), "the role is checked before the folder: {a:?}");
    let a = ask(&f.ctl, &s(&f.listed), GitOp::Status);
    assert!(is_ok(&a), "{a:?}");
}

#[test]
fn the_repository_list_is_the_config_the_task_records_the_live_sessions_and_the_worktrees() {
    let f = fixture();
    let a = ask(&f.ctl, "", GitOp::Repos);
    let Answer::Git { dir, op, result: Ok(GitReply::Repos(found)) } = a else { panic!("{a:?}") };
    assert_eq!((dir.as_str(), op), ("", GitOp::Repos));
    let got: BTreeSet<(String, Option<String>)> =
        found.iter().map(|r| (norm(&r.top), r.worktree_of.clone().map(|m| norm(&m)))).collect();
    let want: BTreeSet<(String, Option<String>)> = [
        (norm(&s(&f.listed)), None),
        (norm(&s(&f.wt)), Some(norm(&s(&f.listed)))),
        (norm(&s(&f.task)), None),
        (norm(&s(&f.session)), None),
    ]
    .into_iter()
    .collect();
    assert_eq!(got, want, "{found:?}");
    assert_eq!(found.len(), 4);
    let none: Vec<&RepoRef> = found.iter().filter(|r| norm(&r.top) == norm(&s(&f.unlisted))).collect();
    assert!(none.is_empty());
    let from_dir = ask(&f.ctl, &s(&f.unlisted), GitOp::Repos);
    assert!(is_ok(&from_dir), "the folder of a Repos question is ignored: {from_dir:?}");
}

#[test]
fn every_read_equals_the_same_git_run_by_hand() {
    let f = fixture();
    let top = &f.listed;
    let l = s(top);
    let n = gitargs::LOG_COUNT.to_string();
    let by_hand: Vec<(GitOp, Vec<u8>)> = vec![
        (GitOp::Status, git_out(top, &gitargs::STATUS)),
        (GitOp::Log, git_out(top, &gitargs::log(&n))),
        (GitOp::Changes, git_out(top, &gitargs::CHANGES)),
        (GitOp::Branches, git_out(top, &gitargs::BRANCHES)),
        (GitOp::Worktrees, git_out(top, &gitargs::WORKTREES)),
    ];
    for (op, want) in by_hand {
        let got = text(ask(&f.ctl, &l, op.clone()));
        assert_eq!(got, want, "{op:?}");
        assert!(!got.is_empty(), "{op:?}");
    }
    let status = String::from_utf8(text(ask(&f.ctl, &l, GitOp::Status))).unwrap();
    assert!(status.contains("branch.head main"), "{status}");
    let log = String::from_utf8(text(ask(&f.ctl, &l, GitOp::Log))).unwrap();
    assert!(log.contains("second") && log.contains("first"), "{log}");
    let wt = String::from_utf8(text(ask(&f.ctl, &s(&f.wt), GitOp::Status))).unwrap();
    assert!(wt.contains("branch.head side"), "{wt}");
    let trees = String::from_utf8(text(ask(&f.ctl, &l, GitOp::Worktrees))).unwrap();
    assert!(norm(&trees).contains(&norm(&s(&f.wt))), "{trees}");
}

#[test]
fn the_diffs_give_files_and_a_bad_revision_is_an_error_not_a_git_argument() {
    let f = fixture();
    let l = s(&f.listed);
    let a = ask(&f.ctl, &l, GitOp::Tree);
    let Answer::Git { result: Ok(GitReply::Files(c)), .. } = a else { panic!("{a:?}") };
    let names: Vec<&str> = c.files.iter().map(|x| x.path.as_str()).collect();
    assert_eq!(names, ["a.txt", "new.txt"]);
    let head = String::from_utf8(git_out(&f.listed, &["rev-parse", "HEAD"])).unwrap();
    let first = String::from_utf8(git_out(&f.listed, &["rev-parse", "HEAD~1"])).unwrap();
    let op = GitOp::Commit { rev: head.trim().into(), parent: None };
    let a = ask(&f.ctl, &l, op);
    let Answer::Git { result: Ok(GitReply::Files(c)), .. } = a else { panic!("{a:?}") };
    assert_eq!(c.files.len(), 1);
    assert_eq!(c.files[0].path, "a.txt");
    assert_eq!(c.files[0].after.as_deref(), Some("one\ntwo\nthree\n"));
    let op = GitOp::Commit { rev: head.trim().into(), parent: Some(first.trim().into()) };
    let a = ask(&f.ctl, &l, op);
    let Answer::Git { result: Ok(GitReply::Files(c)), .. } = a else { panic!("{a:?}") };
    assert_eq!(c.files.len(), 1);
    assert_eq!(c.files[0].before.as_deref(), Some("one\ntwo\n"));
    assert_eq!(c.files[0].after.as_deref(), Some("one\ntwo\nthree\n"));
    for bad in ["--output=x", "HEAD", "-p", "", "zz", &"a".repeat(80)] {
        let a = ask(&f.ctl, &l, GitOp::Commit { rev: bad.into(), parent: None });
        assert!(matches!(a, Answer::Git { result: Err(_), .. }), "{bad:?}: {a:?}");
    }
    let a = ask(&f.ctl, &l, GitOp::Commit { rev: head.trim().into(), parent: Some("--output=x".into()) });
    assert!(matches!(a, Answer::Git { result: Err(_), .. }), "{a:?}");
    assert!(!f.listed.join("x").exists());
}

#[test]
fn an_answer_echoes_the_question_and_leaves_the_repository_untouched() {
    let f = fixture();
    let l = s(&f.listed);
    let refs_before = git_out(&f.listed, &["for-each-ref"]);
    let head_before = std::fs::read(f.listed.join(".git/HEAD")).unwrap();
    let head = String::from_utf8(git_out(&f.listed, &["rev-parse", "HEAD"])).unwrap();
    for op in [
        GitOp::Repos,
        GitOp::Status,
        GitOp::Log,
        GitOp::Changes,
        GitOp::Branches,
        GitOp::Worktrees,
        GitOp::Tree,
        GitOp::Commit { rev: head.trim().into(), parent: None },
    ] {
        let a = ask(&f.ctl, &l, op.clone());
        match a {
            Answer::Git { dir, op: echoed, result: Ok(_) } => assert_eq!((dir, echoed), (l.clone(), op)),
            other => panic!("{op:?}: {other:?}"),
        }
    }
    assert!(!f.listed.join(".git/FETCH_HEAD").exists());
    assert_eq!(git_out(&f.listed, &["for-each-ref"]), refs_before);
    assert_eq!(std::fs::read(f.listed.join(".git/HEAD")).unwrap(), head_before);
    assert!(f.listed.join("new.txt").exists());
}
