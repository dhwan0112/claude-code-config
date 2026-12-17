# 0.10.0: the seventh candidate check and its re-judgement (2026-12-16)

## What happened

The seventh candidate check of `04b1b9b` (the tip of `rel/0.10.0`: `main` at `55845b7` plus the 35 named-test
lines approved on 2026-12-16) ran from 11:12 to 22:22 on kramers (`/var/tmp/haetty-cand/c7.out`,
`/var/tmp/haetty-cand/0.10.0-c7/`).

- run-all, soak-ghostty, soak-native, the soak verdict, install, release: exit 0.
- check-range `haetty-v0.9.0..04b1b9b`: 215 commits, 4 failing, 35 known. Verdict `CANDIDATE 04b1b9b: FAIL: check-range`.
- The 4: `ffaece0`, `7cb9273` (same code), `7f27c97`, `b2132f4` (same code). Each fails only
  `a_second_request_within_five_seconds_kills_what_ignored_the_first_and_a_plain_child_ends_at_once`
  (`tests/procs.rs:221`, "SIGKILL ends it"); every other test binary of those builds gave `ok`. It is the
  process-end test whose cause (`/proc` state `X` read as alive) `55845b7` fixed.

## Why the four counted as failing

The session started `tools/candidate-check.sh` from the main checkout. check-range reads
`tools/known-gate-failures` beside the script, so it read `main`'s list, which has none of the 35 lines approved for
`rel/0.10.0`. The log shows it: the four FAIL lines carry no "listed for" note, which check-range prints whenever
the commit has a line. The launch command itself was not recovered; the cause is inferred from the log and from
the two lists. The session's mistake, not a defect of the candidate.

## The re-judgement

The stored test output of the two builds (`check-ffaece0.test.log`, `check-7f27c97.test.log`) was judged again with
`known_unlisted` (`tools/known-gate-judge.sh`, in bash) against `rel/0.10.0`'s list: each of the four has its line
`test=a_second_request_…`, the only failing test is that one, the tests built and gave results, no other step
failed. Result: KNOWN for all four, so 0 failing, 39 known. `main`'s list is a subset of `rel/0.10.0`'s (0 lines
only in `main`, 35 only in `rel/0.10.0`), so the other 211 results are the same under either list. Nothing was
rebuilt.

## Decision (the person, 2026-12-16, verbatim)

> 사용자 답: "재판정 인정". 7차 검사 저장 결과를 rel/0.10.0의 예외 목록으로 다시 판정한 결과(실패 0, 알려진 실패 39)를
> 0.10.0 릴리스 근거로 인정합니다. 이 판단과 경위(main 체크아웃에서 실행해 main 예외 목록을 읽은 것)를 결정 기록에
> 남기고, 태그·서명·release.sh 명령을 최종 확인해 waiting 1번에 정리해 두세요. 태그·서명·공개는 사용자가 직접 합니다.

The re-judged result (0 failing, 39 known) is the check-range result for tagging `04b1b9b`. This is narrower than
the tag rule's wording (a check-range run that ends with 0 failing) and holds for this release only.

## Follow-up

- Stage FC (after 0.10.0): the candidate check takes the list of the commit it checks, or refuses to start when the
  list beside the script differs from the candidate's; a second such mistake must not be possible
  (`encode-in-structure`).
- The tag, the signature and the published release: see "Released" below.

## Released (2026-12-17)

The person pushed the tag and published the release themselves and said so ("릴리즈 했음", 2026-12-17); this closes
item 1 of `waiting-for-person.md`. The tag push had been refused twice by the pre-push hook before that (it compared
the tag object with HEAD, fixed in `533281f`; its build inherited git's hook variables, fixed in `f579576`).

Read back by the session the same day, nothing changed:

- `git ls-remote --tags origin`: `refs/tags/haetty-v0.10.0` = `60e58d8` (annotated), `^{}` = `04b1b9b`.
- `gh release view haetty-v0.10.0`: published 2026-12-17T09:38:55Z, not a draft, not a prerelease, marked Latest; four
  assets: `haetty-0.10.0-x86_64-linux.tar.gz` (5631332 B), `haetty-0.10.0-x86_64-windows.zip` (5279496 B),
  `manifest.json`, `manifest.json.minisig`.
- The four downloaded assets: `minisign -V` with `assets/update/haetty.pub` verifies `manifest.json`; the manifest
  names version 0.10.0 and commit `04b1b9b`, and both archives have the sha256 it lists; all four files are
  byte-identical to `release-0.10.0/` on kramers.
- Not verified: the archives were not unpacked or run; `haetty update` against the published release was not tried;
  the stable install on kramers is still 0.9.0 (replacing it needs the strict check and the person's OK).
