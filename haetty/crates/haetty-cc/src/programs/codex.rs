use super::{event_name, Row, Step};
use haetty_json::Json;
use haetty_proto::wire::ProgramState;

pub const EVENTS: [&str; 14] = [
    "SessionStart",
    "SessionEnd",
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

pub const ROWS: &[Row] = &[
    ("SessionStart", "", "Waiting"),
    ("UserPromptSubmit", "", "Working"),
    ("PreToolUse", "", "Working"),
    ("PostToolUse", "", "Working"),
    ("PreModelRequest", "", "Working"),
    ("PreCompact", "", "Working"),
    ("PostCompact", "", "Working"),
    ("PermissionRequest", "", "Asking"),
    ("PostModelRequest", "status = failed", "Working (turn remembered as failed)"),
    ("Stop", "a model request failed in this turn", "Error"),
    ("Stop", "otherwise", "Done"),
    ("Interrupt", "", "Waiting"),
    ("SessionEnd", "", "Clear"),
    ("SubagentStart", "", "Keep"),
    ("SubagentStop", "", "Keep"),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CodexTurn {
    pub failed: bool,
}

pub fn codex_step(turn: &mut CodexTurn, _prev: Option<ProgramState>, event: &str, json: &Json) -> Step {
    let event = if event.is_empty() { event_name(json).unwrap_or("") } else { event };
    match event {
        "SessionStart" => {
            turn.failed = false;
            Step::Set(ProgramState::Waiting)
        }
        "UserPromptSubmit" => {
            turn.failed = false;
            Step::Set(ProgramState::Working)
        }
        "PreToolUse" | "PostToolUse" | "PreModelRequest" | "PreCompact" | "PostCompact" => {
            Step::Set(ProgramState::Working)
        }
        "PermissionRequest" => Step::Set(ProgramState::Asking),
        "PostModelRequest" => {
            let main = json.get("agent_id").and_then(Json::str).is_none_or(str::is_empty);
            if main && json.get("status").and_then(Json::str) == Some("failed") {
                turn.failed = true;
            }
            Step::Set(ProgramState::Working)
        }
        "Stop" => {
            let failed = std::mem::take(&mut turn.failed);
            Step::Set(if failed { ProgramState::Error } else { ProgramState::Done })
        }
        "Interrupt" => {
            turn.failed = false;
            Step::Set(ProgramState::Waiting)
        }
        "SessionEnd" => {
            turn.failed = false;
            Step::Clear
        }
        _ => Step::Keep,
    }
}

pub fn step(prev: Option<ProgramState>, event: &str, json: &Json) -> Step {
    codex_step(&mut CodexTurn::default(), prev, event, json)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(event: &str, extra: &str) -> Json {
        let sep = if extra.is_empty() { "" } else { "," };
        let text = format!(
            r#"{{"session_id":"s1","transcript_path":null,"cwd":"/w","hook_event_name":"{event}","model":"m","turn_id":"t1"{sep}{extra}}}"#
        );
        Json::parse(&text).unwrap()
    }

    fn run(events: &[(&str, &str)]) -> (Option<ProgramState>, CodexTurn) {
        let mut turn = CodexTurn::default();
        let mut state = None;
        for (event, extra) in events {
            match codex_step(&mut turn, state, event, &payload(event, extra)) {
                Step::Set(s) => state = Some(s),
                Step::Clear => state = None,
                Step::Keep => {}
            }
        }
        (state, turn)
    }

    #[test]
    fn rows_cover_exactly_the_documented_events() {
        for event in EVENTS {
            assert!(ROWS.iter().any(|r| r.0 == event), "no row for {event}");
        }
        for row in ROWS {
            assert!(EVENTS.contains(&row.0), "row for unknown event {}", row.0);
        }
        let mut sorted = EVENTS;
        sorted.sort_unstable();
        assert!(sorted.windows(2).all(|w| w[0] != w[1]));
    }

    #[test]
    fn each_event_alone() {
        let cases = [
            ("SessionStart", Step::Set(ProgramState::Waiting)),
            ("UserPromptSubmit", Step::Set(ProgramState::Working)),
            ("PreToolUse", Step::Set(ProgramState::Working)),
            ("PostToolUse", Step::Set(ProgramState::Working)),
            ("PreModelRequest", Step::Set(ProgramState::Working)),
            ("PostModelRequest", Step::Set(ProgramState::Working)),
            ("PreCompact", Step::Set(ProgramState::Working)),
            ("PostCompact", Step::Set(ProgramState::Working)),
            ("PermissionRequest", Step::Set(ProgramState::Asking)),
            ("Stop", Step::Set(ProgramState::Done)),
            ("Interrupt", Step::Set(ProgramState::Waiting)),
            ("SessionEnd", Step::Clear),
            ("SubagentStart", Step::Keep),
            ("SubagentStop", Step::Keep),
        ];
        assert_eq!(cases.len(), EVENTS.len());
        for (event, want) in cases {
            for prev in [None, Some(ProgramState::Asking), Some(ProgramState::Done)] {
                let got = codex_step(&mut CodexTurn::default(), prev, event, &payload(event, ""));
                assert_eq!(got, want, "{event} after {prev:?}");
            }
        }
    }

    #[test]
    fn a_turn_ends_done() {
        let (s, _) = run(&[
            ("SessionStart", ""),
            ("UserPromptSubmit", ""),
            ("PreModelRequest", ""),
            ("PostModelRequest", r#""status":"completed""#),
            ("PreToolUse", ""),
            ("PostToolUse", ""),
            ("Stop", ""),
        ]);
        assert_eq!(s, Some(ProgramState::Done));
    }

    #[test]
    fn a_permission_request_asks_until_the_next_tool_event() {
        let (s, _) = run(&[("UserPromptSubmit", ""), ("PermissionRequest", "")]);
        assert_eq!(s, Some(ProgramState::Asking));
        let (s, _) = run(&[("UserPromptSubmit", ""), ("PermissionRequest", ""), ("PreToolUse", "")]);
        assert_eq!(s, Some(ProgramState::Working));
        let (s, _) = run(&[("PermissionRequest", ""), ("PostToolUse", "")]);
        assert_eq!(s, Some(ProgramState::Working));
    }

    #[test]
    fn a_failed_model_request_makes_stop_an_error() {
        let failed = r#""status":"failed","error":"boom""#;
        let (s, turn) = run(&[("UserPromptSubmit", ""), ("PostModelRequest", failed)]);
        assert_eq!(s, Some(ProgramState::Working));
        assert!(turn.failed);
        let (s, turn) = run(&[("UserPromptSubmit", ""), ("PostModelRequest", failed), ("Stop", "")]);
        assert_eq!(s, Some(ProgramState::Error));
        assert!(!turn.failed);
    }

    #[test]
    fn the_failure_belongs_to_one_turn() {
        let failed = r#""status":"failed","error":"boom""#;
        let (s, _) = run(&[
            ("UserPromptSubmit", ""),
            ("PostModelRequest", failed),
            ("Stop", ""),
            ("UserPromptSubmit", ""),
            ("Stop", ""),
        ]);
        assert_eq!(s, Some(ProgramState::Done));
        let (s, _) = run(&[("PostModelRequest", failed), ("UserPromptSubmit", ""), ("Stop", "")]);
        assert_eq!(s, Some(ProgramState::Done));
        let (s, _) = run(&[("PostModelRequest", failed), ("Interrupt", ""), ("Stop", "")]);
        assert_eq!(s, Some(ProgramState::Done));
    }

    #[test]
    fn completed_and_cancelled_requests_do_not_fail_the_turn() {
        for status in ["completed", "cancelled"] {
            let extra = format!(r#""status":"{status}""#);
            let (s, _) = run(&[("UserPromptSubmit", ""), ("PostModelRequest", &extra), ("Stop", "")]);
            assert_eq!(s, Some(ProgramState::Done), "{status}");
        }
        let (s, _) = run(&[("UserPromptSubmit", ""), ("PostModelRequest", ""), ("Stop", "")]);
        assert_eq!(s, Some(ProgramState::Done));
    }

    #[test]
    fn a_subagent_failure_does_not_fail_the_main_turn() {
        let sub = r#""status":"failed","agent_id":"a1","agent_type":"explorer""#;
        let (s, turn) = run(&[("UserPromptSubmit", ""), ("PostModelRequest", sub), ("Stop", "")]);
        assert!(!turn.failed);
        assert_eq!(s, Some(ProgramState::Done));
    }

    #[test]
    fn an_interrupt_waits_and_a_session_end_clears() {
        let (s, _) = run(&[("UserPromptSubmit", ""), ("PreToolUse", ""), ("Interrupt", "")]);
        assert_eq!(s, Some(ProgramState::Waiting));
        let (s, _) = run(&[("UserPromptSubmit", ""), ("SessionEnd", "")]);
        assert_eq!(s, None);
    }

    #[test]
    fn a_subagent_never_ends_the_main_turn() {
        let sub = r#""agent_id":"a1","agent_type":"explorer""#;
        let (s, _) = run(&[("UserPromptSubmit", ""), ("SubagentStart", sub), ("SubagentStop", sub)]);
        assert_eq!(s, Some(ProgramState::Working));
        let (s, _) = run(&[("PermissionRequest", ""), ("SubagentStop", sub)]);
        assert_eq!(s, Some(ProgramState::Asking));
        for prev in [None, Some(ProgramState::Working), Some(ProgramState::Waiting), Some(ProgramState::Error)] {
            let got = codex_step(&mut CodexTurn::default(), prev, "SubagentStop", &payload("SubagentStop", sub));
            assert_ne!(got, Step::Set(ProgramState::Done));
        }
    }

    #[test]
    fn an_unknown_event_keeps_the_state() {
        for event in ["Notification", "StopFailure", "stop", "", "Unknown"] {
            let got = codex_step(&mut CodexTurn::default(), Some(ProgramState::Working), event, &Json::Null);
            assert_eq!(got, Step::Keep, "{event:?}");
        }
    }

    #[test]
    fn malformed_json_keeps_the_state() {
        for text in ["", "{", "not json", "[1,2]", "42", r#"{"hook_event_name":3}"#] {
            let json = Json::parse(text).unwrap_or(Json::Null);
            let mut turn = CodexTurn::default();
            assert_eq!(codex_step(&mut turn, Some(ProgramState::Working), "", &json), Step::Keep, "{text:?}");
            assert_eq!(turn, CodexTurn::default());
        }
    }

    #[test]
    fn the_event_name_falls_back_to_the_json() {
        let json = payload("Stop", "");
        assert_eq!(step(Some(ProgramState::Working), "", &json), Step::Set(ProgramState::Done));
        assert_eq!(step(Some(ProgramState::Working), "Interrupt", &json), Step::Set(ProgramState::Waiting));
    }

    #[test]
    fn the_stateless_step_never_reports_an_error() {
        let failed = payload("PostModelRequest", r#""status":"failed""#);
        assert_eq!(step(None, "PostModelRequest", &failed), Step::Set(ProgramState::Working));
        assert_eq!(step(None, "Stop", &payload("Stop", "")), Step::Set(ProgramState::Done));
    }
}
