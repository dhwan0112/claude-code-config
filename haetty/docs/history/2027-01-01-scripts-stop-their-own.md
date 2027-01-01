# 2027-01-01: window scripts that end a process by its number alone

## Why

A process number is free again as soon as its program has ended and nobody holds a handle to it. A script that keeps only
the number can then end another program. An independent reader listed five such places in `scripts/e2e/windows`. Each was
looked at before anything was changed: can the program end between the moment its number is read and the moment it is
ended? Line numbers are those of `b11d786f`.

| Place | How it is known | Gap | Changed |
| --- | --- | --- | --- |
| `design-2-3.ps1:100-105` | measured, one run | about 1.4 s | yes |
| `update-timing.ps1:125-126` | measured, 10 stops in one run | none seen: the list took 362 to 461 ms and `ticker.exe` was alive at its end all 10 times | no |
| `remote-task.ps1:355-356` | read with its callers, not measured | none: the number comes from the `status` just before, and a daemon ends by itself only after 10 s without a session or a client | no |
| `ide.ps1:188-189` | read with its callers, not measured | only between two commands: the path is checked, then the program is ended | no |
| `real-runs.ps1:121-124` | read with its callers, not measured | only between two commands: the start time is checked, then the program is ended | no |

## What changed

`design-2-3.ps1` read the daemon and the sessions' programs with `Get-Process`, which holds no handle. In the measured run
those three programs ended 1.12 to 1.13 s after `Stop-All` began, and the script looked at them for the first time at
about 2.56 s. A program that got one of the numbers in between would have been read as "still running" and ended 10 s
later. That a number is really given out again in that time was not reproduced.

The script now takes them with `Hold-Process` and ends what is left with `Stop-Held` (both in `own.ps1`). A held handle
keeps the number from being given out again.

## Checks

The measuring copies and the changed script ran on a desktop of their own with release programs.

| Run | Result |
| --- | --- |
| `design-2-3.ps1` of `b11d786f`, with lines that measure | 6 passed, 0 failed; the three programs held no handle |
| `update-timing.ps1` of `b11d786f`, with lines that measure | 9 passed, 0 failed |
| `design-2-3.ps1` as changed | 6 passed, 0 failed |
| the same with lines that measure | 6 passed, 0 failed; all four watched programs are held |

No window was seen on the desktop in use, and no process was left. The programs were a release build older than
`b11d786f`, the same one before and after. The branch that ends a program still running after 10 s did not come up in
these runs.
