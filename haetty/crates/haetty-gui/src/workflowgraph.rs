use haetty_cc::workflow::{Status, Workflow};
use haetty_core::Cell;

use crate::paneldraw::link_of;
use crate::ui::{blank, fit, put, width, Greys};

const LEFT: usize = 2;
const GAP: usize = 4;
const MIN_TEXT: usize = 9;
const MAX_TEXT: usize = 48;
const HEAD_ROWS: usize = 3;
const EXACT_MARK: &str = " »";
const INFERRED_MARK: &str = " ┄»";
const NOTHING: &str = "no workflow in this tab";
const KEYS: &str = "arrows move · Enter opens the agent record · Esc closes";

const L: u8 = 1;
const R: u8 = 2;
const U: u8 = 4;
const D: u8 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    None,
    Exact,
    Inferred,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub step: usize,
    pub col: usize,
    pub row: usize,
    pub x: usize,
    pub text: String,
    pub link: Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seg {
    pub x: usize,
    pub row: usize,
    pub ch: char,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    pub nodes: Vec<Placed>,
    pub segs: Vec<Seg>,
    pub height: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Default)]
pub struct GraphView {
    pub selected: Option<String>,
    pub scroll: usize,
}

struct Item {
    step: Option<usize>,
    col: usize,
    parents: Vec<usize>,
    row: usize,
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

fn junction(mask: u8) -> char {
    match mask {
        m if m == L | R => '─',
        m if m == U | D => '│',
        m if m == R | D => '┌',
        m if m == L | D => '┐',
        m if m == R | U => '└',
        m if m == L | U => '┘',
        m if m == L | R | D => '┬',
        m if m == L | R | U => '┴',
        m if m == U | D | R => '├',
        m if m == U | D | L => '┤',
        m if m == L | R | U | D => '┼',
        m if m & (U | D) != 0 => '│',
        _ => '─',
    }
}

fn depths(deps: &[Vec<usize>]) -> Vec<usize> {
    let n = deps.len();
    let mut depth = vec![0usize; n];
    for _ in 0..n {
        let mut changed = false;
        for i in 0..n {
            let d = deps[i].iter().map(|&j| depth[j] + 1).max().unwrap_or(0).min(n - 1);
            if d != depth[i] {
                depth[i] = d;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    depth
}

fn node_text(wf: &Workflow, i: usize, room: usize) -> (String, Link) {
    let step = &wf.steps[i];
    let link = match (link_of(wf, step), step.inferred) {
        (None, _) => Link::None,
        (Some(_), false) => Link::Exact,
        (Some(_), true) => Link::Inferred,
    };
    let mark = match link {
        Link::None => "",
        Link::Exact => EXACT_MARK,
        Link::Inferred => INFERRED_MARK,
    };
    let title_room = room.saturating_sub(width(mark) + 2);
    (format!("{} {}{mark}", glyph(step.status), fit(&step.title, title_room)), link)
}

fn natural(wf: &Workflow, i: usize) -> usize {
    width(&node_text(wf, i, usize::MAX / 4).0)
}

pub fn plan(wf: &Workflow, avail: usize) -> Layout {
    let n = wf.steps.len();
    if n == 0 {
        return Layout::default();
    }
    let deps: Vec<Vec<usize>> = wf
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut d: Vec<usize> = s
                .depends_on
                .iter()
                .filter_map(|id| wf.steps.iter().position(|x| x.id == *id))
                .filter(|j| *j != i)
                .collect();
            d.sort_unstable();
            d.dedup();
            d
        })
        .collect();
    let depth = depths(&deps);
    let cols = depth.iter().copied().max().unwrap_or(0) + 1;

    let mut items: Vec<Item> = (0..n).map(|i| Item { step: Some(i), col: depth[i], parents: vec![], row: 0 }).collect();
    let mut edges: Vec<(usize, usize)> = vec![];
    for i in 0..n {
        for &j in deps[i].iter().filter(|&&j| depth[j] < depth[i]) {
            let mut prev = j;
            for col in depth[j] + 1..depth[i] {
                items.push(Item { step: None, col, parents: vec![prev], row: 0 });
                edges.push((prev, items.len() - 1));
                prev = items.len() - 1;
            }
            items[i].parents.push(prev);
            edges.push((prev, i));
        }
    }

    for c in 0..cols {
        let mut ids: Vec<usize> = (0..items.len()).filter(|&k| items[k].col == c).collect();
        let want = |items: &[Item], k: usize| items[k].parents.iter().map(|&p| items[p].row).min().unwrap_or(0);
        ids.sort_by_key(|&k| want(&items, k));
        let mut free = 0;
        for k in ids {
            let row = want(&items, k).max(free);
            items[k].row = row;
            free = row + 1;
        }
    }

    let room = avail.saturating_sub(LEFT + cols + GAP * (cols - 1)) / cols;
    let cap = room.clamp(MIN_TEXT, MAX_TEXT);
    let mut text_w = vec![3usize; cols];
    for i in 0..n {
        let w = natural(wf, i).min(cap);
        text_w[depth[i]] = text_w[depth[i]].max(w);
    }
    let col_w: Vec<usize> = text_w.iter().map(|w| w + 1).collect();
    let mut x = vec![LEFT - 1; cols];
    for c in 1..cols {
        x[c] = x[c - 1] + col_w[c - 1] + GAP;
    }

    let mut nodes = vec![];
    let mut text_end = vec![0usize; items.len()];
    for (k, it) in items.iter().enumerate() {
        match it.step {
            Some(i) => {
                let (text, link) = node_text(wf, i, text_w[it.col]);
                text_end[k] = x[it.col] + 1 + width(&text);
                nodes.push(Placed { step: i, col: it.col, row: it.row, x: x[it.col] + 1, text, link });
            }
            None => text_end[k] = x[it.col] + col_w[it.col] - 1,
        }
    }

    let mut segs = vec![];
    let mut masks: std::collections::BTreeMap<(usize, usize), u8> = Default::default();
    for it in items.iter().filter(|it| it.step.is_none()) {
        segs.extend((x[it.col]..x[it.col] + col_w[it.col]).map(|xx| Seg { x: xx, row: it.row, ch: '─' }));
    }
    for &(a, b) in &edges {
        let c = items[a].col;
        let gx = x[c] + col_w[c] + 1;
        let (r1, r2) = (items[a].row, items[b].row);
        segs.extend((text_end[a] + 1..gx).map(|xx| Seg { x: xx, row: r1, ch: '─' }));
        segs.extend((gx + 1..x[c + 1]).map(|xx| Seg { x: xx, row: r2, ch: '─' }));
        let mut put_mask = |row: usize, m: u8| *masks.entry((gx, row)).or_insert(0) |= m;
        put_mask(r1, L);
        put_mask(r2, R);
        match r1.cmp(&r2) {
            std::cmp::Ordering::Less => {
                put_mask(r1, D);
                put_mask(r2, U);
                (r1 + 1..r2).for_each(|r| put_mask(r, U | D));
            }
            std::cmp::Ordering::Greater => {
                put_mask(r1, U);
                put_mask(r2, D);
                (r2 + 1..r1).for_each(|r| put_mask(r, U | D));
            }
            std::cmp::Ordering::Equal => {}
        }
    }
    segs.extend(masks.into_iter().map(|((xx, row), m)| Seg { x: xx, row, ch: junction(m) }));
    let height = items.iter().map(|it| it.row + 1).max().unwrap_or(0);
    Layout { nodes, segs, height }
}

pub fn start(wf: &Workflow) -> Option<usize> {
    wf.steps.iter().position(|s| s.status == Status::Active).or(if wf.steps.is_empty() { None } else { Some(0) })
}

pub fn step_move(layout: &Layout, wf: &Workflow, from: usize, dir: Dir) -> usize {
    let Some(me) = layout.nodes.iter().find(|p| p.step == from) else { return from };
    let near = |cands: Vec<&Placed>| {
        cands.into_iter().min_by_key(|p| (p.row.abs_diff(me.row), p.row)).map_or(from, |p| p.step)
    };
    match dir {
        Dir::Up => layout
            .nodes
            .iter()
            .filter(|p| p.col == me.col && p.row < me.row)
            .max_by_key(|p| p.row)
            .map_or(from, |p| p.step),
        Dir::Down => layout
            .nodes
            .iter()
            .filter(|p| p.col == me.col && p.row > me.row)
            .min_by_key(|p| p.row)
            .map_or(from, |p| p.step),
        Dir::Left | Dir::Right => {
            let id = &wf.steps[from].id;
            let linked = |p: &&Placed| {
                let other = &wf.steps[p.step];
                match dir {
                    Dir::Left => wf.steps[from].depends_on.contains(&other.id),
                    _ => other.depends_on.contains(id),
                }
            };
            let column = |p: &&Placed| match dir {
                Dir::Left => p.col < me.col,
                _ => p.col > me.col,
            };
            let connected: Vec<&Placed> = layout.nodes.iter().filter(column).filter(linked).collect();
            if !connected.is_empty() {
                return near(connected);
            }
            let adjacent = |p: &&Placed| match dir {
                Dir::Left => p.col + 1 == me.col,
                _ => p.col == me.col + 1,
            };
            near(layout.nodes.iter().filter(adjacent).collect())
        }
    }
}

pub fn keep_visible(layout: &Layout, step: usize, scroll: usize, rows: usize) -> usize {
    let max = layout.height.saturating_sub(rows);
    let Some(p) = layout.nodes.iter().find(|p| p.step == step) else { return scroll.min(max) };
    let scroll = if p.row < scroll {
        p.row
    } else if p.row >= scroll + rows {
        p.row + 1 - rows.max(1)
    } else {
        scroll
    };
    scroll.min(max)
}

pub fn draw(
    wf: &Workflow,
    goal: Option<&str>,
    selected: Option<usize>,
    scroll: usize,
    w: usize,
    h: usize,
    g: Greys,
) -> Vec<Vec<Cell>> {
    let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
    let inner = w.saturating_sub(LEFT + 1);
    let head = goal.filter(|t| !t.is_empty()).unwrap_or("Workflow");
    if let Some(r) = rows.get_mut(0) {
        put(r, LEFT, &fit(head, inner), g.strong, g.bg, true);
    }
    if let Some(r) = rows.get_mut(1) {
        put(r, LEFT, &fit(KEYS, inner), g.dim, g.bg, false);
    }
    if wf.steps.is_empty() {
        if let Some(r) = rows.get_mut(HEAD_ROWS) {
            put(r, LEFT, &fit(NOTHING, inner), g.dim, g.bg, false);
        }
        return rows;
    }
    let layout = plan(wf, w);
    let body = h.saturating_sub(HEAD_ROWS);
    let scroll = scroll.min(layout.height.saturating_sub(body));
    let at = |row: usize| row.checked_sub(scroll).filter(|r| *r < body).map(|r| r + HEAD_ROWS);
    for s in &layout.segs {
        if let Some(y) = at(s.row) {
            put(&mut rows[y], s.x, &s.ch.to_string(), g.dim, g.bg, false);
        }
    }
    for p in &layout.nodes {
        let Some(y) = at(p.row) else { continue };
        let st = wf.steps[p.step].status;
        let chosen = selected == Some(p.step);
        let fg = match (chosen, st) {
            (true, _) => g.strong,
            (false, Status::Active | Status::Failed) => g.normal,
            _ => g.dim,
        };
        let row = &mut rows[y];
        put(row, p.x, &p.text, fg, g.bg, chosen);
        if chosen {
            put(row, p.x - 1, "›", g.strong, g.bg, true);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_cc::workflow::Step;
    use haetty_core::Rgb;

    fn greys() -> Greys {
        let mut p = [Rgb { r: 0, g: 0, b: 0 }; 16];
        p[3] = Rgb { r: 200, g: 120, b: 0 };
        p[9] = Rgb { r: 255, g: 60, b: 60 };
        Greys::new(Rgb { r: 206, g: 206, b: 206 }, Rgb { r: 20, g: 20, b: 20 }, &p)
    }

    fn step(id: &str, title: &str, st: Status, deps: &[&str]) -> Step {
        Step {
            id: id.into(),
            title: title.into(),
            detail: String::new(),
            active_form: String::new(),
            status: st,
            depends_on: deps.iter().map(|d| d.to_string()).collect(),
            agent: None,
            inferred: false,
        }
    }

    fn wf(steps: Vec<Step>) -> Workflow {
        Workflow { steps, ..Workflow::default() }
    }

    fn text(rows: &[Vec<Cell>]) -> Vec<String> {
        rows.iter()
            .map(|r| {
                let line: String = r.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect();
                line.trim_end().to_string()
            })
            .collect()
    }

    fn drawn(w: &Workflow, width: usize, height: usize) -> Vec<String> {
        text(&draw(w, Some("Goal"), None, 0, width, height, greys()))
    }

    fn diamond() -> Workflow {
        wf(vec![
            step("1", "a", Status::Pending, &[]),
            step("2", "b", Status::Pending, &["1"]),
            step("3", "c", Status::Pending, &["1"]),
            step("4", "d", Status::Pending, &["2", "3"]),
        ])
    }

    #[test]
    fn steps_sit_in_columns_by_dependency_depth() {
        let l = plan(&diamond(), 80);
        let at = |s: usize| l.nodes.iter().find(|p| p.step == s).map(|p| (p.col, p.row)).unwrap();
        assert_eq!([at(0), at(1), at(2), at(3)], [(0, 0), (1, 0), (1, 1), (2, 0)]);
        assert!(l.nodes[0].x < l.nodes[1].x && l.nodes[1].x < l.nodes[3].x);
        let chain = wf(vec![
            step("a", "one", Status::Done, &[]),
            step("b", "two", Status::Active, &["a"]),
            step("c", "three", Status::Pending, &["b"]),
            step("z", "other", Status::Pending, &[]),
        ]);
        let cols: Vec<usize> = plan(&chain, 80).nodes.iter().map(|p| p.col).collect();
        assert_eq!(cols, [0, 1, 2, 0]);
    }

    #[test]
    fn edges_route_one_to_two_and_three_and_both_into_four() {
        let t = drawn(&diamond(), 40, 6);
        assert_eq!(t[0], "  Goal");
        assert_eq!(t[3], "  ○ a ┬── ○ b ┬── ○ d");
        assert_eq!(t[4], "      └── ○ c ┘");
        assert_eq!(t[5], "");
    }

    #[test]
    fn a_long_edge_runs_through_the_columns_in_between_on_a_row_of_its_own() {
        let w = wf(vec![
            step("1", "a", Status::Done, &[]),
            step("2", "b", Status::Active, &["1"]),
            step("3", "c", Status::Pending, &["2", "1"]),
        ]);
        let t = drawn(&w, 40, 7);
        assert_eq!(t[3], "  ✓ a ┬── ● b ┬── ○ c");
        assert_eq!(t[4], "      └───────┘");
        let l = plan(&w, 40);
        assert_eq!(l.height, 2);
        assert!(l.nodes.iter().all(|p| p.row == 0));
    }

    #[test]
    fn independent_steps_stack_in_the_first_column_without_edges() {
        let w = wf(vec![step("1", "x", Status::Done, &[]), step("2", "y", Status::Pending, &[])]);
        let l = plan(&w, 40);
        assert!(l.segs.is_empty());
        let t = drawn(&w, 40, 6);
        assert_eq!((t[3].as_str(), t[4].as_str()), ("  ✓ x", "  ○ y"));
    }

    #[test]
    fn long_titles_are_cut_to_the_column_and_never_run_into_the_next() {
        let w = wf(vec![
            step("1", "a long title that cannot fit a narrow column", Status::Active, &[]),
            step("2", "after it", Status::Pending, &["1"]),
        ]);
        let t = drawn(&w, 44, 5);
        assert!(t[3].starts_with("  ● a long") && t[3].contains('…'), "{}", t[3]);
        assert!(t[3].contains("── ○ after it"), "{}", t[3]);
        assert!(t[3].chars().count() <= 44, "{}", t[3]);
        let wide = drawn(&w, 200, 5);
        assert!(wide[3].contains("a long title that cannot fit a narrow column"), "{}", wide[3]);
    }

    #[test]
    fn more_steps_than_rows_scroll_and_the_selection_stays_in_view() {
        let steps: Vec<Step> = (1..=12).map(|i| step(&i.to_string(), &format!("s{i}"), Status::Pending, &[])).collect();
        let w = wf(steps);
        let l = plan(&w, 40);
        assert_eq!(l.height, 12);
        let top = text(&draw(&w, None, None, 0, 40, 7, greys()));
        assert_eq!((top[3].as_str(), top[6].as_str()), ("  ○ s1", "  ○ s4"));
        let down = text(&draw(&w, None, None, 5, 40, 7, greys()));
        assert_eq!((down[3].as_str(), down[6].as_str()), ("  ○ s6", "  ○ s9"));
        let end = text(&draw(&w, None, None, 99, 40, 7, greys()));
        assert_eq!(end[6], "  ○ s12");
        assert_eq!(keep_visible(&l, 0, 5, 4), 0);
        assert_eq!(keep_visible(&l, 11, 0, 4), 8);
        assert_eq!(keep_visible(&l, 5, 4, 4), 4);
        assert_eq!(keep_visible(&l, 2, 99, 4), 2);
    }

    #[test]
    fn the_goal_is_the_title_row_and_an_empty_workflow_says_so() {
        let t = drawn(&Workflow::default(), 40, 5);
        assert_eq!((t[0].as_str(), t[3].as_str()), ("  Goal", "  no workflow in this tab"));
        let untitled = text(&draw(&diamond(), None, None, 0, 40, 5, greys()));
        assert_eq!(untitled[0], "  Workflow");
    }

    #[test]
    fn edges_are_dim_the_running_step_normal_and_the_selected_one_strong_with_its_mark() {
        let w = wf(vec![
            step("1", "done", Status::Done, &[]),
            step("2", "now", Status::Active, &["1"]),
            step("3", "later", Status::Pending, &["2"]),
        ]);
        let g = greys();
        let rows = draw(&w, Some("Goal"), Some(2), 0, 50, 6, g);
        let row = &rows[3];
        let fg_of = |glyph: &str| row.iter().find(|c| c.text == glyph).and_then(|c| c.fg);
        assert_eq!(fg_of("┬"), None);
        let edge = row.iter().find(|c| c.text == "─").and_then(|c| c.fg);
        assert_eq!(edge, Some(g.dim));
        assert_eq!(fg_of("✓"), Some(g.dim));
        assert_eq!(fg_of("●"), Some(g.normal));
        assert_eq!(fg_of("○"), Some(g.strong));
        assert!(row.iter().any(|c| c.text == "›"), "{:?}", text(&rows));
        assert_eq!(rows[0].iter().find(|c| c.text == "G").and_then(|c| c.fg), Some(g.strong));
    }

    #[test]
    fn agent_links_are_marks_and_an_inferred_one_is_dotted_never_the_plain_mark() {
        let mut exact = step("1", "build", Status::Active, &[]);
        exact.agent = Some("ag1".into());
        let mut guessed = step("2", "test", Status::Pending, &[]);
        guessed.agent = Some("ag2".into());
        guessed.inferred = true;
        let w = wf(vec![exact, guessed]);
        let l = plan(&w, 60);
        assert_eq!((l.nodes[0].link, l.nodes[1].link), (Link::Exact, Link::None));
        assert!(l.nodes[0].text.ends_with(" »") && !l.nodes[1].text.contains('»'));
        let only_guess = wf(vec![{
            let mut s = step("2", "test", Status::Pending, &[]);
            s.agent = Some("ag2".into());
            s.inferred = true;
            s
        }]);
        let l = plan(&only_guess, 60);
        assert_eq!(l.nodes[0].link, Link::Inferred);
        assert!(l.nodes[0].text.ends_with(" ┄»"), "{}", l.nodes[0].text);
    }

    #[test]
    fn arrows_move_along_a_column_and_along_the_edges() {
        let w = diamond();
        let l = plan(&w, 80);
        assert_eq!(step_move(&l, &w, 1, Dir::Down), 2);
        assert_eq!(step_move(&l, &w, 2, Dir::Up), 1);
        assert_eq!(step_move(&l, &w, 1, Dir::Up), 1);
        assert_eq!(step_move(&l, &w, 2, Dir::Down), 2);
        assert_eq!(step_move(&l, &w, 0, Dir::Right), 1);
        assert_eq!(step_move(&l, &w, 3, Dir::Left), 1);
        assert_eq!(step_move(&l, &w, 2, Dir::Right), 3);
        assert_eq!(step_move(&l, &w, 2, Dir::Left), 0);
        assert_eq!(step_move(&l, &w, 0, Dir::Left), 0);
        assert_eq!(step_move(&l, &w, 3, Dir::Right), 3);
    }

    #[test]
    fn the_start_is_the_running_step_else_the_first() {
        assert_eq!(start(&diamond()), Some(0));
        let w = wf(vec![step("1", "a", Status::Done, &[]), step("2", "b", Status::Active, &["1"])]);
        assert_eq!(start(&w), Some(1));
        assert_eq!(start(&Workflow::default()), None);
    }

    #[test]
    fn a_dependency_cycle_or_an_unknown_step_does_not_hang_or_panic() {
        let w = wf(vec![
            step("1", "a", Status::Pending, &["2", "ghost", "1"]),
            step("2", "b", Status::Pending, &["1"]),
            step("3", "c", Status::Pending, &["3"]),
        ]);
        let l = plan(&w, 60);
        assert_eq!(l.nodes.len(), 3);
        let t = drawn(&w, 60, 8);
        assert!(t.iter().any(|r| r.contains("○ a")));
    }

    #[test]
    fn junctions_follow_the_directions_that_meet() {
        assert_eq!(
            [L | R, U | D, R | D, L | D, R | U, L | U, L | R | D, L | R | U, U | D | R, U | D | L, L | R | U | D]
                .map(junction),
            ['─', '│', '┌', '┐', '└', '┘', '┬', '┴', '├', '┤', '┼']
        );
    }
}
