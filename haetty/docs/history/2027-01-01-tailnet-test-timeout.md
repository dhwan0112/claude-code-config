# 2027-01-01: a tailnet test that waited for an answer with what another wait had left

`a_view_client_lists_every_session_attaches_and_gets_frames_but_its_input_reaches_nothing` (`haetty-gui`,
`tests/tailnet.rs`) failed now and then. Test code only, on `main` `bedb93d2`; no product file is changed.

## What was seen

On Windows, once, in a run of all test files of `haetty-gui` on a local trial merge while other builds ran on the PC:

    panicked at crates\haetty-gui\tests\tailnet.rs:846:40:
    called `Result::unwrap()` on an `Err` value: Os { code: 10060, kind: TimedOut, ... }

Line 846 is the read in `taken_over` that waits for the daemon's `Synced`. The other 41 tests of the file passed. The
branches of that trial merge change neither this file nor the daemon. A failure at the same line was reported once before
from a Linux run of `main`'s code under load; this record's author did not see that run.

## The cause, by reading

`hello` gives each test stream a read limit of 15 s. `frames_within(s, session, wait)` then set the limit anew in every
round to the time left of `wait`, and did not put the old one back. The stream came out of it with whatever the last round
had left: with a session that writes a line every 200 ms and a wait of 3 s, some part of 200 ms. The test then sends 15
inputs, one at a time, and `taken_over` reads each answer with that leftover limit. An answer that takes longer than the
leftover ends the read with a timeout. `take_frames` had the same shape (20 s in all, the rest set in every round).

## What was shown, and what was not

Windows, debug build, the test alone by name, the runs in turn. The additions below are not in the commit.

- The untouched file with one added line after the call of `frames_within`, which asks that the stream's limit is 15 s:
  3 of 3 runs failed, with a limit of 145 ms, 89 ms and 84 ms.
- The fixed file with the same line: 3 of 3 runs passed.
- The failure itself was not made to happen on purpose. The untouched file with one more call
  `frames_within(&mut s, &hidden, Duration::from_millis(1))` before the inputs, which leaves a limit of 1 ms, passed 3 of
  3 runs. A read on a silent local socket with a limit of 1 ms or 10 ms waited 12 to 16 ms on this Windows, with 50 ms 61
  to 64 ms, with 100 ms 108 to 109 ms, with 200 ms 201 to 203 ms (three reads each, error 10060). So on a quiet machine
  the daemon answered each of the 15 inputs within about 15 ms, and the failure needs an answer that is later than the
  leftover.
- The untouched test alone, ten runs in turn at a processor load between 5 % and 43 %: 10 of 10 passed.

That the leftover limit is there is shown. That it caused the failure that was seen is concluded from the same line and
the same error, not shown. The ten runs do not speak against it: a failure needs a small leftover and a late answer at the
same time, which is rare on a quiet machine and not impossible there.

## The change

`frames_within` and `take_frames` note the stream's read limit when they are called and put it back before they return.
Four lines in `tests/tailnet.rs`.

The callers, read one by one: `frames_within` is called five times, in two tests. Only the test above reads from the
stream by itself afterwards; the other test's calls follow one another and each sets its own limit. `take_frames` is called
six times, and after none of them the test reads from that stream again (it is dropped, reset or half closed), so nothing
changes there. Every stream that reaches the two helpers comes from `hello`, so none has no limit.

The whole file with the change, once: 42 passed, 0 failed, 1 ignored, in 22.6 s (23.1 s before, in a run of the trial
merge).

## The same shape elsewhere, not changed

- `crates/haetty-daemon/tests/ipcfuzz.rs`, `answers`: the time left of 30 s is set in every round, but the stream is
  opened in that function and does not leave it.
- `crates/haetty-daemon/src/tailnet/localapi.rs`: product code, a limit from the time left of one request; not read
  further for this record.

No other place in the crates sets a read limit from a time that is left.
