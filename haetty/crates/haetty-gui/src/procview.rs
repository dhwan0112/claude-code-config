//! The Processes overlay (stage TM, DESIGN.md §2.1, design/16 §16.5): the processes of the active tab's session, read
//! by the daemon of its machine only while this screen is open (once a second), and one key that ends the selected one
//! for the person. Greys only. The model holds no clock and sends nothing: the window passes the time in and does the
//! asking.

use std::collections::HashMap;

use haetty_core::Cell;
use haetty_proto::query::ProcessRow;
use haetty_proto::wire::EndSignal;

use crate::ui::{blank, fit, put, Greys};

/// How often the list is read while the screen is open.
pub const EVERY_MS: u64 = 1000;
/// How long the daemon waits for a second request before it sends KILL.
pub const KILL_WITHIN_MS: u64 = 5000;
/// A question without an answer is asked again after this long.
const GIVE_UP_MS: u64 = 5000;

const INDENT_MAX: usize = 6;
const NAME_W: usize = 22;

/// What a key asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    /// End this process (its id and start time) for the person.
    End(u32, u64),
}

#[derive(Clone, Debug)]
struct Line {
    row: ProcessRow,
    depth: usize,
    cpu: Option<u32>,
}

pub struct ProcView {
    pub key: String,
    pub session: String,
    pub host: Option<String>,
    title: String,
    at_once: bool,
    top: u32,
    lines: Vec<Line>,
    read: bool,
    selected: Option<(u32, u64)>,
    scroll: usize,
    prev: HashMap<(u32, u64), (u64, u64)>,
    read_at: u64,
    asked_at: Option<u64>,
    waiting: bool,
    asked: Option<(u32, u64, String)>,
    note: Option<(String, Option<u64>)>,
    pub reads: u32,
}

fn tree(rows: &[ProcessRow], top: u32) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(rows.len());
    let mut done = vec![false; rows.len()];
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by_key(|&i| (rows[i].left, rows[i].start, rows[i].pid));
    let mut stack: Vec<(usize, usize)> = vec![];
    let roots: Vec<usize> = order
        .iter()
        .copied()
        .filter(|&i| rows[i].pid == top || !rows.iter().any(|r| r.pid == rows[i].ppid && r.pid != rows[i].pid))
        .collect();
    for root in roots {
        stack.push((root, 0));
        while let Some((i, d)) = stack.pop() {
            if done[i] {
                continue;
            }
            done[i] = true;
            out.push((i, d));
            let kids: Vec<usize> = order
                .iter()
                .copied()
                .filter(|&k| !done[k] && rows[k].ppid == rows[i].pid && rows[k].pid != rows[i].pid)
                .collect();
            for k in kids.into_iter().rev() {
                stack.push((k, d + 1));
            }
        }
    }
    for i in order {
        if !done[i] {
            out.push((i, 0));
        }
    }
    out
}

pub fn memory(kb: u64) -> String {
    match kb {
        k if k < 1024 => format!("{k}K"),
        k if k < 10 * 1024 => format!("{:.1}M", k as f64 / 1024.0),
        k if k < 1024 * 1024 => format!("{}M", k / 1024),
        k => format!("{:.1}G", k as f64 / (1024.0 * 1024.0)),
    }
}

fn cpu_text(c: Option<u32>) -> String {
    c.map_or("-".into(), |p| format!("{p}%"))
}

impl ProcView {
    /// `at_once`: ending is `TerminateProcess` (Windows), with no TERM first.
    pub fn new(key: String, session: String, host: Option<String>, title: String, at_once: bool) -> ProcView {
        ProcView {
            key,
            session,
            host,
            title,
            at_once,
            top: 0,
            lines: vec![],
            read: false,
            selected: None,
            scroll: 0,
            prev: HashMap::new(),
            read_at: 0,
            asked_at: None,
            waiting: false,
            asked: None,
            note: None,
            reads: 0,
        }
    }

    /// The list is due now: nothing is asked while an answer is awaited, and then once per [`EVERY_MS`].
    pub fn due(&self, now_ms: u64) -> bool {
        match self.asked_at {
            None => true,
            Some(t) if self.waiting => now_ms >= t + GIVE_UP_MS,
            Some(t) => now_ms >= t + EVERY_MS,
        }
    }

    /// Whether to ask now: `false` for a closed screen (`None`), so nothing is read then.
    pub fn due_now(view: Option<&ProcView>, now_ms: u64) -> bool {
        view.is_some_and(|v| v.due(now_ms))
    }

    pub fn again(&mut self) {
        self.asked_at = None;
        self.waiting = false;
    }

    pub fn asked(&mut self, now_ms: u64) {
        self.asked_at = Some(now_ms);
        self.waiting = true;
        self.reads += 1;
    }

    /// The next time the screen wants the window to wake: the next read, or the end of a TERM note.
    pub fn next_ms(&self) -> u64 {
        let read = self.asked_at.map_or(0, |t| t + if self.waiting { GIVE_UP_MS } else { EVERY_MS });
        match self.note {
            Some((_, Some(until))) => read.min(until),
            _ => read,
        }
    }

    pub fn expire(&mut self, now_ms: u64) -> bool {
        if self.note.as_ref().is_some_and(|(_, until)| until.is_some_and(|u| now_ms >= u)) {
            self.note = None;
            return true;
        }
        false
    }

    pub fn count(&self) -> usize {
        self.lines.len()
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_ref().map(|(t, _)| t.as_str())
    }

    pub fn set_rows(&mut self, top: u32, rows: Vec<ProcessRow>, now_ms: u64) {
        self.waiting = false;
        let span = now_ms.saturating_sub(self.read_at);
        let order = tree(&rows, top);
        let mut prev = HashMap::new();
        let mut lines = Vec::with_capacity(rows.len());
        for (i, depth) in order {
            let r = &rows[i];
            let cpu = match self.prev.get(&(r.pid, r.start)) {
                Some((c, _)) if self.read && span > 0 => {
                    let used = r.cpu_ms.saturating_sub(*c) as f64;
                    Some((used * 100.0 / span as f64).round() as u32)
                }
                _ => None,
            };
            prev.insert((r.pid, r.start), (r.cpu_ms, now_ms));
            lines.push(Line { row: r.clone(), depth: depth.min(INDENT_MAX), cpu });
        }
        self.prev = prev;
        self.read_at = now_ms;
        self.top = top;
        self.lines = lines;
        self.read = true;
        let kept = self.selected.filter(|s| self.lines.iter().any(|l| (l.row.pid, l.row.start) == *s));
        self.selected = kept.or_else(|| {
            self.lines.iter().find(|l| l.row.pid != top).or(self.lines.first()).map(|l| (l.row.pid, l.row.start))
        });
    }

    pub fn refused(&mut self, why: &str) {
        self.waiting = false;
        self.note = Some((format!("not listed: {why}"), None));
    }

    fn index(&self) -> Option<usize> {
        let s = self.selected?;
        self.lines.iter().position(|l| (l.row.pid, l.row.start) == s)
    }

    fn select(&mut self, i: usize) {
        self.selected = self.lines.get(i).map(|l| (l.row.pid, l.row.start));
    }

    pub fn key(&mut self, key: &str, rows: usize) -> Key {
        if !matches!(key, "x") {
            self.note = None;
        }
        let at = self.index().unwrap_or(0);
        match key {
            "escape" | "q" => return Key::Close,
            "down" | "j" => self.select((at + 1).min(self.lines.len().saturating_sub(1))),
            "up" | "k" => self.select(at.saturating_sub(1)),
            "home" => self.select(0),
            "end" => self.select(self.lines.len().saturating_sub(1)),
            "pagedown" => self.select((at + rows.max(1)).min(self.lines.len().saturating_sub(1))),
            "pageup" => self.select(at.saturating_sub(rows.max(1))),
            "x" => {
                let Some(l) = self.index().map(|i| &self.lines[i]) else { return Key::Stay };
                let name = l.row.name.clone();
                if l.row.pid == self.top {
                    self.note = Some((
                        format!("{name} ({}) is the session's own program: close the tab to end it", l.row.pid),
                        None,
                    ));
                    return Key::Stay;
                }
                self.asked = Some((l.row.pid, l.row.start, name));
                return Key::End(l.row.pid, l.row.start);
            }
            _ => {}
        }
        self.follow(rows);
        Key::Stay
    }

    fn follow(&mut self, rows: usize) {
        let rows = rows.max(1);
        let at = self.index().unwrap_or(0);
        if at < self.scroll {
            self.scroll = at;
        } else if at >= self.scroll + rows {
            self.scroll = at + 1 - rows;
        }
    }

    /// The daemon's answer to the last `End`: the signal it sent, or why it sent none.
    pub fn ended(&mut self, result: Result<EndSignal, String>, now_ms: u64) {
        let (pid, name) = self.asked.take().map(|(p, _, n)| (p, n)).unwrap_or_default();
        self.note = Some(match result {
            Ok(EndSignal::Term) => {
                (format!("TERM sent to {name} ({pid}) · x again within 5 s: KILL"), Some(now_ms + KILL_WITHIN_MS))
            }
            Ok(EndSignal::Kill) if self.at_once => (format!("{name} ({pid}) ended at once (TerminateProcess)"), None),
            Ok(EndSignal::Kill) => (format!("KILL sent to {name} ({pid})"), None),
            Err(why) => (format!("not ended: {why}"), None),
        });
    }

    fn head(&self) -> String {
        let n = self.lines.len();
        if !self.read {
            return format!("Processes · {} · reading…", self.title);
        }
        format!("Processes · {} · {n} process{}", self.title, if n == 1 { "" } else { "es" })
    }

    fn keys_line(&self) -> &'static str {
        if self.at_once {
            "↑/↓ select · x ends it at once (TerminateProcess) · Esc"
        } else {
            "↑/↓ select · x ends it (TERM, then KILL) · Esc"
        }
    }

    pub fn bottom_line(&self) -> &'static str {
        if self.at_once {
            "Every process in the session's job is listed."
        } else {
            "Processes that cleared their environment and left the session are not listed."
        }
    }

    fn header(&self, w: usize) -> String {
        let cmd = if self.lines.iter().any(|l| l.row.command.is_some()) { "  command" } else { "" };
        fit(&format!("{:<NAME_W$} {:>7} {:>4} {:>6}  {:<4}{cmd}", "name", "pid", "cpu", "mem", ""), w)
    }

    fn line(&self, l: &Line, w: usize) -> String {
        let r = &l.row;
        let name = format!("{}{}", "  ".repeat(l.depth), r.name);
        let name = fit(&name, NAME_W);
        let mark = if r.pid == self.top {
            "top"
        } else if r.left {
            "left"
        } else {
            ""
        };
        let cmd = match &r.command {
            Some(c) => format!("  {}", c.0.replace(['\n', '\t'], " ")),
            None => String::new(),
        };
        let fixed = format!("{name:<NAME_W$} {:>7} {:>4} {:>6}  {mark:<4}", r.pid, cpu_text(l.cpu), memory(r.rss_kb));
        fit(&format!("{fixed}{cmd}"), w)
    }

    #[cfg(test)]
    fn list(&self, w: usize) -> Vec<String> {
        self.lines.iter().map(|l| self.line(l, w)).collect()
    }

    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
        let inner = w.saturating_sub(4);
        fn text(rows: &mut [Vec<Cell>], y: usize, t: &str, fg: haetty_core::Rgb, bold: bool, g: Greys, inner: usize) {
            if let Some(row) = rows.get_mut(y) {
                put(row, 2, &fit(t, inner), fg, g.bg, bold);
            }
        }
        text(&mut rows, 0, &self.head(), g.strong, true, g, inner);
        text(&mut rows, 1, self.keys_line(), g.dim, false, g, inner);
        if let Some(n) = self.note() {
            text(&mut rows, 2, n, g.normal, false, g, inner);
        }
        text(&mut rows, 3, &self.header(inner), g.dim, false, g, inner);
        if h >= 6 {
            text(&mut rows, h - 1, self.bottom_line(), g.dim, false, g, inner);
        }
        if !self.read && h > 4 {
            text(&mut rows, 4, "reading the session's processes…", g.dim, false, g, inner);
        } else if self.lines.is_empty() && h > 4 {
            text(&mut rows, 4, "no process is listed", g.dim, false, g, inner);
        }
        let room = h.saturating_sub(5);
        let cur = self.index();
        let start = self.scroll.min(self.lines.len().saturating_sub(room));
        for (i, l) in self.lines.iter().enumerate().skip(start).take(room) {
            let y = 4 + i - start;
            let sel = cur == Some(i);
            let top = l.row.pid == self.top;
            let fg = if sel {
                g.strong
            } else if top || l.row.left {
                g.dim
            } else {
                g.normal
            };
            if sel {
                if let Some(row) = rows.get_mut(y) {
                    put(row, 0, "›", g.normal, g.bg, false);
                }
            }
            text(&mut rows, y, &self.line(l, inner), fg, sel, g, inner);
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::Secret;

    fn row(pid: u32, ppid: u32, name: &str, left: bool) -> ProcessRow {
        ProcessRow {
            pid,
            ppid,
            start: u64::from(pid) * 10,
            name: name.into(),
            command: Some(Secret(format!("/usr/bin/{name} --serve"))),
            cpu_ms: 0,
            rss_kb: 12 * 1024,
            left,
        }
    }

    fn view() -> ProcView {
        let mut v = ProcView::new("s1".into(), "s1".into(), None, "bash".into(), false);
        v.set_rows(
            100,
            vec![
                row(100, 1, "bash", false),
                row(101, 100, "node", false),
                row(102, 101, "esbuild", false),
                row(200, 1, "sleep", true),
            ],
            1000,
        );
        v
    }

    #[test]
    fn rows_follow_the_tree_with_the_escaped_ones_last_and_the_top_program_marked() {
        let v = view();
        let t = v.list(120);
        assert_eq!(t.len(), 4);
        assert!(t[0].starts_with("bash") && t[0].contains(" top"), "{}", t[0]);
        assert!(t[1].starts_with("  node"), "{}", t[1]);
        assert!(t[2].starts_with("    esbuild"), "{}", t[2]);
        assert!(t[3].starts_with("sleep") && t[3].contains(" left"), "{}", t[3]);
        assert!(t[1].contains("101") && t[1].contains("12M"), "{}", t[1]);
    }

    #[test]
    fn the_command_line_is_cut_to_the_width_and_absent_without_one() {
        let v = view();
        let wide = v.list(120);
        assert!(wide[1].contains("/usr/bin/node --serve"));
        let narrow = v.list(50);
        assert!(narrow[1].chars().count() <= 50, "{}", narrow[1]);
        assert!(narrow[1].ends_with('…'), "{}", narrow[1]);
        let mut w = ProcView::new("s1".into(), "s1".into(), None, "bash".into(), false);
        let mut r = row(101, 100, "node", false);
        r.command = None;
        let mut b = row(100, 1, "bash", false);
        b.command = None;
        w.set_rows(100, vec![b, r], 1000);
        assert!(!w.list(120)[1].contains("--serve"));
        assert!(!w.header(100).contains("command"));
    }

    #[test]
    fn memory_and_cpu_are_short() {
        assert_eq!(memory(300), "300K");
        assert_eq!(memory(2048), "2.0M");
        assert_eq!(memory(50 * 1024), "50M");
        assert_eq!(memory(3 * 1024 * 1024), "3.0G");
        let mut v = ProcView::new("s1".into(), "s1".into(), None, "bash".into(), false);
        let mut a = row(100, 1, "bash", false);
        a.cpu_ms = 1000;
        v.set_rows(100, vec![a.clone()], 10_000);
        assert!(v.list(80)[0].contains(" -"), "no percentage from one read: {}", v.list(80)[0]);
        a.cpu_ms = 1500;
        v.set_rows(100, vec![a], 11_000);
        assert!(v.list(80)[0].contains("50%"), "{}", v.list(80)[0]);
    }

    #[test]
    fn x_names_the_selected_process_and_never_the_top_program() {
        let mut v = view();
        assert_eq!(v.index(), Some(1), "the first row after the top one is selected");
        v.select(0);
        assert_eq!(v.key("x", 10), Key::Stay);
        assert!(v.note().unwrap().contains("session's own program"), "{:?}", v.note());
        v.key("down", 10);
        assert_eq!(v.note(), None, "a key other than x clears the line");
        assert_eq!(v.key("x", 10), Key::End(101, 1010));
    }

    #[test]
    fn the_line_after_a_term_says_x_again_within_5_s_sends_kill_and_ends_with_the_5_s() {
        let mut v = view();
        assert_eq!(v.key("x", 10), Key::End(101, 1010));
        v.ended(Ok(EndSignal::Term), 2000);
        assert_eq!(v.note(), Some("TERM sent to node (101) · x again within 5 s: KILL"));
        assert!(!v.expire(6999));
        assert!(v.note().is_some());
        assert!(v.expire(7000));
        assert_eq!(v.note(), None);
        assert_eq!(v.key("x", 10), Key::End(101, 1010));
        v.ended(Ok(EndSignal::Kill), 7100);
        assert_eq!(v.note(), Some("KILL sent to node (101)"));
        assert!(!v.expire(99_999), "a KILL line stays until a key");
    }

    #[test]
    fn a_second_x_keeps_the_line_until_the_daemon_answers() {
        let mut v = view();
        v.key("x", 10);
        v.ended(Ok(EndSignal::Term), 2000);
        assert!(matches!(v.key("x", 10), Key::End(..)));
        assert!(v.note().is_some(), "x does not clear the line");
        v.ended(Ok(EndSignal::Kill), 3000);
        assert_eq!(v.note(), Some("KILL sent to node (101)"));
    }

    #[test]
    fn the_daemon_s_refusal_is_the_line_and_windows_ends_at_once() {
        let mut v = view();
        v.key("x", 10);
        v.ended(Err("not in the session's tree".into()), 2000);
        assert_eq!(v.note(), Some("not ended: not in the session's tree"));
        assert!(!v.expire(1_000_000));
        let mut w = ProcView::new("s1".into(), "s1".into(), None, "cmd".into(), true);
        w.set_rows(100, vec![row(100, 1, "cmd", false), row(101, 100, "node", false)], 1000);
        assert!(w.keys_line().contains("TerminateProcess"));
        assert!(w.bottom_line().contains("job"));
        w.key("x", 10);
        w.ended(Ok(EndSignal::Kill), 2000);
        assert_eq!(w.note(), Some("node (101) ended at once (TerminateProcess)"));
    }

    #[test]
    fn the_standing_line_names_what_is_not_listed() {
        let v = view();
        assert!(v.bottom_line().contains("cleared their environment and left the session are not listed"));
    }

    #[test]
    fn nothing_is_asked_while_closed_and_once_a_second_while_open() {
        assert!(!ProcView::due_now(None, 123_456));
        let mut v = ProcView::new("s1".into(), "s1".into(), None, "bash".into(), false);
        assert!(ProcView::due_now(Some(&v), 0));
        v.asked(1000);
        assert!(!v.due(1999), "an answer is awaited");
        assert!(!v.due(5999));
        assert!(v.due(6000), "no answer for 5 s: ask again");
        v.set_rows(100, vec![row(100, 1, "bash", false)], 1200);
        assert!(!v.due(1999));
        assert!(v.due(2000));
        assert_eq!(v.reads, 1);
    }

    #[test]
    fn the_selection_stays_on_its_process_and_the_screen_scrolls_to_it() {
        let mut v = ProcView::new("s1".into(), "s1".into(), None, "bash".into(), false);
        let mut rows = vec![row(100, 1, "bash", false)];
        rows.extend((101..130).map(|p| row(p, 100, "w", false)));
        v.set_rows(100, rows.clone(), 1000);
        for _ in 0..12 {
            v.key("down", 5);
        }
        assert_eq!(v.selected, Some((113, 1130)));
        assert_eq!(v.scroll, 9);
        rows.remove(1);
        v.set_rows(100, rows, 2000);
        assert_eq!(v.selected, Some((113, 1130)));
    }

    #[test]
    fn a_refused_list_is_a_line_and_the_screen_draws_head_rows_and_the_standing_line() {
        let mut v = ProcView::new("s1".into(), "s1".into(), None, "bash".into(), false);
        v.refused("not allowed");
        assert_eq!(v.note(), Some("not listed: not allowed"));
        let g = Greys::from(haetty_core::Rgb { r: 220, g: 220, b: 220 }, haetty_core::Rgb { r: 20, g: 20, b: 20 });
        let rows = view().draw(100, 12, g);
        let text = |y: usize| {
            rows[y].iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect::<String>()
        };
        assert!(text(0).contains("Processes · bash · 4 processes"));
        assert!(text(3).contains("name") && text(3).contains("pid"));
        assert!(text(5).contains("node"));
        assert!(text(11).contains("not listed"));
    }
}
