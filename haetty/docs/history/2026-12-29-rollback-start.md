# 2026-12-29: after a rollback on Windows the window starts again (item 115)

Found while reading `start_guard` for item 106. The person approved the fix on 2026-12-29 ("9가지 모두 권고대로 할 것을
승인한다", an answer to nine questions, relayed by the coordinating session): commit and push on this branch, on top of
`windows/2026-12-29-taskbar-current` `0ea2eb11`. The merge into `main` is asked separately.

## Cause

A new version that does not stay up for 20 seconds is rolled back at its next start: `current` is pointed at the version
before it, and that version is started. On an install with version folders `start_guard` handed `relaunch` the link
itself. On Linux the link is the program. On Windows `current` is a junction to a folder, which cannot be started. The
error was thrown away and haetty ended with 0: the rollback had worked, but no window opened. The person's next click
would have opened the version before.

## What changed

- `updater::roll_back`: the rollback alone, giving the program to start. For version folders that is `launcher`, which is
  `current\haetty.exe` on Windows and the link elsewhere, as `restart_after_close` already used.
- `relaunch` on Windows writes a failed start to the log and ends with 1. It ended with 0 whatever happened.

`update.ps1` got no rollback step: it is not part of what was approved.

## Checked on Windows

- `after_a_rollback_the_version_before_is_started_by_its_executable`, in a test installation with a real junction: with
  the link given back as before 1 of the 11 `updater::` tests fails, with the fix 11 pass.
- A small program apart from haetty: starting the junction gives "access denied" (os error 5), starting `haetty.exe` in
  it works.
- The whole workspace: clippy with warnings as errors, the build of all targets, unit tests 1908 passed, 0 failed.

## Not checked

- **The whole flow was not seen; only the same call was reproduced apart from it.** No haetty was run that failed to stay
  up, rolled back and opened its window: a dev instance has no version folders, and tests start no stable instance.
- The new log line and the exit code 1 have no test.
- Linux: nothing was built there. `launcher` gives the link there, so the program that starts is the same as before.
