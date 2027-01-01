# 2027-01-01: tests end only their own programs (Windows)

Branch `windows/2027-01-01-tests-stop-their-own`, on a merge of `2425e050` and `b11d786f`. Test kit, tests and test
modules; no product code.

## What was wrong (by reading; no program of another was seen to end)

Some tests ended a program with `taskkill /PID` and an id they had read earlier. Windows gives the id of an ended program
to a later one, which can be any program on the PC.

- `daemonkill.rs` did it for two programs that the test expects to have ended already, so every passing run aimed at an
  id that was free. A third place, and one in the test module of `githubs.rs`, did it whatever the check before had said.
- Narrower, right after the program was seen to run: `daemonkill.rs` (`stop`), `githubs.rs`, `mcp_stdio.rs`,
  `leaves_nothing.rs`, and a test in `haetty-pty`'s `win/mod.rs`, which opened an id from a file without asking whose it
  was.

The same root in the other direction: `common::alive` asked `tasklist` for an id. A test that waits for a program's end and
then asks again can be told "alive" about a later program with that id. `daemonkill.rs` failed so once in 20 runs beside
load ("a closed tab ends its program and what its console holds", two ids, neither running one second later). That the
ids had been given to others is a guess; it was not seen.

## What changed

`haetty_testkit::held::Held`, described in [haetty-testkit.md](../code/haetty-testkit.md): one open handle says whether the
program runs and ends it. The start time decides whose the id is, not the name: most of these programs are `ping.exe` or
`powershell.exe`.

An id from a file is compared with the file's time and 20 ms more, because that time comes from a clock that lags by up
to a tick (15.6 ms) behind the one that stamps a program's start. Without it a test's own running program could be
refused; found by reading, not seen. What the 20 ms give away: a stranger's program that got the id within 20 ms after
the file was written. For that the test's own program must have ended within those 20 ms, and the ones that are ended
through a file's id live for 30 s or more. In `githubs.rs` a tool's program can be ended as soon as it has written its
id, so the two tests that wait for that only ask and end nothing; the program sleeps for 30 s at most.

- Ending: all nine places above.
- Asking: `close_sessions`, `daemoncrash.rs`, `daemonkill.rs`, `procs_windows.rs` and the Windows tests in `githubs.rs`
  hold the program from where its id was obtained. `common::alive` stays for the rest and no longer starts `tasklist`.

## Left as it is

- `orch_queue.rs`, `tailnet.rs`, and `output_within` in the test kit: the `Child` is still held, so the id cannot move.
- `bridge.rs` (the remote's daemon) and one place in `daemonkill.rs` (a tab of the second daemon): one question, right
  after the id arrived, with nothing to match it against.
- Unix: `bridge.rs` and `transfer.rs` signal ids that were read earlier, and two tests in `githubs.rs` ask about one.
