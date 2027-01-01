use std::borrow::Cow;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

static COMMAND_SHOWN: AtomicBool = AtomicBool::new(false);

use crate::panes::Preset;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    NewTab,
    CloseTab,
    NextTab,
    PreviousTab,
    GotoTab(u8),
    OpenProfile(u8),
    CommandPalette,
    Paste,
    Copy,
    SaveTabs,
    OpenSavedTabs,
    OpenPreviousTabs,
    DiffView,
    StatusPanel,
    StatusPanelWider,
    StatusPanelNarrower,
    TabWider,
    TabNarrower,
    TabWidthAuto,
    GitStrip,
    GitStripNarrow,
    GitStripWide,
    PanelView,
    PanelViewBack,
    PanelViews,
    PanelFold,
    PanelFoldWhenEmpty,
    AttachDetached,
    ReloadConfig,
    RenameTab,
    ReopenClosedTab,
    DetachTab,
    EndSession,
    MoveTabToNewWindow,
    SplitRight,
    SplitDown,
    FocusPaneLeft,
    FocusPaneRight,
    FocusPaneUp,
    FocusPaneDown,
    MoveTabToPaneLeft,
    MoveTabToPaneRight,
    MoveTabToPaneUp,
    MoveTabToPaneDown,
    ClosePane,
    Layout(Preset),
    MaximizePane,
    WidenPane,
    NarrowPane,
    EqualPanes,
    MoveTabToPane(u8),
    StopMessages,
    ReceiveMessages,
    StopMessagesFrom,
    ReceiveMessagesFrom,
    NewTask,
    NewTaskOnHost,
    DispatchAgain,
    MessageWorker,
    RemoveTaskWorktree,
    NoteCorrection,
    Lessons,
    ToggleObserve,
    ToggleInlineDiff,
    Settings,
    Updates,
    AllAgents,
    Sessions,
    Connections,
    Hosts,
    DevicesPin,
    TransferSend,
    TransferGet,
    Transfers,
    Processes,
    Fleet,
    Git,
    WorkflowGraph,
    FocusSidebar,
    FocusDiff,
}

impl Action {
    pub fn name(self) -> String {
        match self {
            Action::NewTab => "new_tab".into(),
            Action::CloseTab => "close_tab".into(),
            Action::NextTab => "next_tab".into(),
            Action::PreviousTab => "previous_tab".into(),
            Action::GotoTab(n) => format!("goto_tab:{n}"),
            Action::OpenProfile(n) => format!("profile:{n}"),
            Action::CommandPalette => "command_palette".into(),
            Action::Paste => "paste".into(),
            Action::Copy => "copy".into(),
            Action::SaveTabs => "save_tabs".into(),
            Action::OpenSavedTabs => "open_saved_tabs".into(),
            Action::OpenPreviousTabs => "open_previous_tabs".into(),
            Action::DiffView => "diff_view".into(),
            Action::StatusPanel => "status_panel".into(),
            Action::StatusPanelWider => "status_panel_wider".into(),
            Action::StatusPanelNarrower => "status_panel_narrower".into(),
            Action::TabWider => "tab_wider".into(),
            Action::TabNarrower => "tab_narrower".into(),
            Action::TabWidthAuto => "tab_width_auto".into(),
            Action::GitStrip => "git_strip".into(),
            Action::GitStripNarrow => "git_strip_narrow".into(),
            Action::GitStripWide => "git_strip_wide".into(),
            Action::PanelView => "panel_view".into(),
            Action::PanelViewBack => "panel_view_back".into(),
            Action::PanelViews => "panel_views".into(),
            Action::PanelFold => "panel_fold".into(),
            Action::PanelFoldWhenEmpty => "panel_fold_when_empty".into(),
            Action::AttachDetached => "attach_detached".into(),
            Action::ReloadConfig => "reload_config".into(),
            Action::RenameTab => "rename_tab".into(),
            Action::ReopenClosedTab => "reopen_closed_tab".into(),
            Action::DetachTab => "detach_tab".into(),
            Action::EndSession => "end_session".into(),
            Action::MoveTabToNewWindow => "move_tab_to_new_window".into(),
            Action::SplitRight => "split_right".into(),
            Action::SplitDown => "split_down".into(),
            Action::FocusPaneLeft => "focus_pane_left".into(),
            Action::FocusPaneRight => "focus_pane_right".into(),
            Action::FocusPaneUp => "focus_pane_up".into(),
            Action::FocusPaneDown => "focus_pane_down".into(),
            Action::MoveTabToPaneLeft => "move_tab_to_pane_left".into(),
            Action::MoveTabToPaneRight => "move_tab_to_pane_right".into(),
            Action::MoveTabToPaneUp => "move_tab_to_pane_up".into(),
            Action::MoveTabToPaneDown => "move_tab_to_pane_down".into(),
            Action::ClosePane => "close_pane".into(),
            Action::Layout(Preset::Columns(n)) => format!("layout_columns:{n}"),
            Action::Layout(Preset::Grid) => "layout_grid".into(),
            Action::Layout(Preset::Rows(n)) => format!("layout_rows:{n}"),
            Action::MaximizePane => "maximize_pane".into(),
            Action::WidenPane => "widen_pane".into(),
            Action::NarrowPane => "narrow_pane".into(),
            Action::EqualPanes => "equal_panes".into(),
            Action::MoveTabToPane(n) => format!("move_tab_to_pane:{n}"),
            Action::StopMessages => "stop_messages".into(),
            Action::NoteCorrection => "note_correction".into(),
            Action::Lessons => "lessons".into(),
            Action::ReceiveMessages => "receive_messages".into(),
            Action::StopMessagesFrom => "stop_messages_from".into(),
            Action::ReceiveMessagesFrom => "receive_messages_from".into(),
            Action::NewTask => "new_task".into(),
            Action::NewTaskOnHost => "new_task_on_host".into(),
            Action::DispatchAgain => "dispatch_again".into(),
            Action::MessageWorker => "message_worker".into(),
            Action::RemoveTaskWorktree => "remove_task_worktree".into(),
            Action::ToggleObserve => "toggle_observe".into(),
            Action::ToggleInlineDiff => "toggle_inline_diff".into(),
            Action::Settings => "settings".into(),
            Action::Updates => "updates".into(),
            Action::AllAgents => "all_agents".into(),
            Action::Sessions => "sessions".into(),
            Action::Connections => "connections".into(),
            Action::Hosts => "hosts".into(),
            Action::DevicesPin => "devices_pin".into(),
            Action::TransferSend => "transfer_send".into(),
            Action::TransferGet => "transfer_get".into(),
            Action::Transfers => "transfers".into(),
            Action::Processes => "processes".into(),
            Action::Fleet => "fleet".into(),
            Action::Git => "git".into(),
            Action::WorkflowGraph => "workflow_graph".into(),
            Action::FocusSidebar => "focus_sidebar".into(),
            Action::FocusDiff => "focus_diff".into(),
        }
    }

    pub fn label(self) -> String {
        match self {
            Action::NewTab => "New tab".into(),
            Action::CloseTab => "Close tab".into(),
            Action::NextTab => "Next tab".into(),
            Action::PreviousTab => "Previous tab".into(),
            Action::GotoTab(n) => format!("Go to tab {n}"),
            Action::OpenProfile(n) => format!("New tab with shell profile {n}"),
            Action::CommandPalette => "Command palette".into(),
            Action::Paste => "Paste".into(),
            Action::Copy => "Copy".into(),
            Action::SaveTabs => "Save tabs (set \"saved\")".into(),
            Action::OpenSavedTabs => "Open saved tabs".into(),
            Action::OpenPreviousTabs => "Open the previous run's tabs".into(),
            Action::DiffView => "Diff of the last edit (Claude Code)".into(),
            Action::StatusPanel => "Sidebar: show or hide".into(),
            Action::StatusPanelWider => "Sidebar wider".into(),
            Action::StatusPanelNarrower => "Sidebar narrower".into(),
            Action::TabWider => "Tab wider".into(),
            Action::TabNarrower => "Tab narrower".into(),
            Action::TabWidthAuto => "Tab width: automatic".into(),
            Action::GitStrip => "Git strip: show or hide".into(),
            Action::GitStripNarrow => "Git strip: narrow (graph only)".into(),
            Action::GitStripWide => "Git strip: wide (graph and subjects)".into(),
            Action::PanelView => "Panel: next view".into(),
            Action::PanelViewBack => "Panel: previous view".into(),
            Action::PanelViews => "Panel: choose a view".into(),
            Action::PanelFold => "Panel: fold or unfold".into(),
            Action::PanelFoldWhenEmpty => "Panel: fold when empty".into(),
            Action::AttachDetached => "Attach detached sessions".into(),
            Action::ReloadConfig => "Reload config (theme and colours)".into(),
            Action::RenameTab => "Rename tab".into(),
            Action::ReopenClosedTab => "Reopen a closed tab".into(),
            Action::DetachTab => "Detach tab (keeps running)".into(),
            Action::EndSession => "End session on host".into(),
            Action::MoveTabToNewWindow => "Move tab to new window".into(),
            Action::SplitRight => "Split pane right".into(),
            Action::SplitDown => "Split pane down".into(),
            Action::FocusPaneLeft => "Focus pane left".into(),
            Action::FocusPaneRight => "Focus pane right".into(),
            Action::FocusPaneUp => "Focus pane above".into(),
            Action::FocusPaneDown => "Focus pane below".into(),
            Action::MoveTabToPaneLeft => "Move tab to pane left".into(),
            Action::MoveTabToPaneRight => "Move tab to pane right".into(),
            Action::MoveTabToPaneUp => "Move tab to pane above".into(),
            Action::MoveTabToPaneDown => "Move tab to pane below".into(),
            Action::ClosePane => "Close pane".into(),
            Action::Layout(p) => format!("Layout: {}", layout_label(p)),
            Action::MaximizePane => "Maximize pane / show all panes".into(),
            Action::WidenPane => "Widen pane (5 %)".into(),
            Action::NarrowPane => "Narrow pane (5 %)".into(),
            Action::EqualPanes => "Equal pane sizes".into(),
            Action::MoveTabToPane(n) => format!("Move tab to pane {n}"),
            Action::StopMessages => "Stop messages to this tab".into(),
            Action::NoteCorrection => "Note a correction".into(),
            Action::Lessons => "Lessons".into(),
            Action::ReceiveMessages => "Receive messages in this tab".into(),
            Action::StopMessagesFrom => "Stop messages from HOST".into(),
            Action::ReceiveMessagesFrom => "Receive messages from HOST".into(),
            Action::NewTask => "New task (a worker in a git worktree)".into(),
            Action::NewTaskOnHost => "New task on host…".into(),
            Action::DispatchAgain => "Dispatch to HOST again".into(),
            Action::MessageWorker => "Message the worker".into(),
            Action::RemoveTaskWorktree => "Remove a task's worktree".into(),
            Action::ToggleObserve => "Observing: allow or stop for this tab (haetty screen, haetty events)".into(),
            Action::ToggleInlineDiff => "Toggle inline diff layout (edit blocks side by side or as drawn)".into(),
            Action::Settings => "Settings".into(),
            Action::Updates => "Updates (haetty's version, a newer one)".into(),
            Action::AllAgents => "All agents (every tab, the longest waiting first)".into(),
            Action::Sessions => "Sessions (every Claude Code conversation: open, continue, fork)".into(),
            Action::Connections => "Connections (Claude Code's MCP servers, skills, hooks; haetty's own server)".into(),
            Action::Hosts => "SSH: connect (the hosts of ~/.ssh/config and Tailscale)".into(),
            Action::DevicesPin => "Devices: pin or unpin this tab's device".into(),
            Action::TransferSend => "Files: send to a device…".into(),
            Action::TransferGet => "Files: get from a device…".into(),
            Action::Transfers => "Transfers".into(),
            Action::Processes => "Processes (of this tab's session; x ends the selected one)".into(),
            Action::Fleet => "Fleet (every machine's sessions and workers; who waits for you)".into(),
            Action::Git => "Git (repositories, their log and diffs; read only)".into(),
            Action::WorkflowGraph => "Workflow graph (this tab's steps and what each waits for)".into(),
            Action::FocusSidebar => "Sidebar: keyboard (↑/↓, Enter, Esc)".into(),
            Action::FocusDiff => "Docked diff: keyboard (j/k, n/p, ]/[, Esc)".into(),
        }
    }

    pub fn parse(s: &str) -> Option<Action> {
        Some(match s {
            "new_tab" => Action::NewTab,
            "close_tab" => Action::CloseTab,
            "next_tab" => Action::NextTab,
            "previous_tab" => Action::PreviousTab,
            "command_palette" => Action::CommandPalette,
            "paste" => Action::Paste,
            "copy" => Action::Copy,
            "save_tabs" => Action::SaveTabs,
            "open_saved_tabs" => Action::OpenSavedTabs,
            "open_previous_tabs" => Action::OpenPreviousTabs,
            "diff_view" => Action::DiffView,
            "status_panel" => Action::StatusPanel,
            "status_panel_wider" => Action::StatusPanelWider,
            "status_panel_narrower" => Action::StatusPanelNarrower,
            "tab_wider" => Action::TabWider,
            "tab_narrower" => Action::TabNarrower,
            "tab_width_auto" => Action::TabWidthAuto,
            "git_strip" => Action::GitStrip,
            "git_strip_narrow" => Action::GitStripNarrow,
            "git_strip_wide" => Action::GitStripWide,
            "panel_view" => Action::PanelView,
            "panel_view_back" => Action::PanelViewBack,
            "panel_views" => Action::PanelViews,
            "panel_fold" => Action::PanelFold,
            "panel_fold_when_empty" => Action::PanelFoldWhenEmpty,
            "attach_detached" => Action::AttachDetached,
            "reload_config" => Action::ReloadConfig,
            "rename_tab" => Action::RenameTab,
            "reopen_closed_tab" => Action::ReopenClosedTab,
            "detach_tab" => Action::DetachTab,
            "end_session" => Action::EndSession,
            "move_tab_to_new_window" => Action::MoveTabToNewWindow,
            "split_right" => Action::SplitRight,
            "split_down" => Action::SplitDown,
            "focus_pane_left" => Action::FocusPaneLeft,
            "focus_pane_right" => Action::FocusPaneRight,
            "focus_pane_up" => Action::FocusPaneUp,
            "focus_pane_down" => Action::FocusPaneDown,
            "move_tab_to_pane_left" => Action::MoveTabToPaneLeft,
            "move_tab_to_pane_right" => Action::MoveTabToPaneRight,
            "move_tab_to_pane_up" => Action::MoveTabToPaneUp,
            "move_tab_to_pane_down" => Action::MoveTabToPaneDown,
            "close_pane" => Action::ClosePane,
            "layout_grid" => Action::Layout(Preset::Grid),
            "maximize_pane" => Action::MaximizePane,
            "widen_pane" => Action::WidenPane,
            "narrow_pane" => Action::NarrowPane,
            "equal_panes" => Action::EqualPanes,
            "stop_messages" => Action::StopMessages,
            "note_correction" => Action::NoteCorrection,
            "lessons" => Action::Lessons,
            "receive_messages" => Action::ReceiveMessages,
            "stop_messages_from" => Action::StopMessagesFrom,
            "receive_messages_from" => Action::ReceiveMessagesFrom,
            "new_task" => Action::NewTask,
            "new_task_on_host" => Action::NewTaskOnHost,
            "dispatch_again" => Action::DispatchAgain,
            "message_worker" => Action::MessageWorker,
            "remove_task_worktree" => Action::RemoveTaskWorktree,
            "toggle_observe" => Action::ToggleObserve,
            "toggle_inline_diff" => Action::ToggleInlineDiff,
            "settings" => Action::Settings,
            "updates" => Action::Updates,
            "all_agents" => Action::AllAgents,
            "sessions" => Action::Sessions,
            "connections" => Action::Connections,
            "hosts" => Action::Hosts,
            "devices_pin" => Action::DevicesPin,
            "transfer_send" => Action::TransferSend,
            "transfer_get" => Action::TransferGet,
            "transfers" => Action::Transfers,
            "processes" => Action::Processes,
            "fleet" => Action::Fleet,
            "git" => Action::Git,
            "workflow_graph" => Action::WorkflowGraph,
            "focus_sidebar" => Action::FocusSidebar,
            "focus_diff" => Action::FocusDiff,
            _ if s.contains(':') && !s.starts_with("goto_tab:") && !s.starts_with("profile:") => numbered(s)?,
            _ => {
                let (goto, rest) = match s.strip_prefix("goto_tab:") {
                    Some(r) => (true, r),
                    None => (false, s.strip_prefix("profile:")?),
                };
                let n: u8 = rest.parse().ok()?;
                if !(1..=9).contains(&n) {
                    return None;
                }
                if goto {
                    Action::GotoTab(n)
                } else {
                    Action::OpenProfile(n)
                }
            }
        })
    }

    pub fn all() -> Vec<Action> {
        let mut v = vec![
            Action::NewTab,
            Action::CloseTab,
            Action::NextTab,
            Action::PreviousTab,
            Action::RenameTab,
            Action::ReopenClosedTab,
            Action::DetachTab,
            Action::EndSession,
            Action::MoveTabToNewWindow,
            Action::SplitRight,
            Action::SplitDown,
            Action::FocusPaneLeft,
            Action::FocusPaneRight,
            Action::FocusPaneUp,
            Action::FocusPaneDown,
            Action::MoveTabToPaneLeft,
            Action::MoveTabToPaneRight,
            Action::MoveTabToPaneUp,
            Action::MoveTabToPaneDown,
            Action::ClosePane,
            Action::Layout(Preset::Columns(1)),
            Action::Layout(Preset::Columns(2)),
            Action::Layout(Preset::Columns(3)),
            Action::Layout(Preset::Columns(4)),
            Action::Layout(Preset::Grid),
            Action::Layout(Preset::Rows(2)),
            Action::Layout(Preset::Rows(3)),
            Action::MaximizePane,
            Action::WidenPane,
            Action::NarrowPane,
            Action::EqualPanes,
            Action::MoveTabToPane(1),
            Action::MoveTabToPane(2),
            Action::MoveTabToPane(3),
            Action::MoveTabToPane(4),
            Action::ToggleObserve,
            Action::TabWider,
            Action::TabNarrower,
            Action::TabWidthAuto,
        ];
        v.extend((1..=9).map(Action::GotoTab));
        v.extend((1..=9).map(Action::OpenProfile));
        v.extend([
            Action::AllAgents,
            Action::Sessions,
            Action::DiffView,
            Action::ToggleInlineDiff,
            Action::StatusPanel,
            Action::FocusSidebar,
            Action::FocusDiff,
            Action::StatusPanelWider,
            Action::StatusPanelNarrower,
            Action::GitStrip,
            Action::GitStripNarrow,
            Action::GitStripWide,
            Action::PanelView,
            Action::PanelViewBack,
            Action::PanelViews,
            Action::PanelFold,
            Action::PanelFoldWhenEmpty,
            Action::AttachDetached,
            Action::NewTask,
            Action::NewTaskOnHost,
            Action::DispatchAgain,
            Action::MessageWorker,
            Action::StopMessages,
            Action::ReceiveMessages,
            Action::StopMessagesFrom,
            Action::ReceiveMessagesFrom,
            Action::RemoveTaskWorktree,
            Action::NoteCorrection,
            Action::Lessons,
            Action::Settings,
            Action::Updates,
            Action::ReloadConfig,
            Action::SaveTabs,
            Action::OpenSavedTabs,
            Action::OpenPreviousTabs,
            Action::Copy,
            Action::Paste,
            Action::CommandPalette,
            Action::Connections,
            Action::Hosts,
            Action::DevicesPin,
            Action::TransferSend,
            Action::TransferGet,
            Action::Transfers,
            Action::Processes,
            Action::Fleet,
            Action::Git,
            Action::WorkflowGraph,
        ]);
        v
    }
}

fn layout_label(p: Preset) -> &'static str {
    match p {
        Preset::Columns(1) => "one pane",
        Preset::Columns(2) => "two columns",
        Preset::Columns(3) => "three columns",
        Preset::Columns(4) => "four columns",
        Preset::Grid => "grid (2x2)",
        Preset::Rows(2) => "two rows",
        Preset::Rows(3) => "three rows",
        Preset::Columns(_) | Preset::Rows(_) => "other",
    }
}

fn numbered(s: &str) -> Option<Action> {
    let (head, n) = s.split_once(':')?;
    let n: u8 = n.parse().ok()?;
    Some(match head {
        "layout_columns" if (1..=4).contains(&n) => Action::Layout(Preset::Columns(n)),
        "layout_rows" if (2..=3).contains(&n) => Action::Layout(Preset::Rows(n)),
        "move_tab_to_pane" if (1..=4).contains(&n) => Action::MoveTabToPane(n),
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub sup: bool,
    pub key: String,
}

impl Chord {
    pub fn parse(s: &str) -> Option<Chord> {
        let mut c = Chord { ctrl: false, shift: false, alt: false, sup: false, key: String::new() };
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let (key, mods) = parts.split_last()?;
        for m in mods {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => c.ctrl = true,
                "shift" => c.shift = true,
                "alt" | "opt" | "option" => c.alt = true,
                "super" | "cmd" | "win" => c.sup = true,
                _ => return None,
            }
        }
        if key.is_empty() {
            return None;
        }
        c.key = key.to_lowercase();
        Some(c)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = vec![];
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.sup {
            parts.push(if cfg!(target_os = "macos") { "Cmd" } else { "Super" }.to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        let mut k = self.key.clone();
        if let Some(first) = k.get(..1) {
            k = first.to_uppercase() + &k[1..];
        }
        parts.push(k);
        f.write_str(&parts.join("+"))
    }
}

#[derive(Clone, Debug)]
pub struct Keymap {
    binds: Vec<(Chord, Action)>,
    edits: Vec<(Chord, Option<Action>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySet {
    Control,
    Command,
}

const COMMAND: &[(&str, Action)] = &[
    ("cmd+t", Action::NewTab),
    ("cmd+w", Action::CloseTab),
    ("ctrl+tab", Action::NextTab),
    ("ctrl+shift+tab", Action::PreviousTab),
    ("cmd+shift+]", Action::NextTab),
    ("cmd+shift+[", Action::PreviousTab),
    ("cmd+shift+t", Action::ReopenClosedTab),
    ("cmd+shift+p", Action::CommandPalette),
    ("cmd+,", Action::Settings),
    ("cmd+shift+y", Action::DiffView),
    ("cmd+shift+s", Action::StatusPanel),
    ("cmd+shift+b", Action::GitStrip),
    ("cmd+alt+[", Action::GitStripNarrow),
    ("cmd+alt+]", Action::GitStripWide),
    ("cmd+shift+j", Action::PanelView),
    ("cmd+shift+h", Action::PanelFold),
    ("cmd+shift+a", Action::AllAgents),
    ("cmd+shift+o", Action::Sessions),
    ("cmd+shift+k", Action::Processes),
    ("cmd+shift+f", Action::Fleet),
    ("cmd+shift+e", Action::FocusSidebar),
    ("cmd+shift+g", Action::FocusDiff),
    ("cmd+shift+r", Action::RenameTab),
    ("cmd+d", Action::SplitRight),
    ("cmd+shift+d", Action::SplitDown),
    ("cmd+alt+left", Action::FocusPaneLeft),
    ("cmd+alt+right", Action::FocusPaneRight),
    ("cmd+alt+up", Action::FocusPaneUp),
    ("cmd+alt+down", Action::FocusPaneDown),
    ("cmd+alt+shift+left", Action::MoveTabToPaneLeft),
    ("cmd+alt+shift+right", Action::MoveTabToPaneRight),
    ("cmd+alt+shift+up", Action::MoveTabToPaneUp),
    ("cmd+alt+shift+down", Action::MoveTabToPaneDown),
    ("cmd+shift+x", Action::ClosePane),
    ("cmd+alt+shift+1", Action::Layout(Preset::Columns(1))),
    ("cmd+alt+shift+2", Action::Layout(Preset::Columns(2))),
    ("cmd+alt+shift+3", Action::Layout(Preset::Columns(3))),
    ("cmd+alt+shift+4", Action::Layout(Preset::Columns(4))),
    ("cmd+alt+shift+5", Action::Layout(Preset::Grid)),
    ("cmd+alt+shift+8", Action::Layout(Preset::Rows(2))),
    ("cmd+alt+shift+9", Action::Layout(Preset::Rows(3))),
    ("cmd+shift+m", Action::MaximizePane),
    ("cmd+alt+shift+=", Action::WidenPane),
    ("cmd+alt+shift+-", Action::NarrowPane),
    ("cmd+alt+shift+0", Action::EqualPanes),
    ("cmd+shift+n", Action::NoteCorrection),
    ("cmd+c", Action::Copy),
    ("cmd+v", Action::Paste),
    ("shift+insert", Action::Paste),
    ("paste", Action::Paste),
];

fn command_binds() -> Vec<(Chord, Action)> {
    let chord = |s: &str| Chord::parse(s).expect("default chord");
    let mut binds: Vec<(Chord, Action)> = COMMAND.iter().map(|(s, a)| (chord(s), *a)).collect();
    for n in 1..=9u8 {
        binds.push((chord(&format!("cmd+{n}")), Action::GotoTab(n)));
        binds.push((chord(&format!("cmd+alt+{n}")), Action::OpenProfile(n)));
    }
    binds
}

pub fn shown(text: &str) -> Cow<'_, str> {
    if COMMAND_SHOWN.load(Ordering::Relaxed) {
        Cow::Owned(in_command_keys(text))
    } else {
        Cow::Borrowed(text)
    }
}

fn in_command_keys(text: &str) -> String {
    let command = command_binds();
    let mut names: Vec<(String, String)> = Keymap::default()
        .binds
        .iter()
        .filter_map(|(c, a)| {
            let to = &command.iter().find(|(_, x)| x == a)?.0;
            Some((c.to_string(), to.to_string()))
        })
        .collect();
    names.sort_by_key(|(from, _)| std::cmp::Reverse(from.len()));
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((from, to)) = names.iter().find(|(from, _)| rest.starts_with(from.as_str())) {
            out.push_str(to);
            rest = &rest[from.len()..];
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

impl Default for Keymap {
    fn default() -> Self {
        let mut binds = vec![];
        let mut b = |s: &str, a| binds.push((Chord::parse(s).expect("default chord"), a));
        b("ctrl+shift+t", Action::NewTab);
        b("ctrl+shift+w", Action::CloseTab);
        b("ctrl+tab", Action::NextTab);
        b("ctrl+shift+tab", Action::PreviousTab);
        b("ctrl+pagedown", Action::NextTab);
        b("ctrl+pageup", Action::PreviousTab);
        for n in 1..=9u8 {
            b(&format!("alt+{n}"), Action::GotoTab(n));
        }
        for n in 1..=9u8 {
            b(&format!("ctrl+shift+{n}"), Action::OpenProfile(n));
        }
        b("ctrl+shift+p", Action::CommandPalette);
        b("ctrl+,", Action::Settings);
        b("ctrl+shift+d", Action::DiffView);
        b("ctrl+shift+s", Action::StatusPanel);
        b("ctrl+shift+b", Action::GitStrip);
        b("ctrl+shift+[", Action::GitStripNarrow);
        b("ctrl+shift+]", Action::GitStripWide);
        b("ctrl+shift+j", Action::PanelView);
        b("ctrl+shift+h", Action::PanelFold);
        b("ctrl+shift+a", Action::AllAgents);
        b("ctrl+shift+o", Action::Sessions);
        b("ctrl+shift+k", Action::Processes);
        b("ctrl+shift+f", Action::Fleet);
        b("ctrl+shift+e", Action::FocusSidebar);
        b("ctrl+shift+g", Action::FocusDiff);
        b("ctrl+shift+r", Action::RenameTab);
        b("ctrl+shift+\\", Action::SplitRight);
        b("ctrl+shift+-", Action::SplitDown);
        b("ctrl+shift+left", Action::FocusPaneLeft);
        b("ctrl+shift+right", Action::FocusPaneRight);
        b("ctrl+shift+up", Action::FocusPaneUp);
        b("ctrl+shift+down", Action::FocusPaneDown);
        b("ctrl+shift+alt+left", Action::MoveTabToPaneLeft);
        b("ctrl+shift+alt+right", Action::MoveTabToPaneRight);
        b("ctrl+shift+alt+up", Action::MoveTabToPaneUp);
        b("ctrl+shift+alt+down", Action::MoveTabToPaneDown);
        b("ctrl+shift+x", Action::ClosePane);
        for n in 1..=4u8 {
            b(&format!("alt+shift+{n}"), Action::Layout(Preset::Columns(n)));
        }
        b("alt+shift+5", Action::Layout(Preset::Grid));
        b("alt+shift+8", Action::Layout(Preset::Rows(2)));
        b("alt+shift+9", Action::Layout(Preset::Rows(3)));
        b("ctrl+shift+m", Action::MaximizePane);
        b("ctrl+shift+alt+=", Action::WidenPane);
        b("ctrl+shift+alt+-", Action::NarrowPane);
        b("ctrl+shift+alt+0", Action::EqualPanes);
        b("ctrl+shift+n", Action::NoteCorrection);
        b("ctrl+shift+c", Action::Copy);
        b("ctrl+shift+v", Action::Paste);
        b("shift+insert", Action::Paste);
        b("paste", Action::Paste);
        if cfg!(windows) {
            b("ctrl+v", Action::Paste);
        }
        Keymap { binds, edits: vec![] }
    }
}

impl Keymap {
    pub fn apply(&mut self, value: &str) -> Result<(), String> {
        let (chord, action) = value.rsplit_once('=').ok_or_else(|| format!("keybind {value:?}: want CHORD=ACTION"))?;
        let chord = Chord::parse(chord).ok_or_else(|| format!("keybind {value:?}: bad key {chord:?}"))?;
        let action = match action.trim() {
            "unbind" => None,
            name => Some(Action::parse(name).ok_or_else(|| format!("keybind {value:?}: unknown action {action:?}"))?),
        };
        self.edit(&chord, action);
        self.edits.push((chord, action));
        Ok(())
    }

    fn edit(&mut self, chord: &Chord, action: Option<Action>) {
        self.binds.retain(|(c, _)| c != chord);
        self.binds.extend(action.map(|a| (chord.clone(), a)));
    }

    pub fn use_set(&mut self, set: KeySet) {
        self.binds = match set {
            KeySet::Control => Keymap::default().binds,
            KeySet::Command => command_binds(),
        };
        for (chord, action) in self.edits.clone() {
            self.edit(&chord, action);
        }
    }

    pub fn show_set(set: KeySet) {
        COMMAND_SHOWN.store(set == KeySet::Command, Ordering::Relaxed);
    }

    pub fn action(&self, chord: &Chord) -> Option<Action> {
        self.binds.iter().find(|(c, _)| c == chord).map(|(_, a)| *a)
    }

    pub fn chord_for(&self, a: Action) -> Option<&Chord> {
        self.binds.iter().find(|(_, x)| *x == a).map(|(c, _)| c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_parse_rebind_and_unbind() {
        let mut k = Keymap::default();
        let ch = |s: &str| Chord::parse(s).unwrap();
        assert_eq!(k.action(&ch("ctrl+shift+t")), Some(Action::NewTab));
        assert_eq!(k.action(&ch("Ctrl+Shift+T")), Some(Action::NewTab));
        assert_eq!(k.action(&ch("alt+3")), Some(Action::GotoTab(3)));
        assert_eq!(k.action(&ch("ctrl+shift+tab")), Some(Action::PreviousTab));
        assert_eq!(k.action(&ch("ctrl+shift+d")), Some(Action::DiffView));
        assert_eq!(k.action(&ch("ctrl+shift+r")), Some(Action::RenameTab));
        assert_eq!(k.action(&ch("ctrl+r")), None);
        assert_eq!(k.action(&ch("ctrl+shift+e")), Some(Action::FocusSidebar));
        assert_eq!(k.action(&ch("ctrl+shift+g")), Some(Action::FocusDiff));
        assert_eq!(k.action(&ch("ctrl+e")), None, "Claude Code's line end");
        for a in Action::all() {
            assert_eq!(Action::parse(&a.name()), Some(a), "{a:?}");
        }
        for s in
            ["ctrl+c", "ctrl+d", "ctrl+s", "ctrl+t", "ctrl+r", "alt+p", "alt+m", "alt+t", "shift+tab", "tab", "escape"]
        {
            assert_eq!(k.action(&ch(s)), None, "{s} must reach the application");
        }
        assert_eq!(k.action(&ch("ctrl+v")).is_some(), cfg!(windows));
        k.apply("ctrl+shift+n=new_tab").unwrap();
        k.apply("ctrl+shift+t=unbind").unwrap();
        assert_eq!(k.action(&ch("ctrl+shift+n")), Some(Action::NewTab));
        assert_eq!(k.action(&ch("ctrl+shift+t")), None);
        assert_eq!(k.chord_for(Action::NewTab).unwrap().to_string(), "Ctrl+Shift+N");
        assert!(k.apply("ctrl+shift+x=fly").is_err());
        assert!(k.apply("hyper+x=new_tab").is_err());
        assert!(k.apply("nothing").is_err());
        assert_eq!(Action::parse("goto_tab:10"), None);
        assert_eq!(Action::parse("profile:0"), None);
        assert_eq!(Action::parse("profile:10"), None);
        assert_eq!(Action::parse("profile:x"), None);
        assert_eq!(Action::parse("profile:3"), Some(Action::OpenProfile(3)));
        assert_eq!(k.action(&ch("ctrl+shift+1")), Some(Action::OpenProfile(1)));
        assert_eq!(k.action(&ch("Ctrl+Shift+9")), Some(Action::OpenProfile(9)));
        assert_eq!(k.action(&ch("ctrl+shift+0")), None);
        assert_eq!(k.action(&ch("ctrl+1")), None, "plain Ctrl+digit stays with the program");
        assert_eq!(k.action(&ch("alt+1")), Some(Action::GotoTab(1)), "Alt+digit still goes to a tab");
        assert_eq!(k.chord_for(Action::OpenProfile(2)).unwrap().to_string(), "Ctrl+Shift+2");
        k.apply("ctrl+shift+2=unbind").unwrap();
        assert_eq!(k.action(&ch("ctrl+shift+2")), None);
        assert_eq!(k.chord_for(Action::OpenProfile(2)), None);
        k.apply("ctrl+alt+7=profile:2").unwrap();
        assert_eq!(k.action(&ch("ctrl+alt+7")), Some(Action::OpenProfile(2)));
        k.apply("ctrl+shift+1=goto_tab:4").unwrap();
        assert_eq!(k.action(&ch("ctrl+shift+1")), Some(Action::GotoTab(4)));
        for a in Action::all() {
            assert_eq!(Action::parse(&a.name()), Some(a));
        }
    }

    #[test]
    fn a_wrong_keybind_line_leaves_the_key_as_it_was() {
        let ch = Chord::parse("ctrl+shift+t").unwrap();
        let mut k = Keymap::default();
        assert!(k.apply("ctrl+shift+t=no_such_action").is_err());
        assert_eq!(k.action(&ch), Some(Action::NewTab));
        k.use_set(KeySet::Control);
        assert_eq!(k.action(&ch), Some(Action::NewTab));
    }

    #[test]
    fn command_keys_cover_every_control_action_once_and_keep_keybind_lines() {
        let ch = |s: &str| Chord::parse(s).unwrap();
        let control = Keymap::default();
        let mut k = Keymap::default();
        k.apply("cmd+t=git").unwrap();
        k.apply("cmd+w=unbind").unwrap();
        k.apply("ctrl+shift+u=new_tab").unwrap();
        k.use_set(KeySet::Command);
        assert_eq!(k.action(&ch("cmd+t")), Some(Action::Git), "a keybind line wins over the set");
        assert_eq!(k.action(&ch("cmd+w")), None);
        assert_eq!(k.action(&ch("ctrl+shift+u")), Some(Action::NewTab));
        assert_eq!(k.action(&ch("ctrl+shift+t")), None, "the control keys go to the program");
        k.use_set(KeySet::Control);
        assert_eq!(k.action(&ch("ctrl+shift+t")), Some(Action::NewTab));
        assert_eq!(k.action(&ch("cmd+c")), None);
        assert_eq!(k.action(&ch("cmd+t")), Some(Action::Git), "kept over a change of the set");

        let mut k = Keymap::default();
        k.use_set(KeySet::Command);
        for (_, a) in &control.binds {
            assert!(k.chord_for(*a).is_some(), "{a:?} has a command key");
        }
        let mut seen = std::collections::HashSet::new();
        for (c, _) in &k.binds {
            assert!(seen.insert(c.clone()), "duplicate {c}");
            assert!(c.sup || !c.ctrl || c.key == "tab", "{c} leaves Ctrl to the program");
        }
        for s in ["cmd+q", "cmd+h", "cmd+alt+h", "cmd+alt+d", "cmd+shift+3", "cmd+shift+4", "cmd+shift+5", "cmd+tab"] {
            assert_eq!(k.action(&ch(s)), None, "{s} is the system's");
        }
        for (s, a) in [
            ("cmd+c", Action::Copy),
            ("cmd+v", Action::Paste),
            ("cmd+1", Action::GotoTab(1)),
            ("cmd+alt+9", Action::OpenProfile(9)),
            ("cmd+d", Action::SplitRight),
            ("cmd+shift+d", Action::SplitDown),
            ("cmd+alt+shift+4", Action::Layout(Preset::Columns(4))),
            ("cmd+alt+shift+5", Action::Layout(Preset::Grid)),
            ("cmd+alt+shift+9", Action::Layout(Preset::Rows(3))),
            ("cmd+shift+m", Action::MaximizePane),
            ("cmd+alt+shift+=", Action::WidenPane),
            ("cmd+alt+shift+-", Action::NarrowPane),
            ("cmd+alt+shift+0", Action::EqualPanes),
        ] {
            assert_eq!(k.action(&ch(s)), Some(a), "{s}");
        }
    }

    #[test]
    fn a_hint_names_the_command_keys() {
        let sup = if cfg!(target_os = "macos") { "Cmd" } else { "Super" };
        for (from, to) in [
            ("empty · Ctrl+Shift+T new tab · Ctrl+Shift+X close pane", "empty · @+T new tab · @+Shift+X close pane"),
            ("Ctrl+Shift+Down, Ctrl+Shift+D", "Alt+@+Down, @+Shift+Y"),
            ("Ctrl+Shift+\\ splits; Ctrl+, opens", "@+D splits; @+, opens"),
            ("input on · Ctrl+Shift+I to stop", "input on · Ctrl+Shift+I to stop"),
        ] {
            assert_eq!(in_command_keys(from), to.replace('@', sup));
        }
    }

    #[test]
    fn panel_actions_have_their_own_default_chords_and_are_in_the_palette() {
        let k = Keymap::default();
        let ch = |s: &str| Chord::parse(s).unwrap();
        let want = [
            (Some("ctrl+shift+j"), Action::PanelView, "panel_view", Some("Ctrl+Shift+J")),
            (Some("ctrl+shift+h"), Action::PanelFold, "panel_fold", Some("Ctrl+Shift+H")),
            (None, Action::PanelViewBack, "panel_view_back", None),
            (None, Action::PanelViews, "panel_views", None),
            (None, Action::PanelFoldWhenEmpty, "panel_fold_when_empty", None),
        ];
        let all = Action::all();
        for (chord, action, name, shown) in want {
            if let Some(c) = chord {
                assert_eq!(k.action(&ch(c)), Some(action), "{c}");
                assert_eq!(k.binds.iter().filter(|(b, _)| *b == ch(c)).count(), 1, "{c} bound once");
            }
            assert_eq!((action.name(), Action::parse(name)), (name.to_string(), Some(action)));
            assert!(all.contains(&action) && !action.label().is_empty(), "{name} is in the palette");
            assert_eq!(k.chord_for(action).map(|c| c.to_string()), shown.map(str::to_string));
        }
        let mut k = Keymap::default();
        k.apply("ctrl+alt+j=panel_view").unwrap();
        assert_eq!(k.action(&ch("ctrl+alt+j")), Some(Action::PanelView));
    }

    #[test]
    fn the_workflow_graph_is_a_palette_action_without_a_default_chord() {
        let k = Keymap::default();
        let a = Action::WorkflowGraph;
        assert_eq!((a.name(), Action::parse("workflow_graph")), ("workflow_graph".to_string(), Some(a)));
        assert!(Action::all().contains(&a) && a.label().starts_with("Workflow graph"));
        assert_eq!(k.chord_for(a), None);
    }

    #[test]
    fn git_strip_actions_have_their_own_default_chords_and_are_in_the_palette() {
        let k = Keymap::default();
        let ch = |s: &str| Chord::parse(s).unwrap();
        let want = [
            ("ctrl+shift+b", Action::GitStrip, "git_strip", "Ctrl+Shift+B"),
            ("ctrl+shift+[", Action::GitStripNarrow, "git_strip_narrow", "Ctrl+Shift+["),
            ("ctrl+shift+]", Action::GitStripWide, "git_strip_wide", "Ctrl+Shift+]"),
        ];
        let all = Action::all();
        for (chord, action, name, shown) in want {
            assert_eq!(k.action(&ch(chord)), Some(action), "{chord}");
            assert_eq!(k.binds.iter().filter(|(c, _)| *c == ch(chord)).count(), 1, "{chord} bound once");
            assert_eq!((action.name(), Action::parse(name)), (name.to_string(), Some(action)));
            assert!(all.contains(&action) && !action.label().is_empty(), "{name} is in the palette");
            assert_eq!(k.chord_for(action).map(|c| c.to_string()), Some(shown.to_string()));
        }
        let mut k = Keymap::default();
        k.apply("ctrl+alt+b=git_strip").unwrap();
        k.apply("ctrl+shift+b=unbind").unwrap();
        assert_eq!(k.action(&ch("ctrl+alt+b")), Some(Action::GitStrip));
        assert_eq!(k.action(&ch("ctrl+shift+b")), None);
    }

    #[test]
    fn pane_actions_have_unbound_default_chords() {
        let k = Keymap::default();
        let ch = |s: &str| Chord::parse(s).unwrap();
        let want = [
            ("ctrl+shift+\\", Action::SplitRight, "split_right"),
            ("ctrl+shift+-", Action::SplitDown, "split_down"),
            ("ctrl+shift+left", Action::FocusPaneLeft, "focus_pane_left"),
            ("ctrl+shift+right", Action::FocusPaneRight, "focus_pane_right"),
            ("ctrl+shift+up", Action::FocusPaneUp, "focus_pane_up"),
            ("ctrl+shift+down", Action::FocusPaneDown, "focus_pane_down"),
            ("ctrl+shift+alt+left", Action::MoveTabToPaneLeft, "move_tab_to_pane_left"),
            ("ctrl+shift+alt+right", Action::MoveTabToPaneRight, "move_tab_to_pane_right"),
            ("ctrl+shift+alt+up", Action::MoveTabToPaneUp, "move_tab_to_pane_up"),
            ("ctrl+shift+alt+down", Action::MoveTabToPaneDown, "move_tab_to_pane_down"),
            ("ctrl+shift+x", Action::ClosePane, "close_pane"),
        ];
        let all = Action::all();
        for (chord, action, name) in want {
            assert_eq!(k.action(&ch(chord)), Some(action), "{chord}");
            assert_eq!(action.name(), name);
            assert_eq!(Action::parse(name), Some(action));
            assert!(all.contains(&action), "{name} is in the palette");
            assert_eq!(k.binds.iter().filter(|(c, _)| *c == ch(chord)).count(), 1, "{chord} bound once");
            assert_eq!(k.chord_for(action), Some(&ch(chord)));
        }
        assert_eq!(ch("ctrl+shift+\\").to_string(), "Ctrl+Shift+\\");
        let mut seen = std::collections::HashSet::new();
        for (c, _) in &k.binds {
            assert!(seen.insert(c.clone()), "duplicate default chord {c}");
        }
    }

    #[test]
    fn mv2_pane_actions_have_their_chords_names_and_palette_entries() {
        let k = Keymap::default();
        let ch = |s: &str| Chord::parse(s).unwrap();
        let want = [
            ("alt+shift+1", Action::Layout(Preset::Columns(1)), "layout_columns:1", "Layout: one pane"),
            ("alt+shift+2", Action::Layout(Preset::Columns(2)), "layout_columns:2", "Layout: two columns"),
            ("alt+shift+3", Action::Layout(Preset::Columns(3)), "layout_columns:3", "Layout: three columns"),
            ("alt+shift+4", Action::Layout(Preset::Columns(4)), "layout_columns:4", "Layout: four columns"),
            ("alt+shift+5", Action::Layout(Preset::Grid), "layout_grid", "Layout: grid (2x2)"),
            ("alt+shift+8", Action::Layout(Preset::Rows(2)), "layout_rows:2", "Layout: two rows"),
            ("alt+shift+9", Action::Layout(Preset::Rows(3)), "layout_rows:3", "Layout: three rows"),
            ("ctrl+shift+m", Action::MaximizePane, "maximize_pane", "Maximize pane / show all panes"),
            ("ctrl+shift+alt+=", Action::WidenPane, "widen_pane", "Widen pane (5 %)"),
            ("ctrl+shift+alt+-", Action::NarrowPane, "narrow_pane", "Narrow pane (5 %)"),
            ("ctrl+shift+alt+0", Action::EqualPanes, "equal_panes", "Equal pane sizes"),
        ];
        let all = Action::all();
        for (chord, action, name, label) in want {
            assert_eq!(k.action(&ch(chord)), Some(action), "{chord}");
            assert_eq!((action.name().as_str(), action.label().as_str()), (name, label));
            assert_eq!(Action::parse(name), Some(action));
            assert!(all.contains(&action), "{name} is in the palette");
            assert_eq!(k.chord_for(action), Some(&ch(chord)));
        }
        for n in 1..=4u8 {
            let a = Action::MoveTabToPane(n);
            assert_eq!(a.name(), format!("move_tab_to_pane:{n}"));
            assert_eq!(a.label(), format!("Move tab to pane {n}"));
            assert_eq!(Action::parse(&a.name()), Some(a));
            assert!(all.contains(&a));
            assert_eq!(k.chord_for(a), None, "no default chord");
        }
        for bad in [
            "layout_columns:0",
            "layout_columns:5",
            "layout_rows:1",
            "layout_rows:4",
            "layout_rows:x",
            "move_tab_to_pane:0",
            "move_tab_to_pane:5",
            "layout_grid:1",
            "layout:2",
        ] {
            assert_eq!(Action::parse(bad), None, "{bad}");
        }
        assert_eq!(k.action(&ch("alt+1")), Some(Action::GotoTab(1)), "Alt+1 still goes to a tab");
        assert_eq!(k.action(&ch("ctrl+shift+1")), Some(Action::OpenProfile(1)));
        let pos = |a: Action| all.iter().position(|x| *x == a);
        assert_eq!(pos(Action::Layout(Preset::Columns(1))), pos(Action::ClosePane).map(|p| p + 1));
        let mut seen = std::collections::HashSet::new();
        for (c, _) in &k.binds {
            assert!(seen.insert(c.clone()), "duplicate default chord {c}");
        }
    }

    #[test]
    fn tab_width_actions_are_palette_only_like_the_sidebar_s() {
        let k = Keymap::default();
        let all = Action::all();
        let want = [
            (Action::TabWider, "tab_wider", "Tab wider"),
            (Action::TabNarrower, "tab_narrower", "Tab narrower"),
            (Action::TabWidthAuto, "tab_width_auto", "Tab width: automatic"),
            (Action::StatusPanelWider, "status_panel_wider", "Sidebar wider"),
            (Action::StatusPanelNarrower, "status_panel_narrower", "Sidebar narrower"),
        ];
        for (a, name, label) in want {
            assert_eq!((a.name(), a.label()), (name.to_string(), label.to_string()));
            assert_eq!(Action::parse(name), Some(a));
            assert!(all.contains(&a), "{name} is in the palette");
            assert_eq!(k.chord_for(a), None, "{name} has no default chord");
        }
        let mut k = Keymap::default();
        k.apply("ctrl+alt+right=tab_wider").unwrap();
        assert_eq!(k.action(&Chord::parse("ctrl+alt+right").unwrap()), Some(Action::TabWider), "a keybind line");
    }
}
