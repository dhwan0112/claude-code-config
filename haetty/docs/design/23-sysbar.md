# 23. A system bar: CPU, RAM and every graphics card at the window's bottom

**Status: proposed 2026-12-26, not approved.** A new screen element is a DESIGN §2 change: nothing here is on screen
yet. Built so far, screen-independent: the bar's text layout (`crates/haetty-gui/src/sysbar.rs`) and the candidate
pictures (`crates/haetty-gui/src/sysbarlook.rs`, an ignored dump test), both behind `#[cfg(test)] mod` lines in
`main.rs`; the measurement module (`sysusage.rs`, also `#[cfg(test)]`) and the settings are on `haetty/sysbar` with
them since 2026-12-27 (record `docs/history/2026-12-26-sysbar.md`), and `BarInput::from(&sysusage::Sample)` joins
the two. The commit that puts the bar on screen, its DESIGN §2 text (§23.14) and its reference frames (§23.15) come
only after the person approves a picture, in the person's own "DESIGN §2 change, approved" commit. Written on
kramers, branch `haetty/sysbar-look` from `haetty/sysbar` = `main` `bec3449d` (protocol 34); facts about the code were
read there.

## 23.1 The person's words

- 2026-12-26: "똑같은 바가 haetty 좌하단에서도 있게 해줄래?" (could the same bar be at haetty's bottom left too?),
  "좌하단 공간 따로 할당해" (give the bottom left its own space), "그래픽카드 여러개면 다 띄워 생략하지 말고" (with
  several graphics cards show them all, do not leave any out). The "same bar" is the person's Windows tool
  taskbar-usage (§23.2).
- Later the same day, a change that overrides "bottom left": the bar's position is a setting, bottom right or bottom
  left, **default bottom right**, in the config file, the settings panel and the README table, applied while running.
  On either side the bar has its own reserved place and covers none of the terminal content, the status row, hints,
  the settings button ⚙, the narrow-window mark ▐, the right sidebar and its footer; values changing never change
  widths or the layout. The bottom right easily collides with those elements, so this document says how each
  collision is handled (§23.5).

## 23.2 What taskbar-usage shows

A Windows program that draws CPU, RAM and GPU use in % as text left of the notification area. Its drawing
(`src/draw.rs`, `lay_out` and `value_text`): each item has a label (`CPU`, `RAM`, `GPU`) and a value; every item
reserves the width of `100%` and right-aligns its value in it, so the width never shakes; `lines = 2` (its default)
puts the label above the value, each column as wide as the wider of the two, `lines = 1` puts the value right of the
label; a value it cannot read shows `--`. It shows one GPU (the busiest, or one the config names). haetty's bar takes
the look and the fixed-width rule, and differs in three ways: every graphics card has a cell of its own with a short
name (`780M`, `B580`, `7800`; virtual adapters excluded); haetty's greys instead of the taskbar's white; a cell grid
instead of pixels (§23.3).

## 23.3 The bar (`sysbar.rs`)

- One pure function, `lay(input, slots, room, form, side) -> Bar`. `BarInput { cpu, ram, gpus: [Card { key, name,
  percent }] }` is the bar's own input; the measurement module's `Sample` converts to it (`Gpu { key, name, percent }`,
  the key being the card's PCI address or adapter key). `Slots` is the card list frozen at the person's last act
  (§23.9), by key. `Room { cols, keep, tail }` is the row the bar shares: its width, the columns its
  neighbour (the hint place, or the status row's items) keeps at least (24), and the columns at the row's right end
  kept for others (2: the ⚙). `Side` is `right` (default) or `left`.
- Cells: `CPU`, `RAM`, then each card in slot order. A value is always 4 columns, right-aligned: `100%`, ` 12%`,
  `  3%`, `  --`. A cell is `LABEL` + 1 + 4 columns; cells are 2 apart; 1 blank column leads. So the KDH02 machine
  (780M, B580, 7800) reads ` CPU  12%  RAM  48%  780M   3%  B580  71%  7800   --` (52 columns), this machine
  (kramers, one Intel UHD 620) ` CPU   7%  RAM  41%  620   2%` (29 columns).
- Which cards and in what order come from the measurement module: PCI address order, the same after every restart
  (discrete first is question 71); virtual adapters excluded (display-only physical adapters: question 70); two cards
  of one name numbered (`7800#1`, `7800#2`).
- No value change changes a width: widths come from the labels and the slots only (unit test
  `widths_never_follow_values` walks values 0, 100, unreadable and mixed on every form, side and width).
- Colours: labels dim, values normal, `--` dim, the separator of the last rung dim; never an accent colour, even at
  100 %. `ui::level_color` turns a status-row value of 80 % and 95 % into colours 3 and 9, which is right for context
  and rate limits (a state the person acts on); a busy CPU or GPU is not such a state, and a long build would keep an
  accent on an idle screen, which §2.2 forbids ("accent only for state", "idle screen shows no accent colour").
- `Bar` gives `span()` (the columns it paints, `x0` by the side), `place()` (the neighbour's columns, `None` when the
  neighbour yields), `yielded`, `rows`, `row_text(row)` and `paint(row, cells, greys, bg)`.

## 23.4 The candidates

Abbreviations as in the pictures (§23.6): **cc-sidebar** a Claude Code tab, 160 × 40, sidebar docked; **cc-hidden**
the same with the sidebar hidden by Ctrl+Shift+S (status row back); **shell-sidebar** a shell tab (two tabs, so a
tab bar), 160 × 40; **shell-narrow** the same at 120 × 36; **narrow** the default window 120 × 36 with a Claude Code
tab (▐ and the status row); **panes-sidebar** two panes side by side 250 × 50, sidebar docked; **panes-undocked** two
panes 180 × 40, sidebar undocked by width (the Claude Code pane has its own status row); **w121** a 121-column window,
sidebar docked; **w70** a 70-column window (the ladder, §23.8).

- **(가1) A dedicated last row of the whole window.** `Frame` gets a `foot` row taken from the settings only; every
  session is one row shorter. The bar is at the row's right end (default) or left end; the rest of the row is the
  **hint place** (hints and link targets, §23.5). The ⚙ stays the window's last cell (today's `gear_place`), which
  is now on this row, and the bar's room keeps those 2 columns free. The Claude Code status row, when there is one,
  stays its own row above, with ▐ and its items in today's columns. The docked sidebar and the diff dock end one row
  higher, so the sidebar's footer is not covered; the bar row runs under them.
- **(가2) A dedicated last row of the chat column only, merged into the Claude Code status row where there is one.**
  With the sidebar docked: the chat column's last row (the bar at its right end, one blank before the sidebar's
  line, or at its left end), the sidebar keeps the full height and the ⚙ stays its last cell. A Claude Code tab
  without the docked sidebar: the bar goes into the status row, at its right end before ▐ and ⚙ (or at its left
  end), and the status items get what is left (64 columns at 120). A shell tab without the docked sidebar: a row of
  its own as in (가1). Two panes without the docked sidebar: a window-wide row under both, as in (가1), since a bar
  in one pane's status row would make the panes differ.
- **(나) The side regions' own last rows.** Right (default): while the sidebar is docked, a 2-row block at the
  sidebar's bottom under its footer (the footer moves up 2 rows; the two-line form, since one line of five cells is
  52 columns and the sidebar has 41); no session changes. Without the docked sidebar, (가1). Left: while design/21's
  git strip is shown, the strip's bottom rows, one cell per row (`CPU   12%`, 9 columns); the commit rows end 6 rows
  higher. The strip then needs a width floor of 10 (9 usable columns; design/21 allows a drag down to 8): proposed
  `strip_narrow_width` 10–19. Without the strip (the default `git-strip = off`, a window under 134 columns, the
  sidebar undocked), (가1).

Session sizes (columns × rows of each terminal; the pictures' scenes; "today" is `main` without a bar):

| Scene | Today | (가1) right or left | (가2) | (나) right | (나) left (strip on) |
|---|---|---|---|---|---|
| cc-sidebar 160 × 40 | 118 × 40 | 118 × 39 | 118 × 39 | 118 × 40 | 106 × 40 (strip: same as without a bar) |
| cc-hidden 160 × 40 | 160 × 39 | 160 × 38 | 160 × 39 (merged) | 160 × 38 (as (가1)) | 148 × 39 (strip) |
| shell-sidebar 160 × 40, two tabs | 118 × 39 | 118 × 38 | 118 × 38 | 118 × 39 | 106 × 39 |
| shell-narrow 120 × 36, two tabs | 120 × 35 | 120 × 34 | 120 × 34 | 120 × 34 | 120 × 34 |
| narrow 120 × 36 | 120 × 35 | 120 × 34 | 120 × 35 (merged) | 120 × 34 | 120 × 34 |
| panes-sidebar 250 × 50 | 103 × 50, 104 × 50 | 103 × 49, 104 × 49 | 103 × 49, 104 × 49 | 103 × 50, 104 × 50 | 97 × 50, 98 × 50 |
| panes-undocked 180 × 40 | 89 × 39, 90 × 40 | 89 × 38, 90 × 39 | 89 × 38, 90 × 39 | as (가1) | as (가1) |
| w121 121 × 36 | 79 × 36 | 79 × 35 | 79 × 35 | 79 × 36 | 79 × 35 (no strip at 121) |

What each costs every tab kind: (가1) one row in every tab and every layout, the same rule everywhere. (가2) one row
in shell tabs and in Claude Code tabs beside the docked sidebar; none in a Claude Code tab with a status row, which
loses 52 columns of its items instead. (나) none while its side region is shown, one row (as (가1)) otherwise; the
session size then changes when the person's resize docks or undocks the sidebar (already a resize), and on the left
also when the strip appears or hides: one more condition for the session's size.

## 23.5 Bottom-right collisions

Every element of the bottom-right corner, and how the recommended candidate (가1) handles it (the unit tests in
`sysbarlook.rs`, `the_bottom_right_corner_keeps_its_elements` and `every_scene_keeps_its_bar_whole_and_grey`, check
the cells; the pictures show it):

| Element | Today | (가1), bar on the right (default) | (가1), bar on the left |
|---|---|---|---|
| ⚙ in a Claude Code tab | the status row's last column (`gear_place` = the window's last cell) | the window's last cell, now on the bar row; `Room.tail` keeps the row's last 2 columns out of the bar; the status row's last 2 columns stay blank, so nothing on it moves (`narrow`) | the same cell; the hint place ends before it |
| ⚙ with the sidebar docked | the sidebar's last cell (= the window's last) | the window's last cell on the bar row; the sidebar ends a row higher (`cc-sidebar`) | the same |
| ⚙ in a shell tab | drawn over the window's last cell while the pointer is in the last 6 columns of the bottom 2 rows | the same cell, which is now the bar row's reserved tail; it covers nothing (`hover-gear`) | the same |
| ▐ narrow mark | the status row, two columns left of the ⚙'s column (cols − 4) | stays on the status row at cols − 4, the row above the bar (`narrow`, `w70`) | the same |
| Hints (right-aligned, e.g. `connection lost · Enter to reconnect`) | over the bottom row, up to its whole width: terminal content, the status row or the sidebar's footer | in the hint place, the bar row left of the bar, right-aligned against it; nothing else is covered (`hint`, `hint-sidebar`); at the ladder's last rung the place yields and the hint is drawn over the row above, as today over the bottom row (`ladder-48`) | in the hint place right of the bar, right-aligned before the ⚙'s columns |
| Link target (OSC 8 under the pointer) | fills the bottom row (the top row while the pointer is on the bottom row) | in the hint place, left-aligned, scheme and host whole (`link`); a place too narrow for them uses the row above; the top-row rule stays (the pointer on the bar row counts as the bottom row) | the same, right of the bar |
| The sidebar's footer (folder:branch, `updated N ago`) and its `│` line | the sidebar's last 1–2 rows, to the window's bottom | the sidebar ends one row higher; the footer is its last rows as today; the line stops above the bar row (`cc-sidebar`, `w121`) | the same |
| The sidebar over a narrow window (Ctrl+Shift+S) | over the right edge, the whole height below the tab bar | above the bar row: `status_rows()` counts the bar row, so every overlay (the settings panel, the palette, the Git screen, Fleet, Processes, agent records) stays off it | the same |
| Diff dock | rows from below the tab bar to the bottom, left of the sidebar | its area is one row shorter and ends above the bar row (`dock`) | the same |
| Split panes' status rows | each Claude Code pane's last row (sidebar undocked) | unchanged; the bar row is window-wide under both panes, the separator stops above it (`panes-undocked`, `panes-sidebar`) | the same |
| `esc to interrupt` | the status row's right end | unchanged (status row) | unchanged |
| Mouse on the bottom row | the program's row, a selection, the hover zone of the ⚙ | the bar row is haetty's: no click, wheel or selection reaches the program from it (routed like the status row); the ⚙'s hover zone stays the last 6 columns of the bottom 2 rows | the same |

For the other candidates, briefly: (가2) right keeps the sidebar's full height and its ⚙ cell, puts the bar one blank
left of the sidebar's line, and in a status row puts the bar before ▐ and ⚙ (both keep their columns, the items end
52 columns earlier: `sb-ga2-right-narrow`, `long-status`); hints go into the chat row's or the items' place. (나)
right puts the ⚙ on the block's last row (the bar's 2 tail columns), moves the footer up 2 rows, and leaves hints and
link targets as today but bounded to the chat column, where they still cover the terminal's last row.

## 23.6 The pictures

Rendered by `sysbarlook::update_sysbar_dumps` (ignored; it returns unless `HAETTY_LOOK_DIR` is set) in IBM Plex Mono
13 pt from `main`'s own drawing functions (`sidebar::draw`, `ui::status_row_gear`, `ui::tab_bar`, `Compose::build`,
program screens built like the reference tests') with the bar's cells painted in, for the three themes, into
`/home/kim/m4/sysbar-look/`. They are candidates for the person to look at, not reference frames. Names:
`sb-<candidate>-<right|left>-<scene>-<theme>.png`, candidate `ga1`, `ga2`, `na`, theme `ibm-5153-cga`,
`haetty-classic`, `ibm-5153-cga-black`. Every scene below exists for `right` and `left`. The KDH02 machine's three
cards (780M 3 %, B580 71 %, 7800 9 %) are in every scene but `single-620`.

Every candidate (`ga1`, `ga2`, `na`):

| Scene | Window | Shows |
|---|---|---|
| `cc-sidebar` | 160 × 40 | a Claude Code tab with the docked sidebar |
| `cc-hidden` | 160 × 40 | the same window with the sidebar hidden (Ctrl+Shift+S): the status row is back; `na-left` has the git strip |
| `shell-sidebar` | 160 × 40 | a shell tab (and a tab bar) with the docked sidebar |
| `shell-narrow` | 120 × 36 | a shell tab without the sidebar |
| `narrow` | 120 × 36 | the default window: a Claude Code tab with ▐ and the status row |
| `panes-sidebar` | 250 × 50 | two panes side by side with the docked sidebar |
| `panes-undocked` | 180 × 40 | two panes with the sidebar undocked by width: the Claude Code pane's own status row |
| `w121` | 121 × 36 | the narrowest docked window (chat 79 columns) |
| `w70` | 70 × 24 | a narrow Claude Code window: the ladder's `Short` rung (`C`, `R`, `780`, `580`, `7800`) |

The recommended candidate `ga1` also:

| Scene | Window | Shows |
|---|---|---|
| `hot-0-before` | 120 × 30 | a shell tab, three cards |
| `hot-1-plugged` | 120 × 30 | an A770 was plugged in: nothing changes until the person's next act |
| `hot-2-after-act` | 120 × 30 | after the act (a resize, a setting change, a restart): four cards, the hint place narrower |
| `hot-3-removed` | 120 × 30 | the B580 was removed: its cell stays and shows `--` until the next act |
| `unreadable` | 120 × 36 | the 7800 cannot be read: `--` |
| `forms` | 120 × 30, twice | the one-line form (left half) beside the two-line form (right half, two reserved rows) |
| `long-status` | 120 × 36 | the status row with a long row of items (busy, three limits, cost, 12 files) above the bar |
| `hint` | 120 × 36 | a hint (`connection lost · Enter to reconnect`) in the hint place beside the bar |
| `hint-sidebar` | 160 × 40 | the same with the docked sidebar: the footer stays visible |
| `hover-gear` | 120 × 36 | a shell tab with the pointer at the corner: the ⚙ in the reserved tail |
| `link` | 120 × 36 | a link target in the hint place |
| `dock` | 230 × 40 | the diff dock open beside the docked sidebar: both end above the bar row |
| `single-620` | 160 × 40 | this machine's one card (620) |
| `ladder-78`, `ladder-72`, `ladder-60`, `ladder-48` | 78, 72, 60, 48 × 24 | the rungs `Tight`, `Short`, `Bare`, and the last step (the hint yields to the row above) |

`ga2` also has `long-status` and `hint` (the merged status row). 276 files in all (92 per theme).

## 23.7 One line or two lines

| | One line (recommended) | Two lines |
|---|---|---|
| Rows | 1 | 2 (taskbar-usage's default, because a taskbar is two text lines high) |
| Width, KDH02 | 52 columns | 29 columns |
| Width, one card | 29 | 17 |
| Cost in (가1) | every session one row shorter | two rows shorter |
| Where it fits | any row ≥ 79 columns at the first rung | (나)'s sidebar block (41 columns) |

Recommendation: one line in (가1) and (가2); the two-line form only where the room is narrow and tall, which is (나)'s
sidebar block. A two-line (가1) costs a second row in every tab for 23 columns that the row has anyway.

## 23.8 Narrow windows: the ladder

The rung is chosen by the row's width and the number of frozen slots only, never by a value (`rung_for`). With the
KDH02 machine's five cells, in (가1) (the hint place keeps 24 columns, the ⚙ 2):

| Rung | What changes | Bar width | Window columns |
|---|---|---|---|
| `Wide` | as §23.3 | 52 | ≥ 79 |
| `Tight` | cells 1 apart | 48 | 75–78 |
| `Short` | labels `C`, `R`, card names cut to their digits (`780`, `580`, `7800`; `#2` marks kept) | 42 | 69–74 |
| `Bare` | values only, a dim `│` between them, in slot order | 25 | 52–68 |
| last step | the hint place yields: a hint is drawn over the row above while it shows, as today over the bottom row | 25 | 27–51 |
| cut | below the bar's own width the bar is cut at the right with a dim `…` | 24 or less | < 27 |

With one card (this machine): `Wide` from 56, `Tight` 54–55, `Short` 50–53, `Bare` 42–49, the last step below.
Every card keeps its cell on every rung; nothing is merged or dropped (`the_ladder_steps_down_by_window_width_only`).
Proposed for the last step: the hint place yields, not the bar, because a hint shows for seconds and the bar is the
person's permanent element; drawing the hint one row up is today's behaviour one row higher. Alternatives: the bar
yields while a hint shows (the values vanish for seconds), or the bar wraps into a second reserved row (a row more in
every narrow window).

## 23.9 Graphics cards plugged in or removed

Recommended (implemented in `Slots`, tested both ways): the slots are frozen at the person's acts: a resize, a setting
change, Ctrl+Shift+S, a restart. A removed card keeps its cell, showing `--`, until the next act; a card plugged in
meanwhile is not shown until the next act, then it takes its place in the card order and the hint place gets narrower
(`hot-*`). Nothing moves on the event itself, which is §2.1's rule read strictly.

- The slots hold each card's key (`Gpu.key`, the PCI address or adapter key) with the name it had when frozen, and a
  value is found by key. The measurement module numbers cards of one model (`7800#1`, `7800#2`) only while there are
  two, so a plug or an unplug renames the card that stays; matched by key it keeps its value under its frozen label
  until the next act takes the new name (`a_card_renamed_by_a_plug_or_an_unplug_keeps_its_value`). Two cards are never
  merged into one cell, even with the same name (`two_cards_of_one_model_keep_their_own_cells`).
- The first freeze is part of the window's start, not an act and not an event. Recommended: the window takes one
  `Sampler::sample` on the main thread before its first frame and settles the slots from it (`Slots::settle`), then
  hands the sampler to `Runner::start`; the first sample already lists every card on both systems (Linux reads the DRM
  nodes in `sample`, Windows enumerates the adapters on its first read), with values `--` until the second reading,
  so the first frame has every card's cell. Fallback, if that sample proves too slow on Windows (unmeasured): the
  slots stay unsettled (`Slots::default()`, CPU and RAM only) until the first `UserEvent::Sysbar`, which settles them
  once (`settle` returns `true` and the window relays out that one time); every later Sample only waits for an act.
  `the_first_sample_settles_the_slots_and_later_ones_wait_for_an_act` tests both.
- No change counter is needed: the window keeps the latest Sample, and at an act freezes from it; the new `Slots`
  differ from the old ones exactly when a card came or went, so an act with an unchanged list relays out nothing new.
  `Slots::unshown(&input)` counts the cards waiting for an act (for the log's count, never a name).
Alternative: a new card appears at once at the bar's outer end (for the right side, its left end, moving only the
hint place's bound); it shows the card sooner, but an event then changes the place of the hint and, in (가2), of the
status items.

## 23.10 Which machine's values a remote tab shows

Proposed: always the machine the window runs on (the bar says how loaded this computer is, as taskbar-usage does). A
later option to show the active remote tab's host would need the daemon to answer a new query, which is a protocol
change (`crates/haetty-proto` wire and query are protected): the person's decision, not part of this stage. An ssh tab
without a haetty daemon on the other side has no way to give the values at all.

## 23.11 Lightness

- Sampling only while the window is visible: not `Occluded`, not minimised (`is_minimized() == Some(true)`), not 0 × 0
  (a Windows minimise). Focus loss is not hidden. The sampler pauses (`Sampler::pause`) and re-baselines when shown,
  so the first values after showing are `--` for one interval.
- The Wayland gap: winit 0.30 reports neither occlusion nor minimising on Wayland, so there the sampler keeps reading
  at its interval while the window is covered or minimised (design/21 §21.5.6 found the same). The cost is one
  sample per interval (estimated under 0.5 ms, survey of the measurement module), but it is not zero.
- Drawing: a new sample changes at most the bar's row; the window recomposes only when the formatted text changes,
  and the damage tracking repaints that one row (`damage::dirty_rows`, row granularity).
- `sysbar = off` stops the sampler thread and frees the row (one relayout, the person's act).
- The idle-CPU measurement with the bar on and off belongs to the measurement helper (it needs both heavy slots and a
  quiet machine); not measured here.

## 23.12 Settings

On the measurement helper's branch (group Window, applied while running, in the panel and the README table):
`sysbar = on | off` (default `on`), `sysbar-interval = 1000` (ms, 200–60000, taskbar-usage's range),
`sysbar-position = right | left` (default `right`). The layout function takes the side as its input (`Side`), and the
tests run every case for both sides. Turning the bar on or off, or moving it, is a person's act: one relayout through
`pending_relayout`, as a font change does.

## 23.13 Windows

Unverified here: the Windows measurement (taskbar-usage's way: `GetSystemTimes`, `GlobalMemoryStatusEx`, PDH "GPU
Engine" counters per adapter LUID; windows-sys features to add), the minimise test (0 × 0 resize), and every picture's
look on Windows' font rasteriser. The layout function and the pictures are platform-independent.

## 23.14 Proposed DESIGN §2 text (for the recommended candidate)

To be added to §2.1 only in the person's own "DESIGN §2 change, approved" commit, with the frames of §23.15:

- The system bar (stage SB1, design/23): with `sysbar = on` (default) the window's last row is the bar's in every
  tab and layout, reserved from the first frame: CPU, RAM and every graphics card the machine has (virtual adapters
  excluded), each a short name and a value 4 columns wide, right-aligned (`100%`, `  3%`, `  --` when it cannot be
  read), at the row's right end (`sysbar-position = right`, default) or left end (`left`); labels dim, values in the
  normal grey, never an accent colour. Every session is one row shorter; a Claude Code tab's status row stays its own
  row above it. The rest of the row is where hints and link targets show; the ⚙ stays the window's last cell, and the
  docked sidebar, the diff dock and overlays end above the row. A narrower window steps the bar down by its width and
  its card count only (gap 1, then short names, then values only); a card plugged in or removed changes the bar only
  at the person's next act, a removed card showing `--` until then. It shows the machine the window runs on, and
  measures only while the window is visible. Reference frames `sysbar-*`.
- §2.3: "With one tab: no element besides the terminal and the status line (or the sidebar)" gains "and the system
  bar's row while `sysbar = on`". §2.1's "a shell tab has no status line and gets the whole height" gains "but the
  system bar's row"; the console-host bullet's "a shell tab has no status row and none may be reserved for it" stays
  true of the status row.

## 23.15 Reference frames

The approved commit adds, each in the three themes: `sysbar-claude-sidebar` (160 × 40), `sysbar-claude-hidden`,
`sysbar-shell`, `sysbar-narrow` (120 × 36), `sysbar-panes` (250 × 50), `sysbar-121`, `sysbar-left` (the narrow
window with `sysbar-position = left`), `sysbar-hint`. The existing frames are composed from `Compose` by hand, not by
`recompose`, and the bar is painted after `build()`, so no existing frame changes pixels (survey of the screen). The
e2e checks that assert session sizes (§3.10's "a shell tab 70x11 beside a Claude Code tab 70x10") change by one row;
the same commit updates them.

## 23.16 The implementation stage after approval (SB1)

1. `Frame.foot` from the settings only; `geo_with` subtracts it, `requested_grid` adds it (the first session keeps
   `--rows`), `status_rows()` counts it so every overlay stays off it.
2. The bar painted after `Compose::build()` in `recompose`; hints and link targets drawn into `Bar::place()` (a left or
   right bound in `ui::hint` and `ui::link_row`); `gear_place` unchanged.
3. The first sample on the main thread before the first frame and `Slots::settle` from it (§23.9), then the sampler
   thread with `UserEvent::Sysbar(Sample)` (a Sample that finds the slots unsettled settles them once), the visibility
   gate, `Slots::freeze` from the latest Sample at the acts of §23.9, `recompose` only when the text changed.
4. Mouse routing of the bar row like the status row.
5. Settings applied live; the README table regenerated; the reference frames of §23.15; the e2e size checks.
6. Merge order: after the measurement module and the new-window key (`haetty/sysbar`); MW1 (several windows, branch
   `haetty/mw1`) keeps one window per process, so each window samples on its own (N windows, N samplers); a shared
   sampler would need the daemon (a protocol change). design/21's strip (branch `haetty/layout`) is untouched by (가1).
   The three helper branches were cherry-picked onto `haetty/sysbar` in the order measurement, new window, look; the
   only conflicts were `main.rs`'s `#[cfg(test)] mod` lines and the `docs/code` sections, kept in name order.

## 23.17 Questions for the person

In `docs/waiting-for-person.md`, items 62 to 71: the candidate (recommended (가1), right and left), one or two lines
(one), the default on (as asked), the default side right (as asked), the hotplug rule (frozen until the next act),
the remote source (this machine), the ladder's last step (the hint yields), the Wayland gap (keep sampling), display-only
adapters (excluded), the card order (PCI address order).

## 23.18 Recommendation

**(가1), on the right by default and the same on the left.** Reasons:

- One rule for every tab kind and layout: every session is one row shorter, always, decided by the window and the
  settings only. (가2) saves that row only for a Claude Code tab with a status row, and pays for it with 52 columns of
  the status row's items (`sb-ga2-right-long-status`: the limits and the files count are cut) and with two different
  places for the same bar.
- Hints and link targets get a home: today they cover the terminal's last row, the status row or the sidebar's footer;
  in (가1) they sit beside the bar and cover nothing.
- The sidebar's footer is never covered and keeps its look; (나) right moves it up and squeezes the bar into two
  lines.
- The ⚙ keeps its cell (`gear_place` does not change) and ▐ keeps its column; at the right the bar sits between the
  hint place and the ⚙'s reserved columns, at the left between the window's edge and the hint place.
- The strip of (나) left exists only with `git-strip` on (default off) and from 134 columns, so (나) would be (가1) in
  the default window anyway, with a session size that changes with one more condition.

On the left the same holds; the left side moves the hint place to the right of the bar, nearer the ⚙, which is where
today's right-aligned hints already are.
