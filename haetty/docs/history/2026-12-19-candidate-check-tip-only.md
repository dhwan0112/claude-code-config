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
