use super::app_remote::TsStart;
use super::{SidebarEvent, Tab, TabSpec, UserEvent, Win};
use crate::hosts::{self, Host};
use crate::hostview::{self, HostView};
use crate::keymap::Chord;
use crate::tailnet::{self, Change};
use crate::tsway::{self, First, Then};

enum Started {
    Tab,
    Trying,
}

pub(super) struct LocalSsh(TabSpec);

impl LocalSsh {
    pub(super) fn dropped(tab: &Tab) -> Option<LocalSsh> {
        let lost = crate::hosts::lost(&tab.spec.program, &tab.spec.args, tab.exited.flatten());
        (tab.remote.is_none() && lost).then(|| LocalSsh(tab.spec.clone()))
    }

    #[cfg(test)]
    pub(super) fn spec(&self) -> &TabSpec {
        &self.0
    }
}

impl Win {
    pub(super) fn open_hosts(&mut self) {
        let config = hosts::config_path()
            .map(|p| crate::sessionview::home_short(&p.to_string_lossy()))
            .unwrap_or_else(|| "~/.ssh/config".into());
        let mut view = HostView::new(config, false);
        view.daemon_hosts = self.cfg.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(n, _)| n.clone()).collect();
        view.desktop_hosts = self.cfg.ssh_hosts.iter().filter(|(_, s)| s.desktop).map(|(n, _)| n.clone()).collect();
        view.sudo = self.tailscale_sudo;
        view.ts_hosts = self.ts_last.clone();
        self.host_view = Some(view);
        self.transfers.view = None;
        log::info!("hosts: opened");
        self.conn_view = None;
        self.proc_view = None;
        self.fleet_view = None;
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-hosts".into()).spawn(move || {
            let (config, list, tailnet) = hosts::read_with_config();
            let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Hosts(list, tailnet, config)));
        });
        self.full = true;
        self.recompose();
    }

    pub(super) fn hosts_read(
        &mut self,
        list: Vec<Host>,
        tailnet: Option<tailnet::Tailnet>,
        config: Vec<(String, hosts::Resolved)>,
    ) {
        let installed = if tailnet.is_some() { "installed" } else { "not installed" };
        log::info!("hosts: {} rows (tailscale {installed})", list.len());
        if let Some(t) = &tailnet {
            log::info!("hosts: {}", tailnet::state_line(t));
        }
        self.devices_hosts_read(&list, config);
        if let Some(v) = self.host_view.as_mut() {
            v.set_hosts(list, tailnet.is_some());
            v.set_tailnet(tailnet);
            self.full = true;
            self.recompose();
        }
    }

    pub(super) fn host_pinged(&mut self, name: &str, text: String) {
        log::info!("hosts: {text}");
        if let Some(v) = self.host_view.as_mut() {
            v.pinged(name, text);
            self.full = true;
            self.recompose();
        }
    }

    pub(super) fn tailnet_read(&mut self, t: Option<tailnet::Tailnet>) {
        log::info!(
            "hosts: tailscale status read again ({})",
            t.as_ref().map_or("not installed".into(), tailnet::state_line)
        );
        if let Some(v) = self.host_view.as_mut() {
            v.set_tailnet(t);
            self.full = true;
            self.recompose();
        }
    }

    pub(super) fn tailscale_change_ended(&mut self, i: usize, code: Option<u32>) {
        self.tailscale_change = None;
        let text = self.tabs[i].session.handle.snapshot().map(|s| s.text()).unwrap_or_default();
        let (sudo, note) = tailnet::after_change(code, &text);
        self.tailscale_sudo = sudo;
        log::info!("hosts: the tailscale change ended (exit {}){note}", code.map_or("?".into(), |c| c.to_string()));
        if let Some(v) = self.host_view.as_mut() {
            v.sudo = self.tailscale_sudo;
        }
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-tailnet".into()).spawn(move || {
            let (_, t) = hosts::tailscale_status();
            let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Tailnet(t)));
        });
    }

    fn run_tailscale(&mut self, change: Change) -> Result<(), String> {
        let cmd = tailnet::command().ok_or("tailscale not found")?.to_string_lossy().into_owned();
        let sudo = self.tailscale_sudo && !cfg!(windows);
        let (program, args) = if sudo {
            ("sudo".to_string(), std::iter::once(cmd).chain(change.args()).collect())
        } else {
            (cmd, change.args())
        };
        let line = change.line(sudo);
        let spec = TabSpec { program, args, name: Some(line.clone()), custom: true, plain: true, ..TabSpec::default() };
        self.open_spec(spec)?;
        self.tailscale_change = self.tabs.last().map(|t| t.key());
        log::info!("hosts: ran `{line}` in a new tab");
        Ok(())
    }

    pub(super) fn host_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.host_view.as_mut() else { return false };
        v.note = None;
        let key = match text {
            Some(t @ ("/" | "c" | "f" | "g" | "q" | "j" | "k" | "p" | "s" | "u" | "x" | "*")) if !v.typing => {
                t.to_string()
            }
            _ => chord.key.clone(),
        };
        match v.key(&key, text, area.saturating_sub(3)) {
            hostview::Key::Stay => {
                if let Some(c) = v.armed() {
                    log::info!("hosts: armed `{c}`");
                }
            }
            hostview::Key::Ping(device) => {
                let proxy = self.proxy.clone();
                let _ = std::thread::Builder::new().name("haetty-ping".into()).spawn(move || {
                    let text = tailnet::ping(&device);
                    let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Ping(device, text)));
                });
            }
            hostview::Key::Run(change) => match self.run_tailscale(change) {
                Ok(()) => self.host_view = None,
                Err(e) => {
                    if let Some(v) = self.host_view.as_mut() {
                        v.note = Some(format!("not run: {e}"));
                    }
                }
            },
            hostview::Key::Forward { host, forward } => {
                let line = crate::forward::line(&forward, &host);
                let spec = TabSpec {
                    program: "ssh".into(),
                    args: crate::forward::args(&forward, &host),
                    name: Some(line.clone()),
                    custom: true,
                    plain: true,
                    ..TabSpec::default()
                };
                match self.open_spec(spec) {
                    Ok(()) => {
                        log::info!("hosts: ran `{line}` in a new tab");
                        self.host_view = None;
                    }
                    Err(e) => {
                        if let Some(v) = self.host_view.as_mut() {
                            v.note = Some(format!("not run: {e}"));
                        }
                    }
                }
            }
            hostview::Key::Transfer { host, send } => {
                self.transfer_open(Some(&host), send, vec![]);
                return true;
            }
            hostview::Key::Desktop { host } => {
                let row = self.host_view.as_ref().and_then(|v| v.hosts().iter().find(|h| h.name == host).cloned());
                let opened = row.ok_or_else(|| "no such host".to_string()).and_then(|h| self.open_desktop(&h));
                match opened {
                    Ok(()) => self.host_view = None,
                    Err(e) => {
                        if let Some(v) = self.host_view.as_mut() {
                            v.note = Some(format!("not opened: {e}"));
                        }
                    }
                }
            }
            hostview::Key::Close => self.host_view = None,
            hostview::Key::Pin(name) => {
                let note = self.device_pin_note(&name);
                if let Some(v) = self.host_view.as_mut() {
                    v.note = Some(note);
                }
            }
            hostview::Key::Connect { host, claude } => match self.connect(&host, claude) {
                Ok(Started::Tab) => self.host_view = None,
                Ok(Started::Trying) => {
                    if let Some(v) = self.host_view.as_mut() {
                        v.note = Some(format!("trying {} on the tailnet…", hosts::short(&host.name)));
                    }
                }
                Err(e) => {
                    if let Some(v) = self.host_view.as_mut() {
                        v.note = Some(format!("not connected: {e}"));
                    }
                }
            },
        }
        self.full = true;
        self.recompose();
        true
    }

    pub(super) fn connect_named(&mut self, name: &str, claude: bool) {
        let host = self.devices.hosts.iter().find(|h| h.name == name).cloned().unwrap_or_else(|| Host {
            name: name.to_string(),
            source: hosts::Source::Ssh,
            address: String::new(),
            remote_command: false,
            online: None,
            tailscale_ssh: None,
            last_seen: None,
            device: None,
            ts_ip: None,
            os: String::new(),
        });
        match self.connect(&host, claude) {
            Ok(Started::Tab) => {}
            Ok(Started::Trying) => self.show_hint(format!("trying {} on the tailnet…", hosts::short(name))),
            Err(e) => self.show_hint(format!("not connected: {e}")),
        }
    }

    fn connect(&mut self, host: &Host, claude: bool) -> Result<Started, String> {
        let daemon = self.cfg.ssh_host(&host.name).daemon;
        let addr = host.ts_ip.as_deref().and_then(|a| a.parse().ok());
        match tsway::first(host.online, addr, self.cfg.tailnet.port, daemon) {
            First::Ts(target) => {
                if self.ts_trying.is_some() {
                    return Err("a device is being tried on the tailnet".into());
                }
                self.ts_trying = Some(host.name.clone());
                log::info!("hosts: {}: the tailnet first (port {})", hosts::short(&host.name), target.port);
                let (proxy, row) = (self.proxy.clone(), host.clone());
                let spawned = std::thread::Builder::new().name("haetty-ts-try".into()).spawn(move || {
                    let tried = tsway::Tried(tsway::dial(&target));
                    let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::TsTried(row, claude, target, tried)));
                });
                if let Err(e) = spawned {
                    self.ts_trying = None;
                    return Err(e.to_string());
                }
                Ok(Started::Trying)
            }
            First::Ssh => self.open_remote(&host.name, &host.os, claude).map(|()| Started::Tab),
            First::Plain => self.plain_ssh(host, claude).map(|()| Started::Tab),
        }
    }

    fn plain_ssh(&mut self, host: &Host, claude: bool) -> Result<(), String> {
        let args = hosts::connect_args(&host.name, &self.cfg.ssh_host(&host.name), claude, host.remote_command);
        log::info!("hosts: a connection in a new tab ({})", if claude { "claude" } else { "shell" });
        self.open_spec(TabSpec { program: "ssh".into(), args, ..TabSpec::default() })
    }

    pub(super) fn ts_tried(&mut self, host: Host, claude: bool, target: tsway::Target, tried: tsway::Tried) {
        self.ts_trying = None;
        let daemon = self.cfg.ssh_host(&host.name).daemon;
        let short = hosts::short(&host.name).to_string();
        let opened = match tried.0 {
            Ok((client, live)) => self.open_remote_ts(&host.name, &host.os, claude, target, TsStart::Up(client, live)),
            Err(f) => {
                log::info!("hosts: {short}: {}", tsway::failure_text(&host.name, &f));
                match tsway::then(&host.name, &f, daemon) {
                    Then::Ssh => {
                        let said = tsway::failure_text(&host.name, &f);
                        self.open_remote_ts(&host.name, &host.os, claude, target, TsStart::ThenSsh(said))
                    }
                    Then::Plain => self.plain_ssh(&host, claude),
                    Then::Line(text) => {
                        self.open_remote_ts(&host.name, &host.os, claude, target, TsStart::Failed(text))
                    }
                }
            }
        };
        match opened {
            Ok(()) => self.host_view = None,
            Err(e) => match self.host_view.as_mut() {
                Some(v) => v.note = Some(format!("not connected: {e}")),
                None => self.show_hint(format!("not connected: {e}")),
            },
        }
        self.full = true;
        self.recompose();
    }

    pub(super) fn reconnect(&mut self) {
        let i = self.active;
        let Some(LocalSsh(spec)) = LocalSsh::dropped(&self.tabs[i]) else {
            let host = self.host_of(i).map_or("this tab".into(), |h| crate::hosts::short(&h).to_string());
            self.show_hint(format!("not reconnected: {host} has no lost connection of this computer's own ssh"));
            return;
        };
        let observable = self.tabs[i].observable;
        let old = self.tabs[i].session.id.clone();
        if let Err(e) = self.open_spec(spec) {
            self.show_hint(format!("not reconnected: {e}"));
            return;
        }
        if !self.adopt_last(i) {
            return;
        }
        if let Err(e) = self.client.close(&old) {
            log::warn!("closing the dropped session {old}: {e}");
        }
        let _ = self.client.detach(&old);
        if observable {
            self.set_observable(i, true);
        }
        log::info!("hosts: tab {} reconnected", i + 1);
        if self.focused {
            self.handle().focus(true);
        }
        self.update_title();
        self.relayout();
        self.save_last();
        self.full = true;
        self.recompose();
    }
}
