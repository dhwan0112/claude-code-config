use std::path::PathBuf;

use haetty_cc::programs::codex::{codex_step, CodexTurn, EVENTS};
use haetty_cc::programs::{event_name, Step};
use haetty_json::Json;
use haetty_proto::wire::ProgramState;

fn fixture(name: &str) -> Json {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/codex-hooks").join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap();
    Json::parse(&text).unwrap()
}

fn feed(names: &[&str]) -> Option<ProgramState> {
    let mut turn = CodexTurn::default();
    let mut state = None;
    for name in names {
        let json = fixture(name);
        let event = event_name(&json).unwrap().to_string();
        match codex_step(&mut turn, state, &event, &json) {
            Step::Set(s) => state = Some(s),
            Step::Clear => state = None,
            Step::Keep => {}
        }
    }
    state
}

#[test]
fn every_documented_event_has_a_fixture_with_the_common_fields() {
    for event in EVENTS {
        let json = fixture(event);
        assert_eq!(event_name(&json), Some(event));
        for key in ["session_id", "transcript_path", "cwd", "model"] {
            assert!(json.get(key).is_some(), "{event} lacks {key}");
        }
        assert!(matches!(json.get("transcript_path"), Some(Json::Null)), "{event}");
    }
}

#[test]
fn turn_scoped_events_carry_turn_id_and_permission_mode_where_documented() {
    let with_turn = [
        "SubagentStart",
        "UserPromptSubmit",
        "PreModelRequest",
        "PostModelRequest",
        "PreToolUse",
        "PermissionRequest",
        "PostToolUse",
        "PreCompact",
        "PostCompact",
        "SubagentStop",
        "Stop",
        "Interrupt",
    ];
    for event in with_turn {
        assert!(fixture(event).get("turn_id").is_some(), "{event}");
    }
    let with_mode = [
        "SessionStart",
        "PreToolUse",
        "PermissionRequest",
        "PostToolUse",
        "UserPromptSubmit",
        "SubagentStart",
        "SubagentStop",
        "Stop",
        "Interrupt",
    ];
    for event in with_mode {
        assert!(fixture(event).get("permission_mode").is_some(), "{event}");
    }
}

#[test]
fn each_fixture_alone() {
    let cases = [
        ("SessionStart", Step::Set(ProgramState::Waiting)),
        ("SessionEnd", Step::Clear),
        ("SubagentStart", Step::Keep),
        ("UserPromptSubmit", Step::Set(ProgramState::Working)),
        ("PreModelRequest", Step::Set(ProgramState::Working)),
        ("PostModelRequest", Step::Set(ProgramState::Working)),
        ("PostModelRequest-failed", Step::Set(ProgramState::Working)),
        ("PreToolUse", Step::Set(ProgramState::Working)),
        ("PermissionRequest", Step::Set(ProgramState::Asking)),
        ("PostToolUse", Step::Set(ProgramState::Working)),
        ("PreCompact", Step::Set(ProgramState::Working)),
        ("PostCompact", Step::Set(ProgramState::Working)),
        ("SubagentStop", Step::Keep),
        ("Stop", Step::Set(ProgramState::Done)),
        ("Interrupt", Step::Set(ProgramState::Waiting)),
    ];
    for (name, want) in cases {
        let json = fixture(name);
        let event = event_name(&json).unwrap().to_string();
        let got = codex_step(&mut CodexTurn::default(), Some(ProgramState::Working), &event, &json);
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn prompt_tools_stop_is_done() {
    let names = [
        "SessionStart",
        "UserPromptSubmit",
        "PreModelRequest",
        "PostModelRequest",
        "PreToolUse",
        "PostToolUse",
        "Stop",
    ];
    assert_eq!(feed(&names), Some(ProgramState::Done));
}

#[test]
fn prompt_permission_pretooluse_is_working() {
    assert_eq!(feed(&["UserPromptSubmit", "PermissionRequest"]), Some(ProgramState::Asking));
    assert_eq!(feed(&["UserPromptSubmit", "PermissionRequest", "PreToolUse"]), Some(ProgramState::Working));
}

#[test]
fn a_failed_model_request_then_stop_is_an_error() {
    assert_eq!(feed(&["UserPromptSubmit", "PostModelRequest-failed", "Stop"]), Some(ProgramState::Error));
    assert_eq!(
        feed(&["UserPromptSubmit", "PostModelRequest-failed", "Stop", "UserPromptSubmit", "Stop"]),
        Some(ProgramState::Done)
    );
}

#[test]
fn interrupt_waits_and_session_end_clears() {
    assert_eq!(feed(&["UserPromptSubmit", "PreToolUse", "Interrupt"]), Some(ProgramState::Waiting));
    assert_eq!(feed(&["UserPromptSubmit", "SessionEnd"]), None);
}

#[test]
fn a_subagent_stop_never_makes_done() {
    assert_eq!(feed(&["UserPromptSubmit", "SubagentStart", "SubagentStop"]), Some(ProgramState::Working));
    assert_ne!(feed(&["SubagentStop"]), Some(ProgramState::Done));
}

#[test]
fn an_unknown_event_and_broken_json_keep_the_state() {
    let mut json = fixture("Stop");
    json.set("hook_event_name", haetty_json::s("Notification"));
    let name = event_name(&json).unwrap().to_string();
    assert_eq!(codex_step(&mut CodexTurn::default(), Some(ProgramState::Working), &name, &json), Step::Keep);
    assert!(Json::parse("{\"hook_event_name\":\"Stop\"").is_err());
    let broken = Json::parse("{\"hook_event_name\":\"Stop\"").unwrap_or(Json::Null);
    assert_eq!(codex_step(&mut CodexTurn::default(), Some(ProgramState::Working), "", &broken), Step::Keep);
}
