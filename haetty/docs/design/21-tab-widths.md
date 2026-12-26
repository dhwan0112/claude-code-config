# 21. Tab widths: automatic, a maximum, the mouse

**Status: proposal, 2026-12-26, branch `haetty/tabwidth` (stage TABW) from `main` `dfe581e`. The automatic width and
its shared core are built on the branch; the look of the tab row is a DESIGN §2 change and waits for the person's
approval of the scenes (§21.9), so no reference frame is updated.** The person's request, 2026-12-26 14:13 KST:
"탭 사이즈 조절 기능 없냐" (is there no way to size tabs), and 14:24: "세 가지 다 만들어줘" (build all three:
automatic width, a maximum width setting, sizing by mouse). Record:
[history/2026-12-26-tabwidth.md](../history/2026-12-26-tabwidth.md).

## 21.1 Before

`ui::tab_share` gave every tab `cols / n` cells, clamped to 6..32 (`crates/haetty-gui/src/ui.rs` at `dfe581e`), and
the title bar's and the panes' hit tests divided the column by the same share. A name longer than about 32 cells was
cut even with the rest of the row empty, and a short name took as much room as a long one. Nothing could change it.

## 21.2 A tab's natural width

The cells the tab row draws for a tab, counted with real cell widths (`tabwidth::cells`: `unicode-width`, a wide
character such as Hangul counts 2, a zero-width character 1 because `ui::put` gives it a cell):

    1 pad + "N " + marks + name + " host" + " /clear" + 1 pad

- marks: 2 cells each for `◦` (observable), `✉` (messages waiting), `†` (Windows' own console host) and the `●`/`?`
  slot when the tab's attention is Wait or Ask at the moment it is measured (§21.5) and the tab is not its row's
  active tab: the row draws that mark on inactive tabs only (`tabwidth::attention_shown`, the one rule for both);
- ` host`: a remote or SSH tab's host as `ui::tab_bar` draws it (`pauli`, `pauli ts`);
- ` /clear`: 7 cells when the tab carries the clear mark.

`ui::tab_bar` draws in exactly that order, the hint before the trailing pad; a name that has its natural width is
never cut, and both pads stay blank.

## 21.3 The layout of a row (water-filling)

`tabwidth::layout(needs, cols, max, fixed)`:

1. Each automatic tab wants its natural width clamped to `MIN..=max` (MIN = 6); a tab with a manual width (§21.6)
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

## 21.4 The maximum

The cap of an automatic tab. Proposed setting (feature 2): `tab-max-width`, named like `sidebar-width` and
`sidebar-min-cols`; columns, **12–120, default 60**. Twelve is the narrowest that still shows "N " and a few letters
of a name with a mark; 120 is a wide monitor's whole row; 60 shows a long Claude Code conversation title or a Hangul
title ("Investigate why the e2e soak drops frames on Wayland", 56 cells as a tab) whole while four such tabs still
fit a 240-column window. The person's rule from the scene review: widen when there is room, shrink only when the row
is short; at 40 such titles were cut with 17 cells of the row free (scene e), at 60 they showed whole, and a short
row still shrinks them by water-filling (§21.3), so a larger cap costs nothing when the row is full. The default
was 40 in the first proposal; the person may still choose 40 (scene `e-long-names-max-40`). Config file, settings
panel and `--tab-max-width` on the command line, applied at once (`When::Live`): a new maximum is a structural change
(§21.5) and the next frame measures again. Built (feature 2, branch `haetty/tabwidth-cfg`): `Config::tab_max_width`
in the settings panel's Window group (4 columns a step), the file and `--tab-max-width N` / `--tab-max-width=N` (the
generic `--KEY` of every `cli` setting); `Win::tab_max` reads it through `tabwidth::clamp_max`, and the setting's
default text is `tabwidth::DEFAULT_MAX` itself, so changing that constant changes the default everywhere.

## 21.5 Stability: names that change often do not move tabs

DESIGN §2: events never change the layout. A tab's measured need is remembered per row (`tabwidth::Memo`, one for
the window's row and one per pane, in `Win::tab_widths`, `crates/haetty-gui/src/app_tabs.rs`) and the widths come from
the remembered needs:

- **Measured again** (every tab of that row) when the row's shape changes: a tab opened, closed or moved, a split or a
  closed pane, the window or pane resized, the maximum changed, the person's rename (`custom_name`), the person's
  observe toggle, a manual width set or cleared. These are the person's acts (or a tab ending), and each already
  moves or resizes something.
- **Widened only** when the active tab changes (the person selects a tab or a pane): a tab whose name grew since gets
  room, no tab shrinks, so going back and forth between tabs does not make the row breathe.
- **Never** on a program's title, an attention mark, the message mark or the clear mark: the text is drawn again inside
  the tab's current width and the name gives way (cut with `…`) until the next act above.

Why this rule: shells set the title at every prompt and command (`zsh`, `cargo build`, `zsh`) and Claude Code names
the conversation after the first prompt and again later, so a width that followed the title would move every tab to
its right at each command. Tying re-measuring to the person's acts keeps §2's rule literally (no event moves the row)
and still shows a long name at the next tab switch. Quantizing widths (steps of 4 or 8 cells) was not taken: with no
re-measure on events it would only add empty cells. A grow-only width that follows titles at once is the alternative
for the person to choose instead (§21.9 item 4): it shows a new title at once but moves the tabs to its right on an
event.

## 21.6 Manual widths (feature 3)

Each tab can carry a manual width (`Tab::width: Option<u16>`, `None` = automatic, nothing sets it yet). A manual width
holds when the row has room, may exceed the maximum (the person chose it), never exceeds the row and never goes below
6. When the row is short, automatic tabs give way first (§21.3, step 4).

Mouse: a press on a tab's right boundary and a drag sets that tab's manual width to the drag's column; a double press
on the boundary clears it back to automatic. `tabwidth::boundary_at(widths, col)` returns the tab whose right edge is
at `col`: the zone is the edge's two pad cells, the tab's last (trailing pad) and the next tab's first (leading pad;
after the last tab, the first free cell). Both are blank cells, so no text is hidden under the zone. Proposed
interplay, to be built with feature 3:

- a press in the zone that is released without moving selects the tab as before; only a drag past one cell resizes;
- the title bar's edge zones (`titlebar::edge_at`) come first, as now; the window drag and the double press to
  maximize stay on the free part of the row after the zone of the last tab (one cell less of it);
- while hovering the zone the cursor is the column-resize (`EwResize`) cursor, back to the default when it leaves;
- in two panes each pane's row has its own zones; a press there does not move the focus to the other pane first.

Keyboard: the palette gets `Tab wider`, `Tab narrower` and `Tab automatic`, acting on the active tab, as `Sidebar
wider` / `Sidebar narrower` act on the sidebar (2 columns a step there; 4 cells a step here, since a tab is shorter
than the sidebar and one step should show about one more word). No default chord, like the sidebar's entries:
Ctrl+Shift chords are scarce (§3.11) and the mouse is the main way.

## 21.7 Two panes, remote tabs, tab sets, narrow windows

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

## 21.8 Code

`crates/haetty-gui/src/tabwidth.rs` (pure, unit-tested): `cells`, `attention_shown`, `marks`, `natural`, `needs`
(each told which tab is active), `host_cells`, `layout`, `tab_at`, `boundary_at` (built under `cfg(test)` until
feature 3 calls it), `clamp_max`, `Shape`, `Memo`. `ui::Bar { tabs, widths, active }` is what `ui::tab_bar`,
`ui::tab_bar_dim` and `titlebar::row` draw; `titlebar::hit` and `app_panes::pane_press` take the same widths.
`ui::tab_share` is gone. Usage: `docs/code/haetty-gui.md`, sections `tabwidth.rs`, `app_tabs.rs`, `ui.rs`,
`titlebar.rs`, `app_panes.rs`.

## 21.9 What the person decides

1. The scenes (one tab with the title bar, 2 tabs, 6 tabs, overflow, a long Hangul name, two panes) beside today's
   rows: the look of the tab row is DESIGN §2. Reference frames are recorded only after that approval. The
   candidates come from `update_tab_width_dumps` (`reftabs.rs`): one tab with the title bar, 2 tabs (plain and
   integrated, and with the waiting tab active), 6 tabs with every mark, a host and `/clear` (plain and integrated),
   8 and 14 tabs in 100 columns, long Hangul and Latin names (the default 60 and max 40), two panes, 50 and 48 columns
   (plain) and a folded pane in 50, manual widths.
2. `tab-max-width`: 12–120, default 60 (§21.4; 40 was the first proposal).
3. Saving manual widths in tab sets as a column (the 14th since MW1; §21.7; built on `haetty/tabwidth-algo`, so declining it means
   dropping that commit).
4. The stability rule of §21.5 (recommended) or a grow-only width that follows titles at once.
