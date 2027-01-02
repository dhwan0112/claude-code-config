# 26. More views for the free panel, a scheme for configuring them, and input-latency and memory work (design only)

**Status: proposed; stage LY8 is built on a branch (`docs/history/2027-01-01-panel-keys.md`), its screen line waits
for the person.** When this was written nothing here was built; no setting, protocol, reference frame or protected file
changes. First written read-only against `haetty/layout` at `7d49a4c` (stage LY1), brought up to date on 2026-12-26
after LY2 to LY5 landed on the branch: the panel region, the Workflow, To-do and Diagram views, the graph overlay
and the program view exist; LY6 (remote tabs) is not built. Facts about the code were read in the files and
functions named below; numbers are quoted from design/25, from the history it cites, from LY5's measurement
(`docs/history/2026-12-25-ly.md`, "LY5 latency") or marked "inferred".

This document does not reopen design/25: the panel's place, the fold rule, the three built-in
views and the program view stay as decided on 2026-12-25. This proposes (1) which further built-in view kinds are
worth adding, (2) one way to configure them, (3) how to measure and then reduce input latency and memory, (4) stages,
(5) questions.

## 26.1 Further built-in views, judged against DESIGN §2

The tests every candidate must pass (DESIGN §1 principle 4, §2.1, §2.2, design/25 §25.5):

| Test | Meaning here |
|---|---|
| T1 Grey only | cells in the five greys; the one accent use that exists is usage at 80 % / 95 % (§2.2) |
| T2 No event changes layout | content may change on an event, the panel's size and fold never (design/25 §25.5.1) |
| T3 Person-only actions | the view never writes, runs, sends a key or a message, opens a link or answers anything |
| T4 No idle polling | refresh only on an event of the person (view switch, window focus, Enter) or a turn end; no timer of its own |
| T5 Data already present | haetty's own state, `ClaudeInfo`, Claude Code's files haetty already reads, or a file the person names |
| T6 No duplicate | it must not repeat what the sidebar's top or the strip already shows (design/25 states this for Agents) |

Refresh events are the same four for every file-backed view: the view being switched to, window focus (the
`reload_config` precedent, design/25 §25.5.4), the person's Enter on the view, and, where it concerns the active tab's
work, that tab's turn end (`turn_ended` in `Win::refresh`, `app.rs:2382`, which already calls `strip_event()`). A
read runs on a thread and answers with a `UserEvent`, like `strip_read` (`app_strip.rs:55`).

### 26.1.1 Candidates, with the verdict

| Candidate | Verdict | Reason |
|---|---|---|
| Usage / limits sparkline | **Recommend** (`usage`) | new information, data present, event-driven (22.1.2) |
| Notes: a person's markdown file, read-only | **Recommend** (`notes`) | the same reader as Diagram, a light markdown subset (22.1.3) |
| Test results tail: a person-named log file | **Recommend** (`tail`) | answers "did my tests pass" without a tab switch; no run (22.1.4) |
| Changed files of the turn | Keep for later, not recommended now | the Files section shows `ClaudeInfo.files` for the session; a per-turn baseline is new GUI state for a modest gain (22.1.5) |
| Git status of the active tab's folder | Reject | duplicates the Files section and the strip; `git` is the Git screen's job (design/19); the sidebar already queries `GitSummary` for shell tabs every `GIT_EVERY` = 10 s (`app_sidebar.rs:13`), another reader would add a second one (T6) |
| Processes of the active tab | Reject | the Processes screen exists (`procview.rs`, `app_procs.rs`) and reads only while open (`ProcView::due_now`); a panel view would need a repeating `Query::ListProcesses`, which is polling (T4). The sidebar keeps the one dim count (`procs_line`) |
| MCP servers state | Reject | the only source is `Toolset.servers` (name, scope, transport: what is configured, `haetty-proto/src/query.rs:162`), refreshed by a 15 s timer (`TOOLS_EVERY`, `app_conn.rs:10`); haetty has no live state (connected, failed) of an MCP server from any file it reads, so the view would show configuration, which the Connections screen (`connview.rs`) already shows. A view of live state needs a source Claude Code does not give |
| Agent tree of the active tab | Reject | design/25 §25.5.2 forbids repeating the agent list; Agents (sidebar top) and the Workflow view's links already cover it (T6) |

### 26.1.2 `usage`: limits and context as a short history

- **What it shows:** the active tab's `ClaudeInfo.limits` (each `Limit`: name, `used_pct`, `resets_at`), `context_pct`
  and `cost_usd`, as one line per series: the name, a sparkline of the last N samples in the block glyphs U+2581 to
  U+2588 in the normal grey, the current value right-aligned with fixed width (`72 %`), a dim `resets 14:30`. A series
  at 80 % or more takes the existing usage accent exactly as the status row does (§2.2); nothing else is coloured.
- **Data:** the status line already feeds `ClaudeInfo` on every change; the status row shows only the latest value.
  The history is new: a per-window ring (at most 240 samples per series) the GUI appends to inside `Win::refresh`
  when `claude_changed` and a series value differs from the last sample by at least 1 point, or at a turn end. Not
  saved to disk in v1 (Q5). `render/boxdraw.rs:189-195` already draws U+2581 to U+2588 (`block`), so no glyph work is
  needed (seen); a frame check that they sit on the baseline is in 22.4.
- **Refresh:** only the events above plus a changed `ClaudeInfo`, capped by `BUILT_IN_FPS` = 4 (`panelview.rs:16`).
  While the tab is idle, nothing moves; "resets in 12 min" is written as a clock time, never a countdown (no
  second-by-second change).
- **Never:** no network call, no read of Claude credentials (DESIGN §1 principle 5), no cost estimate haetty computes
  itself, no history across sessions, no per-minute extrapolation ("you will run out at ..."): only what Claude Code
  reported. A remote tab shows what its `ClaudeInfo` carries; with none it shows `no usage yet`.

### 26.1.3 `notes`: a person's markdown file, read-only

- **What it shows:** the file the person names (`panel-view.NAME.file`), at most 1 MiB (the Diagram cap) cut to the
  panel, wrapped at the panel's width (`wrap = true`, the default) or cut (`wrap = false`), scrolled with the wheel
  and the panel's arrow keys. Rendering is a small subset on purpose: `#` lines bold in the strong grey, `-`
  and `*` lists with a `·`, `- [ ]`/`- [x]` as the To-do view draws them, fenced code and block quotes dim, emphasis
  marks kept as written in v1, **links shown as plain text, never opened**, images
  as their alt text, HTML as text. Control and format characters replaced, as in Diagram.
- **Difference from Diagram and To-do:** Diagram draws verbatim art, To-do draws a checklist; `notes` is prose. It
  shares their reader (LY4's `paneltext.rs`), so its marginal cost is the subset and the wrap.
- **Refresh:** switch, focus, Enter. No watcher.
- **Never:** writes the file; follows a link; runs a code block; shows the file to Claude or any other program;
  logs a line of it (only "notes: N bytes read").

### 26.1.4 `tail`: the last lines of a log file the person names

- **What it shows:** the last `lines` lines (default 40, 1 to 200) of one file, the newest at the bottom, read from
  the end (at most the last 64 KiB), cut to the panel width, greys only. A dim last row `read 14:02 · Enter to read
  again`. No parsing of pass or fail, no colouring of `FAILED`: the person's runner writes what it writes (a parse
  would be a guess about the format; Q10 asks whether a plain count of lines containing `FAILED`, `error` or `ok`
  is wanted).
- **Refresh:** switch, focus, Enter, and the **turn end of the active tab**: Claude finishing a turn is the moment a
  test log has usually changed, and it is an event that already exists.
- **Never:** runs the tests or any program; watches the file; keeps a handle open; reads a file that is not a regular
  file (a FIFO or device would block the thread; refused with `not a regular file`); sends its text anywhere.

### 26.1.5 Changed files of the turn (not now)

`ClaudeInfo.files` (`FileStat`: path, added, removed, edits, `at_ms`) is per session and drives the Files section
today. "Of the turn" needs a baseline taken when `busy` goes false to true and a diff at the end: a small, pure
function, but it adds a third view of the same list and a rule for resumed tabs (no baseline). Recommended later, if
the person finds Files too long on a long session; the data would not change.

## 26.2 How views are configured

### 26.2.1 Today (read in `panelview.rs`)

`panel-view.NAME.kind | command | file | fps | title | hidden` and `panel-view-order`. Names pass
`shells::valid_name` and are lower-cased (`view_name`). Every key is read by `panelview::parse` from the person's
config file only (`UserFile::read` refuses any path but `config::file_path()`, `Builder::set` refuses nothing it does
not recognise as `UnknownKey`, `not_from_file` refuses every `panel-view.*` and `panel-view-order` from any other
source). The per-kind rules are the ifs of `build` (`NotForKind` for `command`/`fps`/`file`) and `Kind::folds_when_empty`.
Errors are values (`PanelViewError`, `Display`), collected as a list; how the screen shows them is not built yet.

### 26.2.2 The scheme

1. **One table, not ifs.** A `KEYS` table: for each `Kind`, the keys it takes, whether each is required, its type and
   range. `build` and the unknown-key and not-for-kind errors derive from it, so a new kind is one table row, and a
   test walks the whole table: for every (kind, key) pair, the key is accepted for that kind and refused (`NotForKind`
   naming the kind) for every other, and refused from every non-file `SettingsSource` (the existing
   `not_from_file` test, extended over the table, which is what keeps "file only, no IPC, MCP, OSC, flag or
   repository file" true as the table grows).
2. **Common keys for every kind:** `kind`, `title`, `hidden`. A built-in name (`workflow`, `todo`, `diagram`)
   keeps its kind (`BuiltInKind`, as today).
3. **Keys per kind (proposed):**

| Kind | Keys | Required | Notes |
|---|---|---|---|
| `workflow` | none beyond the common | none | as today |
| `todo`, `diagram` | `file` | `diagram`: yes unless built-in | as today |
| `program` | `command`, `fps` | `command` | as today; `claude` refused; Enter before first run |
| `notes` | `file`, `wrap` | `file` | `wrap = true \| false`, default true |
| `tail` | `file`, `lines` | `file` | `lines` 1 to 200, default 40 |
| `usage` | `series`, `samples` | none | `series = five-hour, seven-day, context, cost` (a list; unknown names refused); `samples` 16 to 240, default 120 |

4. **Paths** (`ViewFile::parse`): absolute or `~/`, no control characters, as today; **new:** read refuses a path
   that is not a regular file at read time (checked on the reader thread with `metadata`, not at parse time), a file
   over 1 MiB is not shown and says `the file is over 1 MiB` (`notes`, as To-do and Diagram; a `tail` reads the last
   64 KiB of a file of any size), a missing file is `file not found`, not an error of the config.
5. **What is refused, and where it shows.** Refusals at parse time (the `PanelViewError` list: unknown key,
   wrong-kind key, bad number, relative path, `claude` command) keep that view in the registry with its line, and
   leave every other view working. A mistake in `kind`, `command` or `file` stops the view; any other leaves it at
   work (the person's choice of 2027-01-01, item 224). Read-time problems (`file not found`, `not a regular file`, `the file is over 1 MiB`) belong to the view.
6. **How an error shows: one dim line.** When the chosen view has a parse error, the panel's body is that one dim
   line, or has it above the content when the view still works, short enough for the width, without the view's name (the title row has it): `lines is a number from 1 to 200`,
   the value (`, not "x"`) only when it fits whole, and, if more exist, a dim `+2` at its right; a read problem is one dim line in place of the content. Nothing
   pops up, nothing blinks, nothing is coloured, the error never changes the fold or the height, and the line is not
   written to the log beyond `panel view NAME: refused (key)`. The palette entry "Panel: choose a view" lists every parse
   error in full as text rows (the person's act, like the other palette lists). A view that is not chosen shows nothing:
   its error appears when the person switches to it or opens the palette entry.
7. **No new source.** No IPC, MCP, OSC, message, environment variable or repository file adds, changes or reorders a
   view; `panel-view-order` and every new key are `panel: false, cli: false` like `profile.NAME.command`. The reloads
   stay the existing ones (window focus, `reload_config(false)`); a changed `command` still needs the person's Enter
   (design/25 §25.5.5).
8. **Compatibility.** Every key above is new except the six that exist, so no existing config line changes meaning.
   An older haetty that meets `kind = usage` says `UnknownKind` for that one view and shows the rest.

## 26.3 Input latency and memory

### 26.3.1 What exists, and what it leaves out

On record (design/25 §25.5.6, `docs/history/2026-11-22-pd.md` lines 44 to 48, kramers, `dist`): key to frame through
the daemon median 1.76 ms, p95 6.26; GUI "frame drawn in" while typing median 0.80 ms, p95 1.09.

LY5 confirmed that "frame drawn in" times only `renderer.render`, so `Win::refresh` and `Win::recompose` are in
neither number, and added `key to present N us` (from `KeyboardInput` to the first presented frame with a newer
sequence number). On a lightly loaded run the baseline gave key-to-present median 6.2 ms against "frame drawn in"
median 2.9 ms: more than half of the path is outside the rasteriser. Under load 3 to 8 the p95 was 27 to 35 ms with
baseline and folded runs (equal by construction) as far apart as panel and baseline, so the 1 ms rule is still
waiting for a quiet run. What M1 adds is the split of that path, so each candidate below can be judged by its own
share.

### 26.3.2 The measurement plan

| ID | Measures | Method | Where |
|---|---|---|---|
| M1 key-to-present | `KeyboardInput` to the present that carries the echo, split into: key to daemon echo (existing `examples/latency`), echo `Wakeup` to `recompose` start, recompose duration, render duration, present | trace points in `Win` (`window_event` key, `refresh`, `recompose`, `draw`) under `HAETTY_LOG=trace`; 300 keys at 60 ms as `measure.sh` does; report median, p95 and maximum per split | Xvfb on kramers; the Wayland present cannot be seen there, said so |
| M2 RSS over a long session | `RssAnon`, `RssFile`, thread count, the renderer's own `Renderer::memory()` string (canvas, glyph cache, damage history: `render/soft.rs`, `render/paint.rs:104`), tab count, panel view | one script sampling `/proc/PID/status` every 5 minutes over 8 hours with a scripted load: firehose output in one tab, a fake Claude tab (`scripts/e2e/fake-transcripts.py`), a view switch every 10 minutes, a resize every hour; the slope after the first hour is the number; extends the F0 soak (design/12 §10.11) rather than a new harness | a lab machine (half the cores, no sudo; the person says which, Q6) |
| M3 per-view cost | for each view: build time of its rows at 42 by 14, bytes read, reads per trigger, cells changed per refresh, redraws per minute | an `#[ignore]` test in the `layoutlook.rs` style looping the view's pure draw 1 000 times; a log line `panel view NAME: reads N, bytes B` counted by `panel.sh` | kramers |
| M4 idle wakeups | voluntary context switches and CPU ticks of GUI and daemon over 60 s idle, per configuration: no sidebar, sidebar, panel with each view, panel folded | `/proc/PID/task/*/status` before and after, as `measure.sh` already reads ticks (`ticks()`) | kramers |

Budgets (proposed, to be set from M1 and M4's baseline, not before): a built-in view builds in at most 0.2 ms at
42 by 14; a refresh reads one file once, at most 1 MiB (`tail`: 64 KiB); redraws at most `BUILT_IN_FPS`; a folded or
hidden panel costs 0 builds and 0 reads; idle wakeups attributable to the panel: 0. Key-to-present: design/25's rule
stands (p95 up by at most 1 ms over the baseline, no sample above 16 ms).

### 26.3.3 Candidate improvements to investigate

What I read: `ui.rs` `Compose::build` (1010), `damage.rs` `dirty_rows`/`merge`, `app.rs` `refresh` (2363),
`recompose` (2476), `draw` (3175), `tick` (3270), `app_sidebar.rs` `sidebar_rows` (53) and `sidebar_tick` (569),
`render/mod.rs`, `render/soft.rs` (the only renderer in `render/`), `render/paint.rs` `paint_row` (160), `haetty-core`
`Cell` and `Snapshot` (`types.rs:97`, `146`). **Seen** means in those lines; **inferred** means a conclusion I did not
verify by running or by reading every caller.

| # | Candidate | Seen | Inferred | Measure first |
|---|---|---|---|---|
| C1 | Compose copies each cell several times per frame | `Compose::build` allocates `rows` vectors of `cols` `Cell::default()`, clones each snapshot cell into them (`ui.rs:1030-1038`), then `grid.into_iter().flatten().collect()` into a second `Vec` for the `Snapshot`; `dirty_rows` then compares every row of the old and new snapshot cell by cell (`damage.rs:14`), and `Cell` holds a `String` and an `Option<Arc<str>>` (`types.rs:97`) | at 120 by 36 that is about 4 300 cells cloned two or three times per frame, each non-empty `text` an allocation; likely well under a millisecond, but it grows with the window (a 400 by 100 grid is 40 000 cells) and is paid on every keystroke | compose duration (M1 split) at 120x36 and 400x100 |
| C2 | The snapshot of an inactive tab is cloned on every `Wakeup` | `refresh` calls `handle.snapshot()` and stores it in `tabs[i].snap` for any tab `i`, active or not (`app.rs:2365-2367`); `Tab::name` reads `snap.title` | an output-heavy background tab (a build, a firehose) clones a full snapshot per wakeup although only its title is used until it is shown; also holds one full `Snapshot` per tab in memory (about 64 bytes per cell inferred from the field list: 4 300 cells is about 270 KB per tab at 120x36) | RssAnon with 1 vs 8 tabs (M2), CPU of the GUI with a firehose in a background tab |
| C3 | `sidebar_rows` rebuilds its model on every recompose | `recompose` calls it whenever the sidebar is docked (`app.rs:2521-2524`); it reads `HOME` from the environment, builds `worker_rows`, `token_line_of`, `lessons_model`, `procs_line`, hidden-section vectors (`app_sidebar.rs:53-93`) | every keystroke while Claude Code echoes causes a rebuild of the whole sidebar although it changed only when `ClaudeInfo` or a person's act did | sidebar rows build time (M3-style loop on the real function) per key |
| C4 | Damage is per row, so a panel frame repaints the chat half of its rows | `dirty_rows` returns `Vec<bool>` per row (`damage.rs:3`); `paint_row` paints a whole row; design/25 already lists "column spans" as optional | measured in LY5: a panel at 30 fps costs about 4.6 % of one core more (382 against 290 ticks over the typing) after LY5's patch-in-place fix (0.1 to 0.3 ms per program frame on the GUI thread); most of the rest is the chat half being repainted | ticks and render time with `measure-panel.sh` before and after |
| C5 | Idle timers while the sidebar shows | `sidebar_tick` arms `WORKERS_EVERY` 3 s, `LESSONS_EVERY` 1 s, `TOKENS_EVERY` 2 s, `GIT_EVERY` 10 s, `FG_EVERY` 2 s, `TOOLS_EVERY` 15 s (`app_sidebar.rs:13-17`, `app_query.rs:10`, `app_conn.rs:10`); `tick` returns the minimum as the next wakeup (`app.rs:3283`) | the idle CPU is small, but DESIGN §1 principle 4 reads "no timers while idle except cursor blink", so the sidebar is already an exception; LY5 checked: they do not stop while the window is unfocused, occluded or minimised (`sidebar_tick` checks only that the sidebar is docked or shown as an overlay) | wakeups per minute (M4) with the window focused, unfocused, minimised |
| C6 | Glyph cache and canvas growth | `Renderer::memory` reports glyph-cache entries and raster sizes and the canvas size and damage history (`render/paint.rs:104`, `render/soft.rs`) | the canvas is the window's pixels (about 33 MB at 3840x2160 with 4 bytes a pixel) plus softbuffer's own buffers; a long session with many scripts (CJK, emoji) grows the cache; whether it is bounded I did not read | M2's slope and the `memory()` line over time |
| C7 | Per-view reads | new views: `UserFile`-style one read per trigger on a thread | by construction, 0 idle cost | M3 |

Order I would investigate: M1 first (it tells whether C1 to C4 matter at all; if recompose is under 0.3 ms, C1 and
C3 stay unchanged), then M4 for C5, then M2 for C2 and C6. An improvement is accepted only with a before/after of
the same measurement and every existing reference frame pixel-identical (the frames are the proof that no
look changed).

## 26.4 Stages

Numbers continue design/25's (LY0 to LY6). LY2 to LY5 are on the branch, so only LY8's ordering and the numbers
constrain the order. Sizes are estimated lines of Rust with tests.

| Stage | Scope | Size | Depends on | Reference frames (candidates) |
|---|---|---|---|---|
| **LY7** measure first | M1's split of LY5's key-to-present (echo `Wakeup`, `refresh`, `recompose`, `draw`), M4 counters, the `measure.sh` cases; the quiet-machine rerun of `measure-panel.sh`; no behaviour change | ~200 plus script | LY5 (done) | none |
| **LY8** the configuration table | `KEYS` table in `panelview.rs`, derived errors, the error line text, the every-key-every-source test, the text rows in the palette's "Panel: choose a view" | ~350 | none (screen-independent) | `panel-view-error` (one dim line, 42 wide) |
| **LY9** `notes` and `tail` | reader extension (`paneltext.rs`: tail from the end, regular-file check, markdown subset, wrap), the two kinds, turn-end trigger | ~500 | LY2, LY4, LY8 | `panel-notes`, `panel-notes-wrapped`, `panel-tail`, `panel-tail-empty`, `panel-file-missing` |
| **LY10** `usage` | sample ring in `Win::refresh`, sparkline draw, the 80 % accent, `series`/`samples` | ~350 | LY2, LY8 | `panel-usage`, `panel-usage-80` (accent, the only coloured frame), `panel-usage-none` |
| **LY11** chosen improvements | only those of C1 to C6 that M1, M2 and M4 show to matter; each its own commit with before and after | ~100 to 400 | LY7 numbers; LY5 for C4 | none: all existing frames pixel-identical |
| **LY12** the soak | M2's 8-hour run and M3's budget table recorded; budgets fixed from the numbers | ~150 plus a record | LY9, LY10 | none |

Frames a stage must not change: every frame of design/25 (`lo-*.png`, `claude-sidebar`, `workers`, `layout-graph`)
with the new kinds unconfigured. The new kinds appear only when the person's config names them, so with no `panel-view`
line the window is byte-identical, as the panel's own off default already makes it.

Parallel work: LY7 and LY8 are independent and small; LY9 and LY10 do not share a file except `panelview.rs`, which
LY8 changes first, so they are built after LY8 and may run side by side.

## 26.5 For the person to decide

1. **Q1 Which kinds.** (a) Add `usage`, `notes` and `tail`; reject Git status, Processes, MCP servers and Agent tree,
   keep Changed-files-of-the-turn for later (recommended). (b) Add only `notes` and `tail` (nothing needs new state).
   (c) Also add Changed files of the turn. Recommended: (a).
2. **Q2 The sparkline and the usage accent.** The `usage` view draws block glyphs U+2581 to U+2588 in the normal grey
   and uses the existing 80 % / 95 % accent of §2.2 only where a value reaches it. (a) Approve as written
   (recommended); (b) glyphs but no accent in the panel (the status row keeps it); (c) no `usage` view.
3. **Q3 The configuration scheme.** (a) One `KEYS` table per kind, each key refused for other kinds, file only
   (recommended); (b) keep the ifs of `build` and add them kind by kind (smaller now, drifts later).
4. **Q4 How an error shows.** (a) One dim line in the panel for the chosen view and a palette list of all errors
   (recommended); (b) the log only; (c) also a hint row at window start (not recommended: an event writes on the
   screen).
5. **Q5 Usage history.** (a) In memory per window, gone when haetty closes (recommended: nothing new is stored);
   (b) saved in the ui state file so a restart keeps the curve (the numbers are Claude's own usage figures, in the
   same user's state folder as the other ui state).
6. **Q6 Where the 8-hour soak runs** (heavy, so it waits for you): (a) a lab machine with at most half its cores, in
   the home work folder, stopping at any password step (recommended; you name the machine); (b) kramers overnight;
   (c) shorter, 1 hour, as F0.
7. **Q7 The sidebar's idle timers** (C5). After M4: (a) pause the repeating timers while the window is unfocused or
   occluded where the platform reports it, and read once when it comes back (recommended, if M4 shows them);
   (b) leave them as the exception they are; (c) turn them into event-only reads (larger, changes what the sidebar
   shows between events).
8. **Q8 Order.** (a) LY7 and LY8 now, LY9 and LY10 after LY8, LY11 only on numbers (recommended);
   (b) the views first, measurement after (a regression would have no baseline).
9. **Q9 Which files the file views may read.** (a) Any absolute or `~/` path in your config, regular files only,
   never sent anywhere (recommended); (b) only under your home folder; (c) only files you list in a second key.
10. **Q10 The tail view's summary.** (a) No parsing, only the last lines (recommended); (b) also one dim count of lines
    containing `FAILED` or `error` (a guess at the runner's format; wrong for some runners).
11. **Q11 Notes markdown.** (a) The small subset of 22.1.3 with links as plain text (recommended); (b) plain text only,
    like Diagram (smaller); (c) more of markdown (tables, nested lists: needs a layout engine's worth of code).
