# What missed its tab's close is ended some seconds later, on Windows (2027-01-01)

Branch `windows/2027-01-01-close-ends-what-stayed`, on `main` `78f8338f`. The merge is the person's.

## Why

Windows tells a closing console's programs that it closes, but only those connected at that moment. A program that is
just connecting, or that another program is just starting, never hears of it: it stays for good, without a window,
with its console host. This was measured on 2026-12-07 and left unfixed in that stage by the person's decision
(`2026-12-06-pw5.md`, "The close race"). Found since: a waiting session that is closed right after it was started
leaves its program far more often, because `start_held` answers without the thread snapshot that holds `create`'s
answer back; and what is left was still there after 180 s and after the daemon's end. The person decided on 2027-01-01
(waiting item 193: "193 (가) 승인", relayed by the coordinating session): end only what stayed hidden.

## What it does

`PtyOptions::end_missed_close`, set by the daemon to 6 s for every session. The close is as before and does not wait.
A thread then ends the programs in the session's job that still name the closed console, once nothing on that console
has finished for 6 s. It is E3-plain of `2026-12-06-pw5-reports.md` with a clock that starts again. The rules are in
`docs/code/haetty-pty.md` (`win/missed.rs`).

## The first form was wrong

The first form (never pushed) counted one 6 s from the close, because Windows gives a program 5 s. That holds for one
program only. The SB session's review found that Windows tells the programs of a console one after the other, the
newest first, each with its own 5 s. Measured on that form, both console hosts alike, times from the close, one run each:

| programs on the tab | without the change | first form | now |
|---|---|---|---|
| two that take 4 s | told at 0 and 4.0 s, both finish, 8.0 s | the second cut off at 6.0 s | both finish, 8.0 s |
| three that take 3 s | told at 0, 3.0, 6.0 s, all finish, 9.0 s | the second cut off, the first program never told | all finish, 9.0 s |
| three that take 4 s | all finish, 12.0 s | as above | all finish, 12.0 s |
| two that hold 20 s | Windows ends them at 5.0 and 10.1 s | the second ended at 6.0 s | as without the change |

A tab with a shell, Claude Code and a helper server is of this kind, so the first form would have ended programs that
had missed nothing.

## The clock

- It starts again when a program that was on the console at the close ends. That is when the next one is told, and not
  before: a program that lets go of the console while it is being told (`FreeConsole` after 1 or 4 s, both hosts, one
  run each) is ended by Windows at 5.0 s all the same, and the next one is told only then. A rule that also started the
  clock at a letting go was written first and taken out again: no test failed without it, and the measure showed why.
- Those programs are listed just before and just after the close and never again. The list decides only when the clock
  starts again; what is ended is what names the console at the end of the wait, so a program that was not connected
  yet at the close, which is the one this is for, is not missed.
- It starts again at most once for each listed program. With N programs that hold their close to the end the wait is
  over at most 5 N + 6 s after the close: 11 s for one, 16 s for two, 21 s for three.
- By reading: the list, the job and every handle opened belong to the thread's value and are closed with it, also when
  the thread cannot be started. No count of handles over many closes was made.

## How the console is known, and what can go wrong on another Windows

`NtQueryInformationProcess`, class 49, is undocumented, and so is the meaning of its lowest bit. Seen on this PC
(Windows 11, both console hosts) before any code was written: a program on a console gives its host's id with the bit
set; a program that let go of its console, or was started without one, gives a number that no process can be opened by,
also with the bit; **a window's program gives its parent's id, without the bit**. The parent is the tab's shell, itself
a child of the daemon, so a rule of "the host is our child" alone would have ended an editor opened from a tab.

An answer without the bit, a failed call and a zero end nothing. If another Windows set the bit for a window's program
too, the number would still have to belong to a process that is `conhost.exe` or `OpenConsole.exe`, that this process
started, and that started while the closed console was being opened. The shell is none of the first and not within the
last. If the bit, the number or the class changed in another way, a check fails and the program is left, as before this
change. So the worst that a changed answer does is that programs are left. What would still end a wrong program is an
answer that names, for a program without our console, exactly this console's host; nothing seen or known gives one.

**Which host is the closed console's.** Three ways were compared:

- The value behind `HPCON`. Its third part is the host's handle on both hosts (read on this PC; the shape is that of
  `ConptyPackPseudoConsole` in `conpty.h`). One more undocumented thing, and memory of another library to read.
- The children of this process before and after the opening. Documented, but two lists of all processes for every tab.
- **Taken: the time.** The host has to have started between the moments just before and just after the call that opens
  the console; openings wait for each other in this process. It needs process start times only, which are documented,
  and no list. Measured, 60 openings of each host: the start was 0.5 to 3.0 ms after the first moment and at least
  2.3 ms before the second, never outside. A Windows with coarser start times, or a clock that is set during those
  milliseconds, would put the start outside, and then the session is left alone.

This replaced a list of the hosts of open sessions, which could miss one (a session without a job, a first program that
had ended) and so take an open tab's console for a closed one.

## Choices made

- **The job's limit is given up at the close, before the wait.** A daemon killed in that time takes nothing along that
  was meant to live on.
- **A session without a job is left alone.** The other programs on its console cannot be seen, so neither can their turn.
- **Not `end_grace`.** It ends the whole job, also an editor opened from the tab, and waits inside the close. The panel
  program keeps it unchanged.
- **Not the tab's own program if it names no console** (E1 of the old report). That would cover a program stuck in a
  failed start behind a system dialog, and would also end a window's program that is the tab's own.
- **`health_sample` is not touched.**

## What a person can meet

What a program on the tab starts while it handles the close, such as a clean-up or a hook at the end of a session, is not
told of the close either. Before, it ran to its own end. Now it is ended if it still names the closed console when
nothing listed at the close has ended for 6 s. This follows from the person's answer: for Windows and for haetty it is
the same case as the program that stays for good. By reading and from the measures above; not tried with a real hook.

## Not covered

- **Another time limit in Windows.** The 5 s are the default of a setting of Windows (`HungAppTimeout`, which
  `SPI_GETHUNGAPPTIMEOUT` reads). On a PC where it is set above 6 s, a program that takes longer than 6 s to finish, and
  those that wait behind it, are ended at 6 s. The value is not read: that the close follows it is what the
  documentation says, and measuring it would have meant changing the setting of the PC in use.
- **A daemon that ends first.** It ends by itself 10 s after the last tab and the last client are gone. Closing every
  window at once is covered as long as the programs finish within about 4 s: measured, 50 waiting sessions closed at
  once, 0 left after the daemon's own end. When programs on the same tab take longer, the clock runs past the daemon:
  measured, ten tabs with two programs each and some started at the close: holding 2 s each, 29 `cmd` after 1 s and 0
  after the daemon's end; holding 4.5 s each, 28 left. They stay as before this change; nothing is ended wrongly. A
  daemon that waits for the closes under way would meet the 15 s that an update waits for it, and is not part of this.
  A daemon that is killed or crashes ends nothing more either.
- **A program outside the job on the tab's console** (by reading: an elevated one that `sudo` starts there) is not in
  the list. If it holds its close, and the next as well, for more than 6 s together, those still waiting are ended.
- A program behind the error dialog of a failed start, and a console host that no program names (6 of 51 in the old
  Git Bash counts).
- The real Claude Code and the installed haetty were not run.
- Linux and macOS: the option is not read there.

## Checks (Windows PC, 2027-01-01, debug builds, hidden desktop, below normal priority)

Programs that stayed, sessions closed at once after their start, counted 8 s after the last close:

| how started, program | sessions | before | now, after 1 s | now, after 8 s |
|---|---|---|---|---|
| `start_held`, `cmd` | 100 | 74 left | 58 processes | 0 |
| `start_held`, `powershell` | 50 | not counted for this number | 14 | 0 |
| `create`, `cmd` | 50 | not counted for this number | 0 | 0 |
| `create`, `powershell` | 50 | not counted for this number | 0 | 0 |
| `start_held`, `cmd`, then the daemon's own end after 10.0 s | 50 | not counted for this number | 54 | 0 |

- `cargo test --workspace --lib --bins`: 2336 passed, 0 failed, 22 ignored. `cargo test -p haetty-daemon -p haetty-core
  --tests`: 287 passed, 0 failed. Clippy for Linux on `haetty-pty` and `haetty-daemon`: clean.
- Each check switched off on its own makes a test fail: the clock that starts again, the lowest bit, the host's image
  name, its parent, its start time, and the ending itself. Not switched off: the job membership of an opened process
  (it guards against an id used again between the list and the opening).
- The closes of slow programs (the table above) ran on this form, both console hosts. The ten tabs with slow programs
  and a daemon that ends first ran before the rule about letting go was taken out, and not again.
- A test reads the daemon's `idle_exit` from its source and keeps it at least 3 s above the 6 s.
- Not checked by a test: that the daemon's own sessions end such a program. The test of `haetty-pty` sets the option
  itself; the daemon's were counted by hand (the table above).
- Nothing was run on Linux or macOS. No window was shown on the desktop in use.
