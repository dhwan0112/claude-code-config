# 2026-12-31: a command that nobody can see ends without a message box

Local branch `local/2026-12-31-no-viewer-box` on `3c0546f4` (`windows/2026-12-31-ssh-no-terminal`, not on `main`), which
it needs: both change `exit_with`. Windows release builds only. Not pushed: a push needs the person's approval.

## What was wrong

`exit_with` puts its text into a message box when there is no console and no output. In a scheduled task that runs
whether the user is logged on or not, or in a service, nobody can close it, and the command never ends.

The person was asked whether to leave the box out always, only after a success, or only where nobody can see it, and
chose the last.

## Choices made

- "Nobody can see it" is a window station without `WSF_VISIBLE`. If Windows does not say, the box is shown as before.
- For every text and exit code of `exit_with`. The text itself is lost; the log gets the exit code only, since a text can
  hold what is not to be logged, and only a file named by `HAETTY_LOG_FILE` keeps it.
- `fatal` (a window that cannot start) is left as it was.
- A task that runs only when the user is logged on still shows the box. The README says to send the output to a file.

## Checks

On this PC, with windowed builds:

- `tests/no_viewer.rs` starts the program without a console on a window station of its own, which is not visible, and on a
  hidden desktop of the visible one. Code before: on the unseen station `--version` and a wrong option were both still
  there after 30 s, so the test fails. Now they end with 0 and 2. On the visible station the box still holds the command
  (ended by the test after 5 s), before and now.
- `cargo test -p haetty-gui --tests`: 35 groups, 1501 passed, 0 failed, 22 ignored.

Not checked: a real scheduled task. The person approved making two for a moment, without administrator rights. Windows
refused the first (run whether logged on or not, no stored password) with "access denied", so it stopped there as
planned: no task was made, the second was not tried. A service was not tried either.

## Texts corrected afterwards

- README and CHANGELOG say that the ending without a box was tested on a hidden window station, not with a real task.
- From `windows/2026-12-31-ssh-no-terminal`, which this branch holds: with a jump host the key that is new or changed can
  be the jump host's. The advice after a failed `ssh` no longer says that it is HOST's. Found by the second reader.
