//! The session browser (stage P4, DESIGN.md §2.1): Claude Code's conversations from their transcripts, grouped by
//! project, most recent first. Grey only; nothing in it reaches the program. Bodies are never shown: the name (haetty's,
//! Claude Code's, its generated title or the start of the first prompt) and numbers.

use haetty_cc::convo::{folder_key, Conversation, Mark};
use haetty_core::Cell;

use crate::ui::{blank, fit, put, Greys};

/// A group of rows: the host (none for this machine) and the project's folder key.
type GroupKey = (Option<String>, String);

/// A row as text, dim, strong, selected, and the dim host column's start and width in characters.
pub type Line = (String, bool, bool, bool, Option<(usize, usize)>);

/// Where a conversation is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// In a tab of this window (its index) or of another window (None).
    Open(Option<usize>),
    /// Running in the daemon without a window (its session id).
    Detached(String),
    /// A claude without haetty's integration in a tab of this window (stage PH's line): found by its project.
    Unintegrated(Option<usize>),
    Closed,
}

impl Place {
    pub fn name(&self) -> &'static str {
        match self {
            Place::Open(_) => "open",
            Place::Detached(_) => "detached",
            Place::Unintegrated(_) => "integration off",
            Place::Closed => "closed",
        }
    }
}

/// One conversation as the list shows it.
#[derive(Clone, Debug)]
pub struct Item {
    pub conv: Conversation,
    pub mark: Mark,
    pub place: Place,
    /// The conversation that made this one (a worker's coordinator), when it is in the list.
    pub parent: Option<String>,
    /// Another machine's conversation (stage R4): its host, as `ssh-host.NAME` names it.
    pub host: Option<String>,
    /// When that host's list was received (Unix ms), for a host without an open link: shown as `as of HH:MM`.
    pub as_of: Option<u64>,
}

impl Item {
    /// The dim host column: the host's short name, and `as of HH:MM UTC` for a list that is not refreshed.
    pub fn host_label(&self) -> String {
        let Some(h) = &self.host else { return String::new() };
        let h = crate::hosts::short(h);
        match self.as_of {
            Some(ms) => {
                let s = (ms / 1000) % 86_400;
                format!("{h} as of {:02}:{:02} UTC", s / 3600, s % 3600 / 60)
            }
            None => h.to_string(),
        }
    }

    pub fn name(&self) -> String {
        let n = if self.mark.name.is_empty() { self.conv.name() } else { &self.mark.name };
        if n.is_empty() {
            "(no name)".into()
        } else {
            n.to_string()
        }
    }
}

/// What a key asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    /// Go to the conversation's tab, or continue it in a new tab.
    Open(String),
    /// Continue it as a new conversation (`--resume ID --fork-session`) in a new tab.
    Fork(String),
    Rename(String),
    Pin(String),
    Hide(String),
    /// Its last file change in the diff screen.
    Diff(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Head(String),
    Group(String),
    Conv(usize, usize),
    Agent(String),
    Gap,
}

pub struct SessionView {
    items: Vec<Item>,
    rows: Vec<Row>,
    selected: usize,
    pub scroll: usize,
    pub filter: String,
    pub typing: bool,
    pub show_hidden: bool,
    unfolded: Vec<String>,
    pub note: Option<String>,
    pub now_ms: u64,
    /// The first line's end: how many conversations and how long the read took.
    pub status: String,
}

/// "5m", "3h", "2d" since `ms`.
pub fn ago(now: u64, ms: u64) -> String {
    let s = now.saturating_sub(ms) / 1000;
    match s {
        0..60 => "now".into(),
        60..3600 => format!("{}m", s / 60),
        3600..86_400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86_400),
    }
}

/// 950, 12.3k, 4.5M.
pub fn count(n: u64) -> String {
    let (v, unit) = match n {
        0..1000 => return n.to_string(),
        1000..1_000_000 => (n as f64 / 1e3, "k"),
        1_000_000..1_000_000_000 => (n as f64 / 1e6, "M"),
        _ => (n as f64 / 1e9, "G"),
    };
    if v < 10.0 {
        format!("{v:.1}{unit}")
    } else {
        format!("{v:.0}{unit}")
    }
}

const WIDE: usize = 90;

fn short_model(m: &str) -> &str {
    m.strip_prefix("claude-").unwrap_or(m)
}

/// A folder with the home folder as `~`.
pub fn home_short(p: &str) -> String {
    short_in(p, &homes(std::env::var("HOME").ok(), std::env::var("USERPROFILE").ok(), cfg!(windows)))
}

fn homes(home: Option<String>, profile: Option<String>, windows: bool) -> Vec<String> {
    match (home, profile) {
        (Some(h), Some(p)) if windows => vec![h, p],
        (Some(h), _) => vec![h],
        (None, p) => p.into_iter().collect(),
    }
}

fn short_in(p: &str, homes: &[String]) -> String {
    let key = folder_key(p);
    homes
        .iter()
        .map(|h| folder_key(h))
        .filter(|h| !h.is_empty() && key.starts_with(h.as_str()))
        .find_map(|h| p.get(h.len()..).filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\'])))
        .map_or_else(|| p.to_string(), |rest| format!("~{rest}"))
}

fn words_match(q: &str, text: &str) -> bool {
    let l = text.to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| l.contains(w))
}

/// The agents a conversation started (`<transcript stem>/subagents/agent-*.meta.json`): their kind, newest first.
pub fn agent_lines(c: &Conversation, now: u64) -> Vec<String> {
    let dir = c.path.with_extension("").join("subagents");
    let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
    let mut out: Vec<(u64, String)> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let id = n.strip_prefix("agent-")?.strip_suffix(".jsonl")?.to_string();
            let ms = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
            let kind = std::fs::read_to_string(dir.join(format!("agent-{id}.meta.json")))
                .ok()
                .and_then(|t| haetty_cc::json::Json::parse(&t).ok())
                .and_then(|j| j.get("agentType").and_then(|v| v.str()).map(str::to_string))
                .unwrap_or_else(|| "agent".into());
            Some((ms, format!("{kind} · {} · {}", ago(now, ms), &id[..id.len().min(8)])))
        })
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.0));
    out.into_iter().map(|(_, l)| l).collect()
}

impl SessionView {
    pub fn new(items: Vec<Item>, now_ms: u64, status: String) -> SessionView {
        let mut v = SessionView {
            items: vec![],
            rows: vec![],
            selected: 0,
            scroll: 0,
            filter: String::new(),
            typing: false,
            show_hidden: false,
            unfolded: vec![],
            note: None,
            now_ms,
            status,
        };
        v.set_items(items);
        v
    }

    /// New items (a finished read, a changed mark); the selection stays on its conversation.
    pub fn set_items(&mut self, items: Vec<Item>) {
        let keep = self.current().map(|c| (c.host.clone(), c.conv.id.clone()));
        self.items = items;
        self.fill();
        if let Some((host, id)) = keep {
            let same = |i: &Item| i.conv.id == id && i.host == host;
            if let Some(i) = self.rows.iter().position(|r| matches!(r, Row::Conv(i, _) if same(&self.items[*i]))) {
                self.selected = i;
            }
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    fn visible(&self, it: &Item) -> bool {
        (self.show_hidden || !it.mark.hidden)
            && (self.filter.is_empty()
                || words_match(
                    &self.filter,
                    &format!("{} {} {} {} {}", it.name(), it.conv.project(), it.conv.branch, it.conv.model, it.conv.id),
                ))
    }

    fn fill(&mut self) {
        let mut rows = vec![Row::Head(String::new()), Row::Head(String::new())];
        let shown: Vec<usize> = (0..self.items.len()).filter(|&i| self.visible(&self.items[i])).collect();
        let children = |p: &str| -> Vec<usize> {
            shown.iter().copied().filter(|&i| self.items[i].parent.as_deref() == Some(p)).collect()
        };
        let is_child = |i: usize| {
            self.items[i].parent.as_ref().is_some_and(|p| shown.iter().any(|&j| self.items[j].conv.id == *p))
        };
        let push = |rows: &mut Vec<Row>, i: usize, depth: usize, unfolded: &[String], now: u64| {
            rows.push(Row::Conv(i, depth));
            let it = &self.items[i];
            if it.conv.agents > 0 && unfolded.contains(&it.conv.id) {
                rows.extend(agent_lines(&it.conv, now).into_iter().map(Row::Agent));
            }
        };
        let pinned: Vec<usize> = shown.iter().copied().filter(|&i| self.items[i].mark.pinned && !is_child(i)).collect();
        if !pinned.is_empty() {
            rows.push(Row::Gap);
            rows.push(Row::Group("Pinned".into()));
            for &i in &pinned {
                push(&mut rows, i, 0, &self.unfolded, self.now_ms);
                for c in children(&self.items[i].conv.id) {
                    push(&mut rows, c, 1, &self.unfolded, self.now_ms);
                }
            }
        }
        let mut groups: Vec<(GroupKey, String, Vec<usize>)> = vec![];
        for &i in shown.iter().filter(|&&i| !pinned.contains(&i) && !is_child(i)) {
            let it = &self.items[i];
            let key = (it.host.clone(), it.conv.group_key());
            match groups.iter_mut().find(|(k, _, _)| *k == key) {
                Some((_, _, v)) => v.push(i),
                None => {
                    let on = if it.host.is_some() { format!(" · {}", it.host_label()) } else { String::new() };
                    groups.push((key, format!("{}{on}", home_short(&it.conv.project())), vec![i]))
                }
            }
        }
        for (_, g, members) in groups {
            rows.push(Row::Gap);
            rows.push(Row::Group(g));
            for i in members {
                push(&mut rows, i, 0, &self.unfolded, self.now_ms);
                for c in children(&self.items[i].conv.id) {
                    push(&mut rows, c, 1, &self.unfolded, self.now_ms);
                }
            }
        }
        if shown.is_empty() {
            rows.push(Row::Gap);
            rows.push(Row::Head(if self.items.is_empty() {
                "No Claude Code conversations found.".into()
            } else {
                "Nothing matches.".into()
            }));
        }
        self.rows = rows;
        if !matches!(self.rows.get(self.selected), Some(Row::Conv(..))) {
            let first = self.pickable().next().unwrap_or(0);
            self.selected = first;
        }
    }

    fn pickable(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().enumerate().filter(|(_, r)| matches!(r, Row::Conv(..))).map(|(i, _)| i)
    }

    pub fn current_id(&self) -> Option<String> {
        match self.rows.get(self.selected) {
            Some(Row::Conv(i, _)) => Some(self.items[*i].conv.id.clone()),
            _ => None,
        }
    }

    pub fn current(&self) -> Option<&Item> {
        match self.rows.get(self.selected) {
            Some(Row::Conv(i, _)) => self.items.get(*i),
            _ => None,
        }
    }

    fn head(&self) -> (String, String) {
        let hidden = self.items.iter().filter(|i| i.mark.hidden).count();
        let mut first = format!("Sessions · {} conversations", self.items.len());
        if hidden > 0 {
            first.push_str(&format!(" · {hidden} hidden"));
        }
        if !self.status.is_empty() {
            first.push_str(&format!(" · {}", self.status));
        }
        let second = if self.typing {
            format!("/{}▏ · Enter: keep · Esc: clear", self.filter)
        } else if !self.filter.is_empty() {
            format!("/{} · Enter: open · f: fork · r: rename · p: pin · h: hide · d: last change · Esc", self.filter)
        } else {
            "Enter: open · f: fork · r: rename · p: pin · h: hide · d: last change · →: agents · .: hidden · /: filter · Esc"
                .into()
        };
        (first, second)
    }

    /// One conversation's row text for a width of `w` cells.
    fn host_width(&self) -> usize {
        self.items.iter().map(|i| i.host_label().chars().count()).max().unwrap_or(0).min(28)
    }

    fn conv_line(&self, it: &Item, depth: usize, w: usize) -> (String, Option<(usize, usize)>) {
        let c = &it.conv;
        let wide = w >= WIDE;
        let hw = if wide { self.host_width() } else { 0 };
        let mut right = String::new();
        if hw > 0 {
            right.push_str(&format!("{}  ", fit_pad(&it.host_label(), hw)));
        }
        right.push_str(&format!("{:>4}  {:<15}", ago(self.now_ms, c.last_ms), it.place.name()));
        if wide {
            right.push_str(&format!("  {:<10}", fit(short_model(&c.model), 10)));
        }
        right.push_str(&format!("  {:>6} tok", count(c.tokens)));
        if wide {
            let agents = match c.agents {
                0 => String::new(),
                n => {
                    let fold = if self.unfolded.contains(&c.id) { "▾" } else { "▸" };
                    format!("{fold} {n} agent{}", if n == 1 { "" } else { "s" })
                }
            };
            right.push_str(&format!("  {agents:<10}"));
        } else if c.agents > 0 {
            right.push_str(if self.unfolded.contains(&c.id) { " ▾" } else { " ▸" });
        } else {
            right.push_str("  ");
        }
        let mut left = String::new();
        left.push_str(&"  ".repeat(depth));
        if depth > 0 {
            left.push_str("↳ ");
        }
        if it.mark.pinned {
            left.push_str("* ");
        }
        if it.mark.hidden {
            left.push_str("(hidden) ");
        }
        left.push_str(&it.name());
        if !c.branch.is_empty() && wide {
            left.push_str(&format!("  {}", c.branch));
        }
        let room = w.saturating_sub(right.chars().count() + 2);
        let span = (hw > 0 && it.host.is_some()).then_some((room + 2, hw));
        (format!("{}  {right}", fit_pad(&left, room)), span)
    }

    /// The rows as (text, dim, strong, selected) for a width of `w` cells.
    pub fn lines(&self, w: usize) -> Vec<Line> {
        let (h1, h2) = self.head();
        self.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let sel = i == self.selected;
                match r {
                    Row::Head(t) if i == 0 => (h1.clone(), false, true, false, None),
                    Row::Head(t) if i == 1 && t.is_empty() => (h2.clone(), true, false, false, None),
                    Row::Head(t) => (t.clone(), true, false, false, None),
                    Row::Group(g) => (g.clone(), false, true, false, None),
                    Row::Conv(k, d) => {
                        let it = &self.items[*k];
                        let (t, span) = self.conv_line(it, *d, w);
                        (t, it.mark.hidden, false, sel, span)
                    }
                    Row::Agent(a) => (format!("      {a}"), true, false, false, None),
                    Row::Gap => (String::new(), false, false, false, None),
                }
            })
            .collect()
    }

    fn step(&mut self, d: isize) {
        let p: Vec<usize> = self.pickable().collect();
        if p.is_empty() {
            return;
        }
        let at = p.iter().position(|&i| i == self.selected).unwrap_or(0) as isize;
        self.selected = p[(at + d).clamp(0, p.len() as isize - 1) as usize];
    }

    pub fn key(&mut self, key: &str, shift: bool, text: Option<&str>, height: usize) -> Key {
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
        let id = self.current_id();
        let k = match (key, shift) {
            ("escape", _) if !self.filter.is_empty() => {
                self.filter.clear();
                self.fill();
                Key::Stay
            }
            ("escape", _) | ("q", false) => Key::Close,
            ("j", false) | ("down", _) => {
                self.step(1);
                Key::Stay
            }
            ("k", false) | ("up", _) => {
                self.step(-1);
                Key::Stay
            }
            ("pagedown", _) => {
                self.step(height.saturating_sub(2).max(1) as isize);
                Key::Stay
            }
            ("pageup", _) => {
                self.step(-(height.saturating_sub(2).max(1) as isize));
                Key::Stay
            }
            ("home", _) => {
                let first = self.pickable().next().unwrap_or(0);
                self.selected = first;
                Key::Stay
            }
            ("end", _) => {
                let last = self.pickable().last().unwrap_or(0);
                self.selected = last;
                Key::Stay
            }
            ("/", _) => {
                self.typing = true;
                Key::Stay
            }
            (".", _) => {
                self.show_hidden = !self.show_hidden;
                self.fill();
                Key::Stay
            }
            ("right", _) | ("l", false) | ("space", _) => {
                if let Some(id) = id.filter(|_| self.current().is_some_and(|c| c.conv.agents > 0)) {
                    if !self.unfolded.contains(&id) {
                        self.unfolded.push(id);
                    } else if key == "space" {
                        self.unfolded.retain(|u| *u != id);
                    }
                    self.fill();
                }
                Key::Stay
            }
            ("left", _) => {
                if let Some(id) = id {
                    self.unfolded.retain(|u| *u != id);
                    self.fill();
                }
                Key::Stay
            }
            ("enter", _) => id.map_or(Key::Stay, Key::Open),
            ("f", false) => id.map_or(Key::Stay, Key::Fork),
            ("r", false) => id.map_or(Key::Stay, Key::Rename),
            ("p", false) => id.map_or(Key::Stay, Key::Pin),
            ("h", false) => id.map_or(Key::Stay, Key::Hide),
            ("d", false) => id.map_or(Key::Stay, Key::Diff),
            _ => Key::Stay,
        };
        self.follow(height);
        k
    }

    fn follow(&mut self, height: usize) {
        let height = height.max(1);
        if self.selected < self.scroll {
            self.scroll = self.selected.saturating_sub(1);
        } else if self.selected >= self.scroll + height {
            self.scroll = self.selected + 1 - height;
        }
        self.scroll = self.scroll.min(self.rows.len().saturating_sub(height));
    }

    /// The view's rows over an area of `w` × `h`.
    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
        let mut lines = self.lines(w.saturating_sub(4));
        if let Some(n) = &self.note {
            lines.insert(1, (n.clone(), true, false, false, None));
        }
        let top: Vec<_> = lines.iter().take(2).cloned().collect();
        let body = lines.iter().skip(2 + self.scroll);
        for (row, (t, dim, strong, sel, span)) in rows.iter_mut().zip(top.iter().chain(body)) {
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
            if let Some((at, n)) = span {
                let host: String = t.chars().skip(*at).take(*n).collect();
                if 2 + at < w.saturating_sub(2) {
                    put(row, 2 + at, &fit(&host, w.saturating_sub(4 + at)), g.dim, g.bg, false);
                }
            }
        }
        rows
    }
}

fn fit_pad(s: &str, w: usize) -> String {
    let t = fit(s, w);
    let n = t.chars().count();
    format!("{t}{}", " ".repeat(w.saturating_sub(n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_796_169_600_000;

    fn item(id: &str, cwd: &str, name: &str, ago_ms: u64, place: Place) -> Item {
        Item {
            conv: Conversation {
                id: id.into(),
                cwd: cwd.into(),
                branch: "main".into(),
                ai_title: name.into(),
                last_ms: NOW - ago_ms,
                model: "claude-opus-5-5".into(),
                tokens: 12_345,
                ..Conversation::default()
            },
            mark: Mark::default(),
            place,
            parent: None,
            host: None,
            as_of: None,
        }
    }

    fn texts(v: &SessionView) -> Vec<String> {
        v.lines(100).into_iter().map(|l| l.0.trim_end().to_string()).collect()
    }

    fn view() -> SessionView {
        let mut worker = item("c3", "/w/b/wt", "worker job", 30_000, Place::Detached("s9".into()));
        worker.parent = Some("c2".into());
        let items = vec![
            item("c1", "/w/a", "older in a", 7_200_000, Place::Closed),
            item("c2", "/w/b", "newest in b", 60_000, Place::Open(Some(0))),
            item("c4", "/w/a", "newer in a", 120_000, Place::Unintegrated(Some(1))),
            worker,
        ];
        let mut items = items;
        items.sort_by_key(|a| std::cmp::Reverse(a.conv.last_ms));
        SessionView::new(items, NOW, String::new())
    }

    #[test]
    fn grouped_by_project_newest_first_with_workers_under_their_parent() {
        let v = view();
        let t = texts(&v);
        assert!(t[0].starts_with("Sessions · 4 conversations"), "{t:?}");
        let pos = |s: &str| t.iter().position(|l| l.contains(s)).unwrap_or_else(|| panic!("{s} in {t:?}"));
        assert!(pos("/w/b") < pos("newest in b") && pos("newest in b") < pos("↳ worker job"));
        assert!(pos("newest in b") < pos("/w/a") && pos("newer in a") < pos("older in a"));
        assert!(t[pos("newer in a")].contains("integration off"));
        let row = &t[pos("newest in b")];
        assert!(row.contains("  1m  open") && row.contains("opus-5-5") && row.contains("12k tok"), "{row}");
        assert!(t[pos("worker job")].contains("detached"));
        assert_eq!(v.current_id().as_deref(), Some("c2"));
    }

    fn groups(v: &SessionView) -> Vec<&str> {
        v.rows
            .iter()
            .filter_map(|r| match r {
                Row::Group(g) => Some(g.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn one_group_for_a_windows_folder_in_any_spelling() {
        let spellings = [r"C:\w\p", r"c:\w\p", "C:/w/p", r"C:\w\p\", r"C:\W\P", r"C:\w\q", "/w/p", "/W/p", "/w/p/"];
        let items: Vec<Item> = spellings
            .iter()
            .enumerate()
            .map(|(i, cwd)| {
                item(&format!("c{i}"), cwd, &format!("conversation {i}"), 60_000 * (i as u64 + 1), Place::Closed)
            })
            .collect();
        let v = SessionView::new(items, NOW, String::new());
        assert_eq!(
            groups(&v),
            [r"C:\w\p", r"C:\w\q", "/w/p", "/W/p", "/w/p/"],
            "a drive path in one group; others as they are"
        );
        let t = texts(&v);
        let at = |s: &str| t.iter().position(|l| l.contains(s)).unwrap_or_else(|| panic!("{s} in {t:?}"));
        assert!((0..5).all(|i| at(&format!("conversation {i}")) < at(r"C:\w\q")), "{t:?}");
        assert!(at(r"C:\w\q") < at("conversation 5") && at("conversation 5") < at("/w/p"));
    }

    #[test]
    fn linux_takes_userprofile_only_without_home() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(homes(s("/home/u"), s("/mnt/c/Users/u"), false), ["/home/u"]);
        assert_eq!(homes(None, s("/mnt/c/Users/u"), false), ["/mnt/c/Users/u"]);
        assert_eq!(homes(s("/c/Users/u"), s(r"C:\Users\u"), true), ["/c/Users/u", r"C:\Users\u"]);
        assert_eq!(homes(None, None, true), Vec::<String>::new());
        let p = "/mnt/c/Users/u/p";
        assert_eq!(short_in(p, &homes(s("/home/u"), s("/mnt/c/Users/u"), false)), p, "not the Linux home");
    }

    #[test]
    fn the_home_folder_is_short_in_any_windows_spelling() {
        let short = |p: &str, homes: &[&str]| short_in(p, &homes.iter().map(|h| h.to_string()).collect::<Vec<_>>());
        assert_eq!(short("/home/u/p", &["/home/u"]), "~/p");
        assert_eq!(short("/home/u", &["/home/u"]), "~");
        assert_eq!(short("/home/u2/p", &["/home/u"]), "/home/u2/p");
        assert_eq!(short("/home/U/p", &["/home/u"]), "/home/U/p");
        assert_eq!(short("/w/p", &[]), "/w/p");
        assert_eq!(short("/w/p", &[""]), "/w/p");
        assert_eq!(short(r"C:\Users\me\p", &[r"C:\Users\me"]), r"~\p");
        assert_eq!(short(r"C:\Users\meow\p", &[r"C:\Users\me"]), r"C:\Users\meow\p");
        assert_eq!(short(r"c:\users\me\p", &[r"C:\Users\me"]), r"~\p");
        assert_eq!(short("C:/Users/me/p", &[r"C:\Users\me"]), "~/p");
        assert_eq!(short(r"C:\Users\me\p", &[r"C:\Users\me\"]), r"~\p");
        assert_eq!(short(r"C:\Users\me", &["C:/Users/me/"]), "~");
        assert_eq!(short(r"C:\Users\me\p", &["/c/Users/me", r"C:\Users\me"]), r"~\p", "HOME in another form");
    }

    #[test]
    fn keys_filter_mark_and_act() {
        let mut v = view();
        assert_eq!(v.key("down", false, None, 20), Key::Stay);
        assert_eq!(v.current_id().as_deref(), Some("c3"));
        assert_eq!(v.key("enter", false, None, 20), Key::Open("c3".into()));
        assert_eq!(v.key("f", false, None, 20), Key::Fork("c3".into()));
        assert_eq!(v.key("r", false, None, 20), Key::Rename("c3".into()));
        assert_eq!(v.key("p", false, None, 20), Key::Pin("c3".into()));
        assert_eq!(v.key("h", false, None, 20), Key::Hide("c3".into()));
        assert_eq!(v.key("d", false, None, 20), Key::Diff("c3".into()));
        v.key("/", false, Some("/"), 20);
        for c in ["o", "l", "d"] {
            assert_eq!(v.key(c, false, Some(c), 20), Key::Stay, "letters go to the filter while typing");
        }
        assert_eq!(v.current_id().as_deref(), Some("c1"));
        assert!(texts(&v).iter().all(|l| !l.contains("newest in b")));
        v.key("enter", false, None, 20);
        assert!(!v.typing && v.filter == "old");
        assert_eq!(v.key("escape", false, None, 20), Key::Stay, "Esc clears the filter first");
        assert_eq!(v.key("escape", false, None, 20), Key::Close);
    }

    #[test]
    fn hidden_pinned_and_named() {
        let mut items = view().items().to_vec();
        let at = |id: &str| items.iter().position(|i| i.conv.id == id).unwrap();
        let (c1, c3) = (at("c1"), at("c3"));
        items[c1].mark = Mark { name: "my name".into(), pinned: true, hidden: false };
        items[c3].mark.hidden = true;
        let mut v = SessionView::new(items, NOW, String::new());
        let t = texts(&v);
        assert_eq!(t.iter().position(|l| l == "Pinned"), Some(3), "{t:?}");
        assert!(t[4].contains("* my name"));
        assert!(t[0].contains("1 hidden") && t.iter().all(|l| !l.contains("worker job")));
        v.key(".", false, Some("."), 20);
        assert!(texts(&v).iter().any(|l| l.contains("(hidden) worker job")));
        assert_eq!(count(950), "950");
        assert_eq!(count(4_500_000), "4.5M");
        assert_eq!(ago(NOW, NOW - 3 * 86_400_000), "3d");
    }

    #[test]
    fn another_machine_s_rows_carry_their_host_and_a_list_not_refreshed_its_time() {
        let mut p = item("p1", "/w/runs", "Equilibrate", 60_000, Place::Closed);
        p.host = Some("kim@pauli".into());
        let mut d = item("d1", "/w/runs", "Fit", 60_000, Place::Closed);
        d.host = Some("dirac".into());
        d.as_of = Some(NOW - 3 * 3_600_000 + 5 * 60_000);
        let same_id = Item { host: None, ..item("p1", "/w/runs", "Equilibrate here", 60_000, Place::Closed) };
        let mut v = SessionView::new(vec![same_id, p, d], NOW, String::new());
        assert_eq!(v.items()[1].host_label(), "pauli");
        assert_eq!(v.items()[2].host_label(), "dirac as of 21:05 UTC");
        let t = texts(&v);
        assert!(t.contains(&"/w/runs".to_string()), "{t:?}");
        assert!(t.contains(&"/w/runs · pauli".to_string()), "{t:?}");
        assert!(t.contains(&"/w/runs · dirac as of 21:05 UTC".to_string()), "{t:?}");
        let lines = v.lines(100);
        let (row, span) = lines.iter().find(|l| l.0.contains("Fit")).map(|l| (l.0.clone(), l.4)).unwrap();
        let (at, n) = span.unwrap();
        assert_eq!(row.chars().skip(at).take(n).collect::<String>().trim_end(), "dirac as of 21:05 UTC");
        assert!(v.lines(60).iter().all(|l| l.4.is_none()));
        v.key("down", false, None, 20);
        assert_eq!(v.current().and_then(|c| c.host.clone()).as_deref(), Some("kim@pauli"));
        let items = v.items().to_vec();
        v.set_items(items.into_iter().rev().collect());
        assert_eq!(v.current().and_then(|c| c.host.clone()).as_deref(), Some("kim@pauli"));
    }
}
