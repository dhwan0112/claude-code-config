# Window scripts: programs of the run folder with a `\\?\` path (2027-01-01)

Branch `windows/2027-01-01-run-folder-paths`, on `windows/2027-01-01-update-leftover` `c715d5d8`: `8c7cd15f` and this
record. Windows scripts and documents only. No Rust, no protected file.

## What changed

At their end `kit.ps1` (`Stop-All`) and `windows.ps1` look for programs of their run folder and end them. They compared
the beginning of the path that Windows gives with the folder. For a program started by its `\\?\` path Windows can give
that form, and the program was missed. Both use `own.ps1` now (`Hold-Under`, `Test-Under`), which takes the `\\?\` off and
compares up to and with the `\` after the folder.

The rest is as before: `Stop-All` takes nothing and gives nothing back, and a program that is found is ended without a
failed check. One thing is new: `Stop-All` counts a failure when the process list cannot be read. No run was seen in
which these scripts had left a program behind; this was found by reading, after
[2027-01-01-update-leftover.md](2027-01-01-update-leftover.md).

## Runs

`messages` and `windows` ran once each from `8c7cd15f`, on a desktop of their own that nobody sees, with a release build
of `551bfb4a`. Windows Terminal did not start, no console or Windows Terminal window was seen on the desktop in use, and
no program of the test folder was running afterwards.

| Script | Passed | Failed |
|---|---|---|
| `test-kit` | 34 | 0 |
| `messages` | 36 | 0 |
| `windows` | 44 | 0 |

With the `Stop-All` of before, `test-kit` fails its new check for the `\\?\` path.

38 scripts dot-source `kit.ps1`, 29 of them call `Stop-All`. Of these only `messages` was run; `windows` does not use
`kit.ps1`. For the others `test-kit` speaks.
