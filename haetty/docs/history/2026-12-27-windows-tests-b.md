# 2026-12-27: Windows port of `haetty-gui` integration tests (`windows/2026-12-27-tests-b`)

Windows integration test ports in `crates/haetty-gui/tests/` on `origin/main` (`9b7a872`), enabling the portable tests that were gated out on Windows using fakes only (no real tailscale, no real ssh host, no real device, no window on the desktop in use).

## Ported on this branch

- `crates/haetty-gui/tests/merge.rs` (`9722076`): removed `#![cfg(unix)]`, built the fake merge-gate command with `haetty_testkit::fake::named` on Windows, isolated git with `GIT_CONFIG_GLOBAL=NUL`, used a named-pipe `HAETTY_SOCKET`, canonicalized both sides for the working-directory check, and accepted Windows `exit code: 3` wording. All 6 tests run and pass on Windows.
- `crates/haetty-gui/tests/procs.rs` (`709a355`): changed `#![cfg(target_os = "linux")]` to `#![cfg(any(target_os = "linux", windows))]`, spawned `cmd.exe /d /c "ping 127.0.0.1 -n 7<tag>2 >nul"` for tagged Job-object children on Windows, and ran all 5 tests on Windows (session-scoped listing and isolation, Control/Observe/bridge command-line hiding, all `EndProcess` refusals, ending a plain child with `EndSignal::Kill` / `result=kill`, and `haetty ps` CLI output).
- `crates/haetty-gui/tests/tailnet_setup.rs` (`4ae58ad`): kept the three `systemd` user-unit tests under `#[cfg(unix)]` and added `tailnet_setup_refuses_on_windows_with_exit_2` under `#[cfg(windows)]` verifying exit code 2, the `"not on Windows yet"` message, and no writes to the config directory.
- `crates/haetty-gui/tests/completions.rs` (`590b125`): removed `#[cfg(unix)]` from `bash_completes`, using `haetty_testkit::fake::git_bash()` (skipping cleanly if absent) with LF normalization and POSIX path conversion, and separated `run_dir` names (`completions-bash`, `completions-ps`) so parallel execution with `powershell_completes` does not delete the other test's folder.

## What stays unix-only and why

- `crates/haetty-gui/tests/tailnet.rs`: the tailnet listener is not implemented on Windows (`haetty-daemon/src/tailnet/localapi.rs` returns `ApiError::Unsupported`), and the tests bind a fake `UnixListener` and spoof `127.0.0.x` source addresses via `libc::sockaddr_in`.
- `crates/haetty-gui/tests/tailnet_setup.rs` (3 `#[cfg(unix)]` tests): cover `systemd` user service files and `systemctl --user` / `loginctl`.
- `crates/haetty-gui/tests/procs.rs` (`#[cfg(target_os = "linux")]` sub-checks): `setsid` escape-marker (`left: true`) and `SIGTERM`-trap escalation (`Term` then `Kill`) are Linux `/proc` + POSIX signal semantics; Windows uses Job objects and `TerminateProcess` (`EndSignal::Kill`).
- `crates/haetty-gui/tests/shell.rs` (`zsh_keeps_the_proxy_first_after_the_person_s_startup_files`): `zsh` is unix by nature; `bash` in `shell.rs` already runs on Windows via Git Bash.
- `crates/haetty-gui/tests/bridge.rs` (`through_an_isolated_sshd_the_bridge_serves_a_second_instance`): uses `/usr/sbin/sshd`; Windows already has its twin `through_the_test_sshd_on_windows` plus 6 cross-platform tests.
- `crates/haetty-gui/tests/permission.rs` (`a_claude_started_through_the_proxy_gets_the_same_mark_and_hold`): already paired with a `#[cfg(windows)]` twin of the same name plus 8 cross-platform tests.
- Already cross-platform on `9b7a872` (0 `#[cfg(unix)] #[test]` functions): `ide.rs`, `proxy.rs`, `migrate.rs`, `observe.rs`, `messages.rs`, `instances.rs`, `daemoncrash.rs`, `orchestrator.rs`, `threads.rs`, `remote_git.rs`, `remote_queries.rs`, `cmdline.rs`.

No product code, no files in `tools/protected-paths`, and no reference frames were modified.

## Verification on Windows

- Machine: KDH02 (Windows), `1.99.1-x86_64-pc-windows-msvc` with linker from `1.99.1-x86_64-pc-windows-gnu`, Zig `0.15.2`, `CARGO_TARGET_DIR=haetty-pw\target-d1`, `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=2`, `BelowNormal` priority via `tools/heavy.ps1` under `Enter-HaettyTestEnv` (`haetty-headless` built first).
- `tests/merge.rs`: **6 passed, 0 failed** (19.96 s).
- `tests/procs.rs`: **5 passed, 0 failed** (20.45 s).
- `tests/tailnet_setup.rs`: **1 passed, 0 failed** (2.06 s).
- `tests/completions.rs`: **2 passed, 0 failed** (18.35 s, both `bash_completes` via Git Bash and `powershell_completes`).
- `cargo clippy --all-targets --target x86_64-pc-windows-gnu -p haetty-gui -- -D warnings`: **PASS** (0 warnings).
- `cargo clippy --tests --no-default-features --target x86_64-unknown-linux-gnu -p haetty-gui -- -D warnings` (`Enter-HaettyLinuxCheckEnv`): **PASS** (0 warnings).
- `cargo fmt --all -- --check`, `tools/check-comments.sh`, `tools/check-test-portability.py`, `tools/check-docs.py`, `tools/check-protected.sh`, and `tools/stage/msg-check.sh`: **all PASS**.

## Not verified

- Running the modified test binaries natively on Linux (only Linux cross-check `cargo clippy --tests --no-default-features --target x86_64-unknown-linux-gnu` was run from Windows).

## After the independent read: three assertions that could match by chance

The independent read of `5688405` found that `tests/procs.rs` looked for bare numbers in text that also holds
times, process ids and session ids, so the result did not depend on the command line alone. A later commit on this
branch, by another session than the tests' author and than the reviewer, changes the three places (test code only):

- `end_process_is_the_person_s_alone_…`: `!log.contains("752")` over the event log failed when a time stamp, a pid or
  a session id happened to hold `752` (the reviewer's estimate: about 4.8 % of runs), on Linux as well, where the line
  is not behind a `cfg`. It is `!log.contains("-n 75")` now: the argument of the Windows fake (`ping 127.0.0.1 -n
  752`), which no number field can form. A leaked Linux command line is still caught by `sleep 75` and `sh -c`
  beside it.
- `haetty_ps_prints_…`, Windows: `out.contains("702") && !out.contains("762")` is `-n 702` and `-n 762` now (the
  second could fail on a pid holding `762`, the first could pass on one holding `702`); the `--json` check's `762`
  is `-n 762`, so it passes only on the command line.
- Checked on the Windows PC: `cargo test --target x86_64-pc-windows-gnu -p haetty-gui --test procs`, 5 passed, three
  runs (17.9 to 21.7 s). With a temporary change that makes the daemon write the ended process's command line into
  its `process_end` event, `end_process_is_the_person_s_alone_…` fails on that assertion, 2 of 2; the event log of
  that run also shows a time stamp holding `762` by chance. The temporary change is not in the tree.
- Not run: Linux. The Linux-only assertions (`sleep 701`, `sleep 702`, `sleep 76`, `"command":"sleep 761"`) name the
  program with its argument and were left as they are.
