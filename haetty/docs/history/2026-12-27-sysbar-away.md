# 2026-12-27: five window scripts in one run while the person is away

`diff`, `inline-diff`, `links`, `select` and `remap` (`scripts/e2e/windows`) were changed for the system bar's row and
only parsed so far ([2026-12-26-sysbar.md](2026-12-26-sysbar.md)). They type keys and move the pointer in a window that
must stay in front, so they need a desk nobody uses. No new script is needed: `tools\windows-catchup.ps1` runs a
chosen set in one go and writes one result file.

## Before leaving the desk

1. Check out the commit to test, with no uncommitted change (the result file names the commit).
2. Dry run; it builds, starts and sends nothing, and works anywhere:

   ```text
   pwsh -NoProfile -ExecutionPolicy Bypass -File <checkout>\haetty\tools\windows-catchup.ps1 -Only diff,inline-diff,links,select,remap -DryRun
   ```

   The last line must be `DRY RUN: no problem found.`
3. In a PowerShell window of its own, not in a Claude Code session (the tool refuses there, exit 2):

   ```text
   $env:CARGO_TARGET_DIR = "<an existing build folder>"
   pwsh -NoProfile -ExecutionPolicy Bypass -File <checkout>\haetty\tools\windows-catchup.ps1 -Only diff,inline-diff,links,select,remap
   ```

   Without `CARGO_TARGET_DIR` it builds into a new `target-win` in the checkout.
4. Leave the screen unlocked and the keyboard and mouse alone. The tool keeps the PC awake and the screen on.

It first builds the release files, waiting for a heavy slot if both are taken. Each script then starts after 125 s
without input. If the desk is in use or the screen is locked for 60 minutes, that script is `NOT-RUN` and the next one
waits for its own turn; `-IdleWaitMinutes N` changes the limit.

## Coming back early

Move the mouse or press a key: the running script stops, closes its window and sends no more keys. It starts once more
after the desk has been idle again. To end the whole run, press Ctrl+C in its PowerShell window; the result file is
written at the end of the tool's `finally` block, so it should still appear (read from the code, not tried).

## The result

`%PUBLIC%\haetty-catchup\latest.txt`, a copy of `result-<date-time>.txt` beside it: the versions and the commit, one
line per script and one for `leftovers`, the DIAG lines, then the whole log of each failed item. All logs are in
`logs\` there.

| Line | Meaning |
|---|---|
| `PASS (TOTAL …)` | every check of the script passed |
| `FAIL (exit …) - LOG` | a check failed: a defect or a wrong expectation, read the log |
| `FAIL (stopped …)` | input, or another window in front; says nothing about haetty, run it again |
| `NOT-RUN (…)` | never started, the reason follows |

A session can read the file afterwards; the person need not copy anything. One script again: `-Only NAME`, with
`-NoBuild` to reuse the files in `%PUBLIC%\haetty-catchup\bin` (only if the commit is the same).

## What the run touches

- Every haetty of the run is a dev instance in a test folder, with its own `LOCALAPPDATA` and `APPDATA`. The installed
  haetty gets no command; `leftovers` checks that its processes are unchanged.
- The clipboard: on this commit `select.ps1` sends no copy chord and checks that the clipboard's sequence number did
  not change. The branch `windows/2026-12-19-choices` (not merged) makes a selection copy to the clipboard on Windows
  and changes this script to put the text back; after its merge this point has to be read again.
- `links.ps1` opens links with an opener of the run, not with the browser.

## Checked

- The dry run with these five names on `ff5bfe2c`, from a Claude Code session: exit 0, `no problem found`, the plan
  lists the five scripts and `leftovers`.
- **Not run:** the scripts themselves, so nothing here says that they pass. How long the five take is not known.
