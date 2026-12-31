# 2026-12-30: tailnet links that misbehave (waiting item 38)

Branch `haetty/tailnet-link` on `windows/2026-12-29-tn-r` `cbdeb918` (so the listener fix of the coordinator's item 83
is under it). Worktree `~/projects/claude-code-config-wt/TNL`.

## The person's answer

The coordinator's question (its item 87): "결재 87에서 tailnet 연결 동작 (a)–(c)를 권고대로 새 가지에 만들어 push하고,
88에서 TV4의 선택 여섯을 권고대로 정하고, …해도 될까요?", with (a) to (d) as in waiting item 38 and "권고대로 하면
(a)–(c)를 가짜 tailnet만으로 만들고 시험할 수 있습니다. 가지 push까지만이고, 보호 영역이 걸리면 따로 여쭙니다." The
person, 2026-12-29, in the coordinator's window: "전부 승인". Branch push only; no `main` merge.

## (a) The back off after a quick drop

`bridges.rs`: `connected` set `tries` to 0, and `lost` waited `backoff(tries)`, so a daemon that sent its welcome and
closed was tried every 1 s for as long as it did so. `Link::quick` now counts drops less than 10 s (`STEADY`) after the
link came up, and `lost` waits `backoff(tries + quick)`; a link that stayed up 10 s, or Enter (`retry_now`), sets it
back to 0. `tries` is untouched, so the waits after failed attempts (1, 2, 4 … 30 s) are as before.

Test `bridges::tests::a_daemon_that_welcomes_and_closes_at_once_is_tried_on_the_back_off_until_a_link_stays_up_ten_seconds`
(1, 2, 4, 8, 16, 30, 30 s; 1 s after 10 s up; 1 s after Enter). Before the change it failed at the second drop (1 s
instead of 2 s); after it, it and the other 14 `bridges::` tests pass.

2026-12-31: the log line of a lost link (`link_lost`) still took its seconds from `backoff(tries)` alone and said 1 s
while the link waited up to 30 s. `Link::lost_text` now reads the wait that `lost` has set. Test
`bridges::tests::the_log_of_a_lost_link_names_the_wait_that_was_set`; with the old computation it failed at the second
drop ("1 s" instead of "2 s"). The log only: the waits are as before.

## (b) A tailnet client that never reads

The daemon's writer thread for a client had no time limit, so a tailnet client that kept its socket open and stopped
reading kept its writer blocked forever. `client_reader` (`lib.rs`) now gives a tailnet client's stream a 60 s write
limit (`TAILNET_WRITE_WITHIN`), through `Stream::set_write_timeout` (`haetty-proto` `transport.rs`, which keeps the
shared socket of `tcp_shared`); a write that stays blocked fails, the writer shuts the stream down, and the client is
gone. Local clients and the ssh bridge are not limited. `tailnet/listener.rs` is not touched.

Test `tests/tailnet.rs::a_tailnet_client_whose_writer_stays_blocked_is_dropped_and_the_others_go_on` (limit 1.5 s
through `HAETTY_TEST_TAILNET_WRITE_MS`): a 400 × 120 session of changing text, a client with a small receive buffer
that attaches and asks for frames without reading them. Its first form (a small ticking session, 200 requests) passed
without blocking the writer at all: Linux grows the send buffer to 4 MB, so it was rewritten with large frames. Before
the change it failed (the stuck client still attached after 20 s); after it, 3 of 3 runs passed in about 4.7 s, and
`tests/tailnet.rs` passes 37, 1 ignored.

## (c) The listener closes what a lowered `tailnet-listen` no longer allows (protected, item 98)

The person approved it on 2026-12-29 in the coordinator's window: "전부 승인", to the question "결재 98에서 탭 폭
세션이 보호 영역 `tailnet/listener.rs`를 고쳐(`off`면 열린 tailnet 연결을 모두 닫고, `observe`면 조작 연결을 닫음) 시험
둘과 함께 승인 문구를 단 별도 커밋으로 `haetty/tailnet-link` 가지에 push해도 될까요?". The coordinator had shown them the
change in words and the limit that stays.

`reap()` in `tailnet/listener.rs` returned at once when the mode was `off`, and judged a connection's role with the
observe-only flag it had at connect time. Now `off` closes every live tailnet connection with `LISTENER_OFF`, and
`must_go` takes the mode as read now (`observe_now`), so `observe` closes Control connections and keeps Observe and
View. `admit`, `roles.rs`, the transport and the refusal path are unchanged.

The limit that stays, as for `deny`: the closing happens at the next re-read of the settings (`REREAD`, 30 s), so for
up to 30 s after the file changes an open Control connection can still send input. A connection mid-handshake is not
yet in the table of live connections and is closed at the next re-read. Closing at once would need a file watch in
the same protected file; it was not asked for.

Tests `tests/tailnet.rs::turning_the_listener_to_observe_closes_live_control_connections_and_keeps_observe_and_view`
and `turning_the_listener_off_closes_every_live_tailnet_connection_and_the_local_socket_is_untouched` (re-read 300 ms):
both failed before the change (no refusal within 15 s) and pass after it. `tests/tailnet.rs` 39 passed, 1 ignored;
`haetty-daemon --lib tailnet` 46 passed.

## Known limits after (c), from the independent read — and decisions 111 and 112 (2026-12-30)

The read (git only, at `4bd758d9`) found the code as approved and three gaps in "closed within 30 s":
- A connection being made when the file changes is closed at the re-read after, so up to about 60 s (CHANGELOG and
  `docs/code/haetty-daemon.md` say so; this record already did).
- `observe` set while the listener is not ready (tailscaled's status cannot be read, or the bind fails): `current` is
  `None`, so `reap` closed nothing and Control connections stayed until the listener was ready again. **Fixed
  (`fbe21869`, decision 111, approved 2026-12-29):** when `current` is `None` and `settings.mode == Mode::Observe`,
  `reap` closes every live connection that `role_refusal(Right::Input, true, role)` refuses (Control), and keeps
  Observe and View.
- A refused client that reads a little at a time (or not at all): the Refused message queued behind its blocked writes
  while `client_reader` kept taking its input. **Fixed (`fbe21869`, decision 112, approved 2026-12-29):** `reap` marks
  `Live.refused` (checked by `client_reader` through `Door::was_refused`, so messages sent after the refusal are
  dropped at once), shuts down the socket's read half, and shuts down both halves after `REFUSED_WITHIN` (5 s).

Tests (`tests/tailnet.rs`): `turning_the_listener_to_observe_while_it_is_not_ready_closes_live_control_connections_all_the_same`
and `a_refused_client_that_does_not_read_has_its_input_ignored_and_is_gone_within_the_deadline`. `haetty-daemon --lib
tailnet` 46 passed, 0 failed; `haetty-gui --test tailnet` 41 passed, 0 failed, 1 ignored; clippy on Linux and
`x86_64-pc-windows-gnu` clean.

## Windows: a refused client that sends nothing more (protected, item 127, 2026-12-31)

A Windows run of `e86f3ccc` passed every test and still showed a gap in decision 112. On Windows neither
`shutdown(Read)` nor `shutdown(Both)` wakes a `recv` that already waits; only data or a close from the other side does.
The refused-client test goes on writing after the refusal and so hid it: with nothing sent, the client was still
attached after 30 s (one run). Its input was dropped all the same; the connection, its reader thread and the attached
count stayed.

The person approved item 127 on 2026-12-31 in the coordinator's window: "승인", to the question "`listener.rs`에
Windows용 읽기 취소 수정을 따로 된 커밋으로 넣어 `haetty/tailnet-link`에 push해도 될까요?". Branch push only; no `main`
merge.

`transport::end_tcp` (`haetty-proto`) shuts down both halves and, on Windows only, calls `CancelIoEx` for the socket.
`reap`'s 5 s close in `tailnet/listener.rs` uses it, and so does the end of a `tcp_shared` stream, which the writer
reaches after it sent `Refused` and when the 60 s write limit of (b) runs out. The read path of a live connection is
unchanged. A read time limit of 1 s with a look at the refused flag would work too, but it would wake every tailnet
connection's reader each second, touch that read path, and leave a client up to 1 s later.

Test `tests/tailnet.rs::refused_clients_that_send_nothing_more_are_gone_within_the_deadline` (one client with blocked
writes, one idle): without the fix it failed 2 of 2 (still attached after 20 s); with it 3 of 3 passed, the idle client
gone at once and the blocked one after about 5 s. With the write limit at 1.5 s, a client that goes silent was still
attached after 20 s without the fix and gone within 1 s with it (a local test, one run each, not kept).

On Windows: `tests/tailnet.rs` 42 passed, 0 failed, 1 ignored; `haetty-daemon --lib tailnet` 47 passed; `haetty-proto`
32 passed; clippy of the three crates clean. **Linux: not run.** The `CancelIoEx` call is `cfg(windows)`; elsewhere
`end_tcp` is the same `shutdown(Both)` as before.

The test's look at 2 s (`32c99482`: the blocked client is still attached) holds only on Windows, and it failed on
Linux in the trial of the eighth batch. On Linux `reap`'s `shutdown(Read)` wakes the reader at once, so the client
leaves the attached count whether or not its writes are blocked; the blocked write itself ends with `end_tcp` after 5 s,
which the count does not show there. The look is now made on Windows only.

Not changed: a client that keeps sending after the refusal and reads only later does not see the reason on Windows (the
connection is reset, 10053); it was so before `fbe21869` too. One that reads gets it.
