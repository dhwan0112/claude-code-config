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

- The two lock tests try again when the answer is "locked", and only then (up to 60 s each; since the second commit 30 s
  for the whole test, see below). Any other error fails at once:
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

## Second commit (2027-01-01): two corrections, two more tests

Another session read the first commit and found two faults in it:

- The lock tests' 60 s per try equalled the age at which a lock counts as left over (`LOCK_STALE`), so a lock that was
  never released was cleared during the wait and the tests passed. Now one limit of half that age holds for the whole
  test. With one lock left behind on purpose both fail ("locked by process ...", 90 of 1200; "another task is being
  made", 118 of 1200).
- The checkout test's fake program slept 30 s, less than the third round's limit of 60 s, so it could end by itself.
  It sleeps 90 s now. With the job's end taken out the test fails ("the program ... is still running").

Two tests in other crates failed the same night, in whole runs only:

| Test | Times | Cause | Known how |
| --- | --- | --- | --- |
| `haetty-daemon` `gitq` `status_changes_and_tree_never_run_the_repositorys_fsmonitor_program` | 5 | its control step gives git 3 s to start a fake program that starts PowerShell | made again under load, same words. The step took 0.45 to 0.65 s alone and 1.67 to 2.52 s among the crate's other tests (10 runs, all passed) |
| `haetty-pty` `the_grace_is_not_waited_for_a_program_the_close_ends_and_what_an_ended_program_left_stays` | 1 | 20 s for the first answer of `ping` | measured: 0.1 s without load, 3.3 to 4.0 s with 4 threads per processor, 59 to 88 s with 12. The failure itself was not seen again |

- The control step alone has 120 s now. The three checks after it keep the product's 3 s and do not lean on it: each
  needs a finished answer and then looks for the program's mark, and git waits for that program before it ends. A git
  that ran out of time is an error and fails the test, so heavy load can still fail it there. With
  `core.fsmonitor=false` taken out of `gitq` the test fails at Status, taken out of `gitview::tree` at Tree.
- `ping` has 120 s now in both tests that wait for it. It runs for 180 s (first 60 s, less than the wait; a second
  reader saw it). With a close that always waits the whole grace the test fails
  ("nothing was waited for").
- Under 4 threads per processor: the three `haetty-gui` tests passed (1 run), `gitq` 2 of 2, the `haetty-pty` test 1 of 1.
- `cargo test --lib`: `haetty-daemon` 172 passed, `haetty-pty` 23 passed. Not run: Linux and macOS.

## The 3 s that the git tests take from the product (2027-01-01)

The first commit left them: `gitview::Limits` and `gitq`'s `TIME` are 3 s in use, and the tests ran with the same. The
product is not changed.

- `haetty-cc`: the tests give 60 s in their own `Limits`. That also covers a view that answers Ok and leaves out a file
  that had no time ("over the view's limit"), which would fail on its contents. The control step of the fsmonitor test
  had 5 s and has 60 s.
- `haetty-daemon`: the limit is fixed inside, so the unit tests ask again while the answer is "time limit", for up to
  60 s. An answer that is a real fault is still the first one. The integration tests (`tests/gitq.rs`) are not changed.
- Load was not made again, the PC was in use. Instead the product's limit was cut for one run each and put back. With
  60 ms: `haetty-cc` 5 tests failed before, 0 after. With 5 ms for two of three questions: `gitq` 9 of 16 failed before,
  4 after.
- Those 4 can still fail under load. Three read the list of worktrees, which leaves out what had no time without saying
  so; one reads the text of an error. They were left as they are.
- With `core.fsmonitor=false` taken out, both fsmonitor tests fail on their own assertion.
- `cargo test -p haetty-cc -p haetty-daemon --tests`: 0 failed. Not run: Linux and macOS.

## A test shell held up by the disk (2027-01-01)

`haetty-daemon` `tests/daemon.rs` `session_survives_a_dead_client_and_reattaches_with_continuing_seq` timed out on the
Linux machine under load ("timed out after 60s waiting for the program to go on with no client attached"). The Linux
session found the cause: the test's shell wrote its progress with `echo $i > file`, once a line. That cuts the file to
nothing and writes it again each time, and on ext4 the close then waits for the disk. While parallel links kept the disk
busy the shell stood in state D (`rq_qos_wait`, `folio_wait_bit_common`). The test, not the product.

- The shell adds a line to the file now (`>>`, `[IO.File]::AppendAllText` on Windows). The test reads the last line that has its line
  end, so a line that is still being written is not taken for a smaller number. The 60 s and what is judged are the same.
- The other tests were searched for a file that is written again and again in a loop: there is no other. The rest write
  a file once.
- `cargo test -p haetty-daemon --tests` on Windows: 243 passed, 0 failed.
- The load was not made again here. The Linux session runs the test ten times under load.
- The first version used `Add-Content` on Windows. The independent reader measured that it can fail while the file is
  being read: 26 of 300 lines missing with a read every 3 ms, none at 5 and 20 ms. Its error text goes to the screen
  that the test reads. `tests/daemon.rs` passed with it (18 tests).
