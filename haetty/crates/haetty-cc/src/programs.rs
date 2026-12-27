use haetty_core::{ProgramStatus, StatusState};
use haetty_json::Json;
use haetty_proto::wire::{ProgramKind, ProgramSource, ProgramState};

pub mod activity;
pub mod agy;
pub mod codex;
pub mod opencode;

pub type Row = (&'static str, &'static str, &'static str);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Set(ProgramState),
    Clear,
    Keep,
}

pub const OSC_ROWS: &[Row] = &[
    ("state=idle", "", "Waiting"),
    ("state=working", "", "Working"),
    ("state=blocked", "any kind", "Asking"),
    ("state=done", "", "Done"),
    ("state=error", "", "Error"),
    ("state=clear", "", "Clear"),
];

pub fn rows(kind: ProgramKind, source: ProgramSource) -> &'static [Row] {
    match (source, kind) {
        (ProgramSource::Osc, _) => OSC_ROWS,
        (ProgramSource::Hooks, ProgramKind::Agy) => agy::ROWS,
        (ProgramSource::Hooks, ProgramKind::Codex) => codex::ROWS,
        (ProgramSource::Events, ProgramKind::OpenCode) => opencode::ROWS,
        _ => &[],
    }
}

pub fn event_name(json: &Json) -> Option<&str> {
    json.get("hook_event_name").or_else(|| json.get("hookEventName")).and_then(Json::str).filter(|s| !s.is_empty())
}

pub fn osc_step(status: ProgramStatus) -> Step {
    match status.state {
        StatusState::Idle => Step::Set(ProgramState::Waiting),
        StatusState::Working => Step::Set(ProgramState::Working),
        StatusState::Blocked => Step::Set(ProgramState::Asking),
        StatusState::Done => Step::Set(ProgramState::Done),
        StatusState::Error => Step::Set(ProgramState::Error),
        StatusState::Clear => Step::Clear,
    }
}

pub fn next(kind: ProgramKind, source: ProgramSource, prev: Option<ProgramState>, event: &str, json: &Json) -> Step {
    match (source, kind) {
        (ProgramSource::Osc, _) => {
            let kind_name = json.get("kind").and_then(Json::str);
            match ProgramStatus::from_names(event, kind_name, None) {
                Some(status) => osc_step(status),
                None => Step::Keep,
            }
        }
        (ProgramSource::Hooks, ProgramKind::Agy) => agy::step(prev, event, json),
        (ProgramSource::Hooks, ProgramKind::Codex) => codex::step(prev, event, json),
        (ProgramSource::Events, ProgramKind::OpenCode) => opencode::step(prev, event, json),
        _ => Step::Keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_core::StatusKind;

    fn status(state: StatusState, kind: Option<StatusKind>) -> ProgramStatus {
        ProgramStatus { state, kind, app: None }
    }

    #[test]
    fn the_osc_mapping() {
        let cases = [
            (StatusState::Idle, None, Step::Set(ProgramState::Waiting)),
            (StatusState::Working, None, Step::Set(ProgramState::Working)),
            (StatusState::Blocked, None, Step::Set(ProgramState::Asking)),
            (StatusState::Blocked, Some(StatusKind::Permission), Step::Set(ProgramState::Asking)),
            (StatusState::Blocked, Some(StatusKind::Question), Step::Set(ProgramState::Asking)),
            (StatusState::Blocked, Some(StatusKind::Auth), Step::Set(ProgramState::Asking)),
            (StatusState::Done, None, Step::Set(ProgramState::Done)),
            (StatusState::Error, None, Step::Set(ProgramState::Error)),
            (StatusState::Clear, None, Step::Clear),
        ];
        for (state, kind, want) in cases {
            assert_eq!(osc_step(status(state, kind)), want, "{state:?} {kind:?}");
        }
    }

    #[test]
    fn next_maps_osc_state_names_for_any_program() {
        let none = Json::Null;
        for kind in ProgramKind::ALL {
            let step = |ev: &str| next(kind, ProgramSource::Osc, Some(ProgramState::Done), ev, &none);
            assert_eq!(step("idle"), Step::Set(ProgramState::Waiting));
            assert_eq!(step("clear"), Step::Clear);
            assert_eq!(step("sleeping"), Step::Keep);
        }
        let blocked = Json::parse(r#"{"kind":"auth"}"#).unwrap();
        assert_eq!(
            next(ProgramKind::OpenCode, ProgramSource::Osc, None, "blocked", &blocked),
            Step::Set(ProgramState::Asking)
        );
    }

    #[test]
    fn the_event_name_is_read_in_either_spelling() {
        let snake = Json::parse(r#"{"hook_event_name":"Stop"}"#).unwrap();
        let camel = Json::parse(r#"{"hookEventName":"PreToolUse"}"#).unwrap();
        let both = Json::parse(r#"{"hook_event_name":"A","hookEventName":"B"}"#).unwrap();
        assert_eq!(event_name(&snake), Some("Stop"));
        assert_eq!(event_name(&camel), Some("PreToolUse"));
        assert_eq!(event_name(&both), Some("A"));
        assert_eq!(event_name(&Json::parse(r#"{"hookEventName":""}"#).unwrap()), None);
        assert_eq!(event_name(&Json::parse(r#"{"hookEventName":3}"#).unwrap()), None);
        assert_eq!(event_name(&Json::Null), None);
    }

    #[test]
    fn every_table_has_rows_and_no_empty_event_or_result() {
        let tables = [
            (ProgramKind::Agy, ProgramSource::Hooks),
            (ProgramKind::Codex, ProgramSource::Hooks),
            (ProgramKind::OpenCode, ProgramSource::Events),
            (ProgramKind::OpenCode, ProgramSource::Osc),
        ];
        for (kind, source) in tables {
            let table = rows(kind, source);
            assert!(!table.is_empty(), "{kind:?} {source:?}");
            for (event, _, result) in table {
                assert!(!event.is_empty() && !result.is_empty(), "{kind:?} {source:?}: {event}");
            }
        }
        assert!(rows(ProgramKind::Agy, ProgramSource::Events).is_empty());
    }

    #[test]
    fn next_routes_agy_hooks_to_its_table() {
        let idle = Json::parse(r#"{"hookEventName":"Stop","fullyIdle":true}"#).unwrap();
        assert_eq!(
            next(ProgramKind::Agy, ProgramSource::Hooks, Some(ProgramState::Working), "Stop", &idle),
            Step::Set(ProgramState::Done)
        );
        assert_eq!(next(ProgramKind::Agy, ProgramSource::Events, None, "Stop", &idle), Step::Keep);
    }

    #[test]
    fn next_routes_codex_hooks_to_the_codex_table() {
        let json = Json::parse(r#"{"hook_event_name":"Stop"}"#).unwrap();
        let got = next(ProgramKind::Codex, ProgramSource::Hooks, Some(ProgramState::Working), "Stop", &json);
        assert_eq!(got, Step::Set(ProgramState::Done));
    }

    #[test]
    fn hook_events_of_other_sources_are_kept() {
        let json = Json::parse(r#"{"hookEventName":"Stop"}"#).unwrap();
        for (kind, source) in
            [(ProgramKind::Codex, ProgramSource::Events), (ProgramKind::OpenCode, ProgramSource::Hooks)]
        {
            assert_eq!(next(kind, source, Some(ProgramState::Working), "Stop", &json), Step::Keep);
        }
    }
}
