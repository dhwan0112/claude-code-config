use std::time::{Duration, Instant};

use haetty_cc::orch::WorkerState;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{rgb, Attention, CreateSpec, Grid};
use haetty_proto::{Client, ConnectError, Role, SessionInfo, SessionState};

use crate::cli::json_str;
use crate::tasks::{self, Task};

pub fn task_session<'a>(t: &Task, list: &'a [SessionInfo]) -> Option<&'a SessionInfo> {
    let mut mine: Vec<&SessionInfo> = list.iter().filter(|s| t.owns(&crate::app::osc7_path(&s.cwd), &s.id)).collect();
    mine.sort_by_key(|s| (s.state != SessionState::Running, std::cmp::Reverse(s.created_ms)));
    mine.first().copied()
}

pub fn task_state(s: Option<&SessionInfo>) -> WorkerState {
    let alive = s.is_some_and(|s| s.state == SessionState::Running);
    WorkerState::of(alive, s.is_some_and(|s| s.busy), s.and_then(|s| s.report.as_ref()))
        .with_background(alive, s.map_or(0, |s| s.background))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub branch: String,
    pub worktree: String,
    pub session: Option<String>,
    pub state: WorkerState,
    pub attention: Attention,
    pub detached: bool,
}

impl Row {
    pub fn word(&self) -> &'static str {
        if self.attention == Attention::Ask {
            "asks"
        } else {
            self.state.key()
        }
    }
}

pub fn rows(tasks: &[Task], list: &[SessionInfo]) -> Vec<Row> {
    tasks
        .iter()
        .map(|t| {
            let s = task_session(t, list);
            let running = s.is_some_and(|s| s.state == SessionState::Running);
            Row {
                id: t.id.clone(),
                title: t.title.clone(),
                branch: t.branch.clone(),
                worktree: t.worktree.clone(),
                session: s.map(|s| s.id.clone()),
                state: task_state(s),
                attention: if running { s.map_or(Attention::None, |s| s.attention) } else { Attention::None },
                detached: running && s.is_some_and(|s| s.attached == 0),
            }
        })
        .collect()
}

pub const WORDS: &[&str] = &["running", "verified", "blocked", "needs_review", "no_report", "background", "asks"];

fn text(rows: &[Row]) -> String {
    if rows.is_empty() {
        return "no tasks".into();
    }
    let w = rows.iter().map(|r| r.id.len()).max().unwrap_or(2);
    rows.iter()
        .map(|r| {
            format!(
                "{:<w$}  {:<12}  {:<9}  {}{}",
                r.id,
                r.word(),
                r.session.as_deref().unwrap_or("-"),
                r.title,
                if r.detached { "  (detached)" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn json(rows: &[Row]) -> String {
    let items: Vec<String> = rows
        .iter()
        .map(|r| {
            format!(
                r#"{{"id":{},"state":{},"session":{},"detached":{},"title":{},"branch":{},"worktree":{}}}"#,
                json_str(&r.id),
                json_str(r.word()),
                r.session.as_deref().map_or("null".into(), json_str),
                r.detached,
                json_str(&r.title),
                json_str(&r.branch),
                json_str(&r.worktree)
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

pub(crate) fn sessions(name: &str) -> Result<Vec<SessionInfo>, String> {
    sessions_if_running(name).map(Option::unwrap_or_default)
}

pub(crate) fn sessions_if_running(name: &str) -> Result<Option<Vec<SessionInfo>>, String> {
    let ep = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    match Client::connect(&ep, Role::Observe, name) {
        Ok(c) => c.list_sessions().map(Some).map_err(|e| e.to_string()),
        Err(ConnectError::NotRunning) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn workers(as_json: bool) -> (String, i32) {
    match sessions("workers") {
        Ok(list) => {
            let r = rows(&tasks::load_all(&tasks::dir()), &list);
            (if as_json { json(&r) } else { text(&r) }, 0)
        }
        Err(e) => (format!("haetty workers: {e}"), 1),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerWait {
    pub task: Option<String>,
    pub until: Vec<String>,
    pub host: Option<String>,
}

impl WorkerWait {
    pub fn parse(args: &[&str]) -> Option<WorkerWait> {
        let (task, rest) = match args {
            ["any", rest @ ..] => (None, rest),
            [t, rest @ ..] if !t.starts_with('-') => (Some(t.to_string()), rest),
            _ => return None,
        };
        let (mut until, mut host) = (vec![], None);
        let mut it = rest.iter();
        while let Some(flag) = it.next() {
            match (*flag, it.next()) {
                ("--until", Some(list)) if until.is_empty() => until = list.split(',').map(str::to_string).collect(),
                ("--host", Some(h)) if host.is_none() && crate::hostrun::host_ok(h) => host = Some(h.to_string()),
                _ => return None,
            }
        }
        until.iter().all(|w| WORDS.contains(&w.as_str())).then_some(WorkerWait { task, until, host })
    }

    pub fn describe(&self) -> String {
        let who = self.task.as_deref().map_or("a worker".to_string(), |t| format!("worker {t}"));
        match self.until.as_slice() {
            [] => format!("{who} changes state"),
            u => format!("{who} is {}", u.join(" or ")),
        }
    }

    pub fn check(&self, rows: &[Row], seen: &mut Vec<(String, &'static str)>) -> Result<Option<String>, String> {
        let watched: Vec<&Row> = rows.iter().filter(|r| self.task.as_ref().is_none_or(|t| *t == r.id)).collect();
        if let (Some(t), true) = (&self.task, watched.is_empty()) {
            return Err(format!("no task {t}"));
        }
        for r in watched {
            let now = r.word();
            if self.until.iter().any(|u| u == now) {
                return Ok(Some(format!("{} is {now}", r.id)));
            }
            match seen.iter_mut().find(|(id, _)| *id == r.id) {
                None => seen.push((r.id.clone(), now)),
                Some((_, was)) if *was != now && self.until.is_empty() => {
                    return Ok(Some(format!("{}: {was} -> {now}", r.id)));
                }
                Some((_, was)) => *was = now,
            }
        }
        Ok(None)
    }
}

pub fn wait_worker(w: &WorkerWait, timeout: Duration) -> (String, i32) {
    if let Some(h) = &w.host {
        return crate::hostrun::wait_worker(w, h, timeout);
    }
    let t0 = Instant::now();
    let mut seen = vec![];
    loop {
        let list = match sessions("wait") {
            Ok(l) => l,
            Err(e) => return (format!("haetty wait: {e}"), 1),
        };
        match w.check(&rows(&tasks::load_all(&tasks::dir()), &list), &mut seen) {
            Ok(Some(line)) => return (format!("{line} after {:.1} s", t0.elapsed().as_secs_f64()), 0),
            Ok(None) => {}
            Err(e) => return (format!("haetty wait: {e}"), 1),
        }
        let left = timeout.saturating_sub(t0.elapsed());
        if left.is_zero() {
            return (format!("timed out after {} s: {}", timeout.as_secs(), w.describe()), crate::wait::EXIT_TIMEOUT);
        }
        std::thread::sleep(Duration::from_secs(1).min(left));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewTask {
    pub draft: tasks::Draft,
    pub brief: Option<String>,
    pub repo: Option<String>,
    pub base: Option<String>,
    pub json: bool,
    pub parent: Option<String>,
    pub host: Option<String>,
    pub coordinator: Option<String>,
    pub dry_run: bool,
}

pub const TASK_USAGE: &str = "usage: haetty task new --title TEXT [--brief FILE|-] [--scope TEXT] [--related TEXT] \
     [--model MODEL] [--effort LEVEL] [--repo DIR] [--base BRANCH] [--host HOST|any:HOST,HOST|auto] [--dry-run] [--json]";

pub fn parse_task(args: &[String]) -> Result<NewTask, String> {
    let Some((first, rest)) = args.split_first() else { return Err(TASK_USAGE.into()) };
    if first != "new" {
        return Err(TASK_USAGE.into());
    }
    let mut n = NewTask::default();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        if a == "--json" {
            n.json = true;
            continue;
        }
        if a == "--dry-run" {
            n.dry_run = true;
            continue;
        }
        let v = it.next().ok_or_else(|| format!("{a} needs a value\n{TASK_USAGE}"))?.clone();
        match a.as_str() {
            "--title" => n.draft.title = v,
            "--brief" => n.brief = Some(v),
            "--scope" => n.draft.scope = v,
            "--related" => n.draft.related = v,
            "--model" => n.draft.model = v,
            "--effort" => n.draft.effort = v,
            "--repo" => n.repo = Some(v),
            "--base" => n.base = Some(v),
            "--host" if crate::dispatch::parse_spec(&v).is_some() => n.host = Some(v),
            "--coordinator" if haetty_cc::msg::parse_address(&v).is_ok_and(|a| a.host.is_some()) => {
                n.coordinator = Some(v)
            }
            _ => return Err(TASK_USAGE.into()),
        }
    }
    if n.draft.title.trim().is_empty() {
        return Err(format!("a task needs --title\n{TASK_USAGE}"));
    }
    if n.dry_run && !n.host.as_deref().is_some_and(crate::dispatch::chooses) {
        return Err(format!("--dry-run needs --host any:HOST,HOST or --host auto\n{TASK_USAGE}"));
    }
    Ok(n)
}

const MAX_BRIEF: u64 = 64 << 10;

pub(crate) fn read_brief(path: &str) -> Result<String, String> {
    use std::io::Read as _;
    let mut s = String::new();
    let r = if path == "-" {
        std::io::stdin().take(MAX_BRIEF + 1).read_to_string(&mut s)
    } else {
        std::fs::File::open(path).and_then(|f| f.take(MAX_BRIEF + 1).read_to_string(&mut s))
    };
    r.map_err(|e| format!("{path}: {e}"))?;
    if s.len() as u64 > MAX_BRIEF {
        return Err(format!("{path}: longer than {} KiB", MAX_BRIEF >> 10));
    }
    Ok(s)
}

pub fn worker_env(inherited: Vec<(String, String)>, saving: bool) -> Vec<(String, String)> {
    use haetty_cc::proxy;
    let dir = inherited.iter().find(|(k, _)| k == proxy::DIR_ENV).map(|(_, v)| v.clone());
    let is_path = |name: &str| if cfg!(windows) { name.eq_ignore_ascii_case("PATH") } else { name == "PATH" };
    let drop = [proxy::DIR_ENV, proxy::SETTINGS_ENV, proxy::PROXIED_ENV, haetty_proto::product::SESSION_ENV];
    let env = inherited
        .into_iter()
        .filter(|(k, _)| !drop.contains(&k.as_str()))
        .map(|(k, v)| match &dir {
            Some(d) if is_path(&k) => {
                let kept: Vec<_> =
                    std::env::split_paths(&v).filter(|p| !haetty_proto::paths::same_folder_spelling(p, d)).collect();
                let joined = std::env::join_paths(kept).map_or(v, |j| j.to_string_lossy().into_owned());
                (k, joined)
            }
            _ => (k, v),
        })
        .collect();
    crate::config::child_env(env, saving)
}

pub fn task_new(n: &NewTask) -> (String, i32) {
    if let Some(h) = &n.host {
        return crate::hostrun::task_new(n, h);
    }
    match make(n) {
        Ok((t, sid, observable)) => {
            if n.json {
                return (
                    format!(
                        r#"{{"id":{},"branch":{},"worktree":{},"session":{},"observable":{observable}}}"#,
                        json_str(&t.id),
                        json_str(&t.branch),
                        json_str(&t.worktree),
                        json_str(&sid)
                    ),
                    0,
                );
            }
            (
                format!(
                    "{} on {} in {}: session {sid}, detached (the person opens it: the task in the sidebar's Workers, \
                     or \"Attach detached sessions\")",
                    t.id, t.branch, t.worktree
                ),
                0,
            )
        }
        Err(e) => (format!("haetty task: {e}"), 1),
    }
}

pub fn make(n: &NewTask) -> Result<(Task, String, bool), String> {
    let mut draft = n.draft.clone();
    if let Some(b) = &n.brief {
        draft.description = read_brief(b)?;
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let repo = n.repo.clone().unwrap_or_else(|| cwd.to_string_lossy().into_owned());
    let base = match &n.base {
        Some(b) => b.clone(),
        None => crate::gitview::repo_branch(std::path::Path::new(&repo))
            .and_then(|r| r.split_once(':').map(|x| x.1.to_string()))
            .ok_or_else(|| format!("{repo}: no current branch; give --base"))?,
    };
    let (cfg, _) = crate::config::reread(&[]);
    let words: Vec<String> = cfg.worker_words();
    let (program, base_args) = words.split_first().ok_or("worker-command is empty")?;
    if let Some(note) = crate::config::worker_words_note(&words) {
        eprintln!("haetty: {note}");
    }
    let ep = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    let client = match Client::connect(&ep, Role::Control, "task") {
        Ok(c) => c,
        Err(ConnectError::NotRunning) => return Err("no haetty daemon runs: open haetty first".into()),
        Err(e) => return Err(e.to_string()),
    };
    let parent = n.parent.clone().or_else(|| {
        let own = std::env::var(haetty_proto::product::SESSION_ENV).ok()?;
        client.list_sessions().ok()?.iter().any(|s| s.id == own).then_some(own)
    });
    let mut t = tasks::create(&tasks::dir(), &draft, &repo, &base)?;
    log::info!("orchestrator: task {} made from the command line (worktree and branch created)", t.id);
    if let Some(p) = &parent {
        t.parent = p.clone();
        tasks::save(&tasks::dir(), &t).map_err(|e| e.to_string())?;
    }
    let mut args = tasks::worker_args(base_args, &t);
    args.push(tasks::prompt(&t));
    let (spec, observe) = spec(&cfg, program, args, &t.worktree, n.coordinator.as_deref().or(parent.as_deref()));
    let sid = client.create(spec).map_err(|e| format!("task {} made, worker not started: {e}", t.id))?;
    let observable = observe && client.set_observable(&sid, true).is_ok();
    client.disconnect();
    Ok((t, sid, observable))
}

pub fn spec(
    cfg: &crate::config::Config,
    program: &str,
    args: Vec<String>,
    folder: &str,
    coordinator: Option<&str>,
) -> (CreateSpec, bool) {
    let (theme, _) = cfg.resolve_theme(&haetty_proto::paths::config_dir());
    let inherited: Vec<(String, String)> =
        std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
    let mut env = worker_env(inherited, cfg.saving_mode && haetty_cc::settings::is_claude(program));
    env.retain(|(k, _)| k != crate::msgcli::COORDINATOR_ENV);
    if let Some(c) = coordinator {
        env.push((crate::msgcli::COORDINATOR_ENV.into(), c.into()));
    }
    let spec = CreateSpec {
        program: program.into(),
        args,
        cwd: Some(folder.into()),
        env,
        size: Grid { cols: 120, rows: 36, cell_width: 0, cell_height: 0 },
        scrollback_limit: cfg.scrollback_limit as u64,
        default_fg: rgb(theme.foreground),
        default_bg: rgb(theme.background),
        palette: theme.palette.iter().map(|c| rgb(*c)).collect(),
        cursor_color: theme.cursor_color.map(rgb),
        claude_integration: cfg.claude_integration,
        shell_integration: false,
        ide_integration: false,
        program_status: false,
        engine: cfg.engine.name().into(),
    };
    (spec, cfg.observe_workers)
}

pub const WINDOW_ENV: &str = "HAETTY_WINDOW";
pub const OWNER_ENV: &str = "HAETTY_WINDOW_OWNER";

pub fn open_window(sid: &str) -> Result<(), String> {
    let dir = crate::tabsets::dir();
    if crate::tabsets::open_rows(&dir, crate::tabsets::LAST, &crate::tabsets::alive).is_empty() {
        let exe = haetty_proto::product::exe_path();
        return start_window(window_command(&exe, None, Some(sid)))
            .map(|_| ())
            .map_err(|e| format!("a new window did not start: {e}"));
    }
    let id = crate::tabsets::reserve_window(&dir, crate::tabsets::LAST, std::process::id(), &crate::tabsets::alive)
        .map_err(|e| format!("a new window did not start: {e}"))?;
    open_window_in(&id, Some(sid)).inspect_err(|_| {
        if let Err(e) = crate::tabsets::drop_window(&dir, crate::tabsets::LAST, &id) {
            log::warn!("tab set last: window {id} not dropped: {e}");
        }
    })
}

pub fn open_window_in(id: &str, sid: Option<&str>) -> Result<(), String> {
    let exe = haetty_proto::product::exe_path();
    let child =
        start_window(window_command(&exe, Some(id), sid)).map_err(|e| format!("a new window did not start: {e}"))?;
    let own = std::process::id();
    if let Err(e) =
        crate::tabsets::update_row(&crate::tabsets::dir(), crate::tabsets::LAST, id, own, &mut |r| r.pid = child)
    {
        log::warn!("tab set last: window {id} stays reserved by this process: {e}");
    }
    Ok(())
}

fn window_command(exe: &std::path::Path, id: Option<&str>, sid: Option<&str>) -> std::process::Command {
    let mut c = std::process::Command::new(exe);
    c.arg("gui")
        .env_remove(haetty_proto::product::SESSION_ENV)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    match id {
        Some(id) => c.env(WINDOW_ENV, id).env(OWNER_ENV, std::process::id().to_string()),
        None => c.env_remove(WINDOW_ENV).env_remove(OWNER_ENV),
    };
    match sid {
        Some(sid) => c.env(crate::msgcli::ATTACH_ENV, sid),
        None => c.env_remove(crate::msgcli::ATTACH_ENV),
    };
    c
}

fn start_window(mut c: std::process::Command) -> std::io::Result<u32> {
    #[cfg(windows)]
    haetty_proto::client::keep_standard_handles();
    haetty_core::SpawnSerial::spawn_serial(&mut c).map(|child| child.id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::WorkerReport;

    fn sess(id: &str, cwd: &str, attached: u32) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            program: "claude".into(),
            title: String::new(),
            cwd: cwd.into(),
            state: SessionState::Running,
            created_ms: 1,
            pid: None,
            cols: 80,
            rows: 24,
            args: vec![],
            attached,
            claude_session: String::new(),
            attention: Attention::None,
            busy: false,
            turns: 0,
            background: 0,
            report: None,
            observable: false,
            scrollback: 0,
            messages: Default::default(),
            pty: String::new(),
            program_mark: None,
            program_conversation: String::new(),
        }
    }

    fn task(id: &str, wt: &str) -> Task {
        Task { id: id.into(), title: format!("title {id}"), worktree: wt.into(), ..Default::default() }
    }

    #[test]
    fn one_line_per_worker_with_report_spellings() {
        let tasks = [task("t1", "/w/t1"), task("t2", "/w/t2"), task("t3", "/w/t3")];
        let mut a = sess("s-1", "/w/t1", 1);
        a.report = Some(WorkerReport { status: "needs_review".into(), ..Default::default() });
        let mut b = sess("s-2", "/w/t2/", 0);
        b.attention = Attention::Ask;
        let r = rows(&tasks, &[a, b]);
        assert_eq!(r.iter().map(Row::word).collect::<Vec<_>>(), ["needs_review", "asks", "no_report"]);
        assert_eq!((r[1].detached, r[2].session.as_deref()), (true, None));
        let t = text(&r);
        assert_eq!(t.lines().count(), 3);
        assert!(t.lines().nth(1).unwrap().ends_with("title t2  (detached)"), "{t}");
        let j = json(&r);
        assert!(j.contains(r#""id":"t1","state":"needs_review","session":"s-1","detached":false"#), "{j}");
        assert!(j.contains(r#""id":"t3","state":"no_report","session":null"#), "{j}");
    }

    #[test]
    fn a_wait_ends_at_a_change_or_a_named_state() {
        let row = |id: &str, s: WorkerState| Row {
            id: id.into(),
            title: String::new(),
            branch: String::new(),
            worktree: String::new(),
            session: None,
            state: s,
            attention: Attention::None,
            detached: false,
        };
        let any = WorkerWait::parse(&["any"]).unwrap();
        let mut seen = vec![];
        assert_eq!(any.check(&[row("t1", WorkerState::Running)], &mut seen), Ok(None));
        let new = [row("t1", WorkerState::Running), row("t2", WorkerState::NoReport)];
        assert_eq!(any.check(&new, &mut seen), Ok(None), "a new task is not a change");
        let done = [row("t1", WorkerState::Running), row("t2", WorkerState::Background)];
        assert_eq!(any.check(&done, &mut seen), Ok(Some("t2: no_report -> background".into())));
        let until = WorkerWait::parse(&["t1", "--until", "verified,blocked"]).unwrap();
        let mut seen = vec![];
        assert_eq!(until.check(&[row("t1", WorkerState::NeedsReview)], &mut seen), Ok(None));
        assert_eq!(until.check(&[row("t1", WorkerState::Blocked)], &mut seen), Ok(Some("t1 is blocked".into())));
        assert_eq!(until.check(&[], &mut seen), Err("no task t1".into()));
        assert!(WorkerWait::parse(&["t1", "--until", "done"]).is_none());
        assert!(WorkerWait::parse(&[]).is_none());
    }

    #[test]
    fn task_new_arguments() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let n = parse_task(&v(&["new", "--title", "Fix", "--brief", "-", "--model", "haiku", "--json"])).unwrap();
        assert_eq!(
            (n.draft.title.as_str(), n.brief.as_deref(), n.draft.model.as_str(), n.json),
            ("Fix", Some("-"), "haiku", true)
        );
        assert!(parse_task(&v(&["new"])).is_err());
        assert!(parse_task(&v(&["new", "--title"])).is_err());
        assert!(parse_task(&v(&["list"])).is_err());
        assert!(parse_task(&v(&["new", "--title", "x", "--force", "y"])).is_err());
    }

    #[test]
    fn task_new_may_name_a_pool_and_a_dry_run_needs_one() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let n = parse_task(&v(&["new", "--title", "x", "--host", "any:pauli,dirac", "--dry-run"])).unwrap();
        assert_eq!((n.host.as_deref(), n.dry_run), (Some("any:pauli,dirac"), true));
        assert!(parse_task(&v(&["new", "--title", "x", "--host", "pauli"])).is_ok());
        let auto = parse_task(&v(&["new", "--title", "x", "--host", "auto", "--dry-run"])).unwrap();
        assert_eq!((auto.host.as_deref(), auto.dry_run), (Some("auto"), true));
        for bad in [
            &["--dry-run"][..],
            &["--host", "pauli", "--dry-run"],
            &["--host", "any:a,", "--dry-run"],
            &["--host", "any"],
            &["--host", "any:a b"],
        ] {
            let mut a = v(&["new", "--title", "x"]);
            a.extend(v(bad));
            assert!(parse_task(&a).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_worker_does_not_inherit_the_coordinators_claude() {
        let p = |a: &[&str]| std::env::join_paths(a).unwrap().to_string_lossy().into_owned();
        let env = vec![
            ("PATH".to_string(), p(&["/run/h/bin", "/usr/bin"])),
            (haetty_cc::proxy::DIR_ENV.to_string(), "/run/h/bin".to_string()),
            (haetty_cc::proxy::SETTINGS_ENV.to_string(), "/run/h/settings-1.json".to_string()),
            (haetty_proto::product::SESSION_ENV.to_string(), "s-1".to_string()),
            ("CLAUDECODE".to_string(), "1".to_string()),
            ("LANG".to_string(), "C".to_string()),
        ];
        let out = worker_env(env, false);
        assert_eq!(out, vec![("PATH".to_string(), p(&["/usr/bin"])), ("LANG".to_string(), "C".to_string())]);
    }

    #[cfg(windows)]
    #[test]
    fn the_worker_loses_the_coordinators_claude_as_windows_spells_the_variable_and_the_folder() {
        let proxy = r"C:\Users\u\AppData\Local\haetty\run\bin";
        for (name, entry) in [
            ("Path", proxy.to_string()),
            ("PATH", proxy.to_ascii_uppercase()),
            ("path", format!(r"{proxy}\")),
            ("Path", proxy.replace('\\', "/")),
        ] {
            let env = vec![
                (name.to_string(), format!(r"{entry};C:\Windows\System32;C:\Tools")),
                (haetty_cc::proxy::DIR_ENV.to_string(), proxy.to_string()),
                ("CLAUDECODE".to_string(), "1".to_string()),
            ];
            let out = worker_env(env, false);
            assert_eq!(out, vec![(name.to_string(), r"C:\Windows\System32;C:\Tools".to_string())], "{name}={entry}");
        }
    }

    #[test]
    fn a_new_window_is_this_program_started_for_one_session() {
        use std::ffi::OsStr;
        let exe = std::path::Path::new(if cfg!(windows) {
            r"C:\새 폴더 a\haetty.exe"
        } else {
            "/opt/새 폴더 a/haetty"
        });
        let c = window_command(exe, Some("w2"), Some("s-7"));
        assert_eq!(c.get_program(), exe.as_os_str());
        assert_eq!(c.get_args().collect::<Vec<_>>(), ["gui"]);
        let mut env: Vec<_> = c.get_envs().collect();
        env.sort();
        assert_eq!(
            env,
            [
                (OsStr::new(crate::msgcli::ATTACH_ENV), Some(OsStr::new("s-7"))),
                (OsStr::new(haetty_proto::product::SESSION_ENV), None),
                (OsStr::new(WINDOW_ENV), Some(OsStr::new("w2"))),
                (OsStr::new(OWNER_ENV), Some(OsStr::new(&std::process::id().to_string())))
            ]
        );
    }

    #[test]
    fn a_window_for_one_session_outside_the_set_gets_no_window_id() {
        use std::ffi::OsStr;
        let c = window_command(std::path::Path::new("/opt/haetty"), None, Some("s-7"));
        let mut env: Vec<_> = c.get_envs().collect();
        env.sort();
        assert_eq!(
            env,
            [
                (OsStr::new(crate::msgcli::ATTACH_ENV), Some(OsStr::new("s-7"))),
                (OsStr::new(haetty_proto::product::SESSION_ENV), None),
                (OsStr::new(WINDOW_ENV), None),
                (OsStr::new(OWNER_ENV), None)
            ]
        );
    }

    #[test]
    fn a_window_of_the_set_without_a_session_is_started_with_its_id_only() {
        use std::ffi::OsStr;
        let exe = std::path::Path::new("/opt/haetty");
        let c = window_command(exe, Some("w13"), None);
        assert_eq!(c.get_args().collect::<Vec<_>>(), ["gui"]);
        let mut env: Vec<_> = c.get_envs().collect();
        env.sort();
        assert_eq!(
            env,
            [
                (OsStr::new(crate::msgcli::ATTACH_ENV), None),
                (OsStr::new(haetty_proto::product::SESSION_ENV), None),
                (OsStr::new(WINDOW_ENV), Some(OsStr::new("w13"))),
                (OsStr::new(OWNER_ENV), Some(OsStr::new(&std::process::id().to_string())))
            ]
        );
    }

    #[cfg(windows)]
    const REPORT: &str = "HAETTY_TEST_EXE_REPORT";

    #[cfg(windows)]
    fn image_file() -> String {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn QueryFullProcessImageNameW(
                process: *mut core::ffi::c_void,
                flags: u32,
                name: *mut u16,
                size: *mut u32,
            ) -> i32;
        }
        let mut name = vec![0u16; 4096];
        let mut size = name.len() as u32;
        // SAFETY: a plain Win32 call on this process; `size` is the buffer's length in characters.
        let ok = unsafe { QueryFullProcessImageNameW(GetCurrentProcess(), 0, name.as_mut_ptr(), &mut size) };
        if ok == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&name[..size as usize])
    }

    #[cfg(windows)]
    #[test]
    fn reports_its_own_executable() {
        let Some(report) = std::env::var_os(REPORT) else { return };
        let report = std::path::PathBuf::from(report);
        let facts = || {
            let own = std::env::current_exe().unwrap();
            let exe = haetty_proto::product::exe_path();
            [
                own.display().to_string(),
                exe.display().to_string(),
                window_command(&exe, Some("w2"), Some("s-7")).get_program().to_string_lossy().into_owned(),
                crate::mcp::server_exe(&exe).display().to_string(),
                image_file(),
                std::fs::canonicalize(&own).map(|p| p.display().to_string()).unwrap_or_default(),
            ]
            .join("\n")
        };
        std::fs::write(report.with_extension("1"), facts()).unwrap();
        let end = Instant::now() + Duration::from_secs(30);
        while !report.with_extension("go").exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::fs::write(report.with_extension("2"), facts()).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_haetty_started_through_the_install_s_junction_names_the_junction() {
        let dir = haetty_testkit::run_dir("exe-junction");
        let opt = dir.join("Programs 폴더").join("haetty");
        let (v1, v2, link) = (opt.join("0.0.1-aaaa"), opt.join("0.0.2-bbbb"), opt.join("current"));
        let own = std::env::current_exe().unwrap();
        for v in [&v1, &v2] {
            std::fs::create_dir_all(v).unwrap();
            if std::fs::hard_link(&own, v.join("haetty.exe")).is_err() {
                std::fs::copy(&own, v.join("haetty.exe")).unwrap();
            }
        }
        haetty_update::layout::junction::create(&v1, &link).unwrap();
        let run = |program: std::path::PathBuf, report: &std::path::Path| {
            std::process::Command::new(program)
                .args(["--exact", "coord::tests::reports_its_own_executable", "--nocapture"])
                .env(REPORT, report)
                .env("PATH", &link)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap()
        };
        let read = |file: std::path::PathBuf| {
            let end = Instant::now() + Duration::from_secs(30);
            loop {
                match std::fs::read_to_string(&file) {
                    Ok(t) if t.lines().count() == 6 => return t.lines().map(str::to_string).collect::<Vec<_>>(),
                    _ => assert!(Instant::now() < end, "{} was not written", file.display()),
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let through = link.join("haetty.exe").display().to_string();
        let file = |v: &std::path::Path| v.join("haetty.exe").display().to_string();

        let report = dir.join("through-the-junction");
        let mut child = run(link.join("haetty.exe"), &report);
        let before = read(report.with_extension("1"));
        std::fs::remove_dir(&link).unwrap();
        haetty_update::layout::junction::create(&v2, &link).unwrap();
        std::fs::write(report.with_extension("go"), "x").unwrap();
        let after = read(report.with_extension("2"));
        assert!(child.wait().unwrap().success());
        for (when, facts) in [("started", &before), ("after the update moved the junction", &after)] {
            assert_eq!(facts[0], through, "{when}: current_exe() is the path it was started by: {facts:?}");
            assert_eq!(facts[1], through, "{when}: exe_path(): {facts:?}");
            assert_eq!(facts[2], through, "{when}: the program of a new window: {facts:?}");
            assert_eq!(facts[3], through, "{when}: the program `mcp install` registers, found on PATH: {facts:?}");
            assert_eq!(facts[4], file(&v1), "{when}: Windows knows the version's file it runs: {facts:?}");
        }
        assert_eq!(before[5], format!(r"\\?\{}", file(&v1)), "the junction led to the first version: {before:?}");
        assert_eq!(after[5], format!(r"\\?\{}", file(&v2)), "and leads to the next one now: {after:?}");

        let report = dir.join("by-a-verbatim-path");
        std::fs::write(report.with_extension("go"), "x").unwrap();
        let verbatim = format!(r"\\?\{}", file(&v1));
        assert!(run(std::path::PathBuf::from(&verbatim), &report).wait().unwrap().success());
        let facts = read(report.with_extension("2"));
        assert_eq!(
            facts[0],
            file(&v1),
            "started by a path with the long-path prefix, it has the path without: {facts:?}"
        );
        assert_eq!(facts[2], file(&v1), "{facts:?}");
        haetty_testkit::remove_dir_all(&dir);
    }

    const STAND_IN: &str = "HAETTY_TEST_WINDOW_STAND_IN";

    #[cfg(unix)]
    fn stand_in(folder: &std::path::Path, started: &std::path::Path, ended: &std::path::Path) -> std::path::PathBuf {
        let exe = folder.join("haetty");
        let script = format!(
            "#!/bin/sh\nprintf '%s|%s|%s' \"$*\" \"$HAETTY_ATTACH\" \"${{HAETTY_SESSION_ID-}}\" > '{}'\nsleep 4\n: > '{}'\n",
            started.display(),
            ended.display()
        );
        haetty_testkit::executable_script(&exe, script);
        exe
    }

    #[cfg(windows)]
    fn stand_in(folder: &std::path::Path, started: &std::path::Path, ended: &std::path::Path) -> std::path::PathBuf {
        let exe = folder.join("haetty.exe");
        haetty_testkit::fake::named(
            &exe,
            &format!(
                "[IO.File]::WriteAllText('{}', ($args -join ' ') + '|' + $env:HAETTY_ATTACH + '|' + $env:HAETTY_SESSION_ID)\n\
                 Start-Sleep 4\n\
                 [IO.File]::WriteAllText('{}', 'x')\n",
                started.display(),
                ended.display()
            ),
        );
        exe
    }

    #[test]
    fn starts_the_stand_in_for_a_window() {
        let Some(exe) = std::env::var_os(STAND_IN) else { return };
        start_window(window_command(std::path::Path::new(&exe), Some("w2"), Some("s-7"))).unwrap();
    }

    #[test]
    fn the_reader_of_the_command_that_opens_a_window_does_not_wait_for_the_window() {
        use std::io::Read as _;
        use std::process::Stdio;
        let dir = haetty_testkit::run_dir("new-window");
        let folder = dir.join("새 창 a");
        std::fs::create_dir_all(&folder).unwrap();
        let (started, ended) = (dir.join("started.txt"), dir.join("ended.txt"));
        let exe = stand_in(&folder, &started, &ended);
        let mut starter = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "coord::tests::starts_the_stand_in_for_a_window", "--nocapture"])
            .env(STAND_IN, &exe)
            .env(haetty_proto::product::SESSION_ENV, "s-1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut out = String::new();
        starter.stdout.take().unwrap().read_to_string(&mut out).unwrap();
        let window_still_open = !ended.exists();
        assert!(starter.wait().unwrap().success(), "{out}");
        let end = Instant::now() + Duration::from_secs(30);
        while !ended.exists() {
            assert!(Instant::now() < end, "the stand-in did not run: {out}");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(window_still_open, "the command's output ended only when the window did");
        assert_eq!(std::fs::read_to_string(&started).unwrap(), "gui|s-7|", "its arguments, its session, not ours");
        haetty_testkit::remove_dir_all(&dir);
    }
}
