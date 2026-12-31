use std::sync::Arc;
use std::time::{Duration, Instant};

use haetty_proto::Origin;

use super::{TabSpec, Win};
use crate::connview::{self, ConnView, Run};
use crate::keymap::Chord;

pub(super) const TOOLS_EVERY: Duration = Duration::from_secs(15);
const PROMPT_WAIT: Duration = Duration::from_secs(5);
const NOT_TYPED_HINT: Duration = Duration::from_secs(15);

pub(super) struct PendingPaste {
    text: String,
    until: Instant,
}

#[derive(Debug, PartialEq)]
enum Step {
    Wait,
    Paste,
    Hint,
    Drop,
}

fn next_step(at_prompt: bool, ended: bool, now: Instant, until: Instant) -> Step {
    match (ended, at_prompt) {
        (true, _) => Step::Drop,
        (_, true) => Step::Paste,
        _ if now >= until => Step::Hint,
        _ => Step::Wait,
    }
}

fn tells_its_prompt(program: &str, windows: bool) -> bool {
    let name = std::path::Path::new(program).file_name().and_then(|n| n.to_str()).unwrap_or_default();
    !windows && matches!(name, "zsh" | "bash" | "fish")
}

fn not_typed(text: &str) -> String {
    format!("not typed, the shell showed no prompt in {} s: {text}NAME -- COMMAND", PROMPT_WAIT.as_secs())
}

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

    pub(super) fn paste_when_at_prompt(&mut self, i: usize, now: Instant) -> Option<Instant> {
        let t = &mut self.tabs[i];
        let until = t.pending_paste.as_ref()?.until;
        let at_prompt = t.snap.as_ref().is_some_and(|s| s.modes.bracketed_paste);
        let step = next_step(at_prompt, t.exited.is_some(), now, until);
        if step == Step::Wait {
            return Some(until);
        }
        let text = t.pending_paste.take()?.text;
        match step {
            Step::Paste => {
                t.session.handle.paste(Origin::Human, text);
                log::info!("connections: typed at the shell's prompt");
            }
            Step::Hint => {
                log::info!("connections: not typed, no prompt in {} s", PROMPT_WAIT.as_secs());
                self.hint = Some((not_typed(&text), now + (NOT_TYPED_HINT - super::CONFIRM)));
                self.recompose();
            }
            Step::Drop | Step::Wait => {}
        }
        None
    }

    pub(super) fn paste_tick(&mut self, now: Instant) -> Option<Instant> {
        (0..self.tabs.len()).filter_map(|i| self.paste_when_at_prompt(i, now)).min()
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
                let waits = tells_its_prompt(&spec.program, cfg!(windows));
                self.open_spec(spec).map(|()| {
                    if let Some(t) = self.tabs.last_mut() {
                        if waits {
                            t.pending_paste = Some(PendingPaste { text, until: Instant::now() + PROMPT_WAIT });
                        } else {
                            t.session.handle.paste(Origin::Human, text);
                        }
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
    use super::{next_step, not_typed, tells_its_prompt, type_tab_spec, Step, PROMPT_WAIT};
    use std::time::{Duration, Instant};

    #[test]
    fn only_shells_that_say_when_they_are_at_their_prompt_are_waited_for() {
        for (program, waited) in [
            ("zsh", true),
            ("/usr/bin/zsh", true),
            ("/bin/bash", true),
            ("/usr/local/bin/fish", true),
            ("/bin/dash", false),
            ("/bin/sh", false),
            ("nu", false),
            ("/opt/zsh/run", false),
            ("", false),
        ] {
            assert_eq!(tells_its_prompt(program, false), waited, "{program}");
            assert!(!tells_its_prompt(program, true), "{program} on Windows is typed into at once, as before");
        }
        for program in ["pwsh.exe", "C:\\Program Files\\Git\\bin\\bash.exe", "bash.exe", "bash", "cmd.exe"] {
            assert!(!tells_its_prompt(program, true), "{program}");
        }
    }

    #[test]
    fn the_text_is_typed_at_the_prompt_and_shown_when_none_comes() {
        let t0 = Instant::now();
        let until = t0 + PROMPT_WAIT;
        let ms = Duration::from_millis;
        for (at_prompt, ended, after, step) in [
            (false, false, ms(0), Step::Wait),
            (false, false, ms(4999), Step::Wait),
            (true, false, ms(18), Step::Paste),
            (true, false, ms(665), Step::Paste),
            (true, false, ms(5000), Step::Paste),
            (false, false, ms(5000), Step::Hint),
            (false, true, ms(5000), Step::Drop),
            (true, true, ms(18), Step::Drop),
        ] {
            assert_eq!(next_step(at_prompt, ended, t0 + after, until), step, "{at_prompt} {ended} {after:?}");
        }
        assert!(not_typed("claude mcp add --scope local ").ends_with(": claude mcp add --scope local NAME -- COMMAND"));
    }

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
