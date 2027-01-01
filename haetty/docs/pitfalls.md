# Pitfalls already hit (do not repeat)

One line each, read before building, testing, or running Claude Code or haetty from a script (CLAUDE.md). The full
text with details and evidence of the older ones is in [history/pitfalls.md](history/pitfalls.md) (same order); a
new pitfall gets one line here, its details in the stage's record. Moved from HANDOFF §4 in stage PA (2026-12-05).

Backend and ConPTY:
- ConPTY flag 0x8 is `PSEUDOCONSOLE_GLYPH_WIDTH_GRAPHEMES` now: never send it to the in-box host.
- portable-pty hard-codes ConPTY flags and cannot pick the DLL: hence our own Windows backend.
- The in-box conhost drops mouse modes, APC and kitty keys; the embedded OpenConsole 1.25 passes kitty flags.
- The in-box conhost (Windows build 26300, measured once) answers DA1 itself and drops OSC answers on input (OSC 7501's probe, OSC 4); OSC 7501 records pass.
- `conpty.dll` silently falls back to the system conhost without `OpenConsole.exe` beside it: ship both.
- libghostty-vt callbacks run inside `vt_write`: only queue there, never call back into the terminal.
- OSC 9 / 777 / 99 and OSC 9;4 are not surfaced by libghostty-vt: `haetty-core/src/osc.rs` scans the stream.
- OSC 10/11 get no reply unless default fg/bg are set on the terminal.
- Wheel: send button 4/5 presses only; a release reads as a second notch.
- Claude Code caps colours at 256 when `TMUX` is set: `Session` removes `TMUX`/`TMUX_PANE`.
- Claude Code's first byte takes seconds on a cold start: wait with `wait-text` / a large `wait-idle`.
- A background grandchild can hold the PTY: `Exited` comes after 500 ms grace without EOF.
- portable-pty's Unix writer types "\n"+EOF with a blocking write on drop: haetty uses its own non-blocking reader/writer (P1a).
- The libghostty-vt crate is pinned `=0.2.2`; upgrade deliberately.

GUI (winit, fonts, rendering):
- winit#4746 is not fixed in 0.30.13: `app.rs::preedit_cursor` works around it (Windows); remove when fixed.
- winit X11 double-counts XTest wheel clicks (`xdotool click 4` = two notches); do not halve; `click` without `--window`.
- softbuffer's buffer is not a back buffer: keep our canvas, check `buffer.age()`.
- A snapshot with another grid size must force a full repaint.
- X11 ignored `request_inner_size` right after creation: set `with_inner_size` up front.
- smithay-clipboard pinned `=0.7.2` (0.7.3 pulls a second sctk, +89 KB).
- fontdb without `memmap` has no shared files: the GUI maps font files itself (memmap2).
- swash's `underline_offset` sign varies: use its absolute value below the baseline.
- Cascadia Mono on Windows 11 is variable: fontdb sees only regular, bold/italic synthesised.
- WSL has no Noto Sans Symbols 2 (`⏸` missing there); Windows uses Segoe UI Symbol.
- libghostty-vt's `max_scrollback` is bytes, not lines (`scrollback-limit`, default 12 MB).
- glibc keeps freed large buffers: map font files instead of reading them (16 MB anonymous memory saved).
- Debian names it "Noto Sans Symbols2" (no space): list both names; check with `fc-scan`.
- VS15/VS16 stay in the cell text; presentation must come from the text, not the width.
- Hinting can make a larger size 1 px narrower: pixel tests need 1 px tolerance.

Testing and Claude Code:
- Testing Claude Code inside a Claude Code session leaks `CLAUDE_CODE_*` markers: strip them (and `CLAUDECODE`).
- With `CLAUDE_CONFIG_DIR`, Claude Code reads `$CLAUDE_CONFIG_DIR/.claude.json`; write it with a JSON library.
- Fullscreen Claude Code: Ctrl+C with a selection copies; a test that drags must not expect Ctrl+C twice to exit.
- Claude Code's double Ctrl+C window is 700–1500 ms; right after start a second press may be missed: wait a few seconds.
- Two private Xvfb on the same display number share the abstract X socket across `unshare -rm` (T4): `xvfb.sh` picks a free one.
- check-range of commits before `0a23bf0` / K2 on kramers needs GNU `cat` and no session markers: `check-range.sh` sets both (P1c). Commits `8dd43d1`–`f17926a` (P3c to PX's start) fail `tests/ide.rs` one run in sixteen (its wrong token could be the right one; fixed `1a74f43`, PX): rerun such a FAIL. `haetty-daemon`'s `friction_reaches_the_event_log` failed twice under load (P5's finish, the PW3 candidate's check-range beside run-all) and passes alone (40 of 40 under CPU load): rerun; check-range keeps a failing test's output since PW3 (`check-<hash>.test.log` in the kept run folder).
- Unix socket paths are limited to 108 bytes: keep `HAETTY_TEST_TMP` short (the gate refuses > 32 characters).
- Never probe an older haetty with a new subcommand: it opens a window and reaches the running daemon; grep `--help` (PU).
- Asking a daemon whether it still runs by connecting keeps it busy (no idle exit): watch its PID instead (PU).
- A script typing blind into a palette breaks silently when it gains a step: check the result (soaks made no task G5→PS).
- Ubuntu 26.04 has uutils coreutils: its `cat` stops after the first read from a raw terminal (use python3 in fixtures); kramers' `/tmp` is a tmpfs (RAM). `echo "$out" | grep -q` under `pipefail` fails when grep matches early (SIGPIPE): read a here-string (the gate did this until 2026-11-10).

The dev machine (the Windows and WSL ones: [history/2026-11-19-pm.md](history/2026-11-19-pm.md), for PW):
- `cargo build --target <triple>` writes `target/<triple>/`: plain `target/release/haetty` may be stale.
- Xvfb without sudo: an extracted root, `unshare -rm` overlay for `xkbcomp` and a tmpfs X socket dir (`scripts/e2e/README.md`).
- Build directories other than `target/` (the gate's `target-native`, worktrees' `target-*`) reached the Dropbox mirror until E4; `tools/mirror-dropbox.sh` now skips `target-*/`. Files Dropbox holds are removed from Windows (`rmdir /s /q`), not through `/mnt/c`.
- `tools/check-range.sh` builds into the usual target dir, and our crates' artifacts are named the same in every checkout: a build of another worktree into it meanwhile got stale or missing crates (E5). Give other builds their own `CARGO_TARGET_DIR` while it runs. The same with `tools/stage/e.sh`: a main-checkout test can run the worktree's build (`touch` the file; P3).
- Claude Code may stop idle background shells when memory runs low (seen on Windows too, against its docs, U3): keep long runs outside Claude Code.
- Replacing a running daemon's binary file in place: since P2b the hooks use the file now at that path (a new build there may speak another protocol than the running daemon); still start a new build beside, never `mv` over a running one (P13, history/2026-11-19-pm.md).
- Claude Code with `blockReadsOutsideWorkingDirectories` asks before any Read outside its folders: briefs, test output and frame dumps a worker must open belong inside its worktree (PM).
- A haetty window started from a build's `target-*\...\dist\deps` copy has no `haetty-headless.exe` beside it and may start in `System32`: read the window's image path (`Get-Process -Id PID`) before judging an install.
- `cmd.exe` sends no OSC 7: a `cmd` tab's place is the folder it started in, not where its `claude` ran (2026-12-20: a restored tab missed its transcript). And a build under `target-*\` was not "a cargo build" to `layout::detect`: the stray window updated itself as a single-file install (fixed, history/2026-12-20-windows-restore.md).
- Windows Search indexes every build and test copy of `haetty*.exe` under `C:\Users` (`deps` too); a shell start of one runs it as the stable instance with the real state (2026-12-17: four such starts). `UserAssist` also records starts by scripts, so it shows that the shell started a program, not that the person clicked it.
- `Start-Process haetty.exe` from a pwsh in a haetty tab gives the window a console stderr it cannot write: an `eprint!` on the window's path panicked there (exit 101 at the first warning, nothing in the state folder; KC1, 2026-12-27). Write to stderr with `write_all` and drop the error.
- Windows Search adds a rule for every git repository it meets under `C:\Users`, the public folder included, and keeps it after the repository is gone: on 2027-01-01 5,305 of 5,578 rules named test repositories below the old test folder in `%PUBLIC%`. Test folders are outside `C:\Users` since then (`%SystemDrive%\haetty-test`), and `scripts/test-guard.ps1` and `haetty-testkit` refuse one inside it.
- A Windows test fake made from a copy of `powershell.exe` with `-File script` refuses a leading `--settings`: use a compiled launcher (`haetty_testkit::fake::named`).
- In a tab of a daemon older than PI, `haetty` and `claude` are not the proxy's when `.zshrc` puts `~/.local/bin` first; call `$HAETTY_PROXY_DIR/haetty` there (P2b; the shell integration fixes it from PI on).
- `script -c CMD` runs `$SHELL -c CMD`: dash drops `BASH_FUNC_…%%` variables (haetty's bash hook) and a zsh `$SHELL` reads haetty's `.zshenv` first in a non-interactive shell; test shells as the tab's own program (PI).
- `haetty …` with a non-zero exit prints its line on stderr: an e2e check of that line captures `2>&1` (P2b).
- An e2e run from a Claude Code session inside haetty inherits `HAETTY_PROXIED=1` and the tab's other markers: `scripts/e2e/lib.sh` clears them since PX (P3c, PX: sidebar.sh and coordinator.sh failed); a script that does not source lib.sh must clear them itself.
- Claude Code's folder-trust question selects "No, exit" first, and a `worker-command` naming the versioned binary
  (`…/claude/versions/X`) gets no integration (P3c; hit again in PL): a real-run script sources
  `scripts/e2e/real-claude.sh` (`real_claude_trust`, `real_claude_path`), checked by `real-claude-check.sh` (PW merge).
- A failed run's folder and every Rust test binary's `haetty-test-<pid>-*` folder stay in `HAETTY_TEST_TMP`; a full
  `/tmp` stalled a candidate check for 34 h (PL). `haetty_sweep` clears them at each start and refuses a full folder;
  a bare `wait` fails the gate: use `haetty_reap SECONDS PID` (PW merge, RULES #138, #139).
- `haetty lesson encoded --rule N` reads the nearest `docs/RULES.md` from the current folder: run it in `haetty/` (PW merge).
- Waiting for an end with `pgrep -f PATTERN` finds the waiting shell itself (2026-12-02; P6: 15 h): wait by PID; a
  candidate check only through `tools/candidate-check.sh`, nothing beside it (three leftovers failures; RULES #145, #146).
- Windows: a job object that lets programs leave (`JOB_OBJECT_LIMIT_BREAKAWAY_OK`) does not hold a Git Bash tab's
  programs: the MSYS runtime starts every program outside such a job (PW3).
- Windows tests: a process tree read by parent PID alone lists strangers (a reused PID) and misses a Git Bash job;
  a process is PID plus start time, a child started after its parent (PW3, `tests/common/mod.rs`).
- Windows: a `std::process::Command` started while `Console::start` starts its program inherits that program's
  pipe ends and keeps its output open after it ended (PW5 F1, 12 % of rounds in `examples/console_inherit.rs`):
  a plain `Command::spawn` in a test goes through `haetty_testkit::platform::starting`; `Console::start` and
  `spawn_serial` hold that same lock themselves (haetty-startlock) and never go inside it, or they wait for ever; tests
  that reach it through product code (haetty-gui's bridges) are open. The product's own starts take `haetty_pty::starting()` since 2026-12-19 (`Console::start` and `SpawnSerial::spawn_serial`; their tests pass on Windows, 2026-12-29): a new `std::process::Command` spawn in the window process takes it too.
- Windows names the search path `Path` unless Git Bash started the process: compare the name without case; and a
  script's `SendKeys` `{DOWN}` is the keypad's Down (PW4: a run from PowerShell found what runs from Git Bash hid).
- `ps -o lstart` follows the wall clock (a timezone or clock change moves it): compare `/proc/PID/stat` field 22 (PK).
- README's settings table is generated from `config::SETTINGS`: change the setting's `doc`, then
  `HAETTY_UPDATE_README=1 cargo test -p haetty-gui config_table`; a plain `git commit` skips that check (PW4 merge).
- A haetty older than 0.8.0 takes an unknown first word (`bridge`) for a program to open a window for: the bridge's
  remote command drops `DISPLAY`/`WAYLAND_DISPLAY` so it ends at once (R0·R1). `systemd-inhibit` from a Claude Code
  session is refused (no interactive authentication): the soak then runs without it.
- `stage.sh finish` with three commits can outlast a 10-minute tool call (its check-range builds each commit cold: > 10 min here, 5 min when rerun): run it in the background.
- An `ssh` started with a pipe as standard input and `DISPLAY` set asks through `ssh-askpass` (a dialog, or a failure
  where none is installed), never on a terminal: the bridge's ssh runs without `DISPLAY`/`WAYLAND_DISPLAY` and with a
  pseudo-terminal of its own (R2, `bridges.rs`).
- A session that runs the checks inside tmux has `TERM=tmux-256color` and `TMUX` set: the windows the tests start
  inherit them, so a check of a tab's environment sees whether haetty's own values win (R2's first candidate check
  found a window passing them on, 0.7.1 too; fixed in `199ab35`). Do not scrub them in the scripts: that would hide
  the case again.
- A soak's binary rebuilt under it (a cargo build into the shared target) changes the protocol mid-run: soak.sh now runs a copy (RULES #149).
- A test that starts `script`, bash or zsh reads the real start files unless it uses `haetty_testkit::isolated`: on pauli `~/.zshenv` put the installed claude first and the gate hung on two real Claude Code (RULES #151).
- A command word for a remote shell is quoted whole (`hostrun::quote`/`path_word`): a title, path or base with `'`, `;` or `$(…)` otherwise runs there; an ssh test that calls plain `ssh HOST` ignores `HAETTY_SSH_CONFIG` (`-F`), so its 0-byte check passes without the connection.
- A socket a test opens with `libc::socket` needs `SOCK_CLOEXEC`: daemons and shells that parallel tests spawn inherit it and keep the connection open after the test drops it (the tailnet refusals flake, D29).
- Git Bash has no `flock`: `tools/heavy.sh` waited forever there; since `043163c` it takes its slot through `tools/heavy.ps1` (and exits 2 with one line where neither exists, never running without a slot). macOS has no `flock` either: there it locks through `/usr/bin/perl` (2027-01-02). Tool scripts that run on a Mac avoid `grep -P`, `stat -c`, `touch -d` and `paste` without `-` (BSD tools, bash 3.2).
- Two gates side by side on kramers gave false failures five times on 2026-12-17 (a tailnet test's `free_port` taken by the other run, timing tests, the native-only build). Since F (2026-12-18, [record](history/2026-12-18-f-timing-tests.md)) the test side is steady: three pairs of whole `cargo test --workspace` runs side by side passed (865 tests each), and the timing tests hold under 60 to 90 load average. Two whole gates (builds, clippy, native-only) were not run together: keep one gate at a time until that is tried. `tools/heavy.sh` has two slots; use the second for something light.
- A test script is made with `haetty_testkit::executable_script`, never `fs::write` + chmod before running it: while a thread holds the file open for writing, another thread's fork inherits the descriptor until its exec and the script's exec fails with ETXTBSY (os error 26, "Text file busy"; 100 of 1200 in a stress). The helper has `install` make the file in a child, so this process never holds it.
- Windows: killing `Git\cmd\git.exe` (the launcher on PATH) leaves `mingw64\bin\git.exe` running with the pipes open: do not wait for a killed git's output (E15, [history/2026-12-06-pw5.md](history/2026-12-06-pw5.md)).
- A test or e2e run started from a session inside a haetty tab inherits that tab's `HAETTY_PROXIED`, `HAETTY_PROXY_DIR`, `HAETTY_CLAUDE_SETTINGS` and `HAETTY_SESSION_ID`: the dev proxy then skips `--settings` as for a nested proxy. `Initialize-HaettyGuard` clears them since 2026-12-22 (`windows/2026-12-22-check`).
- Windows: Claude Code stops a background command when the PC runs low on memory, and the person uses the PC while the checks run. Run `tools\gate.ps1 -Light` (`-Jobs 1` if needed); if it is stopped again, run the test step one package at a time (2026-12-22).
- `tools/stage/*.sh` are mode 644 and bash scripts: run them as `bash tools/stage/stage.sh …` (through `tools/heavy.sh`), never sourced from zsh (`e.sh` finds `machine.sh` by `BASH_SOURCE` and exits the shell). Before 2026-12-23 a failing gate in `stage.sh start` ended it silently under `set -e`, without "STAGE NOT STARTED" (REL121).
- Never run two `scripts/e2e/run-all.sh` at once (each takes one heavy slot only): the first one's `leftovers` check sees the other's build processes, and on 2026-12-23 its `remote-install.sh` test build failed beside the other's build (27 of 27 alone). Hold both slots: inside a slot, a second `tools/heavy.sh --hold TEXT` (as `tools/overnight-soak-linux.sh` does with `coproc`); `tools/heavy.sh -- tools/heavy.sh -- …` takes one slot only, since a nested `heavy.sh` runs its command at once when `HAETTY_HEAVY_SLOT` is set (REL121; `heavy.log` of 2026-12-24/25 shows no second slot for such runs).
- `current-wt` in `$HAETTY_WORK` is one file for every session on the machine, and `tools/stage/e.sh` moves into it when `HAETTY_PROJ` is unset: with two stages at once, `c.sh`, `stage.sh gate` and `finish` work in whichever worktree it names. On 2026-12-25 REL122's `c.sh` ran in G3's worktree and stopped at check-protected on G3's staged frames, before `git add` (nothing written there). Export `HAETTY_PROJ` to your own worktree before each `c.sh`; while another stage runs, finish by hand (`gm_passed_base`, `git merge --ff-only` in the main checkout, `bash tools/stage/push.sh`), since `finish` deletes `current-wt` (REL122).
- An e2e script run by hand outside `scripts/e2e/xvfb.sh` uses the desktop's `DISPLAY`: on 2026-12-25 three `settings.sh` runs opened their windows on the person's GNOME session and sent `xdotool` keys and clicks there (no X11 window had focus, so they most likely reached nothing); all 17 window checks then failed. Run one script as run-all does: `scripts/e2e/xvfb.sh env bash scripts/e2e/NAME.sh` (REL122).
- `TMPDIR=/var/tmp` (ext4, not the `/tmp` tmpfs) for `tools/check-range.sh` or `tools/stage/push.sh`: on 2026-12-25 `haetty-cc` `lessons::tests::two_threads_update_without_losing_lessons` failed at both built code states in two runs (its 3 s lock wait; the lock is not fair, the thread that just let it go can take it again), and passed in the same check-range with `TMPDIR` unset, and 30 of 30 times outside it. Keep `TMPDIR` unset for check-range; large copies already go under `HAETTY_TEST_TMP`. Since 2027-01-01 the unit tests' folders are in `HAETTY_TEST_TMP` (ext4 here) in any case, and the test failed again in the gate and in check-range of `72375106`; it now repeats an update that timed out, and still asks for all 80 lessons.
- A test daemon started by a bridge loses `DISPLAY` and the X11 desktop source fell back to the real `:0`: on 2026-12-27 an RD1 e2e run captured the real screen in memory (nothing kept). Under `HAETTY_TEST_TMP` the source now takes only a named display or `HAETTY_XVFB`; e2e scripts pass `HAETTY_DESKTOP_DISPLAY`.
- Windows handles a sent message (`SendMessage`, `WM_NULL`) before the posted ones: its answer does not show that a posted key was read. `quiet.ps1` cleared the modifiers on that answer until 2026-12-27, and a busy window got `ctrl+shift+p` as `p`. Wait for a message posted behind the key.
- A dot-sourced PowerShell file shares its caller's scope, and names ignore case: a caller's own `$extra` was `kit.ps1`'s `$script:Extra`, the list of processes `Stop-All` ended by force (until 2026-12-27). Keep such state in a class of its own (`HaettyCount`, `HaettyStops`).
- Windows PowerShell 5.1's `Set-Content -Encoding utf8` and Notepad start a file with a UTF-8 byte-order mark (U+FEFF), which Rust's `str::trim` leaves on line 1's key: `Config::apply_file` skips one leading U+FEFF, and PowerShell helpers write UTF-8 files with `[IO.File]::WriteAllText` (`UTF8Encoding($false)`).
- Windows PowerShell 5.1's `Start-Process` rejects an empty `-ArgumentList` (`@()`) and continues under the default `ErrorActionPreference`, and `Split-Path -Leaf '\\.\pipe\NAME'` returns `""`: omit `-ArgumentList` when empty, pass `-ErrorAction Stop` inside `try`/`catch`, and take a pipe's leaf with `[IO.Path]::GetFileName`.
- An e2e script that ends on its `echo "TOTAL …"` line exits 0 whatever it counted, and test-guard then deletes its run folder: on 2026-12-27 batch 1's second run-all on pauli had 5 FAILs in `held.sh` and `messages.sh` under load and kept none of their logs ("kept (0 new)"), so the failures could not be read. Every `scripts/e2e/*.sh` with a TOTAL line ends on `exit $((F > 0))` (or its own failure variable), and a TOTAL line with a literal count of failures is followed by a non-zero exit (`tools/check-e2e-exit.sh`, [history/2026-12-27-e2e-exit-code.md](history/2026-12-27-e2e-exit-code.md)).
- The same through ssh: `ssh HOST 'pgrep -f PATTERN'` (or `! pgrep -f …` in an until loop) matches the remote shell's own command line, which holds the pattern, so it always finds a process. On 2026-12-27 a watch that waited for batch 1's second pauli run to end never ended, and the 969e5a1d gate run it was to start began 1 h 55 min late. Take the PID once from the start (or from `ps` right after it) and wait on it with its start time (`ps -o lstart= -p PID`), as RULES #146 says.
- A file in a crate's `tests/` folder is a separate crate and never sees that crate's `#[cfg(test)]` items: code that must exist in test builds only (the hand-over prototype, `crates/haetty-daemon/src/handover.rs`) is reachable only from unit tests inside the crate, and `include_str!` plus a source test is what keeps its few lines in `lib.rs` under `#[cfg(test)]` (2026-12-27).
- The daemon's own start (`run_gated`, which every `run_*` ends in, calls `install_panic_log`; existing behaviour, not added by the hand-over prototype) puts a process-wide panic hook in front of the one before it and never removes it. The daemon crate's unit tests started no daemon until `handover.rs`; now a panic anywhere in that test binary (a failing assertion included) first appends a `panic` line to the `events.log` of every daemon started in the process whose folder still exists, and then reaches the earlier hook, so how a test fails and what it prints are unchanged. A test must not read a daemon's log for the absence of that line (2026-12-27).
- A test that starts programs in a loop needs a bound on how many live at once: `win::console::tests::a_program_started_at_the_same_time_does_not_keep_the_link_open` (`3a3d166a`, never on `main`) started one that stays 20 s every 5 ms from three threads and ended none before its own end; on 2026-12-29 the Windows PC held 1,911 of them, 14.6 GB, with 0.2 GB of commit headroom left, and a check beside it failed that passed when it was run again. Bounded to 36 in `20213289` and `38baf1ad`; `windows/2026-12-19-sshlink` and `windows/2026-12-29-win-old3` still hold the old one.
- On Windows the window took about 21 frames a second of a program view set to 30 before `windows/2026-12-29-panel-fps` (merged 2026-12-30, batch 6): measured 2026-12-29 on `main` `5b0ea439`, setting 30 with a program at 30 gave 21.3, setting 20 gave 16.0, setting 30 with a program at 20 gave 20.05 (timer waits ending on 15.6 ms steps: 33.3 ms became 46.9). A script's own `Start-Sleep` or `Thread.Sleep` of 33 ms is still stretched the same way: draw to a fixed schedule before you count frames.
- An MSYS-built program (Git for Windows' `bash`, `sh`, `ssh`) reads `\\` in a Windows command-line argument as one backslash: on 2026-12-27 a fake ssh that is a bash script got `'a'\ b` for the argument `'a'\\ b`. A test that hands such a program a word with a backslash passes it through an environment variable (`sudo/run.rs`: `FAKE_ARGC`, `FAKE_ARG_n`); `/c/…` paths in arguments are rewritten too, so a path goes in its POSIX form inside a variable.
- Windows' own `ssh.exe` and `ssh-keyscan.exe` (9.5p2) end with code 255 and print nothing when they are started with a cleared environment: they need `SystemRoot` and `ProgramData` (2026-12-27; `keychain/scan.rs`, `environment`). With those two they find the home folder by themselves.
- A `%` in the value of ssh's `UserKnownHostsFile` or `GlobalKnownHostsFile` is an expansion (`unknown key %c`), and doubling it is undone for the first and not for the second (9.5p2, `ssh -G`, 2026-12-27). A path with a `%` is refused instead of escaped (`sudo/run.rs`, `pin_value`).
- On Windows the test kit names a test daemon's pipe after the last part of its folder and the process id (`haetty_testkit::platform::endpoint_path`). Two daemons of one test process whose folders end in the same name share one pipe: on 2026-12-29 the five benches of `sudo/path.rs` all used a folder named `daemon`, were served by one daemon, and four state folders stayed empty. Give each such folder a name of its own.
- A test daemon's Unix socket is `FOLDER/rt/daemon.sock`, and the test root alone takes up to 40 bytes after `HAETTY_TEST_TMP` (`haetty-test-PID-NANOSECONDS`). A daemon folder nested in a test's own run folder goes over the 107 bytes: on 2026-12-29 the five benches of `sudo/path.rs` had 102 bytes after `HAETTY_TEST_TMP` and passed on Linux only where that had 5 characters or fewer. Give a test daemon a short folder directly under the root (`run_dir`), and keep the handle of `haetty_daemon::spawn`: a daemon that cannot bind has ended with the error, and a test that dropped the handle waits out its whole limit (`timed out … waiting for the daemon`).
- Windows: a test that starts `haetty daemon` itself has another daemon than the person: the window starts it with `CREATE_NEW_PROCESS_GROUP`, which sets "ignore Ctrl+C" for it and all it starts. Ctrl+C in tabs was broken that way in every version and no test saw it until 2026-12-31. The shell a test runs from can have the attribute as well (Claude Code's has it): clear it with `SetConsoleCtrlHandler(NULL, FALSE)` first.
- macOS: `/tmp` is a link to `/private/tmp` (the testkit resolves its base), a socket path holds 103 bytes (107 on Linux), so the run folder is named with seconds, a script's process is named after its shell, a read-only folder cannot be renamed, a file open for writing can be started, and the system's `rsync` is openrsync, which knows no `--info`: haetty uses scp there unless an rsync 3.1 or newer comes first on `PATH`.
- macOS: with a Korean input source `key_without_modifiers` is the Hangul on the key (`ㅅ` for T), so anything that compares a key with a Latin letter goes through `input::latin_letter`.
- macOS: winit queues `Resized` with the size of that moment, and sends the requested size (not the one macOS allowed) after `ScaleFactorChanged`, so the last event can be stale: the window reads `inner_size()` instead.
- A unit test that takes `std::env::temp_dir()`, or opens a Windows console with `PtyOptions::default()`, writes outside `HAETTY_TEST_TMP`: the second uses `%LOCALAPPDATA%\haetty\conpty`, the folder of an installed haetty. Take `haetty_testkit::run_dir(name)` and give `conpty_dir` (found 2027-01-01, `docs/history/2027-01-01-unit-tests-in-test-root.md`).
- Windows, a window script on its own desktop: `quiet.ps1` sends keys to the one drawn window of a process. When a test's own stand-in window throws in its window procedure, .NET Framework opens its error dialog as a second window of that process, on the hidden desktop where nobody sees it, and the next key fails with `2 drawn windows of process N on the quiet desktop`. Seen 2027-01-01: `test-quiet.ps1`'s window wrote half of a surrogate pair to a UTF-8 file.
- Windows, winit 0.30: a posted `WM_CHAR` reaches the program only when it lies in the queue at the moment the key-down before it is handled; one that comes alone is dropped as "probably IME", and one that is posted a moment after its key-down is lost without an error. A posted key-down of `VK_PACKET` gets a `WM_CHAR` with character 0 from `TranslateMessage`. `quiet.ps1` holds the window's thread while it posts an empty key and its characters (2027-01-01).
