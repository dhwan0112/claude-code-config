# 2027-01-01: on Windows the sweep of old test folders removed runs whose owner was still running

## Why

`scripts/test-guard-selftest.sh` failed one case in Git Bash, `sweep`, and the failure was carried along as known. It had
two causes. Both were measured with made-up folders and a `sleep` of the test's own as the living owner.

- The guard was wrong. `haetty_sweep` is to remove a kept `haetty-run.*` folder after 24 hours once its owner has ended.
  In Git Bash it removed the folder of a living owner too. `_haetty_alive` looks for `/proc/1` first, which Git Bash does
  not have, so every owner counted as ended.
- The test was wrong. Off Linux a test process's folder goes by age, after 24 hours. The test wanted it gone after 2
  everywhere.

A third fault came up while measuring: `Invoke-HaettySweep` (`scripts/test-guard.ps1`) removed the folder of a living Git
Bash run. Git Bash wrote its own process number, and PowerShell read it as a Windows number.

To be hit, a run had to live more than 24 hours with its folder's top level unchanged. No such loss is known.

## What changed

- In Git Bash the `.owner` file holds the shell's Windows number (`/proc/<number>/winpid`). `test-guard.ps1` is unchanged
  and now finds the owner.
- In Git Bash an owner counts as running when Git Bash has the number, or Windows has it. Windows is asked once per sweep,
  with `ps -W`. The answer counts only if it names the asking shell itself. Otherwise no folder with an owner goes, and one
  line says so.
- Every change on Windows removes less than before, never more. On Linux the test of an owner is the line it was.
- The self-test expects what each system does. It takes `HAETTY_TEST_TMP` in the Windows form too: `C:\...` broke the
  `PATH` that its `zig` case makes.

## What stays

- Work trees older than this change still write Git Bash's number, and nothing in the file tells it from a Windows one.
  PowerShell's sweep can remove such a run's folder after 24 hours while it runs, and the old `haetty_sweep` of those trees
  removes any folder that is 24 hours old. This ends when those trees are merged. A mark in the file would not help:
  PowerShell cannot ask Git Bash about its numbers, and the old sweep does not read a mark.
- Off Linux a test process's `haetty-test-<number>-*` folder still goes by age alone.
- macOS has no `/proc` either, so by reading the same fault is there. It was not measured and is not changed here.

## Checks

| Self-test | Guard as before, new cases | As changed |
| --- | --- | --- |
| `test-guard-selftest.sh`, Git Bash | 24 passed, 10 failed | 34 passed, 0 failed |
| `test-guard-selftest.ps1`, PowerShell 7 and 5.1 | not run again: the file and its guard are unchanged | 152 passed, 0 failed, each |

The new cases in Git Bash: a living owner by its Windows number, with a PowerShell line ending, and by Git Bash's number;
an ended owner; no owner; a `ps` that is absent, fails, says nothing, or does not name the asking shell; and the sweep of
`test-guard.ps1` in both PowerShells over a living Git Bash run. Linux was not run here.
