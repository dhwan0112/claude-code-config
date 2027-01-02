# A key for a new tab in Fleet (2027-01-01)

Branch `windows/2027-01-01-fleet-new-tab`, on `main` `0af678ca`. Waiting item 37. The keys line is a part of DESIGN §2; the
design text changes in a commit of its own after the person's approval.

The person's answer to the start: "206 권고가 "예"인 새 일 여섯(대기 41, 37, 54, 122, 124, 127)을 만들기 시작할까요? 권고는
예입니다.", answered with the items 203 to 207 together: "전부 권고대로" (relayed by the coordinating session).

## What it does

`n` opens a new shell tab on the machine of the selected line. On the waiting line that is the machine the line names.
Today Enter on a heading does this only when no tab to that machine is open; otherwise it goes to the open one.

- On this machine: `n opens a tab on another machine: select one first`, on the reserved line.
- On a machine that is not connected: `NAME is not connected`. Fleet opens no connection with this key. The list on the
  screen can be two seconds old, so the link itself is asked once more when the key comes; without that, a tab asked
  for just after a loss would have started a new connection and its login questions (found in the independent read).
- On a machine with open tabs only: `NAME has no daemon`.
- On the heading of a folded machine it does the same as on an open one.
- The tab starts as every other new tab on that machine (`open_remote`).

## The keys line

Asked as item 219, with pictures of form (a) and the count of form (b):

- now: `↑/↓ select · Enter goes there · s summary · z fold · w next waiting · Esc` (73 columns)
- (a): `… Enter goes there · n new tab · s summary …`
- (b): `… w next waiting · n new tab · Esc` (85 columns)

"219: Fleet의 `n`(새 탭)을 (나)안으로 하고, DESIGN §2 문장·키 표·Fleet 기준 그림 여섯 장을 그 가지에서 바꿔도 될까요? (가)를
고르시거나 (나)의 그림을 먼저 보시려면 그렇게 말씀해 주세요." Answered: "승인" ((나) is (b); relayed by the coordinating
session). In (b) a narrower window loses the new entry and `Esc` and nothing else: drawn at 60 columns it is the same
picture as before, at 80 it ends in `w next waiting · n new…`, and from 89 on all of it shows.

**The six frames `fleet-*` do not change**, since they are 60 columns wide; the approval for them was not needed.

## A mistake that was not made

With the diff view open behind Fleet the code was first read as if the diff were on top, and a change was written that
gave it the keys. `Win::overlay()` does say so, but the painter (`Compose::build` in `ui.rs`) puts Fleet over the diff. The
keys are right as they are; the change would have sent `a` and `d`, which answer a proposed edit, to a diff nobody saw.
It was taken back before any commit. What stays is small and older: the mouse goes by `overlay()` there.

## Checks (Windows PC, 2027-01-01, debug builds, hidden desktop)

- `cargo test -p haetty-gui --bin haetty` with an earlier text of the line: 1487 passed, 21 ignored, and the frame test
  failed, as it has to. With (b): the tests named `fleet` and the frame test, in which all six frames are identical.
- `cargo test --workspace --lib --bins`: 2360 passed, 0 failed, 22 ignored.
- After the follow-up (the link asked again): `haetty-gui` units 1489 passed, 0 failed, 21 ignored; without the question the new test fails.
- Not tried: a real tab opened with the key on another machine. Tested are the choice of the machine and the refusals.
- Nothing was run on Linux or macOS.

## To do

- At the merge with `windows/2027-01-01-tv4-a` the two meet in `fleet_new`. The right form there:
  `let os = self.os_there(h);` and then `match self.open_remote(h, &os, false)`.
