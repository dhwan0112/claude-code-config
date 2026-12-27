# Windows e2e twin: `regression.ps1` (2026-12-27)

Branch: `windows/2026-12-27-regression-twin` (base `origin/windows/2026-12-27-e2e-quiet` `65333457`).

## Purpose

Add `scripts/e2e/windows/regression.ps1`, the quiet-desktop Windows twin covering the portable checks of `scripts/e2e/regression.sh` not already covered by other Windows e2e scripts:

- Raw VT key encoding (`a`, `Z`, `Shift+Return` kitty `\e[13;2u`, focus-in `\e[I` received naturally on the quiet desktop without calling any focus API).
- Tab routing and close confirmation (`ctrl+shift+t`, `x2` to tab 2 only, `alt+1` `y1` to tab 1 only, first `ctrl+shift+w` warns / second closes, palette `new`, config `keybind = ctrl+shift+n=new_tab`, palette `Close tab` first Enter warns / second closes).
- Tab sets (`last.tsv` 2 rows, restart with restore +1 requested = 3 tabs and `previous.tsv` written, `--restore-tabs false` opens only 1).
- Crash and reattach with fake `claude.exe` and `statusline` conversation IDs (`aaaa-1111`, `bbbb-2222`): GUI kill + reattach (0 restarts, 0 `--resume`, `reattaching session` log), explicit-program reattach (2 + 1 new, 0 `--resume`), GUI + daemon kill restore (`1xaaaa-1111 1xbbbb-2222`), and adopting a killed second GUI's orphan via palette `Attach detached sessions`.
- Late combining mark (`cafe` + U+0301) and VS16 (U+2764 + U+FE0F) split across timed writes under `haetty-headless.exe` and byte-identical `HAETTY_DUMP_FRAME` GUI frames (split vs whole).
- Handle-based teardown (`$script:OwnedByPid`, `.Handle` opened before checking `HasExited`, `StartTime`, path, or re-reading `ParentProcessId`; zero `Stop-Process` calls; `Process.Kill()` only) and final leftover check.

Skipped with `INFO` lines: `ctrl+shift+v` / `osc52` (shared Windows clipboard), mouse wheel (pointer; covered by `select.ps1`), resize (covered by `windows.ps1` and `panes.ps1`), real-Claude `ctrl+c` (covered by `real-runs.ps1`), `ibus` IME (Linux), and `WM_CLASS`/`_NET_WM_ICON`/`install-desktop` (X11/XDG).

## Verification

- `regression.ps1` live against fixed `scratch\rdt\bin-d811edd\haetty.exe` + `haetty-headless.exe`:
  - Run 1: **26 passed, 0 failed** (0 leftovers).
  - Run 2: **26 passed, 0 failed** (0 leftovers).
- Static & policy checks: PowerShell AST parse (0 errors), `tools/check-test-env.ps1` (0 findings), `tools/check-e2e-counters.ps1` (0 findings), `tools/check-docs.py` (0 problems), `tools/check-comments.sh` (0 comments), `tools/stage/msg-check.sh`, `tools/check-protected.sh`, no UTF-8 BOM, LF line endings.

## Not run here

- Linux side (Windows-only script and docs).
