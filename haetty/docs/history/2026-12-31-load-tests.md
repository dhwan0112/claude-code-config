# 2026-12-31: five unit tests that failed only on a busy PC

Local branch `local/2026-12-31-load-tests` on main `40d5443e`, given by the coordinating session. Tests only. Not pushed:
a push needs the person's approval.

23 runs of all unit tests of `haetty-gui` beside builds, with little memory left, had failures in these tests (made while
another fault was measured, `2026-12-31-console-test-spawn.md` on its own branch). None of the five is an inherited pipe.

| Test | Times | Cause | Known how |
| --- | --- | --- | --- |
| `tabsets` `writers_that_take_the_lock_in_turn_never_fail` | 2 | the wait for the lock is 1 s in tests (15 s in use) and polls every 50 ms without a queue, so one of four writers can miss its turn for that long | made again under load, same words |
| `tasks` `task_makers_that_take_the_lock_in_turn_never_fail` | 2 | the same | made again under load, same words |
| `panelprog` `the_wait_for_the_next_frame_ends_within_a_few_milliseconds` | 1 | it measured the PC's scheduling: under load a plain sleep is as late | made again under load, same words |
| `githubs` `a_checkout_timeout_names_its_limit_and_ends_what_the_tool_started` | 1 | PowerShell had not started within the 5 s limit, so it was ended before it wrote its id, and the test waited 20 s for the id | made again under load, same words |
| `tsway` `nothing_listening_or_no_answer_is_no_answer` | 1 | it closed a listener and connected to its port. On Windows that takes 2 s, and whoever gets the port meanwhile answers | supposed: a listener put there by hand gives this failure; it did not come by itself again |

None is a fault of the product. The 1 s wait is the tests' own; 15 s in use was not measured under load.

## Choices made

- The two lock tests try again for up to 60 s when the answer is "locked", and only then. Any other error fails at once:
  what they guard is that a lock being deleted ("access denied" on Windows) is not reported.
- The frame test measures a plain sleep of the same length beside each wait and compares the two, in up to five rounds.
- The checkout test takes a longer limit (20 s, then 60 s) only if PowerShell had not written its id.
- The `tsway` test keeps a listener on 127.0.0.1 and connects to the same port of 127.0.0.2. A test's listener on
  127.0.0.1 cannot answer there.

## Checks (Windows)

- The five together beside a test that keeps 4 threads per processor busy, all in one process of low priority: before,
  four failed and `tsway` passed; after, all passed. One run each.
- With the old faults put back the changed tests fail: both lock tests with "access denied" (4 and 7 of 1200), the frame
  test with 9.8 to 10.0 ms against 0.1 to 0.3 ms of the plain sleep, in every round.
- `cargo test -p haetty-gui --tests`: 34 groups, 1529 passed, 0 failed, 22 ignored.

Not run: Linux and macOS.
