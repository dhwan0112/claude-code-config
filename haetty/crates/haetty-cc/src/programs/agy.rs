use std::ffi::OsString;
use std::io::{Read, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{Row, Step};
use haetty_json::Json;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, ProgramState, Secret};
use haetty_proto::{product, Client, Role};

pub const HOOK_PROGRAMS: &[&str] = &["agy", "codex"];
pub const ENTRYPOINT_ENV: &str = "CLAUDE_CODE_ENTRYPOINT";

const DEADLINE: Duration = Duration::from_millis(1000);
const SYNC_DEADLINE: Duration = Duration::from_millis(250);
const DIAL: Duration = Duration::from_millis(50);
const MAX_STDIN: u64 = 16 << 20;

pub fn hook_event_word(event: &str) -> &str {
    if event.len() <= 64 && event.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        event
    } else {
        ""
    }
}

pub fn inside_claude_env(mut get: impl FnMut(&str) -> Option<OsString>) -> bool {
    haetty_core::CHILD_MARKERS
        .iter()
        .copied()
        .chain(std::iter::once(ENTRYPOINT_ENV))
        .any(|k| get(k).is_some_and(|v| !v.is_empty()))
}

pub fn config_programs_on() -> bool {
    let path = haetty_proto::paths::config_dir().join("config");
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    programs_on_in(&text)
}

pub fn programs_on_in(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut on = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim() != "programs" {
            continue;
        }
        let v = v.trim().trim_matches('"').trim_matches('\'');
        if matches!(v.to_ascii_lowercase().as_str(), "on" | "true" | "yes" | "1") {
            on = true;
        } else if matches!(v.to_ascii_lowercase().as_str(), "off" | "false" | "no" | "0") {
            on = false;
        }
    }
    on
}

fn finish_program_hook(is_agy: bool) -> ! {
    if is_agy {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"{}\n");
        let _ = out.flush();
    }
    std::process::exit(0);
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn report_program_hook(program: &str, event: &str, programs_on: bool) -> ! {
    std::panic::set_hook(Box::new(|_| {}));
    let is_agy = program == "agy";
    if !HOOK_PROGRAMS.contains(&program) || !programs_on {
        finish_program_hook(is_agy);
    }
    let Some(session) = product::env("SESSION_ID").filter(|s| !s.is_empty()) else {
        finish_program_hook(is_agy);
    };
    if is_agy && inside_claude_env(|k| std::env::var_os(k)) {
        finish_program_hook(true);
    }
    let word = hook_event_word(event);
    let what = format!("{program}:{word}");
    let deadline = if matches!(word, "PreToolUse" | "PermissionRequest") { SYNC_DEADLINE } else { DEADLINE };
    let start = Instant::now();
    let ts_ms = now_ms();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("haetty-program-report".into()).spawn(move || {
        let _ = send_program_hook(session, what, ts_ms, start + deadline);
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(deadline.saturating_sub(start.elapsed()));
    finish_program_hook(is_agy);
}

fn send_program_hook(session: String, event: String, ts_ms: u64, end: Instant) -> Option<()> {
    let ep = Endpoint::default_for_user().ok()?;
    let client = Client::connect_with(&ep, Role::Report, "hook", DIAL).ok()?;
    let mut input = String::new();
    std::io::stdin().lock().take(MAX_STDIN).read_to_string(&mut input).ok()?;
    let msg = ClientMsg::Hook { session: Some(session), event, json: Secret(input), ts_ms, snapshot: None };
    client.send(&msg).ok()?;
    client.sync(end.saturating_duration_since(Instant::now())).then_some(())
}

pub const EVENTS: &[&str] = &["SessionStart", "PreInvocation", "PreToolUse", "PostToolUse", "PostInvocation", "Stop"];

pub const ROWS: &[Row] = &[
    ("SessionStart", "", "Waiting"),
    ("PreInvocation", "", "Working"),
    ("PreToolUse", "", "Working"),
    ("PostToolUse", "", "Working"),
    ("PostInvocation", "", "Working"),
    ("Stop", "error is a non-empty value", "Error"),
    ("Stop", "fullyIdle is true", "Done"),
    ("Stop", "otherwise (continuationActive)", "Working"),
];

fn non_empty(v: Option<&Json>) -> bool {
    match v {
        None | Some(Json::Null) | Some(Json::Bool(false)) => false,
        Some(Json::Str(s)) => !s.is_empty(),
        Some(Json::Arr(a)) => !a.is_empty(),
        Some(Json::Obj(o)) => !o.is_empty(),
        Some(_) => true,
    }
}

pub fn step(_prev: Option<ProgramState>, event: &str, json: &Json) -> Step {
    match event {
        "SessionStart" => Step::Set(ProgramState::Waiting),
        "PreInvocation" | "PreToolUse" | "PostToolUse" | "PostInvocation" => Step::Set(ProgramState::Working),
        "Stop" => {
            if non_empty(json.get("error")) {
                Step::Set(ProgramState::Error)
            } else if json.get("fullyIdle").and_then(Json::bool) == Some(true) {
                Step::Set(ProgramState::Done)
            } else {
                Step::Set(ProgramState::Working)
            }
        }
        _ => Step::Keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(prev: Option<ProgramState>, event: &str, payload: &str) -> Step {
        step(prev, event, &Json::parse(payload).unwrap())
    }

    #[test]
    fn every_documented_event_has_a_row_and_a_step() {
        for event in EVENTS {
            assert!(ROWS.iter().any(|(e, _, _)| e == event), "{event}");
            let payload = format!(r#"{{"hookEventName":"{event}","conversationId":"c1","fullyIdle":true}}"#);
            assert_ne!(run(None, event, &payload), Step::Keep, "{event}");
        }
        for (event, _, _) in ROWS {
            assert!(EVENTS.contains(event), "{event}");
        }
    }

    #[test]
    fn session_start_waits() {
        let p = r#"{"hookEventName":"SessionStart","conversationId":"c1","cwd":"/w"}"#;
        assert_eq!(run(None, "SessionStart", p), Step::Set(ProgramState::Waiting));
    }

    #[test]
    fn invocations_and_tools_work() {
        let pre = r#"{"hookEventName":"PreInvocation","invocationNum":1,"initialNumSteps":0}"#;
        let post = r#"{"hookEventName":"PostInvocation","invocationNum":1}"#;
        let tool = r#"{"hookEventName":"PreToolUse","toolCall":{"id":"t","name":"run_command","args":{}},"stepIdx":2}"#;
        let done = r#"{"hookEventName":"PostToolUse","toolCall":{"id":"t","name":"run_command","args":{}},"result":"ok","error":""}"#;
        for (event, payload) in
            [("PreInvocation", pre), ("PostInvocation", post), ("PreToolUse", tool), ("PostToolUse", done)]
        {
            for prev in [None, Some(ProgramState::Waiting), Some(ProgramState::Done)] {
                assert_eq!(run(prev, event, payload), Step::Set(ProgramState::Working), "{event}");
            }
        }
    }

    #[test]
    fn a_tool_error_in_post_tool_use_is_not_a_program_error() {
        let p = r#"{"hookEventName":"PostToolUse","error":"exit 1"}"#;
        assert_eq!(run(Some(ProgramState::Working), "PostToolUse", p), Step::Set(ProgramState::Working));
    }

    #[test]
    fn stop_with_an_error_is_an_error() {
        for e in [r#""boom""#, r#"{"message":"x"}"#, "true", "1"] {
            let p = format!(r#"{{"hookEventName":"Stop","error":{e},"fullyIdle":true}}"#);
            assert_eq!(run(Some(ProgramState::Working), "Stop", &p), Step::Set(ProgramState::Error), "{e}");
        }
    }

    #[test]
    fn stop_with_an_empty_error_is_not_an_error() {
        for e in [r#""""#, "null", "false", "{}", "[]"] {
            let p = format!(r#"{{"hookEventName":"Stop","error":{e},"fullyIdle":true}}"#);
            assert_eq!(run(Some(ProgramState::Working), "Stop", &p), Step::Set(ProgramState::Done), "{e}");
        }
    }

    #[test]
    fn stop_fully_idle_is_done() {
        let p = r#"{"hookEventName":"Stop","executionNum":3,"terminationReason":"completed","fullyIdle":true,"continuationActive":false}"#;
        assert_eq!(run(Some(ProgramState::Working), "Stop", p), Step::Set(ProgramState::Done));
    }

    #[test]
    fn stop_not_fully_idle_keeps_working() {
        let p = r#"{"hookEventName":"Stop","fullyIdle":false,"continuationActive":true}"#;
        assert_eq!(run(Some(ProgramState::Working), "Stop", p), Step::Set(ProgramState::Working));
        let bare = r#"{"hookEventName":"Stop"}"#;
        assert_eq!(run(Some(ProgramState::Done), "Stop", bare), Step::Set(ProgramState::Working));
        let text = r#"{"hookEventName":"Stop","fullyIdle":"true"}"#;
        assert_eq!(run(None, "Stop", text), Step::Set(ProgramState::Working));
    }

    #[test]
    fn unknown_events_keep_the_state() {
        for event in ["UserPromptSubmit", "Notification", "PermissionRequest", "SessionEnd", ""] {
            assert_eq!(run(Some(ProgramState::Working), event, "{}"), Step::Keep, "{event}");
        }
    }

    #[test]
    fn agy_never_asks() {
        let payloads = [
            r#"{"tool_confirmation_pending":true,"agent_state":"tool_use"}"#,
            r#"{"toolCall":{"name":"run_command"},"fullyIdle":false}"#,
        ];
        for event in EVENTS {
            for p in payloads {
                assert_ne!(run(None, event, p), Step::Set(ProgramState::Asking), "{event}");
            }
        }
    }

    #[test]
    fn claude_child_markers_include_entrypoint_and_empty_values_are_ignored() {
        assert!(!inside_claude_env(|_| None));
        assert!(!inside_claude_env(|k| (k == "CLAUDECODE").then(|| OsString::from(""))));
        for key in haetty_core::CHILD_MARKERS.iter().copied().chain(std::iter::once(ENTRYPOINT_ENV)) {
            assert!(inside_claude_env(|k| (k == key).then(|| OsString::from("1"))), "{key}");
        }
    }

    #[test]
    fn programs_setting_parser_reads_last_value_and_skips_leading_bom() {
        assert!(!programs_on_in(""));
        assert!(programs_on_in("\u{feff}programs = on\n"));
        assert!(programs_on_in("# comment\nprograms = \"true\"\n"));
        assert!(!programs_on_in("programs = on\nprograms = off\n"));
    }
}
