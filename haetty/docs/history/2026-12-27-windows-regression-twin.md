# Windows e2e twin: `regression.ps1` (2026-12-27)

Branch: `windows/2026-12-27-regression-twin` (cut from `origin/windows/2026-12-27-e2e-quiet` at `65333457`; `e2e-quiet` has since moved further).

## Purpose

Add `scripts/e2e/windows/regression.ps1`, the quiet-desktop Windows twin covering the portable checks of `scripts/e2e/regression.sh` not already covered by other Windows e2e scripts:

- Raw VT key encoding (`a`, `Z`, `Shift+Return` kitty `\e[13;2u`, focus-in `\e[I` received naturally on the quiet desktop without calling any focus API), matched strictly against the probe's `GOT ` lines (hardening an inherited weakness in `scripts/e2e/regression.sh:25-26`, where checking the full `status --screen` output can match the letter `a` in the screen header's program path; `regression.sh` is left untouched).
- Tab routing and close confirmation (`ctrl+shift+t`, `x2` to tab 2 only, `alt+1` `y1` to tab 1 only, first `ctrl+shift+w` warns / second closes, palette `new`, config `keybind = ctrl+shift+n=new_tab`, palette `Close tab` first Enter warns / second closes).
- Tab sets (`last.tsv` 2 rows, restart with restore +1 requested = 3 tabs and `previous.tsv` written, `--restore-tabs false` opens only 1).
- Crash and reattach with fake `claude.exe` and `statusline` conversation IDs (`aaaa-1111`, `bbbb-2222`): GUI kill (verified exited) + reattach (0 restarts, 0 `--resume`, `reattaching session` log), explicit-program reattach (2 + 1 new, 0 `--resume`), GUI + daemon kill restore (`1xaaaa-1111 1xbbbb-2222`), and adopting a killed second GUI's orphan via palette `Attach detached sessions`.
- Late combining mark (`cafe` + U+0301) and VS16 (U+2764 + U+FE0F) split across timed writes under `haetty-headless.exe` and byte-identical `HAETTY_DUMP_FRAME` GUI frames (split vs whole).
- Handle-based teardown (`$script:OwnedByPid`, `.Handle` opened before checking `HasExited`, `StartTime`, path, or re-reading `ParentProcessId`; zero `Stop-Process` calls; `Process.Kill()` only) and final leftover check.

Skipped with `INFO` lines: `ctrl+shift+v` / `osc52` (shared Windows clipboard), mouse wheel report `\e[<64;` (not covered on Windows yet), resize (covered by `windows.ps1` and `panes.ps1` on branch `windows/2026-12-27-e2e-twins-keys`), real-Claude `ctrl+c` (covered by `real-runs.ps1`), `ibus` IME (Linux; not covered on Windows yet), and `WM_CLASS`/`_NET_WM_ICON`/`install-desktop` (X11/XDG).

## Verification

- `regression.ps1` at `6e0efb09` live against fixed `scratch\rdt\bin-d811edd\haetty.exe` + `haetty-headless.exe`:
  - Run 1: **26 passed, 0 failed** (0 leftovers).
  - Run 2: **26 passed, 0 failed** (0 leftovers).
- Review-fix commit (strict `GOT ` line matching, accurate skip text, shared `StartsLog` read, mid-run GUI-exit checks, `Capture-Children` before GUI kill, `-ErrorAction Stop` binary copies): static checks clean (PowerShell AST parse 0 errors, `tools/check-test-env.ps1`, `tools/check-e2e-counters.ps1`, `tools/check-docs.py`, `tools/check-comments.sh`, `tools/stage/msg-check.sh`, `tools/check-protected.sh`, no UTF-8 BOM, LF); live re-run pending lift of the memory STOP.

## Not run here

- Linux side (Windows-only script and docs).
- Live re-run of the review-fix commit (held by the 16:54 memory STOP).
