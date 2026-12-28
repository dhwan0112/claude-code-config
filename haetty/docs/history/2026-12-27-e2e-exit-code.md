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

## Third commit: the independent read's points

The SB session on the Windows PC read `997637b4` (reading only; it ran just the rule script): it passes and nothing
blocks a merge, with follow-ups. Taken here:

- `regression.sh` printed three FAILs (`tab set last`, `WM_CLASS`, `_NET_WM_ICON`) with `echo` inside a parenthesised
  subshell without raising `fail`: if only those failed, run-all counted a failure but the script exited 0 and its
  folder was removed, the very case of this branch. The block now runs in the script's shell with `ok` and `bad`
  (same PASS and FAIL lines) and goes back to the folder it started in. A failing `cd` into the two folders now ends the whole script with exit 2, where before it ended only the subshell (see the fourth commit).
- `keypad.sh`, `remap.sh` and `select.sh`: their SKIP ended 0 without a TOTAL line. They now print
  `TOTAL name: 0 passed, 0 failed` after the SKIP line before `exit 0`, the form `remote-start-refused.sh` uses.
  run-all still counts such a run as a FAIL ("without a TOTAL line of passed checks") and keeps no folder, which is
  right for a skip: nothing ran.
- The check now also refuses a TOTAL line printed in a form it does not read (`${F}`, a digit in the variable,
  `printf`, single quotes, text after `failed`), a FAIL line printed without counting or a non-zero exit on its line
  in a script with a counted TOTAL line, and a folder with no `.sh`. Ten new self-test cases, 31 in all; 31 passed
  with gawk and with mawk. Today only `regression.sh` had one of these forms. Still not seen: an `exit 0` or
  `return` after a counted FAIL earlier in the file, a TOTAL line printed by a helper of another file.
- Why 27 of 65: the other 38 were not changed because 18 print no TOTAL line, 19 already ended on an exit on their
  count, and `run-all.sh` only reads TOTAL lines.
- Windows ends on the failure count (`exit (Get-HaettyFailed)`, its counters checked by
  `tools/check-e2e-counters.ps1`); Linux on 0 or 1. RULES row 180 and `docs/code/tools.md` say so.
- What the non-zero exit changes: `xvfb.sh` and `heavy.sh` pass the code through; run-all reads the FAIL lines first,
  so its counts and its output are the same and it goes on to the next script; only test-guard keeps the folder.
  held.sh and messages.sh at the batch tip, run through run-all, are reported the same as in run 2 (12/2, 32/3, three
  scripts with a failure); with this branch run-all's leftovers line would say "kept (N new)" with their folders.
  Kept folders live 24 h within `HAETTY_TEST_TMP_MAX_MB` (4096 MB); at the limit every later guarded script is
  refused. A kept folder's size is not measured yet: the first run with a failure takes `du -sm` once and writes it here.
- RULES row 180 may meet `windows/2026-12-26-keychain-kc1`'s row 180: whichever lands later takes 181 and recounts
  the footer.

## Fourth commit: refused twins, regression.sh's subshell, the pauli watch

- The second read (the SB session, on text samples, of `997637b4..d245f637`) found the two endings of the second
  commit looser than described: it accepted two functions of the same name, the second without the exit;
  `; exit 0; exit $((F > 0))`; a TOTAL line and exit only inside a condition (`[ … ] && { …; }`); and a last line that
  only defines `function end { … }` or `end () { … }`. The check now accepts only a whole line that is exactly
  `echo "TOTAL …: $P passed, $F failed"; exit $((F > 0))`, or the bare name of a function defined once, on one line,
  as exactly `NAME() { echo "TOTAL …"; exit $((F > 0)); }`; `function NAME` and `NAME ()` count as definitions.
- Each accepted ending has a refused twin in the self-test, 42 cases: the TOTAL line followed by `; exit 0`; the
  one-line form exiting on the passed count; a function that runs `exit 0`; a function without the exit; a function
  exiting on the passed count; a function over several lines; the same name defined twice; `exit 0; exit $((F > 0))`;
  the TOTAL line and exit only inside a condition; a last line that only defines `end()`, `end ()` or
  `function end`; a call of another function; a step after the call.
- What `regression.sh`'s parentheses isolated, and whether the rest depended on it: the subshell changed the folder
  (`cd $W/proj1`, `cd $W/proj2`) and set `rows`, `wm`, `icon`, `GP` and `GW`. The folder matters to the next start
  (`gui ts2` with `--start-folder launch` opens in the current folder), so the block saves `$PWD` and goes back;
  `GP` and `GW` are set again by that start before any use; `rows`, `wm` and `icon` are not read after the block.
  The script sets no trap and no `set -e`/`-u`. The subshell's `stop` already stopped the daemon for the whole run, so
  that does not change. One difference: a failing `cd` into `$W/proj1` or `$W/proj2` (made by `mkdir -p` just before)
  now ends the script with exit 2 and no TOTAL line, where it ended only the subshell; run-all counts it as a failure
  and test-guard keeps the folder.
- The pauli watch: see the new pitfalls line. `run-batch.sh` is this session's helper in `~/haetty-ci` on pauli, not
  in the repository; the 969e5a1d run is now watched by its PID and start time.
