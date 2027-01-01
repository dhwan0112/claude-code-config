# git.ps1: a link opener without a console (2027-01-01)

Branch `windows/2027-01-01-e2e-no-new-console`, on `windows/2027-01-01-test-root-false-home` `b11d786f`. One Windows
script and documents only. No Rust, no protected file.

## What was seen

`git.ps1` ran once on a hidden desktop with a release build of the fifteenth trial merge (`b20913aa`; the script is the
same file there, on `main` `bedb93d2` and on `b11d786f`). Its five parts passed. The check `terminal-starts.ps1` after
it failed: the event log `Microsoft-Windows-AppModel-Runtime/Admin` held one container and two processes of the Windows
Terminal package, made 24 s after the start of the run. Both processes were gone within a second. A watch of the
desktop in use, which looked 519 times with gaps of at most 127 ms, saw no new console or Windows Terminal window.

Not shown: who started it. The log names no starter, and a push hook of another worktree ran unit tests at the same
time. The log reached back only an hour on that day, so earlier runs of `git.ps1` (2026-12-29, 2026-12-31) can no longer
be asked.

## What was read

- The part `hubs` sets `HAETTY_LINK_OPENER` to `opener.exe`, and that was a copy of the fake `gh.exe`, built with
  `-OutputType ConsoleApplication`.
- `open` in `crates/haetty-gui/src/links.rs` starts the program of `HAETTY_LINK_OPENER` with no creation flag.
- The release `haetty.exe` is a program without a console. A console program that such a parent starts without
  `CREATE_NO_WINDOW` or `DETACHED_PROCESS` gets a new console of its own, and Windows may hand a new console to the
  default terminal.
- `hubs` opens one link in a run, and the log held one start.
- The first reading, that the fake `gh` starts `git.exe` without `CreateNoWindow`, does not fit: the window starts `gh`
  and `glab` with `CREATE_NO_WINDOW` (`githubs.rs`, through `hosts::without_console_window`), so the fake has a console
  without a window and its `git.exe` shares it.

This is a reading, not a demonstration. The unchanged script was not run a second time, because that run may put a
window on the desktop of the person at the PC.

## What changed

`git.ps1` builds `opener.exe` by itself from the same source with `-OutputType WindowsApplication`, as `links.ps1`
builds its own opener. `gh.exe` and `glab.exe` stay console programs.

## After the change

One run of the changed `git.ps1` (commit `d0cfa899`), the same release build and the same script tree otherwise, on a
hidden desktop with no test or hook of another worktree beside it: its five parts passed, the link step among them,
`terminal-starts.ps1` exit 0, no entry of the Windows Terminal package in the event log, no window seen.

After the change 0 starts in 1 run; before it 1 in 1. Two runs are no demonstration. A log of process starts that
looked every 0.1 s caught the fake `gh.exe` twice and the opener never: the opener lives shorter than a look, so its
time is not known for either run.

## The same form elsewhere, by reading

Places where the program starts another program on Windows with no creation flag and outside a tab's pseudo console:

| place | what it starts | stand-ins in the scripts |
|---|---|---|
| `haetty-gui/src/links.rs`, `open` | `HAETTY_LINK_OPENER` (for tests) | `git.ps1` (this change), `links.ps1` (already without a console) |
| `haetty-cc/src/proxy.rs`, the start of the real `claude` | `claude` found on `PATH` | `proxy.ps1` writes a `claude.cmd`; with a release `haetty.exe` as `-Exe` it has the same form. Through `haetty-headless.exe`, a console program, it is harmless. `proxy.ps1` was not run and is not changed here |
| `haetty-gui/src/orchcli.rs`, `haetty orch slot run` | the command given | none; no script runs it |
| `haetty-gui/src/mcp.rs`, `claude mcp add` and `remove` | `claude` found on `PATH` | none reaches the start |

The other stand-ins that are console programs (`gh`, `glab`, `ssh`, `tailscale`, `git`, a fake `claude` in a tab) sit
behind starts that give the flag or run in a pseudo console. The scripts' own `ProcessStartInfo` starts without
`CreateNoWindow` all have a console program as parent, which shares its console. `Start-Process` without
`-WindowStyle Hidden` starts `haetty.exe` in ten places: no console with a release build, a console of its own with a
debug build.

The last two rows of the table are about the program, not the scripts. They are listed for a second reading and are
not judged here.
