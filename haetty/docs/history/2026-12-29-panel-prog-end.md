# A panel program ended in its first moments stayed behind on Windows (2026-12-29)

Branch `windows/2026-12-29-panel-prog-end`, on `main` `ba35c06d`. Found by the `wt-rd2` session while writing the
Windows twin of `panel-prog.sh`; given to this session by the coordinating session. Not merged by this session: the
merge is the person's.

## What was seen

On a release build of `5b0ea439`, a panel program that was ended right after its start stayed: the log said "panel
program ended", yet the program and its `OpenConsole.exe` were still below the window's `haetty.exe` 12 s later and
10 s after the window had closed; the program had no children. All four that ended before their first screen ("0
snapshots taken") stayed; none that ended later did. Rates then: 2 of 16 when the panel was folded as the start showed
in the log, 1 of 24 when the show and fold keys were sent together, 0 of 304 with the fold 0.1 s later.

## The cause

Windows' pseudo console ends the programs that are connected to it at the moment it closes. A program that is still
connecting at that moment finishes connecting to a host that has already handled the close, and nothing tells it:
the close is lost for good. This is the close race of a session's first moments that PW5 measured on 2026-12-07
("The close race", `2026-12-06-pw5.md`; not fixed then, by the person's decision of that day, and measured since by
`crates/haetty-pty/examples/close_race.rs`). A panel program meets it more easily than a tab, because a fold, a view
change or a closing window can end it in the instant it starts.

Counted again here in haetty-pty with no window (a temporary test, not committed; `cmd /c ping`, the console closed
0, 1, 2, 3, 5, 8, 12, 16 and 20 ms after the start, eight times each):

| Console host | a program left, before | with `end_grace` 400 ms |
|---|---|---|
| in-box | 33 of 72 | 0 of 72 |
| embedded OpenConsole 1.25 | 31 of 72 | 0 of 72 |

A first run with twelve closes per delay: in-box 0 left at 0 ms (every start failed with 0xC0000142), 12 of 12 left
at 2 ms, 0 from 10 ms; embedded 10 of 12 left at 0 and at 2 ms, 0 from 10 ms. The experiment had no thread reading
the output and closed the pipes after the console, so neither a reader that holds a handle nor the order of the
pipes is the cause.

Three things in the code let the lost close stand: on Windows `Target::signal` sends nothing and `alive()` is always
false (no start time), so the waits of `END_STEPS` are not waited; the hang-up step drops the session; and the
session's job gives up `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` when it is closed in order (`28f31089`, 2026-12-03: the
job is there for a daemon that is killed, and what outlives a closed tab was meant to live on).

## The fix

`PtyOptions::end_grace` (Windows, `None` by default). With a grace, a session's control that is dropped while its
program still runs closes the pseudo console as before, then waits until the session's job is empty and ends through
the job what still runs after the grace; without a job, the program alone through a handle of its own. The panel
program's session sets it to the sum of the waits of `END_STEPS` (4 s). Nothing else sets it, so a tab's session
behaves as it did, also the "what outlived a closed tab lives on" rule.

## Choices made

- **In haetty-pty's closed console, not in `panelprog.rs`' end steps.** By the terminate and kill steps the session
  is dropped and with it the job handle; a second handle for `panelprog.rs` would have made a part of the job public.
- **The whole job, not the program alone.** A program that ends on the close while it is starting another one leaves
  that one (PW5's fourth row); the job covers it. The cost: what a panel program started on purpose and left running
  is ended with it 4 s after the hang-up, where a tab's would stay.
- **Only when the program still runs at the close.** A panel program that had ended by itself is not followed, so
  what it left is left, and no time is waited.
- **The wait is in the drop, and it is for the whole job.** The thread that ends a panel program now waits on
  Windows until the job is empty, at most 4 s, and so does a closing window, which joins that thread. That is the
  full 4 s not only for a program that missed its close but also for one that obeyed it and left something running
  (a helper, a build or `git` daemon); on Linux the same steps already wait up to 2 s and 2 s for a program that
  ignores its hang-up.
- **No program leaves a panel program's job, a haetty daemon started from it included (the person's decision of
  2026-12-29, waiting item 104: "병합 승인", "푸쉬도 승인", relayed by the coordinating session).** When a panel
  program starts a haetty window or a `haetty bridge` whose daemon is not running, that daemon starts inside the job
  (`start_daemon`'s second try, "job does not allow breakaway") and is ended, with its tabs, 4 s after the fold. By
  reading, the window's own daemon is not such a one: the panel program has the window's `HAETTY_INSTANCE` and
  `HAETTY_SOCKET`, so a haetty it starts finds that daemon running; the way is open only for another instance or
  socket, or when the window's daemon is gone.

  The third commit (`cbb28772`, the coordinating session's decision after the SB session's first read) had closed
  that way by giving the job of a session with `end_grace` `JOB_OBJECT_LIMIT_BREAKAWAY_OK`. The SB session's second
  read found what that opens: the Cygwin and MSYS runtimes start every program with `CREATE_BREAKAWAY_FROM_JOB`
  whenever their job allows it (`2026-12-04-pw3.md`, row 10), so everything a Git Bash script starts as a panel
  program was outside the job. It is undone in the fifth commit; `Job::new` is again the only job a session gets.
  What was measured, in haetty-pty with a temporary test (not committed; a stand-in client that connects through
  `haetty bridge` of the build, dev instance, a socket and state folder of the run), the 4 s set:

  | | in the job | the daemon after the close |
  |---|---|---|
  | no way out (`158a85ef`, and the branch's end) | the client, the bridge, the daemon | gone after 4061 ms, exit code 1 |
  | `cbb28772` | the client, the bridge | ran on, left by itself after 10013 ms ("no sessions and no clients"), exit code 0 |
  | a session without the option, both | the client, the bridge, the daemon | ran on, left by itself after 10 s |

  And in a window (quiet desktop; a panel program that starts one child on its console and one without a console;
  counted 5 s after the end; 2 rounds a cell, all equal; what was left was the child without a console each time):

  | build | plain program, folded | plain program, window killed | Git Bash script, folded | Git Bash script, window killed |
  |---|---|---|---|---|
  | `main` `5b0ea439` | 1 left | 0 | 1 left | 0 |
  | `158a85ef` (built at `65e4eaae`, the same product code) | 0 | 0 | 0 | 0 |
  | `cbb28772` | 0 | 0 | 1 left | 1 left |
  | the branch's end (the fifth commit's tree) | 0 | 0 | 0 | 0 |

  A third way was looked for by reading and not found: a daemon leaves no file with its PID and no named object, its
  pipe's name cannot be had from a PID, and its image name is also a window's and a bridge's, so the ender cannot
  tell it in the job; starting it outside the job without the job's leave needs another process as its parent.
- **4 s, the sum the end steps already promise.** A program that holds its close event was ended by the console host
  after 5 s; it is now ended after 4 s.
- **No test of the race itself in the gate.** A console closed in its program's first milliseconds makes the program
  fail to start with 0xC0000142, which is a system dialog under error mode 0 (PW5, B4). The committed test uses a
  program that lets go of its console (`FreeConsole`), which misses the close every time.

## Checks (Windows 11, x86_64-pc-windows-gnu)

- `cargo test -p haetty-pty`: 16 passed, 0 failed. New:
  `a_program_that_missed_the_close_runs_on_in_a_session_and_is_ended_after_the_grace_where_asked` (without the
  option the program runs on, as before; with it the program is ended after the grace, with a job and without one)
  and `the_grace_is_not_waited_for_a_program_the_close_ends_and_what_an_ended_program_left_stays`. With the ending
  switched off in the working tree the first of them failed and the other 15 passed.
- `cargo test -p haetty-gui --bins panel`: 76 passed, 0 failed (the spawn spec holds the 4 s).
- `scratch\rd2\panel-prog-race.ps1` (the `wt-rd2` session's script, 48 rounds a run, quiet desktop): the build of
  `5b0ea439` (no file of haetty-pty, haetty-core or `panelprog.rs` differs from `ba35c06d`): 12 programs seen alive at
  their start, all 12 there 12 s after the fold and 10 s after the window, with 12 console hosts. The fix: three
  runs, 144 rounds, 65 seen alive at their start, 0 left, no console host left.
- `panel-prog.ps1` of `windows/2026-12-29-twin-panel-prog` (`e808ffaf`): 34 passed, 0 failed, two runs on the build of
  `5b0ea439` and three on the fix; "it is ended all the same" 5040 ms before, 4013 ms after.
- After the SB session's read of `65e4eaae` (the product code unchanged): the tests' guard ends its job when it is
  dropped (`TerminateJobObject`), and the part without a job ends its program before it asserts. With the ending
  switched off the first new test failed and no helper was left running right after the run (0 processes of the
  test executable).
- At `65e4eaae`: clippy of the workspace, all targets; `cargo test --workspace --lib --bins` 1903 passed, 0 failed,
  18 ignored; the integration tests of haetty-pty and haetty-core, 0 failed; clippy of haetty-daemon and haetty-pty
  for `x86_64-unknown-linux-gnu`.
- The third commit (`cbb28772`, undone by the fifth): its test
  `what_asks_to_leave_the_job_of_a_session_with_a_grace_is_not_ended_with_it` failed with the limit switched off, the
  other 16 passed, and no helper was left; haetty-pty 17 passed, 0 failed.
- At `cbb28772`: `cargo test --workspace --lib --bins` 1904 passed, 0 failed, 18 ignored; clippy of the workspace;
  `panel-prog-race.ps1` 2 runs, 96 rounds, 15 seen alive at their start, 0 left, no console host left;
  `panel-prog.ps1` 34 passed, 0 failed, twice.
- The fifth commit: the product code is `158a85ef`'s again (`git diff 158a85ef` shows the test module only). The test
  is now `what_asks_to_leave_a_session_s_job_stays_in_it_and_is_ended_with_the_rest_after_the_grace`: a program
  started with `CREATE_BREAKAWAY_FROM_JOB` is in the job and is ended after the grace with the program that missed
  the close. With the limit put back on `Job::new` it failed, the other 16 passed, and no helper was left; then
  haetty-pty 17 passed, 0 failed. On a release build of the commit's tree: `panel-prog-race.ps1` one run, 48 rounds, 14 seen alive at their start, 0 left, no console host left;
  `panel-prog.ps1` 34 passed, 0 failed ("ended all the same" after 4018 ms); `cargo test --workspace --lib --bins` 1904 passed, 0
  failed, 18 ignored, and clippy of the workspace, on that tree.

## Not done

- A tab closed in its first moments can still leave its program: the same code path with `end_grace` unset. That is
  the decision of 2026-12-07 and was not touched.
- The one-hour soak that a change in the PTY layer asks for was not run.
- Linux: the option is not read there. Nothing was run on Linux by this session; only haetty-pty and haetty-testkit
  were type-checked for it (clippy for `x86_64-unknown-linux-gnu`), not haetty-gui.
- The script run was `panel-prog.ps1`; this PC has no other panel script.
- A tab closed in its first moments, measured again and not changed (build `cbb28772`, a dev daemon, no window, a
  stand-in client: create, attach, wait 0, 20, 100 or 500 ms, close; 576 closes in three runs): an idle `cmd` 0 of
  288 left; `cmd /c ping` 0 shells left, and the ping it had started left 2 times of 288, each with its
  `OpenConsole.exe`, still there after the client and after the daemon had left. The daemon answers `create` 54 to
  103 ms after the request, so no close came sooner than that after the start.
