# 2026-12-27: Windows port of `tests/orch_queue.rs` on `haetty/orch` (`1f32db2`)

Windows integration test port of `crates/haetty-gui/tests/orch_queue.rs` on `origin/haetty/orch` (`1f32db2`), enabling all 9 end-to-end `orch = on` queue tests on Windows with fakes only (no real `claude`, no window on the desktop in use).

North star: the person's own machine, confirming that the orchestration queue (`orch = on`), concurrency limits, dependency order, permission-question wait without typed input, crash recovery, cancel/stop rollback, dead slot reclamation, and journal damage refusal work end to end on Windows.

## Verdict

- **No product defect uncovered in `orch` by `tests/orch_queue.rs` on Windows.** All 9 integration tests pass across 3 consecutive runs (27 of 27 passed, 0 failed), and all 37 `orchcli::` and `orchrun::` unit tests pass.
- **Unrelated test-only observation (not edited here):** in `cargo test -p haetty-orch`, 260 of 261 unit tests pass; 1 test (`store::tests::a_held_lock_refuses_a_second_holder_however_old_it_is_and_drop_frees_it`, `crates/haetty-orch/src/store.rs:1288`) calls `fs::read_to_string(d.join(LOCK))` while the exclusive lock is held, which fails on Windows mandatory byte-range locks with OS error 33 (`ERROR_LOCK_VIOLATION`). Production code does not read `LOCK`.

## Changes

- `crates/haetty-gui/tests/orch_queue.rs`:
  - Removed `#![cfg(unix)]` so all 9 integration tests run on Windows as well as Unix.
  - Added a Windows C# fake `bin\claude.exe` (`FAKE_CS`, compiled once per test run via `Add-Type` like `haetty-testkit::fake`) matching the Unix fake's hook protocol (`SessionStart`, `UserPromptSubmit`, `PermissionRequest`, `PostToolUse`, `Stop`, background tasks, `quick` exit, `HAETTY_ORCH_ITEM` logging) and raw-mode ConPTY stdin recording (`stdin-<name>`).
  - Added a Windows C# `kill-parent.exe` (`KILL_PARENT_CS`, `NtQueryInformationProcess`) and `cmd.exe /c exit 0` for `a_dead_slot_holder_is_reclaimed_by_the_next_slot_run_while_no_runner_runs`.
  - Isolated Windows environment variables (`USERPROFILE`, `APPDATA`, `LOCALAPPDATA`, `GIT_CONFIG_GLOBAL=NUL`), stripped the Windows verbatim `\\?\` prefix in `repo()` via `haetty_cc::winpath::plain_path`, quoted `worker-command`, and adapted the `post-checkout` hook script path for Git for Windows in `a_runner_killed_while_it_makes_a_task_comes_back_and_finishes_without_a_refusal`.

No product code, no files in `tools/protected-paths`, no `tasks.rs` lock code, and no reference frames under `crates/haetty-gui/tests/reference/` were modified.

## Environment and commands run

- Machine: KDH02 (Windows), `1.99.1-x86_64-pc-windows-msvc` with linker from `1.99.1-x86_64-pc-windows-gnu`, Zig `0.15.2`, `CARGO_TARGET_DIR=haetty-pw\target-d1`, `HAETTY_TEST_TMP=C:\Users\Public\haetty-test-orch-tests`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=2`, `BelowNormal` priority, run through `tools\heavy.ps1` (`orch-tests-win`, `orch-tests-verify`) under `Enter-HaettyTestEnv`.
- Build prerequisites:
  - `cargo build --target x86_64-pc-windows-gnu -p haetty-headless`: **PASS** (18.28 s).
  - `cargo test --no-run --target x86_64-pc-windows-gnu -p haetty-gui --bin haetty --test orch_queue`: **PASS** (1m 01s).
- `tests/orch_queue.rs` (all 9 tests, 3 consecutive full runs):
  - Run 1 (`--nocapture`): **9 passed, 0 failed, 0 ignored** (72.92 s).
  - Run 2: **9 passed, 0 failed, 0 ignored** (64.88 s).
  - Run 3: **9 passed, 0 failed, 0 ignored** (64.66 s).
- `haetty-gui` unit tests (`orchcli:: orchrun:: --nocapture`): **37 passed, 0 failed, 0 ignored** (1.38 s).
- `haetty-orch` unit tests (`cargo test --target x86_64-pc-windows-gnu -p haetty-orch`): **260 passed, 1 failed** (`store::tests::a_held_lock_refuses_a_second_holder_however_old_it_is_and_drop_frees_it`, OS error 33 on `store.rs:1288`, test-only).
- `cargo clippy --all-targets --target x86_64-pc-windows-gnu -p haetty-gui -- -D warnings`: **PASS** (0 warnings).
- `cargo clippy --tests --no-default-features --target x86_64-unknown-linux-gnu -p haetty-gui -- -D warnings` (`Enter-HaettyLinuxCheckEnv`): **PASS** (0 warnings).
- `cargo fmt --all -- --check`: **PASS** (after formatting the two wrapped lines in `tests/orch_queue.rs`).
- Policy checks: `python tools/check-test-portability.py`, `python tools/check-docs.py`, `tools/hooks/pre-commit.sh`, and `tools/stage/msg-check.sh`: **PASS**.

## Not verified

- Running `tests/orch_queue.rs` natively on Linux (only Linux cross-check `cargo clippy --tests --no-default-features --target x86_64-unknown-linux-gnu` was run from Windows).
- Any live desktop window or real `claude` execution.
