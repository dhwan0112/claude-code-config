use haetty_cc::workflow::{Status, Step, Todo, Workflow};
use haetty_core::{Cell, Rgb};

use crate::paneltail::Snap;
use crate::paneltext::{self, FileText, Mark};
use crate::panelview::{Content, View};
use crate::sidebar::Hit;
use crate::ui::{blank, fit, put, width, Greys};

pub const REMOTE_LINE: &str = "remote: not shown";
const NO_WORKFLOW: &str = "no workflow in this tab";
const NO_TODO: &str = "no to-do list in this tab";
const NO_DIAGRAM: &str = "panel-view.diagram.file = PATH names a file";
const NO_PROGRAM: &str = "program views are not built yet";
const READING: &str = "reading the file";
const EMPTY_FILE: &str = "the file is empty";

pub type Drawn = (Vec<Vec<Cell>>, Vec<(usize, Hit)>);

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
    pub scroll: usize,
}

pub fn is_empty(view: &View, data: Option<&Snap>) -> bool {
    match (&view.content, data) {
        (Content::Workflow, Some(d)) => d.workflow.steps.is_empty(),
        (Content::Todo { file: None }, Some(d)) => d.todos.is_empty(),
        (Content::Program { .. } | Content::Todo { file: Some(_) } | Content::Diagram { file: Some(_) }, _) => false,
        _ => true,
    }
}

fn done_of(statuses: impl Iterator<Item = Status>) -> (usize, usize) {
    statuses.fold((0, 0), |(done, all), s| (done + usize::from(s == Status::Done), all + 1))
}

pub fn count(s: &Spec) -> String {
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
        None => l.dim(READING),
        Some(FileText::Problem(p)) => l.dim(p.line()),
        Some(FileText::Lines(t)) if t.is_empty() => l.dim(EMPTY_FILE),
        Some(FileText::Lines(t)) => {
            let from = s.scroll.min(paneltext::max_scroll(t.len(), l.room()));
            return Some(&t[from..]);
        }
    }
    None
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
        match (&s.view.content, s.data, s.remote) {
            (_, _, true) => l.dim(REMOTE_LINE),
            (Content::Workflow, Some(d), _) => workflow(&mut l, s, d),
            (Content::Workflow, None, _) => l.dim(NO_WORKFLOW),
            (Content::Todo { file: None }, Some(d), _) => todo(&mut l, s, d),
            (Content::Todo { file: None }, None, _) => l.dim(NO_TODO),
            (Content::Todo { file: Some(_) }, _, _) => todo_file(&mut l, s),
            (Content::Diagram { file: Some(_) }, _, _) => diagram(&mut l, s),
            (Content::Diagram { file: None }, _, _) => l.dim(NO_DIAGRAM),
            (Content::Program { command, .. }, _, _) => l.dim(&format!("{}: {NO_PROGRAM}", command.shown())),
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
            scroll: 0,
        }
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
}
