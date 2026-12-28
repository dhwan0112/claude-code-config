# 2026-12-27: the task lock on Windows

Branch `windows/2026-12-27-tasks-lock` from `origin/haetty/orch` `1f32db2`. **To be applied after orch**: orch changes
`tasks.rs` around the same lock. The coordinating session asked for it, reproduction first; the person decides on the
merge.

## The defect

`tasks::lock` creates the tasks folder's `.lock` with `create_new` and waited only on `AlreadyExists`. On Windows,
creating the file while its owner deletes it gives `PermissionDenied` (error 5), which was returned as an error: the
task being made is refused. The code is older than orch. The same defect was fixed in `dispatch.lock` (`2bd3aff`) and
in the tab sets' lock (`79c3bff`).

Reproduced against the unchanged function by the new test (4 threads, 300 locks each, five runs): 6, 9, 6, 6 and 2 of
1200 failed. Real task creation holds the lock far less often; a failure in use was not observed.

## The fix

`held_while_deleted` counts `PermissionDenied` as busy, on Windows only; `lock` tries again every 10 ms for at most
1 s, so that a folder that cannot be written is still reported soon. Linux behaves as before. The same five runs: 0
failed each time. Tests: `a_task_lock_being_deleted_is_busy_on_windows_and_nothing_else_is`,
`task_makers_that_take_the_lock_in_turn_never_fail`.

## Checked on the Windows PC

`cargo test -p haetty-gui --bin haetty tasks::` 14 passed; `cargo fmt --check` and `cargo clippy -p haetty-gui
--all-targets -D warnings` clean. Not run: the other `haetty-gui` tests with this change, and the change on Linux.
