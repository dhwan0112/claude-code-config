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
