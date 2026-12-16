use std::io::Read;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, Secret};
use haetty_proto::{product, Client, Role};

use crate::edit;
use crate::json::Json;

pub const DEADLINE: Duration = Duration::from_millis(1000);
pub const SYNC_DEADLINE: Duration = Duration::from_millis(250);
const SNAPSHOT_BUDGET: Duration = Duration::from_millis(150);

pub fn is_synchronous(event: &str) -> bool {
    matches!(event, "PreToolUse" | "PermissionRequest")
}

const DIAL: Duration = Duration::from_millis(50);
const MAX_STDIN: u64 = 16 << 20;

pub enum Kind {
    Hook(String),
    StatusLine,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn main(kind: Kind) -> ! {
    std::panic::set_hook(Box::new(|_| {}));
    let start = Instant::now();
    let ts_ms = now_ms();
    let Some(session) = product::env("SESSION_ID").filter(|s| !s.is_empty()) else {
        std::process::exit(0);
    };
    let deadline = match &kind {
        Kind::Hook(e) if is_synchronous(e) => SYNC_DEADLINE,
        _ => DEADLINE,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("haetty-report".into()).spawn(move || {
        let _ = run(kind, session, ts_ms, start + deadline);
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(deadline.saturating_sub(start.elapsed()));
    std::process::exit(0);
}

fn run(kind: Kind, session: String, ts_ms: u64, end: Instant) -> Option<()> {
    let ep = Endpoint::default_for_user().ok()?;
    let client = Client::connect_with(&ep, Role::Report, "hook", DIAL).ok()?;
    let mut input = String::new();
    std::io::stdin().lock().take(MAX_STDIN).read_to_string(&mut input).ok()?;
    let msg = match kind {
        Kind::StatusLine => ClientMsg::StatusLine { session: Some(session), json: Secret(input), ts_ms },
        Kind::Hook(event) => {
            let snapshot = if event == "PreToolUse" { timed_snapshot(&input) } else { None };
            ClientMsg::Hook { session: Some(session), event, json: Secret(input), ts_ms, snapshot }
        }
    };
    client.send(&msg).ok()?;
    client.sync(end.saturating_duration_since(Instant::now())).then_some(())
}

fn timed_snapshot(input: &str) -> Option<haetty_proto::wire::PreSnapshot> {
    let (tx, rx) = std::sync::mpsc::channel();
    let input = input.to_string();
    std::thread::Builder::new()
        .name("haetty-snapshot".into())
        .spawn(move || {
            let _ = tx.send(pre_snapshot(&input));
        })
        .ok()?;
    rx.recv_timeout(SNAPSHOT_BUDGET).ok().flatten()
}

fn pre_snapshot(input: &str) -> Option<haetty_proto::wire::PreSnapshot> {
    let j = Json::parse(input).ok()?;
    let tool = j.get("tool_name").and_then(Json::str)?;
    if !edit::is_edit_tool(tool) || tool == "NotebookEdit" {
        return None;
    }
    let path = edit::target(j.get("tool_input")?)?;
    Some(edit::snapshot(path))
}
