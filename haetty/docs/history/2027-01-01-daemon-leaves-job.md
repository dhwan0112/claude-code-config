# 2027-01-01: a test for the daemon that leaves its starter's job (Windows)

Branch `windows/2027-01-01-daemon-leaves-job`, on `2425e050`. A test in `haetty-proto` and documents; no product code.

## Why

A daemon that a bridge starts over ssh on a Windows machine must outlive the login. `start_daemon` asks to leave the job
(`CREATE_BREAKAWAY_FROM_JOB`), because Win32-OpenSSH puts a login into a job with `KILL_ON_JOB_CLOSE` and `BREAKAWAY_OK`
([design 14](../design/14-remote-daemon.md), read from its source). If that broke, every session of the remote would end
with the connection. By reading, no test saw this:

- `through_the_test_sshd_on_windows` (`tests/bridge.rs`) finds the same daemon after the connection, but the job of its
  test sshd refuses leaving and stays open.
- `regression.ps1` and `themes.ps1` attach again after the window has ended; no job is closed there.
- No script, tool or test made a job that allows leaving.

## The test

`a_daemon_leaves_a_job_that_allows_it_and_outlives_that_job` (`client.rs`): the test program starts itself again, puts that
process into a job and lets it call `start_daemon` with a stand-in for the daemon. The starter ends, then the job is
closed.

| The job | The stand-in is in it | After the job is closed |
| --- | --- | --- |
| kill on close, leaving allowed | no | still runs 3 s later |
| kill on close, leaving refused | yes | has ended |

The test looks for the stand-in only among the direct children of its own starter while that one runs, and ends it by a
handle whose program it has checked to be the stand-in's file, so a reused process id cannot make it end another program.
Once it is found it is ended also when an assertion fails. A stand-in that is never found ends by itself after 180 s, which is longer than
the limits of all waits of one case together.

The starter does not call the test kit, whose own job would end the stand-in with the starter.

## Checks (Windows, debug build)

- Passes. Nothing left afterwards, also with `HAETTY_TEST_KEEP_LEFT` set.
- With the flag taken out of `start_daemon` for one run (not committed) it fails: "a job that allows leaving, as an ssh
  login's: the daemon is not in it".
- Not run: a real Win32-OpenSSH server, by anyone. The job's limits here are the ones read from its source. Linux and
  macOS: the test is not compiled there.
