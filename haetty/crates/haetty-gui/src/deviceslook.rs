use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use haetty_core::theme::Theme;
use haetty_proto::wire::ClaudeInfo;

use super::{compose, png_wh, render, rgba, screen_in, Snapshot, NOW_MS, PX};
use crate::devices::{self, DeviceState, Facts, Input, LOOK, LOOK_GREY};
use crate::font::Fonts;
use crate::render::paint::{Look, Painter};
use crate::sidebar::{self, Model, Section};
use crate::transfer::{Dir, Meter, Next, Tool};
use crate::transferview::{Field, Row, State, TransferView};
use crate::ui::{Compose, Greys};

const FONT: &str = "IBM Plex Mono";
const SIDEBAR: usize = 42;
const NOW_S: u64 = NOW_MS / 1000;

const THEMES: [(&str, &str); 3] = [
    ("IBM 5153 CGA", "ibm-5153-cga"),
    ("IBM 5153 CGA (Black)", "ibm-5153-cga-black"),
    ("haetty classic", "haetty-classic"),
];

const CHAT: [&str; 9] = [
    "> Send the new run inputs to pauli",
    "",
    "● Bash(ls runs/2026-12-27)",
    "  ⎿  in.lmp  data.lmp  potential/",
    "",
    "● The three inputs are ready; the Devices section shows pauli",
    "  connected and dirac waiting for an answer.",
    "",
    "> ",
];

fn facts() -> Vec<Facts> {
    let mut pauli = Facts::named("pauli");
    pauli.tabs = 2;
    pauli.present = true;
    pauli.link_up = true;
    pauli.by_ts = true;
    pauli.online = Some(true);
    let mut dirac = Facts::named("dirac");
    dirac.tabs = 1;
    dirac.present = true;
    dirac.asks = 1;
    dirac.online = Some(true);
    let mut planck = Facts::named("planck");
    planck.present = true;
    planck.dropped = Some("lost".into());
    planck.online = Some(true);
    let mut kdh02 = Facts::named("kdh02");
    kdh02.online = Some(true);
    let mut phone = Facts::named("phone");
    phone.online = Some(false);
    phone.last_seen = Some("2026-12-01".into());
    vec![pauli, dirac, planck, kdh02, phone]
}

fn rows(grey: bool) -> Vec<devices::Device> {
    let facts = facts();
    let favourites = ["planck".to_string(), "dirac".into(), "pauli".into()];
    let recent = [("kdh02".to_string(), NOW_S - 3_600), ("phone".to_string(), NOW_S - 86_400 * 2)];
    let input = Input { favourites: &favourites, recent: &recent, recent_max: 3, now_s: NOW_S, facts: &facts };
    let table: &[(DeviceState, devices::Look)] = if grey { &LOOK_GREY } else { &LOOK };
    let mut out = devices::select(&input, table);
    for d in &mut out {
        if d.name == "pauli" {
            d.right = vec!["sending 42%".into()];
        }
    }
    out
}

fn info() -> ClaudeInfo {
    ClaudeInfo { turns: 4, name: "Send the run inputs".into(), updated_ms: NOW_MS - 4_000, ..Default::default() }
}

fn model<'a>(info: Option<&'a ClaudeInfo>, folded: &'a [Section]) -> Model<'a> {
    Model {
        program: None,
        claude: info,
        folder: "~/projects/runs".into(),
        root: "/home/u/projects/runs".into(),
        branch: Some("main".into()),
        git: None,
        workers: &[],
        log: &[],
        unintegrated: None,
        bare: None,
        proxy_missing: false,
        folded,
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
    }
}

const WIDE: (u16, u16) = (124, 30);
const SHORT: (u16, u16) = (124, 20);
const SHORTER: (u16, u16) = (124, 15);
const STATES: [(&str, &str); 5] = [
    ("dv-transfer-pick", "pick"),
    ("dv-transfer-typing", "typing"),
    ("dv-transfer-question", "question"),
    ("dv-transfer-running", "running"),
    ("dv-transfer-list", "list"),
];

fn save(dir: &Path, name: &str, painter: &mut Painter, snap: &Snapshot) {
    let cv = render(painter, snap, None, None);
    std::fs::write(dir.join(format!("{name}.png")), png_wh(cv.width, cv.height, &rgba(&cv.pixels))).unwrap();
}

fn sidebar_scene(t: &Theme, g: Greys, size: (u16, u16), grey: bool) -> Snapshot {
    let (cols, rows_n) = size;
    let info = info();
    let m = model(Some(&info), &[]);
    let devs = rows(grey);
    let panel = sidebar::draw_with(&m, &devs, SIDEBAR, rows_n as usize, g).0;
    let s = screen_in(t, cols - SIDEBAR as u16, rows_n, &CHAT, Some((2, 8)));
    Compose { cols, rows: rows_n, panel: Some(panel), ..compose(&s, &t.palette) }.build()
}

fn running(id: u64, now: Instant) -> Row {
    let mut r = Row::new(id, Dir::Send, "pauli", "runs/2026-12-27", "~/runs/");
    r.tool = Some(Tool::Rsync);
    r.state = State::Running;
    r.total = Some(184_000_000);
    r.meter = Meter { done: 77_300_000, pct: Some(42), rate: Some(11_200_000), file: Some("data.lmp".into()) };
    r.started = Some(now - Duration::from_secs(7));
    r
}

fn finished(now: Instant) -> Vec<Row> {
    let mut done = Row::new(2, Dir::Get, "dirac", "~/out/log.lammps", "~/runs/");
    done.tool = Some(Tool::Scp);
    done.state = State::Done;
    done.total = Some(12_400);
    done.meter = Meter { done: 12_400, pct: Some(100), rate: None, file: None };
    done.started = Some(now - Duration::from_secs(70));
    done.ended = Some(now - Duration::from_secs(68));
    let mut failed = Row::new(3, Dir::Send, "planck", "notes.md", "~/");
    failed.tool = Some(Tool::Scp);
    failed.state = State::Failed("the login was refused: Permission denied (publickey).".into());
    failed.retry = true;
    failed.started = Some(now - Duration::from_secs(30));
    failed.ended = Some(now - Duration::from_secs(29));
    vec![done, failed]
}

fn form(now: Instant, state: &str) -> TransferView {
    let hosts: Vec<String> = ["planck", "dirac", "pauli", "kdh02"].iter().map(|s| s.to_string()).collect();
    if state == "pick" {
        return TransferView::new(Dir::Send, None, hosts);
    }
    let mut v = TransferView::new(Dir::Send, Some("pauli".into()), hosts);
    v.from = "runs/2026-12-27/in.lmp runs/2026-12-27/data.lmp".into();
    v.to = "~/runs/".into();
    v.tool = "rsync".into();
    v.recent_remote = vec!["~/runs/".into(), "~/incoming/".into()];
    match state {
        "typing" => v.field = Field::To,
        "question" => {
            let next = Next::Replace { have: vec!["runs/".into(), "in.lmp".into()], of: 3 };
            v.question = crate::transfer::question(&next, "pauli:~/runs/", crate::transfer::Count::Files(14));
            let mut r = Row::new(1, Dir::Send, "pauli", &v.from, &v.to);
            r.state = State::Asking;
            r.started = Some(now);
            v.set_rows(vec![r]);
        }
        "running" => {
            let mut all = vec![running(1, now)];
            all.extend(finished(now));
            v.set_rows(all);
            v.field = Field::List;
        }
        _ => {}
    }
    v
}

fn transfer_scene(t: &Theme, g: Greys, state: &str, cols: u16) -> Snapshot {
    let rows_n = 20u16;
    let now = Instant::now();
    let view = if state == "list" {
        let mut all = vec![running(1, now)];
        all.extend(finished(now));
        TransferView::list_only(all)
    } else {
        form(now, state)
    };
    let s = screen_in(t, cols, rows_n, &["$ ", ""], Some((2, 0)));
    Compose {
        cols,
        rows: rows_n,
        settings: Some((view.draw_at(cols as usize, rows_n as usize, g, now), None)),
        ..compose(&s, &t.palette)
    }
    .build()
}

fn hosts_scene(t: &Theme, g: Greys, cols: u16) -> Snapshot {
    let rows_n = 16u16;
    let view = super::hosts_sample();
    let s = screen_in(t, cols, rows_n, &["$ ", ""], Some((2, 0)));
    Compose {
        cols,
        rows: rows_n,
        settings: Some((view.draw(cols as usize, rows_n as usize, g), None)),
        ..compose(&s, &t.palette)
    }
    .build()
}

pub fn scenes() -> Vec<(&'static str, Snapshot)> {
    let t = Theme::default();
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let mut out = vec![
        ("dv-sidebar-wide", sidebar_scene(&t, g, WIDE, true)),
        ("dv-sidebar-short", sidebar_scene(&t, g, SHORT, true)),
        ("dv-sidebar-shorter", sidebar_scene(&t, g, SHORTER, true)),
        ("dv-sidebar-wide-color", sidebar_scene(&t, g, WIDE, false)),
    ];
    out.extend(STATES.iter().map(|&(name, state)| (name, transfer_scene(&t, g, state, 100))));
    out.push(("dv-transfer-running-narrow", transfer_scene(&t, g, "running", 64)));
    out.push(("dv-hosts-wide", hosts_scene(&t, g, 110)));
    out.push(("dv-hosts-narrow", hosts_scene(&t, g, 64)));
    out
}

pub(super) fn dump(dir: &Path) -> usize {
    let Ok(fonts) = Fonts::load(Some(FONT)) else { return 0 };
    let mut painter = Painter::new(fonts, PX);
    let mut n = 0;
    for (theme_name, slug) in THEMES {
        let t = Theme::builtin(theme_name).expect("built in");
        let g = Greys::new(t.foreground, t.background, &t.palette);
        painter.set_look(Look::of(&t));
        let mut shot = |name: String, snap: Snapshot| {
            save(dir, &name, &mut painter, &snap);
            n += 1;
        };
        for (colors, grey) in [("color", false), ("grey", true)] {
            for (size, dims) in [("wide", WIDE), ("short", SHORT), ("shorter", SHORTER)] {
                shot(format!("dv-sidebar-{size}-{colors}-{slug}"), sidebar_scene(&t, g, dims, grey));
            }
        }
        for (name, state) in STATES {
            shot(format!("{name}-{slug}"), transfer_scene(&t, g, state, 100));
        }
        shot(format!("dv-transfer-running-narrow-{slug}"), transfer_scene(&t, g, "running", 64));
        shot(format!("dv-hosts-wide-{slug}"), hosts_scene(&t, g, 110));
        shot(format!("dv-hosts-narrow-{slug}"), hosts_scene(&t, g, 64));
    }
    n
}

#[test]
#[ignore]
fn update_devices_dumps() {
    let Some(dir) = std::env::var_os("HAETTY_LOOK_DIR").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let n = dump(&dir);
    eprintln!("devices look: {n} pictures in {}", dir.display());
}
