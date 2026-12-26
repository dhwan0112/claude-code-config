# The person's answers to items 18, 20, 21, 22 and 23 (2026-12-21)

The person answered five items of [../waiting-for-person.md](../waiting-for-person.md) on 2026-12-21. The words,
verbatim:

> docs/waiting-for-person.md 18·20·21·22·23번은 "전부 권고대로"입니다.
> - 18: 권고한 IPC 역할 검사 방식대로.
> - 20: Windows에서 pwsh를 우선하지 않음(필요하면 설정에 pwsh -NoLogo).
> - 21: 좌우 diff 패널안(헤드리스 Claude 구동은 채택하지 않음).
> - 22: 제안서 검토 문서의 항목별 권고대로.
> - 23: 키체인은 문서에 적은 권고(비밀을 저장하지 않는 좁은 대안 등)가 있으면 그대로, 권고 없이 선택지만 적었다면 구현하지 말고 그 항목만 열린 결정으로 남겨 보고.

The rest of that message asked for these answers to be recorded here, in `waiting-for-person.md` and in
[../STAGES.md](../STAGES.md), and for a handoff so that a new session can start the next build stage at once
([2026-12-21-handoff.md](2026-12-21-handoff.md)). No implementation was started.

An approval below covers exactly what the item's recommendation says, nothing wider. Where a recommendation says
"approve with the stage that builds them", the scope is written so the building session knows what it may change and
what it must stop on. Items 2, 3, 10, 11 and 23 stay in `waiting-for-person.md`; item 11 and the Windows branches keep
their meaning.

## 18. The IPC role checks and the protected-area list

- Question (2026-12-20, [2026-12-20-protected-check.md](2026-12-20-protected-check.md)): `Daemon::message` and
  `Daemon::input` are in `crates/haetty-daemon/src/lib.rs`, a file of about 2400 lines; listing the whole file would ask
  the approval phrase of every daemon change, so `tools/protected-paths` does not list it.
- Recommended, as written: "a stage moves the two role checks into a file of their own (a protected-area change, so it
  needs your approval of that scope), and the list then names that file. Other options: list the whole file; leave it."
- Decision: the recommended way. Not taken: listing the whole file; leaving it.
- Approved scope (stage RC1 in STAGES): moving the two role checks, without changing their behaviour, into a file of
  their own in `crates/haetty-daemon/src/`, and adding that file to `tools/protected-paths`. In a commit of its own whose
  message says "protected area, approved (the person, 2026-12-21: item 18, move of the IPC role checks, behaviour
  unchanged)". The tests that pin the role checks must pass unchanged. **Not approved:** anything that changes what a
  role may do, any other edit of the daemon in that commit, and any other protected path.
- Follows: stage RC1, first in the order (reason in the handoff).

## 20. Windows' default shell

- Question (2026-12-20): whether `pwsh` (PowerShell 7) is preferred on Windows when it is installed.
- Recommended, as written: "no, the person sets `new-tab-program = pwsh -NoLogo` on a PC that has it. Follows from
  "yes": the Windows default looks for `pwsh` first."
- Decision: no pwsh preference. The Windows default stays `powershell.exe -NoLogo` on the branch (else `%COMSPEC%`); a
  person who wants PowerShell 7 sets `new-tab-program = pwsh -NoLogo`.
- Follows: nothing to build. The branch `windows/2026-12-21-profiles` supersedes `windows/2026-12-20-shell` and keeps
  PowerShell as the default; both wait for the Windows PC's run and merge only on the person's word (handoff,
  section 5). Item 20's "waits for" part is carried by that rule and by the branch's own run list.

## 21. A diff panel beside the tab, or headless Claude Code

- Question (2026-12-21, [../design/17-diff-panel-and-headless.md](../design/17-diff-panel-and-headless.md)): the seven
  choices of §17.7.
- Recommended, as written: "the panel as an extension of the overlay (stages DF1 to DF4 of §17.6), syntax colours from
  a scanner written in haetty, the new settings off by default, and not the headless way ... The DESIGN §2 changes are
  approved with the stage that builds them." §17.7 per choice: 1 (a) the panel; 2 (a) extend the overlay, one `DiffView`
  with a docked host; 3 (a) a scanner written in haetty first, a crate measured beside it; 4 the panel reads attention
  and returns the keyboard while a question is asked (a protected-area commit of its own); 5 approve the DESIGN §2
  changes with the stage that builds them, one commit each; 6 Anthropic not asked now; 7 `diff-dock` and `diff-syntax`
  `off`.
- Decision: all seven as recommended. Headless Claude Code is **not adopted**: HL0 does not go into STAGES; design/17
  carries a dated note saying so (its body is not rewritten).
- Approved scope, per stage (STAGES holds the full text):
  - DF1: the scanner in `haetty-gui`, the setting `diff-syntax` (default `off`), the measurement of a crate on a branch
    that is not merged; the DESIGN §2 change of §17.5 items 1 and 3 with its reference frames, one commit saying
    "DESIGN §2 change, approved (the person, 2026-12-21: item 21, syntax colours in the diff screens)". Not approved: a
    crate in the build (the person sees the numbers first), syntax colours in the inline form (§17.5 item 4), colours
    on by default.
  - DF2: the docked panel with `diff-dock` (default `off`); the DESIGN §2 change of §17.5 items 2 and 5, one commit
    saying "DESIGN §2 change, approved (the person, 2026-12-21: item 21, the docked diff panel)"; the permission rule
    (§17.5 item 6), a protected-area commit of its own: the panel reads attention and `asking` and gives the keyboard
    back, nothing else. Not approved: any change to the attention state, the input hold, the hooks or the roles.
  - DF3, DF4: as design/17 §17.6; no protected approval; a protocol addition for "since the base" is read-only and is
    reported with its number.
  - Not asked now: Anthropic about subscription use (6). Nothing about headless mode is built or researched.
- Follows: DF1 to DF4 in that order after RC1; a dated note at the head of design/17.

## 22. The outside architecture proposal

Each recommendation of [2026-12-21-architecture-proposal-review.md](2026-12-21-architecture-proposal-review.md), and
the decision "as recommended":

| Item | Recommendation as written | Decision | Follows |
|---|---|---|---|
| Decision 18 (exact protocol match) relaxed for capability negotiation | "Collides with decision 18; the person's decision." Waiting item: "Recommended: no" | Not relaxed; the exact match stays | nothing; no stage |
| Decision 22 reopened for a relay between daemons | "Collides with decision 22 and touches protected areas ... Not a first step; (a) has not been shown too narrow." Waiting item: "Recommended: no" | Not reopened; no relay between daemons | nothing; no stage |
| Decision 15 (jobs: not now) | "AR3 (only if the person reopens decision 15)"; waiting item: "jobs only when you want them" | Decision 15 stays | AR3 is not staged; J1 to J5 stay out of the order |
| AR1, `haetty-json` | "optional" ("whether a build-structure change that moves no byte of the binary is worth a stage at all") | Optional | AR1 staged as an optional small stage, after DF4 and before AR2, marked optional; no protected file |
| AR2, other agent programs | research, documents only, "can run beside any DF stage because it shares no file" | As recommended | AR2 staged: documents only, after AR1 in the order; "whether Tier 2 belongs in haetty" is decided after it |
| AR4, an `ssh -L` helper | "fits as 'shown, Enter runs it in a tab'; no protected area; no decision needed if so" | As recommended | AR4 staged: shown, run by Enter in a tab; haetty adds no `-L` by itself |
| Three-layer split of `haetty-cc` | "not recommended as proposed" (moves protected files, no user-visible gain) | Not done | nothing; `report.rs`, `state.rs`, `settings.rs`, `proxy.rs` stay |
| `windows/2026-12-19-intoff` | "Not now ... merged only after its run and the person's word" | As before | merges after the Windows PC's run, on the person's word |

- Approval scope of AR4: no protected area; DESIGN §2 is **not** approved for it. If the form that is built needs a
  new line on the Hosts screen that changes a sentence of §2, the stage stops and proposes it (review: "DESIGN §2 only
  if a new Hosts line is shown (then the approval wording)").
- AR1, AR2, AR4: no approval of any protected area, no new dependency.

## 23. Stored secrets (the proposal's keychain): stays open

- Question (2026-12-21, the review's section "The person's decision: stored secrets (P2-B)"): whether haetty stores
  secrets in an operating-system keychain; it would change "no credentials handled" in NORTH-STAR, CLAUDE.md and
  STAGES.
- What the review says it recommends: "**This part is the person's alone. Nothing here recommends building it, and no
  stage is drafted for it beyond "decide".**" and "No stage is drafted here; the choice is "decide"." It lays out three
  possible answers (keep the rule; take the narrower alternative with decision 16 (ii) pulled forward; open an
  exception) and lists the narrower alternatives without ranking them.
- The person's rule for this item: a recommendation in the document is taken as written; options only, and nothing is
  built and the item stays open.
- Decision: **not decided.** The review states no recommendation, so nothing is built and no stage is written. Item 23
  stays in `waiting-for-person.md`, reworded to what remains: the three answers.

## What changed in the documents

- `waiting-for-person.md`: 18, 20, 21, 22 removed (here); 23 reworded; 2, 3, 10, 11 unchanged.
- `STAGES.md`: the section "PR. The decisions of 2026-12-21" with RC1, DF1 to DF4, AR1 (optional), AR2, AR4 and the
  order; `HANDOFF.md` "Next session"; `NORTH-STAR.md`'s cells; `CHANGELOG.md`; a dated note at the head of design/17.
- Not changed: CLAUDE.md, OPERATING, RULES, design/01, `tools/`, `crates/`.
