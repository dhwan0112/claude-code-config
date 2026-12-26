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

fn still_running(known: bool, id: &str, live: &[SessionInfo]) -> bool {
    known && live.iter().any(|s| s.id == id && s.state == SessionState::Running)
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
    fn link_at(&mut self, host: &str) -> usize {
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
        self.resume_remote_program(host, cwd, id, fork, false)
    }

    pub(super) fn resume_remote_program(
        &mut self,
        host: &str,
        cwd: &str,
        id: &str,
        fork: bool,
        agy: bool,
    ) -> Result<(), String> {
        let set = self.cfg.ssh_host(host);
        if !set.daemon {
            return Err(format!("{} has no ssh-host.NAME.daemon = yes", crate::hosts::short(host)));
        }
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("not a conversation id".into());
        }
        let program = if agy {
            if haetty_agy::settings::is_agy(&set.command) {
                set.command.as_str()
            } else {
                "agy"
            }
        } else if set.command.is_empty() || haetty_agy::settings::is_agy(&set.command) {
            "claude"
        } else {
            set.command.as_str()
        };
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
        self.placeholder(host, spec, None)?;
        self.realize_or_connect(host);
        Ok(())
    }

    fn placeholder(&mut self, host: &str, spec: TabSpec, id: Option<String>) -> Result<(), String> {
        self.remote_seq += 1;
        let known = id.is_some();
        let id = id.unwrap_or_else(|| format!("pending-{}", self.remote_seq));
        let size = self.grid_for_new(false);
        let remote = Remote { host: host.to_string(), live: false, known, ts: false };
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
            let live = c.list_sessions().unwrap_or_default();
            self.realize(host, &live);
        } else if !matches!(self.links[k].state, State::Connecting) {
            self.connect_link(k);
        }
        self.full = true;
        self.recompose();
    }

    fn connect_link(&mut self, k: usize) {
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
            if r.host != host || r.live {
                continue;
            }
            let ts = self.link_of(host).is_some_and(Link::by_ts);
            let old = self.tabs[i].session.id.clone();
            let running = still_running(r.known, &old, live);
            if r.known && !running {
                log::info!("remote {short}: tab {} has no session there any more; it starts again", i + 1);
            }
            let id = if running { Ok(old) } else { self.create_remote(i) };
            let attached = id.and_then(|id| {
                let c = self.link_of(host).and_then(Link::up).ok_or_else(|| "not connected".to_string())?;
                super::attach_on(c, &id, event_key(host, &id), &self.proxy)
            });
            match attached {
                Ok(session) => {
                    log::info!("remote {short}: tab {} = session {} there", i + 1, session.id);
                    let t = &mut self.tabs[i];
                    t.session = session;
                    t.remote = Some(Remote { live: true, known: true, ts, ..r });
                    t.size = GridSize { cols: 0, rows: 0, cell_width: 0, cell_height: 0 };
                    t.exited = None;
                }
                Err(e) => log::warn!("remote {short}: tab {}: {e}", i + 1),
            }
        }
        if self.focused {
            if let Some(t) = self.tabs.get(self.active) {
                t.session.handle.focus(true);
            }
        }
        self.relayout();
        self.save_last();
    }

    fn create_remote(&mut self, i: usize) -> Result<String, String> {
        let host = self.tabs[i].remote.as_ref().map(|r| r.host.clone()).unwrap_or_default();
        let size = self.grid_for_tab(i);
        let spec = &self.tabs[i].spec;
        let create = CreateSpec {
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
            claude_integration: self.claude_integration,
            shell_integration: self.shell_integration,
            ide_integration: false,
            program_status: false,
            engine: self.engine.name().into(),
        };
        let c = self.link_of(&host).and_then(Link::up).ok_or_else(|| "not connected".to_string())?;
        c.create(create).map_err(|e| e.to_string())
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
        for t in self.tabs.iter_mut() {
            if let Some(r) = t.remote.as_mut().filter(|r| r.host == host) {
                r.live = false;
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
        let used: Vec<String> = self.tabs.iter().filter_map(|t| t.remote.as_ref()).map(|r| r.host.clone()).collect();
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
        let r = self.tabs.get(self.active)?.remote.as_ref().filter(|r| !r.live)?;
        self.link_of(&r.host)
            .and_then(Link::line)
            .or_else(|| Some(format!("{}: connecting", crate::hosts::short(&r.host))))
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
        match self.placeholder(&t.host, spec, id) {
            Ok(()) => {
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
        let shell = remote_tab_spec(&set, true, "pauli", "/srv/rapid", None).unwrap();
        assert!(!shell.args[1].contains(" -c '"), "{}", shell.args[1]);
        assert!(remote_tab_spec(&set, true, "pauli", "", None).is_err());
        let cmd = SshHost { shell: RemoteShell::Cmd, ..set };
        assert!(remote_tab_spec(&cmd, true, "pauli", "C:\\work", None).is_err());
    }
}

#[cfg(all(test, windows))]
#[path = "app_remote_sshd.rs"]
mod through_sshd;
