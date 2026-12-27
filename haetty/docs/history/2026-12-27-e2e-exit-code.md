# 2026-12-27: e2e scripts exit non-zero when they count a failure (E2EX)

Worktree `~/projects/claude-code-config-wt/E2EX` on `haetty/e2e-exit-code` from `main` `977d5942`. The coordinator
gave this session the fix; the person approved making the new self-test executable and running it, then committing
and pushing the branch (not merging it).

## The case

Batch 1's second run-all on pauli (`4b5431c6`, 18:20 to 18:53) had three scripts with failures: `coordinator.sh`
(22 passed, 2 failed, the same as the first run: the new default font moves the fixed click), `held.sh` (12 passed,
2 failed; the first run 14 passed) and `messages.sh` (32 passed, 3 failed; the first run 35 passed). pauli's
`sar -q` showed a 5-minute load of 9.37 on 12 CPUs at 18:40, when the two ran. run-all's leftovers line said
"3 script(s) failed: their run directories are kept (0 new)": the logs of those 5 FAILs were gone, and the
failures could not be read.

Why: run-all counts a script as failed from its FAIL lines, but test-guard keeps a run folder only when the script
exits non-zero. 27 scripts in `scripts/e2e` ended on their `echo "TOTAL …"` line, which exits 0 whatever it counted,
so the EXIT trap removed their folders.

## The change

- The 27 scripts end on `exit $((F > 0))` (`design-2-3.sh` and `regression.sh` on `exit $((fail > 0))`, their own
  variable). bash keeps that status through test-guard's EXIT trap, which does not call `exit` itself.
- `tools/check-e2e-exit.sh`, a gate step after the e2e home step: a `scripts/e2e/*.sh` whose TOTAL line counts through
  a variable must end (last non-blank line) on `exit $((VAR > 0))` or `[ $VAR = 0 ]` with that variable; a TOTAL line
  with a literal "N failed" must be followed on its line by `exit 0` when N is 0 and a non-zero exit otherwise.
  Before the change it named the 27 scripts; after it, none.
- `tools/test-check-e2e-exit.sh`, 16 cases: the endings that pass and fail, another script's variable, an exit on the
  passed count, a TOTAL line in an EXIT trap, a step after the TOTAL line, the literal skips, run-all's form (it only
  reads TOTAL lines), the repository's own scripts, and two runs of a small script under the real test-guard with
  `HAETTY_TEST_TMP` in the run folder: with 1 failed it keeps 1 `haetty-run.*` folder, with 0 failed it keeps none.
- A separate tool and not a case of `check-e2e-home.sh`: `haetty/e2e-config-iso` (`209ce47`, not on `main`) changes
  that file.
- RULES row 180 and a pitfall line. No Rust change, no protected path, no Windows script (`scripts/e2e/windows` is not
  read by the check).

## Checks

- `HAETTY_TEST_TMP=/tmp/haetty-test bash tools/test-check-e2e-exit.sh`: 16 passed, 0 failed. Its test-guard swept
  78 old folders of `/tmp/haetty-test` (older than 24 h with no live owner), as every guarded run there does.
- No xvfb run of a real e2e script: no new heavy job on kramers while batch 1's gate run uses pauli. The two
  test-guard cases run the same keep and remove code that the e2e scripts use.

## Second commit: a function that prints the TOTAL line and exits

The devices session's new `scripts/e2e/remote-start-refused.sh` (`haetty/remote-start-refusal-test`, not pushed yet)
defines `end() { echo "TOTAL remotestart: $P passed, $F failed"; exit $((F > 0)); }` and ends on `end`: it exits
non-zero on a failure, and the first check refused it. The check now also takes, as the last line, the name of a
function whose definition line prints the TOTAL line and then runs `exit $((VAR > 0))`, and a last line that is
itself the TOTAL line followed by `; exit $((VAR > 0))`. Five new self-test cases (21 in all): the function ending
and the one-line ending pass; a function without the exit, a function exiting on the passed count, and a step after
the call fail. With the first commit's check, the two new passing cases fail (19 passed, 2 failed, and the self-test
kept its own run folder); with this one, 21 passed. `remote-start-refused.sh` passes; the batch tip's
`scripts/e2e` (without this branch) still shows the same 27 scripts.
