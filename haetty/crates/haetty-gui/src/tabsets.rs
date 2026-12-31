use std::io;
use std::path::{Path, PathBuf};

use haetty_proto::wire::{ProgramKind, SessionInfo, SessionState};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedTab {
    pub name: String,
    pub cwd: String,
    pub program: String,
    pub args: Vec<String>,
    pub claude_session: String,
    pub active: bool,
    pub custom: bool,
    pub claude_args: Vec<String>,
    pub host: String,
    pub remote_id: String,
    pub ts: String,
    pub pane: u8,
    pub width: Option<u16>,
    pub agent: String,
    pub conversation: String,
}

pub const CLOSED: &str = "closed";
pub const CLOSED_MAX: usize = 20;

pub fn push_closed(dir: &Path, tab: SavedTab) -> io::Result<()> {
    let _l = lock(dir)?;
    push_closed_in(dir, tab)
}

fn push_closed_in(dir: &Path, mut tab: SavedTab) -> io::Result<()> {
    tab.active = false;
    let mut v = load(dir, CLOSED).unwrap_or_default();
    v.retain(|t| tab.claude_session.is_empty() || t.claude_session != tab.claude_session);
    v.insert(0, tab);
    v.truncate(CLOSED_MAX);
    save(dir, CLOSED, &v)
}

pub fn remove_closed(dir: &Path, tab: &SavedTab) -> io::Result<()> {
    let _l = lock(dir)?;
    let mut v = load(dir, CLOSED).unwrap_or_default();
    if let Some(i) = v.iter().position(|t| t == tab) {
        v.remove(i);
        save(dir, CLOSED, &v)?;
    }
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

pub fn dir() -> PathBuf {
    haetty_proto::paths::state_dir().join("tabs")
}

pub fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.tsv"))
}

#[cfg(test)]
pub fn format(name: &str, tabs: &[SavedTab]) -> String {
    format_with(name, tabs, None)
}

const COLUMNS: &str = "name, folder, program, args (U+001F-separated), Claude Code session id, active, custom name, claude's arguments (U+001F-separated), host, remote session, tailnet address";

pub fn format_with(name: &str, tabs: &[SavedTab], layout: Option<&str>) -> String {
    let mut s = format!(
        "# haetty tabs \"{name}\": {} tab(s). Columns: {COLUMNS}, pane (0 or 1), session (empty here), width (empty: automatic), agent program (agy or empty), agy conversation (empty: none)\n",
        tabs.len()
    );
    if let Some(l) = layout {
        s.push_str(&format!("#layout {l}\n"));
    }
    for t in tabs {
        s.push_str(&tab_line(t));
        let rest = after_session(t);
        if !rest.is_empty() {
            s.push('\t');
            s.push_str(&rest);
        }
        s.push('\n');
    }
    s
}

fn tab_line(t: &SavedTab) -> String {
    let args: Vec<String> = t.args.iter().map(|a| esc(a)).collect();
    let claude_args: Vec<String> = t.claude_args.iter().map(|a| esc(a)).collect();
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        esc(&t.name),
        esc(&t.cwd),
        esc(&t.program),
        args.join("\u{1f}"),
        esc(&t.claude_session),
        u8::from(t.active),
        u8::from(t.custom),
        claude_args.join("\u{1f}"),
        esc(&t.host),
        esc(&t.remote_id),
        esc(&t.ts),
        if t.pane <= MAX_PANE { t.pane } else { 0 }
    )
}

const MAX_PANE: u8 = 3;

fn after_session(t: &SavedTab) -> String {
    let width = t.width.map(|w| w.to_string()).unwrap_or_default();
    match (t.agent.is_empty(), width.is_empty()) {
        (true, true) => String::new(),
        (true, false) => format!("\t{width}"),
        (false, _) if t.conversation.is_empty() => format!("\t{width}\t{}", esc(&t.agent)),
        (false, _) => format!("\t{width}\t{}\t{}", esc(&t.agent), esc(&t.conversation)),
    }
}

fn parse_line(l: &str) -> Option<(SavedTab, String)> {
    if l.starts_with('#') || l.trim().is_empty() {
        return None;
    }
    let f: Vec<&str> = l.split('\t').collect();
    if f.len() < 6 || f[2].is_empty() {
        return None;
    }
    let agent = f.get(14).map(|a| unesc(a)).filter(|a| a == ProgramKind::Agy.name()).unwrap_or_default();
    let conversation = f
        .get(15)
        .map(|c| unesc(c))
        .filter(|c| !agent.is_empty() && haetty_cc::programs::agy::valid_conversation(c))
        .unwrap_or_default();
    let tab = SavedTab {
        name: unesc(f[0]),
        cwd: unesc(f[1]),
        program: unesc(f[2]),
        args: if f[3].is_empty() { vec![] } else { f[3].split('\u{1f}').map(unesc).collect() },
        claude_session: unesc(f[4]),
        active: f[5] == "1",
        custom: f.get(6) == Some(&"1"),
        claude_args: f
            .get(7)
            .filter(|a| !a.is_empty())
            .map(|a| a.split('\u{1f}').map(unesc).collect())
            .unwrap_or_default(),
        host: f.get(8).map(|h| unesc(h)).unwrap_or_default(),
        remote_id: f.get(9).map(|h| unesc(h)).unwrap_or_default(),
        ts: f.get(10).map(|h| unesc(h)).unwrap_or_default(),
        pane: f.get(11).and_then(|p| p.trim().parse::<u8>().ok()).filter(|p| *p <= MAX_PANE).unwrap_or(0),
        width: f.get(13).and_then(|w| parse_width(w)),
        agent,
        conversation,
    };
    Some((tab, f.get(12).map(|s| unesc(s)).unwrap_or_default()))
}

pub fn parse(text: &str) -> Vec<SavedTab> {
    text.lines().filter_map(parse_line).map(|(t, _)| t).collect()
}

fn parse_width(w: &str) -> Option<u16> {
    w.trim().parse::<u16>().ok().filter(|w| usize::from(*w) >= crate::tabwidth::MIN)
}

pub fn layout_of(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix("#layout ")).map(str::to_string)
}

pub fn save(dir: &Path, name: &str, tabs: &[SavedTab]) -> io::Result<()> {
    save_with(dir, name, tabs, None)
}

pub fn save_with(dir: &Path, name: &str, tabs: &[SavedTab], layout: Option<&str>) -> io::Result<()> {
    write_file(&path(dir, name), &format_with(name, tabs, layout)).map(|_| ())
}

fn write_file(p: &Path, text: &str) -> io::Result<bool> {
    let parent = p.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    if std::fs::read_to_string(p).is_ok_and(|old| old == text) {
        return Ok(false);
    }
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = parent.join(format!(".{name}.tmp"));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(&mut o.open(&tmp)?, text.as_bytes())?;
    #[cfg(unix)]
    std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    std::fs::rename(&tmp, p)?;
    Ok(true)
}

pub fn load(dir: &Path, name: &str) -> Option<Vec<SavedTab>> {
    std::fs::read_to_string(path(dir, name)).ok().map(|t| parse(&t))
}

pub fn load_with(dir: &Path, name: &str) -> (Vec<SavedTab>, Option<String>) {
    match std::fs::read_to_string(path(dir, name)) {
        Ok(t) => (parse(&t), layout_of(&t)),
        Err(_) => (vec![], None),
    }
}

fn plain_dir(p: &str) -> String {
    haetty_proto::paths::osc7_folder(p).trim_end_matches('/').to_string()
}

pub fn saved_args_but(program: &str, args: &[String], programs: bool, own: &[&str]) -> Vec<String> {
    if haetty_cc::settings::is_claude(program) {
        haetty_cc::resume::without_resume(args)
    } else if programs && haetty_cc::programs::agy::is_agy(program) {
        haetty_cc::programs::agy::saved_args_but(args, own)
    } else {
        args.to_vec()
    }
}

fn plain_args(program: &str, args: &[String]) -> Vec<String> {
    if haetty_cc::programs::agy::is_agy(program) {
        haetty_cc::programs::agy::without_resume(args)
    } else {
        haetty_cc::resume::without_resume(args)
    }
}

pub fn conversations(held: &str, program: &str, args: &[String]) -> Vec<String> {
    let held = Some(held.to_string()).filter(|h| haetty_cc::programs::agy::valid_conversation(h));
    let named = haetty_cc::programs::agy::is_agy(program)
        .then(|| haetty_cc::programs::agy::named_conversation(args))
        .flatten()
        .filter(|n| held.as_ref() != Some(n));
    held.into_iter().chain(named).collect()
}

pub fn conversation_now(held: &str, program: &str, args: &[String]) -> Option<String> {
    conversations(held, program, args).into_iter().next()
}

fn same_conversation(t: &SavedTab, s: &SessionInfo) -> Option<bool> {
    if !t.conversation.is_empty() && !s.program_conversation.is_empty() {
        return Some(t.conversation == s.program_conversation);
    }
    let row = conversations(&t.conversation, &t.program, &t.args);
    let run = conversations(&s.program_conversation, &s.program, &s.args);
    (!row.is_empty() && !run.is_empty()).then(|| row.iter().any(|c| run.contains(c)))
}

pub fn not_live(saved: &[SavedTab], live: &[SessionInfo]) -> Vec<SavedTab> {
    saved.iter().zip(matched(saved, live)).filter(|(_, m)| m.is_none()).map(|(t, _)| t.clone()).collect()
}

pub fn matched(saved: &[SavedTab], live: &[SessionInfo]) -> Vec<Option<String>> {
    let mut free: Vec<&SessionInfo> = live.iter().filter(|s| s.state == SessionState::Running).collect();
    let mut out: Vec<Option<String>> = vec![None; saved.len()];
    let fits = |t: &SavedTab, s: &SessionInfo| {
        s.program == t.program
            && plain_args(&s.program, &s.args) == plain_args(&t.program, &t.args)
            && plain_dir(&s.cwd) == plain_dir(&t.cwd)
    };
    for (k, t) in saved.iter().enumerate() {
        if !t.host.is_empty() || !t.claude_session.is_empty() {
            continue;
        }
        let hit = free.iter().position(|s| same_conversation(t, s) == Some(true) && fits(t, s));
        out[k] = hit.map(|i| free.remove(i).id.clone());
    }
    for (k, t) in saved.iter().enumerate() {
        if !t.host.is_empty() || out[k].is_some() {
            continue;
        }
        let hit = if !t.claude_session.is_empty() {
            free.iter().position(|s| s.claude_session == t.claude_session)
        } else {
            free.iter().position(|s| same_conversation(t, s) != Some(false) && fits(t, s))
        };
        out[k] = hit.map(|i| free.remove(i).id.clone());
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentResume {
    Args(Vec<String>),
    Line(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AgentTrack {
    mixed: bool,
}

impl AgentTrack {
    pub fn step(
        self,
        before: Option<haetty_proto::wire::ProgramMark>,
        after: Option<haetty_proto::wire::ProgramMark>,
    ) -> (AgentTrack, bool) {
        let mixed = match (before, after) {
            (_, None) => false,
            (Some(b), Some(a)) if b.program != a.program => true,
            _ => self.mixed,
        };
        let next = AgentTrack { mixed };
        (next, self.column(before) != next.column(after))
    }

    pub fn column(self, mark: Option<haetty_proto::wire::ProgramMark>) -> String {
        mark.filter(|m| !self.mixed && m.program == ProgramKind::Agy)
            .map(|m| m.program.name().to_string())
            .unwrap_or_default()
    }
}

pub fn agent_columns(
    track: AgentTrack,
    mark: Option<haetty_proto::wire::ProgramMark>,
    activity: Option<&haetty_proto::wire::ProgramActivity>,
) -> (String, String) {
    let agent = track.column(mark);
    let conversation = activity
        .and_then(|a| a.conversation.clone())
        .filter(|c| !agent.is_empty() && haetty_cc::programs::agy::valid_conversation(c))
        .unwrap_or_default();
    (agent, conversation)
}

const SHELL_LINE_NAMES_THE_CONVERSATION: bool = false;

pub fn agent_resume(t: &SavedTab, programs: bool, in_shell: bool) -> Option<AgentResume> {
    if !programs
        || !t.host.is_empty()
        || t.agent != ProgramKind::Agy.name()
        || haetty_cc::settings::is_claude(&t.program)
    {
        return None;
    }
    let id = Some(t.conversation.as_str()).filter(|c| !c.is_empty());
    if haetty_cc::programs::agy::is_agy(&t.program) {
        return Some(AgentResume::Args(haetty_cc::programs::agy::resume_args(&t.args, id)));
    }
    let id = id.filter(|_| SHELL_LINE_NAMES_THE_CONVERSATION);
    in_shell.then(|| AgentResume::Line(haetty_cc::programs::agy::resume_line(id)))
}

pub fn added_conversation(t: &SavedTab, programs: bool) -> Option<String> {
    let as_arguments = matches!(agent_resume(t, programs, false), Some(AgentResume::Args(_)));
    (as_arguments && haetty_cc::programs::agy::valid_conversation(&t.conversation)).then(|| t.conversation.clone())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentRestored {
    added: Option<String>,
    waits: bool,
}

impl AgentRestored {
    pub fn opened(t: &SavedTab, programs: bool) -> AgentRestored {
        let added = added_conversation(t, programs);
        AgentRestored { waits: added.is_some(), added }
    }

    pub fn attached(t: &SavedTab, programs: bool, s: &SessionInfo) -> AgentRestored {
        let named = conversation_now("", &s.program, &s.args);
        let added = added_conversation(t, programs).filter(|id| named.as_ref() == Some(id));
        AgentRestored { waits: added.is_some() && s.program_mark.is_none(), added }
    }

    pub fn reported(&mut self) {
        self.waits = false;
    }

    pub fn is_some(&self) -> bool {
        self.added.is_some()
    }

    pub fn columns(&self, reported: (String, String)) -> (String, String) {
        match &self.added {
            Some(id) if self.waits => (ProgramKind::Agy.name().to_string(), id.clone()),
            _ => reported,
        }
    }

    pub fn own<'a>(&'a self, conversation: &'a str) -> Vec<&'a str> {
        [conversation].into_iter().chain(self.added.as_deref()).filter(|c| !c.is_empty()).collect()
    }
}

pub fn conversation_open(t: &SavedTab, programs: bool, live: &[SessionInfo], own: &[String]) -> bool {
    !t.conversation.is_empty()
        && agent_resume(t, programs, true).is_some()
        && (own.contains(&t.conversation)
            || live.iter().any(|s| {
                s.state == SessionState::Running
                    && conversation_now(&s.program_conversation, &s.program, &s.args).as_ref() == Some(&t.conversation)
            }))
}

pub fn with_agent_unless_open(
    t: &SavedTab,
    programs: bool,
    in_shell: bool,
    open: bool,
    args: Vec<String>,
    line: Option<String>,
) -> Option<(Vec<String>, Option<String>)> {
    if !open {
        return Some(with_agent(t, programs, in_shell, args, line));
    }
    (!haetty_cc::programs::agy::is_agy(&t.program)).then_some((args, line))
}

pub fn with_agent(
    t: &SavedTab,
    programs: bool,
    in_shell: bool,
    args: Vec<String>,
    line: Option<String>,
) -> (Vec<String>, Option<String>) {
    if line.is_some() {
        return (args, line);
    }
    match agent_resume(t, programs, in_shell) {
        Some(AgentResume::Args(a)) => (a, None),
        Some(AgentResume::Line(l)) => (args, Some(l)),
        None => (args, None),
    }
}

pub fn shell_resume(t: &SavedTab, projects: &Path, with_args: bool) -> Option<(String, String)> {
    let folder = haetty_cc::resume::folder_in(projects, &t.cwd, &t.claude_session)?;
    let args = if with_args { t.claude_args.as_slice() } else { &[] };
    let shell = haetty_cc::launch::LineShell::of(&t.program);
    Some((folder, haetty_cc::launch::resume_line_for(shell, args, &t.claude_session)))
}

pub fn rotate_last(dir: &Path) -> (Vec<SavedTab>, Option<String>) {
    let (tabs, layout) = load_with(dir, "last");
    if !tabs.is_empty() {
        let _ = save_with(dir, "previous", &tabs, layout.as_deref());
    }
    let _ = std::fs::remove_file(path(dir, "last"));
    (tabs, layout)
}

pub const LAST: &str = "last";
pub const PREVIOUS: &str = "previous";
pub const SAVED: &str = "saved";
pub const GROUP_MS: u64 = 5000;
pub const MAX_WINDOWS: u32 = 99;

const ROW_COLUMNS: &str = "id, process id, x, y (outer position from the monitor's top-left, physical px; empty = unknown), columns, rows, width, height (inner size, physical px), monitor, scale, maximized, closed (ms since 1970; 0 = not closed), ended (1 = ended without the person closing it)";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowRow {
    pub id: String,
    pub pid: u32,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub cols: u16,
    pub rows: u16,
    pub width: u32,
    pub height: u32,
    pub monitor: String,
    pub scale: f64,
    pub maximized: bool,
    pub closed_ms: u64,
    pub ended: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedWindow {
    pub row: WindowRow,
    pub tabs: Vec<SavedTab>,
    pub sessions: Vec<String>,
    pub layout: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Start {
    Restore { me: SavedWindow, others: Vec<SavedWindow> },
    Member { me: SavedWindow },
    Adopt { me: SavedWindow },
    Join { me: SavedWindow },
    Fresh { me: SavedWindow },
}

pub fn window_id(n: u32) -> String {
    format!("w{n}")
}

pub fn window_number(id: &str) -> Option<u32> {
    let digits = id.strip_prefix('w')?;
    if !(1..=2).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.starts_with('0') {
        return None;
    }
    digits.parse().ok()
}

pub fn alive(pid: u32) -> bool {
    pid != 0 && matches!(crate::wait::pid_ended(pid), Ok(false))
}

const LOCK_WAIT: std::time::Duration =
    if cfg!(test) { std::time::Duration::from_secs(1) } else { std::time::Duration::from_secs(15) };
const LOCK_STALE: std::time::Duration = std::time::Duration::from_secs(60);
const DENIED_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

struct SetLock(PathBuf);

impl Drop for SetLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn stale_lock(text: &str, age: Option<std::time::Duration>, alive: &dyn Fn(u32) -> bool) -> bool {
    match text.trim().parse::<u32>() {
        Ok(owner) if !alive(owner) => true,
        _ => age.is_some_and(|a| a > LOCK_STALE),
    }
}

fn held_while_deleted(e: &io::Error) -> bool {
    cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied
}

fn lock(dir: &Path) -> io::Result<SetLock> {
    lock_with(dir, &alive)
}

fn lock_with(dir: &Path, alive: &dyn Fn(u32) -> bool) -> io::Result<SetLock> {
    use std::io::Write as _;
    std::fs::create_dir_all(dir)?;
    let p = dir.join(".lock");
    let end = std::time::Instant::now() + LOCK_WAIT;
    let mut denied: Option<std::time::Instant> = None;
    loop {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut f) => {
                let _ = writeln!(f, "{}", std::process::id());
                return Ok(SetLock(p));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                denied = None;
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                let age = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                let unchanged = || std::fs::read_to_string(&p).unwrap_or_default() == text;
                if stale_lock(&text, age, alive) && unchanged() && std::fs::remove_file(&p).is_ok() {
                    log::warn!("tab sets: a stale lock ({}) removed", text.trim());
                    continue;
                }
                if std::time::Instant::now() >= end {
                    return Err(io::Error::other(format!("tab sets are locked by process {}", text.trim())));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e)
                if held_while_deleted(&e)
                    && denied.get_or_insert_with(std::time::Instant::now).elapsed() < DENIED_WAIT =>
            {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => return Err(e),
        }
    }
}

fn scale_text(scale: f64) -> String {
    if scale.is_finite() && scale > 0.0 {
        scale.to_string()
    } else {
        "0".into()
    }
}

fn clean_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        0.0
    }
}

fn row_line(r: &WindowRow) -> String {
    let opt = |v: Option<i32>| v.map(|v| v.to_string()).unwrap_or_default();
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        esc(&r.id),
        r.pid,
        opt(r.x),
        opt(r.y),
        r.cols,
        r.rows,
        r.width,
        r.height,
        esc(&r.monitor),
        scale_text(r.scale),
        u8::from(r.maximized),
        r.closed_ms,
        u8::from(r.ended)
    )
}

pub fn format_rows(set: &str, rows: &[WindowRow]) -> String {
    let mut s = format!("# haetty windows \"{set}\": {} window(s). Columns: {ROW_COLUMNS}\n", rows.len());
    for r in rows {
        s.push_str(&row_line(r));
    }
    s
}

pub fn parse_rows(text: &str) -> Vec<WindowRow> {
    let mut out: Vec<WindowRow> = vec![];
    for l in text.lines() {
        if l.starts_with('#') || l.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = l.split('\t').collect();
        let id = unesc(f[0]);
        if window_number(&id).is_none() || out.iter().any(|r| r.id == id) {
            continue;
        }
        let get = |i: usize| f.get(i).map(|s| s.trim()).unwrap_or("");
        out.push(WindowRow {
            id,
            pid: get(1).parse().unwrap_or(0),
            x: get(2).parse().ok(),
            y: get(3).parse().ok(),
            cols: get(4).parse().unwrap_or(0),
            rows: get(5).parse().unwrap_or(0),
            width: get(6).parse().unwrap_or(0),
            height: get(7).parse().unwrap_or(0),
            monitor: f.get(8).map(|s| unesc(s)).unwrap_or_default(),
            scale: clean_scale(get(9).parse().unwrap_or(0.0)),
            maximized: get(10) == "1",
            closed_ms: get(11).parse().unwrap_or(0),
            ended: get(12) == "1",
        });
    }
    out
}

pub fn format_window(set: &str, w: &SavedWindow) -> String {
    let mut s = format!(
        "# haetty tabs \"{set}/{}\": {} tab(s). Columns: {COLUMNS}, pane (0 to 3), session, width (empty: automatic), agent program (agy or empty), agy conversation (empty: none)\n",
        w.row.id,
        w.tabs.len()
    );
    if let Some(l) = &w.layout {
        s.push_str(&format!("#layout {l}\n"));
    }
    for (i, t) in w.tabs.iter().enumerate() {
        s.push_str(&tab_line(t));
        s.push('\t');
        s.push_str(&esc(w.sessions.get(i).map(String::as_str).unwrap_or("")));
        s.push_str(&after_session(t));
        s.push('\n');
    }
    s
}

pub fn parse_window(text: &str) -> (Vec<SavedTab>, Vec<String>, Option<String>) {
    let (tabs, sessions): (Vec<SavedTab>, Vec<String>) = text.lines().filter_map(parse_line).unzip();
    (tabs, sessions, layout_of(text))
}

fn set_dir(dir: &Path, set: &str) -> PathBuf {
    dir.join(set)
}

fn window_path(dir: &Path, set: &str, id: &str) -> PathBuf {
    set_dir(dir, set).join(format!("{id}.tsv"))
}

fn rows_path(dir: &Path, set: &str) -> PathBuf {
    set_dir(dir, set).join("windows.tsv")
}

fn remove_file_if(p: &Path) -> io::Result<()> {
    match std::fs::remove_file(p) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn remove_dir_if(p: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(p) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn sorted_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in ids {
        if window_number(id).is_some() && !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
    }
    out.sort_by_key(|id| window_number(id));
    out
}

enum Form {
    Absent,
    Single(String),
    Folder(String, Vec<String>),
}

fn mirror_ids(text: &str) -> Option<Vec<String>> {
    text.lines().find_map(|l| if l == "#windows" { Some("") } else { l.strip_prefix("#windows ") }).map(|list| {
        let mut out: Vec<String> = vec![];
        for id in list.split(',').map(str::trim) {
            if window_number(id).is_some() && !out.iter().any(|o| o == id) {
                out.push(id.to_string());
            }
        }
        out
    })
}

fn form(dir: &Path, set: &str) -> Form {
    match std::fs::read_to_string(path(dir, set)) {
        Err(_) => Form::Absent,
        Ok(text) => match mirror_ids(&text) {
            None => Form::Single(text),
            Some(ids) => Form::Folder(text, ids),
        },
    }
}

fn mirror_text(set: &str, tabs: &[SavedTab], layout: Option<&str>, ids: &[String]) -> String {
    let body = format_with(set, tabs, layout);
    let (head, rest) = body.split_once('\n').unwrap_or((&body, ""));
    format!("{head}\n#windows {}\n{rest}", ids.join(","))
}

fn read_rows(dir: &Path, set: &str) -> Vec<WindowRow> {
    std::fs::read_to_string(rows_path(dir, set)).map(|t| parse_rows(&t)).unwrap_or_default()
}

fn write_rows(dir: &Path, set: &str, rows: &[WindowRow]) -> io::Result<()> {
    if rows.is_empty() {
        return remove_file_if(&rows_path(dir, set));
    }
    let mut rows = rows.to_vec();
    rows.sort_by_key(|r| window_number(&r.id));
    write_file(&rows_path(dir, set), &format_rows(set, &rows)).map(|_| ())
}

fn restorable_idx(rows: &[&WindowRow]) -> (Vec<usize>, Vec<usize>) {
    let all = 0..rows.len();
    let keep: Vec<bool> = if rows.iter().any(|r| r.closed_ms == 0) {
        rows.iter().map(|r| r.closed_ms == 0).collect()
    } else {
        let floor = rows.iter().map(|r| r.closed_ms).max().unwrap_or(0).saturating_sub(GROUP_MS);
        rows.iter().map(|r| r.closed_ms >= floor).collect()
    };
    all.partition(|&i| keep[i])
}

pub fn restorable(windows: &[SavedWindow]) -> (Vec<SavedWindow>, Vec<SavedWindow>) {
    let rows: Vec<&WindowRow> = windows.iter().map(|w| &w.row).collect();
    let (keep, drop) = restorable_idx(&rows);
    (keep.iter().map(|&i| windows[i].clone()).collect(), drop.iter().map(|&i| windows[i].clone()).collect())
}

fn refresh_mirror(dir: &Path, set: &str, ids: &[String]) -> io::Result<()> {
    let ids = sorted_ids(ids.iter().map(String::as_str));
    if ids.is_empty() {
        return remove_file_if(&path(dir, set));
    }
    let rows = read_rows(dir, set);
    let cands: Vec<WindowRow> = ids
        .iter()
        .map(|id| {
            rows.iter().find(|r| &r.id == id).cloned().unwrap_or(WindowRow { id: id.clone(), ..Default::default() })
        })
        .collect();
    let refs: Vec<&WindowRow> = cands.iter().collect();
    let (keep, rest) = restorable_idx(&refs);
    let first = keep
        .iter()
        .chain(rest.iter())
        .find_map(|&i| std::fs::read_to_string(window_path(dir, set, &ids[i])).ok())
        .map(|text| parse_window(&text))
        .unwrap_or_default();
    write_file(&path(dir, set), &mirror_text(set, &first.0, first.2.as_deref(), &ids)).map(|_| ())
}

fn single(text: &str) -> Vec<SavedWindow> {
    let tabs = parse(text);
    if tabs.is_empty() {
        return vec![];
    }
    let sessions = vec![String::new(); tabs.len()];
    let row = WindowRow { id: window_id(1), ..Default::default() };
    vec![SavedWindow { row, tabs, sessions, layout: layout_of(text) }]
}

fn padded(mut w: SavedWindow) -> SavedWindow {
    w.sessions.resize(w.tabs.len(), String::new());
    w
}

pub fn read_set(dir: &Path, set: &str) -> Vec<SavedWindow> {
    match form(dir, set) {
        Form::Absent => vec![],
        Form::Single(text) => single(&text),
        Form::Folder(text, ids) => {
            let rows = read_rows(dir, set);
            let mut out: Vec<SavedWindow> = ids
                .iter()
                .filter_map(|id| {
                    let file = std::fs::read_to_string(window_path(dir, set, id)).ok()?;
                    let (tabs, sessions, layout) = parse_window(&file);
                    let row = rows
                        .iter()
                        .find(|r| &r.id == id)
                        .cloned()
                        .unwrap_or(WindowRow { id: id.clone(), ..Default::default() });
                    Some(padded(SavedWindow { row, tabs, sessions, layout }))
                })
                .collect();
            if out.is_empty() {
                return single(&text);
            }
            out.sort_by_key(|w| window_number(&w.row.id));
            out
        }
    }
}

fn window_files(dir: &Path, set: &str) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(set_dir(dir, set)) else {
        return vec![];
    };
    rd.filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".tsv")).map(str::to_string))
        .filter(|id| window_number(id).is_some())
        .collect()
}

fn clean_stale(dir: &Path, set: &str, keep: &str) -> io::Result<()> {
    for id in window_files(dir, set) {
        if id != keep {
            remove_file_if(&window_path(dir, set, &id))?;
        }
    }
    let mut rows = read_rows(dir, set);
    let before = rows.len();
    rows.retain(|r| r.id == keep || (r.closed_ms == 0 && !r.ended));
    if rows.len() != before {
        write_rows(dir, set, &rows)?;
    }
    Ok(())
}

pub fn write_set(dir: &Path, set: &str, windows: &[SavedWindow]) -> io::Result<()> {
    let _l = lock(dir)?;
    write_set_in(dir, set, windows)
}

fn write_set_in(dir: &Path, set: &str, windows: &[SavedWindow]) -> io::Result<()> {
    let mut ws: Vec<&SavedWindow> = vec![];
    for w in windows {
        if window_number(&w.row.id).is_some() && !ws.iter().any(|o| o.row.id == w.row.id) {
            ws.push(w);
        }
    }
    if ws.is_empty() {
        remove_file_if(&path(dir, set))?;
        return remove_dir_if(&set_dir(dir, set));
    }
    std::fs::create_dir_all(set_dir(dir, set))?;
    for w in &ws {
        write_file(&window_path(dir, set, &w.row.id), &format_window(set, w))?;
    }
    let rows: Vec<WindowRow> = ws.iter().map(|w| w.row.clone()).collect();
    write_rows(dir, set, &rows)?;
    let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
    for id in window_files(dir, set) {
        if !ids.contains(&id) {
            remove_file_if(&window_path(dir, set, &id))?;
        }
    }
    refresh_mirror(dir, set, &ids)
}

pub fn write_window(dir: &Path, set: &str, w: &SavedWindow) -> io::Result<bool> {
    let id = w.row.id.as_str();
    if window_number(id).is_none() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("not a window id: {id:?}")));
    }
    let _l = lock(dir)?;
    if read_rows(dir, set).iter().any(|r| r.id == id && r.pid != w.row.pid) {
        return Ok(false);
    }
    let mut ids = match form(dir, set) {
        Form::Folder(_, ids) => ids,
        _ => {
            clean_stale(dir, set, id)?;
            vec![]
        }
    };
    write_file(&window_path(dir, set, id), &format_window(set, w))?;
    let mut rows = read_rows(dir, set);
    rows.retain(|r| r.id != id);
    rows.push(w.row.clone());
    write_rows(dir, set, &rows)?;
    if !ids.iter().any(|i| i == id) {
        ids.push(id.to_string());
    }
    refresh_mirror(dir, set, &ids)?;
    Ok(true)
}

pub fn update_row(dir: &Path, set: &str, id: &str, pid: u32, f: &mut dyn FnMut(&mut WindowRow)) -> io::Result<bool> {
    let _l = lock(dir)?;
    let mut rows = read_rows(dir, set);
    let Some(i) = rows.iter().position(|r| r.id == id && r.pid == pid) else {
        return Ok(false);
    };
    let old = rows[i].clone();
    f(&mut rows[i]);
    rows[i].id = old.id.clone();
    rows[i].scale = clean_scale(rows[i].scale);
    if rows[i] == old {
        return Ok(true);
    }
    let gate = rows[i].closed_ms != old.closed_ms || rows[i].ended != old.ended;
    write_rows(dir, set, &rows)?;
    if gate {
        if let Form::Folder(_, ids) = form(dir, set) {
            refresh_mirror(dir, set, &ids)?;
        }
    }
    Ok(true)
}

pub fn drop_window(dir: &Path, set: &str, id: &str) -> io::Result<()> {
    let _l = lock(dir)?;
    drop_window_in(dir, set, id)
}

fn drop_window_in(dir: &Path, set: &str, id: &str) -> io::Result<()> {
    let mut rows = read_rows(dir, set);
    rows.retain(|r| r.id != id);
    remove_file_if(&window_path(dir, set, id))?;
    let listed = match form(dir, set) {
        Form::Folder(_, mut ids) => {
            ids.retain(|i| i != id);
            Some(ids)
        }
        _ => None,
    };
    let no_ids = listed.as_ref().is_none_or(Vec::is_empty);
    if no_ids && rows.is_empty() {
        if listed.is_some() {
            remove_file_if(&path(dir, set))?;
        }
        return remove_dir_if(&set_dir(dir, set));
    }
    write_rows(dir, set, &rows)?;
    match listed {
        Some(ids) => refresh_mirror(dir, set, &ids),
        None => Ok(()),
    }
}

pub fn open_rows(dir: &Path, set: &str, alive: &dyn Fn(u32) -> bool) -> Vec<WindowRow> {
    read_rows(dir, set).into_iter().filter(|r| r.closed_ms == 0 && !r.ended && alive(r.pid)).collect()
}

pub fn assign(windows: &[SavedWindow], live: &[SessionInfo]) -> Vec<Vec<Option<String>>> {
    let mut pool: Vec<SessionInfo> = live.iter().filter(|s| s.state == SessionState::Running).cloned().collect();
    let mut out: Vec<Vec<Option<String>>> = windows
        .iter()
        .map(|w| {
            w.tabs
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    let sid = w.sessions.get(k).filter(|sid| !sid.is_empty() && t.host.is_empty())?;
                    let i = pool.iter().position(|s| &s.id == sid && s.program == t.program)?;
                    Some(pool.remove(i).id)
                })
                .collect()
        })
        .collect();
    for (w, mine) in windows.iter().zip(out.iter_mut()) {
        let left: Vec<usize> = (0..w.tabs.len()).filter(|&k| mine[k].is_none()).collect();
        let rows: Vec<SavedTab> = left.iter().map(|&k| w.tabs[k].clone()).collect();
        for (&k, m) in left.iter().zip(matched(&rows, &pool)) {
            if let Some(id) = m {
                pool.retain(|s| s.id != id);
                mine[k] = Some(id);
            }
        }
    }
    out
}

pub fn reserve_window(dir: &Path, set: &str, pid: u32, alive: &dyn Fn(u32) -> bool) -> io::Result<String> {
    let _l = lock(dir)?;
    reserve_in(dir, set, pid, alive).map(|r| r.id)
}

fn reserve_in(dir: &Path, set: &str, pid: u32, alive: &dyn Fn(u32) -> bool) -> io::Result<WindowRow> {
    let rows = read_rows(dir, set);
    let free = (1..=MAX_WINDOWS).map(window_id).find(|id| match rows.iter().find(|r| &r.id == id) {
        None => true,
        Some(r) => r.closed_ms != 0 && !alive(r.pid),
    });
    let Some(id) = free else {
        return Err(io::Error::other(format!("all {MAX_WINDOWS} window ids are taken")));
    };
    retire(dir, set, &id)?;
    let row = WindowRow { id: id.clone(), pid, ..Default::default() };
    let mut rows = read_rows(dir, set);
    rows.retain(|r| r.id != id);
    rows.push(row.clone());
    write_rows(dir, set, &rows)?;
    Ok(row)
}

fn retire(dir: &Path, set: &str, id: &str) -> io::Result<()> {
    let file = window_path(dir, set, id);
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Ok(());
    };
    if let Form::Folder(_, mut ids) = form(dir, set) {
        if ids.iter().any(|i| i == id) {
            if set == LAST {
                for t in parse(&text).into_iter().rev() {
                    push_closed_in(dir, t)?;
                }
            }
            remove_file_if(&file)?;
            ids.retain(|i| i != id);
            return refresh_mirror(dir, set, &ids);
        }
    }
    remove_file_if(&file)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ask<'a> {
    pub wanted: Option<&'a str>,
    pub owner: Option<u32>,
    pub one_session: bool,
    pub restore: bool,
}

pub fn start(dir: &Path, ask: &Ask, pid: u32, alive: &dyn Fn(u32) -> bool) -> Start {
    match lock(dir) {
        Ok(_l) => start_in(dir, ask, pid, alive),
        Err(e) => {
            log::warn!("tab sets: {e}; this window opens outside the set and does not save");
            Start::Join { me: SavedWindow { row: WindowRow { pid, ..Default::default() }, ..Default::default() } }
        }
    }
}

fn claimable(row: &WindowRow, pid: u32, owner: Option<u32>, alive: &dyn Fn(u32) -> bool) -> bool {
    row.pid == pid || Some(row.pid) == owner || row.closed_ms != 0 || row.ended || !alive(row.pid)
}

fn start_in(dir: &Path, ask: &Ask, pid: u32, alive: &dyn Fn(u32) -> bool) -> Start {
    if let Some(id) = ask.wanted.filter(|id| window_number(id).is_some()) {
        let mut me = own_window(dir, LAST, id);
        if claimable(&me.row, pid, ask.owner, alive) {
            claim(dir, &mut me, pid);
            return Start::Member { me };
        }
        log::warn!("window {id} belongs to the running process {} now; this window takes a new id", me.row.pid);
        let row = reserve_in(dir, LAST, pid, alive).unwrap_or_default();
        return Start::Join { me: SavedWindow { row, ..Default::default() } };
    }
    let open: Vec<WindowRow> = open_rows(dir, LAST, alive).into_iter().filter(|r| r.pid != pid).collect();
    if !open.is_empty() {
        if ask.restore && !ask.one_session {
            let cands: Vec<SavedWindow> = read_set(dir, LAST)
                .into_iter()
                .filter(|w| {
                    w.row.closed_ms == 0
                        && !open.iter().any(|o| o.id == w.row.id)
                        && window_path(dir, LAST, &w.row.id).is_file()
                })
                .collect();
            let adopt = cands.iter().position(|w| w.row.ended).or((!cands.is_empty()).then_some(0));
            if let Some(mut me) = adopt.map(|i| cands[i].clone()) {
                claim(dir, &mut me, pid);
                return Start::Adopt { me };
            }
        }
        let row = reserve_in(dir, LAST, pid, alive).unwrap_or_default();
        return Start::Join { me: SavedWindow { row, ..Default::default() } };
    }
    if ask.one_session {
        return Start::Join { me: SavedWindow { row: WindowRow { pid, ..Default::default() }, ..Default::default() } };
    }
    if ask.restore {
        if let Some(s) = rotate_in(dir, pid) {
            return s;
        }
    }
    let _ = remove_file_if(&path(dir, LAST));
    let _ = remove_dir_if(&set_dir(dir, LAST));
    let row = reserve_in(dir, LAST, pid, alive).unwrap_or(WindowRow { id: window_id(1), pid, ..Default::default() });
    Start::Fresh { me: SavedWindow { row, ..Default::default() } }
}

fn own_window(dir: &Path, set: &str, id: &str) -> SavedWindow {
    let (tabs, sessions, layout) =
        std::fs::read_to_string(window_path(dir, set, id)).map(|t| parse_window(&t)).unwrap_or_default();
    let row = read_rows(dir, set)
        .into_iter()
        .find(|r| r.id == id)
        .unwrap_or(WindowRow { id: id.to_string(), ..Default::default() });
    padded(SavedWindow { row, tabs, sessions, layout })
}

fn claim(dir: &Path, me: &mut SavedWindow, pid: u32) {
    me.row.pid = pid;
    me.row.closed_ms = 0;
    me.row.ended = false;
    let mut rows = read_rows(dir, LAST);
    rows.retain(|r| r.id != me.row.id);
    rows.push(me.row.clone());
    let _ = write_rows(dir, LAST, &rows);
}

fn reserved(windows: Vec<SavedWindow>, pid: u32) -> Vec<SavedWindow> {
    windows
        .into_iter()
        .map(|mut w| {
            w.row.pid = pid;
            w.row.closed_ms = 0;
            w.row.ended = false;
            w
        })
        .collect()
}

fn rotate_in(dir: &Path, pid: u32) -> Option<Start> {
    let restore = match form(dir, LAST) {
        Form::Absent => return None,
        Form::Single(text) => {
            let ws = single(&text);
            if ws.is_empty() {
                return None;
            }
            let _ = rotate_last(dir);
            let _ = remove_dir_if(&set_dir(dir, PREVIOUS));
            ws
        }
        Form::Folder(..) => {
            let ws = read_set(dir, LAST);
            if ws.is_empty() {
                return None;
            }
            let (restore, mut dropped) = restorable(&ws);
            let restore: Vec<SavedWindow> = restore.into_iter().filter(|w| !w.tabs.is_empty()).collect();
            let previous: Vec<SavedWindow> = restore
                .iter()
                .map(|w| SavedWindow { sessions: vec![String::new(); w.tabs.len()], ..w.clone() })
                .collect();
            if !previous.is_empty() {
                let _ = write_set_in(dir, PREVIOUS, &previous);
            }
            dropped.sort_by_key(|w| w.row.closed_ms);
            for w in &dropped {
                for t in w.tabs.iter().rev() {
                    let _ = push_closed_in(dir, t.clone());
                }
            }
            restore
        }
    };
    let restore = reserved(restore, pid);
    let _ = write_set_in(dir, LAST, &restore);
    let mut it = restore.into_iter();
    let me = it.next()?;
    Some(Start::Restore { me, others: it.collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(name: &str, active: bool) -> SavedTab {
        SavedTab {
            name: name.into(),
            cwd: "/tmp/a b\tc".into(),
            program: "claude".into(),
            args: vec!["--model".into(), "x\ty".into()],
            claude_session: "0f0fc5c9-9b5a-4538-81fb-def23b2a894b".into(),
            active,
            custom: name.starts_with("two"),
            claude_args: if name.starts_with("two") {
                vec!["--add-dir".into(), "/w/my dir 한글".into(), "--permission-mode=acceptEdits".into()]
            } else {
                vec![]
            },
            host: if name.starts_with("two") { "me@pauli".into() } else { String::new() },
            remote_id: if name.starts_with("two") { "19aa-3".into() } else { String::new() },
            ts: if name.starts_with("two") { "100.64.0.2".into() } else { String::new() },
            pane: u8::from(name.starts_with("two")),
            width: name.starts_with("two").then_some(44),
            agent: String::new(),
            conversation: String::new(),
        }
    }

    fn saved_args(program: &str, args: &[String], programs: bool) -> Vec<String> {
        saved_args_but(program, args, programs, &[])
    }

    fn agy_tab(program: &str, args: &[&str]) -> SavedTab {
        SavedTab {
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            claude_session: String::new(),
            agent: "agy".into(),
            ..t("one", false)
        }
    }

    fn agy_on(program: &str, args: &[&str], conversation: &str) -> SavedTab {
        SavedTab { conversation: conversation.into(), cwd: "/w".into(), ..agy_tab(program, args) }
    }

    fn running(id: &str, program: &str, args: &[&str], conversation: &str) -> SessionInfo {
        SessionInfo { id: id.into(), program_conversation: conversation.into(), ..live(program, args, "/w", "", true) }
    }

    #[test]
    fn the_agent_column_round_trips_and_leaves_the_columns_before_it_alone() {
        let tabs = vec![
            agy_tab("agy", &["--mode", "plan"]),
            SavedTab { width: Some(30), ..agy_tab("pwsh.exe", &[]) },
            t("three", false),
        ];
        let text = format("last", &tabs);
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert_eq!(lines.iter().map(|l| l.split('\t').count()).collect::<Vec<_>>(), [15, 15, 12], "{text}");
        assert!(lines[0].ends_with("\t0\t\t\tagy") && lines[1].ends_with("\t0\t\t30\tagy"), "{text}");
        assert_eq!(parse(&text), tabs);
        let plain = format("last", &[SavedTab { agent: String::new(), ..tabs[0].clone() }]);
        assert_eq!(
            lines[0].split('\t').take(12).collect::<Vec<_>>(),
            plain.lines().nth(1).unwrap().split('\t').collect::<Vec<_>>(),
            "the first twelve columns do not depend on the agent"
        );
        let sessions = vec!["s-9".to_string(), String::new(), "s-7".to_string()];
        let w = SavedWindow { row: wrow("w1", 0), tabs: tabs.clone(), sessions: sessions.clone(), layout: None };
        let text = format_window("last", &w);
        let f: Vec<&str> = text.lines().nth(1).unwrap().split('\t').collect();
        assert_eq!((f[12], f[13], f[14]), ("s-9", "", "agy"), "a window file: session, width, agent");
        assert_eq!(parse_window(&text), (tabs.clone(), sessions, None));
        let d = haetty_testkit::run_dir("tabsets-agent");
        push_closed(&d, tabs[1].clone()).unwrap();
        assert_eq!(load(&d, CLOSED).unwrap()[0], tabs[1], "a closed tab keeps its agent");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn an_unknown_or_missing_agent_column_reads_as_none() {
        let twelve = "n\t/p\tpwsh\t\t\t1\t0\t\t\t\t\t0\n";
        assert_eq!(parse(twelve)[0].agent, "");
        for other in ["", "future", "AGY", "agy ", "codex", "opencode", "claude"] {
            assert_eq!(parse(&twelve.replace('\n', &format!("\t\t\t{other}\n")))[0].agent, "", "{other:?}");
        }
        let agy = parse(&twelve.replace('\n', "\t\t40\tagy\tc-1\tlater\n"));
        assert_eq!(
            (agy[0].agent.as_str(), agy[0].width, agy[0].conversation.as_str()),
            ("agy", Some(40), "c-1"),
            "a column after the conversation is ignored"
        );
    }

    #[test]
    fn the_conversation_column_round_trips_only_beside_the_agent_column() {
        let tabs = vec![
            agy_on("agy", &["--mode", "plan"], "c-1"),
            SavedTab { width: Some(30), ..agy_on("pwsh.exe", &[], "0f0f_2") },
            agy_tab("agy", &[]),
            SavedTab { agent: String::new(), ..agy_on("agy", &[], "c-9") },
        ];
        let text = format("last", &tabs);
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert_eq!(lines.iter().map(|l| l.split('\t').count()).collect::<Vec<_>>(), [16, 16, 15, 12], "{text}");
        assert!(lines[0].ends_with("\t0\t\t\tagy\tc-1") && lines[1].ends_with("\t0\t\t30\tagy\t0f0f_2"), "{text}");
        let back = parse(&text);
        assert_eq!(back[..3], tabs[..3]);
        assert_eq!(back[3], SavedTab { conversation: String::new(), ..tabs[3].clone() }, "no agy seen: no id kept");
        let sessions = vec!["s-9".to_string(), String::new(), "s-7".to_string(), String::new()];
        let w = SavedWindow { row: wrow("w1", 0), tabs: tabs.clone(), sessions: sessions.clone(), layout: None };
        let text = format_window("last", &w);
        let f: Vec<&str> = text.lines().nth(1).unwrap().split('\t').collect();
        assert_eq!((f[12], f[13], f[14], f[15]), ("s-9", "", "agy", "c-1"), "a window file: one column further");
        assert_eq!(parse_window(&text).0[..3], tabs[..3]);
        let d = haetty_testkit::run_dir("tabsets-conversation");
        push_closed(&d, tabs[1].clone()).unwrap();
        assert_eq!(load(&d, CLOSED).unwrap()[0], tabs[1], "a closed tab keeps its conversation");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_conversation_column_that_is_no_id_or_stands_beside_no_agy_reads_as_none() {
        let twelve = "n\t/p\tagy\t\t\t1\t0\t\t\t\t\t0\n";
        let row = |rest: &str| parse(&twelve.replace('\n', &format!("\t\t\t{rest}\n"))).remove(0);
        assert_eq!(row("agy").conversation, "", "a file of before");
        assert_eq!(row("agy\tc-1").conversation, "c-1");
        let long = "a".repeat(haetty_cc::programs::agy::CONVERSATION_MAX + 1);
        for bad in ["", "a b", "-x", "c/1", "c;rm", "$(x)", "한글", long.as_str()] {
            let t = row(&format!("agy\t{bad}"));
            assert_eq!((t.agent.as_str(), t.conversation.as_str()), ("agy", ""), "{bad:?}");
        }
        for other in ["", "codex", "AGY"] {
            assert_eq!(row(&format!("{other}\tc-1")).conversation, "", "{other:?}: no agy, no conversation");
        }
    }

    #[test]
    fn the_row_s_agent_columns_change_when_agy_starts_ends_or_changes_its_conversation() {
        use haetty_proto::wire::{ProgramActivity, ProgramKind, ProgramMark, ProgramSource, ProgramState};
        let mark = |program, state| Some(ProgramMark { program, state, source: ProgramSource::Hooks, since_ms: 1 });
        let on = |id: &str| Some(ProgramActivity { conversation: Some(id.into()), ..Default::default() });
        let model = Some(ProgramActivity { model: Some("m".into()), ..Default::default() });
        let (waits, works) =
            (mark(ProgramKind::Agy, ProgramState::Waiting), mark(ProgramKind::Agy, ProgramState::Working));
        let codex = mark(ProgramKind::Codex, ProgramState::Working);
        let run = |steps: &[(Option<ProgramMark>, Option<ProgramActivity>)]| {
            let (mut track, mut before, mut columns, mut out) =
                (AgentTrack::default(), None, (String::new(), String::new()), vec![]);
            for (after, activity) in steps {
                track = track.step(before, *after).0;
                before = *after;
                let next = agent_columns(track, *after, activity.as_ref());
                out.push((next.0.clone(), next.1.clone(), next != columns));
                columns = next;
            }
            out
        };
        let s = |agent: &str, id: &str, save: bool| (agent.to_string(), id.to_string(), save);
        assert_eq!(
            run(&[
                (waits, None),
                (waits, on("c-1")),
                (works, on("c-1")),
                (works, on("c-2")),
                (waits, model.clone()),
                (None, None)
            ]),
            [
                s("agy", "", true),
                s("agy", "c-1", true),
                s("agy", "c-1", false),
                s("agy", "c-2", true),
                s("agy", "", true),
                s("", "", true)
            ],
            "saved at the start, when the id arrives or changes, and at the end; not at each state"
        );
        assert_eq!(
            run(&[(None, on("c-1")), (codex, on("c-1")), (waits, on("c-1")), (None, on("c-1"))]),
            [s("", "", false), s("", "", false), s("", "", false), s("", "", false)],
            "no agy of the tab's own: an id is not written beside an empty agent column"
        );
        assert_eq!(
            agent_columns(AgentTrack::default(), waits, on("a b").as_ref()),
            ("agy".to_string(), String::new()),
            "what is no id is not written"
        );
    }

    #[test]
    fn the_agent_column_follows_an_agy_alone_and_the_tabs_are_saved_only_when_it_changes() {
        use haetty_proto::wire::{ProgramKind, ProgramMark, ProgramSource, ProgramState};
        let mark = |program, state| Some(ProgramMark { program, state, source: ProgramSource::Hooks, since_ms: 1 });
        let (waits, works) =
            (mark(ProgramKind::Agy, ProgramState::Waiting), mark(ProgramKind::Agy, ProgramState::Working));
        let (codex, oc) =
            (mark(ProgramKind::Codex, ProgramState::Working), mark(ProgramKind::OpenCode, ProgramState::Working));
        let run = |marks: &[Option<ProgramMark>]| {
            let (mut track, mut before, mut out) = (AgentTrack::default(), None, vec![]);
            for after in marks {
                let (next, save) = track.step(before, *after);
                track = next;
                before = *after;
                out.push((track.column(*after), save));
            }
            out
        };
        let s = |column: &str, save: bool| (column.to_string(), save);
        assert_eq!(
            run(&[waits, works, waits, None, works]),
            [s("agy", true), s("agy", false), s("agy", false), s("", true), s("agy", true)],
            "an agy alone: saved at its start and its end, not at each state"
        );
        assert_eq!(
            run(&[codex, waits, codex, works, None, waits]),
            [s("", false), s("", false), s("", false), s("", false), s("", false), s("agy", true)],
            "an agy that another program started is not the tab's own, and nothing is written as they alternate"
        );
        assert_eq!(
            run(&[waits, codex, works, oc, works, None]),
            [s("agy", true), s("", true), s("", false), s("", false), s("", false), s("", false)],
            "another program under agy: which started which is not known from the marks"
        );
        assert_eq!(run(&[None, codex, oc, None]), [s("", false), s("", false), s("", false), s("", false)]);
    }

    #[test]
    fn a_saved_agy_tab_comes_back_on_the_conversation_haetty_holds_for_it() {
        let words = |w: &[&str]| w.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let tab = agy_on(r"C:\bin\agy.cmd", &["--mode", "plan"], "c-1");
        for in_shell in [true, false] {
            assert_eq!(
                agent_resume(&tab, true, in_shell),
                Some(AgentResume::Args(words(&["--mode", "plan", "--conversation", "c-1"]))),
                "the id, and no --continue"
            );
            assert_eq!(agent_resume(&tab, false, in_shell), None, "programs off: as before");
        }
        assert_eq!(added_conversation(&tab, true).as_deref(), Some("c-1"));
        assert_eq!(added_conversation(&tab, false), None);
        for named in [&["-r", "old"][..], &["--resume", "old"], &["--conversation", "old"], &["--resume=old", "-c"]] {
            let mut args = words(&["--mode", "plan"]);
            args.extend(words(named));
            let t = SavedTab { args, ..tab.clone() };
            assert_eq!(
                agent_resume(&t, true, false),
                Some(AgentResume::Args(words(&["--mode", "plan", "--conversation", "c-1"]))),
                "{named:?}: the id of the conversation agy was on replaces the one the tab was started with"
            );
        }
        let once = agy_on("agy", &["-p", "hi"], "c-1");
        assert_eq!(agent_resume(&once, true, false), Some(AgentResume::Args(words(&["-p", "hi"]))), "one prompt");
        let none = agy_tab("agy", &["--mode", "plan"]);
        assert_eq!(agent_resume(&none, true, false), Some(AgentResume::Args(words(&["--mode", "plan", "--continue"]))));
        assert_eq!(added_conversation(&none, true), None);
        let ended = SavedTab { agent: String::new(), ..tab.clone() };
        assert_eq!((agent_resume(&ended, true, true), added_conversation(&ended, true)), (None, None), "no agy seen");
        let away = SavedTab { host: "me@pauli".into(), ..tab.clone() };
        assert_eq!((agent_resume(&away, true, true), added_conversation(&away, true)), (None, None));
        let saved = saved_args_but("agy", &words(&["--mode", "plan", "--conversation", "c-1"]), true, &["c-1"]);
        assert_eq!(saved, words(&["--mode", "plan"]), "saved again without the id haetty added");
        let kept = words(&["--mode", "plan", "--conversation", "c-1"]);
        assert_eq!(saved_args_but("agy", &kept, false, &["c-1"]), kept, "programs off: the arguments as they are");
        assert_eq!(saved_args_but("agy", &kept, true, &["c-2"]), kept, "another id is the person's own");
        let shell = words(&["-c", "agy --conversation c-1"]);
        assert_eq!(saved_args_but("bash", &shell, true, &["c-1"]), shell, "only a tab whose program is agy");
    }

    #[test]
    fn a_shell_tab_that_holds_a_conversation_still_gets_the_line_without_an_id() {
        for shell in ["pwsh.exe", r"C:\WINDOWS\system32\cmd.exe", "/bin/zsh"] {
            let tab = agy_on(shell, &["-NoLogo"], "c-1");
            assert_eq!(
                agent_resume(&tab, true, true),
                Some(AgentResume::Line("agy --continue".into())),
                "{shell}: the id is not typed into the person's shell"
            );
            assert_eq!(agent_resume(&tab, true, false), None, "{shell}: the shell only");
            assert_eq!(added_conversation(&tab, true), None, "{shell}: nothing was added to its arguments");
            assert_eq!(
                with_agent(&tab, true, true, tab.args.clone(), None),
                (tab.args.clone(), Some("agy --continue".to_string())),
                "{shell}: the shell and its own arguments, as without the column"
            );
            let bare = SavedTab { conversation: String::new(), ..tab.clone() };
            assert_eq!(
                with_agent(&tab, true, true, tab.args.clone(), None),
                with_agent(&bare, true, true, bare.args.clone(), None),
                "{shell}: the column changes nothing that is run"
            );
        }
    }

    #[test]
    fn a_restored_agy_tab_that_has_not_reported_yet_is_saved_as_the_row_it_came_from() {
        let none = || (String::new(), String::new());
        let words = |w: &[&str]| w.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let row = agy_on("agy", &["--mode", "plan"], "c-1");
        let saved = |spec: &[String], restored: &AgentRestored, reported: (String, String)| {
            let (agent, conversation) = restored.columns(reported);
            let args = saved_args_but("agy", spec, true, &restored.own(&conversation));
            SavedTab { args, agent, conversation, ..row.clone() }
        };
        let (spec, line) = with_agent_unless_open(&row, true, true, false, row.args.clone(), None).unwrap();
        assert_eq!((spec.clone(), line), (words(&["--mode", "plan", "--conversation", "c-1"]), None));

        let mut restored = AgentRestored::opened(&row, true);
        assert!(restored.is_some());
        let again = saved(&spec, &restored, none());
        assert_eq!(again, row, "saved before agy's first report: the row it was restored from");
        assert_eq!(
            with_agent_unless_open(&again, true, true, false, again.args.clone(), None).unwrap().0,
            spec,
            "and restored once more with nothing typed, it is on the same conversation"
        );

        let running_spec: Vec<&str> = spec.iter().map(String::as_str).collect();
        let session = running("s1", "agy", &running_spec, "");
        let attached = AgentRestored::attached(&again, true, &session);
        assert_eq!(attached, restored, "a window that takes the running session back knows the id as haetty's");
        assert_eq!(saved(&spec, &attached, none()), row);
        let marked = SessionInfo {
            program_mark: Some(haetty_proto::wire::ProgramMark {
                program: ProgramKind::Agy,
                state: haetty_proto::wire::ProgramState::Working,
                source: haetty_proto::wire::ProgramSource::Hooks,
                since_ms: 1,
            }),
            ..session.clone()
        };
        let known = AgentRestored::attached(&again, true, &marked);
        assert!(known.is_some());
        let now = saved(&spec, &known, ("agy".to_string(), "c-2".to_string()));
        assert_eq!(
            (now.conversation.as_str(), now.args),
            ("c-2", row.args.clone()),
            "a session that has reported already is not held on the row's id: what it reports stands at once"
        );

        restored.reported();
        let moved = saved(&spec, &restored, ("agy".to_string(), "c-2".to_string()));
        assert_eq!(
            (moved.agent.as_str(), moved.conversation.as_str(), moved.args.clone()),
            ("agy", "c-2", row.args.clone()),
            "after the first report the reported id stands, and the added one is still not the person's"
        );
        let ended = saved(&spec, &restored, none());
        assert_eq!((ended.agent.as_str(), ended.conversation.as_str(), ended.args), ("", "", row.args.clone()));

        let other = running("s1", "agy", &["--mode", "plan", "--conversation", "c-9"], "");
        let person = AgentRestored::attached(&again, true, &other);
        assert_eq!(person, AgentRestored::default(), "a session started on another id: nothing was added");
        let kept = saved(&other.args, &person, none());
        assert_eq!((kept.agent.as_str(), kept.args), ("", other.args.clone()), "its words stay the person's");
        assert_eq!(AgentRestored::attached(&again, false, &session), AgentRestored::default(), "programs off");
        assert_eq!(AgentRestored::opened(&row, false), AgentRestored::default());
        assert_eq!(
            AgentRestored::opened(&agy_on("bash", &[], "c-1"), true),
            AgentRestored::default(),
            "a shell tab gets no id from haetty, so it holds none"
        );
        assert_eq!(AgentRestored::opened(&agy_tab("agy", &[]), true), AgentRestored::default(), "no id in the row");
    }

    #[test]
    fn a_conversation_that_is_already_open_is_not_opened_a_second_time() {
        let words = |w: &[&str]| w.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let agy = agy_on("agy", &["--mode", "plan"], "c-1");
        let shell = agy_on("pwsh.exe", &["-NoLogo"], "c-1");
        let none: &[String] = &[];
        let reported = [running("s1", "pwsh.exe", &[], "c-1")];
        let named = [running("s1", "agy", &["--conversation", "c-1"], "")];
        let named_short = [running("s1", "/usr/bin/agy", &["--mode", "plan", "-r=c-1"], "")];
        for t in [&agy, &shell] {
            for live in [&reported[..], &named, &named_short] {
                assert!(conversation_open(t, true, live, none), "{}: {:?}", t.program, live[0].args);
                assert!(!conversation_open(t, false, live, none), "programs off: as before");
            }
            assert!(conversation_open(t, true, &[], &["c-1".to_string()]), "one of the window's own tabs");
            assert!(!conversation_open(t, true, &[], none));
            assert!(!conversation_open(t, true, &[running("s1", "agy", &[], "c-2")], &["c-2".to_string()]));
            assert!(
                !conversation_open(t, true, &[running("s1", "agy", &["--conversation", "c-1"], "c-2")], none),
                "an agy that was started on it and reports another one now has left it, as in the pairing"
            );
            assert_eq!(conversation_now("c-2", "agy", &["-r".to_string(), "c-1".to_string()]).as_deref(), Some("c-2"));
            assert_eq!(conversation_now("", "agy", &["-r".to_string(), "c-1".to_string()]).as_deref(), Some("c-1"));
            assert_eq!(conversation_now("", "bash", &["-r".to_string(), "c-1".to_string()]), None);
            assert!(
                !conversation_open(t, true, &[running("s1", "bash", &["-r", "c-1"], "")], none),
                "another program's -r is no conversation"
            );
            let mut ended = running("s1", "agy", &[], "c-1");
            ended.state = SessionState::Exited { code: Some(0) };
            assert!(!conversation_open(t, true, &[ended], none), "a session that ended holds none open");
            let unseen = SavedTab { agent: String::new(), ..t.clone() };
            assert!(!conversation_open(&unseen, true, &reported, none), "no agy seen at the save");
            let bare = SavedTab { conversation: String::new(), ..t.clone() };
            assert!(!conversation_open(&bare, true, &reported, none), "a row without an id is opened as before");
        }
        assert_eq!(with_agent_unless_open(&agy, true, true, true, agy.args.clone(), None), None, "skipped");
        assert_eq!(
            with_agent_unless_open(&shell, true, true, true, shell.args.clone(), None),
            Some((shell.args.clone(), None)),
            "the shell opens and nothing is typed into it"
        );
        let claude = Some("claude --resume 0f0f-1".to_string());
        assert_eq!(
            with_agent_unless_open(&shell, true, true, true, shell.args.clone(), claude.clone()),
            Some((shell.args.clone(), claude)),
            "a line already chosen for the tab stays"
        );
        assert_eq!(
            with_agent_unless_open(&agy, true, true, false, agy.args.clone(), None),
            Some((words(&["--mode", "plan", "--conversation", "c-1"]), None))
        );
        assert_eq!(
            with_agent_unless_open(&shell, true, true, false, shell.args.clone(), None),
            Some((shell.args.clone(), Some("agy --continue".to_string())))
        );
    }

    #[test]
    fn two_agy_rows_of_one_folder_pair_with_their_own_conversations_in_every_spelling() {
        let ids = |m: Vec<Option<String>>| m.into_iter().map(|x| x.unwrap_or_default()).collect::<Vec<_>>();
        for flag in ["-r", "--resume", "--conversation"] {
            let rows = [agy_on("agy", &[flag, "1"], ""), agy_on("agy", &[flag, "2"], "")];
            let two = running("s2", "agy", &[flag, "2"], "");
            let one = running("s1", "agy", &[flag, "1"], "");
            assert_eq!(ids(matched(&rows, std::slice::from_ref(&two))), ["", "s2"], "{flag}: 1 is not taken for 2");
            assert_eq!(not_live(&rows, std::slice::from_ref(&two)), [rows[0].clone()], "{flag}: 1 is opened again");
            assert_eq!(
                ids(matched(&rows[..1], std::slice::from_ref(&two))),
                [""],
                "{flag}: nor when 1 is the only row"
            );
            assert_eq!(ids(matched(&rows, &[two.clone(), one.clone()])), ["s1", "s2"], "{flag}");
            let (first, second) = (format!("{flag}=1"), format!("{flag}=2"));
            let joined = [agy_on("agy", &[first.as_str()], ""), agy_on("agy", &[second.as_str()], "")];
            assert_eq!(ids(matched(&joined, std::slice::from_ref(&two))), ["", "s2"], "{flag}=: either spelling");
        }
        let rows = [agy_on("agy", &[], "c-1"), agy_on("agy", &[], "c-2")];
        let reported = [running("s2", "agy", &["--continue"], "c-2"), running("s1", "agy", &[], "c-1")];
        assert_eq!(ids(matched(&rows, &reported[..1])), ["", "s2"], "the ids agy reported");
        assert_eq!(ids(matched(&rows, &reported)), ["s1", "s2"]);
        let restored = [running("s2", "agy", &["--conversation", "c-2"], "")];
        assert_eq!(ids(matched(&rows, &restored)), ["", "s2"], "started with the id, before agy has reported");
        let moved = [running("s2", "agy", &["--conversation", "c-1"], "c-2")];
        assert_eq!(ids(matched(&rows, &moved)), ["", "s2"], "what agy reports stands before what it was started with");
        let shells = [agy_on("pwsh.exe", &[], "c-1"), agy_on("pwsh.exe", &[], "c-2")];
        let shell = [running("s2", "pwsh.exe", &[], "c-2")];
        assert_eq!(ids(matched(&shells, &shell)), ["", "s2"], "a shell in which agy runs is told apart the same way");
        assert_eq!(
            with_agent(&shells[0], true, true, vec![], None),
            (vec![], Some("agy --continue".to_string())),
            "and the shell that is opened again gets what it got before"
        );
    }

    #[test]
    fn a_row_with_a_conversation_takes_a_session_of_no_known_one_and_a_row_without_takes_what_is_left() {
        let ids = |m: Vec<Option<String>>| m.into_iter().map(|x| x.unwrap_or_default()).collect::<Vec<_>>();
        let (bare, held) = (agy_on("agy", &["--sandbox"], ""), agy_on("agy", &["--sandbox"], "c-1"));
        let (plain, on_one) =
            (running("s0", "agy", &["--sandbox"], ""), running("s1", "agy", &["--sandbox", "--continue"], "c-1"));
        assert_eq!(ids(matched(&[bare.clone(), held.clone()], &[on_one.clone(), plain.clone()])), ["s0", "s1"]);
        assert_eq!(ids(matched(&[bare.clone(), held.clone()], &[plain.clone(), on_one.clone()])), ["s0", "s1"]);
        assert_eq!(
            ids(matched(std::slice::from_ref(&held), std::slice::from_ref(&plain))),
            ["s0"],
            "its agy has not reported, or has ended: the row still finds its tab"
        );
        assert_eq!(
            ids(matched(std::slice::from_ref(&bare), std::slice::from_ref(&on_one))),
            ["s1"],
            "a row saved before the column, or before agy started"
        );
        let named = running("s2", "agy", &["--sandbox", "--conversation", "x"], "");
        assert_eq!(ids(matched(std::slice::from_ref(&bare), std::slice::from_ref(&named))), ["s2"]);
        assert_eq!(ids(matched(std::slice::from_ref(&held), std::slice::from_ref(&named))), [""], "x is another one");
        let other_words = running("s3", "agy", &["--mode", "plan"], "c-1");
        assert_eq!(
            ids(matched(std::slice::from_ref(&held), std::slice::from_ref(&other_words))),
            [""],
            "the same conversation with other arguments is still another tab"
        );
        let elsewhere = SessionInfo { cwd: "/v".into(), ..on_one.clone() };
        assert_eq!(ids(matched(std::slice::from_ref(&held), std::slice::from_ref(&elsewhere))), [""]);
    }

    #[test]
    fn other_programs_and_claude_code_rows_pair_as_before() {
        let ids = |m: Vec<Option<String>>| m.into_iter().map(|x| x.unwrap_or_default()).collect::<Vec<_>>();
        let row = |program: &str, args: &[&str]| SavedTab { agent: String::new(), ..agy_on(program, args, "") };
        let rows = [row("ssh", &["-r", "one"]), row("grep", &["-r", "a"])];
        let live = [running("s1", "ssh", &["-r", "two"], ""), running("s2", "grep", &["--resume", "b"], "")];
        assert_eq!(ids(matched(&rows, &live)), ["s1", "s2"], "their -r is no conversation: compared as before");
        let claude = SavedTab { claude_session: "aaa".into(), ..agy_on("pwsh.exe", &[], "c-1") };
        let mut both = running("s3", "pwsh.exe", &[], "c-2");
        both.claude_session = "aaa".into();
        assert_eq!(
            ids(matched(std::slice::from_ref(&claude), std::slice::from_ref(&both))),
            ["s3"],
            "a row with a Claude Code conversation goes by that alone"
        );
        let plain = [row("bash", &[]), row("bash", &[]), row("bash", &[])];
        let shells = [running("a", "bash", &[], ""), running("b", "bash", &[], "c-1")];
        assert_eq!(ids(matched(&plain, &shells)), ["a", "b", ""], "in the order of the rows, as before");
    }

    #[test]
    fn a_resume_line_already_chosen_for_a_tab_is_not_replaced_by_agy_s() {
        let list = |w: &[&str]| w.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let shell = agy_tab("pwsh.exe", &["-NoLogo"]);
        let chosen = Some("claude --resume 0f0f-1".to_string());
        assert_eq!(with_agent(&shell, true, true, shell.args.clone(), chosen.clone()), (shell.args.clone(), chosen));
        assert_eq!(
            with_agent(&shell, true, true, shell.args.clone(), None),
            (shell.args.clone(), Some("agy --continue".to_string()))
        );
        assert_eq!(with_agent(&shell, false, true, shell.args.clone(), None), (shell.args.clone(), None));
        assert_eq!(with_agent(&shell, true, false, shell.args.clone(), None), (shell.args.clone(), None));
        let agy = agy_tab("agy", &["--mode", "plan"]);
        assert_eq!(
            with_agent(&agy, true, false, agy.args.clone(), None),
            (list(&["--mode", "plan", "--continue"]), None)
        );
        assert_eq!(with_agent(&agy, false, false, agy.args.clone(), None), (agy.args.clone(), None));
    }

    #[test]
    fn a_saved_agy_tab_continues_its_conversation_only_with_programs_on() {
        let words = |w: &[&str]| AgentResume::Args(w.iter().map(|a| a.to_string()).collect());
        let tab = agy_tab(r"C:\bin\agy.cmd", &["--mode", "plan", "-c"]);
        let named = agy_tab(r"C:\bin\agy.cmd", &["--mode", "plan", "-r", "old"]);
        for in_shell in [true, false] {
            assert_eq!(agent_resume(&tab, true, in_shell), Some(words(&["--mode", "plan", "--continue"])));
            assert_eq!(agent_resume(&tab, false, in_shell), None, "programs off: as before");
            assert_eq!(
                agent_resume(&named, true, in_shell),
                Some(words(&["--mode", "plan", "-r", "old"])),
                "the conversation the person named, and no --continue with it"
            );
        }
        assert_eq!(
            agent_resume(&SavedTab { agent: String::new(), ..tab.clone() }, true, true),
            None,
            "no agy was seen"
        );
        assert_eq!(agent_resume(&agy_tab("agy", &["-p", "hi"]), true, true), Some(words(&["-p", "hi"])), "one prompt");
        assert_eq!(
            agent_resume(&SavedTab { host: "me@pauli".into(), ..tab.clone() }, true, true),
            None,
            "another machine"
        );
    }

    #[test]
    fn a_shell_tab_that_ran_agy_gets_one_line_when_shells_resume() {
        for shell in ["pwsh.exe", r"C:\WINDOWS\system32\cmd.exe", "/bin/zsh"] {
            let tab = agy_tab(shell, &["-NoLogo"]);
            assert_eq!(agent_resume(&tab, true, true), Some(AgentResume::Line("agy --continue".into())), "{shell}");
            assert_eq!(agent_resume(&tab, true, false), None, "{shell}: the shell only");
            assert_eq!(agent_resume(&tab, false, true), None, "{shell}: programs off");
            assert_eq!(agent_resume(&SavedTab { host: "me@pauli".into(), ..tab.clone() }, true, true), None, "{shell}");
        }
        assert_eq!(agent_resume(&agy_tab("claude", &[]), true, true), None, "a claude tab is claude's");
    }

    #[test]
    fn a_cmd_tab_whose_claude_ran_in_another_folder_resumes_there() {
        let d = haetty_testkit::run_dir("tabs-resume-folder");
        let projects = d.join("projects");
        let (system, work) = (d.join("system32"), d.join("wt-pw"));
        std::fs::create_dir_all(&system).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        let (system, work) = (system.to_str().unwrap().to_string(), work.to_str().unwrap().to_string());
        let id = "b080398c-82e5-41a0-bb86-53768c4dff6a";
        let key = projects.join(haetty_cc::resume::project_key(&work));
        std::fs::create_dir_all(&key).unwrap();
        let line = format!(r#"{{"type":"user","cwd":"{}","message":{{"content":"hi"}}}}"#, work.replace('\\', "\\\\"));
        std::fs::write(key.join(format!("{id}.jsonl")), line + "\n").unwrap();
        let tab = SavedTab {
            name: "haetty Windows".into(),
            cwd: system.clone(),
            program: r"C:\WINDOWS\system32\cmd.exe".into(),
            args: vec![],
            claude_session: id.into(),
            active: true,
            custom: true,
            claude_args: vec!["--dangerously-skip-permissions".into()],
            host: String::new(),
            remote_id: String::new(),
            ts: String::new(),
            pane: 0,
            width: None,
            agent: String::new(),
            conversation: String::new(),
        };
        let resume = format!("claude --dangerously-skip-permissions --resume {id}");
        assert_eq!(shell_resume(&tab, &projects, true), Some((work.clone(), resume)));
        assert_eq!(shell_resume(&tab, &projects, false), Some((work.clone(), format!("claude --resume {id}"))));
        std::fs::remove_dir_all(&work).unwrap();
        assert_eq!(shell_resume(&tab, &projects, true), None, "claude's folder is gone: the tab opens as saved");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn claude_arguments_survive_a_round_trip_and_old_files_have_none() {
        let tab = t("two-args", false);
        assert_eq!(parse(&format("x", std::slice::from_ref(&tab))), vec![tab.clone()]);
        let old = "a\t/p\tzsh\t\tsid\t0\t0\n";
        assert!(parse(old)[0].claude_args.is_empty(), "a file from before the column");
        let d = haetty_testkit::run_dir("tabs-mode");
        save(&d, "last", &[tab]).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(path(&d, "last")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "the arguments are only the person's to read");
        }
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn round_trip_escapes_and_rotation() {
        let tabs = vec![
            t("한글 탭", false),
            t("two\\x", true),
            SavedTab { args: vec![], claude_session: String::new(), ..t("three", false) },
        ];
        let text = format("last", &tabs);
        assert!(text.starts_with("# haetty tabs \"last\": 3 tab(s)"));
        assert_eq!(parse(&text), tabs);
        assert!(parse("# x\nbad line\n\t\t\t\t\t1\n").is_empty());
        let old = "n\t/p\tclaude\t\tsid\t1\n";
        assert!(!parse(old)[0].custom);
        assert!(parse(&text)[1].custom);
        let d = haetty_testkit::run_dir("tabsets");
        save(&d, "last", &tabs).unwrap();
        assert_eq!(rotate_last(&d), (tabs.clone(), None));
        assert!(load(&d, "last").is_none());
        assert_eq!(load(&d, "previous").unwrap(), tabs);
        assert!(rotate_last(&d).0.is_empty());
        haetty_testkit::remove_dir_all(&d);
    }

    fn live(program: &str, args: &[&str], cwd: &str, claude: &str, running: bool) -> SessionInfo {
        SessionInfo {
            id: "x".into(),
            program: program.into(),
            title: String::new(),
            cwd: cwd.into(),
            state: if running { SessionState::Running } else { SessionState::Exited { code: Some(0) } },
            created_ms: 0,
            pid: None,
            cols: 80,
            rows: 24,
            args: args.iter().map(|s| s.to_string()).collect(),
            attached: 0,
            claude_session: claude.into(),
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
            program_conversation: String::new(),
        }
    }

    #[test]
    fn only_a_claude_tab_is_saved_without_its_resume_arguments() {
        let words = |w: &[&str]| w.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let claude = words(&["--model", "opus", "-c", "--resume", "0f0f-1", "-r", "x", "--continue", "--resume=y"]);
        let others = [
            ("bash", words(&["-c", "make -r"])),
            ("pwsh.exe", words(&["-NoLogo", "-c", "dir"])),
            ("ssh", words(&["-r", "host"])),
            ("tar", words(&["--continue", "-r", "f"])),
            ("grep", words(&["--resume=x", "-r", "a"])),
            ("bash", words(&["-c", "agy --continue"])),
        ];
        for programs in [false, true] {
            for program in ["claude", "/usr/bin/claude", r"C:\bin\Claude.EXE"] {
                assert_eq!(saved_args(program, &claude, programs), words(&["--model", "opus"]), "{program}");
            }
            for (program, args) in &others {
                assert_eq!(saved_args(program, args, programs), *args, "{program}");
            }
        }
    }

    #[test]
    fn an_agy_tab_is_saved_without_its_continue_words_only_with_programs_on() {
        let words = |w: &[&str]| w.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let continued = words(&["--mode", "plan", "--continue"]);
        for program in ["agy", "/usr/bin/agy", r"C:\bin\AGY.exe", "agy.cmd"] {
            assert_eq!(saved_args(program, &continued, true), words(&["--mode", "plan"]), "{program}");
            assert_eq!(saved_args(program, &continued, false), continued, "{program}");
        }
        assert_eq!(saved_args("agy", &words(&["-c"]), false), words(&["-c"]), "the person's own word, programs off");
        let named = words(&["-r", "id-1", "--sandbox"]);
        assert_eq!(saved_args("agy", &named, true), named, "a conversation the person named stays");
        assert_eq!(saved_args("agy", &words(&["--sandbox", "-c"]), true), words(&["--sandbox"]));
        let again = haetty_cc::programs::agy::resume_args(&saved_args("agy", &continued, true), None);
        assert_eq!(again, continued, "saved and continued again, the words do not pile up");
    }

    #[test]
    fn only_tabs_missing_from_the_daemon_are_restored() {
        let tab = |prog: &str, cwd: &str, sid: &str| SavedTab {
            name: "n".into(),
            cwd: cwd.into(),
            program: prog.into(),
            args: vec![],
            claude_session: sid.into(),
            active: false,
            custom: false,
            claude_args: vec![],
            host: String::new(),
            remote_id: String::new(),
            ts: String::new(),
            pane: 0,
            width: None,
            agent: String::new(),
            conversation: String::new(),
        };
        let saved = vec![
            tab("claude", "/p", "aaa"),
            tab("claude", "/p", "bbb"),
            tab("bash", "/home", ""),
            tab("bash", "/home", ""),
        ];
        let live = vec![
            live("claude", &["--resume", "aaa"], "file://host/p/", "aaa", true),
            live("bash", &[], "file://host/home", "", true),
            live("bash", &[], "/home", "", false),
        ];
        let missing = not_live(&saved, &live);
        assert_eq!(
            missing.iter().map(|t| (t.program.as_str(), t.claude_session.as_str())).collect::<Vec<_>>(),
            [("claude", "bbb"), ("bash", "")]
        );
        assert_eq!(not_live(&saved, &[]).len(), 4);
    }

    #[test]
    fn each_saved_row_names_the_running_session_it_matched_once() {
        let row = |prog: &str, sid: &str, pane: u8| SavedTab {
            cwd: "/home".into(),
            program: prog.into(),
            claude_session: sid.into(),
            pane,
            ..SavedTab::default()
        };
        let saved = vec![row("bash", "", 0), row("claude", "aaa", 1), row("bash", "", 1), row("bash", "", 0)];
        let with_id = |id: &str, s: SessionInfo| SessionInfo { id: id.into(), ..s };
        let live = vec![
            with_id("s1", live("bash", &[], "/home", "", true)),
            with_id("s2", live("claude", &[], "/p", "aaa", true)),
            with_id("s3", live("bash", &[], "/home", "", true)),
            with_id("s4", live("bash", &[], "/home", "", false)),
        ];
        let m = matched(&saved, &live);
        assert_eq!(m, [Some("s1".into()), Some("s2".into()), Some("s3".into()), None]);
        assert_eq!(not_live(&saved, &live), [saved[3].clone()]);
    }

    #[test]
    fn closed_tabs_newest_first_twenty_one_per_conversation() {
        let d = haetty_testkit::run_dir("tabsets-closed");
        for i in 0..25 {
            let mut x = t(&format!("t{i}"), true);
            x.claude_session = if i % 2 == 0 { format!("s{i}") } else { String::new() };
            push_closed(&d, x).unwrap();
        }
        let v = load(&d, CLOSED).unwrap();
        assert_eq!(v.len(), CLOSED_MAX);
        assert_eq!((v[0].name.as_str(), v[19].name.as_str()), ("t24", "t5"));
        assert!(v.iter().all(|t| !t.active));
        let mut again = t("t10 again", false);
        again.claude_session = "s10".into();
        push_closed(&d, again.clone()).unwrap();
        let v = load(&d, CLOSED).unwrap();
        assert_eq!(v[0].name, "t10 again");
        assert_eq!(v.iter().filter(|t| t.claude_session == "s10").count(), 1);
        remove_closed(&d, &v[0]).unwrap();
        assert!(load(&d, CLOSED).unwrap().iter().all(|t| t.claude_session != "s10"));
        haetty_testkit::remove_dir_all(&d);
    }

    const LAYOUT: &str = "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1";

    #[test]
    fn the_pane_column_round_trips_and_the_header_names_it() {
        let tabs = vec![t("one", false), t("two", true), SavedTab { pane: 1, ..t("three", false) }];
        let text = format("last", &tabs);
        assert!(text
            .lines()
            .next()
            .unwrap()
            .ends_with("tailnet address, pane (0 or 1), session (empty here), width (empty: automatic), agent program (agy or empty), agy conversation (empty: none)"));
        assert!(text.lines().nth(1).unwrap().ends_with("\t0"));
        assert_eq!(parse(&text).iter().map(|t| t.pane).collect::<Vec<_>>(), [0, 1, 1]);
        assert_eq!(parse(&text), tabs);
    }

    #[test]
    fn old_files_load_with_pane_zero_and_bad_values_too() {
        let eleven = "n\t/p\tclaude\t\tsid\t1\t0\t\tme@h\tr1\t100.64.0.2\n";
        assert_eq!(parse(eleven)[0].pane, 0);
        assert_eq!(parse(eleven)[0].host, "me@h");
        assert_eq!(parse("n\t/p\tclaude\t\tsid\t1\t0\n")[0].pane, 0);
        for bad in ["4", "x", "", "-1", "300"] {
            assert_eq!(parse(&eleven.replace('\n', &format!("\t{bad}\n")))[0].pane, 0, "{bad:?}");
        }
        for pane in 1..=3u8 {
            assert_eq!(parse(&eleven.replace('\n', &format!("\t{pane}\n")))[0].pane, pane);
        }
    }

    #[test]
    fn manual_widths_round_trip_and_automatic_ones_stay_empty() {
        let tabs = vec![
            t("one", false),
            SavedTab { width: Some(30), ..t("two", true) },
            SavedTab { width: Some(u16::MAX), ..t("three", false) },
        ];
        let text = format("last", &tabs);
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert_eq!(lines.iter().map(|l| l.split('\t').count()).collect::<Vec<_>>(), [12, 14, 14], "{text}");
        assert!(lines[0].ends_with("\t0") && lines[1].ends_with("\t1\t\t30"), "{text}");
        assert_eq!(parse(&text), tabs);
        assert_eq!(parse(&text).iter().map(|t| t.width).collect::<Vec<_>>(), [None, Some(30), Some(u16::MAX)]);
        let d = haetty_testkit::run_dir("tabsets-width");
        save_with(&d, "last", &tabs, Some(LAYOUT)).unwrap();
        assert_eq!(rotate_last(&d), (tabs.clone(), Some(LAYOUT.to_string())));
        assert_eq!(load(&d, "previous").unwrap(), tabs);
        push_closed(&d, tabs[1].clone()).unwrap();
        assert_eq!(load(&d, CLOSED).unwrap()[0].width, Some(30), "a closed tab keeps its width");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_file_without_the_width_column_reads_as_automatic_and_garbage_too() {
        let twelve = "n\t/p\tclaude\t\tsid\t1\t0\t\tme@h\tr1\t100.64.0.2\t1\n";
        let old = parse(twelve);
        assert_eq!((old[0].width, old[0].pane, old[0].host.as_str()), (None, 1, "me@h"));
        assert_eq!(parse("n\t/p\tclaude\t\tsid\t1\n")[0].width, None);
        for bad in ["", "x", "-1", "0", "5", "70000", "3.5", "1e2"] {
            assert_eq!(parse(&twelve.replace('\n', &format!("\t\t{bad}\n")))[0].width, None, "{bad:?}");
        }
        assert_eq!(parse(&twelve.replace('\n', "\t\t6\n"))[0].width, Some(6));
        assert_eq!(parse(&twelve.replace('\n', "\t\t 40 \n"))[0].width, Some(40));
        let later = parse(&twelve.replace('\n', "\t\t40\tfuture\n"));
        assert_eq!((later[0].width, later[0].pane), (Some(40), 1), "a column after it is ignored");
        let mw1 = twelve.replace('\n', "\ts-1\n");
        let (tabs, sessions, _) = parse_window(&mw1);
        assert_eq!((tabs[0].width, sessions[0].as_str()), (None, "s-1"), "an MW1 window file: its session, no width");
        let branch = parse_window(&twelve.replace('\n', "\t40\n"));
        assert_eq!(branch.0[0].width, None, "the width in column 13 of the tab-width branch's own builds is not read");
        assert_eq!(parse(&twelve.replace('\n', "\t40\n"))[0], old[0]);
    }

    #[test]
    fn an_older_reader_by_position_sees_the_same_twelve_columns() {
        let tabs = vec![SavedTab { width: Some(30), ..t("two", true) }];
        let text = format("last", &tabs);
        let line = text.lines().nth(1).unwrap();
        let f: Vec<&str> = line.split('\t').collect();
        let auto = format("last", &[SavedTab { width: None, ..tabs[0].clone() }]);
        let g: Vec<&str> = auto.lines().nth(1).unwrap().split('\t').collect();
        assert_eq!(f[..12], g[..12], "the first twelve columns do not depend on the width");
        assert_eq!((f[11], f[12], f[13], g.len()), ("1", "", "30", 12));
        let w = SavedWindow { row: wrow("w1", 0), tabs: tabs.clone(), sessions: vec!["s-9".into()], layout: None };
        let text = format_window("last", &w);
        let f: Vec<&str> = text.lines().nth(1).unwrap().split('\t').collect();
        assert_eq!((f[12], f[13]), ("s-9", "30"), "a window file: the session in 13, the width in 14");
        assert_eq!(parse_window(&text), (tabs.clone(), vec!["s-9".to_string()], None));
    }

    #[test]
    fn a_layout_line_is_skipped_by_parse_and_read_by_layout_of() {
        let tabs = vec![t("one", false), SavedTab { pane: 1, ..t("two", true) }];
        let text = format_with("last", &tabs, Some(LAYOUT));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[1], format!("#layout {LAYOUT}"));
        assert_eq!(layout_of(&text).as_deref(), Some(LAYOUT));
        assert_eq!(parse(&text), tabs);
        assert_eq!(layout_of(&format("last", &tabs)), None);
        assert_eq!(format_with("last", &tabs, None), format("last", &tabs));
    }

    #[test]
    fn a_new_file_loads_every_tab_the_way_an_older_reader_does() {
        let text = "# haetty tabs \"last\": 3 tab(s). Columns: x\n\
                    #layout cols=0,1 rows=0,0.5,1 cells=0,0,1,1;0,1,1,2 focus=0\n\
                    a\t/p\tzsh\t\t\t1\t0\t\t\t\t\t0\n\
                    b\t/q\tzsh\t\t\t0\t0\t\t\t\t\t1\n\
                    c\t/r\tzsh\t\t\t0\t0\t\t\t\t\t1\n";
        let tabs = parse(text);
        assert_eq!(tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert!(tabs[0].active && !tabs[1].active);
        assert_eq!(tabs.iter().map(|t| t.cwd.as_str()).collect::<Vec<_>>(), ["/p", "/q", "/r"]);
    }

    #[test]
    fn rotation_keeps_the_layout_line_in_previous() {
        let d = haetty_testkit::run_dir("tabsets-layout");
        let tabs = vec![t("one", false), SavedTab { pane: 1, ..t("two", true) }];
        save_with(&d, "last", &tabs, Some(LAYOUT)).unwrap();
        assert_eq!(load_with(&d, "last"), (tabs.clone(), Some(LAYOUT.to_string())));
        assert_eq!(rotate_last(&d), (tabs.clone(), Some(LAYOUT.to_string())));
        assert!(load(&d, "last").is_none());
        assert_eq!(load_with(&d, "previous"), (tabs, Some(LAYOUT.to_string())));
        assert_eq!(rotate_last(&d), (vec![], None));
        assert_eq!(load_with(&d, "last"), (vec![], None));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn saving_the_same_tabs_and_layout_twice_does_not_rewrite() {
        let d = haetty_testkit::run_dir("tabsets-stable");
        let tabs = vec![t("one", false), SavedTab { pane: 1, ..t("two", true) }];
        save_with(&d, "last", &tabs, Some(LAYOUT)).unwrap();
        let p = path(&d, "last");
        let first = std::fs::read(&p).unwrap();
        let stamp = std::fs::metadata(&p).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        save_with(&d, "last", &tabs, Some(LAYOUT)).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), first);
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), stamp);
        save_with(&d, "last", &tabs, None).unwrap();
        assert_ne!(std::fs::read(&p).unwrap(), first);
        haetty_testkit::remove_dir_all(&d);
    }

    fn wrow(id: &str, pid: u32) -> WindowRow {
        WindowRow { id: id.into(), pid, ..Default::default() }
    }

    fn win(id: &str, pid: u32, names: &[&str]) -> SavedWindow {
        let tabs: Vec<SavedTab> = names
            .iter()
            .map(|n| SavedTab {
                name: n.to_string(),
                cwd: "/home".into(),
                program: "/bin/sh".into(),
                ..SavedTab::default()
            })
            .collect();
        SavedWindow { row: wrow(id, pid), sessions: vec![String::new(); tabs.len()], tabs, layout: None }
    }

    fn names(tabs: &[SavedTab]) -> Vec<&str> {
        tabs.iter().map(|t| t.name.as_str()).collect()
    }

    fn mirror(d: &Path, set: &str) -> String {
        std::fs::read_to_string(path(d, set)).unwrap()
    }

    fn row_of(d: &Path, set: &str, id: &str) -> Option<WindowRow> {
        read_rows(d, set).into_iter().find(|r| r.id == id)
    }

    fn up(pids: &'static [u32]) -> impl Fn(u32) -> bool {
        move |p| pids.contains(&p)
    }

    fn st(d: &Path, wanted: Option<&str>, restore: bool, pid: u32, alive: &dyn Fn(u32) -> bool) -> Start {
        start(d, &Ask { wanted, restore, ..Ask::default() }, pid, alive)
    }

    #[test]
    fn window_ids_are_w1_to_w99_without_a_leading_zero() {
        assert_eq!(window_id(3), "w3");
        let cases = [
            ("w1", Some(1)),
            ("w9", Some(9)),
            ("w10", Some(10)),
            ("w99", Some(99)),
            ("w0", None),
            ("w01", None),
            ("w100", None),
            ("w", None),
            ("W1", None),
            ("w1a", None),
            ("x1", None),
            ("w-1", None),
            ("w+1", None),
            (" w1", None),
            ("", None),
        ];
        for (id, n) in cases {
            assert_eq!(window_number(id), n, "{id:?}");
        }
        for n in 1..=MAX_WINDOWS {
            assert_eq!(window_number(&window_id(n)), Some(n));
        }
    }

    #[test]
    fn window_rows_are_written_as_the_contract_shows() {
        let rows = vec![
            WindowRow {
                x: Some(120),
                y: Some(80),
                cols: 120,
                rows: 36,
                width: 1210,
                height: 781,
                monitor: "DP-1".into(),
                scale: 1.25,
                ..wrow("w1", 41230)
            },
            WindowRow { cols: 100, rows: 30, width: 1010, height: 651, scale: 1.0, ..wrow("w2", 41377) },
        ];
        let text = format_rows("last", &rows);
        let want = "# haetty windows \"last\": 2 window(s). Columns: id, process id, x, y (outer position from the monitor's top-left, physical px; empty = unknown), columns, rows, width, height (inner size, physical px), monitor, scale, maximized, closed (ms since 1970; 0 = not closed), ended (1 = ended without the person closing it)\n\
                    w1\t41230\t120\t80\t120\t36\t1210\t781\tDP-1\t1.25\t0\t0\t0\n\
                    w2\t41377\t\t\t100\t30\t1010\t651\t\t1\t0\t0\t0\n";
        assert_eq!(text, want);
        assert_eq!(parse_rows(&text), rows);
        let odd = WindowRow {
            x: Some(-1920),
            y: Some(0),
            monitor: "\\\\.\\DISPLAY2\tx\ny".into(),
            maximized: true,
            closed_ms: 1_766_000_000_123,
            ended: true,
            scale: 2.0,
            ..wrow("w12", 7)
        };
        let text = format_rows("saved", std::slice::from_ref(&odd));
        assert!(text.starts_with("# haetty windows \"saved\": 1 window(s)."));
        assert_eq!(text.lines().count(), 2);
        assert_eq!(parse_rows(&text), [odd]);
        let nan = WindowRow { scale: f64::NAN, ..wrow("w1", 1) };
        assert!(format_rows("last", &[nan]).lines().nth(1).unwrap().contains("\t\t0\t0\t0\t0"));
    }

    #[test]
    fn window_rows_take_defaults_for_bad_missing_and_extra_columns() {
        let text = "# any header\n\n\
                    w1\t12\n\
                    w2\tbad\tq\t5\tnope\t30\t-1\t7\tM\tNaN\t2\tx\t1\textra\tmore\n\
                    w1\t99\t1\t1\n\
                    w0\t1\n\
                    wx\t1\n\
                    \t1\n\
                    w3\t1\t\t\t\t\t\t\t\t-2\t1\t5\t0\n\
                    w4\t1\t\t\t\t\t\t\t\tinf\n";
        let rows = parse_rows(text);
        assert_eq!(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["w1", "w2", "w3", "w4"]);
        assert_eq!(rows[0], wrow("w1", 12), "missing trailing columns take defaults; the first w1 wins");
        let w2 = WindowRow { y: Some(5), rows: 30, height: 7, monitor: "M".into(), ended: true, ..wrow("w2", 0) };
        assert_eq!(rows[1], w2);
        assert_eq!((rows[2].scale, rows[2].maximized, rows[2].closed_ms), (0.0, true, 5));
        assert_eq!(rows[3].scale, 0.0);
        assert!(parse_rows("").is_empty());
    }

    #[test]
    fn a_window_file_adds_a_session_column_that_today_s_parse_ignores() {
        let tabs =
            vec![t("one", true), SavedTab { pane: 3, ..t("two", false) }, SavedTab { pane: 2, ..t("three", false) }];
        let w = SavedWindow {
            row: wrow("w2", 1),
            tabs: tabs.clone(),
            sessions: vec!["s-1".into(), String::new(), "s\t3".into()],
            layout: Some(LAYOUT.into()),
        };
        let text = format_window("last", &w);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0],
            format!("# haetty tabs \"last/w2\": 3 tab(s). Columns: {COLUMNS}, pane (0 to 3), session, width (empty: automatic), agent program (agy or empty), agy conversation (empty: none)")
        );
        assert_eq!(lines[1], format!("#layout {LAYOUT}"));
        assert_eq!(lines[2].split('\t').count(), 13);
        assert!(lines[2].ends_with("\t0\ts-1"));
        assert_eq!(parse(&text), tabs, "today's reader: same rows, the session ignored");
        assert_eq!(layout_of(&text).as_deref(), Some(LAYOUT));
        assert_eq!(parse_window(&text), (tabs.clone(), w.sessions.clone(), Some(LAYOUT.into())));
        let short = SavedWindow { sessions: vec!["only".into()], layout: None, ..w.clone() };
        let d = haetty_testkit::run_dir("winset-window-file");
        write_window(&d, LAST, &short).unwrap();
        let back = read_set(&d, LAST);
        assert_eq!(back[0].sessions, ["only", "", ""]);
        assert_eq!(back[0].layout, None);
        assert_eq!(parse_window(&format_window("last", &short)).1, ["only", "", ""]);
        assert_eq!(parse_window(&format("last", &tabs)).1, ["", "", ""], "a file without the column");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_pane_column_carries_four_panes_and_reads_larger_values_as_zero() {
        let tabs: Vec<SavedTab> = (0..=3).map(|p| SavedTab { pane: p, ..t("one", false) }).collect();
        assert_eq!(parse(&format("last", &tabs)), tabs);
        let w = SavedWindow { row: wrow("w1", 0), tabs: tabs.clone(), sessions: vec![], layout: None };
        assert_eq!(parse_window(&format_window("last", &w)).0, tabs);
        let text = format("last", &[SavedTab { pane: 4, ..t("one", false) }]);
        assert!(text.lines().nth(1).unwrap().ends_with("\t0"));
        assert_eq!(parse(&text)[0].pane, 0);
        assert!(format("last", &tabs)
            .lines()
            .next()
            .unwrap()
            .ends_with("pane (0 or 1), session (empty here), width (empty: automatic), agent program (agy or empty), agy conversation (empty: none)"));
    }

    #[test]
    fn an_mv1_or_older_last_file_is_window_w1_without_geometry() {
        let d = haetty_testkit::run_dir("winset-old-file");
        let tabs = vec![t("one", false), SavedTab { pane: 1, ..t("two", true) }];
        save_with(&d, LAST, &tabs, Some(LAYOUT)).unwrap();
        let one = SavedWindow {
            row: wrow("w1", 0),
            tabs: tabs.clone(),
            sessions: vec![String::new(); 2],
            layout: Some(LAYOUT.into()),
        };
        assert_eq!(read_set(&d, LAST), std::slice::from_ref(&one));
        let eleven = "n\t/p\tclaude\t\tsid\t1\t0\t\tme@h\tr1\t100.64.0.2\n";
        std::fs::write(path(&d, LAST), eleven).unwrap();
        let w = read_set(&d, LAST);
        assert_eq!((w.len(), w[0].row.id.as_str(), w[0].tabs[0].host.as_str()), (1, "w1", "me@h"));
        assert_eq!((w[0].tabs[0].pane, w[0].layout.clone()), (0, None));
        let fixtures = [
            "# haetty tabs \"last\"\nClaude Code\t/w\t/w/fb/claude\t\t\t0\n".to_string(),
            (0..3).map(|m| format!("tab{m}\t/r\t/bin/sh\t/w/tab.sh\u{1f}{m}\t\t0\t0\n")).collect(),
            "# t\nold prompt\t/w\t/w/bin/zsh-t\t\t\t0\t0\n".to_string(),
            "tab2\t/p\tsh\t\t\t0\t0\ntab3\t/p\tsh\t\t\t0\t0\n".to_string(),
        ];
        for f in &fixtures {
            std::fs::write(path(&d, LAST), f).unwrap();
            let w = read_set(&d, LAST);
            assert_eq!(w.len(), 1, "{f:?}");
            assert_eq!((w[0].row.clone(), w[0].tabs.clone()), (wrow("w1", 0), parse(f)));
        }
        save_with(&d, LAST, &tabs, Some(LAYOUT)).unwrap();
        std::fs::create_dir_all(d.join(LAST)).unwrap();
        std::fs::write(d.join("last/w2.tsv"), format_window(LAST, &win("w2", 5, &["stale"]))).unwrap();
        std::fs::write(d.join("last/windows.tsv"), format_rows(LAST, &[wrow("w1", 5), wrow("w2", 5)])).unwrap();
        assert_eq!(read_set(&d, LAST), [one], "a folder beside a file without #windows is stale");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn an_older_reader_takes_the_first_window_of_a_set() {
        let d = haetty_testkit::run_dir("winset-older-reader");
        let mut w1 = win("w1", 10, &["a", "b"]);
        w1.layout = Some(LAYOUT.into());
        w1.tabs[1].pane = 1;
        let w2 = win("w2", 11, &["c"]);
        write_set(&d, LAST, &[w2.clone(), w1.clone()]).unwrap();
        let text = mirror(&d, LAST);
        let today = format_with(LAST, &w1.tabs, Some(LAYOUT));
        let mut lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.remove(1), "#windows w1,w2");
        assert_eq!(lines, today.lines().collect::<Vec<_>>(), "the first header line and the rows are today's");
        assert_eq!(load_with(&d, LAST), (w1.tabs.clone(), Some(LAYOUT.into())), "MV1 and the MV2 branch");
        let twelve: String = text
            .lines()
            .filter(|l| !l.starts_with("#layout") && !l.starts_with("#windows"))
            .map(|l| l.split('\t').take(11).collect::<Vec<_>>().join("\t") + "\n")
            .collect();
        let old = parse(&twelve);
        assert_eq!(names(&old), ["a", "b"], "0.12: one pane, the first window's tabs");
        assert!(old.iter().all(|t| t.pane == 0));
        assert!(
            !text.contains("\tc\t") && !text.lines().any(|l| l.starts_with("c\t")),
            "the other window is not in it"
        );
        assert_eq!(read_set(&d, LAST), [w1, w2]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_set_rewritten_by_an_older_haetty_is_that_file_and_the_folder_goes_at_the_next_write() {
        let d = haetty_testkit::run_dir("winset-downgrade");
        write_set(&d, LAST, &[win("w1", 10, &["a"]), win("w2", 11, &["b"])]).unwrap();
        let (tabs, _) = rotate_last(&d);
        assert_eq!(names(&tabs), ["a"]);
        let older =
            vec![SavedTab { name: "older".into(), cwd: "/o".into(), program: "zsh".into(), ..SavedTab::default() }];
        save_with(&d, LAST, &older, None).unwrap();
        let back = read_set(&d, LAST);
        assert_eq!((back.len(), back[0].row.clone(), back[0].tabs.clone()), (1, wrow("w1", 0), older));
        assert_eq!(names(&read_set(&d, PREVIOUS)[0].tabs), ["a"]);
        assert!(d.join("last/w2.tsv").exists());
        assert!(write_window(&d, LAST, &win("w1", 10, &["new"])).unwrap());
        assert!(!d.join("last/w2.tsv").exists(), "the stale window file is removed");
        assert_eq!(read_set(&d, LAST), [win("w1", 10, &["new"])]);
        assert_eq!(mirror(&d, LAST).lines().nth(1), Some("#windows w1"));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn removing_the_gate_file_forgets_the_set() {
        let d = haetty_testkit::run_dir("winset-forget");
        write_set(&d, LAST, &[win("w1", 10, &["a"]), win("w2", 11, &["b"])]).unwrap();
        std::fs::remove_file(path(&d, LAST)).unwrap();
        assert!(read_set(&d, LAST).is_empty());
        assert!(d.join("last/w1.tsv").exists());
        let s = st(&d, None, true, 20, &up(&[20]));
        assert_eq!(s, Start::Fresh { me: SavedWindow { row: wrow("w1", 20), ..SavedWindow::default() } });
        assert!(!d.join("last/w1.tsv").exists() && !d.join("last/w2.tsv").exists());
        assert_eq!(read_rows(&d, LAST), [wrow("w1", 20)]);
        assert!(!path(&d, PREVIOUS).exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn read_set_lists_the_mirror_s_ids_sorted_and_drops_the_unreadable_ones() {
        let d = haetty_testkit::run_dir("winset-read");
        std::fs::create_dir_all(d.join(LAST)).unwrap();
        let m = vec![SavedTab { name: "m".into(), cwd: "/m".into(), program: "sh".into(), ..SavedTab::default() }];
        let ids: Vec<String> = ["w3", "w1", "w2", "w5", "w1", "bad"].iter().map(|s| s.to_string()).collect();
        std::fs::write(path(&d, LAST), mirror_text(LAST, &m, None, &ids)).unwrap();
        let mut w3 = win("w3", 13, &["x", "y"]);
        w3.sessions = vec!["s1".into()];
        for w in [&win("w1", 11, &["a"]), &w3, &win("w5", 0, &["e"])] {
            std::fs::write(window_path(&d, LAST, &w.row.id), format_window(LAST, w)).unwrap();
        }
        write_rows(&d, LAST, &[wrow("w3", 13), wrow("w1", 11), wrow("w2", 12)]).unwrap();
        let back = read_set(&d, LAST);
        assert_eq!(back.iter().map(|w| w.row.id.as_str()).collect::<Vec<_>>(), ["w1", "w3", "w5"]);
        assert_eq!(back[1].sessions, ["s1", ""]);
        assert_eq!(back[2].row, wrow("w5", 0), "a listed id without a row");
        for id in ["w1", "w3", "w5"] {
            std::fs::remove_file(window_path(&d, LAST, id)).unwrap();
        }
        let back = read_set(&d, LAST);
        assert_eq!((back.len(), back[0].row.clone(), back[0].tabs.clone()), (1, wrow("w1", 0), m));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn write_set_replaces_the_set_and_skips_an_unchanged_write() {
        let d = haetty_testkit::run_dir("winset-write-set");
        write_set(&d, SAVED, &[win("w1", 1, &["a"]), win("w2", 2, &["b"]), win("w3", 3, &["c"])]).unwrap();
        assert_eq!(read_set(&d, SAVED).len(), 3);
        write_set(&d, SAVED, &[win("w2", 2, &["b2"]), win("w2", 9, &["dup"]), win("x", 9, &["bad"])]).unwrap();
        assert!(!d.join("saved/w1.tsv").exists() && !d.join("saved/w3.tsv").exists());
        assert_eq!(read_set(&d, SAVED), [win("w2", 2, &["b2"])]);
        assert_eq!(read_rows(&d, SAVED), [wrow("w2", 2)]);
        let text = mirror(&d, SAVED);
        assert!(text.starts_with("# haetty tabs \"saved\": 1 tab(s)."));
        assert_eq!(text.lines().nth(1), Some("#windows w2"));
        assert_eq!(parse(&text), win("w2", 2, &["b2"]).tabs);
        let stamp = std::fs::metadata(path(&d, SAVED)).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        write_set(&d, SAVED, &[win("w2", 2, &["b2"])]).unwrap();
        assert_eq!(std::fs::metadata(path(&d, SAVED)).unwrap().modified().unwrap(), stamp);
        write_set(&d, SAVED, &[]).unwrap();
        assert!(!path(&d, SAVED).exists() && !d.join(SAVED).exists());
        assert!(!d.join(".lock").exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_window_writes_only_while_it_owns_its_row() {
        let d = haetty_testkit::run_dir("winset-own");
        assert!(write_window(&d, LAST, &win("w1", 10, &["a", "b"])).unwrap());
        assert_eq!(mirror(&d, LAST).lines().nth(1), Some("#windows w1"));
        let moved = SavedWindow { sessions: vec!["sid".into()], ..win("w2", 10, &["moved"]) };
        assert!(write_window(&d, LAST, &moved).unwrap());
        let text = mirror(&d, LAST);
        assert_eq!(text.lines().nth(1), Some("#windows w1,w2"));
        assert_eq!(names(&parse(&text)), ["a", "b"], "the moved tab is not in the mirror");
        let ask = Ask { wanted: Some("w2"), owner: Some(10), restore: true, ..Ask::default() };
        let s = start(&d, &ask, 20, &up(&[10, 20]));
        let Start::Member { me } = s else { panic!("{s:?}") };
        assert_eq!((me.row.clone(), me.sessions.clone()), (wrow("w2", 20), vec!["sid".to_string()]));
        let before = std::fs::read(window_path(&d, LAST, "w2")).unwrap();
        assert!(!write_window(&d, LAST, &win("w2", 10, &["stale"])).unwrap());
        assert_eq!(std::fs::read(window_path(&d, LAST, "w2")).unwrap(), before);
        assert_eq!(row_of(&d, LAST, "w2"), Some(wrow("w2", 20)));
        assert!(write_window(&d, LAST, &win("w2", 20, &["moved", "new"])).unwrap());
        assert_eq!(names(&read_set(&d, LAST)[1].tabs), ["moved", "new"]);
        assert!(write_window(&d, LAST, &win("w0", 20, &["x"])).is_err());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn update_row_changes_an_owned_row_and_the_mirror_follows_closing() {
        let d = haetty_testkit::run_dir("winset-update");
        write_window(&d, LAST, &win("w1", 10, &["a"])).unwrap();
        write_window(&d, LAST, &win("w2", 11, &["b"])).unwrap();
        assert!(!update_row(&d, LAST, "w3", 10, &mut |r| r.cols = 1).unwrap());
        assert!(!update_row(&d, LAST, "w1", 11, &mut |r| r.cols = 1).unwrap());
        assert_eq!(row_of(&d, LAST, "w1"), Some(wrow("w1", 10)));
        let stamp = std::fs::metadata(rows_path(&d, LAST)).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(update_row(&d, LAST, "w1", 10, &mut |_| {}).unwrap());
        assert!(update_row(&d, LAST, "w1", 10, &mut |r| r.id = "w9".into()).unwrap());
        assert_eq!(std::fs::metadata(rows_path(&d, LAST)).unwrap().modified().unwrap(), stamp, "no change, no write");
        assert!(update_row(&d, LAST, "w1", 10, &mut |r| {
            r.x = Some(5);
            r.monitor = "DP-1".into();
            r.scale = 1.5;
        })
        .unwrap());
        let r1 = row_of(&d, LAST, "w1").unwrap();
        assert_eq!((r1.x, r1.monitor.as_str(), r1.scale), (Some(5), "DP-1", 1.5));
        assert_eq!(names(&parse(&mirror(&d, LAST))), ["a"]);
        update_row(&d, LAST, "w1", 10, &mut |r| r.closed_ms = 100_000).unwrap();
        assert_eq!(names(&parse(&mirror(&d, LAST))), ["b"], "w1 closed while w2 runs: w2 is what comes back");
        update_row(&d, LAST, "w2", 11, &mut |r| r.closed_ms = 100_000 + GROUP_MS).unwrap();
        assert_eq!(names(&parse(&mirror(&d, LAST))), ["a"], "closed together: both come back, w1 first");
        update_row(&d, LAST, "w2", 11, &mut |r| r.closed_ms = 100_001 + GROUP_MS).unwrap();
        assert_eq!(names(&parse(&mirror(&d, LAST))), ["b"], "w1 closed alone before");
        update_row(&d, LAST, "w2", 11, &mut |r| {
            r.closed_ms = 0;
            r.ended = true;
        })
        .unwrap();
        assert_eq!(names(&parse(&mirror(&d, LAST))), ["b"]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn dropping_windows_empties_the_set_but_keeps_a_reservation() {
        let d = haetty_testkit::run_dir("winset-drop");
        write_window(&d, LAST, &win("w1", 10, &["a"])).unwrap();
        write_window(&d, LAST, &win("w2", 11, &["b"])).unwrap();
        assert_eq!(reserve_window(&d, LAST, 12, &up(&[10, 11, 12])).unwrap(), "w3");
        drop_window(&d, LAST, "w1").unwrap();
        assert!(!window_path(&d, LAST, "w1").exists());
        assert_eq!(mirror(&d, LAST).lines().nth(1), Some("#windows w2"));
        assert_eq!(names(&parse(&mirror(&d, LAST))), ["b"]);
        drop_window(&d, LAST, "w2").unwrap();
        assert!(!path(&d, LAST).exists());
        assert_eq!(read_rows(&d, LAST), [wrow("w3", 12)]);
        assert_eq!(open_rows(&d, LAST, &up(&[12])), [wrow("w3", 12)]);
        drop_window(&d, LAST, "w3").unwrap();
        assert!(!d.join(LAST).exists());
        save_with(&d, LAST, &win("w1", 0, &["old"]).tabs, None).unwrap();
        reserve_window(&d, LAST, 12, &up(&[12])).unwrap();
        drop_window(&d, LAST, "w1").unwrap();
        assert_eq!(names(&read_set(&d, LAST)[0].tabs), ["old"], "an old file is not the folder's to remove");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn open_rows_are_the_live_windows_not_closed_or_ended() {
        let d = haetty_testkit::run_dir("winset-open");
        let rows = [
            wrow("w1", 10),
            WindowRow { ended: true, ..wrow("w2", 11) },
            WindowRow { closed_ms: 5, ..wrow("w3", 12) },
            wrow("w4", 13),
            wrow("w5", 0),
        ];
        write_rows(&d, LAST, &rows).unwrap();
        assert_eq!(open_rows(&d, LAST, &up(&[10, 11, 12])), [wrow("w1", 10)]);
        assert!(open_rows(&d, SAVED, &|_| true).is_empty());
        assert!(!alive(0));
        assert!(alive(std::process::id()));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn restorable_keeps_unclosed_windows_or_the_last_group_closed_together() {
        let w = |id: &str, closed: u64| SavedWindow {
            row: WindowRow { closed_ms: closed, ..wrow(id, 0) },
            ..SavedWindow::default()
        };
        let ids = |v: &[SavedWindow]| v.iter().map(|w| w.row.id.clone()).collect::<Vec<_>>();
        let (r, x) = restorable(&[w("w1", 0), w("w2", 100), w("w3", 0)]);
        assert_eq!((ids(&r), ids(&x)), (vec!["w1".to_string(), "w3".into()], vec!["w2".to_string()]));
        let (r, x) = restorable(&[w("w1", 10_000), w("w3", 20_000), w("w2", 14_999), w("w4", 15_000)]);
        assert_eq!((ids(&r), ids(&x)), (vec!["w3".to_string(), "w4".into()], vec!["w1".to_string(), "w2".into()]));
        let (r, x) = restorable(&[w("w1", 7)]);
        assert_eq!((ids(&r), x.len()), (vec!["w1".to_string()], 0));
        assert_eq!(restorable(&[]), (vec![], vec![]));
    }

    #[test]
    fn assign_gives_each_running_session_to_one_row_earlier_windows_first() {
        let with_id = |id: &str, s: SessionInfo| SessionInfo { id: id.into(), ..s };
        let pool = vec![
            with_id("s1", live("/bin/sh", &[], "/home", "", true)),
            with_id("s2", live("/bin/sh", &[], "/home", "", true)),
            with_id("s3", live("/bin/sh", &[], "/home", "", true)),
        ];
        let a = assign(&[win("w1", 0, &["a", "b"]), win("w2", 0, &["c", "d"])], &pool);
        assert_eq!(a, [vec![Some("s1".into()), Some("s2".into())], vec![Some("s3".into()), None]]);
    }

    struct Lcg(u64);

    impl Lcg {
        fn pick(&mut self, n: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) % n
        }
    }

    #[test]
    fn a_member_matching_its_own_sessions_finds_the_restorer_s_assignment() {
        let mut g = Lcg(7);
        let programs = ["bash", "zsh"];
        let folders = ["/a", "/b"];
        let convos = ["", "", "c1", "c2"];
        for _ in 0..400 {
            let windows: Vec<SavedWindow> = (0..1 + g.pick(4))
                .map(|k| {
                    let tabs: Vec<SavedTab> = (0..g.pick(5))
                        .map(|_| SavedTab {
                            program: programs[g.pick(2) as usize].into(),
                            cwd: folders[g.pick(2) as usize].into(),
                            claude_session: convos[g.pick(4) as usize].into(),
                            host: if g.pick(5) == 0 { "h".into() } else { String::new() },
                            ..SavedTab::default()
                        })
                        .collect();
                    SavedWindow { row: wrow(&window_id(k as u32 + 1), 0), tabs, ..SavedWindow::default() }
                })
                .collect();
            let pool: Vec<SessionInfo> = (0..g.pick(9))
                .map(|i| SessionInfo {
                    id: format!("s{i}"),
                    ..live(
                        programs[g.pick(2) as usize],
                        &[],
                        folders[g.pick(2) as usize],
                        convos[g.pick(4) as usize],
                        g.pick(4) != 0,
                    )
                })
                .collect();
            let a = assign(&windows, &pool);
            assert_eq!(a.len(), windows.len());
            assert_eq!(a[0], matched(&windows[0].tabs, &pool));
            let given: Vec<&String> = a.iter().flatten().flatten().collect();
            for (i, s) in given.iter().enumerate() {
                assert!(!given[..i].contains(s), "{s} given twice");
            }
            for (k, w) in windows.iter().enumerate() {
                let mine: Vec<SessionInfo> =
                    pool.iter().filter(|s| a[k].iter().flatten().any(|id| id == &s.id)).cloned().collect();
                assert_eq!(matched(&w.tabs, &mine), a[k]);
            }
        }
    }

    #[test]
    fn reserve_takes_the_lowest_free_id_and_retires_a_closed_window() {
        let d = haetty_testkit::run_dir("winset-reserve");
        let all = up(&[10, 11, 12, 13, 14]);
        assert_eq!(reserve_window(&d, LAST, 10, &all).unwrap(), "w1");
        assert_eq!(reserve_window(&d, LAST, 11, &all).unwrap(), "w2");
        write_window(&d, LAST, &win("w1", 10, &["a"])).unwrap();
        write_window(&d, LAST, &win("w2", 11, &["b", "c"])).unwrap();
        update_row(&d, LAST, "w2", 11, &mut |r| r.closed_ms = 50).unwrap();
        assert_eq!(reserve_window(&d, LAST, 12, &all).unwrap(), "w3", "w2 is closed but its process still runs");
        assert_eq!(reserve_window(&d, LAST, 13, &up(&[10, 12])).unwrap(), "w2");
        assert_eq!(row_of(&d, LAST, "w2"), Some(wrow("w2", 13)));
        assert!(!window_path(&d, LAST, "w2").exists());
        assert_eq!(mirror(&d, LAST).lines().nth(1), Some("#windows w1"));
        assert_eq!(names(&load(&d, CLOSED).unwrap()), ["b", "c"], "its tabs can be reopened");
        update_row(&d, LAST, "w1", 10, &mut |r| r.closed_ms = 0).unwrap();
        assert_eq!(reserve_window(&d, LAST, 14, &up(&[])).unwrap(), "w4", "a crashed window keeps its id");
        let full: Vec<WindowRow> = (1..=MAX_WINDOWS).map(|n| wrow(&window_id(n), 10)).collect();
        write_rows(&d, LAST, &full).unwrap();
        assert!(reserve_window(&d, LAST, 14, &all).is_err());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_window_told_its_id_is_a_member_and_claims_its_row() {
        let d = haetty_testkit::run_dir("winset-member");
        let mut w2 = win("w2", 10, &["moved"]);
        w2.row.closed_ms = 9;
        w2.row.ended = true;
        w2.sessions = vec!["sid".into()];
        w2.layout = Some(LAYOUT.into());
        write_window(&d, LAST, &w2).unwrap();
        let s = st(&d, Some("w2"), false, 20, &up(&[10, 20]));
        let want = SavedWindow { row: wrow("w2", 20), ..w2.clone() };
        assert_eq!(s, Start::Member { me: want });
        assert_eq!(row_of(&d, LAST, "w2"), Some(wrow("w2", 20)));
        let s = st(&d, Some("w7"), true, 21, &up(&[]));
        assert_eq!(s, Start::Member { me: SavedWindow { row: wrow("w7", 21), ..SavedWindow::default() } });
        assert_eq!(row_of(&d, LAST, "w7"), Some(wrow("w7", 21)));
        assert!(!path(&d, PREVIOUS).exists(), "a member never rotates");
        let s = st(&d, Some("w0"), true, 22, &up(&[20]));
        assert!(matches!(s, Start::Join { .. }), "a bad id is not a window id: {s:?}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_start_while_a_window_runs_joins_or_adopts_and_never_rotates() {
        let d = haetty_testkit::run_dir("winset-join");
        write_window(&d, LAST, &win("w1", 10, &["a", "b"])).unwrap();
        save_with(&d, PREVIOUS, &win("w1", 0, &["p"]).tabs, None).unwrap();
        let previous = std::fs::read(path(&d, PREVIOUS)).unwrap();
        let last = mirror(&d, LAST);
        let s = st(&d, None, true, 20, &up(&[10, 20]));
        assert_eq!(s, Start::Join { me: SavedWindow { row: wrow("w2", 20), ..SavedWindow::default() } });
        assert_eq!(std::fs::read(path(&d, PREVIOUS)).unwrap(), previous);
        assert_eq!(mirror(&d, LAST), last);
        write_window(&d, LAST, &win("w3", 11, &["crashed"])).unwrap();
        write_window(
            &d,
            LAST,
            &SavedWindow { row: WindowRow { ended: true, ..wrow("w4", 12) }, ..win("w4", 12, &["lost"]) },
        )
        .unwrap();
        let alive_now = up(&[10, 12, 20, 30]);
        let s = st(&d, None, true, 30, &alive_now);
        assert_eq!(
            s,
            Start::Adopt { me: SavedWindow { row: wrow("w4", 30), ..win("w4", 30, &["lost"]) } },
            "the window that ended (an update restart) before one that crashed earlier"
        );
        let s = st(&d, None, true, 31, &up(&[10, 12, 20, 30, 31]));
        assert_eq!(s, Start::Adopt { me: SavedWindow { row: wrow("w3", 31), ..win("w3", 31, &["crashed"]) } });
        let s = st(&d, None, true, 32, &up(&[10, 20, 30, 31, 32]));
        assert_eq!(s, Start::Join { me: SavedWindow { row: wrow("w5", 32), ..SavedWindow::default() } });
        write_window(&d, LAST, &win("w6", 13, &["crashed again"])).unwrap();
        let s = st(&d, None, false, 33, &up(&[10, 20, 30, 31, 32, 33]));
        assert_eq!(s, Start::Join { me: SavedWindow { row: wrow("w7", 33), ..SavedWindow::default() } });
        assert_eq!(std::fs::read(path(&d, PREVIOUS)).unwrap(), previous);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_first_start_restores_every_window_and_rotates_the_set() {
        let d = haetty_testkit::run_dir("winset-restore");
        let mut w1 = win("w1", 10, &["a", "b"]);
        w1.layout = Some(LAYOUT.into());
        w1.sessions = vec!["s1".into(), "s2".into()];
        w1.row.x = Some(40);
        let w2 = SavedWindow { row: WindowRow { closed_ms: 5_000, ..wrow("w2", 11) }, ..win("w2", 11, &["c", "d"]) };
        let w3 = SavedWindow { row: WindowRow { ended: true, cols: 90, ..wrow("w3", 12) }, ..win("w3", 12, &["e"]) };
        for w in [&w1, &w2, &w3] {
            write_window(&d, LAST, w).unwrap();
        }
        let s = st(&d, None, true, 20, &up(&[20]));
        let mine = |w: &SavedWindow| {
            let mut w = w.clone();
            w.row.pid = 20;
            w.row.closed_ms = 0;
            w.row.ended = false;
            w
        };
        assert_eq!(s, Start::Restore { me: mine(&w1), others: vec![mine(&w3)] });
        assert_eq!(read_set(&d, LAST), [mine(&w1), mine(&w3)]);
        assert_eq!(mirror(&d, LAST).lines().nth(1), Some("#windows w1,w3"));
        let previous = read_set(&d, PREVIOUS);
        assert_eq!(previous.iter().map(|w| w.row.id.as_str()).collect::<Vec<_>>(), ["w1", "w3"]);
        assert_eq!(
            (previous[0].row.x, previous[0].layout.as_deref(), previous[1].row.cols),
            (Some(40), Some(LAYOUT), 90)
        );
        assert!(previous.iter().all(|w| w.sessions.iter().all(String::is_empty)));
        assert_eq!(
            names(&load(&d, CLOSED).unwrap()),
            ["c", "d"],
            "the window closed alone goes to Reopen a closed tab"
        );
        assert!(!window_path(&d, LAST, "w2").exists());
        let s = st(&d, None, true, 30, &up(&[20, 30]));
        assert_eq!(
            s,
            Start::Join { me: SavedWindow { row: wrow("w2", 30), ..SavedWindow::default() } },
            "the restorer's reservation"
        );
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn windows_closed_together_all_come_back() {
        let d = haetty_testkit::run_dir("winset-together");
        for (id, closed) in [("w1", 100_000), ("w2", 100_900), ("w3", 90_000)] {
            write_window(
                &d,
                LAST,
                &SavedWindow { row: WindowRow { closed_ms: closed, ..wrow(id, 10) }, ..win(id, 10, &[id]) },
            )
            .unwrap();
        }
        let s = st(&d, None, true, 20, &up(&[20]));
        let Start::Restore { me, others } = s else { panic!("{s:?}") };
        assert_eq!((me.row.id.as_str(), others.len(), others[0].row.id.as_str()), ("w1", 1, "w2"));
        assert_eq!(names(&load(&d, CLOSED).unwrap()), ["w3"]);
        assert_eq!(read_set(&d, PREVIOUS).len(), 2);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn an_old_single_file_rotates_as_today_and_becomes_window_w1() {
        let d = haetty_testkit::run_dir("winset-rotate-old");
        let tabs = vec![t("one", false), SavedTab { pane: 1, ..t("two", true) }];
        save_with(&d, LAST, &tabs, Some(LAYOUT)).unwrap();
        std::fs::create_dir_all(d.join("previous")).unwrap();
        std::fs::write(d.join("previous/w2.tsv"), "stale").unwrap();
        let s = st(&d, None, true, 20, &up(&[20]));
        let me = SavedWindow {
            row: wrow("w1", 20),
            tabs: tabs.clone(),
            sessions: vec![String::new(); 2],
            layout: Some(LAYOUT.into()),
        };
        assert_eq!(s, Start::Restore { me: me.clone(), others: vec![] });
        assert_eq!(mirror(&d, PREVIOUS), format_with(PREVIOUS, &tabs, Some(LAYOUT)), "previous.tsv as today");
        assert!(!d.join("previous").exists());
        assert_eq!(read_set(&d, LAST), [me]);
        let text = mirror(&d, LAST);
        assert_eq!(text.lines().nth(1), Some("#windows w1"));
        assert_eq!(load_with(&d, LAST), (tabs, Some(LAYOUT.into())));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn with_nothing_to_restore_or_restore_off_the_window_is_a_fresh_w1() {
        let d = haetty_testkit::run_dir("winset-fresh");
        let fresh = |pid| Start::Fresh { me: SavedWindow { row: wrow("w1", pid), ..SavedWindow::default() } };
        assert_eq!(st(&d, None, true, 20, &up(&[])), fresh(20));
        std::fs::write(path(&d, LAST), "# haetty tabs \"last\": 0 tab(s).\n").unwrap();
        assert_eq!(st(&d, None, true, 21, &up(&[])), fresh(21));
        assert!(!path(&d, LAST).exists() && !path(&d, PREVIOUS).exists());
        assert!(write_window(&d, LAST, &win("w1", 21, &["a"])).unwrap());
        assert!(write_window(&d, LAST, &win("w2", 11, &["b"])).unwrap());
        save_with(&d, PREVIOUS, &win("w1", 0, &["p"]).tabs, None).unwrap();
        let previous = std::fs::read(path(&d, PREVIOUS)).unwrap();
        assert_eq!(st(&d, None, false, 22, &up(&[22])), fresh(22));
        assert!(!path(&d, LAST).exists() && !window_path(&d, LAST, "w2").exists());
        assert_eq!(read_rows(&d, LAST), [wrow("w1", 22)]);
        assert_eq!(std::fs::read(path(&d, PREVIOUS)).unwrap(), previous);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn two_starts_at_once_restore_the_set_once() {
        let d = haetty_testkit::run_dir("winset-race");
        write_window(&d, LAST, &win("w1", 10, &["a"])).unwrap();
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| st(&d, None, true, 20, &up(&[20, 30])));
            let b = s.spawn(|| st(&d, None, true, 30, &up(&[20, 30])));
            (a.join().unwrap(), b.join().unwrap())
        });
        let restores = [&a, &b].iter().filter(|s| matches!(s, Start::Restore { .. })).count();
        let joins = [&a, &b].iter().filter(|s| matches!(s, Start::Join { .. })).count();
        assert_eq!((restores, joins), (1, 1), "{a:?} {b:?}");
        assert!(!d.join(".lock").exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_start_that_cannot_take_the_lock_opens_outside_the_set_and_leaves_it_alone() {
        let d = haetty_testkit::run_dir("winset-busy-lock");
        let mut saved = win("w1", 10, &["a", "b"]);
        saved.row.closed_ms = 50;
        write_window(&d, LAST, &saved).unwrap();
        let mirrored = mirror(&d, LAST);
        let rows = read_rows(&d, LAST);
        let outside =
            Start::Join { me: SavedWindow { row: WindowRow { pid: 20, ..Default::default() }, ..Default::default() } };
        let held = lock(&d).unwrap();
        let t = std::time::Instant::now();
        assert_eq!(st(&d, None, false, 20, &up(&[20])), outside);
        assert!(t.elapsed() >= LOCK_WAIT, "{:?}", t.elapsed());
        assert_eq!(st(&d, Some("w1"), true, 20, &up(&[20])), outside);
        assert_eq!(mirror(&d, LAST), mirrored);
        assert_eq!(read_rows(&d, LAST), rows);
        assert!(window_path(&d, LAST, "w1").is_file());
        drop(held);
        assert_eq!(read_set(&d, LAST), [saved]);
        assert!(matches!(st(&d, None, true, 20, &up(&[20])), Start::Restore { .. }));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn two_starts_that_cannot_take_the_lock_both_stay_outside_the_set() {
        let d = haetty_testkit::run_dir("winset-busy-lock-race");
        let mut saved = win("w1", 10, &["a", "b"]);
        saved.row.closed_ms = 50;
        write_window(&d, LAST, &saved).unwrap();
        let rows = read_rows(&d, LAST);
        let held = lock(&d).unwrap();
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| st(&d, None, true, 20, &up(&[20, 30])));
            let b = s.spawn(|| st(&d, None, true, 30, &up(&[20, 30])));
            (a.join().unwrap(), b.join().unwrap())
        });
        for (s, pid) in [(&a, 20), (&b, 30)] {
            assert_eq!(
                *s,
                Start::Join { me: SavedWindow { row: WindowRow { pid, ..Default::default() }, ..Default::default() } }
            );
        }
        assert_eq!(read_rows(&d, LAST), rows);
        drop(held);
        assert_eq!(read_set(&d, LAST), [saved]);
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| st(&d, None, true, 20, &up(&[20, 30])));
            let b = s.spawn(|| st(&d, None, true, 30, &up(&[20, 30])));
            (a.join().unwrap(), b.join().unwrap())
        });
        let restores = [&a, &b].iter().filter(|s| matches!(s, Start::Restore { .. })).count();
        assert_eq!(restores, 1, "{a:?} {b:?}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn closed_tabs_are_written_under_the_lock() {
        let d = haetty_testkit::run_dir("winset-closed-lock");
        std::fs::create_dir_all(&d).unwrap();
        let tab = |name: &str| SavedTab { claude_session: String::new(), ..t(name, true) };
        push_closed(&d, tab("one")).unwrap();
        assert!(!d.join(".lock").exists());
        let held = lock(&d).unwrap();
        let writer = std::thread::spawn({
            let d = d.clone();
            move || push_closed(&d, tab("two"))
        });
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!(names(&load(&d, CLOSED).unwrap()), ["one"], "the writer waits for the lock");
        drop(held);
        writer.join().unwrap().unwrap();
        assert_eq!(names(&load(&d, CLOSED).unwrap()), ["two", "one"]);
        remove_closed(&d, &load(&d, CLOSED).unwrap()[0]).unwrap();
        assert_eq!(names(&load(&d, CLOSED).unwrap()), ["one"]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_set_lock_being_deleted_is_busy_on_windows_and_nothing_else_is() {
        assert_eq!(held_while_deleted(&io::Error::from(io::ErrorKind::PermissionDenied)), cfg!(windows));
        assert!(!held_while_deleted(&io::Error::from(io::ErrorKind::NotFound)));
        assert!(!held_while_deleted(&io::Error::from(io::ErrorKind::AlreadyExists)));
    }

    #[test]
    fn writers_that_take_the_lock_in_turn_never_fail() {
        let d = haetty_testkit::run_dir("winset-lock-turns");
        std::fs::create_dir_all(&d).unwrap();
        let failed: Vec<String> = std::thread::scope(|s| {
            let writers: Vec<_> = (0..4)
                .map(|_| s.spawn(|| (0..300).filter_map(|_| lock(&d).err().map(|e| e.to_string())).collect::<Vec<_>>()))
                .collect();
            writers.into_iter().flat_map(|w| w.join().unwrap()).collect()
        });
        assert!(failed.is_empty(), "{} of 1200: {:?}", failed.len(), failed.first());
        assert!(!d.join(".lock").exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_lock_left_by_a_dead_process_is_taken_at_once_and_a_live_one_is_waited_for() {
        let young = Some(std::time::Duration::from_secs(1));
        let old = Some(std::time::Duration::from_secs(61));
        let dead = |_: u32| false;
        let live = |_: u32| true;
        assert!(stale_lock("4242\n", young, &dead));
        assert!(!stale_lock("4242\n", young, &live));
        assert!(stale_lock("4242\n", old, &live));
        assert!(!stale_lock("", young, &dead), "a lock whose owner has not written its pid yet");
        assert!(stale_lock("", old, &dead));
        assert!(!stale_lock("x", None, &dead));
        let d = haetty_testkit::run_dir("winset-stale-lock");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(".lock"), "4242\n").unwrap();
        let t = std::time::Instant::now();
        let l = lock_with(&d, &up(&[])).unwrap();
        assert!(t.elapsed() < std::time::Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(std::fs::read_to_string(d.join(".lock")).unwrap().trim(), std::process::id().to_string());
        drop(l);
        assert!(!d.join(".lock").exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn assign_gives_each_window_the_sessions_its_column_names_before_matching() {
        let with_id = |id: &str, s: SessionInfo| SessionInfo { id: id.into(), ..s };
        let pool = vec![
            with_id("s1", live("/bin/sh", &[], "/home", "", true)),
            with_id("s2", live("/bin/sh", &[], "/home", "", true)),
            with_id("s3", live("/bin/sh", &[], "/home", "", true)),
            with_id("s4", live("/bin/sh", &[], "/home", "", true)),
        ];
        let named = |id: &str, names: &[&str], sessions: &[&str]| SavedWindow {
            sessions: sessions.iter().map(|s| s.to_string()).collect(),
            ..win(id, 0, names)
        };
        let w1 = named("w1", &["a", "b"], &["s1", "s3"]);
        let w2 = named("w2", &["c"], &["s2"]);
        assert_eq!(
            assign(&[w1.clone(), w2.clone()], &pool),
            [vec![Some("s1".into()), Some("s3".into())], vec![Some("s2".into())]]
        );
        let stale = named("w1", &["a", "b"], &["gone", "s3"]);
        assert_eq!(
            assign(&[stale, w2.clone()], &pool),
            [vec![Some("s1".into()), Some("s3".into())], vec![Some("s2".into())]]
        );
        let other_program = SessionInfo { program: "/bin/vi".into(), ..pool[2].clone() };
        let pool2 = vec![pool[0].clone(), pool[1].clone(), other_program, pool[3].clone()];
        assert_eq!(assign(&[w1, w2], &pool2), [vec![Some("s1".into()), Some("s4".into())], vec![Some("s2".into())]]);
    }

    #[test]
    fn a_restore_keeps_the_session_column_so_look_alike_shells_go_back_to_their_windows() {
        let d = haetty_testkit::run_dir("winset-restore-column");
        let w1 = SavedWindow { sessions: vec!["s1".into(), "s3".into()], ..win("w1", 10, &["a", "b"]) };
        let w2 = SavedWindow { sessions: vec!["s2".into()], ..win("w2", 11, &["c"]) };
        write_window(&d, LAST, &w1).unwrap();
        write_window(&d, LAST, &w2).unwrap();
        let Start::Restore { me, others } = st(&d, None, true, 20, &up(&[20])) else { panic!() };
        assert_eq!((me.sessions.clone(), others[0].sessions.clone()), (w1.sessions.clone(), w2.sessions.clone()));
        assert!(read_set(&d, PREVIOUS).iter().all(|w| w.sessions.iter().all(String::is_empty)));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_row_with_this_process_s_own_pid_is_not_a_running_window() {
        let d = haetty_testkit::run_dir("winset-own-pid");
        write_window(&d, LAST, &win("w1", 20, &["a", "b"])).unwrap();
        let s = st(&d, None, true, 20, &up(&[20]));
        let Start::Restore { me, others } = s else { panic!("{s:?}") };
        assert_eq!((names(&me.tabs), others.len()), (vec!["a", "b"], 0));
        assert!(path(&d, PREVIOUS).exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_window_id_another_running_window_owns_is_not_taken_over() {
        let d = haetty_testkit::run_dir("winset-claim-owner");
        write_window(&d, LAST, &win("w1", 10, &["mine"])).unwrap();
        let ask = Ask { wanted: Some("w1"), restore: true, ..Ask::default() };
        let s = start(&d, &ask, 20, &up(&[10, 20]));
        assert_eq!(s, Start::Join { me: SavedWindow { row: wrow("w2", 20), ..SavedWindow::default() } });
        assert_eq!(row_of(&d, LAST, "w1"), Some(wrow("w1", 10)));
        let by_owner = Ask { owner: Some(10), ..ask };
        let Start::Member { me } = start(&d, &by_owner, 30, &up(&[10, 20, 30])) else { panic!() };
        assert_eq!((me.row.id.as_str(), me.row.pid, names(&me.tabs)), ("w1", 30, vec!["mine"]));
        let s = start(&d, &ask, 40, &up(&[20, 40]));
        assert!(matches!(s, Start::Member { .. }), "its owner is gone: {s:?}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_window_for_one_session_never_rotates_restores_or_adopts() {
        let d = haetty_testkit::run_dir("winset-one-session");
        let mut w1 = win("w1", 10, &["a", "b"]);
        w1.row.closed_ms = 5;
        write_window(&d, LAST, &w1).unwrap();
        let last = mirror(&d, LAST);
        let ask = Ask { one_session: true, restore: true, ..Ask::default() };
        let s = start(&d, &ask, 20, &up(&[20]));
        assert_eq!(
            s,
            Start::Join { me: SavedWindow { row: WindowRow { pid: 20, ..Default::default() }, ..Default::default() } }
        );
        assert_eq!(mirror(&d, LAST), last);
        assert!(!path(&d, PREVIOUS).exists());
        assert_eq!(read_set(&d, LAST), [w1.clone()]);
        let s = start(&d, &Ask { restore: false, ..ask }, 21, &up(&[21]));
        assert!(matches!(&s, Start::Join { me } if me.row.id.is_empty()), "{s:?}");
        assert_eq!(read_set(&d, LAST), [w1]);
        write_window(&d, LAST, &win("w2", 30, &["running"])).unwrap();
        write_window(&d, LAST, &win("w3", 31, &["crashed"])).unwrap();
        let s = start(&d, &ask, 22, &up(&[22, 30]));
        assert_eq!(
            s,
            Start::Join { me: SavedWindow { row: wrow("w1", 22), ..SavedWindow::default() } },
            "with a window running it joins the set; the crashed w3 is left for an adopting start"
        );
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_last_window_that_saved_no_tabs_leaves_previous_as_it_was() {
        let d = haetty_testkit::run_dir("winset-empty-previous");
        save_with(&d, PREVIOUS, &win("w1", 0, &["p"]).tabs, None).unwrap();
        let previous = std::fs::read(path(&d, PREVIOUS)).unwrap();
        write_window(
            &d,
            LAST,
            &SavedWindow { row: WindowRow { closed_ms: 50, ..wrow("w1", 10) }, ..win("w1", 10, &[]) },
        )
        .unwrap();
        let s = st(&d, None, true, 20, &up(&[20]));
        assert_eq!(s, Start::Fresh { me: SavedWindow { row: wrow("w1", 20), ..SavedWindow::default() } });
        assert_eq!(std::fs::read(path(&d, PREVIOUS)).unwrap(), previous);
        assert!(!path(&d, LAST).exists());
        write_window(&d, LAST, &win("w1", 20, &[])).unwrap();
        write_window(&d, LAST, &win("w2", 21, &["kept"])).unwrap();
        let s = st(&d, None, true, 30, &up(&[30]));
        let Start::Restore { me, others } = s else { panic!("{s:?}") };
        assert_eq!((me.row.id.as_str(), others.len()), ("w2", 0));
        assert_eq!(read_set(&d, PREVIOUS).iter().map(|w| w.row.id.as_str()).collect::<Vec<_>>(), ["w2"]);
        haetty_testkit::remove_dir_all(&d);
    }
}
