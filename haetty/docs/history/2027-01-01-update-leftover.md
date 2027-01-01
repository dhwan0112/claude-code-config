# update.ps1 left a haetty running (2027-01-01)

Branch `windows/2027-01-01-update-leftover`, on `windows/2027-01-01-e2e-quiet-notify` `b4b240ff`: `b0a86577`,
`5c0f85ee` and this record. Windows scripts and documents only. No Rust, no protected file.

## What was seen

A run of `update.ps1` passed 33 of 33, and a haetty of its run folder went on running for an hour on the hidden
desktop. The only sign was `test-guard: could not remove ...` after the TOTAL line, and nobody read it.

## Cause

`110854f1` (branch `windows/2026-12-31-rollback-failure`, not on `main` on this day) changed what haetty writes when it
goes back to the version before by itself: `started again (pid N)`. The script looked in `gui.log` for
`started (pid N)` only, so it did not know that window and did not end it. Every run with a build that has the new words
leaves one; `main` at `bedb93d2` does not have them.

## What changed

- `5c0f85ee`: `update.ps1` reads both forms.
- `b0a86577`: after its own clean-up `update.ps1` looks for programs of its run folder by the path of their executable
  (`Hold-Under` in `own.ps1`). One that is found is ended by its held handle, after its number and start time were
  checked, and is a failed check all the same. The run folder is removed before TOTAL; one that stays is a failed check.
- The path is compared up to and with the `\` after the folder, so a folder with a longer name is not touched.
  `test-own.ps1` covers this with programs in two such folders.

## Runs

Each on a desktop of its own that nobody sees, with a release build of `551bfb4a` (a test merge that has `110854f1`).
Windows Terminal did not start, and no console or Windows Terminal window was seen on the desktop in use.

| Script | Of | Passed | Failed |
|---|---|---|---|
| `update` | `b0a86577` | 33 | 1: "left running", the window of the rollback, not named in the script's list |
| `update` | `5c0f85ee` | 35 | 0 |
| `test-own` (PowerShell 7.7 and 5.1) | `b0a86577` | 14 | 0 |

`test-own` fails three checks when the `\` is left out of the comparison, and three when a `\\?\` in front of a path is
not taken off. The two new failures of `update.ps1` were also brought about alone, with a copy of `cmd.exe` in place of
haetty. After the last run no program of the test folder was running.

## Found, not changed

- `kit.ps1` (`messages`, `remote-messages`) and `windows.ps1` look for their run folder's programs by a path that begins
  with the folder. Windows can give the path of a program with `\\?\` in front, and such a program would be missed.
  None was seen.
- `scripts/e2e/update.sh` (Linux) reads `started (pid N)` only, and needs the same change once `110854f1` is there.

## For the next writer

A test folder over 4096 MB (`HAETTY_TEST_TMP_MAX_MB` in `test-guard.ps1`) makes tests fail that have nothing to do with
it: `the_real_ssh_s_questions_wait_on_the_line` ended with "link-sshd.ps1 says READY or SKIP: Disconnected" at 4204 MB
and passed once the folder was emptied.
