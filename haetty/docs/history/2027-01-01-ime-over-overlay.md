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

## The paste key

`Action::Paste` asked only the transfer form and the sidebar. With another screen or the diff open the clipboard, which
may hold many lines, went into the tab behind. It is a commit of its own on this branch; `text_route::pasted` decides.

| Open | Paste went | Goes now |
|---|---|---|
| Palette, settings | nowhere (they take the key) | the same |
| Transfer form | its field | the same |
| Git, a field open | the tab behind | that field, in one line |
| Git, no field open | the tab behind | nowhere |
| Sessions, Hosts, Connections, filter or forward field open | the tab behind | that field, in one line |
| The same with no field open | the tab behind | nowhere |
| Fleet, Processes, Lessons, Agents, graph | the tab behind | nowhere |
| Diff over the window, or docked with the keys | the tab behind | nowhere |
| Diff docked without the keys | the tab | the same |
| Sidebar with the keys | nowhere | the same |

"Paste" chosen in the palette goes into no field, as before with the transfer form; with a screen open, or
a diff that covers the tab or has the keys, it now goes nowhere instead of into the tab. What the tab gets with nothing over it, the refusal at a question for the
palette's entry included, is unchanged.

Other ways in:

| Way | Through the same function |
|---|---|
| Ctrl+Shift+V, Shift+Insert, the Paste key, Ctrl+V on Windows | yes, all are `Action::Paste` |
| Middle button (primary selection) | no, `paste_primary`; it asks `overlay_open`, the palette and the settings itself |
| Files dropped on the window | no; they go to the transfer form and never to a tab |
| A command that Connections runs in a new tab | no; it is haetty's own text for the tab it has just opened |
| Bracketed paste | not a way in: the daemon wraps what it is given when the program asked for it |

Left as it is: with the keyboard in an empty pane the paste key does nothing, so it also fills no field there.

## Checks (Windows PC, 2027-01-01, debug builds, hidden desktop)

- With today's order in the function (no line for the screens) the first test fails: the text goes to the tab.
- `cargo test -p haetty-gui --bin haetty`: 1494 passed, 0 failed, 21 ignored.
- The paste key: with today's order the new test fails, the paste goes to the tab. With the repair `haetty-gui` units: 1497 passed, 0 failed, 21 ignored.
- Not tried: a real input method in a real window. It is number 52 of `docs/person-checks.md`. That the window hands every screen's state to the function is
  checked by a test that reads the source.
- Nothing was run on Linux or macOS.
