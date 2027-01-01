# Closing a tab that another window shows too (2027-01-01)

Waiting item 41, asked by stage MW1 (`2026-12-24-mw1.md`) and answered 2027-01-01. Branch
`windows/2027-01-01-tab-detach`.

## The question and the answer

The item as it stood:

> 41. **MW1: closing one tab whose session another window also shows** (2026-12-25, stage MW1, record
>    `history/2026-12-24-mw1.md`).
>    - Seen: closing a window only detaches a session another window still shows (design/20 §20.5). Closing one tab
>      (Ctrl+Shift+W) still ends the session, as today, also when another window shows it.
>    - Needed: detach it, with the hint "still open in another window" (recommended), or keep ending it.
>    - Follows: detach: a small follow-up in `close_tab` reusing `app_windows::close_plan`; keep: nothing.

Its details were put to the person in the coordinating session's window, which passed on both texts:

> 결재 210: 대기 41(탭 떼어 두기)의 세부 다섯을 권고대로 만들까요? 권고는 예입니다.

> 1. 떼기만 하는 닫기는 묻지 않고 한 번에 닫습니다. 2. 뗀 탭은 "닫은 탭 다시 열기" 목록에 넣지 않습니다. 3. 세션 목록을 못 얻으면
> 지금처럼 묻고 끝냅니다. 4. 창의 마지막 탭이면 창도 닫히므로 문장을 보이지 않습니다. 5. 떼는 사이 다른 창이 먼저 닫히면 다시
> 확인하고 끝냅니다.

The person's answer, for this and the other questions asked with it: "all as recommended".

## What was built

`Win::close_shared` and `close_one` in `app_windows.rs`, asked first by `request_close`; they reuse `close_plan` and
`recheck` of the window's close. No protocol change, nothing in the daemon, no protected file, one new sentence on the
screen: "still open in another window".

- The list is read at each press, also at the second one: another window can have opened the session in between.
- The fifth detail: when the other window went between the two lists, the tab attaches its session again and goes the
  way of any other tab, so a running program is never ended by one press. Ending it at once would also fit the words of
  the answer; the coordinator chose the careful reading. The window's own close keeps ending such a session, since
  there the person closes everything.
- `attached` counts every client that may type: a window on this PC, a window on another machine joined over ssh, and
  `haetty attach`. A tailnet viewer that only looks is not counted: when nothing else shows the session, closing the tab
  asks and ends it, as before.
- A session whose program has ended but which another window still shows is detached too.

## Checks

Windows, on `main` `0af678ca`'s code:

- `cargo clippy -p haetty-gui --all-targets -- -D warnings` without a warning; `cargo test -p haetty-gui --bins` 1490
  passed, 0 failed, 21 ignored. Three of them are new and give `close_one` its answers.
- `windows.ps1`, release build, on a desktop that is not in use: 48 passed, 0 failed. Case (2b) is new: one press on
  the shared tab leaves the session running in the other window and the tab out of the closed tabs; a tab shown only
  here still asks. Two runs before it stopped at 25 passed, 1 failed: the last key of the case closes the window, and
  the key helper counted that as an error; the case now looks whether the window is gone.
- Text grids: no scene shows the new sentence, and no reference frame was written or changed.

Known, and left as it is:

- Who presses Ctrl+Shift+W twice by habit closes the shared tab with the first press; the second goes to the next tab,
  which then shows its "again closes" question.
- While the daemon does not answer, a press waits up to 5 s for the session list, and then the tab asks as before.

Not run:

- `windows.sh`, which has the same case (2b), needs Linux.
- The gap in which the other window goes between the two lists: `close_one` has a unit test for the decision, but
  attaching the session again (`attach_again`) goes through the window object, which unit tests do not build, and a
  script cannot hit the gap.
- A window on another machine as the other window.
