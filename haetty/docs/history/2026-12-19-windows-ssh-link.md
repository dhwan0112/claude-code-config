# 2026-12-19: a program started beside a remote tab's ssh.exe keeps its link open

Branch `windows/2026-12-19-sshlink` from `main` at `6a27ab3`, on kramers (cross-compiled, nothing run on Windows).
Row "A program started at the instant a remote tab's `ssh.exe` starts keeps the link open" of section A in
[2026-12-17-windows-left.md](2026-12-17-windows-left.md); known problem of CHANGELOG 0.10.0.

## Mechanism (confirmed from the code)

The guess (Windows handle inheritance) holds, in this form:

1. `crates/haetty-pty/src/win/console.rs`, `Console::start`: `pipe()` makes the program's three pipes with
   `CreatePipe(.., null, ..)` (not inheritable). Lines 43 to 47 then set `HANDLE_FLAG_INHERIT` on the three child ends
   (`in_r`, `out_w`, `err_w`) with `SetHandleInformation`, because a `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` needs
   inheritable handles. `create_process` (`win/mod.rs`, `AttrList::new`) lists exactly those three, so ssh.exe itself
   inherits no other handle; the explicit handle list is already there. The three ends stay inheritable until
   `take_and_close` (lines 49 to 51) after `CreateProcessW` returned. That is the moment.
2. In that moment, any other thread of the same process that creates a process with `bInheritHandles` true gets a
   copy of every inheritable handle of the process, no list involved. `std::process::Command::spawn` always does
   (and holds no lock against a raw `CreateProcessW`). Such starts in the window process: `Spawned::start_with`
   (`haetty-proto/src/client.rs`, every bridge and link that has no console), `start_daemon`, `hosts::output_within`
   (ssh -G, tailscale), `coord::start_window`, `links::spawn`, the updater, and every other tab's bridge start.
3. The program that got a copy of `out_w` or `err_w` holds the write end: the reader of the link's stdout never sees
   end-of-file after ssh.exe ended, until that program ends. The Unix twin is the fork-with-open-descriptor family of
   `5c6bda8`.
4. Evidence: `docs/history/2026-12-06-pw5.md` (F1): `examples/console_inherit.rs` measured 235 of 2,000 rounds late
   with three starting threads, 0 with one mutex around both kinds of start, 0 without the threads. The tests had one
   start lock (`haetty_testkit::platform::starting`, `735e1cb`); the product had none, which this stage adds.
5. Not the cause: the ConPTY spawn of a local tab (`spawn_child` passes `bInheritHandles` false, `stdio` none), the
   pseudoconsole pipes (`Console::open`, not inheritable), `keep_standard_handles` (clears inheritance of the
   standard handles before the daemon/window start).

A start that *the link's ssh.exe* makes cannot take the other direction: its handle list stops at its three ends.

## The fix

The handle list is already the standard remedy for ssh.exe; what was missing is the other side, because the list
needs inheritable handles and those exist in the process for a moment. A sound removal of that moment (a suspended
child plus `DuplicateHandle` into it) cannot set the child's standard handles without writing its PEB, so the choice is
the lock discipline the tests used:

- `crates/haetty-pty/src/serial.rs` (new): `starting()` returns a guard of one process-wide mutex (poison ignored);
  `SpawnSerial::spawn_serial` on `std::process::Command` takes it on Windows only around `spawn` (on Unix it is
  `spawn`). The guard is held only while the process is created, never while it runs.
- `Console::start` takes the guard before its first pipe and keeps it until its own copies of the child ends are
  closed (the function's end; the pipes drop before the guard).
- Product starts moved to `spawn_serial`: `Spawned::start_with` and the Windows start of the daemon
  (`haetty-proto/src/client.rs`), `hosts::output_within`, `coord::start_window`, `links::spawn`, the updater's
  restart start (`updater.rs`). `haetty_core` re-exports `SpawnSerial`. The Unix start of the daemon is untouched.
- Lock order: `starting()` is innermost; `haetty_testkit::platform::starting` is taken before it where both are.

Choices made: one lock instead of a per-handle list in `std` starts (std offers no hook); the lock is in haetty-pty
because `Console::start` lives there and every crate depends on it.

## What it does not cover

- Starts left on plain `spawn`: the updater's last two restart starts (`updater.rs` 368 and 376, the process ends
  right after), `run.rs`, `mcp.rs`, `mergecli.rs`, `remote_install.rs` (command modes of their own process, which
  never run beside a `Console::start`), `haetty-cc` and `haetty-daemon` (no `Console::start` in those processes),
  test code. A new `Command` spawn in the window process has to use `spawn_serial` (pitfalls line added).
- A program started by something that is not this process (a shell, a tab's program) never sees these handles.
- Other crates' inheritable handles (a library creating its own) are not handled; none known.
- `examples/console_inherit.rs` is unchanged; its `race` mode starts through plain `Command` and so, with the
  product lock now inside `Console::start`, measures half of the race; see docs/code/haetty-pty.md.

## Tests

- Linux (run): `serial::tests` (four: two starts never overlap, a start waits while another is in its moment, a
  panic does not lock others out, `spawn_serial` starts a program).
- Windows (cfg(windows), NOT run, only cross-compiled): `win::console::tests::a_program_started_at_the_same_time_does_not_keep_the_link_open`
  (three threads start a long-living fake through `spawn_serial` in a loop while 60 consoles start, end and read their
  program's standard output and error to end-of-file within 3 s; with the lock this should always pass, without it
  the PW5 figure suggests about 12 % of rounds fail, so a fail of the unlocked variant is probabilistic, not
  deterministic) and `a_console_start_waits_for_a_start_that_is_under_way` (deterministic: `Console::start` does not
  complete while a `starting()` guard is held).
- The first of the two has another shape since 2026-12-29: see "The start-lock test, bounded" at the end.
- No PowerShell twin: no existing e2e script measures this.

## Assumptions

- `std::process::Command::spawn` on Windows uses `bInheritHandles` true and takes no lock shared with raw calls
  (read from std's behaviour as the PW5 record measured it, not from this machine's std source).
- Holding a mutex across `CreateProcessW` is short (a few ms), so no start is noticeably delayed; not measured.

## For the Windows PC

1. `cargo test -p haetty-pty --target x86_64-pc-windows-gnu` (or `tools\gate.ps1`): the two new console tests.
2. `console_inherit lock 2000` and `none 2000`: 0 late, as before (the product lock does not change them).
3. The `-Window` half of `ssh.ps1` and a remote tab opened while hosts are probed: the link ends within a second when
   ssh.exe is ended.

## On current main, 2026-12-29 (Windows PC)

Branch `windows/2026-12-29-sshlink-r`: `main` at `f3ff0553` with this branch merged in.

- Four starts of the window process that the first version missed or that `main` gained since go through `spawn_serial`
  now: `haetty_cc::gitview` (the Git screen and the diffs), `githubs::run`, `shells::run` and `app_lessons::git_text`.
  "`haetty-cc` ... no `Console::start` in those processes" above was wrong for `gitview`: the window calls it.
- Run on Windows: `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test -p haetty-pty --lib` 18
  passed, both new console tests among them; `cargo test --workspace --lib --bins`: every test
  passed but `reftest::reference_frames`, which fails on `main` too (33 `layout-*` frames not recorded for Windows yet).
- `examples/console_inherit.rs`, late rounds of 2,000: `none` 0, `lock` 0 (764 starts beside).
- Not run: a remote tab against a real host (point 3 of the list above).

## The start-lock test, bounded, 2026-12-29 (Windows PC)

`a_program_started_at_the_same_time_does_not_keep_the_link_open`, commit `20213289` on
`windows/2026-12-29-win-old3-fix`.

- Why: its three threads started a fake that lives 20 s every 5 ms, without a limit, and ended none before the test's
  end. The slower the machine, the more there were: 1,911 of them held 14.6 GB, and 0.2 GB of commit headroom was left.
  Do not run the older form (`3a3d166a` without `20213289`).
- Now: in each of the 60 rounds three threads start at most 12 programs each, beside the console's start, and end them
  with the round, also when it fails. So at most 36 live at once. The program is `ping.exe`; copies of the recording
  fake collided on one file and crashed. At the end the test looks by process id that none is left.
- It still finds the defect: with `spawn` in place of `spawn_serial` it failed 3 of 3 times, each in the first round;
  with the lock 3 of 3 passed. None left in all six, and never less than 21 GB of headroom.
