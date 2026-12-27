# 2026-12-25: tests for a broken tailnet connection (the Windows PC working a Linux device's sessions)

Branch `haetty/tv2-drop` from `haetty/tv2` (`54b4b2f`). Tests only; no production code changed. Read from the
tree: `crates/haetty-gui/tests/tailnet.rs` and its rig, `crates/haetty-gui/src/tsway.rs`, `bridges.rs` (`Link`),
`app_remote.rs` (`link_lost`, `links_tick`), `crates/haetty-proto/src/client.rs`, `crates/haetty-daemon/src/lib.rs`
(`client_reader`, `Ev::Gone`, `push_frames`) and `tailnet/listener.rs`, `scripts/e2e/tailnet.sh`.

## What the daemon does today (read, then pinned by the tests)
- A client's reader thread ends on any read error and sends `Ev::Gone`; the daemon removes the client (and with it
  its subscriptions, `Cli.subs`) and drops its writer channel, which ends the writer thread. `attached` is counted
  from the live client table, so it falls at once.
- Frames are flow controlled: one frame per subscription is in flight until the client sends `NextFrame`, so a client
  that stops reading holds back its own frames only. The per-client channel is unbounded; a client that keeps sending
  `NextFrame` and never reads can queue frames until its socket buffer fills and its writer blocks. No timeout
  closes such a client while its socket stays open (not changed, see "Not changed").
- The library `Client` marks itself lost when its reader ends and sends `Error` then `Exited` to every attached
  session mirror; the window turns that `Exited` into `link_lost` (`app.rs`, `SessionEvent::Exited`).

## Gaps found
1. Daemon: the only drop test was `over_the_tailnet_only_the_person_s_input_answers_a_permission_question`, which
   drops a raw connection that never attached. No test that an attached client's subscription and `attached` count
   go away, that the session stays attachable, that a reset (RST) or a half-close is handled, that a client that does
   not read leaves the others alone, or that threads and descriptors do not grow over repeated drops.
2. A permission question was never checked against a library client that was attached when it dropped, nor that the
   reconnected mirror shows it again.
3. No test that a returning remote tab finds the same session id with its screen.
4. `Link` (`bridges.rs`): the back-off table was tested (`back_off_doubles_to_thirty_seconds`) but not the state machine
   around it: the wait after a drop, the climb over failed tries, the stop after a denial, the reset on return, the
   45 s silence and the 15 s ping. No test that a refusing host is not hammered.
5. `tsway.rs`: no test of a link that ends right after the welcome or during `Create`.
6. Not covered (see "Not changed"): `links_tick`/`link_lost` on the real `App` (needs a window), the e2e script
   `scripts/e2e/tailnet.sh` (it already has the drop, the 45 s silence and the keys typed during a drop; not extended).

## Tests added (13)
`crates/haetty-gui/tests/tailnet.rs` (6, daemon side over a real tailnet listener on loopback addresses):
- `a_tailnet_client_that_vanishes_without_a_bye_is_cleaned_up_and_its_session_stays_attachable`
- `a_half_open_tailnet_client_is_gone_when_its_write_side_ends_and_the_session_runs_on`
- `a_tailnet_client_that_stops_reading_does_not_stall_the_others_and_leaves_nothing_when_it_goes`
- `repeated_drops_of_every_kind_leave_no_client_thread_or_descriptor_behind` (5 kinds, 5 + 30 drops, the daemon's own
  health counts of clients, fds and threads)
- `a_permission_question_pending_when_the_control_client_drops_is_still_pending_and_answerable_after_it_returns`
- `a_remote_tab_that_returns_attaches_the_same_session_and_its_screen_comes_back`

`crates/haetty-gui/src/bridges.rs` (5, `Link` on a fake clock: the `Instant` values are passed in, nothing sleeps):
- `a_link_that_drops_waits_one_second_and_each_failed_try_doubles_the_wait_up_to_thirty`
- `a_host_that_keeps_refusing_with_a_retryable_reason_is_tried_on_the_back_off_and_not_in_a_storm` (10 simulated
  minutes: tries at 0, 2, 6, 14, 30 s, then every 30 s)
- `a_host_that_denies_after_the_drop_stops_the_tries_until_enter`
- `a_link_that_comes_back_starts_the_back_off_over_and_no_longer_says_it_reconnects`
- `a_link_that_hears_nothing_is_lost_after_forty_five_seconds_and_is_pinged_every_fifteen`

`crates/haetty-gui/src/tsway.rs` (2, a scripted fake daemon on a loopback socket):
- `a_link_that_ends_right_after_the_welcome_is_no_answer_at_once`
- `a_link_that_ends_during_create_fails_the_create_at_once_and_marks_the_client_and_its_tabs_lost`

## Bugs
None found: every new test passed on the first run against the unchanged production code (after two mistakes in
the tests themselves: the fake clock must start after the link is made, and `127.0.0.4` is a refused shared node).
No `#[ignore]`d test. The two behaviours under "Not changed" are observations, not defects of this stage.

## Flakiness
Five runs in a row of all 13 new tests (`cargo test -p haetty-gui --bin haetty -- a_link_ a_host_`, which also takes
six older tests, and `--test tailnet -- <the six names>`): 10 of 10 test binaries ok, 0 failures. The six daemon tests
take about 1.2 s together.

## Not changed
- A client that keeps its socket open but never reads and never closes is never dropped by the daemon (no write
  timeout, no idle timeout; the Windows side's 45 s silence rule is the only liveness check, and it runs on the client).
  Closing such a client would be a protocol or behaviour change; recorded, not done.
- A link that connects and drops again at once resets `tries` on every `connected`, so the next try is always one
  second away: a daemon that welcomes and then closes is retried every second, not on the back off. Not changed: it
  needs a rule about how long a link must stay up before it counts (a choice for the person).
- `links_tick` and `link_lost` on the real `App` and the Windows build of these tests are not run here.

## Choices made
- Tests only, in the existing files and style (`Rig`, `fake_claude`, `hook`, `taken_over`); no new rig and no new
  dependency. `libc` was already a dependency of the crate.
- A fake clock is the `Instant` the `Link` methods already take; no clock trait was added.
- The leak test compares the daemon's own `GetHealth` counts after a warm-up, and waits with a limit instead of
  sleeping a fixed time; every other wait is `wait_until` on a condition.
- Loopback source `127.0.0.3` (the allowed own-user node) is used for every client; `127.0.0.4` is a shared node and is
  refused.
- The drop is made in three ways (close, RST through `SO_LINGER` 0, write-side half-close); a `kill -STOP` of a client
  process was not used because the rig's clients are in the test process.
