# 23. A system bar: CPU, RAM and every graphics card at the window's bottom

**Status: proposed 2026-12-26; layout chosen by the person 2026-12-27: (나); not approved as a DESIGN §2 change.** A
new screen element is a DESIGN §2 change. On 2026-12-27 the person asked for the screen work to start without waiting
for the approval of a picture, then chose candidate (나) (§23.4): on the right (default) beside the docked sidebar
the bar is a block at the sidebar's bottom, elsewhere (가1)'s last row. Stage SB1 with that choice was built on branch
`haetty/sysbar-ui` and landed on `haetty/sysbar` (§23.16 says which steps, §23.19 where the choice lives, §23.20 what
the sidebar's other branches must call), not on `main`; the §2 text (§23.14), the reference frames (§23.15) and the
main merge still wait for the approval of the real-window pictures, in the person's own "DESIGN §2 change, approved"
commit. Before SB1 the bar's text layout (`crates/haetty-gui/src/sysbar.rs`), the candidate pictures
(`crates/haetty-gui/src/sysbarlook.rs`, an ignored dump test) and the measurement module (`sysusage.rs`, joined with
the settings on `haetty/sysbar` on 2026-12-27, record `docs/history/2026-12-26-sysbar.md`, with
`BarInput::from(&sysusage::Sample)` between the two) were behind `#[cfg(test)] mod` lines in `main.rs`; since SB1
`sysbar.rs`, `sysusage.rs` and `sysbar_place.rs` are in the binary. Written on kramers, branch `haetty/sysbar-look`
from `haetty/sysbar` = `main` `bec3449d` (protocol 34); facts about the code were read there.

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
- 2026-12-27: start the screen work now without waiting for a picture's approval, in parallel with other work; the
  layout seam easy to change; the real-window pictures with the push. Then the layout decision (§23.4): (나), the
  picture `sb-na-right-cc-sidebar`; right: with the sidebar, two lines at its bottom with the folder line moved up and
  no terminal row lost, without it (가1)'s last row; left: the git strip's bottom rows once it exists, (가1) until then;
  "터미널 크기는 사용자가 사이드바를 열고 닫거나 창 크기를 바꿀 때만 달라지고, 값이 바뀌거나 이벤트가 와서 달라지면
  안 됩니다" (the terminal size changes only when the person opens or closes the sidebar or resizes the window, never
  because a value changed or an event came); "그래픽카드가 많아 두 줄에 다 들어가지 않으면 카드를 빼지 말고 줄을
  늘려 모두 보여 줍니다" (when many cards do not fit in two lines, add lines rather than drop a card); the sidebar
  collapsed by `haetty/programs` and the device list of `haetty/devices` in the tests and the records (§23.20).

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
  `  3%`, `  --`. A cell is `LABEL` + 1 + 4 columns; cells are 2 apart; 1 blank column leads. So the Windows PC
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
- Bands (2026-12-27, no card dropped): when no rung fits one row and the cells are wider than the free columns, the
  cells are packed in order into bands of at most the free width (`Form::One` at `Bare`, `Form::Two` at `Wide`, two
  rows per band), each band right-aligned on the right side and left-aligned on the left. `rows_for(form, slots, room)`
  is the rows `lay` gives, from the slots and the room only; the placement reserves them (§23.19).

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

**The person's choice, 2026-12-27: (나).** Verbatim: "바의 배치는 (나)로 정했습니다. 설계 23 §23.4의 (나)이고, 그림은
sb-na-right-cc-sidebar입니다. 권고안 (가1) 대신 이것으로 그려 주세요." (the layout is (나), §23.4's (나), the picture
`sb-na-right-cc-sidebar`; draw this instead of the recommended (가1)). As built on `haetty/sysbar-ui` and landed on
`haetty/sysbar` (2026-12-27):

- Right (default), sidebar docked and shown: a block at the sidebar's bottom in the two-line form (labels over values,
  right-aligned before the ⚙'s 2 columns); the sidebar's footer moves up by the block's rows; no session loses a row.
  When the cards do not fit in one two-line band at the sidebar's width, the block takes more bands (4, 6, ... rows)
  until every card is shown (`sb-real-right-six-sidebar`: six cards, four rows).
- Right without a docked sidebar (hidden by Ctrl+Shift+S, undocked by the window's width or by two panes, or collapsed
  by another feature): (가1), the window's last row, unchanged from the (가1) code.
- Left (`sysbar-position = left`): (가1) for now. The git strip (design/21, branch `haetty/layout`) is not on `main`;
  moving the left bar into the strip's bottom rows is a task for after `haetty/layout` is merged (§23.20).
- The terminal size changes only at the person's acts (opening or closing the sidebar, resizing the window, a sysbar
  setting), never because a value changed or an event came (§23.9, tested in §23.20).

The recommendation (가1) of §23.18 stays below as the record of what was proposed.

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

The chosen (나), as built (`sysbarshot.rs` checks every cell of the docked scenes: `check_block`):

| Element | (나) right, sidebar docked: the block | Without the docked sidebar, or on the left: (가1) |
|---|---|---|
| Terminal content | untouched: every session keeps the height it has today (`cc-sidebar` 118 × 40) | one row shorter, as the (가1) table above |
| The sidebar's footer (folder:branch, `updated N ago`) | the last rows of the sidebar above the block: `sidebar::draw` gets `Place::panel_rows(area)` rows (the sidebar's height minus the block), so the footer and every section end above the block | the sidebar ends a row higher, as above |
| The sidebar's `│` line | runs through the block's rows to the window's bottom | stops above the bar row |
| ⚙ | the window's last cell = the block's last row's last column, in the bar's 2 tail columns (`gear_place` unchanged) | as above |
| ▐ narrow mark | not drawn (it shows only without the docked sidebar) | as above |
| Hints | the window's last row as today, bounded to the columns left of the sidebar (over the terminal's last row, as today); never over the sidebar's footer or the block | the hint place on the bar row |
| Link target | the window's last row as today (the top row while the pointer is on it), bounded to the columns left of the sidebar | the hint place, or the row above |
| Diff dock | full height, left of the sidebar | ends above the bar row |
| Overlays (settings panel, palette, Git screen, Fleet, ...) | the chat column as today (`status_rows()` adds nothing) | above the bar row |
| Mouse | the block is part of the sidebar: no click, wheel or selection reaches the program from it; it has no sidebar hit | the bar row is haetty's |
| Many cards | the block takes more two-line bands, never drops a card | the ladder; below `Bare` a second row, never a cut card (§23.8) |
| A card plugged in or removed | nothing moves until the person's next act; at the act the block may gain or lose a band (the sidebar's rows change, no session's) | nothing moves until the act (the rows change only below `Bare`) |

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
`haetty-classic`, `ibm-5153-cga-black`. Every scene below exists for `right` and `left`. The Windows PC's three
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

`ga2` also has `long-status` and `hint` (the merged status row). 276 files in all (92 per theme). The `na-right`
scenes with the docked sidebar are drawn by the window's own path since the person chose (나) (`sysbarshot::real`).

The real-window pictures (`sysbarshot::update_sysbar_real_dumps`, same switches, same folder): `sb-real-<right|left>-<scene>-<theme>.png`
for the scenes `cc-sidebar`, `cc-hidden`, `shell-sidebar`, `shell-narrow`, `narrow`, `panes-sidebar`, `panes-undocked`,
`w121`, `w70`, `hint`, `hint-sidebar`, `link`, `dock`, `hover-gear`, `single-620`, `ladder-48` (as above), and
`collapsed` (160 × 40, a shell tab whose sidebar another feature collapsed: the last row), `devices` (160 × 40, the
sidebar filled to its last row by a stand-in list through the Log section), `devices-short` (160 × 14, the same in a
short window), `six-sidebar` (160 × 40, six cards 780M, B580, 7800, A770, 4090, 620: a four-row block), `six-narrow`
(120 × 36, six cards on the last row), `six-w40` (40 × 24, six cards: the last row takes a second row). 132 files
(44 per theme). Composed with `sysbar_place::place` and `Place::compose` as `recompose` does.

In the repository (`docs/look/`, copies of the real-window pictures of 2026-12-27, re-encoded losslessly; the commands
that make them are in `docs/history/2026-12-26-sysbar.md`, "Making the pictures"), theme `ibm-5153-cga` unless named:

| Scene | Right (default) | Left |
|---|---|---|
| `cc-sidebar` | [right](../look/sb-real-right-cc-sidebar-ibm-5153-cga.png) | [left](../look/sb-real-left-cc-sidebar-ibm-5153-cga.png) |
| `cc-hidden` | [right](../look/sb-real-right-cc-hidden-ibm-5153-cga.png) | [left](../look/sb-real-left-cc-hidden-ibm-5153-cga.png) |
| `shell-sidebar` | [right](../look/sb-real-right-shell-sidebar-ibm-5153-cga.png) | [left](../look/sb-real-left-shell-sidebar-ibm-5153-cga.png) |
| `shell-narrow` | [right](../look/sb-real-right-shell-narrow-ibm-5153-cga.png) | [left](../look/sb-real-left-shell-narrow-ibm-5153-cga.png) |
| `narrow` | [right](../look/sb-real-right-narrow-ibm-5153-cga.png) | [left](../look/sb-real-left-narrow-ibm-5153-cga.png) |
| `panes-sidebar` | [right](../look/sb-real-right-panes-sidebar-ibm-5153-cga.png) | [left](../look/sb-real-left-panes-sidebar-ibm-5153-cga.png) |
| `panes-undocked` | [right](../look/sb-real-right-panes-undocked-ibm-5153-cga.png) | [left](../look/sb-real-left-panes-undocked-ibm-5153-cga.png) |
| `w70` | [right](../look/sb-real-right-w70-ibm-5153-cga.png) | [left](../look/sb-real-left-w70-ibm-5153-cga.png) |
| `collapsed` | [right](../look/sb-real-right-collapsed-ibm-5153-cga.png) | in `/home/kim/m4/sysbar-look/` only |
| `devices` | [right](../look/sb-real-right-devices-ibm-5153-cga.png) | in `/home/kim/m4/sysbar-look/` only |
| `six-sidebar` | [right](../look/sb-real-right-six-sidebar-ibm-5153-cga.png) | in `/home/kim/m4/sysbar-look/` only |
| `cc-sidebar`, `haetty-classic` | [right](../look/sb-real-right-cc-sidebar-haetty-classic.png) | [left](../look/sb-real-left-cc-sidebar-haetty-classic.png) |
| `narrow`, `haetty-classic` | [right](../look/sb-real-right-narrow-haetty-classic.png) | [left](../look/sb-real-left-narrow-haetty-classic.png) |
| `cc-sidebar`, `ibm-5153-cga-black` | [right](../look/sb-real-right-cc-sidebar-ibm-5153-cga-black.png) | [left](../look/sb-real-left-cc-sidebar-ibm-5153-cga-black.png) |
| `narrow`, `ibm-5153-cga-black` | [right](../look/sb-real-right-narrow-ibm-5153-cga-black.png) | [left](../look/sb-real-left-narrow-ibm-5153-cga-black.png) |

![The default: a Claude Code tab at 160 × 40 with the docked sidebar; the bar is the block at the sidebar's bottom](../look/sb-real-right-cc-sidebar-ibm-5153-cga.png)

![The same window with the sidebar hidden: the bar on the window's last row](../look/sb-real-right-cc-hidden-ibm-5153-cga.png)

## 23.7 One line or two lines

| | One line (recommended) | Two lines |
|---|---|---|
| Rows | 1 | 2 (taskbar-usage's default, because a taskbar is two text lines high) |
| Width, the Windows PC | 52 columns | 29 columns |
| Width, one card | 29 | 17 |
| Cost in (가1) | every session one row shorter | two rows shorter |
| Where it fits | any row ≥ 79 columns at the first rung | (나)'s sidebar block (41 columns) |

Recommendation: one line in (가1) and (가2); the two-line form only where the room is narrow and tall, which is (나)'s
sidebar block. A two-line (가1) costs a second row in every tab for 23 columns that the row has anyway. Decided by the
person's choice of (나): two lines in the sidebar block (more when the cards need them), one line in the (가1)
fallback (a second row only when one row cannot hold every card at `Bare`).

## 23.8 Narrow windows: the ladder

The rung is chosen by the row's width and the number of frozen slots only, never by a value (`rung_for`). With the
Windows PC's five cells, in (가1) (the hint place keeps 24 columns, the ⚙ 2):

| Rung | What changes | Bar width | Window columns |
|---|---|---|---|
| `Wide` | as §23.3 | 52 | ≥ 79 |
| `Tight` | cells 1 apart | 48 | 75–78 |
| `Short` | labels `C`, `R`, card names cut to their digits (`780`, `580`, `7800`; `#2` marks kept) | 42 | 69–74 |
| `Bare` | values only, a dim `│` between them, in slot order | 25 | 52–68 |
| last step | the hint place yields: a hint is drawn over the row above while it shows, as today over the bottom row | 25 | 27–51 |
| wrap | below the bar's own width the cells take a second row (more if needed), never cut (the person 2026-12-27: no card dropped); the reserved rows follow the frozen slots and the width only | 20 per row | < 27 |

With one card (this machine): `Wide` from 56, `Tight` 54–55, `Short` 50–53, `Bare` 42–49, the last step below.
Every card keeps its cell on every rung; nothing is merged or dropped (`the_ladder_steps_down_by_window_width_only`,
`no_width_drops_a_card`). Only a row narrower than one cell (under 7 columns) still cuts with a dim `…`.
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
- The first freeze is part of the window's start, not an act and not an event. Chosen (2026-12-27, after the Windows
  measurement of §23.13: a first `Sampler::sample` takes 0.6–0.8 s there, so the window must not take one before its
  first frame): the window takes only the card list on the main thread, `Sampler::list()`, which reads no value and
  opens no PDH query (Linux: the DRM nodes and NVIDIA folders that `sample` probes, kept for the thread's first
  sample; Windows: `D3DKMTEnumAdapters2` and the adapter queries alone, `win::listed`), freezes the slots from it
  (`app_sysbar::from_list`) and hands the sampler to `Runner::start`. The first frame has every card's cell, every
  value `--`; the values come from the thread's first sample, and since the slots are settled they change no width,
  row or size. The cards decide the slots and so the bar's rows ((나)'s band count, a second (가1) row), so the list
  must be known before the first frame. Fallback, when the list fails (`None`: the adapter enumeration failed) or
  proves slow somewhere: the slots stay unsettled (`Slots::default()`, CPU and RAM only) until the first
  `UserEvent::Sysbar`, which settles them once (`settle` returns `true` and the window relays out that one time,
  counted as part of the window's start; an act before it freezes nothing); every later Sample only waits for an act.
  Its cost is one relayout shortly after the first frame, and a session one row shorter at that moment where the
  cards need a second row or a longer block. `the_first_sample_settles_the_slots_and_later_ones_wait_for_an_act`,
  `app_sysbar::tests` (the listed cards settle the slots before the first value; without a list the first sample
  settles them once) and `the_list_names_every_card_without_a_value` test both. The log line
  `sysbar: measuring every N ms, K cards listed in T ms` gives the list's time on each machine.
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
- `sysbar = off` stops the sampler thread and frees the row (one relayout, the person's act). Stopping never waits
  for a sample: the `Runner` joins its thread only when the thread is not inside a sample; otherwise the thread
  finishes that sample on its own, sends nothing (its state says stopped) and ends. It owns no window state, and a
  send to a closed event loop is ignored, so closing the window during Windows' slow first sample (§23.13) does not
  wait for it either (`stopping_never_waits_for_a_slow_sample`: an 800 ms fake sample, `sysbar = off` and a drop
  return within 100 ms). The window ignores a Sample that arrives while no `Runner` runs.
- Windows timings (measured on the Windows PC, Radeon 780M and RX 7800 XT, debug build, a busy PC,
  2026-12-27): the first `Sampler::sample` in a fresh process takes 0.61–0.81 s (8 processes); later samples
  2.3–12.7 ms, median 3.6 ms. Its values agree with `Get-Counter` within 1 point (low GPU load only). Hence the card
  list before the first frame and the values on the thread (§23.9), and the stop that does not wait.
- Windows cost (the Windows PC, release, `cost` alone, 2026-12-27): 1.3–1.6 ms of CPU per steady sample, about
  0.15 % of one core at 1000 ms (computed from 200 ms runs; `GetProcessTimes` counts in 15.625 ms steps); the first
  sample about 0.6–0.7 s once per process, on the thread (record `docs/history/2026-12-26-sysbar.md`, "Windows cost").
- Idle CPU (kramers, 2026-12-27, release build under Xvfb, 160 × 40, a shell tab, 120 s after a 10 s settle, load 8
  falling to 4, so upper bounds): the GUI 0.033 % of one core with `sysbar = off`, 0.233 % at 1000 ms, 1.208 % at
  200 ms; the daemon 0.04–0.06 % in all three (record `docs/history/2026-12-26-sysbar.md`, "Idle CPU").
- The card list before the first frame took 720 ms once on Linux too (a cold `/usr/share/misc/pci.ids`, 1.6 MB, read
  for the card's name right after a release build at a load of about 13; 2.8–4.6 ms warm). §23.9's fallback, or the
  name read on the thread, would take that wait off the first frame; not changed yet.

## 23.12 Settings

On the measurement helper's branch (group Window, applied while running, in the panel and the README table):
`sysbar = on | off` (default `on`), `sysbar-interval = 1000` (ms, 200–60000, taskbar-usage's range),
`sysbar-position = right | left` (default `right`). The layout function takes the side as its input (`Side`), and the
tests run every case for both sides. Turning the bar on or off, or moving it, is a person's act: one relayout through
`pending_relayout`, as a font change does.

## 23.13 Windows

Measured on the Windows PC (780M and 7800 XT, debug build, busy PC, 2026-12-27; branch
`windows/2026-12-27-sb`, cherry-picked onto `haetty/sysbar` on 2026-12-27): the first
`Sampler::sample` takes 0.61–0.81 s in 8 fresh processes, later ones 2.3–12.7 ms (median 3.6); the values agree
with `Get-Counter` within 1 point at low GPU load; the adapter flags are 0x231b (7800 XT), 0x2323 (780M) and 0x105
(Microsoft Basic Render Driver, left out by `eligible`). The design that follows: no full sample on the main
thread; the card list (`Sampler::list`, the D3DKMT enumeration alone, no PDH query) before the first frame, the
values from the `Runner` thread (§23.9); `Runner`'s drop never waits for a sample in progress (§23.11).

The split, measured there afterwards, confirms the choice: the D3DKMT adapter listing (`win::listed`, what the main
thread now does) takes 1.7–2.4 ms the first time and 0.6–0.7 ms after (the same calls from PowerShell, 7 fresh
processes, 3 adapters) and haetty's own `win::adapters` 0.55–0.71 ms (6 processes), while `PdhAddEnglishCounterW`
alone takes 0.70–1.02 s of the first full sample's 0.57–0.96 s (15 processes), inside `Query::open`, now on the
thread. So on Windows the fallback of §23.9 (no list on the main thread, the slots settled once at the first
`UserEvent::Sysbar`) is not needed; on Linux a cold `pci.ids` can be (§23.11). That record is
`docs/history/2026-12-27-windows-sb.md`; the log line `sysbar: … K cards listed in T ms` shows the listing
in a release build. Also unverified on Windows: the minimise gate
(0 × 0 resize), closing the window during the first sample, and every picture's look on Windows' font rasteriser.
The layout function and the pictures are platform-independent.

## 23.14 Proposed DESIGN §2 text (for the chosen (나))

To be added to §2.1 only in the person's own "DESIGN §2 change, approved" commit, with the frames of §23.15 (proposed
here only; `docs/design/01-principles-and-outer.md` is not edited on this branch):

- The system bar (stage SB1, design/23): with `sysbar = on` (default) the machine's CPU, RAM and every graphics card
  it has (virtual adapters excluded), each a short name and a value 4 columns wide, right-aligned (`100%`, `  3%`,
  `  --` when it cannot be read); labels dim, values in the normal grey, never an accent colour. With
  `sysbar-position = right` (default) and the sidebar docked and shown, it is a block at the sidebar's bottom, names
  over values, as many two-line bands as the cards need at the sidebar's width; the sidebar's footer and sections end
  above it and no session loses a row. Otherwise (the sidebar hidden, undocked or collapsed, or
  `sysbar-position = left`) it is the window's last row, reserved in every tab and layout: every session is one row
  shorter, a Claude Code tab's status row stays its own row above it, the rest of the row is where hints and link
  targets show, the docked sidebar, the diff dock and overlays end above it. The ⚙ stays the window's last cell. A
  narrower row steps the bar down by its width and its card count only (gap 1, then short names, then values only,
  then a second row); no card is ever dropped. A card plugged in or removed changes the bar only at the person's next
  act, a removed card showing `--` until then. A session's size changes only at the person's acts (the sidebar
  opened or closed, the window resized, a sysbar setting), never because a value changed or an event came. It shows
  the machine the window runs on, and measures only while the window is visible. Reference frames `sysbar-*`.
- §2.3: "With one tab: no element besides the terminal and the status line (or the sidebar)" gains "and the system
  bar (in the sidebar's block, or its own last row while the sidebar is not docked)". §2.1's "a shell tab has no status
  line and gets the whole height" gains "but the system bar's row while the sidebar is not docked"; the console-host
  bullet's "a shell tab has no status row and none may be reserved for it" stays true of the status row.

The (가1) text proposed before 2026-12-27 is replaced by this one; its substance is in the second sentence above.

## 23.15 Reference frames

Proposed for the approved commit, each in the three themes, composed from the real pictures' scenes (`sb-real-*`):
`sysbar-claude-sidebar` (160 × 40, the block), `sysbar-shell-sidebar` (160 × 40, a shell tab, the block),
`sysbar-panes` (250 × 50, the block under two panes' sidebar), `sysbar-six` (160 × 40, six cards: a four-row block),
`sysbar-121` (the narrowest docked window), `sysbar-claude-hidden` (160 × 40, Ctrl+Shift+S: the last row),
`sysbar-narrow` (120 × 36, the last row under the status row), `sysbar-left` (the narrow window with
`sysbar-position = left`), `sysbar-hint` (the hint place). The existing frames are composed from `Compose` by hand, not
by `recompose`, and the bar is painted by `Place::compose` after or around `build()`, so no existing frame changes
pixels (`reftest::reference_frames` passes unchanged on `haetty/sysbar-ui` and on the landed `haetty/sysbar`). The e2e checks whose window geometry follows
`--rows` count the (가1) row where the window starts without the docked sidebar (`SYSBAR_ROWS`, §23.16); where it starts
docked the window adds no row (`start_rows`) and the first session keeps `--rows` in both cases.

## 23.16 The implementation stage after approval (SB1)

1. `Frame.foot` from the settings only; `geo_with` subtracts it, `requested_grid` adds what the placement of the start's
   grid takes (0 beside the docked sidebar, so the first session keeps `--rows` either way), `status_rows()` counts it so every overlay stays off it.
2. The bar painted after `Compose::build()` in `recompose`; hints and link targets drawn into `Bar::place()` (a left or
   right bound in `ui::hint` and `ui::link_row`); `gear_place` unchanged.
3. The card list on the main thread before the first frame (`Sampler::list`; changed on 2026-12-27 from "the first
   sample", §23.13) and the slots frozen from it (§23.9), then the sampler thread with `UserEvent::Sysbar(Sample)` (a
   Sample that finds the slots unsettled settles them once), the visibility gate, `Slots::freeze` from the latest
   Sample at the acts of §23.9, `recompose` only when the text changed, a stop that never waits for a sample.
4. Mouse routing of the bar row like the status row.
5. Settings applied live; the README table regenerated; the reference frames of §23.15; the e2e size checks.
6. Merge order: after the measurement module and the new-window key (`haetty/sysbar`); MW1 (several windows, branch
   `haetty/mw1`) keeps one window per process, so each window samples on its own (N windows, N samplers); a shared
   sampler would need the daemon (a protocol change). design/21's strip (branch `haetty/layout`) is untouched by (가1).
   The three helper branches were cherry-picked onto `haetty/sysbar` in the order measurement, new window, look; the
   only conflicts were `main.rs`'s `#[cfg(test)] mod` lines and the `docs/code` sections, kept in name order.
7. With MW1 on `main` (merged into this branch on 2026-12-27, `b3e2ecbd`): the start's size comes from
   `app_windows::first_place` (the command line, then the saved size in cells or pixels, then the default), which
   takes the bar's rows as `foot(cols, rows)` (`Sysbar::reserved` for that size, so 0 beside the docked sidebar) and
   adds them only to a size in cells; a saved pixel size is kept, and the bar takes its row from that window's
   grid. A window saves its grid without the title row and without `Place::foot()` (`seen_now`), so a session
   started again gets the rows it had and the window does not grow by the bar's row at every start
   (`app_windows::tests::the_system_bar_row_is_added_to_a_size_in_cells_and_never_to_a_saved_pixel_size`; e2e
   `windows.sh` 43 passed). Each window is still its own process with its own `Sysbar` and sampler thread.
   Ctrl+Shift+Enter goes through `coord::open_window`, which under MW1 gives the new window the next free id in
   the set `last` while other windows run, so its tab is saved and comes back as Move tab to new window's does.

Done on `haetty/sysbar-ui` (landed on `haetty/sysbar` on 2026-12-27) ahead of the approval, at the person's requests of 2026-12-27 ("start putting the bar into
the real screen now, without waiting for the picture approval", then the layout decision (나)):

- Step 1: `Frame.foot` (0 beside the docked sidebar on the right, the bar's rows otherwise), `requested_grid`
  (`sysbar_place::reserved` of the start's `Ask`: the sidebar's docking from `--cols` and the saved UI state, the
  slots from the card list taken before the window), `status_rows()`, the sidebar's rows (`Place::panel_rows`), all through `sysbar_place.rs`.
- Step 2: the bar, hints and link targets painted by `Place::compose`: (나)'s block appended to the sidebar's rows, the
  hint and link target bounded to the columns left of the sidebar; (가1)'s rows after the body's `Compose::build()`,
  `ui::hint` and `ui::link_row` taking their columns from `Bar::place()` (`hint_in`, `link_in`); `gear_place`
  unchanged.
- Step 3: the card list on the main thread and the slots frozen from it (the fallback `Slots::settle` at the first
  sample when there is no list), the `Runner` thread with `UserEvent::Sysbar` and a stop that never waits for a
  sample, the visibility gate, `Slots::freeze` at a resize, Ctrl+Shift+S and a setting change, a recompose only when the text
  changed, a relayout only when the reserved rows changed at an act.
- Step 4: the bar row's mouse routing (the block is the sidebar's).
- Step 5, in part: the settings applied live and the README table regenerated; the real-window pictures
  (`sysbarshot.rs`, `sb-real-*`).

Still waiting for the person's approval of the real-window pictures: the DESIGN §2 text (§23.14), the reference
frames of §23.15 (none was added; the existing frames are composed by hand and do not change) and the merge into
`main`. The e2e scripts whose cell geometry, window grid or band count the (가1) row changes add `SYSBAR_ROWS`
(`scripts/e2e/lib.sh`) where their windows start without the docked sidebar, and take `start_rows` (no row from 121
columns on) where they start docked (`diff.sh`, `diff-dock.sh`, `inline-diff.sh`). After `haetty/layout`: the left side in the git
strip (§23.20).

## 23.17 Questions for the person

In `docs/waiting-for-person.md`, items 62 to 71: the candidate (answered 2026-12-27: (나)), one or two lines (decided
by (나): two lines in the block, more when the cards need them; one in the (가1) fallback), the default on (as asked),
the default side right (as asked), the hotplug rule (frozen until the next act), the remote source (this machine), the
ladder's last step (the hint yields; below it a second row, never a cut card), the Wayland gap (keep sampling),
display-only adapters (excluded), the card order (PCI address order). New with (나): a sidebar that another feature
collapses by itself (§23.20, `haetty/programs`) moves the bar to the window's last row and takes a row from the
terminal without the person's act; proposed: that feature decides the collapse only at the person's acts.

## 23.18 Recommendation (history) and the person's choice

**The person's choice, 2026-12-27: (나)** (§23.4). What follows is the recommendation made before that choice, kept as
the record.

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

## 23.19 Switching the candidate

The layout choice lives in one module, `crates/haetty-gui/src/sysbar_place.rs`, and its input is filled in one method,
`Win::sysbar_place()` (`app_sysbar.rs`). `place(Ask { cols, rows, on, side, sidebar }, &slots)` chooses: (나)'s block
(`At::Block`) when `side` is right, `sidebar` (the docked and shown sidebar's columns, `Win::panel_cols()`; 0 when it is
hidden, undocked or collapsed) is non-zero and the window has the block's rows and 2 more; otherwise (가1)'s row
(`At::Row`, as many rows as `sysbar::rows_for(Form::One, ..)` needs, normally 1); `At::Off` while off. The rows come
only from the frozen slots and the widths. Every consumer asks the `Place` it returns: `Frame.foot` (`geo_with`, so
every session size), `requested_grid` (`reserved`, the `Place` of the start's grid), `status_rows()` (every overlay), `recompose` (`body()` for the
overlays' rows, `panel_rows(area)` for the sidebar's rows, `above()` for the status rows' ⚙ columns, `compose()` for
the frame, `link_row()`), the mouse routing (`owns()`), `dock_hit`; `sysbarshot.rs` draws the pictures through the
same calls, and `sysbarlook.rs`'s `na-right` docked scenes use `sysbarshot::real`, so the candidate picture the person
chose and the window cannot drift. Nothing else knows where the bar is. What a switch touches:

- Back to (가1) everywhere: `place` stops choosing `At::Block` (one condition); `compose_block` and `panel_rows`'s
  block arm go; `Form::Two` returns to `#[cfg(test)]`. The consumers keep their calls.
- To (가2) (the chat column's last row, merged into a Claude Code status row): `Ask` gains the dock's columns and
  whether a window-wide status row is shown; a third `At` arm with the bar's columns and, for the merged case, the
  status row's item columns; `foot()` 0 for a Claude Code tab with a status row; its `compose` arm paints into the
  chat column (or the status row). `recompose` passes the status row's cells to `compose()` instead of the `Compose`.
- (나) on the left (after `haetty/layout`, §23.20): `Ask` gains the strip's columns; an `At::Strip` arm with
  `Form::Stack` (out of `#[cfg(test)]`); `foot()` 0 while the strip is shown.
- In every case: `sysbar_place.rs`'s tests and `sysbarshot.rs`'s checks change with the rule; `app_panes.rs`'s size
  test takes §23.4's column of the new candidate.

## 23.20 What the sidebar's other branches call when they merge, and the merge order

Two branches change the right sidebar while this one waits: `haetty/programs` (worktree PROGRAMS; it collapses the
sidebar when there is nothing to fill it) and `haetty/devices` (design/24 at `2eed4263`: a Devices section under Log
and above the footer, through `sidebar::draw_with(m, devices, w, h, g)`). Neither is on `main`; this branch touched
neither.

Design numbers (the person's table, 2026-12-27): when they merge, `haetty/devices`' design/24 becomes design/30 and
`haetty/layout`'s design/21 (the git strip) becomes design/25–26. This document keeps the branches' numbers until
then.

- `haetty/programs`: the collapse must reach the placement as the one fact `Ask.sidebar = 0`. If the collapse is a
  state of its own, `Win::panel_cols()` (which fills `Ask.sidebar` in `Win::sysbar_place()`, and `Frame`'s sidebar
  columns) must return 0 while collapsed; then the bar moves from the block to the window's last row and back with no
  other change. The sizes are exactly those of Ctrl+Shift+S (`app::app_panes::tests::a_sidebar_collapsed_by_another_feature_gives_the_sizes_of_ctrl_shift_s`,
  `sysbar_place::tests::a_sidebar_collapsed_by_another_feature_moves_the_bar_like_ctrl_shift_s`, the picture
  `sb-real-right-collapsed`). The collapse is a change of a session's size, so it must call `relayout()` and freeze the
  slots (`self.sysbar.freeze()`) like Ctrl+Shift+S, and only at the person's acts (the question in §23.17).
- `haetty/devices`: `sidebar_rows(w, h, g)` gets `h = place.panel_rows(area)` from `recompose` (the sidebar's height
  minus the block); `draw_with` must lay Devices inside that `h`, above the footer, as `sidebar::draw` lays Log. Then
  the list can never reach the block (`sysbarshot::a_filled_sidebar_ends_above_the_footer_and_the_footer_above_the_block`
  fills every row given with a stand-in list through the Log section, on every height from the smallest docked
  window, 4 rows, to 50, at 121 and 160 columns, three and six cards; `the_sidebar_rows_come_from_the_placement`; the
  picture `sb-real-right-devices`). design/24's Devices rows come out of Log's room, which is already the room the
  placement leaves.
- Merge order: `haetty/sysbar` (measurement, settings, and since 2026-12-27 this stage, landed from `haetty/sysbar-ui`;
  into `main` after the approval), then `haetty/devices` and `haetty/programs` in either order, each rebased onto it and running the two tests named above
  (`sysbarshot::` and `app::app_panes::`). If one of them merges first, this branch takes its call instead: `panel_rows`
  goes into the `h` it passes to `draw_with`, and its collapse into `panel_cols()`.
- After `haetty/layout` (design/21's git strip) is merged: with `sysbar-position = left` and the strip shown, the bar
  moves into the strip's bottom rows, one cell per row (`Form::Stack`, `CPU   12%`, 9 columns; a card's name cut to
  its digits below that), the strip's commit rows ending that many rows higher; the strip needs a width floor of 10
  (9 usable columns; design/21 allows a drag down to 8): proposed `strip_narrow_width` 10–19. Without the strip,
  (가1). That is an `At::Strip` arm in `sysbar_place.rs` (§23.19), with `Ask` gaining the strip's columns.
