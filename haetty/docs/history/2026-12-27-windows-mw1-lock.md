# 2026-12-27: several windows (stage MW1) on Windows, and the tab sets' lock

Branch `windows/2026-12-27-mw1-lock` from `origin/haetty/mw1` `31d6670`. The coordinating session asked for the
Windows check of MW1 and then for this fix; the person decides on the merge.

## The defect

`tabsets::lock_with` creates `tabs/.lock` with `create_new` and waited only on `AlreadyExists`. On Windows, creating
the file while its owner deletes it gives `PermissionDenied` (error 5), which was taken as final. It is the defect
`2bd3aff` (`windows/2026-12-24-wincheck`) fixed in `dispatch.lock`. By the code, a save that hits it is logged and left
out until the next one, and a tab's move to a new window is refused.

- Measured with a copy of the wait loop in a program of its own, 2 or 3 processes for 10 s: 20 of 3616 attempts
  failed at a mean gap of 5 ms, 1 of 384 at 50 ms; with the retry 0 of 1864 (3 processes, 5 ms).
- Measured in the unit test below (4 threads, 300 locks each): 7 of 1200 failed with the retry switched off, 0 with it.

## The fix

`held_while_deleted` counts `PermissionDenied` as busy, on Windows only; `lock_with` tries again every 10 ms. Linux
behaves as before. Tests: `a_set_lock_being_deleted_is_busy_on_windows_and_nothing_else_is`,
`writers_that_take_the_lock_in_turn_never_fail`.

## Choices made

- **The retry ends after 1 s**, not after the lock's 15 s: a tabs folder that cannot be written gives the same error,
  and a start would stand still for 15 s before its window opens.

## Checked on the Windows PC

- With the fix: `cargo test -p haetty-gui --bin haetty tabsets::` 48 passed; `cargo fmt --check` and `cargo clippy
  -p haetty-gui --all-targets -D warnings` clean.
- `31d6670` without the fix: `cargo test -p haetty-gui --no-fail-fast` 4 failed: two Git path tests and
  `wait.rs a_turn_end_and_a_permission_ask_end_the_event_waits`, which another session reported as failing on `main`
  too (not run again here), and `reftest::reference_frames`, for frames that have no Windows reference file. Clippy and
  the release build passed.
- `31d6670`, release build, on a desktop of its own without key or pointer input, 13 checks passed: an old `last.tsv`
  opens as `w1`; a second start joins as `w2`; both killed, one start brings both back with the same sessions, each
  attached once; four windows started at once take four ids (one run); a moved window's place, size and monitor are
  saved and restored; closed together both come back; `w2` closed 7 s before `w1` stays closed.

## Not checked

- Moving a tab to a new window from the palette, several monitors, a change of scale, a maximized window, a place
  under the taskbar, memory per window. With the fix neither the whole
  `haetty-gui` test run nor the window checks were run again, only the tests named above.
- Read from the code only, not observed: `start` takes `lock(dir).ok()`, so when the lock fails it goes on without it,
  and two windows starting at once could take the same id. Not changed here.
