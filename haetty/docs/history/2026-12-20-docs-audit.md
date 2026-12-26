# The docs audit applied (2026-12-20)

The audit of 2026-12-19 (45 findings, read-only, no shell) was checked against the files of 2026-12-20 and applied by one documents stage. Documents only; no code or script changed.

## The person's words (2026-12-20, verbatim)

> waiting-for-person 15~19번 모두 권고대로 진행해 주세요. 15: CONNECT.md·design/15 Rakazo 이름 그대로 두고 결정 기록으로 옮김. 16: "한 세션 한 단계"를 "단계를 끝내고 기록하면 다음 단계로, 컨텍스트 40%에서 멈춤"으로 바꾸고 다른 문구를 맞춤. 17: Windows 가지 이름 windows/<date>-<stage>로 통일. 18: CLAUDE.md 목록으로 보호 영역 경계 검사(GATE 단계+가벼운 검사) 만들기. 19: 문서 검수 나머지 45건을 문서 단계 하나로 적용.

Item 15: `docs/CONNECT.md` and `docs/design/15-delegation.md` keep Rakazo's names (no change). Item 18 is built by another stage and stays in `docs/waiting-for-person.md`.

## Choices made

- The one rule: a stage finished and recorded goes on to the next in HANDOFF's order in the same session; the session stops at 40 % of the context. CLAUDE.md, OPERATING, STAGES and RULES 106, 109, 161 say it.
- The Windows branch name is `windows/<date>-<stage>` everywhere a rule is stated; dated text of the person's stage texts and the old `checks/windows-*` branches keep their names.
- RULES footer: counted by script as `rules_summary` counts (enforcement cell begins with `none`): 76 of 174. Row 52 was deleted, so row numbers keep a gap.
- A finding that needs a decision the person has not made, or code, is left and listed below.

## The 45 findings

| # | Finding | Result |
|---|---|---|
| 1 | "One stage per session" contradicted by CLAUDE.md, OPERATING, STAGES | applied, with the person's rule instead of the auditor's: CLAUDE.md, OPERATING (title, intro, start step 4), STAGES ("How runs", common rules), RULES 106, 109, 161 now say: a finished and recorded stage goes on to the next in the same session, stop at 40 % of the context |
| 2 | Windows branch names (`checks/windows-<date>` vs `windows/<date>-<stage>`) | applied: OPERATING, RULES 132, dev-commands (Environment, Flow, check list), SELF-HOSTING; `checks/windows-2026-11-*` named as old branches stay in history and in STAGES' dated text |
| 3 | RULES 122-123 cite a heading that does not exist; "until then" stale | applied: both rows point to OPERATING "Windows: its own branches, merged by kramers"; row 122 reworded |
| 4 | "until PA" qualifiers stale | applied in part: the self-duplicate "`docs/pitfalls.md` until PA" in the intro and five headings dropped; the "CLAUDE.md until PA" cells in the Where column left (they say where the rule lived before PA) |
| 5 | RULES footer "76 of 174" omits #73, #78 | dropped: the footer is counted the way `rules_summary` in `crates/haetty-cc/src/lessons.rs` counts (the enforcement cell begins with `none`), and a test compares it with the rows; counted by script: 76 rows begin with `none`, 174 rows after row 52 went (was 175). The stray trailing `none` of rows 73 and 78 removed; footer says how it is counted |
| 6 | NORTH-STAR cites answered waiting items 8, 9, 4, 5 | applied: they point to the decisions record; item 3 stays a link to waiting-for-person |
| 7 | dev-commands points to waiting item 11 for e2e sleep loops | applied: pointer removed (also the same pointer in STAGES) |
| 8 | NORTH-STAR cites CLAUDE.md "Hard requirements" | applied: "Judgement" |
| 9 | SELF-HOSTING cites a CLAUDE.md heading that does not exist | applied: names "Not deleted", "Autonomous work", "Judgement" |
| 10 | SELF-HOSTING says record in HANDOFF | applied: newest file of docs/history/ |
| 11 | SELF-HOSTING gives a `\\wsl.localhost` path for Windows dev-run | applied: native checkout path `tools\dev-run.ps1` |
| 12 | dev-commands recommends `haetty-headless -- claude` against a real Claude Code | applied: fake `claude`, or a real one only in a dev instance where the stage text approves real runs |
| 13 | STAGES bullet says stable replacing is the person's, then contradicts itself | applied: the bullet now matches CLAUDE.md (replacement after the strict check and the person's confirmation; updates, tags, signing, releases stay the person's) |
| 14 | STAGES "PW is done now" vs HANDOFF open; W-a superseded | applied: "PW goes now (its state: HANDOFF's PW list)"; W-a section marked superseded |
| 15 | HANDOFF P9 "is built" vs Done line | applied: item 9 says its pieces are built and in 0.11.0 and names what is open |
| 16 | CHANGELOG, NORTH-STAR name candidate `e08c9f7` | applied: `d420be3` (tag haetty-v0.11.0; `e08c9f7` is its ancestor, checked with `git merge-base --is-ancestor`); NORTH-STAR's "stable still 0.9.0" corrected to 0.11.0 |
| 17 | HANDOFF `integration off` "a proposal" | applied: names branch `windows/2026-12-19-intoff`, pushed, not merged |
| 18 | HANDOFF open defect: test daemon outliving a run | applied: removed; closed by run-all's last step (`scripts/e2e/leftovers.sh` fails on a process the tests started, RULES 19, 136) and test-guard's kill after a time limit |
| 19 | HANDOFF v0.10.0 hash correct | dropped: the auditor found it correct |
| 20 | HANDOFF holds dated progress (PW list) | left: the PW list stays; the gate's test `reftest::every_scene_has_a_windows_frame_or_a_line_in_pw` reads backticked frame names from it (RULES 142), so cutting it needs a code check this stage does not do. HANDOFF is 95 lines; the always-read total fell from 23852 B to 23014 B by the other cuts |
| 21 | OPERATING one-hour soak repeats dev-commands | applied: criteria kept in OPERATING, command, lid, engine, verdict only in dev-commands |
| 22 | protected-area list and stable rule copied in five places | applied in part: OPERATING "Limits" points to CLAUDE.md; STAGES stable bullet reworded; the other copies are one-line statements and stay |
| 23 | pitfalls repeats the `pgrep -f` self-match | applied: the second copy removed |
| 24 | pitfalls says pre-commit waits until killed on Git Bash | applied: the line removed (superseded by the heavy.ps1 line since 043163c); dev-commands "Windows: not run yet" left, not checkable here |
| 25 | pitfalls about builds no longer installed | left: windows open since 2026-12-07 and their daemon are still 0.8.0 (HANDOFF), so the pitfalls still apply |
| 26 | `tools/mirror-dropbox.sh` missing | dropped: it exists as `tools/mirror-dropbox.sh` in the parent repository (beside `haetty/`), which push.sh and check-docs both resolve |
| 27 | CLAUDE.md "run tools/hooks/pre-commit" needs hooks installed | dropped: `tools/hooks/pre-commit` is a tracked script that runs by hand; installing only makes git run it |
| 28 | CLAUDE.md "no cache files, jq or flock" too wide | applied: the clause removed from CLAUDE.md (RULES 12 holds it for haetty-cc and says so) |
| 29 | STAGES "Release (P4, P5, P6)" duplicates | left: the person's stage text; moving it is the person's call |
| 30 | STAGES order omits TS; obsolete R3 sentence | applied: TS added; sentence replaced by "The person gave them (2026-12-06)" |
| 31 | dev-commands test counts | applied: removed |
| 32 | dev-commands Windows check list not pruned | left: pruning needs each item checked against PW6's records |
| 33 | person-checks stale text | applied in part: item 7's "§6.0" and item 29's expectation rewritten; item 32 stays live (HANDOFF relies on it) |
| 34 | person-checks numbers skip | applied: noted in the header |
| 35 | RULES row 52 obsolete | applied: row and its section deleted; numbers keep a gap, noted in the footer |
| 36 | RULES row 9 omits the bench crate | applied: names `bench/engine-compare` (optional feature) |
| 37 | RULES rows 53-105 repeat pitfalls | dropped: the rows are the table's own data (the lessons tool reads their Rule cells); shortening them changes rules' wording |
| 38 | OPERATING vs RULES wording on a dirty main | applied: one wording, checked against `tools/stage/stage.sh` line 7 |
| 39 | dev-commands mentions WSL | applied: removed |
| 40 | waiting item 2 and pauli | applied: item 2 says pauli has run tests by hand (RULES 151) but has no CI |
| 41 | "current stable" section does not exist | applied: SELF-HOSTING names the "**Stable:**" bullet; HANDOFF already says so |
| 42 | harness attribution reminder conflicts with CLAUDE.md | left: no document fix; CLAUDE.md and RULES 43 stay the authority, the operator's harness text differs |
| 43 | pitfalls 8dd43d1-f17926a flake | left: the same bullet holds a pitfall still live, low priority |
| 44 | always-read byte budget | applied: see the report (CLAUDE.md 6527 B, total below 24000 with room for the protected-area check's pointer) |
| 45 | check-docs does not test the footer count | dropped: a code change; the footer is already compared with the rows by a test in `crates/haetty-cc/src/lessons.rs` |

## Questions moved here from `docs/waiting-for-person.md` (answered 2026-12-20: "모두 권고대로", the words above)

15. **Rakazo's names left in two documents** (2026-12-19, after "로드맵에 라카조 연동 있던거 같은데 그건 빼").
   - `docs/CONNECT.md` (lines near 182, 210 to 216, 228) tells how to connect Rakazo to the released interface;
     `docs/design/15-delegation.md` names it nine times in its body under a dated note at its head.
   - Recommended: keep both (a guide to a released feature; a design record). Other option: generalise the wording,
     and one docs commit follows.
16. **"One stage per session"** (2026-12-19, the docs audit).
   - CLAUDE.md and OPERATING.md say one stage per session; the person's later instructions ask a session to go on
     to the next task when one is done. The always-read documents contradict each other on this.
   - Recommended: the rule becomes "go on to the next stage when one is finished and recorded; stop at 40 % of the
     context", and the other sentences are brought into line. Other option: keep one stage per session.
17. **The Windows branches' name** (2026-12-19, the docs audit).
   - The documents name `checks/windows-<date>` in some places and `windows/<date>-<stage>` in others; the branches
     made since 2026-12-18 are all `windows/<date>-<stage>`.
   - Recommended: `windows/<date>-<stage>` everywhere. Other option: name the form you want.
19. **The rest of the docs audit** (2026-12-19; 45 findings in the always-read documents, reported, not applied).
   - Follows from 16 and 17: one docs stage applies them once those two are answered.


## The wider sweep: every instruction document (the person, 2026-12-20, verbatim)

> 지침용 md들도 전부 확인해서 지금 기준 적절하지 않은 지침은 제거해 주세요. 지금 하는 19번 문서 정리 단계에 함께 넣어, 항상 읽는 문서(CLAUDE.md, HANDOFF, OPERATING, RULES, STAGES 공통 규칙, NORTH-STAR 등)뿐 아니라 세션이 따르는 지침 문서 전부를 대상으로 해 주세요. 낡았거나 지금 상태와 맞지 않거나 서로 모순되는 지침은 지우고, 지운 것은 history 기록에 항목·이유와 함께 남겨 주세요. 보호 영역 규칙과 내가 직접 정한 규칙(커밋 명의, Co-Authored-By 금지, 코드 주석 금지, stable·태그·서명·릴리스는 내 몫)은 지우지 말고, 애매한 것은 지우지 말고 목록으로 보고해 주세요.

Covered: haetty/CLAUDE.md, docs/HANDOFF.md, OPERATING.md, RULES.md, STAGES.md (common rules, PQ and R/T/D texts, PW), NORTH-STAR.md, SELF-HOSTING.md, dev-commands.md, person-checks.md, pitfalls.md, waiting-for-person.md, code/README.md, code/scripts.md, scripts/e2e/README.md (by search for WSL, HANDOFF sections, one-stage rules, candidate and version statements), and agents/worker-fast.md, hosts/, templates/, MANIFEST.md (searched for the stale phrases; nothing found). agents/worker-readonly.md was not touched. The long docs/code/*.md files (reference text, not instructions) were searched only for the same phrases. This is a search-based sweep, not a line-by-line read of 1.5 MB.

### Removed or corrected

| File and place | Instruction removed | Reason and evidence |
|---|---|---|
| CLAUDE.md, Autonomous work | "After a pushed stage, start the next ... without asking" | replaced by the 2026-12-20 rule (finished and recorded stage, 40 %) |
| CLAUDE.md, Not deleted (Tags) | "The release's CHANGELOG section says Windows: verified / unverified / known problems" | held by `tools/release.sh` (RULES 46), which refuses without that line; the rule stays in RULES |
| CLAUDE.md, Judgement | "no cache files, jq or flock" for hooks | RULES 12 enforces it for `crates/haetty-cc` only; `tools/heavy.sh` uses flock (RULES 39) |
| STAGES.md, "How stages run" | "One stage per session ... A small docs-only stage may be followed by the next one" | contradicted CLAUDE.md and OPERATING; one rule now |
| STAGES.md, common rules | "One stage is one session." | same |
| STAGES.md, common rules, Stable | "Installing, replacing ... are the person's" | contradicted the 2026-12-13 replacement rule (CLAUDE.md, RULES 17) |
| STAGES.md, R/T/D | "Without them the session does not go on to R3" | the approvals were given 2026-12-06 (R2 record) |
| STAGES.md, token tools | "the e2e ones are waiting-for-person.md 11" | item 11 is the Windows tailnet listener |
| STAGES.md, overnight soak | "push a result summary to `checks/windows-<date>`" | decision 17: `windows/<date>-<stage>` |
| STAGES.md, PQ | "PW is done now" | PW's state is HANDOFF's PW list; the text read as finished |
| RULES.md, row 52 and its section | an "Obsolete" row | its own text says the line was deleted; the number is not reused |
| RULES.md, rows 122, 123, 132 | "until then no stage ... windows/* merges"; "never code"; `checks/windows-<date>` | contradicted rule 4, HANDOFF and 2026-12-02 decision; pointer to a heading that does not exist |
| OPERATING.md, "The one-hour soak" | command, lid, engine, verdict text | the same text is in dev-commands "One-hour soak" |
| OPERATING.md, Limits | the protected-area list copy | CLAUDE.md "Not deleted" is the list; a pointer remains |
| HANDOFF.md, Open defects | test daemon outliving a run | closed by `scripts/e2e/leftovers.sh` (run-all fails on leftovers, RULES 19, 136) |
| dev-commands.md | `checks/windows-*` as the place Windows results go; "real Claude Code before and after a change" for haetty-headless; test counts; "WSL" in the isolation list and in the heavy-jobs list; the pointer to waiting item 11 | Windows PC pushes `windows/*`; a real claude run needs the stage's approval (CLAUDE.md); counts drift; WSL is gone from the Windows PC (OPERATING, 2026-11-27) |
| SELF-HOSTING.md | `\\wsl.localhost` dev-run path; "cross-compiled in WSL"; "Record it in HANDOFF"; "current stable" section; wrong CLAUDE.md heading | no WSL; the Windows build is cross-compiled on Linux; dated records go to docs/history (CLAUDE.md); HANDOFF has a "Stable:" bullet |
| pitfalls.md | "pre-commit waits until killed" on Git Bash; the second `pgrep -f` copy | superseded by the heavy.ps1 line (since 043163c); duplicate |
| person-checks.md | "open, §6.0"; "Expect GUI-TABS FAIL for 63822de" | §6.0 does not exist; an old commit's expectation |
| NORTH-STAR.md | "In `main`, in the 0.11.0 candidate", "stable is still 0.9.0", the candidate's next steps, waiting items 4, 5, 8, 9 | 0.11.0 is published (tag `d420be3`) and stable on kramers (HANDOFF); items answered (decisions record) |
| waiting-for-person.md, item 2 | "documents name no pauli CI" | RULES 151 and pitfalls record tests run on pauli |

### Left for the person (unsure; not removed)

- OPERATING "Not done yet": "a second session that runs one stage from this file alone (the two-stage test in a dev instance)"; it may be moot after the new session rule.
- scripts/e2e/README.md lines 59 to 84: the WSL way of building Windows test executables, marked "the older one" but still described; the Windows PC builds natively.
- pitfalls.md WSL lines (Noto Sans Symbols 2; "the dev machine, the Windows and WSL ones"): facts about WSL, harmless.
- STAGES.md "Release (P4, P5, P6)" (finding 29) and the Windows check list in dev-commands (finding 32).
- RULES rows 101 and pitfalls for daemons older than PI or 0.8.0 (old windows still run 0.8.0).
- dev-commands "Windows: not run yet" for the hooks.
- person-checks item 32 (A7 on kramers, still live per HANDOFF).
- docs/code/*.md and docs/design/*: not read line by line.
