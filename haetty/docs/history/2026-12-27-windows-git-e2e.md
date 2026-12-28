# 2026-12-27: the Git screen on Windows, end to end

Branch `windows/2026-12-27-git-r`, on `windows/2026-12-27-wincheck-r` (`main` `acd11a9` and the four fixes of
`windows/2026-12-24-wincheck`, among them the `\\?\` prefix of a repository found through a worktree). It carries what
`windows/2026-12-27-git` (`4034621`, from `main` `bec3449`) held beyond those, without the seven Git frames. PW's line
"G1–G5: `git.sh`'s twin". Done while the PC was in use; no key or pointer input went to the desktop in use.

## What is new

| What | Why |
|---|---|
| `scripts/e2e/windows/git.ps1` | the twin of `git.sh` (G1 to G4) |
| `quiet.ps1`: `Quiet-Chord`, `Quiet-Type` | until now only scripts without keys ran on the quiet desktop. `SendInput` reaches only the desktop in use, so the keys are posted to the script's own window from a thread on its desktop |
| `git.ps1` runs its five parts at the same time | one after the other it took 566 s |
| `tests/remote_git.rs`: the pipe name holds the test's folder name | on Windows its three tests used one name, `rg-there-PID`; run at the same time, the bridge could reach another test's daemon, which lists no such repository ("left: []") |
| `dispatchrun.rs` test of a hanging runner starts `ping` on Windows and `sleep` elsewhere | it started `sh`, which Windows need not have on PATH ("program not found") |

## What git.ps1 found out about itself

- A hunk of a file with CRLF line ends is refused by design (`gitpatch::refusal`: "stage the whole file: Space"). The
  first version expected it to be staged and failed 12 checks, all from there on. It now checks the refusal and that
  the index stays as it was, then stages a hunk of an LF file.
- The first parallel run was invalid: the parts inherited the parent's `HAETTY_RUN` and changed the same repositories.
  Each part has a test folder of its own now.
- The script did not exit with its count, so a part with two failed checks read as passed. It does now.

## Reference frames

None here. The seven Windows Git frames the person approved on 2026-12-24 stay on `windows/2026-12-27-git`: five are
older than the keys `main` has added to the header line, and all twelve are to be recorded at once after `haetty/fp` is
in `main` (the person, 2026-12-27). Until then `reftest::reference_frames` fails on Windows for the missing frames, as
on `main`.

## Checks (Windows PC in use, two heavy slots shared with other sessions)

| Check | Result |
|---|---|
| `git.ps1` on a release build of `4034621`, five parts at the same time | 5 parts passed, 0 failed, 63 s |
| the same tip, `cargo test -p haetty-gui`, without the gate's clean environment | every test but five passed; `tests/remote_git.rs` 3 passed, the hanging-runner test passed |
| of the five, three `gitops` tests | passed in the gate's environment (`test-guard.ps1`); outside it git read this PC's `core.autocrlf=true` |
| of the five, `tests/wait.rs` `a_turn_end_and_a_permission_ask_end_the_event_waits` | passed once `haetty-headless.exe` was built beside haetty.exe; without it a cmd tab has no Claude Code integration |
| of the five, `reftest::reference_frames` | fails: the frames above, and MV1's |
| the same tip, `cargo test -p haetty-daemon -p haetty-cc` | 0 failed |
| `check-docs`, `check-test-env`, `check-e2e-counters`, `check-waits`, `check-frames` | 0 findings |
| this branch's code (the merge of `4034621` and `acd11a9`, the same files outside `docs/` and the frames): `haetty-gui`'s unit tests in the gate's environment | 891 passed, 12 ignored, 1 failed (`reftest::reference_frames`); `remote_git` 3 passed, `wait` 4 passed |
| the same code, `git.ps1` on a debug build | 5 parts, 125 checks, 0 failed |

Not done: `git-remote.sh`'s twin (G5, over the test sshd), and the whole gate on this branch.
