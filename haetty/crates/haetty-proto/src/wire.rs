use std::io::{self, Read, Write};

use haetty_core::{
    Cell, CellFlags, Cursor, CursorShape, GridSize, Key, KeyAction, KeyInput, Modes, Mods, MouseAction, MouseButton,
    MouseInput, ProgramStatus, Progress, Rgb, ScrollTo, Scrollbar, SessionEvent, Snapshot, TextRow, TextRows,
    Underline, Width,
};
use serde::{Deserialize, Serialize};

pub const MAGIC: [u8; 4] = *b"CCTM";
pub const VERSION: u32 = 41;
pub const MAX_FRAME: usize = 32 << 20;

pub type SessionId = String;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
#[serde(transparent)]
pub struct Secret<T>(pub T);

impl std::fmt::Debug for Secret<String> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} bytes>", self.0.len())
    }
}

impl std::fmt::Debug for Secret<Vec<u8>> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} bytes>", self.0.len())
    }
}

impl std::fmt::Debug for Secret<Vec<String>> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} arguments>", self.0.len())
    }
}

impl std::fmt::Debug for Secret<Vec<(String, String)>> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} variables>", self.0.len())
    }
}

impl std::fmt::Debug for Secret<Vec<WirePatch>> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} patches>", self.0.len())
    }
}

impl std::fmt::Debug for Secret<WireTextRows> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} rows from {}>", self.0.rows.len(), self.0.first)
    }
}

impl std::fmt::Debug for Secret<Option<String>> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(s) => write!(f, "<{} bytes>", s.len()),
            None => f.write_str("None"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Control,
    Observe,
    Report,
    Task,
    View,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub enum Via {
    #[default]
    Direct,
    Bridge {
        env: Secret<Vec<(String, String)>>,
    },
    Tailnet {
        node: String,
    },
}

impl Via {
    pub fn is_remote(&self) -> bool {
        match self {
            Via::Direct => false,
            Via::Bridge { .. } | Via::Tailnet { .. } => true,
        }
    }

    pub fn way(&self) -> &'static str {
        match self {
            Via::Direct => "this machine",
            Via::Bridge { .. } => "a bridge",
            Via::Tailnet { .. } => "the tailnet",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Human,
    Program,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub cols: u16,
    pub rows: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireKey {
    pub key: u32,
    pub action: u32,
    pub mods: u16,
    pub consumed_mods: u16,
    pub text: Option<String>,
    pub unshifted: Option<char>,
    pub composing: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireMouse {
    pub action: u32,
    pub button: Option<u32>,
    pub mods: u16,
    pub x: f32,
    pub y: f32,
    pub any_pressed: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireScroll {
    Top,
    Bottom,
    Delta(i64),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CreateSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<(String, String)>,
    pub size: Grid,
    pub scrollback_limit: u64,
    pub default_fg: [u8; 3],
    pub default_bg: [u8; 3],
    pub palette: Vec<[u8; 3]>,
    pub cursor_color: Option<[u8; 3]>,
    pub claude_integration: bool,
    pub shell_integration: bool,
    pub ide_integration: bool,
    pub engine: String,
    pub program_status: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Running,
    Held,
    Exited { code: Option<u32> },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SessionInfo {
    pub id: SessionId,
    pub program: String,
    pub title: String,
    pub cwd: String,
    pub state: SessionState,
    pub created_ms: u64,
    pub pid: Option<u32>,
    pub cols: u16,
    pub rows: u16,
    pub args: Vec<String>,
    pub attached: u32,
    pub claude_session: String,
    pub attention: Attention,
    pub busy: bool,
    pub turns: u32,
    pub background: u32,
    pub report: Option<WorkerReport>,
    pub observable: bool,
    pub scrollback: u64,
    pub messages: MessageMarks,
    pub pty: String,
    pub program_mark: Option<ProgramMark>,
}

impl SessionInfo {
    pub fn reduced(id: String) -> SessionInfo {
        SessionInfo {
            id,
            program: String::new(),
            title: String::new(),
            cwd: String::new(),
            state: SessionState::Running,
            created_ms: 0,
            pid: None,
            cols: 0,
            rows: 0,
            args: vec![],
            attached: 0,
            claude_session: String::new(),
            attention: Attention::None,
            busy: false,
            turns: 0,
            background: 0,
            report: None,
            observable: false,
            scrollback: 0,
            messages: MessageMarks::default(),
            pty: String::new(),
            program_mark: None,
        }
    }

    pub fn system_console_host(&self) -> bool {
        haetty_core::is_system_console_host(&self.pty)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum ClientMsg {
    Hello {
        magic: [u8; 4],
        version: u32,
        role: Role,
        name: String,
        via: Via,
    },
    ListSessions,
    Create {
        req: u32,
        spec: CreateSpec,
    },
    CreateHeld {
        req: u32,
        spec: CreateSpec,
        by: String,
    },
    StartHeld {
        session: SessionId,
        origin: Origin,
    },
    Attach {
        session: SessionId,
    },
    Detach {
        session: SessionId,
    },
    NextFrame {
        session: SessionId,
    },
    Key {
        session: SessionId,
        origin: Origin,
        key: WireKey,
    },
    Mouse {
        session: SessionId,
        origin: Origin,
        mouse: WireMouse,
    },
    Wheel {
        session: SessionId,
        origin: Origin,
        lines: i32,
        col: u16,
        row: u16,
        mods: u16,
    },
    Paste {
        session: SessionId,
        origin: Origin,
        text: Secret<String>,
    },
    Write {
        session: SessionId,
        origin: Origin,
        bytes: Secret<Vec<u8>>,
    },
    Focus {
        session: SessionId,
        focused: bool,
    },
    Resize {
        session: SessionId,
        size: Grid,
    },
    Scroll {
        session: SessionId,
        to: WireScroll,
    },
    SetColorScheme {
        session: SessionId,
        scheme: u8,
    },
    Close {
        session: SessionId,
    },
    Hook {
        session: Option<SessionId>,
        event: String,
        json: Secret<String>,
        ts_ms: u64,
        snapshot: Option<PreSnapshot>,
    },
    StatusLine {
        session: Option<SessionId>,
        json: Secret<String>,
        ts_ms: u64,
    },
    ClearAttention {
        session: SessionId,
    },
    GetEdit {
        session: SessionId,
        #[serde(default)]
        id: Option<String>,
    },
    Sync,
    Friction {
        kind: String,
        fields: Vec<(String, String)>,
    },
    SetTheme {
        session: SessionId,
        colors: WireColors,
    },
    SetObservable {
        session: SessionId,
        on: bool,
    },
    ReadEvents {
        cursor: u64,
        follow: bool,
    },
    GetScreen {
        session: SessionId,
    },
    GetHealth,
    GetClaude {
        session: SessionId,
    },
    GetSessionLog {
        session: SessionId,
    },
    GetRows {
        session: SessionId,
        from: u64,
        count: u32,
    },
    ClaudeArgs {
        session: SessionId,
        args: Secret<Vec<String>>,
    },
    GetPatches {
        session: SessionId,
    },
    IdeAnswer {
        session: SessionId,
        origin: Origin,
        id: u64,
        accept: bool,
    },
    SendMessage {
        req: u32,
        from: Option<SessionId>,
        from_name: String,
        to: Option<SessionId>,
        ask: bool,
        text: Secret<String>,
        host: Option<String>,
        depth: u8,
    },
    CancelMessage {
        req: u32,
        id: u64,
    },
    GetMessages {
        session: Option<SessionId>,
    },
    SetReceive {
        session: Option<SessionId>,
        host: Option<String>,
        on: bool,
    },
    Relay {
        host: String,
        on: bool,
    },
    RelayResult {
        id: u64,
        result: Result<u64, String>,
    },
    Query {
        req: u32,
        query: crate::query::Query,
    },
    EndProcess {
        req: u32,
        session: SessionId,
        origin: Origin,
        pid: u32,
        start: u64,
    },
    DesktopOpen {
        req: u64,
        source: crate::desktop::Source,
    },
    DesktopNext {
        desk: crate::desktop::DeskId,
        seq: u64,
    },
    DesktopClose {
        desk: crate::desktop::DeskId,
    },
    DesktopInput(haetty_desktop::input::Arm),
    DesktopKey(haetty_desktop::input::Key),
    DesktopPointer(haetty_desktop::input::Pointer),
    DesktopButton(haetty_desktop::input::Button),
    DesktopWheel(haetty_desktop::input::Wheel),
    SudoRequest {
        req: u32,
        session: Option<SessionId>,
        host: Secret<Option<String>>,
        words: Secret<Vec<String>>,
        cwd: Secret<Option<String>>,
    },
    SudoAnswer {
        id: u64,
        step: SudoStep,
    },
    TakeMessage {
        req: u32,
        session: SessionId,
        id: u64,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LogEvent {
    pub seq: u64,
    pub ms: u64,
    pub kind: String,
    pub session: SessionId,
    pub fields: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScreenView {
    pub id: SessionId,
    pub program: String,
    pub title: String,
    pub cwd: String,
    pub state: SessionState,
    pub cols: u16,
    pub rows: u16,
    pub text: Secret<String>,
    pub cursor: Option<(u16, u16)>,
    pub claude: Option<ObservedClaude>,
    pub program_mark: Option<ProgramMark>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ObservedClaude {
    pub attention: Attention,
    pub busy: bool,
    pub turns: u32,
    pub name: String,
    pub model: String,
    pub report_status: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireColors {
    pub default_fg: [u8; 3],
    pub default_bg: [u8; 3],
    pub palette: Vec<[u8; 3]>,
    pub cursor_color: Option<[u8; 3]>,
}

impl From<haetty_core::TermColors> for WireColors {
    fn from(c: haetty_core::TermColors) -> Self {
        WireColors {
            default_fg: rgb(c.default_fg),
            default_bg: rgb(c.default_bg),
            palette: c.palette.map(|p| p.iter().map(|c| rgb(*c)).collect()).unwrap_or_default(),
            cursor_color: c.cursor_color.map(rgb),
        }
    }
}

impl From<WireColors> for haetty_core::TermColors {
    fn from(c: WireColors) -> Self {
        haetty_core::TermColors {
            default_fg: from_rgb(c.default_fg),
            default_bg: from_rgb(c.default_bg),
            palette: <[[u8; 3]; 16]>::try_from(c.palette.as_slice()).ok().map(|p| p.map(from_rgb)),
            cursor_color: c.cursor_color.map(from_rgb),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PreSnapshot {
    pub path: String,
    pub status: SnapStatus,
    pub text: Secret<Option<String>>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapStatus {
    New,
    Copied,
    TooLarge,
    Binary,
    Skipped,
    Error,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Attention {
    #[default]
    None,
    Wait,
    Ask,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramKind {
    Agy,
    OpenCode,
    Codex,
}

impl ProgramKind {
    pub const ALL: [ProgramKind; 3] = [ProgramKind::Agy, ProgramKind::OpenCode, ProgramKind::Codex];

    pub fn name(self) -> &'static str {
        match self {
            ProgramKind::Agy => "agy",
            ProgramKind::OpenCode => "opencode",
            ProgramKind::Codex => "codex",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            ProgramKind::Agy => "agy",
            ProgramKind::OpenCode => "oc",
            ProgramKind::Codex => "cx",
        }
    }

    pub fn from_name(name: &str) -> Option<ProgramKind> {
        ProgramKind::ALL.into_iter().find(|k| k.name() == name)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramState {
    Working,
    Waiting,
    Asking,
    Done,
    Error,
}

impl ProgramState {
    pub fn word(self) -> &'static str {
        match self {
            ProgramState::Working => "working",
            ProgramState::Waiting => "waits",
            ProgramState::Asking => "asks",
            ProgramState::Done => "done",
            ProgramState::Error => "error",
        }
    }

    pub fn attention(self) -> Attention {
        match self {
            ProgramState::Asking => Attention::Ask,
            ProgramState::Waiting | ProgramState::Done | ProgramState::Error => Attention::Wait,
            ProgramState::Working => Attention::None,
        }
    }

    pub fn busy(self) -> bool {
        self == ProgramState::Working
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramSource {
    Osc,
    Hooks,
    Events,
}

impl ProgramSource {
    pub fn name(self) -> &'static str {
        match self {
            ProgramSource::Osc => "osc",
            ProgramSource::Hooks => "hooks",
            ProgramSource::Events => "events",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramMark {
    pub program: ProgramKind,
    pub state: ProgramState,
    pub source: ProgramSource,
    pub since_ms: u64,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct ProgramActivity {
    pub model: Option<String>,
    pub mode: Option<String>,
    pub commands: Vec<String>,
    pub files: Vec<String>,
}

impl ProgramActivity {
    pub fn is_empty(&self) -> bool {
        self.model.is_none() && self.mode.is_none() && self.commands.is_empty() && self.files.is_empty()
    }
}

impl std::fmt::Debug for ProgramActivity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<activity: {} commands, {} files>", self.commands.len(), self.files.len())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Limit {
    pub name: String,
    pub used_pct: f32,
    pub resets_at: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EditMeta {
    pub path: String,
    pub agent: String,
    pub at_ms: u64,
    pub added: u32,
    pub removed: u32,
    pub diffable: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Worker {
    pub id: String,
    pub kind: String,
    pub started_ms: u64,
    pub ended_ms: Option<u64>,
    #[serde(default)]
    pub parent: String,
    #[serde(default)]
    pub depth: u8,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub background: bool,
    #[serde(default)]
    pub fork: bool,
    #[serde(default)]
    pub worktree: bool,
    #[serde(default)]
    pub tool: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub calls: u32,
    #[serde(default)]
    pub failed: bool,
    #[serde(default)]
    pub asking: bool,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub status: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct FileStat {
    pub path: String,
    pub added: u64,
    pub removed: u64,
    pub edits: u32,
    pub at_ms: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ClaudeInfo {
    pub claude_session: String,
    pub name: String,
    pub model: String,
    pub attention: Attention,
    #[serde(default)]
    pub asking: bool,
    pub busy: bool,
    pub context_pct: Option<f32>,
    pub context_size: Option<u64>,
    pub limits: Vec<Limit>,
    pub cost_usd: Option<f64>,
    pub lines_added: u64,
    pub lines_removed: u64,
    pub files_changed: u32,
    pub edits: u32,
    pub last_edit: Option<EditMeta>,
    #[serde(default)]
    pub patch_gen: u64,
    #[serde(default)]
    pub launch_args: Secret<Vec<String>>,
    pub workers: Vec<Worker>,
    pub cache_warm: Option<bool>,
    pub cache_hit_pct: Option<f32>,
    pub updated_ms: u64,
    pub turns: u32,
    pub background: u32,
    pub report: Option<WorkerReport>,
    #[serde(default)]
    pub via_proxy: bool,
    #[serde(default)]
    pub ended: bool,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub transcript: String,
    #[serde(default)]
    pub files: Vec<FileStat>,
    #[serde(default)]
    pub messages: MessageMarks,
    #[serde(default)]
    pub correction: Option<Correction>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Correction {
    pub kind: String,
    pub file: String,
    pub lines: Option<(u32, u32)>,
    pub evidence: String,
    pub at_ms: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MessageMarks {
    pub queued: u32,
    pub receive: bool,
    pub asking: bool,
    pub last_from: String,
}

impl Default for MessageMarks {
    fn default() -> MessageMarks {
        MessageMarks { queued: 0, receive: true, asking: false, last_from: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageState {
    Queued,
    Delivered,
    Answered,
    Cancelled,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RemoteMark {
    pub host: String,
    pub tab: String,
    pub out: bool,
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireMessage {
    pub id: u64,
    pub from: Option<SessionId>,
    pub from_name: String,
    pub to: Option<SessionId>,
    pub ask: bool,
    pub state: MessageState,
    pub at_ms: u64,
    pub text: Secret<String>,
    pub answer: Option<Secret<String>>,
    pub depth: u8,
    pub remote: Option<RemoteMark>,
    pub sender_check: Option<SenderCheck>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SenderCheck {
    Verified,
    NotVerified,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct WorkerReport {
    pub status: String,
    pub artifact: Secret<String>,
    pub evidence: Secret<String>,
    pub blockers: Secret<String>,
    pub next_action: Secret<String>,
    pub at_ms: u64,
    pub from_transcript: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EditView {
    pub meta: EditMeta,
    pub status: SnapStatus,
    pub before: Secret<String>,
    pub after: Secret<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireCell {
    pub text: String,
    pub fg: Option<[u8; 3]>,
    pub bg: Option<[u8; 3]>,
    pub flags: u16,
    pub width: u8,
    pub underline: u8,
    pub underline_color: Option<[u8; 3]>,
    pub link: u16,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireRow {
    pub y: u16,
    pub cells: Vec<WireCell>,
    pub links: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireCursor {
    pub x: u16,
    pub y: u16,
    pub shape: u8,
    pub blinking: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Frame {
    pub session: SessionId,
    pub seq: u64,
    pub full: bool,
    pub cols: u16,
    pub rows: u16,
    pub changed: Vec<WireRow>,
    pub cursor: Option<WireCursor>,
    pub default_fg: [u8; 3],
    pub default_bg: [u8; 3],
    pub cursor_color: Option<[u8; 3]>,
    pub title: String,
    pub pwd: String,
    pub modes: u16,
    pub kitty_keyboard: u8,
    pub scrollbar: (u64, u64, u64, u64),
    pub wrapped: Vec<u16>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct WireTextRows {
    pub first: u64,
    pub rows: Vec<(Vec<(String, u8)>, bool)>,
}

pub fn rows_to_wire(r: &TextRows) -> WireTextRows {
    let width = |w: Width| match w {
        Width::Narrow => 0,
        Width::Wide => 1,
        Width::Spacer => 2,
    };
    WireTextRows {
        first: r.first,
        rows: r
            .rows
            .iter()
            .map(|row| (row.cells.iter().map(|(t, w)| (t.clone(), width(*w))).collect(), row.wrapped))
            .collect(),
    }
}

pub fn wire_to_rows(r: WireTextRows) -> TextRows {
    let width = |w: u8| match w {
        1 => Width::Wide,
        2 => Width::Spacer,
        _ => Width::Narrow,
    };
    TextRows {
        first: r.first,
        rows: r
            .rows
            .into_iter()
            .map(|(cells, wrapped)| TextRow { cells: cells.into_iter().map(|(t, w)| (t, width(w))).collect(), wrapped })
            .collect(),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum WireProgress {
    Clear,
    Normal(u8),
    Error(u8),
    Indeterminate,
    Paused(u8),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum WireEvent {
    Title(String),
    Pwd(String),
    Bell,
    ClipboardWrite(String),
    Notification { title: Option<String>, body: String },
    Progress(WireProgress),
    ProgramStatus { state: String, kind: Option<String>, app: Option<String> },
    Exited { code: Option<u32>, signal: Option<String> },
    Error(String),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum DaemonMsg {
    Welcome {
        version: u32,
        daemon_pid: u32,
    },
    Refused {
        reason: String,
    },
    Sessions(Vec<SessionInfo>),
    Created {
        req: u32,
        session: SessionId,
    },
    CreateFailed {
        req: u32,
        error: String,
    },
    Frame(Frame),
    Event {
        session: SessionId,
        event: WireEvent,
    },
    Denied {
        what: String,
    },
    NoSession {
        session: SessionId,
    },
    Claude {
        session: SessionId,
        info: Box<ClaudeInfo>,
    },
    Edit {
        session: SessionId,
        edit: Option<Box<EditView>>,
    },
    Synced,
    Events {
        events: Vec<LogEvent>,
        cursor: u64,
    },
    Screen(Box<ScreenView>),
    ClaudeState {
        session: SessionId,
        info: Box<ClaudeInfo>,
    },
    SessionLog {
        session: SessionId,
        events: Vec<LogEvent>,
    },
    Health(DaemonHealth),
    Rows {
        session: SessionId,
        rows: Secret<WireTextRows>,
    },
    Patches {
        session: SessionId,
        gen: u64,
        patches: Secret<Vec<WirePatch>>,
    },
    Ide {
        session: SessionId,
        proposal: Option<Box<IdeProposal>>,
    },
    MessageResult {
        req: u32,
        result: Result<u64, String>,
    },
    Messages {
        session: Option<SessionId>,
        messages: Vec<WireMessage>,
    },
    Outgoing(Box<WireMessage>),
    Answer {
        req: u32,
        answer: crate::query::Answer,
    },
    ProcessEnd {
        req: u32,
        result: Result<EndSignal, String>,
    },
    Program {
        session: SessionId,
        mark: Option<ProgramMark>,
    },
    ProgramActivity {
        session: SessionId,
        model: Option<String>,
        mode: Option<String>,
        commands: Secret<Vec<String>>,
        files: Secret<Vec<String>>,
    },
    DesktopOpened {
        req: u64,
        opened: crate::desktop::Opened,
    },
    DesktopUpdate(crate::desktop::Update),
    DesktopClosed {
        desk: crate::desktop::DeskId,
        reason: String,
    },
    DesktopInputState {
        desk: crate::desktop::DeskId,
        state: haetty_desktop::input::InputState,
    },
    SudoAsk(Box<SudoAsk>),
    SudoGone {
        id: u64,
    },
    SudoGrant {
        id: u64,
    },
    SudoResult {
        req: u32,
        outcome: SudoOutcome,
    },
    MessageMarks {
        session: SessionId,
        marks: MessageMarks,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndSignal {
    Term,
    Kill,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SudoAsk {
    pub id: u64,
    pub session: SessionId,
    pub host: Secret<Option<String>>,
    pub words: Secret<Vec<String>>,
    pub cwd: Secret<Option<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum SudoStep {
    Pass { reason: String },
    Running,
    Done(SudoOutcome),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum SudoOutcome {
    Ran { code: Option<i32>, stdout: Secret<Vec<u8>>, stderr: Secret<Vec<u8>>, cut: bool },
    Refused { reason: String },
    TimedOut,
    PasswordRefused,
    Interrupted,
    Failed { reason: String },
}

impl SudoOutcome {
    pub fn refused(reason: &str) -> SudoOutcome {
        SudoOutcome::Refused { reason: reason.to_string() }
    }

    pub fn failed(reason: &str) -> SudoOutcome {
        SudoOutcome::Failed { reason: reason.to_string() }
    }

    pub fn word(&self) -> &'static str {
        match self {
            SudoOutcome::Ran { .. } => "ran",
            SudoOutcome::Refused { .. } => "refused",
            SudoOutcome::TimedOut => "timed_out",
            SudoOutcome::PasswordRefused => "password_refused",
            SudoOutcome::Interrupted => "interrupted",
            SudoOutcome::Failed { .. } => "failed",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WirePatch {
    pub id: String,
    pub path: String,
    pub done: bool,
    pub hunks: Vec<WireHunk>,
    pub turn: u32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireHunk {
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IdeProposal {
    pub id: u64,
    pub path: String,
    pub old: Secret<String>,
    pub new: Secret<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HealthSample {
    pub threads: Option<u32>,
    pub fds: Option<u32>,
    pub anon_kb: Option<u64>,
    pub sessions: u32,
    pub clients: u32,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DaemonHealth {
    pub now: HealthSample,
    pub max: HealthSample,
    pub started_ms: u64,
}

pub fn write_msg<T: Serialize>(w: &mut impl Write, msg: &T) -> io::Result<()> {
    let body = postcard::to_stdvec(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut buf = Vec::with_capacity(body.len() + 4);
    buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
    buf.extend_from_slice(&body);
    w.write_all(&buf)?;
    w.flush()
}

pub fn read_msg<T: for<'de> Deserialize<'de>>(r: &mut impl Read) -> io::Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("frame of {n} bytes")));
    }
    let mut body = vec![0u8; n];
    r.read_exact(&mut body)?;
    postcard::from_bytes(&body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[derive(Debug, PartialEq)]
pub enum HelloRead {
    Hello { role: Role, name: String, via: Via },
    Version(u32),
    NotHello,
}

#[derive(Deserialize)]
enum HelloHead {
    Hello { magic: [u8; 4], version: u32 },
}

pub fn read_hello(r: &mut impl Read) -> io::Result<HelloRead> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let n = u32::from_le_bytes(len) as usize;
    if n > MAX_FRAME {
        return Ok(HelloRead::NotHello);
    }
    let mut body = vec![0u8; n];
    r.read_exact(&mut body)?;
    Ok(match postcard::from_bytes::<HelloHead>(&body) {
        Ok(HelloHead::Hello { magic, version }) if magic == MAGIC && version != VERSION => HelloRead::Version(version),
        Ok(HelloHead::Hello { magic, .. }) if magic == MAGIC => match postcard::from_bytes::<ClientMsg>(&body) {
            Ok(ClientMsg::Hello { role, name, via, .. }) => HelloRead::Hello { role, name, via },
            _ => HelloRead::NotHello,
        },
        _ => HelloRead::NotHello,
    })
}

pub fn rgb(c: Rgb) -> [u8; 3] {
    [c.r, c.g, c.b]
}

pub fn from_rgb(c: [u8; 3]) -> Rgb {
    Rgb { r: c[0], g: c[1], b: c[2] }
}

impl From<GridSize> for Grid {
    fn from(g: GridSize) -> Self {
        Grid { cols: g.cols, rows: g.rows, cell_width: g.cell_width, cell_height: g.cell_height }
    }
}

impl From<Grid> for GridSize {
    fn from(g: Grid) -> Self {
        GridSize::new(g.cols, g.rows).with_cell(g.cell_width, g.cell_height)
    }
}

impl From<&KeyInput> for WireKey {
    fn from(k: &KeyInput) -> Self {
        WireKey {
            key: k.key as u32,
            action: k.action as u32,
            mods: k.mods.bits(),
            consumed_mods: k.consumed_mods.bits(),
            text: k.text.clone(),
            unshifted: k.unshifted,
            composing: k.composing,
        }
    }
}

impl WireKey {
    pub fn to_key_input(&self) -> Option<KeyInput> {
        Some(KeyInput {
            key: Key::try_from(self.key).ok()?,
            action: KeyAction::try_from(self.action).ok()?,
            mods: Mods::from_bits_truncate(self.mods),
            consumed_mods: Mods::from_bits_truncate(self.consumed_mods),
            text: self.text.clone(),
            unshifted: self.unshifted,
            composing: self.composing,
        })
    }
}

impl From<&MouseInput> for WireMouse {
    fn from(m: &MouseInput) -> Self {
        WireMouse {
            action: m.action as u32,
            button: m.button.map(|b| b as u32),
            mods: m.mods.bits(),
            x: m.x,
            y: m.y,
            any_pressed: m.any_pressed,
        }
    }
}

impl WireMouse {
    pub fn to_mouse_input(&self) -> Option<MouseInput> {
        let button = match self.button {
            Some(b) => Some(MouseButton::try_from(b).ok()?),
            None => None,
        };
        Some(MouseInput {
            action: MouseAction::try_from(self.action).ok()?,
            button,
            mods: Mods::from_bits_truncate(self.mods),
            x: self.x,
            y: self.y,
            any_pressed: self.any_pressed,
        })
    }
}

impl From<ScrollTo> for WireScroll {
    fn from(s: ScrollTo) -> Self {
        match s {
            ScrollTo::Top => WireScroll::Top,
            ScrollTo::Bottom => WireScroll::Bottom,
            ScrollTo::Delta(d) => WireScroll::Delta(d as i64),
        }
    }
}

impl From<WireScroll> for ScrollTo {
    fn from(s: WireScroll) -> Self {
        match s {
            WireScroll::Top => ScrollTo::Top,
            WireScroll::Bottom => ScrollTo::Bottom,
            WireScroll::Delta(d) => ScrollTo::Delta(d as isize),
        }
    }
}

pub fn row_to_wire(y: u16, cells: &[Cell]) -> WireRow {
    let mut links: Vec<std::sync::Arc<str>> = Vec::new();
    let cells = cells
        .iter()
        .map(|c| {
            let link = match &c.link {
                None => 0,
                Some(l) => match links.iter().position(|x| x == l) {
                    Some(i) => i as u16 + 1,
                    None => {
                        links.push(l.clone());
                        links.len() as u16
                    }
                },
            };
            WireCell {
                text: c.text.clone(),
                fg: c.fg.map(rgb),
                bg: c.bg.map(rgb),
                flags: c.flags.0,
                width: match c.width {
                    Width::Narrow => 0,
                    Width::Wide => 1,
                    Width::Spacer => 2,
                },
                underline: c.underline.sgr(),
                underline_color: c.underline_color.map(rgb),
                link,
            }
        })
        .collect();
    WireRow { y, cells, links: links.iter().map(|l| l.to_string()).collect() }
}

pub fn wire_to_row(r: &WireRow) -> Vec<Cell> {
    let links: Vec<std::sync::Arc<str>> = r.links.iter().map(|l| std::sync::Arc::from(l.as_str())).collect();
    r.cells
        .iter()
        .map(|c| Cell {
            text: c.text.clone(),
            fg: c.fg.map(from_rgb),
            bg: c.bg.map(from_rgb),
            flags: CellFlags(c.flags),
            width: match c.width {
                1 => Width::Wide,
                2 => Width::Spacer,
                _ => Width::Narrow,
            },
            underline: Underline::from_sgr(c.underline),
            underline_color: c.underline_color.map(from_rgb),
            link: (c.link as usize).checked_sub(1).and_then(|i| links.get(i).cloned()),
        })
        .collect()
}

pub fn modes_bits(m: &Modes) -> u16 {
    [
        m.alt_screen,
        m.mouse_tracking,
        m.sgr_mouse,
        m.bracketed_paste,
        m.focus_events,
        m.sync_output,
        m.app_cursor_keys,
        m.cursor_visible,
    ]
    .iter()
    .enumerate()
    .fold(0, |acc, (i, &b)| acc | ((b as u16) << i))
}

pub fn modes_from_bits(bits: u16, kitty: u8) -> Modes {
    let b = |i: u16| bits & (1 << i) != 0;
    Modes {
        alt_screen: b(0),
        mouse_tracking: b(1),
        sgr_mouse: b(2),
        bracketed_paste: b(3),
        focus_events: b(4),
        sync_output: b(5),
        app_cursor_keys: b(6),
        cursor_visible: b(7),
        kitty_keyboard: kitty,
    }
}

fn cursor_to_wire(c: &Cursor) -> WireCursor {
    let shape = match c.shape {
        CursorShape::Block => 0,
        CursorShape::Bar => 1,
        CursorShape::Underline => 2,
        CursorShape::BlockHollow => 3,
    };
    WireCursor { x: c.x, y: c.y, shape, blinking: c.blinking }
}

fn wire_to_cursor(c: &WireCursor) -> Cursor {
    let shape = match c.shape {
        1 => CursorShape::Bar,
        2 => CursorShape::Underline,
        3 => CursorShape::BlockHollow,
        _ => CursorShape::Block,
    };
    Cursor { x: c.x, y: c.y, shape, blinking: c.blinking }
}

pub fn frame_between(session: &str, base: Option<&Snapshot>, next: &Snapshot) -> Frame {
    let same_size = base.is_some_and(|b| b.cols == next.cols && b.rows == next.rows);
    let cols = next.cols as usize;
    fn row(s: &Snapshot, y: usize, cols: usize) -> &[Cell] {
        &s.cells[y * cols..(y + 1) * cols]
    }
    let mut changed = vec![];
    for y in 0..next.rows as usize {
        let differs = match base {
            Some(b) if same_size => row(b, y, cols) != row(next, y, cols),
            _ => true,
        };
        if differs {
            changed.push(row_to_wire(y as u16, row(next, y, cols)));
        }
    }
    Frame {
        session: session.to_owned(),
        seq: next.seq,
        full: !same_size,
        cols: next.cols,
        rows: next.rows,
        changed,
        cursor: next.cursor.as_ref().map(cursor_to_wire),
        default_fg: rgb(next.default_fg),
        default_bg: rgb(next.default_bg),
        cursor_color: next.cursor_color.map(rgb),
        title: next.title.clone(),
        pwd: next.pwd.clone(),
        modes: modes_bits(&next.modes),
        kitty_keyboard: next.modes.kitty_keyboard,
        scrollbar: (next.scrollbar.total, next.scrollbar.offset, next.scrollbar.len, next.scrollbar.dropped),
        wrapped: (0..next.rows).filter(|&y| next.is_wrapped(y)).collect(),
    }
}

pub fn apply_frame(mirror: &mut Snapshot, f: &Frame) {
    if f.full || mirror.cols != f.cols || mirror.rows != f.rows {
        mirror.cols = f.cols;
        mirror.rows = f.rows;
        mirror.cells = vec![Cell::default(); f.cols as usize * f.rows as usize];
    }
    let cols = f.cols as usize;
    for r in &f.changed {
        let start = r.y as usize * cols;
        for (i, c) in wire_to_row(r).into_iter().take(cols).enumerate() {
            if let Some(slot) = mirror.cells.get_mut(start + i) {
                *slot = c;
            }
        }
    }
    mirror.seq = f.seq;
    mirror.cursor = f.cursor.as_ref().map(wire_to_cursor);
    mirror.default_fg = from_rgb(f.default_fg);
    mirror.default_bg = from_rgb(f.default_bg);
    mirror.cursor_color = f.cursor_color.map(from_rgb);
    mirror.title.clone_from(&f.title);
    mirror.pwd.clone_from(&f.pwd);
    mirror.modes = modes_from_bits(f.modes, f.kitty_keyboard);
    mirror.scrollbar =
        Scrollbar { total: f.scrollbar.0, offset: f.scrollbar.1, len: f.scrollbar.2, dropped: f.scrollbar.3 };
    mirror.wrapped = vec![false; f.rows as usize];
    for &y in &f.wrapped {
        if let Some(w) = mirror.wrapped.get_mut(y as usize) {
            *w = true;
        }
    }
}

pub fn event_to_wire(e: &SessionEvent) -> Option<WireEvent> {
    Some(match e {
        SessionEvent::Title(t) => WireEvent::Title(t.clone()),
        SessionEvent::Pwd(p) => WireEvent::Pwd(p.clone()),
        SessionEvent::Bell => WireEvent::Bell,
        SessionEvent::ClipboardWrite(t) => WireEvent::ClipboardWrite(t.clone()),
        SessionEvent::Notification { title, body } => {
            WireEvent::Notification { title: title.clone(), body: body.clone() }
        }
        SessionEvent::Progress(p) => WireEvent::Progress(match *p {
            Progress::Clear => WireProgress::Clear,
            Progress::Normal(n) => WireProgress::Normal(n),
            Progress::Error(n) => WireProgress::Error(n),
            Progress::Indeterminate => WireProgress::Indeterminate,
            Progress::Paused(n) => WireProgress::Paused(n),
        }),
        SessionEvent::ProgramStatus(p) => WireEvent::ProgramStatus {
            state: p.state.name().into(),
            kind: p.kind.map(|k| k.name().into()),
            app: p.app.map(|a| a.name().into()),
        },
        SessionEvent::Exited(s) => WireEvent::Exited { code: s.code, signal: s.signal.clone() },
        SessionEvent::Error(e) => WireEvent::Error(e.clone()),
        SessionEvent::Wakeup | SessionEvent::Reply(_) => return None,
    })
}

pub fn wire_to_event(e: WireEvent) -> SessionEvent {
    match e {
        WireEvent::Title(t) => SessionEvent::Title(t),
        WireEvent::Pwd(p) => SessionEvent::Pwd(p),
        WireEvent::Bell => SessionEvent::Bell,
        WireEvent::ClipboardWrite(t) => SessionEvent::ClipboardWrite(t),
        WireEvent::Notification { title, body } => SessionEvent::Notification { title, body },
        WireEvent::Progress(p) => SessionEvent::Progress(match p {
            WireProgress::Clear => Progress::Clear,
            WireProgress::Normal(n) => Progress::Normal(n),
            WireProgress::Error(n) => Progress::Error(n),
            WireProgress::Indeterminate => Progress::Indeterminate,
            WireProgress::Paused(n) => Progress::Paused(n),
        }),
        WireEvent::ProgramStatus { state, kind, app } => {
            match ProgramStatus::from_names(&state, kind.as_deref(), app.as_deref()) {
                Some(p) => SessionEvent::ProgramStatus(p),
                None => SessionEvent::Error(format!("unknown program status {state}")),
            }
        }
        WireEvent::Exited { code, signal } => SessionEvent::Exited(haetty_core::ExitStatus { code, signal }),
        WireEvent::Error(e) => SessionEvent::Error(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    enum HelloOf24 {
        Hello { magic: [u8; 4], version: u32, role: Role, name: String },
    }

    #[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
    enum RoleOfG5 {
        Control,
        Observe,
        Report,
        Task,
    }

    #[derive(Serialize, Deserialize, Debug, PartialEq)]
    enum HelloOfG5 {
        Hello { magic: [u8; 4], version: u32, role: RoleOfG5, name: String, via: Via },
    }

    #[test]
    fn hellos_of_both_versions_read_as_their_version_so_each_side_refuses_the_other() {
        let mut old = vec![];
        write_msg(&mut old, &HelloOf24::Hello { magic: MAGIC, version: 24, role: Role::Control, name: "gui".into() })
            .unwrap();
        assert_eq!(read_hello(&mut &old[..]).unwrap(), HelloRead::Version(24));

        let env = Secret(vec![("A".to_string(), "1".to_string())]);
        let new = ClientMsg::Hello {
            magic: MAGIC,
            version: VERSION,
            role: Role::Observe,
            name: "x".into(),
            via: Via::Bridge { env: env.clone() },
        };
        let mut buf = vec![];
        write_msg(&mut buf, &new).unwrap();
        assert_eq!(
            read_hello(&mut &buf[..]).unwrap(),
            HelloRead::Hello { role: Role::Observe, name: "x".into(), via: Via::Bridge { env } }
        );
        let HelloOf24::Hello { version, .. } = read_msg::<HelloOf24>(&mut &buf[..]).unwrap();
        assert_eq!(version, VERSION, "a daemon of version 24 reads the version of a new Hello and refuses it");

        for older in [25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 39] {
            let mut buf = vec![];
            let hello = ClientMsg::Hello {
                magic: MAGIC,
                version: older,
                role: Role::Control,
                name: "gui".into(),
                via: Via::Direct,
            };
            write_msg(&mut buf, &hello).unwrap();
            assert_eq!(
                read_hello(&mut &buf[..]).unwrap(),
                HelloRead::Version(older),
                "0.8.0 (25), T1·P-R1 (26), R3 (27), TS (28), FL (29), R8 (30), D1 (31), DF3 (32), TV2's branch before main (33), G5 with TV2 (34), RD1 (35), RD2 (36), programs (37), the remote desktop's view (39) and its input ({VERSION}) refuse each other"
            );
        }

        let mut other = vec![];
        write_msg(&mut other, &ClientMsg::ListSessions).unwrap();
        assert_eq!(read_hello(&mut &other[..]).unwrap(), HelloRead::NotHello);
        let mut magic = vec![];
        write_msg(&mut magic, &HelloOf24::Hello { magic: *b"XXXX", version: 9, role: Role::Control, name: "".into() })
            .unwrap();
        assert_eq!(read_hello(&mut &magic[..]).unwrap(), HelloRead::NotHello);
        let shown = format!("{:?}", Via::Bridge { env: Secret(vec![("K".into(), "secret".into())]) });
        assert!(!shown.contains("secret"), "{shown}");
    }

    #[test]
    fn program_names_words_and_attention() {
        for k in ProgramKind::ALL {
            assert_eq!(ProgramKind::from_name(k.name()), Some(k));
        }
        assert_eq!(ProgramKind::from_name("claude"), None);
        assert_eq!(ProgramKind::OpenCode.short(), "oc");
        assert_eq!(ProgramKind::Codex.short(), "cx");
        assert_eq!(ProgramKind::Agy.short(), "agy");
        let words: Vec<_> = [
            ProgramState::Working,
            ProgramState::Waiting,
            ProgramState::Asking,
            ProgramState::Done,
            ProgramState::Error,
        ]
        .map(|s| (s.word(), s.attention(), s.busy()))
        .into();
        assert_eq!(
            words,
            vec![
                ("working", Attention::None, true),
                ("waits", Attention::Wait, false),
                ("asks", Attention::Ask, false),
                ("done", Attention::Wait, false),
                ("error", Attention::Wait, false),
            ]
        );
    }

    #[test]
    fn taking_a_message_the_marks_of_a_tab_and_the_sender_check_travel_as_the_last_parts() {
        let take = ClientMsg::TakeMessage { req: 4, session: "s1".into(), id: 7 };
        let bytes = postcard::to_stdvec(&take).unwrap();
        assert_eq!(postcard::from_bytes::<ClientMsg>(&bytes).unwrap(), take);
        let before = postcard::to_stdvec(&ClientMsg::SudoAnswer { id: 1, step: SudoStep::Running }).unwrap();
        assert_eq!(bytes[0], before[0] + 1, "after the last client message of protocol 41");

        let marks = MessageMarks { queued: 2, receive: true, asking: false, last_from: "t3".into() };
        let said = DaemonMsg::MessageMarks { session: "s1".into(), marks };
        let bytes = postcard::to_stdvec(&said).unwrap();
        assert_eq!(postcard::from_bytes::<DaemonMsg>(&bytes).unwrap(), said);
        let before = postcard::to_stdvec(&DaemonMsg::SudoGrant { id: 1 }).unwrap();
        assert_eq!(bytes[0], before[0] + 2, "after the last daemon message of protocol 41");

        for check in [None, Some(SenderCheck::Verified), Some(SenderCheck::NotVerified)] {
            let m = WireMessage {
                id: 7,
                from: Some("s2".into()),
                from_name: "t3".into(),
                to: Some("s1".into()),
                ask: false,
                state: MessageState::Queued,
                at_ms: 5,
                text: Secret("x".into()),
                answer: None,
                depth: 0,
                remote: None,
                sender_check: check,
            };
            let bytes = postcard::to_stdvec(&m).unwrap();
            assert_eq!(postcard::from_bytes::<WireMessage>(&bytes).unwrap(), m);
        }
    }

    #[test]
    fn a_program_mark_travels_in_the_new_fields() {
        let mark = ProgramMark {
            program: ProgramKind::Codex,
            state: ProgramState::Asking,
            source: ProgramSource::Hooks,
            since_ms: 7,
        };
        let msg = DaemonMsg::Program { session: "s".into(), mark: Some(mark) };
        let mut buf = vec![];
        write_msg(&mut buf, &msg).unwrap();
        assert_eq!(read_msg::<DaemonMsg>(&mut &buf[..]).unwrap(), msg);
        let info = SessionInfo { program_mark: Some(mark), ..SessionInfo::reduced("s".into()) };
        let mut buf = vec![];
        write_msg(&mut buf, &info).unwrap();
        assert_eq!(read_msg::<SessionInfo>(&mut &buf[..]).unwrap().program_mark, Some(mark));
        assert_eq!(SessionInfo::reduced("s".into()).program_mark, None);
        let ev = WireEvent::ProgramStatus { state: "idle".into(), kind: None, app: Some("opencode".into()) };
        let back = wire_to_event(ev);
        assert!(matches!(
            back,
            SessionEvent::ProgramStatus(ProgramStatus { app: Some(haetty_core::StatusApp::OpenCode), .. })
        ));
    }

    #[test]
    fn program_activity_travels_as_the_last_daemon_message_and_prints_no_text() {
        let msg = DaemonMsg::ProgramActivity {
            session: "s".into(),
            model: Some("m".into()),
            mode: None,
            commands: Secret(vec!["secret-command".into()]),
            files: Secret(vec!["secret-file".into()]),
        };
        let mut buf = vec![];
        write_msg(&mut buf, &msg).unwrap();
        assert_eq!(read_msg::<DaemonMsg>(&mut &buf[..]).unwrap(), msg);
        let shown = format!("{msg:?}");
        assert!(!shown.contains("secret"), "{shown}");
        let a = ProgramActivity { commands: vec!["secret-command".into()], ..Default::default() };
        assert!(!format!("{a:?}").contains("secret") && !a.is_empty() && ProgramActivity::default().is_empty());
    }

    #[test]
    fn the_protocol_of_kc2_is_41_after_the_remote_desktop_s_39_and_40() {
        assert_eq!(VERSION, 41);
    }

    #[test]
    fn the_desktop_input_messages_come_after_the_view_and_the_sudo_messages_after_both() {
        let key =
            ClientMsg::DesktopKey(haetty_desktop::input::Key { desk: "d".into(), keysym: 0x61, code: 30, down: true });
        let bytes = postcard::to_stdvec(&key).unwrap();
        let close = postcard::to_stdvec(&ClientMsg::DesktopClose { desk: "d".into() }).unwrap();
        assert!(bytes[0] > close[0], "the input variants are appended after DesktopClose");
        let state =
            DaemonMsg::DesktopInputState { desk: "d".into(), state: haetty_desktop::input::InputState::Granted };
        let closed =
            postcard::to_stdvec(&DaemonMsg::DesktopClosed { desk: "d".into(), reason: String::new() }).unwrap();
        assert!(postcard::to_stdvec(&state).unwrap()[0] > closed[0]);
        let wheel = ClientMsg::DesktopWheel(haetty_desktop::input::Wheel { desk: "d".into(), dx: 0, dy: 120 });
        let last = postcard::to_stdvec(&wheel).unwrap()[0];
        let (from_clients, from_daemon) = sudo_messages();
        assert!(from_clients.iter().all(|m| postcard::to_stdvec(m).unwrap()[0] > last));
        let last = postcard::to_stdvec(&state).unwrap()[0];
        assert!(from_daemon.iter().all(|m| postcard::to_stdvec(m).unwrap()[0] > last));
        let mut buf = vec![];
        write_msg(&mut buf, &key).unwrap();
        assert_eq!(read_msg::<ClientMsg>(&mut &buf[..]).unwrap(), key);
    }

    #[test]
    fn view_is_the_last_role_so_a_g5_peer_reads_every_older_role_alike_and_refuses_a_view_hello() {
        let pairs = [
            (Role::Control, RoleOfG5::Control),
            (Role::Observe, RoleOfG5::Observe),
            (Role::Report, RoleOfG5::Report),
            (Role::Task, RoleOfG5::Task),
        ];
        for (now, g5) in pairs {
            assert_eq!(postcard::to_stdvec(&now).unwrap(), postcard::to_stdvec(&g5).unwrap(), "{now:?}");
            let mut buf = vec![];
            let hello =
                ClientMsg::Hello { magic: MAGIC, version: VERSION, role: now, name: "gui".into(), via: Via::Direct };
            write_msg(&mut buf, &hello).unwrap();
            let read = read_msg::<HelloOfG5>(&mut &buf[..]).unwrap();
            assert_eq!(
                read,
                HelloOfG5::Hello { magic: MAGIC, version: VERSION, role: g5, name: "gui".into(), via: Via::Direct }
            );
        }
        assert_eq!(postcard::to_stdvec(&Role::View).unwrap(), [4]);
        let mut buf = vec![];
        let view =
            ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::View, name: "gui".into(), via: Via::Direct };
        write_msg(&mut buf, &view).unwrap();
        assert!(read_msg::<HelloOfG5>(&mut &buf[..]).is_err(), "a G5 daemon cannot take View for another role");
        assert_eq!(
            read_hello(&mut &buf[..]).unwrap(),
            HelloRead::Hello { role: Role::View, name: "gui".into(), via: Via::Direct }
        );
    }

    fn sudo_messages() -> (Vec<ClientMsg>, Vec<DaemonMsg>) {
        let words = || Secret(vec!["systemctl".to_string(), "restart".into(), "word-marker-41c7".into()]);
        let cwd = || Secret(Some("/srv/folder-marker-9d02".to_string()));
        let ran = || SudoOutcome::Ran {
            code: Some(3),
            stdout: Secret(b"out-marker-77ab".to_vec()),
            stderr: Secret(b"err-marker-5e19".to_vec()),
            cut: true,
        };
        let outcomes = || {
            vec![
                ran(),
                SudoOutcome::refused("no window shows this tab"),
                SudoOutcome::TimedOut,
                SudoOutcome::PasswordRefused,
                SudoOutcome::Interrupted,
                SudoOutcome::failed("testhost cannot be reached"),
            ]
        };
        let mut from_clients = vec![
            ClientMsg::SudoRequest {
                req: 7,
                session: Some("s-1".into()),
                host: Secret(Some("user-marker-c3@testhost".into())),
                words: words(),
                cwd: cwd(),
            },
            ClientMsg::SudoRequest { req: 8, session: None, host: Secret(None), words: words(), cwd: Secret(None) },
            ClientMsg::SudoAnswer { id: 9, step: SudoStep::Running },
            ClientMsg::SudoAnswer { id: 9, step: SudoStep::Pass { reason: "another request waits".into() } },
        ];
        let mut from_daemon = vec![
            DaemonMsg::SudoAsk(Box::new(SudoAsk {
                id: 9,
                session: "s-1".into(),
                host: Secret(Some("user-marker-c3@testhost".into())),
                words: words(),
                cwd: cwd(),
            })),
            DaemonMsg::SudoGone { id: 9 },
            DaemonMsg::SudoGrant { id: 9 },
        ];
        for o in outcomes() {
            from_clients.push(ClientMsg::SudoAnswer { id: 9, step: SudoStep::Done(o.clone()) });
            from_daemon.push(DaemonMsg::SudoResult { req: 7, outcome: o });
        }
        (from_clients, from_daemon)
    }

    #[test]
    fn the_sudo_messages_round_trip_and_their_debug_text_shows_no_word_folder_or_output() {
        let (from_clients, from_daemon) = sudo_messages();
        let mut shown = String::new();
        for m in &from_clients {
            let mut buf = vec![];
            write_msg(&mut buf, m).unwrap();
            let back: ClientMsg = read_msg(&mut &buf[..]).unwrap();
            assert_eq!(format!("{back:?}"), format!("{m:?}"));
            shown.push_str(&format!("{m:?}\n"));
        }
        for m in &from_daemon {
            let mut buf = vec![];
            write_msg(&mut buf, m).unwrap();
            let back: DaemonMsg = read_msg(&mut &buf[..]).unwrap();
            assert_eq!(&back, m);
            shown.push_str(&format!("{m:?}\n"));
        }
        for marker in [
            "word-marker-41c7",
            "folder-marker-9d02",
            "out-marker-77ab",
            "err-marker-5e19",
            "systemctl",
            "user-marker-c3",
        ] {
            assert!(!shown.contains(marker), "{marker} in {shown}");
        }
        assert!(shown.contains("<3 arguments>"), "{shown}");
        let words: Vec<&str> = [
            SudoOutcome::Ran { code: None, stdout: Secret(vec![]), stderr: Secret(vec![]), cut: false },
            SudoOutcome::refused("x"),
            SudoOutcome::TimedOut,
            SudoOutcome::PasswordRefused,
            SudoOutcome::Interrupted,
            SudoOutcome::failed("x"),
        ]
        .iter()
        .map(SudoOutcome::word)
        .collect();
        assert_eq!(words, ["ran", "refused", "timed_out", "password_refused", "interrupted", "failed"]);
    }

    #[test]
    fn a_sudo_message_has_these_fields_and_no_other_so_none_carries_a_password_or_confirms() {
        let (from_clients, from_daemon) = sudo_messages();
        let outcome = |o: SudoOutcome| match o {
            SudoOutcome::Ran { code: _, stdout: Secret(_), stderr: Secret(_), cut: _ } => 4,
            SudoOutcome::Refused { reason: _ } | SudoOutcome::Failed { reason: _ } => 1,
            SudoOutcome::TimedOut | SudoOutcome::PasswordRefused | SudoOutcome::Interrupted => 0,
        };
        let mut fields = 0;
        for m in from_clients {
            fields += match m {
                ClientMsg::SudoRequest { req: _, session: _, host: Secret(_), words: Secret(_), cwd: Secret(_) } => 5,
                ClientMsg::SudoAnswer { id: _, step: SudoStep::Running } => 1,
                ClientMsg::SudoAnswer { id: _, step: SudoStep::Pass { reason: _ } } => 2,
                ClientMsg::SudoAnswer { id: _, step: SudoStep::Done(o) } => 1 + outcome(o),
                other => panic!("not a sudo message: {other:?}"),
            };
        }
        for m in from_daemon {
            fields += match m {
                DaemonMsg::SudoAsk(ask) => {
                    let SudoAsk { id: _, session: _, host: Secret(_), words: Secret(_), cwd: Secret(_) } = *ask;
                    5
                }
                DaemonMsg::SudoGone { id: _ } | DaemonMsg::SudoGrant { id: _ } => 1,
                DaemonMsg::SudoResult { req: _, outcome: o } => 1 + outcome(o),
                other => panic!("not a sudo message: {other:?}"),
            };
        }
        assert_eq!(fields, 44);
        let src = include_str!("wire.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        let names: std::collections::BTreeSet<&str> = code
            .match_indices("Sudo")
            .map(|(i, _)| {
                let rest = &code[i..];
                &rest[..rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len())]
            })
            .collect();
        let known: std::collections::BTreeSet<&str> =
            ["SudoRequest", "SudoAnswer", "SudoAsk", "SudoGone", "SudoGrant", "SudoResult", "SudoStep", "SudoOutcome"]
                .into_iter()
                .collect();
        assert_eq!(names, known, "a new sudo message or type is added to this test by hand");
    }

    #[test]
    fn only_a_bridge_and_the_tailnet_are_remote_and_a_tailnet_hello_reads_back_with_its_node() {
        assert!(!Via::Direct.is_remote());
        assert!(Via::Bridge { env: Secret(vec![]) }.is_remote());
        assert!(Via::Tailnet { node: "pauli".into() }.is_remote());
        let hello = ClientMsg::Hello {
            magic: MAGIC,
            version: VERSION,
            role: Role::Control,
            name: "gui".into(),
            via: Via::Tailnet { node: "pauli".into() },
        };
        let mut buf = vec![];
        write_msg(&mut buf, &hello).unwrap();
        assert_eq!(
            read_hello(&mut &buf[..]).unwrap(),
            HelloRead::Hello { role: Role::Control, name: "gui".into(), via: Via::Tailnet { node: "pauli".into() } }
        );
    }

    fn snap(cols: u16, rows: u16, fill: &str) -> Snapshot {
        Snapshot {
            cols,
            rows,
            cells: vec![Cell { text: fill.into(), ..Default::default() }; cols as usize * rows as usize],
            seq: 1,
            ..Default::default()
        }
    }

    #[test]
    fn frames_round_trip_and_carry_only_changed_rows() {
        let a = snap(4, 3, "a");
        let mut b = a.clone();
        b.cells[5] =
            Cell { text: "한".into(), width: Width::Wide, fg: Some(Rgb { r: 1, g: 2, b: 3 }), ..Default::default() };
        b.seq = 2;
        b.title = "t".into();
        b.modes.alt_screen = true;
        b.modes.kitty_keyboard = 5;
        let full = frame_between("s", None, &a);
        assert!(full.full && full.changed.len() == 3);
        let diff = frame_between("s", Some(&a), &b);
        assert!(!diff.full);
        assert_eq!(diff.changed.iter().map(|r| r.y).collect::<Vec<_>>(), vec![1]);
        let mut buf = vec![];
        write_msg(&mut buf, &DaemonMsg::Frame(diff.clone())).unwrap();
        let back: DaemonMsg = read_msg(&mut &buf[..]).unwrap();
        assert_eq!(back, DaemonMsg::Frame(diff.clone()));
        let mut mirror = Snapshot::default();
        apply_frame(&mut mirror, &full);
        apply_frame(&mut mirror, &diff);
        assert!(mirror.cells == b.cells);
        assert_eq!((mirror.seq, mirror.title.as_str(), mirror.modes), (2, "t", b.modes));
        let c = snap(5, 3, "c");
        assert!(frame_between("s", Some(&b), &c).full);
    }

    #[test]
    fn keys_and_mice_round_trip() {
        let k = KeyInput::parse("ctrl+c").unwrap();
        let w = WireKey::from(&k);
        let back = w.to_key_input().unwrap();
        assert_eq!((back.key, back.action, back.mods, back.unshifted), (k.key, k.action, k.mods, k.unshifted));
        let m = MouseInput::at_pixel(MouseAction::Press, Some(MouseButton::Left), 3.0, 4.0);
        let mb = WireMouse::from(&m).to_mouse_input().unwrap();
        assert_eq!((mb.action, mb.button, mb.x), (m.action, m.button, m.x));
        assert!(WireKey { key: 99_999, ..w }.to_key_input().is_none());
    }

    #[test]
    fn oversized_and_truncated_frames_are_errors() {
        let mut big = vec![];
        big.extend_from_slice(&((MAX_FRAME as u32) + 1).to_le_bytes());
        assert!(read_msg::<DaemonMsg>(&mut &big[..]).is_err());
        let mut buf = vec![];
        write_msg(&mut buf, &ClientMsg::ListSessions).unwrap();
        assert!(read_msg::<ClientMsg>(&mut &buf[..buf.len() - 1]).is_err());
    }

    #[test]
    fn underlines_and_links_round_trip() {
        let a = snap(4, 2, "");
        let mut b = a.clone();
        let l: std::sync::Arc<str> = "https://example.com/a".into();
        for x in 0..3 {
            b.cells[4 + x].link = Some(l.clone());
        }
        b.cells[4].flags = CellFlags(CellFlags::UNDERLINE);
        b.cells[4].underline = Underline::Curly;
        b.cells[4].underline_color = Some(Rgb { r: 9, g: 8, b: 7 });
        let f = frame_between("s", Some(&a), &b);
        assert_eq!(f.changed.len(), 1);
        assert_eq!(f.changed[0].links, vec!["https://example.com/a".to_string()]);
        assert_eq!(f.changed[0].cells.iter().map(|c| c.link).collect::<Vec<_>>(), vec![1, 1, 1, 0]);
        let mut m = a.clone();
        apply_frame(&mut m, &f);
        assert_eq!(m.cells, b.cells);
    }
}
