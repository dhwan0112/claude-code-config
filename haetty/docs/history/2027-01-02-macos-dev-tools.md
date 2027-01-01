# The development tools on macOS: heavy slots and worktree claims (2027-01-02)

Branch `haetty/macos-dev-tools`, on `origin/main` `d2006c44` (0.14.0's candidate). Named in the macOS limits of
`haetty/macos-gui-2` (its record of 2027-01-01): macOS has no `flock` and its `grep` has no `-P`.

## What was wrong

- `tools/heavy.sh` found no `flock(1)` on macOS and, not being in Git Bash, printed "no flock here and no
  tools/heavy.ps1" and exited 2. The pre-commit and pre-push hooks run their cargo checks through it, so on a Mac they
  ran nothing; `--status` and `--hold` failed the same way.
- `tools/test-heavy.sh` found its log lines with `grep -P`, which BSD grep does not have.
- `tools/worktree-claim.sh` read a claim's age with `stat -c %Y`; on macOS that fails and the age fell back to now, so
  a claim was never reported stale.
- `tools/test-worktree-claim.sh` aged its claim with GNU `touch -d '3 hours ago'` and joined lines with `paste -sd,`
  without `-`, which BSD `paste` refuses.

## What changed

- `heavy.sh`: where `flock(1)` is missing and the system is Darwin with `perl` on `PATH`, a slot is taken with Perl's
  `flock` (`LOCK_EX | LOCK_NB`) on the shell's already open file descriptor. Elsewhere nothing changes: `flock(1)`
  first, then Git Bash's `heavy.ps1`, then one line and exit 2.
- `test-heavy.sh`: the log line is found with `awk` on its tab-separated fields.
- `worktree-claim.sh`: `stat -c %Y`, then `stat -f %m`, then now.
- `test-worktree-claim.sh`: `touch -d`, then BSD `touch -t` with `date -v-3H`; `paste -sd, -`.
- Docs: `docs/code/tools.md` (heavy slots), one sentence in `docs/pitfalls.md`.

## Choices made

- Perl, not a `mkdir` lock or a Rust helper: `/usr/bin/perl` ships with macOS, and a `flock(2)` on the inherited
  descriptor keeps every property `flock(1)` gave and the tests check: the command does not inherit the lock (it runs
  with `9>&-`), and a killed `heavy.sh` frees its slot at once because the kernel drops the lock with the last
  descriptor. A `mkdir` lock would need stale-PID detection, with PID reuse as a new failure.
- Perl is used on Darwin only. Git for Windows ships a Perl too, and the Windows slots are shared with WSL through
  `heavy.ps1`; a lock that only Git Bash sees would split them.
- `flock(1)` still comes first, so a Mac with util-linux's `flock` installed uses it.

## Verified (macOS 15.8.5, x86_64, bash 3.2.57, this worktree)

- `tools/heavy.sh --status` before the change: "no flock here and no tools/heavy.ps1 …", exit 2.
- `HAETTY_TEST_TMP=/tmp/haetty-test-mtools bash tools/test-heavy.sh`: 11 passed, 0 failed (two slots busy, a third
  waits 11 s and says so, a nested call, a leftover child holds no slot, `kill -9` frees the slot, `--hold`).
- `bash tools/test-worktree-claim.sh`: before, 55 passed and 3 failed (the two stale cases, the log line); after, 58
  passed, 0 failed.
- `bash tools/test-hooks.sh`: 80 passed, 0 failed; `bash tools/test-check-hook-deps.sh`: 14 passed, 0 failed.
- `tools/hooks/pre-commit` passed before this commit: comments 0 in 700 files, shellcheck 0.10.0 (the release binary,
  `HAETTY_SHELLCHECK`; not installed on this Mac) on the 4 staged scripts, protected areas. No Rust file is staged, so
  it ran no fmt or clippy.

## Not verified

- Linux: nothing was run there. The Linux path is `flock(1)` as before; the changed test lines (`awk -F '\t'`,
  `paste -sd, -`, `stat -c` first, `touch -d` first) are the POSIX or GNU forms that ran before.
- Git Bash on Windows: not run; its path does not reach the Perl branch (`uname -s` is not Darwin).
- arm64 Macs.
