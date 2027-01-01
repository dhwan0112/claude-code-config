# Stage LY10: the `usage` view of the panel (2027-01-02)

Branch `windows/2027-01-02-usage-view`, on `windows/2027-01-01-panel-keys` `14498313` (stage LY8, not on `main` yet).
design/26 §26.1.2; started under the person's item 206. No protocol change, no new dependency.

## What changed

- `panelusage.rs` (new): the samples and the curve. `panelview.rs`: the kind and its two settings, as rows of the table.
  `paneldraw.rs`: the lines. `app_panel.rs`, `app.rs`: one call when a tab's Claude information changed.

## Choices made

design/26 is silent on these or cannot be built as written. They are provisional until the person has seen the pictures.

- The curve has 12 cells in a sidebar of 42 and `samples` is 120 by default: each cell shows the highest of its share.
- The samples belong to a tab and its conversation, not to the window: the view shows the active tab's values.
- The reset is `14:30 UTC` for the five-hour limit and `01-07 UTC` for the seven-day limit, without the word `resets`:
  the window has no local time, and the word would take the curve's place. Under 31 free cells the reset is left out.
- Cost: a sample for each dollar or at a turn end; the curve's top is the highest value shown; never the accent.
- Only the value takes the accent, as in the status row; the curve stays grey. Percentages read `72%`, as there.
- The view never counts as empty: the values come after a tab's first frame, which decides the fold.
- A wrong `series` or `samples` leaves that setting at its default, with a line in the view.
- `BUILT_IN_FPS` of the design does not exist in the code; the view is drawn when the window is, and adds no redraw.

## Not done

The reference frames (`panel-usage`, `panel-usage-80`, `panel-usage-none`) and the DESIGN §2 text, which the person sees
first. Linux, macOS and a real window were not run.
