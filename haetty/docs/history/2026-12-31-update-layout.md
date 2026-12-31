# 2026-12-31: switching and removing version folders (item 139)

Found by reading `layout.rs` and `flow.rs` for the eighth batch. Both files are the same as in 0.13.0. Branch
`windows/2026-12-31-update-layout`, on `main` `1732a6e9`; the person approved its push on 2026-12-31 (item 139).

## Causes

1. **Windows, `activate`.** A junction cannot be replaced in one step. The old code removed `current` and then renamed
   `current.new.PID` to `current`, once. A refused rename (a virus scanner, the search indexer) left no `current` at all
   and `current.new.PID` behind; the next try of the same window failed on that leftover.
2. **`prune` removed versions that were still running.** `remove_version` deleted the files in place. On Linux the
   folder went away under the running daemon. On Windows the deletion stopped at the running program; see the order
   below.
3. **`prune` did not know the rollback target of `pending`.** `install` writes the installing version into `pending` as
   `previous`, but gave `prune` only the version that was active before. The two differ when another window has already
   installed something newer. The version a failed start goes back to could then be removed by the same install.

## What changed

- `switch_junction`: `current` is renamed to `current.old.PID` and put back when the new junction cannot take its place.
  Each rename is tried again for up to 2 s, as `put_version` already did. Leftovers of the same process are removed first.
- `remove_version` asks `in_use` first and renames the folder to `.<name>.removed` before it deletes. `prune` deletes such
  leftovers at its next call. A version that is in use stays, with a line in the log.
- `prune` takes a list of names to keep; `install` gives it both. `haetty install-layout prune`, which no script calls,
  now reads `pending` and gives it `previous` (found by the independent reader).
- `update.ps1` has two more cases: a switch whose first rename is refused and that is tried again, and a clean-up with
  versions to remove, one of them running.

## Order of deletion on Windows, measured

A copy of the system's `cmd.exe` stands in a version folder as `haetty.exe` and runs while the old `prune` tries to remove
the version. Left afterwards: `INSTALLED`, `LICENSE`, `haetty.exe`. Gone: `haetty-headless.exe`. What
follows is by reading the code: with `INSTALLED` in it the half folder still counted as a version, could be a rollback
target, and `install` would have taken it as already there.

## Checked on Windows

- The six new tests on the code before the fixes: all six fail, each for its own reason (no `current` left; os error 32 on
  the first rename; os error 183 on the leftover; the folder above; a leftover not deleted; "version 0.3.2-… is not
  installed" at the rollback). The 26 others pass.
- With the fixes: `haetty-update` 26 unit and 6 integration tests pass. Clippy of `haetty-update` and `haetty-gui`, all
  targets, warnings as errors: clean.
- The whole workspace: clippy with warnings as errors, the build of all targets, unit tests 2179 passed, 0 failed.
- Merged with `windows/2026-12-31-update-start-count` and the fix on top of it (`110854f1`; only the CHANGELOG conflicts):
  the `haetty-update` and `updater::` tests and `update_paths` pass; the `layout::` tests pass 20 times in a row.

`update.ps1` as a whole at `c15c1c3f` (two update-test debug builds, linked as windowed programs, symbols stripped, on a
desktop of its own): 33 passed, 0 failed. A window started through `current` installed, switched, restarted and rolled
back. What its refused case sees is that nothing is left beside `current` after the first rename was refused, and that the
same window then installs. Putting the old junction back after it had moved is in the unit tests only, with real
junctions: one test makes up the refusal, in the other Windows refuses because the new junction is held open.

## Not checked

- Linux: only compiled. Clippy of `haetty-update` with its tests for `x86_64-unknown-linux-gnu` is clean, the `/proc`
  branch among it; no test ran there.
- When putting the old junction back fails too, there is no `current` and nothing repairs it; the CHANGELOG says what to
  type.
- A real update with a running daemon of an old version was not seen; the tests use version folders in the test folder
  and a copy of the system's shell as the running program.
- A leftover `current.new.PID` or `current.old.PID` of another process is not removed. It is no version and does no harm.
- Between the two renames there is still an instant without `current`. A process that is killed there leaves
  `current.old.PID` and no `current`, as before.
- A program that starts from a version folder between the question `in_use` and the rename is not seen. On Windows a
  running program that keeps the folder from being renamed leaves it whole.
- On systems other than Linux and Windows a running version is not noticed.
