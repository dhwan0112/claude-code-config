## haetty-startlock

The one lock that keeps two program starts of a haetty process apart. No dependency, and none may be added on another
haetty crate: `haetty-pty` and `haetty-testkit` both use it, and `haetty-testkit` is a test dependency of the others.

### `crates/haetty-startlock/src/lib.rs`

- Why: `std::process::Command` creates a program on Windows with `bInheritHandles` true, so the child gets every handle
  of this process that is inheritable at that instant. The three pipe ends of a `haetty_pty::Console::start` are, for a
  moment, and a program that got them keeps the link's standard output and error open after `ssh.exe` ended.
- `starting()` (every platform) returns a guard (`Starting`) of the process-wide lock. A raw `CreateProcessW` that
  passes `bInheritHandles` true needs it. A panic while it is held does not lock the others out.
- `SpawnSerial::spawn_serial` on `std::process::Command` holds the lock on Windows only (on Unix it is `spawn`) and
  releases it when `CreateProcessW` has returned, never while the program runs.
- The lock is not re-entrant and is the innermost one: while a thread holds it, that thread calls neither `starting()`,
  `spawn_serial`, `Console::start` nor `haetty_testkit::platform::starting`. Each would wait for itself.
- Why a crate of its own: the unit tests of `haetty-pty` are built with `haetty-pty` compiled as a test, while a
  dependency that uses `haetty-pty` gets the ordinary build of it, so that program would hold two copies of a lock kept
  in `haetty-pty`. This crate is compiled once for every test program except its own unit tests, which use nothing else.
