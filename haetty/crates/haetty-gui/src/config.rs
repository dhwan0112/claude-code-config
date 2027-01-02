use std::path::Path;

use crate::keymap::KeySet;
use haetty_core::theme::{self, Theme};

use crate::tabwidth;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaddingColor {
    Background,
    Extend,
    ExtendAlways,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decorations {
    Auto,
    Native,
    Integrated,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowSystem {
    Windows,
    X11,
    Wayland,
    MacOs,
}

impl WindowSystem {
    pub fn opens_tabs_after_first_frame(self) -> bool {
        matches!(self, WindowSystem::Wayland | WindowSystem::Windows)
    }
}

impl Decorations {
    pub fn effective(self, ws: WindowSystem) -> Decorations {
        match (self, ws) {
            (Decorations::Auto, WindowSystem::Wayland) => Decorations::Integrated,
            (Decorations::Auto, _) => Decorations::Native,
            (Decorations::Integrated, WindowSystem::Windows | WindowSystem::MacOs) => Decorations::Native,
            (d, _) => d,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsButton {
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffViewSetting {
    Auto,
    Split,
    Stacked,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RemoteShell {
    #[default]
    Posix,
    Cmd,
    PowerShell,
}

pub fn reserved_host_name(name: &str) -> bool {
    matches!(name, "auto" | "any") || name.starts_with("any:")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orch {
    pub on: bool,
    pub active: u32,
    pub open: u32,
    pub per_hour: u32,
    pub max_attempts: u32,
    pub start_grace_s: u64,
    pub resources: std::collections::BTreeMap<String, u32>,
}

pub const ORCH_HEAVY: (&str, u32) = ("heavy", 2);

impl Default for Orch {
    fn default() -> Self {
        Orch {
            on: false,
            active: 3,
            open: 6,
            per_hour: 12,
            max_attempts: 3,
            start_grace_s: 120,
            resources: [(ORCH_HEAVY.0.to_string(), ORCH_HEAVY.1)].into_iter().collect(),
        }
    }
}

pub fn limits_from_config(c: &Config) -> haetty_orch::model::Limits {
    let o = &c.orch;
    haetty_orch::model::Limits {
        active: o.active,
        open: o.open,
        per_hour: o.per_hour,
        resources: o.resources.iter().map(|(k, v)| (k.clone(), *v)).collect(),
        hosts: Vec::new(),
        start_grace_ms: o.start_grace_s.saturating_mul(1000),
        max_attempts: o.max_attempts,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SshHost {
    pub dir: String,
    pub command: String,
    pub daemon: bool,
    pub desktop: bool,
    pub desktop_input: bool,
    pub shell: RemoteShell,
    pub messages: haetty_cc::msg::Mode,
    pub messages_bypass: bool,
    pub max_workers: Option<u32>,
    pub priority: i32,
    pub dispatch: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub window_padding_x: f64,
    pub window_padding_y: f64,
    pub padding_balance: bool,
    pub padding_color: PaddingColor,
    pub decorations: Decorations,
    pub scrollback_limit: usize,
    pub restore_tabs: bool,
    pub start_folder: StartFolder,
    pub new_tab_home: bool,
    pub restore_claude: bool,
    pub restore_claude_args: bool,
    pub sidebar_auto: bool,
    pub sidebar_width: u16,
    pub sidebar_min_cols: u16,
    pub pane_min_cols: u16,
    pub tab_max_width: usize,
    pub git_strip: bool,
    pub sidebar_panel: bool,
    pub sidebar_key_tab: bool,
    pub sidebar_on: [bool; 6],
    pub sidebar_agents: bool,
    pub sidebar_files: bool,
    pub sidebar_workers: bool,
    pub sidebar_log: bool,
    pub sidebar_devices: bool,
    pub sidebar_devices_recent: usize,
    pub sidebar_devices_grey: bool,
    pub transfer_tool: crate::transfer::ToolSetting,
    pub transfer_parallel: u8,
    pub sidebar_fold_empty: bool,
    pub observe_new_tabs: bool,
    pub observe_workers: bool,
    pub token_status: bool,
    pub clear_hint: u8,
    pub saving_mode: bool,
    pub context_window: u64,
    pub claude_integration: bool,
    pub shell_integration: bool,
    pub ide_integration: bool,
    pub program_status: bool,
    pub programs: bool,
    pub program_colour: ProgramColour,
    pub mac_keys: KeySet,
    pub copy_on_select: CopyOnSelect,
    pub selection_clear_on_typing: bool,
    pub selection_esc: SelectionEsc,
    pub selection_word_chars: String,
    pub worker_command: String,
    pub new_tab_program: String,
    pub profiles: Vec<crate::profiles::ProfileDef>,
    pub profile_order: Vec<String>,
    pub merge_gate: String,
    pub ssh_hosts: std::collections::BTreeMap<String, SshHost>,
    pub machine_name: String,
    pub mcp_task_repos: Vec<String>,
    pub git_repos: Vec<String>,
    pub git_github_hosts: Vec<String>,
    pub git_gitlab_hosts: Vec<String>,
    pub mcp_task_at_once: bool,
    pub orch: Orch,
    pub notifications: bool,
    pub theme: String,
    pub colors: Vec<(String, String)>,
    pub minimum_contrast: f32,
    pub engine: haetty_core::vt::EngineKind,
    pub font_family: Option<String>,
    pub font_size: f64,
    pub settings_button: SettingsButton,
    pub update_check: bool,
    pub update_url: String,
    pub update_keep: u8,
    pub diff_view: DiffViewSetting,
    pub diff_split_cols: usize,
    pub diff_after_edit: bool,
    pub diff_syntax: bool,
    pub diff_dock: bool,
    pub inline_split: bool,
    pub inline_min_cols: u16,
    pub tailnet: haetty_daemon::tailnet::Settings,
    pub tailnet_discover: bool,
    pub desktop_input: bool,
    pub opencode: haetty_daemon::opencode::Settings,
}

fn side_kind(key: &str) -> Option<usize> {
    let kind = key.strip_prefix("sidebar-on-")?;
    crate::sidebar::TAB_KINDS.iter().position(|k| *k == kind)
}

impl Default for Config {
    fn default() -> Self {
        Config {
            window_padding_x: 10.0,
            window_padding_y: 6.0,
            padding_balance: true,
            padding_color: PaddingColor::Extend,
            decorations: Decorations::Auto,
            scrollback_limit: haetty_core::DEFAULT_SCROLLBACK_LIMIT,
            restore_tabs: true,
            start_folder: StartFolder::Auto,
            new_tab_home: false,
            restore_claude: true,
            restore_claude_args: true,
            sidebar_auto: true,
            sidebar_width: 42,
            sidebar_min_cols: 121,
            pane_min_cols: crate::panes::MIN_COLS_DEFAULT,
            tab_max_width: tabwidth::DEFAULT_MAX,
            git_strip: false,
            sidebar_panel: false,
            sidebar_key_tab: false,
            sidebar_on: [true; 6],
            sidebar_agents: true,
            sidebar_files: true,
            sidebar_workers: true,
            sidebar_log: true,
            sidebar_devices: true,
            sidebar_devices_recent: crate::devices::RECENT_DEFAULT,
            sidebar_devices_grey: true,
            transfer_tool: crate::transfer::ToolSetting::Auto,
            transfer_parallel: 2,
            sidebar_fold_empty: false,
            observe_new_tabs: false,
            observe_workers: false,
            token_status: false,
            clear_hint: 60,
            saving_mode: false,
            context_window: 200_000,
            claude_integration: true,
            shell_integration: true,
            ide_integration: false,
            program_status: false,
            programs: false,
            program_colour: ProgramColour::Off,
            mac_keys: KeySet::Command,
            copy_on_select: CopyOnSelect::Primary,
            selection_clear_on_typing: true,
            selection_esc: SelectionEsc::Clear,
            selection_word_chars: DEFAULT_WORD_CHARS.into(),
            engine: haetty_core::vt::EngineKind::default_kind(),
            worker_command: "claude".into(),
            new_tab_program: String::new(),
            profiles: vec![],
            profile_order: vec![],
            merge_gate: String::new(),
            ssh_hosts: Default::default(),
            machine_name: String::new(),
            mcp_task_repos: vec![],
            git_repos: vec![],
            git_github_hosts: vec![],
            git_gitlab_hosts: vec![],
            mcp_task_at_once: false,
            orch: Orch::default(),
            notifications: true,
            theme: theme::DEFAULT_THEME.to_string(),
            colors: vec![],
            minimum_contrast: 1.0,
            font_family: None,
            font_size: 11.0,
            settings_button: SettingsButton::Auto,
            update_check: true,
            update_url: String::new(),
            update_keep: 2,
            diff_view: DiffViewSetting::Auto,
            diff_split_cols: 100,
            diff_after_edit: false,
            diff_syntax: false,
            diff_dock: false,
            inline_split: true,
            inline_min_cols: 110,
            tailnet: haetty_daemon::tailnet::Settings::default(),
            tailnet_discover: false,
            desktop_input: false,
            opencode: haetty_daemon::opencode::Settings::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Appearance,
    Font,
    Window,
    Terminal,
    Claude,
    Sidebar,
    Advanced,
    Updates,
}

impl Group {
    pub const ALL: [Group; 8] = [
        Group::Appearance,
        Group::Font,
        Group::Window,
        Group::Terminal,
        Group::Claude,
        Group::Sidebar,
        Group::Advanced,
        Group::Updates,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Appearance => "Appearance",
            Group::Font => "Font",
            Group::Window => "Window",
            Group::Terminal => "Terminal",
            Group::Claude => "Claude Code",
            Group::Sidebar => "Sidebar",
            Group::Advanced => "Advanced",
            Group::Updates => "Updates",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Choice(&'static [&'static str]),
    Number { min: f64, max: f64, step: f64, int: bool, clamp: bool },
    Text { empty_ok: bool },
    Font,
    Shell,
    Theme,
    Color,
    Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Live,
    NextStart,
}

pub struct Setting {
    pub key: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub default_note: Option<&'static str>,
    pub doc: &'static str,
    pub line: &'static str,
    pub group: Group,
    pub when: When,
    pub panel: bool,
    pub cli: bool,
}

const BOOL: Kind = Kind::Bool;

pub const DEFAULT_WORD_CHARS: &str = "'\"│`|:;,()[]{}<>$";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyOnSelect {
    Off,
    Primary,
    Both,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ProgramColour {
    #[default]
    Off,
    Dot,
    Line,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionEsc {
    Clear,
    ClearAndSend,
}
const U64_MAX: f64 = u64::MAX as f64;
const fn num(min: f64, max: f64, step: f64, int: bool, clamp: bool) -> Kind {
    Kind::Number { min, max, step, int, clamp }
}

const TAB_MAX_DEFAULT: &str = {
    const N: usize = tabwidth::DEFAULT_MAX;
    const DIGITS: [u8; 3] = [b'0' + (N / 100 % 10) as u8, b'0' + (N / 10 % 10) as u8, b'0' + (N % 10) as u8];
    const SKIP: usize = if N >= 100 {
        0
    } else if N >= 10 {
        1
    } else {
        2
    };
    match std::str::from_utf8(DIGITS.split_at(SKIP).1) {
        Ok(t) => t,
        Err(_) => "",
    }
};

const PADDING_DOC: &str = "the same, left/right or top/bottom only";
const COLOR_DOC: &str = "a colour (`#rrggbb`, `rrggbb`, an X11 name) — on top of the theme";

pub const SETTINGS: &[Setting] = &[
    Setting {
        key: "window-padding",
        kind: num(0.0, 200.0, 1.0, false, false),
        default: "",
        default_note: Some("—"),
        doc: "minimum padding around the grid on all sides, logical px (0–200)",
        line: "Padding on all sides (sets both below).",
        group: Group::Window,
        when: When::Live,
        panel: false,
        cli: true,
    },
    Setting {
        key: "window-padding-x",
        kind: num(0.0, 200.0, 1.0, false, false),
        default: "10",
        default_note: None,
        doc: PADDING_DOC,
        line: "Minimum padding left and right of the grid, logical pixels (0–200).",
        group: Group::Window,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "window-padding-y",
        kind: num(0.0, 200.0, 1.0, false, false),
        default: "6",
        default_note: None,
        doc: PADDING_DOC,
        line: "Minimum padding above and below the grid, logical pixels (0–200).",
        group: Group::Window,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "window-padding-balance",
        kind: BOOL,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — spread leftover space evenly on all sides",
        line: "Spread the space left over around the grid evenly on all sides.",
        group: Group::Window,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "window-padding-color",
        kind: Kind::Choice(&["background", "extend", "extend-always"]),
        default: "extend",
        default_note: None,
        doc: "`background` / `extend` / `extend-always` (as in Ghostty)",
        line: "Colour of the padding: the background, or the nearest cell's (extend).",
        group: Group::Window,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "decorations",
        kind: Kind::Choice(&["auto", "native", "integrated", "none"]),
        default: "auto",
        default_note: None,
        doc: "`auto` / `native` / `integrated` / `none` — auto: the system's title bar where it takes the theme's colour (Windows 11, X11), haetty's own (integrated) on Wayland; integrated is Linux only (Windows: native)",
        line: "Title bar: the system's, haetty's own row (integrated), or none.",
        group: Group::Window,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "settings-button",
        kind: Kind::Choice(&["auto", "always", "never"]),
        default: "auto",
        default_note: None,
        doc: "`auto` / `always` / `never` — the dim ⚙ that opens the settings: auto: always in a Claude Code tab's status row, in other tabs only while the pointer is near the bottom-right corner; always: in every tab, the other tabs then keep a row for it at the bottom; never: no button (Ctrl+, and the palette's \"Settings\" stay)",
        line: "The ⚙: auto (Claude Code tabs; others near the corner), always (a bottom row), never.",
        group: Group::Window,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "pane-min-cols",
        kind: num(40.0, 400.0, 1.0, true, true),
        default: "80",
        default_note: None,
        doc: "columns (40–400): the narrowest pane beside another; two panes side by side need twice this plus one column (the docked sidebar undocks first), else only the focused pane is shown",
        line: "The narrowest a pane may be beside another (Ctrl+Shift+\\ splits the window).",
        group: Group::Window,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "tab-max-width",
        kind: num(tabwidth::MAX_LOW as f64, tabwidth::MAX_HIGH as f64, 4.0, true, true),
        default: TAB_MAX_DEFAULT,
        default_note: None,
        doc: "columns (12–120): the widest a tab grows to show its whole name; tabs are as wide as their names need up to this, and the widest give way first when the row is short",
        line: "The widest a tab grows to show its whole name, in columns.",
        group: Group::Window,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "git-strip",
        kind: Kind::Choice(&["off", "auto"]),
        default: "off",
        default_note: None,
        doc: "`off` / `auto` — auto: a narrow strip of the git graph on the left of the window (Ctrl+Shift+B shows or hides it, Ctrl+Shift+[ narrow, Ctrl+Shift+] wide with the subjects, a drag of its line sets the width), only while the chat keeps 80 columns and the sidebar is docked or hidden by you; a click on a commit opens the Git screen; off: nothing changes",
        line: "A git graph strip on the left of the window (Ctrl+Shift+B shows or hides it).",
        group: Group::Window,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-panel",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`off` / `on` — on: the bottom of the docked sidebar becomes a free panel under a dim split row, showing the Workflow (goal and steps) or the To-do list of the active tab (Ctrl+Shift+J next view, Ctrl+Shift+H fold or unfold, `+`/`-` with the sidebar focused or a drag of the split row set its height); the views are registered with `panel-view.NAME.*` and `panel-view-order` in your own config file only; off: nothing changes",
        line: "A Workflow and To-do panel at the bottom of the sidebar (Ctrl+Shift+J, Ctrl+Shift+H).",
        group: Group::Window,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "scrollback-limit",
        kind: num(0.0, U64_MAX, 1_000_000.0, true, false),
        default: "12000000",
        default_note: None,
        doc: "bytes of scrollback per session, as in Ghostty (plain bytes, `_` allowed; rows of 120 columns take ~1.1 KB, the default keeps ~11 000 of them)",
        line: "Bytes of scrollback per tab (12000000 keeps about 11 000 rows).",
        group: Group::Terminal,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "copy-on-select",
        kind: Kind::Choice(&["true", "false", "clipboard"]),
        default: "true",
        default_note: None,
        doc: "`true` / `false` / `clipboard` — what a finished mouse selection is copied to, as in Ghostty: `true` the primary selection (pasted with a middle click; Linux), `clipboard` the primary selection and the clipboard, `false` nothing until Ctrl+Shift+C ([Selecting and copying](#selecting-and-copying)); Windows has no primary selection: `true` and `clipboard` both copy to the clipboard there",
        line: "Copy a finished mouse selection: true = primary selection, clipboard = also the clipboard.",
        group: Group::Terminal,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "selection-clear-on-typing",
        kind: BOOL,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — a key that types something clears the selection (Esc and a click outside it always do)",
        line: "Typing clears the selection.",
        group: Group::Terminal,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "selection-esc",
        kind: Kind::Choice(&["clear", "clear-and-send"]),
        default: "clear",
        default_note: None,
        doc: "`clear` / `clear-and-send` — Esc while text is selected: `clear` only clears the selection (the program does not see the key); `clear-and-send` clears it and sends the Esc to the program too, so one press also stops Claude Code",
        line: "Esc with a selection: clear it only, or clear it and also send Esc to the program.",
        group: Group::Terminal,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "selection-word-chars",
        kind: Kind::Text { empty_ok: true },
        default: DEFAULT_WORD_CHARS,
        default_note: None,
        doc: "the characters that end a word for a double click, besides spaces and tabs (always); Ghostty's default list",
        line: "Characters that end a word for a double click (spaces and tabs always do).",
        group: Group::Terminal,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "new-tab-program",
        kind: Kind::Shell,
        default: "",
        default_note: Some("empty: your login shell (`$SHELL`; Windows: `%COMSPEC%`)"),
        doc: "the program a new tab opens: a profile's name (the settings panel lists them; see `profile.NAME.command`) or a program with its arguments, space-separated and quoted like `worker-command`: `new-tab-program = pwsh -NoLogo`, `new-tab-program = \"C:\\Program Files\\PowerShell\\7\\pwsh.exe\"`. Empty opens the platform's default shell. A value that is one word and the name of a profile opens that profile; anything else is a program Applies to the next new tab and to the first tab of a window; tabs reopened from a saved tab set and running sessions keep the program they had; a window started as `haetty -- PROGRAM` keeps opening PROGRAM. A program that is not found opens the default shell and says so in the status line. Shell integration (cwd, prompt marks) is injected into bash and zsh only and only without arguments",
        line: "The program a new tab opens (empty: your login shell).",
        group: Group::Terminal,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "profile.NAME.command",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("none: the profiles haetty finds on this machine"),
        doc: "a shell profile named NAME (letters, digits, `.`, `_`, `-`): the program a profile opens in a new tab, with its arguments, written like `new-tab-program`. A name that a found profile has (`bash`, `zsh`, `cmd`, …) replaces the found program. Profiles are numbered in the order of `profile-order`, then the written ones in file order, then the found ones; Ctrl+Shift+1 … Ctrl+Shift+9 open the first nine (file only, one line per profile)",
        line: "The program of a shell profile.",
        group: Group::Advanced,
        when: When::Live,
        panel: false,
        cli: false,
    },
    Setting {
        key: "profile.NAME.title",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("the name"),
        doc: "the name the settings list shows for the profile NAME, written or found (file only)",
        line: "The shown name of a shell profile.",
        group: Group::Advanced,
        when: When::Live,
        panel: false,
        cli: false,
    },
    Setting {
        key: "profile.NAME.hidden",
        kind: Kind::Bool,
        default: "false",
        default_note: None,
        doc: "`true` hides the profile NAME (written or found) from the list and the numbering; `new-tab-program = NAME` still opens it (file only)",
        line: "Hide a shell profile from the list.",
        group: Group::Advanced,
        when: When::Live,
        panel: false,
        cli: false,
    },
    Setting {
        key: "profile-order",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("written profiles, then found ones"),
        doc: "profile names, comma-separated, that come first in this order: the first is profile 1 (Ctrl+Shift+1), the second profile 2, and so on; a name that does not exist on this machine is skipped, profiles not named follow in their usual order (file only)",
        line: "The order of the shell profiles.",
        group: Group::Advanced,
        when: When::Live,
        panel: false,
        cli: false,
    },
    Setting {
        key: "start-folder",
        kind: Kind::Choice(&["auto", "home", "launch"]),
        default: "auto",
        default_note: None,
        doc: "`auto` / `home` / `launch` — the folder of a window's first tab, and of a new tab when the active tab has none: `home` is your home folder (`%USERPROFILE%` on Windows, `$HOME` elsewhere); `launch` the folder haetty was started in (on Windows a start in the Windows folder or System32 means home); `auto` is `launch` when haetty was started from a terminal (`cd repo` then `haetty`) and `home` otherwise (Start menu, taskbar, desktop, a file manager). A written value wins over `auto`'s guess. Later new tabs follow `new-tab-folder`; tabs reopened from a saved tab set keep theirs",
        line: "Folder of a window's first tab: where a terminal started haetty, else home (auto).",
        group: Group::Terminal,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "new-tab-folder",
        kind: Kind::Choice(&["active", "home"]),
        default: "active",
        default_note: None,
        doc: "`active` / `home` — the folder of a new tab (Ctrl+Shift+T, a profile's Ctrl+Shift+1 … 9, the palette): `active` the active tab's folder (when it has none, the window's start folder, `start-folder`); `home` always your home folder. Tabs with a folder of their own keep it: reopened from a tab set, workers in their worktree, tabs of a remote host, a window's first tab (`start-folder`)",
        line: "Folder of a new tab: the active tab's, or always your home folder.",
        group: Group::Terminal,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "restore-tabs",
        kind: BOOL,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — reopen the previous run's tabs at start",
        line: "Reopen the previous run's tabs at start.",
        group: Group::Terminal,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar",
        kind: Kind::Choice(&["auto", "hide"]),
        default: "auto",
        default_note: None,
        doc: "`auto` / `hide` — auto: the sidebar on the right from `sidebar-min-cols` columns on, for every tab (Ctrl+Shift+S hides or shows it; a narrower window shows it over the terminal); hide: a window starts without it, and Ctrl+Shift+S shows it the same way",
        line: "Start with the sidebar on the right when the window is wide enough, or without it.",
        group: Group::Sidebar,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-width",
        kind: num(24.0, 80.0, 2.0, true, true),
        default: "42",
        default_note: None,
        doc: "columns, the line included (24–80); the palette's \"Sidebar wider\" / \"Sidebar narrower\" change it for the window",
        line: "The sidebar's width in columns.",
        group: Group::Sidebar,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-min-cols",
        kind: num(60.0, 1000.0, 1.0, true, true),
        default: "121",
        default_note: None,
        doc: "the window's width in columns from which the sidebar stays on the right (narrower: over the terminal, on Ctrl+Shift+S)",
        line: "From this many window columns the sidebar stays on the right.",
        group: Group::Sidebar,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-key",
        kind: Kind::Choice(&["all", "tab"]),
        default: "all",
        default_note: None,
        doc: "`all` / `tab` — what Ctrl+Shift+S changes in a window wide enough for the sidebar: all: every tab; tab: only the tab you are in, kept with the tab when it comes back",
        line: "Ctrl+Shift+S shows or hides the sidebar for every tab, or only for this one.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-on-claude",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the sidebar in a Claude Code tab (decided when you switch to the tab, not when the program starts; Ctrl+Shift+S still shows it in such a tab alone)",
        line: "Show the sidebar in Claude Code tabs.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-on-agy",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the sidebar in a tab running agy",
        line: "Show the sidebar in agy tabs.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-on-opencode",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the sidebar in a tab running OpenCode",
        line: "Show the sidebar in OpenCode tabs.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-on-codex",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the sidebar in a tab running Codex",
        line: "Show the sidebar in Codex tabs.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-on-grok",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the sidebar in a tab running Grok",
        line: "Show the sidebar in Grok tabs.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-on-shell",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the sidebar in every other tab",
        line: "Show the sidebar in tabs without such a program.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-agents",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the Agents section (subagents of the tab's Claude Code)",
        line: "Show the Agents section.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-files",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the Files section (files changed in the conversation; a shell tab: git changes)",
        line: "Show the Files section.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-workers",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the Workers section (orchestrator tasks)",
        line: "Show the Workers section.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-log",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the Log section (the tab's recent events)",
        line: "Show the Log section.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-devices",
        kind: Kind::Bool,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — the Devices section under Log (favourite, connected and recent devices; a click goes to the device's tab or connects)",
        line: "Show the Devices section.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "transfer-tool",
        kind: Kind::Choice(&["auto", "rsync", "scp"]),
        default: "auto",
        default_note: None,
        doc: "`auto` / `rsync` / `scp` — what moves files to and from a device (the Hosts screen's `s` and `g`, `haetty transfer`): auto takes rsync when this machine has it, the host's `ssh-host.NAME.shell` is `posix` and the host has it too, else scp; a Windows host always gets scp; no option that deletes is ever passed",
        line: "What moves files to and from a device: rsync when both ends have it, else scp.",
        group: Group::Advanced,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-devices-recent",
        kind: num(0.0, 10.0, 1.0, true, false),
        default: "3",
        default_note: None,
        doc: "`0`–`10` — how many devices connected in the last 14 days the Devices section shows besides the favourites (0: none)",
        line: "Recent devices shown besides the favourites (0: none).",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-devices-colors",
        kind: Kind::Choice(&["grey", "color"]),
        default: "grey",
        default_note: None,
        doc: "`grey` / `color` — the Devices section's dots: grey (default): `●` connected, red `●` only for a question waiting for you, `✗` dropped, `·` off, so an idle screen shows no accent colour (DESIGN §2.2); color: green connected, red dropped or asking",
        line: "The Devices dots: grey but a question's red, or green and red.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "transfer-parallel",
        kind: num(1.0, 4.0, 1.0, true, true),
        default: "2",
        default_note: None,
        doc: "1–4: how many transfers of one window run at once; the others wait in the list",
        line: "How many file transfers of a window run at once.",
        group: Group::Advanced,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "sidebar-fold-empty",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`off` / `on` — with `on`, the sidebar of a tab running agy, OpenCode, Codex or Grok folds away when it has no model, mode, command, file or Git field to show, so the terminal gets the width. It is decided only when you switch to the tab or a window opens, never by something that happens in the tab you are in: a field that arrives later does not unfold it, and the next switch decides again. Ctrl+Shift+S still opens the sidebar over the terminal",
        line: "Fold the sidebar of a program tab that has nothing to show (decided on switching tabs).",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "diff-view",
        kind: Kind::Choice(&["auto", "split", "stacked"]),
        default: "auto",
        default_note: None,
        doc: "`auto` / `split` / `stacked` — the diff overlay's layout: auto: side by side from `diff-split-cols` columns on, else stacked; split: side by side; stacked: one column",
        line: "The diff's layout: side by side or one column (auto: by the window's width).",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "diff-split-cols",
        kind: num(40.0, 400.0, 1.0, true, true),
        default: "100",
        default_note: None,
        doc: "columns (40–400): the width from which `diff-view = auto` shows the diff side by side",
        line: "From this many columns the diff shows side by side (auto).",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "diff-dock",
        kind: Kind::Choice(&["off", "auto"]),
        default: "off",
        default_note: None,
        doc: "`auto` / `off` — auto: the diff key docks the diff beside the program when the window leaves the program at least 80 columns and the panel at least `diff-split-cols`; the program's grid narrows by the panel's width, once on opening and once on closing, and keys stay with the program; else, and with off, the overlay as before",
        line: "Dock the diff beside the program when the window is wide enough.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "diff-after-edit",
        kind: Kind::Bool,
        default: "false",
        default_note: None,
        doc: "`true` / `false` — an edit by Claude Code in the active tab opens the diff overlay on that file",
        line: "Open the diff of a file as soon as Claude Code edits it.",
        group: Group::Sidebar,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "restore-claude-args",
        kind: Kind::Choice(&["saved", "none"]),
        default: "saved",
        default_note: None,
        doc: "`saved` / `none` — a resumed `claude` (restored tab, reopened tab, restart after an update): saved: with the arguments it was started with (model, permission mode, added folders; not its prompt, resume, session or `--settings` arguments, nor values that look like keys), as `claude ARGS --resume ID`; none: `claude --resume ID` only",
        line: "A resumed claude gets the arguments it was started with.",
        group: Group::Claude,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "restore-claude",
        kind: Kind::Choice(&["resume", "shell"]),
        default: "resume",
        default_note: None,
        doc: "`resume` / `shell` — a shell tab saved while `claude` ran in it: reopen the shell and run `claude --resume ID` there, or the shell only",
        line: "A shell tab that ran claude: resume the conversation in it, or open the shell only.",
        group: Group::Claude,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "engine",
        kind: Kind::Choice(&["native", "ghostty"]),
        default: "native",
        default_note: None,
        doc: "`native` / `ghostty` — the terminal engine of new tabs: haetty's own (the default), or libghostty-vt (DESIGN.md §10; a build without libghostty always runs native)",
        line: "Terminal engine of new tabs: haetty's own (native) or libghostty-vt.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "diff-syntax",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`on` / `off` — the diff overlay colours keywords, strings, numbers, comments and type names of ten language families chosen by the file's extension (Rust, C and C++, Python, JavaScript and TypeScript, shell, JSON, TOML and YAML, Markdown, Go, Java), with colours 3, 2 and 6 and the theme's greys; other files and lines over 2000 characters stay uncoloured; the inline form is not changed",
        line: "Syntax colours in the diff overlay (only while it is open).",
        group: Group::Claude,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "inline-diff",
        kind: Kind::Choice(&["split", "unified"]),
        default: "split",
        default_note: None,
        doc: "`split` / `unified` — Claude Code's edit blocks: split: haetty redraws a block side by side in place when it matches an edit the hooks reported (the program and its output do not change); unified: as Claude Code draws them",
        line: "Claude Code's edit blocks side by side (haetty redraws them on the screen only).",
        group: Group::Claude,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "inline-diff-min-cols",
        kind: num(40.0, 400.0, 1.0, true, true),
        default: "110",
        default_note: None,
        doc: "columns (40–400): the program area's width from which `inline-diff = split` redraws edit blocks",
        line: "From this many columns edit blocks are redrawn side by side.",
        group: Group::Claude,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "claude-integration",
        kind: BOOL,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — hooks and status line in Claude Code tabs",
        line: "haetty's observing hooks and status line in Claude Code tabs.",
        group: Group::Claude,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "shell-integration",
        kind: Kind::Choice(&["auto", "off"]),
        default: "auto",
        default_note: None,
        doc: "`auto` / `off` — a zsh or bash shell tab started without arguments (on Windows, Git Bash; PowerShell and cmd have no prompt hook) keeps haetty's `claude` first on `PATH` after your own startup files ran ([Claude Code integration](#claude-code-integration)); `off`, or `claude-integration = false`, leaves the shell alone",
        line: "zsh and bash tabs keep haetty's claude first on PATH (Windows: Git Bash only).",
        group: Group::Claude,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "ide-integration",
        kind: BOOL,
        default: "false",
        default_note: None,
        doc: "`true` / `false` — haetty acts as Claude Code's editor in new Claude Code tabs: an Edit or Write it asks about also shows in the diff overlay, answered with `a` (accept) or `d` (reject). Unofficial protocol, may break with any Claude Code release ([Claude Code integration](#claude-code-integration)); needs `claude-integration`",
        line: "Edit and Write proposals also show in haetty's diff overlay (unofficial protocol).",
        group: Group::Claude,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "program-status",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`on` / `off` — new tabs answer the Program Status Protocol (OSC 7501) that Claude Code 2.1.295 and later asks about; an SSH tab to a host without haetty's daemon then gets its `●` and `?` marks from the program's own reports. Observation only: nothing is answered, held or run because of them. Claude Code leaves its status glyph out of the title when the terminal answers",
        line: "SSH tabs get their marks from the program's OSC 7501 reports (observation only).",
        group: Group::Claude,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "programs",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`on` / `off` — tabs running agy, OpenCode or Codex show their state (working, waits, asks, done, error) in the tab bar, the sidebar, Fleet and `haetty wait event`. agy and Codex report it through `haetty program-hook PROGRAM`, a hook line you add to the program's own config by hand ([Other agent programs](#other-agent-programs-agy-opencode-codex)); OpenCode reports it through OSC 7501 (`app=opencode`), which new tabs answer when this is on. Observation only: nothing is answered, sent, held or run because of a state, and no program's login, token or password is read",
        line: "Tabs running agy, OpenCode or Codex show their state (observation only).",
        group: Group::Claude,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "program-colour",
        kind: Kind::Choice(&["off", "dot", "line"]),
        default: "off",
        default_note: None,
        doc: "`off` / `dot` / `line` — a colour at the left of each tab that says which program runs there: orange Claude Code, blue agy, green Codex, violet OpenCode (candidate A, until you pick one), white Grok and Cursor (a dark grey on a light theme, where white would vanish); a plain shell tab gets none. `dot` is a small dot before the tab number, `line` a 2 px bar at the tab's left edge that takes no width. The colour names the program kind only and is kept apart from the state marks (`●`, `?`); a program is known by the tab's Claude state, by its program mark or by its file name. The colours are one table in `programcolour.rs`. Nothing is read from the program",
        line: "A colour at the left of each tab names the program that runs there (dot or line).",
        group: Group::Claude,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "worker-command",
        kind: Kind::Text { empty_ok: false },
        default: "claude",
        default_note: None,
        doc: "the orchestrator's worker: a program and its arguments, space-separated; quote a word with spaces (DESIGN.md §8.1), never the whole value: `worker-command = claude --model opus`, `worker-command = \"/opt/my tools/claude\" --model opus`; `\"claude --model opus\"` is one program name, and starting a worker then says so in one line",
        line: "The orchestrator's worker program and arguments.",
        group: Group::Claude,
        when: When::NextStart,
        panel: false,
        cli: true,
    },
    Setting {
        key: "merge-gate",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("no gate"),
        doc: "the check `haetty merge TASK` runs in the task's worktree after the rebase and before the fast-forward: a program and its arguments, space-separated and quoted like `worker-command` (no shell: no `&&`, pipes or `$VARIABLES`; for those name a script), e.g. `merge-gate = cargo test --workspace`. Its exit status decides: 0 goes on to the fast-forward, any other leaves the base branch where it was and the task's branch rebased. Empty runs no gate (file only)",
        line: "The check `haetty merge` runs before it fast-forwards the base.",
        group: Group::Claude,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.dir",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("the remote login folder"),
        doc: "the folder a connection to the SSH host NAME (as the Hosts screen names it) opens in (file only, one line per host)",
        line: "The remote folder of an SSH host.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.command",
        kind: Kind::Text { empty_ok: true },
        default: "claude",
        default_note: None,
        doc: "what `c` on the Hosts screen and `haetty ssh --claude NAME` run on the host NAME, through its login shell (file only, one line per host)",
        line: "The remote command of an SSH host's Claude Code connection.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.daemon",
        kind: Kind::Bool,
        default: "no",
        default_note: None,
        doc: "whether haetty may run its own daemon on the host NAME through `haetty bridge` (remote tabs, `haetty remote check NAME`); nothing of haetty is ever started on a host without `yes`, such as an HPC login node (file only, one line per host)",
        line: "Whether haetty may run its daemon on an SSH host.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.desktop",
        kind: Kind::Bool,
        default: "no",
        default_note: None,
        doc: "whether the Hosts screen offers the desktop of the host NAME: one more row, `desktop`, right under its host row, and Enter on it opens the machine's screen in a tab, view only (no key and no mouse is sent to it); the host also needs `daemon = yes`, and it is the person at that machine who consents to the sharing (file only, one line per host)",
        line: "Whether the Hosts screen offers an SSH host's desktop.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.desktop-input",
        kind: Kind::Bool,
        default: "no",
        default_note: None,
        doc: "whether this window may send keys and mouse to the desktop of the host NAME once you turn input on for a desk with Ctrl+Shift+I (stage RD2); `no` hides the chord for that host. It is one of two switches: the machine shown must also have `desktop-input = on` in its own file, and a permission question or a working Claude Code session there refuses input (file only, one line per host)",
        line: "Whether this window may type into an SSH host's desktop.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.shell",
        kind: Kind::Choice(&["posix", "cmd", "powershell"]),
        default: "posix",
        default_note: None,
        doc: "the login shell of the SSH host NAME, which runs the command that starts `haetty bridge` there: `posix` (sh, bash, zsh: Linux, macOS), `cmd` or `powershell` (a Windows host with Windows' own OpenSSH server, whose default shell is cmd; its remote tabs then run `cmd.exe` or `powershell.exe` there instead of `/bin/sh`) (file only, one line per host)",
        line: "The login shell of an SSH host that runs haetty's daemon.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.dispatch",
        kind: Kind::Bool,
        default: "no",
        default_note: None,
        doc: "whether `haetty task new --host auto` and `haetty handoff --host auto` may choose the SSH host NAME (it also needs `daemon = yes`); `--host any:NAME,…` names its hosts and does not need it (file only, one line per host)",
        line: "Whether `--host auto` may choose an SSH host.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.max-workers",
        kind: Kind::Text { empty_ok: true },
        default: "none",
        default_note: None,
        doc: "how many running workers the SSH host NAME may have before `haetty task new --host any:…` and `haetty handoff --host any:…` leave it out of the choice: a number from 1, or `none` (the choice only; a task sent to NAME by name is never refused for it) (file only, one line per host)",
        line: "How many workers a host may run before dispatch skips it.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.priority",
        kind: Kind::Number { min: -100.0, max: 100.0, step: 1.0, int: true, clamp: false },
        default: "0",
        default_note: None,
        doc: "the order of equally loaded hosts in the choice of `--host any:…`: higher first, then by name (a whole number from -100 to 100) (file only, one line per host)",
        line: "Which host the choice prefers when two are equally busy.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.messages",
        kind: Kind::Choice(&["off", "receive", "send", "both"]),
        default: "off",
        default_note: None,
        doc: "which messages (`haetty send HOST:TAB`, `haetty ask`) may pass between this machine and the one the name NAME stands for: `receive` accepts them from NAME, `send` sends them to NAME, `both` does both, `off` neither. Each machine applies its own line: the receiver always checks it, whatever the sender's file says. NAME on the receiving side is the name the sending window declares (`machine-name`), which is no stronger than the ssh login that carries it; a name the file does not list counts as `off` (file only, one line per host)",
        line: "Which messages may pass between this machine and an SSH host.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "ssh-host.NAME.messages-bypass",
        kind: Kind::Bool,
        default: "no",
        default_note: None,
        doc: "whether messages from the machine NAME may be delivered to a session that runs without permission questions (`bypassPermissions`, `--dangerously-skip-permissions`); without `yes` such a message is refused, because nothing then stands between the pasted text and its action. It is not asked for in a tab that runs agy, OpenCode or Codex, where you take each message yourself (file only, one line per host)",
        line: "Whether an SSH host's messages may reach sessions that run without permission questions.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "machine-name",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("this machine's host name"),
        doc: "the name this machine gives itself when its window carries a message to another machine; the receiver finds its `ssh-host.NAME.messages` line under this name. A name the receiver does not list counts as `off` there (file only)",
        line: "The name this machine uses toward other machines' message settings.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "tailnet-listen",
        kind: Kind::Choice(&["off", "on", "observe"]),
        default: "off",
        default_note: None,
        doc: "`off` / `on` / `observe` — on a machine that runs the daemon: accept window connections on this node's own Tailscale address (the daemon then stays running while it is on). Only nodes of your own Tailscale user that `tailnet-allow` names are accepted, never a tagged or shared node, and only while tailscaled is running with a TUN device; `observe` accepts the Observe and View roles only. `haetty status` says whether it listens and why not (file only)",
        line: "Whether this daemon accepts connections on the tailnet.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "tailnet-port",
        kind: num(1.0, 65535.0, 1.0, true, false),
        default: "47501",
        default_note: None,
        doc: "the TCP port of the tailnet listener (file only)",
        line: "The port of the tailnet listener.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "opencode-events",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`off` / `on` — on a machine that runs the daemon, and only with `programs = on` too: read OpenCode's event stream on 127.0.0.1 (`GET /api/event`, never another address) to mark the tab that runs OpenCode in the folder the event names. haetty sends no password: OpenCode's server answers 401 when it wants one, and the stream then stays off until the daemon starts again (file only)",
        line: "Whether the daemon reads OpenCode's local event stream.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "opencode-port",
        kind: num(1.0, 65535.0, 1.0, true, false),
        default: if cfg!(windows) { "28894" } else { "49374" },
        default_note: Some("`49374` (Windows: `28894`)"),
        doc: "the port of OpenCode's local server on 127.0.0.1: 49374 on Linux and macOS, 28894 on Windows (file only)",
        line: "The port of OpenCode's local server.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "tailnet-allow",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("empty: nobody"),
        doc: "the node names (as Tailscale shows them, without the tailnet suffix) that may connect, separated by commas or spaces, or `NAME=STABLEID` to accept only the device with that StableID (`haetty tailnet allow NAME` writes it); a suffix `/view` (`NAME/view`, `NAME=STABLEID/view`) lets the device only watch, no suffix or `/input` also lets it type (`haetty tailnet allow NAME --view` or `--input`); empty accepts nobody, so a listener with no names is never used; within 30 s the running daemon closes the open connections of a device that is no longer listed, and of one whose entry no longer lets it type (file only)",
        line: "The Tailscale nodes that may connect to this daemon.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "desktop-input",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`off` / `on` — on a machine that runs the daemon: let a window that has `ssh-host.NAME.desktop-input = yes` and that you armed with Ctrl+Shift+I inject keys and mouse into this machine's desktop (stage RD2). Only this machine's owner sets it, in this file; no message, window or command changes it. `off` stops all input within seconds and releases every key. Input is also refused while any session here has a permission question open or Claude Code is working (file only)",
        line: "Whether this machine lets a window type into its shown desktop.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "tailnet-discover",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`off` / `on` — on: while the Fleet screen or the session browser is open (and again on `r` in Fleet, `R` in the browser), this window asks the devices of your own Tailscale user that are online and carry no tag, one connection each (at most 8 at a time, never ssh, never another user's device), whether they run haetty, and shows the ones that answer as machines with their sessions. Nothing is asked in the background or while neither screen is open. A device that refuses or does not answer is remembered with its reason and shown only by `haetty fleet --json` (file only)",
        line: "Whether Fleet and the session browser look for your own devices that run haetty.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "mcp-task-repos",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("empty: no repository, so `haetty mcp --tasks` makes no task"),
        doc: "the repositories a tool started as `haetty mcp --tasks NAME` may make tasks in, separated by commas: absolute folders, each the top folder of a git repository (file only)",
        line: "The repositories an outside tool may make tasks in.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "git-github-hosts",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("empty: the Git screen's hubs column knows github.com only"),
        doc: "more host names the `gh` tool serves (GitHub Enterprise), separated by commas, for the Git screen's hubs column (key H); github.com needs no entry (file only)",
        line: "More GitHub hosts for the Git screen's hubs.",
        group: Group::Advanced,
        when: When::Live,
        panel: false,
        cli: false,
    },
    Setting {
        key: "git-gitlab-hosts",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("empty: the Git screen's hubs column knows gitlab.com only"),
        doc: "more host names the `glab` tool serves (self-managed GitLab), separated by commas, for the Git screen's hubs column (key H); gitlab.com needs no entry (file only)",
        line: "More GitLab hosts for the Git screen's hubs.",
        group: Group::Advanced,
        when: When::Live,
        panel: false,
        cli: false,
    },
    Setting {
        key: "git-repos",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("empty: the Git screen lists the repositories of open tabs and tasks only"),
        doc: "more folders the Git screen (palette \"Git\") lists, separated by commas: absolute folders inside git repositories; one that is not in a repository is counted on the screen's top line (file only); on a machine that others connect to, the same setting lists what its daemon offers the Git screen",
        line: "More repositories for the Git screen.",
        group: Group::Advanced,
        when: When::Live,
        panel: false,
        cli: false,
    },
    Setting {
        key: "mcp-task-start",
        kind: Kind::Choice(&["held", "at-once"]),
        default: "held",
        default_note: None,
        doc: "`held` / `at-once` — a worker that a tool made through `haetty mcp --tasks` starts held: its session exists and the sidebar's Workers shows `held · by NAME · click to start`, but claude runs only after your click or Enter. `at-once` lets your window start it without the click; that is done only when the worker command is the plain `claude` and its arguments carry no `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`, `--permission-mode` other than `default` or `plan`, `--settings`, `--allowedTools` or `--allowed-tools`, otherwise the worker stays held and the line says `at-once ignored`. A permission default set in Claude Code's own settings is not read by haetty and not seen: with such a default (for example bypass or auto), `at-once` runs an outside brief without questions (file only)",
        line: "Whether a worker made by an outside tool waits for your click.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "orch",
        kind: Kind::Choice(&["off", "on"]),
        default: "off",
        default_note: None,
        doc: "`off` / `on` — whether `haetty orch run` may start the queue's items (design/27); every other `haetty orch` command works while it is off. Only items the person added start by themselves; an item a Claude Code tab added waits for `haetty orch approve` (file only)",
        line: "Whether haetty orch run starts the queue.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "orch-active",
        kind: num(1.0, 64.0, 1.0, true, false),
        default: "3",
        default_note: None,
        doc: "how many of the queue's workers may start or run at once (a whole number from 1 to 64) (file only)",
        line: "How many queue workers run at once.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "orch-open",
        kind: num(1.0, 256.0, 1.0, true, false),
        default: "6",
        default_note: None,
        doc: "how many of the queue's workers may be open at once, waiting ones included (a whole number from 1 to 256) (file only)",
        line: "How many queue workers may be open at once.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "orch-per-hour",
        kind: num(1.0, 1000.0, 1.0, true, false),
        default: "12",
        default_note: None,
        doc: "how many of the queue's items may start within an hour (a whole number from 1 to 1000) (file only)",
        line: "How many queue starts an hour.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "orch-max-attempts",
        kind: num(1.0, 20.0, 1.0, true, false),
        default: "3",
        default_note: None,
        doc: "how often an item may start before a requeue or a recovery gives up on it (`gave_up`); haetty never retries by itself (a whole number from 1 to 20) (file only)",
        line: "How many starts before the queue gives up on an item.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "orch-start-grace",
        kind: num(10.0, 3600.0, 1.0, true, false),
        default: "120",
        default_note: None,
        doc: "seconds a started worker may go without a turn before the queue lists it as `no_turn_yet` (a whole number from 10 to 3600) (file only)",
        line: "Seconds before a queue worker without a turn is listed.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "orch-resource.NAME",
        kind: num(0.0, 64.0, 1.0, true, false),
        default: "2",
        default_note: None,
        doc: "how many units of the resource NAME the queue's items (`--needs NAME:N`) and `haetty orch slot run` may hold at once (a whole number from 0 to 64; `heavy` is 2 unless set; one line per resource) (file only)",
        line: "How many units of a queue resource may be held at once.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "notifications",
        kind: BOOL,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — desktop notification (Linux `notify-send`; Windows a tray balloon) when Claude Code waits and the window is unfocused",
        line: "A desktop notification when Claude Code waits and the window is not focused.",
        group: Group::Terminal,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "observe-new-tabs",
        kind: BOOL,
        default: "false",
        default_note: None,
        doc: "`true` / `false` — new tabs start observable by `haetty screen` / `haetty events` ([Observing a tab](#observing-a-tab-read-only))",
        line: "New tabs start readable by haetty screen and haetty events.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: true,
        cli: true,
    },
    Setting {
        key: "observe-workers",
        kind: BOOL,
        default: "false",
        default_note: None,
        doc: "`true` / `false` — worker tabs (\"New task\", `haetty task new`) start observable, so a coordinating session can read them with `haetty screen` and `haetty wait event`",
        line: "Worker tabs start readable by haetty screen and haetty events.",
        group: Group::Advanced,
        when: When::Live,
        panel: false,
        cli: true,
    },
    Setting {
        key: "token-status",
        kind: BOOL,
        default: "false",
        default_note: None,
        doc: "`true` / `false` — the sidebar shows the tokens of the active tab and of each worker, read from the Claude Code transcripts ([`haetty tokens`](docs/tokens/README.md))",
        line: "The status panel shows the tokens of the tab and of each worker.",
        group: Group::Claude,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "clear-hint",
        kind: num(0.0, 100.0, 5.0, true, false),
        default: "60",
        default_note: None,
        doc: "a percentage, 0 for off: a worker tab shows a dim `/clear` once its context has passed that share of `context-window`. A hint only: nothing is sent ([Orchestrator](#orchestrator-tasks-and-workers))",
        line: "A worker tab shows a dim /clear past this share of its context (0 = off).",
        group: Group::Claude,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "context-window",
        kind: num(1000.0, U64_MAX, 1000.0, true, false),
        default: "200000",
        default_note: None,
        doc: "the context window of the workers' model, in tokens, for `clear-hint` (at least 1000)",
        line: "The workers' context window in tokens, for the /clear hint.",
        group: Group::Claude,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "saving-mode",
        kind: BOOL,
        default: "false",
        default_note: None,
        doc: "`true` / `false` — saving mode: Claude Code sessions haetty starts get `BASH_MAX_OUTPUT_LENGTH=12000` and `MAX_MCP_OUTPUT_TOKENS=12000`, the official limits on Bash output read back and on MCP tool output ([the values and sources](docs/tokens/README.md#saving-mode)); the status row shows a dim `◆ saving`",
        line: "Output limits for the Claude Code sessions haetty starts.",
        group: Group::Claude,
        when: When::NextStart,
        panel: false,
        cli: true,
    },
    Setting {
        key: "mac-keys",
        kind: Kind::Choice(&["command", "control"]),
        default: "command",
        default_note: None,
        doc: "`command` / `control` — which shortcuts haetty has on macOS: `command` the Mac's (⌘T, ⌘W, ⌘C, ⌘V …), `control` those of Linux and Windows (Ctrl+Shift+T …); see [Command keys on macOS](#command-keys-on-macos); `keybind` lines apply on top of either. Nothing changes on Linux and Windows",
        line: "Shortcuts: the Mac's (command: Cmd+T, Cmd+C) or those of Linux (control: Ctrl+Shift+T).",
        group: Group::Terminal,
        when: When::Live,
        panel: cfg!(target_os = "macos"),
        cli: true,
    },
    Setting {
        key: "keybind",
        kind: Kind::Repeat,
        default: "",
        default_note: Some("see [Tabs and keys](#tabs-and-keys)"),
        doc: "`CHORD=ACTION` or `CHORD=unbind` (file only, may repeat)",
        line: "A shortcut.",
        group: Group::Advanced,
        when: When::NextStart,
        panel: false,
        cli: false,
    },
    Setting {
        key: "theme",
        kind: Kind::Theme,
        default: theme::DEFAULT_THEME,
        default_note: None,
        doc: "a built-in theme, a theme file's name in the themes folder, or a path (see [Themes](#themes))",
        line: "The colour theme: built in, a file in the themes folder, or a path.",
        group: Group::Appearance,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "palette",
        kind: Kind::Repeat,
        default: "",
        default_note: Some("the theme's"),
        doc: "`N=COLOR`, N 0–15 (may repeat) — on top of the theme",
        line: "One of the 16 colours.",
        group: Group::Appearance,
        when: When::Live,
        panel: false,
        cli: true,
    },
    Setting {
        key: "minimum-contrast",
        kind: num(1.0, 21.0, 0.5, false, true),
        default: "1",
        default_note: Some("`1` (off)"),
        doc: "1–21, as in Ghostty: text whose WCAG contrast with its background is lower turns white (dark background) or black (light)",
        line: "Text below this contrast with its background turns white or black (1 = off).",
        group: Group::Appearance,
        when: When::Live,
        panel: true,
        cli: true,
    },
    color("background", "The background colour (empty: the theme's)."),
    color("foreground", "The text colour (empty: the theme's)."),
    color("cursor-color", "The cursor's colour (empty: the theme's)."),
    color("cursor-text", "The colour of text under the cursor (empty: the theme's)."),
    color("selection-background", "The selection's background (empty: the theme's)."),
    color("selection-foreground", "The selection's text colour (empty: the theme's)."),
    Setting {
        key: "font-family",
        kind: Kind::Font,
        default: "",
        default_note: Some("IBM Plex Mono when installed, else a monospaced font of the system (Linux: DejaVu Sans Mono, Noto Sans Mono, …; Windows: Cascadia Mono, Consolas, …)"),
        doc: "a font family installed on the system (`--font` on the command line); a missing one falls back to the default",
        line: "The font family (empty: the platform's monospaced default).",
        group: Group::Font,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "font-size",
        kind: num(4.0, 96.0, 1.0, false, false),
        default: "11",
        default_note: None,
        doc: "points, 4–96",
        line: "Font size in points (4–96).",
        group: Group::Font,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "update-check",
        kind: BOOL,
        default: "true",
        default_note: None,
        doc: "`true` / `false` — ask the release server for a newer version 30 s after the window opens and then once a day; nothing else is sent ([Updates](#updates))",
        line: "Look for a newer haetty once a day (one request, nothing about you sent).",
        group: Group::Updates,
        when: When::Live,
        panel: true,
        cli: true,
    },
    Setting {
        key: "update-channel",
        kind: Kind::Choice(&["stable"]),
        default: "stable",
        default_note: None,
        doc: "`stable` (the only channel for now)",
        line: "The release channel.",
        group: Group::Updates,
        when: When::Live,
        panel: false,
        cli: true,
    },
    Setting {
        key: "update-url",
        kind: Kind::Text { empty_ok: true },
        default: "",
        default_note: Some("the GitHub repository's latest release"),
        doc: "an `https://` folder holding `manifest.json`, its `.minisig` and the assets (your own server, a test); empty: the GitHub repository",
        line: "Where releases are looked for.",
        group: Group::Updates,
        when: When::Live,
        panel: false,
        cli: true,
    },
    Setting {
        key: "update-keep",
        kind: num(1.0, 10.0, 1.0, true, false),
        default: "2",
        default_note: None,
        doc: "how many older versions an update keeps besides the active one and the one to roll back to (1–10)",
        line: "Older versions kept after an update (1–10).",
        group: Group::Updates,
        when: When::Live,
        panel: true,
        cli: true,
    },
];

const fn color(key: &'static str, line: &'static str) -> Setting {
    Setting {
        key,
        kind: Kind::Color,
        default: "",
        default_note: Some("the theme's"),
        doc: COLOR_DOC,
        line,
        group: Group::Appearance,
        when: When::Live,
        panel: true,
        cli: true,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Choice(&'static str),
    Number(f64),
    Int(u64),
    Text(String),
}

impl Setting {
    pub fn find(key: &str) -> Option<&'static Setting> {
        SETTINGS.iter().find(|s| s.key == key)
    }

    pub fn check(&self, value: &str) -> Result<Value, String> {
        let bad = || format!("invalid value {value:?} for {}", self.key);
        Ok(match self.kind {
            Kind::Bool => Value::Bool(parse_bool(value).ok_or_else(bad)?),
            Kind::Choice(list) => Value::Choice(list.iter().copied().find(|c| *c == value).ok_or_else(bad)?),
            Kind::Number { min, max, int: true, .. } => {
                let n: u64 = self.number_text(value).parse().map_err(|_| bad())?;
                if (n as f64) < min || (n as f64) > max {
                    return Err(bad());
                }
                Value::Int(n)
            }
            Kind::Number { min, max, clamp, .. } => {
                let v: f64 = self.number_text(value).parse().map_err(|_| bad())?;
                if !v.is_finite() || (!clamp && (v < min || v > max)) {
                    return Err(bad());
                }
                Value::Number(v.clamp(min, max))
            }
            Kind::Text { empty_ok } => {
                if !empty_ok && value.trim().is_empty() {
                    return Err(bad());
                }
                Value::Text(value.trim().to_string())
            }
            Kind::Font | Kind::Shell => Value::Text(value.trim().to_string()),
            Kind::Theme => {
                if value.is_empty() {
                    return Err(bad());
                }
                Value::Text(value.to_string())
            }
            Kind::Color | Kind::Repeat => Value::Text(value.to_string()),
        })
    }

    fn number_text(&self, value: &str) -> String {
        let t = value.trim();
        if self.key == "scrollback-limit" {
            t.replace('_', "")
        } else {
            t.to_string()
        }
    }

    pub fn check_strict(&self, value: &str) -> Result<Value, String> {
        if let Kind::Number { min, max, .. } = self.kind {
            match self.number_text(value).parse::<f64>() {
                Ok(raw) if raw.is_finite() && (min..=max).contains(&raw) => {}
                _ => return Err(self.range_text()),
            }
            return self.check(value).map_err(|_| self.range_text());
        }
        if self.kind == Kind::Color && !value.is_empty() {
            Theme::base().set(self.key, value)?;
        }
        self.check(value)
    }

    pub fn range_text(&self) -> String {
        match self.kind {
            Kind::Number { min, max, int, .. } if max >= U64_MAX => {
                format!("{} from {}", if int { "a whole number" } else { "a number" }, fmt_num(min))
            }
            Kind::Number { min, max, int, .. } => {
                format!("{} from {} to {}", if int { "a whole number" } else { "a number" }, fmt_num(min), fmt_num(max))
            }
            _ => String::new(),
        }
    }

    pub fn shown_default(&self) -> String {
        match self.default_note {
            Some(n) => n.to_string(),
            None => format!("`{}`", self.default),
        }
    }
}

fn host_list(text: String) -> Vec<String> {
    text.split(',').map(|h| h.trim().to_lowercase()).filter(|h| !h.is_empty()).collect()
}

pub fn system_name() -> String {
    #[cfg(unix)]
    let raw = {
        let mut buf = [0u8; 256];
        let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) } == 0;
        let end = buf.iter().position(|b| *b == 0).unwrap_or(0);
        if ok {
            String::from_utf8_lossy(&buf[..end]).into_owned()
        } else {
            String::new()
        }
    };
    #[cfg(windows)]
    let raw = std::env::var("COMPUTERNAME").unwrap_or_default();
    let short = raw.split('.').next().unwrap_or("").trim().to_lowercase();
    if haetty_cc::msg::valid_name(&short) {
        short
    } else {
        "this-machine".into()
    }
}

pub fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn fmt_f32(v: f32) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        v.to_string()
    }
}

#[cfg(test)]
pub fn keys() -> impl Iterator<Item = &'static str> {
    SETTINGS.iter().map(|s| s.key)
}

pub fn is_cli_key(key: &str) -> bool {
    Setting::find(key).is_some_and(|s| s.cli)
}

#[cfg(test)]
pub fn markdown_table() -> String {
    let mut s = String::from("| Key | Values | Default |\n|---|---|---|\n");
    let mut i = 0;
    while i < SETTINGS.len() {
        let mut j = i + 1;
        while j < SETTINGS.len() && SETTINGS[j].doc == SETTINGS[i].doc {
            j += 1;
        }
        let rows = &SETTINGS[i..j];
        let keys: Vec<String> = rows.iter().map(|r| format!("`{}`", r.key)).collect();
        let mut defaults: Vec<String> = rows.iter().map(Setting::shown_default).collect();
        defaults.dedup();
        s.push_str(&format!("| {} | {} | {} |\n", keys.join(", "), rows[0].doc, defaults.join(", ")));
        i = j;
    }
    s
}

pub fn help_lines() -> String {
    let plain = |t: &str| {
        let mut o = String::new();
        let mut rest = t;
        while let Some(i) = rest.find('[') {
            match rest[i..].find("](").and_then(|j| rest[i + j..].find(')').map(|k| (j, j + k))) {
                Some((j, k)) => {
                    o.push_str(&rest[..i]);
                    o.push_str(&rest[i + 1..i + j]);
                    rest = &rest[i + k + 1..];
                }
                None => break,
            }
        }
        o.push_str(rest);
        o.replace('`', "")
    };
    let mut s = String::new();
    let mut i = 0;
    while i < SETTINGS.len() {
        let mut j = i + 1;
        while j < SETTINGS.len() && SETTINGS[j].doc == SETTINGS[i].doc {
            j += 1;
        }
        let rows = &SETTINGS[i..j];
        let keys: Vec<String> = rows
            .iter()
            .map(|r| if r.cli { format!("--{}", r.key) } else { format!("{} (file only)", r.key) })
            .collect();
        let mut defaults: Vec<String> = rows.iter().map(|r| plain(&r.shown_default())).collect();
        defaults.dedup();
        s.push_str(&format!("  {}\n      {} (default {})\n", keys.join(", "), plain(rows[0].doc), defaults.join(", ")));
        i = j;
    }
    s
}

pub fn worker_words_note(words: &[String]) -> Option<String> {
    one_word_note(words, |w| std::path::Path::new(w).exists() || crate::hosts::on_path(w))
}

fn one_word_note(words: &[String], exists: impl Fn(&str) -> bool) -> Option<String> {
    let [word] = words else { return None };
    (word.contains([' ', '\t']) && !exists(word)).then(|| {
        format!(
            "worker-command is one program name, \"{word}\", because its quotes go around the whole value, and no file \
             has that name: write it without those quotes (worker-command = {word}) and quote only a path with a space"
        )
    })
}

pub fn command_words(command: &str) -> Vec<String> {
    let mut words = vec![];
    let (mut word, mut quote, mut started) = (String::new(), None, false);
    for ch in command.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => (quote, started) = (Some(ch), true),
            (None, ' ' | '\t') => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

impl Config {
    pub fn worker_words(&self) -> Vec<String> {
        command_words(&self.worker_command)
    }

    pub fn new_tab_words(&self) -> Vec<String> {
        command_words(&self.new_tab_program)
    }

    pub fn merge_gate_words(&self) -> Vec<String> {
        command_words(&self.merge_gate)
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if let Some(rest) = key.strip_prefix("ssh-host.") {
            return self.set_ssh_host(rest, value);
        }
        if let Some(rest) = key.strip_prefix("profile.") {
            return self.set_profile(rest, value);
        }
        if let Some(e) = crate::panelview::not_from_file(key) {
            return Err(e.to_string());
        }
        if let Some(name) = key.strip_prefix("orch-resource.") {
            return self.set_orch_resource(name, value);
        }
        let Some(s) = Setting::find(key) else { return Err(format!("unknown setting {key:?}")) };
        if s.kind == Kind::Repeat && key == "keybind" {
            return Err(format!("unknown setting {key:?}"));
        }
        let v = s.check(value)?;
        let num = || match v {
            Value::Number(n) => n,
            Value::Int(n) => n as f64,
            _ => 0.0,
        };
        let int = || match v {
            Value::Int(n) => n,
            _ => 0,
        };
        let flag = || matches!(v, Value::Bool(true));
        let text = || match &v {
            Value::Text(t) => t.clone(),
            Value::Choice(c) => c.to_string(),
            _ => String::new(),
        };
        match key {
            "window-padding" => (self.window_padding_x, self.window_padding_y) = (num(), num()),
            "window-padding-x" => self.window_padding_x = num(),
            "window-padding-y" => self.window_padding_y = num(),
            "restore-tabs" => self.restore_tabs = flag(),
            "start-folder" => {
                self.start_folder = match text().as_str() {
                    "home" => StartFolder::Home,
                    "launch" => StartFolder::Launch,
                    _ => StartFolder::Auto,
                }
            }
            "new-tab-folder" => self.new_tab_home = text() == "home",
            "restore-claude" => self.restore_claude = text() == "resume",
            "restore-claude-args" => self.restore_claude_args = text() == "saved",
            "sidebar" => self.sidebar_auto = text() == "auto",
            "sidebar-width" => self.sidebar_width = int() as u16,
            "sidebar-min-cols" => self.sidebar_min_cols = int() as u16,
            "pane-min-cols" => self.pane_min_cols = int() as u16,
            "tab-max-width" => self.tab_max_width = int() as usize,
            "git-strip" => self.git_strip = text() == "auto",
            "sidebar-panel" => self.sidebar_panel = text() == "on",
            "sidebar-key" => self.sidebar_key_tab = text() == "tab",
            k if side_kind(k).is_some() => self.sidebar_on[side_kind(k).unwrap_or_default()] = flag(),
            "sidebar-agents" => self.sidebar_agents = flag(),
            "sidebar-files" => self.sidebar_files = flag(),
            "sidebar-workers" => self.sidebar_workers = flag(),
            "sidebar-log" => self.sidebar_log = flag(),
            "sidebar-devices" => self.sidebar_devices = flag(),
            "sidebar-devices-recent" => self.sidebar_devices_recent = int() as usize,
            "sidebar-devices-colors" => self.sidebar_devices_grey = text() == "grey",
            "transfer-tool" => self.transfer_tool = crate::transfer::ToolSetting::parse(&text()).unwrap_or_default(),
            "transfer-parallel" => self.transfer_parallel = int().clamp(1, 4) as u8,
            "sidebar-fold-empty" => self.sidebar_fold_empty = text() == "on",
            "diff-view" => {
                self.diff_view = match text().as_str() {
                    "split" => DiffViewSetting::Split,
                    "stacked" => DiffViewSetting::Stacked,
                    _ => DiffViewSetting::Auto,
                }
            }
            "diff-split-cols" => self.diff_split_cols = int() as usize,
            "diff-after-edit" => self.diff_after_edit = flag(),
            "diff-syntax" => self.diff_syntax = text() == "on",
            "diff-dock" => self.diff_dock = text() == "auto",
            "inline-diff" => self.inline_split = text() == "split",
            "inline-diff-min-cols" => self.inline_min_cols = int() as u16,
            "observe-new-tabs" => self.observe_new_tabs = flag(),
            "observe-workers" => self.observe_workers = flag(),
            "token-status" => self.token_status = flag(),
            "clear-hint" => self.clear_hint = int() as u8,
            "saving-mode" => self.saving_mode = flag(),
            "context-window" => self.context_window = int(),
            "claude-integration" => self.claude_integration = flag(),
            "shell-integration" => self.shell_integration = text() == "auto",
            "ide-integration" => self.ide_integration = flag(),
            "program-status" => self.program_status = text() == "on",
            "programs" => self.programs = text() == "on",
            "program-colour" => {
                self.program_colour = match text().as_str() {
                    "dot" => ProgramColour::Dot,
                    "line" => ProgramColour::Line,
                    _ => ProgramColour::Off,
                }
            }
            "mac-keys" => {
                self.mac_keys = if text() == "control" { KeySet::Control } else { KeySet::Command };
            }
            "copy-on-select" => {
                self.copy_on_select = match text().as_str() {
                    "false" => CopyOnSelect::Off,
                    "clipboard" => CopyOnSelect::Both,
                    _ => CopyOnSelect::Primary,
                }
            }
            "selection-clear-on-typing" => self.selection_clear_on_typing = flag(),
            "selection-esc" => {
                self.selection_esc = match text().as_str() {
                    "clear-and-send" => SelectionEsc::ClearAndSend,
                    _ => SelectionEsc::Clear,
                }
            }
            "selection-word-chars" => self.selection_word_chars = text(),
            "worker-command" => self.worker_command = text(),
            "new-tab-program" => {
                let words = command_words(&text());
                if let Some(e) = crate::newtab::words_problem(&words) {
                    return Err(e);
                }
                self.new_tab_program = text().trim().to_string();
            }
            "merge-gate" => self.merge_gate = text(),
            "tailnet-listen" => {
                self.tailnet.mode = match text().as_str() {
                    "on" => haetty_daemon::tailnet::Mode::On,
                    "observe" => haetty_daemon::tailnet::Mode::Observe,
                    _ => haetty_daemon::tailnet::Mode::Off,
                }
            }
            "tailnet-port" => self.tailnet.port = int() as u16,
            "tailnet-discover" => self.tailnet_discover = text() == "on",
            "desktop-input" => self.desktop_input = text() == "on",
            "opencode-events" => self.opencode.on = text() == "on",
            "opencode-port" => self.opencode.port = int() as u16,
            "tailnet-allow" => self.tailnet.allow = haetty_daemon::tailnet::parse_allow(&text()),
            "notifications" => self.notifications = flag(),
            "window-padding-balance" => self.padding_balance = flag(),
            "window-padding-color" => {
                self.padding_color = match text().as_str() {
                    "background" => PaddingColor::Background,
                    "extend" => PaddingColor::Extend,
                    _ => PaddingColor::ExtendAlways,
                }
            }
            "decorations" => {
                self.decorations = match text().as_str() {
                    "auto" => Decorations::Auto,
                    "native" => Decorations::Native,
                    "integrated" => Decorations::Integrated,
                    _ => Decorations::None,
                }
            }
            "settings-button" => {
                self.settings_button = match text().as_str() {
                    "auto" => SettingsButton::Auto,
                    "always" => SettingsButton::Always,
                    _ => SettingsButton::Never,
                }
            }
            "engine" => {
                self.engine = haetty_core::vt::EngineKind::parse(&text())
                    .ok_or_else(|| format!("invalid value {value:?} for engine"))?
            }
            "scrollback-limit" => {
                self.scrollback_limit =
                    usize::try_from(int()).map_err(|_| format!("invalid value {value:?} for scrollback-limit"))?
            }
            "minimum-contrast" => self.minimum_contrast = num() as f32,
            "theme" => self.theme = text(),
            "font-family" => self.font_family = Some(text()).filter(|t| !t.is_empty()),
            "font-size" => self.font_size = num(),
            "update-check" => self.update_check = flag(),
            "update-channel" => {}
            "update-url" => {
                let t = text();
                if !t.is_empty() && !t.starts_with("https://") {
                    return Err(format!("invalid value {value:?} for update-url (https:// only)"));
                }
                self.update_url = t;
            }
            "update-keep" => self.update_keep = int() as u8,
            "machine-name" => {
                let name = text().trim().to_string();
                if !name.is_empty() && !haetty_cc::msg::valid_name(&name) {
                    return Err(format!(
                        "machine-name: {name:?} is not a name; use letters, digits and . _ @ - (not first), at most {}",
                        haetty_cc::msg::NAME_MAX
                    ));
                }
                self.machine_name = name;
            }
            "mcp-task-repos" => {
                self.mcp_task_repos =
                    text().split(',').map(str::trim).filter(|r| !r.is_empty()).map(String::from).collect()
            }
            "git-repos" => {
                self.git_repos = text().split(',').map(str::trim).filter(|r| !r.is_empty()).map(String::from).collect()
            }
            "git-github-hosts" => self.git_github_hosts = host_list(text()),
            "git-gitlab-hosts" => self.git_gitlab_hosts = host_list(text()),
            "mcp-task-start" => self.mcp_task_at_once = text() == "at-once",
            "orch" => self.orch.on = text() == "on",
            "orch-active" => self.orch.active = int() as u32,
            "orch-open" => self.orch.open = int() as u32,
            "orch-per-hour" => self.orch.per_hour = int() as u32,
            "orch-max-attempts" => self.orch.max_attempts = int() as u32,
            "orch-start-grace" => self.orch.start_grace_s = int(),
            "profile-order" => {
                self.profile_order =
                    text().split(',').map(|n| n.trim().to_ascii_lowercase()).filter(|n| !n.is_empty()).collect()
            }
            k if theme::KEYS.contains(&k) => {
                Theme::base().set(k, value)?;
                self.colors.push((k.to_string(), value.to_string()));
            }
            _ => return Err(format!("setting {key:?} has no field (config.rs)")),
        }
        Ok(())
    }

    pub fn value(&self, key: &str) -> Option<String> {
        let b = |v: bool| v.to_string();
        Some(match key {
            "window-padding-x" => fmt_num(self.window_padding_x),
            "window-padding-y" => fmt_num(self.window_padding_y),
            "window-padding" if self.window_padding_x == self.window_padding_y => fmt_num(self.window_padding_x),
            "window-padding" => String::new(),
            "window-padding-balance" => b(self.padding_balance),
            "window-padding-color" => match self.padding_color {
                PaddingColor::Background => "background",
                PaddingColor::Extend => "extend",
                PaddingColor::ExtendAlways => "extend-always",
            }
            .into(),
            "decorations" => match self.decorations {
                Decorations::Auto => "auto",
                Decorations::Native => "native",
                Decorations::Integrated => "integrated",
                Decorations::None => "none",
            }
            .into(),
            "settings-button" => match self.settings_button {
                SettingsButton::Auto => "auto",
                SettingsButton::Always => "always",
                SettingsButton::Never => "never",
            }
            .into(),
            "scrollback-limit" => self.scrollback_limit.to_string(),
            "restore-tabs" => b(self.restore_tabs),
            "start-folder" => match self.start_folder {
                StartFolder::Auto => "auto",
                StartFolder::Home => "home",
                StartFolder::Launch => "launch",
            }
            .into(),
            "new-tab-folder" => if self.new_tab_home { "home" } else { "active" }.into(),
            "restore-claude" => (if self.restore_claude { "resume" } else { "shell" }).into(),
            "restore-claude-args" => (if self.restore_claude_args { "saved" } else { "none" }).into(),
            "sidebar" => (if self.sidebar_auto { "auto" } else { "hide" }).into(),
            "sidebar-width" => self.sidebar_width.to_string(),
            "sidebar-min-cols" => self.sidebar_min_cols.to_string(),
            "pane-min-cols" => self.pane_min_cols.to_string(),
            "tab-max-width" => self.tab_max_width.to_string(),
            "git-strip" => (if self.git_strip { "auto" } else { "off" }).into(),
            "sidebar-panel" => (if self.sidebar_panel { "on" } else { "off" }).into(),
            "sidebar-key" => (if self.sidebar_key_tab { "tab" } else { "all" }).into(),
            k if side_kind(k).is_some() => b(self.sidebar_on[side_kind(k).unwrap_or_default()]),
            "sidebar-agents" => b(self.sidebar_agents),
            "sidebar-files" => b(self.sidebar_files),
            "sidebar-workers" => b(self.sidebar_workers),
            "sidebar-log" => b(self.sidebar_log),
            "sidebar-devices" => b(self.sidebar_devices),
            "sidebar-devices-recent" => self.sidebar_devices_recent.to_string(),
            "sidebar-devices-colors" => (if self.sidebar_devices_grey { "grey" } else { "color" }).into(),
            "transfer-tool" => self.transfer_tool.name().into(),
            "transfer-parallel" => self.transfer_parallel.to_string(),
            "sidebar-fold-empty" => (if self.sidebar_fold_empty { "on" } else { "off" }).into(),
            "diff-view" => match self.diff_view {
                DiffViewSetting::Auto => "auto",
                DiffViewSetting::Split => "split",
                DiffViewSetting::Stacked => "stacked",
            }
            .into(),
            "diff-split-cols" => self.diff_split_cols.to_string(),
            "diff-after-edit" => b(self.diff_after_edit),
            "diff-syntax" => (if self.diff_syntax { "on" } else { "off" }).into(),
            "diff-dock" => (if self.diff_dock { "auto" } else { "off" }).into(),
            "inline-diff" => (if self.inline_split { "split" } else { "unified" }).into(),
            "inline-diff-min-cols" => self.inline_min_cols.to_string(),
            "engine" => self.engine.name().into(),
            "claude-integration" => b(self.claude_integration),
            "shell-integration" => (if self.shell_integration { "auto" } else { "off" }).into(),
            "ide-integration" => b(self.ide_integration),
            "program-status" => (if self.program_status { "on" } else { "off" }).into(),
            "programs" => (if self.programs { "on" } else { "off" }).into(),
            "program-colour" => match self.program_colour {
                ProgramColour::Off => "off",
                ProgramColour::Dot => "dot",
                ProgramColour::Line => "line",
            }
            .into(),
            "mac-keys" => match self.mac_keys {
                KeySet::Command => "command",
                KeySet::Control => "control",
            }
            .into(),
            "copy-on-select" => match self.copy_on_select {
                CopyOnSelect::Off => "false",
                CopyOnSelect::Primary => "true",
                CopyOnSelect::Both => "clipboard",
            }
            .into(),
            "selection-clear-on-typing" => b(self.selection_clear_on_typing),
            "selection-esc" => match self.selection_esc {
                SelectionEsc::Clear => "clear",
                SelectionEsc::ClearAndSend => "clear-and-send",
            }
            .into(),
            "selection-word-chars" => self.selection_word_chars.clone(),
            "worker-command" => self.worker_command.clone(),
            "new-tab-program" => self.new_tab_program.clone(),
            "merge-gate" => self.merge_gate.clone(),
            "tailnet-listen" => match self.tailnet.mode {
                haetty_daemon::tailnet::Mode::Off => "off",
                haetty_daemon::tailnet::Mode::On => "on",
                haetty_daemon::tailnet::Mode::Observe => "observe",
            }
            .into(),
            "tailnet-port" => self.tailnet.port.to_string(),
            "tailnet-discover" => (if self.tailnet_discover { "on" } else { "off" }).into(),
            "desktop-input" => (if self.desktop_input { "on" } else { "off" }).into(),
            "opencode-events" => if self.opencode.on { "on" } else { "off" }.into(),
            "opencode-port" => self.opencode.port.to_string(),
            "tailnet-allow" => self.tailnet.allow.join(", "),
            "notifications" => b(self.notifications),
            "observe-new-tabs" => b(self.observe_new_tabs),
            "observe-workers" => b(self.observe_workers),
            "token-status" => b(self.token_status),
            "clear-hint" => self.clear_hint.to_string(),
            "context-window" => self.context_window.to_string(),
            "saving-mode" => b(self.saving_mode),
            "theme" => self.theme.clone(),
            "minimum-contrast" => fmt_f32(self.minimum_contrast),
            "font-family" => self.font_family.clone().unwrap_or_default(),
            "font-size" => fmt_num(self.font_size),
            "update-check" => b(self.update_check),
            "update-channel" => "stable".into(),
            "update-url" => self.update_url.clone(),
            "update-keep" => self.update_keep.to_string(),
            "machine-name" => self.machine_name.clone(),
            "mcp-task-repos" => self.mcp_task_repos.join(", "),
            "git-repos" => self.git_repos.join(", "),
            "git-github-hosts" => self.git_github_hosts.join(", "),
            "git-gitlab-hosts" => self.git_gitlab_hosts.join(", "),
            "profile-order" => self.profile_order.join(", "),
            "mcp-task-start" => (if self.mcp_task_at_once { "at-once" } else { "held" }).into(),
            "orch" => (if self.orch.on { "on" } else { "off" }).into(),
            "orch-active" => self.orch.active.to_string(),
            "orch-open" => self.orch.open.to_string(),
            "orch-per-hour" => self.orch.per_hour.to_string(),
            "orch-max-attempts" => self.orch.max_attempts.to_string(),
            "orch-start-grace" => self.orch.start_grace_s.to_string(),
            k if k.starts_with("orch-resource.") => {
                self.orch.resources.get(&k["orch-resource.".len()..]).map(u32::to_string)?
            }
            k if theme::KEYS.contains(&k) && k != "palette" => {
                self.colors.iter().rev().find(|(ck, _)| ck == k).map(|(_, v)| v.clone()).unwrap_or_default()
            }
            _ => return None,
        })
    }

    pub fn resolve_theme(&self, config_dir: &Path) -> (Theme, Vec<String>) {
        let mut msgs = vec![];
        let mut t = match theme::load(&self.theme, Some(config_dir), Some(&config_dir.join("themes"))) {
            Ok((t, bad)) => {
                msgs.extend(bad);
                t
            }
            Err(e) => {
                msgs.push(format!("{e}; using {:?}", theme::DEFAULT_THEME));
                Theme::default()
            }
        };
        for (k, v) in &self.colors {
            if let Err(e) = t.set(k, v) {
                msgs.push(e);
            }
        }
        (t, msgs)
    }

    fn set_profile(&mut self, rest: &str, value: &str) -> Result<(), String> {
        let bad = || {
            format!(
                "unknown setting \"profile.{rest}\" (profile.NAME.command, profile.NAME.title or profile.NAME.hidden)"
            )
        };
        let (name, field) = rest.rsplit_once('.').filter(|(n, _)| !n.is_empty()).ok_or_else(bad)?;
        if !crate::shells::valid_name(name) {
            return Err(format!("profile.{name}: a profile name has letters, digits, \".\", \"_\" and \"-\" only"));
        }
        let name = name.to_ascii_lowercase();
        let v = value.trim().to_string();
        match field {
            "command" => {
                if v.is_empty() {
                    return Err(format!("profile.{name}.command is empty: write a program, or leave the line out"));
                }
                if let Some(e) = crate::newtab::words_problem(&command_words(&v)) {
                    return Err(e.replace("new-tab-program", &format!("profile.{name}.command")));
                }
            }
            "title" => {
                if v.chars().any(char::is_control) {
                    return Err(format!("profile.{name}.title has a control character"));
                }
            }
            "hidden" => {
                if parse_bool(&v).is_none() {
                    return Err(format!("profile.{name}.hidden is true or false, not {v:?}"));
                }
            }
            _ => return Err(bad()),
        }
        let i = match self.profiles.iter().position(|p| p.name == name) {
            Some(i) => i,
            None => {
                self.profiles.push(crate::profiles::ProfileDef { name, ..Default::default() });
                self.profiles.len() - 1
            }
        };
        let p = &mut self.profiles[i];
        match field {
            "command" => p.command = v,
            "title" => p.title = v,
            _ => p.hidden = parse_bool(&v) == Some(true),
        }
        Ok(())
    }

    pub fn profile_listing(&self, found: &[crate::shells::Found]) -> crate::profiles::Listing {
        crate::profiles::build(&self.profiles, &self.profile_order, found)
    }

    fn set_ssh_host(&mut self, rest: &str, value: &str) -> Result<(), String> {
        let bad = || {
            format!(
                "unknown setting \"ssh-host.{rest}\" (ssh-host.NAME.dir, ssh-host.NAME.command, ssh-host.NAME.daemon, \
                 ssh-host.NAME.desktop, ssh-host.NAME.desktop-input, ssh-host.NAME.shell, ssh-host.NAME.messages, ssh-host.NAME.messages-bypass, \
                 ssh-host.NAME.dispatch, ssh-host.NAME.max-workers or ssh-host.NAME.priority)"
            )
        };
        let (name, field) = rest.rsplit_once('.').filter(|(n, _)| !n.is_empty()).ok_or_else(bad)?;
        if reserved_host_name(name) {
            return Err(format!("ssh-host.{name}: \"auto\" and \"any\" are words of --host, not host names"));
        }
        let v = value.trim().to_string();
        let h = self.ssh_hosts.entry(name.to_string()).or_default();
        match field {
            "dir" => h.dir = v,
            "command" => h.command = v,
            "daemon" => match v.to_lowercase().as_str() {
                "yes" | "true" | "1" => h.daemon = true,
                "no" | "false" | "0" => h.daemon = false,
                _ => return Err(format!("ssh-host.{name}.daemon is yes or no, not {v:?}")),
            },
            "desktop" => match v.to_lowercase().as_str() {
                "yes" | "true" | "1" => h.desktop = true,
                "no" | "false" | "0" => h.desktop = false,
                _ => return Err(format!("ssh-host.{name}.desktop is yes or no, not {v:?}")),
            },
            "desktop-input" => match v.to_lowercase().as_str() {
                "yes" | "true" | "1" => h.desktop_input = true,
                "no" | "false" | "0" => h.desktop_input = false,
                _ => return Err(format!("ssh-host.{name}.desktop-input is yes or no, not {v:?}")),
            },
            "messages" => {
                h.messages = haetty_cc::msg::Mode::parse(&v)
                    .ok_or_else(|| format!("ssh-host.{name}.messages is off, receive, send or both, not {v:?}"))?
            }
            "messages-bypass" => match v.to_lowercase().as_str() {
                "yes" | "true" | "1" => h.messages_bypass = true,
                "no" | "false" | "0" => h.messages_bypass = false,
                _ => return Err(format!("ssh-host.{name}.messages-bypass is yes or no, not {v:?}")),
            },
            "dispatch" => match v.to_lowercase().as_str() {
                "yes" | "true" | "1" => h.dispatch = true,
                "no" | "false" | "0" => h.dispatch = false,
                _ => return Err(format!("ssh-host.{name}.dispatch is yes or no, not {v:?}")),
            },
            "shell" => {
                h.shell = match v.to_lowercase().as_str() {
                    "posix" => RemoteShell::Posix,
                    "cmd" => RemoteShell::Cmd,
                    "powershell" => RemoteShell::PowerShell,
                    _ => return Err(format!("ssh-host.{name}.shell is posix, cmd or powershell, not {v:?}")),
                }
            }
            "max-workers" => {
                h.max_workers = match v.to_lowercase().as_str() {
                    "none" | "" => None,
                    n => match n.parse::<u32>() {
                        Ok(n) if n >= 1 => Some(n),
                        _ => return Err(format!("ssh-host.{name}.max-workers is a number from 1 or none, not {v:?}")),
                    },
                }
            }
            "priority" => match v.parse::<i32>() {
                Ok(n) if (-100..=100).contains(&n) => h.priority = n,
                _ => return Err(format!("ssh-host.{name}.priority is a whole number from -100 to 100, not {v:?}")),
            },
            _ => return Err(bad()),
        }
        Ok(())
    }

    fn set_orch_resource(&mut self, name: &str, value: &str) -> Result<(), String> {
        haetty_orch::queue::check_name("resource", name).map_err(|e| format!("orch-resource.{name}: {e}"))?;
        match value.trim().parse::<u32>() {
            Ok(n) if n <= 64 => {
                self.orch.resources.insert(name.to_string(), n);
                Ok(())
            }
            _ => Err(format!("orch-resource.{name} is a whole number from 0 to 64, not {:?}", value.trim())),
        }
    }

    pub fn ssh_host(&self, name: &str) -> SshHost {
        self.ssh_hosts.get(name).cloned().unwrap_or_default()
    }

    pub fn machine_name(&self) -> String {
        let own = self.machine_name.trim();
        if own.is_empty() {
            system_name()
        } else {
            own.to_string()
        }
    }

    pub fn key_set(&self) -> KeySet {
        if cfg!(target_os = "macos") {
            self.mac_keys
        } else {
            KeySet::Control
        }
    }

    pub fn apply_file(&mut self, text: &str, keys: &mut crate::keymap::Keymap) -> Vec<String> {
        self.read_lines(text, keys).iter().map(Ignored::to_string).collect()
    }

    pub fn read_lines(&mut self, text: &str, keys: &mut crate::keymap::Keymap) -> Vec<Ignored> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut bad = vec![];
        for (n, kv) in theme::lines(text) {
            let key = kv.as_ref().map(|(k, _)| k.to_string()).unwrap_or_default();
            let r = kv.and_then(|(k, v)| match k {
                "keybind" => keys.apply(v),
                "worker-command" | "merge-gate" | "new-tab-program" => {
                    self.set(k, words_as_written(text, n).unwrap_or(v))
                }
                k if k.starts_with("profile.") && k.ends_with(".command") => {
                    self.set(k, words_as_written(text, n).unwrap_or(v))
                }
                k if crate::panelview::is_panel_key(k) => Ok(()),
                _ => self.set(k, v),
            });
            if let Err(why) = r {
                bad.push(Ignored { line: n, key, why });
            }
        }
        bad
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ignored {
    pub line: usize,
    pub key: String,
    pub why: String,
}

impl std::fmt::Display for Ignored {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.why)
    }
}

pub fn log_ignored(list: &[Ignored]) {
    for b in list {
        log::warn!("{}: {b} (ignored)", file_path().display());
    }
}

pub fn ignored_hint(list: &[Ignored]) -> Option<String> {
    let first = list.first()?;
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_');
    let mut s = format!("config line {} ignored", first.line);
    if (1..=40).contains(&first.key.len()) && first.key.chars().all(plain) {
        s.push_str(&format!(": {}", first.key));
    }
    if list.len() > 1 {
        s.push_str(&format!(" · {} more", list.len() - 1));
    }
    Some(s)
}

pub fn start_hint(list: &[Ignored], first: Option<String>) -> Option<String> {
    let parts: Vec<String> = ignored_hint(list).into_iter().chain(first).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

pub fn newly_ignored(old: &[Ignored], new: &[Ignored]) -> bool {
    let said = |list: &[Ignored]| list.iter().map(|b| (b.key.clone(), b.why.clone())).collect::<Vec<_>>();
    !new.is_empty() && said(old) != said(new)
}

pub fn reload_note(what: &str, changed: bool, list: &[Ignored]) -> String {
    let read = format!("{what}: {}", if changed { "applied" } else { "no change" });
    match ignored_hint(list) {
        Some(h) => format!("{h} · {read}"),
        None => read,
    }
}

fn words_as_written(text: &str, line: usize) -> Option<&str> {
    let v = text.lines().nth(line.checked_sub(1)?)?.split_once('=')?.1.trim();
    let doubled = v.len() >= 4 && v.starts_with("\"\"") && v.ends_with("\"\"");
    Some(if doubled { &v[1..v.len() - 1] } else { v })
}

pub fn file_path() -> std::path::PathBuf {
    haetty_proto::paths::config_dir().join("config")
}

pub fn file_mtime() -> Option<std::time::SystemTime> {
    std::fs::metadata(file_path()).and_then(|m| m.modified()).ok()
}

pub fn programs_on() -> bool {
    reread(&[]).0.programs
}

pub fn reread(settings: &[(String, String)]) -> (Config, Vec<Ignored>) {
    let mut c = Config::default();
    let mut bad = vec![];
    if let Ok(text) = std::fs::read_to_string(file_path()) {
        bad = c.read_lines(&text, &mut crate::keymap::Keymap::default());
    }
    for (k, v) in settings {
        let _ = c.set(k, v);
    }
    (c, bad)
}

pub const CHILD_MARKERS: [&str; 8] = haetty_core::CHILD_MARKERS;

pub fn child_env(inherited: Vec<(String, String)>, saving: bool) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = inherited
        .into_iter()
        .filter(|(k, _)| !CHILD_MARKERS.contains(&k.as_str()))
        .filter(|(k, _)| !haetty_core::TERMINAL_ENV.iter().any(|(t, _)| t == k))
        .map(|(k, v)| {
            let path = if cfg!(windows) { k.eq_ignore_ascii_case("PATH") } else { k == "PATH" };
            let v = if path { path_once(&v, cfg!(windows)) } else { v };
            (k, v)
        })
        .collect();
    if saving {
        saving_env(&mut env);
    }
    env
}

pub fn path_once(value: &str, windows: bool) -> String {
    let sep = if windows { ";" } else { ":" };
    let key = |e: &str| match windows {
        true => e.trim_end_matches(['\\', '/']).to_ascii_lowercase(),
        false => e.to_string(),
    };
    let mut seen = std::collections::HashSet::new();
    value.split(sep).filter(|e| seen.insert(key(e))).collect::<Vec<_>>().join(sep)
}

pub fn home_folder() -> Option<String> {
    let home = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var(home).ok().filter(|h| !h.is_empty())
}

pub fn tab_folder(
    own: Option<String>,
    first: bool,
    new_tab_home: bool,
    active: Option<String>,
    start: Option<String>,
    home: Option<String>,
) -> Option<String> {
    own.or_else(|| match (first, new_tab_home) {
        (true, _) => start,
        (false, true) => home.or(start),
        (false, false) => active.or(start),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartFolder {
    Auto,
    Home,
    Launch,
}

impl StartFolder {
    pub fn at_home(self, from_terminal: bool) -> bool {
        match self {
            StartFolder::Auto => !from_terminal,
            StartFolder::Home => true,
            StartFolder::Launch => false,
        }
    }
}

pub fn start_folder(
    at_home: bool,
    cwd: Option<std::path::PathBuf>,
    system_root: Option<&str>,
    home: Option<&str>,
) -> Option<String> {
    if let Some(h) = home.filter(|_| at_home) {
        return Some(h.to_string());
    }
    let cwd = cwd.map(|d| d.to_string_lossy().into_owned())?;
    let plain = |p: &str| p.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase();
    let inherited = system_root.map(plain).is_some_and(|root| {
        let here = plain(&cwd);
        [root.clone(), format!("{root}\\system32"), format!("{root}\\syswow64")].contains(&here)
    });
    match home {
        Some(h) if inherited => Some(h.to_string()),
        _ => Some(cwd),
    }
}

pub const SAVING_ENV: [(&str, &str); 2] = [("BASH_MAX_OUTPUT_LENGTH", "12000"), ("MAX_MCP_OUTPUT_TOKENS", "12000")];

pub fn saving_env(env: &mut Vec<(String, String)>) {
    for (key, value) in SAVING_ENV {
        match env.iter_mut().find(|(k, _)| k == key) {
            Some(entry) => entry.1 = value.to_string(),
            None => env.push((key.to_string(), value.to_string())),
        }
    }
}

pub fn parse_bool(v: &str) -> Option<bool> {
    match v {
        "true" | "yes" | "1" | "on" => Some(true),
        "false" | "no" | "0" | "off" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (Config, Vec<Ignored>) {
        let mut c = Config::default();
        let bad = c.read_lines(text, &mut crate::keymap::Keymap::default());
        (c, bad)
    }

    #[test]
    fn on_and_off_are_booleans_and_change_no_other_setting() {
        for (word, want) in [("on", true), ("off", false), ("true", true), ("no", false), ("1", true)] {
            let (c, bad) = read(&format!("claude-integration = {word}\n"));
            assert!(bad.is_empty(), "{word}: {bad:?}");
            assert_eq!(c.claude_integration, want, "{word}");
        }
        for word in ["On", "OFF", "of", "auto", ""] {
            assert_eq!(read(&format!("claude-integration = {word}\n")).1.len(), 1, "{word:?}");
        }
        for s in SETTINGS.iter().filter(|s| s.kind == Kind::Bool) {
            assert_eq!(s.check("on"), Ok(Value::Bool(true)), "{}", s.key);
            assert_eq!(s.check("off"), Ok(Value::Bool(false)), "{}", s.key);
        }
        for s in SETTINGS.iter() {
            let Kind::Choice(list) = s.kind else { continue };
            for word in ["on", "off", "true", "false", "auto"] {
                let want = list.iter().copied().find(|c| *c == word).map(Value::Choice);
                assert_eq!(s.check(word).ok(), want, "{} = {word}", s.key);
            }
        }
        let (c, bad) = read("shell-integration = off\n");
        assert!(bad.is_empty() && !c.shell_integration);
        let (c, bad) = read("shell-integration = auto\n");
        assert!(bad.is_empty() && c.shell_integration);
        let (c, bad) = read("shell-integration = on\n");
        assert_eq!((c.shell_integration, bad.len()), (Config::default().shell_integration, 1), "auto or off only");
    }

    #[test]
    fn an_ignored_line_is_named_without_its_value() {
        let (_, none) = read("claude-integration = off\n");
        assert_eq!(ignored_hint(&none), None);
        let (_, one) = read("# first\n\nclaude-integration = hunter2\n");
        assert_eq!(ignored_hint(&one).as_deref(), Some("config line 3 ignored: claude-integration"));
        let (_, three) = read("sidebar = maybe\nno-such-key = hunter2\nfont-size = hunter2\n");
        assert_eq!(ignored_hint(&three).as_deref(), Some("config line 1 ignored: sidebar · 2 more"));
        for text in ["hunter2\n", "SGVsbG8gd29ybGQ=\n", "a key\u{202e} = 1\n"] {
            let (_, bad) = read(text);
            assert_eq!(ignored_hint(&bad).as_deref(), Some("config line 1 ignored"), "{text:?}");
        }
        let (_, long) = read(&format!("{} = 1\n", "k".repeat(41)));
        assert_eq!(ignored_hint(&long).as_deref(), Some("config line 1 ignored"));
        assert!(one[0].to_string().starts_with("line 3: invalid value"), "the log keeps its reason: {}", one[0]);
    }

    #[test]
    fn every_new_window_names_the_ignored_lines_at_its_start_before_a_first_hint() {
        let (_, bad) = read("sidebar = maybe\n");
        let said = "config line 1 ignored: sidebar";
        assert_eq!(start_hint(&bad, Some("settings moved".into())), Some(format!("{said} · settings moved")));
        assert_eq!(start_hint(&bad, None).as_deref(), Some(said), "a later window has no first hint and says it too");
        assert_eq!(start_hint(&[], Some("settings moved".into())).as_deref(), Some("settings moved"));
        assert_eq!(start_hint(&[], None), None);
    }

    #[test]
    fn the_same_ignored_lines_are_said_once() {
        let list = |text: &str| read(text).1;
        let (one, moved) = (list("sidebar = x\n"), list("# a line above\nsidebar = x\n"));
        let two = list("sidebar = x\nfont-size = y\n");
        assert!(newly_ignored(&[], &one));
        assert!(!newly_ignored(&one, &one) && !newly_ignored(&one, &moved), "only its number changed");
        assert!(newly_ignored(&one, &two) && newly_ignored(&two, &one));
        assert!(newly_ignored(&one, &list("sidebar = z\n")), "another wrong value");
        assert!(!newly_ignored(&one, &[]) && !newly_ignored(&[], &[]), "nothing left to say");
    }

    #[test]
    fn reading_the_config_again_by_hand_always_names_the_ignored_lines() {
        let (_, bad) = read("sidebar = x\n");
        assert_eq!(reload_note("config reloaded", true, &[]), "config reloaded: applied");
        assert_eq!(reload_note("config read again", false, &[]), "config read again: no change");
        assert_eq!(
            reload_note("config reloaded", false, &bad),
            "config line 1 ignored: sidebar · config reloaded: no change"
        );
    }

    #[test]
    fn start_folder_auto_is_the_default_keeps_a_terminal_s_folder_and_a_written_value_wins() {
        use std::path::PathBuf;
        let c = Config::default();
        assert_eq!(c.start_folder, StartFolder::Auto);
        assert_eq!(c.value("start-folder").as_deref(), Some("auto"));
        assert_eq!(Setting::find("start-folder").map(|s| (s.panel, s.cli, s.when)), Some((true, true, When::Live)));
        let cases = [
            (StartFolder::Auto, true, false),
            (StartFolder::Auto, false, true),
            (StartFolder::Home, true, true),
            (StartFolder::Home, false, true),
            (StartFolder::Launch, true, false),
            (StartFolder::Launch, false, false),
        ];
        for (mode, terminal, home) in cases {
            assert_eq!(mode.at_home(terminal), home, "{mode:?} from a terminal: {terminal}");
        }
        let first = |mode: StartFolder, terminal: bool, cwd: &str| {
            start_folder(mode.at_home(terminal), Some(PathBuf::from(cwd)), Some(r"C:\WINDOWS"), Some(r"C:\Users\p"))
        };
        assert_eq!(first(StartFolder::Auto, true, r"C:\repo").as_deref(), Some(r"C:\repo"), "cd repo, then haetty");
        assert_eq!(first(StartFolder::Auto, false, r"C:\repo").as_deref(), Some(r"C:\Users\p"), "a shortcut");
        assert_eq!(first(StartFolder::Auto, true, r"C:\WINDOWS\system32").as_deref(), Some(r"C:\Users\p"));
        assert_eq!(first(StartFolder::Home, true, r"C:\repo").as_deref(), Some(r"C:\Users\p"), "written home wins");
        assert_eq!(first(StartFolder::Launch, false, r"C:\repo").as_deref(), Some(r"C:\repo"), "written launch wins");
        for cwd in [Some(r"C:\proj"), Some(r"C:\WINDOWS\system32"), Some("/usr/src"), None] {
            let got = start_folder(true, cwd.map(PathBuf::from), Some(r"C:\WINDOWS"), Some(r"C:\Users\p"));
            assert_eq!(got.as_deref(), Some(r"C:\Users\p"), "{cwd:?}");
        }
        assert_eq!(
            start_folder(true, Some(PathBuf::from("/srv/x")), None, Some("/home/p")).as_deref(),
            Some("/home/p")
        );
        assert_eq!(start_folder(true, Some(PathBuf::from("/srv/x")), None, None).as_deref(), Some("/srv/x"), "no home");
        let mut c = Config::default();
        for (v, want) in [("launch", StartFolder::Launch), ("home", StartFolder::Home), ("auto", StartFolder::Auto)] {
            c.set("start-folder", v).unwrap();
            assert_eq!((c.start_folder, c.value("start-folder").as_deref()), (want, Some(v)));
            let written = crate::config_edit::edit_text("", "start-folder", Some(v));
            let mut read = Config::default();
            read.apply_file(&written, &mut crate::keymap::Keymap::default());
            assert_eq!(read.start_folder, want, "{written}");
        }
        c.set("start-folder", "home").unwrap();
        assert!(c.set("start-folder", "~").is_err());
        assert_eq!(c.start_folder, StartFolder::Home, "a refused value changes nothing");
    }

    #[test]
    fn new_tab_folder_follows_the_active_tab_by_default_and_home_is_a_choice() {
        let c = Config::default();
        assert!(!c.new_tab_home);
        assert_eq!(c.value("new-tab-folder").as_deref(), Some("active"));
        assert_eq!(Setting::find("new-tab-folder").map(|s| (s.panel, s.cli, s.when)), Some((true, true, When::Live)));
        let mut c = Config::default();
        c.set("new-tab-folder", "home").unwrap();
        assert!(c.new_tab_home);
        assert!(c.set("new-tab-folder", "start").is_err());
        assert!(c.new_tab_home, "a refused value changes nothing");
        let written = crate::config_edit::edit_text("", "new-tab-folder", Some("home"));
        let mut read = Config::default();
        read.apply_file(&written, &mut crate::keymap::Keymap::default());
        assert!(read.new_tab_home, "{written}");

        let s = |v: &str| Some(v.to_string());
        let pick = |own: Option<String>, first: bool, home_choice: bool, active: Option<String>| {
            tab_folder(own, first, home_choice, active, s("/start"), s("/home/p"))
        };
        assert_eq!(pick(None, false, false, s("/repo")), s("/repo"), "default: the active tab's folder");
        assert_eq!(pick(None, false, false, None), s("/start"), "an active tab without a folder: the start folder");
        assert_eq!(pick(None, false, true, s("/repo")), s("/home/p"), "home: always home");
        assert_eq!(pick(None, true, true, s("/repo")), s("/start"), "the first tab follows start-folder");
        assert_eq!(pick(None, true, false, None), s("/start"));
        assert_eq!(
            tab_folder(None, false, true, s("/repo"), s("/start"), None),
            s("/start"),
            "no home: the start folder"
        );
        for home_choice in [false, true] {
            for first in [false, true] {
                assert_eq!(
                    pick(s("/w/task-1"), first, home_choice, s("/repo")),
                    s("/w/task-1"),
                    "a tab with its own folder (worker, restored, remote) keeps it"
                );
            }
        }
    }

    #[test]
    fn a_window_started_in_the_system_folder_opens_its_first_tab_at_home() {
        use std::path::PathBuf;
        let at = |cwd: &str| start_folder(false, Some(PathBuf::from(cwd)), Some(r"C:\WINDOWS"), Some(r"C:\Users\p"));
        for system in [r"C:\WINDOWS\system32", r"C:\Windows\System32\", r"c:/windows/SysWOW64", r"C:\WINDOWS"] {
            assert_eq!(at(system).as_deref(), Some(r"C:\Users\p"), "{system}");
        }
        for kept in [r"C:\proj", r"C:\Windows\System32\drivers", r"C:\WINDOWS.old", r"D:\Windows\System32"] {
            assert_eq!(at(kept).as_deref(), Some(kept), "{kept}");
        }
        let without_home = start_folder(false, Some(PathBuf::from(r"C:\WINDOWS\system32")), Some(r"C:\WINDOWS"), None);
        assert_eq!(without_home.as_deref(), Some(r"C:\WINDOWS\system32"), "no home: the folder as it is");
        assert_eq!(start_folder(false, Some(PathBuf::from("/usr")), None, Some("/home/p")).as_deref(), Some("/usr"));
        assert_eq!(start_folder(false, None, Some(r"C:\WINDOWS"), Some(r"C:\Users\p")), None);
    }

    #[test]
    fn a_worker_command_quoted_as_a_whole_is_named_with_its_fix() {
        let words = |v: &str| {
            let mut c = Config::default();
            c.set("worker-command", v).unwrap();
            c.worker_words()
        };
        let none = |_: &str| false;
        let note = one_word_note(&words("\"claude --model opus\""), none).expect("one word with a space, no such file");
        assert!(
            note.contains("\"claude --model opus\"") && note.contains("worker-command = claude --model opus"),
            "{note}"
        );
        assert!(!note.contains('\n'), "one line: {note}");
        assert_eq!(
            one_word_note(&words("\"/opt/새 폴더/claude\""), |w| w == "/opt/새 폴더/claude"),
            None,
            "a file of that name"
        );
        assert_eq!(one_word_note(&words("claude --model opus"), none), None, "three words");
        assert_eq!(
            one_word_note(&words("\"/opt/my dir/claude\" --model opus"), none),
            None,
            "a quoted path and its arguments"
        );
        assert_eq!(one_word_note(&words("claude"), none), None, "no space");
        assert_eq!(one_word_note(&[], none), None);
    }

    #[test]
    fn the_sidebar_panel_is_off_until_the_person_says_on_and_its_views_come_from_the_file_only() {
        let mut c = Config::default();
        assert!(!c.sidebar_panel);
        assert_eq!(c.value("sidebar-panel").as_deref(), Some("off"));
        c.set("sidebar-panel", "on").unwrap();
        assert!(c.sidebar_panel);
        assert!(c.set("sidebar-panel", "auto").is_err());
        assert!(c.sidebar_panel, "a refused value changes nothing");
        assert!(c.set("panel-view.x.kind", "workflow").unwrap_err().contains("own config file"));
        assert!(c.set("panel-view-order", "todo").is_err());
        let mut keys = crate::keymap::Keymap::default();
        let bad = c.apply_file("panel-view.x.kind = todo\npanel-view-order = x\nsidebar-panel = off\n", &mut keys);
        assert!(bad.is_empty(), "{bad:?}");
        assert!(!c.sidebar_panel);
    }

    #[test]
    fn the_git_strip_is_off_until_the_person_says_auto() {
        let mut c = Config::default();
        assert!(!c.git_strip);
        assert_eq!(c.value("git-strip").as_deref(), Some("off"));
        c.set("git-strip", "auto").unwrap();
        assert!(c.git_strip);
        assert_eq!(c.value("git-strip").as_deref(), Some("auto"));
        assert!(c.set("git-strip", "on").is_err());
        assert!(c.git_strip, "a refused value changes nothing");
        c.set("git-strip", "off").unwrap();
        assert!(!c.git_strip);
        let s = Setting::find("git-strip").unwrap();
        assert_eq!((s.default, s.when, s.cli), ("off", When::Live, true));
    }

    #[test]
    fn settings_table_and_parser_agree() {
        let mut seen = std::collections::HashSet::new();
        let mut c = Config::default();
        for s in SETTINGS {
            assert!(seen.insert(s.key), "{} twice", s.key);
            if s.key == "keybind" {
                continue;
            }
            assert!(
                !matches!(c.set(s.key, "\u{1}"), Err(e) if e.starts_with("unknown setting") || e.contains("no field")),
                "{}: unknown to set()",
                s.key
            );
            if s.kind == Kind::Repeat || !s.panel {
                continue;
            }
            assert!(s.line.len() <= 90 && !s.line.contains('`'), "{}: the panel's line is one plain line", s.key);
            let mut d = Config::default();
            if !s.default.is_empty() {
                d.set(s.key, s.default).unwrap();
                assert_eq!(d, Config::default(), "{}: the default {:?} is not Config::default()", s.key, s.default);
            }
            assert_eq!(Config::default().value(s.key).as_deref(), Some(s.default), "{}: value() of the default", s.key);
        }
        let mut c2 = Config::default();
        for (k, v) in [
            ("window-padding-x", "12.5"),
            ("font-size", "13"),
            ("minimum-contrast", "4.5"),
            ("theme", "haetty classic"),
            ("background", "#102030"),
            ("font-family", "Noto Sans Mono"),
            ("scrollback-limit", "4_000_000"),
            ("settings-button", "never"),
        ] {
            c2.set(k, v).unwrap();
            let back = c2.value(k).unwrap();
            let mut c3 = c2.clone();
            c3.set(k, &back).unwrap();
            assert_eq!(c3.value(k), Some(back), "{k}");
        }
        assert_eq!(c2.value("scrollback-limit").as_deref(), Some("4000000"));
        assert_eq!(c2.value("minimum-contrast").as_deref(), Some("4.5"));
        assert!(c.set("keybind", "x").unwrap_err().starts_with("unknown setting"), "keybind is the file's own");
        let mc = Setting::find("minimum-contrast").unwrap();
        assert_eq!(mc.check("40"), Ok(Value::Number(21.0)), "the file clamps, as Ghostty");
        assert_eq!(mc.check_strict("40").unwrap_err(), "a number from 1 to 21");
        assert_eq!(Setting::find("context-window").unwrap().check_strict("5").unwrap_err(), "a whole number from 1000");
        assert!(Setting::find("background").unwrap().check_strict("nope").is_err());
        assert_eq!(
            Setting::find("clear-hint").unwrap().check_strict("2.5").unwrap_err(),
            "a whole number from 0 to 100"
        );
        let h = help_lines();
        assert!(
            h.contains("--worker-command")
                && h.contains("keybind (file only)")
                && !h.contains('`')
                && !h.contains("](#"),
            "{h}"
        );
    }

    #[test]
    fn the_opencode_port_row_reads_the_same_on_every_platform() {
        let row = SETTINGS.iter().find(|s| s.key == "opencode-port").unwrap();
        assert_eq!(row.shown_default(), "`49374` (Windows: `28894`)");
        assert!(row.default == "49374" || row.default == "28894");
    }

    #[test]
    fn readme_config_table_is_generated() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md");
        let Ok(readme) = std::fs::read_to_string(path) else {
            eprintln!("SKIP: {path} not found");
            return;
        };
        let (a, b) = ("<!-- config-table:start", "<!-- config-table:end -->");
        let i = readme.find(a).expect("README.md: config-table:start marker");
        let i = i + readme[i..].find("-->\n").unwrap() + 4;
        let j = readme.find(b).expect("README.md: config-table:end marker");
        let want = markdown_table();
        if readme[i..j] != want {
            if std::env::var_os("HAETTY_UPDATE_README").is_some() {
                std::fs::write(path, format!("{}{want}{}", &readme[..i], &readme[j..])).unwrap();
                return;
            }
            panic!(
                "README.md's config table differs from config::SETTINGS; run\n  HAETTY_UPDATE_README=1 cargo test -p haetty-gui config_table\n--- README\n{}--- SETTINGS\n{want}",
                &readme[i..j]
            );
        }
    }

    #[test]
    fn diff_settings_parse_reject_and_round_trip() {
        let mut c = Config::default();
        assert_eq!((c.diff_view, c.diff_split_cols, c.diff_after_edit), (DiffViewSetting::Auto, 100, false));
        for (text, want) in
            [("split", DiffViewSetting::Split), ("stacked", DiffViewSetting::Stacked), ("auto", DiffViewSetting::Auto)]
        {
            c.set("diff-view", text).unwrap();
            assert_eq!(c.diff_view, want);
            assert_eq!(c.value("diff-view").as_deref(), Some(text));
        }
        assert!(c.set("diff-view", "both").unwrap_err().starts_with("invalid value"));
        assert_eq!(c.diff_view, DiffViewSetting::Auto, "a rejected value changes nothing");
        c.set("diff-split-cols", "40").unwrap();
        c.set("diff-split-cols", "400").unwrap();
        assert_eq!(c.value("diff-split-cols").as_deref(), Some("400"));
        for bad in ["39", "401", "wide", "2.5"] {
            assert!(c.set("diff-split-cols", bad).is_err(), "{bad}");
        }
        assert_eq!(c.diff_split_cols, 400, "a rejected value changes nothing");
        c.set("diff-after-edit", "yes").unwrap();
        assert!(c.diff_after_edit);
        assert_eq!(c.value("diff-after-edit").as_deref(), Some("true"));
        assert!(c.set("diff-after-edit", "maybe").is_err());
    }

    #[test]
    fn program_colour_parses_rejects_and_round_trips() {
        let mut c = Config::default();
        assert_eq!(c.program_colour, ProgramColour::Off);
        assert_eq!(c.value("program-colour").as_deref(), Some("off"));
        for (text, want) in [("dot", ProgramColour::Dot), ("line", ProgramColour::Line), ("off", ProgramColour::Off)] {
            c.set("program-colour", text).unwrap();
            assert_eq!(c.program_colour, want);
            assert_eq!(c.value("program-colour").as_deref(), Some(text));
        }
        c.set("program-colour", "dot").unwrap();
        assert!(c.set("program-colour", "bar").unwrap_err().starts_with("invalid value"));
        assert_eq!(c.program_colour, ProgramColour::Dot, "a rejected value changes nothing");
    }

    #[test]
    fn sidebar_fold_empty_parses_rejects_and_round_trips() {
        let mut c = Config::default();
        assert!(!c.sidebar_fold_empty);
        assert_eq!(c.value("sidebar-fold-empty").as_deref(), Some("off"));
        c.set("sidebar-fold-empty", "on").unwrap();
        assert!(c.sidebar_fold_empty);
        assert_eq!(c.value("sidebar-fold-empty").as_deref(), Some("on"));
        assert!(c.set("sidebar-fold-empty", "yes").unwrap_err().starts_with("invalid value"));
        assert!(c.sidebar_fold_empty, "a rejected value changes nothing");
        c.set("sidebar-fold-empty", "off").unwrap();
        assert!(!c.sidebar_fold_empty);
    }

    #[test]
    fn selection_esc_parses_rejects_and_round_trips() {
        let mut c = Config::default();
        assert_eq!(c.selection_esc, SelectionEsc::Clear);
        assert_eq!(c.value("selection-esc").as_deref(), Some("clear"));
        for (text, want) in [("clear-and-send", SelectionEsc::ClearAndSend), ("clear", SelectionEsc::Clear)] {
            c.set("selection-esc", text).unwrap();
            assert_eq!(c.selection_esc, want);
            assert_eq!(c.value("selection-esc").as_deref(), Some(text));
        }
        c.set("selection-esc", "clear-and-send").unwrap();
        assert!(c.set("selection-esc", "send").unwrap_err().starts_with("invalid value"));
        assert_eq!(c.selection_esc, SelectionEsc::ClearAndSend, "a rejected value changes nothing");
    }

    #[test]
    fn existing_config_files_read_as_before() {
        let defaults = Config {
            window_padding_x: 10.0,
            window_padding_y: 6.0,
            padding_balance: true,
            padding_color: PaddingColor::Extend,
            decorations: Decorations::Auto,
            scrollback_limit: 12_000_000,
            restore_tabs: true,
            start_folder: StartFolder::Auto,
            new_tab_home: false,
            restore_claude: true,
            restore_claude_args: true,
            sidebar_auto: true,
            sidebar_width: 42,
            sidebar_min_cols: 121,
            pane_min_cols: 80,
            tab_max_width: tabwidth::DEFAULT_MAX,
            git_strip: false,
            sidebar_panel: false,
            sidebar_key_tab: false,
            sidebar_on: [true; 6],
            sidebar_agents: true,
            sidebar_files: true,
            sidebar_workers: true,
            sidebar_log: true,
            sidebar_devices: true,
            sidebar_devices_recent: crate::devices::RECENT_DEFAULT,
            sidebar_devices_grey: true,
            transfer_tool: crate::transfer::ToolSetting::Auto,
            transfer_parallel: 2,
            sidebar_fold_empty: false,
            observe_new_tabs: false,
            observe_workers: false,
            token_status: false,
            clear_hint: 60,
            saving_mode: false,
            context_window: 200_000,
            claude_integration: true,
            shell_integration: true,
            ide_integration: false,
            program_status: false,
            programs: false,
            program_colour: ProgramColour::Off,
            mac_keys: KeySet::Command,
            copy_on_select: CopyOnSelect::Primary,
            selection_clear_on_typing: true,
            selection_esc: SelectionEsc::Clear,
            selection_word_chars: DEFAULT_WORD_CHARS.into(),
            worker_command: "claude".into(),
            new_tab_program: String::new(),
            profiles: vec![],
            profile_order: vec![],
            merge_gate: String::new(),
            ssh_hosts: Default::default(),
            machine_name: String::new(),
            mcp_task_repos: vec![],
            git_repos: vec![],
            git_github_hosts: vec![],
            git_gitlab_hosts: vec![],
            mcp_task_at_once: false,
            orch: Orch::default(),
            notifications: true,
            theme: "IBM 5153 CGA".into(),
            colors: vec![],
            minimum_contrast: 1.0,
            engine: haetty_core::vt::EngineKind::default_kind(),
            font_family: None,
            font_size: 11.0,
            settings_button: SettingsButton::Auto,
            update_check: true,
            update_url: String::new(),
            update_keep: 2,
            diff_view: DiffViewSetting::Auto,
            diff_split_cols: 100,
            diff_after_edit: false,
            diff_syntax: false,
            diff_dock: false,
            inline_split: true,
            inline_min_cols: 110,
            tailnet: haetty_daemon::tailnet::Settings::default(),
            tailnet_discover: false,
            desktop_input: false,
            opencode: haetty_daemon::opencode::Settings::default(),
        };
        assert_eq!(Config::default(), defaults);
        let read = |text: &str| {
            let mut c = Config::default();
            let bad = c.apply_file(text, &mut crate::keymap::Keymap::default());
            (c, bad)
        };
        let (c, bad) = read(
            "# mine\r\nwindow-padding = 8\r\nwindow-padding-y = 3\r\nwindow-padding-balance = no\r\n\
             window-padding-color = background\r\ndecorations = \"integrated\"\r\nscrollback-limit = 4_000_000\r\n\
             restore-tabs = 0\r\nobserve-new-tabs = yes\r\ntoken-status = 1\r\nclear-hint = 0\r\n\
             context-window = 1000000\r\nsaving-mode = true\r\nclaude-integration = false\r\n\
             worker-command =  claude --model opus \r\nnew-tab-program = pwsh -NoLogo\r\nmerge-gate = cargo test --workspace\r\nnotifications = false\r\ntheme = haetty classic\r\n\
             palette = 1=#ff0000\r\nbackground = 102030\r\nminimum-contrast = 40\r\nengine = native\r\n",
        );
        assert!(bad.is_empty(), "{bad:?}");
        let want = Config {
            window_padding_x: 8.0,
            window_padding_y: 3.0,
            padding_balance: false,
            padding_color: PaddingColor::Background,
            decorations: Decorations::Integrated,
            scrollback_limit: 4_000_000,
            restore_tabs: false,
            start_folder: StartFolder::Auto,
            new_tab_home: false,
            restore_claude: true,
            restore_claude_args: true,
            sidebar_auto: true,
            sidebar_width: 42,
            sidebar_min_cols: 121,
            pane_min_cols: 80,
            tab_max_width: tabwidth::DEFAULT_MAX,
            git_strip: false,
            sidebar_panel: false,
            sidebar_key_tab: false,
            sidebar_on: [true; 6],
            sidebar_agents: true,
            sidebar_files: true,
            sidebar_workers: true,
            sidebar_log: true,
            sidebar_devices: true,
            sidebar_devices_recent: crate::devices::RECENT_DEFAULT,
            sidebar_devices_grey: true,
            transfer_tool: crate::transfer::ToolSetting::Auto,
            transfer_parallel: 2,
            sidebar_fold_empty: false,
            observe_new_tabs: true,
            token_status: true,
            clear_hint: 0,
            saving_mode: true,
            context_window: 1_000_000,
            claude_integration: false,
            shell_integration: true,
            worker_command: "claude --model opus".into(),
            new_tab_program: "pwsh -NoLogo".into(),
            merge_gate: "cargo test --workspace".into(),
            notifications: false,
            theme: "haetty classic".into(),
            colors: vec![("palette".into(), "1=#ff0000".into()), ("background".into(), "102030".into())],
            minimum_contrast: 21.0,
            engine: haetty_core::vt::EngineKind::Native,
            ..defaults.clone()
        };
        assert_eq!(c, want);
        let pad = |t: &str| {
            let c = read(t).0;
            (c.window_padding_x, c.window_padding_y)
        };
        assert_eq!(pad("window-padding-x = 4\nwindow-padding = 9\n"), (9.0, 9.0));
        assert_eq!(pad("window-padding = 9\nwindow-padding-x = 4\n"), (4.0, 9.0));
        assert_eq!(pad("window-padding-y = 0\n"), (10.0, 0.0));
        assert_eq!(read("window-padding = 201\n").1.len(), 1, "out of range: skipped, reported");
        assert_eq!(pad("window-padding = 201\n"), (10.0, 6.0));
        for line in [
            "clear-hint = 101",
            "context-window = 999",
            "scrollback-limit = 10MB",
            "minimum-contrast = NaN",
            "restore-tabs = maybe",
            "worker-command = ",
            "theme = ",
            "decorations = fancy",
        ] {
            assert_eq!(read(line).1.len(), 1, "{line}");
        }
        let (c, _) = read("background = #000001\ntheme = haetty classic\nbackground = #000002\n");
        assert_eq!(c.value("background").as_deref(), Some("#000002"));
        assert_eq!(c.colors.len(), 2);
    }

    #[test]
    fn apply_file_skips_one_leading_byte_order_mark() {
        let read = |text: &str| {
            let mut c = Config::default();
            let bad = c.apply_file(text, &mut crate::keymap::Keymap::default());
            (c, bad)
        };
        let (c, bad) = read("\u{feff}observe-new-tabs = yes\r\nnew-tab-program = pwsh -NoLogo\r\n");
        assert!(bad.is_empty(), "{bad:?}");
        assert!(c.observe_new_tabs);
        assert_eq!(c.new_tab_program, "pwsh -NoLogo");

        let (c, bad) = read("\u{feff}new-tab-program = pwsh -NoLogo\n");
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(c.new_tab_program, "pwsh -NoLogo");

        let (c, bad) = read("\u{feff}\u{feff}observe-new-tabs = yes\n");
        assert!(!c.observe_new_tabs);
        assert_eq!(bad, vec!["line 1: unknown setting \"\\u{feff}observe-new-tabs\""]);

        let (c, bad) = read("observe-new-tabs = yes\n\u{feff}restore-tabs = no\n");
        assert!(c.observe_new_tabs);
        assert!(c.restore_tabs);
        assert_eq!(bad, vec!["line 2: unknown setting \"\\u{feff}restore-tabs\""]);
    }

    #[test]
    fn tab_max_width_reads_rejects_round_trips_and_measures_the_row_again() {
        let s = Setting::find("tab-max-width").unwrap();
        assert_eq!((s.panel, s.cli, s.when, s.group), (true, true, When::Live, Group::Window));
        assert_eq!(s.default, tabwidth::DEFAULT_MAX.to_string());
        assert_eq!(Config::default().tab_max_width, tabwidth::DEFAULT_MAX);
        assert_eq!(s.range_text(), format!("a whole number from {} to {}", tabwidth::MAX_LOW, tabwidth::MAX_HIGH));
        let mut c = Config::default();
        for v in ["12", "60", "120", " 80 "] {
            c.set("tab-max-width", v).unwrap();
            assert_eq!(c.tab_max_width.to_string(), v.trim());
            let back = c.value("tab-max-width").unwrap();
            let mut again = Config::default();
            again.set("tab-max-width", &back).unwrap();
            assert_eq!(again.tab_max_width, c.tab_max_width, "{v}");
        }
        for bad in ["11", "121", "0", "-1", "40.5", "wide", ""] {
            assert!(c.set("tab-max-width", bad).is_err(), "{bad:?}");
            assert_eq!(s.check_strict(bad).unwrap_err(), "a whole number from 12 to 120", "{bad:?}");
        }
        assert_eq!(c.tab_max_width, 80, "a refused value changes nothing");
        let read = |text: &str| {
            let mut c = Config::default();
            let bad = c.apply_file(text, &mut crate::keymap::Keymap::default());
            (c.tab_max_width, bad.len())
        };
        assert_eq!(read("tab-max-width = 72\n"), (72, 0));
        assert_eq!(read("tab-max-width = 200\n"), (tabwidth::DEFAULT_MAX, 1), "out of range: skipped, reported");
        assert_eq!(tabwidth::clamp_max(500), tabwidth::MAX_HIGH);
        assert_eq!(tabwidth::clamp_max(0), tabwidth::MAX_LOW);

        let shape = |c: &Config| tabwidth::Shape {
            ids: vec![1, 2, 3],
            names: vec![None; 3],
            observed: vec![false; 3],
            programs: vec![None; 3],
            fixed: vec![None; 3],
            span: 300,
            max: tabwidth::clamp_max(c.tab_max_width),
        };
        let needs = [10, 70, 90];
        let mut memo = tabwidth::Memo::default();
        c.set("tab-max-width", "40").unwrap();
        assert_eq!(memo.update(shape(&c), Some(1), &needs), [10, 40, 40]);
        assert_eq!(memo.update(shape(&c), Some(1), &[10, 100, 100]), [10, 40, 40], "same shape: a title does not move");
        c.set("tab-max-width", "80").unwrap();
        assert_eq!(memo.update(shape(&c), Some(1), &needs), [10, 70, 80], "a new maximum measures the row again");
        c.set("tab-max-width", "12").unwrap();
        assert_eq!(memo.update(shape(&c), Some(1), &needs), [10, 12, 12]);
    }

    #[test]
    fn old_ccterm_variables_do_not_move_the_config_file() {
        let dir = haetty_testkit::run_dir("config-ccterm");
        std::env::set_var("CCTERM_CONFIG_DIR", &dir);
        let path = file_path();
        std::env::remove_var("CCTERM_CONFIG_DIR");
        assert!(!path.starts_with(&dir), "{}", path.display());
        if let Some(h) = haetty_proto::product::env_os("CONFIG_DIR") {
            assert_eq!(path, std::path::Path::new(&h).join("config"));
        }
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn keys_parse_and_reject_bad_values() {
        let mut c = Config::default();
        assert_eq!(c.padding_color, PaddingColor::Extend);
        assert!(c.padding_balance);
        c.set("window-padding-color", "extend-always").unwrap();
        c.set("window-padding-balance", "false").unwrap();
        c.set("window-padding", "10").unwrap();
        c.set("decorations", "none").unwrap();
        assert_eq!(c.padding_color, PaddingColor::ExtendAlways);
        assert!(!c.padding_balance);
        assert_eq!((c.window_padding_x, c.window_padding_y), (10.0, 10.0));
        c.set("window-padding-y", "3").unwrap();
        assert_eq!((c.window_padding_x, c.window_padding_y), (10.0, 3.0));
        assert_eq!((Config::default().window_padding_x, Config::default().window_padding_y), (10.0, 6.0));
        assert_eq!(c.decorations, Decorations::None);
        assert!(c.set("window-padding-color", "red").is_err());
        assert!(c.set("decorations", "fancy").is_err());
        assert!(c.set("window-padding", "-1").is_err());
        assert!(c.set("nope", "1").is_err());
        assert_eq!(c.scrollback_limit, haetty_core::DEFAULT_SCROLLBACK_LIMIT);
        c.set("scrollback-limit", "4_000_000").unwrap();
        assert_eq!(c.scrollback_limit, 4_000_000);
        c.set("scrollback-limit", "0").unwrap();
        assert_eq!(c.scrollback_limit, 0);
        assert!(c.set("scrollback-limit", "10MB").is_err());
        assert!(c.set("scrollback-limit", "-1").is_err());
        c.set("minimum-contrast", "4.5").unwrap();
        assert_eq!(c.minimum_contrast, 4.5);
        c.set("minimum-contrast", "40").unwrap();
        assert_eq!(c.minimum_contrast, 21.0, "clamped like Ghostty");
        c.set("minimum-contrast", "0").unwrap();
        assert_eq!(c.minimum_contrast, 1.0);
        assert!(c.set("minimum-contrast", "high").is_err() && c.set("minimum-contrast", "NaN").is_err());
        let mut keys = crate::keymap::Keymap::default();
        let mut c = Config::default();
        let bad = c.apply_file(
            "# comment\n\nwindow-padding = 8\ndecorations = \"none\"\nkeybind = ctrl+shift+n=new_tab\nnope = 1\nwindow-padding-color\nscrollback-limit = x\n",
            &mut keys,
        );
        assert_eq!((c.window_padding_x, c.window_padding_y, c.decorations), (8.0, 8.0, Decorations::None));
        assert!(keys.action(&crate::keymap::Chord::parse("ctrl+shift+n").unwrap()).is_some());
        assert_eq!(bad.len(), 3, "{bad:?}");
        assert!(bad[0].starts_with("line 6:") && bad[1].starts_with("line 7:") && bad[2].starts_with("line 8:"));
        assert_eq!(Config::default().decorations, Decorations::Auto);
        c.set("decorations", "auto").unwrap();
        {
            use Decorations as D;
            use WindowSystem as W;
            assert_eq!(D::Auto.effective(W::Wayland), D::Integrated);
            assert_eq!((D::Auto.effective(W::X11), D::Auto.effective(W::Windows)), (D::Native, D::Native));
            assert_eq!(D::Integrated.effective(W::X11), D::Integrated, "Linux: integrated on request");
            assert_eq!(D::Integrated.effective(W::Windows), D::Native, "not on Windows yet");
            assert_eq!((D::Auto.effective(W::MacOs), D::Integrated.effective(W::MacOs)), (D::Native, D::Native));
            assert_eq!((D::None.effective(W::Wayland), D::Native.effective(W::Wayland)), (D::None, D::Native));
            assert!(W::Wayland.opens_tabs_after_first_frame(), "the scale is known only once shown");
            assert!(W::Windows.opens_tabs_after_first_frame(), "the default-size Resized passes first");
            assert!(!W::X11.opens_tabs_after_first_frame());
        }
        assert!(c.set("worker-command", " ").is_err());
        c.set("worker-command", "/opt/claude --model x").unwrap();
        assert_eq!(c.worker_command, "/opt/claude --model x");
        assert_eq!(c.worker_words(), ["/opt/claude", "--model", "x"]);
        for (value, words) in [
            (r#""/opt/새 폴더 a/claude" --model x"#, &["/opt/새 폴더 a/claude", "--model", "x"][..]),
            (
                r#"'/opt/a b/claude'  --append-system-prompt "be brief""#,
                &["/opt/a b/claude", "--append-system-prompt", "be brief"],
            ),
            (r#""C:\Program Files\nodejs\claude.cmd" -c"#, &[r"C:\Program Files\nodejs\claude.cmd", "-c"]),
            (r#"claude --x="a b"c"#, &["claude", "--x=a bc"]),
            (r#"claude """#, &["claude", ""]),
            ("  claude\t--model\topus ", &["claude", "--model", "opus"]),
        ] {
            c.set("worker-command", value).unwrap();
            assert_eq!(c.worker_words(), words, "{value}");
        }
        let program = r"C:\Program Files\nodejs\claude.cmd";
        for (file_line, words) in [
            (format!("worker-command = \"{program}\""), vec![program]),
            (format!("worker-command = \"{program}\" --model opus"), vec![program, "--model", "opus"]),
            (
                format!("worker-command=\"{program}\" --append-system-prompt \"be brief\"  "),
                vec![program, "--append-system-prompt", "be brief"],
            ),
            ("worker-command = \"/opt/새 폴더/claude\"".to_string(), vec!["/opt/새 폴더/claude"]),
            ("worker-command = claude --model opus".to_string(), vec!["claude", "--model", "opus"]),
            ("worker-command = 'C:\\a b\\claude.exe' -c".to_string(), vec![r"C:\a b\claude.exe", "-c"]),
        ] {
            let mut c = Config::default();
            let text = format!("font-family = \"Fira Code\"\n# worker\n{file_line}\nscrollback-limit = 5\n");
            assert_eq!(c.apply_file(&text, &mut crate::keymap::Keymap::default()), Vec::<String>::new(), "{file_line}");
            assert_eq!(c.worker_words(), words, "{file_line}");
            assert_eq!(
                c.font_family.as_deref(),
                Some("Fira Code"),
                "another setting's value loses its pair of quotes as before"
            );
            let written = crate::config_edit::edit_text("", "worker-command", Some(&c.worker_command));
            let mut back = Config::default();
            back.apply_file(&written, &mut crate::keymap::Keymap::default());
            assert_eq!(back.worker_words(), words, "written by the settings writer and read again: {written}");
        }
        for k in super::keys()
            .filter(|k| {
                !matches!(
                    *k,
                    "theme"
                        | "worker-command"
                        | "keybind"
                        | "font-family"
                        | "selection-word-chars"
                        | "tailnet-allow"
                        | "machine-name"
                        | "merge-gate"
                        | "new-tab-program"
                        | "mcp-task-repos"
                        | "git-repos"
                        | "git-github-hosts"
                        | "git-gitlab-hosts"
                )
            })
            .filter(|k| !k.starts_with("ssh-host.") && !k.starts_with("profile"))
        {
            assert!(!c.clone().set(k, "?").unwrap_err().starts_with("unknown"));
        }
    }

    #[test]
    fn new_tab_program_is_empty_by_default_reads_like_the_worker_command_and_refuses_an_empty_name() {
        assert_eq!(Config::default().new_tab_program, "");
        assert!(Config::default().new_tab_words().is_empty());
        assert_eq!(Setting::find("new-tab-program").map(|s| (s.panel, s.cli, s.when)), Some((true, true, When::Live)));
        for (line, words) in [
            ("new-tab-program = pwsh -NoLogo", vec!["pwsh", "-NoLogo"]),
            (
                "new-tab-program = \"C:\\Program Files\\PowerShell\\7\\pwsh.exe\" -NoLogo",
                vec![r"C:\Program Files\PowerShell\7\pwsh.exe", "-NoLogo"],
            ),
            ("new-tab-program = /usr/bin/fish", vec!["/usr/bin/fish"]),
            ("new-tab-program =", vec![]),
        ] {
            let mut c = Config::default();
            let bad = c.apply_file(&format!("{line}\n"), &mut crate::keymap::Keymap::default());
            assert!(bad.is_empty(), "{line}: {bad:?}");
            assert_eq!(c.new_tab_words(), words, "{line}");
            let written = crate::config_edit::edit_text("", "new-tab-program", Some(&c.new_tab_program));
            let mut back = Config::default();
            back.apply_file(&written, &mut crate::keymap::Keymap::default());
            assert_eq!(back.new_tab_words(), words, "written and read again: {written}");
        }
        let mut c = Config::default();
        c.set("new-tab-program", "pwsh").unwrap();
        c.set("new-tab-program", "").unwrap();
        assert_eq!(c.new_tab_program, "", "empty puts the default back");
        assert!(c.set("new-tab-program", "\"\" -x").unwrap_err().contains("program name is empty"));
    }

    #[test]
    fn merge_gate_is_empty_by_default_and_reads_like_the_worker_command() {
        assert_eq!(Config::default().merge_gate, "");
        assert!(Config::default().merge_gate_words().is_empty());
        assert_eq!(Setting::find("merge-gate").map(|s| (s.panel, s.cli)), Some((false, false)), "file only");
        for (line, words) in [
            ("merge-gate = cargo test --workspace", vec!["cargo", "test", "--workspace"]),
            ("merge-gate = \"/opt/my tools/check\" --all", vec!["/opt/my tools/check", "--all"]),
            ("merge-gate = 'C:\\a b\\gate.cmd' x", vec![r"C:\a b\gate.cmd", "x"]),
            ("merge-gate =", vec![]),
        ] {
            let mut c = Config::default();
            let bad = c.apply_file(&format!("{line}\n"), &mut crate::keymap::Keymap::default());
            assert!(bad.is_empty(), "{line}: {bad:?}");
            assert_eq!(c.merge_gate_words(), words, "{line}");
            let written = crate::config_edit::edit_text("", "merge-gate", Some(&c.merge_gate));
            let mut back = Config::default();
            back.apply_file(&written, &mut crate::keymap::Keymap::default());
            assert_eq!(back.merge_gate_words(), words, "written and read again: {written}");
        }
    }

    #[test]
    fn the_task_settings_default_to_no_repository_and_a_held_start_and_read_back_as_written() {
        let c = Config::default();
        assert!(c.mcp_task_repos.is_empty() && !c.mcp_task_at_once);
        assert_eq!(c.value("mcp-task-repos").unwrap(), "");
        assert_eq!(c.value("mcp-task-start").unwrap(), "held");
        let mut c = Config::default();
        let bad = c.apply_file(
            "mcp-task-repos = /a/one, /b/two with space ,,\nmcp-task-start = at-once\n",
            &mut crate::keymap::Keymap::default(),
        );
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(c.mcp_task_repos, ["/a/one", "/b/two with space"]);
        assert!(c.mcp_task_at_once);
        assert_eq!(c.value("mcp-task-repos").unwrap(), "/a/one, /b/two with space");
        assert!(c.set("mcp-task-start", "sometimes").is_err());
        assert!(!is_cli_key("mcp-task-repos") && !is_cli_key("mcp-task-start"), "file only");
    }

    #[test]
    fn the_opencode_keys_default_to_off_and_the_local_port_and_read_back_as_written() {
        let mut c = Config::default();
        assert_eq!((c.opencode.on, c.opencode.port), (false, if cfg!(windows) { 28894 } else { 49374 }));
        assert_eq!(c.value("opencode-events").unwrap(), "off");
        c.set("opencode-events", "on").unwrap();
        c.set("opencode-port", "4096").unwrap();
        assert_eq!((c.opencode.on, c.opencode.port), (true, 4096));
        assert_eq!(c.value("opencode-events").unwrap(), "on");
        assert_eq!(c.value("opencode-port").unwrap(), "4096");
        let kept = c.opencode;
        for bad in ["opencode-events = yes", "opencode-port = 0", "opencode-port = 70000", "opencode-port = x"] {
            let mut t = Config::default();
            t.apply_file(bad, &mut crate::keymap::Keymap::default());
            assert_eq!(t.opencode, haetty_daemon::opencode::Settings::default(), "{bad}");
        }
        for host in ["10.0.0.5:49374", "localhost", "0.0.0.0", "::1", "http://host:1"] {
            assert!(c.set("opencode-port", host).is_err(), "{host}");
        }
        assert_eq!(c.opencode, kept);
        assert!(!is_cli_key("opencode-events") && !is_cli_key("opencode-port"), "file only");
    }

    #[test]
    fn the_orch_keys_default_to_off_and_the_design_limits_and_read_back_as_written() {
        let c = Config::default();
        assert!(!c.orch.on);
        assert_eq!(limits_from_config(&c), haetty_orch::model::Limits::default());
        for (k, v) in [
            ("orch", "off"),
            ("orch-active", "3"),
            ("orch-open", "6"),
            ("orch-per-hour", "12"),
            ("orch-max-attempts", "3"),
            ("orch-start-grace", "120"),
            ("orch-resource.heavy", "2"),
        ] {
            assert_eq!(c.value(k).as_deref(), Some(v), "{k}");
            assert!(!is_cli_key(k), "{k}: file only");
        }
        let mut c = Config::default();
        let bad = c.apply_file(
            "orch = on\norch-active = 2\norch-open = 4\norch-per-hour = 30\norch-max-attempts = 5\n\
             orch-start-grace = 45\norch-resource.heavy = 1\norch-resource.gpu = 0\norch-resource.disk-io = 3\n",
            &mut crate::keymap::Keymap::default(),
        );
        assert!(bad.is_empty(), "{bad:?}");
        assert!(c.orch.on);
        let l = limits_from_config(&c);
        assert_eq!((l.active, l.open, l.per_hour, l.max_attempts, l.start_grace_ms), (2, 4, 30, 5, 45_000));
        assert_eq!(l.resources, [("disk-io".to_string(), 3), ("gpu".to_string(), 0), ("heavy".to_string(), 1)]);
        assert!(l.hosts.is_empty());
        assert_eq!(c.value("orch").as_deref(), Some("on"));
        assert_eq!(c.value("orch-resource.gpu").as_deref(), Some("0"));
        assert_eq!(c.value("orch-resource.none"), None);
        for (k, v) in [
            ("orch", "yes"),
            ("orch-active", "0"),
            ("orch-active", "65"),
            ("orch-open", "257"),
            ("orch-per-hour", "0"),
            ("orch-max-attempts", "21"),
            ("orch-start-grace", "9"),
            ("orch-start-grace", "3601"),
            ("orch-resource.heavy", "65"),
            ("orch-resource.heavy", "-1"),
            ("orch-resource.a b", "1"),
            ("orch-resource.", "1"),
        ] {
            assert!(c.clone().set(k, v).is_err(), "{k} = {v}");
        }
    }

    #[test]
    fn the_tailnet_keys_default_to_off_and_nobody_and_read_back_as_written() {
        use haetty_daemon::tailnet::Mode;
        let c = Config::default();
        assert_eq!((c.tailnet.mode, c.tailnet.port, c.tailnet.allow.is_empty()), (Mode::Off, 47501, true));
        let mut c = Config::default();
        let bad = c.apply_file(
            "tailnet-listen = observe\ntailnet-port = 47600\ntailnet-allow = Pauli, dirac\n",
            &mut crate::keymap::Keymap::default(),
        );
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!((c.tailnet.mode, c.tailnet.port), (Mode::Observe, 47600));
        assert_eq!(c.tailnet.allow, ["dirac", "pauli"]);
        assert_eq!(c.value("tailnet-listen").unwrap(), "observe");
        assert_eq!(c.value("tailnet-port").unwrap(), "47600");
        assert_eq!(c.value("tailnet-allow").unwrap(), "dirac, pauli");
        for bad in ["tailnet-listen = yes", "tailnet-port = 0", "tailnet-port = 70000", "tailnet-port = x"] {
            let mut c = Config::default();
            let msgs = c.apply_file(bad, &mut crate::keymap::Keymap::default());
            assert_eq!(msgs.len(), 1, "{bad}");
            assert_eq!(c.tailnet, haetty_daemon::tailnet::Settings::default(), "{bad}");
        }
        assert!(!is_cli_key("tailnet-listen") && !is_cli_key("tailnet-allow"), "file only");
    }

    #[test]
    fn tailnet_discover_is_off_by_default_file_only_and_reads_back_as_written() {
        assert!(!Config::default().tailnet_discover);
        assert_eq!(Config::default().value("tailnet-discover").unwrap(), "off");
        let mut c = Config::default();
        let bad = c.apply_file("tailnet-discover = on\n", &mut crate::keymap::Keymap::default());
        assert!(bad.is_empty(), "{bad:?}");
        assert!(c.tailnet_discover);
        assert_eq!(c.value("tailnet-discover").unwrap(), "on");
        let mut c = Config::default();
        let msgs = c.apply_file("tailnet-discover = yes", &mut crate::keymap::Keymap::default());
        assert_eq!(msgs.len(), 1);
        assert!(!c.tailnet_discover);
        assert!(!is_cli_key("tailnet-discover"), "file only");
        assert_eq!(Setting::find("tailnet-discover").map(|s| (s.panel, s.cli)), Some((false, false)));
    }

    #[test]
    fn desktop_input_is_off_by_default_file_only_and_reads_back_as_written() {
        assert!(!Config::default().desktop_input);
        assert_eq!(Config::default().value("desktop-input").unwrap(), "off");
        let mut c = Config::default();
        let bad = c.apply_file("desktop-input = on\n", &mut crate::keymap::Keymap::default());
        assert!(bad.is_empty(), "{bad:?}");
        assert!(c.desktop_input);
        assert_eq!(c.value("desktop-input").unwrap(), "on");
        let mut c = Config::default();
        let msgs = c.apply_file("desktop-input = yes", &mut crate::keymap::Keymap::default());
        assert_eq!(msgs.len(), 1);
        assert!(!c.desktop_input);
        assert!(!is_cli_key("desktop-input"), "file only");
        assert_eq!(Setting::find("desktop-input").map(|s| (s.panel, s.cli)), Some((false, false)));
        assert_eq!(Setting::find("ssh-host.NAME.desktop-input").map(|s| (s.panel, s.cli)), Some((false, false)));
    }

    #[test]
    fn profile_lines_add_rename_hide_and_order() {
        let text = "profile.Dev.command = \"C:\\Program Files\\PowerShell\\7\\pwsh.exe\" -NoLogo\n\
                    profile.dev.title = Quick shell\nprofile.bash.hidden = yes\nprofile.bash.title = B\n\
                    profile.web.command = /usr/bin/fish -l\nprofile-order = Web, dev,, gone\n";
        let mut c = Config::default();
        let bad = c.apply_file(text, &mut crate::keymap::Keymap::default());
        assert_eq!(bad, Vec::<String>::new());
        let names: Vec<&str> = c.profiles.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["dev", "bash", "web"], "names are lower case, first appearance keeps the place");
        assert_eq!(c.profiles[0].command, "\"C:\\Program Files\\PowerShell\\7\\pwsh.exe\" -NoLogo");
        assert_eq!(c.profiles[0].title, "Quick shell");
        assert!(c.profiles[1].hidden && !c.profiles[0].hidden);
        assert_eq!(c.profile_order, ["web", "dev", "gone"]);
        assert_eq!(c.value("profile-order").as_deref(), Some("web, dev, gone"));
        let found = vec![crate::shells::Found {
            name: "bash".into(),
            title: "bash".into(),
            shell: crate::newtab::Shell::new("/bin/bash"),
            default: true,
        }];
        let list = c.profile_listing(&found);
        let shown: Vec<&str> = list.shown.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(shown, ["web", "dev"]);
        assert_eq!(list.shown[1].shell.program, r"C:\Program Files\PowerShell\7\pwsh.exe");
        assert_eq!(list.shown[1].shell.args, ["-NoLogo"]);
        assert_eq!(list.hidden[0].title, "B");
    }

    #[test]
    fn bad_profile_lines_are_refused_with_the_reason() {
        let mut c = Config::default();
        for (k, v, why) in [
            ("profile.x.command", "", "is empty"),
            ("profile.x.command", "\"\" -l", "program name is empty"),
            ("profile.x.hidden", "maybe", "true or false"),
            ("profile.x.shell", "a", "unknown setting"),
            ("profile.x", "a", "unknown setting"),
            ("profile..command", "a", "unknown setting"),
            ("profile.a b.command", "a", "letters, digits"),
            ("profile.x.title", "a\u{7}b", "control character"),
        ] {
            let e = c.set(k, v).unwrap_err();
            assert!(e.contains(why), "{k} = {v:?}: {e}");
        }
        assert!(c.profiles.is_empty(), "a refused line leaves no profile behind");
        assert_eq!(c.set("profile.ubuntu-22.04.command", "wsl -d Ubuntu-22.04"), Ok(()));
        assert_eq!(c.profiles[0].name, "ubuntu-22.04", "a name may hold dots");
        assert_eq!(Config::default().profiles, vec![]);
        assert_eq!(Config::default().value("profile-order").as_deref(), Some(""));
    }

    #[test]
    fn ssh_host_settings_by_name() {
        let mut c = Config::default();
        let bad = c.apply_file(
            "ssh-host.pauli.dir = ~/work\nssh-host.pauli.command = \"claude --model haiku\"\nssh-host.a.b.dir = /x\n\
             ssh-host.pauli.port = 2\nssh-host..dir = y\nssh-host.pauli.daemon = yes\nssh-host.hpc.daemon = maybe\n\
             ssh-host.win.shell = PowerShell\nssh-host.win2.shell = cmd\nssh-host.win3.shell = fish\n",
            &mut crate::keymap::Keymap::default(),
        );
        assert_eq!(
            c.ssh_host("pauli"),
            SshHost {
                dir: "~/work".into(),
                command: "claude --model haiku".into(),
                daemon: true,
                ..SshHost::default()
            }
        );
        assert_eq!(c.ssh_host("a.b"), SshHost { dir: "/x".into(), command: String::new(), ..SshHost::default() });
        assert_eq!(c.ssh_host("pauli").shell, RemoteShell::Posix, "posix unless the file says otherwise");
        assert_eq!(c.ssh_host("win").shell, RemoteShell::PowerShell);
        assert_eq!(c.ssh_host("win2").shell, RemoteShell::Cmd);
        assert_eq!(c.ssh_host("win3").shell, RemoteShell::Posix);
        assert_eq!(c.ssh_host("other"), SshHost::default());
        assert!(!c.ssh_host("hpc").daemon, "only yes lets haetty start anything there");
        let d = c.apply_file(
            "ssh-host.pauli.desktop = yes\nssh-host.dirac.desktop = no\nssh-host.hpc.desktop = maybe\n",
            &mut crate::keymap::Keymap::default(),
        );
        assert!(c.ssh_host("pauli").desktop && !c.ssh_host("dirac").desktop && !c.ssh_host("hpc").desktop);
        assert!(!SshHost::default().desktop, "no desktop row unless the file says yes");
        let d_input = c.apply_file(
            "ssh-host.pauli.desktop-input = yes\nssh-host.dirac.desktop-input = no\nssh-host.hpc.desktop-input = on\n\
             ssh-host.pauli.desktop = yes\n",
            &mut crate::keymap::Keymap::default(),
        );
        assert_eq!(d_input.len(), 1, "{d_input:?}");
        assert!(d_input[0].contains("desktop-input is yes or no"), "{d_input:?}");
        assert!(c.ssh_host("pauli").desktop_input && c.ssh_host("pauli").desktop, "the two settings are separate");
        assert!(!c.ssh_host("dirac").desktop_input && !c.ssh_host("hpc").desktop_input);
        assert!(!SshHost::default().desktop_input, "no typing into a host unless the file says yes");
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(d[0].starts_with("line 3:") && d[0].contains("yes or no"), "{d:?}");
        assert_eq!(c.ssh_host("pauli").max_workers, None);
        assert_eq!(c.ssh_host("pauli").priority, 0);
        assert_eq!(bad.len(), 4, "{bad:?}");
        assert!(bad[0].starts_with("line 4: unknown setting") && bad[1].starts_with("line 5:"), "{bad:?}");
        assert!(bad[2].starts_with("line 7:") && bad[2].contains("yes or no"), "{bad:?}");
        assert!(bad[3].starts_with("line 10:") && bad[3].contains("posix, cmd or powershell"), "{bad:?}");
    }

    #[test]
    fn the_message_keys_default_to_off_and_read_back() {
        use haetty_cc::msg::Mode;
        let mut c = Config::default();
        let bad = c.apply_file(
            "ssh-host.pauli.messages = both\nssh-host.pauli.messages-bypass = yes\nssh-host.dirac.messages = receive\n\
             ssh-host.x.messages = sometimes\nssh-host.x.messages-bypass = maybe\nmachine-name = kramers\n",
            &mut crate::keymap::Keymap::default(),
        );
        assert_eq!(bad.len(), 2, "{bad:?}");
        assert!(bad[0].contains("off, receive, send or both") && bad[1].contains("yes or no"), "{bad:?}");
        assert_eq!((c.ssh_host("pauli").messages, c.ssh_host("pauli").messages_bypass), (Mode::Both, true));
        assert_eq!((c.ssh_host("dirac").messages, c.ssh_host("dirac").messages_bypass), (Mode::Receive, false));
        assert_eq!(c.ssh_host("x").messages, Mode::Off, "a bad line leaves the default");
        assert_eq!(c.ssh_host("unlisted").messages, Mode::Off, "a name the file does not list is off");
        assert_eq!(c.machine_name(), "kramers");
        assert_eq!(c.value("machine-name").unwrap(), "kramers");
        let unset = Config::default();
        assert!(!unset.machine_name().is_empty() && !unset.machine_name().contains('.'), "{}", unset.machine_name());
        assert!(!is_cli_key("machine-name"), "file only");
        for bad in ["my machine", "-x", "a:b", "a/b", "kramers\u{1b}"] {
            let mut c = Config::default();
            assert!(c.set("machine-name", bad).unwrap_err().contains("is not a name"), "{bad:?}");
            assert_eq!(c.machine_name, "");
        }
        assert!(Config::default().set("machine-name", "").is_ok(), "empty means the host name");
    }

    #[test]
    fn dispatch_keys_of_a_host_are_checked() {
        let mut c = Config::default();
        let bad = c.apply_file(
            "ssh-host.a.max-workers = 3\nssh-host.a.priority = -2\nssh-host.b.max-workers = none\n\
             ssh-host.c.max-workers = 0\nssh-host.c.priority = 101\nssh-host.d.max-workers = many\n\
             ssh-host.d.priority = high\nssh-host.e.dispatch = yes\nssh-host.f.dispatch = maybe\nssh-host.auto.daemon = yes\nssh-host.any.dir = x\n\
             ssh-host.any:a.daemon = yes\nssh-host.anyone.daemon = yes\n",
            &mut crate::keymap::Keymap::default(),
        );
        assert_eq!((c.ssh_host("a").max_workers, c.ssh_host("a").priority), (Some(3), -2));
        assert_eq!(c.ssh_host("b").max_workers, None);
        assert_eq!(c.ssh_host("c"), SshHost::default());
        assert_eq!(c.ssh_host("d"), SshHost::default());
        assert!(c.ssh_host("e").dispatch && !c.ssh_host("f").dispatch && !c.ssh_host("a").dispatch);
        assert!(c.ssh_host("anyone").daemon, "only the exact words are reserved");
        for name in ["auto", "any", "any:a"] {
            assert!(!c.ssh_hosts.contains_key(name), "{name} is not a host name");
        }
        assert_eq!(bad.len(), 8, "{bad:?}");
        assert!(bad.iter().any(|l| l.starts_with("line 10:") && l.contains("not host names")), "{bad:?}");
        assert!(bad.iter().any(|l| l.starts_with("line 4:") && l.contains("from 1 or none")), "{bad:?}");
        assert!(bad.iter().any(|l| l.starts_with("line 5:") && l.contains("-100 to 100")), "{bad:?}");
    }

    fn rgb(v: u32) -> haetty_core::Rgb {
        haetty_core::Rgb { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 }
    }

    #[test]
    fn theme_keys_apply_after_the_theme_and_user_themes_win() {
        let dir = haetty_testkit::run_dir("config-themes");
        let themes = dir.join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(themes.join("Mine"), "background = #010203\npalette = 3=#aa0000\nbogus = 1\n").unwrap();
        std::fs::write(themes.join("IBM 5153 CGA"), "background = #050505\n").unwrap();
        std::fs::write(dir.join("by-path"), "foreground = #0a0b0c\n").unwrap();
        let mut keys = crate::keymap::Keymap::default();
        let mut c = Config::default();
        let bad = c.apply_file(
            "background = #102030\ntheme = \"IBM 5153 CGA (Black)\"\npalette = 1=#ff0000\npalette = 99=#ffffff\nforeground = nope\n",
            &mut keys,
        );
        assert_eq!(bad.len(), 2, "{bad:?}");
        let (t, msgs) = c.resolve_theme(&dir);
        assert!(msgs.is_empty(), "{msgs:?}");
        let black = Theme::builtin("IBM 5153 CGA (Black)").unwrap();
        assert_eq!((t.background, t.palette[1]), (rgb(0x102030), rgb(0xff0000)));
        assert_eq!((t.foreground, t.palette[2]), (black.foreground, black.palette[2]));
        c.set("theme", "Mine").unwrap();
        let (t, msgs) = c.resolve_theme(&dir);
        assert_eq!((t.palette[3], t.background), (rgb(0xaa0000), rgb(0x102030)), "the config's background still wins");
        assert!(msgs.len() == 1 && msgs[0].contains("line 3"), "{msgs:?}");
        c.colors.clear();
        c.set("theme", "IBM 5153 CGA").unwrap();
        assert_eq!(c.resolve_theme(&dir).0.background, rgb(0x050505), "user file over the built-in");
        c.set("theme", "./by-path").unwrap();
        assert_eq!(c.resolve_theme(&dir).0.foreground, rgb(0x0a0b0c));
        c.set("theme", "No Such Theme").unwrap();
        let (t, msgs) = c.resolve_theme(&dir);
        assert_eq!(t, Theme::default());
        assert!(msgs[0].contains("No Such Theme"));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn saving_mode_sets_both_limits_and_replaces_a_value_it_finds() {
        let mut env =
            vec![("PATH".to_string(), "/bin".to_string()), ("MAX_MCP_OUTPUT_TOKENS".to_string(), "99".to_string())];
        saving_env(&mut env);
        let get = |k: &str| env.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
        assert_eq!(get("BASH_MAX_OUTPUT_LENGTH").as_deref(), Some("12000"));
        assert_eq!(get("MAX_MCP_OUTPUT_TOKENS").as_deref(), Some("12000"));
        assert_eq!(get("PATH").as_deref(), Some("/bin"));
        assert_eq!(env.len(), 3);
    }

    #[test]
    fn a_path_entry_given_twice_is_passed_on_once_in_its_first_place() {
        let windows = [
            r"C:\Python314\Scripts\",
            r"C:\WINDOWS\system32",
            r"C:\Users\p\bin",
            r"c:\python314\scripts",
            r"C:\WINDOWS\System32\",
            r"C:\Program Files\Cloudflare\Cloudflare WARP\",
            r"C:\Program Files\Cloudflare\Cloudflare WARP\",
            r"C:\Users\p\bin2",
        ]
        .join(";");
        let once = [
            r"C:\Python314\Scripts\",
            r"C:\WINDOWS\system32",
            r"C:\Users\p\bin",
            r"C:\Program Files\Cloudflare\Cloudflare WARP\",
            r"C:\Users\p\bin2",
        ]
        .join(";");
        assert_eq!(path_once(&windows, true), once);
        assert_eq!(path_once("/usr/bin:/bin:/usr/bin:/Bin:/bin", false), "/usr/bin:/bin:/Bin", "case counts on Unix");
        assert_eq!(path_once("", true), "");
        let (name, value, want) =
            if cfg!(windows) { ("Path", windows, once) } else { ("PATH", "/a:/b:/a".to_string(), "/a:/b".to_string()) };
        let env = child_env(vec![(name.to_string(), value), ("HOME".to_string(), "/h".to_string())], false);
        assert_eq!(env, vec![(name.to_string(), want), ("HOME".to_string(), "/h".to_string())]);
    }

    #[test]
    fn child_markers_are_not_passed_on_and_saving_mode_applies_on_top() {
        let inherited = vec![
            ("CLAUDE_CODE_CHILD_SESSION".to_string(), "1".to_string()),
            ("CLAUDE_CODE_MESSAGING_TOKEN".to_string(), "x".to_string()),
            ("HOME".to_string(), "/h".to_string()),
        ];
        assert_eq!(child_env(inherited.clone(), false), vec![("HOME".to_string(), "/h".to_string())]);
        let saved = child_env(inherited, true);
        assert!(saved.iter().any(|(k, v)| k == "BASH_MAX_OUTPUT_LENGTH" && v == "12000"));
        assert!(!saved.iter().any(|(k, _)| CHILD_MARKERS.contains(&k.as_str())));
        assert_eq!(saved.len(), 3, "HOME and the two limits");
    }

    #[test]
    fn the_outer_terminal_s_variables_are_not_passed_on() {
        let outer = [
            ("TERM", "tmux-256color"),
            ("COLORTERM", "24bit"),
            ("TERM_PROGRAM", "tmux"),
            ("TERM_PROGRAM_VERSION", "3.4"),
            ("TMUX", "/tmp/tmux-1000/default,1,0"),
            ("TMUX_PANE", "%3"),
        ];
        let mut inherited: Vec<(String, String)> = outer.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        inherited.push(("HOME".to_string(), "/h".to_string()));
        for saving in [false, true] {
            let env = child_env(inherited.clone(), saving);
            assert!(env.iter().any(|(k, v)| k == "HOME" && v == "/h"));
            for (name, _) in outer {
                assert!(!env.iter().any(|(k, _)| k == name), "{name} passed on (saving {saving})");
            }
        }
        let names: Vec<(String, String)> =
            haetty_core::TERMINAL_ENV.iter().map(|(k, _)| (k.to_string(), "outer".to_string())).collect();
        assert!(child_env(names, false).is_empty(), "every variable the daemon sets for a session is dropped");
    }
}
