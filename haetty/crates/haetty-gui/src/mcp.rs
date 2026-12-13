//! `haetty mcp` (stage P5, DESIGN.md §6.1): a Model Context Protocol server on standard input and output, JSON-RPC 2.0
//! written by hand, one message per line. Every tool only reads: the tabs that allow observing, a tab's screen, the
//! event log, a wait for one condition, the worker and agent tables, the saved run logs. It talks to the daemon only
//! through [`ObserverClient`] (role Observe), never starts a daemon, and a tab whose observing is off does not exist
//! for it (the type's `observable_sessions`): it is in no list and its id is answered like an unknown one. No tool types into a tab, makes a task or
//! answers a permission question.
//!
//! `haetty mcp install` / `uninstall` show Claude Code's own command that registers or removes this server, and run it
//! after Enter.

use std::collections::HashSet;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_cc::json::{obj, s, Json};
use haetty_proto::wire::SessionInfo;
use haetty_proto::{ObserverClient, SessionState};

use crate::cli::{event_json, json_str, rfc3339, screen_json};

/// The protocol versions this server speaks, newest first.
pub const PROTOCOLS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_LINE: usize = 1 << 20;
const MAX_TEXT: usize = 48_000;
const MAX_WAIT: u64 = 600;
const MAX_CALLS: usize = 16;
const EVENTS_LIMIT: usize = 100;
const POLL: Duration = Duration::from_millis(250);
/// How long calls still running may answer after the input ended.
const LAST_CALLS: Duration = Duration::from_secs(2);
/// The UTF-8 byte order mark: Windows PowerShell's pipeline (once `$OutputEncoding` is UTF-8) and a file saved by
/// Notepad or PowerShell 5.1 put it before the first message.
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

/// One tool: its name, the sentence Claude Code shows the model, and its input schema (JSON text).
pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub schema: &'static str,
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "sessions",
        about: "haetty terminal tabs that allow observing: id, title, folder, state, Claude Code state.",
        schema: r#"{"type":"object","properties":{}}"#,
    },
    Tool {
        name: "screen",
        about: "The visible screen text and state of one observable tab.",
        schema: r#"{"type":"object","properties":{"session":{"type":"string","description":"tab id or its start"}},"required":["session"]}"#,
    },
    Tool {
        name: "events",
        about: "haetty's event log after a cursor (observable tabs only; no typed text). Returns events and the next cursor.",
        schema: r#"{"type":"object","properties":{"since":{"type":"integer","description":"cursor from the last call; 0 = start"},"wait":{"type":"integer","description":"seconds to wait for a first new event (0-600)"},"limit":{"type":"integer","description":"at most this many (1-500, default 100)"}}}"#,
    },
    Tool {
        name: "wait",
        about: "Wait (up to timeout s) for text on a tab's screen, a Claude Code tab's turn end or permission question, or a worker state.",
        schema: r#"{"type":"object","properties":{"for":{"type":"string","enum":["screen","turn_end","permission","worker"]},"session":{"type":"string","description":"tab id or its start"},"text":{"type":"string","description":"for screen"},"worker":{"type":"string","description":"task id or any"},"until":{"type":"string","description":"worker states, comma-separated"},"timeout":{"type":"integer","description":"seconds, default 60, at most 600"}},"required":["for"]}"#,
    },
    Tool {
        name: "workers",
        about: "The orchestrator's tasks and their worker states.",
        schema: r#"{"type":"object","properties":{}}"#,
    },
    Tool {
        name: "agents",
        about: "The subagents of observable Claude Code tabs (or of one).",
        schema: r#"{"type":"object","properties":{"session":{"type":"string","description":"tab id or its start"}}}"#,
    },
    Tool {
        name: "processes",
        about: "Processes of observable tabs (or one): pid, parent, name, cpu, memory, left the tree. No command lines.",
        schema: r#"{"type":"object","properties":{"session":{"type":"string","description":"tab id or its start"}}}"#,
    },
    Tool {
        name: "run_log",
        about: "Logs saved by `haetty run`: without name the list, with name the selected lines.",
        schema: r#"{"type":"object","properties":{"name":{"type":"string"},"grep":{"type":"string"},"lines":{"type":"string","description":"A:B"},"tail":{"type":"integer"}}}"#,
    },
];

/// Where answers go: one line per message, written whole.
pub type Out = Arc<Mutex<Box<dyn Write + Send>>>;

/// `haetty mcp`: serves standard input and output until standard input ends.
pub fn main() -> i32 {
    let out: Out = Arc::new(Mutex::new(Box::new(std::io::stdout())));
    serve(&mut std::io::stdin().lock(), &out);
    0
}

/// Reads messages from `input` until it ends; tool calls run on threads of their own, so a long wait does not hold
/// back a ping or another call. At the end calls still running get [`LAST_CALLS`] to answer.
pub fn serve(input: &mut dyn BufRead, out: &Out) {
    let calls = Arc::new(Calls::default());
    let mut buf = Vec::new();
    let mut first = true;
    loop {
        buf.clear();
        match read_line(input, &mut buf) {
            Ok(Line::End) | Err(_) => return calls.drain(LAST_CALLS),
            Ok(Line::TooLong) => send(out, &error(Json::Null, -32700, "message longer than 1 MiB")),
            Ok(Line::Text) => {
                let marked = std::mem::take(&mut first) && buf.starts_with(BYTE_ORDER_MARK);
                let text = String::from_utf8_lossy(&buf[if marked { BYTE_ORDER_MARK.len() } else { 0 }..]);
                if !text.trim().is_empty() {
                    handle(text.trim(), out, &calls);
                }
            }
        }
    }
}

enum Line {
    Text,
    TooLong,
    End,
}

fn read_line(r: &mut dyn BufRead, buf: &mut Vec<u8>) -> std::io::Result<Line> {
    let mut too_long = false;
    loop {
        let avail = match r.fill_buf() {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if avail.is_empty() {
            return Ok(match (too_long, buf.is_empty()) {
                (true, _) => Line::TooLong,
                (false, true) => Line::End,
                (false, false) => Line::Text,
            });
        }
        let nl = avail.iter().position(|&b| b == b'\n');
        let chunk = &avail[..nl.unwrap_or(avail.len())];
        if !too_long && buf.len() + chunk.len() > MAX_LINE {
            too_long = true;
            buf.clear();
        } else if !too_long {
            buf.extend_from_slice(chunk);
        }
        let used = nl.map_or(avail.len(), |i| i + 1);
        r.consume(used);
        if nl.is_some() {
            return Ok(if too_long { Line::TooLong } else { Line::Text });
        }
    }
}

/// The calls running now, those the client cancelled (their answers are dropped), and how many started calls have
/// their answer neither written nor dropped yet.
#[derive(Default)]
struct Calls {
    state: Mutex<(HashSet<String>, HashSet<String>)>,
    unanswered: AtomicUsize,
}

impl Calls {
    fn start(&self, key: &str) -> bool {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if g.0.len() >= MAX_CALLS || g.0.contains(key) {
            return false;
        }
        g.0.insert(key.to_string());
        self.unanswered.fetch_add(1, Ordering::SeqCst);
        true
    }

    /// The call ended and its id is free for the client's next request. Whether the answer should be sent (the call
    /// was not cancelled); after sending it, or not, the caller says [`answered`], and the server does not exit
    /// before that.
    ///
    /// [`answered`]: Calls::answered
    fn finish(&self, key: &str) -> bool {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        g.0.remove(key);
        !g.1.remove(key)
    }

    fn answered(&self) {
        self.unanswered.fetch_sub(1, Ordering::SeqCst);
    }

    fn drain(&self, within: Duration) {
        let end = Instant::now() + within;
        while Instant::now() < end && self.unanswered.load(Ordering::SeqCst) > 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn cancel(&self, key: &str) {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if g.0.contains(key) {
            g.1.insert(key.to_string());
        }
    }
}

fn send(out: &Out, msg: &Json) {
    let mut line = msg.to_string();
    line.push('\n');
    let mut w = out.lock().unwrap_or_else(|p| p.into_inner());
    let _ = w.write_all(line.as_bytes()).and_then(|_| w.flush());
}

fn response(id: Json, result: Json) -> Json {
    obj([("jsonrpc", s("2.0")), ("id", id), ("result", result)])
}

fn error(id: Json, code: i32, message: &str) -> Json {
    obj([
        ("jsonrpc", s("2.0")),
        ("id", id),
        ("error", obj([("code", Json::Num(code as f64)), ("message", s(message))])),
    ])
}

fn handle(text: &str, out: &Out, calls: &Arc<Calls>) {
    let msg = match Json::parse(text) {
        Ok(m @ Json::Obj(_)) => m,
        Ok(_) => return send(out, &error(Json::Null, -32600, "one JSON-RPC object per line")),
        Err(_) => return send(out, &error(Json::Null, -32700, "parse error")),
    };
    let id = msg.get("id").cloned();
    if id.as_ref().is_some_and(|i| !matches!(i, Json::Str(_) | Json::Num(_))) {
        return send(out, &error(Json::Null, -32600, "id must be a string or a number"));
    }
    let Some(method) = msg.get("method").and_then(Json::str) else {
        if msg.get("result").is_some() || msg.get("error").is_some() {
            return;
        }
        return send(out, &error(id.unwrap_or(Json::Null), -32600, "no method"));
    };
    if msg.get("jsonrpc").and_then(Json::str) != Some("2.0") {
        if let Some(id) = id {
            send(out, &error(id, -32600, "jsonrpc must be \"2.0\""));
        }
        return;
    }
    let params = msg.get("params").cloned().unwrap_or(Json::Obj(vec![]));
    let Some(id) = id else {
        if method == "notifications/cancelled" {
            if let Some(r) = params.get("requestId") {
                calls.cancel(&r.to_string());
            }
        }
        return;
    };
    let answer = match method {
        "initialize" => response(id, initialize(&params)),
        "ping" => response(id, Json::Obj(vec![])),
        "tools/list" => response(id, obj([("tools", Json::Arr(TOOLS.iter().map(tool_json).collect()))])),
        "tools/call" => return call(id, &params, out, calls),
        _ => error(id, -32601, &format!("method not found: {method}")),
    };
    send(out, &answer);
}

fn initialize(params: &Json) -> Json {
    let asked = params.get("protocolVersion").and_then(Json::str).unwrap_or("");
    let version = PROTOCOLS.iter().find(|v| **v == asked).unwrap_or(&PROTOCOLS[0]);
    obj([
        ("protocolVersion", s(*version)),
        ("capabilities", obj([("tools", obj([("listChanged", Json::Bool(false))]))])),
        ("serverInfo", obj([("name", s("haetty")), ("version", s(env!("HAETTY_BUILD_VERSION")))])),
        (
            "instructions",
            s("Read-only view of the haetty terminal: only tabs the person allows observing. Nothing here types into a tab or answers a permission question."),
        ),
    ])
}

fn tool_json(t: &Tool) -> Json {
    obj([
        ("name", s(t.name)),
        ("description", s(t.about)),
        ("inputSchema", Json::parse(t.schema).unwrap_or(Json::Null)),
        ("annotations", obj([("readOnlyHint", Json::Bool(true)), ("openWorldHint", Json::Bool(false))])),
    ])
}

fn call(id: Json, params: &Json, out: &Out, calls: &Arc<Calls>) {
    let Some(name) = params.get("name").and_then(Json::str) else {
        return send(out, &error(id, -32602, "tools/call needs a tool name"));
    };
    let Some(tool) = TOOLS.iter().find(|t| t.name == name) else {
        return send(out, &error(id, -32602, &format!("unknown tool: {name}")));
    };
    let args = match params.get("arguments") {
        None | Some(Json::Null) => Json::Obj(vec![]),
        Some(a @ Json::Obj(_)) => a.clone(),
        Some(_) => return send(out, &error(id, -32602, "arguments must be an object")),
    };
    let key = id.to_string();
    if !calls.start(&key) {
        return send(out, &error(id, -32000, "too many calls at once, or this id is already running"));
    }
    let (out, calls, name) = (out.clone(), calls.clone(), tool.name);
    std::thread::spawn(move || {
        let (text, failed) = match run(name, &args) {
            Ok(t) => (t, false),
            Err(t) => (t, true),
        };
        if calls.finish(&key) {
            let content = Json::Arr(vec![obj([("type", s("text")), ("text", s(cut(&text)))])]);
            send(&out, &response(id, obj([("content", content), ("isError", Json::Bool(failed))])));
        }
        calls.answered();
    });
}

fn cut(text: &str) -> String {
    if text.len() <= MAX_TEXT {
        return text.to_string();
    }
    let mut end = MAX_TEXT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… cut: {} more bytes", &text[..end], text.len() - end)
}

/// Runs one tool: its text, or the text of its failure.
pub fn run(name: &str, a: &Json) -> Result<String, String> {
    match name {
        "sessions" => sessions(),
        "screen" => screen(&want_str(a, "session")?),
        "events" => events(
            num(a, "since")?.unwrap_or(0),
            num(a, "wait")?.unwrap_or(0).min(MAX_WAIT),
            num(a, "limit")?.map_or(EVENTS_LIMIT, |l| l.clamp(1, 500) as usize),
        ),
        "wait" => wait(a),
        "workers" => workers(),
        "agents" => agents(opt_str(a, "session")?.as_deref()),
        "processes" => processes(opt_str(a, "session")?.as_deref()),
        "run_log" => run_log(a),
        _ => Err(format!("unknown tool: {name}")),
    }
}

fn opt_str(a: &Json, k: &str) -> Result<Option<String>, String> {
    match a.get(k) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Str(v)) => Ok(Some(v.clone())),
        Some(_) => Err(format!("{k} must be a string")),
    }
}

fn want_str(a: &Json, k: &str) -> Result<String, String> {
    opt_str(a, k)?.filter(|v| !v.is_empty()).ok_or(format!("{k} is needed"))
}

fn num(a: &Json, k: &str) -> Result<Option<u64>, String> {
    match a.get(k) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Num(n)) if *n >= 0.0 && n.fract() == 0.0 && *n < 9.0e15 => Ok(Some(*n as u64)),
        Some(_) => Err(format!("{k} must be a whole number of 0 or more")),
    }
}

fn observer() -> Result<ObserverClient, String> {
    crate::cli::observer("mcp")
}

fn visible(o: &mut ObserverClient) -> Result<Vec<SessionInfo>, String> {
    o.observable_sessions().map_err(|e| format!("haetty mcp: {e}"))
}

/// The one observable session whose id starts with `want`.
fn pick(list: &[SessionInfo], want: &str) -> Result<String, String> {
    let m: Vec<&SessionInfo> = list.iter().filter(|s| !want.is_empty() && s.id.starts_with(want)).collect();
    match m.as_slice() {
        [s] => Ok(s.id.clone()),
        [] => Err(format!("no observable session {want}")),
        _ => Err(format!("{want} names more than one session")),
    }
}

fn resolve(want: &str) -> Result<(ObserverClient, String), String> {
    let mut o = observer()?;
    let list = visible(&mut o)?;
    let id = pick(&list, want)?;
    Ok((o, id))
}

fn processes(want: Option<&str>) -> Result<String, String> {
    let mut o = observer()?;
    let mut list = visible(&mut o)?;
    if let Some(w) = want {
        let id = pick(&list, w)?;
        list.retain(|s| s.id == id);
    }
    let mut listed = Vec::new();
    for s in list.iter().filter(|s| s.state == SessionState::Running) {
        let (top, rows) = o.processes(&s.id).map_err(|e| format!("haetty mcp: {e}"))?;
        listed.push(crate::ps::Listed { id: s.id.clone(), title: s.title.clone(), top, rows });
    }
    Ok(crate::ps::json_text(&listed, false))
}

fn sessions() -> Result<String, String> {
    let mut o = observer()?;
    let items: Vec<String> = visible(&mut o)?.iter().map(session_json).collect();
    Ok(format!(r#"{{"sessions":[{}]}}"#, items.join(",")))
}

fn session_json(s: &SessionInfo) -> String {
    let (state, code) = match s.state {
        SessionState::Running => ("running", "null".to_string()),
        SessionState::Exited { code } => ("exited", code.map_or("null".into(), |c| c.to_string())),
    };
    let program = Path::new(&s.program).file_name().map_or(s.program.clone(), |n| n.to_string_lossy().into_owned());
    let claude = if s.claude_session.is_empty() {
        "null".to_string()
    } else {
        format!(
            r#"{{"attention":"{:?}","busy":{},"turns":{},"background":{},"report_status":{}}}"#,
            s.attention,
            s.busy,
            s.turns,
            s.background,
            s.report.as_ref().map_or("null".into(), |r| json_str(&r.status))
        )
    };
    format!(
        r#"{{"id":{},"title":{},"cwd":{},"program":{},"state":"{state}","exit_code":{code},"created":{},"window":{},"claude":{claude}}}"#,
        json_str(&s.id),
        json_str(&s.title),
        json_str(&s.cwd),
        json_str(&program),
        json_str(&rfc3339(s.created_ms)),
        s.attached > 0
    )
}

fn screen(want: &str) -> Result<String, String> {
    let (mut o, id) = resolve(want)?;
    o.screen(&id).map(|v| screen_json(&v)).map_err(|_| format!("no observable session {want}"))
}

fn events(since: u64, wait: u64, limit: usize) -> Result<String, String> {
    let mut o = observer()?;
    let end = Instant::now() + Duration::from_secs(wait);
    loop {
        let (mut list, cursor) = o.events(since).map_err(|e| format!("haetty mcp: {e}"))?;
        if !list.is_empty() || Instant::now() >= end {
            let more = list.len() > limit;
            list.truncate(limit);
            let next = if more { list.last().map_or(cursor, |e| e.seq) } else { cursor };
            let items: Vec<String> = list.iter().map(event_json).collect();
            return Ok(format!(r#"{{"events":[{}],"cursor":{next},"more":{more}}}"#, items.join(",")));
        }
        std::thread::sleep(POLL.min(end.saturating_duration_since(Instant::now())));
    }
}

fn wait(a: &Json) -> Result<String, String> {
    let timeout = Duration::from_secs(num(a, "timeout")?.unwrap_or(60).clamp(1, MAX_WAIT));
    let what = want_str(a, "for")?;
    let line = |(line, code): (String, i32)| match code {
        0 => Ok(format!(r#"{{"met":true,"line":{}}}"#, json_str(&line))),
        crate::wait::EXIT_TIMEOUT => Ok(format!(r#"{{"met":false,"line":{}}}"#, json_str(&line))),
        _ => Err(line),
    };
    if what == "worker" {
        let task = opt_str(a, "worker")?.unwrap_or_else(|| "any".into());
        let until = opt_str(a, "until")?;
        let mut args = vec![task.as_str()];
        if let Some(u) = until.as_deref() {
            args.extend(["--until", u]);
        }
        let w = crate::coord::WorkerWait::parse(&args)
            .ok_or(format!("worker needs a task id or any; until: {}", crate::coord::WORDS.join(",")))?;
        return line(wait_worker(&w, timeout));
    }
    let want = want_str(a, "session")?;
    let (_, id) = resolve(&want)?;
    let cond = match what.as_str() {
        "screen" => crate::wait::Cond::ScreenContains { session: id, text: want_str(a, "text")? },
        "turn_end" => crate::wait::Cond::EventStop(id),
        "permission" => crate::wait::Cond::EventPermission(id),
        w => return Err(format!("for must be screen, turn_end, permission or worker, not {w}")),
    };
    line(crate::wait::wait(&cond, timeout))
}

/// The worker rows an observer may see: a task with an observable session. A task whose session cannot be seen —
/// observing off, or the session gone — is left out: the reduced list cannot tell the two apart.
fn worker_rows(o: &mut ObserverClient) -> Result<Vec<crate::coord::Row>, String> {
    let rows = crate::coord::rows(&crate::tasks::load_all(&crate::tasks::dir()), &visible(o)?);
    Ok(rows.into_iter().filter(|r| r.session.is_some()).collect())
}

fn workers() -> Result<String, String> {
    let mut o = observer()?;
    Ok(crate::coord::json(&worker_rows(&mut o)?))
}

fn wait_worker(w: &crate::coord::WorkerWait, timeout: Duration) -> (String, i32) {
    let t0 = Instant::now();
    let mut seen = vec![];
    loop {
        let rows = match observer().and_then(|mut o| worker_rows(&mut o)) {
            Ok(r) => r,
            Err(e) => return (e, 1),
        };
        match w.check(&rows, &mut seen) {
            Ok(Some(line)) => return (format!("{line} after {:.1} s", t0.elapsed().as_secs_f64()), 0),
            Ok(None) => {}
            Err(e) => return (e, 1),
        }
        let left = timeout.saturating_sub(t0.elapsed());
        if left.is_zero() {
            return (format!("timed out after {} s: {}", timeout.as_secs(), w.describe()), crate::wait::EXIT_TIMEOUT);
        }
        std::thread::sleep(Duration::from_secs(1).min(left));
    }
}

fn agents(want: Option<&str>) -> Result<String, String> {
    let mut o = observer()?;
    let list = visible(&mut o)?;
    let ids = match want {
        Some(w) => vec![pick(&list, w)?],
        None => list.iter().filter(|s| !s.claude_session.is_empty()).map(|s| s.id.clone()).collect(),
    };
    let mut items = vec![];
    for id in ids {
        if let Ok(info) = o.claude(&id) {
            items.push(crate::cli::agents_json(&id, &info));
        }
    }
    Ok(format!(r#"{{"sessions":[{}]}}"#, items.join(",")))
}

/// A run log's name: a file name in the runs folder, never a path.
fn log_name(n: &str) -> Result<PathBuf, String> {
    let plain = !n.is_empty() && !n.starts_with('.') && !n.contains(['/', '\\', ':']) && n.ends_with(".log");
    if !plain {
        return Err("name is a file name from the list (no path)".into());
    }
    Ok(crate::run::runs_dir().join(n))
}

fn run_log(a: &Json) -> Result<String, String> {
    let file = opt_str(a, "name")?.map(|n| log_name(&n)).transpose()?;
    let lines = match opt_str(a, "lines")? {
        None => None,
        Some(v) => {
            let (x, y) = v.split_once(':').ok_or("lines is A:B")?;
            Some((x.parse::<usize>().map_err(|_| "lines is A:B")?, y.parse::<usize>().map_err(|_| "lines is A:B")?))
        }
    };
    let tail = num(a, "tail")?.map(|t| t as usize);
    let grep = opt_str(a, "grep")?;
    let (text, code) = crate::run::log_in(&crate::run::runs_dir(), file.as_deref(), grep.as_deref(), lines, tail);
    if code == 0 {
        Ok(text)
    } else {
        Err(text)
    }
}

pub const ADMIN_USAGE: &str = "error: usage: haetty mcp [install | uninstall] [--scope user|local|project] [--print]";

/// What `haetty mcp install` or `uninstall` asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admin {
    pub install: bool,
    pub scope: String,
    pub print: bool,
}

pub fn parse_admin(args: &[String]) -> Result<Admin, String> {
    let install = match args.first().map(String::as_str) {
        Some("install") => true,
        Some("uninstall") => false,
        _ => return Err(ADMIN_USAGE.into()),
    };
    let mut a = Admin { install, scope: "user".into(), print: false };
    let mut it = args[1..].iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--print" => a.print = true,
            "--scope" | "-s" => {
                a.scope = it
                    .next()
                    .cloned()
                    .filter(|v| ["user", "local", "project"].contains(&v.as_str()))
                    .ok_or(ADMIN_USAGE)?;
            }
            _ => return Err(ADMIN_USAGE.into()),
        }
    }
    Ok(a)
}

/// The name this instance registers under: `haetty`, or `haetty-NAME` for an instance of its own.
pub fn server_name() -> String {
    match haetty_proto::product::instance() {
        i if i.is_empty() => "haetty".into(),
        i => format!("haetty-{i}"),
    }
}

/// Claude Code's arguments that register (or remove) this server.
pub fn claude_args(a: &Admin, exe: &Path) -> Vec<String> {
    let name = server_name();
    let mut v: Vec<String> =
        ["mcp", if a.install { "add" } else { "remove" }, "--scope", &a.scope].map(String::from).into();
    v.push(name);
    if a.install {
        let inst = haetty_proto::product::instance();
        if !inst.is_empty() {
            v.extend(["-e".into(), format!("HAETTY_INSTANCE={inst}")]);
        }
        v.extend(["--".into(), exe.to_string_lossy().into_owned(), "mcp".into()]);
    }
    v
}

fn search_path() -> std::ffi::OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    match std::env::var_os(haetty_cc::proxy::DIR_ENV) {
        Some(d) if !d.is_empty() => haetty_cc::proxy::path_without(&path, Path::new(&d)),
        _ => path,
    }
}

fn canon(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// The path to register: the first `haetty` on `PATH` (the proxy folder left out) that is this program, so the
/// registration follows the installed link across updates (Windows: the `current` junction); else this program's
/// own path. Never with Windows' `\\?\` prefix, which this program sees as its own path when it was started by one.
pub fn server_exe(exe: &Path) -> PathBuf {
    let own = canon(exe);
    let name = if cfg!(windows) { "haetty.exe" } else { "haetty" };
    let found = std::env::split_paths(&search_path()).map(|d| d.join(name)).find(|c| c.is_file() && canon(c) == own);
    haetty_cc::winpath::plain_path(&found.unwrap_or_else(|| exe.to_path_buf()))
}

/// The claude the person installed: the first on `PATH` that is not haetty, the proxy folder left out.
pub fn real_claude() -> Option<PathBuf> {
    haetty_cc::proxy::find_real(&search_path(), &haetty_proto::product::exe_path())
}

/// The command as the person would type it: every word quoted for a POSIX shell. On Windows `claude` by its name
/// (the one found is the first on `PATH`) and the other words in double quotes where needed: the one spelling cmd,
/// PowerShell and Git Bash read alike. A quoted program path starts nothing in PowerShell, and cmd knows no single
/// quotes.
fn shown_line(windows: bool, claude: &Path, args: &[String]) -> String {
    let words: Vec<String> = if windows {
        std::iter::once("claude".to_string()).chain(args.iter().map(|w| haetty_cc::launch::quote_windows(w))).collect()
    } else {
        std::iter::once(claude.to_string_lossy().into_owned())
            .chain(args.iter().cloned())
            .map(|w| haetty_cc::launch::quote(&w))
            .collect()
    };
    words.join(" ")
}

/// The person's answer: a line of standard input. On Windows, when that is at its end and the proxy folder's
/// console `haetty.exe` started this windowed program from a tab's terminal (it cannot hand the terminal on as
/// input, and says so in the environment), a line of that terminal.
fn answer_line() -> Option<String> {
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(n) if n > 0 => Some(line),
        _ => terminal_line(),
    }
}

#[cfg(windows)]
fn terminal_line() -> Option<String> {
    crate::FROM_TAB_TERMINAL.load(Ordering::Relaxed).then(crate::parent_console_line).flatten()
}

#[cfg(not(windows))]
fn terminal_line() -> Option<String> {
    None
}

/// `haetty mcp install|uninstall`: shows Claude Code's command, runs it after Enter (an empty line), and gives its
/// exit code. `--print` only shows it. haetty never edits Claude Code's configuration files itself.
pub fn admin(a: &Admin) -> (String, i32) {
    let exe = haetty_proto::product::exe_path();
    let Some(claude) = real_claude() else {
        return ("haetty mcp: no claude on PATH (Claude Code's own command does the registration)".into(), 1);
    };
    let args = claude_args(a, &server_exe(&exe));
    let shown = shown_line(cfg!(windows), &claude, &args);
    if a.print {
        return (shown, 0);
    }
    println!("{shown}");
    print!("Enter runs it; anything else or end of input cancels: ");
    let _ = std::io::stdout().flush();
    if !answer_line().is_some_and(|l| l.trim().is_empty()) {
        return ("cancelled".into(), 1);
    }
    match std::process::Command::new(&claude).args(&args).status() {
        Ok(st) => (String::new(), st.code().unwrap_or(1)),
        Err(e) => (format!("haetty mcp: {}: {e}", claude.display()), 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_reaches_the_daemon_only_as_an_observer() {
        let src = include_str!("mcp.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        for word in ["Client::", "Role::", "ClientMsg", "RemoteHandle", "Origin", "connect_or_spawn", "send_message"] {
            assert!(!code.contains(word), "mcp.rs names {word}");
        }
        assert!(code.contains("crate::cli::observer(\"mcp\")"));
        let flag = code.match_indices(".observable").any(|(i, w)| !code[i + w.len()..].starts_with('_'));
        assert!(!code.contains(".sessions()") && !flag, "the list comes filtered from the type");
    }

    #[test]
    fn the_tools_only_read_and_their_schemas_parse() {
        let mut names = HashSet::new();
        for t in TOOLS {
            assert!(names.insert(t.name), "{} twice", t.name);
            let schema = Json::parse(t.schema).unwrap_or_else(|e| panic!("{}: {e}", t.name));
            assert_eq!(schema.get("type").and_then(Json::str), Some("object"), "{}", t.name);
            assert!(t.about.len() <= 130, "{}: keep the description short", t.name);
            for verb in ["send", "type", "write", "key", "paste", "input", "create", "task", "answer", "close", "kill"]
            {
                assert!(!t.name.contains(verb), "{} sounds like input", t.name);
            }
        }
    }

    fn lines(input: &[u8]) -> Vec<String> {
        let mut r = std::io::BufReader::with_capacity(7, input);
        let mut out = vec![];
        let mut buf = vec![];
        loop {
            buf.clear();
            match read_line(&mut r, &mut buf).unwrap() {
                Line::End => return out,
                Line::TooLong => out.push("<long>".into()),
                Line::Text => out.push(String::from_utf8_lossy(&buf).into_owned()),
            }
        }
    }

    #[test]
    fn lines_are_split_and_a_long_one_is_dropped_whole() {
        assert_eq!(lines(b"a\nbc\n\nlast"), ["a", "bc", "", "last"]);
        let mut big = vec![b'x'; MAX_LINE + 1];
        big.extend_from_slice(b"\nok\n");
        assert_eq!(lines(&big), ["<long>", "ok"]);
        let mut edge = vec![b'y'; MAX_LINE];
        edge.push(b'\n');
        assert_eq!(lines(&edge)[0].len(), MAX_LINE);
    }

    struct Slow(Arc<Mutex<Vec<u8>>>, Duration);

    impl Write for Slow {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            std::thread::sleep(self.1);
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// What `serve` has written when it returns, each write taking `delay`.
    fn served(mut input: &[u8], delay: Duration) -> String {
        let got = Arc::new(Mutex::new(vec![]));
        let out: Out = Arc::new(Mutex::new(Box::new(Slow(got.clone(), delay))));
        serve(&mut input, &out);
        let bytes = got.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn the_server_ends_only_after_a_calls_answer_is_written() {
        let call = br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"screen","arguments":{}}}"#;
        let got = served(call, Duration::from_millis(300));
        assert!(got.contains(r#""id":7"#) && got.contains("session is needed") && got.ends_with('\n'), "{got:?}");
    }

    #[test]
    fn an_id_is_free_again_while_its_answer_is_written() {
        let calls = Calls::default();
        assert!(calls.start("54") && !calls.start("54"), "one call per id at a time");
        assert!(calls.finish("54"), "not cancelled: the answer is wanted");
        assert!(calls.start("54"), "the client may use the id again as soon as it reads the answer");
        calls.cancel("54");
        assert!(!calls.finish("54"), "a cancelled call's answer is dropped");
        calls.answered();
        calls.answered();
        let t0 = Instant::now();
        calls.drain(Duration::from_secs(5));
        assert!(t0.elapsed() < Duration::from_secs(1), "nothing is left to wait for");
    }

    #[test]
    fn a_byte_order_mark_before_the_first_message_is_passed_over() {
        let got = served(b"\xEF\xBB\xBF{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\r\n", Duration::ZERO);
        assert_eq!(got, "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n");
    }

    #[test]
    fn long_text_is_cut_on_a_character_boundary() {
        assert_eq!(cut("short"), "short");
        let t = "가".repeat(MAX_TEXT);
        let c = cut(&t);
        assert!(c.len() < MAX_TEXT + 40 && c.contains("… cut: "), "{}", c.len());
    }

    fn info(id: &str) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            program: "/bin/sh".into(),
            title: String::new(),
            cwd: String::new(),
            state: SessionState::Running,
            created_ms: 0,
            pid: None,
            cols: 80,
            rows: 24,
            args: vec![],
            attached: 0,
            claude_session: String::new(),
            attention: Default::default(),
            busy: false,
            turns: 0,
            background: 0,
            report: None,
            observable: true,
            scrollback: 0,
            messages: Default::default(),
            pty: String::new(),
        }
    }

    #[test]
    fn a_session_is_picked_by_its_start() {
        let list = [info("s1a"), info("s1b"), info("s2")];
        assert_eq!(pick(&list, "s2"), Ok("s2".into()));
        assert_eq!(pick(&list, "s1a"), Ok("s1a".into()));
        assert_eq!(pick(&list, "s1"), Err("s1 names more than one session".into()));
        assert_eq!(pick(&list, "s9"), Err("no observable session s9".into()));
        assert_eq!(pick(&list, ""), Err("no observable session ".into()));
    }

    #[test]
    fn numbers_and_strings_are_checked() {
        let a = Json::parse(r#"{"n":3,"neg":-1,"frac":1.5,"s":"x","bad":7}"#).unwrap();
        assert_eq!(num(&a, "n"), Ok(Some(3)));
        assert_eq!(num(&a, "none"), Ok(None));
        assert!(num(&a, "neg").is_err() && num(&a, "frac").is_err() && num(&a, "s").is_err());
        assert_eq!(opt_str(&a, "s"), Ok(Some("x".into())));
        assert!(opt_str(&a, "bad").is_err());
        assert!(want_str(&a, "none").is_err());
    }

    #[test]
    fn run_log_names_are_plain_file_names() {
        for bad in ["", "../x.log", "/etc/x.log", "a/b.log", "a\\b.log", "C:x.log", ".x.log", "x.txt"] {
            assert!(log_name(bad).is_err(), "{bad}");
        }
        assert!(log_name("1764700000000-1-echo.log").is_ok());
    }

    #[test]
    fn install_and_uninstall_arguments() {
        let words = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(parse_admin(&words("install")), Ok(Admin { install: true, scope: "user".into(), print: false }));
        assert_eq!(
            parse_admin(&words("uninstall --scope project --print")),
            Ok(Admin { install: false, scope: "project".into(), print: true })
        );
        for bad in ["", "add", "install --scope", "install --scope all", "install -x"] {
            assert!(parse_admin(&words(bad)).is_err(), "{bad}");
        }
        let a = Admin { install: true, scope: "local".into(), print: false };
        let v = claude_args(&a, Path::new("/opt/h/haetty"));
        let name = server_name();
        assert_eq!(&v[..5], ["mcp", "add", "--scope", "local", name.as_str()]);
        assert_eq!(&v[v.len() - 3..], ["--", "/opt/h/haetty", "mcp"]);
        let r = claude_args(&Admin { install: false, ..a }, Path::new("/x"));
        assert_eq!(r, ["mcp", "remove", "--scope", "local", name.as_str()]);
    }

    #[test]
    fn the_shown_line_is_quoted_for_the_shells_of_its_platform() {
        let a = Admin { install: true, scope: "user".into(), print: true };
        let name = server_name();
        let env = match haetty_proto::product::instance() {
            i if i.is_empty() => String::new(),
            i => format!(" -e HAETTY_INSTANCE={i}"),
        };
        let posix = shown_line(false, Path::new("/opt/my tools/claude"), &claude_args(&a, Path::new("/opt/h/haetty")));
        assert_eq!(posix, format!("'/opt/my tools/claude' mcp add --scope user {name}{env} -- /opt/h/haetty mcp"));
        let claude = Path::new(r"C:\Program Files\nodejs\claude.cmd");
        for exe in [r"C:\Program Files\haetty\current\haetty.exe", r"C:\새 폴더 a\haetty.exe", r"C:\tools\haetty.exe"]
        {
            let line = shown_line(true, claude, &claude_args(&a, Path::new(exe)));
            assert_eq!(line, format!("claude mcp add --scope user {name}{env} -- \"{exe}\" mcp"));
        }
    }
}
