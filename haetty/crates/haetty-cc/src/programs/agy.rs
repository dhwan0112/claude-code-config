use super::{Row, Step};
use haetty_json::Json;
use haetty_proto::wire::ProgramState;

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

pub fn step(_prev: Option<ProgramState>, _event: &str, _json: &Json) -> Step {
    Step::Keep
}
