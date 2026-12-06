//! The Hosts screen and SSH tabs in the window (stage P6): the list is read off the UI thread (`hosts::read_all`), a
//! connection is the system's `ssh` in a new tab, and a tab whose `ssh` ended with its connection error (255) stays
//! with "connection lost · Enter to reconnect", Enter starting the same connection again in its place. Stage T1:
//! Tailscale's state on the screen; a change (`tailscale up`, `down`, `set --exit-node=…`) runs only by Enter, in a
//! new tab where a `sudo` password is the person's to type, and `status` is read again when that tab's command ends.

use super::{SidebarEvent, TabSpec, UserEvent, Win};
use crate::hosts::{self, Host};
use crate::hostview::{self, HostView};
use crate::keymap::Chord;
use crate::tailnet::{self, Change};

impl Win {
    pub(super) fn open_hosts(&mut self) {
        let config = hosts::config_path()
            .map(|p| crate::sessionview::home_short(&p.to_string_lossy()))
            .unwrap_or_else(|| "~/.ssh/config".into());
        let mut view = HostView::new(config, false);
        view.daemon_hosts = self.cfg.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(n, _)| n.clone()).collect();
        view.sudo = self.tailscale_sudo;
        self.host_view = Some(view);
        log::info!("hosts: opened");
        self.conn_view = None;
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-hosts".into()).spawn(move || {
            let (list, tailnet) = hosts::read_with_tailnet();
            let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Hosts(list, tailnet)));
        });
        self.full = true;
        self.recompose();
    }

    pub(super) fn hosts_read(&mut self, list: Vec<Host>, tailnet: Option<tailnet::Tailnet>) {
        let installed = if tailnet.is_some() { "installed" } else { "not installed" };
        log::info!("hosts: {} rows (tailscale {installed})", list.len());
        if let Some(t) = &tailnet {
            log::info!("hosts: {}", tailnet::state_line(t));
        }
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

    /// The tab of a Tailscale change ended: whether it asked for root, then `status` again.
    pub(super) fn tailscale_change_ended(&mut self, i: usize, code: Option<u32>) {
        self.tailscale_change = None;
        let text = self.tabs[i].session.handle.snapshot().map(|s| s.text()).unwrap_or_default();
        self.tailscale_sudo = code != Some(0) && tailnet::denied(&text);
        log::info!(
            "hosts: the tailscale change ended (exit {}){}",
            code.map_or("?".into(), |c| c.to_string()),
            if self.tailscale_sudo { "; it needs root: the next change is shown with sudo" } else { "" }
        );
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

    /// A key while the Hosts screen is shown: nothing reaches the program. True when taken.
    pub(super) fn host_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.host_view.as_mut() else { return false };
        v.note = None;
        let key = match text {
            Some(t @ ("/" | "c" | "q" | "j" | "k" | "p" | "u" | "x")) if !v.typing => t.to_string(),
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
            hostview::Key::Close => self.host_view = None,
            hostview::Key::Connect { host, claude } => match self.connect(&host, claude) {
                Ok(()) => self.host_view = None,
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

    fn connect(&mut self, host: &Host, claude: bool) -> Result<(), String> {
        if self.cfg.ssh_host(&host.name).daemon {
            return self.open_remote(&host.name, claude);
        }
        let args = hosts::connect_args(&host.name, &self.cfg.ssh_host(&host.name), claude, host.remote_command);
        log::info!("hosts: a connection in a new tab ({})", if claude { "claude" } else { "shell" });
        self.open_spec(TabSpec { program: "ssh".into(), args, ..TabSpec::default() })
    }

    /// The active tab's connection dropped: start the same `ssh` again in its place.
    pub(super) fn reconnect(&mut self) {
        let i = self.active;
        let spec = self.tabs[i].spec.clone();
        let observable = self.tabs[i].observable;
        let old = self.tabs[i].session.id.clone();
        if let Err(e) = self.open_spec(spec) {
            self.show_hint(format!("not reconnected: {e}"));
            return;
        }
        let Some(new) = self.tabs.pop() else { return };
        drop(std::mem::replace(&mut self.tabs[i], new));
        self.active = i;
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
