# 2026-12-27: the keys of the quiet desktop arrive with their modifiers

Branch `windows/2026-12-27-quiet-keys`, one commit on `windows/2026-12-27-git-r` `d811edd`. An independent review of that
commit found the first two defects. Test scripts only.

| Defect | Fix |
|---|---|
| A busy window got `ctrl+shift+p` as `p`, and the key counted as sent: `quiet.ps1` cleared the modifiers when the window answered a sent `WM_NULL`, which Windows handles before the posted key | the modifiers stay until a message posted behind the key was handled; a window that does not take the key within 10 s fails the call |
| One desktop handle stayed open per key | one handle for the whole script |
| `git.ps1` had no `try`/`finally`: stopped in the middle it could leave its window, daemon and parts | both levels clean up in `finally` |

## Choices made

- **The marker is `WM_UPDATEUISTATE`.** The key and its marker are posted, the state is asked with a sent message, so nothing
  runs inside the window's process and haetty needs no change. It switches only the hidden focus rectangle, which haetty
  does not draw.
- **A key that was not taken is not taken back.** Windows cannot withdraw a posted message, and the modifiers end with the
  helper's thread (tried: leaving them down has no effect). So the call fails and the script ends its window.

## Checks (Windows PC in use, one heavy slot)

| Check | Before | After |
|---|---|---|
| `test-quiet.ps1`: `ctrl+shift+p` as sent, window blocked 0 / 30 / 100 / 300 ms | 20 / 17 / 1 / 1 of 20 | 20 / 20 / 20 / 20 of 20 |
| handles left after 40 keys | 40 | 0 or fewer |
| a window that does not take the key | counted as sent | refused |
| `git.ps1` | 125 checks, 0 failed | 125 checks, 0 failed, 57 s |
| `ide.ps1` and `design-2-3.ps1` of `e2e-twins-2` `55a28c4` with this `quiet.ps1` | | 15 and 5 passed, 0 failed |
| `git.ps1` stopped after 25 s the way Ctrl+C does: processes left, one part / all parts | 2 / 9 | 0 / 0 |

The builds under test are debug builds of the same Rust code. Not covered: a script that is killed (no `finally` runs),
and the whole gate.
