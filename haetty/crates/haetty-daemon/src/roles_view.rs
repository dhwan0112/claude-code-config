use haetty_proto::query::{GitScope, Query};
use haetty_proto::wire::*;

use crate::msg_name;
use crate::roles::allowed;

fn grid() -> Grid {
    Grid { cols: 80, rows: 24, cell_width: 9, cell_height: 18 }
}

fn spec() -> CreateSpec {
    CreateSpec {
        program: "sh".into(),
        args: vec![],
        cwd: None,
        env: vec![],
        size: grid(),
        scrollback_limit: 1000,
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

fn every_message() -> Vec<ClientMsg> {
    let s = || "s1".to_string();
    let human = Origin::Human;
    vec![
        ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::View, name: "x".into(), via: Via::Direct },
        ClientMsg::ListSessions,
        ClientMsg::Create { req: 1, spec: spec() },
        ClientMsg::CreateHeld { req: 1, spec: spec(), by: "x".into() },
        ClientMsg::StartHeld { session: s(), origin: human },
        ClientMsg::Attach { session: s() },
        ClientMsg::Detach { session: s() },
        ClientMsg::NextFrame { session: s() },
        ClientMsg::Key {
            session: s(),
            origin: human,
            key: WireKey {
                key: 1,
                action: 1,
                mods: 0,
                consumed_mods: 0,
                text: Some("y".into()),
                unshifted: None,
                composing: false,
            },
        },
        ClientMsg::Mouse {
            session: s(),
            origin: human,
            mouse: WireMouse { action: 0, button: Some(0), mods: 0, x: 1.0, y: 1.0, any_pressed: true },
        },
        ClientMsg::Wheel { session: s(), origin: human, lines: 3, col: 1, row: 1, mods: 0 },
        ClientMsg::Paste { session: s(), origin: human, text: Secret("y".into()) },
        ClientMsg::Write { session: s(), origin: human, bytes: Secret(b"y\r".to_vec()) },
        ClientMsg::Focus { session: s(), focused: true },
        ClientMsg::Resize { session: s(), size: grid() },
        ClientMsg::Scroll { session: s(), to: WireScroll::Top },
        ClientMsg::SetColorScheme { session: s(), scheme: 0 },
        ClientMsg::Close { session: s() },
        ClientMsg::Hook {
            session: Some(s()),
            event: "Stop".into(),
            json: Secret("{}".into()),
            ts_ms: 0,
            snapshot: None,
        },
        ClientMsg::StatusLine { session: Some(s()), json: Secret("{}".into()), ts_ms: 0 },
        ClientMsg::ClearAttention { session: s() },
        ClientMsg::GetEdit { session: s(), id: None },
        ClientMsg::Sync,
        ClientMsg::Friction { kind: "k".into(), fields: vec![] },
        ClientMsg::SetTheme {
            session: s(),
            colors: WireColors { default_fg: [0; 3], default_bg: [0; 3], palette: vec![], cursor_color: None },
        },
        ClientMsg::SetObservable { session: s(), on: true },
        ClientMsg::ReadEvents { cursor: 0, follow: true },
        ClientMsg::GetScreen { session: s() },
        ClientMsg::GetHealth,
        ClientMsg::GetClaude { session: s() },
        ClientMsg::GetSessionLog { session: s() },
        ClientMsg::GetRows { session: s(), from: 0, count: 10 },
        ClientMsg::ClaudeArgs { session: s(), args: Secret(vec![]) },
        ClientMsg::GetPatches { session: s() },
        ClientMsg::IdeAnswer { session: s(), origin: human, id: 1, accept: true },
        ClientMsg::SendMessage {
            req: 1,
            from: None,
            from_name: "x".into(),
            to: Some(s()),
            ask: false,
            text: Secret("hi".into()),
            host: None,
            depth: 0,
        },
        ClientMsg::CancelMessage { req: 1, id: 1 },
        ClientMsg::GetMessages { session: None },
        ClientMsg::SetReceive { session: Some(s()), host: None, on: true },
        ClientMsg::Relay { host: "h".into(), on: true },
        ClientMsg::RelayResult { id: 1, result: Ok(1) },
        ClientMsg::Query { req: 1, query: Query::ListTasks },
        ClientMsg::Query { req: 2, query: Query::GetGitDiff { session: s(), scope: GitScope::Summary } },
        ClientMsg::EndProcess { req: 1, session: s(), origin: human, pid: 1, start: 1 },
        ClientMsg::DesktopOpen { req: 1, source: haetty_proto::desktop::Source::Auto },
        ClientMsg::DesktopNext { desk: "d1".into(), seq: 1 },
        ClientMsg::DesktopClose { desk: "d1".into() },
        ClientMsg::DesktopInput(haetty_desktop::input::Arm { desk: "d1".into(), on: true }),
        ClientMsg::DesktopKey(haetty_desktop::input::Key { desk: "d1".into(), keysym: 0x61, code: 30, down: true }),
        ClientMsg::DesktopPointer(haetty_desktop::input::Pointer { desk: "d1".into(), x: 1, y: 1, w: 8, h: 8 }),
        ClientMsg::DesktopButton(haetty_desktop::input::Button { desk: "d1".into(), button: 1, down: true }),
        ClientMsg::DesktopWheel(haetty_desktop::input::Wheel { desk: "d1".into(), dx: 0, dy: 120 }),
        ClientMsg::SudoRequest {
            req: 1,
            session: Some(s()),
            host: Secret(None),
            words: Secret(vec!["true".into()]),
            cwd: Secret(None),
        },
        ClientMsg::SudoAnswer { id: 1, step: SudoStep::Running },
        ClientMsg::TakeMessage { req: 1, session: s(), id: 1 },
    ]
}

fn variants_in_the_source() -> Vec<String> {
    let src = include_str!("../../haetty-proto/src/wire.rs");
    let from = src.find("pub enum ClientMsg {").expect("the enum is in wire.rs");
    let body = &src[from..];
    let end = body.find("\n}\n").expect("the enum ends");
    let mut names: Vec<String> = body[..end]
        .lines()
        .skip(1)
        .filter(|l| l.starts_with("    ") && !l.starts_with("     ") && !l.trim_start().starts_with("#["))
        .map(|l| l.trim().split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default().to_string())
        .filter(|n| n.chars().next().is_some_and(char::is_uppercase))
        .collect();
    names.sort();
    names.dedup();
    names
}

const VIEW_MAY: [&str; 12] = [
    "ListSessions",
    "GetHealth",
    "GetClaude",
    "GetSessionLog",
    "GetRows",
    "GetPatches",
    "Query",
    "GetMessages",
    "Attach",
    "Detach",
    "NextFrame",
    "Sync",
];

#[test]
fn the_walk_names_every_message_the_enum_has() {
    let mut walked: Vec<String> = every_message().iter().map(|m| msg_name(m).to_string()).collect();
    walked.sort();
    walked.dedup();
    assert_eq!(walked, variants_in_the_source(), "a message was added to ClientMsg: add it to every_message");
}

#[test]
fn a_view_client_may_send_the_read_only_set_and_nothing_else() {
    for m in every_message() {
        let name = msg_name(&m);
        assert_eq!(allowed(&m, Role::View), VIEW_MAY.contains(&name), "{name} as View");
    }
}

#[test]
fn a_view_client_has_no_message_a_program_could_type_or_close_or_answer_with() {
    for name in [
        "Key",
        "Paste",
        "Write",
        "Mouse",
        "Wheel",
        "Resize",
        "Focus",
        "Scroll",
        "SetColorScheme",
        "SetTheme",
        "Create",
        "CreateHeld",
        "StartHeld",
        "Close",
        "SetObservable",
        "EndProcess",
        "IdeAnswer",
        "ClearAttention",
        "SendMessage",
        "CancelMessage",
        "SetReceive",
        "Relay",
        "RelayResult",
        "Friction",
        "GetEdit",
        "ReadEvents",
        "GetScreen",
        "Hook",
        "StatusLine",
        "ClaudeArgs",
        "Hello",
    ] {
        let sent: Vec<ClientMsg> = every_message().into_iter().filter(|m| msg_name(m) == name).collect();
        assert!(!sent.is_empty(), "{name} is not in the walk");
        for m in sent {
            assert!(!allowed(&m, Role::View), "{name} as View");
        }
    }
}

#[test]
fn the_read_only_set_of_view_is_inside_what_control_may_send() {
    for m in every_message() {
        if allowed(&m, Role::View) {
            assert!(allowed(&m, Role::Control), "{} is allowed for View but not for Control", msg_name(&m));
        }
    }
}

#[test]
fn the_other_roles_keep_their_sets() {
    for m in every_message() {
        let name = msg_name(&m);
        let control = !matches!(name, "Hello" | "Hook" | "StatusLine" | "ClaudeArgs" | "ReadEvents" | "GetScreen");
        assert_eq!(allowed(&m, Role::Control), control, "{name} as Control");
        let observe = VIEW_MAY.contains(&name) || matches!(name, "ReadEvents" | "GetScreen");
        assert_eq!(allowed(&m, Role::Observe), observe, "{name} as Observe");
        let task = matches!(name, "CreateHeld" | "Sync" | "SudoRequest");
        assert_eq!(allowed(&m, Role::Task), task, "{name} as Task");
        let report = matches!(name, "Hook" | "StatusLine" | "ClaudeArgs" | "Sync");
        assert_eq!(allowed(&m, Role::Report), report, "{name} as Report");
    }
}

#[test]
fn every_desktop_message_is_control_only_and_no_other_role_gets_one_by_a_default() {
    let desk: Vec<ClientMsg> = every_message().into_iter().filter(|m| msg_name(m).starts_with("Desktop")).collect();
    assert_eq!(desk.len(), 8, "the three of RD1 and the five of RD2");
    for m in &desk {
        for role in [Role::Observe, Role::View, Role::Report, Role::Task] {
            assert!(!allowed(m, role), "{} as {role:?}", msg_name(m));
        }
        assert!(allowed(m, Role::Control), "{} as Control", msg_name(m));
    }
}
