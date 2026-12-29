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
        unintegrated: false,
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
        })
        .collect();
    let dummy = screen_in(t, 1, 1, &[], None);
    let main = shots.iter().flatten().next().unwrap_or(&dummy);
    Compose {
        cols: p.window,
        rows,
        panel: p.sidebar.then(|| sidebar_panel(t, rows)),
        panes: areas,
        sep,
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
