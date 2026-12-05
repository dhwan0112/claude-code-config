//! The Hosts screen and SSH tabs in the window (stage P6): the list is read off the UI thread (`hosts::read_all`), a
//! connection is the system's `ssh` in a new tab, and a tab whose `ssh` ended with its connection error (255) stays
//! with "connection lost · Enter to reconnect", Enter starting the same connection again in its place.

use super::{SidebarEvent, TabSpec, UserEvent, Win};
use crate::hosts::{self, Host};
use crate::hostview::{self, HostView};
use crate::keymap::Chord;

impl Win {
    pub(super) fn open_hosts(&mut self) {
        let config = hosts::config_path()
            .map(|p| crate::sessionview::home_short(&p.to_string_lossy()))
            .unwrap_or_else(|| "~/.ssh/config".into());
        let mut view = HostView::new(config, false);
        view.daemon_hosts = self.cfg.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(n, _)| n.clone()).collect();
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
            let list = hosts::read_all();
            let tailscale = hosts::on_path("tailscale");
            let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Hosts(list, tailscale)));
        });
        self.full = true;
        self.recompose();
    }

    pub(super) fn hosts_read(&mut self, list: Vec<Host>, tailscale: bool) {
        log::info!("hosts: {} rows (tailscale {})", list.len(), if tailscale { "installed" } else { "not installed" });
        if let Some(v) = self.host_view.as_mut() {
            v.set_hosts(list, tailscale);
            self.full = true;
            self.recompose();
        }
    }

    /// A key while the Hosts screen is shown: nothing reaches the program. True when taken.
    pub(super) fn host_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.host_view.as_mut() else { return false };
        v.note = None;
        let key = match text {
            Some(t @ ("/" | "c" | "q" | "j" | "k")) if !v.typing => t.to_string(),
            _ => chord.key.clone(),
        };
        match v.key(&key, text, area.saturating_sub(3)) {
            hostview::Key::Stay => {}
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
