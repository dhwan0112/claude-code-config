# Text of an input method typed over a screen (2027-01-01)

Branch `windows/2027-01-01-ime-over-overlay`, on `main` `0af678ca`. Found by reading in the independent read of the Fleet key,
assigned by the coordinating session. No protected file.

## What was wrong

A key press asks the screen over the terminal first, and with such a screen open never reaches the tab. Text that an
input method commits comes as another event (`Ime::Commit`), and that one asked the settings, the palette, the transfer
form, the Git screen's field, the diff and the sidebar, but none of the other screens. It was then written to the
program of the tab behind.

| Open over the terminal | Before | Now |
|---|---|---|
| Settings, palette, transfer form, Git's field | its field | the same |
| Filter of Sessions, Hosts, Connections; forward field of Hosts | the tab behind | that field |
| The same screens with no field open; Fleet, Processes, Lessons, Agents, Git, graph | the tab behind | nobody |
| Diff over the window or with the keys, sidebar with the keys | nobody | the same |
| Nothing | the tab, or the desktop tab | the same |

The order is now one function without a window, `text_route::committed`, so that it can be tested.

## Permission questions

Text goes to the tab in one arm, as before, and there unchanged. What changes is that less gets there: with a screen
open, committed text no longer reaches a question in the tab behind, as a key press does not either.

## Choices made

- A Hangul letter typed in Fleet does not act as the key it stands on (`ㅜ` is not `n`). That would be a new behaviour.
- Text being composed needs no change: it is drawn at the cursor, and a screen over the terminal has none there. The
  filters therefore show a syllable only once it is committed.

## Seen, not changed

- The paste key with one of these screens, or the diff, open still pastes into the tab behind (`Action::Paste`). Only
  the transfer form and the sidebar are asked there.

## Checks (Windows PC, 2027-01-01, debug builds, hidden desktop)

- With today's order in the function (no line for the screens) the first test fails: the text goes to the tab.
- `cargo test -p haetty-gui --bin haetty`: 1494 passed, 0 failed, 21 ignored.
- Not tried: a real input method in a real window. That the window hands every screen's state to the function is
  checked by a test that reads the source.
- Nothing was run on Linux or macOS.
