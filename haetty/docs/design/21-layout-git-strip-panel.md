# 21. The window layout: a git strip, the chat, and a split sidebar with a free panel

**Status: proposed 2026-12-24; decided 2026-12-25: the person approved the fifteen scenes, the DESIGN §2 text of
§21.5.8 and every question of §21.11 (waiting items 36 to 42) with its recommended answer, with the strip and the
panel `off` by default (record `history/2026-12-25-ly.md`). Built stage by stage as §21.9 orders.**
The person's layout in English (their Korean words are quoted in §21.12):

- Top: the tab bar, exactly as today's rule.
- Left: a tall, narrow git graph strip running down the window; it can be widened left and right.
- Centre: the chat (the terminal), using the whole height from below the tab bar to the bottom.
- Right sidebar, top: agents and workers (today's sidebar sections).
- Right sidebar, bottom: "sidebar 2", a free panel the person uses as they like. Changed by the person after the first
  brief: "I'd like sidebar 2 to be usable however the user wants: it could play an ASCII video, show a diagram, a
  to-do list..." The Workflow view is its recommended default view, not its only use.

With the details: the Workflow view is one goal line and the steps as a vertical tree, Enter opens a big graph over
the terminal, it never repeats the agent list, and a selection on one side marks the other; the panel's place is fixed
at the sidebar's bottom with a height the person sets, it folds when its view has nothing to show (only by the
person's action or at a tab's first frame) and gives its room to Files and Log; the strip is attached only when the
chat keeps 80 columns, shows only the graph when narrow and the subjects too when wide, and hands detailed work to the
Git screen (design/19); with panes the two sides follow the focused pane and the narrow-window order follows
design/20.

This is a document only. Pure, screen-independent modules have been started beside it (§21.9, stage LY0: four new
files, `#[cfg(test)] mod` lines in `crates/haetty-gui/src/main.rs`, a `mod` line in `crates/haetty-cc/src/lib.rs`,
`first_prompt` and `one_line` made `pub(crate)` in `crates/haetty-cc/src/convo.rs`, and their sections in
`docs/code/haetty-gui.md` and `docs/code/haetty-cc.md`); no screen element, setting, protocol, reference frame or
protected file changed. Every new screen element is a DESIGN §2
change (§21.5.8), so nothing visible is built before the person approves the scenes of §21.8. Written on kramers,
branch `haetty/layout` from `main` `2790182` (protocol 32), MV1 not merged into it; facts about the code were read
there (paths and lines below; other branches only through `git show`), nothing was run.

## 21.1 The layout

### 21.1.1 Regions

```
 ┌ tab bar (row 0, only from two tabs or with decorations = integrated; §2.1, unchanged) ─────────────────────┐
 │ strip │ chat (the terminal, or MV1's panes)                                  │ sidebar top               │
 │ graph │                                                                      │  Lead, Agents, Files,     │
 │  ●    │                                                                      │  Workers, Lessons, Log,   │
 │  │ ●  │                                                                      │  footer                   │
 │  ●─╯  │                                                                      ├───────────────────────────┤
 │  ●    │                                                                      │ sidebar bottom: the panel │
 │       │                                                                      │  (Workflow by default)    │
 └───────┴──────────────────────────────────────────────────────────────────────┴───────────────────────────┘
```

Schematic, not to scale. Left to right: the **git strip** (with its 1-cell line on its right), the **chat area** (one
terminal, or the panes of design/20 §20.4), the **diff dock** when the person docked it (DF2, unchanged, left of the
sidebar), the **sidebar** (its 1-cell line on its left). The sidebar is split by one dim `─` row into the **top**
(today's sections) and the **panel** (sidebar 2). The chat area always runs from below the tab bar to the last row,
except where §2.1's status row applies (§21.2, C3).

### 21.1.2 Sizes and defaults

All widths include the region's own separator line; all are columns of the window grid.

| What | Setting / state | Default | Range | Changed by |
|---|---|---|---|---|
| Strip on or off | `git-strip = off \| auto` (setting); `git-strip = shown \| hidden` (ui state) | `off` (C12) | — | the config; Ctrl+Shift+B (kept per user) |
| Strip narrow width (graph only) | `git-strip-width` (ui state, set by drag) | 12 (11 graph columns = 5 lanes, then `…`) | 8–19 (`strip_narrow_width`) | drag of its line; Ctrl+Shift+[ selects narrow |
| Strip wide width (graph and subjects) | `git-strip-wide-width` (ui state, set by drag) | 40 | 20–60 (`strip_wide_width`) | drag of its line; Ctrl+Shift+] selects wide |
| Sidebar width | `sidebar-width` (unchanged) | 42 | 24–80 | as today (§13.3) |
| Sidebar docks from | `sidebar-min-cols` (unchanged) | 121 | — | as today |
| Panel on or off | `sidebar-panel = off \| on` | `off` (C12) | — | the config |
| Panel height | `sidebar-panel-rows` (ui state) | 14 rows, title row included (`DEFAULT_ROWS`) | 5 to min(60, sidebar rows − 8) | drag of the split row; `+`/`-` with the sidebar focused |
| Panel fold | `sidebar-panel-fold = auto \| open \| folded` (ui state, for the whole window; §21.5.1) | `auto` | — | Ctrl+Shift+H; a click on the panel's title; the palette's "fold when empty" (→ `auto`) |
| Panel view | `sidebar-panel-view = NAME` (ui state) | `workflow` (else the first view shown) | the registered views | Ctrl+Shift+J (next view); the palette |
| Accepted program commands | `sidebar-panel-confirmed` (ui state: hashes of the command texts the person accepted, §21.5.5) | none | at most 16 | the person's Enter on `run: CMD` |
| Program view rate | `panel-view.NAME.fps` | 10 | 1–30 | the config file |

Two stored strip widths (`outer_layout::StripWidths`): a drag that ends below 20 columns sets the narrow width and
selects it, one that ends at 20 or more sets the wide width and selects it; the keys select one of the two, so a
dragged width is kept across key presses. When the selected wide width does not fit, the strip falls back to the
stored narrow width (§21.2).

Minimums: the chat keeps 80 columns whenever the strip shows (that is the strip's rule, below); the sidebar top keeps
8 rows (`TOP_MIN_ROWS`: the Lead's lines and the Agents title); a folded panel is its title row alone; an unfolded
panel is at least 5 rows. A window too short for both shrinks the panel to 5 rows, then folds it to its title row
(`outer_layout::panel_rows`, `Panel::placed_rows`): that happens only inside a resize the person made.

Why fixed widths: the strip's width must not follow the graph. A new branch adds a lane; if the width followed the
lanes, a commit (an event) would resize the chat (§2.1, R1 below). So the strip has two widths the person sets and
nothing else; lanes past the width are cut with a dim `…`. That cut is new code in the strip: `gitgraph.rs` puts a
`…` only past `MAX_LANES = 8` lanes (16 columns, lines 110–118), so a 5-lane cut at 11 graph columns needs its own
cut at the strip's width.

## 21.2 The rules

- **Events never change the layout** (§2.1, kept unchanged). Every region above changes size or appears only by the
  person's act: a window resize, Ctrl+Shift+S (sidebar), Ctrl+Shift+B (strip), Ctrl+Shift+[ / ] and a drag of the
  strip's line, a drag of the panel's split row or `+`/`-`, Ctrl+Shift+H (fold), Ctrl+Shift+J (view), the diff key
  with `diff-dock = auto`, a split or close of a pane, the tab count changing the tab bar (as today), and, under
  `sidebar-panel-fold = auto` with a built-in view, a tab switch or pane focus change showing that tab's first-frame
  fold (§21.5.1). A commit, a new branch, a workflow appearing or ending, an agent starting or ending changes what a
  region shows, never its size.
  The single place that decides is one pure function (`outer_layout.rs`, §21.9) whose inputs are the window size, the
  settings and the person's state; it takes no session data, which is how the rule is checked (a unit test walks the
  inputs; the existing check "Layout changes without user input: 0" of §2.3 keeps its meaning).
- **Who changes what.**

| Region | Its size changes on | Its content changes on |
|---|---|---|
| Chat area | window resize; any person's act in the row above that changes a side region | the program (drawn as sent, §2.5) |
| Strip | window resize; Ctrl+Shift+B, [, ], drag; the person opening the diff dock (C4) | the tab's repository (folder change, turn end, window focus; §21.4.4) |
| Sidebar | window resize; Ctrl+Shift+S; sidebar wider/narrower | as today |
| Sidebar top / panel split | panel drag or `+`/`-`; Ctrl+Shift+H; a tab's first frame, and a tab switch or pane focus change to a tab decided otherwise (only under `auto` with a built-in view, §21.5.1) | as today / the view's data |
| Diff dock | the person's diff key, tab switch, settings panel (DF2, unchanged) | the diff |

- **The 80-column chat rule.** The strip shows only while every chat pane keeps at least 80 columns after it:
  `need` is 80 for one pane, `max(80, pane-min-cols)` for two rows and `2 × max(80, pane-min-cols) + 1` for two
  columns (161 with the default 80). MV1's `need_cols(split, min)` (`panes.rs:347-352` on `haetty/mv1`) cannot be
  used alone: it returns 0 without a split, because there it only decides whether the sidebar docks beside panes (one
  pane keeps the 121 rule). LY0a's `outer_layout.rs` therefore has its own `strip_need(split, pane_min)`, which is
  `CHAT_MIN_COLS` (80) without a split and MV1's formula with `max(pane_min, 80)` per pane otherwise (`pane_need` is
  MV1's formula unchanged). When LY1 moves to MV1's `panes.rs` it keeps that floor (`strip_need`, not `need_cols`
  alone), and LY0a's unit test that the strip never leaves the chat under `strip_need`
  (`same_input_same_output_and_every_column_accounted`) stays. Below `need` the strip is not drawn: first its
  subjects go (the wide width falls back to the stored narrow width), then the strip.
- **The 121 rule** stays (C1). At 121 columns the docked sidebar leaves the terminal 79 (design/13 §13.3 item 2), so
  the strip cannot fit there and does not show; it shows from 134 columns (12 + 42 + 80). Today's 121-column frames do
  not change.
- **The status row** (C3). While the sidebar is docked a Claude Code tab has no status row, so the chat really runs to
  the last row. When the sidebar is not docked (narrow window, or hidden by the person), §2.1's status row comes back
  under the chat column only, reserved from the tab's first frame; the strip, if shown (only when the person hid the
  sidebar, below), keeps the full height beside it. The person's "the chat uses the whole height" yields to §2.1 in
  that one case, because context use and rate limits would otherwise be visible nowhere.
- **The diff dock** (C4 (b), recommended). The dock's own rule is unchanged (`dock_width(window, sidebar, split)`,
  `app.rs:3762`: it docks only while the program keeps 80 and the panel `diff-split-cols`; today's threshold of 222
  columns stays). The strip is computed after the dock from what the program has left: opening the dock may narrow the
  strip to graph only or hide it for as long as the dock is open, inside the same single resize the person's key
  makes, and the strip comes back on close. Alternative (a): count the strip first and let the dock fall back to its
  overlay; simpler, but turning the strip on raises the dock threshold (to 234 with the narrow strip).
- **Overlays** (the diff overlay, agent records, the Git screen, Fleet, Processes, the big workflow graph of §21.5.2)
  cover the chat area only, as today they cover `cols - docked` (`recompose`, `app.rs:2413`): the strip and the
  sidebar stay beside them. The sidebar's narrow-window overlay (Ctrl+Shift+S) is drawn over the right edge as today;
  it hides nothing of the strip because the strip is not shown in a narrow window.
- **The inline diff** (§2.5) counts program columns for `inline-diff-min-cols` (110) after the strip, as it does after
  a docked sidebar.
- **Selection** (§2.1 PX): a drag over the strip, its line, the panel or the split row is not a selection; inside the
  big graph overlay it selects its drawn text, like the diff overlay.

## 21.3 The narrow-window hide order

design/20 decides that side areas go before program areas:

- §20.4.9: "Not enough width for every pane at `pane-min-cols` and the docked sidebar: the sidebar undocks first
  (Ctrl+Shift+S shows it over the panes, as in a narrow window today), then the panes fold to one (§20.4.2). Q6."
- §20.8 Q6, decided "전부 권고대로" on 2026-12-24: "the sidebar undocks before the panes fold (recommended) or the
  panes fold first; `pane-min-cols` 80 (recommended)."
- §20.4.2: "Narrow window (below `2 × pane-min-cols + 1` columns): one pane, the focused one, at full width; a dim
  `1/2` at the right of its tab row says another pane exists".

The strip is a side area of lower rank than the sidebar, so it goes first. As the window narrows:

1. The strip drops its subjects (wide width → narrow width).
2. The strip hides.
3. The diff dock becomes the overlay (only while the person has it open; it outranks the strip, C4).
4. The sidebar undocks (the dim `▐` mark and, in a Claude Code tab, the status row come back).
5. The panes fold to one.

One extra rule keeps the order: the strip shows only while the sidebar is docked or hidden by the person, never while
the sidebar is undocked by width; otherwise a 100-column window would keep the strip and lose the sidebar, which
inverts steps 2 and 4.

With S = 42 (0 when the person hid the sidebar), G = the person's strip width, `need` as in §21.2, D = the dock's width
when open (0 when closed): the strip has width G if `W ≥ G + S + D + need`, else width 12 (graph only) if
`W ≥ 12 + S + D + need`, else it is hidden (`outer_layout::plan`). The table is for G = 40:

| Window columns | One pane (or two rows) | Two panes as columns |
|---|---|---|
| Strip with subjects | ≥ 162 | ≥ 243 |
| Strip graph only | 134–161 | 215–242 |
| Strip hidden, sidebar docked | 121–133 (chat 79 at 121, as today) | 203–214 |
| Sidebar undocked | < 121: `▐`, status row back | 161–202 |
| One pane | — | < 161: `1/2`, MV1's narrow rule |

With the sidebar hidden by the person (S = 0): wide from 120, narrow from 92, hidden below.

## 21.4 The git strip

### 21.4.1 What it shows

- One row per commit, newest at the top, from the row below the tab bar to the last row; the lanes of
  `gitgraph::graph` (`gitgraph.rs:123`) in the dim grey (§2.1 G2: the graph is dim grey), `●` for a commit and `○` for
  a merge as the Git screen draws them.
- **Narrow (graph only, width < 20):** the lanes and nothing else; HEAD's row has its `●` in the normal grey.
- **Wide (width ≥ 20):** the lanes, then the short id (dim) and the subject (normal grey), cut to the width; refs as
  in the Git screen's rows (dim), never coloured.
- No accent colour at any time; no scroll bar; the top row is always the newest commit (the strip does not scroll in
  v1; the wheel over it does nothing).
- A tab outside a repository, a remote tab (until G5's query, C11) or a repository that cannot be read: the strip keeps
  its width and shows one dim line, `not a repository`, `remote: not read here` or `git: could not read`.
- Look: the terminal's background, a 1-cell `│` line on its right (the glyph and grey of the sidebar's separator,
  `sidebar.rs:190-193`), nothing else.

### 21.4.2 Keys and drag

| Key | Action |
|---|---|
| Ctrl+Shift+B | show / hide the strip (per user, saved like `sidebar`) |
| Ctrl+Shift+] | wide (graph and subjects) |
| Ctrl+Shift+[ | narrow (graph only) |
| drag of the strip's line | sets the width; the outline moves while dragging, one resize on release (§20.4.4's rule) |

A drag that ends below 20 columns sets the narrow width, one that ends at 20 or more the wide width; the strip then is
in that state (`StripWidths::drag_to`). Every key is rebindable with `keybind` and is in the palette. Ctrl+Shift+[
and ] are Ctrl+`{` and Ctrl+`}` on a US layout: the chord parser's handling and the Korean layout on Windows are
unverified; the palette always works.

### 21.4.3 Hand-off to the Git screen

A click on a commit row opens the Git screen (design/19, `open_git`, `app_git.rs:59`) on that repository with the
commit selected in its graph (G2). Everything else (staging, branches, fetch, diffs) is the Git screen's; the strip
has no keyboard focus in v1 and no command of its own.

### 21.4.4 What it reads, and when

- Only `git log` through the existing runner: `gitrepos::log(top)` (`gitrepos.rs:213`, `-n 200` with `LOG_FORMAT`,
  line 12) on a thread, as `app_git.rs` already reads the log; the repository found with `gitview::find_top`
  (`crates/haetty-cc/src/gitview.rs:23`). Read-only: no write, no network, no credential (RULES of design/19 §19.4).
- When: when the strip becomes visible (shown, wider, a tab switch, a pane focus change), when the active tab's folder
  or repository changes, when a turn of that tab ends (its `ClaudeInfo` changes from busy to idle), on window focus,
  and at most once every 10 s while shown (design/13 §13.3 item 7's limit for the shell tab summary). Never while
  hidden, never for a tab that is not shown, never on a timer while idle.
- Content changes redraw only the strip's cells; the width never changes (§21.1.2).

## 21.5 Sidebar 2: the free panel

### 21.5.1 The model

- **Views.** The panel shows one **view** at a time. A view has a name, a kind and its settings. Three built-in views
  exist without any setting, like found profiles: `workflow` (§21.5.2), `todo` (§21.5.3), `diagram` (§21.5.4; it is
  empty, and says so on one dim line, until `panel-view.diagram.file` names a file). The person registers more in the
  config file, file only (never from the settings panel, a flag, IPC, MCP, OSC, the environment or a repository file;
  `panelview::Builder::set` refuses every other `SettingsSource`):

```
panel-view.NAME.kind = workflow | todo | diagram | program
panel-view.NAME.command = PROG ARGS      (program only; the word rules of profile.NAME.command)
panel-view.NAME.file = ~/notes/plan.txt  (todo and diagram: a file the person names)
panel-view.NAME.fps = 10                 (program only; 1 to 30)
panel-view.NAME.title = Video
panel-view.NAME.hidden = true | false
panel-view-order = workflow, todo, video
```

  A window starts with the person's last choice (`sidebar-panel-view` in the ui state); when there is none, or it
  names a view that no longer exists, with `workflow`, or the first view shown when `workflow` is hidden
  (`Registry::default_view`). No separate default key: the last choice is the person's default.

- **One active view per window, recommended.** The sidebar is the same for every tab (§2.1, design/13 §13.3 item 1);
  a program view is one process, and switching tabs must neither swap views nor start or stop a program. The
  built-in views show the data of the active tab of the focused pane. Alternative: a view per tab; rejected because a
  tab switch (the person's act, but not one about the panel) would then start and stop programs and change the panel.
- **Switching:** Ctrl+Shift+J goes to the next view in `panel-view-order` (hidden views skipped); the palette lists
  them by title. The choice is saved in the ui state file.
- **Height, fold and view only by the person** (§2.1), with one first-frame rule for folding (C6). The fold is one
  window-wide state, `sidebar-panel-fold`, like the view and the height; only its `auto` value consults a per-tab
  decision:
  - `folded`: the person folded it (Ctrl+Shift+H or a click on the title while it is open); it is folded in every
    tab, now and later, until the person unfolds it. A running program view ends (§21.5.5).
  - `open`: the person unfolded it (the same key or click while it is folded); it is open in every tab, also when its
    view has nothing (it then shows one dim line, e.g. `no workflow in this tab`).
  - `auto` (the default, and the state after the person's "fold when empty" palette entry): at each tab's first frame
    a decision is made once for that tab: folded when the chosen view is a built-in one with nothing to show then,
    open otherwise (a program view, which always has content, gives open). The decision stays with the tab for the
    window's life and is not saved; a workflow that arrives later changes only the folded title row's text
    (`▸ Workflow  5 steps ── Ctrl+Shift+H`: a dim count, the unfold key, no accent), never the fold. The decision
    applies only while the chosen view is a built-in one: with a program view chosen the panel is open in every tab
    under `auto`, so a tab switch never folds a program view and never starts or stops its program.
  - **Under `auto`, a tab switch or a pane focus change can fold or unfold the panel**: the sidebar follows the
    focused tab (§21.7), and that tab's first-frame decision is shown. This is accepted because the switch is the
    person's act, each tab looks the same every time the person returns to it, and no event folds or unfolds
    anything; the person who wants a steady panel presses Ctrl+Shift+H once, which sets `folded` or `open` for every
    tab. The alternative, one `auto` decision for the whole window at its first frame (Q7), never moves the split on
    a tab switch but folds or opens every tab from the first tab's content alone; it is not recommended because the
    person tied the fold to "the first frame of a tab".
  - **Which wins:** the person's action beats the first-frame rule, and the first-frame rule beats every event. Why:
    §2.1's rule is general ("events never change the layout"), and the person restated it for this panel. The cost: a
    resumed tab whose workflow appears after its first frame starts folded and says so on its title row. The first
    frame of a restored tab is its first frame after the window starts.
  - LY0c holds this rule: `Standing { Auto, Open, Folded }` saved as `auto`, `open`, `folded`; Fold, Unfold and the
    palette's "fold when empty" set it for the window; `Panel::folded` consults the tab's `TabFold` only under `Auto`
    with a built-in view (a program view is open then); its test
    `the_persons_fold_holds_in_every_tab_and_a_tab_switch_never_starts_or_stops_a_program` walks the cases.
  - Folding gives the rows to the sidebar top, whose Files and Log sections take them as today (`sidebar::draw` flows
    the sections and Log takes the rest, `sidebar.rs:188`).
- **Look.** The split row is the sidebar's dim `─` line. The panel's first row is its title, drawn like a section
  title (`section_title`, `sidebar.rs:369`: `▸ ` dim when folded, the name in the strong grey bold, a dim count).
  Greys only for haetty's own cells; no accent on an idle screen.
- **Keyboard.** Ctrl+Shift+E focuses the sidebar as today; ↑/↓ reach the panel's lines after the top's, `+`/`-`
  change its height, Enter acts. Nothing typed reaches any program meanwhile (today's swallow rule, `sidebar_keys`).

#### Comparison with alternatives

| | (A) Proposed: built-in views + a program view + a registry (P1–P5) | (B) A program view only; built-ins as bundled programs (`haetty panel workflow` in the PTY) | (C) The panel as a pane of design/20's multiview | (D) A plugin or script API (Lua, WASM) |
|---|---|---|---|---|
| Safety | the only command comes from the person's file, confirmed by Enter (§21.5.5); built-ins are haetty's own cells | each built-in needs the session data through IPC (an Observe client per window), a larger surface; the same command rule | a pane is a daemon session: observable, in tab sets, Fleet, MCP `screen`, messages can target it | a sandbox to design and keep; scripts from the internet are the usual way such APIs are used |
| Weight (Rust only at run time, stripped size) | no new dependency: haetty-gui already links `haetty-core` (`Cargo.toml:14`); no size change expected, measured in LY5 | same binary, but every view is a process, a PTY, an engine and 3 threads | none | a runtime: a Lua C library breaks "Rust only"; wasmtime is many MB |
| Windows parity | ConPTY in the GUI with a job object (§21.5.5), to verify on a `windows/*` branch | the same ConPTY question for every view | as tabs today | per runtime |
| Protocol | none (local data first; remote data later, §21.6) | a new query for the bundled programs (a bump) | none, but a pane resizes the chat, against the person's fixed layout | none |
| Idle and animation | built-ins are still until data changes; only a program view's cells move (§21.5.7) | every view streams frames; idle CPU and the no-animation rule suffer everywhere | a pane follows the tab rules | per plugin |
| Effort | ~2500 lines over LY0–LY5 | more (IPC client, three programs) | small after MV2, but it does not give the layout asked for | large |

Recommended: (A). (B) costs more and weakens the idle and IPC boundaries for no gain; (C) contradicts the person's
layout (the panel is a fixed part of the sidebar, and the sidebar follows the focused pane, §21.7); (D) breaks
"Rust only at run time" or the size budget.

### 21.5.2 The Workflow view

```
 Workflow  3 of 5
 Ship the layout design
 ✓ Read the layout code
 ● Write design/21
 └ ○ Check the docs
 ○ Answer the questions       after 2
 – Build LY1                  blocked by 4
```

- **Goal line:** one line, the first of these that exists: the haetty task title when the tab is a task worker; the
  conversation's custom title; a running Workflow's `meta.description` (else `meta.name`); the status line's
  `session_name`; the AI title; the first prompt cut to 80 characters (§21.6). Normal grey, cut to the width, never
  logged.
- **Steps:** a vertical tree in order, one line each: a state glyph (`✓` done dim, `●` running normal, `✗` failed
  normal, as the Agents section draws them, `sidebar.rs:548-558`; `○` waiting dim, `–` blocked dim), the
  title, and at the right a dim dependency note (`after 2`, `blocked by 4`). Children are indented with `└` as Agents
  are; a child is a step that depends on the step above it (`workflow::tree`), not an agent. The current step is the
  running one (several when parallel); what waits next are the waiting steps in order.
- **No duplication of the agent list.** Agents are never steps: steps come only from TaskCreate/TaskUpdate, TodoWrite
  or a Workflow's phases (§21.6). An agent appears in this view only as the link of a step that came from one of
  those (`agent_ref`), and then only as the mirrored mark below, never as a line of its own. A step line never shows
  a model, tool, call count or elapsed time; those stay in Agents. The view carries order and dependencies only.
- **Mirrored selection.** With the sidebar focused, selecting a step whose source names an agent (§21.6:
  `agent_ref`) draws that agent's line in Agents in the strong grey, and selecting an agent marks its step the same
  way. The selected line keeps the only selection mark, `›` (frame `sidebar-focus`); the linked line gets no glyph and
  no accent. A link that is inferred (a step title equal to the Agent call's description) is drawn only when exact
  links are absent and is never shown as fact in the graph overlay (its edge is dotted there). It shows only while the
  sidebar has the keyboard or the graph overlay is open, so frames without a selection do not change (C7).
- **Enter → the big graph** over the chat area, an overlay like the Git screen (an `Option<View>` on `Win`, registered
  in `over_terminal`, `overlay()`, `mouse_route::Overlay` and `recompose`): the steps as boxes-free nodes in columns
  by dependency depth, edges in the dim grey with box-drawing glyphs, the current step in the normal grey, the goal as
  its title. Keys: arrows move the selection (mirrored in the sidebar), Enter on a step with an agent opens that
  agent's record (`open_agent`, `app_sidebar.rs:437`), Esc closes it back to the exact screen it covered. It reads
  nothing while closed.
- Nothing to show (no task list, to-do list or Workflow in this tab): the view is empty, so under `auto` the panel
  folds at the tab's first frame. A tab whose only activity is agents has an empty Workflow view: its agents are in
  Agents already. LY0b must test this: a transcript with Agent calls and results only, plus `ClaudeInfo.workers`,
  gives no steps and no source (`workflow::tests::agent_calls_and_workers_alone_give_no_steps`). `attach_workers` sets
  only the inferred link of steps from the three sources (`Step::inferred`).

### 21.5.3 The To-do view

- **Source:** Claude Code's own to-do list of the active tab: the latest `TodoWrite` call's list of the main agent
  (each call replaces the whole list), or the items made and updated by `TaskCreate` / `TaskUpdate`, read from the
  tab's transcript (§21.6). With `panel-view.NAME.file` it shows the person's own file instead: plain text, lines
  `- [ ] text` and `- [x] text`, others shown as they are.
- **What it shows:** a flat checklist in the list's own order: `[x]` dim, `[ ]` normal, the item in progress with `●`
  in the normal grey (`›` stays the selection mark only). No tree, no goal line, no dependencies, no agents. A dim
  count in the title (`To-do  2 of 6`).
- **How it differs from Workflow:** Workflow merges every source into one ordered, dependency-aware tree with a goal
  and links to agents; To-do shows exactly one list as it was written, flat, and is the place for the person's own
  list. Display only in v1: haetty never writes the person's file or Claude Code's list.

### 21.5.4 The Diagram view

- **Source:** a file the person names (`panel-view.NAME.file`, an absolute or `~` path from the config file only).
  Read on a thread, at most 1 MiB (the `open_text_file` cap, `app_lessons.rs`), when the view is switched to, on
  window focus (the `reload_config` precedent) and on Enter; no file watcher, no polling. Claude may have written the
  file: it is display only, never run, never followed as a link.
- **Formats, recommended scope v1:** plain text and box-drawing art drawn verbatim (`render/boxdraw.rs` gives clean
  lines), control and Unicode format characters replaced, tabs expanded, greys only, no ANSI colours, no links;
  wider than the panel is cut, longer scrolls with the wheel.
- **Later, if wanted:** a small flowchart subset (`A[label] --> B` lines of mermaid's `graph`/`flowchart`) laid out
  by the same code as the big workflow graph; other lines refused with one dim note.
- **Out of scope:** full mermaid, DOT, PlantUML, SVG and images: they need layout engines or new dependencies, and
  pixels go against "everything is a cell grid" (§1 principle 3). Pictures can be shown as text through a program view
  (for example `chafa`).

### 21.5.5 The Program view

**How it runs** (the options read in the code):

- (a) A daemon session of a new kind: hiding it from `ListSessions`, `Attach`, input and messages needs a `kind`
  field (a protocol bump, `wire.rs:11`, `VERSION = 32`) and changes in `Daemon::message` / `Daemon::input`
  (`roles.rs`, protected); without them it would be reattached as a tab after a GUI restart, seen by Fleet, MCP and
  `haetty ls`, and orphaned in the daemon when the GUI dies. Not recommended.
- (b) **A PTY owned by the GUI window, with its own engine (recommended).** `haetty_core::Session::spawn` already runs
  in-process elsewhere (haetty-headless); haetty-gui links haetty-core. No protocol change, no daemon change, no
  protected file; the daemon, observers, MCP, Fleet and remotes never see it. Its environment is the GUI's with
  `CHILD_MARKERS` removed and no `HAETTY_SESSION`, no hooks, no proxy folder, working folder the home folder (never a
  repository); scrollback 0. `Session::spawn` removes `CHILD_MARKERS` only when `SessionConfig.terminal_env` is true
  (`crates/haetty-core/src/lib.rs:160-163`), so the panel's spawn sets `terminal_env = true` and also removes
  `HAETTY_SESSION` explicitly in its own environment list. Of its engine events only `Wakeup`
  and `Exited` are used: bell, OSC 9/777/99 notifications, titles, folders, progress and OSC 52 clipboard writes are
  dropped. The program always runs on this machine, also when the tab is remote.
- (c) A hidden tab drawn in the panel: every problem of (a), and it touches every user of the tab list (tab bar, saved
  sets, close, "last tab closes the window", attention) that MV1, MW1 and TV2 are rewriting. Rejected.

**Where the command may come from, and how that is enforced:**

1. Only `panel-view.NAME.command` in the person's config file (`haetty_proto::paths::config_dir()/config`). The key is
   file only (`panel: false, cli: false`, like `profile.NAME.command`, `config.rs:461`, and `ssh-host.NAME.command`,
   `config.rs:833`): no settings-panel row, no `--KEY` flag, no IPC, MCP, OSC or message sets it; haetty reads no
   repository configuration (the only repository file it reads is `.haetty/lessons.tsv`, as data). Claude's output,
   transcripts and hooks never reach the config.
2. **Confirm before the first run.** Claude Code runs as the same OS user and could write the config file, which
   haetty re-reads on window focus (`reload_config(false)`, `app.rs:3634`); a `HAETTY_CONFIG_DIR` set by a
   repository's environment tool could point elsewhere. So a command runs only after the person's Enter on a panel
   line that shows its exact text, `run: CMD · Enter`, once per window per command text; a hash of the accepted text
   is kept in the ui state file, and only a command whose hash matches starts by itself when the window starts. A
   changed text after a reload keeps the old program running and shows `config changed · Enter runs: CMD` (dim). The
   stated limit: the ui state file is in the same user's state folder, so any program of that user (Claude Code
   included) could write a matching hash into it; the hold protects against a changed config line, not against a
   same-user program that writes both files on purpose.
3. A command whose program is `claude` (`haetty_cc::settings::is_claude`, read-only use) is refused: Claude Code
   belongs in a tab, with its hooks.
4. Tests: the parser refuses the key from the command line and the settings panel (`is_cli_key`, the settings
   table); a config dir with a changed command does not start it without the Enter (a unit test of the hold); a
   view with `kind = program` but no command is empty; a `claude` command is refused; the panel's spawn spec has
   `terminal_env = true` and removes `HAETTY_SESSION`, and the program's environment has none of `CHILD_MARKERS` and
   no `HAETTY_SESSION` (a unit test of the spawn spec, and the e2e case reading `/proc/PID/environ`).

**Keys and mouse:** none in v1. The panel engine sends no mouse reports, the panel draws no cursor, the wheel over the
panel is taken before the chat's wheel handling (`app.rs:3601`) and does nothing; it never reaches Claude Code. A later
"panel keys" mode (the `dock_keys` rule: focus given by the person, Esc to leave, never while Claude Code asks a
permission question) touches the reading of attention, so the person decides it (§21.5.8); it is not proposed for v1.

**Lifecycle.** The program runs only while its view is the chosen view, the panel is unfolded (`sidebar-panel-fold`
is not `folded`) and the sidebar is on: all three are the person's choices, and all three are window-wide. No per-tab
state can end it: under `auto` a program view is open in every tab (§21.5.1, `Panel::program`).

| Situation | What happens |
|---|---|
| The person switches the view away | the program ends (PTY closed: hang-up); switching back starts a new run |
| The person folds the panel (`sidebar-panel-fold = folded`, every tab) | ends, as above |
| The person hides the sidebar (Ctrl+Shift+S) | ends, as above |
| The sidebar is undocked by a narrow window, an overlay covers the chat, the window is minimised or occluded | keeps running, drawing stops (§21.5.6) |
| A tab switch or a pane focus change | no effect: the view, the fold and the program are the window's |
| A tab closes, a pane closes | no effect: the program belongs to the window |
| The window closes, haetty quits | ends |
| The GUI crashes | ends: closing the master hangs it up (Unix, `setsid`); the job object kills it (Windows) |
| The daemon restarts | no effect |
| The program exits by itself | its last screen stays, dimmed, with `ended (code N) · Enter to run again`; no restart by itself |

Ending: hang-up first; still there after 2 s, SIGTERM then SIGKILL to its PID and process group, checked by PID and
start time as the daemon's `procs` does, never by name (RULES #146). Logged: `panel program started/ended, view NAME,
pid N`; never the command line (CLAUDE.md "Not logged").

**Windows counterpart:** ConPTY from the GUI process with `SessionConfig.pty.conpty_dir` in the GUI's own run folder
(the daemon does the same, `crates/haetty-daemon/src/lib.rs:1504`), and the job object with
`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` (`crates/haetty-pty/src/win/mod.rs:245`), so a GUI crash ends the program.
Windows unverified: checked on a `windows/*` branch before LY5 merges (CLAUDE.md Judgement).

### 21.5.6 The drawing budget

- **Visible** means: the last compose placed panel rows, the window is not occluded, its size is not 0×0 and
  `is_minimized()` is not `Some(true)` (checked when a frame is due, not polled). winit 0.30 sends `Occluded` on X11
  and macOS, not on Windows (minimising gives a 0×0 resize there, which counts as hidden) nor on Wayland (no minimise
  state either). **The Wayland gap:** a minimised or fully covered window on Wayland is not seen as hidden, so a
  program view keeps drawing at its capped rate there (at most its fps, no more). P4's "window minimised → drawing
  stops" is therefore met on X11, macOS and Windows, not on Wayland; the §2 text of §21.5.8 says so, and it is an
  approval item there (Q11).
- **Hidden** (folded, covered by an overlay, sidebar undocked or hidden, window minimised or occluded where reported):
  no snapshot is taken and no
  compose runs for the panel; the engine keeps reading the PTY into its grid, so the program never blocks on a full
  PTY. One unanswered `Wakeup` stays pending (the engine sends one until a snapshot is taken).
- **Rate cap:** `panel-view.NAME.fps`, default 10, at most 30. A panel thread holds the session: on `Wakeup`, if
  visible and at least 1/fps since the last frame, it takes the snapshot (a synchronous call into the engine) off the
  GUI thread and sends the cells as one `UserEvent`; the GUI copies them into the panel rect at the next compose, merged
  with a pending chat frame. The pacing is one pure function (`panelview.rs`, §21.9): `(now, last, fps, visible) →
  take | wait until T | skip`.
- **Built-in views** redraw only when their data changes (a `ClaudeInfo` change of the active tab, a file read): no
  timer; a burst of changes is capped at 4 redraws a second (`BUILT_IN_FPS`, the same gate).
- **Not measured in this design stage, deferred to LY5.** Why: this stage may run no GUI and no Xvfb, and the sample
  the pass rule needs does not exist yet: `measure.sh` today collects the daemon's key → frame latency
  (`examples/latency`, lines 21–22) and the GUI's "frame drawn in" (line 73), no key-to-present. The numbers on record
  for the current code path (kramers, `dist`, measure.sh, 2026-11-22, `docs/history/2026-11-22-pd.md` lines 44–48):
  key → frame through the daemon median 1.76 ms, p95 6.26; GUI draw per incremental frame while typing median 0.80 ms,
  p95 1.09. Their p95 sum, about 7.4 ms, is where the absolute limit of 16 ms (one 60 Hz frame) below is anchored; it
  is not the baseline. **The baseline** is LY5's own "no panel" run, on the same build, machine and session as the
  panel runs, recorded in LY5's record before them; LY5 adds the key-to-present sample to the GUI's trace first and
  takes that baseline with it.
- **Measuring chat input:** a `scripts/e2e/measure.sh` case under Xvfb with an isolated config: a program view running
  a self-made 30 fps test picture (a test-only Rust program in `crates/haetty-testkit`, not in the shipped binary), a
  tab running the echo-input probe, 300 keys typed at 60 ms; collected: the daemon's `latency` p95, the GUI's "frame
  drawn in" median and p95, a new GUI key-to-present sample (`KeyboardInput` to the first presented frame with the new
  sequence number), GUI CPU ticks. Three runs: no panel, panel at 30 fps, panel folded.
- **Pass:** key-to-present p95 rises by at most 1 ms over the baseline with the panel at 30 fps, no sample above
  16 ms in any run (if the baseline itself has one, that is recorded and the limit is the baseline's maximum), and
  the folded run equals the no-panel run (CPU ticks within noise, 0 panel snapshots).
- **The test that proves "hidden draws nothing":** a unit test of the pacer (hidden → 0 takes over any number of
  wakeups; visible at 10 fps → at most 10 takes per simulated second) and a counter of panel snapshots read by the
  e2e case.
- Optional, after measuring: column spans in the damage so a panel frame does not repaint the chat half of its rows
  (today damage is per row, `damage.rs`).

### 21.5.7 The animation rule

§2.2 says: "No sounds, pop-ups or animations." and of the sidebar: "Nothing in it blinks or animates; running agents'
elapsed times change once a second." Both stay for haetty's own cells. The exception is only the content of a program
the person chose; haetty never starts one by default (there is no program view without a config line, and none runs
before the person's Enter). The proposed wording is in §21.5.8's §2.2 bullet.

### 21.5.8 What needs the person's approval (written here, not implemented)

| What | Why it needs approval | Where |
|---|---|---|
| The strip, the split sidebar, the panel, its views, the big graph overlay, cross-marking, the keys | new screen elements: DESIGN §2 (protected) | `docs/design/01-principles-and-outer.md` §2.1, frames in `crates/haetty-gui/tests/reference/` (protected) |
| The animation exception for a program view's cells | §2.2 "no animations", "nothing in the sidebar animates", §1 principle 4 (no timers while idle) | §2.2, §2.3 |
| The Wayland gap in "not drawn while minimised" | Wayland reports neither occlusion nor minimising to winit 0.30, so a program view keeps its capped rate there while minimised or covered by another window (§21.5.6) | §2.2, §2.3 (the text below says so); Q11 |
| The fold at a tab's first frame, and that under `auto` a tab switch can show another tab's fold | wording next to "events never change the layout" | §2.1 |
| The one-tab check sentence | §2.3 "With one tab: no element besides the terminal and the status line (or, from `sidebar-min-cols`, the sidebar)" becomes wrong with the strip on | §2.3 |
| Existing frames | unchanged only while `git-strip` and `sidebar-panel` default to `off` (C12); on by default changes every sidebar frame (before/after approval) | reference frames |
| Workflow and to-do data of remote tabs | a new query, a protocol bump (33 and 34 are spoken for by TV2 and MW2, G5 takes the next) | `crates/haetty-proto/src/wire.rs`, `query.rs` |
| A "panel keys" mode | it reads attention like `dock_keys` (the permission-prompt path) | not proposed for v1 |
| TaskCreated / TaskCompleted hooks | injecting them changes `crates/haetty-cc/src/settings.rs` (protected) and how Claude Code is observed | not proposed |
| A release number | new settings and ui-state keys (RULES #177) | the person's |

Proposed DESIGN §2 text, to be added only in the person's own "DESIGN §2 change, approved" commit with the frames of
§21.8:

- **§2.1, one new bullet after the sidebar bullet:**
  > The git strip and the sidebar's panel (stage LY, design/21; both `off` until the person turns them on): with
  > `git-strip = auto` a strip at the window's left shows the active tab's commit graph in the dim grey,
  > `git-strip-width` (12) columns with its line, graph only, or `git-strip-wide-width` (40) with short ids and
  > subjects; the person chooses narrow or wide (Ctrl+Shift+[ / ], or a drag of its line, one resize on release) and
  > hides it (Ctrl+Shift+B, kept per user). It shows only while the chat keeps 80 columns (two column panes: 80 each,
  > 161) and the
  > sidebar is docked or hidden by the person; as the window narrows it loses its subjects, then hides, before the
  > diff dock, the sidebar and the panes (design/21 §21.3); its width never follows the graph. A click on a commit
  > opens the Git screen there. With `sidebar-panel = on` the sidebar's bottom `sidebar-panel-rows` (14) rows, under a
  > dim line, are a panel showing one view the person chooses for the window (Ctrl+Shift+J): Workflow (default: a
  > goal line and the steps as a tree; Enter opens its graph over the terminal), To-do, Diagram, or a program view
  > named in the person's config file. Its height, fold and view change only by the person (drag, `+`/`-` with the
  > sidebar focused, Ctrl+Shift+H folds or unfolds it in every tab); in `auto` a built-in view folds at a tab's first
  > frame when it has nothing to show, never later, that tab keeps the decision (a tab switch shows it), a program
  > view is never folded by it, and a folded title row names what arrived since. With the sidebar focused, a step and
  > its agent mark each other in
  > the strong grey; the selected line keeps the only `›`. Reference frames `layout-*`.
- **§2.2, added to the "No sounds, pop-ups or animations" bullet:**
  > No sounds, pop-ups or animations in haetty's own cells. One exception the person chooses (stage LY5, design/21
  > §21.5.5): a program view of the sidebar's panel exists only when the person's own config file names its command
  > (`panel-view.NAME.command`, file only) and runs only after the person's Enter on a line showing that command. Its
  > cells are that program's, drawn as it sends them like a tab's terminal (§2.5), so they may move; the panel's title
  > row, its line and every other cell stay haetty's. The program cannot sound (BEL ignored), notify (OSC 9/777/99
  > dropped), set a title, write the clipboard (OSC 52), open a link, resize or open anything, or change the layout.
  > It is drawn at most `panel-view.NAME.fps` (10, at most 30) times a second and not at all while the panel is
  > folded or covered, the sidebar is hidden or undocked, or the window is minimised or occluded where the platform
  > reports it (X11 and macOS; Windows by its 0×0 size); on Wayland, which reports neither, the capped rate continues
  > while minimised. With no program view (the default) nothing in the window moves on an idle screen, as before.
- **§2.2 sidebar sentence:** "Nothing in it blinks or animates (a program view's cells are the program's, above);
  running agents' elapsed times change once a second."
- **§2.3, the one-tab sentence and two new checks:**
  > With one tab: no element besides the terminal and the status line (or, from `sidebar-min-cols`, the sidebar; with
  > `git-strip = auto`, from 134 columns, the strip). Strip and panel: the chat's grid never changes with an event
  > (`outer_layout::plan` takes only the window, the settings and the person's state); with no program view, 0 cells
  > change on an idle screen; with one, only its cells, at most its fps, and 0 while hidden (a minimised window on
  > Wayland is not seen as hidden: there at most its fps).

## 21.6 Data: where a goal and steps come from

Claude Code's behaviour is not changed: no new hook, no settings write, no change to how `claude` is run. Everything
below is read from data haetty already receives (hooks it already injects) or already reads (transcripts). The shapes
of `TodoWrite`, `TaskCreate` / `TaskUpdate` and the `Workflow` tool are **unverified**: no fixture in the repository
contains them (`crates/haetty-cc/tests/data/h0-run1.jsonl` and `h0-run2.jsonl` have none; a search of `crates/` finds
no `TodoWrite` or `TaskCreate`). Before anything is built on them, one recorded run in the style of H0, with its text
removed, goes into `crates/haetty-cc/tests/data` (Q8).

| Source | Goal | Steps | Order | Dependencies | Status | Read by haetty today |
|---|---|---|---|---|---|---|
| PreToolUse (no matcher) and PostToolUse hooks of every tool | — | the raw `tool_input` of TodoWrite, Task*, Workflow | arrival | as the input has them | as the input has them | received, then dropped except Agent/Task and edit tools |
| TodoWrite `todos[]` (unverified) | no | yes | array index | none | pending / in_progress / completed | no |
| TaskCreate / TaskUpdate (unverified) | no | yes | creation | blocks / blockedBy if present | pending / in_progress / completed | no |
| Workflow tool `script` meta (unverified) | name, description | phases | array | none | none in the input | no |
| Agent launches and SubagentStart/Stop | — | **never** (they are the Agents section) | — | — | — (only the link of a step, `agent_ref`) | yes (`Worker`) |
| Stop's `background_tasks[]` | — | never | — | — | — | the count only |
| Transcript titles and first prompt | yes | — | — | — | — | yes (session browser) |
| Status line `session_name` | yes | — | — | — | — | yes (`ClaudeInfo.name`) |
| haetty Tasks | title, description (the goal of a task worker's tab) | **never** (they are the Workers section) | — | — | — | yes |

**Exists today** (each line re-read on `haetty/layout` `2790182`):

- The hook events injected: `PreToolUse` with no matcher as `PreToolUseAll` (`crates/haetty-cc/src/settings.rs:11`) and
  `PostToolUse` with no matcher (`settings.rs:14`); so every TodoWrite, TaskCreate, TaskUpdate and Workflow call already
  reaches the daemon.
- `Agents::hook` (`crates/haetty-cc/src/agents.rs:38`) is called for every event (`crates/haetty-cc/src/state.rs:84`)
  and keeps only tools named `Agent` or `Task` (`agents.rs:10-12`); the Agent call's `description` is kept until its
  PostToolUse (`agents.rs:93`), the child's id comes from `tool_response.agentId` (`agents.rs:130`); at most 200
  finished agents are kept (`KEEP_DONE`, `agents.rs:7`); the list is cleared on clear, resume and startup
  (`agents.rs:43-48`).
- `Worker` (`crates/haetty-proto/src/wire.rs:520`): id (the agentId, except for a launch that failed: then the call's
  id, or `failed-{ts_ms}` without one, `agents.rs:134`), kind, started and ended, parent, depth, description, status,
  asking and more; no `tool_use_id` field. `ClaudeInfo` (`wire.rs:563`) carries `name`
  (line 565), `workers` (584), `background` (589) and `transcript` (598). Protocol `VERSION = 32` (`wire.rs:11`).
- Stop's `background_tasks` is counted into `ClaudeInfo.background` (`state.rs:159`); `session_name` becomes
  `ClaudeInfo.name` (`state.rs:253`); `UserPromptSubmit` is handled without reading the prompt (`state.rs:99`), under
  the contract "`ClaudeInfo` is derived from hooks and status-line JSON only; never prompts or file contents"
  (`docs/code/haetty-proto.md:141`).
- Transcript titles: `custom-title` and `ai-title` (`crates/haetty-cc/src/convo.rs:71-72`), the first prompt
  (`first_prompt`, `convo.rs:147`), cut to 80 characters (`PROMPT_CHARS`, `convo.rs:7`), `name()` at `convo.rs:34`.
- Transcript tail reading: `transcript::Tracker` (`crates/haetty-cc/src/transcript.rs:248`, `refresh` at 259); the
  daemon answers `Query::GetTokens` from it (`crates/haetty-daemon/src/queries.rs:129-130`, `tokens_of` at 340).
- The GUI reads subagent records from disk on a thread (`crates/haetty-gui/src/agentview.rs:22`, `read` at 112;
  `open_agent` and `read_record`, `crates/haetty-gui/src/app_sidebar.rs:437`, 458).
- The agentId as the shared key in the GUI: `Hit::Agent(String)` (`crates/haetty-gui/src/sidebar.rs:50`, emitted at
  605). The sidebar selection `sidebar_sel` (`crates/haetty-gui/src/app.rs:444`) is a row index (`Option<usize>`), not
  a key: a mirrored mark first resolves the selected row to its `Hit::Agent` id through the drawn rows' hits.
- haetty Tasks: `Task` (`crates/haetty-proto/src/query.rs:181`) with id, title, description, session, parent, by.
- The measured facts of H0: subagent tool hooks carry `agent_id` and `agent_type`, the main agent's carry neither;
  parents are exact; a subagent file is last written 21–58 ms after its `SubagentStop`; `agent-{id}.meta.json` holds
  `toolUseId` and `parentAgentId` (`docs/history/2026-11-17-ph-harness.md`, the table from line 58 and the text at
  lines 79–85); TaskCreated / TaskCompleted are not in haetty's injected events (same file, line 74).

**Does not exist, or would need something:**

- A reader of TodoWrite, TaskCreate, TaskUpdate or Workflow data: none in `crates/`. Needs the transcript reader of
  stage LY0 (`crates/haetty-cc/src/workflow.rs`), checked against a recorded fixture.
- Dependencies between to-do items: TodoWrite has no id or dependency field (unverified). Between Workflow phases: a
  flat list. So dependencies come only from TaskUpdate's blocked-by fields where present; agents' parent links stay
  in Agents (agents are not steps); the view never invents dependencies from order.
- An exact link between an Agent call and its agent exists for local tabs without any protocol change: the main
  transcript holds the Agent `tool_use` (its id and `description`) and its `tool_result` with the `agentId` (LY0b
  reads this pair, `workflow.rs`), and `agent-{id}.meta.json` beside the subagent transcript holds `toolUseId` and
  `parentAgentId` (H0, above); the GUI already reads subagent files locally (`agentview.rs`, `read_record`). Only for
  remote tabs, whose files are on the other machine, would the link need `tool_use_id` on `Worker`: a new field, a
  protocol bump, LY6.
- An exact link between a to-do or Task item and an agent: exact only for a subagent's own TodoWrite list (its owner
  is that agent); otherwise none (TaskUpdate's owner is a name), so a step's title equal to an Agent call's
  `description` is an inferred link, marked as such (§21.5.2).
- The Workflow's current phase: not visible in hooks or the transcript (unverified); the view shows phases as
  waiting until the call ends.
- TaskCreated / TaskCompleted hooks: not injected; adding them would change `settings.rs` (protected) and how Claude
  Code is observed: not proposed.
- Data of remote tabs: the transcript path is on the other machine. Local tabs only until a query
  (`Query::GetPlan { session }` → goal and steps in `Secret`, answered by the daemon from the transcript like
  `tokens_of`): a protocol bump, the person's approval (§21.5.8). Remote tabs meanwhile show `remote: not shown`.

**Recommended model** (the LY0 module): `Goal { text, source }` and `Step { id, title, status: Pending | Running |
Done | Failed | Blocked, depends_on, agent_ref, order, source }`, text kept as `Secret` and never logged. Steps from the
first source present: TaskCreate/TaskUpdate, else the latest TodoWrite (the main agent's, else the latest written),
else a running Workflow's phases. There is no fourth source: with none of the three the workflow is empty (no steps,
no source) and the view folds under `auto`, however many agents or haetty Tasks the tab has. Agents are attached to
steps of those sources only, through `agent_ref` (exact for a subagent's own list, else inferred), and haetty Tasks
give only the goal of a task worker's tab. LY0b's tests: Agent calls alone give no steps; workers alone give no
steps; workers with a to-do list set only `agent_ref`. The GUI tails the active tab's main transcript
(`ClaudeInfo.transcript`) on a thread when that tab's `ClaudeInfo` changes, never on a timer.

## 21.7 Multiview

- The strip and the sidebar follow the focused pane (design/20 §20.4.9: "The sidebar follows the focused pane's tab;
  its width does not change with the focus"): the strip shows the repository of the focused pane's active tab, the
  sidebar and its built-in panel views that tab's data. A focus change changes their content, never their widths.
- The panel's view, height and person's fold are the window's (§21.5.1). Under `sidebar-panel-fold = auto` with a
  built-in view, a focus change shows the newly focused tab's first-frame fold, so the top/panel split may move (the
  person's act, §21.5.1); a program view is never folded that way, so a focus change never starts or stops a program
  view.
- Cross-marking works within the focused pane's tab only.
- The narrow-window order is §21.3: strip subjects, strip, diff dock, sidebar, panes.
- The 80-column rule is `strip_need(split, pane-min-cols)` (§21.2): MV1's formula with 80 columns per pane as the
  floor, and 80 for one pane; two column panes need 161 columns for the chat area before the strip shows.

## 21.8 The prototype scenes

Rendered by the ignored dump test of `crates/haetty-gui/src/layoutlook.rs` (stage LY0) in IBM Plex Mono at 13 pt,
theme IBM 5153 CGA, into `/home/kim/m4/layout-look/`. They are prototypes for the person to look at, **not**
reference frames (those come only in the approved commit, under the protected `tests/reference/`).

The table is written from `scenes()` in `layoutlook.rs` as it stands at this revision (two tabs, so every scene has
the tab bar; the panel at its default 14 rows). A PNG in the folder older than `layoutlook.rs` is re-rendered with the
dump test before the person looks at them for Q1.

| PNG | Window (columns × rows) | Shows |
|---|---|---|
| `lo-0-today.png` | 160 × 40 | today's layout for comparison: terminal and sidebar, no strip, no panel |
| `lo-1-wide.png` | 170 × 44 | strip narrow (12, graph only), chat 116 columns, sidebar top, Workflow panel (14 rows, title `Workflow  3 of 7 ── Ctrl+Shift+J`); an agent selected in Agents and its linked step marked |
| `lo-2-121.png` | 121 × 36 | strip hidden (the chat keeps 79, as today), sidebar with the panel |
| `lo-3-narrow.png` | 100 × 32 | no strip, sidebar undocked (`▐`), status row back in the Claude Code tab |
| `lo-4-strip-wide.png` | 170 × 44 | strip widened to 40: graph, short ids, subjects; chat 88 columns |
| `lo-5-no-workflow.png` | 170 × 44 | a tab without a workflow: panel folded at its first frame (`▸ Workflow  none ── Ctrl+Shift+H`), Files and Log take the rows |
| `lo-6-multiview.png` | 250 × 50 | two panes as columns, the focused one the left (a shell tab in `~/notes`, outside a repository): the strip says `not a repository`, the sidebar shows that tab, and its panel is folded at that tab's first frame (`auto`, nothing to show) |
| `lo-6b-multiview-right.png` | 250 × 50 | the same window with the focus moved to the right pane (a Claude Code tab): the strip shows its graph, the sidebar its agents, and the panel is open because that tab's first frame had a workflow (§21.5.1: a focus change shows the tab's own fold) |
| `lo-7-graph-overlay.png` | 170 × 44 | the big workflow graph over the chat area, strip and sidebar beside it, a step selected and its agent marked |
| `lo-8-todo.png` | 170 × 44 | the To-do view (`To-do  2 of 6`) |
| `lo-9-diagram.png` | 170 × 44 | the Diagram view with a box-drawing file (`flow.txt`) |
| `lo-10-program-ascii.png`, `lo-10b-…`, `lo-10c-…` | 170 × 44 | a program view: frames 42, 47 and 52 of a self-made test picture (`ball-demo`: a bouncing ball in a box, a frame counter; no film, no character), three frames so the movement can be seen |
| `lo-11-panel-folded.png` | 170 × 44 | the panel folded by the person while a workflow exists: `▸ Workflow  7 steps ── Ctrl+Shift+H` (the folded title row names the unfold key; an open one names the view key) |

In the Workflow panel of these scenes, step 4's child "Render the git strip" carries a link to the running agent of
the same description: it stands for a to-do or task item linked to that agent (§21.6, an inferred link), not for the
agent as a step.

## 21.9 Implementation stages

Stage bundle **LY** (the name is free in STAGES). Sizes are estimates in lines of Rust and tests. Screen-independent
pieces need no DESIGN §2 approval and may merge before it, unused by the screen.

| Stage | Scope | Files | Tests | Parallel with | Depends on | Screen-independent |
|---|---|---|---|---|---|---|
| **LY0a** (started) | the pure layout: `plan(input) → regions` (strip, chat area, dock, sidebar top and panel, overlay rects, marks), the hide order and thresholds of §21.3 | new `crates/haetty-gui/src/outer_layout.rs`, a `#[cfg(test)] mod` line in `main.rs` | unit tests: the §21.3 table, no input from session data, the 121 and 222 thresholds unchanged, the chat never under `need` | LY0b–d (`main.rs`: one line each, LY0c and LY0d too) | — | yes |
| **LY0b** (started) | the workflow and to-do model read from transcripts (§21.6), goal fallback, inferred links marked; agents never steps | new `crates/haetty-cc/src/workflow.rs`, a `mod` line in `crates/haetty-cc/src/lib.rs`, `first_prompt` and `one_line` made `pub(crate)` in `crates/haetty-cc/src/convo.rs`, `docs/code/haetty-cc.md` | unit tests on synthetic lines, among them "Agent calls and workers alone give no steps" (§21.6); a recorded fixture before LY2 merges (Q8) | LY0a, c, d | — | yes |
| **LY0c** (started) | the panel view registry from settings pairs, switching and the window-wide fold state (`auto`/`open`/`folded`, §21.5.1), the pacer and visibility gate (pure, no PTY) | new `crates/haetty-gui/src/panelview.rs`, a `#[cfg(test)] mod` line in `main.rs` | unit tests: parser refuses non-file sources, order and hidden views, the fold rules of §21.5.1 (a tab switch never folds a program view), hidden → 0 takes | LY0a, b, d | — | yes |
| **LY0d** (started) | the prototype scenes of §21.8 as an ignored dump test | new `crates/haetty-gui/src/layoutlook.rs`, a `#[cfg(test)] mod` line in `main.rs` (`reftest.rs` is not touched) | `#[ignore]` dump with `HAETTY_LOOK_DIR` | LY0a–c | uses LY0a | yes (writes PNGs only) |
| **LY1** (done 2026-12-25: everything except selecting the clicked commit in the Git screen, which waits for G3's rewrite of `gitscreen.rs`/`app_git.rs`: a click opens the Git screen on that repository) | wire `outer_layout` into relayout, recompose, `Compose` and every hit-test (x offsets), with MV1's `need_cols` under `strip_need`'s 80 floor (§21.2); the strip (`gitstrip.rs`: reads, draw, keys, drag, click to the Git screen at a commit); settings and ui-state keys | `app.rs`, `ui.rs`, `app_select.rs`, `app_inline.rs`, `app_sidebar.rs`, `mouse_route.rs`, `config.rs`, `keymap.rs`, `help.rs`, `app_git.rs` (`open_git` takes a commit, today it takes none, `app_git.rs:59`), `gitscreen.rs` (select that commit), `README.md` (the generated settings table), new `gitstrip.rs`; an e2e script `scripts/e2e/strip.sh` with its entries in `scripts/e2e/run-all.sh`, `scripts/e2e/README.md` and `docs/code/scripts-e2e.md` | Xvfb e2e: one `Resize` per person's act, none on a commit or a new branch; mouse reports with the strip's offset; frames `layout-strip-*` | — | MV1 merged; G3 merged (gitscreen, app_git); §2 approval | no |
| **LY2** (done 2026-12-25: everything in this row, plus the cross-marking of a step and its agent in the sidebar (LY3 keeps the graph overlay's part) and the Workflow phases' status from a run's journal (§21.6); not done: the Diagram view and the person's own to-do file (LY4), the program view (LY5), remote tabs, which say `remote: not shown` (LY6), and Enter on a step, which shows a hint until the graph overlay exists (LY3); new files `app_panel.rs`, `paneldraw.rs`, `paneltail.rs`, frames `layout-panel-*`, `scripts/e2e/panel.sh`) | the split sidebar, the panel region, fold rules, the Workflow view, To-do view, the panel keys | `sidebar.rs`, `app_sidebar.rs`, `panelview.rs`, `config.rs` (the `panel-view.` prefix, `panel-view-order`, `sidebar-panel`), `keymap.rs` (Ctrl+Shift+J, Ctrl+Shift+H), `help.rs`, `README.md` (settings table), the GUI transcript tail (new `app_panel.rs`) | unit: the first-frame fold, no event changes the fold, a tab switch under each `sidebar-panel-fold` value; frames `layout-panel-*` | — | LY0b, LY0c, LY1 | no |
| **LY3** (done 2026-12-25: everything in this row; not checked end to end: a real Claude Code run, the mouse selection inside the graph, a step with an exact agent link opening its record; the graph is not wired for remote tabs (LY6) and has no horizontal scroll, a graph wider than the chat area is cut) | the big graph overlay, cross-marking | new `workflowgraph.rs`, `app.rs` (overlay registration: `over_terminal`, `overlay()`, `recompose`), `mouse_route.rs` | unit: layout of nodes by depth; frame `layout-graph` | LY4 (no shared file: LY3 has `app.rs` and `mouse_route.rs`, LY4 `panelview.rs`, `app_panel.rs` and its reader) | LY2 | no |
| **LY4** (done 2026-12-25: everything in this row; a file is reread by the three triggers only and never watched; not checked end to end: a real file edited by Claude Code, the wheel over the panel in a real window; Enter on the title of a file view rereads instead of folding, a click or Ctrl+Shift+H still folds) | the Diagram view (file, sanitising, scrolling) and the person's own to-do file | `panelview.rs`, a small reader (new `paneltext.rs`), LY2's `app_panel.rs` (the read on view switch and window focus) | unit: control characters, 1 MiB cap, no polling | LY3 | LY2 | partly (the reader) |
| **LY5** (done 2026-12-25: everything in this row; gaps: Windows (ConPTY with `conpty_dir`, the job object) is written and compiles for `x86_64-pc-windows-gnu` but is unverified, the visibility of a minimised window is read at the `Occluded`, `Resized` and `Focused` events and at each compose, not per frame, and a program view starts only while the panel is docked and has room; numbers: `docs/history/2026-12-25-ly.md` "LY5 latency") | the program view: `panelprog.rs` (spawn, forwarding thread, pacer use, lifecycle, PID escalation, Windows `conpty_dir`), confirm-before-run, wheel interception, the key-to-present sample and the measure.sh case, `scripts/e2e/panel.sh` | new `panelprog.rs`, `app.rs` hooks, `panelview.rs` (the pacer's use), `crates/haetty-testkit` test picture, `scripts/e2e/measure.sh`, new `scripts/e2e/panel.sh` with its entries in `scripts/e2e/run-all.sh`, `scripts/e2e/README.md` and `docs/code/scripts-e2e.md` | e2e: the PID ends on view switch, fold, sidebar hide and window close (`haetty_reap`); latency pass of §21.5.6; Windows on a `windows/*` branch | — (shares `app.rs` with LY3 and `panelview.rs` with LY4: built after both merge) | LY3, LY4; the §2.2 exception approved | the spawn and lifecycle part, yes |
| **LY6** (optional) | remote tabs' workflow and strip: `Query::GetPlan`, G5's `GetGit` | `wire.rs`, `query.rs`, `queries.rs` | protocol tests | — | TV2 and G5 merged; a protocol number from the person | no |

## 21.10 Files overlapping other sessions' branches

From the list of files other sessions touch (committed on `haetty/mv1`, `haetty/tv1`, uncommitted in the MV2, MW1,
TV2, TV2S, G3, G4 and G5 worktrees):

| File | Touched by | Touched by LY in |
|---|---|---|
| `crates/haetty-gui/src/app.rs` | MV1, TV1, MW1, TV2 | LY1, LY3, LY5 |
| `crates/haetty-gui/src/ui.rs` | MV1, TV2 | LY1 |
| `crates/haetty-gui/src/config.rs` | MV1, TV1, TV2 | LY1, LY2 (small: a `panel-view.` prefix branch, rows of the settings table) |
| `crates/haetty-gui/src/keymap.rs` | MV1, TV1 | LY1 (B, [, ]), LY2 (J, H) |
| `crates/haetty-gui/src/help.rs` | TV1, TV2, TV2S | LY1, LY2 |
| `crates/haetty-gui/src/main.rs` | MV1, TV1, G3, G4 | LY0a, LY0c, LY0d (`#[cfg(test)] mod` lines, already in this worktree), LY1–LY5 (the `cfg(test)` dropped as each module is used, new modules) |
| `crates/haetty-gui/src/reftest.rs` | MV1, TV1, TV2, G3 | LY1–LY3 (scenes); LY0d does not touch it |
| `crates/haetty-gui/src/app_select.rs` | MV1, TV2 | LY1 |
| `crates/haetty-gui/src/app_inline.rs` | MV1 | LY1 |
| `crates/haetty-gui/src/panes.rs`, `app_panes.rs` (new on `haetty/mv1`) | MV1, MV2 | LY1 reads `need_cols` (under `strip_need`'s 80 floor), `Rect`, `Sep`; feeds or replaces `app_panes.rs`'s private `Frame` / `geo_with` |
| `crates/haetty-gui/src/app_git.rs`, `gitscreen.rs` | G3 | LY1 (`open_git` at a commit, the commit selected) |
| `crates/haetty-gui/src/render/paint.rs` | MV1 | only if separators need it |
| `crates/haetty-gui/src/tabsets.rs` | MV1, MW1 | not touched (the fold is not saved in tab sets) |
| `crates/haetty-cc/src/gitview.rs` | G3 | read only |
| `crates/haetty-cc/src/lib.rs` | G5 | LY0b (`mod` line) |
| `crates/haetty-proto/src/wire.rs`, `query.rs`, `crates/haetty-daemon/src/queries.rs` | TV2, G5 | LY6 only |
| `README.md` (the generated settings table) | MV1, TV1, TV2, G3 | LY1, LY2 |
| `scripts/e2e/run-all.sh` | MV1 | LY1, LY5 (entries for `strip.sh`, `panel.sh`) |
| `scripts/e2e/README.md` | G3 | LY1, LY5 (the new scripts) |
| `docs/code/scripts-e2e.md` | MW1 | LY1, LY5 (the new scripts, the measure.sh case) |
| `docs/code/haetty-gui.md` | MV1, TV1, MW1, TV2, TV2S, G3 | every LY stage |
| `docs/design/01-principles-and-outer.md` (protected) | MV1, TV1, TV2, G3 | the approval commit only |
| `docs/DESIGN.md` | TV1 | this design (one index row) |
| `docs/waiting-for-person.md` | MV1, TV1, G3 | this design (items 36–42) |
| `docs/HANDOFF.md`, `docs/CHANGELOG.md`, `docs/STAGES.md` | many | not touched by this design |

Not on the list (LY only): `sidebar.rs`, `app_sidebar.rs`, `geom.rs`, `mouse_route.rs`, `app_lessons.rs`,
`gitgraph.rs`, `gitrepos.rs`, `crates/haetty-cc/src/convo.rs` (LY0b: `first_prompt`, `one_line` made `pub(crate)`),
`docs/code/haetty-cc.md` (LY0b), `scripts/e2e/measure.sh` (LY5), `crates/haetty-testkit` (LY5), the new files.

**Merge order recommended:** the LY0 pieces at any time (new files and `mod` lines; a conflict there is one line).
Then MV1, then G3 (G4 and G5 after it, as their items say), then LY1 rebuilt on MV1's `panes.rs` (`Rect`, `Sep` and
`need_cols` under the 80-column floor of §21.2) so there is one rect model. MV1's `Frame` is not a shared model: it is a
private struct of `app_panes.rs` (line 47 on `haetty/mv1`), the input of `geo_with`; LY1 either builds
`outer_layout::Input` from it or makes `geo_with` call `outer_layout::plan`, chosen when LY1 starts. Then LY2, then
LY3 and LY4 side by side (no shared file), then LY5 (after both: it shares `app.rs` with LY3 and `panelview.rs` with
LY4). TV1, TV2 and MW1 merge before LY1 where they are ready, because they touch `app.rs` more than LY1 does. LY6
takes its protocol number only after TV2 and G5 have taken theirs.

## 21.11 For the person to decide

The same questions are waiting items 36 to 42.

1. **Q1 The layout as a DESIGN §2 change** (item 36 (a)): approve the strip, the split sidebar and the panel with the
   frames of the scenes of §21.8 and the §2 text of §21.5.8 (recommended, after looking at the `lo-*.png`), or change
   them first.
2. **Q2 Defaults** (item 36 (b)): `git-strip = off` and `sidebar-panel = off` by default, turned on in your config
   (recommended: no existing frame changes), or on by default (every sidebar frame changes, before/after approval).
3. **Q3 The 121 rule** (item 36 (c)): keep 121 and 42 (the strip shows from 134; recommended) or raise
   `sidebar-min-cols` to 122 so the chat never has 79 (changes today's frames).
4. **Q4 The diff dock and the strip** (item 36 (d)): the dock outranks the strip, threshold 222 unchanged
   (recommended) or the strip counts first (dock from 234).
5. **Q5 The status row without the docked sidebar** (item 36 (e)): back under the chat as §2.1 says (recommended) or
   none while the strip shows (context use visible nowhere).
6. **Q6 One panel view per window** (item 37 (a), recommended) or per tab.
7. **Q7 The fold rule** (item 37 (b)): your fold and unfold for the whole window (`folded`, `open`), and `auto`
   decided once at each tab's first frame for a built-in view, so that a tab switch or pane focus change shows that
   tab's fold and a program view is never folded by it; your act wins (recommended); or one `auto` decision per
   window at its first frame (the split never moves on a tab switch); or the panel always reserved (never folds by
   itself).
8. **Q8 A recorded run for the data shapes** (item 38 (a)): one real Claude Code run in a dev instance that uses
   TodoWrite, TaskCreate/TaskUpdate and a Workflow, recorded with its text removed as a fixture (recommended; it is a
   real run, so it needs your approval as CLAUDE.md says), or build on the documented shapes and fix them later.
9. **Q9 Local data first** (item 38 (b)): the GUI reads the active tab's transcript for local tabs, remote tabs say
   `remote: not shown` (recommended); remote data later with `Query::GetPlan` and a protocol number you give.
10. **Q10 The To-do view's source** (item 38 (c)): Claude Code's list of the tab, and your own file when a view names
    one (recommended), or only one of them.
11. **Q11 The animation exception** (item 39 (a)): approve the §2.2 wording of §21.5.8 (recommended) or keep "no
    animations" without exception (no program view); and accept the Wayland gap (a minimised window on Wayland keeps
    the program view's capped rate, §21.5.6; recommended: accept, the rate is capped and nothing else moves), or no
    program view on Wayland.
12. **Q12 The program view** (item 39 (b)–(d)): a PTY owned by the window (recommended), display only in v1
    (recommended), Enter before a new or changed command runs (recommended), and the lifecycle of §21.5.5.
13. **Q13 The Diagram view's scope** (item 40): plain text and box drawing (recommended), the flowchart subset later or
    never.
14. **Q14 Stage order and keys** (item 41): LY after MV1 and G3 with LY0 at once (recommended); the keys
    Ctrl+Shift+B (strip), [ and ] (narrow, wide), J (view), H (fold) (recommended).
15. **Q15 A short sidebar top** (item 42): with the panel open the top part can be too short for its sections. In
    `lo-2-121.png` (121×36, 21 top rows) Files shows its title and no rows and Workers and Log are gone; in the
    170×44 scenes Workers shows its title and no task rows. `sidebar::draw` clips at the bottom today. Choices: (a)
    the panel gives up rows first: below a top of N rows (proposed: the Lead block, Agents title and 3 rows, and one
    title row per non-empty section) it shrinks toward 5 rows and then folds, inside `outer_layout::panel_rows`, still
    only on a resize the person made (recommended); (b) the top keeps its order and a section that cannot show one
    row shows its title with a dim count only, never an empty title (a `sidebar.rs` change, LY2); (c) both: (a) for
    the height and (b) for what is still cut. Recommended: (c).

## 21.12 The person's words

The layout brief, 2026-12-24 (the parts about the screen):

> 정해진 배치:
> - 맨 위: 탭 줄(지금 규칙 그대로).
> - 왼쪽: 세로로 긴 좁은 깃 그래프 띠. 좌우로 넓힐 수 있습니다.
> - 가운데: 채팅(터미널). 탭 줄 아래부터 바닥까지 세로를 전부 씁니다.
> - 오른쪽 사이드바 위: 에이전트와 워커. 지금 사이드바의 구역들입니다.
> - 오른쪽 사이드바 아래: 워크플로우 구역.
>
> 세부 방향:
> 1. 워크플로우: 맨 위에 목표 한 줄, 그 아래 단계를 세로 트리로 보여 줍니다(지금 단계, 다음에 기다리는 것). Enter를
>    누르면 큰 그래프를 터미널 위 오버레이로 엽니다. 에이전트 목록과 내용이 겹치지 않게 순서와 의존 관계만 맡고, 한쪽에서
>    고르면 다른 쪽에도 표시합니다.
> 2. 워크플로우 자리: 사이드바 바닥에 고정하고 높이는 사람이 조절합니다. 없으면 접어서 Files와 Log에 자리를 줍니다.
>    펴고 접거나 크기를 바꾸는 것은 사람이 조작할 때만 하고, 사건 때문에 배치가 바뀌지 않게 합니다.
> 3. 깃 띠: 창이 넓을 때만 붙이고, 채팅이 80칸보다 좁아지면 숨깁니다. 넓히는 것은 단축키나 끌기입니다. 좁을 때는
>    그래프만, 넓을 때는 커밋 제목까지 보입니다. 자세한 일은 기존 Git 화면으로 넘어갑니다.
> 4. 멀티뷰에서는 양옆이 포커스된 칸을 따라갑니다. 좁은 창에서 숨는 순서는 design/20과 맞춥니다.

The change to the bottom region, the same day, with the person's own sentence quoted inside it:

> 오른쪽 사이드바 아래 구역(사이드바2)을 워크플로우 전용이 아니라 사용자가 원하는 방식으로 쓰는 자유 칸으로 설계해
> 주세요. 사용자의 말: "사이드바2 는 좀사용자가 원하는 방식으로 쓸 수 있으면 좋겠어 저기에 ascii 영상 틀 수도 있고,
> 다이어그램도 되고, 할일 목록도 가능하고..."
>
> 1. 내장 보기: 워크플로우(원래 지시 그대로), 할 일 목록, 다이어그램.
> 2. 프로그램 보기: 사용자가 정한 명령을 작은 터미널로 실행합니다. ASCII 영상도 이것으로 처리합니다. 명령은 사용자
>    설정에서만 읽고 저장소 파일이나 Claude 출력이 정하지 못하게 합니다.
> 3. 보기를 설정에 여러 개 등록하고 단축키로 넘깁니다. 보기, 크기, 접힘은 사람이 조작할 때만 바뀝니다. 기본값은
>    워크플로우를 권고로 둡니다.
> 4. 가려지거나 접히면 그리기를 멈추고, 갱신 횟수에 상한을 두어 채팅 입력이 느려지지 않는지 측정합니다. 칸을 닫거나
>    haetty를 끌 때 프로그램을 어떻게 할지도 정합니다.
> 5. 애니메이션 금지 원칙은 haetty 자체 화면에 그대로 두고, 사용자가 고른 프로그램의 내용만 예외로 하는 안을 적습니다.
> 6. 예시 장면에 할 일 목록, 다이어그램, ASCII 영상(직접 만든 시험용 그림), 접힘 상태를 더합니다.
