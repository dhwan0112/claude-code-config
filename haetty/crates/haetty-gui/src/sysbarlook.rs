use std::path::PathBuf;

use haetty_core::theme::Theme;
use haetty_core::{Cell, CellFlags, Cursor, CursorShape, Rgb, Snapshot};
use haetty_proto::query::GitSummary;
use haetty_proto::wire::{Attention, ClaudeInfo, EditMeta, EditView, FileStat, Limit, Secret, SnapStatus, Worker};

use crate::diffview::{DiffLayoutPref, DiffView};
use crate::font::Fonts;
use crate::geom::Layout;
use crate::panes::{Rect, Sep};
use crate::render::canvas::{pack, Canvas};
use crate::render::paint::{Look, Painter};
use crate::render::{PaddingStyle, Scene};
use crate::sysbar::{self, Bar, BarInput, Card, Form, Room, Side, Slots};
use crate::ui::{self, Compose, Greys, PaneArea, TabView};

const PX: f32 = 13.0 * 96.0 / 72.0;
const NOW_MS: u64 = 1_793_880_000_000;
const FONT: &str = "IBM Plex Mono";
const SIDEBAR: u16 = 42;
const SIDEBAR_MIN_COLS: u16 = 121;
const PANE_MIN: u16 = 80;
const STRIP: u16 = 12;
const DIFF_SPLIT: u16 = 100;
const DIFF_KEY: &str = "Ctrl+Shift+D";
const LINK: &str = "https://example.com/docs/sysbar/candidates.html";
const PROMPT: Rgb = Rgb { r: 120, g: 190, b: 120 };
const GAP_PX: u32 = 24;

const THEMES: [(&str, &str); 3] = [
    ("IBM 5153 CGA", "ibm-5153-cga"),
    ("haetty classic", "haetty-classic"),
    ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
];

const LANES: [&str; 14] = ["●", "●", "│ ●", "●─╯", "●", "○─╮", "│ ●", "●─╯", "●", "│ ●", "│ │ ●", "│ ●─╯", "●─╯", "●"];

const CHAT: [&str; 13] = [
    "> Show CPU, RAM and every graphics card at the bottom right, like taskbar-usage",
    "",
    "● I'll lay the bar out as a pure function first, then draw the candidates.",
    "",
    "● Write(crates/haetty-gui/src/sysbar.rs)",
    "  ⎿  Wrote 520 lines to crates/haetty-gui/src/sysbar.rs",
    "",
    "● Bash(cargo test -p haetty-gui --bin haetty sysbar::)",
    "  ⎿  test result: ok. 14 passed; 0 failed",
    "",
    "● Every card keeps a cell of its own width; a value change never moves one.",
    "",
    "",
];

const TESTS: [&str; 6] = [
    "values_are_four_columns_right_aligned",
    "the_one_line_form_reads_like_taskbar_usage",
    "widths_never_follow_values",
    "the_ladder_steps_down_by_window_width_only",
    "an_unplugged_card_keeps_its_slot_until_the_next_act",
    "a_plugged_card_waits_for_the_next_act",
];

const DIFF_BEFORE: &str = "fn main() {\n    let n = 3;\n    println!(\"{n}\");\n    run(n);\n}\n";
const DIFF_AFTER: &str = "fn main() {\n    let n = 4;\n    println!(\"n = {n}\");\n    run(n);\n}\n";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Cand {
    Ga1,
    Ga2,
    Na,
}

impl Cand {
    fn slug(self) -> &'static str {
        match self {
            Cand::Ga1 => "ga1",
            Cand::Ga2 => "ga2",
            Cand::Na => "na",
        }
    }
}

fn side_slug(side: Side) -> &'static str {
    match side {
        Side::Right => "right",
        Side::Left => "left",
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Claude,
    Shell,
    Panes,
}

#[derive(Clone, Debug)]
struct Shot {
    cand: Cand,
    side: Side,
    scene: &'static str,
    cols: u16,
    rows: u16,
    kind: Kind,
    tabs: usize,
    input: BarInput,
    slots: Slots,
    form: Form,
    hint: Option<&'static str>,
    link: bool,
    long: bool,
    hidden: bool,
    hover: bool,
    dock: bool,
}

impl Shot {
    fn name(&self) -> String {
        format!("{}-{}-{}", self.cand.slug(), side_slug(self.side), self.scene)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Used {
    Row,
    Chat,
    Merged,
    Block,
    Strip,
}

struct Drawn {
    snap: Snapshot,
    bar: Bar,
    at: (usize, usize),
    terms: Vec<(u16, u16)>,
    hint: Option<(usize, usize, usize)>,
    gear: Option<(usize, usize)>,
    mark: Option<(usize, usize)>,
    used: Used,
}

type Parts = (Snapshot, Bar, (usize, usize), Vec<(u16, u16)>, Option<(usize, usize, usize)>);

fn kdh02() -> BarInput {
    BarInput {
        cpu: Some(12),
        ram: Some(48),
        gpus: vec![
            Card::new("0000:c5:00.0", "780M", Some(3)),
            Card::new("0000:03:00.0", "B580", Some(71)),
            Card::new("0000:07:00.0", "7800", Some(9)),
        ],
    }
}

fn kramers() -> BarInput {
    BarInput { cpu: Some(7), ram: Some(41), gpus: vec![Card::new("0000:00:02.0", "620", Some(2))] }
}

fn shot(cand: Cand, side: Side, scene: &'static str, cols: u16, rows: u16, kind: Kind) -> Shot {
    let input = kdh02();
    Shot {
        cand,
        side,
        scene,
        cols,
        rows,
        kind,
        tabs: 1,
        slots: Slots::freeze(&input),
        input,
        form: Form::One,
        hint: None,
        link: false,
        long: false,
        hidden: false,
        hover: false,
        dock: false,
    }
}

fn base(cand: Cand, side: Side) -> Vec<Shot> {
    let s = |scene, cols, rows, kind| shot(cand, side, scene, cols, rows, kind);
    vec![
        s("cc-sidebar", 160, 40, Kind::Claude),
        Shot { hidden: true, ..s("cc-hidden", 160, 40, Kind::Claude) },
        Shot { tabs: 2, ..s("shell-sidebar", 160, 40, Kind::Shell) },
        Shot { tabs: 2, ..s("shell-narrow", 120, 36, Kind::Shell) },
        s("narrow", 120, 36, Kind::Claude),
        s("panes-sidebar", 250, 50, Kind::Panes),
        s("panes-undocked", 180, 40, Kind::Panes),
        s("w121", 121, 36, Kind::Claude),
        s("w70", 70, 24, Kind::Claude),
    ]
}

fn recommended(side: Side) -> Vec<Shot> {
    let s = |scene, cols, rows, kind| shot(Cand::Ga1, side, scene, cols, rows, kind);
    let mut plugged = kdh02();
    plugged.gpus.insert(1, Card::new("0000:02:00.0", "A770", Some(30)));
    let mut removed = kdh02();
    removed.gpus.retain(|c| c.name != "B580");
    let mut unreadable = kdh02();
    unreadable.gpus[2].percent = None;
    let hot = |scene, input: BarInput, slots: Slots| Shot { input, slots, ..s(scene, 120, 30, Kind::Shell) };
    let one = kramers();
    let lost = Some(crate::hosts::LOST_LINE);
    vec![
        hot("hot-0-before", kdh02(), Slots::freeze(&kdh02())),
        hot("hot-1-plugged", plugged.clone(), Slots::freeze(&kdh02())),
        hot("hot-2-after-act", plugged.clone(), Slots::freeze(&plugged)),
        hot("hot-3-removed", removed, Slots::freeze(&kdh02())),
        Shot { input: unreadable, ..s("unreadable", 120, 36, Kind::Claude) },
        s("forms-one", 120, 30, Kind::Shell),
        Shot { form: Form::Two, ..s("forms-two", 120, 30, Kind::Shell) },
        Shot { long: true, ..s("long-status", 120, 36, Kind::Claude) },
        Shot { hint: lost, ..s("hint", 120, 36, Kind::Claude) },
        Shot { hint: lost, ..s("hint-sidebar", 160, 40, Kind::Claude) },
        Shot { hover: true, ..s("hover-gear", 120, 36, Kind::Shell) },
        Shot { link: true, ..s("link", 120, 36, Kind::Shell) },
        Shot { dock: true, ..s("dock", 230, 40, Kind::Claude) },
        Shot { slots: Slots::freeze(&one), input: one, ..s("single-620", 160, 40, Kind::Claude) },
        s("ladder-78", 78, 24, Kind::Shell),
        s("ladder-72", 72, 24, Kind::Shell),
        s("ladder-60", 60, 24, Kind::Shell),
        Shot { hint: lost, ..s("ladder-48", 48, 24, Kind::Shell) },
    ]
}

fn shots() -> Vec<Shot> {
    let mut out = vec![];
    for side in [Side::Right, Side::Left] {
        out.extend(base(Cand::Ga1, side));
        out.extend(recommended(side));
        out.extend(base(Cand::Ga2, side));
        out.push(Shot { long: true, ..shot(Cand::Ga2, side, "long-status", 120, 36, Kind::Claude) });
        out.push(Shot { hint: Some(crate::hosts::LOST_LINE), ..shot(Cand::Ga2, side, "hint", 120, 36, Kind::Claude) });
        out.extend(base(Cand::Na, side));
    }
    out
}

fn claude_info(long: bool) -> ClaudeInfo {
    let mut limits = vec![Limit { name: "five_hour".into(), used_pct: 12.0, resets_at: Some(1_793_890_800) }];
    if long {
        limits.push(Limit { name: "seven_day".into(), used_pct: 34.0, resets_at: Some(1_794_200_000) });
        limits.push(Limit { name: "spend_limit".into(), used_pct: 8.0, resets_at: None });
    }
    ClaudeInfo {
        model: "claude-opus".into(),
        context_pct: Some(42.0),
        context_size: Some(200_000),
        limits,
        cost_usd: Some(if long { 14.56 } else { 1.23 }),
        lines_added: 212,
        lines_removed: 4,
        files_changed: if long { 12 } else { 3 },
        edits: 5,
        busy: long,
        last_edit: Some(EditMeta {
            path: "crates/haetty-gui/src/sysbar.rs".into(),
            agent: "main".into(),
            at_ms: NOW_MS - 20_000,
            added: 212,
            removed: 4,
            diffable: true,
        }),
        effort: "high".into(),
        workers: vec![
            Worker {
                id: "w2".into(),
                kind: "Plan".into(),
                model: "claude-sonnet-5-5".into(),
                started_ms: NOW_MS - 30_000,
                tool: "Read".into(),
                target: "draw.rs".into(),
                depth: 1,
                ..Default::default()
            },
            Worker {
                id: "w1".into(),
                kind: "Explore".into(),
                model: "claude-haiku-5-5".into(),
                started_ms: NOW_MS - 95_000,
                ended_ms: Some(NOW_MS - 50_000),
                calls: 7,
                depth: 1,
                ..Default::default()
            },
        ],
        files: vec![FileStat {
            path: "crates/haetty-gui/src/sysbar.rs".into(),
            added: 212,
            removed: 4,
            edits: 2,
            at_ms: NOW_MS - 20_000,
        }],
        updated_ms: NOW_MS - 2_000,
        ..Default::default()
    }
}

fn diff_view() -> DiffView {
    let e = EditView {
        meta: EditMeta {
            path: "/work/haetty/src/main.rs".into(),
            agent: "main".into(),
            at_ms: 0,
            added: 2,
            removed: 2,
            diffable: true,
        },
        status: SnapStatus::Copied,
        before: Secret(DIFF_BEFORE.into()),
        after: Secret(DIFF_AFTER.into()),
    };
    let mut v = DiffView::new(Some(&e));
    v.set_root("/work/haetty");
    v.set_layout(DiffLayoutPref::Auto, DIFF_SPLIT as usize);
    v
}

fn screen(t: &Theme, cols: u16, rows: u16, lines: &[String], cursor: Option<(u16, u16)>) -> Snapshot {
    let (fg, bg) = (t.foreground, t.background);
    let mut grid = vec![vec![Cell::default(); cols as usize]; rows as usize];
    for (row, line) in grid.iter_mut().zip(lines) {
        let (x, rest) = match line.strip_prefix("$ ") {
            Some(rest) => (ui::put(row, 0, "$ ", PROMPT, bg, true), rest),
            None => (0, line.as_str()),
        };
        ui::put(row, x, rest, fg, bg, false);
    }
    Snapshot {
        cols,
        rows,
        cells: grid.into_iter().flatten().collect(),
        cursor: cursor.map(|(x, y)| Cursor { x, y, shape: CursorShape::Block, blinking: false }),
        default_fg: fg,
        default_bg: bg,
        cursor_color: t.cursor_color,
        ..Default::default()
    }
}

fn claude_screen(t: &Theme, cols: u16, rows: u16) -> Snapshot {
    let rule = "─".repeat(cols as usize);
    let tail = [rule.clone(), "> ".to_string(), rule, "  ⏵⏵ accept edits on (shift+tab to cycle)".to_string()];
    let room = (rows as usize).saturating_sub(tail.len());
    let mut lines: Vec<String> = CHAT.iter().take(room).map(|s| s.to_string()).collect();
    lines.resize(room, String::new());
    lines.extend(tail);
    let at = (rows as usize).saturating_sub(3) as u16;
    screen(t, cols, rows, &lines, Some((2, at)))
}

fn shell_screen(t: &Theme, cols: u16, rows: u16) -> Snapshot {
    let n = rows as usize;
    let mut lines = vec![
        "$ cargo test -p haetty-gui --bin haetty sysbar::".to_string(),
        "   Compiling haetty-gui v0.13.0 (/work/haetty/crates/haetty-gui)".to_string(),
        "    Finished `test` profile [unoptimized + debuginfo] target(s) in 41.07s".to_string(),
        "     Running unittests src/main.rs (target/debug/deps/haetty-3f1c2a)".to_string(),
        String::new(),
    ];
    let mut i = 0;
    while lines.len() + 3 < n {
        lines.push(format!("test sysbar::tests::{} ... ok", TESTS[i % TESTS.len()]));
        i += 1;
    }
    lines.push(String::new());
    lines.push(format!("test result: ok. {i} passed; 0 failed; 0 ignored"));
    lines.push("$ ".to_string());
    lines.truncate(n);
    let at = lines.len().saturating_sub(1) as u16;
    screen(t, cols, rows, &lines, Some((2, at)))
}

fn sidebar(t: &Theme, kind: Kind, info: &ClaudeInfo, rows: u16) -> Vec<Vec<Cell>> {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let git = GitSummary {
        top: "/work/haetty".into(),
        files: vec![("crates/haetty-gui/src/sysbar.rs".into(), 212, 0), ("docs/design/23-sysbar.md".into(), 300, 0)],
        untracked: 1,
    };
    let m = crate::sidebar::Model {
        claude: (kind != Kind::Shell).then_some(info),
        folder: "~/work/haetty".into(),
        root: "/work/haetty".into(),
        branch: Some("haetty/sysbar".into()),
        git: (kind == Kind::Shell).then_some(&git),
        workers: &[],
        log: &[],
        unintegrated: false,
        proxy_missing: false,
        folded: &[],
        hidden: &[],
        tokens: None,
        lessons: None,
        tools: None,
        mark: false,
        now_ms: NOW_MS,
        selected: None,
        keys: false,
        host: None,
        bridged: false,
        status_only: false,
        processes: None,
    };
    crate::sidebar::draw(&m, SIDEBAR as usize, rows as usize, g).0
}

fn tab_bar(kind: Kind, cols: u16, g: Greys) -> Vec<Cell> {
    let names: &[&str] = if kind == Kind::Shell { &["bash", "claude"] } else { &["claude", "bash"] };
    let tabs: Vec<TabView> = names
        .iter()
        .map(|name| TabView {
            name,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
        })
        .collect();
    ui::tab_bar(&tabs, 0, cols as usize, g)
}

fn docked(s: &Shot) -> bool {
    if s.hidden {
        return false;
    }
    match s.kind {
        Kind::Panes => s.cols >= 2 * PANE_MIN + 1 + SIDEBAR,
        _ => crate::sidebar::docked_cols(s.cols, true, SIDEBAR_MIN_COLS, SIDEBAR, true) > 0,
    }
}

fn strip_shown(s: &Shot, side: u16, dock: u16) -> bool {
    let need = if s.kind == Kind::Panes { 2 * PANE_MIN + 1 } else { PANE_MIN };
    (side > 0 || s.hidden) && s.cols >= STRIP + side + dock + need
}

struct Body {
    rows: u16,
    area: Rect,
    status: Option<Vec<Cell>>,
    mark: bool,
    panel: Option<Vec<Vec<Cell>>>,
    gear: bool,
    dock: u16,
}

fn compose(t: &Theme, s: &Shot, info: &ClaudeInfo, b: Body, diff: Option<&DiffView>) -> (Snapshot, Vec<(u16, u16)>) {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let mut rects = vec![];
    let mut sep = None;
    if s.kind == Kind::Panes {
        let l = (b.area.cols - 1) / 2;
        rects.push((Kind::Claude, Rect { cols: l, ..b.area }));
        rects.push((Kind::Shell, Rect { x: b.area.x + l + 1, cols: b.area.cols - 1 - l, ..b.area }));
        sep = Some(Sep::Col { x: b.area.x + l, y: b.area.y, rows: b.area.rows });
    } else {
        rects.push((s.kind, b.area));
    }
    let statuses: Vec<Option<Vec<Cell>>> = rects
        .iter()
        .map(|(k, r)| match (s.kind, k) {
            (Kind::Panes, Kind::Claude) if b.panel.is_none() => {
                Some(ui::status_row_gear(Some(info), r.cols as usize, g, DIFF_KEY, false, false, b.mark))
            }
            (Kind::Panes, _) => None,
            _ => b.status.clone(),
        })
        .collect();
    let screens: Vec<Snapshot> = rects
        .iter()
        .zip(&statuses)
        .map(|((k, r), st)| {
            let rows = r.rows - u16::from(st.is_some());
            if *k == Kind::Claude {
                claude_screen(t, r.cols, rows)
            } else {
                shell_screen(t, r.cols, rows)
            }
        })
        .collect();
    let terms = screens.iter().map(|sc| (sc.cols, sc.rows)).collect();
    let panes: Vec<PaneArea> = rects
        .iter()
        .zip(&screens)
        .zip(statuses)
        .enumerate()
        .map(|(i, (((_, r), sc), st))| PaneArea {
            rect: *r,
            bar: None,
            more: None,
            screen: Some(sc),
            status: st,
            focused: i == 0,
        })
        .collect();
    let top = s.tabs >= 2;
    let snap = Compose {
        screen: &screens[0],
        accents: &t.palette,
        cols: s.cols,
        rows: b.rows,
        tab_bar: top.then(|| tab_bar(s.kind, s.cols, g)),
        status: None,
        panel: b.panel,
        diff,
        dock: b.dock as usize,
        palette: None,
        hint: None,
        link: None,
        settings: None,
        gear: b.gear.then_some(ui::Gear {
            col: s.cols as usize - 1,
            row: b.rows as usize - 1,
            text: ui::GEAR,
            hover: false,
        }),
        panes,
        sep,
    }
    .build();
    (snap, terms)
}

fn ui_cells(cells: &mut [Cell]) {
    for c in cells {
        c.flags.0 |= CellFlags::HAETTY_UI;
    }
}

fn put_row(snap: &mut Snapshot, y: usize, cells: &[Cell]) {
    put_at(snap, y, 0, cells);
}

fn put_at(snap: &mut Snapshot, y: usize, x0: usize, cells: &[Cell]) {
    let cols = snap.cols as usize;
    for (x, c) in cells.iter().enumerate().take(cols.saturating_sub(x0)) {
        let mut c = c.clone();
        c.flags.0 |= CellFlags::HAETTY_UI;
        snap.cells[y * cols + x0 + x] = c;
    }
}

fn row_of(snap: &Snapshot, y: usize) -> Vec<Cell> {
    let cols = snap.cols as usize;
    snap.cells[y * cols..(y + 1) * cols].to_vec()
}

fn band(row: &mut [Cell], span: (usize, usize), text: &str, fg: Rgb, g: Greys, right: bool) -> Option<(usize, usize)> {
    let (from, to) = (span.0, span.1.min(row.len()));
    if to <= from + 2 {
        return None;
    }
    let t = ui::fit(text, to - from - 2);
    let w = ui::width(&t) + 2;
    let x0 = if right { to - w } else { from };
    for c in &mut row[x0..x0 + w] {
        *c = ui::blank(fg, g.bar);
    }
    ui::put(&mut row[..x0 + w], x0 + 1, &t, fg, g.bar, false);
    Some((x0, x0 + w))
}

fn overlay_hint(snap: &mut Snapshot, y: usize, span: (usize, usize), text: &str, g: Greys) -> (usize, usize, usize) {
    let mut row = row_of(snap, y);
    let (x0, x1) = band(&mut row, span, text, g.normal, g, true).unwrap_or((span.1, span.1));
    put_at(snap, y, x0, &row[x0..x1]);
    (y, x0, x1)
}

fn place_hint(
    s: &Shot,
    snap: &mut Snapshot,
    bar: &Bar,
    y: usize,
    above: (usize, usize, usize),
    g: Greys,
) -> Option<(usize, usize, usize)> {
    let h = s.hint?;
    Some(match bar.place() {
        Some(span) => overlay_hint(snap, y, span, h, g),
        None => overlay_hint(snap, above.0, (above.1, above.2), h, g),
    })
}

fn place_link(s: &Shot, snap: &mut Snapshot, bar: &Bar, y: usize, g: Greys) {
    if let (true, Some(span)) = (s.link, bar.place()) {
        let mut row = row_of(snap, y);
        if let Some((x0, x1)) = band(&mut row, span, LINK, g.dim, g, false) {
            put_at(snap, y, x0, &row[x0..x1]);
        }
    }
}

fn gear_at(snap: &mut Snapshot, x: usize, y: usize, g: Greys, hover: bool) {
    let cols = snap.cols as usize;
    let bg = snap.cells[y * cols + x].bg.unwrap_or(g.bg);
    let fg = if hover { g.normal } else { g.dim };
    let mut c = Cell { text: ui::GEAR.into(), ..ui::blank(fg, bg) };
    c.flags.0 |= CellFlags::HAETTY_UI;
    snap.cells[y * cols + x] = c;
}

fn find_text(snap: &Snapshot, text: &str) -> Option<(usize, usize)> {
    let cols = snap.cols as usize;
    snap.cells.iter().position(|c| c.text == text).map(|i| (i % cols, i / cols))
}

fn draw_row(t: &Theme, s: &Shot, info: &ClaudeInfo, f: Facts, diff: Option<&DiffView>) -> Parts {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let (cols, rows) = (s.cols as usize, s.rows as usize);
    let bar = sysbar::lay(&s.input, &s.slots, Room::row(cols), s.form, s.side);
    let r = s.rows - bar.rows as u16;
    let status =
        f.single_cc.then(|| ui::status_row_gear(Some(info), f.chat as usize, g, DIFF_KEY, false, true, f.mark));
    let body = Body {
        rows: r,
        area: Rect { x: 0, y: f.top, cols: f.chat, rows: r - f.top },
        status,
        mark: f.mark,
        panel: (f.side > 0).then(|| sidebar(t, s.kind, info, r - f.top)),
        gear: false,
        dock: f.dock,
    };
    let (mut snap, terms) = compose(t, s, info, body, diff);
    for y in 0..bar.rows {
        let mut row = vec![ui::blank(g.dim, g.bg); cols];
        bar.paint(y, &mut row, g, g.bg);
        ui_cells(&mut row);
        snap.cells.extend(row);
    }
    snap.rows = s.rows;
    let last = rows - 1;
    if f.cc || f.side > 0 || s.hover {
        gear_at(&mut snap, cols - 1, last, g, s.hover);
    }
    place_link(s, &mut snap, &bar, last, g);
    let hint = place_hint(s, &mut snap, &bar, last, (r as usize - 1, 0, cols), g);
    let at = (bar.x0, r as usize);
    (snap, bar, at, terms, hint)
}

fn draw_chat(t: &Theme, s: &Shot, info: &ClaudeInfo, f: Facts, diff: Option<&DiffView>) -> Parts {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let chat = f.chat as usize;
    let room = Room { cols: chat, keep: sysbar::HINT_MIN, tail: 1 };
    let bar = sysbar::lay(&s.input, &s.slots, room, Form::One, s.side);
    let body = Body {
        rows: s.rows,
        area: Rect { x: 0, y: f.top, cols: f.chat, rows: s.rows - f.top - 1 },
        status: None,
        mark: f.mark,
        panel: Some(sidebar(t, s.kind, info, s.rows - f.top)),
        gear: true,
        dock: f.dock,
    };
    let (mut snap, terms) = compose(t, s, info, body, diff);
    let y = s.rows as usize - 1;
    let mut row = row_of(&snap, y);
    for c in &mut row[..chat] {
        *c = ui::blank(g.dim, g.bg);
    }
    bar.paint(0, &mut row[..chat], g, g.bg);
    put_row(&mut snap, y, &row[..chat]);
    place_link(s, &mut snap, &bar, y, g);
    let hint = place_hint(s, &mut snap, &bar, y, (y - 1, 0, chat), g);
    let at = (bar.x0, y);
    (snap, bar, at, terms, hint)
}

fn draw_merged(t: &Theme, s: &Shot, info: &ClaudeInfo, f: Facts) -> Parts {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let cols = s.cols as usize;
    let tail = sysbar::GEAR_TAIL + 2 * usize::from(f.mark);
    let room = Room { cols, keep: sysbar::HINT_MIN, tail };
    let bar = sysbar::lay(&s.input, &s.slots, room, Form::One, s.side);
    let full = ui::status_row_gear(Some(info), cols, g, DIFF_KEY, false, true, f.mark);
    let bg = full.first().and_then(|c| c.bg).unwrap_or(g.bar);
    let mut row = full[cols - tail..].to_vec();
    let mut lead = vec![ui::blank(g.dim, bg); cols - tail];
    if let Some((a, z)) = bar.place() {
        let items = ui::status_row_with(Some(info), z - a, g, DIFF_KEY, false);
        lead[a..z].clone_from_slice(&items);
    }
    bar.paint(0, &mut lead, g, bg);
    lead.append(&mut row);
    let body = Body {
        rows: s.rows,
        area: Rect { x: 0, y: f.top, cols: s.cols, rows: s.rows - f.top },
        status: Some(lead),
        mark: f.mark,
        panel: None,
        gear: true,
        dock: 0,
    };
    let (mut snap, terms) = compose(t, s, info, body, None);
    let y = s.rows as usize - 1;
    let hint = place_hint(s, &mut snap, &bar, y, (y - 1, 0, cols), g);
    let at = (bar.x0, y);
    (snap, bar, at, terms, hint)
}

fn draw_block(t: &Theme, s: &Shot, info: &ClaudeInfo, f: Facts, diff: Option<&DiffView>) -> Parts {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let (cols, rows) = (s.cols as usize, s.rows as usize);
    let inner = SIDEBAR as usize - 1;
    let room = Room { cols: inner, keep: 0, tail: sysbar::GEAR_TAIL };
    let bar = sysbar::lay(&s.input, &s.slots, room, Form::Two, s.side);
    let h = s.rows - f.top;
    let mut panel = sidebar(t, s.kind, info, h - bar.rows as u16);
    let line = panel.first().and_then(|r| r.first()).cloned().unwrap_or_else(|| ui::blank(g.dim, g.bg));
    for y in 0..bar.rows {
        let mut row = vec![ui::blank(g.dim, g.bg); SIDEBAR as usize];
        row[0] = line.clone();
        bar.paint(y, &mut row[1..], g, g.bg);
        panel.push(row);
    }
    let body = Body {
        rows: s.rows,
        area: Rect { x: 0, y: f.top, cols: f.chat, rows: h },
        status: None,
        mark: f.mark,
        panel: Some(panel),
        gear: true,
        dock: f.dock,
    };
    let (mut snap, terms) = compose(t, s, info, body, diff);
    let hint = s.hint.map(|h| overlay_hint(&mut snap, rows - 1, (0, f.chat as usize), h, g));
    let at = (cols - inner + bar.x0, rows - bar.rows);
    (snap, bar, at, terms, hint)
}

fn draw_strip(t: &Theme, s: &Shot, info: &ClaudeInfo, f: Facts, diff: Option<&DiffView>) -> Parts {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let (cols, rows) = (s.cols as usize, s.rows as usize);
    let bar = sysbar::lay(&s.input, &s.slots, Room::alone(STRIP as usize - 1), Form::Stack, s.side);
    let pane = f.chat - STRIP;
    let status = f.single_cc.then(|| ui::status_row_gear(Some(info), pane as usize, g, DIFF_KEY, false, true, f.mark));
    let body = Body {
        rows: s.rows,
        area: Rect { x: STRIP, y: f.top, cols: pane, rows: s.rows - f.top },
        status,
        mark: f.mark,
        panel: (f.side > 0).then(|| sidebar(t, s.kind, info, s.rows - f.top)),
        gear: f.cc || f.side > 0,
        dock: f.dock,
    };
    let (mut snap, terms) = compose(t, s, info, body, diff);
    let w = STRIP as usize;
    let first = f.top as usize;
    let graph = rows - first - bar.rows - 1;
    for y in first..rows {
        let mut row = vec![ui::blank(g.dim, g.bg); w];
        row[w - 1] = Cell { text: "│".into(), ..ui::blank(g.dim, g.bg) };
        let k = y - first;
        if k < graph {
            let fg = if k == 0 { g.normal } else { g.dim };
            ui::put(&mut row[..w - 1], 0, LANES[k % LANES.len()], fg, g.bg, false);
        } else if k > graph {
            bar.paint(k - graph - 1, &mut row[..w - 1], g, g.bg);
        }
        put_row(&mut snap, y, &row);
    }
    let end = if f.side > 0 { f.chat as usize } else { cols - 2 };
    let hint = s.hint.map(|h| overlay_hint(&mut snap, rows - 1, (w, end), h, g));
    let at = (bar.x0, rows - bar.rows);
    (snap, bar, at, terms, hint)
}

#[derive(Clone, Copy)]
struct Facts {
    side: u16,
    dock: u16,
    chat: u16,
    top: u16,
    cc: bool,
    single_cc: bool,
    mark: bool,
}

fn draw(t: &Theme, s: &Shot) -> Drawn {
    let info = claude_info(s.long);
    let side = if docked(s) { SIDEBAR } else { 0 };
    let dock = if s.dock { crate::app::dock_width(s.cols, side, DIFF_SPLIT).unwrap_or(0) } else { 0 };
    let diff = (dock > 0).then(diff_view);
    let cc = s.kind != Kind::Shell;
    let f = Facts {
        side,
        dock,
        chat: s.cols - side - dock,
        top: u16::from(s.tabs >= 2),
        cc,
        single_cc: s.kind == Kind::Claude && side == 0,
        mark: cc && side == 0 && !s.hidden,
    };
    let used = match (s.cand, s.side) {
        (Cand::Ga2, _) if side > 0 => Used::Chat,
        (Cand::Ga2, _) if f.single_cc => Used::Merged,
        (Cand::Na, Side::Right) if side > 0 => Used::Block,
        (Cand::Na, Side::Left) if strip_shown(s, side, dock) => Used::Strip,
        _ => Used::Row,
    };
    let (snap, bar, at, terms, hint) = match used {
        Used::Row => draw_row(t, s, &info, f, diff.as_ref()),
        Used::Chat => draw_chat(t, s, &info, f, diff.as_ref()),
        Used::Merged => draw_merged(t, s, &info, f),
        Used::Block => draw_block(t, s, &info, f, diff.as_ref()),
        Used::Strip => draw_strip(t, s, &info, f, diff.as_ref()),
    };
    let gear = find_text(&snap, ui::GEAR);
    let mark = find_text(&snap, ui::NARROW_MARK);
    Drawn { snap, bar, at, terms, hint, gear, mark, used }
}

fn text_at(snap: &Snapshot, y: usize, x: usize, w: usize) -> String {
    let cols = snap.cols as usize;
    (x..x + w).map(|i| snap.cells[y * cols + i].text.as_str()).map(|t| if t.is_empty() { " " } else { t }).collect()
}

fn render(painter: &mut Painter, snap: &Snapshot) -> Canvas {
    let pad = PaddingStyle { min: (10, 6), balance: false, ..Default::default() };
    let layout = Layout { cell: painter.cell_metrics(), padding: pad.min, balance: pad.balance };
    let (w, h) = layout.window_size(snap.cols, snap.rows);
    let mut cv = Canvas::new(w, h);
    let (ox, oy) = layout.origin(w, h, snap.cols, snap.rows);
    cv.fill(cv.bounds(), snap.default_bg);
    let dirty = vec![true; snap.rows as usize];
    let scene = Scene { snap, dirty: &dirty, full: true, focused: true, preedit: None, hover_link: None };
    for y in 0..snap.rows {
        painter.paint_row(&mut cv, (ox as i32, oy as i32), &scene, y, pad);
    }
    painter.paint_vertical_padding(&mut cv, (ox as i32, oy as i32), &scene, true, pad);
    painter.paint_vertical_padding(&mut cv, (ox as i32, oy as i32), &scene, false, pad);
    cv
}

fn stitch(a: &Canvas, b: &Canvas, fill: u32) -> (u32, u32, Vec<u32>) {
    let w = a.width + GAP_PX + b.width;
    let h = a.height.max(b.height);
    let mut px = vec![fill; (w * h) as usize];
    for (cv, x0) in [(a, 0), (b, a.width + GAP_PX)] {
        for y in 0..cv.height {
            let src = &cv.pixels[(y * cv.width) as usize..((y + 1) * cv.width) as usize];
            let at = (y * w + x0) as usize;
            px[at..at + cv.width as usize].copy_from_slice(src);
        }
    }
    (w, h, px)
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
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn put(&mut self, v: u32, len: u32) {
        self.acc |= (v as u64) << self.n;
        self.n += len;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    fn code(&mut self, code: u32, len: u32) {
        let r = (0..len).fold(0, |r, i| r | (((code >> i) & 1) << (len - 1 - i)));
        self.put(r, len);
    }

    fn lit(&mut self, v: u32) {
        match v {
            0..=143 => self.code(0x30 + v, 8),
            144..=255 => self.code(0x190 + v - 144, 9),
            256..=279 => self.code(v - 256, 7),
            _ => self.code(0xc0 + v - 280, 8),
        }
    }
}

const LEN_BASE: [usize; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut b = Bits { out: vec![], acc: 0, n: 0 };
    b.put(1, 1);
    b.put(1, 2);
    let mut i = 0;
    while i < data.len() {
        let mut run = 0;
        if i > 0 {
            while run < 258 && i + run < data.len() && data[i + run] == data[i - 1] {
                run += 1;
            }
        }
        if run >= 3 {
            let k = LEN_BASE.iter().rposition(|&l| l <= run).unwrap_or(0);
            b.lit(257 + k as u32);
            b.put((run - LEN_BASE[k]) as u32, LEN_EXTRA[k]);
            b.code(0, 5);
            i += run;
        } else {
            b.lit(data[i] as u32);
            i += 1;
        }
    }
    b.lit(256);
    if b.n > 0 {
        b.out.push(b.acc as u8);
    }
    b.out
}

fn png(w: u32, h: u32, pixels: &[u32]) -> Vec<u8> {
    let rgba: Vec<u8> = pixels.iter().flat_map(|&p| (p | 0xff00_0000).rotate_left(8).to_be_bytes()).collect();
    let mut raw = Vec::with_capacity(rgba.len() + h as usize);
    for row in rgba.chunks(w as usize * 4) {
        raw.push(1);
        raw.extend(row.iter().enumerate().map(|(i, &v)| if i < 4 { v } else { v.wrapping_sub(row[i - 4]) }));
    }
    let mut z = vec![0x78, 0x01];
    z.extend(deflate(&raw));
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

fn themes() -> Vec<(Theme, &'static str)> {
    THEMES.iter().map(|(name, slug)| (Theme::builtin(name).expect("built-in theme"), *slug)).collect()
}

fn find(cand: Cand, side: Side, scene: &str) -> Shot {
    shots().into_iter().find(|s| s.cand == cand && s.side == side && s.scene == scene).expect("scene")
}

#[test]
fn every_scene_keeps_its_bar_whole_and_grey() {
    for (t, slug) in themes() {
        let g = Greys::new(t.foreground, t.background, &t.palette);
        let allowed = [g.bg, g.bar, g.dim, g.normal, g.strong];
        for s in shots() {
            let d = draw(&t, &s);
            let name = format!("{}-{slug}", s.name());
            let cols = d.snap.cols as usize;
            assert_eq!(d.snap.cells.len(), cols * s.rows as usize, "{name}");
            assert_eq!(d.snap.rows, s.rows, "{name}");
            if !s.dock {
                for c in d.snap.cells.iter().filter(|c| c.flags.has(CellFlags::HAETTY_UI)) {
                    for col in [c.fg, c.bg].into_iter().flatten() {
                        assert!(allowed.contains(&col), "{name}: a haetty cell {:?} has the colour {col:?}", c.text);
                    }
                }
            }
            assert_eq!(d.bar.values(), s.slots.cells(), "{name}: every frozen slot has its value");
            let (x, y) = d.at;
            for row in 0..d.bar.rows {
                let cells = &d.snap.cells[(y + row) * cols + x..(y + row) * cols + x + d.bar.width];
                assert!(
                    cells.iter().all(|c| c.flags.has(CellFlags::HAETTY_UI)),
                    "{name}: the program draws on the bar"
                );
                for c in cells {
                    for col in [c.fg, c.bg].into_iter().flatten() {
                        assert!(allowed.contains(&col), "{name}: a bar cell {:?} has the colour {col:?}", c.text);
                    }
                }
                assert_eq!(text_at(&d.snap, y + row, x, d.bar.width), d.bar.row_text(row), "{name} row {row}");
            }
            let inside = |(cx, cy): (usize, usize)| cy >= y && cy < y + d.bar.rows && cx >= x && cx < x + d.bar.width;
            if let Some(at) = d.gear {
                assert!(!inside(at), "{name}: the gear is on the bar");
            }
            if let Some(at) = d.mark {
                assert!(!inside(at), "{name}: the narrow mark is on the bar");
            }
            if let Some((hy, from, to)) = d.hint {
                let rows = y..y + d.bar.rows;
                assert!(!rows.contains(&hy) || to <= x || from >= x + d.bar.width, "{name}: the hint covers the bar");
            }
        }
    }
}

#[test]
fn the_sizes_each_candidate_gives_the_sessions() {
    let t = Theme::default();
    let at = |cand, side, scene: &str| draw(&t, &find(cand, side, scene)).terms;
    for side in [Side::Right, Side::Left] {
        assert_eq!(at(Cand::Ga1, side, "cc-sidebar"), [(118, 39)]);
        assert_eq!(at(Cand::Ga1, side, "cc-hidden"), [(160, 38)]);
        assert_eq!(at(Cand::Ga1, side, "shell-sidebar"), [(118, 38)]);
        assert_eq!(at(Cand::Ga1, side, "shell-narrow"), [(120, 34)]);
        assert_eq!(at(Cand::Ga1, side, "narrow"), [(120, 34)]);
        assert_eq!(at(Cand::Ga1, side, "panes-sidebar"), [(103, 49), (104, 49)]);
        assert_eq!(at(Cand::Ga1, side, "panes-undocked"), [(89, 38), (90, 39)]);
        assert_eq!(at(Cand::Ga1, side, "w121"), [(79, 35)]);
        assert_eq!(at(Cand::Ga2, side, "cc-sidebar"), [(118, 39)]);
        assert_eq!(at(Cand::Ga2, side, "narrow"), [(120, 35)]);
        assert_eq!(at(Cand::Ga2, side, "cc-hidden"), [(160, 39)]);
        assert_eq!(at(Cand::Ga2, side, "shell-narrow"), [(120, 34)]);
    }
    assert_eq!(at(Cand::Na, Side::Right, "cc-sidebar"), [(118, 40)]);
    assert_eq!(at(Cand::Na, Side::Right, "panes-sidebar"), [(103, 50), (104, 50)]);
    assert_eq!(at(Cand::Na, Side::Right, "narrow"), [(120, 34)]);
    assert_eq!(at(Cand::Na, Side::Left, "cc-sidebar"), [(106, 40)]);
    assert_eq!(at(Cand::Na, Side::Left, "cc-hidden"), [(148, 39)]);
    assert_eq!(at(Cand::Na, Side::Left, "panes-sidebar"), [(97, 50), (98, 50)]);
    assert_eq!(at(Cand::Na, Side::Left, "w121"), [(79, 35)]);
}

#[test]
fn the_bottom_right_corner_keeps_its_elements() {
    let t = Theme::default();
    let narrow = draw(&t, &find(Cand::Ga1, Side::Right, "narrow"));
    assert_eq!(narrow.gear, Some((119, 35)));
    assert_eq!(narrow.mark, Some((116, 34)));
    assert_eq!(narrow.bar.span(), (66, 118));
    let docked = draw(&t, &find(Cand::Ga1, Side::Right, "cc-sidebar"));
    assert_eq!(docked.gear, Some((159, 39)));
    let footer = (0..39).any(|y| text_at(&docked.snap, y, 118, 42).contains("haetty/sysbar"));
    assert!(footer, "the sidebar's footer stays above the bar row");
    let hover = draw(&t, &find(Cand::Ga1, Side::Right, "hover-gear"));
    assert_eq!(hover.gear, Some((119, 35)));
    let shell = draw(&t, &find(Cand::Ga1, Side::Right, "shell-narrow"));
    assert_eq!(shell.gear, None);
    let block = draw(&t, &find(Cand::Na, Side::Right, "cc-sidebar"));
    assert_eq!(block.used, Used::Block);
    assert_eq!(block.gear, Some((159, 39)));
    let footer = (0..38).any(|y| text_at(&block.snap, y, 118, 42).contains("haetty/sysbar"));
    assert!(footer, "the footer moves up above the bar's block");
    let merged = draw(&t, &find(Cand::Ga2, Side::Right, "narrow"));
    assert_eq!(merged.used, Used::Merged);
    assert_eq!((merged.mark, merged.gear), (Some((116, 35)), Some((119, 35))));
    let yielded = draw(&t, &find(Cand::Ga1, Side::Right, "ladder-48"));
    assert!(yielded.bar.yielded);
    assert_eq!(yielded.hint.map(|h| h.0), Some(22));
}

#[test]
fn a_plug_changes_nothing_until_the_act() {
    let t = Theme::default();
    for side in [Side::Right, Side::Left] {
        let get = |scene: &str| draw(&t, &find(Cand::Ga1, side, scene));
        let (before, plugged, after) = (get("hot-0-before"), get("hot-1-plugged"), get("hot-2-after-act"));
        assert_eq!(before.bar.span(), plugged.bar.span());
        assert_eq!(before.snap.cells, plugged.snap.cells);
        assert_eq!(before.terms, after.terms);
        assert!(after.bar.width > before.bar.width);
        assert!(after.bar.row_text(0).contains("A770"));
        let removed = get("hot-3-removed");
        assert_eq!(removed.bar.span(), before.bar.span());
        assert!(removed.bar.row_text(0).contains("B580   --"));
    }
}

#[test]
#[ignore]
fn update_sysbar_dumps() {
    let Some(dir) = std::env::var_os("HAETTY_LOOK_DIR").map(PathBuf::from) else { return };
    let fonts = Fonts::load(Some(FONT)).expect("fonts load");
    assert!(fonts.has_family(FONT), "{FONT} is required for the sysbar candidates: install the IBM Plex fonts");
    let mut painter = Painter::new(fonts, PX);
    std::fs::create_dir_all(&dir).expect("look dir");
    for (t, slug) in themes() {
        painter.set_look(Look::of(&t));
        let g = Greys::new(t.foreground, t.background, &t.palette);
        let mut forms: Vec<(Side, Canvas)> = vec![];
        for s in shots() {
            let d = draw(&t, &s);
            let cv = render(&mut painter, &d.snap);
            println!(
                "{} {}x{} terms {:?} drawn as {:?} bar {:?} span {:?} row {} rows {} yielded {} hint {:?} gear {:?} mark {:?} px {}x{}",
                s.name(),
                s.cols,
                s.rows,
                d.terms,
                d.used,
                d.bar.rung,
                d.bar.span(),
                d.at.1,
                d.bar.rows,
                d.bar.yielded,
                d.hint,
                d.gear,
                d.mark,
                cv.width,
                cv.height
            );
            if s.scene.starts_with("forms-") {
                forms.push((s.side, cv));
                continue;
            }
            let path = dir.join(format!("sb-{}-{slug}.png", s.name()));
            std::fs::write(&path, png(cv.width, cv.height, &cv.pixels)).expect("write png");
        }
        for side in [Side::Right, Side::Left] {
            let pair: Vec<&Canvas> = forms.iter().filter(|(s, _)| *s == side).map(|(_, c)| c).collect();
            if let [one, two] = pair.as_slice() {
                let (w, h, px) = stitch(one, two, pack(g.dim));
                let path = dir.join(format!("sb-ga1-{}-forms-{slug}.png", side_slug(side)));
                std::fs::write(&path, png(w, h, &px)).expect("write png");
            }
        }
    }
}
