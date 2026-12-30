# 2026-12-29: Windows e2e checks that slept once and read once

Batch 5 stopped three times on kramers on tests that sleep for a fixed time, read once and judge. This checks the
same shape in `scripts/e2e/windows/`. Scripts and documents only.

## What was found

By reading every `Start-Sleep` outside a loop. The Windows PC's own notes hold one failure of this kind, `git.ps1` part
`sync` (28 passed, 2 failed, then 30 of 30 three times), fixed before (`e4fd6d16`). So the order below follows what a check
waits for and how briefly, and which Linux twins failed under load; it is not a list of scripts that failed here.
`sessions.ps1`, whose Linux twin failed, has no fixed sleep.

| Script | Where | Now |
|---|---|---|
| `messages.ps1` | a worker's start, a delivery, a question, stop and receive messages, the hand-over, a second window | waits to a deadline |
| `lessons.ps1` | a note written, moved, dropped, a task made, a worker's start, the event log | waits to a deadline |
| `orchestrator.ps1` | the new task, the worker's states, the tab's name, a message, the removal | waits to a deadline |
| `panel.ps1` | the file view's two reads, the state file, the Claude Code session | waits to a deadline |
| `panes.ps1` | 1.5 s after a window's size changes, 1 s for the tab set, 2 s for the restore's log lines | not changed |
| `git.ps1` | 2 s after Enter, then a key (three places) | not changed |
| `daemon-kill-shells.ps1` | one count 8 s after the daemon's end | not changed |
| `panel-prog.ps1` | at least 30 frames in 3 s: a rate, which waiting does not help | not changed |

## What changed

- The checks use `kit.ps1`'s `Wait-Until` with a limit of 30 s. Where the check is "exactly so many" (two carriage
  returns, one read of the file), the script waits for the number, then one more second, and reads once: too many still
  fails.
- A check that something stays absent keeps its fixed sleep. Two of them got a sign that the thing was there before: the
  question to a busy coordinator must be listed as waiting, and the moved tab must have been in the tab set.
- `shared-read.ps1`: reading in a loop with `ReadAllText` could have kept the fake claude from writing.

## Checked on the Windows PC

The build of `85749648` (batch 5), quiet desktop, one script after the other.

- The changed scripts: `messages` 36 passed three times, `lessons` 27 twice, `orchestrator` 17 twice, `panel` 21 twice;
  0 failed. An earlier `orchestrator` run failed one check that was new and wrong: it took the empty arguments of a worker
  command without any for a missing row.
- Slow programs (scratch copies; the fake claude waits 3 to 4 s at its start and 2.5 to 3 s before it takes Enter):
  `messages` 5 failed before the change, 0 after; `orchestrator` 3 before, 0 after.
- The target broken on purpose (scratch copies with a limit of 6 s; the act a check waits for is left out or changed):
  every changed check fails in at least one of eight runs.

## Not checked

- A PC that is really short of time or memory: only the programs were slowed. `lessons.ps1` and `panel.ps1` wait for
  haetty itself, which was not slowed, so for them no failure of the old form was shown.
- The key presses still have their fixed pauses (0.3 to 0.6 s).
