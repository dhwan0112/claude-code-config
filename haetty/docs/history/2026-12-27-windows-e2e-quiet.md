# 2026-12-27: key-only e2e scripts move to a desktop of their own

Branch `windows/2026-12-27-e2e-quiet`: `windows/2026-12-27-quiet-keys` `ac06125` with `windows/2026-12-27-kit-stop`
`54a332a` merged in, then the helper, then one commit per script. The scripts used to need an idle PC, because their keys
went to the desktop in use.

## Choices made

- **`Keys` itself posts in quiet mode**, in the words the scripts already use, so a script moves with one line and its
  checks stay as they are.
- **The size of the window is real there too.** `Set-Cells` ran only on the desktop in use; without it `diff-dock.ps1`
  would have compared frames over a width of 0 pixels and passed.
- **Hangul is refused.** A posted `VK_PACKET` key brings no character. `tabs.ps1` types a Hangul name and stays as it is.
- **Scripts that need the pointer stay as they are**: `coordinator`, `diff`, `inline-diff`, `links`, `remap`, `select`,
  `settings`; and `themes`, whose two windows take the focus from each other.

## Checks (Windows PC in use, one heavy slot, three scripts at a time)

| Script | Result on its own desktop |
|---|---|
| `test-quiet.ps1` | 4 parts passed, 0 failed |
| `processes.ps1` | 12 passed, 0 failed |
| `orchestrator.ps1` | 17 passed, 0 failed |
| `restore-cmd.ps1` | 15 passed, 0 failed |
| `diff-dock.ps1` | 16 passed, 0 failed |
| `connections.ps1` | 18 passed, 0 failed |

No process was left. The variable was set for the run from outside; each script now sets the same value itself. The haetty
under test is a debug build of `main` `acd11a9` with the Git branch. The whole gate was not run.
