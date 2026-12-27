# 2026-12-27: a child's output read before the bounded wait

Branch `windows/2026-12-27-read-before-wait` on `haetty/batch1` `969e5a1d`; scripts, checks and docs only. Found by
reading `settings-look.ps1`; the coordinating session asked for the fix and the check.

## Cause

`$p.StandardOutput.ReadToEnd()` returns only when the child closes its output. Written before `WaitForExit(MS)`, it
makes that limit useless: a child that hangs holds the script for ever. Reading two streams one after the other can
also block both sides once the second pipe is full. No such hang was seen in a run.

## Where

| Place | What it reads | |
|---|---|---|
| `lib.ps1` `Run-Haetty` | a child's output | fixed |
| `update.ps1` `Run-Exe` | both streams of a child, one after the other | fixed |
| `tools/windows-catchup.ps1` `Version-Of` | both streams of a child, one after the other | fixed |
| `proxy-tab.ps1`, C# of `envdump.exe` | a child's output | fixed |
| `design-2-3`, `git`, `ide`, `regression`, `sshd`, `title-save`, `windows` (3), `tools/heavy.ps1:88` | a file | unchanged |
| `tools/heavy.ps1:39`, `ReadLine` | the slot line of `heavy.sh` | unchanged: it waits for a free slot on purpose |

## The second form: `.Result` of a read that is not over

A bounded wait whose answer is dropped (`[void]$o.Wait(10000)`), or only the wait for the process, and then
`$o.Result`: that waits without a limit while a child's own child holds the pipe. Seven places: `proxy-tab.ps1` (2),
`bridge-measure.ps1`, `real-runs.ps1`, `coordinator.ps1`, `test-guard.ps1` (`Get-HaettyChildEnv`) and
`test-guard-selftest.ps1`. Each now asks first. The test guard refuses the run in that case: an environment it could
not read is not one it may accept.

## Choices made

- One helper in `lib.ps1`, `Read-Process`, for the two scripts that load it. `windows-catchup.ps1` and the C# have
  their own lines: neither loads `lib.ps1`.
- The limit now covers the whole call, which no number did before. `Run-Haetty` got 30 s, `Run-Exe` 120 s (it copies
  and hashes a 128 MB program). The old 10 s of `Run-Haetty` began after the output had closed and never limited a
  call; 30 s is meant for the whole call on a loaded PC. A loop that polls a hanging haetty now ends, but takes up to
  30 s and adds one failure per try. The waits of `kit.ps1`, `panes.ps1`, `regression.ps1` and `windows.ps1` go by
  the clock, read it only between two rounds of their condition and ask once more at the end: a hanging haetty can take
  them two rounds past their limit, 30 s for each `status` in a round. `git.ps1` had a `Wait-Until` of its own with 60
  rounds, up to 30 minutes; it goes by the clock now (30 s: the 60 rounds slept 15 s and ran their condition
  60 times). A search over the syntax trees that follows helpers and script blocks finds no other wait by count that reaches `Run-Haetty`; the first search did not follow script blocks
  and missed this one.
- A status that could not be read is not "no daemon": `haetty status --json` says `"daemon_pid":null` for that.
  `Stop-Gui` and the leftover checks of `regression`, `panes`, `windows` and `firehose` now say so and count a failure.
  They do not look for the daemon in another way.
- Past the limit the output is empty, not partial: half a `status --json` must not look like an answer. Callers
  already meet an empty output when no daemon answers.
- The input is written with the same limit, since a child that never reads blocks a write larger than the pipe.
- The check is a file of its own and reads text, not the syntax tree: one of the four places is C# in a string.
