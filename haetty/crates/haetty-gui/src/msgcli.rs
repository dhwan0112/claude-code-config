use std::time::{Duration, Instant};

use haetty_cc::msg;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{MessageState, WireMessage};
use haetty_proto::{Client, ConnectError, Role, SessionInfo, SessionState};

use crate::cli::json_str;
use crate::tasks::{self, Task};

pub const COORDINATOR_ENV: &str = msg::COORDINATOR_ENV;
pub const ATTACH_ENV: &str = "HAETTY_ATTACH";

pub const SEND_USAGE: &str =
    "usage: haetty send [HOST:]SESSION|TASK TEXT [--wait [--timeout S]] | haetty send SESSION|TASK \
     --file FILE [--wait] | haetty send --cancel ID | haetty send --show ID | haetty send --list [--json]";
pub const ASK_TIMEOUT: u64 = 110;

pub const ASK_USAGE: &str = "usage: haetty ask [--to [HOST:]SESSION|TASK] [--timeout SECONDS] QUESTION";
pub const HANDOFF_USAGE: &str =
    "usage: haetty handoff [--to new-tab|new-window|worktree] [--model MODEL] [--summary FILE] [--host HOST|any:HOST,HOST|auto] [--repo DIR] [--dry-run]";

#[derive(Debug, PartialEq)]
pub enum Send {
    Text { to: String, text: Option<String>, file: Option<String>, wait: Option<u64> },
    Cancel(u64),
    Show(u64),
    List { json: bool },
}

pub fn parse_send(args: &[String]) -> Result<Send, String> {
    let mut wait = None;
    let mut rest: Vec<String> = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--wait" => wait = Some(wait.unwrap_or(ASK_TIMEOUT)),
            "--timeout" => {
                let n = it.next().and_then(|v| v.parse().ok()).ok_or(SEND_USAGE)?;
                wait = Some(n);
            }
            _ => rest.push(a.clone()),
        }
    }
    match parse_send_plain(&rest)? {
        Send::Text { to, text, file, .. } => Ok(Send::Text { to, text, file, wait }),
        _ if wait.is_some() => Err(SEND_USAGE.into()),
        other => Ok(other),
    }
}

fn parse_send_plain(args: &[String]) -> Result<Send, String> {
    match args {
        [c, id] if c == "--cancel" => id.parse().map(Send::Cancel).map_err(|_| SEND_USAGE.to_string()),
        [c, id] if c == "--show" => id.parse().map(Send::Show).map_err(|_| SEND_USAGE.to_string()),
        [l] if l == "--list" => Ok(Send::List { json: false }),
        [l, j] | [j, l] if l == "--list" && j == "--json" => Ok(Send::List { json: true }),
        [to, f, file] if f == "--file" && !to.starts_with('-') => {
            Ok(Send::Text { to: to.clone(), text: None, file: Some(file.clone()), wait: None })
        }
        [to, text] if !to.starts_with('-') => {
            Ok(Send::Text { to: to.clone(), text: Some(text.clone()), file: None, wait: None })
        }
        _ => Err(SEND_USAGE.into()),
    }
}

#[derive(Debug, PartialEq)]
pub struct Ask {
    pub question: String,
    pub to: Option<String>,
    pub timeout: u64,
}

pub fn parse_ask(args: &[String]) -> Result<Ask, String> {
    let mut a = Ask { question: String::new(), to: None, timeout: ASK_TIMEOUT };
    let mut it = args.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--to" => a.to = Some(it.next().ok_or(ASK_USAGE)?.clone()),
            "--timeout" => a.timeout = it.next().and_then(|v| v.parse().ok()).ok_or(ASK_USAGE)?,
            q if !q.starts_with('-') && a.question.is_empty() => a.question = q.to_string(),
            _ => return Err(ASK_USAGE.into()),
        }
    }
    if a.question.trim().is_empty() {
        return Err(ASK_USAGE.into());
    }
    Ok(a)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    NewTab,
    NewWindow,
    Worktree,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handoff {
    pub to: Where,
    pub model: String,
    pub summary: Option<String>,
    pub host: Option<String>,
    pub repo: Option<String>,
    pub coordinator: Option<String>,
    pub dry_run: bool,
}

pub fn parse_handoff(args: &[String]) -> Result<Handoff, String> {
    let mut h = Handoff {
        to: Where::NewTab,
        model: String::new(),
        summary: None,
        host: None,
        repo: None,
        coordinator: None,
        dry_run: false,
    };
    let mut it = args.iter();
    while let Some(x) = it.next() {
        if x == "--dry-run" {
            h.dry_run = true;
            continue;
        }
        let v = it.next().ok_or(HANDOFF_USAGE)?;
        match x.as_str() {
            "--to" => {
                h.to = match v.as_str() {
                    "new-tab" => Where::NewTab,
                    "new-window" => Where::NewWindow,
                    "worktree" => Where::Worktree,
                    _ => return Err(HANDOFF_USAGE.into()),
                }
            }
            "--model" => h.model = tasks::flag_value(v).map_err(|e| format!("--model: {e}"))?,
            "--summary" => h.summary = Some(v.clone()),
            "--host" if crate::dispatch::parse_spec(v).is_some() => h.host = Some(v.clone()),
            "--repo" if !v.is_empty() => h.repo = Some(v.clone()),
            "--coordinator" if msg::parse_address(v).is_ok_and(|a| a.host.is_some()) => h.coordinator = Some(v.clone()),
            _ => return Err(HANDOFF_USAGE.into()),
        }
    }
    if h.dry_run && !h.host.as_deref().is_some_and(crate::dispatch::chooses) {
        return Err(HANDOFF_USAGE.into());
    }
    Ok(h)
}

fn connect(name: &str) -> Result<Client, String> {
    let ep = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    match Client::connect(&ep, Role::Control, name) {
        Ok(c) => Ok(c),
        Err(ConnectError::NotRunning) => Err("no haetty daemon runs".into()),
        Err(e) => Err(e.to_string()),
    }
}

fn own_session(list: &[SessionInfo]) -> Option<String> {
    let id = std::env::var(haetty_proto::product::SESSION_ENV).ok()?;
    list.iter().any(|s| s.id == id).then_some(id)
}

pub fn resolve(target: &str, list: &[SessionInfo], tasks: &[Task]) -> Result<String, String> {
    if list.iter().any(|s| s.id == target) {
        return Ok(target.to_string());
    }
    let t = tasks.iter().find(|t| t.id == target).ok_or(format!("no session or task {target}"))?;
    crate::coord::task_session(t, list)
        .filter(|s| s.state == SessionState::Running)
        .map(|s| s.id.clone())
        .ok_or(format!("task {target} has no running session"))
}

fn name_of(sid: &str, list: &[SessionInfo], tasks: &[Task]) -> String {
    let Some(s) = list.iter().find(|s| s.id == sid) else { return String::new() };
    let folder = crate::app::osc7_path(&s.cwd);
    tasks.iter().find(|t| t.owns(&folder, sid)).map(|t| t.id.clone()).unwrap_or_default()
}

fn read_text(path: &str) -> Result<String, String> {
    use std::io::Read as _;
    let mut s = String::new();
    let r = if path == "-" {
        std::io::stdin().take(msg::MAX_TEXT as u64 + 1).read_to_string(&mut s)
    } else {
        std::fs::File::open(path).and_then(|f| f.take(msg::MAX_TEXT as u64 + 1).read_to_string(&mut s))
    };
    r.map_err(|e| format!("{path}: {e}"))?;
    Ok(s)
}

pub fn send(cmd: &Send) -> (String, i32) {
    match send_inner(cmd) {
        Ok(s) => (s, 0),
        Err(e) => {
            let code = if e.contains(" still waits for ") { 124 } else { 1 };
            (format!("haetty send: {e}"), code)
        }
    }
}

fn send_inner(cmd: &Send) -> Result<String, String> {
    let c = connect("send")?;
    let r = |e: std::io::Error| e.to_string();
    match cmd {
        Send::Cancel(id) => {
            let outgoing =
                c.messages(None).map_err(r)?.iter().any(|m| m.id == *id && m.remote.as_ref().is_some_and(|x| x.out));
            c.cancel_message(*id).map_err(r)??;
            Ok(if outgoing {
                format!("message {id} withdrawn here; if the window had begun to hand it over, it arrives anyway")
            } else {
                format!("message {id} withdrawn")
            })
        }
        Send::Show(id) => {
            let all = c.messages(None).map_err(r)?;
            all.iter().find(|m| m.id == *id).map(msg::show).ok_or(format!("no message {id}"))
        }
        Send::List { json } => {
            let all = c.messages(None).map_err(r)?;
            let waiting: Vec<&WireMessage> = all
                .iter()
                .filter(|m| m.state == MessageState::Queued || (m.ask && m.state == MessageState::Delivered))
                .collect();
            let list = c.list_sessions().map_err(r)?;
            let rows: Vec<Row> = waiting.into_iter().map(|m| (m, reason(&c, m, &list))).collect();
            Ok(if *json { list_json(&rows) } else { list_text(&rows) })
        }
        Send::Text { to, text, file, wait } => {
            let text = match (text, file) {
                (Some(t), _) => t.clone(),
                (None, Some(f)) => read_text(f)?,
                (None, None) => return Err(SEND_USAGE.into()),
            };
            let list = c.list_sessions().map_err(r)?;
            let tasks = tasks::load_all(&tasks::dir());
            let from = own_session(&list);
            let name = from.as_deref().map(|f| name_of(f, &list, &tasks)).unwrap_or_default();
            let to = match route(to)? {
                Route::Remote { host, tab } => {
                    return send_remote(&c, from.as_deref(), &name, &host, &tab, &text);
                }
                Route::Local(t) => t,
            };
            let to = resolve(&to, &list, &tasks)?;
            let id = c.send_message(from.as_deref(), &name, Some(&to), false, &text).map_err(r)??;
            let mut state = c.messages(Some(&to)).map_err(r)?.into_iter().find(|m| m.id == id).map(|m| m.state);
            if let Some(secs) = wait {
                let end = Instant::now() + Duration::from_secs(*secs);
                while state == Some(MessageState::Queued) && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(300));
                    state = c.messages(Some(&to)).map_err(r)?.into_iter().find(|m| m.id == id).map(|m| m.state);
                }
                match state {
                    Some(MessageState::Queued) => {
                        return Err(format!(
                            "message {id} still waits for {to} after {secs} s (withdraw: haetty send --cancel {id})"
                        ))
                    }
                    Some(MessageState::Cancelled) | None => return Err(format!("message {id} was withdrawn")),
                    _ => {}
                }
            }
            Ok(match state {
                Some(MessageState::Answered) => format!("message {id} answered the question of {to}"),
                Some(MessageState::Delivered) => format!("message {id} delivered to {to}"),
                _ if person_takes(&list, &to).is_some() => format!(
                    "message {id} waits in {to}: {} (withdraw: haetty send --cancel {id})",
                    person_takes(&list, &to).unwrap_or_default()
                ),
                _ => format!(
                    "message {id} queued for {to}: delivered when its turn ends (withdraw: haetty send --cancel {id})"
                ),
            })
        }
    }
}

fn person_takes(list: &[SessionInfo], to: &str) -> Option<String> {
    let s = list.iter().find(|s| s.id == to && s.claude_session.is_empty())?;
    s.program_mark.filter(|m| msg::takes_messages(m.program)).map(|m| msg::the_person_takes(m.program))
}

#[derive(Debug, PartialEq)]
pub enum Route {
    Local(String),
    Remote { host: String, tab: String },
}

pub fn route_for(raw: &str, own: &str) -> Result<Route, String> {
    let a = msg::parse_address(raw)?;
    Ok(match a.host {
        Some(h) if h != own => Route::Remote { host: h, tab: a.tab },
        _ => Route::Local(a.tab),
    })
}

fn route(raw: &str) -> Result<Route, String> {
    if !raw.contains(':') {
        return Ok(Route::Local(raw.to_string()));
    }
    let (cfg, _) = crate::config::reread(&[]);
    route_for(raw, &cfg.machine_name())
}

pub const RELAY_WAIT: Duration = Duration::from_secs(crate::relay::HAND_OVER_WORST.as_secs() + 7);

fn await_relay(c: &Client, id: u64, host: &str) -> Result<WireMessage, String> {
    let end = Instant::now() + RELAY_WAIT;
    loop {
        let m = c.messages(None).map_err(|e| e.to_string())?.into_iter().find(|m| m.id == id);
        match m {
            Some(m) if m.state != MessageState::Queued => return Ok(m),
            None => return Err(format!("message {id} is gone")),
            Some(_) if Instant::now() >= end => {
                let _ = c.cancel_message(id);
                return Err(format!(
                    "{host}: not confirmed: no answer from the window that holds its link within {} s; withdrawn \
                     here, but a message the window had already begun to hand over may have arrived",
                    RELAY_WAIT.as_secs()
                ));
            }
            Some(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn note_of(m: &WireMessage) -> String {
    m.remote.as_ref().map(|r| r.note.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "withdrawn".into())
}

fn send_remote(
    c: &Client,
    from: Option<&str>,
    name: &str,
    host: &str,
    tab: &str,
    text: &str,
) -> Result<String, String> {
    let id = c.send_remote(from, name, tab, host, false, text).map_err(|e| e.to_string())??;
    let m = await_relay(c, id, host)?;
    match m.state {
        MessageState::Cancelled => Err(note_of(&m)),
        _ => Ok(format!(
            "message {id} accepted by {host} for {tab}; it may still be refused or withdrawn there before it is \
             delivered, and nothing here will say so"
        )),
    }
}

fn ask_remote(c: &Client, me: &str, name: &str, host: &str, tab: &str, question: &str) -> Result<u64, String> {
    let id = c.send_remote(Some(me), name, tab, host, true, question).map_err(|e| e.to_string())??;
    let m = await_relay(c, id, host)?;
    if m.state == MessageState::Cancelled {
        return Err(note_of(&m));
    }
    Ok(id)
}

pub fn policy_refusal(note: &str) -> bool {
    note.contains(" are off here") || note.contains(": not connected") || note.contains(": refused: ")
}

fn who(s: &Option<String>) -> String {
    s.clone().unwrap_or_else(|| "person".into())
}

type Row<'a> = (&'a WireMessage, Option<String>);

fn reason(c: &Client, m: &WireMessage, list: &[SessionInfo]) -> Option<String> {
    if m.state != MessageState::Queued || m.remote.as_ref().is_some_and(|r| r.out) {
        return None;
    }
    let to = list.iter().find(|s| Some(&s.id) == m.to.as_ref())?;
    let claude = match c.claude_state(&to.id) {
        Ok(i) => Some(i),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => None,
        Err(_) => return None,
    };
    Some(msg::waits(to, claude.as_ref()))
}

fn list_text(v: &[Row]) -> String {
    if v.is_empty() {
        return "no messages waiting".into();
    }
    v.iter()
        .map(|(m, why)| {
            let kind = if m.ask { "ask" } else { "message" };
            let state = if m.state == MessageState::Queued { "queued" } else { "asked" };
            let why = why.as_ref().map(|w| format!("\n  not delivered yet: {w}")).unwrap_or_default();
            format!("{} {kind} {state} {} → {}: {}{why}", m.id, who(&m.from), who(&m.to), msg::first_line(&m.text.0))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn list_json(v: &[Row]) -> String {
    let items: Vec<String> = v
        .iter()
        .map(|(m, why)| {
            let opt = |s: &Option<String>| s.as_deref().map_or("null".to_string(), json_str);
            format!(
                r#"{{"id":{},"kind":{},"state":{},"from":{},"from_name":{},"to":{},"first_line":{},"reason":{}}}"#,
                m.id,
                json_str(if m.ask { "ask" } else { "message" }),
                json_str(if m.state == MessageState::Queued { "queued" } else { "asked" }),
                opt(&m.from),
                json_str(&m.from_name),
                opt(&m.to),
                json_str(&msg::first_line(&m.text.0)),
                opt(why)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

pub fn ask(a: &Ask) -> (String, i32) {
    let fail = |e: String| (format!("haetty ask: {e}"), 1);
    let c = match connect("ask") {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let list = c.list_sessions().unwrap_or_default();
    let tasks = tasks::load_all(&tasks::dir());
    let Some(me) = own_session(&list) else { return fail("run it in a haetty tab".into()) };
    let from_env = a.to.is_none();
    let target = a.to.clone().or_else(|| std::env::var(COORDINATOR_ENV).ok().filter(|c| c.contains(':')));
    let (mut remote, to) = match target.as_deref().map(route) {
        Some(Ok(Route::Remote { host, tab })) => (Some((host, tab)), None),
        Some(Ok(Route::Local(tab))) => match resolve(&tab, &list, &tasks) {
            Ok(s) => (None, Some(s)),
            Err(e) => return fail(e),
        },
        Some(Err(e)) => return fail(e),
        None => (
            None,
            std::env::var(COORDINATOR_ENV)
                .ok()
                .filter(|c| list.iter().any(|s| s.id == *c && s.state == SessionState::Running)),
        ),
    };
    let name = name_of(&me, &list, &tasks);
    let mut sent = None;
    if let Some((host, tab)) = &remote {
        match ask_remote(&c, &me, &name, host, tab, &a.question) {
            Ok(id) => sent = Some(id),
            Err(e) if msg::is_link_dropped(&e) => return (format!("haetty ask: {e}"), 124),
            Err(e) if from_env && policy_refusal(&e) => {
                eprintln!("haetty ask: {e}; asking the person here instead");
                remote = None;
            }
            Err(e) => return fail(e),
        }
    }
    let id = match sent {
        Some(id) => id,
        None => {
            let put = |to: Option<&str>| c.send_message(Some(&me), &name, to, true, &a.question);
            let first = match put(to.as_deref()) {
                Ok(Err(e)) if from_env && msg::NoClaude::is_refusal(&e) => {
                    eprintln!("haetty ask: {e}; asking the person here instead");
                    put(None)
                }
                r => r,
            };
            match first {
                Ok(Ok(id)) => {
                    if let Some(why) = to.as_deref().and_then(|t| person_takes(&list, t)) {
                        eprintln!("haetty ask: {why}; waiting up to {} s", a.timeout);
                    }
                    id
                }
                Ok(Err(e)) => return fail(e),
                Err(e) => return fail(e.to_string()),
            }
        }
    };
    let end = Instant::now() + Duration::from_secs(a.timeout);
    loop {
        let mine = c.messages(Some(&me)).unwrap_or_default();
        match mine.iter().find(|m| m.id == id) {
            Some(m) if m.state == MessageState::Answered => {
                return (m.answer.as_ref().map(|t| t.0.clone()).unwrap_or_default(), 0);
            }
            Some(m) if m.state == MessageState::Cancelled => {
                let note = note_of(m);
                let code = if msg::is_link_dropped(&note) { 124 } else { 1 };
                let text = if remote.is_some() { note } else { "the question was withdrawn".into() };
                return (format!("haetty ask: {text}"), code);
            }
            None if c.is_lost() => return fail("the daemon is gone".into()),
            _ => {}
        }
        if Instant::now() >= end {
            let _ = c.cancel_message(id);
            return (format!("haetty ask: no answer within {} s (question {id} withdrawn)", a.timeout), 124);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

pub fn handoff(h: &Handoff) -> (String, i32) {
    match handoff_inner(h) {
        Ok(s) => (s, 0),
        Err(e) => (format!("haetty handoff: {e}"), 1),
    }
}

pub(crate) fn where_word(w: Where) -> &'static str {
    match w {
        Where::NewTab => "new-tab",
        Where::NewWindow => "new-window",
        Where::Worktree => "worktree",
    }
}

fn command_word(path: &str) -> String {
    let p = if cfg!(windows) { path.replace('\\', "/") } else { path.to_string() };
    if !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || "/:._-+".contains(c)) {
        p
    } else {
        format!("\"{p}\"")
    }
}

fn handoff_inner(h: &Handoff) -> Result<String, String> {
    if let (true, Some(pool)) = (h.dry_run, h.host.as_deref().and_then(crate::dispatch::pool)) {
        let (out, code) = crate::hostrun::handoff_dry_run(h, pool.as_deref());
        return if code == 0 { Ok(out) } else { Err(out) };
    }
    if let (Some(host), Some(summary)) = (&h.host, &h.summary) {
        let text = read_text(summary)?;
        if text.trim().is_empty() {
            return Err(format!("{summary} is empty"));
        }
        let (out, code) = crate::hostrun::handoff(h, host, &text);
        return if code == 0 { Ok(out) } else { Err(out) };
    }
    let c = connect("handoff")?;
    let list = c.list_sessions().map_err(|e| e.to_string())?;
    let me = own_session(&list);
    let dir = haetty_proto::paths::state_dir().join("handoffs");
    let Some(summary) = &h.summary else {
        let me = me.ok_or("run it in a haetty tab")?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{me}-{}.md", now_ms()));
        let mut flags = if h.model.is_empty() { String::new() } else { format!(" --model {}", h.model) };
        if let Some(host) = &h.host {
            flags.push_str(&format!(" --host {host}"));
        }
        if let Some(repo) = &h.repo {
            flags.push_str(&format!(" --repo {}", command_word(repo)));
        }
        let text = msg::handoff_request(&command_word(&path.to_string_lossy()), where_word(h.to), &flags);
        let id = c.send_message(Some(&me), "", Some(&me), false, &text).map_err(|e| e.to_string())??;
        return Ok(format!(
            "message {id}: this session writes the hand-over summary to {} when its turn ends, then starts the new session",
            path.display()
        ));
    };
    if me.is_none() && summary != "-" {
        return Err("run it in a haetty tab".into());
    }
    let text = read_text(summary)?;
    if text.trim().is_empty() {
        return Err(format!("{summary} is empty"));
    }
    let tasks_dir = tasks::dir();
    let folder = match (&h.repo, me.as_ref().and_then(|m| list.iter().find(|s| &s.id == m))) {
        (Some(r), _) => r.clone(),
        (None, mine) => {
            let f = mine.map(|s| crate::app::osc7_path(&s.cwd)).unwrap_or_default();
            if f.is_empty() {
                std::env::current_dir().map_err(|e| e.to_string())?.to_string_lossy().into_owned()
            } else {
                f
            }
        }
    };
    let first = msg::first_line(text.trim_start().trim_start_matches(['#', ' ']));
    let title = format!("handoff: {first}");
    let parent = me.clone().unwrap_or_default();
    if h.to == Where::Worktree {
        let n = crate::coord::NewTask {
            draft: tasks::Draft { title, description: text, model: h.model.clone(), ..Default::default() },
            repo: Some(folder),
            parent: me.clone(),
            ..Default::default()
        };
        let (t, sid, _) = crate::coord::make(&n)?;
        return Ok(format!(
            "{} on {} in {}: session {sid}, detached (open it from the sidebar's Workers); wait: haetty wait worker {}",
            t.id, t.branch, t.worktree, t.id
        ));
    }
    if h.to == Where::NewWindow && me.is_none() {
        return Err("--to new-window needs a haetty tab here".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let id = tasks::next_id(&tasks_dir);
    let file = dir.join(format!("{id}.md"));
    std::fs::write(&file, &text).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut t = Task {
        id: id.clone(),
        title,
        description: text.clone(),
        model: h.model.clone(),
        repo: folder.clone(),
        briefing: file.to_string_lossy().into_owned(),
        created_ms: now_ms(),
        parent: parent.clone(),
        ..Default::default()
    };
    let (cfg, _) = crate::config::reread(&[]);
    let words: Vec<String> = cfg.worker_words();
    let (program, base_args) = words.split_first().ok_or("worker-command is empty")?;
    if let Some(note) = crate::config::worker_words_note(&words) {
        eprintln!("haetty: {note}");
    }
    let mut args = tasks::worker_args(base_args, &t);
    args.push(msg::handoff_prompt(&id, &parent, &file.to_string_lossy(), &text));
    let coordinator = h.coordinator.clone().or_else(|| me.clone());
    let (spec, observe) = crate::coord::spec(&cfg, program, args, &folder, coordinator.as_deref());
    let sid = c.create(spec).map_err(|e| format!("the new session did not start: {e}"))?;
    if observe {
        let _ = c.set_observable(&sid, true);
    }
    t.session = sid.clone();
    tasks::save(&tasks_dir, &t).map_err(|e| e.to_string())?;
    log::info!("handoff: task {id}, session {sid}, parent {parent}");
    let shown = if h.to == Where::NewWindow {
        crate::coord::open_window(&sid).map(|_| "in a new window".to_string())?
    } else {
        "detached (open it from the sidebar's Workers or \"Attach detached sessions\")".to_string()
    };
    Ok(format!("{id}: session {sid} {shown}; summary {}; its report: haetty wait worker {id}", file.display()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_address_with_another_machine_is_routed_and_this_machine_s_own_name_is_local() {
        assert_eq!(route_for("t3", "kramers"), Ok(Route::Local("t3".into())));
        assert_eq!(route_for("kramers:t3", "kramers"), Ok(Route::Local("t3".into())));
        assert_eq!(route_for("pauli:t3", "kramers"), Ok(Route::Remote { host: "pauli".into(), tab: "t3".into() }));
        assert!(route_for("pauli:", "kramers").is_err());
        assert!(route_for("-pauli:t3", "kramers").is_err());
        assert_eq!(
            parse_send(&v(&["pauli:t3", "hello"])),
            Ok(Send::Text { to: "pauli:t3".into(), text: Some("hello".into()), file: None, wait: None })
        );
        assert_eq!(parse_ask(&v(&["--to", "pauli:t3", "q?"])).map(|a| a.to), Ok(Some("pauli:t3".to_string())));
        assert_eq!(
            parse_handoff(&v(&["--host", "p", "--coordinator", "kramers:s5"])).map(|h| h.coordinator),
            Ok(Some("kramers:s5".to_string()))
        );
        assert!(
            parse_handoff(&v(&["--coordinator", "s5"])).is_err(),
            "a coordinator on another machine names its host"
        );
    }

    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn arguments() {
        assert_eq!(
            parse_send(&v(&["t3", "go on"])),
            Ok(Send::Text { to: "t3".into(), text: Some("go on".into()), file: None, wait: None })
        );
        assert_eq!(
            parse_send(&v(&["s1", "--file", "a.md"])),
            Ok(Send::Text { to: "s1".into(), text: None, file: Some("a.md".into()), wait: None })
        );
        assert_eq!(
            parse_send(&v(&["t3", "go on", "--wait"])),
            Ok(Send::Text { to: "t3".into(), text: Some("go on".into()), file: None, wait: Some(ASK_TIMEOUT) })
        );
        assert_eq!(
            parse_send(&v(&["--wait", "--timeout", "30", "s1", "--file", "a.md"])),
            Ok(Send::Text { to: "s1".into(), text: None, file: Some("a.md".into()), wait: Some(30) })
        );
        assert!(parse_send(&v(&["--list", "--wait"])).is_err());
        assert_eq!(parse_send(&v(&["--cancel", "4"])), Ok(Send::Cancel(4)));
        assert_eq!(parse_send(&v(&["--show", "4"])), Ok(Send::Show(4)));
        assert!(parse_send(&v(&["--show"])).is_err());
        assert!(parse_send(&v(&["--show", "x"])).is_err());
        assert_eq!(parse_send(&v(&["--json", "--list"])), Ok(Send::List { json: true }));
        assert!(parse_send(&v(&["--cancel", "x"])).is_err());
        assert!(parse_send(&v(&["t3"])).is_err());
        assert_eq!(
            parse_ask(&v(&["--timeout", "5", "Which?"])),
            Ok(Ask { question: "Which?".into(), to: None, timeout: 5 })
        );
        assert!(parse_ask(&v(&["--to", "t1"])).is_err(), "a question is needed");
        assert_eq!(
            parse_handoff(&v(&["--to", "worktree", "--model", "haiku"])),
            Ok(Handoff {
                to: Where::Worktree,
                model: "haiku".into(),
                summary: None,
                host: None,
                repo: None,
                coordinator: None,
                dry_run: false
            })
        );
        assert!(parse_handoff(&v(&["--to", "elsewhere"])).is_err());
        assert!(parse_handoff(&v(&["--model", "-x"])).is_err());
    }

    #[test]
    fn a_hand_over_to_a_new_window_on_the_command_line() {
        assert_eq!(
            parse_handoff(&v(&["--to", "new-window"])),
            Ok(Handoff {
                to: Where::NewWindow,
                model: String::new(),
                summary: None,
                host: None,
                repo: None,
                coordinator: None,
                dry_run: false
            })
        );
        let file = r"C:\Users\someone\새 폴더 a\요약.md";
        assert_eq!(
            parse_handoff(&v(&["--summary", file, "--model", "haiku", "--to", "new-window"])),
            Ok(Handoff {
                to: Where::NewWindow,
                model: "haiku".into(),
                summary: Some(file.into()),
                host: None,
                repo: None,
                coordinator: None,
                dry_run: false
            })
        );
        assert_eq!(where_word(Where::NewWindow), "new-window");
        for bad in [
            &["--to"][..],
            &["--to", "new-window", "--summary"],
            &["--to", "New-Window"],
            &["--to", "new-window", "extra"],
            &["new-window"],
            &["--to=new-window"],
        ] {
            assert_eq!(parse_handoff(&v(bad)), Err(HANDOFF_USAGE.to_string()), "{bad:?}");
        }
    }

    #[test]
    fn a_hand_over_may_name_a_pool_of_hosts_and_a_dry_run_needs_one() {
        let h = parse_handoff(&v(&["--host", "any:pauli,dirac", "--dry-run", "--to", "worktree"])).unwrap();
        assert_eq!((h.host.as_deref(), h.dry_run, h.to), (Some("any:pauli,dirac"), true, Where::Worktree));
        assert!(parse_handoff(&v(&["--host", "pauli"])).is_ok());
        let auto = parse_handoff(&v(&["--host", "auto", "--dry-run"])).unwrap();
        assert_eq!(auto.host.as_deref(), Some("auto"));
        for bad in [
            &["--dry-run"][..],
            &["--host", "pauli", "--dry-run"],
            &["--host", "any:", "--dry-run"],
            &["--host", "any"],
        ] {
            assert_eq!(parse_handoff(&v(bad)), Err(HANDOFF_USAGE.to_string()), "{bad:?}");
        }
    }

    #[test]
    fn the_summary_path_survives_the_shell_that_runs_the_request() {
        assert_eq!(
            command_word("/home/a/.local/state/haetty/handoffs/s1-17.md"),
            "/home/a/.local/state/haetty/handoffs/s1-17.md"
        );
        assert_eq!(command_word("/home/a b/handoffs/s1-17.md"), "\"/home/a b/handoffs/s1-17.md\"");
        let windows = command_word(r"C:\Users\a\AppData\Local\haetty\handoffs\s1-17.md");
        let spaced = command_word(r"C:\Users\새 이름\AppData\Local\haetty\handoffs\s1-17.md");
        if cfg!(windows) {
            assert_eq!(windows, "C:/Users/a/AppData/Local/haetty/handoffs/s1-17.md");
            assert_eq!(spaced, "\"C:/Users/새 이름/AppData/Local/haetty/handoffs/s1-17.md\"");
        } else {
            assert_eq!(windows, r#""C:\Users\a\AppData\Local\haetty\handoffs\s1-17.md""#);
        }
        let request = msg::handoff_request(&spaced, where_word(Where::NewWindow), " --model haiku");
        assert!(
            request.ends_with(&format!("\nhaetty handoff --summary {spaced} --to new-window --model haiku")),
            "{request}"
        );
    }

    #[test]
    fn a_task_id_names_its_running_worker() {
        let s = |id: &str, cwd: &str, running: bool| SessionInfo {
            id: id.into(),
            program: "claude".into(),
            title: String::new(),
            cwd: cwd.into(),
            state: if running { SessionState::Running } else { SessionState::Exited { code: Some(0) } },
            created_ms: 1,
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
            observable: false,
            scrollback: 0,
            messages: Default::default(),
            pty: String::new(),
            program_mark: None,
        };
        let list = vec![s("a", "/r/t1", true), s("b", "/x", true), s("c", "/r/t2", false)];
        let tasks = vec![
            Task { id: "t1".into(), worktree: "/r/t1".into(), ..Default::default() },
            Task { id: "t2".into(), worktree: "/r/t2".into(), ..Default::default() },
            Task { id: "t3".into(), session: "b".into(), ..Default::default() },
        ];
        assert_eq!(resolve("b", &list, &tasks), Ok("b".into()));
        assert_eq!(resolve("t1", &list, &tasks), Ok("a".into()));
        assert_eq!(resolve("t3", &list, &tasks), Ok("b".into()), "a hand-over's own session");
        assert!(resolve("t2", &list, &tasks).is_err(), "its worker has exited");
        assert!(resolve("t9", &list, &tasks).is_err());
        assert_eq!(name_of("a", &list, &tasks), "t1");
        assert_eq!(name_of("b", &list, &tasks), "t3");
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_the_machine_name_by_default_is_the_computer_name_in_lower_case() {
        let raw = std::env::var("COMPUTERNAME").expect("Windows sets COMPUTERNAME");
        let short = raw.split('.').next().unwrap_or("").trim().to_lowercase();
        let want = if haetty_cc::msg::valid_name(&short) { short } else { "this-machine".to_string() };
        let name = crate::config::system_name();
        assert_eq!(name, want);
        assert_eq!(crate::config::Config::default().machine_name(), want, "without machine-name in the file");
        assert_eq!(route_for("t1", &name), route_for(&format!("{want}:t1"), &name), "its own name is this machine");
    }
}
