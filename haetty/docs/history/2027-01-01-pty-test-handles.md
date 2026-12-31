# 2027-01-01: the console test that found programs it had not started

`a_program_started_at_the_same_time_does_not_keep_the_link_open` (`haetty-pty`, `win/console.rs`) failed now and then on
Windows in two ways. Test code only; on `haetty-startlock` `38730cfd`.

## The link stayed open: two start locks

`Console::start` and `spawn_serial` held one lock, the test kit's `platform::starting` another, so a program that another
test started through the test kit could take over the pipe ends of the console's program. Since `haetty-startlock` both
are one lock. A change that put the console's start inside the test kit's lock was ready before that; it is not made,
because it would now wait for itself for ever.

Forced: the programs beside are started through the test kit instead of `spawn_serial`, 60 rounds a run, the runs in turn
(Windows, debug build). With the test kit's own lock back, 10 of 10 runs failed, each in the first round: the console's
output had not ended after 60 s. With the one lock 0 of 10 failed, and the slowest end of the link in a run was between
0.5 and 31 ms. Without forcing, before the one lock, the test failed in 0 of 15 runs with the ready change and in 0 of 15
without it, about four of them beside other builds: that comparison says nothing.

## "still running: conhost.exe, cmd.exe": a guess

The test noted the PIDs of the programs it had ended and asked at the end whether one of them still ran. It closed its
handles before that, and Windows may give a PID to a new program once the last handle is closed. The names in the failure
are not of programs that this test starts beside. By reading, a guess; never made to happen on purpose. The test keeps
each `Child` until it has looked. No run shows that this removes the failure.

## Judged by who still runs, not by 3 seconds

The test took "both pipes end within 5 s each and 3 s together" for "nobody holds them", because the programs beside
lived about 19 s. Those times are a margin of the test, not a promise of the product. They ran out four times while other
builds ran on the PC, once with 4.96 s for 3 s, and stopped a push of a branch that does not touch this crate.

The programs beside live about 180 s now, and each pipe is waited for up to 60 s, so at the end of both waits a program
that holds a pipe still runs. The forced runs above were judged this way: a held pipe fails, 10 of 10. 60 s is not
measured; it is far above the 31 ms of the slowest end here, and both waits together stay well under 180 s. The slowest
end is printed. If the test process is killed from outside, up to 36 `ping` stay for up to 3 minutes (20 s before).

Weaker in one point: a program of another test that holds a pipe and ends by itself within 60 s is not seen. With two
locks that could happen, and it may be what the four failures were, since an end takes milliseconds otherwise. It is not
known.

The one lock keeps such a program out only if its start takes the lock. One start of this test binary did not: the
starter of `ctrl_c_ends_the_program_of_one_session_of_a_starter_that_ignores_it` (`win/mod.rs`) used a plain `spawn()`,
lives some seconds and ends by itself. The independent reader of this change found it. It takes `spawn_serial()` now. It
is no cause of the failures above: the trees that failed do not have that test. All other starts of the crate were read:
those of `console.rs` take the lock, sessions in a pseudo-console inherit no handles, and the three plain `spawn()` left
in `win/mod.rs` run in child processes of a test, not in the test process. No check in the repository looks for a plain
`spawn()` in tests; that is why nothing reported this one.

## "the session's program opened no console of its own": a guess

`a_console_opened_inside_a_session_ends_with_its_opener_and_ends_no_other_session` waited 60 s and failed once in the push
hook of another branch. The program inside the session says that it holds a console only after it has read "passphrase"
from it, and it looked for those ten bytes in one piece. A console puts control sequences between the letters it draws.
If one falls inside the word, the program waits for ever, and the test says that no console was opened. That this is what
happened is a guess, by reading.

Measured: 20 runs of the crate's unit tests with 8 busy processes beside, each begun while no other build ran (Windows,
debug build), 22 passed in each, in a copy of this change that also printed the bytes; the change itself ran once, without
load, 22 passed.
With the system's own ConPTY the window title came inside the question in 20 of 20, each time after its first letter:
`E`, title, `nter passphrase`. With the shipped ConPTY nothing came inside in 20 of 20. The word itself was whole in all
40, so the old search would have found it too: the failure was not made to happen, and these runs do not show that it is
gone. The failed run kept nothing of what it had read.

The search leaves control sequences, spaces and line ends out on both sides now, here and in the two other waits of these
tests that looked for a text in the raw bytes. `a_text_that_the_console_draws_in_parts_is_found` holds it to a text cut
inside the word. The test can still fail as before. The failure then shows what that console and the session had printed:
nothing read from the console means that it was stuck before the question, bytes without the word speak for the guess.

## Not checked

Linux does not have this test.
