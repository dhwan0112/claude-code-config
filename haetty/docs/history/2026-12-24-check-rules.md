# 2026-12-24: fewer repeated checks (the person's rules), documents changed, scripts left as they are

The person, 2026-12-24: "검사 또 백시간해라 응?" (running the checks for a hundred hours again?), "아예 md들을
손보던가" (fix the md files once and for all). The rules:

1. Each commit runs only the tests related to what it changes.
2. The full window tests (`scripts/e2e/run-all.sh`) run once, right before the merge into `main`.
3. A commit that changes only documents does not run the gate or the window tests again.
4. Nobody waits while a check runs; the next development starts meanwhile.

Kept as they were (the person): the release candidate check (`tools/candidate-check.sh`, RULES #45, #145, #173–#175,
SELF-HOSTING "Releases") and the protected-area approvals.

Branch `haetty/check-rules` from `origin/main` `8a9481b`. Documents first; then, on the person's word of 15:05 KST ("셋 다
먼저 고쳐 줘": `c.sh`, T1 and `stage.sh start`, before G2), those three scripts too.

## Sentences changed

| Where | Before | After |
|---|---|---|
| CLAUDE.md "Autonomous work" | go on to the next in HANDOFF's order in the same session, without asking | go on to the next in HANDOFF's order without asking, not waiting for running checks |
| OPERATING "One stage" 3–5 | check the changed crates (fmt, clippy, the covering tests); `c.sh`: the gate, then the commit; `stage.sh finish`: fast-forward, check-range, push | each commit: layer 1 and the tests of what it changes, documents only: layer 1; once before the merge, on the tip: `c.sh` (the gate), `check-range --tip-only`, run-all if code changed, then `finish`; nobody waits for a running check |
| OPERATING table, `c.sh` | the gate, then the commit | the same, "(before a merge)" |
| OPERATING "Windows" | the Linux gate on the merge, check-range, run-all and both engines' short soaks | once on the merge: the gate, `check-range --tip-only`, run-all (the short soaks stay the candidate check's) |
| SELF-HOSTING step 6 | Before a push: the gate on each commit and check-range | Before the merge into main, once: the gate, `check-range --tip-only`, run-all; before that only related tests, documents layer 1 |
| SELF-HOSTING "Coordinating workers" 5 | fast-forward, and gate the result | fast-forward, and run the tests of what it changed (the gate comes once, before main) |
| dev-commands "Commits and reference frames" | every commit passes the full gate on its own; before every push check-range of each commit | each commit layer 1 and its tests, documents layer 1 alone; once before the merge the gate, `check-range --tip-only`, run-all |
| dev-commands "Layered checks", layers 2 and 3 | layer 2 for every push changing `haetty/`; layer 3 at `c.sh`, `push.sh`, a tag | layer 2 for pushes changing more than documents (the hook does not yet: below); layer 3 once before the merge and before a tag |
| STAGES "How stages run", PQ "Common rules" | the gate and check-range; each commit passes the gate on its own, check-range before a push | each commit its related tests; the gate, `check-range --tip-only` and run-all once before the merge; nobody waits |
| RULES #22, #27, #28, #160 | the full gate per commit, check-range per push, layer 2 for every `haetty/` push | the new rules, with the scripts' remaining old behaviour named in the enforcement column |
| `docs/code/tools.md` (`check-range.sh`, `c.sh`, `push.sh`) | every commit passes the gate alone; check-range "before a push" | once before the merge with `--tip-only`; `push.sh` still runs it at every push |
| waiting-for-person 27 | T1 open | T1 answered by rule 3 |

Not changed: the stage texts of finished stages in STAGES (P4 to PR: the person's words of their time, which no stage
reads as a rule now); HANDOFF (its "kramers runs the Linux gate, check-range and run-all on such a branch and merges it"
already matches rule 2); the candidate check everywhere.

## The three scripts changed (the person, 2026-12-24 15:05 KST: "셋 다 먼저 고쳐 줘")

| Script | Before | After |
|---|---|---|
| `tools/stage/c.sh` | the whole gate before every commit | by the staged tree: code as `HEAD`'s → the document checks and the tests that read those documents (`tools/stage/doc-tests.tsv`: `docs/RULES.md` → `haetty-cc` `lessons::`, `docs/HANDOFF.md` → the reftest of the PW list, `docs/vtdiff/` → `haetty-vtdiff`); a `haetty/*` branch → the pre-commit checks, `cargo test -p` of the changed crates, the self-tests of changed tools; elsewhere (main) the gate, as before, with its pass recorded. The message, protected-area and comment checks run as before, first |
| `tools/stage/stage.sh start` | the HANDOFF line (gate), push, then the worktree | the worktree first, then the HANDOFF line on main (a documents commit), the new branch fast-forwarded to it, then the push |
| `tools/stage/stage.sh gate` (new), `finish` | `finish` merged whatever `c.sh` had gated | `gate` runs the gate once on the clean tip and records the pass (`tools/stage/gatemark.sh`, `$HAETTY_WORK/gate-pass/`, keyed by the tip's `haetty/` tree); `finish` refuses a tip without a pass (RULES #22), and for documents committed after a pass runs their checks |
| `scripts/gate.sh` | — | `stage` added to the list of self-tests (`tools/test-stage.sh`, 36 cases, in a scratch repository with a fake cargo and gate) |

Measured (kramers, 2026-12-24, both heavy slots shared with other sessions' builds; before = the gate through `c.sh`,
[2026-12-22-rel12.md](2026-12-22-rel12.md)):

| Commit | Before (whole gate) | After |
|---|---|---|
| a documents commit | 747 s | the documents commit of this record: see the merge record of this branch |
| a code commit on a stage branch (here: scripts, their self-tests and documents) | 477–575 s | `34efb6a` 305 s (light: `test-stage.sh`, the document checks, `haetty-cc` `lessons::` from a cold target); `bfa4c9a` 208 s (light: `test-gate-summary.sh`, `test-stage.sh`; heavy-slot waits included) |
| the gate, once on a branch's tip | per commit | 1880 s on `34efb6a` (failed one self-test, fixed by `bfa4c9a`), then once more on the final tip |
| run-all, once before the merge | per merge | 2918 s on `34efb6a`, 0 failing scripts; not repeated for `bfa4c9a`, which changes two shell scripts no e2e script runs |

The first gate on `34efb6a` failed in `test-gate-summary.sh`: its `c.sh` cases use a scratch repository without a
`haetty/` folder and make its first commit, which the new `c.sh` took for a documents commit. `bfa4c9a` gives a first
commit and `HAETTY_COMMIT_MODE=gate` the gate.

## Left as they are (not among the three)

| Script, line | What it still forces | Change | Saves |
|---|---|---|---|
| `tools/stage/push.sh:7` `tools/check-range.sh origin/main..HEAD` | check-range at every push, each code commit of the range built | add `--tip-only` (RULES #175's mode; documents commits already reuse the store) | 3.7–5.8 min for each code commit but the tip (a merged branch: 623–1731 s now) |
| `tools/hooks/pre-push.sh:14` `git diff --quiet "$base" "$lsha" -- .` | layer 2 (workspace build, unit tests) for a documents-only push, also the in-progress line's push at `stage.sh start` | `-- . ':(exclude)docs' ':(exclude)*.md'` | the build and unit tests of a documents push (not measured alone) |
| `tools/stage/e.sh:3` `export CARGO_TARGET_DIR="$HAETTY_REPO/haetty/target"` | every stage script builds into the main checkout's target, so two sessions share it (RULES #97) | `${CARGO_TARGET_DIR:-…}` | no time; avoids one session's build invalidating another's |
| run-all before the merge | no script runs it; OPERATING step 4 names it | a step in `stage.sh gate` when code changed | — |

## Choices made

- `--tip-only` for the pre-merge check-range: rule 1 judges each commit by its related tests, and the tip-only mode
  already exists, with its loss written down (`docs/code/tools.md`: a broken commit in the middle is found only
  through a failing tip).
- The short soaks are taken out of the Windows merge: they repeat what every candidate check runs (rule 2 names
  run-all alone before the merge), and the candidate check keeps them.
- Waiting item 27's T1 is marked answered by rule 3; T2–T5 concern the candidate check, which stays, so they remain
  open.

## Incident: a commit message on `main` taken from this branch's self-test

`cab1c58` on `origin/main` (2026-12-24 15:30:04, the G2 session's `stage.sh start G2`) carries the message "HANDOFF: in
progress - stage s3 / Remaining: rest" while its change is G2's own in-progress line. `stage.sh start` wrote its
message to the fixed path `/tmp/stage-msg.txt`, and `tools/test-stage.sh`, run inside the gate on `34efb6a` at the same
minute, wrote its own scratch stage's message to that same path between G2's write and G2's `c.sh`. Only the message
is wrong; the tree is G2's. Pushed history is not rewritten (RULES #30): recorded here. Fixed before the
merge: `stage.sh start` writes its message to its own `mktemp` file and removes it; the self-test runs with `TMPDIR` in
its run folder and checks that nothing named `stage-msg.*` is left there.
