# What the stages left as a proposal, and what the person's checks no longer need (2026-12-18)

Stage P9's two items of PQ ([STAGES.md](../STAGES.md), "Added in PQ (2026-11-21)"): gather the "left as a proposal"
items into one table, and remove from the person's checks what automatic tests already replace. `main` at `b7f7e30`.

## How this was made, and its limits

- Found by `grep` over `docs/history/`, `docs/design/` and `docs/waiting-for-person.md` for "proposal", "proposed",
  "propose only", "left as", "not built", "for the person", then every hit read in context. A record that has no hit
  but says the same in other words may be missing: the list is not proved complete.
- Each item was checked against the code, `docs/CHANGELOG.md`, `docs/RULES.md`, `docs/pitfalls.md` and later records
  with `grep` and a read of the place named. An item found built, decided or dropped is in "Closed since" below, not in
  the table.
- Nothing was built, run or compiled for this list. "unclear: …" marks an item whose state could not be told from
  the text and the greps.
- Not in the table: what `docs/waiting-for-person.md` already asks as a question (items 2, 3, 6, 10 when this was made), unless a record
  also wrote it as a proposal (items 4, 5, 8, 9 are in; all four are answered since, see "Closed since"). The Windows PC's own work list (PW in HANDOFF,
  [2026-12-17-windows-left.md](2026-12-17-windows-left.md) A and B) is work to do, not a proposal.
- Size: small = one file or a few lines and a test; a stage = one session; several stages = more.
- "Protected area" follows CLAUDE.md's list (outer design §2, hook output, role and permission checks, the
  permission-prompt path, the settings haetty injects) plus the person's own settings and `tools/known-gate-failures`.

## The table

Sorted by recommendation (build, decide first, drop), then by the source record's date.

| Source record | Proposal | Rough size | Recommendation | Protected area? |
|---|---|---|---|---|
| [../STAGES.md](../STAGES.md) (P9), [2026-12-19-decisions.md](2026-12-19-decisions.md) 5, [2026-11-19-p2b.md](2026-11-19-p2b.md) (C11) | `haetty merge TASK`: the pure plan is written; the command is not wired and has no setting that names the gate (recommended `merge-gate = COMMAND`) | small: `coord.rs`, a setting, a test, README | build: `merge-gate = COMMAND` decided 2026-12-19, in its own commit | no |
| [2026-12-17-windows-left.md](2026-12-17-windows-left.md) (C 9), [2026-12-19-decisions.md](2026-12-19-decisions.md) 9 | A notification when the window is unfocused on Windows: (a) a tray balloon, (b) a WinRT toast, (c) the flash only | small for (a), a stage for (b) | build: (a) decided 2026-12-19; later on a `windows/*` branch, a line of [2026-12-17-windows-left.md](2026-12-17-windows-left.md) section A | (b): yes, `tools/install-stable.ps1` |
| [2026-12-04-pw3.md](2026-12-04-pw3.md) (also [2026-12-17-windows-left.md](2026-12-17-windows-left.md) C 13) | `integration off` on Windows (the line "a claude runs under this tab's shell"), by a Toolhelp snapshot on a worker thread | a stage: `haetty-gui`, `haetty-pty`, DESIGN wording, a Windows frame | build: decided 2026-12-19, as proposed ([2026-12-19-decisions.md](2026-12-19-decisions.md), 8 / C 13); a line of [2026-12-17-windows-left.md](2026-12-17-windows-left.md) section A | no |
| [2026-11-17-ph-harness.md](2026-11-17-ph-harness.md) | The advisor tool's tokens (a server-side tool, only in the main transcript): haetty would read the transcript for it | small to a stage: `haetty-cc` transcript reading, the sidebar's tokens | decide first: is the advisor's cost wanted in the sidebar | no |
| [2026-11-17-ph-harness.md](2026-11-17-ph-harness.md) | `decorations = auto` on Xfce picks `native`; `integrated` there would change the default look (xfwm4 does not read the dark-bar property) | small: the `auto` rule, DESIGN §3.12 text, reference frames | decide first: the person's look choice | yes: DESIGN §2 |
| [2026-11-27-pk.md](2026-11-27-pk.md) | Preload the `no-comments` skill into the workers that may write (`worker-fast`, `worker-deep`). `~/.claude/agents/worker-fast.md` lists `verify` and `lammpkeeper` only. unclear: NC (2026-12-16) made code comments a hook-checked rule, which may make it moot | small: the person's agent files (outside the repository) | decide first: the person's config; show the change, then edit | yes: the person's settings |
| [2026-11-27-pk.md](2026-11-27-pk.md) | Shorten the prose of rules that have an enforcement, leaving the RULES table to say how each is held ("a proposal for the next tidy-up (P9)") | a stage: CLAUDE.md, HANDOFF, OPERATING, dev-commands; the size limits in `check-docs.py` | decide first: unclear whether any text is still too long; measure the files' sizes first | no |
| [2026-12-01-pl.md](2026-12-01-pl.md) (L4) | Hunk comments in the diff overlay: send a comment to Claude and keep it as a correction (a lesson) | a stage: the diff overlay, the send path, lessons | decide first: needs a design; the send path is §8.4's boundary | yes: DESIGN §2 and the send path |
| [2026-12-01-pl.md](2026-12-01-pl.md) | One more real run (approved by the person) to show a real worker's report turning a lesson group encoded (`worker-command = claude`) | small: 1–2 real runs, a record | decide first: the person allows the runs; unclear whether a later real run already showed it (not found) | no |
| [2026-12-01-pl.md](2026-12-01-pl.md) and [2026-12-05-pa.md](2026-12-05-pa.md) (Proposals (b) 6) | The repository's `.claude/settings.json` denies `gh release create/upload/delete/edit` and edits under `~/.local/opt/haetty` (RULES #18, #20; the memory rule of 2026-11-22). The file has three `Read` denies only | small: `.claude/settings.json` | decide first: it changes what every session here may run | yes: permission rules |
| [2026-12-03-p5.md](2026-12-03-p5.md) | An HTTPS bridge for tools that take only an HTTPS URL; CONNECT.md says what it would need ("not built yet") | a stage or more: a new listener, TLS, tokens | decide first: Rakazo's stdio-over-ssh route works, so only a tool with no ssh needs it | yes: a network listener, role checks |
| [2026-12-05-pw4.md](2026-12-05-pw4.md) | Behind the install's junction a running haetty names the junction path for itself: a second function for "the file this process runs"; the hook commands then follow the new version against the old daemon (also in HANDOFF, P9) | small: `product::exe_path` users, the hook commands | decide first: the hook commands are protected | yes: hook output / injected settings |
| [2026-12-05-pa.md](2026-12-05-pa.md) (Proposals (b) 1) | check-range: a commit that changes `tests/reference/`, `haetty-cc/src/report.rs` or `Daemon::message`/`Daemon::input` must say "protected area, approved" or "DESIGN §2 change, approved" (RULES #23, #31, #32) | small: `tools/check-range.sh` | decide first: it touches the protected-area rules, and file-level matching of `Daemon::message` bodies needs a rule for what counts | yes: the rules of the protected areas |
| [2026-12-06-pw5.md](2026-12-06-pw5.md) | Whether to add `tools/known-gate-failures` lines for the 34 Linux commits of PW5's merge (and the five lines of lane i in the record). Every later check-range over that range reports them as FAIL | small: one file | decide first: each line needs the person's approval | yes: `known-gate-failures` |
| [2026-12-06-pw5.md](2026-12-06-pw5.md) (D11) | A README line on `program-status` under Windows' own console host: the records pass, the probe's answer never reaches the program (text in the record) | small: README | decide first: the record says the person decides the wording | no |
| [2026-12-06-pw5-reports.md](2026-12-06-pw5-reports.md) (item 4), [2026-12-04-pw3.md](2026-12-04-pw3.md) (8) | On Windows, with `HOME` and `USERPROFILE` both set and different, `.claude` and the `~/.ssh/config` `Include` are read under `HOME`; Claude Code's own choice was not verified | small to a stage: `hosts.rs`, session browser | decide first: unclear: needs a real Windows profile with `HOME` ≠ `USERPROFILE` (PW "Real devices") | no |
| [../design/15-delegation.md](../design/15-delegation.md) (D2) | The delegate role: a connection type, `haetty mcp --delegate NAME` with `send_text`, the bypass refusal, marks (decided 2026-12-05: after D1 the person decides again) | a stage: protocol, daemon role checks, sidebar, DESIGN §2 | decide first: after using D1 | yes: role checks, DESIGN §2 |
| [../design/14-remote-daemon.md](../design/14-remote-daemon.md) (J1–J5) | Compute jobs on remote machines (decision 15: not now; "D2 and the J stages are not in the order") | several stages | decide first: the person puts them in the order, or not | unclear: not read in full |
| [2026-11-20-p3c.md](2026-11-20-p3c.md) | The editor server's remaining parts: `openFile`, selections, `at_mentioned`, diagnostics, editing a proposal before accepting, several waiting proposals, server pings. Nothing in CHANGELOG or README names them as built | a stage each at most: `haetty-cc/src/ide.rs`, the overlay | drop until asked: the first use (`a`/`d`) is what the person wanted | yes: the permission-prompt path (the proposal answers) |
| [2026-11-21-px.md](2026-11-21-px.md) | A faster copy of a 16 MiB selection (18 s today: libghostty's per-cell reads); a faster formatter | a stage: the engine's copy path | drop: "not needed for daily use" | no |
| [2026-12-03-pw3-merge.md](2026-12-03-pw3-merge.md) | The Windows reference test takes "named in PW's list" as owed (printed, not compared) instead of failing | small: the Windows reftest | drop: it weakens the Windows gate for those scenes | no |

Count: 21 rows (3 build, 15 decide first, 3 drop). On 2026-12-19 the person answered "전부 권고대로" ([2026-12-19-decisions.md](2026-12-19-decisions.md)): five rows became build (the Tailscale line, the auto-mode deny check, `merge-gate`, the tray balloon, `integration off`), and the seven Windows choices row moved to "Closed since" (before: 24 rows, 0 build, 21 decide first, 3 drop). The auto-mode deny check was then done and closed.

## Closed since (an item the stages proposed, now built, decided or dropped)

| Proposal | Where it was closed |
|---|---|
| PM P1·P2: an opt-in zsh hook that re-prepends the proxy folder; `haetty` in the proxy folder (also P2b "Left") | PI (2026-11-20), the shell integration: [2026-11-20-pi.md](2026-11-20-pi.md); `tests/shell.rs` `zsh_keeps_the_proxy_first_after_the_person_s_startup_files` |
| PM P8·P15·C2·C4: `haetty task new`, `haetty wait worker`, `haetty workers`, observable workers | P2b (2026-11-19): [2026-11-19-p2b.md](2026-11-19-p2b.md) |
| PM P14: a worker whose gate runs in the background | P2b, the `◌ background` state |
| PM P19: a queued message to a busy worker | stage PT replaced the proposal ([STAGES.md](../STAGES.md), "Changed by the person (2026-11-21)"): [2026-11-30-pt.md](2026-11-30-pt.md) |
| PM C14: a focus key for the docked sidebar | PI, Ctrl+Shift+E (`scripts/e2e/sidebar.sh`) |
| PM: sidebar paths matched by suffix | "both use full paths now (PI)", CHANGELOG |
| PT: the hand-over's summary opened from the sidebar; `haetty send --wait` | PL (2026-12-01): NORTH-STAR row 3 and [2026-12-01-pl.md](2026-12-01-pl.md) |
| PL, PW-merge: `is_claude` knows `…/claude/versions/X.Y.Z` | P4 (2026-12-02): [2026-12-02-p4.md](2026-12-02-p4.md) |
| PL: a dry mode for the real-run pitfalls (the trust question, the versioned path) | PW merge: `real_claude_trust`, `real_claude_path`, `scripts/e2e/real-claude-check.sh` ([2026-12-02-pw-merge.md](2026-12-02-pw-merge.md)); the "one more real run" is still in the table |
| PW proposals 1, 2, 5 (Git Bash integration, `claude.exe` in the proxy folder, the console reattach) | approved and built in the same record: [2026-12-02-pw.md](2026-12-02-pw.md) |
| PW proposals 3, 4 (old branches and scheduled tasks of the WSL days) | no longer in HANDOFF or the work list; the WSL checkout is gone (not re-verified branch by branch) |
| PW2: the claude proxy's merged settings file gets a user-only access list; the daemon's `write_private` | `crates/haetty-cc/src/proxy.rs` (`write_private` uses `owner_only` on Windows) and `crates/haetty-daemon/src/lib.rs` (`owner_only` after the write); CHANGELOG, "private files use the shared `owner_only`" |
| PW2: a visible sign when a tab runs in Windows' own console host | PW3 (protocol 24, the `†` mark): [2026-12-04-pw3.md](2026-12-04-pw3.md) |
| PW2·PW-merge W9: a release server for the update tests on Windows (native-tls) | the Windows PC chose rustls: [2026-12-03-pw2-merge.md](2026-12-03-pw2-merge.md) item 5 |
| PW3 merge: `ObserverClient` hides hidden tabs (option a) | "before P6" (2026-12-03), NORTH-STAR row 4; `tests/observe.rs` `an_observer_sees_a_hidden_session_only_as_its_id` |
| PW3: a check that a new reference scene has its Windows frame | RULES #142: `reftest::every_scene_has_a_windows_frame_or_a_line_in_pw` |
| PW4·windows-install: the pre-commit hook waits for ever in Git Bash (`flock`) | `043163c`, `docs/pitfalls.md` ("Git Bash has no `flock`"), merged 2026-12-18 |
| R2: the soak rule on libghostty's sawtooth (a question) | T1·P-R1: the soak judges `scrollback_full` by a band on libghostty (CHANGELOG, 2026-12-06) |
| the `.wslconfig` memory proposal (`memory=8GB`) | dropped by circumstance: the Windows PC builds without WSL since PW (2026-12-02); not re-verified on that PC |
| design/15 item 7: which tool-use is allowed to other tools | decided 2026-12-05: (c) first; D1 built 2026-12-17 ([2026-12-16-d1.md](2026-12-16-d1.md)) |
| design/14 item 29: the build for an older glibc | decided 2026-12-13, built in B29 ([2026-12-13-b29.md](2026-12-13-b29.md)) |
| PW5 W1: one helper per worktree (RULES #21's row; OPERATING's "Helpers" item 7) | this commit: RULES #21 and OPERATING; the tool `tools/worktree-claim.sh` was built in W1 ([2026-12-06-pw5.md](2026-12-06-pw5.md)) |
| PW5 H2: RULES #150's Windows part (`tools\check-test-env.ps1`, gate step "test environments") | this commit: RULES #150's row; the check and its gate step were built in H2 ([2026-12-06-pw5.md](2026-12-06-pw5.md)) |
| PW5 E15: a killed `Git\cmd\git.exe` leaves `mingw64\bin\git.exe` running with the pipes open | this commit: `docs/pitfalls.md`, the last Windows line |
| [2026-12-05-pw4.md](2026-12-05-pw4.md) (item 12): The test guard counts a hard link once, by file id, not at full size (20 GB reported for 3 GB) | `37be45f` (the Windows guard counts by file id; Linux's `du` always did) and this commit: the Linux self-test has the hard-link and copy cases, no change to the guard |
| [2026-12-05-pa.md](2026-12-05-pa.md) (Proposals (b) 3): A gate grep for `jq`, `flock` or a cache file path in `crates/haetty-cc/src/` (RULES #12) | this commit: `tools/check-hook-deps.sh` and its self-test; no earlier stage covered `flock` for the crate (`docs/pitfalls.md` names it for `tools/heavy.sh` only) |
| [2026-12-06-pw5.md](2026-12-06-pw5.md) (A2): Lines for `scripts/gate.sh`: the self-tests of `check-test-portability` and `check-frames`, and the step "reference scenes have their frames on both sides". `gate.sh` runs neither self-test; `tools/gate.ps1` runs `check-frames`. unclear: RULES #142 is held by a `cargo test`, so the frames step may be meant for Windows only | this commit: the two self-tests are in `scripts/gate.sh`'s self-test loop; no frames step on Linux, because the cargo test of RULES #142 is that step and `tools/gate.ps1` already runs `tools/check-frames.sh` (the test is Unix only) |
| [2026-12-05-pa.md](2026-12-05-pa.md) (Proposals (b) 2): `tools/release.sh` refuses a CHANGELOG section without a "Windows:" line (RULES #46) | this commit: the refusal in `tools/release.sh`, read from the commit before any build, and `tools/test-release.sh` |
| [2026-12-05-pa.md](2026-12-05-pa.md) (Proposals (b) 5): For issue stages: `Fixes #N` in the message and the `(#N)` CHANGELOG line (RULES #119, #120) | this commit: `tools/stage/msg-check.sh` checks `Fixes #N` and `(#N)` on a branch `haetty/issue-N` (the name `stage.sh start issue-N` makes; OPERATING "An issue", RULES #116); `tools/test-msg-check.sh` has the cases |
| [2026-12-05-pa.md](2026-12-05-pa.md) (Proposals (b) 4): An added-lines check for Hangul outside test fixtures and `docs/history/` (RULES #42) | measured 2026-12-19 and not built: every Hangul line added outside `docs/history/` in the last two release ranges was legitimate (see "The Hangul check, measured" below) |
| PL: the person's-edit signal ignores a change of only trailing whitespace (format-on-save) | this commit: `crates/haetty-cc/src/correct.rs` `a_format_on_save_is_not_a_person_edit` |
| PW5 reports item 3: `haetty --version` prints the protocol | this commit: `version_line()` in `crates/haetty-gui/src/main.rs` (`, protocol N` before the instance); `status` was read: it prints the pid and sessions (and the protocols only when they differ), so it is unchanged |
| Stage FC, adopted 2026-12-16: steady timing tests, a store of each commit's check-range result, a known-list change re-judges the store | built: `bb9fcb0`, `25ccc2d` (the candidate's own list, the store, 2026-12-18) and `da3ab04`, `0e521cc` (F, the timing tests, 2026-12-19); C (pauli per merge) waits for one release with the store ([2026-12-18-fc.md](2026-12-18-fc.md), [2026-12-18-f-timing-tests.md](2026-12-18-f-timing-tests.md)) |
| [2026-12-17-windows-left.md](2026-12-17-windows-left.md) (C 6–12) | Seven Windows choices: PowerShell/cmd shell integration, Windows as a `remote install` target, the integrated look, copy-on-select, `remote check`'s questions, a POSIX sshd host, F1 and the inheritance race | decided 2026-12-19, "전부 권고대로": the recommended choices ([2026-12-19-decisions.md](2026-12-19-decisions.md), 8); each build is a line of section A there, each "document" is in README or CHANGELOG |
| [2026-12-06-pw5.md](2026-12-06-pw5.md) (D10): Tailscale's screen after a refused change names nothing the person can do; read the CLI's error and say `tailscale: in use by another account` | this commit: a DESIGN §2 change, approved by the person on 2026-12-19 ("전부 권고대로"), one line for one case: `tailnet::in_use`, `hosts::run_within`, `status_from`, the test `a_service_used_by_another_account_says_so_and_a_stopped_one_still_says_not_running` ([2026-12-19-tailscale-in-use.md](2026-12-19-tailscale-in-use.md)); the text after a refused change is not approved and not built |
| P9: the auto-mode deny path (K1's open item), looked at with a real Claude Code | done 2026-12-19 in two runs: a denial is `PreToolUse`, `PermissionDenied`, `Stop` with no dialog and no `PermissionRequest`; haetty marks and holds nothing; no rule changes ([2026-12-19-auto-mode-deny.md](2026-12-19-auto-mode-deny.md)) |

Count: 36 rows closed.

### The Hangul check, measured (2026-12-19)

RULES #42 (code, comments, docs and commit messages in English) has no check. The proposal was an added-lines check for
Hangul outside test fixtures and `docs/history/`, built only if few false positives and a clear exception list. Measured
read-only, with `git log -p --no-merges haetty-v0.10.0..2e324b6 -- haetty` and `grep -P` on the added lines for
U+AC00 to U+D7A3, U+1100 to U+11FF and U+3130 to U+318F (the same on `haetty-v0.9.0..haetty-v0.10.0` and
`haetty-v0.8.0..haetty-v0.9.0`):

| range | commits (no merges) | added lines | with Hangul | in `docs/history/` | elsewhere |
|---|---|---|---|---|---|
| 0.10.0..`2e324b6` | 109 | 18216 | 18 | 14 | 4 |
| 0.9.0..0.10.0 | 183 | 31113 | 110 | 86 | 24 |
| 0.8.0..0.9.0 | 17 | 6959 | 133 | 133 | 0 |

- The four of the newest range: two strings in `#[cfg(test)]` code of `crates/haetty-gui/src/` (`tasks.rs`, `mcptask.rs`:
  text that must pass through whole) and two verbatim quotes of the person's words in `docs/waiting-for-person.md` and
  `assets/icon/README.md`. The 24 of the middle range: tests with Hangul names and text (`gitview_cases.rs` 8,
  `remote.rs` 4, `paths.rs` 2, `query_paths.rs` 1), Hangul typed or expected by the Windows e2e scripts (`ssh.ps1` 5,
  `proxy-tab.ps1` 1), glyph and width examples in `docs/code/haetty-gui.md` (2), one quote of the person in a design
  file. None is a violation of #42: 0 of 28 outside `docs/history/`.
- The commit messages of the newest range have 11 lines with Hangul, all quotes of the person's replies.
- Why not built: the product is about Hangul (width, IME, rename, paths), so its tests carry Hangul in `src/` files as
  well as `tests/` (at `2e324b6` 70 text files outside `docs/history/`, `docs/look/` and `assets/` hold some, 45 of them Rust files under `crates/`, 17 in `crates/haetty-gui/src/`): a path list cannot tell a
  test module from product code, and a list wide enough to pass them (`crates/**`, `scripts/e2e/**`, `docs/history/`,
  quotes in `waiting-for-person.md`, READMEs, design files) leaves nothing to catch that `tools/check-comments.sh`
  (no comments, the usual place of a Korean remark) does not. Running it by `#[cfg(test)]` or by quote marks needs a
  parser, which is a tool bigger than the rule. Not built; the row is closed as measured.

## The person's checks that automatic tests replace

Today's list is [../person-checks.md](../person-checks.md) (HANDOFF's old section 6.1 moved there in PA; HANDOFF
points to it from CLAUDE.md). It has 36 numbered items plus the R8 notes. Most items state a look, a real keyboard or
a real account, which no test shows. Two items are fully replaced and are removed from the file in the same change.

### Removed

- **28. Daemon crash with real Claude Code tabs** (stage S4): end the dev daemon by its PID; the window stays with the
  hint; no program of those tabs is left; start again and both conversations resume.
  - Replaced on Linux by `scripts/e2e/daemon-crash.sh` (in `run-all.sh`): `kill -KILL` of the daemon; "the window
    stays after the daemon died", "logged: the daemon is gone", "tab set last unchanged", "no orphan programs",
    "the hint stays after 4 s", "restart: the requested tab and both restored", "the conversation resumed
    (--resume …)". Also `crates/haetty-gui/tests/daemoncrash.rs` `a_killed_daemon_is_noticed_and_leaves_no_orphans`
    and `scripts/e2e/daemon-kill-shells.sh` (shell tabs).
  - Replaced on Windows by `scripts/e2e/windows/daemon-crash.ps1`, `scripts/e2e/windows/daemon-kill-shells.ps1` and
    `crates/haetty-gui/tests/daemonkill.rs` (a job object per session, PW3).
  - What the tests do not show: the stand-in claude is `sleep 600` under a script, not a real Claude Code with its
    `node` children (same process-tree path). The item had passed on kramers 2026-11-09 with a real account.
- **31. Observing a tab** (V3): the palette's "Observing: allow or stop for this tab"; the dim `◦` after the tab's
  number; `haetty screen --json ID` shows that tab and refuses another; `haetty events --follow` prints its events and
  never what you type.
  - `crates/haetty-gui/src/ui.rs` `observable_tab_has_one_dim_mark` (the `◦` after the number, once, dim, also on the
    active tab); `crates/haetty-gui/tests/observe.rs` `observe_only_interface` (a hidden tab's `screen` is refused,
    an observable one is read, `events` and `events --follow` with a cursor) and
    `an_observer_sees_a_hidden_session_only_as_its_id`; `scripts/e2e/fleet.sh` runs the palette entry
    (`pal "Observing: allow"`). The `◦` is a cell test, so it holds on Windows too.
  - What the tests do not show: that "never what you type" holds against a real typist (`observe.rs` checks the
    event kinds with a fake program). Passed on kramers 2026-11-09 ("not run" on Windows).

### Partly covered, left in the file

| Item | Covered by | Not covered |
|---|---|---|
| 2. Migration from ccterm | `crates/haetty-gui/tests/migrate.rs` `old_settings_are_copied_and_an_old_daemon_is_left_alone`: config and tab sets copied, originals stay, the log lines "copied from ccterm" and "daemon of the old name (ccterm) is running" | the palette's "Open the previous run's tabs" offering the old tabs; the hint as the window shows it (the test reads the log) |
| 12. Attention marks | `crates/haetty-gui/tests/permission.rs` `permission_request_is_in_the_daemon_before_the_hook_exits`, `turn_end_releases_the_hold_and_a_mouse_press_answers` | the red `?` *before the dialog appears* on a real Claude Code (timing of the real dialog) |
| 26. Tab features with a real Claude Code | `scripts/e2e/tabs.sh` (a fake claude): `repo:branch` naming and follow, session name wins, Ctrl+Shift+R rename (Hangul typed by `xdotool`), reopen with `--resume`, no double resume, detach and attach, the diff views | the IME path (fcitx5/ibus), a real Claude Code naming a session |
| 29. Windows GUI end-to-end runs | `scripts/e2e/windows/tabs.ps1`, `orchestrator.ps1` are the tests; the item is to run them on an idle desktop | running them (PW5's record says they ran; the item's text says "not run") |
| 36. Shell integration and the sidebar's keyboard | `tests/shell.rs` `zsh_keeps_the_proxy_first_after_the_person_s_startup_files`, `bash_keeps_the_proxy_first_and_the_exit_status`; `scripts/e2e/sidebar.sh` ("Ctrl+Shift+E: typed text did not reach the program", "Esc: the terminal has the keyboard again") | the person's own `.zshrc` and prompt |
| 37. haetty as the editor | `tests/ide.rs`, `scripts/e2e/ide.sh` (a fake client) and one real Claude Code 2.1.329 run (P3c record) | the person's real use |

### Not looked at

Items 1, 3–11, 13–17, 24, 25, 27, 30, 32–35, 38, 39 were not compared with tests in this pass. Item 3 (the old
variable names): `grep -rn CCTERM_ crates` finds only `CCTERM_CONFIG_DIR` in a test of `config.rs`, so unclear whether
`CCTERM_LOG` is still read; the item stays.

## Not verified

- No command was run for the table's code claims beyond `grep` and reading; nothing was built or tested.
- Whether every proposal in the hundred records is in the table: the grep keys above only.
- The three tests named for item 31 and 28 were read, not run.
- Rows marked "unclear" and J1–J5's protected-area column.
