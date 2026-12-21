use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{format_task, Answer, GitAnswer, GitScope, Query, Task};
use haetty_proto::wire::{ClientMsg, CreateSpec, DaemonMsg, Grid, Secret};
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

fn fake_claude(dir: &Path) -> String {
    #[cfg(unix)]
    let fake = {
        let fake = dir.join("bin/claude");
        std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
        haetty_testkit::executable_script(&fake, "#!/bin/sh\nexec sleep 60\n");
        fake
    };
    #[cfg(windows)]
    let fake = {
        let fake = dir.join(r"bin\claude.exe");
        haetty_testkit::fake::named(&fake, "Start-Sleep 60\n");
        fake
    };
    fake.to_string_lossy().into_owned()
}

fn spec(cwd: &Path, program: &str) -> CreateSpec {
    CreateSpec {
        program: program.into(),
        args: vec![],
        cwd: Some(cwd.to_string_lossy().into_owned()),
        env: vec![],
        size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
        scrollback_limit: 1_000_000,
        default_fg: [200, 200, 200],
        default_bg: [20, 20, 20],
        palette: vec![],
        cursor_color: None,
        claude_integration: true,
        shell_integration: false,
        ide_integration: false,
        program_status: false,
        engine: String::new(),
    }
}

fn task(id: &str, worktree: &str, session: &str) -> Task {
    Task {
        id: id.into(),
        title: format!("title {id}"),
        worktree: worktree.into(),
        session: session.into(),
        ..Task::default()
    }
}

fn refused(a: Answer) -> String {
    match a {
        Answer::Refused { why, .. } => why,
        other => panic!("answered: {other:?}"),
    }
}

#[test]
fn queries_answer_this_machines_files_for_its_sessions_and_observers_see_only_observable_ones() {
    std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    std::env::set_var("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" });
    let dir = haetty_testkit::run_dir("daemon-queries");
    let claude_dir = dir.join("claude");
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude_dir);
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    write(&repo.join("a.txt"), "one\ntwo\n");
    write(
        &repo.join("docs/RULES.md"),
        "| # | Rule | Enforcement | Where |\n|---|---|---|---|\n| 1 | x | `none` | - |\n",
    );
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "one"]);
    write(&repo.join("a.txt"), "one\nTWO\n");
    write(&repo.join("new.txt"), "n\n");
    write(&repo.join(".haetty/lessons.tsv"), "# haetty lessons 1\n");
    write(&repo.join(".mcp.json"), r#"{"mcpServers":{"here":{"command":"x"}}}"#);
    let repo_s = repo.to_string_lossy().into_owned();

    let state = dir.join("state");
    let tasks = state.join("tasks");
    std::fs::create_dir_all(&tasks).unwrap();
    std::fs::write(tasks.join("t1.task"), format_task(&task("t1", &repo_s, ""))).unwrap();
    std::fs::write(tasks.join("t2.task"), format_task(&task("t2", "", "some-other-session"))).unwrap();

    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: state.clone(),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let _daemon = haetty_daemon::spawn(cfg);
    let end = Instant::now() + Duration::from_secs(30);
    let ctl = loop {
        match Client::connect(&ep, Role::Control, "gui") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon did not come up: {e}"),
        }
    };
    let claude = fake_claude(&dir);
    let id = ctl.create(spec(&repo, &claude)).unwrap();

    match ctl.ask(Query::ListTasks, T).unwrap() {
        Answer::Tasks(v) => assert_eq!(v.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]),
        other => panic!("{other:?}"),
    }

    match ctl.ask(Query::GetToolset { session: id.clone() }, T).unwrap() {
        Answer::Toolset { session, folder, toolset } => {
            assert_eq!((session.as_str(), folder.as_str()), (id.as_str(), repo_s.as_str()));
            assert!(toolset.servers.iter().any(|s| s.name == "here"), "{toolset:?}");
        }
        other => panic!("{other:?}"),
    }

    let git_q = |scope: GitScope| ctl.ask(Query::GetGitDiff { session: id.clone(), scope }, T).unwrap();
    match git_q(GitScope::Summary) {
        Answer::GitDiff { result: Ok(GitAnswer::Summary { summary, branch }), .. } => {
            assert_eq!(branch.as_deref(), Some("main"));
            assert_eq!((summary.files.len(), summary.untracked), (1, 3), "{summary:?}");
        }
        other => panic!("{other:?}"),
    }
    let a = repo.join("a.txt").to_string_lossy().into_owned();
    match git_q(GitScope::Head { file: a }) {
        Answer::GitDiff { result: Ok(GitAnswer::Files(c)), .. } => {
            assert_eq!(c.files[0].before.as_deref(), Some("one\ntwo\n"));
            assert_eq!(c.files[0].after.as_deref(), Some("one\nTWO\n"));
        }
        other => panic!("{other:?}"),
    }
    match git_q(GitScope::Tree { dir: None }) {
        Answer::GitDiff { result: Ok(GitAnswer::Files(c)), .. } => {
            assert!(c.files.iter().any(|f| f.path == "new.txt"), "{:?}", c.files)
        }
        other => panic!("{other:?}"),
    }
    match git_q(GitScope::Base { dir: None, base: "main".into() }) {
        Answer::GitDiff { result: Ok(GitAnswer::Files(c)), .. } => {
            let a = c.files.iter().find(|f| f.path == "a.txt").expect("a.txt");
            assert_eq!((a.before.as_deref(), a.after.as_deref()), (Some("one\ntwo\n"), Some("one\nTWO\n")));
            assert!(c.files.iter().any(|f| f.path == "new.txt"), "{:?}", c.files);
        }
        other => panic!("{other:?}"),
    }
    match git_q(GitScope::Base { dir: None, base: "--output=x".into() }) {
        Answer::GitDiff { result: Err(e), .. } => assert_eq!(e, "not a branch name"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        refused(git_q(GitScope::Base { dir: Some(dir.to_string_lossy().into_owned()), base: "main".into() })),
        "outside the session's repository"
    );
    let wt = dir.join("task-wt");
    git(&repo, &["worktree", "add", "-q", "-b", "task", &wt.to_string_lossy(), "main"]);
    write(&wt.join("a.txt"), "one\ntwo\nthree\n");
    git(&wt, &["commit", "-qam", "task work"]);
    write(&wt.join("w.txt"), "w\n");
    let wid = ctl.create(spec(&wt, &claude)).unwrap();
    match ctl
        .ask(Query::GetGitDiff { session: wid.clone(), scope: GitScope::Base { dir: None, base: "main".into() } }, T)
        .unwrap()
    {
        Answer::GitDiff { result: Ok(GitAnswer::Files(c)), .. } => {
            let got: Vec<&str> = c.files.iter().map(|f| f.path.as_str()).collect();
            assert_eq!(
                got,
                ["a.txt", "w.txt"],
                "a worker in a worktree: its committed and uncommitted work since main"
            );
            assert_eq!(c.files[0].before.as_deref(), Some("one\ntwo\n"));
        }
        other => panic!("{other:?}"),
    }
    let outside = dir.join("state/tasks/t1.task").to_string_lossy().into_owned();
    assert_eq!(refused(git_q(GitScope::Head { file: outside })), "outside the session's repository");
    let up = format!("{repo_s}/../state/tasks/t1.task");
    assert_eq!(refused(git_q(GitScope::Head { file: up })), "outside the session's repository");
    assert_eq!(
        refused(git_q(GitScope::Tree { dir: Some(dir.to_string_lossy().into_owned()) })),
        "outside the session's repository"
    );

    let stamp = match ctl.ask(Query::GetLessons { session: id.clone(), known: 0 }, T).unwrap() {
        Answer::Lessons { lessons: Some(l), .. } => {
            assert!(!l.unchanged && l.book.0.starts_with("# haetty lessons 1"));
            assert_eq!(l.rules.map(|r| (r.total, r.none)), Some((1, 1)));
            assert_eq!(l.root.as_deref(), Some(repo_s.as_str()));
            l.stamp
        }
        other => panic!("{other:?}"),
    };
    match ctl.ask(Query::GetLessons { session: id.clone(), known: stamp }, T).unwrap() {
        Answer::Lessons { lessons: Some(l), .. } => assert!(l.unchanged && l.book.0.is_empty() && l.stamp == stamp),
        other => panic!("{other:?}"),
    }

    match ctl.ask(Query::GetTokens { session: id.clone() }, T).unwrap() {
        Answer::Tokens { tokens: None, .. } => {}
        other => panic!("no Claude Code yet: {other:?}"),
    }
    let sid = "0123abcd-0000-4000-8000-00000000c1a0";
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    rep.send(&ClientMsg::Hook {
        session: Some(id.clone()),
        event: "SessionStart".into(),
        json: Secret(format!(r#"{{"session_id":"{sid}","source":"startup"}}"#)),
        ts_ms: 1,
        snapshot: None,
    })
    .unwrap();
    assert!(rep.sync(T));
    let transcript =
        claude_dir.join("projects").join(haetty_cc::resume::project_key(&repo_s)).join(format!("{sid}.jsonl"));
    write(
        &transcript,
        &format!(
            "{}\n{}\n",
            format_args!(
                r#"{{"type":"user","cwd":"{}","sessionId":"{sid}","timestamp":"2026-12-06T10:00:00.000Z","message":{{"role":"user","content":"hello there"}}}}"#,
                repo_s.replace('\\', "\\\\")
            ),
            r#"{"type":"assistant","timestamp":"2026-12-06T10:00:01.000Z","message":{"id":"m1","content":[{"type":"text","text":"x"}],"usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000}}}"#
        ),
    );
    match ctl.ask(Query::GetTokens { session: id.clone() }, T).unwrap() {
        Answer::Tokens { tokens: Some(t), .. } => {
            assert_eq!((t.responses, t.input, t.output, t.cache_write, t.cache_read), (1, 10, 5, 100, 1000))
        }
        other => panic!("{other:?}"),
    }
    match ctl.ask(Query::ListConversations { since: 0 }, T).unwrap() {
        Answer::Conversations { index, read, .. } => {
            let idx = haetty_cc::convo::Index::from_text(&index.0);
            assert_eq!(idx.items.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), [sid]);
            assert_eq!(idx.items[0].cwd, repo_s);
            assert_eq!((read.files, read.cut), (1, 0));
        }
        other => panic!("{other:?}"),
    }
    assert!(state.join("conversations.idx").is_file(), "the daemon keeps the index in its state folder");
    match ctl.ask(Query::ListConversations { since: u64::MAX }, T).unwrap() {
        Answer::Conversations { index, .. } => assert!(haetty_cc::convo::Index::from_text(&index.0).items.is_empty()),
        other => panic!("{other:?}"),
    }

    assert_eq!(refused(ctl.ask(Query::GetToolset { session: "no-such".into() }, T).unwrap()), "no session");

    let obs = Client::connect(&ep, Role::Observe, "status").unwrap();
    for q in [
        Query::GetToolset { session: id.clone() },
        Query::GetGitDiff { session: id.clone(), scope: GitScope::Summary },
        Query::GetLessons { session: id.clone(), known: 0 },
        Query::GetTokens { session: id.clone() },
    ] {
        assert_eq!(refused(obs.ask(q.clone(), T).unwrap()), "not observable", "{q:?}");
    }
    match obs.ask(Query::ListTasks, T).unwrap() {
        Answer::Tasks(v) => assert!(v.is_empty(), "no observable session owns a task: {v:?}"),
        other => panic!("{other:?}"),
    }
    match obs.ask(Query::ListConversations { since: 0 }, T).unwrap() {
        Answer::Conversations { index, .. } => assert!(haetty_cc::convo::Index::from_text(&index.0).items.is_empty()),
        other => panic!("{other:?}"),
    }
    ctl.set_observable(&id, true).unwrap();
    assert!(ctl.sync(T));
    match obs.ask(Query::ListTasks, T).unwrap() {
        Answer::Tasks(v) => assert_eq!(v.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1"]),
        other => panic!("{other:?}"),
    }
    match obs.ask(Query::ListConversations { since: 0 }, T).unwrap() {
        Answer::Conversations { index, .. } => {
            assert_eq!(haetty_cc::convo::Index::from_text(&index.0).items.len(), 1)
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(obs.ask(Query::GetToolset { session: id.clone() }, T).unwrap(), Answer::Toolset { .. }));

    rep.send(&ClientMsg::Query { req: 7, query: Query::ListTasks }).unwrap();
    assert!(matches!(rep.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "never for Report");

    for n in 3..=520 {
        let t = task(&format!("t{n}"), "", "elsewhere");
        std::fs::write(tasks.join(format!("t{n}.task")), format_task(&t)).unwrap();
    }
    match ctl.ask(Query::ListTasks, T).unwrap() {
        Answer::Tasks(v) => {
            assert_eq!(v.len(), 500, "500 task records at most");
            assert_eq!(v.last().map(|t| t.id.as_str()), Some("t520"), "the newest kept");
        }
        other => panic!("{other:?}"),
    }

    #[cfg(target_os = "linux")]
    {
        let mut sp = spec(&repo, "/bin/sh");
        sp.cwd = None;
        sp.claude_integration = false;
        sp.args = vec!["-c".into(), format!("cd '{repo_s}' && exec sleep 30")];
        let no_cwd = ctl.create(sp).unwrap();
        let end = Instant::now() + T;
        let folder = loop {
            match ctl.ask(Query::GetToolset { session: no_cwd.clone() }, T).unwrap() {
                Answer::Toolset { folder, .. } if folder == repo_s || Instant::now() > end => break folder,
                _ => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        assert_eq!(folder, repo_s, "a session that names no folder: its program's working folder");
        ctl.close(&no_cwd).unwrap();
    }
    #[cfg(windows)]
    {
        let mut sp = spec(&repo, "cmd.exe");
        sp.cwd = None;
        sp.claude_integration = false;
        let words =
            ["/c", "cd", "/d", &repo_s, "&&", "echo", "moved-here", "&&", "ping", "-n", "30", "127.0.0.1", ">NUL"];
        sp.args = words.iter().map(|w| w.to_string()).collect();
        let no_cwd = ctl.create(sp).unwrap();
        let shown = || {
            let rows = ctl.rows(&no_cwd, 0, 50).unwrap().rows;
            rows.iter().flat_map(|r| r.cells.iter().map(|c| c.0.as_str())).collect::<String>()
        };
        let end = Instant::now() + T;
        while !shown().contains("moved-here") && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(shown().contains("moved-here"), "the program moved into the repository: {}", shown());
        let running = || {
            let state = ctl.list_sessions().unwrap().into_iter().find(|s| s.id == no_cwd).map(|s| s.state);
            assert_eq!(state, Some(haetty_proto::wire::SessionState::Running), "the program that moved still runs");
        };
        running();
        match ctl.ask(Query::GetToolset { session: no_cwd.clone() }, T).unwrap() {
            Answer::Toolset { folder, .. } => assert_eq!(folder, "", "a session that names no folder gets none"),
            other => panic!("{other:?}"),
        }
        let summary = Query::GetGitDiff { session: no_cwd.clone(), scope: GitScope::Summary };
        assert_eq!(refused(ctl.ask(summary, T).unwrap()), "the session's folder is not known");
        running();
        ctl.close(&no_cwd).unwrap();
    }

    ctl.close(&id).unwrap();
    haetty_testkit::remove_dir_all(&dir);
}
