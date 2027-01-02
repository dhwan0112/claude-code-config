mod encode;
mod engine;
#[cfg(feature = "ghostty")]
pub mod ghostty;
pub mod keys;
pub mod native;
pub mod osc;
pub mod theme;
pub mod types;
pub mod vt;

use std::ffi::OsString;
use std::io::Read;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use crossbeam_channel::{bounded, unbounded, Receiver, Sender};

pub use haetty_pty::{is_system_console_host, CommandSpec, ExitStatus, PtyOptions, PtySize, SpawnSerial};
#[cfg(windows)]
pub use haetty_pty::{Console, ConsoleProgram, Piped};
pub use osc::{ProgramStatus, Progress, StatusApp, StatusKind, StatusState};
pub use types::*;

use engine::{Cmd, EngineConfig};

pub const XTVERSION: &str = concat!("haetty(", env!("CARGO_PKG_VERSION"), ")");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSchemePref {
    Dark,
    Light,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TermColors {
    pub default_fg: Rgb,
    pub default_bg: Rgb,
    pub palette: Option<[Rgb; 16]>,
    pub cursor_color: Option<Rgb>,
}

impl TermColors {
    pub fn of(t: &theme::Theme) -> TermColors {
        TermColors {
            default_fg: t.foreground,
            default_bg: t.background,
            palette: Some(t.palette),
            cursor_color: t.cursor_color,
        }
    }
}

pub const DEFAULT_SCROLLBACK_LIMIT: usize = 12_000_000;

#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub command: CommandSpec,
    pub size: GridSize,
    pub scrollback_limit: usize,
    pub pty: PtyOptions,
    pub color_scheme: ColorSchemePref,
    pub default_fg: Rgb,
    pub default_bg: Rgb,
    pub palette: Option<[Rgb; 16]>,
    pub cursor_color: Option<Rgb>,
    pub sync_timeout: Duration,
    pub terminal_env: bool,
    pub trace_replies: bool,
    pub raw_log: Option<PathBuf>,
    pub engine: vt::EngineKind,
    pub program_status: bool,
}

impl SessionConfig {
    pub fn new(command: CommandSpec) -> Self {
        let mut c = Self {
            command,
            size: GridSize::new(120, 36),
            scrollback_limit: DEFAULT_SCROLLBACK_LIMIT,
            pty: PtyOptions::default(),
            color_scheme: ColorSchemePref::Dark,
            default_fg: Rgb::default(),
            default_bg: Rgb::default(),
            palette: None,
            cursor_color: None,
            sync_timeout: Duration::from_millis(500),
            terminal_env: true,
            trace_replies: false,
            raw_log: None,
            engine: vt::EngineKind::default_kind(),
            program_status: false,
        };
        c.apply_theme(&theme::Theme::default());
        c
    }

    pub fn apply_theme(&mut self, t: &theme::Theme) {
        self.default_fg = t.foreground;
        self.default_bg = t.background;
        self.palette = Some(t.palette);
        self.cursor_color = t.cursor_color;
    }
}

#[derive(Clone, Debug)]
pub enum SessionEvent {
    Wakeup,
    Title(String),
    Pwd(String),
    Bell,
    ClipboardWrite(String),
    Notification { title: Option<String>, body: String },
    Progress(Progress),
    ProgramStatus(ProgramStatus),
    Reply(Vec<u8>),
    Exited(ExitStatus),
    Error(String),
}

#[derive(Clone)]
pub struct SessionHandle {
    tx: Sender<Cmd>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    backend: String,
    pid: Option<u32>,
}

pub struct Session {
    pub handle: SessionHandle,
    pub events: Receiver<SessionEvent>,
    engine: Option<thread::JoinHandle<()>>,
}

pub const CHILD_MARKERS: [&str; 8] = [
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_BRIDGE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_PID",
];

pub const TERMINAL_ENV: [(&str, Option<&str>); 6] = [
    ("TERM", Some("xterm-256color")),
    ("COLORTERM", Some("truecolor")),
    ("TERM_PROGRAM", Some("haetty")),
    ("TERM_PROGRAM_VERSION", Some(env!("CARGO_PKG_VERSION"))),
    ("TMUX", None),
    ("TMUX_PANE", None),
];

impl Session {
    pub fn spawn(cfg: SessionConfig) -> std::io::Result<Session> {
        let mut command = cfg.command.clone();
        if cfg.terminal_env {
            let mut env: Vec<(OsString, Option<OsString>)> =
                TERMINAL_ENV.iter().map(|(k, v)| (OsString::from(*k), v.map(OsString::from))).collect();
            env.extend(CHILD_MARKERS.iter().map(|m| (OsString::from(*m), None)));
            env.append(&mut command.env);
            command.env = env;
        }

        let gs = cfg.size.clamped();
        let pty_size = PtySize {
            cols: gs.cols.max(1),
            rows: gs.rows.max(1),
            pixel_width: gs.cols.saturating_mul(gs.cell_width),
            pixel_height: gs.rows.saturating_mul(gs.cell_height),
        };
        let spawned = haetty_pty::spawn(&command, pty_size, &cfg.pty)?;
        let backend = spawned.control.describe();
        let pid = spawned.child.pid();

        let raw_log = match &cfg.raw_log {
            Some(p) => Some(std::fs::OpenOptions::new().create(true).append(true).open(p)?),
            None => None,
        };

        let (tx, rx) = unbounded::<Cmd>();
        let (dtx, drx) = bounded::<Cmd>(1024);
        let (ev_tx, ev_rx) = unbounded::<SessionEvent>();

        let mut reader = spawned.reader;
        let tx_r = dtx.clone();
        thread::Builder::new().name("haetty-pty-reader".into()).spawn(move || {
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx_r.send(Cmd::Output(buf[..n].to_vec())).is_err() {
                            return;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            let _ = tx_r.send(Cmd::OutputClosed);
        })?;

        let mut child = spawned.child;
        let tx_w = dtx;
        thread::Builder::new().name("haetty-child-waiter".into()).spawn(move || {
            let status = child.wait().unwrap_or(ExitStatus { code: None, signal: None });
            let _ = tx_w.send(Cmd::ChildExited(status));
        })?;

        let ecfg = EngineConfig {
            size: gs,
            scrollback_limit: cfg.scrollback_limit,
            color_scheme: cfg.color_scheme,
            default_fg: cfg.default_fg,
            default_bg: cfg.default_bg,
            palette: cfg.palette,
            cursor_color: cfg.cursor_color,
            sync_timeout: cfg.sync_timeout,
            xtversion: XTVERSION.to_owned(),
            trace_replies: cfg.trace_replies,
            raw_log,
            engine: cfg.engine,
            program_status: cfg.program_status,
        };
        let writer = spawned.writer;
        let control = spawned.control;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_e = stop.clone();
        let engine = thread::Builder::new()
            .name("haetty-engine".into())
            .spawn(move || engine::run(ecfg, rx, drx, ev_tx, writer, control, stop_e))?;

        Ok(Session { handle: SessionHandle { tx, backend, pid, stop }, events: ev_rx, engine: Some(engine) })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.handle.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = self.handle.tx.send(Cmd::Shutdown);
        if let Some(j) = self.engine.take() {
            let _ = j.join();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotPasted {
    NotBracketed,
    NotReading,
    Ended,
}

impl SessionHandle {
    fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
    pub fn backend(&self) -> &str {
        &self.backend
    }
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }
    pub fn write(&self, bytes: impl Into<Vec<u8>>) {
        self.send(Cmd::Input(bytes.into()));
    }
    pub fn key(&self, k: KeyInput) {
        self.send(Cmd::Key(k));
    }
    pub fn mouse(&self, m: MouseInput) {
        self.send(Cmd::Mouse(m));
    }
    pub fn wheel(&self, lines: i32, col: u16, row: u16, mods: Mods) {
        self.send(Cmd::Wheel { lines, col, row, mods });
    }
    pub fn paste(&self, text: impl Into<String>) {
        self.send(Cmd::Paste(text.into()));
    }
    pub fn paste_whole(&self, text: impl Into<String>) -> Result<(), NotPasted> {
        let (tx, rx) = bounded(1);
        self.send(Cmd::PasteWhole(text.into(), tx));
        rx.recv().unwrap_or(Err(NotPasted::Ended))
    }
    pub fn focus(&self, focused: bool) {
        self.send(Cmd::Focus(focused));
    }
    pub fn resize(&self, size: GridSize) {
        self.send(Cmd::Resize(size));
    }
    pub fn scroll(&self, to: ScrollTo) {
        self.send(Cmd::Scroll(to));
    }
    pub fn set_color_scheme(&self, s: ColorSchemePref) {
        self.send(Cmd::SetColorScheme(s));
    }

    pub fn set_colors(&self, c: TermColors) {
        self.send(Cmd::SetColors(c));
    }
    pub fn snapshot(&self) -> Option<Snapshot> {
        let (tx, rx) = bounded(1);
        self.send(Cmd::Snapshot(tx));
        rx.recv().ok()
    }
    pub fn dump(&self, fmt: DumpFormat) -> Option<String> {
        let (tx, rx) = bounded(1);
        self.send(Cmd::Dump(fmt, tx));
        rx.recv().ok()
    }
    pub fn rows(&self, from: u64, count: u32) -> Option<TextRows> {
        let (tx, rx) = bounded(1);
        self.send(Cmd::Rows(from, count, tx));
        rx.recv().ok()
    }
}
