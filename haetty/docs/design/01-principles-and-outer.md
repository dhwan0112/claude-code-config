# haetty design: principles and the outer design (sections 1-2)

> Part of the design. Index: [`../DESIGN.md`](../DESIGN.md) (section
> numbers are the same there). Text below is moved verbatim from the former `docs/DESIGN.md`.

# Design: terminal + Claude Code adapter + orchestrator

Product name **haetty** (working name until 2026-11-05: `ccterm`, also the
name of the crates and of the repository directory until then).
This document fixes the outer design (what the user sees) and the inner
design (processes, crates, data flow) together, so that each screen element
has exactly one producer and one rendering path. `docs/HANDOFF.md` holds the
state of the code; this file holds the target.

## 1. Principles

1. One executable, Windows and Linux, no runtime besides system libraries.
2. Rust everywhere except the VT core (libghostty-vt, Zig, behind FFI in
   `haetty-core`) and Microsoft's ConPTY binaries on Windows. No Python, no
   shell scripts, no jq/flock/delta at run time.
3. Everything on screen is a cell grid, drawn by one renderer with one glyph
   cache: terminal panes (from libghostty-vt snapshots) and our own panels
   (status, diff, worker list) alike. Pixel-level chrome is limited to the
   tab bar, separators, scrollbars, cursor and IME preedit.
4. Event-driven: no polling loops, no timers while idle except cursor blink
   when focused. Target idle CPU ~0 %.
5. Never read, store or forward Claude credentials. Run the user's installed
   `claude`; observe it through hooks, the status line and transcript files.

## 2. Outer design

Principle: nothing on screen without a job, and every function one keystroke
away. Functions stay; what changes is when they are visible.

### 2.1 Layout
- Default view: the terminal and, from `sidebar-min-cols` (121) window columns on, the **sidebar** on the right
  (§13.3; stage PH, approved): `sidebar-width` (42) columns with its line, the same for every tab and shown from the
  moment a tab opens, so switching tabs or any event never resizes a terminal; only the person's window resize or
  Ctrl+Shift+S (hide/show, kept per user) does. With `sidebar = hide` a window starts without it, and Ctrl+Shift+S
  shows it beside the terminal in the same way. Narrower: no sidebar; Ctrl+Shift+S shows it over
  the terminal, which keeps its size. The person can choose the tabs (2027-01-01; the defaults are as above):
  `sidebar-on-claude`, `-agy`, `-opencode`, `-codex`, `-grok` and `-shell` by the tab's program, decided when the
  person switches to the tab and never when a program starts, and with `sidebar-key = tab` Ctrl+Shift+S acts on the
  one tab, kept with it. Each tab's terminal has the width of its own choice. Tab bar only with two or more
  tabs. While the sidebar is docked a Claude Code tab
  has no status line (the sidebar shows all of it); without it, the status line exists only in Claude Code tabs and
  shows only when it has something to show (a reserved row stays blank until then, §3.10); a shell tab has no status
  line and gets the whole height (but one row with `settings-button = always`, §2.4). A `claude` started in
  a shell tab (the proxy, §13) never adds a status line. The
  diff overlay and an agent's record are hidden by default and opened by key, palette or click; folded sections and
  sizes persist per user. The diff overlay (stage PM, §13.4) covers the terminal area beside the docked sidebar, side by
  side from `diff-split-cols` (100) columns else top and bottom, and closes back to the exact screen it covered; its
  added and removed tints are the only colours it brings, and only while it is open. With `diff-syntax = on` (default
  `off`; stage DF1, 2026-12-21) it also colours the text of a file whose extension names one of ten language families:
  keywords colour 3, strings colour 2, numbers colour 6, comments the dim grey, type names the strong grey, likewise
  only while it is open; the added and removed tints stay the line backgrounds, the line numbers stay dim, and the
  inline form (§2.5) is not coloured.
  With `diff-dock = auto` (default `off`; stage DF2, 2026-12-21) the diff key docks the same view beside the program
  instead, when the window leaves the program at least 80 columns and the panel at least `diff-split-cols`: the
  program's grid narrows by the panel's width exactly as by the sidebar, once when the person opens it and once when
  the person closes it (the diff key, or a tab switch or the settings panel, which close it); no event opens, moves or
  resizes it, and an edit changes only what it shows. Keys stay with the program unless the person gives the panel the
  keyboard (`focus_diff`); while Claude Code asks a permission question the keyboard is the program's. The panel shows
  no editor proposal; a narrower window gets the overlay as before. The wheel over the panel scrolls it.
  **Two panes** (stage MV1, 2026-12-24; the person's Q6–Q8 and Q15, design/20 §20.4): the person splits the window
  into two panes side by side (Ctrl+Shift+\\) or one above the other (Ctrl+Shift+-). Each pane has its own tabs and its
  own active tab, and its own tab row only from two tabs in it; the separator is the existing dim line, one cell wide,
  no accent colour. One pane has the focus: its active tab's title drawn as the active tab is today and its cursor
  solid, the other pane's title dim and its cursor hollow, and the separator cells that border the focused pane
  drawn in the normal grey instead of the dim one (still no accent colour; not while a drag shows its outline);
  nothing else marks it. Only the person moves the focus
  (Ctrl+Shift+arrows, or a click, which only focuses and is not sent to that pane's program); the wheel scrolls
  the pane under the pointer.
  Ctrl+Shift+Alt+arrows moves the active tab to the pane in that direction, Ctrl+Shift+X closes the focused pane and its tabs join
  a neighbouring pane (nothing closes). A pane whose last tab ends stays, showing `empty · Ctrl+Shift+T new tab ·
  Ctrl+Shift+X close pane` in the dim grey. The sidebar shows the focused pane's tab. When the window cannot give both
  panes `pane-min-cols` (55; 80 until 2026-12-27) columns and the docked sidebar its width, the sidebar undocks first (Ctrl+Shift+S shows it
  over the panes, with the narrow mark of §2.4); below `2 × pane-min-cols + 1` columns only the focused pane is shown,
  at full width, with its tab row and a dim `1/2` (`N/M` with more panes) at the row's right end, and the other pane's programs keep their size
  until it is shown again. While the window is split the diff key docks the diff inside the focused pane when it has
  room, else opens the overlay over that pane (stage MV2, below). Each session whose area changes gets one resize per act of the person (a split, a close, a move, a window
  resize, Ctrl+Shift+S), none on an event; the layout is saved in tab sets. Reference frames `panes-two`, `panes-rows`,
  `panes-narrow`, `panes-empty` (each in the three themes).
  **Up to four panes** (stage MV2, 2026-12-24; the person's Q6–Q8, design/20 §20.4): the focused pane splits in half
  (Ctrl+Shift+\\ beside, Ctrl+Shift+- below) until there are four, the new empty pane taking the focus, and fixed
  layouts rearrange the panes: Alt+Shift+1 … 4 one to four columns, Alt+Shift+5 a 2x2 grid, Alt+Shift+8 / 9 two or
  three rows, each also in the palette. A layout with fewer panes moves the tabs of the panes it drops into its last
  pane; nothing closes. Where separators meet they join (`┼`, `├`, `┬` …) in the same dim grey. Ctrl+Shift+Alt+= / -
  widens or narrows the focused pane by 5 % of the panes' area, never below `pane-min-cols` columns or five rows;
  Ctrl+Shift+Alt+0 makes the sizes equal. A separator can be dragged: while the button is held its new place shows as
  a line in the normal grey, and the panes change, each session whose area changes getting its one resize, when the
  button is released (Escape cancels). A tab label dragged onto another pane moves the tab there; dragged onto one of a
  pane's halves it splits that pane there, the tab in the new half; a frame in the normal grey shows where it will go.
  Ctrl+Shift+M shows the focused pane alone at the panes' full size, with its tab row and a dim `N/M`, and back; the
  other panes' programs keep their size. With k columns, below `k × pane-min-cols + k − 1` columns only the focused
  pane is shown (`N/M`), as with two. The diff key docks the diff inside the focused pane when the pane leaves the
  program 80 columns and the panel `diff-split-cols`, narrowing only that pane's programs, else the overlay over the
  pane. Reference frames `panes-three`, `panes-grid`, `panes-tee`, `panes-max`, `panes-drag-sep`, `panes-drag-tab`,
  `panes-dock` (each in the three themes).
  **Tab widths** (stage TABW, 2026-12-26; the person's waiting items 56–60, design/24): each tab in a tab row is as
  wide as its number, marks, program name (with `programs = on`), name, host and `/clear` hint need (a wide
  character counts two cells), at most
  `tab-max-width` (60) columns, and the rest of the row stays empty; when the row is short the widest tabs give way
  first, never below 6 cells, and the tabs past the row's end are cut off as before. Each pane's row is laid out over
  its own width. Widths are measured again only on the person's acts (a tab opened, closed or moved, a split, a
  resize, a rename, the observe toggle, a new maximum, a width set by hand); switching tabs only widens, and a
  program's title or a mark never moves a tab (the name is cut with `…` until the next act).
  One exception: with `programs = on`, a program that starts or ends in a tab, also in a background one, has the row
  measured again. Dragging a tab's right
  edge (its last cell and the next tab's first) gives it a width of its own, a double press there makes it automatic
  again, and the pointer is the column-resize cursor over that edge; the tab's body still selects it and the free row
  still drags and maximizes the window. Reference frames `tabs`, `integrated-tabs`, `ssh-tab-lost`, the six
  `remote-tab-*`, `processes-list`, `processes-sidebar` and `panes-two`, `panes-rows`, `panes-narrow` (those three in each of the three themes)
  changed.
- The git strip and the sidebar's panel (stage LY, DESIGN §2 change, approved by the person 2026-12-25, waiting
  items 36–42; design/25; both `off` until the person turns them on): with `git-strip = auto` a strip at the window's
  left shows the active tab's commit graph in the dim grey, `git-strip-width` (12) columns with its line, graph only,
  or `git-strip-wide-width` (40) with short ids and subjects; the person chooses narrow or wide (Ctrl+Shift+[ / ], or
  a drag of its line, one resize on release) and hides it (Ctrl+Shift+B, kept per user). It shows only while the chat
  keeps 80 columns (two column panes: 80 each, 161) and the sidebar is docked or hidden by the person; as the window
  narrows it loses its subjects, then hides, before the diff dock, the sidebar and the panes (design/25 §25.3); its
  width never follows the graph. A click on a commit opens the Git screen there. With `sidebar-panel = on` the
  sidebar's bottom `sidebar-panel-rows` (14) rows, under a dim line, are a panel showing one view the person chooses
  for the window (Ctrl+Shift+J): Workflow (default: a goal line and the steps as a tree; Enter opens its graph over
  the terminal), To-do, Diagram, or a program view named in the person's config file. Its height, fold and view
  change only by the person (drag, `+`/`-` with the sidebar focused, Ctrl+Shift+H folds or unfolds it in every tab);
  in `auto` a built-in view folds at a tab's first frame when it has nothing to show, never later, that tab keeps the
  decision (a tab switch shows it), a program view is never folded by it, and a folded title row names what arrived
  since. Where the window is too short for the sidebar's top sections and the panel together, the panel gives up rows
  first (down to 5, then it folds), computed from the window size only; a top section that still cannot show a row
  shows its title with a dim count, never an empty title. With the sidebar focused, a step and its agent mark each
  other in the strong grey; the selected line keeps the only `›`. Reference frames `layout-*`.
- Events never change the layout. An edit, a finished worker or a pending
  permission shows an indicator in the status line or on the tab
  ("3 files changed · Ctrl+Shift+D"; plain Ctrl+D belongs to Claude Code, §3.10); only the user opens panes. Reason: every
  resize makes Claude Code's fullscreen renderer redraw the whole screen. One exception the person chooses:
  `diff-after-edit = true` (default off) opens the diff overlay on an edit; the overlay never resizes the terminal.
  A second one (stage P3c, approved scope of P3): with `ide-integration = true` (default off) an Edit or Write that
  Claude Code asks permission for opens the diff overlay on the proposal, because the person is being asked about it
  right then (the tab already has the permission mark). Its header says `proposed edit`, its footer `a accept · d
  reject · esc keep asking`; no accent colour beyond the diff tints. Only the person's `a` or `d` in the window
  answers; Esc closes it without an answer (Claude Code's own dialog still asks), and a proposal answered in the
  terminal closes it. It never opens over the palette, the settings panel or an agent's record.
- The status line and the sidebar show context use, rate limits, cost and workers; the sidebar's Lead also names the
  model and effort (stage PH: the harness view of many agents needs them per agent), never the mode. Sidebar sections:
  Lead, Agents (one line per subagent: state glyph, type, short model, current tool or calls, elapsed; nesting by
  indent and └; worktree and fork as dim tags; running first, the last 6 finished, "+ N earlier"), Files, Workers, Log
  (the tab's recent events), and a footer (folder:branch, last update); a shell tab shows its folder, branch and git
  changes instead of the Lead and Agents. Sections fold by a click on their title. The keyboard reaches the sidebar
  over a narrow window (Ctrl+Shift+S) and, docked, after Ctrl+Shift+E (stage PI, approved): ↑/↓ select a line, ←/→
  fold, Enter acts as a click, Esc gives the keyboard back; nothing typed reaches the program meanwhile. The only mark
  is a `›` before the selected line, whose text (a section title too) is drawn in the normal grey; no accent, no
  underline, nothing else changes (reference frame `sidebar-focus`).
- Text selection (stage PX, approved): only the person's mouse makes one, so an idle screen never has one. The
  selected cells take the theme's `selection-background` and the existing text-colour rule (`selection-foreground`
  only where it is not harder to read, 9625bbd); no other colour, no border. A rectangle (Alt+drag) shows as the
  rectangle it is, a normal selection as the stream of rows it covers, so the two differ by their shape alone. The
  grid, the layout and the bytes the program gets never change while selecting. A drag over the sidebar, the tab
  bar or the settings panel is not a selection; inside the diff overlay and an agent's record it selects their drawn
  text. Reference frames `selection`, `selection-rect`, `selection-diff`.
- Messages between sessions (stage PT, approved): a tab with messages waiting for its turn to end gets a dim `✉`
  after its number in the tab bar (beside the observable `◦`; no accent). A Claude Code tab's sidebar Lead gets one
  `messages` line only when there is something to say: `N waiting · from t3`, `last from t3`, `asked, waiting for the
  answer` or `stopped`. A worker whose `haetty ask` waits shows `? t3 title · asks` in Workers and a dim `asks` line
  with the question's first line under it; Enter or a click on that line opens the palette frame as `Answer:` (the
  same keys, Esc closes it). "Move tab to new window" opens a second window only from the person's palette choice;
  `haetty handoff --to new-tab` leaves the new session detached (opened from its Workers line), as `haetty task new`
  does. Nothing else changes; dumps `docs/look/pt-*`.
- Messages between machines (stage R8, DESIGN §2 change, approved R8-3 by the person 2026-12-14 and 2026-12-16;
  design/16 §16.2): a message from another machine is pasted behind haetty's own line `[haetty: message from
  pauli:t3, 2.1 KiB, reply with haetty send pauli:t3]` (a size under 1 KiB reads `512 B`). The sidebar's Log gets one
  line for it, `message from pauli:t3 · 2.1 KiB` (` · depth 2` is added from depth 2 on; never the content), and the
  tab keeps the existing `✉` mark. The command palette gets two entries, `Stop messages from HOST` and `Receive
  messages from HOST`; each opens a list of the machines whose `ssh-host.NAME.messages` allows receiving (the prompt
  `Stop messages from:` or `Receive messages from:`), Enter applies the choice and the hint line says what changed.
  No colour, glyph or layout is added. Reference frames `message-log-remote` and `palette-message-hosts`.
- A held worker (stage D1, DESIGN §2 change, approved: R2 approval 6, decision 10; design/15 §15.2 (c)): a worker made
  by a tool through `haetty mcp --tasks` has a session but no running program until the person starts it. Its line in
  the sidebar's Workers reads `– t5 held · by bot · click to start · Fix the parser`: the id in the normal grey, the
  hint `held · by NAME · click to start` in the dim grey (no accent, no glyph of its own, no sound), then the outside
  title in the normal grey, last, so a long or crafted title is the part that is cut and cannot pass for the hint (its
  control and Unicode format characters are dropped). A click, or Enter on the selected row with the sidebar focused,
  starts the program and opens the tab. With `mcp-task-start = at-once` the person's window starts such a worker
  itself, but only for the plain `claude` without permission options; otherwise the hint reads `held · by NAME ·
  at-once ignored · click to start`. The layout does not change when a worker is held or started. Nothing else changes. Reference frame `workers-held`.
- Lessons (stage PL, approved): a Claude Code tab with a correction candidate (§13.11) that no note followed gets one
  dim `✎` at the right end of its sidebar Lead's first line; a click (or Enter with the keyboard) opens the note line.
  It goes when a note is written or three turns later; nothing is recorded by itself. The note line is the palette
  frame: `Correction:` (the candidate it attaches, or "the note alone"), then `Group:` with the known groups filtered
  as typed and the typed name as a new one, Tab marking an incident, Enter keeping it, Esc keeping nothing. The
  sidebar's Lessons section (after Workers; shown when the repository has lessons or a `docs/RULES.md`) has one title
  line with the counts read from the files, an `encode: <group>` line for each group waiting (two open, or one
  incident), a worker's reason when it did not verify, and `all lessons`. The Lessons overlay (over the terminal like
  an agent's record) lists the groups and their lessons, grey only; its keys are ↑/↓, Enter (evidence in the diff
  overlay), `e`, `x`, `m`, `r`, Esc. A hand-over's or an encode's task shows a dim `summary` line in Workers that opens
  its file read-only in the same overlay. Reference frames `lessons-sidebar`, `lessons-note`, `lessons-overlay`; dumps
  `docs/look/pl-*` (wide and narrow, three themes, PT's marks with them).
- Sessions (stage P4, approved): the session browser lists Claude Code's conversations, read from their transcripts,
  over the terminal like the Lessons overlay, grey only. Opened by the person: the palette's `Sessions`, Ctrl+Shift+O,
  or a click (Enter with the keyboard, ↑ from where it starts) on the sidebar's top line, which looks as before (no new line, no mark; when the
  correction mark `✎` shows, that line opens the note line as before). Two head lines (the count, hidden ones, the
  keys), then groups: `Pinned` first, then one per project (the folder the conversation started in), most recent first
  inside a group; a worker's conversation folded under its coordinator's (`↳`). One row: the name (haetty's, then
  Claude Code's `/rename` title, its generated title, the start of the first prompt; `(no name)`), the branch, then
  fixed columns: last activity, state (`open`, `detached`, `closed`, `integration off`), model, tokens, `▸ N agents`
  (→ unfolds the subagents, kind and age only). Below 90 columns the branch, the model and the agent count go (a `▸`
  stays). No message body is shown. Keys: ↑/↓, PageUp/PageDown, Home/End, Enter (its tab, or continued in a new tab),
  `f` fork, `r` name, `p` pin, `h` hide, `.` show hidden, `d` last change (the diff overlay), →/← fold, `/` filter
  (typed text goes to the filter until Enter or Esc), Esc (the filter first, then the overlay). Reference frame
  `sessions-overlay`; the sidebar keyboard starts on the row it started on before, so `sidebar-focus` is unchanged; dumps
  `docs/look/p4-sessions-*` (wide and narrow, three themes, the filter).
- Connections (stage P5, approved): what Claude Code has connected for the active tab's project, read from its own
  files and never written (`haetty_cc::toolset`): the MCP servers by scope (local, project, user; name, scope,
  transport, `state unknown`, since a state is known only by starting the server), the numbers of skills, commands,
  subagents and enabled plugins, the hook events with their handler counts (names only, no command, URL, header or
  environment value). Over the terminal like the session browser, grey only. Opened by the palette's `Connections`
  (no default key: `keybind = …=connections`) or a click on the sidebar's Tools section. Two head lines, the groups
  `MCP servers`, `Claude Code`, `Commands` (`Check every server's state`, `Add a server…`, `Install haetty's server` or
  `Remove haetty's server`), and on the last row the command Enter runs: Claude Code's own (`claude mcp get NAME`,
  `claude mcp list`, `claude mcp add …`, `claude mcp remove NAME --scope S`) in a new tab of the project's folder,
  without haetty's integration and never saved in a tab set; `Add a server…` opens a shell tab with
  `claude mcp add --scope local ` typed, not run. `x` on a server arms its removal (the last row then shows the remove
  command in the strong grey); Enter runs it, any other key disarms. Keys: ↑/↓, Home/End, Enter, `x`, `/` filter, Esc.
  The sidebar's Tools section (after Lessons, before Log; not shown when nothing is connected) has a title with
  `N MCP · N skills`, up to four servers with their scope dim on the right, `+ N more`, and `connections`; every
  line opens the screen. Reference frames `connections-overlay`, `tools-sidebar`; dumps `docs/look/p5-*` (wide and
  narrow, three themes, a removal armed, the sidebar).
- Hosts and SSH tabs (stage P6, approved in PQ): the Hosts screen lists the hosts of the person's `~/.ssh/config`
  (its `Include`s followed; wildcard and negated patterns and `Match` blocks name no host; each host's values from
  `ssh -G`) and the devices of `tailscale status --json` (only when `tailscale` is installed; this machine left out),
  one row per machine: a config host whose resolved name or address is a device's is that device's row. Over the
  terminal like the Connections screen, grey only; an offline machine's row is dim. Opened by the palette's
  `SSH: connect` (no default key: `keybind = …=hosts`). Two head lines (`Hosts · N hosts · <config> and tailscale`,
  the keys), the rows (name, `user@host:port` as `ssh -G` resolved it, `online`/`offline`, `tailscale ssh`, the
  source), and on the last row `Enter runs: ssh NAME`. Enter connects in a new tab, `c` connects and runs the host's
  `ssh-host.NAME.command` (default `claude`), `/` filters, Esc closes. A connection is the system's `ssh` in a tab
  (`-t`, `--`, the host, and a remote command that starts the login shell again with `COLORTERM=truecolor` and
  `TERM_PROGRAM=haetty`, in `ssh-host.NAME.dir` when set; none when the config sets a `RemoteCommand`); haetty adds no option of its own and no forwarding of its own; the one forward is the person's (stage AR4; DESIGN §2
  change, approved 2026-12-21 for this sentence): `f` on a host row (the keys line shows `f: forward a port`) asks for
  `PORT` or `LOCAL:HOST:REMOTE` in the keys line, the last row reads `Enter runs: ssh -L LOCAL:HOST:REMOTE NAME (in a new
  tab)`, Enter runs exactly that as a plain tab named by it, and Esc goes back. An SSH tab (any tab whose program is `ssh`) shows its host dim after
  the name in the tab bar (the name gives way first), and its sidebar lead is the host, `ssh` dim and `remote: no
  integration (P7)` dim instead of the folder and git lines. When `ssh` ends with its connection error (255), the tab
  stays — also as a window's only tab — and while it is active the bottom row's hint place shows `connection lost ·
  Enter to reconnect` (dim, right-aligned, where any hint shows; no row is added); Enter starts the same connection in
  the same place. Reference frames `hosts-overlay`, `ssh-tab-lost`; dumps `docs/look/p6-*` (wide and narrow, three
  themes, a dropped tab with the sidebar).
- Remote-daemon tabs (stage R2, approved in STAGES "R, T and D"; design/14 §14.8): on the Hosts screen a host with
  `ssh-host.NAME.daemon = yes` says `Enter opens: a tab of NAME's haetty (ssh NAME haetty bridge)` on its last row,
  and Enter (or `c`) opens a tab of that host's daemon instead of an SSH tab. Such a tab shows its host dim after the
  name in the tab bar, as an SSH tab does (the same mark, no accent), and its sidebar lead is the host and the remote
  folder's name dim (no git lines: those files are not here until R3). While its host's connection is down the tab
  keeps the last screen it had and the bottom row's hint place shows one dim line, right-aligned, where any hint
  shows (no row is added): `connection lost · reconnecting`; `HOST: connecting` before the first connection;
  `HOST: <ssh's question>` while ssh asks for a password, an OTP or a host key on the tab's line (what the person
  types goes to ssh only, never shown or kept); `HOST: <why> · Enter to retry` after a refusal that will not change.
  A key typed meanwhile is not sent and the hint says `not sent: HOST is not connected`. Reference frames
  `remote-tab-lost`, `remote-tab-asks`; dumps `docs/look/r2-*` (three themes).
- The tailnet way (stage TS, DESIGN §2 change, approved TS-4 by the person 2026-12-13; design/14 §14.14.5): Enter on an
  online Tailscale device row first connects to the daemon on that machine's tailnet address (the last row says
  `Enter tries: HOST's haetty on the tailnet first, then ssh HOST`; the Hosts screen's note says `trying HOST on the
  tailnet…` for the few seconds that takes). A tab reached that way shows a dim `ts` after the host in the tab bar
  (`pauli ts`, no accent), and the host's Hosts row shows a dim `ts` after `online` while the window's last connection
  to it went that way. The daemon's refusal is the tab's line, dim, in the hint place: `refused by HOST: REASON`
  with `· retrying` while it may change (`whois failed`) and `· Enter to retry` when it will not (`not allowed`,
  `tagged`, `shared`, `other user`); on a host without an ssh bridge another version says `HOST: remote haetty X
  (protocol N), here haetty Y (protocol M) · update haetty on HOST` instead of offering `haetty remote install`.
  Reference frames `remote-tab-ts`, `remote-tab-refused`, `remote-tab-update`, `hosts-ts-row`.
- View-only tabs (stage TV2, DESIGN §2 change; design/20 §20.3.4): a tab whose link to the device is a `View` client
  (the device allows this window to watch, not to type) shows a second dim word after `ts` in the tab bar (`pauli ts
  view`, no accent). A key typed in it, or a paste, is not sent and the hint says `view only · on HOST: haetty tailnet
  allow THIS --input` (THIS is this machine's tailnet name; the command is run on HOST by the person). The session is
  drawn at the session's own size, clipped at the right and bottom or padded with blank cells; the window never
  resizes it. Nothing else changes: no accent colour, no pop-up, no sound. Reference frames `remote-tab-view`,
  `remote-tab-view-hint`.
- The sudo confirmation line (stage KC2, DESIGN §2 change, approved by the person 2026-12-27: the line as drawn;
  design/22 §22.4 and §22.8): while a `haetty sudo` request waits for the tab that is shown, the bottom row's hint
  place shows one line, right-aligned, where any hint shows (no row is added; it is painted over a hint):
  `sudo on HOST as USER: COMMAND WORDS · touch the key to run · Esc: refuse`, with ` in FOLDER` after the user when
  the request comes from a remote tab without `--host`. `HOST` is the stored item's host word: the name ssh
  connects to, with `:PORT` when the port is not 22 (`sudo on testhost:2222 as tester: …`; approved by the person
  2026-12-27). `sudo on HOST as USER` and its colon are in the question
  colour, the command in the strong grey, the folder and the keys in the normal grey, on the bar grey. The command
  is shown word for word as it would run, quoted where a shell needs it, and never cut: when the one line does not
  fit, the row above takes `sudo on HOST as USER · touch the key to run · Esc: refuse` (right-aligned) and the bottom
  row the command alone from the left edge; a command that does not fit that row either gets no line and is refused.
  No key of the keyboard confirms (no `y`, no Enter): Windows' security-key window opens after the line has been
  seen for half a second in the focused window, and is taken back when the line is no longer drawn (another tab, a
  panel, the palette). Esc refuses. In a window without focus the line ends `· waiting for this window` (normal
  grey) and the key is not asked. After a request ended without a touch that counted (its requester went away,
  2 minutes passed, Esc, the security-key window ended without an answer, or the request was dropped because its
  line did not fit the window, item 102, approved by the person 2026-12-29), the next request in that window
  within 10 minutes, whichever tab asks, is drawn at once and ends `· a new command · the key is asked in N s ·
  Esc: refuse` (normal grey) in the place of the keys, in the row above as well when the line takes two rows: the
  security-key window opens only after that line has been seen in the focused window for the whole time without a
  break, 5 s after the first such end, then 10, 20, 40 and at most 60 s. `N` counts down by the second and starts
  anew when the line is covered or the window loses focus; a window too narrow for that line refuses the request
  as it refuses a command too long to show. Only a touch that counts, or 10 minutes without such an end, brings
  the half second back. (Approved by the person 2026-12-29: way (a) of item 86, a wait after an end without the
  person's act, 5 s doubled up to 60 s, shown on the line; and item 95, only the touch ends the wait, and the
  count is the window's, not the tab's. The words `a new command · the key is asked in N s` were proposed with way
  (a); that `· Esc: refuse` follows them is the builder's reading, and the person has not seen the line drawn.)
  While the command runs the line ends `· running` (normal grey; Esc does not stop
  it). After the end the line stays, dim, until the next key: `· ran, exit N`, `· ran, exit code not read` (the
  command's end was seen and its code was not), `· refused`, `· not confirmed in 2 minutes`, `· may have started; its
  end was not seen` (a run that was cut short; the recorded word is `interrupted`), `· the stored password was
  refused` with those words in the question colour, or one of the failures that are known only after the touch (texts
  approved by the person 2026-12-27): `· HOST cannot be reached`, `· cannot log in to HOST without a question`, `· the
  login to HOST was not finished in 60 seconds (touch the security key when it blinks)`, `· no host key is stored
  for HOST yet`, or `· the host key of HOST is not the stored one` with those words in the question colour; no other
  result takes that colour. Every other failure of a run ends the line `· refused`. A request that is refused before
  the touch draws the notice row below or nothing. No sound, no pop-up of haetty's own and no animation; no
  reference frame is recorded yet. In this version a shipped build ends the request after the key's
  answer as `· refused` (design/22 §22.4, "The state of the run").
- The sudo notice row (stage KC2, DESIGN §2 change, approved by the person 2026-12-27: the row, its sentences and
  the form without the host's name; design/22 §22.4, "What a refusal says, and to whom"): when a window refuses a
  `haetty sudo` request before the touch, the place of the confirmation line shows one sentence that says why, for
  the person: right-aligned on the bottom row of the tab that asked, all of it in the dim grey on the bar grey, no
  `sudo on …` head, no command and no keys. It asks nothing, opens no security-key window and takes no key: the
  next key in that tab takes the row away and goes to the tab's program as it is, Esc included. It has no time
  limit. A request that fits replaces it with the confirmation line, and a later refused request replaces its
  sentence. It is not drawn while a confirmation line or its result is shown (that request's line stays), under a
  panel, the palette or an overlay, or in another tab. The sentences: `sudo runs on Linux or a Mac; name a host with
  --host`, `the host of the request is not a name haetty sudo takes`, `the host of this tab is not a name haetty sudo
  takes`, `sudo runs on Linux or a Mac, and HOST is set as a Windows host`, `this machine has no system ssh`, `haetty
  sudo starts from a window on Windows only, for now`, `the command cannot be shown as it would run`, `the folder of
  the request cannot be shown as a path of that host`, `the password store has not been made`, `no sudo password is
  stored for HOST`, `no sudo password is stored for USER on HOST`, `more than one sudo user is stored for HOST; name
  one with --host USER@HOST`, `no host key is stored for HOST yet`, `the command is too long to show`. A sentence is
  never cut and a name is never shortened: where a sentence with the host's name does not fit the window's width,
  the row says it without the name (`… and that host is set as a Windows host`, `no sudo password is stored for
  that host`, `no sudo password is stored for USER on that host`, `more than one sudo user is stored for that host;
  name one with --host USER@HOST`, `no host key is stored for that host yet`), and where that does not fit either,
  nothing is drawn. A request that the daemon refuses before it asks a window shows nothing in any window. No accent
  colour, no sound, no animation; no reference frame is recorded yet.
- Processes (stage TM, DESIGN §2 change, approved TM-2 by the person 2026-12-13; design/16 §16.5): the palette's
  `Processes`, Ctrl+Shift+K or a click on the sidebar's `processes` line opens an overlay over the terminal, like the
  Connections screen, grey only: a head line (the tab, the count), a keys line, one reserved line for what `x` did, a
  column head (`name pid cpu mem`, `command` for the machine you control), the tree of the session's processes (the
  program's children indented, the ones found by the session's marker last, marked `left`; the session's own program
  marked `top`), and a last line that says processes that cleared their environment and left the session are not
  listed (Windows: every process of the session's job is listed). The daemon of the tab's machine reads the list once
  a second while the overlay is open and never otherwise; the command line is shown only to Control and is in no log.
  `x` on a row ends it as the person's own key: the line says `TERM sent to NAME (PID) · x again within 5 s: KILL`; a
  second `x` within 5 s says `KILL sent to NAME (PID)`; on Windows `NAME (PID) ended at once (TerminateProcess)`; a
  refusal is `not ended: REASON` (the line stays until the next key, no pop-up, no sound). On the `top` row `x` only
  says to close the tab. The sidebar gets one dim line, `processes  N` with `AGO ago` at its end, only for a tab whose
  overlay was opened and read since the window started: it shows the count of the last read while the overlay is open
  and the age of that read after it closes; nothing is read for it. No accent colour; a tab never shown the overlay
  has no such line, so existing frames are unchanged. Reference frames `processes-list`, `processes-term`,
  `processes-refused`, `processes-sidebar`.
- Fleet (stage FL, DESIGN §2 change, approved FL-1 by the person 2026-12-14; design/16 §16.3): the palette's `Fleet` or
  Ctrl+Shift+F opens an overlay over the terminal, like the Processes screen, grey only. Head line (machines, rows), a
  keys line, one reserved line for what `s` showed, then the waiting line and one block for each machine. The waiting
  line reads `Waiting for you · N · MACHINE: TAB (STATE) · w: next (K/N)`, or `Waiting for you · nothing`, dim then; it
  counts the tabs that ask, the asks addressed to the person and the workers that need review, on this machine, on
  connected machines and in SSH tabs, and Enter on it goes to the one it names. A block starts with a heading
  `▾ NAME · connected · protocol N · R rows` (`▸` when folded; `this machine` for the window's own; `as of HH:MM UTC`
  in place of `connected` for a machine that is not connected, which shows the last list it gave, never counted in the
  waiting line; `no daemon: open tabs only` for a host without the daemon, with only its open SSH tabs). A row is a
  glyph, the state in words (`asks you`, `needs review`, `blocked`, `working`, `background`, `idle`, `done`, `ended`),
  the title, ` · N proc` once read, and the question's first line or `why: …` for a blocked worker; waiting rows come
  first and are bold. At most 200 rows for a machine, then `… N more not shown`. Keys: ↑/↓ select, Enter goes to the
  tab (or attaches the machine's session, or opens that host's tab as R2 does, its login questions waiting on the
  tab's line), `s` shows the row's summary on the reserved line, `z` folds a machine, `w` the next waiting row, Esc
  closes. The window reads only while the screen is open: every 2 s, one question at a time for each machine, and
  never opens a connection or a login. No accent colour, no sound, no pop-up; a tab never shown the screen is
  unchanged, so existing frames are unchanged. Reference frames `fleet-list`, `fleet-waiting`, `fleet-as-of`,
  `fleet-folded`. With `tailnet-discover = on`, a device of the person that refused or did not answer is one more
  heading line, grey, with no rows, ending in `not allowed · on NAME: haetty tailnet allow THIS`, `haetty X (protocol
  N) · update haetty on NAME` or `no haetty answered on the tailnet` (stage TV1, the person 2026-12-24, item 33 (a);
  frame `fleet-tailnet`).
- Choosing a machine (stage AD, DESIGN §2 change, approved AD-1 by the person 2026-12-14; design/16 §16.4): three small
  additions and nothing else. (1) The sidebar's Log section gets one line when `haetty task new` or `haetty handoff`
  with `--host any:A,B` started something from that tab: `chose pauli: 1 worker, load 0.2`, grey like the other Log
  lines, with the age on the right; a `--dry-run` leaves none, and a tab that never dispatched has no such line, so
  existing frames are unchanged. (2) The palette's `Dispatch to HOST again` opens a list of the hosts that carry a "not
  now" mark (`pauli  not now (a worker did not start: t7)`), Enter lifts the mark of the selected one and the hint says
  `dispatch to pauli is on again`; with no mark the list says `No host has a "not now" mark.` Nothing opens by itself.
  (3) On the Fleet screen a host that carries a "not now" mark gets one dim text after its heading on the same line,
  in the existing grey, `pauli: not now (a worker did not start: t7)`, cut at the width; the heading keeps its line and
  its colour, a host without a mark looks as before, and the text is read from the dispatch state only while the
  screen is open (the person's decision 2026-12-16, "Item 8: include the \"not now\" indicator on the Fleet screen in
  AD-1"). There is no new colour, sound or pop-up, and no layout change. Reference frames `dispatch-log`,
  `dispatch-palette` and `fleet-not-now`.
- Tailscale on the Hosts screen (stage T1, approved in STAGES "R, T and D", decision 14 (a); design/14 §14.11): with
  `tailscale` installed a third head line, dim, says this machine's state from `BackendState` and the exit node in use
  (`tailscale: Running · exit node NAME` / `· no exit node`; `tailscaled not running · start it: sudo systemctl start
  tailscaled` when the read fails; `tailscale: in use by another account` when the failed read says `in use by`, that
  is when another Windows account uses the service (DESIGN §2 change, approved 2026-12-19: this one line for this one
  case)), and the keys line adds `p: ping · u: up/down · x: exit node`. An offline device's
  row adds `last seen YYYY-MM-DD` after `offline`; `p` on a device row puts the ping's answer (`ping: direct 3ms`,
  `ping: relayed (DERP sin) 45ms`, `ping: no answer`) in that row's state place until the screen closes. `u` arms
  `tailscale down` (Running, Starting) or `tailscale up` (any other state): the last row turns from dim to the strong
  grey and reads `Enter runs: tailscale down (in a new tab)`; Enter runs it, any other key disarms. `x` replaces the
  rows with the exit-node list (`Exit node · N devices can be one`, `no exit node` first, the one in use marked `·
  in use`); the last row shows `tailscale set --exit-node=NAME` for the selected one and Enter runs it, Esc goes back.
  A change runs in a new tab (a plain one-off tab named by its command) where `sudo`'s password or Tailscale's login
  URL is the person's; when its command ends, `status` is read again, and if it said it needs root ("access denied")
  the next change is shown as `sudo tailscale …` and run as `sudo` with tailscale's full path (Linux; Windows has no
  sudo, a UAC prompt is the person's). Nothing of the admin console. No accent colour. Reference frames `hosts-overlay` (the line and the
  keys), `hosts-exit-node`; dumps `docs/look/t1-*` (wide and narrow; armed and the exit-node list wide; three themes).
- OSC 7501 marks (stage P-R1, approved with T1; decision 21; `docs/upstream/rex-program-status.md` §4): with
  `program-status = on` (default off) the engine answers `OSC 7501 ; ?` and keeps a program's latest record. An SSH
  tab (not a remote-daemon tab, not a hooked tab: those keep the hooks as the only source) shows the existing marks
  from it: `blocked` the attention `?`, `done`, `idle` and `error` the waiting `●`, `working` and `clear` none; its
  sidebar lead says `remote: OSC 7501 status` dim instead of `remote: no integration (P7)`. Observation only: no input
  hold, no key refused, nothing run because of a sequence, the `msg` never logged or recorded. Reference frame
  `ssh-tab-status`; dumps `docs/look/t1-ssh-tab-status-*`.
- Console host (stage PW, approved 2026-12-03; Windows only): a tab whose session runs in Windows' own console host,
  because the ConPTY haetty ships could not be written or loaded, gets one dim `†` after its number in the tab bar,
  beside the observable `◦` and the messages' `✉` (no accent). The host never changes while a session lives, so the
  mark is there from the tab's first frame to its last and nothing moves with it. With one tab there is no tab bar
  and so no mark; `haetty status` names the host under such a session (one line), and `status --json` gives every
  session's `pty`. A line in the status row was not taken: a shell tab has no status row and none may be reserved
  for it (above), and a row that appeared for this would be a layout change. Reference frame `tabs-console-host`
  (Windows); no Linux session has the fact, so no Linux frame changes.
- Git (stage G1, DESIGN §2 change, approved for G1 only by the person 2026-12-24; design/19 §19.8): the palette's
  `Git` (action `git`, no default key) opens an overlay over the terminal, like the Processes screen, grey only. A head
  line (`Git · N repositories · M with changes`, `reading K of N` while the states are read, and `git-repos: K folder(s)
  not in a repository` when the setting names such), a keys line, one reserved line (`reading the diff…`, or why a tab
  did not open), then two columns split by a dim `│`. Left: the repositories of open tabs, of tasks and their
  worktrees, of `mcp-task-repos` and of `git-repos`, a worktree indented under its repository, each with its branch,
  `↑N`/`↓N` against its upstream and its changed, unmerged and untracked counts, or `not read: REASON`. Right: the
  selected repository's name and folder over its log, the newest 200 commits (short id, date, subject, refs in
  brackets). Below 72 columns only the focused column shows. Keys: ↑/↓, PageUp/PageDown, Home/End; Enter or → goes to
  the log, Tab switches, ← or Esc goes back to the repositories; Enter on a commit shows its diff against its first
  parent, `d` the working tree's diff, `t` opens a new tab in the repository and closes the screen, `f` (stage GF, the
  person 2026-12-24, waiting item 31 (a)) opens a new tab in the repository that runs `git fetch --all --prune` and
  closes the screen, so any login prompt is git's own in a terminal the person sees, `r` reads again, Esc closes. A diff is the diff view's drawing over the whole screen, its header naming `commit ID`, its last line the
  keys that work there; Esc goes back to the list. Read only: the installed `git` (`status`, `log`, `diff-tree`,
  `cat-file`), at most four at a time, each with the runner's limits, only while the screen is open; the screen itself
  runs no network command (fetch only in its tab), no write, no credential (design/19 §19.4). No accent colour, no sound, no pop-up; a window never shown the screen is
  unchanged, so existing frames are unchanged. Reference frames `git-list`, `git-log`, `git-commit`, `git-narrow`
  (GF changed the keys line of `git-list`, `git-log`, `git-narrow`).
  G2 (stage G2, the person 2026-12-24, waiting item 31 (b): design/19 §19.8's G2 scope; DESIGN §2 change approved
  for that scope): the log draws a commit graph left of each commit, one row per commit (`●` a commit, `○` a merge,
  `│ ─ ┐ ┘ ├ ┤ ┼` its lanes, at most 8 lanes then `…`), dim grey. `c` opens a third right-hand column, the selected
  repository's changes: `Staged (N)` and `Not staged (N)` with each file's letter (`M A D R U ?`); Space stages or
  unstages the selected file, `+`/`-` all of them, Enter shows the file's diff (staged: HEAD to index; not staged:
  index to working tree) in the diff view's drawing, where `]`/`[` select a hunk (its `@@` row strong grey with `›`,
  the last line `hunk K of N`) and `s` stages or `u` unstages it. `c` there types a one-line commit message on the
  reserved line (`commit message: …▏ · Enter: commit · Esc: cancel`), `a` an amend with the last subject; a refusal
  or git's first error line goes on that line. Writes: the installed `git` (`add`, `restore --staged`, `rm --cached`,
  `apply --cached`, `commit -F -`, `commit --amend`), each on its own thread with a deadline, never forced, nothing
  discarded, the hooks run. `b` opens the branches column (local branches, the current first with `*`, each with
  its upstream, `↑N`/`↓N` or `gone`): Enter switches, `n` creates and switches, `m` renames, `D` deletes after a `y` on
  the reserved line (`git branch -d` only). `w` opens the worktrees column (the main first, `locked`/`prunable`):
  Enter lists and selects one, `t` opens a tab there, `n` adds one for a new branch at `<parent>/<repository>-wt/NAME`
  (or `-worktrees/NAME` where that would be inside another worktree; the path shown before Enter), `D` removes a
  linked one after a `y` (`git worktree remove`, never forced: a worktree with changes stays). Branch names are checked
  with `git check-ref-format --branch` first. Reference frames `git-changes`, `git-hunk`, `git-branches` (new);
  `git-list`, `git-log`, `git-narrow` changed (graph, keys line).
  G3 (stage G3, the person 2026-12-24, waiting item 32 (a)–(e): design/19 §19.8's G3 scope; DESIGN §2 change
  approved for that scope): `p` opens a new tab in the repository that runs `git pull --ff-only` and `P` one that
  pushes the current branch to its upstream (`git push REMOTE BRANCH:UPSTREAM`), each closing the screen, so any
  login prompt is git's own in a terminal the person sees; a branch without an upstream first asks on the reserved
  line (`push BRANCH to REMOTE and set it as upstream? y: push`, then `git push -u REMOTE BRANCH` in the tab).
  Nothing of the force family, no `--delete`, no `+` refspec. In the branches column `M` merges the selected branch
  into the current one (`git merge --no-edit`) and `R` rebases the current one onto it (`git rebase`), each after a
  `y` on the reserved line, on a thread; a repository with a merge or rebase open shows `merging · ` or `rebasing · `
  before its branch. A conflict leaves the operation open and opens the conflicts column (`x` opens it too): a banner
  (`merging: N file(s) in conflict`) over the unmerged files (`  U path`); `A` aborts after a `y` (`merge --abort` /
  `rebase --abort`), `C` continues once no file is left (`commit --no-edit` / `rebase --continue`, with
  `GIT_EDITOR=true`). Enter on a file opens the conflict view over the whole screen: each conflict's ours and theirs
  side by side, `o` or `t` writes that side for the selected conflict into the file, `a` marks the file resolved
  (`git add`) once no marker of any kind is left, `b` shows the common base (a third column, or a block under each
  conflict on a narrow screen; a note when the file has none), `e` opens a tab with the person's editor on the file
  (free editing there) and closes the view, Esc goes back. Before `o`, `t` or `a` the file is read again, and a file
  changed since the view was read is refused (`the file changed: read again (Esc, Enter)`). The abort asks
  `abort the merge? edits in the files in conflict are lost · y: abort` (or the rebase). Reference frames `git-conflicts`, `git-conflict` (new); the keys lines of `git-list`, `git-log`,
  `git-narrow`, `git-changes`, `git-branches` changed (`p/P: pull/push`, `x: merge`, `M`, `R`).
  G4 (stage G4, the person 2026-12-25, waiting item 33 (a)–(b): design/19 §19.8's G4 scope, the open choices as
  recommended; DESIGN §2 change approved for that scope): `H` in the repository list opens the Hubs column, which lists
  the open pull requests (GitHub) or merge requests (GitLab) of the repository's hub remote through the installed `gh`
  or `glab` (`--json` / `--output json`, at most 30, never an API from haetty). The hub remotes come from `git remote -v`
  (git applies `insteadOf`; any `user[:password]@` is dropped before anything is kept): github.com goes to `gh`,
  gitlab.com to `glab`, any other host only when it is named in the file-only setting `git-github-hosts` or
  `git-gitlab-hosts`; nothing of gh's or glab's own configuration or login is read, no `auth` command is ever run, and
  a login the tool needs is shown as `run gh auth login in a tab` (display text). A banner (`GitHub · pull requests ·
  3`, with `· 1/2 remotes` when the repository has several) is followed by one row per item (`#12 title · author ·
  branch`, `draft ·` before the title of a draft; an issue has no branch). `↑↓` move; Enter (or `o`) opens the item in
  the browser, only a link on the hub's own host (`https://` or `http://`), else `the link is not on this hub`; `C`
  checks a pull or merge request out after a `y` on the reserved line (`check out pull request 9 into branch
  hub-pr-9? y: check out · other key: cancel`), refused first on a repository with changes (`commit or stash your
  changes first`), on a thread with `gh pr checkout N --branch hub-pr-N -R HOST/PATH` (`glab mr checkout`, branch
  `hub-mr-N`), never forced; `n` opens a tab in the repository running `gh pr create` or `glab mr create` and closes
  the screen (nothing is created from the screen, and no issue is created at all); `i` toggles between pull or merge
  requests and issues of the same remote, `s` goes to the next hub remote, `r` reads again, `←` goes back. The hub is
  read only on `H`, `i`, `s` and `r`: not on opening the screen, on a timer, or while the column is closed. A missing
  tool, a login need, a limit passed (20 s for a list, 60 s for a checkout) or the tool's own failure line is a line
  on the reserved row, never a dialog. The repositories' keys line becomes `Enter: log · c: changes · b: branches · w:
  trees · d: tree · f: fetch · p/P: pull/push · x: merge · t: tab · H: hubs`; the Hubs column has its own (`↑↓ · Enter:
  browser · C: checkout · n: new in a tab · i: pulls/issues · s: next remote · r: read again · ←: back`). Reference
  frames `git-hub` (new) and `git-list` changed (the repositories' keys line); `git-narrow`, approved too,
  shows the log column's keys and stays unchanged.
  G5 (stage G5, the person 2026-12-25, waiting item 34 (a)–(c): design/19 §19.6 and §19.8's G5 scope, protocol 34;
  DESIGN §2 change approved for that scope): after the local repositories, a dim header row for each host whose
  daemon link (`ssh-host.NAME.daemon = yes`) is up or was up in this run (`pauli · connected`, `· reading` while its
  states are read), not selectable, with that host's listed repositories below it, a worktree indented under its main,
  each with its branch and counts as a local row, in the same greys. The rows are the repositories the person listed on
  that machine (`git-repos`, `mcp-task-repos`, its task records and live sessions), read through its daemon
  (`GetGit`, Control links only); the screen never starts a connection. Read only: Enter shows the log, `c` the changes
  (names and states), `b` the branches, `w` the worktrees, `d` the working-tree diff, Enter on a commit its diff; the
  keys line reads `Enter: log · c: changes · b: branches · w: worktrees · d: tree · f: fetch · p: pull · t: tab there · Esc`.
  `f` and `p` open a new tab on that machine in the repository's folder that runs `git fetch --all --prune` or
  `git pull --ff-only` and close the screen, so every prompt is the person's, in a terminal; `t` opens a shell there;
  push is not offered. A write key (staging, commit, branches, merge, rebase, abort, `P`) shows on the reserved line
  `HOST: read only here · t: open a tab there`. With the link down the host's header shows the link's line
  (`connection lost · reconnecting`, or the version line `remote haetty X (protocol N), here haetty Y (protocol M) ·
  update haetty on HOST` for an older daemon), its rows stay dimmed with `as of` before their state and `as of the last
  read` over the log, nothing is asked, and a key that needs the link shows the header's line; when the link is up
  again the host is read once more. The daemon runs only the installed `git`'s read subcommands (`status`, `log`,
  `for-each-ref`, `worktree list`, `diff-tree`, `cat-file`, `rev-parse` for the HEAD check) with the runner's limits,
  and no network command. Reference frames `git-remote`, `git-remote-down` (new); the existing Git frames are
  unchanged, and a window with no connected host draws the screen as before.

### 2.2 Visual rules
- Colours come from one theme (Ghostty's theme format, §3.14); the default
  is **IBM 5153 CGA** (the IBM 5153 colour monitor's CGA colours: `#cecece`
  on `#141414`, colour 3 brown). The terminal's 16 colours, background,
  foreground and cursor are the theme's.
- haetty's own cells (tab bar, status row, status panel, command palette,
  separators, hints) use neutral greys mixed from the theme's background
  and foreground (background, separator, dim, normal, strong), plus one
  accent family used only for state, taken from the theme: waiting = colour
  3, permission/question = colour 9 (also usage ≥ 80 % / ≥ 95 %); the diff
  view tints added/removed lines with colours 2/1, and with `diff-syntax = on` colours the text of a
  known language with colours 3, 2 and 6 and the dim and strong greys (§2.1). Another theme changes
  all of them. Idle screen shows no accent colour: syntax colours show only while a diff is on screen.
- One font, one size everywhere; hierarchy by weight and dimming only. State
  glyphs (● ✓ ✗ ? -) instead of icons.
- Space instead of boxes; where a separator is needed, a 1 px low-contrast
  line. No shadows, gradients or rounded boxes inside the window. The sidebar has the terminal's own background and
  a 1 px low-contrast line on its left; section titles one step brighter (bold), items in the normal or dim grey; its
  only colours are state: an agent waiting for a permission answer shows `?` in colour 9, usage ≥ 80 % / ≥ 95 % as in
  the status line. Nothing in it blinks or animates (a program view's cells are the program's, below); running
  agents' elapsed times change once a second.
- Tab bar: on the terminal's own background (no band); the active tab's
  text in the foreground colour with a thin line of that colour under its
  whole share (the font's stroke: 1 px at 100 %, 2 px at 200 %), other tabs'
  text dim; no accent colour for the active tab; between the tab bar and
  the terminal no line, only space.
- Integrated decorations (`decorations = integrated`; the default on
  Wayland, §3.12): the tab-bar row is the title bar and stays with one tab,
  then showing the window title in the dim colour. Window buttons (minimize
  `–`, maximize `□` / restore `■`, close `×`) are single-colour glyphs on
  the cell grid, dim, the normal text colour under the pointer — close
  included, no accent — on the sides the desktop's window-button layout
  setting names (GNOME: `button-layout`; Xfce: xfwm4's `button_layout`;
  otherwise right). No shadow and no rounded corners are drawn: the
  window is a plain rectangle; what the compositor adds is its own.
- Padding around the grid: at least 10 px left/right and 6 px top/bottom
  (logical px, times the display scale); leftover space spread evenly
  (`window-padding-balance`).
- Key hints appear next to an element when it first shows, not in a resident
  list; a command palette (Ctrl+Shift+P) lists all actions.
- Underlines in the program's text are drawn as it asks: single, double,
  curly, dotted or dashed (SGR 4:x, 21), in its underline colour (SGR 58)
  or else the text's (E5, the user's DESIGN §2 change, 2026-11-08).
- Hyperlinks (OSC 8) have no mark of their own: plain text. Under the
  pointer the link's cells are underlined and the status row's place (the
  bottom row; the top screen row while the pointer is on the bottom one)
  shows the target in the dim colour, scheme and host always whole.
  Ctrl+click opens it with the operating system's default program — `http`,
  `https` and `file` only; another scheme is not opened, and a note after
  the target (which stays in view) says so. A link's text and its target
  can differ, so the target is always shown before a click can open it
  (E5, as above).
- No sounds, pop-ups or animations in haetty's own cells. Notifications: tab marker, and an OS
  notification only when the window is unfocused. One exception the person chooses (stage LY5, approved 2026-12-25,
  design/25 §25.5.5): a program view of the sidebar's panel exists only when the person's own config file names its
  command (`panel-view.NAME.command`, file only) and runs only after the person's Enter on a line showing that
  command. Its cells are that program's, drawn as it sends them like a tab's terminal (§2.5), so they may move; the
  panel's title row, its line and every other cell stay haetty's. The program cannot sound (BEL ignored), notify
  (OSC 9/777/99 dropped), set a title, write the clipboard (OSC 52), open a link, resize or open anything, or change
  the layout. It is drawn at most `panel-view.NAME.fps` (10, at most 30) times a second and not at all while the
  panel is folded or covered, the sidebar is hidden or undocked, or the window is minimised or occluded where the
  platform reports it (X11 and macOS; Windows by its 0×0 size); on Wayland, which reports neither, the capped rate
  continues while minimised. With no program view (the default) nothing in the window moves on an idle screen, as
  before.
- Numbers: fixed width, right-aligned, consistent units, no needless decimals.

### 2.3 Checks (report after implementation)
- Layout changes without user input: 0.
- Accent colours on an idle screen: 0.
- With one tab: no element besides the terminal and the status line (or, from `sidebar-min-cols`, the sidebar; with
  `git-strip = auto`, from 134 columns, the strip).
- Strip and panel (stage LY): the chat's grid never changes with an event (`outer_layout::plan` takes only the
  window, the settings and the person's state); with no program view, 0 cells change on an idle screen; with one,
  only its cells, at most its fps, and 0 while hidden (a minimised window on Wayland is not seen as hidden: there at
  most its fps).
- Sidebar (stage PH): the terminal's grid never changes with an event (`sidebar::docked_cols` takes only the window
  and the settings); greys only on an idle screen and while agents run, the one exception a waiting agent's `?`
  (`sidebar` unit tests; reference frames `claude-sidebar`, `workers`).
- Settings button (§2.4): it adds no layout change (a shell tab's button is drawn over a cell, the session's size
  stays); on an idle screen it is grey (`scripts/e2e/design-2-3.sh`: its Claude Code tab shows the button).

### 2.4 Settings button and settings panel
(Stage PS, the person's DESIGN §2 change, approved 2026-11-16.)
- **The button.** A single-colour `⚙` (U+2699 with VS15; `≡` when the fonts have no single-colour ⚙, §3.16) in the
  dim colour, the normal text colour under the pointer; no accent, no blinking, no animation. Its cell is haetty's
  own (`HAETTY_UI`: `minimum-contrast` does not change it).
  - Claude Code tabs: always in the status row's last column, also while the row is still blank before Claude Code's
    first report. The row's items end two columns earlier; a long row is cut, the button never moves.
  - **The narrow mark** (P9, the person's DESIGN §2 change, approved in advance: PQ, the person 2026-11-21 and
    2026-11-22): while the sidebar is set to dock (`sidebar = auto`, not hidden with Ctrl+Shift+S) but the window is
    narrower than `sidebar-min-cols` (or leaves the terminal fewer than 40 columns), so it only opens over the
    terminal, the status row shows a dim `▐` two columns left of the button, in the existing dim grey and no new
    colour. The row's items then end two columns earlier still. It follows only the window width and the settings,
    never an event; it is not a button. Reference frame `sidebar-narrow`.
  - Other tabs: no row is reserved. The button is drawn over the last cell of the window only while the pointer is
    near the bottom-right corner (the last 6 columns of the bottom 2 rows) and goes when the pointer leaves or a key
    is typed. Never while the program has asked for mouse reports, nor over the palette, the diff view or the panel.
    Drawing it changes nothing else: the session's size, the bytes the program gets and its screen stay as they are.
  - `settings-button = auto | always | never`: `always` keeps one blank row at the bottom of the window in other
    tabs, with the button at its right end, always shown (not beside a docked sidebar, which has the button);
    `never` removes it (Ctrl+, and the palette's "Settings" stay).
- **The panel** opens only from the person: a click on the button, Ctrl+, or the palette's "Settings" — never from
  an event. It covers the screen area like the diff view (the tab bar, the status row and the status panel stay),
  in the panel greys of §2.2: groups on the left (Appearance, Font, Window, Terminal, Claude Code, Advanced), the
  settings on the right; below 64 columns the groups become one line above the list. The selected row has the
  palette's selection grey. Each row: the setting, its value, a dim `•` when it differs from the default, a dim
  "next start" when it applies only then, or the reason in one line when a change was refused. The bottom line
  shows the selected setting's description and its key in the config file. The list scrolls; a window too small
  for it shows no panel.
- **Ignored config lines** (the person's DESIGN §2 change, approved 2026-12-29, item 107): a line of the config file
  that haetty ignores is named in the bottom row's hint place, like any hint, as `config line 12 ignored:
  claude-integration` (with others, `· 2 more` after it) and never with its value: once when the window starts, once
  when the list of ignored lines has changed, at every "Reload config", and on the panel's bottom line when the panel
  opens.
- While the panel is open no key, text, paste or mouse event reaches the program. A tab waiting for a permission
  answer keeps its Ask mark and its input hold (§3.7) unchanged while the panel opens and closes.
- **Updates** (stage PU, the person's DESIGN §2 change, approved 2026-11-16): while a newer release is out (or one
  is installed and waiting for a restart), the button is in the normal text colour instead of dim — not an accent, no
  blinking, no layout change, no pop-up or sound. The panel then lists the group **Updates** first and opens on it
  (otherwise it is last): the version and commit; the new version and its date; the release notes (Enter: a scrolled
  list); Download and install; the progress; Restart now and Later; Roll back to the version before; `update-check`;
  Check now; the last check's time and result; why it cannot be installed here, when so. Restart now and Roll back
  take a second press, after the bottom line said how many tabs close and that programs in shell tabs end; with a
  permission question or a working worker open, the first press selects Later. Only the person's keys and clicks in
  the panel run these (never a program's input, an IPC message or a command line). The palette's "Updates" opens the
  group (a shell-only window shows no button).
- Not in the panel: what changes how Claude Code works (permission modes, models, hooks, `saving-mode`,
  `worker-command`); `claude-integration` (haetty's observing hooks and status line) is the one Claude Code entry.

### 2.5 The program's cells, and the inline diff
(Stage PD, the person's DESIGN §2 exception, approved 2026-11-21.)
- The program's cells are drawn as the program sent them. One exception: Claude Code's edit blocks (the red and green
  lines under `Update(…)`, in the conversation and inside a permission question) may be redrawn side by side, before
  on the left and after on the right, with `inline-diff = split` (the default).
- **The condition.** A block is redrawn only when every visible row of it (line number, mark and text; a long line's
  next rows joined) matches one edit the hooks reported, line by line: PostToolUse's `structuredPatch`, or, while the
  tool waits, the hunks of the PreToolUse snapshot against the tool input. Files changed by a Bash command are not in
  the hooks; for those an edit that the tab's own transcript file records (`bashEditDiff`) counts like a reported
  one. Of that file only these entries are used, up to its last complete line, and nothing of it is logged. No match,
  or two edits that match, and the block shows as Claude Code drew it. A first or last row that does not match (cut
  by scrolling, covered by Claude Code's own label) is left out and the rest must match. Files are not read again;
  files that look secret are not handled; at most 1 ms per frame, over it the frame shows as it was.
- **What changes.** Only the cells inside the rows and columns the block took: the number of rows, the terminal's
  size, the bytes the program gets, the snapshot and what `haetty screen` and Observe clients read stay the same. One
  logical line is one screen row; a line wider than its half is cut with `…`; rows left over are blank. Changed lines
  pair on one row, a line on one side only leaves the other side empty; the changed words get a deeper tint. Colours:
  the diff overlay's tints of colours 2 and 1 and the dim grey, no new colour. A dim `⇄` at the right end of the
  block's header row says haetty redrew it; a click on it turns that block back to Claude Code's shape, a click on the
  file's name in the header opens the diff overlay on that file. In a permission question the option lines and the
  borders around them are never covered.
- From `inline-diff-min-cols` (default 110) columns of program area, a docked sidebar counted; below it, as drawn. A
  new file (Write) and a full deletion have nothing to split and stay as they are. A selection over a redrawn block
  copies the side the drag is on, whole lines, without numbers or the line.
