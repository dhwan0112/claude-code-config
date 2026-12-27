# Windows e2e twins: `windows.ps1` and `panes.ps1` (2026-12-27)

Branch: `windows/2026-12-27-e2e-twins-keys` (cut from `origin/windows/2026-12-27-e2e-quiet` at `9de70625`; `e2e-quiet` has since moved further).

## Purpose

Add Windows quiet-desktop twins for the multi-window (`scripts/e2e/windows.sh`, stage MW1) and pane-layout (`scripts/e2e/panes.sh`, stage MV1) e2e scripts:

- `scripts/e2e/windows/windows.ps1` — covers all 10 sections of `windows.sh` (44 checks including leftover check), tightening three unchecked waits (`1b` daemon exit/new PID, `2` non-empty `S2`, `9` both windows exited) and three empty-`status` guards (`1` moved grid numeric check, `2` non-null `Status-Obj` on `S3` and last-window close; Linux `windows.sh` has the same empty-status gap and is left untouched).
- `scripts/e2e/windows/panes.ps1` — covers sections (1), (2), and (4)–(10) of `panes.sh` plus cold restore cases (A) (unfolded side-by-side four-tab split restore, 9 checks), (E) (`Some(Rows)` split restore, 4 checks), and (F) (folded `Some(Cols)` split restore at 140 columns, 5 checks) carried over from `windows/2026-12-25-mv1` (`db4d9433`), up to 65 checks including leftover check (section 3 pointer clicks skipped with `INFO`, PNG dumps omitted; section 10 checks that the first window exited after `Process.Kill()` before restarting; `Log-Lines` reads via `StreamReader.ReadLine()` so trailing newlines do not skip the first line after a mark). With cases (A), (E), and (F) all folded in (correcting `cf8603e1`'s earlier claim that omitted case (A)), `windows/2026-12-25-mv1` has nothing that this branch lacks.

Both scripts force `HAETTY_E2E_QUIET=1`, copy `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` (`-ErrorAction Stop`), send keys exclusively via `quiet.ps1` to the quiet desktop (`Start-Quiet`), hold `[Diagnostics.Process]` OS handles (`$script:OwnedByPid`, opening `.Handle` before checking `HasExited`, `StartTime`, path, or re-reading `ParentProcessId`) for every owned GUI, daemon, and live child process captured before GUI and daemon teardown, terminate exclusively through `Process.Kill()` (zero `Stop-Process` calls), and dispose handles only after the final leftover check.

## Dependency note

- `panes.ps1` check (10) and cases (A)/(E)/(F) (zero resize lines on restore) require `30f18519` ("gui: on Windows the first tabs open after the window's first frame", on `windows/2026-12-27-git-r` `d811edd0`); they fail on `origin/main` (`6ac00514` / `efac9f67`) without that commit.

## Verification

- At `eed3a089`:
  - `windows.ps1`:
    - Plain `main` (`scratch\rdt\bin-efac9f6\haetty.exe`, `efac9f67`): **44 passed, 0 failed** (0 leftovers; daemon PID changed `140216 -> 143992`).
    - `git-r` (`scratch\rdt\bin-d811edd\haetty.exe`, `d811edd0`): **44 passed, 0 failed** (0 leftovers; daemon PID changed `146612 -> 146944`).
  - `panes.ps1` on `scratch\rdt\bin-d811edd\haetty.exe` (contains `30f18519` and MW1): **47 passed, 0 failed** across three consecutive runs (0 restore resize lines in check 10, 0 % 10 s two-pane idle CPU, 0 leftovers).
- Local review-fix commits after `eed3a089` (section 10 exit check + docs/README for `panes.ps1`; `Capture-Children` before GUI stop, `Stop-Daemon` null-status guard, `$d1a -gt 0`, 3 empty-status guards, and `Is-OurGui` guard before section 9 `Close-Win` for `windows.ps1`): PowerShell AST parse (0 errors), `tools/check-test-env.ps1` (0 findings), `tools/check-e2e-counters.ps1` (0 findings), `tools/check-docs.py` (0 problems), `tools/check-comments.sh` (0 comments), `tools/stage/msg-check.sh`, `tools/check-protected.sh`, no UTF-8 BOM, LF line endings. Live re-run held by the 16:54 memory STOP.

## Not run here

- Linux side (Windows-only scripts and docs).
- Live re-run of the local review-fix commits (held by the 16:54 memory STOP).
