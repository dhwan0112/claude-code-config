//! Windows: the worker `worker-command` names, started by `haetty task new` and `haetty handoff` on a real daemon
//! (the PW3 merge's `16dee2f`, never run on Windows): a quoted program path with a space and Hangul, then arguments,
//! one of them with a space. The worker is npm's form (`claude.cmd`, a batch file that hands `%*` on to the program
//! beside it) and the native form (`claude.exe`); the program records the arguments and the folder it got. A batch
//! file's line cannot hold a line break, so through `claude.cmd` the prompt arrives with a space for each run of
//! them, whole; `claude.exe` gets it as written.
#![cfg(windows)]

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::SessionInfo;

fn cli(ep: &Endpoint, dir: &Path, session: Option<&str>) -> Command {
    let mut c = Command::new(common::bin());
    c.env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_CONFIG_DIR", dir.join("cfg"))
        .env_remove("HAETTY_SESSION_ID")
        .env_remove("HAETTY_COORDINATOR")
        .current_dir(dir)
        .stdin(Stdio::null());
    if let Some(s) = session {
        c.env("HAETTY_SESSION_ID", s);
    }
    c
}

fn ran(c: &mut Command) -> (Option<i32>, String, String) {
    let o = c.output().unwrap();
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    (o.status.code(), text(&o.stdout), text(&o.stderr))
}

fn git(dir: &Path, args: &[&str]) {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .stdin(Stdio::null())
        .output()
        .expect("git");
    assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
}

/// What the recording program `exe` got, once it ran; its record is removed for the next start.
fn started(exe: &Path) -> (String, Vec<String>) {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(got) = haetty_testkit::fake::started(exe) {
            std::fs::remove_file(format!("{}.started", exe.display())).unwrap();
            return got;
        }
        assert!(Instant::now() < end, "{} was not started", exe.display());
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn one_line(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match (matches!(c, '\r' | '\n'), out.ends_with(' ')) {
            (true, true) => {}
            (true, false) => out.push(' '),
            (false, _) => out.push(c),
        }
    }
    out
}

/// What the session's program is started with: the session's arguments as `through` hands them on, then the
/// settings file the daemon adds for a program named claude.
fn given(dir: &Path, s: &SessionInfo, through: &dyn Fn(&str) -> String) -> Vec<String> {
    let mut v: Vec<String> = s.args.iter().map(|a| through(a)).collect();
    v.push("--settings".into());
    v.push(dir.join("rt").join(format!("settings-{}.json", s.id)).to_string_lossy().into_owned());
    v
}

fn same_folder(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    plain(a) == plain(b)
}

#[test]
fn the_worker_command_s_quoted_program_is_started_with_its_arguments() {
    let dir = haetty_testkit::run_dir("worker");
    let ep = common::endpoint(&dir, "worker");
    let _d = haetty_daemon::spawn(Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    });
    let client = common::connect(&ep, "worker-test");
    std::fs::create_dir_all(dir.join("cfg")).unwrap();
    let repo = dir.join("repo 저장소");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "start"]);
    let brief = dir.join("brief.md");
    std::fs::write(&brief, "Fix the parser.\r\n\r\nKeep \"quotes\", 100% & the | pipe.\r\n").unwrap();
    let summary = dir.join("summary.md");
    std::fs::write(&summary, "# 파서 옮기기\r\n\r\n한 일: lexer & \"tokens\".\r\n남은 일: 100% of the | tests.\r\n")
        .unwrap();
    let coordinator = client.create(common::spec("cmd.exe", &["/c", "ping -n 300 127.0.0.1 > nul"])).unwrap();

    let npm = dir.join("Program Files 폴더").join("nodejs");
    let node = npm.join("node.exe");
    haetty_testkit::fake::recording(&node);
    std::fs::write(npm.join("claude.cmd"), "@\"%~dp0node.exe\" %*\r\n").unwrap();
    let native = dir.join("native 폴더 x").join("claude.exe");
    haetty_testkit::fake::recording(&native);
    let forms: [(PathBuf, &Path, bool); 2] = [(npm.join("claude.cmd"), &node, true), (native.clone(), &native, false)];

    let mut seen: Vec<String> = vec![coordinator.clone()];
    let mut new_session = |what: &str| -> SessionInfo {
        let list = client.list_sessions().unwrap();
        let s = list.iter().find(|s| !seen.contains(&s.id)).unwrap_or_else(|| panic!("{what}: no new session"));
        seen.push(s.id.clone());
        s.clone()
    };
    for (n, (program, recorder, batch)) in forms.iter().enumerate() {
        let name = program.file_name().unwrap().to_string_lossy().into_owned();
        std::fs::write(
            dir.join("cfg").join("config"),
            format!("worker-command = \"{}\" --model opus --append-system-prompt \"be brief\"\n", program.display()),
        )
        .unwrap();
        let through = |arg: &str| if *batch { one_line(arg) } else { arg.to_string() };

        let title = format!("Fix {n} 제목");
        let (code, out, err) = ran(cli(&ep, &dir, None)
            .args(["task", "new", "--title", &title, "--brief"])
            .arg(&brief)
            .arg("--repo")
            .arg(&repo));
        assert_eq!(code, Some(0), "{name}: task new: {out} {err}");
        let s = new_session("task new");
        assert_eq!(s.program, program.to_string_lossy(), "{name}: the program is the quoted word, whole");
        let (flags, prompt) = s.args.split_at(s.args.len() - 1);
        assert_eq!(flags, ["--model", "opus", "--append-system-prompt", "be brief"], "{name}");
        assert!(
            prompt[0].contains("\n") && prompt[0].contains("Keep \"quotes\", 100% & the | pipe."),
            "{name}: {}",
            prompt[0]
        );
        let (cwd, got) = started(recorder);
        assert_eq!(got, given(&dir, &s, &through), "{name}: task new: the program's arguments");
        assert!(
            same_folder(&cwd, &s.cwd) && cwd.contains("repo 저장소-tasks"),
            "{name}: in its worktree: {cwd} / {}",
            s.cwd
        );

        let (code, out, err) = ran(cli(&ep, &dir, Some(&coordinator))
            .args(["handoff", "--to", "new-tab", "--model", "haiku", "--summary"])
            .arg(&summary));
        assert_eq!(code, Some(0), "{name}: handoff: {out} {err}");
        let s = new_session("handoff");
        assert_eq!(s.program, program.to_string_lossy(), "{name}");
        let (flags, prompt) = s.args.split_at(s.args.len() - 1);
        assert_eq!(flags, ["--append-system-prompt", "be brief", "--model", "haiku"], "{name}: the hand-over's model");
        assert!(
            prompt[0].contains("한 일: lexer & \"tokens\".\r\n남은 일: 100% of the | tests."),
            "{name}: {}",
            prompt[0]
        );
        let (_, got) = started(recorder);
        assert_eq!(got, given(&dir, &s, &through), "{name}: handoff: the program's arguments");
    }

    common::close_sessions(&client);
    haetty_testkit::remove_dir_all(&dir);
}

/// `C:\a\b` as the same folder reached through this PC's own share of the drive, `\\localhost\C$\a\b`.
fn network_spelling(p: &Path) -> Option<String> {
    let (drive, rest) = p.to_str()?.split_once(":\\")?;
    (drive.len() == 1).then(|| format!(r"\\localhost\{drive}$\{rest}"))
}

/// A network path (`\\server\share\folder`) as a session's folder and as a task's repository, on this PC's own
/// share of the drive when it is reachable without a question (else the test says so and checks nothing): a program
/// starts in it, `git -C` and `haetty task new` work on it. `cmd.exe` takes no network path as its folder (it says
/// so in the tab), so the program behind a batch file starts in Windows' own folder unless the person turned that
/// check of `cmd.exe` off. Through the administrative share a folder made by a user who is no administrator is owned
/// by the Administrators group, which git refuses as another's repository: the test tells git to take it
/// (`safe.directory`, for this test's programs only).
#[test]
fn a_network_path_is_a_session_s_folder_and_a_task_s_repository() {
    let dir = haetty_testkit::run_dir("worker-unc");
    let Some(unc) = network_spelling(&dir).filter(|u| Path::new(u).is_dir()) else {
        println!("no network spelling of {} is reachable here: not run", dir.display());
        return;
    };
    for (name, value) in
        [("GIT_CONFIG_COUNT", "1"), ("GIT_CONFIG_KEY_0", "safe.directory"), ("GIT_CONFIG_VALUE_0", "*")]
    {
        std::env::set_var(name, value);
    }
    let ep = common::endpoint(&dir, "worker-unc");
    let _d = haetty_daemon::spawn(Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    });
    let client = common::connect(&ep, "worker-unc-test");
    std::fs::create_dir_all(dir.join("cfg")).unwrap();
    let folder = format!(r"{unc}\tab 폴더");
    std::fs::create_dir_all(&folder).unwrap();
    let native = dir.join("native").join("claude.exe");
    haetty_testkit::fake::recording(&native);
    let npm = dir.join("npm");
    let node = npm.join("node.exe");
    haetty_testkit::fake::recording(&node);
    std::fs::write(npm.join("claude.cmd"), "@\"%~dp0node.exe\" %*\r\n").unwrap();
    let in_folder = |program: &Path, recorder: &Path| {
        let mut spec = common::spec(&program.to_string_lossy(), &["x"]);
        spec.cwd = Some(folder.clone());
        let sid = client.create(spec).unwrap();
        let s = client.list_sessions().unwrap().into_iter().find(|s| s.id == sid).expect("the session");
        assert_eq!(s.cwd, folder, "the session's folder as it was given");
        started(recorder).0
    };
    assert_eq!(in_folder(&native, &native), folder, "a program starts in the network folder");
    let through_cmd = in_folder(&npm.join("claude.cmd"), &node);
    let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    println!("the program behind a batch file given the folder {folder} started in {through_cmd}");
    assert!(
        same_folder(&through_cmd, &windows) || through_cmd == folder,
        "cmd.exe's own folder for a network path is Windows' folder: {through_cmd}"
    );

    let repo = format!(r"{unc}\repo 저장소");
    std::fs::create_dir_all(&repo).unwrap();
    git(Path::new(&repo), &["init", "-q", "-b", "main"]);
    git(Path::new(&repo), &["commit", "-q", "--allow-empty", "-m", "start"]);
    std::fs::write(dir.join("cfg").join("config"), format!("worker-command = \"{}\"\n", native.display())).unwrap();
    let (code, out, err) =
        ran(cli(&ep, &dir, None).args(["task", "new", "--title", "Net", "--json", "--repo"]).arg(&repo));
    assert_eq!(code, Some(0), "task new on a network repository: {out} {err}");
    let worktree = format!(r"{unc}\repo 저장소-tasks\t1-net");
    let s = client.list_sessions().unwrap().into_iter().find(|s| s.cwd == worktree);
    assert!(s.is_some() && Path::new(&worktree).join(".git").exists(), "the worktree beside it: {out}");
    assert_eq!(started(&native).0, worktree, "its worker starts in the worktree");

    common::close_sessions(&client);
    haetty_testkit::remove_dir_all(&dir);
}
