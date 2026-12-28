# 2026-12-27: `kit.ps1` ends only its own processes and refuses input in quiet mode

Branch `windows/2026-12-27-kit-stop` from `main` `6ac0051`. Test scripts only.

| Defect | Fix |
|---|---|
| `Stop-All` ended by force every id in `$script:Extra`. A caller's own top-level `$extra` is the same variable, so any number in it was a process to end (found while `design-2-3.ps1` was written) | the list is in a class of its own (`HaettyStops`), filled only by `Register-Stop`; `messages.ps1`, its one user, registers its second window |
| The clicks and drags did not refuse the quiet mode: `Front` would have pressed Alt on the desktop in use up to 10 times | `Guard-Pointer`, `Pointer-To` and `Front` call `Refuse-Quiet` first |

## Choices made

- **The process handle is held from the registration on.** Windows gives an id to no other process while a handle is open,
  so this covers reuse without comparing start times at the end. The start time is compared at the registration: a
  process older than the script cannot be one it started, and is refused.
- **What is no id is a failed check**, a string of digits too: a script that hands over the wrong thing is to be noticed.

## Checks (Windows PC in use, one heavy slot)

| Check | Result |
|---|---|
| A script with its own sleeping child in a top-level `$extra`, then `Stop-All` | before: the child was ended; after: it runs on |
| `test-kit.ps1` | 17 passed, 0 failed |
| its five quiet refusals without the guards, with a counting stand-in for the input functions | 5 failed: 40 events for each click, drag and `Front`, 2 for a pointer move |
| `restore-cmd.ps1` on its own desktop, old and new `kit.ps1` | 15 passed, 0 failed each |
| `remap.ps1` on its own desktop | stops at its first pointer move, exit 2, nothing left running |
| `messages.ps1` on its own desktop, old and new `kit.ps1` | 36 passed, 0 failed each, the second window ended |

`messages.ps1` itself sends keys to the desktop in use. It was run from a copy whose `Keys` posts to the quiet desktop
(`quiet.ps1` of `windows/2026-12-27-quiet-keys`, with Alt and the comma added) and which does not ask for the second
window's `MainWindowHandle`. The script as committed was not run on the desktop in use. The haetty under test is a debug
build of `main` `acd11a9` with the Git branch. The whole gate was not run.
