# 2026-12-27: Fix updater detached spawn stdio inheritance on Windows (`windows/2026-12-27-updater-stdio`)

Investigation and fix for detached GUI spawns in `crates/haetty-gui/src/updater.rs` on `origin/main` (`9b7a872`).

## Findings

1. On `main` (`9b7a872`), `start_running_again` (`e7fd253`, not yet in `main`) is absent, while three detached spawns in `crates/haetty-gui/src/updater.rs` lacked `Stdio::null()`: Windows `relaunch` (`:309`), versioned rollback (`:368`), and single-executable rollback (`:376`). Only the normal restart (`:338`) called `Stdio::null()`.
2. **Real Windows defect reproduced**:
   - Running `updater::restart_after_close` on unmodified `9b7a872` (versioned form rolling back from a crashing fake `0.90.1` to a 4 s fake `0.90.0`, inside a helper child with piped `stdout`/`stderr`) kept both parent pipes open for **4037 ms** after the parent exited, until the rolled-back child ended.
   - Adding `Stdio::null()` alone was **not sufficient on Windows**: the same reproduction still held both pipes open for **4035 ms**, because Rust's Windows `Command::spawn` opens `NUL` with `bInheritHandles = TRUE` without an attribute handle list, so every parent handle still carrying `HANDLE_FLAG_INHERIT` (the parent's own `stdout`/`stderr` pipes) is inherited by the child anyway. This meant even the normal restart at `:338` leaked parent pipes on Windows.
   - Console window flash: release `haetty.exe` uses the Windows GUI subsystem (`windows_subsystem = "windows"`), so detached spawns do not open a console window.
3. Calling `haetty_proto::client::keep_standard_handles()` (clearing `HANDLE_FLAG_INHERIT` on `STD_INPUT_HANDLE`, `STD_OUTPUT_HANDLE`, `STD_ERROR_HANDLE`, the same helper already used by `haetty-proto::client::start_daemon` and `haetty-gui::coord::start_window`) alongside `Stdio::null()` resolves the pipe leak completely.

## Fix

- `crates/haetty-gui/src/updater.rs`:
  - Updated `Detach::process_group_if_unix` to set `stdin`/`stdout`/`stderr` to `Stdio::null()` and call `#[cfg(windows)] haetty_proto::client::keep_standard_handles()` (in addition to `process_group(0)` on Unix).
  - Kept the method name `process_group_if_unix` so `e7fd253`'s `start_running_again` (`Command::new(&exe).process_group_if_unix().spawn()`) picks up the fix automatically with no merge conflict.
  - Applied `.process_group_if_unix()` to Windows `relaunch` (`:309`) and unified the normal restart (`:338`) onto the same helper alongside both rollback spawns (`:368`, `:376`).
  - Added regression test `updater::tests::rollback_spawn_does_not_inherit_parent_stdio_pipes` verifying that parent `stdout` and `stderr` pipes reach EOF within 1 s of parent exit while the rolled-back child stays running for 4 s.

No files in `tools/protected-paths` (`tools/install-stable.*`, etc.) were modified.

## Verification

- Machine: KDH02 (Windows), `1.99.1-x86_64-pc-windows-msvc` / `x86_64-pc-windows-gnu`, `target-d1`, `CARGO_INCREMENTAL=0`, `tools/heavy.ps1`, `Enter-HaettyTestEnv`.
- Before fix (`9b7a872`): `rollback_spawn_does_not_inherit_parent_stdio_pipes` **FAILED** (`stdout 4037 ms, stderr 4037 ms`).
- With `Stdio::null()` only: `rollback_spawn_does_not_inherit_parent_stdio_pipes` **FAILED** (`stdout 4035 ms, stderr 4035 ms`).
- With `Stdio::null()` + `keep_standard_handles()`: `updater::tests::` **5 passed, 0 failed** (6.19 s).
- `cargo clippy --all-targets --target x86_64-pc-windows-gnu -p haetty-gui -- -D warnings`: **PASS** (0 warnings).
- `cargo clippy --tests --no-default-features --target x86_64-unknown-linux-gnu -p haetty-gui -- -D warnings`: **PASS** (0 warnings; native Linux tests not run here).
- `cargo fmt --all -- --check`, `tools/check-comments.sh`, `tools/check-test-portability.py`, `tools/check-docs.py`, `tools/check-protected.sh`, `tools/stage/msg-check.sh`: **all PASS**.
