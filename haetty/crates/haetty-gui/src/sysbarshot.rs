use std::path::PathBuf;

use haetty_core::theme::Theme;
use haetty_core::{Cell, CellFlags, Snapshot};

use crate::font::Fonts;
use crate::panes::{Panes, Rect, Split};
use crate::render::paint::{Look, Painter};
use haetty_proto::wire::LogEvent;

use crate::sysbar::{Bar, BarInput, Card, Side, Slots};
use crate::sysbar_place::{place, Ask, Place};
use crate::sysbarlook::{self as look, Cand, Kind, Shot};
use crate::ui::{self, Compose, Greys, PaneArea};

pub(crate) struct Real {
    pub snap: Snapshot,
    pub bar: Option<Bar>,
    pub place: Place,
    pub terms: Vec<(u16, u16)>,
    pub hint: Option<(usize, usize, usize)>,
    pub gear: bool,
    pub status: bool,
    pub side: u16,
    pub top: u16,
}

impl Real {
    pub fn bar(&self) -> &Bar {
        self.bar.as_ref().expect("a bar while on")
    }

    pub fn at(&self) -> (usize, usize) {
        let bar = self.bar();
        match self.place.block() {
            Some((x, n)) => (x as usize + 1 + bar.x0, (self.snap.rows - n) as usize),
            None => (bar.x0, self.place.body() as usize),
        }
    }

    pub fn parts(self) -> look::Parts {
        let at = self.at();
        let bar = self.bar().clone();
        (self.snap, bar, at, self.terms, self.hint)
    }
}

const REAL: [&str; 16] = [
    "cc-sidebar",
    "cc-hidden",
    "shell-sidebar",
    "shell-narrow",
    "narrow",
    "panes-sidebar",
    "panes-undocked",
    "w121",
    "w70",
    "hint",
    "hint-sidebar",
    "link",
    "dock",
    "hover-gear",
    "single-620",
    "ladder-48",
];

const GRIDS: [(u16, u16); 7] = [(80, 24), (120, 36), (121, 36), (160, 40), (250, 50), (70, 24), (48, 24)];

pub(crate) fn six() -> BarInput {
    let mut input = look::kdh02();
    input.gpus.push(Card::new("0000:09:00.0", "A770", Some(5)));
    input.gpus.push(Card::new("0000:0a:00.0", "4090", Some(88)));
    input.gpus.push(Card::new("0000:00:02.0", "620", Some(2)));
    input
}

fn filler() -> Vec<LogEvent> {
    (0..80)
        .map(|i| LogEvent {
            seq: i,
            ms: look::NOW_MS - 1000 * i,
            kind: "dispatch".into(),
            session: "s".into(),
            fields: vec![("line".into(), format!("device {i:02} stand-in"))],
        })
        .collect()
}

fn extra(side: Side) -> Vec<Shot> {
    let s = |scene, cols, rows, kind| look::shot(Cand::Ga1, side, scene, cols, rows, kind);
    let six = six();
    let many = |shot: Shot| Shot { slots: Slots::freeze(&six), input: six.clone(), ..shot };
    vec![
        Shot { hidden: true, ..s("collapsed", 160, 40, Kind::Shell) },
        Shot { filled: true, ..s("devices", 160, 40, Kind::Claude) },
        Shot { filled: true, ..s("devices-short", 160, 14, Kind::Claude) },
        many(s("six-sidebar", 160, 40, Kind::Claude)),
        many(s("six-narrow", 120, 36, Kind::Claude)),
        many(s("six-w40", 40, 24, Kind::Shell)),
    ]
}

pub(crate) fn scenes(side: Side) -> Vec<Shot> {
    let mut out: Vec<Shot> = REAL.iter().map(|scene| look::find(Cand::Ga1, side, scene)).collect();
    out.extend(extra(side));
    out
}

fn pane_status(
    info: &haetty_proto::wire::ClaudeInfo,
    r: Rect,
    gear: Option<(usize, usize)>,
    at: &Place,
    g: Greys,
    narrow: bool,
) -> Vec<haetty_core::Cell> {
    let last = (r.y + r.rows).saturating_sub(1) as usize;
    let here =
        gear.is_some_and(|(row, col)| at.above(row) == last && col >= r.x as usize && col < (r.x + r.cols) as usize);
    ui::status_row_gear(Some(info), r.cols as usize, g, look::DIFF_KEY, false, here, narrow)
}

pub(crate) fn real(t: &Theme, s: &Shot) -> Real {
    build(t, s, true)
}

fn build(t: &Theme, s: &Shot, on: bool) -> Real {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let info = look::claude_info(s.long);
    let split = s.kind == Kind::Panes;
    let side = if look::docked(s) { look::SIDEBAR } else { 0 };
    let at = place(Ask { cols: s.cols, rows: s.rows, on, side: s.side, sidebar: side }, &s.slots);
    let bar = at.lay(&s.input, &s.slots);
    let dock = if s.dock && !split { crate::app::dock_width(s.cols, side, look::DIFF_SPLIT).unwrap_or(0) } else { 0 };
    let diff = (dock > 0).then(look::diff_view);
    let cc = s.kind != Kind::Shell;
    let top = u16::from(!split && s.tabs >= 2);
    let body = at.body();
    let chat = s.cols - side - dock;
    let (cols, rows) = (s.cols as usize, s.rows as usize);
    let gear = (cc || side > 0 || s.hover).then_some((rows - 1, cols - 1));
    let narrow = side == 0 && !s.hidden && (split || s.cols < look::SIDEBAR_MIN_COLS);
    let status = (!split && cc && side == 0)
        .then(|| ui::status_row_gear(Some(&info), cols, g, look::DIFF_KEY, false, gear.is_some(), narrow));
    let area = body - top - u16::from(status.is_some());
    let log = if s.filled { filler() } else { vec![] };
    let panel = (side > 0).then(|| look::sidebar_with(t, s.kind, &info, at.panel_rows(area as usize) as u16, &log));
    let mut p = Panes::default();
    p.add(1);
    if split {
        p.split_focused(Split::Cols);
        p.add(2);
        p.set_focus(0);
    }
    let shown = p.place(Rect { x: 0, y: top, cols: chat, rows: body - top }, look::PANE_MIN);
    let mut screens = vec![];
    let mut statuses = vec![];
    let mut bars = vec![];
    for placed in &shown.panes {
        let r = placed.rect;
        let pane_cc = if split { placed.pane == 0 } else { cc };
        let st = if split { (pane_cc && side == 0).then(|| pane_status(&info, r, gear, &at, g, narrow)) } else { None };
        let pane_bar = split && shown.folded;
        let h = r.rows - u16::from(pane_bar) - u16::from(st.is_some() || status.is_some());
        screens.push(if pane_cc { look::claude_screen(t, r.cols, h) } else { look::shell_screen(t, r.cols, h) });
        statuses.push(st);
        bars.push(pane_bar);
    }
    let terms = screens.iter().map(|sc| (sc.cols, sc.rows)).collect();
    let names: Vec<&str> = if split { vec!["claude", "bash"] } else { vec![] };
    let panes: Vec<PaneArea> = if split {
        shown
            .panes
            .iter()
            .zip(&screens)
            .zip(statuses)
            .zip(&bars)
            .map(|(((placed, sc), st), &b)| PaneArea {
                rect: placed.rect,
                bar: b.then(|| look::tab_bar_of(&names[placed.pane..=placed.pane], placed.rect.cols, g)),
                more: b.then(|| format!("{}/2", placed.pane + 1)),
                screen: Some(sc),
                status: st,
                focused: placed.pane == 0,
            })
            .collect()
    } else {
        vec![]
    };
    let link = s.link.then(|| (look::LINK, at.link_row(0, top, bar.as_ref(), look::LINK), None));
    let c = Compose {
        screen: &screens[0],
        accents: &t.palette,
        cols: s.cols,
        rows: s.rows,
        tab_bar: (top > 0).then(|| look::tab_bar(s.kind, s.cols, g)),
        status: status.clone(),
        panel,
        diff: diff.as_ref(),
        dock: dock as usize,
        palette: None,
        hint: s.hint,
        link,
        settings: None,
        gear: gear.map(|(row, col)| ui::Gear { row, col, text: ui::GEAR, hover: s.hover }),
        panes,
        sep: shown.sep,
    };
    let snap = at.compose(bar.as_ref(), c);
    let hint = s.hint.map(|h| match at.hint_span(bar.as_ref()) {
        Some((a, z)) => {
            let w = ui::width(&ui::fit(h, (z - a).saturating_sub(2))) + 2;
            (rows - 1, z.saturating_sub(w).max(a), z)
        }
        None => {
            let w = ui::width(&ui::fit(h, cols.saturating_sub(2))) + 2;
            (body as usize - 1, cols.saturating_sub(w), cols)
        }
    });
    Real {
        snap,
        bar,
        place: at,
        terms,
        hint,
        gear: gear.is_some(),
        status: status.is_some() || split && side == 0,
        side,
        top,
    }
}

fn cell_text(snap: &Snapshot, x: usize, y: usize) -> &str {
    snap.cells[y * snap.cols as usize + x].text.as_str()
}

fn name_of(s: &Shot) -> String {
    format!(
        "{} {}x{} {:?} {:?} tabs {} hidden {} dock {} hint {} link {} filled {} cards {}",
        s.scene,
        s.cols,
        s.rows,
        s.side,
        s.kind,
        s.tabs,
        s.hidden,
        s.dock,
        s.hint.is_some(),
        s.link,
        s.filled,
        s.slots.cells() - 2
    )
}

fn check(t: &Theme, s: &Shot, r: &Real) {
    let name = name_of(s);
    let (cols, rows) = (s.cols as usize, s.rows as usize);
    assert_eq!((r.snap.cols, r.snap.rows), (s.cols, s.rows), "{name}");
    assert_eq!(r.snap.cells.len(), cols * rows, "{name}");
    assert_eq!(r.bar().values(), s.slots.cells(), "{name}: every frozen card has its cell");
    assert!(!r.bar().clipped, "{name}: a card cut");
    if r.gear {
        assert_eq!(cell_text(&r.snap, cols - 1, rows - 1), ui::GEAR, "{name}: the ⚙ is the window's last cell");
    } else {
        assert!(cell_text(&r.snap, cols - 1, rows - 1).is_empty(), "{name}");
    }
    match r.place.block() {
        Some((x, n)) => check_block(t, s, r, x as usize, n as usize, &name),
        None => check_row(t, s, r, &name),
    }
}

fn check_block(t: &Theme, s: &Shot, r: &Real, x: usize, n: usize, name: &str) {
    let (cols, rows) = (s.cols as usize, s.rows as usize);
    let snap = &r.snap;
    let bar = r.bar();
    assert_eq!((s.side, r.side as usize), (Side::Right, cols - x), "{name}: the block only beside the docked sidebar");
    assert_eq!(r.terms, build(t, s, false).terms, "{name}: no session loses a row to the block");
    let first = rows - n;
    let (bx0, bx1) = (x + 1 + bar.x0, x + 1 + bar.x0 + bar.width);
    assert!(bx1 <= cols - crate::sysbar::GEAR_TAIL, "{name}: the block reaches the ⚙'s columns");
    for k in 0..n {
        let y = first + k;
        assert_eq!(look::text_at(snap, y, bx0, bar.width), bar.row_text(k), "{name} block row {k}");
        for xx in x..cols {
            let c = &snap.cells[y * cols + xx];
            assert!(c.flags.has(CellFlags::HAETTY_UI), "{name}: the program draws in the block");
            let own = (bx0..bx1).contains(&xx) || xx == x || r.gear && xx == cols - 1 && y == rows - 1;
            assert!(c.text.is_empty() || c.text == " " || own, "{name}: {:?} at {xx},{y} in the block", c.text);
        }
    }
    for y in r.top as usize..rows {
        assert_eq!(cell_text(snap, x, y), "│", "{name}: the sidebar's line at row {y}");
    }
    let side_text = |y: usize| look::text_at(snap, y, x, cols - x);
    let panel = first - r.top as usize;
    if panel >= 8 {
        let foot = side_text(first - 1);
        assert!(
            foot.contains("haetty/sysbar") || foot.contains("updated"),
            "{name}: the footer is the row right above the block, not {foot:?}"
        );
    }
    let footer = (0..rows).filter(|&y| side_text(y).contains("haetty/sysbar")).max();
    let filled = (0..rows).filter(|&y| side_text(y).contains("stand-in")).max();
    assert!(footer.is_none_or(|f| f < first), "{name}: the footer in the block");
    assert!(filled.is_none_or(|f| f < first && footer.is_none_or(|ft| f < ft)), "{name}: a section under the footer");
    if let Some((hy, a, z)) = r.hint {
        assert!(hy == rows - 1 && z <= x && a < z, "{name}: the hint leaves the chat column");
    }
    assert!(snap.cells.iter().all(|c| c.text != ui::NARROW_MARK), "{name}: ▐ beside the docked sidebar");
}

fn check_row(t: &Theme, s: &Shot, r: &Real, name: &str) {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let (cols, rows) = (s.cols as usize, s.rows as usize);
    let snap = &r.snap;
    let bar = r.bar();
    let body = r.place.body() as usize;
    assert_eq!(rows - body, bar.rows, "{name}: the reserved rows are the bar's rows");
    let (x0, x1) = bar.span();
    for k in 0..bar.rows {
        let y = body + k;
        let row = &snap.cells[y * cols..(y + 1) * cols];
        assert!(row.iter().all(|c| c.flags.has(CellFlags::HAETTY_UI)), "{name}: the program draws on the bar row");
        assert_eq!(look::text_at(snap, y, x0, bar.width), bar.row_text(k), "{name} bar row {k}");
        let last = y + 1 == rows;
        let place = r.place.hint_span(Some(bar));
        let drawn = last && (s.hint.is_some() || s.link && r.place.link_span(Some(bar), look::LINK).is_some());
        for (x, c) in row.iter().enumerate() {
            let in_bar = x >= x0 && x < x1;
            let in_place = drawn && place.is_some_and(|(a, z)| x >= a && x < z);
            let gear = last && r.gear && x == cols - 1;
            assert!(c.text.is_empty() || in_bar || in_place || gear, "{name}: {:?} at {x},{y} on the bar row", c.text);
            assert!(c.bg.is_none_or(|b| b == g.bg || in_place || gear), "{name}: a coloured cell at {x},{y}");
        }
        if let Some((a, z)) = place {
            assert!(z <= x0 || a >= x1, "{name}: the hint place overlaps the bar");
            assert!(z <= cols - crate::sysbar::GEAR_TAIL, "{name}: the hint place reaches the ⚙");
        }
    }
    assert!(x1 <= cols - crate::sysbar::GEAR_TAIL, "{name}: the bar reaches the ⚙");
    let above = body - 1;
    for (i, c) in snap.cells.iter().enumerate() {
        if c.text == ui::NARROW_MARK {
            assert!(i / cols <= above, "{name}: ▐ on the bar row");
        }
    }
    let place = r.place.hint_span(Some(bar));
    if r.status && s.kind != Kind::Panes {
        let narrow = r.side == 0 && !s.hidden && s.cols < look::SIDEBAR_MIN_COLS;
        let over = s.hint.is_some() && place.is_none() || s.link && r.place.link_span(Some(bar), look::LINK).is_none();
        if narrow && !over {
            assert_eq!(
                cell_text(snap, cols - 4, above),
                ui::NARROW_MARK,
                "{name}: ▐ stays at cols − 4 of the status row"
            );
        }
        assert_eq!(snap.cells[above * cols].bg, Some(g.bar), "{name}: the status row is the row above the bar");
    }
    if r.side > 0 {
        let x = cols - r.side as usize;
        assert_eq!(cell_text(snap, x, above), "│", "{name}: the sidebar's line reaches the row above the bar");
        let footer = (0..body).any(|yy| look::text_at(snap, yy, x, r.side as usize).contains("haetty/sysbar"));
        assert!(footer, "{name}: the sidebar's footer stays above the bar row");
    }
    if let Some((hy, a, z)) = r.hint {
        assert!(hy < body || z <= x0 || a >= x1, "{name}: the hint covers the bar");
    }
    assert!(r.terms.iter().all(|t| t.1 <= r.place.body()), "{name}: a session reaches the bar row");
}

fn grid_shots() -> Vec<Shot> {
    let mut out = vec![];
    for side in [Side::Right, Side::Left] {
        for (cols, rows) in GRIDS {
            for kind in [Kind::Claude, Kind::Shell, Kind::Panes] {
                let base = look::shot(Cand::Ga1, side, "grid", cols, rows, kind);
                out.push(base.clone());
                out.push(Shot { hidden: true, ..base.clone() });
                out.push(Shot { tabs: 2, hint: Some(crate::hosts::LOST_LINE), ..base.clone() });
                out.push(Shot { link: true, hover: true, ..base.clone() });
                out.push(Shot { filled: true, slots: Slots::freeze(&six()), input: six(), ..base.clone() });
                if kind == Kind::Claude {
                    out.push(Shot { dock: true, ..base.clone() });
                    out.push(Shot { dock: true, hint: Some(crate::hosts::LOST_LINE), ..base });
                }
            }
        }
    }
    out
}

#[test]
fn a_view_only_session_larger_than_the_window_is_clipped_above_the_bar_rows() {
    let t = Theme::base();
    let input = look::kdh02();
    let slots = Slots::freeze(&input);
    for (cols, rows) in GRIDS {
        for side in [Side::Right, Side::Left] {
            let at = place(Ask { cols, rows, on: true, side, sidebar: 0 }, &slots);
            let bar = at.lay(&input, &slots).expect("a bar while on");
            let (sc, sr) = (cols + 40, rows + 20);
            let screen = Snapshot {
                cols: sc,
                rows: sr,
                default_fg: t.foreground,
                default_bg: t.background,
                cells: (0..usize::from(sc) * usize::from(sr))
                    .map(|_| Cell { text: "v".into(), ..Default::default() })
                    .collect(),
                ..Default::default()
            };
            let c = Compose {
                screen: &screen,
                accents: &t.palette,
                cols,
                rows,
                tab_bar: None,
                status: None,
                panel: None,
                diff: None,
                dock: 0,
                palette: None,
                hint: None,
                link: None,
                settings: None,
                gear: None,
                panes: vec![],
                sep: None,
            };
            let snap = at.compose(Some(&bar), c);
            let (w, body) = (usize::from(cols), usize::from(at.body()));
            let name = format!("{cols}x{rows} {side:?}");
            assert_eq!(usize::from(rows) - body, bar.rows, "{name}: the bar's rows");
            for y in 0..body {
                for x in 0..w {
                    let c = &snap.cells[y * w + x];
                    assert!(c.text == "v" && !c.flags.has(CellFlags::HAETTY_UI), "{name}: the session at {x},{y}");
                }
            }
            for k in 0..bar.rows {
                let y = body + k;
                let row = &snap.cells[y * w..(y + 1) * w];
                assert!(
                    row.iter().all(|c| c.flags.has(CellFlags::HAETTY_UI) && c.text != "v"),
                    "{name}: the session on bar row {k}"
                );
                assert_eq!(look::text_at(&snap, y, bar.x0, bar.width), bar.row_text(k), "{name}: bar row {k}");
            }
        }
    }
}

#[test]
fn the_bar_covers_nothing_on_every_grid_side_and_layout() {
    let t = Theme::default();
    for s in grid_shots() {
        let r = real(&t, &s);
        check(&t, &s, &r);
    }
}

#[test]
fn every_real_scene_keeps_its_bar_and_corner() {
    for (t, _) in look::themes() {
        for side in [Side::Right, Side::Left] {
            for s in scenes(side) {
                check(&t, &s, &real(&t, &s));
            }
        }
    }
}

#[test]
fn the_right_side_chooses_the_block_beside_the_docked_sidebar_and_the_row_without_it() {
    let t = Theme::default();
    let get = |side, scene: &str| {
        let s = scenes(side).into_iter().find(|s| s.scene == scene).expect("scene");
        real(&t, &s)
    };
    for (scene, block, terms) in [
        ("cc-sidebar", Some((118, 2)), vec![(118, 40)]),
        ("shell-sidebar", Some((118, 2)), vec![(118, 39)]),
        ("panes-sidebar", Some((208, 2)), vec![(103, 50), (104, 50)]),
        ("w121", Some((79, 2)), vec![(79, 36)]),
        ("six-sidebar", Some((118, 4)), vec![(118, 40)]),
        ("devices", Some((118, 2)), vec![(118, 40)]),
        ("cc-hidden", None, vec![(160, 38)]),
        ("collapsed", None, vec![(160, 39)]),
        ("narrow", None, vec![(120, 34)]),
        ("shell-narrow", None, vec![(120, 34)]),
        ("panes-undocked", None, vec![(89, 38), (90, 39)]),
        ("six-narrow", None, vec![(120, 34)]),
        ("six-w40", None, vec![(40, 22)]),
    ] {
        let r = get(Side::Right, scene);
        assert_eq!((r.place.block(), &r.terms), (block, &terms), "right {scene}");
        let l = get(Side::Left, scene);
        assert_eq!(l.place.block(), None, "left {scene}: (가1) until the git strip");
    }
}

#[test]
fn a_filled_sidebar_ends_above_the_footer_and_the_footer_above_the_block() {
    let t = Theme::default();
    let mut seen = (0, 0);
    for cols in [121, 160] {
        for rows in 4..=50 {
            for kind in [Kind::Claude, Kind::Shell] {
                for input in [look::kdh02(), six()] {
                    let base = look::shot(Cand::Ga1, Side::Right, "filled", cols, rows, kind);
                    let tabs = if kind == Kind::Shell { 2 } else { 1 };
                    let s = Shot { filled: true, tabs, slots: Slots::freeze(&input), input, ..base };
                    let r = real(&t, &s);
                    let Some((x, n)) = r.place.block() else {
                        assert!(rows < 2 * s.slots.cells() as u16, "{}: no block", name_of(&s));
                        continue;
                    };
                    check(&t, &s, &r);
                    let first = (rows - n) as usize;
                    let side_text = |y: usize| look::text_at(&r.snap, y, x as usize, (cols - x) as usize);
                    if (0..first).any(|y| side_text(y).contains("stand-in")) {
                        seen.0 += 1;
                    }
                    if (0..first).any(|y| side_text(y).contains("haetty/sysbar")) {
                        seen.1 += 1;
                    }
                }
            }
        }
    }
    assert!(seen.0 > 50 && seen.1 > 100, "the stand-in list and the footer were drawn: {seen:?}");
}

#[test]
fn the_sidebar_rows_come_from_the_placement() {
    let t = Theme::default();
    for (input, low) in [(look::kdh02(), 4), (six(), 6)] {
        for rows in [low, 8, 12, 20, 40] {
            let base = look::shot(Cand::Ga1, Side::Right, "rows", 160, rows, Kind::Claude);
            let s = Shot { filled: true, slots: Slots::freeze(&input), input: input.clone(), ..base };
            let r = real(&t, &s);
            let (_, n) = r.place.block().expect("block");
            assert_eq!(r.place.panel_rows(rows as usize), (rows - n) as usize, "{rows}");
            assert_eq!(r.terms, vec![(118, rows)], "{rows}: the session keeps every row");
        }
    }
}

#[test]
fn values_never_move_a_cell_outside_the_bar() {
    let t = Theme::default();
    let unread = |i: BarInput| BarInput {
        cpu: None,
        ram: None,
        gpus: i.gpus.into_iter().map(|c| Card { percent: None, ..c }).collect(),
    };
    let full = |i: BarInput| BarInput {
        cpu: Some(100),
        ram: Some(100),
        gpus: i.gpus.into_iter().map(|c| Card { percent: Some(100), ..c }).collect(),
    };
    for s in grid_shots() {
        let a = real(&t, &Shot { input: unread(s.input.clone()), ..s.clone() });
        let b = real(&t, &Shot { input: full(s.input.clone()), ..s.clone() });
        assert_eq!((a.bar().span(), a.bar().rows), (b.bar().span(), b.bar().rows));
        assert_eq!((a.terms.clone(), a.place), (b.terms.clone(), b.place));
        let cols = s.cols as usize;
        let (bx, by) = a.at();
        let w = a.bar().width;
        for (i, (ca, cb)) in a.snap.cells.iter().zip(&b.snap.cells).enumerate() {
            let (x, y) = (i % cols, i / cols);
            if y >= by && y < by + a.bar().rows && x >= bx && x < bx + w {
                continue;
            }
            assert_eq!(ca, cb, "{}: a value moved the cell {x},{y}", name_of(&s));
        }
    }
}

#[test]
fn a_plugged_card_waits_for_the_act_in_the_real_window() {
    let t = Theme::default();
    for side in [Side::Right, Side::Left] {
        let before = look::find(Cand::Ga1, side, "hot-0-before");
        let plugged = look::find(Cand::Ga1, side, "hot-1-plugged");
        assert_eq!(real(&t, &before).snap.cells, real(&t, &plugged).snap.cells);
        let act = Shot { slots: Slots::freeze(&plugged.input), ..plugged };
        let after = real(&t, &act);
        assert!(after.bar().row_text(0).contains("A770"));
        assert_eq!(after.terms, real(&t, &before).terms, "the act changes no session size");
        let docked = |shot: Shot| Shot { cols: 160, rows: 40, ..shot };
        let b = real(&t, &docked(before.clone()));
        let p = real(&t, &docked(look::find(Cand::Ga1, side, "hot-1-plugged")));
        assert_eq!((b.snap.cells.clone(), b.terms.clone()), (p.snap.cells, p.terms), "{side:?} docked: frozen");
    }
}

#[test]
#[ignore]
fn update_sysbar_real_dumps() {
    let Some(dir) = std::env::var_os("HAETTY_LOOK_DIR").map(PathBuf::from) else { return };
    let fonts = Fonts::load(Some(look::FONT)).expect("fonts load");
    assert!(
        fonts.has_family(look::FONT),
        "{} is required for the sysbar pictures: install the IBM Plex fonts",
        look::FONT
    );
    let mut painter = Painter::new(fonts, look::PX);
    std::fs::create_dir_all(&dir).expect("look dir");
    for (t, slug) in look::themes() {
        painter.set_look(Look::of(&t));
        for side in [Side::Right, Side::Left] {
            for s in scenes(side) {
                let scene = s.scene;
                let r = real(&t, &s);
                let cv = look::render(&mut painter, &r.snap);
                let side_slug = if side == Side::Right { "right" } else { "left" };
                println!(
                    "sb-real-{side_slug}-{scene} {}x{} terms {:?} block {:?} foot {} rung {:?} rows {} at {:?} hint {:?} px {}x{}",
                    s.cols,
                    s.rows,
                    r.terms,
                    r.place.block(),
                    r.place.foot(),
                    r.bar().rung,
                    r.bar().rows,
                    r.at(),
                    r.hint,
                    cv.width,
                    cv.height
                );
                let path = dir.join(format!("sb-real-{side_slug}-{scene}-{slug}.png"));
                std::fs::write(&path, look::png(cv.width, cv.height, &cv.pixels)).expect("write png");
            }
        }
    }
}
