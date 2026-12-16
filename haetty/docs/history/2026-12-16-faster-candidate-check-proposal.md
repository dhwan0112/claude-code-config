# Proposal: a faster candidate check that stays as safe (2026-12-16)

Asked for by the person on 2026-12-16, while the seventh candidate check of 0.10.0 was running. This is a plan
only: nothing here changes the 0.10.0 check, a script or a rule. The decisions it needs are in
`docs/waiting-for-person.md`.

## Where the time goes today

Measured on kramers (8 threads) in the seventh check of 0.10.0 (`04b1b9b`, 215 commits since `haetty-v0.9.0`):

| Step | Time | Share |
|---|---|---|
| run-all (every e2e script) | 28 min | 5 % |
| soak, ghostty engine | 10 min | 2 % |
| soak, native engine | 10 min | 2 % |
| install | 4 min | 1 % |
| release build | 5 min | 1 % |
| check-range over 215 commits | about 9 h 40 min at 2.7 min a commit | 90 % |

Everything but check-range takes under an hour. So the plan is about check-range; the other steps are looked at
only at the end.

What check-range does for each commit whose code differs from the one before it: a fresh worktree, `cargo fmt
--check`, the portability check, clippy for Linux (every `.rs` touched first, so it really runs), clippy for
Windows, and the whole `cargo test --no-fail-fast`. A commit that changes only documents is already skipped.

Three facts make it slow in a way that buys little:

1. **The work was already done once.** `tools/stage/push.sh` runs the same check-range over every commit before
   it reaches `main`. At a release every one of those commits is checked a second time, from nothing.
2. **The whole check restarts on any change.** Adding one line to `tools/known-gate-failures` makes a new commit,
   and the check starts again from the first commit. Checks two to seven of 0.10.0 each repeated about nine hours
   for that reason.
3. **Old commits fail only for reasons that say nothing about the release.** Every failure in checks one to six
   was a timing test under load in a commit that a later commit had already fixed. None was a defect in the code
   that would ship.

## The options

Times are for a range like 0.10.0's: 215 commits, 9 h 40 min today.

### A. Remember each commit's result (recommended first)

Keep a small file per checked code state outside the repository, for example
`~/.cache/haetty/check-range/CODE-TOOLCHAIN-SCRIPT`, holding the steps that passed or failed. The key is the hash
of the tree without documents (check-range's `code_of` already computes it), the Rust and Zig versions, and the
hash of `tools/check-range.sh` itself. At a release, a commit whose key has a stored PASS is reported as
`PASS (checked 2026-12-10 at push)` and not rebuilt. A stored FAIL is never trusted: it is run again.

- **Saves:** nearly all of it. In 0.10.0's range every commit had been pushed through check-range, so a release
  would rebuild only commits with no stored result. Expected: minutes instead of nine hours. A restart after a
  change to the known list costs the new commit only.
- **Risk:** a result stored on one day is believed on another. What could differ: the toolchain (in the key), the
  script (in the key), system libraries and the machine (not in the key). A stored PASS written by a broken or
  tampered run would be believed.
- **What still catches the same defects:** the tip, which is what ships, is always built and tested fresh, with
  the e2e scripts and both soaks. The store lives outside the repository and is written only by check-range
  after a real run. Add the machine name to the key so a result from another machine is not believed unless the
  person allows it (see C).

### B. Full tests only where they tell something

For every commit keep format, the portability check and both clippy runs (they are cheap after the first and
catch a commit that does not build). Run the full tests at the tip, at each merge commit, at every commit that
touches a protected area, and at one commit in every ten.

- **Saves:** the tests are roughly two thirds of a commit's 2.7 minutes. About 6 h of 9 h 40 min for this range,
  when A's store is empty. With A in place B saves little more.
- **Risk:** a commit in the middle that builds but whose tests fail is not seen. That breaks `git bisect` at that
  commit. It does not affect what ships.
- **What still catches the same defects:** the tip's full tests catch any failure still present. The push-time
  check, which stays full, catches a failing commit when it is made. The sampled commits bound how long a broken
  stretch can be.

### C. Check each merge on pauli as it happens

A runner on pauli checks each commit when it reaches `main` and writes the result into the same store as A (or
into a file the release check on kramers can read). The release then pays for nothing but the tip.

- **Saves:** the same as A, and also the push-time wait on kramers (today a push waits for check-range in a heavy
  slot), if the push rule is changed to "pauli's result arrives after the push".
- **Risk:** a second machine becomes part of the release's evidence: its toolchain and libraries must match, its
  folders must be kept apart from RAPID's and Rakazo's, and a result it reports must be believed on kramers. If
  the push no longer waits, a failing commit can sit on `main` until pauli says so.
- **What still catches the same defects:** the tip is still checked fresh on kramers. A failing commit is still
  found, minutes later instead of before the push.
- This is waiting-for-person item "Layer 3 on pauli", already open.

### D. Compiler cache and shared build folder

`sccache` (a new tool to install) or one shared `CARGO_TARGET_DIR` for the per-commit worktrees. Today each
commit's worktree is new, but the target folder is already shared, and clippy is forced to run by touching every
source file.

- **Saves:** less than it looks. Most of a commit's time is the tests running, not compiling. Estimate: 10 to
  20 %, to be measured before anyone relies on it.
- **Risk:** a cache that serves a stale object hides a real build failure. sccache does not cache the Zig part
  (`libghostty-vt-sys`) or linking.
- **What still catches the same defects:** the release build of the tip is made without the cache.

### E. More at once

Run several commits side by side, each in its own worktree and target folder: two on kramers, more on pauli.

- **Saves:** close to half with two at once on kramers, if memory allows.
- **Risk:** this is the one option with a measured cost already. On 2026-12-16, with other builds running beside
  the check, timing tests (`friction_reaches_the_event_log`, the daemon health test, a session re-attach test)
  failed at a load average near 10 on 8 threads. A false FAIL costs a whole restart today.
- **What still catches the same defects:** nothing is skipped, so nothing more is needed; the risk is false
  failures, not missed ones. Only worth doing together with F.

### F. Make the timing tests stop failing under load (needed for E, useful alone)

Each flaky test found so far waited a fixed time for something that takes longer on a busy machine. Give them a
wait on the event itself with a long limit, or mark them as a separate group that check-range runs one at a
time after the parallel run.

- **Saves:** no time by itself. It removes the cause of every restart of 0.10.0's check.
- **Risk:** a longer limit lets a real slowdown pass. Keep the measured time in the test's output so a trend is
  visible.

### G. The soaks and the e2e run

Together under an hour, 10 % of the whole. Shrinking them saves little and they are the only steps that run the
real window and the real engines for long.

- The two 10-minute soaks could run at the same time (they use different engines): saves 10 minutes, with the
  same load risk as E for the soak verdict, which is a memory and thread trend. Not recommended.
- `run-all` could skip an e2e script whose inputs did not change since the last tag: saves a part of 28 minutes,
  and risks missing a break caused by a change elsewhere. Not recommended for a release; fine for a stage's own
  gate.

### H. A known-list change does not restart the check

When the only difference between the checked commit and the new candidate is `tools/known-gate-failures`, reuse
every step's result and re-judge the failed commits against the new list.

- **Saves:** a whole restart each time (nine hours, four times in 0.10.0).
- **Risk:** small. The list is data read by the judge; it changes no built file. The rule today says a tag needs
  "the full candidate check" of the tagged commit, so this needs the rule's wording changed.
- With A this comes for free, because every commit's result is stored and only the judging is redone.

## What each kind of defect is caught by, under the recommended plan

| Defect | Caught by |
|---|---|
| The release does not build, or a test fails, at the tip | fresh full check of the tip (unchanged) |
| A window or engine defect | `run-all` and both soaks at the tip (unchanged) |
| A commit in the middle does not build or fails clippy | the push-time check, stored; rebuilt at the release if not stored |
| A commit in the middle fails a test | the push-time full check, stored |
| A Windows build break | Windows clippy at every commit (unchanged); the Windows PC for the rest |
| A stale or wrong stored result | the key (code, toolchain, script, machine); a stored FAIL is never believed; the tip is never taken from the store |
| A flaky test | F; until then the known list with named tests |

## Recommended plan, in order

1. **F first**: fix the timing tests that failed under load. Small, no rule change, and it makes everything after
   it less fragile.
2. **A**: the result store, written by every check-range run and read by the release check. The tip is always
   fresh. This alone turns a nine-hour release check into about one hour.
3. **H** as a rule wording, which A makes true in practice: a change to the known list re-judges, it does not
   rebuild.
4. **C** only after A has been used for one release: pauli writes into the store per merge. It needs the person's
   answer on "Layer 3 on pauli".
5. **Not now:** B (little left to save once A exists, and it weakens bisecting), D (measure first), E (false
   failures cost more than it saves until F is done), G (little to save, real coverage lost).

Expected time for a release after steps 1 to 3: the tip's full check (about 3 minutes), run-all (28), two soaks
(20), install and release build (9), plus any commit without a stored result: about one hour.

## Rule changes this needs

- `CLAUDE.md`, "Tags, signing, releases": "A tag needs the full Linux candidate check … and check-range with 0
  failing" stays, with one sentence added: a commit's check-range result may come from the result store when its
  code, toolchain, script and machine match; the tagged commit itself is always checked fresh.
- `docs/RULES.md`: a new row for the store (what the key holds, that a stored FAIL is never believed, that the
  tip is never read from it), enforced by a self-test of check-range.
- `docs/SELF-HOSTING.md` and `docs/dev-commands.md`: the release steps and where the store lives.
- For H: the same `CLAUDE.md` sentence says that a candidate differing from a checked commit only in
  `tools/known-gate-failures` keeps that commit's step results.
- For C, later: which machine's results are believed, in `docs/OPERATING.md`.

## Not verified

- The split of a commit's 2.7 minutes between compiling and running tests is an estimate from watching the
  seventh check, not a measurement. Measure it before choosing D or B.
- Whether two commits side by side fit in kramers' memory (E).
- pauli's toolchain versions and free capacity (C): not looked at, because a session does not connect to pauli
  without the person's word for that task.

## Decision (2026-12-16)

### The person's words (verbatim)

> I'm adopting the faster candidate check proposal (docs/history/2026-12-16-faster-candidate-check-proposal.md), as
> recommended and in its order: fix the timing tests that fail under load; store each commit's check-range result
> when it is pushed and reuse a stored pass only when code, toolchain, check script and machine all match (never
> trust a stored fail, always check the tagged commit fresh); when the known-failures list changes, re-judge the
> stored results instead of rebuilding; decide per-merge checks on pauli after one release with the store. Record
> this decision and add the one sentence to the tag rule in CLAUDE.md. Build it only after 0.10.0 is released, and
> don't touch the running 0.10.0 check or rel/0.10.0 until then; text-only preparation now is fine.

### What it settles

- **Adopted, in this order:** F (the timing tests), A (the result store), H (a known-list change re-judges). C
  (pauli per merge) is decided after one release made with the store.
- **Not adopted:** B, D, E and G stay as written above ("Not now").
- **The store's contract:** a stored pass is reused only when the code, the toolchain, the check script and the
  machine all match; a stored fail is never trusted; the tagged commit is always checked fresh.
- **`CLAUDE.md`, "Tags, signing, releases"** now ends its tag sentence with "it may reuse stored passes, never
  for the tagged commit". To keep the file under its size limit, three wordings that carry no rule were
  shortened in the same change: the opening sentence about `docs/RULES.md`, the date in the heading "Autonomous
  work", and "one stage per session" in "Judgement" (it stays in "Always read").
- **When:** built only after 0.10.0 is released. Until then the sentence describes nothing that exists: the
  seventh check and `rel/0.10.0` are untouched, and 0.10.0 is tagged under the full check as before.

### Build notes prepared now (text only)

Stage name FC, after the 0.10.0 release and before or beside the waiting stages:

1. **Timing tests.** The ones seen failing under load: `health_counts_the_hourly_line_and_the_idle_exit`,
   `friction_reaches_the_event_log`, `session_survives_a_dead_client_and_reattaches_with_continuing_seq`, the IDE
   test noted in the TM record. Each gets a wait on the event with a long limit in place of a fixed time, and is
   then run 300 times in 14 parallel loops, as the process-end test was on 2026-12-16.
2. **The store.** A folder outside the repository (`$HAETTY_WORK/check-store`). One file per key; the key is the
   hash of: `code_of` (the tree without documents), `rustc -V`, `cargo -V`, `zig version`, the hash of
   `tools/check-range.sh`, `tools/known-gate-judge.sh` and `scripts/test-guard.sh`, the options (`--no-windows`,
   `--no-test`), and `hostname`. The file holds the failing steps and failed test names, the date and the commit.
   check-range writes it after a real run; a stored result with any failing step is ignored and the commit is
   run again; `--fresh COMMIT` (given by `candidate-check.sh` for the candidate) never reads the store.
3. **Re-judging.** The store keeps what failed, not the verdict, so `known_unlisted` judges a stored result
   against the list as it is now. A stored result that fails is run again first, so only passes are reused; a
   commit listed as known is therefore rebuilt each time, which is right for a flaky one.
4. **Self-test** `tools/test-check-range-store.sh` in the gate: a changed toolchain line, script hash or machine
   name is a miss; a stored fail is a miss; the candidate is never read from the store; a corrupt file is a miss.
5. **Rules and docs.** A RULES row for the store, `docs/code/tools.md`, `docs/SELF-HOSTING.md` (release steps),
   `docs/dev-commands.md` (where the store lives, how to clear it).
