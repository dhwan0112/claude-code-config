# 2027-01-01: what a test process starts ends with it (Windows)

Branch `windows/2027-01-01-tests-leave-nothing`, on `2cb12b2a`. Test kit and its document only; no product code.

## What was seen

After test runs of this morning `cmd.exe` and its console host were still running, seen by several sessions, from
`tests/handles.rs`, `tests/threads.rs`, `tests/ide.rs` and a unit test of `app_remote.rs`. Two such pairs, whose program
was an endless loop, used about 1.3 cores together.

## Why (by reading)

- Each of the four closes its sessions, most of them 0 to 50 ms after the start. None looks at the programs afterwards.
- A program that is still connecting to its console when that closes is not told, and stays with its console host: the
  close race of [2026-12-06-pw5.md](2026-12-06-pw5.md), which the person decided on 2026-12-07 not to fix in that stage.
- A session closed in order clears the kill limit of its job object and closes it (`28f31089`). So no job object is left,
  as `handles.rs` checks, and the program runs on, also after the daemon.

That this morning's programs all came from that race is a guess: form and moment fit, no single one was watched.

## What changed

`crates/haetty-testkit/src/job.rs`, described in [haetty-testkit.md](../code/haetty-testkit.md): the test process is in a
job object that ends with it. `HAETTY_TEST_KEEP_LEFT` turns it off for counting.

**This removes the trace of the tests. It is no fix of the product's race**, and with it a test run no longer shows that
race. Whether the product ends such programs is the person's question.

## Checks (Windows, debug build)

Counted with the same four test programs (`threads`, `handles`, `ide`, the unit tests of `app_remote`) started at once
beside 8 busy processes, in turn with `HAETTY_TEST_KEEP_LEFT` and without it, at `357dc378`. "Left" is what still ran 3 s
after the last of the four had ended. All 48 test programs ended with 0.

| Round | Kept: programs left below the run's folder | of these console hosts, by test | Ended |
| --- | --- | --- | --- |
| 1 | 10 | `handles` 8 | 0 |
| 2 | 4 | `handles` 2, `back-runs` 1 | 0 |
| 3 | 17 | `handles` 10, `back-gone` 1, `ide-proxy` 1 | 0 |
| 4 | 17 | `handles` 11, `back-gone` 1, `ide-proxy` 1 | 0 |
| 5 | 2 | `handles` 2 | 0 |
| 6 | 2 | `ide-proxy` 1 | 0 |

- So 52 programs in six rounds, 39 of them console hosts, one per session. `threads` left nothing in these rounds.
- With most of the `handles` hosts a `ping.exe` whose `cmd.exe` was gone also ran (28 in all): the program a shell was
  starting when its tab was closed. It names no folder of the run, so it is not in the table. With the job: none.
- Without load, one test at a time and before this change (`94398fab`), the same four left nothing in 16 runs. So a 0
  after one run says nothing about this change; the table does.
- Two console hosts seen in the count were not below the run's folder: one in a kept round was another session's, one in
  an ended round (round 4) is not explained. Other sessions ran tests at that time.
- `tests/leaves_nothing.rs`: the test process that passes, fails or is killed, and the one with the variable set.
- At `357dc378`, none failed: unit tests of the workspace 2258 passed and 22 ignored, `haetty-gui --tests` 1583 and 23,
  `haetty-daemon --tests` 249, `haetty-testkit --tests` 9. Below the run's folder nothing was left after each.
- The three tests that start their own program again, which then starts one that must outlive it (`daemon_start` in
  `haetty-proto`, the new window in `coord.rs`, the rollback in `updater.rs`), pass: the first test process, whose job
  holds all of them, is alive until it has looked, and the second process does not call the test kit, which would put
  what it starts into a job that ends with it.
- Leaving a job (`CREATE_BREAKAWAY_FROM_JOB`), asked with `ping.exe`: from a shell of Claude Code on this PC, which is in
  a job that allows it, it succeeds; after that shell joined a job like the test kit's it is refused with error 5.
- By the reviewing session, with this `job.rs` in a folder of its own: the limit structures are 64 and 144 bytes. A
  program in a session's job is refused with error 5 whether the test kit's job is around it or not. With `BREAKAWAY_OK`
  on the session's job it leaves that one and stays in the outer one, and it lives on when the "daemon" ends. So the last
  assertion of the test in `daemonkill.rs` (it ends with the killed daemon) would still see such a mistake. This was a
  small trial, not seen with the repository's tests.
- No Cargo file changes. Not run: Linux and macOS, where the new file is not compiled.

## Open

- What checks that a daemon started outside its starter's job outlives that job: nothing did. Looked up and closed by
  [2027-01-01-daemon-leaves-job.md](2027-01-01-daemon-leaves-job.md).
