# 2026-12-27: D1 Windows verification (`tests/mcp.rs` task tests and `Role::Task` on named pipes)

Windows verification and porting of the non-window D1 items from [2026-12-16-d1.md](2026-12-16-d1.md) (`docs/HANDOFF.md` PW line: `tests/mcp.rs task tests (unix only)` and `Role::Task` on Windows named pipes), branched from `origin/main` (`bec3449`).

North star: the person's own machine, making sure external `task_new` MCP calls work on Windows and that `Role::Task` stays strictly limited to creating held sessions with the daemon's own environment over Windows named pipes.

## Windows defect uncovered and fixed

Porting `crates/haetty-gui/tests/mcp.rs` `mod tasks` to Windows uncovered a defect that caused every `task_new` call to fail on Windows (7 of 14 `tests/mcp.rs` tests failed before the fix):

- `crates/haetty-gui/src/mcptask.rs` (`canonical`): returned `std::fs::canonicalize(p).ok()` directly. On Windows that yields a verbatim `\\?\` path (`\\?\C:\...`). `listed()` returned that verbatim path and `task_new()` passed it into `tasks::create_by()`, which invoked `git worktree add` with `\\?\C:\...\repo-tasks\t1-...`. Git for Windows rejected the verbatim path on every call with:
  `git worktree: fatal: could not create leading directories of '//?/C:/.../.git': Invalid argument`.
- Fix: `canonical()` now strips the verbatim prefix via `haetty_cc::winpath::plain_path(&p)` after `std::fs::canonicalize(p)`.
- Added unit test `mcptask::tests::listed_returns_a_plain_path_without_the_windows_verbatim_prefix` and asserted `!worktree.starts_with(r"\\?\")` in `tests/mcp.rs`.

## Changes

- `crates/haetty-gui/src/mcptask.rs`: strip Windows `\\?\` prefix in `canonical()` with `haetty_cc::winpath::plain_path`, plus unit test.
- `crates/haetty-gui/tests/mcp.rs`:
  - Removed `#[cfg(unix)]` from `mod tasks` so all 11 existing task tests run on Windows as well as Unix.
  - Made `git()` and `Server::start_with()` use `GIT_CONFIG_GLOBAL=NUL` on Windows (`"/dev/null"` on Unix), stripped `\\?\` in `repo()`, JSON-escaped `repo` in `brief_args()` (`{:?}` per `tools/check-test-portability.py`), quoted `worker-command`, provided a Windows `fake_claude()` via `haetty_testkit::fake::named` (`bin\claude.exe`), and dropped `Server` and `TestDaemon` before `haetty_testkit::remove_dir_all`.
  - Added `tasks::a_task_connection_only_creates_held_sessions_with_the_daemons_environment`, verifying over the transport (Windows named pipe / Unix socket) that `TaskClient::create_held` creates a `Held` session (`pid == None`), that `Role::Task` receives `DaemonMsg::Denied` mentioning `as Task` for `ListSessions`, `GetHealth`, `Create`, `StartHeld`, `Write`, `Paste`, `Close`, `SetObservable`, `GetScreen`, `ReadEvents`, `Attach`, `Query`, and `SendMessage`, and that starting the held session from `Role::Control` runs with the daemon's environment rather than client-supplied `spec.env`.

No files in `tools/protected-paths` and no reference frames under `crates/haetty-gui/tests/reference/` were modified.

## Environment and commands run

- Machine: KDH02 (Windows), `1.99.1-x86_64-pc-windows-msvc` with linker from `1.99.1-x86_64-pc-windows-gnu`, Zig `0.15.2`, `CARGO_TARGET_DIR=haetty-pw\target-d1`, `HAETTY_TEST_TMP=C:\Users\Public\haetty-test-d1`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=2`, `BelowNormal` priority, run via `tools\heavy.ps1 -Label d1-mcp-verify` under `Enter-HaettyTestEnv`.
- Build: `cargo test --no-run --target x86_64-pc-windows-gnu -p haetty-gui --bin haetty --test mcp --test observe`: **PASS**.
- `tests/mcp.rs` (`--nocapture`): **14 passed, 0 failed, 0 ignored** (22.71 s; all 11 ported `tasks::*` tests, new `Role::Task` named-pipe test, `every_tool_reads_only_observable_sessions`, and `install_shows_claude_codes_command_and_runs_it_after_enter_on_windows`).
- `tests/observe.rs` (`--nocapture`): **4 passed, 0 failed, 0 ignored** (9.13 s; includes `a_task_connection_lists_nothing_and_an_observer_creates_and_starts_nothing`).
- `haetty-gui` unit tests (`mcptask:: tasks:: --nocapture`): **15 passed, 0 failed, 0 ignored** (2.01 s).
- `cargo clippy --all-targets --target x86_64-pc-windows-gnu -p haetty-gui -- -D warnings`: **PASS** (0 warnings).
- `cargo clippy --tests --no-default-features --target x86_64-unknown-linux-gnu -p haetty-gui -- -D warnings` (`Enter-HaettyLinuxCheckEnv`): **PASS** (0 warnings).
- `cargo fmt --all -- --check`: **PASS**.
- Policy checks: `python tools/check-test-portability.py`, `python tools/check-docs.py`, and `tools/hooks/pre-commit` (`check-comments`, `check-protected`, `check-test-portability`, `check-docs`): **PASS**.

## Not verified

- Windowed E2E (`held.sh` Windows twin / live desktop click on a held worker row): no window was opened while the desktop is in use.
- Running `tests/mcp.rs` natively on Linux (only Linux cross-check `cargo clippy --tests --no-default-features --target x86_64-unknown-linux-gnu` was run from Windows).

## Linux check and merge (2026-12-27)

The person approved the merge if the Linux tests pass. The branch's base was `bec3449`; it was cherry-picked onto
`9b7a872` (MW1) without conflict as `acd11a9`. Gate 19 steps, 0 failed; `check-range --tip-only` 1 commit, 0 failing;
`cargo test -p haetty-gui --test mcp` on Linux: 14 passed. run-all with the other kramers sessions quiet, 11:48 to
12:34: 47 scripts, 0 failures, leftovers 3 passed (load 6.9 falling at the start, the CPU then only the run's own
release build). `git merge --ff-only` to `acd11a9`.
