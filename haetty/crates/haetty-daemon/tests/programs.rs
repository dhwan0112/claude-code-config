use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_cc::msg::Mode;
use haetty_daemon::{Config, HostPolicy};
use haetty_proto::paths::Endpoint;
#[cfg(unix)]
use haetty_proto::wire::Attention;
use haetty_proto::wire::{
    ClientMsg, CreateSpec, Grid, MessageState, Origin, ProgramKind, ProgramSource, ProgramState, Secret, SessionInfo,
    SessionState,
};
use haetty_proto::{Client, ObserverClient, Role};
use haetty_testkit::platform::{os, shell};

type Table = Arc<Mutex<HashMap<String, HostPolicy>>>;

fn tmp(name: &str) -> PathBuf {
    haetty_testkit::run_dir(&format!("programs-{name}"))
}

fn start_with(dir: &Path, table: Table) -> Endpoint {
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let policy: haetty_daemon::Policy = Box::new(move |h| table.lock().unwrap().get(h).copied().unwrap_or_default());
    let _ = haetty_daemon::spawn_full(cfg, None, Some(policy));
    let end = Instant::now() + Duration::from_secs(30);
    while Client::connect(&ep, Role::Observe, "probe").is_err() {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    ep
}

fn start(dir: &Path) -> Endpoint {
    start_with(dir, Arc::new(Mutex::new(HashMap::new())))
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

fn sleeper() -> CreateSpec {
    spec(os("sleep 60", "Start-Sleep 60"))
}

fn sleeper_named(dir: &Path, name: &str) -> CreateSpec {
    #[cfg(unix)]
    let bin = {
        let bin = dir.join("bin").join(name);
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        haetty_testkit::executable_script(&bin, "#!/bin/sh\nsleep 60\n");
        bin
    };
    #[cfg(windows)]
    let bin = {
        let bin = dir.join("bin").join(format!("{name}.exe"));
        haetty_testkit::fake::named(&bin, "Start-Sleep -Seconds 60\n");
        bin
    };
    let mut sp = spec("");
    sp.program = bin.to_string_lossy().into_owned();
    sp.args = vec![];
    sp
}

fn report(rep: &Client, session: &str, event: &str, json: &str) {
    rep.send(&ClientMsg::Hook {
        session: Some(session.to_string()),
        event: event.into(),
        json: Secret(json.into()),
        ts_ms: 1,
        snapshot: None,
    })
    .unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
}

fn info(c: &Client, id: &str) -> SessionInfo {
    c.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap()
}

fn mark_of(c: &Client, id: &str) -> Option<(ProgramKind, ProgramState, ProgramSource)> {
    info(c, id).program_mark.map(|m| (m.program, m.state, m.source))
}

fn until_mark(c: &Client, id: &str, want: Option<(ProgramKind, ProgramState, ProgramSource)>) {
    haetty_testkit::wait_until(&format!("the mark {want:?}"), Duration::from_secs(20), || mark_of(c, id) == want);
}

fn events(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("state/events.log")).unwrap_or_default()
}

fn program_lines(dir: &Path) -> Vec<String> {
    events(dir).lines().filter(|l| l.split('\t').nth(2) == Some("program")).map(String::from).collect()
}

const AGY: ProgramKind = ProgramKind::Agy;
const HOOKS: ProgramSource = ProgramSource::Hooks;

#[test]
fn an_agy_sequence_reaches_the_list_the_screen_the_log_and_an_attached_client() {
    let dir = tmp("agy");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper_named(&dir, "agy")).unwrap();
    gui.set_observable(&id, true).unwrap();
    let attached = gui.attach(&id, None).unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let mut obs = ObserverClient::connect(&ep, "screen").unwrap();
    assert_eq!(mark_of(&gui, &id), None, "no mark before a report");

    let steps: [(&str, &str, ProgramState); 7] = [
        (
            "agy:SessionStart",
            r#"{"hookEventName":"SessionStart","conversationId":"c1","cwd":"/w"}"#,
            ProgramState::Waiting,
        ),
        ("agy:PreInvocation", r#"{"hookEventName":"PreInvocation","invocationNum":1}"#, ProgramState::Working),
        (
            "agy:PreToolUse",
            r#"{"hookEventName":"PreToolUse","toolCall":{"name":"run_command"}}"#,
            ProgramState::Working,
        ),
        (
            "agy:PostToolUse",
            r#"{"hookEventName":"PostToolUse","toolCall":{"name":"run_command"},"error":""}"#,
            ProgramState::Working,
        ),
        ("agy:Stop", r#"{"hookEventName":"Stop","fullyIdle":false,"continuationActive":true}"#, ProgramState::Working),
        ("agy:Stop", r#"{"hookEventName":"Stop","fullyIdle":true}"#, ProgramState::Done),
        ("agy:Stop", r#"{"hookEventName":"Stop","error":"quota"}"#, ProgramState::Error),
    ];
    for (event, json, state) in steps {
        report(&rep, &id, event, json);
        assert_eq!(mark_of(&gui, &id), Some((AGY, state, HOOKS)), "{event} {json}");
    }
    let seen = obs.screen(&id).unwrap().program_mark.expect("the screen carries the mark");
    assert_eq!((seen.program, seen.state, seen.source), (AGY, ProgramState::Error, HOOKS));
    assert!(seen.since_ms > 0);
    haetty_testkit::wait_until("the attached client's copy", Duration::from_secs(20), || {
        attached.handle.program_mark().map(|m| m.state) == Some(ProgramState::Error)
    });

    report(&rep, &id, "agy:", r#"{"hookEventName":"PreInvocation"}"#);
    assert_eq!(mark_of(&gui, &id).map(|m| m.1), Some(ProgramState::Working), "the event name read from the JSON");

    let kept = info(&gui, &id).program_mark.unwrap();
    report(&rep, &id, "agy:PreToolUse", "{}");
    assert_eq!(info(&gui, &id).program_mark, Some(kept), "the same state again changes nothing, not even its time");

    let lines = program_lines(&dir);
    let states: Vec<String> = lines
        .iter()
        .map(|l| l.split('\t').skip(3).find_map(|f| f.strip_prefix("state=")).unwrap_or("?").to_string())
        .collect();
    assert_eq!(states, ["waits", "working", "done", "error", "working"].map(String::from), "{lines:?}");
    assert!(lines.iter().all(|l| l.contains("program=agy") && l.contains("source=hooks")), "{lines:?}");

    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_report_that_is_not_json_or_names_no_program_changes_nothing() {
    let dir = tmp("junk");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper()).unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    report(&rep, &id, "agy:PreInvocation", "not json");
    report(&rep, &id, "gemini:PreInvocation", r#"{"hookEventName":"PreInvocation"}"#);
    report(&rep, &id, "opencode:PreInvocation", r#"{"hookEventName":"PreInvocation"}"#);
    report(&rep, &id, "agy:Unheard", "{}");
    report(&rep, "no-such-session", "agy:PreInvocation", "{}");
    assert_eq!(mark_of(&gui, &id), None);
    assert!(program_lines(&dir).is_empty());
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
fn proxy_shell() -> CreateSpec {
    let mut sp = spec(os("exec sleep 60", "Start-Sleep 60"));
    sp.claude_integration = true;
    sp
}

#[cfg(unix)]
#[test]
fn a_shell_tab_with_claude_integration_off_gets_no_proxy_folder_and_no_settings_and_with_it_on_it_does() {
    let dir = tmp("integration-off");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let proxy_dir = dir.join("rt").join("bin");
    let env_of = |integration: bool, name: &str| {
        let out = dir.join(format!("{name}.env"));
        let tmp = dir.join(format!("{name}.tmp"));
        let mut sp =
            spec(&format!("env > '{}' && mv '{}' '{}'; exec sleep 60", tmp.display(), tmp.display(), out.display()));
        sp.claude_integration = integration;
        let id = gui.create(sp).unwrap();
        let text = haetty_testkit::wait_for(&format!("{name}'s environment"), Duration::from_secs(20), || {
            std::fs::read_to_string(&out).ok()
        });
        (id, text)
    };
    let path_of = |env: &str| {
        env.lines().find_map(|l| l.strip_prefix("PATH=")).map(|p| std::env::split_paths(p).collect::<Vec<_>>())
    };
    let (off_id, off) = env_of(false, "off");
    assert!(!off.lines().any(|l| l.starts_with("HAETTY_PROXY_DIR=")), "{off}");
    assert!(!off.lines().any(|l| l.starts_with("HAETTY_CLAUDE_SETTINGS=")), "{off}");
    assert!(!path_of(&off).unwrap_or_default().contains(&proxy_dir), "{off}");
    let (on_id, on) = env_of(true, "on");
    assert!(on.lines().any(|l| l == format!("HAETTY_PROXY_DIR={}", proxy_dir.display())), "{on}");
    assert!(on.lines().any(|l| l.starts_with("HAETTY_CLAUDE_SETTINGS=")), "{on}");
    assert_eq!(path_of(&on).unwrap_or_default().first(), Some(&proxy_dir), "{on}");
    for id in [off_id, on_id] {
        gui.close(&id).unwrap();
    }
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_program_report_never_sets_claude_attention_or_asking_or_creates_a_claude_in_a_proxy_tab() {
    let dir = tmp("proxy");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let id = gui.create(proxy_shell()).unwrap();
    let attached = gui.attach(&id, None).unwrap();

    let ask = r#"{"hook_event_name":"PermissionRequest","tool_name":"Bash","permission_mode":"default"}"#;
    for event in ["codex:PermissionRequest", "codex:Stop", "agy:PreToolUse", "codex:"] {
        report(&rep, &id, event, ask);
        let i = info(&gui, &id);
        assert_eq!((i.attention, i.busy, i.turns), (Attention::None, false, 0), "{event}");
        assert!(i.claude_session.is_empty() && i.report.is_none(), "{event}");
        assert!(attached.handle.claude().is_none(), "{event}: no Claude was created");
    }
    assert!(gui.sync(Duration::from_secs(5)));
    assert!(attached.handle.claude().is_none());
    assert!(!events(&dir).contains("claude_started"), "no Claude started");
    assert!(!events(&dir).lines().any(|l| l.split('\t').nth(2) == Some("attention")));

    let other = gui.create(proxy_shell()).unwrap();
    report(&rep, &other, "PermissionRequest", ask);
    assert_eq!(info(&gui, &other).attention, Attention::Ask, "the same event without a prefix is Claude's");
    assert!(events(&dir).contains("claude_started"));
    gui.close(&other).unwrap();
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_program_payload_with_permission_mode_leaves_the_bypass_judgement_as_it_was() {
    let dir = tmp("bypass");
    let table: Table = Arc::new(Mutex::new(HashMap::from([(
        "kramers".to_string(),
        HostPolicy { mode: Mode::Receive, bypass: false },
    )])));
    let ep = start_with(&dir, table);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let id = gui.create(claude_tab(&dir)).unwrap();
    report(&rep, &id, "SessionStart", "{}");
    let relay = Client::connect(&ep, Role::Control, "relay").unwrap();
    relay.relay("kramers", true).unwrap();
    assert!(relay.sync(Duration::from_secs(5)));
    let send = || relay.relay_in("kramers", "t3", &id, false, 1, "hi").unwrap();
    let bypass = r#"{"hookEventName":"PreToolUse","permission_mode":"bypassPermissions"}"#;

    assert!(send().is_ok(), "a session that asks takes the message");
    report(&rep, &id, "agy:PreToolUse", bypass);
    report(&rep, &id, "codex:PreToolUse", bypass);
    assert!(send().is_ok(), "a program's permission_mode is not the session's mode");

    report(&rep, &id, "PreToolUse", bypass);
    assert!(send().unwrap_err().contains("without permission questions"), "Claude's own report is read as before");
    report(&rep, &id, "agy:PreToolUse", r#"{"hookEventName":"PreToolUse","permission_mode":"default"}"#);
    assert!(send().unwrap_err().contains("without permission questions"), "a program's mode never lifts Claude's");
    report(&rep, &id, "PreToolUse", r#"{"hookEventName":"PreToolUse","permission_mode":"default"}"#);
    assert!(send().is_ok(), "Claude's own report lifts it");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

fn claude_tab(dir: &Path) -> CreateSpec {
    #[cfg(unix)]
    {
        let _ = dir;
        proxy_shell()
    }
    #[cfg(windows)]
    {
        let fake = dir.join(r"bin\claude.exe");
        haetty_testkit::fake::named(&fake, "Start-Sleep 60\n");
        let mut sp = spec("");
        sp.program = fake.to_string_lossy().into_owned();
        sp.args = vec![];
        sp.claude_integration = true;
        sp
    }
}

#[test]
fn a_codex_hook_inside_a_claude_tab_neither_lifts_its_bypass_nor_leaves_a_mark() {
    let dir = tmp("bypass-claude-tab");
    let table: Table = Arc::new(Mutex::new(HashMap::from([(
        "kramers".to_string(),
        HostPolicy { mode: Mode::Receive, bypass: false },
    )])));
    let ep = start_with(&dir, table);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let id = gui.create(claude_tab(&dir)).unwrap();
    let relay = Client::connect(&ep, Role::Control, "relay").unwrap();
    relay.relay("kramers", true).unwrap();
    assert!(relay.sync(Duration::from_secs(5)));
    let send = || relay.relay_in("kramers", "t4", &id, false, 1, "hi").unwrap();

    report(&rep, &id, "PreToolUse", r#"{"hook_event_name":"PreToolUse","permission_mode":"bypassPermissions"}"#);
    assert!(send().unwrap_err().contains("without permission questions"), "Claude runs in bypass mode");
    let default = r#"{"hook_event_name":"PreToolUse","permission_mode":"default"}"#;
    for event in ["codex:PreToolUse", "agy:PreToolUse"] {
        report(&rep, &id, event, default);
        assert!(send().unwrap_err().contains("without permission questions"), "{event}");
        assert_eq!(mark_of(&gui, &id), None, "{event}: the Claude tab keeps no program mark");
    }
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

fn refusals(dir: &Path) -> Vec<String> {
    events(dir).lines().filter(|l| l.split('\t').nth(2) == Some("message_refused")).map(String::from).collect()
}

#[test]
fn a_message_to_a_tab_without_claude_code_is_refused_and_leaves_nothing_behind() {
    let dir = tmp("refuse");
    let table: Table = Arc::new(Mutex::new(HashMap::from([(
        "kramers".to_string(),
        HostPolicy { mode: Mode::Receive, bypass: false },
    )])));
    let ep = start_with(&dir, table);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let relay = Client::connect(&ep, Role::Control, "relay").unwrap();
    relay.relay("kramers", true).unwrap();
    let shell = gui.create(sleeper()).unwrap();
    let agy = gui.create(sleeper_named(&dir, "agy")).unwrap();
    report(&rep, &agy, "agy:PreInvocation", "{}");
    until_mark(&gui, &agy, Some((AGY, ProgramState::Working, HOOKS)));
    let mut off = claude_tab(&dir);
    off.program = sleeper_named(&dir, "claude").program;
    off.args = vec![];
    off.claude_integration = false;
    let off = gui.create(off).unwrap();
    let ended = gui.create(spec("exit 3")).unwrap();
    haetty_testkit::wait_until("the program to end", Duration::from_secs(20), || {
        matches!(info(&gui, &ended).state, SessionState::Exited { .. })
    });
    let only = "haetty delivers messages to Claude Code tabs only";
    let cases = [
        (&shell, format!("no Claude Code runs in session {shell} now")),
        (&agy, format!("session {agy} runs agy; {only}")),
        (
            &off,
            format!("session {off} runs Claude Code without haetty's integration; no message can be delivered there"),
        ),
        (&ended, format!("no Claude Code runs in session {ended} now")),
    ];
    for (to, want) in &cases {
        let said = gui.send_message(None, "", Some(to), false, "secret words").unwrap().unwrap_err();
        assert_eq!(&said, want);
        let said = gui.send_message(Some(&shell), "", Some(to), true, "secret words").unwrap().unwrap_err();
        assert_eq!(&said, want, "an ask");
        let said = relay.relay_in("kramers", "t3", to, false, 1, "secret words").unwrap().unwrap_err();
        assert_eq!(&said, want, "another machine");
        assert_eq!(info(&gui, to).messages.queued, 0);
    }
    assert!(gui.messages(None).unwrap().is_empty(), "nothing was stored");
    assert!(!info(&gui, &shell).messages.asking, "the refused ask is not open");
    let lines = refusals(&dir);
    assert_eq!(lines.len(), 12, "one line for each: {lines:?}");
    assert!(lines.iter().all(|l| l.contains("no_claude") && l.contains("12")), "{lines:?}");
    assert!(!events(&dir).contains("secret"), "the log never holds the text");
    assert!(!events(&dir).contains("message_queued"));
    for id in [shell, agy, off, ended] {
        gui.close(&id).unwrap();
    }
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn an_answer_a_first_turn_and_a_held_worker_are_not_refused() {
    let dir = tmp("refuse-not");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let asker = gui.create(sleeper()).unwrap();
    let ask = gui.send_message(Some(&asker), "", None, true, "which?").unwrap().unwrap();
    let other = gui.create(sleeper()).unwrap();
    let e = gui.send_message(Some(&other), "", Some(&asker), true, "a question is no answer").unwrap();
    assert!(e.unwrap_err().starts_with("no Claude Code runs"));
    let answer = gui.send_message(None, "", Some(&asker), false, "this one").unwrap().unwrap();
    let state = |id: u64| gui.messages(None).unwrap().into_iter().find(|m| m.id == id).unwrap().state;
    assert_eq!((state(ask), state(answer)), (MessageState::Answered, MessageState::Answered));
    let late = gui.send_message(None, "", Some(&asker), false, "once more").unwrap();
    assert!(late.is_err(), "the ask is closed: the tab is a shell again");

    let fresh = gui.create(claude_tab(&dir)).unwrap();
    report(&rep, &fresh, "SessionStart", "{}");
    let id = gui.send_message(None, "", Some(&fresh), false, "before the first turn").unwrap().unwrap();
    assert_eq!(state(id), MessageState::Queued);
    let held = gui.create_held(sleeper(), "test").unwrap();
    let id = gui.send_message(None, "", Some(&held), false, "when you start").unwrap().unwrap();
    assert_eq!(state(id), MessageState::Queued);
    assert_eq!(refusals(&dir).len(), 2);
    for id in [asker, other, fresh, held] {
        gui.close(&id).unwrap();
    }
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_message_queued_before_claude_ends_in_a_shell_tab_stays_and_the_next_is_refused() {
    let dir = tmp("refuse-ended");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let id = gui.create(proxy_shell()).unwrap();
    report(&rep, &id, "UserPromptSubmit", "{}");
    let first = gui.send_message(None, "", Some(&id), false, "one").unwrap().unwrap();
    report(&rep, &id, "SessionEnd", "{}");
    let second = gui.send_message(None, "", Some(&id), false, "two").unwrap().unwrap_err();
    assert_eq!(second, format!("no Claude Code runs in session {id} now"));
    let kept = gui.messages(Some(&id)).unwrap();
    assert_eq!(kept.iter().map(|m| (m.id, m.state)).collect::<Vec<_>>(), [(first, MessageState::Queued)]);
    report(&rep, &id, "UserPromptSubmit", "{}");
    report(&rep, &id, "Stop", "{}");
    haetty_testkit::wait_until("the kept message to arrive at the next Claude Code", Duration::from_secs(20), || {
        gui.messages(Some(&id)).unwrap().iter().any(|m| m.id == first && m.state == MessageState::Delivered)
    });
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

fn osc(state: &str) -> String {
    format!("state={state}")
}

#[test]
fn an_osc_7501_record_of_opencode_in_a_local_tab_is_stored_logged_and_cleared() {
    let dir = tmp("osc");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let unix = format!(
        "echo ready; read a; printf '\\033]7501;{w}:app=opencode\\007'; read b; \
         printf '\\033]7501;{b}:kind=permission:app=opencode\\007'; read c; printf '\\033]7501;{c}:app=opencode\\007'; \
         read d; printf '\\033]7501;{w}:app=brew\\007\\033]7501;{d}\\007'; echo ended; sleep 60",
        w = osc("working"),
        b = osc("blocked"),
        c = osc("clear"),
        d = osc("done"),
    );
    let windows = format!(
        "'ready'; $null = [Console]::ReadLine(); $e = [char]27; $b = [char]7; \
         [Console]::Write(\"$e]7501;{w}:app=opencode$b\"); $null = [Console]::ReadLine(); \
         [Console]::Write(\"$e]7501;{b}:kind=permission:app=opencode$b\"); $null = [Console]::ReadLine(); \
         [Console]::Write(\"$e]7501;{c}:app=opencode$b\"); $null = [Console]::ReadLine(); \
         [Console]::Write(\"$e]7501;{w}:app=brew$b$e]7501;{d}$b\"); 'ended'; Start-Sleep 60",
        w = osc("working"),
        b = osc("blocked"),
        c = osc("clear"),
        d = osc("done"),
    );
    let mut sp = spec(os(&unix, &windows));
    sp.program_status = true;
    let id = gui.create(sp).unwrap();
    let s = gui.attach(&id, None).unwrap();
    wait_text(&s, "ready");
    let go = || {
        s.handle.paste(Origin::Human, "go");
        s.handle.key(Origin::Human, haetty_core::KeyInput::parse("Enter").unwrap());
    };
    let osc_mark = |state| Some((ProgramKind::OpenCode, state, ProgramSource::Osc));
    go();
    until_mark(&gui, &id, osc_mark(ProgramState::Working));
    go();
    until_mark(&gui, &id, osc_mark(ProgramState::Asking));
    haetty_testkit::wait_until("the client's copy", Duration::from_secs(20), || {
        s.handle.program_mark().map(|m| m.state) == Some(ProgramState::Asking)
    });
    go();
    until_mark(&gui, &id, None);
    haetty_testkit::wait_until("the client's copy to clear", Duration::from_secs(20), || {
        s.handle.program_mark().is_none()
    });
    go();
    wait_text(&s, "ended");
    assert_eq!(mark_of(&gui, &id), None, "another app, and a record with no app, store nothing");

    let lines = program_lines(&dir);
    let states: Vec<&str> =
        lines.iter().filter_map(|l| l.split('\t').skip(3).find_map(|f| f.strip_prefix("state="))).collect();
    assert_eq!(states, ["working", "asks", "clear"], "{lines:?}");
    assert!(lines.iter().all(|l| l.contains("program=opencode") && l.contains("source=osc")), "{lines:?}");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

fn wait_text(s: &haetty_proto::RemoteSession, text: &str) {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(haetty_core::SessionEvent::Wakeup) = s.events.recv_timeout(Duration::from_millis(100)) {
            let snap = s.handle.snapshot().unwrap();
            if (0..snap.rows).any(|y| snap.row_text(y).trim() == text) {
                return;
            }
        }
        assert!(Instant::now() < end, "timed out waiting for {text}");
    }
}

#[test]
fn the_mark_goes_when_the_program_exits() {
    let dir = tmp("exit");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let unix = "printf '\\033]7501;state=working:app=opencode\\007'; sleep 4";
    let windows = "$e = [char]27; [Console]::Write(\"$e]7501;state=working:app=opencode$([char]7)\"); Start-Sleep 4";
    let mut sp = spec(os(unix, windows));
    sp.program_status = true;
    let id = gui.create(sp).unwrap();
    until_mark(&gui, &id, Some((ProgramKind::OpenCode, ProgramState::Working, ProgramSource::Osc)));
    haetty_testkit::wait_until("the program to end", Duration::from_secs(30), || {
        matches!(info(&gui, &id).state, SessionState::Exited { .. })
    });
    assert_eq!(mark_of(&gui, &id), None, "an exited tab has no state");
    assert!(program_lines(&dir).last().is_some_and(|l| l.contains("state=clear")));
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_claude_tab_keeps_its_own_state_and_stores_no_program_mark() {
    let dir = tmp("claude-tab");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    #[cfg(unix)]
    let fake = {
        let fake = dir.join("bin/claude");
        std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
        haetty_testkit::executable_script(
            &fake,
            "#!/bin/sh\nprintf '\\033]7501;state=working:app=opencode\\007'\nexec sleep 60\n",
        );
        fake
    };
    #[cfg(windows)]
    let fake = {
        let fake = dir.join(r"bin\claude.exe");
        haetty_testkit::fake::named(
            &fake,
            "$e = [char]27; [Console]::Write(\"$e]7501;state=working:app=opencode$([char]7)\"); Start-Sleep 60\n",
        );
        fake
    };
    let mut sp = spec("");
    sp.program = fake.to_string_lossy().into_owned();
    sp.args = vec![];
    sp.claude_integration = true;
    sp.program_status = true;
    let id = gui.create(sp).unwrap();
    let s = gui.attach(&id, None).unwrap();
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        let _ = s.events.recv_timeout(Duration::from_millis(100));
    }
    assert_eq!(mark_of(&gui, &id), None);
    assert!(program_lines(&dir).is_empty());
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

const CODEX: ProgramKind = ProgramKind::Codex;

#[test]
fn an_agy_osc_record_counts_only_in_a_tab_that_runs_agy_and_goes_when_agy_ends() {
    let dir = tmp("agy-osc");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let record = os(
        r"printf '\033]7501;state=working:app=antigravity\007'; echo sent",
        r#"[Console]::Write("$([char]27)]7501;state=working:app=antigravity$([char]7)"); 'sent'"#,
    );
    let with_agy = os(
        "'AGY' & p=$!; (while :; do RECORD; sleep 1; done) & l=$!; read a; kill $l $p; sleep 60",
        "$p = Start-Process -FilePath 'AGY' -NoNewWindow -PassThru; \
         while (-not [Console]::KeyAvailable) { RECORD; Start-Sleep 1 }; \
         [void][Console]::ReadLine(); $p.Kill(); Start-Sleep 60",
    );
    let tab = |script: String| {
        let mut sp = spec(&script);
        sp.program_status = true;
        let id = gui.create(sp).unwrap();
        let s = gui.attach(&id, None).unwrap();
        wait_text(&s, "sent");
        (id, s)
    };
    let (without, _s) = tab(format!("{record}; {}", os("sleep 60", "Start-Sleep 60")));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(mark_of(&gui, &without), None, "no agy runs in this tab");
    let agy = sleeper_named(&dir, "agy");
    let (with, s) = tab(with_agy.replace("AGY", &agy.program).replace("RECORD", record));
    until_mark(&gui, &with, Some((AGY, ProgramState::Working, ProgramSource::Osc)));
    s.handle.key(Origin::Human, haetty_core::KeyInput::parse("Enter").unwrap());
    until_mark(&gui, &with, None);
    for id in [without, with] {
        gui.close(&id).unwrap();
    }
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn a_clear_from_one_program_leaves_the_mark_of_another() {
    let dir = tmp("clear-scope");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper_named(&dir, "agy")).unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    report(&rep, &id, "agy:PreInvocation", r#"{"hookEventName":"PreInvocation"}"#);
    assert_eq!(mark_of(&gui, &id), Some((AGY, ProgramState::Working, HOOKS)));
    report(&rep, &id, "codex:SessionEnd", &codex_payload("SessionEnd", ""));
    assert_eq!(mark_of(&gui, &id), Some((AGY, ProgramState::Working, HOOKS)), "Codex ending is not agy ending");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_claude_session_starting_in_a_proxy_tab_ends_a_program_mark_left_before_it() {
    let dir = tmp("claude-after");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let id = gui.create(proxy_shell()).unwrap();
    report(&rep, &id, "codex:UserPromptSubmit", &codex_payload("UserPromptSubmit", ""));
    assert_eq!(mark_of(&gui, &id), Some((CODEX, ProgramState::Working, HOOKS)));
    report(&rep, &id, "PreToolUse", r#"{"hook_event_name":"PreToolUse"}"#);
    assert_eq!(mark_of(&gui, &id), None, "the tab is Claude's now");
    report(&rep, &id, "codex:UserPromptSubmit", &codex_payload("UserPromptSubmit", ""));
    assert_eq!(mark_of(&gui, &id), None, "a program's report in a Claude tab stores nothing");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn marks_are_stored_only_while_the_programs_gate_is_open() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let dir = tmp("gate");
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(60)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let open = Arc::new(AtomicBool::new(false));
    let gate_open = open.clone();
    let gate: haetty_daemon::ProgramsGate = Box::new(move || gate_open.load(Ordering::SeqCst));
    let _ = std::thread::spawn(move || haetty_daemon::run_gated(cfg, None, None, None, Some(gate)));
    let end = Instant::now() + Duration::from_secs(30);
    while Client::connect(&ep, Role::Observe, "probe").is_err() {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let unix = "echo ready; read a; printf '\\033]7501;state=working:app=opencode\\007'; echo first; read b; \
                printf '\\033]7501;state=done:app=opencode\\007'; echo second; sleep 60";
    let windows = "'ready'; $null = [Console]::ReadLine(); $e = [char]27; $b = [char]7; \
                   [Console]::Write(\"$e]7501;state=working:app=opencode$b\"); 'first'; $null = [Console]::ReadLine(); \
                   [Console]::Write(\"$e]7501;state=done:app=opencode$b\"); 'second'; Start-Sleep 60";
    let mut sp = spec(os(unix, windows));
    sp.program_status = true;
    let id = gui.create(sp).unwrap();
    let s = gui.attach(&id, None).unwrap();
    wait_text(&s, "ready");
    let go = || {
        s.handle.paste(Origin::Human, "go");
        s.handle.key(Origin::Human, haetty_core::KeyInput::parse("Enter").unwrap());
    };
    report(&rep, &id, "agy:PreInvocation", r#"{"hookEventName":"PreInvocation"}"#);
    assert_eq!(mark_of(&gui, &id), None, "a hook report while the gate is closed");
    go();
    wait_text(&s, "first");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(mark_of(&gui, &id), None, "an OSC record while the gate is closed");
    open.store(true, Ordering::SeqCst);
    go();
    wait_text(&s, "second");
    until_mark(&gui, &id, Some((ProgramKind::OpenCode, ProgramState::Done, ProgramSource::Osc)));
    open.store(false, Ordering::SeqCst);
    report(&rep, &id, "agy:PreInvocation", r#"{"hookEventName":"PreInvocation"}"#);
    assert_eq!(
        mark_of(&gui, &id),
        Some((ProgramKind::OpenCode, ProgramState::Done, ProgramSource::Osc)),
        "a closed gate stores nothing new"
    );
    let states: Vec<String> =
        program_lines(&dir).iter().map(|l| l.split('\t').skip(3).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(states.len(), 1, "{states:?}");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

fn codex_payload(event: &str, extra: &str) -> String {
    format!(
        r#"{{"session_id":"019a0000","transcript_path":null,"cwd":"/w","hook_event_name":"{event}","model":"m"{extra}}}"#
    )
}

#[test]
fn a_codex_sequence_through_fake_hooks_reaches_the_list_with_the_right_states_and_the_failed_turn_ends_in_error() {
    let dir = tmp("codex");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper_named(&dir, "codex")).unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();

    let turn: [(&str, &str, Option<ProgramState>); 9] = [
        ("SessionStart", "", Some(ProgramState::Waiting)),
        ("UserPromptSubmit", r#","prompt":"x""#, Some(ProgramState::Working)),
        ("PreToolUse", r#","tool_name":"Bash""#, Some(ProgramState::Working)),
        ("PermissionRequest", r#","tool_name":"Bash""#, Some(ProgramState::Asking)),
        ("PostToolUse", r#","tool_name":"Bash""#, Some(ProgramState::Working)),
        ("SubagentStop", r#","agent_id":"a1""#, Some(ProgramState::Working)),
        ("PostModelRequest", r#","status":"failed""#, Some(ProgramState::Working)),
        ("Stop", "", Some(ProgramState::Error)),
        ("UserPromptSubmit", r#","prompt":"y""#, Some(ProgramState::Working)),
    ];
    for (event, extra, want) in turn {
        report(&rep, &id, &format!("codex:{event}"), &codex_payload(event, extra));
        assert_eq!(mark_of(&gui, &id), want.map(|s| (CODEX, s, HOOKS)), "{event}");
    }
    report(&rep, &id, "codex:Stop", &codex_payload("Stop", ""));
    assert_eq!(mark_of(&gui, &id), Some((CODEX, ProgramState::Done, HOOKS)), "the failure was spent by the last Stop");
    report(&rep, &id, "codex:", &codex_payload("Interrupt", ""));
    assert_eq!(mark_of(&gui, &id), Some((CODEX, ProgramState::Waiting, HOOKS)), "the event name read from the JSON");
    report(&rep, &id, "codex:SessionEnd", &codex_payload("SessionEnd", ""));
    assert_eq!(mark_of(&gui, &id), None, "SessionEnd clears the mark");

    let lines = program_lines(&dir);
    assert!(lines.iter().all(|l| l.contains("program=codex") && l.contains("source=hooks")), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("state=asks")) && lines.iter().any(|l| l.contains("state=error")));
    assert!(lines.last().is_some_and(|l| l.contains("state=clear")), "{lines:?}");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

struct Capture(Mutex<String>);

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, r: &log::Record) {
        self.0.lock().unwrap().push_str(&format!("{}\n", r.args()));
    }

    fn flush(&self) {}
}

static CAPTURE: Capture = Capture(Mutex::new(String::new()));
const FAKE_COMMAND: &str = "frobnicate-secret-widget --token zq81";
const FAKE_FILE: &str = "private-fake-notes-qx42.txt";

fn tool(event: &str, id: &str, name: &str, input: &str) -> String {
    let extra =
        format!(r#","permission_mode":"acceptEdits","tool_name":"{name}","tool_use_id":"{id}","tool_input":{input}"#);
    codex_payload(event, &extra)
}

fn tree_text(dir: &Path) -> String {
    let mut all = String::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && p.file_name().is_some_and(|n| n == "bin") {
                continue;
            }
            if p.is_dir() {
                todo.push(p);
            } else if let Ok(bytes) = std::fs::read(&p) {
                all.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
    }
    all
}

fn activity_of(c: &haetty_proto::RemoteSession) -> Option<haetty_proto::wire::ProgramActivity> {
    c.handle.program_activity()
}

#[test]
fn codex_activity_reaches_a_control_client_only_and_leaves_no_trace_in_logs_or_files() {
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Trace);
    let dir = tmp("activity");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper_named(&dir, "codex")).unwrap();
    gui.set_observable(&id, true).unwrap();
    let control = gui.attach(&id, None).unwrap();
    let watcher = Client::connect(&ep, Role::Observe, "watcher").unwrap();
    let observed = watcher.attach(&id, None).unwrap();
    assert!(watcher.sync(Duration::from_secs(5)), "the watcher is attached before the reports");
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();

    let command = format!(r#"{{"command":"{FAKE_COMMAND}"}}"#);
    let file = format!(r#"{{"file_path":"/w/{FAKE_FILE}"}}"#);
    report(&rep, &id, "codex:SessionStart", &codex_payload("SessionStart", r#","permission_mode":"default""#));
    report(&rep, &id, "codex:PreToolUse", &tool("PreToolUse", "u1", "Bash", &command));
    report(&rep, &id, "codex:PreToolUse", &tool("PreToolUse", "u2", "Edit", &file));
    report(&rep, &id, "codex:PostToolUse", &tool("PostToolUse", "u2", "Edit", &file));

    haetty_testkit::wait_until("the Control client's activity", Duration::from_secs(20), || {
        activity_of(&control).is_some_and(|a| a.commands.len() == 1 && a.files.len() == 1)
    });
    let a = activity_of(&control).unwrap();
    assert_eq!((a.model.as_deref(), a.mode.as_deref()), (Some("m"), Some("acceptEdits")));
    assert_eq!(a.commands, [FAKE_COMMAND]);
    assert_eq!(a.files, [format!("/w/{FAKE_FILE}")]);

    haetty_testkit::wait_until("the Observe client's mark", Duration::from_secs(20), || {
        observed.handle.program_mark().is_some()
    });
    assert!(watcher.sync(Duration::from_secs(5)));
    assert_eq!(activity_of(&observed), None, "an Observe client is sent no activity");
    assert!(!info(&watcher, &id).program_mark.is_none(), "it still sees the mark");
    let listed = format!("{:?}", info(&watcher, &id));
    assert!(!listed.contains("frobnicate") && !listed.contains(FAKE_FILE), "SessionInfo carries none: {listed}");

    let late = gui.attach(&id, None).unwrap();
    haetty_testkit::wait_until("the activity on a later attach", Duration::from_secs(20), || {
        activity_of(&late).is_some_and(|a| a.commands.len() == 1)
    });

    report(&rep, &id, "codex:SessionEnd", &codex_payload("SessionEnd", ""));
    haetty_testkit::wait_until("the activity to be dropped with the mark", Duration::from_secs(20), || {
        activity_of(&control).is_none() && activity_of(&late).is_none()
    });
    assert_eq!(mark_of(&gui, &id), None);

    let text = tree_text(&dir);
    for secret in ["frobnicate", "zq81", FAKE_FILE] {
        assert!(!text.contains(secret), "{secret} reached a file under the daemon's folders");
        assert!(!CAPTURE.0.lock().unwrap().contains(secret), "{secret} reached the daemon log");
    }
    assert!(!events(&dir).is_empty());
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn codex_activity_is_dropped_when_the_session_ends_and_an_ended_session_takes_none() {
    let dir = tmp("activity-exit");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(spec(os("sleep 3", "Start-Sleep 3"))).unwrap();
    let control = gui.attach(&id, None).unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let command = format!(r#"{{"command":"{FAKE_COMMAND}"}}"#);
    report(&rep, &id, "codex:PreToolUse", &tool("PreToolUse", "u1", "Bash", &command));
    haetty_testkit::wait_until("the activity", Duration::from_secs(20), || activity_of(&control).is_some());
    haetty_testkit::wait_until("the program to end", Duration::from_secs(30), || {
        matches!(info(&gui, &id).state, SessionState::Exited { .. })
    });
    haetty_testkit::wait_until("the activity to go with the session", Duration::from_secs(20), || {
        activity_of(&control).is_none()
    });
    report(&rep, &id, "codex:PreToolUse", &tool("PreToolUse", "u2", "Bash", &command));
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(activity_of(&control), None);
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn codex_activity_is_dropped_when_another_program_takes_the_mark() {
    let dir = tmp("activity-switch");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper()).unwrap();
    let control = gui.attach(&id, None).unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let command = format!(r#"{{"command":"{FAKE_COMMAND}"}}"#);
    report(&rep, &id, "codex:PreToolUse", &tool("PreToolUse", "u1", "Bash", &command));
    haetty_testkit::wait_until("the activity", Duration::from_secs(20), || activity_of(&control).is_some());
    report(&rep, &id, "agy:SessionStart", r#"{"hookEventName":"SessionStart","conversationId":"c1","cwd":"/w"}"#);
    until_mark(&gui, &id, Some((ProgramKind::Agy, ProgramState::Waiting, ProgramSource::Hooks)));
    haetty_testkit::wait_until("the Codex activity to go", Duration::from_secs(20), || activity_of(&control).is_none());
    let late = gui.attach(&id, None).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(activity_of(&late), None, "a later attach is sent none");
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn agy_model_and_mode_reach_a_control_client_only_without_setting_claude_state() {
    let dir = tmp("agy-model-mode");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper_named(&dir, "agy")).unwrap();
    gui.set_observable(&id, true).unwrap();
    let control = gui.attach(&id, None).unwrap();
    let watcher = Client::connect(&ep, Role::Observe, "watcher").unwrap();
    let observed = watcher.attach(&id, None).unwrap();
    assert!(watcher.sync(Duration::from_secs(5)), "the watcher is attached before the reports");
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();

    report(
        &rep,
        &id,
        "agy:SessionStart",
        r#"{"hookEventName":"SessionStart","conversationId":"c1","modelName":"Gemini Carbon (High)"}"#,
    );
    haetty_testkit::wait_until("the Control client's agy model and effort", Duration::from_secs(20), || {
        activity_of(&control)
            .is_some_and(|a| a.model.as_deref() == Some("Gemini Carbon") && a.mode.as_deref() == Some("high"))
    });
    assert!(control.handle.claude().is_none(), "an agy tab never sets s.claude");

    report(
        &rep,
        &id,
        "agy:PreInvocation",
        r#"{"hookEventName":"PreInvocation","modelName":"Gemini Neon (Medium)","mode":"accept-edits"}"#,
    );
    haetty_testkit::wait_until("the explicit agy mode", Duration::from_secs(20), || {
        activity_of(&control).is_some_and(|a| {
            a.model.as_deref() == Some("Gemini Neon (Medium)") && a.mode.as_deref() == Some("accept-edits")
        })
    });

    assert!(watcher.sync(Duration::from_secs(5)));
    assert_eq!(activity_of(&observed), None, "an Observe client is sent no agy activity");
    assert!(!events(&dir).contains("Gemini Neon") && !events(&dir).contains("accept-edits"));

    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn agy_cli_persists_across_hooks_clears_stale_effort_and_rebuilds_mode_on_fast_restart() {
    let dir = tmp("agy-cli-lifecycle");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();

    #[cfg(unix)]
    let agy_bin = {
        let b = dir.join("bin/agy");
        std::fs::create_dir_all(b.parent().unwrap()).unwrap();
        haetty_testkit::executable_script(&b, "#!/bin/sh\nsleep 60\n");
        b
    };
    #[cfg(windows)]
    let agy_bin = {
        let b = dir.join(r"bin\agy.exe");
        haetty_testkit::fake::recording(&b);
        b
    };

    let mut sp = sleeper();
    sp.program = agy_bin.to_string_lossy().into_owned();
    sp.args =
        ["--model", "Gemini Carbon", "--mode", "plan", "--effort", "high"].into_iter().map(String::from).collect();
    #[cfg(windows)]
    sp.env.push((haetty_testkit::fake::STAY_MS.into(), "60000".into()));
    let cli_tab = gui.create(sp).unwrap();
    let cli_watch = gui.attach(&cli_tab, None).unwrap();

    report(&rep, &cli_tab, "agy:SessionStart", r#"{"hookEventName":"SessionStart","conversationId":"c1"}"#);
    haetty_testkit::wait_until("CLI model, effort and mode on SessionStart", Duration::from_secs(20), || {
        activity_of(&cli_watch)
            .is_some_and(|a| a.model.as_deref() == Some("Gemini Carbon (high)") && a.mode.as_deref() == Some("plan"))
    });
    report(
        &rep,
        &cli_tab,
        "agy:PreInvocation",
        r#"{"hookEventName":"PreInvocation","conversationId":"c1","modelName":"Gemini Carbon"}"#,
    );
    report(
        &rep,
        &cli_tab,
        "agy:PreToolUse",
        r#"{"hookEventName":"PreToolUse","toolCall":{"id":"t1","name":"run_command","args":{"CommandLine":"cargo test"}}}"#,
    );
    haetty_testkit::wait_until(
        "CLI effort and mode preserved after untagged PreInvocation",
        Duration::from_secs(20),
        || {
            activity_of(&cli_watch).is_some_and(|a| {
                a.commands == ["cargo test"]
                    && a.model.as_deref() == Some("Gemini Carbon (high)")
                    && a.mode.as_deref() == Some("plan")
            })
        },
    );

    let shell_tab = gui.create(sleeper_named(&dir.join("shell"), "agy")).unwrap();
    let shell_watch = gui.attach(&shell_tab, None).unwrap();
    report(
        &rep,
        &shell_tab,
        "agy:SessionStart",
        r#"{"hookEventName":"SessionStart","modelName":"Gemini Carbon (High)","mode":"plan"}"#,
    );
    haetty_testkit::wait_until("run 1 explicit plan mode", Duration::from_secs(20), || {
        activity_of(&shell_watch).is_some_and(|a| a.mode.as_deref() == Some("plan"))
    });
    report(
        &rep,
        &shell_tab,
        "agy:SessionStart",
        r#"{"hookEventName":"SessionStart","modelName":"Gemini Carbon (High)"}"#,
    );
    haetty_testkit::wait_until("fast restart SessionStart drops old plan mode", Duration::from_secs(20), || {
        activity_of(&shell_watch)
            .is_some_and(|a| a.model.as_deref() == Some("Gemini Carbon") && a.mode.as_deref() == Some("high"))
    });
    report(&rep, &shell_tab, "agy:PreInvocation", r#"{"hookEventName":"PreInvocation","modelName":"Gemini Flash"}"#);
    haetty_testkit::wait_until("untagged model clears effort from mode slot", Duration::from_secs(20), || {
        activity_of(&shell_watch).is_some_and(|a| a.model.as_deref() == Some("Gemini Flash") && a.mode.is_none())
    });

    for id in [cli_tab, shell_tab] {
        gui.close(&id).unwrap();
    }
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

struct HeldAgy {
    bin: PathBuf,
    started: PathBuf,
    running: PathBuf,
}

fn held_agy(dir: &Path, run: &str) -> HeldAgy {
    let started = dir.join(format!("{run}.started"));
    let running = dir.join(format!("{run}.running"));
    std::fs::write(&running, "").unwrap();
    #[cfg(unix)]
    let bin = {
        let bin = dir.join(run).join("agy");
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        haetty_testkit::executable_script(
            &bin,
            format!(
                "#!/bin/sh\necho > '{}'\nwhile [ -e '{}' ]; do sleep 0.2; done\n",
                started.display(),
                running.display()
            ),
        );
        bin
    };
    #[cfg(windows)]
    let bin = {
        let bin = dir.join(run).join("agy.exe");
        let q = |p: &Path| p.display().to_string().replace('\'', "''");
        haetty_testkit::fake::named(
            &bin,
            &format!(
                "Set-Content -LiteralPath '{}' -Value x\n\
                 while (Test-Path -LiteralPath '{}') {{ Start-Sleep -Milliseconds 200 }}\n",
                q(&started),
                q(&running)
            ),
        );
        bin
    };
    HeldAgy { bin, started, running }
}

fn shell_running_agy_one_then_agy_two(dir: &Path) -> (CreateSpec, HeldAgy, HeldAgy) {
    let (one, two) = (held_agy(dir, "one"), held_agy(dir, "two"));
    #[cfg(unix)]
    let script = format!(
        "'{}' --model 'Gemini One' --mode plan; '{}' --model 'Gemini Two'; sleep 60",
        one.bin.display(),
        two.bin.display()
    );
    #[cfg(windows)]
    let script = {
        let q = |p: &Path| p.display().to_string().replace('\'', "''");
        format!(
            "& '{}' --model 'Gemini One' --mode plan; & '{}' --model 'Gemini Two'; Start-Sleep 60",
            q(&one.bin),
            q(&two.bin)
        )
    };
    (spec(&script), one, two)
}

fn until_agy_shows(watch: &haetty_proto::RemoteSession, what: &str, model: &str, mode: Option<&str>) {
    haetty_testkit::wait_until(what, Duration::from_secs(30), || {
        activity_of(watch).is_some_and(|a| a.model.as_deref() == Some(model) && a.mode.as_deref() == mode)
    });
}

#[test]
fn agy_arguments_are_read_again_on_session_start_while_the_mark_stays() {
    let dir = tmp("agy-cli-reread");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (sp, one, two) = shell_running_agy_one_then_agy_two(&dir);
    let id = gui.create(sp).unwrap();
    let watch = gui.attach(&id, None).unwrap();

    haetty_testkit::wait_until("the first agy to run", Duration::from_secs(30), || one.started.exists());
    report(&rep, &id, "agy:PreInvocation", r#"{"hookEventName":"PreInvocation","conversationId":"c1"}"#);
    until_agy_shows(&watch, "the first agy's arguments, read from the tab's process tree", "Gemini One", Some("plan"));

    std::fs::remove_file(&one.running).unwrap();
    haetty_testkit::wait_until("the second agy to run", Duration::from_secs(30), || two.started.exists());
    report(&rep, &id, "agy:SessionStart", r#"{"hookEventName":"SessionStart","conversationId":"c2"}"#);
    until_agy_shows(&watch, "the second agy's arguments on its SessionStart", "Gemini Two", None);
    let lines = program_lines(&dir);
    assert!(lines.iter().all(|l| !l.contains("state=clear")), "the mark never cleared in between: {lines:?}");

    std::fs::remove_file(&two.running).unwrap();
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn agy_arguments_are_forgotten_when_another_program_takes_the_mark() {
    let dir = tmp("agy-cli-forget");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (sp, one, two) = shell_running_agy_one_then_agy_two(&dir);
    let id = gui.create(sp).unwrap();
    let watch = gui.attach(&id, None).unwrap();

    haetty_testkit::wait_until("the first agy to run", Duration::from_secs(30), || one.started.exists());
    report(&rep, &id, "agy:PreInvocation", r#"{"hookEventName":"PreInvocation","conversationId":"c1"}"#);
    until_agy_shows(&watch, "the first agy's arguments, read from the tab's process tree", "Gemini One", Some("plan"));

    report(&rep, &id, "codex:SessionStart", &codex_payload("SessionStart", ""));
    until_mark(&gui, &id, Some((CODEX, ProgramState::Waiting, HOOKS)));
    std::fs::remove_file(&one.running).unwrap();
    haetty_testkit::wait_until("the second agy to run", Duration::from_secs(30), || two.started.exists());
    report(&rep, &id, "agy:PreInvocation", r#"{"hookEventName":"PreInvocation","conversationId":"c2"}"#);
    until_agy_shows(&watch, "the second agy's arguments on a hook that is not SessionStart", "Gemini Two", None);

    std::fs::remove_file(&two.running).unwrap();
    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

const FAKE_AGY_COMMAND: &str = "invoke-secret-agy-build --token kp73";

#[test]
fn agy_commands_reach_a_control_client_only_and_leave_no_trace_in_logs_or_files() {
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Trace);
    let dir = tmp("agy-commands");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper_named(&dir, "agy")).unwrap();
    gui.set_observable(&id, true).unwrap();
    let control = gui.attach(&id, None).unwrap();
    let watcher = Client::connect(&ep, Role::Observe, "watcher").unwrap();
    let observed = watcher.attach(&id, None).unwrap();
    assert!(watcher.sync(Duration::from_secs(5)), "the watcher is attached before the reports");
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();

    report(
        &rep,
        &id,
        "agy:SessionStart",
        r#"{"hookEventName":"SessionStart","conversationId":"c1","modelName":"Gemini Carbon (High)"}"#,
    );
    let pre1 = format!(
        r#"{{"hookEventName":"PreToolUse","conversationId":"c1","toolCall":{{"id":"ac1","name":"run_command","args":{{"CommandLine":"{FAKE_AGY_COMMAND}"}}}}}}"#
    );
    let post1 = format!(
        r#"{{"hookEventName":"PostToolUse","conversationId":"c1","toolCall":{{"id":"ac1","name":"run_command","args":{{"CommandLine":"{FAKE_AGY_COMMAND}"}}}},"result":"ok"}}"#
    );
    report(&rep, &id, "agy:PreToolUse", &pre1);
    report(
        &rep,
        &id,
        "agy:",
        r#"{"hookEventName":"PreToolUse","conversationId":"c1","toolCall":{"id":"ac2","name":"run_command","args":{"CommandLine":"git status --short"}}}"#,
    );
    report(&rep, &id, "agy:PostToolUse", &post1);
    assert!(gui.sync(Duration::from_secs(5)));

    haetty_testkit::wait_until("the Control client's agy commands", Duration::from_secs(20), || {
        activity_of(&control).is_some_and(|a| a.commands.len() == 2)
    });
    let a = activity_of(&control).unwrap();
    assert_eq!(a.commands, ["git status --short", FAKE_AGY_COMMAND]);

    assert!(watcher.sync(Duration::from_secs(5)));
    assert_eq!(activity_of(&observed), None, "an Observe client is sent no agy commands");
    let listed = format!("{:?}", info(&watcher, &id));
    assert!(!listed.contains("invoke-secret-agy-build") && !listed.contains("kp73"));

    let text = tree_text(&dir);
    for secret in ["invoke-secret-agy-build", "kp73"] {
        assert!(!text.contains(secret), "{secret} reached a file under the daemon's folders");
        assert!(!CAPTURE.0.lock().unwrap().contains(secret), "{secret} reached the daemon log");
    }

    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

const FAKE_AGY_FILE: &str = "private-agy-design-notes-rm58.md";

#[test]
fn agy_files_reach_a_control_client_only_and_leave_no_trace_in_logs_or_files() {
    let _ = log::set_logger(&CAPTURE);
    log::set_max_level(log::LevelFilter::Trace);
    let dir = tmp("agy-files");
    let ep = start(&dir);
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let id = gui.create(sleeper_named(&dir, "agy")).unwrap();
    gui.set_observable(&id, true).unwrap();
    let control = gui.attach(&id, None).unwrap();
    let watcher = Client::connect(&ep, Role::Observe, "watcher").unwrap();
    let observed = watcher.attach(&id, None).unwrap();
    assert!(watcher.sync(Duration::from_secs(5)), "the watcher is attached before the reports");
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();

    report(
        &rep,
        &id,
        "agy:SessionStart",
        r#"{"hookEventName":"SessionStart","conversationId":"c1","modelName":"Gemini Carbon (High)"}"#,
    );
    let edit_pre = format!(
        r#"{{"hookEventName":"PreToolUse","conversationId":"c1","toolCall":{{"id":"af1","name":"edit_file","args":{{"Path":"/w/{FAKE_AGY_FILE}","Target":"x","Replacement":"y"}}}}}}"#
    );
    let edit_post = format!(
        r#"{{"hookEventName":"PostToolUse","conversationId":"c1","toolCall":{{"id":"af1","name":"edit_file","args":{{"Path":"/w/{FAKE_AGY_FILE}"}}}},"result":"ok"}}"#
    );
    let write_pre = r#"{"hookEventName":"PreToolUse","conversationId":"c1","toolCall":{"id":"af2","name":"write_file","args":{"Path":"/w/src/lib.rs","Content":"pub fn f() {}"}}}"#;
    report(&rep, &id, "agy:PreToolUse", &edit_pre);
    report(&rep, &id, "agy:PreToolUse", write_pre);
    report(&rep, &id, "agy:PostToolUse", &edit_post);
    assert!(gui.sync(Duration::from_secs(5)));

    haetty_testkit::wait_until("the Control client's agy files", Duration::from_secs(20), || {
        activity_of(&control).is_some_and(|a| a.files.len() == 2)
    });
    let a = activity_of(&control).unwrap();
    assert_eq!(a.files, ["/w/src/lib.rs", &format!("/w/{FAKE_AGY_FILE}")]);

    assert!(watcher.sync(Duration::from_secs(5)));
    assert_eq!(activity_of(&observed), None, "an Observe client is sent no agy files");
    let listed = format!("{:?}", info(&watcher, &id));
    assert!(!listed.contains(FAKE_AGY_FILE) && !listed.contains("rm58"));

    let text = tree_text(&dir);
    for secret in [FAKE_AGY_FILE, "rm58"] {
        assert!(!text.contains(secret), "{secret} reached a file under the daemon's folders");
        assert!(!CAPTURE.0.lock().unwrap().contains(secret), "{secret} reached the daemon log");
    }

    gui.close(&id).unwrap();
    assert!(gui.sync(Duration::from_secs(5)));
    haetty_testkit::remove_dir_all(&dir);
}

mod ended_program {
    use super::*;

    const HOLD: Duration = Duration::from_secs(7);

    fn fake(dir: &Path, name: &str, flag: &Path) -> PathBuf {
        #[cfg(unix)]
        {
            let bin = dir.join("bin").join(name);
            std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
            haetty_testkit::executable_script(
                &bin,
                format!("#!/bin/sh\nwhile [ -e '{}' ]; do sleep 0.2; done\n", flag.display()),
            );
            bin
        }
        #[cfg(windows)]
        {
            let bin = dir.join("bin").join(format!("{name}.exe"));
            let q = flag.display().to_string().replace('\'', "''");
            haetty_testkit::fake::named(
                &bin,
                &format!("while (Test-Path -LiteralPath '{q}') {{ Start-Sleep -Milliseconds 200 }}\n"),
            );
            bin
        }
    }

    fn tab_running(bin: &Path) -> CreateSpec {
        #[cfg(unix)]
        {
            let mut sp = spec("");
            sp.program = "/bin/sh".into();
            sp.args = vec!["-c".into(), format!("{}; sleep 60", bin.display())];
            sp
        }
        #[cfg(windows)]
        {
            let q = bin.display().to_string().replace('\'', "''");
            spec(&format!("& '{q}'; Start-Sleep 60"))
        }
    }

    fn still(c: &Client, id: &str, want: Option<(ProgramKind, ProgramState, ProgramSource)>, for_: Duration) {
        let end = Instant::now() + for_;
        while Instant::now() < end {
            assert_eq!(mark_of(c, id), want);
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    #[test]
    fn a_codex_mark_stays_while_codex_runs_and_clears_when_it_exits_though_the_shell_goes_on() {
        let dir = tmp("ended-codex");
        let ep = start(&dir);
        let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
        let flag = dir.join("running");
        std::fs::write(&flag, "").unwrap();
        let bin = fake(&dir, "codex", &flag);
        let id = gui.create(tab_running(&bin)).unwrap();
        let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
        report(&rep, &id, "codex:SessionStart", &codex_payload("SessionStart", ""));
        let want = Some((CODEX, ProgramState::Waiting, HOOKS));
        until_mark(&gui, &id, want);
        still(&gui, &id, want, HOLD);
        std::fs::remove_file(&flag).unwrap();
        until_mark(&gui, &id, None);
        assert!(matches!(info(&gui, &id).state, SessionState::Running), "the tab's shell keeps running");
        let lines = program_lines(&dir);
        assert!(lines.last().is_some_and(|l| l.contains("program=codex") && l.contains("state=clear")), "{lines:?}");
        gui.close(&id).unwrap();
        assert!(gui.sync(Duration::from_secs(5)));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn an_agy_mark_with_no_agy_in_the_tab_clears_after_the_grace() {
        let dir = tmp("ended-agy");
        let ep = start(&dir);
        let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
        let id = gui.create(sleeper()).unwrap();
        let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
        report(&rep, &id, "agy:PreToolUse", r#"{"hookEventName":"PreToolUse"}"#);
        until_mark(&gui, &id, Some((AGY, ProgramState::Working, HOOKS)));
        until_mark(&gui, &id, None);
        gui.close(&id).unwrap();
        assert!(gui.sync(Duration::from_secs(5)));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn an_osc_mark_is_not_touched_though_no_program_of_that_name_runs() {
        let dir = tmp("ended-osc");
        let ep = start(&dir);
        let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
        let unix = "printf '\\033]7501;state=working:app=opencode\\007'; sleep 60";
        let windows =
            "$e = [char]27; [Console]::Write(\"$e]7501;state=working:app=opencode$([char]7)\"); Start-Sleep 60";
        let mut sp = spec(os(unix, windows));
        sp.program_status = true;
        let id = gui.create(sp).unwrap();
        let want = Some((ProgramKind::OpenCode, ProgramState::Working, ProgramSource::Osc));
        until_mark(&gui, &id, want);
        still(&gui, &id, want, HOLD);
        assert_eq!(program_lines(&dir).len(), 1);
        gui.close(&id).unwrap();
        assert!(gui.sync(Duration::from_secs(5)));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_claude_tab_and_a_tab_with_no_mark_are_left_alone() {
        let dir = tmp("ended-none");
        let ep = start(&dir);
        let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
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
        let mut sp = spec("");
        sp.program = fake.to_string_lossy().into_owned();
        sp.args = vec![];
        sp.claude_integration = true;
        let claude = gui.create(sp).unwrap();
        let plain = gui.create(sleeper()).unwrap();
        still(&gui, &claude, None, HOLD);
        still(&gui, &plain, None, Duration::from_millis(500));
        assert!(program_lines(&dir).is_empty());
        for id in [claude, plain] {
            gui.close(&id).unwrap();
        }
        assert!(gui.sync(Duration::from_secs(5)));
        haetty_testkit::remove_dir_all(&dir);
    }
}

mod opencode_stream {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::mpsc;

    fn fake_server(l: TcpListener, frames: mpsc::Receiver<String>) {
        std::thread::spawn(move || {
            let Ok((mut s, _)) = l.accept() else { return };
            let mut r = BufReader::new(s.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let _ = s
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n");
            while let Ok(text) = frames.recv() {
                let _ = s.write_all(format!("{:x}\r\n{text}\r\n", text.len()).as_bytes());
                let _ = s.flush();
            }
        });
    }

    fn frame(kind: &str, folder: &str, data: &str) -> String {
        format!(
            "event: {kind}\ndata: {{\"id\":\"e\",\"created\":1,\"type\":\"{kind}\",\"location\":{{\"directory\":\"{folder}\"}},\"data\":{data}}}\n\n"
        )
    }

    #[test]
    fn an_event_from_the_fake_server_marks_the_tab_that_runs_opencode_in_that_folder_and_no_other() {
        let dir = tmp("oc-events");
        let folder = dir.join("proj");
        let other = dir.join("elsewhere");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        #[cfg(unix)]
        let bin = {
            let bin = dir.join("bin/opencode");
            std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
            haetty_testkit::executable_script(&bin, "#!/bin/sh\nsleep 60\n");
            bin
        };
        #[cfg(windows)]
        let bin = {
            let bin = dir.join(r"bin\opencode.exe");
            haetty_testkit::fake::named(&bin, "Start-Sleep 60\n");
            bin
        };

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let (ftx, frx) = mpsc::channel::<String>();
        fake_server(listener, frx);

        let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
        let cfg = Config {
            endpoint: ep.clone(),
            state_dir: dir.join("state"),
            run_dir: dir.join("rt"),
            idle_exit: Some(Duration::from_secs(60)),
            health_every: haetty_daemon::HEALTH_EVERY,
        };
        let provider: haetty_daemon::opencode::Provider =
            Box::new(move || haetty_daemon::opencode::Settings { on: true, port });
        let _ = std::thread::spawn(move || haetty_daemon::run_programs(cfg, None, None, Some(provider)));
        let end = Instant::now() + Duration::from_secs(30);
        while Client::connect(&ep, Role::Observe, "probe").is_err() {
            assert!(Instant::now() < end, "daemon did not come up");
            std::thread::sleep(Duration::from_millis(20));
        }

        let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
        let tab = |at: &Path, run_bin: Option<&Path>| {
            #[cfg(unix)]
            {
                let run = run_bin.map_or_else(|| "echo plain".to_string(), |b| b.display().to_string());
                let script =
                    format!("printf '\\033]7;file://localhost%s\\033\\\\' '{}'; {run}; sleep 60", at.display());
                let mut sp = spec("");
                sp.args = vec!["-c".into(), script];
                sp.program = "/bin/sh".into();
                sp
            }
            #[cfg(windows)]
            {
                let url = at.display().to_string().replace('\\', "/");
                let run = run_bin.map_or_else(
                    || "'plain'".to_string(),
                    |b| format!("& '{}'", b.display().to_string().replace('\'', "''")),
                );
                spec(&format!(
                    "$e = [char]27; [Console]::Write(\"$e]7;file://localhost/{url}$e\\\"); {run}; Start-Sleep 60"
                ))
            }
        };
        let running = gui.create(tab(&folder, Some(&bin))).unwrap();
        let idle_same_folder = gui.create(tab(&folder, None)).unwrap();
        let elsewhere = gui.create(tab(&other, Some(&bin))).unwrap();
        haetty_testkit::wait_until("the tabs' folders", Duration::from_secs(20), || {
            [&running, &idle_same_folder, &elsewhere].iter().all(|id| !info(&gui, id).cwd.is_empty())
        });
        haetty_testkit::wait_until("opencode to be running", Duration::from_secs(20), || {
            gui.list_sessions().map(|l| l.len() == 3).unwrap_or(false)
        });
        std::thread::sleep(Duration::from_millis(500));

        let here = folder.display().to_string().replace('\\', "/");
        let working = r#"{"sessionID":"ses_1","status":{"type":"busy"}}"#;
        let oc = |state| Some((ProgramKind::OpenCode, state, ProgramSource::Events));
        let started = Instant::now();
        while mark_of(&gui, &running) != oc(ProgramState::Working) {
            assert!(started.elapsed() < Duration::from_secs(30), "no mark: {:?}", info(&gui, &running));
            ftx.send(frame("session.status", &here, working)).unwrap();
            std::thread::sleep(Duration::from_millis(300));
        }
        ftx.send(frame("session.execution.succeeded", &here, r#"{"sessionID":"ses_child"}"#)).unwrap();
        ftx.send(frame("session.idle", &here, r#"{"sessionID":"ses_child"}"#)).unwrap();
        ftx.send(frame("permission.asked", &here, r#"{"sessionID":"ses_1","action":"bash"}"#)).unwrap();
        until_mark(&gui, &running, oc(ProgramState::Asking));
        ftx.send(frame("permission.replied", &here, r#"{"sessionID":"ses_1","reply":"once"}"#)).unwrap();
        until_mark(&gui, &running, oc(ProgramState::Working));
        let form = r#"{"form":{"id":"frm_1","sessionID":"ses_1","title":"t","fields":[]}}"#;
        ftx.send(frame("form.created", &here, form)).unwrap();
        until_mark(&gui, &running, oc(ProgramState::Asking));
        ftx.send(frame("session.execution.succeeded", &here, r#"{"sessionID":"ses_1"}"#)).unwrap();
        until_mark(&gui, &running, oc(ProgramState::Done));
        ftx.send(frame("session.idle", &here, r#"{"sessionID":"ses_1"}"#)).unwrap();
        ftx.send(frame("session.status", &here, working)).unwrap();
        until_mark(&gui, &running, oc(ProgramState::Working));
        assert_eq!(mark_of(&gui, &idle_same_folder), None, "no opencode process in that tab");
        assert_eq!(mark_of(&gui, &elsewhere), None, "another folder");

        let lines = program_lines(&dir);
        assert!(lines.iter().all(|l| l.contains("program=opencode") && l.contains("source=events")), "{lines:?}");
        let states: Vec<&str> =
            lines.iter().filter_map(|l| l.split('\t').skip(3).find_map(|f| f.strip_prefix("state="))).collect();
        assert_eq!(states, ["working", "asks", "working", "asks", "done", "working"], "{lines:?}");
        for id in [running, idle_same_folder, elsewhere] {
            gui.close(&id).unwrap();
        }
        assert!(gui.sync(Duration::from_secs(5)));
        haetty_testkit::remove_dir_all(&dir);
    }
}
