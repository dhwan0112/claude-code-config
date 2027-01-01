# 2026-12-31: a rollback that fails after "Restart now" is told

Found by reading `restart_after_close` for item 139. Branch
`windows/2026-12-31-rollback-failure` (its push approved by the person on 2026-12-31, item 139), on
`windows/2026-12-31-update-start-count` `58d86875`, because both change `updater.rs`.

## Cause

The window that pressed "Restart now" watches the new version for 20 seconds. When it ends in that time, the link goes
back to the version before and that one is started. When the link could not be set back, nothing happened and nothing was
written: no window, no line in the log, no note. A version before that could not be started was silent too.

## What changed

- `back_after_a_failed_start` holds the rollback of both install forms, through `roll_back`, which `start_guard` already
  uses. When it fails, the log has an error and the note that the next start shows has the reason. `pending` stays, so
  the next start of the new version tries the rollback once more.
- A version before that does not start gives a line in the log.
- `start_guard` has the same gap at its own rollback (found by the independent reader): `begin_start` removes `pending`
  first, so when that rollback fails too, the new version runs on unwatched and only the log said so. It now leaves the
  note as well (`back_at_the_start`; both share `back_to`).
- The note no longer has the error's text: it held the full path of `current`, on Windows with the account's folder
  name, and the note is shown on the screen. It says "the log says why"; the log has the text.
- The panel's label for every note was "Rolled back", also for a rollback that failed (found by the independent reader). It
  is "Last update" now. A failed one says first what to do: `use the "Roll back to" row below`, when that row is there
  (`note_shown`). It does not repeat the version, which that row names: a test that draws the panel 120 columns wide showed
  a longer text cut before its end. The reason after it can still be cut; the log has it.
- The "Roll back to" row, which the note names, had the same fault when it failed: `not rolled back:` with the error's
  text, a full path (found by the independent reader). `back_by_hand` gives the panel "the log says why" and the log the
  text; before, the log had nothing there.
- A single executable rolled back by hand, whose older version then ended at its start, was put back once more; that found
  no file, and the note said that the rollback had failed and the new version had ended. Neither was true. Without a
  version to go back to (`previous` is `None` after a rollback by hand) nothing is tried and no note is left, as with
  version folders before.
- For a single executable the note now ends with "to the version before".

## Checked on Windows

`a_rollback_after_a_failed_start_leaves_a_note_without_a_path_whether_it_worked_or_not`, with version folders and a
junction in the test folder, for both ways: with the error's text in the note, and with no note from `start_guard`, 1 of
31 `updater::` tests fails each time; with the fix all pass. Clippy of
`haetty-gui`, all targets, warnings as errors: clean.
`the_note_of_a_failed_rollback_does_not_say_that_it_rolled_back` draws the panel: it fails with the label "Rolled back".
`a_rollback_by_hand_that_fails_names_no_path` fails with the error's text on the panel, and
`a_single_executable_put_back_by_hand_is_not_put_back_once_more` fails without the check for `previous`.
The whole workspace: clippy with warnings as errors, the build of all targets, unit tests: all passed.

## The test of who may roll back (2027-01-01)

`tests/update_paths.rs` failed on this branch from `8f912cb9` on: the rollback by hand had moved from `app_settings.rs`
into `back_by_hand`, and the test looked for it only in `app_settings.rs` and `app.rs`. The branch was pushed without
that test having been run; the push hook runs unit tests only. A trial merge of several branches showed it.

The test now asks for `back_by_hand`, `rollback_single` and the functions between them in all of `src/`, and also names
the two ways that go back without the person, after a version that did not stay up. Tried on copies of the source: it
fails when `back_by_hand` is also called from `update_tick` or from `start_failed`, `rollback_single` from the command
line, or `roll_back` from `start_failed`. Version folders are covered on the way through `roll_back`, which serves both
install forms; before, only the single executable was asked about.

The independent reader found two holes in that. The test left out everything from the first test module to the end of the
file, and `cli.rs` has product code after its tests: a rollback called there was not seen. And a direct call of
`layout::activate`, which is what moves a version folder back, was not seen either. Now only the test modules are left
out, all crates are read, and the three places that name `layout::activate` are listed. Tried again on copies with LF and
with CRLF: a call in `cli.rs` after its tests, `layout::activate` in `start_failed`, imported by name, or given on as a
value each make it fail, and so do the four from before. Not seen: a new name for these functions made inside
`haetty-update`.

## Not checked

- Linux: not compiled, not run.
- The whole restart with two real versions was not seen, and the line about a version that does not start has no test.

## What is left

- The log has full paths, on purpose: it says why something failed. Whether logs should be free of them is a decision of
  its own.
- `not installed:` in the same panel can hold a path too (by reading; older than this change).
- An older version that was chosen by hand and ends at its start leaves one line in the log and no note.
