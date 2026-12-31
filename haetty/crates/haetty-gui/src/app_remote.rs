use std::time::Instant;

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

fn start_there(c: &Client, host: &str, create: CreateSpec) -> Result<String, String> {
    c.create(create).map_err(|e| format!("{}: {e}", crate::hosts::short(host)))
}

pub(super) enum TsStart {
    Up(Client, Vec<SessionInfo>),
    ThenSsh(String),
    Failed(String),
}

pub(super) fn event_key(host: &str, id: &str) -> String {
    format!("{host}\u{1f}{id}")
}

fn remote_spec(set: &SshHost, claude: bool) -> TabSpec {
    let dir = Some(set.dir.as_str()).filter(|d| !d.is_empty());
    let command = claude.then_some(if set.command.is_empty() { "claude" } else { set.command.as_str() });
    let (program, mut args, run) = match set.shell {
        RemoteShell::Posix => {
            let words = crate::hosts::remote_command(dir, command);
            return TabSpec { program: "/bin/sh".into(), args: vec!["-c".into(), words], ..TabSpec::default() };
        }
        RemoteShell::Cmd => ("cmd.exe", vec!["/d".to_string()], "/c"),
        RemoteShell::PowerShell => ("powershell.exe", vec!["-NoLogo".to_string()], "-Command"),
    };
    if let Some(c) = command {
        args.extend([run.to_string(), c.to_string()]);
    }
    TabSpec { program: program.into(), args, cwd: dir.map(str::to_string), ..TabSpec::default() }
}

fn remote_tab_spec(set: &SshHost, up: bool, host: &str, cwd: &str, command: Option<&str>) -> Result<TabSpec, String> {
    let short = crate::hosts::short(host);
    if !up {
        return Err(format!("{short} is not connected"));
    }
    if set.shell != RemoteShell::Posix {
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
    TabSpec {
        program: t.program.clone(),
        args: t.args.clone(),
        name: Some(t.name.clone()).filter(|n| !n.is_empty()),
        custom: t.custom,
        cwd: Some(set.dir.clone()).filter(|d| !d.is_empty() && set.shell != RemoteShell::Posix),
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

fn listed(c: &Client, tabs: &mut [Tab], host: &str) -> Option<Vec<SessionInfo>> {
    match c.list_sessions() {
        Ok(there) => Some(there),
        Err(e) => {
            log::warn!("remote {}: no session list ({e}); nothing is started", crate::hosts::short(host));
            let waiting = tabs.iter_mut().filter(|t| !t.is_desktop()).filter_map(|t| t.remote.as_mut());
            waiting.filter(|r| r.waits_on(host)).for_each(|r| r.refuse("no answer to the session list"));
            None
        }
    }
}

fn bring_back(
    tab: &mut Tab,
    c: &Client,
    there: &[SessionInfo],
    create: CreateSpec,
    attach: impl FnOnce(&Client, &str) -> Result<RemoteSession, String>,
) -> Result<Back, String> {
    let known = tab.remote.as_ref().filter(|r| r.known).map(|_| tab.session.id.as_str());
    let way = back(known, tab.exited.is_some() || tab.spec.plain, there);
    let id = match way {
        Back::StayEnded => {
            tab.exited.get_or_insert(None);
            return Ok(way);
        }
        Back::Start => c.create(create).map_err(|e| e.to_string())?,
        Back::Attach | Back::ShowEnded(_) => tab.session.id.clone(),
    };
    tab.session = attach(c, &id)?;
    match way {
        Back::ShowEnded(code) => tab.exited = Some(code),
        _ => {
            tab.exited = None;
            tab.size = GridSize { cols: 0, rows: 0, cell_width: 0, cell_height: 0 };
        }
    }
    Ok(way)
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

    pub(super) fn open_remote(&mut self, host: &str, claude: bool) -> Result<(), String> {
        let spec = remote_spec(&self.cfg.ssh_host(host), claude);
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
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("not a conversation id".into());
        }
        let program = if set.command.is_empty() { "claude" } else { set.command.as_str() };
        let fork = if fork { " --fork-session" } else { "" };
        let command = format!("{program} --resume {id}{fork}");
        let spec = TabSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), crate::hosts::remote_command(Some(cwd), Some(&command))],
            ..TabSpec::default()
        };
        log::info!("remote {}: a conversation continued in a new tab", crate::hosts::short(host));
        self.placeholder(host, spec, None)?;
        self.realize_or_connect(host);
        Ok(())
    }

    pub(super) fn open_remote_in(&mut self, host: &str, cwd: &str, command: Option<&str>) -> Result<(), String> {
        let up = self.link_of(host).and_then(Link::up).is_some();
        let spec = remote_tab_spec(&self.cfg.ssh_host(host), up, host, cwd, command)?;
        let short = crate::hosts::short(host);
        let size = self.grid_for_new(false);
        let create = self.create_spec(&spec, size);
        let link = self.link_of(host).ok_or_else(|| format!("{short} is not connected"))?;
        let c = link.up().ok_or_else(|| format!("{short} is not connected"))?;
        let (ts, view) = (link.by_ts(), link.by_view());
        let id = start_there(c, host, create).inspect_err(|e| log::warn!("remote {e}"))?;
        let session =
            super::attach_remote_on(c, &id, event_key(host, &id), &self.proxy).map_err(|e| format!("{short}: {e}"))?;
        log::info!("remote {short}: tab {} = session {id} there", self.tabs.len() + 1);
        let remote = Remote { host: host.to_string(), live: true, known: true, ts, view, refused: None };
        self.push_tab(session, spec, size, false, Some(remote))?;
        self.full = true;
        self.recompose();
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
        claude: bool,
        target: Target,
        how: TsStart,
    ) -> Result<(), String> {
        let set = self.cfg.ssh_host(host);
        let spec = remote_spec(&set, claude);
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
        if let Some(c) = self.links[k].up() {
            if let Some(there) = listed(c, &mut self.tabs, host) {
                self.realize(host, &there);
            }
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
        self.realize(&host, &live);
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

    fn realize(&mut self, host: &str, live: &[SessionInfo]) {
        let short = crate::hosts::short(host).to_string();
        for i in 0..self.tabs.len() {
            let Some(r) = self.tabs[i].remote.clone() else { continue };
            if !r.waits_on(host) || self.tabs[i].is_desktop() {
                continue;
            }
            let create = self.create_spec(&self.tabs[i].spec, self.grid_for_tab(i));
            let link = self.links.iter().find(|l| l.host == host);
            let ts = link.is_some_and(Link::by_ts);
            let view = link.is_some_and(Link::by_view);
            let proxy = &self.proxy;
            let tab = &mut self.tabs[i];
            let brought = link.and_then(Link::up).ok_or_else(|| "not connected".to_string()).and_then(|c| {
                bring_back(tab, c, live, create, |c, id| super::attach_remote_on(c, id, event_key(host, id), proxy))
            });
            match brought {
                Ok(way) => {
                    let id = &tab.session.id;
                    match way {
                        Back::Start if r.known => log::info!(
                            "remote {short}: tab {} has no session there any more; it starts again as session {id}",
                            i + 1
                        ),
                        Back::Start | Back::Attach => {
                            log::info!("remote {short}: tab {} = session {id} there", i + 1)
                        }
                        Back::ShowEnded(code) => log::info!(
                            "remote {short}: tab {} = session {id} there, which ended ({code:?}); it is not started again",
                            i + 1
                        ),
                        Back::StayEnded => log::info!(
                            "remote {short}: tab {} ended and its session is gone there; it is not started again",
                            i + 1
                        ),
                    }
                    tab.remote = Some(Remote { live: true, known: true, ts, view, ..r });
                }
                Err(e) => {
                    log::warn!("remote {short}: tab {}: {e}", i + 1);
                    if let Some(r) = self.tabs[i].remote.as_mut() {
                        r.refuse(&e);
                    }
                }
            }
        }
        if self.focused {
            if let Some(t) = self.tabs.get(self.active) {
                t.session.handle.focus(true);
            }
        }
        self.start_desktops(host);
        self.relayout();
        self.save_last();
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
                self.links[k].lost(Instant::now());
                let kept = self.host_tasks.get(host).map_or(0, Vec::len);
                if kept > 0 {
                    log::info!(
                        "remote {}: {kept} worker(s) keep their last state (host unreachable)",
                        crate::hosts::short(host)
                    );
                }
                log::info!(
                    "remote {}: connection lost, the next try in {} s",
                    crate::hosts::short(host),
                    bridges::backoff(self.links[k].tries).as_secs()
                );
            }
        }
        for t in self.tabs.iter_mut().filter(|t| !t.is_desktop()) {
            if let Some(r) = t.remote.as_mut().filter(|r| r.host == host) {
                r.drop_link();
            }
        }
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
        let r = self.tabs.get(self.active)?.remote.as_ref()?;
        r.line(self.link_of(&r.host).and_then(Link::line))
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
        if text.is_some() || key == "enter" {
            log::info!("remote {}: a key was not sent (not connected)", crate::hosts::short(&host));
            self.show_hint(format!("not sent: {} is not connected", crate::hosts::short(&host)));
        }
        true
    }

    fn offer_install(&mut self, host: &str) {
        let me = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "haetty".into());
        let spec = TabSpec {
            program: me,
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

    pub(super) fn open_saved_remote(&mut self, t: &SavedTab) -> bool {
        let target = Target::parse(&t.ts, self.cfg.tailnet.port);
        if !self.cfg.ssh_host(&t.host).daemon && target.is_none() {
            log::warn!(
                "tab set: {} has no ssh-host.NAME.daemon = yes now; its tab is skipped",
                crate::hosts::short(&t.host)
            );
            return false;
        }
        let id = Some(t.remote_id.clone()).filter(|s| !s.is_empty());
        let open = self.tabs.iter().any(|x| {
            x.remote.as_ref().is_some_and(|r| r.host == t.host) && id.as_deref() == Some(x.session.id.as_str())
        });
        if open {
            return false;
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
                true
            }
            Err(e) => {
                log::warn!("tab set: a remote tab: {e}");
                false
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
            let s = remote_spec(&posix, claude);
            let words = crate::hosts::remote_command(Some("/w/my proj"), claude.then_some("claude"));
            assert_eq!((s.program.as_str(), s.args, s.cwd), ("/bin/sh", vec!["-c".to_string(), words], None));
        }
        let cmd = SshHost {
            shell: RemoteShell::Cmd,
            dir: r"C:\w\my proj".into(),
            command: "claude --model sonnet".into(),
            ..posix.clone()
        };
        let s = remote_spec(&cmd, false);
        assert_eq!(
            (s.program.as_str(), s.args, s.cwd.as_deref()),
            ("cmd.exe", vec!["/d".to_string()], Some(r"C:\w\my proj"))
        );
        assert_eq!(remote_spec(&cmd, true).args, ["/d", "/c", "claude --model sonnet"]);
        let ps = SshHost { shell: RemoteShell::PowerShell, ..SshHost::default() };
        let s = remote_spec(&ps, true);
        assert_eq!(
            (s.program.as_str(), s.args, s.cwd),
            ("powershell.exe", vec!["-NoLogo".into(), "-Command".into(), "claude".into()], None)
        );
        assert_eq!(remote_spec(&ps, false).args, ["-NoLogo"]);
    }

    #[test]
    fn a_saved_tab_whose_session_is_gone_starts_again_where_a_new_tab_of_its_host_would() {
        let posix = SshHost { daemon: true, dir: "/w/my proj".into(), ..SshHost::default() };
        let made = remote_spec(&posix, false);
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
            let set = SshHost { shell, dir: r"C:\w\my proj".into(), ..posix.clone() };
            let made = remote_spec(&set, false);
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
mod remote_tab_tests {
    use super::*;

    #[test]
    fn a_tab_in_a_repository_folder_is_refused_when_the_link_is_down_and_never_starts_a_connection() {
        let set = SshHost { daemon: true, ..SshHost::default() };
        let down = remote_tab_spec(&set, false, "kim@pauli", "/srv/rapid", Some("git fetch --all --prune"));
        assert_eq!(down.unwrap_err(), "pauli is not connected");
        let link = Link::new("kim@pauli");
        assert!(link.up().is_none());
    }

    #[test]
    fn a_tab_in_a_repository_folder_changes_into_it_and_runs_only_the_given_command() {
        let set = SshHost { daemon: true, ..SshHost::default() };
        let s = remote_tab_spec(&set, true, "pauli", "/srv/my rapid", Some("git pull --ff-only")).unwrap();
        assert_eq!(s.program, "/bin/sh");
        assert_eq!(s.args[0], "-c");
        assert!(s.args[1].starts_with("cd '/srv/my rapid' && exec env "), "{}", s.args[1]);
        assert!(s.args[1].ends_with(" -c 'git pull --ff-only'"), "{}", s.args[1]);
        assert!(s.plain, "a git command's tab is not saved and never runs again by itself, as here");
        let shell = remote_tab_spec(&set, true, "pauli", "/srv/rapid", None).unwrap();
        assert!(!shell.plain, "a shell is a tab like any other");
        assert!(!shell.args[1].contains(" -c '"), "{}", shell.args[1]);
        assert!(remote_tab_spec(&set, true, "pauli", "", None).is_err());
        let cmd = SshHost { shell: RemoteShell::Cmd, ..set };
        assert!(remote_tab_spec(&cmd, true, "pauli", "C:\\work", None).is_err());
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
    fn a_tab_asked_for_in_a_folder_gives_back_the_refusal_with_its_host() {
        let far = far();
        let set = SshHost { daemon: true, ..SshHost::default() };
        let spec = remote_tab_spec(&set, true, "kim@pauli", "/srv/rapid", Some("git pull --ff-only")).unwrap();
        let refused = start_there(&far.client, "kim@pauli", create(&spec.program));
        assert_eq!(refused.unwrap_err(), format!("pauli: {WHY}"));
        far.starts.store(true, Ordering::SeqCst);
        assert_eq!(start_there(&far.client, "kim@pauli", create(&spec.program)).unwrap(), "s1");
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

    fn link(to: &Endpoint) -> Client {
        haetty_testkit::wait_for("the daemon", WAIT, || Client::connect(to, Role::Control, "test").ok())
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

    fn tab(c: &Client, spec: TabSpec) -> Tab {
        let host = "pauli".to_string();
        let far = Remote { host, live: false, known: false, ts: false, view: false, refused: None };
        let mut t = Tab::new(RemoteSession::unreachable("p"), spec, GridSize::new(80, 24), false, Some(far));
        assert_eq!(again(&mut t, c), Back::Start);
        t
    }

    fn again(t: &mut Tab, c: &Client) -> Back {
        let there = c.list_sessions().unwrap();
        let way = bring_back(t, c, &there, create(&t.spec), super::super::attach_remote).unwrap();
        let r = t.remote.as_mut().unwrap();
        (r.live, r.known) = (true, true);
        way
    }

    fn dropped(t: &mut Tab, c: Client, to: &Endpoint) -> Client {
        c.disconnect();
        t.remote.as_mut().unwrap().drop_link();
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

    #[test]
    fn a_session_list_without_an_answer_starts_nothing_and_enter_finds_the_running_session() {
        use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, VERSION};
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Arc;
        let host = daemon("back-list");
        let real = link(&host);
        let mut t = tab(&real, shell(None, false));
        let id = t.session.id.clone();
        t.remote.as_mut().unwrap().drop_link();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap();
        let (answers, creates) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let (may, made, there) = (answers.clone(), creates.clone(), real.list_sessions().unwrap());
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            assert!(matches!(read_msg::<ClientMsg>(&mut s), Ok(ClientMsg::Hello { .. })));
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                let answer = match m {
                    ClientMsg::ListSessions if may.load(Ordering::SeqCst) => DaemonMsg::Sessions(there.clone()),
                    ClientMsg::Create { req, .. } => {
                        made.fetch_add(1, Ordering::SeqCst);
                        DaemonMsg::Created { req, session: "a-second-one".into() }
                    }
                    _ => continue,
                };
                write_msg(&mut s, &answer).unwrap();
            }
        });
        let s = std::net::TcpStream::connect(to).unwrap();
        let stream = haetty_proto::transport::Stream::pipes(s.try_clone().unwrap(), s);
        let c = Client::over(stream, Role::Control, "test").unwrap();

        let mut tabs = [t];
        let opened = |tabs: &mut [Tab; 1]| {
            let there = listed(&c, tabs, "pauli")?;
            let spec = create(&tabs[0].spec);
            Some(bring_back(&mut tabs[0], &c, &there, spec, super::super::attach_remote).unwrap())
        };
        assert_eq!(opened(&mut tabs), None);
        assert_eq!(creates.load(Ordering::SeqCst), 0, "a second program beside the running one");
        let r = tabs[0].remote.as_mut().unwrap();
        assert_eq!(r.line(None).as_deref(), Some("pauli: no answer to the session list · Enter to retry"));
        assert!(!r.waits_on("pauli") && r.start_again("enter", false));
        answers.store(true, Ordering::SeqCst);
        assert_eq!(opened(&mut tabs), Some(Back::Attach));
        assert_eq!((tabs[0].session.id.as_str(), creates.load(Ordering::SeqCst)), (id.as_str(), 0));
        real.close(&id).unwrap();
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
