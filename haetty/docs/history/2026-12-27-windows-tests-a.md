# 2026-12-27: Windows test triage and ports (`windows/2026-12-27-tests-a2`)

Branch `windows/2026-12-27-tests-a2`, cut from `main` `6ac00514` (`acd11a92`), triages every `#[cfg(unix)]` and
`#[cfg(target_os = "linux")]` test across the eight assigned integration test files (`haetty-daemon/tests/`,
`haetty-update/tests/update.rs`, `haetty-cc/tests/gitview_cases.rs`) and the library unit tests in `src/` of
`haetty-daemon`, `haetty-cc` and `haetty-core`, porting every unprotected check that can run on Windows with fakes or
unprivileged OS primitives.

## Commits on this branch

1. `c330a2b7` — `crates/haetty-daemon/tests/gitq.rs`: adds `link_dir` using NTFS directory junctions
   (`cmd /c mklink /J`, which needs neither Developer Mode nor elevation and resolves identically through
   `std::fs::canonicalize`) so `.git/link-out -> unlisted` refusal and `alias -> listed` resolution run on Windows as
   well as Unix (`7 passed, 0 failed`).
2. `fd0c4c7e` — `crates/haetty-daemon/tests/held.rs`: switches
   `a_task_connections_environment_never_reaches_the_worker` from `["-c", "env > ..."]` to `haetty_testkit`'s
   `shell(os(...))` writing to `env.tmp` and renaming into place (`4 passed, 0 failed`).
3. `b0e73787` — `crates/haetty-cc/src/gitview.rs`: adds a compiled `hook.exe` via `haetty_testkit::fake::named` on
   Windows for `the_tree_view_never_runs_the_repositorys_fsmonitor_program` (`gitview::` `6 passed, 0 failed`).
4. `42b5fea5` — `crates/haetty-daemon/src/gitq.rs`: enables both the directory link-escape/alias assertions in
   `the_path_rule_lists_one_answer_for_everything_that_is_not_a_listed_repository` (via `mklink /J`, unlinking the
   two junctions before `remove_dir_all`) and `status_changes_and_tree_never_run_the_repositorys_fsmonitor_program`
   (via `haetty_testkit::fake::named` `hook.exe`; `gitq::` `16 passed, 0 failed`).

## Triage of remaining items (unchanged on this branch)

### Integration tests (`tests/`)

- `crates/haetty-daemon/tests/daemon.rs`: 16 of 18 tests already run on Windows.
  `a_socket_of_its_own_gives_its_own_run_dir` (`:512`) is Unix `.sock` parent-directory behaviour paired with
  `#[cfg(windows)]` `a_pipe_keeps_the_shared_run_dir` (`:522`).
  `the_proxys_claude_arguments_come_from_report_only_and_reach_the_claude_state` (`:744`) already has an identical-name
  `#[cfg(windows)]` twin at `crates/haetty-gui/tests/proxy.rs:232` using `common::proxy_layout`, because on Windows
  `proxy_folder` requires `haetty-headless.exe` beside `product::exe_path()`.
- `crates/haetty-daemon/tests/ipcfuzz.rs` (1 test), `queries.rs` (1 test), `relay.rs` (15 tests): 0 Unix-only tests;
  all already run on Windows with paired `#[cfg(windows)]` helpers.
- `crates/haetty-update/tests/update.rs` (5 tests): all 5 `#[test]` functions already run on Windows; the `#[cfg(unix)]`
  `/dev/full` sub-block in `a_full_disk_or_a_read_only_folder_installs_nothing` (`:340`) tests the Unix `/dev/full`
  character device, while the read-only folder half runs on Windows via `icacls`.
- `crates/haetty-cc/tests/gitview_cases.rs` (1 test): runs on Windows (`1 passed, 0 failed`); `names_windows_forbids`
  (`tab\there.txt`, `quote"d.txt`) tests filenames that NTFS/Win32 forbids at the filesystem level.

### Library unit tests (`src/`)

- `crates/haetty-core/src/`: 0 Unix-only unit tests; all 11 unit tests (`encode.rs`, `ghostty.rs`, `osc.rs`,
  `theme.rs`) already run on Windows.
- `crates/haetty-cc/src/state.rs:520` (`a_resumed_session_shows_the_report_its_transcript_has`): `state.rs` is in
  `tools/protected-paths`, so its test change is handled on its own approved branch (`windows/2026-12-27-state-test`)
  rather than here.
- `crates/haetty-daemon/src/gitq.rs:726` (`a_repository_whose_path_is_not_utf8_is_not_a_listed_repository`): Unix by
  nature (`OsStrExt::from_bytes(b"w\xffd")`; NTFS paths are UTF-16).
- `crates/haetty-daemon/src/health.rs:176` (`linux_counts_follow_the_process`): Linux by nature (`/proc/self/status`
  and `/proc/self/fd`).
- `crates/haetty-daemon/src/procs.rs` (`:248,:258,:265` in `#[cfg(target_os = "linux")] mod sys`, plus
  `:497,:514,:531,:552`): Linux by nature (`/proc/<pid>/stat` parsing and `'Z'` zombie state, `/proc` PPID walk without
  a registered `haetty_pty` Job handle, `setsid` marker scan, `SIGTERM` trap and `pidfd_send_signal`; Windows Job-object
  listing, validation and termination are covered by `tests/procs_windows.rs` and `tests/procs.rs`).
- `crates/haetty-daemon/src/tailnet/localapi.rs` (`:328,:344`): Unix by nature (`UnixListener` fake `tailscaled.sock`;
  Windows `localapi` returns `ApiError::Unsupported` until the Windows tailnet listener is built).

## Verification

- Windows (`x86_64-pc-windows-gnu`, `tools/heavy.ps1`, `Enter-HaettyTestEnv`):
  - `cargo test -p haetty-daemon --test gitq`: 7 passed, 0 failed.
  - `cargo test -p haetty-daemon --test held`: 4 passed, 0 failed.
  - `cargo test -p haetty-cc --lib -- gitview::`: 6 passed, 0 failed.
  - `cargo test -p haetty-daemon --lib -- gitq::`: 16 passed, 0 failed.
  - `cargo clippy -p haetty-cc -p haetty-daemon --all-targets --target x86_64-pc-windows-gnu -- -D warnings`: clean.
- Linux cross-check from Windows (`Enter-HaettyLinuxCheckEnv`):
  - `cargo clippy --no-default-features -p haetty-cc -p haetty-daemon --tests --target x86_64-unknown-linux-gnu -- -D warnings`:
    clean. Native Linux test execution was not run from Windows.
- Policy checks on every commit: `cargo fmt --all -- --check`, `tools/check-comments.sh`,
  `tools/check-protected.sh` (0 protected files), `tools/check-test-portability.py` (0 found), `tools/check-docs.py`
  (0 problems), `tools/stage/msg-check.sh`, 0 UTF-8 BOM.
