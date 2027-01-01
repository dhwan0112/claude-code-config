use super::*;
use crate::panes::{Rect, Sep};
use crate::ui::PaneArea;

struct Spec {
    tabs: &'static [&'static str],
    active: usize,
    lines: &'static [&'static str],
    cursor: Option<(u16, u16)>,
}

const LEFT: Spec = Spec {
    tabs: &["cargo test", "bash"],
    active: 0,
    lines: &["$ cargo test", "   Compiling haetty v0.1.0", "    Finished test profile", "", "$ "],
    cursor: Some((2, 4)),
};

const RIGHT: Spec = Spec {
    tabs: &["vim notes", "less log"],
    active: 1,
    lines: &["$ less build.log", "[1/3] compile core", "[2/3] compile gui", "[3/3] link", "(END)"],
    cursor: Some((5, 4)),
};

const SINGLE: Spec =
    Spec { tabs: &["bash"], active: 0, lines: &["$ ls", "Cargo.toml  src", "$ "], cursor: Some((2, 2)) };

const THEMES: [(&str, &str, &str, &str, &str); 2] = [
    (
        "haetty classic",
        "panes-two-haetty-classic",
        "panes-rows-haetty-classic",
        "panes-narrow-haetty-classic",
        "panes-empty-haetty-classic",
    ),
    (
        "IBM 5153 CGA (Black)",
        "panes-two-ibm-5153-cga-black",
        "panes-rows-ibm-5153-cga-black",
        "panes-narrow-ibm-5153-cga-black",
        "panes-empty-ibm-5153-cga-black",
    ),
];

fn bar(t: &Theme, spec: &Spec, cols: u16, focused: bool) -> Vec<Cell> {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let tabs: Vec<TabView> = spec
        .tabs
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
            program: None,
            program_colour: None,
        })
        .collect();
    if focused {
        ui::tab_bar(&ui::Bar::auto(&tabs, spec.active, cols as usize), cols as usize, g)
    } else {
        ui::tab_bar_dim(&ui::Bar::auto(&tabs, spec.active, cols as usize), cols as usize, g)
    }
}

pub(super) fn sidebar_panel(t: &Theme, rows: u16) -> Vec<Vec<Cell>> {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let info = claude_info();
    let m = crate::sidebar::Model {
        claude: Some(&info),
        folder: "~/work".into(),
        root: "/work".into(),
        branch: Some("main".into()),
        git: None,
        workers: &[],
        log: &[],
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
        selected: None,
        keys: false,
        host: None,
        bridged: false,
        status_only: false,
        program: None,
        processes: None,
    };
    crate::sidebar::draw(&m, DOCK_SIDEBAR as usize, rows as usize, g).0
}

struct Plan {
    window: u16,
    rows: u16,
    cols_split: bool,
    sidebar: bool,
    folded: bool,
    focus: usize,
    panes: [Option<&'static Spec>; 2],
}

fn build(t: &Theme, p: &Plan) -> Snapshot {
    let side = if p.sidebar { DOCK_SIDEBAR } else { 0 };
    let area = p.window - side;
    let rows = p.rows;
    let mut placed: Vec<(usize, Rect)> = vec![];
    let mut sep = None;
    if p.folded {
        placed.push((p.focus, Rect { x: 0, y: 0, cols: area, rows }));
    } else if p.cols_split {
        let l = (area - 1) / 2;
        placed.push((0, Rect { x: 0, y: 0, cols: l, rows }));
        placed.push((1, Rect { x: l + 1, y: 0, cols: area - 1 - l, rows }));
        sep = Some(Sep::Col { x: l, y: 0, rows });
    } else {
        let top = (rows - 1) / 2;
        placed.push((0, Rect { x: 0, y: 0, cols: area, rows: top }));
        placed.push((1, Rect { x: 0, y: top + 1, cols: area, rows: rows - 1 - top }));
        sep = Some(Sep::Row { x: 0, y: top, cols: area });
    }
    let mut shots: Vec<Option<Snapshot>> = vec![];
    let mut bars: Vec<Option<Vec<Cell>>> = vec![];
    for (i, r) in &placed {
        match p.panes[*i] {
            Some(spec) => {
                let has_bar = spec.tabs.len() >= 2 || p.folded;
                let body = r.rows - u16::from(has_bar);
                shots.push(Some(screen_in(t, r.cols, body, spec.lines, spec.cursor)));
                bars.push(has_bar.then(|| bar(t, spec, r.cols, *i == p.focus)));
            }
            None => {
                shots.push(None);
                bars.push(None);
            }
        }
    }
    let areas: Vec<PaneArea> = placed
        .iter()
        .zip(&shots)
        .zip(bars)
        .map(|(((i, r), shot), b)| PaneArea {
            rect: *r,
            more: (p.folded && b.is_some()).then(|| format!("{}/2", p.focus + 1)),
            bar: b,
            screen: shot.as_ref(),
            status: None,
            focused: *i == p.focus,
            dock: 0,
        })
        .collect();
    let dummy = screen_in(t, 1, 1, &[], None);
    let main = shots.iter().flatten().next().unwrap_or(&dummy);
    Compose {
        cols: p.window,
        rows,
        panel: p.sidebar.then(|| sidebar_panel(t, rows)),
        panes: areas,
        seps: sep.into_iter().collect(),
        ..compose(main, &t.palette)
    }
    .build()
}

fn plans() -> [(&'static str, Plan); 4] {
    [
        (
            "two",
            Plan {
                window: 210,
                rows: 12,
                cols_split: true,
                sidebar: true,
                folded: false,
                focus: 0,
                panes: [Some(&LEFT), Some(&RIGHT)],
            },
        ),
        (
            "rows",
            Plan {
                window: 130,
                rows: 21,
                cols_split: false,
                sidebar: true,
                folded: false,
                focus: 1,
                panes: [Some(&LEFT), Some(&RIGHT)],
            },
        ),
        (
            "narrow",
            Plan {
                window: 100,
                rows: 10,
                cols_split: true,
                sidebar: false,
                folded: true,
                focus: 1,
                panes: [Some(&LEFT), Some(&RIGHT)],
            },
        ),
        (
            "empty",
            Plan {
                window: 170,
                rows: 10,
                cols_split: true,
                sidebar: false,
                folded: false,
                focus: 1,
                panes: [Some(&SINGLE), None],
            },
        ),
    ]
}

pub fn scenes() -> Vec<(&'static str, Snapshot)> {
    let mut out = vec![];
    let default = theme();
    let names = ["panes-two", "panes-rows", "panes-narrow", "panes-empty"];
    for ((_, plan), name) in plans().iter().zip(names) {
        out.push((name, build(&default, plan)));
    }
    for (theme_name, a, b, c, d) in THEMES {
        let th = Theme::builtin(theme_name).expect("built in");
        if th == default {
            continue;
        }
        for ((_, plan), name) in plans().iter().zip([a, b, c, d]) {
            out.push((name, build(&th, plan)));
        }
    }
    out
}

const CLAUDE: Spec = Spec {
    tabs: &["claude fix", "bash"],
    active: 0,
    lines: &["> Fix the off-by-one in main.rs", "", "● Update src/main.rs", "  ⎿ +3 -2", "", "> "],
    cursor: Some((2, 5)),
};

const WATCH: Spec = Spec {
    tabs: &["watch"],
    active: 0,
    lines: &["Every 2s: git status", "", "On branch main", "nothing to commit"],
    cursor: None,
};

const MV2_NAMES: [[&str; 3]; 7] = [
    ["panes-three", "panes-three-haetty-classic", "panes-three-ibm-5153-cga-black"],
    ["panes-grid", "panes-grid-haetty-classic", "panes-grid-ibm-5153-cga-black"],
    ["panes-tee", "panes-tee-haetty-classic", "panes-tee-ibm-5153-cga-black"],
    ["panes-max", "panes-max-haetty-classic", "panes-max-ibm-5153-cga-black"],
    ["panes-drag-sep", "panes-drag-sep-haetty-classic", "panes-drag-sep-ibm-5153-cga-black"],
    ["panes-drag-tab", "panes-drag-tab-haetty-classic", "panes-drag-tab-ibm-5153-cga-black"],
    ["panes-dock", "panes-dock-haetty-classic", "panes-dock-ibm-5153-cga-black"],
];

const MV2_THEMES: [&str; 2] = ["haetty classic", "IBM 5153 CGA (Black)"];

struct Mv2 {
    window: u16,
    rows: u16,
    min: u16,
    sidebar: bool,
    model: crate::panes::Panes,
    specs: Vec<&'static Spec>,
    outline: Option<Mv2Outline>,
    dock: bool,
}

#[derive(Clone, Copy)]
enum Mv2Outline {
    Sep(u16),
    Half(usize, crate::panes::Dir),
}

fn mv2_build(t: &Theme, p: &Mv2) -> Snapshot {
    use crate::panes::{Axis, Edge, Zone};
    let side = if p.sidebar { DOCK_SIDEBAR } else { 0 };
    let area = Rect { x: 0, y: 0, cols: p.window - side, rows: p.rows };
    let shown = p.model.place(area, p.min);
    let focus = p.model.focus();
    let n = p.model.len();
    let mut shots = vec![];
    let mut bars = vec![];
    let mut docks = vec![];
    for placed in &shown.panes {
        let spec = p.specs[placed.pane];
        let r = placed.rect;
        let has_bar = spec.tabs.len() >= 2 || shown.folded || shown.maxed;
        let focused = placed.pane == focus;
        let dock = if p.dock && focused { crate::app::dock_width(r.cols, 0, 100).unwrap_or(0) } else { 0 };
        let body = r.rows - u16::from(has_bar);
        shots.push(screen_in(t, r.cols - dock, body, spec.lines, spec.cursor));
        bars.push(has_bar.then(|| bar(t, spec, r.cols, focused)));
        docks.push(dock);
    }
    let areas: Vec<PaneArea> = shown
        .panes
        .iter()
        .zip(&shots)
        .zip(bars)
        .zip(&docks)
        .map(|(((placed, shot), b), dock)| PaneArea {
            rect: placed.rect,
            more: ((shown.folded || shown.maxed) && b.is_some()).then(|| format!("{}/{n}", focus + 1)),
            bar: b,
            screen: Some(shot),
            status: None,
            focused: placed.pane == focus,
            dock: *dock,
        })
        .collect();
    let outline = p.outline.map(|o| match o {
        Mv2Outline::Sep(at) => {
            let edge = Edge { axis: Axis::X, index: 1 };
            let moved = p.model.with_edge(area, p.min, edge, at).unwrap_or_else(|| p.model.clone());
            let lines = moved.place(area, p.min).lines.into_iter().filter(|l| l.edge == edge).map(|l| l.sep).collect();
            ui::Outline::Lines(lines)
        }
        Mv2Outline::Half(pane, d) => {
            let r = shown.panes.iter().find(|x| x.pane == pane).map_or(area, |x| x.rect);
            ui::Outline::Box(crate::panes::zone_rect(r, Zone::Half(d)))
        }
    });
    let mut v = diff_view();
    v.set_layout(crate::diffview::DiffLayoutPref::Auto, 100);
    let main = &shots[0];
    Compose {
        cols: p.window,
        rows: p.rows,
        panel: p.sidebar.then(|| sidebar_panel(t, p.rows)),
        panes: areas,
        seps: shown.seps(),
        outline,
        diff: p.dock.then_some(&v),
        ..compose(main, &t.palette)
    }
    .build()
}

fn mv2_plans() -> Vec<Mv2> {
    use crate::panes::{Dir, Panes, Preset, Split};
    let preset = |p: Preset, focus: usize| {
        let mut m = Panes::default();
        m.apply(p);
        m.set_focus(focus);
        m
    };
    let mut tee = preset(Preset::Columns(2), 1);
    tee.split_focused(Split::Rows);
    let mut max = preset(Preset::Grid, 1);
    max.toggle_max();
    vec![
        Mv2 {
            window: 250,
            rows: 12,
            min: crate::panes::MIN_COLS_DEFAULT,
            sidebar: false,
            model: preset(Preset::Columns(3), 1),
            specs: vec![&LEFT, &RIGHT, &SINGLE],
            outline: None,
            dock: false,
        },
        Mv2 {
            window: 170,
            rows: 21,
            min: crate::panes::MIN_COLS_DEFAULT,
            sidebar: false,
            model: preset(Preset::Grid, 3),
            specs: vec![&LEFT, &RIGHT, &SINGLE, &WATCH],
            outline: None,
            dock: false,
        },
        Mv2 {
            window: 170,
            rows: 21,
            min: crate::panes::MIN_COLS_DEFAULT,
            sidebar: false,
            model: tee,
            specs: vec![&LEFT, &RIGHT, &SINGLE],
            outline: None,
            dock: false,
        },
        Mv2 {
            window: 170,
            rows: 12,
            min: crate::panes::MIN_COLS_DEFAULT,
            sidebar: false,
            model: max,
            specs: vec![&LEFT, &RIGHT, &SINGLE, &WATCH],
            outline: None,
            dock: false,
        },
        Mv2 {
            window: 170,
            rows: 12,
            min: 40,
            sidebar: false,
            model: preset(Preset::Columns(2), 0),
            specs: vec![&LEFT, &RIGHT],
            outline: Some(Mv2Outline::Sep(170 * 60 / 100)),
            dock: false,
        },
        Mv2 {
            window: 170,
            rows: 12,
            min: crate::panes::MIN_COLS_DEFAULT,
            sidebar: false,
            model: preset(Preset::Columns(2), 0),
            specs: vec![&LEFT, &RIGHT],
            outline: Some(Mv2Outline::Half(1, Dir::Right)),
            dock: false,
        },
        Mv2 {
            window: 200,
            rows: 21,
            min: crate::panes::MIN_COLS_DEFAULT,
            sidebar: false,
            model: preset(Preset::Rows(2), 1),
            specs: vec![&LEFT, &CLAUDE],
            outline: None,
            dock: true,
        },
    ]
}

pub(super) fn mv2_scenes() -> Vec<(&'static str, Snapshot)> {
    let mut out = vec![];
    let themes: Vec<Theme> =
        std::iter::once(theme()).chain(MV2_THEMES.iter().map(|n| Theme::builtin(n).expect("built in"))).collect();
    for (k, th) in themes.iter().enumerate() {
        for (plan, names) in mv2_plans().iter().zip(MV2_NAMES) {
            out.push((names[k], mv2_build(th, plan)));
        }
    }
    out
}

#[test]
fn the_mv2_scenes_have_their_sizes_joints_outlines_marks_and_dock() {
    let scenes = mv2_scenes();
    assert_eq!(scenes.len(), 21);
    let mut names: Vec<&str> = scenes.iter().map(|(n, _)| *n).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 21);
    let get = |name: &str| &scenes.iter().find(|(n, _)| *n == name).expect("scene").1;
    let at = |s: &Snapshot, x: u16, y: u16| s.cells[y as usize * s.cols as usize + x as usize].text.clone();
    let row = |s: &Snapshot, y: u16| (0..s.cols).map(|x| at(s, x, y)).collect::<String>();
    let three = get("panes-three");
    assert_eq!((three.cols, three.rows), (250, 12));
    assert_eq!((at(three, 82, 0), at(three, 166, 11)), ("│".to_string(), "│".to_string()));
    let grid = get("panes-grid");
    assert_eq!((grid.cols, grid.rows), (170, 21));
    assert_eq!((at(grid, 84, 10), at(grid, 84, 9), at(grid, 83, 10)), ("┼".into(), "│".into(), "─".into()));
    let tee = get("panes-tee");
    assert_eq!((at(tee, 84, 10), at(tee, 84, 0), at(tee, 85, 10)), ("├".into(), "│".into(), "─".into()));
    assert_ne!(at(tee, 83, 10), "─");
    let max = get("panes-max");
    assert_eq!((max.cols, max.rows), (170, 12));
    assert!(row(max, 0).trim_end().ends_with("2/4"), "{}", row(max, 0));
    assert!(!row(max, 5).contains('│'));
    let sep = get("panes-drag-sep");
    assert_eq!((at(sep, 102, 3), at(sep, 84, 3)), ("│".into(), "│".into()));
    let fg = |s: &Snapshot, x: u16, y: u16| s.cells[y as usize * s.cols as usize + x as usize].fg;
    assert_ne!(fg(sep, 102, 3), fg(sep, 84, 3), "the outline is in the normal grey, the separator dim");
    let tab = get("panes-drag-tab");
    assert_eq!(
        (at(tab, 128, 0), at(tab, 169, 0), at(tab, 128, 11), at(tab, 169, 11)),
        ("┌".into(), "┐".into(), "└".into(), "┘".into())
    );
    let dock = get("panes-dock");
    assert_eq!((dock.cols, dock.rows), (200, 21));
    let flag = |s: &Snapshot, x: u16, y: u16| {
        s.cells[y as usize * s.cols as usize + x as usize].flags.has(CellFlags::HAETTY_UI)
    };
    assert!(flag(dock, 100, 12) && !flag(dock, 99, 12), "the dock starts at the pane's column 100");
    assert!(row(dock, 12).starts_with("> Fix"), "{}", row(dock, 12));
    assert!(dock.cursor.is_some_and(|c| c.y >= 11 && c.x < 100));
}
