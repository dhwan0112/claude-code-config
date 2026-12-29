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

## (c) Not committed: it changes the listener

(c) (closing open tailnet connections when `tailnet-listen` changes from `on` to `observe` or `off`) is in
`tailnet/listener.rs` `reap()`: it returns at once when the mode is `off`, and a connection's observe-only flag is the
one it had when it connected. That file is treated as protected, so the change went to the coordinator as a diff for
the person, and is not on this branch.
