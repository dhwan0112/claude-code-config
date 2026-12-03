//! The Connections screen and the sidebar's Tools section in the window (stage P5): Claude Code's files are read off
//! the UI thread (`haetty_cc::toolset`), and a row's command runs in a new tab of the project's folder.

use std::sync::Arc;
use std::time::{Duration, Instant};

use haetty_proto::Origin;

use super::{SidebarEvent, TabSpec, UserEvent, Win};
use crate::connview::{self, ConnView, Run};
use crate::keymap::Chord;

/// How often the active tab's tool list is read again while the sidebar shows it.
pub(super) const TOOLS_EVERY: Duration = Duration::from_secs(15);

impl Win {
    /// Reads the toolset of `dir` on a thread; the answer comes as `SidebarEvent::Tools`.
    pub(super) fn read_tools(&self, sid: String, dir: String) {
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-tools".into()).spawn(move || {
            let t = haetty_cc::toolset::Places::from_env()
                .map(|p| haetty_cc::toolset::scan(&p, std::path::Path::new(&dir)))
                .unwrap_or_default();
            let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Tools(sid, dir, Box::new(t))));
        });
    }

    /// The active tab's tool list is due: read it (once at a time).
    pub(super) fn tools_tick(&mut self, now: Instant) -> Option<Instant> {
        let i = self.active;
        let dir = self.tabs[i].folder()?;
        let due = self.tabs[i].tools_at.is_none_or(|t| now.duration_since(t) >= TOOLS_EVERY);
        if due && !self.tabs[i].tools_busy {
            self.tabs[i].tools_busy = true;
            self.tabs[i].tools_at = Some(now);
            self.read_tools(self.tabs[i].session.id.clone(), dir);
        }
        self.tabs[i].tools_at.map(|t| t + TOOLS_EVERY)
    }

    pub(super) fn tools_read(&mut self, sid: &str, dir: &str, t: haetty_cc::toolset::Toolset) {
        log::info!(
            "tools: {} MCP servers, {} skills, {} commands, {} subagents, {} plugins, {} hook events, {} unreadable",
            t.servers.len(),
            t.skills,
            t.commands,
            t.agents,
            t.plugins,
            t.hooks.len(),
            t.unreadable.len()
        );
        if let Some(v) = self.conn_view.as_mut().filter(|v| v.folder == dir) {
            v.set_tools(t.clone());
        }
        if let Some(tab) = self.tabs.iter_mut().find(|x| x.session.id == sid) {
            tab.tools_busy = false;
            tab.tools = Some(Arc::new(t));
        }
    }

    pub(super) fn open_connections(&mut self) {
        let Some(dir) = self.tabs.get(self.active).and_then(|t| t.folder()) else { return };
        let exe = haetty_proto::product::exe_path();
        let admin = crate::mcp::Admin { install: true, scope: "user".into(), print: true };
        let install = crate::mcp::claude_args(&admin, &crate::mcp::server_exe(&exe));
        let mut v = ConnView::new(dir.clone(), install, crate::mcp::server_name());
        if let Some(t) = self.tabs[self.active].tools.as_deref() {
            v.set_tools(t.clone());
        }
        self.conn_view = Some(v);
        self.host_view = None;
        log::info!("connections: opened");
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        self.read_tools(self.tabs[self.active].session.id.clone(), dir);
        self.full = true;
        self.recompose();
    }

    /// A key while the Connections screen is shown: nothing reaches the program. True when taken.
    pub(super) fn conn_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.conn_view.as_mut() else { return false };
        v.note = None;
        let key = match text {
            Some(t @ ("/" | "x" | "q" | "j" | "k")) if !v.typing => t.to_string(),
            _ => chord.key.clone(),
        };
        match v.key(&key, text, area.saturating_sub(3)) {
            connview::Key::Stay => {}
            connview::Key::Close => self.conn_view = None,
            connview::Key::Run(r) => self.run_connection(r),
        }
        self.full = true;
        self.recompose();
        true
    }

    /// Claude Code's command in a new tab of the project's folder (its own integration off: `claude mcp …` takes no
    /// `--settings`), or a shell tab with the text typed and not run.
    fn run_connection(&mut self, r: Run) {
        let Some(dir) = self.conn_view.as_ref().map(|v| v.folder.clone()) else { return };
        let root = haetty_cc::toolset::project_root(std::path::Path::new(&dir)).to_string_lossy().into_owned();
        let result = match r {
            Run::Claude(args) => match crate::mcp::real_claude() {
                Some(claude) => {
                    let name = format!("claude {}", args.iter().take(3).cloned().collect::<Vec<_>>().join(" "));
                    let spec = TabSpec {
                        program: claude.to_string_lossy().into_owned(),
                        args,
                        cwd: Some(root),
                        name: Some(name),
                        custom: true,
                        plain: true,
                        ..TabSpec::default()
                    };
                    self.open_spec(spec)
                }
                None => Err("no claude on PATH".into()),
            },
            Run::Type(text) => {
                let spec = TabSpec {
                    program: self.command.0.clone(),
                    args: self.command.1.clone(),
                    cwd: Some(root),
                    ..TabSpec::default()
                };
                self.open_spec(spec).map(|()| {
                    if let Some(t) = self.tabs.last() {
                        t.session.handle.paste(Origin::Human, text);
                    }
                })
            }
        };
        match result {
            Ok(()) => {
                log::info!("connections: ran a command in a new tab");
                self.conn_view = None;
            }
            Err(e) => {
                if let Some(v) = self.conn_view.as_mut() {
                    v.note = Some(format!("not run: {e}"));
                }
            }
        }
    }
}
