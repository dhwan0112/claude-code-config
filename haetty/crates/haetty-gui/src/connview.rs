use haetty_cc::toolset::Toolset;
use haetty_core::Cell;

use crate::panes::TabId;
use crate::ui::{blank, fit, put, Greys};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Run {
    Claude(Vec<String>),
    Type(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    Run(Run),
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Head,
    Keys,
    Gap,
    Group(&'static str),
    Text(String),
    Server(usize),
    Check,
    Add,
    Haetty,
}

pub struct ConnView {
    tab: TabId,
    pub folder: String,
    tools: Option<Toolset>,
    install: Vec<String>,
    name: String,
    rows: Vec<Row>,
    selected: usize,
    pub scroll: usize,
    pub filter: String,
    pub typing: bool,
    armed: bool,
    pub note: Option<String>,
}

fn words_match(q: &str, text: &str) -> bool {
    let l = text.to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| l.contains(w))
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

impl ConnView {
    pub fn new(tab: TabId, folder: String, install: Vec<String>, name: String, tools: Option<&Toolset>) -> ConnView {
        let mut v = ConnView {
            tab,
            folder,
            tools: None,
            install,
            name,
            rows: vec![],
            selected: 0,
            scroll: 0,
            filter: String::new(),
            typing: false,
            armed: false,
            note: None,
        };
        match tools {
            Some(t) => v.set_tools(t.clone()),
            None => v.fill(),
        }
        v
    }

    pub fn answered(&mut self, tab: TabId, folder: &str, t: &Toolset) {
        if self.tab == tab && self.folder == folder {
            self.set_tools(t.clone());
        }
    }

    fn set_tools(&mut self, t: Toolset) {
        let keep = self.rows.get(self.selected).cloned().filter(|_| self.tools.is_some());
        if keep.is_none() {
            self.selected = 0;
        }
        self.tools = Some(t);
        self.fill();
        if let Some(i) = keep.and_then(|k| self.rows.iter().position(|r| *r == k)) {
            self.selected = i;
        }
    }

    fn servers(&self) -> &[haetty_cc::toolset::Server] {
        self.tools.as_ref().map_or(&[], |t| &t.servers)
    }

    fn registered(&self) -> Option<&haetty_cc::toolset::Server> {
        self.servers().iter().find(|s| s.name == self.name)
    }

    fn fill(&mut self) {
        let mut rows = vec![Row::Head, Row::Keys, Row::Gap, Row::Group("MCP servers")];
        match &self.tools {
            None => rows.push(Row::Text("reading Claude Code's files…".into())),
            Some(t) => {
                let shown: Vec<usize> = (0..t.servers.len())
                    .filter(|&i| {
                        let s = &t.servers[i];
                        self.filter.is_empty()
                            || words_match(&self.filter, &format!("{} {} {}", s.name, s.scope.name(), s.transport))
                    })
                    .collect();
                if t.servers.is_empty() {
                    rows.push(Row::Text("none registered for this folder".into()));
                } else if shown.is_empty() {
                    rows.push(Row::Text("nothing matches".into()));
                }
                rows.extend(shown.into_iter().map(Row::Server));
                rows.push(Row::Gap);
                rows.push(Row::Group("Claude Code"));
                rows.push(Row::Text(format!(
                    "{} · {} · {} · {}",
                    plural(t.skills, "skill"),
                    plural(t.commands, "command"),
                    plural(t.agents, "subagent"),
                    plural(t.plugins, "plugin")
                )));
                let hooks: Vec<String> = t.hooks.iter().map(|(e, n)| format!("{e} {n}")).collect();
                rows.push(Row::Text(if hooks.is_empty() {
                    "no hooks".into()
                } else {
                    format!("hooks: {}", hooks.join(", "))
                }));
                for p in &t.unreadable {
                    rows.push(Row::Text(format!(
                        "not readable: {}",
                        crate::sessionview::home_short(&p.to_string_lossy())
                    )));
                }
            }
        }
        rows.extend([Row::Gap, Row::Group("Commands"), Row::Check, Row::Add, Row::Haetty]);
        self.rows = rows;
        if !self.pickable(self.selected) {
            self.selected = (0..self.rows.len()).find(|&i| self.pickable(i)).unwrap_or(0);
        }
    }

    fn pickable(&self, i: usize) -> bool {
        matches!(self.rows.get(i), Some(Row::Server(_) | Row::Check | Row::Add | Row::Haetty))
    }

    pub fn command(&self) -> Option<Run> {
        let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        Some(match self.rows.get(self.selected)? {
            Row::Server(i) => {
                let s = &self.servers()[*i];
                if self.armed {
                    Run::Claude(words(&["mcp", "remove", &s.name, "--scope", s.scope.name()]))
                } else {
                    Run::Claude(words(&["mcp", "get", &s.name]))
                }
            }
            Row::Check => Run::Claude(words(&["mcp", "list"])),
            Row::Add => Run::Type("claude mcp add --scope local ".into()),
            Row::Haetty => match self.registered() {
                Some(s) => Run::Claude(words(&["mcp", "remove", &s.name, "--scope", s.scope.name()])),
                None => Run::Claude(self.install.clone()),
            },
            _ => return None,
        })
    }

    fn command_line(&self) -> String {
        match self.command() {
            Some(Run::Claude(a)) => format!("Enter runs: claude {}", a.join(" ")),
            Some(Run::Type(t)) => format!("Enter types in a new tab: {}NAME -- COMMAND", t),
            None => String::new(),
        }
    }

    fn line(&self, r: &Row, w: usize) -> (String, bool, bool) {
        match r {
            Row::Head => {
                let n = self.servers().len();
                (
                    format!(
                        "Connections · {} · {}",
                        crate::sessionview::home_short(&self.folder),
                        plural(n, "MCP server")
                    ),
                    false,
                    true,
                )
            }
            Row::Keys if self.typing => (format!("/{}▏ · Enter: keep · Esc: clear", self.filter), true, false),
            Row::Keys => ("Enter: run the command below · x: remove a server · /: filter · Esc".into(), true, false),
            Row::Gap => (String::new(), false, false),
            Row::Group(g) => (g.to_string(), false, true),
            Row::Text(t) => (format!("  {t}"), true, false),
            Row::Server(i) => {
                let s = &self.servers()[*i];
                let nw = w.saturating_sub(42).clamp(8, 28);
                let name = fit(&s.name, nw);
                (format!("  {name:<nw$}  {:<8} {:<6} state unknown", s.scope.name(), s.transport), false, false)
            }
            Row::Check => ("  Check every server's state".into(), false, false),
            Row::Add => ("  Add a server…".into(), false, false),
            Row::Haetty => match self.registered() {
                Some(s) => (format!("  Remove haetty's server ({}, {})", s.name, s.scope.name()), false, false),
                None => (format!("  Install haetty's server ({}, user)", self.name), false, false),
            },
        }
    }

    pub fn lines(&self, w: usize) -> Vec<(String, bool, bool, bool)> {
        self.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let (t, dim, strong) = self.line(r, w);
                (t, dim, strong, i == self.selected && self.pickable(i))
            })
            .collect()
    }

    fn step(&mut self, d: isize) {
        let p: Vec<usize> = (0..self.rows.len()).filter(|&i| self.pickable(i)).collect();
        if p.is_empty() {
            return;
        }
        let at = p.iter().position(|&i| i == self.selected).unwrap_or(0) as isize;
        self.selected = p[(at + d).clamp(0, p.len() as isize - 1) as usize];
    }

    pub fn key(&mut self, key: &str, text: Option<&str>, height: usize) -> Key {
        if self.typing {
            match key {
                "escape" => {
                    self.typing = false;
                    self.filter.clear();
                }
                "enter" => self.typing = false,
                "backspace" => {
                    self.filter.pop();
                }
                "up" => self.step(-1),
                "down" => self.step(1),
                _ => {
                    if let Some(t) = text.filter(|t| t.chars().all(|c| !c.is_control())) {
                        self.filter.push_str(t);
                    }
                }
            }
            self.fill();
            self.follow(height);
            return Key::Stay;
        }
        let armed = std::mem::take(&mut self.armed);
        let k = match key {
            "escape" if armed => Key::Stay,
            "escape" if !self.filter.is_empty() => {
                self.filter.clear();
                self.fill();
                Key::Stay
            }
            "escape" | "q" => Key::Close,
            "down" | "j" => {
                self.step(1);
                Key::Stay
            }
            "up" | "k" => {
                self.step(-1);
                Key::Stay
            }
            "home" => {
                self.selected = (0..self.rows.len()).find(|&i| self.pickable(i)).unwrap_or(0);
                Key::Stay
            }
            "end" => {
                self.selected = (0..self.rows.len()).rev().find(|&i| self.pickable(i)).unwrap_or(0);
                Key::Stay
            }
            "/" => {
                self.typing = true;
                Key::Stay
            }
            "x" | "delete" => {
                self.armed = matches!(self.rows.get(self.selected), Some(Row::Server(_))) && !armed;
                Key::Stay
            }
            "enter" => {
                self.armed = armed;
                let run = self.command();
                self.armed = false;
                run.map_or(Key::Stay, Key::Run)
            }
            _ => Key::Stay,
        };
        self.fill();
        self.follow(height);
        k
    }

    fn follow(&mut self, height: usize) {
        let height = height.max(1);
        if self.selected < self.scroll + 2 {
            self.scroll = self.selected.saturating_sub(3);
        } else if self.selected >= self.scroll + height {
            self.scroll = self.selected + 1 - height;
        }
        self.scroll = self.scroll.min(self.rows.len().saturating_sub(height));
    }

    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
        if h == 0 {
            return rows;
        }
        let mut lines = self.lines(w.saturating_sub(4));
        if let Some(n) = &self.note {
            lines.insert(2, (n.clone(), true, false, false));
        }
        let body_h = h.saturating_sub(1);
        let top: Vec<_> = lines.iter().take(2).cloned().collect();
        let body = lines.iter().skip(2 + self.scroll.min(lines.len().saturating_sub(2)));
        for (row, (t, dim, strong, sel)) in rows.iter_mut().take(body_h).zip(top.iter().chain(body)) {
            let fg = if *strong || *sel {
                g.strong
            } else if *dim {
                g.dim
            } else {
                g.normal
            };
            if *sel {
                put(row, 0, "›", g.normal, g.bg, false);
            }
            put(row, 2, &fit(t, w.saturating_sub(4)), fg, g.bg, *strong);
        }
        if h >= 3 {
            let fg = if self.armed { g.strong } else { g.dim };
            put(&mut rows[h - 1], 2, &fit(&self.command_line(), w.saturating_sub(4)), fg, g.bg, self.armed);
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_cc::toolset::{Scope, Server};

    fn tools() -> Toolset {
        Toolset {
            servers: vec![
                Server { name: "github".into(), scope: Scope::Project, transport: "http".into() },
                Server { name: "files".into(), scope: Scope::User, transport: "stdio".into() },
            ],
            skills: 3,
            commands: 1,
            agents: 2,
            plugins: 0,
            hooks: vec![("PreToolUse".into(), 2), ("Stop".into(), 1)],
            ..Toolset::default()
        }
    }

    fn view() -> ConnView {
        let install =
            ["mcp", "add", "--scope", "user", "haetty", "--", "/bin/haetty", "mcp"].map(String::from).to_vec();
        ConnView::new(1, "/w/p".into(), install, "haetty".into(), Some(&tools()))
    }

    fn texts(v: &ConnView) -> Vec<String> {
        v.lines(76).into_iter().map(|l| l.0.trim_end().to_string()).collect()
    }

    fn claude(w: &str) -> Key {
        Key::Run(Run::Claude(w.split(' ').map(String::from).collect()))
    }

    #[test]
    fn the_screen_lists_servers_counts_and_hook_names() {
        let v = view();
        let t = texts(&v);
        assert_eq!(t[0], "Connections · /w/p · 2 MCP servers");
        assert!(t.iter().any(|l| l.starts_with("  github") && l.ends_with("project  http   state unknown")), "{t:?}");
        assert!(t.contains(&"  3 skills · 1 command · 2 subagents · 0 plugins".to_string()), "{t:?}");
        assert!(t.contains(&"  hooks: PreToolUse 2, Stop 1".to_string()), "{t:?}");
        assert!(t.contains(&"  Install haetty's server (haetty, user)".to_string()), "{t:?}");
        let reading = ConnView::new(1, "/w".into(), vec![], "haetty".into(), None);
        assert!(texts(&reading).contains(&"  reading Claude Code's files…".to_string()));
    }

    #[test]
    fn only_the_answer_for_its_own_tab_fills_the_screen() {
        let mut v = ConnView::new(4, "/w/p".into(), vec![], "haetty".into(), None);
        let reading = "  reading Claude Code's files…".to_string();
        v.answered(7, "/w/p", &tools());
        assert!(texts(&v).contains(&reading), "a tab of another host in a folder of the same name");
        v.answered(4, "/w/q", &tools());
        assert!(texts(&v).contains(&reading), "an answer for the folder the tab was in before");
        v.answered(4, "/w/p", &tools());
        assert_eq!(texts(&v)[0], "Connections · /w/p · 2 MCP servers");
    }

    #[test]
    fn enter_runs_the_rows_command_and_x_arms_a_removal() {
        let mut v = view();
        assert_eq!(v.command_line(), "Enter runs: claude mcp get github");
        assert_eq!(v.key("enter", None, 20), claude("mcp get github"));
        assert_eq!(v.key("x", None, 20), Key::Stay);
        assert_eq!(v.command_line(), "Enter runs: claude mcp remove github --scope project");
        assert_eq!(v.key("escape", None, 20), Key::Stay, "Esc disarms first");
        assert_eq!(v.command_line(), "Enter runs: claude mcp get github");
        v.key("x", None, 20);
        assert_eq!(v.key("enter", None, 20), claude("mcp remove github --scope project"));
        assert_eq!(v.key("enter", None, 20), claude("mcp get github"), "a removal is armed once");
        v.key("down", None, 20);
        v.key("down", None, 20);
        assert_eq!(v.key("enter", None, 20), claude("mcp list"));
        v.key("x", None, 20);
        assert_eq!(v.command_line(), "Enter runs: claude mcp list", "x arms only a server");
        v.key("down", None, 20);
        assert_eq!(v.key("enter", None, 20), Key::Run(Run::Type("claude mcp add --scope local ".into())));
        v.key("down", None, 20);
        assert_eq!(v.key("enter", None, 20), claude("mcp add --scope user haetty -- /bin/haetty mcp"));
        assert_eq!(v.key("escape", None, 20), Key::Close);
    }

    #[test]
    fn the_filter_takes_text_that_comes_without_a_key() {
        let mut v = view();
        v.key("/", Some("/"), 20);
        v.key("", Some("한글"), 20);
        assert_eq!(v.filter, "한글");
    }

    #[test]
    fn a_registered_haetty_offers_its_removal_and_the_filter_narrows_servers() {
        let mut v = view();
        let mut t = tools();
        t.servers.push(Server { name: "haetty".into(), scope: Scope::Local, transport: "stdio".into() });
        v.set_tools(t);
        v.key("end", None, 20);
        assert_eq!(v.key("enter", None, 20), claude("mcp remove haetty --scope local"));
        v.key("/", Some("/"), 20);
        for c in ["g", "i", "t"] {
            v.key(c, Some(c), 20);
        }
        v.key("enter", None, 20);
        let t = texts(&v);
        assert!(t.iter().any(|l| l.starts_with("  github")) && !t.iter().any(|l| l.starts_with("  files")), "{t:?}");
        v.key("home", None, 20);
        assert_eq!(v.command_line(), "Enter runs: claude mcp get github");
    }
}
