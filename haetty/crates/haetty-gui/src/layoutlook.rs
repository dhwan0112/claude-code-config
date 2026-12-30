use std::collections::HashMap;
use std::path::PathBuf;

use haetty_cc::orch::WorkerState;
use haetty_core::theme::Theme;
use haetty_core::{Cell, CellFlags, Cursor, CursorShape, Rgb, Snapshot};
use haetty_proto::wire::{Attention, ClaudeInfo, FileStat, Limit, LogEvent, Worker};

use crate::font::Fonts;
use crate::geom::Layout;
use crate::gitrepos::Commit;
use crate::outer_layout::{self, Input, Rect, Regions, Side, SidePlace, Strip, StripPlace};
use crate::render::canvas::Canvas;
use crate::render::paint::{Look, Painter};
use crate::render::{PaddingStyle, Scene};
use crate::sidebar::{self, Hit, WorkerRow};
use crate::ui::{self, Greys, TabView};

const PX: f32 = 13.0 * 96.0 / 72.0;
const NOW_MS: u64 = 1_793_880_000_000;
const FONT: &str = "IBM Plex Mono";
const VIEW_KEY: &str = "Ctrl+Shift+J";
const FOLD_KEY: &str = "Ctrl+Shift+H";
const DIFF_KEY: &str = "Ctrl+Shift+D";
const STRIP_AGENT: &str = "a-strip";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Workflow,
    Todo,
    Diagram,
    Program(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fold {
    Open,
    Empty,
    Person,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mirror {
    None,
    AgentSelected,
    StepSelected,
}

struct Shot {
    name: &'static str,
    input: Input,
    view: View,
    fold: Fold,
    overlay: bool,
    mirror: Mirror,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum St {
    Done,
    Running,
    Waiting,
    Blocked,
}

struct Step {
    num: &'static str,
    child: bool,
    title: &'static str,
    st: St,
    note: &'static str,
    agent: Option<&'static str>,
}

const GOAL: &str = "Ship the outer layout prototypes";

const STEPS: [Step; 9] = [
    Step { num: "1", child: false, title: "Read the layout code", st: St::Done, note: "", agent: None },
    Step { num: "2", child: false, title: "Map the data sources", st: St::Done, note: "", agent: Some("a-data") },
    Step { num: "3", child: false, title: "Write outer_layout", st: St::Done, note: "after 1", agent: None },
    Step { num: "4", child: false, title: "Draw the scenes", st: St::Running, note: "after 3", agent: None },
    Step { num: "", child: true, title: "Render the git strip", st: St::Running, note: "", agent: Some(STRIP_AGENT) },
    Step { num: "", child: true, title: "Render the panel views", st: St::Waiting, note: "", agent: None },
    Step { num: "5", child: false, title: "Write design/21", st: St::Running, note: "after 2", agent: None },
    Step { num: "6", child: false, title: "Review the PNGs", st: St::Waiting, note: "after 4", agent: None },
    Step { num: "7", child: false, title: "Wire into relayout", st: St::Blocked, note: "blocked by 5, 6", agent: None },
];

fn glyph_of(st: St) -> &'static str {
    match st {
        St::Done => "✓",
        St::Running => "●",
        St::Waiting => "○",
        St::Blocked => "–",
    }
}

struct Grid {
    cols: usize,
    rows: usize,
    cells: Vec<Vec<Cell>>,
    program: Vec<Vec<bool>>,
    g: Greys,
    fg: Rgb,
    cursor: Option<(u16, u16)>,
}

impl Grid {
    fn new(t: &Theme, cols: u16, rows: u16) -> Grid {
        let g = Greys::new(t.foreground, t.background, &t.palette);
        let (c, r) = (cols as usize, rows as usize);
        Grid {
            cols: c,
            rows: r,
            cells: vec![vec![ui::blank(g.normal, g.bg); c]; r],
            program: vec![vec![false; c]; r],
            g,
            fg: t.foreground,
            cursor: None,
        }
    }

    fn line(&mut self, r: Rect, y: usize) -> Option<&mut [Cell]> {
        if y >= r.rows as usize {
            return None;
        }
        let yy = r.y as usize + y;
        let x0 = (r.x as usize).min(self.cols);
        let x1 = (r.x as usize + r.cols as usize).min(self.cols);
        self.cells.get_mut(yy).map(|row| &mut row[x0..x1])
    }

    fn text(&mut self, r: Rect, x: usize, y: usize, s: &str, fg: Rgb, bold: bool) -> usize {
        let bg = self.g.bg;
        match self.line(r, y) {
            Some(row) => ui::put(row, x, s, fg, bg, bold),
            None => x,
        }
    }

    fn fill(&mut self, r: Rect, s: &str, fg: Rgb) {
        let bg = self.g.bg;
        for y in 0..r.rows as usize {
            if let Some(row) = self.line(r, y) {
                for c in row.iter_mut() {
                    *c = Cell { text: s.into(), ..ui::blank(fg, bg) };
                }
            }
        }
    }

    fn paste(&mut self, x: usize, y: usize, rows: &[Vec<Cell>]) {
        for (dy, src) in rows.iter().enumerate() {
            let Some(row) = self.cells.get_mut(y + dy) else { break };
            for (dx, c) in src.iter().enumerate() {
                if let Some(dst) = row.get_mut(x + dx) {
                    *dst = c.clone();
                }
            }
        }
    }

    fn own(&mut self, r: Rect, program: bool) {
        for y in r.y as usize..(r.y as usize + r.rows as usize).min(self.rows) {
            for x in r.x as usize..(r.x as usize + r.cols as usize).min(self.cols) {
                self.program[y][x] = program;
            }
        }
    }

    fn snapshot(self, t: &Theme) -> Snapshot {
        let mut cells = self.cells;
        for (row, prow) in cells.iter_mut().zip(&self.program) {
            for (c, &p) in row.iter_mut().zip(prow) {
                if !p {
                    c.flags.0 |= CellFlags::HAETTY_UI;
                }
            }
        }
        Snapshot {
            cols: self.cols as u16,
            rows: self.rows as u16,
            cells: cells.into_iter().flatten().collect(),
            cursor: self.cursor.map(|(x, y)| Cursor { x, y, shape: CursorShape::Block, blinking: false }),
            default_fg: t.foreground,
            default_bg: t.background,
            cursor_color: t.cursor_color,
            ..Default::default()
        }
    }
}

fn base(cols: u16, rows: u16) -> Input {
    let mut i = Input::window(cols, rows);
    i.tabs = 2;
    i.claude_tab = true;
    i.strip.enabled = true;
    i.panel.enabled = true;
    i
}

fn scenes() -> Vec<Shot> {
    let wide = || base(170, 44);
    let mut today = base(160, 40);
    today.strip.enabled = false;
    today.panel.enabled = false;
    let mut strip_wide = wide();
    strip_wide.strip.width = outer_layout::STRIP_WIDE;
    let mut empty = wide();
    empty.panel.folded = true;
    let mut two = base(250, 50);
    two.panes.two = true;
    two.panes.focus = 0;
    two.panel.folded = true;
    let mut two_right = two;
    two_right.panes.focus = 1;
    two_right.panel.folded = false;
    let s = |name, input, view| Shot { name, input, view, fold: Fold::Open, overlay: false, mirror: Mirror::None };
    let program = |name, n| s(name, wide(), View::Program(n));
    vec![
        s("lo-0-today", today, View::Workflow),
        Shot { mirror: Mirror::AgentSelected, ..s("lo-1-wide", wide(), View::Workflow) },
        s("lo-2-121", base(121, 36), View::Workflow),
        s("lo-3-narrow", base(100, 32), View::Workflow),
        s("lo-4-strip-wide", strip_wide, View::Workflow),
        Shot { fold: Fold::Empty, ..s("lo-5-no-workflow", empty, View::Workflow) },
        Shot { fold: Fold::Empty, ..s("lo-6-multiview", two, View::Workflow) },
        s("lo-6b-multiview-right", two_right, View::Workflow),
        Shot { overlay: true, mirror: Mirror::StepSelected, ..s("lo-7-graph-overlay", wide(), View::Workflow) },
        s("lo-8-todo", wide(), View::Todo),
        s("lo-9-diagram", wide(), View::Diagram),
        program("lo-10-program-ascii", 42),
        program("lo-10b-program-ascii", 47),
        program("lo-10c-program-ascii", 52),
        Shot { fold: Fold::Person, ..s("lo-11-panel-folded", empty, View::Workflow) },
    ]
}

fn draw(t: &Theme, sc: &Shot) -> (Regions, Snapshot) {
    let r = outer_layout::plan(&sc.input);
    let mut grid = Grid::new(t, sc.input.cols, sc.input.rows);
    let g = grid.g;
    if let Some(bar) = r.tab_bar {
        let t = tabs(&["layout", "build"]);
        let row = ui::tab_bar(&ui::Bar::auto(&t, 0, bar.cols as usize), bar.cols as usize, g);
        grid.paste(bar.x as usize, bar.y as usize, &[row]);
    }
    let two = r.panes.len() > 1;
    let notes = two && r.sides_follow == 0;
    if let StripPlace::Shown(s) = r.strip {
        draw_strip(&mut grid, &s, notes);
    }
    for p in &r.panes {
        let focused = p.pane == r.sides_follow;
        let mut body = p.rect;
        if two {
            let names: &[&str] = if p.pane == 0 { &["notes", "logs"] } else { &["layout", "build"] };
            let t = tabs(names);
            let mut row = ui::tab_bar(&ui::Bar::auto(&t, 0, p.rect.cols as usize), p.rect.cols as usize, g);
            if !focused {
                for c in row.iter_mut() {
                    c.fg = Some(g.dim);
                    c.flags.0 &= !CellFlags::BOLD;
                }
            }
            grid.paste(p.rect.x as usize, p.rect.y as usize, &[row]);
            body = Rect { y: p.rect.y + 1, rows: p.rect.rows.saturating_sub(1), ..p.rect };
        }
        let cursor = if two && p.pane == 0 { shell(&mut grid, body) } else { claude(&mut grid, body) };
        grid.own(body, true);
        if focused {
            grid.cursor = cursor;
        }
    }
    if let Some(sep) = r.pane_sep {
        grid.fill(sep, "│", g.dim);
    }
    if let Some(st) = r.status {
        let narrow = matches!(r.sidebar, SidePlace::Narrow);
        let info = claude_info();
        let mut row = ui::status_row_gear(Some(&info), st.cols as usize, g, DIFF_KEY, false, true, narrow);
        if let Some(c) = row.last_mut() {
            let bg = c.bg;
            *c = Cell { text: ui::GEAR.into(), bg, ..ui::blank(g.dim, g.bg) };
        }
        grid.paste(st.x as usize, st.y as usize, &[row]);
    }
    if let SidePlace::Docked(side) = r.sidebar {
        draw_side(&mut grid, &side, sc, notes);
    }
    if sc.overlay {
        grid.cursor = None;
        let area = r.terminal;
        grid.own(area, false);
        graph_overlay(&mut grid, area);
    }
    (r, grid.snapshot(t))
}

fn tabs<'a>(names: &[&'a str]) -> Vec<TabView<'a>> {
    names
        .iter()
        .map(|n| TabView {
            name: n,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        })
        .collect()
}

fn id_of(n: usize) -> String {
    format!("{:016x}", (n as u64 + 7).wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

enum Op {
    C(&'static str, &'static str),
    B(&'static str, &'static str),
    M(&'static str, &'static str, &'static str),
}

const HISTORY: [Op; 54] = [
    Op::C("main", "Release 0.12.0"),
    Op::C("main", "gui: synthetic bold where emboldening loses ink"),
    Op::B("win", "main"),
    Op::C("win", "Windows check of 0.12.0"),
    Op::C("main", "docs: the one-hour soak only for a major release"),
    Op::C("win", "remote-messages without keys"),
    Op::M("main", "win", "Merge windows/2026-12-23-check"),
    Op::C("main", "Release 0.12.1 (candidate)"),
    Op::B("home", "main"),
    Op::C("home", "gui: start-folder setting"),
    Op::C("main", "REL121 record: the candidate passed"),
    Op::C("home", "gui: new-tab-folder setting"),
    Op::C("home", "e2e: start-folder.sh"),
    Op::M("main", "home", "Merge windows/2026-12-23-home"),
    Op::C("main", "e2e: sidebar.sh starts in its run folder"),
    Op::B("g1", "main"),
    Op::C("g1", "Git screen (G1): repositories, log, diffs"),
    Op::C("main", "docs: design 19, a git screen"),
    Op::C("g1", "G1 record: checked on Linux"),
    Op::M("main", "g1", "Merge G1: the Git screen"),
    Op::B("tf", "main"),
    Op::C("tf", "gui: start-folder auto"),
    Op::C("main", "HANDOFF: in progress - stage GF"),
    Op::M("main", "tf", "Merge windows/2026-12-24-termfolder"),
    Op::C("main", "Git screen: f fetches in a visible tab"),
    Op::C("main", "GF record: fetch checked on Linux"),
    Op::B("g2", "main"),
    Op::C("g2", "Git screen (G2): commit graph, staging"),
    Op::C("main", "c.sh by commit kind"),
    Op::C("g2", "Git screen (G2): branches and worktrees"),
    Op::C("main", "stage.sh start: the message in a file"),
    Op::M("main", "g2", "Merge G2: graph, staging, branches"),
    Op::C("main", "Design 20: tailnet sessions, panes"),
    Op::B("mv1", "main"),
    Op::B("tv0", "main"),
    Op::C("tv0", "TV0: observers attach observable sessions"),
    Op::C("mv1", "MV1: panes.rs, place and fold"),
    Op::C("tv0", "TV0 record: the merge and its checks"),
    Op::C("mv1", "MV1: a tab bar and status row per pane"),
    Op::M("main", "tv0", "Merge TV0: observable sessions only"),
    Op::B("layout", "main"),
    Op::C("mv1", "MV1: mouse reports with the pane offset"),
    Op::C("layout", "layout: research notes on data sources"),
    Op::C("main", "HANDOFF: TV0 merged"),
    Op::C("layout", "outer_layout: one pure layout function"),
    Op::C("mv1", "MV1 record: checks of 2026-12-24"),
    Op::M("main", "mv1", "Merge MV1: panes"),
    Op::C("layout", "outer_layout: strip, dock and panel rules"),
    Op::C("main", "Waiting items 33 and 34"),
    Op::M("layout", "main", "Merge main into haetty/layout"),
    Op::C("layout", "design 21: git strip and free panel"),
    Op::C("layout", "layoutlook: prototype scenes"),
    Op::C("layout", "layoutlook: workflow, to-do, diagram"),
    Op::C("layout", "layoutlook: the program view's picture"),
];

fn history() -> Vec<Commit> {
    let mut tips: HashMap<&str, String> = HashMap::new();
    let mut all: Vec<Commit> = vec![];
    let make = |subject: &str, parents: Vec<String>, all: &mut Vec<Commit>| {
        let id = id_of(all.len());
        all.push(Commit {
            short: id[..7].to_string(),
            id: id.clone(),
            parents,
            date: "12-24".into(),
            author: "Kim".into(),
            refs: String::new(),
            subject: subject.into(),
        });
        id
    };
    let mut head = "main";
    for op in &HISTORY {
        match op {
            Op::C(b, s) => {
                let parents = tips.get(b).cloned().into_iter().collect();
                let id = make(s, parents, &mut all);
                tips.insert(b, id);
                head = b;
            }
            Op::B(b, from) => {
                if let Some(t) = tips.get(from).cloned() {
                    tips.insert(b, t);
                }
            }
            Op::M(into, from, s) => {
                let parents = [tips.get(into), tips.get(from)].into_iter().flatten().cloned().collect();
                let id = make(s, parents, &mut all);
                tips.insert(into, id);
                tips.remove(from);
                head = into;
            }
        }
    }
    let mut keep: Vec<String> = tips.get(head).cloned().into_iter().collect();
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = keep.pop() {
        if seen.insert(id.clone()) {
            if let Some(c) = all.iter().find(|c| c.id == id) {
                keep.extend(c.parents.iter().cloned());
            }
        }
    }
    let mut out: Vec<Commit> = all.into_iter().rev().filter(|c| seen.contains(&c.id)).collect();
    if let Some(c) = out.first_mut() {
        c.refs = "HEAD -> haetty/layout".into();
    }
    out
}

fn draw_strip(grid: &mut Grid, s: &Strip, notes: bool) {
    let g = grid.g;
    grid.fill(s.line, "│", g.bar);
    if notes {
        let room = (s.graph.cols as usize).saturating_sub(1);
        for (y, (_, line)) in wrap("", "not a repository", room + 1).iter().enumerate() {
            grid.text(s.graph, 1, y, &ui::fit(line, room), g.dim, false);
        }
        return;
    }
    let commits = history();
    let lanes = crate::gitgraph::graph(&commits);
    let gw = s.graph.cols as usize;
    for (i, (c, lane)) in commits.iter().zip(&lanes).enumerate().take(s.graph.rows as usize) {
        let shown = ui::fit(lane.trim_end(), gw);
        let x = grid.text(s.graph, 0, i, &shown, g.dim, false);
        if i == 0 {
            if let Some(row) = grid.line(s.graph, 0) {
                for cell in row.iter_mut().filter(|c| c.text == "●") {
                    cell.fg = Some(g.normal);
                }
            }
        }
        if s.subjects {
            let lane_w = ui::width(lane).max(x);
            let at = lane_w.min(gw);
            let room = gw.saturating_sub(at + 1);
            let mut x = grid.text(s.graph, at, i, &ui::fit(&c.short, room), g.dim, false);
            if !c.refs.is_empty() {
                let refs = format!(" [{}]", c.refs);
                x = grid.text(s.graph, x, i, &ui::fit(&refs, gw.saturating_sub(x + 1)), g.dim, false);
            }
            let room = gw.saturating_sub(x + 2);
            if room > 0 {
                grid.text(s.graph, x + 1, i, &ui::fit(&c.subject, room), g.normal, false);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Tone {
    Fg,
    Dim,
    Tool,
}

const TALK: &[(&str, Tone, &str)] = &[
    ("> ", Tone::Dim, "Split the outer layout into one pure function and draw the prototype scenes of the new layout"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Fg, "I'll start from the plan function and today's sidebar drawing, so the pictures show the real calculation."),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Read(crates/haetty-gui/src/outer_layout.rs)"),
    ("  ⎿  ", Tone::Dim, "Read 672 lines"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Read(crates/haetty-gui/src/sidebar.rs)"),
    ("  ⎿  ", Tone::Dim, "Read 964 lines"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Explore(Find how reftest dumps PNGs)"),
    ("  ⎿  ", Tone::Dim, "Done (9 tool uses · 31.4k tokens · 48s)"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Fg, "The scenes can live in a module of their own; reftest.rs stays as it is."),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Write(crates/haetty-gui/src/layoutlook.rs)"),
    ("  ⎿  ", Tone::Dim, "Wrote 812 lines to crates/haetty-gui/src/layoutlook.rs"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Bash(cargo test -p haetty-gui layoutlook -- --ignored)"),
    ("  ⎿  ", Tone::Dim, "running 1 test"),
    ("     ", Tone::Dim, "test layoutlook::update_layout_dumps ... ok"),
    ("     ", Tone::Dim, "test result: ok. 1 passed; 0 failed; 0 ignored"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Read(lo-2-121.png)"),
    ("  ⎿  ", Tone::Dim, "Read image (184.2KB)"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Fg, "At 121 columns the sidebar docks and the chat keeps 79, so the strip stays hidden there, as the plan says."),
    ("  ", Tone::Fg, "The panel title fits; the hint moves to the right edge."),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Update(crates/haetty-gui/src/layoutlook.rs)"),
    ("  ⎿  ", Tone::Dim, "Updated crates/haetty-gui/src/layoutlook.rs with 6 additions and 2 removals"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Agent(Render the git strip)"),
    ("  ⎿  ", Tone::Dim, "Bash: cargo test -p haetty-gui layoutlook"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Fg, "While that runs: the workflow panel shows order and dependencies only; models, tools and times stay in Agents."),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Read(docs/design/21-layout-git-strip-panel.md)"),
    ("  ⎿  ", Tone::Dim, "Read 684 lines"),
    ("", Tone::Fg, ""),
    ("● ", Tone::Tool, "Update(docs/design/21-layout-git-strip-panel.md)"),
    ("  ⎿  ", Tone::Dim, "Updated docs/design/21-layout-git-strip-panel.md with 14 additions and 3 removals"),
    ("", Tone::Fg, ""),
    ("✻ ", Tone::Dim, "Rendering the scenes… (3m 12s · ↓ 12.4k tokens · esc to interrupt)"),
    ("", Tone::Fg, ""),
];

type Seg = (String, Rgb, bool);

fn wrap(lead: &str, body: &str, w: usize) -> Vec<(String, String)> {
    let lw = ui::width(lead);
    let room = w.saturating_sub(lw + 1).max(8);
    let mut out: Vec<(String, String)> = vec![];
    let mut cur = String::new();
    for word in body.split(' ') {
        if !cur.is_empty() && ui::width(&cur) + 1 + ui::width(word) > room {
            out.push((String::new(), std::mem::take(&mut cur)));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    out.push((String::new(), cur));
    let pad = " ".repeat(lw);
    for (i, (l, _)) in out.iter_mut().enumerate() {
        *l = if i == 0 { lead.to_string() } else { pad.clone() };
    }
    out
}

fn talk_lines(w: usize, fg: Rgb, g: Greys) -> Vec<Vec<Seg>> {
    let mut out = vec![];
    for (lead, tone, body) in TALK {
        for (l, b) in wrap(lead, body, w) {
            let lead_c = if lead.starts_with('●') { fg } else { g.dim };
            let mut segs: Vec<Seg> = vec![(l, lead_c, false)];
            match tone {
                Tone::Tool => match b.split_once('(') {
                    Some((name, rest)) => {
                        segs.push((name.to_string(), fg, true));
                        segs.push((format!("({rest}"), fg, false));
                    }
                    None => segs.push((b, fg, false)),
                },
                Tone::Fg => segs.push((b, fg, false)),
                Tone::Dim => segs.push((b, g.dim, false)),
            }
            out.push(segs);
        }
    }
    out
}

fn bottom(grid: &mut Grid, body: Rect, lines: &[Vec<Seg>]) {
    let h = body.rows as usize;
    let skip = lines.len().saturating_sub(h);
    for (y, segs) in lines.iter().skip(skip).enumerate() {
        let mut x = 0;
        for (s, c, b) in segs {
            x = grid.text(body, x, y, s, *c, *b);
        }
    }
}

fn claude(grid: &mut Grid, body: Rect) -> Option<(u16, u16)> {
    let g = grid.g;
    let fg = grid.fg;
    let w = body.cols as usize;
    let mut lines = talk_lines(w, fg, g);
    let rule = "─".repeat(w);
    lines.push(vec![(rule.clone(), g.dim, false)]);
    lines.push(vec![("> ".into(), fg, false)]);
    lines.push(vec![(rule, g.dim, false)]);
    lines.push(vec![("  ⏵⏵ accept edits on (shift+tab to cycle)".into(), g.dim, false)]);
    let h = body.rows as usize;
    bottom(grid, body, &lines);
    let y = h.min(lines.len()).checked_sub(3)?;
    Some((body.x + 2, body.y + y as u16))
}

const SHELL: &[&str] = &[
    "$ cd ~/notes",
    "$ ls",
    "2026-12-22.md  2026-12-23.md  2026-12-24.md  ideas.txt  todo.txt",
    "$ cat todo.txt",
    "- [x] look at the layout pictures",
    "- [x] try the strip at 121 columns",
    "- [ ] decide the panel height",
    "- [ ] pick a program for the panel",
    "$ wc -l 2026-12-24.md",
    "41 2026-12-24.md",
    "$ git status",
    "fatal: not a git repository (or any of the parent directories): .git",
];

fn shell(grid: &mut Grid, body: Rect) -> Option<(u16, u16)> {
    let g = grid.g;
    let fg = grid.fg;
    let lines: Vec<Vec<Seg>> = SHELL
        .iter()
        .copied()
        .chain(["$ "])
        .map(|l| match l.strip_prefix("$ ") {
            Some(rest) => vec![("$ ".to_string(), fg, true), (rest.to_string(), fg, false)],
            None => vec![(l.to_string(), g.normal, false)],
        })
        .collect();
    bottom(grid, body, &lines);
    let y = (body.rows as usize).min(lines.len()).checked_sub(1)?;
    Some((body.x + 2, body.y + y as u16))
}

fn claude_info() -> ClaudeInfo {
    let w = |id: &str, kind: &str, model: &str, ago: u64, end: Option<u64>| Worker {
        id: id.into(),
        kind: kind.into(),
        model: model.into(),
        started_ms: NOW_MS - ago * 1000,
        ended_ms: end.map(|e| NOW_MS - e * 1000),
        depth: 1,
        ..Default::default()
    };
    let workers = vec![
        Worker {
            tool: "Bash".into(),
            target: "cargo test".into(),
            description: "Render the git strip".into(),
            ..w(STRIP_AGENT, "general-purpose", "claude-sonnet-5-5", 192, None)
        },
        Worker {
            tool: "Read".into(),
            target: "gitgraph.rs".into(),
            parent: STRIP_AGENT.into(),
            depth: 2,
            ..w("a-lanes", "Explore", "claude-haiku-5-5", 41, None)
        },
        Worker {
            tool: "Grep".into(),
            target: "panel-view".into(),
            background: true,
            ..w("a-doc", "Explore", "claude-haiku-5-5", 75, None)
        },
        Worker { calls: 9, ..w("a-look", "Explore", "claude-haiku-5-5", 610, Some(562)) },
        Worker {
            calls: 22,
            description: "Map the data sources".into(),
            ..w("a-data", "Explore", "claude-sonnet-5-5", 1490, Some(1210))
        },
        Worker { calls: 14, ..w("a-map", "Plan", "claude-opus-5-5", 1820, Some(1530)) },
    ];
    let f = |p: &str, a: u64, r: u64| FileStat {
        path: format!("/work/haetty/{p}"),
        added: a,
        removed: r,
        edits: 1,
        at_ms: NOW_MS,
    };
    ClaudeInfo {
        model: "claude-opus-5-5".into(),
        effort: "high".into(),
        busy: true,
        context_pct: Some(38.0),
        context_size: Some(1_000_000),
        limits: vec![
            Limit { name: "five_hour".into(), used_pct: 22.0, resets_at: Some(1_793_890_800) },
            Limit { name: "seven_day".into(), used_pct: 41.0, resets_at: Some(1_794_300_000) },
        ],
        cost_usd: Some(4.87),
        lines_added: 2168,
        lines_removed: 9,
        files_changed: 6,
        edits: 14,
        cache_warm: Some(true),
        cache_hit_pct: Some(96.0),
        workers,
        files: vec![
            f("crates/haetty-gui/src/layoutlook.rs", 812, 0),
            f("crates/haetty-gui/src/outer_layout.rs", 672, 0),
            f("docs/design/21-layout-git-strip-panel.md", 684, 0),
            f("crates/haetty-gui/src/main.rs", 4, 0),
            f("docs/DESIGN.md", 3, 1),
            f("docs/waiting-for-person.md", 22, 8),
        ],
        updated_ms: NOW_MS - 2_000,
        ..Default::default()
    }
}

fn worker_rows() -> Vec<WorkerRow> {
    vec![
        WorkerRow {
            text: format!("{} t1 Layout code map · verified", WorkerState::Verified.glyph()),
            session: "s1".into(),
            next: Some("merge after MV1".into()),
            ..Default::default()
        },
        WorkerRow {
            text: format!("{} t2 Panel research · running", WorkerState::Running.glyph()),
            agents: 1,
            session: "s2".into(),
            ..Default::default()
        },
    ]
}

fn log_events() -> Vec<LogEvent> {
    let ev = |ago: u64, kind: &str, fields: &[(&str, &str)]| LogEvent {
        seq: 0,
        ms: NOW_MS - ago * 1000,
        kind: kind.into(),
        session: "s".into(),
        fields: fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    };
    let files = ["layoutlook.rs", "outer_layout.rs", "21-layout-git-strip-panel.md", "main.rs", "DESIGN.md"];
    let mut out = vec![ev(1900, "claude_started", &[])];
    for k in 0..34u64 {
        let ago = 1850 - k * 52;
        let e = match k % 5 {
            0 => ev(ago, "agent_start", &[("agent", ["Plan", "Explore", "general-purpose"][(k % 3) as usize])]),
            1 => ev(ago, "edit", &[("agent", "main"), ("file", files[(k % 5) as usize])]),
            2 => ev(ago, "agent_end", &[("agent", "Explore")]),
            3 => ev(ago, "edit", &[("agent", "main"), ("file", files[(k / 5 % 5) as usize])]),
            _ => ev(ago, "turn_end", &[]),
        };
        out.push(e);
    }
    out.push(ev(41, "agent_start", &[("agent", "Explore")]));
    out.push(ev(12, "edit", &[("agent", "main"), ("file", "layoutlook.rs")]));
    out
}

fn side_rows(
    info: &ClaudeInfo,
    w: usize,
    h: usize,
    g: Greys,
    selected: Option<usize>,
    notes: bool,
) -> (Vec<Vec<Cell>>, Vec<(usize, Hit)>) {
    let workers = if notes { vec![] } else { worker_rows() };
    let log = if notes { vec![] } else { log_events() };
    let m = sidebar::Model {
        claude: (!notes).then_some(info),
        program: None,
        folder: if notes { "~/notes".into() } else { "~/projects/claude-code-config/haetty".into() },
        root: if notes { "/work/notes".into() } else { "/work/haetty".into() },
        branch: (!notes).then(|| "haetty/layout".into()),
        git: None,
        workers: &workers,
        log: &log,
        unintegrated: None,
        bare: None,
        proxy_missing: false,
        folded: &[],
        hidden: &[],
        tokens: None,
        lessons: None,
        tools: None,
        mark: false,
        now_ms: NOW_MS,
        selected,
        keys: selected.is_some(),
        host: None,
        bridged: false,
        status_only: false,
        processes: None,
    };
    sidebar::draw(&m, w, h, g)
}

fn top_steps() -> usize {
    STEPS.iter().filter(|s| !s.child).count()
}

fn top_done() -> usize {
    STEPS.iter().filter(|s| !s.child && s.st == St::Done).count()
}

fn draw_side(grid: &mut Grid, side: &Side, sc: &Shot, notes: bool) {
    let g = grid.g;
    let info = claude_info();
    let split = usize::from(side.panel.is_some());
    let (w, h) = (side.rect.cols as usize, (side.top.rows as usize).saturating_sub(split));
    let agent = Hit::Agent(STRIP_AGENT.into());
    let (rows, hits) = side_rows(&info, w, h, g, None, notes);
    let at = hits.iter().position(|(_, hit)| *hit == agent);
    let (mut rows, hits) = match (sc.mirror, at) {
        (Mirror::AgentSelected, Some(i)) => side_rows(&info, w, h, g, Some(i), notes),
        _ => (rows, hits),
    };
    if sc.mirror == Mirror::StepSelected {
        if let Some((y, _)) = hits.iter().find(|(_, hit)| *hit == agent) {
            for c in rows[*y].iter_mut().skip(2).filter(|c| !c.text.trim().is_empty()) {
                c.fg = Some(g.strong);
            }
        }
    }
    if split == 1 && side.top.rows > 0 {
        let mut row = vec![Cell { text: "─".into(), ..ui::blank(g.bar, g.bg) }; w];
        if let Some(c) = row.first_mut() {
            c.text = "├".into();
        }
        rows.push(row);
    }
    grid.paste(side.rect.x as usize, side.top.y as usize, &rows);
    let Some(p) = side.panel else { return };
    let span = Rect { y: p.title.y, rows: 1 + p.body.map_or(0, |b| b.rows), ..side.line };
    grid.fill(span, "│", g.bar);
    let folded = p.folded;
    let (name, count) = match (sc.view, sc.fold) {
        (View::Workflow, Fold::Empty) => ("Workflow", "none".to_string()),
        (View::Workflow, Fold::Person) => ("Workflow", format!("{} steps", top_steps())),
        (View::Workflow, _) => ("Workflow", format!("{} of {}", top_done(), top_steps())),
        (View::Todo, _) => ("To-do", "2 of 6".to_string()),
        (View::Diagram, _) => ("Diagram", "flow.txt".to_string()),
        (View::Program(_), _) => ("ascii-demo", "ball-demo".to_string()),
    };
    panel_title(grid, p.title, folded, name, &count);
    let Some(body) = p.body else { return };
    match sc.view {
        View::Workflow => workflow(grid, body, sc.mirror == Mirror::AgentSelected || sc.mirror == Mirror::StepSelected),
        View::Todo => todo(grid, body),
        View::Diagram => diagram(grid, body),
        View::Program(n) => {
            let fg = grid.fg;
            let prog = Rect { x: body.x + 1, cols: body.cols.saturating_sub(2), ..body };
            for (y, line) in ball_frame(prog.cols as usize, prog.rows as usize, n).iter().enumerate() {
                grid.text(prog, 0, y, line, fg, false);
            }
            grid.own(prog, true);
        }
    }
}

fn panel_title(grid: &mut Grid, r: Rect, folded: bool, name: &str, count: &str) {
    let g = grid.g;
    grid.fill(r, " ", g.dim);
    let w = r.cols as usize;
    let hint = format!(" {}", if folded { FOLD_KEY } else { VIEW_KEY });
    let hint_at = w.saturating_sub(ui::width(&hint) + 1);
    let mut x = 1;
    if folded {
        x = grid.text(r, x, 0, "▸ ", g.dim, false);
    }
    x = grid.text(r, x, 0, name, g.strong, true);
    let room = hint_at.saturating_sub(x + 4);
    if room > 0 && !count.is_empty() {
        x = grid.text(r, x, 0, "  ", g.dim, false);
        x = grid.text(r, x, 0, &ui::fit(count, room), g.dim, false);
    }
    let rule = Rect { x: r.x + x as u16 + 1, cols: hint_at.saturating_sub(x + 1) as u16, ..r };
    grid.fill(rule, "─", g.bar);
    grid.text(r, hint_at, 0, &hint, g.dim, false);
}

fn workflow(grid: &mut Grid, body: Rect, mirrored: bool) {
    let g = grid.g;
    let w = body.cols as usize;
    grid.text(body, 1, 0, &ui::fit(GOAL, w.saturating_sub(2)), g.normal, false);
    for (i, s) in STEPS.iter().enumerate() {
        let y = i + 1;
        let last_child = s.child && STEPS.get(i + 1).is_none_or(|n| !n.child);
        let tree = match (s.child, last_child) {
            (false, _) => "",
            (true, false) => "├ ",
            (true, true) => "└ ",
        };
        let linked = mirrored && s.agent == Some(STRIP_AGENT);
        let (gc, tc) = match s.st {
            St::Done => (g.dim, g.dim),
            St::Running => (g.normal, g.normal),
            St::Waiting | St::Blocked => (g.dim, g.normal),
        };
        let tc = if linked { g.strong } else { tc };
        let gc = if linked { g.strong } else { gc };
        let mut x = grid.text(body, 1, y, &format!("{:<2}", s.num), g.dim, false);
        x = grid.text(body, x, y, tree, g.dim, false);
        x = grid.text(body, x, y, glyph_of(s.st), gc, false);
        x = grid.text(body, x, y, " ", g.dim, false);
        let note_w = ui::width(s.note);
        let end = w.saturating_sub(1);
        let room = end.saturating_sub(x + if note_w > 0 { note_w + 1 } else { 0 });
        grid.text(body, x, y, &ui::fit(s.title, room), tc, false);
        if note_w > 0 {
            grid.text(body, end.saturating_sub(note_w), y, s.note, g.dim, false);
        }
    }
}

const TODOS: [(&str, &str); 6] = [
    ("x", "Read outer_layout.rs and sidebar.rs"),
    ("x", "List the scenes and their sizes"),
    ("●", "Render the git strip"),
    (" ", "Render the panel views"),
    (" ", "Look at every PNG"),
    (" ", "Run fmt and clippy for the crate"),
];

fn todo(grid: &mut Grid, body: Rect) {
    let g = grid.g;
    let w = body.cols as usize;
    for (i, (mark, text)) in TODOS.iter().enumerate() {
        let (m, mc, tc) = match *mark {
            "x" => ("[x]", g.dim, g.dim),
            "●" => (" ● ", g.normal, g.normal),
            _ => ("[ ]", g.normal, g.normal),
        };
        let x = grid.text(body, 1, i, m, mc, false);
        let x = grid.text(body, x, i, " ", g.dim, false);
        grid.text(body, x, i, &ui::fit(text, w.saturating_sub(x + 1)), tc, false);
    }
}

const DIAGRAM: [&str; 11] = [
    "┌──────────┐   ┌──────────┐",
    "│  claude  │──▶│  hooks   │",
    "└──────────┘   └────┬─────┘",
    "                    │",
    "┌──────────┐   ┌────▼─────┐",
    "│   GUI    │◀──│  daemon  │",
    "└────┬─────┘   └──────────┘",
    "     │",
    "┌────▼─────┐",
    "│  panel   │",
    "└──────────┘",
];

fn diagram(grid: &mut Grid, body: Rect) {
    let g = grid.g;
    for (y, line) in DIAGRAM.iter().enumerate() {
        grid.text(body, 2, y, line, g.normal, false);
    }
}

fn ball_frame(w: usize, h: usize, n: u32) -> Vec<String> {
    let mut rows = vec![vec![' '; w]; h];
    let spin = ['|', '/', '-', '\\'][(n % 4) as usize];
    let head = format!(" ball-demo  frame {n:04}  10 fps {spin}");
    for (c, ch) in rows[0].iter_mut().zip(head.chars()) {
        *c = ch;
    }
    if h < 5 || w < 8 {
        return rows.into_iter().map(|r| r.into_iter().collect()).collect();
    }
    let (top, bot, left, right) = (1, h - 1, 0, w - 1);
    for y in [top, bot] {
        rows[y][left..=right].fill('-');
    }
    for row in rows.iter_mut().take(bot).skip(top + 1) {
        row[left] = '|';
        row[right] = '|';
    }
    for (y, x) in [(top, left), (top, right), (bot, left), (bot, right)] {
        rows[y][x] = '+';
    }
    let floor = bot - 1;
    for c in rows[floor].iter_mut().take(right).skip(left + 1) {
        *c = '.';
    }
    let span = (right - left - 2) as u32;
    let lift = (floor - top - 2) as f32;
    let at = |k: u32| -> (usize, usize) {
        let t = k % (2 * span);
        let x = if t < span { t } else { 2 * span - t };
        let phase = (k % 14) as f32 / 14.0;
        let y = floor as f32 - 1.0 - (std::f32::consts::PI * phase).sin() * lift;
        (left + 1 + x as usize, y.round().clamp((top + 1) as f32, (floor - 1) as f32) as usize)
    };
    for (back, ch) in [(3u32, '.'), (2, 'o'), (1, 'o')] {
        if let Some(k) = n.checked_sub(back) {
            let (x, y) = at(k);
            rows[y][x] = ch;
        }
    }
    let (x, y) = at(n);
    rows[floor][x] = '_';
    rows[y][x] = 'O';
    rows.into_iter().map(|r| r.into_iter().collect()).collect()
}

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

fn edge_glyph(bits: u8) -> &'static str {
    match bits {
        b if b == UP | DOWN => "│",
        b if b == UP | DOWN | LEFT | RIGHT => "┼",
        b if b == UP | LEFT => "┘",
        b if b == UP | RIGHT => "└",
        b if b == DOWN | LEFT => "┐",
        b if b == DOWN | RIGHT => "┌",
        b if b == UP | DOWN | LEFT => "┤",
        b if b == UP | DOWN | RIGHT => "├",
        b if b == UP | LEFT | RIGHT => "┴",
        b if b == DOWN | LEFT | RIGHT => "┬",
        _ => "─",
    }
}

struct Node {
    step: usize,
    depth: usize,
    row: usize,
}

const NODES: [Node; 7] = [
    Node { step: 0, depth: 0, row: 0 },
    Node { step: 1, depth: 0, row: 6 },
    Node { step: 2, depth: 1, row: 0 },
    Node { step: 6, depth: 1, row: 6 },
    Node { step: 3, depth: 2, row: 0 },
    Node { step: 7, depth: 3, row: 0 },
    Node { step: 8, depth: 4, row: 3 },
];

const EDGES: [(usize, usize); 6] = [(0, 2), (1, 3), (2, 4), (4, 5), (5, 6), (3, 6)];

fn graph_overlay(grid: &mut Grid, area: Rect) {
    let g = grid.g;
    grid.fill(area, " ", g.normal);
    let w = area.cols as usize;
    let x = grid.text(area, 1, 0, "Workflow", g.strong, true);
    let right = format!("{} of {} done", top_done(), top_steps());
    let rx = w.saturating_sub(ui::width(&right) + 2);
    grid.text(area, x + 2, 0, &ui::fit(GOAL, rx.saturating_sub(x + 4)), g.normal, false);
    grid.text(area, rx, 0, &right, g.dim, false);
    let top = 3usize;
    let cw = w.saturating_sub(4) / 5;
    let node_x = |d: usize| 2 + d * cw;
    let label = |s: &Step| format!("{} {}", glyph_of(s.st), s.title);
    let len = |n: &Node| ui::width(&ui::fit(&label(&STEPS[n.step]), cw.saturating_sub(5)));
    let mut bits: HashMap<(usize, usize), u8> = HashMap::new();
    for (a, b) in EDGES {
        let (na, nb) = (&NODES[a], &NODES[b]);
        let (xs, ys) = (node_x(na.depth) + len(na) + 1, top + na.row);
        let (xe, ye) = (node_x(nb.depth).saturating_sub(2), top + nb.row);
        let mid = node_x(nb.depth).saturating_sub(3).max(xs);
        let mut path = vec![(xs, ys)];
        let mut p = (xs, ys);
        while p.0 < mid {
            p.0 += 1;
            path.push(p);
        }
        while p.1 != ye {
            p.1 = if ye > p.1 { p.1 + 1 } else { p.1 - 1 };
            path.push(p);
        }
        while p.0 < xe {
            p.0 += 1;
            path.push(p);
        }
        *bits.entry(path[0]).or_default() |= LEFT;
        if let Some(&end) = path.last() {
            *bits.entry(end).or_default() |= RIGHT;
        }
        for pair in path.windows(2) {
            let (u, v) = (pair[0], pair[1]);
            let (du, dv) = if v.0 > u.0 {
                (RIGHT, LEFT)
            } else if v.1 > u.1 {
                (DOWN, UP)
            } else {
                (UP, DOWN)
            };
            *bits.entry(u).or_default() |= du;
            *bits.entry(v).or_default() |= dv;
        }
    }
    for ((x, y), b) in &bits {
        grid.text(area, *x, *y, edge_glyph(*b), g.dim, false);
    }
    let colour = |s: &Step| match s.st {
        St::Done => g.dim,
        St::Running => g.normal,
        St::Waiting | St::Blocked => g.dim,
    };
    for n in &NODES {
        let s = &STEPS[n.step];
        let x = node_x(n.depth);
        grid.text(area, x, top + n.row, &ui::fit(&label(s), cw.saturating_sub(5)), colour(s), false);
    }
    let parent = &NODES[4];
    let kids: Vec<usize> = (parent.step + 1..STEPS.len()).take_while(|&i| STEPS[i].child).collect();
    for (k, &i) in kids.iter().enumerate() {
        let s = &STEPS[i];
        let y = top + parent.row + 1 + k;
        let x = node_x(parent.depth);
        let tree = if k + 1 == kids.len() { "└ " } else { "├ " };
        let selected = s.agent == Some(STRIP_AGENT);
        let tc = if selected { g.strong } else { colour(s) };
        if selected {
            grid.text(area, x, y, "›", g.normal, false);
        }
        let x = grid.text(area, x + 1, y, tree, g.dim, false);
        grid.text(area, x, y, &ui::fit(&label(s), cw.saturating_sub(2)), tc, false);
    }
    let info_y = top + 10;
    let x = grid.text(area, 2, info_y, "Render the git strip", g.strong, false);
    grid.text(area, x, info_y, "  part of 4", g.dim, false);
    let keys = "↑↓←→ select · Enter open the agent · Esc close";
    grid.text(area, 1, area.rows.saturating_sub(1) as usize, keys, g.dim, false);
}

fn render(painter: &mut Painter, snap: &Snapshot) -> Canvas {
    let pad = PaddingStyle { min: (10, 6), balance: false, ..Default::default() };
    let layout = Layout { cell: painter.cell_metrics(), padding: pad.min, balance: pad.balance };
    let (w, h) = layout.window_size(snap.cols, snap.rows);
    let mut cv = Canvas::new(w, h);
    let (ox, oy) = layout.origin(w, h, snap.cols, snap.rows);
    cv.fill(cv.bounds(), snap.default_bg);
    let dirty = vec![true; snap.rows as usize];
    let scene = Scene { snap, dirty: &dirty, full: true, focused: true, preedit: None, hover_link: None, images: &[] };
    for y in 0..snap.rows {
        painter.paint_row(&mut cv, (ox as i32, oy as i32), &scene, y, pad);
    }
    painter.paint_vertical_padding(&mut cv, (ox as i32, oy as i32), &scene, true, pad);
    painter.paint_vertical_padding(&mut cv, (ox as i32, oy as i32), &scene, false, pad);
    cv
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn png(w: u32, h: u32, pixels: &[u32]) -> Vec<u8> {
    let rgba: Vec<u8> = pixels.iter().flat_map(|&p| (p | 0xff00_0000).rotate_left(8).to_be_bytes()).collect();
    let mut raw = Vec::with_capacity(rgba.len() + h as usize);
    for row in rgba.chunks(w as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, c) in chunks.iter().enumerate() {
        z.push(u8::from(i + 1 == chunks.len()));
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(body);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = vec![];
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

fn ui_greys(g: &Greys) -> [Rgb; 5] {
    [g.bg, g.bar, g.dim, g.normal, g.strong]
}

#[test]
fn every_scene_is_grey_and_keeps_the_chat_wide() {
    let t = Theme::default();
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let allowed = ui_greys(&g);
    for sc in scenes() {
        let (r, snap) = draw(&t, &sc);
        assert_eq!(snap.cells.len(), sc.input.cols as usize * sc.input.rows as usize, "{}", sc.name);
        for c in snap.cells.iter().filter(|c| c.flags.has(CellFlags::HAETTY_UI)) {
            for col in [c.fg, c.bg].into_iter().flatten() {
                assert!(allowed.contains(&col), "{}: a haetty cell {:?} has the colour {col:?}", sc.name, c.text);
            }
        }
        if matches!(r.strip, StripPlace::Shown(_)) {
            assert!(r.terminal.cols >= outer_layout::need_cols(sc.input.panes.two, 80), "{}", sc.name);
        }
    }
}

fn region_text(snap: &Snapshot, r: Rect) -> String {
    let mut out = String::new();
    for y in r.y..r.y + r.rows {
        for x in r.x..r.x + r.cols {
            out.push_str(&snap.cells[y as usize * snap.cols as usize + x as usize].text);
        }
        out.push('\n');
    }
    out
}

fn shot(name: &str) -> (Regions, Snapshot) {
    let t = Theme::default();
    let all = scenes();
    let sc = all.iter().find(|s| s.name == name).expect("scene");
    draw(&t, sc)
}

#[test]
fn the_sides_follow_the_focused_pane() {
    let (left_r, left) = shot("lo-6-multiview");
    let (right_r, right) = shot("lo-6b-multiview-right");
    let (StripPlace::Shown(ls), StripPlace::Shown(rs)) = (left_r.strip, right_r.strip) else { panic!("strip hidden") };
    assert_eq!(ls, rs);
    assert!(region_text(&left, ls.graph).contains("repository"));
    assert!(region_text(&right, rs.graph).contains('●'));
    let (SidePlace::Docked(lside), SidePlace::Docked(rside)) = (left_r.sidebar, right_r.sidebar) else {
        panic!("sidebar not docked")
    };
    assert_eq!(lside.rect, rside.rect);
    let ltext = region_text(&left, lside.rect);
    assert!(ltext.contains("notes") && !ltext.contains("Agents"), "{ltext}");
    assert!(region_text(&right, rside.rect).contains("Agents"));
}

#[test]
fn a_folded_panel_names_its_unfold_key() {
    for name in ["lo-5-no-workflow", "lo-11-panel-folded"] {
        let (r, snap) = shot(name);
        let SidePlace::Docked(side) = r.sidebar else { panic!("{name}: sidebar not docked") };
        let p = side.panel.expect("panel");
        let title = region_text(&snap, p.title);
        assert!(p.folded && title.contains(FOLD_KEY) && title.contains('▸'), "{name}: {title}");
    }
    let (r, snap) = shot("lo-1-wide");
    let SidePlace::Docked(side) = r.sidebar else { panic!("sidebar not docked") };
    let title = region_text(&snap, side.panel.expect("panel").title);
    assert!(title.contains(VIEW_KEY) && title.contains(&format!("{} of {}", top_done(), top_steps())), "{title}");
}

#[test]
fn the_ball_moves_between_frames() {
    let a = ball_frame(41, 13, 42);
    let b = ball_frame(41, 13, 47);
    assert_eq!(a.len(), 13);
    assert!(a.iter().all(|l| l.chars().count() == 41));
    assert_ne!(a, b);
    assert_eq!(a.iter().flat_map(|l| l.chars()).filter(|&c| c == 'O').count(), 1);
}

#[test]
#[ignore]
fn update_layout_dumps() {
    let Some(dir) = std::env::var_os("HAETTY_LOOK_DIR").map(PathBuf::from) else { return };
    let fonts = Fonts::load(Some(FONT)).expect("fonts load");
    assert!(fonts.has_family(FONT), "{FONT} is required for the layout prototypes: install the IBM Plex fonts");
    let mut painter = Painter::new(fonts, PX);
    let t = Theme::default();
    painter.set_look(Look::of(&t));
    std::fs::create_dir_all(&dir).expect("look dir");
    for sc in scenes() {
        let (r, snap) = draw(&t, &sc);
        let cv = render(&mut painter, &snap);
        let path = dir.join(format!("{}.png", sc.name));
        std::fs::write(&path, png(cv.width, cv.height, &cv.pixels)).expect("write png");
        println!(
            "{} {}x{} cells {}x{} px terminal {}x{} strip {:?} sidebar {}",
            path.display(),
            sc.input.cols,
            sc.input.rows,
            cv.width,
            cv.height,
            r.terminal.cols,
            r.terminal.rows,
            match r.strip {
                StripPlace::Shown(s) => format!("shown {}", s.width),
                StripPlace::Hidden(h) => format!("hidden {h:?}"),
            },
            match r.sidebar {
                SidePlace::Docked(s) => format!("docked {} panel {:?}", s.rect.cols, s.panel.map(|p| p.folded)),
                SidePlace::Over(_) => "over".into(),
                SidePlace::Narrow => "narrow".into(),
                SidePlace::Off => "off".into(),
            }
        );
    }
}
