use std::collections::HashMap;

use haetty_core::Cell;

use crate::hosts::{Host, Source};
use crate::tailnet::{self, Change, Tailnet};
use crate::ui::{blank, fit, put, Greys};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    Connect { host: Host, claude: bool },
    Ping(String),
    Run(Change),
    Forward { host: String, forward: crate::forward::Forward },
    Pin(String),
    Transfer { host: String, send: bool },
    Desktop { host: String },
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Head,
    Keys,
    Tail,
    Gap,
    Text(String),
    Host(usize),
    Desktop(usize),
    Exit(Option<String>),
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
    pub daemon_hosts: Vec<String>,
    pub desktop_hosts: Vec<String>,
    pub ts_hosts: Vec<String>,
    tailnet: Option<Tailnet>,
    pub sudo: bool,
    armed: Option<Change>,
    forwarding: Option<(String, String)>,
    exits: Option<usize>,
    back: usize,
    pings: HashMap<String, String>,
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
            desktop_hosts: vec![],
            ts_hosts: vec![],
            tailnet: None,
            sudo: false,
            armed: None,
            forwarding: None,
            exits: None,
            back: 0,
            pings: HashMap::new(),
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

    pub fn set_tailnet(&mut self, t: Option<Tailnet>) {
        let shift = t.is_some() as usize;
        let before = self.tailnet.is_some() as usize;
        self.selected = (self.selected + shift).saturating_sub(before);
        self.tailscale = t.is_some();
        self.tailnet = t;
        self.fill();
    }

    pub fn pinged(&mut self, name: &str, text: String) {
        self.pings.insert(name.to_string(), text);
    }

    pub fn armed(&self) -> Option<String> {
        self.pending().map(|c| c.line(self.sudo))
    }

    fn pending(&self) -> Option<Change> {
        if self.exits.is_some() {
            return match self.rows.get(self.selected) {
                Some(Row::Exit(n)) => Some(Change::ExitNode(n.clone())),
                _ => None,
            };
        }
        self.armed.clone()
    }

    fn exit_rows(&self) -> Vec<Row> {
        let t = self.tailnet.as_ref();
        let mut rows = vec![Row::Exit(None)];
        rows.extend(t.map(|t| t.exit_options.clone()).unwrap_or_default().into_iter().map(|n| Row::Exit(Some(n))));
        rows
    }

    pub fn hosts(&self) -> &[Host] {
        self.list()
    }

    fn list(&self) -> &[Host] {
        self.hosts.as_deref().unwrap_or(&[])
    }

    fn fill(&mut self) {
        let mut rows = vec![Row::Head, Row::Keys];
        if self.tailnet.is_some() {
            rows.push(Row::Tail);
        }
        rows.push(Row::Gap);
        if let Some(at) = self.exits {
            rows.extend(self.exit_rows());
            self.rows = rows;
            self.selected = (at + 4).min(self.rows.len() - 1);
            if !self.pickable(self.selected) {
                self.selected = 4;
            }
            return;
        }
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
                for i in shown {
                    rows.push(Row::Host(i));
                    if self.desktop_hosts.contains(&h[i].name) {
                        rows.push(Row::Desktop(i));
                    }
                }
            }
        }
        self.rows = rows;
        if !self.pickable(self.selected) {
            self.selected = (0..self.rows.len()).find(|&i| self.pickable(i)).unwrap_or(0);
        }
    }

    fn pickable(&self, i: usize) -> bool {
        matches!(self.rows.get(i), Some(Row::Host(_) | Row::Desktop(_) | Row::Exit(_)))
    }

    pub fn host(&self) -> Option<&Host> {
        match self.rows.get(self.selected)? {
            Row::Host(i) => self.list().get(*i),
            _ => None,
        }
    }

    fn desktop_of(&self) -> Option<&Host> {
        match self.rows.get(self.selected)? {
            Row::Desktop(i) => self.list().get(*i),
            _ => None,
        }
    }

    fn state(&self, h: &Host) -> String {
        if let Some(p) = h.device.as_ref().and_then(|d| self.pings.get(d)) {
            return p.clone();
        }
        let online = match h.online {
            Some(true) => "online",
            Some(false) => "offline",
            None => "",
        };
        let seen = h.last_seen.as_ref().filter(|_| h.online == Some(false)).map(|d| format!("last seen {d}"));
        let ssh = if h.tailscale_ssh == Some(true) { "tailscale ssh" } else { "" };
        let ts = if self.ts_hosts.contains(&h.name) { "ts" } else { "" };
        [online, ts, seen.as_deref().unwrap_or(""), ssh, h.source.name()]
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ")
    }

    fn line(&self, r: &Row, w: usize) -> (String, bool, bool) {
        match r {
            Row::Head if self.exits.is_some() => {
                let n = self.tailnet.as_ref().map_or(0, |t| t.exit_options.len());
                (format!("Exit node · {n} device{} can be one", if n == 1 { "" } else { "s" }), false, true)
            }
            Row::Keys if self.exits.is_some() => ("Enter: use it (shown below first) · Esc: back".into(), true, false),
            Row::Tail => (self.tailnet.as_ref().map(tailnet::state_line).unwrap_or_default(), true, false),
            Row::Exit(n) => {
                let current = self.tailnet.as_ref().and_then(|t| t.exit_node.as_ref()) == n.as_ref();
                let name = n.as_deref().unwrap_or("no exit node");
                (format!("  {name}{}", if current { " · in use" } else { "" }), false, false)
            }
            Row::Head => {
                let n = self.list().len();
                let src = if self.tailscale { format!("{} and tailscale", self.config) } else { self.config.clone() };
                (format!("Hosts · {n} host{} · {src}", if n == 1 { "" } else { "s" }), false, true)
            }
            Row::Keys if self.forwarding.is_some() => {
                let spec = self.forwarding.as_ref().map_or("", |(_, s)| s.as_str());
                (format!("forward a port (PORT or LOCAL:HOST:REMOTE): {spec}▏ · Esc: back"), true, false)
            }
            Row::Keys if self.typing => (format!("/{}▏ · Enter: keep · Esc: clear", self.filter), true, false),
            Row::Keys if self.tailnet.is_some() => (
                "Enter: connect · c: connect and run claude · f: forward a port · *: pin · p: ping · u: up/down · x: exit node · s: send · g: get · /: filter · Esc"
                    .into(),
                true,
                false,
            ),
            Row::Keys => {
                ("Enter: connect in a new tab · c: connect and run claude · f: forward a port · *: pin · s: send · g: get · /: filter · Esc".into(), true, false)
            }
            Row::Gap => (String::new(), false, false),
            Row::Text(t) => (format!("  {t}"), true, false),
            Row::Desktop(_) => ("    desktop".into(), true, false),
            Row::Host(i) => {
                let h = &self.list()[*i];
                let nw = (w / 4).clamp(10, 32);
                let aw = (w / 3).min(30);
                let name = fit(&h.name, nw);
                let addr = fit(&h.address, aw);
                (format!("  {name:<nw$}  {addr:<aw$}  {}", self.state(h)), h.online == Some(false), false)
            }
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

    fn command_line(&self) -> String {
        if let Some((host, spec)) = &self.forwarding {
            return match crate::forward::parse(spec) {
                Ok(f) => format!("Enter runs: {} (in a new tab)", crate::forward::line(&f, host)),
                Err(_) if spec.is_empty() => format!("type a port for {host}"),
                Err(e) => e,
            };
        }
        if let Some(c) = self.armed() {
            return format!("Enter runs: {c} (in a new tab)");
        }
        if let Some(h) = self.desktop_of() {
            return format!("Enter opens: the desktop of {} in a tab (view only)", h.name);
        }
        match self.host() {
            Some(h) if h.online == Some(true) && h.ts_ip.is_some() && self.daemon_hosts.contains(&h.name) => {
                format!("Enter opens: a tab of {0}'s haetty (the tailnet first, then ssh {0} haetty bridge)", h.name)
            }
            Some(h) if h.online == Some(true) && h.ts_ip.is_some() => {
                format!("Enter tries: {0}'s haetty on the tailnet first, then ssh {0}", h.name)
            }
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

    pub fn takes_text(&self) -> bool {
        self.typing || self.forwarding.is_some()
    }

    pub fn key(&mut self, key: &str, text: Option<&str>, height: usize) -> Key {
        if let Some((host, spec)) = self.forwarding.as_mut() {
            let k = match key {
                "escape" => {
                    self.forwarding = None;
                    Key::Stay
                }
                "enter" => match crate::forward::parse(spec) {
                    Ok(forward) => {
                        let host = host.clone();
                        self.forwarding = None;
                        Key::Forward { host, forward }
                    }
                    Err(_) => Key::Stay,
                },
                "backspace" => {
                    spec.pop();
                    Key::Stay
                }
                _ => {
                    if let Some(t) = text.filter(|t| t.chars().all(|c| !c.is_control())) {
                        spec.push_str(t);
                    }
                    Key::Stay
                }
            };
            self.fill();
            return k;
        }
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
        if let Some(at) = self.exits {
            let n = self.exit_rows().len();
            let k = match key {
                "escape" | "q" => {
                    self.exits = None;
                    self.selected = self.back;
                    Key::Stay
                }
                "down" | "j" => {
                    self.exits = Some((at + 1).min(n - 1));
                    Key::Stay
                }
                "up" | "k" => {
                    self.exits = Some(at.saturating_sub(1));
                    Key::Stay
                }
                "enter" => match self.pending() {
                    Some(c) => {
                        self.exits = None;
                        self.selected = self.back;
                        Key::Run(c)
                    }
                    None => Key::Stay,
                },
                _ => Key::Stay,
            };
            self.fill();
            return k;
        }
        if let Some(c) = self.armed.take() {
            self.fill();
            return if key == "enter" { Key::Run(c) } else { Key::Stay };
        }
        let k = match key {
            "u" => {
                self.armed = self.tailnet.as_ref().and_then(tailnet::toggle);
                Key::Stay
            }
            "x" if self.tailnet.as_ref().is_some_and(|t| !t.backend.is_empty()) => {
                let at = self.tailnet.as_ref().and_then(|t| {
                    t.exit_node.as_ref().and_then(|e| t.exit_options.iter().position(|o| o == e)).map(|i| i + 1)
                });
                self.back = self.selected;
                self.exits = Some(at.unwrap_or(0));
                Key::Stay
            }
            "p" => match self.host().and_then(|h| h.device.clone()) {
                Some(d) => {
                    self.pings.insert(d.clone(), "ping…".into());
                    Key::Ping(d)
                }
                None => {
                    self.note = Some("p pings a Tailscale device; this host is not one".into());
                    Key::Stay
                }
            },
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
            "f" => match self.host().map(|h| h.name.clone()) {
                Some(name) if crate::forward::host_ok(&name) => {
                    self.forwarding = Some((name, String::new()));
                    Key::Stay
                }
                _ => {
                    self.note = Some("f forwards a port through a host: choose a host row first".into());
                    Key::Stay
                }
            },
            "*" => match self.host() {
                Some(h) => Key::Pin(h.name.clone()),
                None => Key::Stay,
            },
            "s" | "g" => match self.host().map(|h| h.name.clone()) {
                Some(host) if crate::hostrun::host_ok(&host) => Key::Transfer { host, send: key == "s" },
                _ => {
                    self.note = Some("s sends files to a host and g gets them: choose a host row first".into());
                    Key::Stay
                }
            },
            "enter" if self.desktop_of().is_some() => match self.desktop_of() {
                Some(h) => Key::Desktop { host: h.name.clone() },
                None => Key::Stay,
            },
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

    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
        if h == 0 {
            return rows;
        }
        let mut lines = self.lines(w.saturating_sub(4));
        let head = if self.tailnet.is_some() { 3 } else { 2 };
        if let Some(n) = &self.note {
            lines.insert(head, (n.clone(), true, false, false));
        }
        let body_h = h.saturating_sub(1);
        let top: Vec<_> = lines.iter().take(head).cloned().collect();
        let body = lines.iter().skip(head + self.scroll.min(lines.len().saturating_sub(head)));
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
            let fg = if self.armed().is_some() { g.strong } else { g.dim };
            put(&mut rows[h - 1], 2, &fit(&self.command_line(), w.saturating_sub(4)), fg, g.bg, false);
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str, address: &str, source: Source, online: Option<bool>, ts: Option<bool>) -> Host {
        Host {
            name: name.into(),
            source,
            address: address.into(),
            remote_command: false,
            online,
            tailscale_ssh: ts,
            last_seen: None,
            device: ts.map(|_| name.into()),
            ts_ip: None,
        }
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
    fn the_filter_and_the_forward_field_take_text_that_comes_without_a_key() {
        let mut v = view();
        assert!(!v.takes_text());
        v.key("/", Some("/"), 20);
        assert!(v.takes_text());
        v.key("", Some("한글"), 20);
        assert_eq!(v.filter, "한글");
        let mut v = view();
        v.forwarding = Some(("pauli".into(), String::new()));
        assert!(v.takes_text());
        v.key("", Some("한"), 20);
        assert_eq!(v.forwarding, Some(("pauli".into(), "한".into())));
    }

    #[test]
    fn star_pins_or_unpins_the_chosen_host_as_a_device_and_the_keys_line_says_so() {
        let mut v = view();
        assert!(texts(&v)[1].contains("*: pin"), "{:?}", texts(&v)[1]);
        assert_eq!(v.key("*", Some("*"), 20), Key::Pin("pauli".into()));
        v.key("/", Some("/"), 20);
        assert_eq!(v.key("*", Some("*"), 20), Key::Stay, "typing a filter takes the star as text");
        assert_eq!(v.filter, "*");
        let shown = |v: &HostView, w: usize| fit(&v.lines(w - 4)[1].0, w - 4);
        assert!(shown(&view(), 100).contains("*: pin"), "{}", shown(&view(), 100));
        let mut ts = view();
        ts.set_tailnet(Some(crate::tailnet::Tailnet::default()));
        assert!(shown(&ts, 100).contains("u: up/down"), "the tailnet keys line: {}", shown(&ts, 100));
        assert!(shown(&ts, 100).contains("*: pin"), "{}", shown(&ts, 100));
        assert_eq!(
            shown(&ts, 60),
            "Enter: connect · c: connect and run claude · f: forward…",
            "the 60 columns of the reference frames"
        );
    }

    #[test]
    fn f_forwards_a_port_through_the_chosen_host_after_enter() {
        let mut v = view();
        assert!(texts(&v)[1].contains("f: forward a port"), "{:?}", texts(&v)[1]);
        assert_eq!(v.key("f", Some("f"), 20), Key::Stay);
        assert_eq!(v.command_line(), "type a port for pauli");
        for c in ["8", "0", "8", "0"] {
            assert_eq!(v.key(c, Some(c), 20), Key::Stay);
        }
        assert!(texts(&v)[1].contains("forward a port (PORT or LOCAL:HOST:REMOTE): 8080"), "{:?}", texts(&v)[1]);
        let config: String = crate::hosts::config_args().iter().map(|a| format!("{a} ")).collect();
        assert_eq!(v.command_line(), format!("Enter runs: ssh {config}-L 8080:localhost:8080 pauli (in a new tab)"));
        let want = crate::forward::parse("8080").unwrap();
        assert_eq!(v.key("enter", None, 20), Key::Forward { host: "pauli".into(), forward: want });
        assert_eq!(v.command_line(), "Enter runs: ssh pauli", "back to the connection after the run");
        v.key("f", Some("f"), 20);
        v.key("x", Some("x"), 20);
        assert_eq!(v.key("enter", None, 20), Key::Stay, "a bad spec runs nothing");
        assert_eq!(v.key("escape", None, 20), Key::Stay);
        assert_eq!(v.command_line(), "Enter runs: ssh pauli", "Esc leaves the forward");
    }

    #[test]
    fn s_sends_to_and_g_gets_from_the_selected_host() {
        let mut v = view();
        assert!(texts(&v)[1].contains("s: send · g: get"), "{:?}", texts(&v)[1]);
        assert_eq!(v.key("s", Some("s"), 20), Key::Transfer { host: "pauli".into(), send: true });
        v.key("down", None, 20);
        assert_eq!(v.key("g", Some("g"), 20), Key::Transfer { host: "work".into(), send: false });
        v.key("/", Some("/"), 20);
        assert_eq!(v.key("s", Some("s"), 20), Key::Stay, "s is typed while filtering");
        assert_eq!(v.filter, "s");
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

    #[test]
    fn an_online_device_with_an_address_says_the_tailnet_comes_first_and_a_ts_host_shows_ts() {
        let mut v = view();
        let mut hosts = v.list().to_vec();
        hosts[0].ts_ip = Some("100.64.0.2".into());
        v.set_hosts(hosts, true);
        assert_eq!(v.command_line(), "Enter tries: pauli's haetty on the tailnet first, then ssh pauli");
        v.daemon_hosts = vec!["pauli".into()];
        assert_eq!(
            v.command_line(),
            "Enter opens: a tab of pauli's haetty (the tailnet first, then ssh pauli haetty bridge)"
        );
        assert!(!texts(&v)[3].contains(" ts "), "{:?}", texts(&v));
        v.ts_hosts = vec!["pauli".into()];
        v.set_tailnet(None);
        assert!(texts(&v)[3].ends_with("online · ts · tailscale ssh · ssh config, tailscale"), "{:?}", texts(&v));
        v.key("down", None, 20);
        assert_eq!(v.command_line(), "Enter runs: ssh work");
    }

    #[test]
    fn a_host_with_desktop_yes_gets_a_dim_row_under_it_and_enter_opens_its_desktop() {
        let mut v = view();
        let plain = texts(&v);
        assert_eq!(plain.len(), 6, "no desktop line: no extra row: {plain:?}");
        v.desktop_hosts = vec!["pauli".into(), "phone.tail1.ts.net".into()];
        v.set_hosts(v.list().to_vec(), true);
        let t = texts(&v);
        assert_eq!(t.len(), 8, "{t:?}");
        assert!(t[3].starts_with("  pauli") && t[4] == "    desktop", "{t:?}");
        assert!(t[5].starts_with("  work") && t[6].starts_with("  phone") && t[7] == "    desktop", "{t:?}");
        let lines = v.lines(90);
        assert!(lines[4].1 && !lines[4].2, "the desktop row is dim, not strong");
        assert_eq!(v.command_line(), "Enter runs: ssh pauli");
        assert_eq!(v.key("down", None, 20), Key::Stay);
        assert!(v.lines(90)[4].3, "the desktop row can be selected");
        assert_eq!(v.command_line(), "Enter opens: the desktop of pauli in a tab (view only)");
        assert_eq!(v.key("c", Some("c"), 20), Key::Stay, "c connects a host row only");
        assert_eq!(v.key("f", Some("f"), 20), Key::Stay);
        assert_eq!(v.command_line(), "Enter opens: the desktop of pauli in a tab (view only)");
        assert_eq!(v.key("enter", None, 20), Key::Desktop { host: "pauli".into() });
        assert_eq!(v.key("down", None, 20), Key::Stay);
        assert_eq!(v.command_line(), "Enter runs: ssh work");
        v.key("end", None, 20);
        assert_eq!(v.key("enter", None, 20), Key::Desktop { host: "phone.tail1.ts.net".into() });
        v.key("up", None, 20);
        assert!(matches!(v.key("enter", None, 20), Key::Connect { ref host, .. } if host.name == "phone.tail1.ts.net"));
        v.key("/", Some("/"), 20);
        for c in ["p", "a", "u"] {
            v.key(c, Some(c), 20);
        }
        let t = texts(&v);
        assert!(t.iter().any(|l| l == "    desktop") && !t.iter().any(|l| l.starts_with("  work")), "{t:?}");
    }

    #[test]
    fn tailscale_changes_wait_for_enter() {
        let mut v = view();
        assert_eq!(v.key("u", Some("u"), 20), Key::Stay, "no tailnet read: nothing to arm");
        assert_eq!(v.armed(), None);
        v.set_tailnet(Some(Tailnet {
            backend: "Running".into(),
            exit_node: Some("pauli".into()),
            exit_options: vec!["dirac".into(), "pauli".into()],
            in_use: false,
        }));
        assert_eq!(texts(&v)[2], "tailscale: Running · exit node pauli");
        assert_eq!(v.key("u", Some("u"), 20), Key::Stay);
        assert_eq!(v.command_line(), "Enter runs: tailscale down (in a new tab)");
        assert_eq!(v.key("j", Some("j"), 20), Key::Stay, "another key disarms");
        assert_eq!(v.armed(), None);
        v.key("u", Some("u"), 20);
        v.sudo = true;
        let with_sudo = if cfg!(windows) { "tailscale down" } else { "sudo tailscale down" };
        assert_eq!(v.armed().as_deref(), Some(with_sudo), "Windows has no sudo: the line is the same");
        assert_eq!(v.key("enter", None, 20), Key::Run(Change::Down));
        v.sudo = false;
        v.key("x", Some("x"), 20);
        assert_eq!(v.armed().as_deref(), Some("tailscale set --exit-node=pauli"), "the one in use is selected");
        assert!(texts(&v).iter().any(|l| l == "  pauli · in use"), "{:?}", texts(&v));
        v.key("up", None, 20);
        v.key("up", None, 20);
        assert_eq!(v.armed().as_deref(), Some("tailscale set --exit-node="));
        assert_eq!(v.key("escape", None, 20), Key::Stay);
        assert_eq!(v.armed(), None, "Esc leaves the list and runs nothing");
        v.key("x", Some("x"), 20);
        v.key("k", Some("k"), 20);
        assert_eq!(v.key("enter", None, 20), Key::Run(Change::ExitNode(Some("dirac".into()))));
        assert_eq!(v.key("p", Some("p"), 20), Key::Ping("pauli".into()));
        v.pinged("pauli", "ping: direct 3ms".into());
        assert!(
            texts(&v).iter().any(|l| l.starts_with("  pauli") && l.ends_with("ping: direct 3ms")),
            "{:?}",
            texts(&v)
        );
        v.key("down", None, 20);
        assert_eq!(v.key("p", Some("p"), 20), Key::Stay, "a config-only host is no device");
    }
}
