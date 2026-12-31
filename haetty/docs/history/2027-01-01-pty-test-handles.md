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

## Not checked

Linux does not have this test.
