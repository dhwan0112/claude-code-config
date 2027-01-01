use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use haetty_core::GridSize;
use haetty_proto::client::RemoteSession;
use haetty_proto::wire::{CreateSpec, SessionInfo, SessionState};
use haetty_proto::Client;

use super::{Tab, TabSpec, UserEvent, Win};
use crate::bridges::{self, Connected, Link, State};
use crate::config::{RemoteShell, SshHost};
use crate::tabsets::SavedTab;
use crate::tsway::Target;

#[derive(Clone, Debug)]
pub(super) struct Remote {
    pub host: String,
    pub live: bool,
    pub known: bool,
    pub ts: bool,
    pub view: bool,
    pub refused: Option<String>,
}

impl Remote {
    fn waits_on(&self, host: &str) -> bool {
        self.host == host && !self.live && self.refused.is_none()
    }

    fn refuse(&mut self, why: &str) {
        self.refused = Some(why.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_string());
    }

    fn drop_link(&mut self) {
        self.live = false;
        self.refused = None;
    }

    fn line(&self, link: Option<String>) -> Option<String> {
        if self.live {
            return None;
        }
        let short = crate::hosts::short(&self.host);
        Some(link.unwrap_or_else(|| match &self.refused {
            Some(why) => format!("{short}: {why} · Enter to retry"),
            None => format!("{short}: connecting"),
        }))
    }

    fn start_again(&mut self, key: &str, ctrl: bool) -> bool {
        key == "enter" && !ctrl && self.refused.take().is_some()
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Reopened {
    Opened,
    AlreadyOpen,
    Failed,
}

pub(super) enum TsStart {
    Up(Client, Vec<SessionInfo>),
    ThenSsh(String),
    Failed(String),
}

fn opening_line(host: &str) -> String {
    format!("{}: opening the tab", crate::hosts::short(host))
}

pub(super) fn event_key(host: &str, id: &str) -> String {
    format!("{host}\u{1f}{id}")
}

const RESUME: &str = " --resume ";
const NOT_FROM_THE_FOLDER: &str = "set NoDefaultCurrentDirectoryInExePath=1&";

fn is_windows(os: &str) -> bool {
    os.eq_ignore_ascii_case("windows")
}

fn is_plain_for_cmd(command: &str) -> bool {
    !command.chars().any(|c| c.is_control() || "\"%^&|<>()!".contains(c))
}

fn start_there_with(
    set: &SshHost,
    os: &str,
    host: &str,
    dir: Option<&str>,
    command: Option<&str>,
) -> Result<TabSpec, String> {
    let dir = dir.filter(|d| !d.is_empty());
    let shell = match set.shell {
        Some(shell) => shell,
        None if !is_windows(os) => RemoteShell::Posix,
        None if command.is_none() => RemoteShell::PowerShell,
        None if command.is_some_and(is_plain_for_cmd) => RemoteShell::Cmd,
        None => {
            return Err(format!("ssh-host.{host}.command has a sign that needs ssh-host.{host}.shell"));
        }
    };
    let (program, mut args, run) = match shell {
        RemoteShell::Posix => {
            let words = crate::hosts::remote_command(dir, command);
            return Ok(TabSpec { program: "/bin/sh".into(), args: vec!["-c".into(), words], ..TabSpec::default() });
        }
        RemoteShell::Cmd => ("cmd.exe", vec!["/d".to_string()], "/c"),
        RemoteShell::PowerShell => ("powershell.exe", vec!["-NoLogo".to_string()], "-Command"),
    };
    if let Some(c) = command {
        let first = if set.shell.is_none() { NOT_FROM_THE_FOLDER } else { "" };
        args.extend([run.to_string(), format!("{first}{c}")]);
    }
    Ok(TabSpec { program: program.into(), args, cwd: dir.map(str::to_string), ..TabSpec::default() })
}

fn the_way(up_over_tailnet: Option<bool>, tailnet: bool, ssh: bool) -> Option<bool> {
    match (up_over_tailnet, tailnet, ssh) {
        (Some(up), ..) => Some(up),
        (None, true, true) => None,
        (None, true, false) => Some(true),
        (None, false, _) => Some(false),
    }
}

fn by_the_way(
    set: &SshHost,
    os: &str,
    over_tailnet: Option<bool>,
    make: impl Fn(&str) -> Result<TabSpec, String>,
) -> Result<TabSpec, String> {
    if set.shell.is_some() || !is_windows(os) || over_tailnet == Some(false) {
        return make("");
    }
    if over_tailnet == Some(true) {
        return make(os);
    }
    Ok(TabSpec { over_tailnet: Some(Box::new(make(os))), ..make("")? })
}

fn claude_of(set: &SshHost) -> &str {
    if set.command.is_empty() {
        "claude"
    } else {
        &set.command
    }
}

fn remote_spec(set: &SshHost, os: &str, host: &str, claude: bool) -> Result<TabSpec, String> {
    start_there_with(set, os, host, Some(&set.dir), claude.then(|| claude_of(set)))
}

fn resumed_spec(set: &SshHost, os: &str, host: &str, cwd: &str, id: &str, fork: bool) -> Result<TabSpec, String> {
    let whole = id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if id.is_empty() || id.starts_with('-') || !whole {
        return Err("not a conversation id".into());
    }
    let fork = if fork { " --fork-session" } else { "" };
    start_there_with(set, os, host, Some(cwd), Some(&format!("{}{RESUME}{id}{fork}", claude_of(set))))
}

fn remote_tab_spec(
    set: &SshHost,
    os: &str,
    up: bool,
    host: &str,
    cwd: &str,
    command: Option<&str>,
) -> Result<TabSpec, String> {
    let short = crate::hosts::short(host);
    if !up {
        return Err(format!("{short} is not connected"));
    }
    if set.login_shell() != RemoteShell::Posix || (set.shell.is_none() && is_windows(os)) {
        return Err(format!("{short} has no posix shell for a tab in a folder"));
    }
    if cwd.is_empty() || cwd.contains('\0') {
        return Err("not a folder".into());
    }
    Ok(TabSpec {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), crate::hosts::remote_command(Some(cwd), command)],
        plain: command.is_some(),
        ..TabSpec::default()
    })
}

fn saved_spec(t: &SavedTab, set: &SshHost) -> TabSpec {
    let on_windows = set
        .shell
        .map_or(["cmd.exe", "powershell.exe"].contains(&t.program.as_str()), |shell| shell != RemoteShell::Posix);
    let line = t.args.last().map_or("", |a| a.strip_prefix(NOT_FROM_THE_FOLDER).unwrap_or(a));
    let resumed = t.program != "/bin/sh" && line.contains(RESUME) && line != claude_of(set);
    let dir = if resumed { &t.cwd } else { &set.dir };
    TabSpec {
        program: t.program.clone(),
        args: t.args.clone(),
        name: Some(t.name.clone()).filter(|n| !n.is_empty()),
        custom: t.custom,
        cwd: Some(dir.clone()).filter(|d| !d.is_empty() && on_windows),
        ..TabSpec::default()
    }
}

#[derive(Debug, PartialEq)]
enum Back {
    Attach,
    ShowEnded(Option<u32>),
    Start,
    StayEnded,
}

fn back(known: Option<&str>, stays: bool, there: &[SessionInfo]) -> Back {
    let Some(id) = known else { return Back::Start };
    match there.iter().find(|s| s.id == id).map(|s| &s.state) {
        Some(SessionState::Exited { code }) => Back::ShowEnded(*code),
        Some(SessionState::Running | SessionState::Held) => Back::Attach,
        None if stays => Back::StayEnded,
        None => Back::Start,
    }
}

const NO_LIST: &str = "no answer to the session list";

struct Wanted {
    uid: crate::panes::TabId,
    number: u64,
    known: Option<String>,
    stays: bool,
    create: CreateSpec,
}

type Found = (Back, Option<String>);

pub(super) struct Opened {
    host: String,
    uid: crate::panes::TabId,
    number: u64,
    from: Arc<Client>,
    found: Result<Found, String>,
}

impl Opened {
    fn attached(
        self,
        attach: impl Fn(&Client, &str) -> Result<RemoteSession, String>,
    ) -> Result<(Back, Option<RemoteSession>), String> {
        let (way, id) = self.found?;
        let Some(id) = id else { return Ok((way, None)) };
        let session = attach(&self.from, &id).inspect_err(|_| {
            if way == Back::Start {
                let _ = self.from.close(&id);
            }
        })?;
        Ok((way, Some(session)))
    }

    fn undo(self) {
        let Ok((Back::Start, Some(id))) = self.found else { return };
        let short = crate::hosts::short(&self.host);
        log::info!("remote {short}: session {id} was made for a tab that is gone: closing it");
        if let Err(e) = self.from.close(&id) {
            log::warn!("remote {short}: session {id} could not be closed: {e}");
        }
        if !self.from.sync(UNDO_WAIT) {
            log::warn!("remote {short}: no answer after the close");
        }
    }
}

const UNDO_WAIT: Duration = Duration::from_secs(5);

pub(super) const OPENING_END: Duration = Duration::from_secs(11);

pub(super) static OPENINGS: Openings = Openings::new();

pub(super) struct Openings {
    state: Mutex<Opening>,
    idle: Condvar,
}

struct Opening {
    ended: bool,
    threads: usize,
    done: Vec<Opened>,
}

struct OneThread(&'static Openings);

impl Drop for OneThread {
    fn drop(&mut self) {
        self.0.state().threads -= 1;
        self.0.idle.notify_all();
    }
}

impl Openings {
    const fn new() -> Openings {
        Openings { state: Mutex::new(Opening { ended: false, threads: 0, done: vec![] }), idle: Condvar::new() }
    }

    fn state(&self) -> MutexGuard<'_, Opening> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn thread(&'static self) -> OneThread {
        self.state().threads += 1;
        OneThread(self)
    }

    fn put(&self, o: Opened) -> bool {
        let mut s = self.state();
        if s.ended {
            drop(s);
            o.undo();
            return false;
        }
        s.done.push(o);
        true
    }

    pub(super) fn take(&self) -> Vec<Opened> {
        std::mem::take(&mut self.state().done)
    }

    fn undo(&'static self, o: Opened) {
        let running = self.thread();
        let spawned = std::thread::Builder::new().name("haetty-open-undo".into()).spawn(move || {
            let _running = running;
            o.undo();
        });
        if let Err(e) = spawned {
            log::warn!("remote: a session made for a tab that is gone can be left on its host: {e}");
        }
    }

    pub(super) fn end(&'static self, limit: Duration) {
        let mut s = self.state();
        s.ended = true;
        let left = std::mem::take(&mut s.done);
        if s.threads > 0 {
            log::info!("a remote tab was still opening: waiting up to {} s for its host", limit.as_secs());
        }
        drop(s);
        left.into_iter().for_each(|o| self.undo(o));
        let waited = self.idle.wait_timeout_while(self.state(), limit, |s| s.threads > 0);
        if waited.unwrap_or_else(|p| p.into_inner()).0.threads > 0 {
            log::warn!("a remote tab was still opening: its host did not answer, and a session can be left there");
        }
    }
}

fn bring(c: &Client, there: &[SessionInfo], w: &Wanted) -> Result<Found, String> {
    let way = back(w.known.as_deref(), w.stays, there);
    let id = match (&way, &w.known) {
        (Back::StayEnded, _) => None,
        (Back::Attach | Back::ShowEnded(_), Some(id)) => Some(id.clone()),
        _ => Some(c.create(w.create.clone()).map_err(|e| e.to_string())?),
    };
    Ok((way, id))
}

fn open_there(
    on: &Openings,
    host: &str,
    from: &Arc<Client>,
    there: Option<Vec<SessionInfo>>,
    wanted: Vec<Wanted>,
    tell: impl Fn(),
) {
    let there = there.map_or_else(
        || {
            from.list_sessions().map_err(|e| {
                log::warn!("remote {}: no session list ({e}); nothing is started", crate::hosts::short(host));
                NO_LIST.to_string()
            })
        },
        Ok,
    );
    for w in wanted {
        if on.state().ended {
            return;
        }
        let found = there.as_ref().map_err(String::clone).and_then(|there| bring(from, there, &w));
        if on.put(Opened { host: host.to_string(), uid: w.uid, number: w.number, from: from.clone(), found }) {
            tell();
        }
    }
}

fn open_in_background(
    on: &'static Openings,
    host: &str,
    from: Arc<Client>,
    there: Option<Vec<SessionInfo>>,
    wanted: Vec<Wanted>,
    tell: impl Fn() + Send + 'static,
) -> std::io::Result<()> {
    let (host, running) = (host.to_string(), on.thread());
    std::thread::Builder::new()
        .name("haetty-open".into())
        .spawn(move || {
            let _running = running;
            open_there(on, &host, &from, there, wanted, tell)
        })
        .map(drop)
}

impl Tab {
    fn waits_to_open(&self, host: &str) -> bool {
        !self.is_desktop() && self.opening.is_none() && self.remote.as_ref().is_some_and(|r| r.waits_on(host))
    }

    fn wanted(&mut self, number: u64, create: CreateSpec) -> Wanted {
        self.opening = Some(number);
        Wanted {
            uid: self.uid,
            number,
            known: self.remote.as_ref().filter(|r| r.known).map(|_| self.session.id.clone()),
            stays: self.exited.is_some() || self.spec.plain,
            create,
        }
    }

    fn settle(
        &mut self,
        found: Result<(Back, Option<RemoteSession>), String>,
        ts: bool,
        view: bool,
    ) -> Result<Back, String> {
        self.opening = None;
        let (way, session) = found.inspect_err(|e| {
            if let Some(r) = self.remote.as_mut() {
                r.refuse(e);
            }
        })?;
        if let Some(session) = session {
            self.session = session;
        }
        match way {
            Back::StayEnded => {
                self.exited.get_or_insert(None);
            }
            Back::ShowEnded(code) => self.exited = Some(code),
            Back::Attach | Back::Start => {
                self.exited = None;
                self.size = GridSize { cols: 0, rows: 0, cell_width: 0, cell_height: 0 };
            }
        }
        if let Some(r) = self.remote.as_mut() {
            (r.live, r.known, r.ts, r.view) = (true, true, ts, view);
        }
        Ok(way)
    }

    fn link_dropped(&mut self) {
        self.opening = None;
        if let Some(r) = self.remote.as_mut() {
            r.drop_link();
        }
    }
}

impl Tab {
    pub(super) fn key(&self) -> String {
        match &self.remote {
            Some(r) => event_key(&r.host, &self.session.id),
            None => self.session.id.clone(),
        }
    }
}

impl Win {
    pub(super) fn link_at(&mut self, host: &str) -> usize {
        if let Some(k) = self.links.iter().position(|l| l.host == host) {
            return k;
        }
        self.links.push(Link::new(host));
        self.links.len() - 1
    }

    pub(super) fn link_of(&self, host: &str) -> Option<&Link> {
        self.links.iter().find(|l| l.host == host)
    }

    pub(super) fn client_of(&self, i: usize) -> Option<&Client> {
        match self.tabs.get(i)?.remote.as_ref() {
            None => Some(&self.client),
            Some(r) => self.link_of(&r.host)?.up(),
        }
    }

    pub(super) fn os_there(&self, host: &str) -> String {
        let found = self.last.found.os(host);
        let listed = || self.devices.hosts.iter().find(|h| h.name == host).map(|h| h.os.as_str());
        found.or_else(listed).unwrap_or_default().to_string()
    }

    fn over_tailnet(&self, host: &str) -> Option<bool> {
        let link = self.link_of(host);
        let up = link.filter(|l| l.up().is_some()).map(Link::by_ts);
        the_way(up, link.is_some_and(|l| l.ts.is_some()), self.cfg.ssh_host(host).daemon)
    }

    pub(super) fn open_remote(&mut self, host: &str, os: &str, claude: bool) -> Result<(), String> {
        let set = self.cfg.ssh_host(host);
        let spec = by_the_way(&set, os, self.over_tailnet(host), |os| remote_spec(&set, os, host, claude))?;
        log::info!("remote {}: a new tab ({})", crate::hosts::short(host), if claude { "claude" } else { "shell" });
        self.placeholder(host, spec, None)?;
        self.realize_or_connect(host);
        Ok(())
    }

    pub(super) fn resume_remote(&mut self, host: &str, cwd: &str, id: &str, fork: bool) -> Result<(), String> {
        let set = self.cfg.ssh_host(host);
        if !set.daemon && !self.fleet_shown(host) {
            return Err(format!("{} has no ssh-host.NAME.daemon = yes", crate::hosts::short(host)));
        }
        let spec = by_the_way(&set, &self.os_there(host), self.over_tailnet(host), |os| {
            resumed_spec(&set, os, host, cwd, id, fork)
        })?;
        log::info!("remote {}: a conversation continued in a new tab", crate::hosts::short(host));
        self.placeholder(host, spec, None)?;
        self.realize_or_connect(host);
        Ok(())
    }

    pub(super) fn open_remote_in(&mut self, host: &str, cwd: &str, command: Option<&str>) -> Result<(), String> {
        let up = self.link_of(host).and_then(Link::up).is_some();
        let set = self.cfg.ssh_host(host);
        let spec = by_the_way(&set, &self.os_there(host), self.over_tailnet(host), |os| {
            remote_tab_spec(&set, os, up, host, cwd, command)
        })?;
        log::info!("remote {}: a new tab in a folder", crate::hosts::short(host));
        self.placeholder(host, spec, None)?;
        self.realize_or_connect(host);
        Ok(())
    }

    fn placeholder(&mut self, host: &str, spec: TabSpec, id: Option<String>) -> Result<(), String> {
        self.remote_seq += 1;
        let known = id.is_some();
        let id = id.unwrap_or_else(|| format!("pending-{}", self.remote_seq));
        let size = self.grid_for_new(false);
        let remote = Remote { host: host.to_string(), live: false, known, ts: false, view: false, refused: None };
        self.push_tab(RemoteSession::unreachable(&id), spec, size, false, Some(remote))
    }

    pub(super) fn open_remote_ts(
        &mut self,
        host: &str,
        os: &str,
        claude: bool,
        target: Target,
        how: TsStart,
    ) -> Result<(), String> {
        let set = self.cfg.ssh_host(host);
        let way = the_way(matches!(how, TsStart::Up(..)).then_some(true), true, set.daemon);
        let spec = by_the_way(&set, os, way, |os| remote_spec(&set, os, host, claude))?;
        log::info!(
            "remote {}: a new tab ({}) after the tailnet way",
            crate::hosts::short(host),
            if claude { "claude" } else { "shell" }
        );
        self.placeholder(host, spec, None)?;
        let k = self.link_at(host);
        self.links[k].ts = Some(target);
        self.links[k].ssh = set.daemon;
        match how {
            TsStart::Up(client, live) => {
                self.links[k].trying_ts = true;
                self.link_up(k, client, live);
            }
            TsStart::ThenSsh(said) => {
                log::info!("remote {}: the tailnet way gave no connection, trying ssh", crate::hosts::short(host));
                self.links[k].said = said;
                self.links[k].skip_ts = true;
                self.realize_or_connect(host);
            }
            TsStart::Failed(text) => {
                self.links[k].trying_ts = true;
                self.links[k].failed(&text, Instant::now());
                self.log_link(k);
            }
        }
        self.full = true;
        self.recompose();
        Ok(())
    }

    fn realize_or_connect(&mut self, host: &str) {
        let k = self.link_at(host);
        if self.links[k].up().is_some() {
            self.realize(host, None);
        } else if !matches!(self.links[k].state, State::Connecting) {
            self.connect_link(k);
        }
        self.full = true;
        self.recompose();
    }

    pub(super) fn connect_link(&mut self, k: usize) {
        let host = self.links[k].host.clone();
        self.links[k].ssh = self.cfg.ssh_host(&host).daemon;
        match self.links[k].ts.clone() {
            Some(target) if !std::mem::take(&mut self.links[k].skip_ts) => {
                let (p, h) = (self.proxy.clone(), host);
                self.links[k].start_ts(target, move |gen, r| {
                    let _ = p.send_event(UserEvent::Link(h, gen, r));
                });
                self.log_link(k);
            }
            _ => self.connect_ssh(k),
        }
    }

    fn connect_ssh(&mut self, k: usize) {
        let host = self.links[k].host.clone();
        self.links[k].trying_ts = false;
        let set = self.cfg.ssh_host(&host);
        let rc = crate::hosts::resolve(&host).is_some_and(|r| r.remote_command);
        let cmd = match crate::remote::bridge_command(&host, &set, false, rc) {
            Ok(c) => c,
            Err(e) => {
                self.links[k].failed(&e, Instant::now());
                self.log_link(k);
                return;
            }
        };
        let (p1, p2, h1, h2) = (self.proxy.clone(), self.proxy.clone(), host.clone(), host);
        self.links[k].start(
            cmd,
            move |gen, r| {
                let _ = p1.send_event(UserEvent::Link(h1, gen, r));
            },
            move |gen, text, open| {
                let _ = p2.send_event(UserEvent::LinkSaid(h2.clone(), gen, haetty_proto::wire::Secret(text), open));
            },
        );
        self.log_link(k);
    }

    fn log_link(&self, k: usize) {
        let l = &self.links[k];
        let said = if l.said.is_empty() { String::new() } else { format!(": {}", l.said) };
        log::info!("remote {}: {} (try {}){said}", crate::hosts::short(&l.host), l.summary(), l.tries);
    }

    pub(super) fn link_done(&mut self, host: &str, gen: u64, r: Connected) {
        let Some(k) = self.links.iter().position(|l| l.host == host && l.gen == gen) else { return };
        match r.0 {
            Ok((client, live)) => self.link_up(k, client, live),
            Err(e) if self.links[k].trying_ts && self.links[k].ssh => {
                log::info!("remote {}: the tailnet way gave no connection, trying ssh", crate::hosts::short(host));
                self.links[k].said = e;
                self.connect_ssh(k);
            }
            Err(e) => {
                self.links[k].failed(&e, Instant::now());
                self.log_link(k);
            }
        }
        self.git_sync_hosts();
        self.full = true;
        self.recompose();
    }

    fn start_relay(&mut self, k: usize) {
        let host = self.links[k].host.clone();
        if self.cfg.ssh_host(&host).messages == haetty_cc::msg::Mode::Off {
            return;
        }
        let (Some(remote), Ok(ep)) = (self.links[k].shared(), haetty_proto::paths::Endpoint::default_for_user()) else {
            return;
        };
        match crate::relay::Relay::start(&host, remote, &self.cfg.machine_name(), &ep) {
            Ok(r) => {
                let short = crate::hosts::short(&host);
                if r.registered() {
                    log::info!("remote {short}: relaying messages");
                } else {
                    log::warn!("remote {short}: another client holds the far name; the relay retries");
                }
                self.links[k].relay = Some(r);
            }
            Err(e) => log::warn!("remote {}: no message relay: {e}", crate::hosts::short(&host)),
        }
    }

    fn link_up(&mut self, k: usize, client: Client, live: Vec<SessionInfo>) {
        let host = self.links[k].host.clone();
        let pid = client.daemon_pid;
        super::app_query::answers_to(&client, &self.proxy, Some(host.clone()));
        self.links[k].connected(client);
        self.start_relay(k);
        let ts = self.links[k].by_ts();
        self.ts_last.retain(|h| h != &host);
        if ts {
            self.ts_last.push(host.clone());
        }
        log::info!(
            "remote {}: connected{}, daemon pid {pid}, {} sessions",
            crate::hosts::short(&host),
            if ts { " over the tailnet" } else { "" },
            live.len()
        );
        self.realize(&host, Some(live));
        self.git_link_up(&host);
    }

    pub(super) fn link_said(&mut self, host: &str, gen: u64, text: String, open: bool) {
        let Some(k) = self.links.iter().position(|l| l.host == host && l.gen == gen) else { return };
        let asked = self.links[k].asks();
        self.links[k].prompt = text;
        self.links[k].open = open;
        if !asked && self.links[k].asks() {
            self.log_link(k);
        }
        let git = self.git_sync_hosts();
        if git || self.tabs.get(self.active).and_then(|t| t.remote.as_ref()).is_some_and(|r| r.host == host) {
            self.full = true;
            self.recompose();
        }
    }

    fn realize(&mut self, host: &str, there: Option<Vec<SessionInfo>>) {
        let mut wanted = vec![];
        let by_ts = self.link_of(host).is_some_and(Link::by_ts);
        for i in 0..self.tabs.len() {
            if self.tabs[i].waits_to_open(host) {
                if let Err(e) = self.tabs[i].spec.take_the_way(by_ts) {
                    log::warn!("remote {}: tab {}: {e}", crate::hosts::short(host), i + 1);
                    let _ = self.tabs[i].settle(Err(e), by_ts, false);
                    continue;
                }
                let create = self.create_spec(&self.tabs[i].spec, self.grid_for_tab(i));
                self.remote_seq += 1;
                wanted.push(self.tabs[i].wanted(self.remote_seq, create));
            }
        }
        if !wanted.is_empty() {
            let numbers: Vec<u64> = wanted.iter().map(|w| w.number).collect();
            if let Err(e) = self.open_waiting(host, there, wanted) {
                log::warn!("remote {}: {e}", crate::hosts::short(host));
                for t in self.tabs.iter_mut().filter(|t| t.opening.is_some_and(|n| numbers.contains(&n))) {
                    let _ = t.settle(Err(e.clone()), false, false);
                }
            }
        }
        self.start_desktops(host);
        self.relayout();
        self.save_last();
    }

    fn open_waiting(&self, host: &str, there: Option<Vec<SessionInfo>>, wanted: Vec<Wanted>) -> Result<(), String> {
        let from = self.link_of(host).and_then(Link::shared).ok_or("not connected")?;
        let proxy = self.proxy.clone();
        let tell = move || {
            let _ = proxy.send_event(UserEvent::TabOpened);
        };
        open_in_background(&OPENINGS, host, from, there, wanted, tell).map_err(|e| e.to_string())
    }

    pub(super) fn tab_opened(&mut self, o: Opened) {
        let Some(i) = self.tabs.iter().position(|t| t.uid == o.uid && t.opening == Some(o.number)) else {
            OPENINGS.undo(o);
            return;
        };
        let short = crate::hosts::short(&o.host).to_string();
        let link = self.link_of(&o.host);
        let (ts, view) = (link.is_some_and(Link::by_ts), link.is_some_and(Link::by_view));
        let known = self.tabs[i].remote.as_ref().is_some_and(|r| r.known);
        let host = o.host.clone();
        let found = o.attached(|c, id| super::attach_remote_on(c, id, event_key(&host, id), &self.proxy));
        let settled = self.tabs[i].settle(found, ts, view);
        let id = &self.tabs[i].session.id;
        let n = i + 1;
        match settled {
            Ok(Back::Start) if known => {
                log::info!("remote {short}: tab {n} has no session there any more; it starts again as session {id}")
            }
            Ok(Back::Start | Back::Attach) => log::info!("remote {short}: tab {n} = session {id} there"),
            Ok(Back::ShowEnded(code)) => {
                log::info!(
                    "remote {short}: tab {n} = session {id} there, which ended ({code:?}); it is not started again"
                )
            }
            Ok(Back::StayEnded) => {
                log::info!("remote {short}: tab {n} ended and its session is gone there; it is not started again")
            }
            Err(e) => log::warn!("remote {short}: tab {n}: {e}"),
        }
        if self.focused && i == self.active {
            self.tabs[i].session.handle.focus(true);
        }
        self.relayout();
        self.save_last();
        self.full = true;
        self.recompose();
    }

    fn create_spec(&self, spec: &TabSpec, size: GridSize) -> CreateSpec {
        CreateSpec {
            program: spec.program.clone(),
            args: spec.args.clone(),
            cwd: spec.cwd.clone(),
            env: vec![],
            size: size.into(),
            scrollback_limit: self.scrollback_limit as u64,
            default_fg: super::rgb(self.theme.foreground),
            default_bg: super::rgb(self.theme.background),
            palette: self.theme.palette.iter().map(|c| super::rgb(*c)).collect(),
            cursor_color: self.theme.cursor_color.map(super::rgb),
            claude_integration: self.claude_integration && !spec.plain,
            shell_integration: self.shell_integration,
            ide_integration: false,
            program_status: false,
            engine: self.engine.name().into(),
        }
    }

    pub(super) fn link_lost(&mut self, host: &str) {
        if let Some(k) = self.links.iter().position(|l| l.host == host) {
            if matches!(self.links[k].state, State::Up) {
                let now = Instant::now();
                self.links[k].lost(now);
                let kept = self.host_tasks.get(host).map_or(0, Vec::len);
                if kept > 0 {
                    log::info!(
                        "remote {}: {kept} worker(s) keep their last state (host unreachable)",
                        crate::hosts::short(host)
                    );
                }
                log::info!("remote {}: {}", crate::hosts::short(host), self.links[k].lost_text(now));
            }
        }
        let there = |t: &Tab| !t.is_desktop() && t.remote.as_ref().is_some_and(|r| r.host == host);
        self.tabs.iter_mut().filter(|t| there(t)).for_each(Tab::link_dropped);
        self.git_sync_hosts();
        self.full = true;
        self.recompose();
    }

    pub(super) fn links_tick(&mut self, now: Instant) -> Option<Instant> {
        let silent: Vec<String> = self.links.iter_mut().filter_map(|l| l.tick(now).then(|| l.host.clone())).collect();
        for h in silent {
            log::warn!("remote {}: no answer for {} s", crate::hosts::short(&h), bridges::SILENT.as_secs());
            self.link_lost(&h);
        }
        let mut used: Vec<String> =
            self.tabs.iter().filter_map(|t| t.remote.as_ref()).map(|r| r.host.clone()).collect();
        used.extend(self.found_keeps());
        let before = self.links.len();
        self.links.retain(|l| used.contains(&l.host));
        if self.links.len() != before {
            log::info!("remote: {} bridge(s) without a tab closed", before - self.links.len());
            let kept: Vec<String> = self.links.iter().map(|l| l.host.clone()).collect();
            self.host_tasks.retain(|h, _| kept.contains(h));
            self.host_sessions.retain(|h, _| kept.contains(h));
            self.host_seen.retain(|(h, _), _| kept.contains(h));
        }
        let wanted: Vec<String> =
            self.tabs.iter().filter_map(|t| t.remote.as_ref()).filter(|r| !r.live).map(|r| r.host.clone()).collect();
        for k in 0..self.links.len() {
            if self.links[k].due(now) && wanted.contains(&self.links[k].host) {
                self.connect_link(k);
                self.recompose();
            }
        }
        if self.git_sync_hosts() {
            self.recompose();
        }
        self.links.iter().filter(|l| wanted.contains(&l.host) || l.up().is_some()).filter_map(Link::next).min()
    }

    pub(super) fn remote_line(&self) -> Option<String> {
        let t = self.tabs.get(self.active)?;
        let r = t.remote.as_ref()?;
        r.line(self.link_of(&r.host).and_then(Link::line).or_else(|| t.opening.map(|_| opening_line(&r.host))))
    }

    pub(super) fn remote_key(&mut self, key: &str, text: Option<&str>, ctrl: bool) -> bool {
        let Some(host) = self.tabs.get(self.active).and_then(|t| t.remote.as_ref()).filter(|r| !r.live) else {
            return false;
        };
        let host = host.host.clone();
        let k = self.link_at(&host);
        if self.links[k].asks() {
            if let Some(b) = bridges::key_bytes(key, text, ctrl) {
                self.links[k].answer(&b);
            }
            return true;
        }
        let up = self.links[k].up().is_some();
        if let Some(r) = self.tabs[self.active].remote.as_mut().filter(|r| up && r.refused.is_some()) {
            if r.start_again(key, ctrl) {
                log::info!("remote {}: the tab's start is tried again (Enter)", crate::hosts::short(&host));
                self.realize_or_connect(&host);
            }
            return true;
        }
        if key == "enter" && !ctrl && self.links[k].offers_install() {
            self.offer_install(&host);
            return true;
        }
        if key == "enter" && !ctrl && matches!(self.links[k].state, State::Stopped(_) | State::Lost { .. }) {
            log::info!("remote {}: retry at once (Enter)", crate::hosts::short(&host));
            self.links[k].retry_now();
            self.connect_link(k);
            self.git_sync_hosts();
            self.recompose();
            return true;
        }
        if up && self.tabs[self.active].opening.is_some() {
            if text.is_some() || key == "enter" {
                self.show_hint(format!("not sent: the tab on {} is still opening", crate::hosts::short(&host)));
            }
            return true;
        }
        if text.is_some() || key == "enter" {
            log::info!("remote {}: a key was not sent (not connected)", crate::hosts::short(&host));
            self.show_hint(format!("not sent: {} is not connected", crate::hosts::short(&host)));
        }
        true
    }

    fn offer_install(&mut self, host: &str) {
        let spec = TabSpec {
            program: crate::asks::tab_program(),
            args: vec!["remote".into(), "install".into(), host.to_string()],
            ..TabSpec::default()
        };
        log::info!("remote {}: haetty remote install offered in a new tab", crate::hosts::short(host));
        let k = self.link_at(host);
        self.links[k].state = State::Stopped("haetty remote install runs in a new tab".into());
        if let Err(e) = self.open_spec(spec) {
            self.show_hint(format!("not started: {e}"));
        }
    }

    pub(super) fn open_saved_remote(&mut self, t: &SavedTab) -> Reopened {
        let target = Target::parse(&t.ts, self.cfg.tailnet.port);
        if !self.cfg.ssh_host(&t.host).daemon && target.is_none() {
            log::warn!(
                "tab set: {} has no ssh-host.NAME.daemon = yes now; its tab is skipped",
                crate::hosts::short(&t.host)
            );
            return Reopened::Failed;
        }
        let id = Some(t.remote_id.clone()).filter(|s| !s.is_empty());
        let open = self.tabs.iter().any(|x| {
            x.remote.as_ref().is_some_and(|r| r.host == t.host) && id.as_deref() == Some(x.session.id.as_str())
        });
        if open {
            return Reopened::AlreadyOpen;
        }
        let spec = saved_spec(t, &self.cfg.ssh_host(&t.host));
        let before = self.tabs.len();
        match self.placeholder(&t.host, spec, id) {
            Ok(()) => {
                self.restore_width(before, t.width);
                if target.is_some() {
                    let k = self.link_at(&t.host);
                    self.links[k].ts = target;
                }
                self.realize_or_connect(&t.host);
                Reopened::Opened
            }
            Err(e) => {
                log::warn!("tab set: a remote tab: {e}");
                Reopened::Failed
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_tab_runs_the_shell_of_its_host() {
        let posix = SshHost { daemon: true, dir: "/w/my proj".into(), ..SshHost::default() };
        for claude in [false, true] {
            let s = remote_spec(&posix, "linux", "pauli", claude).unwrap();
            let words = crate::hosts::remote_command(Some("/w/my proj"), claude.then_some("claude"));
            assert_eq!((s.program.as_str(), s.args, s.cwd), ("/bin/sh", vec!["-c".to_string(), words], None));
        }
        let cmd = SshHost {
            shell: Some(RemoteShell::Cmd),
            dir: r"C:\w\my proj".into(),
            command: "claude --model sonnet".into(),
            ..posix.clone()
        };
        let s = remote_spec(&cmd, "linux", "pauli", false).unwrap();
        assert_eq!(
            (s.program.as_str(), s.args, s.cwd.as_deref()),
            ("cmd.exe", vec!["/d".to_string()], Some(r"C:\w\my proj"))
        );
        assert_eq!(remote_spec(&cmd, "linux", "pauli", true).unwrap().args, ["/d", "/c", "claude --model sonnet"]);
        let ps = SshHost { shell: Some(RemoteShell::PowerShell), ..SshHost::default() };
        let s = remote_spec(&ps, "linux", "pauli", true).unwrap();
        assert_eq!(
            (s.program.as_str(), s.args, s.cwd),
            ("powershell.exe", vec!["-NoLogo".into(), "-Command".into(), "claude".into()], None)
        );
        assert_eq!(remote_spec(&ps, "linux", "pauli", false).unwrap().args, ["-NoLogo"]);
    }

    #[test]
    fn a_saved_tab_whose_session_is_gone_starts_again_where_a_new_tab_of_its_host_would() {
        let posix = SshHost { daemon: true, dir: "/w/my proj".into(), ..SshHost::default() };
        let made = remote_spec(&posix, "linux", "pauli", false).unwrap();
        let t = SavedTab {
            name: "build".into(),
            cwd: "/w/elsewhere".into(),
            program: made.program.clone(),
            args: made.args.clone(),
            host: "kramers".into(),
            remote_id: "s9".into(),
            ..SavedTab::default()
        };
        let s = saved_spec(&t, &posix);
        assert_eq!((&s.program, &s.args, s.cwd, s.name.as_deref()), (&made.program, &made.args, None, Some("build")));
        for shell in [RemoteShell::Cmd, RemoteShell::PowerShell] {
            let set = SshHost { shell: Some(shell), dir: r"C:\w\my proj".into(), ..posix.clone() };
            let made = remote_spec(&set, "linux", "pauli", false).unwrap();
            let t = SavedTab {
                cwd: "C:/w/elsewhere".into(),
                program: made.program.clone(),
                args: made.args.clone(),
                ..t.clone()
            };
            let s = saved_spec(&t, &set);
            assert_eq!((&s.program, &s.args, s.cwd), (&made.program, &made.args, made.cwd), "{shell:?}");
            assert_eq!(saved_spec(&t, &SshHost { dir: String::new(), ..set }).cwd, None, "{shell:?}");
        }
    }
}

#[cfg(test)]
mod windows_device_tests {
    use super::*;

    const ID: &str = "0f0fc5c9-9b5a-4538-81fb-def23b2a894b";

    fn words(s: TabSpec) -> (String, Vec<String>, Option<String>) {
        (s.program, s.args, s.cwd)
    }

    fn spec(program: &str, args: &[&str], cwd: Option<&str>) -> (String, Vec<String>, Option<String>) {
        (program.into(), args.iter().map(|a| a.to_string()).collect(), cwd.map(String::from))
    }

    #[test]
    fn a_windows_device_without_a_line_gets_powershell_and_claude_under_cmd() {
        let set = SshHost { dir: r"C:\w\my proj".into(), ..SshHost::default() };
        let dir = Some(r"C:\w\my proj");
        let line = "set NoDefaultCurrentDirectoryInExePath=1&claude";
        for os in ["windows", "Windows", "WINDOWS"] {
            let made = |claude| words(remote_spec(&set, os, "gem", claude).unwrap());
            assert_eq!(made(false), spec("powershell.exe", &["-NoLogo"], dir), "{os}");
            assert_eq!(made(true), spec("cmd.exe", &["/d", "/c", line], dir), "{os}");
            let back = words(resumed_spec(&set, os, "gem", r"D:\it's 50% & more", ID, true).unwrap());
            let line = format!("{line} --resume {ID} --fork-session");
            assert_eq!(back, spec("cmd.exe", &["/d", "/c", &line], Some(r"D:\it's 50% & more")), "{os}");
        }
    }

    #[test]
    fn any_other_system_gets_the_posix_words_byte_for_byte() {
        let set = SshHost { dir: "/w/my proj".into(), command: "claude --model haiku".into(), ..SshHost::default() };
        for os in ["", "linux", "macOS", "android", "windows-ish", "win"] {
            let sh = |cd: &str, run: &str| {
                let line = format!("cd '{cd}' && exec env COLORTERM=truecolor TERM_PROGRAM=haetty \"$SHELL\" -l{run}");
                spec("/bin/sh", &["-c", &line], None)
            };
            let made = |claude| words(remote_spec(&set, os, "pauli", claude).unwrap());
            assert_eq!(made(false), sh("/w/my proj", ""), "{os}");
            assert_eq!(made(true), sh("/w/my proj", " -c 'claude --model haiku'"), "{os}");
            let back = words(resumed_spec(&set, os, "pauli", "/srv/a b", ID, false).unwrap());
            assert_eq!(back, sh("/srv/a b", &format!(" -c 'claude --model haiku --resume {ID}'")), "{os}");
        }
    }

    #[test]
    fn a_written_shell_wins_over_the_system_in_every_tab() {
        for os in ["windows", "linux", ""] {
            for (shell, program, run) in [
                (RemoteShell::Posix, "/bin/sh", "-c"),
                (RemoteShell::Cmd, "cmd.exe", "/c"),
                (RemoteShell::PowerShell, "powershell.exe", "-Command"),
            ] {
                let set = SshHost { shell: Some(shell), command: "claude & x".into(), ..SshHost::default() };
                let all = [
                    remote_spec(&set, os, "gem", false),
                    remote_spec(&set, os, "gem", true),
                    resumed_spec(&set, os, "gem", "/w", ID, false),
                ];
                let all = all.map(Result::unwrap);
                assert!(all.iter().all(|s| s.program == program), "{shell:?} {os}");
                assert!(all[1..].iter().all(|s| s.args.iter().any(|a| a == run)), "{shell:?} {os}");
            }
        }
    }

    #[test]
    fn nothing_that_cmd_could_read_as_more_than_words_is_given_to_it() {
        for sign in ["\"", "%", "^", "&", "|", "<", ">", "(", ")", "!", "\n", "\r", "\0", "\u{1b}"] {
            let set = SshHost { command: format!("claude {sign}x"), ..SshHost::default() };
            for made in
                [remote_spec(&set, "windows", "me@gem", true), resumed_spec(&set, "windows", "me@gem", "", ID, false)]
            {
                assert_eq!(
                    made.unwrap_err(),
                    "ssh-host.me@gem.command has a sign that needs ssh-host.me@gem.shell",
                    "{sign:?}"
                );
            }
            assert!(remote_spec(&set, "windows", "gem", false).is_ok(), "a plain tab does not run it");
            let id = format!("a{sign}b");
            let none = SshHost::default();
            assert_eq!(resumed_spec(&none, "windows", "gem", "", &id, false).unwrap_err(), "not a conversation id");
        }
        let plain = SshHost { command: "claude.cmd --model haiku".into(), ..SshHost::default() };
        assert_eq!(
            remote_spec(&plain, "windows", "gem", true).unwrap().args[2],
            format!("{NOT_FROM_THE_FOLDER}claude.cmd --model haiku")
        );
        for id in ["", "-x", "--print", "a b", "a'b", "a;b", "a`b", "a$b"] {
            for os in ["windows", "linux"] {
                assert!(resumed_spec(&SshHost::default(), os, "gem", "", id, false).is_err(), "{id:?} {os}");
            }
        }
    }

    #[test]
    fn a_folder_of_the_device_is_never_part_of_a_command_line_on_windows() {
        for folder in [r"C:\a & del x", r"C:\%PATH%", "C:\\\"q\" ^ |", r"\\server\share"] {
            for shell in [None, Some(RemoteShell::Cmd), Some(RemoteShell::PowerShell)] {
                let set = SshHost { shell, ..SshHost::default() };
                let s = resumed_spec(&set, "windows", "gem", folder, ID, false).unwrap();
                assert_eq!(s.cwd.as_deref(), Some(folder));
                let first = if shell.is_none() { NOT_FROM_THE_FOLDER } else { "" };
                assert_eq!(s.args.last().unwrap(), &format!("{first}claude --resume {ID}"));
            }
        }
    }

    #[test]
    fn the_system_of_the_device_counts_only_for_a_tab_that_goes_over_the_tailnet() {
        let signs = SshHost { command: "claude | tee x".into(), ..SshHost::default() };
        for set in [SshHost::default(), signs] {
            for claude in [false, true] {
                let make = |os: &str| remote_spec(&set, os, "gem", claude);
                let ssh = words(make("").unwrap());
                assert_eq!(ssh.0, "/bin/sh");
                let known = by_the_way(&set, "windows", Some(false), make).unwrap();
                assert!(known.over_tailnet.is_none(), "ssh is known");
                assert_eq!(words(known), ssh);

                let not_known_yet = by_the_way(&set, "windows", None, make).unwrap();
                let mut fell_to_ssh = not_known_yet.clone();
                fell_to_ssh.take_the_way(false).unwrap();
                assert_eq!(words(fell_to_ssh.clone()), ssh, "a Linux behind the Windows device's name");

                let mut over_tailnet = not_known_yet;
                match make("windows") {
                    Ok(there) => {
                        over_tailnet.take_the_way(true).unwrap();
                        assert_eq!(words(over_tailnet), words(there.clone()));
                        assert_eq!(words(by_the_way(&set, "windows", Some(true), make).unwrap()), words(there));
                    }
                    Err(why) => {
                        assert_eq!(over_tailnet.take_the_way(true).unwrap_err(), why);
                        assert_eq!(over_tailnet.take_the_way(true).unwrap_err(), why, "and again on Enter");
                        assert_eq!(by_the_way(&set, "windows", Some(true), make).unwrap_err(), why);
                    }
                }
            }
        }
        let make = |os: &str| remote_spec(&SshHost::default(), os, "pauli", true);
        for way in [None, Some(true), Some(false)] {
            assert!(by_the_way(&SshHost::default(), "linux", way, make).unwrap().over_tailnet.is_none());
        }
    }

    #[test]
    fn a_tab_of_a_device_with_no_way_but_the_tailnet_is_saved_with_its_windows_start_before_any_connection() {
        let set = SshHost::default();
        let make = |os: &str| remote_spec(&set, os, "gem", false);
        let tab = by_the_way(&set, "windows", the_way(None, true, set.daemon), make).unwrap();
        assert_eq!((tab.program.as_str(), tab.over_tailnet.is_none()), ("powershell.exe", true));
        assert_eq!(the_way(None, true, true), None, "ssh may still take over");
        assert_eq!(the_way(None, false, true), Some(false));
        for up in [true, false] {
            assert!([(true, true), (true, false), (false, true)]
                .iter()
                .all(|&(t, s)| the_way(Some(up), t, s) == Some(up)));
        }
    }

    #[test]
    fn a_command_of_the_person_that_resumes_is_not_taken_for_a_continued_conversation() {
        let set = SshHost { dir: r"C:\w".into(), command: format!("claude --resume {ID}"), ..SshHost::default() };
        let made = remote_spec(&set, "windows", "gem", true).unwrap();
        let saved = SavedTab {
            program: made.program.clone(),
            args: made.args.clone(),
            cwd: "C:/elsewhere".into(),
            host: "gem".into(),
            ..SavedTab::default()
        };
        assert_eq!(words(saved_spec(&saved, &set)), words(made));
    }

    #[test]
    fn a_saved_tab_of_a_windows_device_starts_again_as_it_was() {
        let set = SshHost { dir: r"C:\w".into(), ..SshHost::default() };
        let saved = |s: &TabSpec, cwd: &str| SavedTab {
            program: s.program.clone(),
            args: s.args.clone(),
            cwd: cwd.into(),
            host: "gem".into(),
            ..SavedTab::default()
        };
        for claude in [false, true] {
            let made = remote_spec(&set, "windows", "gem", claude).unwrap();
            assert_eq!(words(saved_spec(&saved(&made, "C:/elsewhere"), &set)), words(made), "its folder is the host's");
        }
        let made = resumed_spec(&set, "windows", "gem", "C:/talk", ID, false).unwrap();
        assert_eq!(words(saved_spec(&saved(&made, "C:/talk"), &set)), words(made), "a conversation keeps its folder");
        let there = resumed_spec(&SshHost::default(), "linux", "pauli", "/talk", ID, false).unwrap();
        assert_eq!(saved_spec(&saved(&there, "/talk"), &SshHost::default()).cwd, None);
    }

    #[test]
    fn a_tab_in_a_folder_is_refused_on_a_windows_device_as_on_one_with_a_written_shell() {
        let none = SshHost::default();
        let no = remote_tab_spec(&none, "windows", true, "gem", r"C:\w", None).unwrap_err();
        assert_eq!(no, "gem has no posix shell for a tab in a folder");
        let posix = SshHost { shell: Some(RemoteShell::Posix), ..SshHost::default() };
        assert!(remote_tab_spec(&posix, "windows", true, "gem", "/c/w", None).is_ok());
        assert!(remote_tab_spec(&none, "linux", true, "pauli", "/w", None).is_ok());
    }
}

#[cfg(test)]
mod remote_tab_tests {
    use super::*;

    #[test]
    fn a_tab_in_a_repository_folder_is_refused_when_the_link_is_down_and_never_starts_a_connection() {
        let set = SshHost { daemon: true, ..SshHost::default() };
        let down = remote_tab_spec(&set, "", false, "kim@pauli", "/srv/rapid", Some("git fetch --all --prune"));
        assert_eq!(down.unwrap_err(), "pauli is not connected");
        let link = Link::new("kim@pauli");
        assert!(link.up().is_none());
    }

    #[test]
    fn a_tab_in_a_repository_folder_changes_into_it_and_runs_only_the_given_command() {
        let set = SshHost { daemon: true, ..SshHost::default() };
        let s = remote_tab_spec(&set, "", true, "pauli", "/srv/my rapid", Some("git pull --ff-only")).unwrap();
        assert_eq!(s.program, "/bin/sh");
        assert_eq!(s.args[0], "-c");
        assert!(s.args[1].starts_with("cd '/srv/my rapid' && exec env "), "{}", s.args[1]);
        assert!(s.args[1].ends_with(" -c 'git pull --ff-only'"), "{}", s.args[1]);
        assert!(s.plain, "a git command's tab is not saved and never runs again by itself, as here");
        let shell = remote_tab_spec(&set, "", true, "pauli", "/srv/rapid", None).unwrap();
        assert!(!shell.plain, "a shell is a tab like any other");
        assert!(!shell.args[1].contains(" -c '"), "{}", shell.args[1]);
        assert!(remote_tab_spec(&set, "", true, "pauli", "", None).is_err());
        let cmd = SshHost { shell: Some(RemoteShell::Cmd), ..set };
        assert!(remote_tab_spec(&cmd, "", true, "pauli", "C:\\work", None).is_err());
    }
}

#[cfg(test)]
mod refused_start_tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use haetty_proto::transport::Stream;
    use haetty_proto::wire::{read_msg, write_msg, ClientMsg, Grid, Role, VERSION};
    use haetty_proto::DaemonMsg;

    use super::*;

    const WHY: &str = "cannot start \"/bin/sh\": /bin/sh not found";
    const LINE: &str = "pauli: cannot start \"/bin/sh\": /bin/sh not found · Enter to retry";

    struct Far {
        asked: Arc<Mutex<Vec<String>>>,
        starts: Arc<AtomicBool>,
        client: Client,
    }

    fn far() -> Far {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap();
        let (asked, starts) = (Arc::new(Mutex::new(vec![])), Arc::new(AtomicBool::new(false)));
        let (seen, may) = (asked.clone(), starts.clone());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            assert!(matches!(read_msg::<ClientMsg>(&mut s), Ok(ClientMsg::Hello { .. })));
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                let ClientMsg::Create { req, spec } = m else { continue };
                seen.lock().unwrap().push(spec.program);
                let answer = if may.load(Ordering::SeqCst) {
                    DaemonMsg::Created { req, session: "s1".into() }
                } else {
                    DaemonMsg::CreateFailed { req, error: WHY.into() }
                };
                write_msg(&mut s, &answer).unwrap();
            }
        });
        let s = std::net::TcpStream::connect(to).unwrap();
        let stream = Stream::pipes(s.try_clone().unwrap(), s);
        Far { asked, starts, client: Client::over(stream, Role::Control, "test").unwrap() }
    }

    fn create(program: &str) -> CreateSpec {
        CreateSpec {
            program: program.into(),
            args: vec![],
            cwd: None,
            env: vec![],
            size: Grid { cols: 80, rows: 24, cell_width: 9, cell_height: 18 },
            scrollback_limit: 100,
            default_fg: [200; 3],
            default_bg: [20; 3],
            palette: vec![],
            cursor_color: None,
            claude_integration: false,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        }
    }

    fn waiting(host: &str) -> Remote {
        Remote { host: host.into(), live: false, known: false, ts: false, view: false, refused: None }
    }

    fn start_waiting(far: &Far, tabs: &mut [(&str, Remote)]) {
        for (program, r) in tabs.iter_mut().filter(|(_, r)| r.waits_on("kim@pauli")) {
            match far.client.create(create(program)) {
                Ok(_) => r.live = true,
                Err(e) => r.refuse(&e.to_string()),
            }
        }
    }

    #[test]
    fn a_refused_start_shows_its_reason_and_starts_again_on_enter_alone() {
        let far = far();
        let mut tabs = [("first", waiting("kim@pauli")), ("second", waiting("kim@pauli"))];
        assert_eq!(tabs[0].1.line(None).as_deref(), Some("pauli: connecting"));
        start_waiting(&far, &mut tabs[..1]);
        assert_eq!(tabs[0].1.line(None).as_deref(), Some(LINE));

        far.starts.store(true, Ordering::SeqCst);
        start_waiting(&far, &mut tabs);
        assert_eq!(*far.asked.lock().unwrap(), ["first", "second"], "another tab's start leaves the refused one alone");
        assert_eq!(tabs[1].1.line(None), None);
        assert_eq!(tabs[0].1.line(None).as_deref(), Some(LINE));

        for (key, ctrl) in [("a", false), ("escape", false), ("enter", true)] {
            assert!(!tabs[0].1.start_again(key, ctrl), "{key} {ctrl}");
        }
        assert_eq!(tabs[0].1.line(None).as_deref(), Some(LINE));
        assert!(tabs[0].1.start_again("enter", false));
        start_waiting(&far, &mut tabs);
        assert_eq!(*far.asked.lock().unwrap(), ["first", "second", "first"]);
        assert_eq!(tabs[0].1.line(None), None);
    }

    #[test]
    fn a_link_that_is_down_shows_its_own_line_and_a_lost_one_forgets_the_reason() {
        let mut r = waiting("kim@pauli");
        r.refuse(&format!("\n  {WHY}\nmore\n"));
        assert_eq!(r.line(None).as_deref(), Some(LINE));
        assert_eq!(r.line(Some("connection lost".into())).as_deref(), Some("connection lost"));
        assert!(!r.waits_on("kim@pauli"));
        r.drop_link();
        assert!(r.waits_on("kim@pauli") && !r.waits_on("kim@kramers"));
        assert_eq!(r.line(None).as_deref(), Some("pauli: connecting"));
    }

    #[test]
    fn a_tab_asked_for_in_a_folder_shows_the_refusal_and_starts_on_enter() {
        let far = far();
        let set = SshHost { daemon: true, ..SshHost::default() };
        let spec = remote_tab_spec(&set, "", true, "kim@pauli", "/srv/rapid", Some("git pull --ff-only")).unwrap();
        let (new, host) = (RemoteSession::unreachable("pending-1"), Some(waiting("kim@pauli")));
        let mut t = Tab::new(new, spec, GridSize::new(80, 24), false, host);
        let from = Arc::new(far.client);
        let open = |t: &mut Tab, number: u64| {
            let on = Openings::new();
            let create = create(&t.spec.program);
            let wanted = vec![t.wanted(number, create)];
            open_there(&on, "kim@pauli", &from, Some(vec![]), wanted, || ());
            let found = on.take().remove(0).attached(|_, id| Ok(RemoteSession::unreachable(id)));
            t.settle(found, false, false)
        };
        assert_eq!(open(&mut t, 1), Err(WHY.into()));
        assert_eq!(t.remote.as_ref().unwrap().line(None).as_deref(), Some(LINE));
        assert!(!t.waits_to_open("kim@pauli"));
        assert!(t.remote.as_mut().unwrap().start_again("enter", false) && t.waits_to_open("kim@pauli"));
        far.starts.store(true, Ordering::SeqCst);
        assert_eq!(open(&mut t, 2), Ok(Back::Start));
        assert_eq!((t.session.id.as_str(), t.remote.as_ref().unwrap().line(None)), ("s1", None));
        assert_eq!(*far.asked.lock().unwrap(), ["/bin/sh", "/bin/sh"]);
    }
}

#[cfg(test)]
mod back_tests {
    use std::time::Duration;

    use haetty_proto::paths::Endpoint;
    use haetty_proto::Role;

    use super::*;

    const WAIT: Duration = Duration::from_secs(10);

    fn daemon(name: &str) -> Endpoint {
        let dir = haetty_testkit::run_dir(name);
        let endpoint = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
        drop(haetty_daemon::spawn(haetty_daemon::Config {
            endpoint: endpoint.clone(),
            state_dir: dir.join("state"),
            run_dir: dir.join("rt"),
            idle_exit: None,
            health_every: haetty_daemon::HEALTH_EVERY,
        }));
        endpoint
    }

    fn link(to: &Endpoint) -> Arc<Client> {
        haetty_testkit::wait_for("the daemon", WAIT, || Client::connect(to, Role::Control, "test").ok().map(Arc::new))
    }

    fn create(spec: &TabSpec) -> CreateSpec {
        CreateSpec {
            program: spec.program.clone(),
            args: spec.args.clone(),
            cwd: None,
            env: vec![],
            size: GridSize::new(80, 24).into(),
            scrollback_limit: 100_000,
            default_fg: [200; 3],
            default_bg: [20; 3],
            palette: vec![],
            cursor_color: None,
            claude_integration: false,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: String::new(),
        }
    }

    fn shell(words: Option<&str>, plain: bool) -> TabSpec {
        let (program, run) =
            (haetty_testkit::platform::os("/bin/sh", "cmd.exe"), haetty_testkit::platform::os("-c", "/c"));
        let args = words.map(|w| vec![run.to_string(), w.to_string()]).unwrap_or_default();
        TabSpec { program: program.into(), args, plain, ..TabSpec::default() }
    }

    fn tab(c: &Arc<Client>, spec: TabSpec) -> Tab {
        let host = "pauli".to_string();
        let far = Remote { host, live: false, known: false, ts: false, view: false, refused: None };
        let mut t = Tab::new(RemoteSession::unreachable("p"), spec, GridSize::new(80, 24), false, Some(far));
        assert_eq!(again(&mut t, c), Back::Start);
        t
    }

    fn opened(t: &mut Tab, c: &Arc<Client>, there: Option<Vec<SessionInfo>>) -> Opened {
        let on = Openings::new();
        let create = create(&t.spec);
        let wanted = vec![t.wanted(7, create)];
        open_there(&on, "pauli", c, there, wanted, || ());
        on.take().remove(0)
    }

    fn again(t: &mut Tab, c: &Arc<Client>) -> Back {
        let o = opened(t, c, None);
        t.settle(o.attached(super::super::attach_remote), false, false).unwrap()
    }

    fn dropped(t: &mut Tab, c: Arc<Client>, to: &Endpoint) -> Arc<Client> {
        c.disconnect();
        t.link_dropped();
        link(to)
    }

    fn ended(c: &Client, id: &str) -> Option<u32> {
        haetty_testkit::wait_for("the program's end", WAIT, || {
            c.list_sessions().ok()?.iter().find(|s| s.id == id).and_then(|s| match s.state {
                SessionState::Exited { code } => Some(code),
                _ => None,
            })
        })
    }

    fn count(c: &Client) -> usize {
        c.list_sessions().unwrap().len()
    }

    fn shows(t: &Tab, text: &str) {
        haetty_testkit::wait_for("the last screen", WAIT, || {
            let s = t.session.handle.snapshot()?;
            let all: String = s.cells.iter().map(|c| c.text.as_str()).collect();
            all.contains(text).then_some(())
        });
    }

    fn far(
        answer: impl Fn(haetty_proto::wire::ClientMsg) -> Option<haetty_proto::DaemonMsg> + Send + 'static,
    ) -> Arc<Client> {
        use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, VERSION};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            assert!(matches!(read_msg::<ClientMsg>(&mut s), Ok(ClientMsg::Hello { .. })));
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                if let Some(a) = answer(m) {
                    write_msg(&mut s, &a).unwrap();
                }
            }
        });
        let s = std::net::TcpStream::connect(to).unwrap();
        let stream = haetty_proto::transport::Stream::pipes(s.try_clone().unwrap(), s);
        Arc::new(Client::over(stream, Role::Control, "test").unwrap())
    }

    #[test]
    fn a_session_list_without_an_answer_starts_nothing_and_enter_finds_the_running_session() {
        use haetty_proto::wire::{ClientMsg, DaemonMsg};
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        let host = daemon("back-list");
        let real = link(&host);
        let mut t = tab(&real, shell(None, false));
        let id = t.session.id.clone();
        t.link_dropped();

        let (answers, creates) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let (may, made, there) = (answers.clone(), creates.clone(), real.list_sessions().unwrap());
        let c = far(move |m| match m {
            ClientMsg::ListSessions if may.load(Ordering::SeqCst) => Some(DaemonMsg::Sessions(there.clone())),
            ClientMsg::Create { req, .. } => {
                made.fetch_add(1, Ordering::SeqCst);
                Some(DaemonMsg::Created { req, session: "a-second-one".into() })
            }
            _ => None,
        });
        let o = opened(&mut t, &c, None);
        assert_eq!(t.settle(o.attached(super::super::attach_remote), false, false), Err(NO_LIST.into()));
        assert_eq!(creates.load(Ordering::SeqCst), 0, "a second program beside the running one");
        let r = t.remote.as_mut().unwrap();
        assert_eq!(r.line(None).as_deref(), Some("pauli: no answer to the session list · Enter to retry"));
        assert!(!r.waits_on("pauli") && r.start_again("enter", false));
        answers.store(true, Ordering::SeqCst);
        assert_eq!(again(&mut t, &c), Back::Attach);
        assert_eq!((t.session.id.as_str(), creates.load(Ordering::SeqCst)), (id.as_str(), 0));
        real.close(&id).unwrap();
    }

    #[test]
    fn a_new_tab_on_a_host_that_does_not_answer_leaves_a_local_tab_usable() {
        let here = link(&daemon("open-here"));
        let mut local = tab(&here, shell(None, false));
        let silent = far(|_| None);
        let remote = Remote { host: "pauli".into(), live: false, known: false, ts: false, view: false, refused: None };
        let spec = shell(None, false);
        let mut t = Tab::new(RemoteSession::unreachable("p"), spec, GridSize::new(80, 24), false, Some(remote));
        let create = create(&t.spec);
        let wanted = vec![t.wanted(1, create)];
        let (tell, told) = std::sync::mpsc::channel();
        let tell = move || tell.send(()).unwrap();
        let on: &'static Openings = Box::leak(Box::new(Openings::new()));
        let asked = Instant::now();
        open_in_background(on, "pauli", silent, Some(vec![]), wanted, tell).unwrap();
        assert!(asked.elapsed() < Duration::from_secs(1), "the window waited {:?}", asked.elapsed());
        assert!(!t.waits_to_open("pauli"), "its start is under way");
        local.session.handle.paste(haetty_proto::wire::Origin::Human, "echo typed-meanwhile");
        shows(&local, "typed-meanwhile");
        told.recv_timeout(Duration::from_secs(30)).unwrap();
        let o = on.take().remove(0);
        assert!((t.uid, t.opening) == (o.uid, Some(o.number)));
        t.settle(o.attached(super::super::attach_remote), false, false).unwrap_err();
        let line = t.remote.as_ref().unwrap().line(None).unwrap();
        assert!(line.starts_with("pauli: ") && line.ends_with(" · Enter to retry"), "{line}");
        assert_eq!(t.opening, None);
        here.close(&local.session.id).unwrap();
        local.exited = Some(None);
    }

    #[test]
    fn a_session_made_for_a_tab_that_is_gone_is_closed_and_a_found_one_runs_on() {
        let to = daemon("open-undo");
        let c = link(&to);
        let mut t = tab(&c, shell(None, false));
        let id = t.session.id.clone();
        t.link_dropped();
        let o = opened(&mut t, &c, None);
        t.link_dropped();
        assert!(
            t.opening.is_none() && t.waits_to_open("pauli"),
            "a lost link ends the start: the next one begins anew"
        );
        o.undo();
        assert_eq!(count(&c), 1, "the session that was there before runs on");
        t.remote.as_mut().unwrap().known = false;
        let o = opened(&mut t, &c, None);
        assert_eq!(count(&c), 2);
        o.undo();
        haetty_testkit::wait_for("the new session to be gone", WAIT, || (count(&c) == 1).then_some(()));
        assert_eq!(c.list_sessions().unwrap()[0].id, id);
        c.close(&id).unwrap();
    }

    #[test]
    fn a_new_session_is_attached_only_when_its_tab_takes_it() {
        use haetty_proto::wire::{ClientMsg, DaemonMsg};
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let c = far(move |m| {
            let (said, answer) = match m {
                ClientMsg::Create { req, .. } => ("create", Some(DaemonMsg::Created { req, session: "s1".into() })),
                ClientMsg::Attach { .. } => ("attach", None),
                ClientMsg::Sync => return Some(DaemonMsg::Synced),
                _ => return None,
            };
            log.lock().unwrap().push(said);
            answer
        });
        let host = "pauli".to_string();
        let remote = Remote { host, live: false, known: false, ts: false, view: false, refused: None };
        let new = RemoteSession::unreachable("p");
        let mut t = Tab::new(new, shell(None, false), GridSize::new(80, 24), false, Some(remote));
        let o = opened(&mut t, &c, Some(vec![]));
        assert!(c.sync(WAIT));
        assert_eq!(*seen.lock().unwrap(), ["create"], "an event of a session without a tab is lost");
        assert_eq!(t.settle(o.attached(super::super::attach_remote), false, false), Ok(Back::Start));
        assert!(c.sync(WAIT));
        assert_eq!((t.session.id.as_str(), seen.lock().unwrap().as_slice()), ("s1", &["create", "attach"][..]));
    }

    #[test]
    fn a_session_is_closed_though_its_tab_was_the_last_one_of_its_host() {
        use haetty_proto::wire::{ClientMsg, DaemonMsg};
        let held = Arc::new(Mutex::new(std::sync::Weak::<Client>::new()));
        let (closed, link) = (Arc::new(Mutex::new(Vec::new())), held.clone());
        let log = closed.clone();
        let c = far(move |m| match m {
            ClientMsg::Create { req, .. } => Some(DaemonMsg::Created { req, session: "s1".into() }),
            ClientMsg::Close { session } => {
                std::thread::sleep(Duration::from_millis(1500));
                let ssh_runs = link.lock().unwrap().strong_count() > 0;
                log.lock().unwrap().push((session, ssh_runs));
                None
            }
            ClientMsg::Sync => Some(DaemonMsg::Synced),
            _ => None,
        });
        *held.lock().unwrap() = Arc::downgrade(&c);
        let on: &'static Openings = Box::leak(Box::new(Openings::new()));
        let wanted = Wanted { uid: 1, number: 1, known: None, stays: false, create: create(&shell(None, false)) };
        open_there(on, "pauli", &c, Some(vec![]), vec![wanted], || ());
        drop(c);
        let asked = Instant::now();
        on.undo(on.take().remove(0));
        assert!(asked.elapsed() < Duration::from_secs(1), "the window waited {:?}", asked.elapsed());
        haetty_testkit::wait_until("the close", WAIT, || !closed.lock().unwrap().is_empty());
        assert_eq!(*closed.lock().unwrap(), [("s1".to_string(), true)], "ssh ends with the last handle on the link");
        haetty_testkit::wait_until("the end of the link", WAIT, || held.lock().unwrap().strong_count() == 0);
    }

    #[test]
    fn a_session_made_while_haetty_ends_is_closed_before_the_process_does() {
        use haetty_proto::wire::{ClientMsg, DaemonMsg};
        for in_queue in [false, true] {
            let seen = Arc::new(Mutex::new(Vec::new()));
            let log = seen.clone();
            let slow = far(move |m| match m {
                ClientMsg::Create { req, .. } => {
                    log.lock().unwrap().push("create".to_string());
                    std::thread::sleep(Duration::from_millis(if in_queue { 0 } else { 1500 }));
                    Some(DaemonMsg::Created { req, session: "late".into() })
                }
                ClientMsg::Close { session } => {
                    log.lock().unwrap().push(format!("close {session}"));
                    None
                }
                ClientMsg::Sync => Some(DaemonMsg::Synced),
                _ => None,
            });
            let on: &'static Openings = Box::leak(Box::new(Openings::new()));
            let wanted =
                |uid| Wanted { uid, number: uid, known: None, stays: false, create: create(&shell(None, false)) };
            let (tell, told) = std::sync::mpsc::channel();
            let tell = move || tell.send(()).unwrap();
            let wanted = if in_queue { vec![wanted(1)] } else { vec![wanted(1), wanted(2)] };
            open_in_background(on, "pauli", slow, Some(vec![]), wanted, tell).unwrap();
            if in_queue {
                told.recv_timeout(WAIT).unwrap();
            } else {
                haetty_testkit::wait_until("the question", WAIT, || !seen.lock().unwrap().is_empty());
            }
            on.end(WAIT);
            assert_eq!(*seen.lock().unwrap(), ["create", "close late"], "an answer in the queue: {in_queue}");
            assert!(on.take().is_empty());
        }
    }

    #[test]
    fn only_the_thread_that_opens_tabs_waits_for_a_host() {
        let source = include_str!("app_remote.rs").split("#[cfg(test)]").next().unwrap();
        let asks: Vec<&str> =
            source.lines().filter(|l| l.contains(".create(") || l.contains("list_sessions(")).map(str::trim).collect();
        assert_eq!(
            asks,
            [
                "_ => Some(c.create(w.create.clone()).map_err(|e| e.to_string())?),",
                "from.list_sessions().map_err(|e| {"
            ]
        );
        for own in ["bring(from, there", "open_there(on, &host", "OPENINGS.undo(o)"] {
            assert_eq!(source.matches(own).count(), 1, "{own}");
        }
    }

    #[test]
    fn a_remote_program_that_ended_is_shown_with_its_code_after_a_drop_and_never_runs_again() {
        let to = daemon("back-ended");
        for code in [0, 1, 255] {
            for seen in [true, false] {
                let mut c = link(&to);
                let mut t = tab(&c, shell(Some(&format!("echo made-up-{code}&& exit {code}")), false));
                let id = t.session.id.clone();
                assert_eq!(ended(&c, &id), Some(code));
                t.exited = seen.then_some(Some(code));
                let n = count(&c);
                for _ in 0..2 {
                    c = dropped(&mut t, c, &to);
                    assert_eq!(again(&mut t, &c), Back::ShowEnded(Some(code)), "{code}, end seen before: {seen}");
                    assert_eq!((t.session.id.as_str(), t.exited, count(&c)), (id.as_str(), Some(Some(code)), n));
                    shows(&t, &format!("made-up-{code}"));
                    assert!(!t.dropped());
                }
            }
        }
    }

    #[test]
    fn a_remote_program_that_runs_is_attached_again_even_if_its_tab_was_marked_ended() {
        let to = daemon("back-runs");
        let c = link(&to);
        let mut t = tab(&c, shell(None, false));
        let id = t.session.id.clone();
        t.exited = Some(None);
        let c = dropped(&mut t, c, &to);
        assert_eq!(again(&mut t, &c), Back::Attach);
        assert_eq!((t.session.id.as_str(), t.exited, count(&c)), (id.as_str(), None, 1));
        c.close(&id).unwrap();
    }

    #[test]
    fn only_a_shell_whose_session_is_gone_while_it_ran_starts_again() {
        let to = daemon("back-gone");
        for (plain, exited, starts) in
            [(false, None, true), (true, None, false), (false, Some(Some(0)), false), (true, Some(Some(255)), false)]
        {
            let c = link(&to);
            let mut t = tab(&c, shell(None, plain));
            let id = t.session.id.clone();
            c.close(&id).unwrap();
            haetty_testkit::wait_for("the session to be gone", WAIT, || (count(&c) == 0).then_some(()));
            t.exited = exited;
            let c = dropped(&mut t, c, &to);
            let way = again(&mut t, &c);
            assert_eq!(way, if starts { Back::Start } else { Back::StayEnded }, "plain {plain}, {exited:?}");
            assert_eq!(count(&c), usize::from(starts));
            assert_eq!(t.exited, if starts { None } else { Some(exited.flatten()) });
            assert_eq!(t.remote.as_ref().unwrap().line(None), None, "no `connecting` that never ends");
            if starts {
                c.close(&t.session.id).unwrap();
                haetty_testkit::wait_for("the shell to be gone", WAIT, || (count(&c) == 0).then_some(()));
            }
        }
    }
}

#[cfg(all(test, windows))]
#[path = "app_remote_sshd.rs"]
mod through_sshd;
