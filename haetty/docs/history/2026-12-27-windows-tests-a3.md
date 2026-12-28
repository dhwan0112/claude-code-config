# 2026-12-27: Windows test triage and ports (`windows/2026-12-27-tests-a3`)

Branch `windows/2026-12-27-tests-a3`, cut from `main` `6ac00514`, completes the remaining `#[cfg(unix)]` triage and
test-only ports across `crates/haetty-gui/tests/` (16 files not held by other branches) and the four smaller crates
(`haetty-proto`, `haetty-testkit`, `crates/haetty-cc/tests`, `crates/haetty-core/tests`), without changing any product
code or touching any file in `tools/protected-paths`.

## Commits on this branch

1. `45c0051c` — `crates/haetty-gui/tests/proxy.rs`: asserts the Windows owner-only DACL via `icacls` (one non-inherited
   full-control entry, matching `tests/ide.rs`) on the merged settings file in
   `merges_the_users_settings_and_execs_the_real_claude` (`4 passed, 0 failed`).
2. `55fd599a` — `crates/haetty-gui/tests/observe.rs`: records console keys to the capture file in Windows `marked()` so
   `observe_only_interface` verifies on Windows as well as Unix that denied `Role::Observe` `Paste` and `Write`
   messages never reach the session's program (`4 passed, 0 failed`).
3. `75941b65` — `crates/haetty-gui/tests/mcp.rs`: records console keys in Windows `marked()`, checks on Windows that
   the `processes` tool emits executable names (`powershell.exe`) without script arguments, and runs the empty-input
   assertions for sessions A and B after the tool and 1500-round fuzz runs on all platforms (`14 passed, 0 failed`).
4. `944925e4` — `crates/haetty-core/tests/session.rs`: runs both `answers_startup_queries` and
   `encodes_keys_mouse_paste_focus` on Windows through the embedded OpenConsole 1.25 host (`conpty_sideload = false`)
   using raw `ENABLE_VIRTUAL_TERMINAL_INPUT` and `ENABLE_VIRTUAL_TERMINAL_PROCESSING` console handles, so all 15 tests
   in `crates/haetty-core/tests/session.rs` now run on Windows (`15 passed, 0 failed`).

## Triage of remaining items (unchanged on this branch)

### `crates/haetty-gui/tests/`

- `cmdline.rs`, `migrate.rs`, `instances.rs`, `permission.rs`, `common/mod.rs`, `daemoncrash.rs`, `ide.rs`,
  `messages.rs`, `orchestrator.rs`, `remote_queries.rs`, `threads.rs`: 100% of `#[test]` functions already run on
  Windows; remaining `#[cfg(unix)]` marks are either paired with `#[cfg(windows)]` helpers/twins (`endpoint`, `alive`,
  `threads`, `children`, `assert_private`, `a_claude_started_through_the_proxy_gets_the_same_mark_and_hold`, fake
  binaries) or Unix-by-nature environment/permission setup (`XDG_RUNTIME_DIR`, `0o700` Unix socket parent directories).
- `bridge.rs`: 9 of 10 tests already run on Windows with paired `#[cfg(windows)]` helpers; the one Unix-only test,
  `through_an_isolated_sshd_the_bridge_serves_a_second_instance` (`:1025`), spawns a local `/usr/sbin/sshd` fixture
  with `0o700` socket/key directories and a Unix symlink `$HOME/.local/bin/haetty`.
- `shell.rs`: `bash_keeps_the_proxy_first_and_the_exit_status` already runs on Windows via Git Bash;
  `zsh_keeps_the_proxy_first_after_the_person_s_startup_files` (`:228`) tests Zsh `ZDOTDIR`/`.zshenv`/`.zshrc` startup
  integration, which is Unix-only.

### `haetty-proto`, `haetty-testkit`, `crates/haetty-cc/tests`, `crates/haetty-core/tests`

- `crates/haetty-proto`: all tests in `client.rs` and `transport.rs`, and all `below`/`below_folder` tests in
  `paths.rs`, already run on Windows; `paths::tests::private_dir_is_created_0700_and_checked` (`:354`) tests
  `#[cfg(unix)] pub fn ensure_private_dir` (`0o700` mode bits and Unix symlink refusal).
- `crates/haetty-testkit`: helper marks only (`executable_script` paired with `pub mod fake`, `kill -9` paired with
  `taskkill`, `sh -c` paired with PowerShell); unit tests already run on Windows.
- `crates/haetty-cc/tests/gitview_cases.rs`: test runs on Windows; `names_windows_forbids` (`:43`, filenames containing
  `\t` and `"`) exercises characters forbidden by Win32/NTFS.
- `crates/haetty-core/tests/session.rs`: all tests now run on Windows (`osc_7501_is_answered_and_reported_only_when_turned_on`
  has its dedicated Windows twin `osc_7501_through_the_embedded_console_host_is_answered_and_reported_only_when_turned_on`
  at `:113`).

## Verification

- Windows (`x86_64-pc-windows-gnu`, `tools/heavy.ps1`, `Enter-HaettyTestEnv`):
  - `cargo test -p haetty-gui --test proxy`: 4 passed, 0 failed.
  - `cargo test -p haetty-gui --test observe`: 4 passed, 0 failed.
  - `cargo test -p haetty-gui --test mcp`: 14 passed, 0 failed.
  - `cargo test -p haetty-core --test session`: 15 passed, 0 failed (two consecutive runs).
  - `cargo clippy -p haetty-gui -p haetty-core --all-targets --target x86_64-pc-windows-gnu -- -D warnings`: clean.
- Linux cross-check from Windows (`Enter-HaettyLinuxCheckEnv`):
  - `cargo clippy --no-default-features -p haetty-gui -p haetty-core --tests --target x86_64-unknown-linux-gnu -- -D warnings`:
    clean. Native Linux test execution was not run from Windows.
- Policy checks on every commit: `cargo fmt --all -- --check`, `tools/check-comments.sh`,
  `tools/check-protected.sh` (0 protected files), `tools/check-test-portability.py` (0 found), `tools/check-docs.py`
  (0 problems), `tools/stage/msg-check.sh`, 0 UTF-8 BOM, LF line endings.

## After the independent read

The read of `05c0a67e` broke the guarded code in a throwaway checkout, and each new check failed on its own assertion.
It asked for one fix and named one older weakness; the reader wrote both:

- `4adbd5b6`: the two waits in `session.rs` that had grown for Unix too are 20 s and 10 s there again, 30 s on Windows only.
- `41136c9f`: the empty-input checks in `observe.rs` and `mcp.rs` first wait until both programs have opened their input
  files; before, a program that never started passed them. This also applies on Unix.

Windows, three runs: session 15, mcp 14, observe 4, proxy 4, all passed; clippy of both crates with all targets clean,
also for Linux from Windows. Not run here: Linux tests.
