use std::path::{Path, PathBuf};

use haetty_core::theme::Theme;
use haetty_core::{Cell, CellFlags, Cursor, CursorShape, Rgb, Snapshot, Underline};
use haetty_proto::wire::{Attention, ClaudeInfo, EditMeta, Limit, Worker};

use crate::font::Fonts;
use crate::geom::Layout;
use crate::render::canvas::{pack, unpack, Canvas};
use crate::render::paint::{Look, Painter};
use crate::render::shapes::Symbols;
use crate::render::{PaddingStyle, Preedit, Scene};
use crate::ui::{self, Compose, Greys, TabView};

const FG: Rgb = Rgb { r: 220, g: 220, b: 220 };
const BG: Rgb = Rgb { r: 30, g: 30, b: 30 };

fn theme() -> Theme {
    Theme::default()
}
const PROMPT: Rgb = Rgb { r: 120, g: 190, b: 120 };
const COLS: u16 = 60;
const ROWS: u16 = 12;
const PX: f32 = 13.0 * 96.0 / 72.0;
const NOW_MS: u64 = 1_793_880_000_000;
const PANEL_COLS: usize = 25;

const MAX_DIFF_FRACTION: f64 = 0.0005;
const MAX_CHANNEL_DELTA: u8 = 48;

fn encode(w: u32, h: u32, pixels: &[u32]) -> Vec<u8> {
    let mut out = format!("CCRF1 {w} {h}\n").into_bytes();
    let mut i = 0;
    while i < pixels.len() {
        let p = pixels[i];
        let mut n = 1;
        while i + n < pixels.len() && pixels[i + n] == p && n < u16::MAX as usize {
            n += 1;
        }
        let c = unpack(p);
        out.extend_from_slice(&(n as u16).to_le_bytes());
        out.extend_from_slice(&[c.r, c.g, c.b]);
        i += n;
    }
    out
}

fn decode(data: &[u8]) -> Result<(u32, u32, Vec<u32>), String> {
    let nl = data.iter().position(|&b| b == b'\n').ok_or("no header")?;
    let header = std::str::from_utf8(&data[..nl]).map_err(|_| "header is not text")?;
    let mut it = header.split(' ');
    if it.next() != Some("CCRF1") {
        return Err(format!("bad header {header:?}"));
    }
    let mut num = || it.next().and_then(|s| s.parse::<u32>().ok()).ok_or_else(|| format!("bad header {header:?}"));
    let (w, h) = (num()?, num()?);
    let total = w as usize * h as usize;
    let body = &data[nl + 1..];
    if !body.len().is_multiple_of(5) {
        return Err("truncated run".into());
    }
    let mut pixels = Vec::with_capacity(total);
    for run in body.chunks(5) {
        let n = u16::from_le_bytes([run[0], run[1]]) as usize;
        if n == 0 || pixels.len() + n > total {
            return Err("bad run length".into());
        }
        let p = pack(Rgb { r: run[2], g: run[3], b: run[4] });
        pixels.extend(std::iter::repeat_n(p, n));
    }
    if pixels.len() != total {
        return Err(format!("{} pixels, expected {total}", pixels.len()));
    }
    Ok((w, h, pixels))
}

#[derive(Debug)]
struct Diff {
    count: usize,
    total: usize,
    bbox: Option<(u32, u32, u32, u32)>,
    max_delta: u8,
    mask: Vec<bool>,
}

impl Diff {
    fn fails(&self) -> bool {
        self.count as f64 > self.total as f64 * MAX_DIFF_FRACTION || self.max_delta > MAX_CHANNEL_DELTA
    }

    fn describe(&self) -> String {
        let pct = 100.0 * self.count as f64 / self.total.max(1) as f64;
        let bbox = self.bbox.map_or("-".into(), |(x0, y0, x1, y1)| format!("x {x0}..={x1}, y {y0}..={y1}"));
        format!(
            "{} of {} pixels differ ({pct:.3} %), bounding box {bbox}, max channel delta {}",
            self.count, self.total, self.max_delta
        )
    }
}

fn compare(w: u32, expected: &[u32], actual: &[u32]) -> Diff {
    let mut d = Diff { count: 0, total: actual.len(), bbox: None, max_delta: 0, mask: vec![false; actual.len()] };
    for (i, (&e, &a)) in expected.iter().zip(actual).enumerate() {
        if e == a {
            continue;
        }
        let (e, a) = (unpack(e), unpack(a));
        let delta = e.r.abs_diff(a.r).max(e.g.abs_diff(a.g)).max(e.b.abs_diff(a.b));
        d.max_delta = d.max_delta.max(delta);
        d.count += 1;
        d.mask[i] = true;
        let (x, y) = (i as u32 % w, i as u32 / w);
        d.bbox = Some(match d.bbox {
            None => (x, y, x, y),
            Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
        });
    }
    d
}

fn rgba(pixels: &[u32]) -> Vec<u8> {
    pixels.iter().flat_map(|&p| (p | 0xff00_0000).rotate_left(8).to_be_bytes()).collect()
}

fn diff_image(actual: &[u32], mask: &[bool]) -> Vec<u32> {
    let grey = Rgb { r: 0, g: 0, b: 0 };
    let hit = pack(Rgb { r: 255, g: 0, b: 255 });
    actual
        .iter()
        .zip(mask)
        .map(|(&p, &m)| if m { hit } else { pack(crate::render::canvas::mix(unpack(p), grey, 90)) })
        .collect()
}

fn screen(cols: u16, rows: u16, lines: &[&str], cursor: Option<(u16, u16)>) -> Snapshot {
    screen_in(&theme(), cols, rows, lines, cursor)
}

fn screen_in(t: &Theme, cols: u16, rows: u16, lines: &[&str], cursor: Option<(u16, u16)>) -> Snapshot {
    let (fg, bg) = (t.foreground, t.background);
    let mut grid = vec![vec![Cell::default(); cols as usize]; rows as usize];
    for (row, line) in grid.iter_mut().zip(lines) {
        let (x, rest) = match line.strip_prefix("$ ") {
            Some(rest) => (ui::put(row, 0, "$ ", PROMPT, bg, true), rest),
            None => (0, *line),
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

fn compose<'a>(screen: &'a Snapshot, accents: &'a [Rgb; 16]) -> Compose<'a> {
    Compose {
        dock: 0,
        screen,
        accents,
        cols: COLS,
        rows: ROWS,
        tab_bar: None,
        status: None,
        panel: None,
        diff: None,
        palette: None,
        hint: None,
        link: None,
        settings: None,
        gear: None,
        panes: vec![],
        sep: None,
        strip: None,
    }
}

fn gear(hover: bool) -> ui::Gear<'static> {
    ui::Gear { col: COLS as usize - 1, row: ROWS as usize - 1, text: ui::GEAR, hover }
}

struct Defaults(crate::config::Config);

impl crate::settings::Source for Defaults {
    fn value(&self, key: &str) -> String {
        self.0.value(key).unwrap_or_default()
    }
    fn on_command_line(&self, _: &str) -> bool {
        false
    }
    fn themes(&self) -> Vec<String> {
        Theme::builtin_names().map(str::to_string).collect()
    }
    fn fonts(&mut self) -> Vec<String> {
        vec![]
    }
    fn path(&self) -> String {
        "~/.config/haetty/config".into()
    }
}

fn claude_info() -> ClaudeInfo {
    ClaudeInfo {
        model: "claude-opus".into(),
        context_pct: Some(42.0),
        context_size: Some(200_000),
        limits: vec![Limit { name: "five_hour".into(), used_pct: 12.0, resets_at: Some(1_793_890_800) }],
        cost_usd: Some(1.23),
        lines_added: 12,
        lines_removed: 4,
        files_changed: 3,
        edits: 5,
        last_edit: Some(EditMeta {
            path: "src/parser.rs".into(),
            agent: "main".into(),
            at_ms: NOW_MS - 20_000,
            added: 12,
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
                target: "parser.rs".into(),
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
        files: vec![haetty_proto::wire::FileStat {
            path: "src/parser.rs".into(),
            added: 12,
            removed: 4,
            edits: 2,
            at_ms: NOW_MS - 20_000,
        }],
        updated_ms: NOW_MS - 2_000,
        ..Default::default()
    }
}

fn decorated(cols: u16, rows: u16) -> Snapshot {
    let mut s = screen(cols, rows, &["$ printf ...", "", "", "", "$ "], Some((2, 4)));
    let t = theme();
    let mut put = |y: u16, x: u16, text: &str, ul: Option<(Underline, Option<Rgb>)>, link: Option<&str>| {
        let mut row = vec![Cell::default(); cols as usize];
        let end = ui::put(&mut row, 0, text, t.foreground, t.background, false);
        for (i, c) in row.into_iter().take(end).enumerate() {
            let mut c = c;
            if let Some((k, col)) = ul {
                c.flags.0 |= CellFlags::UNDERLINE;
                c.underline = k;
                c.underline_color = col;
            }
            c.link = link.map(Into::into);
            s.cells[y as usize * cols as usize + x as usize + i] = c;
        }
        x + end as u16
    };
    let red = Some(Rgb { r: 0xe0, g: 0x40, b: 0x40 });
    let mut x = 0;
    for (k, name) in [
        (Underline::Single, "single"),
        (Underline::Double, "double"),
        (Underline::Curly, "curly"),
        (Underline::Dotted, "dotted"),
        (Underline::Dashed, "dashed"),
    ] {
        x = put(1, x, name, Some((k, None)), None) + 1;
    }
    put(2, 0, "curly in colour 58", Some((Underline::Curly, red)), None);
    let x = put(3, 0, "see ", None, None);
    let x = put(3, x, "the docs", None, Some("https://example.invalid/docs/guide.html"));
    let x = put(3, x, " or ", None, None);
    put(3, x, "this file", None, Some("file:///home/user/notes.txt"));
    s
}

fn scenes() -> Vec<(&'static str, Snapshot, Option<Preedit>, Option<&'static str>)> {
    let t = theme();
    let acc = t.palette;
    let g = Greys::new(t.foreground, t.background, &acc);
    let compose = |s| compose(s, &acc);
    let mut out = vec![];

    let s = screen(COLS, ROWS, &[], Some((0, 0)));
    out.push(("empty", compose(&s).build(), None, None));

    let typed = "$ 한글 입";
    let s = screen(
        COLS,
        ROWS,
        &["$ echo 안녕하세요", "안녕하세요", "$ printf '한글 입력 테스트\\n'", "한글 입력 테스트", typed],
        Some((ui::width(typed) as u16, 4)),
    );
    let pre = Preedit { text: "력".into(), cursor: Some((3, 3)) };
    out.push(("hangul-preedit", compose(&s).build(), Some(pre), None));

    let s = screen(
        COLS,
        ROWS - 1,
        &["$ cargo build", "   Compiling haetty v0.1.0", "    Finished `dev` profile in 4.2s", "$ "],
        Some((2, 3)),
    );
    let tabs = [
        TabView {
            name: "bash",
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
        TabView {
            name: "Claude Code",
            exited: false,
            attention: Attention::Wait,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
        TabView {
            name: "vim main.rs",
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
        TabView {
            name: "cargo test",
            exited: true,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
    ];
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 0, COLS as usize), COLS as usize, g);
    out.push(("tabs", Compose { tab_bar: Some(bar), ..compose(&s) }.build(), None, None));
    #[cfg(windows)]
    {
        let mut hosted = tabs.clone();
        hosted[2].console_host = true;
        let bar = ui::tab_bar(&ui::Bar::auto(&hosted, 0, COLS as usize), COLS as usize, g);
        out.push(("tabs-console-host", Compose { tab_bar: Some(bar), ..compose(&s) }.build(), None, None));
    }

    use crate::titlebar::{self, Button, ButtonLayout};
    let b = ButtonLayout::default();
    let s = screen(COLS, ROWS - 1, &["$ ls", "Cargo.toml  README.md  crates  docs", "$ "], Some((2, 2)));
    let one = [TabView {
        name: "bash",
        exited: false,
        attention: Attention::None,
        observed: false,
        clear: false,
        mail: false,
        console_host: false,
        host: None,
        program: None,
        program_colour: None,
    }];
    let span = titlebar::layout(COLS as usize, &b).tabs.len();
    let c = titlebar::Chrome { title: "~/projects/haetty", buttons: &b, hover: None, maximized: false };
    let row = titlebar::row(&ui::Bar::auto(&one, 0, span), COLS as usize, g, &c);
    out.push(("integrated-title", Compose { tab_bar: Some(row), ..compose(&s) }.build(), None, None));
    let two = [
        one[0].clone(),
        TabView {
            name: "Claude Code",
            exited: false,
            attention: Attention::Wait,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
    ];
    let c = titlebar::Chrome { title: "", buttons: &b, hover: Some(Button::Close), maximized: false };
    let row = titlebar::row(&ui::Bar::auto(&two, 0, span), COLS as usize, g, &c);
    out.push(("integrated-tabs", Compose { tab_bar: Some(row), ..compose(&s) }.build(), None, None));

    let info = claude_info();
    let area = ROWS as usize;
    let side = |info: Option<&ClaudeInfo>, workers: &[crate::sidebar::WorkerRow], h: usize, selected: Option<usize>| {
        let m = crate::sidebar::Model {
            claude: info,
            folder: "~/projects/haetty".into(),
            root: "/home/u/projects/haetty".into(),
            branch: Some("main".into()),
            git: None,
            workers,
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
            selected,
            keys: false,
            host: None,
            bridged: false,
            status_only: false,
            program: None,
            processes: None,
        };
        crate::sidebar::draw(&m, PANEL_COLS, h, g).0
    };
    let s = screen(
        COLS - PANEL_COLS as u16,
        area as u16,
        &[
            "> Fix the off-by-one in parser.rs",
            "",
            "● Read src/parser.rs",
            "● Update src/parser.rs",
            "  ⎿ +12 -4",
            "",
            "● The loop now stops at len.",
            "",
            "> ",
        ],
        Some((2, 8)),
    );
    let panel = side(Some(&info), &[], area, None);
    out.push((
        "claude-sidebar",
        Compose { panel: Some(panel), gear: Some(gear(false)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let panel = side(Some(&info), &[], area, Some(3));
    out.push((
        "sidebar-focus",
        Compose { panel: Some(panel), gear: Some(gear(false)), ..compose(&s) }.build(),
        None,
        None,
    ));

    use haetty_cc::orch::WorkerState as W;
    let tabs = [
        TabView {
            name: &format!("{} Fix the parser", W::Verified.glyph()),
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
        TabView {
            name: &format!("{} Port the tests", W::Running.glyph()),
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
        TabView {
            name: &format!("{} Update docs", W::Blocked.glyph()),
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
    ];
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 0, COLS as usize), COLS as usize, g);
    let rows = [
        crate::sidebar::WorkerRow {
            text: format!("{} t1 Fix the parser · verified", W::Verified.glyph()),
            blockers: Some("none".into()),
            next: Some("review and merge".into()),
            session: "s1".into(),
            ..Default::default()
        },
        crate::sidebar::WorkerRow {
            text: format!("{} t2 Port the tests · running", W::Running.glyph()),
            agents: 2,
            session: "s2".into(),
            ..Default::default()
        },
        crate::sidebar::WorkerRow {
            text: format!("{} t3 Update docs · blocked", W::Blocked.glyph()),
            session: "s3".into(),
            ..Default::default()
        },
    ];
    let area = ROWS as usize - 1;
    let s = screen(COLS - PANEL_COLS as u16, area as u16, &["● Done.", "", "STATUS: verified", "", "> "], Some((2, 4)));
    let info =
        ClaudeInfo { turns: 1, name: "t1 Fix the parser".into(), updated_ms: NOW_MS - 2_000, ..Default::default() };
    let panel = side(Some(&info), &rows, area, None);
    out.push((
        "workers",
        Compose { tab_bar: Some(bar.clone()), panel: Some(panel), gear: Some(gear(false)), ..compose(&s) }.build(),
        None,
        None,
    ));

    let rows = [
        crate::sidebar::WorkerRow {
            text: format!("{} t1 Fix the parser · running", W::Running.glyph()),
            session: "s1".into(),
            ..Default::default()
        },
        crate::sidebar::WorkerRow {
            text: format!("{} t2 Port the tests · verified", W::Verified.glyph()),
            session: "s2".into(),
            host: Some("pauli".into()),
            blockers: Some("none".into()),
            ..Default::default()
        },
        crate::sidebar::WorkerRow {
            text: format!("{} t3 Update docs · running · host unreachable", W::Running.glyph()),
            host: Some("dirac".into()),
            agents: 1,
            ..Default::default()
        },
    ];
    let panel = side(Some(&info), &rows, area, None);
    out.push((
        "workers-host",
        Compose { tab_bar: Some(bar.clone()), panel: Some(panel), gear: Some(gear(false)), ..compose(&s) }.build(),
        None,
        None,
    ));

    let rows = [
        crate::sidebar::WorkerRow {
            text: format!("{} t1 Fix the parser · running", W::Running.glyph()),
            session: "s1".into(),
            ..Default::default()
        },
        crate::sidebar::WorkerRow {
            text: "– t5 ".into(),
            session: "s5".into(),
            held: Some(("held · by rakazo · click to start".into(), "Port the tests".into())),
            ..Default::default()
        },
    ];
    let panel = side(Some(&info), &rows, area, None);
    out.push((
        "workers-held",
        Compose { tab_bar: Some(bar.clone()), panel: Some(panel), gear: Some(gear(false)), ..compose(&s) }.build(),
        None,
        None,
    ));

    let lessons = crate::sidebar::LessonsModel {
        summary: "3 open · rules 137, 86 none".into(),
        waiting: vec!["names".into()],
        reasons: vec![("stable".into(), "t5 blocked: no deny rule yet".into())],
    };
    let rows = [crate::sidebar::WorkerRow {
        text: format!("{} t4 lesson: names · running", W::Running.glyph()),
        session: "s4".into(),
        summary: Some("/state/tasks/t4.briefing.md".into()),
        ..Default::default()
    }];
    let info = ClaudeInfo { turns: 3, name: "Fix the parser".into(), updated_ms: NOW_MS - 2_000, ..Default::default() };
    let m = crate::sidebar::Model {
        claude: Some(&info),
        folder: "~/projects/haetty".into(),
        root: "/home/u/projects/haetty".into(),
        branch: Some("main".into()),
        git: None,
        workers: &rows,
        log: &[],
        unintegrated: None,
        bare: None,
        proxy_missing: false,
        folded: &[],
        hidden: &[],
        tokens: None,
        lessons: Some(&lessons),
        tools: None,
        mark: true,
        now_ms: NOW_MS,
        selected: None,
        keys: false,
        host: None,
        bridged: false,
        status_only: false,
        program: None,
        processes: None,
    };
    let panel = crate::sidebar::draw(&m, PANEL_COLS, area, g).0;
    let s = screen(COLS - PANEL_COLS as u16, area as u16, &["> rename it back", ""], Some((2, 0)));
    out.push((
        "lessons-sidebar",
        Compose { panel: Some(panel), gear: Some(gear(false)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let said = |seq: u64, ago: u64, from: &str, size: &str, depth: &str| haetty_proto::wire::LogEvent {
        seq,
        ms: NOW_MS - ago,
        kind: "message_delivered".into(),
        session: "s1".into(),
        fields: vec![("from".into(), from.into()), ("size".into(), size.into()), ("depth".into(), depth.into())],
    };
    let log = [said(1, 95_000, "pauli:t3", "2.1 KiB", "1"), said(2, 20_000, "pauli:t3", "512 B", "2")];
    let rows: [crate::sidebar::WorkerRow; 0] = [];
    let info = ClaudeInfo { turns: 3, name: "Fix the parser".into(), updated_ms: NOW_MS - 2_000, ..Default::default() };
    let m = crate::sidebar::Model {
        claude: Some(&info),
        folder: "~/projects/haetty".into(),
        root: "/home/u/projects/haetty".into(),
        branch: Some("main".into()),
        git: None,
        workers: &rows,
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
        selected: None,
        keys: false,
        host: None,
        bridged: false,
        status_only: false,
        program: None,
        processes: None,
    };
    let panel = crate::sidebar::draw(&m, PANEL_COLS, area, g).0;
    let s = screen(
        COLS - PANEL_COLS as u16,
        area as u16,
        &["[haetty: message from pauli:t3, 512 B, reply with haetty send pauli:t3]", "", "> "],
        Some((2, 2)),
    );
    out.push((
        "message-log-remote",
        Compose { panel: Some(panel), gear: Some(gear(false)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let keys = crate::keymap::Keymap::default();
    let hosts =
        ui::Palette::message_hosts(vec![("pauli".into(), "both".into()), ("dirac".into(), "receive".into())], true);
    let s = screen(COLS, ROWS, &["> ", ""], Some((2, 0)));
    out.push(("palette-message-hosts", Compose { palette: Some((&hosts, &keys)), ..compose(&s) }.build(), None, None));
    out.extend(agent_message_scenes(&keys));
    let mut note =
        ui::Palette::note("rejected · src/parser.rs:12-18 is attached".into(), vec!["names".into(), "stable".into()]);
    note.query = "the loop bound again".into();
    note.note_step();
    note.query = "na".into();
    let s = screen(COLS, ROWS, &["> ", ""], Some((2, 0)));
    out.push(("lessons-note", Compose { palette: Some((&note, &keys)), ..compose(&s) }.build(), None, None));
    let book = haetty_cc::lessons::Book::parse(
        "# haetty lessons 1: id, time, location, signal, note, group, state, link, evidence, incident\n\
         L1\t2026-12-01T09:00:00Z\tsrc/parser.rs:12-18\trejected\tthe loop bound again\tnames\topen\t\t\t\n\
         L2\t2026-12-01T09:20:00Z\t\tnote\tlen used as an index\tnames\topen\t\t\t\n\
         L3\t2026-12-01T09:40:00Z\t\tnote\ta test talked to the stable daemon\tstable\topen\t\t\tyes\n\
         L4\t2026-11-30T15:00:00Z\t\trepeated-failure\tgate pipefail\tgate\tencoded\t#93 scripts/gate.sh\t\t\n",
    );
    let rules = haetty_cc::lessons::Rules { total: 137, none: 86, partial: 18 };
    let view = crate::lessonview::LessonView::list(&book, Some(&rules), &[]);
    let s = screen(COLS, ROWS, &[""], Some((0, 0)));
    out.push((
        "lessons-overlay",
        Compose { settings: Some((view.draw(COLS as usize, ROWS as usize, g), None)), ..compose(&s) }.build(),
        None,
        None,
    ));

    let view = sessions_sample();
    out.push((
        "sessions-overlay",
        Compose { settings: Some((view.draw(COLS as usize, ROWS as usize, g), None)), ..compose(&s) }.build(),
        None,
        None,
    ));

    let view = sessions_hosts_sample();
    out.push((
        "sessions-hosts-overlay",
        Compose { settings: Some((view.draw(COLS as usize, ROWS as usize, g), None)), ..compose(&s) }.build(),
        None,
        None,
    ));

    let view = connections_sample();
    out.push((
        "connections-overlay",
        Compose { settings: Some((view.draw(COLS as usize, ROWS as usize, g), None)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let tools = tools_sample();
    let info =
        ClaudeInfo { turns: 2, name: "Wire the server".into(), updated_ms: NOW_MS - 2_000, ..Default::default() };
    let m = crate::sidebar::Model {
        claude: Some(&info),
        folder: "~/projects/haetty".into(),
        root: "/home/u/projects/haetty".into(),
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
        tools: Some(&tools),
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
    let area = ROWS as usize;
    let panel = crate::sidebar::draw(&m, PANEL_COLS, area, g).0;
    let s2 = screen(COLS - PANEL_COLS as u16, area as u16, &["> ", ""], Some((2, 0)));
    out.push((
        "tools-sidebar",
        Compose { panel: Some(panel), gear: Some(gear(false)), ..compose(&s2) }.build(),
        None,
        None,
    ));

    let view = hosts_sample();
    out.push((
        "hosts-overlay",
        Compose { settings: Some((view.draw(COLS as usize, ROWS as usize, g), None)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let (bar, panel, s3) = ssh_tab_parts(&theme(), g, COLS, ROWS);
    out.push((
        "ssh-tab-lost",
        Compose { tab_bar: Some(bar), panel: Some(panel), hint: Some(crate::hosts::LOST_LINE), ..compose(&s3) }.build(),
        None,
        None,
    ));
    let mut view = hosts_sample();
    view.key("x", Some("x"), 20);
    view.key("down", None, 20);
    out.push((
        "hosts-exit-node",
        Compose { settings: Some((view.draw(COLS as usize, ROWS as usize, g), None)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let (bar, panel, s5) = ssh_status_parts(&theme(), g, COLS, ROWS);
    out.push((
        "ssh-tab-status",
        Compose { tab_bar: Some(bar), panel: Some(panel), ..compose(&s5) }.build(),
        None,
        None,
    ));
    let (bar, panel, s4) = remote_tab_parts(&theme(), g, COLS, ROWS);
    out.push((
        "remote-tab-lost",
        Compose {
            tab_bar: Some(bar.clone()),
            panel: Some(panel.clone()),
            hint: Some(crate::bridges::LOST_LINE),
            ..compose(&s4)
        }
        .build(),
        None,
        None,
    ));
    out.push((
        "remote-tab-asks",
        Compose {
            tab_bar: Some(bar),
            panel: Some(panel),
            hint: Some("pauli: (kim@pauli) Verification code: "),
            ..compose(&s4)
        }
        .build(),
        None,
        None,
    ));
    let (bar, panel, s7) = remote_tab_marked(&theme(), g, COLS, ROWS, &crate::tsway::host_mark("pauli", true, false));
    out.push((
        "remote-tab-ts",
        Compose { tab_bar: Some(bar.clone()), panel: Some(panel.clone()), ..compose(&s7) }.build(),
        None,
        None,
    ));
    let (view_bar, view_panel, s8) =
        remote_tab_marked(&theme(), g, COLS, ROWS, &crate::tsway::host_mark("pauli", true, true));
    out.push((
        "remote-tab-view",
        Compose { tab_bar: Some(view_bar.clone()), panel: Some(view_panel.clone()), ..compose(&s8) }.build(),
        None,
        None,
    ));
    let view_hint = crate::tsway::view_hint("pauli", "winpc");
    out.push((
        "remote-tab-view-hint",
        Compose { tab_bar: Some(view_bar), panel: Some(view_panel), hint: Some(&view_hint), ..compose(&s8) }.build(),
        None,
        None,
    ));
    let refused = link_line(
        crate::bridges::State::Stopped(crate::tsway::failure_text(
            "pauli",
            &crate::tsway::Failure::Refused("not allowed".into()),
        )),
        true,
    );
    out.push((
        "remote-tab-refused",
        Compose { tab_bar: Some(bar.clone()), panel: Some(panel.clone()), hint: Some(&refused), ..compose(&s7) }
            .build(),
        None,
        None,
    ));
    let update = link_line(
        crate::bridges::State::Stopped("remote haetty 0.8.0 (protocol 27), here haetty 0.9.0 (protocol 28)".into()),
        false,
    );
    out.push((
        "remote-tab-update",
        Compose { tab_bar: Some(bar), panel: Some(panel), hint: Some(&update), ..compose(&s7) }.build(),
        None,
        None,
    ));
    let view = hosts_ts_sample();
    out.push((
        "hosts-ts-row",
        Compose { settings: Some((view.draw(COLS as usize, ROWS as usize, g), None)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let (bar, panel, s6) = remote_sidebar_parts(&theme(), g, COLS, ROWS);
    out.push((
        "remote-tab-sidebar",
        Compose { tab_bar: Some(bar), panel: Some(panel), ..compose(&s6) }.build(),
        None,
        None,
    ));
    let sample = procs_sample();
    let area = ROWS as usize - 1;
    let draw = |v: &crate::procview::ProcView, cols: usize| v.draw(cols, area, g);
    let s8 = screen(COLS, ROWS, &["$ npm run dev", "", "$ "], Some((2, 2)));
    let (bar, panel, s9) = processes_sidebar_parts(&theme(), g, COLS, ROWS, ("4", None));
    out.push((
        "processes-list",
        Compose {
            tab_bar: Some(bar),
            panel: Some(panel),
            settings: Some((draw(&sample, COLS as usize - PANEL_COLS), None)),
            ..compose(&s9)
        }
        .build(),
        None,
        None,
    ));
    let mut termed = procs_sample();
    termed.key("x", 20);
    termed.ended(Ok(haetty_proto::wire::EndSignal::Term), 2000);
    out.push((
        "processes-term",
        Compose { settings: Some((draw(&termed, COLS as usize), None)), ..compose(&s8) }.build(),
        None,
        None,
    ));
    let mut refused = procs_sample();
    refused.key("x", 20);
    refused.ended(Err("not in the session's tree or its marker".into()), 2000);
    out.push((
        "processes-refused",
        Compose { settings: Some((draw(&refused, COLS as usize), None)), ..compose(&s8) }.build(),
        None,
        None,
    ));
    let (bar, panel, s9) = processes_sidebar_parts(&theme(), g, COLS, ROWS, ("4", Some("2m05 ago")));
    out.push((
        "processes-sidebar",
        Compose { tab_bar: Some(bar), panel: Some(panel), ..compose(&s9) }.build(),
        None,
        None,
    ));

    let git_wide = screen(120, 14, &["$ ", "", ""], Some((0, 2)));
    let git_small = screen(COLS, ROWS, &["$ ", "", ""], Some((0, 2)));
    let mut log = crate::gitscreen::tests::sample();
    log.key("enter", false, 120, 14);
    log.key("down", false, 120, 14);
    let git_views = [
        ("git-list", crate::gitscreen::tests::sample(), &git_wide),
        ("git-log", log, &git_wide),
        ("git-commit", crate::gitscreen::tests::commit_sample(), &git_wide),
        ("git-changes", crate::gitscreen::tests::changes_sample(), &git_wide),
        ("git-hunk", crate::gitscreen::tests::hunk_sample(), &git_wide),
        ("git-branches", crate::gitscreen::tests::branches_sample(), &git_wide),
        ("git-conflicts", crate::gitscreen::tests::conflicts_sample(), &git_wide),
        ("git-hub", crate::gitscreen::tests::hubs_sample(), &git_wide),
        ("git-remote", crate::gitscreen::tests::remote_sample(), &git_wide),
        ("git-remote-down", crate::gitscreen::tests::remote_down_sample(), &git_wide),
    ];
    for (name, v, s) in git_views.iter() {
        let rows = v.draw(s.cols as usize, s.rows as usize, g);
        out.push((
            name,
            Compose { cols: s.cols, rows: s.rows, settings: Some((rows, None)), ..compose(s) }.build(),
            None,
            None,
        ));
    }
    let conflict = crate::gitconflict::tests::sample();
    let mut grid = vec![vec![crate::ui::blank(g.normal, g.bg); 120]; 14];
    conflict.draw(&mut grid, crate::diffview::Rect { x: 0, y: 0, w: 120, h: 14 }, g);
    out.push((
        "git-conflict",
        Compose { cols: 120, rows: 14, settings: Some((grid, None)), ..compose(&git_wide) }.build(),
        None,
        None,
    ));
    let mut narrow = crate::gitscreen::tests::sample();
    narrow.key("enter", false, COLS as usize, ROWS as usize);
    let rows = narrow.draw(COLS as usize, ROWS as usize, g);
    out.push(("git-narrow", Compose { settings: Some((rows, None)), ..compose(&git_small) }.build(), None, None));

    let fleet_screen = screen(COLS, ROWS, &["$ ", "", ""], Some((0, 2)));
    let fleet = |v: &crate::fleetview::FleetView| {
        Compose { settings: Some((v.draw(COLS as usize, ROWS as usize, g), None)), ..compose(&fleet_screen) }.build()
    };
    out.push(("fleet-list", fleet(&fleet_sample(false, false, false)), None, None));
    out.push(("fleet-waiting", fleet(&fleet_sample(true, false, false)), None, None));
    out.push(("fleet-as-of", fleet(&fleet_sample(false, true, false)), None, None));
    out.push(("fleet-folded", fleet(&fleet_sample(false, false, true)), None, None));
    out.push(("fleet-not-now", fleet(&fleet_not_now_sample()), None, None));
    out.push(("fleet-tailnet", fleet(&fleet_tailnet_sample()), None, None));

    let chose = [
        haetty_proto::wire::LogEvent {
            seq: 1,
            ms: NOW_MS - 150_000,
            kind: "turn_end".into(),
            session: "s".into(),
            fields: vec![],
        },
        haetty_proto::wire::LogEvent {
            seq: 2,
            ms: NOW_MS - 60_000,
            kind: "dispatch".into(),
            session: "s".into(),
            fields: vec![("line".into(), "chose pauli: 1 worker, load 0.2".into())],
        },
    ];
    let info_d =
        ClaudeInfo { turns: 2, name: "Wire the server".into(), updated_ms: NOW_MS - 2_000, ..Default::default() };
    let m = crate::sidebar::Model {
        claude: Some(&info_d),
        folder: "~/projects/haetty".into(),
        root: "/home/u/projects/haetty".into(),
        branch: Some("main".into()),
        git: None,
        workers: &[],
        log: &chose,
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
    let panel = crate::sidebar::draw(&m, PANEL_COLS, ROWS as usize, g).0;
    let s_log = screen(COLS - PANEL_COLS as u16, ROWS, &["> ", ""], Some((2, 0)));
    out.push((
        "dispatch-log",
        Compose { panel: Some(panel), gear: Some(gear(false)), ..compose(&s_log) }.build(),
        None,
        None,
    ));
    let dispatch_keys = crate::keymap::Keymap::default();
    let dispatch_pal = ui::Palette::dispatch(vec![
        ("pauli".into(), "not now (a worker did not start: t7)".into()),
        ("dirac".into(), "not now (a worker did not start: t2)".into()),
    ]);
    let s_pal = screen(COLS, ROWS, &["> ", ""], Some((2, 0)));
    out.push((
        "dispatch-palette",
        Compose { palette: Some((&dispatch_pal, &dispatch_keys)), ..compose(&s_pal) }.build(),
        None,
        None,
    ));

    let s = screen(COLS, ROWS, &["$ ls", "Cargo.toml  README.md  crates  docs", "$ "], Some((2, 2)));
    out.push(("shell-gear", Compose { gear: Some(gear(true)), ..compose(&s) }.build(), None, None));
    let mut panel = crate::settings::SettingsPanel::default();
    let mut grid = vec![vec![Cell::default(); COLS as usize]; ROWS as usize];
    let at = panel.draw(&mut grid, g, &mut Defaults(crate::config::Config::default()));
    out.push(("settings", Compose { settings: Some((grid, at)), ..compose(&s) }.build(), None, None));

    let s = screen(COLS, ROWS - 1, &["> fix the parser", ""], Some((2, 0)));
    let info = ClaudeInfo { context_pct: Some(12.0), ..Default::default() };
    let status = ui::status_row_gear(Some(&info), COLS as usize, g, "ctrl+shift+d", false, true, false);
    out.push((
        "claude-gear-update",
        Compose { status: Some(status), gear: Some(gear(true)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let status = ui::status_row_gear(Some(&info), COLS as usize, g, "ctrl+shift+d", false, true, true);
    out.push((
        "sidebar-narrow",
        Compose { status: Some(status), gear: Some(gear(false)), ..compose(&s) }.build(),
        None,
        None,
    ));
    let mut panel = crate::settings::SettingsPanel::new(true);
    panel.set_update(crate::settings::UpdateView {
        current: "0.4.0 (aaaaaaaaaaaa)".into(),
        latest: Some("0.4.1 · 2026-11-20".into()),
        notes: vec!["### Fixed".into(), "- the parser stops at the end".into()],
        rollback: Some("0.3.2-622d629bb224".into()),
        last_check: "2026-11-20 08:00 UTC: 0.4.1 available".into(),
        tabs: 2,
        ..Default::default()
    });
    let mut grid = vec![vec![Cell::default(); COLS as usize]; ROWS as usize];
    let at = panel.draw(&mut grid, g, &mut Defaults(crate::config::Config::default()));
    out.push(("settings-updates", Compose { settings: Some((grid, at)), ..compose(&s) }.build(), None, None));

    let s = decorated(COLS, ROWS);
    out.push(("underlines-links", compose(&s).build(), None, None));
    let link = "https://example.invalid/docs/guide.html";
    out.push((
        "link-hover",
        Compose { link: Some((link, ROWS as usize - 1, None)), ..compose(&s) }.build(),
        None,
        Some(link),
    ));
    let view = diff_view();
    for (name, cols, rows) in [("diff-split", 110u16, 14u16), ("diff-stacked", 80, 14), ("diff-narrow", 44, 12)] {
        let s = screen(cols, rows, &["$ cargo test", "   Compiling haetty v0.1.0"], Some((0, 1)));
        let snap = Compose { cols, rows, diff: Some(&view), ..self::compose(&s, &acc) }.build();
        out.push((name, snap, None, None));
    }
    let sv = syntax_view();
    for (theme_name, name) in SYNTAX_THEMES {
        let t = Theme::builtin(theme_name).expect("built in");
        let s = screen_in(&t, 110, 14, &["$ cargo test"], Some((0, 1)));
        out.push((
            name,
            Compose { cols: 110, rows: 14, diff: Some(&sv), ..self::compose(&s, &t.palette) }.build(),
            None,
            None,
        ));
    }
    let s = screen(COLS, ROWS, &SELECT_LINES, Some((2, 5)));
    let point = |row, col| crate::selection::Point { row, col };
    let snap = selected(compose(&s).build(), (point(0, 7), point(1, 15)), false);
    out.push(("selection", snap, None, None));
    let snap = selected(compose(&s).build(), (point(3, 11), point(4, 25)), true);
    out.push(("selection-rect", snap, None, None));
    let s = screen(110, 14, &["$ cargo test", "   Compiling haetty v0.1.0"], Some((0, 1)));
    let diff = Compose { cols: 110, rows: 14, diff: Some(&view), ..self::compose(&s, &acc) }.build();
    out.push(("selection-diff", selected(diff, (point(3, 60), point(5, 80)), false), None, None));
    for (name, window, pref) in [
        ("diff-dock", 222u16, crate::diffview::DiffLayoutPref::Auto),
        ("diff-dock-stacked", 222, crate::diffview::DiffLayoutPref::Stacked),
        ("diff-dock-narrow", 200, crate::diffview::DiffLayoutPref::Auto),
    ] {
        out.push((name, dock_scene(&t, window, pref), None, None));
    }
    for (theme_name, name) in DOCK_THEMES {
        let th = Theme::builtin(theme_name).expect("built in");
        out.push((name, dock_scene(&th, 222, crate::diffview::DiffLayoutPref::Auto), None, None));
    }
    for (name, snap) in inline_scenes() {
        out.push((name, snap, None, None));
    }
    let mut proposal = crate::diffview::DiffView::proposal(1, "/work/src/main.rs", DIFF_BEFORE, DIFF_AFTER);
    proposal.set_root("/work");
    let s = screen(110, 14, &["Do you want to make this edit to main.rs?", "> 1. Yes"], Some((0, 1)));
    out.push((
        "ide-proposal",
        Compose { cols: 110, rows: 14, diff: Some(&proposal), ..self::compose(&s, &acc) }.build(),
        None,
        None,
    ));
    out.extend(refpanes::scenes().into_iter().map(|(n, s)| (n, s, None, None)));
    out.extend(refstrip::scenes().into_iter().map(|(n, s)| (n, s, None, None)));
    out.extend(refpanel::scenes().into_iter().map(|(n, s)| (n, s, None, None)));
    out.extend(deviceslook::scenes().into_iter().map(|(n, s)| (n, s, None, None)));
    out
}

#[path = "refpanel.rs"]
mod refpanel;
#[path = "refpanes.rs"]
mod refpanes;
#[path = "refstrip.rs"]
mod refstrip;

#[path = "reftabs.rs"]
mod reftabs;

#[path = "deviceslook.rs"]
mod deviceslook;

const SELECT_LINES: [&str; 6] = [
    "$ echo 안녕하세요 hello-world",
    "안녕하세요 hello-world",
    "$ ls -l",
    "drwxr-xr-x 5 kim kim 4096 Nov 21 crates",
    "-rw-r--r-- 1 kim kim  123 Nov 21 README.md",
    "$ ",
];

const DIFF_BEFORE: &str = "fn main() {\n    let n = 3;\n    println!(\"{n}\");\n    run(n);\n}\n\nfn run(n: u32) {\n    for i in 0..n {\n        step(i);\n    }\n}\n";
const DIFF_AFTER: &str = "fn main() {\n    let n = 4;\n    println!(\"n = {n}\");\n    run(n);\n}\n\nfn run(n: u32) {\n    for i in 0..n {\n        step(i);\n        log(i);\n    }\n}\n";

const SYNTAX_BEFORE: &str =
    "/* the steps */\nfn main() {\n    let n: u32 = 3;\n    println!(\"{n} steps\");\n    run(n);\n}\n";
const SYNTAX_AFTER: &str =
    "/* the steps */\nfn main() {\n    let n: u32 = 0x4;\n    println!(\"n = {n}\");\n    run(Steps::new(n));\n}\n";

fn syntax_view() -> crate::diffview::DiffView {
    use haetty_proto::wire::{EditView, Secret, SnapStatus};
    let e = EditView {
        meta: EditMeta {
            path: "/work/src/main.rs".into(),
            agent: "main".into(),
            at_ms: 0,
            added: 3,
            removed: 3,
            diffable: true,
        },
        status: SnapStatus::Copied,
        before: Secret(SYNTAX_BEFORE.into()),
        after: Secret(SYNTAX_AFTER.into()),
    };
    let mut v = crate::diffview::DiffView::new(Some(&e));
    v.set_root("/work");
    v.set_syntax(true);
    v
}

const SYNTAX_THEMES: [(&str, &str); 3] = [
    ("haetty classic", "diff-syntax-haetty-classic"),
    ("IBM 5153 CGA", "diff-syntax-ibm-5153-cga"),
    ("IBM 5153 CGA (Black)", "diff-syntax-ibm-5153-cga-black"),
];

const DOCK_THEMES: [(&str, &str); 3] = [
    ("haetty classic", "diff-dock-haetty-classic"),
    ("IBM 5153 CGA", "diff-dock-ibm-5153-cga"),
    ("IBM 5153 CGA (Black)", "diff-dock-ibm-5153-cga-black"),
];

const DOCK_SIDEBAR: u16 = 42;

fn dock_scene(t: &Theme, window: u16, pref: crate::diffview::DiffLayoutPref) -> Snapshot {
    let rows = 14u16;
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let dock = crate::app::dock_width(window, DOCK_SIDEBAR, 100).unwrap_or(0);
    let program = window - DOCK_SIDEBAR - dock;
    let s = screen_in(
        t,
        program,
        rows,
        &["> Fix the off-by-one in main.rs", "", "● Update src/main.rs", "  ⎿ +3 -2", "", "> "],
        Some((2, 5)),
    );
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
    let panel = crate::sidebar::draw(&m, DOCK_SIDEBAR as usize, rows as usize, g).0;
    let mut v = diff_view();
    v.set_layout(pref, 100);
    Compose { cols: window, rows, panel: Some(panel), diff: Some(&v), dock: dock as usize, ..compose(&s, &t.palette) }
        .build()
}

fn diff_view() -> crate::diffview::DiffView {
    use haetty_proto::wire::{EditView, Secret, SnapStatus};
    let e = EditView {
        meta: EditMeta {
            path: "/work/src/main.rs".into(),
            agent: "main".into(),
            at_ms: 0,
            added: 3,
            removed: 2,
            diffable: true,
        },
        status: SnapStatus::Copied,
        before: Secret(DIFF_BEFORE.into()),
        after: Secret(DIFF_AFTER.into()),
    };
    let mut v = crate::diffview::DiffView::new(Some(&e));
    v.set_root("/work");
    v
}

fn cc_block(rows: u16, top: &[&str], block: &[(char, u32, &str)], below: &[&str], x: usize, w: usize) -> Snapshot {
    cc_block_in(&theme(), rows, top, block, below, x, w)
}

fn cc_block_in(
    t: &Theme,
    rows: u16,
    top: &[&str],
    block: &[(char, u32, &str)],
    below: &[&str],
    x: usize,
    w: usize,
) -> Snapshot {
    let cols = 120u16;
    let mut lines: Vec<&str> = top.to_vec();
    lines.extend(std::iter::repeat_n("", block.len()));
    lines.extend(below);
    let mut snap = screen_in(t, cols, rows, &lines, None);
    let nw = block.iter().map(|b| b.1.to_string().len()).max().unwrap_or(1);
    for (k, (m, n, text)) in block.iter().enumerate() {
        let y = top.len() + k;
        let bg = match m {
            '-' => Rgb { r: 61, g: 1, b: 0 },
            '+' => Rgb { r: 2, g: 40, b: 0 },
            _ => t.background,
        };
        let row = &mut snap.cells[y * cols as usize..(y + 1) * cols as usize];
        if *m != ' ' {
            row[x..x + w].fill(Cell { bg: Some(bg), ..Default::default() });
        }
        let line = format!("{n:>nw$} {m}{text}");
        ui::put(&mut row[x..x + w], 0, &line, t.foreground, bg, false);
        if *m == ' ' {
            for c in &mut row[x..x + w] {
                c.bg = None;
            }
        }
    }
    snap
}

fn inline(snap: Snapshot, old_start: u32, lines: &[&str]) -> Snapshot {
    inline_in(&theme(), snap, old_start, lines)
}

fn inline_in(t: &Theme, mut snap: Snapshot, old_start: u32, lines: &[&str]) -> Snapshot {
    use crate::inline_diff::{find, layout, paint, Hunk, Patch};
    let p = vec![Patch {
        id: "t".into(),
        path: "/work/src/calc.py".into(),
        hunks: vec![Hunk::from_lines(old_start, old_start, lines)],
    }];
    let g = ui::Greys::new(t.foreground, t.background, &t.palette);
    let found = find(&snap, &p);
    assert_eq!(found.len(), 1, "the scene's block matches");
    let d = layout(&snap, &found[0], &p[0]).expect("fits");
    paint(&mut snap, 0, &d, &found[0], &p[0], g);
    snap
}

fn inline_scenes() -> Vec<(&'static str, Snapshot)> {
    let head = ["● Update(src/calc.py)", "  ⎿  Added 2 lines, removed 2 lines"];
    let calc = [
        " SCALE = 10",
        " ",
        " ",
        "-def add(a, b):",
        "-    tmp = a + b",
        "+def add_numbers(a, b):",
        "+    scratch = a + b",
        "     return tmp",
    ];
    let rows: Vec<(char, u32, &str)> = vec![
        (' ', 5, "SCALE = 10"),
        (' ', 6, ""),
        (' ', 7, ""),
        ('-', 8, "def add(a, b):"),
        ('-', 9, "    tmp = a + b"),
        ('+', 8, "def add_numbers(a, b):"),
        ('+', 9, "    scratch = a + b"),
        (' ', 10, "    return tmp"),
    ];
    let normal = inline(cc_block(12, &head, &rows, &["", "● Done."], 6, 108), 5, &calc);
    let long_old =
        "line 3: alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma";
    let long_new =
        "line 3: alpha beta gamma delta epsilon zeta eta theta iota KAPPA lambda mu nu xi omicron pi rho sigma";
    let long_lines = [" line 2: short", &format!("-{long_old}"), &format!("+{long_new}"), " line 4: short"];
    let long_rows = vec![(' ', 2, "line 2: short"), ('-', 3, long_old), ('+', 3, long_new), (' ', 4, "line 4: short")];
    let long = inline(
        cc_block(8, &head, &long_rows, &[], 6, 108),
        2,
        &long_lines.iter().map(|s| s.as_ref()).collect::<Vec<&str>>(),
    );
    let ko_lines = [" # 메모", " ", "-이 저장소는 시험용입니다.", "+이 저장소는 화면 비교 시험용입니다.", " "];
    let ko_rows = vec![
        (' ', 1, "# 메모"),
        (' ', 2, ""),
        ('-', 3, "이 저장소는 시험용입니다."),
        ('+', 3, "이 저장소는 화면 비교 시험용입니다."),
        (' ', 4, ""),
    ];
    let hangul = inline(
        cc_block(9, &["● Update(notes/readme-ko.md)", "  ⎿  Added 1 line, removed 1 line"], &ko_rows, &[], 6, 108),
        1,
        &ko_lines,
    );
    let cut = inline(cc_block(8, &[], &rows[3..], &["", "● Done."], 6, 108), 5, &calc);
    let q_top = [
        "────────────────────────────────────────",
        " Edit file",
        " src/calc.py",
        " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
    ];
    let q_below = [
        " ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌",
        " Do you want to make this edit to calc.py?",
        " ❯ 1. Yes",
        "   2. Yes, and switch to accept edits for this session (shift+tab)",
        "   3. No",
    ];
    let question = inline(cc_block(17, &q_top, &rows, &q_below, 0, 120), 5, &calc);
    vec![
        ("inline-diff", normal),
        ("inline-diff-long", long),
        ("inline-diff-hangul", hangul),
        ("inline-diff-cut", cut),
        ("inline-diff-question", question),
    ]
}

fn selected(mut snap: Snapshot, b: (crate::selection::Point, crate::selection::Point), rect: bool) -> Snapshot {
    let cols = snap.cols;
    for (i, c) in snap.cells.iter_mut().enumerate() {
        let at = crate::selection::Point { row: (i / cols as usize) as u64, col: (i % cols as usize) as u16 };
        if crate::selection::contains(b, rect, at) {
            c.flags.0 |= CellFlags::SELECTED;
        }
    }
    snap
}

fn tinted(c: &Cell) -> bool {
    [c.fg, c.bg].into_iter().flatten().any(|x| !is_grey(x))
}

fn is_grey(c: Rgb) -> bool {
    c.r.abs_diff(c.g).max(c.g.abs_diff(c.b)).max(c.r.abs_diff(c.b)) <= 12
}

#[test]
fn idle_screen_is_grey_and_diff_colours_show_only_while_the_overlay_is_open() {
    let t = theme();
    let acc = t.palette;
    let s = screen(110, 14, &["cargo test", "   Compiling haetty v0.1.0"], Some((0, 1)));
    let idle = Compose { cols: 110, rows: 14, ..compose(&s, &acc) }.build();
    assert!(!idle.cells.iter().any(tinted), "an idle screen has no diff colour");
    for c in idle.cells.iter().filter(|c| c.flags.has(CellFlags::HAETTY_UI)) {
        assert!([c.fg, c.bg].into_iter().flatten().all(is_grey), "haetty's own idle cells are grey");
    }
    let view = diff_view();
    for (cols, rows) in [(110u16, 14u16), (80, 14), (44, 12)] {
        let s = screen(cols, rows, &["cargo test"], Some((0, 0)));
        let open = Compose { cols, rows, diff: Some(&view), ..compose(&s, &acc) }.build();
        assert!(open.cells.iter().any(tinted), "{cols} cols: the overlay shows the added and removed tints");
        let closed = Compose { cols, rows, ..compose(&s, &acc) }.build();
        assert!(!closed.cells.iter().any(tinted), "{cols} cols: closed again, no diff colour");
    }
}

fn padding() -> PaddingStyle {
    PaddingStyle { min: (10, 6), balance: false, ..Default::default() }
}

fn render(painter: &mut Painter, snap: &Snapshot, preedit: Option<&Preedit>, hover_link: Option<&str>) -> Canvas {
    render_pictures(painter, snap, preedit, hover_link, &[])
}

fn render_pictures(
    painter: &mut Painter,
    snap: &Snapshot,
    preedit: Option<&Preedit>,
    hover_link: Option<&str>,
    pictures: &[(crate::panes::Rect, &haetty_desktop::canvas::Canvas)],
) -> Canvas {
    let pad = padding();
    let layout = Layout { cell: painter.cell_metrics(), padding: pad.min, balance: pad.balance };
    let (w, h) = layout.window_size(snap.cols, snap.rows);
    let mut cv = Canvas::new(w, h);
    let (ox, oy) = layout.origin(w, h, snap.cols, snap.rows);
    let origin = (ox as i32, oy as i32);
    cv.fill(cv.bounds(), snap.default_bg);
    let dirty = vec![true; snap.rows as usize];
    let scene = Scene { snap, dirty: &dirty, full: true, focused: true, preedit, hover_link, images: &[] };
    for y in 0..snap.rows {
        painter.paint_row(&mut cv, origin, &scene, y, pad);
    }
    painter.paint_vertical_padding(&mut cv, origin, &scene, true, pad);
    painter.paint_vertical_padding(&mut cv, origin, &scene, false, pad);
    if !pictures.is_empty() {
        let cell = painter.cell_metrics();
        let images: Vec<crate::render::image::Image> = pictures
            .iter()
            .map(|(r, picture)| {
                let (x, y) = layout.cell_origin((ox, oy), r.x, r.y);
                crate::render::image::Image {
                    rect: crate::render::canvas::Rect::new(
                        x as i32,
                        y as i32,
                        (r.cols as u32 * cell.width) as i32,
                        (r.rows as u32 * cell.height) as i32,
                    ),
                    picture,
                    dirty: &[],
                    full: true,
                }
            })
            .collect();
        crate::render::image::ImageState::default().draw(&mut cv, &images, snap.default_bg, &[], true);
    }
    cv
}

fn agent_message_scenes(
    keys: &crate::keymap::Keymap,
) -> Vec<(&'static str, Snapshot, Option<Preedit>, Option<&'static str>)> {
    use haetty_proto::wire::{MessageMarks, ProgramKind, ProgramState};
    let t = theme();
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let waits = ProgramState::Waiting;
    let tabs = [shell_tab(), TabView { mail: true, ..program_tab(ProgramKind::Agy, waits) }];
    let marks = MessageMarks { queued: 1, receive: true, asking: false, last_from: "t3".into() };
    let line = crate::sidebar::inbox(&marks);
    let lead = ("agy · waits · 5s", waits.attention());
    let (cols, side, area) = (90u16, 34usize, ROWS as usize - 1);
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 1, cols as usize), cols as usize, g);
    let panel = program_panel(g, side, area, lead, line.as_deref());
    let s = screen(cols - side as u16, area as u16, &["> ", ""], Some((2, 0)));
    let waiting = Compose { cols, tab_bar: Some(bar), panel: Some(panel), ..compose(&s, &t.palette) }.build();
    let frame = ui::Palette::take_message(ui::Waiting {
        session: "s2".into(),
        id: 7,
        program: "agy".into(),
        asks: false,
        head: "from t3, not verified · 512 B · mode not known".into(),
        lines: vec!["Please look at src/parser.rs again:".into(), "the loop bound is off by one.".into()],
    });
    let s = screen(cols, ROWS, &["> ", ""], Some((2, 0)));
    let take = Compose { cols, palette: Some((&frame, keys)), ..compose(&s, &t.palette) }.build();
    vec![("agent-message-waiting", waiting, None, None), ("palette-take-message", take, None, None)]
}

fn os() -> &'static str {
    std::env::consts::OS
}

fn reference_root() -> PathBuf {
    match haetty_proto::product::env_os("REFERENCE_DIR").filter(|v| !v.is_empty()) {
        Some(d) => d.into(),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("reference"),
    }
}

fn output_dir() -> PathBuf {
    haetty_testkit::run_dir(&format!("reftest-{}", os()))
}

fn write(path: &Path, data: &[u8]) {
    if let Err(e) = std::fs::write(path, data) {
        panic!("write {}: {e}", path.display());
    }
}

#[test]
fn reference_frames() {
    let update = haetty_proto::product::env_os("UPDATE_REFERENCE").is_some_and(|v| v == "1");
    let root = reference_root();
    let dir = root.join(os());
    let out = output_dir();
    println!("reftest: output in {}", out.display());
    let fonts = match Fonts::load(None) {
        Ok(f) => f,
        Err(e) => {
            println!("reftest: skipped, no fonts: {e}");
            return;
        }
    };
    let fingerprint = fonts.fingerprint();
    println!("reftest: fonts {fingerprint}");
    let fonts_file = dir.join("fonts.txt");
    if !update {
        let Ok(want) = std::fs::read_to_string(&fonts_file) else {
            println!("reftest: skipped, no references for {} in {}", os(), dir.display());
            return;
        };
        if want.trim() != fingerprint.trim() {
            println!("reftest: skipped, the references were made with other fonts:\n  {}", want.trim());
            return;
        }
    }
    if update {
        let parent = root.parent().expect("reference dir has a parent");
        assert!(parent.is_dir(), "{} does not exist; set HAETTY_REFERENCE_DIR", parent.display());
        std::fs::create_dir_all(&dir).expect("create reference dir");
        write(&fonts_file, format!("{fingerprint}\n").as_bytes());
    }
    if let Err(e) = std::fs::create_dir_all(&out) {
        println!("reftest: cannot create {}: {e}", out.display());
    }

    let mut painter = Painter::new(fonts, PX);
    painter.set_look(Look::of(&theme()));
    let mut frames = vec![];
    for (name, snap, preedit, hover) in scenes() {
        frames.push((name.to_string(), render(&mut painter, &snap, preedit.as_ref(), hover)));
    }
    let desk = desktop_frames(&mut painter, DESK_COLS, DESK_ROWS);
    frames.extend(desk.into_iter().map(|(n, cv)| (format!("desk-{n}"), cv)));
    painter.set_look(Look::of(&theme()));
    let mut failures = vec![];
    for (name, cv) in frames {
        let (w, h) = (cv.width, cv.height);
        let actual_png = out.join(format!("{name}-actual.png"));
        let _ = std::fs::write(&actual_png, png_wh(w, h, &rgba(&cv.pixels)));
        let file = dir.join(format!("{name}.ccrf"));
        if update {
            let data = encode(w, h, &cv.pixels);
            write(&file, &data);
            println!("reftest {name}: wrote {} ({w}x{h}, {} bytes)", file.display(), data.len());
            continue;
        }
        let (ew, eh, expected) = match std::fs::read(&file).map_err(|e| e.to_string()).and_then(|d| decode(&d)) {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{name}: cannot read {}: {e}", file.display()));
                continue;
            }
        };
        if (ew, eh) != (w, h) {
            failures.push(format!("{name}: size {w}x{h}, reference {ew}x{eh} (see {})", actual_png.display()));
            continue;
        }
        let d = compare(w, &expected, &cv.pixels);
        if d.count == 0 {
            println!("reftest {name}: identical ({w}x{h})");
            continue;
        }
        let diff_png = out.join(format!("{name}-diff.png"));
        let _ = std::fs::write(&diff_png, png_wh(w, h, &rgba(&diff_image(&cv.pixels, &d.mask))));
        let msg = format!("{name}: {}; see {} and {}", d.describe(), actual_png.display(), diff_png.display());
        if d.fails() {
            failures.push(msg);
        } else {
            println!("reftest {msg} (within tolerance)");
        }
    }
    assert!(failures.is_empty(), "reference frames differ:\n{}", failures.join("\n"));
}

fn grid(snap: &Snapshot, preedit: Option<&Preedit>, hover: Option<&str>) -> String {
    let mut s = format!("{} {}\n", snap.cols, snap.rows);
    for y in 0..snap.rows {
        s.push_str(&snap.row_text(y));
        s.push('\n');
    }
    s.push_str(&format!("{snap:#?}\n{preedit:?}\n{hover:?}\n"));
    s
}

fn fixed_inputs() -> String {
    let t = theme();
    let (look, pad) = (Look::of(&t), padding());
    format!("{t:#?}\n{look:?}\n{pad:?}\nfocused true\npx {PX}\nnow_ms {NOW_MS}\npanel_cols {PANEL_COLS}\n")
}

#[test]
#[ignore]
fn dump_scene_grids() {
    let dir = match haetty_proto::product::env_os("GRID_DIR").filter(|v| !v.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => haetty_testkit::run_dir("reftest-grids"),
    };
    std::fs::create_dir_all(&dir).expect("create grid dir");
    write(&dir.join("inputs.txt"), fixed_inputs().as_bytes());
    let mut n = 0;
    for (name, snap, preedit, hover) in scenes() {
        write(&dir.join(format!("{name}.grid")), grid(&snap, preedit.as_ref(), hover).as_bytes());
        n += 1;
    }
    println!("reftest: {n} grids in {}", dir.display());
}

#[test]
fn format_round_trip() {
    let a = pack(Rgb { r: 1, g: 2, b: 3 });
    let b = pack(Rgb { r: 250, g: 0, b: 128 });
    let mut px = vec![a; 70_000];
    px.extend([b, a, b, b, b]);
    px.extend(vec![b; 95]);
    let (w, h) = (701, 100);
    assert_eq!(px.len(), (w * h) as usize);
    let data = encode(w, h, &px);
    assert!(data.starts_with(b"CCRF1 701 100\n"));
    assert_eq!(decode(&data), Ok((w, h, px)));
    assert!(decode(b"CCRF2 1 1\n\x01\x00\x00\x00\x00").is_err());
    assert!(decode(b"CCRF1 2 1\n\x01\x00\x00\x00\x00").is_err(), "too few pixels");
    assert!(decode(b"CCRF1 1 1\n\x02\x00\x00\x00\x00").is_err(), "too many pixels");
}

#[test]
fn moved_glyph_fails_and_noise_passes() {
    let (w, h) = (600, 220);
    let frame = |dx: i32| {
        let mut cv = Canvas::new(w, h);
        cv.fill(cv.bounds(), BG);
        cv.fill(crate::render::canvas::Rect::new(100 + dx, 50, 9, 18), FG);
        cv.pixels
    };
    let base = frame(0);
    let same = compare(w, &base, &base);
    assert_eq!((same.count, same.bbox), (0, None));
    assert!(!same.fails());
    let moved = compare(w, &base, &frame(1));
    assert_eq!(moved.count, 36);
    assert_eq!(moved.bbox, Some((100, 50, 109, 67)));
    assert_eq!(moved.max_delta, 190);
    assert!(moved.fails());
    let mut noisy = base.clone();
    for p in &mut noisy[..20] {
        *p = pack(Rgb { r: 40, g: 30, b: 30 });
    }
    let n = compare(w, &base, &noisy);
    assert_eq!((n.count, n.max_delta), (20, 10));
    assert!(!n.fails());
    for p in &mut noisy[..200] {
        *p = pack(Rgb { r: 40, g: 30, b: 30 });
    }
    assert!(compare(w, &base, &noisy).fails());
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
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

fn png_wh(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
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

#[test]
#[ignore]
fn update_mark_dumps() {
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    let t = theme();
    painter.set_look(Look::of(&t));
    let acc = t.palette;
    let g = Greys::new(t.foreground, t.background, &acc);
    let s = screen(COLS, ROWS - 1, &["$ cargo build", "   Compiling haetty v0.4.0", "$ "], Some((2, 2)));
    let tabs = [
        TabView {
            name: "build",
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
        TabView {
            name: "logs",
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        },
    ];
    let keys = crate::keymap::Keymap::default();
    let pal = ui::Palette { query: "upd".into(), ..Default::default() };
    let a = Compose {
        tab_bar: Some(ui::tab_bar(&ui::Bar::auto(&tabs, 0, COLS as usize), COLS as usize, g)),
        palette: Some((&pal, &keys)),
        ..compose(&s, &acc)
    }
    .build();
    let mut bar = ui::tab_bar(&ui::Bar::auto(&tabs, 0, COLS as usize), COLS as usize, g);
    if let Some(c) = bar.last_mut() {
        *c = Cell { text: "\u{2191}".into(), ..ui::blank(g.dim, t.background) };
    }
    let b = Compose { tab_bar: Some(bar), ..compose(&s, &acc) }.build();
    for (name, snap) in [("pu-update-mark-a-palette", a), ("pu-update-mark-b-tabbar-arrow", b)] {
        let cv = render(&mut painter, &snap, None, None);
        std::fs::write(dir.join(format!("{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
    }
}

#[test]
#[ignore]
fn update_inline_dumps() {
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    let write = |painter: &mut Painter, name: &str, snap: &Snapshot| {
        let cv = render(painter, snap, None, None);
        std::fs::write(dir.join(format!("{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
    };
    let t = theme();
    painter.set_look(Look::of(&t));
    for (name, snap) in inline_scenes() {
        let rest = name.trim_start_matches("inline-diff").trim_start_matches('-');
        write(&mut painter, &format!("pd-{}", if rest.is_empty() { "plain" } else { rest }), &snap);
    }
    let head = ["● Update(src/calc.py)", "  ⎿  Added 2 lines, removed 2 lines"];
    let rows: Vec<(char, u32, &str)> = vec![
        (' ', 5, "SCALE = 10"),
        (' ', 6, ""),
        (' ', 7, ""),
        ('-', 8, "def add(a, b):"),
        ('-', 9, "    tmp = a + b"),
        ('+', 8, "def add_numbers(a, b):"),
        ('+', 9, "    scratch = a + b"),
        (' ', 10, "    return tmp"),
    ];
    let calc = [
        " SCALE = 10",
        " ",
        " ",
        "-def add(a, b):",
        "-    tmp = a + b",
        "+def add_numbers(a, b):",
        "+    scratch = a + b",
        "     return tmp",
    ];
    for (name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(name).expect("built in");
        painter.set_look(Look::of(&t));
        let before = cc_block_in(&t, 12, &head, &rows, &["", "● Done."], 6, 108);
        write(&mut painter, &format!("pd-before-{slug}"), &before);
        write(&mut painter, &format!("pd-split-{slug}"), &inline_in(&t, before, 5, &calc));
    }
}

#[test]
#[ignore]
fn update_selection_dumps() {
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    let point = |row, col| crate::selection::Point { row, col };
    for (name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(name).expect("built in");
        painter.set_look(Look::of(&t));
        let s = screen_in(&t, COLS, ROWS, &SELECT_LINES, Some((2, 5)));
        let stream = selected(compose(&s, &t.palette).build(), (point(0, 7), point(1, 15)), false);
        let rect = selected(compose(&s, &t.palette).build(), (point(3, 11), point(4, 25)), true);
        for (kind, snap) in [("stream", stream), ("rect", rect)] {
            let cv = render(&mut painter, &snap, None, None);
            let png = png_wh(cv.width, cv.height, &rgba(&cv.pixels));
            std::fs::write(dir.join(format!("px-{kind}-{slug}.png")), png).unwrap();
        }
    }
    let t = theme();
    painter.set_look(Look::of(&t));
    let view = diff_view();
    let s = screen(110, 14, &["$ cargo test"], Some((0, 1)));
    let diff = Compose { cols: 110, rows: 14, diff: Some(&view), ..compose(&s, &t.palette) }.build();
    let cv = render(&mut painter, &selected(diff, (point(3, 60), point(5, 80)), false), None, None);
    std::fs::write(dir.join("px-diff.png"), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
    let sv = syntax_view();
    for (theme_name, name) in SYNTAX_THEMES {
        let t = Theme::builtin(theme_name).expect("built in");
        painter.set_look(Look::of(&t));
        let s = screen_in(&t, 110, 14, &["$ cargo test"], Some((0, 1)));
        let snap = Compose { cols: 110, rows: 14, diff: Some(&sv), ..compose(&s, &t.palette) }.build();
        let cv = render(&mut painter, &snap, None, None);
        std::fs::write(dir.join(format!("px-{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
    }
    for (theme_name, name) in DOCK_THEMES {
        let t = Theme::builtin(theme_name).expect("built in");
        painter.set_look(Look::of(&t));
        let snap = dock_scene(&t, 222, crate::diffview::DiffLayoutPref::Auto);
        let cv = render(&mut painter, &snap, None, None);
        std::fs::write(dir.join(format!("px-{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
    }
}

#[test]
#[ignore]
fn update_sessions_dumps() {
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    for (theme_name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        for (size, cols) in [("wide", 110u16), ("narrow", 64u16)] {
            let rows_n = 16u16;
            let s = screen_in(&t, cols, rows_n, &["> ", ""], Some((2, 0)));
            let mut view = sessions_sample();
            let mut shots = vec![(format!("p4-sessions-{size}-{slug}"), view.draw(cols as usize, rows_n as usize, g))];
            if size == "wide" && slug == "haetty-classic" {
                view.key("/", false, Some("/"), 10);
                for ch in ["s", "i", "t", "e"] {
                    view.key(ch, false, Some(ch), 10);
                }
                shots.push(("p4-sessions-filter".into(), view.draw(cols as usize, rows_n as usize, g)));
            }
            if slug == "haetty-classic" {
                let hosts = sessions_hosts_sample();
                shots.push((format!("r4-sessions-hosts-{size}"), hosts.draw(cols as usize, rows_n as usize, g)));
            }
            for (name, rows) in shots {
                let c = Compose { cols, rows: rows_n, settings: Some((rows, None)), ..compose(&s, &t.palette) };
                let cv = render(&mut painter, &c.build(), None, None);
                std::fs::write(dir.join(format!("{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels)))
                    .unwrap();
            }
        }
    }
}

#[test]
#[ignore]
fn update_connections_dumps() {
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    for (theme_name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        for (size, cols) in [("wide", 110u16), ("narrow", 64u16)] {
            let rows_n = 20u16;
            let s = screen_in(&t, cols, rows_n, &["> ", ""], Some((2, 0)));
            let mut view = connections_sample();
            let mut shots =
                vec![(format!("p5-connections-{size}-{slug}"), view.draw(cols as usize, rows_n as usize, g))];
            if size == "wide" && slug == "haetty-classic" {
                view.key("x", Some("x"), 14);
                shots.push(("p5-connections-remove".into(), view.draw(cols as usize, rows_n as usize, g)));
            }
            for (name, rows) in shots {
                let c = Compose { cols, rows: rows_n, settings: Some((rows, None)), ..compose(&s, &t.palette) };
                let cv = render(&mut painter, &c.build(), None, None);
                std::fs::write(dir.join(format!("{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels)))
                    .unwrap();
            }
        }
        let tools = tools_sample();
        let info =
            ClaudeInfo { turns: 2, name: "Wire the server".into(), updated_ms: NOW_MS - 2_000, ..Default::default() };
        let m = crate::sidebar::Model {
            claude: Some(&info),
            folder: "~/projects/haetty".into(),
            root: "/home/u/projects/haetty".into(),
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
            tools: Some(&tools),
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
        let (cols, rows_n) = (90u16, 20u16);
        let panel = crate::sidebar::draw(&m, 32, rows_n as usize, g).0;
        let s = screen_in(&t, cols - 32, rows_n, &["> ", ""], Some((2, 0)));
        let c = Compose { cols, rows: rows_n, panel: Some(panel), ..compose(&s, &t.palette) };
        let cv = render(&mut painter, &c.build(), None, None);
        std::fs::write(
            dir.join(format!("p5-tools-sidebar-{slug}.png")),
            png_wh(cv.width, cv.height, &rgba(&cv.pixels)),
        )
        .unwrap();
    }
}

#[test]
#[ignore]
fn update_tailnet_dumps() {
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    for (theme_name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        let rows_n = 16u16;
        let mut shoot = |name: String, cols: u16, c: Compose| {
            let cv = render(&mut painter, &Compose { cols, rows: rows_n, ..c }.build(), None, None);
            std::fs::write(dir.join(name), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
        };
        for (size, cols) in [("wide", 110u16), ("narrow", 64u16)] {
            let s = screen_in(&t, cols, rows_n, &["$ ", ""], Some((2, 0)));
            let mut view = hosts_sample();
            let draw = |v: &crate::hostview::HostView| Some((v.draw(cols as usize, rows_n as usize, g), None));
            shoot(
                format!("t1-hosts-{size}-{slug}.png"),
                cols,
                Compose { settings: draw(&view), ..compose(&s, &t.palette) },
            );
            if size == "narrow" {
                continue;
            }
            view.key("u", Some("u"), 10);
            shoot(
                format!("t1-hosts-armed-{size}-{slug}.png"),
                cols,
                Compose { settings: draw(&view), ..compose(&s, &t.palette) },
            );
            view.key("escape", None, 10);
            view.key("x", Some("x"), 10);
            view.key("down", None, 10);
            shoot(
                format!("t1-exit-node-{size}-{slug}.png"),
                cols,
                Compose { settings: draw(&view), ..compose(&s, &t.palette) },
            );
        }
        let cols = 90u16;
        let (bar, panel, s) = ssh_status_parts(&t, g, cols, rows_n);
        shoot(
            format!("t1-ssh-tab-status-{slug}.png"),
            cols,
            Compose { tab_bar: Some(bar), panel: Some(panel), ..compose(&s, &t.palette) },
        );
    }
}

fn shell_tab() -> TabView<'static> {
    TabView {
        name: "~/src/shell",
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

fn program_tab(program: haetty_proto::wire::ProgramKind, state: haetty_proto::wire::ProgramState) -> TabView<'static> {
    TabView { name: "~/src/app", attention: state.attention(), program: Some(program.short()), ..shell_tab() }
}

fn program_panel(
    g: Greys,
    cols: usize,
    area: usize,
    lead: (&str, Attention),
    messages: Option<&str>,
) -> Vec<Vec<Cell>> {
    let m = crate::sidebar::Model {
        claude: None,
        folder: "~/src/app".into(),
        root: "/home/u/src/app".into(),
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
        program: Some(crate::sidebar::ProgramLead {
            header: lead.0,
            attention: lead.1,
            fields: crate::sidebar::ProgramFields::default(),
            messages,
        }),
        processes: None,
    };
    crate::sidebar::draw(&m, cols, area, g).0
}

fn programs_parts(
    t: &Theme,
    g: Greys,
    cols: u16,
    rows: u16,
    tabs: &[TabView],
    lead: (&str, Attention),
) -> (Vec<Cell>, Vec<Vec<Cell>>, Snapshot) {
    let bar = ui::tab_bar(&ui::Bar::auto(tabs, 0, cols as usize), cols as usize, g);
    let area = rows as usize - 1;
    let panel = program_panel(g, PANEL_COLS, area, lead, None);
    let lines = ["$ codex", "", "> add a --json flag to the report command", "", "* Editing src/report.rs"];
    let s = screen_in(t, cols - PANEL_COLS as u16, area as u16, &lines, None);
    (bar, panel, s)
}

#[test]
#[ignore]
fn update_programs_dumps() {
    use haetty_proto::wire::{ProgramKind, ProgramState};
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    let states =
        [ProgramState::Working, ProgramState::Waiting, ProgramState::Asking, ProgramState::Done, ProgramState::Error];
    for (theme_name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        let (cols, rows_n) = (100u16, 16u16);
        let mut shoot = |name: String, c: Compose| {
            let cv = render(&mut painter, &Compose { cols, rows: rows_n, ..c }.build(), None, None);
            std::fs::write(dir.join(name), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
        };
        for state in states {
            let tabs = [
                shell_tab(),
                program_tab(ProgramKind::Agy, state),
                program_tab(ProgramKind::OpenCode, state),
                program_tab(ProgramKind::Codex, state),
            ];
            let lead = format!("{} · {} · 2m 10s", ProgramKind::Codex.name(), state.word());
            let (bar, panel, s) = programs_parts(&t, g, cols, rows_n, &tabs, (lead.as_str(), state.attention()));
            shoot(
                format!("programs-{}-{slug}.png", state.word()),
                Compose { tab_bar: Some(bar), panel: Some(panel), ..compose(&s, &t.palette) },
            );
        }
        let mixed = [
            shell_tab(),
            program_tab(ProgramKind::Agy, ProgramState::Working),
            program_tab(ProgramKind::OpenCode, ProgramState::Waiting),
            program_tab(ProgramKind::Codex, ProgramState::Asking),
            program_tab(ProgramKind::Agy, ProgramState::Done),
            program_tab(ProgramKind::OpenCode, ProgramState::Error),
        ];
        let lead = "opencode · asks · osc".to_string();
        let (bar, panel, s) = programs_parts(&t, g, cols, rows_n, &mixed, (lead.as_str(), Attention::Ask));
        shoot(
            format!("programs-all-{slug}.png"),
            Compose { tab_bar: Some(bar), panel: Some(panel), ..compose(&s, &t.palette) },
        );
    }
}

const LOOK_PANEL_COLS: usize = 32;

const MARK_NAMES: [&str; 7] = ["app", "api", "docs", "web", "cli", "lab", "~"];

fn kind_colour(id: Option<crate::programcolour::ProgramId>, variant_b: bool, bg: Rgb) -> Option<Rgb> {
    let id = id?;
    if variant_b {
        let (_, dark, light) = crate::programcolour::OPENCODE_CANDIDATES[1];
        return Some(if crate::programcolour::light(bg) { light } else { dark });
    }
    Some(crate::programcolour::colour(id, bg))
}

fn marks_tabs(bg: Rgb, grok: Option<Rgb>) -> Vec<TabView<'static>> {
    use crate::programcolour::ProgramId;
    use haetty_proto::wire::ProgramKind;
    let specs: [(Option<ProgramId>, bool, Option<&'static str>, Attention); 7] = [
        (Some(ProgramId::Claude), false, None, Attention::Wait),
        (Some(ProgramId::Agy), false, Some(ProgramKind::Agy.short()), Attention::Ask),
        (Some(ProgramId::Codex), false, Some(ProgramKind::Codex.short()), Attention::None),
        (Some(ProgramId::OpenCode), false, Some(ProgramKind::OpenCode.short()), Attention::Wait),
        (Some(ProgramId::OpenCode), true, Some(ProgramKind::OpenCode.short()), Attention::None),
        (Some(ProgramId::Grok), false, None, Attention::None),
        (None, false, None, Attention::None),
    ];
    specs
        .into_iter()
        .zip(MARK_NAMES)
        .map(|((id, b, program, attention), name)| {
            let colour = match id {
                Some(ProgramId::Grok) => grok.or_else(|| kind_colour(id, b, bg)),
                _ => kind_colour(id, b, bg),
            };
            TabView { name, attention, program, program_colour: colour, ..shell_tab() }
        })
        .collect()
}

fn shoot_canvas(painter: &mut Painter, c: Compose) -> Canvas {
    render(painter, &c.build(), None, None)
}

fn join_canvases(parts: &[Canvas], across: bool) -> (u32, u32, Vec<u32>) {
    let gap = 10u32;
    let fill = parts.first().and_then(|c| c.pixels.first().copied()).unwrap_or(0);
    let n = parts.len() as u32;
    if across {
        let h = parts.iter().map(|c| c.height).max().unwrap_or(0);
        let w = parts.iter().map(|c| c.width).sum::<u32>() + gap * n.saturating_sub(1);
        let mut out = vec![fill; (w * h) as usize];
        let mut x0 = 0;
        for c in parts {
            for y in 0..c.height {
                let from = (y * c.width) as usize;
                let to = (y * w + x0) as usize;
                out[to..to + c.width as usize].copy_from_slice(&c.pixels[from..from + c.width as usize]);
            }
            x0 += c.width + gap;
        }
        (w, h, out)
    } else {
        let w = parts.iter().map(|c| c.width).max().unwrap_or(0);
        let h = parts.iter().map(|c| c.height).sum::<u32>() + gap * n.saturating_sub(1);
        let mut out = vec![fill; (w * h) as usize];
        let mut y0 = 0;
        for c in parts {
            for y in 0..c.height {
                let from = (y * c.width) as usize;
                let to = ((y0 + y) * w) as usize;
                out[to..to + c.width as usize].copy_from_slice(&c.pixels[from..from + c.width as usize]);
            }
            y0 += c.height + gap;
        }
        (w, h, out)
    }
}

fn write_joined(dir: &Path, name: &str, parts: &[Canvas], across: bool) {
    let (w, h, pixels) = join_canvases(parts, across);
    std::fs::write(dir.join(name), png_wh(w, h, &rgba(&pixels))).unwrap();
}

fn marks_canvas(
    painter: &mut Painter,
    t: &Theme,
    style: crate::config::ProgramColour,
    cols: u16,
    grok: Option<Rgb>,
    note: &str,
) -> Canvas {
    let g = Greys::new(t.foreground, t.background, &t.palette).with_colour_mark(style);
    let tabs = marks_tabs(t.background, grok);
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 2, cols as usize), cols as usize, g);
    let lines = [note, "tab 3 active; marks on 1, 2, 4"];
    let s = screen_in(t, cols, 3, &lines, None);
    shoot_canvas(painter, Compose { cols, rows: 4, tab_bar: Some(bar), ..compose(&s, &t.palette) })
}

fn light_theme() -> Theme {
    Theme::parse("background = #fafafa\nforeground = #202020\npalette = 3=#a16207\npalette = 9=#b91c1c\n").0
}

fn mark_themes() -> Vec<(String, Theme)> {
    let mut out: Vec<(String, Theme)> = [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ]
    .into_iter()
    .map(|(n, slug)| (slug.to_string(), Theme::builtin(n).expect("built in")))
    .collect();
    out.push(("light-fafafa".to_string(), light_theme()));
    out
}

struct ProgramCase<'a> {
    lead: &'a str,
    fields: crate::sidebar::ProgramFields<'a>,
    shown_git: bool,
    folded: bool,
    label: &'a str,
}

fn program_case_canvas(
    painter: &mut Painter,
    t: &Theme,
    kind: haetty_proto::wire::ProgramKind,
    case: &ProgramCase,
) -> Canvas {
    use crate::programcolour::ProgramId;
    let (cols, rows_n) = (76u16, 22u16);
    let g = Greys::new(t.foreground, t.background, &t.palette).with_colour_mark(crate::config::ProgramColour::Dot);
    let colour = kind_colour(Some(ProgramId::of_kind(kind)), false, t.background);
    let mut shell = shell_tab();
    shell.name = "~";
    let tabs = [
        shell,
        TabView {
            name: "app",
            program: Some(kind.short()),
            program_colour: colour,
            attention: Attention::None,
            ..shell_tab()
        },
    ];
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 1, cols as usize), cols as usize, g);
    let summary = haetty_proto::query::GitSummary {
        top: "/home/u/src/app".into(),
        files: vec![("src/report.rs".into(), 12, 3), ("README.md".into(), 4, 0)],
        untracked: 1,
    };
    let m = crate::sidebar::Model {
        claude: None,
        folder: "~/src/app".into(),
        root: "/home/u/src/app".into(),
        branch: case.shown_git.then(|| "main".to_string()),
        git: case.shown_git.then_some(&summary),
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
        program: Some(crate::sidebar::ProgramLead {
            header: case.lead,
            attention: Attention::None,
            fields: case.fields,
            messages: None,
        }),
        processes: None,
    };
    let area = rows_n as usize - 1;
    let name = format!("$ {}", kind.name());
    let lines =
        [name.as_str(), "", "> add a --json flag to the report command", "", "* Editing src/report.rs", "", case.label];
    if case.folded {
        let s = screen_in(t, cols, area as u16, &lines, None);
        return shoot_canvas(painter, Compose { cols, rows: rows_n, tab_bar: Some(bar), ..compose(&s, &t.palette) });
    }
    let panel = crate::sidebar::draw(&m, LOOK_PANEL_COLS, area, g).0;
    let s = screen_in(t, cols - LOOK_PANEL_COLS as u16, area as u16, &lines, None);
    shoot_canvas(
        painter,
        Compose { cols, rows: rows_n, tab_bar: Some(bar), panel: Some(panel), ..compose(&s, &t.palette) },
    )
}

fn window_canvas(painter: &mut Painter, t: &Theme, style: crate::config::ProgramColour, cols: u16) -> Canvas {
    use crate::programcolour::ProgramId;
    use haetty_proto::wire::ProgramKind;
    let rows_n = 14u16;
    let g = Greys::new(t.foreground, t.background, &t.palette).with_colour_mark(style);
    let bg = t.background;
    let tab = |name, program, id: Option<ProgramId>| TabView {
        name,
        program,
        program_colour: kind_colour(id, false, bg),
        attention: Attention::None,
        ..shell_tab()
    };
    let tabs = [
        tab("app", None, Some(ProgramId::Claude)),
        tab("api", Some(ProgramKind::Agy.short()), Some(ProgramId::Agy)),
        tab("docs", Some(ProgramKind::Codex.short()), Some(ProgramId::Codex)),
        tab("~", None, None),
    ];
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 2, cols as usize), cols as usize, g);
    let commands = vec!["cargo test -p report".to_string(), "git status".to_string()];
    let files = vec!["/home/u/src/app/src/report.rs".to_string()];
    let summary = haetty_proto::query::GitSummary {
        top: "/home/u/src/app".into(),
        files: vec![("src/report.rs".into(), 12, 3)],
        untracked: 0,
    };
    let m = crate::sidebar::Model {
        claude: None,
        folder: "~/src/app".into(),
        root: "/home/u/src/app".into(),
        branch: Some("main".into()),
        git: Some(&summary),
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
        program: Some(crate::sidebar::ProgramLead {
            header: "codex · working · 2m 10s",
            attention: Attention::None,
            fields: crate::sidebar::ProgramFields {
                model: Some("gpt-5-codex"),
                mode: Some("acceptEdits"),
                commands: &commands,
                files: &files,
            },
            messages: None,
        }),
        processes: None,
    };
    let area = rows_n as usize - 1;
    let panel = crate::sidebar::draw(&m, LOOK_PANEL_COLS, area, g).0;
    let lines = ["$ codex", "", "> add a --json flag to the report command", "", "* Editing src/report.rs"];
    let s = screen_in(t, cols - LOOK_PANEL_COLS as u16, area as u16, &lines, None);
    shoot_canvas(
        painter,
        Compose { cols, rows: rows_n, tab_bar: Some(bar), panel: Some(panel), ..compose(&s, &t.palette) },
    )
}

#[test]
#[ignore]
fn update_program_marks_dumps() {
    use crate::config::ProgramColour;
    use haetty_proto::wire::ProgramKind;
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    let white = Rgb { r: 255, g: 255, b: 255 };
    let styles = [("dot", ProgramColour::Dot), ("line", ProgramColour::Line)];
    for (slug, t) in mark_themes() {
        painter.set_look(Look::of(&t));
        let is_light = slug.starts_with("light");
        for (variant, style) in styles {
            for cols in [100u16, 40] {
                let note = format!("{variant} {cols} {slug}");
                let mut parts = vec![marks_canvas(&mut painter, &t, style, cols, None, &note)];
                if is_light {
                    let note = format!("{variant} {cols}: Grok in white");
                    parts.push(marks_canvas(&mut painter, &t, style, cols, Some(white), &note));
                }
                write_joined(&dir, &format!("program-marks-{variant}-{cols}-{slug}.png"), &parts, false);
            }
        }
        let commands =
            vec!["cargo test -p haetty-gui".to_string(), "git status".to_string(), "rg --files src".to_string()];
        let files = vec!["/home/u/src/app/src/report.rs".to_string(), "/home/u/src/app/README.md".to_string()];
        let empty = crate::sidebar::ProgramFields::default();
        let full_codex = crate::sidebar::ProgramFields {
            model: Some("gpt-5-codex"),
            mode: Some("acceptEdits"),
            commands: &commands,
            files: &files,
        };
        let few_codex = crate::sidebar::ProgramFields { model: Some("gpt-5-codex"), ..empty };
        for (kind, full, few) in [
            (ProgramKind::Agy, empty, empty),
            (ProgramKind::Codex, full_codex, few_codex),
            (ProgramKind::OpenCode, empty, empty),
        ] {
            let name = kind.name();
            let cases = [
                ProgramCase {
                    lead: &format!("{name} · working · 2m 10s"),
                    fields: full,
                    shown_git: true,
                    folded: false,
                    label: "full fields",
                },
                ProgramCase {
                    lead: &format!("{name} · waits · 5s"),
                    fields: few,
                    shown_git: false,
                    folded: false,
                    label: "few fields",
                },
                ProgramCase {
                    lead: &format!("{name} · waits · 5s"),
                    fields: empty,
                    shown_git: false,
                    folded: true,
                    label: "folded: sidebar-fold-empty on, nothing to show",
                },
            ];
            let parts: Vec<Canvas> = cases.iter().map(|c| program_case_canvas(&mut painter, &t, kind, c)).collect();
            write_joined(&dir, &format!("program-sidebar-{name}-{slug}.png"), &parts, false);
        }
    }
    for (name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(name).expect("built in");
        painter.set_look(Look::of(&t));
        for (variant, style) in
            [("off", ProgramColour::Off), ("dot", ProgramColour::Dot), ("line", ProgramColour::Line)]
        {
            let cv = window_canvas(&mut painter, &t, style, 100);
            write_joined(&dir, &format!("program-colour-window-{variant}-{slug}.png"), &[cv], false);
        }
    }
    let t = Theme::builtin("IBM 5153 CGA").expect("built in");
    painter.set_look(Look::of(&t));
    let strip: Vec<Canvas> = [ProgramColour::Off, ProgramColour::Dot, ProgramColour::Line]
        .into_iter()
        .map(|style| window_canvas(&mut painter, &t, style, 68))
        .collect();
    write_joined(&dir, "program-colour-window-compare.png", &strip, true);
}

#[test]
#[ignore]
fn update_hosts_dumps() {
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    for (theme_name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        let rows_n = 16u16;
        for (size, cols) in [("wide", 110u16), ("narrow", 64u16)] {
            let s = screen_in(&t, cols, rows_n, &["$ ", ""], Some((2, 0)));
            let view = hosts_sample();
            let c = Compose {
                cols,
                rows: rows_n,
                settings: Some((view.draw(cols as usize, rows_n as usize, g), None)),
                ..compose(&s, &t.palette)
            };
            let cv = render(&mut painter, &c.build(), None, None);
            std::fs::write(
                dir.join(format!("p6-hosts-{size}-{slug}.png")),
                png_wh(cv.width, cv.height, &rgba(&cv.pixels)),
            )
            .unwrap();
        }
        let cols = 90u16;
        let (bar, panel, s) = ssh_tab_parts(&t, g, cols, rows_n);
        let c = Compose {
            cols,
            rows: rows_n,
            tab_bar: Some(bar),
            panel: Some(panel),
            hint: Some(crate::hosts::LOST_LINE),
            ..compose(&s, &t.palette)
        };
        let cv = render(&mut painter, &c.build(), None, None);
        std::fs::write(dir.join(format!("p6-ssh-tab-lost-{slug}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels)))
            .unwrap();
        for (what, hint) in [("lost", crate::bridges::LOST_LINE), ("asks", "pauli: (kim@pauli) Verification code: ")] {
            let (bar, panel, s) = remote_tab_parts(&t, g, cols, rows_n);
            let c = Compose {
                cols,
                rows: rows_n,
                tab_bar: Some(bar),
                panel: Some(panel),
                hint: Some(hint),
                ..compose(&s, &t.palette)
            };
            let cv = render(&mut painter, &c.build(), None, None);
            std::fs::write(
                dir.join(format!("r2-remote-tab-{what}-{slug}.png")),
                png_wh(cv.width, cv.height, &rgba(&cv.pixels)),
            )
            .unwrap();
        }
    }
}

fn hosts_ts_sample() -> crate::hostview::HostView {
    let mut v = hosts_sample();
    let mut hosts = v.hosts().to_vec();
    hosts[0].ts_ip = Some("100.64.0.2".into());
    v.set_hosts(hosts, true);
    v.ts_hosts = vec!["pauli".into()];
    v
}

fn fleet_sample(waiting: bool, as_of: bool, folded: bool) -> crate::fleetview::FleetView {
    use crate::fleetview::{FleetView, Link, Machine, Row, State};
    let mut here = vec![
        Row::tab("s1", "fix the parser", State::Running, "~/src/app"),
        Row::tab("s2", "write the docs", State::Verified, "~/src/docs"),
        Row::tab("s3", "old shell", State::Ended, "~"),
    ];
    let mut there = vec![
        Row::tab("t1", "build the release", State::Running, "~/work/rel"),
        Row::tab("t2", "scan the logs", State::Background, "~/work/logs"),
    ];
    if waiting {
        here.insert(0, Row::tab("s4", "migrate the schema", State::Asks, "~/src/db"));
        there.insert(0, Row::tab("t3", "review the diff", State::NeedsReview, "~/work/rel"));
        here[0].question = "Do you want to run the migration?".into();
    }
    let link = if as_of { Link::AsOf(13 * 3_600_000 + 5 * 60_000) } else { Link::Connected };
    let machines = vec![
        Machine::new(None, Link::Local, 28, here),
        Machine::new(Some("alpha".into()), link, 28, there),
        Machine::new(Some("beta".into()), Link::Unknown, 0, vec![]),
    ];
    let mut v = FleetView::new(machines);
    if folded {
        v.key("down", 8);
        v.key("z", 8);
    }
    v
}

fn fleet_not_now_sample() -> crate::fleetview::FleetView {
    use crate::fleetview::{FleetView, Link, Machine, Row, State};
    let here = vec![Row::tab("s1", "fix the parser", State::Running, "~/src/app")];
    let there = vec![Row::tab("t1", "build the release", State::Running, "~/work/rel")];
    FleetView::new(vec![
        Machine::new(None, Link::Local, 28, here),
        Machine::new(Some("pauli".into()), Link::Connected, 28, there)
            .with_not_now(Some("a worker did not start: t7".into())),
        Machine::new(Some("beta".into()), Link::Unknown, 0, vec![]),
    ])
}

fn fleet_tailnet_sample() -> crate::fleetview::FleetView {
    use crate::fleetview::{FleetView, Link, Machine, Row, State};
    use crate::tsfind::{screen_text, Outcome};
    let here = vec![Row::tab("s1", "fix the parser", State::Running, "~/src/app")];
    let there = vec![
        Row::tab("t1", "build the release", State::Running, "~/work/rel"),
        Row::tab("t2", "scan the logs", State::Background, "~/work/logs"),
    ];
    let refused = |name: &str, o: Outcome| {
        let text = screen_text(&o, name, "winpc").unwrap_or_default();
        Machine::unreached(name, text)
    };
    FleetView::new(vec![
        Machine::new(None, Link::Local, 33, here),
        Machine::new(Some("kramers".into()), Link::Connected, 33, there),
        refused(
            "dirac",
            Outcome::Version("remote haetty 0.11.0 (protocol 31), here haetty 0.12.0 (protocol 33)".into()),
        ),
        refused("laptop", Outcome::NotAllowed),
        refused("planck", Outcome::NoAnswer("timed out".into())),
    ])
}

fn procs_sample() -> crate::procview::ProcView {
    use haetty_proto::query::ProcessRow;
    use haetty_proto::wire::Secret;
    let row = |pid: u32, ppid: u32, name: &str, cmd: &str, cpu_ms: u64, rss_kb: u64, left: bool| ProcessRow {
        pid,
        ppid,
        start: u64::from(pid) * 10,
        name: name.into(),
        command: Some(Secret(cmd.into())),
        cpu_ms,
        rss_kb,
        left,
    };
    let mut v = crate::procview::ProcView::new("s1".into(), "s1".into(), None, "~/src/app".into(), false);
    let rows = |cpu: u64| {
        vec![
            row(4100, 1, "bash", "-bash", 80, 5200, false),
            row(4211, 4100, "npm", "npm run dev", 400, 96_000, false),
            row(
                4230,
                4211,
                "node",
                "node /home/kim/src/app/node_modules/.bin/vite --port 5173 --host",
                2000 + cpu,
                310_000,
                false,
            ),
            row(
                4262,
                4230,
                "esbuild",
                "/home/kim/src/app/node_modules/esbuild/bin/esbuild --service=0.21.5 --ping",
                300,
                42_000,
                false,
            ),
            row(4390, 1, "sleep", "sleep 600", 0, 900, true),
        ]
    };
    v.set_rows(4100, rows(0), 1000);
    v.set_rows(4100, rows(180), 2000);
    v.key("down", 20);
    v
}

fn processes_sidebar_parts(
    t: &Theme,
    g: Greys,
    cols: u16,
    rows: u16,
    processes: (&str, Option<&str>),
) -> (Vec<Cell>, Vec<Vec<Cell>>, Snapshot) {
    let tab = TabView {
        name: "app",
        exited: false,
        attention: Attention::None,
        observed: false,
        clear: false,
        mail: false,
        console_host: false,
        host: None,
        program: None,
        program_colour: None,
    };
    let bar = ui::tab_bar(&ui::Bar::auto(&[tab], 0, cols as usize), cols as usize, g);
    let m = crate::sidebar::Model {
        claude: None,
        folder: "~/src/app".into(),
        root: "/home/kim/src/app".into(),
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
        processes: Some(processes),
    };
    let area = rows as usize - 1;
    let panel = crate::sidebar::draw(&m, PANEL_COLS, area, g).0;
    let s = screen_in(t, cols - PANEL_COLS as u16, area as u16, &["$ npm run dev", "", "$ "], Some((2, 2)));
    (bar, panel, s)
}

fn link_line(state: crate::bridges::State, ssh: bool) -> String {
    let mut l = crate::bridges::Link::new("pauli");
    l.ssh = ssh;
    l.state = state;
    l.line().unwrap_or_default()
}

fn hosts_sample() -> crate::hostview::HostView {
    use crate::hosts::{Host, Source};
    let h = |name: &str, address: &str, source, online, ts: Option<bool>| Host {
        name: name.into(),
        source,
        address: address.into(),
        remote_command: false,
        online,
        tailscale_ssh: ts,
        last_seen: (online == Some(false)).then(|| "2026-12-01".into()),
        device: ts.map(|_| name.into()),
        ts_ip: None,
    };
    let mut v = crate::hostview::HostView::new("~/.ssh/config".into(), true);
    v.set_hosts(
        vec![
            h("pauli", "kim@pauli.tail1.ts.net", Source::Both, Some(true), Some(true)),
            h("build", "ci@10.0.0.5:2202", Source::Ssh, None, None),
            h("phone.tail1.ts.net", "", Source::Tailscale, Some(false), Some(false)),
        ],
        true,
    );
    v.set_tailnet(Some(crate::tailnet::Tailnet {
        backend: "Running".into(),
        exit_node: None,
        exit_options: vec!["dirac".into(), "pauli".into()],
        in_use: false,
    }));
    v
}

fn ssh_status_parts(t: &Theme, g: Greys, cols: u16, rows: u16) -> (Vec<Cell>, Vec<Vec<Cell>>, Snapshot) {
    let tab = |name, attention, host: Option<&str>| TabView {
        name,
        exited: false,
        attention,
        observed: false,
        clear: false,
        mail: false,
        console_host: false,
        host: host.map(String::from),
        program: None,
        program_colour: None,
    };
    let tabs = [
        tab("kim@atlas: ~/run", Attention::None, Some("atlas")),
        tab("kim@vanda: ~/md", Attention::Ask, Some("vanda")),
        tab("kim@nscc: ~", Attention::Wait, Some("nscc")),
    ];
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 0, cols as usize), cols as usize, g);
    let m = crate::sidebar::Model {
        claude: None,
        folder: "~/run".into(),
        root: "/home/u".into(),
        branch: None,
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
        host: Some("atlas"),
        bridged: false,
        status_only: true,
        program: None,
        processes: None,
    };
    let area = rows as usize - 1;
    let panel = crate::sidebar::draw(&m, PANEL_COLS, area, g).0;
    let lines = ["kim@atlas:~/run$ claude", "", "> summarise the last job's log", "", "* Reading slurm-4412.out…"];
    let s = screen_in(t, cols - PANEL_COLS as u16, area as u16, &lines, None);
    (bar, panel, s)
}

fn remote_tab_parts(t: &Theme, g: Greys, cols: u16, rows: u16) -> (Vec<Cell>, Vec<Vec<Cell>>, Snapshot) {
    remote_tab_marked(t, g, cols, rows, "pauli")
}

fn remote_tab_marked(t: &Theme, g: Greys, cols: u16, rows: u16, mark: &str) -> (Vec<Cell>, Vec<Vec<Cell>>, Snapshot) {
    let tab = |name, host: Option<&str>| TabView {
        name,
        exited: false,
        attention: Attention::None,
        observed: false,
        clear: false,
        mail: false,
        console_host: false,
        host: host.map(String::from),
        program: None,
        program_colour: None,
    };
    let tabs = [tab("bash", None), tab("kim@pauli: ~/src", Some(mark))];
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 1, cols as usize), cols as usize, g);
    let m = crate::sidebar::Model {
        claude: None,
        folder: "/home/kim/src".into(),
        root: "/home/kim/src".into(),
        branch: None,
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
        host: Some("pauli"),
        bridged: true,
        status_only: false,
        program: None,
        processes: None,
    };
    let area = rows as usize - 1;
    let panel = crate::sidebar::draw(&m, PANEL_COLS, area, g).0;
    let lines = [
        "kim@pauli:~/src$ cargo build",
        "   Compiling parser v0.3.1",
        "    Finished release in 41.2s",
        "kim@pauli:~/src$ ",
    ];
    let s = screen_in(t, cols - PANEL_COLS as u16, area as u16, &lines, Some((17, 3)));
    (bar, panel, s)
}

fn remote_sidebar_parts(t: &Theme, g: Greys, cols: u16, rows: u16) -> (Vec<Cell>, Vec<Vec<Cell>>, Snapshot) {
    let tab = |name, host: Option<&str>| TabView {
        name,
        exited: false,
        attention: Attention::None,
        observed: false,
        clear: false,
        mail: false,
        console_host: false,
        host: host.map(String::from),
        program: None,
        program_colour: None,
    };
    let tabs = [tab("bash", None), tab("kim@pauli: ~/src/parser", Some("pauli"))];
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 1, cols as usize), cols as usize, g);
    let git = crate::sidebar::GitSummary {
        top: "/home/kim/src/parser".into(),
        files: vec![
            ("/home/kim/src/parser/src/lib.rs".into(), 12, 3),
            ("/home/kim/src/parser/src/cache.rs".into(), 40, 0),
        ],
        untracked: 1,
    };
    let workers = [crate::sidebar::WorkerRow {
        text: "t3 parser cache".into(),
        agents: 0,
        session: String::new(),
        blockers: None,
        next: None,
        tokens: None,
        question: None,
        summary: None,
        host: None,
        at: None,
        held: None,
    }];
    let tools = haetty_cc::toolset::Toolset {
        root: "/home/kim/src/parser".into(),
        servers: vec![haetty_cc::toolset::Server {
            name: "docs".into(),
            scope: haetty_cc::toolset::Scope::Project,
            transport: "stdio".into(),
        }],
        skills: 2,
        ..Default::default()
    };
    let lessons = crate::sidebar::LessonsModel { summary: "1 open · rules 12, 2 none".into(), ..Default::default() };
    let m = crate::sidebar::Model {
        claude: None,
        folder: "/home/kim/src/parser".into(),
        root: "/home/kim/src/parser".into(),
        branch: Some("cache".into()),
        git: Some(&git),
        workers: &workers,
        log: &[],
        unintegrated: None,
        bare: None,
        proxy_missing: false,
        folded: &[crate::sidebar::Section::Workers, crate::sidebar::Section::Tools, crate::sidebar::Section::Lessons],
        hidden: &[crate::sidebar::Section::Files],
        tokens: None,
        lessons: Some(&lessons),
        tools: Some(&tools),
        mark: false,
        now_ms: NOW_MS,
        selected: None,
        keys: false,
        host: Some("pauli"),
        bridged: true,
        status_only: false,
        program: None,
        processes: None,
    };
    let area = rows as usize - 1;
    let panel = crate::sidebar::draw(&m, PANEL_COLS, area, g).0;
    let lines =
        ["kim@pauli:~/src/parser$ git status --short", " M src/lib.rs", "?? src/cache.rs", "kim@pauli:~/src/parser$ "];
    let s = screen_in(t, cols - PANEL_COLS as u16, area as u16, &lines, Some((24, 3)));
    (bar, panel, s)
}

fn ssh_tab_parts(t: &Theme, g: Greys, cols: u16, rows: u16) -> (Vec<Cell>, Vec<Vec<Cell>>, Snapshot) {
    let tab = |name, exited, host: Option<&str>| TabView {
        name,
        exited,
        attention: Attention::None,
        observed: false,
        clear: false,
        mail: false,
        console_host: false,
        host: host.map(String::from),
        program: None,
        program_colour: None,
    };
    let tabs = [tab("bash", false, None), tab("kim@pauli: ~ [exited 255]", true, Some("pauli"))];
    let bar = ui::tab_bar(&ui::Bar::auto(&tabs, 1, cols as usize), cols as usize, g);
    let m = crate::sidebar::Model {
        claude: None,
        folder: "~".into(),
        root: "/home/u".into(),
        branch: None,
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
        host: Some("pauli"),
        bridged: false,
        status_only: false,
        program: None,
        processes: None,
    };
    let area = rows as usize - 1;
    let panel = crate::sidebar::draw(&m, PANEL_COLS, area, g).0;
    let lines = ["kim@pauli:~$ ls", "notes  src", "kim@pauli:~$ ", "Connection to pauli closed by remote host."];
    let s = screen_in(t, cols - PANEL_COLS as u16, area as u16, &lines, None);
    (bar, panel, s)
}

fn connections_sample() -> crate::connview::ConnView {
    let install = ["mcp", "add", "--scope", "user", "haetty", "--", "/home/u/.local/bin/haetty", "mcp"];
    crate::connview::ConnView::new(
        1,
        "/home/u/projects/haetty".into(),
        install.map(String::from).to_vec(),
        "haetty".into(),
        Some(&tools_sample()),
    )
}

fn tools_sample() -> haetty_cc::toolset::Toolset {
    use haetty_cc::toolset::{Scope, Server, Toolset};
    let server = |name: &str, scope, transport: &str| Server { name: name.into(), scope, transport: transport.into() };
    Toolset {
        servers: vec![
            server("notes", Scope::Local, "stdio"),
            server("github", Scope::Project, "http"),
            server("haetty", Scope::User, "stdio"),
            server("search", Scope::User, "sse"),
        ],
        skills: 7,
        commands: 2,
        agents: 3,
        plugins: 1,
        hooks: vec![("PreToolUse".into(), 2), ("Stop".into(), 1), ("SessionStart".into(), 1)],
        ..Toolset::default()
    }
}

fn sessions_sample() -> crate::sessionview::SessionView {
    use crate::sessionview::{Item, Place, SessionView};
    use haetty_cc::convo::{Conversation, Mark};
    let c = |id: &str, cwd: &str, branch: &str, title: &str, ago_s: u64, model: &str, tokens: u64, agents: u32| {
        Conversation {
            id: id.into(),
            cwd: cwd.into(),
            branch: branch.into(),
            ai_title: title.into(),
            last_ms: NOW_MS - ago_s * 1000,
            model: model.into(),
            tokens,
            agents,
            ..Conversation::default()
        }
    };
    let it = |conv: Conversation, place: Place| Item {
        conv,
        mark: Mark::default(),
        place,
        parent: None,
        host: None,
        as_of: None,
    };
    let mut items = vec![
        it(c("a1", "/w/haetty", "main", "Fix the parser", 40, "claude-opus-5-5", 1_250_000, 2), Place::Open(Some(0))),
        it(
            c("a2", "/w/haetty-wt/t4", "task/t4", "t4 lesson: names", 90, "claude-sonnet-5-5", 310_000, 0),
            Place::Detached("s4".into()),
        ),
        it(c("a3", "/w/haetty", "main", "Release notes 0.4.5", 7_200, "claude-opus-5-5", 2_400_000, 0), Place::Closed),
        it(
            c("b1", "/w/site", "gh-pages", "Fortran guide checker", 600, "claude-haiku-5-5", 95_000, 0),
            Place::Unintegrated(Some(1)),
        ),
        it(
            c("b2", "/w/site", "gh-pages", "Portfolio links", 3 * 86_400, "claude-sonnet-5-5", 640_000, 1),
            Place::Closed,
        ),
    ];
    items[1].parent = Some("a1".into());
    items[2].mark = Mark { name: "release 0.4.5".into(), pinned: true, hidden: false };
    let mut v = SessionView::new(items, NOW_MS, "read in 6 ms".into());
    v.key("down", false, None, 10);
    v
}

fn sessions_hosts_sample() -> crate::sessionview::SessionView {
    use crate::sessionview::{Item, Place, SessionView};
    use haetty_cc::convo::{Conversation, Mark};
    let c = |id: &str, cwd: &str, title: &str, ago_s: u64, tokens: u64| Conversation {
        id: id.into(),
        cwd: cwd.into(),
        branch: "main".into(),
        ai_title: title.into(),
        last_ms: NOW_MS - ago_s * 1000,
        model: "claude-opus-5-5".into(),
        tokens,
        ..Conversation::default()
    };
    let it = |conv: Conversation, place: Place, host: Option<&str>, as_of: Option<u64>| Item {
        conv,
        mark: Mark::default(),
        place,
        parent: None,
        host: host.map(str::to_string),
        as_of,
    };
    let items = vec![
        it(c("a1", "/w/haetty", "Fix the parser", 40, 1_250_000), Place::Open(Some(0)), None, None),
        it(c("a3", "/w/haetty", "Release notes", 7_200, 2_400_000), Place::Closed, None, None),
        it(c("p1", "/w/runs", "Equilibrate the box", 300, 410_000), Place::Detached("s2".into()), Some("pauli"), None),
        it(c("p2", "/w/runs", "Plot the RDF", 5_400, 88_000), Place::Closed, Some("pauli"), None),
        it(
            c("d1", "/w/fit", "Fit the spectra", 86_400, 150_000),
            Place::Closed,
            Some("kim@dirac"),
            Some(NOW_MS - 3 * 3_600_000),
        ),
    ];
    let mut v = SessionView::new(items, NOW_MS, String::new());
    v.key("down", false, None, 10);
    v
}

#[test]
#[ignore]
fn update_lessons_dumps() {
    use haetty_cc::orch::WorkerState as W;
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    let lessons = crate::sidebar::LessonsModel {
        summary: "3 open · rules 137, 86 none".into(),
        waiting: vec!["names".into()],
        reasons: vec![("stable".into(), "t5 blocked: no deny rule yet".into())],
    };
    let rows = [crate::sidebar::WorkerRow {
        text: format!("{} t4 lesson: names · running", W::Running.glyph()),
        session: "s4".into(),
        summary: Some("/state/tasks/t4.briefing.md".into()),
        ..Default::default()
    }];
    let info = ClaudeInfo {
        turns: 3,
        name: "Fix the parser".into(),
        model: "Opus".into(),
        updated_ms: NOW_MS - 2_000,
        messages: haetty_proto::wire::MessageMarks { queued: 1, receive: true, asking: false, last_from: "t1".into() },
        ..Default::default()
    };
    let book = haetty_cc::lessons::Book::parse(
        "# haetty lessons 1: id, time, location, signal, note, group, state, link, evidence, incident\n\
         L1\t2026-12-01T09:00:00Z\tsrc/parser.rs:12-18\trejected\tthe loop bound again\tnames\topen\t\t\t\n\
         L2\t2026-12-01T09:20:00Z\t\tnote\tlen used as an index\tnames\topen\t\t\t\n\
         L3\t2026-12-01T09:40:00Z\t\tnote\ta test talked to the stable daemon\tstable\topen\t\t\tyes\n\
         L4\t2026-11-30T15:00:00Z\t\trepeated-failure\tgate pipefail\tgate\tencoded\t#93 scripts/gate.sh\t\t\n",
    );
    let rules = haetty_cc::lessons::Rules { total: 137, none: 86, partial: 18 };
    let keys = crate::keymap::Keymap::default();
    fn write(painter: &mut Painter, dir: &Path, name: String, snap: &Snapshot) {
        let cv = render(painter, snap, None, None);
        std::fs::write(dir.join(format!("{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
    }
    for (theme_name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        let tabs = [
            TabView {
                name: "Fix the parser",
                exited: false,
                attention: Attention::None,
                observed: false,
                clear: false,
                mail: true,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
            TabView {
                name: "logs",
                exited: false,
                attention: Attention::None,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
        ];
        for (size, cols, panel_cols) in [("wide", 110u16, 36usize), ("narrow", 64u16, PANEL_COLS)] {
            let rows_n = 20u16;
            let area = rows_n as usize - 1;
            let m = crate::sidebar::Model {
                claude: Some(&info),
                folder: "~/projects/haetty".into(),
                root: "/home/u/projects/haetty".into(),
                branch: Some("main".into()),
                git: None,
                workers: &rows,
                log: &[],
                unintegrated: None,
                bare: None,
                proxy_missing: false,
                folded: &[],
                hidden: &[],
                tokens: None,
                lessons: Some(&lessons),
                tools: None,
                mark: true,
                now_ms: NOW_MS,
                selected: None,
                keys: false,
                host: None,
                bridged: false,
                status_only: false,
                program: None,
                processes: None,
            };
            let panel = crate::sidebar::draw(&m, panel_cols, area, g).0;
            let s = screen_in(&t, cols - panel_cols as u16, area as u16, &["> rename it back", ""], Some((2, 0)));
            let base = Compose {
                cols,
                rows: rows_n,
                tab_bar: Some(ui::tab_bar(&ui::Bar::auto(&tabs, 0, cols as usize), cols as usize, g)),
                panel: Some(panel),
                ..compose(&s, &t.palette)
            };
            write(&mut painter, &dir, format!("pl-sidebar-{size}-{slug}"), &base.build());
            let mut note = ui::Palette::note(
                "rejected · src/parser.rs:12-18 is attached".into(),
                vec!["names".into(), "stable".into()],
            );
            note.query = "the loop bound again".into();
            note.note_step();
            note.query = "na".into();
            let s = screen_in(&t, cols, area as u16, &["> ", ""], Some((2, 0)));
            let c = Compose {
                cols,
                rows: rows_n,
                tab_bar: Some(ui::tab_bar(&ui::Bar::auto(&tabs, 0, cols as usize), cols as usize, g)),
                palette: Some((&note, &keys)),
                ..compose(&s, &t.palette)
            };
            write(&mut painter, &dir, format!("pl-note-{size}-{slug}"), &c.build());
            let view = crate::lessonview::LessonView::list(&book, Some(&rules), &[]);
            let c = Compose {
                cols,
                rows: rows_n,
                tab_bar: Some(ui::tab_bar(&ui::Bar::auto(&tabs, 0, cols as usize), cols as usize, g)),
                settings: Some((view.draw(cols as usize, area, g), None)),
                ..compose(&s, &t.palette)
            };
            write(&mut painter, &dir, format!("pl-overlay-{size}-{slug}"), &c.build());
        }
    }
}

fn pw_list(handoff: &str) -> String {
    let mut lines = handoff.lines().skip_while(|l| !l.starts_with("- **PW: what is left on Windows**"));
    let head = lines.next().unwrap_or_default();
    let rest = lines.take_while(|l| l.starts_with(' ') || l.is_empty());
    std::iter::once(head).chain(rest).collect::<Vec<_>>().join("\n")
}

fn without_windows_frame<'a>(
    names: impl IntoIterator<Item = &'a str>,
    has_frame: impl Fn(&str) -> bool,
    pw: &str,
) -> Vec<&'a str> {
    names.into_iter().filter(|n| !has_frame(n) && !pw.contains(&format!("`{n}`"))).collect()
}

#[cfg(unix)]
#[test]
fn every_scene_has_a_windows_frame_or_a_line_in_pw() {
    let windows = reference_root().join("windows");
    let handoff = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/HANDOFF.md");
    let handoff = std::fs::read_to_string(&handoff).unwrap_or_else(|e| panic!("{}: {e}", handoff.display()));
    let pw = pw_list(&handoff);
    assert!(pw.contains("windows/"), "HANDOFF has no PW list:\n{pw}");
    let scenes = scenes();
    let desk = desktop_scene_names();
    let missing = without_windows_frame(
        scenes.iter().map(|s| s.0).chain(desk.iter().map(String::as_str)),
        |n| windows.join(format!("{n}.ccrf")).is_file(),
        &pw,
    );
    assert!(
        missing.is_empty(),
        "scenes without a Windows reference frame ({}): {missing:?}. A new scene fails the Windows gate until the \
         Windows PC adds its frame (0.4.5 and 0.5.0 did): name each in HANDOFF's PW list in backticks, e.g. \
         \"reference frames `{}` (new)\" (RULES #142)",
        windows.display(),
        missing.join("`, `")
    );
}

#[test]
fn a_scene_without_a_windows_frame_needs_its_name_in_pw() {
    let handoff = "x\n- **PW: what is left on Windows** (…)\n  - P5: reference frames `connections-overlay` (new)\n\n\
                   **On hold** `later`\n";
    let pw = pw_list(handoff);
    assert!(pw.contains("connections-overlay") && !pw.contains("later"), "{pw}");
    let framed = |n: &str| n == "tabs";
    assert_eq!(without_windows_frame(["tabs", "connections-overlay", "new-scene"], framed, &pw), ["new-scene"]);
    assert_eq!(without_windows_frame(["connections"], framed, &pw), ["connections"], "a whole name only");
    assert_eq!(pw_list("no list here"), "");
}

fn desk_picture(w: u16, h: u16) -> haetty_desktop::canvas::Canvas {
    let mut pic = haetty_desktop::canvas::Canvas::new(w, h);
    let mut seed = 0x2545_f491u32;
    let mut next = move |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) % n.max(1)
    };
    let fill = |pic: &mut haetty_desktop::canvas::Canvas, x: i32, y: i32, rw: i32, rh: i32, c: u32| {
        for yy in y.max(0)..(y + rh).min(i32::from(h)) {
            for xx in x.max(0)..(x + rw).min(i32::from(w)) {
                pic.pixels[yy as usize * usize::from(w) + xx as usize] = c;
            }
        }
    };
    let (w, h) = (i32::from(w), i32::from(h));
    fill(&mut pic, 0, 0, w, h, 0x2d4a63);
    fill(&mut pic, w / 2, h / 3, w / 2, h / 3, 0x35597a);
    fill(&mut pic, 0, 0, w, 30, 0x1b1b1f);
    for i in 0..5 {
        fill(&mut pic, 14 + i * 90, 9, 60 + (next(20) as i32), 12, 0x8d8d96);
    }
    fill(&mut pic, w - 150, 9, 130, 12, 0xc9c9d1);
    let windows: [(i32, i32, i32, i32, u32, u32, u32); 3] = [
        (60, 70, 620, 420, 0x16161a, 0x3a3a44, 0x6fbf73),
        (w / 2 - 60, 150, 700, 480, 0xf4f4f6, 0xd9d9e0, 0x3c3c46),
        (w - 520, h - 330, 440, 260, 0xfdf3d8, 0xe8c15a, 0x7a5c12),
    ];
    for (x, y, ww, wh, body, bar, ink) in windows {
        fill(&mut pic, x - 2, y - 2, ww + 4, wh + 4, 0x0c0c10);
        fill(&mut pic, x, y, ww, wh, body);
        fill(&mut pic, x, y, ww, 28, bar);
        fill(&mut pic, x + 12, y + 8, 12, 12, 0xd9534f);
        fill(&mut pic, x + 32, y + 8, 12, 12, 0xf0ad4e);
        fill(&mut pic, x + 52, y + 8, 12, 12, 0x5cb85c);
        let mut ty = y + 44;
        while ty + 14 < y + wh - 8 {
            let mut tx = x + 18;
            while tx < x + ww - 40 {
                let word = 24 + next(90) as i32;
                if tx + word > x + ww - 24 {
                    break;
                }
                fill(&mut pic, tx, ty, word, 10, ink);
                tx += word + 12;
                if next(7) == 0 {
                    break;
                }
            }
            ty += 22;
        }
    }
    pic
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeskLook {
    Opening,
    Consent,
    Closed,
    Showing,
    Hinted,
}

fn desk_view(look: DeskLook) -> crate::deskview::DeskView {
    use crate::deskview::State;
    let host = if matches!(look, DeskLook::Consent) { "kramers" } else { "pauli" };
    let mut v = crate::deskview::DeskView::new(host);
    match look {
        DeskLook::Opening => {}
        DeskLook::Consent => v.state = State::Consent,
        DeskLook::Closed => v.state = State::Closed("the machine has no desktop session".into()),
        DeskLook::Showing => v.state = State::Showing,
        DeskLook::Hinted => {
            v.state = State::Showing;
            v.key_pressed();
        }
    }
    v
}

fn desk_body(t: &Theme, g: Greys, view: &crate::deskview::DeskView, cols: u16, rows: u16) -> Snapshot {
    let mut s = screen_in(t, cols, rows, &[], None);
    s.cells = view.draw(cols as usize, rows as usize, g).into_iter().flatten().collect();
    s
}

fn desk_tab_bar(g: Greys, cols: u16, title: &str) -> Vec<Cell> {
    let tab = |name| TabView {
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
    };
    let tabs = [tab("bash"), tab(title)];
    ui::tab_bar(&ui::Bar::auto(&tabs, 1, cols as usize), cols as usize, g)
}

fn desk_tab_scene(t: &Theme, cols: u16, rows: u16, look: DeskLook) -> (Snapshot, Option<crate::panes::Rect>) {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let view = desk_view(look);
    let body_rows = rows - 1;
    let screen = desk_body(t, g, &view, cols, body_rows);
    let snap =
        Compose { cols, rows, tab_bar: Some(desk_tab_bar(g, cols, &view.title())), ..compose(&screen, &t.palette) }
            .build();
    let picture = (view.status().is_none()).then(|| crate::panes::Rect {
        x: 0,
        y: 1,
        cols,
        rows: body_rows - view.reserved_rows(),
    });
    (snap, picture)
}

fn desk_pane_scene(t: &Theme, cols: u16, rows: u16) -> (Snapshot, Option<crate::panes::Rect>) {
    use crate::panes::{Rect, Sep};
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let view = desk_view(DeskLook::Showing);
    let left_cols = (cols - 1) / 2;
    let right_cols = cols - 1 - left_cols;
    let left = Rect { x: 0, y: 0, cols: left_cols, rows };
    let right = Rect { x: left_cols + 1, y: 0, cols: right_cols, rows };
    let terminal = screen_in(
        t,
        left_cols,
        rows,
        &["$ cargo test", "   Compiling haetty v0.1.0", "    Finished test profile", "", "$ "],
        Some((2, 4)),
    );
    let right_bar = desk_tab_bar(g, right_cols, &view.title());
    let body = ui::pane_body(right, true, false);
    let shot = desk_body(t, g, &view, body.cols, body.rows);
    let areas = vec![
        ui::PaneArea { rect: left, bar: None, more: None, screen: Some(&terminal), status: None, focused: true },
        ui::PaneArea {
            rect: right,
            bar: Some(right_bar),
            more: None,
            screen: Some(&shot),
            status: None,
            focused: false,
        },
    ];
    let snap = Compose {
        cols,
        rows,
        panes: areas,
        sep: Some(Sep::Col { x: left_cols, y: 0, rows }),
        ..compose(&terminal, &t.palette)
    }
    .build();
    (snap, Some(body))
}

fn desk_hosts_view() -> crate::hostview::HostView {
    let mut v = hosts_sample();
    v.daemon_hosts = vec!["pauli".into()];
    v.desktop_hosts = vec!["pauli".into()];
    let hosts = v.hosts().to_vec();
    v.set_hosts(hosts, true);
    v.key("down", None, 20);
    v
}

#[test]
fn desktop_scenes_put_the_picture_only_where_a_picture_is_shown() {
    let t = theme();
    for look in [DeskLook::Opening, DeskLook::Consent, DeskLook::Closed] {
        assert!(desk_tab_scene(&t, 80, 14, look).1.is_none(), "a status line and no picture");
    }
    let (_, tab) = desk_tab_scene(&t, 80, 14, DeskLook::Showing);
    assert_eq!(tab.map(|r| (r.x, r.y, r.cols, r.rows)), Some((0, 1, 80, 13)));
    let (_, hinted) = desk_tab_scene(&t, 80, 14, DeskLook::Hinted);
    assert_eq!(hinted.map(|r| r.rows), Some(12), "the hint takes the last row of the body");
    let (_, pane) = desk_pane_scene(&t, 81, 14);
    assert_eq!(pane.map(|r| (r.x, r.y, r.cols, r.rows)), Some((41, 1, 40, 13)));
    let v = desk_hosts_view();
    let line = v.draw(100, 12, Greys::new(t.foreground, t.background, &t.palette));
    let last: String = line[11].iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect();
    assert_eq!(last.trim(), "Enter opens: the desktop of pauli in a tab (view only)");
}

const DESK_THEMES: [(&str, &str); 3] =
    [("IBM 5153 CGA", "cga"), ("haetty classic", "classic"), ("IBM 5153 CGA (Black)", "black")];

const DESK_COLS: u16 = 60;
const DESK_ROWS: u16 = 18;

#[cfg(unix)]
fn desktop_scene_names() -> Vec<String> {
    let scenes = ["tab", "tab-hint", "opening", "consent", "closed", "pane", "hosts"];
    DESK_THEMES.iter().flat_map(|(_, slug)| scenes.iter().map(move |s| format!("desk-{s}-{slug}"))).collect()
}

fn desktop_frames(painter: &mut Painter, cols: u16, rows: u16) -> Vec<(String, Canvas)> {
    let picture = desk_picture(1536, 864);
    let mut out = vec![];
    for (theme_name, slug) in DESK_THEMES {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        for (name, look) in [
            ("tab", DeskLook::Showing),
            ("tab-hint", DeskLook::Hinted),
            ("opening", DeskLook::Opening),
            ("consent", DeskLook::Consent),
            ("closed", DeskLook::Closed),
        ] {
            let (snap, rect) = desk_tab_scene(&t, cols, rows, look);
            let pics: Vec<_> = rect.iter().map(|r| (*r, &picture)).collect();
            out.push((format!("{name}-{slug}"), render_pictures(painter, &snap, None, None, &pics)));
        }
        let (snap, rect) = desk_pane_scene(&t, cols + 1, rows);
        let pics: Vec<_> = rect.iter().map(|r| (*r, &picture)).collect();
        out.push((format!("pane-{slug}"), render_pictures(painter, &snap, None, None, &pics)));
        let s = screen_in(&t, cols, rows, &["$ ", ""], Some((2, 0)));
        let view = desk_hosts_view();
        let settings = Some((view.draw(cols as usize, rows as usize, g), None));
        let c = Compose { cols, rows, settings, ..compose(&s, &t.palette) };
        out.push((format!("hosts-{slug}"), render(painter, &c.build(), None, None)));
    }
    out
}

fn keychain_panel(view: crate::settings::KcView, down: usize, typed: &[&str]) -> crate::settings::SettingsPanel {
    let mut src = Defaults(crate::config::Config::default());
    let mut panel = crate::settings::SettingsPanel::default();
    while panel.group() != crate::config::Group::Advanced {
        panel.key("tab", false, None, &mut src);
    }
    panel.set_keychain(view);
    let first = panel
        .items()
        .iter()
        .position(|i| *i == crate::settings::Item::Kc(crate::settings::Kc::State))
        .expect("the store's row");
    for _ in 0..first + down {
        panel.key("down", false, None, &mut src);
    }
    for t in typed {
        match *t {
            "enter" => panel.key("enter", false, None, &mut src),
            t => panel.key(t, false, Some(t), &mut src),
        };
    }
    panel
}

#[test]
#[ignore]
fn update_keychain_dumps() {
    use crate::settings::KcView;
    let Some(dir) = std::env::var_os("HAETTY_LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(Some("IBM Plex Mono")) else { return };
    let mut painter = Painter::new(fonts, PX);
    let labels = vec!["sudo alice@build-box".to_string(), "ssh alice@build-box".to_string()];
    let made = KcView { available: true, made: true, labels: labels.clone(), ..Default::default() };
    for (theme_name, slug) in [
        ("haetty classic", "haetty-classic"),
        ("IBM 5153 CGA", "ibm-5153-cga"),
        ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ] {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        let scenes: Vec<(&str, crate::settings::SettingsPanel)> = vec![
            ("not-made", keychain_panel(KcView { available: true, ..Default::default() }, 1, &[])),
            ("items", keychain_panel(made.clone(), 1, &[])),
            ("remove", keychain_panel(made.clone(), 1, &["enter"])),
            (
                "label",
                keychain_panel(made.clone(), 3, &["enter", "s", "u", "d", "o", " ", "b", "o", "b", "@", "l", "a", "b"]),
            ),
            (
                "secret",
                keychain_panel(
                    made.clone(),
                    3,
                    &["enter", "s", "s", "h", " ", "b", "o", "b", "@", "l", "a", "b", "enter", "x", "y"],
                ),
            ),
            (
                "waiting",
                keychain_panel(
                    KcView { busy: Some("waiting for the YubiKey in Windows' window".into()), ..made.clone() },
                    0,
                    &[],
                ),
            ),
            ("delete", keychain_panel(made.clone(), 4, &["enter"])),
            ("not-here", keychain_panel(KcView::default(), 0, &[])),
        ];
        let s = screen_in(&t, COLS, ROWS, &["$ "], Some((2, 0)));
        for (name, mut panel) in scenes {
            let mut grid = vec![vec![Cell::default(); COLS as usize]; ROWS as usize];
            let at = panel.draw(&mut grid, g, &mut Defaults(crate::config::Config::default()));
            let c = Compose { settings: Some((grid, at)), ..compose(&s, &t.palette) };
            let cv = render(&mut painter, &c.build(), None, None);
            std::fs::write(dir.join(format!("kc1-{name}-{slug}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels)))
                .unwrap();
        }
    }
}

const GLYPH_LINES: [&str; 13] = [
    "● a1a1  Parse the new header",
    "○─┐ b2b2  Merge branch 'task-6'",
    "● │ c3c3  Keep the old reader",
    "│ ● d4d4  Count retries per host",
    "●─┘ e5e5  First commit",
    "│ ○─┐ merge on lane 2",
    "├─○ │ merge from the left",
    "○ ◌  ○◌ ◌○ ●○◌ merge, background",
    "▸ folded  ▾ open  ⚙ settings  □ max",
    "✓ done  ✓✓ x✓x ✓│ task ✓",
    "Hxg ○ Hxg ◌ Hxg ● Hxg □ Hxg ▸▾⚙✓",
    "●○◌□▸▾⚙✓ ●○◌□▸▾⚙✓",
    "─○─ ─●─ ─◌─ ─□─",
];

const GLYPHS: [char; 8] = ['○', '◌', '●', '□', '▸', '▾', '⚙', '✓'];

fn glyph_scene() -> Snapshot {
    screen(40, GLYPH_LINES.len() as u16, &GLYPH_LINES, None)
}

fn zoomed(cv: &Canvas, k: u32) -> (u32, u32, Vec<u32>) {
    let (w, h) = (cv.width * k, cv.height * k);
    let px =
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| cv.pixels[((y / k) * cv.width + x / k) as usize]);
    (w, h, px.collect())
}

fn png_file(dir: &Path, name: &str, w: u32, h: u32, pixels: &[u32]) {
    write(&dir.join(format!("{name}.png")), &png_wh(w, h, &rgba(pixels)));
}

fn glyph_dumps(painter: &mut Painter, dir: &Path, with_scenes: bool) {
    std::fs::create_dir_all(dir).expect("create glyph dump dir");
    painter.set_look(Look::of(&theme()));
    let scene = glyph_scene();
    let mut cells = String::new();
    for pt in [11.0f64, 13.0, 14.0] {
        for scale in [1.0f64, 1.25, 1.5, 2.0] {
            painter.set_px((pt * 96.0 / 72.0 * scale) as f32);
            let m = painter.metrics();
            cells.push_str(&format!("{pt} pt x{scale}: px {:.3}, cell {}x{}\n", m.px, m.cell_w, m.cell_h));
            let cv = render(painter, &scene, None, None);
            let name = format!("glyphs-{pt}pt-x{scale}");
            png_file(dir, &name, cv.width, cv.height, &cv.pixels);
            let (w, h, z) = zoomed(&cv, 4);
            png_file(dir, &format!("{name}-zoom"), w, h, &z);
        }
    }
    write(&dir.join("cells.txt"), cells.as_bytes());
    painter.set_px(PX);
    if !with_scenes {
        return;
    }
    for (name, snap, preedit, hover) in scenes() {
        if !(0..snap.rows).any(|y| snap.row_text(y).contains(GLYPHS)) {
            continue;
        }
        let cv = render(painter, &snap, preedit.as_ref(), hover);
        png_file(dir, &format!("scene-{name}"), cv.width, cv.height, &cv.pixels);
    }
}

#[test]
#[ignore]
fn update_desktop_dumps() {
    let Some(dir) = haetty_proto::product::env_os("LOOK_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(Some("IBM Plex Mono")) else { return };
    let mut painter = Painter::new(fonts, PX);
    for (size, cols, rows) in [("wide", 110u16, 26u16), ("narrow", DESK_COLS, DESK_ROWS)] {
        for (name, cv) in desktop_frames(&mut painter, cols, rows) {
            let (scene, slug) = DESK_THEMES
                .iter()
                .find_map(|(_, slug)| name.strip_suffix(&format!("-{slug}")).map(|scene| (scene.to_string(), *slug)))
                .expect("a theme slug");
            let file = dir.join(format!("rd1-desktop-{scene}-{size}-{slug}.png"));
            std::fs::write(file, png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
        }
    }
}

#[test]
#[ignore]
fn update_glyph_dumps() {
    let Some(dir) = haetty_proto::product::env_os("GLYPH_DIR").map(PathBuf::from) else { return };
    let Ok(fonts) = Fonts::load(None) else { return };
    let mut painter = Painter::new(fonts, PX);
    let draw = Symbols::DRAW;
    for (name, symbols, ceil) in [
        ("font", Symbols::FONT, false),
        ("draw", draw, false),
        ("draw-arrows-font", Symbols { arrows: false, ..draw }, false),
        ("draw-gear-font", Symbols { gear: false, ..draw }, false),
        ("draw-check-ceil", Symbols { fit: false, ..draw }, true),
    ] {
        painter.set_symbols(symbols);
        painter.set_ceil_width(ceil);
        glyph_dumps(&mut painter, &dir.join(name), matches!(name, "font" | "draw"));
    }
    println!("reftest: glyph dumps in {}", dir.display());
}
