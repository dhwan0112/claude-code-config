# 2026-12-19: a simpler candidate check (the result version, the tip-only mode)

## The measurement

The 0.11.0 candidate check spent 8 hours in `tools/check-range.sh haetty-v0.10.0..COMMIT`: it checks out each of the 128
commits of the range and runs `cargo fmt`, clippy for Linux and for Windows and the whole test suite on each, about 3.7
minutes a commit. The result store of stage FC ([2026-12-18-fc.md](2026-12-18-fc.md),
[2026-12-16-faster-candidate-check-proposal.md](2026-12-16-faster-candidate-check-proposal.md)) held results only for
commits made after it existed, so almost every commit was built.

The person, on 2026-12-19, to the proposal below: "커밋을 하나하나 보지 말고 검사 돌려서 문제가 되는 부분만 확인할 수
있게 못하나" (could the check not look at the commits one by one, run the check, and look only at the part that is a
problem), and then "간소화 지금 진행해줘" (do the simplification now).

## Step 1: the result version replaces three hashes

The store's key held the SHA-256 of `tools/check-range.sh`, `tools/known-gate-judge.sh` and `scripts/test-guard.sh`. The
hashes protected one thing: a pass stored by a weaker script must not be believed by a stronger one. They also threw
every stored result away at every edit of those scripts, a comment-free formatting change included, and a candidate
check needs those scripts to stay as the candidate has them (RULES #173), so the edits come exactly before it.

The key now holds the toolchain versions, the code state, `result_version` (a number in `tools/check-range.sh`), the
options that change what is run (Windows clippy, tests) and the machine name. The number takes the job of the hashes:
whoever changes what a commit is checked for raises it in the same commit (rule in `docs/code/tools.md`). Forgetting is
the risk that the hashes closed; it is a judgement, written into RULES #174. Stores under the old key miss once; there
is no migration. `tools/test-check-range-store.sh`: an edited script is still a hit, a raised version is a miss (it
failed 5 checks against the old key first).

## Step 2: the tip-only mode

`tools/check-range.sh --tip-only`; `tools/candidate-check.sh` gives it by default and `--every-commit` takes it away.

- The last commit of the range gets the full checks, fresh (its code state is never read from the store). Every other
  commit gets, in order, a stored pass, the result of the commit before it when only documents changed, or the light
  checks: `LIGHT (…)` on the line, never PASS. The light checks run for every commit but the last, also for those with a
  stored pass (the store does not hold them): `tools/stage/msg-check.sh` on the commit's message, author and committer
  (called from a scratch repository on a branch of its own, so the branch rules of the current checkout do not apply),
  and `tools/check-comments.sh` of the commit's own tree in one scratch worktree that is moved from commit to commit
  (no build; one run per code state; skipped with a visible note for a commit that has no such script).
- The protected-area boundary: no script checks it. `tools/hooks/`, `tools/stage/` and the gate were read; the only
  hits for "protected" are the test guard's real-home folders and the E2E counters. RULES #23 has the enforcement
  `none`. A check would need (1) a list of the protected paths and symbols in a file of its own (`report.rs`,
  `Daemon::message`, `Daemon::input`, the permission path, the settings haetty injects, DESIGN §2 and the reference
  frames, the stable install), which today lives only as prose in CLAUDE.md, (2) a rule for what a commit that touches
  one must say ("protected area, approved"), and (3) the person's decision on both. None was invented.
- A failing tip is bisected with the full checks: the first commit, then halving the open part, at most
  ceil(log2 N) + 3 probes (the first commit, the halvings, one probe of the neighbour of the commit found to see that
  the failure goes on). A commit whose failure is listed in `tools/known-gate-failures` counts as passing. Each probe
  is printed and stored; the result is `FIRST FAILING for STEP`, "the first commit of the range" or `NOT MONOTONIC`.
- The total line: built, from the store, light only, same code as the one before, bisection probes, failing, known.

### What is lost

The candidate check no longer builds the commits between the previous tag and the tip. A middle commit that does not
build, fails clippy or fails a test is found only when the tip fails for it (the bisection then names it), or if the
commit was checked on its own when it was pushed (`tools/stage/push.sh`, which `stage.sh finish` runs, checks every
commit it pushes: RULES #28). A middle commit that failed and was repaired by a later one is not seen at all, and
bisecting an old bug in a release may land on such a commit. RULES #27 ("every commit passes on its own") is held by
the stage scripts, not by the candidate check.

### How to get the old behaviour

`tools/candidate-check.sh --every-commit PREVIOUS-TAG COMMIT OUTDIR`, or `tools/check-range.sh RANGE` without
`--tip-only`: every commit is built, stored results are used as before.

### Verification

`tools/test-check-range-tip.sh` (29 checks) and `tools/test-candidate-check.sh` (18); fail-first for the bisection:
with its halving step replaced by `lo=$mid`, 7 checks failed. No real range was run: the duration below is an estimate.
The first real run on 0.10.0..0.11.0 may report light failures that the old way never looked at (a commit of another
identity, a comment in code); `tools/known-gate-failures` has no step names for them.
