use std::path::Path;
use std::time::{Duration, Instant};

use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, CreateSpec, DaemonMsg, Grid, Origin, Secret, SessionState};
use haetty_proto::{Client, Role, TaskClient};
use haetty_testkit::platform::{os, shell};

fn start(dir: &Path) -> Endpoint {
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let _ = haetty_daemon::spawn(cfg);
    let end = Instant::now() + Duration::from_secs(30);
    while Client::connect(&ep, Role::Observe, "probe").is_err() {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    ep
}

fn marking(file: &Path) -> CreateSpec {
    let unix = format!("echo started > '{}'; sleep 30", file.display());
    let windows = format!("Set-Content -Path '{}' -Value started; Start-Sleep 30", file.display());
    let (program, args) = shell(os(&unix, &windows));
    CreateSpec {
        program,
        args,
        cwd: None,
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

fn state_of(c: &Client, id: &str) -> SessionState {
    c.list_sessions().unwrap().into_iter().find(|s| s.id == id).expect("the session is listed").state
}

fn wait_for(file: &Path, within: Duration) -> bool {
    let end = Instant::now() + within;
    while Instant::now() < end {
        if file.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn a_held_session_runs_no_program_until_the_person_starts_it() {
    let dir = haetty_testkit::run_dir("held-start");
    let ep = start(&dir);
    let marker = dir.join("started.txt");
    let mut task = TaskClient::connect(&ep, "bot").unwrap();
    let id = task.create_held(marking(&marker), "bot").unwrap();
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    assert_eq!(state_of(&ctl, &id), SessionState::Held);
    let info = ctl.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap();
    assert_eq!(info.pid, None);

    let s = ctl.attach(&id, None).unwrap();
    s.handle.paste(Origin::Human, "typed");
    s.handle.write(Origin::Human, b"typed\n");
    ctl.send(&ClientMsg::Resize {
        session: id.clone(),
        size: Grid { cols: 50, rows: 10, cell_width: 9, cell_height: 18 },
    })
    .unwrap();
    ctl.send(&ClientMsg::Focus { session: id.clone(), focused: true }).unwrap();
    let mut denied = 0;
    while let Some(m) = ctl.next_reply(Duration::from_millis(500)) {
        if matches!(m, DaemonMsg::Denied { .. }) {
            denied += 1;
        }
    }
    assert_eq!(denied, 2, "paste and write to a held session are refused");
    assert!(!wait_for(&marker, Duration::from_millis(800)), "no program ran while held");
    assert_eq!(state_of(&ctl, &id), SessionState::Held);
    assert_eq!(ctl.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap().cols, 50);

    ctl.start_held(&id, Origin::Human).unwrap();
    assert!(wait_for(&marker, Duration::from_secs(10)), "the program ran after the start");
    assert_eq!(state_of(&ctl, &id), SessionState::Running);
    ctl.send(&ClientMsg::StartHeld { session: id.clone(), origin: Origin::Human }).unwrap();
    assert!(matches!(ctl.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "a second start");
    ctl.close(&id).unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn start_held_from_a_program_or_an_observer_is_denied() {
    let dir = haetty_testkit::run_dir("held-denied");
    let ep = start(&dir);
    let marker = dir.join("started.txt");
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = ctl.create_held(marking(&marker), "bot").unwrap();

    ctl.send(&ClientMsg::StartHeld { session: id.clone(), origin: Origin::Program }).unwrap();
    assert!(matches!(ctl.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "Control, Program");

    let obs = Client::connect(&ep, Role::Observe, "watch").unwrap();
    obs.send(&ClientMsg::StartHeld { session: id.clone(), origin: Origin::Human }).unwrap();
    assert!(matches!(obs.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "Observe");
    obs.send(&ClientMsg::CreateHeld { req: 1, spec: marking(&marker), by: "x".into() }).unwrap();
    assert!(matches!(obs.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "Observe creates none");

    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    rep.send(&ClientMsg::StartHeld { session: id.clone(), origin: Origin::Human }).unwrap();
    assert!(matches!(rep.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "Report");

    let mut task = TaskClient::connect(&ep, "bot").unwrap();
    let raw = Client::connect(&ep, Role::Task, "bot").unwrap();
    for m in [
        ClientMsg::ListSessions,
        ClientMsg::StartHeld { session: id.clone(), origin: Origin::Human },
        ClientMsg::Create { req: 1, spec: marking(&marker) },
        ClientMsg::Paste { session: id.clone(), origin: Origin::Human, text: Secret("x".into()) },
        ClientMsg::Close { session: id.clone() },
    ] {
        raw.send(&m).unwrap();
        assert!(matches!(raw.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "{m:?}");
    }
    assert!(!wait_for(&marker, Duration::from_millis(800)), "nothing ran");
    assert_eq!(state_of(&ctl, &id), SessionState::Held);

    let mut many = 0;
    while many < 20 {
        match task.create_held(marking(&marker), "bot") {
            Ok(_) => many += 1,
            Err(_) => break,
        }
    }
    assert!(many < 20, "held sessions are capped");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_failed_start_removes_the_session_and_the_daemon_keeps_serving() {
    let dir = haetty_testkit::run_dir("held-failed");
    let ep = start(&dir);
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let mut spec = marking(&dir.join("never.txt"));
    spec.program = dir.join("no-such-program").to_string_lossy().into_owned();
    spec.args = vec![];
    let id = ctl.create_held(spec, "bot").unwrap();
    assert_eq!(state_of(&ctl, &id), SessionState::Held);
    let err = ctl.start_held(&id, Origin::Human).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::PermissionDenied, "{err}");
    assert!(err.to_string().contains("cannot start"), "{err}");
    assert!(ctl.list_sessions().unwrap().iter().all(|s| s.id != id), "the session is gone");
    let key = haetty_core::KeyInput::parse("x").unwrap();
    ctl.send(&ClientMsg::Resize {
        session: id.clone(),
        size: Grid { cols: 50, rows: 10, cell_width: 9, cell_height: 18 },
    })
    .unwrap();
    ctl.send(&ClientMsg::Focus { session: id.clone(), focused: true }).unwrap();
    ctl.send(&ClientMsg::Key {
        session: id.clone(),
        origin: Origin::Human,
        key: haetty_proto::wire::WireKey::from(&key),
    })
    .unwrap();
    assert!(ctl.sync(Duration::from_secs(5)), "the daemon still answers");
    assert!(ctl.list_sessions().is_ok());
    let again = ctl.create_held(marking(&dir.join("x.txt")), "bot").unwrap();
    assert_eq!(state_of(&ctl, &again), SessionState::Held);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_task_connections_environment_never_reaches_the_worker() {
    let dir = haetty_testkit::run_dir("held-env");
    let ep = start(&dir);
    let out = dir.join("env.txt");
    let tmp = dir.join("env.tmp");
    let unix = format!("env > '{}' && mv '{}' '{}'; sleep 30", tmp.display(), tmp.display(), out.display());
    let windows = format!(
        "Get-ChildItem env: | ForEach-Object {{ \"$($_.Name)=$($_.Value)\" }} | Set-Content -LiteralPath '{}' -Encoding utf8; Move-Item -LiteralPath '{}' -Destination '{}'; Start-Sleep 30",
        tmp.display(),
        tmp.display(),
        out.display()
    );
    let (program, args) = shell(os(&unix, &windows));
    let mut spec = marking(&dir.join("unused.txt"));
    spec.program = program;
    spec.args = args;
    spec.env = vec![("D1_OUTSIDE_VARIABLE".into(), "yes".into())];
    let mut task = TaskClient::connect(&ep, "bot").unwrap();
    let id = task.create_held(spec, "bot").unwrap();
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    ctl.start_held(&id, Origin::Human).unwrap();
    assert!(wait_for(&out, Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(300));
    let env = std::fs::read_to_string(&out).unwrap();
    assert!(!env.contains("D1_OUTSIDE_VARIABLE"), "{env}");
    assert!(env.contains("HAETTY_SESSION"), "the daemon's own variables are there: {env}");
    haetty_testkit::remove_dir_all(&dir);
}
