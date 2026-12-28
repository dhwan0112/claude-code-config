use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_core::{MouseAction, MouseButton, MouseInput};
use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{GitOp, GitScope, Query};
use haetty_proto::wire::{Attention, ClientMsg, CreateSpec, DaemonMsg, Grid, Origin, Secret, SessionInfo, WireMouse};
use haetty_proto::{Client, Role};

const BIN: &str = env!("CARGO_BIN_EXE_haetty");

fn hook(ep: &Endpoint, session: &str, event: &str, json: &str) -> Duration {
    let t = Instant::now();
    let mut c = Command::new(BIN)
        .args(["hook", event])
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_SESSION_ID", session)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
    let out = c.wait_with_output().unwrap();
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    t.elapsed()
}

fn endpoint(dir: &Path, name: &str) -> Endpoint {
    if cfg!(windows) {
        Endpoint(format!(r"\\.\pipe\haetty-test-{name}-{}", std::process::id()).into())
    } else {
        Endpoint(dir.join("rt").join("daemon.sock"))
    }
}

fn info(c: &Client, id: &str) -> SessionInfo {
    c.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap()
}

fn fake_claude(name: &str) -> (std::path::PathBuf, Endpoint, Client, String) {
    let dir = haetty_testkit::run_dir(name);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let ep = endpoint(&dir, name);
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    drop(haetty_daemon::spawn(cfg));
    let end = Instant::now() + Duration::from_secs(30);
    let gui = loop {
        match Client::connect(&ep, Role::Control, "gui") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    };
    #[cfg(unix)]
    let fake = {
        let fake = dir.join("bin/claude");
        haetty_testkit::executable_script(&fake, "#!/bin/sh\nexec sleep 60\n");
        fake
    };
    #[cfg(windows)]
    let fake = {
        let fake = dir.join(r"bin\claude.exe");
        haetty_testkit::fake::named(&fake, "Start-Sleep 60\n");
        fake
    };
    let id = gui
        .create(CreateSpec {
            program: fake.to_string_lossy().into_owned(),
            args: vec![],
            cwd: None,
            env: vec![],
            size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
            scrollback_limit: 100_000,
            default_fg: [200, 200, 200],
            default_bg: [20, 20, 20],
            palette: vec![],
            cursor_color: None,
            claude_integration: true,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        })
        .unwrap();
    (dir, ep, gui, id)
}

#[test]
fn permission_request_is_in_the_daemon_before_the_hook_exits() {
    let (dir, ep, gui, id) = fake_claude("permission");
    hook(&ep, &id, "PreToolUseAll", r#"{"session_id":"s","tool_name":"Bash","tool_use_id":"t1"}"#);
    hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash","tool_use_id":"t1"}"#);
    let i = info(&gui, &id);
    assert_eq!(i.attention, Attention::Ask, "the question is known before the dialog");
    assert_eq!(i.claude_session, "s");
    hook(&ep, &id, "PreToolUseAll", r#"{"session_id":"s","tool_name":"Read"}"#);
    assert_eq!(info(&gui, &id).attention, Attention::Ask);
    answer_and_end_the_turn(&ep, &gui, &id);
    assert_eq!(info(&gui, &id).attention, Attention::Wait);
    let pre = edit_pre(&dir);
    hook(&ep, &id, "PreToolUse", &pre);
    for _ in 0..8 {
        hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
        assert_eq!(info(&gui, &id).attention, Attention::Ask, "each request is in before its hook exits");
    }
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

const HOOK_BUDGET: Duration = Duration::from_millis(if cfg!(windows) { 1000 } else { 250 });
const BUDGET_ROUNDS: usize = 1;

fn edit_pre(dir: &Path) -> String {
    let f = dir.join("a.txt");
    std::fs::write(&f, "x\n").unwrap();
    format!(
        r#"{{"session_id":"s","tool_name":"Edit","tool_use_id":"t2","tool_input":{{"file_path":"{}","old_string":"x","new_string":"y"}}}}"#,
        f.to_string_lossy().replace('\\', r"\\")
    )
}

fn answer_and_end_the_turn(ep: &Endpoint, gui: &Client, id: &str) {
    gui.send(&ClientMsg::Write { session: id.to_owned(), origin: Origin::Human, bytes: Secret(b"1".to_vec()) })
        .unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(info(gui, id).attention, Attention::None);
    hook(ep, id, "PostToolUse", r#"{"session_id":"s","tool_name":"Bash","tool_use_id":"t1"}"#);
    hook(ep, id, "Stop", r#"{"session_id":"s"}"#);
}

#[test]
fn synchronous_hooks_stay_within_their_time_budget() {
    let (dir, ep, gui, id) = fake_claude("permission-budget");
    let pre = edit_pre(&dir);
    let mut rounds: Vec<Vec<Duration>> = vec![];
    for _ in 0..BUDGET_ROUNDS {
        let mut times = vec![];
        hook(&ep, &id, "PreToolUseAll", r#"{"session_id":"s","tool_name":"Bash","tool_use_id":"t1"}"#);
        times.push(hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash","tool_use_id":"t1"}"#));
        answer_and_end_the_turn(&ep, &gui, &id);
        times.push(hook(&ep, &id, "PreToolUse", &pre));
        for _ in 0..8 {
            times.push(hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#));
        }
        answer_and_end_the_turn(&ep, &gui, &id);
        rounds.push(times);
    }
    let best: Vec<Duration> =
        (0..rounds[0].len()).map(|i| rounds.iter().map(|r| r[i]).min().unwrap_or_default()).collect();
    let mut all: Vec<Duration> = rounds.iter().flatten().copied().collect();
    all.sort();
    let worst_best = best.iter().max().copied().unwrap_or_default();
    eprintln!(
        "synchronous hook processes ({}, with a daemon): median {:.1} ms, max {:.1} ms (n={}); \
         each hook's best of {BUDGET_ROUNDS}: max {:.1} ms",
        std::env::consts::OS,
        all[all.len() / 2].as_secs_f64() * 1000.0,
        all[all.len() - 1].as_secs_f64() * 1000.0,
        all.len(),
        worst_best.as_secs_f64() * 1000.0
    );
    assert!(worst_best < HOOK_BUDGET, "each hook's best of {BUDGET_ROUNDS}: {best:?}; every round: {rounds:?}");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

fn taken(c: &Client, m: ClientMsg) -> bool {
    c.send(&m).unwrap();
    c.send(&ClientMsg::Sync).unwrap();
    let mut denied = false;
    loop {
        match c.next_reply(Duration::from_secs(5)) {
            Some(DaemonMsg::Denied { .. }) => denied = true,
            Some(DaemonMsg::Synced) => return !denied,
            Some(_) => {}
            None => panic!("no Synced from the daemon"),
        }
    }
}

fn program_write_taken(c: &Client, id: &str) -> bool {
    taken(c, ClientMsg::Write { session: id.to_owned(), origin: Origin::Program, bytes: Secret(b"x".to_vec()) })
}

#[test]
fn turn_end_releases_the_hold_and_a_mouse_press_answers() {
    let (dir, ep, gui, id) = fake_claude("permission-p1b");
    let orch = Client::connect(&ep, Role::Control, "orchestrator").unwrap();
    for end in ["Stop", "StopFailure"] {
        hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
        assert!(program_write_taken(&orch, &id), "{end}: no question yet");
        hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
        assert_eq!(info(&gui, &id).attention, Attention::Ask);
        assert!(!program_write_taken(&orch, &id), "{end}: held while the dialog waits");
        hook(&ep, &id, "PostToolUse", r#"{"session_id":"s","tool_name":"Bash"}"#);
        assert!(!program_write_taken(&orch, &id), "{end}: a tool's end is not the turn's end");
        hook(&ep, &id, end, r#"{"session_id":"s"}"#);
        assert_eq!(info(&gui, &id).attention, Attention::Wait, "{end}");
        assert!(program_write_taken(&orch, &id), "{end}: the turn's end opens the hold without a person");
    }

    hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
    let mouse = |action: MouseAction, button: Option<MouseButton>| {
        let m = MouseInput::at_pixel(action, button, 30.0, 40.0);
        gui.send(&ClientMsg::Mouse { session: id.clone(), origin: Origin::Human, mouse: WireMouse::from(&m) }).unwrap();
        assert!(gui.sync(Duration::from_secs(5)));
        info(&gui, &id).attention
    };
    assert_eq!(mouse(MouseAction::Motion, None), Attention::Ask, "motion");
    assert_eq!(mouse(MouseAction::Motion, Some(MouseButton::Left)), Attention::Ask, "a drag's motion");
    assert_eq!(mouse(MouseAction::Release, Some(MouseButton::Left)), Attention::Ask, "a release");
    assert_eq!(mouse(MouseAction::Press, Some(MouseButton::Four)), Attention::Ask, "the wheel as a button");
    assert_eq!(mouse(MouseAction::Press, Some(MouseButton::Seven)), Attention::Ask, "the side wheel as a button");
    gui.send(&ClientMsg::Wheel { session: id.clone(), origin: Origin::Human, lines: -3, col: 2, row: 2, mods: 0 })
        .unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(info(&gui, &id).attention, Attention::Ask, "the wheel");
    let m = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 30.0, 40.0);
    let click = ClientMsg::Mouse { session: id.clone(), origin: Origin::Program, mouse: WireMouse::from(&m) };
    assert!(!taken(&orch, click), "a program's click is refused while held");
    assert_eq!(info(&gui, &id).attention, Attention::Ask, "a program's click");
    assert_eq!(mouse(MouseAction::Press, Some(MouseButton::Left)), Attention::None, "a left press answers");
    assert!(!program_write_taken(&orch, &id), "the answer clears the mark; the hold waits for the turn's end");
    hook(&ep, &id, "Stop", r#"{"session_id":"s"}"#);
    assert!(program_write_taken(&orch, &id));
    hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Write"}"#);
    assert_eq!(mouse(MouseAction::Press, Some(MouseButton::Right)), Attention::None, "a right press answers");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

fn bridged(ep: &Endpoint, role: Role) -> haetty_proto::transport::Stream {
    use haetty_proto::transport::{dial, Dial};
    use haetty_proto::wire::{read_msg, write_msg, Via, MAGIC, VERSION};
    let Dial::Connected(mut s) = dial(ep, Duration::from_secs(2)) else { panic!("no daemon") };
    let via = Via::Bridge { env: Secret(vec![]) };
    write_msg(&mut s, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name: "remote-gui".into(), via })
        .unwrap();
    assert!(matches!(read_msg::<DaemonMsg>(&mut s).unwrap(), DaemonMsg::Welcome { .. }), "{role:?} through a bridge");
    s
}

fn taken_over(s: &mut haetty_proto::transport::Stream, m: ClientMsg) -> bool {
    use haetty_proto::wire::{read_msg, write_msg};
    write_msg(s, &m).unwrap();
    write_msg(s, &ClientMsg::Sync).unwrap();
    let mut denied = false;
    loop {
        match read_msg::<DaemonMsg>(s).unwrap() {
            DaemonMsg::Denied { .. } => denied = true,
            DaemonMsg::Synced => return !denied,
            _ => {}
        }
    }
}

#[test]
fn a_task_connection_answers_no_question_and_starts_nothing() {
    let (dir, ep, gui, id) = fake_claude("permission-d1");
    hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
    assert_eq!(info(&gui, &id).attention, Attention::Ask);
    let task = Client::connect(&ep, Role::Task, "bot").unwrap();
    let press = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 30.0, 40.0);
    let held = gui.create_held(CreateSpec { program: "sh".into(), ..plain_spec() }, "bot").unwrap();
    for m in [
        ClientMsg::Write { session: id.clone(), origin: Origin::Human, bytes: Secret(b"y\r".to_vec()) },
        ClientMsg::Mouse { session: id.clone(), origin: Origin::Human, mouse: WireMouse::from(&press) },
        ClientMsg::StartHeld { session: held.clone(), origin: Origin::Human },
    ] {
        assert!(!taken(&task, m.clone()), "{m:?}");
    }
    assert_eq!(info(&gui, &id).attention, Attention::Ask, "nothing answered");
    assert_eq!(info(&gui, &held).state, haetty_proto::SessionState::Held, "nothing started");
    gui.close(&id).unwrap();
    gui.close(&held).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

fn plain_spec() -> CreateSpec {
    CreateSpec {
        program: String::new(),
        args: vec![],
        cwd: None,
        env: vec![],
        size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
        scrollback_limit: 100_000,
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

#[test]
fn through_a_bridge_only_the_person_s_input_answers_and_an_observer_sends_none() {
    let (dir, ep, gui, id) = fake_claude("permission-r2");
    hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
    assert_eq!(info(&gui, &id).attention, Attention::Ask);
    let mut window = bridged(&ep, Role::Control);
    let mut observer = bridged(&ep, Role::Observe);
    let write = |origin| ClientMsg::Write { session: id.clone(), origin, bytes: Secret(b"y\r".to_vec()) };
    assert!(!taken_over(&mut window, write(Origin::Program)), "a program's input through a bridge is held");
    assert!(!taken_over(&mut observer, write(Origin::Human)), "an observer through a bridge sends no input");
    let press = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 30.0, 40.0);
    let click = |origin| ClientMsg::Mouse { session: id.clone(), origin, mouse: WireMouse::from(&press) };
    assert!(!taken_over(&mut observer, click(Origin::Human)), "nor a click");
    assert!(!taken_over(&mut window, click(Origin::Program)), "a program's click through a bridge is held");
    assert_eq!(info(&gui, &id).attention, Attention::Ask, "nothing answered yet");
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.join("claude"));
    for query in [
        Query::ListTasks,
        Query::GetToolset { session: id.clone() },
        Query::GetGitDiff { session: id.clone(), scope: GitScope::Summary },
        Query::GetLessons { session: id.clone(), known: 0 },
        Query::GetTokens { session: id.clone() },
        Query::GetGit { dir: dir.display().to_string(), op: GitOp::Status },
    ] {
        for s in [&mut window, &mut observer] {
            taken_over(s, ClientMsg::Query { req: 1, query: query.clone() });
        }
    }
    assert_eq!(info(&gui, &id).attention, Attention::Ask, "a question about the machine's files answers nothing");
    assert!(taken_over(&mut window, click(Origin::Human)), "the person's click through a bridge is taken");
    assert_eq!(info(&gui, &id).attention, Attention::None, "and answers");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_claude_started_through_the_proxy_gets_the_same_mark_and_hold() {
    let dir = haetty_testkit::run_dir("permission-proxy");
    let ep = Endpoint(dir.join("rt").join("daemon.sock"));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: None,
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    drop(haetty_daemon::spawn(cfg));
    let end = Instant::now() + Duration::from_secs(30);
    let gui = loop {
        match Client::connect(&ep, Role::Control, "gui") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    };
    let out = dir.join("env.txt");
    let script = format!(
        "printf '%s\\n' \"$PATH\" \"$HAETTY_PROXY_DIR\" \"$HAETTY_CLAUDE_SETTINGS\" > {}; exec sleep 60",
        out.display()
    );
    let id = gui
        .create(CreateSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), script],
            cwd: None,
            env: vec![("PATH".into(), "/usr/bin:/bin".into())],
            size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
            scrollback_limit: 100_000,
            default_fg: [200, 200, 200],
            default_bg: [20, 20, 20],
            palette: vec![],
            cursor_color: None,
            claude_integration: true,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        })
        .unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    while std::fs::read_to_string(&out).map_or(true, |s| s.lines().count() < 3) {
        assert!(Instant::now() < end, "the shell did not write its environment");
        std::thread::sleep(Duration::from_millis(20));
    }
    let env = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = env.lines().collect();
    let bin = dir.join("rt").join("bin");
    assert_eq!(lines[0], format!("{}:/usr/bin:/bin", bin.display()), "the proxy folder first on PATH");
    assert_eq!(lines[1], bin.to_string_lossy());
    let settings = std::fs::read_to_string(lines[2]).unwrap();
    assert!(settings.contains("\"hooks\"") && settings.contains("statusLine"), "the same observing settings");
    assert!(std::fs::symlink_metadata(bin.join("claude")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_link(bin.join("haetty")).unwrap(), std::fs::read_link(bin.join("claude")).unwrap());
    a_proxied_claude_reports(&ep, &gui, &id);
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert!(!Path::new(lines[2]).exists(), "the settings file goes with the session");
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn a_claude_started_through_the_proxy_gets_the_same_mark_and_hold() {
    let dir = haetty_testkit::run_dir("permission-proxy");
    let exe_dir = dir.join("exe");
    std::fs::create_dir_all(&exe_dir).unwrap();
    for name in ["haetty.exe", "haetty-headless.exe"] {
        let to = exe_dir.join(name);
        if std::fs::hard_link(BIN, &to).is_err() {
            std::fs::copy(BIN, &to).unwrap();
        }
    }
    let ep = endpoint(&dir, "permission-proxy");
    struct Stop(std::process::Child);
    impl Drop for Stop {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let daemon = Command::new(exe_dir.join("haetty.exe"))
        .arg("daemon")
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(Stop)
        .unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    let gui = loop {
        match Client::connect(&ep, Role::Control, "gui") {
            Ok(c) => break c,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => panic!("daemon: {e}"),
        }
    };
    let out = dir.join("env.txt");
    let script = format!(
        "[IO.File]::WriteAllLines('{}', [string[]]@($env:PATH, $env:HAETTY_PROXY_DIR, $env:HAETTY_CLAUDE_SETTINGS)); \
         Start-Sleep 60",
        out.display()
    );
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let system = format!(r"{root}\System32;{root}");
    let id = gui
        .create(CreateSpec {
            program: haetty_testkit::fake::powershell().to_string_lossy().into_owned(),
            args: vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script],
            cwd: None,
            env: vec![("PATH".into(), system.clone())],
            size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
            scrollback_limit: 100_000,
            default_fg: [200, 200, 200],
            default_bg: [20, 20, 20],
            palette: vec![],
            cursor_color: None,
            claude_integration: true,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        })
        .unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    while std::fs::read_to_string(&out).map_or(true, |s| s.lines().count() < 3) {
        assert!(Instant::now() < end, "the shell did not write its environment");
        std::thread::sleep(Duration::from_millis(20));
    }
    let env = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = env.lines().collect();
    let bin = dir.join(r"state\run\bin");
    assert_eq!(lines[0], format!("{};{system}", bin.display()), "the proxy folder first on PATH");
    assert_eq!(lines[1], bin.to_string_lossy());
    let settings = std::fs::read_to_string(lines[2]).unwrap();
    assert!(settings.contains("\"hooks\"") && settings.contains("statusLine"), "the same observing settings");
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    let console = len(&exe_dir.join("haetty-headless.exe"));
    assert!(console.is_some());
    assert_eq!((len(&bin.join("claude.exe")), len(&bin.join("haetty.exe"))), (console, console));
    let target = std::fs::read_to_string(bin.join("haetty.path")).unwrap();
    assert_eq!(target.trim(), exe_dir.join("haetty.exe").to_string_lossy(), "haetty.path names the daemon's exe");
    a_proxied_claude_reports(&ep, &gui, &id);
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert!(!Path::new(lines[2]).exists(), "the settings file goes with the session");
    drop(gui);
    drop(daemon);
    haetty_testkit::remove_dir_all(&dir);
}

fn a_proxied_claude_reports(ep: &Endpoint, gui: &Client, id: &str) {
    let id = id.to_string();
    let orch = Client::connect(ep, Role::Control, "orchestrator").unwrap();
    assert_eq!(info(gui, &id).attention, Attention::None);
    hook(ep, &id, "SessionStart", r#"{"session_id":"11111111-2222-3333-4444-555555555555","source":"startup"}"#);
    hook(ep, &id, "UserPromptSubmit", r#"{"session_id":"11111111-2222-3333-4444-555555555555"}"#);
    hook(ep, &id, "PermissionRequest", r#"{"session_id":"11111111-2222-3333-4444-555555555555","tool_name":"Bash"}"#);
    assert_eq!(info(gui, &id).attention, Attention::Ask);
    assert!(!program_write_taken(&orch, &id), "held while the dialog waits, as in a Claude Code tab");
    let m = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 30.0, 40.0);
    gui.send(&ClientMsg::Mouse { session: id.clone(), origin: Origin::Human, mouse: WireMouse::from(&m) }).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(info(gui, &id).attention, Attention::None, "a press answers");
    hook(ep, &id, "Stop", r#"{"session_id":"11111111-2222-3333-4444-555555555555"}"#);
    assert!(program_write_taken(&orch, &id));
    hook(
        ep,
        &id,
        "SessionEnd",
        r#"{"session_id":"11111111-2222-3333-4444-555555555555","reason":"prompt_input_exit"}"#,
    );
    let i = info(gui, &id);
    assert!(i.claude_session.is_empty() && i.attention == Attention::None, "a shell tab again: {i:?}");
    hook(ep, &id, "SessionStart", r#"{"session_id":"66666666-2222-3333-4444-555555555555","source":"startup"}"#);
    hook(ep, &id, "PermissionRequest", r#"{"session_id":"66666666-2222-3333-4444-555555555555","tool_name":"Bash"}"#);
    assert_eq!(info(gui, &id).attention, Attention::Ask);
}

#[test]
fn agent_table_and_session_log_are_read_only_queries() {
    let (dir, ep, gui, id) = fake_claude("permission-agents");
    hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(
        &ep,
        &id,
        "PreToolUse",
        r#"{"session_id":"s","tool_name":"Agent","tool_use_id":"t1","tool_input":{"subagent_type":"Explore","isolation":"worktree"}}"#,
    );
    hook(&ep, &id, "SubagentStart", r#"{"session_id":"s","agent_id":"a1","agent_type":"Explore"}"#);
    hook(
        &ep,
        &id,
        "PostToolUse",
        r#"{"session_id":"s","tool_name":"Agent","tool_use_id":"t1","tool_response":{"status":"async_launched","agentId":"a1","resolvedModel":"claude-haiku-5-5"}}"#,
    );
    hook(
        &ep,
        &id,
        "PreToolUse",
        r#"{"session_id":"s","agent_id":"a1","agent_type":"Explore","tool_name":"Read","tool_input":{"file_path":"/p/src/main.rs"}}"#,
    );
    let st = gui.claude_state(&id).unwrap();
    assert_eq!(st.workers.len(), 1);
    let a = &st.workers[0];
    assert_eq!(
        (a.kind.as_str(), a.model.as_str(), a.tool.as_str(), a.target.as_str()),
        ("Explore", "claude-haiku-5-5", "Read", "main.rs")
    );
    assert!(a.background && a.worktree && a.ended_ms.is_none());
    hook(
        &ep,
        &id,
        "PostToolUse",
        r#"{"session_id":"s","agent_id":"a1","agent_type":"Explore","tool_name":"Edit","tool_input":{"file_path":"/p/src/lib.rs","old_string":"a","new_string":"b"}}"#,
    );
    hook(&ep, &id, "SubagentStop", r#"{"session_id":"s","agent_id":"a1","agent_type":"Explore"}"#);
    hook(&ep, &id, "Stop", r#"{"session_id":"s"}"#);
    let log = gui.session_log(&id).unwrap();
    let kinds: Vec<&str> = log.iter().map(|e| e.kind.as_str()).collect();
    for k in ["agent_start", "edit", "agent_end", "turn_end"] {
        assert!(kinds.contains(&k), "{k} in {kinds:?}");
    }
    let edit = log.iter().find(|e| e.kind == "edit").unwrap();
    assert!(edit.fields.contains(&("file".to_string(), "lib.rs".to_string())), "the file's name only: {edit:?}");
    assert!(log.iter().all(|e| e.fields.iter().all(|(_, v)| !v.contains("/p/"))), "no paths");
    let o = Client::connect(&ep, Role::Observe, "observer").unwrap();
    assert!(o.claude_state(&id).is_err());
    assert!(o.session_log(&id).is_err());
    gui.send(&ClientMsg::SetObservable { session: id.clone(), on: true }).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(o.claude_state(&id).unwrap().workers.len(), 1);
    assert!(!o.session_log(&id).unwrap().is_empty());
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn the_sidebar_taking_the_keyboard_leaves_the_question_and_the_hold() {
    let (dir, ep, gui, id) = fake_claude("permission-sidebar-focus");
    let orch = Client::connect(&ep, Role::Control, "orchestrator").unwrap();
    hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
    assert_eq!(info(&gui, &id).attention, Attention::Ask);
    assert!(!program_write_taken(&orch, &id));
    for _ in 0..3 {
        let _ = gui.list_sessions().unwrap();
        let c = gui.claude_state(&id).unwrap();
        assert_eq!(c.attention, Attention::Ask);
        let _ = gui.session_log(&id).unwrap();
        let _ = gui.get_edit(&id).unwrap();
        assert!(gui.sync(Duration::from_secs(5)));
        assert_eq!(info(&gui, &id).attention, Attention::Ask, "the sidebar's queries are no answer");
        assert!(!program_write_taken(&orch, &id), "and open no hold");
    }
    gui.send(&ClientMsg::Write { session: id.clone(), origin: Origin::Human, bytes: Secret(b"1".to_vec()) }).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(info(&gui, &id).attention, Attention::None, "the person's key after the keyboard came back answers");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn an_edit_block_redrawn_side_by_side_leaves_the_question_and_the_hold() {
    let (dir, ep, gui, id) = fake_claude("permission-inline-diff");
    let orch = Client::connect(&ep, Role::Control, "orchestrator").unwrap();
    let file = dir.join("a.py");
    std::fs::write(&file, "a\nb\nc\n").unwrap();
    let input = format!(r#"{{"file_path":{:?},"old_string":"b","new_string":"B"}}"#, file.to_string_lossy());
    hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(
        &ep,
        &id,
        "PreToolUse",
        &format!(r#"{{"session_id":"s","tool_name":"Edit","tool_use_id":"t1","tool_input":{input}}}"#),
    );
    hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Edit"}"#);
    assert_eq!(info(&gui, &id).attention, Attention::Ask);
    for _ in 0..3 {
        let c = gui.claude_state(&id).unwrap();
        assert_eq!(c.attention, Attention::Ask);
        let _ = gui.patches(&id).unwrap();
        assert!(gui.sync(Duration::from_secs(5)));
        assert_eq!(info(&gui, &id).attention, Attention::Ask, "reading the patch is no answer");
        assert!(!program_write_taken(&orch, &id), "and opens no hold");
    }
    gui.send(&ClientMsg::Write { session: id.clone(), origin: Origin::Human, bytes: Secret(b"1".to_vec()) }).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(info(&gui, &id).attention, Attention::None, "the person's key answers");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_docked_diff_panel_s_resize_and_reads_leave_the_question_and_the_hold() {
    let (dir, ep, gui, id) = fake_claude("permission-diff-dock");
    let orch = Client::connect(&ep, Role::Control, "orchestrator").unwrap();
    hook(&ep, &id, "UserPromptSubmit", r#"{"session_id":"s"}"#);
    hook(&ep, &id, "PermissionRequest", r#"{"session_id":"s","tool_name":"Bash"}"#);
    assert_eq!(info(&gui, &id).attention, Attention::Ask);
    for cols in [80u16, 180, 80] {
        gui.send(&ClientMsg::Resize {
            session: id.clone(),
            size: Grid { cols, rows: 24, cell_width: 0, cell_height: 0 },
        })
        .unwrap();
        let _ = gui.get_edit(&id).unwrap();
        let _ = gui.patches(&id).unwrap();
        let _ = gui.query(Query::GetGitDiff { session: id.clone(), scope: GitScope::Tree { dir: None } });
        assert!(gui.sync(Duration::from_secs(5)));
        assert_eq!(info(&gui, &id).attention, Attention::Ask, "opening or closing the dock is no answer");
        assert!(!program_write_taken(&orch, &id), "and opens no hold");
    }
    gui.send(&ClientMsg::Write { session: id.clone(), origin: Origin::Human, bytes: Secret(b"1".to_vec()) }).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(info(&gui, &id).attention, Attention::None, "the person's key in the program answers");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}
