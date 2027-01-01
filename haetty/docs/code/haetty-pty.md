## haetty-pty

Pseudo-terminal layer for haetty: one interface (`spawn`) over two very different OS facilities.

### `crates/haetty-pty/examples/close_race.rs`

A measurement on Windows of what a console closed in its session's first moments leaves behind (stage PW5's record). The gates build it and never run it.

```text
cargo run --release -p haetty-pty --example close_race --target x86_64-pc-windows-gnu -- \
    [RUNS] [DELAYS_MS] [WAIT_MS] [each]
```

- For each delay of `DELAYS_MS` (comma separated; default `0,5,10,12,15,20,25,30,40,50,75,100`) it starts `cmd.exe /c "ping -n 60 127.0.0.1 > nul"` in a session `RUNS` times (default 10), on Windows' own console host and then on the embedded one. It closes the session's console that long after `haetty_pty::spawn` returned, the way haetty closes a session: a thread reads the output to its end, the input's end goes, the console closes and the session gives its job up.
- `WAIT_MS` (default 1000) after each close it looks at what is there.
- One row per host and delay: `latest ms` (the latest a close really came), `took ms` (the longest a close call took), then the closes by what they left:
  - `ended`: the program was ended by its console's close (0xC000013A), nothing stays;
  - `not started`: the console was gone before the program had connected to it (0xC0000142), nothing stays;
  - `close lost`: the program still runs;
  - `child left`: the program ended, and a program it was starting or the console host stays;
  - `other`: another exit code, nothing stays.
- `each` adds one line per close and names every process that close left, by PID and start time (a FILETIME number).
- What a close left is ended before the next session starts, through handles this program holds: the session's program, then what that started, then the console host if it has not left by itself within 3 s. The last lines say how many were ended and whether anything this run started still runs (exit code 1 then).
- A run cut off during a session leaves nothing (the session's job ends it); cut off while a lost close is looked at, it leaves that close's programs (measured once: its `cmd.exe` ended by itself 55 to 60 s later).
- It sets `SEM_FAILCRITICALERRORS` in its own error mode, which the session's programs inherit, and refuses to run without it: a program that fails to start then ends with 0xC0000142. Under an error mode without the bit (a haetty started from Explorer) that program waits behind a system "Application Error" dialog instead; this program never shows that dialog and does not measure it.
- The embedded console host is written to this run's test folder (`HAETTY_TEST_TMP`, default `%SystemDrive%\haetty-test`), never to an installed haetty's.
- It measures the PTY layer's close in a session's first moments: a close that haetty-core or the daemon holds back, and a program started later in a session's life, are not in it.

### `crates/haetty-pty/examples/console_inherit.rs`

A measurement on Windows (stage PW5's item F1, the record): whether a program that `std::process::Command` starts while `Console::start` starts its own keeps that program's pipes open after it has ended. The gates build it and never run it.

```text
cargo run --release -p haetty-pty --example console_inherit --target x86_64-pc-windows-gnu -- [MODE] [ROUNDS]
```

- `MODE` is `race` (the default), `lock` or `none`. Three threads start `PING.EXE -n 2 127.0.0.1` (about a second) through `std::process::Command`, without a window, each keeping at most eight running (`none`: no threads).
- `ROUNDS` times (default 2000) the main thread opens a console on Windows' own host, starts `PING.EXE -n 30 127.0.0.1` on it, ends that program by its handle and reads its standard output. A round is late when that output has not ended one second after the program was gone.
- With `lock` every start of either kind takes one mutex, so none happens inside another. Since 2026-12-19 `Console::start` takes the product's own lock (`starting()`), so `race` takes the lock on the console side only and the threads' `std` starts do not: run `lock` and `race` again on Windows only after the threads' start is changed to `spawn_serial` (the example is unchanged).
- The last line names the mode, the rounds, the threads' starts, the late rounds, the rounds whose output had not ended 16 s after, and the latest end. Exit code is 1 when a round was late. It writes no file.
- After the last round, what it started has ended when it returns. An error (exit code 3: no console, a program not started, or one not gone 10 s after its end) returns at once; the threads' `PING.EXE`s (about a second each) and a program that was not gone (up to 30 s) are left to end by themselves.

### `crates/haetty-pty/src/lib.rs`

- Unix: a classic PTY pair (via `portable-pty`). Bytes pass through unchanged.
- Windows: ConPTY. The in-box console host (conhost) sits between the child and the terminal, re-renders the child's output and does not pass everything on (mouse-mode requests on older builds, APC strings, kitty keyboard negotiation). Microsoft ships a newer, out-of-band ConPTY (`conpty.dll` plus `OpenConsole.exe`, MIT-licensed, NuGet package `Microsoft.Windows.Console.ConPTY`) and haetty prefers it: a copy given by `HAETTY_CONPTY_DLL` or placed next to the executable, else the copy embedded at build time (feature `embedded-conpty`, on by default), else the in-box host. `portable-pty` cannot choose the DLL or the creation flags, so the Windows backend (`win/`) talks to the ConPTY API directly.
- Flags: `0x8` meant `PSEUDOCONSOLE_PASSTHROUGH_MODE` in older declarations but is `PSEUDOCONSOLE_GLYPH_WIDTH_GRAPHEMES` in current ConPTY headers, so haetty never sends it to the in-box host and only sends glyph-width flags to the out-of-band one.
- `PtySize`: pixel sizes are advisory (Unix `TIOCSWINSZ` carries them, ConPTY ignores them).
- `CommandSpec::env`: changes applied on top of the parent's environment, in order; `None` removes the variable.
- `GlyphWidth` (Windows only) is how the out-of-band ConPTY measures text width; the in-box host ignores it. `Graphemes` (default) is closest to libghostty-vt's own measurement; `HostDefault` sends no width flag.
- `PtyOptions` knobs are ignored where they do not apply. `conpty_sideload` (Windows): look for `conpty.dll` in `HAETTY_CONPTY_DLL` or next to the executable first. `conpty_embedded` (Windows): otherwise use the copy embedded in the binary, written once to `%LOCALAPPDATA%\haetty\conpty\<version>`, if built with `embedded-conpty`. `conpty_dir`: the folder the embedded copy is written to (`<dir>\<version>`) instead; an instance's own state folder, so dev and test instances leave the stable one's alone. `end_grace` (Windows; `None` by default, which is what every tab has): when the session's control is dropped while its program still runs, the pseudo console is closed as always and the drop then waits, looking every 20 ms, until the session's job is empty; what still runs after the grace is ended through the job (`TerminateJobObject`, exit code 1), or, where the session has no job, the program alone through a handle of its own (`TerminateProcess`). This is for a program that was still connecting to the console when it closed and so missed the close for good. A program that had ended before the drop is not followed: what it started stays, as after a closed tab. The drop blocks for at most the grace. `end_missed_close` (Windows; `None` by default, 6 s for every session of the daemon; not read where `end_grace` is set): the drop closes the console and returns; a thread then ends, through handles, the programs that missed the close, once nothing on that console has finished for that long (`win/missed.rs`), and nothing else.
- `ExitStatus::signal` is Unix only: the terminating signal, if any.
- `SYSTEM_CONSOLE_HOST` starts a `PtyControl::describe` text when the session runs in Windows' own console host (`conhost.exe`) because the shipped ConPTY could not be written or loaded; `is_system_console_host` tests for it.
- `PtyControl` (resizing and backend information) is kept apart from the byte streams so it can live on another thread. `describe` is for logs and the status panel, e.g. `"unix-pty"` or `"conpty embedded 1.25.260930003 flags=0x8"`. `hangup` is SIGHUP on Unix, for a session that ends while a write to its child is blocked (the child does not read), which keeps the terminal open; on Windows it does nothing (closing the pseudo console ends the child).

- Ctrl+C on Windows: the byte `0x03` written to a session becomes a Ctrl+C event of its console when the program there has not asked for raw keys, and each process drops that event while its own "ignore Ctrl+C" attribute is set. A process started with `CREATE_NEW_PROCESS_GROUP`, as haetty starts its daemon, has the attribute, and what it starts inherits it. `let_programs_take_ctrl_c` therefore clears it once per process, before the first program is started on a pseudoconsole (sessions and `Console::start` alike). It changes the calling process too: the daemon as haetty starts it has no console, so no Ctrl+C reaches it (one started by hand in a console gets it, as any program there), and the event of one pseudoconsole goes only to the processes on it.

### `crates/haetty-pty/src/macproc.rs`

macOS only: what Linux reads from `/proc`, for the other crates (`haetty-daemon`, `haetty-gui`, `haetty-update`).
- `info(pid)`: parent, user, start time (microseconds since 1970), program name, process group, the group in front of its terminal (`front`, 0 for none), the controlling terminal (0 for none, where the kernel says `0xffffffff`) and whether it is stopped; `None` for an ended process, one not reaped yet included, and for another user's process. `ended(pid)` is true only when the kernel says there is no such process (`ESRCH`), so another user's process counts as running.
- `args(pid)` reads `KERN_PROCARGS2`, which holds the arguments and the environment together; callers take only the part they may use. The arguments start at the next multiple of 8 bytes after the program's path (`PATH_ALIGN`, measured on macOS 15), so an empty first argument is kept and does not pull the first environment entry in. When the first argument has a space and is not the program's name, the program wrote a title over its arguments, and perhaps over the environment after them: then only that title is given. A title without a space is not recognised.
- `name(info)`: macOS gives a script the name of its shell (`bash`) where Linux gives the name of the script file. For a shell started with an absolute path whose first argument is the absolute path of a file that starts with `#!`, the file's name is returned; `/bin/sh`, which hands over to `bash`, is `sh`. `/bin/sh /path/script` typed by hand looks the same and gets the script's name too.
- `exe`, `folder`, `usage`, `pids`: the program file, the working folder, processor time and resident memory, all process ids.

### `crates/haetty-pty/src/unix.rs`

- The slave side is closed in the parent, or the master never sees EOF after the child exits.
- haetty uses its own reader and writer on copies of the master descriptor, not `portable-pty`'s: its writer writes `"\n"` and EOF in `Drop` with a blocking `write_all`, which never returns once the child is gone and left its input queue full (a closed session kept its writer thread, stage P1).
- The master is non-blocking; reader and writer both wait in `poll` on it and on the close pipe, whose write end the control holds. When the control is dropped (the session ended), a waiting read returns end-of-file and a waiting write fails, the master's last descriptor closes and the kernel hangs up the child's terminal.
- macOS fails a write with `EIO` as soon as the program has gone, before the control is dropped; the writer reports it as `BrokenPipe`, as a closed terminal. Its signal names end in the number (`Hangup: 1`); `ExitStatus::signal` drops it.
- `O_NONBLOCK` is set on the master's open file, shared by all its copies. The close pipe's two ends are close-on-exec.
- On drop of the control the child gets SIGHUP; input the child never read is discarded to spare it a queue of stale input.
- Tests: output still arrives and input still reaches the child; the stage P1 regression (a write blocked on a child that never reads, and the writer's drop, return once the control is dropped; the test puts the terminal in raw mode first because a canonical-mode terminal discards input it has no room for); a read on a silent child returns end-of-file after the control is dropped and the child then gets its hangup.

### `crates/haetty-pty/src/win/console.rs`

A pseudoconsole that carries no session (design/14 §14.8, decision 20): the console of a program whose standard input, output and error are pipes.

- `ssh.exe` asks for a password, a passphrase or a host-key answer on its console and never on its standard handles, so the `ssh.exe` of a bridge needs both.
- The console shows no window and the process that opens it is not attached to it.
- Closing it ends the programs still on it by its host's rules: one that does not leave when told (`ssh.exe` waiting at a question) is ended five seconds later. A program that is to go at once is ended by its handle first (`ConsoleProgram::end`) and its console closed after it.
- `Console::open` chooses the host as a session's is chosen and returns the console with what its programs write on it (to be read to its end: its host waits for a reader) and where the keys for them are written (to be kept open: its host takes the end of that pipe for the end of the console).
- `Console::start` starts a program on the console with three new pipes as its standard input, output and error. Of this process's handles it inherits those three ends and no other. It holds `starting()` from before it makes the three ends inheritable until it has closed its own copies of them, so no program that this process starts through `SpawnSerial::spawn_serial` (or another `starting()`) starts inside that moment and inherits the ends.
- `ConsoleProgram` is held by its process handle: the same process whatever became of its PID. `end` ends it and waits at most `wait`; `exit_code` is available once it has ended.
- `starting()`, `Starting` and `SpawnSerial` are re-exported from [haetty-startlock](haetty-startlock.md), which says what the lock is for and its rules. Product starts through it: `Spawned::start_with` and the Windows branch of `start_daemon` (haetty-proto), `hosts::output_within`, `coord::start_window`, `links::spawn`, the updater's restart start. Starts it does not cover (the restart path's last two, `run`, `mcp`, `mergecli` and the other command modes, which never run beside a `Console::start`) are listed in the record 2026-12-19-windows-ssh-link.md.
- Tests start programs on the console in the way that no other program of the test process starts at that moment, because one would keep the new program's pipes open: `Console::start` holds the start lock itself, and a plain `Command::spawn` goes through `haetty_testkit::platform::starting`, which is the same lock (`one_start_lock` in `lib.rs`). `Console::start` inside `platform::starting` would wait for itself. The test that opens and closes consoles in a row runs alone in a process of its own, so the processes it starts and its handles are its own. Programs are ended by handle when a test lets go of them, a failed test too: the console's close does not end a program whose host is gone.

### `crates/haetty-pty/src/win/mod.rs`

ConPTY backend. It talks to the documented pseudoconsole API directly so that haetty can pick the ConPTY implementation and its creation flags (portable-pty 0.9 can do neither).

- Host order: a side-loaded `conpty.dll` (`HAETTY_CONPTY_DLL`, or next to the executable), the copy embedded at build time, kernel32. The former `CCTERM_CONPTY_DLL` is not read any more.
- `conpty.dll` starts the `OpenConsole.exe` in its own directory, so both files are always written together.
- `conpty.dll` exports both the `Conpty*` names (its `conpty.h`) and the kernel32 names; kernel32 only the latter.
- Glyph-width flags (`GLYPH_WIDTH_GRAPHEMES`, 0x08) belong to the out-of-band ConPTY; the in-box host gets no flags (0x8 had another meaning in older declarations).
- `install` writes `conpty.dll`, `OpenConsole.exe` and Microsoft's licence once per version to `<dir>\<version>` (default `%LOCALAPPDATA%\haetty\conpty`) and returns the DLL path. Files already present with the right size are left alone (another haetty may have them loaded). Sessions starting at the same time in one process write one after the other: the temporary file is named by the process alone; a lost race with another process that wrote the same file is accepted.
- `Job`: the job a session's program starts in, with everything that program starts. Windows ends them all when the last handle to the job closes, and this process holds the only one, so a session's programs end with a process that is killed or crashes, also those that were starting at that moment, which the closing console misses. A session closed in order gives the job up first (`Drop`), and what outlives its console then lives on as before. Two exceptions: what missed the close is ended later (`end_missed_close`, below), and a session with `PtyOptions::end_grace` (the panel program's): before the job is given up, the closed console waits for it to empty and ends what is left in it after the grace, so nothing that such a program started and left running in the job outlives it by more than the grace. That job is like every session's: no program leaves it, so a haetty daemon of another instance started from a panel program is ended with it as well.
- `win/missed.rs` ends what missed a session's close. Windows tells only the programs connected to a console that it closes; one that is just connecting, or just being started, never hears of it and stays with its console host.
  - **When.** Windows tells the programs of a console one after the other, the newest first, and gives each up to 5 s. So the time starts again whenever a program that was on the console at the close ends; the programs are listed just before and just after the close, never again, so it starts again at most once for each. After 6 s in which none did, whatever still names the console is ended (`TerminateProcess`, exit code 1). With N programs that all hold their close to the end that is at most 5 N + 6 s after the close. Nothing is waited for once the job is empty.
  - **What.** Only a program in the closed session's job for which `NtQueryInformationProcess` class 49 (undocumented) gives a console host, which is the lowest bit of the answer (a window's program gets its parent's id there, without the bit), and whose host is the closed console's: a running process that started while this console was being opened, as a child of this process, from `conhost.exe` or `OpenConsole.exe`. Consoles are opened one at a time, so no other console's host fits. Whatever cannot be read ends nothing, and a session without a job is left alone, because the other programs on its console cannot be seen. A window's program, one with a console of its own and one that let go of the console run on.
  - A process that ends before the thread is done ends nothing more. The job's limit is given up at the close, before the wait, so a daemon killed in that time takes nothing along.
- No program may leave the job (no `JOB_OBJECT_LIMIT_BREAKAWAY_OK`): the Cygwin and MSYS runtimes, Git Bash's among them, start every program outside a job that lets them, and a Git Bash tab's programs would stay behind. So a daemon of another instance started from a tab is refused the way out and starts inside the job (`haetty_proto::client::spawn_daemon`'s second try). This holds for a panel program's session too: letting its job be left was tried and undone, because a Git Bash script's programs were then all outside it (measured, `docs/history/2026-12-29-panel-prog-end.md`).
- `job_processes(root)` returns the ids of the processes now in the job of the session whose first program has the id `root`; `None` when that session has no job (it runs outside one, or it is closed).
- `spawn_child` starts the program inside the job; when that cannot be done it starts without one (it then outlives a killed daemon).
- ConPTY reads input from one pipe and writes the child's output to another; haetty keeps the other ends and closes its copies of the ConPTY's ends so EOF propagates.
- Closing the pseudoconsole ends the child's console session and makes the output pipe report EOF. Older hosts may block there until the output pipe is drained; haetty keeps a reader thread on it.
- `create_process`: with `stdio` the program's standard input, output and error are those handles (inheritable ones, and the only ones it inherits); without, it has the console's. Without explicit (invalid) std handles the child could inherit this process's instead of attaching to the pseudoconsole.
- `merged_env` applies the spec's changes to the parent's environment, keys compared case-insensitively as Windows does. `env_block` is sorted case-insensitively, `K=V\0` entries, terminated by an extra NUL (what `CreateProcessW` wants).
- `resolve_program_in(program, env, folder)` finds the executable the way a shell would: a whole path as given, a relative path with a folder part (`from_the_folder`: more than one part, no drive and no root in front) joined to `folder`, the folder the child gets (`CommandSpec.cwd`; without one, as written, which is this process's folder), otherwise each `PATH` entry with each `PATHEXT` extension. `spawn_child` and `Console::start` call it with the spec's folder. `resolve_program(program, env)` is the same without a folder. All three are public (re-exported from the crate on Windows) so that the window can ask the same question the daemon's spawn asks (`updater::named_program_missing` in `haetty-gui`); the answer for a missing program is an error of kind `NotFound`.
- `quote_arg` quotes for `CommandLineToArgvW` / the MSVC runtime.
- `build_cmdline`: batch files (npm installs `claude.cmd`) cannot be started directly; they go through `cmd.exe /e:ON /v:OFF /d /s /c "..."`, each word written for `cmd.exe` by `quote_batch_arg`.
- `quote_batch_arg`: a batch word is read twice, by `cmd.exe`, then by the program the batch file hands it to (`%*`). A word with anything but letters, digits and `#$*+-./:?@\_` goes in quotes, where `cmd.exe` takes `& | < > ^ ( )` as text. A quote in it is doubled. A `%` is written as `%%cd:~,%` (an empty piece of a variable that always exists, then the sign), so no variable's value takes its place. A line break ends `cmd.exe`'s command and cannot be written in a batch file's line at all: a run of them is given as one space.
- `ENDED_BY_ITS_CONSOLE` (0xC000013A) is the exit code of a program ended by its console's close (`STATUS_CONTROL_C_EXIT`).

### `crates/haetty-pty/Cargo.toml`

- `libc` is already in the tree through `portable-pty` (same version); it is used for `tcflush` in `hangup()`.
- Feature `embedded-conpty` (default, Windows): ships Microsoft's out-of-band `conpty.dll` and `OpenConsole.exe` inside
  the binary and uses them instead of the in-box console host.
