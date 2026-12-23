# 2026-12-23: the Windows check of the 0.12.0 candidate, run while the PC is in use

The person said on 2026-12-23 that 0.12.0 is installed and to go on with development. The Windows work was: the
state of the install (read only), the full Windows check of the 0.12.0 candidate `fa01b30` (in `main` `98a40dd`),
fixing what fails on a `windows/*` branch, and `remote-messages.ps1`, never run, without the focus or keys if it can.
The person uses the PC during the work. By their rule of 2026-12-22 nothing waits for an idle desk: the gate runs
light (`tools\gate.ps1 -Light`) and window scripts that take the focus or type keys are left out and listed below.
Branch: `windows/2026-12-23-check` from `fa01b30`. Nothing was merged into `main`, nothing tagged or installed.

## The install (read only)

- `%LOCALAPPDATA%\Programs\haetty`: `0.10.0-04b1b9b1f1b4`, `0.11.0-d420be317e76`, `0.12.0-fa01b30966eb`, and
  `current`, a junction to the 0.12.0 folder; `haetty --version` there: 0.12.0, commit `fa01b30966eb`, protocol 32.
- The window and the daemon run from `current` (started 12:18 that day).
- The saved tab set `last.tsv` (written 12:21): 4 `cmd.exe` tabs, each with a Claude Code conversation; for each, the
  saved folder is the working folder of its transcript (none is `System32`): the defect of 2026-12-22 does not come
  back on 0.12.0. `previous.tsv` (12:18, the set the window started from) has the same 4 tabs without a conversation
  id. Which tab or folder is not recorded.

## The gate on `windows/2026-12-23-check`

| Step | Result | Commit |
|---|---|---|
| `gate.ps1 -Light -NoTest`, first run | 2 failed: docs, test-check-docs (CLAUDE.md + HANDOFF + OPERATING 24144 bytes, at most 24000) | `50e3b29` |
| the cause | the HANDOFF line that the cherry-pick of `gate.ps1 -Light` (`f41bce1`, not in `main`) brought; the candidate alone has 23987 | |
| fix | the line points to dev-commands: 23999 bytes | `5e9f5e9` |
| `gate.ps1 -Light -NoTest` again | `GATE fail=0` (fmt, both builds, clippy windows and linux, comments, waits, build shape, docs, self-tests, test portability, frames, test-guard, worktree claim, claude guard, e2e counters, test environments, idle time, sizes, linkage), 559 s | `5e9f5e9` |
| test (native), one package at a time | 12 packages, 924 passed, 0 failed, 13 ignored; `haetty-gui` 593 passed with 2 test threads (265 s), the others with 1 | `5e9f5e9` |

The tests ran package by package (`cargo test -p`, the gate's test environment and judging), so features were unified
per package rather than across the workspace. 0.12.0 itself had no failure on Windows.

## `remote-messages.ps1 -NoKeys`

The script needs keys in three places: the Hosts screen that opens test-r's tab, Alt+1, and the palette's Stop and
Receive messages. `-NoKeys` (this branch) opens the tab by a restore instead: `last.tsv` holds a tab with
`host = test-r`, `cmd.exe /d`, no remote session, and the window makes a session on test-r's daemon.

The focus took three tries:

| Start | Seen |
|---|---|
| `Start-Process` | the window came up in the foreground once (in another run the desktop had no foreground window) |
| `CreateProcessW` with `SW_SHOWMINNOACTIVE` | the window came up restored, not minimized, and in the foreground |
| `CreateProcessW` on a desktop of the script's own (`CreateDesktopW`, `lpDesktop`) | the person's foreground window stays theirs; the bridge, the relay and the messages work there |

On the 0.12.0 branch's build: 16 passed, 0 failed, 3 runs of 3 (24 to 42 s). Checked: the remote login is the
fixture's; the person's focus is kept; the bridge and the relay are up; a worker on each machine; a message each way
with haetty's header; `off` at the receiver is refused; the 31st message of the hour is refused; "not connected" once
the window closed; no message text in the log; no fixture window; nothing of the fixture left. **Skipped**: the
palette's Stop and Receive messages (2 checks: keys only, no command line).

That a haetty window started on the desktop in use shows itself and takes the foreground, whatever the start asks,
is recorded, not changed: a window the person opens should come to the front. It matters only for tests.

## Not run

- Window e2e scripts that open a window on the desktop in use or type keys: 33 scripts in `scripts\e2e\windows`
  (`tabs`, `sidebar`, `restore-cmd`, `ssh -Window`, `diff`, `diff-dock`, `profiles`, `title-save`, `newtab-program`,
  `remote`, `fleet`, `tailscale` and the rest), except `remote-messages.ps1 -NoKeys` above. Their last results are
  in `2026-12-22-windows-check.md` (on the builds of that day). The desktop of its own used here could carry more of
  them if they did not type keys; most do.
- The palette checks of `remote-messages.ps1`, and the script with keys.
- `windows/2026-12-18-tn`, `-19-sshlink`, `-19-choices`, `-19-intoff`: still never run on Windows.

## Choices made

- The light gate commit `f41bce1` was taken onto this branch by cherry-pick, so the gate the person asked for runs
  on the candidate. `windows/2026-12-22-check` keeps it too; merging both gives the same file.
- The window of `-NoKeys` goes to its own desktop, not to a minimized start: only that kept the focus.
