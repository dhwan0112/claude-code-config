use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, Secret};
use haetty_proto::{product, Client, Role};

use crate::json::Json;
use crate::translate::{self, SessionTrack};

pub const DEADLINE: Duration = Duration::from_millis(1000);
pub const SYNC_DEADLINE: Duration = Duration::from_millis(250);
const SNAPSHOT_BUDGET: Duration = Duration::from_millis(150);
const DIAL: Duration = Duration::from_millis(50);
const MAX_STDIN: u64 = 16 << 20;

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

pub fn state_file(run_dir: &std::path::Path, session: &str) -> PathBuf {
    run_dir.join(format!("agy-session-{session}.json"))
}

fn session_run_dir(ep: &Endpoint) -> Option<PathBuf> {
    #[cfg(unix)]
    if let Some(dir) = ep.0.parent().filter(|d| !d.as_os_str().is_empty()) {
        return Some(dir.to_path_buf());
    }
    let _ = ep;
    haetty_proto::paths::private_dir().ok()
}

pub fn main(kind: Kind) -> ! {
    std::panic::set_hook(Box::new(|_| {}));
    let is_hook = matches!(kind, Kind::Hook(_));
    let start = Instant::now();
    let ts_ms = now_ms();
    let Some(session) = product::env("SESSION_ID").filter(|s| !s.is_empty()) else {
        finish_hook(is_hook);
    };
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
    let run_dir = session_run_dir(&ep)?;
    let track_path = state_file(&run_dir, &session);
    let mut input = String::new();
    std::io::stdin().lock().take(MAX_STDIN).read_to_string(&mut input).ok()?;
    let parsed = Json::parse(&input).ok()?;
    match kind {
        Kind::StatusLine => {
            let track = SessionTrack::load(&track_path);
            let tp = (!track.transcript_path.is_empty()).then(|| std::path::Path::new(&track.transcript_path));
            let mapped = translate::statusline(&parsed, tp);
            let msg = ClientMsg::StatusLine { session: Some(session.clone()), json: Secret(mapped.to_string()), ts_ms };
            client.send(&msg).ok()?;
            let asking = parsed
                .get("tool_confirmation_pending")
                .or_else(|| parsed.get("toolConfirmationPending"))
                .and_then(Json::bool)
                .unwrap_or(false);
            if asking {
                let sid = if !track.root_id.is_empty() {
                    track.root_id
                } else {
                    parsed.get("session_id").and_then(Json::str).unwrap_or_default().to_string()
                };
                let ask_payload =
                    crate::json::obj([("session_id", crate::json::s(sid)), ("tool_name", crate::json::s("agy"))]);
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
            let snapshot = if event == "PreToolUse" { timed_snapshot(&input) } else { None };
            let mut track = SessionTrack::load(&track_path);
            let hooks = translate::hook(&mut track, &event, &parsed, snapshot);
            let _ = track.save(&track_path);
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

fn timed_snapshot(input: &str) -> Option<haetty_proto::wire::PreSnapshot> {
    let (tx, rx) = std::sync::mpsc::channel();
    let input = input.to_string();
    std::thread::Builder::new()
        .name("haetty-agy-snapshot".into())
        .spawn(move || {
            let _ = tx.send(translate::pre_snapshot(&input));
        })
        .ok()?;
    rx.recv_timeout(SNAPSHOT_BUDGET).ok().flatten()
}
