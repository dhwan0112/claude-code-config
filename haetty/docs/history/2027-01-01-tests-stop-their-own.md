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
ids had been given to others was not seen for that failure. It was seen for a later one, see "Counted".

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

## Counted

`--test daemonkill` with and without this change, by turns, beside 8 busy processes on a PC where other sessions built and
tested too; debug build, hidden desktop, the test kit's job object on. A watcher listed all programs every 0.1 s (longest
single look 1.5 s).

| Tree | Passed | Failed | |
|---|---|---|---|
| `7984fab6`, before | 11 | 1 | stopped at the failure, as agreed beforehand |
| `6202b37b`, after | 20 | 0 | |

- The failure was the one above, with one id. The watcher saw that id on the tab's own `cmd.exe` until 12:49:26.1, and
  from 12:49:29.9 to 12:49:32.2 on a `powershell.exe` that another program had started. So the tab's program had ended,
  and the id was a stranger's 3.9 s later. The time of the failed question was not recorded; the test's daemon was last
  seen at 12:49:32.2.
- In every run ids were given twice: 3 to 260 times among the programs of that run, the shortest gap 0.1 s.
- An earlier watch had seen no id given again within 3 s, and that was taken as a sign against this explanation. It is
  none: here 3.9 s were enough.
- The counts alone say little: a failure that comes once in 20 runs stays away from 20 runs by luck in about 36 of 100
  cases. The traced id is the evidence, for that one failure.

## Left as it is

- `orch_queue.rs`, `tailnet.rs`, and `output_within` in the test kit: the `Child` is still held, so the id cannot move.
- `bridge.rs` (the remote's daemon) and one place in `daemonkill.rs` (a tab of the second daemon): one question, right
  after the id arrived, with nothing to match it against.
- Unix: `bridge.rs` and `transfer.rs` signal ids that were read earlier, and two tests in `githubs.rs` ask about one.
