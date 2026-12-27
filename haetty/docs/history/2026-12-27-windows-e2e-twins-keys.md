# Windows e2e twins: `windows.ps1` and `panes.ps1` (2026-12-27)

Branch: `windows/2026-12-27-e2e-twins-keys` (base `origin/windows/2026-12-27-e2e-quiet` `9de70625`).

## Purpose

Add Windows quiet-desktop twins for the multi-window (`scripts/e2e/windows.sh`, stage MW1) and pane-layout (`scripts/e2e/panes.sh`, stage MV1) e2e scripts:

- `scripts/e2e/windows/windows.ps1` — covers all 10 sections of `windows.sh` (44 checks including leftover check), tightening three unchecked waits that exist in `windows.sh` (daemon exit and new PID in 1b, non-empty `S2` in 2, both windows exited before 9).
- `scripts/e2e/windows/panes.ps1` — covers sections (1), (2), and (4)–(10) of `panes.sh` (47 checks including leftover check; section 3 pointer clicks and PNG dumps skipped in quiet mode).

Both scripts force `HAETTY_E2E_QUIET=1`, copy `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\`, send keys exclusively via `quiet.ps1` to the quiet desktop (`Start-Quiet`), hold `[Diagnostics.Process]` OS handles (`$script:OwnedByPid`, opening `.Handle` before checking `HasExited`, `StartTime`, path, or re-reading `ParentProcessId`) for every owned GUI, daemon, and live child process, terminate exclusively through `Process.Kill()` (zero `Stop-Process` calls), and dispose handles only after the final leftover check.

## Dependency note

- `panes.ps1` check (10) ("the restored sessions start at their pane's size: no resize line from the restart to the first act") requires `30f18519` ("gui: on Windows the first tabs open after the window's first frame", on `windows/2026-12-27-git-r` `d811edd0`); it fails on `origin/main` `6ac00514` without that commit.

## Verification

- `windows.ps1`:
  - Plain `main` (`scratch\rdt\bin-efac9f6\haetty.exe`, `efac9f67`): **44 passed, 0 failed** (0 leftovers; daemon PID changed `140216 -> 143992`).
  - `git-r` (`scratch\rdt\bin-d811edd\haetty.exe`, `d811edd0`): **44 passed, 0 failed** (0 leftovers; daemon PID changed `146612 -> 146944`).
- `panes.ps1` on `scratch\rdt\bin-d811edd\haetty.exe` (contains `30f18519` and MW1): **47 passed, 0 failed** across three consecutive runs (0 restore resize lines in check 10, 0 % 10 s two-pane idle CPU, 0 leftovers).
- Static & policy checks: PowerShell AST parse (0 errors), `tools/check-test-env.ps1` (0 findings), `tools/check-e2e-counters.ps1` (0 findings), `tools/check-docs.py` (0 problems), `tools/check-comments.sh` (0 comments), `tools/stage/msg-check.sh`, `tools/check-protected.sh`, no UTF-8 BOM, LF line endings.

## Not run here

- Linux side (Windows-only scripts and docs).
