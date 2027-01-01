# 24. Tab widths: automatic, a maximum, the mouse

**Status: approved, 2026-12-26, branch `haetty/tabwidth` (stage TABW), rebased onto `main` `bec3449`, not on `main`.
All three features are built on the branch. The person approved the scenes and answered §24.9 as built (waiting items
56–60, record "The person's answers"); the look of the tab row is DESIGN §2.1's "Tab widths" paragraph and its 20
reference frames are recorded.** The person's request, 2026-12-26 14:13 KST:
"탭 사이즈 조절 기능 없냐" (is there no way to size tabs), and 14:24: "세 가지 다 만들어줘" (build all three:
automatic width, a maximum width setting, sizing by mouse). Record:
[history/2026-12-26-tabwidth.md](../history/2026-12-26-tabwidth.md).

## 24.1 Before

`ui::tab_share` gave every tab `cols / n` cells, clamped to 6..32 (`crates/haetty-gui/src/ui.rs` at `dfe581e`), and
the title bar's and the panes' hit tests divided the column by the same share. A name longer than about 32 cells was
cut even with the rest of the row empty, and a short name took as much room as a long one. Nothing could change it.

## 24.2 A tab's natural width

The cells the tab row draws for a tab, counted with real cell widths (`tabwidth::cells`: `unicode-width`, a wide
character such as Hangul counts 2, a zero-width character 1 because `ui::put` gives it a cell):

    1 pad + "N " + marks + program + name + " host" + " /clear" + 1 pad

- marks: 2 cells each for `◦` (observable), `✉` (messages waiting), `†` (Windows' own console host) and the `●`/`?`
  slot when the tab's attention is Wait or Ask at the moment it is measured (§24.5) and the tab is not its row's
  active tab: the row draws that mark on inactive tabs only (`tabwidth::attention_shown`, the one rule for both);
- program: with `programs = on`, the program's short name and a space (`agy `, `oc `, `cx `; `tabwidth::lead`), left
  out when the tab's name is the same word; such a tab always counts the 2 cells of the `●`/`?` slot, so it does not
  move when the mark comes or goes;
- ` host`: a remote or SSH tab's host as `ui::tab_bar` draws it (`pauli`, `pauli ts`);
- ` /clear`: 7 cells when the tab carries the clear mark.

`ui::tab_bar` draws in exactly that order, the hint before the trailing pad; a name that has its natural width is
never cut, and both pads stay blank.

## 24.3 The layout of a row (water-filling)

`tabwidth::layout(needs, cols, max, fixed)`:

1. Each automatic tab wants its natural width clamped to `MIN..=max` (MIN = 6); a tab with a manual width (§24.6)
   wants that, clamped to `MIN..=cols`.
2. If the wanted widths fit the row, every tab gets its own and the rest of the row stays empty: tabs are not
   stretched to fill it, so the free part of an integrated title bar stays a place to drag the window.
3. Otherwise the widest tabs shrink first: a common ceiling is lowered until the sum fits (water-filling over the
   automatic tabs). Integer rounding is deterministic: the ceiling is the largest that fits, and the cells left over
   go one each to the capped tabs that miss the fewest cells first (ties from the left), so a tab one cell short of
   its need is whole before a tab short by more gets a cell it cannot use whole. The row is then filled exactly.
4. When the automatic tabs at 6 each still do not fit beside the manual ones, they stay at 6 and the manual ones are
   water-filled down (never below 6). When every tab at 6 does not fit, every tab is 6 and the tabs past the row's
   end are cut off, as before (no scrolling; the active tab can be past the end, as before).

Why water-filling: a short tab ("zsh", "vim") keeps its whole name while a long one gives way, which is what a fair
share of the room means when the needs differ; an equal share (the old rule) cut the long name and padded the short
one. It is also the rule that moves the fewest tabs when one name changes.

## 24.4 The maximum

The cap of an automatic tab. Proposed setting (feature 2): `tab-max-width`, named like `sidebar-width` and
`sidebar-min-cols`; columns, **12–120, default 60**. Twelve is the narrowest that still shows "N " and a few letters
of a name with a mark; 120 is a wide monitor's whole row; 60 shows a long Claude Code conversation title or a Hangul
title ("Investigate why the e2e soak drops frames on Wayland", 56 cells as a tab) whole while four such tabs still
fit a 240-column window. The person's rule from the scene review: widen when there is room, shrink only when the row
is short; at 40 such titles were cut with 17 cells of the row free (scene e), at 60 they showed whole, and a short
row still shrinks them by water-filling (§24.3), so a larger cap costs nothing when the row is full. The default
was 40 in the first proposal; the person may still choose 40 (scene `e-long-names-max-40`). Config file, settings
panel and `--tab-max-width` on the command line, applied at once (`When::Live`): a new maximum is a structural change
(§24.5) and the next frame measures again. Built (feature 2, branch `haetty/tabwidth-cfg`): `Config::tab_max_width`
in the settings panel's Window group (4 columns a step), the file and `--tab-max-width N` / `--tab-max-width=N` (the
generic `--KEY` of every `cli` setting); `Win::tab_max` reads it through `tabwidth::clamp_max`, and the setting's
default text is `tabwidth::DEFAULT_MAX` itself, so changing that constant changes the default everywhere.

## 24.5 Stability: names that change often do not move tabs

DESIGN §2: events never change the layout. A tab's measured need is remembered per row (`tabwidth::Memo`, one for
the window's row and one per pane, in `Win::tab_widths`, `crates/haetty-gui/src/app_tabs.rs`) and the widths come from
the remembered needs:

- **Measured again** (every tab of that row) when the row's shape changes: a tab opened, closed or moved, a split or a
  closed pane, the window or pane resized, the maximum changed, the person's rename (`custom_name`), the person's
  observe toggle, a manual width set or cleared. These are the person's acts (or a tab ending), and each already
  moves or resizes something.
- **Widened only** when the active tab changes (the person selects a tab or a pane): a tab whose name grew since gets
  room, no tab shrinks, so going back and forth between tabs does not make the row breathe.
- **Measured again, the one exception that is not the person's act** (approved 2027-01-01): with `programs = on`, when
  the program of a tab starts or ends (its short name appears, changes or goes), also in a background tab. The tabs to
  its right can move then. Without it, a program started in an open tab had no room for its name until the next act.
- **Never** on a program's title, an attention mark, the message mark or the clear mark: the text is drawn again inside
  the tab's current width and the name gives way (cut with `…`) until the next act above.

Why this rule: shells set the title at every prompt and command (`zsh`, `cargo build`, `zsh`) and Claude Code names
the conversation after the first prompt and again later, so a width that followed the title would move every tab to
its right at each command. Tying re-measuring to the person's acts keeps §2's rule (no event moves the row but the one above)
and still shows a long name at the next tab switch. Quantizing widths (steps of 4 or 8 cells) was not taken: with no
re-measure on events it would only add empty cells. A grow-only width that follows titles at once is the alternative
for the person to choose instead (§24.9 item 4): it shows a new title at once but moves the tabs to its right on an
event.

## 24.6 Manual widths (feature 3)

Each tab can carry a manual width (`Tab::width: Option<u16>`, `None` = automatic). A manual width holds when the row
has room, may exceed the maximum (the person chose it), never exceeds the row and never goes below 6. When the row is
short, automatic tabs give way first (§24.3, step 4). It is a property of the window's tab, so a remote or SSH tab
behaves the same; tab sets save it (§24.7).

**The mouse** (built on `haetty/tabwidth-mouse`). The grip of tab *i* is its right edge's two pad cells:
`tabwidth::boundary_at(widths, col)` (the tab's last cell, its trailing pad, and the next tab's first, its leading
pad; after the last tab the first free cell), limited to the row's span by `tabwidth::grip` (a cell past the span, such
as the gap before the window buttons, is never a grip). Both cells are blank, so no text is hidden under the zone.

- **Press on a grip**: starts a resize of tab *i*. It does not select the tab, does not start the window drag and does
  not move the focus to the other pane. Moving the pointer sets `Tab::width` to the width at the press plus the
  pointer's way in whole cells (pixels over the layout's cell width, rounded: `tabwidth::dragged`), within 6 and the
  row's span; each change is a new `Shape` (§24.5), so the row is laid out again while the button is held. The resize
  follows the pointer outside the row and outside the window (the press's pointer grab) and ends on the release (or
  when the window loses the focus). A press and release without moving changes nothing; once moved, the width stays
  manual even when the pointer comes back to where it started.
- **Double press on a grip** (the same tab's grip twice within 400 ms and 4 px, the title bar's double-press rule):
  `Tab::width = None`, automatic again. The press and the release reach nothing else.
- **Order of a left press**: the window-edge zones of the integrated title bar (`titlebar::edge_at`) first, then a grip,
  then the title bar (a tab's body selects it, a button arms it, free space drags the window or, pressed twice,
  maximizes), then the rest as before. A double press counts only on the same spot (`mouse_route::Clicks` with
  `Spot::Empty` or `Spot::Boundary(tab)`): a grip and then free space within 400 ms is not a maximize, and free space
  then a grip does not clear a width.
- **Not while an overlay is open** (the palette, the settings panel, the session browser and the other screens over the
  terminal: `Win::overlay` other than `None`): there the row selects as before and has no grip. Nor under the sidebar:
  a pane's row reaches under the overlaid sidebar in a split, and the sidebar takes the press there.
- **Cursor**: the column-resize cursor (`CursorIcon::ColResize`) over a grip and for the whole resize; over the
  integrated title bar's window edges their resize cursors, else the default (`Win::update_cursor`, one
  `set_cursor` per change).
- **Rows**: the window's row (the plain tab bar from two tabs, or the integrated title bar from two tabs, starting at
  its tab range) and each pane's row (`Win::pane_widths`, over that pane's columns minus the folded `N/2` mark). Two
  side-by-side panes' rows share a line; the pointer's column says which row it is on.
- **Other buttons** pressed during a resize are ignored, their releases too (`mouse_route::Release::DuringResize`). A
  button the program already holds from before the resize (a right drag in vim) is released to the program as usual.
- **Mouse tab reordering** does not exist (tabs move by the keyboard and palette actions only), so nothing else uses a
  drag on the row.
- **Overflow**: when the integrated title bar is full of tabs (the widths fill its tab range exactly, or tabs are cut
  off past its end), the free space to drag the window is the one-cell gap between the tab range and the window
  buttons (`titlebar::layout`), which is never a grip, plus the window edges; the last tab's grip is then only its last
  pad. This is the limitation the row had before this stage (the old equal share also filled the row). Reserving a few
  free cells for the drag would change the row's look and is offered to the person instead (§24.9 item 5).

**The keyboard**: the palette has `Tab wider`, `Tab narrower` and `Tab width: automatic` (`tab_wider`,
`tab_narrower`, `tab_width_auto` for a `keybind` line), acting on the active tab (the focused pane's), as
`Sidebar wider` / `Sidebar narrower` act on the sidebar: 4 cells a step from the width the tab shows
(`tabwidth::stepped`; the sidebar's step is 2 columns, but a tab is shorter than the sidebar and one step should show
about one more word), within 6 and the row. No default chord, like the sidebar's entries: Ctrl+Shift chords are
scarce (§3.11) and the mouse is the main way.

## 24.7 Two panes, remote tabs, tab sets, narrow windows

- **Two panes (MV1)**: each pane's row is laid out over that pane's width with its own memo; with the window folded to
  one pane the `N/2` mark at the row's right end gets its width and a gap reserved, so no tab is drawn under it.
  `app_panes::pane_press` selects by `tabwidth::tab_at` over the same widths the row was drawn with.
- **Remote and SSH tabs**: the host is part of the natural width; when the row is short the name gives way before the
  host (the name keeps up to 4 cells, as before). The host is shown whole, or cut to at least three cells and `…`
  (`tabwidth::host_cells`, `HOST_CUT` = 5 with its space); with less room it is left out and its room goes to the name,
  never a bare `…` (scene h showed "5 kim… …").
- **Tab sets** (built on `haetty/tabwidth-algo`): a column `width` in the tab set TSV (`tabsets::format_with` /
  `parse`), the 14th since MW1 gave window files a 13th (`session`, empty in the other files), empty for automatic,
  else the manual width (`Tab::width` ↔ `SavedTab::width`). Every set carries it:
  `last` (the autosave), `previous`, `saved` and `closed`. Restoring sets `Tab::width` on the tab a row opens (a local
  tab, a remote tab's placeholder, which keeps it when its session is attached) and on a running session that a
  `last` row matched at start; a value that is not a number, or is below 6 or above 65535, reads as automatic.
  Compatible both ways: `parse` reads columns by position with `f.get(n)` and defaults, so 0.12.3 reads a 14-column
  file and ignores the last two, and the new parser reads a 12-column (or shorter) file and MW1's 13-column window
  file as automatic; a tab without a manual width writes the columns it wrote before; only an older
  haetty that saves the set again drops the widths (its `last` autosave rewrites the file at the next change).
  Recommended, because a set restores the person's layout (panes are saved there too).
- **Narrow windows**: the same rule; below `6 × n` cells the tabs overflow as before.

## 24.8 Code

`crates/haetty-gui/src/tabwidth.rs` (pure, unit-tested): `cells`, `attention_shown`, `marks`, `natural`, `needs`
(each told which tab is active), `host_cells`, `layout`, `tab_at`, `boundary_at`, `grip`, `dragged`, `stepped`,
`clamp_max`, `Shape`, `Memo`; the window side is `app_tabs.rs` (the rows, the resize state, the cursor) and
`mouse_route.rs` (`Clicks`, the release of a resize). `ui::Bar { tabs, widths, active }` is what `ui::tab_bar`,
`ui::tab_bar_dim` and `titlebar::row` draw; `titlebar::hit` and `app_panes::pane_press` take the same widths.
`ui::tab_share` is gone. Usage: `docs/code/haetty-gui.md`, sections `tabwidth.rs`, `app_tabs.rs`, `ui.rs`,
`titlebar.rs`, `app_panes.rs`.

## 24.9 What the person decides

1. The scenes (one tab with the title bar, 2 tabs, 6 tabs, overflow, a long Hangul name, two panes) beside today's
   rows: the look of the tab row is DESIGN §2. Reference frames are recorded only after that approval. The
   candidates come from `update_tab_width_dumps` (`reftabs.rs`): one tab with the title bar, 2 tabs (plain and
   integrated, and with the waiting tab active), 6 tabs with every mark, a host and `/clear` (plain and integrated),
   8 and 14 tabs in 100 columns, long Hangul and Latin names (the default 60 and max 40), two panes, 50 and 48 columns
   (plain) and a folded pane in 50, manual widths.
2. `tab-max-width`: 12–120, default 60 (§24.4; 40 was the first proposal).
3. Saving manual widths in tab sets as a column (the 14th since MW1; §24.7; built on `haetty/tabwidth-algo`, so declining it means
   dropping that commit).
4. The stability rule of §24.5 (recommended) or a grow-only width that follows titles at once.
5. A few free cells kept for the window drag when the integrated title bar is full of tabs (§24.6, overflow): today
   only the one-cell gap before the window buttons stays free, as before this stage.
6. The palette's `Tab wider`, `Tab narrower` and `Tab width: automatic` (§24.6, "The keyboard"): palette-only,
   4 cells a step, no default chord.

The questions were items 56 to 60 of [waiting-for-person.md](../waiting-for-person.md). Answered 2026-12-26, all as
built: the scenes approved (maximum 60), 60 kept, the rule of §24.5 kept, the 13th column kept (whichever of this
branch and `haetty/mw1` merges second moves its column to the 14th), no free cells kept for the drag, the three
palette actions kept.
