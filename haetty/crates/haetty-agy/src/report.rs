use std::io::{Read, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, Secret};
use haetty_proto::{product, Client, Role};

use crate::json::Json;
use crate::translate;

pub const DEADLINE: Duration = Duration::from_millis(1000);
pub const SYNC_DEADLINE: Duration = Duration::from_millis(250);
const SNAPSHOT_BUDGET: Duration = Duration::from_millis(150);
const DIAL: Duration = Duration::from_millis(50);
const MAX_STDIN: u64 = 16 << 20;

const CLAUDE_ENV_MARKERS: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_BRIDGE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_PID",
];

pub fn inside_claude_code() -> bool {
    inside_claude_env(|k| std::env::var_os(k))
}

fn inside_claude_env(mut get: impl FnMut(&str) -> Option<std::ffi::OsString>) -> bool {
    CLAUDE_ENV_MARKERS.iter().any(|k| get(k).is_some_and(|v| !v.is_empty()))
}

pub enum Kind {
    Hook(String),
    StatusLine,
}

pub fn is_synchronous(event: &str) -> bool {
    event == "PreToolUse"
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn finish_hook(is_hook: bool) -> ! {
    if is_hook {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"{}\n");
        let _ = out.flush();
    }
    std::process::exit(0);
}

pub fn main(kind: Kind) -> ! {
    std::panic::set_hook(Box::new(|_| {}));
    let is_hook = matches!(kind, Kind::Hook(_));
    let start = Instant::now();
    let ts_ms = now_ms();
    let Some(session) = product::env("SESSION_ID").filter(|s| !s.is_empty()) else {
        finish_hook(is_hook);
    };
    if inside_claude_code() {
        finish_hook(is_hook);
    }
    let deadline = match &kind {
        Kind::Hook(e) if is_synchronous(e) => SYNC_DEADLINE,
        _ => DEADLINE,
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = std::thread::Builder::new().name("haetty-agy-report".into()).spawn(move || {
        let _ = run(kind, session, ts_ms, start + deadline);
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(deadline.saturating_sub(start.elapsed()));
    finish_hook(is_hook);
}

fn run(kind: Kind, session: String, ts_ms: u64, end: Instant) -> Option<()> {
    let ep = Endpoint::default_for_user().ok()?;
    let client = Client::connect_with(&ep, Role::Report, "agy-hook", DIAL).ok()?;
    let mut input = String::new();
    std::io::stdin().lock().take(MAX_STDIN).read_to_string(&mut input).ok()?;
    let parsed = Json::parse(&input).ok()?;
    match kind {
        Kind::StatusLine => {
            let mapped = translate::statusline(&parsed);
            let msg = ClientMsg::StatusLine { session: Some(session.clone()), json: Secret(mapped.to_string()), ts_ms };
            client.send(&msg).ok()?;
            let asking = parsed
                .get("tool_confirmation_pending")
                .or_else(|| parsed.get("toolConfirmationPending"))
                .and_then(Json::bool)
                .unwrap_or(false);
            if asking {
                let sid = parsed.get("session_id").and_then(Json::str).unwrap_or_default();
                let ask_payload = crate::json::obj([
                    ("haetty_agy", Json::Bool(true)),
                    ("session_id", crate::json::s(sid)),
                    ("tool_name", crate::json::s("agy")),
                ]);
                let ask_msg = ClientMsg::Hook {
                    session: Some(session),
                    event: "PermissionRequest".into(),
                    json: Secret(ask_payload.to_string()),
                    ts_ms: ts_ms.saturating_add(1),
                    snapshot: None,
                };
                client.send(&ask_msg).ok()?;
            }
        }
        Kind::Hook(event) => {
            let snapshot = if event.ends_with("ToolUse") { timed_snapshot(&event, &input) } else { None };
            let hooks = translate::hook(&event, &parsed, snapshot);
            for (i, (ev_name, payload, snap)) in hooks.into_iter().enumerate() {
                let msg = ClientMsg::Hook {
                    session: Some(session.clone()),
                    event: ev_name,
                    json: Secret(payload.to_string()),
                    ts_ms: ts_ms.saturating_add(i as u64),
                    snapshot: snap,
                };
                client.send(&msg).ok()?;
            }
        }
    }
    client.sync(end.saturating_duration_since(Instant::now())).then_some(())
}

fn timed_snapshot(event: &str, input: &str) -> Option<haetty_proto::wire::PreSnapshot> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (event, input) = (event.to_string(), input.to_string());
    std::thread::Builder::new()
        .name("haetty-agy-snapshot".into())
        .spawn(move || {
            let _ = tx.send(translate::snapshot_for(&event, &input));
        })
        .ok()?;
    rx.recv_timeout(SNAPSHOT_BUDGET).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn ignores_reports_when_a_claude_code_child_marker_is_set() {
        assert!(!inside_claude_env(|_| None));
        assert!(!inside_claude_env(|k| (k == "CLAUDECODE").then(|| OsString::from(""))));
        for key in ["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SESSION_ID", "CLAUDE_PID"] {
            assert!(inside_claude_env(|k| (k == key).then(|| OsString::from("1"))), "{key}");
        }
    }
}
