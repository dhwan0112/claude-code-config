# 2026-12-18: F, the timing tests stop failing under load

Item F of [2026-12-16-faster-candidate-check-proposal.md](2026-12-16-faster-candidate-check-proposal.md), the first item
of the person's Decision of 2026-12-16; [2026-12-18-fc.md](2026-12-18-fc.md) left it open. Tests and the testkit only: no
product code changed, no product race found that needed a fix.

## How it was measured

`load.sh` (scratch, not committed) starts N busy loops (`sh -c 'while :; do :; done'`, stopped by PID), then runs one test
binary R times, P at a time, from the crate's directory with the same `HAETTY_TEST_BIN`. "Before" is the test binary built
at `66af49d`, copied to a folder; "after" is the same load with the binary of this change. Load average reached 60 to 90
in the 16-loop rounds (the incident of 2026-12-16 was near 10), so a test that holds there holds under a gate and a
cargo build beside it.

| Test (binary) | Load, runs | Before | After |
|---|---|---|---|
| `session_survives_a_dead_client_and_reattaches_with_continuing_seq` (`daemon`) | 16 loops, 96 runs, 8 at once | **96 of 96 failed** ("output went on while detached: 18 after 6"; 17 to 20 lines instead of more than 20 in the 800 ms) | 0 of 96 |
| tailnet tests (`tailnet`, 15 tests) | 8 loops; 16 runs 4 at once, 32 runs 8, 96 runs 12 | 2 of 16, 0 of 32, 2 of 96 (4 of 144 runs) | 0 of 32, 2 of 96 (first version, see below), 0 of 144, 0 of 240 (final code, 12 at once) |
| `a_claude_code_tab_gets_an_editor_that_only_the_person_answers` (`ide`) | 16 loops, 48 runs, 8 at once | 1 of 48 ("the port is free again") | 0 of 48 |
| `permission_request_is_in_the_daemon_before_the_hook_exits` (`permission`) | same | 3 of 48 | 0 of 48 (not changed: noise) |
| `closed_sessions_leave_no_threads` (`threads`), health, friction, `messages`, `relay`, `held`, `observe`, `wait`, `procs`, `orchestrator`, `mcp`, `bridge` and the rest of the `daemon` binary | same | 0 | 0 |

## Per test or cluster

**The reattach test (the one that failed 96 of 96).** It slept 800 ms with no client and then required more than 20 new
lines from a program printing a line every 10 ms (+ fork of `sleep`). Under load the program printed 12 to 14. Now the
program also writes its counter to a file; the test waits (`wait_for`, 60 s) until the counter is 60 lines past the one
it saw, then reattaches and asserts the old 20. The point (output goes on while no client is attached, the sequence
continues) is unchanged; the speed of `sleep 0.01` is no longer part of it.

**`health_counts_the_hourly_line_and_the_idle_exit`.** A fixed 1600 ms before looking for the health line that counts the
session (the line comes every 700 ms): now `wait_until` for that line (30 s). The idle-exit half stays a time bound (the
daemon must not end before its 2 s idle time): the check "not finished 1 s after the last client left" now also passes
if the check itself ran late (`checked >= 1.9 s` and the daemon ended), which only a slow machine can cause. Not
reproduced before: 0 of 96 in either build; made independent of the sleep by construction.

**Tailnet tests' `free_port`.** bind port 0, drop, hand the number to the daemon (a separate process that binds it later)
cannot be closed by handing the listener over, because the code under test binds by itself from `tailnet-port`; port 0
is not accepted (the log line and the status line need the number). `reserve_port` now picks a port between 20000 and
31999 (below the kernel's own range, 32768 and up, which `bind(0)` and every outgoing connection use), and takes it by
holding a listener on `127.0.0.77:PORT` for the whole life of the rig; the daemon listens on `127.0.0.2:PORT`, so the two do
not clash, and every other run of the same tests that follows the same rule fails to take that port and tries the next.
The port is also tried on `127.0.0.2` first. Reproduced before: `a_socket_that_is_missing...` connected to another run's
daemon on the same number, `a_node_of_my_user...` saw "refused (unknown): whois failed" from the other run's probe, and
`report_is_refused...` and `a_node_that_is_not_in_the_allow_list...` got "cannot listen on 1 (AddrInUse)" for 20 s.
Two more races of the same tests were found and fixed (below).

**Tailnet: a refusal closed at once (test race, not a product race).** `every_kind_of_peer...` failed once at
`127.0.0.8` with "read: failed to fill whole buffer": the daemon admits four connections at a time and a refused
connection keeps its slot until the client's close is seen (`refuse` drains for up to 1 s). The test dials seven peers
in a row and does not wait for each slot; under load four were still held and the fifth was closed at once, as designed
(`the_daemon_stays_while_the_listener_is_set...` tests that). `hello` and `over_or_refused` now ask again (50 ms, at most
30 s) when the answer is a closed connection with no message; a refusal that is never sent still fails after 30 s.

**One AddrInUse after the change, not explained.** In the second "after" round one test (`a_refused_connection...`)
logged "cannot listen on 1 (AddrInUse)" for port 21713, which the rig held on `127.0.0.77`. The next 384 runs with the
same port rule (240 of them with a failure hook that dumps every socket on the port) had none. Other sessions run on
this machine; a program of theirs on that port is the likely cause, not shown. The rule makes two cooperating runs
independent; it cannot make a foreign program on the same port independent.

**`ide`: "the port is free again".** The test connected once after the lock file went and required a refusal; another
run's listener on the same port number (the port is the one the daemon handed the fake claude) or the daemon still closing it makes that connect
succeed. Now `wait_until` the connect fails (60 s): a listener that stays (the product bug it tests for) still fails it.

**`closed_sessions_leave_no_threads`.** A fixed 800 ms before the base thread count: now waits for the warm-up session to
leave the list and the count to stay the same for 0.5 s. Not reproduced before (0 of 48 under load); the old failure is
the product's (listed in `tools/known-gate-failures`, "a closed session's PTY writer blocked forever"), not this wait.

**`friction_reaches_the_event_log`.** Fixed in `fb5bda1` and `db91e2c` (see
[2026-12-12-pw5-merge.md](2026-12-12-pw5-merge.md), [2026-12-04-p6.md](2026-12-04-p6.md)); the 3 failures of the check-range
belong to commits before them. At `66af49d` it passed in all 96 loaded runs. Unchanged.

**The permission test and the hosts test of two gates side by side.** The hosts one was ETXTBSY (`5c6bda8`). In
`permission.rs` the fake claude is made with `executable_script` since `5c6bda8` (so ETXTBSY is fixed there too), and its
`permission_request_is_in_the_daemon_before_the_hook_exits` is a latency budget on purpose (every synchronous hook process
under 250 ms): it failed 3 of 48 at load 60 to 90 and is **left alone**. A bound that a loaded machine can break is the
bound; making it pass there would measure nothing. The person's answer of 2026-12-19 ("전부 권고대로"): it stays as it is
([2026-12-19-decisions.md](2026-12-19-decisions.md)).

**Event waits with a 5 to 15 s limit, 48 sites.** Every `let end = Instant::now() + Duration::from_secs(N)` with N under
30 in `crates/*/tests` that is followed by `assert!(Instant::now() < end, …)` (waiting for a daemon to come up, a file, a
log line, an exit) now has 30 s; 3 s `recv_timeout`s on a channel that must deliver (`relay.rs`, `messages.rs`,
`transport.rs`, `client.rs`, `unix.rs`, `queries.rs`) likewise. A longer limit costs nothing when the event comes, and a
test that fails still fails, 25 s later. `messages.rs`'s own `until` and `claude_until` and four more loops in unit tests
(`procs.rs`, `relay.rs`) now use `haetty_testkit::wait_until` and `wait_for`. `procs.rs`'s
`term_then_kill_reach_a_process_that_ignores_term` waited 300 ms for a shell to set its trap; the shell now writes a file
once the trap is set and the test waits for it.

**New helper.** `haetty_testkit::wait_for` / `wait_until` (poll every 10 ms, a limit, the waited time in the test's output).
`crates/haetty-testkit/tests/wait_for.rs` tests both (ends at a late event; a never-coming event fails naming itself after
the limit).

## Tests left alone, and why

- **Time bounds (the point is the clock):** `permission_request_is_in_the_daemon_before_the_hook_exits` (250 ms per hook),
  `the_daemon_stays_while_the_listener_is_set_and_the_hello_has_five_seconds` (hello 5 s, at-once close under 1.5 s), the
  localapi `TIMEOUT` test, `a_runner_that_hangs...` (200 ms limit), `tsway.rs` answer window, `bridges.rs` "giving up does
  not wait" (500 ms), `flow.rs` retry (ETXTBSY within 120 ms), `mcp.rs` slow writer; `unix.rs` blocked-write checks (negative: "did not
  finish in 300 to 500 ms", which only a faster machine could break).
- **Negative waits (sleep, then assert nothing happened):** `daemon.rs` after a `Denied` (300 ms), `held.rs` 300 ms,
  `relay.rs` 300 ms, `observe.rs` 500 ms, `mcp.rs` 300 and 1200 ms, `messages.rs` `settled` after an expected-empty file,
  `instances.rs`, `daemonkill.rs` 1 to 8 s "nothing outlived". A slow machine makes these weaker, never red.
- **Quiet-window drains** in `haetty-core/tests/session.rs` (`recv_timeout(300 ms)` after the text was seen): the events
  come before the text on the same channel.
- **mtime steps** (`settings.rs`, `layout.rs`: 1100 ms so a second file system timestamp differs): the clock is the point.
- **Windows-only** sleeps (`bridge.rs` `connections()`, `handles.rs`, `daemon.rs` 500 ms before the first key): not run
  here. The Windows-only PidWatch test in `wait.rs` (a 300 ms sleep, then a positive assert) now waits for the event.

## Two gates side by side

Three rounds, each two whole `cargo test --workspace --no-fail-fast` runs started together in the two `heavy.sh` slots
(same target folder, the tests built before; during rounds 2 and 3 a source edit made cargo rebuild one test crate):
865 passed, 0 failed, 12 ignored in each of the 6 runs. Quiet machine, one run: 865 passed, 0 failed, 12 ignored,
2 min 15 s. That is evidence for two **test** runs at once, not for two **gates** (their builds, clippy and the native-only
step were not run twice at once: the task did not allow `scripts/gate.sh`). `docs/pitfalls.md` says so.

## The native-only build step when two gates ran together

Not reproduced. The step builds into `$CARGO_TARGET_DIR-native`. Two gates in different worktrees share that folder
whenever `CARGO_TARGET_DIR` is set from outside the same way for both (`tools/stage/e.sh` sets it to the main checkout's
`target`; RULES #97, pitfalls: "our crates' artifacts are named the same in every checkout"). The gate's own line is
per tree when it is left alone (`$PWD/target-native`). Two copies of this tree (one with a changed `haetty-core`) were built
with exactly the gate's native-only command into one shared folder, started together: cargo made the second wait on the
build-directory lock and both ended with exit 0, 3 min 11 s and 2 min 37 s. So a shared folder alone does not make the step
fail; the cause of 2026-12-17 is unknown (no log of the failing step survived). `scripts/gate.sh` is not changed: a
per-tree native folder would move a multi-GB directory and cannot be shown to cure anything.

## Not verified

- Windows: the changes in `daemon.rs` (progress file with `Set-Content`) and the `procs.rs`/`threads.rs` waits compile for
  Windows (clippy `x86_64-pc-windows-gnu`, 0 warnings) and were not run there.
- The AddrInUse of 21713 (above).
- The old failures of the check-range of 0.10.0 (`friction`, health) are on commits that this change does not reach; only
  the code at `66af49d` was loaded.
