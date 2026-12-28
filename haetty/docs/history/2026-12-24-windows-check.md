# 2026-12-24: main on Windows after G1, fetch, G2, TV0 and start-folder auto; quiet daemon scripts

Branch `windows/2026-12-24-wincheck` from `main` `728a741` (G1, GF, G2, TV0, start-folder `auto`, the check rules of
2026-12-24). The person's words of 2026-12-24, passed on by kramers' session: "나머지 작업들도 다 진행해 병렬로",
"한번에 하나씩 하지 말고 여러 기능 한번에 짜라고". Asked: build `main` on Windows and check it lightly while the PC is in
use (`HAETTY_E2E_QUIET=1`, few jobs, nobody asked to leave the PC), fix Windows problems on a new `windows/*`
branch, and move `daemon-crash.ps1` and `daemon-kill-shells.ps1` to the quiet desktop. No one-hour soak (the person,
2026-12-23). Done at the same time on other branches: the draft for waiting item 23 (`windows/2026-12-24-keychain`,
design/21) and a read-only check of items 26, 27 and 29 (below).

## Found and fixed

| Where | On Windows | Fix |
|---|---|---|
| `gitrepos.rs` `main_of` | the main repository found through a worktree's `commondir` was `std::fs::canonicalize`d, which gives `\\?\C:\...` on Windows; that path became the repository's `top` (its header, `t`'s new tab). `gitrepos::tests::real_repositories_their_worktree_and_a_folder_that_is_not_one` failed on it | the canonical path goes through `haetty_cc::winpath::plain_path` (the helper `mcp.rs` already uses); no change on Linux |
| `gitscreen.rs` test `a_worktree_is_added_at_the_computed_path_and_removed_after_a_confirmation` | the reserved line shows `/home/p/src\api-wt\g2-w` (`Path::join` writes `\`), the test looked for `api-wt/g2-w` | the test looks for the platform's separator; the path value compared after it was already right (paths compare by components) |
| `reftest::reference_frames` | the seven Git frames exist for Linux only | not fixed: frames are a protected area. Candidates written outside the repository; waiting item 34 |

## Quiet daemon scripts

`scripts/e2e/windows/quiet.ps1` (new) holds what `lib.ps1` had for the quiet desktop (`QuietDesk`, `Quiet-Line`,
`Quiet-Desktop`, `Start-Quiet`); `lib.ps1` dot-sources it. `daemon-crash.ps1` and `daemon-kill-shells.ps1` do not use
`lib.ps1` (their own counters, `count.ps1`), so they dot-source `quiet.ps1` alone and start their window with
`Start-Quiet` instead of `Start-Process`: always on the desktop `haetty-e2e-quiet-PID`, without the variable. Neither
sends keys or pointer input; both already found their daemon through `status --json` on a pipe of their own and stop
it by that PID. `tools/check-test-env.ps1` lists `quiet.ps1` among the files that need no guard of their own: it
starts only what its caller gives, and its three callers guard first.

## Checks (Windows PC, while it was in use; light)

| Check | Result |
|---|---|
| release build of `728a741` (`-p haetty-gui`, 2 jobs, below-normal priority) | ok, `haetty 0.12.1 (commit 728a741c8bde, protocol 32)` |
| `cargo test -p haetty-cc` | 132 passed, 0 failed |
| `cargo test -p haetty-daemon` | 86 passed, 0 failed |
| `cargo test -p haetty-gui` on `728a741` | 658 passed, 4 failed, 13 ignored: the two Git tests and the reftest above, and `dispatchstate::tests::two_writers_at_once_lose_nothing_and_a_stale_lock_is_broken` |
| that dispatch test alone | passed: it failed once under the load of the full run (`dispatchstate.rs` is unchanged since `c411d2e`, where the full run passed); not changed, noted here |
| the two Git tests alone after the fix | passed; `cargo test -p haetty-gui -- git`: 62 passed, 0 failed, 1 ignored |
| `cargo fmt --check`, `cargo clippy --all-targets -p haetty-gui` | clean |
| reftest with candidates (`HAETTY_UPDATE_REFERENCE=1`, `HAETTY_REFERENCE_DIR` outside the repository, a copy of the 71 Windows frames) | the 64 existing frames rewritten byte-identical; seven new Git frames |
| `daemon-crash.ps1` (quiet) | 4 passed, 0 failed |
| `daemon-kill-shells.ps1` (quiet) | 12 passed, 0 failed |
| `start-folder.ps1` (quiet, after the move to `quiet.ps1`) | 6 passed, 0 failed |
| `restore-cmd.ps1` with `HAETTY_E2E_QUIET=1` (after the move) | 15 passed, 0 failed |
| light gate on the working tree (`tools/gate.ps1 -NoTest`, 2 jobs) | `fail=2`: `check-test-env` found `quiet.ps1`, a Windows e2e file without a guard of its own (RULES #150), and its self-test reports the same checkout; every other step passed |
| after listing `quiet.ps1` in `$NoGuard` (`tools/check-test-env.ps1`) | `check-test-env` 72 files, 0 findings; its self-test 39 passed, 0 failed; `check-e2e-counters` 0 findings |
| light gate again, on the tree of both commits | `GATE fail=0` (565 s) |

Not run: the Windows scripts that send keys (the PC was in use; the person's rule of 2026-12-22); a Git screen window
script on Windows (only `scripts/e2e/git.sh` exists, for Linux); Linux (kramers'); the one-hour soak.

## Waiting items 26, 27 and 29 (read only)

Searched: `docs/history/`, HANDOFF, OPERATING, RULES, SELF-HOSTING, the commits since 2026-12-22. No decision of the
person on these items is missing from the documents; nothing was decided here.

| Item | Answered | Still open |
|---|---|---|
| 26 (1.0.0) | nothing | the list itself; rows 1.5, 4.1, 4.2, 4.5, 6.2 |
| 27 (faster candidate check) | T1, by rule 3 of 2026-12-24, already in `c.sh`, OPERATING and RULES | T2, T3, T4, T5; the `release.sh` refusal of a patch version whose protocol changed (RULES #177) |
| 29 (restart into a new protocol) | nothing | the 15 s recommendation or its alternatives; a daemon kept up only by `tailnet-listen` |

## Choices made

- The verbatim prefix is removed where the path is made (`main_of`), not where it is shown: `top` is also compared,
  sorted and handed to a new tab, and every other `top` comes from `git rev-parse` without the prefix.
- The daemon scripts are always quiet, not only under `HAETTY_E2E_QUIET=1`: they send no input, so the desktop in use
  gives them nothing, and a window there could only take the person's focus.
- The Windows Git frames are not committed: frames need the person's approval (CLAUDE.md, protected areas).

## The first tabs opened before the window had its size (found 2026-12-25 with MV1)

`scripts/e2e/windows/panes.ps1` on `windows/2026-12-25-mv1` found restored tabs resized twice at the start
(`history/2026-12-25-windows-mv1.md`). The same on this branch, without MV1, with one tab (a scratch probe: a quiet
start of `--cols 120 --rows 30 cmd.exe`, the GUI log read 5 s later):

| Build | Lines after `window: 1100x522 px asked for a 120x30 grid at scale 1` |
|---|---|
| `0673752` | `tab 1 … grid 120x30`, `resize 1424x714 px -> grid 156x41`, `resize session … to 156x41`, `resize 1100x522 px -> grid 120x30`, `resize session … to 120x30` |
| with the fix | `scale 1 known: opening tabs at a 120x30 grid`, `tab 1 … grid 120x30`, no resize |

The fix is the change of `windows/2026-12-25-mv1` `aa46cca` (`WindowSystem::opens_tabs_after_first_frame`: Windows
opens its first tabs after the first frame, as Wayland does since A7), applied here as well so it does not wait for
MV1; the two branches carry the same lines of `app.rs` and `config.rs`. Checked with it: the config tests 25 passed,
fmt and clippy clean; `daemon-crash.ps1` 4 passed, `daemon-kill-shells.ps1` 12 passed, `start-folder.ps1` 6 passed,
`restore-cmd.ps1` (quiet) 15 passed, 0 failed each. Light gate on this tree: `GATE fail=0` (536 s).

## The dispatch lock on Windows (found 2026-12-25; the test that failed once above)

`dispatchstate::tests::two_writers_at_once_lose_nothing_and_a_stale_lock_is_broken` failed once in the full run of
2026-12-24 and passed alone. Run 300 times while the light gate ran: 1 failure; three loops of 300 at once: 2, 1 and 2.
A build that printed the error (scratch only, never committed) showed the cause each time: creating `dispatch.lock`
with `create_new` while another writer deleted it returned `PermissionDenied` (raw error 5, "access denied"), not
`AlreadyExists`; `lock` treated every other error as final, so that `commit_at` returned false and its change was lost.
In use: two haetty processes (a window and `haetty hosts`, or two windows) writing `dispatch.json` at the same moment
could drop a mark or a pending task.

Fix: on Windows `PermissionDenied` counts as busy like `AlreadyExists` (`held_while_deleted`, with a unit test), so
the writer waits and tries again within `LOCK_TRIES`. Checked: the same three loops of 300 at once, 0, 0 and 0
failures; `cargo test -p haetty-gui -- dispatch` 44 passed, 0 failed; fmt and clippy clean. Light gate: `GATE fail=0` (532 s).

## Carried onto main after MW1 and TV2 (2026-12-27)

Branch `windows/2026-12-27-wincheck-r` from `main` `acd11a9` (protocol 34): `4155733`, `0fdaeb9`, `1781694` and `2bd3aff`
of `windows/2026-12-24-wincheck`, one commit each. The old branch is unchanged.

- Left out: `0673752`, the seven Windows Git frames the person approved on 2026-12-24. G4 and G5 changed the Git
  screen's key lines afterwards, so five of the seven (`git-list`, `git-log`, `git-changes`, `git-branches`,
  `git-narrow`) no longer match `main` (compared by another session on 2026-12-27, not repeated here). The person put
  recording the Windows Git frames off until FP is on `main`; new frames need a new approval.
- Left out: "waiting item 34" of this record, which `0fdaeb9` added and `0673752` removed. On `main` 34 is G5's item.
  `docs/waiting-for-person.md` is `main`'s; its item 36 asks when to merge this branch and is for the merge stage.
- `app.rs` was the only code conflict. MW1 moved `previous` into `tabsets::start`, so `main`'s `PendingStart` stays and
  only the condition below it becomes `ws.opens_tabs_after_first_frame()`. `start_tabs`, called from `start_pending`,
  still sets `windows.opened` and calls `geometry_changed`, and window geometry is not saved while the start is pending.
- The CHANGELOG entries had merged into the released 0.12.2 section without a conflict; they are now in the open 0.13.0
  section.

Checked on the Windows PC while it was in use (2 jobs, below-normal priority, a heavy slot):

| Check | Result |
|---|---|
| `cargo fmt --check`, `cargo clippy -p haetty-gui --all-targets -D warnings` | clean |
| `cargo test -p haetty-gui --bin haetty` | 891 passed, 1 failed, 12 ignored; `real_repositories_…`, `a_worktree_is_added_…` and `two_writers_at_once_…` pass |
| the one failure, `reftest::reference_frames` | 27 frames have no Windows file (12 `git-*`, 12 `panes-*`, `remote-tab-view`, `remote-tab-view-hint`, `fleet-tailnet`); the 70 that have one are identical |
| `daemon-crash.ps1`, `start-folder.ps1` (quiet, release build) | 4 and 6 passed, 0 failed |
| `daemon-kill-shells.ps1`, `restore-cmd.ps1` (quiet, release build) | 12 and 15 passed, 0 failed |

The first run of the last two had no `haetty-headless.exe` beside `haetty.exe`: `daemon-kill-shells.ps1` refused to
start and `restore-cmd.ps1` failed 3 of 15, because without the claude proxy the daemon learns no conversation id. Build
both programs before these scripts.

Not run: Linux, the scripts that send keys, several windows at once with this start, the whole gate.
