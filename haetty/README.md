# haetty

A terminal built for running Claude Code on Linux and Windows, as a single
executable per platform. `haetty` opens a window (the GUI client); the
sessions (programs in pseudo-terminals) live in a per-user daemon,
`haetty daemon`, which the window starts when needed. The window has tabs,
a command palette and a config file, and in Claude Code tabs it adds
attention marks, a status row, a sidebar (agents, files, workers, log) and a diff view of the last
edit, fed by Claude Code's hooks and status line. Terminal emulation is
haetty's own engine in Rust (`haetty-vt`) by default, or libghostty-vt with `engine = ghostty`; the window draws on the CPU (winit + softbuffer + swash).
`haetty-headless` runs programs without a window for testing.

```sh
haetty                     # your shell ($SHELL / %COMSPEC%)
haetty claude              # or any program with arguments
haetty --font "Iosevka" --font-size 12 --cols 140 --rows 40 -- claude --resume
```

## Formerly ccterm

haetty was called `ccterm` until 2026-11-05. On its first start, haetty
copies the old config file (`~/.config/ccterm/config`, Windows
`%APPDATA%\ccterm\config`) and saved tab sets (`~/.local/state/ccterm/tabs`,
Windows `%LOCALAPPDATA%\ccterm\tabs`) when it has none of its own; the
originals stay. A `ccterm daemon` that is still running is left alone (its
sessions keep running until its last ccterm window closes); haetty says so
in a hint and its log. The old `CCTERM_*` environment variables are still
read when the `HAETTY_*` one is unset, with a log line asking to rename
them.

## Usage

### Starting

```text
haetty [gui] [--font FAMILY] [--font-size PT] [--cols N] [--rows N] [--KEY VALUE]... [--] [PROGRAM [ARGS...]]
haetty daemon
haetty status [--json | --screen ID]
haetty events [--follow] [--json] [--since CURSOR]   (observable tabs only)
haetty screen [--json] SESSION                       (observable tabs only)
haetty install-desktop
haetty completions bash|zsh|fish|powershell
haetty hook EVENT        (run by Claude Code)
haetty program-hook PROGRAM [EVENT]   (run by agy or Codex, when `programs = on`)
haetty statusline        (run by Claude Code)
```

- `haetty` runs your shell (`$SHELL`, else `/bin/sh`; Windows: Windows PowerShell,
  `powershell.exe -NoLogo`, else `%COMSPEC%`, else `cmd.exe`; `new-tab-program` changes it); `haetty claude` runs a program directly. `haetty gui ...`
  is the same as `haetty ...`.
- Subcommands must be the first word. The names `gui`, `daemon`, `status`,
  `events`, `screen`, `install-desktop`, `completions`, `help`, `version`, `hook`, `program-hook`, `statusline` are subcommands, and `run` and
  `headless` are reserved (they end with "not implemented yet", exit code 2).
  To run a program with one of these names, put it after `--`:
  `haetty -- status`.
- `haetty --help` lists the options, every setting and the subcommands;
  `haetty SUBCOMMAND --help` explains one. Both come from the same tables as
  the shell completions:
  - bash: `eval "$(haetty completions bash)"` in `~/.bashrc`;
  - zsh: `haetty completions zsh > "${fpath[1]}/_haetty"` (or `eval` it after
    `compinit`);
  - fish: `haetty completions fish > ~/.config/fish/completions/haetty.fish`;
  - PowerShell: `haetty completions powershell | Out-String |
    Invoke-Expression` in `$PROFILE` (Windows PowerShell 5.1 completes no
    bare `-` or `--`: type the first letter; PowerShell 7 does).
- `--font`, `--font-size` (points, 4–96), `--cols` and `--rows` (default
  120x36) exist on the command line only. Every other option is a setting
  (`--KEY VALUE` or `--KEY=VALUE`, see [Config file](#config-file)).
- The daemon starts on demand: when no daemon answers, the window starts
  `haetty daemon` detached and connects to it. You do not start it yourself.
  It exits when it has had no session and no window for 10 s, and logs to
  `daemon.log` in the state directory.
- Sessions belong to the daemon. If the window crashes or is killed, its
  sessions keep running (`haetty status` shows them with `attached` 0), and
  the next haetty window takes them back as tabs, as they are — the
  programs are not restarted. Palette: "Attach detached sessions" does the
  same at any time. Closing the window normally ends its sessions (the tab
  set `last` keeps them for the next start, see [Tab sets](#tab-sets)).
- `haetty` without a program opens no new tab when it took sessions back or
  reopened tabs; `haetty PROGRAM` always opens `PROGRAM` as well.
- `haetty status` lists the daemon's sessions; `--json` prints the same as
  JSON; `--screen ID` prints one session's screen as text (IDs come from
  `haetty status`). It is read-only and never starts a daemon: without one
  it prints `no daemon running` (with `--json`:
  `{"daemon_pid":null,"sessions":[]}`).
- `haetty events` and `haetty screen` are for programs that watch haetty
  without being able to touch it, and see only tabs you allowed — see
  [Observing a tab](#observing-a-tab-read-only).
- If a daemon of another version is still running (after an upgrade), the
  window says so and does not connect. That daemon exits by itself 10 s after
  its last window closes; ending the `haetty daemon` process also ends its
  sessions.

### In the window

- Paste: Ctrl+Shift+V, Shift+Insert or the Paste key; on Windows also
  Ctrl+V. Plain Ctrl+V reaches the application on Linux (Claude Code pastes
  images with it).
- Copy: select with the mouse and press Ctrl+Shift+C ([Selecting and copying](#selecting-and-copying));
  applications can also copy themselves with OSC 52 (Claude Code's fullscreen renderer,
  `CLAUDE_CODE_NO_FLICKER=1`, does on its own mouse selection).
- Wheel: sent to applications that track the mouse, otherwise scrolls the
  scrollback.
- IME: composition is drawn underlined at the cursor; the candidate window
  follows the cursor.
- Fonts: IBM Plex Mono by default, with IBM Plex Sans KR first among the
  fallback fonts (Hangul, and the symbols Plex Mono lacks). Where Plex is not
  installed, the earlier defaults apply: Cascadia Mono / Consolas on Windows,
  DejaVu Sans Mono / Noto Sans Mono on Linux, with fallback for Hangul/CJK
  (Malgun Gothic, Noto Sans CJK, Nanum) and symbols, then any installed
  font. A family written with `--font FAMILY` or `font-family` is used as
  written (exact name). Box drawing and block characters are drawn, not
  taken from fonts.
- Window chrome: on Windows 11 the title bar and border take the terminal
  background and the title text its foreground; Windows 10 and Linux get
  the dark theme request (light if the background is light).

### Selecting and copying

haetty selects text itself, as other terminals do; the selection belongs to the window, so it never changes what
the program gets. The behaviour follows Ghostty's.

| Mouse | Selects |
|---|---|
| drag | cells; a wide character (Hangul, emoji) always with both its cells |
| double click | a word (`selection-word-chars` end it, and spaces); drag on to grow by words |
| triple click | the whole line, its soft-wrapped rows joined; drag on to grow by lines |
| Shift+click | from the selection's start to here |
| Alt+drag | a rectangle |
| drag above or below the terminal | scrolls into the scrollback while it grows |
| middle click | pastes the primary selection (Linux) |

- Ctrl+Shift+C (palette "Copy") copies the selection to the clipboard; without one it does nothing and is not sent
  to the program. Rows joined by a soft wrap copy as one line, trailing blanks of a line are left out, a rectangle
  gives one line per row; tabs come back as spaces. A selection that reaches into the scrollback is read in the
  background; more than 16 MiB is cut there, and a line says so.
- `copy-on-select`: `true` (default) puts a finished selection into the primary selection, `clipboard` into the
  primary selection and the clipboard, `false` into neither until Ctrl+Shift+C. Windows has no primary selection:
  there `true` and `clipboard` both copy to the clipboard (each finished mouse selection replaces what the clipboard
  holds; `false` stops that) and a middle click pastes nothing.
- New output does not move a selection off its text. It goes with a click outside it, Esc (by default not sent to
  the program; `selection-esc = clear-and-send` sends it as well, so the first Esc also reaches Claude Code),
  typing (`selection-clear-on-typing = false` keeps it), the program rewriting a selected row, a size change, or the
  rows leaving the scrollback.
- A program that uses the mouse (vim, Claude Code's fullscreen renderer, htop) gets the mouse as before; hold Shift
  to select with haetty instead (Shift+middle click pastes). The diff overlay and an agent's record select their
  own text the same way; the sidebar, the tab bar and the settings panel do not.

### Title bar

On Wayland (GNOME's default session) haetty draws its own title bar
(`decorations = auto` → integrated): the tab row, in the terminal's colours,
which stays with one tab and then shows the window title. The window
buttons follow your desktop's button layout (GNOME's `button-layout`, on
Xfce xfwm4's `button_layout`; right side when it cannot be read). Drag empty title space to move the window,
double-click it to maximize or restore, drag a window edge to resize. On
Windows 11 and X11 the system title bar is used and coloured to match;
`decorations = integrated` forces haetty's on X11 too, `native` the system's
everywhere.

### Tabs and keys

Each tab is a daemon session. The tab bar (one row, on the terminal's own
background; the active tab in the text colour with a thin line under it,
the others dim) appears from two tabs on; click a tab to select it. Drag a tab's right edge (the pointer turns
into a column-resize arrow there) to give it a width of its own, live while you drag; double-click that edge to make
the width automatic again (the palette's "Tab wider", "Tab narrower" and "Tab width: automatic" do the same for the
active tab, 4 columns a step). A new tab runs the program `new-tab-program` names (empty: your login shell,
`$SHELL`; on Windows Windows PowerShell (`powershell.exe -NoLogo`; `new-tab-program = cmd.exe` gives cmd back); a window started as `haetty -- PROGRAM` keeps opening PROGRAM),
in the active tab's folder (`new-tab-folder = home`: always in your home folder); a window's first tab starts in your home folder, or in the terminal's folder when a terminal started haetty (`start-folder`). The setting applies to the next new tab; tabs that are open or come back from a
tab set keep the program they had. A program that is not found opens the default shell and the status line
says so. `new-tab-program` can also be the name of a shell profile (below). Tab names: your own (Ctrl+Shift+R;
an empty name brings the automatic one back), else Claude Code's session
name, else for Claude Code tabs `repo:branch` of the tab's folder, else the
title (without Claude Code's leading state glyph),
else the program name. When a tab's program exits, the tab stays, dimmed
and marked `[exited N]`, until you close it. With one tab, the window closes
when its program exits and `haetty` returns the program's exit code.

Application shortcuts use Ctrl+Shift (plus Ctrl+Tab, Alt+digit and Ctrl+, for the
settings); plain Ctrl+letter keys go to the program.
On macOS haetty starts with the Mac's shortcuts instead ([Command keys on macOS](#command-keys-on-macos)); the keys this
README names elsewhere are those of `mac-keys = control`.

Shell profiles: haetty looks for the shells installed on the machine (Linux and macOS: your login shell, `/etc/shells`, and bash, zsh, fish,
nu, pwsh, dash, ksh, tcsh, xonsh and elvish on `PATH`, each file once; Windows: `cmd`, Windows PowerShell, `pwsh` when installed, Git Bash, each WSL distribution
(`wsl.exe -l -q`, never `docker-desktop`), MSYS2 (`C:\msys64`) and Cygwin (`C:\cygwin64`); the default is marked, on Windows
PowerShell) when it starts and when the settings screen opens, and lists them with the profiles you write in the config file. Settings, Terminal,
`new-tab-program` picks one from the list (typing a program stays possible). Ctrl+Shift+1 … Ctrl+Shift+9 open the first nine profiles
in a new tab; the order is: `profile-order` names first, then your written profiles in file order, then the found ones. A number without a profile
only shows a hint.

```
profile.dev.command = pwsh -NoLogo -NoProfile
profile.dev.title = PowerShell, quick
profile.bash.hidden = true
profile-order = dev, zsh, fish
keybind = ctrl+shift+1=unbind
```

Ctrl+Shift+digit goes to haetty and not to the program in the tab (with the kitty keyboard protocol a program would have received it).
`keybind = ctrl+shift+1=unbind` gives a key back.

| Action | Default | `keybind` action |
|---|---|---|
| New tab | Ctrl+Shift+T | `new_tab` |
| Close tab (press twice) | Ctrl+Shift+W | `close_tab` |
| Next tab | Ctrl+Tab, Ctrl+PageDown | `next_tab` |
| Previous tab | Ctrl+Shift+Tab, Ctrl+PageUp | `previous_tab` |
| Go to tab N | Alt+1 … Alt+9 | `goto_tab:N` (1–9) |
| New tab with shell profile N | Ctrl+Shift+1 … Ctrl+Shift+9 | `profile:N` (1–9) |
| Command palette | Ctrl+Shift+P | `command_palette` |
| Copy the selection | Ctrl+Shift+C | `copy` |
| Paste | Ctrl+Shift+V, Shift+Insert, Paste key; Windows also Ctrl+V | `paste` |
| Diff overlay (Claude Code tabs): last edit, `m` → vs HEAD → working tree | Ctrl+Shift+D | `diff_view` |
| Rename tab | Ctrl+Shift+R | `rename_tab` |
| Split pane right (one pane only: adds an empty pane after it and focuses it) | Ctrl+Shift+\ | `split_right` |
| Split pane down | Ctrl+Shift+- | `split_down` |
| Focus pane left / right / above / below | Ctrl+Shift+←, →, ↑, ↓ | `focus_pane_left`, `focus_pane_right`, `focus_pane_up`, `focus_pane_down` |
| Move the pane's active tab to the pane left / right / above / below (the focus follows) | Ctrl+Shift+Alt+←, →, ↑, ↓ | `move_tab_to_pane_left`, `move_tab_to_pane_right`, `move_tab_to_pane_up`, `move_tab_to_pane_down` |
| Close pane (only while split; its tabs go to the other pane) | Ctrl+Shift+X | `close_pane` |
| Settings panel ([Settings](#settings)) | Ctrl+, | `settings` |
| Updates ([Updates](#updates)) | — (palette) | `updates` |
| Reopen a closed tab (last 20) | — (palette) | `reopen_closed_tab` |
| Detach tab (keeps running) | — (palette) | `detach_tab` |
| End session on host (a tab of another device's session: ends that session there) | — (palette) | `end_session` |
| Attach detached sessions | — (palette) | `attach_detached` |
| New task (a worker in a git worktree) | — (palette) | `new_task` |
| New task on host… | — (palette) | `new_task_on_host` |
| Message the worker | — (palette) | `message_worker` |
| Remove a task's worktree | — (palette) | `remove_task_worktree` |
| Sidebar: show or hide (narrow window: over the terminal) | Ctrl+Shift+S | `status_panel` |
| Sidebar: keyboard (↑/↓, ←/→, Enter, Esc; narrow window: over the terminal) | Ctrl+Shift+E | `focus_sidebar` |
| Docked diff: keyboard (j/k, n/p, ]/[, v, m, r; Esc gives it back; never while Claude Code asks) | Ctrl+Shift+G | `focus_diff` |
| Sidebar wider / narrower | — (palette) | `status_panel_wider` / `status_panel_narrower` |
| Tab wider / narrower (the active tab, 4 columns a step; dragging a tab's right edge does the same) | — (palette) | `tab_wider` / `tab_narrower` |
| Tab width: automatic (also a double click on the tab's right edge) | — (palette) | `tab_width_auto` |
| Git strip: show or hide (`git-strip = auto`; a hint says so while it is `off`) | Ctrl+Shift+B | `git_strip` |
| Git strip: narrow (graph only) / wide (graph and subjects) | Ctrl+Shift+[ , Ctrl+Shift+] | `git_strip_narrow` / `git_strip_wide` |
| Panel: next view (Workflow, To-do; `sidebar-panel = on`; a hint says so while it is `off`) | Ctrl+Shift+J | `panel_view` |
| Panel: fold or unfold, in every tab (a click on its title does the same) | Ctrl+Shift+H | `panel_fold` |
| Panel: previous view / choose a view by title / fold when empty (back to `auto`) | — (palette) | `panel_view_back` / `panel_views` / `panel_fold_when_empty` |
| All agents (every tab, the longest waiting first) | Ctrl+Shift+A | `all_agents` |
| Sessions: every Claude Code conversation (open, continue, fork) | Ctrl+Shift+O | `sessions` |
| Processes of this tab's session (`x` ends the selected one) | Ctrl+Shift+K | `processes` |
| Fleet: every machine's sessions and workers, and who waits for you | Ctrl+Shift+F | `fleet` |
| Git: repositories, their state, log and diffs (read only) | — (palette) | `git` |
| Devices: pin or unpin the active tab's device in the sidebar's Devices section (`p` on a device row, `*` on the Hosts screen) | — (palette) | `devices_pin` |
| Files: send to a device… | — (palette) | `transfer_send` |
| Files: get from a device… | — (palette) | `transfer_get` |
| Transfers (every transfer of this window; `x` cancels, `t` tries a failed one in a tab) | — (palette) | `transfers` |
| Workflow graph: this tab's steps in columns by what each waits for (`sidebar-panel = on`; Enter on a step in the panel's Workflow view opens it too) | — (palette) | `workflow_graph` |
| Save tabs as the set "saved" | — (palette) | `save_tabs` |
| Open saved tabs | — (palette) | `open_saved_tabs` |
| Open the previous run's tabs | — (palette) | `open_previous_tabs` |

#### Command keys on macOS

`mac-keys` (Settings, Terminal; it applies at once) picks one of two sets on macOS. On Linux and Windows the line is
accepted without a message and does nothing, so one config file can serve all. `command` (the default) is the table
below; every Ctrl+Shift key then goes to the program. `control` is the table above. Linux and Windows always have the
table above.

| Action | `mac-keys = command` |
|---|---|
| New tab / close tab (press twice) / reopen a closed tab | ⌘T / ⌘W / ⇧⌘T |
| Next tab / previous tab | ⇧⌘] or Ctrl+Tab / ⇧⌘[ or Ctrl+Shift+Tab |
| Go to tab N / new tab with shell profile N | ⌘1 … ⌘9 / ⌥⌘1 … ⌥⌘9 |
| Copy / paste | ⌘C / ⌘V |
| Settings / command palette | ⌘, / ⇧⌘P |
| Split pane right / down / close pane | ⌘D / ⇧⌘D / ⇧⌘X |
| Focus a pane / move the tab to a pane | ⌥⌘ and an arrow / ⌥⇧⌘ and an arrow |
| Diff overlay | ⇧⌘Y |
| Git strip: narrow / wide | ⌥⌘[ / ⌥⌘] |
| Rename tab, sidebar (show, keyboard), docked diff, Git strip, panel (next view, fold), all agents, sessions, processes, fleet, note a correction | ⇧⌘ and the letter of the table above (R, S, E, G, B, J, H, A, O, K, F, N) |

⌘Q closes the window as its close button does, tabs saved. The key that turns input to a remote desktop on or off stays
Ctrl+Shift+I in both sets. In a `keybind` line ⌘ is `cmd`: `keybind = cmd+shift+u=new_tab`.

- Close: while the program runs, the first Ctrl+Shift+W shows a hint over
  the bottom row ("Ctrl+Shift+W again closes this tab"); the same chord
  again within 3 s closes the tab; the palette's "Close tab" does the same
  (its hint reads "Close tab again, or Ctrl+Shift+W, closes this tab"). There is
  no dialog. An exited tab closes on the first press.
  A tab of another device's session closes on the first press and only
  detaches it: the session keeps running on its host (hint `detached · still
  runs on HOST`), the tab is not put on the reopen list, and the session list
  attaches it again. The palette's "End session on host" ends it there.
- Command palette (Ctrl+Shift+P): lists every action with its shortcut.
  Type to filter, arrow keys to move, Enter to run, Esc to close.
- Alt+digit is also bash/readline's numeric argument; rebind it if you need
  that.
- Rebinding, in the config file only (not on the command line):

  ```text
  keybind = ctrl+shift+n=new_tab
  keybind = ctrl+shift+t=unbind
  ```

  `keybind = CHORD=ACTION` adds a binding and `CHORD=unbind` removes one; a
  new binding does not remove the default chord, so unbind that separately.
  A chord is modifiers and a key joined with `+`: `ctrl` (`control`),
  `shift`, `alt` (`opt`, `option`), `super` (`cmd`, `win`), then a character
  (`t`, `1`, `-`) or a key name (`tab`, `pagedown`, `pageup`, `insert`,
  `enter`, `paste`, `f5`); case does not matter.

### Settings

Three ways open the settings panel (DESIGN §2.4):

- the dim `⚙` in the last column of a Claude Code tab's status row (in other tabs it appears over the bottom-right
  cell while the pointer is near that corner, and goes when you type; never while the program reads the mouse);
- **Ctrl+,** (`keybind` action `settings`);
- the command palette's "Settings".

The panel covers the screen area: groups on the left (Appearance, Font, Window, Terminal, Claude Code, Advanced),
the settings on the right — one column below 64 columns. **↑/↓** move, **Tab** / **Shift+Tab** change the group,
**Space** or **←/→** switch an on/off value or a choice, **←/→** step a number, typing a digit starts a number's
input, **Enter** edits a value in its row (or opens the list of a choice, a theme or a font; type to filter), **/**
searches every group, **r** puts the selected setting back to its default, **Esc** closes (or leaves the edit, the
list or the search first). A click selects; a click on a value acts like Space or Enter; the wheel scrolls. The
theme list shows each theme as you move over it; Esc goes back to the theme you had. A font family can be typed
(Hangul with the IME too) or picked from the system's monospaced fonts. While the panel is open, nothing you type or
click reaches the program.

Each row shows the value, a dim `•` when it differs from the default, and a dim **next start** when it applies only
from the next start: `decorations`, `engine`, `scrollback-limit`, `restore-tabs`, `claude-integration`, `shell-integration`,
`observe-new-tabs`. Everything else in the panel applies at once — colours and theme, `minimum-contrast`, the font
family and size, the padding, the settings button, notifications and the sidebar's numbers. A change that cannot
be made (a font the system does not have, a number out of range, a read-only file) keeps the old value and says why in
its row. The bottom line shows the selected setting's description and its key in the config file. **Open config
file** opens it in a new tab with `$EDITOR` (without `$EDITOR`, it shows the path); **Reload config** reads it again.
A setting given on the command line is shown but not changed there.

Saving changes only the line of that key in the config file: comments, blank lines, the order of lines, unknown keys
and line ends (LF or CRLF) stay as they are. A key that is not in the file gets one line at the end; the default
removes the key's lines (commented-out lines stay). The file is written through a temporary file and a rename; a
symbolic link stays a link. Before the first change of a run the file is copied to `config.bak` (an existing backup is
kept: the new one gets the date, `config.bak.2026-11-16`). If the file changed elsewhere while the panel was open, the
other lines are kept as they are now.

`settings-button = auto | always | never`: `always` shows the button all the time, in other tabs on a row kept for it
at the bottom of the window (the terminal has one row less); `never` removes it (Ctrl+, and the palette stay). Ctrl+, used to reach the program (as `,`, or as a
Ctrl+comma key report for programs using the kitty keyboard protocol); Claude Code binds nothing to it. A program
that needs it: `keybind = ctrl+,=unbind`. Not in the panel, file only: `keybind`, `palette`, `saving-mode`,
`worker-command` (what changes how Claude Code itself works is not offered in the panel).

### Updates

haetty looks for a newer release by itself and installs one when you say so (DESIGN §2.4, §3.17).

- **What it asks, and when.** 30 seconds after the window opens and then once a day (less often after failures), it
  asks the release server for the latest release: one GET of GitHub's "latest release" for this repository, or of
  `update-url` if you set one, then that release's `manifest.json` and its signature. **What is sent: one GET for
  the latest release. The User-Agent is only "haetty/<version>". No device identifier, usage statistics or session
  information is sent.**
  No check in a dev instance (`HAETTY_INSTANCE`), a cargo build, or a test run. `update-check = false` turns it off;
  `haetty update --check [--json]` asks once from a terminal (and installs nothing).
- **What you see.** When a newer version is out, the settings button turns from dim to the text colour (no accent,
  nothing pops up) and the settings panel opens on its **Updates** group: the new version, its date and notes,
  **Download and install**, then **Restart now** or **Later**, **Roll back**, **Check now** and the last check. In a
  window with shell tabs only, the palette's "Updates" opens the same group.
- **How it is checked.** The manifest must carry a valid minisign signature (ed25519) by a key built into haetty;
  its version must be newer than yours (an older release served again is refused) and your version at least the
  release's lowest updatable one ("manual install needed" otherwise); the downloaded asset's size and SHA-256 must
  match the manifest before it is opened; only the named files are taken out of it. HTTPS only, certificates always
  checked (Linux: the system's CA bundle; Windows: the system's store), redirects only to GitHub's own hosts (or your
  `update-url`'s host); `HTTPS_PROXY` is honoured. Anything wrong: nothing is installed and the panel says why in one
  line. A build without a release key (until the first signed release) finds updates but does not install them.
- **How it installs.** Installed with `tools/install-stable.sh` (`~/.local/opt/haetty/<version>/` and the
  `~/.local/bin/haetty` link): a new read-only version folder beside the others, its `--version` checked, then the link
  switched; older versions stay (`update-keep`, default 2) for **Roll back**. A single `haetty` executable you put
  somewhere: replaced in place, the old file kept as `haetty.old` until the next start. A dev or cargo build, or a
  folder you cannot write: not updated; the panel shows how to install by hand.
- **Restart.** Installing changes nothing that runs. **Restart now** (pressed twice; with a permission question or a
  working worker open, the first press selects Later) saves your tabs, ends this window and its sessions — programs in
  shell tabs end; Claude Code tabs come back with `--resume` — waits up to 30 seconds for the daemon to exit, and
  starts the new version. It does not wait for the daemon when the new version speaks the same daemon protocol and
  other sessions or `tailnet-listen` keep the daemon; it then waits only for this window's own programs to end (up to
  15 seconds). The new window uses the running daemon, which stays the build before until it has exited: the Updates
  group then shows a **Daemon** row with that build and what keeps it. **Later**: the new version starts the next time
  haetty starts after its daemon has exited. A new version whose first start ends before it has stayed up for 20
  seconds is rolled back by itself at the next start, and the panel says so. A start while the first start of the new
  version is still running is not such a next start: the second window of a saved set, a tab moved to a new window or
  haetty started once more roll nothing back. That holds for two minutes: a first start that has not come up by then
  is taken for one that cannot, and the next start rolls back. A start that the daemon of another version refuses is
  no failure either: it names that daemon and what keeps it running, ends nothing, is not counted and rolls nothing
  back. Start haetty again once that daemon has exited.
- **What still runs.** A new version that speaks another daemon protocol starts only once this daemon has ended, and
  the daemon runs while any session does, and for as long as `tailnet-listen` is not `off`. So the Updates group
  shows a **Still running** row before you download: how many sessions are open in other windows, how many run
  without a window (detached workers, held or ended tabs), and `tailnet-listen` when it is on. **Download and
  install** then takes a second press, and **Restart now**'s first press names them and selects **Later**. haetty
  ends none of them; close them yourself (and set `tailnet-listen = off` until the new version runs; the daemon
  reads the change within 30 seconds), then restart.
- **Updating from 0.11.0, 0.12.x or 0.13.0.** In those versions **Restart now** starts the new version 15 seconds
  after the window closed, whether the daemon has exited or not, and a start that their own daemon refuses counts as
  a failed one. With this version or a later one as the new version, that start says what keeps the old daemon and
  is not counted; start haetty again once the daemon has exited. With 0.13.0 or older as the new version, the second
  such start rolls back to the version before, on Windows without opening a window. If that has happened, or to
  avoid it, go in this order:
  1. Finish what runs in haetty's tabs. Closing a window ends the programs in its tabs.
  2. Close every haetty window.
  3. Wait more than 10 seconds and see that no `haetty` and no `haetty-headless` process is left. One that is still
     there after 30 seconds is the daemon, kept by sessions without a window, `tailnet-listen` being on or another
     connected program. Ending that process ends those sessions: that is yours to decide.
  4. Delete the file `update/pending` in the state directory (Linux `$XDG_STATE_HOME/haetty`, default
     `~/.local/state/haetty`; Windows `%LOCALAPPDATA%\haetty`). It is the stable install's state file that holds
     the count of the new version's starts. Without it this start is not watched: the new version starts as usual,
     and there is no automatic rollback for this one start.
  5. Start haetty from its usual place (the `haetty` link; on Windows `current\haetty.exe`). The new version's
     window opens with a daemon of its own. If it says that an old daemon is still running, step 3 was not done:
     close the message and go on from step 3.
  6. Check: the settings panel's version line names the new version, and there is no `update/pending`.
- **Manual installs** stay as they were: `tools/install-stable.sh` (Linux) and `install-stable.ps1` (Windows) use
  the same layout code; releases and keys: `docs/SELF-HOSTING.md`, "Releases".

### Config file

| OS | Path |
|---|---|
| Linux | `$XDG_CONFIG_HOME/haetty/config` (default `~/.config/haetty/config`) |
| Windows | `%APPDATA%\haetty\config` |

One `key = value` per line, as in Ghostty. Lines starting with `#` are
comments, values may be in double quotes, booleans are `true` / `yes` / `on` /
`1` or `false` / `no` / `off` / `0`. A bad line is skipped and logged with its
line number, and the window names it, without its value, in the bottom row
(`config line 12 ignored: claude-integration`): at the start, when the list of
such lines changes, at every "Reload config" and when the settings panel opens.
`worker-command` is the one value taken as written: its quotes belong
to its words. The same keys work on the command line as `--KEY VALUE` or
`--KEY=VALUE`, and the command line wins over the file.

```text
# ~/.config/haetty/config
window-padding = 6
restore-tabs = false
keybind = ctrl+shift+n=new_tab
```

<!-- config-table:start: generated from config::SETTINGS (crates/haetty-gui/src/config.rs); HAETTY_UPDATE_README=1 cargo test -p haetty-gui config_table -->
| Key | Values | Default |
|---|---|---|
| `window-padding` | minimum padding around the grid on all sides, logical px (0–200) | — |
| `window-padding-x`, `window-padding-y` | the same, left/right or top/bottom only | `10`, `6` |
| `window-padding-balance` | `true` / `false` — spread leftover space evenly on all sides | `true` |
| `window-padding-color` | `background` / `extend` / `extend-always` (as in Ghostty) | `extend` |
| `decorations` | `auto` / `native` / `integrated` / `none` — auto: the system's title bar where it takes the theme's colour (Windows 11, X11), haetty's own (integrated) on Wayland; integrated is Linux only (Windows: native) | `auto` |
| `settings-button` | `auto` / `always` / `never` — the dim ⚙ that opens the settings: auto: always in a Claude Code tab's status row, in other tabs only while the pointer is near the bottom-right corner; always: in every tab, the other tabs then keep a row for it at the bottom; never: no button (Ctrl+, and the palette's "Settings" stay) | `auto` |
| `pane-min-cols` | columns (40–400): the narrowest pane beside another; two panes side by side need twice this plus one column (the docked sidebar undocks first), else only the focused pane is shown | `80` |
| `tab-max-width` | columns (12–120): the widest a tab grows to show its whole name; tabs are as wide as their names need up to this, and the widest give way first when the row is short | `60` |
| `git-strip` | `off` / `auto` — auto: a narrow strip of the git graph on the left of the window (Ctrl+Shift+B shows or hides it, Ctrl+Shift+[ narrow, Ctrl+Shift+] wide with the subjects, a drag of its line sets the width), only while the chat keeps 80 columns and the sidebar is docked or hidden by you; a click on a commit opens the Git screen; off: nothing changes | `off` |
| `sidebar-panel` | `off` / `on` — on: the bottom of the docked sidebar becomes a free panel under a dim split row, showing the Workflow (goal and steps) or the To-do list of the active tab (Ctrl+Shift+J next view, Ctrl+Shift+H fold or unfold, `+`/`-` with the sidebar focused or a drag of the split row set its height); the views are registered with `panel-view.NAME.*` and `panel-view-order` in your own config file only; off: nothing changes | `off` |
| `scrollback-limit` | bytes of scrollback per session, as in Ghostty (plain bytes, `_` allowed; rows of 120 columns take ~1.1 KB, the default keeps ~11 000 of them) | `12000000` |
| `copy-on-select` | `true` / `false` / `clipboard` — what a finished mouse selection is copied to, as in Ghostty: `true` the primary selection (pasted with a middle click; Linux), `clipboard` the primary selection and the clipboard, `false` nothing until Ctrl+Shift+C ([Selecting and copying](#selecting-and-copying)); Windows has no primary selection: `true` and `clipboard` both copy to the clipboard there | `true` |
| `selection-clear-on-typing` | `true` / `false` — a key that types something clears the selection (Esc and a click outside it always do) | `true` |
| `selection-esc` | `clear` / `clear-and-send` — Esc while text is selected: `clear` only clears the selection (the program does not see the key); `clear-and-send` clears it and sends the Esc to the program too, so one press also stops Claude Code | `clear` |
| `selection-word-chars` | the characters that end a word for a double click, besides spaces and tabs (always); Ghostty's default list | `'"│`|:;,()[]{}<>$` |
| `new-tab-program` | the program a new tab opens: a profile's name (the settings panel lists them; see `profile.NAME.command`) or a program with its arguments, space-separated and quoted like `worker-command`: `new-tab-program = pwsh -NoLogo`, `new-tab-program = "C:\Program Files\PowerShell\7\pwsh.exe"`. Empty opens the platform's default shell. A value that is one word and the name of a profile opens that profile; anything else is a program Applies to the next new tab and to the first tab of a window; tabs reopened from a saved tab set and running sessions keep the program they had; a window started as `haetty -- PROGRAM` keeps opening PROGRAM. A program that is not found opens the default shell and says so in the status line. Shell integration (cwd, prompt marks) is injected into bash and zsh only and only without arguments | empty: your login shell (`$SHELL`; Windows: `%COMSPEC%`) |
| `profile.NAME.command` | a shell profile named NAME (letters, digits, `.`, `_`, `-`): the program a profile opens in a new tab, with its arguments, written like `new-tab-program`. A name that a found profile has (`bash`, `zsh`, `cmd`, …) replaces the found program. Profiles are numbered in the order of `profile-order`, then the written ones in file order, then the found ones; Ctrl+Shift+1 … Ctrl+Shift+9 open the first nine (file only, one line per profile) | none: the profiles haetty finds on this machine |
| `profile.NAME.title` | the name the settings list shows for the profile NAME, written or found (file only) | the name |
| `profile.NAME.hidden` | `true` hides the profile NAME (written or found) from the list and the numbering; `new-tab-program = NAME` still opens it (file only) | `false` |
| `profile-order` | profile names, comma-separated, that come first in this order: the first is profile 1 (Ctrl+Shift+1), the second profile 2, and so on; a name that does not exist on this machine is skipped, profiles not named follow in their usual order (file only) | written profiles, then found ones |
| `start-folder` | `auto` / `home` / `launch` — the folder of a window's first tab, and of a new tab when the active tab has none: `home` is your home folder (`%USERPROFILE%` on Windows, `$HOME` elsewhere); `launch` the folder haetty was started in (on Windows a start in the Windows folder or System32 means home); `auto` is `launch` when haetty was started from a terminal (`cd repo` then `haetty`) and `home` otherwise (Start menu, taskbar, desktop, a file manager). A written value wins over `auto`'s guess. Later new tabs follow `new-tab-folder`; tabs reopened from a saved tab set keep theirs | `auto` |
| `new-tab-folder` | `active` / `home` — the folder of a new tab (Ctrl+Shift+T, a profile's Ctrl+Shift+1 … 9, the palette): `active` the active tab's folder (when it has none, the window's start folder, `start-folder`); `home` always your home folder. Tabs with a folder of their own keep it: reopened from a tab set, workers in their worktree, tabs of a remote host, a window's first tab (`start-folder`) | `active` |
| `restore-tabs` | `true` / `false` — reopen the previous run's tabs at start | `true` |
| `sidebar` | `auto` / `hide` — auto: the sidebar on the right from `sidebar-min-cols` columns on, for every tab (Ctrl+Shift+S hides or shows it; a narrower window shows it over the terminal); hide: a window starts without it, and Ctrl+Shift+S shows it the same way | `auto` |
| `sidebar-width` | columns, the line included (24–80); the palette's "Sidebar wider" / "Sidebar narrower" change it for the window | `42` |
| `sidebar-min-cols` | the window's width in columns from which the sidebar stays on the right (narrower: over the terminal, on Ctrl+Shift+S) | `121` |
| `sidebar-key` | `all` / `tab` — what Ctrl+Shift+S changes in a window wide enough for the sidebar: all: every tab; tab: only the tab you are in, kept with the tab when it comes back | `all` |
| `sidebar-on-claude` | `true` / `false` — the sidebar in a Claude Code tab (decided when you switch to the tab, not when the program starts; Ctrl+Shift+S still shows it in such a tab alone) | `true` |
| `sidebar-on-agy` | `true` / `false` — the sidebar in a tab running agy | `true` |
| `sidebar-on-opencode` | `true` / `false` — the sidebar in a tab running OpenCode | `true` |
| `sidebar-on-codex` | `true` / `false` — the sidebar in a tab running Codex | `true` |
| `sidebar-on-grok` | `true` / `false` — the sidebar in a tab running Grok | `true` |
| `sidebar-on-shell` | `true` / `false` — the sidebar in every other tab | `true` |
| `sidebar-agents` | `true` / `false` — the Agents section (subagents of the tab's Claude Code) | `true` |
| `sidebar-files` | `true` / `false` — the Files section (files changed in the conversation; a shell tab: git changes) | `true` |
| `sidebar-workers` | `true` / `false` — the Workers section (orchestrator tasks) | `true` |
| `sidebar-log` | `true` / `false` — the Log section (the tab's recent events) | `true` |
| `sidebar-devices` | `true` / `false` — the Devices section under Log (favourite, connected and recent devices; a click goes to the device's tab or connects) | `true` |
| `transfer-tool` | `auto` / `rsync` / `scp` — what moves files to and from a device (the Hosts screen's `s` and `g`, `haetty transfer`): auto takes rsync when this machine has it, the host's `ssh-host.NAME.shell` is `posix` and the host has it too, else scp; a Windows host always gets scp; no option that deletes is ever passed | `auto` |
| `sidebar-devices-recent` | `0`–`10` — how many devices connected in the last 14 days the Devices section shows besides the favourites (0: none) | `3` |
| `sidebar-devices-colors` | `grey` / `color` — the Devices section's dots: grey (default): `●` connected, red `●` only for a question waiting for you, `✗` dropped, `·` off, so an idle screen shows no accent colour (DESIGN §2.2); color: green connected, red dropped or asking | `grey` |
| `transfer-parallel` | 1–4: how many transfers of one window run at once; the others wait in the list | `2` |
| `sidebar-fold-empty` | `off` / `on` — with `on`, the sidebar of a tab running agy, OpenCode, Codex or Grok folds away when it has no model, mode, command, file or Git field to show, so the terminal gets the width. It is decided only when you switch to the tab or a window opens, never by something that happens in the tab you are in: a field that arrives later does not unfold it, and the next switch decides again. Ctrl+Shift+S still opens the sidebar over the terminal | `off` |
| `diff-view` | `auto` / `split` / `stacked` — the diff overlay's layout: auto: side by side from `diff-split-cols` columns on, else stacked; split: side by side; stacked: one column | `auto` |
| `diff-split-cols` | columns (40–400): the width from which `diff-view = auto` shows the diff side by side | `100` |
| `diff-dock` | `auto` / `off` — auto: the diff key docks the diff beside the program when the window leaves the program at least 80 columns and the panel at least `diff-split-cols`; the program's grid narrows by the panel's width, once on opening and once on closing, and keys stay with the program; else, and with off, the overlay as before | `off` |
| `diff-after-edit` | `true` / `false` — an edit by Claude Code in the active tab opens the diff overlay on that file | `false` |
| `restore-claude-args` | `saved` / `none` — a resumed `claude` (restored tab, reopened tab, restart after an update): saved: with the arguments it was started with (model, permission mode, added folders; not its prompt, resume, session or `--settings` arguments, nor values that look like keys), as `claude ARGS --resume ID`; none: `claude --resume ID` only | `saved` |
| `restore-claude` | `resume` / `shell` — a shell tab saved while `claude` ran in it: reopen the shell and run `claude --resume ID` there, or the shell only | `resume` |
| `engine` | `native` / `ghostty` — the terminal engine of new tabs: haetty's own (the default), or libghostty-vt (DESIGN.md §10; a build without libghostty always runs native) | `native` |
| `diff-syntax` | `on` / `off` — the diff overlay colours keywords, strings, numbers, comments and type names of ten language families chosen by the file's extension (Rust, C and C++, Python, JavaScript and TypeScript, shell, JSON, TOML and YAML, Markdown, Go, Java), with colours 3, 2 and 6 and the theme's greys; other files and lines over 2000 characters stay uncoloured; the inline form is not changed | `off` |
| `inline-diff` | `split` / `unified` — Claude Code's edit blocks: split: haetty redraws a block side by side in place when it matches an edit the hooks reported (the program and its output do not change); unified: as Claude Code draws them | `split` |
| `inline-diff-min-cols` | columns (40–400): the program area's width from which `inline-diff = split` redraws edit blocks | `110` |
| `claude-integration` | `true` / `false` — hooks and status line in Claude Code tabs | `true` |
| `shell-integration` | `auto` / `off` — a zsh or bash shell tab started without arguments (on Windows, Git Bash; PowerShell and cmd have no prompt hook) keeps haetty's `claude` first on `PATH` after your own startup files ran ([Claude Code integration](#claude-code-integration)); `off`, or `claude-integration = false`, leaves the shell alone | `auto` |
| `ide-integration` | `true` / `false` — haetty acts as Claude Code's editor in new Claude Code tabs: an Edit or Write it asks about also shows in the diff overlay, answered with `a` (accept) or `d` (reject). Unofficial protocol, may break with any Claude Code release ([Claude Code integration](#claude-code-integration)); needs `claude-integration` | `false` |
| `program-status` | `on` / `off` — new tabs answer the Program Status Protocol (OSC 7501) that Claude Code 2.1.295 and later asks about; an SSH tab to a host without haetty's daemon then gets its `●` and `?` marks from the program's own reports. Observation only: nothing is answered, held or run because of them. Claude Code leaves its status glyph out of the title when the terminal answers | `off` |
| `programs` | `on` / `off` — tabs running agy, OpenCode or Codex show their state (working, waits, asks, done, error) in the tab bar, the sidebar, Fleet and `haetty wait event`. agy and Codex report it through `haetty program-hook PROGRAM`, a hook line you add to the program's own config by hand ([Other agent programs](#other-agent-programs-agy-opencode-codex)); OpenCode reports it through OSC 7501 (`app=opencode`), which new tabs answer when this is on. Observation only: nothing is answered, sent, held or run because of a state, and no program's login, token or password is read | `off` |
| `program-colour` | `off` / `dot` / `line` — a colour at the left of each tab that says which program runs there: orange Claude Code, blue agy, green Codex, violet OpenCode (candidate A, until you pick one), white Grok and Cursor (a dark grey on a light theme, where white would vanish); a plain shell tab gets none. `dot` is a small dot before the tab number, `line` a 2 px bar at the tab's left edge that takes no width. The colour names the program kind only and is kept apart from the state marks (`●`, `?`); a program is known by the tab's Claude state, by its program mark or by its file name. The colours are one table in `programcolour.rs`. Nothing is read from the program | `off` |
| `worker-command` | the orchestrator's worker: a program and its arguments, space-separated; quote a word with spaces (DESIGN.md §8.1), never the whole value: `worker-command = claude --model opus`, `worker-command = "/opt/my tools/claude" --model opus`; `"claude --model opus"` is one program name, and starting a worker then says so in one line | `claude` |
| `merge-gate` | the check `haetty merge TASK` runs in the task's worktree after the rebase and before the fast-forward: a program and its arguments, space-separated and quoted like `worker-command` (no shell: no `&&`, pipes or `$VARIABLES`; for those name a script), e.g. `merge-gate = cargo test --workspace`. Its exit status decides: 0 goes on to the fast-forward, any other leaves the base branch where it was and the task's branch rebased. Empty runs no gate (file only) | no gate |
| `ssh-host.NAME.dir` | the folder a connection to the SSH host NAME (as the Hosts screen names it) opens in (file only, one line per host) | the remote login folder |
| `ssh-host.NAME.command` | what `c` on the Hosts screen and `haetty ssh --claude NAME` run on the host NAME, through its login shell (file only, one line per host) | `claude` |
| `ssh-host.NAME.daemon` | whether haetty may run its own daemon on the host NAME through `haetty bridge` (remote tabs, `haetty remote check NAME`); nothing of haetty is ever started on a host without `yes`, such as an HPC login node (file only, one line per host) | `no` |
| `ssh-host.NAME.desktop` | whether the Hosts screen offers the desktop of the host NAME: one more row, `desktop`, right under its host row, and Enter on it opens the machine's screen in a tab, view only (no key and no mouse is sent to it); the host also needs `daemon = yes`, and it is the person at that machine who consents to the sharing (file only, one line per host) | `no` |
| `ssh-host.NAME.desktop-input` | whether this window may send keys and mouse to the desktop of the host NAME once you turn input on for a desk with Ctrl+Shift+I (stage RD2); `no` hides the chord for that host. It is one of two switches: the machine shown must also have `desktop-input = on` in its own file, and a permission question or a working Claude Code session there refuses input (file only, one line per host) | `no` |
| `ssh-host.NAME.shell` | the login shell of the SSH host NAME, which runs the command that starts `haetty bridge` there: `posix` (sh, bash, zsh: Linux, macOS), `cmd` or `powershell` (a Windows host with Windows' own OpenSSH server, whose default shell is cmd; its remote tabs then run `cmd.exe` or `powershell.exe` there instead of `/bin/sh`) (file only, one line per host) | `posix` |
| `ssh-host.NAME.dispatch` | whether `haetty task new --host auto` and `haetty handoff --host auto` may choose the SSH host NAME (it also needs `daemon = yes`); `--host any:NAME,…` names its hosts and does not need it (file only, one line per host) | `no` |
| `ssh-host.NAME.max-workers` | how many running workers the SSH host NAME may have before `haetty task new --host any:…` and `haetty handoff --host any:…` leave it out of the choice: a number from 1, or `none` (the choice only; a task sent to NAME by name is never refused for it) (file only, one line per host) | `none` |
| `ssh-host.NAME.priority` | the order of equally loaded hosts in the choice of `--host any:…`: higher first, then by name (a whole number from -100 to 100) (file only, one line per host) | `0` |
| `ssh-host.NAME.messages` | which messages (`haetty send HOST:TAB`, `haetty ask`) may pass between this machine and the one the name NAME stands for: `receive` accepts them from NAME, `send` sends them to NAME, `both` does both, `off` neither. Each machine applies its own line: the receiver always checks it, whatever the sender's file says. NAME on the receiving side is the name the sending window declares (`machine-name`), which is no stronger than the ssh login that carries it; a name the file does not list counts as `off` (file only, one line per host) | `off` |
| `ssh-host.NAME.messages-bypass` | whether messages from the machine NAME may be delivered to a session that runs without permission questions (`bypassPermissions`, `--dangerously-skip-permissions`); without `yes` such a message is refused, because nothing then stands between the pasted text and its action. It is not asked for in a tab that runs agy, OpenCode or Codex, where you take each message yourself (file only, one line per host) | `no` |
| `machine-name` | the name this machine gives itself when its window carries a message to another machine; the receiver finds its `ssh-host.NAME.messages` line under this name. A name the receiver does not list counts as `off` there (file only) | this machine's host name |
| `tailnet-listen` | `off` / `on` / `observe` — on a machine that runs the daemon: accept window connections on this node's own Tailscale address (the daemon then stays running while it is on). Only nodes of your own Tailscale user that `tailnet-allow` names are accepted, never a tagged or shared node, and only while tailscaled is running with a TUN device; `observe` accepts the Observe and View roles only. `haetty status` says whether it listens and why not (file only) | `off` |
| `tailnet-port` | the TCP port of the tailnet listener (file only) | `47501` |
| `opencode-events` | `off` / `on` — on a machine that runs the daemon, and only with `programs = on` too: read OpenCode's event stream on 127.0.0.1 (`GET /api/event`, never another address) to mark the tab that runs OpenCode in the folder the event names. haetty sends no password: OpenCode's server answers 401 when it wants one, and the stream then stays off until the daemon starts again (file only) | `off` |
| `opencode-port` | the port of OpenCode's local server on 127.0.0.1: 49374 on Linux and macOS, 28894 on Windows (file only) | `49374` (Windows: `28894`) |
| `tailnet-allow` | the node names (as Tailscale shows them, without the tailnet suffix) that may connect, separated by commas or spaces, or `NAME=STABLEID` to accept only the device with that StableID (`haetty tailnet allow NAME` writes it); a suffix `/view` (`NAME/view`, `NAME=STABLEID/view`) lets the device only watch, no suffix or `/input` also lets it type (`haetty tailnet allow NAME --view` or `--input`); empty accepts nobody, so a listener with no names is never used; within 30 s the running daemon closes the open connections of a device that is no longer listed, and of one whose entry no longer lets it type (file only) | empty: nobody |
| `desktop-input` | `off` / `on` — on a machine that runs the daemon: let a window that has `ssh-host.NAME.desktop-input = yes` and that you armed with Ctrl+Shift+I inject keys and mouse into this machine's desktop (stage RD2). Only this machine's owner sets it, in this file; no message, window or command changes it. `off` stops all input within seconds and releases every key. Input is also refused while any session here has a permission question open or Claude Code is working (file only) | `off` |
| `tailnet-discover` | `off` / `on` — on: while the Fleet screen or the session browser is open (and again on `r` in Fleet, `R` in the browser), this window asks the devices of your own Tailscale user that are online and carry no tag, one connection each (at most 8 at a time, never ssh, never another user's device), whether they run haetty, and shows the ones that answer as machines with their sessions. Nothing is asked in the background or while neither screen is open. A device that refuses or does not answer is remembered with its reason and shown only by `haetty fleet --json` (file only) | `off` |
| `mcp-task-repos` | the repositories a tool started as `haetty mcp --tasks NAME` may make tasks in, separated by commas: absolute folders, each the top folder of a git repository (file only) | empty: no repository, so `haetty mcp --tasks` makes no task |
| `git-github-hosts` | more host names the `gh` tool serves (GitHub Enterprise), separated by commas, for the Git screen's hubs column (key H); github.com needs no entry (file only) | empty: the Git screen's hubs column knows github.com only |
| `git-gitlab-hosts` | more host names the `glab` tool serves (self-managed GitLab), separated by commas, for the Git screen's hubs column (key H); gitlab.com needs no entry (file only) | empty: the Git screen's hubs column knows gitlab.com only |
| `git-repos` | more folders the Git screen (palette "Git") lists, separated by commas: absolute folders inside git repositories; one that is not in a repository is counted on the screen's top line (file only); on a machine that others connect to, the same setting lists what its daemon offers the Git screen | empty: the Git screen lists the repositories of open tabs and tasks only |
| `mcp-task-start` | `held` / `at-once` — a worker that a tool made through `haetty mcp --tasks` starts held: its session exists and the sidebar's Workers shows `held · by NAME · click to start`, but claude runs only after your click or Enter. `at-once` lets your window start it without the click; that is done only when the worker command is the plain `claude` and its arguments carry no `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`, `--permission-mode` other than `default` or `plan`, `--settings`, `--allowedTools` or `--allowed-tools`, otherwise the worker stays held and the line says `at-once ignored`. A permission default set in Claude Code's own settings is not read by haetty and not seen: with such a default (for example bypass or auto), `at-once` runs an outside brief without questions (file only) | `held` |
| `orch` | `off` / `on` — whether `haetty orch run` may start the queue's items (design/27); every other `haetty orch` command works while it is off. Only items the person added start by themselves; an item a Claude Code tab added waits for `haetty orch approve` (file only) | `off` |
| `orch-active` | how many of the queue's workers may start or run at once (a whole number from 1 to 64) (file only) | `3` |
| `orch-open` | how many of the queue's workers may be open at once, waiting ones included (a whole number from 1 to 256) (file only) | `6` |
| `orch-per-hour` | how many of the queue's items may start within an hour (a whole number from 1 to 1000) (file only) | `12` |
| `orch-max-attempts` | how often an item may start before a requeue or a recovery gives up on it (`gave_up`); haetty never retries by itself (a whole number from 1 to 20) (file only) | `3` |
| `orch-start-grace` | seconds a started worker may go without a turn before the queue lists it as `no_turn_yet` (a whole number from 10 to 3600) (file only) | `120` |
| `orch-resource.NAME` | how many units of the resource NAME the queue's items (`--needs NAME:N`) and `haetty orch slot run` may hold at once (a whole number from 0 to 64; `heavy` is 2 unless set; one line per resource) (file only) | `2` |
| `notifications` | `true` / `false` — desktop notification (Linux `notify-send`; Windows a tray balloon) when Claude Code waits and the window is unfocused | `true` |
| `observe-new-tabs` | `true` / `false` — new tabs start observable by `haetty screen` / `haetty events` ([Observing a tab](#observing-a-tab-read-only)) | `false` |
| `observe-workers` | `true` / `false` — worker tabs ("New task", `haetty task new`) start observable, so a coordinating session can read them with `haetty screen` and `haetty wait event` | `false` |
| `token-status` | `true` / `false` — the sidebar shows the tokens of the active tab and of each worker, read from the Claude Code transcripts ([`haetty tokens`](docs/tokens/README.md)) | `false` |
| `clear-hint` | a percentage, 0 for off: a worker tab shows a dim `/clear` once its context has passed that share of `context-window`. A hint only: nothing is sent ([Orchestrator](#orchestrator-tasks-and-workers)) | `60` |
| `context-window` | the context window of the workers' model, in tokens, for `clear-hint` (at least 1000) | `200000` |
| `saving-mode` | `true` / `false` — saving mode: Claude Code sessions haetty starts get `BASH_MAX_OUTPUT_LENGTH=12000` and `MAX_MCP_OUTPUT_TOKENS=12000`, the official limits on Bash output read back and on MCP tool output ([the values and sources](docs/tokens/README.md#saving-mode)); the status row shows a dim `◆ saving` | `false` |
| `mac-keys` | `command` / `control` — which shortcuts haetty has on macOS: `command` the Mac's (⌘T, ⌘W, ⌘C, ⌘V …), `control` those of Linux and Windows (Ctrl+Shift+T …); see [Command keys on macOS](#command-keys-on-macos); `keybind` lines apply on top of either. Nothing changes on Linux and Windows | `command` |
| `keybind` | `CHORD=ACTION` or `CHORD=unbind` (file only, may repeat) | see [Tabs and keys](#tabs-and-keys) |
| `theme` | a built-in theme, a theme file's name in the themes folder, or a path (see [Themes](#themes)) | `IBM 5153 CGA` |
| `palette` | `N=COLOR`, N 0–15 (may repeat) — on top of the theme | the theme's |
| `minimum-contrast` | 1–21, as in Ghostty: text whose WCAG contrast with its background is lower turns white (dark background) or black (light) | `1` (off) |
| `background`, `foreground`, `cursor-color`, `cursor-text`, `selection-background`, `selection-foreground` | a colour (`#rrggbb`, `rrggbb`, an X11 name) — on top of the theme | the theme's |
| `font-family` | a font family installed on the system (`--font` on the command line); a missing one falls back to the default | IBM Plex Mono when installed, else a monospaced font of the system (Linux: DejaVu Sans Mono, Noto Sans Mono, …; Windows: Cascadia Mono, Consolas, …) |
| `font-size` | points, 4–96 | `11` |
| `update-check` | `true` / `false` — ask the release server for a newer version 30 s after the window opens and then once a day; nothing else is sent ([Updates](#updates)) | `true` |
| `update-channel` | `stable` (the only channel for now) | `stable` |
| `update-url` | an `https://` folder holding `manifest.json`, its `.minisig` and the assets (your own server, a test); empty: the GitHub repository | the GitHub repository's latest release |
| `update-keep` | how many older versions an update keeps besides the active one and the one to roll back to (1–10) | `2` |
<!-- config-table:end -->

### Themes

Themes use Ghostty's theme file format, so Ghostty theme files work as
they are:

```text
palette = 0=#141414
palette = 1=#d03333
…
background = #141414
foreground = #cecece
cursor-color = #cecece
cursor-text = #141414
selection-background = #4e4e4e
selection-foreground = #141414
```

- Built in: `IBM 5153 CGA` (the default) and `IBM 5153 CGA (Black)` — the
  IBM 5153 colour monitor's CGA colours, colour 3 ("yellow") is brown as on
  the real monitor; sources and licence in
  [Third-party components](#third-party-components) — and `haetty classic`
  (haetty's colours before themes: `theme = haetty classic`).
- haetty's own rows follow the theme: greys mixed from its background and
  foreground; the "waiting" mark and usage ≥ 80 % in colour 3, the "asks
  you" mark and usage ≥ 95 % in colour 9.
- Your own: put the file into the themes folder — Linux
  `~/.config/haetty/themes/` (`$XDG_CONFIG_HOME/haetty/themes/`), Windows
  `%APPDATA%\haetty\themes\` — and use its file name: `theme = My Theme`.
  A file there wins over a built-in theme of the same name (a
  `HAETTY_INSTANCE=dev` build reads `haetty-dev/themes/` instead, like its
  config file). A value with
  `/` or `\` is a path (relative to the config folder).
- Colour keys in the config file apply after the theme, wherever they
  stand: `theme = IBM 5153 CGA` plus `palette = 4=#3a3aff` changes only
  blue. Keys a theme file leaves out keep `haetty classic`'s values.
- Selected text keeps its own colour when that is easier to read on the
  selection background than the theme's `selection-foreground` (WCAG
  contrast; details in `assets/themes/README.md`).
- Only colours 0–15 are themed; 16–255 stay xterm's colour cube and grey
  ramp. Programs asking for the colours (OSC 4, 10, 11, 12) get the theme's
  values.
- `minimum-contrast = 3` (or 4.5) keeps dim colours readable: with IBM
  5153 CGA, blue (1.85:1 on its background) and bright black (2.21:1) are
  hard to read; at 3 they — and colour 0 — turn white, at 4.5 also red,
  magenta and bright blue. It changes only what programs draw; haetty's
  own rows (tab bar, status row, panel, palette, hints) keep their
  colours. The table and frame dumps are in
  `assets/themes/README.md` and `docs/theme/`.
- **Claude Code in the theme's colours:** Claude Code's own themes use
  fixed 24-bit colours, which no terminal theme changes. To have Claude
  Code's screen use the theme's palette too, choose its ANSI theme once:
  in Claude Code type `/theme` and pick **Dark mode (ANSI colors only)**
  (it is saved as `"theme": "dark-ansi"` in `~/.claude/settings.json`).
  Checked with Claude Code 2.1.318: with its default dark theme its start
  screen and `/theme` preview use only 24-bit colours (`38;2`/`48;2`, 63
  times, no palette numbers); with "Dark mode (ANSI colors only)" the same
  screens use only palette numbers (`37`, `91`–`96`, `40`; 40 times) and no
  24-bit colour — so IBM 5153 CGA's colours appear in Claude Code itself.
- Changing the theme while haetty runs: edit the config file (`theme =`,
  colour keys, `minimum-contrast`) and switch back to the haetty window —
  it rereads the file when it gets focus and the file changed — or choose
  "Reload config" in the palette (Ctrl+Shift+P). Every open tab, and any
  tab haetty reattaches later, takes the new colours at once; other
  settings still need a restart.
- **Claude Code keeps its own look until it restarts.** It decides on its
  light or dark appearance when it starts (from the terminal background
  with its "Auto" theme, else from its `/theme` setting), so changing the
  haetty theme under a running Claude Code does not switch Claude Code's
  own theme — after going from a dark to a light theme (or back), restart
  Claude Code or pick its theme again. With "Dark mode (ANSI colors
  only)" its colours are palette numbers and follow the change at once.

### Tab sets

A tab set is a file `tabs/<NAME>.tsv` in the state directory (Linux
`$XDG_STATE_HOME/haetty`, default `~/.local/state/haetty`; Windows
`%LOCALAPPDATA%\haetty`). Per tab it stores the name, folder, program,
arguments, Claude Code session id, whether it was active, its pane and
a width set by hand (empty: automatic); never environment variables. A
haetty before this one reads such a file and ignores the width, but drops
it when it saves the set again.

| Set | Written | Opened |
|---|---|---|
| `last` | whenever the open tabs, or a window's place and size, change | — |
| `previous` | at start, from `last` | automatically at start; palette "Open the previous run's tabs" |
| `saved` | palette "Save tabs" (every open window) | palette "Open saved tabs" |
| `closed` | a tab closed on purpose (newest first, 20 at most) | palette "Reopen a closed tab" (one at a time) |

- At start, haetty first takes back the daemon's running sessions that no
  window shows, then `last` becomes `previous` and only its tabs that the
  daemon does not have are reopened (Claude Code tabs are matched by
  conversation, other tabs by program, arguments and folder).
  `restore-tabs = false` (or `--restore-tabs false`) turns reopening off.
- Tabs whose folder no longer exists are skipped (logged). A Claude Code
  conversation that is running in any tab or window is never opened (or
  resumed) a second time.
- A reopened tab is a new session: the program it had is started again, whatever `new-tab-program` says now. For
  Claude Code tabs see [Resume](#resume).
- A renamed tab keeps its name in tab sets; automatic names are worked out
  again.
- Palette "Detach tab" takes the active tab out of the window and leaves
  its program running; "Attach detached sessions" brings it back (also in
  another window). Closing the window instead ends its tabs, except those
  another window also shows: they keep running there.

**Several windows.** Each window ("Move tab to new window",
`haetty handoff --to new-window` while a window is open, or `haetty` started
while a window is open) has an id (`w1`, `w2`, ...) and keeps its own tabs, split and place in the set:
`tabs/last/w1.tsv`, `w2.tsv`, ... and `tabs/last/windows.tsv` (position from
the monitor's top-left, size in cells and pixels, monitor, scale, maximized).
`tabs/last.tsv` stays the first window's tabs plus a `#windows w1,w2` line, so
an older haetty opens that window, and `rm tabs/last.tsv` still forgets the
set.

- The first `haetty` started while none of its windows runs brings back every
  window of the set with its tabs; a `haetty` started while windows run opens
  one more window with a new tab (or takes back a window of the set that
  crashed, lost its daemon or was restarted by an update).
- A window `haetty handoff --to new-window` opens while no window runs shows
  only that session and stays outside the set, so the next start still brings
  back your windows.
- A window you close while others stay open is not brought back at the next
  start (its tabs go to "Reopen a closed tab"); windows closed within 5 s of
  each other (closing them all, logging out) all come back.
- Position, monitor and maximized are restored on X11 and Windows. A missing
  monitor puts the window on the primary one, moved and shrunk to fit; on a
  monitor of another scale the window gets its grid in cells rather than its
  pixels. `--cols`/`--rows` win over the saved size. On Wayland only the size
  in cells and the maximized state come back: the compositor places the window.
- "Save tabs" with several windows open saves all of them; opening such a set
  opens its first window's tabs in this window and each other window as a new
  window.

### Claude Code integration

**tmux started by your shell.** If your shell starts tmux on its own (an
`exec tmux` in `~/.bashrc` / `~/.zshrc`), Claude Code in a haetty tab runs
inside tmux and loses what haetty gives it: it sees `TMUX` and lowers its
colours to 256, and tmux does not support synchronized output (checked with
tmux 3.4: haetty answers the mode-2026 query, inside tmux it gets no answer),
so Claude Code's redraws can flicker. tmux also replaces `TERM_PROGRAM` with
`tmux` inside, so test it before tmux starts — skip tmux in haetty:

```sh
# ~/.bashrc or ~/.zshrc
if [ -z "$TMUX" ] && [ "$TERM_PROGRAM" != haetty ] && command -v tmux >/dev/null; then
  exec tmux new-session -A -s main
fi
```

Applies to tabs whose program is `claude` (`claude.exe`, `claude.cmd`) while
`claude-integration` is on (default). `claude-integration = false` (or
`--claude-integration false`) turns it off: Claude Code then runs exactly
as in any terminal.

**What is injected.** The daemon adds `--settings <file>` to the command
line, pointing to a per-session file in a private runtime directory (mode
0600; Windows `%LOCALAPPDATA%\haetty\run`), removed when the session ends.
The file contains only `hooks` and `statusLine`: haetty does not change
Claude Code's permission mode (no `--dangerously-skip-permissions`, no
`defaultMode`, no allow/ask/deny rules) or any other behaviour — your own
settings (`~/.claude/settings.json`, project and local settings, managed
policy, command-line flags) apply exactly as in any other terminal — and it
never touches those files. The hooks only report: they print nothing and
never answer a permission prompt. If you pass your own `--settings` (file or inline
JSON), it is merged into that file: your hooks are kept after haetty's, your
other keys are kept, and your `statusLine` is dropped with a log warning
(haetty's status row uses it). The hooks run `haetty hook EVENT` directly
(no shell); the status line runs `haetty statusline` through Claude Code's
shell. Both forward the JSON to the daemon and print nothing.

**Side effect.** Claude Code documents that with a custom status line it
hides most of its footer hints ("esc to interrupt", "? for shortcuts").
haetty's status row shows "esc to interrupt" itself while Claude Code
works. `haetty statusline` prints nothing, so Claude Code draws no status
line of its own.

**Attention marks.** On the tab bar, on tabs other than the active one:

| Mark | Meaning | Goes away |
|---|---|---|
| `●` (theme colour 3: brown in IBM 5153 CGA, amber in others) | Claude Code stopped or is idle, waiting for you | when you select the tab, or focus the window on it |
| `?` (theme colour 9: red) | a permission prompt or a question | only when Claude Code moves on (a prompt is sent, the tool runs or is denied, it stops), not by looking |

**Status row.** The bottom row of a Claude Code tab, reserved from the
start so that Claude Code is not reflowed when the first report arrives (it
stays blank until Claude Code reports something; the window adds that row,
so `--rows N` still gives Claude Code N rows). Shell tabs have no status row
and use the whole height; every tab keeps its size when you switch tabs:

```text
ctx  42%  5h  12%  7d  30%  $  1.23  3 files changed · Ctrl+Shift+D
```

Context use, 5-hour and 7-day limits, cost and files changed, in greys;
colour 3 (brown/amber) from 80 %, colour 9 (red) from 95 %. "esc to interrupt" appears at the right
while Claude Code works.

**The git strip (`git-strip = auto`, off by default).** A strip on the left of the window shows the git log's graph of
the active tab's repository: 12 columns of graph (`●` a commit, `○` a merge, HEAD's in the normal grey, lanes past the
width cut with `…`), or 20 to 60 columns with the short id, the subject and the refs. Ctrl+Shift+B shows or hides it,
Ctrl+Shift+[ selects the narrow width and Ctrl+Shift+] the wide one, a drag of its line sets the width (only an outline
moves; one resize on release); your choice is kept. It shows only while the chat keeps 80 columns (two panes side by side:
161) and the sidebar is docked or hidden by you, so from 134 window columns with the sidebar and 92 without; the diff
dock has the room first. It never resizes a terminal by itself: a commit, a new branch or tab output changes what it
shows, not its size. It reads `git log` (read only, no network) when it appears, on a tab or pane focus change, when
the tab's folder changes, when a Claude Code turn ends, on window focus and at most once in 10 seconds, never while
hidden. A click on a commit row opens the Git screen on that repository. Overlays (the diff, the Git screen, Fleet and
the others) cover the chat area only: the strip stays beside them.

**The sidebar panel (`sidebar-panel = on`, off by default).** The bottom of the docked sidebar becomes a panel under a
dim `├───` split row: `sidebar-panel-rows` rows (14 by default, title row included, at least 5), the rest is the sidebar
as before. It shows one view at a time: **Workflow** (a goal line and the steps of the active tab's task list, to-do
list or Workflow phases, with `✓ ● ✗ ○ –`, `after 2` / `blocked by 3` notes and `└` for a step that depends on the one
above it; a running Workflow's phases get their status from its journal while the view is open) or **To-do** (Claude
Code's own list, flat, `[x]`, `●`, `[ ]`, with `2 of 6` in the title). Agents are never steps: they stay in the Agents
section, and with the sidebar focused (Ctrl+Shift+E) a selected step that has an agent draws that agent's line in the
strong grey and the other way round (an inferred link, equal titles, only when no exact link exists). Ctrl+Shift+J goes
to the next view (the palette lists them by title; more views are registered with `panel-view.NAME.*` and
`panel-view-order` in your own config file, never from anywhere else), Ctrl+Shift+H folds it to its title row or opens
it again in every tab, a click on the title does the same, `+` and `-` with the sidebar focused change the height and a
drag of the split row moves an outline and resizes once on release; ↑/↓ reach the panel's lines after the sidebar's.
Under `auto` (the default; the palette's "fold when empty" returns to it) a tab's first frame decides once whether its
panel is folded (nothing to show) or open; a workflow that appears later changes only the folded title row's text
(`▸ Workflow  5 steps`), never the fold. A tab switch shows the other tab's decision; nothing else folds, opens,
resizes or switches the panel, and it never resizes a terminal. In a window too short for the sidebar and the panel the
panel gives up rows first (down to 5, then it folds to its title). Local tabs only: a remote tab says
`remote: not shown`. It reads the tab's transcript on a thread (only the new bytes, when the tab's Claude Code state
changes, on a tab switch and on window focus; never on a timer) and a Workflow's journal while the Workflow view is open;
nothing of it is logged.

**The sidebar (Ctrl+Shift+S).** From `sidebar-min-cols` (121) window columns on, a column of `sidebar-width` (42) on
the right, for every tab, from the moment a tab opens: switching tabs or anything Claude Code does never resizes a
terminal; only resizing the window or Ctrl+Shift+S (hide/show) does. `sidebar = hide` starts a window without it. You
can choose the tabs that have it: by program with `sidebar-on-claude`, `-agy`, `-opencode`, `-codex`, `-grok` and
`-shell` (looked at when you switch to the tab, not when a program starts in it), and one by one with
`sidebar-key = tab`, where Ctrl+Shift+S changes only the tab you are in, also after a restart. In a tab whose program
you turned off, Ctrl+Shift+S shows it for that tab. A narrower window: Ctrl+Shift+S shows it over the
terminal (↑/↓ choose a row, Enter opens it, ←/→ fold a section, Esc closes); the terminal keeps its size. Docked, the
same keys work after Ctrl+Shift+E: a `›` marks the chosen row, Enter does what a click does (a file's diff, an agent's
record, a worker's tab), and Esc, Ctrl+Shift+E again or a click in the terminal gives the keyboard back; until then
nothing you type reaches the program. While it is
docked a Claude Code tab has no status row (the sidebar shows all of it). Sections (the settings' Sidebar group turns
each on or off; a click on a title folds it):

- **Lead**: session name, model · effort, context of size, limits with reset times (UTC), cost (an API estimate with
  subscription limits), lines, prompt cache, tokens (`token-status`).
- **Agents**: `3 running · 2 done`; one line per subagent — `●` running, `◌` in the background, `✓` done, `✗` failed or
  blocked, `?` (colour 9) waiting for your answer; its type, short model, the tool it runs and its target (or the
  task's description), elapsed time; finished: its STATUS word or its tool calls. Nested agents under their parent
  (`└`), `wt` for a worktree, `fork` for a fork. Running first, the last 6 finished, `+ N earlier`. A click (or Enter)
  opens the agent's **record** over the terminal: the prompt's first line, tool calls with times, errors, tokens, the
  last message (read from Claude Code's transcript of that agent; Esc closes, `r` reads again).
- **Files**: the files changed in the conversation with `+A -R` (a shell tab: git changes against HEAD); a click opens
  the file's diff against HEAD.
- **Workers**: the orchestrator's tasks and the agents running in each worker tab; a click goes to the tab.
- **Log**: the tab's recent events (agents starting and ending, edits, permission questions, turn ends, compaction).
- Footer: folder:branch and the last update.

Greys only, except a waiting agent's `?` and limits at 80 % / 95 %. Width and the folded sections are kept in `ui` in
the state directory (the old status panel's keys there are no longer read).

**All agents (Ctrl+Shift+A).** Every tab's agents in one list in the palette: the tabs waiting for you first, the one
that waited longest at the top, then the others; Enter goes to that tab. `haetty agents [--json] [SESSION]` prints
the same table for observable tabs (palette "Observing: allow or stop for this tab").

**Sessions (Ctrl+Shift+O).** Every Claude Code conversation, read from Claude Code's transcripts
(`~/.claude/projects`, or `CLAUDE_CONFIG_DIR`), over the terminal: grouped by the folder it started in, newest first,
with its name, branch, last activity, state (`open`, `detached`, `closed`, `integration off`), model, tokens and
subagents. Also from the palette ("Sessions") and a click on the sidebar's top line. Enter goes to its tab, or
continues it in a new tab with `claude --resume ID` (the closed tab's claude and arguments when haetty kept them, else
`worker-command`); a conversation is never continued in two tabs. `f` forks it (`--resume ID --fork-session`: a new
conversation with the same history), `d` shows its last file change in the diff overlay, `r` names it, `p` pins it,
`h` hides it (`.` shows hidden ones), → shows its subagents, `/` filters. Names, pins and hidden ones are kept in
haetty's state folder (`conversation-marks.tsv`), never in Claude Code's files; the transcripts are only read, and an
index of them (`conversations.idx`) lets the list open at once. No message is shown: a conversation without a title
is named by the start of its first prompt. `haetty sessions [--json]` prints the same list; a conversation open in a
tab that does not allow observing shows only its id and state.

**Processes (Ctrl+Shift+K, the palette's "Processes", or the sidebar's `processes` line).** The processes of the active
tab's session: its program's tree and, on Linux, the user's own processes that carry the session's
`HAETTY_SESSION_ID` and left the tree (marked `left`), each with its pid, cpu, memory and, for the window of the machine
you control, its command line cut to the width. The session's own program is marked `top` and is never ended here. The
daemon of the tab's machine reads them once a second while the screen is open and never otherwise; command lines go
into no log. `x` ends the selected process as your own key: TERM first, the line says so, and `x` again within 5 s sends
KILL (Windows ends it at once with TerminateProcess); the daemon's refusal is shown on the same line. The last line says
that processes that cleared their environment and left the session are not listed. `haetty ps` prints the same list.

**Fleet (Ctrl+Shift+F or the palette's "Fleet").** One screen for every machine: this one, each host with
`ssh-host.NAME.daemon = yes`, and the SSH tabs of hosts without the daemon. The top line, "Waiting for you", names the
machine and the tab of whatever asks a question, has an ask addressed to you or needs review; Enter goes there, `w`
moves to the next. Below it each machine has a heading (`connected`, or `as of HH:MM UTC` and its last list when it is
not connected) and one row for each session or worker with its state, title and, once read, its process count. `s`
shows a row's summary, `z` folds a machine. It reads only while open (every 2 s, one question at a time for each
machine, at most 200 rows for each), never opens a connection and answers nothing. `haetty fleet [--json]` and the MCP
tool `fleet` give the same rows, observable tabs only and no command lines; machines other than this one come from the
last list the window got, with `as_of`.

**Git (palette "Git").** The git repositories of your open tabs, of tasks and their worktrees, and of the folders
the `git-repos` setting names, on one screen: each with its branch, how far it is ahead (`↑`) or behind (`↓`) its
upstream, and its changed and untracked files; a worktree under its repository. The right side shows the selected
repository's newest 200 commits. Enter goes to the log, Enter on a commit shows its diff, `d` the working tree's
diff, `t` opens a new tab in the repository, `f` opens a new tab there that runs `git fetch --all --prune` (any login
prompt is git's own, in that tab), `r` reads again, Esc goes back or closes. The log draws the commit graph. `c` shows
the repository's changes, staged and not staged: Space stages or unstages a file, `+`/`-` all of them, Enter shows a
file's diff where `]`/`[` pick a hunk and `s`/`u` stage or unstage it, `c` commits with a one-line message and `a`
amends the last commit. `b` lists the branches (Enter switches, `n` new, `m` rename, `D` delete a merged one) and `w`
the worktrees (Enter lists one, `t` opens a tab, `n` adds one for a new branch beside the repository, `D` removes one
without changes). `p` and `P` open a tab that pulls (`--ff-only`) or pushes the current branch (a branch without an
upstream asks `y` first); in the branches column `M` merges and `R` rebases, after `y`. A conflict lists its files
(`x`); Enter shows ours and theirs side by side, `o`/`t` take a side, `b` shows the base, `a` marks the file resolved, `e` opens
your editor in a tab, `C` continues and `A` aborts. `H` lists the open pull requests (GitHub) or merge requests (GitLab)
of the repository, or its issues (`i`), through the `gh` or `glab` you have installed and are logged in to (haetty never
reads their configuration or login, and runs no `auth` command): Enter opens one in the browser, `C` checks it out into a
branch `hub-pr-N` or `hub-mr-N` after `y` (not while the repository has changes), `n` opens a tab that runs `gh pr
create` or `glab mr create`, `s` goes to the next hub remote and `r` reads again; it is read only when you press
one of these. Hosts other than github.com and gitlab.com are named in `git-github-hosts` and `git-gitlab-hosts`. It uses the
`git` you have installed and asks for no login; a login for a pull or push is git's own, in its tab; nothing is forced
or discarded.
A host you are already connected to with `ssh-host.NAME.daemon = yes` shows under its name the repositories listed
on that machine (its own `git-repos` and `mcp-task-repos`, its tasks and live sessions), read only: log, changes,
branches, worktrees and the working tree's diff through its daemon (haetty 0.13 there, protocol 34); `f`, `p` and `t`
open a tab on that machine in the repository. With the link down the rows stay dimmed with `as of`.

**Connections (palette "Connections").** What Claude Code has connected for the active tab's project, read from its
own files and never written: the MCP servers by scope (local, project, user) with their transport, the numbers of
skills, commands, subagents and plugins, and the hook events by name. A server's state is "unknown" until checked.
Every row shows Claude Code's own command on the last line and Enter runs it in a new tab of the project's folder:
`claude mcp get NAME`, `claude mcp list` ("Check every server's state"), `claude mcp remove NAME --scope S` (`x` on a
server first), haetty's own registration; "Add a server…" types `claude mcp add --scope local ` in a new shell tab (on Linux, if zsh shows no prompt within 5 s, nothing is typed and the status row shows the command)
for you to finish. The sidebar's Tools section shows the servers and opens the screen.

**haetty as an MCP server.** `haetty mcp` is a read-only MCP server for Claude Code and other tools (sessions, screen,
events, wait, workers, agents, processes, fleet, run_log), over the tabs that allow observing only. `haetty mcp install` shows and runs
`claude mcp add --scope user haetty -- <haetty> mcp` after Enter (`uninstall` removes it). Details, the event log's
format and what an HTTPS-only tool would need: [docs/CONNECT.md](docs/CONNECT.md).

**`claude` typed in a shell tab.** Every tab haetty opens has a folder of haetty's own first on its `PATH` (`bin` in
the instance's runtime folder) holding `claude`: on Linux a link to haetty; on Windows `claude.exe`, a hard link (or,
where the volume has none, a copy) of `haetty-headless.exe`, which acts by its file name, so `haetty-headless.exe` must
lie beside `haetty.exe` (a release zip has both; without it there is no proxy and the sidebar of a shell tab says
"claude: haetty-headless.exe is missing"). The folder also holds `haetty` (Linux: a link; Windows: `haetty.exe`, the
same console program, which runs the window's `haetty.exe` and passes its output, exit code and Ctrl+C), so `haetty`
typed in a tab is the build that runs the tab. When you type
`claude` in a shell tab, haetty takes that folder off `PATH` again, finds your real `claude` and runs it with your
arguments unchanged plus one `--settings` — the same observing hooks and status line a Claude Code tab gets (merged
with a `--settings` you gave), nothing else: no permissions, no model, no other setting. The tab then counts as a
Claude Code tab (marks, the sidebar, the permission mark and input hold) until that `claude` ends, without any
resize. Not injected (your arguments pass as they are): `claude-integration = false`, `-p`/`--print`, `--bg`,
`--version`, `--help`, output that is not a terminal (pipes, scripts), a `claude` started inside a `claude`, and
subcommands that are not a conversation (`claude mcp`, `update`, `doctor`, `install`, `auth`, `plugin`, …).

**Shell integration (`shell-integration = auto`; on Windows Git Bash only).** On Windows a Git Bash tab gets the bash
hook below (with the folder in Git Bash's own `/c/…` form, `HAETTY_PROXY_DIR_POSIX`); cmd and PowerShell get none: they
have no way to run haetty's code after your profile without changing the tab's command line or your profile (cmd's
AutoRun is a registry setting). There haetty's folder is first on `PATH` when the shell starts, and stays first unless
your profile puts the folder of the real `claude` before it. Your `.zshrc` or `.bashrc` may put `~/.local/bin` (where
the real `claude` lives) before haetty's folder. So a zsh or bash tab that haetty starts without arguments gets one
prompt hook: before each prompt it puts haetty's folder back at the front of `PATH` (once, never twice) if something
moved it. zsh: haetty points `ZDOTDIR` at a folder in its runtime folder whose `.zshenv` gives `ZDOTDIR` back (your
own value, or none), reads your `.zshenv` and adds the hook; zsh then reads your `.zprofile`, `.zshrc` and `.zlogin`
in its own order. bash: the hook is an exported function named first in `PROMPT_COMMAND` (it keeps `$?` for your
prompt). haetty never reads or changes your files; zsh and bash read them as always (zsh to the first prompt: +0.2 ms
measured). Not done: a shell command with arguments, other shells (fish …), a shell inside `ssh`, `exec zsh` or a
nested shell (they inherit `PATH` but not the hook), a `.zshrc` that empties `precmd_functions`, a `.bashrc` that
sets `PROMPT_COMMAND` without keeping the old value, and a `ZDOTDIR` set in `/etc/zsh/zshenv`. Then, as with an
absolute path or an alias, that `claude` runs without the integration and the sidebar says "claude is running without
haetty's integration", with the likely reason below it: "PATH, an absolute path or an alias", or "claude-integration is off" when that setting is off (on Linux when that `claude` is the program in front; on Windows when any `claude` runs under the tab's shell, in the foreground or not, never haetty's own proxy or what it started; it is not seen in another console window, in `wsl.exe` or over `ssh`, nor when the process between it and the shell has ended). On Linux the window also tells that case from two others by the foreground `claude`'s command line: one that starts with haetty's own `--settings` file is integrated and waits for its first report, so it gets no line; a command the proxy leaves without haetty's settings on purpose (`remote-control`, `mcp`, `update`, `-p` and the rest of the proxy's list) gets one dim note, "claude <command>: haetty's integration is left out for this command", and the tab keeps a shell tab's look. On Windows those two get no line when they went through haetty's proxy, which the window never looks into; a `claude -p` or `claude mcp` started past the proxy (by an absolute path) is outside it there and gets the reason line, where Linux shows the dim note. A tab haetty makes without the integration on purpose (the command tabs of the Connections, Git and Hosts screens) says nothing about a claude in it and keeps its shell look, on both systems; the shell that "Add a server" opens is not one of them but an ordinary shell tab. A tab set keeps an ordinary shell tab's conversation: when haetty starts again it opens the shell and runs
`claude <its arguments> --resume <id>` in it (`restore-claude = shell`: the shell only). The arguments are the ones
`claude` was started with (`--model`, `--permission-mode`, `--add-dir`, …) without its first prompt, its resume,
continue and session-id requests, `--settings` (injected again and merged as always) and values that look like keys
or tokens; the same goes for "Reopen a closed tab" and the restart after an update, and `restore-claude-args = none`
gives `claude --resume <id>` only. haetty does not choose a permission mode: it gives back what you started that
conversation with (a mode changed with Shift+Tab later is not kept); when that turns permission checks off, the
sidebar's first row says `bypass permissions` in the dim colour. To start `claude` with the same arguments every time,
use a shell alias or Claude Code's own `permissions.defaultMode`. Tab sets are plain text files of mode 0600 in the
state folder (`tabs/*.tsv`); those arguments are in them. To turn the proxy off:
`claude-integration = false`. `claude` inside `ssh` is not seen.

**Diff overlay (Ctrl+Shift+D, or a file in the sidebar).** Drawn over the terminal area, beside the sidebar when it is
docked; the program is not resized and keeps running, and closing it leaves the screen exactly as it was. Open it with
Ctrl+Shift+D (the last edit), a click on a file in the sidebar's Files (Enter on it in the sidebar over a narrow
window), or the palette; with `diff-after-edit = true` an edit by Claude Code in the active tab opens it on that file
(off by default; never over the palette or the settings panel, and not in a turn that asked for a permission). The
header names the file from the tab's folder, its place in the list and the view (`2/3 src/lib.rs  +2 -2  vs HEAD
split`); the sidebar marks the shown file. Side by side when the overlay is at least `diff-split-cols` (100) columns
wide, else top and bottom (removed lines above the added ones); `diff-view = split | stacked` fixes it and `v` switches
until the overlay closes. Keys: `n`/`p` next and previous file (the conversation's changed files; in the last-edit view
another file shows against `HEAD`, since only the last edit has a snapshot), `]`/`[` next and previous hunk, j/k,
Space/b, g/G, the wheel; `m` or Tab the next view — last edit, that file against git `HEAD`, the whole working tree
against `HEAD` with untracked files (so changes made by Bash show too); `r` to read again; Esc or q (or Ctrl+Shift+D
again) to close. Keys go to the overlay while it is open; nothing reaches the program. The git views read at most 300
files, 2 MiB each and 16 MiB in all, within 3 s, and say what they left out. Files that look like credentials or keys
(`.ssh`, `.aws`, `.env*`, `*.pem`, `*.key`, `*token*`, `*secret*`, `.credentials.json`, …) are never read, and files
over 2 MiB or not UTF-8 are not copied; for those the diff overlay says why instead of showing a diff.

**Edit blocks side by side (`inline-diff = split`, the default).** Claude Code draws an edit inside the conversation
as red and green lines one above the other. When the program area is at least `inline-diff-min-cols` (110) columns
wide (a docked sidebar counted), haetty redraws such a block side by side in the same place: before on the left,
after on the right, line numbers on both sides, changed words in a deeper tint, a line wider than its half cut with
`…`, and a dim `⇄` at the right end of the block's header row. This is haetty redrawing its picture of the screen
only: Claude Code, what it does and what it prints do not change, the terminal's size and the bytes it gets stay the
same, and `haetty screen` and observers read Claude Code's own rows. A block is redrawn only when every visible row
matches one edit the hooks reported, line by line (the edit's `structuredPatch`, or while a permission question
waits, the file before the edit with the tool's input), or one that a Bash command made. The hooks do not carry those;
haetty takes them from the tab's own transcript file, where Claude Code writes them a moment later, so such a block can
change its shape a moment after it appears. For this, haetty uses only these edits of that file, skips files that look like they
hold secrets, and writes nothing of it to its log or to a file. Blocks in a remote tab whose edit came from Bash, and
edits Claude Code did not record, stay as drawn. Otherwise it shows as Claude Code drew it. If Claude Code
changes the shape of its blocks in a new version, the original shape shows until haetty follows. A click on `⇄`
turns that block back to Claude Code's shape; a click on the file's name in the header opens the diff overlay on
that file; a selection over the block copies the side the drag is on, whole lines without numbers. A new file and a
whole deleted file stay as they are. `inline-diff = unified` or the palette's "Toggle inline diff layout" turns it
off. Not on Windows yet (built, not checked).

**haetty as Claude Code's editor (`ide-integration = true`, off by default; Linux and Windows).** Claude Code can show its Edit
and Write proposals in an editor (as VS Code's extension does) over a local connection. With this setting haetty is
that editor for new Claude Code tabs and for `claude` started in a shell tab: when Claude Code asks whether to make an
edit, the diff overlay opens on the proposal (`proposed edit  src/app.rs  +3 -2`) while Claude Code's own question
stays in the terminal. `a` accepts, `d` rejects, Esc closes the overlay without an answer, and answering in the
terminal closes it; whichever answer comes first counts. Only keys pressed in haetty's window answer; `haetty run`,
scripts and observers cannot. haetty never writes the file: Claude Code does, as without the setting. Each tab gets
a server on `127.0.0.1` only, with a new random token, and a lock file in `~/.claude/ide/` (Windows
`%USERPROFILE%\.claude\ide\`; or `$CLAUDE_CONFIG_DIR/ide/`), readable by you only, that names no folder, so no other `claude` connects to it; both go when the tab closes.
Files that look like credentials, files over 2 MiB and files that are not UTF-8 are never shown: Claude Code's
question in the terminal answers those. **The protocol is unofficial** (not documented by Anthropic; checked with
Claude Code 2.1.329) and may break with any Claude Code release; if the connection fails nothing changes, and the
hook-based diff works as before. Turning it on changes the editing flow: the overlay opens by itself on every Edit or
Write proposal. On Windows built and its pieces tested, not yet run with a real Claude Code.

<a id="resume"></a>**Resume.** Tab sets store each Claude Code tab's
session id. A restored Claude Code tab gets `--resume ID` when Claude Code
still has that transcript (under `CLAUDE_CONFIG_DIR` or `~/.claude`),
replacing earlier `--resume` / `--continue` arguments; otherwise it starts
a new conversation.

**Notifications.** When the window is unfocused and a tab starts waiting or
asking: the taskbar flashes (Windows) or the urgency hint is set (X11), and
on Linux `notify-send` shows a notification when it is installed, and on Windows a balloon from a
notification-area (tray) icon appears. The icon exists only while the balloon does: it goes after 8 s, when the
window is focused again, and when haetty ends. The text names the tab and says that Claude Code is waiting or asks
something; never session content. `notifications = false` turns off the `notify-send` notification and the balloon;
the taskbar/urgency hint stays.

### Other agent programs (agy, OpenCode, Codex)

haetty can show what a tab running **agy** (Google's Antigravity CLI), **OpenCode** or **Codex** is doing, the way it
shows a Claude Code tab's turn: the tab bar gets the program's short name (`agy`, `oc`, `cx`) before the tab's name and
the usual `●` (waits for you: idle, done or error) or `?` (asks you) mark on the tabs that are not in front; the
sidebar's top has one line such as `codex · working · 2m 10s` (program, state, time in that state; see
[What the sidebar shows per program](#what-the-sidebar-shows-per-program)); `haetty fleet`, its
screen and the MCP `fleet` tool list the tab like a Claude Code session (asks = asks you, working = working, waits =
idle, done = done, error = blocked, with `program` in the JSON); and `haetty wait event SESSION --stop` or
`--permission` work for it. The states are `working`, `waits`, `asks`, `done` and `error`.

It is **off** by default. Turn it on with `programs = on` in the config file (or the settings panel; it applies to
tabs opened after the next start). haetty only reads, with one exception: a message from another session that you take in that
tab yourself is pasted into the program's input line, and you press Enter ("Take the waiting message"). It never answers
a permission question of another program, never sends a key, a paste or a prompt to it by itself, never relays a model, and never reads or moves a login, token or password. The
lines in the programs' own config files are yours to add by hand; haetty never writes or injects them. A tab that runs
Claude Code keeps Claude Code's own state, and the input hold (the held keys while Claude Code asks) is Claude Code's
alone: a program's state never holds, sends or answers anything. Notifications (the taskbar flash, `notify-send`) are
Claude Code's, plus one for agy: when an agy turn ends while the window is not focused, "agy is waiting for you".
Codex and OpenCode tabs give none.

#### What the sidebar shows per program

A tab running one of these programs gets the same sidebar: a header line (`codex · working · 2m 10s`: the program, the
state and how long it has been in it, drawn when the sidebar is drawn anyway, with no timer of its own), then a `model`
line, the last `commands` and `files` (newest first, at most five of each, cut to the width) and the Git branch and
changed files of the tab's folder. **A field with no data is not drawn**, not even its label. Where the data comes from
is each program's own hooks or output; haetty reads nothing else.

| Row | Claude | agy | Codex | OpenCode | Grok / Cursor |
|---|---|---|---|---|---|
| state and time | its own hooks and status line | OSC 7501 (agy 1.6.7), or hooks (`haetty program-hook agy`) | hooks (`haetty program-hook codex`) | OSC 7501 (and the optional event stream) | not shown: only recognised by the tab's program name (the colour mark) |
| model | yes (model and effort, from its status line) | `modelName` of every hook, or a `model` field that is a string; without one, `--model` of the tab's `agy`. When an execution mode is shown, the effort follows the model in brackets | `model` of every hook | no | no |
| mode | only `bypass permissions` | an execution mode from the hook (`mode`, `approvalMode`, `permissionMode`, `toolPermission`, `permission_mode`) or from `--mode` / `--dangerously-skip-permissions` of the tab's `agy` (with both on the command line, `dangerously-skip-permissions` is shown, whichever comes first); without one, the effort: the hook's `effort`, the tag at the end of `modelName` (`(High)`, `-medium`) or `--effort` of the tab's `agy` (`none`, `low`, `medium`, `high`, `xhigh`, `extra` or `max`; another word there is not shown) | `permission_mode` of every hook | no | no |
| commands | no (its Agents and Log sections show its work) | `CommandLine` (`commandLine`, `command`, `cmd`) in `toolCall.args` (or `tool_input`) of `run_command` and the shell tools (`bash`, `shell`, `local_shell`, `exec_command`; the tool is named by `toolCall.name` or `tool_name`), on `PreToolUse` and `PostToolUse`; `toolCall.id` (or `tool_use_id`) counts the two hooks of one call once | `tool_input.command` of the shell tool | no | no |
| files | yes (the files it edited, with their changes) | `Path`, `TargetFile`, `file_path`, `path`, `file`, `Paths[]`, `paths[]` in `toolCall.args` (or `tool_input`) of the file tools (`edit_file`, `write_file`, `read_file`, `view_file`, `multi_edit`, `replace_file_content`, `multi_replace_file_content`, `apply_patch`, `edit`, `write`, `multiedit`, `read`), and the file names in the headers of a patch body (`*** Add File:`, `*** Update File:`, `*** Delete File:`, `*** Move to:`) | paths of the edit tools and `apply_patch` | no | no |
| git | no (its Files section lists what it edited) | branch and changed files | branch and changed files | branch and changed files | branch and changed files |

OpenCode's model, mode and recent lines stay hidden because its event stream needs a password that haetty does not send.
The Git line is what haetty already reads for any tab's folder; it is the same line a plain shell tab shows.

The commands and file names are shown to you and nowhere else: they travel from haetty's background process to your
own windows only (never to an observer, a remote viewer, the MCP server or `haetty fleet`), are kept in memory, at most
five of each per session, and are dropped when the session ends or the state is cleared. They are never written to a
log or a file.

With `sidebar-fold-empty = on` (default `off`) the sidebar of a program tab that has none of these fields folds away, so
the terminal gets the width. It is decided only when you switch to the tab or a window opens, never by something that
happens in the tab you are in: a field that arrives later does not unfold it, and the next switch decides again.

The `Tools … connections` section of the sidebar (MCP servers and skills) reads Claude Code's own configuration folders,
so it is drawn only on Claude Code tabs and plain shells, not on an agy, OpenCode, Codex or Grok tab. On Windows an
agy that runs inside a PowerShell tab is known only once its state mark has arrived (`programs = on` and the hook).

A mark from hooks or from OpenCode's event stream ends when the program that set it is no longer running in that tab,
though the tab stays open (agy has no end hook, a killed Codex sends no SessionEnd, and OpenCode's stream may drop).
The daemon looks every two seconds, only while a tab has such a mark, at the names of the processes in that tab's own
process tree (`agy`, `codex`, `opencode`, with `.exe` on Windows) and clears the mark after two checks in a row that
find none. It reads no process environment, no command line and no file of the program. A mark from OSC 7501 has its
own clear and is not checked this way.

For an agy tab there is one more read: the arguments that the tab's own `agy` process was started with, once per run
of agy (at its first hook and again at `SessionStart`), for `--model`, `--effort`, `--mode` and
`--dangerously-skip-permissions` only. The processes of the tab are found by name first, and the arguments of that one
`agy` process are read; no other process's command line and no environment is read. The other words, a prompt given
on the command line included, are not kept, shown or logged.

#### agy

agy 1.6.7 reports its state itself, with the OSC 7501 line that haetty understands (`app=antigravity`), from its start
on: with `programs = on` a tab that runs agy shows `agy` and its state, and comes back on its conversation, with
nothing added to agy's config (seen on macOS, 2027-01-01). Idle is `waits`, working is `working`, a question is `asks`.
haetty takes the line only when an `agy` process runs in that tab on this computer, so an agy inside WSL or on another
machine is not shown, nor one started under another name. agy says "working" for about two
seconds when it starts, so a turn of less than five seconds gives no "agy is waiting for you" when the last report before
its end was this line, also when the hooks are set up. The
hooks below are needed only for an agy without that line, and for the model, the mode, and the last commands and files
in the sidebar.

agy has hooks, and `haetty program-hook agy` is the command they run (it is an observe-only reporter: it reads the
hook's JSON on standard input, prints `{}` on standard output as agy's hook contract expects, always exits 0, and
reports nothing to the daemon unless `programs = on`, the command runs inside a haetty tab and no Claude Code child
marker is set). Add this to **`<project>/.agents/hooks.json`** (one project;
start here) or to `~/.gemini/config/hooks.json` (your global file), merging it with what the file already has:

```json
{
  "haetty": {
    "SessionStart": [{ "type": "command", "command": "haetty program-hook agy" }],
    "PreInvocation": [{ "type": "command", "command": "haetty program-hook agy" }],
    "PostInvocation": [{ "type": "command", "command": "haetty program-hook agy" }],
    "PreToolUse": [{ "matcher": ".*", "hooks": [{ "type": "command", "command": "haetty program-hook agy" }] }],
    "PostToolUse": [{ "matcher": ".*", "hooks": [{ "type": "command", "command": "haetty program-hook agy" }] }],
    "Stop": [{ "type": "command", "command": "haetty program-hook agy" }]
  }
}
```

agy lists the hooks it loaded with `/hooks`. The command is found through `PATH`: on Windows agy runs it with
`cmd.exe`, so `haetty.exe` must be on `PATH` or the command must carry its absolute path (a path with spaces in double
quotes, the quotes written `\"` inside the JSON string). Without a `HAETTY_SESSION_ID` (agy started outside a haetty
tab) the command does nothing. agy's hook commands get the tab's environment: with Antigravity CLI 1.6.4 on Windows
(2026-12-28, hooks in a project's `.agents\hooks.json` with haetty's absolute path) the tab's `HAETTY_SESSION_ID` and
`HAETTY_INSTANCE` reached the hook commands and the tab showed `waits`, `working` and `done` for one turn. Not
looked at in that run: a turn with tools, a second turn, and what agy logs about a hook.

What shows: `SessionStart` is `waits`; `PreInvocation`, `PreToolUse`, `PostToolUse` and `PostInvocation` are `working`;
`Stop` is `error` when it carries a non-empty `error`, `done` when `fullyIdle` is true, and `working` otherwise (agy
continues by itself: `continuationActive`). **agy has no asking state through its hooks:** it has no hook for a permission question
(its status line knows one, but the status line also carries your account's email and quota, so haetty does not use
it), so only the OSC 7501 line can show `?` on an agy tab. With both, the last report wins: a
hook's `working` that arrives after the line's question takes the `?` away (whether agy sends them in that order is not
known). agy has no hook for
its end: the state goes when the tab's program exits.

What is never read: agy's transcript, conversations, settings and login files under `~/.gemini`, its status line, the
prompt, the file contents and the tool output in the hook's JSON. What is looked at there is the event's name, `error`,
`fullyIdle` and the fields the table under "What the sidebar shows per program" lists for agy: the model and effort
fields, the mode keys, the tool's name and call id, the command line of the shell tools, and the paths of the file
tools (a patch body is searched for its file headers only). Besides the hook, the arguments of the tab's own `agy`
process are read for the four flags named there. Commands and file names stay in memory for your own windows only and
are never written to a log or a file.

Two known limits of what an agy tab shows. A mode read from the command line stays shown while agy's hooks name no
mode: if you change the mode inside agy and its hooks do not carry one (whether they do is not known), the sidebar
keeps the mode agy was started with. And an agy that agy itself starts inside the tab (`agy -p ...`) reports into
the same tab: its start shows `waits`, and its arguments replace the ones read for the tab's own agy.

A tab that comes back continues agy's conversation (`programs = on`). When haetty opens a saved tab again (at the
start, after an update, "Reopen a closed tab", a tab set) and agy was running in it when it was saved, a tab whose
program is agy starts as `agy <its arguments> --continue`, and a shell tab in which you had started agy gets
`agy --continue` typed into the shell (`restore-claude = shell`: the shell only). The arguments are the ones the tab
was started with, without an earlier `-c` or `--continue`, `--new-project` and its first prompt (`-i`); the line
typed into a shell has none, so a restore never turns permission checks off. A conversation you named yourself
(`--conversation ID`, `-r ID`, `--resume ID`, the id of letters, digits, `-` and `_`) stays as you gave it and
nothing is added to it: that tab comes back on that conversation, also when haetty saw no agy in it. Write it
`--conversation ID` when two such tabs share a folder: haetty reads `-r` and `--resume` as Claude Code's words
when it pairs saved tabs with running sessions, and can take one of the two for the other after a window is
started again. An agy started for one prompt (`-p`) is started as
it was. haetty knows that agy ran in a tab through agy's OSC 7501 line or its hooks; with neither, a tab opens as
before, and so does a tab in which Codex or OpenCode also reported during that agy run (the hooks do not say which
started which). Known limits: agy's help calls `--continue` "the most recent conversation" and does not say whether
that is per folder, so two agy tabs of one folder continue the same conversation, and a tab may continue a
conversation started elsewhere after it; a tab set saved while agy ran, opened while that agy is still open, starts
a second agy on the same conversation; an agy that a script of yours started in a shell tab and that still runs
when the tab is saved gets `agy --continue` typed into that shell later; a tab you started as `agy -c` yourself
comes back as plain `agy` when haetty saw no agy in it at the save (the words that continue are haetty's to add
with `programs = on`); and a tab on another machine is not continued.

#### Codex

haetty reads Codex's hooks and shows the tab's state: working, asks, waits, done or error. It is observation only. haetty never answers a Codex `PermissionRequest`, never sends input to Codex and never reads Codex's login. The hook command prints nothing and always exits 0, so it cannot block or change anything Codex does.

Turn the setting `programs` on, then add this block to `~/.codex/hooks.json` yourself (haetty never writes it). On Windows the file is `%USERPROFILE%\.codex\hooks.json`:

```json
{
  "hooks": {
    "SessionStart": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "PreModelRequest": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "PostModelRequest": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "PreToolUse": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "PermissionRequest": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "PostToolUse": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "PreCompact": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "PostCompact": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "SubagentStart": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "SubagentStop": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "Stop": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 5}]}],
    "Interrupt": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "async": true, "timeout": 1}]}],
    "SessionEnd": [{"hooks": [{"type": "command", "command": "haetty program-hook codex", "timeout": 1}]}]
  }
}
```

- `SessionEnd` has no `async`: Codex always runs it synchronously, and it allows only 1 to 3 seconds (the same limit holds for `Interrupt`).
- Codex skips a hook it has not been told to trust. After adding or changing the block, start Codex and run `/hooks` to review and trust the new entries; until then no state shows. Hooks are on by default in Codex, so no feature flag is needed.
- On Windows, if `haetty` is not found by that name, add `"commandWindows"` to each handler with the full path, for example `"commandWindows": "\"C:\\Program Files\\haetty\\haetty.exe\" program-hook codex"`.
- Codex sends more than haetty uses: the prompt text, tool names and inputs, tool output, the last answer, the model and token counts. haetty takes the event name, the failed status of a model request, whether a subagent sent it, and for the sidebar the `model`, the `permission_mode`, the command of the shell tool and the paths of the edit tools. Those four go only to your own windows and are kept in memory (five commands and five files at most), never logged or written; the prompt, the tool output and the last answer are not looked at.
- The block runs every hook with `async: true`, so two hooks of one turn can reach haetty in either order. haetty therefore treats the `Stop` of a turn as final for that turn's `turn_id`: a tool or model event that arrives after it leaves `done` as it is, and a failed model request that arrives after it turns `done` into `error`. A hook that arrives late in a turn with no `turn_id` is applied as it comes.
- Codex has no hook for its own failures: haetty shows `error` when a model request failed during a turn and the turn then stopped. A killed Codex sends no `SessionEnd`; the mark clears when the tab's program exits.
- Hooks do not run with Codex's cloud orchestration.

#### OpenCode

OpenCode builds from December 2026 (its pull requests 71420 and 71421) report their state themselves, with the OSC 7501
line that haetty already understands (`app=opencode`), so there is nothing to add to OpenCode's config: turn
`programs = on` on and a tab that runs OpenCode shows `oc` and its state. That those builds send the line without being
asked, and which release carries them, is read from OpenCode's change log and not confirmed with a real OpenCode yet. The marks come from OpenCode's own record: idle is `waits`, working is `working`, a permission or a question is
`asks`, and `clear` or the end of the program takes the state away. haetty never answers the question and sends OpenCode
nothing. In a tab that runs Claude Code the record is ignored.

##### The event stream (optional)

An OpenCode build with that reporting already shows its state to haetty through OSC 7501: idle, working and "blocked" (a permission or a question) arrive with no setting on OpenCode's side. The event stream adds what that line does not carry: the end of a turn as `done` or `error` straight from the server, and an explicit "interrupted" that goes back to waiting.

To turn it on, add to your haetty config file (the daemon reads it every few seconds; `haetty daemon` must be running).
It does nothing while `programs` is off:

    programs = on
    opencode-events = on
    opencode-port = 49374

`opencode-port` is the port of OpenCode's local server (49374 on Linux and macOS, 28894 on Windows; `opencode service status` prints yours). haetty connects to `127.0.0.1` only, never to a name or to another address, sends one `GET /api/event` and reads. A tab gets the state only when exactly one tab runs a process named `opencode` in the folder the event names.

Limits you should know:

- OpenCode's server is password-protected, and haetty sends no password: it does not read OpenCode's files or `OPENCODE_PASSWORD`. When the server answers 401 haetty logs "OpenCode's server wants its password; haetty sends none" once and stops until the daemon starts again. Today the stream therefore works only on a server that does not ask (whether haetty may be given the password is your decision, still open).
- `done` and `error` badges in OpenCode's own OSC 7501 output need `"experimental": { "terminal-results": true }` in OpenCode's `cli.json`. Without it OpenCode sends only idle, working and blocked, and those come through OSC 7501 without the event stream.
- The events are volatile: those sent while haetty is not connected are lost, and the next one corrects the state.

#### Tab colour and tab names for these programs

`program-colour = off | dot | line` (default `off`, applied at once) puts a colour at the left of each tab that names
the program running there: orange Claude Code, blue agy, green Codex, violet OpenCode (candidate A, until you pick one), white Grok and Cursor's CLI. A
plain shell tab gets none. `dot` is a small dot before the tab number, `line` a 2 px bar at the tab's left edge that
takes no width. On a light theme (background luma 128 or more) the colours come from a second column of the same
table and Grok and Cursor are a dark grey, because white would not show. The colour names only the program, never its
state: `●` and `?` stay as they are, and a narrow tab keeps the colour before the name is cut. A program is known by
the tab's Claude Code state, by its program mark (`programs = on`), or by the file name of the tab's program (`agy`,
`opencode`, `codex`, `grok`, `cursor-agent`). Nothing is read from the program. All colours are in one table, the
`PROGRAM_COLOURS` constant in `crates/haetty-gui/src/programcolour.rs`.

A tab of one of these programs whose title is empty, a shell's path or the path of an `.exe` is named by the program
(`agy`, `opencode`, `codex`, `grok`); a title the program sets itself, a name you gave the tab and Claude Code's session
name stay. On Windows PowerShell shows its own path as the title, so an agy tab read `C:\WINDOWS\System3…`; any tab whose
title is the absolute path of an `.exe`, or `...\X.exe - Y`, now falls back to its program's name (`powershell`).
Two options of your own make the title say `agy` even without `programs = on`; haetty reads neither file:

- agy's own `title` setting in `~/.gemini/antigravity-cli/settings.json` runs a command whose output is the title
  (on Windows through `cmd /c`):

  ```json
  { "title": { "type": "command", "command": "echo agy" } }
  ```

- or a wrapper in your PowerShell `$PROFILE`, which sets the window title while agy runs and puts it back after:

  ```powershell
  function agy { $o = $Host.UI.RawUI.WindowTitle; $Host.UI.RawUI.WindowTitle = 'agy'; try { agy.exe @args } finally { $Host.UI.RawUI.WindowTitle = $o } }
  ```

Neither is tried on Windows yet.

### Orchestrator: tasks and workers

A *task* is one piece of work you hand to one Claude Code *worker*. haetty
gives the worker its own copy of the repository (a git worktree on a new
branch), starts Claude Code there in a new tab with the task as its first
prompt, and shows how the worker is doing. It does not split work, merge
results or answer questions for you (DESIGN.md §8).

**Before you start.** Open a tab whose folder is inside the repository you
want to work on, on the branch the work should start from. The worker runs
`worker-command` from the config file (default `claude`, i.e. the Claude
Code on your `PATH`); add arguments there if you always want them, e.g.
`worker-command = claude --model opus`. A program path with a space goes in
quotes, alone or with arguments:
`worker-command = "C:\Program Files\nodejs\claude.cmd" --model opus`. On
Windows a batch file (`claude.cmd`, what npm installs) gets the task's prompt
with a space for each line break, and starts in Windows' own folder when the
task's folder is a network path (`\\server\share\…`): `cmd.exe` takes none.
haetty adds no permission flags:
what the worker may do without asking is what your own Claude Code
settings say (`~/.claude/settings.json`, including bypass mode or not).

**1. Make a task.** Ctrl+Shift+P, type `new task`, Enter. Seven questions
follow, each ended with Enter (Esc cancels; Enter alone skips an optional one):

1. *Task title* — short; it names the tab and the branch, e.g.
   `Fix the CRLF parser`.
2. *Description* — one line with what "done" means, e.g. `Handle \r\n in
   parser.rs; add a test; cargo test must pass.` More can be sent later
   (step 4).
3. *Scope* — optional: what the worker may touch, e.g. `parser.rs only`; blank: the whole repository.
4. *Related files* — optional, comma-separated: where the worker starts, e.g. `src/parser.rs, tests/crlf.rs`.
5. *Model* — optional: passed to Claude Code as `--model`, e.g. `opus`; blank: Claude Code's default.
6. *Effort* — optional: passed as `--effort`, e.g. `high`; blank: Claude Code's default.
7. *Repository and base* — prefilled with the active tab's repository and
   its current branch, e.g. `/home/you/src/proj main`. Change the branch at
   the end of the line if needed.

haetty then:

- creates the branch `task/t1-fix-the-crlf-parser` from the base and a
  worktree for it **beside** the repository:
  `/home/you/src/proj-tasks/t1-fix-the-crlf-parser` (your repository's own
  folder and files are not touched). It refuses when that branch or folder
  already exists, the base is not a branch or commit, or the folder is not
  in a git repository — the hint at the bottom says which;
- opens a tab running the worker in that folder, with the task text as
  Claude Code's first prompt;
- asks the worker, in that prompt, to end its final message with a report
  (below).

Claude Code may first ask whether you trust the new folder, and in bypass
mode whether you accept it — **answer these yourself**; the task is
submitted only after that, by Claude Code itself. haetty never types into
these questions.

The answers make the briefing: the title, the scope, the related files and when the task is done. The worker's first prompt carries it, so the worker reads nothing outside its worktree to start (a Claude Code that blocks reads outside the working folders would otherwise stop at a permission question first). A copy is kept in haetty's own state folder, not in the repository; removing the task deletes it. A task's model and effort are passed to Claude Code as launch arguments only; no settings file changes.

When a worker's context has passed `clear-hint` percent of `context-window` tokens, its tab shows a dim `/clear`: use `/clear` at a task boundary, not in the middle of a change. haetty only shows the mark; it sends nothing.

**2. Watch the state.** The worker's tab name starts with a mark:

| Mark | State | Meaning |
|---|---|---|
| `…` | running | the worker is in a turn (between your/its prompt and its final message) |
| `✓` | verified | the final message's report says `STATUS: verified` **and** lists evidence |
| `✗` | blocked | the report says `STATUS: blocked` (it could not finish; `BLOCKERS` says why) |
| `◇` | needs review | the report says `needs_review`, or `verified` without any evidence |
| `–` | no report | no turn finished yet, or the last final message had no valid report |
| `◌` | background | the turn ended without a report while background work it started (a shell, an agent) still runs; Claude Code wakes the worker when it ends |

The state comes only from the latest turn's final message (Claude Code's
Stop hook); haetty never guesses. A red `?` on the tab is Claude Code's own
question mark, as in any Claude Code tab: it waits for you. The sidebar
has a **Workers** section: one line per task (mark, id, title, state, the
agents running in its tab; a click goes to the tab) and, for the active
worker, the first line of its `BLOCKERS` and `NEXT_ACTION`.

**The report** the worker is asked for, at the end of its final message:

```text
STATUS: verified
ARTIFACT: src/parser.rs, tests/crlf.rs (commit 3f2a1c0 on task/t1-fix-the-crlf-parser)
EVIDENCE: cargo test -> 41 passed; cargo clippy -> 0 warnings
BLOCKERS: none
NEXT_ACTION: review the branch and merge it into main
```

`STATUS` is exactly one of `verified`, `blocked`, `needs_review`. The full
report is in `haetty status --json` under `workers` (`state`, `status`,
`artifact`, `evidence`, `blockers`, `next_action`, the worktree, the
branch and the session). There `state` is the word of the table above
(`needs review`, `no report`, with a space) and `status` the report's own
keyword (`needs_review`); `haetty workers` (below) spells every state as one word.

**3. Look at the work.** In the worker tab, Ctrl+Shift+D shows its last
edit; `m` switches to that file against `HEAD` and to the whole working
tree. Or open a shell in the worktree folder (Ctrl+Shift+T in the worker
tab starts a tab there) and use git as usual.

**4. Send more instructions.** In the worker tab: Ctrl+Shift+P, `message
the worker`, type one line, Enter. It is sent as program input (one paste
and Enter) **only when the worker is ready**: it has finished a turn, it is
not working, and no question is waiting. Otherwise nothing is sent and the
hint says why (e.g. "the worker waits for your answer — the orchestrator
never answers"). You can always type into the worker tab yourself, as in
any Claude Code tab.

**5. Finish.** haetty merges nothing. Review the branch and merge it
yourself (e.g. `git merge task/t1-fix-the-crlf-parser` in your repository),
or leave it. To clean up: close the worker tab (Ctrl+Shift+W twice), then
Ctrl+Shift+P, `remove a task`, pick the task, Enter. haetty runs `git
worktree remove` **without** `--force`: a worktree with uncommitted or
untracked files is kept and the hint shows git's reason. The branch is never
deleted. While the worker tab is open, removing is refused.

**Safety boundary.** Everything the orchestrator sends to a worker is
marked as program input, never as yours. The daemon refuses program input
while Claude Code waits for a permission answer, and the orchestrator does
not even try until the worker has finished a turn and is idle. So the
orchestrator never answers a permission prompt, a folder-trust question or
any other dialog — those stay with you. It does not change Claude Code's
settings or trust records either.

**From a coordinating session.** A Claude Code session that splits work into tasks (a *coordinator*) uses three
commands instead of the palette:

- `haetty task new --title TEXT [--brief FILE|-] [--scope TEXT] [--related TEXT] [--model M] [--effort E]
  [--repo DIR] [--base BRANCH] [--json]` makes the task as "New task" does — the branch, the worktree, the record,
  the briefing (the brief file's text is the description) — and starts its worker **detached**: no tab appears in
  your window. The worker shows in the sidebar's **Workers** as `detached`; a click on its line opens it as a tab
  (or palette "Attach detached sessions"). Open it to answer Claude Code's first questions (folder trust); the task is
  submitted only after them, as before. The repository and the base default to the current folder and its branch.
  It refuses when no haetty runs, before anything is made.
- `haetty workers [--json]`: one line per task — id, state, session, title, `(detached)`. The states are
  `running`, `verified`, `blocked`, `needs_review`, `no_report`, `background` and `asks` (a permission question
  waits; only you answer it).
- `haetty wait worker ID|any [--until STATE,...]`: waits until that worker's (or any worker's) state changes, or is
  one of the named states, and prints one line, e.g. `t3: running -> needs_review after 412.0 s`. Exit 124 after
  `--timeout` (600 s), 1 for an unknown task.
- On Windows, send the output of a haetty command in a scheduled task to a file (`cmd /c "haetty ... > FILE 2>&1"`).
  Without that, a task that runs only when you are logged on shows it in a message box and waits until you close it. Where
  no window can be seen (a service, or a task that runs whether you are logged on or not) the command ends with its exit
  code only; this was tested on such a hidden window station, not with a real task or service.

The worker gets haetty's environment without the coordinator's Claude Code markers and without the `claude` proxy of
the coordinator's tab. `observe-workers = true` makes worker tabs observable at their start, so the coordinator can
also read them with `haetty screen` and `haetty wait event` (off by default, like `observe-new-tabs`). In a shell tab
`haetty` is the build that runs the tab (the proxy folder holds it beside `claude`), so a dev instance's commands
reach the dev daemon. Notes for writing briefs that do not stop at a permission question are in
`docs/SELF-HOSTING.md`, "Coordinating workers".

**Messages between sessions.** Tabs running Claude Code can send each other text, and a worker can ask and wait for
an answer. haetty delivers a message as one paste and one Enter **after the receiving tab's turn ends** — never while
it waits for a permission question (no message can answer one), never while you have typed at its prompt and not sent
it, one message per turn. Run them in a tab (Claude Code runs them with its Bash tool):

- `haetty send SESSION|TASK "text"` (or `--file FILE`): queues the message; the receiver sees a header with who sent it,
  that it is another session and not you, and how to answer (`haetty send <sender> "..."`), and a line where the message
  ends. The name and the answer address can differ: a worker is named by its task (`t3`), the answer goes to its session
  (`s1`). A command run without a haetty session gets `from a command outside haetty's tabs, sender not verified`;
  haetty never says that a message is from you, since it cannot tell. On Linux and macOS haetty looks which tab the
  command runs in: one that names another tab is refused, and a named sender that cannot be confirmed is `sender not
  verified`. A line of the text that looks like such a header is marked with `> `. The header is information, not a proof of
  the sender. `haetty send --show ID` prints who sent a message, to whom, its size, time and state. `haetty send --list [--json]` lists what waits, `haetty send
  --cancel ID` withdraws one. A message to a tab that waits in `haetty ask` is its answer instead. In a tab
  that runs agy, OpenCode or Codex (with `programs = on`) the message waits until you take it there (below). Any other
  tab without Claude Code (a shell, Cursor Agent, Grok) refuses the message at once, with the reason and exit 1. The list
  says for each waiting message why it was not delivered yet (`reason` in `--json`). In a shell tab, Claude Code counts as
  gone from the end of one session to the first report of the next (`/clear` too); a message sent in that moment is
  refused, so send it again.
- `haetty ask "question" [--to SESSION|TASK] [--timeout S]`: the question goes to the session that made this worker
  (`haetty task new`, `haetty handoff`), or `--to`, or only to you; the command waits and prints the answer (exit 0;
  124 after `--timeout`, 110 s by default so it ends before Claude Code's 120 s Bash limit; 1 when withdrawn). The sidebar's Workers shows `? t3 … · asks` and the question's first
  line; Enter (or a click) on that line lets you type the answer.
- `haetty handoff [--to new-tab|new-window|worktree] [--model M]`: the tab writes a hand-over summary (what was done,
  what is left, the files, when it is done) when its turn ends, then starts a new session with it as the first prompt
  (`--summary FILE` skips the first part). The new session is a task (`↳` under this tab in Workers; the summary stays
  in the state folder's `handoffs/`); `haetty wait worker ID` waits for its report. `new-tab` leaves it detached (one
  click in Workers opens it), `new-window` opens a window for it, `worktree` gives it a branch and worktree.
- `haetty merge TASK`: brings a finished task's branch into its base branch, in the repository the task was made in
  (its base branch must be the one checked out there). It rebases the task's branch onto the base (a conflict aborts the
  rebase and changes nothing), runs the config file's `merge-gate` in the task's worktree when one is set, and then
  fast-forwards the base. The gate's exit status decides: when it fails the base stays where it was, the task's branch
  stays rebased, and the message says so. It refuses while the base checkout or the task's worktree has uncommitted
  changes (untracked files do not count), while the worker is still running, or when the task has nothing to merge. It
  never pushes, forces, or deletes a branch or worktree. `merge-gate` is a program and its arguments, quoted like
  `worker-command` and run without a shell (no `&&`, pipes or `$VARIABLES`: name a script for those); it has no time
  limit and prints into the terminal that ran `haetty merge`. Example: `merge-gate = cargo test --workspace`.

**Messages to agy, OpenCode and Codex** are never delivered by themselves. In a tab where one waits, the palette has
"Take the waiting message" (`keybind` action `take_message`): it shows the sender, with `not verified`
unless haetty could check it, the size, the program's permission mode when known and the first lines. Enter pastes the message into the program's input line, without sending Enter: you
read it there, change or delete it, and send it yourself. Esc leaves it waiting. Nothing is pasted while the program is
known to ask a question, when it does not take a paste as one piece (bracketed paste), or after it ended. haetty knows a
question only where the program reports it, so look at the tab before you press Enter. A message is taken only in a
window on the machine whose tab it waits in, and on Linux and macOS not in a window that was started by typing `haetty`
in a tab.

A tab with messages waiting shows a dim `✉` in the tab bar; its sidebar says how many and from whom. Palette: "Stop
messages to this tab" empties its queue and refuses further messages in one step ("Receive messages in this tab"
undoes it); "Move tab to new window" opens the tab in a second window (both windows show the same daemon's sessions;
"Attach detached sessions" brings a tab into a window). The message text is shown on screen only; logs keep ids and
sizes. These commands are not part of an MCP server.

**Lessons (from hand corrections to checks).** When you correct Claude Code by hand — reject an edit at its
permission question, cut a turn with Esc, change a line it wrote, or watch it run the same failing command again —
haetty notices from the hooks it already receives and puts a dim `✎` on the tab's first line in the sidebar. Nothing is
recorded by itself. Ctrl+Shift+N (or the palette's "Note a correction", or a click on the mark) asks for a one-line
note, then its group (the known groups filter as you type; Tab marks an incident that cannot be undone or touched the
real environment); the candidate's place and kind are attached.

- Notes are kept in the repository's `.haetty/lessons.tsv` (outside a repository: haetty's state folder), one line
  each: id, time, file and lines, the signal, your note, the group, open/encoded/dropped, the linked `docs/RULES.md`
  row or check, and the evidence — only an edit snapshot's id or a commit hash, never a prompt, a file's text or a
  command. **Commit it** with the repository (the default) or put `.haetty/` into `.gitignore`: your choice.
- A group with two open notes (or one incident) shows `encode: <group>` in the sidebar's Lessons section, which also
  counts `docs/RULES.md`'s rules, enforced and `none`. The Lessons overlay ("Lessons" in the palette, or a click)
  lists them: Enter shows the evidence in the diff overlay, `e` hands the group to a worker, `x` drops a note, `m`
  moves it to another group.
- `e` (or `haetty lesson encode GROUP`) starts a worker in a new worktree, as `haetty handoff --to worktree` does, with
  a summary of the group's notes and the instruction to make the smallest check that fails on the old mistake and
  passes now, and to change that row of `docs/RULES.md`. Its summary opens from the `summary` line under the task in
  Workers. A verified report that names `CHECK: <name>` turns the group encoded; merging stays yours. haetty never
  answers the worker's permission questions.
- `haetty lesson add TEXT [--group G] [--incident]`, `list [--json]`, `show ID`, `drop ID`, `move ID GROUP`,
  `encoded GROUP --by CHECK [--rule N]` (a check you made yourself; a `none` row N of `docs/RULES.md` is changed to
  name it). When a failed command later names an encoded check, the sidebar's Log says "caught by <group>".
- `haetty send --wait` returns when the message is delivered (exit 124 after `--timeout`, default 110 s).

**Restarting.** Worker tabs are saved in tab sets like other tabs; after a
restart the worker's conversation is resumed (`--resume`) without the task
being submitted again. Tasks are files in the `tasks` folder of the state
directory (`haetty status --json` lists them even when no window is open).

### Saving mode (opt-in)

With `saving-mode = true` (off by default), the Claude Code sessions haetty starts get two output limits in their
environment: `BASH_MAX_OUTPUT_LENGTH=12000` (Bash output read back into a result) and `MAX_MCP_OUTPUT_TOKENS=12000`.
The status row of a Claude Code tab shows a dim `◆ saving` while it is on. The official meaning of both variables,
the basis of the values in the token measurement, and the caveat that a `bashOutputMaxChars` setting overrides the
first are in `docs/tokens/README.md` (section "Saving mode").

### Quiet runs and run logs (`haetty run`, `haetty log`)

`haetty run -- COMMAND [ARGS...]` runs a command with an empty standard input and keeps its output in a run log under
the state folder (`runs/`). The terminal gets the command's own exit code, the time, the errors and warnings, and the
last ten lines. `haetty log` reads a log in parts: `--grep TEXT`, `--lines A:B`, `--tail N` (the last 50 lines by
default); without a file it lists the runs, newest first.

The logs are kept for 14 days and at most 50 of them; each run removes the older ones. **A log holds everything the
command printed and its command line:** a password or a token that a program prints, or takes as an argument, is in
the log. Delete the `runs/` folder when you no longer need the logs.

### Waiting (`haetty wait`)

`haetty wait` waits for one thing and prints one line: `pid PID` (a process ends); `file PATH --contains TEXT` (the file
has the text, counting from its start); `file PATH --changed` (the file appears, or its size or time changes);
`screen SESSION --contains TEXT`; `event SESSION --stop` or `--permission` (an observable tab's turn ends, or it waits
for a permission answer; for a tab of agy, OpenCode or Codex with `programs = on`, its state reaches `waits`, `done` or `error` after it was `working`, or `asks`); and `worker ID|any [--until STATE,...]` (an orchestrator worker's state changes; above). It exits 0 when the condition holds, 124 when `--timeout` (600 seconds by default) passes first,
and 3 when the tab is not observable: the same rule as `haetty screen` and `haetty events`. Waiting never answers a
permission prompt.

An event wait counts only what comes after it starts, so start it before the prompt is sent (`--permission` counts at once when the tab is asking now). `--stop` also counts a turn that ended with an error (`StopFailure`). A tab with neither Claude Code's integration nor a program state is refused with exit 1; a program tab's `--permission` counts at once when it is asking now, and its `--stop` counts the next `waits`, `done` or `error` after a `working`. A session that exits or is closed ends the wait with exit 1.

### Observing a tab (read-only)

Other programs — a script, later a remote adapter (DESIGN.md §6) — can
watch a tab without being able to type into it, and only a tab you allowed.

- Allow it: palette "Observing: allow or stop for this tab" (the same entry
  stops it), or `observe-new-tabs = true` for every new tab. An observable
  tab shows a dim `◦` after its number in the tab bar. The permission
  belongs to the running session: it survives detaching and reattaching,
  but not a restart from a tab set (allow it again).
- `haetty screen [--json] SESSION`: the screen text and the state — title,
  folder, program, size, cursor and, for Claude Code tabs, its attention
  mark, busy, turns and the last worker report's status. A tab that is not
  observable is refused (exit 3). Session ids come from `haetty status`.
- `haetty events [--json] [--since CURSOR] [--follow]`: haetty's event log
  (session started, exited, closed, attention changes, latency summaries,
  observe on/off) for observable tabs only, and only from when they were
  observable. One line per event (`--json`: one JSON object, with its
  `seq`); `--since` continues after a `seq`; `--follow` keeps printing new
  events until the daemon ends.
- Never in either: what you type, prompts, tool input, transcripts or
  credentials. `events` has no screen contents at all.
- Both connect as an observer: they cannot send keys, paste, resize, close
  a tab or allow observing. That is checked by the daemon and by the client
  type they are built on. There is no network listener.

### SSH and Tailscale

haetty has no SSH of its own: a connection is the system's OpenSSH `ssh` in a tab. It reads `~/.ssh/config` and
never writes it, never handles a key, password or passphrase, never turns on agent or port forwarding, and asks
`tailscale` only for its status.

- **Hosts** (palette `SSH: connect`): the hosts of `~/.ssh/config` (its `Include`s followed, wildcard hosts left out,
  each host's values from `ssh -G`) and, when `tailscale` is installed, the devices of `tailscale status`, one row per
  machine (online or not, Tailscale SSH or not). Enter connects in a new tab; `c` connects and runs Claude Code there
  (`ssh-host.NAME.command`); `/` filters.
- **`haetty ssh [--claude] HOST`**: a window whose tab is that connection; `haetty ssh --list [--json]` prints the
  Hosts screen's rows.
- **Moving files** (stage DV2, design/30 §30.3; a proposal, not on `main`): `s` on a Hosts row sends files or folders
  to that host and `g` gets them from it (palette `Files: send to a device…`, `Files: get from a device…`,
  `Transfers` for the list). The form has two fields, `from` and `to` (several paths separated by spaces, `"quoted"`
  when one has a space; ↑/↓ in an empty field goes through the recent folders, kept in the state file `transfers`).
  Before any byte moves, one `ssh -oBatchMode=yes HOST` checks whether the folder exists, which names exist there and
  whether the host has `rsync`; a name that exists is never replaced without `y` (`n` keeps it and copies the rest),
  a missing folder is created only on `y`. The system's `rsync` (`-a`, when both ends have it and the host's
  `ssh-host.NAME.shell` is `posix`, setting `transfer-tool`) or `scp` (`-r -p`) runs in the background under a
  terminal of haetty's own, at most `transfer-parallel` (default 2) at once, with no option that deletes. `x`
  cancels one, Esc closes the form while transfers go on; a failed one (a password, an OTP or a new host key that
  BatchMode refuses) offers `t`, which runs `haetty transfer … --ask` for it in a plain tab, where ssh can ask you and
  the names that exist are asked about again. Files dropped on
  the window (Windows, X11) open the send form with them filled in; Wayland has no drops in winit 0.30, so the form
  and the palette are the way there. `haetty transfer send|get HOST FROM... TO [--tool auto|rsync|scp] [--keep |
  --replace] [--create] [--ask]` does the same from a command line.
- **Per host** (config file only): `ssh-host.NAME.dir = ~/work` (the remote folder a connection opens in),
  `ssh-host.NAME.command = claude --model sonnet` (what `c` runs; default `claude`).
- **The remote daemon** (from 0.8.0, being built: stages R0–R2): `ssh HOST haetty bridge` carries haetty's daemon
  protocol to a haetty installed on the host, so its sessions live there and survive a drop. haetty starts nothing on
  a host unless the config file says `ssh-host.NAME.daemon = yes` (default `no`: an HPC login node is never touched).
  `haetty remote check HOST` connects through the bridge as an observer and prints the remote daemon's protocol and
  its sessions. A remote of another version is refused with both versions. Remote tabs in the window come with R2.
  The command that starts the bridge is in POSIX shell words; a Windows host with Windows' own OpenSSH server (whose
  login shell is `cmd.exe` unless its `DefaultShell` names PowerShell) needs `ssh-host.NAME.shell = cmd` or
  `powershell` (not yet verified against a real Windows server); its remote tabs then run `cmd.exe` or
  `powershell.exe` (`/c` or `-Command` with the host's command for `c`), started in `ssh-host.NAME.dir`. On a `cmd`
  host that command reaches `cmd.exe` as one argument quoted the way Windows programs read theirs, so a double quote
  in it arrives as `\"`, which `cmd.exe` does not read as a quote: write it without double quotes there, or use
  `powershell`. A Windows host
  behind a POSIX sshd (MSYS, Cygwin) has no `/bin/sh` for a remote tab either: not served. `haetty remote install`
  installs on Linux x86_64, and on a Windows host (Windows 10 1809 or later, x86_64) with Windows' own OpenSSH and
  `ssh-host.NAME.shell = cmd` or `powershell`: it copies the release into `%LOCALAPPDATA%\Programs\haetty\<version>-
  <commit>\` and sets the `current` junction there only when there is none (or with `--activate`, which also changes
  the version that host's Start-menu haetty starts). It never elevates, and leaves `PATH`, the Start menu and the
  registry alone. A daemon that a remote tab starts on a Windows host over ssh runs with the key login's token: its
  tabs have no Windows credentials (no Credential Manager for an https git remote, no network shares), and the
  person's own window on that host joins the same daemon while it runs; on an administrator account it runs elevated,
  and that window may not reach it (not yet checked on a real host). With `shell = posix` on such a host the install
  stops and names the setting. On Windows, when haetty has no console of its own, `haetty remote check` runs ssh without a
  window and so cannot ask a passphrase, a password or a host key: it gives up after 30 s and says to connect once
  with `ssh HOST` in a terminal, or to use ssh-agent.
- **The remote shell** gets `COLORTERM=truecolor` and `TERM_PROGRAM=haetty` without any server setting: haetty's
  remote command starts the login shell again through `env` (`exec env COLORTERM=… TERM_PROGRAM=haetty "$SHELL" -l`;
  a POSIX shell or fish on the remote). `TERM` stays `xterm-256color`, which every remote with ncurses knows. When
  your config sets a `RemoteCommand` for the host, haetty adds no command (ssh refuses both) and the two variables
  arrive only if your config's `SendEnv` and the server's `AcceptEnv` pass them. ServerAlive and the other values
  are your config's; haetty sets none.
- **A dropped connection** (ssh's exit code 255) keeps its tab, also as the window's only tab: the bottom row shows
  `connection lost · Enter to reconnect`. A tab set with connections reconnects each one once when it is opened.
- **In a remote tab** the terminal works as anywhere (text selection, OSC 52 copying, colours, wide characters);
  a remote Claude Code has no haetty integration (no hooks, no sidebar): the sidebar says `remote: no integration
  (P7)`. haetty on the remote machine is not used.

### Desktop integration

- Linux: `haetty install-desktop` writes, for the current user (under
  `$XDG_DATA_HOME`, default `~/.local/share`),
  `applications/io.github.dhwan0112.haetty.desktop` (pointing to the
  running executable, with `StartupWMClass=io.github.dhwan0112.haetty`) and
  the icon in the hicolor theme (`io.github.dhwan0112.haetty`). The Wayland
  `app_id` and X11 `WM_CLASS` are that app id, so docks match the window to
  the entry. Run it again after moving the executable.
- Windows: nothing to install; `haetty.exe` carries its icon (pin it to
  Start or the taskbar). `haetty install-desktop` says so.

The icon is in `assets/icon/` (the design `haetty.svg` and the PNG, ICO
and RGBA files generated from it; `assets/icon/README.md` says how).

### Environment variables

| Variable | Effect |
|---|---|
| `HAETTY_LOG` | `off` / `error` / `warn` / `info` / `debug` / `trace` (default `warn`; `debug` never records typed text) |
| `HAETTY_LOG_FILE` | log to this file instead of stderr (the Windows build has no console) |
| `HAETTY_INSTANCE` | run a second, separate instance (e.g. a development build) with `HAETTY_INSTANCE=dev`: own daemon, sessions, settings, tab sets. Directories become `haetty-dev`, the app id and desktop file `io.github.dhwan0112.haetty.dev`, window titles start with `[dev]`. Letters, digits and `-`, up to 16 characters; unset or empty is the normal instance. |
| `HAETTY_FONT_DIR` | an extra font directory |
| `HAETTY_CONPTY_DLL` | Windows: use this `conpty.dll` (see [Windows notes](#windows-notes)) |
| `HAETTY_DUMP_FRAME` | write every frame to this `.ppm` file (debugging) |
| `HAETTY_TITLE_BUTTONS` | integrated title row: window buttons in GNOME's `button-layout` syntax (`appmenu:minimize,maximize,close`, `close,minimize,maximize:`), instead of the desktop's setting |
| `HAETTY_DEBUG_PADDING` | `1` paints everything outside the grid red, to tell haetty's padding from a window manager's frame |
| `HAETTY_SOCKET`, `HAETTY_STATE_DIR`, `HAETTY_CONFIG_DIR` | for tests: override the daemon socket / pipe, the state directory and the config directory |

`HAETTY_SESSION_ID` (and `HAETTY_INSTANCE`) are set by the daemon in every
session's child, so that `haetty hook` and `haetty statusline` reach the
right daemon and tab.

### Known limits

- If haetty's daemon dies (killed, crashed), its programs end with it (on
  Linux they get SIGHUP from the closed terminal, on Windows the pseudo
  console closes); the window stays with a hint, the tab sets are not
  touched, and the next start reopens the tabs (Claude Code conversations
  resumed).
- `decorations = integrated` is Linux only; on Windows it means `native`.
  The integrated title row has no window menu (right click does nothing).
- Tab sets are not per window: with several haetty windows open, the last
  one to write wins the `last` set.
- In the diff overlay's last-edit view, only the last edit has its own snapshot: other files show against `HEAD`.
  NotebookEdit edits record the path only. The docked sidebar takes no keys: a file opens there by a click (Enter
  works in the sidebar over a narrow window).
- Windows: a hook process takes about 64 ms on the test machine (process
  start alone is about 52 ms), so the 50 ms target is not met there. Only
  the edit hook (PreToolUse for Write/Edit/MultiEdit/NotebookEdit) makes
  Claude Code wait for it.
- Windows: Claude Code runs the status line through PowerShell when Git
  Bash is missing; haetty then passes a path without spaces (8.3 short path
  or a copy, DESIGN.md §3.13). A machine without Git Bash was not
  available for testing (`docs/person-checks.md`, check 23).
- Windows: no toast notifications (they need an app registration); the notice is a tray balloon, which Focus Assist
  or the notification settings can hide, next to the taskbar flash.
- The sidebar's reset times are in UTC.
- `scrollback-limit` takes plain bytes; suffixes such as `10MB` are not
  parsed.
- Not yet checked by hand (`docs/person-checks.md`): tabs and the palette
  with a real keyboard, `install-desktop` on GNOME/KDE, the attention marks
  and diff view with a real Claude Code account, notifications, and the
  PowerShell status-line case above; also the Microsoft IME, a real mouse
  wheel and HiDPI monitors.
- `haetty wait pid` on Windows holds the process open from the start of the wait, so its ID is not reused before the
  wait sees the end. A process it may not open (another user's, an elevated one) is looked up by ID at each check, and
  an ID reused in the meantime makes that wait run to its timeout (600 seconds by default).
- An event wait (`haetty wait event`) counts the events written after its subscription, which takes a few
  milliseconds after the command starts; an event in that gap is missed, and the wait then runs to its timeout.

## How it works

```
              local socket (Unix socket / Windows named pipe)
GUI client(s) ◀──────────────────────────────────────────▶ daemon
                                                            ├─ sessions: PTY + VT engine thread each
claude (in PTY) ──hook command──▶ `haetty hook <event>` ──▶ └─ Claude Code adapter (hooks, status line, transcripts)
```

The socket is `$XDG_RUNTIME_DIR/haetty/daemon.sock` on Linux (else
`/tmp/haetty-<uid>/daemon.sock`; in a private 0700 directory) and the named pipe `\\.\pipe\haetty-<user SID>` on Windows
(only that user may connect, no remote clients). There is no network
listener. Details: `docs/DESIGN.md` §3.

### Crates

| Crate | Role |
|---|---|
| `haetty-startlock` | The one lock around a program's start, so that no program inherits another's pipes on Windows |
| `haetty-pty` | Pseudo-terminals. Unix: `portable-pty`. Windows: the ConPTY API called directly, preferring Microsoft's out-of-band `conpty.dll` + `OpenConsole.exe` (embedded, feature `embedded-conpty`) over the in-box console host. |
| `haetty-core` | `Session`: child in a PTY, a libghostty-vt `Terminal` on its own engine thread, replies to terminal queries, key/mouse/paste/focus encoding, synchronized-output handling, OSC notification/progress events, snapshots. |
| `haetty-proto` | Product name and instance, paths, wire types (postcard), framing, local socket / named pipe transport, the daemon client. |
| `haetty-daemon` | Session owner: sessions, subscriptions and row-diff frames, roles, event log. |
| `haetty-cc` | Claude Code adapter: `--settings` builder, hook and status-line reporters, per-session state, edit snapshots and diffs, resume. |
| `haetty-headless` | CLI that runs a program in a session and drives it with a step script (type, keys, wheel, drag, resize, wait for text, dump the screen). |
| `haetty-gui` | The `haetty` binary: subcommand dispatch, the window (winit: X11 and Wayland loaded at run time, Win32), tabs, palette, panels, CPU rendering into softbuffer behind a `Renderer` trait, glyphs by swash, fonts found with fontdb, clipboard via copypasta. |

### Threads and data flow

Inside the daemon, per session:

```
PTY reader thread ──Output──▶ engine thread ──Wakeup/Title/Notification/Exited──▶ frontend
child waiter thread ─Exited─▶   (Terminal, RenderState, encoders)
frontend ──Key/Mouse/Paste/Resize/Snapshot──▶ engine ──Snapshot (plain data)──▶ frontend
engine ──bytes for the child (in order)──▶ PTY writer thread
```

libghostty-vt objects are `!Send`, so they never leave the engine thread.
Every byte to the child (query replies and user input) leaves the engine in
order through one queue to the PTY writer thread, so the engine never waits
for a program that does not read its input: query replies beyond 64 KiB
waiting are dropped, input beyond 64 MiB is dropped with an error event.
Grid sizes are clamped to 4096 x 2048. A dropped session stops without
working through queued output. A frontend receives `SessionEvent::Wakeup` at most once until
it takes a snapshot, and no wakeup is sent while the application holds
synchronized output (mode 2026), up to `sync_timeout` (500 ms default).
Over the socket the daemon sends a window the rows that changed since its
last frame, and the next frame only after the window asked for it.

## Testing

`cargo test` runs the unit and integration tests; `scripts/gate.sh` the full
gate (both targets, clippy, tests, sizes). The end-to-end checks drive the
real GUI and daemon under Xvfb (and on Windows): see
[`scripts/e2e/README.md`](scripts/e2e/README.md). All of them write only in a
test directory (`HAETTY_TEST_TMP`) and use their own `HAETTY_INSTANCE=dev`
daemon.

Every profile builds libghostty-vt optimized (`scripts/zig-mode.sh` shows the
Zig mode per profile). To run the engine fuzzing with Zig's safety checks on:

```sh
LIBGHOSTTY_VT_SYS_OPTIMIZE=ReleaseSafe CARGO_TARGET_DIR=/tmp/safe-target \
  HAETTY_VT_FUZZ=full HAETTY_TEST_TMP=/tmp/haetty-test \
  tools/heavy.sh cargo test --release -p haetty-core --test vtfuzz
```

`scripts/e2e/measure.sh [dist|release]` measures the DESIGN.md §3.4 budgets.

## Building

Needs Rust 1.90+ and Zig 0.15.2 on `PATH` (libghostty-vt is built from
Ghostty's source by `libghostty-vt-sys`).

```sh
# optional: reuse a Ghostty checkout at the pinned commit instead of cloning
export GHOSTTY_SOURCE_DIR=/path/to/ghostty
cargo build --release
cargo test
```

Windows binaries can be cross-built from Linux with `rustup target add
x86_64-pc-windows-gnu` and mingw-w64 (`cargo build --release --target
x86_64-pc-windows-gnu`); the result depends only on system DLLs. The icon
resource is compiled with mingw's `windres` (`WINDRES` overrides the name);
without it, or for an MSVC target, `haetty.exe` gets no icon. On Linux the
binary links only libc/libm/libgcc_s; X11, Wayland and xkbcommon are loaded
at run time.

For shipping, `cargo build --profile dist [--target ...]` (opt-level "s",
thin LTO, stripped): `haetty` about 6.3 MB on Linux and 4.9 MB on Windows
(milestone 3).

## Installing a stable haetty

A stable haetty is installed from a commit or tag of this repository with
`tools/install-stable.sh` (Linux) or `tools/install-stable.ps1` (Windows).
Each builds the given revision in its own temporary `git worktree` with the
`dist` profile (your checkout is not touched), installs it into a folder of
its own that is never changed afterwards, and points one fixed path at it.
Earlier versions stay installed, so going back is a matter of re-pointing.
Nothing running is stopped: windows of the previous version keep running
on it; the new version starts once all haetty windows are closed and the
old daemon has exited (about 10 s later).

`haetty --version` tells which build runs:

```text
haetty 0.1.0 (commit 0a1b2c3d4e5f, built 2026-11-06, protocol 31, instance stable)
```

(`HAETTY_INSTANCE=dev haetty --version` says `instance dev`; the date is
UTC.)

### Linux

```sh
cd ~/projects/claude-code-config/haetty
tools/install-stable.sh v0.1.0          # a tag or a commit
tools/install-stable.sh --list          # installed versions, * = active
tools/install-stable.sh --activate 0.1.0-0a1b2c3d4e5f   # roll back / forward
```

- Installs into `~/.local/opt/haetty/<version>/` (`<version>` =
  `<crate version>-<12-digit commit>`): `haetty`, licence files and an
  `INSTALLED` record, directory and files read-only (0555).
- `~/.local/bin/haetty` is a symbolic link to the active version
  (`~/.local/bin` must be on `PATH`); the switch is atomic.
- Runs `haetty install-desktop` through that link, so the menu entry's
  `Exec=` is `~/.local/bin/haetty` and follows updates and rollbacks.
- Prints `haetty --version` of the installed build and checks the commit.
- Needs the build tools of [Building](#building) (Rust, Zig 0.15.2); the
  cargo cache is `haetty/target/stable-install` (kept between installs, so
  the next install builds only what changed).
- Rolling back by hand: `ln -sfn ~/.local/opt/haetty/<version>/haetty
  ~/.local/bin/haetty`.
- Removing an old version: `chmod -R u+w ~/.local/opt/haetty/<version> &&
  rm -r ~/.local/opt/haetty/<version>` (never the active one).

### Windows

Run from PowerShell; the script lives in the repository inside WSL and
builds there (cross-build for `x86_64-pc-windows-gnu`, as in
[Building](#building) — native Windows has no Zig):

```powershell
pwsh -ExecutionPolicy Bypass -File \\wsl.localhost\Ubuntu\home\<you>\projects\claude-code-config\haetty\tools\install-stable.ps1 v0.1.0
... install-stable.ps1 -List
... install-stable.ps1 -Activate 0.1.0-0a1b2c3d4e5f     # roll back / forward
```

- Installs into `%LOCALAPPDATA%\Programs\haetty\<version>\`, every file
  with the read-only attribute.
- `%LOCALAPPDATA%\Programs\haetty\current` is a directory junction to the
  active version — the one fixed path: the installer adds it to the user
  `PATH` (`-NoPath` to skip) and creates the Start menu shortcut "haetty" →
  `current\haetty.exe` (`-NoShortcut` to skip). Pin haetty from the Start
  menu: that pin keeps `current\haetty.exe`, so it follows updates and
  rollbacks.
- **A pin that opens an old version.** A pin made from a running window can
  hold the folder of the version that was running
  (`…\haetty\0.11.0-…\haetty.exe`); updates never change it. Two things
  help from the version after 0.13.0 on:
  - a haetty started from an older version's folder starts
    `current\haetty.exe` in its place when `current` is a newer version. It
    stays on its own version after a rollback, when it is started from a
    terminal or by another haetty window, and while a daemon that it can use
    runs or may run (your tabs are there; a session left without a window
    keeps that daemon up too);
  - a window tells Windows to start `current\haetty.exe` when it is pinned
    (not checked with a real pin yet).

  A pin of 0.13.0 or older keeps opening that version, because its program
  does not have this. To correct such a pin by hand (not tried yet): right-click
  the pinned icon, right-click "haetty" in the list that opens, Properties,
  and set Target to
  `%LOCALAPPDATA%\Programs\haetty\current\haetty.exe`. Do not unpin and
  pin the window that this old pin opened: the new pin would hold the old
  folder again. Do not delete the old version's folder while the pin still
  points into it.
- Rolling back: `-Activate <version>` re-points the junction (by hand:
  `cmd /c rmdir %LOCALAPPDATA%\Programs\haetty\current` then
  `New-Item -ItemType Junction -Path …\current -Target …\<version>`;
  `rmdir` removes the junction only, never the version folder).
- Removing an old version: clear the read-only attribute
  (`attrib -R …\<version>\*`) and delete the folder.
- The read-only attribute keeps editors and casual overwrites off; a
  process of yours can still clear it. Note: after an update, open tabs of
  the old version keep their hooks on the old executable path only on
  Linux; on Windows they are expected to run `current\haetty.exe` (the new
  version; not verified),
  which an old daemon of another protocol version refuses — the status row
  of those old tabs stops updating until haetty is restarted.

### Protecting the stable build from Claude Code

At the end both scripts print (and change nothing) a suggestion for your
Claude Code settings with this machine's real paths: `permissions.deny`
rules against killing haetty by name and against Claude's file tools
writing into the install folders, and
`permissions.blockWritesOutsideWorkingDirectories`. Deny rules hold in every
permission mode, `bypassPermissions` included; they match command text only,
and `blockWritesOutsideWorkingDirectories` also removes Claude Code's
`EnterWorktree` tool. Copy what you want into `~/.claude/settings.json`
yourself.

### Testing the installers

`tools/test-install-stable.sh REF1 REF2` and `tools/test-install-stable.ps1
REF1 REF2` install two revisions into a prefix inside a test run directory
(`HAETTY_TEST_TMP`, as every test) and check layout, read-only files, the
link or junction, `--version`, the desktop entry or shortcut, rollback and
reinstall; with `HAETTY_TEST_TMP` set, the installers refuse any real
prefix before building.

## haetty-headless

```sh
haetty-headless --cols 120 --rows 36 --trace \
  -e "wait-idle 3000 60000" -e "modes" -e "type hello" -e "key shift+Enter" -e "print" \
  -- claude
```

Steps: `sleep MS`, `wait-text TEXT [MS]`, `wait-title TEXT [MS]`, `wait-idle MS [MAX]`, `wait-exit [MS]`,
`type TEXT`, `send TEXT` (raw bytes), `key SPEC` (`Enter`, `shift+Enter`,
`ctrl+c`, `ArrowUp`, `F5`, …), `paste TEXT`, `wheel up|down N COL ROW`,
`click COL ROW`, `drag C1 R1 C2 R2`, `focus in|out`, `resize COLS ROWS`, `expect TEXT`,
`expect-not TEXT`, `print`, `modes`, `save FILE`. `--raw-log FILE` keeps every
output byte; `--trace` prints replies to queries and events.

## Status

Milestones 1–3 of `docs/DESIGN.md` §5 are built: the window, the daemon
with tabs and tab sets, and the Claude Code integration. The orchestrator
(milestone 4) is not started. Evidence per phase is in `docs/HANDOFF.md`
§3 (milestone 1) and §6.4 (milestones 2–3); open manual checks in §6.1.

Milestone 1, verified on Linux (x86_64):

- `haetty-core`: unit tests (OSC scanner) and end-to-end tests with real
  children in real PTYs (query replies, key/mouse/paste/focus encoding,
  synchronized output hold and timeout, OSC title/notification/progress/bell,
  resize, cell colours and wide characters, exit reporting, environment).
- Claude Code 2.1.318: onboarding screens drawn and navigated with arrow keys;
  main screen in the fullscreen renderer (alternate screen, SGR mouse
  tracking, kitty keyboard flags 5, bracketed paste, focus events), 24-bit
  colour output, Hangul input, Shift+Enter for a second input line, Ctrl+C
  twice to exit with status 0.
- `haetty` window with Claude Code under X11 and native Wayland: rendering,
  typing (ASCII, Hangul through ibus-hangul/XIM), Shift+Enter, wheel,
  resize, selection copy to the clipboard and paste (X11), idle CPU ~0%.

Windows 11 (native, x86_64): the PTY checks of `scripts/windows-smoke.ps1`
pass (embedded ConPTY 1.25); its Claude Code checks need a prepared Claude
Code config (see `docs/history/2026-11-04-05-milestone-1.md`, old HANDOFF §3) and pass with one, run through
`haetty-headless` (fullscreen renderer, kitty keyboard flags 5 included).
The `haetty` window runs Claude Code (typing, Shift+Enter, Ctrl+V paste,
exit code passed on), and the GUI unit tests pass there.

Milestones 2–3: daemon integration tests (a killed client's session keeps
running and can be listed, read-only and report roles refused, settings
injection and merge, attention rules), GUI and adapter unit tests, and
regression runs on Linux (Xvfb, real Claude Code with a dummy key) and
Windows 11. Key press to frame through the daemon: median about 2 ms on
both. Idle with Claude Code idle: GUI and daemon about 0 % CPU, about 6 MB
and 5 MB anonymous memory on Linux.

## Windows notes

ConPTY sits between the child and the terminal. The in-box host re-renders
output and has dropped mouse-mode requests (older builds), APC strings and
kitty keyboard negotiation. haetty therefore loads, in order: a `conpty.dll`
named by `HAETTY_CONPTY_DLL` or placed next to the executable; the copy
embedded in the binary, written once to
`%LOCALAPPDATA%\haetty\conpty\<version>\` together with `OpenConsole.exe`
and Microsoft's licence; kernel32. With the out-of-band host it passes
`PSEUDOCONSOLE_GLYPH_WIDTH_GRAPHEMES` (0x8); the in-box host gets no flags,
because 0x8 meant `PSEUDOCONSOLE_PASSTHROUGH_MODE` in older declarations.
npm's `claude.cmd` is started through `cmd.exe /d /s /c`.

The daemon is started without a console and outside the window's job
object where the job allows it; otherwise it ends with that job (logged).

Each tab's programs run in a job object of their own, which ends them if the
daemon is killed or crashes; a closed tab and a daemon that exits by itself
end no more than before. So a program with a window or console of its own
started from an open tab (an editor, `start …`) ends with a killed daemon
too, and so does a daemon of another instance started from a tab
(`tools\dev-run.ps1` in a stable tab): it cannot leave the job.

## Third-party components

All of them, with the licence texts that are not in the code's own
packages: `THIRD-PARTY-NOTICES.md`.

- Colour themes "IBM 5153 CGA" and "IBM 5153 CGA (Black)" (embedded,
  `assets/themes/`): by Jesse Miller (https://jmiller.com/), after
  int10h.org's "IBM 5153's True CGA Palette and Color Output" (June 2022,
  https://int10h.org/blog/2022/06/ibm-5153-color-true-cga-palette/); the
  Ghostty files of mbadolato/iTerm2-Color-Schemes
  (https://github.com/mbadolato/iTerm2-Color-Schemes) at commit `38bd77c`,
  copied unchanged; MIT. When haetty loads them it fills in one value: a
  selection background missing or equal to the foreground becomes
  `#4e4e4e` (`assets/themes/README.md`). Licence:

```text
MIT License

Copyright (c) 2011 to Present Mark Badolato

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

This license covers the iTerm-Color-Schemes repository collection of themes. 

The copyright/license for each individual theme belongs to the author of that theme.
```


- libghostty-vt (Ghostty, MIT) via `libghostty-vt` / `libghostty-vt-sys`
  (MIT OR Apache-2.0).
- `portable-pty` (MIT) on Unix.
- winit, softbuffer (Apache-2.0 / MIT), swash, fontdb, copypasta, memmap2,
  unicode-width (MIT / Apache-2.0).
- postcard, serde, crossbeam-channel, log, libc, windows-sys
  (MIT / Apache-2.0); similar (Apache-2.0).
- Microsoft.Windows.Console.ConPTY `conpty.dll` / `OpenConsole.exe` (MIT,
  Microsoft) via `conpty-bin-vendored` (MIT) on Windows.

## Licence

MIT, see `LICENSE`.
