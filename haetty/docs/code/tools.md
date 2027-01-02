## tools

Development and release tools. Machine-specific values live in `tools/machine.sh` and `tools/machines/<hostname>.env`. Heavy jobs take a slot through `tools/heavy.sh` (Linux) or `tools\heavy.ps1` (Windows).

### `tools/build.ps1`

Builds `haetty.exe` and `haetty-headless.exe` on Windows without WSL (`docs/dev-commands.md`, "Building on Windows (without WSL)"). The tools and their folders are in `tools\windows-env.ps1`. Takes one heavy slot (`tools\heavy.ps1`).

```text
pwsh -NoProfile -File tools\build.ps1                       # release
pwsh -NoProfile -File tools\build.ps1 -Profile release,dist # both
pwsh -NoProfile -File tools\build.ps1 -Profile debug -Tests # the debug build and the test executables
pwsh -NoProfile -File tools\build.ps1 -UpdateTest           # only what scripts\e2e\windows\update.ps1 needs
```

- Prints each executable's path, size and `--version` line. Exit code: cargo's (0 when everything built).
- After a `release` or `dist` build it runs `tools/check-build-shape.sh` on the two executables it has just built, and ends with 1 if they load a DLL outside the list or if that cannot be read (no Git Bash, no MinGW-w64 objdump). It finds objdump itself (`Get-HaettyMingwTool`: `HAETTY_MINGW_BIN`, else `mingw64\bin` in the tools folder) and passes it as `HAETTY_SHAPE_OBJDUMP`; run by hand, the check needs that variable. A candidate's Windows programs come from here, so the check cannot be left out of a list or run before the build: on 2027-01-01 it was, and `webauthn.dll` was seen only by the Linux gate. `-Profile debug` and `-UpdateTest` are not checked.
- `-UpdateTest` builds, in the target folder's sibling `<target dir>-ut`, two `--features update-test` builds of `haetty.exe` that report 0.90.0 and 0.90.1 (they trust the TEST-ONLY key and CA) and the TEST-ONLY HTTPS release server. It puts `haetty-0.90.0.exe`, `haetty-0.90.1.exe` and `fake_release_server.exe` into its folder `update-test`, whose path it prints last (`update-test: <folder>`).

### `tools/candidate-check.sh`

The Linux candidate check of a release (P1c rule). Runs in order: run-all, the short soak on both engines (each named by `E2E_ENGINE`) and its verdict test, the install test from the previous release, `release.sh` as a dry run, then `check-range PREVIOUS..COMMIT`, by default in the tip-only mode (below).

- The steps run one after another and alone: the script holds every heavy slot (`tools/heavy.sh`) from start to end, so no gate, check-range or e2e of this or another session runs beside run-all. (0.6.1's, the PW merge's and 0.7.0's first checks failed because of leftovers of run-all's steps or a check-range started beside it.)
- The stable instance's PIDs are compared before and after.

```text
tools/candidate-check.sh [--every-commit] PREVIOUS-TAG COMMIT OUTDIR      e.g. haetty-v0.6.1 58298cf /tmp/…/cand
```

- check-range's mode (2026-12-19, the person's "간소화"): by default `--tip-only` is given, so only `COMMIT` is built (fmt, both clippys, the tests, fresh) and the other commits of the range get a stored result or the light checks (below); a failing tip is bisected. `--every-commit` is the old way: every commit of the range is built (the 0.11.0 candidate's 128 commits took 8 hours that way). `OUTDIR/steps.txt` says which mode ran (`== check-range: tip-only …` or `== check-range: every commit`). What the default does not see: see "What tip-only loses" under `tools/check-range.sh`.

- `OUTDIR` gets `steps.txt` (each step, its exit code and times; the last line is `CANDIDATE <commit>: PASS` or `FAIL: …`) and one log per step.
- `COMMIT` must be the checked-out HEAD, with no change in the tree.
- The scripts beside it are the candidate's (RULES #173): `tools/known-gate-failures`, `tools/known-gate-judge.sh` and `tools/check-range.sh` must be byte-identical to `COMMIT`'s, or the script exits 2 before it holds a slot or runs a step ("refusing: … check out COMMIT and run its script"). This is checked in the fake-step mode too. check-range then gets `--known-at COMMIT` (the list is read from the commit itself) and `--fresh COMMIT` (the candidate's code state is built, never read from the result store).
- Every step runs in the checked-out tree. `tools/stage/e.sh`, which it sources, changes into `$HAETTY_PROJ` (the `current-wt` file, else the main checkout); the script sets `HAETTY_PROJ` to its own tree first and changes back after, so a check started in a stage or release worktree no longer runs the main checkout's scripts and list. This is the likely cause of the 2026-12-16 mistake (history/2026-12-16-rel7-rejudge.md); the launch command was not recovered.
- Git's own variables (`GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, … from `git rev-parse --local-env-vars`) are unset first, so a check started from a git hook or with a stray `GIT_DIR` still checks its own tree; `check-range.sh` does the same.
- Tests: `CANDIDATE_CHECK_STEPS=CMD` runs `CMD STEP-NAME ARGS…` instead of each step (`tools/test-candidate-check.sh`).

### `tools/check-build-shape.sh`

The shape of the build (`CLAUDE.md` "Hard requirements"; RULES #5, #7): no web view, wgpu or general UI framework in the dependency graph, and the release binaries load nothing beyond the system's own libraries.

```text
tools/check-build-shape.sh [TARGET_DIR]       (the gate runs it after its builds; TARGET_DIR defaults to ./target)
```

- `HAETTY_SHAPE_LOCK`, `HAETTY_SHAPE_ELF`, `HAETTY_SHAPE_EXE` override the files read (the self-test's fixtures).
- `HAETTY_SHAPE_GLIBC`: the glibc floor of the Linux binaries (default 2.35, design/16 item 29). The highest `GLIBC_` version a binary needs must not be above it. `tools/zig-cc-glibc.sh`, the Linux linker, builds for it.
- `HAETTY_SHAPE_ELF=none`: no Linux binary is looked at (`tools\gate.ps1` and `tools\build.ps1` in Git Bash: Windows builds none).
- `HAETTY_SHAPE_OBJDUMP`: the objdump that reads the executables (default `x86_64-w64-mingw32-objdump`; on Windows MinGW-w64's `objdump.exe`). An executable it reads no DLL list from fails: nothing was checked.

### `tools/check-child-reads.ps1`

No `.ps1` under `scripts\` or `tools\` reads a child's redirected stream with the synchronous `ReadToEnd` (`StandardOutput` or `StandardError`), in PowerShell or in C# inside a string (RULES #139). Such a read returns only when the child ends, so a limit written after it is never reached for a child that hangs; two streams read one after the other can also block each other on a full pipe. Reading a file to its end is not meant and passes.

It also refuses a task's `.Result` when no `if` on the same line or the three before it asks that task with `.Wait(MS)`, `.IsCompleted` or `.Status`: `.Result` of a read that is not over waits without a limit, and a read is not over while a child's own child holds the pipe. `[void]$t.Wait(MS)` before it does not help: its answer is dropped. `.Result` taken straight from a call, `.GetResult()`, `.Wait()` without a time and `WaitAll` or `WaitAny` with one argument are always refused.

```text
pwsh -NoProfile -File tools\check-child-reads.ps1 [-Root <a haetty folder>]
```

- It does not see a stream kept in a variable first, `ReadLine`, `WaitAll(a, b)` with two tasks and no time, or a program run with `&` or through `cmd /c`; and it does not check what the `if` does with the answer. Refused although they are right: `.Result` after a loop that asks (`while (-not $t.Wait(100))`), C#'s `t.Wait(ms) ? t.Result : ...`, and a property named `Result` that is no task; write an `if`.
- Prints one line per finding (`file:line: what`). Exit code: 0 clean, 1 findings, 2 no script found.

### `tools/check-e2e-counters.ps1`

The Windows end-to-end scripts count their checks in `scripts\e2e\windows\count.ps1` (a static class: `Ok` and `Bad` raise it, `Get-HaettyPassed` and `Get-HaettyFailed` read it). Until PW5 `lib.ps1` kept the counts in `$script:P` and `$script:F`, which any script statement could set: PowerShell names are case-insensitive and `lib.ps1` is dot-sourced, so `$P = "$W\p\proj"` in `connections.ps1` broke its count.

The check reads every `.ps1` in `scripts\e2e\windows` and every `.ps1` under `scripts\` and `tools\` that dot-sources `lib.ps1` or `count.ps1`, with PowerShell's parser, and fails on:

- a variable named p, f, pass or fail (any case) used outside a function: a write in any form (assignment, foreach, param, `++`, `[ref]`) or a read, also inside a `ForEach-Object`, `Where-Object` or other script block at script level;
- `$script:p`, `$global:fail` and the like anywhere; a function reading one of them without its own of that name;
- `Set-Variable` and the other variable commands, or `-OutVariable` / `-PipelineVariable` and the like, naming one;
- in a file that shares `lib.ps1`'s scope (it dot-sources `lib.ps1` or `count.ps1`, or one of them dot-sources it): a function or alias with the name of a function `count.ps1` defines, and `Ok` with more than one argument or `Bad` with more than two (`Ok ($cond) "what"`, a Check of a script's own written as `Ok`, would count a pass whatever `$cond` says);
- an accessor of `count.ps1` passed as a bare word (`exit Get-HaettyFailed` runs it, `Complete-HaettyRun Get-HaettyFailed` passes its name);
- `count.ps1` keeping anything in a `$script:` or `$global:` variable;
- a script whose last statement does not end it on its failure count. PowerShell gives 0 to a script that runs off its end, so `start-folder.ps1` and `daemon-crash.ps1` ended with 0 after a failed check until 2026-12-27. What passes: `exit` of `Get-HaettyFailed` or of a variable that the script raises or sets to something other than 0, an `if` on such a value whose body ends with an `exit` other than 0, and a call of the script's own function that ends in one of these. `$NoEnding` lists the files that need none, each with its reason: the dot-sourced helpers, and `soak.ps1` as a known gap. A listed file that ends on its count is a finding, and so is a listed file that is gone (without `-Root` only). The rule looks at the last statement only: it does not see an `exit 0` further up, a check that an error skipped, or a last `exit $x` whose `$x` has nothing to do with the count;
- a `try` without a `catch` (or with an empty one) that is at the script's top level or has `Ok`, `Bad` or `Check` in it, unless it is in a function or inside another `try`, or `$ErrorActionPreference = "Stop"` holds there: the last setting before the `try` decides, `Stop` counts only when it is set at the script's top level, and loading `lib.ps1` sets it back to `Continue`. With `Continue`, an error of a .NET method in such a `try` runs the `finally` and the script goes on after it: the other checks are skipped and the total still says `0 failed`. An error outside any `try` is not seen by this rule: it skips one statement, and a check in that statement is then missing from the total.

```text
pwsh -NoProfile -File tools\check-e2e-counters.ps1 [-Root <a haetty folder>] [-Extra <more .ps1 files>]
```

- `-Root` checks another tree (an old revision's export); its own `count.ps1` gives the function names.
- Prints one line per finding (`file:line: what :: the statement`). Exit code: 0 clean, 1 findings, 2 a file does not parse.

### `tools/check-e2e-exit.sh`

A Linux e2e script that counts a failure exits non-zero (RULES #180), so test-guard keeps its run folder: run-all.sh reads the FAIL lines either way, but test-guard removes the folder of a run that exits 0. On Windows the scripts end on the failure count itself (`exit (Get-HaettyFailed)`; `tools/check-e2e-counters.ps1` checks the counters); on Linux on 0 or 1.

The check reads every `.sh` in the folder (no `.sh` at all is a finding) and fails on:

- a script whose `echo "TOTAL name: $P passed, $F failed"` line counts through a variable but whose last non-blank line is none of `exit $((F > 0))`, `[ $F = 0 ]`, exactly `echo "TOTAL name: $P passed, $F failed"; exit $((F > 0))`, or the bare name of a function defined once, on one line, as exactly `NAME() { echo "TOTAL name: $P passed, $F failed"; exit $((F > 0)); }` (always with the TOTAL line's own variable; a condition, a second exit, a definition over several lines or a second definition of the name is not accepted);
- a TOTAL line with literal counts not followed on its line by `exit 0` (for 0 failed) or a non-zero `exit`;
- a TOTAL line printed in another form (`${F}`, a digit in the name, `printf`, single quotes, text after `failed`), so a form the check would not read cannot pass unseen; run-all.sh's lines that only read TOTAL lines are not printed ones;
- in a script with a counted TOTAL line, a FAIL line printed without the counting function (no `$((` on its line) and without a non-zero `exit` on its line, such as an `echo "FAIL …"` in a subshell.

```text
tools/check-e2e-exit.sh [FOLDER]       (the gate runs it on scripts/e2e; self-test tools/test-check-e2e-exit.sh)
```

- Prints one line per finding (`file:line: what`) and exits 1; clean, it prints nothing and exits 0.
- Not seen: an `exit 0` or a `return` earlier in the file after a counted FAIL; a TOTAL line printed by a helper of another file; an unquoted `echo FAIL …` or `echo TOTAL …` (run-all reads both); `bad` called in a subshell; an `exit 1` inside a subshell; the Windows scripts.

### `tools/check-exec.sh`

The scripts `README.md` and `docs/SELF-HOSTING.md` tell the person to run (`tools/NAME.sh`) are executable in git (mode 100755): a script run by its path must not fail with "permission denied".

```text
tools/check-exec.sh
```

- Prints each script that is not executable and exits 1; otherwise prints `exec bits: N scripts, all executable`.

### `tools/check-frames.sh`

A reference scene has its frame on both sides (RULES #142): every `crates/haetty-gui/tests/reference/linux/NAME.ccrf` has `windows/NAME.ccrf`, or HANDOFF's PW list names it in backticks (the Windows PC then owes the frame). It is the rule of `reftest::every_scene_has_a_windows_frame_or_a_line_in_pw` read from the files alone: that test is built on Unix only, so `tools\gate.ps1` runs this as a step of its own (Git Bash). The Linux gate has the test and runs only the self-test, `tools/test-check-frames.sh`.

```text
tools/check-frames.sh [REFERENCE_DIR [HANDOFF]]     (default: $HAETTY_REFERENCE_DIR or the repository's folder; docs/HANDOFF.md)
```

- Prints every frame that is missing. A Windows frame without a Linux one belongs to a scene of the Windows build (`tabs-console-host`): listed, no failure.

### `tools/check-hook-deps.sh`

The hook code stays plain (RULES #12): no `jq`, no `flock`, no cache file in `crates/haetty-cc/src/`, where the hook subcommands, the status line and the transcript reading live. The same executable answers a hook; a shell pipeline, a lock around a file or a file that carries state from one hook call to the next would be the old ccx way back.

```text
tools/check-hook-deps.sh [DIR]     (default: crates/haetty-cc/src)
```

- Every `*.rs` line with the word `jq`, `flock`, `lockf`, `XDG_CACHE_HOME`, `cache_dir`, `cache_file`, `cache_path`, `.cache/`, `/cache/` or `cache.json` (also `.txt`, `.db`, `.tmp`, `.lock`) is printed as `file:line:text` and the exit is 1. The status line's `prompt_cache` and the token counters `cache_read` and `cache_write` are not cache files and pass.
- Exit 2 for a folder that does not exist. No stage added a check for `flock` before this one: `docs/pitfalls.md` names it for `tools/heavy.sh` (Git Bash has none), and no `crates/` source uses it.
- The gate's step "a hook is the same executable". Linux only: `tools\gate.ps1` does not run it (the check reads the same sources on either platform).

### `tools/check-range.ps1`

Checks every commit of a range on its own, from Windows: runs `tools/check-range.sh` in WSL (the repository and its builds live there; the Windows target is checked with clippy for `x86_64-pc-windows-gnu`).

```text
pwsh -File \\wsl.localhost\Ubuntu\home\<you>\projects\claude-code-config\haetty\tools\check-range.ps1 haetty-v0.1.1..HEAD
```

- Options: `-Distro NAME`, `-WslRepo /path` (default: taken from where this script lives, `\\wsl.localhost\<distro>\...`), `-WslTestTmp /tmp/...` (the WSL test base, default `/tmp/haetty-test`), and `check-range.sh`'s own options (`--no-windows`, `--no-test`, `--keep`).
- Exit code: the number of failing commits.

### `tools/check-range.sh`

Checks the commits of a range, once before the merge into `main` with `--tip-only` (RULES #28).

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/check-range.sh haetty-v0.1.1..HEAD
HAETTY_TEST_TMP=/tmp/haetty-test tools/check-range.sh --tip-only origin/main..HEAD     # once, before the merge into main
```

For each commit of the range (oldest first) that changes `haetty/`, a temporary detached worktree in the test run directory runs the quick gate:

- `fmt`: `cargo fmt --all -- --check`.
- `clippy`: `cargo clippy --all-targets`, Linux and `x86_64-pc-windows-gnu`, with every `.rs` file touched first so cached warnings cannot hide (one run per target, judged on its own output).
- `test`: `cargo test --no-fail-fast` (FAILED, panicked or a compile error fails it; every test binary runs).
- `portability`: `tools/check-test-portability.py`, the gate's step, in a commit whose own `check-range.sh` runs it (RULES #143; older commits are judged by the steps they had).

Behaviour:

- A commit whose code is the same as the last one checked (it changes only Markdown or other docs under `haetty/`) gets that commit's result (`same code as …`) instead of a second run. `code_of` defines the code: `haetty/` without Markdown and `docs/`, but with `haetty/README.md`, whose settings table a test compares with `config::SETTINGS` (until 2026-12-26 it was left out, and a commit that only regenerated the table took the failing result of the commit before it: TV2's `9e04663`). `tools/stage/gatemark.sh`'s `gm_code` is the same.
- Prints one line per commit (PASS, KNOWN or FAIL) and a summary; exits with the number of FAIL commits (at most 125).
- KNOWN: a pushed commit listed in `tools/known-gate-failures` whose failing steps are all steps listed there; a step `test=NAME` covers only that one test's failure (`tools/known-gate-judge.sh`; history is not rewritten). Any other failure is FAIL. Every entry is a full hash, then steps from the five names; a malformed line is an error, never ignored.
- The list is read from the file beside the script, or with `--known-at COMMIT` from that commit's own `tools/known-gate-failures` (an unknown commit, or one without the file, exits 2; a note says which list is used). A change of it inside the range is reported (a new entry needs the user's approval, `CLAUDE.md`). Tag conditions: "0 failing".
- Options: `--no-windows` (skip the Windows clippy), `--no-test` (fmt and clippy only), `--keep` (keep worktrees), `--known-at COMMIT`, `--fresh COMMIT` (below), `--tip-only` (below). Without `--tip-only` every commit is built, as before; `stage.sh finish`, `push.sh` and the pre-push hook use that way for the small ranges they push.
- A failing fmt or clippy step names its saved output in the line, as a failing test does: `(output: $HAETTY_RUN/check-<commit>.fmt.log)`, `….clippy-linux.log`, `….clippy-windows.log` (the whole output of that run; `…test.log` for the tests). A passing line is unchanged: one line per commit.
- The result store (RULES #174; the person's decision of 2026-12-16): a folder outside the repository, `$HAETTY_CHECK_STORE`, else `$HAETTY_WORK/check-store`, one file per key. After a real run of a code state the script writes its file (atomically; a store that cannot be written changes nothing). Before a run it reads the file of the same key; a commit whose file holds a pass is reported `PASS (stored: checked DATE as COMMIT)` and not built, and the total ends `N from the store`. The key is the SHA-256 of `code_of` (the tree without documents), the output of `rustc -V`, `cargo -V` and `zig version`, the result version (`result_version=` in `tools/check-range.sh`), the options in effect (Windows clippy on or off, tests on or off) and `hostname`. So a new toolchain, other options, another machine or a raised result version is a miss for every commit; an edit of `check-range.sh`, `known-gate-judge.sh` or `scripts/test-guard.sh` is not. (Until 2026-12-19 the key held those three scripts' hashes, so any edit threw every stored result away. The hashes protected against a stored pass made by a weaker script; the result version has that job now, and it is raised by hand: raise `result_version` in the same commit that changes what a commit is checked for, that is, a step added, removed or loosened, a changed judgement of a step's output, or a changed meaning of a stored line. A cosmetic or speed-only edit, a new option that does not change what is run, a new message or a fix of the store's own reading does not raise it. Forgetting to raise it lets a pass made by the older, weaker check be believed.) Stores made under the old key simply miss; there is no migration. The file (7 lines: format, key, commit, date, steps, broken, failed test names) is read strictly: another format, a key that is not its own name, a line missing or added, a symbolic link, a bad date, any failing step, a broken build or any failed test name is a miss. A fail is written for the record and never believed: that commit is built again. The store holds what failed, not the verdict, so a known list that changed is applied to a stored result as it is now; only a commit that is listed as known is built again. `--fresh COMMIT` never reads the store for the code state of that commit (a document-only tip carries the code state of the commit before it, which is then built too); it still writes. If a toolchain version cannot be read, the store is not used at all. Clear it with `rm -r "$HAETTY_WORK/check-store"`.
- `--tip-only` (2026-12-19; RULES #175): the last commit of the range gets the full checks, fresh (its code state is never read from the store, as with `--fresh`). Every other commit gets, in this order of preference: a stored pass (`PASS (stored: …)`, as above); the same result as the commit before it when only documents changed; else only the light checks, and the line says `LIGHT (…)`, never PASS, with what was checked. Nothing is built for a LIGHT commit.
  - Light checks, run for every commit but the last, also those with a stored pass: the message rules of `tools/stage/msg-check.sh` (the script beside check-range, called with the commit's message, author and committer, from a scratch repository on a branch named `light`, so the current branch's rules do not apply: an AI co-author or generator line, the author or committer is not the configured `user.email`); `tools/check-comments.sh` of that commit's own tree, in a scratch worktree moved from commit to commit without building anything (one run for each code state; a commit that has no `tools/check-comments.sh` is skipped with the visible note `comments: skipped, this commit is older than tools/check-comments.sh`). A failing light check is a `FAIL — message: …` or `FAIL — comments: N lines (output: …)` line and counts as failing. The protected-area boundary is checked by `tools/check-protected.sh` of the script beside check-range, run from the project folder for every commit of the range, in the full path as well (the line says `protected area: …`; a commit whose tree has no `tools/protected-paths` is `not judged`; a merge is judged through its own commits). A listed path changed without the approval phrase is `FAIL — protected area: PATH changed without …` and counts as failing.
  - If the last commit fails a step that `tools/known-gate-failures` does not excuse, the script bisects: it builds the first commit of the range, then the middle of the part still open, and so on with the full checks, until it knows the first commit at which that step (the first unexcused one) fails; a commit whose failure of that step is listed as known counts as passing for this. Each probe is printed (`probe N  COMMIT  SUBJECT  ok|bad (built|stored…|same code state…)`) and stored like any run; a pass is reused later, a fail never believed. At most ceil(log2 N) + 3 probes (N commits: the first, ceil(log2 N) halvings at most, one more to check the neighbour). It ends with `bisect: FIRST FAILING for STEP: COMMIT SUBJECT`, `… the first commit of the range` (it fails there already), or `bisect: NOT MONOTONIC: …` when the commit after the one named passes again: the failure was fixed and came back, or it is flaky; the commit named is then only the first failure of this search. A broken build in the middle counts as failing every step, so the search may name the commit that broke the build. If the tip passes nothing else is built.
  - The total line: `N commit(s) changing haetty/, F failing, K known, S from the store, B built, L light only, D same code as the one before[, P bisection probe(s)]`. A reader sees from it what was built (B, plus P), what was reused (S, D) and what had only the light checks (L).
  - What tip-only loses: a commit in the middle that does not build, fails clippy or fails a test is found only when the tip fails for it (then by the bisection), or if that commit was checked on its own before, by `tools/stage/push.sh` (which `stage.sh finish` runs: check-range over every commit it pushes, RULES #28). A middle commit that fails and is repaired by a later commit is never seen by the candidate check: the old claim "every commit passes the gate on its own" (RULES #27) is then held only by that check. Bisecting an old bug in a release may land on such a commit; to see every commit of a range, run check-range without `--tip-only` (or `candidate-check.sh --every-commit`).
- Builds use `$HAETTY_CHECK_TARGET`, else `$CARGO_TARGET_DIR`, else `<repo>/haetty/target`, the usual one, so the dependencies (libghostty-vt: Zig, a Ghostty checkout) are not built again; per commit only what changed is.
- Zig comes from `tools/machine.sh` (`$HAETTY_ZIG_BIN`).
- Takes at most two heavy slots (re-executes itself through `tools/heavy.sh` unless `HAETTY_HEAVY_SLOT` is set).
- Writes only in the test run directory and that target directory; never changes a branch, the index or history.
- The environment old commits were written for (P1c, kramers 2026-11-12): a session inside Claude Code or a haetty tab passes its markers on (`CLAUDE_CODE_*`, `CLAUDECODE`, `CLAUDE_*SESSION*`, `CLAUDE_PID`, `HAETTY_SESSION_ID`, `HAETTY_INSTANCE`), and commits before K2 do not strip them in their tests, so the script does. Ubuntu 26.04's uutils `cat` stops after the first read from a raw terminal and fixtures before 0a23bf0 use `cat`: GNU coreutils go first on PATH when the system has them as `gnu*` (package `gnu-coreutils`).

### `tools/check-test-env.ps1`

Windows refills one environment variable from another: a new 64-bit process takes `ProgramFiles` from `ProgramW6432` and `CommonProgramFiles` from `CommonProgramW6432` when those are there, whatever it was given; Git takes the profile from `HOME`, haetty and Windows' programs from `USERPROFILE`. A test that moves one of such a pair and not the other still reaches the real one (PW5: `ssh.ps1` set `ProgramFiles` alone, and `haetty ssh --list` ran the real `tailscale.exe`). `Set-HaettyClaudeGuard` (`scripts\test-guard.ps1`) moves every pair at once.

The pairs: `ProgramFiles` and `ProgramW6432`, `CommonProgramFiles` and `CommonProgramW6432`, `USERPROFILE` and `HOME`.

It also fails for a line in a script, a crate, `docs\code` or `docs\dev-commands.md` that puts the test folder under the public folder again (`docs\history\2027-01-01-test-root.md`).

The check reads every `.ps1` under `scripts\` and `tools\` with PowerShell's parser and fails where a script names one member of a pair without the other:

- in the process environment, anywhere in the file: `$env:NAME = …`, `${env:NAME} = …`, `[Environment]::SetEnvironmentVariable("NAME", …)`, `Set-Item env:NAME`;
- in one child's environment (a `ProcessStartInfo`), its own unit apart from the process's and from every other child's: `<x>.Environment["NAME"] = …`, `<x>.EnvironmentVariables["NAME"] = …` (.NET Framework, PowerShell 5.1), `<x>.Environment.Add("NAME", …)` and `.Remove("NAME")` (removing counts as naming), the same `<x>` text in one function (or outside every function) being one child: a child that is given `ProgramW6432` alone sees that one's `ProgramFiles`, whatever the process holds;
- in one hashtable literal (an environment handed to a child, `-Environment @{…}`): its keys, a `$null` value (removing the variable) counting as named.

It cannot see a name that is not a constant (`$psi.Environment[$k] = …` in a loop over a table: that table, when a literal, is checked as a hashtable), a child's environment reached through another variable (`$e = $psi.Environment; $e["NAME"] = …`), or two children that one function keeps in one variable.

An environment built from nothing may leave a pair half on purpose; such a hashtable is listed in `$Exempt` with its reason (file, and the variable or property it is assigned to or the command it is passed to). An entry that matches nothing fails too. `-NoExempt` ignores the list.

RULES #150 on Windows: haetty's daemon reads Claude Code's folder (`CLAUDE_CONFIG_DIR`, else `%USERPROFILE%\.claude`) for the sidebar, the tools and the session browser. `Set-HaettyClaudeGuard` moves `USERPROFILE` and `HOME` into the run folder and drops a `CLAUDE_CONFIG_DIR` outside it (its self-test, `scripts\test-guard-selftest.ps1`, checks the folder a child would take). So:

- every `.ps1` under `scripts\e2e\windows` calls `Set-HaettyClaudeGuard`, `New-HaettyRun` or `Enter-HaettyTestEnv` (as a command, not in a comment or a string);
- so does every other `.ps1` under `scripts\` and `tools\` that runs haetty: it names `$Exe` or `$Headless`, a string naming `haetty.exe` or `haetty-headless.exe` (a string counts with its text as written, `"$bin\haetty-headless.exe"` too), or calls `Start-Gui`, `Open-Gui`, `Run-Haetty`, `Start-Cli` or `Run-Cli`;
- a file that need not is listed in `$NoGuard` with its reason; an entry that matches nothing fails too, as does one whose file is gone when the check reads its own checkout.

It does not see the order (a guard called after haetty started passes), a script that puts the profile back after the guard (`real-runs.ps1 -Real` does, on purpose), or, outside `scripts\e2e\windows`, a haetty started through another variable (`& $binary daemon`, `Start-Process -FilePath $haettyPath` with the path given from outside).

```text
pwsh -NoProfile -File tools\check-test-env.ps1 [-Root <a haetty folder>] [-Extra <more .ps1 files>]
```

- Prints one line per finding (`file:line: what :: the statement`). Exit code: 0 clean, 1 findings, 2 a file does not parse.

### `tools/dev-run.ps1`

Builds this working tree for Windows (in a heavy-job slot) and starts it as the dev instance (`HAETTY_INSTANCE=dev`) beside the stable one (`docs/SELF-HOSTING.md`). Run with pwsh from a Windows checkout (built natively by `tools\build.ps1`) or from a WSL checkout (built in WSL).

```text
pwsh -ExecutionPolicy Bypass -File <checkout>\haetty\tools\dev-run.ps1 [-Debug] [-NoBuild] [-Check] [-- HAETTY-ARGS…]
```

- Every run prints what the dev instance uses next to the stable one (pipe, state and config directories, app id, window title prefix, binary) and refuses to start when anything would be shared: an override (`HAETTY_SOCKET` / `_STATE_DIR` / `_CONFIG_DIR` / `_LOG_FILE`) or a path in the dev config that points at the stable instance.
- The dev binary is copied to `%LOCALAPPDATA%\haetty-dev\bin`, never into the stable install (`%LOCALAPPDATA%\Programs\haetty`). Never touches the stable daemon.
- Parent markers (`HAETTY_SESSION_ID`, `CLAUDE_CODE_*`, `CLAUDECODE`, `CLAUDE_*SESSION*`) are removed from the environment: a dev window started from a stable tab or a Claude Code session is not their child.

### `tools/dev-run.sh`

Builds this working tree and starts it as the dev instance (`HAETTY_INSTANCE=dev`) beside the stable one (`docs/SELF-HOSTING.md`). Linux; Windows: `tools/dev-run.ps1`.

```text
tools/dev-run.sh [--debug] [--no-build] [--check] [-- HAETTY-ARGS…]
```

- `--debug`: the dev profile (faster to build) instead of release.
- `--no-build`: start the last build.
- `--check`: print and check everything, start nothing.
- Every run prints what the dev instance uses next to the stable one (socket, state, config and runtime directories, app id, window title prefix) and refuses to start when anything would be shared: an override (`HAETTY_SOCKET` / `_STATE_DIR` / `_CONFIG_DIR` / `_LOG_FILE`), a path in the dev config that points at the stable instance, or a binary that is the installed stable one. The stable paths include the former name's directories.
- The build runs in a heavy-job slot (`tools/heavy.sh`); the window is started detached, its log in the dev state directory. Never touches the stable daemon.
- Parent markers (`HAETTY_SESSION_ID`, `CLAUDE_CODE_*`, `CLAUDECODE`, `CLAUDE_*SESSION*`) are unset: a dev window started from a stable tab or a Claude Code session is not their child.

### `tools/gate.ps1`

The Windows side of the gate, run natively on Windows without WSL: the same checks as the Windows parts of `scripts/gate.sh`, plus the native tests only Windows can run. Takes one heavy slot (`tools\heavy.ps1`); the tools are in `tools\windows-env.ps1`.

```text
pwsh -NoProfile -File tools\gate.ps1                 # everything
pwsh -NoProfile -File tools\gate.ps1 -NoTest         # without the native tests
```

Steps:

- the test folder's sweep (`scripts\test-guard.ps1`: old runs go, a folder over `HAETTY_TEST_TMP_MAX_MB` stops the gate);
- fmt; the release build; the native-only build without Zig on PATH;
- clippy for `x86_64-pc-windows-gnu` (all targets, 0 warnings);
- clippy for `x86_64-unknown-linux-gnu` as a type check of the Linux code (tests and examples of every crate but `haetty-vtdiff`, then `haetty` and `haetty-headless` as shipped, without `test-support`; both without the Ghostty engine; `tools\windows-env.ps1`, `Enter-HaettyLinuxCheckEnv`);
- the native tests in an isolated environment (`HAETTY_TEST_TMP`, default `%SystemDrive%\haetty-test`; `LOCALAPPDATA` and `APPDATA` in the run directory; no claude outside it on PATH). They run in `Enter-HaettyTestEnv`, whose `Set-HaettyClaudeGuard` (`scripts\test-guard.ps1`) puts the profile, the ProgramFiles family, the ssh and git configurations and PATH in the run folder and refuses what a child would still see outside it; the test guard's self-test shows a half one refused;
- the comment check on added lines;
- `tools/check-waits.sh` (no wait without a time limit in a `.sh` or `.ps1`; Git Bash);
- `tools/check-build-shape.sh` (Git Bash: `Cargo.lock` holds no web view, GPU renderer or UI framework, and `haetty.exe` and `haetty-headless.exe` import only Windows' own DLLs, read with MinGW-w64's objdump; both lists live in that script, the Linux gate's too);
- `tools/check-docs.py` (the size of `CLAUDE.md`, HANDOFF and what every session reads, and their pointers);
- the self-tests that show the checks failing on their old mistakes (`tools/test-check-waits.sh`, `test-check-docs.sh`, `test-check-test-portability.sh`, `test-check-frames.sh`, and `test-worktree-claim.sh`: a claimed worktree refuses another name; all in Git Bash, with a test folder of their own under the gate's logs; `tools/test-candidate-check.sh` stays with the Linux gate: one line says so);
- `tools/check-test-portability.py` (the two ways a Linux test breaks on Windows);
- `tools/check-frames.sh` (every Linux reference frame has its Windows frame or its name in HANDOFF's PW list);
- the Python steps use the first of `python`, `python3`, `py -3` that runs and says "Python 3" (a Store stub does not; without one each prints that it is skipped);
- the test guard's self-test;
- `tools\test-worktree-claim.ps1` (the worktree claim's door in `heavy.ps1`, RULES #21, under Windows PowerShell 5.1 and PowerShell 7);
- the e2e scripts' counts (`tools\check-e2e-counters.ps1`; its self-test `tools\test-check-e2e-counters.ps1`);
- children's streams read with a limit (`tools\check-child-reads.ps1`, RULES #139; its self-test `tools\test-check-child-reads.ps1`);
- the test environments (`tools\check-test-env.ps1`, RULES #150; its self-test `tools\test-check-test-env.ps1`);
- stripped sizes;
- the DLLs `haetty.exe` and `haetty-headless.exe` import (each must be in System32).

Result: ends with `GATE fail=0` when every step passed, else `GATE fail=N (the steps)` after a `GATE STEP FAILED: …` line for each of them. Exit code: the number of failed steps. The full output of each step is in `$HAETTY_TEST_TMP\gate-win\<step>.log`.

### `tools/gate-summary.sh`

The gate's long output kept in a file and a bounded summary on the screen (stage P9; the idea of `haetty run`, written in shell because the gate runs on a fresh checkout before any haetty is built and must never call the stable one).

```text
tools/gate-summary.sh LOG                         summarize a gate log
tools/gate-summary.sh --run LOG -- COMMAND [ARGS] run COMMAND with stdout and stderr in LOG, then summarize it; exit status = COMMAND's
```

- `scripts/gate.sh` runs itself through `--run "$HAETTY_TEST_TMP/gate-last.log"`; `tools/stage/c.sh` shows what the gate prints.
- A log is the gate's own output: `== STEP` header lines, then the step's lines, `GATE STEP FAILED: NAME` after a failed step, `GATE fail=N`, then `== linkage` and its lists.
- Passing: `gate: S steps, 0 failed; full output: LOG (L lines, B bytes)`, `cargo test: P passed, F failed, I ignored (N result lines)`, `self-tests: N scripts, P passed, F failed` (the `TOTAL` lines summed), the `docs:` line as it is (the always-read budget), `sizes (stripped bytes): …` (one line, base names), `linkage: N linux libraries, M windows DLLs`, and `GATE fail=0`.
- Failing: each failed step's header, its first `HAETTY_GATE_STEP_LINES` (10) lines without `test result: ok` lines, `… N more lines in LOG` and its `GATE STEP FAILED` line (always shown); at most `HAETTY_GATE_FAIL_LINES` (40) such lines; lines are cut at 200 characters. Then the `gate:` line, `failed: NAMES`, the cargo test line and `GATE fail=N`. The sizes, linkage, docs and self-test lines are left out.
- A log with no `GATE fail=` line (the gate was killed or ended early) prints `gate: no GATE line in the log: it ended before the verdict` and `GATE fail=1`; a missing log likewise. `--run` without `--` and a command, or no argument: exit 2.
- The last line is the verdict, which `tools/stage/c.sh` reads (`^GATE fail=N$`). `HAETTY_GATE_VERBOSE=1` with `--run` prints the whole log instead.
- Not used by `tools/gate.ps1` (Windows; unchanged) or `tools/stage/g.sh` (the fallback gate of a checkout without `scripts/gate.sh`).

### `tools/ghostty-ref/build.sh`

Builds the helper `ghostty-ref`: the newest Ghostty's libghostty-vt (the pin in the script), statically linked into a line-protocol server that `haetty-vtdiff` uses as its reference `ghostty-main` (`tools/ghostty-ref/README.md`). Test tooling only: nothing here is part of haetty's build, dist or installers. Re-runnable. Run it through the heavy-job wrapper:

```text
tools/heavy.sh --label ghostty-ref -- bash tools/ghostty-ref/build.sh
```

- Variables: `ZIG` (default `$HAETTY_ZIG_REF`, from `tools/machine.sh`); `GHOSTTY_SRC` (the pinned checkout, default `$HAETTY_WORK/ghostty-ref/ghostty`, outside the repo and outside `/tmp`); `GHOSTTY_REF_TARGET` (build output, default `target-ghostty-ref` in the haetty folder, git-ignored by `/target-*/` in `haetty/.gitignore`).
- Set `GHOSTTY_REF_TARGET` to keep the output outside the stage worktree (a finished stage removes the worktree and everything in it).
- Output under the target: `install` (zig's `--prefix`: `lib/`, `include/`, `share/`), `zig-cache`, `build` (the unstripped helper) and `ghostty-ref` (the stripped helper: the deliverable).
- The checkout at `GHOSTTY_SRC` must be at the pin, clean (asked of git, since a linked worktree's `.git` is a file).
- Steps: 1. libghostty-vt, static and shared, into `$PREFIX`; 2. the helper, linked to the static archive (named by path: `-lghostty-vt` would pick the shared object in `lib/`); 3. a stripped copy.

### `tools/heavy.ps1`

Windows side of `tools/heavy.sh`: a heavy Windows job (a build, the Windows gate, an installer self-test, a Windows end-to-end or soak run, native test binaries) takes one of `$HAETTY_HEAVY_SLOTS` (default 2) slots.

```text
pwsh -File tools\heavy.ps1 -Label TEXT -- CMD [ARGS]      run a command in a slot (waits for one)
pwsh -File tools\heavy.ps1 -Status                        the slots in use (exit code: their number)
. tools\heavy.ps1; Enter-HaettyHeavy TEXT                 this PowerShell process holds a slot until it exits
```

Two ways to hold a slot:

- WSL (the checkout is in WSL: `\\wsl.localhost\<distro>\…\tools`, or `$env:HAETTY_HEAVY_SH = "<distro>:<linux path of tools/heavy.sh>"`): `wsl.exe … heavy.sh --hold` whose stdin is a pipe from this process, so Linux and Windows jobs share the same slots. `HAETTY_HEAVY_SLOT` (passed into WSL via `WSLENV`) makes nested calls run directly.
- Windows only (any other checkout): a lock file per slot, `slot-N.lock` in `$env:HAETTY_HEAVY_WINDIR` (default `%PUBLIC%\haetty-heavy`), opened without write sharing and held open by this process. The file holds the holder's PID and label, `heavy.log` beside it one line per start. When the job ends, or this process dies, Windows closes the handle and the slot is free.

Other contracts:

- In a worktree someone claimed (`tools\worktree-claim.ps1`, `tools/worktree-claim.sh`) `Enter-HaettyHeavy` lets a job in only under the holder's name, `$env:HAETTY_CLAIM`: under another name or none it throws before it takes or waits for a slot, without naming the holder. It reads the claim file itself (no git, no Git Bash); a nested job was asked at its outer one. A worktree without a claim, or a copy of this file outside any checkout: nothing changes.
- No `param()` block: the command's own switches (`-NoProfile`, …) must not be bound as this script's parameters.
- A run that breaks inside this script, before the command's exit code is read (the command cannot be started, the console is gone), exits 1. The hooks read this exit code, so 0 means that the command itself ended with 0.
- Arguments reach the child as one string (Windows PowerShell 5.1 has no `ArgumentList`); quotes are taken out of the label.
- `heavy.sh --hold` answers `SLOT n WAITED s`; reading that line blocks while every slot is in use.

### `tools/heavy.sh`

Heavy jobs (builds, the gate, check-range, end-to-end and soak runs, fuzzing, installer self-tests, WSL builds for Windows) run in at most `$HAETTY_HEAVY_SLOTS` (default 2) slots at a time, Linux and Windows together (this machine's memory: two at once, never three). A slot is a lock file held with `flock(1)`.

```text
tools/heavy.sh [--label TEXT] [--] CMD [ARGS]   run CMD in a slot; waits while all slots are taken
tools/heavy.sh --hold TEXT                      take a slot, print "SLOT n WAITED s", keep it until stdin closes
                                                (tools/heavy.ps1: Windows jobs hold a slot through WSL)
tools/heavy.sh --status                         the slots and who holds them; exit status = slots in use
```

- Inside a slot `$HAETTY_HEAVY_SLOT` is set, and a nested `heavy.sh` (`run-all.sh` to `xvfb.sh`, `c.sh` to `gate.sh`, a Windows job's WSL build through `WSLENV`) runs its command directly: one job, one slot, no deadlock.
- Every start and end goes to `$HAETTY_HEAVY_DIR/heavy.log` (default `/tmp/haetty-heavy`): time, slot, seconds waited for it, label. A job that has to wait says so on stderr.
- The command does not inherit the lock: a daemon it leaves behind cannot keep a slot. If `heavy.sh` itself is killed, its slot is free again at once.
- In a worktree someone claimed (`tools/worktree-claim.sh`) a job runs only under the holder's name, `HAETTY_CLAIM=NAME`: under another name or none it is refused (exit 3) before it takes or waits for a slot. A nested job was asked at its outer one; `--hold` and `--status` are not asked. A worktree without a claim: nothing changes.
- Without `flock(1)` (Git Bash on Windows): in Git Bash or MSYS, with `tools/heavy.ps1` beside it and `pwsh` (or `powershell.exe`) on `PATH`, a run takes its slot through `heavy.ps1` (the Windows slots, `%PUBLIC%\haetty-heavy`) and runs the command in a nested `heavy.sh` inside it, whose exit status it returns (a command that cannot start: 127). `--status` shows `heavy.ps1 -Status`. Anywhere else, and for `--hold`, it prints one line and exits 2 without running anything: never a run without a slot.

### `tools/hooks/pre-commit`, `tools/hooks/commit-msg`, `tools/hooks/pre-push`

Git hook entry points (`core.hooksPath = haetty/tools/hooks`, set by `tools/install-hooks.sh`). Each one runs its
`.sh` with bash; `commit-msg` runs `tools/stage/msg-check.sh`, then `tools/hooks/protected.sh` with the message file.
They must stay mode 100755 in git, or git skips them.

### `tools/hooks/pre-commit.sh`

- Does nothing when no file under `haetty/` is staged (added, copied, modified or renamed).
- Refuses while a tracked file under `haetty/` has unstaged changes, because the checks read the working tree.
- Runs `tools/check-comments.sh`, then shellcheck (`-S warning -x -P SCRIPTDIR`) on the staged `*.sh`. A missing
  shellcheck refuses the commit. `HAETTY_SHELLCHECK` names another program (the self-test's missing one).
- With a staged `*.rs`, `Cargo.toml`, `Cargo.lock`, `.cargo/*`, `rustfmt.toml` or `clippy.toml`, runs
  `tools/hooks/cargo-checks.sh commit` through `tools/heavy.sh`.
- Last, `tools/hooks/protected.sh` with its first argument: `tools/hooks/pre-commit.sh [MSGFILE]`. Run by hand (Git
  Bash on Windows without `core.hooksPath`, or `tools/stage/c.sh`, which passes its message file), give the message
  file: then a staged protected file needs the approval phrase in it.

### `tools/hooks/protected.sh`

- `tools/hooks/protected.sh [MSGFILE]`: `tools/check-protected.sh --message` for the commit being made (the files
  changed under `haetty/`, the tree's `tools/protected-paths`). A relative MSGFILE is read from the caller's folder.
  A merge in progress (`MERGE_HEAD`) passes: it is judged through its own commits.
- Without MSGFILE: passes when no protected file changed. When one did, it passes under git's own `pre-commit` (git
  sets `GIT_INDEX_FILE`; `commit-msg` asks the message next) and refuses when run by hand, saying to pass the message
  file. Needs neither flock nor shellcheck.

### `tools/hooks/pre-push.sh`

- Reads git's `LOCAL_REF LOCAL_SHA REMOTE_REF REMOTE_SHA` lines. A deleted ref, and a ref whose diff under `haetty/`
  against the remote's commit (or, for a new ref, against its merge base with `origin/HEAD`) is empty, needs nothing.
- A ref that changes only `docs/`, `*.md`, `scripts/` or `tools/` needs no build either, and one line says so. Under
  `crates/`, in a Rust or Cargo file, in a file listed in `tools/hooks/build-reads`, or anywhere else, it does.
- `tools/hooks/build-reads` lists the files of `scripts/` and `tools/` that a crate reads. The hook takes the list from
  the pushed commit; without a list, or with an empty one, a script needs the build, and so does a change of the list.
  `tools/test-hooks.sh` fails when the list differs from what `crates/` names on a line with `include_str!`,
  `include_bytes!` or `CARGO_MANIFEST_DIR`.
- Otherwise every such ref must be `HEAD` with nothing changed under `haetty/`; then it runs
  `tools/hooks/cargo-checks.sh push` through `tools/heavy.sh` once.

### `tools/hooks/cargo-checks.sh`

```text
cargo-checks.sh commit|push
```

- Reads `tools/machine.sh`; `CARGO_TARGET_DIR` defaults to `$HAETTY_REPO/haetty/target`, as in `tools/stage/e.sh`.
- Git Bash or MSYS (Windows): without the build environment (`CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER` unset) it
  runs itself again from `pwsh` after `tools/windows-env.ps1`'s `Set-HaettyBuildEnv` (target directory `target-win`
  unless `CARGO_TARGET_DIR` is set); with it, `CARGO_BUILD_TARGET=x86_64-pc-windows-gnu`, the gate's target, and
  `CARGO_TARGET_DIR` defaults to `haetty/target`. This happens before `tools/machine.sh`, whose Linux defaults
  (`HAETTY_ZIG_BIN`) would point the build environment at a Linux path.
- `commit`: `cargo fmt --all -- --check`, then `cargo clippy --all-targets`; any `warning` or `error` line fails, as
  in the gate's clippy step, so the two share their cache.
- `push`: `cargo build --workspace --all-targets`, then `cargo test --workspace --lib --bins` with `HAETTY_TEST_TMP`
  taken from the machine's test base when unset; prints the summed unit-test counts.

### `tools/install-hooks.sh`

```text
install-hooks.sh [--off]
```

- Sets `core.hooksPath` to `haetty/tools/hooks` in the clone's shared config (every worktree), and says so when it
  is set already. `--off` unsets it when it is that value.
- Refuses when `core.hooksPath` holds another value, or the common git directory has hooks other than `*.sample`.

### `tools/install-stable.ps1`

Installs a stable haetty on Windows.

```text
install-stable.ps1 REF                  build REF (commit or tag; a tag haetty-vX.Y.Z must carry crate version
                                        X.Y.Z, else refused before building) natively in its own temporary git
                                        worktree (dist profile, x86_64-pc-windows-gnu, this checkout's toolchain:
                                        tools\windows-env.ps1), install haetty.exe and haetty-headless.exe, activate
install-stable.ps1 -List                installed versions (* = active)
install-stable.ps1 -Activate VERSION    make an installed version the active one (rollback)
```

- Options: `-Prefix DIR` (default `%LOCALAPPDATA%`), `-Repo PATH` (the repository REF is taken from; default the one this script lives in), `-TargetDir DIR` (the cargo cache, default `<this checkout>\haetty\target-win\stable-install`), `-NoPath`, `-NoShortcut`.
- `-Distro NAME` and `-WslRepo /path`: build in WSL instead (`install-stable.sh --build-only`, run with `wsl.exe --exec`: no login shell in between, zsh would re-split the arguments); also the default when this script lives in `\\wsl.localhost\<distro>\...`.

Layout (written by `haetty install-layout` when the built `haetty.exe` has it, else by this script):

```text
<Prefix>\Programs\haetty\<version>\   haetty.exe, haetty-headless.exe, LICENSE, THIRD-PARTY-NOTICES.md,
                                      README.md, INSTALLED; every file with the read-only attribute; never
                                      changed again
<Prefix>\Programs\haetty\current      directory junction to the active version: the one fixed path
                                      (PATH, the Start menu shortcut, a taskbar pin all use current\haetty.exe)
```

- The Start menu shortcut `haetty.lnk` carries the stable window's AppUserModelID (`System.AppUserModel.ID` =
  `io.github.dhwan0112.haetty`, `product::app_id()` of the stable instance; `tools/windows-shortcut.ps1`), so Windows
  ties a haetty window to the shortcut and not to whichever program it last saw with that id. The id in the script
  is held equal to `product::APP_ID` by `product::tests::the_windows_installer_gives_the_start_menu_shortcut_the_stable_windows_app_id`.

- `<version>` = `<crate version>-<12-digit commit>`. Older versions stay; rollback = `-Activate VERSION` (re-points the junction; removing it never touches its target).
- Nothing running is stopped: an open stable haetty keeps its version until all its windows are closed and its daemon has exited. The worktree is removed after the build; the cargo cache is kept.
- Test isolation: with `HAETTY_TEST_TMP` or `HAETTY_RUN` set, every path written must lie in the test run directory (`scripts/test-guard.ps1`; the worktree goes there too), and the user PATH is never changed. A real prefix is refused before building anything.
- Claude Code matches Windows paths in POSIX form (`C:\Users\x` becomes `//c/Users/x`, an absolute rule); `Show-Suggestion` prints the suggested Claude Code settings that way and changes nothing.

### `tools/macos-app.sh`

`tools/macos-app.sh [/ABSOLUTE/PATH/haetty.app]` (default `~/Applications/haetty.app`), macOS only: writes an app that starts `~/.local/bin/haetty` in the home folder, with the icon `assets/icon/macos/haetty.icns`, and signs it ad hoc. The app holds no binary, so it follows whichever version the link names. The Finder gives an app only the system's folders in `PATH`, so the app adds those of `/etc/paths` (`path_helper`, as a login shell does; `/usr/local/bin` among them) and `~/.local/bin`, and `LANG` is `en_US.UTF-8` when the Finder gives none. An existing app of the same name is overwritten only when its bundle id is haetty's.

### `tools/install-stable.sh`

Installs a stable haetty (Linux; also builds the Windows binary for `install-stable.ps1`).

```text
tools/install-stable.sh [--prefix DIR] [--target-dir DIR] REF   build REF (commit or tag; a tag haetty-vX.Y.Z
                                                                 must carry crate version X.Y.Z) in its own git
                                                                 worktree with the dist profile, install, activate
tools/install-stable.sh [--prefix DIR] --list                    installed versions (* = active)
tools/install-stable.sh [--prefix DIR] --activate VERSION        point haetty at an installed version (rollback)
tools/install-stable.sh --build-only --target TRIPLE --out DIR REF   only build REF for TRIPLE into DIR
                                                                 (haetty[.exe], docs, BUILDINFO; used by the .ps1)
```

Layout (`PREFIX` defaults to `$HOME`):

```text
PREFIX/.local/opt/haetty/<version>/   haetty, LICENSE, THIRD-PARTY-NOTICES.md, README.md, INSTALLED;
                                      directory and files read-only (0555); never changed again
PREFIX/.local/bin/haetty              symbolic link to the active version's haetty
```

- `<version>` = `<crate version>-<12-digit commit>`. Older versions are kept: rollback = `--activate`. The switch of the link is atomic (`mv -Tf`).
- The worktree is temporary; the cargo target directory (default `<repo>/haetty/target/stable-install`) is a cache kept between installs.
- Nothing running is stopped: a stable haetty that is open keeps its version until all its windows are closed and its daemon has exited (`CLAUDE.md`: the stable instance is never signalled). An already running stable daemon (`$XDG_RUNTIME_DIR/haetty/daemon.sock`) keeps its version.
- A release tag `haetty-vX.Y.Z` must point at a commit whose crate version is X.Y.Z: checked before anything is built. Commits, branches and other tag names are not checked.
- Test isolation: when `HAETTY_TEST_TMP` or `HAETTY_RUN` is set, every path this script writes (prefix, worktree, output) must lie in the test run directory (`scripts/test-guard.sh`), so a test can never install for real; a real prefix is refused before building. The cargo target directory is the build cache, not an install path, and is not checked.
- The layout's code is Rust (`haetty install-layout`, `haetty_update::layout`: the in-app update uses the same, stage PU). The script uses the newest installed binary that has it, else none; the shell fallbacks serve installs made only with versions before PU. `has_layout` reads the binary's `--help` text, which never opens a window (calling `install-layout --help` on a build before PU would take the word for a program, open a window and reach the running haetty's daemon); it runs with no display and an instance of its own (`HAETTY_INSTANCE=probe`).
- A non-login shell (`wsl --exec`, cron) may lack the toolchain on PATH; the script sources `~/.cargo/env` then.
- The desktop entry and icons are written under `${XDG_DATA_HOME:-$HOME/.local/share}`, through the link, so they follow updates and rollbacks.

### `tools/known-gate-judge.sh`

Sourced by `tools/check-range.sh` and `tools/test-known-gate-judge.sh`: which failing steps of a commit `tools/known-gate-failures` does not cover.

```text
known_unlisted LISTED STEPS FAILED BROKEN
```

- `LISTED`: the commit's listed steps, comma-separated (`fmt`, `clippy-linux`, `clippy-windows`, `test`, `portability`, or `test=NAME` for that one test only).
- `STEPS`: the failing steps, space-separated. `FAILED`: the names of the failing tests, one per line. `BROKEN`: 1 when the tests did not build or gave no result.
- Prints the uncovered steps.

### `tools/machine.sh`

Sourced (bash): the values that differ between development machines, in one place. The stage scripts, the gate, check-range, the night run and `tools/ghostty-ref/build.sh` read them from here and nowhere else.

- Order: the environment wins, then `tools/machines/<hostname>.env` (committed, one file per machine), then the defaults in this file. A machine file sets only what differs, in the same `: "${NAME:=value}"` form.
- `HAETTY_REPO`: the main checkout (the repository root, not `haetty/`), default `$HOME/projects/claude-code-config`.
- `HAETTY_WTROOT`: stage worktrees, `$HAETTY_WTROOT/NAME`, default `$HAETTY_REPO-wt`.
- `HAETTY_WORK`: default `$HOME/m4`, outside the repository and `/tmp`: `current-wt` (the running stage), `ghostty-ref/ghostty` (the pinned source), `vtcorpus`.
- `HAETTY_ZIG_BIN`: the folder holding zig 0.15.2, default `$HOME/.local/bin` (the gate's native-only step drops exactly this folder from PATH).
- `HAETTY_ZIG_REF`: zig 0.17.0, for `tools/ghostty-ref` only, default `$HOME/.local/zig-0.17.0/zig`.
- `HAETTY_DROPBOX`: the Dropbox mirror, default `$HOME/Dropbox/claude-code-config`; set it empty for a machine without one.
- `HAETTY_NIGHT_DIR`: the night run's checkout and build (several GB), default `/tmp/haetty-overnight`.
- `HAETTY_TEST_TMP`: default `/tmp/haetty-test`.

### `tools/overnight-soak-linux.sh`

The Linux night run: `night` runs it; `check`, `build`, `soak` and `clean` are its steps. (Until 2026-12-03 the Windows PC's `tools/overnight-soak.ps1` also called the steps in WSL; it runs natively without this script now.)

```text
overnight-soak-linux.sh check                        other heavy work running? (prints it; exit 1 if so)
overnight-soak-linux.sh build COMMIT WINOUT          a checkout of COMMIT, its release build for Linux and
                                                     Windows; haetty.exe copied to WINOUT\bin (a Windows path)
overnight-soak-linux.sh soak MINUTES XROOT WINOUT [ENGINE]
                                                     the Linux soak v2 (this checkout's scripts/e2e/soak.sh -
                                                     the current harness - under Xvfb) with the commit's build;
                                                     output and CSV to WINOUT;
                                                     XROOT (HAETTY_XROOT) relative to $HOME unless absolute;
                                                     ENGINE `native` (default) or `ghostty`: every session on
                                                     that engine, always passed on through
                                                     scripts/e2e/engine-gui.sh (run-all.sh's E2E_ENGINE)
overnight-soak-linux.sh clean                        removes the checkout and the test files (keeps the target)
overnight-soak-linux.sh night COMMIT [MINUTES] [ENGINE] [OUT]
                                                     a Linux machine alone: check, both heavy slots, the Linux
                                                     build of COMMIT, the soak, clean; the verdict is the first
                                                     line of OUT/latest.txt ("RESULT LINUX PASS|FAIL|NOT-RUN …",
                                                     a copy of OUT/result-<stamp>.txt); OUT defaults to
                                                     $HAETTY_NIGHT_DIR/out. Keep the machine awake around it:
                                                     systemd-inhibit --what=sleep:idle (docs/dev-commands.md)
```

- The checkout (`wt`) and the build (`target`, kept for the next night) live in `$HAETTY_NIGHT_DIR` (`tools/machine.sh`, default `/tmp/haetty-overnight`); the test runs in `/tmp/haetty-overnight/test` (a short path: Unix sockets).
- `WINOUT`: a Linux folder (a Windows path is still converted with `wslpath`, from the WSL days).
- `check` ignores the heavy slots when `HAETTY_HEAVY_SLOT` is set (they are the caller's own holds; `overnight-soak.ps1` takes both slots first); other cargo, rustc, zig, Xvfb, cc1, ld or mingw processes always count.
- The build points `GHOSTTY_SOURCE_DIR` at a Ghostty source already unpacked by an earlier build in the main target folder, when there is one (no network); `CARGO_TARGET_DIR` is `target` under `$HAETTY_NIGHT_DIR`.
- `night` takes the second heavy slot too (`heavy.sh --hold`): nothing else heavy runs.

### `tools/overnight-soak.ps1`

The Windows night run (`docs/dev-commands.md`, "Windows night run"): start it once before going to bed, from a PowerShell window, not from Claude Code, with nothing else heavy running.

```text
pwsh -NoProfile -ExecutionPolicy Bypass -File <checkout>\haetty\tools\overnight-soak.ps1
```

It needs no WSL: the checkout is a Windows folder and the build is native. The Linux soak is not part of it; the Linux machine runs its own (`tools/overnight-soak-linux.sh night`). It:

1. checks that no other heavy job runs (the heavy-job slots of `tools\heavy.ps1`, and any cargo, rustc or zig process) and then holds every slot for the whole night, so nothing else can start next to it;
2. builds `-Commit` (default HEAD: the commit this checkout has when the run starts, resolved to its hash in the result file) in a checkout of its own, `-OutDir\wt`, with that commit's `tools\build.ps1` (the tools: `tools\windows-env.ps1`; the target folder is `CARGO_TARGET_DIR`, else `-OutDir\target`, kept for the next night: several GB), and copies `haetty.exe` and `haetty-headless.exe` to `-OutDir\bin`. The test scripts are this checkout's (the current harness, its fixes included), the program is the commit's;
3. waits (up to `-IdleWaitMinutes`, default 240) for a desktop nobody has touched for 120 s and runs the Windows soak v2 for `-Minutes` (default 60); any keyboard or mouse input from you stops it at once (no more keys are sent) and it counts as not passed;
4. with `-GuiE2E`, then the Windows GUI end-to-end runs of that commit (`scripts/e2e/windows/tabs.ps1` and `orchestrator.ps1`), each again only after 120 s without input (the soak's own keys count as input) and stopped at once by any input of yours;
5. writes the verdicts and the time series into one file, `-OutDir\result-<date-time>.txt`, also copied to `-OutDir\latest.txt` (default `-OutDir` is `%SystemDrive%\haetty-night\haetty-overnight`; one in `%SystemDrive%\Users` or `%PUBLIC%` is refused);
6. keeps the computer from sleeping (and the screen from locking, which would stop the run) only while it runs (`SetThreadExecutionState` with continuous, system required and display required); normal power settings return when it ends.

Options and outputs:

- `-Engine native`: every session on haetty's own engine (the GUI's `--engine`, through `scripts/e2e/windows/lib.ps1`). The default is `native` (since 2026-12-20, as the engine of the build) and the script always passes the engine on, so the label is the engine that runs; `-Engine ghostty` selects libghostty-vt.
- `-GuiE2E`: also the Windows GUI end-to-end runs after the soak.
- `-DryRun`: steps 1 and 2, the version lines and a parse of the scripts it would run; then it stops: no window is opened, no key is sent, and the verdicts are `NOT-RUN (dry run)`. It runs anywhere; a real run refuses to start from Claude Code.
- Every haetty of the run is a dev instance in `HAETTY_TEST_TMP` (default `%SystemDrive%\haetty-test`; `scripts\test-guard.ps1`, `scripts\e2e\windows\lib.ps1`).
- The first lines of the result file are the verdicts: `RESULT WINDOWS PASS|FAIL|NOT-RUN …`, then GUI-TABS and GUI-ORCHESTRATOR. Progress goes to `-OutDir\progress.log`, the build's output to `-OutDir\build.log`.
- Exit code: 0 when the Windows soak (and, with `-GuiE2E`, both GUI runs) passed, or a dry run found no problem; 1 otherwise; 2 when a real run is started from Claude Code.

### `tools/pa-eval/common.sh`

Sourced by `run.sh`, `score.sh` and `prep.sh` of `tools/pa-eval` (stage PA's evaluation): paths, tasks and the sandbox.

- `pa_sandbox` (bwrap): the root read-only, the person's home hidden behind a tmpfs except the toolchains, a private `/tmp` and `/run/user`, the slot folder writable. Claude Code's config folder is the person's (its login only), with its settings, skills, agents, plugins, history and projects hidden or read-only.

### `tools/pa-eval/hidden/lesson-rule.sh`

PA's hidden test for the task `lesson-rule`: `haetty lesson encoded --rule` finds `RULES.md` and the row before any lesson changes, offline (a dev instance with no daemon), in a throwaway repository.

```text
lesson-rule.sh BIN WORKDIR      (prints PASS/FAIL lines and "TOTAL hidden: P passed, F failed")
```

### `tools/pa-eval/prep.sh`

PA evaluation, step 1: a slot folder with its own cargo target, built for both tasks' base commits at the paths the runs and the scoring use (`SLOT/repo`, `SLOT/score`), so a run starts warm. Takes a heavy slot.

```text
tools/pa-eval/prep.sh SLOT-NAME          (e.g. slot1; the folder is $PA_EVAL_ROOT/SLOT-NAME, default ~/build/pa-eval)
```

### `tools/pa-eval/queue.sh`

PA evaluation: run and score a list of runs one after another in one slot (each run then its score, one heavy slot held for the whole list).

```text
tools/pa-eval/queue.sh SLOT-NAME TASK:COND:N…      e.g. queue.sh slot2 osc7:C:1 lesson-rule:A:1
```

### `tools/pa-eval/run.sh`

PA evaluation, step 2: one real Claude Code run of a task under a condition, in the slot's sandbox (`common.sh`). Approved runs only (STAGES "PA").

```text
tools/pa-eval/run.sh SLOT-NAME TASK COND N      TASK: osc7 | lesson-rule; COND: A (PA's text) | C (safety lines only)
```

- A: the base commit with PA's text laid over it (`CLAUDE.md`, the docs in PA's scope, `skills/`, `agents/`; `lessons.rs`'s real-file test follows `RULES.md`'s moved "Where"), the person's skills available.
- C: `CLAUDE.md` = the "Not deleted" section only, the docs in scope, `skills/` and `agents/` removed except `docs/RULES.md` (compiled into a test) and a `HANDOFF.md` holding only the PW list (read by a reference test), skills off (`--disable-slash-commands`).
- Output in `$PA_EVAL_ROOT/runs/TASK-COND-N`: `out.json` (claude's result, usage, cost, time), `reads.txt` (the Read hook's paths), `diff.patch` (everything the run changed against the base), `log.txt`.
- `PA_DRY=1`: prepare the tree and show what the run would see, without starting a model.

### `tools/pa-eval/score.sh`

PA evaluation, step 3: score a run by its diff only, on a fresh copy of the base commit in the slot (no PA text, no condition): fmt, clippy on both targets, the task's crates' tests, the tests added by the real commit then, and the hidden tests (`tools/pa-eval/hidden/`, never visible to a run). Writes `RUN/score.txt`.

```text
tools/pa-eval/score.sh SLOT-NAME RUN-FOLDER      (RUN-FOLDER: $PA_EVAL_ROOT/runs/TASK-COND-N, or base / ref)
```

- `base` scores the untouched base commit, `ref` the real fix (each a control of the hidden tests).

### `tools/release.sh`

Makes a release's assets, signs the manifest and uploads a draft (stage PU; `docs/SELF-HOSTING.md`, "Releases").

```text
tools/release.sh haetty-vX.Y.Z [--out DIR] [--min-update-from V] [--macos FILE]   the person, in their own terminal
tools/release.sh COMMIT --out DIR [--macos FILE]                                  a dry run: assets and manifest only
```

0. Before anything is built or created (also in a dry run): reads the version's `CHANGELOG` section from the commit (`git show COMMIT:haetty/docs/CHANGELOG.md`, from `## VERSION` to the next `## `) and refuses, exit 1 and "nothing was built", when it has no line that starts (after a list mark and `**`) with `Windows:` or `Windows,` and says `verified`, `unverified` or `known problem` (RULES #46; every release section since 0.3.2 has one). A missing section is refused the same way. The candidate check's dry run therefore stops on it too.
1. Builds the tag's commit in a clean temporary worktree with the dist profile for `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-gnu` (`haetty` and `haetty-headless`), `SOURCE_DATE_EPOCH` = the commit's time. A release never trusts the tests' key or CA: it stops when a binary holds the TEST-ONLY key or CA (`update-test` / `test-support` builds), and runs `tools/check-build-shape.sh` on the result (build shape and glibc floor).
2. Packs `haetty-<ver>-x86_64-linux.tar.gz` (ustar, owner 0, the commit's time, sorted, `gzip -n`) and `haetty-<ver>-x86_64-windows.zip` (fixed times, sorted; Python's `zipfile` is a build tool here, never at run time), each with `LICENSE` and `THIRD-PARTY-NOTICES.md`: the same commit gives the same bytes (checked in stage PU: `docs/history/2026-11-16-pu-update.md`).
3. Writes `manifest.json` with the built binary (`haetty release-manifest`, the same code that reads it): version, commit, build date, protocol, the lowest version that may update in-app, each asset's name, size and sha256, the `CHANGELOG` section of the version (from `## VERSION` to the next `## `). When the section's heading has a text after its `:`, that text (never the date in brackets) and an empty line go before the section, there and in `notes.md`: Settings → Updates shows the first line of the notes as "What's new". The built binary must have the subcommand (a commit before PU would take the word for a program and open a window); it runs with no display and an instance of its own (`HAETTY_INSTANCE=release`), so it can never reach the person's running haetty or its daemon.
4. Signs `manifest.json` with YOUR minisign (or rsign2) and YOUR key: the tool asks for the password on the terminal. This script never reads, copies or prints a key, and takes no password. Set `HAETTY_MINISIGN_KEY` to the secret key's path if it is not the tool's default (`~/.minisign/minisign.key`).
5. `gh release create TAG … --draft`: you look at the draft on GitHub and publish it yourself.

- `--macos FILE` adds the file that `tools/release-macos.sh` made on a Mac as the third asset, `x86_64-macos`: in the manifest, in the printed sums and in the draft. Before anything is built, `tools/macos-archive.py check` must find the name of this version, exactly the four plain files, two 64-bit Intel macOS programs, this commit in `haetty` (`haetty-headless` does not carry its commit), and no TEST-ONLY key or CA; otherwise exit 1 and "nothing was built". The copy in the release folder is checked again after the build. Without the option the script does and prints what it did before it had one.
- Inside a Claude Code session (`CLAUDECODE` / `CLAUDE_CODE_*` set) steps 4 and 5 are not run: the script stops after the manifest and says what to run yourself. A dry run (a commit, not a tag) never signs or uploads.

### `tools/release-macos.sh`

Makes a release's macOS file, on a Mac (the Linux machine builds only the other two).

```text
tools/release-macos.sh haetty-vX.Y.Z|COMMIT --out DIR
```

- Builds `haetty` and `haetty-headless` for `x86_64-apple-darwin` from the commit in a clean temporary worktree, with the dist profile, the path replacements and the `SOURCE_DATE_EPOCH` of `tools/release.sh`. The cargo cache is `HAETTY_RELEASE_TARGET`, by default `target/release-build`.
- Stops when a program needs a library outside `/System/Library` and `/usr/lib` (`otool -L`), or when the packed file fails `tools/macos-archive.py check` (above, `--macos`).
- Writes `haetty-<ver>-x86_64-macos.tar.gz` into `DIR`, which must be empty, and prints its SHA-256. Owners, modes and times are fixed, so the same programs give the same bytes.
- Needs Xcode's command line tools and a `python3` that runs, for packing only; without one it says so in one line and builds nothing. It installs nothing, signs nothing and sends nothing.

### `tools/macos-archive.py`

`macos-archive.py pack FOLDER FILE EPOCH` writes the macOS file (macOS's own `tar` has no option for fixed times and order); `macos-archive.py check FILE VERSION COMMIT` names each fault on a line and ends with 1 when there is one. Used by the two release scripts.

### `tools/stage/c.sh`

```text
c.sh MSGFILE
```

- Commits only the `haetty/` tree (no push) after the checks its kind needs (RULES #27, 2026-12-24): the staged tree's code (`haetty/` without `docs/` and `*.md` but with `README.md`, as check-range's `code_of`) equal to `HEAD`'s: the document checks (`check-docs.py`, `check-exec.sh`, `check-comments.sh`) and the tests that read those files (`tools/stage/doc-tests.tsv`: path prefix, tab, `cargo test` arguments); otherwise on a `haetty/*` branch the pre-commit checks (unless the hooks are on), `cargo test -p` for each changed crate (`--workspace` when `Cargo.toml`, `Cargo.lock` or `.cargo/` changed) and `tools/test-NAME.sh` of each changed tool; otherwise (main, the first commit of a repository, or any commit with `HAETTY_COMMIT_MODE=gate`) the gate, whose pass is recorded (`tools/stage/gatemark.sh`, `$HAETTY_GATE_MARKS` or `$HAETTY_WORK/gate-pass/`).
- `stage.sh gate` runs the gate on the clean tip of the stage worktree and records its pass; `stage.sh finish` refuses a tip without one, except that documents after a pass get the document checks; `stage.sh start` makes the worktree first, then commits the in-progress line on main (documents: no gate), fast-forwards the new branch to it and pushes. Self-test: `tools/test-stage.sh` (in the gate). The gate's whole output is kept in `$HAETTY_TEST_TMP/gate-last.log` (by `scripts/gate.sh` itself; `c.sh` writes that file only when the gate printed no `gate: …; full output:` line, i.e. the fallback `g.sh` or an older `gate.sh`).
- It shows the last 40 lines of what the gate printed (the gate's own summary is shorter: 7 lines when it passes) and, only when the gate printed more than 40 lines, the first 12 failure lines.
- The gate is the repository's `scripts/gate.sh` when the checkout has it (stage T2 on), else the session's `g.sh`.
- `msg-check.sh` and `tools/hooks/protected.sh MSGFILE` (`check-protected.sh --message`, a merge in progress passing) run before the gate: a commit that touches a path of `tools/protected-paths` without the approval phrase is refused before any long step; a merge of `main` that brings `main`'s approved protected commits is not.

### `tools/stage/e.sh`

Sourced: the toolchain (`tools/machine.sh`). Working directory = the current stage's worktree (`$HAETTY_WORK/current-wt`, a path to its `haetty/` folder) or the main checkout. One cargo target directory for all (the main one), so a worktree reuses the built dependencies (libghostty-vt).

### `tools/stage/g.sh`

Full gate: both targets build, clippy clean on both, tests, stripped sizes.

- One clippy run per target, judged on its own output (a second run could replay or not replay cached warnings). Our crates' sources are touched first so every warning is reported, not only fresh ones.
- A failing test prints `FAILED` / `panicked`; a compile error `error[...]` or `error:`.

### `tools/stage/msg-check.sh`

```text
msg-check.sh MSGFILE
```

- Refuses a commit message that names an AI co-author or generator, and a commit whose author would not be the repository's configured user (RULES #43; `c.sh` runs it before the gate).
- On an issue stage it also refuses a message whose last line (blank lines and `#` comment lines of an editor ignored) is not `Fixes #N` (RULES #119), and a `docs/CHANGELOG.md` whose top section, from the first `## ` to the next, has no `(#N)` (RULES #120). The signal is the branch name: `stage.sh start issue-N …` makes the branch `haetty/issue-N` (RULES #116, OPERATING "An issue"); `N` is the digits after `issue-` (`haetty/issue-7-repaint` is issue 7 too). Any other branch, and a detached HEAD, are not checked. It runs on every commit of that branch, `c.sh` before the gate and the `commit-msg` hook at `git commit`. The CHANGELOG is read from the working tree, and the commit hash that OPERATING asks for in that line cannot be known before the commit: only `(#N)` is checked.

### `tools/stage/push.sh`

- Runs `tools/check-range.sh origin/main..HEAD` (without `--tip-only`) at every push; RULES #28 wants it once, with `--tip-only`, before the merge into `main` (change proposed: `history/2026-12-24-check-rules.md`).
- Refuses a push whose unpushed commits name an AI co-author or generator (RULES #43).
- The Dropbox mirror copies the working tree: only what is committed goes (a file changed outside `haetty/` would go too). With `HAETTY_DROPBOX` empty it prints `no Dropbox mirror on this machine`.

### `tools/stage/stage.sh`

```text
stage.sh start NAME "remaining work"   on main: commit the HANDOFF "In progress" line (gated), push; then a worktree + branch haetty/NAME from main.
stage.sh finish                        fast-forward main to the stage branch, push, mirror, remove the worktree.
```

### `tools/test-candidate-check.sh`

Self-test of `tools/candidate-check.sh` with fake steps and private heavy slots. Checks:

- the steps run in their order with check-range last;
- every step runs while all heavy slots are held (nothing else can run beside run-all);
- a job started during the check waits until it has ended;
- a failing step makes the result FAIL;
- the slots are free afterwards;
- in a scratch repository of two commits whose known lists differ: run from the checkout whose list lacks the candidate's lines, the check is refused and no step runs (the 2026-12-16 mistake); a differing `known-gate-judge.sh` is refused too; from the candidate's own checkout it runs, passes `--known-at COMMIT --fresh COMMIT` to check-range, and every step runs in that checkout although `$HAETTY_WORK/current-wt` names another folder; with a hostile `HAETTY_PROJ` (another checkout) and stray `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE` it still checks its own tree, and a foreign `haetty-run.*` folder and a foreign repository with its worktree are left as they were. The default hands check-range `--tip-only` and `steps.txt` says so; `--every-commit` hands it nothing and `steps.txt` says `every commit`; the usage text names the option. The test unsets `HAETTY_PROJ` and git's variables itself (as the gate's caller may set them).

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-candidate-check.sh
```

### `tools/test-check-hook-deps.sh`

Self-test of `tools/check-hook-deps.sh` on sources written into the test run: a plain hook, the status line's `prompt_cache` fields and words that only contain `jq` pass; a call or a shell string with `jq`, `flock` (the call and the command), `XDG_CACHE_HOME`, a `.cache/` path, a `hook-cache.json` name and `cache_dir` fail; the report names file and line; a missing folder exits 2; the repository's `haetty-cc` passes. Unsets the inherited `GIT_*`, `HAETTY_PROJ`, `HAETTY_HEAVY_SLOT` and `HAETTY_GATE_INNER` at its top.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-hook-deps.sh
```

### `tools/test-check-range-store.sh`

Self-test of the result store, `--fresh` and `--known-at` of `tools/check-range.sh` (RULES #174, #173) in a scratch repository with fake `cargo`, `rustc`, `zig`, `rustup` and `hostname` (a commit whose `crates/x.rs` holds `BAD` fails its test). Checks: an empty store builds everything and stores every result; a second run builds only the commit whose stored result is a fail and reports the others `stored`; a reused result is not written again; `--fresh` builds the tip, and the code state of a document-only tip, though stored; a new code state is a miss; a changed `rustc`, `cargo` or `zig` version, machine name or a raised `result_version` is a miss for every commit, and putting them back makes hits again; an edit of `check-range.sh`, `known-gate-judge.sh` or `test-guard.sh` is still a hit; results stored without the Windows clippy, or with `--no-test`, are not reused by a run that has them; twelve kinds of damaged store file (garbage, empty, other format, stored fail, broken build, failed name on a pass, a missing line, an extra line, cut short, bad date, another key's file, a symbolic link) are each a miss for that commit only; an unwritable store or an unreadable toolchain version changes nothing; a known-list change re-judges (KNOWN, one commit built); `--known-at` reads that commit's list, not the one beside the script, in both directions, and refuses an unknown commit; stray `GIT_DIR`, `GIT_WORK_TREE` and `GIT_INDEX_FILE` change nothing, and a foreign `haetty-run.*` folder and a foreign repository with its worktree are left as they were.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-range-store.sh
```

### `tools/check-protected.sh`

```text
tools/check-protected.sh COMMIT
tools/check-protected.sh --message MSGFILE
```

- Run inside the project folder. Judges one commit, or the message file against everything `git add -A .` would stage there (staged, unstaged and untracked changes, read with `git status`, nothing is staged). Exit 0 passes (the line says why), 1 refuses (`NOT COMMITTED: …` in the message mode), 2 is a usage error.
- `tools/protected-paths` lists the paths, one per line, relative to the project folder: a name ending in `/` is a folder (everything below it), any other line is one file. No comment lines. It is derived from CLAUDE.md's list of protected areas: `docs/design/01-principles-and-outer.md` (DESIGN §2 lives there), the reference frames folder, `crates/haetty-cc/src/report.rs`, `crates/haetty-cc/src/state.rs` (attention `Ask`, `input_held`), `crates/haetty-cc/src/settings.rs` and `proxy.rs` (the settings haetty injects), `crates/haetty-daemon/src/roles.rs` (the IPC role checks `Daemon::message` and `Daemon::input`, in a file of their own since stage RC1), `tools/install-stable.sh` and `.ps1`.
- A commit is judged with the list of its own tree; a tree without the list is not judged. `tools/protected-paths` and `tools/check-protected.sh` count as listed whenever a commit changes them, so deleting the list is a protected change. A rename counts by both names. A merge commit is not judged itself, its own commits are.
- The approval phrase is `protected area, approved (` or `DESIGN §2 change, approved (` followed by a reason, anywhere in the message. Whether the person said it is not checked.

### `tools/test-check-protected.sh`

Self-test of `tools/check-protected.sh` in a scratch repository (project folder `haetty/` inside it). Checks: a tree without a list and a commit touching no listed path pass; a listed file, a file below a listed folder, adding or changing or deleting the list and changing the script fail without the phrase and pass with either phrase; `src/sub2.rs` is not below `src/sub/`; the phrase without a reason or with an empty parenthesis fails; a rename out of or into a listed path fails, between unlisted paths passes; a deleted list means not judged; a merge passes and the merged branch's own commit fails; the message mode sees unstaged, staged and untracked changes inside the project folder, not outside it, and exits 2 for a missing file, an unknown commit and no argument; with the repository's real list, a change of `crates/haetty-daemon/src/roles.rs` (the IPC role checks, stage RC1) fails without the phrase. Fail-first (2026-12-20): without the rule that the list and the script are always protected, 6 of these checks fail. Unsets the inherited `GIT_*` and `HAETTY_*` run variables at its top.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-protected.sh
```

### `tools/test-check-range-tip.sh`

Self-test of `--tip-only` in a scratch repository (fake `cargo`, `rustc`, `zig`, `rustup`, `hostname`; an isolated `HOME` whose git config names the configured user; the repository's branch is named `haetty/issue-9` to show that the current branch's message rules do not apply to the commits checked). Checks: a passing tip is the only full check and the other four commits are LIGHT, never PASS, with a LIGHT line that says what was checked; a commit older than `tools/check-comments.sh` is noted, not failed; the total counts built, stored and light apart; no worktree is left; the tip is built again though stored (fresh); without `--tip-only` all commits are built; stored passes are used for the others; an AI co-author line, a foreign author and a comment in an intermediate commit each fail its light check; a document-only tip is built for its code state; a tip broken by commit 4 of 8 is bisected to that commit in 5 probes (bound 6), the commits no probe needs are not built, each probe is printed and stored, and a second run takes the passes from the store; a failure that was fixed and came back is named NOT MONOTONIC; a tip listed in `known-gate-failures` is KNOWN and not bisected, and a listed commit counts as passing during a bisection; a range of one commit is not bisected; `--no-test` still works; a commit that changes a listed path without the approval phrase fails in the light path and in the full path, with the phrase it passes. Fail-first (2026-12-19): with the bisection's `hi`/`lo` step replaced by `lo=$mid`, 7 of these checks fail (the search names the tip).

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-range-tip.sh
```

### `tools/test-check-docs.sh`

Self-test of `tools/check-docs.py` and `tools/check-build-shape.sh` on copies in the test run. The past mistakes fail: a HANDOFF of 403 lines as on 2026-12-05 before PA, a `CLAUDE.md` grown back, a pointer to a moved file, a UI framework in `Cargo.lock`, a binary that needs X11, a mingw DLL or Git Bash's `msys-2.0.dll`, a file no DLL list is read from. The current files pass.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-docs.sh [TARGET_DIR]
```

- `HAETTY_PYTHON`: the Python 3 to run `check-docs.py` with (default `python3`). `tools\gate.ps1` runs this in Git Bash with the Python it found, `HAETTY_SHAPE_ELF=none` and `HAETTY_SHAPE_OBJDUMP` (`tools/check-build-shape.sh`).

### `tools/test-check-child-reads.ps1`

Self-test of `tools\check-child-reads.ps1`: a made-up tree in the test run folder gets one script per form the check must refuse, one at a time, and the check must name that file and line and exit 1. Then the forms it must let pass, a tree without a script (exit 2), and this checkout itself (exit 0).

```text
pwsh -NoProfile -File tools\test-check-child-reads.ps1
```

- Exit code: the number of failed checks.

### `tools/test-check-e2e-counters.ps1`

Self-test of `tools\check-e2e-counters.ps1`: a made-up tree in the test run folder (`count.ps1` copied from this checkout, a `lib.ps1` that dot-sources it) gets one script per form the check must refuse, one at a time, and the check must name that file and line and exit 1. Then the forms it must let pass, a file that does not parse (exit 2), and this checkout itself (exit 0). The case gets a right last line of its own (`exit (Get-HaettyFailed)`), except in the cases about the script's ending, so that the ending rule never stands in for the rule a case is about.

```text
pwsh -NoProfile -File tools\test-check-e2e-counters.ps1
```

- Exit code: the number of failed checks.

### `tools/test-check-frames.sh`

Self-test of `tools/check-frames.sh` on folders made in the test run:

- a Linux frame without its Windows frame fails (0.4.5 and 0.5.0 failed the Windows gate for such a scene: RULES #142) unless HANDOFF's PW list names it in backticks, as a whole name and inside the list;
- a Windows-only frame is listed and passes;
- a HANDOFF without the PW list and a folder without Linux frames fail;
- the repository's own frames pass as they are, and a copy with one Windows frame taken away fails.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-frames.sh
```

### `tools/test-check-test-env.ps1`

Self-test of `tools\check-test-env.ps1`: a made-up tree in the test run folder gets one script per form the check must refuse, one at a time, and the check must name that file and line and exit 1. Then:

- the forms it must let pass, an exemption that matches nothing, a file that does not parse (exit 2);
- lane b's first `ssh.ps1` of PW5 (the one whose `haetty ssh --list` ran the real `tailscale.exe`, 11e4044), when this clone has that commit;
- RULES #150's forms (a script that runs haetty without the guard, the guard named only in a comment or a string, a `$NoGuard` entry that matches nothing or whose file is gone, and what passes) and `daemon-crash.ps1` as of 62a029d (it would start haetty with the real profile: the guard of its time did not move `USERPROFILE`);
- this checkout itself (exit 0).

```text
pwsh -NoProfile -File tools\test-check-test-env.ps1
```

- Exit code: the number of failed checks.

### `tools/test-check-test-portability.sh`

Self-test of `tools/check-test-portability.py` on sources written into the test run. The mistakes of 2026-12-02 that b1939be fixed are found (RULES #140, #141) and their corrected forms are not:

- a path between quotes in a `format!` string holding JSON, in a `#[cfg(test)]` module and in a `tests/` file (the two `tests/` cases are the ones a Windows path's backslashes hid from the check itself);
- `claude_integration` on a shell session in a `tests/` file;
- a shell started from a test without `haetty_testkit::isolated` (RULES #151).

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-test-portability.sh
```

- `HAETTY_PYTHON`: the Python 3 to run the check with (default `python3`; `tools\gate.ps1` passes the one it found).

### `tools/test-check-waits.sh`

Self-test of `tools/check-waits.sh` in a throwaway repository of the test run:

- a loop that waits for a process found by its name or command line fails (the waiting shell's own command line holds the pattern: 2026-12-02 and P6, 15 h); a bare `wait` fails; a wait by PID or a child lookup by parent PID passes;
- in a `.ps1` every wait without a time limit fails (RULES #139: `.WaitForExit()` and `.WaitOne()` without a time, `Wait-Process` and `Wait-Job` without `-Timeout`, `Start-Process -Wait`, `Receive-Job -Wait`) and the same wait with its limit passes;
- outside a git repository `check-waits.sh` answers 2 (`check-comments.sh` does too): both read the file list from git, and an empty list is no pass.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-waits.sh
```

### `tools/test-dev-run.ps1`

Self-test of `tools/dev-run.ps1` (no window, no build): `LOCALAPPDATA` and `APPDATA` point into the test run, so the "stable" and "dev" directories are fakes there. Checks `-Check` with a Windows `haetty.exe` (`-Exe`; the build of this tree) copied to the fake dev bin folder, plus a windowless fake binary on its own test pipe under Windows PowerShell 5.1 (empty argument list and failed `Start-Process`). Run with pwsh from the WSL checkout:

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File tools\test-dev-run.ps1 -Exe <haetty.exe>
```

### `tools/test-dev-run.sh`

Self-test of `tools/dev-run.sh` with a fake HOME, XDG directories and runtime directory inside the test run (the real stable instance is never involved):

- the checks print both instances and pass;
- every override or config line that points at the stable instance is refused;
- a real start (under Xvfb) brings up a dev daemon on the dev socket and nothing at the stable one; the dev daemon is then stopped by its PID;
- from a stable tab (its normal use): a (fake) stable haetty runs `dev-run --check` as its tab's program, with exactly the environment a stable session passes on (`HAETTY_SESSION_ID`, an empty `HAETTY_INSTANCE`, …).

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-dev-run.sh      (uses the release build in $CARGO_TARGET_DIR)
```

- The fake runtime directory has no compositor: a desktop's `WAYLAND_DISPLAY` would send the GUI to Wayland and it would not start (kramers, GNOME Wayland, 2026-11-12); the script unsets it. The real start runs under Xvfb.
- The script's exit line (a line that starts with `rc=`) is awaited with `haetty wait file`, not a sleep loop.

### `tools/test-gate-summary.sh`

Self-test of `tools/gate-summary.sh`, of the wrapper at the top of `scripts/gate.sh` and of `tools/stage/c.sh` (in the gate). Fixture logs in the gate's format: a passing log is at most 9 lines and ends with `GATE fail=0` (cargo test and `TOTAL` sums, the docs line, one sizes line, the linkage count, no build chatter); a failing log shows each failed step with its own lines and its `GATE STEP FAILED` line, names the steps, ends with its verdict and leaves out the sizes, linkage, docs and self-test lines; a 100-line step is cut at `HAETTY_GATE_STEP_LINES` and says where the rest is; a 500-character line is cut; a log with no verdict, a missing log and a wrong call fail; `--run` keeps standard output and error in the log, returns the command's exit status and prints the whole output with `HAETTY_GATE_VERBOSE=1`. The wrapper is the real top of `gate.sh` in a scratch folder with a fake step list: the whole output reaches `gate-last.log`, the arguments reach the inner run, the exit status is kept. `c.sh` runs in a scratch repository with fake gates: a passing summary commits and `c.sh` leaves the gate's log alone, a failing one commits nothing, an old unbounded gate is saved by `c.sh` and the screen stays bounded.

```text
tools/test-gate-summary.sh
```

### `tools/test-heavy.ps1`

Self-test of `tools/heavy.ps1`. From the WSL checkout (`\\wsl.localhost\<distro>\…\haetty\tools`): with WSL's `heavy.sh`, Windows and WSL jobs share the same two slots; slots in a private directory under the WSL `/tmp`. From any other checkout: the Windows-only lock-file slots, in a private folder under `%SystemDrive%\haetty-test`. No window is opened.

```text
pwsh -File tools\test-heavy.ps1
```

- Cases: two WSL jobs hold both slots and a Windows job waits for one; two Windows jobs hold both slots and a WSL job waits; nested: a WSL `heavy.sh` inside a Windows slot takes no second slot (`HAETTY_HEAVY_SLOT` through `WSLENV`); a Windows holder killed by its PID frees its slot.

### `tools/test-heavy.sh`

Self-test of `tools/heavy.sh` (slots in a private directory of the test run, not the real `/tmp/haetty-heavy`):

- with two slots a third job waits until one ends, and the log says how long;
- a nested call takes no slot;
- a child left running by a job keeps no slot;
- a killed `heavy.sh` (SIGKILL) frees its slot at once;
- `--hold` (`heavy.ps1`'s way) holds the slot until stdin closes;
- `--status` counts.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-heavy.sh
```

### `tools/test-hooks.sh`

Self-test of the git hooks: a scratch repository and a bare remote in the run directory, with `core.hooksPath` set
there only, a fake `cargo` and `shellcheck` first on `PATH`, `HOME` in the run directory and `HAETTY_HEAVY_SLOT` set
so no real heavy slot is taken. It covers the cases a hook blocks (co-author line, comment, shellcheck warning, no
shellcheck, fmt, clippy warning, unstaged change, failing build, failing unit test, a branch that is not checked out)
and passes (clean script, clean Rust change, changes outside `haetty/`), and which cargo commands ran. In Git Bash
or MSYS it adds the Windows cases (cargo gets the gnu target; without `flock`: a job in a private `heavy.ps1` slot
returns its exit status and the slot is logged and given back, a command that cannot start fails, no `heavy.ps1`
means one line and exit 2 with nothing run); elsewhere it says `SKIP` for them.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-hooks.sh
```

### `tools/test-install-stable.ps1`

Self-test of `install-stable.ps1` (Windows). Installs two commits under a prefix inside the test run directory (never the real `%LOCALAPPDATA%`; `APPDATA`, for the Start menu shortcut, points into the run too). Checks:

- the read-only files (`haetty-headless.exe` among them), the `current` junction, `--version`, the shortcut and its
  AppUserModelID;
- rollback, reinstall (only activates);
- that the user PATH and the real install folder are untouched;
- that a real prefix is refused before anything is built;
- that no temporary worktree is left, and that the run directory is removed after a run without failures.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File tools\test-install-stable.ps1 REF1 REF2
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File tools\test-install-stable.ps1 REF1 REF2 -TargetDir DIR
```

- `-TargetDir DIR` is passed to every install: a cargo cache of the test's own. Use it while a program built in the
  default cache (`target-win\stable-install`) runs, so no build of the test writes over a file in use.

- Takes a heavy slot (`Enter-HaettyHeavy`): at most two heavy jobs, Linux and Windows together.

### `tools/test-install-stable.sh`

Self-test of `install-stable.sh` (Linux). Installs two commits into a prefix inside the test run directory, never the real `~/.local`. Checks:

- layout, permissions, the link, `--version`, the desktop entry;
- rollback, reinstall (only activates, no build), cleanup (no worktree left; the real home untouched);
- that a real prefix is refused before anything is built or written;
- that a release tag whose crate version differs is refused before building (a throwaway tag in a clone inside the run directory; the real repository gets no tag; a matching tag passes: `REF1` is the real tag `haetty-v0.1.0`).

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-install-stable.sh REF1 REF2
```

- Takes a heavy slot (`tools/heavy.sh`): at most two heavy jobs.

### `tools/test-known-gate-judge.sh`

Self-test of `tools/known-gate-judge.sh`: a line naming one test covers that test's failure only; another failing test, a build error or a missing result, and every other step stay uncovered; a plain step covers as before.

```text
tools/test-known-gate-judge.sh
```

### `tools/test-msg-check.sh`

Self-test of `tools/stage/msg-check.sh` (RULES #43): co-author and generator lines are refused, another author is refused, a plain message by the configured user passes; on a branch `haetty/issue-N` the last line `Fixes #N` and a `(#N)` in the top section of the scratch repository's CHANGELOG are required (a wrong or longer number, a line not last, `(#N)` only in an older section, no CHANGELOG, `haetty/issue-N-name`), on another branch or a detached HEAD they are not. Runs in a scratch repository in the run directory; unsets the inherited `GIT_*` and `HAETTY_*` run and limit variables at its top. The helper `judge` takes `WANT_EXIT DESC MESSAGE [ENV…]`.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-msg-check.sh
```

### `tools/test-push-attribution.sh`

Self-test of the attribution refusal in `tools/stage/push.sh` (rule 43; lesson L2): a push whose unpushed commits name an AI co-author or generator is refused and origin does not move; a clean commit is pushed. Runs the `push.sh` of this checkout against a scratch bare remote in the run directory, never the real origin.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-push-attribution.sh
```

### `tools/test-release.sh`

Self-test of the CHANGELOG refusal in `tools/release.sh` (RULES #46), on a scratch repository in the test run: a copy of `release.sh`, an empty `machine.sh`, a `Cargo.toml` of version 1.2.3 and one `CHANGELOG.md` per case. `cargo` on `PATH` is a stub that logs and fails, so a case that passes the refusal stops at the first build step and nothing is built, signed or uploaded (the real `cargo` is not on that `PATH`). A section without a Windows line, a line that says Windows with no verdict, a section of another version only, and a tag of such a commit are refused with no output folder and no `cargo` call; `**Windows: verified:**`, `**Windows, unverified:**`, a list item `- Windows: unverified.`, a heading without a date, `Windows: known problems` and the repository's own 0.10.0 section reach the build step. A second part runs the whole script with stubs for `cargo`, `tar`, `date` and `sha256sum` and a stub program that prints the manifest's arguments, as a Claude Code session, so it stops before signing: without `--macos` the output, the arguments and the files must be exactly those from before the option; with it the third asset is added and nothing else differs; a file that is missing, cut short, of another version, commit or system, with the tests' key, with a part missing or with a link is refused before the build, and one that changes during the build stops the release before the manifest. The notes given to the manifest and `notes.md` are compared too, for a heading with a title and one without. Needs `python3`. Unsets the inherited `GIT_*`, `HAETTY_*` run and limit variables, `HAETTY_RELEASE_TARGET`, `HAETTY_MINISIGN_KEY` and `TMPDIR` at its top.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-release.sh
```

### `tools/test-release-macos.sh`

Self-test of `tools/release-macos.sh` with stubs for `cargo`, `uname`, `otool` and `shasum`, so it runs on Linux too: the one file and its four entries, the same bytes from the tag and its commit, no worktree left, and the refusals (a tag of another version, an unknown name, another system, no `python3`, a library that is not the system's, a program of another commit, a folder that is not empty). Nothing real is built.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-release-macos.sh
```

### `tools/test-soak-verdict.sh`

The soak verdicts (`scripts/e2e/soak-verdict.py`, `scripts/e2e/windows/soak-verdict.ps1`) against the synthetic series of `scripts/e2e/soak-cases`, which both must judge alike. Linux always; Windows when pwsh is there.

### `tools/test-worktree-claim.ps1`

Self-test of the door in `tools\heavy.ps1` and of `tools\worktree-claim.ps1` under Windows PowerShell 5.1 and PowerShell 7, on a throwaway repository of the test run with one linked worktree, a space in its path (copies of the scripts under `haetty\tools` as in the real tree, heavy slots of its own; no real worktree is claimed, no window is opened). A job is a script that dot-sources `heavy.ps1` with `$ErrorActionPreference = "Stop"` and calls `Enter-HaettyHeavy`, as the gate does. Checks:

- `heavy.ps1` copied outside any repository, and a worktree without a claim, take a slot as before;
- in a claimed worktree a job without a name or under another name is refused and does not run, also when the claim was not seen for three hours (and is told it is stale);
- a refusal never names the holder, not even to a replaced start after a take-over;
- the holder's job runs and the claim counts as seen; `heavy.ps1 -Label .. -- CMD` passes the holder's exit code on;
- a `heavy.ps1` run that breaks before the command's exit code is read exits 1 and gives its slot back itself (an `end` line in the log);
- a job nested in a slot is not asked again;
- a linked worktree (a `.git` file, an absolute or a relative gitdir) has a claim of its own;
- a claim file without a name lets nobody in;
- `worktree-claim.ps1` exits 1 when its bash cannot be started (a copy that is given a folder in place of `bash.exe`).

The claim is made, taken over and released through `worktree-claim.ps1` (Git Bash), so both sides read one file.

```text
pwsh -NoProfile -File tools\test-worktree-claim.ps1        (HAETTY_TEST_TMP: default %SystemDrive%\haetty-test)
```

### `tools/test-worktree-claim.sh`

Self-test of `tools/worktree-claim.sh` and of the door in `tools/heavy.sh`, on a throwaway repository of the test run with one linked worktree, a space in its path (copies of both scripts under `haetty/tools`, as in the real tree; no real worktree is claimed). Claim side:

- a worktree without a claim behaves as before; the holder's name passes;
- a second name and no name are refused, and the refusal says since when it is claimed and how it is taken over, but never the holder's name (only `status` shows it), not even to a replaced start that comes back after a take-over;
- a linked worktree has a claim of its own;
- a claim not seen for three hours is reported as stale and still lets nobody else in;
- a take-over needs a reason and logs it with the old holder, and the replaced start is refused when it comes back;
- a release frees the worktree; a name an earlier start used is refused.

The door: `heavy.sh` refuses a job under another name or none (exit 3, the job does not run), runs the holder's and passes its exit code on, does not ask a nested job or `--status`, and runs as before in an unclaimed worktree, outside any repository, without `worktree-claim.sh` beside it and when that script fails without refusing. Where `flock` is missing (Git Bash) a stand-in that always gets the lock is used: the door is what is tested, not the slots.

```text
HAETTY_TEST_TMP=/tmp/haetty-test tools/test-worktree-claim.sh
```

### `tools/windows-catchup.ps1`

The Windows GUI checks in one run, without WSL (stage PW, W7): start it once from a PowerShell window when you leave the desk, not from Claude Code, and read one result file afterwards.

```text
pwsh -NoProfile -ExecutionPolicy Bypass -File <checkout>\haetty\tools\windows-catchup.ps1
```

It:

1. builds this checkout natively (`tools\build.ps1 -Profile release`, which takes a heavy-job slot) and copies `haetty.exe` and `haetty-headless.exe` (the claude proxy runs it) to `-OutDir\bin` (default `-OutDir`: `%SystemDrive%\haetty-night\haetty-catchup`; one in `%SystemDrive%\Users` or `%PUBLIC%` is refused); `-NoBuild` uses the two files of the last run there;
2. runs the end-to-end scripts of `scripts\e2e\windows` in this order, each only after 120 s without any keyboard or mouse input (it waits up to `-IdleWaitMinutes` for that; the scripts' own keys count as input):
   - `focus-probe`: can this session bring a haetty window to the foreground? (with the DIAG lines)
   - `tabs`: the tab features
   - `orchestrator`: a task, its worktree, the worker tab, removal (the seven-question wizard)
   - `settings`: the settings button and panel (also the click at the display's scale: run at 150 % too)
   - `diff`: the diff overlay from the sidebar's Files and Ctrl+Shift+D, its keys, diff-after-edit
   - `sidebar`: the claude proxy typed in a cmd tab, the sidebar's agents, restore with `--resume`, its keyboard
   - `coordinator`: task new, workers, wait worker, a click on a detached worker, observe-workers
   - `select`: selection by mouse (byte counts from the log: the real clipboard is never used)
   - `inline-diff`: Claude Code's edit blocks redrawn side by side through ConPTY
   - `messages`: send, ask, Stop messages, handoff, Move tab to new window
   - `title-save`: a cmd and a PowerShell title showing the running command: never in the tab sets or the log
   - `real-claude`: `real-claude-check.ps1`: the folder-trust question (Down, then Enter on Yes), a `versions\X.Y.Z` claude
   - `lessons`: the lessons file's lock on NTFS, the mark, the note line, the Lessons overlay, encode, `--rule`
   - `sessions`: the session browser: `haetty sessions --json` over fake transcripts in a test `%USERPROFILE%\.claude` (Windows paths), then the overlay: Ctrl+Shift+O, the palette, Enter, f, d, r, p, h
   - `connections`: the Connections screen over a made-up Claude Code configuration (the project's key in `.claude.json` spelled with `/` and a lower-case drive letter): the sidebar's tool counts, Enter, x, the filter, "Add a server" typed and not run, `haetty mcp install --print`
   - `ssh`: SSH tabs and the Hosts screen against a test sshd of the run (Git for Windows' `sshd.exe` on 127.0.0.1; `sshd.ps1`), through Windows' own `ssh.exe` and Git's: `haetty ssh --list`, sessions in both console hosts, the drop's 255 without a window; then in a window the Hosts screen, Enter, the drop and Enter reconnecting, `c`, a saved tab set, `haetty ssh HOST`
   - `tailscale`: Tailscale on the Hosts screen with a fake `tailscale.exe` of the run (never the PC's own): the lookup and the list without a window; then the state line, u, Enter in a new tab, x, p, a refused change shown again without sudo, and OSC 7501 marks with program-status on and off
   - `remote`: remote-daemon tabs against the same kind of test sshd, its remote a second haetty of the run: the window's link without a window (a unit test of the build, the drop, a silent drop, the refusals, a passphrase), then in a window Enter on a daemon host, the remote tab's sidebar, the drop and the reconnect by itself, `c` with a fake claude on the remote, the restart reattaching, a passphrase on the tab's line, a plain ssh host (builds the unit tests: `tools\windows-env.ps1`)
   - `kill-shells`: `daemon-kill-shells.ps1`: a daemon ended by its PID leaves nothing of a cmd, a PowerShell and a Git Bash tab, also while they start programs (a window, no key sent)
   - `tab-ctrl-c`: `tab-ctrl-c.ps1`: Ctrl+C ends a `ping` in cmd and Windows PowerShell under the daemon the window started; another tab and the daemon stay (a window on a desktop of its own)
   - `update`: the in-app update against the TEST-ONLY release server (`tools\build.ps1 -UpdateTest` builds it and the two test versions): Download and install, Restart now, Roll back, a version that ends at once, the single file replaced
   - `newtab-program`: `newtab-program.ps1`: the default tab is Windows PowerShell, `new-tab-program` changes it
   - `profiles`: `profiles.ps1`: Ctrl+Shift+1 … 9 open the shells this PC has (cmd, Windows PowerShell, pwsh, Git Bash, each WSL distribution, MSYS2, Cygwin), written, hidden and missing profiles
   - `soak-ghostty`: `soak.ps1` for `-SoakMinutes` (default 10) on libghostty (`HAETTY_E2E_ENGINE=ghostty`)
   - `soak-native`: the same on the native engine (`HAETTY_E2E_ENGINE=native`)

   and, with `-TaskFocusProbe`, `focus-probe.ps1` once more from a scheduled task of its own (run level Limited, as the night runs; the task is removed again) to compare the two DIAG lines;
3. stops a script at once when you touch the keyboard or the mouse, or when another window takes the foreground (no more keys are sent). The stopped item starts once more (`-Restarts`, default 1) after the desktop has been idle again; stopped again it is `FAIL (stopped ...)`. The row and the log say what stopped it: input (whether the pointer moved) or the foreground, and the program whose window was in front (never a window title);
4. writes `-OutDir\result-<date-time>.txt` (copied to `latest.txt`): a table with PASS / FAIL / NOT-RUN per item and the log path of each failed item, every DIAG line, then each failed item's log; the full logs are in `-OutDir\logs`.

- `-Only a,b` runs those items only.
- Isolation: every haetty of the run is a dev instance in `HAETTY_TEST_TMP` (default `$env:SystemDrive\haetty-test`; `test-guard.ps1`); `LOCALAPPDATA` and `APPDATA` of the scripts point into `-OutDir\profile`, so the real profile is never touched. The computer is kept awake and the screen on while it runs.
- `-DryRun`: nothing is built, started or sent: the scripts are parsed, the files and tools are checked and the plan is printed, with the test folder; a refused one is a problem.
- Exit code: 0, or 1 when the dry run found a problem, 2 when started from Claude Code.

### `tools/windows-shortcut.ps1`

Dot-sourced. `Set-HaettyShortcutAppId PATH ID` writes a shortcut's `System.AppUserModel.ID` (the shell's property
store, `SHGetPropertyStoreFromParsingName` read-write, C# through `Add-Type`); `Get-HaettyShortcutAppId PATH` reads
it (`$null` when there is none). Works in PowerShell 7 and Windows PowerShell 5.1. Used by `install-stable.ps1` and
`test-install-stable.ps1`.

### `tools/windows-env.ps1`

The Windows build and test environment, without WSL (`docs/dev-commands.md`, "Building on Windows (without WSL)"). Dot-source it from `tools\build.ps1`, `tools\gate.ps1` and other scripts:

```text
. tools\windows-env.ps1
Set-HaettyBuildEnv           # PATH, toolchain and caches for cargo; throws with the install command when a tool is missing
Get-HaettyMingwTool strip    # the full path of a MinGW-w64 tool (strip, objdump), or $null
Enter-HaettyTestEnv          # isolation for native tests: a run directory that becomes HAETTY_TEST_TMP (the
                             # tests' own folders go inside it), and Set-HaettyClaudeGuard's whole environment in it
                             # (test-guard.ps1: profile, ProgramFiles family, ssh and git configs, PATH without
                             # claude, tailscale or another haetty.exe)
$s = Enter-HaettyLinuxCheckEnv; … ; Exit-HaettyLinuxCheckEnv $s
```

- `Enter-HaettyLinuxCheckEnv` is for `cargo check|clippy --target x86_64-unknown-linux-gnu --no-default-features -p <Get-HaettyLinuxCheckPackages>`: Linux code is type-checked on Windows (nothing is linked or run). Its own target folder (`CARGO_TARGET_DIR` + `-linux`); C sources of a build script (ring) go through `zig cc -target x86_64-linux-gnu`, with `CRATE_CC_NO_DEFAULTS` so that cc passes no `--target` of its own, which zig refuses. Not covered: the Ghostty engine (default features; its Zig build for Linux unpacks symbolic links, which a Windows account without that right cannot), `haetty-vtdiff`. Needs the rustup target `x86_64-unknown-linux-gnu`.

Tools, all under the user's folder (nothing in the system PATH or the registry):

- `HAETTY_TOOLS`: default `%USERPROFILE%\haetty-tools`.
- `HAETTY_ZIG_BIN`: the folder holding `zig.exe` 0.15.2, default `$HAETTY_TOOLS\zig-x86_64-windows-0.15.2`.
- `HAETTY_MINGW_BIN`: WinLibs' `mingw64\bin` (strip, objdump only), default `$HAETTY_TOOLS\mingw64\bin`.
- `HAETTY_RUST_VERSION`: the Rust version (1.99.1, stable, …); default: the newest one installed for both hosts below.
- `CARGO_TARGET_DIR`: default `target-win` beside the haetty folder's `target` (the gate's own folder).

Two rustup toolchains of the same version, both under `%USERPROFILE%\.rustup`:

- `<version>-x86_64-pc-windows-msvc` with the target `x86_64-pc-windows-gnu`: rustc and cargo. A Windows-hosted build of `x86_64-pc-windows-gnu` then counts as a cross build for `libghostty-vt-sys`, which passes `-Dtarget` to Zig only when cross-compiling; a gnu-hosted rustc builds "natively" and Ghostty's `build.zig` picks the MSVC ABI, whose C++ objects (simdutf) do not link with MinGW. Build scripts and proc macros link with MSVC's `link.exe` (Visual Studio Build Tools, C++).
- `<version>-x86_64-pc-windows-gnu`: only its self-contained gcc and ld (binutils 2.44, rust-mingw) are used, as the linker of `x86_64-pc-windows-gnu`.

The linker is named explicitly and finds its own ld through `-B`: WinLibs' ld (binutils 2.47) leaves Zig's weak `___chkstk_ms` undefined ("relocation truncated to fit"). WinLibs' folder is on PATH for `dlltool.exe` (windows-sys' raw-dylib imports; rust-mingw's dlltool looks for an `as.exe` beside itself, which rust-mingw does not ship); its `windres` (`WINDRES`: the icon resource of `haetty.exe`, `crates/haetty-gui/build.rs`), strip and objdump are called by full path. Other folders holding a `gcc.exe` or a `zig.exe` are taken off PATH.

### `tools/worktree-claim.ps1`

The Windows side of `tools/worktree-claim.sh` (one helper per worktree, RULES #21): the same commands, run by that script in Git Bash, on the worktree this checkout is. The door in `tools\heavy.ps1` does not need this file or Git Bash: it reads the claim itself.

```text
pwsh -NoProfile -File tools\worktree-claim.ps1 claim NAME [NOTE]
pwsh -NoProfile -File tools\worktree-claim.ps1 check [NAME] | release NAME | take-over NAME REASON | status
```

- Exit code: the script's (0 done or passing, 1 refused, 2 usage); 2 without Git Bash.

### `tools/worktree-claim.sh`

One helper per worktree (RULES #21), as far as a file can hold it: a claim on the worktree this checkout is, kept in that worktree's own git directory (`haetty-claim` and `haetty-claim.log`: never committed, one per worktree, gone with `git worktree remove`). Whoever starts helpers claims a worktree once per start, under a name of that start's own, and hands the name over in the start prompt; the helper's commands carry it as `HAETTY_CLAIM=NAME`. The door is `tools/heavy.sh` and `tools/heavy.ps1`: in a claimed worktree a heavy job under another name, or under none, is refused (exit 3). A worktree without a claim behaves as it always did.

```text
tools/worktree-claim.sh claim NAME [NOTE]        take a free worktree; refused (exit 1) while it is claimed, and
                                                 for a name an earlier start used here
tools/worktree-claim.sh check [NAME]             NAME (default $HAETTY_CLAIM) is the holder's: exit 0, and the claim
                                                 counts as seen now; another name or none: exit 1 with since when
                                                 it is claimed; no claim: exit 0 and silent
tools/worktree-claim.sh release NAME             the holder gives it back
tools/worktree-claim.sh take-over NAME REASON    NAME replaces the holder and the reason goes to the log: the
                                                 decision of the session that started the helpers or of the person,
                                                 never a helper's
tools/worktree-claim.sh status                   free, or who holds it since when and when it was last seen: the
                                                 only output that names the holder (no refusal does)
```

- A claim not seen for `$HAETTY_CLAIM_STALE_MIN` minutes (default 120; a gate or a soak is one job, seen at its start) is called stale: its holder may have been cut off. That is a label for whoever decides a take-over; age lets nobody in.
- Held: another helper or session, the starting session in a helper's worktree, a replaced start that comes back.
- Not held: two copies of one helper (one name, one prompt), a party that reads the holder's name from `status`, the claim file or its log, file edits and plain git commands (they pass no door).

### `tools/zig-cc-glibc.sh`

The Linux linker for a release that runs on an older glibc (design/16 item 29): Zig's cc with a glibc-versioned target. Rust's `-lgcc_s` becomes Zig's `-lunwind`; `-Wl,-O1`, which lld ignores with a warning, is dropped.

- `HAETTY_GLIBC` picks the version (default 2.35).
- It is the Linux linker of every build: `.cargo/config.toml`.

### `tools/check-docs.py`

Keeps what a session reads small and its pointers true (stage PA; RULES #48).

```text
python3 -I tools/check-docs.py [--list]      (the gate runs it; --list prints the reading table of PA's A1)
```

Fails when:
- `docs/HANDOFF.md` has 400 lines or more;
- `CLAUDE.md` is larger than `CLAUDE_MAX` bytes;
- what a session always reads (`CLAUDE.md` and the files under its heading "Always read") is larger than `ALWAYS_MAX` bytes;
- a link or a backticked repository path in a file of `ALWAYS` or `POINTED` no longer exists.

### `tools/check-moved-lines.py`

Checks that a restructured document lost nothing: every non-blank line of `OLD` must still exist, character for
character (trailing spaces ignored), as a line of one of the `NEW` files.

```text
tools/check-moved-lines.py OLD NEW [NEW ...]
git show HEAD:haetty/docs/HANDOFF.md > /tmp/old.md
tools/check-moved-lines.py /tmp/old.md docs/HANDOFF.md docs/history/*.md
```

- Prints the counts (lines checked, found in each file) and every missing line with its line number in `OLD`.
- Exits 1 if any line is missing.
- Lines that only mark the progress of a running stage (`> **In progress:** …`) are not required: they are removed on
  purpose when a stage ends.

### `tools/check-test-portability.py`

Finds, in the Rust sources, three ways a test breaks where it was not written (PW2; RULES #140, #141, #151).

```text
tools/check-test-portability.py [ROOT]   (ROOT: the haetty folder; default this script's parent)
```

- `json-path`: a path from `to_str()`, `display()` or `to_string_lossy()` put between quotes into JSON made with
  `format!`. A Windows path's backslashes are no JSON. Write it with `{name:?}` or build the JSON with `serde_json`.
- `shell-claude`: `claude_integration` on a session whose program is a shell, with a daemon that is not
  `common::proxy_layout`'s (`haetty-headless.exe` beside it). A Windows daemon gives such a tab Claude Code's state only
  with that file beside its executable. Use a program named claude (a fake), the daemon of `proxy_layout`, or
  `#[cfg(unix)]`.
- `shell-home`: a test that starts `script`, bash, zsh or fish without `haetty_testkit::isolated` in the same function.
  That shell reads the person's start files from the real `HOME` (`.zshenv` always; `script` runs `$SHELL`), which can
  put the installed claude first on `PATH`, so the test starts the real Claude Code (pauli, 2026-12-12).

### `tools/ghostty-ref/ghostty-ref.c`

The reference engine of `haetty-vtdiff`: a line-protocol server on libghostty-vt, built by `tools/ghostty-ref/build.sh`
from the Ghostty checkout pinned there (commit `e035beb`). It mirrors `crates/haetty-core/src/ghostty.rs`
(libghostty-vt 0.2.2, Ghostty `a887df4`). The protocol, the mapping and every deviation are in
`tools/ghostty-ref/README.md`.

- `CellFlags` bits follow `crates/haetty-core/src/types.rs`; the terminal setup (colours `kFg` and so on) follows
  `init()` in `crates/haetty-vtdiff/src/main.rs`.
- Callbacks are installed in `srv_init`, in the order of `GhosttyEngine::new`: callbacks, colours, resize; the caller
  then drops any replies made so far. `srv_init` returns NULL on success, else a message.
- Device attributes (`on_device_attributes`) answer as 0.2.2 did: VT220 with 132 columns, selective erase, ANSI colour
  and clipboard; secondary type VT220, firmware 1, ROM 0; unit ID 0.
- Clipboard writes are not answered (`on_clipboard_write`): the 0.2.2 engine never reported OSC 5522 writes.
- The title report (CSI 21 t) and the glyph protocol stay at main's defaults, which are off: haetty answers neither,
  so the reference must not either.
- Scrollback: main's default is 10,000 bytes; 0.2.2 took the byte count the caller gave, so the given count is passed on.
- `srv_resize`: main's core ends synchronized output (mode 2026) on every valid resize, and so did 0.2.2's C API
  (`c/terminal.zig`). Nothing is put back.
- Snapshot (`snap`): a fresh render state each time, as `snapshot_fresh` does. It returns NULL on success, else a message,
  and the caller then discards `s->out`.
  - Rows: exactly `rows` lines, each padded or cut to `cols` cells.
  - The cursor is reported only when the mode shows it and it is inside the viewport.
  - A cell token is `flags:width:fg:bg:ul:ulk:ulc:text:link`. Text is the whole grapheme cluster as UTF-8, empty for a
    blank cell. Colours are resolved; `NO_VALUE` means the cell uses the default. Attributes and underline are given
    only for a styled cell, as in `ghostty.rs`. A link is given only when the row and the cell both carry the hyperlink
    flag. `link_uri` returns 0 when a cell has none.
  - `sbrows_of` counts the rows of the viewport that are not in the scrollback: total minus rows.
- Dump: 0.2.2 zeroed every formatter extra; the new default (palette, style, hyperlink) is off.
- `handle` takes one request line and returns true for quit. `hex_decode` returns the byte count, or -1. A failed init
  leaves no terminal behind.

### `tools/pa-eval/blind.py`

```text
python3 -I tools/pa-eval/blind.py OUT
```

PA evaluation: copies each run's `diff.patch`, `commits.txt` and `score.txt` into `OUT/TASK/LETTER`, the letters shuffled
with a fixed seed, and the task text into `OUT/TASK/TASK.txt`. The key goes to `OUT.key`, not into `OUT`. A session that
did not run the tasks then reads `OUT` with the prompt in `tools/pa-eval/blind-review.md`.

### `tools/pa-eval/table.py`

```text
python3 -I tools/pa-eval/table.py [--json]
```

PA evaluation: one table row per run under `$PA_EVAL_ROOT/runs` (default `~/build/pa-eval/runs`): wall time, cost,
tokens and tool calls summed over the run, the scores, and the documents it opened through Read/Grep/Glob or named in a
Bash command.

### `tools/vtdiff-sides.py`

Joins two vtdiff outcome files (`haetty-vtdiff --outcomes FILE`, one per reference) and prints the side-by-side report:
per reference the verdicts, and how the two references' results relate.

```text
tools/vtdiff-sides.py MAIN.tsv OLD.tsv
```

Each run is one (input, cutting) pair. With main = `ghostty-main` and old = `ghostty-0.2.2`, the classes are:
- agree: both identical, or both differ from `haetty-vt`;
- 0.2.2 defect: `haetty-vt` equals main on the run (main identical) and 0.2.2 differs, so the difference is 0.2.2's;
- native follows 0.2.2: `haetty-vt` equals 0.2.2 on the run (0.2.2 identical) and main differs, so it is a difference to
  fix (or to explain) under main;
- other: both differ from `haetty-vt`.

### `tools/zsh-start-time.py`

```text
python3 -I tools/zsh-start-time.py DIR crates/haetty-cc/src/shell/zshenv.zsh
```

Times zsh to the first prompt with and without the shell integration (stage PI): 200 runs each, interleaved, in a PTY,
in an isolated home under `DIR` (a `.zshrc` that puts `~/.local/bin` first). Writes only in `DIR`.
