# Windows e2e twins: `remote-task.ps1`, `firehose.ps1`, `update-timing.ps1` (2026-12-27)

Branch: `windows/2026-12-27-e2e-twins` (base `origin/main` `6ac00514`).

## Purpose

Add Windows counterparts for the three non-key-sending Linux e2e scripts selected from the e2e coverage triage:

- `scripts/e2e/windows/remote-task.ps1` (`6f2a9651`, review hardening `e2a9d21c`) — twin of `scripts/e2e/remote-task.sh` (stage R7).
- `scripts/e2e/windows/firehose.ps1` (`353a71d3`) — twin of `scripts/e2e/firehose.sh`.
- `scripts/e2e/windows/update-timing.ps1` (`cd9a7381`) — twin of `scripts/e2e/update-timing.sh`.

All three run with `HAETTY_E2E_QUIET=1` on a separate desktop (`Start-Quiet`), send no keyboard or pointer input to the desktop in use, keep state and config folders inside `HAETTY_TEST_TMP`, and document their usage in `docs/code/scripts-e2e-windows.md`.

## Verification

- `remote-task.ps1` against release `haetty.exe` + `haetty-headless.exe` (`6ac00514`):
  - Initial (`6f2a9651`): 39 passed, 0 failed across two consecutive runs.
  - Hardened (`e2a9d21c`, adding `t2 running` and `sshd` listener restart assertions, case-sensitive `-cmatch` + non-empty recorded-args check, and 600 s wrapper timeout): **41 passed, 0 failed**, 0 leftover sshd/gui/daemon processes.
- `firehose.ps1` against release `haetty.exe` (`6ac00514`): **6 passed, 0 failed** across two consecutive runs (run 1: idle avg 103 ms max 113 ms, firehose avg 115 ms max 137 ms; run 2: idle avg 102 ms max 110 ms, firehose avg 114 ms max 127 ms).
- `update-timing.ps1` against `--features update-test` release `haetty.exe` (`6ac00514`): **8 passed, 0 failed** across two consecutive runs (run 1: off median start 379 ms / draw 141 us p95 1297 us / 0 check lines vs hanging 365 ms / 137 us p95 1283 us / 1 check line; run 2: off 472 ms / 156 us / 0 lines vs hanging 476 ms / 156 us / 1 line), plus `SKIP` exit 0 when invoked without `-Exe`/`-From`, and real install folder + Start menu shortcut unchanged.
- Policy & hygiene checks on branch tip: `tools/check-test-env.ps1` (0 findings), `tools/check-e2e-counters.ps1` (0 findings), `tools/check-docs.py` (0 problems), `tools/check-comments.sh` (0 comments), `tools/stage/msg-check.sh`, `tools/check-protected.sh`, no UTF-8 BOM, LF line endings.

## Not run here

- Linux side (test scripts are Windows-only; docs only on Linux).
- `windows.ps1` and `panes.ps1` (key-sending twins, handled separately on `windows/2026-12-27-e2e-twins-keys`).
