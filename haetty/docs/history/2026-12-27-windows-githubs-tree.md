# 2026-12-27: a timed-out gh or glab on Windows takes what it started with it

Branch `windows/2026-12-27-githubs-tree` from `origin/main` `6ac0051`. The coordinating session asked for it,
reproduction first; the person decides on the merge.

## The defect

`githubs::run` gives `gh` and `glab` a time limit (20 s for a list, 60 s for a checkout) and an output cap. Past
either, `terminate` ended the tool and, on Unix, its process group. On Windows it ended the tool alone
(`Child::kill`), so a `git` that a timed-out `gh pr checkout` had started went on in the working tree after the
Hubs column had said `gh did not answer in 60 s`. The session that ported the Unix tests found it by reading; the
Unix test `a_checkout_timeout_names_its_limit_and_kills_the_grandchild` had no Windows counterpart.

Reproduced on `6ac0051` with two new tests: a fake `gh.exe` starts Windows PowerShell, which writes its process id
and sleeps 30 s. After the checkout's `Timeout`, and after a list ended for output over the cap, that PowerShell was
still running: 2 of 2 failed. Each leftover was then stopped by its id.

## The fix

`Tree` is the tool and what it starts, taken right after the start. On Unix it is the process group and ends as
before (`kill -s KILL -- -PID`, moved from `terminate` into `Tree::end` without a change). On Windows it is a job
object the tool is put into (`CreateJobObjectW`, `AssignProcessToJobObject`); `terminate` ends it with
`TerminateJobObject` before it ends the tool.

## Choices made

- **The job has no kill-on-close limit.** It is ended only on the two paths that ended the process group on Unix
  (past the limit, over the cap). When the tool ends in time the handle is just closed, so a helper that the tool
  leaves running stays, as on Unix. A kill-on-close job, the form `haetty-headless`'s shim and the pty sessions use,
  would have ended such a helper on every run.
- **The tool joins the job after its start, not at it.** A program the tool starts in the moment between the two
  is outside the job. Closing that gap needs a suspended start and the main thread's handle to resume it, which the
  toolchain's `std` gives only as an unstable feature (`windows_process_extensions_main_thread_handle`), or a start
  through `CreateProcessW` written by hand; neither seemed worth it for a gap this short.
- **A job that cannot be made or joined is no error.** Only the tool is ended then, as before the fix.
- **No new dependency.** `haetty-gui`'s `windows-sys` gets the features `Win32_Security` and
  `Win32_System_JobObjects` (other crates of the workspace have them already); `Cargo.lock` is unchanged.
- **The Unix test is untouched.** Its Windows counterparts are two tests of their own (`mod trees`), because the
  Unix one is a shell script that reports its child's id; the Windows fake is PowerShell that reports its own.

## Checked on the Windows PC

- `cargo test --target x86_64-pc-windows-gnu -p haetty-gui --bin haetty githubs::`: 29 passed, 0 failed, eight runs
  (five before `cargo fmt`, three after). The two new tests are among them.
- With the one call `tree.end()` taken out of `terminate`, the two new tests fail again (2 of 2, two runs: "the
  program N that the tool started is still running"), so they see the fix. The call was put back; the file is the
  committed one.
- `hosts::tests::a_program_this_crate_starts_gets_no_console_window_or_has_a_reason_here`: passed; its entry for
  this file names `end` now, where the `kill` is.
- `cargo fmt -p haetty-gui -- --check`: clean. `cargo clippy -p haetty-gui --all-targets --target
  x86_64-pc-windows-gnu -- -D warnings`: clean. The Linux type check, `cargo clippy -p haetty-gui --tests --examples
  --no-default-features --target x86_64-unknown-linux-gnu -- -D warnings`: clean.
- A third test, added after the fix in a commit of its own, covers the path every ordinary call takes: a fake
  `gh.exe` starts a helper with `Start-Process`, answers `[]` and ends in time; the list is `Ok` and the helper is
  still running (it is then stopped by its id). `githubs::` with it: 30 passed, 0 failed, three runs. Not checked:
  that this test fails with a kill-on-close job.
- Owed on Linux (kramers): `githubs::`, above all `a_checkout_timeout_names_its_limit_and_kills_the_grandchild` and
  `a_slow_tool_times_out_and_is_killed`, which run the moved `kill`.
- Not run: the Unix tests of this file (they need Linux; only the type check covers the moved `kill`), the other
  `haetty-gui` tests, any e2e script, and a real `gh` or `glab` (the tests use fakes only).
