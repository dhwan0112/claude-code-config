use std::path::PathBuf;
use std::time::{Duration, Instant};

use haetty_core::KeyInput;
use haetty_daemon::Config;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{Attention, ClientMsg, CreateSpec, DaemonMsg, Grid, Origin, Secret, WireColors, WireKey};
use haetty_proto::{Client, RemoteSession, Role};
use haetty_testkit::platform::{os, shell};

fn tmp(name: &str) -> PathBuf {
    haetty_testkit::run_dir(&format!("daemon-{name}"))
}

fn start(dir: &std::path::Path, idle: Duration) -> (Endpoint, std::thread::JoinHandle<std::io::Result<()>>) {
    start_with(dir, idle, haetty_daemon::HEALTH_EVERY)
}

fn start_with(
    dir: &std::path::Path,
    idle: Duration,
    health_every: Duration,
) -> (Endpoint, std::thread::JoinHandle<std::io::Result<()>>) {
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(idle),
        health_every,
    };
    let h = haetty_daemon::spawn(cfg);
    let end = Instant::now() + Duration::from_secs(30);
    while Client::connect(&ep, Role::Observe, "probe").is_err() {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    (ep, h)
}

fn sleeping() -> CreateSpec {
    spec(os("sleep 30", "Start-Sleep 30"))
}

fn integrated(dir: &std::path::Path) -> CreateSpec {
    #[cfg(unix)]
    let mut sp = {
        let _ = dir;
        sleeping()
    };
    #[cfg(windows)]
    let mut sp = {
        let fake = dir.join(r"bin\claude.exe");
        haetty_testkit::fake::named(&fake, "Start-Sleep 30\n");
        let mut sp = spec("");
        sp.program = fake.to_string_lossy().into_owned();
        sp.args = vec![];
        sp
    };
    sp.claude_integration = true;
    sp
}

fn assert_private(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        assert_eq!(std::fs::metadata(path).unwrap().mode() & 0o777, 0o600);
    }
    #[cfg(windows)]
    {
        let out = std::process::Command::new("icacls").arg(path).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let aces: Vec<&str> = text.lines().filter(|l| l.contains(":(")).collect();
        assert_eq!(aces.len(), 1, "one entry, the user's: {text}");
        assert!(aces[0].ends_with(":(F)") && !aces[0].contains("(I)"), "{text}");
    }
}

fn spec(script: &str) -> CreateSpec {
    let (program, args) = shell(script);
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

fn wait_screen(s: &RemoteSession, what: &str, ok: impl Fn(&haetty_core::Snapshot) -> bool) -> haetty_core::Snapshot {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(haetty_core::SessionEvent::Wakeup) = s.events.recv_timeout(Duration::from_millis(100)) {
            let snap = s.handle.snapshot().unwrap();
            if ok(&snap) {
                return snap;
            }
        }
        assert!(Instant::now() < end, "timed out waiting for {what}");
    }
}

fn last_counter(snap: &haetty_core::Snapshot) -> u32 {
    (0..snap.rows)
        .filter_map(|y| snap.row_text(y).strip_prefix("line").and_then(|n| n.trim().parse().ok()))
        .max()
        .unwrap_or(0)
}

fn last_whole_number(text: &str) -> Option<u32> {
    let (whole, _) = text.rsplit_once('\n')?;
    whole.lines().next_back()?.trim().parse().ok()
}

#[test]
fn a_progress_line_still_being_written_is_not_read() {
    for (text, want) in
        [("", None), ("12", None), ("12\n", Some(12)), ("12\n1", Some(12)), ("12\r\n13\r\n", Some(13)), ("12\r", None)]
    {
        assert_eq!(last_whole_number(text), want, "{text:?}");
    }
}

#[test]
fn session_survives_a_dead_client_and_reattaches_with_continuing_seq() {
    let dir = tmp("reattach");
    let (ep, daemon) = start(&dir, Duration::from_secs(2));
    let c = Client::connect(&ep, Role::Control, "gui-1").unwrap();
    let progress = dir.join("progress");
    let at = progress.display().to_string();
    let id = c
        .create(spec(&os(
            "i=0; while [ $i -lt 2000 ]; do echo line$i; echo $i >> '@PROGRESS@'; i=$((i+1)); sleep 0.01; done; sleep 30",
            "for ($i = 0; $i -lt 2000; $i++) { \"line$i\"; [IO.File]::AppendAllText('@PROGRESS@', \"$i`n\"); \
             Start-Sleep -Milliseconds 10 }; Start-Sleep 30",
        )
        .replace("@PROGRESS@", &at)))
        .unwrap();
    let s = c.attach(&id, None).unwrap();
    let first = wait_screen(&s, "line5", |sn| last_counter(sn) >= 5);
    let (seq1, n1) = (first.seq, last_counter(&first));
    c.disconnect();
    drop(s);
    drop(c);
    let went_on =
        haetty_testkit::wait_for("the program to go on with no client attached", Duration::from_secs(60), || {
            std::fs::read_to_string(&progress).ok().and_then(|t| last_whole_number(&t)).filter(|n| *n > n1 + 60)
        });
    let c2 = Client::connect(&ep, Role::Control, "gui-2").unwrap();
    let list = c2.list_sessions().unwrap();
    assert!(list.iter().any(|i| i.id == id), "session listed after the client died: {list:?}");
    let s2 = c2.attach(&id, None).unwrap();
    let again = wait_screen(&s2, "a full frame", |sn| sn.rows == 8);
    assert!(again.seq > seq1, "seq continues: {} after {seq1}", again.seq);
    assert!(
        last_counter(&again) > n1 + 20,
        "output went on while detached: {} after {n1}, the program was at {went_on}",
        last_counter(&again)
    );
    let later = wait_screen(&s2, "more output", |sn| last_counter(sn) > last_counter(&again));
    assert!(later.seq > again.seq);
    c2.close(&id).unwrap();
    drop(s2);
    c2.disconnect();
    drop(c2);
    let end = Instant::now() + Duration::from_secs(30);
    while !daemon.is_finished() {
        assert!(Instant::now() < end, "daemon did not exit when idle");
        std::thread::sleep(Duration::from_millis(100));
    }
    daemon.join().unwrap().unwrap();
    let log = std::fs::read_to_string(dir.join("state/events.log")).unwrap();
    assert!(
        log.contains("\tsession_created\t") && log.contains("\tsession_closed\t") && log.contains("\tdaemon_stop\t"),
        "{log}"
    );
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_refusal_reaches_the_callback_a_client_set_and_the_reply_as_before() {
    let dir = tmp("refusal-callback");
    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    rep.on_denied(move |what| {
        let _ = tx.send(what.to_string());
        false
    });
    rep.send(&ClientMsg::Create { req: 1, spec: spec(os("true", "exit 0")) }).unwrap();
    let told = rx.recv_timeout(Duration::from_secs(5)).expect("the callback was not called");
    assert!(told.starts_with("Create"), "{told}");
    match rep.next_reply(Duration::from_secs(5)) {
        Some(DaemonMsg::Denied { what }) => assert_eq!(what, told, "a refusal the callback did not take"),
        other => panic!("expected the Denied reply as before, got {other:?}"),
    }
}

#[test]
fn a_refusal_a_client_took_is_not_the_answer_to_its_next_requests() {
    let dir = tmp("refusal-taken");
    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = ctl.create_held(spec(os("sleep 30", "Start-Sleep 30")), "bot").unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    ctl.on_denied(move |what| {
        let _ = tx.send(what.to_string());
        true
    });
    ctl.send(&ClientMsg::Paste { session: id.clone(), origin: Origin::Program, text: Secret("x".into()) }).unwrap();
    ctl.send(&ClientMsg::Write { session: id.clone(), origin: Origin::Program, bytes: Secret(b"\r".to_vec()) })
        .unwrap();
    for what in ["Paste", "Write"] {
        let told = rx.recv_timeout(Duration::from_secs(5)).expect("the callback was not called");
        assert!(told.starts_with(what), "{told}");
    }
    assert_eq!(ctl.list_sessions().expect("the list after two refusals").len(), 1);
    ctl.create(spec(os("true", "exit 0"))).expect("a new tab after two refusals");
}

#[test]
fn observe_and_report_clients_cannot_send_input_or_create() {
    let dir = tmp("roles");
    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = ctl
        .create(spec(os("read x; echo got:$x; sleep 30", "$x = [Console]::ReadLine(); \"got:$x\"; Start-Sleep 30")))
        .unwrap();
    let obs = Client::connect(&ep, Role::Observe, "status").unwrap();
    assert_eq!(obs.list_sessions().unwrap().len(), 1);
    let watched = obs.attach(&id, None).unwrap();
    wait_screen(&watched, "first frame", |sn| sn.rows == 8);
    let k = WireKey::from(&KeyInput::parse("x").unwrap());
    obs.send(&ClientMsg::Key { session: id.clone(), origin: Origin::Human, key: k.clone() }).unwrap();
    obs.send(&ClientMsg::Paste { session: id.clone(), origin: Origin::Human, text: Secret("evil\n".into()) }).unwrap();
    obs.send(&ClientMsg::Close { session: id.clone() }).unwrap();
    for what in ["Key", "Paste", "Close"] {
        match obs.next_reply(Duration::from_secs(3)) {
            Some(DaemonMsg::Denied { what: w }) => assert!(w.starts_with(what), "{w}"),
            other => panic!("expected Denied for {what}, got {other:?}"),
        }
    }
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    rep.send(&ClientMsg::Create { req: 1, spec: spec(os("true", "exit 0")) }).unwrap();
    assert!(matches!(rep.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })));
    std::thread::sleep(Duration::from_millis(300));
    let s = ctl.attach(&id, None).unwrap();
    let snap = wait_screen(&s, "frame", |sn| sn.rows == 8);
    assert!(!snap.text().contains("got:"), "observe input reached the program:\n{}", snap.text());
    s.handle.paste(Origin::Human, "ok");
    s.handle.key(Origin::Human, KeyInput::parse("Enter").unwrap());
    wait_screen(&s, "control input", |sn| sn.text().contains("got:ok"));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn claude_reports_reach_the_client_and_gate_program_input() {
    let dir = tmp("claude");
    let (ep, _h) = start(&dir, Duration::from_secs(30));
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    let fake = {
        let fake = bin.join("claude");
        haetty_testkit::executable_script(
            &fake,
            "#!/bin/sh\nprintf '%s\n' \"$@\" > \"$ARGS_FILE\"\necho READY\nexec cat\n",
        );
        fake
    };
    #[cfg(windows)]
    let fake = {
        let fake = bin.join("claude.exe");
        let script = "$args | Set-Content -LiteralPath $env:ARGS_FILE\n'READY'\n\
                      while ($null -ne ($l = [Console]::ReadLine())) { $l }\n";
        haetty_testkit::fake::named(&fake, script);
        fake
    };
    let user = dir.join("user.json");
    std::fs::write(&user, r#"{"model":"x","statusLine":{"type":"command","command":"theirs"}}"#).unwrap();
    let args_file = dir.join("args.txt");

    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let mut sp = spec("");
    sp.program = fake.to_string_lossy().into_owned();
    sp.args =
        vec!["--settings".into(), user.to_string_lossy().into_owned(), "--verbose".into(), "fix the tests".into()];
    sp.env = vec![("ARGS_FILE".into(), args_file.to_string_lossy().into_owned())];
    sp.claude_integration = true;
    let id = gui.create(sp).unwrap();
    let s = gui.attach(&id, None).unwrap();
    wait_screen(&s, "READY", |sn| (0..sn.rows).any(|y| sn.row_text(y).contains("READY")));
    let args: Vec<String> = std::fs::read_to_string(&args_file).unwrap().lines().map(str::to_string).collect();
    assert_eq!(args.len(), 4, "{args:?}");
    assert_eq!(args[0], "--settings", "haetty's --settings comes first, before a prompt: {args:?}");
    assert_eq!(args[2..], ["--verbose".to_string(), "fix the tests".to_string()], "the user's --settings is replaced");
    let path = args[1].clone();
    assert!(path.starts_with(&dir.join("rt").to_string_lossy().to_string()), "{path}");
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(file.contains(r#""args":["hook","PreToolUse"]"#), "{file}");
    assert!(file.contains(r#""model":"x""#) && !file.contains("theirs"), "merged: {file}");
    assert_private(std::path::Path::new(&path));

    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let hook = |event: &str, json: &str, ts: u64| {
        rep.send(&ClientMsg::Hook {
            session: Some(id.clone()),
            event: event.into(),
            json: Secret(json.into()),
            ts_ms: ts,
            snapshot: None,
        })
        .unwrap();
        assert!(rep.sync(Duration::from_secs(5)));
    };
    let wait_info = |what: &str, ok: &dyn Fn(&haetty_proto::wire::ClaudeInfo) -> bool| {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            let _ = s.events.recv_timeout(Duration::from_millis(50));
            let _ = s.handle.snapshot();
            if let Some(i) = s.handle.claude() {
                if ok(&i) {
                    return;
                }
            }
            assert!(Instant::now() < end, "timed out waiting for {what}");
        }
    };
    rep.send(&ClientMsg::StatusLine {
        session: Some(id.clone()),
        json: Secret(r#"{"session_id":"abc-1","context_window":{"used_percentage":42}}"#.into()),
        ts_ms: 1,
    })
    .unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
    wait_info("status line", &|i| i.context_pct == Some(42.0) && i.claude_session == "abc-1");
    hook("PermissionRequest", r#"{"tool_name":"Bash"}"#, 10);
    wait_info("ask", &|i| i.attention == Attention::Ask);

    s.handle.write(Origin::Program, "robot-write\n");
    s.handle.paste(Origin::Program, "robot-paste\n");
    s.handle.key(Origin::Program, KeyInput::parse("x").unwrap());
    s.handle.wheel(Origin::Program, -3, 0, 0, haetty_core::Mods::empty());
    for what in ["Write", "Paste", "Key", "Wheel"] {
        match gui.next_reply(Duration::from_secs(5)) {
            Some(DaemonMsg::Denied { what: w }) => assert!(w.starts_with(what), "{w}"),
            other => panic!("expected Denied for {what}, got {other:?}"),
        }
    }
    s.handle.write(Origin::Human, "human\n");
    let has = |sn: &haetty_core::Snapshot, t: &str| (0..sn.rows).any(|y| sn.row_text(y).contains(t));
    wait_screen(&s, "human input", |sn| has(sn, "human"));
    assert!(!has(&s.handle.snapshot().unwrap(), "robot"));
    gui.send(&ClientMsg::Hook {
        session: Some(id.clone()),
        event: "PostToolUse".into(),
        json: Secret(r#"{"tool_name":"Bash"}"#.into()),
        ts_ms: 99,
        snapshot: None,
    })
    .unwrap();
    gui.send(&ClientMsg::StatusLine { session: Some(id.clone()), json: Secret("{}".into()), ts_ms: 99 }).unwrap();
    for what in ["Hook", "StatusLine"] {
        match gui.next_reply(Duration::from_secs(5)) {
            Some(DaemonMsg::Denied { what: w }) => assert!(w.starts_with(what), "{w}"),
            other => panic!("expected Denied for {what} from Control, got {other:?}"),
        }
    }
    let obs = Client::connect(&ep, Role::Observe, "status").unwrap();
    obs.send(&ClientMsg::Hook {
        session: Some(id.clone()),
        event: "Stop".into(),
        json: Secret("{}".into()),
        ts_ms: 99,
        snapshot: None,
    })
    .unwrap();
    assert!(matches!(obs.next_reply(Duration::from_secs(5)), Some(DaemonMsg::Denied { .. })));
    assert!(gui.sync(Duration::from_secs(5)));
    wait_info("answered", &|i| i.attention == Attention::None && i.asking);
    assert!(s.handle.claude().unwrap().asking, "denied reports changed nothing");

    hook("PostToolUse", r#"{"tool_name":"Bash"}"#, 20);
    s.handle.write(Origin::Program, "robot-held\n");
    match gui.next_reply(Duration::from_secs(5)) {
        Some(DaemonMsg::Denied { what: w }) => assert!(w.starts_with("Write"), "{w}"),
        other => panic!("expected Denied while the turn runs, got {other:?}"),
    }
    assert!(!has(&s.handle.snapshot().unwrap(), "robot-held"));
    hook("Stop", "{}", 30);
    wait_info("released", &|i| i.attention == Attention::Wait && !i.asking);
    s.handle.write(Origin::Program, "robot-after\n");
    wait_screen(&s, "program input after the turn", |sn| has(sn, "robot-after"));
    gui.clear_attention(&id).unwrap();
    wait_info("cleared", &|i| i.attention == Attention::None);

    let plain = gui.create(sleeping()).unwrap();
    rep.send(&ClientMsg::Hook {
        session: Some(plain.clone()),
        event: "Stop".into(),
        json: Secret("{}".into()),
        ts_ms: 1,
        snapshot: None,
    })
    .unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
    rep.send(&ClientMsg::Write { session: id.clone(), origin: Origin::Human, bytes: Secret(b"x".to_vec()) }).unwrap();
    assert!(matches!(rep.next_reply(Duration::from_secs(5)), Some(DaemonMsg::Denied { .. })));

    gui.close(&id).unwrap();
    gui.close(&plain).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert!(!std::path::Path::new(&path).exists(), "settings file removed with the session");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_claude_started_by_its_versions_path_starts_and_gets_the_settings() {
    let dir = tmp("claude-versions");
    let (ep, _h) = start(&dir, Duration::from_secs(30));
    let fake = dir.join("share").join("claude").join("versions").join("9.9.8");
    #[cfg(unix)]
    {
        std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
        haetty_testkit::executable_script(
            &fake,
            "#!/bin/sh\nprintf '%s\n' \"$@\" > \"$ARGS_FILE\"\necho READY\nexec cat\n",
        );
    }
    #[cfg(windows)]
    haetty_testkit::fake::named(
        &fake,
        "$args | Set-Content -LiteralPath $env:ARGS_FILE\n'READY'\nwhile ($null -ne ($l = [Console]::ReadLine())) { $l }\n",
    );
    let args_file = dir.join("args.txt");
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let mut sp = spec("");
    sp.program = fake.to_string_lossy().into_owned();
    sp.args = vec!["--verbose".into(), "fix the tests".into(), "--".into(), "-p".into()];
    sp.env = vec![("ARGS_FILE".into(), args_file.to_string_lossy().into_owned())];
    sp.claude_integration = true;
    let id = gui.create(sp).unwrap();
    let s = gui.attach(&id, None).unwrap();
    wait_screen(&s, "READY", |sn| (0..sn.rows).any(|y| sn.row_text(y).contains("READY")));
    let args: Vec<String> = std::fs::read_to_string(&args_file).unwrap().lines().map(str::to_string).collect();
    assert_eq!(args.len(), 6, "{args:?}");
    assert_eq!(args[0], "--settings", "{args:?}");
    assert!(std::path::Path::new(&args[1]).is_file(), "{args:?}");
    assert_eq!(args[2..], ["--verbose", "fix the tests", "--", "-p"].map(str::to_string), "{args:?}");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_claude_tab_started_as_remote_control_gets_no_settings() {
    let dir = tmp("claude-rc");
    let (ep, _h) = start(&dir, Duration::from_secs(30));
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    let fake = {
        let fake = bin.join("claude");
        haetty_testkit::executable_script(
            &fake,
            "#!/bin/sh\nprintf '%s\n' \"$@\" > \"$ARGS_FILE\"\necho READY\nexec cat\n",
        );
        fake
    };
    #[cfg(windows)]
    let fake = {
        let fake = bin.join("claude.exe");
        haetty_testkit::fake::named(
            &fake,
            "$args | Set-Content -LiteralPath $env:ARGS_FILE\n'READY'\nwhile ($null -ne ($l = [Console]::ReadLine())) { $l }\n",
        );
        fake
    };
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    for (n, given) in [
        vec!["remote-control".to_string(), "--name".into(), "kdh02".into()],
        vec!["rc".to_string()],
        vec!["--remote-control".to_string(), "kdh02".into()],
    ]
    .into_iter()
    .enumerate()
    {
        let args_file = dir.join(format!("args-{n}.txt"));
        let mut sp = spec("");
        sp.program = fake.to_string_lossy().into_owned();
        sp.args = given.clone();
        sp.env = vec![("ARGS_FILE".into(), args_file.to_string_lossy().into_owned())];
        sp.claude_integration = true;
        let id = gui.create(sp).unwrap();
        let s = gui.attach(&id, None).unwrap();
        wait_screen(&s, "READY", |sn| (0..sn.rows).any(|y| sn.row_text(y).contains("READY")));
        let args: Vec<String> = std::fs::read_to_string(&args_file).unwrap().lines().map(str::to_string).collect();
        if given[0].starts_with("--") {
            assert_eq!(args[0], "--settings", "the flag starts a conversation and keeps the settings: {args:?}");
            assert_eq!(args[2..], given[..], "{args:?}");
        } else {
            assert_eq!(args, given, "a subcommand is started as given");
        }
        gui.close(&id).unwrap();
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn friction_reaches_the_event_log() {
    let dir = tmp("friction");
    let (ep, _h) = start(&dir, Duration::from_secs(30));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui
        .create(spec(os(
            "stty -echo; printf ready; read x; sleep 0.08; echo answered; sleep 30",
            "'ready'; do { $k = [Console]::ReadKey($true) } until ($k.Key -eq 'Enter' -or $k.KeyChar -eq [char]10); \
             Start-Sleep -Milliseconds 80; 'answered'; Start-Sleep 30",
        )))
        .unwrap();
    let s = gui.attach(&id, None).unwrap();
    let has = |sn: &haetty_core::Snapshot, t: &str| (0..sn.rows).any(|y| sn.row_text(y).contains(t));
    wait_screen(&s, "ready", |sn| has(sn, "ready"));
    if cfg!(windows) {
        std::thread::sleep(Duration::from_millis(500));
    }
    s.handle.paste(Origin::Human, "secret-typed-text\n");
    wait_screen(&s, "answered", |sn| has(sn, "answered"));
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    rep.send(&ClientMsg::Friction { kind: "x".into(), fields: vec![] }).unwrap();
    assert!(matches!(rep.next_reply(Duration::from_secs(5)), Some(DaemonMsg::Denied { .. })));
    gui.close(&id).unwrap();
    let kinds = ["slow_input", "latency", "gui_slow_draw"];
    let has_kind = |log: &str, kind: &str| log.lines().any(|l| l.split('\t').nth(2) == Some(kind));
    let deadline = Instant::now() + Duration::from_secs(10);
    let log = loop {
        if !has_kind(&std::fs::read_to_string(dir.join("state/events.log")).unwrap_or_default(), "gui_slow_draw") {
            gui.reporter().friction("slow_draw", &[("ms", "21.5".into()), ("full", "true".into())]);
        }
        assert!(gui.sync(Duration::from_secs(5)));
        let log = std::fs::read_to_string(dir.join("state/events.log")).unwrap_or_default();
        if kinds.iter().all(|k| has_kind(&log, k)) || Instant::now() > deadline {
            break log;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let line = |kind: &str| {
        log.lines().find(|l| l.split('\t').nth(2) == Some(kind)).unwrap_or_else(|| panic!("no {kind}: {log}"))
    };
    let slow = line("slow_input");
    let ms: f64 = slow.split("key_to_screen_ms=").nth(1).unwrap().split('\t').next().unwrap().parse().unwrap();
    assert!(ms >= 70.0, "{slow}");
    let lat = line("latency");
    assert!(lat.contains("\tn=1\t") && lat.contains("over_16ms=1"), "{lat}");
    assert!(line("gui_slow_draw").contains("ms=21.5"));
    assert!(!log.contains("secret-typed-text"), "typed text must never reach the log");
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn set_theme_recolours_running_sessions_control_only() {
    use haetty_core::theme::Theme;
    use haetty_core::TermColors;
    let dir = tmp("theme");
    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let classic = Theme::builtin("haetty classic").unwrap();
    let cga = Theme::builtin("IBM 5153 CGA").unwrap();
    let black = Theme::builtin("IBM 5153 CGA (Black)").unwrap();
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let mut sp = spec(os(
        "printf '\\033[31mRED\\033[0m\\n'; sleep 30",
        "Write-Host RED -ForegroundColor DarkRed; Start-Sleep 30",
    ));
    let c0: WireColors = TermColors::of(&classic).into();
    (sp.default_fg, sp.default_bg, sp.palette, sp.cursor_color) =
        (c0.default_fg, c0.default_bg, c0.palette, c0.cursor_color);
    let id = ctl.create(sp).unwrap();
    let s = ctl.attach(&id, None).unwrap();
    let red = |sn: &haetty_core::Snapshot| sn.cell(0, 0).and_then(|c| c.fg);
    wait_screen(&s, "red text in classic", |sn| red(sn) == Some(classic.palette[1]));
    let obs = Client::connect(&ep, Role::Observe, "status").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    for (cl, name) in [(&obs, "Observe"), (&rep, "Report")] {
        cl.send(&ClientMsg::SetTheme { session: id.clone(), colors: TermColors::of(&black).into() }).unwrap();
        match cl.next_reply(Duration::from_secs(3)) {
            Some(DaemonMsg::Denied { what }) => assert!(what.starts_with("SetTheme"), "{name}: {what}"),
            other => panic!("{name}: expected Denied, got {other:?}"),
        }
    }
    std::thread::sleep(Duration::from_millis(300));
    let snap = s.handle.snapshot().unwrap();
    assert_eq!((red(&snap), snap.default_bg), (Some(classic.palette[1]), classic.background), "unchanged");
    s.handle.set_colors(TermColors::of(&cga));
    let snap = wait_screen(&s, "red text in CGA", |sn| red(sn) == Some(cga.palette[1]));
    assert_eq!((snap.default_fg, snap.default_bg), (cga.foreground, cga.background));
    drop(s);
    ctl.disconnect();
    drop(ctl);
    let ctl2 = Client::connect(&ep, Role::Control, "gui-2").unwrap();
    let s2 = ctl2.attach(&id, None).unwrap();
    let snap = wait_screen(&s2, "reattached frame", |sn| sn.rows == 8);
    assert_eq!((red(&snap), snap.default_bg), (Some(cga.palette[1]), cga.background));
    s2.handle.set_colors(TermColors::of(&black));
    wait_screen(&s2, "red text in CGA Black", |sn| {
        red(sn) == Some(black.palette[1]) && sn.default_bg == black.background
    });
    ctl2.close(&id).unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_socket_of_its_own_gives_its_own_run_dir() {
    let shared = PathBuf::from("/shared/haetty");
    let stable = Endpoint(PathBuf::from("/shared/haetty/daemon.sock"));
    assert_eq!(haetty_daemon::instance_run_dir(&stable, shared.clone()), shared);
    let dev = Endpoint(PathBuf::from("/shared/haetty-dev/daemon.sock"));
    assert_eq!(haetty_daemon::instance_run_dir(&dev, shared), PathBuf::from("/shared/haetty-dev"));
}

#[cfg(windows)]
#[test]
fn a_pipe_keeps_the_shared_run_dir() {
    let shared = PathBuf::from(r"C:\state\haetty-dev\run");
    let dev = Endpoint(PathBuf::from(r"\\.\pipe\haetty-dev-S-1-5-21-1"));
    assert_eq!(haetty_daemon::instance_run_dir(&dev, shared.clone()), shared);
}

#[test]
fn a_program_s_exit_code_reaches_its_client_and_the_list() {
    let dir = tmp("exit-code");
    let (ep, daemon) = start(&dir, Duration::from_secs(2));
    let c = Client::connect(&ep, Role::Control, "gui").unwrap();
    for code in [255u32, 3, 0] {
        let id = c.create(spec(&format!("{}; exit {code}", os("sleep 1", "Start-Sleep 1")))).unwrap();
        let s = c.attach(&id, None).unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        let told = loop {
            if let Ok(haetty_core::SessionEvent::Exited(status)) = s.events.recv_timeout(Duration::from_millis(100)) {
                break status.code;
            }
            assert!(Instant::now() < end, "no end of the program that exits with {code}");
        };
        assert_eq!(told, Some(code), "the attached client's event");
        let listed = c.list_sessions().unwrap().into_iter().find(|i| i.id == id).map(|i| i.state);
        assert_eq!(listed, Some(haetty_proto::wire::SessionState::Exited { code: Some(code) }), "the session list");
        c.close(&id).unwrap();
        drop(s);
    }
    assert!(c.sync(Duration::from_secs(5)));
    drop(c);
    daemon.join().unwrap().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_program_s_osc_7501_record_reaches_the_client_only_with_program_status() {
    let dir = tmp("program-status");
    let (ep, daemon) = start(&dir, Duration::from_secs(2));
    let c = Client::connect(&ep, Role::Control, "gui").unwrap();
    let script = os(
        r#"echo ready; read x; printf '\033]7501;state=blocked:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=\007\033]7501;state=done\033\\'; echo sent; sleep 30"#,
        r#"'ready'; $x = [Console]::ReadLine(); $e = [char]27; [Console]::Write("$e]7501;state=blocked:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=$([char]7)$e]7501;state=done$e$([char]92)"); 'sent'; Start-Sleep 30"#,
    );
    for on in [false, true] {
        let mut sp = spec(script);
        sp.program_status = on;
        let id = c.create(sp).unwrap();
        let s = c.attach(&id, None).unwrap();
        #[cfg(windows)]
        {
            let info = c.list_sessions().unwrap().into_iter().find(|i| i.id == id).unwrap();
            assert!(info.pty.starts_with("conpty embedded "), "the ConPTY haetty ships: {}", info.pty);
        }
        wait_screen(&s, "ready", |sn| (0..sn.rows).any(|y| sn.row_text(y).trim() == "ready"));
        s.handle.paste(Origin::Human, "go");
        s.handle.key(Origin::Human, KeyInput::parse("Enter").unwrap());
        let end = Instant::now() + Duration::from_secs(20);
        let mut states = vec![];
        let mut sent = false;
        while !sent {
            assert!(Instant::now() < end, "the program's records were not sent");
            match s.events.recv_timeout(Duration::from_millis(100)) {
                Ok(haetty_core::SessionEvent::ProgramStatus(p)) => states.push(p),
                Ok(haetty_core::SessionEvent::Wakeup) => {
                    let snap = s.handle.snapshot().unwrap();
                    sent = (0..snap.rows).any(|y| snap.row_text(y).trim() == "sent");
                }
                _ => {}
            }
        }
        while let Ok(ev) = s.events.recv_timeout(Duration::from_millis(500)) {
            if let haetty_core::SessionEvent::ProgramStatus(p) = ev {
                states.push(p);
            }
        }
        use haetty_core::{ProgramStatus, StatusKind, StatusState};
        let want = if on {
            vec![
                ProgramStatus { state: StatusState::Blocked, kind: Some(StatusKind::Permission), app: None },
                ProgramStatus { state: StatusState::Done, kind: None, app: None },
            ]
        } else {
            vec![]
        };
        assert_eq!(states, want, "program_status {on}");
        c.close(&id).unwrap();
        drop(s);
    }
    assert!(c.sync(Duration::from_secs(5)));
    drop(c);
    daemon.join().unwrap().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_session_names_its_pty_backend() {
    let dir = tmp("pty-backend");
    let (ep, daemon) = start(&dir, Duration::from_secs(2));
    let c = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = c.create(sleeping()).unwrap();
    let s = c.list_sessions().unwrap().remove(0);
    #[cfg(unix)]
    assert_eq!(s.pty, "unix-pty");
    #[cfg(windows)]
    assert!(s.pty.starts_with("conpty embedded "), "the ConPTY haetty ships: {}", s.pty);
    assert!(!s.system_console_host(), "{}", s.pty);
    c.close(&id).unwrap();
    assert!(c.sync(Duration::from_secs(5)));
    drop(c);
    daemon.join().unwrap().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn a_session_in_windows_own_console_host_says_so_and_runs() {
    let dir = tmp("pty-fallback");
    std::fs::create_dir_all(dir.join("state")).unwrap();
    std::fs::write(dir.join("state").join("conpty"), b"a file where the folder would be").unwrap();
    let (ep, daemon) = start(&dir, Duration::from_secs(2));
    let c = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = c.create(spec("Write-Host ('in-the-' + 'fallback'); Start-Sleep 30")).unwrap();
    let s = c.list_sessions().unwrap().remove(0);
    assert!(s.system_console_host() && s.pty.starts_with("conpty in-box conhost"), "{}", s.pty);
    let r = c.attach(&id, None).unwrap();
    wait_screen(&r, "the program's output in the fallback host", |snap| {
        (0..snap.rows).any(|y| snap.row_text(y).contains("in-the-fallback"))
    });
    c.close(&id).unwrap();
    assert!(c.sync(Duration::from_secs(5)));
    drop(r);
    drop(c);
    daemon.join().unwrap().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn health_counts_the_hourly_line_and_the_idle_exit() {
    let dir = tmp("health");
    let (ep, daemon) = start_with(&dir, Duration::from_secs(2), Duration::from_millis(700));
    let obs = Client::connect(&ep, Role::Observe, "status").unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    let h0 = loop {
        let h = obs.health().unwrap();
        if h.now.clients == 1 || Instant::now() > end {
            break h;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!((h0.now.sessions, h0.now.clients), (0, 1), "{h0:?}");
    #[cfg(any(target_os = "linux", windows))]
    assert!(h0.now.threads.unwrap() >= 2 && h0.now.fds.unwrap() >= 1 && h0.now.anon_kb.unwrap() > 0, "{h0:?}");
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeping()).unwrap();
    let h1 = gui.health().unwrap();
    assert_eq!((h1.now.sessions, h1.now.clients, h1.max.sessions), (1, 2, 1), "{h1:?}");
    assert_eq!(h1.started_ms, h0.started_ms);
    #[cfg(target_os = "linux")]
    assert!(
        h1.max.threads >= h1.now.threads && h1.max.threads >= h0.now.threads && h1.now.threads >= Some(2),
        "threads are counted live and their most is kept: {h0:?} {h1:?}"
    );
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    rep.send(&ClientMsg::GetHealth).unwrap();
    assert!(matches!(rep.next_reply(Duration::from_secs(5)), Some(DaemonMsg::Denied { .. })));
    drop(rep);
    let has_health =
        |log: &str| log.lines().any(|l| l.split('\t').nth(2) == Some("health") && l.contains("\tsessions=1"));
    haetty_testkit::wait_until("a health line that counts the session", Duration::from_secs(30), || {
        has_health(&std::fs::read_to_string(dir.join("state/events.log")).unwrap_or_default())
    });
    let log = std::fs::read_to_string(dir.join("state/events.log")).unwrap();
    let lines: Vec<&str> = log.lines().filter(|l| l.split('\t').nth(2) == Some("health")).collect();
    let line = lines.iter().find(|l| l.contains("\tsessions=1")).unwrap_or_else(|| panic!("{log}"));
    assert!(line.contains("\tthreads=") && line.contains("\tanon_kb="), "{line}");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    let h2 = obs.health().unwrap();
    assert_eq!((h2.now.sessions, h2.max.sessions), (0, 1), "the largest stays: {h2:?}");
    drop(gui);
    drop(obs);
    let gone = Instant::now();
    std::thread::sleep(Duration::from_millis(1000));
    let early = daemon.is_finished();
    let checked = gone.elapsed();
    assert!(
        !early || checked >= Duration::from_millis(1900),
        "ended {checked:?} after the last client left, before its idle time"
    );
    let end = Instant::now() + Duration::from_secs(30);
    while !daemon.is_finished() {
        assert!(Instant::now() < end, "the idle daemon did not end");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(gone.elapsed() >= Duration::from_millis(1900), "{:?}", gone.elapsed());
    daemon.join().unwrap().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_reporter_kept_after_its_client_is_dropped_lets_the_idle_daemon_end() {
    let dir = tmp("reporter-left");
    let (ep, daemon) = start(&dir, Duration::from_secs(2));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeping()).unwrap();
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    let kept = gui.reporter();
    drop(gui);
    let gone = Instant::now();
    let end = gone + Duration::from_secs(20);
    while !daemon.is_finished() {
        assert!(Instant::now() < end, "the daemon still counts the dropped client while its reporter is kept");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(gone.elapsed() >= Duration::from_millis(1900), "{:?}", gone.elapsed());
    kept.friction("panic", &[("what", "after the end".into())]);
    daemon.join().unwrap().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn the_proxys_claude_arguments_come_from_report_only_and_reach_the_claude_state() {
    let dir = tmp("launch-args");
    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let mut sp = sleeping();
    sp.claude_integration = true;
    let id = ctl.create(sp).unwrap();
    let args = vec!["--model".to_string(), "opus".to_string(), "--add-dir".to_string(), "/w/my dir 한글".to_string()];
    ctl.send(&ClientMsg::ClaudeArgs { session: id.clone(), args: Secret(vec!["--x".into()]) }).unwrap();
    assert!(matches!(ctl.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })), "Control may not report");
    let rep = Client::connect(&ep, Role::Report, "claude-proxy").unwrap();
    rep.send(&ClientMsg::ClaudeArgs { session: id.clone(), args: Secret(args.clone()) }).unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
    rep.send(&ClientMsg::Hook {
        session: Some(id.clone()),
        event: "SessionStart".into(),
        json: Secret(r#"{"session_id":"s1","source":"startup"}"#.into()),
        ts_ms: 1,
        snapshot: None,
    })
    .unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
    assert_eq!(ctl.claude_state(&id).unwrap().launch_args.0, args);
    ctl.close(&id).unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn patches_of_edits_for_control_and_observe_only_when_observable() {
    let dir = tmp("patches");
    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = ctl.create(integrated(&dir)).unwrap();
    assert_eq!(ctl.patches(&id).unwrap(), (0, vec![]), "no edit yet");
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let post = r#"{"tool_name":"Edit","tool_use_id":"t1","tool_input":{"file_path":"/w/a.py","old_string":"b","new_string":"B"},"tool_response":{"structuredPatch":[{"oldStart":1,"oldLines":3,"newStart":1,"newLines":3,"lines":[" a","-b","+B"," c"]}]}}"#;
    rep.send(&ClientMsg::Hook {
        session: Some(id.clone()),
        event: "PostToolUse".into(),
        json: Secret(post.into()),
        ts_ms: 10,
        snapshot: None,
    })
    .unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
    let (gen, list) = ctl.patches(&id).unwrap();
    assert_eq!(gen, 1);
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].id.as_str(), list[0].path.as_str(), list[0].done), ("t1", "/w/a.py", true));
    assert_eq!(list[0].hunks[0].lines, [" a", "-b", "+B", " c"]);
    assert!(matches!(ctl.patches("no-such"), Err(e) if e.kind() == std::io::ErrorKind::NotFound));
    let obs = Client::connect(&ep, Role::Observe, "status").unwrap();
    assert!(matches!(obs.patches(&id), Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied));
    ctl.set_observable(&id, true).unwrap();
    assert!(ctl.sync(Duration::from_secs(3)));
    assert_eq!(obs.patches(&id).unwrap().1.len(), 1);
    rep.send(&ClientMsg::GetPatches { session: id.clone() }).unwrap();
    assert!(matches!(rep.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })));
    ctl.close(&id).unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn rows_of_the_scrollback_for_control_and_observe_only_when_observable() {
    let dir = tmp("rows");
    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let mut sp = spec(os(
        "i=0; while [ $i -lt 3000 ]; do echo line$i; i=$((i+1)); done; sleep 30",
        "for ($i = 0; $i -lt 3000; $i++) { \"line$i\" }; Start-Sleep 30",
    ));
    sp.scrollback_limit = 64 << 20;
    let id = ctl.create(sp).unwrap();
    let s = ctl.attach(&id, None).unwrap();
    let snap = wait_screen(&s, "the last line", |sn| sn.text().contains("line2999"));
    let row_text = |r: &haetty_core::TextRow| r.cells.iter().map(|(t, _)| t.as_str()).collect::<String>();
    let top = snap.scrollbar.dropped + snap.scrollbar.offset;
    let got = ctl.rows(&id, top.saturating_sub(2900), 10).unwrap();
    assert_eq!(got.rows.len(), 10);
    let first: u32 = row_text(&got.rows[0]).trim().strip_prefix("line").unwrap().parse().unwrap();
    assert_eq!(row_text(&got.rows[9]).trim(), format!("line{}", first + 9));
    let many = ctl.rows(&id, 0, 100_000).unwrap();
    assert_eq!(many.rows.len(), 2000, "one answer holds 2000 rows at most");
    let past = ctl.rows(&id, top + 1_000_000, 5).unwrap();
    assert!(past.rows.is_empty(), "rows past the end: none");
    assert!(matches!(ctl.rows("no-such", 0, 1), Err(e) if e.kind() == std::io::ErrorKind::NotFound));
    let obs = Client::connect(&ep, Role::Observe, "status").unwrap();
    match obs.rows(&id, top, 1) {
        Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied, "{e}"),
        Ok(r) => panic!("an observer read {} rows of a session that is not observable", r.rows.len()),
    }
    ctl.set_observable(&id, true).unwrap();
    assert!(ctl.sync(Duration::from_secs(3)));
    assert_eq!(obs.rows(&id, top, 3).unwrap().rows.len(), 3);
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    rep.send(&ClientMsg::GetRows { session: id.clone(), from: top, count: 1 }).unwrap();
    assert!(matches!(rep.next_reply(Duration::from_secs(3)), Some(DaemonMsg::Denied { .. })));
    ctl.close(&id).unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn corrections_reach_the_claude_state_an_edit_is_found_by_its_id_and_a_named_check_is_caught() {
    let dir = tmp("corrections");
    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let ctl = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = ctl.create(integrated(&dir)).unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let repo = dir.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join(".haetty")).unwrap();
    std::fs::write(
        repo.join(".haetty").join("lessons.tsv"),
        "# haetty lessons 1: id, time, location, signal, note, group, state, link, evidence, incident\n\
         L1\t2026-12-01T00:00:00Z\t\tnote\tmode bits\texec bits\tencoded\t#137 tools/check-exec.sh\t\t\n",
    )
    .unwrap();
    let cwd = repo.to_string_lossy().into_owned();
    let hook = |event: &str, json: String, ts_ms: u64| {
        rep.send(&ClientMsg::Hook {
            session: Some(id.clone()),
            event: event.into(),
            json: Secret(json),
            ts_ms,
            snapshot: None,
        })
        .unwrap();
    };
    let write = r#"{"tool_name":"Write","tool_use_id":"t1","tool_input":{"file_path":"/w/a.py","content":"x"}}"#;
    hook("UserPromptSubmit", "{}".into(), 10);
    hook("PreToolUse", write.into(), 11);
    hook("PermissionRequest", r#"{"tool_name":"Write","tool_input":{"file_path":"/w/a.py","content":"x"}}"#.into(), 12);
    assert!(rep.sync(Duration::from_secs(5)));
    assert_eq!(ctl.claude_state(&id).unwrap().correction, None, "no mark while the question is open");
    hook("UserPromptSubmit", "{}".into(), 20);
    assert!(rep.sync(Duration::from_secs(5)));
    let c = ctl.claude_state(&id).unwrap().correction.expect("a rejected write is a candidate");
    assert_eq!((c.kind.as_str(), c.file.as_str(), c.evidence.as_str(), c.at_ms), ("rejected", "/w/a.py", "t1", 20));
    let edit = r#"{"tool_name":"Edit","tool_use_id":"t2","tool_input":{"file_path":"/w/b.py","old_string":"b","new_string":"B"}}"#;
    hook("PostToolUse", edit.into(), 30);
    assert!(rep.sync(Duration::from_secs(5)));
    assert_eq!(ctl.get_edit_by(&id, Some("t2")).unwrap().map(|e| e.meta.path), Some("/w/b.py".into()));
    assert!(ctl.get_edit_by(&id, Some("t9")).unwrap().is_none(), "an unknown id is no evidence");
    let fail = format!(
        r#"{{"tool_name":"Bash","tool_use_id":"t3","cwd":{cwd:?},"tool_input":{{"command":"tools/check-exec.sh"}},"error":"FAIL tools/check-exec.sh: 1 file","is_interrupt":false}}"#
    );
    hook("PostToolUseFailure", fail, 40);
    assert!(rep.sync(Duration::from_secs(5)));
    let log = ctl.session_log(&id).unwrap();
    let caught = log.iter().find(|e| e.kind == "lesson_caught").expect("the named check's group is caught");
    assert!(caught.fields.contains(&("group".into(), "exec bits".into())), "{:?}", caught.fields);
    let text = std::fs::read_to_string(dir.join("state").join("events.log")).unwrap();
    assert!(!text.contains("FAIL tools/check-exec.sh: 1 file"), "the failure's text is not logged");
    ctl.close(&id).unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_program_that_does_not_exist_is_answered_with_the_text_the_window_knows() {
    let dir = tmp("no-program");
    let (ep, daemon) = start(&dir, Duration::from_secs(1));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let mut by_path = sleeping();
    by_path.program = dir.join("no-such-program").to_string_lossy().into_owned();
    by_path.args = vec![];
    let mut by_name = sleeping();
    by_name.program = "haetty-no-such-program-on-the-path".into();
    by_name.args = vec!["--help".into()];
    for spec in [by_path, by_name] {
        let program = spec.program.clone();
        let err = gui.create(spec).unwrap_err().to_string();
        assert!(err.starts_with(haetty_daemon::CANNOT_START), "{program}: {err}");
    }
    assert!(gui.list_sessions().unwrap().is_empty(), "nothing is left of the two");
    drop(gui);
    daemon.join().unwrap().unwrap();
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn a_tab_that_left_a_program_running_closes_at_once_and_the_program_runs_on() {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    let dir = tmp("left-running");
    struct Ended(windows_sys::Win32::Foundation::HANDLE);
    impl Drop for Ended {
        fn drop(&mut self) {
            unsafe { TerminateProcess(self.0, 9) };
            unsafe { CloseHandle(self.0) };
        }
    }

    let (ep, _daemon) = start(&dir, Duration::from_secs(60));
    let main = Client::connect(&ep, Role::Control, "main").unwrap();
    let (told, script) = (dir.join("told"), dir.join("starts.ps1"));
    haetty_testkit::fake::write_script(
        &script,
        "param([string]$Told)\n$s = New-Object Diagnostics.ProcessStartInfo 'ping.exe', '-n 120 127.0.0.1'\n\
         $s.UseShellExecute = $false\n$s.CreateNoWindow = $true\n$p = [Diagnostics.Process]::Start($s)\n\
         [IO.File]::WriteAllText(\"$Told.tmp\", \"$($p.Id)\")\n[IO.File]::Move(\"$Told.tmp\", $Told)\nStart-Sleep 600\n",
    );
    let mut tab = sleeping();
    tab.program = haetty_testkit::fake::powershell().display().to_string();
    tab.args = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"].map(String::from).to_vec();
    tab.args.extend([script.display().to_string(), told.display().to_string()]);
    let id = main.create(tab).unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    while !told.exists() {
        assert!(Instant::now() < end, "the tab's program started nothing");
        std::thread::sleep(Duration::from_millis(50));
    }
    let pid: u32 = std::fs::read_to_string(&told).unwrap().parse().unwrap();
    let left = Ended(unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid) });
    assert!(!left.0.is_null(), "what the tab had started runs");
    let closed = Instant::now();
    main.close(&id).unwrap();
    let other = main.create(sleeping()).unwrap();
    assert!(closed.elapsed() < Duration::from_secs(5), "another tab waited {:?}", closed.elapsed());
    std::thread::sleep(Duration::from_secs(8).saturating_sub(closed.elapsed()));
    let runs = unsafe { WaitForSingleObject(left.0, 0) } != WAIT_OBJECT_0;
    assert!(runs, "what the tab had started without its console runs on");
    main.close(&other).unwrap();
}
