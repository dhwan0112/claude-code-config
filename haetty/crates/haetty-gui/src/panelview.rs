use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ORDER_KEY: &str = "panel-view-order";
pub const VIEW_PREFIX: &str = "panel-view.";
pub const RECOMMENDED_DEFAULT: &str = "workflow";

pub const MIN_ROWS: u16 = 5;
pub const MAX_ROWS: u16 = 60;
pub const DEFAULT_ROWS: u16 = 14;
pub const TOP_MIN_ROWS: u16 = 8;

pub const PROGRAM_FPS_DEFAULT: u32 = 10;
pub const MAX_FPS: u32 = 30;
pub const BUILT_IN_FPS: u32 = 4;

pub const MAX_CONFIRMED: usize = 16;

pub const UI_VIEW_KEY: &str = "sidebar-panel-view";
pub const UI_ROWS_KEY: &str = "sidebar-panel-rows";
pub const UI_FOLD_KEY: &str = "sidebar-panel-fold";
pub const UI_CONFIRMED_KEY: &str = "sidebar-panel-confirmed";

pub const END_STEPS: [EndStep; 5] = [
    EndStep::Hangup,
    EndStep::Wait(Duration::from_secs(2)),
    EndStep::Terminate,
    EndStep::Wait(Duration::from_secs(2)),
    EndStep::Kill,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserFile {
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadProblem {
    NotTheUserFile,
    Io(std::io::ErrorKind),
}

impl UserFile {
    pub fn read(path: &Path) -> Result<UserFile, ReadProblem> {
        if path != crate::config::file_path() {
            return Err(ReadProblem::NotTheUserFile);
        }
        std::fs::read_to_string(path).map(|text| UserFile { text }).map_err(|e| ReadProblem::Io(e.kind()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProgramCommand {
    words: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandProblem {
    Empty,
    Claude,
}

fn base_lower(word: &str) -> String {
    word.rsplit(['/', '\\']).next().unwrap_or(word).to_ascii_lowercase()
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(k, _)| {
        k.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn runs_claude(words: &[String]) -> bool {
    let mut rest = words.iter().map(String::as_str).peekable();
    let mut after_env = false;
    while let Some(w) = rest.peek().copied() {
        if matches!(base_lower(w).as_str(), "env" | "env.exe") {
            after_env = true;
        } else if after_env && w.starts_with('-') {
            if matches!(w, "-u" | "-C" | "--unset" | "--chdir") {
                rest.next();
            }
        } else if !is_assignment(w) {
            break;
        }
        rest.next();
    }
    rest.next().is_some_and(haetty_cc::settings::is_claude)
}

impl ProgramCommand {
    fn from_file(text: &str) -> Result<ProgramCommand, CommandProblem> {
        let words = crate::config::command_words(text.trim());
        match words.first() {
            None => Err(CommandProblem::Empty),
            Some(p) if p.trim().is_empty() => Err(CommandProblem::Empty),
            Some(_) if runs_claude(&words) => Err(CommandProblem::Claude),
            Some(_) => Ok(ProgramCommand { words }),
        }
    }

    pub fn words(&self) -> &[String] {
        &self.words
    }

    pub fn shown(&self) -> String {
        self.words
            .iter()
            .map(|w| if w.contains([' ', '\t']) || w.is_empty() { format!("\"{w}\"") } else { w.clone() })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn digest(&self) -> String {
        let framed: String = self.words.iter().map(|w| format!("{}:{w}\n", w.len())).collect();
        haetty_update::hash::sha256_hex(framed.as_bytes())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewFile {
    written: String,
}

impl ViewFile {
    fn parse(value: &str) -> Option<ViewFile> {
        let v = value.trim();
        let home_relative = v.starts_with("~/") || v.starts_with("~\\");
        let ok = !v.chars().any(char::is_control) && (home_relative || Path::new(v).is_absolute());
        ok.then(|| ViewFile { written: v.to_string() })
    }

    pub fn written(&self) -> &str {
        &self.written
    }

    pub fn resolve(&self, home: &Path) -> PathBuf {
        match self.written.get(2..).filter(|_| self.written.starts_with('~')) {
            Some(rest) => home.join(rest),
            None => PathBuf::from(&self.written),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Workflow,
    Todo,
    Diagram,
    Program,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Workflow, Kind::Todo, Kind::Diagram, Kind::Program];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Workflow => "workflow",
            Kind::Todo => "todo",
            Kind::Diagram => "diagram",
            Kind::Program => "program",
        }
    }

    fn parse(v: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == v.trim().to_ascii_lowercase())
    }

    pub fn folds_when_empty(self) -> bool {
        self != Kind::Program
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Workflow,
    Todo { file: Option<ViewFile> },
    Diagram { file: Option<ViewFile> },
    Program { command: ProgramCommand, fps: u32 },
}

impl Content {
    pub fn kind(&self) -> Kind {
        match self {
            Content::Workflow => Kind::Workflow,
            Content::Todo { .. } => Kind::Todo,
            Content::Diagram { .. } => Kind::Diagram,
            Content::Program { .. } => Kind::Program,
        }
    }

    pub fn fps(&self) -> u32 {
        match self {
            Content::Program { fps, .. } => *fps,
            _ => BUILT_IN_FPS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub name: String,
    pub title: String,
    pub hidden: bool,
    pub content: Content,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelViewError {
    NotFromUser { key: String },
    UnknownKey { key: String },
    BadName { key: String, name: String },
    UnknownKind { name: String, value: String },
    MissingKind { name: String },
    BuiltInKind { name: String, kind: Kind },
    ProgramWithoutCommand { name: String },
    DiagramWithoutFile { name: String },
    NotForKind { name: String, field: &'static str, kind: Kind },
    EmptyCommand { name: String },
    ClaudeCommand { name: String },
    BadFile { name: String },
    BadFps { name: String, value: String },
    BadBool { key: String, value: String },
    ControlCharacter { key: String },
    UnknownView { key: &'static str, name: String },
}

impl fmt::Display for PanelViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PanelViewError::NotFromUser { key } => {
                write!(f, "{key}: panel views are read only from your own config file")
            }
            PanelViewError::UnknownKey { key } => write!(
                f,
                "unknown setting {key:?} (panel-view.NAME.kind, .command, .file, .fps, .title or .hidden; {ORDER_KEY})"
            ),
            PanelViewError::BadName { key, name } => {
                write!(f, "{key}: {name:?} is not a view name (letters, digits, \".\", \"_\" and \"-\" only)")
            }
            PanelViewError::UnknownKind { name, value } => {
                write!(f, "panel-view.{name}.kind is workflow, todo, diagram or program, not {value:?}")
            }
            PanelViewError::MissingKind { name } => {
                write!(f, "panel-view.{name}: no panel-view.{name}.kind line (workflow, todo, diagram or program)")
            }
            PanelViewError::BuiltInKind { name, kind } => {
                write!(f, "panel-view.{name} is the built-in {kind} view: its kind cannot change (use another name)")
            }
            PanelViewError::ProgramWithoutCommand { name } => {
                write!(f, "panel-view.{name} is a program view without panel-view.{name}.command")
            }
            PanelViewError::DiagramWithoutFile { name } => {
                write!(f, "panel-view.{name} is a diagram view without panel-view.{name}.file")
            }
            PanelViewError::NotForKind { name, field, kind } => {
                write!(f, "panel-view.{name}.{field} does not apply to a {kind} view")
            }
            PanelViewError::EmptyCommand { name } => {
                write!(f, "panel-view.{name}.command is empty: write a program, or leave the line out")
            }
            PanelViewError::ClaudeCommand { name } => {
                write!(f, "panel-view.{name}.command runs Claude Code, which belongs in a tab")
            }
            PanelViewError::BadFile { name } => {
                write!(f, "panel-view.{name}.file is an absolute path or one starting with ~/")
            }
            PanelViewError::BadFps { name, value } => {
                write!(f, "panel-view.{name}.fps is a number from 1 to {MAX_FPS}, not {value:?}")
            }
            PanelViewError::BadBool { key, value } => write!(f, "{key} is true or false, not {value:?}"),
            PanelViewError::ControlCharacter { key } => write!(f, "{key} has a control character"),
            PanelViewError::UnknownView { key, name } => write!(f, "{key}: no panel view named {name:?}"),
        }
    }
}

#[derive(Debug, Default, Clone)]
struct Draft {
    name: String,
    kind: Option<Kind>,
    command: Option<ProgramCommand>,
    file: Option<ViewFile>,
    fps: Option<u32>,
    title: Option<String>,
    hidden: Option<bool>,
}

#[derive(Debug, Default)]
struct Builder {
    drafts: Vec<Draft>,
    order: Vec<String>,
}

fn view_name(key: &str, name: &str) -> Result<String, PanelViewError> {
    let n = name.trim();
    if crate::shells::valid_name(n) {
        Ok(n.to_ascii_lowercase())
    } else {
        Err(PanelViewError::BadName { key: key.to_string(), name: n.to_string() })
    }
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

pub fn is_panel_key(key: &str) -> bool {
    key == ORDER_KEY || key.starts_with(VIEW_PREFIX)
}

pub fn not_from_file(key: &str) -> Option<PanelViewError> {
    is_panel_key(key).then(|| PanelViewError::NotFromUser { key: key.to_string() })
}

fn is_command_key(key: &str) -> bool {
    key.starts_with(VIEW_PREFIX) && key.ends_with(".command")
}

fn as_written(text: &str, line: usize) -> Option<&str> {
    let v = text.lines().nth(line.checked_sub(1)?)?.split_once('=')?.1.trim();
    let doubled = v.len() >= 4 && v.starts_with("\"\"") && v.ends_with("\"\"");
    Some(if doubled { &v[1..v.len() - 1] } else { v })
}

impl Builder {
    fn set(&mut self, key: &str, value: &str) -> Result<(), PanelViewError> {
        if key == ORDER_KEY {
            self.order = value
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|n| view_name(key, n))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(());
        }
        let rest = key.strip_prefix(VIEW_PREFIX).unwrap_or(key);
        let unknown = || PanelViewError::UnknownKey { key: key.to_string() };
        let (name, field) = rest.rsplit_once('.').filter(|(n, _)| !n.is_empty()).ok_or_else(unknown)?;
        let name = view_name(key, name)?;
        let v = value.trim();
        let mut d = Draft::default();
        match field {
            "kind" => {
                d.kind = Some(
                    Kind::parse(v)
                        .ok_or_else(|| PanelViewError::UnknownKind { name: name.clone(), value: v.to_string() })?,
                )
            }
            "command" => {
                d.command = Some(ProgramCommand::from_file(v).map_err(|p| match p {
                    CommandProblem::Empty => PanelViewError::EmptyCommand { name: name.clone() },
                    CommandProblem::Claude => PanelViewError::ClaudeCommand { name: name.clone() },
                })?)
            }
            "file" => d.file = Some(ViewFile::parse(v).ok_or_else(|| PanelViewError::BadFile { name: name.clone() })?),
            "fps" => {
                let fps = v.parse::<u32>().ok().filter(|n| (1..=MAX_FPS).contains(n));
                d.fps = Some(fps.ok_or_else(|| PanelViewError::BadFps { name: name.clone(), value: v.to_string() })?)
            }
            "title" => {
                if v.chars().any(char::is_control) {
                    return Err(PanelViewError::ControlCharacter { key: key.to_string() });
                }
                d.title = Some(v.to_string())
            }
            "hidden" => {
                d.hidden = Some(
                    parse_bool(v)
                        .ok_or_else(|| PanelViewError::BadBool { key: key.to_string(), value: v.to_string() })?,
                )
            }
            _ => return Err(unknown()),
        }
        let i = match self.drafts.iter().position(|x| x.name == name) {
            Some(i) => i,
            None => {
                self.drafts.push(Draft { name, ..Default::default() });
                self.drafts.len() - 1
            }
        };
        let t = &mut self.drafts[i];
        t.kind = d.kind.or(t.kind);
        t.command = d.command.or(t.command.take());
        t.file = d.file.or(t.file.take());
        t.fps = d.fps.or(t.fps);
        t.title = d.title.or(t.title.take());
        t.hidden = d.hidden.or(t.hidden);
        Ok(())
    }

    fn finish(self) -> (Registry, Vec<PanelViewError>) {
        let mut bad = vec![];
        let mut views = built_in();
        for d in self.drafts {
            let base = views.iter().position(|v| v.name == d.name);
            match build(&d, base.map(|i| views[i].content.kind())) {
                Ok(content) => {
                    let base_view = base.map(|i| &views[i]);
                    let view = View {
                        title: d.title.clone().or_else(|| base_view.map(|v| v.title.clone())).unwrap_or(d.name.clone()),
                        hidden: d.hidden.unwrap_or(false),
                        name: d.name,
                        content,
                    };
                    match base {
                        Some(i) => views[i] = view,
                        None => views.push(view),
                    }
                }
                Err(e) => bad.push(e),
            }
        }
        let mut ordered = vec![];
        for name in &self.order {
            match views.iter().position(|v| &v.name == name) {
                Some(i) => ordered.push(views.remove(i)),
                None if ordered.iter().any(|v: &View| &v.name == name) => {}
                None => bad.push(PanelViewError::UnknownView { key: ORDER_KEY, name: name.clone() }),
            }
        }
        ordered.append(&mut views);
        let default = ordered
            .iter()
            .find(|v| v.name == RECOMMENDED_DEFAULT && !v.hidden)
            .or_else(|| ordered.iter().find(|v| !v.hidden))
            .or_else(|| ordered.first())
            .map_or_else(|| RECOMMENDED_DEFAULT.to_string(), |v| v.name.clone());
        (Registry { views: ordered, default }, bad)
    }
}

fn built_in() -> Vec<View> {
    vec![
        View { name: "workflow".into(), title: "Workflow".into(), hidden: false, content: Content::Workflow },
        View { name: "todo".into(), title: "To-do".into(), hidden: false, content: Content::Todo { file: None } },
        View {
            name: "diagram".into(),
            title: "Diagram".into(),
            hidden: false,
            content: Content::Diagram { file: None },
        },
    ]
}

fn build(d: &Draft, built_in: Option<Kind>) -> Result<Content, PanelViewError> {
    let name = || d.name.clone();
    let kind = match (d.kind, built_in) {
        (Some(written), Some(own)) if written != own => {
            return Err(PanelViewError::BuiltInKind { name: name(), kind: own });
        }
        (written, own) => own.or(written).ok_or_else(|| PanelViewError::MissingKind { name: name() })?,
    };
    let not_for = |field| PanelViewError::NotForKind { name: name(), field, kind };
    if d.command.is_some() && kind != Kind::Program {
        return Err(not_for("command"));
    }
    if d.fps.is_some() && kind != Kind::Program {
        return Err(not_for("fps"));
    }
    if d.file.is_some() && !matches!(kind, Kind::Todo | Kind::Diagram) {
        return Err(not_for("file"));
    }
    Ok(match kind {
        Kind::Workflow => Content::Workflow,
        Kind::Todo => Content::Todo { file: d.file.clone() },
        Kind::Diagram if d.file.is_none() && built_in.is_none() => {
            return Err(PanelViewError::DiagramWithoutFile { name: name() });
        }
        Kind::Diagram => Content::Diagram { file: d.file.clone() },
        Kind::Program => Content::Program {
            command: d.command.clone().ok_or_else(|| PanelViewError::ProgramWithoutCommand { name: name() })?,
            fps: d.fps.unwrap_or(PROGRAM_FPS_DEFAULT),
        },
    })
}

pub fn parse(user: &UserFile) -> (Registry, Vec<PanelViewError>) {
    let mut b = Builder::default();
    let mut bad = vec![];
    for (n, kv) in haetty_core::theme::lines(&user.text) {
        let Ok((k, v)) = kv else { continue };
        if !is_panel_key(k) {
            continue;
        }
        let v = if is_command_key(k) { as_written(&user.text, n).unwrap_or(v) } else { v };
        if let Err(e) = b.set(k, v) {
            bad.push(e);
        }
    }
    let (registry, mut more) = b.finish();
    bad.append(&mut more);
    (registry, bad)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registry {
    views: Vec<View>,
    default: String,
}

impl Default for Registry {
    fn default() -> Registry {
        Builder::default().finish().0
    }
}

impl Registry {
    pub fn views(&self) -> &[View] {
        &self.views
    }

    pub fn get(&self, name: &str) -> Option<&View> {
        self.views.iter().find(|v| v.name == name)
    }

    pub fn default_view(&self) -> &str {
        &self.default
    }

    pub fn shown_views(&self) -> impl Iterator<Item = &View> {
        self.views.iter().filter(|v| !v.hidden)
    }

    fn step(&self, from: &str, forward: bool) -> Option<&View> {
        let shown: Vec<&View> = self.shown_views().collect();
        if shown.is_empty() {
            return None;
        }
        let n = shown.len();
        let next = match shown.iter().position(|v| v.name == from) {
            Some(i) if forward => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
            None if forward => 0,
            None => n - 1,
        };
        Some(shown[next])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Standing {
    #[default]
    Auto,
    Open,
    Folded,
}

impl Standing {
    pub const ALL: [Standing; 3] = [Standing::Auto, Standing::Open, Standing::Folded];

    pub fn word(self) -> &'static str {
        match self {
            Standing::Auto => "auto",
            Standing::Open => "open",
            Standing::Folded => "folded",
        }
    }

    fn parse(v: &str) -> Option<Standing> {
        Standing::ALL.into_iter().find(|s| s.word() == v.trim())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    view: String,
    rows: u16,
    standing: Standing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TabFold {
    auto: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonAction {
    NextView,
    PrevView,
    Fold,
    Unfold,
    FoldWhenEmpty,
    Resize(u16),
    Select(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Nothing,
    View { from: String, to: String },
    Folded,
    Unfolded,
    Standing(Standing),
    Rows(u16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    UnknownView(String),
    NoView,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelEvent {
    Content { items: usize },
    ProgramOutput,
    ProgramExited,
    ConfigReloaded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repaint {
    Nothing,
    TitleRow(usize),
    Body,
}

impl Panel {
    pub fn new(registry: &Registry) -> Panel {
        Panel { view: registry.default_view().to_string(), rows: DEFAULT_ROWS, standing: Standing::default() }
    }

    pub fn from_saved<'k, 'v>(registry: &Registry, saved: impl IntoIterator<Item = (&'k str, &'v str)>) -> Panel {
        let mut p = Panel::new(registry);
        for (k, v) in saved {
            match k {
                UI_VIEW_KEY if registry.get(v.trim()).is_some() => p.view = v.trim().to_string(),
                UI_ROWS_KEY => {
                    if let Ok(n) = v.trim().parse::<u16>() {
                        p.rows = n.clamp(MIN_ROWS, MAX_ROWS);
                    }
                }
                UI_FOLD_KEY => {
                    if let Some(s) = Standing::parse(v) {
                        p.standing = s;
                    }
                }
                _ => {}
            }
        }
        p
    }

    pub fn saved(&self) -> [(&'static str, String); 3] {
        [
            (UI_VIEW_KEY, self.view.clone()),
            (UI_ROWS_KEY, self.rows.to_string()),
            (UI_FOLD_KEY, self.standing.word().to_string()),
        ]
    }

    pub fn view(&self) -> &str {
        &self.view
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    pub fn standing(&self) -> Standing {
        self.standing
    }

    pub fn current<'r>(&self, registry: &'r Registry) -> Option<&'r View> {
        registry.get(&self.view)
    }

    pub fn folded(&self, tab: &TabFold, registry: &Registry) -> Option<bool> {
        let folds = self.current(registry).is_some_and(|v| v.content.kind().folds_when_empty());
        match self.standing {
            Standing::Folded => Some(true),
            Standing::Open => Some(false),
            Standing::Auto if !folds => Some(false),
            Standing::Auto => tab.auto,
        }
    }

    pub fn program<'r>(&self, tab: &TabFold, registry: &'r Registry) -> Option<&'r ProgramCommand> {
        match &self.current(registry)?.content {
            Content::Program { command, .. } if self.folded(tab, registry) == Some(false) => Some(command),
            _ => None,
        }
    }

    pub fn act(&mut self, tab: &TabFold, registry: &Registry, action: PersonAction) -> Result<Change, Refused> {
        match action {
            PersonAction::NextView | PersonAction::PrevView => {
                let to = registry.step(&self.view, action == PersonAction::NextView).ok_or(Refused::NoView)?;
                Ok(self.switch(&to.name))
            }
            PersonAction::Select(name) => {
                let to = registry.get(&name).ok_or(Refused::UnknownView(name))?;
                Ok(self.switch(&to.name))
            }
            PersonAction::Fold => Ok(self.stand(tab, registry, Standing::Folded)),
            PersonAction::Unfold => Ok(self.stand(tab, registry, Standing::Open)),
            PersonAction::FoldWhenEmpty => Ok(self.stand(tab, registry, Standing::Auto)),
            PersonAction::Resize(n) => {
                let n = n.clamp(MIN_ROWS, MAX_ROWS);
                let changed = n != self.rows;
                self.rows = n;
                Ok(if changed { Change::Rows(n) } else { Change::Nothing })
            }
        }
    }

    fn stand(&mut self, tab: &TabFold, registry: &Registry, to: Standing) -> Change {
        if self.standing == to {
            return Change::Nothing;
        }
        let before = self.folded(tab, registry);
        self.standing = to;
        match self.folded(tab, registry) {
            Some(true) if before != Some(true) => Change::Folded,
            Some(false) if before != Some(false) => Change::Unfolded,
            _ => Change::Standing(to),
        }
    }

    fn switch(&mut self, to: &str) -> Change {
        if to == self.view {
            return Change::Nothing;
        }
        let from = std::mem::replace(&mut self.view, to.to_string());
        Change::View { from, to: to.to_string() }
    }

    pub fn event(&self, tab: &TabFold, registry: &Registry, event: &PanelEvent) -> Repaint {
        let Some(folded) = self.folded(tab, registry) else { return Repaint::Nothing };
        let program = self.current(registry).is_some_and(|v| v.content.kind() == Kind::Program);
        match (folded, event) {
            (true, PanelEvent::Content { items }) if !program => Repaint::TitleRow(*items),
            (true, _) => Repaint::Nothing,
            (false, PanelEvent::ProgramOutput | PanelEvent::ProgramExited) if !program => Repaint::Nothing,
            (false, PanelEvent::Content { .. }) if program => Repaint::Nothing,
            (false, _) => Repaint::Body,
        }
    }

    pub fn placed_rows(&self, tab: &TabFold, registry: &Registry, sidebar_rows: u16) -> u16 {
        if sidebar_rows <= TOP_MIN_ROWS {
            return 0;
        }
        let room = sidebar_rows - TOP_MIN_ROWS;
        if self.folded(tab, registry) != Some(false) || room < MIN_ROWS {
            return 1;
        }
        self.rows.min(room)
    }
}

impl TabFold {
    pub fn first_frame(&mut self, panel: &Panel, registry: &Registry, empty: bool) -> bool {
        if self.auto.is_none() {
            let folds = panel.current(registry).is_some_and(|v| v.content.kind().folds_when_empty());
            self.auto = Some(empty && folds);
        }
        panel.folded(self, registry) != Some(false)
    }

    pub fn auto(&self) -> Option<bool> {
        self.auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Visibility {
    pub placed: bool,
    pub folded: bool,
    pub covered: bool,
    pub sidebar_hidden: bool,
    pub minimised: bool,
    pub occluded: bool,
}

impl Visibility {
    pub fn shown() -> Visibility {
        Visibility { placed: true, ..Default::default() }
    }

    pub fn hidden(&self) -> bool {
        !self.placed || self.folded || self.covered || self.sidebar_hidden || self.minimised || self.occluded
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draw {
    Now,
    At(Instant),
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gate {
    interval: Duration,
    last: Option<Instant>,
}

impl Gate {
    pub fn new(fps: u32) -> Gate {
        let fps = u64::from(fps.clamp(1, MAX_FPS));
        Gate { interval: Duration::from_nanos(1_000_000_000u64.div_ceil(fps)), last: None }
    }

    pub fn for_view(view: &View) -> Gate {
        Gate::new(view.content.fps())
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    pub fn decide(&self, now: Instant, vis: Visibility) -> Draw {
        if vis.hidden() {
            return Draw::Stopped;
        }
        match self.last.map(|l| l + self.interval) {
            Some(next) if next > now => Draw::At(next),
            _ => Draw::Now,
        }
    }

    fn drawn(&mut self, now: Instant) {
        self.last = Some(self.last.map_or(now, |l| l.max(now)));
    }

    pub fn ask(&mut self, now: Instant, vis: Visibility) -> Draw {
        let d = self.decide(now, vis);
        if d == Draw::Now {
            self.drawn(now);
        }
        d
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    Shown,
    Resumed,
    ViewSwitchedAway,
    Folded,
    SidebarHiddenByPerson,
    PanelOff,
    ViewRemoved,
    KindChanged,
    SidebarUndockedByWidth,
    Squeezed,
    Covered,
    Minimised,
    Occluded,
    TabClosed,
    PaneClosed,
    WindowClosed,
    Quit,
    ProgramExited,
    CommandChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramStep {
    Start,
    AskFirst,
    End,
    KeepRunning,
    StopDrawing,
    ResumeDrawing,
    ShowExited,
    HoldNewCommand,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndStep {
    Hangup,
    Wait(Duration),
    Terminate,
    Kill,
}

pub fn program_step(situation: Situation, running: bool, confirmed: bool) -> ProgramStep {
    use ProgramStep as P;
    use Situation as S;
    match (situation, running) {
        (S::Shown, false) if confirmed => P::Start,
        (S::Shown, false) => P::AskFirst,
        (S::Shown | S::Resumed, true) => P::ResumeDrawing,
        (
            S::ViewSwitchedAway
            | S::Folded
            | S::SidebarHiddenByPerson
            | S::PanelOff
            | S::ViewRemoved
            | S::KindChanged
            | S::WindowClosed
            | S::Quit,
            true,
        ) => P::End,
        (S::SidebarUndockedByWidth | S::Squeezed | S::Covered | S::Minimised | S::Occluded, true) => P::StopDrawing,
        (S::TabClosed | S::PaneClosed, true) => P::KeepRunning,
        (S::ProgramExited, true) => P::ShowExited,
        (S::CommandChanged, true) => P::HoldNewCommand,
        (S::CommandChanged, false) => P::AskFirst,
        (_, false) => P::Nothing,
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Confirmed {
    digests: Vec<String>,
}

impl Confirmed {
    pub fn person_confirmed(&mut self, command: &ProgramCommand) {
        let d = command.digest();
        self.digests.retain(|x| *x != d);
        self.digests.push(d);
        let over = self.digests.len().saturating_sub(MAX_CONFIRMED);
        self.digests.drain(..over);
    }

    pub fn has(&self, command: &ProgramCommand) -> bool {
        let d = command.digest();
        self.digests.contains(&d)
    }

    pub fn saved(&self) -> (&'static str, String) {
        (UI_CONFIRMED_KEY, self.digests.join(","))
    }

    pub fn from_saved(value: &str) -> Confirmed {
        let mut c = Confirmed::default();
        for d in value.split(',').map(str::trim) {
            if d.len() == 64
                && d.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                && !c.digests.iter().any(|x| x == d)
            {
                c.digests.push(d.to_string());
            }
        }
        let over = c.digests.len().saturating_sub(MAX_CONFIRMED);
        c.digests.drain(..over);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(lines: &[(&str, &str)]) -> UserFile {
        UserFile { text: lines.iter().map(|(k, v)| format!("{k} = {v}\n")).collect() }
    }

    fn reg(lines: &[(&str, &str)]) -> (Registry, Vec<PanelViewError>) {
        parse(&file(lines))
    }

    fn names(r: &Registry) -> Vec<&str> {
        r.views().iter().map(|v| v.name.as_str()).collect()
    }

    fn cmd(text: &str) -> ProgramCommand {
        ProgramCommand::from_file(text).unwrap()
    }

    #[test]
    fn built_in_views_exist_without_lines_and_workflow_is_the_default() {
        let (r, bad) = reg(&[]);
        assert!(bad.is_empty());
        assert_eq!(names(&r), ["workflow", "todo", "diagram"]);
        assert_eq!(r.default_view(), "workflow");
        assert_eq!(r.get("diagram").unwrap().content, Content::Diagram { file: None });
        assert_eq!(r, Registry::default());
        let (r, bad) = reg(&[("panel-view.diagram.file", "~/d.txt")]);
        assert!(bad.is_empty(), "{bad:?}");
        let Content::Diagram { file: Some(f) } = &r.get("diagram").unwrap().content else { panic!() };
        assert_eq!(f.written(), "~/d.txt");
    }

    #[test]
    fn written_views_parse_in_file_order_after_the_built_ins() {
        let (r, bad) = reg(&[
            ("panel-view.video.kind", "program"),
            ("panel-view.video.command", "\"/opt/test pattern/bin\" --loop"),
            ("panel-view.video.fps", "24"),
            ("panel-view.video.title", "Test picture"),
            ("panel-view.map.kind", "diagram"),
            ("panel-view.map.file", "~/notes/map.txt"),
            ("panel-view.mine.kind", "todo"),
            ("panel-view.mine.file", if cfg!(windows) { r"C:\home\u\todo.txt" } else { "/home/u/todo.txt" }),
            ("sidebar-width", "42"),
        ]);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(names(&r), ["workflow", "todo", "diagram", "video", "map", "mine"]);
        let v = r.get("video").unwrap();
        assert_eq!(v.title, "Test picture");
        let Content::Program { command, fps } = &v.content else { panic!("{v:?}") };
        assert_eq!(command.words(), ["/opt/test pattern/bin", "--loop"]);
        assert_eq!(command.shown(), "\"/opt/test pattern/bin\" --loop");
        assert_eq!(*fps, 24);
        let Content::Diagram { file: Some(file) } = &r.get("map").unwrap().content else { panic!() };
        assert_eq!(file.resolve(Path::new("/home/u")), Path::new("/home/u").join("notes/map.txt"));
        assert_eq!(r.get("map").unwrap().title, "map");
        assert_eq!(r.get("mine").unwrap().content.kind(), Kind::Todo);
    }

    #[test]
    fn a_command_keeps_its_quotes_as_written_and_other_lines_are_skipped() {
        let text = "# panel-view.x.kind = program\nnot a pair\npanel-view.v.kind = program\n\
                    panel-view.v.command = \"/a b/x\" \"--c d\"\npanel-view.w.kind = program\n\
                    panel-view.w.command = \"\"/a b/y\"\"\npanel-view.t.kind = todo\npanel-view.t.title = \"Mine\"\n";
        let (r, bad) = parse(&UserFile { text: text.into() });
        assert!(bad.is_empty(), "{bad:?}");
        assert!(r.get("x").is_none());
        let words = |n: &str| match &r.get(n).unwrap().content {
            Content::Program { command, .. } => command.words().to_vec(),
            c => panic!("{c:?}"),
        };
        assert_eq!(words("v"), ["/a b/x", "--c d"]);
        assert_eq!(words("w"), ["/a b/y"]);
        assert_eq!(r.get("t").unwrap().title, "Mine");
    }

    #[test]
    fn a_line_before_its_kind_line_still_counts_and_names_ignore_case() {
        let (r, bad) = reg(&[("panel-view.Clock.command", "watch date"), ("panel-view.clock.kind", "Program")]);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(r.get("clock").unwrap().content.fps(), PROGRAM_FPS_DEFAULT);
    }

    #[test]
    fn mistakes_give_typed_errors_and_drop_only_that_view() {
        let (r, bad) = reg(&[
            ("panel-view.a.kind", "movie"),
            ("panel-view.b.kind", "program"),
            ("panel-view.c.kind", "diagram"),
            ("panel-view.d.command", "top"),
            ("panel-view.e.kind", "workflow"),
            ("panel-view.e.fps", "5"),
            ("panel-view.f.kind", "program"),
            ("panel-view.f.command", "  "),
            ("panel-view.g.kind", "program"),
            ("panel-view.g.command", "/usr/local/bin/claude --resume"),
            ("panel-view.h.kind", "diagram"),
            ("panel-view.h.file", "docs/map.txt"),
            ("panel-view.i.kind", "program"),
            ("panel-view.i.fps", "0"),
            ("panel-view.i.fps", "31"),
            ("panel-view.j.hidden", "maybe"),
            ("panel-view.k.size", "3"),
            ("panel-view.bad name.kind", "todo"),
            ("panel-view.kind", "todo"),
            ("panel-view.l.title", "a\u{7}b"),
            ("panel-view.m.kind", "todo"),
            ("panel-view.m.command", "ls"),
        ]);
        let want = [
            PanelViewError::UnknownKind { name: "a".into(), value: "movie".into() },
            PanelViewError::EmptyCommand { name: "f".into() },
            PanelViewError::ClaudeCommand { name: "g".into() },
            PanelViewError::BadFile { name: "h".into() },
            PanelViewError::BadFps { name: "i".into(), value: "0".into() },
            PanelViewError::BadFps { name: "i".into(), value: "31".into() },
            PanelViewError::BadBool { key: "panel-view.j.hidden".into(), value: "maybe".into() },
            PanelViewError::UnknownKey { key: "panel-view.k.size".into() },
            PanelViewError::BadName { key: "panel-view.bad name.kind".into(), name: "bad name".into() },
            PanelViewError::UnknownKey { key: "panel-view.kind".into() },
            PanelViewError::ControlCharacter { key: "panel-view.l.title".into() },
            PanelViewError::ProgramWithoutCommand { name: "b".into() },
            PanelViewError::DiagramWithoutFile { name: "c".into() },
            PanelViewError::MissingKind { name: "d".into() },
            PanelViewError::NotForKind { name: "e".into(), field: "fps", kind: Kind::Workflow },
            PanelViewError::ProgramWithoutCommand { name: "f".into() },
            PanelViewError::ProgramWithoutCommand { name: "g".into() },
            PanelViewError::DiagramWithoutFile { name: "h".into() },
            PanelViewError::ProgramWithoutCommand { name: "i".into() },
            PanelViewError::NotForKind { name: "m".into(), field: "command", kind: Kind::Todo },
        ];
        assert_eq!(bad, want);
        assert_eq!(names(&r), ["workflow", "todo", "diagram"]);
        for e in &bad {
            assert!(!e.to_string().is_empty());
        }
    }

    #[test]
    fn a_built_in_can_be_retitled_hidden_and_moved_but_keeps_its_kind() {
        let (r, bad) = reg(&[
            ("panel-view.workflow.title", "Plan"),
            ("panel-view.workflow.kind", "workflow"),
            ("panel-view.todo.hidden", "true"),
            ("panel-view.diagram.kind", "program"),
            ("panel-view.diagram.command", "pattern"),
            ("panel-view.video.kind", "program"),
            ("panel-view.video.command", "pattern"),
            ("panel-view-order", "video, nothing, workflow"),
        ]);
        assert_eq!(
            bad,
            [
                PanelViewError::BuiltInKind { name: "diagram".into(), kind: Kind::Diagram },
                PanelViewError::UnknownView { key: ORDER_KEY, name: "nothing".into() },
            ]
        );
        assert_eq!(names(&r), ["video", "workflow", "todo", "diagram"]);
        assert_eq!(r.get("workflow").unwrap().title, "Plan");
        assert_eq!(r.get("workflow").unwrap().content, Content::Workflow);
        assert_eq!(r.get("diagram").unwrap().content, Content::Diagram { file: None });
        assert_eq!(r.shown_views().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["video", "workflow", "diagram"]);
        assert_eq!(r.default_view(), "workflow");
        let (r, bad) = reg(&[("panel-view.workflow.kind", "program"), ("panel-view.workflow.command", "pattern")]);
        assert_eq!(bad, [PanelViewError::BuiltInKind { name: "workflow".into(), kind: Kind::Workflow }]);
        assert_eq!(r.get("workflow").unwrap().content, Content::Workflow);
        assert_eq!(r.default_view(), "workflow");
    }

    #[test]
    fn a_hidden_workflow_falls_back_to_the_first_shown_then_the_first_view() {
        let (r, _) = reg(&[("panel-view.workflow.hidden", "true")]);
        assert_eq!(r.default_view(), "todo");
        let all = [("panel-view.workflow.hidden", "true"), ("panel-view.todo.hidden", "true")];
        let (r, _) = reg(&[all[0], all[1], ("panel-view.diagram.hidden", "true"), ("panel-view-order", "diagram")]);
        assert_eq!(r.shown_views().count(), 0);
        assert_eq!(r.default_view(), "diagram");
        assert_eq!(Panel::new(&r).view(), "diagram");
        assert!(Panel::new(&r).current(&r).is_some());
    }

    #[test]
    fn panel_keys_from_anywhere_but_the_file_are_refused() {
        for key in ["panel-view.video.kind", "panel-view.video.command", ORDER_KEY] {
            assert_eq!(not_from_file(key), Some(PanelViewError::NotFromUser { key: key.into() }));
        }
        for key in ["sidebar-width", "sidebar-panel", UI_VIEW_KEY, "panel-viewer"] {
            assert_eq!(not_from_file(key), None, "{key}");
        }
    }

    #[test]
    fn a_user_file_is_read_only_from_the_user_config_path() {
        let own = crate::config::file_path();
        let dir = own.parent().unwrap();
        for other in [
            PathBuf::from("/repo/.haetty/config"),
            PathBuf::from("/repo/config"),
            dir.join("config.local"),
            dir.join("sub").join("config"),
            dir.join("..").join(dir.file_name().unwrap()).join("config"),
            PathBuf::from("config"),
        ] {
            assert_eq!(UserFile::read(&other), Err(ReadProblem::NotTheUserFile), "{}", other.display());
        }
    }

    #[test]
    fn a_program_command_refuses_claude_also_behind_env_and_assignments() {
        assert_eq!(ProgramCommand::from_file("pattern --fps 10").map(|c| c.words().len()), Ok(3));
        assert_eq!(ProgramCommand::from_file(""), Err(CommandProblem::Empty));
        assert_eq!(ProgramCommand::from_file("\"\" x"), Err(CommandProblem::Empty));
        for c in [
            "claude",
            "/home/u/.local/bin/claude --x",
            r"C:\x\Claude.EXE",
            "/h/.local/share/claude/versions/2.1.3",
            "env claude",
            "/usr/bin/env -i A=1 claude",
            "env -u HOME -C /tmp claude",
            "FOO=1 BAR_2=x claude --resume",
        ] {
            assert_eq!(ProgramCommand::from_file(c), Err(CommandProblem::Claude), "{c}");
        }
        for c in ["env pattern", "A=1 pattern", "less /notes/claude", "env"] {
            assert!(ProgramCommand::from_file(c).is_ok(), "{c}");
        }
    }

    #[test]
    fn file_paths_must_be_absolute_or_home_relative() {
        assert!(ViewFile::parse("~/a.txt").is_some());
        assert!(ViewFile::parse(if cfg!(windows) { r"C:\a.txt" } else { "/a.txt" }).is_some());
        for bad in ["a.txt", "./a.txt", "../a.txt", "~other/a", "", "/a\u{1b}b"] {
            assert!(ViewFile::parse(bad).is_none(), "{bad:?}");
        }
        let written = if cfg!(windows) { r"C:\x\y" } else { "/x/y" };
        let abs = ViewFile::parse(written).unwrap();
        assert_eq!(abs.resolve(Path::new("/home/u")), PathBuf::from(written));
        assert_eq!(abs.written(), written);
        assert!(ViewFile::parse(r"\x\y").is_none());
    }

    fn with_video() -> Registry {
        reg(&[("panel-view.video.kind", "program"), ("panel-view.video.command", "pattern")]).0
    }

    #[test]
    fn person_actions_switch_fold_and_resize() {
        let r = with_video();
        let mut p = Panel::new(&r);
        let t = TabFold::default();
        assert_eq!(p.view(), "workflow");
        assert_eq!(
            p.act(&t, &r, PersonAction::NextView),
            Ok(Change::View { from: "workflow".into(), to: "todo".into() })
        );
        assert_eq!(p.act(&t, &r, PersonAction::NextView).map(|_| p.view().to_string()), Ok("diagram".into()));
        assert_eq!(p.act(&t, &r, PersonAction::NextView).map(|_| p.view().to_string()), Ok("video".into()));
        assert_eq!(p.act(&t, &r, PersonAction::NextView).map(|_| p.view().to_string()), Ok("workflow".into()));
        assert_eq!(p.act(&t, &r, PersonAction::PrevView).map(|_| p.view().to_string()), Ok("video".into()));
        assert_eq!(p.act(&t, &r, PersonAction::Select("video".into())), Ok(Change::Nothing));
        assert_eq!(p.act(&t, &r, PersonAction::Select("gone".into())), Err(Refused::UnknownView("gone".into())));
        assert_eq!(p.view(), "video");
        assert_eq!(p.act(&t, &r, PersonAction::Fold), Ok(Change::Folded));
        assert_eq!(p.act(&t, &r, PersonAction::Fold), Ok(Change::Nothing));
        assert_eq!(p.standing(), Standing::Folded);
        assert_eq!(p.act(&t, &r, PersonAction::Unfold), Ok(Change::Unfolded));
        assert_eq!(p.standing(), Standing::Open);
        assert_eq!(p.act(&t, &r, PersonAction::FoldWhenEmpty), Ok(Change::Standing(Standing::Auto)));
        assert_eq!(t, TabFold::default());
        assert_eq!(p.act(&t, &r, PersonAction::Resize(20)), Ok(Change::Rows(20)));
        assert_eq!(p.act(&t, &r, PersonAction::Resize(1)), Ok(Change::Rows(MIN_ROWS)));
        assert_eq!(p.act(&t, &r, PersonAction::Resize(999)), Ok(Change::Rows(MAX_ROWS)));
        assert_eq!(p.act(&t, &r, PersonAction::Resize(999)), Ok(Change::Nothing));
    }

    #[test]
    fn switching_needs_a_shown_view() {
        let (r, _) = reg(&[
            ("panel-view.workflow.hidden", "true"),
            ("panel-view.todo.hidden", "true"),
            ("panel-view.diagram.hidden", "true"),
        ]);
        let mut p = Panel::new(&r);
        let t = TabFold::default();
        assert_eq!(p.act(&t, &r, PersonAction::NextView), Err(Refused::NoView));
        assert_eq!(
            p.act(&t, &r, PersonAction::Select("todo".into())),
            Ok(Change::View { from: "workflow".into(), to: "todo".into() })
        );
    }

    #[test]
    fn the_persons_fold_holds_in_every_tab_and_a_tab_switch_never_starts_or_stops_a_program() {
        let r = with_video();
        let mut p = Panel::new(&r);
        let (mut a, mut b) = (TabFold::default(), TabFold::default());
        assert!(!a.first_frame(&p, &r, false));
        assert!(b.first_frame(&p, &r, true));
        let rows = |p: &Panel| (p.placed_rows(&a, &r, 40), p.placed_rows(&b, &r, 40));
        assert_eq!(rows(&p), (DEFAULT_ROWS, 1));
        assert_eq!(p.act(&a, &r, PersonAction::Fold), Ok(Change::Folded));
        assert_eq!(rows(&p), (1, 1));
        assert_eq!(p.act(&b, &r, PersonAction::Unfold), Ok(Change::Unfolded));
        assert_eq!(rows(&p), (DEFAULT_ROWS, DEFAULT_ROWS));
        assert_eq!(p.act(&a, &r, PersonAction::FoldWhenEmpty), Ok(Change::Standing(Standing::Auto)));
        assert_eq!(rows(&p), (DEFAULT_ROWS, 1));
        let _ = p.act(&a, &r, PersonAction::Select("video".into()));
        for s in Standing::ALL {
            p.standing = s;
            assert_eq!(p.program(&a, &r), p.program(&b, &r), "{s:?}");
            assert_eq!(p.folded(&a, &r), p.folded(&b, &r), "{s:?}");
            assert_eq!(p.program(&a, &r).is_some(), s != Standing::Folded, "{s:?}");
        }
        let _ = p.act(&a, &r, PersonAction::Select("workflow".into()));
        assert_eq!(p.program(&a, &r), None);
    }

    #[test]
    fn an_unfold_by_the_person_stays_open_in_new_tabs_without_content() {
        let r = with_video();
        let mut p = Panel::new(&r);
        let mut first = TabFold::default();
        assert!(first.first_frame(&p, &r, true));
        assert_eq!(p.act(&first, &r, PersonAction::Unfold), Ok(Change::Unfolded));
        let mut new_tab = TabFold::default();
        assert!(!new_tab.first_frame(&p, &r, true));
        assert_eq!(p.placed_rows(&new_tab, &r, 40), DEFAULT_ROWS);
        let saved = p.saved();
        assert_eq!(saved[2], (UI_FOLD_KEY, "open".to_string()));
        let back = Panel::from_saved(&r, saved.iter().map(|(k, v)| (*k, v.as_str())));
        assert!(!TabFold::default().first_frame(&back, &r, true));
        assert_eq!(p.act(&first, &r, PersonAction::FoldWhenEmpty), Ok(Change::Folded));
        assert!(TabFold::default().first_frame(&p, &r, true));
        assert_eq!(p.act(&first, &r, PersonAction::Fold), Ok(Change::Standing(Standing::Folded)));
        assert!(TabFold::default().first_frame(&p, &r, false));
    }

    #[test]
    fn events_never_change_view_fold_or_height() {
        let r = with_video();
        let events = [
            PanelEvent::Content { items: 0 },
            PanelEvent::Content { items: 7 },
            PanelEvent::ProgramOutput,
            PanelEvent::ProgramExited,
            PanelEvent::ConfigReloaded,
        ];
        for view in ["workflow", "todo", "diagram", "video"] {
            for standing in Standing::ALL {
                for auto in [None, Some(true), Some(false)] {
                    let mut p = Panel::new(&r);
                    let t = TabFold { auto };
                    let _ = p.act(&t, &r, PersonAction::Select(view.into()));
                    p.standing = standing;
                    let (p0, t0) = (p.clone(), t);
                    for e in &events {
                        let _ = p.event(&t, &r, e);
                    }
                    assert_eq!((p, t), (p0, t0));
                }
            }
        }
    }

    #[test]
    fn events_repaint_the_title_row_when_folded_and_the_body_when_open() {
        let r = with_video();
        let mut p = Panel::new(&r);
        let mut t = TabFold::default();
        assert_eq!(p.event(&t, &r, &PanelEvent::Content { items: 3 }), Repaint::Nothing);
        t.auto = Some(true);
        assert_eq!(p.event(&t, &r, &PanelEvent::Content { items: 3 }), Repaint::TitleRow(3));
        assert_eq!(p.event(&t, &r, &PanelEvent::ProgramOutput), Repaint::Nothing);
        t.auto = Some(false);
        assert_eq!(p.event(&t, &r, &PanelEvent::Content { items: 3 }), Repaint::Body);
        assert_eq!(p.event(&t, &r, &PanelEvent::ProgramOutput), Repaint::Nothing);
        let _ = p.act(&t, &r, PersonAction::Select("video".into()));
        assert_eq!(p.event(&t, &r, &PanelEvent::ProgramOutput), Repaint::Body);
        assert_eq!(p.event(&t, &r, &PanelEvent::Content { items: 3 }), Repaint::Nothing);
        let _ = p.act(&t, &r, PersonAction::Fold);
        assert_eq!(p.event(&t, &r, &PanelEvent::Content { items: 3 }), Repaint::Nothing);
        assert_eq!(p.event(&t, &r, &PanelEvent::ProgramOutput), Repaint::Nothing);
    }

    #[test]
    fn the_first_frame_decides_the_fold_once_and_later_content_does_not() {
        let r = with_video();
        let p = Panel::new(&r);
        let mut t = TabFold::default();
        assert!(t.first_frame(&p, &r, true));
        assert!(t.first_frame(&p, &r, false));
        assert_eq!(t.auto(), Some(true));
        let mut t = TabFold::default();
        assert!(!t.first_frame(&p, &r, false));
        assert!(!t.first_frame(&p, &r, true));
        assert_eq!(t.auto(), Some(false));
    }

    #[test]
    fn a_program_view_never_folds_for_being_empty() {
        let r = with_video();
        let mut p = Panel::new(&r);
        let mut t = TabFold::default();
        assert!(t.first_frame(&p, &r, true));
        let _ = p.act(&t, &r, PersonAction::Select("video".into()));
        assert_eq!(p.folded(&t, &r), Some(false));
        assert!(!TabFold::default().first_frame(&p, &r, true));
        let missing = Panel::from_saved(&Registry::default(), [(UI_VIEW_KEY, "video")]);
        assert_eq!(missing.view(), "workflow");
    }

    #[test]
    fn saved_state_round_trips_and_ignores_what_it_does_not_know() {
        let r = with_video();
        let mut p = Panel::new(&r);
        let t = TabFold::default();
        let _ = p.act(&t, &r, PersonAction::Select("video".into()));
        let _ = p.act(&t, &r, PersonAction::Resize(17));
        for s in Standing::ALL {
            p.standing = s;
            let saved = p.saved();
            assert_eq!(saved.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [UI_VIEW_KEY, UI_ROWS_KEY, UI_FOLD_KEY]);
            let back = Panel::from_saved(&r, saved.iter().map(|(k, v)| (*k, v.as_str())));
            assert_eq!(back, p);
        }
        let odd = Panel::from_saved(
            &r,
            [(UI_ROWS_KEY, "x"), (UI_FOLD_KEY, "?"), ("panel-fold", "folded"), ("other", "1"), (UI_ROWS_KEY, "2")],
        );
        assert_eq!((odd.rows(), odd.standing()), (MIN_ROWS, Standing::Auto));
        assert_eq!(Panel::new(&r).rows(), DEFAULT_ROWS);
    }

    #[test]
    fn placed_rows_keep_the_top_part_and_fold_to_the_title_row() {
        let r = with_video();
        let mut p = Panel::new(&r);
        let t = TabFold::default();
        assert_eq!(p.placed_rows(&t, &r, 40), 1);
        let _ = p.act(&t, &r, PersonAction::Unfold);
        assert_eq!(p.placed_rows(&t, &r, 40), DEFAULT_ROWS);
        assert_eq!(p.placed_rows(&t, &r, TOP_MIN_ROWS + 8), 8);
        assert_eq!(p.placed_rows(&t, &r, TOP_MIN_ROWS + MIN_ROWS), MIN_ROWS);
        assert_eq!(p.placed_rows(&t, &r, TOP_MIN_ROWS + MIN_ROWS - 1), 1);
        assert_eq!(p.placed_rows(&t, &r, TOP_MIN_ROWS), 0);
        assert_eq!(p.rows(), DEFAULT_ROWS);
        let _ = p.act(&t, &r, PersonAction::Fold);
        assert_eq!(p.placed_rows(&t, &r, 40), 1);
    }

    #[test]
    fn a_hidden_panel_never_draws() {
        let t0 = Instant::now();
        let mut g = Gate::new(30);
        let hidden = [
            Visibility::default(),
            Visibility { folded: true, ..Visibility::shown() },
            Visibility { covered: true, ..Visibility::shown() },
            Visibility { sidebar_hidden: true, ..Visibility::shown() },
            Visibility { minimised: true, ..Visibility::shown() },
            Visibility { occluded: true, ..Visibility::shown() },
        ];
        for (i, v) in hidden.iter().enumerate() {
            for ms in 0..1000 {
                assert_eq!(g.ask(t0 + Duration::from_millis(ms + 1000 * i as u64), *v), Draw::Stopped);
            }
        }
        assert_eq!(g.last, None);
    }

    fn drawn_by_schedule(fps: u32, t0: Instant, span: Duration) -> Vec<Instant> {
        let mut g = Gate::new(fps);
        let (mut now, mut out) = (t0, vec![]);
        while now < t0 + span {
            match g.ask(now, Visibility::shown()) {
                Draw::Now => out.push(now),
                Draw::At(next) => now = next,
                Draw::Stopped => panic!("shown panel stopped"),
            }
        }
        out
    }

    #[test]
    fn the_gate_never_exceeds_its_rate_in_any_second() {
        let t0 = Instant::now();
        for fps in [1, 3, 4, 7, 10, 24, 30] {
            let first = drawn_by_schedule(fps, t0, Duration::from_secs(1));
            assert_eq!(first.len() as u32, fps, "{fps}");
            let long = drawn_by_schedule(fps, t0, Duration::from_secs(5));
            for w in long.windows(fps as usize + 1) {
                assert!(w[fps as usize] - w[0] >= Duration::from_secs(1), "{fps}");
            }
            let mut g = Gate::new(fps);
            let by_ms = (0..1000).filter(|ms| g.ask(t0 + Duration::from_millis(*ms), Visibility::shown()) == Draw::Now);
            assert_eq!(by_ms.count() as u32, fps, "{fps}");
        }
    }

    #[test]
    fn the_gate_names_the_next_moment_and_a_late_record_cannot_move_it_back() {
        let t0 = Instant::now();
        let mut g = Gate::new(10);
        assert_eq!(g.ask(t0, Visibility::shown()), Draw::Now);
        assert_eq!(
            g.ask(t0 + Duration::from_millis(30), Visibility::shown()),
            Draw::At(t0 + Duration::from_millis(100))
        );
        assert_eq!(g.ask(t0 + Duration::from_millis(100), Visibility::shown()), Draw::Now);
        g.drawn(t0);
        assert_eq!(
            g.ask(t0 + Duration::from_millis(150), Visibility::shown()),
            Draw::At(t0 + Duration::from_millis(200))
        );
        assert_eq!(Gate::new(0).interval(), Duration::from_secs(1));
        assert_eq!(Gate::new(1000).interval(), Duration::from_nanos(33_333_334));
        assert_eq!(Gate::new(7).interval(), Duration::from_nanos(142_857_143));
    }

    #[test]
    fn a_panel_shown_again_draws_at_once_when_its_interval_passed() {
        let t0 = Instant::now();
        let mut g = Gate::new(10);
        assert_eq!(g.ask(t0, Visibility::shown()), Draw::Now);
        let covered = Visibility { covered: true, ..Visibility::shown() };
        assert_eq!(g.ask(t0 + Duration::from_millis(50), covered), Draw::Stopped);
        assert_eq!(g.ask(t0 + Duration::from_millis(500), Visibility::shown()), Draw::Now);
    }

    #[test]
    fn built_in_views_draw_at_their_own_low_rate() {
        let r = with_video();
        assert_eq!(Gate::for_view(r.get("workflow").unwrap()).interval(), Duration::from_millis(250));
        assert_eq!(Gate::for_view(r.get("video").unwrap()).interval(), Duration::from_millis(100));
    }

    const SITUATIONS: [Situation; 19] = [
        Situation::Shown,
        Situation::Resumed,
        Situation::ViewSwitchedAway,
        Situation::Folded,
        Situation::SidebarHiddenByPerson,
        Situation::PanelOff,
        Situation::ViewRemoved,
        Situation::KindChanged,
        Situation::SidebarUndockedByWidth,
        Situation::Squeezed,
        Situation::Covered,
        Situation::Minimised,
        Situation::Occluded,
        Situation::TabClosed,
        Situation::PaneClosed,
        Situation::WindowClosed,
        Situation::Quit,
        Situation::ProgramExited,
        Situation::CommandChanged,
    ];

    #[test]
    fn the_program_lifecycle_follows_the_persons_choices() {
        use ProgramStep::*;
        use Situation::*;
        let running = [
            (Shown, ResumeDrawing),
            (Resumed, ResumeDrawing),
            (ViewSwitchedAway, End),
            (Folded, End),
            (SidebarHiddenByPerson, End),
            (PanelOff, End),
            (ViewRemoved, End),
            (KindChanged, End),
            (SidebarUndockedByWidth, StopDrawing),
            (Squeezed, StopDrawing),
            (Covered, StopDrawing),
            (Minimised, StopDrawing),
            (Occluded, StopDrawing),
            (TabClosed, KeepRunning),
            (PaneClosed, KeepRunning),
            (WindowClosed, End),
            (Quit, End),
            (ProgramExited, ShowExited),
            (CommandChanged, HoldNewCommand),
        ];
        assert_eq!(running.map(|(s, _)| s), SITUATIONS);
        for (s, want) in running {
            for confirmed in [true, false] {
                assert_eq!(program_step(s, true, confirmed), want, "{s:?} running");
            }
        }
        for s in SITUATIONS {
            for confirmed in [true, false] {
                let got = program_step(s, false, confirmed);
                let want = match s {
                    Shown if confirmed => Start,
                    Shown | CommandChanged => AskFirst,
                    _ => Nothing,
                };
                assert_eq!(got, want, "{s:?} stopped, confirmed {confirmed}");
            }
        }
        assert_eq!(END_STEPS.first(), Some(&EndStep::Hangup));
        assert_eq!(END_STEPS.last(), Some(&EndStep::Kill));
        let waits: Duration =
            END_STEPS.iter().map(|s| if let EndStep::Wait(d) = s { *d } else { Duration::ZERO }).sum();
        assert_eq!(waits, Duration::from_secs(4));
    }

    #[test]
    fn a_command_counts_as_confirmed_only_after_the_persons_enter_for_that_text() {
        let a = cmd("pattern --a");
        let b = cmd("pattern --b");
        let mut c = Confirmed::default();
        assert!(!c.has(&a));
        c.person_confirmed(&a);
        assert!(c.has(&a) && !c.has(&b));
        assert_eq!(program_step(Situation::Shown, false, c.has(&b)), ProgramStep::AskFirst);
        assert_ne!(cmd("\"a b\"").digest(), cmd("a b").digest());
    }

    #[test]
    fn confirmations_survive_a_restart_as_hashes_and_a_changed_command_is_not_confirmed() {
        let a = cmd("pattern --a");
        let mut c = Confirmed::default();
        c.person_confirmed(&a);
        c.person_confirmed(&a);
        let (key, value) = c.saved();
        assert_eq!(key, UI_CONFIRMED_KEY);
        assert!(!value.contains("pattern"));
        let back = Confirmed::from_saved(&value);
        assert_eq!(back, c);
        assert!(back.has(&a));
        assert!(!back.has(&cmd("pattern --a --b")));
        assert_eq!(program_step(Situation::Shown, false, back.has(&cmd("pattern --a2"))), ProgramStep::AskFirst);
        let odd = Confirmed::from_saved(&format!("x, {}, {}", "A".repeat(64), value));
        assert_eq!(odd, c);
        let mut many = Confirmed::default();
        for n in 0..MAX_CONFIRMED + 4 {
            many.person_confirmed(&cmd(&format!("p{n}")));
        }
        assert!(!many.has(&cmd("p0")) && many.has(&cmd(&format!("p{}", MAX_CONFIRMED + 3))));
        assert_eq!(Confirmed::from_saved(&many.saved().1), many);
    }
}
