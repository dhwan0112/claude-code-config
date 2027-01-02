use std::path::PathBuf;

use super::*;
use crate::outer_layout::panel_rows;
use crate::paneldraw::{self, Spec};
use crate::paneltail::{Tail, READ_CAP};
use crate::paneltext::{self, FileText, Problem};
use crate::panelusage::Rings;
use crate::panelview::{PersonAction, TabFold, UserFile};
use crate::workflowgraph;
use haetty_proto::wire::LogEvent;

const SIDEBAR: u16 = 42;
const WINDOW: u16 = 140;
const LINES: [&str; 5] = ["$ cargo test", "   Compiling haetty v0.1.0", "    Finished test profile", "", "$ "];

const THEMES: [&str; 3] = ["", "haetty classic", "IBM 5153 CGA (Black)"];

fn json(parts: &[&str]) -> String {
    format!("{}\n", parts.join(""))
}

fn tool(id: &str, name: &str, input: &str) -> String {
    json(&[
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":""#,
        id,
        r#"","name":""#,
        name,
        r#"","input":"#,
        input,
        "}]}}",
    ])
}

fn result(id: &str, text: &str) -> String {
    json(&[
        r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":""#,
        id,
        r#"","content":""#,
        text,
        r#""}]}}"#,
    ])
}

fn create(n: u32, subject: &str) -> String {
    let id = format!("c{n}");
    let input = format!(r#"{{"subject":"{subject}","description":"","activeForm":"{subject}"}}"#);
    tool(&id, "TaskCreate", &input) + &result(&id, &format!("Task #{n} created successfully: {subject}"))
}

fn update(n: u32, id: u32, fields: &str) -> String {
    let key = format!("u{n}");
    tool(&key, "TaskUpdate", &format!(r#"{{"taskId":"{id}",{fields}}}"#)) + &result(&key, "Updated")
}

fn workflow_transcript() -> String {
    let mut t = json(&[r#"{"type":"user","message":{"role":"user","content":"Ship the layout design"}}"#]);
    t += &json(&[r#"{"type":"ai-title","aiTitle":"Ship the layout design"}"#]);
    for (n, subject) in [
        (1, "Read the layout code"),
        (2, "Write design/21"),
        (3, "Check the docs"),
        (4, "Answer the questions"),
        (5, "Build LY1"),
    ] {
        t += &create(n, subject);
    }
    t += &update(1, 1, r#""status":"completed""#);
    t += &update(2, 2, r#""status":"in_progress""#);
    t += &update(3, 3, r#""addBlockedBy":["2"]"#);
    t += &update(4, 4, r#""addBlockedBy":["1"]"#);
    t += &update(5, 5, r#""addBlockedBy":["3","4"]"#);
    t
}

fn todo_transcript() -> String {
    let items = [
        ("Read outer_layout.rs and sidebar.rs", "completed"),
        ("List the scenes and their sizes", "completed"),
        ("Render the git strip", "in_progress"),
        ("Render the panel views", "pending"),
        ("Look at every PNG", "pending"),
        ("Run fmt and clippy for the crate", "pending"),
    ];
    let list: Vec<String> =
        items.iter().map(|(c, s)| format!(r#"{{"content":"{c}","status":"{s}","activeForm":"{c}"}}"#)).collect();
    tool("t1", "TodoWrite", &format!(r#"{{"todos":[{}]}}"#, list.join(",")))
}

fn read(name: &str, text: &str) -> Option<crate::paneltail::Snap> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = haetty_testkit::run_dir(&format!("reftest-panel-{n}-{name}")).join("proj");
    std::fs::create_dir_all(&dir).ok()?;
    let path: PathBuf = dir.join("s1.jsonl");
    std::fs::write(&path, text).ok()?;
    let mut tail = Tail::new(path);
    Some(tail.step(READ_CAP, false).0)
}

fn log() -> Vec<LogEvent> {
    let at = |ms: u64, kind: &str| LogEvent {
        seq: 0,
        ms: NOW_MS - ms,
        kind: kind.into(),
        session: Default::default(),
        fields: vec![],
    };
    vec![at(90_000, "claude_started"), at(40_000, "compact"), at(8_000, "turn_end")]
}

const PROGRAM_CONFIG: &[(&str, &str)] = &[
    ("panel-view.video.kind", "program"),
    ("panel-view.video.command", "testpicture 30"),
    ("panel-view.video.fps", "30"),
    ("panel-view.video.title", "Video"),
];

const FAULTY_CONFIG: &[(&str, &str)] =
    &[("panel-view.workflow.fps", "x"), ("panel-view.workflow.hidden", "maybe"), ("panel-view.workflow.size", "3")];

const USAGE_CONFIG: &[(&str, &str)] = &[("panel-view.usage.kind", "usage"), ("panel-view.usage.title", "Usage")];

const TAIL_CONFIG: &[(&str, &str)] = &[
    ("panel-view.log.kind", "tail"),
    ("panel-view.log.file", "~/work/test.log"),
    ("panel-view.log.title", "Test log"),
];

const TAIL_LINES: usize = crate::panelview::TAIL_LINES as usize;
const TAIL_READ_MS: u64 = 50_520_000;
const TAIL_FILE: &str = "running 12 tests\ntest config::reads_the_file ... \u{1b}[32mok\u{1b}[0m\ntest config::refuses_a_folder ... ok\ntest panel::opens_at_the_end ... ok\ntest panel::keeps_its_height ... \u{1b}[31mFAILED\u{1b}[0m\n\nfailures:\n    panel::keeps_its_height\n\ntest result: FAILED. 3 passed; 1 failed; 0 ignored\n\nerror: test failed, to rerun pass `-p haetty-gui`\nexit 101\n";
const NOTES_CONFIG: &[(&str, &str)] =
    &[("panel-view.plan.kind", "notes"), ("panel-view.plan.file", "~/work/plan.md"), ("panel-view.plan.title", "Plan")];

const NOTES_FILE: &str = "# Release notes\n- [x] Read the design\n- [ ] Check the frames\n\n## Order\n- parser, then layout\n  - tests first\n* see [the plan](plan.md)\n\n> keep it small\n```\ncargo test -p layout\n```\n";
const NOTES_LONG_FILE: &str = "# What the next release needs\nThe panel shows a file of yours as it is written, and every long line continues on the next row.\n\n- A list item that is longer than the panel continues under its own text.\n- [x] A finished item is dim, also on its second row.\n> A quote keeps its place and is dim.\n";
const DIAGRAM_FILE: &str = "┌──────────┐   ┌──────────┐\n│  parse   ├───┤  layout  │\n└────┬─────┘   └────┬─────┘\n     │              │\n┌────┴─────┐   ┌────┴─────┐\n│  strip   │   │  panel   │\n└──────────┘   └──────────┘\n\nwide lines are cut at the panel's edge, never wrapped\n";
const TODO_FILE: &str = "# Plan for the week\n- [x] Read the design\n- [x] Write the reader\n- [ ] Check the frames\n- [ ] Ask about the colours\n\nNotes stay as they are\n- [x] Run fmt\n- [ ] Run clippy\n";

struct ProgShot {
    step: Option<u32>,
    notice: Option<&'static str>,
    dimmed: bool,
}

struct Shot {
    rows: u16,
    view: &'static str,
    fold: PersonAction,
    transcript: String,
    config: &'static [(&'static str, &'static str)],
    file: Option<FileText>,
    selected: Option<usize>,
    prog: Option<ProgShot>,
    usage: Option<(ClaudeInfo, Rings)>,
}

fn usage_shot(now: Option<[f32; 2]>) -> Shot {
    let limit = |name: &str, used_pct, resets_at| Limit { name: name.into(), used_pct, resets_at: Some(resets_at) };
    let info = |five, seven, context, cost| ClaudeInfo {
        limits: vec![limit("five_hour", five, 1_793_890_800), limit("seven_day", seven, 1_794_290_800)],
        context_pct: Some(context),
        cost_usd: Some(cost),
        ..claude_info()
    };
    let mut rings = Rings::default();
    let none = ClaudeInfo { limits: vec![], context_pct: None, cost_usd: None, ..claude_info() };
    let shown = now.map_or(none, |[five, context]| {
        for i in 0..=40u8 {
            let k = f32::from(i) / 40.0;
            let compacted = if i < 24 { k / 0.6 * 0.94 } else { 0.2 + (k - 0.6) / 0.4 * 0.8 };
            let past = info(five * (0.3 + 0.7 * k), 31.0 * (0.85 + 0.15 * k), context * compacted, 4.2 * f64::from(k));
            rings.offer(&past, true);
        }
        info(five, 31.0, context, 4.2)
    });
    let base = shot(30, "usage", PersonAction::Unfold, String::new());
    Shot { config: USAGE_CONFIG, usage: Some((shown, rings)), ..base }
}

fn tail_shot(file: FileText) -> Shot {
    Shot { config: TAIL_CONFIG, file: Some(file), ..shot(30, "log", PersonAction::Unfold, String::new()) }
}

fn notes_shot(text: &str) -> Shot {
    let mut notes = crate::panelnotes::Notes::of(&paneltext::lines(text));
    notes.lay(paneldraw::text_cols(SIDEBAR as usize), true);
    let base = shot(30, "plan", PersonAction::Unfold, String::new());
    Shot { config: NOTES_CONFIG, file: Some(FileText::Notes(notes)), ..base }
}

fn side(t: &Theme, shot: &Shot, info: &ClaudeInfo) -> Option<Vec<Vec<Cell>>> {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let registry = crate::panelview::parse(&UserFile::of(shot.config));
    let mut panel = crate::panelview::Panel::new(&registry);
    let tab = TabFold::default();
    panel.act(&tab, &registry, PersonAction::Select(shot.view.into())).ok()?;
    panel.act(&tab, &registry, PersonAction::Unfold).ok()?;
    panel.act(&tab, &registry, shot.fold.clone()).ok()?;
    let snap = read(shot.view, &shot.transcript)?;
    let folded = panel.folded(&tab, &registry) != Some(false);
    let n = panel_rows(shot.rows, panel.rows(), folded) as usize;
    let top_h = (shot.rows as usize).saturating_sub(n + 1);
    let log = log();
    let m = crate::sidebar::Model {
        claude: Some(info),
        program: None,
        folder: "~/work".into(),
        root: "/work".into(),
        branch: Some("main".into()),
        git: None,
        workers: &[],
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
        processes: None,
    };
    let w = SIDEBAR as usize;
    let (top, hits) = crate::sidebar::draw(&m, w, top_h, g);
    let view = panel.current(&registry)?;
    let hint = if folded { "Ctrl+Shift+H" } else { "Ctrl+Shift+J" };
    let picture = shot.prog.as_ref().and_then(|p| p.step).map(|step| {
        let lines = haetty_testkit::picture::frame(u32::from(SIDEBAR) - 3, u32::from(n as u16) - 1, step);
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        screen_in(t, SIDEBAR - 3, n as u16 - 1, &refs, None)
    });
    let prog = shot.prog.as_ref().map(|p| paneldraw::ProgDraw {
        screen: picture.as_ref(),
        notice: p.notice.map(str::to_string),
        dimmed: p.dimmed,
    });
    let spec = Spec {
        view,
        data: Some(&snap),
        goal: snap.workflow.goal.as_ref().map(|x| x.text.as_str()),
        remote: false,
        folded,
        hint,
        selected: shot.selected,
        mark: None,
        file: shot.file.as_ref(),
        read_ms: TAIL_READ_MS,
        scroll: 0,
        prog,
        usage: shot.usage.as_ref().map(|(_, rings)| (info, Some(rings))),
    };
    let rows = paneldraw::rows(&spec, w, n, g);
    Some(paneldraw::assemble(top, hits, Some(rows), w, g).0)
}

fn build(t: &Theme, shot: &Shot) -> Option<Snapshot> {
    let info = shot.usage.as_ref().map_or_else(claude_info, |(info, _)| info.clone());
    let rows = side(t, shot, &info)?;
    let chat = WINDOW - SIDEBAR;
    let screen = screen_in(t, chat, shot.rows, &LINES, Some((2, 4)));
    Some(Compose { cols: WINDOW, rows: shot.rows, panel: Some(rows), ..compose(&screen, &t.palette) }.build())
}

const NAMES: [[&str; 3]; 17] = [
    ["layout-panel-workflow", "layout-panel-workflow-haetty-classic", "layout-panel-workflow-ibm-5153-cga-black"],
    ["layout-panel-todo", "layout-panel-todo-haetty-classic", "layout-panel-todo-ibm-5153-cga-black"],
    ["layout-panel-folded", "layout-panel-folded-haetty-classic", "layout-panel-folded-ibm-5153-cga-black"],
    ["layout-panel-short", "layout-panel-short-haetty-classic", "layout-panel-short-ibm-5153-cga-black"],
    ["layout-panel-diagram", "layout-panel-diagram-haetty-classic", "layout-panel-diagram-ibm-5153-cga-black"],
    ["layout-panel-todo-file", "layout-panel-todo-file-haetty-classic", "layout-panel-todo-file-ibm-5153-cga-black"],
    ["layout-panel-program", "layout-panel-program-haetty-classic", "layout-panel-program-ibm-5153-cga-black"],
    [
        "layout-panel-program-confirm",
        "layout-panel-program-confirm-haetty-classic",
        "layout-panel-program-confirm-ibm-5153-cga-black",
    ],
    ["panel-view-error", "panel-view-error-haetty-classic", "panel-view-error-ibm-5153-cga-black"],
    ["panel-usage", "panel-usage-haetty-classic", "panel-usage-ibm-5153-cga-black"],
    ["panel-usage-80", "panel-usage-80-haetty-classic", "panel-usage-80-ibm-5153-cga-black"],
    ["panel-usage-none", "panel-usage-none-haetty-classic", "panel-usage-none-ibm-5153-cga-black"],
    ["panel-tail", "panel-tail-haetty-classic", "panel-tail-ibm-5153-cga-black"],
    ["panel-tail-empty", "panel-tail-empty-haetty-classic", "panel-tail-empty-ibm-5153-cga-black"],
    ["panel-file-missing", "panel-file-missing-haetty-classic", "panel-file-missing-ibm-5153-cga-black"],
    ["panel-notes", "panel-notes-haetty-classic", "panel-notes-ibm-5153-cga-black"],
    ["panel-notes-wrapped", "panel-notes-wrapped-haetty-classic", "panel-notes-wrapped-ibm-5153-cga-black"],
];
const GRAPH_NAMES: [&str; 3] = ["layout-graph", "layout-graph-haetty-classic", "layout-graph-ibm-5153-cga-black"];

fn graph(t: &Theme) -> Option<Snapshot> {
    let info = claude_info();
    let shot = Shot { selected: Some(3), ..shot(30, "workflow", PersonAction::Unfold, workflow_transcript()) };
    let rows = side(t, &shot, &info)?;
    let mut snap = read("graph", &shot.transcript)?;
    let step = snap.workflow.steps.get_mut(1)?;
    step.agent = Some("agent1".into());
    step.inferred = true;
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let chat = WINDOW - SIDEBAR;
    let goal = snap.workflow.goal.as_ref().map(|x| x.text.as_str());
    let drawn = workflowgraph::draw(&snap.workflow, goal, Some(1), 0, chat as usize, shot.rows as usize, g);
    let screen = screen_in(t, chat, shot.rows, &LINES, Some((2, 4)));
    Some(
        Compose {
            cols: WINDOW,
            rows: shot.rows,
            panel: Some(rows),
            settings: Some((drawn, None)),
            ..compose(&screen, &t.palette)
        }
        .build(),
    )
}

fn shot(rows: u16, view: &'static str, fold: PersonAction, transcript: String) -> Shot {
    Shot { rows, view, fold, transcript, config: &[], file: None, selected: None, prog: None, usage: None }
}

pub fn scenes() -> Vec<(&'static str, Snapshot)> {
    let shots = [
        shot(30, "workflow", PersonAction::Unfold, workflow_transcript()),
        shot(30, "todo", PersonAction::Unfold, todo_transcript()),
        shot(30, "workflow", PersonAction::Fold, workflow_transcript()),
        shot(16, "workflow", PersonAction::Unfold, workflow_transcript()),
        Shot {
            config: &[("panel-view.diagram.file", "~/notes/flow.txt")],
            file: Some(paneltext::from_bytes(DIAGRAM_FILE.as_bytes())),
            ..shot(30, "diagram", PersonAction::Unfold, String::new())
        },
        Shot {
            config: &[("panel-view.todo.file", "~/notes/plan.txt")],
            file: Some(paneltext::from_bytes(TODO_FILE.as_bytes())),
            ..shot(30, "todo", PersonAction::Unfold, String::new())
        },
        Shot {
            config: PROGRAM_CONFIG,
            prog: Some(ProgShot { step: Some(25), notice: None, dimmed: false }),
            ..shot(30, "video", PersonAction::Unfold, String::new())
        },
        Shot {
            config: PROGRAM_CONFIG,
            prog: Some(ProgShot { step: None, notice: Some("run: testpicture 30 · Enter"), dimmed: false }),
            ..shot(30, "video", PersonAction::Unfold, String::new())
        },
        Shot { config: FAULTY_CONFIG, ..shot(30, "workflow", PersonAction::Unfold, workflow_transcript()) },
        usage_shot(Some([46.0, 62.0])),
        usage_shot(Some([83.0, 96.0])),
        usage_shot(None),
        tail_shot(FileText::Lines(paneltext::tail_from_bytes(TAIL_FILE.as_bytes(), false, TAIL_LINES))),
        tail_shot(FileText::Lines(vec![])),
        tail_shot(FileText::Problem(Problem::Missing)),
        notes_shot(NOTES_FILE),
        notes_shot(NOTES_LONG_FILE),
    ];
    let default = theme();
    let mut out = vec![];
    for (k, theme_name) in THEMES.iter().enumerate() {
        let named;
        let th = if k == 0 {
            &default
        } else {
            named = Theme::builtin(theme_name).expect("built in");
            if named == default {
                continue;
            }
            &named
        };
        for (names, shot) in NAMES.iter().zip(&shots) {
            if let Some(snap) = build(th, shot) {
                out.push((names[k], snap));
            }
        }
        if let Some(snap) = graph(th) {
            out.push((GRAPH_NAMES[k], snap));
        }
    }
    out
}
