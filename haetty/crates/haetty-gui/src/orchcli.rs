use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use haetty_orch::cell::{Cell, EVENTS};
use haetty_orch::decide::{self, Decision};
use haetty_orch::model::{
    Accept, Actor, Base, Brake, Grade, Host, Item, ItemId, Limits, Ms, Need, Op, Spec, StartMode, State, Status,
    STOP_REASON,
};
use haetty_orch::{queue, slots};
use haetty_proto::paths::Endpoint;
use haetty_proto::{Client, ConnectError, Role, SessionInfo, SessionState};

use crate::briefview;
use crate::cli::json_str;
use crate::tasks::{self, Task};

pub const USAGE_LINE: &str = "haetty orch add --title TEXT [--brief FILE] [--repo DIR] [--base BRANCH|@qN] \
     [--after qN,qN] [--needs NAME[:N]]... [--priority N] [--accept auto|review] [--held] [--json] | list [--json] \
     | show qN [--json] | edit qN [the flags of add] | cancel qN | skip qN | approve qN --seen V | accept qN \
     | requeue qN | pause [qN] [--reason TEXT] | resume [qN] | stop [--close] | decisions [--json] | status [--json] \
     | run [--once] | wait qN|any [--until WORDS] [--timeout S] | log [--follow] \
     | slot run NAME[:N] [--timeout S] -- COMMAND [ARGS...]";

pub const NOT_LOCAL: &str = "only local items in this stage";
pub const CLOSE_IS_PERSONS: &str = "orch stop --close is the person's";
pub const OFF: &str = "orch is off (config: orch = on)";
pub const WAIT_DEFAULT_S: u64 = 110;
pub const MAX_BRIEF: u64 = 64 << 10;
pub const ITEM_ENV: &str = "HAETTY_ORCH_ITEM";
pub const PAUSE_REASON: &str = "paused";
pub const BRIEF_RULE: &str = "--- brief ---";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fields {
    pub title: Option<String>,
    pub brief: Option<String>,
    pub repo: Option<String>,
    pub base: Option<Base>,
    pub after: Option<Vec<ItemId>>,
    pub needs: Option<Vec<Need>>,
    pub priority: Option<i32>,
    pub accept: Option<Accept>,
    pub start: Option<StartMode>,
    pub host: Option<Host>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cmd {
    Add { fields: Fields, json: bool },
    List { json: bool },
    Show { id: ItemId, json: bool },
    Edit { id: ItemId, fields: Fields, json: bool },
    Cancel(ItemId),
    Skip(ItemId),
    Approve { id: ItemId, seen: u64 },
    Accept(ItemId),
    Requeue(ItemId),
    Pause { id: Option<ItemId>, reason: Option<String> },
    Resume(Option<ItemId>),
    Stop { close: bool },
    Decisions { json: bool },
    Status { json: bool },
    Run { once: bool },
    Wait { target: Option<ItemId>, until: Vec<Status>, timeout_s: u64 },
    Log { follow: bool },
    Slot { resource: String, units: u32, timeout_s: Option<u64>, argv: Vec<String> },
}

pub fn usage() -> String {
    format!("usage: {USAGE_LINE}")
}

fn bad(problem: &str) -> String {
    format!("haetty orch: {problem}\n{}", usage())
}

fn help() -> String {
    crate::help::sub_help("orch").unwrap_or_else(usage)
}

fn item_arg(s: &str) -> Result<ItemId, String> {
    ItemId::parse(s).ok_or_else(|| bad(&format!("{s:?} is not an item (q1, q2, ...)")))
}

fn item_list(s: &str) -> Result<Vec<ItemId>, String> {
    s.split(',').map(str::trim).filter(|p| !p.is_empty()).map(item_arg).collect()
}

pub fn parse_need(s: &str) -> Result<Need, String> {
    let (name, units) = match s.split_once(':') {
        Some((n, u)) => {
            (n, u.parse::<u32>().ok().filter(|u| *u > 0).ok_or_else(|| bad(&format!("{s}: N is 1 or more")))?)
        }
        None => (s, 1),
    };
    queue::check_name("resource", name).map_err(|e| bad(&e))?;
    Ok(Need { resource: name.to_string(), units })
}

fn seconds(v: Option<&String>, flag: &str) -> Result<u64, String> {
    v.and_then(|v| v.parse().ok()).ok_or_else(|| bad(&format!("{flag} needs whole seconds")))
}

fn one_line(flag: &str, text: &str) -> Result<String, String> {
    if text.chars().any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')) {
        return Err(bad(&format!("{flag} must be one line without control characters")));
    }
    Ok(text.to_string())
}

pub fn parse_fields(args: &[String], edit: bool) -> Result<(Fields, bool), String> {
    let mut f = Fields::default();
    let mut json = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--held" => f.start = Some(StartMode::Held),
            "--run" if edit => f.start = Some(StartMode::Run),
            flag @ ("--title" | "--brief" | "--repo" | "--base" | "--after" | "--needs" | "--priority" | "--accept"
            | "--host") => {
                let v = it.next().ok_or_else(|| bad(&format!("{flag} needs a value")))?;
                match flag {
                    "--title" if !v.trim().is_empty() => f.title = Some(one_line(flag, v)?),
                    "--title" => return Err(bad("--title must not be empty")),
                    "--brief" if !v.is_empty() => f.brief = Some(v.clone()),
                    "--brief" => return Err(bad("--brief needs a file")),
                    "--repo" if !v.is_empty() => f.repo = Some(v.clone()),
                    "--repo" => return Err(bad("--repo needs a folder")),
                    "--base" => {
                        f.base = Some(Base::parse(v).ok_or_else(|| bad(&format!("--base {v:?}: BRANCH or @qN")))?)
                    }
                    "--after" => f.after = Some(item_list(v)?),
                    "--needs" if edit && v == "none" => f.needs = Some(Vec::new()),
                    "--needs" => f.needs.get_or_insert_with(Vec::new).push(parse_need(v)?),
                    "--priority" => {
                        f.priority = Some(v.parse().map_err(|_| bad(&format!("--priority {v:?}: a whole number")))?)
                    }
                    "--accept" => {
                        f.accept =
                            Some(Accept::parse(v).ok_or_else(|| bad(&format!("--accept {v:?}: auto or review")))?)
                    }
                    _ => f.host = Some(Host::parse(v).ok_or_else(|| bad("--host needs a host"))?),
                }
            }
            other => return Err(bad(&format!("unknown option {other:?}"))),
        }
    }
    Ok((f, json))
}

fn only_json(action: &str, rest: &[String]) -> Result<bool, String> {
    match rest {
        [] => Ok(false),
        [j] if j == "--json" => Ok(true),
        _ => Err(bad(&format!("{action} takes only --json"))),
    }
}

fn one_item(action: &str, rest: &[String]) -> Result<ItemId, String> {
    match rest {
        [id] => item_arg(id),
        _ => Err(bad(&format!("{action} takes one item (qN)"))),
    }
}

pub fn parse(args: &[String]) -> Result<Cmd, String> {
    let before_dashes = args.iter().take_while(|a| *a != "--");
    if before_dashes.clone().any(|a| a == "--help" || a == "-h") {
        return Err(help());
    }
    let Some((action, rest)) = args.split_first() else { return Err(usage()) };
    match action.as_str() {
        "add" => {
            let (fields, json) = parse_fields(rest, false)?;
            if fields.title.is_none() {
                return Err(bad("add needs --title"));
            }
            Ok(Cmd::Add { fields, json })
        }
        "edit" => {
            let (id, flags) = rest.split_first().ok_or_else(|| bad("edit needs an item (qN)"))?;
            let id = item_arg(id)?;
            let (fields, json) = parse_fields(flags, true)?;
            if fields == Fields::default() {
                return Err(bad("edit needs at least one flag to change"));
            }
            Ok(Cmd::Edit { id, fields, json })
        }
        "list" => only_json("list", rest).map(|json| Cmd::List { json }),
        "decisions" => only_json("decisions", rest).map(|json| Cmd::Decisions { json }),
        "status" => only_json("status", rest).map(|json| Cmd::Status { json }),
        "show" => match rest {
            [id] => Ok(Cmd::Show { id: item_arg(id)?, json: false }),
            [id, j] | [j, id] if j == "--json" => Ok(Cmd::Show { id: item_arg(id)?, json: true }),
            _ => Err(bad("show takes one item (qN) and --json")),
        },
        "cancel" => one_item("cancel", rest).map(Cmd::Cancel),
        "skip" => one_item("skip", rest).map(Cmd::Skip),
        "approve" => parse_approve(rest),
        "accept" => one_item("accept", rest).map(Cmd::Accept),
        "requeue" => one_item("requeue", rest).map(Cmd::Requeue),
        "pause" => {
            let (mut id, mut reason) = (None, None);
            let mut it = rest.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--reason" if reason.is_none() => {
                        let r =
                            it.next().filter(|r| !r.trim().is_empty()).ok_or_else(|| bad("--reason needs a text"))?;
                        if r.trim() == STOP_REASON {
                            return Err(bad("the reason \"stop\" is haetty orch stop's"));
                        }
                        reason = Some(one_line("--reason", r.trim())?);
                    }
                    a if id.is_none() && !a.starts_with('-') => id = Some(item_arg(a)?),
                    _ => return Err(bad("pause takes [qN] [--reason TEXT]")),
                }
            }
            Ok(Cmd::Pause { id, reason })
        }
        "resume" => match rest {
            [] => Ok(Cmd::Resume(None)),
            [id] => item_arg(id).map(|id| Cmd::Resume(Some(id))),
            _ => Err(bad("resume takes [qN]")),
        },
        "stop" => match rest {
            [] => Ok(Cmd::Stop { close: false }),
            [c] if c == "--close" => Ok(Cmd::Stop { close: true }),
            _ => Err(bad("stop takes only --close")),
        },
        "run" => match rest {
            [] => Ok(Cmd::Run { once: false }),
            [o] if o == "--once" => Ok(Cmd::Run { once: true }),
            _ => Err(bad("run takes only --once")),
        },
        "log" => match rest {
            [] => Ok(Cmd::Log { follow: false }),
            [f] if f == "--follow" || f == "-f" => Ok(Cmd::Log { follow: true }),
            _ => Err(bad("log takes only --follow")),
        },
        "wait" => parse_wait(rest),
        "slot" => parse_slot(rest),
        other => Err(bad(&format!("unknown action {other:?}"))),
    }
}

pub const SEEN_MISSING: &str = "approve needs --seen V, the version haetty orch show qN prints";

fn parse_approve(rest: &[String]) -> Result<Cmd, String> {
    let (id, v) = match rest {
        [id, flag, v] | [flag, v, id] if flag == "--seen" => (id, v),
        [id] if !id.starts_with('-') => return Err(bad(SEEN_MISSING)),
        _ => return Err(bad("approve takes one item (qN) and --seen V")),
    };
    let id = item_arg(id)?;
    let seen = v
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| bad(&format!("--seen {v:?}: the version, a whole number from 1, that show prints")))?;
    Ok(Cmd::Approve { id, seen })
}

fn parse_wait(rest: &[String]) -> Result<Cmd, String> {
    let (target, flags) = match rest.split_first() {
        Some((a, flags)) if a == "any" => (None, flags),
        Some((a, flags)) if !a.starts_with('-') => (Some(item_arg(a)?), flags),
        _ => return Err(bad("wait needs qN or any")),
    };
    let (mut until, mut timeout_s) = (None, None);
    let mut it = flags.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--until" if until.is_none() => {
                let words = it.next().ok_or_else(|| bad("--until needs status words"))?;
                let parsed: Result<Vec<Status>, String> = words
                    .split(',')
                    .map(str::trim)
                    .map(|w| Status::parse(w).ok_or_else(|| bad(&format!("--until: {w:?} is not a status word"))))
                    .collect();
                until = Some(parsed?);
            }
            "--timeout" if timeout_s.is_none() => timeout_s = Some(seconds(it.next(), "--timeout")?),
            _ => return Err(bad("wait takes qN|any [--until WORDS] [--timeout S]")),
        }
    }
    Ok(Cmd::Wait { target, until: until.unwrap_or_default(), timeout_s: timeout_s.unwrap_or(WAIT_DEFAULT_S) })
}

fn parse_slot(rest: &[String]) -> Result<Cmd, String> {
    let Some((_, rest)) = rest.split_first().filter(|(r, _)| *r == "run") else {
        return Err(bad("slot run NAME[:N] [--timeout S] -- COMMAND [ARGS...]"));
    };
    let dashes = rest.iter().position(|a| a == "--").ok_or_else(|| bad("slot run needs -- before the command"))?;
    let (head, argv) = (&rest[..dashes], &rest[dashes + 1..]);
    if argv.is_empty() {
        return Err(bad("slot run needs a command after --"));
    }
    let (need, flags) = head.split_first().ok_or_else(|| bad("slot run needs NAME[:N]"))?;
    if need.starts_with('-') {
        return Err(bad("slot run needs NAME[:N] first"));
    }
    let need = parse_need(need)?;
    let timeout_s = match flags {
        [] => None,
        [t, v] if t == "--timeout" => Some(seconds(Some(v), "--timeout")?),
        _ => return Err(bad("slot run takes NAME[:N] [--timeout S]")),
    };
    Ok(Cmd::Slot { resource: need.resource, units: need.units, timeout_s, argv: argv.to_vec() })
}

pub fn sanitize_name(raw: &str) -> String {
    let mut s: String =
        raw.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '-' }).collect();
    s.truncate(queue::NAME_MAX);
    s
}

pub fn actor_from(claudecode: Option<&str>, session: Option<&str>) -> Actor {
    if !claudecode.is_some_and(|v| !v.is_empty()) {
        return Actor::person();
    }
    let name = match session.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sid) => sanitize_name(&format!("llm-{sid}")),
        None => "llm".to_string(),
    };
    Actor::Client { grade: Grade::Plan, name }
}

pub fn actor() -> Actor {
    let cc = std::env::var("CLAUDECODE").ok();
    let sid = std::env::var(haetty_proto::product::SESSION_ENV).ok();
    actor_from(cc.as_deref(), sid.as_deref())
}

pub fn store_dir() -> PathBuf {
    haetty_proto::paths::state_dir().join("orch")
}

pub fn now_ms() -> Ms {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

pub fn pid_alive(pid: u32) -> bool {
    !matches!(crate::wait::pid_ended(pid), Ok(true))
}

pub fn runner_pid(dir: &Path) -> Option<Option<u32>> {
    Cell::open(dir).ok()?.runner()
}

pub struct Ctx<'a> {
    pub dir: PathBuf,
    pub actor: Actor,
    pub limits: Limits,
    pub on: bool,
    pub cwd: Option<PathBuf>,
    pub tasks_dir: PathBuf,
    pub sessions: &'a dyn Fn() -> Result<Vec<SessionInfo>, String>,
    pub close: &'a dyn Fn(&[String]) -> Result<(), String>,
}

fn live_sessions() -> Result<Vec<SessionInfo>, String> {
    crate::coord::sessions("orch")
}

fn close_sessions(ids: &[String]) -> Result<(), String> {
    let ep = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    let client = match Client::connect(&ep, Role::Control, "orch") {
        Ok(c) => c,
        Err(ConnectError::NotRunning) => return Err("no haetty daemon runs".to_string()),
        Err(e) => return Err(e.to_string()),
    };
    for id in ids {
        client.close(id).map_err(|e| format!("{id}: {e}"))?;
    }
    client.sync(Duration::from_secs(5));
    client.disconnect();
    Ok(())
}

pub fn run(cmd: &Cmd) -> (String, i32) {
    let (cfg, _) = crate::config::reread(&[]);
    let ctx = Ctx {
        dir: store_dir(),
        actor: actor(),
        limits: crate::config::limits_from_config(&cfg),
        on: cfg.orch.on,
        cwd: std::env::current_dir().ok(),
        tasks_dir: tasks::dir(),
        sessions: &live_sessions,
        close: &close_sessions,
    };
    match cmd {
        Cmd::Log { follow: true } => follow_log(&ctx.dir.join(EVENTS)),
        Cmd::Slot { resource, units, timeout_s, argv } => slot_run(&ctx, resource, *units, *timeout_s, argv),
        _ => exec(&ctx, cmd),
    }
}

fn refused(e: &str) -> (String, i32) {
    (format!("haetty orch: {e}"), 1)
}

fn open(ctx: &Ctx) -> Result<Cell, String> {
    Cell::open(&ctx.dir)
}

fn read(ctx: &Ctx) -> Result<State, String> {
    let snap = open(ctx)?.read(now_ms())?;
    for note in &snap.notes {
        eprintln!("haetty orch: {note}");
    }
    Ok(snap.state)
}

fn write(ctx: &Ctx, make: impl FnOnce(&State, Ms) -> Result<Vec<Op>, String>) -> Result<State, String> {
    let now = now_ms();
    open(ctx)?.write(&ctx.actor, now, |s| make(s, now))
}

pub fn exec(ctx: &Ctx, cmd: &Cmd) -> (String, i32) {
    let r = match cmd {
        Cmd::Add { fields, json } => add(ctx, fields, *json),
        Cmd::Edit { id, fields, json } => edit(ctx, *id, fields, *json),
        Cmd::List { json } => read(ctx).map(|s| if *json { list_json(&s) } else { list_text(&s, briefview::width()) }),
        Cmd::Show { id, json } => read(ctx).and_then(|s| {
            let item = s.item(*id).ok_or_else(|| format!("{id}: no such item"))?;
            Ok(if *json { item_json(item) } else { show_text(item, briefview::width()) })
        }),
        Cmd::Cancel(id) => simple(ctx, *id, "cancelled", |at_ms| Op::Cancel { id: *id, at_ms }),
        Cmd::Skip(id) => simple(ctx, *id, "skipped", |at_ms| Op::Skip { id: *id, at_ms }),
        Cmd::Approve { id, seen } => approve(ctx, *id, *seen),
        Cmd::Accept(id) => simple(ctx, *id, "accepted", |at_ms| Op::Accept { id: *id, at_ms }),
        Cmd::Requeue(id) => {
            let max_attempts = ctx.limits.max_attempts;
            simple(ctx, *id, "requeued", |at_ms| Op::Requeue { id: *id, max_attempts, at_ms })
        }
        Cmd::Pause { id: Some(id), .. } => {
            let grade = grade(ctx);
            simple(ctx, *id, "held", |at_ms| Op::Hold { id: *id, grade, at_ms })
                .map(|t| format!("{t} (it does not start until haetty orch resume {id})"))
        }
        Cmd::Resume(Some(id)) => {
            let grade = grade(ctx);
            simple(ctx, *id, "released", |at_ms| Op::Unhold { id: *id, grade, at_ms })
        }
        Cmd::Pause { id: None, reason } => pause(ctx, reason.as_deref().unwrap_or(PAUSE_REASON)),
        Cmd::Resume(None) => {
            let grade = grade(ctx);
            write(ctx, |_, at_ms| Ok(vec![Op::Resume { grade, at_ms }])).map(|_| "resumed the queue".to_string())
        }
        Cmd::Stop { close } => return stop(ctx, *close),
        Cmd::Decisions { json } => read(ctx).map(|s| {
            let list = decide::list(&s, &ctx.limits, now_ms());
            if *json {
                decisions_json(&list)
            } else {
                decisions_text(&list, briefview::width())
            }
        }),
        Cmd::Status { json } => read(ctx).map(|s| {
            let pid = runner_pid(&ctx.dir);
            if *json {
                status_json(&s, &ctx.limits, ctx.on, pid)
            } else {
                status_text(&s, &ctx.limits, ctx.on, pid)
            }
        }),
        Cmd::Run { once } if ctx.on => return crate::orchrun::run(*once),
        Cmd::Run { .. } => return (OFF.to_string(), 2),
        Cmd::Wait { target, until, timeout_s } => return wait(ctx, *target, until, Duration::from_secs(*timeout_s)),
        Cmd::Log { .. } => Ok(std::fs::read_to_string(ctx.dir.join(EVENTS)).unwrap_or_default().trim_end().to_string()),
        Cmd::Slot { resource, units, timeout_s, argv } => {
            return slot_run(ctx, resource, *units, *timeout_s, argv);
        }
    };
    match r {
        Ok(text) => (text, 0),
        Err(e) => refused(&e),
    }
}

fn grade(ctx: &Ctx) -> Grade {
    ctx.actor.grade().unwrap_or(Grade::Observe)
}

fn simple(ctx: &Ctx, id: ItemId, verb: &str, op: impl FnOnce(Ms) -> Op) -> Result<String, String> {
    let s = write(ctx, |_, at_ms| Ok(vec![op(at_ms)]))?;
    Ok(briefview::value(&format!("{verb} {id}: {}", state_word(&s, id)), 0, briefview::width()))
}

fn approve(ctx: &Ctx, id: ItemId, seen: u64) -> Result<String, String> {
    let s = write(ctx, |_, at_ms| Ok(vec![Op::Approve { id, seen: Some(seen), at_ms }]))?;
    let item = s.item(id).ok_or_else(|| format!("{id}: no such item"))?;
    let width = briefview::width();
    let first = briefview::value(&format!("approved {id}: {}", state_word(&s, id)), 0, width);
    Ok(format!("{first}\n{}", approved_text(item, width)))
}

fn brief_block(brief: &str, width: Option<usize>) -> String {
    let lines = briefview::marked(brief.trim_end(), width.unwrap_or(briefview::UNKNOWN));
    format!("\n{BRIEF_RULE}\n{lines}\n{BRIEF_RULE}")
}

pub fn approved_text(i: &Item, width: Option<usize>) -> String {
    let path = if i.spec.brief.is_empty() { "-" } else { &i.spec.brief };
    let brief = format!("{path} ({} bytes, as read at add or edit)", i.spec.brief_text.len());
    let value = |text: &str| briefview::value(text, 9, width);
    let mut text = format!(
        "version  {}\ntitle    {}\nrepo     {}\nbase     {}\nbrief    {}",
        i.version,
        value(&i.spec.title),
        value(&i.spec.repo),
        value(&i.spec.base.text()),
        value(&brief)
    );
    if !i.spec.brief_text.is_empty() {
        text.push_str(&brief_block(&i.spec.brief_text, width));
    }
    text
}

fn state_word(s: &State, id: ItemId) -> String {
    match s.item(id) {
        Some(item) if item.why.is_empty() => item.status.word().to_string(),
        Some(item) => format!("{} ({})", item.status.word(), item.why),
        None => "gone".to_string(),
    }
}

fn absolute(ctx: &Ctx, p: &str) -> Result<PathBuf, String> {
    let p = Path::new(p);
    if p.is_absolute() {
        return Ok(p.to_path_buf());
    }
    let cwd = ctx.cwd.as_ref().ok_or("the current folder is gone; give an absolute path")?;
    Ok(cwd.join(p))
}

fn repo_of(ctx: &Ctx, given: Option<&str>) -> Result<String, String> {
    let dir = match given {
        Some(d) => absolute(ctx, d)?,
        None => ctx.cwd.clone().ok_or("the current folder is gone; give --repo")?,
    };
    crate::gitview::find_top(&dir)
        .map(|(top, _)| top.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{}: not in a git repository; give --repo", dir.display()))
}

pub fn current_branch(repo: &str) -> Result<String, String> {
    crate::gitview::repo_branch(Path::new(repo))
        .and_then(|r| r.split_once(':').map(|x| x.1.to_string()))
        .ok_or_else(|| format!("{repo}: no current branch; give --base"))
}

fn brief_of(ctx: &Ctx, given: &str) -> Result<(String, String), String> {
    let p = absolute(ctx, given)?;
    let meta = std::fs::metadata(&p).map_err(|e| format!("--brief {}: {e}", p.display()))?;
    if !meta.is_file() {
        return Err(format!("--brief {}: not a file", p.display()));
    }
    if meta.len() > MAX_BRIEF {
        return Err(format!("--brief {}: longer than {} KiB", p.display(), MAX_BRIEF >> 10));
    }
    let path = p.to_string_lossy().into_owned();
    let text = crate::coord::read_brief(&path).map_err(|e| format!("--brief {e}"))?;
    Ok((path, text))
}

fn local_only(f: &Fields) -> Result<(), String> {
    match &f.host {
        Some(Host::Named(_)) => Err(NOT_LOCAL.to_string()),
        _ => Ok(()),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    pub brief: Option<(String, String)>,
    pub repo: Option<String>,
    pub base: Option<Base>,
}

fn resolve(ctx: &Ctx, f: &Fields, adding: bool) -> Result<Resolved, String> {
    local_only(f)?;
    let brief = f.brief.as_deref().map(|b| brief_of(ctx, b)).transpose()?;
    let repo = if adding || f.repo.is_some() { Some(repo_of(ctx, f.repo.as_deref())?) } else { None };
    let base = match (&f.base, &repo) {
        (Some(b), _) => Some(b.clone()),
        (None, Some(r)) if adding => Some(Base::Branch(current_branch(r)?)),
        _ => None,
    };
    Ok(Resolved { brief, repo, base })
}

pub fn put_fields(spec: &mut Spec, f: &Fields, r: &Resolved) {
    if let Some(t) = &f.title {
        spec.title = t.clone();
    }
    if let Some((path, text)) = &r.brief {
        spec.brief = path.clone();
        spec.brief_text = text.clone();
    }
    if let Some(repo) = &r.repo {
        spec.repo = repo.clone();
    }
    if let Some(b) = &r.base {
        spec.base = b.clone();
    }
    if let Some(a) = &f.after {
        spec.after = a.clone();
    }
    if let Base::After(dep) = &spec.base {
        if !spec.after.contains(dep) {
            spec.after.push(*dep);
        }
    }
    if let Some(n) = &f.needs {
        spec.needs = n.clone();
    }
    if let Some(p) = f.priority {
        spec.priority = p;
    }
    if let Some(a) = f.accept {
        spec.accept = a;
    }
    if let Some(s) = f.start {
        spec.start = s;
    }
    spec.host = Host::Local;
}

fn add(ctx: &Ctx, f: &Fields, json: bool) -> Result<String, String> {
    let mut spec = Spec::new("");
    put_fields(&mut spec, f, &resolve(ctx, f, true)?);
    let (by, grade) = (ctx.actor.name().to_string(), grade(ctx));
    let mut new_id = None;
    let s = write(ctx, |s, at_ms| {
        let id = ItemId(s.next_id.checked_add(1).ok_or("no item id is left")?);
        new_id = Some(id);
        Ok(vec![Op::Add { id, spec, by, grade, at_ms }])
    })?;
    let id = new_id.ok_or("no item was added")?;
    let item = s.item(id).ok_or_else(|| format!("{id}: no such item"))?;
    if json {
        return Ok(item_json(item));
    }
    let mut text = format!("{id}");
    if !item.approved {
        text.push_str(&format!(" (waits for the person: {})", queue::approve_hint(id)));
    }
    Ok(text)
}

pub fn edit_ops(s: &State, id: ItemId, f: &Fields, r: &Resolved, person: bool, at_ms: Ms) -> Result<Vec<Op>, String> {
    let was = s.item(id).ok_or_else(|| format!("{id}: no such item"))?;
    let mut spec = was.spec.clone();
    put_fields(&mut spec, f, r);
    let again = person && was.approved && was.by_grade < Grade::Person;
    let mut ops = vec![Op::Edit { id, spec, at_ms }];
    if again {
        ops.push(Op::Approve { id, seen: Some(was.version.saturating_add(1)), at_ms });
    }
    Ok(ops)
}

fn edit(ctx: &Ctx, id: ItemId, f: &Fields, json: bool) -> Result<String, String> {
    let resolved = resolve(ctx, f, false)?;
    let person = grade(ctx) == Grade::Person;
    let s = write(ctx, |s, at_ms| edit_ops(s, id, f, &resolved, person, at_ms))?;
    let item = s.item(id).ok_or_else(|| format!("{id}: no such item"))?;
    if json {
        return Ok(item_json(item));
    }
    let mut text = format!("edited {id}: {}", state_word(&s, id));
    if !item.approved {
        text.push_str(&format!(" (waits for the person: {})", queue::approve_hint(id)));
    }
    Ok(briefview::value(&text, 0, briefview::width()))
}

fn pause(ctx: &Ctx, reason: &str) -> Result<String, String> {
    let (grade, by) = (grade(ctx), ctx.actor.name().to_string());
    let reason = reason.to_string();
    write(ctx, |_, at_ms| Ok(vec![Op::Pause { grade, by, reason, at_ms }]))?;
    Ok("paused the queue: no new starts; running workers go on (haetty orch resume lifts it)".to_string())
}

pub struct Live {
    pub item: ItemId,
    pub task: String,
    pub session: String,
}

pub fn live_workers(state: &State, tasks: &[Task], sessions: &[SessionInfo]) -> Vec<Live> {
    state
        .items
        .iter()
        .filter(|i| !i.status.is_final())
        .filter_map(|i| {
            let tid = i.task.as_deref()?;
            let t = tasks.iter().find(|t| t.id == tid)?;
            let s = crate::coord::task_session(t, sessions)?;
            (!matches!(s.state, SessionState::Exited { .. })).then(|| Live {
                item: i.id,
                task: tid.to_string(),
                session: s.id.clone(),
            })
        })
        .collect()
}

fn stop(ctx: &Ctx, close: bool) -> (String, i32) {
    if close && grade(ctx) < Grade::Person {
        return refused(CLOSE_IS_PERSONS);
    }
    let (grade, by) = (grade(ctx), ctx.actor.name().to_string());
    let mut already: Option<Brake> = None;
    let state = match write(ctx, |s, at_ms| match &s.brake {
        Some(b) if b.is_stop() => {
            already = Some(b.clone());
            Ok(vec![])
        }
        _ => Ok(vec![Op::Pause { grade, by, reason: STOP_REASON.to_string(), at_ms }]),
    }) {
        Ok(s) => s,
        Err(e) => return refused(&e),
    };
    let mut out = match &already {
        Some(b) => format!("the queue was already stopped by {}", b.by),
        None => "stopped the queue: no new starts, a runner exits at its next look; the person lifts it with haetty orch resume"
            .to_string(),
    };
    let starting: Vec<String> = state
        .items
        .iter()
        .filter(|i| i.status == Status::Starting && i.task.is_none())
        .map(|i| i.id.to_string())
        .collect();
    if !starting.is_empty() {
        out.push_str(&format!(
            "\nstarting: {} (the runner checks the stop again before it makes a task and before it makes the worker; \
             a start it stops goes back to ready)",
            starting.join(", ")
        ));
    }
    let sessions = match (ctx.sessions)() {
        Ok(s) => s,
        Err(e) => {
            out.push_str(&format!("\nlive workers unknown: {e}"));
            return (out, 0);
        }
    };
    let live = live_workers(&state, &tasks::load_all(&ctx.tasks_dir), &sessions);
    if live.is_empty() {
        out.push_str("\nno live workers");
        return (out, 0);
    }
    let lines: Vec<String> = live.iter().map(|l| format!("  {}  {}  session {}", l.item, l.task, l.session)).collect();
    if !close {
        out.push_str(&format!(
            "\nlive workers (they go on; close them in their tabs, or haetty orch stop --close):\n{}",
            lines.join("\n")
        ));
        return (out, 0);
    }
    let ids: Vec<String> = live.iter().map(|l| l.session.clone()).collect();
    match (ctx.close)(&ids) {
        Ok(()) => {
            out.push_str(&format!(
                "\nclosed (their worktree, branch, task and conversation stay; a restore resumes them):\n{}",
                lines.join("\n")
            ));
            (out, 0)
        }
        Err(e) => {
            out.push_str(&format!("\nclosing failed: {e}\nlive workers:\n{}", lines.join("\n")));
            (out, 1)
        }
    }
}

fn opt_str(v: Option<&str>) -> String {
    v.map_or_else(|| "null".to_string(), json_str)
}

fn ids_json(ids: &[ItemId]) -> String {
    let v: Vec<String> = ids.iter().map(|i| json_str(&i.to_string())).collect();
    format!("[{}]", v.join(","))
}

fn needs_json(needs: &[Need]) -> String {
    let v: Vec<String> =
        needs.iter().map(|n| format!(r#"{{"resource":{},"units":{}}}"#, json_str(&n.resource), n.units)).collect();
    format!("[{}]", v.join(","))
}

pub fn item_json(i: &Item) -> String {
    format!(
        concat!(
            r#"{{"id":{},"title":{},"status":{},"approved":{},"version":{},"held":{},"after":{},"needs":{},"#,
            r#""priority":{},"#,
            r#""accept":{},"start":{},"attempts":{},"task":{},"branch":{},"why":{},"since_ms":{},"#,
            r#""by":{},"grade":{},"repo":{},"base":{},"brief":{},"brief_text":{},"host":{},"added_ms":{}}}"#
        ),
        json_str(&i.id.to_string()),
        json_str(&i.spec.title),
        json_str(i.status.word()),
        i.approved,
        i.version,
        opt_str(i.held.map(Grade::word)),
        ids_json(&i.spec.after),
        needs_json(&i.spec.needs),
        i.spec.priority,
        json_str(i.spec.accept.word()),
        json_str(i.spec.start.word()),
        i.attempts,
        opt_str(i.task.as_deref()),
        opt_str(i.branch.as_deref()),
        json_str(&i.why),
        i.since_ms,
        json_str(&i.by),
        json_str(i.by_grade.word()),
        json_str(&i.spec.repo),
        json_str(&i.spec.base.text()),
        json_str(&i.spec.brief),
        json_str(&i.spec.brief_text),
        json_str(i.spec.host.text()),
        i.added_ms,
    )
}

fn sorted(s: &State) -> Vec<&Item> {
    let mut v: Vec<&Item> = s.items.iter().collect();
    v.sort_by_key(|i| i.id);
    v
}

pub fn list_json(s: &State) -> String {
    let v: Vec<String> = sorted(s).into_iter().map(item_json).collect();
    format!("[{}]", v.join(","))
}

fn needs_text(needs: &[Need]) -> String {
    needs.iter().map(|n| format!("{}:{}", n.resource, n.units)).collect::<Vec<_>>().join(",")
}

fn ids_text(ids: &[ItemId]) -> String {
    ids.iter().map(ItemId::to_string).collect::<Vec<_>>().join(",")
}

fn marks(i: &Item) -> String {
    let mut m = String::new();
    if !i.spec.after.is_empty() {
        m.push_str(&format!("  after {}", ids_text(&i.spec.after)));
    }
    if !i.spec.needs.is_empty() {
        m.push_str(&format!("  needs {}", needs_text(&i.spec.needs)));
    }
    if !i.approved && !i.status.is_final() {
        m.push_str("  (not approved)");
    }
    if let Some(g) = i.held {
        m.push_str(&format!("  (held by {})", g.word()));
    }
    if let Some(t) = &i.task {
        m.push_str(&format!("  task {t}"));
    }
    if !i.why.is_empty() {
        m.push_str(&format!("  - {}", i.why));
    }
    m
}

pub fn list_text(s: &State, width: Option<usize>) -> String {
    let items = sorted(s);
    if items.is_empty() {
        return "no items".to_string();
    }
    let w = items.iter().map(|i| i.id.to_string().len()).max().unwrap_or(2);
    let mut lines: Vec<String> = items
        .iter()
        .map(|i| format!("{:<w$}  {:<13}{}  · {}", i.id.to_string(), i.status.word(), marks(i), i.spec.title))
        .collect();
    if let Some(b) = &s.brake {
        lines.push(brake_text(b));
    }
    lines.iter().map(|l| briefview::value(l, 0, width)).collect::<Vec<_>>().join("\n")
}

pub fn show_text(i: &Item, width: Option<usize>) -> String {
    let rows = [
        ("item", i.id.to_string()),
        ("title", i.spec.title.clone()),
        ("status", i.status.word().to_string()),
        ("approved", i.approved.to_string()),
        ("version", i.version.to_string()),
        ("held", i.held.map_or("no".to_string(), |g| format!("by {}", g.word()))),
        ("by", format!("{} ({})", i.by, i.by_grade.word())),
        ("repo", i.spec.repo.clone()),
        ("base", i.spec.base.text()),
        ("brief", if i.spec.brief.is_empty() { "-".to_string() } else { i.spec.brief.clone() }),
        ("after", if i.spec.after.is_empty() { "-".to_string() } else { ids_text(&i.spec.after) }),
        ("needs", if i.spec.needs.is_empty() { "-".to_string() } else { needs_text(&i.spec.needs) }),
        ("priority", i.spec.priority.to_string()),
        ("accept", i.spec.accept.word().to_string()),
        ("start", i.spec.start.word().to_string()),
        ("attempts", i.attempts.to_string()),
        ("task", i.task.clone().unwrap_or_else(|| "-".to_string())),
        ("branch", i.branch.clone().unwrap_or_else(|| "-".to_string())),
        ("why", if i.why.is_empty() { "-".to_string() } else { i.why.clone() }),
        ("since_ms", i.since_ms.to_string()),
    ];
    let row = |(k, v): &(&str, String)| format!("{k:<9} {}", briefview::value(v, 10, width));
    let mut text = rows.iter().map(row).collect::<Vec<_>>().join("\n");
    if !i.spec.brief_text.is_empty() {
        text.push_str(&brief_block(&i.spec.brief_text, width));
    }
    text
}

pub fn action_text(d: &Decision) -> String {
    match d.item {
        Some(id) => d.action.replace("qN", &id.to_string()),
        None => d.action.to_string(),
    }
}

pub fn decisions_json(list: &[Decision]) -> String {
    let v: Vec<String> = list
        .iter()
        .map(|d| {
            format!(
                r#"{{"item":{},"what":{},"since_ms":{},"action":{},"detail":{}}}"#,
                opt_str(d.item.map(|i| i.to_string()).as_deref()),
                json_str(d.what),
                d.since_ms,
                json_str(&action_text(d)),
                json_str(&d.detail)
            )
        })
        .collect();
    format!("[{}]", v.join(","))
}

pub fn decisions_text(list: &[Decision], width: Option<usize>) -> String {
    if list.is_empty() {
        return "nothing waits for the person".to_string();
    }
    list.iter()
        .map(|d| {
            let id = d.item.map_or("-".to_string(), |i| i.to_string());
            briefview::value(&format!("{id:<4}  {:<13}  {}  - {}", d.what, action_text(d), d.detail), 0, width)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn brake_text(b: &Brake) -> String {
    if b.is_stop() {
        format!("stopped by {} (grade {}): only the person lifts it", b.by, b.grade.word())
    } else {
        format!("paused by {} (grade {}): {}", b.by, b.grade.word(), b.reason)
    }
}

fn counts(s: &State) -> Vec<(&'static str, usize)> {
    Status::ALL
        .iter()
        .map(|st| (st.word(), s.items.iter().filter(|i| i.status == *st).count()))
        .filter(|(_, n)| *n > 0)
        .collect()
}

pub fn status_text(s: &State, l: &Limits, on: bool, runner: Option<Option<u32>>) -> String {
    let resources: Vec<String> = l.resources.iter().map(|(r, n)| format!("{r} {n}")).collect();
    let c: Vec<String> = counts(s).iter().map(|(w, n)| format!("{n} {w}")).collect();
    [
        format!("orch: {}", if on { "on" } else { "off (config: orch = on lets haetty orch run start items)" }),
        format!(
            "limits: active {}, open {}, per hour {}, max attempts {}, start grace {} s{}",
            l.active,
            l.open,
            l.per_hour,
            l.max_attempts,
            l.start_grace_ms / 1000,
            if resources.is_empty() { String::new() } else { format!(", {}", resources.join(", ")) }
        ),
        format!("items: {}", if c.is_empty() { "none".to_string() } else { c.join(", ") }),
        format!(
            "brake: {}",
            briefview::value(&s.brake.as_ref().map_or("none".to_string(), brake_text), 7, briefview::width())
        ),
        format!(
            "runner: {}",
            match runner {
                None => "none".to_string(),
                Some(Some(p)) => format!("pid {p}"),
                Some(None) => "runs (pid unknown)".to_string(),
            }
        ),
    ]
    .join("\n")
}

pub fn status_json(s: &State, l: &Limits, on: bool, runner: Option<Option<u32>>) -> String {
    let resources: Vec<String> = l.resources.iter().map(|(r, n)| format!("{}:{n}", json_str(r))).collect();
    let c: Vec<String> = counts(s).iter().map(|(w, n)| format!("{}:{n}", json_str(w))).collect();
    let brake = s.brake.as_ref().map_or("null".to_string(), |b| {
        format!(
            r#"{{"grade":{},"by":{},"reason":{},"stop":{},"at_ms":{}}}"#,
            json_str(b.grade.word()),
            json_str(&b.by),
            json_str(&b.reason),
            b.is_stop(),
            b.at_ms
        )
    });
    format!(
        concat!(
            r#"{{"orch":{},"limits":{{"active":{},"open":{},"per_hour":{},"max_attempts":{},"start_grace_s":{},"#,
            r#""resources":{{{}}}}},"counts":{{{}}},"brake":{},"runner":{},"runner_runs":{}}}"#
        ),
        json_str(if on { "on" } else { "off" }),
        l.active,
        l.open,
        l.per_hour,
        l.max_attempts,
        l.start_grace_ms / 1000,
        resources.join(","),
        c.join(","),
        brake,
        runner.flatten().map_or("null".to_string(), |p| p.to_string()),
        runner.is_some()
    )
}

pub fn wait_check(
    state: &State,
    target: Option<ItemId>,
    until: &[Status],
    seen: &mut Vec<(ItemId, Status)>,
    first: bool,
) -> Result<Option<String>, String> {
    let watched: Vec<&Item> = state.items.iter().filter(|i| target.is_none_or(|t| t == i.id)).collect();
    if let (Some(t), true) = (target, watched.is_empty()) {
        return Err(format!("{t}: no such item"));
    }
    for i in watched {
        let was = seen.iter().find(|(id, _)| *id == i.id).map(|(_, s)| *s);
        let hit = if until.is_empty() {
            was.is_some_and(|w| w != i.status) || (!first && was.is_none())
        } else if target.is_some() {
            until.contains(&i.status)
        } else {
            until.contains(&i.status) && !was.is_some_and(|w| until.contains(&w)) && !(first && was.is_none())
        };
        let line = match was {
            Some(w) if w != i.status => format!("{}: {} -> {}", i.id, w.word(), i.status.word()),
            _ => format!("{} is {}", i.id, i.status.word()),
        };
        match seen.iter_mut().find(|(id, _)| *id == i.id) {
            Some(entry) => entry.1 = i.status,
            None => seen.push((i.id, i.status)),
        }
        if hit {
            return Ok(Some(line));
        }
    }
    Ok(None)
}

fn wait(ctx: &Ctx, target: Option<ItemId>, until: &[Status], timeout: Duration) -> (String, i32) {
    let t0 = Instant::now();
    let mut seen = Vec::new();
    let mut first = true;
    loop {
        let state = match read(ctx) {
            Ok(s) => s,
            Err(e) => return refused(&e),
        };
        match wait_check(&state, target, until, &mut seen, first) {
            Ok(Some(line)) => return (format!("{line} after {:.1} s", t0.elapsed().as_secs_f64()), 0),
            Ok(None) => {}
            Err(e) => return refused(&e),
        }
        first = false;
        let left = timeout.saturating_sub(t0.elapsed());
        if left.is_zero() {
            let who = target.map_or("an item".to_string(), |t| t.to_string());
            let what = if until.is_empty() {
                "changes".to_string()
            } else {
                format!("is {}", until.iter().map(|s| s.word()).collect::<Vec<_>>().join(" or "))
            };
            return (format!("timed out after {} s: {who} {what}", timeout.as_secs()), crate::wait::EXIT_TIMEOUT);
        }
        std::thread::sleep(Duration::from_secs(1).min(left));
    }
}

fn follow_log(path: &Path) -> (String, i32) {
    let mut out = std::io::stdout().lock();
    let mut pos: u64 = 0;
    loop {
        if let Ok(mut f) = std::fs::File::open(path) {
            let len = f.metadata().map_or(0, |m| m.len());
            if len < pos {
                pos = 0;
            }
            if len > pos && f.seek(SeekFrom::Start(pos)).is_ok() {
                let mut buf = Vec::new();
                if f.read_to_end(&mut buf).is_ok() {
                    let end = buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
                    if end > 0 {
                        if out.write_all(&buf[..end]).and_then(|()| out.flush()).is_err() {
                            return (String::new(), 0);
                        }
                        pos += end as u64;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn slot_item() -> Result<Option<ItemId>, String> {
    match std::env::var(ITEM_ENV) {
        Ok(v) if !v.trim().is_empty() => {
            ItemId::parse(v.trim()).map(Some).ok_or_else(|| format!("{ITEM_ENV}={v:?} is not an item (qN)"))
        }
        _ => Ok(None),
    }
}

pub fn covered(state: &State, item: Option<ItemId>, resource: &str, units: u32) -> bool {
    let Some(i) = item.and_then(|id| state.item(id)) else { return false };
    let own: u32 = i.spec.needs.iter().filter(|n| n.resource == resource).map(|n| n.units).sum();
    i.status.holds_needs() && own >= units
}

pub fn take_slot(
    ctx: &Ctx,
    resource: &str,
    units: u32,
    item: Option<ItemId>,
    pid: u32,
) -> Result<Result<Option<u64>, String>, String> {
    let cap =
        ctx.limits.capacity(resource).ok_or_else(|| format!("unknown resource {resource} (orch-resource.NAME)"))?;
    if units > cap {
        return Err(format!("{resource}: {units} wanted, only {cap} exist (orch-resource.{resource})"));
    }
    let mut busy: Option<String> = None;
    let mut lease = None;
    let mut own = false;
    let limits = ctx.limits.clone();
    let r = write(ctx, |s, at_ms| {
        if covered(s, item, resource, units) {
            own = true;
            return Ok(vec![]);
        }
        let mut ops = slots::reclaim(s, &pid_alive, at_ms);
        let mut scratch = s.clone();
        for op in &ops {
            queue::apply(&mut scratch, op)?;
        }
        if let Err(e) = slots::fits(&scratch, &limits, &[Need { resource: resource.to_string(), units }]) {
            busy = Some(e);
            return Ok(ops);
        }
        let op = slots::take(&scratch, &limits, resource, units, item, pid, at_ms)?;
        if let Op::Take { lease: id, .. } = &op {
            lease = Some(*id);
        }
        ops.push(op);
        Ok(ops)
    });
    r?;
    match (own, busy, lease) {
        (true, _, _) => Ok(Ok(None)),
        (_, Some(why), _) => Ok(Err(why)),
        (_, None, Some(id)) => Ok(Ok(Some(id))),
        (_, None, None) => Err("no lease was taken".to_string()),
    }
}

pub fn give_slot(ctx: &Ctx, lease: u64) -> Result<(), String> {
    write(ctx, |s, at_ms| {
        if s.leases.iter().any(|l| l.id == lease) {
            Ok(vec![slots::give(s, lease, at_ms)?])
        } else {
            Ok(vec![])
        }
    })
    .map(|_| ())
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    if let Some(c) = status.code() {
        return c;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        if let Some(sig) = status.signal() {
            return 128 + sig;
        }
    }
    1
}

fn slot_run(ctx: &Ctx, resource: &str, units: u32, timeout_s: Option<u64>, argv: &[String]) -> (String, i32) {
    let item = match slot_item() {
        Ok(i) => i,
        Err(e) => return refused(&e),
    };
    let pid = std::process::id();
    let t0 = Instant::now();
    let mut said = false;
    let lease = loop {
        match take_slot(ctx, resource, units, item, pid) {
            Err(e) => return refused(&e),
            Ok(Ok(lease)) => break lease,
            Ok(Err(why)) => {
                if !said {
                    eprintln!("haetty orch slot: waiting for {resource}: {why}");
                    said = true;
                }
            }
        }
        if let Some(limit) = timeout_s.map(Duration::from_secs) {
            let left = limit.saturating_sub(t0.elapsed());
            if left.is_zero() {
                return (
                    format!("timed out after {} s waiting for {units} of {resource}", limit.as_secs()),
                    crate::wait::EXIT_TIMEOUT,
                );
            }
            std::thread::sleep(Duration::from_secs(1).min(left));
        } else {
            std::thread::sleep(Duration::from_secs(1));
        }
    };
    if lease.is_none() {
        if let Some(id) = item {
            eprintln!("haetty orch slot: {id} already holds {resource} through its needs; it runs at once");
        }
    }
    let ran = std::process::Command::new(&argv[0]).args(&argv[1..]).status();
    if let Some(lease) = lease {
        if let Err(e) = give_slot(ctx, lease) {
            eprintln!("haetty orch slot: lease {lease} not given back ({e}); the runner reclaims it");
        }
    }
    match ran {
        Ok(st) => (String::new(), exit_code(st)),
        Err(e) => refused(&format!("{}: {e}", argv[0])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    fn p(a: &[&str]) -> Result<Cmd, String> {
        parse(&v(a))
    }

    fn no_sessions() -> Result<Vec<SessionInfo>, String> {
        Ok(Vec::new())
    }

    fn no_close(_: &[String]) -> Result<(), String> {
        Err("no closing in a unit test".to_string())
    }

    fn repo(base: &Path) -> PathBuf {
        let r = base.join("repo");
        std::fs::create_dir_all(r.join(".git")).unwrap();
        std::fs::write(r.join(".git").join("HEAD"), "ref: refs/heads/main\n").unwrap();
        r
    }

    fn ctx<'a>(d: &Path, actor: Actor) -> Ctx<'a> {
        Ctx {
            dir: d.join("orch"),
            actor,
            limits: Limits::default(),
            on: false,
            cwd: Some(repo(d)),
            tasks_dir: d.join("tasks"),
            sessions: &no_sessions,
            close: &no_close,
        }
    }

    fn llm() -> Actor {
        actor_from(Some("1"), None)
    }

    #[test]
    fn every_action_parses_with_its_flags() {
        let add = p(&[
            "add",
            "--title",
            "one",
            "--brief",
            "b.md",
            "--repo",
            "r",
            "--base",
            "@q1",
            "--after",
            "q1,q2",
            "--needs",
            "heavy:2",
            "--needs",
            "gpu",
            "--priority",
            "-3",
            "--accept",
            "review",
            "--held",
            "--host",
            "local",
            "--json",
        ])
        .unwrap();
        let Cmd::Add { fields, json: true } = add else { panic!("{add:?}") };
        assert_eq!(fields.title.as_deref(), Some("one"));
        assert_eq!(fields.base, Some(Base::After(ItemId(1))));
        assert_eq!(fields.after, Some(vec![ItemId(1), ItemId(2)]));
        assert_eq!(
            fields.needs,
            Some(vec![Need { resource: "heavy".into(), units: 2 }, Need { resource: "gpu".into(), units: 1 }])
        );
        assert_eq!(
            (fields.priority, fields.accept, fields.start),
            (Some(-3), Some(Accept::Review), Some(StartMode::Held))
        );
        assert_eq!(fields.host, Some(Host::Local));
        assert_eq!(p(&["list"]), Ok(Cmd::List { json: false }));
        assert_eq!(p(&["list", "--json"]), Ok(Cmd::List { json: true }));
        assert_eq!(p(&["show", "q3"]), Ok(Cmd::Show { id: ItemId(3), json: false }));
        assert_eq!(p(&["show", "--json", "q3"]), Ok(Cmd::Show { id: ItemId(3), json: true }));
        let Ok(Cmd::Edit { id, fields, json: false }) = p(&["edit", "q2", "--run", "--needs", "none"]) else {
            panic!("edit")
        };
        assert_eq!((id, fields.start, fields.needs), (ItemId(2), Some(StartMode::Run), Some(vec![])));
        for (word, want) in [
            ("cancel", Cmd::Cancel(ItemId(4))),
            ("skip", Cmd::Skip(ItemId(4))),
            ("accept", Cmd::Accept(ItemId(4))),
            ("requeue", Cmd::Requeue(ItemId(4))),
        ] {
            assert_eq!(p(&[word, "q4"]), Ok(want), "{word}");
        }
        assert_eq!(p(&["approve", "q4", "--seen", "3"]), Ok(Cmd::Approve { id: ItemId(4), seen: 3 }));
        assert_eq!(p(&["approve", "--seen", "3", "q4"]), Ok(Cmd::Approve { id: ItemId(4), seen: 3 }));
        let missing = p(&["approve", "q4"]).unwrap_err();
        assert!(missing.contains(SEEN_MISSING) && missing.contains("haetty orch show"), "{missing}");
        for bad in [
            &["approve", "q4", "--seen", "0"][..],
            &["approve", "q4", "--seen", "x"],
            &["approve", "--seen", "-1", "q4"],
        ] {
            assert!(p(bad).unwrap_err().contains("--seen"), "{bad:?}");
        }
        assert_eq!(p(&["pause"]), Ok(Cmd::Pause { id: None, reason: None }));
        assert_eq!(
            p(&["pause", "--reason", "lunch", "q2"]),
            Ok(Cmd::Pause { id: Some(ItemId(2)), reason: Some("lunch".into()) })
        );
        assert_eq!(p(&["resume"]), Ok(Cmd::Resume(None)));
        assert_eq!(p(&["resume", "q2"]), Ok(Cmd::Resume(Some(ItemId(2)))));
        assert_eq!(p(&["stop"]), Ok(Cmd::Stop { close: false }));
        assert_eq!(p(&["stop", "--close"]), Ok(Cmd::Stop { close: true }));
        assert_eq!(p(&["decisions", "--json"]), Ok(Cmd::Decisions { json: true }));
        assert_eq!(p(&["status"]), Ok(Cmd::Status { json: false }));
        assert_eq!(p(&["run"]), Ok(Cmd::Run { once: false }));
        assert_eq!(p(&["run", "--once"]), Ok(Cmd::Run { once: true }));
        assert_eq!(p(&["log", "--follow"]), Ok(Cmd::Log { follow: true }));
        assert_eq!(p(&["wait", "any"]), Ok(Cmd::Wait { target: None, until: vec![], timeout_s: WAIT_DEFAULT_S }));
        assert_eq!(
            p(&["wait", "q1", "--until", "done,blocked", "--timeout", "5"]),
            Ok(Cmd::Wait {
                target: Some(ItemId(1)),
                until: vec![Status::Done, Status::Waiting(haetty_orch::model::Wait::Blocked)],
                timeout_s: 5
            })
        );
        assert_eq!(
            p(&["slot", "run", "heavy:2", "--timeout", "9", "--", "make", "-j", "--help"]),
            Ok(Cmd::Slot {
                resource: "heavy".into(),
                units: 2,
                timeout_s: Some(9),
                argv: v(&["make", "-j", "--help"])
            })
        );
        assert_eq!(
            p(&["slot", "run", "heavy", "--", "true"]),
            Ok(Cmd::Slot { resource: "heavy".into(), units: 1, timeout_s: None, argv: v(&["true"]) })
        );
    }

    #[test]
    fn a_bad_orch_line_exits_2_and_help_exits_0() {
        for bad in [
            &["orch"][..],
            &["orch", "bogus"],
            &["orch", "add"],
            &["orch", "add", "--title"],
            &["orch", "add", "--title", " "],
            &["orch", "add", "--title", "x", "--priority", "high"],
            &["orch", "add", "--title", "x", "--accept", "maybe"],
            &["orch", "add", "--title", "x", "--needs", "heavy:0"],
            &["orch", "add", "--title", "x", "--needs", "a b"],
            &["orch", "add", "--title", "x", "--after", "3"],
            &["orch", "add", "--title", "x", "--base", "@x"],
            &["orch", "add", "--title", "x", "--run"],
            &["orch", "add", "--title", "x", "--bogus"],
            &["orch", "edit", "q1"],
            &["orch", "edit"],
            &["orch", "show"],
            &["orch", "show", "q0"],
            &["orch", "cancel"],
            &["orch", "cancel", "q1", "q2"],
            &["orch", "approve", "1"],
            &["orch", "approve", "q1"],
            &["orch", "approve", "q1", "--seen"],
            &["orch", "approve", "--seen", "2"],
            &["orch", "approve", "q1", "--seen", "0"],
            &["orch", "approve", "q1", "--seen", "x"],
            &["orch", "approve", "q1", "--seen=2"],
            &["orch", "approve", "q1", "--seen", "2", "q2"],
            &["orch", "list", "--xml"],
            &["orch", "pause", "q1", "q2"],
            &["orch", "pause", "--reason", "stop"],
            &["orch", "pause", "--reason"],
            &["orch", "pause", "--reason", "a\nq9  done"],
            &["orch", "add", "--title", "a\nq9  done"],
            &["orch", "edit", "q1", "--title", "a\u{1b}[2K"],
            &["orch", "add", "--title", "a\u{2028}b"],
            &["orch", "resume", "q1", "q2"],
            &["orch", "stop", "--now"],
            &["orch", "run", "--twice"],
            &["orch", "wait"],
            &["orch", "wait", "q1", "--until", "finished"],
            &["orch", "wait", "q1", "--timeout", "x"],
            &["orch", "log", "--json"],
            &["orch", "slot"],
            &["orch", "slot", "run", "heavy"],
            &["orch", "slot", "run", "heavy", "--"],
            &["orch", "slot", "run", "--", "true"],
            &["orch", "slot", "run", "heavy", "--timeout", "--", "true"],
        ] {
            let args = v(bad);
            let msg = crate::parse_command(args.clone()).map(|_| String::new()).unwrap_or_else(|e| e);
            assert!(!msg.is_empty(), "{bad:?} must not parse");
            assert_eq!(crate::parse_exit_code(&args, &msg), 2, "{bad:?}: {msg}");
        }
        for asked in [&["orch", "--help"][..], &["orch", "add", "--help"], &["orch", "wait", "q1", "-h"]] {
            let args = v(asked);
            let msg = crate::parse_command(args.clone()).map(|_| String::new()).unwrap_or_else(|e| e);
            assert_eq!(crate::parse_exit_code(&args, &msg), 0, "{asked:?}");
            assert!(msg.starts_with("usage: haetty orch"), "{msg}");
        }
        assert!(matches!(
            crate::parse_command(v(&["orch", "slot", "run", "heavy", "--", "x", "--help"])),
            Ok(crate::Command::Orch(c)) if matches!(*c, Cmd::Slot { .. })
        ));
    }

    #[test]
    fn the_actor_is_the_llm_at_grade_plan_only_under_claude_code() {
        assert_eq!(actor_from(None, None), Actor::person());
        assert_eq!(actor_from(Some(""), Some("s-1")), Actor::person());
        assert_eq!(actor_from(Some("1"), None), Actor::Client { grade: Grade::Plan, name: "llm".into() });
        assert_eq!(actor_from(Some("1"), Some(" ")), Actor::Client { grade: Grade::Plan, name: "llm".into() });
        assert_eq!(actor_from(Some("1"), Some("s-12")), Actor::Client { grade: Grade::Plan, name: "llm-s-12".into() });
        let odd = actor_from(Some("yes"), Some("a:b/c d"));
        assert_eq!(odd.name(), "llm-a-b-c-d");
        let long = actor_from(Some("1"), Some(&"x".repeat(200)));
        assert_eq!(long.name().len(), queue::NAME_MAX);
        assert!(queue::check_name("by", long.name()).is_ok() && queue::check_name("by", odd.name()).is_ok());
    }

    #[test]
    fn an_add_by_the_person_starts_by_itself_and_one_by_the_llm_waits_for_approval_in_the_decisions() {
        let d = haetty_testkit::run_dir("orchcli-round-trip");
        let person = ctx(&d, Actor::person());
        let plan = ctx(&d, llm());
        let brief = repo(&d).join("brief.md");
        std::fs::write(&brief, "do it").unwrap();
        let (out, code) = exec(&person, &p(&["add", "--title", "first", "--brief", "brief.md"]).unwrap());
        assert_eq!((out.as_str(), code), ("q1", 0));
        let add2 =
            p(&["add", "--title", "second", "--after", "q1", "--needs", "heavy", "--brief", &brief.to_string_lossy()])
                .unwrap();
        let (out, code) = exec(&plan, &add2);
        assert_eq!(code, 0, "{out}");
        assert_eq!(out, "q2 (waits for the person: haetty orch show q2, then haetty orch approve q2 --seen VERSION)");
        let (list, code) = exec(&person, &Cmd::List { json: true });
        assert_eq!(code, 0);
        let repo = repo(&d).to_string_lossy().into_owned();
        assert!(list.starts_with(r#"[{"id":"q1","title":"first","status":"ready","approved":true,"version":1,"held":null,"after":[],"needs":[],"priority":0,"accept":"auto","start":"run","attempts":0,"task":null,"branch":null,"why":"","since_ms":"#), "{list}");
        assert!(list.contains(&format!(r#""brief":{}"#, json_str(&brief.to_string_lossy()))), "{list}");
        assert!(list.contains(&format!(r#""repo":{},"base":"main""#, json_str(&repo))), "{list}");
        assert!(list.contains(r#"{"id":"q2","title":"second","status":"pending","approved":false,"version":1,"held":null,"after":["q1"],"needs":[{"resource":"heavy","units":1}]"#), "{list}");
        assert!(list.contains(r#""by":"llm","grade":"plan""#), "{list}");
        let (dec, _) = exec(&person, &Cmd::Decisions { json: true });
        assert!(dec.starts_with(r#"[{"item":"q2","what":"approve","since_ms":"#), "{dec}");
        assert!(
            dec.contains(r#""action":"approve it: haetty orch show q2, then haetty orch approve q2 --seen VERSION","#),
            "{dec}"
        );
        let (refused, code) = exec(&plan, &Cmd::Approve { id: ItemId(2), seen: 1 });
        assert_eq!(code, 1, "{refused}");
        assert!(refused.contains("grade plan may not approve"), "{refused}");
        std::fs::write(&brief, "changed after the add").unwrap();
        let (ok, code) = exec(&person, &Cmd::Approve { id: ItemId(2), seen: 1 });
        assert_eq!(code, 0, "{ok}");
        assert!(ok.starts_with("approved q2: pending\nversion  1\ntitle    second\n"), "{ok}");
        assert!(ok.ends_with("(5 bytes, as read at add or edit)\n--- brief ---\n| do it\n--- brief ---"), "{ok}");
        let (json, _) = exec(&person, &Cmd::Show { id: ItemId(2), json: true });
        assert!(json.contains(r#""brief_text":"do it""#), "the text read at add is what starts: {json}");
        let (dec, _) = exec(&person, &Cmd::Decisions { json: false });
        assert_eq!(dec, "nothing waits for the person");
        let (edited, code) = exec(&person, &p(&["edit", "q2", "--priority", "5"]).unwrap());
        assert_eq!((edited.as_str(), code), ("edited q2: pending", 0), "the person's edit keeps the approval");
        let (edited, code) = exec(&plan, &p(&["edit", "q2", "--priority", "6"]).unwrap());
        assert_eq!(code, 0, "{edited}");
        assert!(edited.contains("waits for the person"), "the plan's edit takes the approval back: {edited}");
        let (text, _) = exec(&person, &Cmd::List { json: false });
        assert!(
            text.contains("q1  ready") && text.contains("q2  pending") && text.contains("(not approved)"),
            "{text}"
        );
        let (show, _) = exec(&person, &Cmd::Show { id: ItemId(2), json: false });
        assert!(show.contains("priority  6") && show.contains("by        llm (plan)"), "{show}");
        assert!(show.contains("\nversion   3\n"), "the add, the person's edit and the plan's edit: {show}");
        assert!(show.ends_with("--- brief ---\n| do it\n--- brief ---"), "{show}");
        let (stale, code) = exec(&person, &p(&["approve", "q2", "--seen", "2"]).unwrap());
        assert_eq!(
            (stale.as_str(), code),
            ("haetty orch: q2 changed after version 2: read it again with haetty orch show q2", 1)
        );
        let (json, _) = exec(&person, &Cmd::Show { id: ItemId(2), json: true });
        assert!(json.contains(r#""approved":false,"version":3,"#), "a stale approve leaves it unapproved: {json}");
        let (ok, code) = exec(&person, &p(&["approve", "--seen", "3", "q2"]).unwrap());
        assert_eq!(code, 0, "{ok}");
        assert!(ok.starts_with("approved q2: pending\nversion  3\n"), "{ok}");
        let (gone, code) = exec(&person, &Cmd::Show { id: ItemId(9), json: true });
        assert_eq!(code, 1, "{gone}");
        let (log, code) = exec(&person, &Cmd::Log { follow: false });
        assert_eq!(code, 0);
        assert!(log.lines().any(|l| l.contains("orch_approved")), "{log}");
        assert!(!log.contains("first") && !log.contains("second"), "titles stay out of the log: {log}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_named_host_and_a_missing_brief_or_repository_are_refused_at_add() {
        let d = haetty_testkit::run_dir("orchcli-add-refused");
        let c = ctx(&d, Actor::person());
        let (out, code) = exec(&c, &p(&["add", "--title", "x", "--host", "pauli"]).unwrap());
        assert_eq!((out.as_str(), code), ("haetty orch: only local items in this stage", 1));
        let (out, code) = exec(&c, &p(&["add", "--title", "x", "--brief", "nope.md"]).unwrap());
        assert!(code == 1 && out.contains("nope.md"), "{out}");
        let elsewhere = d.join("plain");
        std::fs::create_dir_all(&elsewhere).unwrap();
        if crate::gitview::find_top(&elsewhere).is_none() {
            let (out, code) = exec(&c, &p(&["add", "--title", "x", "--repo", &elsewhere.to_string_lossy()]).unwrap());
            assert!(code == 1 && out.contains("not in a git repository"), "{out}");
        } else {
            eprintln!("HAETTY_TEST_TMP lies inside a git repository: the missing repository case is not checked");
        }
        let (out, code) = exec(&c, &p(&["add", "--title", "y", "--base", "@q7"]).unwrap());
        assert!(code == 1 && out.contains("q7"), "{out}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn under_claude_code_stop_close_is_refused_and_a_plain_stop_holds_until_the_person_resumes() {
        let d = haetty_testkit::run_dir("orchcli-stop");
        let person = ctx(&d, Actor::person());
        let plan = ctx(&d, llm());
        let (out, code) = exec(&plan, &Cmd::Stop { close: true });
        assert_eq!((out.as_str(), code), ("haetty orch: orch stop --close is the person's", 1));
        assert!(read(&plan).unwrap().brake.is_none(), "a refused stop --close sets nothing");
        let (out, code) = exec(&plan, &Cmd::Stop { close: false });
        assert_eq!(code, 0, "{out}");
        assert!(out.starts_with("stopped the queue") && out.ends_with("no live workers"), "{out}");
        let (out, code) = exec(&plan, &Cmd::Stop { close: false });
        assert_eq!((code, out.starts_with("the queue was already stopped by llm")), (0, true), "{out}");
        let (out, code) = exec(&plan, &Cmd::Resume(None));
        assert_eq!(code, 1);
        assert!(out.contains("only the person may resume after a stop"), "{out}");
        let (st, _) = exec(&person, &Cmd::Status { json: true });
        assert!(st.contains(r#""brake":{"grade":"plan","by":"llm","reason":"stop","stop":true"#), "{st}");
        let (out, code) = exec(&person, &Cmd::Resume(None));
        assert_eq!((out.as_str(), code), ("resumed the queue", 0));
        let (out, code) = exec(&person, &Cmd::Stop { close: true });
        assert_eq!(code, 0, "{out}");
        assert!(out.ends_with("no live workers"), "{out}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_stop_names_the_items_whose_start_is_under_way_and_says_they_go_back_to_ready() {
        let d = haetty_testkit::run_dir("orchcli-stop-starting");
        let person = ctx(&d, Actor::person());
        exec(&person, &p(&["add", "--title", "a"]).unwrap());
        let cell = Cell::open(&person.dir).unwrap();
        cell.write(&Actor::Runner, 5, |_| {
            Ok(vec![Op::Starting { id: ItemId(1), token: 1, host: "local".into(), at_ms: 5 }])
        })
        .unwrap();
        let (out, code) = exec(&person, &Cmd::Stop { close: false });
        assert_eq!(code, 0, "{out}");
        assert!(out.contains("\nstarting: q1 (the runner checks the stop again"), "{out}");
        assert!(out.contains("a start it stops goes back to ready"), "{out}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn an_edit_is_applied_to_the_item_as_the_write_finds_it_so_a_change_in_between_stays() {
        let mut st = State::default();
        let mut spec = Spec::new("old");
        spec.priority = 1;
        let add = Op::Add { id: ItemId(1), spec, by: "person".into(), grade: Grade::Person, at_ms: 1 };
        queue::apply(&mut st, &add).unwrap();
        let mut changed = st.item(ItemId(1)).unwrap().spec.clone();
        changed.priority = 9;
        queue::apply(&mut st, &Op::Edit { id: ItemId(1), spec: changed, at_ms: 2 }).unwrap();
        let f = Fields { title: Some("new".into()), ..Default::default() };
        let ops = edit_ops(&st, ItemId(1), &f, &Resolved::default(), true, 3).unwrap();
        let Op::Edit { spec, .. } = &ops[0] else { panic!("{ops:?}") };
        assert_eq!((spec.title.as_str(), spec.priority), ("new", 9));
        assert_eq!(ops.len(), 1, "the person's own item needs no new approval");
    }

    #[test]
    fn the_persons_edit_of_an_approved_llm_item_approves_the_version_the_edit_makes() {
        let mut st = State::default();
        let add = Op::Add { id: ItemId(1), spec: Spec::new("llm"), by: "llm".into(), grade: Grade::Plan, at_ms: 1 };
        queue::apply(&mut st, &add).unwrap();
        queue::apply(&mut st, &Op::Approve { id: ItemId(1), seen: Some(1), at_ms: 2 }).unwrap();
        let f = Fields { priority: Some(4), ..Default::default() };
        let ops = edit_ops(&st, ItemId(1), &f, &Resolved::default(), true, 3).unwrap();
        assert!(matches!(ops[..], [Op::Edit { .. }, Op::Approve { seen: Some(2), .. }]), "{ops:?}");
        let mut after = st.clone();
        for op in &ops {
            queue::check(&Actor::person(), &after, op).unwrap();
            queue::apply(&mut after, op).unwrap();
        }
        let item = after.item(ItemId(1)).unwrap();
        assert_eq!((item.approved, item.version, item.spec.priority), (true, 2, 4));
        let by_llm = edit_ops(&st, ItemId(1), &f, &Resolved::default(), false, 3).unwrap();
        assert_eq!(by_llm.len(), 1, "the llm's edit carries no approve");
    }

    #[test]
    fn a_title_in_the_list_cannot_pass_for_a_mark() {
        let d = haetty_testkit::run_dir("orchcli-marks");
        let person = ctx(&d, Actor::person());
        exec(&person, &p(&["add", "--title", "x  (held by person)  - done"]).unwrap());
        let mut s = read(&person).unwrap();
        assert_eq!(list_text(&s, None), "q1  ready          · x  (held by person)  - done");
        s.items[0].approved = false;
        s.items[0].why = "after q2".into();
        assert_eq!(list_text(&s, None), "q1  ready          (not approved)  - after q2  · x  (held by person)  - done");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn no_field_from_outside_makes_a_line_or_moves_the_cursor() {
        let d = haetty_testkit::run_dir("orchcli-fields");
        let person = ctx(&d, Actor::person());
        exec(&person, &p(&["add", "--title", "a"]).unwrap());
        let state = read(&person).unwrap();
        let spaces = format!("a{}approved  true", " ".repeat(200));
        let fields: [fn(&mut Item, String); 7] = [
            |i, v| i.spec.title = v,
            |i, v| i.spec.repo = v,
            |i, v| i.spec.base = Base::Branch(v),
            |i, v| i.spec.brief = v,
            |i, v| i.why = v,
            |i, v| i.task = Some(v),
            |i, v| i.branch = Some(v),
        ];
        let holds = |text: &str, lines: usize, width: Option<usize>| {
            assert!(!text.chars().any(|c| c.is_control() && c != '\n'), "{text:?}");
            assert_eq!(text.split('\n').filter(|l| !l.starts_with("| ")).count(), lines, "{text}");
            assert!(width.is_none_or(|w| text.split('\n').all(|l| l.chars().count() <= w)), "{text}");
        };
        for bad in ["a\napproved  true", "a\u{1b}[2K\u{1b}[1Gapproved  true", "a\rapproved  true", &spaces] {
            for width in [None, Some(40), Some(79)] {
                for set in fields {
                    let mut s = state.clone();
                    set(&mut s.items[0], bad.to_string());
                    holds(&show_text(&s.items[0], width), 20, width);
                    holds(&approved_text(&s.items[0], width), 5, width);
                    holds(&list_text(&s, width), 1, width);
                }
                let mut s = state.clone();
                s.brake = Some(Brake { grade: Grade::Person, by: "person".into(), reason: bad.into(), at_ms: 1 });
                s.items[0].spec.title = bad.to_string();
                s.items[0].approved = false;
                holds(&list_text(&s, width), 2, width);
                let list = haetty_orch::decide::list(&s, &person.limits, 1);
                holds(&decisions_text(&list, width), list.len(), width);
                assert_eq!(list.len(), 2, "the approval and the pause");
            }
        }
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn pause_and_resume_hold_an_item_or_brake_the_queue() {
        let d = haetty_testkit::run_dir("orchcli-pause");
        let person = ctx(&d, Actor::person());
        exec(&person, &p(&["add", "--title", "a"]).unwrap());
        let (out, code) = exec(&person, &p(&["pause", "q1"]).unwrap());
        assert_eq!((out.as_str(), code), ("held q1: ready (it does not start until haetty orch resume q1)", 0));
        let (json, _) = exec(&person, &Cmd::Show { id: ItemId(1), json: true });
        assert!(json.contains(r#""held":"person""#), "{json}");
        let (out, code) = exec(&person, &p(&["resume", "q1"]).unwrap());
        assert_eq!((out.as_str(), code), ("released q1: ready", 0));
        let (out, code) = exec(&person, &p(&["pause", "--reason", "lunch"]).unwrap());
        assert_eq!(code, 0, "{out}");
        let (st, _) = exec(&person, &Cmd::Status { json: false });
        assert!(st.contains("brake: paused by person (grade person): lunch"), "{st}");
        assert!(st.contains("orch: off") && st.contains("items: 1 ready") && st.contains("runner: none"), "{st}");
        let (dec, _) = exec(&person, &Cmd::Decisions { json: true });
        assert!(dec.contains(r#""item":null,"what":"paused""#), "{dec}");
        let (out, code) = exec(&person, &Cmd::Skip(ItemId(1)));
        assert_eq!((out.as_str(), code), ("skipped q1: skipped", 0));
        let (out, code) = exec(&person, &Cmd::Requeue(ItemId(1)));
        assert_eq!(code, 1, "{out}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_status_json_has_stable_keys_and_the_limits_from_config() {
        let s = State::default();
        let mut l = Limits::default();
        l.resources.push(("gpu".into(), 1));
        assert_eq!(
            status_json(&s, &l, true, Some(Some(42))),
            r#"{"orch":"on","limits":{"active":3,"open":6,"per_hour":12,"max_attempts":3,"start_grace_s":120,"resources":{"heavy":2,"gpu":1}},"counts":{},"brake":null,"runner":42,"runner_runs":true}"#
        );
        assert!(status_json(&s, &l, true, Some(None)).ends_with(r#""runner":null,"runner_runs":true}"#));
        assert!(status_json(&s, &l, true, None).ends_with(r#""runner":null,"runner_runs":false}"#));
        assert!(status_text(&s, &l, true, Some(None)).ends_with("runner: runs (pid unknown)"));
        assert!(status_text(&s, &l, false, None)
            .contains("limits: active 3, open 6, per hour 12, max attempts 3, start grace 120 s, heavy 2, gpu 1"));
        assert_eq!(decisions_json(&[]), "[]");
        assert_eq!(list_json(&s), "[]");
        assert_eq!(list_text(&s, None), "no items");
    }

    #[test]
    fn wait_returns_on_the_wanted_status_times_out_with_124_and_an_unknown_item_is_1() {
        let d = haetty_testkit::run_dir("orchcli-wait");
        let person = ctx(&d, Actor::person());
        exec(&person, &p(&["add", "--title", "a"]).unwrap());
        let (out, code) = exec(&person, &p(&["wait", "q1", "--until", "ready", "--timeout", "1"]).unwrap());
        assert_eq!(code, 0, "{out}");
        assert!(out.starts_with("q1 is ready after "), "{out}");
        let (out, code) = exec(&person, &p(&["wait", "q1", "--until", "done", "--timeout", "0"]).unwrap());
        assert_eq!((out.as_str(), code), ("timed out after 0 s: q1 is done", 124));
        let (out, code) = exec(&person, &p(&["wait", "q9", "--timeout", "0"]).unwrap());
        assert_eq!((out.as_str(), code), ("haetty orch: q9: no such item", 1));
        let (out, code) = exec(&person, &p(&["wait", "any", "--until", "ready", "--timeout", "0"]).unwrap());
        assert_eq!(code, 124, "an item that was already ready is no news: {out}");
        let st = read(&person).unwrap();
        let mut seen = Vec::new();
        assert_eq!(wait_check(&st, None, &[], &mut seen, true), Ok(None));
        let mut later = st.clone();
        later.items[0].status = Status::Skipped;
        assert_eq!(wait_check(&later, None, &[], &mut seen, false), Ok(Some("q1: ready -> skipped".to_string())));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_slot_lease_is_taken_while_it_fits_and_given_back() {
        let d = haetty_testkit::run_dir("orchcli-slot");
        let person = ctx(&d, Actor::person());
        let me = std::process::id();
        let a = take_slot(&person, "heavy", 2, None, me).unwrap().unwrap().unwrap();
        let busy = take_slot(&person, "heavy", 1, None, me).unwrap();
        assert!(busy.unwrap_err().starts_with("heavy: 2 of 2 in use"));
        assert!(take_slot(&person, "gpu", 1, None, 12).unwrap_err().starts_with("unknown resource gpu"));
        assert!(take_slot(&person, "heavy", 3, None, 12).unwrap_err().contains("only 2 exist"));
        give_slot(&person, a).unwrap();
        give_slot(&person, a).unwrap();
        assert!(read(&person).unwrap().leases.is_empty());
        let b = take_slot(&person, "heavy", 1, None, me).unwrap().unwrap().unwrap();
        assert_eq!(read(&person).unwrap().leases.iter().map(|l| (l.id, l.pid)).collect::<Vec<_>>(), [(b, me)]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_lease_whose_process_has_ended_is_given_back_by_the_next_slot_run_without_a_runner() {
        let d = haetty_testkit::run_dir("orchcli-slot-dead");
        let person = ctx(&d, Actor::person());
        let mut gone = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let dead = gone.id();
        gone.wait().unwrap();
        take_slot(&person, "heavy", 2, None, dead).unwrap().unwrap().unwrap();
        let me = std::process::id();
        let b = take_slot(&person, "heavy", 1, None, me).unwrap().unwrap().unwrap();
        assert_eq!(read(&person).unwrap().leases.iter().map(|l| (l.id, l.pid)).collect::<Vec<_>>(), [(b, me)]);
        let (log, _) = exec(&person, &Cmd::Log { follow: false });
        assert!(log.lines().any(|l| l.contains("orch_release\t\tlease=1")), "{log}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_slot_run_inside_a_worker_whose_item_holds_the_resource_runs_at_once_without_a_second_unit() {
        let d = haetty_testkit::run_dir("orchcli-slot-own");
        let person = ctx(&d, Actor::person());
        exec(&person, &p(&["add", "--title", "a", "--needs", "heavy:2"]).unwrap());
        let cell = Cell::open(&person.dir).unwrap();
        cell.write(&Actor::Runner, 5, |_| {
            Ok(vec![Op::Starting { id: ItemId(1), token: 1, host: "local".into(), at_ms: 5 }])
        })
        .unwrap();
        let me = std::process::id();
        assert_eq!(take_slot(&person, "heavy", 1, Some(ItemId(1)), me).unwrap(), Ok(None));
        assert_eq!(take_slot(&person, "heavy", 2, Some(ItemId(1)), me).unwrap(), Ok(None));
        assert!(take_slot(&person, "heavy", 1, None, me).unwrap().is_err(), "the item's 2 units fill heavy");
        assert!(read(&person).unwrap().leases.is_empty());
        let s = read(&person).unwrap();
        assert!(!covered(&s, Some(ItemId(1)), "gpu", 1) && !covered(&s, Some(ItemId(1)), "heavy", 3));
        assert!(!covered(&s, Some(ItemId(7)), "heavy", 1) && !covered(&s, None, "heavy", 1));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_item_json_shape_is_stable() {
        let mut st = State::default();
        let mut spec = Spec::new("t \"q\"");
        spec.after = vec![ItemId(1)];
        spec.needs = vec![Need { resource: "heavy".into(), units: 2 }];
        st.items.push(Item {
            id: ItemId(2),
            spec,
            by: "person".into(),
            by_grade: Grade::Person,
            status: Status::Running,
            added_ms: 5,
            since_ms: 9,
            attempts: 1,
            token: Some(1),
            task: Some("t4".into()),
            branch: Some("task/t4-x".into()),
            host_used: Some("local".into()),
            why: String::new(),
            approved: true,
            held: Some(Grade::Plan),
            version: 3,
        });
        assert_eq!(
            item_json(&st.items[0]),
            r#"{"id":"q2","title":"t \"q\"","status":"running","approved":true,"version":3,"held":"plan","after":["q1"],"needs":[{"resource":"heavy","units":2}],"priority":0,"accept":"auto","start":"run","attempts":1,"task":"t4","branch":"task/t4-x","why":"","since_ms":9,"by":"person","grade":"person","repo":"","base":"main","brief":"","brief_text":"","host":"local","added_ms":5}"#
        );
        let dec = Decision {
            item: Some(ItemId(2)),
            what: decide::APPROVE,
            since_ms: 5,
            action: decide::APPROVE_ACTION,
            detail: "x".into(),
        };
        assert_eq!(
            decisions_json(&[dec]),
            r#"[{"item":"q2","what":"approve","since_ms":5,"action":"approve it: haetty orch show q2, then haetty orch approve q2 --seen VERSION","detail":"x"}]"#
        );
    }
}
