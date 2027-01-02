## scripts/e2e

End-to-end scripts for a release build on Linux. Most run inside `scripts/e2e/xvfb.sh` (a private Xvfb display) and source `scripts/e2e/lib.sh`. Every script writes only in `$HAETTY_RUN` under `$HAETTY_TEST_TMP` (`scripts/test-guard.sh`), uses fake `claude`, `tailscale` and sshd programs, and stops what it started by PID, never by name. Scripts with `usage: NAME.sh [PNG-DIR]` also dump frames when a PNG folder is given.

### `scripts/e2e/bridge-measure.sh`

```text
bridge-measure.sh [RUNS]
```

Stage R6 (`design/14 §14.9`): key to frame latency and bytes per second through `haetty bridge`. Not part of `run-all.sh` (a measurement, like `measure.sh`). Release build, dev instance only, everything under `$HAETTY_RUN`, `HOME` and `CLAUDE_CONFIG_DIR` isolated; no real machine and no real claude (the "claude" tab runs a fake script that redraws a status line once per second).

- Latency (`examples/latency.rs --socket`, 300 keys): (a) straight to the daemon's socket; (b) through a relay (`scripts/e2e/bridge-relay.py`) that starts `haetty bridge` for each connection; (b') the same with `ssh` to an isolated sshd (127.0.0.1, own keys, the remote is a second dev instance) in front of the bridge; (c) (b) with a delay of D ms added by the relay in each direction (a round trip gains 2D), D = `DELAYS` (default `"10 20 40 80"`).
- Bytes (`examples/attach.rs`, a window's way of reading frames), daemon to client at the relay: a firehose (`yes`), a colour firehose (a loop of `cat` of SGR text), an idle shell, an idle fake claude; plus what `gzip -1`, `zstd -1` and `zstd -3` make of each captured stream (ratio, CPU seconds per MB when the stream is at least 1 MB) and what zlib level 1 makes of each relay chunk alone.
- `RUNS` passes (default 1); medians over the passes at the end.
- `QUIET_LOAD` (default 2): before each pass wait, in `sleep 60` steps (at most `QUIET_TRIES`, default 10), for the 1-minute load average below it; the load at each pass is recorded.

### `scripts/e2e/claude-home.sh`

Sourced: an isolated Claude Code environment (no login, onboarding done, project trusted). Strips the parent's Claude Code markers (`CLAUDE_CODE_*`, `CLAUDECODE`, `CLAUDE_*SESSION*`) so the child is not treated as a child session.

### `scripts/e2e/connections.sh`

```text
connections.sh [PNG-DIR]
```

The Connections screen (stage P5), with a fake Claude Code configuration (`CLAUDE_CONFIG_DIR`, an isolated `HOME`): a local, a project and a user MCP server, skills, a subagent, hooks. Checks:

- the palette opens the screen; Enter runs Claude Code's own command (a recording fake claude first on PATH) in a new tab without haetty's settings: `mcp get`, `mcp list`, `x` then Enter `mcp remove … --scope`, haetty's own `mcp add`;
- `Add a server…` types the command in a shell tab and runs nothing;
- with zsh, both integrations off and a home without a `.zshrc`: the command is typed only after the first-run screen was left (`q`), and without that nothing is typed and the log says so after 5 s (`SKIP` without zsh or without that screen);
- no command tab is saved in a tab set; Claude Code's files are never written;
- `haetty mcp install --print` names the same command.

### `scripts/e2e/coordinator.sh`

```text
coordinator.sh [PNG-DIR]
```

The coordinator's commands (stage P2b). A GUI with one shell tab; `haetty task new` from the repository makes a task and its worker (a fake `claude` that logs its folder, arguments and environment) without a window change. `haetty workers` and `haetty wait worker` follow the hooks a worker sends (running, background, a question, a report); a sidebar click opens the detached worker; `observe-workers`; the proxy folder's `haetty`.

### `scripts/e2e/daemon-crash.sh`

The GUI when its daemon dies (stage S4). Two tabs (a shell, a fake claude with a conversation and a transcript); SIGKILL to the daemon by PID; then a fresh start restores the tabs (new daemon, last to previous, the conversation resumed).

### `scripts/e2e/daemon-kill-shells.sh`

What a daemon killed with SIGKILL leaves of its shell tabs (PW2: the Windows defect "a killed daemon leaves a Git Bash tab's bash", looked at on Linux). A zsh tab and a bash tab (two windows, one daemon) with haetty's shell integration, each with a background job and a fake claude started through the claude proxy (which starts a child of its own). The whole process tree of each tab is listed, the daemon gets SIGKILL by PID, and every process of the trees must be gone within a few seconds.

### `scripts/e2e/design-2-3.sh`

`DESIGN.md §2.3` checks with a fake `claude` (prints nothing, so every non-background pixel is ccterm's own chrome or the cursor) and fake hook and status-line JSON through the real `ccterm hook` and `ccterm statusline`. Pixel analysis: the background is the most common colour; it reports non-grey pixels (|r-g|, |g-b| > 12) and the rows that differ from the background. Cases: one tab (only the terminal and the status row); idle with two tabs and no attention (no accent colour); events without input (hooks, status-line changes, a permission question, Stop on the background tab).

### `scripts/e2e/desktop.sh`, `scripts/e2e/desktop-frame.py`

Usage: `scripts/e2e/xvfb.sh scripts/e2e/desktop.sh [PNG-DIR]` (a release build, or `HAETTY_BIN=`; stage RD1, design/28). Part of `run-all.sh`, after main's scripts (the person, 2026-12-27, waiting item 90); about 25 s in a release build. It ends on `exit $((F > 0))`. It skips when `python3`, `Xvfb`, `xdotool` or `xterm` is missing.

- `HAETTY_DUMP_DESKTOP_PRIVATE_XVFB=1` lets the window's frame dump include the desktop pictures, which are synthetic here.
- Two displays: the window's (from `xvfb.sh`) and a second private Xvfb (1280x800, no tcp) that stands for the remote desktop. A daemon with `DISPLAY` set to the second display runs under the run's own socket and state folders; the fake `ssh` in the run's `bin/` answers `-G` with the real ssh and otherwise runs the last argument (`haetty bridge`) locally, with the remote's environment, so the window reaches that daemon through the real bridge code. The bridge strips `DISPLAY`, which is why the daemon is started first and `Source::Auto` finds its display.
- The stamps are `xterm` windows of one colour (a nearly full-screen block, replaced by a block of the next colour, and a smaller third block). A root colour set with `xsetroot -solid` is not used: the first capture of a bare Xvfb root was black. `desktop-frame.py FRAME.ppm R G B [STEP]` samples the window's frame dump (`HAETTY_DUMP_FRAME`) on a grid and prints `hits samples minx maxx miny maxy width height` for the exact colour; the picture is scaled by nearest neighbour above 1:1, so a solid colour stays exact.
- Steps: Hosts (`SSH: connect`, filter, Down to the desktop row, Enter) opens the tab; the colour appears with the remote's shape, centred; a change on the remote arrives; the xterm shows; keys typed in the tab reach no shell; the `desktop latency n=.. p50_ms=.. p95_ms=.. max_ms=..` line from `gui.log` is read; split right with a terminal beside it (the picture stays in its half, the terminal takes keys, remote changes keep arriving); closing the tab logs the line again.
- Writes only under `$HAETTY_RUN/deskrun`. Stops its processes by PID.

### `scripts/e2e/diff.sh`

```text
diff.sh [PNG-DIR]
```

The diff overlay (stage PM, P3b; `DESIGN.md §13.4`). A Claude Code tab (a fake claude sending the hooks of two edits in a git repository) in a wide window with the sidebar docked. Checks:

- a click on a file of the sidebar's Files opens the overlay over the terminal (side by side from `diff-split-cols`); the keys `n`/`p`, `]`/`[`, `v`, `m`, `j`/`k` move and switch; Esc closes and the frame is the one before; the grid never changes;
- `diff-after-edit` opens it on an edit by itself;
- a narrow window: the sidebar over the terminal, Enter on a file, top and bottom;
- the side-by-side view in the two other bundled themes.

Frame dumps go to `docs/look/p3b-*`. The fake claude changes the files between PreToolUse and PostToolUse, as Claude Code's Edit does. The docked sidebar's ages tick, so frames are compared on the terminal area only.

### `scripts/e2e/dump-sample.sh`

```text
dump-sample.sh BIN OUTBASE PT
```

Inside `xvfb.sh`: dumps one frame of a fixed sample (Linux, X11/Xvfb).

### `scripts/e2e/engine-gui.sh`, `scripts/e2e/engine-headless.sh`, `scripts/e2e/engine.sh`

With `E2E_ENGINE=ghostty scripts/e2e/run-all.sh` (or `native`; without it every session runs on the build's default engine, `native`), `HAETTY_BIN` points at `engine-gui.sh` and `HAETTY_HEADLESS_BIN` at `engine-headless.sh`. They start the real binary (`$HAETTY_E2E_REAL_BIN`, `$HAETTY_E2E_REAL_HL`) with `--engine $E2E_ENGINE` in front of its options; subcommands pass unchanged (`exec`: same PID). `engine.sh` is sourced by `run-all.sh` and `soak-short.sh` (after `here=`) to set this up, and prints the engine the run uses.

### `scripts/e2e/firehose.sh`

Does a firehose tab (`yes`) delay the daemon for everyone? Compares `haetty status` latency idle and under the firehose.

### `scripts/e2e/held.sh`

```text
held.sh [PNG-DIR]
```

A worker made from outside starts held (stage D1; 14 checks, `TOTAL heldrun`). A GUI with one shell tab, started in a folder that is no repository (so the sidebar's Workers is near the top: the click is at 1100,65), the ssh markers of the calling login unset (`haetty mcp --tasks` refuses to serve with them and a moved config folder) and `mcp-task-repos` naming a repository; `haetty mcp --tasks bot` makes a task with `task_new` over stdio (a fake `claude` that logs its folder when it starts). Checks: the record says `by=bot`, the session is held, no claude ran, a click on the Workers line opens a second tab and the fake claude starts in the worktree; with `mcp-task-start = at-once` the window starts a plain claude by itself (the setting is read at the window's start, so the script closes the window and opens a new one after each change of the config file); a worker command that bypasses stays held; a fourth open task is refused; a start that fails (no such program) removes the session and the window and daemon go on. It stops the window by PID and the daemon on every exit path, and does nothing when no window was found.

### `scripts/e2e/ide.sh`

```text
ide.sh [PNG-DIR]
```

haetty as Claude Code's editor (stage P3c; `DESIGN.md §13.9`). `ide-integration = true`; `claude` typed in the shell tab goes through the proxy to a fake claude (`ide-client.py`) that speaks Claude Code's side of the editor connection. Each proposal opens the diff overlay by itself over the terminal (the grid never changes): `a` answers `FILE_SAVED`, `d` `DIFF_REJECTED`, Esc closes it without an answer and it does not open again; Claude Code's `close_tab` then gives `TAB_CLOSED`. The lock file goes with the tab. Frame dump `docs/look/p3c-proposal.png`.

### `scripts/e2e/inline-diff.sh`

```text
inline-diff.sh [PNG-DIR]
```

Claude Code's edit blocks redrawn side by side (stage PD; `DESIGN.md §2.5`). A fake claude (`inline-claude.py`) prints blocks in Claude Code 2.1.330's shape and reports the edits through `haetty hook`. Checks:

- with a docked sidebar the block is redrawn while the program area is at least `inline-diff-min-cols`; a narrow window does not redraw; unified (the palette) redraws nothing;
- `haetty screen` still reads Claude Code's own rows; a block whose hook comes later is redrawn when it comes;
- the mark turns a block back; a drag over the left side copies the line before;
- the program gets 0 bytes and the redraw resizes nothing.

Frame dumps go to `docs/look/pd-real-*`.

### `scripts/e2e/keypad.sh`

```text
keypad.sh
```

The keypad's bytes in a tab (commit 02649c6). With Num Lock off the keypad's 2, 8, 4, 6, 7, 1, 9, 3, 0, the decimal key and 5 are Down, Up, Left, Right, Home, End, Page Up, Page Down, Insert, Delete and Begin, and a tab gets the navigation key's bytes. With Num Lock on they are digits, in the normal keypad mode (DECKPNM) and in the application keypad mode (DECKPAM, `ESC =`). The keypad's 5 with Num Lock off (`KP_Begin`) sends nothing: winit 0.30.13 gives that keysym no named key on X11 and Wayland (Windows: Clear, so Begin there). The keys go through the X server (xdotool, XTest) with its Num Lock state, so winit's own keysym lookup decides. `sent()` sends one key, then `z` as a fence; the bytes between two fences are that key's, printed as hex (empty: nothing).

### `scripts/e2e/leftovers.sh`

run-all's first and last step (stage PK): nothing the tests started is left, and the stable instance is as it was.

```text
leftovers.sh before STATE-DIR        notes the time, the stable processes and the test folders
leftovers.sh after STATE-DIR FAILED  FAIL for a test process still running, a stable process whose PID or start
                                     time (since boot, not the wall clock) changed, and, when no script FAILED
                                     (a failed one keeps its run directory), a test folder left in
                                     $HAETTY_TEST_TMP or a haetty folder left in /tmp
```

`HAETTY_STABLE_OPT` (default `~/.local/opt/haetty`) names the stable install folder.

### `scripts/e2e/lessons.sh`

```text
lessons.sh [PNG-DIR]
```

From hand corrections to checks (stage PL). A GUI whose tab runs a fake `claude` in a repository with a small `docs/RULES.md`. Checks:

- hook events make a rejected write and a repeated failing command; the dim mark comes; nothing is recorded for a rejected write alone;
- the note line (Ctrl+Shift+N and the palette) keeps a note with its group; the second note in a group asks for a check (a note hides the candidates of its second: wait for the next one);
- a note from the command line with an incident, a person's edit as its evidence;
- `e` in the Lessons overlay starts a worker (a fake one) whose verified report turns the group encoded; `m` moves, `x` drops;
- `haetty lesson encoded --rule` changes one `RULES.md` row and its derived lines, nothing else;
- a failed command naming the check logs "caught by";
- `haetty send --wait` returns 0 when delivered and 124 when the receiver stays busy;
- no note, prompt or command text in a log.

### `scripts/e2e/lib.sh`

Sourced by the end-to-end scripts in this folder. Sets `E2E` (this folder), `REPO` (the haetty folder), `BIN` and `HL` (the release `haetty` and `haetty-headless`, or `$HAETTY_BIN` / `$HAETTY_HEADLESS_BIN`), `PROBE`, and test isolation (`scripts/test-guard.sh`: everything is written only in `$HAETTY_RUN` under `$HAETTY_TEST_TMP`). Runs in a heavy-job slot (at most two heavy jobs, `tools/heavy.sh`). Claude Code's own markers are unset so they do not reach programs started here (they would count as child sessions).

- `own_hold [-x] PID...` records each PID with its start time (`/proc/PID/stat`, field 22, read after the last `)`); with `-x` also `readlink /proc/PID/exe` (use it only for a process that has already exec'd, as the exe of a fresh fork still names the shell). Kept in shell arrays of the running script. A PID already gone is not held (one `INFO` line).
- `own_kill [-SIGNAL] PID...` (default TERM) sends the signal only to a held PID whose start time (and exe, if recorded) still match. A PID that is gone or reused, or was never held, gets nothing and one `INFO own_kill:` line; always returns 0. Used with `haetty_reap` so a saved PID is never signalled after the number was reused.
- Linux only. A macOS version would compare `ps -o lstart= -p PID` (a fixed-format string such as `Fri Jan  1 10:23:45 2027`, one-second resolution) taken at hold time with the one taken at kill time.

### `scripts/e2e/links.sh`

```text
links.sh [PNG-DIR]
```

Underline kinds and hyperlinks (OSC 8) in the GUI (`DESIGN.md §2.2`, E5b). A link has no mark of its own; under the pointer it is underlined and its target shows on the bottom row. Ctrl+click opens `http`, `https` and `file` targets only (`HAETTY_LINK_OPENER` stands in for the default program); Ctrl+click on `ssh` is not opened and a hint says why; a plain click opens nothing; the log has the schemes and never a target. Cell geometry: `WIDTH`/`HEIGHT` from `xdotool getwindowgeometry`, padding 10 / 6.

### `scripts/e2e/look.sh`

```text
lookdump.sh TAG OUTDIR [x11|wayland]
```

The look in the real window: a shell tab and a (fake) Claude Code tab. `x11` (inside `xvfb.sh`): dumps of both tabs, the Claude Code tab before and after its first status line, then 20 tab switches with the sessions' sizes compared. `wayland` (WSLg, no input injection): start and status-line dumps only.

### `scripts/e2e/measure.sh`

```text
HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/xvfb.sh bash scripts/e2e/measure.sh [dist|release]
```

`DESIGN.md §3.4` budget measurements (Linux; the GUI parts inside `xvfb.sh`). Built with one profile for all binaries: default `dist` (what the installers ship, libghostty-vt in Zig ReleaseSmall); `release` gives ReleaseFast. Prints, for that build:

- key to frame through the daemon (`examples/latency.rs`, 300 keys): median, p95, max;
- throughput: plain lines, long wrapped lines, SGR-heavy output through a session (`haetty-headless`, `cat`);
- anonymous memory per session with the default scrollback filled (`examples/mem.rs`);
- GUI and daemon anonymous memory and idle CPU with 1 and 4 tabs (Claude Code idle when on PATH, else a shell);
- GUI draw time per incremental frame while typing (trace log);
- chat input beside the panel's program view: `measure-panel.sh` (below), with the test picture built from `crates/haetty-testkit/examples/picture.rs`.

`ENGINE=native`: the sessions run on haetty's own engine (`DESIGN.md §10`); `NOGHOSTTY=1` also builds without libghostty (`--no-default-features`). `gui_case` runs one window: idle 30 s after start, then CPU ticks over 30 s and anonymous memory of the GUI and the daemon. Cases: `claude N` (N Claude Code tabs, idle at the prompt; isolated home, dummy key; skipped without `claude`) and `filled N` (N shell tabs, each with the default scrollback filled: 12 000 lines of 119 characters).

### `scripts/e2e/messages.sh`

```text
messages.sh [PNG-DIR]
```

Messages between sessions (stage PT). A GUI whose tab runs a fake `claude` (C, the coordinator) and a worker `t1` made with `haetty task new` (S, detached); every fake records the bytes it reads. Checks:

- a worker made from the coordinator's tab knows its coordinator;
- `haetty send` queues (also before the worker's first turn) and the daemon delivers whole after the turn ends, never during a permission question; `--list`, `--cancel`;
- `haetty ask` from the worker, answered by `haetty send` and by the person in the sidebar (Workers: `? t1 … · asks`, Enter writes the answer);
- "Stop messages to this tab" from the palette;
- `haetty handoff` (a message to itself, then a new session with the summary: a new detached session, a task whose parent is the tab);
- "Move tab to new window": `t1` opened here (Attach detached sessions), then moved; a second window shows it.

### `scripts/e2e/newtab-program.sh`

```text
newtab-program.sh
```

`new-tab-program` in a real window (Xvfb), with two fake shells (`fakea`, `fakeb`: log their arguments, then `sleep`), `SHELL` set to `fakeb`. Checks, reading the fakes' logs and `state/tabs/last.tsv`:
- unset: the first tab and a new tab (Ctrl+Shift+T) run `$SHELL`, as before the setting;
- set to `fakea -x "two words"`: both tabs run it with `-x` and `two words` as separate arguments;
- a saved tab set (`last`) keeps `fakea` for its two tabs when the setting is changed to `fakeb`, and the new tab runs `fakeb`;
- a program that is not found: the first tab is `$SHELL`, the log says `new-tab-program: "/no/such/prog" is not a file …`, and the saved tab is `$SHELL`, not the missing program;
- a window started with `-- fakeb` keeps opening `fakeb` although the setting names `fakea`.

### `scripts/e2e/profiles.sh`

Shell profiles in a real window (Xvfb), with fake shells (`fakea`, `fakeb`, `fakec` = `$SHELL`, `fish` on `PATH`) that log their arguments and `sleep`. `xdotool key ctrl+shift+N`. Checks:
- two written profiles: the first tab is `$SHELL`; Ctrl+Shift+1 opens the first with its arguments, Ctrl+Shift+2 the second, Ctrl+Shift+9 nothing;
- `profile-order = pb, pa` swaps them; `profile.pa.hidden = true` leaves `pb` as profile 1;
- a fake `fish` on `PATH` is found and `profile-order = fish` makes it profile 1;
- `new-tab-program = pb` (a profile name) opens `pb` for the first tab and for Ctrl+Shift+T;
- a profile whose program is missing opens `$SHELL` and the log says `profile gone: "/no/such/prog" is not a file`;
- `keybind = ctrl+shift+1=unbind` opens nothing; `keybind = ctrl+alt+7=profile:1` opens profile 1.
With `keybind = ctrl+shift+1=unbind` and `ctrl+shift+2=unbind` added to every config the script fails 9 of its 14 checks (2026-12-20).

### `scripts/e2e/orchestrator.sh`

Stage S3 orchestrator end to end (GUI). A fake worker `claude` logs its folder and arguments and records every byte it reads. `HOME` and `CLAUDE_CONFIG_DIR` are inside `$HAETTY_RUN`. Checks:

- a new task through the palette: title, description, the prefilled repository and branch (steps 3-6: scope, related, model, effort are optional, Enter skips);
- states from hooks; a new tab next to the worker opens in its worktree (Claude Code reports no folder; the tab's own one counts);
- a question: the orchestrator holds and the person's keys are not touched;
- ready: the message goes as one paste and Enter;
- blocked, then cleanup on command only.

### `scripts/e2e/processes.sh`

```text
processes.sh [PNG-DIR]
```

The Processes overlay (stage TM). A shell tab whose program starts `sleep 4711` and becomes `sleep 4712` (the session's own program). The palette and Ctrl+Shift+K open the overlay; it lists the child; `x` on the child sends TERM (the child ends, the list shrinks); `x` on the top row ends nothing; Esc closes it and the window logs no further processes line (it asks nothing while the screen is closed). Command lines are in no log.

### `scripts/e2e/git.sh`

```text
git.sh [PNG-DIR]
```

The Git screen (stage G1). Three repositories and a worktree in the run folder (`alpha` with an upstream in a local bare repository, a committed change, a changed and an untracked file; `beta` clean; `gamma` without a commit), the window started in `alpha`, `git-repos` naming the others and a folder that is not a repository. The palette's "Git repositories" opens the screen: four repositories, the states read, the logs (3, 2, 4 and 0 commits) read once each as the selection moves, a commit's diff, the working tree's diff, `t` opens a tab whose shell starts in the worktree, `r` and a second opening read again, Esc closes and nothing more is read. No git line names a repository, branch or folder; `FETCH_HEAD` and the index are unchanged.

### `scripts/e2e/fleet.sh`

```text
fleet.sh [PNG-DIR]
```

The Fleet screen (stage FL), with the isolated sshd and the fake ssh of `remote.sh`. A local tab becomes a Claude Code session through hooks and asks; the palette opens "Fleet" and the waiting line shows it, `fleet --json` names the same row, Enter goes to the tab and closes the screen. Closed, the window logs no fleet line and runs no ssh. A host tab (`c`, a fake claude that asks on a file) connects; opening the screen starts no ssh (the fake ssh's argument files do not grow); the screen's row and waiting counts (the log line `fleet: R row(s), W waiting`) equal `fleet --json`; the window keeps `fleet-on-test-r.json` flagged connected. The window's `fleet: ask` lines must equal the reads its `closed after N read(s)` lines count, and none appear while the screen is closed. After the sshd is stopped the file is flagged not connected, `fleet --json` gives the host as `as_of` and it no longer makes the person wait. Frames `fleet-waiting`, `fleet-list`, `fleet-as-of`, `fleet-folded` (PNG-DIR). The remote tab is made observable through the palette ("Observing: allow"), since only observable rows reach the host file and `fleet --json`; Enter after `Home` (the selection stays where it was when the screen opened). Run through `xvfb.sh` with a release build; 29 checks, passed twice in a row on 2026-12-16 (not in the Windows list).

### `scripts/e2e/dispatch.sh`

```text
dispatch.sh
```

Choosing a host (stage AD): no window. One isolated sshd and the aliases `test-a`, `test-b` (each picks its own remote state folder through `SetEnv HAETTY_FAKE_HOST` and `AcceptEnv`), `test-bad` (a key the sshd refuses) and `test-n` (no `daemon = yes`). The remote `haetty` is a wrapper that prints a canned `fleet --json --self` from a file and runs this build for everything else. Checks the rank (workers, load, memory under 1 GiB, priority, name, an unknown load last), `max-workers`, BatchMode failure with its reason, that no ssh is started for the `daemon = no` host or a marked host, `--dry-run` (nothing made, no state file written, the judging of the mark done in memory only), no fitting host (exit 1), a real start (the remote's answer on standard output, the line on standard error, the record on one host only, `dispatch.json` with the pending task and the choice for the tab), the "not now" mark after the file's clock is moved back 11 minutes and then written by a real choice (not a dry run), the built binary's own `fleet --json --self` on the remote side once the canned file is removed, `haetty hosts` and `--dispatch-again`, and `--host auto`. Everything it started (sshd, the remote dev daemons and their fake claude) is stopped by PID in one `trap` cleanup on every exit. Added to `run-all.sh`. Written in stage AD and not run there (a release check held the machine).

### `scripts/e2e/strip.sh`

```text
strip.sh [PNG-DIR]
```

The git strip (stage LY1, `design/25` §25.4). A shell tab in a fixture repository of four commits (made in the run folder with a fixed identity), a 200-column window, `sidebar = hide`, `git-strip = auto`. Checks: the session's grid is 188 columns (12 for the strip) and the repository was read when the strip became visible; (a) Ctrl+Shift+B hides and shows the strip, each with exactly one `resize session` line and the grids 200 and 188; (b) a new commit and two new branches give zero resize lines, and no `git strip: reading` line follows however long the strip stays up (events only, never an idle timer); (c) Ctrl+Shift+] gives 160 columns and Ctrl+Shift+[ 188, one resize each; (d) with `select-prog.py` (mouse reports on) a click at window column 22, row 5 reaches the program as column 11, row 6, a click on a commit row of the strip reaches it as nothing and opens the Git screen (Esc closes it), a click on the strip's line sends nothing; (e) a drag of the line to column 25 changes nothing until the release, then one resize (26 columns, 174 for the session), nothing reaches the program, and `git-strip-wide-width = 26` and `git-strip-select = wide` are in the state file; with `git-strip = off` the key changes nothing and nothing is read. Frames `strip-narrow`, `strip-wide`, `strip-outline` (PNG-DIR). Run through `xvfb.sh` with a debug or release build (`HAETTY_BIN`). Added to `run-all.sh`.

### `scripts/e2e/panel.sh`

```text
panel.sh [PNG-DIR]
```

The sidebar panel (stage LY2, `design/25` §25.5). `sidebar-panel = on`, a 130-column window with the sidebar docked, a shell tab that runs a fake `claude` (a script in the run folder that sends the hooks `SessionStart` and `UserPromptSubmit` with a `transcript_path` in the run folder's Claude config, and after `step2` and `step3` appends a `TodoWrite` line to that transcript and sends a `PostToolUse` hook): so the tab's `ClaudeInfo.transcript` is a file the script grows. Checks: a shell tab reads nothing (no `panel: reading` debug line); the tab becoming a Claude Code tab keeps the session's grid and the transcript is read once its state arrived; Ctrl+Shift+H twice leaves `sidebar-panel-fold = folded` in the state file, once more `open`; Ctrl+Shift+J once gives `sidebar-panel-view = todo`, twice more the default again (not written); all of these give zero `resize session` lines and the same grid (the panel is inside the sidebar); a new list in the transcript is read after the hook and gives zero resize lines; a second list the same; no read follows however long the panel stays up (events only, never an idle timer). With `sidebar-panel = off` the two keys change nothing and nothing is read. What the panel draws is not read from the frame here: the frames `layout-panel-*` and the unit tests of `paneldraw.rs` and `paneltail.rs` cover that. Frames `panel-shell`, `panel-claude`, `panel-keys`, `panel-todo` (PNG-DIR). Run through `xvfb.sh` with a debug or release build (`HAETTY_BIN`). Added to `run-all.sh`.

### `scripts/e2e/panel-prog.sh`

```text
panel-prog.sh [PNG-DIR]
```

The program view of the panel (stage LY5, `design/25` §25.5.5), inside `xvfb.sh`, a release build and the test picture (`cargo build --release -p haetty-testkit --example picture`, built by the script when missing; `HAETTY_PICTURE` names another). The GUI starts with `CLAUDECODE`, `CLAUDE_CODE_SESSION_ID`, `CLAUDE_CODE_CHILD_SESSION`, `CLAUDE_PID`, `HAETTY_SESSION`, `HAETTY_SESSION_ID`, `HAETTY_PROXIED` and `HAETTY_PROXY_DIR` set, so the environment check means something. Checks, in order: with no `sidebar-panel-confirmed` hash a program view starts nothing; Ctrl+Shift+E, Down thirty times and Enter (the panel's title row is the last hit) runs it and the log has `panel program started, view video, pid N`; the program's `/proc/PID/environ` has `TERM_PROGRAM=haetty` and none of the markers above, its folder is the home folder; the state file holds a 64-digit hash and nothing of the command; an unmapped window (`xdotool windowunmap`) leaves the program running and the GUI's CPU ticks over 3 s fall below half of the mapped ones; Ctrl+Shift+J ends the program by pid (and `panel program ended, view video, pid N` is logged; the command line never is); three more presses come back to the view and the confirmed hash starts a new run by itself; Ctrl+Shift+H ends it, again starts a new run; Ctrl+Shift+S ends it, again starts a new run; a new tab, a tab switch and closing that tab leave it running; closing the last tab (Ctrl+Shift+W twice) ends the window and the program; the debug log has the `snapshots taken` count. A window started with the confirmed hash runs by itself. A window started with a changed command runs nothing until Enter; with a program running, a command changed in the config and `reload config` from the palette keep the old program (same pid, no new start) until Enter, which ends it and starts the new one. Last, a view whose program ignores hang-up (`sh -c "trap '' HUP; exec sleep 1000"`) survives the view change for 2 s and is gone by 6 s (SIGTERM to its pid and group). Waits are by the program's pid (`kill -0`, `/proc/PID/status` for a zombie), never by name. Added to `run-all.sh`.

### `scripts/e2e/measure-panel.sh`

```text
HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/xvfb.sh bash scripts/e2e/measure-panel.sh [KEYS [DELAY_MS]]
HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/xvfb.sh bash scripts/e2e/measure-panel.sh idle [SECONDS]
```

Chat-input latency beside the program view (stage LY5, `design/25` §25.5.6); called at the end of `measure.sh`, not part of `run-all.sh`. `ROUNDS` (third argument, default 1) repeats the three runs, in the same order, for a noise estimate. Three runs on one build, one after the other, each a 160x40 window with the sidebar docked and a tab running `crates/haetty-core/tests/helpers/probe.py echo-input`, a trace log, `KEYS` (300) characters typed by `xdotool type --delay DELAY` (60 ms): `baseline` (`sidebar-panel = off`), `panel30` (a program view running the test picture at 30 fps, confirmed through a hash in the state file) and `folded` (the same, `sidebar-panel-fold = folded`). Each run prints the machine's load average first and then, as one TSV line: the numbers of `frame drawn in N us (full false)` samples with median and p95, `key to present N us` samples (the GUI's new trace line: from the key press with text to the end of the draw of the first frame whose screen has a higher sequence number than when the key arrived) with median, p95 and max, the GUI's CPU ticks over the typing, the panel snapshots (the `panel program: N snapshots taken` debug line), the GUI's `VmRSS`, the number of program starts, the panel events (`panel event handled in N us (patched|composed)`: how many were patched into the composed snapshot, median, p95 and max) and the daemon's own `latency` p95 (`examples/latency 300`, started after the typing while the GUI still runs, when the binary is there). The pass rule is evaluated and printed on the median of the rounds (one run on a shared machine is noise-bound: other sessions' builds moved a baseline p95 between 6 and 23 ms): key-to-present p95 at most 1 ms above the baseline with the panel at 30 fps, no sample of any round above 16 ms (above the baseline's own worst sample when that is larger), the folded runs' CPU within 10 ticks or 10 % of the baseline and zero snapshots and starts; each round's numbers are printed as `info` lines. After the table come the parts of each run's keys (`key split`, `keysplit.rs`).

`idle` types nothing: four windows left alone for `SECONDS` (60) after 20 s (`sidebar = hide`, the sidebar, the panel with the workflow view, the panel folded), one line each with the voluntary context switches and CPU ticks of the GUI and the daemon and the GUI's `loop turns` at both ends. No pass rule.

### `scripts/e2e/real-claude-login.sh`

```text
real-claude-login.sh [SECONDS]
```

One real Claude Code run WITHOUT credentials (stage R7, `design/14 §14.10`, approved once; not in `run-all.sh`). An isolated `HOME` and `CLAUDE_CONFIG_DIR` under `$HAETTY_RUN` hold nothing: no login, no settings, no copy of any real file. A dev daemon starts the installed `claude` as a task's worker (`haetty task new`, observable), so its screen and the hooks that reach the daemon can be read; nothing is typed to it and no turn starts; it is stopped by PID. Prints what the screen showed, the events that arrived, and the worker's state.

### `scripts/e2e/record-claude.sh`

Records Claude Code's terminal output (its TUI only: nothing is submitted, no API call) for the VT fuzz corpus. `HOME`, `CLAUDE_CONFIG_DIR` and the project are in `$HAETTY_RUN`; a fake key; `CLAUDE_CODE_*` etc. removed. The fake key and the run path are never kept in the corpus: both are replaced by same-length filler.

### `scripts/e2e/regression.sh`

```text
regression.sh TAG
```

Regression run (inside `xvfb.sh`). Isolated daemon (own socket and state dir). Checks:

- keys, Shift+Enter, paste, wheel, focus through the GUI (probe); OSC 52 copy; resize with a padding frame dump;
- Ctrl+C twice exits Claude Code (6 s settle after start);
- IME preedit with ibus-hangul over XIM. ibus-hangul >= 1.5.5 starts in Latin mode (gsettings `initial-input-mode='latin'`), so keys pass through without preedit. A private keyfile GSettings backend (and `XDG_CONFIG_HOME`: ibus keeps its address file there) makes the engine start in Hangul mode whatever the real user's dconf says, and keeps ibus from writing into the real `~/.config/ibus`;
- late combining marks and VS16 in a later read than their base (`DESIGN.md §10.8`): the headless screen and the GUI frame show it, the frame byte for byte as when everything arrives in one read;
- tabs: new tab gets the input, Alt+1 switches back, close needs two presses (also from the palette's Close tab: the first Enter only warns, the hint frame is dumped), palette runs actions, a config-file keybind works; tab bar frame dump;
- tab sets: "last" follows the tabs; a new window reopens them (set "previous"); `restore-tabs false` does not; install-desktop files; X11 `WM_CLASS` and window icon;
- reattach after a crashed window (`DESIGN.md §3.8`) with a fake `claude` that logs every start with its arguments: after `kill -9` of the GUI, running sessions are reattached, nothing restarted, no `--resume`; with an explicit program one new tab; with the daemon gone too, tabs are restored from the tab set with `--resume` once per conversation; palette "attach detached";
- frame dumps for Hangul two-cell and monochrome symbols (looked at by hand).

`stop()` ends the window and the daemon: a killed window leaves its sessions in the daemon, and the next window would reattach them (wanted in use, not between independent sections).

### `scripts/e2e/remap.sh`

```text
remap.sh [PNG-DIR]
```

A window that is unmapped and mapped again is painted in full (issue #1, fixed in 70f97a4). X11 keeps no contents of an unmapped window; on map the server sends Expose (winit: `RedrawRequested`), and an unchanged screen must still be drawn whole. Xvfb has no window manager, so the window is unmapped and mapped directly (what a minimize and restore do to it). The window's own pixels are read from the X server (`import`, not haetty's frame dump, which is haetty's canvas and was right all along) and compared with the pixels before. The program is idle with text on several rows, so a lost frame cannot pass for an empty one.

### `scripts/e2e/claude-kind.sh`

```text
claude-kind.sh [PNG-DIR]
```

The kind of claude in a shell tab's foreground (`fgproc.rs`, the person's item 103), Linux only: a stand-in `claude` (`claude-standin.c`, built with `cc` into the run folder; it records its arguments and waits) runs in the first of two tabs by its absolute path (outside), as a plain `claude` through the proxy (integrated: its first argument is haetty's `--settings`), as `claude remote-control`, `claude mcp serve` and `claude -p hi` (bare). Each kind is read from the window's debug line `claude in front: …` within 4 s (two checks), and `none` within 4 s after Ctrl+C; the log never names a command word. What the sidebar draws for each kind is in `sidebar.rs`'s unit tests.

### `scripts/e2e/remote-install.sh`

```text
remote-install.sh
```

`haetty remote install HOST [--activate]` (stage R5, `design/14 §14.8`) against an isolated sshd (127.0.0.1, its own keys, known_hosts and ssh config through `HAETTY_SSH_CONFIG`) whose logins start in a fake remote `HOME` under the run folder, with a fake `uname` first in the remote PATH. Before it replaces `HOME` it keeps the real home's rustup, cargo and zig caches (`RUSTUP_HOME`, `CARGO_HOME`, `ZIG_GLOBAL_CACHE_DIR`), so its builds fetch nothing: with an empty zig cache a build fetched libghostty's dependencies from the network and once stalled for 3 h. The installing haetty is a test build (`--features update-test`: it trusts the TEST-ONLY key and CA) that reports 0.90.1 at a known commit; a local HTTPS release server serves that exact release, signed. Checks:

- Linux x86_64 with Enter copies the files into `~/.local/opt/haetty/<version>-<commit>/` of the fake home (sha256 equal, `INSTALLED`, read-only folder) and sets the link;
- a second run over another link leaves it; `--activate` moves it;
- aarch64 and a Windows answer (a POSIX sshd on Windows: not served) are refused with nothing copied; a host whose glibc is older than the binary needs is refused before the plan's Enter;
- end of input, a letter or a space instead of Enter copies nothing;
- a host without `daemon = yes` (or with `daemon = no`) is refused before any ssh runs;
- a release of another version or commit is refused after `uname`;
- no remote daemon was started or touched.

### `scripts/e2e/remote-install-win.sh`

```text
remote-install-win.sh
```

`haetty remote install HOST [--activate]` to a Windows host (design/14 §14.15) with no login at all: a fake `ssh` first in `PATH` (`fake-win-ssh.py`, run with `python3 -I`) records its arguments, decodes each `-EncodedCommand`, recognises the step by its `$haettyStep` line and plays it on a fake `%LOCALAPPDATA%\Programs\haetty` under the run folder (a symlink stands for the junction); its answers (`os`, `build`, `arch`, `localappdata`, `elevated`, a file whose bytes it changes, a cmd-style failure for a POSIX probe) come from `conf.json`. The installing haetty and the signed release are `remote-install.sh`'s, with an `x86_64-windows` zip. Checks:

- with Enter, the steps run in order (resolve, probe, exists, prepare, four files, sums, finish, link), the files land read-only with equal sha256 and `INSTALLED`, and `current` points at the new folder; nothing else appears under the fake `LOCALAPPDATA`;
- the plan names the build, the folder, what stays untouched and what a daemon started over ssh lacks; no output shows a command line; every step is one `powershell -EncodedCommand` line under 8191 characters, with no ssh option of haetty's own;
- another version's `current` stays (with the `--activate` hint), `--activate` swaps it, a real folder named `current` is never touched;
- a file changed in transit is refused and its `.partial` folder removed;
- `ARM64`, build 17134, no `LOCALAPPDATA` and a non-Windows answer are refused before the plan (exit 2); an administrator account is installed with the plan's line on the elevated daemon;
- end of input or a letter instead of Enter copies nothing; a host without `daemon = yes` is refused before any ssh;
- `shell = posix` on a host that answers like cmd ends with the setting's name (exit 2).

It shows the client's side only: whether the PowerShell does on a real Windows host what the fake plays is the Windows PC's check (`history/2026-12-29-remote-install-win.md`, "Checks on a real Windows host").

### `scripts/e2e/remote-messages.sh`

```
remote-messages.sh
```

Stage R8: messages between two machines through the window's link, with an isolated sshd and a fake claude as a task worker on each side: send in both directions (the header names the sender), a pair that is off at the receiver refused with its reason, the 31st message of an hour refused, the palette's Stop and Receive messages from HOST, and `not connected (no window holds its link)` after the window closed. Not run on kramers when it was written (a release check held the machine).

### `scripts/e2e/remote-task.sh`

```text
remote-task.sh [PNG-DIR]
```

Work sent to another machine (stage R7, `design/14 §14.10`). The same isolated sshd as `remote.sh` (127.0.0.1, its own keys, `HAETTY_SSH_CONFIG`) whose logins are a second haetty instance ("the remote": its own socket, state, config and `HOME` under the run folder) with a fake `claude`, never the real one. Checks:

- refusals made before anything runs (a host without `daemon = yes`, another version, no repository, no commit): nothing is made and the line names what is missing with the fetch command;
- `task new --host` makes the worktree and record on the remote and none here; a title with quotes and substitutions arrives as one word; the brief comes on stdin;
- the local sidebar's Workers has the remote's workers (the log names the state each time it changes) and keeps them while the host is unreachable;
- a drop (sshd's connections killed by PID) during the work: the fake keeps writing, `wait worker --host` reconnects and returns the state; a timeout is 124;
- `handoff --host` keeps the summary in the remote's `<state>/handoffs/<task>.md`;
- a Program paste (`ssh HOST haetty send`) to a remote worker that asks a permission question is held, 0 bytes delivered.

### `scripts/e2e/remote-start-refused.sh`

```text
remote-start-refused.sh [PNG-DIR]
```

A remote tab whose start the remote daemon refuses, in a real window (waiting item 93,
[record](../history/2026-12-27-remote-start-refused-test.md)). The isolated sshd and second haetty instance of
`git-remote.sh`, but the remote's `~/.local/bin/haetty` is a wrapper that runs haetty in a user and mount namespace of
its own (`unshare -rm --propagation private`, then `unshare -U --map-user/--map-group` back to the real uid, the nesting
`xvfb.sh` uses) with a test file bind-mounted over `/bin/sh`. With that file at mode 644 the daemon's start of `/bin/sh`
is refused (`cannot start "/bin/sh": Unable to spawn /bin/sh because it is not executable …`); mode 755 (it runs
`/usr/bin/bash`, since on Ubuntu the bind covers `dash` too) removes the cause with nothing restarted. The mount exists
only in that namespace: `/bin/sh` outside is checked before and after the run (inode, mode, sha256, executable). Without
an `sshd` or with the namespace not allowed the script prints `SKIP` with the reason and `TOTAL remotestart: 0 passed,
0 failed`, which `run-all.sh` counts as a failure, not a pass.

The window has no text dump, so a line is not read as text: `cell-pattern.py` compares the cell pattern (each cell blank
or inked) of the frame dump with the expected sentence's. The config sets the padding to 0, so the cells are the frame
size divided by the grid (`cell_w`, `cell_h` from the window's log). The expected sentence is built from the reason in
the window's own log line; the words themselves are covered by the unit tests of `app_remote.rs`. Checks:

- the bottom line's cell pattern matches `test-r: <why> · Enter to retry`, and that pattern differs from, and neither
  holds nor is held by, the other lines that place shows here (`test-r: connecting`, the not-connected note, the lost
  line, an empty line); no `test-r: connecting` pattern in the frame;
- nothing tries the start again by itself (3 s); x, y, space, Escape and ctrl+Return start nothing, show no note and
  change nothing (Escape and ctrl+Return are bound to nothing, so they reach the tab);
- with the cause removed a second tab on the host starts and the refused tab is left alone, its line unchanged after
  alt+N; Enter tries it once and it starts, the line goes, and a command typed then runs as typed (the dropped keys
  never reached its shell);
- with the cause back, the Git screen still reads the host; `f`, `p` and `t` on the remote repository are each refused,
  the screen stays, no tab is made, and a line's cell pattern matches `test-r: cannot start …` (the note line); with the
  cause removed `f` opens the fetch tab;
- no process of the remote side is left (the remote daemon's pid and its children, taken from `status --json` and
  `pgrep -P` before the stop, and no command line naming the run folder; no process's environment is read), and
  `/bin/sh` outside is the same file as before.

Run as `bash scripts/e2e/remote-start-refused.sh` inside `xvfb.sh`; not yet in `run-all.sh`.

### `scripts/e2e/remote.sh`

```text
remote.sh [PNG-DIR]
```

Remote-daemon tabs (stage R2, `design/14 §14.8`–`§14.9`) against an isolated sshd (127.0.0.1, its own keys, known_hosts and ssh config through `HAETTY_SSH_CONFIG`) whose logins are a second haetty instance ("the remote": its own socket, state, config and `HOME` under the run folder, the same build as `~/.local/bin/haetty` there). Checks:

- Enter on the Hosts screen for a host with `ssh-host.NAME.daemon = yes` opens a tab of the remote daemon (not an ssh tab), the host in the tab name; a fake claude there reports through the remote's hooks and the local sidebar shows it;
- the drop (the connection's sshd killed by PID, the listener stopped): the remote session and its program keep running, the tab says `connection lost · reconnecting`, a key typed meanwhile never arrives; sshd back on the same port: the tab reconnects by itself to the same session and rows;
- a window started again reattaches the remote session from the tab set (decision 20);
- a passphrase question waits on the tab's line and the typed answer logs in;
- a host without `daemon = yes` still gets a plain ssh tab and no bridge;
- stage R3: the remote tab's sidebar gets the remote machine's task records, tools and git changes, not this machine's (the remote logins start in the remote's `HOME`, so nothing reads this machine's real home);
- stage R4: the session browser across machines shows this machine's rows and the connected host's (its list kept for later); Enter on the host's row continues it there with `--resume`; a window not connected to the host shows its last list as of the time it came, with no ssh run.

### `scripts/e2e/run-all.sh`

```text
HAETTY_TEST_TMP=/tmp/haetty-test [E2E_ENGINE=ghostty|native] scripts/e2e/run-all.sh [--no-build]
```

Every end-to-end check of a release build, Linux (Xvfb): the regression run, `DESIGN §2.3` (system and integrated decorations), theme change, the integrated title row, the repaint after an unmap and map, underlines and hyperlinks, tab features, the orchestrator, the GUI after a daemon crash, the shell tabs' processes after a SIGKILL to the daemon, the first window at 100-200 % scale, the settings button and panel, the in-app update (two test builds, a local release server), the sidebar, the diff overlay, haetty as Claude Code's editor, text selection, the keypad's bytes with Num Lock off and on, the coordinator commands, the messages between sessions, the lessons (corrections to checks), the session browser and the tailnet way to a remote daemon.

Prints each check's FAIL lines and TOTAL; exits with the number of scripts that had a failure (77: no Xvfb). Runs in a heavy-job slot (`tools/heavy.sh`).

### `scripts/e2e/scale.sh`

The first window at 100, 125, 150 and 200 % (`WINIT_X11_SCALE_FACTOR`; A7). For each scale, with `--cols 80 --rows 24`: the program in the tab sees 80x24 (`stty`), the daemon has the session at 80x24, and the window's pixel size is the one the log says was asked for that grid at that scale. Wayland's late scale event (a fractional scale arriving after the surface is shown, the kramers case) cannot be made here (no compositor with fractional scaling): `docs/person-checks.md` item 32.

### `scripts/e2e/select.sh`

```text
select.sh [PNG-DIR]
```

Text selection and copy (stage PX; `DESIGN.md §2.1`, `§3.7`). A zsh tab. Checks: drag then Ctrl+Shift+C into the clipboard; copy-on-select into the primary selection; a wide character from either cell; double click (a word), triple click (the whole wrapped line), Shift+click, Alt+drag (a rectangle); Esc and typing clear it; a middle click pastes the primary selection; a drag onto the tab bar scrolls into the scrollback. A program with mouse reporting on the alternate screen gets a plain drag, not a Shift+drag, and a selection goes when it rewrites the row. A selection inside the diff overlay. OSC 52 still reaches the clipboard. The grid never changes while selecting. Only Xvfb's clipboard is used. Frame dumps go to `docs/look/px-real-*`. `drag COL ROW COL ROW [MODIFIER]`.

### `scripts/e2e/sessions.sh`

```text
sessions.sh [PNG-DIR]
```

The session browser (stage P4). 500 fake transcripts (`fake-transcripts.py`: broken lines, one in progress, one without a name, one renamed, subagents) and a big one (`SESS_BIG_MB`, default 300). Checks:

- `haetty sessions --json` cold and from the saved index (budget: 200 ms, +10 MB);
- the overlay from Ctrl+Shift+O and the palette;
- Enter continues a closed conversation in a new tab (`--resume ID` to the configured claude) and then goes to that tab instead of a second one; `f` forks (`--resume ID --fork-session`); `d` shows the last Edit; `r` names, `p` pins, `h` hides (haetty's state folder only);
- a claude without the integration in a shell tab is found by its project.

### `scripts/e2e/settings-look.sh`

```text
settings-look.sh OUTDIR
```

Screen dumps of the settings button and panel for `docs/look/` (stage PS, `DESIGN.md §2.4`). A fake Claude Code tab (no status line yet, then with one), a shell tab before and with the pointer at the corner, the panel in each group, a narrow window (the groups on one line), and the three built-in themes.

### `scripts/e2e/settings.sh`

```text
settings.sh [PNG-DIR]
```

The settings button and the settings panel (stage PS, `DESIGN.md §2.4`, `§3.16`). A shell tab whose program records every byte it reads and turns mouse reports on when asked (the file `mouse-on`); a Claude Code tab (a fake `claude`) asked for a permission through the hooks. Checks: the three ways to open the panel (button, Ctrl+`,`, palette); the button over a shell tab's corner only near the pointer and gone on a key or under mouse reports; the theme preview (the list moves, the window shows it) and Esc going back with nothing written; a font-size change (one session resize, saved with comments and unknown keys kept, a backup, kept after a restart: the same 80x20 grid needs a wider window at 14 pt); nothing reaching the program while the panel is open; a permission-waiting tab unchanged.

### `scripts/e2e/sidebar.sh`

```text
sidebar.sh [PNG-DIR]
```

The sidebar and the claude proxy (stage PH, H1 and H2; `DESIGN.md §13`). A shell tab in a wide window; `claude` typed in it runs through the proxy (a fake claude that records its arguments and sends recorded-shape hooks: SessionStart, a prompt, five agents of which one nested and one in the background, a question of one agent). Checks:

- the tab becomes a Claude Code tab with the sidebar's Agents, `haetty agents` lists them, the grid never changes; `q` ends it and the tab is a shell again;
- the tab set keeps the conversation and a restart resumes it in the shell;
- a narrow window: the sidebar over the terminal (Ctrl+Shift+S), an agent's record (Enter);
- idle CPU with five agents running (the sidebar redraws their elapsed times once a second);
- a zsh whose `.zshrc` puts `~/.local/bin` first (the shell integration, stage PI, I1): `claude` typed in the tab still goes through the proxy;
- the docked sidebar from the keyboard (stage PI, I2): Ctrl+Shift+E takes it, typing stays out of the program, Esc gives it back;
- the wide Claude Code tab with agents in the two other bundled themes.

Frame dumps go to `docs/look/ph-*`.

### `scripts/e2e/soak-short.sh`

```text
HAETTY_TEST_TMP=/tmp/haetty-test [E2E_ENGINE=ghostty|native …] scripts/e2e/soak-short.sh OUT.csv
```

The short soak (P1c, 2026-11-12): part of the candidate check for a tag (`docs/SELF-HOSTING.md`, "Dev → stable"). `soak.sh`'s operations and verdict rule (`scripts/e2e/soak-verdict.py`) in 600 s instead of 3600 s. Numbers measured on kramers 2026-11-12, both engines (`docs/history/2026-11-12-p1.md`, "P1c"):

- 600 s: `soak.sh` scales the hour's counts by 600/3600: 33 tab open/close, 8 detach/attach, 3 tasks, 2 theme changes (46 operations, about 150 s of their own time, about 7 s apart; the last ends about 2 min before the end).
- The verdict needs at least half the run (300 s) after the latest full time, so every tab's scrollback must be full within about 4 min. The slow tab prints 5 rows/s. `SOAK_LIMIT` 160 000 bytes holds about 740 of its rows on haetty's engine (about 216 bytes a row): full after about 150-185 s (measured: 155 s). libghostty keeps 350-730 rows in page steps at this limit (as at 800 000) and is full in the first minute. The burst tab is full in 30 s.
- Samples every 30 s: the full time to the half minute, about 20 samples.
- The rule is the hour's: threads, fds, descendants and sessions unchanged; GUI and daemon anonymous memory at most 4 MB above their values at the full time (measured: +0.6 MB native, +1.3 MB libghostty).

### `scripts/e2e/soak.sh`

```text
HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/xvfb.sh bash scripts/e2e/soak.sh OUT.csv [DUR]
```

Soak v2 (T4), Linux: one GUI window for `DUR` seconds (default 3600) with four tabs (a burst of 500 coloured lines every 10 s, a line every 0.2 s, two idle) and, spread over the run, the operations a person does:

- 200 x open a tab and close it (Ctrl+Shift+T, Ctrl+Shift+W twice);
- 50 x detach a tab and attach it again (palette);
- 20 x make a task (palette "New task"), let its worker end (a fake claude that prints a line and ends after 3 s), close its tab, remove its worktree (palette);
- 10 x change the theme (config file and palette "Reload config").

That is 280 operations in a fixed interleaving, evenly over the run; a shorter `DUR` (a trial) scales the counts down. The operations take about 910 s of the hour themselves.

Every 300 s (`SOAK_SAMPLE_S`), between operations (no tab of an operation open): the GUI's and the daemon's threads, file descriptors and anonymous memory, the daemon's descendant processes, the sessions, the task worktrees left. The task must exist before it is removed; only a task made and removed counts as done (the verdict's `tasks_done`).

Verdict: `scripts/e2e/soak-verdict.py` (its header has the rule; `scripts/e2e/windows/soak-verdict.ps1` is the same rule for Windows). In short: threads, fds, descendants and sessions unchanged from the first sample; task worktrees 0; per session, the full time (its rows stop growing; on libghostty, whose rows go up and down by a page, the time they reach the band its pages hold, and a FAIL only above that band); from the last full time on, at least 30 min, and the GUI's and the daemon's anonymous memory at most 4 MB above their values at that time; every operation done; alive.

`SOAK_LIMIT` (default 800000 bytes) is the test's scrollback limit, the same for both engines (`DESIGN.md §10.11`); the product default is 12 MB. Measured in the one-hour runs of 2026-11-09: the burst tab is full after about 5 min (native 2 578 rows, libghostty 686 at the end), the slow tab after about 15 min (native 3 703 rows at 907 s). libghostty keeps two pages of 387 rows here (the limit is below its minimum of two pages, so the short soak's 160 000 bytes give the same) and drops the oldest page when it needs a new one: its count goes up and down between 352 and 738 rows, and the verdict judges it by that band. The rule needs the baseline plus 30 min inside the run, so 800 000 bytes leaves more than 30 min of judged time in a 60 min run. `SOAK_SAMPLE_S` is 300 for the hour; the short soak (`soak-short.sh`, 600 s) samples every 30 s and is part of the candidate check for a tag. `sbmax` prints the largest scrollback of a session in rows (-1: the build does not report it); `srows` prints `id:rows` of every session, `;` between.

### `scripts/e2e/ssh.sh`

```text
ssh.sh [PNG-DIR]
```

SSH tabs and the Hosts screen (stage P6) against an isolated sshd: a temporary port on 127.0.0.1, temporary host and user keys, a temporary known_hosts, an SSH config of its own (`HAETTY_SSH_CONFIG`, so ssh gets `-F` and never reads `~/.ssh`), and the remote session's `HOME`, `ZDOTDIR` and `SHELL` inside the run folder (sshd's `SetEnv`), so no real shell startup file is read. `tailscale` is a fake that prints a status. Checks:

- `haetty ssh --list` (Include followed, a wildcard host left out, Match applied, the merge with tailscale);
- the Hosts screen from the palette; Enter connects in a new tab, in its folder, with the host in the tab name;
- the remote shell's `COLORTERM`, `TERM_PROGRAM` and `TERM`; a 24-bit colour on the screen; Hangul's width;
- `c` runs the host's command (`ssh-host.test-b.command`);
- the drop (the connection's sshd killed by PID): the tab stays and Enter reconnects; a saved tab set reconnects once;
- `haetty ssh HOST` opens a window whose tab is that connection; ssh's arguments (no forwarding).

### `scripts/e2e/tabs.sh`

Stage S2 features end to end with a fake `claude` (logs its arguments) in a git repository. Claude Code's folder is `CLAUDE_CONFIG_DIR=$W/claude`, `HOME=$W/home`. Checks: branch names (a Claude Code tab in a repository is named `proj:feat/x`); rename (shortcut and palette; the name is not logged); diff views on tab 1 (an Edit hook pair, an untracked file made by "Bash", a credential-like file); closed tabs (close tab 2, a conversation with a transcript, and reopen it from the palette with `--resume`; before the new session reports its id a second closed entry for the conversation must not resume it again); detach tab 1 and attach it again.

### `scripts/e2e/tailnet.sh`

```text
tailnet.sh [PNG-DIR]
```

The tailnet way to a remote daemon (stage TS, `design/14 §14.14`). The remote is a second haetty instance (its own socket, state, config and `HOME` in the run folder) whose daemon runs with `tailnet-listen = on` on 127.0.0.2. A fake LocalAPI (a Unix socket, python3) stands for tailscaled and answers `status` and `whois` (the node's name comes from a file, so one case is "not allowed"); a fake `tailscale` on PATH gives the Hosts screen its device rows (every device's address is 127.0.0.x); a TCP relay stands for a network that drops. No real tailscale or tailscaled; the isolated sshd of `remote.sh` serves the ssh fallback. Checks:

- a device row without an ssh host (Enter): a tab over the tailnet, the host marked `ts` in the tab set, typed keys reach the remote shell, nothing ran ssh; the remote's log names the node and not its address;
- a node `tailnet-allow` does not name: the refusal stays on the tab's line (`refused by HOST: not allowed`), the retries stop, Enter tries again;
- decision 33b: the same refusal on a host with `ssh-host.NAME.daemon = yes` goes to the ssh bridge;
- a device whose daemon does not listen and has no ssh daemon line gets the plain ssh tab of before;
- a drop (the relay closes every connection, then goes silent): `connection lost · reconnecting`, keys typed meanwhile never arrive, the same session and rows again; a silent connection is detected by the 15 s ping unanswered for 45 s;
- a window started again reconnects the `ts` tabs by itself the same way (decision 20).

### `scripts/e2e/tailscale.sh`

```text
tailscale.sh
```

Tailscale on the Hosts screen (stage T1, `design/14 §14.11`) and OSC 7501 marks (P-R1). `tailscale` is a fake on PATH that records every call's arguments and answers from a state file; no real tailscale, tailnet or sudo is touched. Checks: the state line read from `status --json`; `u` arms the change and runs nothing; Enter runs it in a new tab; `status` is read again when that tab ends; an "Access denied" answer makes the next change `sudo tailscale up` (shown, then Esc: never run); `x` picks an exit node; `p` pings; no subcommand outside `status`, `ping`, `up`, `down` and `set --exit-node`. Then OSC 7501: with `program-status = on` an SSH-shaped tab whose program reports `blocked` gets the `?` mark; with it off the probe gets no answer.

### `scripts/e2e/themes.sh`

Theme change while running: open tabs (palette reload, focus reload) and reattached tabs. Checks: config changed and applied with the palette's "Reload config"; config changed and applied when the window gets focus again (another window had it); the window dies, the config changes, a new window reattaches both sessions. `check LABEL BG RED` compares the background and theme colour 1.

### `scripts/e2e/titlebar.sh`

`decorations = integrated`, on Xvfb (no window manager). The title row (60 columns, 11 rows: title + 10, padding 10 / 6), hover (the close glyph turns from dim to the foreground colour: no pixel of the close cells is brighter than the dim colour before, and the brightest one is at least halfway from dim to the foreground under the pointer; the brightest pixel, not an exact colour, so a thin `×` with no fully covered pixel still passes, as IBM Plex Mono's does), which window calls the clicks make (no WM to carry them out: checked in the log), tab clicks still select with two tabs, and the close button. Then, with a listening fake window manager (`fake-wm.py`), the buttons with the settings panel, the session browser or the palette open still act (it carries out maximize and minimize, so `xprop` and the map state show them). Buttons on the left (GNOME `close,minimize,maximize:` through `HAETTY_TITLE_BUTTONS`): a frame dump. Button order on the right: 0 minimize, 1 maximize, 2 close.

### `scripts/e2e/update-timing.sh`

```text
update-timing.sh
```

Inside `xvfb.sh`, after `update.sh` built its test binaries: the window's start time and its draw time while typing, with the update check off and with the check running against a server that never answers (a TCP listener that accepts and stays silent: the TLS handshake hangs until the 30 s timeout). The check runs on the updater's own thread, so both numbers should not move (stage PU, U2). `run SLUG LABEL CONFIG-LINE`; the log shows "asking" when the check started and the result when done.

### `scripts/e2e/update.sh`

```text
update.sh
```

The in-app update end to end (stage PU, `DESIGN.md §2.4`, `§3.17`), in an isolated `HOME`. Two test builds of this tree (`--features update-test`: they trust the TEST-ONLY key and CA) report 0.90.0 and 0.90.1; a local HTTPS release server (`fake_release_server`) serves signed releases. `build VERSION COMMIT OUT`; `release VERSION COMMIT BINARY` is the server's release. No `HAETTY_INSTANCE` (form a needs the stable instance's rules), so every folder is pointed into `$W`. The restarted window's PID comes from the log line (`restart: … started (pid N)`), never by name.

- Form (a): 0.90.0 installed as a version folder and link, then the panel's Download and install, Restart now, 0.90.1 runs with the tabs back, Roll back, 0.90.0 again. An interactive shell tab is restored by the restart; a fake claude started in it with arguments comes back as `claude ARGS --resume ID` (the proxy's saved arguments).
- A new version that ends at once (0.90.2, ending after a correct `--version`, so the install's own check passes) is rolled back by the restart's watch.
- Form (b): a single executable replaced in place.
- The real `~/.local/opt/haetty`, `~/.local/bin/haetty` and the stable haetty processes are compared before and after.

### `scripts/e2e/windows.sh`

```text
bash scripts/e2e/xvfb.sh env bash scripts/e2e/windows.sh
```

Several windows that come back as they were (stage MW1, `design/20 §20.5`); `run-all.sh` runs it after `panes.sh`.
One GUI process per window; every process (the restorer's, a moved tab's, a joined one) is
found through `xdotool search` / `getwindowpid` and the pid column of `tabs/last/windows.tsv`, kept only when
`/proc/PID/exe` is this build and the process is not the daemon, and stopped by that PID (a zombie of a GUI parent
counts as gone). Checks read files (`tabs/last.tsv`, `tabs/last/wN.tsv`, `tabs/last/windows.tsv`, `previous.tsv`,
`closed.tsv`), `haetty status --json` and xdotool, never the log that all windows share; no frame dump is set.
Tabs are told apart by three profiles (`tabprog one|two|three`, Ctrl+Shift+1..3), so the restorer's matching of
rows to sessions is unambiguous. A close is the real close request: an inline `python3 -Ic` ctypes helper sends
`WM_PROTOCOLS`/`WM_DELETE_WINDOW` to the window (and, for case 10, the `_NET_WM_STATE` maximize message to the root
for `fake-wm.py`; xdotool 3.20160805 has no `windowstate`). Fixtures are written in the MW1 formats (`#windows`,
13-column window files, the window rows). Cases:

1. Move tab to new window: a second process; `w1.tsv` 2 rows, `w2.tsv` the moved row; `windows.tsv` w1, w2 with
   the live pids; `last.tsv` has `#windows w1,w2` and only w1's rows; the moved session's grid unchanged. (1a) both
   GUIs killed, the daemon alive, one start: two windows, each window's `session` column as before, every session
   attached once, none reopened. (1b) GUIs and daemon stopped: two windows, rows as before, each reopened once,
   `previous.tsv` with `#windows w1,w2`.
2. A window started with `HAETTY_ATTACH=S1` joins as w2 (S1 attached 2); its close keeps S1 (attached 1), ends the
   tab only it showed, marks its row closed; the last window's close is today's and `last.tsv` keeps its tabs.
3. A row on a missing monitor (`HDMI-9`, 3000,2500, 800x600 px): the window lies inside the screen; after the save
   at close its row names the Xvfb monitor (compared with `xrandr`'s first connected output when there is one).
4. X11 round trip: `xdotool windowmove 310 220` and `windowsize 900 600` reach the row; a restart without
   `--cols/--rows` puts the window there at that size.
5. RSS (`VmRSS`) and PSS (`smaps_rollup`) of the first window's process and of two moved-tab windows, printed as
   `INFO memory: …` (no threshold); the third window takes the id w3.
6. A row saved at scale 2 (100x30 cells, 3000x2000 px) restores 100x30 cells on the scale-1 screen.
7. An MV1 `last.tsv` (12 columns, a `#layout` split, panes 0 and 1, no folder) loads as w1 with its split; then
   `last/w1.tsv` and the mirror carry its rows and layout.
8. A second `haetty` while w1 runs joins as w2 with one fresh tab; `previous.tsv` unchanged; w1's sessions attached
   once.
9. Two windows closed within 1 s both come back; w2 closed and w1 6 s later: only w1 comes back, w2's tab is in
   `closed.tsv` (waiting item 40's recommended rule).
10. With `fake-wm.py`: maximized is saved (`maximized = 1`) and restored (`_NET_WM_STATE`); skipped with an `INFO`
    line when `fake-wm.py` does not run.

### `scripts/e2e/xvfb.sh`

```text
scripts/e2e/xvfb.sh CMD [ARGS]
```

Runs `CMD` with a private Xvfb display (it exports `HAETTY_XVFB` equal to `DISPLAY`; the ignored Xvfb tests of `haetty-daemon` do nothing without it) (96 dpi, 1600x1000, no window manager). Xvfb comes from PATH when `/tmp/.X11-unix` is writable; otherwise an Xvfb unpacked without root (`$HAETTY_XROOT`: a folder holding `usr/bin/Xvfb`, `usr/bin/xkbcomp`, their libraries and misc fonts; see `scripts/e2e/README.md`) is used inside a private mount namespace where xkbcomp is overlaid on `/usr/bin` and `/tmp/.X11-unix` is writable. Exit 77: no Xvfb. Runs in a heavy-job slot (`tools/heavy.sh`). The display number is `100 + PID % 800`, chosen so nobody uses it, also not as an abstract socket (`@/tmp/.X11-unix/X<n>`): those are per network namespace, so a second private Xvfb on the same number would let X clients reach the first one (T4: an e2e run typed into a running soak). It starts from this script's PID so runs at the same time pick different ones.

### `scripts/e2e/cell-pattern.py`

Test tooling for `remote-start-refused.sh`: which sentences' cell patterns a frame dump shows.

```text
cell-pattern.py FRAME CELL-W CELL-H [=TEXT | ^TEXT]...
cell-pattern.py --differ TEXT OTHER...
```

- With no TEXT: prints `grid COLSxROWS`, or `unreadable: …` (exit 2) when the frame is not a whole number of cells.
- A cell is inked when a pixel differs from the cell's most common colour by more than 60 in a channel; a space in TEXT is
  a blank cell, anything else an inked one. `=TEXT` needs a blank cell (or the edge) on both sides, `^TEXT` on the left
  only (a prefix of a line that may go on). Prints `found row R col C` or `missing` per TEXT; exit 1 if one is missing.
- `--differ`: exit 0 when TEXT's pattern is not blank and is neither equal to, nor holds, nor is held by any OTHER's.
- Reads the frame only; writes nothing. It matches patterns, not words.

### `scripts/e2e/bridge-bytes.py`

Test tooling for `bridge-measure.sh`: rates and compression of one captured daemon-to-client stream.

```text
bridge-bytes.py NAME RUN CAPTURE STATS
```

- Prints `RUN<TAB>NAME.METRIC<TAB>VALUE` lines on standard output (what `bridge-measure.sh` appends to its results) and a
  readable summary on standard error.
- The bytes after the first `STEADY_FROM` seconds are the steady part (the first full frame and the program's start are
  not).
- Writes nothing.

### `scripts/e2e/bridge-relay.py`

Test tooling for `bridge-measure.sh` (stage R6, design/14 section 14.9): a relay between a client and a command.

```text
bridge-relay.py --listen SOCK [--delay-ms D] [--capture FILE] [--stats FILE] -- COMMAND [ARGS...]
```

- Listens on a Unix socket; for each connection starts `COMMAND` (`haetty bridge`, or ssh running it) and copies bytes
  both ways.
- `DELAY_MS` is added to every chunk in each direction, so a round trip gains twice as much.
- Counts the bytes of each direction at the relay. With `--capture`, keeps the command's output (daemon to client) and the
  size and time of each chunk of it in `CAPTURE.chunks`.
- One JSON line per connection goes to `--stats` when it ends.
- Writes only the files it is given.

### `scripts/e2e/bridge-summary.py`

Test tooling for `bridge-measure.sh`: the median and the range over the passes of every figure in the results file.

```text
bridge-summary.py RESULTS      (lines `RUN<TAB>NAME<TAB>VALUE`)
```

Writes nothing.

### `scripts/e2e/fake-transcripts.py`

```text
python3 -I fake-transcripts.py PROJECTS-DIR COUNT BIG-MB BASE
```

Fake Claude Code transcripts for the session browser (stage P4): `COUNT` conversations over five projects, each with a
generated title, a first prompt, assistant responses with usage and a few subagents. Besides these:
- one of `BIG-MB` megabytes (its id is printed);
- one with broken lines;
- one in progress (its last line unfinished);
- one without any name;
- one named with `/rename`;
- one with an Edit result.

The conversations ran in `BASE/alpha` … `BASE/epsilon` and `BASE/big`. Ids are fixed (uuid5 of the index) so a run can
name them.

### `scripts/e2e/fake-wm.py`

```text
fake-wm.py       (runs until killed by its PID)
```

The two window-manager answers `titlebar.sh` checks, under Xvfb without a window manager (libX11 through ctypes, nothing
to install):
- a `_NET_WM_STATE` client message to the root window sets the window's `_NET_WM_STATE` property (add, remove, toggle;
  what `xprop` then reads);
- `WM_CHANGE_STATE` `IconicState` unmaps the window and sets `WM_STATE` Iconic (minimized).

It only listens (`SubstructureNotify` on the root): windows map as without it.

### `scripts/e2e/ide-client.py`

```text
ide-client.py WORKDIR FILE
```

Claude Code's side of the editor connection, as Claude Code 2.1.329 speaks it (DESIGN.md §13.9), for `scripts/e2e/ide.sh`.
- Connects to `$CLAUDE_CODE_SSE_PORT` with the lock file's token.
- For each step N = 1, 2, 3: waits for `WORKDIR/stepN`, sends `openDiff` on `FILE` and writes the answer's texts to
  `WORKDIR/answerN`. Step 3's answer is Claude Code's `close_tab`, after `WORKDIR/close`.
- Logs to `WORKDIR/client.log`; its PID is in `WORKDIR/client.pid`.

### `scripts/e2e/inline-claude.py`

```text
inline-claude.py BIN DIR FILE
```

Stage PD's fake claude for `inline-diff.sh`: edit blocks in Claude Code 2.1.330's shape (a number column from column 6,
the mark, the line backgrounds over 108 columns) and the edit tools' hooks through `haetty hook`, step by step on files
in `DIR`. Counts the bytes it receives into `DIR/input`.

### `scripts/e2e/keypad-prog.py`

```text
python3 -I keypad-prog.py DIR
```

A program for `keypad.sh`: every byte it reads goes to `DIR/keys.bin`.
- It starts in the normal keypad mode (DECKPNM).
- When `DIR/app` appears it asks for the application keypad (DECKPAM, `ESC =`); the application cursor keys stay off.
  It then makes `DIR/app-on`.
- `DIR/quit` ends it; `DIR/ready` is made once its first screen is written.

### `scripts/e2e/mkcfg.py`

```text
mkcfg.py OUT_FILE PROJ_DIR [PROJ_DIR...]
```

Writes a minimal Claude Code config that skips onboarding, trusts each `PROJ_DIR`, and approves the dummy key.

### `scripts/e2e/select-prog.py`

```text
python3 -I select-prog.py DIR
```

A program for `select.sh`: the alternate screen with mouse reporting (SGR), as vim or Claude Code's full-screen renderer
would have it. Every byte it reads goes to `DIR/mouse.bin`; when `DIR/rewrite` appears it redraws its first row;
`DIR/quit` ends it.

### `scripts/e2e/soak-cases/check.py`

Runs the Linux soak verdict (`scripts/e2e/soak-verdict.py`) on the synthetic series of this folder and compares each
result with `expect.txt`. Exit 1 on any mismatch. The Windows twin is `windows/test-soak-verdict.ps1`.

### `scripts/e2e/soak-cases/make.py`

```text
python3 make.py        (run from scripts/e2e/soak-cases)
```

Writes the synthetic soak series that the verdicts (`soak-verdict.py`, `windows/soak-verdict.ps1`) must judge, and
`expect.txt` with the verdict each one gets. The committed files are its output.

- The hour: samples every 300 s over 3600 s (13 samples).
- The short soak (`short-*`, `soak-short.sh`): every 60 s over 600 s (11 samples); its scrollback fills within 3 min
  (`short_sessions`: b full at 60 s, s at 180 s). The judged window is at least 300 s (half the run) and the counts are
  scaled (33/8/3/2).
- `ghostty-*`: the slow (s) and burst (b) tabs of the three one-hour runs on libghostty in stage R2 (2026-12-06), at
  their own sample times, the extra end sample included, with their daemon's anonymous memory: `8017f64` (passed),
  `e47b335` twice (failed on the growth rule only, ending at 725 and 736 rows on the sawtooth), and the same sawtooth
  climbing by 60 rows a sample from 1804 s. The cases cover the computed band, the first half's band, and growth alone.
- `expect.txt`: name, verdict, the run's length in s, and for the ghostty cases the engine, the scrollback limit and the
  grid (`-`: not given).
- Sessions: b = the burst tab (fills at 2 439 rows, as the 800 kB limit does for its coloured lines), s = the slow tab
  (fills at 4 761 rows, as it does for its ticks), c = a tab that fills and closes, w1..w12 = one-line workers. Idle
  sessions never grow.

### `scripts/e2e/soak-verdict.py`

```text
soak-verdict.py SERIES.csv DUR ALIVE(yes|no) [ENGINE [LIMIT [COLSxROWS]]]
```

The verdict of a Linux soak series (`scripts/e2e/soak.sh`). The same rule is in `scripts/e2e/windows/soak-verdict.ps1`;
`scripts/e2e/soak-cases` holds synthetic series both must judge alike.

Rule (F0, 2026-11-08; the libghostty band, 2026-12-06):
- threads, fds, descendants, sessions: the last sample equals the first; task worktrees are 0 at the end.
- Full, per session: a session is full from the first sample from which its scrollback rows no longer grow by more than
  `max(100 rows, 1 %)` over the sample it is at (samples where it is alive). A session that never grew by more than 100
  rows does not count. Baseline = the latest full time over the sessions that grew: from then on every session's
  scrollback has stopped growing. A session still growing at the last sample: no baseline.
- ENGINE `ghostty`: libghostty keeps whole pages, so a full session's rows go up and down by a page (a sawtooth) and
  never settle. Such a session is judged by a band instead of by growth.
  - It FAILS only when a sample, the extra end sample included, lies more than `max(100 rows, 1 %)` above the band's top.
  - It is full from the first sample that reaches the band's bottom (or from which it no longer grows, as above).
  - The band comes from the engine and the scrollback setting (`LIMIT` bytes, the sessions' `COLSxROWS`; `ghostty_band`)
    when this pin of libghostty-vt has the numbers for them. Otherwise it comes from the run's first half: per session,
    after its first drop of more than 100 rows, its lowest sample up to its highest sample plus the largest drop seen
    there. A session with no such drop in the first half is judged by growth.
  - Every other ENGINE (`native`, or none given) is judged by growth alone.
- From the baseline on, the window must be at least half the run, at most 1800 s (1800 s for the hour, 300 s for the
  short soak of 600 s, P1c), and the GUI's and the daemon's anonymous memory at the last sample at most 4 MB above their
  values at the baseline sample (`BAR_KB`).
- Operations: the counts of the run are done (200/50/20/10 at 3600 s, scaled as soak.sh scales them); the window and the
  daemon are alive at the end.
- A series without the `sessions_rows` column predates this rule: not judged, FAIL.

libghostty-vt 0.2.2 band, measured with `crates/haetty-core/examples/mem.rs` (2026-12-06):
- a standard page is 401 408 bytes (`GHOSTTY_PAGE`) and holds 387 rows at 120 columns;
- a row costs 8 bytes plus 8 per column, so the page's bytes for rows and cells lie in `GHOSTTY_GRID` (the range that
  gives 387 rows at 120 columns);
- the engine keeps `max(LIMIT, the pages the screen needs + 1) // page bytes` pages and drops the oldest page when it
  needs a new one;
- the band applies only when `ghostty_pin` (read from the workspace `Cargo.toml`) equals `GHOSTTY_PIN`; otherwise
  `ghostty_band` returns None with the reason.
