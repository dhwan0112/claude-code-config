# A broken heavy-job run was read as a success (2027-01-01)

Branch `local/2027-01-01-heavy-rc`, on `main` `bedb93d2`. Scripts and documents only.

## What happened

At 03:33 the push of `bc5b8e08` to `windows/2026-12-31-load-tests` went up although 12 unit tests of `haetty-gui` had
failed in its pre-push hook. The Windows session that ran it was ending the run by PID, because the person's PC was
too busy, and ended the console before `git push`. The tests ran on without a console and the hook's inner command
failed. `tools/heavy.ps1` then broke too:

    try { & $c[0] ...; $rc = $LASTEXITCODE } finally { Exit-HaettyHeavy }
    exit $rc

PowerShell sets the console's title after a program ends. Without a console that is an error, it ends the `try` before
`$rc` is set, the script goes on after `finally`, and `exit` with an empty value is exit code 0. The hook took 0 for a
pass. The commit was not taken back (no force push); whether it passes is checked apart.

Every hook and every heavy job on Windows without WSL goes through that line. A command that cannot be started takes
the same way.

## What changed

- `tools/heavy.ps1`: `$rc = 1` before the `try`.
- `tools/test-worktree-claim.ps1`, the self-test of this door that `gate.ps1` runs: a run of a program that does not
  exist exits 1 and writes the `end` line of its slot, under Windows PowerShell 5.1 and PowerShell 7. Without the line:
  exit 0 under both. With it: 1.
- `tools/worktree-claim.ps1` (a second commit): `$global:LASTEXITCODE = 1` before it calls bash. A break read as a
  claim made, while no claim file was there and anybody got in. The test: exit 0 without the
  line, 1 with it, under both. The whole self-test with both changes: 54 passed, 0 failed.

## The same shape elsewhere (read, not run)

109 PowerShell scripts under `tools` and `scripts`, the hooks and `heavy.sh`.

- `tools/heavy.ps1`, `-Status` through WSL: `& wsl.exe ...; exit $LASTEXITCODE`. A break reads as "no slot in use".
  Not changed.
- Safe, because `$ErrorActionPreference = "Stop"` ends the script with 1: `gate.ps1`, `build.ps1`, `check-range.ps1`,
  and the PowerShell line in `hooks/cargo-checks.sh`.
- Safe, because an empty code is not 0 there or a verdict or TOTAL line is asked for too: `overnight-soak.ps1`,
  `windows-catchup.ps1`.
- `heavy.sh` and `hooks/pre-push.sh` read the code of the command they ran. On Windows without WSL that is
  `heavy.ps1`'s.
- A weaker relative: the end-to-end scripts that end with `exit (Get-HaettyFailed)` count failed checks. A line that
  breaks is not a failed check, so a check can be missing and the script still exits 0. That is a question of its own.

## Not verified

- The console case itself was not made again; the test breaks the same line in another way.
- Ctrl+C and a console window that is closed end the script before `exit $rc`, so this change does not touch them.
  Which exit code they give was not measured.

## To stop a push that is under way

End `git push` first, then the hook and what it started.
