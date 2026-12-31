use std::sync::Arc;
use std::time::{Duration, Instant};

use haetty_proto::Origin;

use super::{TabSpec, Win};
use crate::connview::{self, ConnView, Run};
use crate::keymap::Chord;

pub(super) const TOOLS_EVERY: Duration = Duration::from_secs(15);

impl Win {
    pub(super) fn read_tools(&mut self, i: usize) {
        self.fill_from_last(i);
        let q = haetty_proto::query::Query::GetToolset { session: self.tabs[i].session.id.clone() };
        self.tabs[i].tools_busy = self.ask_tab(i, q);
    }

    pub(super) fn tools_tick(&mut self, now: Instant) -> Option<Instant> {
        let i = self.active;
        if self.tabs[i].exited.is_some() || !self.tabs[i].shows_tools() {
            return None;
        }
        let due = self.tabs[i].tools_at.is_none_or(|t| now.duration_since(t) >= TOOLS_EVERY);
        if due && !self.tabs[i].tools_busy {
            self.tabs[i].tools_at = Some(now);
            self.read_tools(i);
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
        if let Some(i) = self.tabs.iter().position(|x| x.session.id == sid) {
            self.tabs[i].tools_busy = false;
            self.tabs[i].tools = Some(Arc::new(t));
            self.keep_last_tools(i);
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
        self.transfers.view = None;
        log::info!("connections: opened");
        self.session_view = None;
        self.proc_view = None;
        self.fleet_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        self.read_tools(self.active);
        self.full = true;
        self.recompose();
    }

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
                let spec = type_tab_spec(&self.command, root);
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

fn type_tab_spec(command: &(String, Vec<String>), root: String) -> TabSpec {
    TabSpec { program: command.0.clone(), args: command.1.clone(), cwd: Some(root), ..TabSpec::default() }
}

#[cfg(test)]
mod tests {
    use super::type_tab_spec;

    #[test]
    fn add_a_server_types_into_a_shell_that_has_haettys_integration() {
        let cmd = ("my-shell".to_string(), vec![]);
        let spec = type_tab_spec(&cmd, "/work/repo".into());
        assert!(
            spec.integrates(true),
            "without it zsh gets no ZDOTDIR and its first-run screen takes the typed command"
        );
        assert!(!spec.integrates(false), "the person's setting still counts");
        assert_eq!(spec.program, "my-shell");
        assert!(spec.args.is_empty(), "the daemon gives ZDOTDIR only to a shell without arguments");
        assert_eq!(spec.cwd.as_deref(), Some("/work/repo"));
        assert!(!spec.custom);
    }
}
