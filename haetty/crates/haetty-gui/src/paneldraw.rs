use haetty_cc::workflow::{Status, Step, Todo, Workflow};
use haetty_core::{Cell, Rgb, Snapshot, Width};
use haetty_proto::wire::ClaudeInfo;

use crate::panelnotes::Look;
use crate::paneltail::Snap;
use crate::paneltext::{self, FileText, Mark};
use crate::panelusage::{spark, Rings, Series};
use crate::panelview::{Content, PanelViewError, View};
use crate::sidebar::Hit;
use crate::ui::{blank, fit, level_color, pct, put, width, Greys};

pub const REMOTE_LINE: &str = "remote: not shown";
const NO_WORKFLOW: &str = "no workflow in this tab";
const NO_TODO: &str = "no to-do list in this tab";
const NO_DIAGRAM: &str = "panel-view.diagram.file = PATH names a file";
const READING: &str = "reading the file";
const EMPTY_FILE: &str = "the file is empty";
const READ_AGAIN: &str = "Enter to read again";
const NO_USAGE: &str = "no usage yet";
const LABEL_W: usize = 8;
const VALUE_W: usize = 7;
const RESET_W: usize = 9;
const CURVE_LEAST: usize = 4;
const EDGES: usize = 3;

pub type Drawn = (Vec<Vec<Cell>>, Vec<(usize, Hit)>);

pub struct ProgDraw<'a> {
    pub screen: Option<&'a Snapshot>,
    pub notice: Option<String>,
    pub dimmed: bool,
}

pub struct Spec<'a> {
    pub view: &'a View,
    pub data: Option<&'a Snap>,
    pub goal: Option<&'a str>,
    pub remote: bool,
    pub folded: bool,
    pub hint: &'a str,
    pub selected: Option<usize>,
    pub mark: Option<&'a str>,
    pub file: Option<&'a FileText>,
    pub read_ms: u64,
    pub scroll: usize,
    pub prog: Option<ProgDraw<'a>>,
    pub usage: Option<(&'a ClaudeInfo, Option<&'a Rings>)>,
}

pub fn text_cols(w: usize) -> usize {
    w.saturating_sub(EDGES)
}

pub fn is_empty(view: &View, data: Option<&Snap>) -> bool {
    match (&view.content, data) {
        (Content::Workflow, Some(d)) => d.workflow.steps.is_empty(),
        (Content::Todo { file: None }, Some(d)) => d.todos.is_empty(),
        (Content::Program { .. } | Content::Usage { .. } | Content::Faulty { .. }, _) => false,
        (Content::Tail { .. } | Content::Notes { .. }, _) => false,
        (Content::Todo { file: Some(_) } | Content::Diagram { file: Some(_) }, _) => false,
        _ => true,
    }
}

fn done_of(statuses: impl Iterator<Item = Status>) -> (usize, usize) {
    statuses.fold((0, 0), |(done, all), s| (done + usize::from(s == Status::Done), all + 1))
}

pub fn count(s: &Spec) -> String {
    if matches!(s.view.content, Content::Faulty { .. }) {
        return s.view.content.word().into();
    }
    if matches!(s.view.content, Content::Usage { .. }) {
        return String::new();
    }
    if s.remote {
        return "remote".into();
    }
    let (done, all, word) = match (&s.view.content, s.data) {
        (Content::Workflow, Some(d)) => {
            let (done, all) = done_of(d.workflow.steps.iter().map(|x| x.status));
            (done, all, "steps")
        }
        (Content::Todo { file: None }, Some(d)) => {
            let (done, all) = done_of(d.todos.iter().map(|x| x.status));
            (done, all, "items")
        }
        (Content::Todo { file: Some(_) }, _) => match s.file {
            Some(FileText::Lines(l)) => {
                let (done, all) = paneltext::count(l);
                (done, all, "items")
            }
            _ => (0, 0, ""),
        },
        (Content::Diagram { file }, _) => return file.as_ref().map_or("no file".into(), |f| f.written().to_string()),
        (Content::Tail { file, .. } | Content::Notes { file, .. }, _) => return file.written().to_string(),
        (Content::Program { fps, .. }, _) => return format!("{fps} fps"),
        _ => (0, 0, ""),
    };
    match (all, s.folded) {
        (0, _) => "none".into(),
        (n, true) => format!("{n} {word}"),
        (n, false) => format!("{done} of {n}"),
    }
}

pub fn link_of<'w>(wf: &'w Workflow, step: &'w Step) -> Option<&'w str> {
    let agent = step.agent.as_deref()?;
    let exact = wf.steps.iter().any(|s| s.agent.is_some() && !s.inferred);
    (!step.inferred || !exact).then_some(agent)
}

pub fn agent_of_step<'w>(d: &'w Snap, id: &str) -> Option<&'w str> {
    let step = d.workflow.step(id)?;
    link_of(&d.workflow, step)
}

struct Lines {
    rows: Vec<Vec<Cell>>,
    hits: Vec<(usize, Hit)>,
    y: usize,
    w: usize,
    g: Greys,
}

impl Lines {
    fn new(w: usize, n: usize, g: Greys) -> Lines {
        let mut rows = vec![vec![blank(g.normal, g.bg); w]; n];
        for r in rows.iter_mut() {
            if let Some(c) = r.first_mut() {
                *c = Cell { text: "│".into(), ..blank(g.bar, g.bg) };
            }
        }
        Lines { rows, hits: vec![], y: 0, w, g }
    }

    fn room(&self) -> usize {
        self.rows.len().saturating_sub(self.y)
    }

    fn line(&mut self, left: &[(&str, Rgb, bool)], right: Option<(&str, Rgb)>, hit: Option<Hit>) {
        if self.room() == 0 {
            return;
        }
        let end = self.w.saturating_sub(1);
        let rw = right.map_or(0, |(t, _)| width(t) + 1);
        let bg = self.g.bg;
        let row = &mut self.rows[self.y];
        let mut x = 2;
        for (t, c, b) in left {
            if x >= end.saturating_sub(rw) {
                break;
            }
            let t = fit(t, end.saturating_sub(rw).saturating_sub(x));
            x = put(row, x, &t, *c, bg, *b);
        }
        if let Some((t, c)) = right {
            let at = end.saturating_sub(width(t)).max(x + 1);
            put(row, at, t, c, bg, false);
        }
        if let Some(h) = hit {
            self.hits.push((self.y, h));
        }
        self.y += 1;
    }

    fn verbatim(&mut self, text: &str) {
        if self.room() == 0 {
            return;
        }
        let end = self.w.saturating_sub(1);
        let (fg, bg) = (self.g.normal, self.g.bg);
        put(&mut self.rows[self.y][..end], 2, text, fg, bg, false);
        self.y += 1;
    }

    fn mistake(&mut self, first: &PanelViewError, more: usize) {
        let c = self.g.dim;
        let more = if more > 0 { format!("+{more}") } else { String::new() };
        let right = (!more.is_empty()).then_some((more.as_str(), c));
        let room = self.w.saturating_sub(3 + right.map_or(0, |(t, _)| width(t) + 1));
        self.line(&[(&first.short(room), c, false)], right, None);
    }

    fn dim(&mut self, text: &str) {
        let c = self.g.dim;
        self.line(&[(text, c, false)], None, None);
    }
}

fn title(l: &mut Lines, s: &Spec) {
    let g = l.g;
    let w = l.w;
    let name = s.view.title.as_str();
    let count = count(s);
    let hint = format!(" {}", s.hint);
    let hint_at = w.saturating_sub(width(&hint) + 1);
    let bg = g.bg;
    let row = &mut l.rows[0];
    let mut x = 2;
    if s.folded {
        x = put(row, x, "▸ ", g.dim, bg, false);
    }
    x = put(row, x, &fit(name, hint_at.saturating_sub(x + 1)), g.strong, bg, true);
    let room = hint_at.saturating_sub(x + 4);
    if room > 0 && !count.is_empty() {
        x = put(row, x, "  ", g.dim, bg, false);
        x = put(row, x, &fit(&count, room), g.dim, bg, false);
    }
    for cell in row.iter_mut().take(hint_at).skip(x + 1) {
        *cell = Cell { text: "─".into(), ..blank(g.bar, bg) };
    }
    if !s.hint.is_empty() && hint_at > x {
        put(row, hint_at, &hint, g.dim, bg, false);
    }
    l.hits.push((0, Hit::Panel));
    l.y = 1;
}

fn glyph(st: Status) -> &'static str {
    match st {
        Status::Done => "✓",
        Status::Active => "●",
        Status::Failed => "✗",
        Status::Blocked => "–",
        Status::Pending | Status::Unknown => "○",
    }
}

fn colors(st: Status, g: Greys, linked: bool) -> (Rgb, Rgb) {
    if linked {
        return (g.strong, g.strong);
    }
    match st {
        Status::Done => (g.dim, g.dim),
        Status::Active | Status::Failed => (g.normal, g.normal),
        Status::Pending | Status::Unknown | Status::Blocked => (g.dim, g.normal),
    }
}

fn note_of(wf: &Workflow, rows: &[haetty_cc::workflow::Row], at: usize) -> String {
    let row = rows[at];
    let step = &wf.steps[row.index];
    let number = |id: &str| rows.iter().position(|r| wf.steps[r.index].id == id).map(|i| i + 1);
    let open = step.status == Status::Blocked;
    let mut numbers: Vec<usize> = step
        .depends_on
        .iter()
        .filter(|d| {
            let done = wf.step(d).is_some_and(|x| x.status == Status::Done);
            let parent = row.parent.is_some_and(|p| wf.steps[rows[p].index].id == **d);
            if open {
                !done
            } else {
                !parent
            }
        })
        .filter_map(|d| number(d))
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    let listed: Vec<String> = numbers.iter().map(usize::to_string).collect();
    match (listed.is_empty(), open) {
        (true, _) => String::new(),
        (false, true) => format!("blocked by {}", listed.join(", ")),
        (false, false) => format!("after {}", listed.join(", ")),
    }
}

fn workflow(l: &mut Lines, s: &Spec, d: &Snap) {
    let g = l.g;
    let wf = &d.workflow;
    if wf.steps.is_empty() {
        l.dim(NO_WORKFLOW);
        return;
    }
    if let Some(goal) = s.goal.filter(|t| !t.is_empty()) {
        l.line(&[(goal, g.normal, false)], None, None);
    }
    let rows = wf.tree();
    let total = rows.len();
    for (at, row) in rows.iter().enumerate() {
        let left = l.room();
        if left == 0 {
            break;
        }
        if left == 1 && at + 1 < total {
            l.dim(&format!("+ {} more", total - at));
            break;
        }
        let st = &wf.steps[row.index];
        let linked = s.mark.is_some_and(|m| link_of(wf, st) == Some(m));
        let (gc, tc) = colors(st.status, g, linked);
        let tree = match row.depth {
            0 => String::new(),
            n => {
                let sibling = rows[at + 1..].iter().find(|r| r.depth <= n).is_some_and(|r| r.depth == n);
                format!("{}{}", "  ".repeat((n - 1).min(4)), if sibling { "├ " } else { "└ " })
            }
        };
        let num = format!("{:<3}", at + 1);
        let note = note_of(wf, &rows, at);
        let right = (!note.is_empty()).then_some((note.as_str(), g.dim));
        l.line(
            &[
                (&num, g.dim, false),
                (&tree, g.dim, false),
                (glyph(st.status), gc, false),
                (" ", g.dim, false),
                (&st.title, tc, false),
            ],
            right,
            Some(Hit::Step(st.id.clone())),
        );
    }
}

fn todo_line(l: &mut Lines, t: &Todo, linked: bool) {
    let g = l.g;
    let (mark, mc, tc) = match t.status {
        Status::Done => ("[x]", g.dim, g.dim),
        Status::Active => (" ● ", g.normal, g.normal),
        _ => ("[ ]", g.normal, g.normal),
    };
    let (mc, tc) = if linked { (g.strong, g.strong) } else { (mc, tc) };
    l.line(&[(mark, mc, false), (" ", g.dim, false), (&t.content, tc, false)], None, Some(Hit::Step(t.id.clone())));
}

fn todo(l: &mut Lines, s: &Spec, d: &Snap) {
    if d.todos.is_empty() {
        l.dim(NO_TODO);
        return;
    }
    let total = d.todos.len();
    for (at, t) in d.todos.iter().enumerate() {
        let left = l.room();
        if left == 0 {
            break;
        }
        if left == 1 && at + 1 < total {
            l.dim(&format!("+ {} more", total - at));
            break;
        }
        let linked = s.mark.is_some_and(|m| d.workflow.step(&t.id).and_then(|x| link_of(&d.workflow, x)) == Some(m));
        todo_line(l, t, linked);
    }
}

fn shown<'f>(l: &mut Lines, s: &Spec<'f>) -> Option<&'f [String]> {
    match s.file {
        None | Some(FileText::Notes(_)) => l.dim(READING),
        Some(FileText::Problem(p)) => l.dim(p.line()),
        Some(FileText::Lines(t)) if t.is_empty() => l.dim(EMPTY_FILE),
        Some(FileText::Lines(t)) => {
            let from = s.scroll.min(paneltext::max_scroll(t.len(), l.room()));
            return Some(&t[from..]);
        }
    }
    None
}

fn tail(l: &mut Lines, s: &Spec) {
    let Some(FileText::Lines(t)) = s.file else {
        shown(l, s);
        return;
    };
    let last = l.rows.len().saturating_sub(1);
    let room = paneltext::tail_room(l.room());
    let with_time = l.room() > room;
    if t.is_empty() {
        l.dim(EMPTY_FILE);
    }
    let most = paneltext::max_scroll(t.len(), room);
    for text in t.iter().skip(most - s.scroll.min(most)).take(room) {
        let c = l.g.normal;
        l.line(&[(text.as_str(), c, false)], None, None);
    }
    if with_time {
        l.y = last;
        l.dim(&format!("read {} · {READ_AGAIN}", crate::fleetview::clock(s.read_ms)));
    }
}

fn notes(l: &mut Lines, s: &Spec) {
    let Some(FileText::Notes(n)) = s.file else {
        if matches!(s.file, Some(FileText::Problem(_))) {
            shown(l, s);
        } else {
            l.dim(READING);
        }
        return;
    };
    if n.is_empty() {
        l.dim(EMPTY_FILE);
    }
    let room = l.room();
    for (pad, text, look) in n.rows_from(s.scroll.min(paneltext::max_scroll(n.len(), room))).take(room) {
        let (c, bold) = match look {
            Look::Plain => (l.g.normal, false),
            Look::Dim => (l.g.dim, false),
            Look::Heading => (l.g.strong, true),
        };
        l.line(&[(&" ".repeat(pad), c, false), (text, c, bold)], None, None);
    }
}

fn diagram(l: &mut Lines, s: &Spec) {
    for text in shown(l, s).unwrap_or_default() {
        l.verbatim(text);
    }
}

fn todo_file(l: &mut Lines, s: &Spec) {
    let g = l.g;
    for text in shown(l, s).unwrap_or_default() {
        let c = match paneltext::mark_of(text) {
            Mark::Done => g.dim,
            Mark::Open | Mark::Plain => g.normal,
        };
        l.line(&[(text.as_str(), c, false)], None, None);
    }
}

fn program_cell(c: &Cell, g: Greys, dimmed: bool) -> Cell {
    let fg = if dimmed && !c.text.trim().is_empty() { g.dim } else { c.fg.unwrap_or(g.normal) };
    Cell { fg: Some(fg), bg: Some(c.bg.unwrap_or(g.bg)), ..c.clone() }
}

pub fn program_cells(snap: &Snapshot, y: u16, w: usize, g: Greys, dimmed: bool) -> Vec<(usize, Cell)> {
    let end = w.saturating_sub(1);
    (0..snap.cols)
        .map(|x| (2 + usize::from(x), snap.cell(x, y)))
        .take_while(|(at, c)| *at < end && c.is_some())
        .filter_map(|(at, c)| {
            let c = c?;
            let cut = c.width == Width::Wide && at + 1 >= end;
            Some((at, if cut { blank(g.normal, g.bg) } else { program_cell(c, g, dimmed) }))
        })
        .collect()
}

fn program(l: &mut Lines, s: &Spec) {
    let Some(p) = &s.prog else { return };
    let g = l.g;
    let end = l.w.saturating_sub(1);
    if let Some(snap) = p.screen {
        for y in 0..snap.rows {
            let Some(row) = l.rows.get_mut(l.y + usize::from(y)) else { break };
            for (at, c) in program_cells(snap, y, l.w, g, p.dimmed) {
                row[at] = c;
            }
        }
    }
    let Some(text) = p.notice.as_deref() else { return };
    if p.screen.is_none() {
        l.dim(text);
        return;
    }
    let room = l.y < l.rows.len();
    if let Some(row) = l.rows.last_mut().filter(|_| room) {
        for c in row.iter_mut().skip(1) {
            *c = blank(g.dim, g.bg);
        }
        let shown = fit(text, end.saturating_sub(2));
        put(row, 2, &shown, g.dim, g.bg, false);
    }
}

fn usage(l: &mut Lines, s: &Spec, series: &[Series], samples: u32) {
    let g = l.g;
    let now = |info| series.iter().filter_map(move |x| x.value(info).map(|v| (*x, v)));
    let Some((info, rings)) = s.usage.filter(|(info, _)| now(info).next().is_some()) else { return l.dim(NO_USAGE) };
    let fixed = LABEL_W + 1 + 1 + VALUE_W;
    let room = l.w.saturating_sub(3);
    let resets = series.iter().any(|x| x.may_reset()) && room >= fixed + CURVE_LEAST + 1 + RESET_W;
    let cells = room.saturating_sub(fixed + if resets { 1 + RESET_W } else { 0 });
    for (x, v) in now(info) {
        let kept = rings.map(|r| r.last(x, samples)).unwrap_or_default();
        let top = if x.is_share() { 100.0 } else { kept.iter().copied().fold(0.0, f32::max) };
        let (shown, colour) = if x.is_share() { (pct(v), level_color(v, g)) } else { (format!("${v:.2}"), g.normal) };
        let reset = x.resets(info).filter(|_| resets).map(|t| format!(" {t}")).unwrap_or_default();
        l.line(
            &[
                (&format!("{:<LABEL_W$} ", x.label()), g.dim, false),
                (&spark(&kept, top, cells), g.normal, false),
                (&format!(" {shown:>VALUE_W$}"), colour, false),
                (&reset, g.dim, false),
            ],
            None,
            None,
        );
    }
}

fn select(l: &mut Lines, at: usize) {
    let g = l.g;
    let Some((y, _)) = l.hits.get(at) else { return };
    let row = &mut l.rows[*y];
    for c in row.iter_mut().skip(2) {
        if !c.text.is_empty() && c.text != " " {
            c.fg = Some(g.normal);
        }
    }
    if let Some(c) = row.get_mut(1) {
        *c = Cell { text: "›".into(), ..blank(g.normal, g.bg) };
    }
}

pub fn rows(s: &Spec, w: usize, n: usize, g: Greys) -> Drawn {
    let mut l = Lines::new(w, n, g);
    if w < 12 || n == 0 {
        return (l.rows, l.hits);
    }
    title(&mut l, s);
    if !s.folded {
        if let Some((first, more)) = &s.view.mistake {
            l.mistake(first, *more);
        }
        match (&s.view.content, s.data, s.remote) {
            (Content::Faulty { first, more, .. }, _, _) => l.mistake(first, *more),
            (Content::Program { .. }, _, _) => program(&mut l, s),
            (Content::Usage { series, samples }, _, _) => usage(&mut l, s, series, *samples),
            (_, _, true) => l.dim(REMOTE_LINE),
            (Content::Workflow, Some(d), _) => workflow(&mut l, s, d),
            (Content::Workflow, None, _) => l.dim(NO_WORKFLOW),
            (Content::Todo { file: None }, Some(d), _) => todo(&mut l, s, d),
            (Content::Todo { file: None }, None, _) => l.dim(NO_TODO),
            (Content::Todo { file: Some(_) }, _, _) => todo_file(&mut l, s),
            (Content::Tail { .. }, _, _) => tail(&mut l, s),
            (Content::Notes { .. }, _, _) => notes(&mut l, s),
            (Content::Diagram { file: Some(_) }, _, _) => diagram(&mut l, s),
            (Content::Diagram { file: None }, _, _) => l.dim(NO_DIAGRAM),
        }
    }
    if let Some(at) = s.selected {
        let last = l.hits.len().saturating_sub(1);
        select(&mut l, at.min(last));
    }
    (l.rows, l.hits)
}

pub fn split_row(w: usize, g: Greys) -> Vec<Cell> {
    let mut row = vec![Cell { text: "─".into(), ..blank(g.bar, g.bg) }; w];
    if let Some(c) = row.first_mut() {
        c.text = "├".into();
    }
    row
}

pub fn assemble(
    mut top: Vec<Vec<Cell>>,
    mut hits: Vec<(usize, Hit)>,
    panel: Option<Drawn>,
    w: usize,
    g: Greys,
) -> Drawn {
    let Some((rows, panel_hits)) = panel else { return (top, hits) };
    top.push(split_row(w, g));
    let at = top.len();
    hits.extend(panel_hits.into_iter().map(|(y, h)| (y + at, h)));
    top.extend(rows);
    (top, hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panelview::Registry;
    use haetty_cc::workflow::Goal;

    fn greys() -> Greys {
        let mut p = [Rgb { r: 0, g: 0, b: 0 }; 16];
        p[3] = Rgb { r: 200, g: 120, b: 0 };
        p[9] = Rgb { r: 255, g: 60, b: 60 };
        Greys::new(Rgb { r: 206, g: 206, b: 206 }, Rgb { r: 20, g: 20, b: 20 }, &p)
    }

    fn text(rows: &[Vec<Cell>]) -> Vec<String> {
        rows.iter()
            .map(|r| {
                let line: String = r.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect();
                line.trim_end().to_string()
            })
            .collect()
    }

    fn step(id: &str, title: &str, st: Status, deps: &[&str], agent: Option<&str>, inferred: bool) -> Step {
        Step {
            id: id.into(),
            title: title.into(),
            detail: String::new(),
            active_form: String::new(),
            status: st,
            depends_on: deps.iter().map(|d| d.to_string()).collect(),
            agent: agent.map(String::from),
            inferred,
        }
    }

    fn snap(steps: Vec<Step>) -> Snap {
        Snap {
            workflow: Workflow {
                goal: Some(Goal { text: "g".into(), source: haetty_cc::workflow::GoalSource::Prompt }),
                steps,
                source: Some(haetty_cc::workflow::Source::Tasks),
            },
            ..Snap::default()
        }
    }

    fn view(name: &str) -> View {
        Registry::default().get(name).cloned().unwrap()
    }

    fn spec<'a>(v: &'a View, d: Option<&'a Snap>, folded: bool) -> Spec<'a> {
        Spec {
            view: v,
            data: d,
            goal: Some("Ship it"),
            remote: false,
            folded,
            hint: "Ctrl+Shift+J",
            selected: None,
            mark: None,
            file: None,
            read_ms: 0,
            scroll: 0,
            prog: None,
            usage: None,
        }
    }

    fn tail_view() -> View {
        crate::panelview::tail_registry().get("log").cloned().unwrap()
    }

    fn tail_rows(read: Option<&FileText>, scroll: usize, n: usize) -> Vec<String> {
        let v = tail_view();
        let s = Spec { file: read, read_ms: 50_520_000, scroll, ..spec(&v, None, false) };
        text(&rows(&s, 42, n, greys()).0)
    }

    #[test]
    fn a_tail_shows_the_newest_lines_above_the_time_it_was_read() {
        let of = |n: usize| FileText::Lines((1..=n).map(|i| format!("line {i}")).collect());
        let five = of(5);
        let last = "│ read 14:02 UTC · Enter to read again";
        let at = |scroll| tail_rows(Some(&five), scroll, 5);
        assert!(at(0)[0].contains("Test log  ~/test.log"), "{:?}", at(0));
        assert_eq!(at(0)[1..], ["│ line 3", "│ line 4", "│ line 5", last]);
        assert_eq!(at(1)[1..], ["│ line 2", "│ line 3", "│ line 4", last]);
        assert_eq!(at(99)[1..], ["│ line 1", "│ line 2", "│ line 3", last]);
        assert_eq!(tail_rows(Some(&of(1)), 0, 5)[1..], ["│ line 1", "│", "│", last]);
        assert_eq!(tail_rows(Some(&of(0)), 0, 4)[1..], ["│ the file is empty", "│", last]);
        assert_eq!(tail_rows(Some(&five), 0, 2)[1..], ["│ line 5"]);
        assert_eq!(tail_rows(Some(&five), 0, 1).len(), 1);
    }

    #[test]
    fn a_tail_without_its_text_is_one_line() {
        let missing = FileText::Problem(paneltext::Problem::Missing);
        assert_eq!(tail_rows(Some(&missing), 0, 4)[1..], ["│ file not found", "│", "│"]);
        assert_eq!(tail_rows(None, 0, 4)[1..], ["│ reading the file", "│", "│"]);
        assert!(!is_empty(&tail_view(), None), "its text comes after the first frame, which decides the fold");
    }

    #[test]
    fn a_tail_has_no_colour_of_its_own_and_cuts_long_lines() {
        let g = greys();
        let v = tail_view();
        let t = FileText::Lines(vec!["test result: FAILED ".repeat(4), "- [x] done".into()]);
        let s = Spec { file: Some(&t), ..spec(&v, None, false) };
        let (rows, hits) = rows(&s, 42, 5, g);
        for (y, c) in [(1, g.normal), (2, g.normal), (4, g.dim)] {
            let seen = rows[y].iter().skip(2).filter(|x| !x.text.trim().is_empty());
            assert!(
                seen.clone().count() > 0 && seen.clone().all(|x| x.fg == Some(c) && x.flags == blank(c, g.bg).flags),
                "row {y}"
            );
        }
        assert!(text(&rows)[1].ends_with('…'));
        assert!(hits.iter().all(|(y, _)| *y == 0));
    }

    fn notes_rows(read: Option<&FileText>, scroll: usize, n: usize) -> Vec<Vec<Cell>> {
        let v = crate::panelview::notes_registry().get("n").unwrap().clone();
        rows(&Spec { file: read, scroll, ..spec(&v, None, false) }, 24, n, greys()).0
    }

    fn notes_of(text: &str, wrap: bool) -> FileText {
        let mut n = crate::panelnotes::Notes::of(&paneltext::lines(text));
        n.lay(text_cols(24), wrap);
        FileText::Notes(n)
    }

    #[test]
    fn notes_wrap_to_the_panel_and_scroll_from_their_top() {
        let read = notes_of("# Plan\n- one two three four five\n\n- [x] done", true);
        let at = |scroll, n| text(&notes_rows(Some(&read), scroll, n))[1..].to_vec();
        assert_eq!(at(0, 6), ["│ # Plan", "│ · one two three four", "│   five", "│", "│ - [x] done"]);
        assert_eq!(at(1, 3), ["│ · one two three four", "│   five"]);
        assert_eq!(at(99, 3), ["│", "│ - [x] done"]);
        let cut = notes_of("- one two three four five", false);
        assert_eq!(text(&notes_rows(Some(&cut), 0, 3))[1..], ["│ · one two three four…", "│"]);
    }

    #[test]
    fn notes_are_grey_only_and_a_heading_is_bold() {
        let g = greys();
        let read = notes_of("# a\nb\n> c", true);
        let drawn = notes_rows(Some(&read), 0, 4);
        for (y, c, bold) in [(1, g.strong, true), (2, g.normal, false), (3, g.dim, false)] {
            let flags = if bold { haetty_core::CellFlags(haetty_core::CellFlags::BOLD) } else { blank(c, g.bg).flags };
            let seen: Vec<&Cell> = drawn[y].iter().skip(2).filter(|x| !x.text.trim().is_empty()).collect();
            assert!(!seen.is_empty() && seen.iter().all(|x| x.fg == Some(c) && x.flags == flags), "row {y}");
        }
    }

    #[test]
    fn notes_without_their_text_are_one_line() {
        let line = |read: Option<&FileText>| text(&notes_rows(read, 0, 3))[1..].to_vec();
        assert_eq!(line(None), ["│ reading the file", "│"]);
        assert_eq!(line(Some(&FileText::Problem(paneltext::Problem::Missing))), ["│ file not found", "│"]);
        assert_eq!(line(Some(&FileText::Lines(vec!["old".into()]))), ["│ reading the file", "│"]);
        assert_eq!(line(Some(&notes_of("", true))), ["│ the file is empty", "│"]);
    }

    fn usage_view(series: &str) -> View {
        let content = Content::Usage { series: Series::list(series).unwrap(), samples: 120 };
        View { name: "u".into(), title: "Usage".into(), hidden: false, content, mistake: None }
    }

    fn usage_info(five: f32, context: f32, cost: f64) -> ClaudeInfo {
        let limit = haetty_proto::wire::Limit { name: "five_hour".into(), used_pct: five, resets_at: Some(52_200) };
        ClaudeInfo { context_pct: Some(context), cost_usd: Some(cost), limits: vec![limit], ..ClaudeInfo::default() }
    }

    #[test]
    fn a_usage_view_is_one_line_per_series() {
        let mut rings = Rings::default();
        for (five, context, cost) in [(0.0, 50.0, 2.0), (50.0, 100.0, 4.0)] {
            rings.offer(&usage_info(five, context, cost), false);
        }
        let now = usage_info(50.0, 100.0, 4.0);
        let v = usage_view("cost, five-hour, seven-day, context");
        let s = Spec { usage: Some((&now, Some(&rings))), ..spec(&v, None, false) };
        let at = |w| text(&rows(&s, w, 6, greys()).0)[1..].to_vec();
        assert_eq!(
            at(42),
            [
                "│ cost               ▄▇   $4.00",
                "│ 5h limit           ▁▄     50% 14:30 UTC",
                "│ context            ▄▇    100%",
                "│",
                "│",
            ]
        );
        assert_eq!(at(24)[..2], ["│ cost       ▄▇   $4.00", "│ 5h limit   ▁▄     50%"], "no room for the reset");
        assert_eq!(rows(&s, 42, 3, greys()).0.len(), 3, "a short panel cuts the last series");
    }

    #[test]
    fn only_the_value_takes_the_accent_from_80() {
        let g = greys();
        let v = usage_view("context, cost");
        for (pct, want) in [(79.0, g.normal), (80.0, g.wait), (95.0, g.ask)] {
            let info = usage_info(1.0, pct, 120.0);
            let mut rings = Rings::default();
            rings.offer(&info, false);
            let (rows, hits) = rows(&Spec { usage: Some((&info, Some(&rings))), ..spec(&v, None, false) }, 42, 3, g);
            let colours = |y: usize| {
                let mut c: Vec<_> = rows[y].iter().skip(2).filter(|c| c.text.trim() != "").map(|c| c.fg).collect();
                c.dedup();
                c
            };
            let plain = if want == g.normal { vec![] } else { vec![Some(want)] };
            assert_eq!(colours(1), [vec![Some(g.dim), Some(g.normal)], plain].concat(), "{pct}");
            assert_eq!(colours(2), [Some(g.dim), Some(g.normal)], "a cost is no share");
            assert_eq!(hits.len(), 1, "only the title is clicked");
        }
    }

    #[test]
    fn a_remote_tab_shows_its_usage() {
        let info = usage_info(12.0, 42.0, 1.0);
        let v = usage_view("context");
        let s = Spec { remote: true, usage: Some((&info, None)), ..spec(&v, None, false) };
        let t = text(&rows(&s, 42, 3, greys()).0);
        assert!(!t[0].contains("remote") && !t[0].contains("none"), "{t:?}");
        assert!(t[1].starts_with("│ context") && t[1].ends_with("42%"), "{t:?}");
    }

    #[test]
    fn no_usage_yet_is_one_dim_line_and_never_folds() {
        let v = usage_view("seven-day");
        let info = usage_info(12.0, 42.0, 1.0);
        for usage in [None, Some((&info, None))] {
            let (rows, _) = rows(&Spec { usage, ..spec(&v, None, false) }, 42, 3, greys());
            assert_eq!(text(&rows)[1..], ["│ no usage yet", "│"]);
            assert_eq!(rows[1][2].fg, Some(greys().dim));
        }
        assert!(!is_empty(&v, None));
    }

    #[test]
    fn a_workflow_is_a_goal_and_numbered_steps_with_notes() {
        let d = snap(vec![
            step("1", "Read", Status::Done, &[], None, false),
            step("2", "Write", Status::Active, &[], None, false),
            step("3", "Check", Status::Pending, &["2"], None, false),
            step("4", "Ship", Status::Blocked, &["2", "3"], None, false),
        ]);
        let v = view("workflow");
        let (rows, hits) = rows(&spec(&v, Some(&d), false), 40, 8, greys());
        let t = text(&rows);
        assert!(t[0].starts_with("│ Workflow  1 of 4 ─") && t[0].ends_with(" Ctrl+Shift+J"), "{}", t[0]);
        assert_eq!(t[0].chars().count(), 39);
        assert_eq!(t[1], "│ Ship it");
        assert_eq!(t[2], "│ 1  ✓ Read");
        assert_eq!(t[3], "│ 2  ● Write");
        assert_eq!(t[4], "│ 3  └ ○ Check");
        assert!(t[5].starts_with("│ 4    └ – Ship") && t[5].ends_with("blocked by 2, 3"), "{}", t[5]);
        assert_eq!(t[6], "│");
        assert_eq!(hits.len(), 5);
        assert_eq!(hits[0], (0, Hit::Panel));
    }

    #[test]
    fn a_folded_panel_is_its_title_row_with_a_count() {
        let d = snap(vec![
            step("1", "Read", Status::Done, &[], None, false),
            step("2", "x", Status::Active, &[], None, false),
        ]);
        let v = view("workflow");
        let (rows, hits) = rows(&spec(&v, Some(&d), true), 44, 1, greys());
        let t = text(&rows);
        assert!(t[0].starts_with("│ ▸ Workflow  2 steps ─") && t[0].ends_with(" Ctrl+Shift+J"), "{}", t[0]);
        assert_eq!(hits, [(0, Hit::Panel)]);
        let (rows, _) = rows_of(&spec(&v, None, true), 44, 1);
        assert!(text(&rows)[0].starts_with("│ ▸ Workflow  none ─"));
    }

    fn rows_of(s: &Spec, w: usize, n: usize) -> (Vec<Vec<Cell>>, Vec<(usize, Hit)>) {
        rows(s, w, n, greys())
    }

    #[test]
    fn what_does_not_fit_is_counted_and_nothing_is_empty() {
        let steps: Vec<Step> =
            (1..=9).map(|i| step(&i.to_string(), &format!("s{i}"), Status::Pending, &[], None, false)).collect();
        let d = snap(steps);
        let v = view("workflow");
        let (rows, _) = rows_of(&spec(&v, Some(&d), false), 40, 5);
        let t = text(&rows);
        assert_eq!(t.len(), 5);
        assert_eq!(t[4], "│ + 7 more");
        let (rows, _) = rows_of(&spec(&v, None, false), 40, 3);
        assert_eq!(text(&rows)[1], "│ no workflow in this tab");
        let mut remote = spec(&v, Some(&d), false);
        remote.remote = true;
        let (rows, _) = rows_of(&remote, 40, 3);
        let t = text(&rows);
        assert!(t[0].contains("remote") && t[1] == "│ remote: not shown", "{t:?}");
    }

    #[test]
    fn a_mistake_is_one_dim_line_in_place_of_the_content_or_above_it() {
        let d = snap(vec![step("1", "a", Status::Active, &[], None, false)]);
        let read = |lines: &[(&str, &str)]| {
            crate::panelview::parse(&crate::panelview::UserFile::of(lines)).get("workflow").cloned().unwrap()
        };
        let (drawn, plain_hits) = rows_of(&spec(&view("workflow"), Some(&d), false), 42, 5);
        let plain = text(&drawn);
        let soft = read(&[("panel-view.workflow.hidden", "maybe")]);
        let (drawn, hits) = rows_of(&spec(&soft, Some(&d), false), 42, 5);
        let t = text(&drawn);
        assert_eq!(t.len(), plain.len(), "the height stays");
        assert_eq!(t[0], plain[0], "the title row stays");
        assert_eq!(t[1], "│ hidden is true or false, not \"maybe\"");
        assert_eq!(t[2..], plain[1..4], "the content starts one row lower");
        let lower: Vec<_> = plain_hits.into_iter().map(|(y, h)| (y + usize::from(h != Hit::Panel), h)).collect();
        assert_eq!(hits, lower, "a click still finds its step");
        assert!(hits.iter().any(|(_, h)| *h == Hit::Step("1".into())), "{hits:?}");
        let g = greys();
        assert!(drawn[1][2..].iter().filter(|c| !c.text.trim().is_empty()).all(|c| c.fg == Some(g.dim)));
        let three = read(&[
            ("panel-view.workflow.hidden", "perhaps"),
            ("panel-view.workflow.size", "3"),
            ("panel-view.workflow.kind", "program"),
        ]);
        let (drawn, hits) = rows_of(&spec(&three, Some(&d), false), 42, 5);
        let t = text(&drawn);
        assert!(t[0].starts_with("│ Workflow  error ─"), "{}", t[0]);
        assert_eq!(t[1], format!("│ {:<36} +2", "kind cannot change: it is built in"));
        assert_eq!(t[2..], ["│", "│", "│"]);
        assert_eq!(hits, [(0, Hit::Panel)]);
        let mut remote = spec(&soft, Some(&d), false);
        remote.remote = true;
        let t = text(&rows_of(&remote, 42, 5).0);
        assert_eq!(t[1..3], ["│ hidden is true or false, not \"maybe\"", "│ remote: not shown"]);
        assert!(!is_empty(&three, Some(&d)) && !is_empty(&three, None));
        assert!(!is_empty(&soft, Some(&d)) && is_empty(&soft, None));
    }

    #[test]
    fn a_program_runs_below_the_line_of_its_mistake() {
        let lines = [("panel-view.p.kind", "program"), ("panel-view.p.command", "pattern"), ("panel-view.p.fps", "x")];
        let v = crate::panelview::parse(&crate::panelview::UserFile::of(&lines)).get("p").cloned().unwrap();
        assert_eq!(v.mistake_rows(), 1);
        let snap = screen(&["hello", "world"]);
        let draw = ProgDraw { screen: Some(&snap), notice: None, dimmed: false };
        let t = text(&rows_of(&program_spec(&v, draw), 42, 4).0);
        assert_eq!(t[1..], ["│ fps is a number from 1 to 30, not \"x\"", "│ hello", "│ world"]);
    }

    #[test]
    fn exact_links_win_over_inferred_ones() {
        let exact = snap(vec![
            step("1", "a", Status::Active, &[], Some("ag1"), false),
            step("2", "b", Status::Active, &[], Some("ag2"), true),
        ]);
        assert_eq!(agent_of_step(&exact, "1"), Some("ag1"));
        assert_eq!(agent_of_step(&exact, "2"), None);
        let inferred = snap(vec![step("2", "b", Status::Active, &[], Some("ag2"), true)]);
        assert_eq!(agent_of_step(&inferred, "2"), Some("ag2"));
        assert_eq!(agent_of_step(&inferred, "9"), None);
    }

    #[test]
    fn a_marked_agent_draws_its_step_in_the_strong_grey_and_a_selection_gets_its_mark() {
        let d = snap(vec![
            step("1", "a", Status::Active, &[], Some("ag1"), false),
            step("2", "b", Status::Done, &[], None, false),
        ]);
        let v = view("workflow");
        let g = greys();
        let mut s = spec(&v, Some(&d), false);
        let plain = rows(&s, 40, 5, g).0;
        s.mark = Some("ag1");
        s.selected = Some(2);
        let (marked, _) = rows(&s, 40, 5, g);
        let strong = |rows: &[Vec<Cell>], y: usize| rows[y].iter().filter(|c| c.fg == Some(g.strong)).count();
        assert_eq!(strong(&plain, 2), 0);
        assert!(strong(&marked, 2) > 0);
        assert_eq!(marked[3][1].text, "›");
        assert_eq!(plain[3][1].text, "");
    }

    #[test]
    fn the_todo_list_is_flat_with_its_own_count() {
        let todos = vec![
            Todo { id: "a".into(), content: "Read".into(), status: Status::Done, active_form: String::new() },
            Todo { id: "b".into(), content: "Write".into(), status: Status::Active, active_form: String::new() },
            Todo { id: "c".into(), content: "Check".into(), status: Status::Pending, active_form: String::new() },
        ];
        let d = Snap { todos, ..Snap::default() };
        let v = view("todo");
        let (rows, hits) = rows_of(&spec(&v, Some(&d), false), 40, 6);
        let t = text(&rows);
        assert!(t[0].starts_with("│ To-do  1 of 3 ─"), "{}", t[0]);
        assert_eq!(&t[1..4], ["│ [x] Read", "│  ●  Write", "│ [ ] Check"]);
        assert_eq!(hits.len(), 4);
        assert!(is_empty(&v, Some(&Snap::default())) && !is_empty(&v, Some(&d)));
    }

    #[test]
    fn assembling_adds_the_split_row_and_moves_the_hits() {
        let g = greys();
        let top = vec![vec![blank(g.normal, g.bg); 20]; 3];
        let v = view("workflow");
        let panel = rows(&spec(&v, None, true), 20, 1, g);
        let (all, hits) = assemble(top, vec![(1, Hit::Sessions)], Some(panel), 20, g);
        let t = text(&all);
        assert_eq!(t.len(), 5);
        assert_eq!(t[3], format!("├{}", "─".repeat(19)));
        assert_eq!(hits, [(1, Hit::Sessions), (4, Hit::Panel)]);
    }

    fn program_view() -> View {
        let file = crate::panelview::UserFile::of(&[
            ("panel-view.video.kind", "program"),
            ("panel-view.video.command", "testpicture 30"),
            ("panel-view.video.fps", "30"),
        ]);
        crate::panelview::parse(&file).get("video").cloned().unwrap()
    }

    fn screen(lines: &[&str]) -> Snapshot {
        let cols = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as u16;
        let mut cells = vec![];
        for l in lines {
            let mut chars = l.chars();
            for _ in 0..cols {
                let ch = chars.next().map_or(String::new(), |c| c.to_string());
                cells.push(Cell { text: ch, ..Cell::default() });
            }
        }
        Snapshot { cols, rows: lines.len() as u16, cells, ..Snapshot::default() }
    }

    fn program_spec<'a>(v: &'a View, prog: ProgDraw<'a>) -> Spec<'a> {
        Spec { prog: Some(prog), ..spec(v, None, false) }
    }

    #[test]
    fn a_program_view_copies_the_last_frame_into_the_body_from_column_two() {
        let g = greys();
        let v = program_view();
        let snap = screen(&["ab  O", "|   |"]);
        let draw = ProgDraw { screen: Some(&snap), notice: None, dimmed: false };
        let (rows, hits) = rows_of(&program_spec(&v, draw), 40, 5);
        let t = text(&rows);
        assert!(t[0].starts_with("│ video  30 fps"), "{}", t[0]);
        assert_eq!(&t[1..3], ["│ ab  O", "│ |   |"]);
        assert_eq!(t[3], "│");
        assert_eq!(hits, [(0, Hit::Panel)]);
        assert_eq!(rows[1][2].fg, Some(g.normal), "a cell the program left uncoloured takes the normal grey");
        assert_eq!(rows[1][2].bg, Some(g.bg));
    }

    #[test]
    fn a_frame_wider_than_the_panel_is_cut_at_its_edge_and_a_wide_cell_never_straddles_it() {
        let v = program_view();
        let mut snap = screen(&["0123456789ab"]);
        let (rows, _) =
            rows_of(&program_spec(&v, ProgDraw { screen: Some(&snap), notice: None, dimmed: false }), 12, 3);
        assert_eq!(text(&rows)[1], "│ 012345678", "columns 2 to 10 of a panel 12 wide");
        snap.cells[8].width = haetty_core::Width::Wide;
        let (rows, _) =
            rows_of(&program_spec(&v, ProgDraw { screen: Some(&snap), notice: None, dimmed: false }), 12, 3);
        assert_eq!(text(&rows)[1], "│ 01234567");
    }

    #[test]
    fn an_ended_program_is_dimmed_and_says_so_on_the_last_row() {
        let g = greys();
        let v = program_view();
        let snap = screen(&["hello", "world"]);
        let notice = "ended (code 3) · Enter to run again".to_string();
        let draw = ProgDraw { screen: Some(&snap), notice: Some(notice.clone()), dimmed: true };
        let (rows, _) = rows_of(&program_spec(&v, draw), 40, 4);
        let t = text(&rows);
        assert_eq!(&t[1..3], ["│ hello", "│ world"]);
        assert_eq!(t[3], format!("│ {notice}"));
        assert_eq!(rows[1][2].fg, Some(g.dim));
        assert_eq!(rows[3][2].fg, Some(g.dim));
    }

    #[test]
    fn a_program_view_without_a_frame_shows_its_notice_on_the_first_body_row() {
        let v = program_view();
        let draw = ProgDraw { screen: None, notice: Some("run: testpicture 30 · Enter".into()), dimmed: false };
        let (rows, _) = rows_of(&program_spec(&v, draw), 40, 4);
        let t = text(&rows);
        assert_eq!(t[1], "│ run: testpicture 30 · Enter");
        assert_eq!(t[2], "│");
        let mut remote = program_spec(&v, ProgDraw { screen: None, notice: Some("x".into()), dimmed: false });
        remote.remote = true;
        assert_eq!(text(&rows_of(&remote, 40, 3).0)[1], "│ x", "the program runs on this machine whatever the tab is");
    }

    #[test]
    fn the_cells_of_a_frame_are_the_same_whether_the_panel_or_the_patch_places_them() {
        let g = greys();
        let snap = screen(&["abc", "de"]);
        let (rows, _) = rows_of(
            &program_spec(&program_view(), ProgDraw { screen: Some(&snap), notice: None, dimmed: false }),
            12,
            4,
        );
        for y in 0..2u16 {
            for (at, c) in program_cells(&snap, y, 12, g, false) {
                assert_eq!(rows[1 + usize::from(y)][at], c);
            }
        }
    }
}
