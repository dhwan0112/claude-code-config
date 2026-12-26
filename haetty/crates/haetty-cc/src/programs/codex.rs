use super::{Row, Step};
use haetty_json::Json;
use haetty_proto::wire::ProgramState;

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

pub fn step(_prev: Option<ProgramState>, _event: &str, _json: &Json) -> Step {
    Step::Keep
}
