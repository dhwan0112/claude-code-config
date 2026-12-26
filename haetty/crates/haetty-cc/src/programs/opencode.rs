use super::{Row, Step};
use haetty_json::Json;
use haetty_proto::wire::ProgramState;

pub const ROWS: &[Row] = &[
    ("session.status", "busy or retry", "Working"),
    ("session.status", "idle", "Waiting (kept after Done or Error)"),
    ("session.idle", "", "Waiting (kept after Done or Error)"),
    ("session.execution.started", "", "Working"),
    ("session.execution.succeeded", "", "Done"),
    ("session.execution.failed", "", "Error"),
    ("session.execution.interrupted", "", "Waiting"),
    ("permission.asked", "", "Asking"),
    ("form.created", "", "Asking"),
    ("permission.replied", "", "Working"),
    ("form.replied", "", "Working"),
    ("form.cancelled", "", "Working"),
];

pub fn event_type(envelope: &Json) -> Option<&str> {
    envelope.get("type").and_then(Json::str).filter(|s| !s.is_empty())
}

pub fn directory(envelope: &Json) -> Option<&str> {
    envelope.at(&["location", "directory"]).and_then(Json::str).filter(|s| !s.is_empty())
}

pub fn relevant(event: &str) -> bool {
    ROWS.iter().any(|(name, _, _)| *name == event)
}

pub fn session_id(envelope: &Json) -> Option<&str> {
    let data = envelope.get("data")?;
    data.get("sessionID").or_else(|| data.at(&["form", "sessionID"])).and_then(Json::str).filter(|s| !s.is_empty())
}

fn payload(envelope: &Json) -> Option<&Json> {
    session_id(envelope).and_then(|_| envelope.get("data"))
}

fn status_type(data: &Json) -> Option<&str> {
    let status = data.get("status")?;
    status.get("type").and_then(Json::str).or_else(|| status.str())
}

pub fn step(prev: Option<ProgramState>, event: &str, envelope: &Json) -> Step {
    let Some(data) = payload(envelope) else { return Step::Keep };
    let set = Step::Set;
    let ended = matches!(prev, Some(ProgramState::Done | ProgramState::Error));
    let idle = || if ended { Step::Keep } else { set(ProgramState::Waiting) };
    match event {
        "session.status" => match status_type(data) {
            Some("busy" | "retry") => set(ProgramState::Working),
            Some("idle") => idle(),
            _ => Step::Keep,
        },
        "session.idle" => idle(),
        "session.execution.interrupted" => set(ProgramState::Waiting),
        "session.execution.started" | "permission.replied" | "form.replied" | "form.cancelled" => {
            set(ProgramState::Working)
        }
        "session.execution.succeeded" => set(ProgramState::Done),
        "session.execution.failed" => set(ProgramState::Error),
        "permission.asked" | "form.created" => set(ProgramState::Asking),
        _ => Step::Keep,
    }
}

pub fn step_of(prev: Option<ProgramState>, envelope: &Json) -> Step {
    match event_type(envelope) {
        Some(event) => step(prev, event, envelope),
        None => Step::Keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(kind: &str, data: &str) -> Json {
        Json::parse(&format!(
            r#"{{"id":"evt_1","created":1,"metadata":{{}},"type":"{kind}","location":{{"directory":"/w/p"}},"data":{data}}}"#
        ))
        .unwrap()
    }

    fn run(kind: &str, data: &str) -> Step {
        step_of(None, &envelope(kind, data))
    }

    fn set(s: ProgramState) -> Step {
        Step::Set(s)
    }

    #[test]
    fn session_status_maps_busy_retry_and_idle() {
        let status = |t: &str| run("session.status", &format!(r#"{{"sessionID":"ses_1","status":{{"type":"{t}"}}}}"#));
        assert_eq!(status("busy"), set(ProgramState::Working));
        assert_eq!(status("retry"), set(ProgramState::Working));
        assert_eq!(status("idle"), set(ProgramState::Waiting));
        assert_eq!(status("sleeping"), Step::Keep);
        assert_eq!(run("session.status", r#"{"sessionID":"ses_1"}"#), Step::Keep);
        assert_eq!(run("session.status", r#"{"sessionID":"ses_1","status":{}}"#), Step::Keep);
        assert_eq!(run("session.status", r#"{"sessionID":"ses_1","status":3}"#), Step::Keep);
    }

    #[test]
    fn session_idle_is_waiting() {
        assert_eq!(run("session.idle", r#"{"sessionID":"ses_1"}"#), set(ProgramState::Waiting));
    }

    #[test]
    fn execution_events_map_to_working_done_error_waiting() {
        let d = r#"{"sessionID":"ses_1"}"#;
        assert_eq!(run("session.execution.started", d), set(ProgramState::Working));
        assert_eq!(run("session.execution.succeeded", d), set(ProgramState::Done));
        assert_eq!(
            run("session.execution.failed", r#"{"sessionID":"ses_1","error":{"type":"x","message":"m"}}"#),
            set(ProgramState::Error)
        );
        assert_eq!(
            run("session.execution.interrupted", r#"{"sessionID":"ses_1","reason":"user"}"#),
            set(ProgramState::Waiting)
        );
    }

    #[test]
    fn a_permission_or_form_asks_and_its_answer_resumes_work() {
        assert_eq!(
            run("permission.asked", r#"{"id":"per_1","sessionID":"ses_1","action":"bash","resources":[]}"#),
            set(ProgramState::Asking)
        );
        assert_eq!(
            run("form.created", r#"{"sessionID":"ses_1","form":{"id":"frm_1","sessionID":"ses_1"}}"#),
            set(ProgramState::Asking)
        );
        assert_eq!(
            run("permission.replied", r#"{"sessionID":"ses_1","requestID":"per_1","reply":"once"}"#),
            set(ProgramState::Working)
        );
        assert_eq!(run("form.replied", r#"{"id":"frm_1","sessionID":"ses_1","answer":1}"#), set(ProgramState::Working));
        assert_eq!(run("form.cancelled", r#"{"id":"frm_1","sessionID":"ses_1"}"#), set(ProgramState::Working));
    }

    #[test]
    fn a_form_in_the_documented_shape_asks_and_its_session_is_found() {
        let e = envelope("form.created", r#"{"form":{"id":"frm_1","sessionID":"ses_7","title":"t","fields":[]}}"#);
        assert_eq!(step_of(None, &e), set(ProgramState::Asking));
        assert_eq!(session_id(&e), Some("ses_7"));
        let flat = envelope("permission.asked", r#"{"sessionID":"ses_2","action":"bash"}"#);
        assert_eq!(session_id(&flat), Some("ses_2"));
        let none = envelope("form.created", r#"{"form":{"id":"frm_1"}}"#);
        assert_eq!(session_id(&none), None);
        assert_eq!(step_of(None, &none), Step::Keep);
    }

    #[test]
    fn an_idle_report_does_not_undo_done_or_error() {
        let idle = envelope("session.idle", r#"{"sessionID":"ses_1"}"#);
        let status = envelope("session.status", r#"{"sessionID":"ses_1","status":{"type":"idle"}}"#);
        for e in [&idle, &status] {
            assert_eq!(step_of(Some(ProgramState::Done), e), Step::Keep);
            assert_eq!(step_of(Some(ProgramState::Error), e), Step::Keep);
            for prev in [None, Some(ProgramState::Working), Some(ProgramState::Asking), Some(ProgramState::Waiting)] {
                assert_eq!(step_of(prev, e), set(ProgramState::Waiting), "{prev:?}");
            }
        }
        let interrupted = envelope("session.execution.interrupted", r#"{"sessionID":"ses_1"}"#);
        assert_eq!(step_of(Some(ProgramState::Done), &interrupted), set(ProgramState::Waiting));
    }

    #[test]
    fn every_row_event_is_relevant_and_others_are_not() {
        for (name, _, _) in ROWS {
            assert!(relevant(name), "{name}");
        }
        for other in ["message.updated", "session.error", "question.asked", "permission.updated", ""] {
            assert!(!relevant(other), "{other}");
            assert_eq!(run(other, r#"{"sessionID":"ses_1"}"#), Step::Keep, "{other}");
        }
    }

    #[test]
    fn the_previous_state_does_not_change_a_row() {
        let e = envelope("session.execution.succeeded", r#"{"sessionID":"ses_1"}"#);
        for prev in [None, Some(ProgramState::Asking), Some(ProgramState::Done)] {
            assert_eq!(step_of(prev, &e), set(ProgramState::Done));
        }
    }

    #[test]
    fn malformed_data_keeps_the_state() {
        for data in ["null", "3", r#""x""#, "[]", "{}", r#"{"sessionID":""}"#, r#"{"sessionID":4}"#] {
            assert_eq!(run("session.idle", data), Step::Keep, "{data}");
        }
        let no_data = Json::parse(r#"{"type":"session.idle"}"#).unwrap();
        assert_eq!(step_of(None, &no_data), Step::Keep);
        let no_type = Json::parse(r#"{"data":{"sessionID":"s"}}"#).unwrap();
        assert_eq!(step_of(None, &no_type), Step::Keep);
        let numeric_type = Json::parse(r#"{"type":5,"data":{"sessionID":"s"}}"#).unwrap();
        assert_eq!(step_of(None, &numeric_type), Step::Keep);
        assert_eq!(step_of(None, &Json::Null), Step::Keep);
        assert_eq!(step_of(None, &Json::parse("[1]").unwrap()), Step::Keep);
    }

    #[test]
    fn the_directory_comes_from_the_location() {
        assert_eq!(directory(&envelope("session.idle", "{}")), Some("/w/p"));
        assert_eq!(directory(&Json::parse(r#"{"location":{}}"#).unwrap()), None);
        assert_eq!(directory(&Json::parse(r#"{"location":{"directory":""}}"#).unwrap()), None);
        assert_eq!(directory(&Json::parse(r#"{"location":{"directory":7}}"#).unwrap()), None);
        assert_eq!(directory(&Json::Null), None);
    }
}
