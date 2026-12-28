# 2026-12-27: a window check for a refused remote tab start (waiting item 93)

Branch `haetty/remote-start-refusal-test` from `haetty/batch1` `969e5a1`. Item 93's fix (`1ae7c60`) was checked by unit
tests with a fake daemon on 127.0.0.1; its record says "Not checked: the window itself with a remote daemon that
refuses". `remote.sh` and `remote-task.sh` refuse only at the connection step. This adds `scripts/e2e/remote-start-refused.sh`
and its helper `cell-pattern.py`. Scripts and docs only; no product code changes.

## How the refusal is made

- A real remote haetty daemon behind the isolated sshd of `git-remote.sh`. The remote test home's `~/.local/bin/haetty`
  is a wrapper: `unshare -rm --propagation private`, a bind mount of a test file over `/bin/sh`, then
  `unshare -U --map-user --map-group` back to the real uid (the nesting `xvfb.sh`'s fallback uses).
- The test file at mode 644: the daemon's start of `/bin/sh` is refused by portable-pty, so the window gets
  `cannot start "/bin/sh": Unable to spawn /bin/sh because it is not executable (EACCES: Permission denied)`. Mode 755
  removes the cause without a restart; the file then runs `/usr/bin/bash`, because on Ubuntu `/bin/sh` resolves to
  `/usr/bin/dash` and the bind covers `dash` inside the namespace too.
- The bind mount lives only in the wrapper's private mount namespace (`unshare -m`, propagation private); nothing
  outside sees it. The script records `/bin/sh` outside (the resolved file's inode, mode and sha256, and that it is
  executable) before the run and checks it after a probe and again after the run.
- The remote's git is the plain binary (no `#!/bin/sh` wrapper), so the Git screen's reads work while the start is
  refused.

## What "the line reads" means here

The window has no text dump (`HAETTY_GRID_DIR` is the reftest's only). The script compares cell patterns: each cell of
the frame dump is blank or inked, and the expected sentence's spaces must be the blank cells. Padding is set to 0 so the
cells are the frame size divided by the grid, with the cell size from the window's own log. The pattern is not a text
read: a counted check shows that the expected line's pattern differs from, and neither holds nor is held by, every other
line that place can show in this script (`test-r: connecting`, `not sent: test-r is not connected`,
`connection lost · Enter to reconnect`, an empty line), so a pass cannot come from the wrong one of those sentences. The
words themselves are covered by the unit tests of `app_remote.rs` (`refused_start_tests`) and by the window's log line
the expected string is built from.

## Choices

- **Escape and ctrl+Return as "other keys".** `keymap.rs` asserts Escape is bound to nothing ("must reach the
  application") and ctrl+Return has no binding; keymap actions run before `remote_key`, so both reach the refused tab
  as plain input. The check also confirms that no tab or session appeared and the line's pattern is unchanged.
- **SKIP.** Without `sshd`, or when the namespace is not allowed, the script prints `SKIP` with the reason and a
  `TOTAL … 0 passed, 0 failed`. `run-all.sh` needs at least one passed check, so it counts that as a failure
  ("exit 0 without a TOTAL line of passed checks"); it has no separate list of skipped scripts (noted for the merge
  session; `run-all.sh` is unchanged here). The script is not in `run-all.sh` yet, like `git-remote.sh`.
- **Windows twin.** On Windows the natural refusing remote is a Windows daemon asked for `/bin/sh`; the steps that need
  the cause removed (a second tab that starts, Enter that starts, the positive control) are "not checked on Windows"
  unless a way to make the start succeed turns up.

## Checks

On kramers, 2026-12-29, branch on `main` `f3ff055`, release build of that tip, under `xvfb.sh`:
- two full runs: `TOTAL remotestart: 33 passed, 0 failed` each (about 43 s each). The expected line, built from the
  window's log: `test-r: cannot start "/bin/sh": Unable to spawn /bin/sh because it is not executable (EACCES:
  Permission denied) · Enter to retry`. The frame `rs-1-refused` (looked at by eye) shows that line at the bottom right.
- a third run with a fake `unshare` that fails, first on the script's own `PATH`:
  `SKIP remote-start-refused.sh: the wrapper's user and mount namespace is not allowed here: unshare: made to fail for
  the SKIP check` and `TOTAL remotestart: 0 passed, 0 failed`, exit 0. Under `run-all.sh` that SKIP reads as a FAIL
  today ("exit 0 without a TOTAL line of passed checks").
- `bash -n` and `shellcheck -S warning -x -P SCRIPTDIR` clean; `cell-pattern.py` on a synthetic frame (a right-aligned
  line found with `=` and `^`, a wrong sentence missing, `--differ` refusing a nested pattern and passing the four
  sentences); the file ends on `end`, which `tools/check-e2e-exit.sh` of `haetty/e2e-exit-code` `e44c193` accepts.

## After the read for batch 4

The programs session's read (otherwise a pass) found that the leftover check read `/proc/PID/environ` of every process
the user owns, which would read the environments of the person's other programs, tokens included; the project's own
process code avoids exactly that (`the_tree_listing_reads_no_environment`). The check now takes the remote daemon's pid
from `status --json` and its children with `pgrep -P` before the stop, and afterwards wants none of them alive and no
command line naming the run folder (`pgrep -f -- "$W/"`); no environment is read. One run at the same build:
`TOTAL remotestart: 34 passed, 0 failed` (the new check: the daemon's pid with 2 tab processes).
