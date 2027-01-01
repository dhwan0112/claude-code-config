# `orch slot run` and `mcp install` start their program without a new console window (2027-01-01)

Branch `windows/2027-01-01-no-console-children`, on batch 15 `b20913aa`. No protocol change, no screen, no protected
file. Windows only.

## What was wrong

Found by reading, by two readers, with the callers followed. It was not measured before the fix: the new console goes to
the default terminal, so the run itself could put a window on the desktop in use.

- The release `haetty.exe` is a program with a window and starts without a console. A console program it starts without
  `CREATE_NO_WINDOW` gets a new console with a window. haetty attaches to its parent's console only when its own output
  has no place.
- In a tab, `haetty` is the console stand-in in the proxy folder. It hands the real program a pipe when the output is
  the terminal. So in a tab haetty never attached, and `haetty orch slot run R -- COMMAND` gave COMMAND a window, as
  typed by a person and as started by Claude Code's Bash.
- `haetty mcp install` and `uninstall` did the same when Enter came from a pipe or a file. Typed in a tab and answered
  there, they took the tab's console and were right.
- Not affected: the real `haetty.exe` in a terminal outside haetty with its output not redirected.

## What changed

Both go through `hosts::on_the_callers_console`: take the parent's console, and where there is none, or it has no window,
start the program with `CREATE_NO_WINDOW`. The program's three standard streams stay the ones haetty was given. That
includes `NUL`: otherwise a program that reads its input could wait for the console's keyboard.

In a tab haetty and COMMAND are now on the tab's console, so Ctrl+C reaches them directly, not only through the
stand-in's end. What is left running is ended by the job, as before. The slot's lease is not given back on Ctrl+C, and
was not before: reclaiming frees it.

The list of starts without a flag in `hosts.rs` no longer names the two: they have no exception now.

## The other reasons on that list

Read with the same question, whether the reason holds behind the tab's stand-in. Nothing else was changed.

| Start | Reason as written | Read |
| --- | --- | --- |
| `haetty-cc/proxy.rs`, `main` | the real claude, on the console of the tab that called it | Holds for the tab's `claude.exe`, which is the console program. Not for `haetty claude-proxy` typed in a tab: the windowed program runs it. The file is protected and was not touched. |
| `haetty-headless/shim.rs`, `main` | a console program: its child gets the same console | Not for a release `haetty.exe`: it is windowed and gets no console. No window comes of it. |
| `links.rs`, `open` | the program the tests name in `HAETTY_LINK_OPENER` | Says nothing about the console. A stand-in that is a console program gets a window. Only tests set it. |
| `coord.rs`, `updater.rs` (three) | `haetty.exe`, a program with a window of its own | Holds for a release build. A debug build is a console program. |
| `remote.rs`, `bridge_command` | `remote::check` hides it; the window starts it on a console of its own | Holds: `bridges.rs` opens a console without a window or uses `CREATE_NO_WINDOW`. |
| `haetty-proto/client.rs`, `daemon_command` | `DETACHED_PROCESS` | Holds. |
| the rest | not on Windows, or tests and tools | Holds. |

## Checks

Windows, on a desktop that nobody sees, with two watches: Windows Terminal starts in the event log, and new console
windows on the desktop in use. Both were 0 in every run.

- `child_console.rs`, 3 of 3, with a debug `haetty.exe` marked as windowed, and again with the release programs. The same
  result in both:

  | Started | The program's console | Its input |
  | --- | --- | --- |
  | both, from a program without a console | no window, alone on it | ended |
  | both, by the tab's `haetty.exe` on pipes, as Claude Code's Bash does | no window, alone on it | ended |
  | `slot run` in a tab, as typed | the tab's, shared, window hidden | ended |
  | `mcp install` in a tab, Enter from a pipe | the tab's, shared, window hidden | ended |

- `claude` was a stand-in in every case. The real one was not started.
- The code before the fix was not run with these tests, because it could open a window on the desktop in use. So the
  tests have not been seen to fail.
- fmt and clippy clean. All tests of `haetty-gui` (unit tests and every test file, debug build): 1657 passed, 0 failed, 23
  ignored. No process was left.

## The independent read

It found nothing that had to be fixed before the push. It added:

- Measured: with standard handles given explicitly, `NUL` stays `NUL` after `AttachConsole`; only handles that are null
  become the console's. A start without explicit handles was not measured.
- By reading: both tests would fail on the code before the fix. The part that checks every standard stream probably
  would not by itself.
- The tab test inherits `HAETTY_ORCH_ITEM` and `HAETTY_PROXY_DIR` if the caller has them. Without
  `haetty-headless.exe` beside the program it prints one `NOT RUN` line and passes. Neither was changed.

Not checked: the tests failing on the old code, Ctrl+C in a tab, and a real `claude`.
