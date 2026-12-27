# Windows e2e twins: `remote-task.ps1`, `firehose.ps1`, `update-timing.ps1` (2026-12-27)

Branch: `windows/2026-12-27-e2e-twins` (base `origin/main` `6ac00514`, tip `b8c1fdb0`), plus follow-up branch `windows/2026-12-27-e2e-twins-followup`.

## Purpose

Add Windows counterparts for the three non-key-sending Linux e2e scripts selected from the e2e coverage triage:

- `scripts/e2e/windows/remote-task.ps1` (`6f2a9651`, review hardening `e2a9d21c`) — twin of `scripts/e2e/remote-task.sh` (stage R7).
- `scripts/e2e/windows/firehose.ps1` (`353a71d3`, throughput & flow hardening `b8c1fdb0`, follow-up `$W\bin\` copy, handle-based cleanup, 120 s cap, and `>= 1 MB` assertion `0c4a3e22`) — twin of `scripts/e2e/firehose.sh`.
- `scripts/e2e/windows/update-timing.ps1` (`cd9a7381`, listener lifecycle fix `5ebc87d8`, `$W\bin\` copy & mode comparison `1ceee770`) — twin of `scripts/e2e/update-timing.sh`.

All three run with `HAETTY_E2E_QUIET=1` on a separate desktop (`Start-Quiet`), send no keyboard or pointer input to the desktop in use, keep state and config folders inside `HAETTY_TEST_TMP`, and document their usage in `docs/code/scripts-e2e-windows.md`.

## Verification

- `remote-task.ps1` against release `haetty.exe` + `haetty-headless.exe` (`6ac00514`):
  - Initial (`6f2a9651`): 39 passed, 0 failed across two consecutive runs.
  - Hardened (`e2a9d21c`, adding `t2 running` and `sshd` listener restart assertions, case-sensitive `-cmatch` + non-empty recorded-args check, and 600 s wrapper timeout): **41 passed, 0 failed**, 0 leftover sshd/gui/daemon processes.
- `firehose.ps1`:
  - Against release `haetty.exe` (`6ac00514`):
    - Initial (`353a71d3`): 6 passed, 0 failed across two consecutive runs.
    - Hardened (`b8c1fdb0`, 4608-byte batches + background stop watcher + 64 KB flow proof): **6 passed, 0 failed** across two consecutive runs (33.74 and 43.73 MB/s sustained throughput, 262–287 MB written), independent review "may be merged".
  - Follow-up (`0c4a3e22`: `$W\bin\` copy, handle-based teardown, 120 s `flood.exe` lifetime cap, stale trigger cleanup, and `>= 1 MB` end-output check):
    - Against fixed plain `main` `scratch\rdt\bin-efac9f6\haetty.exe` (`efac9f67`): **7 passed, 0 failed** (idle avg 157 ms max 680 ms 20/20, firehose avg 146 ms max 182 ms 20/20, 338.73 MB in 6275 ms, 53.98 MB/s, 0 leftovers).
    - Against fixed `scratch\rdt\bin-d811edd\haetty.exe` (`d811edd0`): **7 passed, 0 failed** (idle avg 122 ms max 149 ms 20/20, firehose avg 151 ms max 166 ms 20/20, 352.45 MB in 6349 ms, 55.51 MB/s, 0 leftovers).
- `update-timing.ps1` against `--features update-test` release `haetty.exe` (`6ac00514`):
  - Initial (`cd9a7381`): 8 passed, 0 failed across two consecutive runs.
  - Hardened (`5ebc87d8` + `1ceee770`, keeping dual IPv4/IPv6 hanging listener alive across iterations with `5/5` held connections, dead-listener negative control failing 2 checks with exit 2, `$W\bin\` exe copy, `hanging` vs `off` start-median comparison, and leftover check): **9 passed, 0 failed** across two consecutive runs, independent review "may be merged", plus `SKIP` exit 0 without `-Exe`/`-From`, and real install folder + Start menu shortcut unchanged.
- Policy & hygiene checks on branch tip: `tools/check-test-env.ps1` (0 findings), `tools/check-e2e-counters.ps1` (0 findings), `tools/check-docs.py` (0 problems), `tools/check-comments.sh` (0 comments), `tools/stage/msg-check.sh`, `tools/check-protected.sh`, no UTF-8 BOM, LF line endings.

## Not run here

- Linux side (test scripts are Windows-only; docs only on Linux).
- `windows.ps1` and `panes.ps1` (key-sending twins, handled separately on `windows/2026-12-27-e2e-twins-keys`).
