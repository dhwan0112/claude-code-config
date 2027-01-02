# 2027-01-02: a frame is built in the memory of an older one (stage LY11, C1)

Stage LY11 of design/26, on `windows/2027-01-02-keysplit` `ec54aee0` (stage LY7, not on `main` yet). No behaviour, screen,
setting or protocol changes.

## Done

- `ui.rs`: `Compose::build_in` fills the cells of an older frame. Before, each frame allocated a vector for each row and a
  text for each cell, and then moved the rows into one vector.
- `app.rs`: the window keeps the frame it replaces and gives it to the next one.

## Numbers

Windows, `measure-panel.ps1`, three rounds of each build in turn on a desktop of its own, 300 keys at 60 ms, trace on, as in
stage LY7. Medians of the rounds, ms, `ec54aee0` against this change:

| window | key to present, median | p95 | recompose, median | refresh, median |
|---|---|---|---|---|
| no panel | 1.39, 1.02 | 1.75, 1.46 | 0.49, 0.20 | 0.12, 0.08 |
| panel, 30 frames a second | 1.91, 1.56 | 2.39, 2.00 | 0.63, 0.29 | 0.13, 0.08 |
| panel folded | 1.38, 1.04 | 1.84, 1.47 | 0.52, 0.23 | 0.13, 0.08 |

The medians of one build differ by up to 0.15 ms between rounds; in each window every round of this change is faster than every
round before it. `wake`, `draw` and `rest` are the same. One key of the last round with the panel took 38 ms (27.8 ms of it `wake`);
the longest of the other rounds is 3.5 ms. The working set is the same within the rounds. `refresh` was not changed; why it is
shorter was not looked into.

A separate round with timers inside `recompose`, before the change and without a panel: 540 us, of which building the frame 316,
dropping the old one 62, the sidebar's rows 46 (118 with the panel program running), the changed rows 25.

Linux, a quiet machine (Ryzen 5 7530U, Xvfb), release builds of the same two states in turn, three rounds, 300 keys. Medians, ms:

| window | key to present | recompose |
|---|---|---|
| no panel | 3.35, 3.03 | 0.48, 0.23 |
| panel, 30 frames a second | 3.59, 3.31 | 0.62, 0.34 |
| panel folded | 3.39, 3.08 | 0.53, 0.26 |

Every round of this change is faster than every round before it. `wake` (1.5) and `draw` (1.2 to 1.3) are the same, and so is
`refresh` (0.14): its decrease on Windows is not seen here. The slowest keys (7 to 8 ms) are not shown to be better.

All reference frames of the Windows build are identical. Not run: macOS, a real window.

## Choices made

- The window holds one more frame of cells: about 360 KB for 160 by 40, and its texts.
- C3, the sidebar's rows built again for each frame, stays. `recompose` is now under the 0.3 ms below which design/26
  leaves it alone, except with the panel at 30 frames a second on Linux (0.34). A kept sidebar could show old content, and on
  Linux `wake` and `draw` are the larger parts of the time.
- The command palette and the hint still draw on a copy of the frame; they are open only for moments.
- In tests every scene is built fresh and in two used buffers, so a cell left over from an older frame fails the reference
  frames too.
