## haetty-gui

The `haetty` binary: the winit window, the windowless subcommands and the client side of the daemon.

### `crates/haetty-gui/build.rs`

Build information for `haetty --version`, passed to the crate as `HAETTY_BUILD_COMMIT` and `HAETTY_BUILD_DATE` (read with `env!`).

- Commit: `HAETTY_BUILD_COMMIT`, else `git rev-parse --short=12 HEAD`, else `unknown`.
- Date: UTC, from `SOURCE_DATE_EPOCH`, else now. `date` formats a Unix time as `YYYY-MM-DD` (days-to-civil after H. Hinnant).
- Version: the crate's, unless `HAETTY_BUILD_VERSION` is set. Only test builds set it (`scripts/e2e/update.sh` builds a 0.x.0 and a 0.x.1 from one tree); releases never do. The updater compares this version (stage PU).
- Re-runs when the checkout's `HEAD`, the branch it points to or `packed-refs` moves (worktrees have their own `HEAD`). Uncommitted edits do not trigger it: a dev build names the commit it is based on.
- Windows: links the application icon (`assets/icon/haetty.ico`, committed, see `assets/icon/README.md`) as icon resource 1, so Explorer, the taskbar, shortcuts and the window (`icon.rs`) show it. An MSVC build would use `rc.exe`; that is not set up.

### `crates/haetty-gui/src/agentview.rs`

An agent's record (stage PH, H2): a read-only view over the terminal area, opened from the sidebar's Agents section. It shows the prompt's first line, the tool calls with their times, errors, tokens and the last message.

- Source: the agent's transcript, `<session>/subagents/agent-<id>.jsonl`, which Claude Code writes a little after its hooks. `transcript_of` builds the path beside the conversation's `<dir>/<session>.jsonl`. Before the file exists the view shows what the hooks gave.
- Read off the UI thread; only the last 1 MiB (`TAIL`) is read. `parse` skips a cut first line (`cut`). Times are `HH:MM:SS` in UTC, as Claude Code writes them.
- Shown, never logged.
- Keys: `j`/`k` or Down/Up, Space/PageDown, `b`/PageUp, `g`/Home, `G`/End, `r` rereads, Esc or `q` closes.

### `crates/haetty-gui/src/app.rs`

The winit application: one window with tabs. Each tab is a session in the daemon (`haetty daemon`, started on demand); this process is a client that mirrors their screens (DESIGN.md §3.1, §3.6). The window grid is the active tab's screen plus the cells haetty draws itself (tab bar from two tabs on, palette, hints; `crate::ui`). The `app_*.rs` files are children of this one and reach `Win`'s fields.

- Hints and a pending close request last `CONFIRM` (3 s). Close needs the same shortcut twice within it while the program runs (no dialog, §2.2); an exited tab closes at once.
- `UserEvent` carries events from other threads into the event loop: session events, the updater (stage PU), the sidebar's background reads (PH H2), selection copies (PX), remote links (R2), daemon answers (R3), host session lists (R7), agent records, the Hosts screen and tailnet state (P6, T1, TS).
- `Secret<String>` wraps typed or ssh-terminal text in events: shown, never logged. Logs hold ids, counts and state words only, never titles, typed text or the content of keys and IME events (`log_key`, `log_ime`).
- `TabSpec`: program, arguments, folder and a name to show until the program sets a title. `once` holds arguments for the first start only, never saved (a worker's task prompt, DESIGN.md §8.1). `plain` marks a one-off command (the Connections screen's `claude mcp ...`): no Claude Code integration, never saved. `custom` marks a name given by the person, which is kept over automatic names.
- Tab name order: the person's name; Claude Code's session name (`--name`, `/rename` or its own title); `repo:branch` (Claude Code tabs); a restored name while the program has no title; the title. A worker tab keeps its state glyph and an own name replaces the task title.
- `Tab::refresh_git` rereads `repo:branch` when the folder changed or 3 s passed (files under `.git` only; Claude Code tabs).
- `Tab::asking`: program input is refused while a permission dialog is open or was answered and its turn has not ended (K1). The daemon would refuse it anyway (§3.7); the window says why.
- `Tab::mark`: the hooks' attention, or for an SSH tab without hooks the program's OSC 7501 record (`status_mark`: `blocked` asks; `done`, `idle` and `error` wait; `working` and `clear` none).
- `Tab::dropped`: an SSH tab whose `ssh` ended with its connection error.
- Wayland scale (A7): the scale arrives only after the surface is shown on an output, and a session's PTY size (cells and pixels) must not be set from a guess. The window draws a blank frame of the requested grid (`PendingStart`, `blank_frame`) and opens its tabs when the scale is known, or after `SCALE_WAIT` (300 ms; 1.0 when no event comes). On a scale change the grid stays and the window gets the pixels it needs; keeping the pixels instead gave a 64x19 grid for `--cols 80 --rows 24` at 125 %. The test checks that a requested grid comes back at 100, 125, 150 and 200 %. Windows opens its first tabs the same way (`WindowSystem::opens_tabs_after_first_frame`, 2026-12-25): winit reported a `Resized` of another size (1424x714 px on the Windows PC, seen on a desktop of the test's own) before the asked one, and tabs opened at once got two resizes from it; `scripts/e2e/windows/panes.ps1` counts them.
- The integrated title row (`titlebar.rs`) is one more row than the requested rows; the program keeps the requested rows. It is always shown, with the window buttons in it. The title row has no menu.
- `Win::asked_redraw`: a `RedrawRequested` that haetty did not ask for is the system's (X11 `Expose`); the window lost its contents, so the frame is drawn in full. X11 also sends it on every map, also after un-minimizing.
- Grid size: `grid_for_tab(i)` (`app_panes.rs`; `grid_for_new` for a tab about to open) is the tab's pane area minus the tab bar, the status row of a Claude Code tab and the status panel; with one pane the pane area is the window minus the docked sidebar and the docked diff. `panel_cols` is the docked sidebar: `sidebar = auto`, not hidden by the person, window at least `sidebar-min-cols` wide (DESIGN.md §13.3); it is the same for every tab, so switching tabs never resizes. In a narrow window the sidebar is shown over the terminal (Ctrl+Shift+S), which keeps its size. Ctrl+Shift+E gives the docked sidebar the keyboard (stage PI): nothing typed reaches the program.
- Start (DESIGN.md §3.8): `start_tabs` takes back sessions of a gone window (crashed or killed) still in the daemon, then restores only saved tabs the daemon does not have, then the requested program. A tab without a folder of its own gets one from `config::tab_folder`: a window's first tab the window's starting folder; a later one the active tab's (`new-tab-folder = active`, the default; else the starting folder) or the home folder (`new-tab-folder = home`; `config::home_folder`, else the starting folder). A tab with a folder of its own (restored, a worker, a remote tab, whose session `bring` makes from its own spec) keeps it. The starting folder (`App::start_cwd`, read when a tab opens, so a changed `start-folder` applies to the next one): with `start-folder = home` (or `auto`, the default, when haetty was not started from a terminal: `StartFolder::at_home` with `Options.from_terminal`, read once in `main` by `started_from_terminal`: on Windows the parent's console (`AttachConsole(ATTACH_PARENT_PROCESS)`, then `FreeConsole`; a console build counts a console shared with another process), on Linux a terminal on stdin, stdout or stderr) the home folder (`%USERPROFILE%` on Windows, `$HOME` elsewhere; when it is unset or empty, as with `launch`); with `launch` the working folder the window was started in, except `%SystemRoot%`, its `System32` or `SysWOW64` (what a window started by the shell rather than a shortcut inherits), which become `%USERPROFILE%` (`config::start_folder`). A window started for one session (`HAETTY_ATTACH` without `HAETTY_WINDOW`) never rotates, restores or adopts: while no window of the set runs it stays outside the set and never writes "last"; while one runs it joins the set with a new id (`app_windows.rs`). "last" becomes "previous" before the first tab rewrites "last". Exited sessions no window shows are closed.
- `open_saved` (the count of `reopen`, which also returns the rows it could not open: a folder that is gone, a program that does not start, `Reopened::Failed` of `open_saved_remote`; never a row passed over as already open; every row when the daemon gives no session list in two tries, and then nothing is opened): tabs whose folder is gone are skipped; a conversation already running in the daemon (any window) is never resumed twice, and the daemon is asked at once, not taken from the tabs' Claude Code state, which arrives later. A shell tab saved while a proxied `claude` ran in it reopens as the shell, with `claude --resume` typed ahead into it, in claude's folder (`tabsets::shell_resume`, `haetty_cc::resume::folder_in`): a tab set saved before 2026-12-20 may name where the shell started instead. With `restore-claude` on, such a tab saves claude's folder (`Tab::learn_claude_folder`, read from the hook-reported transcript until found, at most while it is under 1 MiB), not the shell's. `without_resume` strips an earlier `--resume` from saved arguments; the session id says which.
- `open_saved` and agy (with `programs` on): a saved tab whose agent column says `agy` continues agy's conversation. `tabsets::agent_resume` decides: a tab whose program is agy (`haetty_cc::programs::agy::is_agy`) gets `agy::resume_args` of its saved arguments; any other program is taken for a shell and gets `agy::resume_line` typed ahead, only with `restore-claude` on; a tab of another machine, a Claude Code tab and a tab without the column are left alone. `tabsets::with_agent` puts that on top of what `open_saved` chose for Claude Code (a `claude --resume` line already chosen for the tab is kept) and is the one line `open_saved` calls. The column is written by `saved_tab` from `Tab.agent_track.column(Tab::program_mark())` (`tabsets::AgentTrack`): `agy` only while the mark says agy and no other program's mark stood in the tab during the same run. `AgentTrack::step(before, after)` is called where a tab takes over a new mark; it notes a direct change from one program's mark to another's (cleared when the mark goes), and says whether the column changed, which is when the tabs are saved: at agy's start and end, not at each state, and not at all while agy and another program alternate. A mark exists only while the daemon sees the program through its hooks, the tab has not exited and no Claude Code runs in it, and `programs` off leaves every mark empty. A window that attaches to a session whose programs already alternated starts the track anew. `agent_resume` and the two `agy` functions take the conversation's id as an option and are called with none: the window does not have the id. Not covered by a test: that `open_saved`, `saved_tab` (the agent column, and the call of `saved_args`) and the mark block call these functions (four lines); the person's check 41 does (its steps (d) and (e) for the mark block and the call of `saved_args`).
- New sessions: the folder is the active tab's (what its program reported by OSC 7, else where the tab started; Claude Code reports none, so a tab next to a worker opens in the worker's worktree). The environment is haetty's own, without `config::CHILD_MARKERS`, plus `config::SAVING_ENV` in saving mode; it is never stored (DESIGN.md §3.6), since the daemon may run in an older environment.
- Closing a tab with a running program takes two actions within `CONFIRM` (3 s) on the same tab (`request_close`, `close_confirmed`); the key and the palette's Close tab share the pending state and differ only in the hint (`close_hint`, `CloseVia`): the key's reads "KEY again closes this tab", the palette's "Close tab again, or KEY, closes this tab" (without KEY when the action is unbound). An exited tab closes at once.
- Windows closing: closing the window ends its sessions; the tab set "last" keeps them for the next start. A crashed or killed GUI leaves them running. If the daemon connection breaks (`daemon_lost`), the tab sets stay (a restart reopens them), the window stays open with a hint that does not expire (stage S4). A connect refusal starting with `protocol version` means an update installed beside a running older daemon: it is named, not ended (PU).
- An exit never removes a tab (DESIGN.md §3.10): it stays, marked, until the user closes it. With one tab the window ends with its program. Closed tabs are kept for "Reopen a closed tab", except while shutting down or after the daemon was lost.
- The bell gives no sound or pop-up (DESIGN.md §2.2): only a taskbar/urgency hint, and only when unfocused. `Win::notify` runs `notify-send` when installed on Linux (no content from the session) and reaps the child on a thread; on Windows it shows a tray balloon (`balloon.rs`).
- OSC 52 from the application (for example Claude Code copying a mouse selection) writes the clipboard.
- Mouse: a tab's grip (`app_tabs.rs`, design/24 §24.6) takes a left press first, after the integrated title bar's window edges; then the title bar, the settings button and panel, then the sidebar; Ctrl+click on a hyperlink (DESIGN.md §2.2) is not sent to the program, and its release is not sent either. Allowed schemes only (`link_click`).
- Keys: while an IME composition is shown, text keys belong to the IME (`Ime::Commit`); Ctrl/Super shortcuts still go out. A key press the IME took for itself (Windows: `NamedKey::Process`) is not sent, composing or not (Ctrl/Super shortcuts excepted, as above). Text without a key name (Windows `VK_PACKET`: SendInput Unicode, on-screen keyboards, AutoHotkey) goes into the palette like an IME commit and never past it into the program (Hangul typed into "Rename tab" once reached the shell, V6). Keys produced by the palette (`Origin::Program`) are made up by haetty, not typed into the program (DESIGN.md §3.7); orchestrator sends are always `Program` (`orch::send` has no origin to choose). Palette names have control characters removed.
- `preedit_cursor`: workaround for winit#4746 (not fixed in winit 0.30.13): on Windows the Microsoft Korean IME never reports `GCS_CURSORPOS` and winit then claims the caret is at 0. Like egui-winit (emilk/egui#8083), an empty range at 0 is "unknown" and no caret is drawn; the composition stays visible and underlined. `paint_row` draws a composition only at the frame's cursor, so `cursor_off_the_line` in `recompose`, which takes the cursor out of the frame while it stands on a row of the sudo confirmation line, keeps the composition off that row too. The composition itself goes on, and both are drawn again when the line is gone.
- Settings button (DESIGN.md §2.4): a single-colour gear, else the fallback; in the text colour instead of dim when a newer version is out. A key hides the button over a program's cell.
- Ignored config lines (`Win::ignored`): read when the window is made (`config::reread`); named in the hint once at the start of each new window (`config::start_hint`: before a first hint such as a migration's, in place of "reattached …"), by `reload_config` on focus when `newly_ignored`, in front of the answer of both "Reload config" actions (`config::reload_note`), and in the settings panel's note when it opens or a setting is written. Lines of `panel-view.*`, theme files and a font that is not installed are only logged, as before.
- `reload_config` applies `config::When::Live` settings (colours, `minimum-contrast`, fonts, padding, the settings button) to the window and every tab; other settings take effect at the next start.
- A slow frame (over 16 ms) is logged at most every 10 s. `padding_style`: `HAETTY_DEBUG_PADDING=1` paints the padding red. `HAETTY_LOG=info` logs sizes of the GUI's heap structures (`log_memory`).
- The window sets the Wayland `app_id` and X11 `WM_CLASS` to the desktop file's name; on Windows the small and big icons come from the executable's icon resource.
- Diff overlay: opens for a file of the sidebar, an edit (`diff-after-edit`; never over the palette or the settings panel, never while the tab awaits permission) or an editor proposal (DESIGN.md §13.9; a new one opens the overlay unless the palette, settings panel or agent view is open, then at the next update after it closed). File lists use shape-based path helpers (`windows_shaped`, `absolute_anywhere`, `parent_anywhere`) because a remote tab's files are named by the machine that holds them.
- Docked diff (stage DF2): with `diff-dock = auto` the diff key docks the view when `dock_width(window, sidebar, diff-split-cols)` fits: at least `DOCK_MIN_PROGRAM` (80) program columns and `diff-split-cols` panel columns; the panel takes half of what the sidebar leaves, kept between those. `dock_cols` is its width while a docked diff is open (0 otherwise, also when the window got too narrow: then the view draws as the overlay); `side_cols` = sidebar + dock is what the one-pane grid (`grid_for_tab`), the pointer's program area and link hover subtract; while split `dock_cols` is 0 and the diff key opens the overlay over the focused pane. `drop_diff` closes any diff and relayouts only if a dock was open (the diff key, a tab switch, the settings panel). Unfocused, keys, IME text and clicks go to the program; the wheel over the panel scrolls it. `focus_diff` (Ctrl+Shift+G) gives it the keyboard; `diff_keys` reads `dock_keys(focus, asking, attention)` before every key (protected area: only a read) and drops the focus when Claude Code asks; `attention_changed` drops it the moment a question arrives on the active tab; Esc in a focused dock gives the keyboard back without closing. Editor proposals wait while a dock is open. Live (stage DF3): `dock_tick` refreshes a docked panel when the tab's `patch_gen` or file count changed and every 3 s (`DOCK_EVERY`); last edit and this turn are read again only on a change, the git views are asked without waiting (`ask_tab`, answered in `dock_answer`) and replace the view only when its content changed, keeping the shown file and the scroll. Nothing is asked while no panel is docked.
- `UiState`: the sidebar's window state in the `ui` file of the state directory, `key = value` (stage PH). The status panel's old keys `status-panel` and `status-panel-width` are not read; the sidebar shows by default.
- Observe-only readers (DESIGN.md §6.1): the daemon keeps the `observable` flag; the window keeps a copy for the tab bar. `observe-new-tabs` makes new tabs observable.
- Transfers (stage DV2): `UserEvent::Transfer(transferrun::Event)` goes to `transfer_event`; the transfer form comes first in the key, draw and mouse (`Overlay::Transfers`) chains; while the form is open every IME commit (`transfer_text`) and paste (`transfer_paste`) goes to it, never to the terminal under it: to the focused field while one is typed in, else a single letter is a key (`y`/`n` of a question, `x`/`t` in the list); `DroppedFile`, `HoveredFile` and `HoveredFileCancelled` (after `CursorLeft`) go to `app_transfer.rs`; `close_window` and the quit after the last tab (`about_to_wait`) end the running transfers; every `open_*` of a screen over the terminal closes the form.
- Desktop tabs (stage RD1): `Tab.desktop` is `Some` for a tab that shows another machine's desktop (`app_desktop.rs`); its session is the placeholder of `RemoteSession::unreachable`, whose writer is a sink, and `Tab::input_handle()` is `None` for it. `view_blocks` is true for it, so a key, a paste and an IME commit only turn on the view-only hint (`DeskView::key_pressed`); the window's own chords still run first. `mouse_event`, the wheel and the selection autoscroll go through `input_handle`, `relayout` sends it no resize, and `run` refuses detach, move to a new window, end session, messages, observe and the diff view with a hint. Closing it asks nothing (`close_tab` drops the handle, which sends `DesktopClose`), it is never saved in a tab set (`saved_tabs`), its name is `HOST desktop` and it has no host mark. `draw` builds `Scene.images` from the visible desktop tabs (`desk_places`) by nesting `Desktop::with_canvas` (`app_desktop::nest`), so the picture is read in place under the handle's lock, and after the present calls `desk_after_draw`. `UserEvent::Desktop` is the wake-up the client's reader thread sends for a state change or a new frame.
- Programs (stage programs): with `programs = on` (`Win.programs`) `Tab.program_mark` is the daemon's `ProgramMark` of a tab, read from the attached session in `refresh` (`DaemonMsg::Program`) and seeded from the session list when a window reattaches. `Tab::mark()` returns the mark's attention (Asking is `?`, Waiting, Done and Error are `●`, Working none) for a tab with no Claude state and no exit; `program_label()` is the short name (`agy`, `oc`, `cx`) the tab bar draws, `program_header(now)` the sidebar's header line (`codex · asks · 2m 10s`). New local tabs get `CreateSpec.program_status` when `programs` or `program-status` is on; the window keeps a tab's raw OSC 7501 record (`Tab.program_status`, the generic mark of an SSH tab and the sidebar's status-only line) only when `program-status` itself is on, so `programs = on` alone shows no generic marks. `asking()` and the input hold never read the program mark (`an_osc_7501_record_is_a_mark_only` greps for it); notifications (`attention_changed`) stay Claude Code's; the one program notice is agy's turn end: `program_notice(before, after)` gives "agy is waiting for you" when an agy mark goes from Working to Done, Waiting or Error (the person, waiting item 106 (3)); `program_noticed` then asks for the window's attention and, with `notifications` on, sends it, only while the window is not focused. Codex and OpenCode give none.
- Program colour (stage programs): `Tab::program_id()` is Claude for a tab with Claude state, a `claude` program (`settings::is_claude`) or the existing foreground check (`Tab.fg_claude` of kind `Outside` or `Integrated`; `Bare` keeps the shell's look; `visible_kind` drops the kind of an ended tab, of a tab whose claude reports, and of a tab made without integration on purpose, `TabSpec.plain`: the Connections, Git and Hosts screens' command tabs, whose PATH never had the proxy; the person's item 108), else the program mark's kind, else `programcolour::of_program(spec.program)`; no new timer and no new `/proc` read, and on Windows only the tab's program and the mark. `App.program_colour` (setting `program-colour`, applied live) gates it: `off` fills `TabView.program_colour` with `None`; otherwise `tab_colour(tab, bg)` is `programcolour::colour(id, bg)` with the active screen's background, and `ui::Greys.colour_mark` (`with_colour_mark`) carries the variant to `tab_bar`. `Tab::name_from` takes the program's short name (`agy`, `opencode`, `codex`, `grok`; never for Claude) for a known non-Claude program when the title is empty, a shell's path, an `.exe` path or the program's own path (`ui::path_title`), after the custom name, Claude's session name, the git name and the saved `spec.name` of a blank title.
- Program sidebar (stage programs): `Tab.activity` is the attached session's `ProgramActivity` (`RemoteHandle::program_activity()`, read in `refresh` beside the mark, only with `programs = on`; a change redraws only). `Tab::program_fields()` turns it into the sidebar's `ProgramFields` (empty for a tab with no mark or an exit), `sidebar_branch()` is the branch the sidebar and the fold both use, `has_git_field()` is true for a non-Claude tab with a branch or changed files from the existing Git reader (`refresh` in `app_sidebar.rs` already reads them for every tab that is not a Claude Code tab, program tabs included, so nothing new runs; a remote tab uses the same reader), `is_other_program()` is a local tab whose `program_id()` is not Claude, `folds_when_empty()` is that with no field and no Git data. `Win.fold` (`sidebar::Fold`) is settled by `settle_fold()` at the start of `recompose` and `relayout` with the active tab's `uid`; `panel_cols()` is 0 while it is folded (Ctrl+Shift+S still opens the overlay: `sidebar::status_panel_docks(folded, wide)` is false while folded, so `StatusPanel` toggles `sidebar_overlay` and leaves the saved `sidebar_shown` alone) and a change goes through `relayout()` so the terminal takes the width. The config panel's change of `sidebar-fold-empty` calls `fold.forget()` so the person's own action is decided afresh.
- Tools line: `Tab::shows_tools()` is true for a plain shell and a Claude Code tab (`program_id()` None or Claude) and false for a tab known as agy, OpenCode, Codex or Grok, by its mark or by its program name; it gates the sidebar's `Model.tools` and `tools_tick`, so the Claude configuration folders are not even read for those tabs. On Windows an agy running in a PowerShell tab is known only once its mark has arrived; before that the tab is a plain shell. Evidence that the line is Claude-side data, on the tag `haetty-v0.12.2` (`git show haetty-v0.12.2:haetty/PATH`): `crates/haetty-cc/src/toolset.rs:18` and `:34` (`CLAUDE_CONFIG_DIR`, else `~/.claude` and `~/.claude.json`), `:123` and `:137-153` (`scan` reads `.claude.json`, `skills`, `commands`, `agents` and `settings.json` of that folder and the project's `.claude/`); `crates/haetty-gui/src/app_conn.rs:19-29` (`tools_tick` asks `GetToolset` for the active tab whatever runs in it); `crates/haetty-gui/src/app_sidebar.rs:103` (`tools: tab.tools.as_deref()`, no program test); `crates/haetty-gui/src/sidebar.rs:282-285` and `:365-366` (drawn for any tab with a non-empty `Toolset`; `tools_count` is `N MCP · M skills`, the line seen on the agy tab).

### `crates/haetty-gui/src/app_conn.rs`

The Connections screen and the sidebar's Tools section (stage P5). Claude Code's files are read by the daemon of the tab's machine (`Query::GetToolset`, stage R3); a row's command runs in a new tab of the project's folder.

- The active tab's tool list is reread every `TOOLS_EVERY` (15 s) while the sidebar shows it, one read at a time.
- While the screen is shown nothing reaches the program.
- An answer goes to the tab that `Win::tab_at` finds by host and session, and to the open screen only when the screen was opened for that tab (`ConnView::answered`) and its folder is the one asked about.
- `run_connection`: Claude Code's command runs with its own integration off (`claude mcp ...` takes no `--settings`), so its tab is `TabSpec.plain`; "Add a server" opens an ordinary shell tab and types the text without running it. That tab must not be `plain`: `plain` also takes the shell integration away (`TabSpec::integrates`, the daemon's `proxy_env`), and a zsh without `ZDOTDIR` and without a `.zshrc` starts its first-run screen, which takes the typed command. The text is typed when the shell is at its prompt: for zsh, bash and fish on Linux (`tells_its_prompt`) the tab keeps it (`Tab.pending_paste`) until the screen state has bracketed paste on (`paste_when_at_prompt`, after each new screen state and in `tick`). Without it after 5 s, bash and fish are typed into all the same (`bind` or `.inputrc` can switch bracketed paste off, and neither has a first-run screen); for zsh nothing is typed and the status row shows the command for 15 s. A shell that ended meanwhile drops it. Other programs, and every program on Windows, are typed into at once.
- `tools_tick` does nothing for a tab that is not `Tab::shows_tools()` (agy, OpenCode, Codex, Grok): the Tools section is Claude-side data and the Claude folders are not read for those tabs.

### `crates/haetty-gui/src/app_fg.rs`

The Windows half of the sidebar's "claude is running without haetty's integration" line and the session browser's `integration off` state (stage WIO). Nothing here runs on the UI thread but the bookkeeping.

- `fg_scan` collects the window's local shell tabs (no Claude Code state, no exit, no remote machine, a program that is not claude), starts one thread `haetty-fg` with their process ids (`attach_local`) and sends `SidebarEvent::Unintegrated(session id, flag)` for each. One scan at a time (`fg_scan_busy`; a scan unanswered for 30 s is given up); a thread that cannot start leaves the flags as they were.
- `fg_scan_tick` runs from `sidebar_tick` on Windows every `FG_EVERY` (2 s) while the sidebar shows; `open_sessions` starts one scan too, so the browser does not wait for the sidebar. `next_look` gives the window's loop the next time to wake: always later than now, none when no shell tab is left and no scan runs (a time in the past would make the loop spin). `fg_scanned` stores the flags in `Tab.unintegrated` and rebuilds the browser's rows when one changed.
- `tab_unintegrated` is what the browser asks for each tab: on Windows the stored flag (the last scan), elsewhere the live check of `fgproc` as before.

### `crates/haetty-gui/src/app_devices.rs`

The window's side of the sidebar's Devices section (stage DV1, design/30 §30.2, §30.6): it gathers the facts the window already has, keeps the cached host read, acts on a device row and pins. The rules and the table are in `crate::devices`, the drawing in `sidebar_devices.rs`.

- Facts come only from memory: `Win.links` (up, `by_ts`, `asks()`, lost or stopped after `was_up`), the tabs (`remote.host` or the ssh program's host, live, `dropped()`, `attention()`), `host_sessions` (`Attention::Ask`), and the cached host list `Devices::hosts`. No ssh connection, tailnet dial or ping is made for the section.
- The cache: a thread `haetty-devices` reads the ssh config's host names and `tailscale status --json` and merges them (`hosts::merge`); the section runs no ssh at all, not even `ssh -G` (rule R4: no ssh to list hosts until the person asks; `resolve_with` has no resolver): a config host matches its device by its name as written until the Hosts screen has read it. It runs from `devices_tick` (the head of `sidebar_tick`, so after every batch of events): once the sidebar shows a non-empty section, again after the window gained focus, and at most every 60 s while the sidebar shows and the section is unfolded (the only deadline it returns; none while a read runs). The Hosts screen's read replaces the list and the `ssh -G` answers too (`devices_hosts_read(list, config)` from `hosts_read`, whose event carries `hosts::read_with_config`'s answers), so later reads reuse the Hosts read's answers. The answer is `SidebarEvent::Devices(epoch, resolved, hosts)`; each Hosts read moves `Devices::epoch` on, and a devices read started before it is dropped (`Devices::got`), so it cannot replace the newer list.
- Names: `Aliases` maps a tab's, a link's or a favourite's host name to the cached host it is (the ssh config name, `hosts::short` and lower case; a Tailscale device's DNS name and its first label), so a config host that is a Tailscale device is one device; a Tailscale-only host shows its first DNS label.
- `device_rows`: `devices::select` over the favourites and recent entries of the store (`stored`: each stored name through `Aliases`, a name no cached host knows kept as stored, `user@` included, so its row connects with that user), the `sidebar-devices-colors` table (`LOOK` or `LOOK_GREY`) and `sidebar-devices-recent`; a transfer's word (`transfer_word`, DV2) replaces the right-hand text.
- Recent: each tick compares the devices that are connected now (a link up or a live tab) with the last tick's; a new one is written as `recent NAME UNIX_SECONDS` with the name it was connected by (`devicestore::update_at`), entries older than 14 days are dropped when the window starts.
- `device_go(key, claude)`: a click or Enter goes to the device's tab (the active one when it is the device's, else the one left most recently: `Devices::left`, called by `Win::select`, else the newest), through `Win::select`, so the panes rule applies; without a tab, or with Shift+click and `c` (`claude`), `connect_named` connects as the Hosts screen's Enter or `c` does. `device_key`: `p` pins or unpins the row's name (`device_pin_note`, the hint says which), `c`, `s` and `g` (`transfer_open`, DV2).
- `pin_toggle(store, aliases, raw)`: the name to store is `Aliases::canon(raw).name` (the cached host's name, else the name as given); every stored favourite whose canonical key is the device's is unpinned (a hand-written `planck` and a later `planck.tail1.ts.net` are one device), and only when none was is the name pinned.
- `devices_pin_active` (palette `Devices: pin or unpin this tab's device`, action `devices_pin`): pins or unpins the active tab's host; a tab on no other device gets a hint naming `p` and `*` (the simpler of the two choices in the brief; no list).

### `crates/haetty-gui/src/app_drag.rs`

Dragging a separator or a tab label (stage MV2, design/20 §20.4.4; record `docs/history/2026-12-24-mv2.md`). The state
is `PaneState.drag: Option<Drag>` (`app_panes.rs`).
- `Drag::Sep { edge, cells, at }`: `drag_press_sep` (from `pane_press`, left button) starts it on a separator cell
  (`Shown::edge_at`; a joint, `┼ ├ ┤ ┬ ┴`, belongs to its column edge) and keeps the layout's cells and the
  pointer's last column (row) `at`. The press reaches no program, focuses nothing and starts no selection.
  `drag_motion` (from `CursorMoved`) stores `at` and redraws only when the would-be layout changes; nothing is resized
  or saved meanwhile. The would-be layout is never stored: `sep_now` (`sep_result`) applies `Panes::with_edge` at
  `at` to the live `Panes` each time (outline and release), so a key act during the drag (a new or closed tab, a
  focus move) is kept, and a changed set of cells (a preset, a split, a closed pane) cancels the drag silently.
  `drag_release` logs `panes: drag separator x1: FROM -> TO` (the separator's column or row), relayouts (one resize
  per session whose grid changed) and saves; a release where it started changes nothing.
- `Drag::Tab { uid, at, started, target }`: `arm_tab_drag(uid)` is called by `pane_press` (a pane's tab row) and
  `title_press` (`Hit::Tab`, the one-pane tab row or the integrated title's labels) after the press did its usual
  work. It starts when the pointer reaches another cell with the button held; a release before that is an ordinary
  click (`drag_release` returns false). `drop_zone` (`zone_at`) finds the shown pane under the pointer
  (`panes::zone_in`, then `Panes::drop_target`) and its outline rect (`panes::zone_rect`) from the live `Panes` each
  time it is asked (motion, outline, release), so a layout change by a key during the drag never drops the tab into a
  pane by a stale index. The pointer cell is `drag_cell` (`cell_in`): unclamped, so nothing outside the window, and
  nothing over the sidebar (docked or shown over the panes, `panel_cols().max(overlay_cols())`) or the docked diff.
  `target` is kept only to redraw when the zone changes. On release `Panes::drop_tab` moves the tab (`panes: drop tab
  into pane P`) or splits the pane there (`panes: drop tab on pane P SIDE half -> N panes`, P from 1); then
  `focus_moved`, `relayout`, `save_last`. No zone (or a tab closed meanwhile): a release cancels.
- `drag_outline` gives `ui::Outline::Lines` (the edge's segments at the would-be position) or `ui::Outline::Box`,
  both computed from the live `Panes`, for the compose. `drag_escape` (Escape while a drag shows) and `drag_cancel` (Escape, the window losing the focus) log
  `panes: drag cancelled`, redraw, and eat the button's release.
- Pointer: with no button held, `sep_cursor` (asked by `update_cursor`, after a tab grip) gives `CursorIcon::ColResize` / `RowResize` over a
  separator cell and the default elsewhere; the integrated title's window edges keep their own shapes.

### `crates/haetty-gui/src/app_hosts.rs`

The Hosts screen and SSH tabs (stage P6). The list is read off the UI thread (`hosts::read_all`). A connection is the system's `ssh` in a new tab. A tab whose `ssh` ended with its connection error (255) stays with "connection lost - Enter to reconnect", and Enter starts the same connection again in its place (`reconnect`). `LocalSsh::dropped` is the only way to such a start: it gives nothing for a remote tab, whatever its exit code, so `reconnect` cannot start a remote tab's program on this computer.

- Stage T1: Tailscale's state is shown; a change (`tailscale up`, `down`, `set --exit-node=...`) runs only by Enter, in a new tab where a `sudo` password is the person's to type. `status` is read again when that tab's command ends (`tailscale_change_ended`).
- `ts_tried` (stage TS, decision 33b): after the tailnet way of Enter ends, the result is a tab of that daemon over the tailnet when it welcomed us; else the ssh bridge when the host has one; else the plain ssh tab of before when nothing answered; else the daemon's refusal on a tab's line.
- `connect_named(name, claude)` (stage DV1): the Hosts screen's connection by a host's name without the screen open, for the sidebar's Devices rows: the row of the cached list (`Devices::hosts`) or a plain ssh-config host; a refusal or a failed tailnet try goes to the hint place when the Hosts screen is closed (`ts_tried` too). `*` on a host row pins or unpins it as a device (`hostview::Key::Pin`), the reserved line says which.
- `s` and `g` on a host row (stage DV2) open the transfer form for that host (`transfer_open`), the Hosts screen closing.
- `Key::Desktop { host }` (the Hosts screen's desktop row, stage RD1): `open_desktop` of `app_desktop.rs` for the host row of that name; a failure goes to the screen's note line (`not opened: ...`), success closes the screen.

### `crates/haetty-gui/src/app_inline.rs`

Inline diff (stage PD, `inline-diff = split`): redraws the active tab's matched edit blocks side by side, cached by the screen's content, and paints them into the composed frame (not while an overlay covers the screen).

- A press on the `⇄` mark turns a block back to Claude Code's own shape (`off` holds the blocks turned back); a press on the file's name opens the diff overlay on that file.
- `bash_look`, `bash_read`, `bash_got`: when a block on the active local tab matches no known edit, a thread reads the transcript (`bashdiff::Reader`) after `SETTLE` (400 ms, Claude Code writes the record after the hook), up to `TRIES` (4) times until something new comes; a changed screen starts the count again. One read per tab at a time. The patches join the hooks' in `TabPatches::list`.
- `inline_copy`: a selection crossing a redrawn block copies, on the block's rows, the side the drag is on, as whole lines (no line numbers, no dim line, an empty side row gives nothing); other rows as usual.

### `crates/haetty-gui/src/app_keychain.rs`

The window's side of the password store (design/22, stage KC1). It turns the panel's `KcCmd` into a `keychain::Job`
and runs it on a `keychain::Worker` with the window's own top-level `HWND` (never a console window) and a wait of 2
minutes (D7). The result comes back as `UserEvent::Keychain`.

- `kc_refresh` reads the store file's labels (no key needed) and gives the panel a `KcView`. It runs when the panel
  opens and after every request.
- One request at a time. Enter on the store's row while it waits cancels it.
- `KcCmd::Delete` removes the file without the key, which is the path for a lost YubiKey. The panel asks for a second
  Enter first.
- The log names only the request's kind (`make`, `add`, `bind`, `remove`) and how it ended (`made`, `saved`, `bound`,
  `removed` or `not done`). It never logs a label, value, length or error text with a user name.
- Binding (KC2's second part, design/22 §22.6). `KcCmd::Scan(label)` starts `keychain::scan::scan` for the label's
  host and port on a thread of its own and posts `KcDone::Scan` with a turn number; only the newest turn is taken
  (`kc_scanned`), and the key it found is kept in `KcState::scanned` together with the line the panel shows.
  `KcCmd::Bind { label, line, fresh }` stores only when the label and the shown line are the held ones: `Job::Add`
  with the key for a new item, `Job::Bind` for a stored one. So the key that is sealed is the one whose fingerprint
  was on the screen, not one asked for again. `kc_refresh` also tells the panel which sudo and ssh items are not
  bound (`Store::items`).
- While the panel's password field is open (`SettingsPanel::typing_secret`), `recompose` turns the window's IME off
  and drops a composition, so no composed text is drawn and the keys arrive as plain text; it turns the IME back on
  when the field closes.

### `crates/haetty-gui/src/app_last.rs`

The last answers by machine and folder (stage R4, the person's condition of 2026-12-07). A tab with no answer of its own yet shows the last one given for its folder; its own answer replaces it (decision 5's way, for the sidebar sections R3 moved to the daemons: Tools, the git line, Lessons).

- Each host's last conversation list is kept with its time (Unix ms) beside the local one in `conversations-on-HOST.idx` (`convos_file`).
- `host_convos`: the hosts whose conversations the browser shows are those answered before (here or in a saved list) among the hosts with `ssh-host.NAME.daemon = yes`.

### `crates/haetty-gui/src/app_lessons.rs`

The window's side of the lessons (stage PL, DESIGN.md §13): the active tab's lessons file as the daemon of its machine reads it when it changes (`Query::GetLessons`, stage R3), the correction mark, the note line, the Lessons overlay and its keys, and a worker's report turning its group encoded. The files are `haetty_cc::lessons`; the drawing is `crate::lessonview`.

- Another machine's lessons are shown, never changed from here (`lessons_elsewhere` refuses with a hint).
- The lessons state is asked again each second and answered in full when a file changed. The log gets a line when the mark or the waiting groups change: ids and counts only.
- A read-only text view (`open_text_file`) shows at most `MAX_VIEW` (1 MiB).
- Note line (L1): Ctrl+Shift+N, the palette's "Note a correction", or the mark in the sidebar. `sync_lessons` (L3): a verified worker report turns its group encoded; the others' reasons are shown.
- Enter on a lesson opens its evidence in the diff overlay: an edit snapshot the daemon still keeps, or a commit.

### `crates/haetty-gui/src/app_git.rs`

The Git screen (stage G1, design/19, DESIGN §2): opened by the palette's "Git" (action `git`, no default key). `git_folders` collects the folders to list (open tabs' own folders, tasks' repositories and worktrees, `mcp-task-repos`, `git-repos`); `gitrepos::repos` turns them into repositories. Each read runs on a thread of its own and comes back as `UserEvent::Git` with the screen's generation, so an answer for a screen that was closed or read again is dropped: the states of all repositories (`gitrepos::read_each`, at most four at a time), the log of the selected one when it has none yet, a commit's or the working tree's diff (`haetty_cc::gitview::commit`, `tree`). `t` opens a tab with the repository as its own folder (`open_tab`); `f` opens a tab whose program is `git` with `gitscreen::FETCH_ARGS` (`fetch --all --prune`), the repository as its folder, `plain` and named after the command (stage GF), and closes the screen. Log lines (`git screen: …`) carry counts only, never a name, branch or folder. Nothing is read while the screen is closed. Stage G2 adds writes, each on a thread through `git_run` with the screen's generation: `Key::Changes` reads the changes list; `Stage`, `Unstage`, `StageAll` and `UnstageAll` run the `gitrepos` writes (10 s); `FileDiff` collects one file's two sides (`gitpatch::collected`); `Hunk` applies one hunk (`gitpatch::apply_hunk`) and sends the refusal or the file's new sides; `HeadMessage` reads the message to amend; `Save` and `Amend` commit (120 s, hooks run). After each write the thread reads the changes, the status and the log again (`git_reload`). `Event::Saved` is not dropped when the generation changed, so the typing line never stays on `committing…`. `git_key` gets the key's text (`input::palette_text`) and `git_text` takes the IME's committed text while the commit line is open. Further log lines carry counts only: `changes, N staged, M not staged`, `staged 1 file`, `unstaged 1 file`, `staged all`, `unstaged all`, `hunk staged`, `hunk unstaged`, `hunk refused`, `committed`, `amended`, `commit failed`. The fetch runs in its tab.

Hubs (stage G4). `Key::Hubs` runs `githubs::remotes`, `githubs::detect` (with the settings `git-github-hosts` and `git-gitlab-hosts` from `self.cfg`) and the first hub's pull request list on one thread (`git_run("hub", …)`) and sends `Event::Hub`; `Key::HubRead` lists the chosen hub and kind on a thread (`hub-read`) and sends the same event with the hubs already known. `Key::HubOpen` calls `links::open` (`HAETTY_LINK_OPENER` in tests) and hands the result to `hub_note`. `Key::HubCheckout` runs `githubs::checkout` on a thread (`hub-checkout`), sends `Event::HubDone`, then `git_reload`, so the status, log and branches are read again. `Key::HubNew` calls `git_tool_tab(top, program, args, what)`, the sibling of the git tabs for another program: a tab in the repository running `gh pr create` or `glab mr create` (`custom`, `plain`, named after the command), and the screen closes. `Key::HubLog` logs its fixed line. A `Key::Stay` that left an `Ask::Checkout` open logs `hub, checkout asked`. An event of an older generation is dropped; a `HubDone` of one still clears `working`. Nothing of the hubs is read while the screen is closed.

Remote repositories (stage G5, design/19 §19.6). `open_git` and `r` (`git_read_all`) start, for each host whose link is `Up`, one thread that holds `link.shared()`'s client (`git_read_remote`): `gitremote::read_host` asks the host's repository list and then each repository's state, one question at a time. Every event of such a thread travels as `Event::Linked(link_gen, host, event)`; `git_event` drops it when the link's generation is no longer the current one (`gitremote::link_current`) and then applies the screen's own generation check, so a screen closed, read again or a link that dropped and came back can never show an old answer. `git_remote_repos` replaces that host's rows with the list it got (a repository the host no longer lists loses its row and its reads), `git_remote_done` ends the host's `reading` mark and, when the selected repository is the host's, asks its log if it has none, else its changes when that column is open. Selecting a remote repository asks only then for its log, and the changes, branches, worktrees and diffs on their keys (`git_remote_key`, one thread each); there is no timer. `git_sync_hosts` rebuilds the host rows from the window's links (a link `Up` or that was up in this run; the screen never connects) and is called by `app_remote.rs` whenever a link changes; `git_link_up` reads that host once more. `f`, `p` and `t` (`git_remote_tab`) call `open_remote_in` and close the screen; a refusal goes on the reserved line. A host that is down is not asked: the key that needs it shows the header's line (`git_remote_run`). Log lines carry counts and fixed words only: `git screen: remote, N host(s), M repositories`, `remote read, N refused`, `remote link down, N host(s)`, `remote fetch in a new tab` (`pull`, `tab`).

### `crates/haetty-gui/src/app_desktop.rs`

Input (stage RD2, design/29): each `DeskTab` keeps a `DeskInput` (made when the first input event needs it, dropped with a new handle). `Win::desk_raw_key` (called from `keyboard` after the keymap and the palette have had the key, so a key they took never reaches it), `desk_commit` (IME commit), `desk_moved`, `desk_button` and `desk_wheel` feed it real window events only and send what it returns with `Desktop::send_input`. `desk_input_sync` (from `desk_poll`, `desk_tick` and the focus event) applies the daemon's answers and disarms at once when the window loses the focus, the tab or pane is no longer the focused one, an empty pane has the focus (`active` stays on the desktop tab then), the sidebar or the docked diff has the keyboard (`desk_keys_elsewhere`: Ctrl+Shift+E, Ctrl+Shift+G), something covers the desk (`desk_covered`: the settings, the palette, every screen of `over_terminal`, the transfer form and the workflow graph among them, a diff that is not docked, the sidebar as an overlay), the link is not open, `ssh-host.NAME.desktop-input` is turned off, or ten minutes passed; `Win::desk_place` gathers these for a tab, `Place::context` says from the same values whether the chord may turn input on, `Place::sync` picks the reason, and every disarm but that of a link that is not open first sends the release of each held key and button; `desk_tick` also wakes for the idle end and the next pointer slot. Arming, the first grant, and a disarm with a reason show as the existing hint line (`input on · Ctrl+Shift+I to stop`, `input off · idle`, the daemon's reason); no new element is drawn and no DESIGN section 2 sentence is registered. Known limit (read in review, not tried): a letter held down while Ctrl and Shift are added can become a window chord by its own repeat; its release is then swallowed, so it stays down on the machine until it is pressed again or input goes off.

The window's side of a remote desktop (stage RD1, design/28): a tab, or a pane, that shows another machine's screen, view only. It opens only when the person presses Enter on the Hosts screen's desktop row; nothing opens on an event.

- `open_desktop(host)`: the host needs `ssh-host.NAME.desktop = yes` (to show the row) and a way to its daemon: the tailnet address when the host is online there, else `ssh-host.NAME.daemon = yes` (the ssh bridge). A second Enter for a host that has a desktop tab selects that tab. Otherwise it pushes a placeholder remote tab with `Tab.desktop = DeskTab::new(host)` and uses the host's `Link` as `Connect` does: the tailnet first (`links[k].ts`), then the ssh bridge, on the link's own threads, so the UI never blocks.
- `start_desktops(host)`, from `realize` when the link is up: `Client::open_desktop(Source::Auto, wake)` for each of the host's tabs that has not asked yet. It does not block (the portal's consent can take 120 s); the tab shows `opening the desktop of HOST`, after 4 s `waiting for the screen-sharing consent on HOST` (`desk_tick`; the daemon gives no signal, so this is a guess from the time), and the picture from the first frame. A refusal or a closed desktop shows `the desktop of HOST closed: REASON` and drops the handle: the last picture is not kept.
- `desk_poll` (on `UserEvent::Desktop` and at the start of `recompose`): maps `DesktopState` to the `DeskView` state and takes the newest complete frame (`Desktop::take`) only for a tab that is shown, so a hidden tab holds the daemon back (it sends nothing without a credit) until it is shown again. Damage is merged until a frame is drawn; more than 512 rectangles, or a reset, means a full redraw.
- `desk_snaps`: the tab's `snap` is the status text, built from `DeskView::draw` for the tab's grid, so the cell layer under the picture is blank.
- `desk_places`: the picture's pixel rectangle is the pane's body (`body_in`) minus `DeskView::reserved_rows()` and the rows at the bottom of the window that belong to the window: one while a hint is shown, or as many as the sudo confirmation line has (`Win::sudo_rows`), whichever is more (`desk_room`). The picture is drawn after the cells, so a row it does not give up is hidden. Nothing is shown while an overlay covers the area (settings, palette, the Hosts, Fleet, Processes, Connections, Sessions, Lessons, agent and Git screens, a non-docked diff, the sidebar overlay): the list of images is empty then and the renderer repaints the cells.
- `nest(list, built, run)`: calls `run` with the images once every desk's canvas is locked (`with_canvas` is a closure API, so the locks nest). `desk_after_draw` runs after the present, outside the lock: for each drawn tab it clears the damage, records `now_ms() - stamp_ms` and calls `Desktop::drawn(seq)`, which sends the credit.
- Latency (RULES #11: numbers only, never content): every 10 s while a desktop is open, and when its tab closes, `desktop latency n=N p50_ms=.. p95_ms=.. max_ms=..` goes to `gui.log` (`latency_line`). The stamp is the capturing machine's clock, so two machines' clock difference is in the numbers.
- No input target: `Tab::input_handle()` is `None` for a desktop tab, and its session is a placeholder whose writer is a sink. `DeskTab` is not `Clone`; dropping the tab drops the `Desktop`, which sends `DesktopClose`.

- Tests also pin that a window never saves a desktop tab (`saved_tab_indices`) and that closing a window plans a desktop tab as remote (`close_plan`), so no session of this machine is ended or detached for it; the desktop itself ends when its `Desktop` handle is dropped.

### `crates/haetty-gui/src/app_fleet.rs`

The Fleet overlay (stage FL, design/16 §16.3): opened by the palette's "Fleet" or Ctrl+Shift+F. The model, the rows and the drawing are `crate::fleetview`; this file asks and acts.
- `fleet_tick` runs from the window's tick only while the overlay is open (`fleet_view` is `None` otherwise, so a closed screen asks nothing). Each pass `FleetView::plan` gives at most one question for each connected machine: this machine's tasks and sessions (answered at once), a host's `ListTasks`, its session list (the sidebar's read thread, `ask_host_sessions`), then one `ListProcesses` for each running row, one after the other as the answers come. A cycle starts again 2 s after the last one began; a question unanswered for 5 s is given up.
- The machines are built from what the window already holds: `fleet_local` and `tasks` for this machine, `host_sessions` and `host_tasks` for a connected host, `fleet_last` (and `fleet-on-HOST.json`) for one that is not, and the open tabs for an SSH host without the daemon. The screen opens no ssh connection; with `tailnet-discover = on` it opens tailnet connections to the person's own devices while it is open (`tsfind.rs`, `found_tick`), and `r` asks them again.
- `fleet_keep_host` runs when a host's tasks or sessions arrive, open or not, for hosts with `daemon = yes` only: when the rows are the same and the last write is under 30 s old it only compares. Otherwise it writes the observable rows to the state folder as `fleet-on-HOST.json` with `"connected":true` and `as_of` now (`fleet_beat` repeats this every 30 s while the link is up). `fleet_beat` and `fleet_exit` write the file once with `"connected":false` (same `as_of`) when the link is gone and when the window closes. The file holds no `why`.
- Held keys: a key that an overlay took and closed it is not forwarded as an auto-repeat press to the program (`swallowed`, `app.rs`); this covers every overlay.
- Enter (`fleet_go`): the open tab of the row; else this machine's detached session is attached; else a host's running session is attached through `open_saved_remote`; else the host's tab is opened (`open_remote`, an R2 tab, its login questions waiting on the tab's line). It answers and ends nothing.
- The log has `fleet: opened`, `fleet: R row(s), W waiting` when the counts change and `fleet: closed after N read(s)`; no title, question or path.

### `crates/haetty-gui/src/app_panes.rs`

The window's side of the panes: two since stage MV1, up to four since MV2 (the model is `panes.rs`; records
`docs/history/2026-12-24-mv1.md`, `docs/history/2026-12-24-mv2.md`).
- Every `Tab` has a `uid` (`new_uid`, per window); `Win.panes` holds the uids. `self.active` is the `tabs` index of
  the focused pane's active tab (`sync_active` after every change of the panes); while the focused pane is empty
  `focused_empty()` is true, `self.active` keeps the last tab (the sidebar shows it) and no key, IME text, paste,
  mouse report or wheel reaches any program, and actions on the current tab (`on_current_tab`: close, paste, diff,
  rename, detach, end session on host, move to a window, messages, observe, processes, note) do nothing.
- The git strip (stage LY1): `Frame.strip` is `Win::strip_cols()`; `area_with` starts the pane area at that x and takes it off the width, so one pane and every split pane is placed at its final x and every hit test that already subtracts a pane rect (`in_focused`, `pane_px`, `pane_wheel`, `term_area`, selection, the inline diff) works for one pane too; over the strip `pane_px` gives nothing (clamped to the pane while a button is held) and `pane_wheel` ignores the wheel. `overlay_span` starts at the strip.
- Geometry: `panes_area` is the window minus the docked sidebar (and the integrated title row while split); `geo`
  places the panes in it with `Panes::place` and `pane-min-cols` (`min_cols`, `Config::pane_min_cols` clamped to
  40–400, read live). A pane has a tab row from two tabs, or always while folded or maximized; with one pane the old
  rule (`top()`) holds. `grid_for_tab`, `grid_for_new`, `focused_body`, `in_focused` (pointer cell to the focused
  pane's program cell) and `pane_px` (pixel offset for mouse reports; while split bounded to the focused pane on both
  axes, clamped to its edge while a button is held) read it. A fresh press never reaches `pane_px` from outside the
  focused body: `pane_press` eats it (below). `split_docks` / `split_undocked`: the sidebar docks only
  while the window minus the sidebar gives the layout's `need_cols` (`panes::sidebar_docks`), so it undocks before
  the panes fold, and maximizing or folding never docks or undocks it.
- The docked diff beside a pane (MV2): while split, `pane_dock` is `dock_width(the focused pane's columns, 0,
  diff-split-cols)` when the diff is open with `diff_docked`, else 0; `Win::dock_cols` returns it while split, so
  `dock_open`, `dock_tick`, `diff_keys` and `focus_diff` work as with one pane. `geo` records it for the focused pane
  (`Geo.dock`, `geo_docked`; `grid_for_new`, its restore slot and `sized`, through
  `grid_beside_dock`, use the same, so a tab opened beside the dock starts
  at the narrowed width and gets no extra resize): `grid_with` gives that pane's tabs its columns minus the dock, `focused_body` (the program's part) and
  `pane_dock_rect` (the right `dock` columns of the pane's body; `dock_hit`, `pane_dock_hit`, `wheel_to_diff`) split
  the body. `pane_fits_dock` decides at the diff key. A layout change, a step, a drag or maximize recompute it; a pane
  too narrow then shows the diff as the overlay over the pane. A press that moves the focus away relayouts, so the
  pane that had the dock gets its width back with one resize.
- `relayout` resizes only tabs whose grid changed (`resize session … to C×R` in the debug log, one line each); tabs of
  a pane not shown (folded away or hidden by maximize) and exited tabs keep their size. Its callers are acts of the
  person, a window resize, the start, and a remote link coming up (only the tabs it reattaches).
- `pane_areas` builds `ui::PaneArea`s and the separators (`Shown::seps`) for `recompose`: the focused pane's bar
  `ui::tab_bar`, the others `tab_bar_dim`, each
  with that pane's widths from `pane_widths`, `N/M` (`fold_mark`) (the focused pane's number from 1, the number of panes) while folded
  or maximized, the pane's status row, and `dock` for the focused pane.
- `ui::draw_seps` takes the focused pane's rect (from `Compose.panes`, only with two or more): the separator cells on the
  border of that rect, joints included, get `Greys::normal`, the rest `Greys::dim` (`ui::around`); while a drag shows its
  outline (`Compose.outline`, `draw_outline`, the normal grey) no separator is lit, so the outline is the one bright line.
- `pane_action` runs every pane action (`Action::SplitRight` … `ClosePane`, `Layout(Preset)`, `MaximizePane`,
  `WidenPane`, `NarrowPane`, `EqualPanes`, `MoveTabToPane(n)`), then, when something changed, logs
  `panes: NAME -> N pane(s), focus F` (F from 1), calls `focus_moved` (clears the selection, closes the diff, moves
  the window focus report and the IDE link to the new tab; nothing when the focused tab is the same), `relayout` and
  `save_last`. Hints: a fifth split "at most four panes"; a split or preset that folds in this window
  (`fold_hint`, e.g. "4 columns need 323 columns (pane-min-cols 80): showing the focused pane"); Ctrl+Shift+M with
  one pane or while folded; a step or equal sizes while folded or maximized ("show all panes first (Ctrl+Shift+M)");
  a step at its limit ("the pane cannot grow" / "the pane cannot shrink"). When the result is one pane, `tabs` takes
  pane 0's order. `cycle_tab` and `goto_tab` (next/previous, Alt+digit) act in the focused pane.
- Mouse: `pane_press` (first `drag_press_sep` for a separator cell; then a press in another pane, or on a pane's tab
  row, only focuses or selects, the tab found by
  `tabwidth::tab_at` over the widths the row was drawn with, and a press on a tab label also arms a tab drag (`arm_tab_drag`); the press and its
  release (`release_eaten`) reach no program; any other press outside the focused pane's program body, such as a
  right or middle press on a separator or a press on the focused pane's own status row, is eaten too (`eat_press`,
  `reaches_program`): mouse reports go only to the focused pane, and only for presses in it), `pane_wheel` (the pane under the pointer, its active tab, no focus
  change; nothing while the focused pane is empty).
- Tab sets: `pane_column` fills `SavedTab.pane` with the full pane index 0–3 (`tabsets.rs` writes 0 or 1);
  `pane_active` marks each pane's own active tab (a split writes one active row per pane); `layout_for(tabs)` is
  `Panes::layout_line_with` over the rows' panes (with `panes=` for three or four panes), and `save_set` writes it.
  Restoring a set (`plan_start` at the window's start, `plan_set` for Open saved/previous tabs into a window that is
  not split) takes each row's pane from `panes::row_panes(layout, column)` (`row_panes_of`) and installs the saved
  layout with placeholder ids before any tab is created (`planned`); `slot_session`/`slot_row` tie the tab being
  created to its placeholder, so `grid_for_new` gives it its pane's final size (a tab of a folded-away pane the size
  it gets when shown), `place_tab` swaps the placeholder for the tab, and `finish_plan` drops unused placeholders (a
  pane left empty: one pane) and relayouts, which then resizes nothing (log `panes: restoring N panes, focus F`). A
  tab not in the set (the requested start tab, a detached session) joins the focused pane. Into a split window a set's
  tabs join the focused pane. `adopt_last` keeps a reconnected tab's uid.
- `request_close`, `ide_sync` and the diff's accept/reject keys do nothing while the focused pane is empty;
  `drop_stale_selection` (app_select.rs) clears a terminal selection whose tab left the focused pane. `overlay_span`
  is the diff overlay's columns (the focused pane while split, `ui::pane_body`), and overlay selections stay inside
  it; `wheel_to_diff` sends the wheel to the docked diff over its rect, else to the overlay only over the focused pane
  while split.
- `geo` and `body_in` are `pub(super)` for `app_desktop.rs`: the picture's rectangle is a pane's body in cells. `relayout` sends no resize to a desktop tab, and the wheel goes through `Tab::input_handle`.

### `crates/haetty-gui/src/app_procs.rs`

The Processes overlay (stage TM, design/16 §16.5): opened by the palette, its key or the sidebar's line. It asks the daemon of the active tab's machine for the session's processes once a second while it is open and never otherwise. `x` asks the same daemon to end the selected one, as the person's own key (`Origin::Human`). The model and the drawing are `crate::procview`.

### `crates/haetty-gui/src/app_query.rs`

The window's questions about a machine's files (stage R3, design/14 §14.6): task records, the conversation index, a tab's toolset, git, lessons and tokens come from the daemon of the machine the tab runs on (a local tab's from the local daemon). A remote tab shows its own machine's, and the window reads none of these files itself.

- `answers_to` also calls `app_sudo::asks_to` for the client (stage KC2), so the local daemon's and every link's sudo requests reach this window's line as `UserEvent::Sudo`.
- Timed questions go out without waiting; answers come back as `UserEvent::Answer`. A question the person's key asked (the diff view) waits for its answer, at most `ASK_WAIT` (8 s; git's own limit is 3 s, a remote's link adds round trips).
- Token totals are asked again every `TOKENS_EVERY` (2 s) while shown, for the active tab and the workers.
- `Answer::Git` (stage G5) is never reached here: the Git screen asks with `gitremote::ask`, which keeps the answer out of `on_answer`; one that arrives is logged as `git screen: unexpected answer dropped` and dropped (`answer_name` gives `Git`).

### `crates/haetty-gui/src/app_remote.rs`

Remote-daemon tabs (design/14 §14.8, stage R2): a tab whose session lives in another machine's haetty daemon, reached through that host's bridge (`bridges.rs`).

- The tab exists before its connection does (a restored tab set, a drop). It keeps the last screen it had, the hint place shows the link's line, and keys typed then are dropped with a note, never sent later (`remote_key`: an answer to ssh's question and Enter to retry at once are the exceptions).
- When the link comes up each of the host's tabs attaches its session again (a full frame), or starts it anew when the remote daemon no longer has it (`realize`, `bring`). No question of this waits on the window's thread: `realize` gathers what each waiting tab needs (`Wanted`), a thread asks (`open_there`), and each tab's answer comes as `UserEvent::TabOpened`. Meanwhile the tab shows `HOST: opening the tab` (`Tab::opening`, the number of its start) and keys typed there are not sent, with a hint. A lost link ends the start; an event for a closed tab or another number is undone on a thread (`Openings::undo`: a session made for it is closed, a found one runs on). `back` decides from the host's session list: running or held, attach; ended, attach and take the exit code from the list, since an attach to an ended session sends no `Exited` again; not listed, start, but not a tab that has ended or is `plain` (a remote Pull or Fetch). Without an answer to the list (`NO_LIST`) nothing is started: the waiting tabs are refused and Enter asks again.
- A start the remote daemon refuses (`CreateFailed`, a failed attach) is kept in `Remote::refused`, first line only, and the hint place shows it as `HOST: <why> · Enter to retry` (`Remote::line`; a link that is not up shows its own line instead). `realize` passes such a tab by, so another tab's start does not try it again; Enter does (`start_again`). A lost link forgets the reason, and the tab is tried again when the link is back. Other keys typed there are dropped.
- `event_key`: events carry the host with the session id, since two daemons may use the same id.
- `remote_spec`: a new remote tab runs the login shell again in `ssh-host.NAME.dir`, running the host's command (or `claude`). A Windows host (`ssh-host.NAME.shell` `cmd` or `powershell`) has no `/bin/sh`: its tab runs `cmd.exe` or `powershell.exe` started in that folder. `saved_spec`: a saved tab reruns its own program and arguments (a POSIX host's `cd DIR` is in them).
- `Remote::ts` shows a dim `ts` after the host on the tab bar when the link went through the tailnet. `open_remote_ts` (stage TS) keeps the device's address on the link, so a drop and a reopened tab set try that way again.
- `resume_remote` (stage R4, design/14 §14.7): `claude --resume ID` on that host's daemon, with `--fork-session` for `f`, in the conversation's folder.
- `offer_install`: Enter on a tab whose host runs another haetty version starts a local tab running `haetty remote install HOST`, which shows its plan and waits for the person's own Enter there; the next Enter here retries.
- `open_saved_remote` (decision 20): a saved tab becomes a tab now and gets its session when its host's link is up, without Enter. It returns `Reopened`: `Opened`, `AlreadyOpen` (this window shows that remote session) or `Failed` (the host has no `daemon = yes` now, or no place for the tab could be made).
- `open_remote_in(host, cwd, command)` (stage G5): a new tab on that host, in the folder `cwd`, running `command` or a login shell (`remote_tab_spec`: `/bin/sh -c` with `hosts::remote_command`). It is refused, with a line naming the host, when the host's link is not `Up` (it never starts a connection), when the host's shell is not POSIX, or when the folder is empty or holds a NUL. The tab is made at once and starts like every other (`realize`); a refusal by the daemon is shown in the tab. The Git screen's `f`, `p` and `t` use it. The link events (`Connected`, lost, retry, closed tab) call `git_sync_hosts`, and `Connected` calls `git_link_up`.
- A desktop tab (`app_desktop.rs`) is a remote tab whose `Remote.live` turns true when `start_desktops` has asked the daemon for the desktop. `realize` skips it (it has no session to attach), calls `start_desktops(host)` instead, and `link_lost` leaves its `live` alone, so a lost link does not reconnect for a tab that only shows a closed desktop; the client closes the desks itself (`DesktopState::Closed`, `lost the connection to the daemon`). `link_at` and `connect_link` are `pub(super)`.

### `crates/haetty-gui/src/app_remote_sshd.rs`

Windows test: remote tabs through a real sshd (design/14 §14.8-§14.9; the windowless part of `scripts/e2e/remote.sh`). The remote is a second haetty instance on this machine behind the test sshd of `scripts\e2e\windows\sshd.ps1` (Git for Windows' MSYS sshd on 127.0.0.1, a POSIX login shell). The link is the window's own `Link` with the command the window makes (`crate::remote::bridge_command` through Windows' `ssh.exe` on a console without a window). One loop plays the window's part around it: the link's outcome and lines, an attached session's end on a lost connection, the ping, the silence and the retries (`link_done`, `link_said`, the `Exited` branch, `links_tick`).

- `scripts\e2e\windows\remote.ps1` owns the fixture and runs this test with the fixture's facts in `HAETTY_TEST_REMOTE_*`. The test asks the script for actions on its standard output (`CMD what`) and the script answers on the test's standard input (`DONE what ...`): dropping the connections, the listener down and up again, a connection frozen, the host key changed and back, the login key refused and back.
- Each check the test passes is a `CHECK` line the script counts. Without the fixture's facts the test prints one `SKIP` line.
- `Fixture::guard` refuses to run unless every place the test writes or ssh reads lies in the test folder and `ssh` on `PATH` is the one the script named.
- `old_haetty` installs a remote haetty of another protocol in the remote home's `.local\bin`; it answers every `Hello` with the refusal such a bridge sends.

### `crates/haetty-gui/src/app_select.rs`

The window's side of text selection (stage PX, DESIGN.md §2.1 and §3.7): the mouse, the keys that clear it, copy and the primary selection, following the rows while output pushes them, and marking the selected cells in the composed frame (the theme's selection colours). The ranges and their text are `crate::selection`.

- Clicks within `MULTI_CLICK` (400 ms) on one cell count as double or triple. While a drag is above or below the terminal one row scrolls every `AUTOSCROLL` (50 ms).
- A copy stops at `COPY_LIMIT` (16 MiB) of text and says so.
- A selection over the terminal belongs to its tab (`Over::Term`: the tab's `uid` and its session, since two hosts can give the same session id) and is numbered by row (scrollback included); over a read-only overlay (the diff, an agent's record) it is of the cells as drawn.
- Rows beyond the screen are asked of the daemon `ROWS_AT_ONCE` (2000) at a time, on a thread of its own, so the window never waits (`copy_in_background`). `copy_client` chooses the daemon by the tab: a local tab's rows come over a connection made for the copy, a remote tab's over its host's link (`Link::shared`); with that link down nothing is copied and a hint says that the host is not connected; the text comes back as `UserEvent::Copied`. `rows_as_text` does not trust the answers: more rows than asked for, rows from before the place asked for and row numbers that cannot be added end the copy; every row counts as at least one byte of `COPY_LIMIT`, each piece becomes text at once, and the whole copy has `WHOLE_COPY` (30 s). Without any row in the selection's range nothing is copied (`Gone`); when only some are left, those are copied and the hint says that it is a part (`Part::StillThere`), which is not the hint of a copy cut at `COPY_LIMIT`. An answer that comes after its copy gave up is not taken by the next one (`Client::rows_within` puts a `Sync` before each question). A copy that fails sends `NotCopied` with a fixed text (nothing the host sent is shown); the clipboard stays as it was.
- `select_follow`: the selection follows its rows, shrinks by rows the scrollback dropped, and goes when the program rewrote a selected row, the size changed or the screen switched. The first and last cells are worked out when the selection changes (`rebound`), never while drawing.
- `select_target(mode, has_primary) -> Option<Target>` (pure) is what a finished selection is copied to: `false` nothing; `true` the primary selection and `clipboard` both (as in Ghostty) where there is a primary selection (`HAS_PRIMARY`, not Windows); where there is none (Windows) both go to the clipboard, so `true` copies as Linux's `true` does, to the one place there is. The log line is `copied N bytes to Clipboard`.
- A middle press pastes the primary selection; its release is not sent to the program either.
- `app_select::esc_with_selection(mode) -> (clear, send)` decides what a plain Esc does while a selection exists (P9): always clear it; `send` is true only for `selection-esc = clear-and-send`. When `send` is false `keyboard` swallows the press and its release as before; when true the Esc goes on through the normal key path to the program. The check sits in `keyboard`, only with no palette and no settings panel open.

### `crates/haetty-gui/src/app_sessions.rs`

The session browser (stage P4): opened from the palette, Ctrl+Shift+O or the sidebar's top line. The saved index shows at once; a background read brings it up to the transcripts (`UserEvent::Sessions`).

- This machine's conversations come first, then each host's last list (stage R4, design/14 §14.7): live for a host whose link is up, `as of` the time it came for the others.
- Enter opens the conversation's tab or continues it in a new tab, never a second tab for it. A closed conversation continues as a Claude Code tab with the closed tab's `claude` and start arguments when haetty kept them (PK), else the configured `worker-command`'s program and no arguments.
- `d` shows the conversation's last file change (Claude Code's own record in the transcript) in the diff screen. `f` is Claude Code's own fork (`--resume ID --fork-session`, documented in `claude --help`): a new conversation with the old history in a new tab; the old one is left as it is.
- While it is shown nothing reaches the program.

### `crates/haetty-gui/src/app_settings.rs`

The window's side of the settings (stage PS, DESIGN.md §2.4, §3.16): the settings button, the panel's keys, mouse and effects, writing a change into the config file and applying what applies while running. The panel itself is `crate::settings`.

- Changes that resize the grid (font, padding) reach the sessions after the person stopped for `RESIZE_QUIET` (150 ms; `settle_relayout`).
- `change_setting`: a font the system lacks is refused before anything is written; then the config file is written, then applied. The log gets only the key, never the typed value. What is in effect is the file as it is now (`config::reread`), since other lines may have changed elsewhere.
- `apply_config` applies `config::When::Live` settings: colours, `minimum-contrast`, fonts, padding, the settings button, the status panel's numbers, and `tab-max-width` (its `recompose` measures the tab rows again, `app_tabs.rs`). It returns whether anything shown changed (the theme, the metrics, or `live_changed`: the settings button, the status panel's numbers, notifications, `tab-max-width`), which Reload reports.
- The settings button sits in the last cell of the window: a Claude Code tab's status row or the docked sidebar's corner (always shown), else over the last screen cell of another tab while the pointer is near.
- A window's end and the update's confirmation: `about_to_wait` ticks a window that is not ending and then looks for `quit`, so an end that the tick decided (`start_pending` after a failed first tab) is acted on in the same turn. `update_tick` confirms a watched start only when `updater::confirms_now(confirm_at, now, quitting)` says so: the time has come and the window is not ending.
- Updates (stage PU, DESIGN.md §2.4, §3.17): an update action runs only when the person chooses it in the panel. Keys and clicks reach the panel only through `settings_key` / `settings_click`; no IPC message, command line or program input does (`update_effect`). `update_tick`: a new version is confirmed after 20 s up, and the check is daily.

### `crates/haetty-gui/src/app_tabs.rs`

The window's side of the tab widths (design/24; the rules are `tabwidth.rs`).
- `TabWidths`: one `tabwidth::Memo` for the window's tab row and one per pane (`Win.tab_widths`).
- `measure_tabs` runs at the start of every `recompose`: it builds each row's `tabwidth::Shape` (tab uids in order,
  the person's names, observe flags, program labels, manual widths `Tab::width`, the row's span, `tab_max`) and the fresh natural
  widths (told the row's active tab: the position of `BarRow::active` among the row's uids, which is `Win::active`
  for the window's row and the pane's `active` for a pane's row, the index `ui::Bar` is drawn with), and updates that
  row's memo. The span is the integrated title bar's tab range, the window's columns, or a pane's columns minus the
  folded `N/2` mark and a gap. A row that is not shown has its memo cleared.
- `window_widths` (empty while split) and `pane_widths` are what the rows are drawn with and what `titlebar::hit` and
  `pane_press` test, so a press always lands on the tab drawn under it.
- `bar_rows`: the shown rows (the window's, starting at the integrated title bar's tab range or column 0; each pane's
  with its rectangle) with their span, tab uids and active tab; `measure_tabs` and the grip lookup share it.
- `tab_max`: the setting `tab-max-width` (`Config::tab_max_width`) through `tabwidth::clamp_max`, read at each
  `measure_tabs`. Every way a setting changes (the settings panel's `change_setting`, the file read again on focus or
  by Reload, the command line at start) ends in `apply_config`, whose `recompose` measures again; the maximum is part
  of each row's `Shape`, so a new one measures every row afresh on that frame. One window per process: each holds its
  own `cfg` and reads the file again when it gets the focus.
- `Tab::width`: a manual width (`None` = automatic), set by the mouse and the palette below and saved in tab sets
  (`SavedTab::width`). A restore sets it too: `restore_width(before, width)` gives it to the tab just opened (when
  `tabs` grew past `before`) and saves `last`; `open_saved` calls it for a local row and `open_saved_remote` for a remote placeholder (the placeholder's
  `Tab` is kept when its session is attached). `restore_attached_widths(previous, live)` gives the widths of the
  `last` rows that `tabsets::matched` paired with running sessions to the tabs `start_tabs` reattached.
- Mouse sizing (design/24 §24.6): `grip_under` is the tab whose grip (`tabwidth::grip` over the row's widths and span)
  is under the pointer, none while an overlay is open (`Win::overlay`), at an integrated window edge, under the
  sidebar (docked or overlaid, from `top()`: `sidebar_click`'s own area, which it would otherwise take from a pane's
  row reaching under the overlay), or on a window row with fewer than two tabs. The row is the one whose line and
  columns hold the pointer (`row_under`): two side-by-side panes' rows share a line. `tab_resize_press` (the first check of a left press after the edges) starts a `Resize::Drag`
  from the width shown, or on a double press (`mouse_route::Clicks`, `Spot::Boundary(uid)`) sets the width to `None` and
  holds the press (`Resize::Held`); it never selects, drags the window or moves the pane focus. `tab_resize_motion`
  (every pointer move, before anything else) sets `Tab::width` to `tabwidth::dragged` and recomposes when it changed;
  `tab_resize_end` on the left release (`Release::TabResize`) or a lost focus logs the result. `tab_resizing` arms the
  router. `update_cursor`: `ColResize` over a grip and during a resize, else a separator's (`sep_cursor`), the window edge's or the default.
- `step_tab_width`: the palette's `TabWider` / `TabNarrower` / `TabWidthAuto` on the active tab, through
  `width_after(action, shown, span)` (4 cells a step from the width shown, within 6 and the row; `None` for automatic).
- Log lines (no names): `tab width: grip tab N at W`, `tab width: tab N manual W (mouse|palette)`, `tab width: tab N
  automatic (double click|palette)`; `pointer: ColResize` and the like at debug. Each chosen width (the release after a
  drag, a double click, a palette step) is saved to `last` at once (`width_chosen`, which logs and calls `save_last`).

### `crates/haetty-gui/src/app_sidebar.rs`

The window's side of the sidebar (DESIGN.md §13.3, stage PH H2): what it shows of the active tab, clicks and the overlay's keys, an agent's record, and the background reads (a shell tab's git changes, the record), which never run on the UI thread. The drawing is `crate::sidebar`.

- `read_log(from, session, tell)`: the log of a tab of this computer is read at once (`LogRead::Now`); that of a remote tab on the thread `haetty-log-read`, and comes as `UserEvent::SessionLog` (`log_got`). `Win::log_reading` holds the reads that run, one for a host and session.
- `attach_local` and `attach_remote` (`app.rs`): a local tab's handle carries its shell's process id from the daemon's session list, which the foreground check needs; a remote tab's carries none, since the id is another machine's. `Tab::shell_pid` and `Tab::outside_integration` give nothing once the tab has ended: the system may have given the id to another program.
- Timers: `GIT_EVERY` (10 s) for a shell tab's git changes while shown; `FG_EVERY` (2 s) for the foreground check of a shell tab (Linux; Windows: the scan of `app_fg` for all shell tabs) and the Log's refresh; `LESSONS_EVERY` (1 s) for the lessons file and correction mark. Elapsed times of running agents redraw each second.
- Keyboard: when the sidebar has it (over a narrow window, or docked after Ctrl+Shift+E): Up/Down select a row, Enter acts, Left/Right fold, Esc closes the overlay or gives the keyboard back; every other key is taken too.
- A left press on the sidebar is the sidebar's (a fold, an agent's record, a worker's tab, a file's diff) and never reaches the program.
- Workers rows come from the orchestrator's tasks. For other machines the state comes from that daemon's sessions as last read; an unreachable host keeps it, marked. Ids and state words are logged when a task's state changes, never titles.
- "All agents" (stage PH, H3): every tab's agents in one palette list, tabs waiting for the person first (longest-waiting at the top), then the others in tab order; Enter goes to the line's tab.
- Devices (stage DV1): `sidebar_rows` passes `device_rows()` to `sidebar::draw_with`; `sidebar-devices = false` hides the section like the other switches; `Hit::Device` acts through `device_go` (Shift held: connect and run), and `p`, `c`, `s`, `g` on a selected device row go to `device_key`; `sidebar_tick` starts with `devices_tick`.

### `crates/haetty-gui/src/app_transfer.rs`

The window's transfers (stage DV2): `Win.transfers` holds the form (`view`), every row of this window run, each plan, the running `Job`s, the questions waiting (`asking`, first first) and the dropped paths.

- `transfer_open(host, send, from)` opens the form (closing the other screens over the terminal); without a host it asks for one from `transfer_hosts`: the sidebar's Devices rows first (`device_rows`), then the SSH config's host names (`hosts::config_hosts`, a file read), the `ssh-host.NAME.*` hosts, the open tabs' destinations and the Devices cache's hosts (Tailscale peers included), a device once (`transfer::devices`). A tab's destination keeps its `user@` (`transfer::tab_destination`); an ssh tab with an option that changes who logs in or where (`-p`, `-l`, `-i`, `-J`, `-o`, `-F` and the like) is left out, since a transfer would not use it. `transfer_list` opens the list alone (palette `Transfers`). `transfer_word(host)` is `transferview::word_for` over this window's rows, for the Devices section. These two signatures are the DV1 contract.
- Enter: the paths are split and expanded, a send's sources must exist here, the recent folders are kept, then the check runs on a thread (`Event::Checked`). The answer chooses the tool and the next step; a question goes on the reserved line (`y`/`n`/Esc; Esc drops the row) and its keys on the last row. A `Replace` that `transfer::counts` starts `transferrun::dry_count` on a thread (`transfer_count`, `Event::Counted`): the question says `counting what y replaces`, then the count (`transfer_counted`; a failed count says nothing more); an answer, `x` or the window's close (`transfers_end`) sets the row's `count_stop`, which ends the dry run, and a late count is dropped; `transfers_end` then waits up to 2 s for the dry runs' threads (`transferrun::join_within`), so no rsync or ssh of a count outlives the window. The log gets the count only. Then the row waits until fewer than `transfer-parallel` run (`transfer_pump`) and starts (`transferrun::start`); a send's total size is added up on a thread (`Event::Sized`), so a large folder never holds up the window. `x` stops a running one or drops a waiting one.
- `t` on a failed row opens a plain tab (`TabSpec { custom, plain }`) that runs this haetty's `transfer … --ask` (`transfer::cli_words`) with the row's paths, its tool once the check chose one, and the answers given (`--replace`, `--keep`, `--create`): ssh may ask there for a password, an OTP or a host key, the names are checked again and asked about on that terminal, and nothing is replaced unasked. A failure that a second try cannot change (a missing source, a name the tool cannot pass) offers no `t` (`Row.retry`).
- Drops: each `DroppedFile` is kept and a 300 ms timer (a thread, `Event::Settled` with a generation) opens the send form with them once no more come; on an open send form they are added to `from` instead (its host and `to` stay). `HoveredFileCancelled` clears them. winit 0.30.13 has no drops on Wayland: there the form's `from` field and the palette are the way.
- Progress, `Sized` and `Expired` redraw only while the form is open (`transfer_visible`); the DV1 merge adds the Devices section's visibility there. With the form closed, an end shows on the hint line (`HOST: sent 12 KB in 0:02`, `HOST: send failed: WHY · Transfers in the palette`) until the Devices row shows it.
- Closing the window, or its quit after the last tab, stops every running transfer and waits up to 4 s (`transfers_end`); an end shows in the Devices row for 10 s (`Event::Expired` redraws after that).
- Logged: the host, the direction, the tool and the end's state; never a path or a command line.
- `program`: a tab with a program mark passes its lead line and attention to the sidebar model.
- Program tabs (stage programs): `sidebar_rows` passes `ProgramLead { header, attention, fields }` (`Tab::program_header(now_ms())`, `Tab::program_fields()`) and leaves `Model.tools` empty for a tab that is not `shows_tools()`; the git line and the branch come from the same `git_sum`, `git_name` and `git_branch` as for a shell tab (the Git reader there runs for every tab that is not a Claude Code tab). No timer was added: the header's time moves when the sidebar is drawn for another reason.

### `crates/haetty-gui/src/app_windows.rs`

The window's side of several windows (stage MW1, DESIGN design/20 §20.5): how a window starts as part of the set `last` and saves its tabs and geometry there, what it does with its tabs when it closes, "Move tab to new window", and saved sets of several windows. The set's files are `crate::tabsets`; starting another window is `crate::coord::open_window_in`.

- `WinState` is the window's own state among the windows: `id` is its window id (`w1`..`w99`; `None` when it has none, then it saves nothing), `row` its row of `windows.tsv` as this window last wrote it (geometry included, so a tab change does not lose it), `due` the pending geometry save, `refused` set once another process owns the row (logged once; the window then no longer saves).
- Start (`App::create`, before the window exists): `tabsets::start` with `tabsets::Ask` (`HAETTY_WINDOW` and `HAETTY_WINDOW_OWNER`, both then removed from the environment as `HAETTY_ATTACH` is; whether `HAETTY_ATTACH` is set; `restore-tabs`) and this pid gives the role (`me_of`, logged by `role_name`). `monitors` and `winplace::place` decide where the window goes; `first_place` gives the grid and pixel size it is created with and its clamped absolute position: explicit `--cols`/`--rows` (`Options::size_given`) first, else the saved cells or pixels, else the default 120x36; the creation scale is the target monitor's (on Wayland today's: the primary's, else 1.0). `with_maximized` follows the row. When the window was given a position, `WinState::fit` keeps its monitor: at the first geometry tick `fit_once` measures the frame (outer minus inner size) and, when the frame reaches past that monitor, moves the window inside it and, for a saved pixel size (not `--cols`/`--rows` or a size in cells, which are never shrunk), shrinks it when it is larger (`refit`); `clamp` alone only knows the inner size. The role travels in `PendingStart.window`, so Wayland's delayed start keeps it.
- `start_plan` (from `start_tabs`) turns the role into the rows to plan with `plan_start`, the sessions to plan against and the detached sessions to take back:
  - `Restore`: `assign` over the restored windows (their `session` columns kept by the rotation) and the running sessions; each other window's file is written with its assigned sessions and the window started by `coord::open_window_in(id, None)`; a window that does not start is dropped from the set and its unmatched rows open here (hint `window wN did not start; its tabs opened here`). This window plans with every session given to another window left out; the sessions `assign` gave to its own rows come first in the planning list, each as a copy carrying its row's program, arguments, folder and conversation (`restorer_live`), so look-alike shells pair with their own rows. It takes back every other detached session.
  - `Member`: only the sessions its file's `session` column names and that run (`by_column`); a named session that runs detached is taken back, one attached elsewhere is skipped (not reopened), a row whose session is gone is reopened. For planning each such session carries its row's program, arguments, folder and conversation, so `plan_start` and `not_live` pair it with that row.
  - `Adopt`: `by_column` first, then the rows left over are matched (`tabsets::matched`) against detached sessions that no other row took (`adopted`), never against a session another window shows or another saved window of the set names in its `session` column (a crashed window's detached shell stays for that window).
  - `Join`: nothing of the set; `HAETTY_ATTACH` when given, else one tab. A `Join` without an id (`role_name`: a window for one session, outside the set) never saves, writes no row and leaves the set alone. `Fresh`: today's start without a set.
  - Only `Restore` and `Fresh` close exited sessions no window shows; only `Restore`, `Adopt` and `Fresh` show the "reattached / reopened" hint. Every role attaches `HAETTY_ATTACH` when it runs and is not one of its own sessions, and saves at the end of the start.
- The end of a start (`Win::end_start` in `app_windows.rs`, the last step of `start_tabs`, which hands it a `StartEnd`: the rows `reopen` could not open, the rows of sessions whose reattach failed with their session ids (`StartEnd::refuse`), the windows of `StartPlan::drops`; record `docs/history/2026-12-31-startup-tabset.md`). `daemon_lasted`: the daemon is not marked as gone (`Client::is_lost`) and, when a row did not open or a reattach failed, it answers a session list (the mark is set by another thread a moment after a request fails). Then `finish_start`: nothing at all when the window would not save (`shutting_down`, `daemon_lost`); the rows of sessions that no longer run (`ended_rows`) join the rows that did not open; the first 20 (`kept_closed`, the first row pushed last, so on top) go to the closed tabs through `keep_closed`, which stops at the first that cannot be written; a hint (`closed_hint`) and a log line; `WinState::opened` becomes true, the window saves (`save_last`, which says whether the set was written), and the windows of `drops` leave the set, only after a save that was written: else the start stays unended with those windows and `SET_UNWRITTEN`. It returns whether the start ended. Without an answer, or with a closed-tabs file that cannot be written, the start stays unended (`WinState::unended`, `unended_start`): nothing is written, the hint place keeps `DAEMON_SILENT` or `CLOSED_UNWRITTEN` (`hint_stays`; `tick` puts the line back after another hint), and `end_tick` asks again every `END_AGAIN` (10 s) with `Client::sync(END_ASK)` (`end_again`: never once the daemon is gone), `close_window` once before its save and `about_to_wait` once before `window_quits` (`end_before_close`: a window that ends with its last tab does not pass `close_window`); `end_later` then gets the session list and runs `finish_start`. `start_tabs` itself saves nothing, sets no `opened` and drops no window; it asks for its first session list twice (`asked_twice`) and without one opens nothing, marks the window's row as ended, sets `daemon_lost` and returns the error. A unit test reads the source for that order.
- Saving (`save_last` -> `save_window`) only when `saves_now(opened, shutting_down, daemon_lost)`: a window whose start has not ended writes no row of its tabs, so a start that stops midway leaves `last` as `rotate_in` wrote it. The daemon-gone handler's and `close_window`'s calls pass the same rule. Then: `write_window` of this window's `SavedWindow` (`this_window`: the row from `WinState`, the tabs of `saved_indices` (`saved_tab_indices`: live, not plain, not a desktop tab) with their local session ids, the panes' `#layout` line) into `last`, while the window owns its row.
- `tabsets::saved_args(program, args, programs)` is what `saved_tab` writes as a tab's arguments: for `claude` (`haetty_cc::settings::is_claude`) the arguments without its continue and resume requests (`haetty_cc::resume::without_resume`), because `open_saved` adds `--resume ID` itself; for `agy` with `programs` on (`haetty_cc::programs::agy::is_agy`) the arguments without agy's `-c` and `--continue` (`agy::saved_args`; a conversation the person named stays), because `agent_resume` adds `--continue` itself when the tab's agent column says `agy`, and a tab saved without the column must not keep a `--continue` that an earlier restore added; for any other program, and for `agy` with `programs` off, the arguments as they are, since `-c` and `-r` mean something else there (`bash -c`; a tab of another machine with a POSIX shell is `/bin/sh -c WORDS` (`app_remote::remote_spec`), and `saved_spec` starts it again from these arguments when its session there is gone). So a tab opened as `bash -c "COMMAND"` runs COMMAND again when it is reopened. `tabsets::matched` still compares both sides without Claude Code's words, for every program and nothing more (a window pairs a row with its session by the session's id first and gives the session the row's arguments, `app_windows::as_row` in `by_column` and `restorer_live`; `adopted` compares the rows it could not pair so with raw sessions, where a row saved without `--continue` still finds its `agy ... --continue` because Claude Code's table removes that same spelling. Two agy rows of one folder that name different conversations stay apart when they are written `--conversation ID`; written `-r ID` or `--resume ID` they are equal here, those being Claude Code's words too, as they were before), so a tab set saved before 2026-12-31, whose arguments had lost them, still finds its live session.
- Geometry: `Moved`, `Resized` and `ScaleFactorChanged` make a save due `GEOMETRY_QUIET` (500 ms) after the last one (`geometry_tick`, from `tick`); also once 500 ms after the start and once at the close (`close_row`). `read_geometry` reads a `Seen` (`seen_now`) and applies it with `seen_row`: nothing while the window is minimized (on Windows a minimized window reports -32000,-32000, size 0 and not maximized); the monitor is the one the outer rectangle covers most (`monitor_at` over `available_monitors`; `current_monitor` only when none, as on Wayland: on X11 winit updates it only on a synthetic ConfigureNotify); outer position minus that monitor's position (none on Wayland, where `outer_position` is not supported), inner size, the grid less the integrated title row, the monitor's name, the scale and the maximized state. While maximized the position, size and grid keep their values; when the scale changes while maximized the pixel size is cleared, so the next start restores the cells (A7). `write_row` writes through `update_row`, only when the row changed.
- `mark_ended`: `ended = 1` on the row, when the daemon is lost (after the last save) and before an update restart's close, so the next start brings the window back (as the restorer, or by `Adopt`). `close_row` (first step of `close_all_tabs`): the geometry and, unless the row is `ended`, `closed = now`; nothing after a lost daemon.
- `close_held(closed_ms)` (from `close_row`, only when the row gets a time of closing and `write_row` answered that it is written): while the start has not ended and windows are still to be dropped, `tabsets::close_with(dir, set, ids, closed_ms, pid, alive)` writes the same time into their rows, unless a living process other than this one owns the row; it answers how many it closed and writes nothing for none. At the end of a start, a save that fails because the window's row belongs to another process (`windows.refused`) is logged once and not tried again.
- `App::exiting`: hides the window when the event loop ends, by every way out. A dropped winit window on Windows is destroyed only by a loop that still runs, and the process can stay on (`restart_after_close`). Record `docs/history/2027-01-01-close-hides-window.md`.
- `window_quits` (from `about_to_wait`, when the window ends without `close_window`): the row is closed as above; a window whose last tab was closed (after its start) leaves the set (`drop_window`), so an empty window is never brought back and, as before MW1, closing the only window's last tab leaves nothing to reopen and `previous` untouched. A window closed before its tabs opened (Wayland, before the scale) keeps its file. A restored window with no tabs saved is not started.
- "Save tabs" (`save_tabs`): with no other window running, the set `saved` is written as before (one file, no `#windows`). With others it is every open window: this one fresh, the others from their `last/wN.tsv`, with their rows (pid, `closed`, `ended` cleared) and no sessions; hint `N tab(s) in K window(s) saved as "saved"`.
- "Open saved tabs" / "Open the previous run's tabs" (`open_set`): a set of one window opens as before. With several, this window opens the first window's tabs into the focused pane; each other window gets a new free id (`reserve_window`), its rows and the set's geometry are written into `last` and it starts as a `Member` (its rows have no sessions, so they are reopened; a conversation already running is not opened again).
- Closing a window (`close_window` -> `close_all_tabs`): one `list_sessions` call and `close_plan`; every planned `Detach` is sent first, then the list is read once more and a planned `Detach` whose session now has `attached == 0` becomes `Close` (`recheck`: two windows on one session that close at the same moment both read `attached = 2`; the one that reads second ends it). Then for each tab from the last to the first its act. A local session that no other Control client attaches (`attached <= 1`, this window included) or that the list no longer has is ended as before (`Close`); one that another window, or another machine's window, also attaches (`attached >= 2`) is only detached and keeps running there (`Detach`); remote tabs keep their close (`Remote`). When the list fails every local tab is detached: a session is never ended on a guess, and "Attach detached sessions" or the next start takes it back. The last window on its sessions therefore closes as before. One log line per window: `window close: N closed, M detached (shown in another window), R remote`. Detached tabs are not pushed to "Reopen a closed tab" (the window is shutting down, as for every tab of a closing window).
- Closing a single tab (Ctrl+Shift+W, the palette's Close tab) is unchanged: it ends the session even when another window shows it.
- "Move tab to new window" (`move_tab_to_window`): refused for the only tab and for a remote tab, as before. Otherwise it reserves the lowest free window id in the set `last`, writes that window's file and row (the tab's row, active, pane 0, its session id; its grid in cells and this window's monitor and scale; no position, so the window manager places it) so the tab belongs to the set before the new process starts, detaches the tab, then starts `haetty gui` with `HAETTY_WINDOW` and `HAETTY_ATTACH`. The session is not resized by the move. When the id cannot be reserved the tab stays; when the new process does not start the reservation is dropped and the tab stays detached, with the hint naming "Attach detached sessions".

Tests check `close_plan`: a session only this window attaches, one another window attaches (2 and 3 clients), one missing from the list, a failed list, remote tabs, and the order of a mixed window; `recheck` (two windows closing at once). Also `by_column` (only the named running sessions; ended sessions, remote rows and a session named twice; the planning copy pairs each with its row), `adopted` (own sessions first, then detached ones, never another window's, never one another saved window names), `restorer_live`, `not_given`, `first_place` (command line over saved cells over pixels; the default; clamping of size and position; no monitor), `monitor_at`, `seen_row` (maximized on another scale, minimized) and `refit`.

### `crates/haetty-gui/src/asks.rs`

Where a command that asks the person gets its answer, and when it may ask at all (`remote install`, `tailnet allow` and `deny`, `mcp install` and `uninstall`; `transfer --ask` reads its answers here too).

- Why: the Windows release build is a windowed program. Started from PowerShell or cmd it has no console and no standard handles: what it prints is lost although every write succeeds, a read ends at once, and the shell does not wait for it. An Enter handed over through a pipe would have agreed to a plan nobody saw. A debug build is a console program and shows none of this.
- `if_answerable()`: the output must have a place (`windows_console`; a handle that leads nowhere is no place, `handle_unusable`, and neither is `NUL`, a device that is no console, `output_thrown_away`) and an answer a source, either an input that was handed over or the tab's terminal (`FROM_TAB_TERMINAL`). Only then it gives an `Input`, and there is no other way to one: a test reads the crate's sources and fails when another place reads the standard input. The input is looked at before the parent's console is attached: afterwards it would look like a terminal, but the shell reads from the same one and may take the line. `attach_parent_console` puts the usable handles back after it attached: started from cmd, attaching replaced a piped input with the console, so a piped Enter was never read and the program waited beside the shell. On other systems there is always an `Input`.
- `gate(command)`, before anything is read or run: the `Input`, else the command refuses with exit 2 and says to run it in a tab's shell. Without a console and without a standard error it only logs (to a file only if `HAETTY_LOG_FILE` names one) and ends: a message box would hold a scheduled task until somebody closes it.
- `transfer --ask` has questions only sometimes, so it takes `if_answerable()` and stops at the question when there is none (exit 3). Every question comes before the first byte is copied and before a folder is made.
- An `Input` is the standard input, and at its end, in a tab, a line from the tab's terminal (`terminal_line`); what was typed there before the question is thrown away first, such as a second Enter after a password for `ssh`. Before, only `mcp install` read it, and the others were always cancelled in a tab of a release build.
- `attach_tab`: in a tab the program takes the tab's console before it starts `ssh`, so a password or passphrase that `ssh` asks for is asked there; without a console `ssh` would get a hidden one of its own. `hostrun::run_ssh` does the same for `task new`, `handoff` and `wait worker` with `--host`, and `remote::check` for `remote check`, which ask nothing themselves. It does nothing unless the console `haetty.exe` said that its input is a terminal, so a program started from a hook, an MCP server or a script's pipe never asks in the tab.
- Every command that starts `ssh` or `scp`, and where that asks (Windows release build, read in the sources; "run" marks what `tab-programs.ps1` or `tests/bridge.rs` runs):

| Command | Starts it in | In a tab's shell | In a shell outside haetty | Without a terminal as input |
| --- | --- | --- | --- | --- |
| `remote install` | `remote_install::ssh` | the tab (run) | with an input handed over: that shell's console, or a hidden one if the output is redirected (then as in the next column); without one refused before ssh | refused before ssh; with an input and an output handed over: ssh asks nothing and ends with the reason, the first one after 60 s at most |
| `remote check` | `remote::check` | the tab, no limit (run) | a hidden console, ends after 30 s | a hidden console, ends after 30 s (run) |
| `task new --host`, `handoff --host`, `wait worker --host` | `hostrun::run_ssh` | the tab (run) | as without a terminal | asks nothing (BatchMode) and ends with the reason; the first ssh after 60 s at most, for `wait worker` also after what is left of `--timeout` (run) |
| the same with `--host pool`, `--dry-run` with a pool | `remote_install::ssh_batch` for the choice | never asks (BatchMode, 24 s); the start on the chosen host is the row above | the same | the same |
| `transfer` | `transferrun::ask`, `run` | never asks (BatchMode) | the same | the same |
| `transfer --ask` | `transferrun::ask`, `dry_count`, `run_here` | the tab (run) | that shell's console, with an input handed over or not (`if_answerable` takes it to have a place for the output); a hidden one if the output is redirected | a hidden console: the check ends after 10 min, the count after 2 min, the copy has no limit |
| every command with `--host`, `haetty ssh`, the Hosts screen | `hosts::resolve` (`ssh -G`) | asks nothing: no connection is made | the same | the same |

  Not from the command line: a remote tab's link and an `ssh` tab have a console of their own in the window, and the transfer screen starts its ssh with BatchMode. A `git` or a merge command that haetty runs for the person may start an ssh of its own; those are not in the table.
- An ssh whose questions nobody would see (`remote_install::ssh_with`, `Questions::WhereSeen`; Windows only): when `without_console_window` gave this ssh a hidden console, it gets `-oBatchMode=yes`, so it ends at a password, a passphrase or an unknown host key instead of waiting there for ever. `Answer::unasked` records it, and `hostrun::unasked_advice` adds one line to ssh's own: a key in ssh-agent or a tab's shell (`--brief FILE`, `--summary FILE` when the text came through a pipe), or `ssh HOST` once for the host key.
  - Exception (`askpass_answers`): `SSH_ASKPASS` with `SSH_ASKPASS_REQUIRE` `force`, or `prefer` with `DISPLAY` set. ssh then opens the person's own dialog, so it gets no BatchMode and no limit. With `prefer` and no `DISPLAY` it asks on the console.
  - BatchMode is not handed on to the ssh of a `ProxyJump`, which can still ask in the hidden console. So the first ssh of a command, a short check, ends after `FIRST_LIMIT` (`ssh_first`; `wait_worker`: `first_limit`); the later ones may run long and have no limit. At a limit `run_until` ends the job of the ssh it started (`githubs::Tree`), the jump's ssh with it; `ssh_batch` probes use the same way.
- `tab_program`: the program of a tab that runs haetty itself (`offer_install`, a transfer tried again, `task new --host` from the palette). In a pseudoconsole the windowed program has no console, not even its parent's, so the tab stayed empty. On Windows it is the console `haetty.exe` the daemon keeps in `run_dir/bin` for the shells of tabs, if its `haetty.path` names this very file (`console_twin`). A daemon of another version names another haetty, which would install its own release: then the tab runs this program as before and stays empty. The same when there is no such console program.
- Not covered: a password that `ssh` itself asks for in a shell outside haetty; that shell reads the same console.

### `crates/haetty-gui/src/balloon.rs`

The notice for an unfocused window that a tab waits or asks (decision 9 (a), 2026-12-19). The text and the decision are pure and shared by both platforms; the Win32 side is Windows only.

- `notice(notifications, focused, now, tab) -> Option<Notice>`: `None` when `notifications` is off, the window is focused, or the attention is `None`; otherwise the title `"<product> — <tab>"` and the body `Claude Code asks you something` (`Ask`) or `Claude Code is waiting for you` (`Wait`), the texts `notify-send` shows on Linux. It only reads the attention it is given; the attention state and the input hold are not touched. The taskbar flash is `app.rs`'s and does not depend on it.
- `fit(text, units)`: UTF-16 units that fit a fixed Win32 field with its NUL (title 64, body 256, tip 128); a longer text is cut at a character and ends in `…`, never in half a surrogate pair.
- `Lifetime`: the icon's life as a value. `show(now)` is true when the icon must be added (false when one is shown: its balloon is renewed and the 8 s start again), `clear()` is true when there was one, `expire(now)` is true once `SHOWN_FOR` (8 s, as Linux's `--expire-time`) has passed, `next()` is the instant `Win::tick` wakes for.
- `Tray` (Windows): `Tray::new(&Window)` takes the window's `HWND`; `show` adds the icon (`NIM_ADD`, `NIF_ICON | NIF_TIP`, the embedded icon resource 1, else `IDI_APPLICATION`) and sets the balloon (`NIM_MODIFY`, `NIF_INFO`, `NIIF_INFO | NIIF_RESPECT_QUIET_TIME`); `clear` is `NIM_DELETE`. No callback message: winit owns the window procedure, so a click on the balloon does nothing and the icon is removed by haetty's own three ends: the 8 s `tick`, `Focused(true)` (`Win::balloon_clear`), and `Drop` (the field comes before `window` in `Win`, so the icon goes before the window). An add or modify that fails is logged at debug and leaves no icon.
- No new crate: `windows-sys` features `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_System_LibraryLoader` (`Cargo.lock` is unchanged).

### `crates/haetty-gui/src/bashdiff.rs`

The edits Bash commands made, from a local tab's transcript (DESIGN.md §2.5), no window. `Reader::read` reads what was added since the last call with `paneltail`'s `Cursor` (complete lines only; the first call, and one that is further behind, starts at most `READ_CAP`, 4 MiB, before the end), only from a regular file at `projects/FOLDER/NAME.jsonl` (`orch::is_transcript`, no link) and keeps the newest 64 patches of `haetty_cc::patch::of_transcript`. True when there are new ones. Its `Debug` prints only the count, since a `UserEvent` can be logged.

### `crates/haetty-gui/src/bridges.rs`

Remote-daemon tabs' connections (design/14 §14.8, stage R2): one `ssh HOST haetty bridge` per host, shared by the host's tabs.

- Back-off while the window is open. Refusals that will not change stop the retries (`verdict`): a changed host key, a refused login and a remote haetty that will not speak with this one stay until the person acts.
- A silent drop is seen by a query every 15 s that is not answered within 45 s (decision 4).
- `Link::quick` counts drops less than `STEADY` (10 s) after the link came up; `lost` waits `backoff(tries + quick)`, so a daemon that welcomes and closes at once backs off like a failing one. A link that stayed up 10 s, and `retry_now`, set it back to 0 (waiting item 38 (a)). `lost_text` is the log's line and names the wait that `lost` has set.
- On Unix ssh gets a terminal of its own as its controlling terminal (no display, so ssh asks on that terminal rather than through `ssh-askpass`, and does not forward X11); on Windows a console of its own without a window. A password, OTP or host-key question waits on the tab's line, and only the keys the person types there reach it (decision 20). haetty neither keeps nor logs what goes through that terminal; the log gets `Link::summary`, never the question's words.
- An attempt holds its ssh (`Attempt`, a clone of its stream) and is ended through it, never by a process number: a failed attempt has already waited for its ssh, and the number may be another program's by then. The end runs on its own thread (`haetty-link-end`), so the window does not wait for it. An ssh ended before is not signalled again.
- `Link::versions_differ` / `offers_install`: stopped because the remote haetty is another version; Enter offers `haetty remote install HOST` (design/14 §14.8).
- Tailnet (design/14 §14.14.5): `Link::ts` is the device's tailnet address, the way tried first and the way a reopened tab set remembers; `skip_ts` sends the next attempt straight to ssh; `ssh` says the host has a bridge to fall back to (`ssh-host.NAME.daemon = yes`).
- `Link::key_bytes`: a key sends text, Enter, Backspace, Ctrl+C and, to a Unix terminal only, Ctrl+D and Ctrl+U (the end of input and the line taken back are the terminal's doing there; Windows' `ssh.exe` reads its console key by key and would take both for characters of the answer).
- `Line` is the last line of a terminal's output as plain text (escape sequences and control characters left out): the open line while it has text (a question waits there), else the last finished one.
- Windows: ssh's console is sized as wide as a `Line` is long, so a question is one row. A pseudoconsole clears the screen, sets a title and moves the cursor where a space was written, so its output goes through a small screen first (`feed`), and nothing but the person's keys is written to the console. An attempt is ended by its process handle, never by a PID (the number may be another process by now). The console is closed after the program is gone, on a thread of its own, never the window's: closing alone leaves an `ssh.exe` waiting at a question for its console host's five seconds, a console closed under a starting program fails its start, and the close may be slow on an older console host (the PTY layer's note; not measured here). The console has no window; a command started without a console would get one shown on the desktop.
- Tests (Windows) that start a program which lives for more than a moment start it with `haetty_core::SpawnSerial`: started plainly in the moment in which another test starts an attempt, it inherits the attempt's pipes, and the attempt's outcome comes only when that program ends. `Told::outcome_within` names the programs alive when an outcome does not come.
- Tests (Windows): a fake asking link on Windows' own console host and on the one haetty ships; a real `ssh.exe` against the test sshd of `scripts\e2e\windows\link-sshd.ps1` (a key the client does not know, a login key locked by a passphrase; the end of the script's input stops the sshd; `None` with the script's line printed where PowerShell 7, Git for Windows `sshd.exe` or `ssh.exe` is missing); a hundred attempts started and given up leave no processes, handles or threads, run alone in a process of its own.

### `crates/haetty-gui/src/chrome.rs`

Native window chrome matched to the terminal's colours.

- Windows 11 (build 22000+): title bar background and window border take the terminal background, the title text the foreground (DWM caption, border and text colour attributes via winit's Windows extensions).
- Windows 10: those DWM attributes do not exist (the calls are ignored); the dark/light theme request (immersive dark mode) applies.
- Linux: the theme request. X11 sets `_GTK_THEME_VARIANT` for the window manager; Wayland picks the client-side decoration theme.
- The theme follows the background's luminance (sRGB coefficients, no linearisation needed for a dark/light decision): dark for the default background, light if an application switches to a light one (OSC 11).

### `crates/haetty-gui/src/cli.rs`

Subcommands that run without a window. They are dispatched before any font or windowing code runs (DESIGN.md §3.1).

```text
haetty daemon
haetty status [--json]
haetty status --screen ID
haetty agents [--json] [SESSION]
haetty events [--follow] [--json] [--since CURSOR]
haetty screen [--json] SESSION
haetty tokens
```

- `daemon`: serves until idle. Another daemon already listening is not an error (two GUIs may start one at the same time).
- `status`: the daemon's sessions, read-only (observe role). Never starts a daemon. Returns the text and the exit code. `--json` adds "health" (P1c): the daemon's own counts now and the largest since its start, `null` for a count the system did not give. It also lists the orchestrator's tasks with their workers (DESIGN.md §8.3): the session in the task's worktree (a running one first), its state and its latest report. The tailnet line says what this machine's settings and tailscaled allow now (the daemon re-reads both every 30 s).
- `status --screen ID`: the session's screen as plain text, read with the observe role (no input possible). For scripts and tests.
- `agents` (stage PH): the agent table of each observable Claude Code tab (or of SESSION, a session id or its start), as the sidebar shows it. Observe-only: a tab the person did not make observable is not listed (SESSION: exit 3). Derived fields only (types, models, tools, file names); no prompts.
- `events` (DESIGN.md §6.1): the event log after CURSOR, only events of sessions while they were observable, with derived fields and never typed or shown text. One line per event (`--json`: one JSON object per line); `--follow` keeps printing until the daemon ends. A closed pipe (`| head`) ends quietly.
- `screen` (DESIGN.md §6.1): the screen text and state of a session the person made observable; refused otherwise.
- `events` and `screen` use an observer connection that never starts a daemon (`observer`).
- Timestamps are Unix milliseconds written as RFC 3339 UTC (`rfc3339`; civil date after Howard Hinnant's algorithm).
- `tokens [PATH...]`: the token use of Claude Code sessions, from their transcripts (`haetty_cc::transcript`). Read-only. PATH is a file, or a folder searched recursively for `.jsonl` files (sorted; folders deeper than 8 levels are not searched; unreadable subfolders are skipped). With no PATH, the newest `.jsonl` under Claude Code's `projects` folder: on Windows `projects` in `haetty_cc::toolset::Places::of`'s folder; on Unix `.claude/projects` of `USERPROFILE`, else `HOME` (`CLAUDE_CONFIG_DIR` is not read there).

### `crates/haetty-gui/src/clipboard.rs`

System clipboard via copypasta.

- Windows: Win32. Linux: the Wayland clipboard through the window's own `wl_display` (smithay-clipboard; works on GNOME, which has no data-control protocol), else X11 (x11rb, no libxcb).
- One instance lives as long as the window. On X11 the owner of a selection has to keep serving it, so dropping the context would lose the contents.
- Linux also has the primary selection (a mouse selection, pasted with a middle click): X11 PRIMARY, Wayland's primary-selection protocol.
- `HAETTY_TEST_CLIPBOARD=memory`, read only with `HAETTY_TEST_TMP`, keeps both in the window's memory: Windows has one clipboard for all desktops of a session, so a test script on a hidden desktop would overwrite the person's. `lib.ps1` sets it for every script.

### `crates/haetty-gui/src/config.rs`

Settings. Each key is given on the command line as `--KEY VALUE` or `--KEY=VALUE`, or in the config file as `key = value` lines like Ghostty's, with `#` comments. The command line wins.

- Config file: Linux `$XDG_CONFIG_HOME/haetty/config`, Windows `%APPDATA%\haetty\config`. `HAETTY_CONFIG_DIR` moves it (`haetty_proto::paths::config_dir`, read by `file_path`); the old `CCTERM_CONFIG_DIR` is not read any more.
- `keybind = CHORD=ACTION` is file only and changes shortcuts (`crate::keymap`).
- `git-github-hosts` and `git-gitlab-hosts` (stage G4, file only, `Live`, not in the panel): host names separated by commas, trimmed, lower-cased, empty ones dropped (`host_list`), shown joined by `, `. They name the hosts other than github.com and gitlab.com that the Git screen's hubs column sends to `gh` and `glab` (`githubs::detect`); gh's and glab's own configuration is never read.
- Bad lines are skipped and logged.
- `SETTINGS` is the one place that describes keys, types, ranges, defaults and texts. The parser checks values with `Setting::check`, the settings panel (`settings.rs`) lists them, and `haetty --help` and README.md's table are generated from it. A unit test fails when README.md differs; `HAETTY_UPDATE_README=1 cargo test -p haetty-gui config_table` writes it. The test compares nothing when the test binary runs away from its source tree (Windows); the Linux gate checks it.
- The colour keys and theme files use Ghostty's theme file format; colour keys are applied after the theme wherever they stand in the file (the last of a key wins).
- Window padding: the last of `window-padding` and `window-padding-x`/`-y` lines wins; the shorthand sets both.

Types and fields:
- `PaddingColor`: `Background` is the terminal's default background; `Extend` takes the nearest cell's background (vertically it is skipped on the primary screen when the nearest row has a cell with the default background or a powerline glyph); `ExtendAlways` is `Extend` without the heuristics. Ghostty's `window-padding-color`.
- `Decorations` (DESIGN.md §3.12): `Auto` resolves with `Decorations::effective(WindowSystem)`: `Native` where the title bar takes the theme's colour (Windows 11 through DWM caption and border colours; X11, where the window manager draws it and GNOME's mutter follows `_GTK_THEME_VARIANT=dark`), `Integrated` on Wayland, where winit draws its own Adwaita frame with fixed colours. `Integrated` is haetty's own title row (`titlebar.rs`), Linux only for now; on Windows it is not implemented (snap layouts) and means `Native`. `None` is no title bar or frame.
- Settings button (`settings-button`, DESIGN.md §2.4): `Auto` shows it always in Claude Code tabs (status row's last column) and over the last cell in other tabs only while the pointer is near the bottom-right corner; `Always` keeps a blank row for it (`Win::gear_row`, `ui::gear_row`; `keeps_row` in `app_panes.rs`: in a split window only the pane at the bottom right); `Never` draws none (shortcut and palette entry stay).
- Diff layout (`diff-view`, DESIGN.md §13.4): `Auto` is side by side from `diff-split-cols` columns on, else stacked.
- `RemoteShell`: the login shell of an SSH host that runs the command starting `haetty bridge` there (`ssh-host.NAME.shell`). `Posix` (default): sh, bash, zsh; Linux, macOS, an MSYS or Cygwin sshd. `Cmd`: Windows' own OpenSSH server without a `DefaultShell`. `PowerShell`: Windows PowerShell or PowerShell 7 as that server's `DefaultShell`.
- `SshHost`: one host's settings (stage P6); empty means not set. `daemon` is `ssh-host.NAME.daemon = yes` (decision 17, default no): haetty may start `haetty bridge` there.
- `SshHost::desktop` is `ssh-host.NAME.desktop = yes|no` (stage RD1, default no): the Hosts screen offers that host's desktop as a row (view only). It changes nothing by itself: no connection is made and nothing is captured until the person presses Enter on the row. `yes`, `true`, `1` and `no`, `false`, `0` parse; anything else is an error naming the key. File only, no panel entry.
- `SshHost::desktop_input` is `ssh-host.NAME.desktop-input = yes|no` (stage RD2, default no): whether this window may send keys and mouse to that host's desktop once the person arms a desk; `no` hides the arm chord for the host. Same parsing as `desktop`; the error names the key. File only, no panel entry.
- `Config::desktop_input` is `desktop-input = off|on` (stage RD2, default off): read by the daemon of this machine, never by a window, and set only by editing this file; `off` means no window may inject input here. Both switches must be on for input. File only, no panel entry, no command-line option.
- `Config` fields worth knowing: `window_padding_x`/`y` are logical pixels; `scrollback_limit` is bytes (`haetty_core::SessionConfig::scrollback_limit`); `clear_hint` is the percent of `context_window` (tokens) past which a worker's tab shows a dim `/clear`, 0 is off; `minimum_contrast` is 1-21 (Ghostty's `minimum-contrast`, 1 = off); `font_size` is points, 4-96; `font_family` `None` is the platform's defaults (`font.rs`); `update_check` looks for a newer release once a day (DESIGN.md §3.17), `update_url` empty is the GitHub repository, `update_keep` is how many older versions stay beside the active one and the rollback target; `selection_word_chars` end a word for a double click besides whitespace; `selection_esc` (`SelectionEsc`: `clear` default, `clear-and-send`) is what Esc does with a selection; `program_status` (`program-status = on`) makes new tabs answer OSC 7501's probe and mark an SSH tab from its program's record (docs/upstream/rex-program-status.md §4); `shell_integration` (`shell-integration = auto`) keeps the `claude` proxy first on `PATH` in zsh and bash tabs (DESIGN.md §13.8); `ide_integration` makes haetty Claude Code's editor in new tabs (DESIGN.md §13.9); `observe_new_tabs` (DESIGN.md §6.1), `observe_workers` (§8.1) and `token_status` (§8.3); `worker_command` is the orchestrator's worker command (§8.1); `merge_gate` (`merge-gate`, file only, empty by default) is the command `haetty merge` runs before it fast-forwards; `engine` is the terminal engine of new tabs (DESIGN.md §10.4); `restore_claude` (`restore-claude = resume`) and `restore_claude_args` (`restore-claude-args = saved`) resume the conversation and its arguments in a restored shell tab; `tab_max_width` (`tab-max-width`, columns, `tabwidth::MAX_LOW..=MAX_HIGH`, default `tabwidth::DEFAULT_MAX`) is the widest an automatic tab grows (design/24 §24.4), out of range in the file it is refused like `sidebar-width`, and `Win::tab_max` clamps it once more; `opencode` holds `opencode-events` (`off` default, `on`) and `opencode-port` (49374, 28894 on Windows), both file only, read by `haetty daemon` through `haetty_daemon::opencode::Provider` (`cli.rs`) every 5 s, and the events client runs only when `programs` is on too; the daemon also gets `programs` as its `ProgramsGate` (re-read at most every 2 s), so with `programs = off` it stores no program mark for Fleet, `haetty wait` or the list, whichever source reports; the daemon connects only to 127.0.0.1 and sends no password; `tailnet` holds `tailnet-listen`, `tailnet-port`, `tailnet-allow`; `theme` is a name or a path (`theme::find`); `colors` are the colour keys in the order given.
- `Group` order is the panel's order (DESIGN.md §2.4); `Updates` is first when a newer version is out, else last (`SettingsPanel::new`).
- `Kind`: `Bool` takes `true/yes/1`, `false/no/0`. `Number` is in `min..=max`; outside it the file's value is clamped (as Ghostty does) or rejected; `int` allows whole numbers only; `_` separators are allowed (`scrollback-limit`); `step` is the panel's left/right step. `Text` is non-empty unless `empty_ok`. `Font` is a family the system has (empty: the platform's). `Theme` is a name (built in or in the themes folder) or a path. `Color` is `#rrggbb`, `rrggbb` or an X11 name (empty: the theme's). `Repeat` may repeat (`palette`, `keybind`): file only, not in the panel.
- `When`: `Live` takes effect at once in every open tab; `NextStart` is read when the window is made.
- `Setting`: `default` is as the file writes it, "" when it comes from elsewhere (theme, platform); `default_note` is README's "Default" text when not just `default` in backticks; `doc` is README's and `--help`'s "Values" text (Markdown); `line` is the panel's one-line description; `panel` is false for keys that may repeat, the `window-padding` shorthand, and keys that change what Claude Code does (`saving-mode`, `worker-command`); `cli` means `--KEY` works on the command line too.
- `TAB_MAX_DEFAULT` is `tabwidth::DEFAULT_MAX` written as text at compile time, the `tab-max-width` row's `default`, so the table, README.md and `Config::default()` follow the constant.
- `DEFAULT_WORD_CHARS` is Ghostty's `selection-word-chars` without space and tab, which always end a word here.
- `Setting::check` is the one place kind and range are applied (clamps a clamping number); `Setting::check_strict` does not clamp and puts the range in the message (the panel's input). `Setting::range_text`, `Setting::shown_default` (README's "Default" cell), `fmt_num` (no `.0` on whole numbers), `is_cli_key`, `help_lines` (plain text: no backticks, links as their text).
- `Config::value` writes a key as the file would; "" for keys that come from elsewhere; `None` for keys that may repeat.
- `Config::resolve_theme`: the theme named (in `config_dir/themes` or built in), then the colour keys on top. An unknown or unreadable theme falls back to the default theme; the returned messages say what was skipped. A user file named like a built-in theme wins over it; a relative theme path is relative to the config directory.
- `Config::read_lines` skips one leading U+FEFF byte-order mark and returns one `Ignored` (line number, key, reason) per skipped line; `apply_file` returns the same as numbered messages, the form the log has. `ignored_hint` is the text for the window: the first line's number and key, never its value or the reason, and the number of others. The key is left out when it is longer than 40 bytes or has anything but `a-z`, digits, `.`, `-` and `_` (a pasted line that ends in `=` is no key). `newly_ignored` compares keys and reasons, not line numbers, so a line that only moved is not named again. A boolean is `true`/`yes`/`on`/`1` or `false`/`no`/`off`/`0` (`parse_bool`, also for `panel-view.NAME.hidden`); settings with their own list of words (`shell-integration = auto | off`) keep it, and `ssh-host.NAME.*` takes no `on` or `off`. Colour keys are checked at once and applied after the theme. It reads lines like `theme::lines` (`haetty_core::theme::lines`).
- `words_as_written`, `command_words`, `Config::worker_words`, `Config::merge_gate_words` and `Config::new_tab_words`: `worker-command`, `merge-gate` and `new-tab-program` are split at spaces and tabs; a part in double or single quotes keeps its spaces (quotes go; a backslash is a plain character, as in a Windows path). A quoted value as a whole (`"claude --model opus"`) is one program name, as a quoted path is (PW4, `546bcb3`), and such a worker cannot start; `worker_words_note` says so where the worker is started. For a setting whose quotes belong to its words, the line is taken as written (`worker-command`, `merge-gate` and `new-tab-program`; `worker-command = "C:\Program Files\nodejs\claude.cmd"` is one quoted word); a value in two pairs, as the settings writer writes one that starts and ends with a quote, loses the outer pair.
- `file_mtime` is `None` without a file. `reread` reads the file again with the command line's settings on top; key bindings are not re-read.
- `Orch` (`Config.orch`, stage OQ1, file only: not on the panel or the command line): `orch` (`off` default, `on`),
  `orch-active` (3, 1 to 64), `orch-open` (6, 1 to 256), `orch-per-hour` (12, 1 to 1000), `orch-max-attempts` (3, 1
  to 20), `orch-start-grace` (120 seconds, 10 to 3600) and `orch-resource.NAME` (0 to 64, one line per resource;
  `heavy` is 2 unless set, `ORCH_HEAVY`). `set_orch_resource` checks NAME with `haetty_orch::queue::check_name`.
  `limits_from_config` builds `haetty_orch::model::Limits` from them (no host limits in this stage); the CLI and the
  runner read the file again on every command, look and start; haetty never writes it.
- `CHILD_MARKERS` are the variables of a Claude Code session that mark it as a child of another or belong to the parent. haetty does not pass them on: a tab started from inside Claude Code would turn transcript saving off ("inherited CLAUDE_CODE_CHILD_SESSION marker") and could not be resumed. The names were read from a Claude Code session's environment on 2026-11-09 (values never printed). `CLAUDE_CODE_ENTRYPOINT`, `CLAUDE_CODE_EXECPATH` and `CLAUDE_EFFORT` are not child markers and are not in it. Test: `docs/history/2026-11-09-k2-child-markers.md`.
- `child_env`: the inherited variables without the child markers and without the terminal's own variables (`haetty_core::TERMINAL_ENV`; the daemon sets those, and an inherited `TERM` or `TMUX` would win over them), then `SAVING_ENV` when `saving` is on (the caller decides: a Claude Code program in saving mode). `PATH` (any case of the name on Windows) goes through `path_once`: an entry given again is dropped, the first stays in its place (Windows compares without ASCII case and a trailing `\`; Unix exactly). A user `PATH` that repeats the system one (Windows joins Machine;User) then reaches tabs once.
- `SAVING_ENV`: `BASH_MAX_OUTPUT_LENGTH` and `MAX_MCP_OUTPUT_TOKENS`, 12000 each; the values are from the G1 measurement (docs/tokens/README.md, "Saving mode"). `saving_env` replaces a value the environment already has.

Tests check:
- `SETTINGS` and the parser know the same keys; each default set through the parser gives `Config::default()`; `Config::value` writes back what `set` read; panel keys round-trip; the strict check does not clamp.
- README.md's table equals the generated one (the gate).
- `tab-max-width`: default, range 12–120 (refused outside it, in the file too, with the range in the strict message), round trip, and that a new value measures a row again while a title alone does not (`tabwidth::Memo`).
- S1 (stage PS): files of the shapes people have (every older key, quotes, comments, CRLF, `yes`/`0` booleans, `_` in bytes) are read as before; old refused values stay refused.
- `CCTERM_*` is not read (since K3b): `CCTERM_CONFIG_DIR` does not move the config file, `HAETTY_CONFIG_DIR` does.
- Themes: a file in `<config>/themes` by name (its bad line reported), by relative path, unknown falls back with a message; colour lines before `theme =` still override.
- A window started inside tmux does not give its tabs that terminal's variables (R2's candidate check: an SSH tab got `tmux-256color`).
- `sidebar-devices` (Bool, default true), `sidebar-devices-recent` (0–10, default 3: recent devices shown besides the favourites, 0 none) and `sidebar-devices-colors` (`grey` / `color`, default grey since the person's decision of 2026-12-29 (item 86): `devices::LOOK_GREY` or `LOOK`; field `sidebar_devices_grey`), stage DV1, all `Live`, in the panel's Sidebar group.
- `transfer-tool` (`transfer::ToolSetting`, `auto` / `rsync` / `scp`) and `transfer-parallel` (1–4, default 2) follow `sidebar-log` (stage DV2, Advanced group).
- `programs` (`off`/`on`, default `off`, group Claude, next start, panel and CLI): tabs running agy, OpenCode or Codex show their state. `programs_on()` reads the config file (for `haetty program-hook`). The README's setting table is generated from `SETTINGS` (`HAETTY_UPDATE_README=1 cargo test -p haetty-gui config_table`).
- `program-colour` (`off`/`dot`/`line`, default `off`, group Claude, live, panel and CLI): the colour mark at the left of each tab (`ProgramColour`, `Config.program_colour`); see `programcolour.rs`.
- `sidebar-fold-empty` (`off`/`on`, default `off`, group Sidebar, live, panel and CLI): `Config.sidebar_fold_empty`; with `on` the sidebar of a program tab with no model, mode, command, file or Git field folds, decided when the tab becomes active or the window opens only (`sidebar::Fold`).

### `crates/haetty-gui/src/config_edit.rs`

Writing one setting into the config file (the settings panel, DESIGN.md §3.16).

- Only the line of that key changes: comments, blank lines, line order, unknown keys and each line's end (LF or CRLF) stay. A key not in the file gets one line at the end (the file's first line end decides for new lines; a last line without an end gets one first). Going back to the default removes the key's lines; commented-out lines are not touched.
- When a key is in the file more than once, the parser uses the last line (`Config::set` overwrites), so that line is the one changed.
- `set_in_text` parses the result: when another key still decides the value (the `window-padding` shorthand after `window-padding-x`), a line at the end sets it; going back to the default then writes an explicit default line.
- `quoted`: a value is quoted when the parser would otherwise lose part of it (spaces at an end, quotes).
- The file is written to a temporary file in the same folder, synced, then renamed over it. A symbolic link stays a link: the file it points to is written. A read-only file is not written (one-line error for the panel). The file keeps its permissions. No temporary file is left.
- Before the first write of a run the file is copied to `config.bak`; an existing backup is never overwritten: the copy is `config.bak.YYYY-MM-DD` (then `-2`, `-3`, ...). No file yet: it is made on the first write, with no backup.
- Every write reads the file again first, so a change made elsewhere since the panel opened is kept and only this key changes (`Written::changed_outside`). `ConfigFile::changed` compares modification time and size.

Tests check: the table of line-preserving edits (comments, CRLF, mixed ends, duplicates, missing key, default, indented lines, quoting); a property test that untouched lines keep their bytes and order and the parser reads the new value back; backup naming, outside changes, links, read-only files.

### `crates/haetty-gui/src/connview.rs`

The Connections screen (stage P5, DESIGN.md §2.1): what Claude Code has connected for the active tab's project: MCP servers by scope, the numbers of skills, commands, subagents and plugins, the hook events (names only).

- Greys only. Nothing here edits a file: each row has Claude Code's own command, shown on the bottom line, and Enter runs it in a new tab.
- A server's state is "unknown" until the person checks it (`claude mcp get` / `list`).
- `Run::Claude` is Claude Code with these arguments in a new tab in the project's folder; `Run::Type` is a shell tab in the project's folder with the text typed and not run. `x` on a server arms removal (`armed`): Enter then removes it.

### `crates/haetty-gui/src/convos.rs`

The conversations of the session browser and of `haetty sessions` (stage P4): the transcript index (`haetty_cc::convo`, kept in haetty's state folder), the person's marks, and where each conversation is now (the daemon's sessions, this window's tabs, the orchestrator's tasks).

- `read_index` reads the saved index, brings it up to the transcripts and saves it again.
- `unintegrated_sessions`: live shell sessions that run a claude without the integration (Linux: in front; Windows: below the shell), as tabs without a window; for `haetty sessions`. Known limit: it sees sessions, not a window's tabs, so it cannot tell a tab made without the integration on purpose (`TabSpec.plain`) and may list a claude in one as `integration off` (since `bdf7efb4`); the window's own browser skips such tabs.
- `cli`: `haetty sessions [--json]` (Observe) lists every conversation of the transcripts with where it is now. A conversation open in a session that does not allow observing shows only its id and that it is open.

### `crates/haetty-gui/src/coord.rs`

Commands for a coordinating session (stage P2b): `haetty workers`, `haetty task new` and `haetty wait worker`. They read the task records and the daemon's session list; `task new` also makes a task and its worker session, which stays detached until the person opens it in the window (DESIGN.md §8.1).

- `task_session`: the session in the task's worktree, a running one first, then the newest.
- `Row::word` is the state word, `asks` while a permission question waits; `detached` is a running worker session that no window shows.
- `workers`: `haetty workers [--json]`, one line per task: id, state, session, title.
- `sessions(name)` is the daemon's session list as an Observe client (empty when no daemon runs);
  `sessions_if_running(name)` is the same with `None` when no daemon runs (the `orch` runner waits then).
- `WorkerWait`: waits until one task's (or, with `task: None`, any task's) state word changes or reaches one of `until`. `--host HOST` runs the wait on that machine (stage R7). `check` looks at the rows once; `seen` holds each task's word from the first look.
- `wait_worker` looks once a second and returns the line to print and the exit code: 0, 124 on timeout, 1 on an error.
- `NewTask::parent` is the session that made the task (`haetty handoff --to worktree`), else this process's tab when it has one; `host` makes it on that machine by its own haetty (stage R7).
- `worker_env`: this process's environment without a Claude Code parent's markers and without the `claude` proxy of the tab it runs in, so the worker is not a child of the coordinator.
- `task_new` makes the task (worktree, branch, record) and its worker session as the palette's "New task" does, but detached: no window changes; the person opens it from the sidebar's Workers or "Attach detached sessions". Never starts a daemon.
- `spec` makes a worker session as the GUI would (theme, scrollback, engine, integration, saving mode from the config), with the coordinating session for `haetty ask`, and whether workers start observable.
- `open_window` starts a new window of this executable that shows only session `sid`, which must be detached first (`haetty handoff --to new-window`): while a window of the set `last` runs it reserves the lowest free window id (`tabsets::reserve_window`), starts the window with it, and drops the reservation when the window does not start; while none runs it starts the window without an id (`HAETTY_ATTACH` only), so it stays outside the set and the next start still restores the set. `open_window_in(id, sid)` starts `haetty gui` as window `id` of the set (`HAETTY_WINDOW`, `WINDOW_ENV`, and `HAETTY_WINDOW_OWNER`, `OWNER_ENV`, this process's pid: the reserver, whose row the new window may claim) and, when given, attached to `sid` (`HAETTY_ATTACH`; without one the variable is removed, so the window does not inherit this process's); then it hands the reserved row to the new process's pid, so a window that dies before it claims its row reads as not running (and can be adopted) and a reserver that exits at once (the handoff command) leaves no gap in which the row looks free. The window's own start decides what that id opens (`tabsets::start`). `start_window` starts a process that outlives this one. On Windows a new process gets every inheritable handle of its parent, and the standard streams this process was started with are inheritable: left so, the window would hold the pipe a caller reads this command's output from (`$(haetty handoff --to new-window ...)`) and the caller would wait until the window closes.
- Windows: the stable install runs `...\Programs\haetty\current\haetty.exe`, where `current` is a junction that an update points at the next version while the old one still runs; a haetty started through it must name the junction (the path Windows keeps for the process's image file, as found at start), not the version folder.

Tests check: the environment of a new window (its id and owner, its session or none, no `HAETTY_SESSION_ID`; a window outside the set has neither id nor owner); the junction case above (a copy of the test program is run in a made-up install and the junction is re-pointed); the reader of `open_window`'s command does not wait for the window (a child process whose output the test reads starts a stand-in the way `open_window` does).

### `crates/haetty-gui/src/damage.rs`

Which rows changed between two snapshots.

- `dirty_rows`: per-row dirty flags for `next` relative to `prev`. Everything is dirty when there is no previous frame or the grid size or default colours changed. Rows holding the old or new cursor are dirty when the cursor moved or changed shape.
- `merge` ORs `more` into `acc` (frames merged before a redraw happens).

### `crates/haetty-gui/src/deskinput.rs`

The window's side of desktop input (stage RD2, design/29 sections 29.2 to 29.4; protected area, approved: the file is listed in `tools/protected-paths`). It is the only builder of the desktop input payloads of `haetty_desktop::input`: `only_this_file_builds_desktop_input_payloads` fails when another source file names `desktop::input`. The window feeds it only real key, IME, mouse and wheel events, never anything from the relay, the command line, the MCP server or a message. The window uses it through `app_desktop.rs`; `Out::message` turns one payload into its wire message.

- `DeskInput` is one desk's state: `Off`, `Asked` (the arm request is out, keys are not sent yet) and `On` (the daemon answered `Granted`). Every method returns the `Out` values to send, in order (`Out::Arm`, `Key`, `Pointer`, `Button`, `Wheel`); the window wraps them in the wire messages. `Context { enabled, focused }` says whether the viewer's `ssh-host.NAME.desktop-input` is yes and the pane has the focus.
- Arming: `Ctrl+Shift+I` (press, not a repeat; the physical I key or the letter) toggles. It does nothing and is not consumed when the setting is no or the pane is not focused. Arming sends `Out::Arm(on)` and waits for `answer(&InputState)`: `Granted` turns it on, `Waiting` marks that the machine waits for a consent, `Refused { reason }` disarms without sending anything and keeps `Refused(reason)` for the strip (`input off · REASON`). A grant that nobody asked for arms nothing.
- Disarming, always without re-arming: `focus_lost`, `tab_changed`, `pane_changed`, `setting_off`, the chord again and `tick` after 10 minutes (`IDLE`) without a sent key or a click (`input off · idle`) first release every held key and button (latest first) and then send `Arm(off)`; `link_changed` and a refusal send nothing because there is nothing to send to, or the daemon already released. The notice of the last disarm stays until the next arm.
- Keys: `key(ctx, event, claimed, now)` takes the window's `RawKey` and returns `Keyed { out, consumed }`. Not sent: the arm chord; anything `claimed` by the window's keymap or palette; the window's own chords (Ctrl+Shift with any key, Ctrl+Tab, Ctrl+PageUp/PageDown, Ctrl+Comma, Alt+1 to 9, Alt+Tab, Alt+Esc, Alt+F4, Ctrl+Alt+Delete); on Windows the Windows key and every chord with it. Plain Ctrl+letter chords are sent. The keysym is the named key's X keysym, else the first printable character of the key's text, else the unshifted character, else (with Ctrl, Alt or Super held) the key's US letter; a control character is never the keysym. `code` is the evdev scancode from `evdev(KeyCode)`, 0 when the key has none. A repeat is swallowed and sends nothing, because the display repeats a held key by itself; a release is sent only for a key that was sent, with the keysym of its press. A modifier that is held but was never sent (for example the Control still down after the arm chord) is sent as a synthetic left modifier before the next key and let go when it is no longer held. At most 64 keys are held. A dead key sends nothing.
- IME: `commit(text, now)` sends each committed character (at most 256 per call, control characters skipped) as a press and a release of its Unicode keysym with code 0; there is no preedit.
- Pointer: `Geometry { origin, area, picture }` is the pane's picture rectangle (`origin`, window pixels), the scaler's `area()` (offset and size of the drawn picture inside it) and the picture's size; `locate(x, y)` gives the remote pixel with the scaler's own table (`i * from / to`), so a click lands on the pixel the scaler painted there (tested against `Scaler::paint`). A position in the margin or outside is not sent and not clamped. `moved` coalesces to at most one position per 8 ms (125 a second) and the latest position waits for `tick`; a position equal to the last sent one is not repeated. A press first sends the pointer position and then the button (1 left, 2 middle, 3 right, 8 back, 9 forward; other buttons are ignored); a press in the margin is not sent and its release is not either; a release of a held button is sent wherever the pointer is.
- Wheel: `wheel` sends 1/120 notch units, positive up and right (winit's horizontal sign is flipped), keeping the fraction of finer steps (40 pixels are one notch), at most 16 notches per message, only over the picture.
- `Debug` prints the phase and the counts of held keys and buttons, never a key.

### `crates/haetty-gui/src/deskview.rs`

What a desktop tab or pane shows besides the picture (stage RD1, design/28): the title and status lines. Dim text on the background only: no accent, no animation.

- `DeskView::new(host)` starts `Opening`; the window sets `state` to `Consent`, `Showing` or `Closed(reason)` as the daemon reports. Control characters in the host name and the reason become spaces.
- `title()` is `HOST desktop`. `status()` is `opening the desktop of HOST`, `waiting for the screen-sharing consent on HOST`, `the desktop of HOST closed: REASON` (`closed` alone for an empty reason), and `None` while `Showing`.
- This file sends no input: with input on (stage RD2, `deskinput.rs`) `app_desktop.rs` takes the key before the view does. `key_pressed()` (the window calls it for a key that is neither its own nor sent to the machine) turns on the dim hint `view only · sends no keys or mouse to HOST` once and returns `true` the first time, when a redraw is needed; `reserved_rows()` is 1 while the hint is on, so the picture's rectangle is the body minus that last row.
- `draw(w, h, greys)` is the body: the status on row 0, the hint on row `h - 1`, everything else blank.

### `crates/haetty-gui/src/devices.rs`

The rules of the sidebar's Devices section (stage DV1, design/30 §30.2, §30.6), pure, no I/O.

- `DeviceState`: `Asks`, `Dropped`, `Connected`, `Online`, `Offline`, `Unknown`; `DeviceState::of(&Facts)` takes the first that holds in `ORDER` (a question there, a link or ssh tab lost after it was up, a link up or a live tab, Tailscale online, offline, nothing known).
- `LOOK` (state → glyph, `Tone`, word) is today's table: `●` red (palette 9, the permission `?`'s colour) for asks and dropped, green (palette 2) connected, normal grey online, dim offline and unknown. `LOOK_GREY` is DESIGN §2.2's grey-only variant: `●` normal connected, `●` palette 9 for asks only, `✗` normal dropped, `·` dim off. `sidebar-devices-colors` picks one; changing a colour or a word is a change of a table only. `Tone::Palette(Accent)` holds the palette index as an `Accent` (`P2`, `P9`: the ones the tables use, each drawn in its `Greys` colour by `sidebar_devices::tone`), so a table cannot name a colour the drawing would not show: another index (Greys also holds 1, 3 and 6) is a new variant and one arm of `tone`, which the compiler asks for.
- `Facts`: what is known of one device (`key` lower case and `hosts::short`, the `name` to connect, the shown `label`, live tabs, an up link and whether over the tailnet, questions, the dropped reason, Tailscale's online and last seen). `right` gives the right-hand texts, longest first: `2 tabs` (`· ts`), `asks · 1 tab`, `lost` or the stop reason, `online`, `offline · seen 12-24`, nothing for unknown.
- `select(&Input, table)`: the favourites in their order (always, known or not), then devices with a tab, a link or a question now (by label), then up to `recent_max` (at most `RECENT_MAX` 10) devices from the recent list of the last `RECENT_DAYS` (14), newest first; each device once.
- `fit(devices, room, folded)` (the space steps): `room` counts the gap and title rows; recent rows go from the end first, then rows that are neither favourites, connected nor asking; when favourites and connected rows still do not fit, `Fit::Title` (the title with `counts`: `5 · 2 connected · 1 asks`); below 2 rows `Fit::Nothing`. A folded section is `Fit::Title`. `fit_row`: the right-hand text goes (the shorter one first) before the name is cut with `…`.

### `crates/haetty-gui/src/devicestore.rs`

The state file `devices` (`haetty_proto::paths::state_dir()`, stage DV1): one favourite name per line in the person's order, and `recent NAME UNIX_SECONDS` lines (newest first, at most 20 kept). Names are stored as connected (trimmed, `user@` kept, so a device reached as `kim@dirac` is connected that way again) and compared by `devices::key` (lower case, without `user@`): one device is stored once; unknown lines and names with a space are skipped.

- `Store::toggle_by(name, same)` pins or unpins (true: pinned now): it unpins every stored name `same` accepts and pins `name` only when there was none, `note_recent` keeps one, the newest, time per device, `forget_old(now)` drops entries older than 14 days.
- `save_at` writes a temporary file beside it (`.tmpPID`) and renames it over the old one; `update_at(path, change)` reads the file afresh, applies the change and writes only when it says something changed, so two windows lose at most a change made at the same moment. Tests use `*_at` with a run directory only.

### `crates/haetty-gui/src/diffview.rs`

The diff view (DESIGN.md §3.13, §13.4), drawn over the tab's screen; the program keeps its size and keeps running. Hidden by default, never opens by itself.

- Three views, `m`/Tab cycles: the last edit Claude Code made in the active tab (before against after), that file against git `HEAD`, and the whole working tree against `HEAD` (untracked files included, so changes made by Bash show). The git views come from `gitview.rs`, with its limits.
- Side by side or stacked (removed lines above the added ones), by width: `DEFAULT_SPLIT_COLS` (100) is the width from which auto is side by side.
- Keys: `j`/`k`, Down/Up line; Space/PageDown and `b`/PageUp page; `g`/Home and `G`/End ends; `]`/`[` next and previous hunk; `n`/`p` next and previous file (the caller loads it); `v` layout; `m`/Tab next view; `r` reread; Esc or `q` closes.
- `DiffView::proposal`: an Edit or Write Claude Code proposes through the editor connection (DESIGN.md §13.9). Answered with `a` (`Key::Accept`) or `d` (`Key::Reject`); Esc keeps it waiting for Claude Code's own dialog.
- `Mode::Head` is one file, `Mode::Tree` the working tree. `DiffView::collect_time` is how long the git view took (`None` for the edit view).
- `draw` fills `area` of the grid and touches nothing outside it.
- `diff_rows` gives up on the exact diff after 500 ms on pathological inputs; 3 lines of context.
- `clean`: tabs as 4 spaces, no control characters.
- Views (stage DF3): `m` cycles last edit, this turn (`DiffView::turn`: the hooks' patches of the current turn, from `GetPatches`, with line numbers from their hunks; a note when the kept 64 may have lost the turn's first edits), vs HEAD, working tree and since base (`GitScope::Base`, only for a task's worker whose task has a base; skipped otherwise). In the working tree and since-base views a file the hooks did not report (Bash, a formatter, the person) has `· not seen by the hooks` on its file row (`mark_unseen`). `same_content` compares two views.
- Syntax colours (stage DF1): `set_syntax` (from `diff-syntax`, set by `App::recompose` with the layout) turns them on. `diff_rows` takes the file's path, picks `syntax::Lang::of` it and stores in each row the scanner state at the start of its old and new line (`line_states` over the whole text, once, when the view is built); `draw` scans only the rows it draws (`tint`, after the text is put): the colour of a span replaces the text's normal grey, the backgrounds, the line numbers and the `…` of a cut line stay. Off, or a file of no listed language: the cells are exactly those drawn without it.
- A change git sees that is only a mode or line-ending change shows "no text change".

### `crates/haetty-gui/src/dispatch.rs`

The rule that chooses a machine (stage AD, design/16 §16.4). Pure: no ssh, no clock, no file.

- `parse_spec` reads the value of `--host`: one host (`host_ok`, not `auto`/`any`), `any:A,B` (each name a host name without `:`; duplicates dropped) or `auto`. `pool` gives the list (`Some(Some(names))` for `any:`, `Some(None)` for `auto`); `chooses` says whether a value chooses.
- `Load` is the 1-minute load average, the CPUs and the available memory of a machine, each possibly unknown. `per_cpu_tenths` is load divided by CPUs rounded to one decimal (the shown number and the ranked number are the same); memory under 1 GiB (`MEM_FULL`) is "memory full".
- `choose` gets one `Candidate` for each name (`Probe::Excluded(reason)` or `Probe::Ready { workers, load }`, the host's `priority` and `max-workers`). A host with `workers >= max-workers` is excluded here ("max-workers N reached"). The rest are ranked by (workers, load class, load tenths, priority higher first, name): load class 0 is a known load, 1 is memory full, 2 is an unknown load (a machine that could not read its own), which ranks after every known one. The order of the input does not matter.
- `Decision::line` is the one line: `chose pauli: 1 worker, load 0.2; dirac: 3 workers, load 0.2; hpc1: not a dispatch host`, or `no host fits; ...` when nothing was chosen.

### `crates/haetty-gui/src/dispatchrun.rs`

Asking the candidates and starting on the chosen one (stage AD).

- `probe_command` is one remote command: the repository check of `hostrun::preflight_command` (version line, then `OK`/`NOGIT`/`NOREPO`/`NOCOMMIT`) and, only when `haetty --version` there is exactly this build (version and commit), `haetty fleet --json --self` (never a newer subcommand on an older haetty: it would open a window). `read_probe` turns the answer into `Probe`: ssh failure (exit 255: "ssh failed without a question (BatchMode)" and ssh's first line), version differs, git/repository/commit missing, or no load report.
- `real_runner` is `remote_install::ssh_batch`: `-oBatchMode=yes -oConnectTimeout=8`, killed after 24 s ("no answer in 24 s"); each output is read to at most 1 MiB (`MAX_READ`) and the rest drained, and the drain threads are waited for at most 2 s, so a hung or chatty remote cannot hold the command. The runner and the `ssh -G` step (`Resolve`) are injected everywhere else; in a unit test `ssh_with` and `real_resolve` panic, so no test can start ssh. Remote text in a reason goes through `dispatch::clean` (control characters to spaces, a length limit).
- `candidates`: a host without `ssh-host.NAME.daemon = yes` (or not a host name) and, for `auto`, a daemon host without `dispatch = yes` ("not a dispatch host") and a host with a "not now" mark are excluded without being contacted (a mark is shown as its text, "not a dispatch host" without "excluded"); the rest are probed one after another in the order given.
- `run` probes, judges the "not now" state of each probed host from its report (in memory and as an `Op`), chooses, and prints the line on standard error before it starts (`dry_run`: the line and `nothing was started (--dry-run)` on standard output, and nothing is written). With no fitting host: `haetty dispatch: no host fits; ...`, exit 1. Only after a start that answered 0 it adds the operations `Chose` (when run in a tab, `HAETTY_SESSION_ID`) and `Started` (the task id, `dispatchstate::task_of`). `finish` applies the operations to the freshly read file (`dispatchstate::apply_at`), never a whole old copy; when they were not saved (lock busy, write error) `dispatch` prints `dispatchstate::not_saved`'s line on standard error and exits 1. No queue, no retry; nothing runs later. `handoff --to new-window` with `any:`/`auto` is refused before any host is asked.
- `dispatch` (used by `hostrun::task_new` and `handoff`) reads the config and the state file around `run`.

### `crates/haetty-gui/src/dispatchstate.rs`

The small local file `dispatch.json` in the state folder (stage AD): `{"hosts":{NAME:{"pending":[{"task","at"}],"mark":{"task","at"}|null}},"choices":[{"at","session","text"}]}`.

- `pending`: tasks a dispatch started whose first sign of life was not seen yet (at most 32 for each host). `judge(host, seen, now)` takes each task's `Phase` (`dispatch::phase_of`: `Alive` once the session has a Claude session id, an attention, a report or was busy, even if it later ended or sat idle; `Silent` a running session that never showed any; `Ended` a session that ended without any; `Missing` no session in the list). `Alive` forgets the task; `Ended` marks the host at once; `Silent` marks it after 10 minutes (`NOT_NOW_MS`); `Missing` is forgotten only after a 60 s grace (`GRACE_MS`). The mark text is `not now (a worker did not start: tN)`. Called at each choice for a host it probed and from `judge_hosts` while the Fleet screen is open. Nothing else sets a mark and only `lift` clears it (`haetty hosts --dispatch-again HOST`, the palette entry).
- `choices`: the last 20 lines for the sidebar Log; `log_events(session)` makes them `LogEvent`s of kind `dispatch` for a local tab (`app_sidebar` merges them by time). No IPC.
- `cli` is `haetty hosts [--dispatch-again HOST]`: the daemon hosts with max-workers, priority and the mark; the second form lifts a mark. Changes are `Op`s (`Judged`, `Started`, `Chose`) applied by `update_at` to the file as it is when read under a lock file (`dispatch.lock`, created new, broken after 30 s; on Windows "access denied" while another writer deletes it counts as busy, as "exists" does, and is tried again: before, that commit was dropped, about 1 in 200 runs of the two-writer test under load), so a mark the person lifted meanwhile stays lifted. A damaged file is moved to `dispatch.json.bad` with one line (stderr for the command line, the log for the window) and the work goes on with an empty state.
- The lock (2026-12-29): `dispatch.lock` holds the holder's process id. A writer that finds it takes it over at once when that process has ended (`holder_ended`, `wait::pid_ended`, never its own id), and otherwise after 30 s as before. An empty file (an older haetty, or a holder still writing its id) and a live id wait for the 30 s rule; a reused id, now another live process, looks alive, so such a lock is freed by the 30 s rule too, never sooner. Older versions create and break the same file by their 30 s rule, so writers of both versions still exclude each other. A writer gives up after 150 tries of 20 ms.
- `change_at`/`apply_at` return `Saved` (`Yes`, `Unchanged`, `Busy`, `Failed(text)`); `update_at` and `commit_at` are their `Yes` as a bool. `not_saved` is the line for a write that did not happen: `haetty dispatch` (`dispatchrun::finish`) prints it on standard error after the run and exits 1 even when the run itself succeeded. `lift_note` is the window's hint for "dispatch to HOST is on again" (`Busy`: `HOST: the dispatch marks are busy, try again`, apart from `HOST: no mark to lift`); `hosts --dispatch-again HOST` says the lock is busy and exits 1.
- Tests: a lock left by an ended process is taken at once and the holder names itself in it, a live holder's and an empty lock wait (`Busy`, nothing written); the not-saved line and the window's notes.

### `crates/haetty-gui/src/emoji.rs`

Emoji presentation (UTS #51): whether a character is drawn as a colour emoji by default, and the variation selectors that override it.

- `of`: VS16 (U+FE0F) asks for emoji, VS15 (U+FE0E) for text, otherwise the first character's default (`Emoji_Presentation`). libghostty-vt keeps the selector in the cell text (`haetty-core` test `variation_selectors_stay_in_cell_text`).
- `EMOJI_PRESENTATION` holds the `Emoji_Presentation=Yes` ranges from Unicode 16.0 `emoji-data.txt` (289 entries merged into 80 ranges). It must stay sorted and disjoint (the binary search; a test checks).
- Tests: text by default for what Claude Code draws in its status line (U+23F8, U+26A0, U+2714, U+2713, U+25CF); emoji by default for U+231A, U+2705, U+274C, U+1F600, U+1FAE8.

### `crates/haetty-gui/src/fgproc.rs`

Whether a tab's shell has a Claude Code below it that runs without haetty's integration (stage PH, H1; Windows: stage WIO): a `claude` that runs without haetty's integration (the shell put another `claude` first on PATH, an absolute path, an alias) gets one sidebar line and the session browser's state `integration off`. On Linux the foreground program's command line also gives its kind (stage PH, H1; the kinds from the person's item 103, 2026-12-29). `ClaudeKind`: `Integrated` (its arguments start with `--settings` and a `settings-*.json` file in haetty's run folder: an integrated claude before its first report, no sidebar line, Claude's mark), `Bare(word)` (`haetty_cc::proxy::decide` would leave it bare: a subcommand of the proxy's list or a non-interactive flag; `--print=…` is shown as `--print`, never its prompt; a dim note, the shell tab's look), `Outside` (any other claude: the shell put another `claude` first on PATH, an absolute path, an alias; today's three lines and Claude's mark).

- `unintegrated_of(shells)`: one flag for each shell process id, in order. Linux: the shell's terminal foreground process group (`tpgid` in `/proc/PID/stat`) and that process's command line ("in front"). Windows: `fgwin` ("below the shell", see there). Other systems: never (no line). The user's shell files are never read.
- `tpgid`: the field after `tty_nr` (state ppid pgrp session tty_nr tpgid); the command name may hold spaces and parentheses, so fields are counted after the last `)`.
- `claude_args`: the command line is NUL-separated as `/proc/PID/cmdline`; Claude Code is a program named `claude` (the native build is a link named so) or a script of the npm package run under node; it gives the arguments after the program (or after the npm script), and `kind_of` reads them; `run_dir` is the daemon's own run folder (`Config::default_for_user`), and without it only the file name is checked.
- `claude_kind_in_foreground` is the kind of the shell's foreground claude (Linux); `kinds_of` gives one per shell (Linux: that; Windows: `fgwin`'s walk, which only finds a claude outside the proxy, so `Outside` or none; elsewhere none), and `unintegrated_of` is `Outside` only, what the session browser's `integration off` reads. `kind_word` is the word the window logs at debug level when a tab's kind changes (`tab ID: claude in front: integrated|bare|outside|none`, on Linux only: Windows' scan in `app_fg` logs nothing per tab): never the command's own words.
- Callers: the sidebar tick (Linux: the active shell tab every 2 s on the UI thread, a few `/proc` reads; Windows: `app_fg`), `convos::unintegrated_sessions` (`haetty sessions`, a process of its own, so it may wait for the snapshot).

### `crates/haetty-gui/src/fgwalk.rs`

The decision for Windows, pure and compiled on every platform (tests on Linux).

- `Proc`: pid, parent pid, start time (`None` when the process could not be opened), full image path, command line (only read for a `node`).
- `unintegrated_claude(procs, shell, proxy_dir, is_claude)`: the pid of the shallowest Claude Code below `shell`, or `None`. Walks down by parent pid, level by level, lowest pid first. A child that started before its parent is a recycled parent id and is left out with everything below it (both start times must be known to compare). A process whose image is in `proxy_dir` (haetty's own `claude.exe`, `<run folder>\bin`) is left out and nothing below it is looked at: the real claude it started is its child. `is_claude` is `settings::is_claude` on the image path; a `node` image counts when the first argument that is not a flag names `@anthropic-ai/claude-code` (`npm install -g @anthropic-ai/claude-code` does not). Paths compare case-insensitively with `/` as `\`.
- `below(links, roots)`: the descendants of the roots from (pid, parent pid) pairs, the roots left out, a ring of parent ids ends. The Win32 half uses it so only those processes are opened.

### `crates/haetty-gui/src/fgwin.rs`

The Win32 half (Windows only, cross-compiled on Linux, never run there). `unintegrated_of(shells)` takes a Toolhelp snapshot (`CreateToolhelp32Snapshot`, 16-25 ms for about 400 processes when measured in PW3), keeps the shells' descendants (`below`), and for those only: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION`, `GetProcessTimes` (start), `QueryFullProcessImageNameW` (image), and for a `node` image `NtQueryInformationProcess(ProcessCommandLineInformation)`, which the kernel answers without reading the other process's memory (the call `haetty-daemon`'s process list makes; Windows 8.1 and later). Every handle is closed by a guard on every path. A snapshot that fails gives `false` for every shell (shown as nothing). The proxy folder is the daemon's run folder's `bin` of this instance. A process that cannot be opened has no start time and no image, so it never counts. Not knowable: which process is in front; a descendant whose parent ended; a claude in another console window, in `wsl.exe` or over `ssh`; a claude of another haetty instance's proxy folder counts.

`image_of_pid(pid)` is the full path of a running process's program (the same `OpenProcess` and `QueryFullProcessImageNameW`), for `updater::older_daemon`. For a program started through an install's `current` junction Windows gives the path in the version folder, also after the junction has moved (a test starts one). `born_of_pid(pid)` is a process's creation time (`GetProcessTimes`), also for an ended process whose handle someone still holds, which is why `updater::is_running` asks `wait::pid_ended` as well.

### `crates/haetty-gui/src/font.rs`

Font discovery and per-character face resolution.

- Faces are found with `fontdb` (no fontconfig, `memmap` feature: the start-up scan maps each file instead of reading it into the heap) and memory-mapped once per file when used (`make_shared_face_data`), so a large CJK collection only costs the pages actually read.
- A character is looked up in the primary face for its style, then the primary regular face (synthetic bold/italic), then the fallback list (Hangul/CJK first, then symbols; real bold/italic faces of each fallback family are opened lazily on demand before falling back to that family's regular face with synthetic bold/italic), then, once per character, every other installed face (opened lazily; a face that has the glyph joins the fallback list under its family's regular face when available).
- `pick` chooses among candidates `(item, colour face, has the glyph)` in priority order. Text presentation takes the first monochrome face with the glyph and a colour (emoji) face only when no monochrome face has it (a colour glyph beats a missing one); emoji presentation is the reverse. It stops at the first preferred hit, so later candidates (the installed-font scan) are consumed only when needed.
- Synthetic bold is the outline emboldened by `px / 28` (`Painter::rasterize`) when no real bold face exists for the resolved family. Some outlines lose strokes instead: full-glyph collapse (Malgun Gothic: 드, 관, 프, 걸, 받 kept a tenth of their regular ink, 2026-12-23) or partial-Jamo collapse (소, 느, 폴, 줄, 말, 만, 내, 인, 키, 니, 거 erode one Jamo contour while thickening the rest, so total ink stays above regular). `embolden_collapsed` checks both total ink and 3×3-aligned lost stroke alpha (> 5 % of regular ink lost even allowing 1 px hinting shift) and falls back to drawing the regular mask twice, `round(px / 14)` (at least 1) pixels to the right (`double_strike`). Glyphs whose emboldening works are unchanged. Tests: `bold_fallback_uses_installed_bold_face_without_changing_regular`, `ibm_plex_primary_pairs_with_ibm_plex_sans_kr_when_installed`, and `synthetic_bold_never_has_less_ink_than_regular`.
- `Fonts::load`: a written `family` is tried first; if it is not installed (a warning is logged), the platform defaults (`PRIMARY_DEFAULTS`), else any monospaced face; real bold/italic faces of the same family are used when installed. Both platforms' lists start with IBM Plex Mono (stage FP, the person's Q14 of 2026-12-24), followed by the lists of before: Linux DejaVu Sans Mono, Noto Sans Mono, …; Windows Cascadia Mono, Consolas, …. `FALLBACK_DEFAULTS` starts with IBM Plex Sans KR for every glyph the primary face lacks (Hangul, and also ● ○ ≡ ★ ※ ①, CJK punctuation and fullwidth forms, which Plex Mono lacks), then the list of before. A machine without either Plex face gets exactly the faces and fingerprint of before. Family names match exactly and case-sensitively (fontdb compares `family == name`), so `IBM Plex Mono` is found and `ibm plex mono` is not, for `has_family` and a written family alike. `from_db` calls `from_lists(db, family, primary, fallback)`, which the tests call with other lists. `has_family`, `monospace_families` (sorted, each once; the settings panel's font list), `text_glyph` (false when no face, or only a colour one, draws `c`), `is_primary`, `resolve` (`None` when no installed face has the character).
- The startup log line names the chosen faces (primary, bold and italic availability, fallback list). Reference-frame tests keep it next to their images: other faces mean other pixels. `Fonts::memory` reports open faces, mapped files and lookup cache; mapped files count as file-backed, not anonymous, memory.
- Debian/Ubuntu fonts-noto-core 20201225 names a fallback "Noto Sans Symbols2", hence both spellings in the list.
- `Face::color`: the face has colour glyphs (CBDT, sbix, COLR or SVG table).
- Tests: the symbol U+23F8 with Noto Color Emoji before a symbol font takes the monochrome face for text presentation; no monochrome face means colour beats tofu; emoji presentation is colour first; a monochrome hit in the primary face ends the search.
- Tests of the Plex defaults (stage FP). They read the system's fonts and print why they skip when a family is not installed:
  - `plex_heads_both_default_lists` (no fonts needed): `PRIMARY_DEFAULTS[0]` is IBM Plex Mono and `FALLBACK_DEFAULTS[0]` IBM Plex Sans KR.
  - `plex_mono_is_the_default_when_installed`: with no written family the primary is IBM Plex Mono, its regular face the 400-weight `IBMPlexMono` (not the `Text` cut), with real bold and italic faces, and `⚙` still has a text face (design/04 §3.16's button glyph). It prints a skip and returns when Plex Mono is missing, when it is installed without a bold or italic face, and, before the `⚙` check, when no installed monochrome face has U+2699.
  - `without_plex_the_old_lists_apply`: with both Plex families removed from the database, the fingerprint equals that of the lists of before (`from_lists` with `PRIMARY_DEFAULTS[1..]` and `FALLBACK_DEFAULTS[1..]`) and names no Plex face.
  - `a_written_family_wins_over_plex`: an installed written family (the first installed one of the old primary list) is the primary although Plex Mono is installed; a family that is not installed gives IBM Plex Mono.
  - `hangul_comes_from_plex_sans_kr`: 한 resolves to IBM Plex Sans KR (bold: the same face, synthetic bold); with Sans KR removed, to the first face of the old fallback list that has it.

### `crates/haetty-gui/src/geom.rs`

Window pixels to grid cells.

- Padding is the minimum left/right and top/bottom in physical pixels. `balance` (Ghostty's `window-padding-balance`) spreads the space left after whole cells evenly on all sides; otherwise it goes to the right and bottom.
- `grid` is at least 1x1. `origin` is used by the renderer and input mapping both; a grid larger than the window (transient during resize) clamps at 0. `grid_px` may be negative or past the grid near the edges; `cell_at` clamps into the grid; `cell_origin` is for the IME cursor area.
- Tests: leftover pixels never make a partial cell; zero-sized windows give 1x1; balanced left/right and top/bottom differ by at most one pixel; mapping follows a balanced origin.

### `crates/haetty-gui/src/forward.rs`

The `ssh -L` helper (stage AR4, on the Hosts screen since stage AR4H, DESIGN §2 change approved 2026-12-21): `f` on a
host row of the Hosts screen (`hostview.rs`, `forwarding`) asks for `PORT` (the same port on the host itself:
`-L PORT:localhost:PORT`) or `LOCAL:HOST:REMOTE` in the keys line; the last row shows `Enter runs: ssh -L … NAME (in a new
tab)`; Enter returns `Key::Forward` and `app_hosts.rs` runs exactly that as a plain tab named by the line; Esc goes
back. `args` is the one source of both the line and the tab's arguments; besides `hosts::config_args` (only under
`HAETTY_SSH_CONFIG`, the tests'), haetty adds nothing. `parse` takes ports 1 to 65535 and a target of letters, digits,
`.`, `-`, `_` (no leading `-`); a host name that starts with `-` or holds white space is not offered. `hosts.rs` itself
still builds no `-L` (a source test), and its connections keep only `-t`.

### `crates/haetty-gui/src/gitrepos.rs`

The Git screen's git side (stage G1). `repos` makes one row for each repository top from the listed folders: a linked worktree (its `.git` a file whose `commondir` leads to another repository's `.git`) is listed under that repository, which is added when it is not listed itself; repositories are sorted by name, each followed by its worktrees; a `git-repos` folder that is not in a repository is returned apart (tab folders outside one are skipped). `status` runs `git status --porcelain=v2 --branch -z --no-renames --untracked-files=normal --ignore-submodules=all` and `parse_status` reads the branch (or `detached` and the short id), the upstream, ahead and behind, and the changed, unmerged and untracked counts. `log` runs `git log -n 200 --no-show-signature` with a format of unit- and record-separated fields (`parse_log`); a branch without commits is an empty log. Both go through `haetty_cc::gitview::run_git` (3 s, no prompt, no optional locks). `read_each` runs at most `AT_ONCE` (4) reads at a time. `parse_changes` and `changes` (`status --porcelain=v2 -z --untracked-files=all --no-renames --ignore-submodules=all`) give `Change { path, index, worktree }` (untracked is `?`/`?`; `u` lines keep their XY and count as not staged only; `staged()` and `not_staged()` say which group a file is in, so a file staged and changed again is in both). `stage_file` is `git add -- :(literal)PATH`; `unstage_file` is `git restore --staged -- :(literal)PATH`, or `git rm --cached -q --` when there is no commit yet; `stage_all` is `git add -A`; `unstage_all` is `git restore --staged -- .` (`git rm --cached -r -q -- .` without a commit). `commit` sends the message on stdin to `git commit -q -F -`; `amend` runs `git commit -q --amend --no-edit` when the subject is unchanged, else `--amend -F -` with `amend_message` (the new subject and the old message's body); both return the short id of HEAD. `head_message` is `git log -1 --format=%B`. Writes use `run_git` or `run_git_input` (10 s, commits 120 s). A test searches every crate's sources for the credential commands, variables and files of design/19 §19.4 (RULES #178).

Stage G5: `Key = (Option<String>, PathBuf)` (host, top) is the key of every map of the screen; `Repo` has `host` (`None` here) and `key()`. `Repo::remote(host, top, worktree_of)` builds a row from a daemon's `RepoRef`; the top stays the remote's own string, and `remote_name` takes its name by splitting on `/` and `\` on any window, so a Windows path on a Linux host and the reverse both show their last folder. A remote repository never goes through `repos`, `same` or `find_top`. The argument lists of the five reads are `haetty_cc::gitargs`. `read_at(at_once, …)` is `read_each` with a chosen number of threads.
Slow status (candidate G6A, merged 2026-12-29, `history/2026-12-26-g6a.md`): `status` times its `git status`; when it took `SLOW` (1 s) or more, it runs `git update-index -q --refresh` once (`REFRESH`, 3 s, its failure ignored, for example while another git holds `index.lock`) and returns the status it read. The screen's git runs with `GIT_OPTIONAL_LOCKS=0`, so a status never writes the refreshed stat data back; after files' times change without their content, every later status re-hashes them until something writes the index. The refresh is that write, and only on a slow read of a local repository (the daemon's `GetGit` of G5 never calls it). Test: `a_slow_status_refreshes_the_index_once_and_a_fast_one_writes_nothing` (a file with an old time is listed by `diff-files` after a fast status and not after a slow one; a real change stays listed).

### `crates/haetty-gui/src/gitscreen.rs`

The Git screen's model, keys and drawing (stage G1). `GitScreen` holds the repositories, their states and logs by top folder, the selection, the focus (repositories or log), the reserved note line and an open diff. `key` returns what the window must do (`Log`, `Commit`, `Tree`, `Tab`, `Refresh`, `Close`); in a diff it moves the `DiffView` itself (n/p jump between files, `v` changes the layout, Esc goes back). `set_diff` builds the `DiffView` from the collected files: a commit's view is labelled `commit ID` (`DiffView::set_label`) and its footer names only the keys that work here (`DiffView::set_keys`). `draw` uses the four greys only; below 72 columns it shows the focused column alone. `select_commit(id)` keeps the wanted commit until the selected repository's log is read (`set_log`), then selects it and focuses the log; a commit missing from the log, a failed log or the person moving to another repository drops the request. `tests::sample` and `tests::commit_sample` are the reference frames' scenes.

Stage G2 adds the third column mode, `Focus::Changes` (`c` in the repositories or the log; Tab cycles repositories, log, changes). `ChangeList` holds the file list read for one repository; `lines` makes the drawn lines (`Staged (N)`, `Not staged (N)`, each file as `  M path`, `?` for untracked, `U` for unmerged) and the arrows move over the file lines only. `set_changes` keeps the selection on the same path (same group first), else on the nearest row. `Key::Stage`/`Unstage` (Space), `StageAll` (`+`), `UnstageAll` (`-`) and `FileDiff` (Enter) are the window's work. A file's `DiffView` (`open_file_diff`, `Mode::Head`, header `[staged] PATH` or `[not staged] PATH`, keys `FILE_KEYS_STAGE`/`FILE_KEYS_UNSTAGE`) answers `s` (not staged) or `u` (staged) with `Key::Hunk(target, k)` for the hunk at the top (`DiffView::hunk_at_top`: the last hunk start at or above the scroll); a refusal goes on the note line and, because the diff covers the screen, into the diff's footer for one key (`DiffView::set_flash`). After a hunk is applied the view is replaced keeping the scroll (`keep_scroll`) or closed when the file has no change left in it. `c` in the changes column opens the commit line on the reserved note line (`commit message: TEXT▏ · Enter: commit · Esc: cancel`); `a` reads the HEAD message and opens the line with its subject (`amend message: …`); `Typing` holds the text, the original subject and `busy` (`committing…`, keys ignored). Nothing staged refuses a commit (`nothing staged`), no commit yet refuses an amend (`no commit to amend`). The log column draws each commit as the lane graph of `gitgraph` in the dim grey followed by the commit line; `set_log` computes the graph once when the log arrives and `clear_logs` drops both.

Branches and worktrees (stage G2). `b` and `w` open the Branches and Worktrees columns from any column (`Focus::Branches`, `Focus::Worktrees`; Tab keeps its three-step cycle, ← or Esc goes back to the repositories, `c` to the changes). `BranchList` and `WorktreeList` hold the rows read for one repository; `set_branches` and `set_worktrees` keep the selection by name or path. In the branches: Enter switches (`Key::Switch`; the current branch only sets the note "already on this branch"), `n` types a new name (`new branch: NAME▏ · Enter: create and switch · Esc: cancel`), `m` types a rename prefilled with the selected name (an unchanged name does nothing), and Shift+D on another branch asks on the note line `delete branch NAME? y: delete · other key: cancel` (`Ask`, `confirm`): `y` gives `Key::DeleteBranch`, any other key cancels; on the current branch it only sets a note. In the worktrees: Enter lists and selects the worktree (`adopt`: a listed one is selected, an unlisted one is inserted after its repository's rows, remembered in `extra` and read through `Key::Adopted`), `t` opens a tab there (`Key::Tab`), `n` types a branch name and shows the computed folder on the typing line (`new worktree branch: NAME▏ · Enter: add at PATH · Esc: cancel`, `worktree_target` over `gitrepos::worktree_path`), Shift+D on a linked worktree asks `remove worktree PATH? y: remove · other key: cancel`, and on the main one only sets a note. `Typed` says what the typing line is for (commit, amend, branch, rename, worktree). `Event::Did` carries the result of a write (the window logs `switched`, `branch created`, `branch renamed`, `branch deleted`, `worktree added`, `worktree removed` or `branch refused` / `worktree refused`, and the screen shows git's first error line as it is). `Event::Branches` and `Event::Worktrees` log `branches, N` and `worktrees, N` when their column is the open one; `Event::Repos` replaces the repository rows after a worktree write, keeping the selected one (`set_repos`), and the window reads the status of rows that have none. Every write is followed by the reads of the changes, the status, the log, the branches and the worktrees (`git_reload`). The keys lines are at most 116 characters. Nothing is forced: git's refusals (local changes that a switch would overwrite, a branch not fully merged, a dirty worktree) come back as they are.

Pull, push, merge, rebase and conflicts (stage G3, design/19 §19.8). `p` and Shift+P work from every column. `Key::Pull` makes the window ask `gitops::pull_args` (always `pull --ff-only`) and open a tab running `git` with them, the repository as its folder, `plain` and named after the command; the screen closes (`pull in a new tab; the screen closed`). `Key::Push` asks `gitops::push_plan`: a tracked branch opens the tab at once (`push in a new tab; the screen closed`), a branch without an upstream sets `Ask::Push` and the reserved line asks `push BRANCH to REMOTE and set it as upstream? y: push · other key: cancel` (log `push asked for an upstream`); `y` gives `Key::PushTab`. Every push goes through `safe_push_args`, which passes exactly `push REMOTE BRANCH:UPSTREAM` or `push -u REMOTE BRANCH`, with names that are not empty, do not start with `-` or `+` and hold no `:`, `+` or space: never a force flag, `--delete` or a `+` refspec. Neither command runs in the screen: the network is used only in the visible tab. In the branches, Shift+M asks `merge NAME into CURRENT? y: merge · other key: cancel` and Shift+R `rebase CURRENT onto NAME? y: rebase · other key: cancel` (a note instead when the branch is the current one, HEAD is detached or an operation is open already); `y` sets `working` (`merging…`/`rebasing…` on the reserved line, further operation keys answer `still working`) and gives `Key::Merge`/`Key::Rebase`, which run `gitops::merge`/`rebase` on a thread and send `Event::Ran` (with the generation, the repository and the `Outcome`) followed by `git_reload`; a stale generation is dropped but still clears the working line. `merge` and `rebase` refuse while an operation is open (`a merge or rebase is already open`); after a time limit `gitops::outcome` reports the files in conflict, or that the operation may still be open. `GitScreen::ran` turns the outcome into the note and the log word (`merged`, `rebased`, `merge refused`, `rebase refused`, `conflicts, N`; a conflict opens the Conflicts column). `ops` holds `gitops::in_progress` for each repository (`Event::Ops`, sent with every status read and every reload); a repository with an operation shows `merging · ` or `rebasing · ` before its branch in its row. `x` opens the Conflicts column (`Focus::Conflicts`, `ConflictList`; a note `no merge or rebase in progress` otherwise): the banner `merging: N file(s) in conflict` (or `rebasing: …`) and the files from `gitops::unmerged` (`Event::Unmerged`, sent by `git_reload` while an operation is open), each as `  U path`. Enter reads the file on a thread (`gitconflict::read`, `Event::Conflict`) and opens the `OpenConflict` (a `ConflictView` drawn over the whole screen like the diff); there `o`/`t` return `Key::Chose` and the window writes the file at once (`conflict_write`, log `conflict chosen`), `a` returns `Key::Resolve` (`conflict_resolve` over `gitconflict::mark_resolved`, log `conflict resolved` and back to the list, or the view's note and `conflict refused`), `e` returns `Key::Edit` and the window opens a tab in the repository running `$VISUAL`, else `$EDITOR`, else `vi` (`notepad` on Windows) on the file, resolved through `gitconflict::contained` and passed as one canonical argument (a symlink leading out of the repository is refused); the view closes (log `editor in a new tab`), and Enter on the file afterwards reads it again. `OpenConflict` keeps the text read from disk: `conflict_write` and `conflict_resolve` read the file again first (`gitconflict::disk_text`) and refuse with `the file changed: read again (Esc, Enter)` (log `conflict refused`) when it differs. `b` toggles the base text (`ours | theirs | base` in the header; a third column at 60 columns or more, a `base` block under each conflict below that; `base: none` for a region without one; the note `no base in this file (merge.conflictStyle diff3 writes one)` when no conflict has a base). Esc/q close the view. A file whose markers are out of order or unclosed does not open (`no conflict view: malformed conflict markers`). In the column, Shift+A asks `abort the merge? edits in the files in conflict are lost · y: abort · other key: cancel` (or the rebase) and `y` runs `gitops::abort` (`aborted`, `abort refused`); Shift+C runs `gitops::continue_op` when no file is left (`continued`, `continue refused`, or `conflicts, N` when a rebase stops again) and otherwise only sets `N file(s) still in conflict`. A finished or aborted operation takes the column away. The keys lines name every key within 116 columns (the repositories' line no longer names `r`, which still reads again).

Hubs (stage G4, design/19 §19.8). `H` (Shift+H) in the repository list (`Focus::Repos` only) opens the Hubs column (`Focus::Hubs`, `HubView`: the repository top, the hubs found, the one shown (`at`), the `Kind`, `HubItems` (`Reading`, `None`, `List`, `Failed(Fail)`), the selection and scroll) and returns `Key::Hubs(top)`. Nothing is read before it, `hub` is cleared when the selected repository changes, and the list is read only on `H`, `i`, `s` and `r`, never on a timer or on opening the screen. The banner row is `GitHub · pull requests · 3` (`GitLab · issues · 0`; `reading the remotes…` and `no hub remote` before any hub is known), with `· 1/2 remotes` when the repository has more than one hub remote; each row is `item_line`: `#12 title · author · branch`, `#12 draft · title · …` for a draft, no branch for an issue; greys only, the selected row in the strong grey with the `›` mark. The keys line is `HUB_KEYS` (`↑↓ · Enter: browser · C: checkout · n: new in a tab · i: pulls/issues · s: next remote · r: read again · ←: back`); the repositories' line is `Enter: log · c: changes · b: branches · w: trees · d: tree · f: fetch · p/P: pull/push · x: merge · t: tab · H: hubs` (`Esc` is no longer named there and still closes; both lines fit 116 columns). Keys (others do nothing): `↑↓`/`j`/`k`, page and home/end move; `←`, `h` and Esc go back to the list. Enter or `o` checks the item's link with `githubs::url_ok` against the shown hub and returns `Key::HubOpen(url)`; a link that fails sets the note (`not opened`, `the link is not on this hub`) and returns `Key::HubLog("hub, browser refused")`. Shift+C: on issues the note `issues cannot be checked out`; while an operation runs `still working`; on a repository with changes (its read status is dirty) the note `commit or stash your changes first` and `Key::HubLog("hub, checkout refused")`, before any question; else `Ask::Checkout(hub, number)` and the reserved line `check out pull request 9 into branch hub-pr-9? y: check out · other key: cancel` (`merge request` and `hub-mr-9` for GitLab); `y` sets `working` (`checking out…`) and returns `Key::HubCheckout(top, hub, number)`, any other key cancels. `n` returns `Key::HubNew(top, tool)` on pull and merge requests; on issues it only sets `new works on pull and merge requests`. `i` toggles pull or merge requests and issues and returns `Key::HubRead`; `s` goes to the next hub remote and wraps (`one hub remote` when there is one, `still reading` during the first read); `r` reads the shown list again (the remotes again when none was found). The reserved row's priority is typing, question, working, diff wait, note, then `hub_line`: `reading pull requests…`, `no GitHub or GitLab remote: nothing to list`, `no open issues`, or `githubs::fail_line` of the failure; none is a dialog and the rest of the screen works. `set_hubs` takes `Event::Hub` (the hubs, the one read, the kind, the result) only for the open column, repository and kind and returns the log line; `hub_done` takes `Event::HubDone` (the checkout's result: `checked out`, or the tool's line and `hub, checkout refused`); `hub_note` takes the opener's result (`opened in the browser`); `Key::HubLog(&'static str)` carries a fixed log line of the screen itself. Log lines (prefix `git screen: `, counts and fixed words only, never a repository, host, branch, title, author, number or link): `hub, pull requests, N`, `hub, merge requests, N`, `hub, issues, N`, `hub, no remote`, `hub, tool missing`, `hub, needs a login`, `hub, not read`, `hub, checkout asked`, `hub, checked out`, `hub, checkout refused`, `hub, opened in the browser`, `hub, browser refused`, `pull request in a new tab; the screen closed`, `merge request in a new tab; the screen closed`. `tests::hubs_sample` is the scene of the reference frame `git-hub` (three pull requests, one a draft, 120x14).

Remote repositories (stage G5). `HostRow { host, line, reading }` is one host header (`line` is the link's line when it is not `Up`); `set_hosts(rows, repos)` replaces the remote rows, keeps the selection by key and forgets the states, logs and graphs of repositories a host no longer lists. The list is the local repositories, then for each host (sorted by name) its header (`pauli · connected`, `· reading` while read, or the link's line) and its repositories, a worktree indented; a header is not selectable and the arrows walk over it. A remote row shows its state as a local one, and the folder on the host (as the host spells it) in the right header. `Key::Remote(host, top, go)` carries the reads and tabs to the window (`Go::Log`, `Changes`, `Branches`, `Worktrees`, `Tree`, `Commit`, `Fetch`, `Pull`, `Tab`); `remote_gate` answers first for a remote repository. Its keys line is `Enter: log · c: changes · b: branches · w: worktrees · d: tree · f: fetch · p: pull · t: tab there · Esc` (the other columns' lines list the same keys that work). A key that writes (space, `+`, `-`, `c`, `a` in the changes; Enter, `n`, `m`, `M`, `R`, `D` in the branches; `n`, `D` in the worktrees; `x`; `P`) sets the reserved line to `HOST: read only here · t: open a tab there` (`gitremote::read_only_note`, HOST is the host's short name, shown on the screen and never logged); Enter on a change shows `file diffs: use the working-tree diff`; Enter on a remote worktree does nothing and `t` there opens a tab in it. With the host's link down (`line` is set) the rows are dim, their state reads `as of …`, the right header adds `as of the last read`, and every key that needs the link (`c`, `b`, `w`, `d`, `f`, `p`, `t`, Enter on a commit) only shows the header's line. `remote_sample` and `remote_down_sample` are the scenes `git-remote` and `git-remote-down`; `forget_reads(hosts)` drops the reads of the hosts about to be read again and keeps those of a host that is down.

### `crates/haetty-gui/src/gitgraph.rs`

The commit graph of the log column (std only). `graph(commits)` returns one string per commit, all of the same width (two columns per lane, at most `MAX_LANES` (8) lanes, longer graphs cut with an ellipsis): `●` for a commit, `○` for a merge, `│` for a lane that goes on, `─┐`/`─┘` for a branch or merge joining a lane. A parent outside the page keeps its lane open. Nine unit tests cover the shapes.

### `crates/haetty-gui/src/gitstrip.rs`

The git strip (stage LY1, `design/25` §25.4): the narrow graph on the left of the window, or the graph with the short
id, subject and refs when the strip is 20 columns or wider. `git-strip = auto` turns it on (`off` by default: then
nothing in the window changes); the person's state is in the `ui` state file next to `sidebar` (`git-strip = hidden`,
`git-strip-width` = the narrow width 8..19, `git-strip-wide-width` = 20..60, `git-strip-select = wide`; only values that
differ from the defaults are written, so a person who never touches it keeps the same file). Ctrl+Shift+B shows or
hides it, Ctrl+Shift+[ selects the narrow width and Ctrl+Shift+] the wide one (both also show it); they are the
actions `git_strip`, `git_strip_narrow` and `git_strip_wide`, rebindable, in the palette, and with `git-strip = off`
they only show the hint "the git strip is off: git-strip = auto in the config turns it on". The width comes from
`outer_layout::strip_place` (the chat keeps 80 columns, two columns of panes 161; only while the sidebar is docked or
hidden by the person; after the diff dock), is the person's alone (a commit, a branch or tab output never changes it)
and changes the tab grids once per act: Ctrl+Shift+B, [ and ], a drag release, a window resize or a setting change.

- `Target` (the active tab's session, folder and whether it is remote), `Content` (`Commits { top, rows }`,
  `NotRepo`, `Remote`, `Failed`), `Read` (the answer of one read, with its generation) and `read(&Target)`: no
  repository is found by `gitview::find_top`, the log is `gitrepos::log(top)` (200 commits, read only, through the
  runner of the Git screen; no network, no write), a remote tab is `Remote` without a command. `app_strip.rs` runs it
  on a thread (`haetty-git-strip`) and receives `UserEvent::Strip`.
- `Reader` decides when to read. `follow` (a tab switch, a pane focus change, the tab's folder changing: seen on the
  active tab's snapshots) reads at once when the target differs from the last read one and never for the same one.
  `event` (the strip becoming visible, the tab's turn ending, i.e. `ClaudeInfo.busy` going false, and window focus)
  reads when the same target was read 10 s ago or more (`EVERY`); inside the 10 s it only remembers one read for the
  end of the limit (`due`, which `Win::strip_tick` offers to the event loop as a wake-up; it is set only by an event
  and cleared when the strip is hidden). Hidden strip: no read, no wait. A late answer of an older generation is
  dropped; the content is drawn only for the tab it was read for. No timer ever reads an idle strip.
- `draw(content, cols, rows, greys)` gives `rows` rows of `cols` cells, the last column the 1-cell `│` line in the
  sidebar separator's glyph and grey (`Greys::bar`). Lanes are `gitgraph::graph`'s, dim; `●` and `○` as the Git screen
  draws them, HEAD's (the first row) in the normal grey; lanes past the width are cut by `lane_cut` with a dim `…` in
  the last lane column (a graph of 8 lanes at 11 columns: 5 lanes, then `…`). Wide: the lanes (at most 12 columns and
  half the width), then the short id (dim), the subject (normal) and the refs as `[…]` (dim), cut with `…` at the line.
  No accent colour, no scrolling, nothing below the commits. `NotRepo`, `Remote` and `Failed` are one dim line
  (`not a repository`, `remote: not read here`, `git: could not read`) at the top.
- `commit_at(content, row)` is the repository and the commit id of a commit row. A click on a row calls
  `open_git_at(top, id)` (in `app_git.rs`): the Git screen opens with that repository selected and, through
  `GitScreen::select_commit`, that commit selected with the log focused, at once or when the log arrives.
- The strip's line is the drag handle: a press on it starts a drag (`Win::strip_press`), the pointer moves only an
  outline (`ui::StripDraw::outline`, a `┃` over the chat area), the release calls `StripWidths::drag_to` and one
  `relayout`. A press, a motion or a release that belongs to the strip is never a selection and never reaches the
  program; the wheel over it does nothing. Mouse reports to the program carry the program's own coordinates
  (`pane_px` subtracts the strip like the split panes' offset).
- Drawing: `ui::Compose.strip` puts the cells at `x = 0`; the single pane's screen, its cursor, the status row and
  every overlay of the tab (diff, agent record, Git, Fleet, Processes, sessions, hosts, connections, lessons,
  settings) are drawn from `x = strip width` and cover the chat area only, with the strip and the sidebar beside them;
  the tab bar keeps the full width.
- Tests: the reader (reads on a change only; events at most once in 10 s with the one waiting read; hiding cancels it;
  a late answer; the same answer again), the drawing (the one dim lines; a narrow cut with `…` and HEAD's grey; the
  wide row with id, subject and refs cut at the width; the smallest wide width), the click's repository, and `read` on a
  real fixture repository, a plain folder, an empty repository and a remote target. The frames `layout-strip-narrow`
  and `layout-strip-wide` (each also `-haetty-classic` and `-ibm-5153-cga-black`, `refstrip.rs`) draw the strip from a
  fixture repository made in the test run's folder with a fixed identity and fixed dates; `scripts/e2e/strip.sh` checks
  the resizes, the keys, the mouse coordinates and the drag.

### `crates/haetty-gui/src/app_strip.rs`

The window's side of the git strip (stage LY1; the model, reads and drawing are `gitstrip.rs`, the width rule
`outer_layout::strip_place`). `Win.strip` is the `gitstrip::StripState` (shown, the person's `StripWidths`, the drag
outline, whether a strip press is held, the `Reader`); `UiState` loads and saves it (`app.rs`). `strip_cols()` is 0
unless `git-strip = auto`; `strip_action` handles the three actions (a hint while `off`, else it changes the state,
saves the `ui` file and calls `relayout`); `strip_follow` (a tab switch, a pane focus change, the active tab's
snapshots), `strip_event` (turn end in `refresh`, window focus) and `strip_visible` (at the end of `relayout`) ask the
`Reader`; `strip_tick` is the one wake-up of a read held back by the 10 s limit; `strip_got` redraws only when the
content changed; `strip_draw` builds the `ui::StripDraw` for `recompose`; `strip_press` / `strip_motion` /
`strip_release` are the mouse (a press on a commit row opens `open_git_at`, a press on the line starts the drag, any
button's press in the strip is swallowed together with its release). A change of `git-strip` in the settings calls
`relayout` from `apply_config`.

### `crates/haetty-gui/src/app_panel.rs`

The window's side of the sidebar panel (stage LY2; design 25 §25.5). `Win.panel` is a `PanelState`: the view `Registry`
read from the person's config file (`load_registry`, again on every `apply_config`), the person's `panelview::Panel`
(view, height, fold; loaded from and saved to the `ui` file as `sidebar-panel-view`, `-rows` and `-fold`, written only
where they differ from the defaults), one `TabPanel` per tab (its `TabFold`, its `paneltail::Tail`, the signature of the
last read, the last `Snap`) and the drag of the split row. `panel_on()` is `sidebar-panel = on` and a docked sidebar.
`panel_decide` (first thing in `recompose`) makes the tab's first-frame fold decision once (`PanelState::decide`): a tab
whose Claude Code state names a local transcript waits for its first read, counting as folded meanwhile; every other tab
(a shell tab, a remote tab, no transcript yet) decides at once from what its view has (a remote tab is not empty: it
shows `remote: not shown`). Nothing else decides: data that arrives later only changes the folded title's count.
`sidebar_with_panel` is called by `sidebar_rows`: it splits the sidebar's rows with `panel_split` (the top gets
`h - n - 1` rows, then the split row, then the panel's `n` rows), draws the top with `sidebar::draw`, the panel with
`paneldraw::rows`, joins them with `paneldraw::assemble`, and with the sidebar focused (and only then) works out the one
selection over the top's hits followed by the panel's, draws the mirrored mark (a selected agent: its steps in the
strong grey; a selected step: its agent's row in the Agents section) and, while the split row is dragged, the outline
row. `panel_follow(force)` reads: from `panel_follow(false)` when the active tab's `ClaudeInfo` changes (its
`updated_ms`, `turns` or `busy`), `panel_follow(true)` on a tab switch, a tab closing, window focus, a config reload and
every change the person makes to the panel; it never runs on a timer. A read takes the tab's `Tail` to a thread
(`haetty-panel-read`), which reads at most `READ_CAP` new bytes (and the journal while the Workflow view is open and the
run has not ended) and sends `UserEvent::Panel(PanelRead)`; `panel_got` stores the `Snap`, starts the next read when the
file had more or a trigger came meanwhile, and redraws. Remote tabs never read. The person's acts are `panel_action`
(the actions; a hint while the setting is `off` or the sidebar is not docked), `panel_act` (one `PersonAction`, then
save, redraw and read), `panel_resize` (`+`/`-` with the sidebar focused), `panel_toggle` (a click or Enter on the
title), `panel_pick` (the palette's view list) and `panel_press` / `panel_motion` / `panel_release` (a press on the split
row starts the drag, an outline moves, one `Resize` on release; a click without a move changes nothing). Enter on a step
of the Workflow view opens the big graph (`open_graph`, `app_graph.rs`), on a step of another view it shows a hint. `goal_of` gives the goal line: the task title of a task worker's tab,
else the transcript's custom title or the Workflow's description, else the status line's `session_name`, else the AI
title, else the first prompt. The tests walk the first-frame fold, the waiting tab, a tab switch under each
`sidebar-panel-fold` value, that data arriving later never moves a fold, the saved state and the goal order.

Since stage LY4 the file views (`panel-view.NAME.file` of a Diagram or To-do view) read their file through
`paneltext::read` on a thread (`haetty-panel-file`, result `UserEvent::PanelFile`). `panel_text_trigger(Trigger)` is the
only way a read starts, and `paneltext::wants_read` is its pure rule: a trigger, a view that names a file and an unfolded
panel. The triggers are `Switch` (the view is switched to or unfolded, or the config's views changed; also the first time
a window shows a file view that has nothing yet), `Focus` (window focus, next to the config reload) and `Enter` (Enter
with the sidebar's selection on the panel's title row, `panel_reread`: it rereads instead of folding while the panel is
open). A read asked for while one runs sets a flag and runs once more when the first ends. There is no watcher and no
timer; `panel.sh` counts the log's `panel: view file read started` lines. The result sits in `PanelState.files` by view
name; the scroll position is `PanelState.scroll` in memory only (never saved; reset when the view is switched to).
`panel_wheel` scrolls three lines a notch with the pointer over the panel (the split row and below) of a file view, and
`panel_scrolls_at` lets Up/Down (and `k`/`j`) with the sidebar focused and the selection on the title scroll the text
(Up at the top moves the selection up as before). A click on the title still folds. The file's text is never logged.

Since stage LY5 `app_panel.rs` also holds the program's window side (`ProgState` in `PanelState.prog`): `panel_prog_sync`
(in `recompose`, after `panel_decide`) reads the `Facts` (`panel_prog_facts`: the running view against the registry and
the chosen view, `open` from `folded_in`, `placed` from `panel_prog_size`: the panel's rows minus the title row and its
columns minus three, at least `MIN_COLS`), applies the step (`panel_prog_start`, `panel_prog_stop`, the held command),
resizes the program's PTY to the panel body and sets its visibility. Visibility is also refreshed by `panel_prog_window`
on `Occluded`, `Resized` and `Focused` (it reads `is_minimized()` there, not per frame: a window `Occluded` event
reaches X11 and macOS, a minimise on Windows is a 0x0 resize, Wayland tells nothing). `panel_prog_got` stores a frame and, when nothing else on screen changed (no overlay, no drag, no ended or held
notice, the frame as large as the panel body), patches its cells straight into the composed snapshot
(`panel_prog_patch`: the same `paneldraw::program_cells` as the compose, rows marked dirty, one redraw; 0.1 to 0.3 ms
median against 1.2 ms for a whole `recompose`, measured); in every other case it calls `recompose`, which copies the frame into the
panel (`paneldraw::program`). The trace log has `panel event handled in N us (patched|composed)` for each. It also
stores the exit code (`ended`, the last screen dimmed); `panel_prog_enter` is Enter on the panel's title (`panel_reread` asks it first): it confirms the
view's command (the hash into `ProgState.confirmed`, saved in the `ui` file as `sidebar-panel-confirmed`), ends the old
run if there is one and starts a new one, for an unconfirmed command, an ended program, a held new command or a failed
start; with a running program the Enter folds as before. A failed start (`could not start · Enter to try again`) is not
retried by itself. `panel_prog_end(Situation)` is the window close (`WindowClosed`, the blocking end) and the quit
(`Quit`). The wheel over a program view's panel is taken in `panel_wheel` (before the chat's handling) and does
nothing. The log says `panel program started, view NAME, pid N` and `panel program ended, view NAME, pid N` (once per
run) and, at debug level, `panel program: N snapshots taken`; never the command line, never the program's output.

### `crates/haetty-gui/src/paneltail.rs`

The panel's transcript reader (stage LY2), no window. `Cursor` reads a file from a byte position, at most `cap` bytes per
call, sends only complete lines (a half line waits for its end; a line over 8 MiB is skipped to its end) and starts over
when the file got shorter. `Tail` owns one tab's `haetty_cc::workflow::Reader`, the transcript's cursor and the journal's:
`step(cap, journal)` reads the new transcript bytes, then (when asked, the transcript is done for now and the `Reader`
holds a validated run folder) the new bytes of `<run folder>/journal.jsonl`, and returns a `Snap` (the `Workflow`, the
to-do list and whether the run ended) with whether more is left. The journal is read until it was read to its end after
the run's end notification. Its tests use files in the test run folder: growing files and half lines, the cap, a file that
shrinks or disappears, an overlong line, and the real recorded Workflow run in `crates/haetty-cc/tests/data`.

### `crates/haetty-gui/src/paneldraw.rs`

The panel's rows (stage LY2), pure. `rows(&Spec, width, n, greys)` draws the title row (`▸ ` while folded, the view's title
in the strong grey, a dim count, a rule, the key hint) and the body, and returns the hits (`Hit::Panel` for the title,
`Hit::Step(id)` for a line). The Workflow body is the goal line and the steps in `Workflow::tree` order with their number,
`└`/`├` for a step that depends on the one above, `✓ ● ✗ ○ –`, a dim `after N` or `blocked by N, M` note, and a dim
`+ N more` when the rows run out; the To-do body is the flat list (`[x]` dim, `●` in progress, `[ ]`); a view with no data
says so in one dim line; a remote tab shows `remote: not shown`; the Program view (drawn also in a remote tab: it runs on this machine) copies the program's last frame (`Spec.prog`, `ProgDraw`: the snapshot, a notice and whether the screen is dimmed) into the body rows from column 2, each cell with the theme's colours where the program set none, the last row replaced by the notice (`run: CMD · Enter`, `config changed · Enter runs: CMD`, `ended (code N) · Enter to run again`, `could not start · Enter to try again`) in the dim grey, and with no frame yet the notice alone on the first body row. A Diagram view with a file draws the file's lines
verbatim in the normal grey (`Lines::verbatim`: cut at the panel's edge without an ellipsis, never wrapped, so box-drawing
art stays whole), a To-do view with a file draws `- [ ] text` normal, `- [x] text` dim and every other line as it is
(count `2 of 6` from the checkbox lines); both start at `Spec.scroll` (clamped), and say `reading the file`, the file's
problem (`paneltext::Problem::line`) or `the file is empty` in one dim line. A Diagram view without a file says
`panel-view.diagram.file = PATH names a file`. `count` is the title's count (`2 of 6`, `5 steps`
while folded, `none`, `remote`). `is_empty` is what the first-frame decision asks. `link_of` / `agent_of_step` give a
step's agent: an exact link always, an inferred one (equal titles) only while no step of the workflow has an exact one. A
selected line gets the `›` mark and the normal grey like the sidebar's rows. `assemble` appends the split row (`├` and `─`
in the sidebar's bar grey) and the panel's rows to the top's rows and moves the panel's hits down.

### `crates/haetty-gui/src/paneltext.rs`

The reader of a view's own file (stage LY4), no window. `read(path)` takes only a regular file, at most `CAP` (1 MiB, the
`open_text_file` cap) plus one byte, and gives `FileText::Lines` or one `Problem` (`Unreadable`, `TooBig`, `NotUtf8`),
each with its dim line (`Problem::line`). `lines` is the sanitiser: a leading byte order mark goes, lines split on `\n`
(a `\r\n` loses its `\r`), tabs expand to the next multiple of `TAB` (4) counting wide characters, and every control
character, every Unicode format character (`tasks::is_format`, the one list the task titles use) and U+2028/2029 becomes
U+FFFD; escape sequences are therefore shown as text and never interpreted, and nothing is a link. `wants_read` is the pure
trigger rule, `Trigger` the three triggers (`Switch`, `Focus`, `Enter`). `mark_of` / `count` read `- [ ]` and `- [x]`
lines for the To-do view (leading spaces allowed, `- [X]` too); `max_scroll` / `scrolled` keep a scroll between the top
and the last full page. The tests cover control and format characters, the byte order mark, tabs, the cap at exactly
1 MiB, a non-UTF-8 file, files on disk (also a folder and a missing file), the trigger rule, the checkbox lines and
scrolling.

### `crates/haetty-gui/src/workflowgraph.rs`

The big workflow graph (stage LY3, design 25 §25.5.2), pure. `plan(&Workflow, width)` puts every step in the column of its
dependency depth (a dependency that is not a step of the workflow is ignored; a cycle or a self-dependency never loops:
depths are capped and an edge that does not go forward is not drawn), gives every column the rows its items need (a step
sits next to its topmost parent, otherwise below the previous item; an edge that skips columns gets one dummy item per
column it crosses, drawn as a plain `─` row), cuts the titles to the column's text width and builds the edges: the first
gutter cell after a node's text is a stub of `─`, the vertical lane is one cell per gutter and its glyph comes from the
directions that meet there (`─ │ ┌ ┐ └ ┘ ┬ ┴ ├ ┤ ┼`). Nodes are plain text, `GLYPH TITLE` with a `›` in the cell before
it for the selection, no boxes. `draw` writes a title row (the goal, else `Workflow`), a dim key line, a blank row and the
graph from the scroll row on: edges in the dim grey, the running or failed steps in the normal grey, the other steps dim,
the selected step in the strong grey and bold. A step with an agent link gets a dim mark after its title: ` »` for an
exact link and ` ┄»` (dotted) for an inferred one, by the same rule as the sidebar's `paneldraw::link_of` (an inferred link
is shown only while no step has an exact one); the graph never draws an inferred link as fact. `step_move` gives the arrows
(up and down along the column, left to a step it waits for, right to a step that waits for it, else the nearest row of the
next column), `keep_visible` the scroll that keeps the selection on the screen, `start` the first running step. The tests
cover the depth columns, the exact text of the 1→2, 1→3, 2,3→4 shape and of a long edge, cut titles, scrolling, colours,
the link marks, the arrows, cycles and unknown dependencies.

### `crates/haetty-gui/src/app_graph.rs`

The graph overlay's window side (stage LY3). `Win.graph_view` is an `Option<GraphView>` (the selected step's id and the
scroll), registered in `over_terminal`, `overlay()` (`Overlay::Graph`, below the Git screen and the agent record), the
overlay match of `recompose` (it covers the chat area only: the same width as the other overlays, from the strip's
right edge to the sidebar) and the key chain. It is opened by `open_graph` from Enter (or a click) on a step of the Workflow
view with the sidebar focused and from the palette's `Workflow graph` (`workflow_graph`), and says why in a hint while
`sidebar-panel` is off or the sidebar is not docked. It reads nothing, ever: `graph_rows` draws from the `Snap` the panel
already holds (`panel_data`), every time. Keys: arrows and `hjkl` move the selection (the sidebar's selection follows it,
so the panel line gets the `›` mark and the linked agent row the strong grey: `graph_follow`), Enter opens the selected
step's agent record (`open_agent`; the record lies over the graph, and Esc on the record comes back to the graph; a step
without an agent gives a hint), Esc or `q` closes the graph, every other key is swallowed, and the wheel scrolls it
(`graph_wheel`). Selection with the mouse is the generic overlay selection of `app_select.rs`.

### `crates/haetty-gui/src/gitpatch.rs`

Staging one hunk (stage G2). `hunk_patch(path, before, after, k)` builds the patch of hunk `k` with `similar`'s unified diff (500 ms timeout, 3 lines of context, the same grouping as the `DiffView`'s hunks) over the LF-normalised texts, with the headers `diff --git a/P b/P`, `--- a/P`, `+++ b/P`. `texts` reads the two sides of a file: not staged is the index blob and the working file, staged is `HEAD` and the index blob (`haetty_cc::gitview::blob_text`, `worktree_text`; credential-like files are never read). `refusal` says why a hunk cannot be staged or unstaged and names the whole-file key: untracked, not in HEAD (for unstaging), deleted, a `\r` in the index or in the file, credential-like. A `\r` in the working file alone is no reason where git stores the file with LF anyway (`core.autocrlf` `true` or `input`, `text=auto`): `git_stores_lf` compares `git hash-object -w -- FILE`, which applies git's own conversion and, only with `-w`, `core.safecrlf`, with the hash of the LF text; only if both are the same is the LF patch applied. Binary, unreadable and too large files come back from `texts` as errors with the same advice. `apply_hunk` runs `git apply --cached --whitespace=nowarn -` (stage) or `git apply --cached -R --whitespace=nowarn -` (unstage) with the patch on stdin (`haetty_cc::gitview::run_git_input`, 10 s). `collected` makes the one-file `Collected` the view is built from. The tests use real temporary repositories: one of two hunks is staged and unstaged, a file without a final newline, the refusals, whole-file staging also before the first commit, and commit and amend.

### `crates/haetty-gui/src/gitops.rs`

The operations of the Git screen's stage G3 (design/19 §19.8): the git side of pull, push, merge and rebase, on top of `haetty_cc::gitview::run_git_env` (a deadline of 120 s, `GIT_EDITOR=true` and `GIT_MERGE_AUTOEDIT=no` for the commands that may want an editor). `in_progress` says whether a merge (`MERGE_HEAD`) or a rebase (`rebase-merge`, `rebase-apply`) is open, through `git rev-parse --git-path`. `push_plan` refuses a detached HEAD and a repository without remotes, gives `push REMOTE B:UPSTREAM` for a tracked branch and `push -u REMOTE B` otherwise (the only remote, else `origin`, else a refusal), and never builds a force flag or a `+` refspec; `pull_args` gives `pull --ff-only` for a branch with an upstream. `merge` and `rebase` return `Outcome::Done`, `Conflicts(n)` (the operation stays open) or `Refused(line)`, the line that `haetty_cc::gitview` picks from git's errors; `abort` runs `--abort`; `continue_op` refuses while files are unmerged. Nothing here runs the network: the screen opens `push` and `pull` in a visible tab.

### `crates/haetty-gui/src/gitconflict.rs`

The conflict view of stage G3. `parse` reads git's markers (seven characters, an optional `|||||||` base section, lines kept with their endings) into `Part`s (`Same` lines and `Conflict` regions with `ours`, `base`, `theirs` and a `choice`); `render` writes a chosen region as its side's lines and keeps the markers of an unchosen one, so an unchosen file comes back byte for byte. `read` and `write` use the working file and refuse a path that leaves the repository or looks like a credential file; `parse` refuses out-of-order, repeated, nested or unclosed markers (`malformed conflict markers`); `write` writes a hidden temporary file in the same folder, syncs it, copies the mode and renames it over the file; `mark_resolved` refuses while any of the four marker lines remains (`a conflict marker is left`) and otherwise runs `git add` on the literal path. `ConflictView` draws one header line, ours and theirs side by side (stacked on a narrow screen) with three lines of context around each region, the selected region marked, the choice shown in the region's header row, and the keys line or a note; greys only. `key` returns `ConflictKey`: `]`/`[` select, `o`/`t` choose (`Chose`), `a` `Resolve`, `e` `Edit`, `b` base, `j`/`k`/space/pageup/`g`/`G` scroll, Esc/`q` `Close`.

### `crates/haetty-gui/src/githubs.rs`

The hubs of the Git screen's stage G4 (design/19 §19.2, §19.8): pull requests, merge requests and issues of a repository's GitHub or GitLab remote through the installed `gh` and `glab`, never an API from haetty. Types: `Tool` (`Gh`, `Glab`; `program` is `gh`/`glab`, `hub` is `GitHub`/`GitLab`, `kind_word` is `pull requests`, `merge requests` or `issues`), `Kind` (`Pulls`, `Issues`), `Hub { tool, host, path }` (`repo_arg` is always `HOST/PATH`, for github.com too; `hostname` is the host without a port), `Item { number, title, author, branch, draft, updated, url }`, `Fail` (`Missing`, `Login`, `Timeout(tool, seconds)`, `Refused(line)`) and `Tools { gh, glab }` (program paths; `Default` resolves `gh` and `glab` by `PATH`, tests pass absolute fakes, so no test changes the process environment).

- `remotes(top)` runs `git remote -v` through `haetty_cc::gitview::run_git` (3 s; git applies `insteadOf`) and `parse_remote_urls` keeps each fetch URL once. Userinfo is cut before anything is stored: for `scheme://` URLs after the last `@` of the part before the first `/`, for the scp form at the last `@` before the first `/`, so a password never reaches a field, a log or the screen.
- `detect(urls, github_hosts, gitlab_hosts)` gives the hubs in remote order, without duplicates (same tool, host and path, the path compared without case). Accepted: `https://` and `http://` (a port is kept, so `HOST:PORT/PATH` is the `-R` argument), `ssh://[user@]host[:port]/path` (the port is dropped) and scp-like `[user@]host:path`; the host is lower-cased, the path has no leading or trailing `/` and no `.git`; `ssh.github.com` is `github.com`. github.com goes to `Gh`, gitlab.com to `Glab`, any other host only when it is in the matching list (the settings `git-github-hosts`, `git-gitlab-hosts`); anything else is no hub. GitLab paths keep every segment (`group/sub/proj`). The settings exist because gh's and glab's own host files (`hosts.yml` and glab's configuration) are never read (design/19 §19.4, RULES #178); asking the tool instead (`gh repo view` per remote host) would be a network call per remote that can prompt.
- `list_args(hub, kind)`: `gh pr list -R REPO --state open --limit 30 --json number,title,author,headRefName,isDraft,updatedAt,url`, `gh issue list -R REPO --state open --limit 30 --json number,title,author,updatedAt,url`, `glab mr list -R REPO --per-page 30 --output json`, `glab issue list -R REPO --per-page 30 --output json`. `checkout_args(hub, n)`: `pr checkout N --branch hub-pr-N -R REPO` or `mr checkout N --branch hub-mr-N -R REPO` (`checkout_branch`), never a force flag; the branch name is fixed, so no title or branch of the hub reaches an argument. `create_args(tool)`: `pr create` or `mr create`, run by the window in a tab, without `-R`. No builder returns an argument equal to `auth` (a test).
- `read_env()` is added to the inherited environment of every run: `GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`, `GH_PROMPT_DISABLED=1`, `GH_SPINNER_DISABLED=1`, `GH_NO_UPDATE_NOTIFIER=1`, `GH_NO_EXTENSION_UPDATE_NOTIFIER=1`, `NO_COLOR=1`, `CLICOLOR=0`, `GLAB_NO_PROMPT=1` (glab's prompt switch; `NO_PROMPT` is deprecated there) and `GLAB_CHECK_UPDATE=false`. `CLEARED_ENV` is removed from it: `GH_HOST`, `GH_REPO`, `GITLAB_HOST`, `GL_HOST`, `GITLAB_URI`, which would send a call to another host or repository than the `-R` argument names. Nothing else is set and no token variable is touched.
- `parse_list(tool, kind, text)` reads the tool's JSON with `haetty_cc::json::Json`: `number`/`iid`, `title`, `author.login`/`author.username`, `headRefName`/`source_branch` and `isDraft`/`draft` (pull and merge requests only), `updatedAt`/`updated_at`, `url`/`web_url`. A missing optional field is empty; an item without a whole number or without a link is dropped; control characters in a title or author become spaces; a top level that is not an array is `unexpected answer`.
- `classify(tool, code, line)`: `Login` for gh's exit code 4 or a line with a real authentication text (a `401` word, `HTTP 401`, `401 unauthorized`, `authentication required`, `gh auth login`, `glab auth login`, `not logged`), so a title or path holding `401` inside a word is not mistaken for one; an empty line is `` `TOOL` failed ``; a `404` word with `not found` keeps the line and adds `(or it needs a login: run `TOOL auth login` in a tab)`, which names the tool (a private project answers 404 without a login); anything else is `Refused(line)`.
- `list` and `checkout` run the tool in the repository top with a null stdin, in a process group of their own on Unix (on Windows through `hosts::without_console_window`, so no console flashes), with the two environment sets above, stdout read on a thread (cap 2 MiB for a list; thrown away for a checkout) and stderr on another that keeps the last 4 KiB. A list has 20 s, a checkout 60 s; passing the limit or the cap ends the tool and what it started (`Fail::Timeout`, whose text names the limit: `gh did not answer in 20 s`). `Tree` is that set, taken right after the start: on Unix the process group, ended by `kill -s KILL -- -PID` (`Tree::end`'s `kill` is Unix only and named in that test's list); on Windows a job object the tool is put into (`AssignProcessToJobObject`), ended by `TerminateJobObject`, so a `git` that a timed-out `gh pr checkout` started does not go on in the working tree. The job has no kill-on-close limit and is only closed when the tool ends in time, so what such a tool leaves running stays, as on Unix. A program the tool starts before it is in the job (the moment between the start and the assignment; the toolchain's `std` gives no way to start it suspended and resume it) is outside it, and when the job cannot be made or joined only the tool itself is ended, as before. A program that is not found is `Missing`; a non-zero exit is `classify` over `failure_line`, which skips blank lines, a lone `ERROR` line and lines that start with `{`, then picks the last stderr line that starts with an error word (`error`, `fatal:`, `failed`, `could not`) and else the last line that is not progress noise (`From `, `remote:`, ` * `, ` + `, ` - `), so a checkout's `From URL` line is never the answer.
- `url_ok(url, hub)` accepts only `https://` or `http://` without control characters whose host (userinfo and port dropped, lower case) is the hub's own host: `not opened` for anything else, `the link is not on this hub` for another host.
- `missing_line`, `login_line` and `fail_line` are the reserved-line texts (`` `glab` is not installed: GitLab merge requests are not shown ``, `` `gh` needs a login: run `gh auth login` in a tab ``). The login text is display text; no `auth` command is built or run.
- haetty runs no `gh pr view`, `gh issue view`, `glab mr view` or `glab issue view`: G4 has no detail pane, and the browser opens the list's own link (`--web` is not used).

Tests (all in the file): URL forms (https, http, ssh with and without a port, scp-like, uppercase host, `.git`, trailing `/`, nested GitLab groups, `ssh.github.com`, unknown host, a host from the setting lists, duplicates, both hubs, a password in no field), `repo_arg`, every builder's exact vector with no `auth` and no force flag, `read_env` without a token-like name, `parse_list` over canned JSON of the four lists, `classify`, `fail_line`, `url_ok`; on Unix, fake `gh` scripts under `HAETTY_TEST_TMP` (mode 755) that record their arguments, folder and environment: a list returns the items and runs the exact arguments in the repository, exit 4 is `Login`, a sleep past a shortened deadline is `Timeout` and the process group is gone, a missing program is `Missing`, output over the cap is `Timeout`, a checkout runs in `top` and its failure keeps the chosen line; on Windows (`mod trees`), a fake `gh.exe` (`haetty_testkit::fake::named`) whose PowerShell writes its process id and sleeps: after a checkout past a shortened deadline, and after a list ended for output over the cap, that PowerShell has ended (one still running is stopped by its id), and a helper that a fake started with `Start-Process` before it answered `[]` in time is still running after the list (it is then stopped by its id); `remotes` over a temporary repository with three remotes (no network).

### `crates/haetty-gui/src/gitremote.rs`

The Git screen's reads through a remote machine's daemon (stage G5, design/19 §19.6; the daemon's side is `haetty-daemon`'s `gitq.rs`). No new setting: the remote repositories are those the person listed on that machine in `git-repos` and `mcp-task-repos`, its task repositories and its live sessions' folders.

- `ask(client, dir, op)` sends `Query::GetGit` and waits at most `REMOTE_WAIT` (8 s) with `Client::ask`, which keeps the answer out of the window's general answer handler. `Answer::Git`'s `result` is returned as it is; `Answer::Refused` gives its `why` (`not a listed repository`, `needs the control role`, `busy`); a timeout gives `no answer` and a closed link `connection lost`. `bulk_ask` adds a 3 ms yield after each question so the reads of a host do not fill its two workers.
- The reads are `repos`, `status`, `log`, `changes`, `branches`, `worktrees`, `tree_diff` and `commit_diff`; each turns the raw `Text` through the parsers the local screen uses (`gitrepos::parse_status`, `parse_log`, `parse_changes`, `parse_branches`, `parse_worktrees`) and `Files` is the same `Collected` as the local diffs. The `*_of` functions take a reply, so tests need no client.
- `read_host` is the reading order of one host, on one thread, one question at a time: the repository list (`order` removes duplicates and puts each worktree under its main, sorted by name), then the state of each repository, the selected one first, at most `STATUS_CAP` (50) in one read; a repository past the cap shows no state until it is selected or `r` reads again. A `no answer` or `connection lost` ends the host's read, and a read stops when `current()` says the link is no longer the one it started with (`publish_links`, `is_current`: a window-wide list of the hosts that are `Up` and their link generation). It reports through `Got::Repos`, `Got::Status` and `Got::Done(refused)`; the count of refused or failed questions is the only thing logged.
- Link down: no question is sent to a host whose link is not `Up`; its rows stay as last read (`as of`), and when the link is up again the window reads that host once (see `app_git.rs`).
- `FETCH_COMMAND` (`git fetch --all --prune`) and `PULL_COMMAND` (`git pull --ff-only`) are fixed words run in a tab on that machine through `Win::open_remote_in`, never by a daemon; push is not offered. `read_only_note(host)` and `FILE_DIFF_NOTE` are the two notes.
- Per-file diffs of a change (staged or not) are not read through the daemon; Enter on a change shows the note.
- Risks kept in the record: the daemon trusts the folder a session reports with OSC 7; `git status` may still run a repository's clean or smudge filters; the host's repository list and the states can be as old as the daemon's caches (5 s for worktrees, 2 s for session folders); more than 50 repositories on one host show a state for 50 only.

### `crates/haetty-gui/src/gitview.rs`

Test helpers over `haetty_cc::gitview`: `tests::repo` makes a repository in a fresh test folder (`git` with no user or system config; `None` when git is not installed). The timing test of the tree view on a large change is run by hand:

```text
cargo test -p haetty-gui --bin haetty gitview -- --ignored --nocapture
```

### `crates/haetty-gui/src/help.rs`

Help texts and shell completions, from one table of subcommands and the settings table (`crate::config::SETTINGS`): `haetty --help`, `haetty SUBCOMMAND --help` and `haetty completions bash|zsh|fish|powershell` say the same things. No dependency: the scripts are plain text.

- `Sub` is a subcommand: usage line, one line about it, options. `GUI_OPTIONS` are the window's own options (`haetty [gui] ...`) besides the settings.
- `RESERVED` names end with an error (see `main.rs`). `sub_help("gui")` gives the main help.
- `orch` (stage OQ1): its usage line is `orchcli::USAGE_LINE`; its actions (`add`, `list`, ...) are option rows,
  as `mcp`'s `install` is, so completions offer them. Its `--brief FILE` row says the brief is read at add or edit
  and stored with the item, as `orchcli.rs` does. `approve qN --seen V` and the `--seen V` row say that the
  approval holds for the version `show` printed (waiting item 56).
- Completion words: `top_words` (no subcommand given: subcommands, the window's options, every setting as `--KEY`), `gui_words`, `sub_words`; `words` takes the option words of a list (`--since CURSOR` gives `--since`; `--follow, -f` gives both).
- `transfer` (stage DV2) has its own entry; completions list its options.

### `crates/haetty-gui/src/hostrun.rs`

Work sent to another machine from the command line (stage R7, design/14 §14.10): `haetty task new --host`, `haetty handoff --host` and `haetty wait worker --host` run the remote's own `haetty` over the person's own ssh (`hosts::config_args`, no `-o`, no forwarding).

- The brief and the summary go on standard input, never as a path; every value a remote shell reads is quoted here (`quote`, `path_word`: `~` and `~/rest` mean the remote's home; `host_ok`: never an option, never anything a shell reads).
- Only on a host with `ssh-host.NAME.daemon = yes` (`allowed`; also refused when its ssh config sets a `RemoteCommand`), only when its haetty is this one's version and commit (`version_refusal` names both and the way out, design/14 §14.8), and only when its repository has the base commit: otherwise nothing is made and the line says what is missing (`missing_text`).
- haetty never pushes, copies a repository or changes a remote's branches; the fetch command it prints (`fetch_command`, `ssh HOST 'git -C PATH fetch origin'`) is the person's to run (decision 12). Titles, briefs and command lines are never logged.
- `preflight_command` prints the remote `--version` (first line) and then whether `repo` is a repository with `base`'s commit: `OK`, `NOGIT`, `NOREPO` or `NOCOMMIT`. `read_preflight` reads that output.
- `remote_haetty`: the haetty a remote install links, else the one on `PATH`, without a display (as the bridge's command; `remote::remote_bridge`). `task_words` passes the brief as `-`.
- `relay`: the remote command's answer as this process answers; ssh's own failure (exit 255) names the host.
- `--host any:A,B` and `--host auto` (stage AD) go to `dispatchrun::dispatch`; the chosen host then gets the same `task_new_on`/`handoff_on` with its repository check already done by the probe. `--dry-run` needs one of them.
- `handoff`: `haetty handoff --summary - ...` on the host; the summary is kept there as `<state>/handoffs/<task>.md`.
- `wait_worker`: the remote's own wait over ssh, started again after each drop (ssh's exit 255) until `timeout` ends; the exit code and line are the remote's. A state is reported only when the remote read it; a wait for a change starts over after a drop (what changed meanwhile is not claimed).

### `crates/haetty-gui/src/hosts.rs`

Hosts for SSH tabs (stage P6, DESIGN.md §2.1): the hosts named in `~/.ssh/config` (its `Include`s followed, wildcard and negated patterns left out, each one's values from `ssh -G`) and the devices of `tailscale status --json` (only when `tailscale` is installed), merged into one list.

- haetty has no SSH of its own: a connection is the system's `ssh` in a tab. Nothing here writes a file, handles a key or a password, turns on agent forwarding or forwards a port; `tailscale` is only asked for its status. `ssh_args` never adds `-A`, `-L`, `-R`, `-D` or an `-o` of haetty's own.
- `LOST` is 255, the exit code `ssh` ends with when the connection failed or dropped (ssh(1), "EXIT STATUS"); `lost` tests a tab's program for it. `LOST_LINE` is the dim hint over the bottom row (DESIGN.md §2.1).
- `HAETTY_SSH_CONFIG` names a config file: every `ssh` haetty starts then gets `-F FILE` (`config_args`; tests, so the person's `~/.ssh` is never read). Empty otherwise.
- `config_path`: `HAETTY_SSH_CONFIG`, else `~/.ssh/config`, with the `~` of the `ssh` on `PATH`. On Windows: the profile folder (`USERPROFILE`) for Windows' own `ssh.exe`, which takes it from the account whatever `HOME` says; `HOME`, then `HOMEDRIVE` with `HOMEPATH`, then `USERPROFILE` for an `ssh.exe` of Git for Windows, MSYS2 or Cygwin.
- `config_hosts`: `Host` names in order, each once; patterns (`*`, `?`, `!name`) and `Match` blocks name no host.
- `Resolved` is what `ssh -G` printed (one `keyword value` per line, lower-case keywords). `remote_command` set means the config has a `RemoteCommand`: haetty then adds no command of its own (ssh refuses both).
- `without_console_window` (Windows): a console program that a windowed program (the release `haetty.exe`) starts gets a console of its own, and with it a window, so `c` starts with `CREATE_NO_WINDOW` when this process has no console window (returns true then). Not `DETACHED_PROCESS`: a console program such a child starts in turn (ssh's `ProxyCommand` or `ProxyJump`, which Win32-OpenSSH starts without a flag) would get a window again, where it shares the windowless console. A question of ssh's (a passphrase) waits there for an answer nobody can give: a caller that connects gives up after a time.
- `on_the_callers_console` (Windows): for a command line whose program is the person's own (`orch slot run`, `mcp install`). The release `haetty.exe` has no console until it attaches, and it attaches by itself only when its output has no place. In a tab the console stand-in `haetty.exe` always hands it a pipe. So this takes the parent's console first, keeping all three standard streams as they were given, `NUL` too (`main.rs`, `attach_parent_console_for_a_child`); without a parent's console, or on one without a window, the program gets a windowless one.
- `Device`: `name` is `HostName`; `dns` is `DNSName` without the final dot (empty without MagicDNS); `ssh` is true when the device published SSH host keys (`sshHostKeys`); `last_seen` is `LastSeen`, only present when offline, `YYYY-MM-DD`; `target` is the MagicDNS name, else the first address. `parse_tailscale` reads `Peer` (this machine, `Self`, is left out), by name.
- `tailscale_status`: no state when `tailscale` is not installed, an empty `backend` when the command could not reach its daemon.
- `Host`: `name` is what `ssh` is given (the config's name, else the device's MagicDNS name or address); `address` is `user@hostname:port` as `ssh -G` resolved it (empty for a device the config does not name); `online`, `tailscale_ssh`, `last_seen`, `device` (name `tailscale ping` gets) and `ts_ip` (first IPv4 address, where the daemon's tailnet listener would be, stage TS) come from Tailscale.
- `merge`: a config host whose resolved host name (or name) is a device's name, MagicDNS name, first label or one of its addresses is that device's row.
- `read_all` blocks: `ssh -G` once per config host, `tailscale status` once. `read_with_tailnet` also returns the tailnet's state from the same read; `status_from` reads the command's error text (`run_within`) only to tell `in use by` from a stopped service.
- `remote_command` gives the remote shell `COLORTERM` and `TERM_PROGRAM` without any server setting (`SendEnv` needs the server's `AcceptEnv`): the login shell started again through `env`, in `dir` when given, running `command` when given.
- `connect_args`: in `dir` when set; with `claude`, running `command` (or `claude`) there. `list_text`: `haetty ssh --list [--json]`. `host_of`: the first word of an `ssh` program's arguments that is not an option or an option's value. `short`: `user@host` to `host`.

### `crates/haetty-gui/src/hostview.rs`

The Hosts screen (stage P6, DESIGN.md §2.1): the hosts of `~/.ssh/config` and the devices of `tailscale status` in one list, one row per machine. Greys only, with the frame and keys of the other overlays.

- Enter connects in a new tab (the system's `ssh`); `c` connects and runs Claude Code there (`ssh-host.NAME.command` when set). Hosts with `ssh-host.NAME.daemon = yes` open a tab of their haetty on Enter (stage R2, `daemon_hosts`). `ts_hosts` are hosts whose last connection in this window went through the tailnet (stage TS): a dim `ts` in their row.
- With `tailscale` installed (stage T1, design/14 §14.11): a dim line with this machine's Tailscale state, when an offline device was last seen; `p` pings a device (`Ping`, a read off the UI thread; the answer goes to `HostView::pinged`, in its row); `u` arms `tailscale up` or `down`; `x` lists the exit nodes (`exits`; `back` is the host row selected when it opened). The armed command stands on the last row and only Enter runs it (`armed`). `sudo`: the last change said it needs root, so the next one is shown and run with `sudo` (Linux).
- `set_tailnet(None)` means `tailscale` is not installed.
- `*` on a host row (stage DV1) is `Key::Pin(name)`: the window pins or unpins it as a favourite of the sidebar's Devices section; the keys line names `*: pin` right after `f: forward a port` in both forms, within 100 columns (the first 56, those of the reference frames, are as before).
- `s` / `g` (stage DV2): `Key::Transfer { host, send }` for the selected host row (a host name `hostrun::host_ok` accepts); the keys line names them after `*: pin`, and in the Tailscale form after `x: exit node`, so the ping, up/down and exit-node keys stay within 100 columns.
- Desktop row (stage RD1, design/28): `desktop_hosts` (from `ssh-host.NAME.desktop = yes`) puts one more row, `Row::Desktop`, right under that host's row: `    desktop`, dim, selectable. Enter on it returns `Key::Desktop { host }` (the window opens the tab; this file opens nothing) and the last row says `Enter opens: the desktop of NAME in a tab (view only)`. `c`, `f` and `p` on that row do what they do with no host row selected (a note or nothing). The filter keeps the row with its host. Hosts without the setting get no row.
- `hosts()` is no longer test-only: the window finds the host row of `Key::Desktop` by name.

### `crates/haetty-gui/src/icon.rs`

The application icon (DESIGN.md §3.12): the user's design `assets/icon/haetty.svg` and the files generated from it, all committed (`assets/icon/README.md` says how they were made), so building needs no conversion tool.

- Linux embeds the hicolor PNGs and the SVG for `haetty install-desktop`, and the 64 px image as raw RGBA for the X11 window icon (`_NET_WM_ICON`; no PNG decoder at run time).
- Windows embeds nothing here: window icons are loaded from the `.exe`'s icon resource (`build.rs` links `assets/icon/haetty.ico`; ordinal 1) at the system's small and large sizes (`SM_CXSMICON`, `SM_CXICON`), and Windows picks the matching image from the `.ico`. A test checks the `.ico` has 8 PNG-entry images.

### `crates/haetty-gui/src/inline_diff.rs`

Claude Code's edit blocks found on the screen and matched to the edits the hooks reported (stage PD, DESIGN.md §2.5). A block is drawn side by side only when every visible row of it matches one edit exactly.

- `Hunk::from_lines` parses `structuredPatch` lines (`" x"`, `"-x"`, `"+x"`); other lines are skipped. Lines are numbered from `old_start` and `new_start`.
- A row looks like an edit block line: a right-aligned line number, a space, the mark and the text. A long line goes on in the next rows with the number column blank (`h` rows); `segs` drop trailing blanks; `mark` is the mark's column; `bg` the background of the mark's cell.
- `candidates`: groups of consecutive diff rows with the same mark column and at least one coloured line.
- `find`: blocks that match exactly one patch. A first or last row that does not match (cut, or covered by Claude Code's own label) is left out, and the rest must match.
- `layout` gives `None` when the block does not fit in the rows it took. `paint` draws only inside the block's rows and columns, into a frame whose program screen starts at row `dy`. `Drawn::half` is the left side's width (the dim line is at `x0 + half`); `mark` is the `⇄` mark (a click turns the block back); `file` is the header row and the file name's columns (a click opens the diff overlay).
- `settled`: the output paused at least 50 ms after this chunk (a whole frame is on the screen).

### `crates/haetty-gui/src/input.rs`

winit input to haetty-core input.

- `RawKey` holds the parts of a winit `KeyEvent` the mapping needs, so it can be tested without constructing one (winit does not allow that). `named` is `logical_key` when it is a named key (what a keypad key means with Num Lock off); `text` is `KeyEvent::text`; `unshifted` is the first character of `key_without_modifiers()`.
- `key_input`: text is kept only when it is printable and was not produced together with Ctrl/Alt/Super (the encoder derives those sequences from the key and the unshifted character), except AltGr on Windows, which arrives as Ctrl+Alt with printable text. winit reports Ctrl+C with text `\x03` on X11 and Windows.
- `palette_text`: text a key without a key name types into the palette (Windows VK_PACKET); printable only.
- `keypad_navigation`: a keypad digit or decimal key that names a navigation key (Num Lock off; on Windows also an arrow key sent without the extended-key flag, as `SendKeys` does) is sent as the navigation key itself, as every encoder does. The physical key alone would be the digit, which types nothing then.
- `ime_owns_key`: while a composition (preedit) is shown, keys that type text belong to the IME (the result arrives as `Ime::Commit`) and are not sent. Ctrl and Super combinations stay shortcuts even then: an IME (ibus-hangul over XIM) may deliver Ctrl+C before it commits the syllable, and dropping it lost the first of Claude Code's two exit presses. Not composing, or a release: never held back, with one exception: a press that the IME took (`ime_took`: winit's logical key `NamedKey::Process`, which Windows gives for the virtual key `VK_PROCESSKEY`) is held back whether a composition is shown or not; with Ctrl or Super it is sent as before, like any shortcut. Such a press has no text, so the text rule never saw it, and its physical key was encoded: a Backspace the IME used inside a syllable also reached the program as `7f` (Enter, Tab and Escape likewise). The key's release is sent as before. By reading winit, X11 and Wayland never give `Process`; not tested there.
- Wheel: touchpads send pixel deltas, accumulated by cell height into whole notches (`notches`; negative is up, the sign `wheel()` expects; winit's positive y means content moves down = wheel up). `wheel_lines`: one wheel event per notch when the application tracks the mouse (it decides the step), three lines of scrollback otherwise.
- `is_modifier`: a modifier key alone types nothing, so it leaves a selection.

### `crates/haetty-gui/src/install.rs`

`haetty install-desktop`: Linux desktop entry and icons for the current user (`$XDG_DATA_HOME`, default `~/.local/share`).

- Writes `applications/<app>.desktop` with the running executable and `StartupWMClass` = app id (= Wayland `app_id` = X11 `WM_CLASS`), and the icon (`assets/icon`) as hicolor PNGs (16-512) and an SVG, under the app id.
- The executable path is the path haetty was started by when that is an absolute path to this very executable, such as the `~/.local/bin/haetty` link of a stable install, so the entry keeps following the link after an update or rollback; otherwise the executable's own path. The path is quoted for the `Exec` key.
- Windows needs nothing: the executable carries its icon (`build.rs`).

### `crates/haetty-gui/src/keychain/`

The password store of design/22 (stage KC1): sudo and ssh passwords and key passphrases in one file, opened only by
the YubiKey's PIN and touch. Nothing is filled yet: KC2 and KC4 do that.

- `store.rs`, the file `state_dir()/keychain.txt` (instance-aware), line based:
  - the lines are `haetty-keychain 1`, `cred`, `salt`, `wrap`, one `item` per entry, then `mac`;
  - the data key is random and wrapped with AES-256-GCM under HKDF-SHA256(the key's `hmac-secret` output);
  - item secrets are sealed with an item key derived from the data key, padded to 64-byte blocks, with the label as
    AAD;
  - the HMAC covers every byte before the `mac` line.
  - Labels are readable without the key so the panel can list them. Any edit is found at unlock: `Changed`, or
    `WrongKey` for the key lines. Writes go to a temporary file and a rename (mode 0600 on unix).
  - A label is `sudo USER@HOST`, `ssh USER@HOST` or `passphrase KEYFILE`; its `Debug` shows only the kind.
  - Version 2 (KC2's second part, design/22 §22.6): the first line is `haetty-keychain 2` and an item line carries a
    mark, `bound` or `open`, between the name and the nonce. The sealed part is a key room of 256 bytes (type length,
    type, key length, key, zeros) and then the padded value; the associated data is `MARK NAME`. A version 1 file is
    read with its own rules (no mark, no room, the name as associated data) and every save writes version 2; another
    version is `StoreError::Version` and the file is left alone. The wrap keeps `haetty-keychain 1` as associated
    data in both.
  - `Label::place` reads `USER@HOST[:PORT]` (IPv6 as `[ADDRESS]`) and takes only the names design/22 allows:
    `plain_name(text, most, more)` is the one allow list (ASCII letters, digits and the characters in `more`, a
    letter, digit or `_` first, at most `most` bytes), with `MAX_USER` 64 and `MAX_HOST` 255, and `sudo::target`
    uses the same function. `canonical` drops `:22`; `storable` is what `add` accepts; `has_host` is true for sudo and ssh items. `Place` has
    no `Debug`. `HostKey` is a type and a key blob: `new` takes ED25519 or ECDSA only, checks that the blob names its
    own type and fits the room, and its `Debug` shows the type and a length.
  - `Store::items` lists the names with their marks without the key. `Unlocked::add(label, secret, key)` refuses a
    name that is not storable (`StoreError::Label`) and a sudo or ssh item without a key (`StoreError::NoKey`: an
    item without a key comes only from a version 1 file; the tests make one with `add_open`, which a shipped build
    does not have), and replaces an item of the same canonical name; binding one of two items that share a canonical
    name is `StoreError::Twins`; `bind(label, key)` seals a key into a
    stored item and renames it to its canonical name; `take(label)` gives the value and the key.
- `scan.rs` (KC2's second part): the one place that names the system's OpenSSH programs. `system_dir` asks Windows
  for the system directory; `program(name)` is `<system directory>\OpenSSH\name` when it exists; `environment`
  clears a command's environment and sets `SystemRoot`, `ProgramData` (both made from the system directory) and
  `SSH_ASKPASS_REQUIRE=never`; `hidden` keeps a console window from opening. `scan(host, port)` runs `ssh-keyscan -T
  10 -t ed25519,ecdsa,rsa -p PORT -- HOST` (the `--` ends the options: OpenSSH 9.5's `ssh-keyscan` reads them with
  getopt, and its usage text comes back the same with a bare `--`) with a limit of 25 s and 64 KiB and `pick` takes the ED25519 line, else an
  ECDSA one, for exactly the name asked; only RSA is `ScanError::OnlyRsa`. `fingerprint` is `SHA256:` and the
  unpadded base64 of the key blob's SHA-256, as `ssh-keygen -l` prints it; `shown` is the panel's line; `known_name`
  is `HOST` or `[HOST]:PORT`. ssh-keyscan logs in nowhere and proves nothing by itself: the person's comparison does.
- `secret.rs`: `Secret` and the typed buffer `Typed` keep their bytes in `Zeroizing` and have no `Debug`, `Display` or
  `Clone`. A typed password goes from the panel to the worker only through `SettingsPanel::take_secret`.
- `auth.rs`: the `Authenticator` trait (make a credential, derive the 32-byte value for a salt) and `Cancel`.
  `platform()` gives the Windows backend, or `Unavailable` elsewhere, which the panel shows as "not on this system
  yet". The `Fake` exists only in tests.
- `webauthn.rs` (Windows): `webauthn.dll` through `windows-sys`.
  - MakeCredential: non-discoverable, user verification required, the `hmac-secret` extension.
  - GetAssertion: options version 6, because version 5 drops the salt (KC0). The salt goes in
    `pHmacSecretSaltValues.pGlobalHmacSalt` and Windows hashes it as a PRF input, as in KC0's proven runs. The
    `WEBAUTHN_AUTHENTICATOR_HMAC_SECRET_VALUES_FLAG` is not set.
  - Every call gets a cancellation id, and a cancel ends it. `0x800706FF` is retried once after 3 s. Windows asks for
    the PIN at every use of a key with a PIN (KC0's B6 and B7), so the store needs PIN and touch each time (D8).
- `worker.rs`: one `Job` (`Make`, `Add`, `Bind`, `Remove`, `Use`) on its own thread, with a timer that cancels it.
  `done` runs exactly once. Dropping a running worker cancels it. `Add` carries an optional `HostKey`; `Add` and
  `Bind` check the name before the key is asked, so a name that cannot be stored costs no touch.
- Limits: ring's key objects are not zeroized, and the typed text passes through winit's key events before it reaches
  `Typed`. The value is never logged, put on the clipboard, written to a state file or set in an environment
  variable.

### `crates/haetty-gui/src/keysplit.rs`

Where the time between a key and its frame goes, and how often the window's loop turns (stage LY7, design/26 §26.3.2). Only under `HAETTY_LOG=trace`; otherwise no clock is read for it and the only work is a depth counter. Numbers only: no key, no text, no tab name.

- `key split: wake A us, refresh B us, recompose C us (N), draw D us, rest E us` follows `key to present` and its parts add up to it. `wake` ends at the first `Wakeup` of the active tab after the key, and everything before that belongs to it, a recompose by the key itself included. `refresh` leaves out the recompose inside it. `recompose` is the sum of the N outermost calls: one that comes back through `relayout` counts once. `draw` is `frame drawn in`, the present included. `rest` is the remainder: waiting between events.
- The first `Wakeup` may carry older output; the echo's own wait then falls into `rest`.
- No line when the key was replaced by a later one, when no `Wakeup` came before the frame, or after 1 s, as for `key to present`.
- `loop turns: timer T, event V, in S ms`: turns of the loop since the first counted one, by what ended the wait (`StartCause`). Written only at a turn, at most every 10 s, so it wakes nothing itself.

### `crates/haetty-gui/src/keymap.rs`

Application shortcuts (DESIGN.md §3.11): actions, key chords, the default bindings and `keybind = CHORD=ACTION` lines from the config file.

- Defaults avoid everything Claude Code binds (its interactive-mode reference): plain Ctrl+letters, Alt+M/P/T/O/Y/B/F/D/V, Shift+Tab, Tab, Esc. A test checks that Claude Code's own keys stay free.
- Every `Action` is in the command palette (`Action::all` is palette order; `name` is the config-file name, e.g. `keybind = ctrl+shift+t=new_tab`; `label` is the palette label).
- `Chord`: `key` is the key without modifiers, lower case: a character (`t`, `1`, `-`) or a name (`tab`, `insert`, `enter`, `f5`). Display form `Ctrl+Shift+T`.
- `Keymap::apply` takes `CHORD=ACTION` or `CHORD=unbind`; `chord_for` is the first chord bound to an action.
- Key sets: `Keymap::default` is the `KeySet::Control` table on every platform. `use_set` replaces the defaults (`COMMAND` and the digits for `KeySet::Command`) and applies the `keybind` lines read so far again, so they win in any order. `Config::key_set` is `mac-keys` on macOS and `Control` elsewhere; `Win::use_key_set` applies it at the start and when `apply_config` sees it changed. `keymap::shown` rewrites the control chords named in a fixed hint to those of the command set while that set is in use. `Chord` shows ⌘ as `Cmd` on macOS and `Super` elsewhere.
- macOS, `App::exiting`: the menu's Quit (⌘Q) ends the app without a `CloseRequested`, so `close_window` runs there unless the loop was already told to exit.
- Notable bindings: `ctrl+,` opens the settings (Claude Code binds no Ctrl+comma; a program that wants it: `keybind = ctrl+,=unbind`, README "Settings"). `ctrl+shift+d` `DiffView`, `ctrl+shift+a` `AllAgents`, `ctrl+shift+o` `Sessions`, `ctrl+shift+e` `FocusSidebar`, `ctrl+shift+r` `RenameTab`, `ctrl+shift+n` `NoteCorrection`, `ctrl+shift+c` `Copy` (Claude Code binds the plain Ctrl letters: exit, stash, line start, transcript view, line end, history search, next history line, interrupt). A keyboard's Paste key is bound to `Paste`; on Windows Ctrl+V pastes (Windows Terminal convention), while on Linux plain Ctrl+V reaches the application (Claude Code pastes images with it).
- Git strip actions (stage LY1): `GitStrip` `ctrl+shift+b`, `GitStripNarrow` `ctrl+shift+[`, `GitStripWide` `ctrl+shift+]`; names `git_strip`, `git_strip_narrow`, `git_strip_wide`; in `Action::all` after the sidebar's width actions. The three chords were free. `Win::run` calls `strip_action` for all three. `[` and `]` follow `chord_of`'s `key_without_modifiers` like `\`: on a layout whose unshifted key at that position differs (Korean on Windows: not verified) rebind with `keybind`; the palette always works.
- Pane actions (stage MV1, DESIGN §2.1): `SplitRight` `ctrl+shift+\`, `SplitDown` `ctrl+shift+-`, `FocusPaneLeft/Right/Up/Down` `ctrl+shift+arrow`, `MoveTabToPaneLeft/Right/Up/Down` `ctrl+shift+alt+arrow`, `ClosePane` `ctrl+shift+x`; names `split_right`, `split_down`, `focus_pane_left`…, `move_tab_to_pane_left`…, `close_pane`; they sit after the tab actions in `Action::all`. All eleven are handled in `Win::run` by one arm calling `Win::pane_action` (`app_panes.rs`). `chord_of` reads `key_without_modifiers`, so a layout whose unshifted key at the `\` or `-` position differs (German: `\` needs AltGr, `-` sits at the `/` key) does not match the default chord; a `keybind` line rebinds.
- Closing a remote tab (`Tab.remote`: Ctrl+Shift+W, the tab's close, the window's close) only detaches (`close_ends_session`): the session keeps running on its host, the hint reads `detached · still runs on HOST`, and the tab is not put on the reopen list (a reopened remote tab would start a second session; the session list attaches the running one). A local tab is closed and listed as before.
- The window's close (`close_window`) sets `shutting_down` and closes the tabs from the last; while it is set `close_tab` returns after removing the tab (`lays_out_after_close`) and skips `after_removal`, so the tabs not yet closed get no Resize, Focus or diff-dock change before their own Detach or Close (a tab row that goes away with the second-last tab would otherwise grow the others by a row).
- Pane actions of stage MV2 (design/20 §20.4.3–4), after `ClosePane` in `Action::all`: `Layout(Preset)` (`layout_columns:1`…`4` `alt+shift+1`…`4`, `layout_grid` `alt+shift+5`, `layout_rows:2` / `3` `alt+shift+8` / `9`; labels "Layout: one pane" … "Layout: three rows"), `MaximizePane` `ctrl+shift+m`, `WidenPane` `ctrl+shift+alt+=`, `NarrowPane` `ctrl+shift+alt+-`, `EqualPanes` `ctrl+shift+alt+0`, `MoveTabToPane(1..=4)` (`move_tab_to_pane:N`, palette only). `Action::parse` accepts `layout_columns:1–4`, `layout_rows:2–3` and `move_tab_to_pane:1–4` only. Alt+Shift+digit arrives with the unshifted digit (`key_without_modifiers`), so it does not collide with `goto_tab` (Alt+digit) or `profile` (Ctrl+Shift+digit). The same `Win::run` arm calls `pane_action`.
- Action notes: `GotoTab(u8)` is a 1-based tab number; `Copy` copies the selection (nothing without one); `SaveTabs`/`OpenSavedTabs` use the tab set "saved", `OpenPreviousTabs` the set "previous" (previous run); `DiffView` and `StatusPanel` are for Claude Code tabs; `AttachDetached` attaches the daemon's sessions that no window shows (a crashed GUI); `ReloadConfig` rereads the config and applies theme and colours to every tab (also done when the window gets focus and the file changed); `RenameTab` empty means the automatic name; `ReopenClosedTab` picks one of the last 20 closed tabs; `DetachTab` takes the tab out of the window, its session keeps running; `EndSession` (palette "End session on host", no chord) ends the active remote tab's session on its host, says so on a local tab, and on a view tab (`Tab::view_only`, whose `Close` the host denies) keeps the tab and shows `view_hint` (`ends_on_host`); `MoveTabToNewWindow` and `StopMessages` (empties the active tab's message queue and refuses further messages) are stage PT; `NewTask` is a task to a worker tab in a worktree (DESIGN.md §8); `NewTaskOnHost` asks for a host, then a title, and the tab that opens runs `haetty task new --host` (stage R7); `MessageWorker` sends a message to the active worker as a program when it is ready; `RemoveTaskWorktree` is `git worktree remove` for a task whose worker is closed; `NoteCorrection` and `Lessons` are stage PL; `ToggleObserve` allows or stops observe-only readers (`haetty screen`, `haetty events`) for the active tab (DESIGN.md §6.1); `ToggleInlineDiff` switches `inline-diff` (stage PD); `Updates` opens the settings at its Updates group (stage PU); `AllAgents` lists every tab's agents, the tab that waited longest first, Enter goes to its tab (stage PH, H3); `TabWider`, `TabNarrower`, `TabWidthAuto` (`tab_wider`, `tab_narrower`, `tab_width_auto`; palette "Tab wider", "Tab narrower", "Tab width: automatic", no chord, like `StatusPanelWider`/`StatusPanelNarrower`) size the active tab (design/24 §24.6, `app_tabs.rs`); `Sessions` is the session browser (stage P4); `Connections` (stage P5); `Hosts` (stage P6); `Processes` (stage TM) lists the active tab's session's processes, `x` ends the selected one; `FocusSidebar` gives the docked sidebar the keyboard (up/down, left/right, Enter, Esc) and over a narrow window opens it over the terminal (stage PI, I2).
- `DevicesPin` (`devices_pin`, palette `Devices: pin or unpin this tab's device`, after `Hosts`, no chord; stage DV1): pins or unpins the active tab's host in the sidebar's Devices section (`app_devices.rs`).
- `TransferSend` (`transfer_send`, "Files: send to a device…"), `TransferGet` (`transfer_get`, "Files: get from a device…") and `Transfers` (`transfers`) follow `Hosts`, without a default chord (stage DV2).

### `crates/haetty-gui/src/lessoncli.rs`

`haetty lesson` (stage PL): the person's notes on corrections, kept in the repository's `.haetty/lessons.tsv`, and the worker that turns a group of them into a check. Also the parts the window shares: attaching a candidate, adding a note, a worker's report turning its group encoded.

- `MAX_NOTE` is 500 characters.
- `relative`: a path as the lessons file keeps it, relative to the repository when it is inside.
- `candidate_open`: a candidate is open when it is newer than every lesson of the book (a note written after it hides its mark).
- `from_candidate` returns (location, signal, evidence). Evidence only names an edit snapshot of the session (`edit:ID@SESSION`); the snapshot itself stays in the daemon and may be gone later.
- `add` returns the lesson and the group's open count. `group_names`: newest used first.
- `sync`: for tasks that encode a group of this repository's lessons, a verified report makes the group's open lessons encoded with the check it names (L3); otherwise the reason is returned, as (group, reason) pairs, to be shown.
- `encode` (L3): the worker for a group is a task with its own worktree, made the way `haetty handoff --to worktree` makes one; its first prompt is the summary of the group's notes. Returns the task and its session.

### `crates/haetty-gui/src/lessonview.rs`

The Lessons overlay (stage PL, DESIGN.md §2.1 and §13): the person's correction notes by group, and a read-only view of a text file (a hand-over or encode summary). Grey only; nothing in it reaches the program.

- Key results: `Evidence(id)` opens the lesson's evidence, `Encode(group)` hands the group to a worker that makes its check (L3), `Drop(id)` marks the lesson dropped, `Move(id)` moves it to another group.
- `list`: `reasons` are a group's worker report when it is not verified (L3).

### `crates/haetty-gui/src/links.rs`

Hyperlinks (OSC 8) the person opens with Ctrl+click (DESIGN.md §2.2).

- Only `http`, `https` and `file` targets (`SCHEMES`), with the operating system's default program, never through a shell.
- A link's text and its target can differ, so the GUI shows the target (`ui::link_row`) before a click can open it. Targets are shown text: never logged (only their scheme is).
- `scheme`: lower case (RFC 3986: a letter, then letters, digits, `+`, `-`, `.`, up to the colon). `check`: an allowed scheme and no control characters; `Err` holds what to tell the person.
- `open`: `HAETTY_LINK_OPENER` (tests) names a program run with the target as its only argument instead. The opener is reaped in a background thread (it may wait for the program). Windows: `ShellExecuteW` with `SW_SHOWNORMAL`; a result above 32 is success. A refused target fails before any program starts.

### `crates/haetty-gui/src/main.rs`

`haetty`: terminal windows whose sessions live in the haetty daemon.

```text
haetty [gui] [--font FAMILY] [--font-size PT] [--cols N] [--rows N] [--KEY VALUE]... [--] [PROGRAM [ARGS...]]
haetty daemon
haetty status [--json | --screen ID]
haetty install-desktop
haetty hook EVENT        (run by Claude Code)
haetty program-hook PROGRAM [EVENT]   (run by agy or Codex, when `programs = on`)
haetty statusline        (run by Claude Code)
```

- Without a program it runs the user's shell (`$SHELL`, else `/bin/sh`; Windows: `%COMSPEC%`, else `cmd.exe`). The first word after the options is the program (`haetty claude`), except the subcommand names in `SUBCOMMANDS`; a program with one of those names goes after `--` (`haetty -- status`).
- `KEY` is any setting in `config` (`--window-padding-color extend` or `--window-padding-color=extend`). `--font` is the short name of `--font-family`.
- Environment: `HAETTY_LOG=off|error|warn|info|debug|trace` (default warn); `HAETTY_INSTANCE=NAME` (a separate instance: own daemon, directories, app id; DESIGN.md §3.9); `HAETTY_LOG_FILE=path` (log there instead of stderr; on Windows the release build has no console); `HAETTY_DUMP_FRAME=path.ppm` (write every frame as an image, for debugging); `HAETTY_FONT_DIR=dir` (extra fonts); `HAETTY_DEBUG_PADDING=1` (paint everything outside the grid red).
- `SUBCOMMANDS` are all subcommand names (`docs/DESIGN.md` §3.2, §6). Implemented ones are in `IMPLEMENTED` and must be the first word; the others are reserved: as a first word they end with an error instead of running a program of that name, so adding them later does not change what a command line does. `help::RESERVED` (`run`, `headless`) are such names.
- Command lines: `bridge [--observe]` (stage R1) is run by `ssh HOST haetty bridge`, the daemon on standard input and output; `remote check HOST` goes through the bridge as an observer; `remote install HOST [--activate]` (stage R5) copies this release to a host, on Enter; `remote tailnet-setup` (stage TS, decision 33d) makes a systemd user unit for the daemon, on Enter; `status --screen ID` prints one session's screen as text (read-only); `agents [--json] [SESSION]` prints the agent tables of observable Claude Code tabs (stage PH); `events [--follow] [--json] [--since CURSOR]` the event log of observable sessions (DESIGN.md §6.1); `screen [--json] SESSION` an observable session's screen and state; `wait pid|file|screen|event ...` waits for one thing and prints one line (`wait.rs`); `run [--summary-lines N] -- COMMAND [ARGS...]` runs a command quietly, output in a run log (`run.rs`); `log [FILE] [--grep TEXT] [--lines A:B] [--tail N]` shows a run log in parts, or the saved runs (`run.rs`); `tokens [--top N] [PATH...]` the token use of Claude Code transcripts (`haetty_cc::transcript`); `completions SHELL` (`help.rs`); `update --check [--json]` (stage PU) asks once and applies nothing; `install-layout ...` (tools/install-stable.sh) and `release-manifest ...` (tools/release.sh); `workers [--json]` and `task new ...` (stage P2b, `coord.rs`); `send`, `ask`, `handoff` (stage PT, `msgcli.rs`); `lesson` (stage PL); `sessions [--json]` (stage P4, `convos.rs`); `ps [--json] [SESSION]` (stage TM, `ps.rs`); `fleet [--json] [--self]` (stage FL, `fleetcli.rs`; `--self` stage AD); `hosts [--dispatch-again HOST]` (stage AD, `dispatchstate.rs`); `mcp` (stage P5, `mcp.rs`) is the MCP server on standard input and output; `mcp install|uninstall ...` runs Claude Code's own command that registers or removes it; `ssh [--claude] HOST` makes the first tab that connection (stage P6); `orch ...` is the queue (stage OQ1, design/27, `orchcli.rs`; the runner `orch run` is `orchrun.rs`).
- `haetty SUBCOMMAND --help` prints the same texts as `haetty --help`. A bad `run`, `log` or `wait` line (including a bad `--timeout`) is a usage error with exit 2, not usage text (exit 0). `--version` prints on stdout with exit 0 (the `haetty ` prefix): version, commit, build date (UTC), the daemon protocol this build speaks (`haetty_proto::wire::VERSION`) and the instance this process would run as (`HAETTY_INSTANCE`; none = "stable"). The instance stays the last item: `tools/install-stable` reads `commit X,` … `instance stable)`, and `hostrun::parse_version` and `dispatchrun::probe_command` read only the version and the commit. `status` prints the daemon's pid and sessions, not the protocol (it names protocols only when they differ).
- Startup order: Claude Code's hooks and status line come first, before any setup: they must end within milliseconds and never print (DESIGN.md §3.13). Next, a start as `claude` from a shell tab's proxy folder (Windows: `claude.cmd` runs `haetty claude-proxy`) runs the real claude with the observing settings (stage PH, H1). The daemon and other non-window commands start no window, fonts or event loop (DESIGN.md §3.1).
- `Options`: `explicit_program` is true when a program was named on the command line; `size_given` when `--cols` or `--rows` was (then that size wins over a window's saved size, stage MW1); `first_hint` is shown over the bottom row at start (migration from ccterm); `theme` is `config.theme` with the colour keys on top; `settings` are the command line's, applied after the config file; `watch_start` marks a freshly updated version's first start, confirmed after 20 s (stage PU; `updater::start_guard` rolls back, and does not return, after a start that did not stay up).
- "Restart now" / "Roll back" (stage PU): the window is closed, its daemon connection goes with the app (else the daemon never becomes idle), then the daemon's exit is awaited and the new version started.
- `text_width` is a character's display width in cells (0, 1 or 2).
- Errors on Windows: the release build has `windows_subsystem = "windows"` and no console of its own. `fatal` shows a message box unless stderr is redirected (scripts, tests), where the log line already went. `exit_with` (usage, version, command-line error) writes to a redirected stdout/stderr, else to the console of the parent (a shell), else into a message box. A real handle means redirected, or the parent's console after attaching to it. Git Bash hands its console handles to every child, and writes to them go nowhere until the process attaches (hence the check for an inherited console handle while this process has none). After an `ssh` that could not ask (`remote_install::SSH_COULD_NOT_ASK`: started for a hidden console without a dialog, and ended with 255 or at the limit) `exit_with` shows no box and only logs that it happened: a box would hold a scheduled task. The same for every ending on a window station that is not visible (`no_one_can_see`: `WSF_VISIBLE` of `GetProcessWindowStation`; a task that runs whether the user is logged on or not, a service): nobody could close the box. The log gets the exit code, not the message, and is kept only with `HAETTY_LOG_FILE`. A station that cannot be asked counts as visible. A hidden desktop of the visible station still gets the box. `fatal` (a window that cannot start) is not changed.
- Windows proxy console: the proxy folder's console `haetty.exe` started this program from a tab's terminal (`haetty_cc::proxy::CONSOLE_INPUT_ENV`). The variable is taken out of the environment once read: a daemon, a tab or a program started from here must not inherit it. The console line reader reads one line typed in that console, echoed and ended by Enter; `None` when there is no such console or it is at its end.
- Windows AppUserModelID is `io.github.dhwan0112.haetty` (a dev instance `....haetty.dev`), so the taskbar groups haetty windows whatever path the executable runs from. Set before any window exists. It does not decide what a pin starts: see `taskbar.rs` and `updater::hand_over`.

Tests check: argument parsing of `wait`, `run`, `log`, `--version`; `--tab-max-width N` and `--tab-max-width=N` within 12–120, refused outside it, as a fraction or a word, and without a value; reserved subcommand names are errors as the first word, also after options and with arguments, but a program again after `--`; near misses (`claude`, `statusx`, `Status`, `gui2`, `./run`) stay programs; errors are not mistaken for usage or version output (those exit 0).
- `transfer send|get HOST FROM... TO [--tool …] [--keep | --replace] [--create] [--ask]` (stage DV2): `transfer::parse_cli`, then `transferrun::cli` with the config file's settings; it exits with the code of the transfer.
- `haetty program-hook PROGRAM [EVENT]` (stage programs; `HOOK_PROGRAMS` is `agy` and `codex`, plus the one-release alias `haetty hook --agy [EVENT]`): run by those programs' hooks through `haetty_cc::programs::agy::run_program_hook`, which delegates to `haetty_cc::report::main`. For `agy` it writes and flushes `{}\n` on stdout first and exits 0 (including when `programs` is not `on`, `HAETTY_SESSION_ID` is unset or a Claude Code child marker is present); for `codex` and other names stdout stays empty. An EVENT that is not a plain word (letters, digits, `.`, `_`, `-`, at most 64) is sent empty, so the daemon reads the name from the JSON (`hook_event_name` / `hookEventName`). It is in `SUBCOMMANDS`, `IMPLEMENTED` and `help.rs`; `tests/program_hook.rs` runs it.

### `crates/haetty-gui/src/mcp.rs`

`haetty mcp` (stage P5, DESIGN.md §6.1): a Model Context Protocol server on standard input and output, JSON-RPC 2.0 written by hand, one message per line.

- Every tool only reads: the tabs that allow observing, a tab's screen, the event log, a wait for one condition, the worker and agent tables, the saved run logs.
- It talks to the daemon only through `ObserverClient` (role Observe) and never starts a daemon.
- A tab whose observing is off does not exist for it (`observable_sessions`): it is in no list and its id is answered like an unknown one. `worker_rows` leaves out a task whose session cannot be seen, so the reduced list cannot tell "observing off" from "session gone".
- No tool types into a tab or answers a permission question; none makes a task unless the server was started with `--tasks NAME` (`mcptask.rs`: `tools/list` and `tools/call` then include `task_new`, whose `readOnlyHint` is false, and `initialize`'s instructions say so).
- `PROTOCOLS` lists the protocol versions it speaks, newest first.
- `serve` reads until input ends. Each tool call runs on its own thread, so a long wait does not hold back a ping or another call. At the end, calls still running get `LAST_CALLS` (2 s) to answer. A call the client cancelled has its answer dropped; the server does not exit before every started call is answered or dropped (`Calls::finish`, `Calls::answered`).
- A UTF-8 byte order mark before the first message is accepted (`BYTE_ORDER_MARK`): Windows PowerShell's pipeline puts it there once `$OutputEncoding` is UTF-8, and so do files saved by Notepad or PowerShell 5.1.
- `Out` is one line per message, written whole.
- A run log is named by a file name in the runs folder, never a path (`log_name`).

`haetty mcp install` / `uninstall` (`admin`):

- Shows Claude Code's own command that registers or removes this server, and runs it after Enter (an empty line). `--print` only shows it. The exit code is the command's. haetty never edits Claude Code's configuration files itself.
- The server name is `haetty`, or `haetty-NAME` for an instance of its own (`server_name`).
- The registered path (`server_exe`) is the first `haetty` on `PATH` (the proxy folder left out) that is this program, so the registration follows the installed link across updates (Windows: the `current` junction); else this program's own path. Never with Windows' `\\?\` prefix.
- `real_claude` is the first `claude` on `PATH` that is not haetty (proxy folder left out).
- `shown_line`: every word is quoted for a POSIX shell. On Windows `claude` is shown by its name and other words in double quotes where needed, the one spelling cmd, PowerShell and Git Bash read alike (a quoted program path starts nothing in PowerShell; cmd knows no single quotes).

### `crates/haetty-gui/src/mergecli.rs`

`haetty merge TASK` (stage P9, C11): `main.rs` parses it (`parse_merge`: exactly one task id, no flags) into `Command::Merge`, and `cli` runs `run` with `Real` and the config file's `merge-gate` (`config::reread`).

- `find_task` reads the task files (`tasks::load_all`); an unknown id is `no task ID`.
- `inspect` asks git (through a `Runner`) for the `RepoState`: base worktree dirty, task worktree dirty (untracked files do not count), base branch checked out in the task's repository, the worker still busy, commits the task's branch has beyond the base. `Real::running` asks the daemon read-only (`coord::sessions`, `coord::rows`); `is_busy` is true for `running`, `background` and `asks`. No daemon means no worker.
- `plan(task, state, gate)` is pure: refuses a busy worker, a dirty base worktree, a dirty task worktree, a base that is not checked out, and nothing to merge, each with one line naming the task; otherwise `Rebase`, `Gate` (only for a non-blank gate), `FastForward`.
- `execute` runs the steps. `git rebase BASE` in the task's worktree; a conflict is aborted at once (`git rebase --abort`) and the answer is one line saying so; the task branch and the base are as they were. The gate runs in the task's worktree and its exit status decides: a failure answers in one line what failed, that the base was not changed, and where the task's branch stands (`is rebased onto BASE, now at SHA (was SHA)`, or `is as it was`, read back from git). The fast-forward (`git merge --ff-only BRANCH` in the base worktree) is the only step that moves the base, and a refusal of it is worded the same way.
- `Runner` is the injectable part: `git(dir, args)`, `gate(dir, command)` and `running(task)`. `Real` runs git through `gitview::run_git` (120 s) and the gate as a program (`config::command_words`: the quoting of `worker-command`, no shell) in the task's worktree with the console of `haetty merge`, no time limit. `guarded_git` allows only `rebase`, `merge`, `status`, `rev-parse` and `rev-list`; anything else, the sending of commits to a remote above all, is refused. A source test keeps the product half of the file free of that word. Nothing is forced and no branch or worktree is deleted.
- Tests: unit tests with a real temporary repository and a runner whose gate is a recorded stub; `tests/merge.rs` runs the real executable against real repositories and worktrees and real gate scripts (Unix only; the Windows PC has not run them).
- Decided 2026-12-19: "the gate in a slot" of the earlier stage text is not built and the words left STAGES. `tools/heavy.sh` is this repository's development tool, not part of a user's project, and no slot mechanism of haetty exists; a user who wants one writes it into the gate (`merge-gate = /path/to/slot-wrapper make check`).

### `crates/haetty-gui/src/newtab.rs`

The program a new tab opens (`new-tab-program`, record `docs/history/2026-12-20-default-shell.md`). Pure functions, so Linux tests cover the Windows branch of the logic:
- `platform_default(windows, SHELL, COMSPEC, found)` returns the shell and an optional note: Unix is `$SHELL` (empty or unset: `/bin/sh`, no lookup); Windows is `powershell.exe -NoLogo` when `found("powershell.exe")`, else `%COMSPEC%` as it is (unset: `cmd.exe`) with a note that names both (Windows PowerShell is on every Windows; `pwsh` is not, so it is never the default; record `docs/history/2026-12-20-windows-shell.md`). `this_platform_default` reads the environment and uses `program_found`; `main.rs` `default_shell` puts the program and its arguments into `Options::command` and the note into `Options::default_note`, which `main` logs (warn) and shows as the first hint only when the window has no program of its own and `new-tab-program` is empty.
- `choose(words, platform, found)`: no words give the platform's default and no lookup; words whose first word `found` accepts give that program with the other words as its arguments; otherwise the platform's default and a note that names the missing program and the shell that opened instead (one program name with a space in it gets the extra sentence about quotes around the whole value, as `worker-command` does). `words_problem` refuses an empty first word (`""`) when the setting is set.
- `program_found`: a path with a directory part must be a file (Windows also tries `.exe`, `.cmd`, `.bat`); a bare name is looked up on `PATH` the same way. The execute bit is not checked.
- In `app.rs`, `open_tab` (the first tab of a window, Ctrl+Shift+T, the palette's New tab) reads `Config::new_tab_words` of the live config at that moment (`When::Live`); a window started as `haetty -- PROGRAM` (`explicit_program`) keeps opening that program and ignores the setting. A fallback writes the note to the log (warn) and shows it as the hint. Saved tabs, reattached sessions, tabs opened with a program of their own (ssh, Claude Code, workers, the config editor) never read the setting.
- The shell integration (daemon `shell_integration`) injects only into `bash` and `zsh` started without arguments: `new-tab-program = zsh -l` or `fish` runs without it, as `$SHELL = fish` did before.

### `crates/haetty-gui/src/shells.rs`, `shells_windows.rs`, `profiles.rs`

Shell profiles (record `docs/history/2026-12-20-shell-profiles.md`).
- `shells.rs`: `detect(os: Os, facts: &dyn Facts) -> Vec<Found>` is a pure function over injected facts (`Facts`: `env`, `read`, `is_file`, `canonical`, `which`, `run`), so Linux tests cover Linux, macOS and Windows. `Found { name, title, shell, default }`; `default` marks the login shell (Unix) or the platform default shell. Unix arm: `$SHELL`, then `COMMON` on `PATH`, then `/etc/shells`; entries that are no file, `nologin`, `false`, `true`, `git-shell`, `screen` and `tmux` are skipped; one entry for each canonical file; equal names get `-2`, `-3`. Windows arm: `cmd` (`%COMSPEC%`, else `cmd.exe`), then `shells_windows::windows_extra(facts: &dyn Facts) -> Vec<Found>`; `detect` makes the names unique and marks the default (`mark_windows_default`: `powershell` when `which("powershell.exe")` finds it, as `newtab::platform_default` does, else `cmd`). `Facts::run(program, args, limit) -> Option<Vec<u8>>`: the standard output of a command that ended with success within `limit`, else `None` (a command that does not end is killed; no stdin; output capped at 1 MiB; on Windows `hosts::without_console_window` (`CREATE_NO_WINDOW` when haetty has no console of its own), so no console flashes). `System::which` tries the name, then `.exe`, `.cmd`, `.bat` on Windows; `System::canonical` strips `\\?\` (`strip_verbatim`, `\\?\UNC\` becomes `\\`) so one file is one profile. `slug` and `valid_name` make and check profile names (`[a-z0-9._-]`).
- `shells_windows.rs` (pure functions over `Facts`, all unit-tested on Linux with fakes): `powershell` (`%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`, else `windir`, else `which`; name `powershell`, `-NoLogo`), `pwsh` (`which`, then `%ProgramFiles%\PowerShell\7\pwsh.exe`; `-NoLogo`), `git_bash` (the first existing of `%ProgramFiles%`, `%ProgramW6432%`, `%ProgramFiles(x86)%` `\Git\bin\bash.exe`, `%LocalAppData%\Programs\Git\bin\bash.exe`; `--login -i`; the registry is not read), `wsl` (`%SystemRoot%\System32\wsl.exe`, else `which`; none when it is missing; `wsl.exe -l -q` with the limit `WSL_LIMIT` of 3 s; `decode_list` reads UTF-16LE (BOM and NULs removed) or plain UTF-8; `distributions` drops blank lines, repeats, `docker-desktop*` and any line that is not a plain name (so a help text about no installed distribution lists nothing); one profile `wsl-<slug>`, title `WSL: <name>`, command `<wsl.exe> -d <name>`), `login_bash` for MSYS2 (`C:\msys64\usr\bin\bash.exe`) and Cygwin (`C:\cygwin64\bin\bash.exe`), `--login -i`, when the file exists. `Shell` carries no environment (the wire's `CreateSpec` has one; `Shell`, `TabSpec`, the profile syntax and the tab-set files do not), so MSYS2 gets no `MSYSTEM` of its own: it runs with the environment haetty has (unchecked what it then does).
- `System` is the real `Facts`. `Finder::start()` runs `detect(Os::this(), &System)` once on a thread (at window start); `refresh()` runs it again when the settings screen opens (not while one runs); `found(wait)` returns the last result, waiting at most `wait` for the first one (`ready()` says whether it came). Linux and macOS run no command; the Windows branch's commands need a time limit each and the `Facts::run` of the record.
- `profiles.rs`: `build(defs, order, found) -> Listing { shown, hidden }`: written profiles (those with a `command`, file order; one named like a found profile replaces it in place), then found ones; `profile-order` names move to the front in their order; hidden ones leave `shown` (they stay for `by_name`). `Listing::number(n)` is profile n, 1-based.
- Config: `profile.NAME.command|title|hidden`, `profile-order` (`Config::set_profile`, `profile_listing`); names are lower case; later lines change the same profile. `Kind::Shell` is the `new-tab-program` row: a list (`Source::shells`, `shell_label`; the first entry is the default) where typed text is used as typed.
- `app.rs`: `open_tab` turns a `new-tab-program` of one word that names a profile into that profile's words (note prefix `new-tab-program (profile NAME)`); `Action::OpenProfile(n)` (`profile:N`, Ctrl+Shift+N) is `open_profile`: no such number gives a hint, a missing program the default shell and a note `profile NAME: …`. `newtab::choose_for(what, …)` is `choose` with the note's first words.

### `crates/haetty-gui/src/migrate.rs`

First start under the new name (haetty, formerly ccterm): when the old config file or saved tab sets exist and haetty has none, they are copied; the originals stay. A daemon of the old name that is still running is only reported, never touched: its sessions keep running until its last ccterm window closes (DESIGN.md §3.9). `run` does nothing when the config or state directory is overridden (`HAETTY_CONFIG_DIR`, `HAETTY_STATE_DIR`: tests, scripts). `Report` is for the log and the window's first hint.

### `crates/haetty-gui/src/mcptask.rs`

`haetty mcp --tasks NAME` (stage D1; DESIGN.md §8, design/15 §15.2 (c)): the one tool `task_new { repo, brief, model? }`, present only after `enable(NAME)` (`name_ok`: letters, digits, `. - _`, up to 32 characters, not starting with `-`).

- The checks run here, in the `haetty mcp` process, before `tasks::create`: `listed` (the repository must be exactly the top folder of a `mcp-task-repos` entry, compared as canonical paths; an empty list refuses all; one text for every reason), `plain_brief` (no control character but newline and tab, no format character), the brief at most `MAX_BRIEF` 16 KiB, and `tasks::create_by` with `Some(MAX_OPEN)`: under the tasks folder's lock file it counts the records with `by` set whose worktree still exists (at most 3), takes the next id and writes the record with `by`. `environment_refusal`: not served when an ssh marker and a variable that moves the config, state or socket folder arrive together. A refusal says what, never the list. The daemon enforces only the hold.
- The daemon is reached through `TaskClient` (connected first, so no worktree is made when no daemon runs); the session is made with `CreateHeld`, the task record gets `by=NAME`; when the session cannot be made, the task, its worktree and its branch are removed again (`tasks::remove_with_branch`).
- The title is the first non-empty line of the brief (leading `#` and control characters dropped, 60 characters); the brief is the task's description, as `haetty task new --brief`. `model` is checked by `tasks::flag_value`.
- The answer is JSON: `id`, `branch`, `worktree`, `session`, `state` (always `held`), `by` and `start`, which says whether the person's window starts the worker at once (`mcp-task-start = at-once`) or why that is ignored (the worker command is not the plain `claude` or has a permission option: `tasks::at_once_allowed`).
- A test checks that the source names no `ClientMsg`, `Role`, `Origin` or `StartHeld`.

### `crates/haetty-gui/src/mouse_route.rs`

Where a mouse button's release goes. The title bar's buttons come first, as their press does (`title_press` is the first check of a press after a tab grip, and a grip and a button are never armed together): an overlay open over the terminal (settings, diff, session browser, Hosts, Connections, Lessons, agent records, the palette) never keeps a title-bar button from acting.
- `Overlay::Transfers` (stage DV2) is the transfer form; a release over it goes to the program side like the other screens.
- `Armed.tab_resize` (a tab resize running, `app_tabs.rs`): the left release is `Release::TabResize` (the resize
  ends), any other button's `Release::DuringResize` (ignored, as its press was), except a button the program got the
  press of before the resize (`Armed.program_held`, `Win::held`): its release is `Release::Program`, so `held` and the
  program both see it end.
- `Clicks::press(at, pos, spot, slop)`: whether this press is the second of a double press: the same `Spot` (`Empty`,
  the integrated title bar's free space; `Boundary(uid)`, a tab's grip), within `DOUBLE` (400 ms) and `slop` pixels.
  The title bar (maximize) and the grips (automatic width) share one, so a double press across two spots is none.

### `crates/haetty-gui/src/msgcli.rs`

`haetty send`, `haetty ask` and `haetty handoff` (stage PT, DESIGN.md §8.6): messages between sessions through the daemon's queue, and a hand-over to a new session.

- `COORDINATOR_ENV` (`HAETTY_COORDINATOR`): the coordinating session of a worker made with `haetty task new` or `haetty handoff`; the default receiver of `haetty ask`.
- `ATTACH_ENV` (`HAETTY_ATTACH`): a window started for one session (`haetty handoff --to new-window`, "Move tab to new window") shows only that one (with `HAETTY_WINDOW` it is that window of the set; without, `tabsets::Ask::one_session`).
- `ASK_TIMEOUT` is 110 s, under the 120 s Claude Code gives a Bash command by default, so the command ends before the tool kills it.
- `wait` (in the send options): seconds to wait until the message is delivered or answered (stage PL); `None` returns at once.
- `--host HOST`: the new session is made on that machine (stage R7). `repo` is the folder a new session or worktree starts from when this session has none (a summary sent from another machine).
- `resolve`: a target is a session id, or a task id (its worker's running session). `name_of`: the sender's short name is its task id when it is a worker.
- Messages between machines (stage R8): `route` reads `HOST:TAB` (a host equal to `machine-name` is local); `send_remote` and `ask` wait for the relay's word up to `RELAY_WAIT`, then withdraw the entry and say `not confirmed`. Success is worded `accepted by HOST for TAB; it may still be refused or withdrawn there`. `policy_refusal` names the refusals that a coordinator taken from `HAETTY_COORDINATOR` (not from `--to`) is routed around: `ask` then asks the person, as before R8. `send --cancel` of an outgoing message says it arrives anyway if the window had begun to hand it over.
- `ask`: the question goes to the coordinating session (or `--to`, or only to the person) and the command waits for the answer. Printed answer: exit 0; exit 124 at the time limit (the question is withdrawn); exit 1 when it was withdrawn.
- `handoff` without `--summary`: this session is asked (a message to itself, delivered when its turn ends) to write the summary and run `haetty handoff --summary FILE`. With it, a new session starts with the summary as its first prompt, recorded as a task whose parent is this session (`haetty wait worker ID`).
- `command_word`: a file path as one word of a command line a session is asked to run. Claude Code's shell on Windows is Git Bash, which drops the backslashes of an unquoted word, so the path is written with `/` there, and in double quotes when it holds anything a shell could split or expand.

### `crates/haetty-gui/src/fleetcli.rs`

`haetty fleet [--json]` and the MCP tool's data (stage FL). The local part is read live from the local daemon (the command line as Control, so an ask message makes its session `asks`; the MCP tool as Observe, which has attention only) and only the observable sessions are listed. Each other machine with `ssh-host.NAME.daemon = yes` comes from `fleet-on-HOST.json` in the state folder, written by the window (`save_host`: a temporary file, then rename) and read with `load_host`: it is `connected` (and counts in `waiting`) only when the file's flag is true and its `as_of` is at most 75 s old, else `as_of`; a machine without a file is not listed. `why` is printed for local rows of the command line only; the MCP tool lists only rows whose session it can see (a task of an unobservable session is left out) and no `why`. Read only, never a command line. Exit 1 with `haetty fleet: REASON` when the daemon cannot be asked.

`--self` (stage AD) prints only this machine, for another haetty's choice of a host: `{"self":true,"version","load1","cpus","mem_available","other_running","workers":[{"task","state","seen"}]}` (`own_json`; `parse_own` reads it back). `load1` and `mem_available` come from `/proc/loadavg` and `/proc/meminfo` on Linux; on Windows `load1` is the busy CPUs over one second (`LOAD_SAMPLE`: two `GetSystemTimes` readings, busy share of kernel plus user time times the CPU count, `busy_cpus`, two decimals) and `mem_available` is `GlobalMemoryStatusEx`'s available physical memory; a value that cannot be read is `null`; `workers` lists every observable task of the machine (from the task files, not the 200 rows of the screen); `other_running` is a bare number for tasks of unobservable sessions (no id, title or folder); a worker counts as running unless its state is `verified` or `ended` (`Own::running`). The text form is `load 0.50 · 8 cpus · 8.0 GiB available · 1 worker`.

### `crates/haetty-gui/src/fleetview.rs`

The Fleet overlay's model (stage FL, DESIGN.md §2.1, design/16 §16.3). Pure: no clock, no socket, no file; the window passes the time and the data in.
- `rows(sessions, tasks, asks)`: one row for each task (its session is `coord::task_session`) and for each running Claude Code session no task owns. States, in order: `asks` (attention Ask, or an open ask message), `needs_review`, `blocked`, `running`, `background`, `no_report` (idle), `verified`, `ended`; the words of `haetty workers` plus `ended`. `why` is the first line of a blocked worker's blockers. `Machine::new` keeps at most `MAX_ROWS` (200) rows and counts the rest in `more`.
- `Machine::not_now` (stage AD) is the reason text of a "not now" mark (`a worker did not start: t7`), set by `fleetcli::with_marks` from `dispatchstate::State::reason` when the screen or `haetty fleet` is built (`app_fleet::fleet_machines` after `fleet_judge`, never while the screen is closed). The heading shows `HOST: not now (REASON)` after two spaces on the same line (`head_parts`; `draw` puts it dim after the heading, cut at the width and left out when the heading fills the line); `plain` prints it the same way; `json` has `not_now` (text or null) for each host; the host file form has none.
- `waiting(machines)`: the rows in `asks` or `needs_review` on machines that are this one, connected or tabs-only; a machine shown `as of` never counts.
- `FleetView::key`: `↑ ↓ j k home end pageup pagedown`, `enter` (a `Key::Go(Target)`: host, session, task; on a heading the host only), `w`, `s`, `z`, `escape`/`q`. The selection is kept by host and row id across `set_machines`.
- `plan(now_ms, up)` / `done` / `next_ms`: the asking schedule. `EVERY_MS` 2000, `GIVE_UP_MS` 5000. A host with a question out is asked nothing more; the order is tasks, sessions, then one process count for each running row. A host not in `up` has its queue dropped. A test-only counter (`ASKED`) counts the questions planned.
- `Row::id` is `task:ID` for a task row, else the session id, so a selection survives a task getting its session. `set_machines` drops process counts of rows that ended, are gone or sit on a machine that is not live.
- `json`, `file_text`, `from_file` (`HEARTBEAT_MS` 30000, `FRESH_MS` 75000): `{"hosts":[{"name","host","state","as_of","protocol","workers":[{"session","task","title","state","why","cwd"}],"more"}],"waiting":[{"host","session","task","title","state"}]}`; the file form is one machine with its `as_of` in ms.
- Programs (stage programs): a running session with a program mark and no Claude state is a row like a Claude session (`is_claude` includes it): Asking is `Asks`, Working `Running`, Waiting `NoReport` ("idle"), Done `Verified` ("done"), Error `Blocked` (`program_state`); a Claude state wins over a mark. `Row.program` is the program's name (`codex`); `row_json` adds `"program":"codex"` only then (a Claude row's JSON is unchanged), the host file keeps it, and the text and `plain` views add ` · codex` after the title. "Waiting for you" includes the asking program rows (it lists `Asks` and `NeedsReview`). `app_fleet.rs`, `fleetcli.rs` and the MCP `fleet` tool take the rows from `fleetview::rows` and need no change of their own.

### `crates/haetty-gui/src/orchcli.rs`

`haetty orch ...` (stage OQ1, design/27 §27.4.1): every command of the queue except the runner loop, which `orch run`
hands to `orchrun::run(once)` after it checked `orch = on` (else `OFF`, `orch is off (config: orch = on)`, exit 2).
Exit codes: 0 done, 1 refused or unknown (`haetty orch: <why>` on standard error), 2 a bad line (usage on standard
error), 124 a time limit (`wait::EXIT_TIMEOUT`). `parse(args)` gives `Cmd`; `--help` or `-h` before a `--` gives the
help of `help::sub_help("orch")`, exit 0. `USAGE_LINE` is the usage line, shared with `help.rs`.

- The store is `store_dir()`, `<state dir>/orch` (`haetty_proto::paths::state_dir`, as `tasks::dir`). Every read and
  write goes through `haetty_orch::cell::Cell`: `read` (lock, load and replay) and `write` (the same, then
  `queue::check` with the actor and `apply` on the whole batch, the journal, compaction past 1000 lines, and the
  derived `events.log`). Every read prints the load notes on standard error (`haetty orch: <note>`); a journal whose
  read stopped at a damaged line refuses every write with that note (exit 1) until the line is repaired or removed.
- `actor_from(CLAUDECODE, HAETTY_SESSION_ID)` and `actor()`: with `CLAUDECODE` set and not empty (Claude Code's Bash
  tool sets it) the command acts at grade plan, named `llm`, or `llm-SESSION` when `HAETTY_SESSION_ID` is set
  (`sanitize_name`: letters, digits, `.`, `_`, `-`, at most 64; other characters become `-`; the spec's
  `llm:SESSION` would not pass `queue::check_name`). Any non-empty `CLAUDECODE` counts, not only `1`: the safe side.
  Otherwise it is `Actor::person()`. A cooperative separation like the daemon's roles (design/02: not a security
  boundary). The plan's items wait for `approve --seen V` (person only) and stand in `decisions` as `approve` until
  then.
- `Ctx`: the store folder, the actor, the limits (`config::limits_from_config`), `orch` on or off, the current
  folder, the tasks folder and two functions, `sessions` (the daemon's list, as `haetty workers` reads it) and
  `close` (Control `Close` of session ids, followed by `sync`). `run` makes the real one; `exec(ctx, cmd)` does the
  work, so tests pass a store under `run_dir` and stand-ins for the daemon.
- `add`: `--repo` defaults to the git top level of the current folder (`gitview::find_top`); a given one is made
  absolute and taken to its top level. `--base` defaults to the repository's current branch (`gitview::repo_branch`,
  as `task new`); `@qN` adds qN to `--after` when missing. `--brief FILE` is read at once (a file of at most
  `MAX_BRIEF`, 64 KiB, through `coord::read_brief`) and its text is stored in the item (`Spec.brief_text`) beside the
  absolute path (`Spec.brief`, shown only). The worker is given the stored text, so a change to the file after the
  add or the approval changes nothing until an `edit --brief`. `--host` other than `local` is refused with
  `NOT_LOCAL`, `only local items in this stage`. `--held` is the worker's start mode (`start = held`: only the
  person's click starts claude), not a hold of the item. Prints `qN`, and `(waits for the person: haetty orch show qN,
  then haetty orch approve qN --seen VERSION)` (`queue::approve_hint`, the word `VERSION` as it is, so the person
  reads `show` first) when the plan added it; `--json` prints the item.
- `edit qN`: the flags of add over the item's spec; `--after ''` and `--needs none` clear, `--run` undoes `--held`.
  Paths, the brief's text and the repository are worked out first (`resolve`); the fields are then put on the item
  as the write finds it under the store lock (`edit_ops`, `put_fields`), so a change made in between stays. The
  queue takes the approval back when an item added below grade person is edited; when the person edits such an item
  that was approved, `Approve` is written with the `Edit`, carrying the version after the edit (the item's version
  plus one): `Cell::write` checks and applies the batch in order on a copy, so the `Approve` meets the edited item,
  and the person's own edit does not cost the approval. An edit that leaves the item unapproved prints the same hint
  as add.
- `approve qN --seen V` (the person's; `--seen V` before or after the id; no `--seen=V` form, as no other flag has
  one) writes `Op::Approve { seen: Some(V) }`. Without `--seen`: a usage error, exit 2, `SEEN_MISSING` (`approve
  needs --seen V, the version haetty orch show qN prints`); V must be a whole number from 1, else a usage error too.
  A V that is not the item's version (the plan edited it after the person's `show`) is refused by the queue, exit 1:
  `qN changed after version V: read it again with haetty orch show qN`, and nothing is written. It prints `approved
  qN: STATUS` and then what was approved (`approved_text`): the version, title, repo, base, the brief's path and
  size, and its stored text between `--- brief ---` lines (`BRIEF_RULE`). A later edit by the plan takes the approval
  back, and the runner does not start the item until the person approves the new version.
- `cancel`, `skip`, `accept`, `requeue` write one op each; `requeue` carries `limits.max_attempts`
  (`Op::Requeue { max_attempts }`), so at the limit the item gives up (`gave_up`) instead of starting again. Output:
  `VERB qN: STATUS` with ` (WHY)` when the item has a why.
- `pause qN` and `resume qN`: `Hold` and `Unhold` with the actor's grade, only for an item not started (a started one
  gets the queue's `qN is running: haetty does not interrupt a worker; open its tab`). Output `held qN: STATUS (it
  does not start until haetty orch resume qN)` and `released qN: STATUS`. `pause [--reason T]` and `resume` without
  an item: the queue's brake (`Pause`, default reason `PAUSE_REASON`, `paused`; the reason `stop` is refused there,
  it is `orch stop`'s), `resumed the queue`.
- `stop [--close]`: the brake with reason `stop` (`STOP_REASON`) at the actor's grade; a second stop only says
  `the queue was already stopped by NAME`. It then names the items whose start is under way (`starting: q1, q2`:
  the runner checks the stop again before it makes their task and before it makes their worker, and such a start
  goes back to ready) and lists the live workers (`live_workers`: started, not final items whose task's session is
  not exited, found with `coord::task_session`), or `no live workers`, or `live workers unknown: WHY`. `--close` is
  the person's (`CLOSE_IS_PERSONS`, `orch stop --close is the person's`, under `CLAUDECODE`: exit 1, nothing
  written) and closes those sessions as closing their tabs does: worktree, branch, task record and conversation
  stay. A close that fails prints the live workers and exits 1.
- `list` (`list_text`: one line per item, `id  status  title` and its marks `after`, `needs`, `(not approved)`,
  `(held by G)`, `task tN`, `- why`; then the brake), `show qN` (`show_text`: one row per field, `version` after
  `approved`, then the stored brief text between `--- brief ---` lines), `decisions` (`decide::list`; `action_text` puts the item's id in place
  of `qN`; `nothing waits for the person` when empty) and `status` (`status_text`: on or off, the limits, counts by
  status word in `Status::ALL` order, the brake, the runner from `runner_pid`: `Cell::runner`, a probe of the OS lock
  on `<store>/runner/lock` with the pid from `<store>/runner/lock.pid`; `runs (pid unknown)` when the lock is held
  and the pid file cannot be read; `none` otherwise).
- JSON (`item_json`, `list_json`, `decisions_json`, `status_json`; one line each):
  - an item, keys in this order: `id`, `title`, `status`, `approved`, `version`, `held` (`null`, `"plan"`, `"person"`), `after`
    (`["q1"]`), `needs` (`[{"resource","units"}]`), `priority`, `accept`, `start`, `attempts`, `task`, `branch`
    (`null` until started), `why`, `since_ms`, `by`, `grade`, `repo`, `base` (`main` or `@q1`), `brief`,
    `brief_text`, `host`, `added_ms`. `list --json` is an array of them in id order;
  - `decisions --json`: `[{"item","what","since_ms","action","detail"}]` (`item` `null` for the brake and
    `open_full`);
  - `status --json`: `{"orch","limits":{"active","open","per_hour","max_attempts","start_grace_s",
    "resources":{NAME:N}},"counts":{WORD:N},"brake":null|{"grade","by","reason","stop","at_ms"},"runner":PID|null,
    "runner_runs":BOOL}`.
- `wait qN|any [--until WORDS] [--timeout S]` (`wait_check`, a look each second, default `WAIT_DEFAULT_S` 110 s as
  `haetty ask`): for an item, a status in WORDS (also when it is already there), or any change without WORDS; for
  `any`, an item that comes into one of WORDS (one already there at the first look is no news), or any change or new
  item without WORDS. Exit 0 with `qN is WORD after T s` or `qN: A -> B after T s`, 124 at the limit
  (`timed out after S s: ...`), 1 for an unknown item.
- `log [--follow]`: `<store>/events.log`; `--follow` (`-f`) prints whole new lines each second until its output is
  closed, and starts again from the top when the file got shorter.
- `slot run NAME[:N] [--timeout S] -- COMMAND...` (`slot_run`, `take_slot`, `give_slot`): the item is
  `HAETTY_ORCH_ITEM` (`ITEM_ENV`) when set (not an item id is refused). When that item has started and holds at least
  N of NAME through its own `needs` (`covered`), COMMAND runs at once without a lease (design/27 §27.6.3, the
  nested-run rule of `tools/heavy.sh`), with a line on standard error. Otherwise each try first gives back every
  lease whose pid has ended (`slots::reclaim` with `pid_alive`, in the same write), so a killed holder blocks
  nothing even while no runner runs, then writes `slots::take` as the actor with this process's pid once the units
  fit. An unknown resource, or more units than exist, is refused at once; else it says once on standard error what
  it waits for and tries each second (124 at the time limit, none by default). COMMAND runs with this command line's
  console (`hosts::on_the_callers_console`) and standard streams; then the lease is given back (a lease already reclaimed is no error; a failed give is said on
  standard error and left to a reclaim) and the exit code is COMMAND's (128 + the signal on Unix).
- `pid_alive(pid)` is `wait::pid_ended` is not `Ok(true)`: an OS where it errs counts the pid as alive.
- Tests of `approve --seen` (waiting item 56): the parser takes `approve q4 --seen 3` and `approve --seen 3 q4`, and
  refuses a missing `--seen` (naming `show`), `--seen 0`, `--seen x`, `--seen -1` and `--seen=2` with exit 2;
  `the_persons_edit_of_an_approved_llm_item_approves_the_version_the_edit_makes` checks `edit_ops` and the batch in
  order; the round trip shows the version in `show`, `approved_text` and the item JSON, and a stale approve exits 1
  and leaves the item unapproved until the approve with the version `show` printed.

### `crates/haetty-gui/src/orchrun.rs`

The runner of `haetty orch run [--once]` (stage OQ1, spec decision 5): `run(once) -> (text, exit code)`, in the
foreground. It never answers a permission question, never sends `StartHeld` and starts no daemon. Any grade may run
it, an LLM's command line too (waiting item 55); it starts only what the queue lets start.

- `run`: refuses with `OFF` (`orchcli::OFF`), exit 2, while `orch` is off; opens the store `orchcli::store_dir()`
  with `Cell::open` and holds `Cell::runner_lock` (an OS lock on `<store>/runner/lock`, the pid and time in
  `<store>/runner/lock.pid`) for the whole run; a second runner gets `a runner runs (pid N)` (`runner_busy`), exit 1.
  Then a look every `EVERY` (2 s), or one look and its `summary` line with `--once`. A stop brake (`orch stop`) ends
  it with `STOPPED` ("stopped by orch stop"), exit 0; `orch` turned off meanwhile ends it with `OFF`, exit 2. A look
  that fails (for example a damaged journal) is said once on standard error with `(nothing starts until this clears)`,
  and `the queue is readable again` when it clears.
- A look (`tick`): rereads the config (`config::limits_from_config`); reads the session list through
  `coord::sessions_if_running` (an Observe client named `orch`; `None` when no daemon runs: it says `WAITING` once,
  still sees a stop, and recovers at the next look that reaches the daemon) and `tasks::load_all`. In one
  `Cell::write` as `Actor::Runner` it first puts back the ops an earlier look could not journal (`still_valid`: those
  that still check and apply), checks for a stop and computes `plan` from the state the write loaded. Each
  `Starting` it wrote is performed outside the store lock, then `Started`, `StartRefused` or `Observed ready` is
  written in its own write; when that write fails the op is kept and journaled first at the next look, so a start
  never holds its slot for ever. Standard output gets one line per start (`qN started: task tK on BRANCH, session S:
  qN: title`), refusal (`qN start refused: why`) or start taken back (`qN not started: why; it is ready again`).
- `plan(state, limits, tasks, sessions, recover, alive, now)` (pure): `adoptions` first (a `Starting` without
  `Started` whose task exists after a crash: the newest task titled `"qN: "` created at most `SKEW_MS` (5 s) before
  the start, never one another item owns), then `reconcile::recover` when asked (at the first look, after the daemon
  was away, and when `restarted` sees every orchestrated session gone while their records remain), then
  `step::step`; each op is applied to a scratch copy so the list stays valid in order.
- Observations: `seen` maps each started, not final item to `Worker`: no task record `NoRecord`; no session `Gone`;
  an exited session `Alive` with its report's word when it reported `verified`, `blocked` or `needs_review` (as
  `haetty workers` shows it, so a worker that reports and exits is done, not lost), else `Gone`; a held session
  `Alive{Held}`; a running one the word of `coord::rows(..).word()`, the same as `haetty workers`, with the
  session's `turns`. Lease reclaim uses `orchcli::pid_alive` (`wait::pid_ended`; an OS where it errs counts the pid
  as alive).
- The gate (`gate`, `halt_of`): before the task is made and again after it is made and before the worker is made,
  the runner rereads the config and the queue. It goes on only while `orch` is on and the item is still starting with
  its token and no brake is set. Otherwise (`Halt`): a stop, a pause, `orch` turned off or an unreadable queue gives
  `Observed ready` (the item waits again; its attempt counts); a cancel or skip gives `StartRefused` with
  `cancelled before its start` or `skipped before its start`; another token gives nothing. A task made before the
  second gate failed is taken back with `tasks::remove_with_branch`. A worker made after the second gate is the only
  one a stop or cancel can still meet; it goes on and is listed by `orch stop`.
- A start (`start`, the parts of `coord::make` without the current folder): `job` (title `"qN: <title>"`, the
  repository, the base with `@qN` resolved by `base_of` to that item's branch, the stored brief text `Spec.brief_text`; a named
  host is refused "only local items in this stage"), `make_task` (`tasks::create`, with no sender: a queue task is
  not a tool's task, so the window's `mcp-task-start = at-once` never starts a held one and `haetty mcp --tasks`'s
  open limit does not count it), `tasks::worker_args` and `tasks::prompt`, `coord::spec(.., None)` (no coordinator)
  with `HAETTY_ORCH_ITEM=qN` added to the worker's environment (for `orch slot run`), a Control client's `create`, or
  `create_held` only when the item's start is `held` (the person's click starts it), then `set_observable` when the
  config says so. A worker the daemon refuses undoes the task with `tasks::remove_with_branch` and is refused; when
  the daemon does not answer in time (10 s), the task is kept and `Started` is journaled (`session not confirmed`),
  so the next look sees whether its worker runs (a missing one becomes `lost`) instead of leaving a worker nobody
  tracks. A refused start is never retried by itself.

### `crates/haetty-gui/src/panes.rs`

The pane layout of a window: up to four panes (stage MV1 two, MV2 four; DESIGN §2.1, design/20 §20.4; records
`docs/history/2026-12-24-mv1.md`, `docs/history/2026-12-24-mv2.md`). Pure data and functions, no window code;
`app_panes.rs` and `app_drag.rs` hold the window's side.
- `Panes` holds a layout (column and row edges in units of 1/10000, `ONE_BP`; 1–4 `Cell`s on edge indices that tile
  the area exactly, cell i is pane i), the panes (`Pane { tabs: Vec<TabId>, active }`, by the window's own tab ids),
  the focus and the maximize flag. `Default` is one empty pane. `cells()` and `edges(axis)` read the layout.
- Tabs: `add` appends to the focused pane and makes it active; `add_to(pane, id)` appends without changing the active
  tab (a restore); `remove` takes a tab out and clamps the active index the way the window's `after_removal` does (a
  pane may become empty and stays); `select(id)` makes a tab active and focuses its pane; `select_index(pane, i)`;
  `cycle(step)` within the focused pane.
- Layout acts (each clears maximize): `split_focused(split)` halves the focused cell (reusing an inner edge nearest
  the midpoint, else a new edge at the midpoint) while fewer than `MAX_PANES` exist; the new empty pane comes after it
  and takes the focus. `close_focused` gives the freed cell to a neighbour covering a whole side, else to the
  neighbours tiling a side (left, right, up, down), appends the tabs to the first of them, removes unused edges.
  `apply(Preset)` (`Columns(1..=4)`, `Grid`, `Rows(n)`) merges the panes beyond the preset into its last pane, keeps
  the focused tab in front, adds empty panes, and does nothing when the layout is already that preset with equal
  sizes. `step(area, min, grow)` moves the focused cell's right (bottom) edge, or its left (top) edge at the window's
  side, by `STEP_BP` (5 %), clamped at `min` columns or `MIN_ROWS`; `equalize` spaces every edge equally; both do
  nothing while maximized or folded. `with_edge(area, min, edge, at)` is the layout with that edge's separator at
  cell `at` after the same clamp (None when nothing would change).
- Focus and tabs: `neighbour(pane, dir)` (the cell across that side overlapping the span, the one holding the span's
  midpoint first), `focus_dir`, `move_active(dir)` and `move_to(id, pane)` (the tab is appended, becomes active, the
  focus follows it). `toggle_max` / `maxed` (false with one pane).
- Tab drops: `drop_target(id, pane, zone)` is the effective `Zone` (`Row`: move into the pane; `Half(dir)`: split
  there; a half on four panes becomes a move; nothing on the tab's own pane, or a half there when it is its only tab);
  `drop_tab` applies it (left and up put the new pane before the one split). `zone_in(rect, col, row)` (the first row
  is `Row`, else the nearest side by the diagonals) and `zone_rect(rect, zone)` (the outline).
- `place(area, min) -> Shown { panes: Vec<Placed { pane, rect }>, lines: Vec<Line { sep, edge }>, folded, maxed }`:
  every separator takes one column (row); boundaries `floor(e × content / 10000)`, clamped in order to `min` columns
  (`MIN_ROWS` rows) when the area allows; two equal columns give MV1's geometry exactly. `need_cols(min)` is
  `nc × min + nc − 1` with `nc ≥ 2` column intervals, `min` for rows only, 0 for one pane; `folds` (columns only,
  all or nothing) and maximize show the focused pane alone over the area. `Shown::seps()` lists the separators;
  `edge_at(col, row)` the edge under a cell (a joint belongs to its column edge). `sidebar_docks(window, sidebar,
  need)`: the window minus the sidebar still gives `need`.
- Tab sets: `layout_line()` is the `#layout` line (`cols=… rows=… cells=x0,y0,x1,y1;… focus=N`, fractions with up to
  four digits; None for one pane; MV1's two lines for two equal panes); `layout_line_with(rows)` adds `panes=` (each
  row's pane) for three or four panes. `row_panes(line, column)` takes `panes=` when it has one valid entry per row,
  else the 0/1 column. `from_saved(line, &[(id, pane)])` rebuilds the layout (a missing, invalid or unknown-cells
  line, or one that would leave a pane empty, gives one pane with every tab in order). Maximize is not saved.

### `crates/haetty-gui/src/procview.rs`

The Processes overlay (stage TM, DESIGN.md §2.1, design/16 §16.5): the processes of the active tab's session, read by the daemon of its machine only while this screen is open (once a second), and one key that ends the selected one for the person. Greys only. The model holds no clock and sends nothing: the window passes the time in and does the asking.

- `EVERY_MS` (1000): how often the list is read while the screen is open. `KILL_WITHIN_MS` (5000): how long the daemon waits for a second request before it sends KILL. `GIVE_UP_MS` (5000): a question without an answer is asked again after this long.
- `ProcView::new` with `at_once`: ending is `TerminateProcess` (Windows), with no TERM first.
- `due` / `due_now`: nothing is asked while an answer is awaited; a closed screen (`None`) asks nothing, so nothing is read then.
- `next_ms` is when the window should next wake: the next read, or the end of a TERM note.
- `ended` takes the daemon's answer to the last `End`: the signal it sent, or why it sent none.

### `crates/haetty-gui/src/programcolour.rs`

The colour that names a tab's program (setting `program-colour`, README "Tab colour and tab names for these programs"). The colours are one table; nothing is read from the program.

- `ProgramId` (GUI side, not on the wire): `Claude`, `Agy`, `OpenCode`, `Codex`, `Grok` (Grok Build, which Cursor's CLI now is). `name()` is the short program name (`claude`, `agy`, `opencode`, `codex`, `grok`) a tab is named by; `of_kind(ProgramKind)` maps a program mark's kind.
- `PROGRAM_COLOURS: &[(ProgramId, Rgb dark, Rgb light)]` is the table, the only place to change a colour. Dark column: Claude `#d97757`, agy `#4e8ff8`, Codex `#10a37f`, Grok `#e8e8e8`; light column: Claude `#c2410c`, agy `#1d4ed8`, Codex `#047857`, Grok `#4a4a4a` (white is invisible on a light theme, so the light column has a dark grey).
- `OPENCODE_CANDIDATES`: A violet `#8b5cf6` and B magenta `#d946ef` (same value in both columns, at least 3:1 on both). The table's OpenCode row uses A until the person picks.
- `colour(id, background)`: the light column when the background's luma (`0.2126 r + 0.7152 g + 0.0722 b`) is 128 or more, as `chrome::theme_for` decides, else the dark column.
- `of_program(path)`: by the file name, case-insensitive: `agy`, `agy.exe`, `opencode`, `opencode.exe`, `codex`, `codex.exe` and for Grok `grok`, `grok.exe`, `gork`, `cursor-agent`, `agent-host`; `agent` or `agent.exe` only when a folder of its path is `.grok` or `cursor-agent`. Claude is not here (`settings::is_claude`).
- Tests: every colour is at least 3:1 on its column's backgrounds (the three built-in themes for dark, `#ffffff` `#fafafa` `#f0f0f0` for light, with `render/contrast.rs`), white would vanish on the light ones, the column switch at luma 128, one row per program, the file-name table.

### `crates/haetty-gui/src/ps.rs`

`haetty ps [--json] [SESSION]` (stage TM): the processes of the running sessions of the local daemon, asked of it as Control (the person's own command line gets command lines; the MCP tool and Observe never do). Nothing is read until the command runs.

### `crates/haetty-gui/src/reftest.rs`

Reference-frame ("golden image") tests: fixed window states rendered offscreen with the CPU painter and compared with committed images in `tests/reference/<os>/`.

- `HAETTY_UPDATE_REFERENCE=1` writes the references (and `fonts.txt`, the font fingerprint) instead of comparing.
- `HAETTY_REFERENCE_DIR=dir` replaces `tests/reference` (a test binary copied to Windows still has the Linux `CARGO_MANIFEST_DIR` built in).
- No references for this OS, or other fonts than the ones they were made with: the test says why (`reftest: skipped, …`) and passes. Since stage FP the Linux references are made with IBM Plex Mono and IBM Plex Sans KR, so a machine or run missing either of them (Plex Mono from the system's package, Plex Sans KR on kramers a per-user install in `~/.local/share/fonts`, hidden from a run whose `HOME` is a test folder) skips every Linux frame and passes without comparing anything. The gate does not catch a skip: a run meant to compare must find no `reftest: skipped` in its output.
- Every run writes `<name>-actual.png` to `output_dir`, which is `reftest-<os>` in the test run's directory (`haetty_testkit::run_dir`, cleared at the start; never the real home), plus `<name>-diff.png` on a mismatch; the first line printed names it (`reftest: output in …`). Only an explicit update writes into the reference directory itself (the `.ccrf` files and `fonts.txt`).
- Format (`.ccrf`): `CCRF1 <w> <h>\n`, then runs of `u16` LE count and `r g b`, row-major.
- Tolerance: more than `MAX_DIFF_FRACTION` (0.05 %) differing pixels fail; a channel delta above `MAX_CHANNEL_DELTA` (48) fails however few pixels differ, since a glyph moved by one pixel changes few pixels but by a lot. Slightly different anti-aliasing on a few pixels passes.
- Fixed inputs: default theme (DESIGN.md §2.2), 13 pt at 96 dpi (`PX`), clock `NOW_MS` (2026-11-05 12:00:00 UTC), status panel `PANEL_COLS` 25 (the app's minimum), default padding 10 / 6 logical px.
- Scenes cover: title bar with integrated decorations, the docked sidebar, orchestrator worker tabs, the settings button and panel, the Updates group, underline kinds and hyperlinks, the inline diff (`cc_block`, `inline`, modelled on Claude Code 2.1.330's edit block), and selection.
- `refpanel.rs` (a child module of `reftest`, stage LY2) builds `layout-panel-workflow`, `layout-panel-todo`, `layout-panel-folded` (30 rows, 140 columns, the panel in the sidebar at the right) and `layout-panel-short` (16 rows: the panel gives up rows first, the top's Agents and Log titles keep a dim count), each also in `haetty-classic` and `ibm-5153-cga-black`. The data is read through the real path: `paneltail::Tail` over a hand-made transcript written to the run folder (`reftest-panel-N-VIEW`, a task list with `addBlockedBy` for the Workflow frames, one `TodoWrite` for the To-do frame); the sidebar is `sidebar::draw` and the panel `paneldraw::rows`, joined by `paneldraw::assemble` as the window does. Stage LY4 added `layout-panel-diagram` (a box-drawing flow in a file, one over-wide line cut at the edge) and `layout-panel-todo-file` (checkbox lines, a heading and a note line as they are), stage LY3 `layout-graph` (the graph over the chat area with the Workflow panel beside it, the second step selected and mirrored in the panel, an inferred agent link drawn as the dotted mark); the file views' text goes through `paneltext::from_bytes` and a config built with `UserFile::of`. Stage LY5 added `layout-panel-program` (a program view named `video` at 30 fps whose last frame is the testkit's picture at step 25, drawn through `ProgDraw` into the 13 body rows) and `layout-panel-program-confirm` (the same view before the person's Enter: the dim line `run: testpicture 30 · Enter`). All exist also in `haetty-classic` and `ibm-5153-cga-black`; no existing frame changed.
- `refstrip.rs` (a child module of `reftest`, stage LY1) builds the git strip scenes `layout-strip-narrow` (140 columns, strip 12, sidebar 42) and `layout-strip-wide` (170 columns, strip 40), each also in `haetty-classic` and `ibm-5153-cga-black`: the strip is `gitstrip::draw` of `gitstrip::read` on a fixture repository made in the run folder (`reftest-strip-N`) with `git` and a fixed identity and fixed commit dates, so the short ids repeat (two branches, a merge, a tag); the chat is `screen_in`, the sidebar `refpanes::sidebar_panel`. No scenes without `git`.
- `refpanes.rs` (a child module of `reftest`, stage MV1) builds the two-pane scenes: `panes-two` (Cols, sidebar docked, left pane focused with two tabs, right pane unfocused with a hollow cursor), `panes-rows` (Rows), `panes-narrow` (folded: the focused pane alone with `2/2`), `panes-empty` (an empty focused pane); each also in `haetty-classic` and `ibm-5153-cga-black`.
- `refpanes::mv2_scenes` (stage MV2) builds the four-pane scenes with the real `Panes::place`: `panes-three` (three columns at 250, the sidebar undocked by the need rule, the middle pane focused), `panes-grid` (2x2, the `┼` joint), `panes-tee` (the right column split down, `├`), `panes-max` (four panes, pane 2 maximized, `2/4`), `panes-drag-sep` (the separator drag's outline at 60 % with `pane-min-cols` 40), `panes-drag-tab` (the drop box over the right half of the right pane), `panes-dock` (two rows, the diff docked beside the focused bottom pane); each also in `haetty-classic` and `ibm-5153-cga-black`. They are registered in `scenes()`; a unit test builds them and checks their sizes, a joint, an outline corner, the mark and the dock's first column.
- `deviceslook.rs` (a child module of `reftest`, stage DV): the ignored test `update_devices_dumps` writes the DV pictures to `HAETTY_LOOK_DIR` in IBM Plex Mono and the three themes: the sidebar with the Devices section (`dv-sidebar-{wide,short,shorter}-{color,grey}-THEME`: favourites planck, dirac, pauli; pauli connected with a transfer word, dirac asking, planck dropped, kdh02 recent and online, phone off), the transfer form (`dv-transfer-{pick,typing,question,running,list}-THEME`, `running-narrow` at 64 columns) and the Hosts screen with `*`, `s`, `g` (`dv-hosts-{wide,narrow}-THEME`). Not reference frames: they are not in `scenes()`.

Ignored tests that write look dumps (not compared); run with `HAETTY_LOOK_DIR=docs/look`:

```text
HAETTY_LOOK_DIR=docs/look cargo test -p haetty-gui update_mark_dumps -- --ignored
HAETTY_LOOK_DIR=docs/look cargo test -p haetty-gui update_selection_dumps -- --ignored
HAETTY_LOOK_DIR=docs/look cargo test update_inline_dumps -- --ignored
HAETTY_LOOK_DIR=docs/look cargo test -p haetty-gui update_sessions_dumps -- --ignored
HAETTY_LOOK_DIR=docs/look cargo test -p haetty-gui update_connections_dumps -- --ignored
HAETTY_LOOK_DIR=docs/look cargo test -p haetty-gui update_tailnet_dumps -- --ignored
HAETTY_LOOK_DIR=docs/look cargo test -p haetty-gui update_hosts_dumps -- --ignored
HAETTY_LOOK_DIR=docs/look cargo test -p haetty-gui update_lessons_dumps -- --ignored
HAETTY_LOOK_DIR=dir cargo test -p haetty-gui --bin haetty update_tab_width_dumps -- --ignored
```

- `update_mark_dumps` (stage PU, U5): two ways a window with shell tabs only could show a newer version: (a) the palette's "Updates" (built), (b) a dim `↑` at the right end of the tab bar (a mock, not built).
- `update_selection_dumps` (stage PX): selection in the three built-in themes (a stream over a line with Hangul, a rectangle) and inside the diff overlay. The same function writes `docs/look/pd-*.png` (stage PD): each inline-diff scene as Claude Code draws it and as haetty redraws it, and the plain one in the three themes.
- `update_sessions_dumps`: `docs/look/p4-sessions-*.png` (stage P4), the session browser wide and narrow in the three themes, and the filter being typed; `r4-sessions-hosts-*.png` (stage R4), rows of other machines.
- `update_connections_dumps`: `docs/look/p5-connections-*.png` (stage P5), the Connections screen wide and narrow in the three themes, a removal armed, and the sidebar's Tools section.
- `update_tailnet_dumps`: `docs/look/t1-*.png` (stage T1·P-R1), the Hosts screen with Tailscale's line wide and narrow, armed, its exit-node list with the command Enter runs (wide), and SSH tabs marked from OSC 7501, in the three themes.
- `update_hosts_dumps`: `docs/look/p6-*.png` (stage P6), the Hosts screen wide and narrow, and an SSH tab whose connection dropped, in the three themes.
- `update_lessons_dumps`: `docs/look/pl-*.png` (stage PL), the correction mark, the Lessons section and a summary line, the note line and the Lessons overlay, wide and narrow, in the three themes; with PT's message marks (the tab's `✉`, the sidebar's `messages` line).
- `update_tab_width_dumps` (`reftabs.rs`, a child module of `reftest`, stage TABW, design/24): `tw-<scene>-now.png` and `tw-<scene>-new.png` for each tab-row scene, the row as origin/main drew it (`old_bar`: an equal share `(cols / n).clamp(6, 32)` and the old host and `/clear` rules, kept only here for the comparison) and as `tabwidth::layout` draws it: one tab with the integrated title bar, two tabs (and the waiting one active, `b-two-tabs-active-waits`), six tabs with every mark, a host and the `/clear` hint (plain and integrated), 8 and 14 tabs in 100 columns, long Hangul and Latin names (default max 60 and max 40), two panes, 50 and 48 columns (plain) and a folded pane with `2/2` in 50, manual widths. Default theme, 3 rows (4 for panes). The candidates for the person's approval of §24.9; no reference frame.
- Sample builders: `hosts_ts_sample` (a machine in both sources, one from the config, one offline device), `connections_sample` (servers in three scopes, counts, two hook events), `sessions_sample`, `sessions_hosts_sample` (stage R4, design/14 §14.7: a host with an open link and one whose last list is shown `as of` its time), and the tab builders `remote_tab_parts`, `remote_tab_marked`, `remote_sidebar_parts` (stage R3), `ssh_tab_parts`, `ssh_status_parts`.
- `dump_scene_grids` (ignored, stage FP) writes each scene's inputs as text, without loading fonts, so two checkouts can show that re-recorded frames changed only through fonts: same grids, other frames. It writes `<name>.grid` for every entry of `scenes()`: line 1 `cols rows`, then each row's text (`Snapshot::row_text`: spacer cells left out, trailing blanks trimmed), then the scene's `Snapshot` (`{:#?}`, every cell with its colours, flags, width and link, the cursor and the modes), its `Preedit` and its hover link. `inputs.txt` beside them holds what every scene shares: the theme, `Look`, `padding()`, focus, `PX`, `NOW_MS` and `PANEL_COLS`. The directory is `HAETTY_GRID_DIR`, else `reftest-grids` in the test run's directory. Compare two dumps with `diff -r`:

```text
HAETTY_GRID_DIR=/tmp/grids-a cargo test -p haetty-gui dump_scene_grids -- --ignored
```

- `update_glyph_dumps` (ignored, FP's glyph work) renders the symbols IBM Plex Mono lacks or clips (`GLYPHS`: ○ ◌ ● □ ▸ ▾ ⚙ ✓) into `HAETTY_GLYPH_DIR` (nothing without it): `glyph_scene()` (`GLYPH_LINES`, a git graph with merge rings and connectors, ◌ beside ○, the others among text) at 11, 13 and 14 pt times scales 1, 1.25, 1.5 and 2 (`glyphs-<pt>pt-x<scale>.png` and a 4× `-zoom.png`), and every entry of `scenes()` whose text holds one of them at the reftest's 13 pt (`scene-<name>.png`). Since the drawn symbols it writes one folder per look: `font` (`Symbols::FONT`, the look before 2026-12-26), `draw` (`Symbols::DRAW`, the default), `draw-arrows-font`, `draw-gear-font` and `draw-check-ceil` (✓ unfitted, cell width rounded up), each with `cells.txt` (the cell size at every size and scale); only `font` and `draw` get the `scene-*` files. Its first commit (`b2b90a2`) used only what the reftest had and wrote the one look of its checkout into the folder itself, so it can be cherry-picked onto an older checkout to render the same scene there:

```text
HAETTY_GLYPH_DIR=/var/tmp/glyphs/a cargo test -p haetty-gui --bin haetty update_glyph_dumps -- --ignored
```

- The PNG writer `png_wh` makes uncompressed RGBA PNGs (stored deflate blocks) for people to look at, so size does not matter.
- Stage G5: the scenes `git-remote` (a host header, three repositories of it, one a worktree, their states and the selected one's log) and `git-remote-down` (the same host with the link lost: dimmed rows, `as of`, the header's line), both from `gitscreen::tests` and in the Git screen's wide size, greys only. The existing Git scenes are unchanged.
- `update_programs_dumps` (`#[ignore]`; `HAETTY_LOOK_DIR=dir cargo test -p haetty-gui update_programs_dumps -- --ignored`): `programs-working|waits|asks|done|error-<theme>.png` (a tab bar with a shell tab and an agy, an OpenCode and a Codex tab in that state, the sidebar's lead line) and `programs-all-<theme>.png` for the three built-in themes, from made-up data. No `.ccrf`, no scene, nothing under `tests/reference/`.

### `crates/haetty-gui/src/relay.rs`

The window's relay for messages between machines (stage R8, design/16 §16.2). `Relay::start(host, link, own_name, endpoint)` opens its own Control connection to the local daemon, registers as the relay of `host` there and of `own_name` on the far daemon (over the link), and runs one thread: each message either daemon pushes is resolved on the other side (a session id, or a task id through that daemon's `ListTasks`) and handed over as a message from the sending machine; the result goes back to the daemon that holds the message. One message at a time, so order is kept; nothing is stored here. Before each hand-over it reads the entry again and passes a message that was withdrawn meanwhile (`still_queued`); a hand-over whose answer never comes is reported `not confirmed: it may have arrived`, not as a refusal. `HAND_OVER_WORST` (53 s: five calls of at most 5 s and an 8 s `ListTasks`, each possibly waiting 5 s behind another request on the shared link) is what `msgcli::RELAY_WAIT` (60 s) must exceed. The far name is taken first; when a stale connection of an earlier link still holds it, `Relay::start` returns a relay that is not `registered()` and retries every 3 s (30 times) while the stale one goes. The reply address sent is `reply_tab`. Dropping the `Relay` or losing either connection ends it. It has no path to `Origin::Human` or any input call (a source test, and `tests/messages.rs` lists the file). Started by `Win::start_relay` when a link comes up and `ssh-host.NAME.messages` is not `off`; `Link::lost` and `Link::failed` drop it.

### `crates/haetty-gui/src/remote.rs`

The local side of `haetty bridge` (design/14 §14.4, stage R1): the `ssh` command that starts it on a host, refused unless the person wrote `ssh-host.NAME.daemon = yes` (decision 17), and `haetty remote check HOST`.

- `remote_bridge(observe)` is what ssh runs on the host: the haetty a remote install links (`~/.local/bin`, not always on a non-interactive `PATH`), else the one on `PATH`, without a display. A haetty older than 0.8.0 has no `bridge` and would take the word for a program to open a window for (with X forwarding, on this screen); without a display it ends at once. POSIX shell words; a Windows login shell is served by `remote_bridge_in`; a fish login shell is not served.
- `remote_bridge_in(shell, observe)`: for a Windows host (Windows' own OpenSSH server runs the command through its `DefaultShell`, `cmd.exe` unless set) the same choice in that shell's words: the haetty that `tools\install-stable.ps1` installs (`%LOCALAPPDATA%\Programs\haetty\current`), else the one on `PATH`.
- `bridge_command`: `ssh [haetty's config arguments] -T -- HOST <remote_bridge_in>`. It is refused, with the reason, on a host whose `ssh-host.NAME.daemon` is not `yes` and on one whose ssh config sets a `RemoteCommand` (ssh would refuse both).
- `check`: through the bridge as an observer, the remote daemon's protocol and its sessions. When ssh has no console window it waits at most `WITHOUT_WINDOW_FOR` (30 s), since a question of ssh's (passphrase, password, new host key) would wait there for ever.
- The Windows-only test runs the words of each Windows login shell as Windows' own OpenSSH server starts it (cmd: `cmd.exe /c "WORDS"`; PowerShell: its `-c` argument) and the POSIX words by Git's bash, with stand-ins for haetty that note their arguments, in folders with a space and Hangul in their names. Each must start exactly one haetty, with exactly `bridge` (`bridge --observe`).

### `crates/haetty-gui/src/remote_install.rs`

`haetty remote install HOST [--activate]` (stage R5, design/14 §14.8): copies this haetty's own release (its version and commit, the signed manifest checked here with the update's keys) into `~/.local/opt/haetty/<version>-<commit>/` of a host that has `ssh-host.HOST.daemon = yes`, and links `~/.local/bin/haetty` there when no haetty is linked yet or with `--activate`.

- Only on the person's Enter; no sudo; no daemon is stopped; nothing outside `~/.local/opt/haetty/` and that one link is touched.
- The ssh runs are the person's own ssh (`hosts::config_args`, no `-o`). Their command lines, the files' bytes and any password are never printed or logged.
- `TARGET` (`x86_64-linux`) is the asset target copied to a POSIX host. `refusal` says why a host is not installed to, from `uname -sm` (`parse_uname`); a Windows answer there is a POSIX sshd on Windows (MSYS, Cygwin), not served.
- glibc: `parse_glibc` reads the line after `uname -sm`'s, `glibc 2.39` (getconf) or the first line of `ldd --version`; none for musl or anything else. `parse_ver` takes `2.39` or `2.2.5`; anything else (`PRIVATE`, `2.x`) is none. `glibc_needed` is the highest `GLIBC_x.y` an ELF64 little-endian file needs (its `.gnu.version_r`), none when it needs no glibc. `release_glibc` is the highest over the release's ELF files, which must include `haetty`. `glibc_refusal` explains why a host cannot run it.
- `folder_name` gives `0.8.0-1a2b3c4d5e6f`, the remote folder. `plan_text` is shown before Enter.
- The remote steps, in order: `cmd_exists` (exit 0 when the final folder exists), `cmd_prepare` (empty `NAME.part`; an earlier unfinished one is removed), `cmd_put` (standard input as one file of `NAME.part`), `cmd_executable`, `cmd_sums` (`sha256sum` of the files, read by `parse_sums`), `cmd_finish` (read-only files and folder as `layout::put_version` leaves them, then the rename into place), `cmd_discard` (removes this run's own unfinished folder), `cmd_link` (prints `set`, `kept` or `notfile`). `installed_file` is the `INSTALLED` file's text (the layout's own).
- `is_enter`: a bare Enter; `bytes_read` 0 is the end of the input. `run` returns the exit code; every line goes to `out`.
- `Kind` (from `ssh-host.HOST.shell`: `posix` is `Posix`, `cmd` and `powershell` are `Windows`, design/14 §14.15) picks the command set, the asset target (`x86_64-linux` or `x86_64-windows`), the shown folder and link (`~/.local/...` or `%LOCALAPPDATA%\Programs\haetty\...`) and whether there is an executable step (POSIX only). `copy` and `link` run the same steps for both. A POSIX probe that fails the way cmd or PowerShell fails ends with `remote_install_win::shell_hint` (exit 2); any other failure but ssh's own adds `shell_maybe`. `ssh_own_failure` is exit 255 with one of ssh's own lines (`ssh: `, `kex_`, `Connection …`, `Permission denied`, `Host key verification failed`, a refused, reset, timed-out or unresolved connection): cmd's own failure also exits 255. `parse_sums` drops a line's trailing `\r` (PowerShell's lines end in CRLF). `first_error_line` is what a failed step shows, at most `ERROR_SHOWN` (500) characters: the first non-empty line of its standard error, or, when the error came as PowerShell's CLIXML (`#< CLIXML`, found anywhere in the text, so an ssh warning before it does not hide it), `clixml_error`: the first error record's `<S S="Error">` pieces joined as they are (Windows PowerShell 5.1 wraps a message at 120 columns into several pieces, so a long path would cut the cause off) up to its location line (`At line:N char:M`, or a localised line of the same shape) or its `+` lines, with `_xHHHH_` escapes decoded and PowerShell 7's colour codes dropped; a location line is any piece whose second word ends in `:N` (a line number) and, when it has a third, that too, so a module path split by the wrap (`At C:\…psm1:10`) also ends the message. The steps run under `powershell` (5.1); PowerShell 7's errors, with a leading code line, would read worse.

### `crates/haetty-gui/src/remote_install_win.rs`

The Windows command set of `remote_install` (design/14 §14.15): each step is a PowerShell script sent as `command`, `powershell -NoProfile -NonInteractive -EncodedCommand <base64 of UTF-16LE>`, so the same line works when the host's OpenSSH runs it through `cmd.exe` or through PowerShell, and haetty quotes nothing for either.

- Every script starts with `$haettyStep = 'NAME'`, then sets the console's output to UTF-8 inside `try` (Windows PowerShell 5.1 otherwise sends its errors in the code page, 949 on a Korean Windows), stops on the first error, exits 3 when `LOCALAPPDATA` is empty, and works under `$env:LOCALAPPDATA\Programs\haetty` only (the layout of `install-stable.ps1` and the in-app updater). No script starts a process, a task or a service, or writes the registry or `PATH`.
- `probe` prints `os=`, `build=`, `arch=`, `localappdata=`, `current=` (`none`, `junction NAME`, `folder`) and `elevated=`; `parse_probe` reads them, `refusal` refuses anything but Windows on `AMD64`, build `MIN_BUILD` (17763) or later, with `LOCALAPPDATA` set.
- The steps: `exists` (exit 0 when the version folder exists), `prepare` (an empty `.NAME.partial`, an earlier one removed), `put` (standard input copied byte for byte into one file through `[Console]::OpenStandardInput()`), `sums` (`Get-FileHash`, printed as `sha256sum` prints), `finish` (the files read-only, then the rename, exit 4 when the folder appeared meanwhile), `discard`, `link` (`set`, `kept` or `notfile`; with `--activate` the junction is swapped through `current.new.<pid>`, and when that rename still fails the old junction is made again; a real folder is never touched). Both renames go through `Move-Haetty`, and the restore of the old junction through `Retry-Haetty` (both in `MOVE`), which tries again every 100 ms for 2 s on access denied or a sharing violation, as `layout.rs` does; the restore's own failure is ignored and the swap's first error is the one shown. Removing the old junction is tried again the same way; when it still fails, the new `current.new.<pid>` is removed and the old `current` stays. Before it looks at `current`, `link` removes every `current.new.<pid>` whose process has ended (`STALE`): one a held swap could not remove is gone at the next install's link step; one of a live run stays.
- `plan_text` is the Windows plan: the build, the folder, the rule for `current` (with `--activate`, that the Start menu's haetty follows), what stays untouched, the credentials a daemon started over ssh lacks, and for an elevated account the line on the elevated daemon. `looks_like_windows` (cmd's, Windows PowerShell's and PowerShell 7's "not recognized", and Windows PowerShell 5.1's parse error on `&&`), `shell_hint` and `shell_maybe` serve the POSIX probe's failure.

### `crates/haetty-gui/src/render/boxdraw.rs`

Box drawing (U+2500–U+257F) and block elements (U+2580–U+259F) drawn procedurally so lines meet exactly at cell edges, whatever the font.

- `ARMS`: arms of U+2500..=U+257F as "up right down left" weights: 0 none, 1 light, 2 heavy, 3 double; `x` = drawn by a special case.
- `draw` draws `c` into the cell `r`; `light` is the light stroke width in pixels; returns false if the character is not handled here.
- Dashed lines are `(count, heavy, vertical)`. Quadrant bits: 1 upper-left, 2 upper-right, 4 lower-left, 8 lower-right.
- Arms extend to cover the crossing stroke so joints have no gaps. Rounded corners ╭╮╯╰ are a quarter circle joining the centre lines with distance-based antialiasing; ╭ is canonical, the others mirror it.
- Tests check that the leftmost and rightmost columns are lit on the same row, so lines in neighbouring cells join, and that ┌ meets ─ and │ at the same pixels.
- Desktop scenes (stage RD1, not registered as reference frames): `desk_picture` draws a synthetic desktop (a panel, three windows, text-like blocks; never a real screen) at 1536x864; `desk_tab_scene` and `desk_pane_scene` compose the tab and the split-pane screens and return the cell rectangle where the picture goes; `render_pictures` is `render` plus the image layer. `desktop_scenes_put_the_picture_only_where_a_picture_is_shown` checks the geometry. `update_desktop_dumps` (`#[ignore]`) writes `rd1-desktop-{tab,tab-hint,opening,consent,closed,pane,hosts}-{wide,narrow}-{theme}.png` to `HAETTY_LOOK_DIR` for IBM 5153 CGA, haetty classic and IBM 5153 CGA (Black) with IBM Plex Mono; skipped without that font. Run: `HAETTY_LOOK_DIR=DIR tools/heavy.sh --label X -- cargo test -p haetty-gui --bin haetty update_desktop_dumps -- --ignored`.

### `crates/haetty-gui/src/render/canvas.rs`

A 0RGB pixel buffer (softbuffer's format) with clipped fills and blending. `set_clip` restricts all drawing to a rectangle intersected with the canvas. `mix` is `a` over `b` with coverage `alpha` (0..=255). `to_ppm` writes binary PPM (P6) for frame dumps.

### `crates/haetty-gui/src/render/contrast.rs`

`minimum-contrast` as Ghostty does it (`src/renderer/shaders`: `contrasted_color`): when text and its background have a WCAG 2.0 contrast ratio below the minimum, the text becomes white or black, whichever contrasts more with that background. 1 (the default) changes nothing.

- `luminance` is WCAG 2.0 relative luminance (sRGB, linearised); `ratio` is the contrast ratio, 1–21.
- `exempt` (Ghostty's `isGraphicsElement`, `noMinContrast`): graphics characters (box drawing, block elements, legacy computing symbols, Powerline) are left alone; colour emoji ignore the text colour anyway.
- The table in `assets/themes/README.md` is the output of `cargo test -p haetty-gui contrast -- --nocapture`.
- The test pins the figures the user quoted (Blue 1.85, Bright Black 2.21) and the selection case: `#141414` on the `#4e4e4e` fill-in.

### `crates/haetty-gui/src/render/image.rs`

The image layer (stage RD1, design/28): a `haetty_desktop::canvas::Canvas` (0RGB, row-major) drawn into a pixel rectangle of the window. The same code runs on Linux and Windows.

- `Image { rect, picture, dirty, full }`: `rect` is in window pixels; `dirty` are the picture's pixel rectangles changed since the last frame; `full` asks for a complete redraw (a new picture). A picture whose pixel count is not `width * height` draws the background only.
- `Scaler::new(fw, fh, rw, rh)` fits the picture in the rectangle keeping its aspect ratio, centred (`area` is x, y, width, height inside the rectangle, and `deskinput.rs` maps a click through it); the rest is the letterbox in the theme background (`snap.default_bg`). `None` for any zero size. Tables `xs` and `ys` map a destination column or row to the source (`d * from / to`, floor); `ImageState` keeps one scaler per image and rebuilds it only when a size changes.
- Scaling down by less than 2x, and every upscale, is nearest neighbour. At 2x or more (`k = min(fw / dw, fh / dh)` >= 2) each destination pixel is the rounded average of the `k x k` source block at its mapped position (clipped at the picture's edge).
- `source_to_local` maps a dirty source rectangle to the columns and rows it can change in the rectangle (exact: a destination pixel is hit when its source block overlaps the rectangle). `ImageState::draw` redraws only those and returns their bands `[y0, y1)` in window rows for the renderer's damage. Rows the cells repainted (`painted`) are redrawn from the picture in the rectangle's full width, since the row painter clears the whole window width; `full` redraws everything.
- A rectangle partly outside the canvas is clipped; an empty one draws nothing. Nothing here panics on a malformed picture or rectangle, and pixels are never logged.
- Tests: exact pixels for 1:1, the 2:1 box average, nearest upscaling, the letterbox colour, the dirty-to-band mapping, repainting under cell rows, malformed input. `bench_full_and_one_tile` (`#[ignore]`, `-- --ignored --nocapture`) times a 1920x1200 picture in a 1280x800 rectangle, full and one 64 px tile.

### `crates/haetty-gui/src/render/mod.rs`

Drawing. `Renderer` is what the window code talks to; the CPU backend (`soft::SoftRenderer`) paints with `paint::Painter` into a pixel buffer and hands it to softbuffer. Another backend (e.g. OpenGL) only has to implement the trait.

- Sizes are physical pixels: cell size, `PaddingStyle::min` (left/right and top/bottom), `resize`, and `set_font_px` (point size × scale factor × 96/72).
- `Scene::dirty` has `len == snap.rows`; `Scene::full` repaints everything, padding included. `Scene::hover_link`: the hyperlink under the pointer has its cells underlined (a link is not marked otherwise).
- `Preedit::cursor` is the caret inside `text` as a byte range; `None` draws no caret.
- `PaddingStyle::debug` (`HAETTY_DEBUG_PADDING=1`) paints everything outside the grid red, to tell application padding from window-manager frames.
- `set_look` takes the theme's renderer colours and `minimum-contrast` (a theme reload); `set_fonts` takes other fonts (`font-family` while running). Both make the next frame repaint everything.
- `Scene::images` (stage RD1): pictures drawn over the cells, see `render/image.rs`; empty for every screen but a desktop.
- `text_glyph` reports whether the fonts draw `c` as a single-colour text glyph (the settings button, DESIGN.md §2.4). `monospace_families` feeds the settings panel's list. `memory` is heap memory held, for the log.

### `crates/haetty-gui/src/render/paint.rs`

Window-independent CPU painter: snapshot rows → pixels in a `Canvas`.

- `Metrics` are derived from the primary face at the current size, in pixels: `baseline`, `underline` and `strike` are tops measured from the top of the cell; `stroke` is the line thickness for underline, strikethrough, box drawing and the bar cursor. The underline sits below the baseline by the font's offset (`abs`, since sign conventions differ between fonts and swash versions).
- `Look` is the theme's colours that belong to the renderer: `cursor_text` (text under a block cursor; `None`: the cell's background), `selection_bg` (both selection colours `None`: the cell's colours swapped), `min_contrast` (1–21; ≤ 1 is off).
- `paint_row` clears the whole window-wide band of the row first, so a row can be repainted alone (a test checks that repainting row 1 on a full frame gives an identical result). Passes: 1 backgrounds, 2 glyphs and decorations, 3 non-block cursor shapes (hollow when unfocused), 4 IME preedit over the cells at the cursor. A hyperlink shows underlined only under the pointer (DESIGN.md §2.2). The active tab gets a thin rule in the text colour along the bottom edge (the font's stroke: 1 px at 100 %, 2 px at 200 %).
- Combining marks after a base character are drawn at the same origin; ZWJ sequences and variation selectors are not composed. Glyphs are clipped to the cell span so one never spills into a neighbour that may be repainted without it.
- `paint_vertical_padding` paints the padding above or below the grid, with the colours of the nearest row when extending applies; returns the band (y, height), height 0 when there is no such padding. Left/right padding always extends (`side_color`). `extends_vertically` follows Ghostty's `extend` heuristics: not on the primary screen when the row has a cell with the default background, or a powerline glyph; prompt rows (Ghostty's third case) are not known here (no shell integration yet). `cell_bg`: inverse applies, haetty's selection does not.
- Wide cells: `Fit` is the size a glyph is rendered at and the horizontal offset of its origin, so fallback-font glyphs fit a span of `n` cells (`fits` is keyed on `(face, glyph, span, synth_bold)`). `plain_fit` scales glyphs wider than the span down and centres narrower ones on their advance. `wide_fallback_fit` (Hangul, kana, ideographs, CJK punctuation from a fallback face) scales the face so its syllables fill the two cells, as wide as the primary font's two cells (fallback CJK fonts are designed for a 1 em ideograph). The scale is capped so tall glyphs stay inside the cell height on the primary baseline; a glyph that still overflows (measured on its actual drawn ink, including `synth_bold`) is shrunk. Hangul syllables and ideographs are centred on their actual drawn ink (`centre_on_ink`); other glyphs on their advance, which keeps punctuation where the font designed it. Primary faces (a font that already has two-cell Hangul) and colour faces are not touched (`None`).
- `resolve_fit`: a wide glyph from a fallback family's real Bold that would be fitted smaller than the same glyph of its Regular face, and with less ink, is drawn with the Regular face emboldened. If the emboldened outline would have to shrink, the regular mask is struck twice at Regular's size (`GlyphKey::strike`: how many extra columns the two cells have room for, `strike_in_span`). Tests: `real_bold_hangul_gives_way_to_emboldened_regular_only_where_it_would_be_smaller_and_lighter`, `synthetic_bold_never_has_less_ink_than_regular`.
- `face_scale`: two cells over the advance of the syllable 한 (else the ideograph 水), reduced until its tall reference glyphs of that script fit the cell height; `None` when the face has neither. Hangul faces are sized by their Hangul. Never smaller than the font's own size when that already fits. `face_scales` caches it per fallback face.
- A colour bitmap strike that comes back larger than asked is scaled down to the requested size (nearest neighbour); a colour glyph not requested is reduced to a plain mask.
- `underline`: patterns follow the window's x, so they run on across cells. Double lines are a stroke apart, moved up when the cell is too short; the wave is one per cell width, as high as two strokes (at least 2 px).
- `colors_with`: a selected cell takes the theme's selection colours that are set (as Ghostty's `selection-background` / `selection-foreground`), the rest from the cell. The theme's selection text colour is used only when its contrast with the selection background is not lower than that of the cell's own text colour (IBM 5153 CGA: `#141414` on `#4e4e4e` is 2.21:1, the default text `#cecece` 5.29:1, so selected default text stays `#cecece`).
- `set_fonts` drops the caches and measures the metrics again. `memory` gives glyph cache and font state sizes, for the log.
- Tests need a system font and are skipped when none is found (e.g. a minimal CI image). They check:
  - `minimum-contrast` 4.5 with IBM 5153 CGA: the program's blue text (1.85:1) turns white, but haetty's own cells keep their colours (the tab bar's `?` mark in colour 9, 4.02:1; the status row's dim labels, 3.55:1; the settings button's cell, DESIGN.md §2.4, stage PS).
  - Hangul from a fallback face in a wide cell fills most of the two cells, is centred and stays inside the cell height at 11 pt, 14 pt (96 dpi) and two more sizes. Run with the platform's fonts: with Plex installed (kramers) IBM Plex Mono + IBM Plex Sans KR; without Plex, Linux DejaVu Sans Mono + Noto Sans Mono CJK / Nanum (hide Noto and set `HAETTY_FONT_DIR` to test Nanum), Windows Cascadia Mono + Malgun Gothic. Hinting can make a larger size 1 px narrower (Malgun Gothic 글 at 14.67 and 15.67 px), hence the 1 px tolerance.
  - `fallback_hangul_stays_inside_its_span` (stage FP; runs only when the primary is IBM Plex Mono and 한 comes from IBM Plex Sans KR, and prints a skip otherwise or when no fonts load): 가한글똠뷁쀍읽ㄱㅎㅏㅢ, regular and bold, at 11, 13 and 14 pt and scales 1, 1.25, 1.5 and 2, each drawn wholly inside its two cells (`0 <= x`, `x + w <= 2 * cell_w`, `0 <= y`, `y + h <= cell_h`), so nothing of a proportional fallback is clipped at the span's edge.
  - A primary font with its own two-cell Hangul (Noto Sans Mono CJK here, D2Coding for users) is drawn exactly as before: no scaling, no shift. Box drawing in a wide span is still drawn procedurally.
  - Padding extension on a 2x2 grid (extend, alternate screen, extend-always), including the uneven leftover pixels.

### `crates/haetty-gui/src/render/shapes.rs`

Symbols IBM Plex Mono lacks, drawn in the cell like box drawing so they fit Plex Mono's one-cell width (FP's glyph work, [record](../history/2026-12-26-fp-draw.md)). The default since the person's pick of 2026-12-26: `Painter::new` starts with `Symbols::DRAW`, and nothing switches it in the product (no variable or setting). `Symbols::FONT` (every symbol from the fonts, the look before) and `Painter::set_symbols` exist in tests only, for the glyph dumps and the painter test.

- `Symbols`: `circles` draws ○ ◌ ● □, `arrows` ▸ ▾, `gear` ⚙; `fit` places ✓ (and ▸ ▾ ⚙ when they come from a font) by its ink: centred in the cell, shrunk when its ink is wider or taller than the cell (`Painter::symbol_fit`). `drawn(c)` and `fitted(c)` say what applies to `c`.
- `frame`: the shared metrics. The centre's x is half the cell width; its y is the horizontal box-drawing line's axis (`boxdraw::centred(h, light) + light / 2`), so a ring meets `─` in the neighbouring cells. The radius is half the cell width (so the ring reaches both side edges on the line's rows), capped by the distance to the top and bottom. `light` is the box-drawing light stroke (`Metrics::stroke`). When the cell width and the stroke have different parity, the centre is half a pixel right of `│`'s axis.
- `draw`: ○ a ring of stroke `light`; ● a disc of the same radius; ◌ the ring cut into eight dashes centred on 0°, 45°, …, half of it inked; □ a square outline of stroke `light`, inset `max(1, round(w / 10))` from both sides, centred on the axis (rounded to a pixel); ▸ ▾ filled triangles 0.64 w across and 0.55 w long, centred on the frame's centre; ⚙ eight teeth from 0.72 r to r around a hole of 0.32 r. Coverage is 4 × 4 supersampling. Nothing is drawn outside `r`. Returns false for other characters.
- The painter draws a shape only for a one-cell span in text presentation (`⚙` with VS16 stays an emoji), with nothing after the character but VS15.
- Tests (no fonts; cells of IBM Plex Mono's proportions, 0.6 × 1.3 em, and one pixel wider, at 11, 13 and 14 pt times scales 1, 1.25, 1.5 and 2, strokes 1 to `ceil(px / 14)`): every shape's ink stays inside its cell (drawn into a larger canvas); ○ ● ◌ have their ink centroid on `─`'s axis and at half the width, within half a pixel of `│`'s axis, and ○ has at least 224 of 255 at both side edges on every row of `─`; ○'s stroke is `light` on the axis row and its centre is empty; ◌ has 35–65 % of ○'s ink and at least six dashes around the ring; ● covers ○; □ is hollow and centred; `what_each_set_draws_and_fits`.
- `paint.rs`'s `symbols_stay_inside_their_cell_at_every_size_and_scale` (with the platform's fonts): with `DRAW`, `DRAW` but the gear from the font, and the arrows and gear from the font, at 11, 13 and 14 pt times the four scales, each of the eight symbols alone between two empty cells leaves both neighbours blank and has ink; a font-drawn one (✓, and ▸ ▾ ⚙ in the other two) has its whole ink inside the cell with left and right margins within 1 px. It prints the ink of ✓ as fonts place it today at 13 pt (0..11 of a 10 px cell with Plex Mono) and, with the cell width rounded up, unfitted, at every size.
- `Painter::set_ceil_width` (tests only) rounds the cell width up instead of to the nearest pixel, for the comparison in the record.

### `crates/haetty-gui/src/render/soft.rs`

CPU renderer: paints into an owned `Canvas` and copies it to a softbuffer surface.

- The canvas is the back buffer and always holds the complete current frame. softbuffer's buffer is never assumed to hold the previous frame: its `age()` says how many frames old its contents are (0 = unknown), and the bands changed in that many frames are copied; everything when the age is unknown or older than the kept history. Only the current frame's bands are passed as damage to `present_with_damage`.
- `HISTORY` (4) frames of damage are remembered, newest first; `None` in it is a full frame. `Bands` are vertical bands `[y0, y1)` covering the full window width.
- `bands_to_copy(age, current, history)`: `None` means copy everything. Cases tested: age 0 or a full frame copies everything; age 1 copies the current damage; age 2 (Wayland double buffering) copies current plus previous; a history that reaches a full frame, or an age older than the history, copies everything.
- Images (stage RD1): after the cell rows are painted, `ImageState::draw` blits `Scene::images`; its bands join the damage. A change in the list of images (count, rectangle or picture size) makes the frame full (`layout_changed`), so a vanished or moved picture is repainted by the cells.
- `stale`: the contents must be redrawn completely (size, font or padding changed). Top and bottom padding follow the first and last row (extend). The optional `dump` path writes every frame as PPM (debugging), via a temporary file and rename so readers never see a half-written file. The rectangles of desktop images are painted over with the background in the dump (a real screen is never written to disk) unless `HAETTY_DUMP_DESKTOP_PRIVATE_XVFB` is set, which only `scripts/e2e/desktop.sh` does for its synthetic desktop.

### `crates/haetty-gui/src/run.rs`

`haetty run` and `haetty log`: a command run quietly, its output kept in a run log, and the log read in parts.

```text
haetty run [--summary-lines N] -- COMMAND [ARGS...]
haetty log [FILE] [--grep TEXT] [--lines A:B] [--tail N]
```

- `haetty run` runs COMMAND with an empty standard input. Its standard output and standard error go to a new log under `<state dir>/runs/`, in the order they arrive. The terminal gets the command's own exit code, the time, the log's path, the error and warning lines (the first ten, `ERROR_LINES_SHOWN`), and the last N lines (ten by default). Lines are cut at `SHOW_CHARS` (200) characters in the terminal; the log keeps them whole.
- `haetty log` selects the lines that contain TEXT, the lines A to B (1-based, inclusive), or the last N of what was selected (the last 50 by default, `DEFAULT_LOG_TAIL`, when there is no selection). FILE is a path, or a name in the runs folder. Without FILE it lists the saved logs, newest first.
- Retention: 14 days (`KEEP_DAYS`) and at most 50 logs (`KEEP_LOGS`); each run removes the older ones (`prune`).
- A log is named `<13-digit time>-<pid>-<command>.log`; the time is milliseconds since the Unix epoch (`STAMP_LEN` 13).
- A log holds what the command printed and its command line. A password or token that a program prints, or takes in its arguments, is in the log: keep that in mind before sharing one.
- `looks_like_error` matches `ERROR_WORDS` (cargo, rustc, pytest and most tools) in any case.
- `pump` reads a pipe line by line; the newline (and a carriage return before it) is not sent.

### `crates/haetty-gui/src/selection.rs`

Text selection (stage PX): ranges by session row number (`Scrollbar::dropped + offset + y`, so a range keeps its text while output pushes it up), word and line extension, and the text a range copies. No window state: rows come from a `Rows` source (the screen, else the daemon).

- `Selection` keeps where the press was, where the pointer is and by what unit it grows. `span` is the anchor's own word or line (double or triple click), kept while the head moves.
- `bounds` gives the first and last selected cells, both included. A press and release on one cell selects nothing (`is_empty`). `drop_before` shrinks the selection by rows dropped from the scrollback, or removes it when nothing is left.
- `word` finds the word (or the run of one boundary character) across soft wraps; `line` the logical line, its rows joined by soft wraps.
- `text`: rows joined by a soft wrap join without a newline; a hard line end loses its trailing blanks; a rectangle gives one line per row. `piece`: a blank cell is a space, a wide character's second cell nothing.

### `crates/haetty-gui/src/sessionview.rs`

The session browser (stage P4, DESIGN.md §2.1): Claude Code's conversations from their transcripts, grouped by project, most recent first. Grey only; nothing in it reaches the program. Bodies are never shown: the name (haetty's, Claude Code's, its generated title or the start of the first prompt) and numbers.

- `Line` is a row as text, dim, strong, selected, and the dim host column's start and width in characters.
- Where a conversation is now: `Open` (a tab of this window by index, or of another window with `None`), `Detached` (running in the daemon without a window, its session id), `Unintegrated` (a claude without haetty's integration in a tab of this window, stage PH, found by its project).
- `parent` is the conversation that made this one (a worker's coordinator), when it is in the list. `host` and `as_of` (stage R4): another machine's conversation, and when that host's list was received (Unix ms) for a host without an open link, shown as `as of HH:MM` (`host_label`: `as of HH:MM UTC`).
- Keys: `Open` goes to the conversation's tab or continues it in a new tab; `Fork` continues it as a new conversation (`--resume ID --fork-session`) in a new tab; `Diff` shows its last file change in the diff screen.
- `agent_lines`: the agents a conversation started (`<transcript stem>/subagents/agent-*.meta.json`), their kind, newest first. `ago` gives "5m", "3h", "2d"; `count` gives 950, 12.3k, 4.5M; `home_short` shows the home folder as `~`. `set_items` keeps the selection on its conversation.

### `crates/haetty-gui/src/settings.rs`

The settings panel (DESIGN.md §2.4, §3.16): every key of `crate::config::SETTINGS` the panel shows, in groups, drawn over the screen area like the diff view. It keeps only its own state (group, selection, an edit, a list, a search, the messages). Values come from a `Source` and changes go out as `Effect`s the window carries out (`Win::settings_effect`): it never writes a file or touches a session itself.

Keys: ↑/↓ move, Tab / Shift+Tab change the group, Space or ←/→ change an on/off or a choice, ←/→ step a number, Enter edits (or opens the list of a choice, a theme, a font), typing a digit starts a number's input, `/` searches every group, `r` puts the selected key back to its default, Esc closes (or leaves the edit, the list or the search first). Mouse: a click selects (a group, an item; on a value it acts as Space or Enter), the wheel scrolls.

- `Source::value` is the value in effect as the file writes it ("" = from the theme or the platform); `on_command_line` says the key was given on the command line, so the file's value would not apply.
- `Effect::Set` sets a key (`None`: back to the default), applies it and writes the config file. `Preview` shows a theme as the theme list moves, writing nothing; `EndPreview` shows the theme in effect again after the list was left without a pick. `Update` (stage PU) is an update action the person chose, only from keys and clicks (`Win::settings_key` / `_click`).
- The Updates group (DESIGN.md §2.4, §3.17): the window fills `UpdateView` in before each frame (`SettingsPanel::set_update`): current version, newer version and date, its CHANGELOG section, why it cannot be installed here (a dev build, no write permission, too old, no key), progress, installed-and-waiting version, the rollback version, the last check, what a restart would cut short, tabs that close and reopen, and a note after an automatic rollback. Updates comes first in the group order while a newer version is out.
- Restart or Roll back needs a second press (`confirm`); with a permission question or a working worker open, the first press moves the selection to Later instead.
- The release notes are read-only: arrows scroll, anything else leaves.
- Layout: two columns when the width is at least `TWO_COLUMNS` (64); a narrower panel has a one-line group list (`group_line`). An open list shows below its item, or above it when there is no room (`list_place`).
- `label` turns `window-padding-x` into "Window padding x". A font or theme name not in the list is offered as the typed name. `commit` takes an IME commit (Hangul in a font name, a search). `draw` returns the text cursor while typing.

- The password store's rows (design/22, KC1) sit in the Advanced group. They are the store's state, "Make the
  store", one row per item, "Add a password" and "Delete the store", and they follow `KcView` from
  `app_keychain`. Removing an item and deleting the store take a second Enter.
  - Adding is two steps: the label (`Mode::KcLabel`), then the password in `Typed` (`Mode::KcSecret`). The password
    is drawn as "typed, not shown", without its length.
  - A sudo or ssh item has a third step (KC2's second part): Enter after the password gives `KcCmd::Scan`, and the
    page `Mode::KcBind` covers the list with the host, the port, the key's type and fingerprint, the command that
    prints the same on the host, and what the comparison is worth. Enter on it gives `KcCmd::Bind` only when a key
    was found and the whole page fits the panel (`bind_fits`); Esc stores nothing. `b` on a stored sudo or ssh row
    opens the same page for that item. A row that is not bound reads `stored · not bound`. The sentences are listed
    in design/22 §22.6 and are drafts until the person has approved them.
  - Esc, a click or closing the panel drops the typed text. `KcCmd`'s `Debug` shows only the command, never the
    label.

### `crates/haetty-gui/src/sidebar.rs`

The sidebar (DESIGN.md §13.3, stage PH H2; replaces the status panel): on the right, the terminal's own background, a 1 px low-contrast line on its left, no boxes. Sections top to bottom: Lead (session, model and effort, context, limits, cost), Agents, Files, Workers, Log, and a footer (folder and branch, last update). A shell tab shows its folder, branch and git change summary, then the same Workers and Log. Greys only; an agent waiting for a permission answer gets the colour-9 `?`, usage at 80 % / 95 % the state colours of §2.2. Nothing blinks.

- Stage LY2: `Hit::Panel` (the panel's title row) and `Hit::Step(id)` (a panel line); the panel itself is `paneldraw.rs`, joined by `app_panel.rs`. Item 42 of the waiting list (approved): a section that has a title but no room for a row keeps its title with a dim count, never an empty one, and no section loses its title while a title fits: `gap_for_title` leaves out the blank row before a section's title when that blank row would take the last one, and the Log, which used to vanish unless three rows were left, shows its title with its line count when fewer are left (with room as before its title is unchanged). This applies with the panel off too.
- Every section folds except the Lead and the footer.
- `WorkerRow::at` is the full host of the row's tab (`host` is the short name that is drawn); `Hit::Worker(at, session)` carries it, so a click selects the tab of that host, and only a row of this computer attaches or starts a worker without a tab.
- `WorkerRow::held` (stage D1): (hint, title) of a held worker: the row reads `– t5 ` then the hint `held · by NAME · click to start` (`· at-once ignored` before the click text) in the dim grey, then ` · ` and the outside title (control and format characters dropped, `tasks::plain`), so a long title is what gets cut; the row's `Hit::Worker` click starts the worker (`Win::sidebar_act` sends `StartHeld` with `Origin::Human`) and opens its tab. A held session is listed with the task's detached workers; `Win::start_held_at_once` does the same for `mcp-task-start = at-once` (once per session, only for a task with `by` set and a worker `tasks::at_once_allowed`).
- `Hit` is what a click on a sidebar row (or Enter on it in the overlay) does: open an agent's record, a worker's tab, a file's diff, write the answer to a worker's open `haetty ask` (`Answer`), the correction note line (`Note`, stage PL), the Lessons overlay, a task's summary file read-only (`Summary`), the session browser (stage P4), Connections (stage P5), Processes (stage TM).
- `docked_cols`: the docked sidebar's columns (with its line), or 0: shown, and a window of at least `min_cols` (and room for 40 terminal columns). `Win::panel_cols_if(shown)` is its one caller in the window; `panel_cols` asks for the active tab, `panel_cols_for(i)` for another one, so each tab's terminal has the width of its own choice before the person switches to it. In a split window every tab has the active tab's.
- `TabSide` (a tab's `side`): `person` is this tab's own choice (saved with the tab as `show` or `hide`), `off` that its program's kind is turned off (`sidebar-on-KIND`, `tab_kind`, `TAB_KINDS`). `folded` the last answer of `Fold` for it. `arrive` settles `off` and `folded` when the tab becomes active (`off` also for every tab when the setting changes) and says whether the terminals must be measured again, which is so at each change of the active tab; `hidden_shown` is the answer for a tab that is not in front. Known: in a split window with a kind turned off, moving the focus between panes resizes all of them. A tab that comes back with its own choice is measured when it opens and again when the choice is put back, so its program can get one resize more at the start. `press` says what Ctrl+Shift+S does: the window's choice for every tab (which drops the tabs' own), or this tab's with `sidebar-key = tab`, a kind turned off or a folded tab.
- `narrow(window_cols, min_cols, width, shown)` (P9): true when the sidebar is shown but `docked_cols` is 0, so it can only open over the terminal. Pure, from the window width and the settings only; `App::sidebar_narrow` feeds it the same inputs as `panel_cols`.
- `SHOWN_DONE` (6) finished agents are shown before "+ N earlier". `TOOLS_SHOWN` (4) MCP servers are listed by name in the Tools section; the rest are counted (`tools_count`: "3 MCP · 12 skills").
- Model fields: `root` is the folder as given (file paths under it are shown relative to it); `unintegrated` is the reason line shown when `claude` runs in the tab without haetty's integration (stage PH, H1), none when it does not: `why_unintegrated` gives "PATH, an absolute path or an alias", or "claude-integration is off" when the window started with that setting off (the value its tabs are made with; a tab made earlier under the other value and attached again can get the wrong reason, `SessionInfo` does not carry it); `bare` is the command word of a claude the proxy leaves bare on purpose (`Bare`, Linux), drawn as a dim note over three short lines and only when `unintegrated` is none; `proxy_missing` (Windows, stage PW, W4): the daemon's proxy folder (`<run dir>\bin`, `haetty_daemon::Config::default_for_user`) has no `claude.exe`, so shell tabs have no `claude` proxy (`proxy_missing_in`; judged by what the daemon made, not by the window's own folder: a window started from a build's `deps` copy has no `haetty-headless.exe` beside it while the daemon's has; `ProxySeen` keeps only "found", so a folder the daemon makes after the window's first draw is seen, and once found the window does not look again); shown only while the tab has no `claude` (`proxy_warning`); `host`, `bridged`, `status_only` (stages P6, R2, T1·P-R1) describe SSH and bridged tabs, the last meaning marks come from OSC 7501; `selected` is the keyboard selection, an index into the returned hits, drawn as `›` before the row.
- The footer takes the last rows when the height allows; its last part keeps its room and earlier parts are cut on the left. In the Agents section a detail is cut from the left, so a file name's end stays; the tool's name stays.
- `short_model`: `claude-haiku-5-5` becomes `haiku`. `inbox` is the inbox line of a Claude Code tab (stage PT). `git_line` shows a shell tab's git changes only inside a repository.
- Devices (stage DV1): `Section::Devices` is the last section, under Log and above the footer; `draw_with(m, devices, w, h, g)` draws it from `&[devices::Device]` and `draw(m, w, h, g)` (test builds only: the reference scenes and tests) is `draw_with` with none; the reference scenes drawn through it (`claude-sidebar`, `sidebar-focus`, `lessons-sidebar`) compare identical to the frames made before DV1, which is the proof that no device draws what the sidebar drew before; the window calls `draw_with`. Its rows are taken out of Log's room first (`devices::fit` before Log; Log keeps its last lines that fit). `Hit::Device(key)` is a device row. The keyboard selection keeps a device row's dot (column 2) in its colour and turns the rest normal grey as on every row.

### `crates/haetty-gui/src/sidebar_devices.rs`

The Devices section's drawing, a child module of `sidebar.rs` (`#[path]`), so it uses `Out::line`, `gap` and `section_title` (stage DV1).

- `draw(o, devices, fit)`: nothing, the title with its counts (folded: `▸ Devices  5 · 2 connected · 1 asks`, cut from the right), or the title with the count and one line per device: the table's glyph in its tone (`tone`), a space, the label in normal grey, the right-hand text dim and right-aligned (`devices::fit_row`), hit `Hit::Device(key)`.
- Tests draw through `sidebar::draw_with`: no device or a hidden section draws no Devices line and no device hit, rows sit under Log above the footer, the dots of both tables, a selected row keeps its dot, the space steps and folding, the width rule. `tone` maps every `Accent` to its palette colour, and every tone of `LOOK` and `LOOK_GREY` to a colour of its own.
- `Model.program` (`ProgramLead { header, attention, fields }`): the program template for a tab running agy, OpenCode, Codex or Grok. In a shell tab's sidebar it is drawn as: the folder, the header (`codex · working · 2m 10s`, from `Tab::program_header(now)`: short name, state word, `clock(now - since_ms)`; the accent colour only when it asks, idle and done dim, working normal), the model line, the branch and Git lines, then the recent lines. `ProgramFields { model, mode, commands, files }` are the four field slots, the merge point for the later haetty-agy: whatever fills `Tab.activity` (today `DaemonMsg::ProgramActivity` from Codex hooks) fills them, and the drawing needs no change. The model line is `model M · MODE`, `model M` or `mode MODE`; `commands` and `files` are a dim label with at most `PROGRAM_RECENT` (5) lines under it, newest first, a command cut at the width, a file's name without the folder prefix and cut at its left. A slot with no data draws nothing, not even its label; the Git lines are the existing branch and `N changed +a -r` lines, drawn only when `Model.branch` or `Model.git` has data, and the Files section of changed files is the existing one. `clock(ms)` is `45s`, `2m 10s`, `1h 05m` and is read when the sidebar is drawn anyway: no timer of its own.
- `Fold` (setting `sidebar-fold-empty`): `settle(on, active_tab, empty)` decides only when the active tab's id differs from the last one decided (a switch of tab, a closed tab, a window's first tab, `forget()` after the setting changed) and keeps the answer until then; the `empty` closure is not even called for the same tab, so an event in the active tab (a field arriving, the mark changing) can never change the layout (DESIGN.md §2, "events never change the layout"). With the setting off it is never folded. Tests: both values, the same tab with any later emptiness, a switch, and the setting turned off.

### `crates/haetty-gui/src/sudo/`, `app_sudo.rs`, `sudocli.rs`

`haetty sudo` (design/22 §22.4, stage KC2). The window shows the confirmation line and asks the security key. **A shipped build then ends the request as refused with `the run is not opened yet` and starts no program**: the runner is compiled for tests only.

- `sudocli.rs` is the command line: `haetty sudo [--host HOST] -- COMMAND WORDS…`. `--host` comes first and takes `HOST` or `USER@HOST`; the words after `--` are taken as they are. It reads the tab from `HAETTY_SESSION_ID` and the folder from the current directory, sends one `SudoRequest` as a Control client named `sudo` and waits. `done` turns the outcome into the two streams and the exit code: a run gives the command's output and code (1 when a signal ended it or the run was cut), everything else is one line on stderr and code 1 (`haetty sudo: refused: REASON`, where the reason of a refusal before the touch is the one sentence `the request cannot be confirmed in this window` unless the cause is one of the four of design/22 §22.4; `haetty sudo: failed: REASON` for a host that was tried after the touch and gave no login; `… refused: not confirmed in 2 minutes`, `… the stored password was refused`, `… interrupted: the command may have started and its end was not seen`). The host and the words are kept in `wire::Secret`, so no `Debug` text shows them.
- `sudo/mod.rs`: `target` accepts a host of letters, digits, `.`, `-`, `_` and `:` that starts with a letter or digit, with an optional user of letters, digits, `.`, `-` and `_`. Nothing that could be an option of ssh passes. It is built from `keychain::plain_name` with `MAX_HOST` and `MAX_USER`, the function and limits `Label::place` uses, so a name is judged the same when it is stored and when a request names it; `sudo/plan.rs` has the test that walks one table of names through both, with the one known difference (an IPv6 address in brackets can be stored and cannot be asked for yet).
- `sudo/plan.rs` (shipped: it is what the line shows). `Plan::resolve` turns a request into user, host, folder and words, or the name of the cause (`Unfit`). The host is the request's or, without one, the remote tab's; the user is the one sudo item the store has for that host, or the one named as `USER@HOST`; the folder is used only for a remote tab's own host and must be an absolute path. A word or folder with a control character, an invisible or direction-changing character, or white space other than a space is refused. The host word may carry `:PORT`; it is brought to the label's form (`Label::canonical`, so `:22` is dropped) and the item is found by that text being the same, with nothing looked up elsewhere. An `Unfit` is one of twelve names and holds no text of the request or the store. They are decided in this order, the first six before the store is looked at: the words, a `--host` word that is no name or whose port is no port, a window that is not on Windows, no system ssh (these two come in as `Asked::machine`), no host named in a tab of this machine, a tab whose own name is no host name (`TabName`), a Windows host, the folder, no store, no item, several users, not bound. `Unfit::says` is what the requester reads: six have a sentence of their own (`haetty_proto::client::SUDO_WORDS`, `SUDO_HOST_NAME`, `SUDO_NOT_WINDOWS`, `SUDO_NO_SSH`, `SUDO_NO_HOST`, `SUDO_WINDOWS_HOST`), every other name gives `NO_ITEM`, which is `haetty_proto::client::NO_SUDO_FIT`, the one sentence. `Unfit::shows` is what the person reads in the notice row (design/22 §22.4, DESIGN §2): a `Notice` with the whole sentence and, where the sentence carries the host's name, a second form without it; `Notice::rows(cols)` gives the first that fits as one dim right-aligned row, or none. The names in a row are the request's host word (or the tab's own name) after the check that makes it plain, and the user the request named; nothing of the store. `Notice` has no `Debug`, `Display` or `Clone`. `word()` quotes one word: a run of characters without `'` or `\` goes in single quotes, and each `'` and `\` is written outside them with a backslash, so a POSIX shell and fish read the same word. `command()` is the one text for both the line and the run. `waiting`, `held` and `with` give the rows of the line (one row, or the two-row form) as coloured parts; `held(seconds, cols)` is `waiting` with `a new command · the key is asked in N s · Esc: refuse` in the place of the keys; `waiting` and `held` give none when the command does not fit. The user, the folder and the words are in `wire::Secret`.
- `sudo/line.rs` (shipped): `Line`, the state machine of the confirmation line, with the time passed in. A request waits 2 minutes from its arrival (D7). `tick` asks for the key (`Effect::Open`, with a turn number and what is left of the 2 minutes) only after the line was drawn in a focused window for half a second without a break, and takes the request back (`CancelOpen`) when the line is no longer drawn. Esc refuses; no other key confirms anything. The line also remembers how often a request ended without a touch that counted (`gone` while it waited or while the key was asked, the 2 minutes, Esc, a key that gave no answer, a waiting request dropped because its line does not fit): the next request within 10 minutes, whichever tab asks, gets a hold of 5 s, doubled with each such end up to 60 s, `tick` asks for the key only after the line was seen for the whole hold without a break, `rows` shows `Plan::held` with the seconds left, and `counts` gives those seconds; only a key's answer that counts forgets the count, and the hold is served once (design/22 R10). `opened(now, id, turn, given, shown)` is the key's answer: a stale turn is ignored; without the key the request ends `not confirmed with the security key`. With it, a line made by `Line::closed()` ends the request with `the run is not opened yet`; only a line made by `Line::open()`, which exists in test builds only, answers `Running`. `granted` gives `Effect::Run` only in the state `opened` left, so a grant without the key's answer does nothing. A window that cannot show a request answers `Pass`: with `SUDO_LINE_TAKEN` when another request is on the line (looked at before anything else), with `Unfit::says` for an `Unfit`, with the one sentence when the command is too long for this window. For the last two it keeps a notice (`Noted`: the request's id, its tab and the `Notice`) unless a line or a line's result is shown; `rows` gives the notice's row when there is no line. A notice asks nothing and ends nothing: `tick` and `gone` leave it, a request that fits replaces it, a later refused one replaces its sentence, and `key` takes it away for any key, answers nothing and does not swallow the key. `session` names the tab of the line or of the notice, and `noted` the id of the noticed request. A run that ended with its code unread shows `ran, exit code not read`, and one that was cut short `may have started; its end was not seen` (tests only, like every result of a run). `Ended::Failed { text, alarm }` (tests only, like `Ended`) is a host that was tried after the touch and gave no login: the sentence goes to the requester as the reason of `failed` and onto the line. `Ended::Told { text }` is the one refusal after the touch whose sentence the line shows too (the item lost its host key meanwhile): it stays `refused`.
- `sudo/window.rs` (shipped): `Desk` holds the line, the port of the client that asked and the store's worker for the key, sends the line's answers, and cancels the worker; it takes the link of a request the line accepted or noticed, so the row is drawn in the tab that asked; `key` reads the clock itself for the line's count (the adapter passes none); `tick` also says whether the line did anything or the shown second of a hold changed, which is when the window composes again (a line that ran out of its 2 minutes, a notice for a command that is too long, the countdown before the key); `asks_to` turns a client's sudo events into `In`; `items` reads the item names of a store file with their marks; `machine` names why this machine cannot run a request, if it cannot (`Unfit::NotWindows`, or `Unfit::NoSsh` without `ssh.exe` in the system's OpenSSH folder); `key_job` makes the store job that hands the item's value and host key to one function; `paint` draws the rows on the last rows of a composed frame, whole or not at all (it returns whether it drew, which is what "seen" means), in the question, strong, normal and dim greys on the bar grey.
- `app_sudo.rs` is the adapter in the window: `SudoState` in `Win`, `sudo_event` (a `UserEvent::Sudo`), `sudo_tick`, `sudo_key` (from `keyboard` through `key_to`, before any other use of Esc and before the IME's hold on a key: an Esc that ends a syllable being composed also refuses the request, so the key's window does not open after it, and a key the IME keeps still takes a finished line away; without a line on the screen `sudo_key` does nothing and the IME's order is as `ime_owns_key` says) and `sudo_paint` (after the frame is composed; nothing is painted under the palette, a panel or an overlay, on another tab, or on a desktop tab). `sudo_paint` returns the number of rows it painted, 0 when it painted none, and `recompose` keeps it in `Win::sudo_rows`; `desk_slots` keeps a desktop's picture off those rows. The line's colours come from the window's theme, never from the frame, whose default colours the tab's program can set (OSC 10, 11). For `Effect::Open` it starts the store's worker with the platform's authenticator, the real store path and a function that drops the value and the host key; when the settings panel's worker or an earlier request to the key is still busy it does not open a second key window and the line tries again. For `Effect::Run` it calls `not_run`, which refuses. In `app.rs` the hooks are: the module, one `UserEvent` variant and its arm, one field and its start value, four lines in `keyboard`, one line in `recompose` and two in `tick`.
- `sudo/run.rs` (**tests only**): `script(sudo)` is the fixed text the remote shell runs, built in one place from the one program path (`REMOTE`: `/bin/sh` and `/usr/bin/sudo`; the tests give the fake's path); `remote` makes the line. `ssh_args(plan, key, pin, line)` is the argument list of design/22 §22.4 "The connection of a run", with user, name and port from the item's label (`place`); `pin_line` is the known-hosts line and `pin_value` the option value (double quotes, forward slashes, `None` for a path with `%` or `"`). `Pin::make` writes the line into a new folder with a random name, reopens the file with read sharing only (Windows), reads it back, and holds it; dropping it removes file and folder. `system_ssh` (Windows) is the system's `ssh.exe` with `scan::environment`. `run_pinned` refuses without a key (`no host key is stored for HOST yet`) or a usable pin path, makes the pin, starts the program its caller gives for the arguments, and drops the pin when the run is over. `run` starts that program with three pipes, watches standard error for the three marks (`Watch`, across reads, marks taken out of the returned text), writes the value once between the first two, and tells the outcomes apart (§22.4): before the first mark `before_login` picks one of four sentences: from ssh's words when ssh ended by itself (another key, a refused login, no route), and the sentence for a login that was not finished in its 60 s when ssh had to be stopped; after the second, the end mark `haetty-sudo-end:CODE` as the last line means `ran` with that code, and its absence `interrupted`. The fake ssh and the fake sudo are shell scripts in the test's run folder: the fake ssh takes its arguments from the environment, checks all 44 of them, compares the pin file with the key its `hostkey` file says the host has (another key: `Host key verification failed.`), records whether it could write the pin file, refuses a line that names a `sudo` other than the fake, sets a `PATH` of the run folder and the system's own tools, refuses to go on unless `sudo` is the fake, and runs the line through a real `sh`; the fake sudo models `-k`, `-S -p PROMPT -v`, `-n -v`, `-n -l` and `-n --` with a time stamp per parent process and compares a SHA-256 of the line it read, so no file holds a value. Without bash (on Windows: Git's `usr\bin\bash.exe`) these tests print `SKIP` and pass.
- `sudo/path.rs` (**tests only**): the path test of §22.10 (command line, in-process daemon, a `Desk` on a thread, KC1's fake authenticator, a test store in the run folder, the runner with the fakes), the same path with a closed line, the check that the secret type has no `Debug` or `Display`, and the test that reads the sources and proves the gate: no shipped text names the runner, `Line::open` and the two `ended` functions are for tests only, one place answers `Running`, one place makes the key's answer, the adapter refuses a run effect and drops the value and the key, the shipped sudo sources name no process, environment variable or fake, and only the settings panel asks a host for its key (`scan::scan` has one caller, behind `KcCmd::Scan`). Two more tests run the whole path for the refusal rule (ten causes that lie in the store or are not among the six read the same on the requester's standard error, byte for byte; a malformed request, a taken line, a tab of this machine without `--host` and a Windows host read their own sentence, the same whether or not anything is stored for the host; the window's row shows the cause's sentence each time and changes for nothing the daemon refused itself; the key is not asked and the store file is unchanged) and for a host with another key, which ends as `failed`. The scan of every file collects the sockets and FIFOs it leaves out, which must be the daemon's own socket and nothing else, searches the value also in base64, and is proved by planting each form of the value in a file it must then name; `bench` panics where the fakes cannot be set up, so no path test counts as passed without having run. One more runs the hold: a requester whose connection closes while the key is asked, the next request's command on the line with the seconds counting down, no request to the fake key and no program until the 5 s are over by the bench's clock, then the run, and half a second again for the request after that touch.
- `keychain/worker.rs` has one job more for this (approved by the person 2026-12-27): `Job::Use { label, with }` opens the store with the key and hands that item's value to `with` on the worker thread; in the first part nothing else of `keychain/` changed, and `app_keychain.rs` got `kc_busy` and a wider `window_handle`. The second part changed the store, the worker and the panel as their sections say, and `with` takes the host key as well.
- Not built: the run in a shipped build, local sudo (the store exists on Windows only), the tab mark for a request on a tab that is not shown (it would use the attention mark, a protected area), the list and the day's check (KC3).

### `crates/haetty-gui/src/syntax.rs`

The syntax scanner of the diff overlay (stage DF1, design/17 §17.2.3 way (i)); no dependency, no table.

- `Lang::of(path)`: the language family by the file name's extension: Rust (`rs`), C and C++ (`c h cc cpp cxx hpp hh hxx`), Python (`py pyi`), JavaScript and TypeScript (`js jsx mjs cjs ts tsx mts cts`), shell (`sh bash zsh ksh`, `Makefile`, `Dockerfile`), JSON (`json jsonc`), TOML and YAML (`toml yaml yml`), Markdown (`md markdown`), Go, Java; anything else `Lang::None` (no colour). A name that is only an extension (`.bashrc`) is `None`.
- `colour_of(lang, state, text) -> (spans, next state)`: the single entry. Spans are char ranges with a `Class` (`Keyword`, `Str`, `Num`, `Comment`, `Type`); `State` carries what a line leaves open: a block comment (`Block(depth)`, Rust's nest), a string that may span lines (`Str(quote)`: Rust strings, shell quotes, JS and Go backticks), a triple-quoted string (`Triple`: Python, TOML), a Markdown fence (`Fence`). C, Java, Python and JSON strings end at the line. A shell `#` starts a comment only at a word start. A Rust `'` is a char literal only as `'x'` or `'\…'` (else a lifetime, uncoloured). Type names: a word starting upper case with a lower-case letter in it (Rust, C, JS, Go, Java, Python).
- A line over `MAX_CHARS` (2000) gets no spans and passes its state on unchanged.
- `line_states(lang, text)`: the state at the start of each line (`\r` before a line break ignored); empty for `None`.
- Colours: `Greys::syntax(class)` (`ui.rs`): keyword colour 3, string colour 2, number colour 6, comment the dim grey, type the strong grey; a unit test asks 4:1 of the first four on the plain, added and removed backgrounds of each built-in theme.

### `crates/haetty-gui/src/tabnames.rs`

A tab's own name (Ctrl+Shift+R), kept per session in the state directory (`tab-names.tsv`: the session id, a tab, and the name). A window that reattaches the session, or a new window that takes it over, shows the name again. `set` with `None` clears it; the name is a convenience, so a failed write is only logged.

### `crates/haetty-gui/src/tabsets.rs`

Tab sets (after ccx's `savetabs.sh`): the window's tabs as a file in the state directory, `tabs/<NAME>.tsv`. One line per tab in order, tab-separated:

```text
name  cwd  program  args  claude_session_id  active  custom  claude_args  host  remote_session  ts  pane  width
```

- `custom` 1: the name was given by the person. `claude_args`: the arguments a `claude` typed in a shell tab was started with, kept for resuming it (`haetty_cc::launch::kept`). `host` and `remote_session` (`remote_id`): a tab of another machine's daemon and its session there (stage R2). `ts`: the device's Tailscale address when that host was reached through the tailnet (stage TS); a reopen tries that way first. Older files lack the columns after `active`.
- `claude_session` is a Claude Code session id (UUID), for `--resume`. `shell_resume`: for a shell tab with one, the folder to reopen it in and the `claude ... --resume ID` line to type (`None`: no transcript in a folder that still exists).
- Args are joined with U+001F; tabs, newlines and backslashes in fields are escaped. A `#` header line says what the file is. After the twelve columns come the session (window files only, else empty), the width, the agent program (`agy` or empty; any other word reads as empty) and the tab's own sidebar choice (`show`, `hide` or empty); the last three are written only as far as one of them is set, and a reader takes every column after the sixth by position, so an older haetty ignores what it does not know.
- `last` follows the open tabs; when the first window starts, `start` makes `last` into `previous` and its tabs are reopened after the requested one (config `restore-tabs = false` or `--restore-tabs false` turns that off). `rotate_last` is that step for a file of one window without `#windows`.
- Environment variables are never stored (DESIGN.md §3.6).
- `pane` (stage MV1): the tab's pane, 0 to 3 (MV1 wrote 0 or 1; a 2 or 3 read by MV1 is 0); a split window marks the active tab of each pane, so its file has two `active` rows; a missing or bad value reads as 0. A window split in two writes a `#layout` line after the header (`panes::Panes::layout_line`): `save_with` / `load_with` / `layout_of` carry it, `rotate_last` keeps it in `previous`. Readers before MV1 skip `#` lines and read columns by index, so they open such a file as one pane with every tab.
- `width` (stage TABW, design/24 §24.7): the tab's manual width (`Tab::width`), the 14th column (`f.get(13)`); the
  13th is the window file's `session` (MW1), written empty in the other files only when a width follows, so a tab
  without one writes the same columns as before (`width_column`). A missing column, a value that is not a `u16`, or
  one below `tabwidth::MIN` reads as `None`; a width in column 13, as the tab-width branch's own builds wrote it before
  MW1, is read as a session and is not a width. Readers before it read the first twelve columns and ignore the rest;
  when such a haetty saves the set again the widths are gone.
- `CLOSED` (`closed`) holds closed tabs for "Reopen a closed tab", newest first, at most `CLOSED_MAX`; `push_closed` replaces an older entry for the same conversation, `remove_closed` drops a reopened one.
- `save` writes atomically (temporary file and rename); an unchanged body is not rewritten.
- `not_live` (DESIGN.md §3.8): the saved tabs not running in the daemon. A Claude Code tab is live when a live session has its conversation id; any other tab when a live session runs the same program with the same arguments (resume requests aside) in the same folder. Each live session counts for one saved tab.

Sets of several windows (stage MW1, design/20 §20.5.6):

- Files of a set `SET` (`LAST`, `PREVIOUS`, `SAVED`): `tabs/SET.tsv` is the gate. Absent: no set (a `tabs/SET/` folder is stale and removed at the next write). Without a `#windows ` line (a file before MW1, a fixture, or one an older haetty rewrote): the whole set, one window `w1`. With `#windows w1,w2,...` directly after the first header line: the set is the folder `tabs/SET/` with those windows; the gate file's rows and `#layout` line are then the first window's (the lowest id among the windows `restorable` would keep), exactly as `format_with` writes one window, so older readers open that window. It is written last, atomically, and not rewritten when unchanged.
- `tabs/SET/wN.tsv` (`format_window` / `parse_window`): the window's rows with a 13th column `session`, the local daemon session id the row showed at the last save (empty for remote rows and rows written to be reopened); first header line `# haetty tabs "SET/wN": ... pane (0 to 3), session`, then the window's `#layout` line. `parse` reads such a file as before and ignores `session`.
- `tabs/SET/windows.tsv` (`WindowRow`, `format_rows` / `parse_rows`): `id`, `pid` (the process that owns the window, or that reserved the row), `x`, `y` (outer position from the monitor's top-left, physical px, empty when unknown or on Wayland), `cols`, `rows` (the grid as `--cols`/`--rows` would ask it, without the integrated title row), `width`, `height` (inner size, px), `monitor` (its name), `scale`, `maximized` (while 1 the position and size columns keep the last normal values), `closed` (ms since 1970 when the person closed the window, 0 otherwise), `ended` (1: it ended without the person's close: daemon lost, update restart). A bad value takes its default, missing trailing columns their defaults, extra columns are ignored, a row with a bad id is dropped and the first of two rows with one id wins.
- Ids are `w1`..`w99` (`window_id`, `window_number`: no leading zero). `alive(pid)`: the process runs and is not a zombie (`wait::pid_ended`); every function that needs it takes it as a parameter.
- Locking: every read-modify-write of `windows.tsv`, of the gate file and of `closed.tsv`, and the start decision, run under the tabs folder's own lock (`lock`: `tabs/.lock` created new with the owner's pid; not re-entrant, so code under it uses the unlocked helpers). A lock whose pid no longer runs is removed at once (`stale_lock`: a GUI killed inside a save), one older than 60 s too; else it waits up to 15 s (1 s in the unit tests). On Windows, creating the file while its owner deletes it gives "access denied" (`held_while_deleted`), which is tried again for up to 1 s and is an error after that (a folder that cannot be written). Then the other writers return the error, and `start` logs a warning (`this window opens outside the set and does not save`) and returns `Join` without an id: a plain window that neither reads nor writes `last` or its rows (waiting item 92).
- `read_set` / `write_set` (the set as a whole: each `wN.tsv`, `windows.tsv`, stale `wK.tsv` removed, then the gate). `write_window`: one window's file and row, only while its row is absent or has the writer's pid (else `Ok(false)` and nothing written), its id added to `#windows`, the gate refreshed. `update_row`: one row under the same ownership rule, rewritten only when it changed. `drop_window`: row, file and id removed; an empty set loses its folder and gate. `open_rows`: rows of windows that run now (`closed == 0`, not `ended`, pid alive). `reserve_window`: the lowest id without a row or whose row is closed with a dead pid (in `last` that old window's tabs go to `closed`), with the caller's pid; an error when all 99 are taken.
- `restorable(windows)`: if any row has `closed == 0` (crashed, ended, reserved) exactly those; else the rows closed within `GROUP_MS` (5 s) of the last close. The rest is dropped.
- `assign(windows, live)`: first each row whose `session` column names a running session of the same program gets it (a local row; each session once); then the rows left over, window by window, get `matched` over one shared pool of the sessions left, earlier windows first. Without session columns this is `matched` per window over the shared pool, and a window's rows matched later against only the sessions given to it find the same pairs (unit test over random sets).
- `start(dir, ask, pid, alive) -> Start` (one call per GUI process, before its window exists; `Ask { wanted, owner, one_session, restore }`): `HAETTY_WINDOW` given: `Member` (its file and row, the row claimed with this pid), unless the row belongs to another running process that is not `owner` (the reserver) and is neither closed nor ended: then `Join` with a new reserved id. Else, while a window of the set runs (a row with this very pid does not count: a pid reused after a reboot): `Adopt` (only with `restore` and not `one_session`) a row with `closed == 0` that does not run and has a file, an `ended` one (update restart, lost daemon) before a crashed one, else the lowest; else `Join` with a new reserved id and no tabs; neither rotates. Else `one_session`: `Join` without an id (outside the set). Else, with `restore` and a set: the rotation (the restorable windows that saved tabs become `previous`, with `sessions` emptied; with none, `previous` is left as it was; the dropped ones' tabs go to `closed` newest first; `last` is rewritten with the restored windows reserved for this pid, their `session` columns kept): `Restore { me, others }`. Else `Fresh` as `w1` with `last` removed. Two starts at once: the second waits for the lock and joins.

### `crates/haetty-gui/src/tabwidth.rs`

The widths of the tabs in a tab row (design/24). Pure functions, no window code.
- `cells`: a string's cells as `ui::put` draws it (a wide character 2, a zero-width one 1): `ui::width`, which
  `ui::fit` cuts by too.
- `natural(tab, index, active)`: 1 pad, `N `, 2 cells per mark (`marks(tab, active)`: `◦`, `✉`, `†`, and the `●`/`?`
  slot while the tab waits or asks and is not active, `attention_shown`, which `ui::tab_bar` draws by too), the
  name, ` host`, ` /clear` when marked, 1 pad. `needs(tabs, active)` for a row, `active` its active tab's index.
- `host_cells(host, room)`: the cells of the ` host` suffix a tab draws: all of them when they fit `room`, else `room`
  when that holds `HOST_CUT` (5: a space, three cells, `…`), else 0 (the room goes to the name).
- `layout(needs, cols, max, fixed)`: automatic tabs want their need within `MIN` (6) and `max`, manual ones (`fixed`)
  their width within `MIN` and `cols`. When that fits the row it is the result (the rest stays empty); else
  water-filling: the automatic tabs' common ceiling is lowered until the sum fits, the leftover cells go one each to
  the capped tabs missing the fewest cells first (ties from the left), so the row is filled exactly; manual tabs shrink only when the automatic ones are at
  `MIN`, or when the manual widths alone pass the row (a row of manual tabs only included: they are water-filled into
  `cols`); with every tab at `MIN` the row overflows and tabs past its end are cut off.
- `tab_at(widths, col)`, `boundary_at(widths, col)`: the tab at a column; the tab whose right edge's two pad cells
  (its last, the next one's first; after the last tab the first free cell) hold the column. `grip(widths, span, col)`:
  `boundary_at` for a column inside the row's span only.
- `dragged(base, from_x, x, cell, span)`: the width of a tab dragged from pixel `from_x` to `x`, `base` plus the way in
  whole cells (rounded), within `MIN` and the span (`manual`). `stepped(shown, wider, span)`: `STEP` (4) cells wider or
  narrower, within the same limits.
- `DEFAULT_MAX` (60), `MAX_LOW`..`MAX_HIGH` (12..120, `clamp_max`): the maximum's default and range.
- `Memo::update(shape, active, fresh)`: the stability rule. A changed `Shape` (tabs, order, the person's names,
  observe flags, program labels, manual widths, span, maximum) takes the fresh needs; a changed active tab only widens the
  remembered needs; anything else (a program's title, the marks) keeps them. Returns and keeps the widths.

### `crates/haetty-gui/src/tailnet.rs`

Tailscale on the Hosts screen (stage T1, design/14 §14.11, decision 14): what the local `tailscale` command says (`status --json`: this machine's `BackendState`, the exit node in use and the devices that can be one) and the changes it can make: `up`, `down`, `set --exit-node=…`. Each change is shown on the screen's last row and run only by Enter, in a new tab, where a `sudo` password or a UAC prompt is the person's to answer. `ping` is a read and runs off the UI thread. Nothing of the admin console or the API: no approval, ACL, key expiry, tag, lock or login key.

- `Tailnet::backend` is `NeedsLogin`, `NeedsMachineAuth`, `Stopped`, `Starting` or `Running`; empty when the command could not reach the daemon. `in_use` is set when that failed read said `in use by` (tailscaled refuses a client whose Windows user differs from the one using it); `state_line` then says `tailscale: in use by another account` instead of `not running`, and `toggle` still arms nothing. `exit_options` are the `ExitNodeOption` devices, by name.
- `command`: `tailscale` on `PATH`; on Windows also `%ProgramFiles%\Tailscale\tailscale.exe`. `command_in` takes the `PATH` and `ProgramFiles` values as arguments.
- `toggle` (what `u` arms): `down` while running, `up` otherwise, nothing while the daemon cannot be reached.
- `denied`: the output asks for more rights than the user has (`tailscale up` without root or `--operator`); `after_change` then decides whether the next change is shown and run with `sudo`.
- `ping` runs `tailscale ping -c 1 HOST`, blocking, at most 12 s; `ping_text` shows `ping: direct 3ms` or `ping: relayed (DERP sin) 45ms`.

### `crates/haetty-gui/src/tailnetcli.rs`

`haetty tailnet allow NAME [--view | --input] | deny NAME | list` (stage TV1, rights in stage TV2; pinning: item 33 (b), DESIGN §20.3.2, decision Q1 = B): the person on the listening machine changes which Tailscale nodes may connect. It never goes through the network and touches only this instance's config file (`config::file_path`), only its `tailnet-allow` line.

- `allow` and `deny` show the file, the list before and the line they would write, and act only on a bare Enter (anything else, or end of input, cancels and writes nothing). A name already allowed, or a denied name that is not in the list, changes nothing and says so.
- Names are read as the daemon reads them (`parse_allow`: lower case, trailing dot dropped, sorted, no duplicates); `NAME` is one node name (`node_name` refuses `,`, `=`, `/` and spaces: the right is only the flag). The line is written with `ConfigFile::write`, the settings panel's path (DESIGN §3.16): other lines and their order stay, one backup is made. An empty list stays a line (`tailnet-allow = `), which accepts nobody.
- `allow NAME` looks NAME up in this machine's `tailscale status --json` (`tsfind::read_status`): a peer whose `DNSName` first label or full name (or its `HostName` when it has no DNS name) is NAME, and its `ID` field, which is Tailscale's `ipnstate.PeerStatus.ID`, the node's `StableNodeID`, the same value as whois's `Node.StableID`. It writes `NAME=STABLEID`. A bare entry already in the list is pinned this way; an entry pinned to another StableID is not replaced (`deny NAME` first); a name that two peers have is refused. A device that is not in the status (offline or unknown) is written as the bare name, only after the Enter, and the shown text says the entry is NOT pinned. `deny NAME` removes the entry of that name in either form; a `NAME=ID` argument is not a node name. `lookup` and `run_with` (which takes the status as a function) are what the tests use.
- `--view` or `--input` (before or after the name; none means `--input`, as every entry written before TV2) sets the right: the entry is written `NAME=STABLEID/view` or without a suffix. A name already in the list gets the new right and keeps its pin; `allow` of the same name and right changes nothing.
- `list` prints the names, their right (`view` or `input`), which of them are pinned (and to which StableID), whether `tailnet-listen` is `off`, `on` or `observe`, and the file's path; nothing secret.
- The daemon's listener thread builds its settings again every 30 s (`REREAD` in `haetty-daemon/src/tailnet/listener.rs`) and each admission uses the snapshot taken then, so a change applies within 30 s, with no restart; the command says so.

### `crates/haetty-gui/src/tailnet_setup.rs`

`haetty remote tailnet-setup` (stage TS, decision 33d): a systemd user unit that starts this machine's `haetty daemon` at login, so the tailnet listener (`tailnet-listen`) runs with no window open.

- It shows what it would do and runs only on a bare Enter, and only what belongs to the person's own user: the unit file under `~/.config/systemd/user/` (`$XDG_CONFIG_HOME/systemd/user` when set, `unit_dir`), `systemctl --user daemon-reload` and `systemctl --user enable --now`.
- Machine settings such as `loginctl enable-linger` are printed as a step the person runs (`machine_steps`); haetty never runs them.
- `haetty tailnet deny NAME` prints that the device's open connections end within 30 s (`deny_note`): the daemon closes the connections of a node that the new list no longer admits, and a closed remote tab takes the usual lost-link path (`link_lost`, retry steps `bridges::backoff`; the refusal `not allowed` then stops the retries, `view only` makes the next try a View).
- `device_step` (TV2, RULES #154) comes after the unit steps: it asks which device may connect (a node name; empty or end of input skips) and what it may do (a bare Enter, `input` or `i` gives `--input`, `view` or `v` gives `--view`, any other answer writes nothing and exits 1), then hands both to `tailnetcli::run_with` as `allow NAME --input|--view`, the same code as `haetty tailnet allow` (StableID pinned from `tailscale status`, or the NOT pinned warning), which shows the `tailnet-allow` line and writes it only on a bare Enter. `plan_text` says the config changes only in this step. RULES #154 names this step (waiting item 39, the person 2026-12-26). `--uninstall` is not changed.
- The unit's name is one per instance (`unit_name`), so a dev instance never touches the stable one's unit.
- Windows (records `history/2026-12-18-windows-tailnet.md`, `history/2026-12-29-windows-tailnet-run.md`): a Task Scheduler task instead of the unit, one per instance (`task_name`: `haetty-daemon`, `haetty-daemon-dev`). `task_xml` is its definition: a logon trigger and principal of this user's SID (`LeastPrivilege`, `InteractiveToken`, no password, no elevation), `IgnoreNew`, no time limit, restart on failure three times a minute apart, and the action `haetty.exe daemon` (for an instance `cmd.exe /d /s /c "set HAETTY_INSTANCE=NAME&& "EXE" daemon"`, refused when the path has a character cmd.exe would read). `run_task` reads whether the task exists (`schtasks /Query /TN NAME /XML`, which is also its old definition, kept as `NAME.task.bak.xml` in the state folder), shows the plan and the definition, and on a bare Enter writes the definition as UTF-16 (`utf16_file`) to a new file in the temp folder, runs `schtasks /Create /TN NAME /XML FILE /F` and `schtasks /Run /TN NAME`, and removes the file even when it failed. `schtasks` is `%SystemRoot%\System32\schtasks.exe`; the tests name another with `HAETTY_TEST_SCHTASKS` (read only with `HAETTY_TEST_TMP`).
- On Windows `run_task` asks the same `device_step` after `/Run`, so the `tailnet-allow` line is written there too, on its own bare Enter.
- `--uninstall` (Windows; on Linux it prints the two manual steps and exits 2): shows `schtasks /Delete /TN NAME /F` and runs it on a bare Enter; no task, nothing to do. A running daemon is not stopped.
- `task_machine_steps` prints what stays the person's: the config lines, that the daemon must run as the Windows user who uses Tailscale, and that Windows Defender Firewall may ask about `haetty.exe`. haetty runs no firewall command.

### `crates/haetty-gui/src/taskbar.rs`

Windows only: what the taskbar starts when a haetty window is pinned.

- `properties`: for a versioned install, the window's relaunch command (`"…\current\haetty.exe"`), display name, icon (`…\current\haetty.exe,-1`, the resource `icon::RESOURCE`) and AppUserModelID; `None` for every other form. The path is a plain one: `layout::detect` gives `\\?\` paths, which `updater::plain_launcher` takes off. Windows uses the command and the name only when both are set, and needs the ID on the window as well as on the process.
- `Pinned`: sets them through the window's property store and removes them when dropped, which must come before the window is destroyed (Windows does not free them otherwise): `Win` holds it before `window`. A failure is logged and the window opens without them.
- The property store is COM, declared here by hand (`IPropertyStore`): `windows-sys` has no COM interfaces.

Tests check: the values for each form; on a hidden window, with the form that `layout::detect` finds in a test installation, that every value reads back with a plain path, and that none is left after the drop.

### `crates/haetty-gui/src/tasks.rs`

Orchestrator tasks (DESIGN.md §8.1): one file `tasks/<id>.task` per task in the state directory (`key=value` lines, `\`, newline and tab escaped), the worktree made and removed with git commands only.

- `prompt` is a worker's first prompt: the task, its briefing, its branch. `is_prompt_arg` separates a worker's start arguments from the task prompt (it is given once).
- `flag_value`: a model or effort value, given to Claude Code as the argument of its flag: letters, digits and `. - _ : /`, up to 64 characters, not starting with `-`. Blank is no value.
- `briefing_text` is the briefing in the first prompt and in the task's briefing file: title, scope, related files and when the task is done; a blank answer says so.
- `worker_args`: the `worker-command` arguments with the task's model and effort (when it has them) in place of any the command already sets. Arguments only: no settings file changes. The palette's "New task" builds its worker tab from the same two steps (`app.rs`, `new_task`): the words of `worker-command`, then `worker_args`; the prompt is typed into the tab once.
- `create`: a branch and a worktree beside the repository, the record, and the briefing file. The model and effort are checked before anything is made. The worker tab is opened by the caller.
- `remove` is the person's cleanup: `git worktree remove` without `--force` (a worktree with changes is refused, and its briefing stays with it), then the task file. The branch stays.
- A task file from before the optional answers has them blank.
- `create_by` takes the lock file `.lock` of the tasks folder (created new with the holder's pid, taken over after
  60 s or at once when that pid has ended (stage OQ1), waited for up to 15 s; pid 0, this process's pid or an
  unreadable file is never taken over early; on Windows, creating it while its owner deletes it gives "access denied"
  (`held_while_deleted`), which is tried again for up to 1 s) across the count of tasks made from outside, the id, the worktree and
  the save, and writes `by` in the record. The id (stage OQ1) is the next number after the records' highest that has
  no leftover branch `task/tN-*` and no leftover folder `<repo>-tasks/tN-*` (`free_id`, at most `LEFTOVER_SKIP` 100
  tried), so a branch left by a killed creator (its `git worktree add` finished after it died) is skipped instead of
  refusing the task; this applies to `haetty task new` too. `remove_with_branch` also deletes the branch with `git
  branch -d`. `at_once_allowed`, `plain` and `is_format` are described with `mcptask.rs` and the Workers line.
- `by` (stage D1) is the name of the tool that made the task through `haetty mcp --tasks`; empty for the person's own tasks.

### `crates/haetty-gui/src/titlebar.rs`

`decorations = integrated` (DESIGN.md §2.2, §3.12): haetty's own title row.

- The tab-bar row is the title bar. With one tab it shows the window title, dim.
- Window buttons are single-colour glyphs on the cell grid: dim, normal text colour under the pointer, close included (no accent).
- Buttons sit on the side(s) GNOME's `button-layout` names; on the right when it cannot be read.
- `layout` is the one function for drawing and hit testing; `edge_at` is the window-edge test for resizing.
- `Button::glyph`: a filled square while maximized means "restore".
- `ButtonLayout::default`: right side, minimize, maximize, close. `ButtonLayout::none`: no buttons (natively decorated window).
- `ButtonLayout::parse`: GNOME's `org.gnome.desktop.wm.preferences button-layout`, e.g. `appmenu:minimize,maximize,close` or `close,minimize,maximize:`. Quotes are allowed; `appmenu`, `menu`, `icon`, `spacer` are ignored. `None` when there is no `:`.
- `ButtonLayout::parse_xfwm`: xfwm4's `/general/button_layout`, e.g. `O|HMC`. One letter per button, `|` is the title (left of it the left side). `H` minimize, `M` maximize, `C` close; `O`, `S`, `T` are ignored. `None` when there is no `|`.
- `is_xfce`: `XDG_CURRENT_DESKTOP` is a `:`-separated list, any case.
- `read_system`: `HAETTY_TITLE_BUTTONS` (GNOME's syntax) when set, else the desktop's. On Xfce xfwm4's `button_layout` via `xfconf-query` (GNOME's key is unused there and keeps its default `appmenu:close`); then the settings portal via `dbus-send` (as winit's own Adwaita frame does); else `gsettings`. Each runs at most `timeout`; otherwise the default (right). Unix, not macOS.
- `run`: runs a program without a shell and returns its stdout if it ends within `timeout`; a program still running is killed (it is our own child).
- `BUTTON_W`: cells of a button (glyph plus a space on each side).
- `layout`: one blank cell separates the buttons from the tabs on each side that has buttons.
- `hit`: a button, else with two or more tab widths the tab at the column (`tabwidth::tab_at`, counted from the start
  of the tab range), else `Empty` (window drag, double press to maximize); the free rest of the row is `Empty`.
- `row`: the `ui::Bar` (two or more tabs, its widths laid out over the tab range) or the window title (dim), and the
  buttons (`Chrome`: title, layout, hovered button, maximized): dim, `g.strong` for the one under the pointer.
- `edge_at`: `w` and `h` are physical pixels; `border` is the grab zone in pixels.

### `crates/haetty-gui/src/tokens.rs`

Tokens in the status panel (`token-status`, off by default): the totals of the active tab's Claude Code transcript and of each worker's, as the daemon of the tab's machine reads them (`Query::GetTokens`, stage R3). The window never waits for them.

- `over_share`: percent 0 is off, never true.
- `short`: `987`, `12.35K`, `4.56M`, `2.08G`.
- `line`: the sidebar value after the label "tokens", e.g. `2.08G (new 20.10M) · hit 99.3 %`. "new" is input plus cache writes plus output (processed fresh); "hit" is the cache's share of the input side.

### `crates/haetty-gui/src/transfer.rs`

Moving files (stage DV2, design/30 §30.3, §30.6): pure plan and command building, no process is started here.

- `Plan { dir: Send | Get, host, from, to, tool: Rsync | Scp, names: Replace | Keep(names), shell, versions }`; `from` and `to` hold this machine's paths already expanded (`local` turns a leading `~` into `home()`), the host's paths as typed (`~` is the host's to expand). `shell_of(cfg, host)` is the host's `ssh-host.NAME.shell`, by its full name first, then without `user@`.
- `choose(setting, local_rsync, shell, remote_rsync)`: `transfer-tool = auto` takes rsync only when this machine can use its rsync (`rsync_here`: on PATH and not Windows, where every local path starts with a drive letter that rsync reads as a host), `ssh-host.NAME.shell` is `posix` and the check found it on the host; a `cmd` or `powershell` host and a machine without rsync always get scp, `rsync` included. `known_before_check` is what the form's head names before the check (`None`: it depends on the host).
- `command(plan, config_args, batch)` is the one place that builds the tool's arguments: rsync `-a --info=progress2 --no-inc-recursive -e "ssh <config_args> [-oBatchMode=yes]" [--ignore-existing] -- SRC… DEST/`, scp `-r -p [-s] <config_args> [-oBatchMode=yes] -- SRC… DEST/` (SFTP; `-s` asks OpenSSH 8.7 to 8.9 for it, 9 uses it by default; no `-O`); the remote side is `HOST:PATH`, the folder gets a trailing `/`, sources lose theirs; a local path with a `:` before its first `/` gets `./` (`local_arg`), so neither tool takes it for a host. The `-e` words are quoted as rsync splits them: `'…'` with a `'` doubled, a backslash as it is (`rsync_word`). `Keep` is rsync's `--ignore-existing` and, for scp, the kept top-level names left out (`sources`). A test runs every combination and allows only these options: no `--delete…`, `--remove-…` or any other option that removes or rewrites in place. `batch = false` is the command without BatchMode; `line` is its shown form.
- Remote names (`remote_arg(tool, shell, versions)`): rsync from 3.2.4 and scp from OpenSSH 8.7 pass the name as it is (`Plain`); an older rsync or scp to a posix host hands it to the shell there, so it is quoted with `hostrun::path_word`, as the check does (`Quoted`); an older scp to a Windows host or a version not known (`Versions` from `ssh -V` and `rsync --version`, `openssh_version`, `rsync_version`) refuses a name with a space or a shell sign with a clear line (`remote_ok`, `Checked`).
- `cli_words(plan, setting, decided)` are the words of `haetty transfer VERB --ask [--tool T] [answers] -- HOST FROM… TO`, the command `t` runs in a tab. `tab_destination(program, args)` is an ssh tab's `[user@]host` when no option changes who logs in or where; `devices(names)` keeps the plain host names once each (by `hosts::short`, case ignored; a name with `user@` wins over the same host without it).
- `check_command(shell, base, paths)`: the one command of the pre-check, per remote shell: `sh -c '…'` on a posix host (so the login shell does not matter; `hostrun::path_word` for each path), `if exist`/`where` joined by `&` for `cmd` (`/` becomes `\`, `~` `%USERPROFILE%`; a name with `"` or `%` is refused), `Test-Path -LiteralPath`/`Get-Command` for PowerShell (`~` via `Join-Path $HOME`). It answers `dir` (base is a folder), `have I` for each path that exists (by index, so names need no parsing) and `rsync`, then `end`; `parse_answer` returns `None` without `end`. For a send, `base` is the destination and `paths` the top-level names; for a get, `base` is `None` and `paths` are the sources, and `get_next` checks the local folder and names with `std::fs`. `mkdir_command` is `mkdir -p` in the same three shells.
- `send_next` / `get_next` → `Next`: `Missing` (a get's source is not there), `Create` (the destination folder is missing), `Replace { have, of }` (a folder's name with a trailing `/`), `Start`, in that order; `question(next, place, count)` is the reserved line's text and its keys (`N of M exist in PLACE[, COUNT] (a, run-12/, c, …)` with `REPLACE_KEYS`, `PLACE does not exist` with `CREATE_KEYS`); names are cut to 24 and the place to 40 characters from the left.
- The rsync count (stage DV3, design/30 §30.3.2): `counts(plan, next)` is true for a `Replace` whose tool is rsync and whose names include a folder; `dry_command(plan, config_args)` is `--dry-run --itemize-changes` first, always (it never depends on another option being there to replace), then `command` with `Names::Replace` and BatchMode, without `--info=progress2` (before `--` only); `replaced_line(line)` is an itemize line of a file transferred over one that exists (`<f` or `>f` whose flags are not all `+`; a new file, a folder, a link or a change of attributes only is not counted); `count_words(Count)` is the question's words: `counting what y replaces`, `y replaces N file(s)`, `no file in them differs`, nothing for `Unasked` or `Unknown`.
- `Reader` reads the tool's terminal output: escape sequences are dropped (CSI as a line break, OSC removed, for ConPTY), an unfinished one at the end of a read is held until the next read (`escape_tail`, at most 256 bytes), then segments split at `\r` and `\n`; rsync's `--info=progress2` line gives the total bytes, percentage and rate; scp's meter gives the file, its percentage and size, and the bytes of the files before it are added up (`Meter.done`): a meter line after a line end, a smaller amount or a lower percentage starts the next file, so files of the same name one after the other all count. Other lines are kept (the last 20) for `failure`: `bridges::verdict`'s words for ssh's refusals (with ssh's own line), else the last line that is not rsync's closing summary, else the exit code.
- `words` / `join_words`: a field's paths, separated by spaces, `"…"` or `'…'` around one with a space; no backslash escapes (Windows paths). `parent_text` is the folder part kept as a recent folder. `size`, `elapsed`, `local_size` (a folder's files added up, links not followed) are the list's numbers.
- `parse_cli` reads `haetty transfer send|get HOST FROM... TO [--tool auto|rsync|scp] [--keep | --replace] [--create] [--ask]` (`--` ends the options; a host that is not a plain name is refused).

### `crates/haetty-gui/src/transferrun.rs`

The processes of a transfer (stage DV2, design/30 §30.3.2-§30.3.3).

- `dry_count(plan, cancel)` (stage DV3) runs `transfer::dry_command` on pipes, in a process group of its own (Unix; on Windows the group end does nothing, which holds only while `rsync_here` is false there: an rsync allowed on Windows would need a job object for the dry run's tree), under the same cancel and a 120 s limit (`DRY`); a stop or the limit kills the group, so rsync's ssh ends with it (`wait_cancellable` with `group`; `ask`'s single ssh is signalled alone); counts `replaced_line`s while the list streams (no list is kept, however long), and returns the count or `transfer::failure` of rsync's error lines; the CLI's `--ask` prints `counting what y replaces (an rsync dry run, at most 120 s)` and runs it before the `N of M exist` question (`(y replaces N files)` after the names) and ends with 143 when SIGTERM came during it.
- `check` and `create` run one `ssh <config_args> -oBatchMode=yes -oConnectTimeout=8 -T -- HOST CMD` (`ssh_args`; without BatchMode for `--ask`) under a time limit (32 s, 10 min with `--ask`) and a cancel flag (`run_cancellable`: the ssh is killed when the flag is set), without a console window and without `DISPLAY`/`WAYLAND_DISPLAY`; a non-zero exit becomes `transfer::failure` of ssh's error lines. `versions()` reads `ssh -V` and `rsync --version` once per process (the check's thread does it first), nothing under `cfg!(test)`.
- `run(program, args, tool, cancel, on)` starts the tool under a pseudo-terminal of `haetty-pty` (Unix PTY, ConPTY on Windows with the `conpty` folder of the state directory, 200×24), because scp prints its meter only to a terminal. The output is read on a thread; `on` gets the `Meter` at most every 250 ms (`EVERY`), at least every second while the tool prints nothing (`BEAT`, so the elapsed time moves) and once at the end. Where no PTY can be made, the tool runs on pipes (`run_piped`, its own process group on Unix, the same cancel): rsync's progress still reads, scp has no meter there and the row shows the elapsed time. Cancel (`cancel` set): Unix sends SIGTERM to the child's process group (the PTY makes the child a session leader), SIGKILL after 3 s (`GRACE`), then waits; Windows ends the child (`ChildProcess::kill`) and closing the pseudo-console ends what is left on it (scp's ssh); the PTY's job acts only when haetty itself dies. Only the unreaped child is signalled (its `try_wait` said it runs). The result is `End::Done` (exit 0), `Failed(line)` or `Cancelled`.
- `start` runs `run` on a thread and sends `Event::Progress` and `Event::Ended` through the caller's `send` (the window: `UserEvent::Transfer`); `Job::stop` sets its flag; `end_all` stops jobs and waits for them up to a limit (the window's close).
- `Event` is also how the window hears of the check (`Checked`), the folder made (`Created`), the drop gathered (`Settled`) and the 10 s after an end (`Expired`).
- A unit test cannot reach the real `ssh`, `scp` or `rsync`: `run`, `check` and `create` panic under `cfg!(test)` for those names; the unit tests run `sh -c` fakes under the PTY.
- `cli(c, cfg, input)` is `haetty transfer`: the same check, choice and run without a window. It prints `tool: NAME`, a progress line per `Meter` (the list's text) and the result (`sent 12 KB in 0:01`); it refuses existing names without `--replace` or `--keep` and a missing folder without `--create` (exit 3, the names on standard error); failures go to standard error with the `haetty transfer … --ask` line to try in a terminal (exit 1); SIGTERM, SIGINT and SIGHUP set the cancel flag, which also ends the check's or mkdir's ssh (exit 143 after the tool ended). With `--ask` the questions are read from `input` (`y` replaces, `n` keeps, anything else stops with exit 3; `y` creates a missing folder), and the tool runs on the terminal itself without BatchMode and without a PTY of its own, so ssh can ask and the tool's own meter shows (`run_here`; SIGTERM to it on cancel, SIGKILL after 3 s).
- Windows: ConPTY redraws the screen with cursor moves, so scp's meter may come through in pieces there (not yet checked on Windows); the row then shows the elapsed time, which moves every second (`BEAT`). The CLI attaches to the calling console first (`windows_console`), as `merge` and `events` do; `--ask` reads its answers through `asks::input`; in a tab on Windows that is not checked for this command yet.

### `crates/haetty-gui/src/transferstore.rs`

The recent folders of the transfer form (stage DV2): the state file `transfers` (`haetty_proto::paths::state_dir()`), lines `local\tPATH` and `remote\tHOST\tPATH`, newest first, at most 8 local folders and 8 per host (`KEEP`). `load_at` gives nothing for a missing or unreadable file; `save_at` writes `transfers.tmpPID` and renames it over the file. A path or host with a tab or a line break is not kept.

### `crates/haetty-gui/src/transferview.rs`

The transfer form and list (stage DV2, design/30 §30.3), an overlay over the terminal like the Hosts screen, greys only (`normal`, `dim`, `strong`).

- Lines: the head (`Send to HOST · TOOL` or `Get from HOST · TOOL`, the keys at the right), the reserved line (the question and its keys, strong, or the question alone when both do not fit, the keys being on the last row anyway; or a note, dim), `from` and `to` (the host's field shows `HOST:`; `▏` marks the focused one), `recent` (the focused field's recent folders), `─`, then one `Row` per transfer of this window, newest last. The last screen row says what the keys do there.
- `Row`: `↑`/`↓` while it checks, asks, waits or runs; `✓` done (`sent 12 KB in 0:02`), `✗` failed (`· t: try in a tab` when `retry`, `can_retry`), `–` cancelled (`· a part of NAME may be left in DEST` after scp). A running row shows the percentage (scp: from the sizes when the total is known), `DONE of TOTAL`, the rate and the elapsed time. `word` is the text a Devices row shows (`↑ 45%`, `↓ waiting`, `sent`, `send failed`, `cancelled`) while it runs and for 10 s (`SHOWN_AFTER`) after it ends; `word_for(rows, host, now)` picks a running one first, the host matched as `hosts::short`, case ignored.
- `key(key, text, height) -> Key`: with a question only `y`, `n` and Esc (`Answer`, `Back`); without a host (a drop, the palette) ↑/↓ and Enter choose one (`Host`; the list scrolls with the selection); Tab goes `from` → `to` → the list → `from`, and from the list back to the device picker of a form without a host (`form`; the palette's list alone has none); in a field, text is typed, Backspace removes, ↑/↓ go through the recent folders while the field is empty (or shows one of them), Enter is `Start`; in the list, ↑/↓ select, `x` cancels a row that has not ended (`Cancel`), `t` tries a failed one that offers it (`Try`). Esc closes (`Close`). `latin` reads the Korean two-set layout's `ㅛ ㅜ ㅌ ㅅ` as `y n x t`, so the keys work with the Hangul IME on. `type_text` takes IME commits and pastes for the focused field (a line break becomes a space). A pending question's keys are also the last row's text, so a narrow window keeps them.
- `draw(w, h, g)` returns the rows like `hostview::draw`; nothing here starts a process or reads a file.

### `crates/haetty-gui/src/tsfind.rs`

The person's own tailnet devices that run haetty, as machines of the Fleet screen and the session browser (design/20 §20.3.3 option iii, stage TV1). Only with `tailnet-discover = on` (file only, default `off`).

- `wanted(discover, fleet_open, sessions_open)`: the one condition under which anything is asked. With the setting off, or neither screen open, `Found::next_batch` returns nobody, so no connection is made and `tailscale` is not run.
- `own_peers(status)`: from `tailscale status --json`, the peers that are online, have no `Tags` and whose `UserID` equals `Self.UserID`, with a Tailscale IPv4 address; named by the first label of the DNS name. Another user's, a tagged, an offline or a shared device is never listed. `without_configured` drops a device an `ssh-host.NAME.daemon = yes` host already names.
- `Found::start_read` runs `tailscale status --json` in a thread (5 s) when a screen opens and on `r` in Fleet or `R` (Shift+R, outside the search box) in the session browser; `poll` takes the answer in the window's tick.
- `Found::next_batch`: the devices to dial now, so that at most `AT_ONCE` (8) are being dialled; each device once for each read. `finish` records the outcome: `Answered` (the device stays a machine while the window lives and discover is on), `NotAllowed`, `Refused(reason)`, `Version(text)`, `NoAnswer(why)`, `Busy` (a tab of it is reconnecting, left alone). `Outcome::from_said` reads the outcome from the text `tsway::failure_text` gave the link.
- The dial is a `bridges::Link` with `ts` set and `ssh` false, started by `Link::start_ts` (`tsway::dial`: connect 2 s, `Hello` as Control, 3 s answer, `ListSessions`); its result comes back as `UserEvent::Link` like a tab's. No ssh, no retry of its own: a failed link is removed at once; a link that answered is kept while Fleet, the session browser or a tab uses it (`found_keeps` in `links_tick`) and closed otherwise.
- `app_fleet.rs` (`found_tick`, run from `fleet_tick` on every tick) starts and harvests the dials; `fleet_shown` is true for a `daemon = yes` host and for an answered device, which makes it a Fleet machine (live rows through its link, else the kept list with `as of`), a session-browser machine (`host_convos`), and a tab target (`fleet_go`, `open_host_conversation`, `resume_remote`: Enter opens a remote tab that carries the `ts` mark).
- Fleet only: a device with `NotAllowed`, `Version` or `NoAnswer` is one more heading line, no rows (`Machine::unreached`, built in `fleet_machines` from `Found::unreached_lines`; texts in `screen_text`, THIS from `self_name` of the same status read, kept in `Found::me`): `not allowed · on NAME: haetty tailnet allow THIS`, `haetty X (protocol N) · update haetty on NAME` (the part of the version text before `, here`), `no haetty answered on the tailnet`. A `Refused(reason)` of another kind (tagged, shared) shows nothing, and the session browser is unchanged. The device is not counted in the head's machine count. The devices that refused or did not answer are also in `tailnet-found.json` (`entries`, `save`, `load`) and `haetty fleet --json` has them as `tailnet_unreached` (`name`, `state` = `not_allowed` | `refused` | `version` | `no_answer`, `reason`, `as_of`), present only with discover on. `haetty fleet` itself makes no connection; it lists answered devices from their `fleet-on-NAME.json`.

### `crates/haetty-gui/src/tsway.rs`

The tailnet way to a remote daemon (design/14 §14.14.5, stage TS).

- A TCP connection to the device's first Tailscale IPv4 address on `tailnet-port`, then the usual `Hello`. The daemon asks tailscaled who the peer is and answers `Welcome` or `Refused` with a reason.
- Nothing is sent before the person's Enter (or a tab set's reopen): no background probing of devices.
- A way that is refused or does not answer within a few seconds gives way to the ssh bridge when the host has one (decision 33b).
- `connect`: the connect waits `CONNECT_WITHIN`, the answer `ANSWER_WITHIN` (the daemon asks tailscaled before it reads the `Hello`), over one `Arc<TcpStream>` (`Stream::tcp_shared`) so clearing `set_read_timeout` after `Welcome` clears the reader's limit on Windows as well as Unix.
- `dial`: `connect` plus the remote daemon's running sessions, what a tab needs to attach.
- `Failure::Refused` carries the daemon's reason; `Failure::NoAnswer` means nothing listened, nothing answered in time, or the connection ended before an answer.
- `stops`: a refusal that will not change until the person acts: another user's device, a tagged or shared one, one `tailnet-allow` does not name, a daemon of another version, or one that carries Observe and View only (the window asked as View already).
- `failure_text`: `refused by HOST: REASON` (a version refusal as the bridge says it, with both versions), else that nothing answered. `text_stops` tells whether such a text stops the retries.
- `first` (decision 33b): the tailnet way for an online device with a Tailscale IPv4 address; else what the row did before (the ssh bridge for a host with `ssh-host.NAME.daemon = yes`, else a plain ssh tab).
- `then`: after a failed tailnet way, the ssh bridge when the host has one, whatever the failure; else, for a device that did not answer (no haetty listener), the plain ssh tab; a refusal stays on the tab's line.
- `host_mark(host, ts, view)`: `HOST`, or `HOST ts` (the `ts` dim) for a host reached through the tailnet, or `HOST ts view` (both dim) when the link is a `Role::View` client (stage TV2). `view_hint` is the line of a view-only tab when a key is typed, text pasted or End session on host chosen: `view only · on HOST: haetty tailnet allow THIS --input` (THIS is this machine's name from the last `tailscale status` the window read, or the word `THIS` before it read one).
- `connect` asks as `Role::Control`; a refusal that is `view only` or the observe-mode text (`retry_as_view`) is answered with one more connection as `Role::View`, never a third. `Link::by_view` and `Remote::view` say whether a tab's link is a View client; such a tab does not send `Resize` (`relayout`), its keys and pastes are not sent (`App::view_blocks` shows the hint; the client library drops every other input as well) and its session is drawn by `Compose::build` at the session's size, clipped at the right and bottom or padded with blank cells; a cursor outside the clipped part is not drawn.

### `crates/haetty-gui/src/ui.rs`

Everything haetty draws itself, as cells (DESIGN.md §1.3, §2): the tab bar, the command palette and short hints, composed with the active tab's screen into one window grid that the painter draws like any terminal.

- Neutral greys only (§2.2), mixed from the theme's background and foreground.
- Exceptions: Claude Code's attention marks (theme colour 3 waiting for you, colour 9 `?` asks you, after ccx), usage near a limit in the status row (the same two), and the diff view's tints (colours 2 and 1).
- `Greys::new`: `fg`/`bg` are the screen's default colours, `palette` is the theme's 0-15. `wait` is colour 3 (amber `●`, usage 80 % and over), `ask` is colour 9 (`?`, usage 95 % and over), `added`/`removed` are colours 2 and 1.
- `tab_name`: Claude Code prefixes its title with a state glyph and a space ("✳ Claude Code", a Braille spinner while it works); one leading symbol plus a space is dropped. Empty gives the program's file name.
- `tab_name` (stage programs): a title that is an absolute path to an `.exe`, or `X.exe - Y` with such a path (Windows PowerShell's title, `...\powershell.exe - agy`), counts as empty, so the program's file name is used (`powershell`). `path_title(title, program)` is that test plus an empty title, a shell's absolute path (`/bin/zsh`, `...\cmd.exe`) and the program's own path; `Tab::name_from` uses it to name a known program tab by the program.
- Program colour: `TabView.program_colour: Option<Rgb>` (None for shells, unknown programs and when the setting is off) and `Greys.colour_mark` (`ProgramColour`, `Off` from `Greys::new`; `with_colour_mark`). `Dot`: a `•` in the colour in the tab's first cell and a space, so the number starts one cell later (a tab without a colour keeps its layout; the name is cut before the dot); never the wait glyph `●`. `Line`: the first cell gets `CellFlags::PROGRAM_BAR` and the colour in `underline_color`; the painter draws a bar of two strokes (2 px at scale 1) at the cell's left edge over its height; no glyph and no width. The state marks, badges and the active tab's rule stay as they are. With `Off` or `None` the row is cell for cell what it was.
- `cell_width`: the cells `put` gives a character: 2 for a wide one, 1 for any other, a zero-width one (a combining
  mark, ZWJ, VS16, a Hangul medial or final jamo) included. `width`, `fit` and `fit_left` count with it, so a cut text
  never runs past `w` cells when drawn (`tabwidth::cells` is `width`).
- `fit`, `fit_left`: cut at the end or the start with `…` when longer than `w` cells.
- `put`: wide characters take two cells; clipped at the row end; returns the column after the text.
- `TabView`: `observed` is a dim `◦` (observe-only readers may see the tab, DESIGN.md §6.1); `clear` is a dim `/clear` at the right end of the tab, before its trailing pad, once a worker's context passed `clear-hint` (a hint only); `mail` is a dim `✉` (messages wait for the tab's turn to end, stage PT); `console_host` is a dim `†` (Windows: the tab runs in Windows' own console host because the shipped ConPTY could not be used, stage PW) from the first frame to the last; `host` is an SSH tab's host, dim, after the name (stage P6).
- `Bar { tabs, widths, active }`: a tab row and the cells of each tab (`tabwidth::layout`); `Bar::auto` (tests) lays
  the tabs out at the default maximum without memory.
- `tab_bar`: ` 1 name ` per tab in its width (the rest of the row blank), all on the terminal's background (no band, no separator). The active tab's text is in the foreground colour and the renderer underlines its whole share with a thin line of that colour (`CellFlags::TAB_ACTIVE`); other tabs are dim. No accent colour except the attention marks. An exited tab stays dimmed even when active (DESIGN §3.10). The attention mark shows on other tabs only (`tabwidth::attention_shown`). The `/clear` hint needs room for it and a name. The host is drawn whole, cut to three cells and `…`, or left out (`tabwidth::host_cells`). The program colour mark (`Greys.colour_mark`: off, dot or line) is drawn in the first cell (dot) or as a `PROGRAM_BAR` at the tab's left edge (line), before any cut of the name; see `programcolour.rs`.
- `tab_bar_dim` (stage MV1): the tab row of a pane without the focus: every label dim and not bold; the active tab keeps its underline (dim).
- Strip (stage LY1): `Compose.strip: Option<StripDraw>` (`cols`, `rows` of cells, `outline`) is drawn at `x = 0` from the first row below the tab bar. With a strip the one-pane screen and its cursor start at `x = strip.cols`, the status row is `cols - strip.cols` wide and starts there, and the settings or agent-view grid, the diff overlay (not a docked diff) start there too, so the strip and the sidebar stay beside every overlay. `outline` is a `┃` in the normal grey over all rows at that column while the strip's line is dragged. Strip cells are never the program's (`HAETTY_UI`). `strip: None` is the old compose.
- Panes (stages MV1, MV2): `Compose.panes: Vec<PaneArea>`, `Compose.seps` and `Compose.outline`. Empty `panes` is the one-pane path, unchanged. Otherwise each `PaneArea { rect, bar, more, screen, status, focused, dock }` is drawn at its rect (absolute in the composed grid): its tab row (`bar`, with `more` such as `1/2` or `2/4` dim at its right end), its program's screen clipped to the rect, its status row; a pane with no screen shows `EMPTY_PANE` in the dim grey on its first row. The output cursor is the focused pane's, translated; the other panes' cursor cells get `CellFlags::HOLLOW_CURSOR`. `draw_seps` draws each `seps` entry as a `│` column or a `─` row in the dim grey (`HAETTY_UI`) and joins them where they meet (`┼ ├ ┤ ┬ ┴`, by which neighbouring cells are separator cells; any other cell keeps its own glyph, so two panes draw only `│` or `─`). `outline` (`Outline::Lines` for a separator drag, `Outline::Box` for a tab drop) is drawn by `draw_outline` after the panes and before the diff, palette and hint, in the normal grey, never as program cells. A focused pane with `dock > 0` gets the diff in the right `dock` columns of its body (`pane_dock_rect`) and keeps its cursor; otherwise the diff is the overlay over the focused pane's body. The caller passes no window tab bar or status row then, except the integrated title row.
- `Palette` modes:
  - `Rename`: the query is the active tab's new name.
  - `Closed`: closed tabs, (name, details) each.
  - `NewTask`: seven questions: title, description, scope, related files, model, effort (optional ones may be blank), then repository and base (`prefill` starts the last one; `answers` are the first six). `Palette::task_step`: Enter takes the answer and asks the next; the title is required.
  - `HostTask` (stage R7): step one picks a host with `daemon = yes`, step two takes the title.
  - `Message`: a message for the active worker.
  - `Answer` (stage PT): the person's answer to a session's `haetty ask`.
  - `Tasks`: tasks whose worktree can be removed. `Agents` (stage PH, H3): every tab's agents.
  - `Note` (stage PL): step 0 the note (`about` names the attached candidate), step 1 its group from `groups` or a new name; Tab marks an incident. `Group`: another group for lesson `id`.
  - `NameConversation` (stage P4): haetty's own name for a conversation.
- `Palette::matches`: actions whose label contains every word of the query, any case.
- `Palette::draw`: one overlay (§1.3) over `grid` rows `top..`. A long query keeps its end (the cursor) in view; the right-hand text takes at most half the row and keeps its end (a folder's last parts).
- `pct`: fixed width (`  7%`, ` 42%`, `100%`) so the row does not shift.
- `status_row_with`: Claude Code's status row (bottom, Claude Code tabs only): context, rate limits, cost, files changed with the diff key, and "esc to interrupt" while it works (Claude Code hides that hint when a status line is set). Greys; amber/red only at 80 % / 95 %. Before Claude Code has sent anything (`None`) the row is blank on the terminal's background: it is reserved (its arrival must not resize the program, DESIGN §3.10) but shows nothing. `saving` adds a dim mark (`saving-mode`).
- `GEAR`: `⚙` with VS15 (text presentation); `≡` where the fonts have no single-colour ⚙ (DESIGN.md §2.4; `Win::gear`).
- `status_row_gear`: keeps the last two columns free for the settings button; items are cut first, the button never moves. With `narrow` it also keeps two columns left of those for the sidebar-narrow mark (`NARROW_MARK`, a dim `▐` in `Greys::dim`, the second column blank); a row too short for both draws neither. The mark never changes the row's width and is not a hit target.
- `Gear`: dim, normal under the pointer; over a program's cell it keeps that cell's background.
- `when`: shown in UTC, marked (no platform UTC offset without a dependency). Civil date from days since 1970-01-01 uses Howard Hinnant's algorithm.
- `fit_link`: the scheme and host stay whole, the rest is cut in the middle (its end, often a file name, stays); controls show as U+FFFD.
- `link_row`: the target over a whole row, dim, shown before it can be opened (Ctrl+click) since text and target may differ. `note` (why a click did not open it) follows the target, which keeps its width or half the row when longer.
- `hint`: one short hint over the bottom row, right-aligned, dim (§2.2: no pop-ups).
- `Compose`: `top` chrome rows (tab bar) above the tab's screen, then overlays. The cursor moves with the screen; while the palette is open it sits in the query line. `diff` hides the cursor. Cells that are the program's come from the screen; every other cell is haetty's and gets `CellFlags::HAETTY_UI`, including cells the palette and hints changed. Over a program's cell a button keeps the background.
- `Compose::build_in(old)` (stage LY11) builds the frame in the cells of an older frame: `emptied` sets every cell to the default and `copy_cell` copies into the text a cell already has, so that a frame costs few allocations. `recompose` hands it `Win::spare`, the frame before the one shown, and keeps the replaced frame there; the window holds two frames of cells in place of one. `build()` exists only in tests: it builds each scene fresh and in two used buffers of other lengths, and the three must be equal.
- `TabView.program` (the short name of a program tab): drawn dim before the tab's name, only when the tab has room (6 more columns than its label); every other `TabView` has `None`, so no existing frame changes.

### `crates/haetty-gui/src/updatecli.rs`

Command lines of the updates (stage PU, DESIGN.md §3.17):

- `haetty update --check [--json]`: asks the release server once and prints what it found. No command line downloads, applies or rolls back an update: only the person's input in the settings panel does.
- `haetty install-layout put|activate|list|prune …`: the installed layout (`haetty_update::layout`), the engine of `tools/install-stable.sh`, the same code the in-app update uses. It never downloads anything.
- `haetty release-manifest …`: writes a release's `manifest.json` for `tools/release.sh`.

`guard`: a test (`HAETTY_TEST_TMP` or `HAETTY_RUN` set) may only write inside its run directory. `check`: one request, or none with `update-check = false`.

### `crates/haetty-gui/src/updater.rs`

The window's updater (stage PU, DESIGN.md §2.4, §3.17): one background thread that checks, downloads and installs when asked and reports back through the event loop (`UserEvent::Update`). It never runs the network on the window's thread, so a slow or absent network changes neither the start nor a key's way to the screen.

- Automatic checks: 30 s after the window opens (`FIRST_CHECK`), then once a day (`state::Check`); only for an installed build of the stable instance with `update-check` on. Never a dev instance, a cargo build or a test run (`HAETTY_TEST_TMP`), unless a test build (`update-test` feature) is asked to with `HAETTY_UPDATE_TEST=1`.
- `HAETTY_UPDATE_TEST_FIRST_MS` shortens a test build's first wait; that check runs whatever the daily schedule says (`scripts/e2e/update.sh`).
- A download starts only from the person's press in the panel.
- The release URL's query (download tokens) never reaches the log.
- `dir`: `<state>/update/`. `my_name`: this version's name in the start guard, its version folder or `single`.
- `Updater::confirm_at`: a new version's first start is confirmed at this time (`state::CONFIRM_AFTER`). `Updater::note` is set after an automatic rollback, also one that failed; `note_shown` adds to a failed one the panel's "Roll back to X" row, when a version before is installed.
- `hand_over` (Windows, before `start_guard`): a versioned install whose `current` is a newer version starts `current\haetty.exe` with the same arguments and ends, so a taskbar pin into an old version's folder opens the newest one. It returns, and this version opens as usual, when `current` is the same version or older (rolled back), has no executable or does not start; when the start came from a terminal or from another haetty window (`HAETTY_WINDOW`, `HAETTY_WINDOW_OWNER`, `HAETTY_ATTACH`: that window has written this process's pid down); and unless it is clear that no daemon serves this version: `no_daemon_for_this_version` takes only "not running" and a refusal of the protocol version for that, so a busy pipe, a denied access or a broken answer keeps this version, and so does a daemon that only sessions without a window keep up (a newer version with another protocol could not reach its sessions; the newer version's protocol is not looked at, so with an equal one the older version stays too). `newer_current` compares the version numbers of the folder names without the commit.
- `start_guard`: at start, before the window: `state::begin_start` with `this_process`, the time and `is_running`. Returns whether to watch this start (`Watch` and `Beside` alike: the window confirms 20 s after `Updater::start`, which runs after the daemon has answered; a start beside the counted one does so also when the counted process has ended meanwhile), or rolls back and starts the version before in this process's place (it does not return then). The window marks that this version got as far as its window while it is made.
- `this_process`: this process's PID and start time (`fgwin::born_of_pid` on Windows, `panelprog::start_of` on Linux, none elsewhere: the start is then counted without a record and the next one rolls back as before). `is_running(p)`: the same PID has the same start time, has not ended (`wait::pid_ended`) and its program has this program's file name (`is_haetty`; Linux's " (deleted)" counts), which tells a reused PID apart, also after a reboot where Linux start times begin again.
- `start_failed`: called by `fatal` before a message is shown: `state::fail_start` for this process. A start that failed gives its record up, so the next start rolls back while the message is still open. After a refusal of the protocol the count is already back, and this changes nothing (a test holds the two ends apart).
- `relaunch`: starts `launcher` with this process's arguments in its place.
- `launcher`: the link of a versioned install (it follows updates), else this executable.
- `restart_after_close(r: Restart)` ("Restart now", after the window closed; `Restart` has the install's form, the version before, the daemon's PID, `wait` and `ending`): waits up to `wait` for this instance's daemon to end (`ended_within`; its sessions are closed; it exits 10 s after the last window), starts the new version detached, also when the daemon still runs (the new version's start then says what keeps it: `connect_failure`), and watches it for 20 s. If it ends that soon without the `up` mark, the link goes back to `previous` and the version before starts instead (it shows why): `back_after_a_failed_start` rolls back and leaves the note, also when the rollback fails (then `pending` stays, so the next start tries again, nothing is started, and the log has an error). `start_guard` does the same through `back_at_the_start`, but `begin_start` has removed `pending` by then: when that rollback fails the new version runs on unwatched, and the note says so much. The note names versions only; paths go to the log. The daemon is watched by PID: a connection to ask would keep it busy and never idle. With `wait` zero it waits up to `OWN_WAIT` (15 s) for the PIDs in `ending` instead (`programs_ended_within`): the programs of this window's own sessions, which the daemon ends when the window closes, so that the new window does not resume a conversation whose Claude Code still runs. On Windows it gives the new process the right to come to the front as soon as it runs (`AllowSetForegroundWindow`), because this process's own window is hidden by then; the call does nothing when this process has no such right, as after the person went to another program.
- `restart_wait(new_protocol, mine, live, tailnet)`, from `Win::restart_plan` when the restart is asked: `RESTART_WAIT` (30 s), or no wait when the new version's protocol is this one's and `kept_by` names something that keeps the daemon (sessions that are not this window's, `tailnet-listen`): the daemon would not end, and the new window can use it. With nothing keeping it the wait stays, so that the new version starts its own daemon. A rollback's restart does not know the other version's protocol and waits. `own_programs(mine, live)` gives `ending` for the case without a wait: the PIDs of this window's sessions that no other window shows (the ones `close_plan` closes).
- `daemon_older(daemon_pid)`, after the window's connection: the version whose program the daemon is, when that is another installed version (`daemon_version`); then one warning in the log, "the daemon is still the build of X", and the Updates group gets a **Daemon** row (`settings::Up::Daemon`, shown only then, as the group's last row so that no other row moves): `daemon_row` says the build and what keeps the daemon, from the same list as the Still running row (`kept_by`), read when the panel opens: "kept by …", "no other session keeps it", or "its sessions could not be listed" when the daemon's list could not be read.
- `connect_failure(e, tailnet)`: the text for a window whose first connection failed (`Win::create`, the only caller). For a refusal of the protocol version (`refused_for_protocol`: `Refused` that starts with "protocol version", which only the daemon of another version gives) it calls `refused_start`, asks `older_daemon` and returns `older_daemon_text`; every other error is the error's own text and changes nothing.
- `refused_start(dir, me, this, e)`: `None` unless `e` is that refusal. Then `take_back_start`: `state::forgive_start` takes this process's count back from `pending`, and `state::mark_up` writes the `up` mark so that a window waiting in `restart_after_close` (any version since 0.11.0) sees no failure; the mark is written whenever `pending` names this version, also when no count was there (a count that could not be written at the start). `Counted::TakenBack` when the writes worked, `Kept` when one did not, `NotWatched` when nothing is pending for this version. A test reads the sources: only `Updater::start` and `take_back_start` call `mark_up`, only `refused_start` calls `take_back_start`, only `connect_failure` calls `refused_start`, only `Win::create` calls `connect_failure`.
- `ends_as_meant(exit_code, restarting)` and `quick_end()`: `main` calls them after the event loop returned without an error. For exit code 0 and no restart into another version, `state::forgive_quick` gives this process's count back once for an update (`Counted::TakenBack`; `Kept` when it was spent, when another process is the counted one, or when the write failed; `NotWatched`, and no log line, when nothing is pending).
- `main::not_a_program(options, missing)`: the line for a window start that names a program `missing` is certain about (`updater::named_program_missing` with `config::child_env` of this process's environment, as a session is sent it), else `None`; `None` too for a start that names no program and for `haetty ssh`. `main` asks it first in the window arm and ends with exit code 2. A word with a folder part gets the line of a program after `--`, without a subcommand hint. `nearest_subcommand(word)`: the implemented subcommand at most two edits away (one for a word of up to four letters). `haetty help [SUBCOMMAND]` and `haetty version` are parsed in `parse_command` and end with exit code 0 (`parse_exit_code`); in `parse_args` a first word that begins with `-`, is longer than one character and is no option is `unknown option`.
- `named_program_failed(named, error, program, env)`: called by `Win::start_tabs` (the only caller) when the tab it opens because a program was named, or because nothing else is there to open, could not be opened. It finds the state folder and this version's name and hands the rest on to `named_program_mistake(dir, me, this, named, error, program, env)`, which joins the three facts and takes the count back (`Some(Counted)`) or leaves it (`None`); the tests call that one with a folder of their own. `named_program_not_started` is the whole rule: `named` (`Options.explicit_program`: this call's command line had a program word, or it was `haetty ssh HOST`, whose program is `ssh`) an error that starts with `haetty_daemon::CANNOT_START` (the daemon's answer to every failed spawn), and `missing`: `named_program_missing(program, env)`, asked with the program and the environment `start_tabs` sent for that tab (`self.command.0`, `session_env`). On Windows it is true only for a bare name, a whole path with a drive letter (`C:\dir\name`, asked without the search path: nothing at that path as written or with one of the endings) or a relative path with a folder part (`haetty_pty::from_the_folder`; asked the same way under every folder of `first_tab_folders(launch, home)`: the folder the window was started in and the home folder, the two `config::start_folder` can give the first tab, each a path with a drive letter that is there, else "not sure"; `named_program_missing_in` takes the folders, so the tests hand them in); `\name`, `C:name` and `\\server\share\name` are "not sure" that is not `claude` or `haetty` (the daemon's own folder, which it puts before the search path of a tab with Claude Code's integration, holds those two), with one `PATH` and one `PATHEXT` in that environment (two entries of one name with different values, or an entry of the search path that is no whole path, make it "not sure"; empty entries are passed over, and the lookup is given the path without them), when `haetty_pty::resolve_program` (the daemon's own lookup) answers not found and no entry of that name, with or without one of the endings, is on the search path at all (a Store alias or a folder is not a plain file and makes it "not sure"). On other platforms it is false. Not sure counts as a failed start. Then `forgive_named_program`: `state::forgive_start` takes this process's count back from `pending` (`TakenBack`; `Kept` when another process holds the count or the write failed; `NotWatched` when nothing is pending for this version), and the result goes to the log. The `up` mark is not touched: `Updater::start` wrote it before the first tab. The start still ends as before, through `fatal` where the tabs open at once and with exit code 1 from `start_pending` where they open after the first frame (Windows, Wayland). Not forgiven: the same error without a named program (the default shell, the config file's program), any other error, and a named program that started and ended. Tests hold the rule, the count before and after, both ways to `start_tabs`, and that `state::forgive_start` has these two callers only.
- `older_daemon(form, ask, image)`: for version folders, asks each other installed version, newest first, with `ask` (`ask_status`: that version's own `haetty status --json` through `hosts::output_within`, 3 s; `STATUS_ARGS` is a subcommand in every released version, so it is no window start and is not counted) until one answers with a daemon PID. `Older.answered` is that version; `Older.version` is the folder of the daemon process's program (`image`: `fgwin::image_of_pid` on Windows, `/proc/PID/exe` on Linux) when that is a version folder of this install, else `None` (a path through the link, or one that cannot be read, names nothing). `windows` and `alone` count the sessions with and without a client. The link and this version are never asked.
- `older_daemon_text(reason, older, tailnet, counted)`: who still runs, what keeps it (sessions in open windows, sessions without a window, `tailnet-listen` when it is on in this window's settings: a daemon since 0.10.0 then does not exit by itself, also on Windows, where those versions could not listen), that nothing was ended, when it exits (and to wait that long: asking it restarts its 10 s), and for `TakenBack` that the start was not counted and nothing was rolled back; for `Kept` that a rollback may follow. Other programs connected to the daemon cannot be seen from here and are named only as a possibility.
- `still_running(new_protocol, mine, live, tailnet)`: before an update, what keeps this daemon up when the release's protocol differs from `haetty_proto::wire::VERSION`: the sessions of `live` (the daemon's `ListSessions`) that are not this window's (`mine`), split into those attached elsewhere (`attached > 0`: other windows) and those with no client (detached workers, held or ended tabs), and `tailnet-listen` when `tailnet` (this window's setting is not `off`: the daemon then never exits by itself). `None` for the same protocol (the new windows talk to the running daemon) or when nothing else is there. `Win::refresh_update_remains` asks the daemon when the settings panel opens and before each key in the Updates group (never per frame); the panel shows it as "Still running", asks a second press for Download and moves Restart's first press to Later. Nothing is ended.
- `Detach`: a started window is its own process group on Unix (it outlives the process that started it).

### `crates/haetty-gui/src/wait.rs`

`haetty wait`: waits for one thing and prints one line about it (stage G3).

```text
haetty wait pid PID
haetty wait file PATH --contains TEXT
haetty wait file PATH --changed
haetty wait screen SESSION --contains TEXT
haetty wait event SESSION --stop
haetty wait event SESSION --permission
haetty wait worker ID|any [--until STATES]
```

- `pid`: the process ends (Linux: `/proc`; Windows: the process handle; other systems unsupported).
- `file --contains`: the file has TEXT, counting from its start (text already there is found).
- `file --changed`: the file appears, or its size or time changes.
- `screen`: an observable tab's screen has TEXT, now or later.
- `event --stop`: an observable tab's turn ends (Claude Code's Stop or StopFailure hook), after the wait starts.
- `event --permission`: an observable tab asks for a permission answer (attention `Ask`), now or after the wait starts.
- `worker`: a task's worker state (`haetty workers`) changes, or is one of STATES.
- Exit codes: 0 condition holds; 124 (`EXIT_TIMEOUT`, as `timeout(1)`) when `--timeout` (600 seconds by default) passes first; 3 (`EXIT_NOT_OBSERVABLE`) when the tab is not observable (screen and events are for observers only, as `haetty screen` and `haetty events`); 1 on another error, a tab without Claude Code's integration (no turn events), or a session that exits or is closed before the event; 2 for a bad command line.
- File, process and screen waits look again every 200 ms (`POLL`). Event waits are streamed by the daemon as events are written, so they never read the event log again; `watch_events` uses cursor `u64::MAX` so nothing written before now is sent.
- `Cond::parse`: the command line has no `--timeout` in it (the caller takes it out).
- `FileText`: reads the file piece by piece as it grows; keeps the last `text` bytes as `tail` because a match may start there; a file replaced or truncated is read again from the start; `complete_len` holds back bytes of a UTF-8 character the writer has not finished.
- Program sessions (stage programs): `event SESSION --stop|--permission` accepts a session with no Claude state but a `ScreenView.program_mark`. `--permission` is met at once when it asks now, else by the next `program` log event with `state=asks`; `--stop` by the next `waits`, `done` or `error` after a `working` (a `working` event, or the state when the wait started). `program_hit` is that rule, `wait_events` takes its `working` flag; a Claude session passes `None` and is judged by `event_hit` as before. A session with neither is refused with exit 1.

### `crates/haetty-gui/src/winplace.rs`

Where a restored window goes (stage MW1, design/20 §20.5.7), pure and without winit types: `Mon` is a monitor (name, position, size in physical px, scale, primary), `Size` a size in pixels or cells, `Place` the outcome.

- `place(row, monitors, positions)`: the target monitor is the one named in the row (exact name), else the primary, else the first, else none (on X11 a monitor's name is its RandR output; on Windows `\\.\DISPLAYn`). The size is the row's pixels when both are known and the target's scale is the row's (within 0.01), else its cells when known, else none (the default grid). The position is the row's offset from its monitor's top-left, also on a substitute monitor. `positions == false` (Wayland) or no target: no position and the size in cells. `maximized` is the row's; `scale` the target's, and none on Wayland, where the compositor picks the output (the first one listed would be a guess: a 2x panel listed first made a window on a 1x output twice its size).
- `clamp(monitor, offset, size)`: the size shrunk to the monitor's, and the absolute position (`monitor.x + offset.0`, ...) moved so the whole inner size is inside the monitor's rectangle. The rectangle is the whole monitor: winit gives no work area, so on Windows a window may end under the taskbar (not checked on Windows yet).
- Tests: a named monitor that is there (place and pixels), a missing monitor (the primary, clamped), no primary (the first), offsets off every side, a window larger than its monitor, another or an unknown scale (cells), Wayland (no position, cells, no scale), maximized, no monitors.

### `crates/haetty-gui/tests/bridge.rs`

`haetty bridge` (stage R1, design/14 §14.4-§14.5, §14.9).

- In process over two pipes (no ssh), then through an isolated sshd on 127.0.0.1 whose "remote" is a second haetty instance with its own socket, state and `HOME`: attach, input, a 2000-row firehose, the remote login's environment for new sessions, `--observe` refusing Control, Report refused, a client of another protocol version refused with both versions, and no ssh started for a host without `ssh-host.NAME.daemon = yes`.
- The person's real `~/.ssh` is never read: ssh gets `-F` and every file it needs is in the run folder.
- Both platforms, without ssh: the daemon's endpoint under the bridge (Unix socket; Windows named pipe: a write beside a waiting read, a shutdown ending a waiting read, either end's close ending the other); a stand-in daemon shows what the bridge puts into the `Hello` and that every byte value passes both ways unchanged, through `serve` in process and through the program on pipes (Windows: console build and a windowed one, as the release build is).
- Windows: the sshd part is `through_the_test_sshd_on_windows`, run by `scripts\e2e\windows\bridge.ps1`, which owns the test sshd (Git for Windows' MSYS sshd) and hands it over in `HAETTY_TEST_SSHD_*`; without them it prints one SKIP line. `remote_check_starts_ssh_with_a_console_without_a_window_and_ends_with_ssh_s_line` checks that `haetty remote check` starts ssh without a console when it has no console window.
- `hello_of_24`: a protocol-24 `Hello` (0.7.x, no `via`) as postcard writes it: variant 0, the magic, version 24, `Control`, "old".

### `crates/haetty-gui/tests/cmdline.rs`

The exit code and line of a command line that cannot be used, from the real executable (the PW3 merge's `16dee2f`). Every command line is one the parser refuses, so nothing connects, starts a daemon or opens a window. On Windows a release `haetty.exe` is a GUI-subsystem program (a debug build's is a console program); the test prints which one it ran.

### `crates/haetty-gui/tests/common/mod.rs`

Shared by the integration tests that run a real `haetty daemon` on Linux and Windows (T5): the binary, an endpoint, the daemon, and process queries (alive, threads, children) without extra dependencies (`/proc` on Linux, PowerShell / `tasklist` on Windows).

- `bin`: `HAETTY_TEST_BIN` when set (a Windows test executable built in WSL carries a Linux path in `CARGO_BIN_EXE_haetty`), else the one cargo built.
- `proxy_layout` (Windows): `dir\exe` holds the test's `haetty.exe` and beside it `haetty-headless.exe`, so a daemon started from it makes the claude proxy folder of shell tabs (only with `haetty-headless.exe` beside its executable). Both are hard links (or copies) of the debug `haetty.exe`, a console program that runs the same `haetty_cc::proxy::main` when started as `claude`.
- Windows windowed program: a link to one copy per test run of the console build with the PE subsystem field set to 2; a windowed build under test (`HAETTY_TEST_BIN`) is linked as it is. A console program has subsystem 3.
- `ended`: after `within` the child is stopped (by its handle) and `None` is returned.
- `endpoint`: a socket in `dir/rt` (0700) on Unix, a named pipe on Windows. The daemon writes Claude Code settings files into `dir/rt`.
- `TestDaemon`: when the test ends, also by a failed assertion, a daemon still running is ended with its sessions; one left behind keeps its sessions' programs and, on Windows, the handles the test run's output goes to, so the run never ends (PW4's record, "For kramers" 10).
- `close_sessions`: closes every session and waits until the daemon has none and their programs and everything those started have ended. Call it before killing a daemon: on Windows a session's programs and console host stay behind when the daemon is killed, and a session leaves the list before its console is closed.
- Windows process table: a PID alone names a process only for a moment (Windows reuses an ended process's PID), so two readings are the same process only with the same start time; a process naming an older, ended process of the same PID as its parent is no child.

### `crates/haetty-gui/tests/completions.rs`

`haetty completions SHELL` driven by the real shells: bash on Unix (the completion function called as bash would), PowerShell's `TabExpansion2` on Windows. Skipped when the shell is missing. `CASES` maps words typed so far (the last being completed) to expected candidates. Uses pwsh 7 when there is one; Windows PowerShell 5.1 calls no native completer for a bare `-` / `--` (its own limit), so that case is skipped.

### `crates/haetty-gui/tests/daemoncrash.rs`

A daemon that dies (killed by its own PID, stage S4): the client notices (`is_lost`, then `Exited` for every session it shows) and the sessions' programs, the child and a grandchild, end with it so no orphan keeps running. Real `haetty daemon` binary in a test run directory. Linux (SIGKILL; the closed PTY hangs the programs up) and Windows (TerminateProcess; the pseudo console closes), T5.

### `crates/haetty-gui/tests/daemonkill.rs`

Windows: what a killed daemon leaves of its shell tabs. Counterpart of `scripts/e2e/daemon-kill-shells.sh` without a window.

- A daemon started from `common::proxy_layout` runs a cmd tab, a Windows PowerShell tab and a Git Bash tab; each starts a background program and `claude`, typed at its prompt, which goes through the proxy to a fake real claude that starts a child. The daemon is ended by its PID and nothing below it may stay: shells, background programs, proxied claudes, their children, console hosts.
- Rows that stay (`docs/history/2026-12-04-pw3.md`, "A killed daemon"): a client that goes leaves sessions and programs; a closed session ends what its console holds and leaves what left that console, also when the daemon then exits by itself; a new daemon on the same pipe and state folder runs sessions again.
- One row changed with the job: a program that asks to leave it (as the daemon of another instance does) is refused, starts inside it and ends with a killed daemon. The second test checks that a program with a console of its own outlives its tab when the tab is closed but ends with a daemon killed while its tab is open.
- `type_until`: types `line` at the prompt until `file`, which the line writes, exists; a shell still starting drops what is typed.
- The leaving program is run by the test above as a tab's program (`LEAVE_ENV` names the file for its answer); alone it does nothing. Its flags and second try are `haetty_proto::client::spawn_daemon`'s.

### `crates/haetty-gui/tests/handles.rs`

Windows: sessions leave no handles behind in a real `haetty daemon`. Each session has a job object for its programs and the daemon holds its only handle: while sessions are open the daemon has one job object more per session; after hundreds opened and closed (a third waiting, a third printing, a third already ended) its handle count is back near the start and it holds no job object more than before. `three_thousand_sessions_leave_no_handles` is the long form (`-- --ignored`; `HAETTY_TEST_SESSION_ROUNDS` rounds of three sessions, default 1000).

### `crates/haetty-gui/tests/ide.rs`

haetty as Claude Code's editor (DESIGN.md §13.9, stage P3c): a real `haetty daemon`, a fake `claude` that records its `CLAUDE_CODE_SSE_PORT`, and the test as Claude Code on the WebSocket, as Claude Code 2.1.329 speaks it. Proposals reach a Control client and are answered only by a person's input; the lock file lives as long as the session. The fake claude is a sh script on Unix, `haetty_testkit::fake::named` on Windows (daemon from `common::proxy_layout`).

- `profile`: a Windows profile folder needs `AppData/Local`; a program that asks Windows for its local profile (PowerShell, for its module cache) otherwise gets an empty path and writes relative to its working folder.
- `assert_private`: the lock file is this user's alone: mode 0600, or on Windows one access entry (full control, not inherited).

### `crates/haetty-gui/tests/instances.rs`

Instances (DESIGN.md §3.9): a stable and a `HAETTY_INSTANCE=dev` daemon (real binary) run at the same time without touching each other: separate sockets, state directories, sessions, event logs; ending one leaves the other serving; `status` follows `HAETTY_INSTANCE`. On Windows the two daemons are two instances named after this test process: the pipes of the stable instance and of `dev` carry only the user's SID, so they are the person's own wherever the folders point. Their names are compared and never opened. `names` checks every name an instance goes by against the folders under `tmp`; its config folder is its own too (the settings panel writes only `config_dir()/config`).

### `crates/haetty-gui/tests/mcp.rs`

`haetty mcp` (stage P5) against a real daemon, used as an MCP client uses it: every tool; a session whose observing is off that no tool shows or names; no tool that types; bad requests; fuzzed input (each line gets at most one answer, every answer is a JSON-RPC object, none names the hidden session, the server keeps running); a cancelled call; `mcp install` / `uninstall` showing and running Claude Code's own command.

### `crates/haetty-gui/tests/mcp_install.rs`

Windows: `haetty mcp install` / `uninstall` (stage P5's Windows lines, PW4), with a recording fake claude first on `PATH` (never the real one).

- The line `--print` shows is pasted into cmd, Windows PowerShell 5.1, PowerShell 7 and Git Bash (each hidden) and must start claude with the same arguments in all, also when haetty's path has a space or Hangul.
- Enter runs `claude.exe` and an npm-style `claude.cmd` with those arguments.
- The program named is the `haetty.exe` on `PATH` behind the install's `current` junction, never a `\\?\` path.
- In a tab (the proxy folder's console `haetty.exe` in a terminal of its own, no window) Enter reaches the question.

### `crates/haetty-gui/tests/child_console.rs`

Windows: the program that `haetty orch slot run` and `haetty mcp install` start, with a windowed `haetty.exe` (`common::windowed_at`). A stand-in for it notes its console's window, how many programs share the console, and whether its input has ended.

- Started by a program without a console, and by the proxy folder's `haetty.exe` on a windowless console with pipes (as Claude Code's Bash does): the program has no window.
- In a tab, `slot run` as typed and `mcp install` with Enter from a pipe: the program shares the tab's console.
- The input given stays: `NUL` reads as ended, not as the console's keyboard.

### `crates/haetty-gui/tests/mcp_stdio.rs`

Windows: `haetty mcp` started the ways an MCP client and a person start it (stage P5's Windows lines, PW4). The release `haetty.exe` is a windowed program (PE subsystem 2) with no console of its own; a client hands it pipes, a shell hands it files. Checked for the console build, a windowed one (`common::windowed_at`) and the proxy folder's console `haetty.exe` (`haetty-headless.exe` forwarding to the windowed one, when built beside the program under test):

- every line written ends with one `\n` and holds no `\r`;
- bytes are UTF-8 whatever the console's code page;
- a request ending in `\r\n` is answered;
- a folder named in Hangul comes back as given.

Shells run hidden; what PowerShell's own pipeline makes of the bytes is printed, not judged. `PS_SETUPS`: a Korean console left as it is, the usual two UTF-8 lines (in Windows PowerShell 5.1 they put a byte order mark before the first line sent), and UTF-8 without the mark. A request file saved by Notepad or by 5.1's pipeline once `$OutputEncoding` is UTF-8 starts with a byte order mark.

### `crates/haetty-gui/tests/messages.rs`

Messages between sessions (stage PT, DESIGN.md §8.6), end to end: a real daemon, the real `haetty hook` reporter, fake `claude` programs that record every byte they read. Checked on the bytes that reach the program: nothing while a permission question waits or before a turn ended; one whole paste and one Enter after; nothing after a cancel or "Stop messages"; an Observe client cannot send; an ask is answered without a paste. The fake reads a raw terminal on Unix (python3) and each key through the pseudo console on Windows (`[Console]::ReadKey` in a `haetty_testkit::fake::named` claude.exe). The handoff test covers `haetty handoff --to new-window` without a window (refusals, the request the session gets) and `--to new-tab` (the summary's copy, the task with `session` and `parent`, the detached session); the state folder's name has a space and Hangul.

### `crates/haetty-gui/tests/migrate.rs`

Migration from the former name (DESIGN.md §3.9), real binary: the old config file and tab sets are copied when haetty has none (originals stay, an existing haetty file is never overwritten); a running daemon of the old name is reported and left alone (played by this binary with its own directories so it migrates nothing). The daemon runs the same migration as the GUI. On Windows it all happens in an instance named after this test process: the stable instance's pipes (`haetty-<SID>`, `ccterm-<SID>`) are the person's own wherever the folders point.

### `crates/haetty-gui/tests/observe.rs`

The observe-only interface (DESIGN.md §6.1) against a real daemon:

- a session nobody allowed is invisible (screen denied, no events); an allowed one is visible;
- an Observe connection cannot type, resize, close or change observability; a Control connection cannot use the observer's requests;
- following the event log delivers only allowed events, also through `haetty events --follow --json --since CURSOR`;
- a cursor continues where it stopped, also across a daemon restart (what was allowed in the old run is not shown by the new one);
- `bridged`: a connection as `haetty bridge` makes it, `Hello` with `via: Bridge` and the bridge's environment.

### `crates/haetty-gui/tests/orch_queue.rs`

The queue that runs (stage OQ1, design/27), end to end. The built binary's `daemon` runs with HOME, XDG, Claude and
haetty folders under `haetty_testkit::run_dir`; `haetty orch run` runs as a subprocess; every `haetty orch` command
goes through the binary; `worker-command` is a fake `claude` in the run's `bin`. The fake reads the item's title from
the first line of its prompt (`act-WORD-NAME`) and reports through the real `haetty hook` as Claude Code does:
SessionStart, UserPromptSubmit, then Stop with a STATUS report. `ask`: a PermissionRequest, then it waits for the file
`answer-NAME` that the test writes in the person's place. `background`: a Stop with `background_tasks`, a second
turn, then verified. `quick`: verified, then it exits. It records its pid, name, act and `HAETTY_ORCH_ITEM` in
`fake-started`, and stays idle recording every byte it reads in a raw terminal (python3, as in `orchestrator.rs`).

The tests (each waits at most 180 s for a condition):
- `ten_items_run_to_the_end_two_at_a_time_in_their_order_and_no_question_is_answered`: ten items, `orch-active = 2`,
  with dependencies, a held item resumed later, a skipped item whose dependent still runs, an item added under
  `CLAUDECODE=1` that its own `orch approve` cannot approve (exit 1), that starts only after the person's
  `orch approve --seen V` and sits in the decisions as `approve` until then. The LLM edits that item after the
  person's `show --json` read version 1; the person's `approve q7 --seen 1` exits 1 with the stale-version text; the
  item stays ready with no attempt through the whole run (no `orch_start` before the one `orch_approved`, which
  carries `version=2` and comes after `orch_edited`), and starts after `approve q7 --seen 2`. Checked
  from `events.log`: every started item started once, no start before its dependencies were done or skipped, at
  most two items starting or running at any start. The asking item stays `asks` in the decisions until the answer
  file exists; at the end the decisions hold only the blocked item; `orch stop` ends the runner with 0; no worker
  received a byte.
- `a_runner_killed_in_the_middle_of_a_start_comes_back_without_a_second_worker`: a runner killed by its PID while a
  start waits for the task lock (the test holds `tasks/.lock`); the next runner makes the cut start again and every
  item ends with one task record and one worker.
- `the_runner_refuses_and_starts_nothing_while_orch_is_off`: `orch run` and `orch run --once` exit 2 with the off
  text and start nothing.
- `a_start_that_keeps_failing_gives_up_after_three_attempts_and_never_starts_a_fourth_time`: an item whose
  repository was removed is refused three times, the third requeue makes it `gave_up`.
- `a_cancel_and_a_stop_while_starts_wait_for_the_task_lock_leave_no_task_and_no_worker`: with two starts waiting for
  the task lock, `orch cancel q2` and `orch stop --close`; q1's task, made after the stop, is taken back and q1 is
  ready again, q2's start is refused as cancelled, the runner ends with 0, and no task, branch or worker is left.
- `a_runner_killed_while_it_makes_a_task_comes_back_and_finishes_without_a_refusal`: a runner killed by its PID
  inside `git worktree add` (a slow post-checkout hook), so its task lock stays and the orphaned git leaves a
  branch; the next runner takes the dead holder's lock, skips the leftover id and finishes both items.
- `a_worker_that_reports_verified_and_exits_is_done_and_its_dependent_runs`: the `quick` fake is done, not lost, and
  each worker's `HAETTY_ORCH_ITEM` is its item.
- `a_dead_slot_holder_is_reclaimed_by_the_next_slot_run_while_no_runner_runs`.
- `a_damaged_line_in_the_middle_of_the_journal_refuses_every_write_and_says_why`: `orch add` is refused with the
  note, `orch list` shows what it read and the note on standard error, and the journal is not changed.

The environment of the daemon and of every command drops `CLAUDECODE`, `CLAUDE_CODE_*`, `CLAUDE_*SESSION*`,
`HAETTY_SESSION_ID`, `HAETTY_COORDINATOR`, `HAETTY_PROXIED`, `HAETTY_PROXY_DIR`, `HAETTY_CLAUDE_SETTINGS`,
`HAETTY_IDE_PORT`, `HAETTY_ORCH_ITEM` and `SSH_*`, sets HOME, ZDOTDIR, SHELL, the XDG folders, `CLAUDE_CONFIG_DIR`,
`HAETTY_CONFIG_DIR` and git's global config to the run's own, and puts the run's `bin` (the fake `claude`) first on
`PATH`. Only the LLM's add, edit and approve set `CLAUDECODE=1`, on purpose.

Unix only (`#![cfg(unix)]`: the fake is a `sh` script). Its PW line is in `docs/HANDOFF.md` (waiting item 57): the
same scenarios on Windows with a `haetty_testkit::fake::named` claude.exe, and the runner lock's pid as `orch status`
shows it.

### `crates/haetty-gui/tests/orchestrator.rs`

The orchestrator's safety boundary (DESIGN.md §8.4), end to end: a real daemon, the real `haetty hook` reporter, a fake `claude` that records every byte it reads, and `haetty_cc::orch::send`, the only way the orchestrator writes to a worker. Checked on the bytes that reach the program. Linux uses python3 in a raw terminal (not `stty raw; cat`: uutils coreutils 0.8.0 `cat`, Ubuntu 26.04, forwards the first read from a raw terminal and then nothing more); Windows (T5) uses a copy of powershell.exe named claude.exe reading keys with `[Console]::ReadKey` through the pseudo console.

Sequence checked: nothing reported yet is held; a hook run (SessionStart) is held; a running turn is held; a permission question is held and the daemon refuses program input even with a stale caller view, while the person's own key still reaches the program; after the answer and the turn's report, one paste and one Enter; the next turn is held again. The orchestrator source (`haetty-cc/src/orch.rs`) cannot send as the person.

### `crates/haetty-gui/tests/permission.rs`

The permission question reaches the daemon before Claude Code can show its dialog (DESIGN.md §3.13): PermissionRequest is a synchronous hook, so Claude Code waits for `haetty hook PermissionRequest` to exit, and the hook exits only after the daemon has handled the report. The real binary runs the hooks in Claude Code's order with fake JSON and the daemon's state is read right after each hook ends. Fake Claude Code: a sh script on Unix, a copy of powershell.exe named claude.exe on Windows (`haetty_testkit::fake`).

- Order for a Bash call needing permission: PreToolUse (all tools, asynchronous), PermissionRequest (synchronous), dialog. A late asynchronous PreToolUse does not clear the question. A person's key clears the mark at once; a tool's end does not end the turn, the turn's end does. Edit tool: synchronous PreToolUse with its file copy.
- K1 follow-up (P1b, approved scope): a Stop or StopFailure that started after the question opens the input hold without a person's input; a mouse button press (not motion, release or wheel) clears the mark; a program's click is not the person's; a right press answers another dialog. `taken` says whether the daemon took a message (`Denied` while input is held, K1).
- Stage R2 (STAGES "R, T and D"): a remote tab's window speaks to the remote daemon through `haetty bridge`; the remote daemon holds the input and the `Origin` travels in the protocol.
- Stage PH, H1: a shell tab with the integration gets the proxy folder first on `PATH` and the session's settings file; a Claude Code started there reports like a Claude Code tab's, and its SessionEnd makes the tab a shell tab again; a second claude is a Claude Code again. Windows proxy folder: `claude.exe` and `haetty.exe` there are `haetty-headless.exe` (stand-in: a hard link of the debug console `haetty.exe`).
- Stage PH, H2: `GetClaude` (the agent table) and `GetSessionLog` (derived event-log lines); an observe-only client gets them only for an observable session.
- Stage PI, I2: while the docked sidebar has the keyboard (Ctrl+Shift+E) the window sends the tab nothing; the sidebar's read-only queries leave the question's mark and the input hold as they were.
- Stage PD: while a permission question shows an edit block the window reads the patch (`GetPatches`) to redraw it; that opens no hold.
- Stage G5: `Query::GetGit { op: Status }` joins the queries that a bridged window and a bridged observer send while a question waits; like the others it leaves the question unanswered (`Attention::Ask` stays).

### `crates/haetty-gui/tests/procs.rs`

Linux only. The processes of a session (stage TM, design/16 §16.5) against a real daemon: the tree and the marker find a child that left the tree; Observe gets only observable sessions and no command line; `EndProcess` is the person's alone, checked again by the daemon, SIGTERM first and SIGKILL on a second request.

### `crates/haetty-gui/tests/program_hook.rs`

`haetty program-hook` as a process, with the config file in a test folder (`HAETTY_CONFIG_DIR`), an isolated home and, where needed, a real daemon.

- It prints `{}\n` for `agy` (`program-hook agy`, `hook --agy`) and nothing for `codex` or unknown programs, exiting 0 in every case: no session id, an unknown session, no or one argument, an unknown program (`gemini`, `claude`), a payload that is not JSON or empty, an event that is not a word, `programs` off and absent, a Claude Code child marker (`CLAUDECODE`, `CLAUDE_CODE_ENTRYPOINT`), and with no daemon.
- With `programs = on` a report of `agy` reaches the session list as its mark (and one with an empty event, the name read from the JSON); `gemini`, `opencode` and a call with no tab change nothing; with `programs = off` the daemon is told nothing.
- `haetty program-hook --help` prints its usage.

### `crates/haetty-gui/tests/proxy.rs`

The `claude` proxy (stage PH, H1): haetty started under the name `claude` from the proxy folder runs the real claude with the same arguments plus the session's `--settings`, only when a person runs a conversation in a terminal. A fake real claude records its pid, the recursion marker, its `PATH` and arguments, one per line, and exits with 7. Terminal: `script`'s on Unix, a ConPTY session on Windows, where the proxy is the test's `haetty.exe` under the name `claude.exe` (a daemon's proxy folder holds `haetty-headless.exe`, which runs the same `haetty_cc::proxy::main`).

- Not injected: non-interactive, a subcommand, not a terminal, integration off, inside a proxied claude. The run has no session id, so the proxy reports to no daemon.
- Unix: the merged settings file has mode 0600 and the real claude replaces the proxy (`exec`: same pid, so signals and exit code are its own). Windows has neither a mode nor `exec`: the real claude is the proxy's child; arguments and exit code are checked.
- The proxy never finds itself: a `PATH` with only the proxy folder has no claude.
- Windows: the resume arguments the proxy reports come from Report only and reach the Claude Code state; on Unix `tests/daemon.rs` of haetty-daemon checks that with a daemon inside the test process.

### `crates/haetty-gui/tests/remote_git.rs`

`GetGit` over the wire (stage G5), in the shape of `remote_queries.rs`: two daemons with their own state, config and repository, one reached directly and one through `haetty bridge`. The window's `gitremote` is not reachable from an integration test, so this checks the wire.
- `each_daemon_answers_git_only_for_its_own_listed_repository_over_the_bridge`: each side lists only its own repository, answers its status, log and tree, and refuses the other side's folder, a folder that is no repository and a `..` folder, naming none.
- `a_viewer_through_the_bridge_is_refused_every_git_question_and_the_repository_is_untouched`: an `Observe` link through `--observe` gets `needs the control role` for every op; no `FETCH_HEAD`.
- `a_window_of_the_previous_protocol_is_answered_with_the_version_line_and_no_git_question_is_read`: a `Hello` of `VERSION - 1` is refused with the version line.

### `crates/haetty-gui/tests/remote_queries.rs`

What a remote tab's sidebar asks (stage R3, design/14 §14.6) is answered by the remote's daemon and not this machine's (stage PW5, item 15): two `haetty daemon` processes, each with its own state, Claude Code folder and repository (different task records, MCP servers, lessons, git changes), the remote one reached through `haetty bridge` on its pipes, as `ssh HOST haetty bridge` would (no ssh; the test sshd's route is `bridge.rs`'s). Each sidebar query and the diff overlay is asked of both and each side answers its own.

### `crates/haetty-gui/tests/sessions.rs`

Windows: `haetty sessions --json` over made-up transcripts in a `.claude` folder in the run directory (the PW3 merge's `daf2d50`, never run on Windows).

- A transcript that names no folder is listed in the project of its transcript folder's newest conversation (drive path, Hangul folder, UNC path); alone in its folder it keeps the folder's name.
- Which `.claude` is read when `HOME` (Git Bash sets it, and Claude Code's shell on Windows is Git Bash) and `USERPROFILE` differ: `haetty sessions`, `haetty tokens` and the daemon's Connections and conversation list all take `CLAUDE_CONFIG_DIR`, else `USERPROFILE`'s (the documented `~` of Claude Code on Windows), and `HOME`'s only without a `USERPROFILE`.
- Which one Claude Code itself uses when the two differ is not known from a run here.

### `crates/haetty-gui/tests/shell.rs`

Shell integration (DESIGN.md §13.8, stage PI): a zsh or bash shell tab keeps the `claude` proxy folder first on `PATH` after the person's own startup files, which zsh and bash read once each in their own order. A real `haetty daemon` runs real shells in isolated homes whose startup files log their names; a fake `claude` and `haetty` sit in `~/.local/bin`, which the startup files put first. A missing zsh or bash fails the test. The zsh test is Unix only (a daemon makes no zsh startup folder on Windows); on Windows the bash test runs Git for Windows' bash in a daemon from `common::proxy_layout`, and the fake `claude` is a `haetty_testkit::fake::named` program.

- zsh cases: plain `.zshrc`; integration off (same files, same order); a shell command with arguments is left alone; the person's own `ZDOTDIR`; a `.zshenv` that sets `ZDOTDIR`; no `.zshenv`; a `.zshenv` that writes the whole `PATH`; framework hooks (add-zsh-hook, a hook that moves itself last at every prompt, as powerlevel10k's instant prompt does) leave the proxy first.
- Known limit: a `.zshrc` that empties `precmd_functions` removes the hook too (the sidebar then names the claude that runs without the integration).
- `proxy`: beside the daemon's socket, on Windows in `run` of its state folder (a pipe has no folder). `posix`: Git Bash's form on Windows, `/c/a/b` for `C:\a\b`.

### `crates/haetty-gui/tests/tailnet.rs`

Linux and Windows. Stage TS: the daemon on the tailnet (design/14 §14.14.7). A real `haetty daemon` (dev instance in a test run folder, settings in a config file there) listens on 127.0.0.2; a fake LocalAPI (a Unix socket, on Windows a named pipe of the test's own, answering `status` and `whois` from fixtures chosen by the peer's address) stands for tailscaled; each client binds a source address of its own (127.0.0.3 and on), so one address is one kind of peer. Never a real tailscaled. The module `sock` binds a client's source address, resets a connection and shrinks a receive buffer (libc, WinSock); `run` gives a session's program as a `sh` script and as the same Windows PowerShell script.

Measurement, ignored in a normal run: `input_latency_local_socket_tailnet_and_bridge` starts three Control clients on the
rig's daemon (the local socket, a TCP connection from `127.0.0.3` with `TCP_NODELAY` as `tsway` sets it, an in-process
`haetty_proto::bridge::serve` over pipes), each with its own `cat` session of 120x36. It sends one key to each path in turn,
timing from the send to the first wake-up whose snapshot has a moved cursor, 50 warm-up keys and then
`HAETTY_TEST_LATENCY_SAMPLES` (default 200) samples, and prints p50, p95, p99 and max per path. No threshold; run it as
`cargo test -p haetty-gui --test tailnet input_latency -- --ignored --nocapture`.

### `crates/haetty-gui/tests/tailnet_setup.rs`

Unix only. `haetty remote tailnet-setup` (stage TS, decision 33d): shows the unit and the commands and runs them only on a bare Enter; `loginctl` is never run. A fake `systemctl` and `loginctl` first on `PATH` record what was asked; the home is the test's own.

### `crates/haetty-gui/tests/tailnet_setup_windows.rs`

Windows only. The twin of `tailnet_setup.rs`: a fake `schtasks.exe` (`haetty_testkit::fake::named`, named by `HAETTY_TEST_SCHTASKS`) logs its arguments and copies the imported file; nothing is written or run without a bare Enter; Enter gives `/Query`, `/Create` with a UTF-16 file for this user's SID without elevation, `/Run`, the file removed and an old definition kept; a failing `/Create` is reported and nothing is run; `--uninstall` asks first and runs only `/Delete`.

### `crates/haetty-gui/tests/transfer.rs`

`haetty transfer` (stage DV2, design/30 §30.8) against an isolated sshd of the run folder (127.0.0.1, a free port, host and user keys in the run folder, `Subsystem sftp internal-sftp`, `StrictModes no`, `UsePAM no`; the client config through `HAETTY_SSH_CONFIG`, an isolated `HOME`, `HAETTY_INSTANCE=dev`). Remote paths are absolute paths in the run folder (scp's `~` would be the account's real home).

- With rsync and with scp alone (a PATH of the run folder with only `ssh` and `scp`): a file and a folder sent and got, the refusal of an existing name (exit 3), `--keep`, `--replace`, a missing folder refused and made with `--create`, a missing source of a get.
- A refused login (`User` that does not exist): exit 1 with "the login was refused" at once.
- Cancel: a 200 MB sparse file whose rsync waits in an `ssh` wrapper (it records its own and rsync's PID); SIGTERM to the CLI ends it with 143 within 10 s and neither process is left.
- A remote folder with a space, sent to and got from (the tools of this machine pass it as it is).
- `--ask` with the answers on standard input: Enter stops (exit 3, nothing copied), `n` keeps and copies the rest, `y` replaces, `y` creates a missing folder; a folder sent again with one file changed and one new: rsync's question says `(y replaces 1 file)`, scp's names no count (stage DV3).
- SIGTERM while the check's ssh waits (an `ssh` wrapper that sleeps for the check): exit 143 within 5 s and that ssh ended.
- Windows runs the tests of scp alone and of the refused login, against the `sshd.exe` of an installed Git for Windows (a process of the user, started with a cleared environment; the server's paths are `/c/...`, this side's `C:\...`) and with the client of `System32\OpenSSH` alone on the PATH. The two private keys get an ACL of this user only, since that ssh refuses others; `ssh -G` must name only key and host files of the run folder, or the test stops. Three tests are Windows' own: an `rsync.exe` on the PATH is not used (`--tool auto` and `rsync` both take scp); a 600 MB folder's percentage, bytes and speed move through ConPTY and end in `sent 600 MB`; killing `haetty transfer` ends scp and its ssh.
- Without an sshd (`/usr/sbin/sshd`, on Windows Git's) every test prints a SKIP line.

### `crates/haetty-gui/tests/threads.rs`

Sessions leave no threads behind (stage S4 added a PTY writer thread per session): 60 sessions opened and closed in a real `haetty daemon` (a third whose program floods terminal queries and never reads its input, so the writer may sit in a blocked `write`; a third still printing; a third already ended), and the daemon's thread count returns to where it was. One session is opened and closed first so lazily started threads count in the baseline. Linux and Windows (T5): on Windows up to 3 more threads are allowed (the system's pool threads; a leak would be 20 or more).

### `crates/haetty-gui/tests/update_paths.rs`

Stage PU (U4): an update is downloaded, applied, restarted into or rolled back only by the person's keys and clicks in the settings panel. The test reads the source: the update actions run only from `update_effect` (the rollback by hand through `back_by_hand` in `updater.rs`), which only `settings_effect` calls, which only the panel's key, text and click handlers (`settings_key`, `settings_click`, `settings_text`) call; those are reached only from winit's keyboard, IME and mouse events (`Origin::Human`); `restart_req` is set only by `update_effect`; the daemon protocol (`haetty-proto/src/wire.rs`) has no update message; the command line only checks. For the rollback the `src/` of every crate is read, each without its test modules (only the modules: product code after one is read), and every mention counts, not only a call: `back_by_hand` only in `update_effect`, `rollback_single` only in `roll_back`, and `layout::activate`, which moves a version folder's link, only there, in the install (`haetty-update/flow.rs`) and in the command `install-layout activate`. Apart from the person's, a rollback has two ways, both after a version that did not stay up: `back_after_a_failed_start` from `restart_after_close`, and `back_at_the_start` from `start_guard`.

### `crates/haetty-gui/tests/wait.rs`

`haetty wait` against a real daemon (stage G3).

- A session the person allowed to observe ends a screen wait when the text is on it (exit 0).
- A session nobody allowed exits 3 at once, not after the timeout.
- A wait that never sees its condition exits 124.
- A session without Claude Code's integration has no turn events: exit 1 at once.
- Event waits (turn end, permission ask) use the hooks of a session with Claude Code's integration (a fake `claude` program, Unix only), sent by a `Report` client as `haetty hook` does. Each hook has a later time than the one before so a Stop after an Ask is not taken as older. A wait sees only events from its start, so hooks go on until it has seen one; an Ask already present when the wait starts counts at once.

### `crates/haetty-gui/tests/worker.rs`

Windows: the worker `worker-command` names, started by `haetty task new` and `haetty handoff` on a real daemon (the PW3 merge's `16dee2f`, never run on Windows): a quoted program path with a space and Hangul, then arguments, one with a space. The worker is npm's form (`claude.cmd`, a batch file handing `%*` to the program beside it) and the native form (`claude.exe`); the program records the arguments and the folder it got. A batch file's line cannot hold a line break, so through `claude.cmd` the prompt arrives with a space for each run of them, whole; `claude.exe` gets it as written.

- `given`: the session's arguments as `through` hands them on, then the settings file the daemon adds for a program named claude.
- Network path (`\\server\share\folder`) as a session's folder and a task's repository, using this PC's own share of the drive (`\\localhost\C$\a\b`) when reachable without a question (else the test says so and checks nothing). `cmd.exe` takes no network path as its folder, so the program behind a batch file starts in Windows' own folder unless the person turned that check off. Through the administrative share a folder made by a non-administrator is owned by the Administrators group, which git refuses; the test sets `safe.directory` for this test's programs only.

### `crates/haetty-gui/Cargo.toml`

- The X11 and Wayland client libraries are loaded at run time (dlopen), so the binary links no windowing library.
  Wayland window decorations: `docs/HANDOFF.md` (size trade-off).
- `fontdb`: font discovery without fontconfig; the font files are memory-mapped by haetty.
- Clipboard (`copypasta`): Win32; X11 via `x11rb` (pure Rust); Wayland via `smithay-clipboard` (shares
  `smithay-client-toolkit` with `winit`), `libwayland-client` dlopen'ed.
- `smithay-clipboard` is not used directly. It pins `copypasta`'s Wayland clipboard to the release that shares
  `smithay-client-toolkit` 0.19 with `winit` 0.30; 0.7.3 pulls in 0.20, a second copy of sctk and calloop (+89 KB
  stripped).
- `windows-sys`: the process handle of `haetty wait pid`; already in the tree through `haetty-pty`, the same version.
- `haetty-pty` (the workspace's own crate, already in the tree through `haetty-core`): the pseudo-terminal a transfer's scp or rsync runs under (stage DV2, `transferrun.rs`); no new third-party crate.
- Feature `ghostty` (default) forwards to the engine features of `haetty-core`, `haetty-proto`, `haetty-daemon` and
  `haetty-cc`.
- Feature `update-test`: test builds only (`scripts/e2e/update.sh`). It trusts the test key and test CA, and checks under
  `HAETTY_TEST_TMP` when `HAETTY_UPDATE_TEST=1`. Never in a release: `tools/release.sh` builds without it and
  `crates/haetty-update/tests/update.rs` checks the binary.

### `crates/haetty-gui/src/outer_layout.rs`

The outer layout in cells (design 25: a git strip on the left, the terminal panes, the sidebar on the right with the
free panel, "sidebar 2", at its bottom). Pure: no window, no I/O; the same input always gives the same output. Since
stage LY1 the module is a plain `mod` in `main.rs` and holds two parts. The part the window uses (compiled in the
binary, nothing in it unused; `pane_need` and `strip_need` are compiled for the tests only): `StripWidths` and `StripIn`, the clamps, `pane_need`, `strip_need`, `StripArgs` and
`strip_place`. `Win::strip_cols` (`app_strip.rs`) builds a `StripArgs` from the window (`cols`, the docked sidebar's
columns `side`, `by_width` = `sidebar_narrow()`, the docked diff's `dock_cols`, `dock_holds` = the diff is open to be
docked with one pane, the strip's `StripIn` from the person's state, `need` = `app_strip::strip_need(panes, pane-min-cols)`)
and takes the width from `strip_place(&args)`: `Ok((width, narrowed))` or `Err(StripHidden)`. Since stage LY2 it also holds `panel_rows(sidebar_rows, asked, folded)`
and `PANEL_MIN_ROWS`, `PANEL_MAX_ROWS` and `SIDE_TOP_MIN_ROWS` (the sidebar's panel height from the window's rows and the
person's state only, never from content: 0 up to 8 rows, else the title row alone when folded or when fewer than 5 rows
are left after the top's 8, else the asked rows capped by what is left; `Win::panel_split` uses it, the model's `plan`
too). The rest of the whole-window model
(`Rect`, `Input`, `Regions`, `plan`, the sidebar, panel, dock and pane placement, `need_cols`) is
`#[cfg(test)] mod model`, re-exported by `pub use`: the layout scenes (`layoutlook.rs`) and the unit tests use it, the
binary does not, and `plan` calls `strip_place`, so its tests check the code the window runs. The window applies the
strip as an x offset: `Frame.strip` moves `geo_with`'s area right and narrows it (`app_panes.rs`).

- (test model) `Input` holds only what the window size, the settings and the person decide: window `cols`/`rows`, `tabs` and
  `titlebar` (the tab bar row), `claude_tab` (the active tab is a Claude Code tab, for the status row), the sidebar
  (`auto`, `min_cols`, `width`, `shown` by Ctrl+Shift+S, `overlay` opened over a narrow window), the strip
  (`enabled`; `width`, the width the person selected, narrow or wide; `narrow`, the person's narrow width, the fallback
  of a wide width), the panel (`enabled`, `folded`, the person's `rows`), the panes (`two`, `split` = `Split::Cols`
  side by side or `Split::Rows` stacked, used only with `two`; `focus`; `min_cols` = `pane-min-cols`, clamped to its
  setting's range 40..400 by `PanesIn::min_cols()`) and `diff_dock` (`diff-split-cols` while the person has the diff
  open, clamped to 40..400). No agent, workflow or hook data is an input. Whether a view has nothing to show is judged
  outside, at a tab's first frame or by the person, and arrives as `panel.folded`. `Input::window` gives the defaults
  (strip and panel off).
- `StripWidths` is the person's strip state: `narrow` (8..19, default 12), `wide` (20..60, default 40) and `wide_on`.
  `select_narrow` / `select_wide` are Ctrl+Shift+[ and ]; `drag_to(w)` is a drag of the strip's line that ends at `w`:
  under 20 it sets the narrow width and selects narrow, else the wide width and selects wide, so neither drag loses
  the other width. `input(enabled)` gives the `StripIn`. `strip_width` (8..60), `strip_narrow_width` and
  `strip_wide_width` are the clamps.
- `Regions`: `tab_bar`, `strip` (`Shown`: `graph` and its 1-column `line`, `width` with the line, `subjects` from
  `STRIP_SUBJECTS_FROM` (20) columns, `narrowed` when the selected wide width did not fit and the person's narrow width
  was used; `Hidden` with the reason: `Off`, `SidebarUndocked`, `Dock`, `Narrow`), `terminal` (the area for the panes),
  `panes` (pane index and rect), `pane_sep` (a 1-column separator for `Cols`, a 1-row separator for `Rows`),
  `panes_folded`, `sides_follow` (the pane the strip and the sidebar describe: the focused one), `dock` (`Closed`,
  `Docked`, `Overlay`), `status`, `sidebar` (`Docked` with its `line`, `top` for Lead/Agents/Files/Workers/Log and
  `panel`; `Over` the overlay rect, never 0 columns: a window of 10 columns or fewer gives `Narrow` or `Off` instead;
  `Narrow` for the dim mark; `Off`). Columns left to right: strip, terminal, dock, sidebar. The regions (tab bar,
  strip graph and line, terminal, docked dock, status row, sidebar line, top, panel title and body) tile the window
  exactly, and the panes and their separator tile the terminal; `Over` lies on top of the terminal.
- `Panel`: `title` row and `body`, the grid a program view's small terminal gets; `folded` is one title row and the
  top part gets the rest; `squeezed` when a short window gave it less than asked. `panel_rows(sidebar_rows, asked,
  folded)` gives the panel's rows with its title row, the same numbers as `panelview::Panel::placed_rows` (a test
  compares them): 0 when the sidebar has no more than `SIDE_TOP_MIN_ROWS` rows (no panel at all); 1, the title row,
  when folded or when the room left after the top is under `PANEL_MIN_ROWS`; else the person's height clamped to
  `PANEL_MIN_ROWS`..`PANEL_MAX_ROWS` and to the room. The sizes are `panelview`'s constants (`PANEL_ROWS` =
  `DEFAULT_ROWS`, `PANEL_MIN_ROWS` = `MIN_ROWS`, `PANEL_MAX_ROWS` = `MAX_ROWS`, `SIDE_TOP_MIN_ROWS` = `TOP_MIN_ROWS`),
  so the two modules cannot differ. The person's saved height is never changed by `plan`, so a taller window gives it
  back. The panel exists only in a docked sidebar.
- `pane_need(split, pane_min)` is MV1's `need_cols`: 0 for one pane, `pane_min` for rows, `2 × pane_min + 1` for
  columns. The sidebar docks as `sidebar::docked_cols` says (from 121 columns, 42 wide, 79 terminal columns at 121);
  with two panes it also needs `pane_need` beside it (MV1's `sidebar_docks`), else it undocks; only `Cols` fold to the
  focused pane, below `pane_need`. The status row exists only for a Claude Code tab without the docked sidebar, from
  the strip's right to the window's edge; with two panes `status` is `None` and each pane's row is MV1's.
- `app_strip::strip_need(panes, pane_min)` is `Panes::need_cols` with at least 80 columns for each column of panes, so a layout of three or four columns needs three or four times 80 (the coordinator's provisional choice, reported to the person); `pane_need` and `strip_need(split, pane_min)` (`Split` is `panes::Split`) are the test model's rule for one and two panes, and a test holds the two together: the strip shows only while every pane keeps at least 80 columns (`CHAT_MIN_COLS`, the
  diff dock's `DOCK_MIN_PROGRAM`) and `pane-min-cols`: 80 for one pane, `max(80, pane_min)` for rows,
  `2 × max(80, pane_min) + 1` for columns (161 with the default). `need_cols(columns, pane_min)` is the same for one
  pane or two columns. The strip shows only while the sidebar is docked or hidden by the person or the setting, never
  while the window's width undocked it: the selected width, else (for a wide width) the person's narrow width, else
  hidden; a narrow width that does not fit hides the strip. The diff dock ranks above the strip (`app::dock_width`,
  the strip not counted): with one pane and the diff open, the strip is computed from what the docked dock leaves, and
  while the diff is open but falls back to the overlay (the window is below the dock's threshold) the strip stays
  hidden (`Dock`), so a narrower window never shows it again; it comes back when the person closes the diff. In split
  view a diff docked in the focused pane ranks above the strip too (`strip_beside_dock`: the width, else the narrow
  width, else no strip, so that the dock still fits; `strip_cols` must not ask `dock_cols` there, which asks it back);
  a diff that is the overlay does not affect the strip. Hide order as the window narrows: strip
  subjects, strip, diff dock to overlay, sidebar, panes fold to the focused one (design/20 §20.4.9). The strip's width
  never shrinks when the window gets wider.
- Tests: wide window; 121 and 120 columns; narrow window and the overlay in windows of 1 to 11 columns; the strip
  widened until the terminal would drop under 80; the person's narrow width (16 shows at 138 and hides at 137, also as
  the wide width's fallback); the strip width clamps and selections; the panel folded, resized, clamped and in short
  sidebars, and compared with `panelview::Panel::placed_rows` for every sidebar height; two panes as columns with each
  focus, two rows with the strip and the sidebar; both sides of every edge of the §25.3 table (one pane, two columns,
  sidebar hidden) and of the dock's threshold; `pane-min-cols` clamped and 80 columns per pane in split view; the tab
  bar with one and two tabs; and a seeded sweep over 0..340 and up to 65535 columns, 0 to 65535 rows and random
  sidebar, strip, panel, pane, tab and dock inputs: same output twice, the regions tile the window and the panes tile
  the terminal, the strip never beside an undocked sidebar or a dock overlay and never with a pane under 80, a panel
  never under its minimums, a wider window never gives a narrower strip.

### `crates/haetty-gui/src/panelview.rs`

The free panel ("sidebar 2", design 25 draft) without a screen or a process: its views from the settings, its
state, its redraw gate and what happens to a program view's program. No PTY; its only I/O is `UserFile::read`
(one read of the config file). Since stage LY2 a plain `mod` in `main.rs`, used by `app_panel.rs`, `paneldraw.rs`, `config.rs` and `outer_layout.rs`. What the
window does not use (`Registry::views`, `Panel::standing`, `Panel::placed_rows`, `Panel::program`, `UserFile::of`,
`Visibility::shown`, `Gate::interval`) is an `impl` inside the test module. Stage LY5 (the program view) took the redraw
`Gate`, `Visibility`, the lifecycle `Situation` / `program_step` / `EndStep` / `END_STEPS`, `Confirmed` and
`ProgramCommand::words` back out of the tests, each with its caller in `panelprog.rs` and `app_panel.rs`.

- Settings (all file only, like `profile.NAME.*`; NAME has letters, digits, `.`, `_`, `-` and is lowercased):
  `panel-view.NAME.kind = workflow | todo | diagram | program`, `panel-view.NAME.command` (program only, the word
  rules of `profile.NAME.command`), `panel-view.NAME.file` (todo and diagram: an absolute path or one starting with
  `~/`, never relative to a folder; a written diagram view needs one), `panel-view.NAME.fps` (program only, 1..30,
  default 10), `panel-view.NAME.title`, `panel-view.NAME.hidden`, and `panel-view-order = a, b, c` (named views
  first, then the others in their usual order). There is no config key for the default view: it is `workflow`
  (`RECOMMENDED_DEFAULT`), else the first shown view, else the first view (with every view hidden the panel still
  shows one; `Registry::default_view` always names an existing view). The person's choice after that is the ui state
  below.
- Built-in views without any line: `workflow` (Workflow), `todo` (To-do: Claude Code's task list of the focused
  tab, or the person's file when `panel-view.todo.file` is set) and `diagram` (Diagram: the file of
  `panel-view.diagram.file`; without one the view is empty and shows one dim line, `no file: set
  panel-view.diagram.file`). A line for a built-in name may retitle, hide, move or give it a file; its kind stays: a
  different written `kind` gives `BuiltInKind` and the built-in keeps its own form (the same kind written again is
  accepted). Order: the built-ins, then written views in file order, then `panel-view-order` moves the named ones
  first. A hidden view is skipped by Next/Prev (`Registry::shown_views`); `Select(name)` still opens it.
- Reading: `UserFile::read(path)` reads the file only when `path` is exactly `config::file_path()` (else
  `ReadProblem::NotTheUserFile`, no read; a failed read is `ReadProblem::Io(kind)`). The token holds the text it
  read, and `parse(&UserFile)` is the only way to build a `Registry` with written views: no text from another origin
  (a repository file, Claude's output, a flag, the settings panel) can reach it, and `ProgramCommand` has no public
  constructor. `parse` walks the text with `haetty_core::theme::lines`, skips comments, lines without `=` and keys
  that are not panel keys (`config.rs` reports those), and reads every `panel-view.NAME.command` value from the line
  as written (the same rule as `config.rs`'s `words_as_written`), because `lines` strips a value's outer quotes and
  `"/a b/x" "--c d"` would lose its word boundaries. It returns the `Registry` and the typed `PanelViewError`s (a bad
  line is skipped; a view-level error drops that view: a program view without a command, a written diagram without a
  file, a view without a kind, a field that does not fit the kind). Every error has a one-line `Display`; nothing
  panics. `Registry::default()` is the built-ins alone.
- Other sources: `not_from_file(key)` gives `NotFromUser` for every panel key (`panel-view.*`, `panel-view-order`),
  for `config.rs` to answer a flag, an IPC or settings-panel set; `is_panel_key` lets `apply_file` hand those lines
  to this module instead of its own table.
- Limits of the file-only rule, stated: the token proves the text came from the file at the config path, not who
  wrote it. Claude Code runs as the same user and can edit that file, and `HAETTY_CONFIG_DIR` moves the path. The
  backstop is the person's Enter on the `run: CMD · Enter` line (`Confirmed`, below): no command runs before it.
- A command whose program is Claude Code (`haetty_cc::settings::is_claude`) is refused (`ClaudeCommand`), also
  behind leading `env` (its `-u NAME` / `-C DIR` arguments and other options skipped) and `VAR=value` words. Not
  caught, and no test can close it: a shell or launcher that starts Claude Code itself (`sh -c claude`,
  `npx @anthropic-ai/claude-code`, a script); the Enter confirmation covers those. `ProgramCommand::shown()` is the
  text the `run: CMD · Enter` line shows; it is never logged.
- `Panel` (window-level: `view`, `rows`, `standing`) and `TabFold` (per tab: only the `auto` rule's first-frame
  answer, unknown before the tab's first frame). `Standing` is the person's fold choice for the window: `Folded`
  (their Fold: folded in every tab), `Open` (their Unfold: open in every tab, also with nothing to show), `Auto` (the
  default, and their "fold when empty": each tab's first-frame answer). Only `Panel::act(&TabFold, &Registry,
  PersonAction)` changes the panel; it never changes a `TabFold`. Actions: `NextView`, `PrevView`, `Select(name)`,
  `Fold`, `Unfold`, `FoldWhenEmpty`, `Resize(n)` (clamped to `MIN_ROWS`..`MAX_ROWS`, 5..60, default 14). It returns
  the `Change`: `View`, `Folded` / `Unfolded` (the fold in the given tab changed), `Standing(s)` (only the standing
  changed; other tabs may change), `Rows(n)`, `Nothing`; or `Refused` (`UnknownView`, `NoView`).
- `Panel::folded(&TabFold, &Registry)`: `Folded` → folded, `Open` → open, `Auto` → open for a program view (it never
  folds for being empty), else the tab's first-frame answer (`None` before it). A program view's fold is therefore
  the same in every tab under every standing, so a tab switch never folds or unfolds it and never starts or stops
  its program (the test `the_persons_fold_holds_in_every_tab_and_a_tab_switch_never_starts_or_stops_a_program` walks
  the standings with a test-only `Panel::program(&TabFold, &Registry)`, the command that should be running, equal for
  every tab).
- Fold rule: `TabFold::first_frame(&Panel, &Registry, empty)` records once per tab whether the current built-in view
  had nothing to show then, and returns the panel's fold in that tab. Later calls return the same answer whatever the
  content. The person's action beats the first-frame rule (any standing other than `Auto` ignores it), and the rule
  beats events. A later view switch (the person's act) keeps the tab's recorded answer.
- `Panel::placed_rows(&TabFold, &Registry, sidebar_rows)`: the panel's rows with its title row; 1 when folded (or
  before the first frame under `Auto`) or when the sidebar cannot give it `MIN_ROWS` and keep `TOP_MIN_ROWS` (8,
  design/25 §25.1.2) for the top; 0 when even the top does not fit. The person's height is never changed by it.
- Saved state for the `ui` file: `Panel::saved()` gives `sidebar-panel-view`, `sidebar-panel-rows`,
  `sidebar-panel-fold` (`auto` | `open` | `folded`); `Panel::from_saved(&Registry, pairs)` reads them and ignores
  unknown keys and values; a saved view not in the registry falls back to the default. The `sidebar-panel-*` names
  keep them apart from the config's `panel-view.*` family.
- Redraw gate: `Gate::new(fps)` (clamped 1..`MAX_FPS`, 30; the interval is 1 s / fps rounded up to the nanosecond, so
  no second, sliding or not, holds more than fps draws). `ask(now, Visibility)` (records the draw; a record never moves
  the last draw back) answers `Now`, `At(instant)` (the forwarding thread waits until then; no polling) or `Stopped`
  whenever `Visibility::hidden()`: not placed by the last compose, folded, covered by an overlay, sidebar hidden or
  undocked, window minimised or occluded. Shown again, it draws at once if its interval passed. `Visibility::bits` /
  `from_bits` pack the six flags into the byte the window shares with the forwarding thread. Built-in views have no
  gate in this stage (they redraw on their own events only).
- Lifecycle: `program_step(Situation, running, confirmed)` → `ProgramStep`, every situation about the current view's
  program. Not running: `Shown` (the person chose the view, unfolded it or showed the sidebar) gives `Start` only
  when `confirmed`, else `AskFirst`; `CommandChanged` gives `AskFirst` (never a start by a reload); everything else
  `Nothing`. Running: `Shown` and `Resumed` (overlay closed, window restored, sidebar docked again, panel no longer
  squeezed) give `ResumeDrawing`, never a second copy; `ViewSwitchedAway`, `Folded`, `SidebarHiddenByPerson`,
  `PanelOff` (`sidebar-panel` turned off), `ViewRemoved` (a reload removed or hid it), `KindChanged`, `WindowClosed`
  and `Quit` give `End` (`END_STEPS`: hangup, 2 s, terminate, 2 s, kill; by PID and start time);
  `SidebarUndockedByWidth`, `Squeezed` (a short window cut it to its title row), `Covered`, `Minimised` and
  `Occluded` give `StopDrawing`; a tab or pane closing is no situation (the program belongs to the window; no
  step exists for it); `ProgramExited` gives `ShowExited` (never restarted by itself); `CommandChanged` gives `HoldNewCommand` (the old one
  keeps running until the person's Enter). Not situations here: a GUI crash (the OS ends the program when the PTY
  master closes, or the job object on Windows) and a daemon restart (the program is not the daemon's); a tab switch
  (no step, above).
- `Confirmed`: the person's Enter on the `run: CMD` line (`person_confirmed`), kept as a sha256 of the command's
  words (length-framed, so `"a b"` and `a b` differ), at most `MAX_CONFIRMED` (16, the oldest dropped). `saved()`
  gives `sidebar-panel-confirmed = HASH,HASH` for the ui state file (no command text); `from_saved` reads it back and
  drops anything that is not a lowercase 64-digit hash. A changed command has another hash, so after a restart it
  asks again.
- Tests: built-ins (three) and default, the built-in diagram with a file, file order and fields, quotes kept as
  written in a command and skipped lines, a line before its kind line, every error kind, built-in overrides with
  order and a refused kind change, the fallback default down to every view hidden, refused sources, `UserFile::read`
  refusing other paths without reading, Claude Code refused also behind `env` and assignments, file paths, every
  person action, a fold or unfold holding in every tab and a tab switch giving the same program, an unfold staying
  open in new empty tabs, the first-frame rule, saved state round trip for every standing, placed rows, the gate with a fake
  clock (hidden: 0 draws; 1, 3, 4, 7, 10, 24 and 30 fps stepped at each named moment and per millisecond: exactly fps
  in the first second and never more in any sliding second; the next moment; a late record), the lifecycle for every
  situation running and not, and confirmations across a restart.

### `crates/haetty-gui/src/panelprog.rs`

The program view's process (stage LY5; design 25 §25.5.5 and §25.5.6). The program is a PTY owned by this window with
its own engine: `session_config` makes the `haetty_core::SessionConfig` (`terminal_env = true`, so `Session::spawn`
removes `CHILD_MARKERS`; `HAETTY_SESSION`, `HAETTY_SESSION_ID` and the proxy variables `HAETTY_PROXY_DIR`,
`HAETTY_CLAUDE_SETTINGS`, `HAETTY_PROXIED`, `HAETTY_PROXY_DIR_POSIX` removed in the command's own list; the home folder
as working folder; scrollback 0; the window's theme; on Windows `pty.conpty_dir` = `<state dir>/conpty`, where the job
object of `haetty-pty` kills the program with the GUI; not verified on Windows). It touches no daemon, no protocol and
no session list: Fleet, MCP and `haetty ls` never see it. `Program::start` spawns it and a forwarding thread
(`haetty-panel-program`) that owns the `Session`: on `SessionEvent::Wakeup` it marks a frame pending and asks the
`panelview::Gate` (`Now`: one synchronous `snapshot()` on the thread, sent as `UserEvent::PanelProg(run,
Event::Frame(snapshot))`; `At(t)`: wait until `t` (`until`); `Stopped`: wait for a visibility change), on `Exited` it sends
`Event::Ended(code)` and marks one last frame pending. Bell, titles, folders, OSC 9/777/99, progress, OSC 52 and every
other event are dropped. On Windows a timed wait of `select!` (`thread::park_timeout`) ends about 13 ms late, so `until`
leaves the last 16 ms (`TIMER_STEP`) to `thread::sleep`, which std does with a high-resolution timer; an event or a stop
that comes in those 16 ms is handled after them. Visibility is one atomic byte (`Visibility::bits`) that `Program::show` sets from the window
and wakes the thread with; the engine keeps reading the PTY while hidden, so the program never blocks.

`Facts` is what the window knows (panel on, sidebar shown, the running view against the chosen one, unfolded, docked,
placed, covered, minimised, occluded); `Facts::situation` is the pure map to `panelview::Situation` in the order
of the §25.5.5 table (the person's choices first, then the stop-drawing ones), `Facts::visibility` the byte for the
thread, `Facts::wanted` when a stopped program may start (shown, docked and given room), and `step` the one decision
(`program_step`). The ending is `Drop` of the `Program` (blocking, joins the thread) or `Program::end` (detaches the
thread): the thread drops the `Session` (closing the master hangs the program up), waits up to 2 s for it, sends
SIGTERM, waits up to 2 s, sends SIGKILL (`END_STEPS`); each signal goes to the program's process group when it leads
one, else to its pid, and only after the `Target` (pid and start time from `/proc/PID/stat`, field 22; none on other
Unix and on Windows: there the end is the hang-up alone and no signal is sent) is still the program
(`alive()`), never by name. A start time lets a reused pid go unsignalled. Tests (Linux): the spawn spec (folder,
environment list, `terminal_env`, scrollback), a `claude` command never reaching a spec, the stat parser, the lifecycle
for every `Facts` case, what ends and what only stops drawing, the confirm hold with its exact lines, a program that
ignores HUP and TERM killed with its group (short steps), one that obeys hang-up ended at once with a wrong start time
refused, and frames arriving, none while hidden (not even for the exit), the last screen once when shown again.
On Windows the waits of the steps are not waited by this thread (no start time, so `alive()` is false): `session_config`
sets `pty.end_grace` to their sum (4 s, `end_grace(&END_STEPS)`), and haetty-pty's closed console does the waiting and
the ending through the program's job (docs/code/haetty-pty.md, `end_grace`): a panel program that missed its console's
close, and what it started, is ended 4 s after the hang-up (also a haetty daemon of another instance that it started). The spawn-spec test holds the 4 s on every platform.
