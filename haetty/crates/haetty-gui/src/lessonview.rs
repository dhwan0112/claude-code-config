//! The Lessons overlay (stage PL, DESIGN.md §2.1 and §13): the person's correction notes by group, and a read-only
//! view of a text file (a hand-over or encode summary). Grey only; nothing in it reaches the program.

use haetty_cc::lessons::{Book, Group, Lesson, Rules, State};
use haetty_core::Cell;

use crate::ui::{blank, fit, put, Greys};

/// What a key asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    Refresh,
    /// Open the lesson's evidence (its id).
    Evidence(String),
    /// Hand the group to a worker that makes its check (L3).
    Encode(String),
    /// Mark the lesson dropped (its id).
    Drop(String),
    /// Move the lesson to another group (its id).
    Move(String),
}

#[derive(Clone, Debug, PartialEq)]
enum Row {
    Head(String),
    Group(Group, Option<String>),
    Lesson(Lesson),
    Gap,
}

pub enum Mode {
    List,
    /// A file shown read-only: its title and lines.
    Text(String, Vec<String>),
}

pub struct LessonView {
    pub mode: Mode,
    rows: Vec<Row>,
    selected: usize,
    pub scroll: usize,
    pub note: Option<String>,
}

fn lesson_line(l: &Lesson) -> String {
    let at = if l.location.is_empty() { String::new() } else { format!(" · {}", l.location) };
    let state = if l.state == State::Open { String::new() } else { format!(" · {}", l.state.as_str()) };
    let incident = if l.incident { " · incident" } else { "" };
    format!("{}  {}{at}{state}{incident} · {}", l.id, l.signal, l.note)
}

fn group_line(g: &Group, reason: &Option<String>) -> String {
    let name = if g.name.is_empty() { "(no group)" } else { &g.name };
    let mut t = format!("{name}  {} open", g.open);
    if g.encoded > 0 {
        t.push_str(&format!(" · {} encoded", g.encoded));
    }
    if g.dropped > 0 {
        t.push_str(&format!(" · {} dropped", g.dropped));
    }
    if g.waiting() {
        t.push_str(" · encode: e");
    }
    if !g.link.is_empty() {
        t.push_str(&format!(" · {}", g.link));
    }
    if let Some(r) = reason {
        t.push_str(&format!(" · {r}"));
    }
    t
}

impl LessonView {
    /// The list of `book` by group; `reasons` are a group's worker report when it is not verified (L3).
    pub fn list(book: &Book, rules: Option<&Rules>, reasons: &[(String, String)]) -> LessonView {
        let mut v = LessonView { mode: Mode::List, rows: vec![], selected: 0, scroll: 0, note: None };
        v.fill(book, rules, reasons);
        v
    }

    pub fn text(title: String, text: &str) -> LessonView {
        let lines = text.lines().map(str::to_string).collect();
        LessonView { mode: Mode::Text(title, lines), rows: vec![], selected: 0, scroll: 0, note: None }
    }

    pub fn fill(&mut self, book: &Book, rules: Option<&Rules>, reasons: &[(String, String)]) {
        let mut rows = vec![];
        let open = book.lessons().filter(|l| l.state == State::Open).count();
        let head = match rules {
            Some(r) => format!(
                "Lessons · {open} open · docs/RULES.md: {} rules, {} enforced, {} none",
                r.total,
                r.total - r.none,
                r.none
            ),
            None => format!("Lessons · {open} open · no docs/RULES.md"),
        };
        rows.push(Row::Head(head));
        rows.push(Row::Head("Enter: evidence · e: encode the group · x: drop · m: move · r: read again · Esc".into()));
        for g in book.groups() {
            rows.push(Row::Gap);
            let reason = reasons.iter().find(|(n, _)| *n == g.name).map(|(_, r)| r.clone());
            rows.push(Row::Group(g.clone(), reason));
            for l in book.lessons().filter(|l| l.group == g.name) {
                rows.push(Row::Lesson(l.clone()));
            }
        }
        if book.lessons().next().is_none() {
            rows.push(Row::Gap);
            rows.push(Row::Head("No lessons yet: Ctrl+Shift+N or \"Note a correction\" writes one.".into()));
        }
        let keep = self.current_id();
        self.rows = rows;
        self.selected = keep
            .and_then(|id| self.rows.iter().position(|r| matches!(r, Row::Lesson(l) if l.id == id)))
            .or_else(|| self.pickable().next())
            .unwrap_or(0);
    }

    fn pickable(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().enumerate().filter(|(_, r)| matches!(r, Row::Group(..) | Row::Lesson(_))).map(|(i, _)| i)
    }

    fn current_id(&self) -> Option<String> {
        match self.rows.get(self.selected) {
            Some(Row::Lesson(l)) => Some(l.id.clone()),
            _ => None,
        }
    }

    fn current_group(&self) -> Option<String> {
        match self.rows.get(self.selected) {
            Some(Row::Lesson(l)) => Some(l.group.clone()),
            Some(Row::Group(g, _)) => Some(g.name.clone()),
            _ => None,
        }
    }

    /// The rows as (text, dim, strong, selected).
    pub fn lines(&self) -> Vec<(String, bool, bool, bool)> {
        match &self.mode {
            Mode::Text(title, lines) => {
                let mut out = vec![(title.clone(), false, true, false), ("Esc: close".into(), true, false, false)];
                out.push((String::new(), false, false, false));
                out.extend(lines.iter().map(|l| (l.clone(), false, false, false)));
                out
            }
            Mode::List => self
                .rows
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let sel = i == self.selected;
                    match r {
                        Row::Head(t) => (t.clone(), i > 0, i == 0, false),
                        Row::Group(g, reason) => (group_line(g, reason), false, true, sel),
                        Row::Lesson(l) => (format!("  {}", lesson_line(l)), l.state != State::Open, false, sel),
                        Row::Gap => (String::new(), false, false, false),
                    }
                })
                .collect(),
        }
    }

    fn step(&mut self, d: isize) {
        let p: Vec<usize> = self.pickable().collect();
        if p.is_empty() {
            return;
        }
        let at = p.iter().position(|&i| i == self.selected).unwrap_or(0) as isize;
        self.selected = p[(at + d).clamp(0, p.len() as isize - 1) as usize];
    }

    pub fn key(&mut self, key: &str, shift: bool, height: usize) -> Key {
        let total = self.lines().len();
        let max = total.saturating_sub(height);
        let page = height.saturating_sub(2).max(1);
        if let Mode::Text(..) = self.mode {
            match (key, shift) {
                ("escape", _) | ("q", false) => return Key::Close,
                ("j", false) | ("down", _) => self.scroll += 1,
                ("k", false) | ("up", _) => self.scroll = self.scroll.saturating_sub(1),
                ("space", false) | ("pagedown", _) => self.scroll += page,
                ("b", false) | ("pageup", _) => self.scroll = self.scroll.saturating_sub(page),
                ("g", false) | ("home", _) => self.scroll = 0,
                ("g", true) | ("end", _) => self.scroll = max,
                _ => {}
            }
            self.scroll = self.scroll.min(max);
            return Key::Stay;
        }
        let k = match (key, shift) {
            ("escape", _) | ("q", false) => Key::Close,
            ("r", false) => Key::Refresh,
            ("j", false) | ("down", _) => {
                self.step(1);
                Key::Stay
            }
            ("k", false) | ("up", _) => {
                self.step(-1);
                Key::Stay
            }
            ("enter", _) => self.current_id().map_or(Key::Stay, Key::Evidence),
            ("e", false) => self.current_group().filter(|g| !g.is_empty()).map_or(Key::Stay, Key::Encode),
            ("x", false) => self.current_id().map_or(Key::Stay, Key::Drop),
            ("m", false) => self.current_id().map_or(Key::Stay, Key::Move),
            _ => Key::Stay,
        };
        if self.selected < self.scroll {
            self.scroll = self.selected.saturating_sub(1);
        } else if self.selected >= self.scroll + height {
            self.scroll = self.selected + 1 - height;
        }
        self.scroll = self.scroll.min(max);
        k
    }

    /// The view's rows over an area of `w` × `h`.
    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
        let mut lines = self.lines();
        if let Some(n) = &self.note {
            lines.insert(1, (n.clone(), true, false, false));
        }
        for (row, (t, dim, strong, sel)) in rows.iter_mut().zip(lines.iter().skip(self.scroll)) {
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
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Book {
        Book::parse(
            "# haetty lessons 1: id, time, location, signal, note, group, state, link, evidence, incident\n\
             L1\t2026-12-01T00:00:00Z\tsrc/a.rs:3-4\trejected\twrong name\tnames\topen\t\t\t\n\
             L2\t2026-12-01T00:01:00Z\t\tnote\tagain the name\tnames\topen\t\t\t\n\
             L3\t2026-12-01T00:02:00Z\t\tnote\tstable touched\tstable\topen\t\t\tyes\n",
        )
    }

    #[test]
    fn groups_their_lessons_and_the_keys() {
        let rules = Rules { total: 10, none: 4, partial: 1 };
        let mut v = LessonView::list(&book(), Some(&rules), &[("stable".into(), "blocked: no deny rule".into())]);
        let text: Vec<String> = v.lines().into_iter().map(|l| l.0).collect();
        assert!(text[0].contains("3 open") && text[0].contains("10 rules, 6 enforced, 4 none"), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("names  2 open") && t.contains("encode: e")), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("stable  1 open") && t.contains("blocked: no deny rule")));
        assert!(text.iter().any(|t| t.contains("L1  rejected · src/a.rs:3-4 · wrong name")));
        assert_eq!(v.key("e", false, 20), Key::Encode("names".into()));
        assert_eq!(v.key("down", false, 20), Key::Stay);
        assert_eq!(v.key("enter", false, 20), Key::Evidence("L1".into()));
        assert_eq!(v.key("x", false, 20), Key::Drop("L1".into()));
        assert_eq!(v.key("m", false, 20), Key::Move("L1".into()));
        assert_eq!(v.key("escape", false, 20), Key::Close);
    }

    #[test]
    fn a_text_file_scrolls_and_closes() {
        let mut v = LessonView::text("summary".into(), &"line\n".repeat(50));
        assert_eq!(v.key("pagedown", false, 10), Key::Stay);
        assert_eq!(v.scroll, 8);
        assert_eq!(v.key("end", false, 10), Key::Stay);
        assert_eq!(v.scroll, 53 - 10);
        assert_eq!(v.key("escape", false, 10), Key::Close);
    }
}
