## haetty-testkit

### `crates/haetty-testkit/src/lib.rs`

Test isolation. A dev-dependency only; never in the binary.

- Every path a test writes or removes must lie inside this run's own temporary directory.
- That directory must not be, or lie inside, the user's real home or configuration: `HOME` (Windows `USERPROFILE`), `~/.config`, `~/.local`, `~/.claude`, `XDG_{CONFIG,DATA,STATE}_HOME`, `%APPDATA%`, `%LOCALAPPDATA%`, and the real ones a test guard script kept in `HAETTY_REAL_*` before it moved those variables into its run folder.
- Anything else panics before a byte is written.
- The run directory is `<base>/haetty-test-<pid>-<time>/`. `<base>` is `HAETTY_TEST_TMP` when set; empty or not absolute is refused, because a relative base would land wherever the test happens to run, e.g. the repository. Otherwise it is the system temporary directory on Unix and `%SystemDrive%\haetty-test` on Windows (the Windows temp directory is under `%LOCALAPPDATA%`).
- The real home and configuration directories are taken from the environment at the first call, before a test points `HOME` or `XDG_*` elsewhere, so call `run_dir` first.
- git settings given to the test process from outside (`GIT_CONFIG_PARAMETERS`, which `git -c NAME=VALUE push` hands to its hook, and `GIT_CONFIG_COUNT` with its `KEY_n` and `VALUE_n`) are taken out of its environment at the first call, because git puts them before a repository's own settings. The system's and the user's git files are not covered. Only tests do this: the product's git keeps what the person set.
- The same rules for scripts: `scripts/test-guard.sh` (Linux, Git Bash) and `scripts/test-guard.ps1` (PowerShell).

Functions:
- `norm`: lexically absolute and normalised (`.`/`..` resolved, no symlink lookups, so paths that do not exist yet work); on Windows lower-cased with `\` separators, and without a `\\?\` or `\\.\` in front of a drive or `UNC`, so that such a path is compared like the plain one.
- `base_refusal`: `C:foo` and `\foo` are not absolute on Windows either.
- `indexed_refusal`: on Windows a base in `%SystemDrive%\Users` or in `%PUBLIC%` is refused, because Windows Search adds a rule for every git repository there (`docs/pitfalls.md`). A base that cannot be made is an error; no other folder is tried.
- `root`: this run's directory (created). `run_dir(name)`: a fresh `<run dir>/<name>` for one test, emptied if it exists.
- `check`: panics unless the path may be written or removed by a test. `remove_dir_all` is `std::fs::remove_dir_all` after `check`; a missing directory is fine.
- `isolated`: makes a `Command` start its shell with nothing of the person's: `HOME` (and `ZDOTDIR`, `XDG_CONFIG_HOME`, `USERPROFILE`) in `dir`, `SHELL` the plain `/bin/sh`, `CLAUDE_CONFIG_DIR` in `dir`, and no `ENV` or `BASH_ENV`. A shell started by `script`, `bash` or `zsh` reads its start files from `HOME` (`.zshenv` always); the person's can put the folder of the installed claude first on `PATH`, and a test would then start the real Claude Code (seen on pauli, 2026-12-12).
- `wait_for(what, limit, poll)` / `wait_until(what, limit, ready)`: poll every 10 ms until the closure returns `Some(value)` / `true`, at most `limit`; past it the test fails with `what` and the limit. A wait ends at the event, so its limit is long (30 s and more) and costs nothing when the event comes; the time it took is written to the test's output (`waited N ms for WHAT (limit L ms)`, visible with `--nocapture`) so a slowdown shows before it fails. A test that asserts something did NOT happen, or that a time bound holds, keeps its own fixed wait or clock.
- `output_within`: waits for a child at most `limit`; past it the child is killed and the test fails with `what`. A test that starts a program that may wait for input (a real Claude Code started by mistake) ends instead of hanging the gate.

### `crates/haetty-testkit/src/held.rs`

Asks about and ends a program that a test knows by its process id only. Windows gives the id of an ended program to a later one, so an id read earlier can name a stranger's program: `taskkill /PID` can end it, and a check by id can call an ended program alive.

- `Held::of(pid, seen)`: `seen` is a moment at which the test's own program ran under that id. It opens the process, which keeps the id from being given away, and takes it only when it started no later than `seen`. `None` when nothing has the id or a later program does; nothing is done to that one. For an id that is looked up, take `seen` **before** the lookup: a program that started during it gives `None`, so ask again.
- `Held::told_in(file)`: the same for an id that stands first in a file; `seen` is the file's time and 20 ms more: a file is stamped by a clock that moves in ticks of up to 15.6 ms, a program's start by a precise one, so an id written at once can look older than its program. Take it right after the file was read, while the program runs.
- `Held::started_at(pid, filetime)` (Windows only): for an id that came with its start time, as in a `ProcessRow`; the two must be equal.
- `runs`: whether that program still runs. An ended program can still be opened while anyone holds a handle to it, so this is judged by the handle's signal and never by whether the id opens.
- `ended_within`, `end` (Windows only): wait for its end; end it, and say whether it still ran. Dropping a `Held` closes the handle only.
- `held::runs(pid)`: by id alone, for an id that is the test's own for another reason, such as a `Child` still held. `common::alive` is this. It starts no program, where `tasklist` took a free id itself at each question.
- On Unix `Held` is the id, and `runs` reads `/proc` as `common::alive` always did (macOS has no `/proc`: it starts `/bin/ps` at each question); ids are reused there too and nothing guards against it.
- `tests/held.rs` (Windows): a running program is ended, one that started after `seen` is left alone, an ended one gives nothing to end.

### `crates/haetty-testkit/src/job.rs` (Windows only)

What a test process starts ends with it. The first call that makes the run directory (`root`, `run_dir`, `check`) puts the test process into a job object with `KILL_ON_JOB_CLOSE` and keeps its only handle, so Windows ends every program still in the job when the test process ends, whether its tests passed, failed or it was killed.

- This cleans up after tests. It is no fix of the product: a tab closed in its first moments can still leave its program (`haetty-pty.md`). Programs counted from outside after a test run are now always 0 and say nothing about the product; to count what the product leaves, set the variable below.
- `HAETTY_TEST_KEEP_LEFT`: with any value but an empty one no job is made and what a test leaves stays, to be counted by whoever runs the tests. Unset by default; the hooks and the gate do not set it. After such a run, end what is left by its process id.
- A test process that never asks for the run directory is in no job. A test that starts its own program again and wants what that one starts to outlive it must not call the test kit in the second process: that would make a second job, which ends with the second process.
- A program that asks to leave its job (`CREATE_BREAKAWAY_FROM_JOB`, as `start_daemon` does) is refused under a test and starts inside the job. So under a test that uses the test kit `start_daemon` always takes its second try. Its first try succeeds only where no job refuses it: in a run with `HAETTY_TEST_KEEP_LEFT`, or from a script, that is itself in no such job. The two tries differ in that flag only, and no test ever checked which one was taken. From a shell whose job allows leaving, such as Claude Code's on this PC, `daemon_start` in `haetty-proto`'s `client.rs` took the first try before. That try only returns `Ok(())`, and `keep_standard_handles`, which that test is about, runs before both.
- When no job can be made the tests run as before, with a line on stderr.
- The Windows functions are declared in the file, so the test kit still has no dependency.
- `tests/leaves_nothing.rs`: test processes that pass, fail and are killed, each leaving a running program: it ends, and the exit codes of the first two stay 0 and 101. With `HAETTY_TEST_KEEP_LEFT` it stays.

### `crates/haetty-testkit/src/platform.rs`

What a test that runs on Linux and Windows writes once: the script of this platform, the shell that runs it, and where its daemon listens.

- `os`: the sh script or the Windows PowerShell one. `shell`: `sh -c`, or Windows PowerShell 5.1 with `-Command`.
- `starting`: runs a start closure while no other program start of this test process runs. On Windows a program started with inherited handles (every `std::process::Command`) gets each handle of this process that is inheritable at that moment, and `haetty_pty::Console::start` holds its program's three pipe ends inheritable while it starts that program. A program started then keeps those pipes open after their program has ended, as long as it lives itself. It holds the lock of [haetty-startlock](haetty-startlock.md) while the closure runs, on every platform: the same lock as `Console::start` and `SpawnSerial::spawn_serial`, so it is for tests that start programs with plain `Command::spawn`, and neither of those two is called inside the closure (it would wait for itself).
- `endpoint_path(dir)`: on Unix the socket `<dir>/rt/daemon.sock` (nothing is created here); on Windows a pipe named after `dir`'s last component and this process, so no two tests and no two test runs share one.
- The Windows-only helpers list the running children of a process (one `Win32_Process` query through PowerShell, about a second; a process created before the parent was is none of them, since its parent was an earlier process with the same id) and count a process's threads (0 when it does not run; one PowerShell call).

### `crates/haetty-testkit/src/beside.rs`

Windows only. A daemon makes its claude proxy folder only when `haetty-headless.exe` stands beside its own program, and
an integration test's daemon runs inside the test program in the build's `deps` folder, where it does not. Without that
folder no shell tab is a proxy tab.

- `ran_beside_console(test, limit)`, the first line of such a test: `if ran_beside_console("the_test's_name", limit) { return; }`.
  It links (or copies) the test program into a run folder of its own as `test.exe` and as `haetty-headless.exe`, runs that
  copy with `--exact` for this one test, waits for it by its process and returns `true`. In the copy (`MARK_ENV` names
  the test) it returns `false`, and the test's body runs there.
- The name is the one `cargo test` prints, with the module path if there is one. A name that no test has, a failing copy
  and a copy past `limit` (only that process is ended) fail the test, with the copy's output.
- Everything stays in that run folder, which is also the copy's `HAETTY_TEST_TMP`; nothing is written beside the build.
- `haetty-headless.exe` is the test program there, not the real one: a test that runs `claude` through the proxy folder
  belongs in `crates/haetty-gui/tests` (`common::proxy_layout`) or `scripts/e2e/windows`.
- `tests/beside_console.rs` checks each of these.

### `crates/haetty-testkit/src/fake.rs`

Fake programs for tests on Windows, where the Unix tests write `#!/bin/sh` scripts. All are small C# console programs compiled once per test run with Windows PowerShell 5.1's `Add-Type` (the .NET Framework's C# compiler; both are part of every Windows 10 and 11), inside this run's directory only (`<run dir>\fake-<name>\<name>.exe`).

- `named(exe, script)`: a program that must carry a given name (haetty treats a program by its file name, e.g. `claude.exe`). It runs the PowerShell script, written beside it as `<exe>.fake.ps1`, with `powershell.exe -File`, passes its own arguments as written (the script's `$args`), keeps the same console and exits with the script's exit code.
- `printing_exe(text)`: the bytes of a console program that prints `text` to stdout and exits 0, whatever its file is called (an update's new `haetty.exe`, whose `--version` must name a commit). The text is appended after the program's end and found there at run time (Windows loads a program that has data appended).
- `failing_exe(text)`: the same with the text on stderr, nothing on stdout, and exit code 1 (a `tailscale.exe` whose service is stopped). It starts no other program.
- `recording(exe)`: writes its working folder and each argument, as a program reads them from its command line (the C runtime's rules, what `node` or a native `claude` gets), to `<exe>.started`, and exits 0. Read it with `started`; `None` until it has run to its end. One start per file: a second start does not replace the record. With `STAY_MS` (`HAETTY_FAKE_STAY_MS`, milliseconds) in its environment it then stays that long and writes `<exe>.ended`. It starts no other program, so started without a console it shows no window.
- `args_recording(exe)`: writes the arguments, one per line in UTF-8, to `<exe>.args` (returned) and exits 0. The arguments are split by the .NET Framework, as the Microsoft C runtime splits a command line.
- `asking(exe)`: asks a question on its console and reads the answer there, key by key without echo, whatever its standard handles are, as Windows' `ssh.exe` asks for a passphrase. Backspace takes a key back; Ctrl+C ends it with 255. Its console input is raw from its start, so a key sent between a question and the read waits for the read (`ssh.exe`'s own console mode there is not known). It writes neither a question nor an answer to a file. Arguments:
  - `--prompt TEXT`: `{n}` in it is the question's number, so a question asked again reads differently;
  - `--slow MS`: a pause after each character of a question, so that its console paints it in pieces (Windows' own host sends the window's title after its first piece);
  - `--before TEXT`, `--after TEXT`: written on the console before the first question and after the right answer (`\n` is a line break);
  - `--secret TEXT`: the right answer;
  - `--tries N`: default 3; with 0 it asks nothing and goes on as after the right answer;
  - `--pipe NAME`: after the right answer, joins its standard input and output with the named pipe `\\.\pipe\NAME` (a daemon's). Without it, it writes `LOGGED-IN` on stdout and copies its stdin there.
  - After `--tries` wrong answers it says `Permission denied` on stderr and ends with 255.
- `asking_found(exe, pid)`: what the `asking` program with that process id found when it started, as `std=3,3,3 console=1234 window=hidden`: the kinds of its standard input, output and error (`GetFileType`: 3 is a pipe, 2 a console), the processes on its console, and whether that console has a window and shows it. `None` until it is written. Windows gives an ended program's id to a later one; that one's note then takes the earlier one's place.
- `powershell`: Windows PowerShell 5.1, `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`. Where the name does not matter, a test runs it or `cmd.exe` directly.
- `git_bash`: Git for Windows' bash, `%ProgramFiles%\Git\bin\bash.exe` (what a Git Bash tab runs); `None` when it is not there. Under the test guard, whose `ProgramFiles` is an empty folder of the run, the real one is `HAETTY_REAL_PROGRAMFILES`.
- `write_script`: writes a PowerShell script as UTF-8 with a byte order mark; PowerShell 5.1 reads a file without one as ANSI.

### `crates/haetty-testkit/src/picture.rs` and `examples/picture.rs`

The test picture of stage LY5's program view (design 25 §25.5.6), original work: a ball bouncing between two walls with a frame counter on the last row, plain cells and no colours. `bounce(step, span)` is the triangle wave 0, 1, .., span, .., 1, 0, ..; `frame(cols, rows, step)` gives the `rows` lines of exactly `cols` characters (`O` the ball, `|` the walls, `frame 000007` padded on the last row), the same lines for the same step. The example `cargo build --release -p haetty-testkit --example picture` is the program (`picture [FPS [COLS ROWS]]`, default 30 fps, 30x8; it clears the screen, hides the cursor and rewrites the picture from the home position at a steady rate until its output closes). It is an example of a `publish = false` crate: never in the shipped binary. `panel-prog.sh` and `measure-panel.sh` run it as the panel's program; `refpanel.rs` draws `frame` for the frame `layout-panel-program`.

### `crates/haetty-testkit/src/source.rs`

For tests that read source files and must see product code only (which programs it starts, which words it uses). `product(text)` and `product_of(path)` give the text with LF line ends and with every test module replaced by as many empty lines, so code after a test module is still read and line numbers stay true.

- A test module is `mod NAME {` (any `pub`) under attributes at column 0, one of which is `#[cfg(test)]` or `#[cfg(all(test, ...))]`. It ends at the next line that is `}` at column 0; without one the call panics, and so it does at a `}` with a comment after it (`} // tests`), which would hide the code up to the next bare `}`.
- Not left out: a single item under `#[cfg(test)]`, `mod NAME;` (its file is another file) and a whole file under `#![cfg(test)]`. A caller that walks the folder leaves such files out itself.
