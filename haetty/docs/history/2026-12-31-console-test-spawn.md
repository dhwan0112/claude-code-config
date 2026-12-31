# 2026-12-31: the console tests that waited in vain for an outcome

Local branch `local/2026-12-31-console-test-spawn` on `ac806fdc`, given by the coordinating session. Tests only. Not
pushed: a push needs the person's approval.

## What was wrong

`bridges::tests::on_a_console::ctrl_c_ends_the_attempt_and_a_refused_login_stops_the_retries` and
`an_attempt_given_up_while_it_asks_is_ended_at_once` failed now and then under load with "an outcome: Timeout", 30 s
after the attempt's program had ended.

It was no limit that is too short. `Console::start` makes three pipe ends inheritable while it starts the attempt's
program. A program that another thread starts with a plain `spawn` in that moment gets them too, and the pipes stay open
as long as it lives. `SpawnSerial::spawn_serial` takes the lock `Console::start` takes. Two tests of the same module
started a program that lives longer than 30 s without it: `TestSshd::start` (the test sshd's PowerShell) and
`a_hundred_attempts_started_and_given_up_leave_nothing` (the test program itself, once more).

## Measured (this PC, Windows)

All unit tests of `haetty-gui`, 16 threads, a `cargo check` of the workspace running beside them the whole time.

| Tests | Runs | Runs with this timeout |
| --- | --- | --- |
| before, this module alone | 20 | 0 |
| before, all | 14 | 2 |
| only `TestSshd::start` changed, all | 6 | 2 |
| both changed, all | 20 | 0 |

The cause made on purpose, once each: beside the Ctrl+C test two threads start programs that live 50 s. With `spawn` the
test fails with the same message; with `spawn_serial` it passes.

The run before stopped at the fifteenth for lack of memory.

Runs 18 to 20 were made twice, so there are 23 in all, none with this timeout; the table counts the second three. The
first time `the_real_ssh_s_questions_wait_on_the_line` failed in each of them: the kept test folders had passed the test
guard's 4096 MB, by reading the reason why `link-sshd.ps1` ended without a word. With an empty folder it passed.

Other tests failed in five of the 23 runs. The PC was busier then (70 to 112 s a run, 53 to 63 s before). They were not
looked into:

- `tabsets::tests::writers_that_take_the_lock_in_turn_never_fail`: twice (1 and 2 of 1200 writes refused);
- `tasks::tests::task_makers_that_take_the_lock_in_turn_never_fail`: twice (1 of 1200);
- `panelprog::tests::the_wait_for_the_next_frame_ends_within_a_few_milliseconds`,
  `tsway::tests::nothing_listening_or_no_answer_is_no_answer`,
  `githubs::tests::trees::a_checkout_timeout_names_its_limit_and_ends_what_the_tool_started`: once each.

The session of `wt-pw` made the same inheritance in `haetty-pty` alone: `haetty_testkit::platform::starting` is another
lock than the one `Console::start` takes, and a program started under it beside a `Console::start` kept the pipes open.

## Looked for elsewhere (grep, nothing changed)

- Integration tests (`crates/*/tests`) start many long-lived programs with `spawn`, but none calls `Console::start` in its
  own process.
- Unit tests of `haetty-gui` with a plain `spawn` or `output`: `coord.rs`, `dispatchrun.rs`, `dispatchstate.rs`,
  `fgwin.rs`, `orchcli.rs`, `remote.rs`, `tasks.rs`, `transferrun.rs`, `updater.rs`, `wait.rs`. By reading, each of these
  programs ends within its own short test.
- Product code: `remote_install.rs` and `transferrun.rs` start ssh and transfers with a plain `spawn`. An item of its own.
