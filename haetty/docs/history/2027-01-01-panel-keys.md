# Stage LY8: one table for the settings of the panel's views (2027-01-01)

Branch `windows/2027-01-01-panel-keys`, on `main` `0af678ca`. Waiting item 54, started under the person's item 206 ("all
as recommended"); design/26 §26.2.2 and Q8 name LY8 as one of the first two stages. No protocol change, no new setting.

## What changed

- `panelview.rs`: `KEYS` says for each kind of view which keys it takes and which it needs. The checks and their errors
  come from it; before, they were conditions in the code.
- A view with a mistake stays in the list and shows one dim line. A mistake in what it shows (`kind`, `command`, `file`)
  puts the line in place of the content, and the view starts no program and reads no file. A mistake in how it shows
  (`fps`, `hidden`, `title`, an unknown key, a key of another kind) leaves that key at its default and the view at work,
  with the line above its content. The panel's height stays: the content has one row less.
  Before, a view of the person's own was dropped, and a built-in one ignored the line; only the log said so.
- The palette's "Panel: choose a view" lists every mistake in full under the views; those rows cannot be chosen.
- The log has the view, the key and the kind of mistake. On `main` it also has the value as written in the file.

## Choices made

The coordinator's provisional choices, to be shown to the person with the pictures:

- The line in the panel is shorter than design/26 had it: 39 cells fit in a sidebar of 42, 36 beside `+2`. The view's
  name is left out, since the title row has it; the value is there only when it fits whole.
- No new palette entry "Panel views": "Panel: choose a view" is the same list.
- The first build (`4a57d425`) hid the content for every mistake. The person was shown both forms and chose the two steps
  (item 224, 2027-01-01, "권고대로").
- The title row says `error` where the count stands, when the content is hidden.
- A view with a mistake does not count as empty, or it would fold by itself and hide the line.

Mine:

- When a view has mistakes of both steps, the line names the first one that hides the view.
- A key written twice, once wrong, is at its default, also when the other line is good.
- A key that was written but refused is not also called missing: an empty `command` in a program view is one mistake,
  not two.
- All keys that do not fit a view's kind are named, not only the first. A wrong value for such a key is named as not for
  that kind, not as a wrong value: `fps = x` in the workflow view does not ask for a number from 1 to 30.

## For the person

- DESIGN §2.1 needs a paragraph for the line; the file is protected and was not touched.
- The scene `panel-view-error`, in three themes, has no stored picture, so two tests fail on Linux by its names:
  `reference_frames`, until the person approves the pictures, and `every_scene_has_a_windows_frame_or_a_line_in_pw`,
  which passes once the three names are in HANDOFF's PW list (they are, since the commit after `4a57d425`). The second
  test is for Unix only, so the run on Windows below could not show it.
- Lines that `main` only logged now show, and a few of them hide the view and end a program that runs in it: a wrong
  `command` or `kind` beside a good one, a relative `file`, a changed `kind` of a built-in view.

## Known

- In a low window the palette's list of mistakes is cut without a mark such as `+N`. Found by reading.

## Checks

Windows, `haetty-gui` only: `cargo clippy --all-targets -- -D warnings` without a warning; unit tests 1495 passed,
0 failed, 21 ignored (`cargo test --bins`). New ones walk every pair of kind and key against the table and every key
from outside the file, measure every short line at 36 cells, and look for a value in the log text. Three old tests that
expected a view with a mistake to be gone, or a built-in one to keep its content, now expect an error. One of them
guards that Claude Code never runs in the panel: it now asks `Content::program()`, the only way the window gets a
command to run, also when a good command stands before or after the wrong one.

Those unit tests passed without comparing a stored picture: with IBM Plex installed for the user, `reference_frames` on
that PC ends as passed after "skipped, the references were made with other fonts", in the pre-push hook too. Compared
on 2027-01-01 at `5b305479`, in the test environment of `tools/windows-env.ps1` (`Enter-HaettyTestEnv`, Cascadia Mono):
163 pictures identical, none different, and no stored file for the three of `panel-view-error`.

Not run: Linux, `panel.sh`, and the line in a real window.
