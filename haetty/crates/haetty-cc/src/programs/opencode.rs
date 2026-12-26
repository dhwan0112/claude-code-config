use super::{Row, Step};
use haetty_json::Json;
use haetty_proto::wire::ProgramState;

pub const ROWS: &[Row] = &[
    ("session.status", "busy or retry", "Working"),
    ("session.status", "idle", "Waiting"),
    ("session.idle", "", "Waiting"),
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

pub fn step(_prev: Option<ProgramState>, _event: &str, _json: &Json) -> Step {
    Step::Keep
}
