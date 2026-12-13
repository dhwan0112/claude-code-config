//! Wire types and framing (DESIGN.md §3.6). Frames are a `u32` little-endian
//! length followed by a postcard-encoded message. postcard encodes enum
//! variants by index, and a receiver cannot skip one it does not know: any
//! new variant or field bumps [`VERSION`] (an older daemon refuses the
//! newer client in `Hello`, which the GUI explains).
//!
//! Text that came from the user or a program (pastes, hook payloads, file
//! contents) is wrapped in [`Secret`], whose `Debug` shows only its size, so
//! logging a message never logs its content.

use std::io::{self, Read, Write};

use haetty_core::{
    Cell, CellFlags, Cursor, CursorShape, GridSize, Key, KeyAction, KeyInput, Modes, Mods, MouseAction, MouseButton,
    MouseInput, ProgramStatus, Progress, Rgb, ScrollTo, Scrollbar, SessionEvent, Snapshot, TextRow, TextRows,
    Underline, Width,
};
use serde::{Deserialize, Serialize};

pub const MAGIC: [u8; 4] = *b"CCTM";
pub const VERSION: u32 = 29;
/// Largest accepted frame; a bigger length closes the connection.
pub const MAX_FRAME: usize = 32 << 20;

pub type SessionId = String;

/// Content that must not reach a log: `Debug` prints its size only.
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
    /// The local GUI: input and session management.
    Control,
    /// Read-only: lists and frames, never input.
    Observe,
    /// Hook and status-line processes: only `Hook` and `StatusLine`.
    Report,
}

/// How a connection reached the daemon (version 25; design/14 §14.5, §14.14). A client always says `Direct`; `haetty
/// bridge` replaces it with `Bridge` and its own environment, and the daemon's tailnet listener sets `Tailnet` itself
/// (version 28), so a client behind a bridge or on the tailnet cannot choose either, and a `Hello` that claims
/// `Tailnet` anywhere else is refused.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub enum Via {
    #[default]
    Direct,
    /// Through `haetty bridge` (over SSH): the environment is the bridge's, given to sessions this connection creates.
    Bridge { env: Secret<Vec<(String, String)>> },
    /// Through the daemon's own tailnet listener from the node `node` (its name without the tailnet suffix): the
    /// sessions this connection creates get the daemon's environment.
    Tailnet { node: String },
}

impl Via {
    /// Whether the connection came from another machine (`Bridge` or `Tailnet`): the one question every rule that
    /// treats a remote client differently asks, so that no rule can miss a way of reaching the daemon.
    pub fn is_remote(&self) -> bool {
        match self {
            Via::Direct => false,
            Via::Bridge { .. } | Via::Tailnet { .. } => true,
        }
    }

    /// How the connection came, for a log line or a refusal.
    pub fn way(&self) -> &'static str {
        match self {
            Via::Direct => "this machine",
            Via::Bridge { .. } => "a bridge",
            Via::Tailnet { .. } => "the tailnet",
        }
    }
}

/// Who produced an input message (DESIGN.md §3.7). While a session waits
/// for a Claude Code permission answer, only `Human` input is accepted.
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

/// What a new session runs. The environment is used for the child only and
/// never written to disk (DESIGN.md §3.6).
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
    /// The theme's colours 0–15 (empty: the daemon's default theme; 16–255
    /// are never themed). Version 5.
    pub palette: Vec<[u8; 3]>,
    /// The theme's cursor colour (OSC 12). Version 5.
    pub cursor_color: Option<[u8; 3]>,
    /// Claude Code integration (hooks, status line) when the program is
    /// Claude Code (DESIGN.md §3.13).
    pub claude_integration: bool,
    /// A zsh shell tab with the integration gets haetty's startup folder, which keeps the `claude` proxy first on
    /// `PATH` (DESIGN.md §13.8). Version 17.
    pub shell_integration: bool,
    /// haetty acts as Claude Code's editor for this tab: Edit and Write proposals show in the diff overlay (DESIGN.md
    /// §13.9). Version 18.
    pub ide_integration: bool,
    /// The terminal engine, `ghostty` or `native` (empty: the daemon's
    /// default; DESIGN.md §10.4). Version 9.
    pub engine: String,
    /// Answer OSC 7501's probe and report the program's record (`program-status = on`). Version 26.
    pub program_status: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Running,
    Exited { code: Option<u32> },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SessionInfo {
    pub id: SessionId,
    pub program: String,
    pub title: String,
    pub cwd: String,
    pub state: SessionState,
    /// Unix time in milliseconds.
    pub created_ms: u64,
    pub pid: Option<u32>,
    pub cols: u16,
    pub rows: u16,
    /// The program's arguments as the client gave them (without what the
    /// daemon adds, e.g. Claude Code's `--settings`).
    pub args: Vec<String>,
    /// Control clients attached right now (0 = detached: its window is gone).
    pub attached: u32,
    /// Claude Code's session id, once a hook or the status line said it.
    pub claude_session: String,
    pub attention: Attention,
    /// Claude Code: between UserPromptSubmit and Stop.
    pub busy: bool,
    /// Claude Code: turns finished.
    pub turns: u32,
    /// Claude Code: background work in flight when the latest turn ended (version 16).
    pub background: u32,
    /// Claude Code: the latest turn's worker report (DESIGN.md §8.2).
    pub report: Option<WorkerReport>,
    /// The person allowed observe-only readers (`haetty screen`, `haetty
    /// events`) to see this session (DESIGN.md §6.1; default off). Version 8.
    pub observable: bool,
    /// Rows of scrollback above the screen, as of the latest screen
    /// change (version 11): the soak tells from it when the scrollback is
    /// full (it stops growing).
    pub scrollback: u64,
    /// The session's messages (stage PT; version 22).
    pub messages: MessageMarks,
    /// The PTY backend the session runs on, as the PTY layer describes it: `unix-pty`, `conpty embedded 1.25… flags=0x8`,
    /// `conpty in-box conhost flags=0x0` (version 24).
    pub pty: String,
}

impl SessionInfo {
    /// What an observer may see of a session whose observing is off: its id, `observable: false`, nothing else.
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
        }
    }

    /// Windows: the session runs in Windows' own console host, because the ConPTY haetty ships could not be written
    /// or loaded (DESIGN.md §2.1: the tab's dim `†`).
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
        /// Last, so an older daemon still reads the version and refuses (version 25).
        via: Via,
    },
    ListSessions,
    Create {
        req: u32,
        spec: CreateSpec,
    },
    Attach {
        session: SessionId,
    },
    Detach {
        session: SessionId,
    },
    /// The client applied the last frame of `session` and wants the next.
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
    /// 0 dark, 1 light, 2 unknown.
    SetColorScheme {
        session: SessionId,
        scheme: u8,
    },
    /// End the session (kills the program) and forget it.
    Close {
        session: SessionId,
    },
    /// A Claude Code hook event; `json` is the hook's stdin. `ts_ms`: when
    /// the hook process started (orders events of concurrent hooks).
    /// `snapshot`: for an edit tool's PreToolUse, the file before the edit.
    Hook {
        session: Option<SessionId>,
        event: String,
        json: Secret<String>,
        ts_ms: u64,
        snapshot: Option<PreSnapshot>,
    },
    /// Claude Code status line JSON.
    StatusLine {
        session: Option<SessionId>,
        json: Secret<String>,
        ts_ms: u64,
    },
    /// The user saw the tab: a "waiting" mark goes (a question stays).
    ClearAttention {
        session: SessionId,
    },
    /// The last edit of the session, before and after (answer: `Edit`).
    GetEdit {
        session: SessionId,
        /// An earlier edit by its tool call id (stage PL), else the last.
        #[serde(default)]
        id: Option<String>,
    },
    /// Answered with `Synced` once every earlier message was handled.
    Sync,
    /// Friction seen by the GUI (a slow frame, a panic), for the daemon's
    /// event log: a kind and derived fields, never typed or shown text.
    Friction {
        kind: String,
        fields: Vec<(String, String)>,
    },
    /// New theme colours for a running session (Control only; version 6).
    SetTheme {
        session: SessionId,
        colors: WireColors,
    },
    /// Allow or stop observe-only readers for a session (Control only;
    /// DESIGN.md §6.1; version 8).
    SetObservable {
        session: SessionId,
        on: bool,
    },
    /// Observe only: the event log after `cursor` (a `seq`), only events of
    /// sessions while they were observable; answered with `Events`. With
    /// `follow`, every later such event comes as `Events` too.
    ReadEvents {
        cursor: u64,
        follow: bool,
    },
    /// Observe only: an observable session's screen text and state
    /// (`Screen`); `Denied` when the session is not observable.
    GetScreen {
        session: SessionId,
    },
    /// The daemon's own resource counts, now and the largest since it started (answer: `Health`; any role but
    /// Report; version 12). No session content.
    GetHealth,
    /// A session's Claude Code state, the agent table included (answer: `ClaudeState`; read-only, as `ListSessions`; an
    /// observe-only client gets it only for an observable session; version 14).
    GetClaude {
        session: SessionId,
    },
    /// A session's recent event-log lines (agents, edits, questions, turns; answer: `SessionLog`; read-only, as
    /// `GetClaude`; version 14). Derived fields only.
    GetSessionLog {
        session: SessionId,
    },
    /// Up to `count` rows' text from the session row `from` on, the scrollback included (`Scrollbar::dropped`;
    /// answer: `Rows`; read-only, on `GetClaude`'s line; version 19). A selection's text beyond the screen.
    GetRows {
        session: SessionId,
        from: u64,
        count: u32,
    },
    /// The proxy (a `claude` typed in a shell tab) reports the arguments kept for resuming the conversation (Report
    /// only; version 21).
    ClaudeArgs {
        session: SessionId,
        args: Secret<Vec<String>>,
    },
    /// The session's recent edits as Claude Code shows them, for the inline diff (answer: `Patches`; read-only, on
    /// `GetClaude`'s line; version 20).
    GetPatches {
        session: SessionId,
    },
    /// The person's answer to an editor proposal (`Ide`): Control only, `Human` only (DESIGN.md §13.9; version 18).
    IdeAnswer {
        session: SessionId,
        origin: Origin,
        id: u64,
        accept: bool,
    },
    /// A message to a session, delivered as program input after its turn ends, never during a permission question
    /// (stage PT, DESIGN.md §8.4; Control only; answer: `MessageResult`). An `ask` waits for an answer: the next
    /// message sent to the asking session answers it instead of being pasted.
    SendMessage {
        req: u32,
        from: Option<SessionId>,
        from_name: String,
        to: Option<SessionId>,
        ask: bool,
        text: Secret<String>,
    },
    /// Withdraws a message that has not been delivered (Control only; answer: `MessageResult`).
    CancelMessage {
        req: u32,
        id: u64,
    },
    /// Messages to or from a session, or all (`None`; Control only) — the waiting ones and the latest others (answer:
    /// `Messages`; read-only, on `GetClaude`'s line).
    GetMessages {
        session: Option<SessionId>,
    },
    /// "Stop messages to this tab" (`on: false`: the queue emptied and further messages refused) or receive again
    /// (Control only).
    SetReceive {
        session: SessionId,
        on: bool,
    },
    /// A read-only question about the daemon's machine (stage R3; answer: `Answer` with the same `req`; on
    /// `GetClaude`'s line: an observe-only client only for observable sessions; version 27).
    Query {
        req: u32,
        query: crate::query::Query,
    },
    /// Ends one process of a session (stage TM; Control with `Origin::Human` only; answer: `ProcessEnd` with the
    /// same `req`). `start` is the process's start time from `ProcessRow::start`: with the id it names the process.
    /// The first request for a process sends the polite signal, a second within 5 s the forced one (version 29).
    EndProcess {
        req: u32,
        session: SessionId,
        origin: Origin,
        pid: u32,
        start: u64,
    },
}

/// One line of the daemon's event log (DESIGN.md §3.8): derived fields only
/// — never typed or shown text.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LogEvent {
    pub seq: u64,
    pub ms: u64,
    pub kind: String,
    pub session: SessionId,
    pub fields: Vec<(String, String)>,
}

/// What an observe-only reader sees of a session (DESIGN.md §6.1).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ScreenView {
    pub id: SessionId,
    pub program: String,
    pub title: String,
    pub cwd: String,
    pub state: SessionState,
    pub cols: u16,
    pub rows: u16,
    /// The visible screen, one line per row (trailing blank rows dropped).
    pub text: Secret<String>,
    pub cursor: Option<(u16, u16)>,
    /// Claude Code with the integration: its state and attention mark.
    pub claude: Option<ObservedClaude>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ObservedClaude {
    pub attention: Attention,
    pub busy: bool,
    pub turns: u32,
    pub name: String,
    pub model: String,
    /// The latest worker report's `STATUS` (`verified`, `blocked`, …).
    pub report_status: Option<String>,
}

/// [`haetty_core::TermColors`] on the wire.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireColors {
    pub default_fg: [u8; 3],
    pub default_bg: [u8; 3],
    /// Colours 0–15; empty: libghostty-vt's built-in ones.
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

/// A file as the hook found it before an edit tool ran.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PreSnapshot {
    pub path: String,
    pub status: SnapStatus,
    pub text: Secret<Option<String>>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapStatus {
    /// The file did not exist.
    New,
    Copied,
    /// Larger than the 2 MiB limit.
    TooLarge,
    /// Not UTF-8 text.
    Binary,
    /// Looks like a credential or key file: never read.
    Skipped,
    Error,
}

/// What a tab marks (DESIGN.md §3.13): `Wait` — Claude Code finished or
/// idles at its prompt; `Ask` — a permission question waits for a person's
/// answer. The mark goes at the answer; the program-input hold is
/// `ClaudeInfo::asking`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Attention {
    #[default]
    None,
    Wait,
    Ask,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Limit {
    /// `five_hour`, `seven_day`, `spend_limit`, …
    pub name: String,
    pub used_pct: f32,
    /// Unix seconds.
    pub resets_at: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct EditMeta {
    pub path: String,
    /// `main` or the subagent type.
    pub agent: String,
    pub at_ms: u64,
    pub added: u32,
    pub removed: u32,
    /// Before/after known (else only the path is shown).
    pub diffable: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Worker {
    pub id: String,
    pub kind: String,
    pub started_ms: u64,
    pub ended_ms: Option<u64>,
    /// The agent that started it (`""`: the main agent), from the parent's Agent tool call (version 14).
    #[serde(default)]
    pub parent: String,
    /// 1 for an agent the main agent started, 2 for one of its agents, …
    #[serde(default)]
    pub depth: u8,
    /// The model it started on (`resolvedModel` of the Agent tool), e.g. `claude-haiku-5-5`.
    #[serde(default)]
    pub model: String,
    /// Launched in the background (`async_launched`).
    #[serde(default)]
    pub background: bool,
    /// A fork of the conversation (`/subtask`).
    #[serde(default)]
    pub fork: bool,
    /// Runs in its own git worktree (`isolation: worktree`).
    #[serde(default)]
    pub worktree: bool,
    /// The tool it runs now (`""`: none).
    #[serde(default)]
    pub tool: String,
    /// The current tool's target: a file name or pattern (shown, never logged).
    #[serde(default)]
    pub target: String,
    /// Tool calls finished.
    #[serde(default)]
    pub calls: u32,
    /// Its Agent tool call failed.
    #[serde(default)]
    pub failed: bool,
    /// A permission question of this agent is open.
    #[serde(default)]
    pub asking: bool,
    /// The Agent call's short description (written by the model; shown, never logged; version 15).
    #[serde(default)]
    pub description: String,
    /// The `STATUS:` its last message ended with (`verified`, `blocked`, `needs_review`), if any (version 15).
    #[serde(default)]
    pub status: String,
}

/// One file Claude Code changed in this conversation: the sums of its edits' line counts (version 14).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct FileStat {
    pub path: String,
    pub added: u64,
    pub removed: u64,
    pub edits: u32,
    pub at_ms: u64,
}

/// What haetty knows about the Claude Code session in a tab, from hooks and
/// status-line JSON (derived fields only; never prompts or file contents).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ClaudeInfo {
    /// Claude Code's session id (UUID), for `--resume`.
    pub claude_session: String,
    pub name: String,
    pub model: String,
    pub attention: Attention,
    /// Program input is refused: a permission dialog is open, or a person answered one and its turn has not ended
    /// (docs/history/2026-11-09-k1-attention.md). Unlike the mark, it does not clear at the answer.
    #[serde(default)]
    pub asking: bool,
    /// Between UserPromptSubmit and Stop.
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
    /// Changes whenever the session's patches (`GetPatches`) do: a tool started or finished an edit (version 20).
    #[serde(default)]
    pub patch_gen: u64,
    /// The arguments a `claude` typed in a shell tab was started with, as kept for resuming it
    /// (`haetty_cc::launch::kept`; version 21).
    #[serde(default)]
    pub launch_args: Secret<Vec<String>>,
    /// Running subagents, then the last finished ones.
    pub workers: Vec<Worker>,
    pub cache_warm: Option<bool>,
    pub cache_hit_pct: Option<f32>,
    /// Last status-line update, Unix ms.
    pub updated_ms: u64,
    /// Turns finished (Stop / StopFailure) since the session started.
    pub turns: u32,
    /// Background work in flight (shells, agents, monitors) when the latest turn ended: the length of Stop's
    /// `background_tasks`; 0 again when a turn starts (version 16).
    pub background: u32,
    /// The worker report of the latest finished turn (DESIGN.md §8.2);
    /// cleared when a new turn starts.
    pub report: Option<WorkerReport>,
    /// Started through the `claude` proxy in a shell tab (stage PH, H1; version 13).
    #[serde(default)]
    pub via_proxy: bool,
    /// The proxied Claude Code ended (its `SessionEnd`): the tab is a shell tab again. Sent once (version 13).
    #[serde(default)]
    pub ended: bool,
    /// The session's effort level (`effort.level` of the status line or a hook), e.g. `medium` (version 14).
    #[serde(default)]
    pub effort: String,
    /// The conversation's transcript path (the agents' transcripts are beside it, `<id>/subagents/`).
    #[serde(default)]
    pub transcript: String,
    /// The files changed in this conversation, the most recent first (version 14).
    #[serde(default)]
    pub files: Vec<FileStat>,
    /// The tab's messages, set by the daemon (stage PT; version 22).
    #[serde(default)]
    pub messages: MessageMarks,
    /// The newest correction candidate, set by the daemon (stage PL; version 23): a mark, never a record.
    #[serde(default)]
    pub correction: Option<Correction>,
}

/// A moment the person probably corrected Claude (stage PL): where and how it was seen, never what was said.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Correction {
    /// `rejected`, `interrupted`, `person-edit`, `repeated-failure` or `re-edited`.
    pub kind: String,
    pub file: String,
    pub lines: Option<(u32, u32)>,
    /// The tool call's id: the edit snapshot's id when the call was an edit.
    pub evidence: String,
    pub at_ms: u64,
}

/// What a tab shows of its messages (stage PT): no text, only counts and who.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MessageMarks {
    /// Messages waiting for this session's turn to end.
    pub queued: u32,
    /// The tab receives messages (the default); off: "Stop messages to this tab".
    pub receive: bool,
    /// This session waits for an answer to its `haetty ask`.
    pub asking: bool,
    /// The sender of the latest message delivered to or waiting for this session (`MessageFrom::label`).
    pub last_from: String,
}

impl Default for MessageMarks {
    fn default() -> MessageMarks {
        MessageMarks { queued: 0, receive: true, asking: false, last_from: String::new() }
    }
}

/// Where a message stands (stage PT).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageState {
    /// Waits for the receiver's turn to end (an ask to the person only: waits for the person's answer).
    Queued,
    /// Pasted into the receiver as one program paste and one Enter.
    Delivered,
    /// An ask that got its answer.
    Answered,
    /// Withdrawn by `haetty send --cancel`, by "Stop messages to this tab", or by the asking command's end.
    Cancelled,
}

/// A message between sessions (stage PT). The text stays on screen: never in a log.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireMessage {
    pub id: u64,
    /// The sending session; `None`: the person (the window).
    pub from: Option<SessionId>,
    /// A short name of the sender the sender gave (a task id such as `t3`), may be empty.
    pub from_name: String,
    /// The receiving session; `None`: an ask for the person only.
    pub to: Option<SessionId>,
    pub ask: bool,
    pub state: MessageState,
    pub at_ms: u64,
    pub text: Secret<String>,
    /// An ask's answer, once it has one.
    pub answer: Option<Secret<String>>,
}

/// A worker's report (`STATUS:` … `NEXT_ACTION:` at the end of its final
/// message). The texts never reach a log.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct WorkerReport {
    /// `verified`, `blocked` or `needs_review`.
    pub status: String,
    pub artifact: Secret<String>,
    pub evidence: Secret<String>,
    pub blockers: Secret<String>,
    pub next_action: Secret<String>,
    /// When the turn ended, Unix ms.
    pub at_ms: u64,
    /// Read from the transcript (the Stop hook had no final message).
    pub from_transcript: bool,
}

/// The last edit with its text before and after.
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
    /// 0 narrow, 1 wide, 2 spacer.
    pub width: u8,
    /// The underline's kind as SGR 4:N (1 to 5; protocol 10).
    pub underline: u8,
    pub underline_color: Option<[u8; 3]>,
    /// The hyperlink: 0 none, else a number in its row's [`WireRow::links`]
    /// from 1.
    pub link: u16,
}

/// One row of a [`Frame`] (protocol 10).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireRow {
    pub y: u16,
    pub cells: Vec<WireCell>,
    /// The hyperlink targets of the row's cells (`WireCell::link`), each
    /// once. Shown text: never logged.
    pub links: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireCursor {
    pub x: u16,
    pub y: u16,
    /// 0 block, 1 bar, 2 underline, 3 hollow block.
    pub shape: u8,
    pub blinking: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Frame {
    pub session: SessionId,
    pub seq: u64,
    /// All rows follow (attach, size change); otherwise only changed rows.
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
    /// Bit set of `Modes` booleans (see [`modes_bits`]) and the kitty flags.
    pub modes: u16,
    pub kitty_keyboard: u8,
    /// Total, offset, length, dropped (`Scrollbar`).
    pub scrollbar: (u64, u64, u64, u64),
    /// The rows that go on in the next one (soft wraps), all of them in every frame.
    pub wrapped: Vec<u16>,
}

/// `TextRows` on the wire: each cell's text and its width (0 narrow, 1 wide, 2 the spacer after a wide one).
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
    Notification {
        title: Option<String>,
        body: String,
    },
    Progress(WireProgress),
    /// OSC 7501: `state` and, with `blocked`, `kind` (names of the protocol, revision 0.4). Version 26.
    ProgramStatus {
        state: String,
        kind: Option<String>,
    },
    Exited {
        code: Option<u32>,
        signal: Option<String>,
    },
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
    /// A message the client's role or the session's state does not allow.
    Denied {
        what: String,
    },
    /// The session is gone (closed, or never existed).
    NoSession {
        session: SessionId,
    },
    /// Claude Code state of a session (on attach and on every change).
    Claude {
        session: SessionId,
        info: Box<ClaudeInfo>,
    },
    /// Answer to `GetEdit`.
    Edit {
        session: SessionId,
        edit: Option<Box<EditView>>,
    },
    Synced,
    /// Event-log lines for an observe-only reader; `cursor` = the highest
    /// `seq` the daemon looked at (continue from there).
    Events {
        events: Vec<LogEvent>,
        cursor: u64,
    },
    /// Answer to `GetScreen`.
    Screen(Box<ScreenView>),
    /// Answer to `GetClaude` (version 14).
    ClaudeState {
        session: SessionId,
        info: Box<ClaudeInfo>,
    },
    /// Answer to `GetSessionLog`: the session's recent event-log lines, oldest first (version 14).
    SessionLog {
        session: SessionId,
        events: Vec<LogEvent>,
    },
    /// Answer to `GetHealth` (version 12).
    Health(DaemonHealth),
    /// Answer to `GetRows` (version 19). Shown text: never logged.
    Rows {
        session: SessionId,
        rows: Secret<WireTextRows>,
    },
    /// Answer to `GetPatches` (version 20): oldest first; `gen` is the `ClaudeInfo::patch_gen` they belong to.
    /// File text: never logged.
    Patches {
        session: SessionId,
        gen: u64,
        patches: Secret<Vec<WirePatch>>,
    },
    /// The session's oldest editor proposal waiting for an answer, `None` when none waits (on attach and on every
    /// change; version 18).
    Ide {
        session: SessionId,
        proposal: Option<Box<IdeProposal>>,
    },
    /// Answer to `SendMessage` and `CancelMessage` (version 22): the message's id, or why not.
    MessageResult {
        req: u32,
        result: Result<u64, String>,
    },
    /// Answer to `GetMessages` (version 22), oldest first. Message text: never logged.
    Messages {
        session: Option<SessionId>,
        messages: Vec<WireMessage>,
    },
    /// Answer to `Query` (version 27), in any order: work done off the daemon's main loop.
    Answer {
        req: u32,
        answer: crate::query::Answer,
    },
    /// Answer to `EndProcess` (version 29): the signal sent, or why none was.
    ProcessEnd {
        req: u32,
        result: Result<EndSignal, String>,
    },
}

/// The signal an `EndProcess` sent (on Windows the process is always terminated at once: `Kill`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndSignal {
    Term,
    Kill,
}

/// One edit of a Claude Code session in the shape Claude Code draws it (stage PD): from PostToolUse's
/// `structuredPatch`, or, while the tool waits (a permission question), from the file before it and the tool input.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WirePatch {
    /// The tool call's `tool_use_id`.
    pub id: String,
    pub path: String,
    /// PostToolUse came (the hunks are Claude Code's own).
    pub done: bool,
    pub hunks: Vec<WireHunk>,
}

/// A hunk: its first line before and after, and its lines, each starting with ` `, `-` or `+`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WireHunk {
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<String>,
}

/// An Edit or Write Claude Code proposes through the editor connection (DESIGN.md §13.9).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct IdeProposal {
    pub id: u64,
    pub path: String,
    pub old: Secret<String>,
    pub new: Secret<String>,
}

/// One count of the daemon's own resources (the hourly `health` line of the event log; P1c). On Linux: threads in
/// `/proc/self/task`, open descriptors, `RssAnon`; on Windows: threads, open handles, private bytes. `None` where the
/// system did not answer.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HealthSample {
    pub threads: Option<u32>,
    pub fds: Option<u32>,
    pub anon_kb: Option<u64>,
    /// Sessions the daemon holds (running or exited, not yet closed).
    pub sessions: u32,
    /// Clients connected (each has a reader and a writer thread).
    pub clients: u32,
}

/// `haetty status --json` "health": the current count and, field by field, the largest the daemon saw since it
/// started (counted hourly, after each session start and at each `GetHealth`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DaemonHealth {
    pub now: HealthSample,
    pub max: HealthSample,
    /// Unix time in milliseconds.
    pub started_ms: u64,
}

// ---------------------------------------------------------------- framing

pub fn write_msg<T: Serialize>(w: &mut impl Write, msg: &T) -> io::Result<()> {
    let body = postcard::to_stdvec(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut buf = Vec::with_capacity(body.len() + 4);
    buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
    buf.extend_from_slice(&body);
    w.write_all(&buf)?;
    w.flush()
}

/// Reads one frame; `UnexpectedEof` at a frame boundary means the peer
/// closed the connection.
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

/// The first message of a connection as the daemon and the bridge read it.
#[derive(Debug, PartialEq)]
pub enum HelloRead {
    Hello {
        role: Role,
        name: String,
        via: Via,
    },
    /// A `Hello` of another protocol version; its fields after the version are not read.
    Version(u32),
    NotHello,
}

#[derive(Deserialize)]
enum HelloHead {
    Hello { magic: [u8; 4], version: u32 },
}

/// Reads the first frame: a `Hello` of this version, the version of another one, or something else.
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

// ------------------------------------------------------------ conversions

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

/// A row's cells for the wire, their hyperlink targets gathered in `links`.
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

/// A row from the wire; `links` are its targets, shared with its cells.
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

/// `Modes` booleans as bits, in declaration order.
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

/// The frame that brings a client from `base` (what it has) to `next`: full
/// when there is no base or the size differs, else the changed rows.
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

/// Applies a frame to the client's mirror of the screen.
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
        SessionEvent::ProgramStatus(p) => {
            WireEvent::ProgramStatus { state: p.state.name().into(), kind: p.kind.map(|k| k.name().into()) }
        }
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
        WireEvent::ProgramStatus { state, kind } => match ProgramStatus::from_names(&state, kind.as_deref()) {
            Some(p) => SessionEvent::ProgramStatus(p),
            None => SessionEvent::Error(format!("unknown program status {state}")),
        },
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

        for older in [25, 26, 27, 28] {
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
                "0.8.0 (25), T1·P-R1 (26), R3 (27), TS (28) and this ({VERSION}) refuse each other"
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
        // Through the wire.
        let mut buf = vec![];
        write_msg(&mut buf, &DaemonMsg::Frame(diff.clone())).unwrap();
        let back: DaemonMsg = read_msg(&mut &buf[..]).unwrap();
        assert_eq!(back, DaemonMsg::Frame(diff.clone()));
        let mut mirror = Snapshot::default();
        apply_frame(&mut mirror, &full);
        apply_frame(&mut mirror, &diff);
        assert!(mirror.cells == b.cells);
        assert_eq!((mirror.seq, mirror.title.as_str(), mirror.modes), (2, "t", b.modes));
        // A size change is a full frame.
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

    /// Underline kinds, underline colours and hyperlinks survive a frame;
    /// a row sends each target once.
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
