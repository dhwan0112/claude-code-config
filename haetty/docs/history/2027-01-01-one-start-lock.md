# One lock around a program's start (2027-01-01)

Branch `local/2027-01-01-startlock`, on `main` `bedb93d2`. The person's item 175 ("승", relayed by the Windows
coordinating session with the question): the new crate `haetty-startlock`, as a local commit. The push is asked apart.

## What was wrong

A program started on Windows inherits every handle of this process that is inheritable at that instant, so two starts
must not overlap. Two locks saw to that: `ONE_AT_A_TIME` in `haetty-pty` (`Console::start`, `spawn_serial`) and one of
its own in `haetty_testkit::platform::starting`. Neither kept the other out. The tests of `haetty-pty` wrapped
`Console::start` in the test kit's lock to make up for it; a `spawn_serial` beside a test kit start had nothing.

## What changed

- `crates/haetty-startlock`: `serial.rs` of `haetty-pty`, moved with its tests. No dependency.
- `haetty-pty` re-exports `starting`, `Starting` and `SpawnSerial`: no caller changes.
- `haetty_testkit::platform::starting` takes that lock, on every platform as before.
- `win/console.rs`, tests: `start` no longer wraps `Console::start`; with one lock it would wait for itself.
- `tools/windows-env.ps1`: the crate is in the list of the Linux check.

## Choices made

- A crate of its own and not a dependency of the test kit on `haetty-pty`: tried first, and the unit tests of
  `haetty-pty` then held two copies of the lock (the crate under test and the ordinary build the test kit links).
- One test, in the unit tests of `haetty-pty`: the program where two copies are possible. Every other test program
  links the new crate once (`cargo tree -p haetty-gui -i haetty-startlock -e normal,dev`: one node).

## Verified on Windows (all on a desktop that is not shown)

- `one_start_lock` with the test kit's own lock put back: failed, "the test kit has a lock of its own". With the
  change: passed.
- `cargo test -p haetty-startlock -p haetty-pty -p haetty-testkit --tests`: 21, 3, 4 and 2 passed, 0 failed.
- `cargo test -p haetty-gui --tests`: 1418 unit tests and every integration test passed, 0 failed.
- clippy for `x86_64-unknown-linux-gnu`, `haetty-startlock`, `haetty-pty` and `haetty-testkit`: 0 warnings.
- Size (RULES #6), `cargo build --release -p haetty-gui`, `haetty.exe` after `rust-objcopy --strip-all`: 19 019 264
  bytes before, 19 017 728 after (−1 536). No outside dependency.

## Not verified

- No test was run on Linux or macOS. The `dist` profile and the Linux binary were not measured.
