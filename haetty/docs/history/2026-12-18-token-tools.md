# P9: the token tools in the dev scripts (2026-12-18)

Item of stage P9 ([STAGES.md](../STAGES.md)): "long output the `haetty run` way, polling waits replaced by `haetty wait`.
Compare the number of screen lines one gate run prints, before and after." Base `3d52c60`. Nothing was built with cargo
and no real gate, e2e script, check-range or candidate check ran in this session.

## What "the `haetty run` way" is, and the constraint

`haetty run -- COMMAND` ([code/haetty-gui.md](../code/haetty-gui.md), `run.rs`) keeps the whole output in a log and
prints the exit code, the time, the log's path, the first ten error and warning lines and the last ten lines, each cut
at 200 characters. `haetty wait` waits for one thing (a PID, a file's text, a screen, an event, a worker) and prints
one line.

The dev scripts cannot call the binary: the gate runs on a fresh checkout before anything is built, the person's
stable haetty must never be called, and a dev build may not exist or may be older than the script. So the idea is
applied in shell: output to a log file, a bounded summary and the log's path on the screen.

## Built

- `tools/gate-summary.sh` (new): `LOG` summarizes a gate log; `--run LOG -- COMMAND` runs the command with its output in
  the log, summarizes and returns the command's exit status. `HAETTY_GATE_VERBOSE=1` prints the whole log instead.
- `scripts/gate.sh` runs itself through it (`HAETTY_GATE_INNER=1`); the whole output is in
  `$HAETTY_TEST_TMP/gate-last.log`. A pass prints 7 lines: the step count and the log path, the sums of `cargo test`
  and of the self-tests' `TOTAL` lines, the `docs:` line (the always-read budget, which is read at every stage), the
  four stripped sizes on one line, the linkage counts, `GATE fail=0`. A failure prints each failed step's header, its
  first 10 lines (without `test result: ok` lines), a cut note with the log path and its `GATE STEP FAILED` line, then
  the first line, the names of the failed steps, the cargo test sums and `GATE fail=N`.
- `tools/stage/c.sh` shows what the gate prints (the last 40 lines; the extra grep of failure lines only for an
  unbounded gate) and writes `gate-last.log` only when the gate did not (the fallback `g.sh`, an older `gate.sh`).
- `tools/check-range.sh`: a failing fmt or clippy step names its saved output (`…fmt.log`, `…clippy-linux.log`,
  `…clippy-windows.log`), as a failing test already did. Passing lines are unchanged.
- `tools/test-gate-summary.sh` (new, in the gate): 58 checks; `tools/test-check-range-store.sh` gained 5 (52).

Lines other scripts and docs read are kept: `GATE fail=N` (last line, `c.sh` reads `^GATE fail=N$`), `GATE STEP FAILED:
NAME` (`c.sh`, `stage.sh start`'s grep for `GATE`; a failed step's line is always shown, also when its other lines are
cut), `NOT COMMITTED`, `TOTAL` and `NOT PUSHED` (push.sh and check-range, untouched), `unit tests:` (the pre-push hook,
untouched). `grep` over the repository found no other reader of the gate's lines; the history records quote old output
only. The gate's exit status is as before (the steps' own; a failing gate still exits 0 unless a step exits early).

## Measurements (screen lines and bytes)

The success path is the real gate log of 2026-12-18 (`/var/tmp/htt/gate-last.log`, 112 lines) run through the new
summary. A failing log was made from it by inserting a 40-line fmt diff and a failing test (a fixture, not a real
failure). "c.sh before" is the old `c.sh`'s own filtering (`tail -24` plus up to 12 lines of `FAILED|panicked`) applied to the same logs.

| Command | Before | After |
|---|---|---|
| `scripts/gate.sh`, pass | 112 lines, 8415 B | 7 lines, 491 B |
| `scripts/gate.sh`, fmt and test fail (fixture) | 158 lines, 11092 B | 22 lines, 1106 B |
| `tools/stage/c.sh`, pass | 25 lines, 1356 B (the real `c-fc-3.out`: 27 lines, 1499 B with 3 hook and commit lines) | 8 lines, 517 B (real run: about 10 lines, 660 B) |
| `tools/stage/c.sh`, fail (fixture) | 30 lines, 1578 B, the fmt diff scrolled out of the tail | 23 lines, 1120 B, with the failed steps' own lines |
| `tools/stage/stage.sh finish` | 12 lines, 607 B (`fc-finish2.out`) | unchanged: already bounded (push.sh greps `TOTAL`, one check-range line) |
| `tools/check-range.sh`, pass | one line per commit and the `TOTAL` line | unchanged |
| `tools/check-range.sh`, a failing step | the line, no saved output for fmt and clippy | the line plus about 100 B for the log path (2 failing commits: 7 lines, 741 B → 7 lines, 880 B, fake cargo) |

The step "gate.sh, fail" is a fixture; the numbers of a real failure depend on what fails. Measured by
`tools/gate-summary.sh` on the logs and by the self-test's fakes; the real `c.sh` and `stage.sh` were not run.

## Waits: decided, not changed

Polling in a script prints nothing, so it costs no tokens; what a replacement gives is a plain intent and a limit, and
`tools/check-waits.sh` already forces a limit (`haetty_reap SECONDS PID`, `kill -0`). By site:

- `tools/heavy.sh` (`flock -n` over slots, `sleep 2`): waits on a lock, which `haetty wait` does not know; it must
  work without a binary and on a fresh checkout. Stays.
- `tools/candidate-check.sh` (hold loop: the holder's `SLOT` line or its death, `sleep 2`; slot release: PID
  waits of 10 s, `sleep 0.2`): two conditions at once (`haetty wait file` cannot also watch the holder), runs before any
  step has built a binary. Stays.
- `scripts/test-guard.sh` `haetty_reap`: the shell form of `haetty wait pid` by design (CLAUDE.md names both). Stays.
- `tools/dev-run.sh` (40 × 0.25 s for the dev daemon's socket): a binary exists there (it was just started), but
  `--no-build` may run an older one without `wait`, and the loop is silent and bounded (10 s). Stays.
- `scripts/e2e/*.sh`: 582 `sleep` calls, most pacing xdotool; the polling ones (`waitlog` ×9, sshd's "Server
  listening", window focus) could use `haetty wait file`. Converting them cannot be checked without a screen and a
  pass of `run-all.sh`, which this session did not run. Not built: `docs/waiting-for-person.md` 11.

## Not done, and why

- `tools/gate.ps1` (the Windows gate): not changed; Windows not run here. It still prints its own long output.
- `tools/stage/g.sh` (the fallback gate, for a checkout without `scripts/gate.sh`): not changed.
- The e2e polling (above): needs the person's decision and a run.
- `tools/candidate-check.sh` already writes each step's output to `$O/STEP.log` and prints two lines per step: nothing
  to change. `run-all.sh` already prints only `FAIL`, `TOTAL` and `SKIP` lines.

## Checks run

`tools/test-gate-summary.sh`: TOTAL gate-summary: 58 passed, 0 failed. `tools/test-check-range-store.sh`: TOTAL
check-range-store: 52 passed, 0 failed. Also `test-candidate-check.sh` (15), `test-check-waits.sh` (24),
`test-check-docs.sh` (14), `test-check-comments.sh` (60), `test-msg-check.sh` (8), `test-known-gate-judge.sh` (11);
`tools/check-comments.sh`, `check-waits.sh`, `check-exec.sh`, `check-docs.py` (always-read 23906 B), shellcheck
`-S warning -x -P SCRIPTDIR` on the changed scripts: clean.
Broken on purpose, the new checks fail: the `GATE STEP FAILED` line dropped from a cut step (2 fail), the sizes shown
on failure, `--run` writing no log (4), `--run` losing the exit status (2), the wrapper removed from `gate.sh` (2), the
gate's log moved (1), `c.sh` always overwriting the gate's log (1), `c.sh` unbounded (1), the clippy log not saved (1).

## Decision (2026-12-18)

Waiting item 11 (the e2e scripts' polling waits): the person decided "11-13 권장안대로", the recommendation: no change;
the polling loops in `scripts/e2e/*.sh` stay. The item left `waiting-for-person.md`.
