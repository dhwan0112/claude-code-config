use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::panelusage::{self, Series};

pub const ORDER_KEY: &str = "panel-view-order";
pub const VIEW_PREFIX: &str = "panel-view.";
pub const RECOMMENDED_DEFAULT: &str = "workflow";
pub const FAULTY_WORD: &str = "error";

pub const MIN_ROWS: u16 = 5;
pub const MAX_ROWS: u16 = 60;
pub const DEFAULT_ROWS: u16 = 14;
pub const TOP_MIN_ROWS: u16 = 8;

pub const PROGRAM_FPS_DEFAULT: u32 = 10;
pub const MAX_FPS: u32 = 30;
pub const MAX_CONFIRMED: usize = 16;
pub const UI_VIEW_KEY: &str = "sidebar-panel-view";
pub const UI_ROWS_KEY: &str = "sidebar-panel-rows";
pub const UI_FOLD_KEY: &str = "sidebar-panel-fold";
pub const UI_CONFIRMED_KEY: &str = "sidebar-panel-confirmed";

pub const TAIL_LINES: u32 = 40;
pub const TAIL_LINES_MOST: u32 = 200;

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

    fn digest(&self) -> String {
        let framed: String = self.words.iter().map(|w| format!("{}:{w}\n", w.len())).collect();
        haetty_update::hash::sha256_hex(framed.as_bytes())
    }

    pub fn shown(&self) -> String {
        self.words
            .iter()
            .map(|w| if w.contains([' ', '\t']) || w.is_empty() { format!("\"{w}\"") } else { w.clone() })
            .collect::<Vec<_>>()
            .join(" ")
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
    Usage,
    Tail,
    Notes,
}

impl Kind {
    pub const ALL: [Kind; 7] =
        [Kind::Workflow, Kind::Todo, Kind::Diagram, Kind::Program, Kind::Usage, Kind::Tail, Kind::Notes];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Workflow => "workflow",
            Kind::Todo => "todo",
            Kind::Diagram => "diagram",
            Kind::Program => "program",
            Kind::Usage => "usage",
            Kind::Tail => "tail",
            Kind::Notes => "notes",
        }
    }

    fn parse(v: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == v.trim().to_ascii_lowercase())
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
    Usage { series: Vec<Series>, samples: u32 },
    Tail { file: ViewFile, lines: u32 },
    Notes { file: ViewFile, wrap: bool },
    Faulty { kind: Option<Kind>, first: PanelViewError, more: usize },
}

impl Content {
    pub fn kind(&self) -> Option<Kind> {
        match self {
            Content::Workflow => Some(Kind::Workflow),
            Content::Todo { .. } => Some(Kind::Todo),
            Content::Diagram { .. } => Some(Kind::Diagram),
            Content::Program { .. } => Some(Kind::Program),
            Content::Usage { .. } => Some(Kind::Usage),
            Content::Tail { .. } => Some(Kind::Tail),
            Content::Notes { .. } => Some(Kind::Notes),
            Content::Faulty { kind, .. } => *kind,
        }
    }

    pub fn word(&self) -> &'static str {
        match self {
            Content::Faulty { .. } => FAULTY_WORD,
            _ => self.kind().map_or("", Kind::name),
        }
    }

    pub fn program(&self) -> Option<(&ProgramCommand, u32)> {
        match self {
            Content::Program { command, fps } => Some((command, *fps)),
            _ => None,
        }
    }

    pub fn file(&self) -> Option<&ViewFile> {
        match self {
            Content::Todo { file } | Content::Diagram { file } => file.as_ref(),
            Content::Tail { file, .. } | Content::Notes { file, .. } => Some(file),
            _ => None,
        }
    }

    pub fn tail_lines(&self) -> Option<usize> {
        match self {
            Content::Tail { lines, .. } => Some(*lines as usize),
            _ => None,
        }
    }

    pub fn notes_wrap(&self) -> Option<bool> {
        match self {
            Content::Notes { wrap, .. } => Some(*wrap),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Kind,
    Command,
    File,
    Fps,
    Series,
    Samples,
    Lines,
    Wrap,
    Title,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Takes {
    Kind,
    Command,
    Path,
    Number { min: u32, max: u32 },
    SeriesList,
    Text,
    Bool,
}

impl Field {
    const ALL: [Field; 10] = [
        Field::Kind,
        Field::Command,
        Field::File,
        Field::Fps,
        Field::Series,
        Field::Samples,
        Field::Lines,
        Field::Wrap,
        Field::Title,
        Field::Hidden,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Field::Kind => "kind",
            Field::Command => "command",
            Field::File => "file",
            Field::Fps => "fps",
            Field::Series => "series",
            Field::Samples => "samples",
            Field::Lines => "lines",
            Field::Wrap => "wrap",
            Field::Title => "title",
            Field::Hidden => "hidden",
        }
    }

    fn takes(self) -> Takes {
        match self {
            Field::Kind => Takes::Kind,
            Field::Command => Takes::Command,
            Field::File => Takes::Path,
            Field::Fps => Takes::Number { min: 1, max: MAX_FPS },
            Field::Series => Takes::SeriesList,
            Field::Samples => Takes::Number { min: panelusage::LEAST, max: panelusage::MOST },
            Field::Lines => Takes::Number { min: 1, max: TAIL_LINES_MOST },
            Field::Title => Takes::Text,
            Field::Wrap | Field::Hidden => Takes::Bool,
        }
    }

    fn parse(name: &str) -> Option<Field> {
        Field::ALL.into_iter().find(|f| f.name() == name)
    }

    fn key(self, view: &str) -> String {
        format!("{VIEW_PREFIX}{view}.{}", self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    field: Field,
    required: bool,
}

const fn needs(field: Field) -> Key {
    Key { field, required: true }
}

const fn may(field: Field) -> Key {
    Key { field, required: false }
}

const COMMON: [Field; 3] = [Field::Kind, Field::Title, Field::Hidden];
const KEYS: [(Kind, &[Key]); 7] = [
    (Kind::Workflow, &[]),
    (Kind::Todo, &[may(Field::File)]),
    (Kind::Diagram, &[needs(Field::File)]),
    (Kind::Program, &[needs(Field::Command), may(Field::Fps)]),
    (Kind::Usage, &[may(Field::Series), may(Field::Samples)]),
    (Kind::Tail, &[needs(Field::File), may(Field::Lines)]),
    (Kind::Notes, &[needs(Field::File), may(Field::Wrap)]),
];

fn keys_of(kind: Kind) -> &'static [Key] {
    KEYS.iter().find(|(k, _)| *k == kind).map_or(&[], |(_, keys)| keys)
}

fn accepts(kind: Kind, field: Field) -> bool {
    COMMON.contains(&field) || keys_of(kind).iter().any(|k| k.field == field)
}

fn listed(words: &[String]) -> String {
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

fn kinds_listed() -> String {
    listed(&Kind::ALL.map(|k| k.name().to_string()))
}

fn keys_listed() -> String {
    let words: Vec<String> = Field::ALL.iter().map(|f| format!(".{}", f.name())).collect();
    format!("{VIEW_PREFIX}NAME{}", listed(&words))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub name: String,
    pub title: String,
    pub hidden: bool,
    pub content: Content,
    pub mistake: Option<(PanelViewError, usize)>,
}

impl View {
    fn built_in(name: &str, title: &str, content: Content) -> View {
        View { name: name.into(), title: title.into(), hidden: false, content, mistake: None }
    }

    pub fn mistake_rows(&self) -> u16 {
        u16::from(self.mistake.is_some())
    }

    fn folds_when_empty(&self) -> bool {
        !matches!(self.content, Content::Program { .. } | Content::Usage { .. } | Content::Faulty { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelViewError {
    NotFromUser { key: String },
    UnknownKey { key: String },
    UnknownField { name: String, field: String },
    BadName { key: String, name: String },
    UnknownKind { name: String, value: String },
    MissingKind { name: String },
    BuiltInKind { name: String, kind: Kind },
    MissingKey { name: String, field: Field, kind: Kind },
    NotForKind { name: String, field: Field, kind: Kind },
    EmptyCommand { name: String },
    ClaudeCommand { name: String },
    BadFile { name: String },
    BadNumber { name: String, field: Field, min: u32, max: u32, value: String },
    BadSeries { name: String, value: String },
    BadBool { name: String, field: Field, value: String },
    ControlCharacter { name: String, field: Field },
    UnknownView { key: &'static str, name: String },
}

impl PanelViewError {
    fn hides_the_view(&self) -> bool {
        match self {
            PanelViewError::UnknownKind { .. }
            | PanelViewError::MissingKind { .. }
            | PanelViewError::BuiltInKind { .. }
            | PanelViewError::MissingKey { .. }
            | PanelViewError::EmptyCommand { .. }
            | PanelViewError::ClaudeCommand { .. }
            | PanelViewError::BadFile { .. } => true,
            PanelViewError::NotFromUser { .. }
            | PanelViewError::UnknownKey { .. }
            | PanelViewError::UnknownField { .. }
            | PanelViewError::BadName { .. }
            | PanelViewError::NotForKind { .. }
            | PanelViewError::BadNumber { .. }
            | PanelViewError::BadSeries { .. }
            | PanelViewError::BadBool { .. }
            | PanelViewError::ControlCharacter { .. }
            | PanelViewError::UnknownView { .. } => false,
        }
    }
}

impl fmt::Display for PanelViewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PanelViewError::NotFromUser { key } => {
                write!(f, "{key}: panel views are read only from your own config file")
            }
            PanelViewError::UnknownKey { key } => {
                write!(f, "unknown setting {key:?} ({}; {ORDER_KEY})", keys_listed())
            }
            PanelViewError::UnknownField { name, field } => {
                write!(
                    f,
                    "unknown setting {:?} ({}; {ORDER_KEY})",
                    format!("{VIEW_PREFIX}{name}.{field}"),
                    keys_listed()
                )
            }
            PanelViewError::BadName { key, name } => {
                write!(f, "{key}: {name:?} is not a view name (letters, digits, \".\", \"_\" and \"-\" only)")
            }
            PanelViewError::UnknownKind { name, value } => {
                write!(f, "{} is {}, not {value:?}", Field::Kind.key(name), kinds_listed())
            }
            PanelViewError::MissingKind { name } => {
                write!(f, "panel-view.{name}: no {} line ({})", Field::Kind.key(name), kinds_listed())
            }
            PanelViewError::BuiltInKind { name, kind } => {
                write!(f, "panel-view.{name} is the built-in {kind} view: its kind cannot change (use another name)")
            }
            PanelViewError::MissingKey { name, field, kind } => {
                write!(f, "panel-view.{name} is a {kind} view without {}", field.key(name))
            }
            PanelViewError::NotForKind { name, field, kind } => {
                write!(f, "{} does not apply to a {kind} view", field.key(name))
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
            PanelViewError::BadNumber { name, field, min, max, value } => {
                write!(f, "{} is a number from {min} to {max}, not {value:?}", field.key(name))
            }
            PanelViewError::BadSeries { name, value } => {
                let known = listed(&Series::ALL.map(|s| s.name().to_string()));
                write!(f, "{} is a list of {known}, not {value:?}", Field::Series.key(name))
            }
            PanelViewError::BadBool { name, field, value } => {
                write!(f, "{} is true or false, not {value:?}", field.key(name))
            }
            PanelViewError::ControlCharacter { name, field } => {
                write!(f, "{} has a control character", field.key(name))
            }
            PanelViewError::UnknownView { key, name } => write!(f, "{key}: no panel view named {name:?}"),
        }
    }
}

impl PanelViewError {
    pub fn short(&self, room: usize) -> String {
        let with = |text: String, value: &str| {
            let full = format!("{text}, not {value:?}");
            if crate::ui::width(&full) <= room {
                full
            } else {
                text
            }
        };
        let word = |w: &str, rest: &str| {
            let left = room.saturating_sub(crate::ui::width(rest));
            format!("{}{rest}", crate::ui::fit(w, left))
        };
        match self {
            PanelViewError::NotFromUser { .. } => "only your own config file sets this".into(),
            PanelViewError::UnknownKey { key } => word(key, " is not a setting"),
            PanelViewError::UnknownField { field, .. } => word(field, " is not a setting of a view"),
            PanelViewError::BadName { name, .. } => word(name, " is not a view name"),
            PanelViewError::UnknownKind { value, .. } => {
                let full = format!("kind: {value:?} is not known");
                if crate::ui::width(&full) <= room {
                    full
                } else {
                    "kind is not known".into()
                }
            }
            PanelViewError::MissingKind { .. } => "no kind line".into(),
            PanelViewError::BuiltInKind { .. } => "kind cannot change: it is built in".into(),
            PanelViewError::MissingKey { field, kind, .. } => format!("a {kind} view needs a {} line", field.name()),
            PanelViewError::NotForKind { field, kind, .. } => format!("{} is not for a {kind} view", field.name()),
            PanelViewError::EmptyCommand { .. } => "command is empty".into(),
            PanelViewError::ClaudeCommand { .. } => "command runs Claude Code: use a tab".into(),
            PanelViewError::BadFile { .. } => "file needs a full path or ~/".into(),
            PanelViewError::BadNumber { field, min, max, value, .. } => {
                with(format!("{} is a number from {min} to {max}", field.name()), value)
            }
            PanelViewError::BadSeries { .. } => "series has an unknown name".into(),
            PanelViewError::BadBool { field, value, .. } => with(format!("{} is true or false", field.name()), value),
            PanelViewError::ControlCharacter { field, .. } => format!("{} has a control character", field.name()),
            PanelViewError::UnknownView { name, .. } => word(name, " is not a view"),
        }
    }

    pub fn logged(&self) -> String {
        let of = |name: &str, what: &str| format!("panel view {name}: refused ({what})");
        match self {
            PanelViewError::NotFromUser { .. } => "a panel setting from outside the config file: refused".into(),
            PanelViewError::UnknownKey { .. } => "a panel setting: refused (unknown)".into(),
            PanelViewError::BadName { .. } => "a panel setting: refused (view name)".into(),
            PanelViewError::UnknownView { key, .. } => format!("{key}: refused (no such view)"),
            PanelViewError::UnknownField { name, .. } => of(name, "unknown setting"),
            PanelViewError::UnknownKind { name, .. } | PanelViewError::BuiltInKind { name, .. } => of(name, "kind"),
            PanelViewError::MissingKind { name } => of(name, "no kind"),
            PanelViewError::MissingKey { name, field, .. } => of(name, &format!("no {}", field.name())),
            PanelViewError::EmptyCommand { name } | PanelViewError::ClaudeCommand { name } => of(name, "command"),
            PanelViewError::BadFile { name } => of(name, "file"),
            PanelViewError::BadSeries { name, .. } => of(name, "series"),
            PanelViewError::NotForKind { name, field, .. }
            | PanelViewError::BadNumber { name, field, .. }
            | PanelViewError::BadBool { name, field, .. }
            | PanelViewError::ControlCharacter { name, field } => of(name, field.name()),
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
    series: Option<Vec<Series>>,
    samples: Option<u32>,
    lines: Option<u32>,
    wrap: Option<bool>,
    title: Option<String>,
    hidden: Option<bool>,
    refused: Vec<Field>,
    faults: Vec<(Option<Field>, PanelViewError)>,
}

impl Draft {
    fn has(&self, field: Field) -> bool {
        match field {
            Field::Kind => self.kind.is_some(),
            Field::Command => self.command.is_some(),
            Field::File => self.file.is_some(),
            Field::Fps => self.fps.is_some(),
            Field::Series => self.series.is_some(),
            Field::Samples => self.samples.is_some(),
            Field::Lines => self.lines.is_some(),
            Field::Wrap => self.wrap.is_some(),
            Field::Title => self.title.is_some(),
            Field::Hidden => self.hidden.is_some(),
        }
    }

    fn drop_refused_looks(&mut self) {
        for field in &self.refused {
            match field {
                Field::Fps => self.fps = None,
                Field::Series => self.series = None,
                Field::Samples => self.samples = None,
                Field::Lines => self.lines = None,
                Field::Wrap => self.wrap = None,
                Field::Title => self.title = None,
                Field::Hidden => self.hidden = None,
                Field::Kind | Field::Command | Field::File => {}
            }
        }
    }

    fn set(&mut self, field: Field, v: &str) -> Result<(), PanelViewError> {
        let name = || self.name.clone();
        match field.takes() {
            Takes::Kind => {
                let kind = Kind::parse(v);
                self.kind =
                    Some(kind.ok_or_else(|| PanelViewError::UnknownKind { name: name(), value: v.to_string() })?);
            }
            Takes::Command => {
                self.command = Some(ProgramCommand::from_file(v).map_err(|p| match p {
                    CommandProblem::Empty => PanelViewError::EmptyCommand { name: name() },
                    CommandProblem::Claude => PanelViewError::ClaudeCommand { name: name() },
                })?);
            }
            Takes::Path => {
                self.file = Some(ViewFile::parse(v).ok_or_else(|| PanelViewError::BadFile { name: name() })?);
            }
            Takes::Number { min, max } => {
                let n = v.parse::<u32>().ok().filter(|n| (min..=max).contains(n));
                let bad = || PanelViewError::BadNumber { name: name(), field, min, max, value: v.to_string() };
                let n = Some(n.ok_or_else(bad)?);
                match field {
                    Field::Samples => self.samples = n,
                    Field::Lines => self.lines = n,
                    _ => self.fps = n,
                }
            }
            Takes::SeriesList => {
                let bad = || PanelViewError::BadSeries { name: name(), value: v.to_string() };
                self.series = Some(Series::list(v).ok_or_else(bad)?);
            }
            Takes::Text if v.chars().any(char::is_control) => {
                return Err(PanelViewError::ControlCharacter { name: name(), field });
            }
            Takes::Text => self.title = Some(v.to_string()),
            Takes::Bool => {
                let bad = || PanelViewError::BadBool { name: name(), field, value: v.to_string() };
                let on = Some(parse_bool(v).ok_or_else(bad)?);
                match field {
                    Field::Wrap => self.wrap = on,
                    _ => self.hidden = on,
                }
            }
        }
        Ok(())
    }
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
    crate::config::parse_bool(v.trim())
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
        let d = self.draft(name);
        let known = Field::parse(field);
        let got = match known {
            Some(f) => d.set(f, value.trim()).inspect_err(|_| d.refused.push(f)),
            None => Err(PanelViewError::UnknownField { name: d.name.clone(), field: field.to_string() }),
        };
        got.inspect_err(|e| d.faults.push((known, e.clone())))
    }

    fn draft(&mut self, name: String) -> &mut Draft {
        let i = self.drafts.iter().position(|x| x.name == name).unwrap_or_else(|| {
            self.drafts.push(Draft { name, ..Default::default() });
            self.drafts.len() - 1
        });
        &mut self.drafts[i]
    }

    fn finish(self, mut bad: Vec<PanelViewError>) -> Registry {
        let mut views = built_in();
        for mut d in self.drafts {
            let base = views.iter().position(|v| v.name == d.name);
            let base_view = base.map(|i| &views[i]);
            let built_in = base_view.and_then(|v| v.content.kind());
            let (kind, found) = check(&d, built_in);
            if let Some(kind) = kind {
                for (field, e) in &mut d.faults {
                    let Some(field) = field.filter(|f| !accepts(kind, *f)) else { continue };
                    let unfit = PanelViewError::NotForKind { name: d.name.clone(), field, kind };
                    bad.iter_mut().filter(|b| *b == e).for_each(|b| *b = unfit.clone());
                    *e = unfit;
                }
            }
            bad.extend(found.iter().cloned());
            d.drop_refused_looks();
            let faults: Vec<&PanelViewError> = d.faults.iter().map(|(_, e)| e).chain(&found).collect();
            let more = faults.len().saturating_sub(1);
            let (content, mistake) = match (faults.iter().find(|e| e.hides_the_view()), kind) {
                (Some(first), _) => (Content::Faulty { kind, first: (*first).clone(), more }, None),
                (None, Some(kind)) => (content_of(&d, kind), faults.first().map(|e| ((*e).clone(), more))),
                (None, None) => continue,
            };
            let view = View {
                title: d.title.clone().or_else(|| base_view.map(|v| v.title.clone())).unwrap_or(d.name.clone()),
                hidden: d.hidden.unwrap_or(false),
                name: d.name,
                content,
                mistake,
            };
            match base {
                Some(i) => views[i] = view,
                None => views.push(view),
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
        Registry { views: ordered, default, mistakes: bad }
    }
}

fn built_in() -> Vec<View> {
    vec![
        View::built_in("workflow", "Workflow", Content::Workflow),
        View::built_in("todo", "To-do", Content::Todo { file: None }),
        View::built_in("diagram", "Diagram", Content::Diagram { file: None }),
    ]
}

fn check(d: &Draft, built_in: Option<Kind>) -> (Option<Kind>, Vec<PanelViewError>) {
    let name = || d.name.clone();
    let kind = match (d.kind, built_in) {
        (Some(written), Some(own)) if written != own => {
            return (Some(own), vec![PanelViewError::BuiltInKind { name: name(), kind: own }]);
        }
        (written, own) => own.or(written),
    };
    let Some(kind) = kind else {
        let missing = (!d.refused.contains(&Field::Kind)).then(|| PanelViewError::MissingKind { name: name() });
        return (None, missing.into_iter().collect());
    };
    let written = |f: Field| d.has(f) || d.refused.contains(&f);
    let extra = Field::ALL
        .into_iter()
        .filter(|f| d.has(*f) && !d.refused.contains(f) && !accepts(kind, *f))
        .map(|field| PanelViewError::NotForKind { name: name(), field, kind });
    let missing = keys_of(kind)
        .iter()
        .filter(|k| k.required && built_in.is_none() && !written(k.field))
        .map(|k| PanelViewError::MissingKey { name: name(), field: k.field, kind });
    (Some(kind), extra.chain(missing).collect())
}

fn content_of(d: &Draft, kind: Kind) -> Content {
    let missing = |field| PanelViewError::MissingKey { name: d.name.clone(), field, kind };
    match (kind, &d.command) {
        (Kind::Workflow, _) => Content::Workflow,
        (Kind::Todo, _) => Content::Todo { file: d.file.clone() },
        (Kind::Diagram, _) => Content::Diagram { file: d.file.clone() },
        (Kind::Program, Some(command)) => {
            Content::Program { command: command.clone(), fps: d.fps.unwrap_or(PROGRAM_FPS_DEFAULT) }
        }
        (Kind::Usage, _) => Content::Usage {
            series: d.series.clone().unwrap_or_else(|| Series::ALL.to_vec()),
            samples: d.samples.unwrap_or(panelusage::DEFAULT),
        },
        (Kind::Tail, _) => match &d.file {
            Some(file) => Content::Tail { file: file.clone(), lines: d.lines.unwrap_or(TAIL_LINES) },
            None => Content::Faulty { kind: Some(kind), first: missing(Field::File), more: 0 },
        },
        (Kind::Notes, _) => match &d.file {
            Some(file) => Content::Notes { file: file.clone(), wrap: d.wrap.unwrap_or(true) },
            None => Content::Faulty { kind: Some(kind), first: missing(Field::File), more: 0 },
        },
        (Kind::Program, None) => Content::Faulty { kind: Some(kind), first: missing(Field::Command), more: 0 },
    }
}

#[cfg(test)]
pub fn tail_registry() -> Registry {
    let text = "panel-view.log.kind = tail\npanel-view.log.file = ~/test.log\npanel-view.log.title = Test log\n";
    parse(&UserFile { text: text.into() })
}

#[cfg(test)]
pub fn notes_registry() -> Registry {
    let text = "panel-view.n.kind = notes\npanel-view.n.file = ~/plan.md\npanel-view.n.title = Plan\n";
    parse(&UserFile { text: text.into() })
}

#[cfg(test)]
pub fn usage_registry() -> Registry {
    parse(&UserFile { text: "panel-view.u.kind = usage\n".into() })
}

pub fn parse(user: &UserFile) -> Registry {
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
    b.finish(bad)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registry {
    views: Vec<View>,
    default: String,
    mistakes: Vec<PanelViewError>,
}

impl Default for Registry {
    fn default() -> Registry {
        Builder::default().finish(vec![])
    }
}

impl Registry {
    pub fn get(&self, name: &str) -> Option<&View> {
        self.views.iter().find(|v| v.name == name)
    }

    pub fn mistakes(&self) -> &[PanelViewError] {
        &self.mistakes
    }

    pub fn default_view(&self) -> &str {
        &self.default
    }

    pub fn shown_views(&self) -> impl Iterator<Item = &View> {
        self.views.iter().filter(|v| !v.hidden)
    }

    pub fn has_usage(&self) -> bool {
        self.shown_views().any(|v| matches!(v.content, Content::Usage { .. }))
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

    pub fn current<'r>(&self, registry: &'r Registry) -> Option<&'r View> {
        registry.get(&self.view)
    }

    pub fn folded(&self, tab: &TabFold, registry: &Registry) -> Option<bool> {
        let folds = self.current(registry).is_some_and(|v| v.folds_when_empty());
        match self.standing {
            Standing::Folded => Some(true),
            Standing::Open => Some(false),
            Standing::Auto if !folds => Some(false),
            Standing::Auto => tab.auto,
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
}

impl TabFold {
    pub fn first_frame(&mut self, panel: &Panel, registry: &Registry, empty: bool) -> bool {
        if self.auto.is_none() {
            let folds = panel.current(registry).is_some_and(|v| v.folds_when_empty());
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
    pub fn bits(&self) -> u8 {
        [self.placed, self.folded, self.covered, self.sidebar_hidden, self.minimised, self.occluded]
            .iter()
            .enumerate()
            .fold(0, |acc, (i, on)| acc | (u8::from(*on) << i))
    }

    pub fn from_bits(bits: u8) -> Visibility {
        let on = |i: u8| bits & (1 << i) != 0;
        Visibility {
            placed: on(0),
            folded: on(1),
            covered: on(2),
            sidebar_hidden: on(3),
            minimised: on(4),
            occluded: on(5),
        }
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

    fn decide(&self, now: Instant, vis: Visibility) -> Draw {
        if vis.hidden() {
            return Draw::Stopped;
        }
        match self.last.map(|l| l + self.interval) {
            Some(next) if next > now => Draw::At(next),
            _ => Draw::Now,
        }
    }

    pub fn ask(&mut self, now: Instant, vis: Visibility) -> Draw {
        let d = self.decide(now, vis);
        if d == Draw::Now {
            self.last = Some(self.last.map_or(now, |l| l.max(now)));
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

    impl Registry {
        fn views(&self) -> &[View] {
            &self.views
        }
    }

    impl Visibility {
        fn shown() -> Visibility {
            Visibility { placed: true, ..Default::default() }
        }
    }

    impl Gate {
        fn interval(&self) -> Duration {
            self.interval
        }
    }

    fn cmd(text: &str) -> ProgramCommand {
        ProgramCommand::from_file(text).unwrap()
    }

    impl Panel {
        pub(crate) fn program<'r>(&self, tab: &TabFold, registry: &'r Registry) -> Option<&'r ProgramCommand> {
            match &self.current(registry)?.content {
                Content::Program { command, .. } if self.folded(tab, registry) == Some(false) => Some(command),
                _ => None,
            }
        }

        pub(crate) fn standing(&self) -> Standing {
            self.standing
        }

        pub(crate) fn placed_rows(&self, tab: &TabFold, registry: &Registry, sidebar_rows: u16) -> u16 {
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

    impl UserFile {
        pub(crate) fn of(lines: &[(&str, &str)]) -> UserFile {
            UserFile { text: lines.iter().map(|(k, v)| format!("{k} = {v}\n")).collect() }
        }
    }

    fn file(lines: &[(&str, &str)]) -> UserFile {
        UserFile::of(lines)
    }

    fn reg(lines: &[(&str, &str)]) -> (Registry, Vec<PanelViewError>) {
        let r = parse(&file(lines));
        let bad = r.mistakes().to_vec();
        (r, bad)
    }

    fn names(r: &Registry) -> Vec<&str> {
        r.views().iter().map(|v| v.name.as_str()).collect()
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
        let todo = if cfg!(windows) { r"C:\Users\u\todo.txt" } else { "/home/u/todo.txt" };
        let (r, bad) = reg(&[
            ("panel-view.video.kind", "program"),
            ("panel-view.video.command", "\"/opt/test pattern/bin\" --loop"),
            ("panel-view.video.fps", "24"),
            ("panel-view.video.title", "Test picture"),
            ("panel-view.map.kind", "diagram"),
            ("panel-view.map.file", "~/notes/map.txt"),
            ("panel-view.mine.kind", "todo"),
            ("panel-view.mine.file", todo),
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
        assert_eq!(r.get("mine").unwrap().content.kind(), Some(Kind::Todo));
    }

    #[test]
    fn a_command_keeps_its_quotes_as_written_and_other_lines_are_skipped() {
        let text = "# panel-view.x.kind = program\nnot a pair\npanel-view.v.kind = program\n\
                    panel-view.v.command = \"/a b/x\" \"--c d\"\npanel-view.w.kind = program\n\
                    panel-view.w.command = \"\"/a b/y\"\"\npanel-view.t.kind = todo\npanel-view.t.title = \"Mine\"\n";
        let r = parse(&UserFile { text: text.into() });
        let bad = r.mistakes();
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
        assert_eq!(r.get("clock").unwrap().content.kind(), Some(Kind::Program));
    }

    #[test]
    fn mistakes_give_typed_errors_and_keep_that_view_as_an_error() {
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
        let number = |v: &str| PanelViewError::BadNumber {
            name: "i".into(),
            field: Field::Fps,
            min: 1,
            max: MAX_FPS,
            value: v.into(),
        };
        let missing = |name: &str, field, kind| PanelViewError::MissingKey { name: name.into(), field, kind };
        let not_for = |name: &str, field, kind| PanelViewError::NotForKind { name: name.into(), field, kind };
        let want = [
            PanelViewError::UnknownKind { name: "a".into(), value: "movie".into() },
            PanelViewError::EmptyCommand { name: "f".into() },
            PanelViewError::ClaudeCommand { name: "g".into() },
            PanelViewError::BadFile { name: "h".into() },
            number("0"),
            number("31"),
            PanelViewError::BadBool { name: "j".into(), field: Field::Hidden, value: "maybe".into() },
            PanelViewError::UnknownField { name: "k".into(), field: "size".into() },
            PanelViewError::BadName { key: "panel-view.bad name.kind".into(), name: "bad name".into() },
            PanelViewError::UnknownKey { key: "panel-view.kind".into() },
            PanelViewError::ControlCharacter { name: "l".into(), field: Field::Title },
            missing("b", Field::Command, Kind::Program),
            missing("c", Field::File, Kind::Diagram),
            PanelViewError::MissingKind { name: "d".into() },
            not_for("e", Field::Fps, Kind::Workflow),
            missing("i", Field::Command, Kind::Program),
            PanelViewError::MissingKind { name: "j".into() },
            PanelViewError::MissingKind { name: "k".into() },
            PanelViewError::MissingKind { name: "l".into() },
            not_for("m", Field::Command, Kind::Todo),
        ];
        assert_eq!(bad, want);
        let all = ["workflow", "todo", "diagram", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m"];
        assert_eq!(names(&r), all);
        for name in &all[3..] {
            let v = r.get(name).unwrap();
            let works = ["e", "m"].contains(name);
            assert_eq!(matches!(v.content, Content::Faulty { .. }), !works, "{v:?}");
            assert_eq!(v.mistake.is_some(), works, "{v:?}");
            assert_eq!(v.content.word() == FAULTY_WORD, !works, "{v:?}");
        }
        for name in &all[..3] {
            assert!(!matches!(r.get(name).unwrap().content, Content::Faulty { .. }), "{name}");
        }
        let Content::Faulty { first, more, .. } = &r.get("i").unwrap().content else { panic!() };
        assert_eq!((first, *more), (&missing("i", Field::Command, Kind::Program), 2));
    }

    fn good(field: Field, kind: Kind) -> &'static str {
        match field {
            Field::Kind => kind.name(),
            Field::Command => "pattern",
            Field::File => "~/a.txt",
            Field::Fps => "5",
            Field::Series => "cost, context",
            Field::Samples => "60",
            Field::Lines => "20",
            Field::Wrap => "false",
            Field::Title => "T",
            Field::Hidden => "false",
        }
    }

    fn lines_of(name: &str, kind: Kind, fields: &[Field]) -> Vec<(String, String)> {
        fields.iter().map(|f| (f.key(name), good(*f, kind).to_string())).collect()
    }

    fn reg_of(lines: &[(String, String)]) -> (Registry, Vec<PanelViewError>) {
        reg(&lines.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>())
    }

    #[test]
    fn every_kind_takes_exactly_the_keys_of_its_row() {
        assert_eq!(KEYS.map(|(k, _)| k), Kind::ALL);
        for (kind, keys) in KEYS {
            let mut own = vec![Field::Kind];
            own.extend(keys.iter().filter(|k| k.required).map(|k| k.field));
            for field in Field::ALL {
                let mut fields = own.clone();
                if !fields.contains(&field) {
                    fields.push(field);
                }
                let (r, bad) = reg_of(&lines_of("x", kind, &fields));
                if accepts(kind, field) {
                    assert!(bad.is_empty(), "{kind} {field:?}: {bad:?}");
                    assert_eq!(r.get("x").unwrap().content.kind(), Some(kind));
                } else {
                    assert_eq!(bad, [PanelViewError::NotForKind { name: "x".into(), field, kind }]);
                    assert!(bad[0].to_string().contains(kind.name()));
                }
            }
            for key in keys.iter().filter(|k| k.required) {
                let (_, bad) = reg_of(&lines_of("x", kind, &[Field::Kind]));
                assert_eq!(bad, [PanelViewError::MissingKey { name: "x".into(), field: key.field, kind }]);
            }
        }
    }

    #[test]
    fn every_key_is_refused_from_outside_the_config_file() {
        for key in Field::ALL.map(|f| f.key("x")).iter().map(String::as_str).chain([ORDER_KEY]) {
            assert_eq!(not_from_file(key), Some(PanelViewError::NotFromUser { key: key.into() }));
            let mut c = crate::config::Config::default();
            assert!(c.set(key, "1").unwrap_err().contains("own config file"), "{key}");
        }
    }

    fn all_errors() -> Vec<PanelViewError> {
        let secret = || "SECRET".to_string();
        let name = || "v".to_string();
        let mut out = vec![
            PanelViewError::NotFromUser { key: Field::Fps.key("v") },
            PanelViewError::UnknownKey { key: "panel-view.kind".into() },
            PanelViewError::UnknownField { name: name(), field: "size".into() },
            PanelViewError::BadName { key: ORDER_KEY.into(), name: secret() },
            PanelViewError::UnknownKind { name: name(), value: secret() },
            PanelViewError::MissingKind { name: name() },
            PanelViewError::BuiltInKind { name: name(), kind: Kind::Workflow },
            PanelViewError::EmptyCommand { name: name() },
            PanelViewError::ClaudeCommand { name: name() },
            PanelViewError::BadFile { name: name() },
            PanelViewError::BadNumber { name: name(), field: Field::Fps, min: 1, max: MAX_FPS, value: secret() },
            PanelViewError::BadSeries { name: name(), value: secret() },
            PanelViewError::BadBool { name: name(), field: Field::Hidden, value: secret() },
            PanelViewError::ControlCharacter { name: name(), field: Field::Title },
            PanelViewError::UnknownView { key: ORDER_KEY, name: secret() },
        ];
        for (kind, keys) in KEYS {
            for field in Field::ALL.into_iter().filter(|f| !accepts(kind, *f)) {
                out.push(PanelViewError::NotForKind { name: name(), field, kind });
            }
            for key in keys.iter().filter(|k| k.required) {
                out.push(PanelViewError::MissingKey { name: name(), field: key.field, kind });
            }
        }
        out
    }

    #[test]
    fn the_short_line_fits_beside_the_count_and_the_log_has_no_value() {
        for e in all_errors() {
            let short = e.short(36);
            assert!(crate::ui::width(&short) <= 36 && !short.contains('…'), "{short}");
            assert!(!e.to_string().is_empty());
            assert!(!e.logged().contains("SECRET"), "{}", e.logged());
        }
        let fps = |v: &str| PanelViewError::BadNumber {
            name: "v".into(),
            field: Field::Fps,
            min: 1,
            max: MAX_FPS,
            value: v.into(),
        };
        assert_eq!(fps("x").short(39), "fps is a number from 1 to 30, not \"x\"");
        assert_eq!(fps("x").short(36), "fps is a number from 1 to 30");
        let kind = |v: &str| PanelViewError::UnknownKind { name: "v".into(), value: v.into() };
        assert_eq!(kind("movie").short(36), "kind: \"movie\" is not known");
        assert_eq!(kind("a moving picture of a cat").short(36), "kind is not known");
    }

    #[test]
    fn a_mistake_in_what_to_show_gives_no_program_and_no_file() {
        let program = [("panel-view.t.kind", "program"), ("panel-view.t.command", "pattern")];
        let file = [("panel-view.t.kind", "todo"), ("panel-view.t.file", "~/a.txt")];
        let kind = ("panel-view.t.kind", "movie");
        let soft = ("panel-view.t.fps", "x");
        let cases = [
            (program, ("panel-view.t.command", " ")),
            (program, ("panel-view.t.command", "claude")),
            (program, kind),
            (file, ("panel-view.t.file", "a.txt")),
            (file, kind),
        ];
        for (good, bad) in cases {
            for lines in [[good[0], good[1], bad, soft], [soft, bad, good[0], good[1]]] {
                let (r, found) = reg(&lines);
                let v = r.get("t").unwrap();
                assert!(found.len() >= 2, "{lines:?}");
                assert!(v.content.program().is_none() && v.content.file().is_none(), "{lines:?}: {v:?}");
                let Content::Faulty { first, .. } = &v.content else { panic!("{lines:?}: {v:?}") };
                assert!(first.hides_the_view() && v.mistake.is_none(), "{lines:?}: {v:?}");
            }
        }
    }

    #[test]
    fn a_mistake_in_how_it_shows_leaves_that_key_at_its_default_and_the_view_at_work() {
        let program = [("panel-view.t.kind", "program"), ("panel-view.t.command", "pattern")];
        let file = [("panel-view.t.kind", "todo"), ("panel-view.t.file", "~/a.txt")];
        let soft = [
            ("panel-view.t.fps", "0", "5"),
            ("panel-view.t.hidden", "maybe", "true"),
            ("panel-view.t.title", "a\u{7}b", "T"),
            ("panel-view.t.size", "3", "3"),
        ];
        for good in [program, file] {
            let plain = reg(&good).0.get("t").unwrap().clone();
            for (key, bad, fine) in soft {
                for lines in [
                    vec![good[0], good[1], (key, bad)],
                    vec![(key, bad), good[0], good[1]],
                    vec![(key, bad), good[0], good[1], (key, fine)],
                    vec![(key, fine), good[0], good[1], (key, bad)],
                ] {
                    let (r, found) = reg(&lines);
                    let v = r.get("t").unwrap();
                    assert!(!found.is_empty(), "{lines:?}");
                    assert_eq!(v.mistake, Some((found[0].clone(), found.len() - 1)), "{lines:?}");
                    assert_eq!(View { mistake: None, ..v.clone() }, plain, "{lines:?}");
                }
            }
        }
        let claude = [("panel-view.t.kind", "todo"), ("panel-view.t.command", "claude")];
        let v = reg(&claude).0.get("t").unwrap().clone();
        assert!(v.content.program().is_none() && v.mistake.is_some(), "{v:?}");
    }

    #[test]
    fn a_wrong_value_for_a_key_of_another_kind_is_named_as_not_for_this_kind() {
        let unfit = |name: &str, field, kind| PanelViewError::NotForKind { name: name.into(), field, kind };
        let fps = ("panel-view.workflow.fps", "x");
        let (r, bad) = reg(&[fps, ("panel-view.workflow.hidden", "maybe")]);
        assert_eq!(bad.len(), 2, "{bad:?}");
        assert_eq!(bad[0], unfit("workflow", Field::Fps, Kind::Workflow));
        let v = r.get("workflow").unwrap();
        assert_eq!((&v.content, &v.mistake), (&Content::Workflow, &Some((bad[0].clone(), 1))));
        assert_eq!(reg(&[fps, ("panel-view.workflow.fps", "5")]).1, [unfit("workflow", Field::Fps, Kind::Workflow)]);
        let todo = [("panel-view.t.command", "claude"), ("panel-view.t.kind", "todo")];
        assert_eq!(reg(&todo).1, [unfit("t", Field::Command, Kind::Todo)]);
        let program =
            [("panel-view.t.fps", "x"), ("panel-view.t.command", "pattern"), ("panel-view.t.kind", "program")];
        assert!(matches!(reg(&program).1[..], [PanelViewError::BadNumber { .. }]));
    }

    #[test]
    fn the_full_lines_read_as_before() {
        let text = |lines: &[(&str, &str)]| reg(lines).1[0].to_string();
        assert_eq!(
            text(&[("panel-view.a.kind", "movie")]),
            "panel-view.a.kind is workflow, todo, diagram, program, usage, tail or notes, not \"movie\""
        );
        assert_eq!(
            text(&[("panel-view.a.title", "A")]),
            "panel-view.a: no panel-view.a.kind line (workflow, todo, diagram, program, usage, tail or notes)"
        );
        assert_eq!(
            text(&[("panel-view.todo.size", "3")]),
            "unknown setting \"panel-view.todo.size\" (panel-view.NAME.kind, .command, .file, .fps, .series, .samples, .lines, .wrap, .title or .hidden; panel-view-order)"
        );
        assert_eq!(
            text(&[("panel-view.a.kind", "program")]),
            "panel-view.a is a program view without panel-view.a.command"
        );
        assert_eq!(text(&[("panel-view.todo.fps", "3")]), "panel-view.todo.fps does not apply to a todo view");
        assert_eq!(text(&[("panel-view.a.fps", "99")]), "panel-view.a.fps is a number from 1 to 30, not \"99\"");
    }

    #[test]
    fn a_usage_view_takes_series_and_samples() {
        let kind = ("panel-view.u.kind", "usage");
        let of = |more: &[(&str, &str)]| {
            let (r, bad) = reg(&[&[kind], more].concat());
            (r.get("u").unwrap().content.clone(), bad.len())
        };
        let all = Series::ALL.to_vec();
        assert_eq!(of(&[]), (Content::Usage { series: all.clone(), samples: 120 }, 0));
        let two = Content::Usage { series: vec![Series::Cost, Series::Context], samples: 240 };
        assert_eq!(of(&[("panel-view.u.series", "cost, context"), ("panel-view.u.samples", "240")]), (two, 0));
        assert_eq!(of(&[("panel-view.u.samples", "16")]), (Content::Usage { series: all.clone(), samples: 16 }, 0));
        for bad in ["15", "241", "x"] {
            let got = of(&[("panel-view.u.samples", bad)]);
            assert_eq!(got, (Content::Usage { series: all.clone(), samples: 120 }, 1), "{bad}");
        }
        assert!(reg(&[kind]).0.has_usage());
        assert!(!reg(&[kind, ("panel-view.u.hidden", "true")]).0.has_usage(), "a hidden view is not shown");
        assert!(!Registry::default().has_usage());
    }

    #[test]
    fn a_tail_view_takes_a_file_and_lines() {
        let own = [("panel-view.t.kind", "tail"), ("panel-view.t.file", "~/test.log")];
        let of = |more: &[(&str, &str)]| {
            let (r, bad) = reg(&[&own, more].concat());
            let v = r.get("t").unwrap().clone();
            (v.content.tail_lines(), v.content.file().map(|f| f.written().to_string()), bad.len())
        };
        let file = || Some("~/test.log".to_string());
        assert_eq!(of(&[]), (Some(40), file(), 0));
        for (written, want) in [("1", 1), ("200", 200)] {
            assert_eq!(of(&[("panel-view.t.lines", written)]), (Some(want), file(), 0));
        }
        for bad in ["0", "201", "x"] {
            assert_eq!(of(&[("panel-view.t.lines", bad)]), (Some(40), file(), 1), "{bad}");
        }
        let (r, bad) = reg(&own[..1]);
        assert_eq!(bad[0].short(36), "a tail view needs a file line");
        assert!(r.get("t").unwrap().content.file().is_none());
    }

    #[test]
    fn a_notes_view_takes_a_file_and_wraps_unless_told_not_to() {
        let own = [("panel-view.n.kind", "notes"), ("panel-view.n.file", "~/plan.md")];
        let of = |more: &[(&str, &str)]| {
            let (r, bad) = reg(&[&own, more].concat());
            let v = r.get("n").unwrap().clone();
            assert!(!v.hidden && v.content.tail_lines().is_none());
            (v.content.notes_wrap(), v.content.file().map(|f| f.written().to_string()), bad.len())
        };
        let file = || Some("~/plan.md".to_string());
        assert_eq!(of(&[]), (Some(true), file(), 0));
        assert_eq!(of(&[("panel-view.n.wrap", "true")]), (Some(true), file(), 0));
        assert_eq!(of(&[("panel-view.n.wrap", "false")]), (Some(false), file(), 0));
        assert_eq!(of(&[("panel-view.n.wrap", "maybe")]), (Some(true), file(), 1));
        let (r, bad) = reg(&own[..1]);
        assert_eq!(bad[0].short(36), "a notes view needs a file line");
        assert!(r.get("n").unwrap().content.file().is_none());
    }

    #[test]
    fn lines_does_not_touch_fps_or_samples() {
        let mut d = Draft::default();
        d.set(Field::Lines, "20").unwrap();
        assert_eq!((d.lines, d.samples, d.fps), (Some(20), None, None));
    }

    #[test]
    fn samples_does_not_touch_fps() {
        let mut d = Draft::default();
        d.set(Field::Samples, "200").unwrap();
        assert_eq!((d.samples, d.fps), (Some(200), None));
        d.set(Field::Fps, "5").unwrap();
        assert_eq!((d.samples, d.fps), (Some(200), Some(5)));
    }

    #[test]
    fn an_unknown_series_leaves_the_view_at_work() {
        let (r, bad) = reg(&[("panel-view.u.kind", "usage"), ("panel-view.u.series", "context, spend")]);
        let v = r.get("u").unwrap();
        assert_eq!(v.content, Content::Usage { series: Series::ALL.to_vec(), samples: 120 });
        assert_eq!((bad.len(), v.mistake.as_ref().map(|m| m.1)), (1, Some(0)));
        assert_eq!(
            bad[0].to_string(),
            "panel-view.u.series is a list of five-hour, seven-day, context or cost, not \"context, spend\""
        );
    }

    #[test]
    fn a_mistake_in_how_it_shows_folds_an_empty_view_as_without_it() {
        let folded = |lines: &[(&str, &str)], empty| {
            let (r, bad) = reg(lines);
            let p = Panel::new(&r);
            let mut tab = TabFold::default();
            tab.first_frame(&p, &r, empty);
            (bad.len(), p.folded(&tab, &r))
        };
        let wrong = [("panel-view.workflow.fps", "x")];
        assert_eq!((folded(&[], true), folded(&wrong, true)), ((0, Some(true)), (1, Some(true))));
        assert_eq!((folded(&[], false), folded(&wrong, false)), ((0, Some(false)), (1, Some(false))));
    }

    #[test]
    fn a_view_hidden_by_a_mistake_stays_unfolded_and_keeps_the_persons_fold() {
        let (r, _) = reg(&[("panel-view.workflow.kind", "program")]);
        let mut p = Panel::new(&r);
        let mut tab = TabFold::default();
        tab.first_frame(&p, &r, true);
        assert_eq!(p.folded(&tab, &r), Some(false));
        p.act(&tab, &r, PersonAction::Fold).unwrap();
        assert_eq!(p.folded(&tab, &r), Some(true));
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
        assert!(matches!(
            r.get("diagram").unwrap().content,
            Content::Faulty { kind: Some(Kind::Diagram), more: 0, .. }
        ));
        assert_eq!(r.shown_views().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["video", "workflow", "diagram"]);
        assert_eq!(r.default_view(), "workflow");
        let (r, bad) = reg(&[("panel-view.workflow.kind", "program"), ("panel-view.workflow.command", "pattern")]);
        assert_eq!(bad, [PanelViewError::BuiltInKind { name: "workflow".into(), kind: Kind::Workflow }]);
        assert!(matches!(r.get("workflow").unwrap().content, Content::Faulty { kind: Some(Kind::Workflow), .. }));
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
        let ctl = if cfg!(windows) { "C:\\a\u{1b}b" } else { "/a\u{1b}b" };
        for bad in ["a.txt", "./a.txt", "../a.txt", "~other/a", "", ctl] {
            assert!(ViewFile::parse(bad).is_none(), "{bad:?}");
        }
        let p = if cfg!(windows) { r"C:\x\y" } else { "/x/y" };
        let abs = ViewFile::parse(p).unwrap();
        assert_eq!(abs.resolve(Path::new("/home/u")), PathBuf::from(p));
        assert_eq!(abs.written(), p);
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

    const SITUATIONS: [Situation; 17] = [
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
