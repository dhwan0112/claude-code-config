use haetty_core::{Cell, Rgb};
use haetty_proto::wire::{Attention, ClaudeInfo, LogEvent, Worker};

use crate::app::app_tabat::WorkerAt;
use crate::ui::{blank, fit, fit_left, put, width, Greys};

#[path = "sidebar_devices.rs"]
mod devices;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Agents,
    Files,
    Workers,
    Lessons,
    Tools,
    Log,
    Devices,
}

impl Section {
    pub const ALL: [Section; 7] = [
        Section::Agents,
        Section::Files,
        Section::Workers,
        Section::Lessons,
        Section::Tools,
        Section::Log,
        Section::Devices,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Section::Agents => "agents",
            Section::Files => "files",
            Section::Workers => "workers",
            Section::Lessons => "lessons",
            Section::Tools => "tools",
            Section::Log => "log",
            Section::Devices => "devices",
        }
    }

    pub fn parse(s: &str) -> Option<Section> {
        Section::ALL.into_iter().find(|x| x.name() == s.trim())
    }

    fn title(self) -> &'static str {
        match self {
            Section::Agents => "Agents",
            Section::Files => "Files",
            Section::Workers => "Workers",
            Section::Lessons => "Lessons",
            Section::Tools => "Tools",
            Section::Log => "Log",
            Section::Devices => "Devices",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    Fold(Section),
    Agent(String),
    Worker(WorkerAt),
    File(String),
    Answer(String),
    Note,
    Lessons,
    Summary(String),
    Device(String),
    Sessions,
    Connections,
    Processes,
    Panel,
    Step(String),
}

#[derive(Clone, Debug, Default)]
pub struct WorkerRow {
    pub text: String,
    pub agents: usize,
    pub session: String,
    pub blockers: Option<String>,
    pub next: Option<String>,
    pub tokens: Option<String>,
    pub question: Option<String>,
    pub summary: Option<String>,
    pub host: Option<String>,
    pub at: Option<String>,
    pub held: Option<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LessonsModel {
    pub summary: String,
    pub waiting: Vec<String>,
    pub reasons: Vec<(String, String)>,
}

pub use haetty_proto::query::GitSummary;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ProgramFields<'a> {
    pub model: Option<&'a str>,
    pub mode: Option<&'a str>,
    pub commands: &'a [String],
    pub files: &'a [String],
}

impl ProgramFields<'_> {
    pub fn is_empty(&self) -> bool {
        self.model.is_none() && self.mode.is_none() && self.commands.is_empty() && self.files.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramLead<'a> {
    pub header: &'a str,
    pub attention: Attention,
    pub fields: ProgramFields<'a>,
    pub messages: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Fold {
    tab: Option<crate::panes::TabId>,
    folded: bool,
}

impl Fold {
    pub fn folded(&self) -> bool {
        self.folded
    }

    pub fn is_new(&self, active: crate::panes::TabId) -> bool {
        self.tab != Some(active)
    }

    pub fn forget(&mut self) {
        self.tab = None;
    }

    pub fn settle(&mut self, on: bool, active: crate::panes::TabId, empty: impl FnOnce() -> bool) -> bool {
        if self.tab != Some(active) {
            self.tab = Some(active);
            self.folded = on && empty();
        }
        if !on {
            self.folded = false;
        }
        self.folded
    }
}

pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        s if s >= 3600 => format!("{}h {:02}m", s / 3600, s % 3600 / 60),
        s if s >= 60 => format!("{}m {:02}s", s / 60, s % 60),
        s => format!("{s}s"),
    }
}

const PAST_THE_PROXY: &str = "PATH, an absolute path or an alias";
const SWITCHED_OFF: &str = "claude-integration is off";

pub fn why_unintegrated(outside: bool, integration: bool) -> Option<&'static str> {
    outside.then_some(if integration { PAST_THE_PROXY } else { SWITCHED_OFF })
}

pub struct Model<'a> {
    pub claude: Option<&'a ClaudeInfo>,
    pub folder: String,
    pub root: String,
    pub branch: Option<String>,
    pub git: Option<&'a GitSummary>,
    pub workers: &'a [WorkerRow],
    pub log: &'a [LogEvent],
    pub unintegrated: Option<&'a str>,
    pub bare: Option<&'a str>,
    pub proxy_missing: bool,
    pub folded: &'a [Section],
    pub hidden: &'a [Section],
    pub tokens: Option<&'a str>,
    pub now_ms: u64,
    pub lessons: Option<&'a LessonsModel>,
    pub tools: Option<&'a haetty_cc::toolset::Toolset>,
    pub mark: bool,
    pub selected: Option<usize>,
    pub keys: bool,
    pub host: Option<&'a str>,
    pub bridged: bool,
    pub status_only: bool,
    pub program: Option<ProgramLead<'a>>,
    pub processes: Option<(&'a str, Option<&'a str>)>,
}

pub fn docked_cols(window_cols: u16, min_cols: u16, width: u16, shown: bool) -> u16 {
    if shown && window_cols >= min_cols.max(width + 40) {
        width.min(window_cols.saturating_sub(40))
    } else {
        0
    }
}

pub fn narrow(window_cols: u16, min_cols: u16, width: u16, shown: bool) -> bool {
    shown && docked_cols(window_cols, min_cols, width, shown) == 0
}

pub const TAB_KINDS: [&str; 6] = ["claude", "agy", "opencode", "codex", "grok", "shell"];

pub fn tab_kind(program: Option<crate::programcolour::ProgramId>) -> usize {
    use crate::programcolour::ProgramId;
    match program {
        Some(ProgramId::Claude) => 0,
        Some(ProgramId::Agy) => 1,
        Some(ProgramId::OpenCode) => 2,
        Some(ProgramId::Codex) => 3,
        Some(ProgramId::Grok) => 4,
        None => 5,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TabSide {
    pub person: Option<bool>,
    pub off: bool,
    pub folded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Tab(Option<bool>),
    Window(bool),
}

impl TabSide {
    pub fn shown(self, window: bool, folded: bool) -> bool {
        self.person.unwrap_or(window && !self.off && !folded)
    }

    pub fn hidden_shown(self, window: bool, fold_on: bool) -> bool {
        self.shown(window, fold_on && self.folded)
    }

    pub fn arrive(&mut self, fold: &mut Fold, on: bool, tab: crate::panes::TabId, off: bool, empty: bool) -> bool {
        let new = fold.is_new(tab);
        if new {
            self.off = off;
        }
        let before = std::mem::replace(&mut self.folded, fold.settle(on, tab, || empty));
        new || before != self.folded
    }

    pub fn press(self, this_tab: bool, window: bool, folded: bool) -> Press {
        let want = !self.shown(window, folded);
        if this_tab || self.off || folded {
            let plain = TabSide { person: None, ..self }.shown(window, folded);
            Press::Tab((want != plain).then_some(want))
        } else {
            Press::Window(want)
        }
    }
}

pub const SHOWN_DONE: usize = 6;

pub fn short_model(m: &str) -> String {
    let m = m.strip_prefix("claude-").unwrap_or(m);
    m.split(['-', ' ', '[']).next().unwrap_or(m).to_ascii_lowercase()
}

pub fn age(ms: u64) -> String {
    let s = ms / 1000;
    match s {
        s if s >= 3600 => format!("{}h{:02}", s / 3600, s % 3600 / 60),
        s if s >= 60 => format!("{}m{:02}", s / 60, s % 60),
        s => format!("{s}s"),
    }
}

struct Out {
    rows: Vec<Vec<Cell>>,
    hits: Vec<(usize, Hit)>,
    y: usize,
    w: usize,
    g: Greys,
}

impl Out {
    fn room(&self) -> bool {
        self.y < self.rows.len()
    }

    fn line(&mut self, indent: usize, left: &[(&str, Rgb, bool)], right: Option<(&str, Rgb)>, hit: Option<Hit>) {
        if !self.room() {
            return;
        }
        let x0 = 2 + indent;
        let end = self.w.saturating_sub(1);
        let rw = right.map_or(0, |(t, _)| width(t) + 1);
        let row = &mut self.rows[self.y];
        let mut x = x0;
        for (t, c, b) in left {
            if x >= end.saturating_sub(rw) {
                break;
            }
            let t = fit(t, end.saturating_sub(rw).saturating_sub(x));
            x = put(row, x, &t, *c, self.g.bg, *b);
        }
        if let Some((t, c)) = right {
            let at = end.saturating_sub(width(t)).max(x + 1);
            put(row, at, t, c, self.g.bg, false);
        }
        if let Some(h) = hit {
            self.hits.push((self.y, h));
        }
        self.y += 1;
    }

    fn gap(&mut self) {
        if self.room() && self.y > 0 {
            self.y += 1;
        }
    }

    fn gap_for_title(&mut self) {
        if self.y + 1 < self.rows.len() {
            self.gap();
        }
    }
}

pub fn start(hits: &[(usize, Hit)]) -> usize {
    usize::from(hits.len() > 1 && matches!(hits.first(), Some((_, Hit::Sessions))))
}

#[cfg(test)]
pub fn draw(m: &Model, w: usize, h: usize, g: Greys) -> (Vec<Vec<Cell>>, Vec<(usize, Hit)>) {
    draw_with(m, &[], w, h, g)
}

pub fn draw_with(
    m: &Model,
    devices: &[crate::devices::Device],
    w: usize,
    h: usize,
    g: Greys,
) -> (Vec<Vec<Cell>>, Vec<(usize, Hit)>) {
    let mut rows = vec![vec![blank(g.normal, g.bg); w]; h];
    for r in rows.iter_mut() {
        if let Some(c) = r.first_mut() {
            *c = Cell { text: "│".into(), ..blank(g.bar, g.bg) };
        }
    }
    let mut o = Out { rows, hits: vec![], y: 0, w, g };
    if w < 12 || h == 0 {
        return (o.rows, o.hits);
    }
    let footer = usize::from(h >= 8) + usize::from(m.claude.is_some_and(|c| c.updated_ms > 0) && h >= 12);
    let body = h - footer;
    o.rows.truncate(body);
    match m.claude {
        Some(c) => lead(&mut o, c, m),
        None => shell_lead(&mut o, m),
    }
    let on = |s: Section| !m.hidden.contains(&s);
    let folded = |s: Section| m.folded.contains(&s);
    if let Some(c) = m.claude {
        if on(Section::Agents) {
            agents(&mut o, &c.workers, folded(Section::Agents), m.now_ms);
        }
        if on(Section::Files) && !c.files.is_empty() {
            o.gap_for_title();
            section_title(&mut o, Section::Files, &format!("{}", c.files.len()), folded(Section::Files));
            if !folded(Section::Files) {
                for f in &c.files {
                    file_row(&mut o, &f.path, &m.root, f.added, f.removed);
                }
            }
        }
    } else if let Some(gs) = m.git.filter(|gs| !gs.files.is_empty()) {
        if on(Section::Files) {
            o.gap_for_title();
            section_title(&mut o, Section::Files, &format!("{}", gs.files.len()), folded(Section::Files));
            if !folded(Section::Files) {
                for (p, a, r) in &gs.files {
                    file_row(&mut o, p, &gs.top, *a, *r);
                }
            }
        }
    }
    if on(Section::Workers) && !m.workers.is_empty() {
        o.gap_for_title();
        section_title(&mut o, Section::Workers, &format!("{} task(s)", m.workers.len()), folded(Section::Workers));
        if !folded(Section::Workers) {
            for wr in m.workers {
                let n = match (&wr.host, wr.agents) {
                    (Some(h), 0) => h.clone(),
                    (Some(h), a) => format!("{h} · {a} agents"),
                    (None, 0) => String::new(),
                    (None, a) => format!("{a} agents"),
                };
                let mut left = vec![(wr.text.as_str(), g.normal, false)];
                let title;
                if let Some((hint, name)) = &wr.held {
                    title = format!(" · {name}");
                    left.push((hint.as_str(), g.dim, false));
                    left.push((title.as_str(), g.normal, false));
                }
                o.line(
                    0,
                    &left,
                    Some((&n, g.dim)),
                    Some(Hit::Worker(WorkerAt::new(wr.at.clone(), wr.session.clone()))),
                );
                if let Some(q) = &wr.question {
                    let hit = Some(Hit::Answer(wr.session.clone()));
                    o.line(2, &[("asks", g.dim, false), (" ", g.dim, false), (q, g.normal, false)], None, hit);
                }
                for (k, v) in [("tokens", &wr.tokens), ("blockers", &wr.blockers), ("next", &wr.next)] {
                    if let Some(v) = v {
                        o.line(2, &[(k, g.dim, false), (" ", g.dim, false), (v, g.normal, false)], None, None);
                    }
                }
                if let Some(p) = &wr.summary {
                    let name = p.rsplit(['/', '\\']).next().unwrap_or(p);
                    let hit = Some(Hit::Summary(p.clone()));
                    o.line(2, &[("summary", g.dim, false), (" ", g.dim, false), (name, g.normal, false)], None, hit);
                }
            }
        }
    }
    if let Some(l) = m.lessons.filter(|_| on(Section::Lessons)) {
        o.gap_for_title();
        section_title(&mut o, Section::Lessons, &l.summary, folded(Section::Lessons));
        if !folded(Section::Lessons) {
            for group in &l.waiting {
                let hit = Some(Hit::Lessons);
                o.line(0, &[("encode: ", g.dim, false), (group, g.normal, false)], None, hit);
            }
            for (group, why) in &l.reasons {
                o.line(2, &[(group, g.dim, false), (" ", g.dim, false), (why, g.normal, false)], None, None);
            }
            o.line(0, &[("all lessons", g.dim, false)], None, Some(Hit::Lessons));
        }
    }
    if let Some(t) = m.tools.filter(|t| on(Section::Tools) && !tools_empty(t)) {
        o.gap_for_title();
        section_title(&mut o, Section::Tools, &tools_count(t), folded(Section::Tools));
        if !folded(Section::Tools) {
            for s in t.servers.iter().take(TOOLS_SHOWN) {
                o.line(0, &[(&s.name, g.normal, false)], Some((s.scope.name(), g.dim)), Some(Hit::Connections));
            }
            if t.servers.len() > TOOLS_SHOWN {
                let more = format!("+ {} more", t.servers.len() - TOOLS_SHOWN);
                o.line(0, &[(&more, g.dim, false)], None, Some(Hit::Connections));
            }
            o.line(0, &[("connections", g.dim, false)], None, Some(Hit::Connections));
        }
    }
    if let Some((count, ago)) = m.processes {
        o.gap();
        o.line(
            0,
            &[("processes", g.dim, false), ("  ", g.dim, false), (count, g.normal, false)],
            ago.map(|a| (a, g.dim)),
            Some(Hit::Processes),
        );
    }
    let shown = if on(Section::Devices) {
        crate::devices::fit(devices, body.saturating_sub(o.y), folded(Section::Devices))
    } else {
        crate::devices::Fit::Nothing
    };
    let body = body - shown.height();
    let lines: Vec<(String, String)> = m.log.iter().filter_map(|e| log_text(e, m.now_ms)).collect();
    if on(Section::Log) && !lines.is_empty() {
        let cramped = o.y + 3 >= body;
        o.gap_for_title();
        let count = if cramped { lines.len().to_string() } else { String::new() };
        section_title(&mut o, Section::Log, &count, folded(Section::Log));
        if !folded(Section::Log) {
            let room = body.saturating_sub(o.y);
            for (t, a) in lines.iter().skip(lines.len().saturating_sub(room)) {
                o.line(0, &[(t, g.normal, false)], Some((a, g.dim)), None);
            }
        }
    }
    devices::draw(&mut o, devices, &shown);
    let selected = m.selected.or(m.keys.then(|| start(&o.hits)));
    if let Some((y, hit)) = selected.and_then(|i| o.hits.get(i.min(o.hits.len().saturating_sub(1)))) {
        let row = &mut o.rows[*y];
        for c in row.iter_mut().skip(2 + usize::from(matches!(hit, Hit::Device(_)))) {
            if !c.text.is_empty() && c.text != " " {
                c.fg = Some(g.normal);
            }
        }
        if let Some(c) = row.get_mut(1) {
            *c = Cell { text: "›".into(), ..blank(g.normal, g.bg) };
        }
    }
    let mut rows = o.rows;
    let hits = o.hits;
    let mut foot = |text: &[(&str, Rgb)]| {
        let mut r = vec![blank(g.normal, g.bg); w];
        r[0] = Cell { text: "│".into(), ..blank(g.bar, g.bg) };
        let room = w.saturating_sub(4);
        let tail: usize = text.iter().skip(1).map(|(t, _)| width(t)).sum();
        let mut x = 2;
        for (n, (t, c)) in text.iter().enumerate() {
            let left = (2 + room).saturating_sub(x);
            let t = if n == 0 && text.len() > 1 { fit_left(t, room.saturating_sub(tail)) } else { fit_left(t, left) };
            x = put(&mut r, x, &t, *c, g.bg, false);
        }
        rows.push(r);
    };
    if footer >= 1 {
        let (parent, name) = match m.folder.rfind('/') {
            Some(i) if i + 1 < m.folder.len() => (&m.folder[..=i], &m.folder[i + 1..]),
            _ => ("", m.folder.as_str()),
        };
        let branch = m.branch.as_deref().map(|b| format!(":{b}")).unwrap_or_default();
        foot(&[(parent, g.dim), (name, g.normal), (&branch, g.dim)]);
    }
    if footer >= 2 {
        if let Some(c) = m.claude {
            foot(&[(&format!("updated {} ago", age(m.now_ms.saturating_sub(c.updated_ms))), g.dim)]);
        }
    }
    (rows, hits)
}

const TOOLS_SHOWN: usize = 4;

fn tools_empty(t: &haetty_cc::toolset::Toolset) -> bool {
    t.servers.is_empty() && t.skills + t.commands + t.agents + t.plugins == 0 && t.hooks.is_empty()
}

pub fn tools_count(t: &haetty_cc::toolset::Toolset) -> String {
    format!("{} MCP · {} skills", t.servers.len(), t.skills)
}

fn section_title(o: &mut Out, s: Section, count: &str, folded: bool) {
    let g = o.g;
    let mark = if folded { "▸ " } else { "" };
    o.line(
        0,
        &[(mark, g.dim, false), (s.title(), g.strong, true), ("  ", g.dim, false), (count, g.dim, false)],
        None,
        Some(Hit::Fold(s)),
    );
}

fn file_row(o: &mut Out, path: &str, root: &str, added: u64, removed: u64) {
    let g = o.g;
    let counts = format!("+{added} -{removed}");
    let room = o.w.saturating_sub(3 + width(&counts) + 1);
    let root = root.trim_end_matches(['/', '\\']);
    let shown = match path.strip_prefix(root) {
        Some(rest) if !root.is_empty() && rest.starts_with(['/', '\\']) => &rest[1..],
        _ => path,
    };
    let p = fit_left(shown, room);
    o.line(0, &[(&p, g.normal, false)], Some((&counts, g.dim)), Some(Hit::File(path.to_string())));
}

fn lead(o: &mut Out, c: &ClaudeInfo, m: &Model) {
    let g = o.g;
    let name = if c.name.is_empty() { "Claude Code" } else { &c.name };
    let via = if c.via_proxy { "  shell" } else { "" };
    let mode = if haetty_cc::launch::bypasses(&c.launch_args.0) { "  bypass permissions" } else { "" };
    let (mark, hit) = if m.mark { (Some(("✎", g.dim)), Some(Hit::Note)) } else { (None, Some(Hit::Sessions)) };
    o.line(0, &[(name, g.strong, true), (via, g.dim, false), (mode, g.dim, false)], mark, hit);
    let me: Vec<&str> = [c.model.as_str(), c.effort.as_str()].into_iter().filter(|s| !s.is_empty()).collect();
    if !me.is_empty() {
        o.line(0, &[(&me.join(" · "), g.dim, false)], None, None);
    }
    let kv = |o: &mut Out, k: &str, v: &str, col: Rgb| {
        o.line(0, &[(&format!("{k:<9}"), g.dim, false), (v, col, false)], None, None);
    };
    if let Some(p) = c.context_pct {
        let size = c.context_size.map(|s| format!(" of {}", crate::ui::human(s))).unwrap_or_default();
        kv(o, "context", &format!("{}{size}", crate::ui::pct(p).trim_start()), crate::ui::level_color(p, g));
    }
    for l in &c.limits {
        let name = match l.name.as_str() {
            "five_hour" => "5h limit".to_string(),
            "seven_day" => "7d limit".to_string(),
            other => other.replace('_', " "),
        };
        let reset = l.resets_at.map(|t| format!(" · {}", crate::ui::when(t))).unwrap_or_default();
        kv(
            o,
            &name,
            &format!("{}{reset}", crate::ui::pct(l.used_pct).trim_start()),
            crate::ui::level_color(l.used_pct, g),
        );
    }
    if let Some(cost) = c.cost_usd {
        let est = if c.limits.is_empty() { "" } else { " (API estimate)" };
        kv(o, "cost", &format!("${cost:.2}{est}"), g.normal);
    }
    if c.lines_added + c.lines_removed > 0 {
        kv(o, "lines", &format!("+{} -{}", c.lines_added, c.lines_removed), g.normal);
    }
    if let (Some(warm), hit) = (c.cache_warm, c.cache_hit_pct) {
        let hit = hit.map(|h| format!(" · hit {h:.0}%")).unwrap_or_default();
        kv(o, "cache", &format!("{}{hit}", if warm { "warm" } else { "cold" }), g.normal);
    }
    if let Some(t) = m.tokens {
        kv(o, "tokens", t, g.normal);
    }
    if let Some(t) = inbox(&c.messages) {
        kv(o, "messages", &t, g.normal);
    }
}

pub fn inbox(m: &haetty_proto::wire::MessageMarks) -> Option<String> {
    let from = |s: &str| if s.is_empty() { String::new() } else { format!(" · from {s}") };
    if !m.receive {
        return Some("stopped".into());
    }
    if m.asking {
        return Some("asked, waiting for the answer".into());
    }
    if m.queued > 0 {
        return Some(format!("{} waiting{}", m.queued, from(&m.last_from)));
    }
    (!m.last_from.is_empty()).then(|| format!("last from {}", m.last_from))
}

fn git_line(o: &mut Out, m: &Model) {
    let g = o.g;
    if let Some(gs) = m.git.filter(|gs| m.branch.is_some() || !gs.files.is_empty()) {
        let (a, r) = gs.files.iter().fold((0, 0), |(a, r), (_, x, y)| (a + x, r + y));
        let mut t = if gs.files.is_empty() {
            "no changes".to_string()
        } else {
            format!("{} changed +{a} -{r}", gs.files.len())
        };
        if gs.untracked > 0 {
            t.push_str(&format!(" · {} new", gs.untracked));
        }
        o.line(0, &[(&t, g.normal, false)], None, None);
    }
}

fn program_head(o: &mut Out, p: &ProgramLead) {
    let g = o.g;
    let color = match p.attention {
        Attention::Ask => g.ask,
        Attention::None => g.normal,
        Attention::Wait => g.dim,
    };
    o.line(0, &[(p.header, color, p.attention == Attention::Ask)], None, None);
    let f = &p.fields;
    let line = match (f.model, f.mode) {
        (Some(a), Some(b)) => Some(("model", format!("{a} · {b}"))),
        (Some(a), None) => Some(("model", a.to_string())),
        (None, Some(b)) => Some(("mode", b.to_string())),
        (None, None) => None,
    };
    if let Some((label, value)) = line {
        o.line(0, &[(label, g.dim, false), (" ", g.dim, false), (&value, g.normal, false)], None, None);
    }
    if let Some(t) = p.messages {
        o.line(0, &[("messages", g.dim, false), (" ", g.dim, false), (t, g.normal, false)], None, None);
    }
}

fn program_recent(o: &mut Out, f: &ProgramFields, root: &str) {
    let g = o.g;
    if !f.commands.is_empty() {
        o.gap();
        o.line(0, &[("commands", g.dim, false)], None, None);
        for c in f.commands.iter().take(PROGRAM_RECENT) {
            o.line(2, &[(c, g.normal, false)], None, None);
        }
    }
    if !f.files.is_empty() {
        o.gap();
        o.line(0, &[("files", g.dim, false)], None, None);
        let root = root.trim_end_matches(['/', '\\']);
        for p in f.files.iter().take(PROGRAM_RECENT) {
            let shown = match p.strip_prefix(root) {
                Some(rest) if !root.is_empty() && rest.starts_with(['/', '\\']) => &rest[1..],
                _ => p.as_str(),
            };
            let cut = fit_left(shown, o.w.saturating_sub(5));
            o.line(2, &[(&cut, g.normal, false)], None, None);
        }
    }
}

pub const PROGRAM_RECENT: usize = 5;

fn shell_lead(o: &mut Out, m: &Model) {
    let g = o.g;
    if let (Some(h), true) = (m.host, m.bridged) {
        o.line(0, &[(h, g.strong, true)], None, Some(Hit::Sessions));
        let name = m.folder.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(&m.folder);
        o.line(0, &[(name, g.dim, false)], None, None);
        if let Some(b) = &m.branch {
            o.line(0, &[(b, g.dim, false)], None, None);
        }
        git_line(o, m);
        return;
    }
    if let Some(h) = m.host {
        o.line(0, &[(h, g.strong, true)], None, Some(Hit::Sessions));
        o.line(0, &[("ssh", g.dim, false)], None, None);
        o.gap();
        let what = if m.status_only { "remote: OSC 7501 status" } else { "remote: no integration (P7)" };
        o.line(0, &[(what, g.dim, false)], None, None);
        return;
    }
    let name = m.folder.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(&m.folder);
    o.line(0, &[(name, g.strong, true)], None, Some(Hit::Sessions));
    if let Some(p) = &m.program {
        program_head(o, p);
    }
    if let Some(b) = &m.branch {
        o.line(0, &[(b, g.dim, false)], None, None);
    }
    git_line(o, m);
    if let Some(p) = &m.program {
        program_recent(o, &p.fields, &m.root);
    }
    if let Some(why) = m.unintegrated {
        o.gap();
        o.line(0, &[("claude is running without", g.normal, false)], None, None);
        o.line(0, &[("haetty's integration", g.normal, false)], None, None);
        o.line(0, &[(why, g.dim, false)], None, None);
    } else if let Some(verb) = m.bare {
        o.gap();
        o.line(0, &[(&format!("claude {verb}:"), g.dim, false)], None, None);
        o.line(0, &[("haetty's integration is left", g.dim, false)], None, None);
        o.line(0, &[("out for this command", g.dim, false)], None, None);
    }
    if m.proxy_missing {
        o.gap();
        o.line(0, &[("claude: haetty-headless.exe is missing", g.dim, false)], None, None);
    }
}

fn agents(o: &mut Out, w: &[Worker], folded: bool, now_ms: u64) {
    let g = o.g;
    let tree = haetty_cc::agents::tree(w);
    let running: Vec<&Worker> = tree.iter().copied().filter(|a| a.ended_ms.is_none()).collect();
    let done: Vec<&Worker> = tree.iter().copied().filter(|a| a.ended_ms.is_some()).collect();
    if running.is_empty() && done.is_empty() {
        return;
    }
    o.gap_for_title();
    let mut counts = format!("{} running", running.len());
    let failed = done.iter().filter(|a| a.failed).count();
    counts.push_str(&format!(" · {} done", done.len() - failed));
    if failed > 0 {
        counts.push_str(&format!(" · {failed} failed"));
    }
    section_title(o, Section::Agents, &counts, folded);
    if folded {
        return;
    }
    let mut newest: Vec<&Worker> = done.clone();
    newest.sort_by_key(|a| std::cmp::Reverse(a.ended_ms));
    let shown: Vec<&str> = newest.iter().take(SHOWN_DONE).map(|a| a.id.as_str()).collect();
    for a in running.iter().chain(done.iter().filter(|a| shown.contains(&a.id.as_str()))) {
        agent_row(o, a, now_ms);
    }
    if done.len() > SHOWN_DONE {
        o.line(2, &[(&format!("+ {} earlier", done.len() - SHOWN_DONE), g.dim, false)], None, None);
    }
    let _ = g;
}

fn agent_row(o: &mut Out, a: &Worker, now_ms: u64) {
    let g = o.g;
    let depth = a.depth.max(1) as usize - 1;
    let indent = depth.min(4) * 2;
    let tree = if depth > 0 { "└ " } else { "" };
    let (glyph, gc) = if a.asking {
        ("?", g.ask)
    } else if a.failed || a.status == "blocked" {
        ("✗", g.normal)
    } else if a.ended_ms.is_some() {
        ("✓", g.dim)
    } else if a.background {
        ("◌", g.normal)
    } else {
        ("●", g.normal)
    };
    let kind = if a.kind.is_empty() { "agent" } else { &a.kind };
    let model = short_model(&a.model);
    let elapsed = age(a.ended_ms.unwrap_or(now_ms).saturating_sub(a.started_ms));
    let mut tags = String::new();
    if a.fork && a.kind != "fork" {
        tags.push_str(" fork");
    }
    if a.worktree {
        tags.push_str(" wt");
    }
    let detail = if a.ended_ms.is_none() {
        match (a.tool.is_empty(), a.target.is_empty()) {
            (true, _) => a.description.clone(),
            (false, true) => a.tool.clone(),
            (false, false) => format!("{} {}", a.tool, a.target),
        }
    } else if !a.status.is_empty() {
        a.status.replace('_', " ")
    } else if a.calls > 0 {
        format!("{} calls", a.calls)
    } else {
        String::new()
    };
    let kc = if a.ended_ms.is_some() { g.dim } else { g.normal };
    let used = 2 + indent + width(tree) + 2 + width(kind) + 1 + width(&model) + width(&tags) + 1 + width(&elapsed) + 2;
    let room = o.w.saturating_sub(used + 1);
    let detail = if detail.is_empty() {
        detail
    } else if a.ended_ms.is_none() && !a.tool.is_empty() && !a.target.is_empty() && width(&detail) > room {
        format!(" {} {}", a.tool, fit_left(&a.target, room.saturating_sub(width(&a.tool) + 1)))
    } else {
        format!(" {}", fit_left(&detail, room))
    };
    o.line(
        indent,
        &[
            (tree, g.dim, false),
            (glyph, gc, false),
            (" ", g.normal, false),
            (kind, kc, false),
            (" ", g.dim, false),
            (&model, g.dim, false),
            (&tags, g.dim, false),
            (&detail, g.normal, false),
        ],
        Some((&elapsed, g.dim)),
        Some(Hit::Agent(a.id.clone())),
    );
}

fn log_text(e: &LogEvent, now_ms: u64) -> Option<(String, String)> {
    let f = |k: &str| e.fields.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str()).unwrap_or("");
    let t = match e.kind.as_str() {
        "agent_start" => format!("{} started", f("agent")),
        "agent_end" => format!("{} done", f("agent")),
        "edit" => format!("{} edit {}", f("agent"), f("file")),
        "ask" => format!("{} asks {}", f("agent"), f("tool")),
        "message_delivered" if !f("from").is_empty() => {
            let depth = f("depth").parse::<u8>().unwrap_or(1);
            let deep = if depth > 1 { format!(" · depth {depth}") } else { String::new() };
            format!("message from {} · {}{deep}", f("from"), f("size"))
        }
        "turn_end" => "turn ended".into(),
        "turn_failed" => "turn failed".into(),
        "compact" => "compacted".into(),
        "attention" if f("attention") == "None" && f("event") != "SessionStart" => return None,
        "claude_started" => "claude started".into(),
        "claude_ended" => "claude ended".into(),
        "lesson_caught" => format!("caught by {}", f("group")),
        "dispatch" => f("line").to_string(),
        _ => return None,
    };
    Some((t, age(now_ms.saturating_sub(e.ms))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::FileStat;

    const FG: Rgb = Rgb { r: 206, g: 206, b: 206 };
    const BG: Rgb = Rgb { r: 20, g: 20, b: 20 };

    fn greys() -> Greys {
        let mut p = [Rgb { r: 0, g: 0, b: 0 }; 16];
        p[1] = Rgb { r: 200, g: 0, b: 0 };
        p[2] = Rgb { r: 0, g: 200, b: 0 };
        p[3] = Rgb { r: 200, g: 120, b: 0 };
        p[9] = Rgb { r: 255, g: 60, b: 60 };
        Greys::new(FG, BG, &p)
    }

    fn text(rows: &[Vec<Cell>]) -> String {
        rows.iter()
            .map(|r| r.iter().map(|c| c.text.as_str()).collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn model<'a>(c: Option<&'a ClaudeInfo>, now: u64) -> Model<'a> {
        Model {
            claude: c,
            folder: "~/projects/demo".into(),
            root: "/home/u/projects/demo".into(),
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
            now_ms: now,
            selected: None,
            keys: false,
            host: None,
            bridged: false,
            status_only: false,
            program: None,
            processes: None,
        }
    }

    fn agent(id: &str, kind: &str, parent: &str, depth: u8, start: u64, end: Option<u64>) -> Worker {
        Worker {
            id: id.into(),
            kind: kind.into(),
            parent: parent.into(),
            depth,
            started_ms: start,
            ended_ms: end,
            model: "claude-haiku-5-5".into(),
            ..Default::default()
        }
    }

    fn info() -> ClaudeInfo {
        ClaudeInfo {
            name: "fix parser".into(),
            model: "Haiku 5.5".into(),
            effort: "medium".into(),
            context_pct: Some(34.0),
            context_size: Some(200_000),
            cost_usd: Some(1.23),
            workers: vec![
                Worker { tool: "Read".into(), target: "app.rs".into(), ..agent("a1", "Explore", "", 1, 0, None) },
                agent("a2", "general-purpose", "", 1, 0, None),
                Worker { background: true, ..agent("a3", "Explore", "a2", 2, 1000, None) },
                Worker { calls: 4, ..agent("a4", "Plan", "", 1, 0, Some(30_000)) },
                Worker { status: "blocked".into(), ..agent("a6", "Plan", "", 1, 0, Some(31_000)) },
            ],
            files: vec![FileStat {
                path: "/home/u/projects/demo/src/very/long/path/main.rs".into(),
                added: 12,
                removed: 3,
                edits: 2,
                at_ms: 1,
            }],
            updated_ms: 58_000,
            ..Default::default()
        }
    }

    #[test]
    fn a_program_tab_has_one_lead_line_with_an_accent_only_when_it_asks() {
        let g = greys();
        let lead = |line: &str, attention| {
            let mut m = model(None, 0);
            m.program = Some(ProgramLead { header: line, attention, fields: ProgramFields::default(), messages: None });
            let (rows, _) = draw(&m, 42, 20, g);
            let at = rows.iter().position(|r| r.iter().map(|c| c.text.as_str()).collect::<String>().contains(line));
            (
                text(&rows),
                at.map(|y| rows[y].iter().find(|c| c.text == line.chars().next().unwrap().to_string()).cloned()),
            )
        };
        let (shown, cell) = lead("codex · asks · hooks", Attention::Ask);
        assert!(shown.contains("codex · asks · hooks"), "{shown}");
        assert_eq!(cell.flatten().and_then(|c| c.fg), Some(g.ask));
        let (shown, cell) = lead("agy · waits · hooks", Attention::Wait);
        assert!(shown.contains("agy · waits · hooks"), "{shown}");
        assert_eq!(cell.flatten().and_then(|c| c.fg), Some(g.dim), "no accent on idle");
        let (_, cell) = lead("oc · working · osc", Attention::None);
        assert_eq!(cell.flatten().and_then(|c| c.fg), Some(g.normal));
        let (plain, _) = draw(&model(None, 0), 42, 20, g);
        assert!(!text(&plain).contains("hooks"), "{}", text(&plain));
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_program_tab_with_messages_gets_the_same_messages_line_after_its_lead() {
        let marks = |queued, last: &str| haetty_proto::wire::MessageMarks {
            queued,
            receive: true,
            asking: false,
            last_from: last.into(),
        };
        let shown = |t: Option<String>| {
            let mut m = model(None, 0);
            let fields = ProgramFields { mode: Some("plan"), ..ProgramFields::default() };
            let messages = t.as_deref();
            m.program =
                Some(ProgramLead { header: "agy · waits · 5s", attention: Attention::Wait, fields, messages });
            text(&draw(&m, 42, 20, greys()).0)
        };
        let with = shown(inbox(&marks(2, "t3")));
        let at = |w: &str| with.find(w).unwrap_or_else(|| panic!("{w} in {with}"));
        assert!(at("agy · waits") < at("mode plan") && at("mode plan") < at("messages 2 waiting · from t3"));
        assert!(!shown(inbox(&marks(0, ""))).contains("messages"), "no line without something to say");
    }

    fn program_text(header: &str, fields: ProgramFields, width: usize) -> String {
        let mut m = model(None, 0);
        m.program = Some(ProgramLead { header, attention: Attention::None, fields, messages: None });
        text(&draw(&m, width, 30, greys()).0)
    }

    #[test]
    fn a_program_tab_draws_the_header_the_model_line_the_recent_lines_and_the_git_line_in_that_order() {
        let commands = strings(&["cargo test -p haetty-gui", "git status"]);
        let files = strings(&["/home/u/projects/demo/src/a.rs", "/elsewhere/b.rs"]);
        let fields =
            ProgramFields { model: Some("gpt-5-codex"), mode: Some("acceptEdits"), commands: &commands, files: &files };
        let shown = program_text("codex · working · 2m 10s", fields, 42);
        let at = |needle: &str| {
            shown.lines().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle} in\n{shown}"))
        };
        assert!(at("demo") < at("codex · working · 2m 10s"));
        assert!(at("codex · working") < at("model gpt-5-codex · acceptEdits"));
        assert!(at("model gpt-5") < at("main"));
        assert!(at("main") < at("commands"));
        assert!(at("commands") < at("cargo test -p haetty-gui"));
        assert!(at("cargo test") < at("git status"), "newest first, in the order given");
        assert!(at("git status") < at("files"));
        assert!(shown.contains("src/a.rs") && !shown.contains("/home/u/projects/demo/src/a.rs"), "{shown}");
        assert!(shown.contains("/elsewhere/b.rs"), "a path outside the folder keeps its whole name");
    }

    #[test]
    fn a_field_without_data_is_not_drawn_and_not_even_its_label() {
        let shown = program_text("agy · waits · 5s", ProgramFields::default(), 42);
        for label in ["model", "mode", "commands", "files"] {
            assert!(!shown.contains(label), "{label} drawn without data:\n{shown}");
        }
        let commands = strings(&["ls"]);
        let only_commands = ProgramFields { commands: &commands, ..ProgramFields::default() };
        let shown = program_text("codex · waits · 5s", only_commands, 42);
        assert!(shown.contains("commands") && !shown.contains("files") && !shown.contains("model"), "{shown}");
        let mode_only = ProgramFields { mode: Some("default"), ..ProgramFields::default() };
        let shown = program_text("codex · waits · 5s", mode_only, 42);
        assert!(shown.contains("mode default") && !shown.contains("model"), "{shown}");
    }

    #[test]
    fn at_most_five_commands_and_five_files_are_drawn_and_a_long_one_is_cut_to_the_width() {
        let commands: Vec<String> = (0..8).map(|i| format!("command-{i} {}", "x".repeat(60))).collect();
        let files: Vec<String> = (0..8).map(|i| format!("/home/u/projects/demo/d/{i}-{}.rs", "y".repeat(40))).collect();
        let fields = ProgramFields { commands: &commands, files: &files, ..ProgramFields::default() };
        let shown = program_text("codex · working · 1s", fields, 30);
        assert_eq!(shown.matches("command-").count(), 5, "{shown}");
        assert!(!shown.contains("command-5"));
        assert_eq!(shown.matches(".rs").count(), 5, "{shown}");
        assert!(shown.lines().all(|l| l.chars().count() <= 30), "{shown}");
        assert!(shown.lines().any(|l| l.contains("command-0") && l.ends_with('…')), "{shown}");
    }

    #[test]
    fn the_clock_reads_seconds_then_minutes_with_seconds_then_hours() {
        assert_eq!(clock(0), "0s");
        assert_eq!(clock(59_999), "59s");
        assert_eq!(clock(130_000), "2m 10s");
        assert_eq!(clock(3_900_000), "1h 05m");
    }

    #[test]
    fn the_fold_is_decided_when_a_tab_becomes_active_and_never_by_what_happens_in_it() {
        let mut f = Fold::default();
        assert!(f.settle(true, 1, || true), "an empty program tab folds when it becomes active");
        for empty in [false, true, false, false] {
            assert!(f.settle(true, 1, || empty), "an event in the active tab never unfolds it");
        }
        assert!(!f.settle(true, 2, || false), "a tab with a field shows its sidebar");
        for empty in [true, true, false] {
            assert!(!f.settle(true, 2, || empty), "and an event in it never folds it");
        }
        assert!(f.settle(true, 3, || true));
        assert!(!f.settle(true, 2, || false), "switching back decides again");
        let mut asked = false;
        f.settle(true, 2, || {
            asked = true;
            true
        });
        assert!(!asked, "an unchanged tab is not even asked");
    }

    #[test]
    fn the_fold_never_happens_while_the_setting_is_off_and_a_change_of_the_setting_is_decided_afresh() {
        let mut f = Fold::default();
        for tab in [1, 2, 1] {
            assert!(!f.settle(false, tab, || true), "off: nothing folds");
        }
        assert!(!f.settle(true, 1, || true), "the same tab stays as it was until the person acts");
        f.forget();
        assert!(f.settle(true, 1, || true));
        assert!(!f.settle(false, 1, || true), "turned off, it unfolds at once");
    }

    #[test]
    fn the_keyboard_selection_is_a_mark_and_the_normal_grey() {
        let i = info();
        let g = greys();
        let (plain, hits) = draw(&model(Some(&i), 62_000), 42, 30, g);
        let k = hits.iter().position(|(_, h)| matches!(h, Hit::Fold(Section::Files))).unwrap();
        let (rows, _) = draw(&Model { selected: Some(k), ..model(Some(&i), 62_000) }, 42, 30, g);
        let y = hits[k].0;
        assert_eq!(rows[y][1].text, "›");
        let title: Vec<_> = rows[y].iter().skip(2).filter(|c| !c.text.trim().is_empty()).collect();
        assert!(title.iter().all(|c| c.fg == Some(g.normal)), "the title in the normal grey, not the strong one");
        assert!(rows.iter().flatten().all(|c| c.flags.0 & haetty_core::CellFlags::UNDERLINE == 0), "no underline");
        for (n, (a, b)) in plain.iter().zip(&rows).enumerate().filter(|(n, _)| *n != y) {
            assert!(a.iter().zip(b).all(|(x, z)| x.text == z.text && x.fg == z.fg), "row {n} unchanged");
        }
        let (rows, _) = draw(&Model { selected: Some(999), ..model(Some(&i), 62_000) }, 42, 30, g);
        assert_eq!(rows[hits.last().unwrap().0][1].text, "›", "a selection past the end marks the last row");
    }

    #[test]
    fn the_keyboard_starts_below_the_sessions_line() {
        let i = info();
        let g = greys();
        let (_, hits) = draw(&model(Some(&i), 62_000), 42, 30, g);
        assert!(matches!(hits[0].1, Hit::Sessions));
        assert_eq!(start(&hits), 1);
        let (rows, _) = draw(&Model { keys: true, ..model(Some(&i), 62_000) }, 42, 30, g);
        assert_eq!(rows[hits[1].0][1].text, "›");
        assert_ne!(rows[hits[0].0][1].text, "›");
        assert_eq!(start(&hits[..1]), 0, "the top line alone is selected");
        let (rows, _) = draw(&Model { mark: true, keys: true, ..model(Some(&i), 62_000) }, 42, 30, g);
        assert_eq!(rows[0][1].text, "›", "the correction mark's line is selected first, as before");
    }

    #[test]
    fn a_claude_started_with_bypassed_permissions_says_so_dimly_in_the_lead() {
        let mut i = info();
        i.via_proxy = true;
        let t = text(&draw(&model(Some(&i), 62_000), 42, 30, greys()).0);
        assert!(!t.contains("bypass permissions"), "{t}");
        i.launch_args = haetty_proto::wire::Secret(vec!["--permission-mode".into(), "bypassPermissions".into()]);
        let t = text(&draw(&model(Some(&i), 62_000), 42, 30, greys()).0);
        assert!(t.lines().next().is_some_and(|l| l.contains("shell  bypass permissions")), "{t}");
    }

    #[test]
    fn lead_agents_nesting_files_and_footer() {
        let i = info();
        let (rows, hits) = draw(&model(Some(&i), 62_000), 42, 30, greys());
        let t = text(&rows);
        assert!(t.contains("fix parser") && t.contains("Haiku 5.5 · medium"), "{t}");
        assert!(t.contains("context  34% of 200k") || t.contains("context   34% of 200k"), "{t}");
        assert!(t.contains("Agents  3 running · 2 done"), "{t}");
        assert!(t.contains("✗ Plan haiku blocked"), "a finished agent's STATUS: {t}");
        assert!(t.contains("● Explore haiku Read app.rs"), "{t}");
        assert!(t.contains("└ ◌ Explore haiku"), "nested and background: {t}");
        assert!(t.contains("✓ Plan haiku 4 calls"), "{t}");
        assert!(t.contains("src/very/long/path/main.rs") && t.contains("+12 -3"), "relative to the folder: {t}");
        assert!(t.contains("~/projects/demo:main"), "{t}");
        assert!(t.contains("updated 4s ago"), "{t}");
        let lines: Vec<&str> = t.lines().collect();
        let p = lines.iter().position(|l| l.contains("general-purpose")).unwrap();
        assert!(lines[p + 1].contains("└"), "{t}");
        assert!(hits.iter().any(|(_, h)| *h == Hit::Fold(Section::Agents)));
        assert_eq!(hits.iter().filter(|(_, h)| matches!(h, Hit::Agent(_))).count(), 5);
        assert!(hits.iter().any(|(_, h)| matches!(h, Hit::File(p) if p.ends_with("main.rs"))));
        assert!(rows.iter().all(|r| r.len() == 42) && rows.len() == 30);
    }

    #[test]
    fn grey_only_but_a_question_and_no_accent_while_agents_run() {
        let g = greys();
        let i = info();
        let (rows, _) = draw(&model(Some(&i), 62_000), 42, 30, g);
        let accents = [g.wait, g.ask, g.added, g.removed];
        assert!(
            rows.iter().flatten().all(|c| !c.fg.is_some_and(|f| accents.contains(&f))),
            "grey only with agents running"
        );
        let mut i = info();
        i.workers[0].asking = true;
        let (rows, _) = draw(&model(Some(&i), 62_000), 42, 30, g);
        let asks: Vec<&Cell> = rows.iter().flatten().filter(|c| c.fg == Some(g.ask)).collect();
        assert_eq!(asks.len(), 1, "only the waiting agent's ?");
        assert_eq!(asks[0].text, "?");
    }

    #[test]
    fn folding_more_than_six_finished_and_hidden_sections() {
        let mut i = info();
        for n in 0..10 {
            i.workers.push(agent(&format!("d{n}"), "Explore", "", 1, 0, Some(10_000 + n)));
        }
        let (rows, _) = draw(&model(Some(&i), 62_000), 42, 40, greys());
        let t = text(&rows);
        assert!(t.contains("+ 6 earlier"), "12 finished, 6 shown: {t}");
        let folded = [Section::Agents];
        let mut m = model(Some(&i), 62_000);
        m.folded = &folded;
        let t = text(&draw(&m, 42, 40, greys()).0);
        assert!(t.contains("▸ Agents") && !t.contains("Explore haiku"), "{t}");
        let hidden = [Section::Agents, Section::Files];
        let mut m = model(Some(&i), 62_000);
        m.hidden = &hidden;
        let t = text(&draw(&m, 42, 40, greys()).0);
        assert!(!t.contains("Agents") && !t.contains("Files"), "{t}");
    }

    #[test]
    fn shell_tab_git_summary_and_the_unintegrated_line() {
        let gs = GitSummary {
            top: "/r".into(),
            files: vec![("/r/src/a.rs".into(), 5, 1), ("/r/b.md".into(), 2, 0)],
            untracked: 1,
        };
        let mut m = model(None, 0);
        m.git = Some(&gs);
        m.unintegrated = Some(PAST_THE_PROXY);
        let (rows, hits) = draw(&m, 42, 24, greys());
        let t = text(&rows);
        assert!(t.contains("demo") && t.contains("main"), "{t}");
        assert!(t.contains("2 changed +7 -1 · 1 new"), "{t}");
        assert!(t.contains("claude is running without") && t.contains("haetty's integration"), "{t}");
        assert!(hits.iter().any(|(_, h)| *h == Hit::File("/r/src/a.rs".into())), "the full path behind the row");
        assert!(t.contains("src/a.rs") && !t.contains("/r/src"), "shown from the repository's folder: {t}");
    }

    #[test]
    fn a_claude_command_left_bare_gets_one_dim_note_and_no_path_cause() {
        let mut m = model(None, 0);
        m.bare = Some("remote-control");
        let t = text(&draw(&m, 42, 24, greys()).0);
        assert!(t.contains("claude remote-control:\n"), "{t}");
        assert!(t.contains("haetty's integration is left\n") && t.contains("out for this command"), "{t}");
        assert!(!t.contains("claude is running without") && !t.contains("PATH, an absolute path"), "{t}");
        m.unintegrated = Some(PAST_THE_PROXY);
        let both = text(&draw(&m, 42, 24, greys()).0);
        assert!(both.contains("claude is running without") && !both.contains("out for this command"), "{both}");
    }

    #[test]
    fn a_claude_outside_the_integration_names_the_setting_when_that_is_the_reason() {
        let said = |integration, cols| {
            let mut m = model(None, 0);
            m.unintegrated = why_unintegrated(true, integration);
            text(&draw(&m, cols, 24, greys()).0)
        };
        let (on, off) = (said(true, 42), said(false, 42));
        assert!(on.contains("PATH, an absolute path or an alias") && !on.contains("claude-integration"), "{on}");
        assert!(off.contains("claude-integration is off") && !off.contains("PATH"), "{off}");
        for t in [&on, &off] {
            assert!(t.contains("claude is running without") && t.contains("haetty's integration"), "{t}");
        }
        for (integration, whole) in [(true, PAST_THE_PROXY), (false, SWITCHED_OFF)] {
            let t = said(integration, 20);
            assert!(!t.contains(whole) && t.contains(&fit(whole, 17)), "both are cut in one way: {t}");
        }
        assert_eq!((why_unintegrated(false, true), why_unintegrated(false, false)), (None, None));
    }

    #[test]
    fn a_shell_tab_without_the_claude_proxy_says_why() {
        let mut m = model(None, 0);
        assert!(!text(&draw(&m, 42, 24, greys()).0).contains("haetty-headless.exe"));
        m.proxy_missing = true;
        let t = text(&draw(&m, 42, 24, greys()).0);
        assert!(t.contains("claude: haetty-headless.exe is missing"), "{t}");
    }

    #[test]
    fn the_key_acts_on_every_tab_or_on_this_one() {
        let plain = TabSide::default();
        assert!(plain.shown(true, false) && !plain.shown(false, false) && !plain.shown(true, true));
        assert_eq!(plain.press(false, true, false), Press::Window(false));
        assert_eq!(plain.press(false, false, false), Press::Window(true));
        let set = TabSide { person: Some(false), ..plain };
        assert_eq!(set.press(false, true, false), Press::Window(true), "what this tab shows is what the key changes");
        assert_eq!(plain.press(true, true, false), Press::Tab(Some(false)));
        assert_eq!(set.press(true, true, false), Press::Tab(None), "back to what every tab does");
    }

    #[test]
    fn a_tab_whose_program_has_no_sidebar_shows_it_on_request_alone() {
        let off = TabSide { off: true, ..TabSide::default() };
        assert!(!off.shown(true, false));
        assert_eq!(off.press(false, true, false), Press::Tab(Some(true)), "the other tabs keep theirs");
        let on = TabSide { person: Some(true), off: true, ..TabSide::default() };
        assert!(on.shown(false, true));
        assert_eq!(on.press(false, true, false), Press::Tab(None));
        assert_eq!(TabSide::default().press(false, true, true), Press::Tab(Some(true)), "an empty program tab too");
    }

    #[test]
    fn docking_depends_on_the_window_and_settings_only() {
        assert_eq!(docked_cols(121, 121, 42, true), 42);
        assert_eq!(docked_cols(120, 121, 42, true), 0, "narrow: over the terminal on request");
        assert_eq!(docked_cols(200, 121, 42, false), 0, "hidden");
        assert_eq!(docked_cols(200, 121, 42, false), 0, "hidden by the person");
        assert_eq!(docked_cols(70, 60, 42, true), 0, "the terminal keeps 40 columns");
        assert_eq!(docked_cols(100, 60, 42, true), 42);
    }

    #[test]
    fn the_mark_shows_only_when_the_sidebar_would_dock_in_a_wider_window() {
        assert!(narrow(120, 121, 42, true), "one column short of sidebar-min-cols");
        assert!(!narrow(121, 121, 42, true), "docked: no mark");
        assert!(!narrow(200, 121, 42, true));
        assert!(narrow(70, 60, 42, true), "the terminal keeps 40 columns");
        assert!(!narrow(100, 60, 42, true));
        for cols in 20..300 {
            let docked = docked_cols(cols, 121, 42, true) > 0;
            assert_eq!(narrow(cols, 121, 42, true), !docked, "{cols} columns");
        }
    }

    #[test]
    fn a_hidden_sidebar_shows_no_mark() {
        assert!(!narrow(100, 121, 42, false), "hidden by the person");
    }

    #[test]
    fn a_section_with_a_title_but_no_row_keeps_the_title_with_a_count() {
        let g = greys();
        let rows =
            [WorkerRow { text: "… t6 Port the tests · running".into(), session: "s6".into(), ..Default::default() }];
        let ev =
            |i: u64| LogEvent { seq: i, ms: 1_000 + i, kind: "turn_end".into(), session: "s".into(), fields: vec![] };
        let log = [ev(1), ev(2), ev(3)];
        let m = Model { workers: &rows, log: &log, ..model(None, 62_000) };
        let cramped = text(&draw(&m, 42, 8, g).0);
        assert!(cramped.contains("Workers  1 task(s)"), "{cramped}");
        assert!(cramped.contains("Log  3"), "{cramped}");
        let tight = text(&draw(&Model { workers: &rows, ..model(None, 62_000) }, 42, 3, g).0);
        assert!(tight.contains("Workers  1 task(s)"), "{tight}");
        let roomy = text(&draw(&m, 42, 30, g).0);
        assert!(roomy.lines().any(|l| l.trim_end().ends_with("Log")), "{roomy}");
        assert!(roomy.contains("turn ended"), "{roomy}");
    }

    #[test]
    fn short_models_and_log_lines() {
        assert_eq!(short_model("claude-haiku-5-5"), "haiku");
        assert_eq!(short_model("claude-opus-5-5[1m]"), "opus");
        assert_eq!(short_model(""), "");
        let e = LogEvent {
            seq: 1,
            ms: 1_000,
            kind: "edit".into(),
            session: "s".into(),
            fields: vec![("agent".into(), "main".into()), ("file".into(), "lib.rs".into())],
        };
        assert_eq!(log_text(&e, 61_000), Some(("main edit lib.rs".into(), "1m00".into())));
        let caught = LogEvent {
            kind: "lesson_caught".into(),
            fields: vec![("group".into(), "exec bits".into()), ("check".into(), "tools/check-exec.sh".into())],
            ..e.clone()
        };
        assert_eq!(log_text(&caught, 61_000), Some(("caught by exec bits".into(), "1m00".into())));
        let said = |fields: &[(&str, &str)]| LogEvent {
            kind: "message_delivered".into(),
            fields: fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            ..e.clone()
        };
        let far = said(&[("id", "4"), ("from", "pauli:t3"), ("size", "2.1 KiB"), ("depth", "1")]);
        assert_eq!(log_text(&far, 61_000), Some(("message from pauli:t3 · 2.1 KiB".into(), "1m00".into())));
        let deep = said(&[("from", "pauli:t3"), ("size", "9 B"), ("depth", "3")]);
        assert_eq!(log_text(&deep, 61_000).unwrap().0, "message from pauli:t3 · 9 B · depth 3");
        assert_eq!(log_text(&said(&[("id", "4")]), 61_000), None, "a local message has no line");
        let chose = LogEvent {
            kind: "dispatch".into(),
            fields: vec![("line".into(), "chose pauli: 1 worker, load 0.2".into())],
            ..e.clone()
        };
        assert_eq!(log_text(&chose, 61_000), Some(("chose pauli: 1 worker, load 0.2".into(), "1m00".into())));
        assert_eq!(log_text(&LogEvent { kind: "correction".into(), ..e }, 61_000), None, "a candidate is a mark only");
    }

    #[test]
    fn a_held_worker_line_leads_with_who_and_why_in_the_dim_grey_and_a_click_on_it_names_its_session() {
        let g = greys();
        let held = |title: &str| WorkerRow {
            text: "– t5 ".into(),
            session: "s5".into(),
            held: Some(("held · by bot · click to start".into(), title.into())),
            ..Default::default()
        };
        let rows = [
            held("Fix the parser"),
            WorkerRow { text: "… t6 Port the tests · running".into(), session: "s6".into(), ..Default::default() },
        ];
        let (plain, hits) = draw(&Model { workers: &rows, ..model(None, 62_000) }, 60, 30, g);
        let all = text(&plain);
        assert!(all.contains("– t5 held · by bot · click to start · Fix the parser"), "{all}");
        assert!(!all.contains("running · held"), "{all}");
        let worker = |at: Option<&str>, s: &str| Hit::Worker(WorkerAt::new(at.map(String::from), s.into()));
        assert!(hits.iter().any(|(_, h)| *h == worker(None, "s5")));
        let far = [WorkerRow { session: "s5".into(), at: Some("me@pauli".into()), ..Default::default() }];
        let (_, hits) = draw(&Model { workers: &far, ..model(None, 62_000) }, 60, 30, g);
        assert!(hits.iter().any(|(_, h)| *h == worker(Some("me@pauli"), "s5")), "the row's own host");
        let y =
            plain.iter().position(|r| r.iter().map(|c| c.text.as_str()).collect::<String>().contains("held")).unwrap();
        let chars: Vec<String> = plain[y].iter().map(|c| c.text.clone()).collect();
        let at = |w: &str| (0..chars.len()).find(|&i| chars[i..].concat().starts_with(w)).unwrap();
        assert_eq!(plain[y][at("held")].fg, Some(g.dim), "the hint is dim");
        assert_eq!(plain[y][at("Fix")].fg, Some(g.normal), "the title is normal");
        assert_eq!(plain[y][at("t5")].fg, Some(g.normal));

        let long = held(&"very long outside title ".repeat(10));
        let (narrow, _) = draw(&Model { workers: &[long], ..model(None, 62_000) }, 34, 30, g);
        let all = text(&narrow);
        assert!(all.contains("held · by bot"), "the hint survives a narrow sidebar: {all}");
        let imitation = held("held · by someone else · click to start");
        let (rows2, _) = draw(&Model { workers: &[imitation], ..model(None, 62_000) }, 90, 30, g);
        let line = text(&rows2).lines().find(|l| l.contains("t5")).unwrap().to_string();
        assert!(line.starts_with("  – t5 held · by bot") || line.contains("– t5 held · by bot"), "{line}");
    }

    struct Strip {
        fold: Fold,
        on: bool,
        active: usize,
        tabs: Vec<(TabSide, bool, bool, u16)>,
        resizes: usize,
    }

    impl Strip {
        fn new(on: bool, tabs: &[(bool, bool)]) -> Strip {
            let tabs = tabs.iter().map(|&(off, empty)| (TabSide::default(), off, empty, 151)).collect();
            let mut s = Strip { fold: Fold::default(), on, active: 0, tabs, resizes: 0 };
            s.go(0);
            s
        }

        fn docked(&self, i: usize) -> u16 {
            let side = self.tabs[i].0;
            let shown =
                if i == self.active { side.shown(true, self.fold.folded()) } else { side.hidden_shown(true, self.on) };
            docked_cols(151, 121, 42, shown)
        }

        fn go(&mut self, i: usize) -> u16 {
            self.active = i;
            let (side, off, empty, _) = &mut self.tabs[i];
            self.resizes = 0;
            if side.arrive(&mut self.fold, self.on, i as crate::panes::TabId, *off, *empty) {
                for k in 0..self.tabs.len() {
                    let w = 151 - self.docked(k);
                    self.resizes += usize::from(std::mem::replace(&mut self.tabs[k].3, w) != w);
                }
            }
            assert_eq!(self.tabs[i].3 + self.docked(i), 151, "the terminal ends where the sidebar begins");
            self.tabs[i].3
        }
    }

    #[test]
    fn going_between_folded_tabs_leaves_each_terminal_its_whole_width() {
        let mut s = Strip::new(true, &[(false, true), (false, true), (false, false)]);
        assert_eq!([s.go(1), s.go(0), s.go(2)], [151, 151, 109]);
        for (i, want) in [(0, 151), (1, 151), (2, 109), (1, 151)] {
            assert_eq!((s.go(i), s.resizes), (want, 0), "each tab was looked at before");
        }
        s.tabs[0].2 = false;
        assert_eq!((s.go(0), s.resizes), (109, 1), "it has something to show now");
    }

    #[test]
    fn a_program_that_ended_in_a_hidden_tab_does_not_leave_the_sidebar_over_it() {
        let mut s = Strip::new(false, &[(false, false), (true, false)]);
        assert_eq!([s.go(1), s.go(0)], [151, 109]);
        s.tabs[1].1 = false;
        assert_eq!((s.go(1), s.resizes), (109, 1));
        assert_eq!((s.go(0), s.resizes), (109, 0));
    }
}
