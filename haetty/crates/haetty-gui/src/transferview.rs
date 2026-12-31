use std::time::{Duration, Instant};

use haetty_core::Cell;

use crate::transfer::{self, Dir, Meter, Tool};
use crate::ui::{blank, fit, put, width, Greys};

pub const SHOWN_AFTER: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Checking,
    Asking,
    Creating,
    Waiting,
    Running,
    Done,
    Failed(String),
    Cancelled(Option<String>),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub id: u64,
    pub dir: Dir,
    pub host: String,
    pub from: String,
    pub to: String,
    pub tool: Option<Tool>,
    pub state: State,
    pub total: Option<u64>,
    pub meter: Meter,
    pub started: Option<Instant>,
    pub ended: Option<Instant>,
    pub retry: bool,
}

impl Row {
    pub fn new(id: u64, dir: Dir, host: &str, from: &str, to: &str) -> Row {
        Row {
            id,
            dir,
            host: host.to_string(),
            from: from.to_string(),
            to: to.to_string(),
            tool: None,
            state: State::Checking,
            total: None,
            meter: Meter::default(),
            started: None,
            ended: None,
            retry: false,
        }
    }

    pub fn can_retry(&self) -> bool {
        self.retry && matches!(self.state, State::Failed(_))
    }

    pub fn active(&self) -> bool {
        matches!(self.state, State::Checking | State::Asking | State::Creating | State::Waiting | State::Running)
    }

    pub fn pct(&self) -> Option<u8> {
        match (self.tool, self.total) {
            (Some(Tool::Scp), Some(t)) if t > 0 => Some((self.meter.done.min(t) * 100 / t) as u8),
            _ => self.meter.pct,
        }
    }

    fn route(&self) -> String {
        match self.dir {
            Dir::Send => format!("{} → {}:{}", self.from, self.host, self.to),
            Dir::Get => format!("{}:{} → {}", self.host, self.from, self.to),
        }
    }

    fn glyph(&self) -> &'static str {
        match self.state {
            State::Done => "✓",
            State::Failed(_) => "✗",
            State::Cancelled(_) => "–",
            _ => self.dir.arrow(),
        }
    }

    fn secs(&self, now: Instant) -> u64 {
        let end = self.ended.unwrap_or(now);
        self.started.map_or(0, |s| end.saturating_duration_since(s).as_secs())
    }

    pub fn right(&self, now: Instant) -> String {
        match &self.state {
            State::Checking => "checking…".into(),
            State::Asking => "asks above".into(),
            State::Creating => "creating the folder…".into(),
            State::Waiting => "waiting".into(),
            State::Running => {
                let mut parts = vec![];
                if let Some(p) = self.pct() {
                    parts.push(format!("{p}%"));
                }
                if self.meter.done > 0 || self.total.is_some() {
                    parts.push(match self.total {
                        Some(t) => format!("{} of {}", transfer::size(self.meter.done), transfer::size(t)),
                        None => transfer::size(self.meter.done),
                    });
                }
                if let Some(r) = self.meter.rate {
                    parts.push(format!("{}/s", transfer::size(r)));
                }
                parts.push(transfer::elapsed(self.secs(now)));
                parts.join("  ")
            }
            State::Done => {
                let n = self.total.unwrap_or(self.meter.done).max(self.meter.done);
                format!("{} {} in {}", self.dir.done(), transfer::size(n), transfer::elapsed(self.secs(now)))
            }
            State::Failed(why) if self.retry => format!("failed: {why} · t: try in a tab"),
            State::Failed(why) => format!("failed: {why}"),
            State::Cancelled(Some(part)) => format!("cancelled · a part of {part} may be left in {}", self.place()),
            State::Cancelled(None) => "cancelled".into(),
        }
    }

    fn place(&self) -> String {
        match self.dir {
            Dir::Send => format!("{}:{}", self.host, self.to),
            Dir::Get => self.to.clone(),
        }
    }

    pub fn line(&self, w: usize, now: Instant) -> String {
        let right = self.right(now);
        let lw = (w / 2).max(16).min(w.saturating_sub(width(&right) + 4).max(8));
        let left = fit(&format!("{} {}", self.glyph(), self.route()), lw);
        let pad = lw.saturating_sub(width(&left));
        fit(&format!("{left}{}  {right}", " ".repeat(pad)), w)
    }

    pub fn word(&self, now: Instant) -> Option<String> {
        let a = self.dir.arrow();
        match &self.state {
            State::Running => Some(match self.pct() {
                Some(p) => format!("{a} {p}%"),
                None => format!("{a} {}", transfer::elapsed(self.secs(now))),
            }),
            State::Checking | State::Asking | State::Creating | State::Waiting => Some(format!("{a} waiting")),
            _ if self.ended.is_some_and(|e| now.saturating_duration_since(e) < SHOWN_AFTER) => Some(match self.state {
                State::Done => self.dir.done().to_string(),
                State::Failed(_) => format!("{} failed", self.dir.verb()),
                _ => "cancelled".into(),
            }),
            _ => None,
        }
    }
}

pub fn word_for(rows: &[Row], host: &str, now: Instant) -> Option<String> {
    let same = |r: &&Row| crate::hosts::short(&r.host).eq_ignore_ascii_case(crate::hosts::short(host));
    let mine: Vec<&Row> = rows.iter().filter(same).collect();
    mine.iter()
        .rev()
        .find(|r| r.state == State::Running)
        .or_else(|| mine.iter().rev().find(|r| r.active()))
        .or_else(|| mine.iter().rev().find(|r| r.word(now).is_some()))
        .and_then(|r| r.word(now))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    From,
    To,
    List,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    Start,
    Answer(bool),
    Back,
    Cancel(u64),
    Try(u64),
    Host(String),
}

pub fn latin(text: &str) -> &str {
    match text {
        "ㅛ" => "y",
        "ㅜ" => "n",
        "ㅌ" => "x",
        "ㅅ" => "t",
        _ => text,
    }
}

pub struct TransferView {
    pub dir: Dir,
    pub host: Option<String>,
    pub hosts: Vec<String>,
    pub form: bool,
    picking: usize,
    pick_scroll: usize,
    pub from: String,
    pub to: String,
    pub field: Field,
    pub recent_local: Vec<String>,
    pub recent_remote: Vec<String>,
    recall: Option<usize>,
    pub tool: String,
    pub question: Option<(String, &'static str)>,
    pub note: Option<String>,
    rows: Vec<Row>,
    selected: usize,
    scroll: usize,
}

const HEAD: usize = 6;

impl TransferView {
    pub fn new(dir: Dir, host: Option<String>, hosts: Vec<String>) -> TransferView {
        TransferView {
            dir,
            host,
            hosts,
            form: true,
            picking: 0,
            pick_scroll: 0,
            from: String::new(),
            to: String::new(),
            field: Field::From,
            recent_local: vec![],
            recent_remote: vec![],
            recall: None,
            tool: String::new(),
            question: None,
            note: None,
            rows: vec![],
            selected: 0,
            scroll: 0,
        }
    }

    pub fn list_only(rows: Vec<Row>) -> TransferView {
        let mut v = TransferView::new(Dir::Send, None, vec![]);
        v.form = false;
        v.field = Field::List;
        v.set_rows(rows);
        v
    }

    pub fn set_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
    }

    pub fn picking(&self) -> bool {
        self.host.is_none() && self.field != Field::List
    }

    pub fn typing(&self) -> bool {
        !self.picking() && self.question.is_none() && matches!(self.field, Field::From | Field::To)
    }

    fn remote_field(&self) -> Field {
        match self.dir {
            Dir::Send => Field::To,
            Dir::Get => Field::From,
        }
    }

    fn recents(&self) -> &[String] {
        if self.field == self.remote_field() {
            &self.recent_remote
        } else {
            &self.recent_local
        }
    }

    fn text_mut(&mut self) -> Option<&mut String> {
        match self.field {
            Field::From => Some(&mut self.from),
            Field::To => Some(&mut self.to),
            Field::List => None,
        }
    }

    pub fn type_text(&mut self, t: &str) -> bool {
        if !self.typing() {
            return false;
        }
        let clean: String = t
            .chars()
            .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control())
            .collect();
        self.recall = None;
        if let Some(f) = self.text_mut() {
            f.push_str(&clean);
        }
        true
    }

    fn recall_step(&mut self, d: isize) {
        let n = self.recents().len();
        if n == 0 {
            return;
        }
        let at = match self.recall {
            None if d > 0 => 0,
            None => n - 1,
            Some(i) => (i as isize + d).rem_euclid(n as isize) as usize,
        };
        let pick = self.recents()[at].clone();
        self.recall = Some(at);
        if let Some(f) = self.text_mut() {
            *f = pick;
        }
    }

    fn next_field(&mut self) {
        self.recall = None;
        self.field = match self.field {
            Field::From => Field::To,
            Field::To if !self.rows.is_empty() => Field::List,
            Field::To | Field::List if self.host.is_some() || self.form => Field::From,
            _ => Field::List,
        };
    }

    pub fn key(&mut self, key: &str, text: Option<&str>, height: usize) -> Key {
        let text = text.map(latin);
        if self.question.is_some() {
            return match (key, text) {
                (_, Some("y" | "Y")) => Key::Answer(true),
                (_, Some("n" | "N")) => Key::Answer(false),
                ("escape", _) => Key::Back,
                _ => Key::Stay,
            };
        }
        if self.picking() {
            return match key {
                "escape" => Key::Close,
                "down" => {
                    self.picking = (self.picking + 1).min(self.hosts.len().saturating_sub(1));
                    self.pick_follow(height);
                    Key::Stay
                }
                "up" => {
                    self.picking = self.picking.saturating_sub(1);
                    self.pick_follow(height);
                    Key::Stay
                }
                "tab" if !self.rows.is_empty() => {
                    self.field = Field::List;
                    Key::Stay
                }
                "enter" => match self.hosts.get(self.picking) {
                    Some(h) => Key::Host(h.clone()),
                    None => Key::Stay,
                },
                _ => Key::Stay,
            };
        }
        match (key, self.field) {
            ("escape", _) => Key::Close,
            ("tab", _) => {
                self.next_field();
                Key::Stay
            }
            ("enter", Field::From | Field::To) => Key::Start,
            ("backspace", Field::From | Field::To) => {
                self.recall = None;
                if let Some(f) = self.text_mut() {
                    f.pop();
                }
                Key::Stay
            }
            ("up" | "down", Field::From | Field::To) => {
                let empty = self.text_mut().is_some_and(|f| f.is_empty());
                if empty || self.recall.is_some() {
                    self.recall_step(if key == "up" { -1 } else { 1 });
                }
                Key::Stay
            }
            (_, Field::From | Field::To) => {
                if let Some(t) = text.filter(|t| t.chars().all(|c| !c.is_control())) {
                    self.type_text(t);
                }
                Key::Stay
            }
            ("down", Field::List) => {
                self.selected = (self.selected + 1).min(self.rows.len().saturating_sub(1));
                self.follow(height);
                Key::Stay
            }
            ("up", Field::List) => {
                self.selected = self.selected.saturating_sub(1);
                self.follow(height);
                Key::Stay
            }
            (_, Field::List) => match (text, self.rows.get(self.selected)) {
                (Some("x"), Some(r)) if r.active() => Key::Cancel(r.id),
                (Some("t"), Some(r)) if r.can_retry() => Key::Try(r.id),
                _ => Key::Stay,
            },
        }
    }

    fn pick_follow(&mut self, height: usize) {
        let room = height.saturating_sub(3).max(1);
        if self.picking < self.pick_scroll {
            self.pick_scroll = self.picking;
        } else if self.picking >= self.pick_scroll + room {
            self.pick_scroll = self.picking + 1 - room;
        }
    }

    fn follow(&mut self, height: usize) {
        let room = height.saturating_sub(HEAD + 1).max(1);
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + room {
            self.scroll = self.selected + 1 - room;
        }
    }

    fn head(&self) -> (String, String) {
        let verb = if self.dir == Dir::Send { "Send to" } else { "Get from" };
        match &self.host {
            Some(h) => {
                let tool = if self.tool.is_empty() { String::new() } else { format!(" · {}", self.tool) };
                (format!("{verb} {h}{tool}"), "Tab: next field · Enter: start · Esc".into())
            }
            None if self.picking() => (format!("{verb} a device"), "↑/↓ · Enter: choose · Esc".into()),
            None => ("Transfers".into(), "↑/↓ · x: cancel · t: try in a tab · Esc".into()),
        }
    }

    fn field_text(&self, f: Field) -> String {
        let t = if f == Field::From { &self.from } else { &self.to };
        let prefix = match (&self.host, f == self.remote_field()) {
            (Some(h), true) => format!("{h}:"),
            _ => String::new(),
        };
        let cursor = if self.field == f && self.typing() { "▏" } else { "" };
        format!("{prefix}{t}{cursor}")
    }

    fn command_line(&self) -> String {
        if let Some((_, keys)) = &self.question {
            return keys.to_string();
        }
        if self.picking() {
            return "the devices of the SSH config and of the open tabs".into();
        }
        match self.field {
            Field::List => match self.rows.get(self.selected) {
                Some(r) if r.active() => "x: cancel this one".into(),
                Some(r) if r.can_retry() => "t: try it in a tab, where ssh can ask".into(),
                _ if self.form => "Tab: back to the form".into(),
                _ => String::new(),
            },
            _ if self.recents().is_empty() => {
                "type a path · several: separated by spaces, \"quoted\" when one has a space".into()
            }
            _ => "↑/↓: the recent folders while the field is empty".into(),
        }
    }

    pub fn lines(&self, w: usize, now: Instant) -> Vec<(String, u8)> {
        let mut out = vec![];
        let (left, keys) = self.head();
        let gap = w.saturating_sub(width(&left) + width(&keys));
        let head = if gap >= 2 { format!("{left}{}{keys}", " ".repeat(gap)) } else { left };
        out.push((head, 2));
        match (&self.question, &self.note) {
            (Some((q, keys)), _) => {
                let both = format!("{q} · {keys}");
                out.push((if width(&both) <= w { both } else { q.clone() }, 2));
            }
            (None, Some(n)) => out.push((n.clone(), 1)),
            _ => out.push((String::new(), 0)),
        }
        if self.picking() {
            if self.hosts.is_empty() {
                out.push(("  no device: none in the SSH config and no SSH tab open".into(), 1));
            }
            for (i, h) in self.hosts.iter().enumerate().skip(self.pick_scroll) {
                out.push((
                    format!("{} {h}", if i == self.picking { "›" } else { " " }),
                    u8::from(i == self.picking) * 2,
                ));
            }
            return out;
        }
        if self.host.is_some() {
            out.push((format!("from   {}", self.field_text(Field::From)), u8::from(self.field == Field::From) * 2));
            out.push((format!("to     {}", self.field_text(Field::To)), u8::from(self.field == Field::To) * 2));
            let rec = self.recents().join("  ");
            out.push((if rec.is_empty() { String::new() } else { format!("recent {rec}") }, 1));
            out.push(("─".repeat(w), 1));
        }
        for (i, r) in self.rows.iter().enumerate().skip(self.scroll) {
            let sel = self.field == Field::List && i == self.selected;
            let mark = if sel { "› " } else { "  " };
            let dim = matches!(r.state, State::Done | State::Cancelled(_));
            out.push((format!("{mark}{}", r.line(w.saturating_sub(2), now)), if sel { 2 } else { u8::from(dim) }));
        }
        out
    }

    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        self.draw_at(w, h, g, Instant::now())
    }

    pub fn draw_at(&self, w: usize, h: usize, g: Greys, now: Instant) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
        if h == 0 {
            return rows;
        }
        let inner = w.saturating_sub(4);
        let body_h = if h >= 3 { h - 1 } else { h };
        for (row, (t, level)) in rows.iter_mut().take(body_h).zip(self.lines(inner, now)) {
            let fg = match level {
                0 => g.normal,
                1 => g.dim,
                _ => g.strong,
            };
            put(row, 2, &fit(&t, inner), fg, g.bg, false);
        }
        if h >= 3 {
            put(&mut rows[h - 1], 2, &fit(&self.command_line(), inner), g.dim, g.bg, false);
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn greys() -> Greys {
        let t = haetty_core::theme::Theme::default();
        Greys::new(t.foreground, t.background, &t.palette)
    }

    fn view() -> TransferView {
        let mut v = TransferView::new(Dir::Send, Some("pauli".into()), vec![]);
        v.tool = "rsync".into();
        v.recent_remote = vec!["~/runs/".into(), "~/inbox/".into(), "/scratch/kim/".into()];
        v.recent_local = vec!["~/data/".into()];
        v
    }

    fn running(id: u64) -> Row {
        running_at(id, Instant::now())
    }

    fn running_at(id: u64, t0: Instant) -> Row {
        let mut r = Row::new(id, Dir::Send, "pauli", "~/data/run-12", "~/runs/");
        r.tool = Some(Tool::Rsync);
        r.state = State::Running;
        r.total = Some(266 << 20);
        r.meter = Meter { done: 120 << 20, pct: Some(45), rate: Some(21 << 20), file: None };
        r.started = Some(t0 - Duration::from_secs(7));
        r
    }

    fn texts(v: &TransferView, now: Instant) -> Vec<String> {
        v.lines(100, now).into_iter().map(|(t, _)| t.trim_end().to_string()).collect()
    }

    #[test]
    fn the_form_has_a_head_two_fields_the_recent_line_and_the_list() {
        let mut v = view();
        for c in "~/notes.md".chars() {
            let s = c.to_string();
            assert_eq!(v.key(&s, Some(&s), 20), Key::Stay);
        }
        assert_eq!(v.key("tab", None, 20), Key::Stay);
        assert_eq!(v.field, Field::To);
        let now = Instant::now() + Duration::from_secs(1);
        let mut done = Row::new(2, Dir::Send, "dirac", "~/a.txt", "~/");
        done.state = State::Done;
        done.meter.done = 12 * 1024;
        done.started = Some(now - Duration::from_secs(2));
        done.ended = Some(now);
        let mut bad = Row::new(3, Dir::Get, "kdh02", "C:/Users/kim/b.bin", "~/in/");
        bad.state = State::Failed("Permission denied (publickey)".into());
        bad.retry = true;
        v.set_rows(vec![running_at(1, now), done, bad]);
        let t = texts(&v, now);
        assert!(
            t[0].starts_with("Send to pauli · rsync") && t[0].ends_with("Tab: next field · Enter: start · Esc"),
            "{t:?}"
        );
        assert_eq!(t[1], "");
        assert_eq!(t[2], "from   ~/notes.md");
        assert_eq!(t[3], "to     pauli:▏");
        assert_eq!(t[4], "recent ~/runs/  ~/inbox/  /scratch/kim/");
        assert!(t[5].starts_with('─'));
        assert!(
            t[6].starts_with("  ↑ ~/data/run-12 → pauli:~/runs/")
                && t[6].ends_with("45%  120 MB of 266 MB  21 MB/s  0:07"),
            "{t:?}"
        );
        assert!(t[7].starts_with("  ✓ ~/a.txt → dirac:~/") && t[7].ends_with("sent 12 KB in 0:02"), "{t:?}");
        assert!(
            t[8].starts_with("  ✗ kdh02:C:/Users/kim/b.bin → ~/in/")
                && t[8].ends_with("failed: Permission denied (publickey) · t: try in a tab"),
            "{t:?}"
        );
        assert_eq!(v.key("down", None, 20), Key::Stay);
        assert_eq!(v.to, "~/runs/", "↓ in an empty field takes the newest recent folder");
        v.key("down", None, 20);
        assert_eq!(v.to, "~/inbox/");
        v.key("up", None, 20);
        assert_eq!(v.to, "~/runs/");
        v.key("r", Some("r"), 20);
        v.key("backspace", None, 20);
        v.key("backspace", None, 20);
        assert_eq!(v.to, "~/runs");
        v.key("down", None, 20);
        assert_eq!(v.to, "~/runs", "a typed field keeps its text");
        assert_eq!(v.key("enter", None, 20), Key::Start);
        let rows = v.draw_at(100, 20, greys(), now);
        assert_eq!(rows.len(), 20);
        let last: String =
            rows[19].iter().map(|c| if c.text.is_empty() { " ".into() } else { c.text.clone() }).collect();
        assert!(last.contains("type a path") || last.contains("recent folders"), "{last}");
    }

    #[test]
    fn a_question_too_wide_for_its_keys_leaves_them_to_the_bottom_line() {
        let mut v = TransferView::new(Dir::Send, Some("pauli".into()), vec!["pauli".into()]);
        let next = crate::transfer::Next::Replace { have: vec!["run-12/".into(), "in.lmp".into()], of: 3 };
        v.question = crate::transfer::question(&next, "pauli:~/runs", crate::transfer::Count::Files(14));
        let now = Instant::now();
        let (q, keys) = v.question.clone().unwrap();
        assert_eq!(v.lines(200, now)[1].0, format!("{q} · {keys}"));
        let narrow = v.lines(80, now);
        assert_eq!(narrow[1].0, q, "the count stays in view instead of the repeated keys");
        assert!(narrow[1].0.contains("y replaces 14 files"));
        assert_eq!(v.command_line(), keys);
    }

    #[test]
    fn questions_take_y_n_and_esc_only() {
        let mut v = view();
        v.question = Some(
            crate::transfer::question(&crate::transfer::Next::Create, "pauli:~/runs", crate::transfer::Count::Unasked)
                .unwrap(),
        );
        assert_eq!(texts(&v, Instant::now())[1], "pauli:~/runs does not exist · y: create it · Esc: back");
        assert!(!v.type_text("abc"), "typing waits while a question is open");
        assert_eq!(v.key("x", Some("x"), 20), Key::Stay);
        assert_eq!(v.key("enter", None, 20), Key::Stay);
        assert_eq!(v.key("y", Some("y"), 20), Key::Answer(true));
        assert_eq!(v.key("n", Some("n"), 20), Key::Answer(false));
        assert_eq!(v.key("escape", None, 20), Key::Back);
        assert_eq!(v.key("", Some("ㅛ"), 20), Key::Answer(true), "y typed with the Korean layout on");
        assert_eq!(v.key("", Some("ㅜ"), 20), Key::Answer(false));
        let rows = v.draw_at(40, 10, greys(), Instant::now());
        let last: String =
            rows[9].iter().map(|c| if c.text.is_empty() { " ".into() } else { c.text.clone() }).collect();
        assert_eq!(last.trim(), "y: create it · Esc: back", "the keys stay on the command line in a narrow window");
        v.question = None;
        assert_eq!(v.key("escape", None, 20), Key::Close);
    }

    #[test]
    fn the_device_picker_scrolls_and_tab_goes_from_the_list_back_to_it() {
        let hosts: Vec<String> = (0..40).map(|i| format!("host{i:02}")).collect();
        let mut v = TransferView::new(Dir::Send, None, hosts);
        for _ in 0..30 {
            v.key("down", None, 12);
        }
        let t = texts(&v, Instant::now());
        let shown: Vec<&String> = t.iter().skip(2).take(9).collect();
        assert!(shown.iter().any(|l| l.as_str() == "› host30"), "{t:?}");
        assert_eq!(v.key("enter", None, 12), Key::Host("host30".into()));
        for _ in 0..30 {
            v.key("up", None, 12);
        }
        assert_eq!(texts(&v, Instant::now())[2], "› host00");
        v.set_rows(vec![running(1)]);
        assert_eq!(v.key("tab", None, 12), Key::Stay);
        assert_eq!(v.field, Field::List);
        assert!(texts(&v, Instant::now())[0].starts_with("Transfers"));
        assert_eq!(v.key("tab", None, 12), Key::Stay);
        assert!(v.picking(), "Tab leads back to the picker of a form");
        let mut l = TransferView::list_only(vec![running(1)]);
        l.key("tab", None, 12);
        assert_eq!(l.field, Field::List, "the list alone has no form to go back to");
    }

    #[test]
    fn the_list_cancels_with_x_and_tries_a_failed_one_with_t() {
        let mut v = view();
        let mut bad = running(4);
        bad.state = State::Failed("the login was refused".into());
        bad.retry = true;
        let mut gone = running(5);
        gone.state = State::Failed("not on pauli: ~/x".into());
        v.set_rows(vec![running(3), bad, gone]);
        v.key("tab", None, 20);
        v.key("tab", None, 20);
        assert_eq!(v.field, Field::List);
        assert_eq!(v.key("x", Some("x"), 20), Key::Cancel(3));
        assert_eq!(v.key("t", Some("t"), 20), Key::Stay, "t is for a failed row");
        v.key("down", None, 20);
        assert_eq!(v.key("t", Some("t"), 20), Key::Try(4));
        assert_eq!(v.key("x", Some("x"), 20), Key::Stay, "x is for a running row");
        v.key("down", None, 20);
        assert_eq!(v.key("t", Some("t"), 20), Key::Stay, "a missing source is not tried again");
        assert!(texts(&v, Instant::now())[8].ends_with("failed: not on pauli: ~/x"), "{:?}", texts(&v, Instant::now()));
        v.key("up", None, 20);
        assert_eq!(v.key("", Some("ㅅ"), 20), Key::Try(4), "the Korean layout's t");
        assert!(!v.type_text("x"), "the list takes no text");
        v.key("tab", None, 20);
        assert_eq!(v.field, Field::From);
        assert!(v.type_text("a\nb"));
        assert_eq!(v.from, "a b", "a pasted line break is a space");
    }

    #[test]
    fn a_drop_without_a_host_picks_one_first() {
        let mut v = TransferView::new(Dir::Send, None, vec!["pauli".into(), "dirac".into()]);
        v.from = "/tmp/x".into();
        let t = texts(&v, Instant::now());
        assert!(t[0].starts_with("Send to a device"), "{t:?}");
        assert_eq!(t[2..], ["› pauli", "  dirac"]);
        assert!(!v.type_text("abc"));
        v.key("down", None, 20);
        assert_eq!(v.key("enter", None, 20), Key::Host("dirac".into()));
        let mut none = TransferView::new(Dir::Get, None, vec![]);
        assert!(texts(&none, Instant::now())[2].contains("no device"));
        assert_eq!(none.key("enter", None, 20), Key::Stay);
        assert_eq!(none.key("escape", None, 20), Key::Close);
        let l = TransferView::list_only(vec![running(1)]);
        let t = texts(&l, Instant::now());
        assert!(t[0].starts_with("Transfers"), "{t:?}");
        assert!(t[2].starts_with("› ↑ ~/data/run-12"), "{t:?}");
    }

    #[test]
    fn the_word_for_a_device_row_shows_progress_and_then_the_end_for_ten_seconds() {
        let now = Instant::now();
        let r = running(1);
        assert_eq!(r.word(now).as_deref(), Some("↑ 45%"));
        let mut g = Row::new(2, Dir::Get, "dirac", "~/x", "~/");
        assert_eq!(g.word(now).as_deref(), Some("↓ waiting"));
        g.state = State::Running;
        g.started = Some(now - Duration::from_secs(5));
        assert_eq!(g.word(now).as_deref(), Some("↓ 0:05"), "no percentage: the elapsed time");
        g.tool = Some(Tool::Scp);
        g.total = Some(1000);
        g.meter.done = 120;
        assert_eq!(g.word(now).as_deref(), Some("↓ 12%"), "scp's total comes from the sizes");
        g.state = State::Failed("x".into());
        g.ended = Some(now);
        assert_eq!(g.word(now).as_deref(), Some("get failed"));
        assert_eq!(g.word(now + SHOWN_AFTER), None);
        let mut s = running(3);
        s.state = State::Done;
        s.ended = Some(now);
        assert_eq!(s.word(now).as_deref(), Some("sent"));
        let rows = vec![s.clone(), running(4)];
        assert_eq!(word_for(&rows, "pauli", now).as_deref(), Some("↑ 45%"), "a running one wins");
        assert_eq!(word_for(&rows, "kim@Pauli", now).as_deref(), Some("↑ 45%"));
        assert_eq!(word_for(&[s], "pauli", now + SHOWN_AFTER), None);
        assert_eq!(word_for(&rows, "dirac", now), None);
        let mut c = running(5);
        c.tool = Some(Tool::Scp);
        c.state = State::Cancelled(Some("run-12".into()));
        assert!(c.right(now).ends_with("cancelled · a part of run-12 may be left in pauli:~/runs/"));
    }
}
