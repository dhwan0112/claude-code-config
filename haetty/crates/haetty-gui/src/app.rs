use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use haetty_core::theme::Theme;
use haetty_core::{GridSize, Key, KeyInput, MouseAction, MouseButton, MouseInput, SessionEvent, Snapshot};
use haetty_core::{Rgb, TermColors};
use haetty_proto::paths::{osc7_remote_folder, Endpoint};
use haetty_proto::query::{GitAnswer, GitScope, Query};
use haetty_proto::wire::{rgb, Attention, ClaudeInfo, CreateSpec, SessionInfo, SessionState};
use haetty_proto::{Client, Origin, RemoteHandle, RemoteSession, Role};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key as WKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::window::{ImePurpose, Window, WindowId};

use crate::chrome::{self, Chrome};
use crate::clipboard::Clipboard;
use crate::config::Decorations;
use crate::damage;
use crate::diffview::DiffView;
use crate::diffview::{self, Mode as DiffMode};
use crate::font::Fonts;
use crate::geom::Layout;
use crate::gitview;
use crate::input::{self, RawKey, Wheel};
use crate::keymap::{Action, Chord, Keymap};
use crate::links;
use crate::programcolour::{self, ProgramId};
use crate::render::paint::{Look, Painter};
use crate::render::soft::SoftRenderer;
use crate::render::{PaddingStyle, Preedit, Renderer, Scene};
use crate::tabsets::{self, SavedTab};
use crate::tasks::{self, Task};
use crate::titlebar;
use crate::ui::{self, Compose, Palette, Pick, TabView};
use crate::Options;
use haetty_cc::orch::{self, WorkerState};

#[path = "app_conn.rs"]
mod app_conn;
#[path = "app_desktop.rs"]
mod app_desktop;
#[path = "app_devices.rs"]
mod app_devices;
#[path = "app_drag.rs"]
mod app_drag;
#[path = "app_fg.rs"]
mod app_fg;
#[path = "app_fleet.rs"]
mod app_fleet;
#[path = "app_git.rs"]
mod app_git;
#[path = "app_graph.rs"]
mod app_graph;
#[path = "app_hosts.rs"]
mod app_hosts;
#[path = "app_inline.rs"]
mod app_inline;
#[path = "app_keychain.rs"]
mod app_keychain;
#[path = "app_last.rs"]
mod app_last;
#[path = "app_lessons.rs"]
mod app_lessons;
#[path = "app_panel.rs"]
mod app_panel;
#[path = "app_panes.rs"]
mod app_panes;
#[path = "app_procs.rs"]
mod app_procs;
#[path = "app_query.rs"]
mod app_query;
#[path = "app_remote.rs"]
mod app_remote;
#[path = "app_select.rs"]
mod app_select;
#[path = "app_sessions.rs"]
mod app_sessions;
#[path = "app_settings.rs"]
mod app_settings;
#[path = "app_sidebar.rs"]
mod app_sidebar;
#[path = "app_strip.rs"]
mod app_strip;
#[path = "app_sudo.rs"]
mod app_sudo;
#[path = "app_tabat.rs"]
pub(crate) mod app_tabat;
#[path = "app_tabs.rs"]
mod app_tabs;
#[path = "app_transfer.rs"]
mod app_transfer;
#[path = "app_windows.rs"]
mod app_windows;

const CONFIRM: Duration = Duration::from_secs(3);
const PROFILE_WAIT: Duration = Duration::from_millis(1500);
const CLAUDE_FOLDER_TRIES: u64 = 1 << 20;

#[derive(Clone, Copy, PartialEq, Debug)]
enum CloseVia {
    Key,
    Palette,
}

fn close_confirmed(pending: Option<&(String, Instant)>, id: &str, now: Instant) -> bool {
    pending.is_some_and(|(p, t)| p == id && now.saturating_duration_since(*t) < CONFIRM)
}

fn close_ends_session(remote: bool) -> bool {
    !remote
}

fn close_asks_again(running: bool, remote: bool) -> bool {
    running && !remote
}

fn ends_on_host(remote: bool, view: bool) -> bool {
    remote && !view
}

fn lays_out_after_close(shutting_down: bool) -> bool {
    !shutting_down
}

fn detached_hint(host: &str) -> String {
    format!("detached · still runs on {host}")
}

fn close_hint(via: CloseVia, key: Option<&str>) -> String {
    match (via, key) {
        (CloseVia::Key, Some(k)) => format!("{k} again closes this tab"),
        (CloseVia::Key, None) => "Close tab again closes this tab".to_string(),
        (CloseVia::Palette, Some(k)) => format!("Close tab again, or {k}, closes this tab"),
        (CloseVia::Palette, None) => "Close tab again closes this tab".to_string(),
    }
}

#[derive(Debug)]
pub enum UserEvent {
    Session(String, SessionEvent),
    Update(crate::updater::Event),
    Sidebar(SidebarEvent),
    NotCopied(String),
    Copied { to: app_select::Target, text: haetty_proto::wire::Secret<String>, hint: Option<String> },
    Link(String, u64, crate::bridges::Connected),
    LinkSaid(String, u64, haetty_proto::wire::Secret<String>, bool),
    Answer(Option<String>, Box<haetty_proto::query::Answer>),
    HostSessions(String, Option<Vec<SessionInfo>>),
    TabOpened,
    SessionLog(app_sidebar::LogOf, Option<Vec<haetty_proto::wire::LogEvent>>),
    Git(crate::gitscreen::Event),
    Transfer(crate::transferrun::Event),
    Desktop,
    Keychain(app_keychain::KcDone),
    Sudo(crate::sudo::window::In),
    Strip(crate::gitstrip::Read),
    Panel(app_panel::PanelRead),
    PanelFile(app_panel::PanelFile),
    BashEdits(app_inline::BashRead),
    PanelProg(u64, crate::panelprog::Event),
}

#[derive(Debug)]
pub enum SidebarEvent {
    Record(String, Result<crate::agentview::Record, String>),
    Hosts(Vec<crate::hosts::Host>, Option<crate::tailnet::Tailnet>, Vec<(String, crate::hosts::Resolved)>),
    Ping(String, String),
    Tailnet(Option<crate::tailnet::Tailnet>),
    TsTried(crate::hosts::Host, bool, crate::tsway::Target, crate::tsway::Tried),
    Unintegrated(Vec<(String, bool)>),
    Devices(u64, Vec<(String, crate::hosts::Resolved)>, Vec<crate::hosts::Host>),
}

pub struct App {
    opts: Options,
    proxy: EventLoopProxy<UserEvent>,
    fonts: Option<Fonts>,
    win: Option<Win>,
    pub exit_code: i32,
    pub restart: Option<crate::updater::Restart>,
}

#[derive(Clone, Debug, Default)]
struct TabSpec {
    program: String,
    args: Vec<String>,
    cwd: Option<String>,
    name: Option<String>,
    custom: bool,
    once: Vec<String>,
    plain: bool,
}

impl TabSpec {
    fn integrates(&self, setting: bool) -> bool {
        setting && !self.plain
    }
}

struct Tab {
    uid: crate::panes::TabId,
    session: RemoteSession,
    snap: Option<Snapshot>,
    spec: TabSpec,
    program: String,
    exited: Option<Option<u32>>,
    size: GridSize,
    integrated: bool,
    claude: Option<Arc<ClaudeInfo>>,
    claude_folder: Option<(String, u64, Option<String>)>,
    custom_name: Option<String>,
    width: Option<u16>,
    side: crate::sidebar::TabSide,
    git_name: Option<String>,
    git_read: Option<(String, Instant)>,
    task: Option<(String, String)>,
    observable: bool,
    console_host: bool,
    git_sum: Option<crate::sidebar::GitSummary>,
    git_sum_at: Option<Instant>,
    git_sum_busy: bool,
    tools: Option<Arc<haetty_cc::toolset::Toolset>>,
    tools_at: Option<Instant>,
    tools_busy: bool,
    git_branch: Option<String>,
    log: Vec<haetty_proto::wire::LogEvent>,
    log_at: Option<Instant>,
    ide_seen: Option<u64>,
    fg_claude: Option<crate::fgproc::ClaudeKind>,
    fg_at: Option<Instant>,
    waiting_since: Option<Instant>,
    patches: app_inline::TabPatches,
    remote: Option<app_remote::Remote>,
    opening: Option<u64>,
    program_status: Option<haetty_core::ProgramStatus>,
    desktop: Option<app_desktop::DeskTab>,
    program_mark: Option<haetty_proto::wire::ProgramMark>,
    agent_track: tabsets::AgentTrack,
    activity: Option<haetty_proto::wire::ProgramActivity>,
    pending_paste: Option<app_conn::PendingPaste>,
}

impl Tab {
    fn new(
        session: RemoteSession,
        spec: TabSpec,
        size: GridSize,
        integrated: bool,
        remote: Option<app_remote::Remote>,
    ) -> Tab {
        let program = spec.program.clone();
        let custom_name = spec.name.clone().filter(|_| spec.custom);
        Tab {
            uid: 0,
            session,
            snap: None,
            spec,
            program,
            exited: None,
            size,
            integrated,
            claude: None,
            claude_folder: None,
            custom_name,
            width: None,
            side: Default::default(),
            git_name: None,
            git_read: None,
            task: None,
            observable: false,
            console_host: false,
            git_sum: None,
            git_sum_at: None,
            git_sum_busy: false,
            tools: None,
            tools_at: None,
            tools_busy: false,
            git_branch: None,
            log: vec![],
            log_at: None,
            ide_seen: None,
            fg_claude: None,
            fg_at: None,
            waiting_since: None,
            patches: Default::default(),
            remote,
            opening: None,
            program_status: None,
            desktop: None,
            program_mark: None,
            agent_track: Default::default(),
            activity: None,
            pending_paste: None,
        }
    }

    fn folder(&self) -> Option<String> {
        if self.remote.is_some() {
            return None;
        }
        self.place()
    }

    fn task_in(&self, tasks: &[Task]) -> Option<(String, String)> {
        let folder = self.folder().unwrap_or_default();
        tasks.iter().find(|k| k.owns(&folder, &self.session.id)).map(|k| (k.id.clone(), k.title.clone()))
    }

    fn place(&self) -> Option<String> {
        let read = if self.remote.is_some() { osc7_remote_folder } else { osc7_path };
        let pwd = self.snap.as_ref().map(|s| read(&s.pwd)).filter(|p| !p.is_empty());
        pwd.or_else(|| self.spec.cwd.clone())
    }

    fn learn_claude_folder(&mut self) {
        let Some(c) = self.claude.as_deref() else { return };
        if self.remote.is_some() || c.transcript.is_empty() || haetty_cc::settings::is_claude(&self.spec.program) {
            return;
        }
        let path = std::path::Path::new(&c.transcript);
        let len = std::fs::metadata(path).map_or(0, |m| m.len());
        let settled = |(t, n, f): &(String, u64, Option<String>)| {
            *t == c.transcript && (f.is_some() || *n == len || *n > CLAUDE_FOLDER_TRIES)
        };
        if self.claude_folder.as_ref().is_some_and(settled) {
            return;
        }
        let found = haetty_cc::resume::transcript_folder(path);
        self.claude_folder = Some((c.transcript.clone(), len, found));
    }

    fn saved_folder(&self) -> String {
        let transcript = self.claude.as_ref().map(|c| c.transcript.as_str());
        match &self.claude_folder {
            Some((t, _, Some(folder))) if Some(t.as_str()) == transcript => folder.clone(),
            _ => self.place().unwrap_or_default(),
        }
    }

    fn refresh_git(&mut self) -> bool {
        if !haetty_cc::settings::is_claude(&self.spec.program) {
            return false;
        }
        let Some(dir) = self.folder() else { return false };
        if self.git_read.as_ref().is_some_and(|(d, t)| *d == dir && t.elapsed() < Duration::from_secs(3)) {
            return false;
        }
        let name = gitview::repo_branch(std::path::Path::new(&dir));
        self.git_read = Some((dir, Instant::now()));
        let changed = name != self.git_name;
        self.git_name = name;
        changed
    }

    fn attention(&self) -> Attention {
        self.claude.as_ref().map_or(Attention::None, |c| c.attention)
    }

    fn program_mark(&self) -> Option<haetty_proto::wire::ProgramMark> {
        self.program_mark.filter(|_| self.claude.is_none() && self.exited.is_none())
    }

    fn shell_pid(&self) -> Option<u32> {
        running_only(self.exited, self.session.handle.pid())
    }

    fn fg_claude(&self) -> Option<&crate::fgproc::ClaudeKind> {
        visible_kind(self.fg_claude.as_ref(), self.exited, self.claude.is_some(), self.spec.plain)
    }

    fn outside_integration(&self) -> bool {
        self.fg_claude() == Some(&crate::fgproc::ClaudeKind::Outside)
    }

    fn bare_claude(&self) -> Option<&str> {
        match self.fg_claude() {
            Some(crate::fgproc::ClaudeKind::Bare(w)) => Some(w),
            _ => None,
        }
    }

    fn program_id(&self) -> Option<ProgramId> {
        let claude_in_front = matches!(
            self.fg_claude(),
            Some(crate::fgproc::ClaudeKind::Outside | crate::fgproc::ClaudeKind::Integrated)
        );
        if self.claude.is_some() || haetty_cc::settings::is_claude(&self.spec.program) || claude_in_front {
            return Some(ProgramId::Claude);
        }
        if let Some(m) = self.program_mark() {
            return Some(ProgramId::of_kind(m.program));
        }
        programcolour::of_program(&self.spec.program)
    }

    fn program_colour(&self, background: Rgb) -> Option<Rgb> {
        self.program_id().map(|id| programcolour::colour(id, background))
    }

    fn program_title(&self, title: &str) -> Option<&'static str> {
        let id = self.program_id().filter(|id| *id != ProgramId::Claude)?;
        ui::path_title(title, &self.spec.program).then(|| id.name())
    }

    fn program_label(&self) -> Option<&'static str> {
        self.program_mark().map(|m| m.program.short())
    }

    fn program_header(&self, now: u64) -> Option<(String, Attention)> {
        let m = self.program_mark()?;
        let since = crate::sidebar::clock(now.saturating_sub(m.since_ms));
        Some((format!("{} · {} · {}", m.program.name(), m.state.word(), since), m.state.attention()))
    }

    fn program_fields(&self) -> crate::sidebar::ProgramFields<'_> {
        match self.activity.as_ref().filter(|_| self.program_mark().is_some()) {
            Some(a) => crate::sidebar::ProgramFields {
                model: a.model.as_deref(),
                mode: a.mode.as_deref(),
                commands: &a.commands,
                files: &a.files,
            },
            None => crate::sidebar::ProgramFields::default(),
        }
    }

    fn sidebar_branch(&self) -> Option<String> {
        self.git_name
            .as_deref()
            .and_then(|n| n.split_once(':').map(|x| x.1.to_string()))
            .or_else(|| self.git_branch.clone())
    }

    fn has_git_field(&self) -> bool {
        self.claude.is_none()
            && (self.sidebar_branch().is_some() || self.git_sum.as_ref().is_some_and(|g| !g.files.is_empty()))
    }

    fn is_other_program(&self) -> bool {
        self.remote.is_none() && self.program_id().is_some_and(|id| id != ProgramId::Claude)
    }

    fn shows_tools(&self) -> bool {
        self.program_id().is_none_or(|id| id == ProgramId::Claude)
    }

    fn folds_when_empty(&self) -> bool {
        self.is_other_program() && self.program_fields().is_empty() && !self.has_git_field()
    }

    fn mark(&self) -> Attention {
        if let Some(m) = self.program_mark() {
            return m.state.attention();
        }
        if self.claude.is_some() || self.remote.is_some() || self.host_label().is_none() || self.exited.is_some() {
            return self.attention();
        }
        status_mark(self.program_status)
    }

    fn asking(&self) -> bool {
        self.claude.as_ref().is_some_and(|c| c.asking)
    }

    fn worker_state(&self) -> WorkerState {
        let c = self.claude.as_deref();
        let alive = self.exited.is_none();
        WorkerState::of(alive, c.is_some_and(|c| c.busy), c.and_then(|c| c.report.as_ref()))
            .with_background(alive, c.map_or(0, |c| c.background))
    }

    fn name(&self) -> String {
        if let Some(d) = &self.desktop {
            return d.view.title();
        }
        self.name_from(Some(self.snap.as_ref().map_or("", |s| s.title.as_str())))
    }

    fn view_only(&self) -> bool {
        self.remote.as_ref().is_some_and(|r| r.view)
    }

    fn bar_host(&self) -> Option<String> {
        if self.desktop.is_some() {
            return None;
        }
        let h = self.host_label()?;
        let ts = self.remote.as_ref().is_some_and(|r| r.ts);
        Some(crate::tsway::host_mark(&h, ts, self.view_only()))
    }

    fn host_label(&self) -> Option<String> {
        if let Some(r) = &self.remote {
            return Some(crate::hosts::short(&r.host).to_string());
        }
        crate::hosts::host_of(&self.spec.program, &self.spec.args).map(|h| crate::hosts::short(&h).to_string())
    }

    fn dropped(&self) -> bool {
        app_hosts::LocalSsh::dropped(self).is_some()
    }

    fn saved_name(&self) -> String {
        self.name_from(None)
    }

    fn name_from(&self, title: Option<&str>) -> String {
        if let Some((_, title)) = &self.task {
            let name = format!("{} {}", self.worker_state().glyph(), self.custom_name.as_deref().unwrap_or(title));
            return match self.exited {
                Some(code) => format!("{name} [exited{}]", code.map(|c| format!(" {c}")).unwrap_or_default()),
                None => name,
            };
        }
        let session_name: String = self
            .claude
            .as_ref()
            .map(|c| c.name.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string())
            .unwrap_or_default();
        let name = match (&self.spec.name, title) {
            _ if self.custom_name.is_some() => self.custom_name.clone().unwrap_or_default(),
            _ if !session_name.is_empty() => session_name,
            _ if self.git_name.is_some() => self.git_name.clone().unwrap_or_default(),
            (Some(n), Some(t)) if t.trim().is_empty() => n.clone(),
            (_, t) => t
                .and_then(|t| self.program_title(t))
                .map_or_else(|| ui::tab_name(t.unwrap_or_default(), &self.program), str::to_string),
        };
        match self.exited {
            Some(code) => format!("{name} [exited{}]", code.map(|c| format!(" {c}")).unwrap_or_default()),
            None => name,
        }
    }
}

struct PendingStart {
    window: tabsets::Start,
    explicit: bool,
    first_hint: Option<String>,
}

const SCALE_WAIT: Duration = Duration::from_millis(300);

struct Win {
    #[cfg(windows)]
    tray: Option<crate::balloon::Tray>,
    #[cfg(windows)]
    _pinned: Option<crate::taskbar::Pinned>,
    window: Rc<Window>,
    renderer: Box<dyn Renderer>,
    layout: Layout,
    size: PhysicalSize<u32>,
    grid: GridSize,
    client: Client,
    links: Vec<crate::bridges::Link>,
    ts_last: Vec<String>,
    ts_trying: Option<String>,
    remote_seq: u64,
    proxy: EventLoopProxy<UserEvent>,
    tabs: Vec<Tab>,
    active: usize,
    panes: crate::panes::Panes,
    pane_state: app_panes::PaneState,
    tab_widths: app_tabs::TabWidths,
    composed: Option<Snapshot>,
    spare: Vec<haetty_core::Cell>,
    dirty: Vec<bool>,
    full: bool,
    asked_redraw: bool,
    occluded: bool,
    key_at: Option<(Instant, u64)>,
    split: crate::keysplit::Split,
    focused: bool,
    preedit: Option<Preedit>,
    ime_off: bool,
    mods: ModifiersState,
    mouse: PhysicalPosition<f64>,
    held: Vec<MouseButton>,
    wheel: Wheel,
    ime_at: Option<(u16, u16)>,
    clipboard: Clipboard,
    chrome: Chrome,
    keys: Keymap,
    palette: Option<Palette>,
    closed: Vec<SavedTab>,
    tasks: Vec<Task>,
    detached_workers: Vec<SessionInfo>,
    update_remains: Option<String>,
    update_daemon: Option<String>,
    daemon_older: Option<String>,
    at_once_started: std::collections::HashSet<String>,
    open_asks: std::collections::HashMap<String, (u64, String)>,
    workers_at: Option<Instant>,
    worker_command: Vec<String>,
    hint: Option<(String, Instant)>,
    daemon_lost: bool,
    pending_close: Option<(String, Instant)>,
    swallowed: HashSet<KeyCode>,
    command: (String, Vec<String>),
    explicit_command: bool,
    launch_cwd: Option<std::path::PathBuf>,
    from_terminal: bool,
    theme: Theme,
    integrated: bool,
    buttons: titlebar::ButtonLayout,
    hover: Option<titlebar::Button>,
    pressed_button: Option<titlebar::Button>,
    clicks: crate::mouse_route::Clicks,
    edge: Option<winit::window::ResizeDirection>,
    cursor: winit::window::CursorIcon,
    link_hover: Option<Arc<str>>,
    link_press: bool,
    link_note: Option<String>,
    look: Look,
    settings: Vec<(String, String)>,
    config_mtime: Option<SystemTime>,
    ignored: Vec<crate::config::Ignored>,
    scrollback_limit: usize,
    engine: haetty_core::vt::EngineKind,
    claude_integration: bool,
    shell_integration: bool,
    ide_integration: bool,
    program_status: bool,
    programs: bool,
    program_colour: crate::config::ProgramColour,
    restore_claude: bool,
    restore_claude_args: bool,
    notifications: bool,
    observe_new_tabs: bool,
    token_totals: std::collections::HashMap<String, haetty_cc::transcript::Summary>,
    tokens_at: Option<Instant>,
    host_tasks: std::collections::HashMap<String, Vec<tasks::Task>>,
    host_sessions: std::collections::HashMap<String, Vec<SessionInfo>>,
    host_reading: std::collections::HashSet<String>,
    log_reading: std::collections::HashSet<app_sidebar::LogOf>,
    host_seen: std::collections::HashMap<(String, String), &'static str>,
    last: app_last::Last,
    token_status: bool,
    clear_hint: u8,
    saving_mode: bool,
    context_window: u64,
    sidebar_shown: bool,
    strip: crate::gitstrip::StripState,
    panel: app_panel::PanelState,
    fold: crate::sidebar::Fold,
    panel_width: u16,
    sidebar_overlay: bool,
    folded: Vec<crate::sidebar::Section>,
    sidebar_hits: Vec<(usize, crate::sidebar::Hit)>,
    sidebar_sel: Option<usize>,
    sidebar_focus: bool,
    sidebar_press: bool,
    diff_docked: bool,
    diff_focus: bool,
    dock_at: Option<Instant>,
    dock_seen: Option<(u64, usize)>,
    dock_busy: bool,
    dock_scope: Option<GitScope>,
    agent_view: Option<crate::agentview::AgentView>,
    lesson_view: Option<crate::lessonview::LessonView>,
    session_view: Option<crate::sessionview::SessionView>,
    conn_view: Option<crate::connview::ConnView>,
    proc_view: Option<crate::procview::ProcView>,
    git_view: Option<crate::gitscreen::GitScreen>,
    graph_view: Option<crate::workflowgraph::GraphView>,
    procs_last: std::collections::HashMap<String, (usize, u64)>,
    fleet_view: Option<crate::fleetview::FleetView>,
    fleet_local: Vec<SessionInfo>,
    fleet_last: std::collections::HashMap<String, app_fleet::Kept>,
    host_view: Option<crate::hostview::HostView>,
    devices: app_devices::Devices,
    transfers: app_transfer::Transfers,
    tailscale_change: Option<String>,
    tailscale_sudo: bool,
    sessions_index: haetty_cc::convo::Index,
    sessions_reading: bool,
    fg_scan_at: Option<Instant>,
    fg_scan_busy: bool,
    lessons: app_lessons::LessonsState,
    lessons_at: Option<Instant>,
    sidebar_second: Option<Instant>,
    agent_pick: Vec<usize>,
    message_hosts: Vec<String>,
    dispatch_pick: Vec<String>,
    diff: Option<DiffView>,
    diff_pref: Option<diffview::DiffLayoutPref>,
    last_slow_draw: Option<Instant>,
    pending_start: Option<PendingStart>,
    pending_since: Option<Instant>,
    requested_grid: GridSize,
    cfg: crate::config::Config,
    settings_panel: Option<crate::settings::SettingsPanel>,
    kc: app_keychain::KcState,
    sudo: app_sudo::SudoState,
    sudo_rows: u16,
    cfg_file: crate::config_edit::ConfigFile,
    font_list: Option<Vec<String>>,
    finder: crate::shells::Finder,
    gear: &'static str,
    gear_near: bool,
    gear_hover: bool,
    gear_press: bool,
    previewing: bool,
    pending_relayout: Option<Instant>,
    updater: crate::updater::Updater,
    restart_req: Option<Option<String>>,
    quit: Option<i32>,
    shutting_down: bool,
    sel: Option<app_select::Sel>,
    sel_scroll: Option<Instant>,
    inline: Option<app_inline::Inline>,
    last_click: Option<(Instant, (u16, u16), u8)>,
    sel_middle: bool,
    windows: app_windows::WinState,
}

impl App {
    pub fn new(opts: Options, proxy: EventLoopProxy<UserEvent>, fonts: Fonts) -> Self {
        App { opts, proxy, fonts: Some(fonts), win: None, exit_code: 0, restart: None }
    }

    fn font_px(&self, scale: f64) -> f32 {
        (self.opts.config.font_size * 96.0 / 72.0 * scale) as f32
    }

    fn padding(&self, scale: f64) -> PaddingStyle {
        padding_style(&self.opts.config, scale)
    }

    fn create(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        #[cfg(windows)]
        let ws = crate::config::WindowSystem::Windows;
        #[cfg(target_os = "macos")]
        let ws = crate::config::WindowSystem::MacOs;
        #[cfg(all(unix, not(target_os = "macos")))]
        let ws = if winit::platform::wayland::ActiveEventLoopExtWayland::is_wayland(el) {
            crate::config::WindowSystem::Wayland
        } else {
            crate::config::WindowSystem::X11
        };
        let wanted = std::env::var(crate::coord::WINDOW_ENV).ok().filter(|v| !v.is_empty());
        std::env::remove_var(crate::coord::WINDOW_ENV);
        let owner = std::env::var(crate::coord::OWNER_ENV).ok().and_then(|v| v.trim().parse().ok());
        std::env::remove_var(crate::coord::OWNER_ENV);
        let ask = tabsets::Ask {
            wanted: wanted.as_deref(),
            owner,
            one_session: std::env::var_os(crate::msgcli::ATTACH_ENV).is_some_and(|v| !v.is_empty()),
            restore: self.opts.config.restore_tabs,
        };
        let decision = tabsets::start(&tabsets::dir(), &ask, std::process::id(), &tabsets::alive);
        let me = app_windows::me_of(&decision).row.clone();
        log::info!("window {:?}: {}", me.id, app_windows::role_name(&decision));
        let mons = app_windows::monitors(el);
        let place = crate::winplace::place(&me, &mons, ws != crate::config::WindowSystem::Wayland);
        let scale0 = place.scale.unwrap_or_else(|| el.primary_monitor().map_or(1.0, |m| m.scale_factor()));
        let fonts = self.fonts.take().ok_or("fonts already used")?;
        let mut painter = Painter::new(fonts, self.font_px(scale0));
        let theme = self.opts.theme.clone();
        let look = Look { min_contrast: self.opts.config.minimum_contrast, ..Look::of(&theme) };
        painter.set_look(look);
        let pad0 = self.padding(scale0);
        let deco = self.opts.config.decorations.effective(ws);
        let integrated = deco == Decorations::Integrated;
        log::info!("decorations: {:?} on {ws:?} -> {deco:?}", self.opts.config.decorations);
        #[cfg(all(unix, not(target_os = "macos")))]
        let buttons = if integrated {
            let (b, from) = titlebar::read_system(Duration::from_millis(150));
            log::info!("title buttons from {from}: {b:?}");
            b
        } else {
            titlebar::ButtonLayout::none()
        };
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        let buttons = titlebar::ButtonLayout::none();
        let first = app_windows::first_place(
            &place,
            &mons,
            Layout { cell: painter.cell_metrics(), padding: pad0.min, balance: pad0.balance },
            self.opts.size_given.then_some((self.opts.cols, self.opts.rows)),
            (self.opts.cols, self.opts.rows),
            integrated,
        );
        let requested_grid = first.grid;
        let (w, h) = first.px;
        log::info!(
            "window: {w}x{h} px asked for a {}x{} grid at scale {scale0}; at {:?}, maximized {}",
            requested_grid.cols,
            requested_grid.rows,
            first.at,
            place.maximized
        );
        let attrs = Window::default_attributes()
            .with_title(haetty_proto::product::display_name())
            .with_inner_size(PhysicalSize::new(w, h))
            .with_maximized(place.maximized);
        let attrs = match first.at {
            Some((x, y)) => attrs.with_position(PhysicalPosition::new(x, y)),
            None => attrs,
        };
        #[cfg(not(windows))]
        let attrs = attrs.with_window_icon(crate::icon::window_icon());
        #[cfg(windows)]
        let attrs = {
            let (small, big) = crate::icon::window_icons();
            winit::platform::windows::WindowAttributesExtWindows::with_taskbar_icon(attrs.with_window_icon(small), big)
        };
        #[cfg(all(unix, not(target_os = "macos")))]
        let attrs = {
            let id = haetty_proto::product::app_id();
            let a = winit::platform::wayland::WindowAttributesExtWayland::with_name(attrs, &id, "");
            winit::platform::x11::WindowAttributesExtX11::with_name(a, &id, &id)
        };
        let attrs =
            chrome::attributes(attrs, theme.background, theme.foreground).with_decorations(deco == Decorations::Native);
        let chrome = Chrome::new(theme.background, theme.foreground);
        let window = Rc::new(el.create_window(attrs).map_err(|e| format!("window: {e}"))?);
        #[cfg(windows)]
        let pinned = crate::taskbar::Pinned::of(&window, &crate::updater::form());
        window.set_ime_allowed(true);
        window.set_ime_purpose(ImePurpose::Terminal);
        let scale = window.scale_factor();
        painter.set_px(self.font_px(scale));
        let mut renderer: Box<dyn Renderer> =
            Box::new(SoftRenderer::new(window.clone(), painter).map_err(|e| format!("renderer: {e}"))?);
        let gear = if renderer.text_glyph('\u{2699}') { ui::GEAR } else { ui::GEAR_FALLBACK };
        log::info!("settings button: {}", if gear == ui::GEAR { "⚙" } else { "≡ (no single-colour ⚙ in the fonts)" });
        let pad = self.padding(scale);
        renderer.set_padding(pad);
        let layout = Layout { cell: renderer.cell_metrics(), padding: pad.min, balance: pad.balance };
        let size = window.inner_size();
        let grid =
            if size.width > 0 && size.height > 0 { layout.grid(size.width, size.height) } else { layout.grid(w, h) };
        renderer.resize(size.width, size.height);

        let ep = Endpoint::default_for_user().map_err(|e| format!("daemon socket: {e}"))?;
        let listens = self.opts.config.tailnet.mode != haetty_daemon::tailnet::Mode::Off;
        let client = Client::connect_or_spawn(&ep, Role::Control, "gui")
            .map_err(|e| crate::updater::connect_failure(&e, listens))?;
        let daemon_older = crate::updater::daemon_older(client.daemon_pid);
        if let Some(v) = &daemon_older {
            log::warn!(
                "start: the daemon is still the build of {v}; this version's own daemon starts once that one has exited"
            );
        }
        install_panic_report(client.reporter());
        let cmd = &self.opts.command;
        let command = (
            cmd.program.to_string_lossy().into_owned(),
            cmd.args.iter().map(|a| a.to_string_lossy().into_owned()).collect(),
        );
        let clipboard = Clipboard::new(&window);
        let ui_state = load_ui_state();
        let mut win = Win {
            #[cfg(windows)]
            tray: crate::balloon::Tray::new(&window),
            #[cfg(windows)]
            _pinned: pinned,
            window,
            renderer,
            layout,
            size,
            grid,
            client,
            proxy: self.proxy.clone(),
            tabs: vec![],
            token_totals: std::collections::HashMap::new(),
            tokens_at: None,
            host_tasks: std::collections::HashMap::new(),
            host_sessions: std::collections::HashMap::new(),
            host_reading: std::collections::HashSet::new(),
            log_reading: std::collections::HashSet::new(),
            host_seen: std::collections::HashMap::new(),
            last: app_last::Last::default(),
            token_status: self.opts.config.token_status,
            clear_hint: self.opts.config.clear_hint,
            saving_mode: self.opts.config.saving_mode,
            context_window: self.opts.config.context_window,
            active: 0,
            panes: Default::default(),
            pane_state: Default::default(),
            tab_widths: Default::default(),
            composed: None,
            spare: Vec::new(),
            dirty: vec![],
            full: true,
            asked_redraw: false,
            occluded: false,
            key_at: None,
            split: Default::default(),
            focused: true,
            preedit: None,
            ime_off: false,
            mods: ModifiersState::empty(),
            mouse: PhysicalPosition::new(0.0, 0.0),
            held: vec![],
            wheel: Wheel::default(),
            ime_at: None,
            clipboard,
            chrome,
            keys: self.opts.keymap.clone(),
            palette: None,
            closed: vec![],
            tasks: vec![],
            detached_workers: vec![],
            update_remains: None,
            update_daemon: None,
            daemon_older,
            at_once_started: Default::default(),
            open_asks: Default::default(),
            workers_at: None,
            worker_command: self.opts.config.worker_words(),
            hint: None,
            link_hover: None,
            link_press: false,
            link_note: None,
            daemon_lost: false,
            links: vec![],
            ts_last: vec![],
            ts_trying: None,
            remote_seq: 0,
            pending_close: None,
            swallowed: HashSet::new(),
            command,
            explicit_command: self.opts.explicit_program,
            launch_cwd: std::env::current_dir().ok(),
            from_terminal: self.opts.from_terminal,
            theme,
            integrated,
            buttons,
            hover: None,
            pressed_button: None,
            clicks: Default::default(),
            edge: None,
            cursor: winit::window::CursorIcon::Default,
            look,
            settings: self.opts.settings.clone(),
            config_mtime: crate::config::file_mtime(),
            ignored: crate::config::reread(&self.opts.settings).1,
            scrollback_limit: self.opts.config.scrollback_limit,
            engine: self.opts.config.engine,
            claude_integration: self.opts.config.claude_integration,
            shell_integration: self.opts.config.shell_integration,
            ide_integration: self.opts.config.ide_integration,
            program_status: self.opts.config.program_status,
            programs: self.opts.config.programs,
            program_colour: self.opts.config.program_colour,
            restore_claude: self.opts.config.restore_claude,
            restore_claude_args: self.opts.config.restore_claude_args,
            notifications: self.opts.config.notifications,
            observe_new_tabs: self.opts.config.observe_new_tabs,
            sidebar_shown: self.opts.config.sidebar_auto && ui_state.shown,
            strip: crate::gitstrip::StripState::new(ui_state.strip_shown, ui_state.strip),
            panel: app_panel::PanelState::new(&ui_state.panel),
            fold: Default::default(),
            panel_width: ui_state.width.unwrap_or(self.opts.config.sidebar_width).clamp(24, 80),
            sidebar_overlay: false,
            folded: ui_state.folded,
            sidebar_hits: vec![],
            sidebar_sel: None,
            sidebar_focus: false,
            sidebar_press: false,
            diff_docked: false,
            diff_focus: false,
            dock_at: None,
            dock_seen: None,
            dock_busy: false,
            dock_scope: None,
            agent_view: None,
            lesson_view: None,
            session_view: None,
            conn_view: None,
            proc_view: None,
            git_view: None,
            graph_view: None,
            procs_last: std::collections::HashMap::new(),
            fleet_view: None,
            fleet_local: Vec::new(),
            fleet_last: std::collections::HashMap::new(),
            host_view: None,
            devices: app_devices::Devices::load(),
            transfers: app_transfer::Transfers::default(),
            tailscale_change: None,
            tailscale_sudo: false,
            sessions_index: haetty_cc::convo::Index::default(),
            sessions_reading: false,
            fg_scan_at: None,
            fg_scan_busy: false,
            lessons: Default::default(),
            lessons_at: None,
            sidebar_second: None,
            agent_pick: vec![],
            message_hosts: vec![],
            dispatch_pick: vec![],
            diff: None,
            diff_pref: None,
            last_slow_draw: None,
            cfg: self.opts.config.clone(),
            settings_panel: None,
            kc: Default::default(),
            sudo: Default::default(),
            sudo_rows: 0,
            cfg_file: crate::config_edit::ConfigFile::new(crate::config::file_path()),
            font_list: None,
            finder: crate::shells::Finder::start(),
            gear,
            gear_near: false,
            gear_hover: false,
            gear_press: false,
            previewing: false,
            pending_relayout: None,
            updater: {
                let proxy = self.proxy.clone();
                crate::updater::Updater::start(
                    move |ev| {
                        let _ = proxy.send_event(UserEvent::Update(ev));
                    },
                    self.opts.watch_start,
                )
            },
            restart_req: None,
            quit: None,
            shutting_down: false,
            sel: None,
            sel_scroll: None,
            inline: None,
            last_click: None,
            sel_middle: false,
            windows: app_windows::WinState {
                fit: first.at.and(place.monitor).and_then(|i| mons.get(i)).filter(|_| !place.maximized).map(|m| {
                    (m.clone(), !self.opts.size_given && matches!(place.size, Some(crate::winplace::Size::Px(..))))
                }),
                ..app_windows::WinState::of(&me)
            },
            pending_start: None,
            pending_since: None,
            requested_grid,
        };
        win.use_key_set();
        app_query::answers_to(&win.client, &self.proxy, None);
        win.tasks = win.local_tasks();
        let start = PendingStart {
            window: decision,
            explicit: self.opts.explicit_program,
            first_hint: self.opts.first_hint.take(),
        };
        if ws.opens_tabs_after_first_frame() {
            win.pending_start = Some(start);
            win.blank_frame();
            win.redraw();
        } else {
            win.start_tabs(start)?;
        }
        self.win = Some(win);
        Ok(())
    }
}

impl Win {
    fn start_tabs(&mut self, mut p: PendingStart) -> Result<(), String> {
        let attach = std::env::var(crate::msgcli::ATTACH_ENV).ok().filter(|s| !s.is_empty());
        std::env::remove_var(crate::msgcli::ATTACH_ENV);
        let asked = app_windows::asked_twice(|| {
            self.client.list_sessions().inspect_err(|e| log::warn!("the daemon gave no list of its sessions: {e}"))
        });
        let live = match asked {
            Ok(live) => live,
            Err(e) => {
                self.mark_ended();
                self.daemon_lost = true;
                return Err(format!("no list of the daemon's sessions, the tab set stays as it was: {e}"));
            }
        };
        let attach = attach.and_then(|sid| {
            let s = live.iter().find(|s| s.id == sid && s.state == SessionState::Running).cloned();
            if s.is_none() {
                log::warn!("{}: session {sid} is not running here", crate::msgcli::ATTACH_ENV);
            }
            s
        });
        let plan = self.start_plan(&p.window, &live);
        if plan.closes_exited {
            for s in live.iter().filter(|s| s.attached == 0 && matches!(s.state, SessionState::Exited { .. })) {
                let _ = self.client.close(&s.id);
            }
        }
        let detached = plan.detached;
        let mut missing = tabsets::not_live(&plan.tabs, &plan.live);
        missing.extend(plan.extra);
        self.plan_start(&plan.tabs, plan.layout.as_deref(), &plan.live, &detached);
        let attach = attach.filter(|s| !detached.iter().any(|d| d.id == s.id));
        if p.explicit || (detached.is_empty() && missing.is_empty() && attach.is_none()) {
            if let Err(e) = self.open_tab(None) {
                let sent = self.session_env(&self.command.0);
                crate::updater::named_program_failed(p.explicit, &e, &self.command.0, &sent);
                return Err(e);
            }
        }
        let mut back = 0;
        let paired = tabsets::matched(&plan.tabs, &plan.live);
        let mut end = app_windows::StartEnd { drops: plan.drops, ..Default::default() };
        for s in &detached {
            match self.reattach(s) {
                Ok(()) => back += 1,
                Err(e) => {
                    log::warn!("reattach {}: {e}", s.id);
                    end.refuse(&s.id, &plan.tabs, &paired);
                }
            }
        }
        if let Some(s) = &attach {
            if let Err(e) = self.reattach(s) {
                log::warn!("reattach {}: {e}", s.id);
                end.doubt = true;
            }
        }
        self.restore_attached_widths(&plan.tabs, &plan.live);
        let (reopened, unopened) = self.reopen(&missing);
        end.unopened = unopened;
        if self.tabs.is_empty() {
            self.open_tab(None)?;
        }
        if back + reopened > 0 && !self.planned_now() {
            self.select(0);
        }
        if plan.hints && back + reopened > 0 {
            let mut parts = vec![];
            if back > 0 {
                parts.push(format!("reattached {back} running session(s)"));
            }
            if reopened > 0 {
                parts.push(format!("reopened {reopened} tab(s) of the previous run"));
            }
            self.show_hint(parts.join(", "));
        }
        self.finish_plan();
        for n in plan.notes {
            self.show_hint(n);
        }
        if let Some(h) = crate::config::start_hint(&self.ignored, p.first_hint.take()) {
            self.show_hint(h);
        }
        self.end_start(end);
        self.geometry_changed();
        Ok(())
    }

    fn blank_frame(&mut self) {
        let (cols, rows) = (self.grid.cols.max(1), self.grid.rows.max(1));
        let blank = haetty_core::Cell {
            text: String::new(),
            fg: None,
            bg: None,
            flags: haetty_core::CellFlags(0),
            width: haetty_core::Width::Narrow,
            ..Default::default()
        };
        self.composed = Some(Snapshot {
            cols,
            rows,
            cells: vec![blank; cols as usize * rows as usize],
            default_fg: self.theme.foreground,
            default_bg: self.theme.background,
            ..Default::default()
        });
        self.dirty = vec![true; rows as usize];
        self.full = true;
    }

    fn pending_resized(&mut self, size: PhysicalSize<u32>) {
        self.renderer.resize(size.width, size.height);
        self.size = size;
        if size.width > 0 && size.height > 0 {
            self.grid = self.layout.grid(size.width, size.height);
        }
        self.blank_frame();
        self.redraw();
    }

    fn start_pending(&mut self) {
        let Some(p) = self.pending_start.take() else { return };
        log::info!(
            "scale {} known: opening tabs at a {}x{} grid",
            self.window.scale_factor(),
            self.grid.cols,
            self.grid.rows
        );
        self.composed = None;
        if let Err(e) = self.start_tabs(p) {
            log::error!("first tab: {e}");
            self.quit = Some(1);
            return;
        }
        self.redraw();
    }

    fn top(&self) -> u16 {
        if self.panes.is_split() {
            return u16::from(self.integrated);
        }
        u16::from(self.integrated || self.tabs.len() >= 2)
    }

    fn panel_cols(&self) -> u16 {
        self.panel_cols_if(self.side_shown())
    }

    fn panel_cols_if(&self, shown: bool) -> u16 {
        let min = self.cfg.sidebar_min_cols;
        self.split_docks(crate::sidebar::docked_cols(self.grid.cols, min, self.panel_width, shown))
    }

    fn side_shown(&self) -> bool {
        self.tabs.get(self.active).map_or(self.sidebar_shown, |t| t.side.shown(self.sidebar_shown, self.fold.folded()))
    }

    fn panel_cols_for(&self, i: usize) -> u16 {
        if i == self.active || self.panes.is_split() {
            return self.panel_cols();
        }
        self.panel_cols_if(self.tabs[i].side.hidden_shown(self.sidebar_shown, self.cfg.sidebar_fold_empty))
    }

    fn side_off(&self, t: &Tab) -> bool {
        !self.cfg.sidebar_on[crate::sidebar::tab_kind(t.program_id())]
    }

    fn settle_fold(&mut self) -> bool {
        let Some(t) = self.tabs.get(self.active) else { return false };
        let (uid, empty, off) = (t.uid, t.folds_when_empty(), self.side_off(t));
        let on = self.cfg.sidebar_fold_empty;
        self.tabs[self.active].side.arrive(&mut self.fold, on, uid, off, empty)
    }

    pub(super) fn side_kinds_changed(&mut self) {
        for i in 0..self.tabs.len() {
            self.tabs[i].side.off = self.side_off(&self.tabs[i]);
        }
        self.relayout();
    }

    fn side_press(&mut self) {
        let side = self.tab().side;
        match side.press(self.cfg.sidebar_key_tab, self.sidebar_shown, self.fold.folded()) {
            crate::sidebar::Press::Tab(p) => {
                let i = self.active;
                self.tabs[i].side.person = p;
            }
            crate::sidebar::Press::Window(shown) => {
                self.sidebar_shown = shown;
                for t in &mut self.tabs {
                    t.side.person = None;
                }
                self.save_ui();
            }
        }
        self.sidebar_overlay = false;
        self.save_last();
        self.relayout();
    }

    fn sidebar_wide(&self) -> bool {
        self.panel_cols_if(true) > 0
    }

    fn sidebar_narrow(&self) -> bool {
        crate::sidebar::narrow(self.grid.cols, self.cfg.sidebar_min_cols, self.panel_width, self.side_shown())
            || self.split_undocked()
    }

    pub(super) fn dock_tick(&mut self, now: Instant) -> Option<Instant> {
        if !self.dock_open() {
            self.dock_at = None;
            self.dock_busy = false;
            return None;
        }
        let seen = self.tab().claude.as_deref().map(|c| (c.patch_gen, c.files.len()));
        let changed = seen != self.dock_seen;
        let due = changed || self.dock_at.is_none_or(|t| now.duration_since(t) >= DOCK_EVERY);
        if due && !self.dock_busy {
            self.dock_at = Some(now);
            self.dock_seen = seen;
            self.dock_refresh(changed);
        }
        self.dock_at.map(|t| t + DOCK_EVERY)
    }

    fn dock_refresh(&mut self, changed: bool) {
        let Some(d) = self.diff.as_ref() else { return };
        let mode = d.mode;
        let shown = d.files().get(d.current_file()).map(|f| f.path.clone());
        let root = Some(d.root().to_string()).filter(|r| !r.is_empty());
        let scope = match mode {
            DiffMode::Edit | DiffMode::Turn => {
                if changed {
                    let old = self.diff.take();
                    self.open_diff(mode, old.as_ref(), None);
                    if let (Some(o), Some(n)) = (old, self.diff.as_ref()) {
                        if !o.same_content(n) {
                            self.full = true;
                        }
                    }
                    self.recompose();
                }
                return;
            }
            DiffMode::Head => match shown {
                Some(file) => GitScope::Head { file },
                None => return,
            },
            DiffMode::Tree => GitScope::Tree { dir: root.or_else(|| self.tab().place()) },
            DiffMode::Base => match (self.task_base(), self.tab().place()) {
                (Some(base), Some(dir)) => GitScope::Base { dir: Some(dir), base },
                _ => return,
            },
        };
        let session = self.tab().session.id.clone();
        self.dock_busy = self.ask_tab(self.active, Query::GetGitDiff { session, scope: scope.clone() });
        self.dock_scope = Some(scope);
    }

    pub(super) fn dock_answer(&mut self, i: usize, scope: GitScope, result: Result<GitAnswer, String>) {
        self.dock_busy = false;
        if i != self.active || !self.dock_open() || self.dock_scope.as_ref() != Some(&scope) {
            return;
        }
        let Ok(GitAnswer::Files(c)) = result else { return };
        let Some(old) = self.diff.take() else { return };
        let mode = old.mode;
        let shown = old.files().get(old.current_file()).map(|f| f.path.clone());
        self.finish_view(diffview::DiffView::git(mode, Ok(*c)), mode, Some(&old), shown.as_deref());
        if self.diff.as_ref().is_some_and(|n| n.same_content(&old)) {
            self.diff = Some(old);
            return;
        }
        if let Some(n) = self.diff.as_mut() {
            n.set_current(old.current_file().min(n.file_count().saturating_sub(1)));
        }
        self.full = true;
        self.recompose();
    }

    fn task_base(&self) -> Option<String> {
        let (id, _) = self.tab().task.as_ref()?;
        let list = match self.host_of(self.active) {
            Some(h) => self.host_tasks.get(&h)?,
            None => &self.tasks,
        };
        list.iter().find(|t| &t.id == id).map(|t| t.base.clone()).filter(|b| !b.is_empty())
    }

    pub(super) fn dock_cols(&self) -> u16 {
        if self.diff.is_none() || !self.diff_docked {
            return 0;
        }
        if self.panes.is_split() {
            return self.pane_dock();
        }
        dock_width(self.grid.cols, self.panel_cols(), self.cfg.diff_split_cols as u16).unwrap_or(0)
    }

    pub(super) fn dock_open(&self) -> bool {
        self.dock_cols() > 0
    }

    pub(super) fn side_cols(&self) -> u16 {
        self.panel_cols() + self.dock_cols()
    }

    pub(super) fn drop_diff(&mut self) {
        let docked = self.dock_open();
        self.diff = None;
        self.diff_docked = false;
        self.diff_focus = false;
        if docked {
            self.relayout();
        }
    }

    fn diff_keys(&mut self) -> bool {
        if self.diff.is_none() {
            return false;
        }
        if !self.dock_open() {
            return true;
        }
        let tab = self.tab();
        if !dock_keys(self.diff_focus, tab.asking(), tab.attention()) {
            self.diff_focus = false;
        }
        self.diff_focus
    }

    fn focus_diff(&mut self) {
        let tab = self.tab();
        if !self.dock_open() {
            self.show_hint("no docked diff (diff-dock = auto and a wide window)".into());
        } else if self.diff_focus || dock_keys(true, tab.asking(), tab.attention()) {
            self.diff_focus = !self.diff_focus;
        }
        self.full = true;
        self.recompose();
    }

    fn dock_hit(&self) -> bool {
        if self.panes.is_split() {
            return self.pane_dock_hit();
        }
        if !self.dock_open() {
            return false;
        }
        let (col, row) = self.layout.cell_at(self.origin(), self.mouse.x, self.mouse.y, self.grid);
        let x1 = self.grid.cols.saturating_sub(self.panel_cols());
        row >= self.top() && col >= x1.saturating_sub(self.dock_cols()) && col < x1
    }

    fn overlay_cols(&self) -> u16 {
        if self.panel_cols() == 0 && self.sidebar_overlay {
            self.panel_width.min(self.grid.cols.saturating_sub(10))
        } else {
            0
        }
    }

    fn status_rows(&self) -> u16 {
        u16::from(
            !self.panes.is_split()
                && self.tabs.get(self.active).is_some_and(|t| t.integrated || self.gear_row())
                && self.panel_cols() == 0,
        )
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.active]
    }

    fn handle(&self) -> &RemoteHandle {
        &self.tab().session.handle
    }

    fn view_blocks(&mut self, say: bool) -> bool {
        if self.tab().is_desktop() {
            if say {
                self.desk_key();
            }
            return true;
        }
        if !self.tab().view_only() {
            return false;
        }
        if say {
            let host = self.tab().remote.as_ref().map(|r| r.host.clone()).unwrap_or_default();
            let text = crate::tsway::view_hint(&host, &self.last.found.me);
            self.show_hint(text);
        }
        true
    }

    fn open_tab(&mut self, cwd: Option<String>) -> Result<(), String> {
        let platform = crate::newtab::Shell { program: self.command.0.clone(), args: self.command.1.clone() };
        let (shell, note) = if self.explicit_command {
            (platform, None)
        } else {
            let words = self.cfg.new_tab_words();
            let named = match words.as_slice() {
                [one] if crate::shells::valid_name(one) => self
                    .cfg
                    .profile_listing(&self.finder.found(PROFILE_WAIT))
                    .by_name(one)
                    .map(|p| (p.words(), format!("new-tab-program (profile {})", p.name))),
                _ => None,
            };
            match named {
                Some((words, what)) => {
                    crate::newtab::choose_for(&what, &words, &platform, crate::newtab::program_found)
                }
                None => crate::newtab::choose(&words, &platform, crate::newtab::program_found),
            }
        };
        self.open_shell(shell, note, cwd)
    }

    fn open_shell(
        &mut self,
        shell: crate::newtab::Shell,
        note: Option<String>,
        cwd: Option<String>,
    ) -> Result<(), String> {
        let spec = TabSpec {
            program: shell.program,
            args: shell.args,
            cwd,
            name: None,
            custom: false,
            once: vec![],
            plain: false,
        };
        self.open_spec(spec)?;
        if let Some(n) = note {
            log::warn!("{n}");
            self.show_hint(n);
        }
        Ok(())
    }

    fn profile_list(&self) -> Vec<crate::profiles::Profile> {
        self.cfg.profile_listing(&self.finder.found(Duration::ZERO)).shown
    }

    fn open_profile(&mut self, n: u8) {
        let list = self.cfg.profile_listing(&self.finder.found(PROFILE_WAIT));
        let Some(p) = list.number(n) else {
            let why = if self.finder.ready() {
                format!(
                    "profile {n}: there is none ({} found; Settings, new-tab-program, lists them in order)",
                    list.shown.len()
                )
            } else {
                format!("profile {n}: still looking for shells, try again")
            };
            self.show_hint(why);
            return;
        };
        let platform = crate::newtab::Shell { program: self.command.0.clone(), args: self.command.1.clone() };
        let (shell, note) = crate::newtab::choose_for(
            &format!("profile {}", p.name),
            &p.words(),
            &platform,
            crate::newtab::program_found,
        );
        if let Err(e) = self.open_shell(shell, note, None) {
            log::error!("new tab: {e}");
            self.show_hint(format!("new tab failed: {e}"));
        }
    }

    fn is_integrated(&self, program: &str) -> bool {
        self.claude_integration && haetty_cc::settings::is_claude(program)
    }

    fn reattach(&mut self, s: &SessionInfo) -> Result<(), String> {
        let own = crate::tabnames::load().remove(&s.id);
        self.slot_session(&s.id);
        let spec = TabSpec {
            program: s.program.clone(),
            args: s.args.iter().filter(|a| !tasks::is_prompt_arg(a)).cloned().collect(),
            cwd: Some(osc7_path(&s.cwd)),
            custom: own.is_some(),
            name: own,
            once: vec![],
            plain: false,
        };
        let integrated = self.is_integrated(&s.program);
        let size = self.grid_for_new(integrated);
        log::info!("reattaching session {} ({})", s.id, s.program);
        let added = self.add_tab(s.id.clone(), spec, size, integrated);
        self.clear_slot();
        added?;
        let programs = self.programs;
        if let Some(t) = self.tabs.iter_mut().find(|t| t.session.id == s.id) {
            t.observable = s.observable;
            t.console_host = s.system_console_host();
            if programs {
                t.session.handle.seed_program_mark(s.program_mark);
                t.program_mark = s.program_mark;
            }
        }
        if let Some(t) = self.tabs.iter().find(|t| t.session.id == s.id) {
            t.session.handle.set_colors(TermColors::of(&self.theme));
        }
        Ok(())
    }

    fn reload_config(&mut self, force: bool) -> bool {
        let mtime = crate::config::file_mtime();
        if !force && mtime == self.config_mtime {
            return false;
        }
        self.config_mtime = mtime;
        let (cfg, bad) = crate::config::reread(&self.settings);
        crate::config::log_ignored(&bad);
        let say = !force && crate::config::newly_ignored(&self.ignored, &bad);
        self.ignored = bad;
        let fonts = if cfg.font_family != self.cfg.font_family {
            match crate::font::Fonts::load(cfg.font_family.as_deref()) {
                Ok(f) if cfg.font_family.as_deref().is_none_or(|n| f.has_family(n)) => Some(f),
                _ => {
                    log::warn!("font-family: not on this system; the fonts stay");
                    None
                }
            }
        } else {
            None
        };
        let mut cfg = cfg;
        if fonts.is_none() {
            cfg.font_family = self.cfg.font_family.clone();
        }
        let theme = cfg.theme.clone();
        let changed = self.apply_config(cfg, fonts);
        if changed {
            log::info!("config reloaded: theme {theme}; {} tab(s)", self.tabs.len());
        }
        if let Some(h) = crate::config::ignored_hint(&self.ignored).filter(|_| say) {
            if let Some(p) = self.settings_panel.as_mut() {
                p.note(h.clone());
            }
            self.show_hint(h);
        }
        changed
    }

    fn attach_detached(&mut self) -> usize {
        let live = self.client.list_sessions().unwrap_or_default();
        let mut n = 0;
        for s in live.iter().filter(|s| s.attached == 0 && s.state == SessionState::Running) {
            if self.tabs.iter().all(|t| t.session.id != s.id) && self.reattach(s).is_ok() {
                n += 1;
            }
        }
        n
    }

    fn open_saved(&mut self, set: &[SavedTab]) -> usize {
        self.reopen(set).0
    }

    fn reopen(&mut self, set: &[SavedTab]) -> (usize, Vec<SavedTab>) {
        let Ok(live) = app_windows::asked_twice(|| self.client.list_sessions()) else {
            log::warn!("tab set: the daemon gave no list of its sessions; no saved tab is opened");
            return (0, set.to_vec());
        };
        let mut n = 0;
        let mut unopened = vec![];
        for (j, t) in set.iter().enumerate() {
            self.slot_row(j);
            if !t.host.is_empty() {
                match self.open_saved_remote(t) {
                    app_remote::Reopened::Opened => n += 1,
                    app_remote::Reopened::AlreadyOpen => {}
                    app_remote::Reopened::Failed => unopened.push(t.clone()),
                }
                continue;
            }
            let before = self.tabs.len();
            if !t.cwd.is_empty() && !std::path::Path::new(&t.cwd).is_dir() {
                log::warn!("tab set: folder {:?} is gone; tab {:?} skipped", t.cwd, t.name);
                unopened.push(t.clone());
                continue;
            }
            let mut args = t.args.clone();
            let mut cwd = t.cwd.clone();
            let mut resume_in_shell: Option<String> = None;
            let claude_tab = haetty_cc::settings::is_claude(&t.program);
            if !claude_tab
                && !t.claude_session.is_empty()
                && self.restore_claude
                && haetty_cc::resume::valid_id(&t.claude_session)
                && !live.iter().any(|s| s.state == SessionState::Running && s.claude_session == t.claude_session)
                && !self.tabs.iter().any(|x| {
                    x.exited.is_none() && x.claude.as_ref().is_some_and(|c| c.claude_session == t.claude_session)
                })
            {
                let projects = crate::convos::projects_dir();
                if let Some((folder, line)) =
                    projects.and_then(|p| tabsets::shell_resume(t, &p, self.restore_claude_args))
                {
                    cwd = folder;
                    resume_in_shell = Some(line);
                }
            }
            if claude_tab && !t.claude_session.is_empty() {
                let id = t.claude_session.as_str();
                let resumes = |args: &[String]| {
                    args.windows(2).any(|w| matches!(w[0].as_str(), "--resume" | "-r") && w[1] == id)
                        || args.iter().any(|a| a.strip_prefix("--resume=") == Some(id))
                };
                let running = live
                    .iter()
                    .any(|s| s.state == SessionState::Running && (s.claude_session == id || resumes(&s.args)));
                if running
                    || self.tabs.iter().any(|x| {
                        x.exited.is_none()
                            && (x.claude.as_ref().is_some_and(|c| c.claude_session == id) || resumes(&x.spec.args))
                    })
                {
                    log::info!("tab set: conversation of {:?} is already open; skipped", t.name);
                    continue;
                }
                if haetty_cc::resume::transcript_exists(&t.cwd, &t.claude_session) {
                    args = haetty_cc::resume::resume_args(&args, &t.claude_session);
                } else {
                    log::info!("tab set: no transcript for {:?}; starting a new conversation", t.name);
                }
            }
            let (args, resume_in_shell) =
                tabsets::with_agent(t, self.programs, self.restore_claude, args, resume_in_shell);
            let spec = TabSpec {
                program: t.program.clone(),
                args,
                cwd: (!cwd.is_empty()).then_some(cwd),
                name: (!t.name.is_empty()).then(|| t.name.clone()),
                custom: t.custom && !t.name.is_empty(),
                once: vec![],
                plain: false,
            };
            match self.open_spec(spec) {
                Ok(()) => {
                    n += 1;
                    self.restore_look(before, t);
                    if let Some(line) = resume_in_shell {
                        self.tab().session.handle.write(Origin::Program, format!("{line}\r"));
                    }
                }
                Err(e) => {
                    log::warn!("tab set: {:?}: {e}", t.name);
                    unopened.push(t.clone());
                }
            }
        }
        self.clear_slot();
        (n, unopened)
    }

    fn saved_tabs(&self) -> Vec<SavedTab> {
        self.saved_indices().into_iter().map(|i| self.saved_tab(i)).collect()
    }

    fn saved_tab(&self, i: usize) -> SavedTab {
        let t = &self.tabs[i];
        SavedTab {
            name: t.custom_name.clone().unwrap_or_else(|| {
                let n = t.saved_name();
                if t.exited.is_some() {
                    n.rsplit_once(" [exited").map_or(n.clone(), |(a, _)| a.to_string())
                } else {
                    n
                }
            }),
            cwd: if self.restore_claude { t.saved_folder() } else { t.place().unwrap_or_default() },
            program: t.spec.program.clone(),
            args: tabsets::saved_args(&t.spec.program, &t.spec.args, self.programs),
            claude_session: t.claude.as_ref().map(|c| c.claude_session.clone()).unwrap_or_default(),
            active: self.pane_active(i),
            custom: t.custom_name.is_some(),
            claude_args: t.claude.as_ref().filter(|c| c.via_proxy).map(|c| c.launch_args.0.clone()).unwrap_or_default(),
            host: t.remote.as_ref().map(|r| r.host.clone()).unwrap_or_default(),
            remote_id: t.remote.as_ref().filter(|r| r.known).map(|_| t.session.id.clone()).unwrap_or_default(),
            ts: t
                .remote
                .as_ref()
                .and_then(|r| self.link_of(&r.host))
                .filter(|l| l.by_ts() || !l.was_up)
                .and_then(|l| l.ts.as_ref())
                .map(|t| t.addr.to_string())
                .unwrap_or_default(),
            pane: self.pane_column(i),
            width: t.width,
            side: t.side.person,
            agent: t.agent_track.column(t.program_mark()),
        }
    }

    fn save_last(&self) -> bool {
        if app_windows::saves_now(self.windows.opened, self.shutting_down, self.daemon_lost) {
            return self.save_window();
        }
        if self.windows.unended.is_some() {
            log::warn!("tab set not saved: this window's start has not ended yet");
        }
        false
    }

    fn session_env(&self, program: &str) -> Vec<(String, String)> {
        let inherited: Vec<(String, String)> =
            std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).collect();
        crate::config::child_env(inherited, self.saving_mode && haetty_cc::settings::is_claude(program))
    }

    fn start_cwd(&self) -> Option<String> {
        crate::config::start_folder(
            self.cfg.start_folder.at_home(self.from_terminal),
            self.launch_cwd.clone(),
            std::env::var("SystemRoot").ok().filter(|_| cfg!(windows)).as_deref(),
            crate::config::home_folder().as_deref(),
        )
    }

    fn open_spec(&mut self, spec: TabSpec) -> Result<(), String> {
        let cwd = crate::config::tab_folder(
            spec.cwd.clone(),
            self.tabs.is_empty(),
            self.cfg.new_tab_home,
            self.tabs.get(self.active).and_then(Tab::folder),
            self.start_cwd(),
            crate::config::home_folder(),
        )
        .map(|p| osc7_path(&p));
        let integrated = spec.integrates(self.is_integrated(&spec.program));
        let size = self.grid_for_new(integrated);
        let create = CreateSpec {
            program: spec.program.clone(),
            args: spec.args.iter().chain(&spec.once).cloned().collect(),
            cwd: cwd.clone(),
            env: self.session_env(&spec.program),
            size: size.into(),
            scrollback_limit: self.scrollback_limit as u64,
            default_fg: rgb(self.theme.foreground),
            default_bg: rgb(self.theme.background),
            palette: self.theme.palette.iter().map(|c| rgb(*c)).collect(),
            cursor_color: self.theme.cursor_color.map(rgb),
            claude_integration: spec.integrates(self.claude_integration),
            shell_integration: self.shell_integration,
            ide_integration: spec.integrates(self.ide_integration),
            engine: self.engine.name().into(),
            program_status: self.program_status || self.programs,
        };
        let id = self.client.create(create).map_err(|e| e.to_string())?;
        let spec = TabSpec { cwd, once: vec![], ..spec };
        self.add_tab(id.clone(), spec, size, integrated)?;
        if cfg!(windows) {
            let created = self.client.list_sessions().ok().and_then(|l| l.into_iter().find(|s| s.id == id));
            if let (Some(s), Some(t)) = (created, self.tabs.last_mut()) {
                t.console_host = s.system_console_host();
            }
        }
        if self.observe_new_tabs {
            self.set_observable(self.tabs.len() - 1, true);
        }
        Ok(())
    }

    fn set_observable(&mut self, i: usize, on: bool) {
        let Some(c) = self.client_of(i) else { return };
        let r = c.set_observable(&self.tabs[i].session.id, on);
        let t = &mut self.tabs[i];
        match r {
            Ok(()) => t.observable = on,
            Err(e) => log::warn!("observable {}: {e}", t.session.id),
        }
    }

    fn add_tab(&mut self, id: String, spec: TabSpec, size: GridSize, integrated: bool) -> Result<(), String> {
        let session = forward_events(attach_local(&self.client, &id)?, id.clone(), &self.proxy)?;
        log::info!(
            "tab {} = session {id} in daemon {}, grid {}x{}",
            self.tabs.len() + 1,
            self.client.daemon_pid,
            size.cols,
            size.rows
        );
        self.push_tab(session, spec, size, integrated, None)
    }

    fn push_tab(
        &mut self,
        session: RemoteSession,
        spec: TabSpec,
        size: GridSize,
        integrated: bool,
        remote: Option<app_remote::Remote>,
    ) -> Result<(), String> {
        if let Some(t) = self.tabs.get(self.active) {
            t.session.handle.focus(false);
        }
        let mut tab = Tab::new(session, spec, size, integrated, remote);
        tab.uid = self.new_uid();
        tab.task = tab.task_in(&self.tasks);
        tab.refresh_git();
        self.place_tab(tab.uid);
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
        if self.focused {
            self.handle().focus(true);
        }
        self.relayout();
        self.save_last();
        Ok(())
    }

    fn select(&mut self, i: usize) {
        if i >= self.tabs.len() || (i == self.active && !self.focused_empty()) {
            return;
        }
        self.tab().session.handle.focus(false);
        let left = self.tab().uid;
        self.devices.left(left);
        self.panes.select(self.tabs[i].uid);
        self.active = i;
        self.sel = None;
        if self.focused {
            self.handle().focus(true);
            self.seen();
        }
        self.drop_diff();
        self.ide_sync();
        self.preedit = None;
        self.full = true;
        self.ime_at = None;
        self.update_title();
        if self.panes.is_split() {
            self.relayout();
        } else {
            self.recompose();
        }
        self.strip_follow();
        self.panel_follow(true);
        self.save_last();
    }

    fn close_tab(&mut self, i: usize) {
        if self.tabs[i].is_desktop() {
            self.desk_close(i);
            let t = self.tabs.remove(i);
            self.panes.remove(t.uid);
            drop(t);
            if self.tabs.is_empty() {
                self.quit = Some(0);
                self.save_last();
                return;
            }
            self.after_removal(i);
            return;
        }
        let far = self.tabs[i].remote.as_ref().map(|r| r.host.clone());
        let end = close_ends_session(far.is_some());
        if end && !self.shutting_down && !self.daemon_lost {
            if let Err(e) = tabsets::push_closed(&tabsets::dir(), self.saved_tab(i)) {
                log::warn!("tab set closed: {e}");
            }
        }
        match self.client_of(i) {
            Some(c) => {
                let id = &self.tabs[i].session.id;
                if end {
                    if let Err(e) = c.close(id) {
                        log::warn!("close session {id}: {e}");
                    }
                }
                let _ = c.detach(id);
            }
            None => log::warn!("tab {}: its host is not connected; the remote session keeps running there", i + 1),
        }
        let t = self.tabs.remove(i);
        self.panes.remove(t.uid);
        if self.tabs.is_empty() {
            self.quit = Some(t.exited.flatten().map_or(0, |c| c as i32));
            self.save_last();
            return;
        }
        if !lays_out_after_close(self.shutting_down) {
            return;
        }
        self.after_removal(i);
        if let Some(host) = far {
            self.show_hint(detached_hint(crate::hosts::short(&host)));
        }
    }

    fn end_remote_session(&mut self) {
        if self.tab().is_desktop() {
            self.show_hint("a desktop has no session; Close tab closes it".to_string());
            return;
        }
        let remote = self.tab().remote.is_some();
        if !ends_on_host(remote, self.tab().view_only()) {
            if remote {
                self.view_blocks(true);
            } else {
                self.show_hint("this tab is on this machine; Close tab ends it".to_string());
            }
            return;
        }
        let i = self.active;
        match self.client_of(i) {
            Some(c) => {
                let id = &self.tabs[i].session.id;
                if let Err(e) = c.close(id) {
                    log::warn!("end session {id}: {e}");
                }
                let _ = c.detach(id);
            }
            None => log::warn!("tab {}: its host is not connected; the session keeps running there", i + 1),
        }
        self.pending_close = None;
        self.hint = None;
        let t = self.tabs.remove(i);
        self.panes.remove(t.uid);
        if self.tabs.is_empty() {
            self.quit = Some(t.exited.flatten().map_or(0, |c| c as i32));
            self.save_last();
            return;
        }
        self.after_removal(i);
    }

    fn after_removal(&mut self, i: usize) {
        if self.active >= self.tabs.len() || self.active > i {
            self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
        }
        self.sync_active();
        self.drop_stale_selection();
        if self.focused && !self.focused_empty() {
            self.handle().focus(true);
        }
        self.drop_diff();
        self.ide_sync();
        self.update_title();
        self.relayout();
        self.strip_follow();
        self.panel_follow(true);
        self.save_last();
    }

    fn task_state(&self, t: &Task) -> WorkerState {
        self.tabs
            .iter()
            .filter(|x| x.task.as_ref().is_some_and(|(id, _)| *id == t.id))
            .map(Tab::worker_state)
            .next()
            .unwrap_or_else(|| crate::coord::task_state(self.detached_worker(t)))
    }

    fn detached_worker(&self, t: &Task) -> Option<&SessionInfo> {
        if self.worker_tab(&t.id).is_some() {
            return None;
        }
        crate::coord::task_session(t, &self.detached_workers)
    }

    fn worker_tab(&self, task: &str) -> Option<&Tab> {
        self.tabs.iter().find(|x| x.task.as_ref().is_some_and(|(id, _)| id.as_str() == task))
    }

    fn tab_colour(&self, tab: &Tab, background: Rgb) -> Option<Rgb> {
        match self.program_colour {
            crate::config::ProgramColour::Off => None,
            _ => tab.program_colour(background),
        }
    }

    fn bar_background(&self) -> Rgb {
        self.tab().snap.as_ref().map_or(self.theme.background, |s| s.default_bg)
    }

    fn clear_mark(&self, tab: &Tab) -> bool {
        tab.task.is_some()
            && self
                .token_totals
                .get(&tab.key())
                .is_some_and(|s| crate::tokens::over_share(s.context, self.context_window, self.clear_hint))
    }

    fn token_line_of(&self, tab: &Tab) -> Option<String> {
        if !self.token_status {
            return None;
        }
        tab.claude.as_ref().filter(|c| !c.claude_session.is_empty())?;
        self.token_totals.get(&tab.key()).map(crate::tokens::line)
    }

    fn worker_lines(&self) -> Vec<ui::WorkerLine> {
        let active = self.tab().task.as_ref().map(|(id, _)| id.clone());
        let first = |s: &str| s.lines().next().unwrap_or("").to_string();
        self.tasks
            .iter()
            .map(|t| {
                let st = self.task_state(t);
                let detached = self.detached_worker(t);
                let asks = self.worker_tab(&t.id).is_some_and(|w| w.attention() == Attention::Ask)
                    || detached.is_some_and(|s| s.attention == Attention::Ask);
                let (glyph, name) = match (asks, detached) {
                    (true, _) => ("?", "asks"),
                    (false, Some(_)) => (st.glyph(), "detached"),
                    (false, None) => (st.glyph(), st.name()),
                };
                let report = (active.as_deref() == Some(t.id.as_str()))
                    .then(|| self.tab().claude.as_ref().and_then(|c| c.report.clone()))
                    .flatten();
                let child = if t.parent == self.tab().session.id { "↳ " } else { "" };
                let held = detached
                    .filter(|s| s.state == SessionState::Held)
                    .map(|s| (self.held_hint(t, s), tasks::plain(&t.title)));
                let text = if held.is_some() {
                    format!("{child}{glyph} {} ", t.id)
                } else {
                    format!("{child}{glyph} {} {} · {name}", t.id, t.title)
                };
                ui::WorkerLine {
                    text,
                    held,
                    blockers: report.as_ref().map(|r| first(&r.blockers.0)).filter(|s| !s.is_empty()),
                    next: report.as_ref().map(|r| first(&r.next_action.0)).filter(|s| !s.is_empty()),
                    tokens: self.worker_tab(&t.id).and_then(|w| self.token_line_of(w)),
                }
            })
            .collect()
    }

    fn held_hint(&self, t: &Task, s: &SessionInfo) -> String {
        let by: String = tasks::plain(&t.by).chars().take(32).collect();
        let why = if self.at_once_refused(s) { " · at-once ignored" } else { "" };
        format!("held · by {by}{why} · click to start")
    }

    fn at_once_refused(&self, s: &SessionInfo) -> bool {
        self.cfg.mcp_task_at_once && !tasks::at_once_allowed(&s.program, &s.args)
    }

    fn start_task(&mut self, draft: &tasks::Draft, place: &str) {
        let place = place.trim();
        let (repo, base) = match place.rsplit_once(char::is_whitespace) {
            Some((r, b)) if !b.trim().is_empty() && !r.trim().is_empty() => {
                (r.trim().to_string(), b.trim().to_string())
            }
            _ => {
                let b = gitview::repo_branch(std::path::Path::new(place))
                    .and_then(|n| n.split_once(':').map(|x| x.1.to_string()))
                    .unwrap_or_default();
                (place.to_string(), b)
            }
        };
        let t = match tasks::create(&tasks::dir(), draft, &repo, &base) {
            Ok(t) => t,
            Err(e) => {
                self.show_hint(format!("task not made: {e}"));
                return;
            }
        };
        log::info!("orchestrator: task {} made (worktree and branch created)", t.id);
        self.tasks = self.local_tasks();
        let Some((program, args)) = self.worker_command.split_first() else { return };
        let spec = TabSpec {
            program: program.clone(),
            args: tasks::worker_args(args, &t),
            cwd: Some(t.worktree.clone()),
            name: Some(t.title.clone()),
            custom: false,
            once: vec![tasks::prompt(&t)],
            plain: false,
        };
        let note = crate::config::worker_words_note(&self.worker_command);
        match self.open_spec(spec) {
            Ok(()) => {
                if self.cfg.observe_workers && !self.tabs.is_empty() {
                    self.set_observable(self.tabs.len() - 1, true);
                }
                match note {
                    Some(n) => self.show_hint(format!("task {}: {n}", t.id)),
                    None => self.show_hint(format!("task {} started on {}", t.id, t.branch)),
                }
            }
            Err(e) => self.show_hint(format!("task {} made, worker not started: {e}", t.id)),
        }
    }

    fn detach_tab(&mut self) {
        if self.tabs.len() < 2 {
            self.show_hint("the only tab cannot be detached: open another tab first".into());
            return;
        }
        let i = self.active;
        if self.tabs[i].remote.is_some() {
            self.show_hint("a remote tab cannot be detached yet".into());
            return;
        }
        let t = self.tabs.remove(i);
        self.panes.remove(t.uid);
        if let Err(e) = self.client.detach(&t.session.id) {
            log::warn!("detach session {}: {e}", t.session.id);
        }
        log::info!("tab {} detached: session {} keeps running in the daemon", i + 1, t.session.id);
        self.after_removal(i);
        let key = Action::AttachDetached.label();
        self.show_hint(format!("tab detached; \"{key}\" in the palette shows it again"));
    }

    fn diff_file_list(&self) -> Vec<diffview::DiffFile> {
        let tab = self.tab();
        let file = |path: String, added: u64, removed: u64| diffview::DiffFile {
            path,
            added: added as usize,
            removed: removed as usize,
        };
        match tab.claude.as_deref() {
            Some(c) => c.files.iter().map(|f| file(f.path.clone(), f.added, f.removed)).collect(),
            None => tab
                .git_sum
                .as_ref()
                .map(|g| g.files.iter().map(|(p, a, r)| file(self.full_path(p), *a, *r)).collect())
                .unwrap_or_default(),
        }
    }

    fn full_path(&self, path: &str) -> String {
        if absolute_anywhere(path) {
            return path.to_string();
        }
        let folder = self.tab().place().unwrap_or_default();
        std::path::Path::new(&folder).join(path).to_string_lossy().into_owned()
    }

    fn diff_cols(&self) -> usize {
        if self.dock_open() {
            return self.dock_cols() as usize;
        }
        if let Some(b) = self.split_body() {
            return b.cols as usize;
        }
        (self.grid.cols - self.panel_cols().max(self.overlay_cols()) - self.strip_cols()) as usize
    }

    fn diff_rows(&self) -> usize {
        if let Some(b) = self.split_body() {
            return b.rows as usize;
        }
        self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize
    }

    fn diff_pref(&self) -> diffview::DiffLayoutPref {
        self.diff_pref.unwrap_or_else(|| self.cfg.diff_view.into())
    }

    pub(super) fn diff_shown(&self) -> Option<String> {
        let d = self.diff.as_ref()?;
        d.files().get(d.current_file()).map(|f| f.path.clone())
    }

    fn open_file_diff(&mut self, path: &str) {
        let (mode, old) = match self.diff.take() {
            Some(d) if d.mode == DiffMode::Tree => (DiffMode::Tree, Some(d)),
            Some(d) => (d.mode, None),
            None => {
                self.diff_pref = None;
                let last = self.tab().claude.as_deref().and_then(|c| c.last_edit.as_ref()).map(|m| m.path.clone());
                let edited = last.is_some_and(|l| same_file(&l, path));
                (if edited { DiffMode::Edit } else { DiffMode::Head }, None)
            }
        };
        self.open_diff(mode, old.as_ref(), Some(path));
        self.full = true;
    }

    fn after_edit(&mut self, path: &str) {
        let busy = self.palette.is_some() || self.settings_panel.is_some() || self.over_terminal();
        let tab = self.tab();
        if !after_edit_allowed(self.cfg.diff_after_edit, tab.asking(), tab.attention(), busy) {
            return;
        }
        if self.diff.is_some() {
            self.open_file_diff(path);
        } else {
            self.diff_pref = None;
            self.open_diff(DiffMode::Edit, None, None);
        }
        self.full = true;
    }

    fn ide_sync(&mut self) {
        if self.focused_empty() {
            return;
        }
        let p = self.tab().session.handle.ide();
        let shown = self.diff.as_ref().and_then(diffview::DiffView::proposal_id);
        if shown.is_some() && shown != p.as_ref().map(|p| p.id) {
            self.diff = None;
            self.full = true;
            self.recompose();
        }
        let Some(p) = p else { return };
        let busy = self.palette.is_some() || self.settings_panel.is_some() || self.over_terminal() || self.dock_open();
        if busy || self.tab().ide_seen == Some(p.id) {
            return;
        }
        let i = self.active;
        self.tabs[i].ide_seen = Some(p.id);
        let mut v = diffview::DiffView::proposal(p.id, &p.path, &p.old.0, &p.new.0);
        v.set_root(&self.tab().folder().unwrap_or_default());
        v.set_layout(self.diff_pref(), self.cfg.diff_split_cols);
        self.diff_pref = None;
        self.diff = Some(v);
        self.full = true;
        self.ime_at = None;
        self.recompose();
    }

    fn open_diff(&mut self, mode: DiffMode, old: Option<&diffview::DiffView>, file: Option<&str>) {
        let id = self.tab().session.id.clone();
        let edit = if mode == DiffMode::Head && file.is_some() {
            None
        } else {
            match self.client_of(self.active).map(|c| c.get_edit(&id)).unwrap_or(Ok(None)) {
                Ok(e) => e,
                Err(e) => {
                    self.show_hint(format!("diff: {e}"));
                    return;
                }
            }
        };
        let mode = match (mode, file, edit.as_deref()) {
            (DiffMode::Edit, Some(f), Some(e)) if !same_file(&e.meta.path, f) => DiffMode::Head,
            (DiffMode::Edit, Some(_), None) => DiffMode::Head,
            _ => mode,
        };
        let v = match mode {
            DiffMode::Edit => diffview::DiffView::new(edit.as_deref()),
            DiffMode::Head => {
                match file.map(|f| self.full_path(f)).or_else(|| edit.as_deref().map(|e| e.meta.path.clone())) {
                    Some(file) => diffview::DiffView::git(mode, self.git_files(self.active, GitScope::Head { file })),
                    None => diffview::DiffView::note_only(
                        mode,
                        "[vs HEAD] no edit yet".into(),
                        "Claude Code has not edited a file in this tab yet: no file to compare (m: the working tree)."
                            .into(),
                    ),
                }
            }
            DiffMode::Tree => {
                let dir = edit
                    .as_deref()
                    .and_then(|e| parent_anywhere(&e.meta.path).map(str::to_string))
                    .or_else(|| self.tab().place());
                match dir {
                    Some(d) => {
                        diffview::DiffView::git(mode, self.git_files(self.active, GitScope::Tree { dir: Some(d) }))
                    }
                    None => diffview::DiffView::note_only(mode, "[working tree]".into(), "No folder known.".into()),
                }
            }
            DiffMode::Turn => {
                let list = self.client_of(self.active).map(|c| c.patches(&id));
                match list {
                    Some(Ok((_, list))) => {
                        let (turns, busy) = self.tab().claude.as_deref().map_or((0, false), |c| (c.turns, c.busy));
                        let turn = if busy { turns } else { turns.saturating_sub(1) };
                        diffview::DiffView::turn(&list, turn, list.len() >= diffview::KEPT_EDITS)
                    }
                    Some(Err(e)) => diffview::DiffView::note_only(mode, "[this turn]".into(), format!("No diff: {e}.")),
                    None => diffview::DiffView::note_only(
                        mode,
                        "[this turn]".into(),
                        "The tab's machine is not connected.".into(),
                    ),
                }
            }
            DiffMode::Base => match (self.task_base(), self.tab().place()) {
                (Some(base), Some(d)) => {
                    diffview::DiffView::git(mode, self.git_files(self.active, GitScope::Base { dir: Some(d), base }))
                }
                _ => diffview::DiffView::note_only(
                    mode,
                    "[since base]".into(),
                    "This tab is not a task's worker: no base branch is known (m: the last edit).".into(),
                ),
            },
        };
        self.finish_view(v, mode, old, file);
    }

    fn finish_view(
        &mut self,
        mut v: diffview::DiffView,
        mode: DiffMode,
        old: Option<&diffview::DiffView>,
        file: Option<&str>,
    ) {
        let (cols, area) = (self.diff_cols(), self.diff_rows());
        if let Some(t) = v.collect_time() {
            log::info!("diff view {}: {:?} to collect, {} rows", mode.label(), t, v.row_count(cols));
        }
        if matches!(mode, DiffMode::Tree | DiffMode::Base) {
            if let Some(c) = self.tab().claude.as_deref() {
                v.mark_unseen(|p| c.files.iter().any(|f| same_file(&f.path, p)));
            }
        } else if mode != DiffMode::Turn {
            let (files, at) = merged_list(v.files(), self.diff_file_list());
            v.set_files(files, at);
        }
        if v.root().is_empty() {
            v.set_root(&self.tab().folder().unwrap_or_default());
        }
        let layout = v.layout(cols, self.diff_pref(), self.cfg.diff_split_cols);
        if let Some(o) = old {
            v.keep_scroll(o, area, layout);
        }
        if mode == DiffMode::Tree {
            if let Some(i) = file.and_then(|f| v.files().iter().position(|x| same_file(&x.path, f))) {
                v.show_file(i, layout, area);
            }
        }
        self.diff = Some(v);
    }

    fn closed_items(list: &[SavedTab]) -> Vec<(String, String)> {
        let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok();
        list.iter()
            .map(|t| {
                let cwd = match &home {
                    Some(h) if !h.is_empty() && t.cwd.starts_with(h.as_str()) => format!("~{}", &t.cwd[h.len()..]),
                    _ => t.cwd.clone(),
                };
                let prog = std::path::Path::new(&t.program)
                    .file_name()
                    .map_or(t.program.clone(), |n| n.to_string_lossy().into_owned());
                let resume = if t.claude_session.is_empty() { "" } else { " · resume" };
                (t.name.clone(), format!("{cwd} · {prog}{resume}"))
            })
            .collect()
    }

    fn request_close(&mut self, via: CloseVia) {
        if self.focused_empty() {
            return;
        }
        let id = self.tab().session.id.clone();
        let asks =
            !self.tab().is_desktop() && close_asks_again(self.tab().exited.is_none(), self.tab().remote.is_some());
        let confirmed = close_confirmed(self.pending_close.as_ref(), &id, Instant::now());
        if !asks || confirmed {
            self.pending_close = None;
            self.hint = None;
            self.close_tab(self.active);
        } else {
            self.pending_close = Some((id, Instant::now()));
            let key = self.keys.chord_for(Action::CloseTab).map(|c| c.to_string());
            self.show_hint(close_hint(via, key.as_deref()));
        }
    }

    fn show_hint(&mut self, text: String) {
        self.hint = Some((text, Instant::now()));
        self.recompose();
    }

    fn run(&mut self, a: Action, origin: Origin) {
        log::debug!("action {}", a.name());
        if self.tab().is_desktop()
            && matches!(
                a,
                Action::DetachTab
                    | Action::MoveTabToNewWindow
                    | Action::StopMessages
                    | Action::ReceiveMessages
                    | Action::ToggleObserve
                    | Action::DiffView
                    | Action::MessageWorker
            )
        {
            self.show_hint("a desktop tab is for looking; Close tab closes it".to_string());
            return;
        }
        if self.focused_empty() && app_panes::on_current_tab(a) {
            return;
        }
        match a {
            Action::NewTab => {
                if let Err(e) = self.open_tab(None) {
                    log::error!("new tab: {e}");
                    self.show_hint(format!("new tab failed: {e}"));
                }
            }
            Action::CloseTab => self.request_close(CloseVia::Key),
            Action::NextTab => self.cycle_tab(1),
            Action::PreviousTab => self.cycle_tab(-1),
            Action::GotoTab(n) => self.goto_tab(n),
            Action::OpenProfile(n) => self.open_profile(n),
            Action::CommandPalette => {
                self.palette = Some(Palette::default());
                self.recompose();
            }
            Action::Copy => self.copy_selection(app_select::Target::Clipboard),
            Action::Paste => {
                if let Some(text) = self.clipboard.get() {
                    if (origin == Origin::Human && self.transfer_paste(&text))
                        || self.tab().exited.is_some()
                        || self.sidebar_keys()
                        || self.view_blocks(true)
                    {
                    } else if origin == Origin::Program && self.tab().asking() {
                        self.show_hint("not sent: a permission dialog is open or was just answered — type it".into());
                    } else {
                        self.handle().paste(origin, text);
                    }
                }
            }
            Action::DiffView => {
                if self.diff.is_some() {
                    self.drop_diff();
                } else if !self.tab().integrated && self.tab().claude.is_none() {
                    self.show_hint("the diff view is for Claude Code tabs".into());
                } else {
                    self.diff_pref = None;
                    let fits = if self.panes.is_split() {
                        self.pane_fits_dock()
                    } else {
                        dock_width(self.grid.cols, self.panel_cols(), self.cfg.diff_split_cols as u16).is_some()
                    };
                    self.diff_docked = self.cfg.diff_dock && fits;
                    self.open_diff(DiffMode::Edit, None, None);
                    if self.dock_open() {
                        self.relayout();
                    }
                }
                self.full = true;
                self.recompose();
            }
            Action::RenameTab => {
                let now = self.tab().name();
                self.palette = Some(Palette::rename(now, self.tab().custom_name.clone()));
                self.recompose();
            }
            Action::ReopenClosedTab => {
                self.closed = tabsets::load(&tabsets::dir(), tabsets::CLOSED).unwrap_or_default();
                self.palette = Some(Palette::closed(Self::closed_items(&self.closed)));
                self.recompose();
            }
            Action::DetachTab => self.detach_tab(),
            Action::EndSession => self.end_remote_session(),
            Action::MoveTabToNewWindow => self.move_tab_to_window(),
            Action::SplitRight
            | Action::SplitDown
            | Action::FocusPaneLeft
            | Action::FocusPaneRight
            | Action::FocusPaneUp
            | Action::FocusPaneDown
            | Action::MoveTabToPaneLeft
            | Action::MoveTabToPaneRight
            | Action::MoveTabToPaneUp
            | Action::MoveTabToPaneDown
            | Action::ClosePane
            | Action::Layout(_)
            | Action::MaximizePane
            | Action::WidenPane
            | Action::NarrowPane
            | Action::EqualPanes
            | Action::MoveTabToPane(_) => self.pane_action(a),
            Action::StopMessages | Action::ReceiveMessages => {
                let on = a == Action::ReceiveMessages;
                let sid = self.tab().session.id.clone();
                let r = self.client_of(self.active).map(|c| c.set_receive(&sid, on));
                match r.unwrap_or_else(|| Err(std::io::Error::other("its host is not connected"))) {
                    Ok(()) if on => self.show_hint("this tab receives messages again".into()),
                    Ok(()) => self.show_hint("messages to this tab stopped; waiting ones withdrawn".into()),
                    Err(e) => self.show_hint(format!("not changed: {e}")),
                }
            }
            Action::ToggleInlineDiff => {
                let next = if self.cfg.inline_split { "unified" } else { "split" };
                let note = self.change_setting("inline-diff", Some(next)).unwrap_or_else(|e| e);
                self.show_hint(note);
                self.recompose();
            }
            Action::ToggleObserve => {
                let on = !self.tab().observable;
                self.set_observable(self.active, on);
                self.show_hint(if self.tab().observable == on && on {
                    "observing allowed: haetty screen and haetty events can read this tab (the palette again stops it)"
                        .into()
                } else if self.tab().observable == on {
                    "observing stopped for this tab".into()
                } else {
                    "observing could not be changed (see the log)".into()
                });
                self.recompose();
            }
            Action::NewTask => {
                let prefill = self
                    .tab()
                    .folder()
                    .and_then(|f| gitview::find_top(std::path::Path::new(&f)))
                    .map(|(top, _)| {
                        let b = gitview::repo_branch(&top).and_then(|n| n.split_once(':').map(|x| x.1.to_string()));
                        format!("{} {}", top.display(), b.unwrap_or_default())
                    })
                    .unwrap_or_default();
                self.palette = Some(Palette::new_task(prefill));
                self.recompose();
            }
            Action::DispatchAgain => {
                let marked = crate::dispatchstate::load().marked();
                self.dispatch_pick = marked.iter().map(|(h, _)| h.clone()).collect();
                let items = marked;
                self.palette = Some(Palette::dispatch(items));
                self.recompose();
            }
            Action::NewTaskOnHost => {
                let hosts: Vec<String> =
                    self.cfg.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(n, _)| n.clone()).collect();
                self.palette = Some(Palette::host_task(hosts));
                self.recompose();
            }
            Action::StopMessagesFrom | Action::ReceiveMessagesFrom => {
                let stop = a == Action::StopMessagesFrom;
                let mut hosts: Vec<String> =
                    self.cfg.ssh_hosts.iter().filter(|(_, s)| s.messages.receives()).map(|(n, _)| n.clone()).collect();
                hosts.sort();
                let items =
                    hosts.iter().map(|h| (h.clone(), self.cfg.ssh_host(h).messages.word().to_string())).collect();
                self.message_hosts = hosts;
                self.palette = Some(Palette::message_hosts(items, stop));
                self.recompose();
            }
            Action::MessageWorker => {
                if self.tab().task.is_none() {
                    self.show_hint("not a worker tab (palette: New task)".into());
                } else if let Err(h) = orch::ready(self.tab().claude.as_deref()) {
                    self.show_hint(format!("not now: {}", h.reason()));
                } else {
                    self.palette = Some(Palette::message());
                    self.recompose();
                }
            }
            Action::RemoveTaskWorktree => {
                self.tasks = self.local_tasks();
                let items = self
                    .tasks
                    .iter()
                    .map(|t| (format!("{} {}", t.id, t.title), format!("{} · {}", t.branch, self.task_state(t).name())))
                    .collect();
                self.palette = Some(Palette::tasks(items));
                self.recompose();
            }
            Action::StatusPanel => {
                self.sidebar_focus = false;
                if self.sidebar_wide() {
                    self.side_press();
                } else {
                    self.sidebar_overlay = !self.sidebar_overlay;
                    self.sidebar_sel = None;
                    self.full = true;
                    self.recompose();
                }
            }
            Action::TabWider | Action::TabNarrower | Action::TabWidthAuto => self.step_tab_width(a),
            Action::GitStrip | Action::GitStripNarrow | Action::GitStripWide => self.strip_action(a),
            Action::PanelView
            | Action::PanelViewBack
            | Action::PanelViews
            | Action::PanelFold
            | Action::PanelFoldWhenEmpty => self.panel_action(a),
            Action::StatusPanelWider | Action::StatusPanelNarrower => {
                let d: i32 = if a == Action::StatusPanelWider { 2 } else { -2 };
                self.panel_width = (self.panel_width as i32 + d).clamp(24, 80) as u16;
                self.save_ui();
                self.relayout();
            }
            Action::ReloadConfig => {
                let changed = self.reload_config(true);
                self.show_hint(crate::config::reload_note("config reloaded", changed, &self.ignored));
            }
            Action::Settings => self.toggle_settings(),
            Action::Updates => self.open_updates(),
            Action::Sessions => self.open_sessions(),
            Action::Connections => self.open_connections(),
            Action::Hosts => self.open_hosts(),
            Action::DevicesPin => self.devices_pin_active(),
            Action::TransferSend => self.transfer_open(None, true, vec![]),
            Action::TransferGet => self.transfer_open(None, false, vec![]),
            Action::Transfers => self.transfer_list(),
            Action::Processes => self.open_processes(),
            Action::Fleet => self.open_fleet(),
            Action::Git => self.open_git(),
            Action::WorkflowGraph => self.open_graph(None),
            Action::AllAgents => self.open_all_agents(),
            Action::NoteCorrection => self.open_note(),
            Action::Lessons => self.open_lessons(),
            Action::FocusSidebar => self.focus_sidebar(),
            Action::FocusDiff => self.focus_diff(),
            Action::AttachDetached => {
                let n = self.attach_detached();
                self.show_hint(if n == 0 { "no detached sessions".into() } else { format!("attached {n} session(s)") });
            }
            Action::SaveTabs => self.save_tabs(),
            Action::OpenSavedTabs | Action::OpenPreviousTabs => {
                self.open_set(if a == Action::OpenSavedTabs { tabsets::SAVED } else { tabsets::PREVIOUS })
            }
        }
    }

    fn update_title(&self) {
        let t = self.tab().snap.as_ref().map_or("", |s| s.title.as_str());
        let p = haetty_proto::product::title_prefix();
        let title = if t.is_empty() { haetty_proto::product::display_name() } else { format!("{p}{t}") };
        self.window.set_title(&title);
    }

    fn title_text(&self) -> String {
        let t = self.tab().snap.as_ref().map_or("", |s| s.title.as_str());
        if t.is_empty() {
            haetty_proto::product::display_name()
        } else {
            format!("{}{t}", haetty_proto::product::title_prefix())
        }
    }

    fn title_layout(&self) -> titlebar::TitleLayout {
        titlebar::layout(self.grid.cols as usize, &self.buttons)
    }

    fn title_col(&self) -> Option<usize> {
        if self.top() == 0 {
            return None;
        }
        let (col, row) = self.layout.cell_at(self.origin(), self.mouse.x, self.mouse.y, self.grid);
        let above = self.mouse.y < self.origin().1 as f64;
        (row == 0 || above).then_some(col as usize)
    }

    fn title_hover(&mut self) {
        if !self.integrated {
            return;
        }
        let edge = if self.window.is_maximized() {
            None
        } else {
            let border = (6.0 * self.window.scale_factor()).round().max(2.0);
            titlebar::edge_at(self.mouse.x, self.mouse.y, self.size.width, self.size.height, border)
        };
        self.edge = edge;
        let hover = match self.title_col().filter(|_| edge.is_none()) {
            Some(c) => match titlebar::hit(&self.title_layout(), c, self.window_widths()) {
                titlebar::Hit::Button(b) => Some(b),
                _ => None,
            },
            None => None,
        };
        if hover != self.hover {
            self.hover = hover;
            self.recompose();
        }
    }

    fn title_press(&mut self) -> bool {
        if self.integrated {
            if let Some(d) = self.edge {
                log::info!("title bar: drag_resize_window {d:?}");
                let _ = self.window.drag_resize_window(d);
                return true;
            }
        }
        let Some(col) = self.title_col() else { return false };
        match titlebar::hit(&self.title_layout(), col, self.window_widths()) {
            titlebar::Hit::Tab(i) => {
                self.select(i);
                if let Some(uid) = self.tabs.get(i).map(|t| t.uid) {
                    self.arm_tab_drag(uid);
                }
            }
            titlebar::Hit::Button(b) => self.pressed_button = Some(b),
            titlebar::Hit::Empty if self.integrated => {
                let slop = 4.0 * self.window.scale_factor();
                let at = (self.mouse.x, self.mouse.y);
                if self.clicks.press(Instant::now(), at, crate::mouse_route::Spot::Empty, slop) {
                    let m = !self.window.is_maximized();
                    log::info!("title bar: double click -> maximized {m}");
                    self.window.set_maximized(m);
                } else {
                    log::info!("title bar: drag_window");
                    let _ = self.window.drag_window();
                }
            }
            titlebar::Hit::Empty => {}
        }
        true
    }

    fn overlay(&self) -> crate::mouse_route::Overlay {
        use crate::mouse_route::Overlay;
        match () {
            _ if self.settings_panel.is_some() => Overlay::Settings,
            _ if self.palette.is_some() => Overlay::Palette,
            _ if self.diff.is_some() && !self.dock_open() => Overlay::Diff,
            _ if self.transfers.view.is_some() => Overlay::Transfers,
            _ if self.fleet_view.is_some() => Overlay::Fleet,
            _ if self.proc_view.is_some() => Overlay::Processes,
            _ if self.session_view.is_some() => Overlay::Sessions,
            _ if self.host_view.is_some() => Overlay::Hosts,
            _ if self.conn_view.is_some() => Overlay::Connections,
            _ if self.lesson_view.is_some() => Overlay::Lessons,
            _ if self.agent_view.is_some() => Overlay::Agents,
            _ if self.git_view.is_some() => Overlay::Git,
            _ if self.graph_view.is_some() => Overlay::Graph,
            _ => Overlay::None,
        }
    }

    fn title_release(&mut self) -> bool {
        let Some(b) = self.pressed_button.take() else { return false };
        let still = self.title_col().map(|c| titlebar::hit(&self.title_layout(), c, self.window_widths()));
        if still != Some(titlebar::Hit::Button(b)) {
            return false;
        }
        match b {
            titlebar::Button::Minimize => {
                log::info!("title bar: minimize");
                self.window.set_minimized(true);
            }
            titlebar::Button::Maximize => {
                let m = !self.window.is_maximized();
                log::info!("title bar: maximize button -> maximized {m}");
                self.window.set_maximized(m);
            }
            titlebar::Button::Close => {
                log::info!("title bar: close");
                return true;
            }
        }
        false
    }

    fn log_memory(&self) {
        let empty = vec![];
        let all = self.composed.as_ref().map_or(&empty, |s| &s.cells);
        let cells = all.len();
        let text: usize = all.iter().map(|c| c.text.capacity()).sum();
        let snap_kb = (cells * std::mem::size_of::<haetty_core::Cell>() + text) / 1024;
        log::info!(
            "memory: {}; {} tab(s); window grid {cells} cells {snap_kb} KB",
            self.renderer.memory(),
            self.tabs.len()
        );
    }

    fn origin(&self) -> (u32, u32) {
        self.layout.origin(self.size.width, self.size.height, self.grid.cols, self.grid.rows)
    }

    fn refresh(&mut self, sid: &str) {
        let Some(i) = self.tabs.iter().position(|t| t.key() == sid) else { return };
        let Some(next) = self.tabs[i].session.handle.snapshot() else { return };
        let title_changed = self.tabs[i].snap.as_ref().is_none_or(|s| s.title != next.title);
        self.tabs[i].snap = Some(next);
        self.paste_when_at_prompt(i, Instant::now());
        if self.tabs[i].refresh_git() && i != self.active {
            self.recompose();
        }
        let claude = self.tabs[i].session.handle.claude();
        let claude_changed = match (&claude, &self.tabs[i].claude) {
            (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
            (a, b) => a.is_some() != b.is_some(),
        };
        if claude_changed {
            let (before, before_sid) = (
                self.tabs[i].attention(),
                self.tabs[i].claude.as_ref().map(|c| c.claude_session.clone()).unwrap_or_default(),
            );
            let arrived = edit_arrived(self.tabs[i].claude.as_deref(), claude.as_deref());
            let turn_ended =
                self.tabs[i].claude.as_ref().is_some_and(|c| c.busy) && !claude.as_ref().is_some_and(|c| c.busy);
            self.tabs[i].claude = claude;
            if turn_ended && i == self.active {
                self.strip_event();
            }
            self.tabs[i].learn_claude_folder();
            self.tabs[i].log_at = None;
            self.attention_changed(i, before);
            if let Some(path) = arrived.filter(|_| i == self.active) {
                self.after_edit(&path);
            }
            let sid_changed = self.tabs[i].claude.as_ref().is_some_and(|c| c.claude_session != before_sid);
            if i != self.active {
                self.recompose();
            }
            if sid_changed {
                let on = self.tabs[i].remote.as_ref().map(|r| format!(" (on {})", crate::hosts::short(&r.host)));
                log::info!("tab {}: Claude Code reported its conversation{}", i + 1, on.unwrap_or_default());
                self.save_last();
            }
        }
        let activity = if self.programs { self.tabs[i].session.handle.program_activity() } else { None };
        if activity != self.tabs[i].activity {
            self.tabs[i].activity = activity;
            self.recompose();
        }
        let program = if self.programs { self.tabs[i].session.handle.program_mark() } else { None };
        if program != self.tabs[i].program_mark {
            let before = self.tabs[i].program_mark();
            self.tabs[i].program_mark = program;
            log::debug!("tab {}: program mark {:?}", i + 1, program.map(|m| (m.program.name(), m.state.word())));
            let after = self.tabs[i].program_mark();
            if let Some(body) = program_notice(before, after) {
                self.program_noticed(i, body);
            }
            self.recompose();
            let (track, changed) = self.tabs[i].agent_track.step(before, after);
            self.tabs[i].agent_track = track;
            if changed {
                self.save_last();
            }
        }
        if i == self.active {
            self.strip_follow();
            self.panel_follow(false);
            self.select_follow();
            self.ide_sync();
            if title_changed {
                self.update_title();
            }
            self.update_link_hover();
            self.recompose();
        } else if (title_changed && self.tabs.len() >= 2) || self.pane_shows(i) {
            self.recompose();
        }
        if title_changed {
            self.save_last();
        }
    }

    fn attention_changed(&mut self, i: usize, before: Attention) {
        let now = self.tabs[i].attention();
        if now == Attention::None {
            self.tabs[i].waiting_since = None;
        } else if self.tabs[i].waiting_since.is_none() {
            self.tabs[i].waiting_since = Some(Instant::now());
        }
        if now != before {
            log::debug!(
                "tab {} attention {before:?} -> {now:?} (active {}, focused {})",
                i + 1,
                self.active + 1,
                self.focused
            );
        }
        if i == self.active && self.diff_focus && !dock_keys(true, self.tabs[i].asking(), now) {
            self.diff_focus = false;
            self.full = true;
        }
        if now == before || now == Attention::None {
            return;
        }
        if i == self.active && self.focused {
            self.seen();
            if now == Attention::Wait {
                return;
            }
        }
        if !self.focused {
            let kind = if now == Attention::Ask {
                winit::window::UserAttentionType::Critical
            } else {
                winit::window::UserAttentionType::Informational
            };
            self.window.request_user_attention(Some(kind));
            if let Some(n) = crate::balloon::notice(self.notifications, self.focused, now, &self.tabs[i].name()) {
                self.notify(&n);
            }
        }
    }

    fn program_noticed(&mut self, i: usize, body: &str) {
        if self.focused {
            return;
        }
        self.window.request_user_attention(Some(winit::window::UserAttentionType::Informational));
        if self.notifications {
            let n = crate::balloon::Notice::of(&self.tabs[i].name(), body);
            self.notify(&n);
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn notify(&self, n: &crate::balloon::Notice) {
        notify(n);
    }

    #[cfg(windows)]
    fn notify(&mut self, n: &crate::balloon::Notice) {
        if let Some(t) = self.tray.as_mut() {
            t.show(n, Instant::now());
        }
    }

    #[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
    fn notify(&self, n: &crate::balloon::Notice) {
        let _ = n;
    }

    #[cfg(windows)]
    fn balloon_tick(&mut self, now: Instant) -> Option<Instant> {
        self.tray.as_mut().and_then(|t| t.tick(now))
    }

    #[cfg(not(windows))]
    fn balloon_tick(&mut self, _now: Instant) -> Option<Instant> {
        None
    }

    #[cfg(windows)]
    fn balloon_clear(&mut self) {
        if let Some(t) = self.tray.as_mut() {
            t.clear();
        }
    }

    #[cfg(not(windows))]
    fn balloon_clear(&mut self) {}

    fn seen(&self) {
        let t = self.tab();
        if t.attention() == Attention::Wait {
            if let Some(c) = self.client_of(self.active) {
                let _ = c.clear_attention(&t.session.id);
            }
        }
    }

    fn recompose(&mut self) {
        let began = self.split.enter(Instant::now);
        self.recompose_now();
        self.split.leave(began, Instant::now);
    }

    fn recompose_now(&mut self) {
        let off = self.settings_panel.as_ref().is_some_and(|p| p.typing_secret());
        if off != self.ime_off {
            self.ime_off = off;
            self.window.set_ime_allowed(!off);
            if off {
                self.preedit = None;
            }
        }
        if self.tabs.is_empty() {
            return;
        }
        if self.settle_fold() {
            self.relayout();
            return;
        }
        self.measure_tabs();
        self.panel_decide();
        self.panel_prog_sync();
        self.desk_poll();
        self.desk_snaps();
        let (pref, split, syntax) = (self.diff_pref(), self.cfg.diff_split_cols, self.cfg.diff_syntax);
        if let Some(d) = self.diff.as_mut() {
            d.set_layout(pref, split);
            d.set_syntax(syntax);
        }
        let (fg0, bg0) = self
            .tab()
            .snap
            .as_ref()
            .map_or((self.theme.foreground, self.theme.background), |s| (s.default_fg, s.default_bg));
        let settings = self.draw_settings(ui::Greys::new(fg0, bg0, &self.theme.palette));
        let gear_at = self.gear_place();
        let (fg, bg) = (self.theme.foreground, self.theme.background);
        let empty = Snapshot { default_fg: fg, default_bg: bg, ..Default::default() };
        self.inline_update();
        let spare = std::mem::take(&mut self.spare);
        let screen = self.tab().snap.as_ref().unwrap_or(&empty);
        let g = ui::Greys::new(screen.default_fg, screen.default_bg, &self.theme.palette)
            .with_colour_mark(self.program_colour);
        let names: Vec<String> = self.tabs.iter().map(Tab::name).collect();
        let bar = (self.top() > 0).then(|| {
            let views: Vec<TabView> = if self.panes.is_split() {
                vec![]
            } else {
                names.iter().enumerate().map(|(i, n)| self.tab_view(i, n)).collect()
            };
            let b = ui::Bar { tabs: &views, widths: self.window_widths().to_vec(), active: self.active };
            if self.integrated {
                let c = titlebar::Chrome {
                    title: &self.title_text(),
                    buttons: &self.buttons,
                    hover: self.hover,
                    maximized: self.window.is_maximized(),
                };
                titlebar::row(&b, self.grid.cols as usize, g, &c)
            } else {
                ui::tab_bar(&b, self.grid.cols as usize, g)
            }
        });
        let tab = self.tab();
        let diff_key = self.keys.chord_for(Action::DiffView).map(|c| c.to_string()).unwrap_or_default();
        let docked = self.panel_cols() as usize;
        let left = self.strip_cols() as usize;
        let status = (self.status_rows() > 0).then(|| {
            let gear = gear_at.is_some();
            let narrow = self.sidebar_narrow();
            if !tab.integrated {
                return ui::gear_row((self.grid.cols as usize).saturating_sub(left), g, narrow);
            }
            ui::status_row_gear(
                tab.claude.as_deref(),
                (self.grid.cols as usize).saturating_sub(left),
                g,
                &diff_key,
                self.saving_mode,
                gear,
                narrow,
            )
        });
        let pc = docked.max(self.overlay_cols() as usize);
        let area = (self.grid.rows as usize).saturating_sub(self.top() as usize + usize::from(status.is_some()));
        let mut new_hits = vec![];
        let panel = (pc > 0).then(|| {
            let (rows, hits) = self.sidebar_rows(pc, area, g);
            new_hits = hits;
            rows
        });
        let agent_rows = match (&self.lesson_view, &self.agent_view) {
            _ if self.transfers.view.is_some() => self
                .transfers
                .view
                .as_ref()
                .map(|v| (v.draw((self.grid.cols as usize).saturating_sub(docked), area, g), None)),
            _ if self.fleet_view.is_some() => self
                .fleet_view
                .as_ref()
                .map(|v| (v.draw((self.grid.cols as usize).saturating_sub(docked + left), area, g), None)),
            _ if self.proc_view.is_some() => self
                .proc_view
                .as_ref()
                .map(|v| (v.draw((self.grid.cols as usize).saturating_sub(docked + left), area, g), None)),
            _ if self.conn_view.is_some() => self
                .conn_view
                .as_ref()
                .map(|v| (v.draw((self.grid.cols as usize).saturating_sub(docked + left), area, g), None)),
            _ if self.host_view.is_some() => self
                .host_view
                .as_ref()
                .map(|v| (v.draw((self.grid.cols as usize).saturating_sub(docked + left), area, g), None)),
            _ if self.session_view.is_some() => self
                .session_view
                .as_ref()
                .map(|v| (v.draw((self.grid.cols as usize).saturating_sub(docked + left), area, g), None)),
            (Some(v), _) => Some((v.draw((self.grid.cols as usize).saturating_sub(docked + left), area, g), None)),
            (None, Some(v)) => {
                let w = (self.grid.cols as usize).saturating_sub(docked + left);
                Some((v.draw(w, area, g, now_ms()), None))
            }
            (None, None) => {
                let w = (self.grid.cols as usize).saturating_sub(docked + left);
                match (&self.git_view, &self.graph_view) {
                    (Some(v), _) => Some((v.draw(w, area, g), None)),
                    (None, Some(v)) => Some((self.graph_rows(v, w, area, g), None)),
                    (None, None) => None,
                }
            }
        };
        let settings = settings.or(agent_rows);
        let remote_line = self.remote_line();
        let (pane_areas, seps) = self.pane_areas(g, &names, &empty, gear_at, &diff_key);
        let outline = self.drag_outline();
        let mut next = Compose {
            dock: if self.panes.is_split() { 0 } else { self.dock_cols() as usize },
            screen,
            accents: &self.theme.palette,
            cols: self.grid.cols,
            rows: self.grid.rows,
            tab_bar: bar,
            status,
            panel,
            diff: self.diff.as_ref(),
            palette: self.palette.as_ref().map(|p| (p, &self.keys)),
            hint: self
                .hint
                .as_ref()
                .map(|(h, _)| h.as_str())
                .or(remote_line.as_deref())
                .or(self.tab().dropped().then_some(crate::hosts::LOST_LINE)),
            link: self.link_hover.as_deref().map(|l| (l, self.link_row(), self.link_note.as_deref())),
            settings,
            gear: gear_at.map(|(row, col)| ui::Gear {
                row,
                col,
                text: self.gear,
                hover: self.gear_hover || self.update_pending(),
            }),
            panes: pane_areas,
            seps,
            outline,
            strip: self.strip_draw(g),
        }
        .build_in(spare);
        self.inline_paint(&mut next);
        self.mark_selection(&mut next);
        self.sudo_rows = self.sudo_paint(&mut next);
        cursor_off_the_line(&mut next, self.sudo_rows);
        self.sidebar_hits = new_hits;
        if self.composed.as_ref().is_some_and(|s| (s.cols, s.rows) != (next.cols, next.rows)) {
            self.full = true;
        }
        let d = damage::dirty_rows(self.composed.as_ref(), &next);
        damage::merge(&mut self.dirty, &d);
        self.chrome.update(&self.window, next.default_bg, next.default_fg);
        self.spare = self.composed.take().map(|s| s.cells).unwrap_or_default();
        self.composed = Some(next);
        self.update_ime_area();
        self.redraw();
    }

    fn update_ime_area(&mut self) {
        let Some(c) = self.composed.as_ref().and_then(|s| s.cursor) else { return };
        if self.ime_at == Some((c.x, c.y)) {
            return;
        }
        self.ime_at = Some((c.x, c.y));
        let (x, y) = self.layout.cell_origin(self.origin(), c.x, c.y);
        let cell = self.layout.cell;
        self.window.set_ime_cursor_area(PhysicalPosition::new(x, y), PhysicalSize::new(cell.width, cell.height));
    }

    fn hovered_link(&self) -> Option<Arc<str>> {
        if self.palette.is_some() || (self.diff.is_some() && !self.dock_open()) || self.settings_panel.is_some() {
            return None;
        }
        let snap = self.tab().snap.as_ref()?;
        let (col, row) = self.pointer();
        if col >= self.grid.cols.saturating_sub(self.side_cols().max(self.overlay_cols())) || self.over_terminal() {
            return None;
        }
        let (col, row) = self.in_focused(col, row)?;
        snap.cell(col, row)?.link.clone()
    }

    fn link_row(&self) -> usize {
        let bottom = (self.grid.rows as usize).saturating_sub(1);
        let (_, row) = self.layout.cell_at(self.origin(), self.mouse.x, self.mouse.y, self.grid);
        if row as usize >= bottom {
            self.top() as usize
        } else {
            bottom
        }
    }

    fn update_link_hover(&mut self) {
        let now = self.hovered_link();
        if now != self.link_hover {
            self.link_hover = now;
            self.link_note = None;
            self.full = true;
            self.recompose();
        }
    }

    fn link_click(&mut self) -> bool {
        let Some(l) = self.hovered_link() else { return false };
        if self.link_hover.as_ref() != Some(&l) {
            self.link_hover = Some(l);
            self.link_note = None;
            self.full = true;
            self.recompose();
            return true;
        }
        match links::check(&l) {
            Ok(()) => match links::open(&l) {
                Ok(()) => log::info!("link: opened ({}:)", links::scheme(&l).unwrap_or_default()),
                Err(e) => {
                    log::warn!("link: could not open ({}:): {e}", links::scheme(&l).unwrap_or_default());
                    self.link_note = Some("could not open it".into());
                }
            },
            Err(why) => self.link_note = Some(why),
        }
        self.recompose();
        true
    }

    fn mouse_tracking(&self) -> bool {
        self.tab().snap.as_ref().is_some_and(|s| s.modes.mouse_tracking)
            && self.palette.is_none()
            && self.settings_panel.is_none()
            && !self.focused_empty()
    }

    fn mouse_event(&self, action: MouseAction, button: Option<MouseButton>) {
        let Some(handle) = self.tab().input_handle() else { return };
        let Some((x, y)) = self.pane_px() else { return };
        let mut m = MouseInput::at_pixel(action, button, x, y);
        m.mods = input::mods(self.mods);
        m.any_pressed = !self.held.is_empty();
        handle.mouse(Origin::Human, m);
    }

    fn keyboard(&mut self, ev: &KeyEvent) {
        let code = match ev.physical_key {
            PhysicalKey::Code(c) => Some(c),
            PhysicalKey::Unidentified(_) => None,
        };
        let plain_escape = code == Some(KeyCode::Escape) && self.mods.is_empty();
        if ev.repeat && plain_escape && self.swallowed.contains(&KeyCode::Escape) {
            return;
        }
        let pressed = ev.state == ElementState::Pressed;
        let taken = input::ime_took(&ev.logical_key);
        let ime = input::ime_owns_key(self.preedit.is_some(), pressed, ev.text.is_some(), taken, self.mods);
        match key_to(pressed, || self.sudo_key(code, plain_escape), ime) {
            KeyTo::Line => {
                self.swallowed.insert(KeyCode::Escape);
                return;
            }
            KeyTo::Ime => {
                log::debug!("key held back for the IME (taken by it: {taken})");
                return;
            }
            KeyTo::Rest => {}
        }
        if pressed && !self.tab().integrated {
            self.gear_away(false);
        }
        if ev.state == ElementState::Pressed && code == Some(KeyCode::Escape) && self.drag_escape() {
            self.swallowed.insert(KeyCode::Escape);
            return;
        }
        if ev.state == ElementState::Pressed
            && plain_escape
            && self.sel.is_some()
            && self.palette.is_none()
            && self.settings_panel.is_none()
        {
            let (clear, send) = app_select::esc_with_selection(self.cfg.selection_esc);
            if clear {
                self.clear_selection();
            }
            if !send {
                self.swallowed.insert(KeyCode::Escape);
                return;
            }
        }
        if ev.state == ElementState::Released {
            if code.is_some_and(|c| self.swallowed.remove(&c)) || self.settings_panel.is_some() {
                return;
            }
        } else if let Some(chord) = chord_of(ev, self.mods) {
            if self.settings_panel.is_some() {
                self.settings_key(ev, &chord);
                if let Some(c) = code {
                    self.swallowed.insert(c);
                }
                return;
            }
            if self.palette.is_some() {
                self.palette_key(ev, &chord);
                if let Some(c) = code {
                    self.swallowed.insert(c);
                }
                return;
            }
            let action = self.keys.action(&chord);
            let typed = input::palette_text(ev.text.as_deref()).filter(|_| !(cfg!(target_os = "macos") && chord.sup));
            if action.is_none() && (self.over_terminal() || self.sidebar_keys()) {
                let taken = if self.transfers.view.is_some() {
                    self.transfer_key(&chord, typed)
                } else if self.fleet_view.is_some() {
                    self.fleet_key(&chord)
                } else if self.proc_view.is_some() {
                    self.proc_key(&chord)
                } else if self.conn_view.is_some() {
                    self.conn_key(&chord, typed)
                } else if self.host_view.is_some() {
                    self.host_key(&chord, typed)
                } else if self.session_view.is_some() {
                    self.session_key(&chord, typed)
                } else if self.lesson_view.is_some() {
                    self.lesson_key(&chord)
                } else if self.agent_view.is_some() {
                    self.agent_key(&chord)
                } else if self.git_view.is_some() {
                    self.git_key(&chord, typed)
                } else if self.graph_view.is_some() {
                    self.graph_key(&chord)
                } else {
                    self.sidebar_key(&chord)
                };
                if taken {
                    if let Some(c) = code {
                        self.swallowed.insert(c);
                    }
                    return;
                }
            }
            if let Some(a) = action {
                if let Some(c) = code {
                    self.swallowed.insert(c);
                }
                self.run(a, Origin::Human);
                return;
            }
            if !chord.alt
                && !chord.sup
                && !self.focused_empty()
                && !self.over_terminal()
                && !self.sidebar_keys()
                && self.remote_key(&chord.key, ev.text.as_deref(), chord.ctrl)
            {
                if let Some(c) = code {
                    self.swallowed.insert(c);
                }
                return;
            }
            let plain = !(chord.ctrl || chord.alt || chord.shift || chord.sup);
            if plain
                && chord.key == "enter"
                && !self.focused_empty()
                && self.tab().dropped()
                && !self.over_terminal()
                && !self.sidebar_keys()
            {
                if let Some(c) = code {
                    self.swallowed.insert(c);
                }
                self.reconnect();
                return;
            }
        } else if self.settings_panel.is_some() {
            if let Some(t) = input::palette_text(ev.text.as_deref()) {
                self.settings_text(t);
            }
            return;
        } else if self.palette.is_some() {
            if let Some(t) = input::palette_text(ev.text.as_deref()) {
                if let Some(p) = self.palette.as_mut() {
                    p.query.push_str(t);
                    p.selected = 0;
                }
                self.recompose();
            }
            return;
        }
        if self.sidebar_keys() {
            return;
        }
        if self.diff_keys() {
            if ev.state == ElementState::Pressed {
                if let Some(chord) = chord_of(ev, self.mods) {
                    let a = DiffArea {
                        height: self.diff_rows(),
                        cols: self.diff_cols(),
                        setting: self.cfg.diff_view.into(),
                        split_cols: self.cfg.diff_split_cols,
                    };
                    let mut pref = self.diff_pref;
                    let key = self.diff.as_mut().map(|d| diff_key(d, &chord.key, chord.shift, a, &mut pref));
                    self.diff_pref = pref;
                    match key {
                        Some(diffview::Key::Close) if self.dock_open() => {
                            self.diff_focus = false;
                            self.full = true;
                        }
                        Some(diffview::Key::Close) => {
                            self.drop_diff();
                            self.full = true;
                        }
                        Some(k @ (diffview::Key::Accept | diffview::Key::Reject)) if !self.focused_empty() => {
                            if let Some(id) = self.diff.take().and_then(|d| d.proposal_id()) {
                                self.tab().session.handle.ide_answer(Origin::Human, id, k == diffview::Key::Accept);
                            }
                            self.full = true;
                        }
                        Some(diffview::Key::Next) => {
                            let mut mode = self.diff.as_ref().map_or(DiffMode::Edit, |d| d.mode.next());
                            if mode == DiffMode::Base && self.task_base().is_none() {
                                mode = mode.next();
                            }
                            self.open_diff(mode, None, None);
                            self.full = true;
                        }
                        Some(diffview::Key::Refresh) => {
                            if let Some(old) = self.diff.take() {
                                let file = (old.mode == DiffMode::Head)
                                    .then(|| old.files().get(old.current_file()).map(|f| f.path.clone()))
                                    .flatten();
                                self.open_diff(old.mode, Some(&old), file.as_deref());
                            }
                            self.full = true;
                        }
                        Some(k @ (diffview::Key::NextFile | diffview::Key::PrevFile)) => {
                            let path = self.diff.as_ref().and_then(|d| {
                                let at = step_index(d.current_file(), d.file_count(), k == diffview::Key::NextFile)?;
                                d.files().get(at).map(|f| f.path.clone())
                            });
                            if let Some(p) = path {
                                self.open_file_diff(&p);
                            }
                            self.full = true;
                        }
                        _ => {}
                    }
                    if let Some(c) = code {
                        self.swallowed.insert(c);
                    }
                    self.recompose();
                }
            }
            return;
        }
        if self.palette.is_some() || self.tab().exited.is_some() || self.over_terminal() || self.focused_empty() {
            return;
        }
        let unshifted = match ev.key_without_modifiers() {
            WKey::Character(s) => s.chars().next().map(|c| input::latin_letter(c, code)),
            WKey::Named(NamedKey::Space) => Some(' '),
            _ => None,
        };
        let named = match &ev.logical_key {
            WKey::Named(n) => Some(*n),
            _ => None,
        };
        if ev.state == ElementState::Pressed && ev.repeat && code.is_some_and(|c| self.swallowed.contains(&c)) {
            return;
        }
        let raw = RawKey {
            code,
            named,
            state: ev.state,
            repeat: ev.repeat,
            text: ev.text.as_deref(),
            unshifted,
            mods: self.mods,
        };
        let k = input::key_input(&raw);
        if ev.state == ElementState::Pressed && self.cfg.selection_clear_on_typing && !input::is_modifier(code) {
            self.clear_selection();
        }
        if self.desk_raw_key(&raw) {
            return;
        }
        if self.view_blocks(ev.state == ElementState::Pressed && !input::is_modifier(code)) {
            return;
        }
        log_key(&k);
        self.handle().key(Origin::Human, k);
    }

    fn palette_key(&mut self, ev: &KeyEvent, chord: &Chord) {
        let Some(p) = self.palette.as_mut() else { return };
        let plain = !chord.ctrl && !chord.alt && !chord.sup;
        match chord.key.as_str() {
            "escape" => self.palette = None,
            "enter" if p.task_step() || p.note_step() || p.host_step() => {}
            "tab" if p.toggle_incident() => {}
            "enter" => {
                let pick = p.current();
                self.palette = None;
                match pick {
                    Some(Pick::MessageHost(i, stop)) => {
                        if let Some(h) = self.message_hosts.get(i).cloned() {
                            match self.client.set_receive_host(&h, !stop) {
                                Ok(()) if stop => {
                                    self.show_hint(format!("messages from {h} stopped; waiting ones withdrawn"))
                                }
                                Ok(()) => self.show_hint(format!("messages from {h} are received again")),
                                Err(e) => self.show_hint(format!("not changed: {e}")),
                            }
                        }
                        self.recompose();
                    }
                    Some(Pick::View(i)) => self.panel_pick(i),
                    Some(Pick::Agent(i)) => {
                        if let Some(&t) = self.agent_pick.get(i) {
                            if t < self.tabs.len() {
                                self.select(t);
                            }
                        }
                        self.recompose();
                    }
                    Some(Pick::Dispatch(i)) => {
                        let note = match self.dispatch_pick.get(i).cloned() {
                            Some(h) => {
                                let saved = crate::dispatchstate::change(|s| s.lift(&h));
                                crate::dispatchstate::lift_note(crate::hosts::short(&h), &saved)
                            }
                            None => "no host chosen".to_string(),
                        };
                        self.recompose();
                        self.show_hint(note);
                        return;
                    }
                    Some(Pick::Action(Action::CloseTab)) => {
                        self.recompose();
                        self.request_close(CloseVia::Palette);
                        return;
                    }
                    Some(Pick::Action(a)) => {
                        self.recompose();
                        self.run(a, Origin::Program);
                        return;
                    }
                    Some(p @ Pick::NameConversation(..)) => {
                        app_sessions::pick_name(self, &p);
                        return;
                    }
                    Some(Pick::Rename(name)) => {
                        let clean: String = name.chars().filter(|c| !c.is_control()).collect();
                        let clean: String = clean.trim().chars().take(64).collect();
                        let auto = clean.is_empty();
                        let own = (!auto).then_some(clean);
                        crate::tabnames::set(&self.tabs[self.active].session.id, own.as_deref());
                        self.tabs[self.active].custom_name = own;
                        log::info!(
                            "tab {} renamed ({})",
                            self.active + 1,
                            if auto { "automatic name" } else { "own name" }
                        );
                        self.save_last();
                        self.update_title();
                        self.show_hint(if auto { "automatic tab name".into() } else { "tab renamed".into() });
                        return;
                    }
                    Some(Pick::Answer(session, text)) => {
                        let r = if text.trim().is_empty() {
                            Ok(Err("an empty answer is not sent".to_string()))
                        } else {
                            self.client.send_message(None, "", Some(&session), false, &text)
                        };
                        let note = match r {
                            Ok(Ok(id)) => {
                                self.open_asks.remove(&session);
                                log::info!("answer {id} to the question of session {session}");
                                "answer sent".to_string()
                            }
                            Ok(Err(e)) => format!("not sent: {e}"),
                            Err(e) => format!("not sent: {e}"),
                        };
                        self.recompose();
                        self.show_hint(note);
                        return;
                    }
                    Some(Pick::HostTask(host, title)) => {
                        self.recompose();
                        let args = ["task", "new", "--host", host.as_str(), "--title", title.as_str()];
                        let spec = TabSpec {
                            program: crate::asks::tab_program(),
                            args: args.iter().map(|a| a.to_string()).collect(),
                            ..TabSpec::default()
                        };
                        log::info!("remote {}: task new offered in a new tab", crate::hosts::short(&host));
                        if let Err(e) = self.open_spec(spec) {
                            self.show_hint(format!("not started: {e}"));
                        }
                        return;
                    }
                    Some(Pick::NewTask(draft, place)) => {
                        self.recompose();
                        self.start_task(&draft, &place);
                        return;
                    }
                    Some(Pick::Note(text, group, incident)) => {
                        self.save_note(text, group, incident);
                        self.recompose();
                        return;
                    }
                    Some(Pick::Group(id, group)) => {
                        self.move_lesson(&id, &group);
                        self.recompose();
                        return;
                    }
                    Some(Pick::Message(text)) => {
                        let id = self.tab().task.as_ref().map(|(id, _)| id.clone()).unwrap_or_default();
                        let t = self.tab();
                        let r = orch::send(&t.session.handle, t.claude.as_deref(), &text);
                        match r {
                            Ok(()) => {
                                log::info!(
                                    "orchestrator: message to worker {id} sent ({} chars)",
                                    text.chars().count()
                                );
                                self.show_hint(format!("sent to worker {id}"));
                            }
                            Err(h) => {
                                log::info!("orchestrator: message to worker {id} held: {h:?}");
                                self.show_hint(format!("not sent: {}", h.reason()));
                            }
                        }
                        return;
                    }
                    Some(Pick::Task(i)) => {
                        if let Some(t) = self.tasks.get(i).cloned() {
                            let open = self
                                .tabs
                                .iter()
                                .any(|x| x.exited.is_none() && x.task.as_ref().is_some_and(|(id, _)| *id == t.id));
                            if open {
                                self.show_hint(format!("close worker {} first", t.id));
                                return;
                            }
                            match tasks::remove(&tasks::dir(), &t) {
                                Ok(()) => {
                                    log::info!("orchestrator: worktree of task {} removed", t.id);
                                    self.tasks = self.local_tasks();
                                    self.show_hint(format!("worktree of {} removed; branch {} kept", t.id, t.branch));
                                }
                                Err(e) => self.show_hint(format!("not removed: {e}")),
                            }
                            return;
                        }
                    }
                    Some(Pick::Closed(i)) => {
                        if let Some(t) = self.closed.get(i).cloned() {
                            let n = self.open_saved(std::slice::from_ref(&t));
                            if n == 1 {
                                if let Err(e) = tabsets::remove_closed(&tabsets::dir(), &t) {
                                    log::warn!("tab set closed: {e}");
                                }
                            } else {
                                self.show_hint("not reopened: its conversation is open or its folder is gone".into());
                                return;
                            }
                        }
                    }
                    None => {}
                }
            }
            "up" => p.move_by(-1),
            "down" | "tab" => p.move_by(1),
            "backspace" => {
                p.query.pop();
                p.selected = 0;
            }
            _ if plain => {
                if let Some(t) = ev.text.as_deref().filter(|t| !t.chars().any(char::is_control)) {
                    p.query.push_str(t);
                    p.selected = 0;
                }
            }
            _ => {
                if self.keys.action(chord) == Some(Action::CommandPalette) {
                    self.palette = None;
                }
            }
        }
        self.recompose();
    }

    fn ime(&mut self, ime: Ime) {
        log_ime(&ime);
        match ime {
            Ime::Enabled => {}
            Ime::Preedit(text, cursor) => {
                self.preedit =
                    if text.is_empty() { None } else { Some(Preedit { text, cursor: preedit_cursor(cursor) }) };
            }
            Ime::Commit(text) => {
                if self.cfg.selection_clear_on_typing {
                    self.clear_selection();
                }
                self.preedit = None;
                if self.settings_panel.is_some() {
                    self.settings_text(&text);
                } else if let Some(p) = self.palette.as_mut() {
                    p.query.push_str(&text);
                    p.selected = 0;
                    self.recompose();
                } else if self.transfer_text(&text)
                    || self.git_text(&text)
                    || self.diff_keys()
                    || self.sidebar_keys()
                    || self.desk_commit(&text)
                {
                } else if !text.is_empty()
                    && self.tab().exited.is_none()
                    && !self.focused_empty()
                    && !self.view_blocks(true)
                {
                    self.handle().key(Origin::Human, KeyInput::press(Key::Unidentified).with_text(text));
                }
            }
            Ime::Disabled => self.preedit = None,
        }
        self.mark_cursor_row();
        self.redraw();
    }

    fn mark_cursor_row(&mut self) {
        if let Some(c) = self.composed.as_ref().and_then(|s| s.cursor) {
            if let Some(d) = self.dirty.get_mut(c.y as usize) {
                *d = true;
            }
        }
    }

    fn redraw(&mut self) {
        self.asked_redraw = true;
        self.window.request_redraw();
    }

    fn draw(&mut self) {
        if !std::mem::take(&mut self.asked_redraw) {
            self.full = true;
        }
        let Some(snap) = self.composed.as_ref() else { return };
        if self.dirty.len() != snap.rows as usize {
            self.dirty = vec![true; snap.rows as usize];
        }
        let places = self.desk_places();
        let placed: Vec<app_desktop::Placed> = places
            .iter()
            .filter_map(|(i, rect)| {
                let d = self.tabs[*i].desktop.as_ref()?;
                Some(app_desktop::Placed {
                    desk: d.handle.as_ref()?,
                    rect: *rect,
                    dirty: d.dirty(),
                    full: d.full() || !d.shown(),
                })
            })
            .collect();
        let drawn: Vec<usize> = places.iter().map(|(i, _)| *i).collect();
        let t0 = Instant::now();
        app_desktop::nest(&placed, vec![], &mut |images| {
            let scene = Scene {
                snap,
                dirty: &self.dirty,
                full: self.full,
                focused: self.focused,
                preedit: self.preedit.as_ref(),
                hover_link: self.link_hover.as_deref(),
                images,
            };
            if let Err(e) = self.renderer.render(&scene) {
                log::error!("render: {e}");
            }
        });
        drop(placed);
        let shown_seq = snap.seq;
        self.desk_after_draw(&drawn);
        let took = t0.elapsed();
        log::trace!("frame drawn in {} us (full {})", took.as_micros(), self.full);
        if let Some((at, _)) = self.key_at.filter(|(_, seq)| shown_seq > *seq) {
            self.key_at = None;
            let us = at.elapsed().as_micros();
            let split = self.split.drawn(took, Duration::from_micros(us as u64));
            if us < 1_000_000 {
                log::trace!("key to present {us} us");
                if let Some(line) = split {
                    log::trace!("{line}");
                }
            }
        }
        if took > Duration::from_millis(16)
            && self.last_slow_draw.is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
        {
            self.last_slow_draw = Some(Instant::now());
            self.client.reporter().friction(
                "slow_draw",
                &[
                    ("ms", format!("{:.1}", took.as_secs_f64() * 1000.0)),
                    ("full", self.full.to_string()),
                    ("grid", format!("{}x{}", self.grid.cols, self.grid.rows)),
                ],
            );
        }
        self.full = false;
        self.dirty.iter_mut().for_each(|d| *d = false);
    }

    fn resized(&mut self, size: PhysicalSize<u32>) {
        self.renderer.resize(size.width, size.height);
        let held = self.layout.holds(self.size.width, self.size.height, self.grid);
        self.size = size;
        self.full = true;
        self.ime_at = None;
        self.panel_prog_window();
        if size.width == 0 || size.height == 0 {
            self.recompose();
            return;
        }
        let grid = self.layout.grid(size.width, size.height);
        if grid != self.grid {
            log::debug!("resize {}x{} px -> grid {}x{}", size.width, size.height, grid.cols, grid.rows);
            self.grid = grid;
            self.relayout();
        } else if held != self.layout.holds(size.width, size.height, grid) {
            self.recompose();
        }
        self.redraw();
    }

    fn tick(&mut self) -> Option<Instant> {
        let now = Instant::now();
        if self.pending_start.is_some() {
            match self.pending_since {
                Some(t) if now.duration_since(t) >= SCALE_WAIT => self.start_pending(),
                Some(t) => return Some(t + SCALE_WAIT),
                None => return None,
            }
        }
        if self.pending_close.as_ref().is_some_and(|(_, t)| now.duration_since(*t) >= CONFIRM) {
            self.pending_close = None;
        }
        let ended = self.end_tick(now);
        let unended = self.windows.unended.is_some();
        let over = self.hint.as_ref().is_some_and(|(_, t)| now.duration_since(*t) >= CONFIRM) && !self.hint_stays();
        if over || (unended && self.hint.is_none()) {
            self.hint = self.windows.unended.as_ref().map(|u| (u.hint.to_string(), now));
            self.recompose();
        }
        let relayout = self.settle_relayout(now);
        let geometry = self.geometry_tick(now);
        let update = self.update_tick(now);
        let sidebar = if self.daemon_lost { None } else { self.sidebar_tick(now) };
        let dock = if self.daemon_lost { None } else { self.dock_tick(now) };
        let procs = if self.daemon_lost { None } else { self.procs_tick(now) };
        let fleet = if self.daemon_lost { None } else { self.fleet_tick(now) };
        let beat = if self.daemon_lost { None } else { self.fleet_beat(now) };
        let paste = if self.daemon_lost { None } else { self.paste_tick(now) };
        let hint = self.hint.as_ref().filter(|_| !self.hint_stays()).map(|(_, t)| *t + CONFIRM);
        let select = self.select_tick(now);
        let links = self.links_tick(now);
        let balloon = self.balloon_tick(now);
        let desk = self.desk_tick(now);
        let strip = if self.daemon_lost { None } else { self.strip_tick(now) };
        let sudo = self.sudo_tick(now);
        [
            paste, hint, ended, relayout, geometry, update, sidebar, dock, procs, fleet, beat, select, links, strip,
            balloon, desk, sudo,
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

fn visible_kind(
    kind: Option<&crate::fgproc::ClaudeKind>,
    exited: Option<Option<u32>>,
    reporting: bool,
    plain: bool,
) -> Option<&crate::fgproc::ClaudeKind> {
    running_only(exited, kind).filter(|_| !reporting && !plain)
}

fn running_only<T>(exited: Option<Option<u32>>, of: Option<T>) -> Option<T> {
    of.filter(|_| exited.is_none())
}

fn attach_remote_on(
    client: &Client,
    id: &str,
    key: String,
    proxy: &EventLoopProxy<UserEvent>,
) -> Result<RemoteSession, String> {
    forward_events(attach_remote(client, id)?, key, proxy)
}

fn attach_local(client: &Client, id: &str) -> Result<RemoteSession, String> {
    let live = client.list_sessions().unwrap_or_default();
    let pid = live.iter().find(|s| s.id == id).and_then(|s| s.pid);
    client.attach(id, pid).map_err(|e| format!("attach: {e}"))
}

fn attach_remote(client: &Client, id: &str) -> Result<RemoteSession, String> {
    client.attach(id, None).map_err(|e| format!("attach: {e}"))
}

fn forward_events(
    session: RemoteSession,
    key: String,
    proxy: &EventLoopProxy<UserEvent>,
) -> Result<RemoteSession, String> {
    let events = session.events.clone();
    let proxy = proxy.clone();
    std::thread::Builder::new()
        .name("haetty-gui-events".into())
        .spawn(move || {
            for ev in events.iter() {
                if proxy.send_event(UserEvent::Session(key.clone(), ev)).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(session)
}

fn install_panic_report(r: haetty_proto::Reporter) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        r.friction("panic", &[("what", what), ("at", at)]);
        previous(info);
    }));
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn program_notice(
    before: Option<haetty_proto::wire::ProgramMark>,
    after: Option<haetty_proto::wire::ProgramMark>,
) -> Option<&'static str> {
    use haetty_proto::wire::{ProgramKind, ProgramSource, ProgramState};
    const START_MS: u64 = 5000;
    let after = after.filter(|m| m.program == ProgramKind::Agy)?;
    let was_working = before.is_some_and(|m| m.program == ProgramKind::Agy && m.state == ProgramState::Working);
    let ended = matches!(after.state, ProgramState::Done | ProgramState::Waiting | ProgramState::Error);
    let starting =
        before.is_some_and(|m| m.source == ProgramSource::Osc && after.since_ms.saturating_sub(m.since_ms) < START_MS);
    (was_working && ended && !starting).then_some("agy is waiting for you")
}

#[cfg(all(unix, not(target_os = "macos")))]
fn notify(n: &crate::balloon::Notice) {
    let r = std::process::Command::new("notify-send")
        .args(["--app-name", &haetty_proto::product::display_name(), "--expire-time", "8000"])
        .arg(&n.title)
        .arg(&n.body)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    match r {
        Ok(mut c) => {
            std::thread::spawn(move || c.wait());
        }
        Err(e) => log::debug!("notify-send: {e}"),
    }
}

pub(crate) struct UiState {
    pub shown: bool,
    pub width: Option<u16>,
    pub folded: Vec<crate::sidebar::Section>,
    pub strip_shown: bool,
    pub strip: crate::outer_layout::StripWidths,
    pub panel: Vec<(String, String)>,
}

pub(crate) fn load_ui_state() -> UiState {
    let text = std::fs::read_to_string(haetty_proto::paths::state_dir().join("ui")).unwrap_or_default();
    parse_ui_state(&text)
}

fn parse_ui_state(text: &str) -> UiState {
    let mut st = UiState {
        shown: true,
        width: None,
        folded: vec![],
        strip_shown: true,
        strip: crate::outer_layout::StripWidths::default(),
        panel: vec![],
    };
    for line in text.lines() {
        match line.split_once('=').map(|(k, v)| (k.trim(), v.trim())) {
            Some(("sidebar", v)) => st.shown = v != "hidden",
            Some(("sidebar-width", v)) => st.width = v.parse().ok().map(|w: u16| w.clamp(24, 80)),
            Some(("sidebar-folded", v)) => {
                st.folded = v.split(',').filter_map(crate::sidebar::Section::parse).collect()
            }
            Some(("git-strip", v)) => st.strip_shown = v != "hidden",
            Some(("git-strip-width", v)) => {
                if let Ok(w) = v.parse::<u16>() {
                    st.strip.narrow = crate::outer_layout::strip_narrow_width(w);
                }
            }
            Some(("git-strip-wide-width", v)) => {
                if let Ok(w) = v.parse::<u16>() {
                    st.strip.wide = crate::outer_layout::strip_wide_width(w);
                }
            }
            Some(("git-strip-select", v)) => st.strip.wide_on = v == "wide",
            Some((
                k @ (crate::panelview::UI_VIEW_KEY
                | crate::panelview::UI_ROWS_KEY
                | crate::panelview::UI_FOLD_KEY
                | crate::panelview::UI_CONFIRMED_KEY),
                v,
            )) => st.panel.push((k.to_string(), v.to_string())),
            _ => {}
        }
    }
    st
}

fn save_ui_state(st: &UiState) {
    let dir = haetty_proto::paths::state_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Err(e) = std::fs::write(dir.join("ui"), ui_state_text(st)) {
        log::warn!("ui state: {e}");
    }
}

fn ui_state_text(st: &UiState) -> String {
    let folded: Vec<&str> = st.folded.iter().map(|s| s.name()).collect();
    let mut text = format!(
        "# haetty window state\nsidebar = {}\nsidebar-folded = {}\n",
        if st.shown { "shown" } else { "hidden" },
        folded.join(",")
    );
    if let Some(w) = st.width {
        text.push_str(&format!("sidebar-width = {w}\n"));
    }
    let base = crate::outer_layout::StripWidths::default();
    if !st.strip_shown {
        text.push_str("git-strip = hidden\n");
    }
    if st.strip.narrow != base.narrow {
        text.push_str(&format!("git-strip-width = {}\n", st.strip.narrow));
    }
    if st.strip.wide != base.wide {
        text.push_str(&format!("git-strip-wide-width = {}\n", st.strip.wide));
    }
    if st.strip.wide_on {
        text.push_str("git-strip-select = wide\n");
    }
    for (k, v) in &st.panel {
        text.push_str(&format!("{k} = {v}\n"));
    }
    text
}

pub(crate) use haetty_proto::paths::osc7_folder as osc7_path;

fn chord_of(ev: &KeyEvent, m: ModifiersState) -> Option<Chord> {
    let key = match ev.key_without_modifiers() {
        WKey::Character(s) => {
            let code = match ev.physical_key {
                PhysicalKey::Code(c) => Some(c),
                PhysicalKey::Unidentified(_) => None,
            };
            s.chars().map(|c| input::latin_letter(c, code)).collect::<String>().to_lowercase()
        }
        WKey::Named(n) => match n {
            NamedKey::Tab => "tab".into(),
            NamedKey::Enter => "enter".into(),
            NamedKey::Escape => "escape".into(),
            NamedKey::Backspace => "backspace".into(),
            NamedKey::Insert => "insert".into(),
            NamedKey::Delete => "delete".into(),
            NamedKey::PageUp => "pageup".into(),
            NamedKey::PageDown => "pagedown".into(),
            NamedKey::ArrowUp => "up".into(),
            NamedKey::ArrowDown => "down".into(),
            NamedKey::ArrowLeft => "left".into(),
            NamedKey::ArrowRight => "right".into(),
            NamedKey::Home => "home".into(),
            NamedKey::End => "end".into(),
            NamedKey::Space => "space".into(),
            other => format!("{other:?}").to_lowercase(),
        },
        _ => return None,
    };
    Some(Chord { ctrl: m.control_key(), shift: m.shift_key(), alt: m.alt_key(), sup: m.super_key(), key })
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        if let Err(e) = self.create(el) {
            crate::fatal(&e);
        }
    }

    fn new_events(&mut self, _el: &ActiveEventLoop, cause: StartCause) {
        if !log::log_enabled!(log::Level::Trace) {
            return;
        }
        let timer = match cause {
            StartCause::ResumeTimeReached { .. } => true,
            StartCause::WaitCancelled { .. } => false,
            StartCause::Init | StartCause::Poll => return,
        };
        let line = self.win.as_mut().and_then(|win| win.split.turn(timer, Instant::now()));
        if let Some(line) = line {
            log::trace!("{line}");
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(win) = self.win.as_mut() else { return };
        let mut next = None;
        if win.quit.is_none() {
            next = win.tick();
        }
        if let Some(code) = win.quit.take() {
            win.end_before_close();
            win.window_quits();
            win.panel_prog_end(crate::panelview::Situation::Quit);
            self.exit_code = code;
            win.transfers_end();
            el.exit();
            return;
        }
        el.set_control_flow(match next {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }

    fn exiting(&mut self, el: &ActiveEventLoop) {
        if let Some(win) = self.win.as_mut() {
            if cfg!(target_os = "macos") && !el.exiting() {
                log::info!("quit from the menu: the window closes first");
                close_window(win, el);
            }
            win.window.set_visible(false);
        }
    }

    fn user_event(&mut self, _el: &ActiveEventLoop, ev: UserEvent) {
        let Some(win) = self.win.as_mut() else { return };
        let (sid, ev) = match ev {
            UserEvent::Session(sid, ev) => (sid, ev),
            UserEvent::Update(u) => {
                win.updater.handle(u);
                win.recompose();
                return;
            }
            UserEvent::Sidebar(e) => {
                win.sidebar_event(e);
                return;
            }
            UserEvent::NotCopied(why) => {
                win.show_hint(why);
                return;
            }
            UserEvent::Copied { to, text, hint } => {
                win.put(to, text.0, hint);
                return;
            }
            UserEvent::Link(host, gen, r) => {
                win.link_done(&host, gen, r);
                return;
            }
            UserEvent::LinkSaid(host, gen, text, open) => {
                win.link_said(&host, gen, text.0, open);
                return;
            }
            UserEvent::Answer(host, a) => {
                win.answered(host, *a);
                return;
            }
            UserEvent::TabOpened => {
                app_remote::OPENINGS.take().into_iter().for_each(|o| win.tab_opened(o));
                return;
            }
            UserEvent::SessionLog(at, log) => {
                win.log_got(at, log);
                return;
            }
            UserEvent::HostSessions(host, list) => {
                win.host_sessions_got(host, list);
                return;
            }
            UserEvent::Git(ev) => {
                win.git_event(ev);
                return;
            }
            UserEvent::Transfer(ev) => {
                win.transfer_event(ev);
                return;
            }
            UserEvent::Desktop => {
                if win.desk_poll() {
                    win.recompose();
                }
                return;
            }
            UserEvent::Keychain(d) => {
                win.kc_done(d);
                return;
            }
            UserEvent::Sudo(e) => {
                win.sudo_event(e);
                return;
            }
            UserEvent::Strip(read) => {
                win.strip_got(read);
                return;
            }
            UserEvent::Panel(read) => {
                win.panel_got(read);
                return;
            }
            UserEvent::BashEdits(read) => {
                win.bash_got(read);
                return;
            }
            UserEvent::PanelFile(read) => {
                win.panel_file_got(read);
                return;
            }
            UserEvent::PanelProg(run, ev) => {
                win.panel_prog_got(run, ev);
                return;
            }
        };
        let Some(i) = win.tabs.iter().position(|t| t.key() == sid) else { return };
        match ev {
            SessionEvent::Wakeup => {
                let began = win.split.wakeup(i == win.active, Instant::now);
                win.refresh(&sid);
                win.split.refreshed(began, Instant::now);
            }
            SessionEvent::Title(_) => {}
            SessionEvent::Exited(status) => {
                if let Some(host) = win.tabs[i].remote.as_ref().map(|r| r.host.clone()) {
                    let gone = win.link_of(&host).and_then(|l| l.client.as_ref()).is_none_or(|c| c.is_lost());
                    if gone {
                        win.link_lost(&host);
                        return;
                    }
                }
                log::info!("tab {} ({sid}) exited: {status:?}", i + 1);
                if win.client.is_lost() {
                    if !win.daemon_lost {
                        log::error!(
                            "the daemon (pid {}) is gone; tab sets kept for the next start",
                            win.client.daemon_pid
                        );
                        win.save_last();
                        win.mark_ended();
                        win.daemon_lost = true;
                    }
                    win.tabs[i].exited = Some(None);
                    win.hint = Some((
                        "haetty's daemon stopped and its programs ended — start haetty again to reopen these tabs"
                            .into(),
                        Instant::now(),
                    ));
                    win.recompose();
                    return;
                }
                win.tabs[i].exited = Some(status.code);
                if win.tailscale_change.as_deref() == Some(sid.as_str()) {
                    win.tailscale_change_ended(i, status.code);
                }
                if win.tabs[i].dropped() {
                    log::info!("tab {} ({sid}): the connection dropped", i + 1);
                    win.recompose();
                } else if win.tabs.len() == 1 {
                    win.log_memory();
                    win.tabs[i].exited = Some(status.code);
                    win.close_tab(i);
                } else {
                    win.tabs[i].exited = Some(status.code);
                    win.recompose();
                }
            }
            SessionEvent::Error(e) => log::error!("session {sid}: {e}"),
            SessionEvent::Bell if !win.focused => {
                win.window.request_user_attention(Some(winit::window::UserAttentionType::Informational))
            }
            SessionEvent::Bell => {}
            SessionEvent::ClipboardWrite(text) => {
                log::debug!("clipboard write from application: {} bytes", text.len());
                win.clipboard.set(text);
            }
            SessionEvent::ProgramStatus(p) => {
                if win.program_status {
                    win.tabs[i].program_status = Some(p);
                }
                log::debug!("tab {} ({sid}): program status {}, mark {:?}", i + 1, p.state.name(), win.tabs[i].mark());
                win.recompose();
            }
            SessionEvent::Pwd(_)
            | SessionEvent::Notification { .. }
            | SessionEvent::Progress(_)
            | SessionEvent::Reply(_) => {}
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(win) = self.win.as_mut() else { return };
        let event = match event {
            WindowEvent::Resized(_) if cfg!(target_os = "macos") => WindowEvent::Resized(win.window.inner_size()),
            e => e,
        };
        if win.pending_start.is_some() && !matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
            match event {
                WindowEvent::CloseRequested => win.quit = Some(0),
                WindowEvent::RedrawRequested => {
                    win.draw();
                    win.pending_since.get_or_insert_with(Instant::now);
                }
                WindowEvent::Resized(size) => win.pending_resized(size),
                _ => {}
            }
            return;
        }
        match event {
            WindowEvent::CloseRequested => close_window(win, el),
            WindowEvent::CursorLeft { .. } => {
                if win.hover.take().is_some() {
                    win.recompose();
                }
                win.gear_away(true);
            }
            WindowEvent::DroppedFile(path) => win.transfer_dropped(path),
            WindowEvent::HoveredFile(_) => win.transfer_hovered(false),
            WindowEvent::HoveredFileCancelled => win.transfer_hovered(true),
            WindowEvent::RedrawRequested => win.draw(),
            WindowEvent::Resized(size) => {
                win.resized(size);
                win.geometry_changed();
            }
            WindowEvent::Moved(_) => win.geometry_changed(),
            WindowEvent::ScaleFactorChanged { scale_factor, mut inner_size_writer } => {
                let px = (win.cfg.font_size * 96.0 / 72.0 * scale_factor) as f32;
                win.renderer.set_font_px(px);
                let pad = padding_style(&win.cfg, scale_factor);
                win.renderer.set_padding(pad);
                win.layout = Layout { cell: win.renderer.cell_metrics(), padding: pad.min, balance: pad.balance };
                let keep =
                    if win.pending_start.is_some() || win.grid.cols == 0 { win.requested_grid } else { win.grid };
                let zoomed = cfg!(target_os = "macos") && win.window.is_maximized();
                let size = if zoomed {
                    let size = win.window.inner_size();
                    log::info!("scale {scale_factor}: maximized, window {}x{} px", size.width, size.height);
                    size
                } else {
                    let (w, h) = win.layout.window_size(keep.cols, keep.rows);
                    log::info!("scale {scale_factor}: keeping the {}x{} grid, window {w}x{h} px", keep.cols, keep.rows);
                    let size = PhysicalSize::new(w, h);
                    if let Err(e) = inner_size_writer.request_inner_size(size) {
                        log::debug!("window size {w}x{h}: {e}");
                    }
                    size
                };
                if win.pending_start.is_some() {
                    win.pending_resized(size);
                    win.start_pending();
                } else {
                    win.grid = GridSize::new(0, 0);
                    win.resized(size);
                }
                win.geometry_changed();
            }
            WindowEvent::ModifiersChanged(m) => win.mods = m.state(),
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => {
                if event.state == ElementState::Pressed && event.text.is_some() {
                    win.key_at = win.composed.as_ref().map(|s| (Instant::now(), s.seq));
                    let traced = log::log_enabled!(log::Level::Trace);
                    win.split.key(win.key_at.filter(|_| traced).map(|(at, _)| at));
                }
                win.keyboard(&event)
            }
            WindowEvent::Ime(ime) => win.ime(ime),
            WindowEvent::CursorMoved { position, .. } => {
                win.mouse = position;
                win.title_hover();
                let resizing = win.tab_resize_motion();
                if !resizing && win.drag_motion() {
                    return;
                }
                win.update_cursor();
                if resizing {
                    return;
                }
                win.update_link_hover();
                win.gear_pointer();
                win.desk_moved();
                if !win.strip_motion() && !win.panel_motion() && !win.select_motion() && win.mouse_tracking() {
                    win.mouse_event(MouseAction::Motion, win.held.first().copied());
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if win.desk_button(button, state) {
                    return;
                }
                let Some(b) = input::mouse_button(button) else { return };
                let action = match state {
                    ElementState::Pressed => {
                        win.forget_eaten();
                        if win.tab_resizing() || (b == MouseButton::Left && win.tab_resize_press()) {
                            return;
                        }
                        if b == MouseButton::Left && win.title_press() {
                            return;
                        }
                        if b == MouseButton::Left && win.gear_click() {
                            win.gear_press = true;
                            return;
                        }
                        if win.strip_press(b) {
                            return;
                        }
                        if win.panel_press(b) {
                            return;
                        }
                        if win.settings_panel.is_some() {
                            if b == MouseButton::Left {
                                let (col, row) = win.layout.cell_at(win.origin(), win.mouse.x, win.mouse.y, win.grid);
                                win.settings_click(col, row);
                            }
                            return;
                        }
                        if b == MouseButton::Left && win.sidebar_click() {
                            win.sidebar_press = true;
                            return;
                        }
                        if win.dock_hit() {
                            return;
                        }
                        if win.sidebar_focus {
                            win.sidebar_focus = false;
                            win.full = true;
                            win.recompose();
                        }
                        if win.pane_press(b) {
                            return;
                        }
                        if b == MouseButton::Left && win.mods.control_key() && win.link_click() {
                            win.link_press = true;
                            return;
                        }
                        if win.integrated && win.title_col().is_some() {
                            return;
                        }
                        if b == MouseButton::Left && !win.mods.shift_key() && win.inline_press() {
                            return;
                        }
                        if win.select_press(b) {
                            win.sel_middle |= b == MouseButton::Middle;
                            return;
                        }
                        win.held.retain(|x| *x != b);
                        win.held.push(b);
                        MouseAction::Press
                    }
                    ElementState::Released => {
                        use crate::mouse_route::{release, Armed, Release};
                        if win.drag_release(b) {
                            return;
                        }
                        if win.release_eaten(b) || win.strip_release() || win.panel_release() {
                            return;
                        }
                        let armed = Armed {
                            title_button: win.pressed_button.is_some(),
                            tab_resize: win.tab_resizing(),
                            link: win.link_press,
                            gear: win.gear_press,
                            sidebar: win.sidebar_press,
                            dragging: win.sel.as_ref().is_some_and(|s| s.dragging),
                            middle_selection: win.sel_middle,
                            program_held: win.held.contains(&b),
                        };
                        let route = release(b, armed, win.overlay());
                        if b == MouseButton::Left {
                            win.link_press = false;
                            win.gear_press = false;
                            win.sidebar_press = false;
                        }
                        match route {
                            Release::TitleButton => {
                                if win.title_release() {
                                    close_window(win, el);
                                }
                                return;
                            }
                            Release::TabResize => {
                                win.tab_resize_end();
                                return;
                            }
                            Release::DuringResize => return,
                            Release::Link | Release::Gear | Release::Sidebar => return,
                            Release::Selection => {
                                win.select_release();
                                return;
                            }
                            Release::MiddleSelection => {
                                win.sel_middle = false;
                                return;
                            }
                            Release::SettingsPanel => {
                                win.held.retain(|x| *x != b);
                                return;
                            }
                            Release::Program => {}
                        }
                        win.held.retain(|x| *x != b);
                        MouseAction::Release
                    }
                };
                if win.mouse_tracking() {
                    win.mouse_event(action, Some(b));
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if win.desk_wheel(delta) {
                    return;
                }
                let n = win.wheel.notches(delta, win.layout.cell.height);
                if n != 0 {
                    let (wheel_col, wheel_row) = win.pointer();
                    if wheel_row < win.top() || wheel_col < win.strip_cols() {
                        return;
                    }
                    if win.settings_panel.is_some() {
                        win.settings_wheel(n);
                        return;
                    }
                    if win.graph_wheel(n) || win.panel_wheel(n) {
                        return;
                    }
                    if win.wheel_to_diff() {
                        let page = win.diff_rows();
                        let (cols, pref, split) = (win.diff_cols(), win.diff_pref(), win.cfg.diff_split_cols);
                        if let Some(d) = win.diff.as_mut() {
                            let k = if n > 0 { "k" } else { "j" };
                            let layout = d.layout(cols, pref, split);
                            for _ in 0..(n.unsigned_abs() * 3) {
                                d.key(k, false, page, layout);
                            }
                        }
                        win.recompose();
                        return;
                    }
                    win.pane_wheel(n, delta);
                }
            }
            WindowEvent::Focused(f) => {
                log::debug!("focused {f}");
                win.focused = f;
                win.panel_prog_window();
                if !f {
                    win.forget_eaten();
                    win.drag_cancel();
                    if win.tab_resizing() {
                        win.tab_resize_end();
                    }
                }
                win.desk_input_sync();
                if !win.focused_empty() {
                    win.handle().focus(f);
                }
                if f {
                    win.balloon_clear();
                    win.seen();
                    win.reload_config(false);
                    win.strip_event();
                    win.panel_follow(true);
                    win.panel_text_trigger(crate::paneltext::Trigger::Focus);
                }
                win.mark_cursor_row();
                win.full = true;
                win.redraw();
            }
            WindowEvent::Occluded(hidden) => {
                log::debug!("occluded {hidden}");
                win.occluded = hidden;
                win.panel_prog_window();
                if !hidden {
                    win.full = true;
                    win.redraw();
                }
            }
            _ => {}
        }
        if let Some(win) = self.win.as_mut() {
            if let Some(previous) = win.restart_req.take() {
                let form = win.updater.form.clone();
                let daemon = win.client.daemon_pid;
                let (wait, ending) = win.restart_plan(previous.is_some());
                win.mark_ended();
                close_window(win, el);
                self.restart = Some(crate::updater::Restart { form, previous, daemon, wait, ending });
            }
        }
    }
}

fn log_key(k: &KeyInput) {
    if !log::log_enabled!(log::Level::Debug) {
        return;
    }
    let shortcut = k.mods.intersects(haetty_core::Mods::CTRL | haetty_core::Mods::ALT | haetty_core::Mods::SUPER);
    match &k.text {
        Some(t) if !shortcut => log::debug!("key <text> {:?} chars={}", k.action, t.chars().count()),
        _ if !shortcut && k.unshifted.is_some() => log::debug!("key <text> {:?}", k.action),
        _ => log::debug!("key {:?} {:?} mods={:?}", k.key, k.action, k.mods),
    }
}

fn log_ime(ime: &Ime) {
    match ime {
        Ime::Preedit(t, c) => log::debug!("ime preedit chars={} cursor={c:?}", t.chars().count()),
        Ime::Commit(t) => log::debug!("ime commit chars={}", t.chars().count()),
        other => log::debug!("ime {other:?}"),
    }
}

pub fn end_openings() {
    app_remote::OPENINGS.end(app_remote::OPENING_END);
}

fn close_window(win: &mut Win, el: &ActiveEventLoop) {
    win.log_memory();
    win.end_before_close();
    win.save_last();
    win.fleet_exit();
    win.transfers_end();
    win.panel_prog_end(crate::panelview::Situation::WindowClosed);
    win.shutting_down = true;
    win.close_all_tabs();
    el.exit()
}

fn padding_style(c: &crate::config::Config, scale: f64) -> PaddingStyle {
    PaddingStyle {
        min: ((c.window_padding_x * scale).round() as u32, (c.window_padding_y * scale).round() as u32),
        balance: c.padding_balance,
        color: c.padding_color,
        debug: haetty_proto::product::env_os("DEBUG_PADDING").is_some_and(|v| !v.is_empty() && v != "0"),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum KeyTo {
    Line,
    Ime,
    Rest,
}

fn key_to(pressed: bool, line: impl FnOnce() -> bool, ime: bool) -> KeyTo {
    if pressed && line() {
        KeyTo::Line
    } else if ime {
        KeyTo::Ime
    } else {
        KeyTo::Rest
    }
}

fn cursor_off_the_line(frame: &mut Snapshot, line_rows: u16) {
    let first = frame.rows.saturating_sub(line_rows);
    frame.cursor = frame.cursor.filter(|c| c.y < first);
}

fn preedit_cursor(cursor: Option<(usize, usize)>) -> Option<(usize, usize)> {
    match cursor {
        Some((0, 0)) if cfg!(windows) => None,
        c => c,
    }
}

fn same_file(a: &str, b: &str) -> bool {
    let fold = windows_shaped(a) || windows_shaped(b);
    let (a, b) = (a.replace('\\', "/"), b.replace('\\', "/"));
    if fold {
        a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

fn windows_shaped(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') || p.starts_with(r"\\")
}

fn absolute_anywhere(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with(['/', '\\']) || (windows_shaped(p) && matches!(b.get(2), Some(b'/' | b'\\')))
}

fn parent_anywhere(p: &str) -> Option<&str> {
    let i = if windows_shaped(p) { p.rfind(['/', '\\']) } else { p.rfind('/') }?;
    let root = p[..i].is_empty() || (i == 2 && windows_shaped(p));
    Some(if root { &p[..=i] } else { &p[..i] })
}

fn merged_list(own: &[diffview::DiffFile], mut list: Vec<diffview::DiffFile>) -> (Vec<diffview::DiffFile>, usize) {
    let Some(own) = own.first() else { return (list, 0) };
    match list.iter().position(|f| same_file(&f.path, &own.path)) {
        Some(i) => (list, i),
        None => {
            list.insert(0, own.clone());
            (list, 0)
        }
    }
}

fn step_index(cur: usize, n: usize, forward: bool) -> Option<usize> {
    (n > 1).then(|| if forward { (cur + 1) % n } else { (cur + n - 1) % n })
}

fn edit_arrived(old: Option<&ClaudeInfo>, new: Option<&ClaudeInfo>) -> Option<String> {
    let (old, new) = (old?, new?);
    (new.edits > old.edits).then(|| new.last_edit.as_ref().map(|m| m.path.clone())).flatten()
}

fn status_mark(p: Option<haetty_core::ProgramStatus>) -> Attention {
    use haetty_core::StatusState as S;
    match p.map(|p| p.state) {
        Some(S::Blocked) => Attention::Ask,
        Some(S::Done | S::Idle | S::Error) => Attention::Wait,
        Some(S::Working | S::Clear) | None => Attention::None,
    }
}

pub const DOCK_MIN_PROGRAM: u16 = 80;
const DOCK_EVERY: Duration = Duration::from_secs(3);

pub fn dock_width(window: u16, sidebar: u16, split: u16) -> Option<u16> {
    let avail = window.saturating_sub(sidebar);
    if avail < DOCK_MIN_PROGRAM + split {
        return None;
    }
    Some((avail / 2).max(split).min(avail - DOCK_MIN_PROGRAM))
}

fn dock_keys(focus: bool, asking: bool, attention: Attention) -> bool {
    focus && !asking && attention != Attention::Ask
}

fn after_edit_allowed(on: bool, asking: bool, attention: Attention, ui_busy: bool) -> bool {
    on && !asking && attention != Attention::Ask && !ui_busy
}

#[derive(Clone, Copy)]
struct DiffArea {
    height: usize,
    cols: usize,
    setting: diffview::DiffLayoutPref,
    split_cols: usize,
}

fn diff_key(
    d: &mut DiffView,
    key: &str,
    shift: bool,
    a: DiffArea,
    pref: &mut Option<diffview::DiffLayoutPref>,
) -> diffview::Key {
    let (height, split_cols) = (a.height, a.split_cols);
    let layout = d.layout(a.cols, pref.unwrap_or(a.setting), split_cols);
    match d.key(key, shift, height, layout) {
        diffview::Key::ToggleLayout => {
            let (next, p) = match layout {
                diffview::Layout::Split => (diffview::Layout::Stacked, diffview::DiffLayoutPref::Stacked),
                diffview::Layout::Stacked => (diffview::Layout::Split, diffview::DiffLayoutPref::Split),
            };
            *pref = Some(p);
            d.key("", false, height, next);
            diffview::Key::Stay
        }
        k => k,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_claude_in_a_tab_made_without_integration_gets_no_note_and_no_mark() {
        use super::visible_kind;
        use crate::fgproc::ClaudeKind;
        for k in [ClaudeKind::Outside, ClaudeKind::Integrated, ClaudeKind::Bare("mcp".into())] {
            assert_eq!(visible_kind(Some(&k), None, false, false), Some(&k), "an ordinary shell tab");
            assert_eq!(visible_kind(Some(&k), None, false, true), None, "a plain tab: the proxy was never in its PATH");
            assert_eq!(visible_kind(Some(&k), None, true, false), None, "claude's own reports win");
            assert_eq!(visible_kind(Some(&k), Some(Some(0)), false, false), None, "an ended tab");
        }
        assert_eq!(visible_kind(None, None, false, false), None);
    }

    #[test]
    fn an_ended_tab_has_no_process_to_look_at_and_keeps_no_claude_mark() {
        use super::running_only;
        assert_eq!(running_only(None, Some(4242)), Some(4242), "a running shell");
        for ended in [None, Some(0), Some(1)] {
            assert_eq!(running_only(Some(ended), Some(4242)), None, "the id may be another program's by now");
            assert_eq!(running_only(Some(ended), Some(true)), None, "what the last look saw ended with the tab");
        }
    }

    #[test]
    fn a_local_tab_knows_its_shells_process_and_a_remote_one_does_not() {
        use haetty_proto::paths::Endpoint;
        use haetty_proto::wire::CreateSpec;
        use haetty_proto::{Client, Role};
        use std::time::Duration;
        let dir = haetty_testkit::run_dir("tabpid");
        let endpoint = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
        drop(haetty_daemon::spawn(haetty_daemon::Config {
            endpoint: endpoint.clone(),
            state_dir: dir.join("state"),
            run_dir: dir.join("rt"),
            idle_exit: None,
            health_every: haetty_daemon::HEALTH_EVERY,
        }));
        let client = haetty_testkit::wait_for("the daemon", Duration::from_secs(10), || {
            Client::connect(&endpoint, Role::Control, "test").ok()
        });
        let shell = CreateSpec {
            program: haetty_testkit::platform::os("/bin/sh", "cmd.exe").into(),
            args: vec![],
            cwd: None,
            env: vec![],
            size: haetty_core::GridSize::new(80, 24).into(),
            scrollback_limit: 100_000,
            default_fg: [208, 208, 208],
            default_bg: [16, 16, 16],
            palette: vec![],
            cursor_color: None,
            claude_integration: false,
            shell_integration: false,
            ide_integration: false,
            engine: String::new(),
            program_status: false,
        };
        let ids = [client.create(shell.clone()).unwrap(), client.create(shell).unwrap()];
        let live = client.list_sessions().unwrap();
        for id in &ids {
            let known = live.iter().find(|s| s.id == *id).and_then(|s| s.pid);
            assert!(known.is_some(), "the daemon knows the shell's process");
            let remote = super::attach_remote(&client, id).unwrap();
            assert_eq!(remote.handle.pid(), None, "a process id of another machine is not looked up on this one");
            let local = super::attach_local(&client, id).unwrap();
            assert_eq!(local.handle.pid(), known, "the sidebar looks for a claude at this process");
        }
        for id in &ids {
            client.close(id).unwrap();
        }
    }

    #[test]
    fn only_an_agy_turn_that_ends_gives_the_agy_notice() {
        use super::program_notice;
        use haetty_proto::wire::{ProgramKind, ProgramMark, ProgramSource, ProgramState};
        let mark = |program, state| Some(ProgramMark { program, state, source: ProgramSource::Hooks, since_ms: 1 });
        let working = mark(ProgramKind::Agy, ProgramState::Working);
        for end in [ProgramState::Done, ProgramState::Waiting, ProgramState::Error] {
            assert_eq!(program_notice(working, mark(ProgramKind::Agy, end)), Some("agy is waiting for you"), "{end:?}");
        }
        assert_eq!(program_notice(None, mark(ProgramKind::Agy, ProgramState::Waiting)), None, "a start is no turn end");
        assert_eq!(program_notice(working, mark(ProgramKind::Agy, ProgramState::Working)), None);
        assert_eq!(program_notice(working, None), None, "a cleared mark gives no notice");
        let osc = |state, since_ms| {
            Some(ProgramMark { program: ProgramKind::Agy, state, source: ProgramSource::Osc, since_ms })
        };
        let (began, soon, later) =
            (osc(ProgramState::Working, 1), osc(ProgramState::Waiting, 2400), osc(ProgramState::Waiting, 5001));
        assert_eq!(program_notice(began, soon), None, "agy reports working for a moment when it starts");
        assert_eq!(program_notice(began, later), Some("agy is waiting for you"));
        let codex = mark(ProgramKind::Codex, ProgramState::Working);
        assert_eq!(program_notice(codex, mark(ProgramKind::Codex, ProgramState::Done)), None, "Codex: not approved");
        let oc = mark(ProgramKind::OpenCode, ProgramState::Working);
        assert_eq!(program_notice(oc, mark(ProgramKind::OpenCode, ProgramState::Done)), None, "OpenCode: not approved");
        assert_eq!(program_notice(codex, mark(ProgramKind::Agy, ProgramState::Done)), None, "another program's turn");
    }

    #[test]
    fn closing_ends_a_local_session_and_only_detaches_a_remote_one() {
        use super::{close_ends_session, detached_hint};
        assert!(close_ends_session(false));
        assert!(!close_ends_session(true));
        assert_eq!(detached_hint("pauli"), "detached · still runs on pauli");
    }

    #[test]
    fn end_session_on_host_leaves_a_view_tab_and_its_session_alone() {
        use super::ends_on_host;
        assert!(ends_on_host(true, false));
        assert!(!ends_on_host(true, true));
        assert!(!ends_on_host(false, false));
    }

    #[test]
    fn a_window_close_lays_out_no_tab_between_the_detaches() {
        use super::lays_out_after_close;
        assert!(lays_out_after_close(false));
        assert!(!lays_out_after_close(true));
    }

    #[test]
    fn only_a_running_local_tab_asks_for_the_second_close_key() {
        use super::close_asks_again;
        assert!(close_asks_again(true, false));
        assert!(!close_asks_again(false, false));
        assert!(!close_asks_again(true, true));
        assert!(!close_asks_again(false, true));
    }

    #[test]
    fn the_strip_state_is_kept_in_the_ui_file_and_a_file_without_it_stays_as_it_was() {
        use super::{parse_ui_state, ui_state_text};
        use crate::outer_layout::StripWidths;
        let plain = parse_ui_state("sidebar = shown\nsidebar-folded = \n");
        assert!(plain.strip_shown && plain.strip == StripWidths::default());
        assert_eq!(
            ui_state_text(&plain),
            "# haetty window state\nsidebar = shown\nsidebar-folded = \n",
            "nothing of the strip is written while it is as the defaults say"
        );
        let mut st = parse_ui_state("");
        st.strip_shown = false;
        st.strip.drag_to(26);
        st.strip.drag_to(15);
        st.strip.select_wide();
        let text = ui_state_text(&st);
        assert!(text.contains("git-strip = hidden\n"), "{text}");
        assert!(text.contains("git-strip-width = 15\n") && text.contains("git-strip-wide-width = 26\n"), "{text}");
        assert!(text.contains("git-strip-select = wide\n"), "{text}");
        let back = parse_ui_state(&text);
        assert_eq!((back.strip_shown, back.strip), (false, st.strip));
        let wild = parse_ui_state("git-strip-width = 2\ngit-strip-wide-width = 900\ngit-strip-select = narrow\n");
        assert_eq!(wild.strip, StripWidths { narrow: 8, wide: 60, wide_on: false });
        let junk = parse_ui_state("git-strip-width = x\ngit-strip-wide-width = \n");
        assert_eq!(junk.strip, StripWidths::default());
    }

    #[test]
    fn the_confirmed_commands_are_kept_in_the_ui_file_as_hashes_and_read_back() {
        use super::{parse_ui_state, ui_state_text};
        let hash = "a".repeat(64);
        let st = parse_ui_state(&format!("sidebar-panel-confirmed = {hash}\nsidebar-panel-view = video\n"));
        assert_eq!(st.panel.len(), 2, "{:?}", st.panel);
        let text = ui_state_text(&st);
        assert!(text.contains(&format!("sidebar-panel-confirmed = {hash}\n")), "{text}");
        assert_eq!(parse_ui_state(&text).panel, st.panel);
    }

    #[test]
    fn close_hint_names_what_the_person_can_do_from_where_they_started() {
        use super::{close_hint, CloseVia};
        assert_eq!(close_hint(CloseVia::Key, Some("Ctrl+Shift+W")), "Ctrl+Shift+W again closes this tab");
        assert_eq!(
            close_hint(CloseVia::Palette, Some("Ctrl+Shift+W")),
            "Close tab again, or Ctrl+Shift+W, closes this tab"
        );
        assert_eq!(close_hint(CloseVia::Palette, None), "Close tab again closes this tab");
        assert_eq!(close_hint(CloseVia::Key, None), "Close tab again closes this tab");
    }

    #[test]
    fn a_docked_panel_has_the_keys_only_when_focused_and_never_while_a_question_is_asked() {
        use super::dock_keys;
        use haetty_proto::wire::Attention;
        for att in [Attention::None, Attention::Wait, Attention::Ask] {
            for asking in [false, true] {
                assert!(!dock_keys(false, asking, att), "unfocused: the program's ({att:?}, {asking})");
                let want = !asking && att != Attention::Ask;
                assert_eq!(dock_keys(true, asking, att), want, "focused, {att:?}, asking {asking}");
            }
        }
    }

    #[test]
    fn the_window_is_hidden_when_its_loop_ends() {
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let src = src.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
        let body = src.split("    fn exiting(").nth(1).and_then(|s| s.split("\n    }\n").next()).unwrap_or_default();
        assert!(body.contains("window.set_visible(false)"), "a dropped window stays until the process ends: {body}");
    }

    #[test]
    fn the_focus_rule_only_reads_attention() {
        let src = haetty_testkit::source::product(include_str!("app.rs"));
        let f = &src[src.find("    fn diff_keys(&mut self) -> bool {").unwrap()..];
        let f = &f[..f.find("\n    }\n").unwrap()];
        for forbidden in
            ["set_attention", "clear_attention", "ClearAttention", "input_held", "hold", ".key(", ".write("]
        {
            assert!(!f.contains(forbidden), "diff_keys must only read: {forbidden}");
        }
    }

    #[test]
    fn the_dock_fits_by_the_table_of_design_17() {
        use super::{dock_width, DOCK_MIN_PROGRAM};
        assert_eq!(dock_width(120, 0, 100), None, "up to 120 columns: the overlay");
        assert_eq!(dock_width(221, 42, 100), None, "121 to 221 with the sidebar: the program would fall under 80");
        assert_eq!(dock_width(222, 42, 100), Some(100), "222 with the sidebar: 100 for the panel, 80 for the program");
        assert_eq!(dock_width(180, 0, 100), Some(100), "180 with the sidebar hidden");
        assert_eq!(dock_width(179, 0, 100), None);
        assert_eq!(dock_width(300, 42, 100), Some(129), "wider: half of what the sidebar leaves");
        assert_eq!(dock_width(400, 0, 100), Some(200));
        assert_eq!(dock_width(160, 0, 60), Some(80), "a smaller diff-split-cols docks earlier");
        assert_eq!(dock_width(139, 0, 60), None);
        for w in 0..=500u16 {
            for side in [0u16, 42] {
                if let Some(d) = dock_width(w, side, 100) {
                    assert!(d >= 100 && w - side - d >= DOCK_MIN_PROGRAM, "{w} {side} {d}");
                }
            }
        }
    }

    #[test]
    fn a_running_tab_closes_only_on_a_second_action_of_the_same_tab_within_the_window() {
        use super::{close_confirmed, CONFIRM};
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let pending = ("s1".to_string(), t0);
        assert!(!close_confirmed(None, "s1", t0), "a first action never confirms");
        assert!(close_confirmed(Some(&pending), "s1", t0 + Duration::from_secs(1)));
        assert!(!close_confirmed(Some(&pending), "s2", t0 + Duration::from_secs(1)), "another tab");
        assert!(!close_confirmed(Some(&pending), "s1", t0 + CONFIRM), "after the window");
    }

    #[test]
    fn grid_kept_across_scales() {
        use super::{padding_style, GridSize, Layout};
        use crate::font::Fonts;
        use crate::render::paint::Painter;
        let Ok(fonts) = Fonts::load(None) else { return };
        let mut painter = Painter::new(fonts, 1.0);
        let c = crate::config::Config::default();
        let layout_at = |p: &mut Painter, s: f64| {
            p.set_px((11.0 * 96.0 / 72.0 * s) as f32);
            let pad = padding_style(&c, s);
            Layout { cell: p.cell_metrics(), padding: pad.min, balance: pad.balance }
        };
        let want = GridSize::new(80, 24);
        let first = layout_at(&mut painter, 1.0);
        let (w0, h0) = first.window_size(want.cols, want.rows);
        for s in [1.0, 1.25, 1.5, 2.0] {
            let l = layout_at(&mut painter, s);
            let (w, h) = l.window_size(want.cols, want.rows);
            let g = l.grid(w, h);
            assert_eq!((g.cols, g.rows), (80, 24), "scale {s}: {w}x{h} px");
            assert_eq!(
                (w, h),
                (80 * l.cell.width + 2 * l.padding.0, 24 * l.cell.height + 2 * l.padding.1),
                "scale {s}"
            );
            if s > 1.0 {
                let old = l.grid(w0, h0);
                assert!(
                    (old.cols, old.rows) != (80, 24),
                    "scale {s}: the old way kept {w0}x{h0} px = {}x{}",
                    old.cols,
                    old.rows
                );
            }
        }
    }

    use super::{
        absolute_anywhere, after_edit_allowed, diff_key, edit_arrived, merged_list, parent_anywhere, same_file,
        status_mark, step_index,
    };
    use crate::diffview::{DiffFile, DiffLayoutPref, DiffView, Key as DKey, Layout as DLayout};
    use haetty_proto::wire::{Attention, ClaudeInfo, EditMeta, EditView, Secret, SnapStatus};

    fn fake(path: &str, before: &str, after: &str) -> DiffView {
        let e = EditView {
            meta: EditMeta { path: path.into(), agent: "main".into(), at_ms: 0, added: 1, removed: 1, diffable: true },
            status: SnapStatus::Copied,
            before: Secret(before.into()),
            after: Secret(after.into()),
        };
        DiffView::new(Some(&e))
    }

    fn file(p: &str) -> DiffFile {
        DiffFile { path: p.into(), added: 1, removed: 0 }
    }

    fn info(edits: u32, path: &str) -> ClaudeInfo {
        ClaudeInfo {
            edits,
            last_edit: Some(EditMeta {
                path: path.into(),
                agent: "main".into(),
                at_ms: 0,
                added: 1,
                removed: 0,
                diffable: true,
            }),
            ..Default::default()
        }
    }

    fn area(height: usize, cols: usize, setting: DiffLayoutPref) -> super::DiffArea {
        super::DiffArea { height, cols, setting, split_cols: 100 }
    }

    #[test]
    fn diff_keys_with_a_fake_view() {
        let long: String = (0..300).map(|i| format!("{i}\n")).collect();
        let changed = long.replace("\n30\n", "\nX\n").replace("\n250\n", "\nY\n");
        let mut v = fake("/p/a.rs", &long, &changed);
        let mut pref = None;
        let key = |v: &mut DiffView, k: &str, pref: &mut Option<DiffLayoutPref>| {
            diff_key(v, k, false, area(6, 120, DiffLayoutPref::Auto), pref)
        };
        assert_eq!(key(&mut v, "n", &mut pref), DKey::NextFile);
        assert_eq!(key(&mut v, "p", &mut pref), DKey::PrevFile);
        assert_eq!(key(&mut v, "m", &mut pref), DKey::Next);
        assert_eq!(key(&mut v, "r", &mut pref), DKey::Refresh);
        assert_eq!(key(&mut v, "escape", &mut pref), DKey::Close);
        assert_eq!(key(&mut v, "q", &mut pref), DKey::Close);
        assert_eq!(key(&mut v, "]", &mut pref), DKey::Stay);
        let first = v.scroll;
        assert!(first > 0);
        assert_eq!(key(&mut v, "[", &mut pref), DKey::Stay);
        assert!(v.scroll < first);
        assert_eq!(key(&mut v, "]", &mut pref), DKey::Stay);
        assert_eq!(v.scroll, first);
        assert_eq!(pref, None);
        assert_eq!(v.layout(120, DiffLayoutPref::Auto, 100), DLayout::Split);
        assert_eq!(key(&mut v, "v", &mut pref), DKey::Stay);
        assert_eq!(pref, Some(DiffLayoutPref::Stacked));
        assert_eq!(key(&mut v, "v", &mut pref), DKey::Stay);
        assert_eq!(pref, Some(DiffLayoutPref::Split));
    }

    #[test]
    fn layout_override_beats_the_setting_until_the_next_overlay() {
        let mut v = fake("/p/a.rs", "a\n", "b\n");
        let mut pref = None;
        diff_key(&mut v, "v", false, area(12, 80, DiffLayoutPref::Auto), &mut pref);
        assert_eq!(pref, Some(DiffLayoutPref::Split));
        assert_eq!(v.layout(80, pref.unwrap(), 100), DLayout::Split);
        let mut fresh = None;
        diff_key(&mut v, "v", false, area(12, 200, DiffLayoutPref::Stacked), &mut fresh);
        assert_eq!(fresh, Some(DiffLayoutPref::Split));
    }

    #[test]
    fn file_list_and_stepping() {
        assert_eq!(step_index(0, 3, true), Some(1));
        assert_eq!(step_index(2, 3, true), Some(0));
        assert_eq!(step_index(0, 3, false), Some(2));
        assert_eq!(step_index(0, 1, true), None);
        assert_eq!(step_index(0, 0, false), None);
        assert!(same_file("/r/a.rs", "/r/a.rs"));
        assert!(same_file("C:\\r\\a.rs", "C:/r/a.rs"));
        assert!(same_file(r"c:\Users\x\A.rs", "C:/Users/x/a.rs"), "a Windows path's case never counts");
        assert!(!same_file("/r/A.rs", "/r/a.rs"), "a Unix path's case counts, on a Windows window too");
        assert!(!same_file("/r/src/a.rs", "src/a.rs"), "full paths only");
        assert!(!same_file("/wt1/src/a.rs", "/wt2/src/a.rs"), "the same tail in another worktree is another file");
        assert!(!same_file("/r/xa.rs", "a.rs"));
        for p in ["/w/a.rs", r"C:\w\a.rs", "C:/w/a.rs", r"c:\w", r"\\host\share\a.rs"] {
            assert!(absolute_anywhere(p), "{p}");
        }
        for p in ["a.rs", r"src\a.rs", "C:a.rs", "", "C:"] {
            assert!(!absolute_anywhere(p), "{p}");
        }
        assert_eq!(parent_anywhere(r"C:\proj\src\a.rs"), Some(r"C:\proj\src"));
        assert_eq!(parent_anywhere("C:/proj/a.rs"), Some("C:/proj"));
        assert_eq!(parent_anywhere(r"C:\proj\sub/a.rs"), Some(r"C:\proj\sub"));
        assert_eq!(parent_anywhere("/w/proj/a.rs"), Some("/w/proj"));
        assert_eq!(parent_anywhere(r"C:\a.rs"), Some(r"C:\"));
        assert_eq!(parent_anywhere("/a.rs"), Some("/"));
        assert_eq!(parent_anywhere("a.rs"), None);
        assert_eq!(parent_anywhere(r"/w/back\slash.rs"), Some("/w"), "a Unix name may hold a backslash");
        let list = vec![file("/r/b.rs"), file("/r/src/a.rs")];
        let (l, at) = merged_list(&[file("/r/src/a.rs")], list.clone());
        assert_eq!((l.len(), at), (2, 1));
        let (l, at) = merged_list(&[file("c.rs")], list.clone());
        assert_eq!((l.len(), at, l[0].path.as_str()), (3, 0, "c.rs"));
        assert_eq!(merged_list(&[], list).1, 0);
    }

    #[test]
    fn after_edit_wiring_decisions() {
        let (a, b) = (info(1, "/r/a.rs"), info(2, "/r/b.rs"));
        assert_eq!(edit_arrived(Some(&a), Some(&b)).as_deref(), Some("/r/b.rs"));
        assert_eq!(edit_arrived(Some(&b), Some(&b)), None);
        assert_eq!(edit_arrived(None, Some(&b)), None);
        assert_eq!(edit_arrived(Some(&a), None), None);
        assert!(after_edit_allowed(true, false, Attention::None, false));
        assert!(after_edit_allowed(true, false, Attention::Wait, false));
        assert!(!after_edit_allowed(false, false, Attention::None, false));
        assert!(!after_edit_allowed(true, true, Attention::None, false));
        assert!(!after_edit_allowed(true, false, Attention::Ask, false));
    }

    #[test]
    fn an_osc_7501_record_is_a_mark_only() {
        use haetty_core::{ProgramStatus, StatusKind, StatusState};
        let p = |state, kind| Some(ProgramStatus { state, kind, app: None });
        assert_eq!(status_mark(None), Attention::None);
        assert_eq!(status_mark(p(StatusState::Blocked, Some(StatusKind::Permission))), Attention::Ask);
        assert_eq!(status_mark(p(StatusState::Done, None)), Attention::Wait);
        assert_eq!(status_mark(p(StatusState::Idle, None)), Attention::Wait);
        assert_eq!(status_mark(p(StatusState::Error, None)), Attention::Wait);
        assert_eq!(status_mark(p(StatusState::Working, None)), Attention::None);
        assert_eq!(status_mark(p(StatusState::Clear, None)), Attention::None);
        let src = haetty_testkit::source::product(include_str!("app.rs"));
        let asking = &src[src.find("    fn asking(&self) -> bool {").unwrap()..];
        let asking = &asking[..asking.find("\n    }\n").unwrap()];
        assert!(!asking.contains("program_status"), "the input hold never reads a program's record");
        assert!(!asking.contains("program_mark"), "the input hold never reads a program's state either");
        assert!(!after_edit_allowed(true, false, Attention::None, true));
    }

    #[test]
    fn the_sudo_line_sees_a_key_before_the_ime_keeps_it() {
        use super::{key_to, KeyTo};
        let go = |pressed: bool, line_takes_it: bool, ime: bool| {
            let mut asked = 0;
            let to = key_to(
                pressed,
                || {
                    asked += 1;
                    line_takes_it
                },
                ime,
            );
            (to, asked)
        };
        assert_eq!(go(true, true, true), (KeyTo::Line, 1), "Esc in the middle of a syllable refuses a waiting request");
        assert_eq!(go(true, true, false), (KeyTo::Line, 1));
        assert_eq!(go(true, false, true), (KeyTo::Ime, 1), "a finished line hears of the key, the IME keeps it");
        assert_eq!(go(true, false, false), (KeyTo::Rest, 1));
        assert_eq!(go(false, true, false), (KeyTo::Rest, 0), "a release refuses nothing");
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let keyboard = &src[src.find("    fn keyboard(&mut self, ev: &KeyEvent) {").unwrap()..];
        let keyboard = &keyboard[..keyboard.find("\n    }\n").unwrap()];
        let at = keyboard.find("match key_to(pressed, || self.sudo_key(code, plain_escape), ime) {").unwrap();
        let before = &keyboard[..at];
        assert_eq!(before.matches("return;").count(), 1, "only a held-down Esc that was taken already ends before it");
        let sudo = include_str!("app_sudo.rs");
        let none =
            "if self.sudo.desk.session().is_none() || !self.sudo.painted || modifier {\n            return false;";
        assert!(sudo.replace("\r\n", "\n").contains(none), "without a line on the screen the order is the IME's");
    }

    #[test]
    fn no_cursor_and_no_syllable_being_composed_is_drawn_on_a_row_of_the_sudo_line() {
        let shown = |y: u16, line_rows: u16| {
            let cursor = Some(haetty_core::Cursor { x: 3, y, shape: haetty_core::CursorShape::Block, blinking: false });
            let mut f = haetty_core::Snapshot { cols: 80, rows: 24, cursor, ..Default::default() };
            super::cursor_off_the_line(&mut f, line_rows);
            f.cursor.map(|c| (c.x, c.y))
        };
        assert_eq!([shown(23, 1), shown(22, 2), shown(23, 2)], [None; 3], "on a row of the line");
        assert_eq!([shown(23, 0), shown(22, 1), shown(21, 2)], [Some((3, 23)), Some((3, 22)), Some((3, 21))]);
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let hook =
            "self.sudo_rows = self.sudo_paint(&mut next);\n        cursor_off_the_line(&mut next, self.sudo_rows);";
        let at = src.find(hook).expect("the cursor goes right after the line is painted");
        assert!(at < src.find("self.composed = Some(next);").unwrap(), "in the frame that is drawn");
        let paint = include_str!("render/paint.rs");
        let only = "if let (Some(pre), Some(c)) = (scene.preedit, snap.cursor.filter(|c| c.y == y)) {";
        assert_eq!((paint.matches(only).count(), paint.matches("self.paint_preedit(").count()), (1, 1));
    }

    use super::preedit_cursor;

    #[test]
    fn korean_ime_cursor_workaround() {
        assert_eq!(preedit_cursor(Some((3, 3))), Some((3, 3)));
        assert_eq!(preedit_cursor(None), None);
        let zero = preedit_cursor(Some((0, 0)));
        if cfg!(windows) {
            assert_eq!(zero, None);
        } else {
            assert_eq!(zero, Some((0, 0)));
        }
    }

    #[test]
    fn a_remote_tab_keeps_its_machines_spelling_of_a_one_letter_folder() {
        use super::app_remote::Remote;
        use super::{osc7_path, Tab, TabSpec};
        use haetty_core::{GridSize, Snapshot};
        use haetty_proto::RemoteSession;
        let place = |remote: Option<Remote>, pwd: &str| {
            let session = RemoteSession::unreachable("s1");
            let mut t = Tab::new(session, TabSpec::default(), GridSize::new(80, 24), false, remote);
            t.snap = Some(Snapshot { pwd: pwd.into(), ..Default::default() });
            t.place()
        };
        let far =
            || Some(Remote { host: "kramers".into(), live: true, known: true, ts: false, view: false, refused: None });
        assert_eq!(place(far(), "file://kramers/w/proj").as_deref(), Some("/w/proj"));
        assert_eq!(place(far(), "file://kramers/c").as_deref(), Some("/c"));
        assert_eq!(place(far(), "file://kramers/home/u/my%20dir").as_deref(), Some("/home/u/my dir"));
        let drive = if cfg!(windows) { "C:/Users/u/proj" } else { "/C:/Users/u/proj" };
        assert_eq!(place(far(), "file://pc/C:/Users/u/proj").as_deref(), Some(drive));
        for pwd in ["file://pc/c/Users/u/proj", "file://kramers/w/proj", "file://pc/C:/Users/u/proj"] {
            assert_eq!(place(None, pwd), Some(osc7_path(pwd)), "{pwd} in a tab of this machine");
        }
    }

    #[test]
    fn a_program_that_ends_with_255_in_a_remote_tab_is_no_lost_connection_and_is_never_started_here() {
        use super::app_remote::Remote;
        use super::{app_hosts::LocalSsh, Tab, TabSpec};
        use haetty_core::GridSize;
        use haetty_proto::RemoteSession;
        let ended = |host: Option<&str>, live: bool, program: &str, code: u32| {
            let remote =
                host.map(|h| Remote { host: h.into(), live, known: true, ts: false, view: false, refused: None });
            let spec = TabSpec { program: program.into(), args: vec!["box".into()], ..TabSpec::default() };
            let mut t = Tab::new(RemoteSession::unreachable("s1"), spec, GridSize::new(80, 24), false, remote);
            t.exited = Some(Some(code));
            (t.dropped(), LocalSsh::dropped(&t).map(|s| s.spec().program.clone()))
        };
        for live in [true, false] {
            for program in ["cmd.exe", "/bin/sh", "ssh"] {
                for code in [0, 1, 255] {
                    assert_eq!(ended(Some("pauli"), live, program, code), (false, None), "{program} {code} {live}");
                }
            }
        }
        assert_eq!(ended(None, true, "ssh", 255), (true, Some("ssh".into())), "a connection of this computer's own");
        assert_eq!(ended(None, true, "ssh", 1), (false, None));
        assert_eq!(ended(None, true, "cmd.exe", 255), (false, None));
    }

    #[test]
    fn a_remote_tab_is_never_the_worker_of_a_task_record_of_this_machine_by_its_folder() {
        use super::app_remote::Remote;
        use super::{Tab, TabSpec, Task};
        use haetty_core::GridSize;
        use haetty_proto::RemoteSession;
        let dir = if cfg!(windows) { r"C:\w\my proj" } else { "/w/my proj" };
        let tasks = [Task { id: "t1".into(), title: "fix".into(), worktree: dir.into(), ..Task::default() }];
        let tab = |remote: Option<Remote>| {
            let spec = TabSpec { program: "cmd.exe".into(), cwd: Some(dir.into()), ..TabSpec::default() };
            Tab::new(RemoteSession::unreachable("s1"), spec, GridSize::new(80, 24), false, remote)
        };
        assert_eq!(tab(None).task_in(&tasks), Some(("t1".to_string(), "fix".to_string())));
        let far = Some(Remote { host: "pauli".into(), live: true, known: true, ts: false, view: false, refused: None });
        assert_eq!(tab(far).task_in(&tasks), None);
    }

    #[test]
    fn a_program_mark_gives_a_tab_its_mark_label_and_lead_line_but_never_the_input_hold() {
        use super::{Tab, TabSpec};
        use haetty_core::GridSize;
        use haetty_proto::wire::{ProgramKind, ProgramMark, ProgramSource, ProgramState};
        use haetty_proto::RemoteSession;
        let tab = |state: Option<ProgramState>, kind| {
            let mut t =
                Tab::new(RemoteSession::unreachable("s1"), TabSpec::default(), GridSize::new(80, 24), false, None);
            t.program_mark =
                state.map(|state| ProgramMark { program: kind, state, source: ProgramSource::Hooks, since_ms: 1 });
            t
        };
        let cases = [
            (ProgramState::Working, Attention::None),
            (ProgramState::Waiting, Attention::Wait),
            (ProgramState::Asking, Attention::Ask),
            (ProgramState::Done, Attention::Wait),
            (ProgramState::Error, Attention::Wait),
        ];
        for (state, mark) in cases {
            let t = tab(Some(state), ProgramKind::Codex);
            assert_eq!(t.mark(), mark, "{state:?}");
            assert_eq!(t.program_label(), Some("cx"));
            assert_eq!(t.attention(), Attention::None, "the Claude attention stays as it was");
            assert!(!t.asking(), "{state:?}: the input hold is Claude's alone");
        }
        let t = tab(Some(ProgramState::Asking), ProgramKind::Codex);
        assert_eq!(t.program_header(131_000), Some(("codex · asks · 2m 10s".to_string(), Attention::Ask)));
        assert_eq!(
            t.program_header(0),
            Some(("codex · asks · 0s".to_string(), Attention::Ask)),
            "a clock that went back"
        );
        for (kind, short) in [(ProgramKind::Agy, "agy"), (ProgramKind::OpenCode, "oc"), (ProgramKind::Codex, "cx")] {
            assert_eq!(tab(Some(ProgramState::Done), kind).program_label(), Some(short));
        }
        let none = tab(None, ProgramKind::Agy);
        assert_eq!((none.mark(), none.program_label(), none.program_header(5)), (Attention::None, None, None));
        let mut gone = tab(Some(ProgramState::Asking), ProgramKind::Agy);
        gone.exited = Some(Some(0));
        assert_eq!((gone.mark(), gone.program_label()), (Attention::None, None), "an exited tab shows nothing");
    }

    #[test]
    fn the_tools_line_is_drawn_only_on_claude_tabs_and_plain_shells() {
        use super::{Tab, TabSpec};
        use haetty_core::GridSize;
        use haetty_proto::wire::{ProgramKind, ProgramMark, ProgramSource, ProgramState};
        use haetty_proto::RemoteSession;
        let tab = |program: &str, kind: Option<ProgramKind>| {
            let spec = TabSpec { program: program.into(), ..TabSpec::default() };
            let mut t = Tab::new(RemoteSession::unreachable("s1"), spec, GridSize::new(80, 24), false, None);
            t.program_mark = kind.map(|program| ProgramMark {
                program,
                state: ProgramState::Working,
                source: ProgramSource::Hooks,
                since_ms: 1,
            });
            t
        };
        assert!(tab("bash", None).shows_tools(), "a plain shell keeps it");
        assert!(tab("powershell.exe", None).shows_tools());
        assert!(tab("claude", None).shows_tools());
        assert!(tab("/usr/bin/claude.exe", None).shows_tools());
        for (program, kind) in [
            ("agy", None),
            ("C:\\bin\\agy.exe", None),
            ("opencode", None),
            ("codex", None),
            ("/home/u/.grok/bin/agent", None),
            ("cursor-agent", None),
            ("powershell.exe", Some(ProgramKind::Agy)),
            ("bash", Some(ProgramKind::OpenCode)),
            ("zsh", Some(ProgramKind::Codex)),
        ] {
            assert!(!tab(program, kind).shows_tools(), "{program} {kind:?}");
        }
        let mut gone = tab("powershell.exe", Some(ProgramKind::Agy));
        gone.exited = Some(Some(0));
        assert!(gone.shows_tools(), "an exited tab has no program mark any more");
    }

    #[test]
    fn a_program_tab_fills_its_fields_from_the_activity_and_folds_only_with_no_field_at_all() {
        use super::{Tab, TabSpec};
        use haetty_core::GridSize;
        use haetty_proto::wire::{ProgramActivity, ProgramKind, ProgramMark, ProgramSource, ProgramState};
        use haetty_proto::RemoteSession;
        let tab = |program: &str, kind: Option<ProgramKind>| {
            let spec = TabSpec { program: program.into(), ..TabSpec::default() };
            let mut t = Tab::new(RemoteSession::unreachable("s1"), spec, GridSize::new(80, 24), false, None);
            t.program_mark = kind.map(|program| ProgramMark {
                program,
                state: ProgramState::Working,
                source: ProgramSource::Hooks,
                since_ms: 1,
            });
            t
        };
        let mut codex = tab("zsh", Some(ProgramKind::Codex));
        assert!(codex.program_fields().is_empty());
        assert!(codex.folds_when_empty(), "a program tab with no field folds when the setting is on");
        codex.activity =
            Some(ProgramActivity { model: Some("m".into()), mode: None, commands: vec!["ls".into()], files: vec![] });
        let f = codex.program_fields();
        assert_eq!((f.model, f.mode, f.commands, f.files.len()), (Some("m"), None, &["ls".to_string()][..], 0));
        assert!(!codex.folds_when_empty());
        codex.activity = None;
        codex.git_branch = Some("main".into());
        assert!(!codex.folds_when_empty(), "a Git branch is a field");
        assert!(!tab("bash", None).folds_when_empty(), "a plain shell tab never folds");
        assert!(!tab("claude", None).folds_when_empty(), "nor does a Claude tab");
        let mut gone = tab("zsh", Some(ProgramKind::Codex));
        gone.activity = Some(ProgramActivity { commands: vec!["ls".into()], ..Default::default() });
        gone.exited = Some(Some(0));
        assert!(gone.program_fields().is_empty(), "an exited tab shows no activity");
    }

    #[test]
    fn a_program_tab_with_a_path_title_is_named_by_the_program_and_a_real_title_or_name_wins() {
        use super::{ProgramId, Tab, TabSpec};
        use haetty_core::GridSize;
        use haetty_core::Rgb;
        use haetty_proto::wire::{ProgramKind, ProgramMark, ProgramSource, ProgramState};
        use haetty_proto::RemoteSession;
        let ps = r"C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe";
        let tab = |program: &str, kind: Option<ProgramKind>| {
            let spec = TabSpec { program: program.into(), ..TabSpec::default() };
            let mut t = Tab::new(RemoteSession::unreachable("s1"), spec, GridSize::new(80, 24), false, None);
            t.program_mark = kind.map(|program| ProgramMark {
                program,
                state: ProgramState::Waiting,
                source: ProgramSource::Hooks,
                since_ms: 1,
            });
            t
        };
        let agy = tab("powershell.exe", Some(ProgramKind::Agy));
        assert_eq!(agy.program_id(), Some(ProgramId::Agy));
        for title in [ps, &format!("{ps} - agy"), "", "  ", "/bin/zsh", r"c:\windows\system32\cmd.exe"] {
            assert_eq!(agy.name_from(Some(title)), "agy", "{title:?}");
        }
        assert_eq!(agy.name_from(None), "powershell", "a saved name never carries the program's name");
        assert_eq!(tab("zsh", Some(ProgramKind::Codex)).saved_name(), "zsh");
        assert_eq!(agy.name_from(Some("fix the bug")), "fix the bug", "a title the program set stays");
        assert_eq!(agy.name_from(Some("agy")), "agy");
        let mut named = tab("powershell.exe", Some(ProgramKind::Agy));
        named.custom_name = Some("mine".into());
        assert_eq!(named.name_from(Some(ps)), "mine", "a custom name wins");
        let mut spec_named = tab("powershell.exe", Some(ProgramKind::Codex));
        spec_named.spec.name = Some("saved".into());
        assert_eq!(spec_named.name_from(Some("")), "saved", "a saved name still stands in for a blank title");
        assert_eq!(spec_named.name_from(Some(ps)), "codex");
        let own = tab("/home/u/.local/bin/opencode", None);
        assert_eq!(own.program_id(), Some(ProgramId::OpenCode));
        assert_eq!(own.name_from(Some("/home/u/.local/bin/opencode")), "opencode");
        assert_eq!(own.name_from(Some("")), "opencode");
        let grok = tab("/home/u/.grok/bin/agent", None);
        assert_eq!(grok.name_from(Some("")), "grok");
        let shell = tab("powershell.exe", None);
        assert_eq!(shell.program_id(), None);
        assert_eq!(shell.name_from(Some(ps)), "powershell", "a plain shell tab is named by its program");
        assert_eq!(shell.name_from(Some("~/src")), "~/src");
        assert_eq!(shell.program_colour(Rgb { r: 20, g: 20, b: 20 }), None);
        let claude = tab("claude", None);
        assert_eq!(claude.program_id(), Some(ProgramId::Claude));
        assert_eq!(claude.name_from(Some("")), "claude");
        assert_eq!(claude.name_from(Some("fix")), "fix");
        let dark = Rgb { r: 20, g: 20, b: 20 };
        assert_eq!(agy.program_colour(dark), Some(crate::programcolour::colour(ProgramId::Agy, dark)));
        let mut gone = tab("powershell.exe", Some(ProgramKind::Agy));
        gone.exited = Some(Some(0));
        assert_eq!(gone.name_from(Some(ps)), "powershell [exited 0]", "an exited tab has no program mark any more");
    }
}
