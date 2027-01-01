# 2027-01-01: NORTH-STAR and the waiting list brought up to `main`

Documents only. `docs/NORTH-STAR.md` "Where each point stands" and `docs/waiting-for-person.md` still described the ninth
batch. An item was closed only where the person's words are recorded; what could not be confirmed says so.

## Item 27: a faster candidate check

Asked: yes or no to T2, T3, T4 and T5, and to `tools/release.sh` refusing a patch version whose protocol changed. The
person approved on 2026-12-24 and restated it on 2026-12-27 (from `2026-12-27-decision-27.md` on
`haetty/checks-t2t5` `2f9a30db`, which is not on `main`):

> "대기 27: T1~T5 모두 승인(T2·T3와 그에 따른 RULES #45·#174 문장 포함). T1은 이미 됐습니다. release.sh가 프로토콜이 바뀐 패치 버전을 거부하는 것(#177)은 승인되지 않았으니 하지 마세요."

T2, T3 and T5 are built there. T4 cannot be built as it was described; that question stays as item 27.

## Item 29: "Restart now" while an old daemon runs

The person, 2026-12-24 and 2026-12-27 (from `2026-12-27-decision-29.md` on `haetty/rel121-wait` `e7fd253b`,
not on `main`):

> "대기 29: 문서의 권고대로. 15초 뒤에도 옛 daemon이 돌고 새 버전의 프로토콜이 다르면 새 버전을 시작하지 않고, 지금 버전을 안내 문구와 함께 다시 띄우고 업데이트는 준비된 채로 둡니다. tailnet-listen만으로 남은 daemon을 알리는 것은 미정입니다."

What came to `main` on 2026-12-31 for another request ([record](2026-12-31-update-start-count.md)) starts the new version
and lets it say what keeps the old daemon. It solves the rollback in another way and does not do what the answer says.
The part that was undecided, naming `tailnet-listen`, is done on `main`. So the person was asked again (the coordinator's
205, below): what is on `main` stays, and `haetty/rel121-wait` is not merged.

## Item 31: the Git screen after G1

(a) fetch in a tab and (b) G2's scope: "둘 다 권고대로" ([record](2026-12-24-gf.md)). (c) where GitLab is checked: on pauli,
where `glab` was installed on the person's request ([G3's record](2026-12-24-g3.md), "glab on pauli";
[G4's](2026-12-25-g4.md), "Real checks"). The exact words of the answer to (c) were not found. Nothing is left of the item.

## Five answers of 2027-01-01 (the coordinator's items 203 to 207)

Asked and answered in the coordinating session's window, relayed to this one with the words. The questions:

> "결재 203: 이미 권고대로 지어진 대기 항목들을 그대로 닫을까요? 권고는 예입니다." (as first put: "대기 3, 40, 75, 76, 77, 79, 80의 나머지, 120, 121, 123, 126을 지은 그대로 두고 닫을까요? 권고는 예입니다. 바뀌는 것이 없습니다.")
>
> "결재 204: TV4를 가짜 기기로 먼저 만들기 시작할까요? 권고는 (가) 시작하되 실제 Tailscale 확인 전에는 병합하지 않기입니다."
>
> "결재 205: 대기 29를 (가) 지은 대로 두고 닫을까요, (나) 전의 답대로 다시 지을까요? 권고는 (가)입니다."
>
> "결재 206: 권고가 "예"인 새 일 여섯(대기 41, 37, 54, 122, 124, 127)을 만들기 시작할까요? 권고는 예입니다."
>
> "결재 207: 키체인을 main에 맞춰 다시 검사하는 병합 준비를 시작할까요? 권고는 예입니다."

The person, one answer to all five:

> "전부 권고대로"

| Waiting item | Closed as built |
|---|---|
| 3 | Fleet's "Waiting for you" counts `needs review` |
| 40 | a window closed while others stay open does not come back, unless it closed within 5 s of them |
| 75, 76, 77, 79 | IBM Plex Sans KR for every glyph Plex Mono lacks, also with a written `font-family`; Plex is not bundled; kramers keeps its per-user install |
| 80, the rest | the larger Hangul and plain text in Plex |
| 120 | the queue's limits: active 3, open 6, `heavy` 2, 12 starts an hour, start grace 120 s |
| 121 | `accept = auto` by default for items a plan adds |
| 123 | the queue's events are in `<state>/orch/events.log`, read by `haetty orch log` |
| 126 | an item is linked to its task by the title `qN: <title>` |
| 29 | (205) what is on `main` stays |

Not closed: 37, 41, 54, 122, 124 and 127 may be started as recommended (206), TV4 may be started with fakes and is not
merged before a real Tailscale run (204), and the secret store's branch may be brought up to `main` and checked (207).
Each merge, the pictures and the DESIGN §2 text of the new screens, and the secret store's protocol number are asked
apart. Item 78 was not in the question and stays open.

## Answered later the same day (the coordinator's items 208 to 213)

- 208, answered "권고대로": DESIGN §2.1's paragraph on tab width gets one exception, measuring again when a program starts
  or ends while program marks are on. It is made on the Mac's branch, not here.
- 209 to 213, asked and answered in the coordinating session's window. The questions:

> "결재 209: MV2의 보호 문서(DESIGN §2.1) 충돌에서 승인된 두 글을 글자 그대로 둘 다 남겨 합칠까요? 권고는 예입니다."
>
> "결재 210: 대기 41(탭 떼어 두기)의 세부 다섯을 권고대로 만들까요? 권고는 예입니다."
>
> "결재 211: kramers가 한가할 때 15분짜리 패널 지연 측정을 돌려도 될까요? 권고는 예입니다."
>
> "결재 212: 작업 큐 화면 둘(Workers에는 사람이 할 일이 있는 항목만 줄로, Fleet에는 그런 항목을 행으로)을 권고대로 할까요? 권고는 예입니다." (as first put: "Workers에는 작업이 아직 없는 항목 가운데 사람이 할 일이 있는 것만 줄로 보입니다. Fleet에서는 그런 항목을 행으로 보입니다. 보이지 않으면 센 것을 찾아갈 수 없습니다.")
>
> "결재 213: 원격 Windows 기기에서 `claude`만 `cmd.exe`로 시작하게 할까요? 권고는 예입니다."

The person, one answer to all five:

> "all as recommended"

None of them closes a waiting item. Item 55 waits for the numbers of 211. Of 212, the reference frames and the DESIGN §2
text are still asked apart.

## Coordinator's provisional choices, reported to the person

Not answers of the person. For the queue's tools over MCP (waiting item 122) the coordinator took the narrower side of
three choices the recommendation leaves open: a proposal only for a repository listed in `mcp-task-repos`, its brief as
text and never as a file's path, and at most 3 proposals of one NAME waiting for approval.

## Not confirmed

- Whether the person has done any of the real checks that NORTH-STAR lists: no result was found.
- What NORTH-STAR says was released was not read again.

## Taken from `windows/2026-12-31-docs-sync-4` (`d2995020`, not merged)

- The rows of NORTH-STAR about batches 10 to 12. In a commit of its own: `HANDOFF.md`'s lines for batches 7 to 12 and
  the warnings in person-checks 41 and 42 that keep the installed haetty out of a test.
- Not taken, no longer true: "Merged up to batch 12" with that batch's counts, and the reserved check numbers 45, 46 and
  47, which are on `main` now. Not taken, as it belongs to the closed item 29: its note there.
