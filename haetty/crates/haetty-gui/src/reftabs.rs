use super::*;
use crate::panes::{Rect, Sep};
use crate::tabwidth;
use crate::titlebar::{self, ButtonLayout};
use crate::ui::PaneArea;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Now,
    New,
}

impl Rule {
    fn slug(self) -> &'static str {
        match self {
            Rule::Now => "now",
            Rule::New => "new",
        }
    }
}

fn tv(name: &str) -> TabView<'_> {
    TabView {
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
    }
}

fn old_share(cols: usize, n: usize) -> usize {
    (cols / n.max(1)).clamp(6, 32)
}

fn old_bar(tabs: &[TabView], active: usize, cols: usize, g: Greys, focused: bool) -> Vec<Cell> {
    let mut row = vec![ui::blank(g.dim, g.bg); cols];
    if tabs.is_empty() || cols == 0 {
        return row;
    }
    let share = old_share(cols, tabs.len());
    let mut x = 0;
    for (i, t) in tabs.iter().enumerate() {
        if x >= cols {
            break;
        }
        let end = (x + share).min(cols);
        let is_active = i == active;
        let bg = g.bg;
        let fg = if focused && is_active && !t.exited { g.strong } else { g.dim };
        let bold = focused && is_active;
        for c in &mut row[x..end] {
            *c = ui::blank(fg, bg);
        }
        let mark = match (is_active, t.attention) {
            (false, Attention::Wait) => Some(("● ", g.wait)),
            (false, Attention::Ask) => Some(("? ", g.ask)),
            _ => None,
        };
        let num = format!("{} ", i + 1);
        let mut cx = ui::put(&mut row[..end], x + 1, &num, fg, bg, bold);
        if t.observed {
            cx = ui::put(&mut row[..end], cx, "◦ ", g.dim, bg, false);
        }
        if t.mail {
            cx = ui::put(&mut row[..end], cx, "✉ ", g.dim, bg, false);
        }
        if t.console_host {
            cx = ui::put(&mut row[..end], cx, "† ", g.dim, bg, false);
        }
        if let Some((m, color)) = mark {
            cx = ui::put(&mut row[..end], cx, m, color, bg, true);
        }
        let hint = if t.clear && end.saturating_sub(cx) >= 10 { " /clear" } else { "" };
        let room = end.saturating_sub(cx + 1 + hint.len());
        let host = t.host.as_deref().map(|h| format!(" {h}")).unwrap_or_default();
        let hw = host.chars().count().min(room.saturating_sub(4));
        cx = ui::put(&mut row[..end], cx, &ui::fit(t.name, room - hw), fg, bg, bold);
        if hw > 0 {
            ui::put(&mut row[..end], cx, &ui::fit(&host, hw), g.dim, bg, false);
        }
        if !hint.is_empty() {
            ui::put(&mut row[..end], end - hint.len(), hint, g.dim, bg, false);
        }
        if is_active {
            for c in &mut row[x..end] {
                c.flags.0 |= CellFlags::TAB_ACTIVE;
            }
        }
        x = end;
    }
    row
}

struct Row<'a> {
    tabs: &'a [TabView<'a>],
    active: usize,
    fixed: &'a [Option<u16>],
    max: usize,
}

fn widths(r: &Row, span: usize) -> Vec<usize> {
    tabwidth::layout(&tabwidth::needs(r.tabs, r.active), span, tabwidth::clamp_max(r.max), r.fixed)
}

fn bar(rule: Rule, r: &Row, span: usize, g: Greys, focused: bool) -> Vec<Cell> {
    match rule {
        Rule::Now => old_bar(r.tabs, r.active, span, g, focused),
        Rule::New => {
            let b = ui::Bar { tabs: r.tabs, widths: widths(r, span), active: r.active };
            if focused {
                ui::tab_bar(&b, span, g)
            } else {
                ui::tab_bar_dim(&b, span, g)
            }
        }
    }
}

fn title_row(rule: Rule, r: &Row, cols: usize, g: Greys) -> Vec<Cell> {
    let b = ButtonLayout::default();
    let t = titlebar::layout(cols, &b);
    let span = t.tabs.len();
    let c = titlebar::Chrome { title: "~/projects/haetty", buttons: &b, hover: None, maximized: false };
    let mut row = titlebar::row(&ui::Bar { tabs: r.tabs, widths: widths(r, span), active: r.active }, cols, g, &c);
    if rule == Rule::Now && r.tabs.len() >= 2 {
        row[t.tabs.clone()].clone_from_slice(&old_bar(r.tabs, r.active, span, g, true));
    }
    row
}

const LINES: [&str; 2] = ["$ cargo test -p haetty-gui tabwidth", "$ "];

fn window(t: &Theme, cols: u16, top: Vec<Cell>) -> Snapshot {
    let s = screen_in(t, cols, 2, &LINES, Some((2, 1)));
    Compose { cols, rows: 3, tab_bar: Some(top), ..compose(&s, &t.palette) }.build()
}

struct Pane<'a> {
    row: Row<'a>,
    lines: [&'a str; 2],
}

fn panes(t: &Theme, rule: Rule, cols: u16, shown: &[Pane], focus: usize, folded: bool) -> Snapshot {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let rows = 4u16;
    let rects: Vec<Rect> = if folded {
        vec![Rect { x: 0, y: 0, cols, rows }]
    } else {
        let l = (cols - 1) / 2;
        vec![Rect { x: 0, y: 0, cols: l, rows }, Rect { x: l + 1, y: 0, cols: cols - 1 - l, rows }]
    };
    let more = format!("{}/2", focus + 1);
    let shots: Vec<Snapshot> =
        rects.iter().zip(shown).map(|(r, p)| screen_in(t, r.cols, rows - 1, &p.lines, Some((2, 1)))).collect();
    let areas: Vec<PaneArea> = rects
        .iter()
        .zip(shown)
        .zip(&shots)
        .enumerate()
        .map(|(i, ((r, p), shot))| {
            let focused = folded || i == focus;
            let reserve = if folded && rule == Rule::New { ui::width(&more) + 1 } else { 0 };
            let span = (r.cols as usize).saturating_sub(reserve);
            let mut drawn = bar(rule, &p.row, span, g, focused);
            drawn.resize(r.cols as usize, ui::blank(g.dim, g.bg));
            PaneArea {
                rect: *r,
                bar: Some(drawn),
                more: folded.then(|| more.clone()),
                screen: Some(shot),
                status: None,
                focused,
                dock: 0,
            }
        })
        .collect();
    let seps = if folded { vec![] } else { vec![Sep::Col { x: rects[0].cols, y: 0, rows }] };
    Compose { cols, rows, panes: areas, seps, ..compose(&shots[0], &t.palette) }.build()
}

fn marked() -> Vec<TabView<'static>> {
    let mut v = vec![
        tv("zsh"),
        tv("Claude Code"),
        tv("Fix the flaky reftest"),
        tv("vim notes.md"),
        tv("kim@pauli: ~/src"),
        tv("cmd.exe"),
    ];
    v[1].attention = Attention::Wait;
    v[2].attention = Attention::Ask;
    v[2].clear = true;
    v[3].observed = true;
    v[3].mail = true;
    v[4].host = Some("pauli".into());
    v[5].console_host = true;
    v
}

const OVERFLOW: [&str; 14] = [
    "zsh",
    "Claude Code",
    "cargo test -p haetty-gui",
    "vim",
    "htop",
    "logs",
    "ssh pauli",
    "Refactor the tab bar widths",
    "less build.log",
    "python3",
    "git log --graph",
    "make",
    "node server.js",
    "docs",
];

const HANGUL: &str = "회귀 시험 정리와 탭 폭 자동 조절 설계 검토";
const LATIN: &str = "Investigate why the e2e soak drops frames on Wayland";

#[test]
#[ignore]
fn update_tab_width_dumps() {
    let Some(dir) = std::env::var_os("HAETTY_LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    let t = theme();
    painter.set_look(Look::of(&t));
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let one = [tv("bash")];
    let mut two = [tv("bash"), tv("Claude Code")];
    two[1].attention = Attention::Wait;
    let six = marked();
    let over: Vec<TabView> = OVERFLOW.iter().map(|n| tv(n)).collect();
    let long = [tv("zsh"), tv(HANGUL), tv(LATIN), tv("vim notes.md")];
    let narrow = [tv("zsh"), tv("Claude Code"), tv("vim main.rs"), tv("cargo test")];
    let manual_fixed = [None, Some(30), None, None, Some(10), None];
    let none: [Option<u16>; 0] = [];
    let row = |tabs, active, fixed| Row { tabs, active, fixed, max: tabwidth::DEFAULT_MAX };
    let windows: Vec<(&str, u16, Row, bool)> = vec![
        ("a-one-tab-integrated", 120, row(&one, 0, &none), true),
        ("b-two-tabs", 120, row(&two, 0, &none), false),
        ("b-two-tabs-integrated", 120, row(&two, 0, &none), true),
        ("b-two-tabs-active-waits", 120, row(&two, 1, &none), false),
        ("c-six-marks", 120, row(&six, 0, &none), false),
        ("c-six-marks-integrated", 120, row(&six, 0, &none), true),
        ("d-shrink-8-in-100", 100, row(&over[..8], 0, &none), false),
        ("d-overflow-14-in-100", 100, row(&over, 0, &none), false),
        ("e-long-names", 120, row(&long, 1, &none), false),
        ("e-long-names-max-40", 120, Row { max: 40, ..row(&long, 1, &none) }, false),
        ("g-narrow-50", 50, row(&narrow, 0, &none), false),
        ("g-narrow-48", 48, row(&narrow, 0, &none), false),
        ("h-manual-widths", 120, row(&six, 0, &manual_fixed), false),
    ];
    let mut shots: Vec<(String, Snapshot)> = vec![];
    for (name, cols, r, integrated) in &windows {
        for rule in [Rule::Now, Rule::New] {
            let top =
                if *integrated { title_row(rule, r, *cols as usize, g) } else { bar(rule, r, *cols as usize, g, true) };
            shots.push((format!("tw-{name}-{}", rule.slug()), window(&t, *cols, top)));
        }
    }
    let left_tabs = [tv("zsh"), tv("Claude Code"), tv("회귀 시험 정리")];
    let right_tabs = [tv("vim notes.md"), tv("cargo test -p haetty-gui tabwidth")];
    let split = [
        Pane { row: row(&left_tabs, 1, &none), lines: ["$ claude", "> "] },
        Pane { row: row(&right_tabs, 0, &none), lines: ["$ vim notes.md", "$ "] },
    ];
    let folded = [Pane { row: row(&right_tabs, 1, &none), lines: ["$ cargo test", "$ "] }];
    for rule in [Rule::Now, Rule::New] {
        shots.push((format!("tw-f-two-panes-{}", rule.slug()), panes(&t, rule, 120, &split, 0, false)));
        shots.push((format!("tw-g-narrow-folded-pane-{}", rule.slug()), panes(&t, rule, 50, &folded, 1, true)));
    }
    for (name, snap) in shots {
        let cv = render(&mut painter, &snap, None, None);
        std::fs::write(dir.join(format!("{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
    }
}
