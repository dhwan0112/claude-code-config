# Window scripts: no notices and no terminal window from a test haetty (2027-01-01)

Branch `windows/2027-01-01-e2e-quiet-notify`, on `main` `bedb93d2`: `8458ac17`, `21364bb0`, the commit that takes three scripts
out again, and this record. Scripts and
their README only. No Rust, no protected file.

## What changed

- The scripts start haetty with its notices off, but for the three under "Left out".
- The stand-in that `update.ps1` builds for a version that ends at once is a program without a console. As a console
  program it got a console of its own when haetty started it, and with it Windows Terminal
  ([2027-01-01-update-no-console.md](2027-01-01-update-no-console.md), on its own branch).
- `terminal-starts.ps1 -Since TIME` reads from a Windows log whether Windows Terminal started: exit 0 none, 1 found, 2
  not known. The log is small and reaches back about two hours, so it is read right after a run.

## Runs

Scripts of `21364bb0`, one at a time, once each, on a desktop of their own that nobody sees, next to other builds. Two
watches at each run: `terminal-starts.ps1`, and a look at the desktop in use about ten times a second for a console or
Windows Terminal window. Neither found one in any of the ten runs.

| Script | Passed | Failed |
|---|---|---|
| `update` | 33 | 0 |
| `test-quiet` | 10 | 0 |
| `newtab-program` | 11 | 0 |
| `profiles` | 9 | 0 |
| `start-folder` | 6 | 0 |
| `messages` | 36 | 0 |
| `windows` | 44 | 0 |
| `remote-messages -NoKeys` | 16 | 0 |
| `ssh -Window` | 70 | 0 |
| `orchestrator` | 17 | 0 |

The switches are part of the runs: the changed line of `ssh.ps1` is reached only with `-Window`, and `-NoKeys` leaves out
the palette case of `remote-messages`. `orchestrator.ps1` has no change of its own: it was run because
`Start-Gui` in `lib.ps1` was changed and none of the other nine calls it.

The haetty of these runs is a release build of `551bfb4a`, a test merge and not `main`; its `updater.rs` differs from
the one of `main` by about 570 lines. The runs speak for the scripts and the stand-in, not for the update code of
`main`.

## Left out

`themes`, `settings` and `soak` have the same one-line change (`--notifications false`), but could not be run while the
person was using the PC: the first two start a window straight on the desktop in use, also with
`HAETTY_E2E_QUIET=1` (`themes` its second window), and `soak` is not run then at all. A changed script must have been
run before it is pushed (RULES 160), so this branch leaves the three as `main` has them. The change waits in the local
branch `local/2027-01-01-e2e-quiet-notify-visible` on the PC that wrote it. So every script changed here was run, and the changed lines that start haetty
were reached.

## For the next writer

Use a release build. A debug `haetty.exe` is a console program: started by a parent without a console, as in the "a
shortcut" cases of `start-folder.ps1`, it gets a console of its own.
