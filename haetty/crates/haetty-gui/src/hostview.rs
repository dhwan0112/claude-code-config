//! The Hosts screen (stage P6, DESIGN.md §2.1): the hosts of the person's `~/.ssh/config` and the devices of
//! `tailscale status` in one list, one row per machine. Greys only, the frame and keys of the other overlays. Enter
//! connects in a new tab (the system's `ssh`), `c` connects and runs Claude Code there (`ssh-host.NAME.command` when
//! set).

use haetty_core::Cell;

use crate::hosts::{Host, Source};
use crate::ui::{blank, fit, put, Greys};

/// What a key asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    /// A new tab with `ssh` to this host; `claude`: running the host's command (Claude Code by default).
    Connect {
        host: Host,
        claude: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Head,
    Keys,
    Gap,
    Text(String),
    Host(usize),
}

pub struct HostView {
    hosts: Option<Vec<Host>>,
    config: String,
    tailscale: bool,
    rows: Vec<Row>,
    selected: usize,
    pub scroll: usize,
    pub filter: String,
    pub typing: bool,
    pub note: Option<String>,
    /// Hosts with `ssh-host.NAME.daemon = yes`: Enter opens a tab of their haetty (stage R2).
    pub daemon_hosts: Vec<String>,
}

fn words_match(q: &str, text: &str) -> bool {
    let l = text.to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| l.contains(w))
}

impl HostView {
    pub fn new(config: String, tailscale: bool) -> HostView {
        let mut v = HostView {
            hosts: None,
            config,
            tailscale,
            rows: vec![],
            selected: 0,
            scroll: 0,
            filter: String::new(),
            typing: false,
            note: None,
            daemon_hosts: vec![],
        };
        v.fill();
        v
    }

    pub fn set_hosts(&mut self, hosts: Vec<Host>, tailscale: bool) {
        self.hosts = Some(hosts);
        self.tailscale = tailscale;
        self.selected = 0;
        self.fill();
    }

    fn list(&self) -> &[Host] {
        self.hosts.as_deref().unwrap_or(&[])
    }

    fn fill(&mut self) {
        let mut rows = vec![Row::Head, Row::Keys, Row::Gap];
        match &self.hosts {
            None => rows.push(Row::Text("reading the SSH config and tailscale…".into())),
            Some(h) if h.is_empty() => {
                rows.push(Row::Text(format!("no host in {}", self.config)));
                if !self.tailscale {
                    rows.push(Row::Text("tailscale is not installed".into()));
                }
            }
            Some(h) => {
                let shown: Vec<usize> = (0..h.len())
                    .filter(|&i| {
                        self.filter.is_empty()
                            || words_match(
                                &self.filter,
                                &format!("{} {} {}", h[i].name, h[i].address, h[i].source.name()),
                            )
                    })
                    .collect();
                if shown.is_empty() {
                    rows.push(Row::Text("nothing matches".into()));
                }
                rows.extend(shown.into_iter().map(Row::Host));
            }
        }
        self.rows = rows;
        if !self.pickable(self.selected) {
            self.selected = (0..self.rows.len()).find(|&i| self.pickable(i)).unwrap_or(0);
        }
    }

    fn pickable(&self, i: usize) -> bool {
        matches!(self.rows.get(i), Some(Row::Host(_)))
    }

    /// The selected host.
    pub fn host(&self) -> Option<&Host> {
        match self.rows.get(self.selected)? {
            Row::Host(i) => self.list().get(*i),
            _ => None,
        }
    }

    fn state(h: &Host) -> String {
        let online = match h.online {
            Some(true) => "online",
            Some(false) => "offline",
            None => "",
        };
        let ssh = if h.tailscale_ssh == Some(true) { "tailscale ssh" } else { "" };
        [online, ssh, h.source.name()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ")
    }

    fn line(&self, r: &Row, w: usize) -> (String, bool, bool) {
        match r {
            Row::Head => {
                let n = self.list().len();
                let src = if self.tailscale { format!("{} and tailscale", self.config) } else { self.config.clone() };
                (format!("Hosts · {n} host{} · {src}", if n == 1 { "" } else { "s" }), false, true)
            }
            Row::Keys if self.typing => (format!("/{}▏ · Enter: keep · Esc: clear", self.filter), true, false),
            Row::Keys => {
                ("Enter: connect in a new tab · c: connect and run claude · /: filter · Esc".into(), true, false)
            }
            Row::Gap => (String::new(), false, false),
            Row::Text(t) => (format!("  {t}"), true, false),
            Row::Host(i) => {
                let h = &self.list()[*i];
                let nw = (w / 4).clamp(10, 32);
                let aw = (w / 3).min(30);
                let name = fit(&h.name, nw);
                let addr = fit(&h.address, aw);
                (format!("  {name:<nw$}  {addr:<aw$}  {}", Self::state(h)), h.online == Some(false), false)
            }
        }
    }

    /// The rows as (text, dim, strong, selected) for a width of `w` cells.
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

    fn command_line(&self) -> String {
        match self.host() {
            Some(h) if h.source == Source::Tailscale && h.tailscale_ssh != Some(true) => {
                format!("Enter runs: ssh {} (not in the SSH config; it does not run Tailscale SSH)", h.name)
            }
            Some(h) if self.daemon_hosts.contains(&h.name) => {
                format!("Enter opens: a tab of {}'s haetty (ssh {} haetty bridge)", h.name, h.name)
            }
            Some(h) => format!("Enter runs: ssh {}", h.name),
            None => String::new(),
        }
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
        let k = match key {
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
            "enter" | "c" => match self.host() {
                Some(h) => Key::Connect { host: h.clone(), claude: key == "c" },
                None => Key::Stay,
            },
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

    /// The view's rows over an area of `w` × `h`: the two head rows, the list, and the command on the last row.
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
            put(&mut rows[h - 1], 2, &fit(&self.command_line(), w.saturating_sub(4)), g.dim, g.bg, false);
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str, address: &str, source: Source, online: Option<bool>, ts: Option<bool>) -> Host {
        Host { name: name.into(), source, address: address.into(), remote_command: false, online, tailscale_ssh: ts }
    }

    fn view() -> HostView {
        let mut v = HostView::new("~/.ssh/config".into(), true);
        v.set_hosts(
            vec![
                host("pauli", "kim@pauli.tail1.ts.net", Source::Both, Some(true), Some(true)),
                host("work", "10.0.0.5:2202", Source::Ssh, None, None),
                host("phone.tail1.ts.net", "", Source::Tailscale, Some(false), Some(false)),
            ],
            true,
        );
        v
    }

    fn texts(v: &HostView) -> Vec<String> {
        v.lines(90).into_iter().map(|l| l.0.trim_end().to_string()).collect()
    }

    #[test]
    fn one_row_per_machine_with_its_state() {
        let v = view();
        let t = texts(&v);
        assert_eq!(t[0], "Hosts · 3 hosts · ~/.ssh/config and tailscale");
        assert!(
            t[3].starts_with("  pauli") && t[3].ends_with("online · tailscale ssh · ssh config, tailscale"),
            "{t:?}"
        );
        assert!(t[4].contains("10.0.0.5:2202") && t[4].ends_with("ssh config"), "{t:?}");
        assert!(t[5].ends_with("offline · tailscale"), "{t:?}");
        assert!(v.lines(90)[5].1, "an offline machine is dim");
        let reading = HostView::new("~/.ssh/config".into(), false);
        assert_eq!(texts(&reading)[3], "  reading the SSH config and tailscale…");
        let mut none = HostView::new("~/.ssh/config".into(), false);
        none.set_hosts(vec![], false);
        assert_eq!(&texts(&none)[3..], ["  no host in ~/.ssh/config", "  tailscale is not installed"]);
    }

    #[test]
    fn enter_connects_c_runs_claude_and_the_filter_narrows() {
        let mut v = view();
        assert_eq!(v.command_line(), "Enter runs: ssh pauli");
        v.daemon_hosts = vec!["pauli".into()];
        assert_eq!(v.command_line(), "Enter opens: a tab of pauli's haetty (ssh pauli haetty bridge)");
        v.daemon_hosts.clear();
        assert!(matches!(v.key("enter", None, 20), Key::Connect { ref host, claude: false } if host.name == "pauli"));
        v.key("down", None, 20);
        assert!(matches!(v.key("c", Some("c"), 20), Key::Connect { ref host, claude: true } if host.name == "work"));
        v.key("end", None, 20);
        assert!(v.command_line().contains("does not run Tailscale SSH"), "{}", v.command_line());
        v.key("/", Some("/"), 20);
        for c in ["w", "o", "r"] {
            v.key(c, Some(c), 20);
        }
        assert_eq!(v.key("c", Some("c"), 20), Key::Stay, "c is typed while filtering");
        v.key("backspace", None, 20);
        v.key("enter", None, 20);
        let t = texts(&v);
        assert!(t.iter().any(|l| l.starts_with("  work")) && !t.iter().any(|l| l.starts_with("  pauli")), "{t:?}");
        assert_eq!(v.key("escape", None, 20), Key::Stay, "Esc clears the filter first");
        assert_eq!(v.key("escape", None, 20), Key::Close);
    }
}
