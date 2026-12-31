# 2026-12-31: a rollback that fails after "Restart now" is told

Found by reading `restart_after_close` for item 139. Prepared on a local branch on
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
- For a single executable the note now ends with "to the version before".

## Checked on Windows

`a_rollback_after_a_failed_start_leaves_a_note_without_a_path_whether_it_worked_or_not`, with version folders and a
junction in the test folder, for both ways: with the error's text in the note, and with no note from `start_guard`, 1 of
31 `updater::` tests fails each time; with the fix all pass. Clippy of
`haetty-gui`, all targets, warnings as errors: clean.
The whole workspace: clippy with warnings as errors, the build of all targets, unit tests 2185 passed, 0 failed.

## Not checked

- Linux: not compiled, not run.
- The whole restart with two real versions was not seen, and the line about a version that does not start has no test.
