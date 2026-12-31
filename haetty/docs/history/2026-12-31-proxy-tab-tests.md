# 2026-12-31: daemon tests with a proxy tab run on Windows

Local branch `local/2026-12-31-proxy-tab-tests` on `ac806fdc`, given by the coordinating session. Tests only: no
product code, hook or Cargo file changed. Not pushed: a push needs the person's approval.

## What was missing

Three tests of `crates/haetty-daemon/tests/programs.rs` make a proxy tab and were `#[cfg(unix)]`. On Windows the daemon
makes its claude proxy folder only with `haetty-headless.exe` beside its own program (`proxy_folder`), and these tests'
daemon runs in the test program in `target/.../deps`.

## Choices made

- The test program runs again as a copy in the test's run folder, with that file beside it
  (`haetty_testkit::beside::ran_beside_console`). The other ways: a field in `Config` changes the code that makes the
  proxy folder; a file in `deps` is written outside the run folder and changes what other tests see; the tests in
  `haetty-gui/tests` start a real daemon process and cannot hand it a policy or a gate.
- The file is a link to the test program itself. These tests do not run `claude` through the folder.
- A copy that runs no test is a failure, so that a renamed test does not pass without running.
- Each of the three tests first checks that the proxy folder has its `claude`.
- The daemon's log line about a missing folder is not looked at: the test program has no logger. The folder is.

## Checks (Windows)

- `cargo test -p haetty-testkit`: 0 failed; six new tests in `beside_console.rs`.
- `cargo test -p haetty-daemon --tests`: 10 groups, 0 failed, the three tests among them.
- Without the copy (its mark set beforehand) a proxy-tab test fails with "no proxy folder, so no tab is a proxy tab".

Not run: Linux. There the three tests differ only by the check of the proxy folder and by how `PATH` is read.
