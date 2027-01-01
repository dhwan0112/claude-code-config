## scripts/e2e/windows

PowerShell end-to-end tests that run on the Windows PC. Common facts, unless a section says otherwise:

- Set `$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"` first; every script writes only in its run directory (`test-guard.ps1`) and uses a dev instance with its own pipe, state, config and log.
- Scripts that set `HAETTY_E2E_QUIET=1` post their keys on a desktop of their own (`quiet.ps1`) and run while the PC is in use. The other window scripts type with SendInput, so they need a desktop with no input for 120 s (else SKIP, exit 77) and stop for good (window and daemon closed, exit 2) when the haetty window loses the foreground or somebody else uses the computer. Keep the haetty window in front while they run.
- Exit code: the number of failed checks; 77 the desktop was in use (SKIP); 2 stopped; 3 refused before running (scripts that guard their PATH).
- The installed `claude` is never started; the fake `claude.exe` of `kit.ps1` stands in. Daemons and windows are stopped by PID, never by name.
- Most scripts are ports of the Linux `scripts/e2e/*.sh` of the same name; "Not ported" frame dumps are PNG-only checks.

### `scripts/e2e/windows/bridge.ps1`

`haetty bridge` through a real sshd on Windows: the test sshd of `sshd.ps1` (Git for Windows' MSYS sshd.exe, run by the current user on 127.0.0.1, never as a service) and its two clients, Windows' own ssh.exe and Git's. No window, no key. Run from the toolchain's environment (`tools\windows-env.ps1`; cargo builds the test).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\bridge.ps1 [-GitRoot <Git for Windows>]
```

- The script owns the fixture and runs one Rust test, `tests/bridge.rs` `through_the_test_sshd_on_windows`, with the fixture's facts in `HAETTY_TEST_SSHD_*` (without them the test prints one SKIP line and passes).
- Before the test, through a login: the remote side's `HAETTY_*` are the fixture's letter for letter and no `haetty` is on the login's PATH (the test puts the builds under test into the remote bin folder itself).
- The test checks: every byte value both ways through `ssh -T` and the bridge (both clients; the console build and a windowed one); a second instance served through the bridge (sessions, a bridged session's environment, `--observe`, Report, another protocol version); a remote whose haetty ends without answering or is missing; `haetty remote check` through Windows' ssh.exe (a host with `daemon = yes`; one without, which names the listener; one whose ssh config sets a RemoteCommand; the fixture's `test-p`, whose passphrase nobody can see: the 30 s limit and its line).
- Afterwards no process of the fixture is left and none showed a window.
- With `HAETTY_TEST_BIN` naming a release haetty.exe, the test runs that build everywhere (the windowed rows are then the release build itself).
- The login shell is MSYS bash, so the bridge's POSIX words run; Windows' own sshd (cmd or PowerShell as login shell) is not on this machine.
- Exit code: the number of failed checks. Without Git for Windows' sshd.exe it says so and passes nothing.

### `scripts/e2e/windows/connections.ps1`

The Connections screen end to end (Linux `connections.sh`; stage P5).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File connections.ps1 -Exe C:\...\haetty.exe [-NoWindow]
```

- `-NoWindow` runs only what comes before the window (the made-up configuration, `haetty mcp install --print`): no window, no keys, no daemon. The window is on the script's own desktop.
- Checks:
  - a made-up Claude Code configuration in the run folder (`CLAUDE_CONFIG_DIR`: a local, a project and a user MCP server, two skills, a subagent, a hook);
  - the project key in `.claude.json` uses `/` and a lower-case drive letter while the tab's folder uses `\`: the lookup must still find the local server;
  - Enter runs Claude Code's own command in a new tab without haetty's settings (`mcp get`, `mcp list`, `x` then Enter `mcp remove ... --scope`, haetty's own `mcp add`); "Add a server..." types the command in a shell tab and runs nothing;
  - no command tab is saved in a tab set; Claude Code's files are never written; no server, header or hook value is in a log;
  - `haetty mcp install --print` names the same command as one line that cmd, PowerShell and Git Bash read alike (`claude`, this haetty.exe in double quotes).

### `scripts/e2e/windows/coordinator.ps1`

The coordinator's commands end to end (Linux `coordinator.sh`; stage P2b).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File coordinator.ps1 -Exe C:\...\haetty.exe
```

- `haetty-headless.exe` must be beside haetty.exe (the proxy folder needs it).
- Checks:
  - without a daemon `haetty task new` refuses before anything is made;
  - a GUI with one cmd tab: its proxy folder holds claude.exe and haetty.exe (the console program `haetty-headless.exe`) and `haetty.path` naming this haetty.exe;
  - `haetty task new`, run as from a Claude Code tab (`CLAUDECODE`, proxy folder first on PATH), makes the task, its worktree and a detached worker (folder, arguments, environment of the fake claude) without a window change; the worker's environment has no `CLAUDECODE` and no proxy of the coordinator's tab;
  - `haetty workers` (text, `--json`) and `haetty wait worker` (a change, `--until`, exit 124, an unknown task) follow the hooks a worker sends (running, background, a question, a report);
  - no title or brief in the logs; a click on the worker's line in the sidebar's Workers opens it as a second tab and the tab set keeps no task prompt; `observe-workers` starts a worker observable and `haetty screen` reads it.

### `scripts/e2e/windows/count.ps1`

The pass and fail counts of the Windows e2e scripts, dot-sourced by `lib.ps1` (and by scripts that do without it).

- The counts live in a static class `HaettyCount`, not in a PowerShell variable: no statement of a script can set them; `Ok` and `Bad` only raise them.
- Read them with `Get-HaettyPassed` and `Get-HaettyFailed`, always in parentheses as an argument: `exit (Get-HaettyFailed)`.
- `tools\check-e2e-counters.ps1` holds the scripts to that.

### `scripts/e2e/windows/daemon-crash.ps1`

The daemon dies (ended through a held handle, `own.ps1`, after its path and start time were checked); its sessions' programs must not stay behind, and the GUI keeps its window and tab set. Takes `-Exe`. The window opens on a desktop of its own (`quiet.ps1`), never the one in use; the script sends no key or pointer input. Isolation: `test-guard.ps1` run directory, dev instance. Counts as a heavy job (`Enter-HaettyHeavy`): at most two heavy jobs, Linux and Windows together (`tools/heavy.ps1`). Each session's program and everything under it (powershell, conhost/OpenConsole) must be gone. Counts through `count.ps1`; exit code: the number of failed checks. The run folder is removed after a clean run and stays after a failed one.

### `scripts/e2e/windows/daemon-kill-shells.ps1`

What a killed daemon leaves of its shell tabs (counterpart of `scripts/e2e/daemon-kill-shells.sh`; defect of 2026-12-02, "a killed daemon leaves a Git Bash tab's bash"). One haetty window with a cmd tab, a Windows PowerShell tab and a Git Bash tab, opened from a saved tab set on a desktop of its own (`quiet.ps1`), never the one in use; no key or pointer input, so the window needs no focus. Two rounds, each with a daemon of its own:

1. Every tab starts a background program and `claude` (the tab's PATH resolves it to the claude proxy); the fake real claude (a console program in the run directory) notes `HAETTY_PROXIED`, starts a child and waits. The daemon is ended by PID; shells, background programs, proxies, fake claudes, their children and console hosts must all be gone within 10 s, and the window stays.
2. Every tab starts one background program after the other (300 each) and the daemon is ended in the middle: none of those programs and no console host may run 8 s later. A build without the job of haetty-pty's Windows backend fails here: the closing console misses a program that is just starting.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\daemon-kill-shells.ps1 -Exe <release haetty.exe, haetty-headless.exe beside it>
```

- The tabs' PATH is the run directory's fake, Windows' own folders and Git's. Isolation: `test-guard.ps1` run directory, dev instance, a pipe of its own. Processes are ended through held handles (`own.ps1`); the background programs carry the script's PID (the 127.x.y.z address of `ping`, the decimals of `sleep`), so a second run at the same time is not touched.
- Exit code: the number of failed checks (2: refused before running).

### `scripts/e2e/windows/design-2-3.ps1`

The outer design rules on Windows (Linux `design-2-3.sh`, in the repository since stage T2; `DESIGN.md §2.3`: events never change the layout, no accent colour on an idle screen). Runs while the PC is in use: the window is on the script's own desktop (`quiet.ps1`) and gets its keys there.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File design-2-3.ps1 -Exe C:\...\haetty.exe [-Bands N] [-GuiArgs "--option value"]
```

- Dot-sources `lib.ps1` and `kit.ps1`. `-Bands` (default `$env:E2E_BANDS`, else 1) and `-GuiArgs` (default `$env:E2E_ARGS`, else none; split at spaces, put before the program) are the Linux script's two knobs. On Windows `decorations = integrated` falls back to the system's title bar (`Decorations::effective`), which is outside the frame, so the Linux second run (`--decorations integrated`, 2 bands) has no counterpart here: 1 band with either setting.
- The first tab's program is `still\claude.exe`, compiled in the run directory (Windows PowerShell 5.1's `Add-Type`): it hides the cursor (`ESC[?25l`), writes the file `still\ready` and sleeps, so every pixel that is not the background is haetty's own. Its name makes the tab a Claude Code tab (status row). A new tab of a window started with a program runs that program again, so tab 2 is the same fake.
- Status lines and hooks go through the real `haetty statusline` and `haetty hook EVENT` with `HAETTY_SESSION_ID` (`Report` of `lib.ps1`). Frames are `HAETTY_DUMP_FRAME` copies (`Snap` of `kit.ps1`), analysed by `Design23Frame` (C#, in the script): the background is the most common colour; `nongrey` counts the pixels that differ from it and whose channels differ by more than 12; `bands` are the runs of pixel rows holding a pixel that is not the background. Each analysis is printed (`WxH nongrey=N bands=[[first, last], …]`).
- Checks, in the Linux order: one tab after a status line: `-Bands` band(s) (the status row: the last grid row down to the window's edge) and no accent colour; a second tab (Ctrl+Shift+T), back to tab 1 (Ctrl+Shift+Tab): no accent colour; after a status line and a permission request on tab 2, PostToolUse and Stop there, a status line at 96 % and SubagentStart and Stop on tab 1: the sessions' grids (`status --json`) and the number of `resize|relayout` log lines are as before, and the events did reach the window: the log has "tab 2 attention Ask -> …" after PostToolUse and Stop, and the frame after the 96 % status line has more coloured pixels than the one after the permission request (51 and 234 in every run so far; without the later events 51 and 51), else the check fails as `events`; the frame taken after the permission request has coloured pixels (the analysis sees colour). SubagentStart and the last Stop on tab 1 leave no trace the script reads, so their arrival is not checked.
- Waits: the fake's `ready` file and the first session; the log line "tab N: Claude Code reported its conversation" after the first status line; two sessions after Ctrl+Shift+T; `tabs\last.tsv` naming tab 1 the active one of two after Ctrl+Shift+Tab; the log line "tab 2 attention … -> Ask" after the permission request (printed: it also says which tab was active and whether the window had the focus). A first status line or a permission request that the log does not show in 20 s is a failure of its own (`first status line`, `permission request`). A key that cannot be posted, no second session or no change of tab stops the run (exit 2).
- One check more than the Linux script, at the end: the window, the daemon and the sessions' programs (the PIDs `status --json` gave) are gone; one still running fails the check `leftovers` and is stopped by PID.
- Not ported: the PNG copies of the frames (`pnmtopng` into the run's `p5` folder); the frames stay as `NAME.ppm` in the run directory, which is removed after a run without failures (`HAETTY_KEEP_RUN=1` keeps it). Alt+1 (the quiet key helper has no Alt): Ctrl+Shift+Tab selects the same tab.
- Exit code: the number of failed checks (2: stopped).

### `scripts/e2e/windows/diff.ps1`

The diff overlay end to end (Linux `diff.sh`; stage PM, P3b; DESIGN.md 13.4).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File diff.ps1 -Exe C:\...\haetty.exe
```

- A Claude Code tab (fake claude) in a wide window with the sidebar docked; the script sends hooks for seven edits of three files in a git repository, each file changed between PreToolUse and PostToolUse.
- Checks: a click on a file in the sidebar's Files opens the overlay; `v`, `]`, `n`, `p`, `j`/`k`, Esc (the terminal's part of the frame is the one before), Ctrl+Shift+D, `m` (vs HEAD, working tree), `] [ g`; `diff-after-edit` opens it on an edit after "reload config"; the grid never changes; no file contents in the log. A narrow window: the sidebar over the terminal (Ctrl+Shift+S), Enter on a file, Esc.
- Not ported: the themes' frame dumps.
- Exit code 2 also when the window lost the front or somebody typed.

### `scripts/e2e/windows/dispatch.ps1`

`task new --host any:A,B|auto` (stage AD) through a real sshd on Windows: the Linux `dispatch.sh`, check for check,
on the test sshd of `sshd.ps1`. No window, no key.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\dispatch.ps1 -Exe C:\...\release\haetty.exe [-GitRoot <Git for Windows>]
```

- One fixture serves the hosts `test-a` and `test-b` through forced-login keys that set each host's own pipe, state
  and config folder (the first checks prove it); `test-bad` is a key the sshd refuses, `test-n` a host without
  `daemon = yes`. The remote `haetty` is a POSIX wrapper that answers `fleet --json --self` from a canned file when
  there is one, else runs the copied build; `haetty-headless.exe` must lie beside `-Exe`.
- A recording `ssh.exe` (compiled with Windows PowerShell 5.1's `Add-Type`) stands first on the client's `PATH`,
  writes its arguments and runs Windows' own ssh.exe: the probes are seen to use `-oBatchMode=yes` and a connect
  timeout, and the `daemon = no` host is never contacted.
- Checks: the ranking (workers, load per CPU, memory under 1 GiB, name, priority, `max-workers`, unknown load last),
  refusals with every reason, `--host auto`, `--dry-run` writing nothing, a real start on the chosen host with the
  record there only, the state file, the "not now" mark after 10 minutes and `haetty hosts --dispatch-again`, and last
  the copied build's own `fleet --json --self` answering with a known load on the Windows remote.
- The remote daemons are started by the script (the bridge is not used) and stopped by PID and start time. A daemon
  with no session and no client leaves after 10 s, so each one gets a `haetty events --follow` client for the run,
  stopped the same way. Afterwards no process of the fixture is left and none showed a window.
- Exit code: the number of failed checks. Without Git for Windows' sshd.exe it says so and passes nothing.

### `scripts/e2e/windows/focus-probe.ps1`

Can this session bring a haetty window to the foreground? (Stage W1: the night runs of 2026-11-10 and 11-11 stopped at their first focus check; this is that check alone, with `lib.ps1`'s DIAG lines around it.)

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File focus-probe.ps1 -Exe C:\...\haetty.exe
```

- Starts one dev window with a shell, records whether it came to the front by itself, asks for the foreground the way every e2e script does (`Front`: an Alt key, ShowWindow, SetForegroundWindow, ten tries) and closes it. The only key sent is `Front`'s Alt.
- Run it once from a PowerShell window and once from a scheduled task (`tools\windows-catchup.ps1 -TaskFocusProbe` does both) and compare the DIAG lines.
- Needs a desktop untouched for 120 s (else SKIP, exit 77).

### `scripts/e2e/windows/git.ps1`

The Git screen end to end (Linux `git.sh`; stages G1 to G4). G5's `git-remote.sh` has its twin in `git-remote.ps1`.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File git.ps1 -Exe C:\...\haetty.exe [-Part list|stage|branches|sync|hubs]
```

- The window opens on the script's own desktop (`quiet.ps1`) and gets its keys there, so the PC can be in use.
- Without `-Part` the five parts run at the same time, each a process with its own run directory, daemon, repositories and window; their output is printed one after the other. The parts share the parent's heavy slot. A part not done in 7 minutes is stopped with its children, by PID. A script stopped in the middle (Ctrl+C, an error) ends its window and daemon, and the parts it started; one that is killed does not.
- `list`: the repositories and their states, the log, a commit's diff, a new tab, a fetch tab. `stage`: a hunk of a CRLF file is refused and the index left alone, a hunk of an LF file is staged, a file is staged and unstaged, commit and amend. `branches`: switch, create, delete, a refused delete, worktrees. `sync`: push and pull tabs, a branch without an upstream, a merge conflict in a CRLF file, an aborted rebase. `hubs`: a fake `gh` and `glab` (never the real ones), a checkout, a pull request tab, no auth argument.
- Every part: no Git log line names a repository, branch, remote, host, file or folder, and no panic is in the log.
- Exit code: of a part, the number of failed checks (2: stopped); of the whole, the number of failed parts.

### `scripts/e2e/windows/git-remote.ps1`

The Git screen's remote repositories (Linux `git-remote.sh`; stage G5), against the test sshd of `sshd.ps1`, on the script's own desktop (`quiet.ps1`).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File git-remote.ps1 -Exe C:\...\haetty.exe [-GitRoot <Git for Windows>]
```

- The remote is a Windows host whose login runs cmd.exe (`test-w`, `ssh-host.test-w.shell = cmd`, as in `fleet.ps1`) with a haetty.exe of its own and one repository and a worktree of it in its `git-repos`. A recording `git.exe` in the remote's bin folder writes each run's folder and arguments and hands on to the real one; a check says that it was the one that ran.
- The checks are `git-remote.sh`'s but for the fetch: `f` on a repository of a cmd host opens no tab, because a remote tab in a folder needs a posix shell there (`remote_tab_spec`). So the script checks that no tab and no session came, that the screen stays and that no fetch ran; that the key arrived shows in the changed frame.
- Without Git for Windows' `sshd.exe`: SKIP, exit 0. Frames in the run folder: `host-rows`, `remote-commit`, `remote-tree`, `before-p`, `after-p`, `fetch-refused`, `link-down`, `relinked`.

### `scripts/e2e/windows/ide.ps1`

haetty as Claude Code's editor, end to end (Linux `ide.sh` with `ide-client.py`; stage P3c; DESIGN.md 13.9).
Runs while the PC is in use: the window is on the script's own desktop (`quiet.ps1`) and gets its keys there.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File ide.ps1 -Exe C:\...\haetty.exe
```

- `ide-integration = true`, one cmd.exe tab (110x30) in the run's `work` folder, frame dumps on (`HAETTY_DUMP_FRAME`). `haetty-headless.exe` must be beside `haetty.exe`: the proxy folder's `claude.exe` is made from it.
- The fake `claude` is a console program compiled into `$W\bin\claude.exe` (C#, Windows PowerShell 5.1's `Add-Type`, `System.Web.Extensions` for JSON), put over `lib.ps1`'s fake. It is `ide-client.py` in C#: it reads `CLAUDE_CODE_SSE_PORT` and `<CLAUDE_CONFIG_DIR>\ide\<port>.lock`, connects to 127.0.0.1 with a raw socket (WebSocket upgrade, subprotocol `mcp`, the lock's token in `X-Claude-Code-Ide-Authorization`, masked text frames), sends `initialize`, and for each step N = 1, 2, 3 waits for `$W\stepN`, sends `openDiff` on `$W\work\a.txt` and writes the answer as `$W\answerN`; step 3's answer is its own `close_tab`, sent after `$W\close`. It finds the run folder from its own path (the proxy passes `--settings`, so it takes no arguments), writes `client.log` and `client.pid`, and gives up a wait after 600 s.
- Checks (15 PASS lines and the fail-only "no answer before a key", the ones of `ide.sh` in its order): `claude` typed in the tab goes through the proxy and the client's `initialize` is answered (`2024-11-05`); one lock file named by the port, whose access list has one entry, this user's, full control, not inherited (the Windows counterpart of mode 0600); a proposal opens the diff overlay by itself (non-grey pixels in the frame; the frame before has none); the grid does not change; no answer before a key; `a` answers `11 FILE_SAVED`, the frame is the one before, the file is not written; `d` answers `12 DIFF_REJECTED`; Esc closes the third proposal, it does not open again and gives no answer; the client's `close_tab` gives `99 TAB_CLOSED`; after the client is stopped (by the PID in `client.pid`) and `exit` is typed, no lock file is left; no file text in `gui.log` or `state\*.log`.
- Waits are bounded polls: 30 s for the client's `initialize`, 10 s for a proposal's frame and for the lock to go, 6 s for an answer (also the time an answer must stay away).
- The Enter after `exit` may find the window already gone (the last tab closed it): that is not a key failure when the window's process ends within 5 s.
- Not ported: the PNG frame dump (`docs/look/p3c-proposal.png`, the `PNG-DIR` argument).
- Exit code: the number of failed checks; 2 when a key could not be posted (stopped, the run folder kept).

### `scripts/e2e/windows/idle.ps1`

How long the desktop has had no keyboard or mouse input. Dot-source it:

```text
. scripts\e2e\windows\idle.ps1
Get-HaettyIdleSeconds          # seconds since the last input of this session's desktop
Get-HaettyIdleMs NOW LAST      # the same from two GetTickCount values (wraps at 2^32 ms)
```

- `GetLastInputInfo` stamps input with `GetTickCount`, which counts the time the PC slept. `[Environment]::TickCount` in PowerShell 7 (.NET 7+) does not, so the two drift apart by every sleep: never mix them (`tools\gate.ps1` refuses `[Environment]::TickCount` in a script).

### `scripts/e2e/windows/inline-diff.ps1`

Claude Code's edit blocks redrawn side by side through ConPTY (Linux `inline-diff.sh`; stage PD; DESIGN.md 2.5).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File inline-diff.ps1 -Exe C:\...\haetty.exe
```

- The fake claude prints blocks in Claude Code 2.1.330's shape (a number column from column 6, the mark, 24-bit line backgrounds over 108 columns); the script sends the edits' hooks.
- Checks: with a docked sidebar a block is redrawn while the program area is at least `inline-diff-min-cols`; `haetty screen` still reads Claude Code's own rows; a block whose hook comes later is redrawn when it comes; a drag over the left side selects the line before, whole (checked by the byte count haetty logs, not the clipboard); the mark turns a block back; unified (palette, saved) redraws nothing; window widths 150 (docked sidebar, narrow area), 120 (no sidebar), 100 (narrow); the program gets 0 bytes and the redraw resizes nothing; no file text in the log.
- Left out: Ctrl+Shift+C into the clipboard (the person's clipboard), the frame dumps.

### `scripts/e2e/windows/kit.ps1`

Dot-sourced after `lib.ps1` by the Windows ports of `diff.sh`, `sidebar.sh`, `coordinator.sh`, `select.sh`, `inline-diff.sh` and `messages.sh`. Adds:

- `Open-Gui COLS ROWS PROGRAM ARGS CWD [-Restore]`: a window of that grid (`Start-Gui` of `lib.ps1` fixes 100x26). With an empty PROGRAM it adds `Cmd-Tab-Args` (`--new-tab-program cmd.exe`, `lib.ps1`) so the default tab stays cmd.exe now that the default is Windows PowerShell; a script that checks the default itself (`newtab-program.ps1`) starts the window on its own.
- `Snap NAME`, `Grey-Count NAME`, `Same-Left A B`: frame dumps (`HAETTY_DUMP_FRAME` = `$W\f.ppm`) kept as `$W\NAME.ppm`, their non-grey pixels, two frames equal left of `$script:TermPx`.
- `Set-Cells COLS ROWS`, `Click-Cell`, `Clicks-Cell`, `Drag-Cells`, `Wheel-At`: the pointer on the cell grid, with `lib.ps1`'s rules (nothing while somebody else uses the computer or the window is not in front; a held button or modifier is let go before a stop).
- `Run-Cli ARGS [-Env @{}] [-Cwd DIR]`, `Start-Cli`, `Finish-Cli`: haetty's CLI; exit code, stdout, stderr (UTF-8).
- `Stop-All`: ends the window and its daemon (`Stop-Gui`), the processes given to `Register-Stop PID`, and every process whose program lies in `$W` (`Hold-Under` of `own.ps1`, which `kit.ps1` dot-sources). A script that makes haetty start another window registers it. `Register-Stop` takes a number only, of a running process younger than the script itself; anything else is a failed check. The process handle is held from then on, so the process that is ended is the one registered, whatever happens to its id.
- `Stop-Gui` (`lib.ps1`) ends the daemon that `status` names only when `HAETTY_INSTANCE` is `dev`, `HAETTY_SOCKET` is a pipe of a test run (`haetty-e2e-…` or `haetty-test-…`, with a number) and the process is younger than the script (`Own-Process PID`, which holds its handle); otherwise it leaves the daemon alone. `Stop-All` ends the programs in `$W` through `Own-Process` too, and only when the held process still has its program there.
- On the quiet desktop the clicks, drags and pointer moves stop the script as `Keys` does (`Refuse-Quiet`), and so does `Front` of `lib.ps1`, which presses Alt.
- `New-Fakes`: `$W\bin\claude.exe` and `$W\bin\mouseprog.exe`, compiled console programs (C#, Windows PowerShell 5.1's `Add-Type`).

The fake `claude.exe` writes, per process, `$W\fake\in\<pid>.args` (one argument per line), `<pid>.env` (`HAETTY_*`, `CLAUDECODE`, `PATH`) and `<pid>.in` (every key it reads); one line `pid|folder|[arg]...` per start in `$W\fake\starts.log`. It prints "fake claude ready", then every new `$W\fake\out\*.txt` in name order, and ends on Enter while `$W\fake\exit-on-enter` exists.

`mouseprog.exe`: the alternate screen with SGR mouse reports (`select-prog.py` of `select.sh`), the bytes it reads in `$W\fake\mouse.bin`, its first row rewritten when `$W\fake\rewrite` appears, ended by `$W\fake\quit`.

Nothing here reads or writes the clipboard; `Clip-Seq` reads only its sequence number, which changes whenever any program writes it. `Require-TestClipboard` stops a script before its first drag over text when the window's log does not say that its clipboard is its own memory (a build without `HAETTY_TEST_CLIPBOARD`).

### `scripts/e2e/windows/shared-read.ps1`

Dot-sourced after `kit.ps1` by `messages.ps1`, `lessons.ps1`, `orchestrator.ps1` and `panel.ps1`, for checks that read a file again and again with `Wait-Until`.

- `Read-Shared PATH`, `Shared-Lines PATH`: the text, or the lines that are not empty, of a file that another program writes. The file is opened so that the writer can go on writing, renaming and replacing it: `[IO.File]::ReadAllText` keeps a writer out while it reads, which would end the fake claude's reader thread. A file that is missing or cannot be read gives an empty text, so a check for something that must be absent also needs a sign that the file was read.
- `$SlowMs`: 30 s, the time limit of those waits. A wait ends as soon as its condition holds, so the limit costs time only in a run that fails.

### `scripts/e2e/windows/lessons.ps1`

Hand corrections to checks, end to end (Linux `lessons.sh`; stage PL, record `docs/history/2026-12-01-pl.md`).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File lessons.ps1 -Exe C:\...\haetty.exe [-LockOnly]
```

- `-LockOnly` runs the lock check alone: no window, no keys, no daemon, no idle desktop needed.
- First, without a window: the lessons file's lock on NTFS (`$LockRounds` rounds of `$LockCalls` `haetty lesson add` calls started at once in one repository): every call exits 0, every note lands under its own id, no `.lock` or `.tmp` file stays.
- Then a GUI whose tab runs the fake claude in a repository with a small `docs\RULES.md`; hook events sent by the script (Windows paths, JSON-escaped) make a rejected write and a repeated failing command. Checks: the dim mark; the note line keeps a note with its group (Ctrl+Shift+N and the palette); the second note in a group asks for a check; `e` in the Lessons overlay starts a (fake) worker whose verified report turns the group encoded; `haetty lesson encoded --rule` changes one RULES.md row; a failed command naming the check logs "caught by"; `x` and `m` in the overlay; `haetty send --wait`; no note, prompt or command text in a log.
- Not ported: the four frame PNGs.

### `scripts/e2e/windows/lib.ps1`

Dot-sourced by the Windows e2e scripts. Provides an isolated dev instance of haetty (own pipe, state, config, log) in a test run directory (`test-guard.ps1`), a fake `claude`, key input, pointer input and checks.

- Required: `$Exe` (haetty.exe). The daemon is stopped by the PID `status --json` reports, never by name.
- The fake `claude` is `powershell.exe` copied as `claude.exe` (Claude Code's integration applies to programs of that name); it logs its folder and arguments to the run's `claude-starts.log` (one append per start, tried again for up to a second while another fake holds the file: two tabs restored together start theirs about 80 ms apart, and a lost append looked like a conversation that was not resumed) and records every key it reads. `Fake-Claude` gives it as (program, args).
- This file is dot-sourced: `exit` here would not stop the calling script, so it `throw`s. A caller that already holds a heavy slot needs no `heavy.ps1`; otherwise at most two heavy jobs run, Linux and Windows together (`tools/heavy.ps1`).
- Idle rule: `$script:MinIdle = 120` seconds without input (else SKIP, exit 77); the scripts stop for good (window and daemon closed, exit 2) the moment the haetty window is not in the foreground.
- Focus diagnostics (stage W1): `Focus-Diag` writes one line to the host, never to captured output: who runs the script (integrity, session, window station, desktop), the foreground window (process, integrity, window class, never its title), whether the screen is locked, the input desktop, idle time, foreground lock timeout, display idle timeout. It only reads. `Front` prints `DIAG SetForegroundWindow tries (result/error)` when ten tries fail.
- `Mark-Sent` follows every key or pointer move of the script itself (input stamp and pointer place). `Someone-Active` is true when input came more than 1500 ms after our own last one (`GetLastInputInfo` counts SendInput too). `Stop-ForInput` logs how long after the last own key the input came, whether the pointer moved, and which program's window is in front (process and class, never the title).
- `Cmd-Tab-Args`: `--new-tab-program cmd.exe`, for a window started without a program whose script types cmd commands (the command line wins over the config file).
- `Engine-Args`: `HAETTY_E2E_ENGINE` (`tools/overnight-soak.ps1 -Engine`) puts every GUI of the run on that engine via `--engine`.
- `Keys` uses SendKeys syntax: `^` Ctrl, `+` Shift, `%` Alt, `{ENTER}`, `{BS}`; literal text must not contain `+ ^ % ~ ( ) { } [ ]`.
- Pointer functions (`Move-To`, `Click-At`; `($X, $Y)` are pixels in the window's client area) follow the same rules as `Keys`: nothing while somebody else types or moves the mouse, nothing unless the haetty window is in front.
- `Run-Haetty` starts haetty.exe as a hidden child (no console window: a `cmd /c` window would take the foreground and lose keys) and writes stdin directly (a PowerShell pipe into the GUI-subsystem exe does not deliver; README Windows notes). Returns stdout. A call that is still running after `-TimeoutMs` (30 s) is ended through its own handle, counts as a failed check and returns nothing, as a call that finds no daemon does.
- `Read-Process PROCESS TIMEOUTMS [STDIN] [PIPEMS]` gives a started child its input, reads its redirected streams beside the wait and returns `Rc`, `Out`, `Err` and `Why`. `Why` is empty when the child ended and its streams closed; otherwise it says which limit passed (the child then was ended, `Rc` is -1 and `Out` empty, while `Err` may hold the part written before; or another process still held the pipe `PIPEMS`, 10 s, after the end). It counts nothing: the caller does.
- `Report SESSION KIND JSON` runs `haetty hook EVENT` / `haetty statusline` for a session with JSON on stdin.
- The helper for git is not named `Git`: PowerShell names are case-insensitive, so `& git` inside would call the function itself (`$script:GitExe`).

### `scripts/e2e/windows/link-sshd.ps1`

Not a test by itself: the remote of haetty-gui's test `bridges::tests::on_a_console::the_real_ssh_s_questions_wait_on_the_line` (a remote tab's ssh.exe asking on the tab's line, real ssh.exe; design/14 §14.8, decision 20). The test starts this script, reads what it names and tells it when it is done. No window, no key.

```text
cargo test -p haetty-gui --bin haetty the_real_ssh -- --nocapture       (the gate runs it with every other test)
```

- Starts `sshd.ps1`'s test sshd on 127.0.0.1 with `-AskHostKey` and a key locked by a passphrase made up for the run (host `test-p`), writes a second client config whose known_hosts is another empty file (the host key is unknown twice, once per console host), and prints:

```text
NAMED ssh <Windows' own ssh.exe>
NAMED host test-p
NAMED passphrase <the passphrase>
NAMED config <a client config>         (twice)
READY
```

- Then waits at most ten minutes for one line on stdin: the number of connections and of logins the test made. End of input without a line stops it too.
- It checks the sshd's side: that many connections (one per attempt, none by itself) and logins, the host key in both known_hosts files after the typed `yes`, nothing of the fixture left running. Prints PASS and FAIL lines and `TOTAL link-sshd.ps1: N passed, M failed`.
- Exit code: the number of failed checks. Without Git for Windows' sshd.exe or Windows' ssh.exe: one SKIP line, no READY, exit 0. Isolation: that of `sshd.ps1` (its probe passes before READY; `ssh -G` is read for the second config too).

### `scripts/e2e/windows/messages.ps1`

Messages between sessions end to end (Linux `messages.sh`; stage PT).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File messages.ps1 -Exe C:\...\haetty.exe
```

- A GUI whose tab runs the fake claude (the coordinator) and a detached worker `t1` made with `haetty task new`; every fake records the keys it reads.
- Checks: `HAETTY_COORDINATOR` in the worker and `parent=` in its task record; `haetty send` queues and the daemon delivers after the turn ends (nothing before the first turn, nothing during a permission question; a header line, the text, Enter); `--list` (text, `--json`); `--cancel`.
- `haetty ask` from the worker: reaches the idle coordinator and is answered by `haetty send` (printed by ask, not pasted into the worker); waits while the coordinator is busy and is answered by the person in the sidebar's asks line (Ctrl+Shift+E, Enter, the answer typed); times out with 124.
- "Stop messages to this tab" (refused afterwards, the waiting one withdrawn, nothing delivered) and "Receive messages".
- `haetty handoff`: the request to itself, then with a summary a new detached session `t2` whose first prompt carries the summary; `wait worker t2` gets its report.
- "Move tab to new window": a second GUI process shows the worker; the first window's tab set no longer has it.
- No message text in the logs; message lines in the event log. Not ported: the frame dumps.

### `scripts/e2e/windows/orchestrator.ps1`

The stage S3 orchestrator end to end (Linux `orchestrator.sh`): a task from the palette, the worktree and branch, the worker's folder and arguments, states from hooks, the message gate, worktree removal. Run with pwsh (UTF-8) from this folder's copy with `test-guard.ps1`:

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File orchestrator.ps1 -Exe C:\...\haetty.exe
```

Steps: (1) new task through the palette (title, description, prefilled repository and branch); (2) states from hooks, the tab name carries the state glyph; the worker command's own arguments are saved, the task prompt never is; (3) a question waits: the orchestrator holds; (4) ready: one paste and Enter reach the worker; (5) blocked; cleanup on command only.

### `scripts/e2e/windows/proxy-tab.ps1`

The claude proxy of a shell tab on Windows (stage PH; console fix PW, W4), end to end without a window.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\proxy-tab.ps1 -Exe <release haetty.exe, haetty-headless.exe beside it>
```

- A dev daemon of the given build writes its proxy folder (claude.exe and haetty.exe, links or copies of `haetty-headless.exe`; `haetty.path`). Each shell (cmd, Windows PowerShell 5.1, pwsh 7, Git Bash) runs in a ConPTY under haetty-headless with that folder first on PATH and types `claude ...`; a fake real claude (a console program in the run directory) records what it got.
- Checked per shell: injection of `--settings`; the arguments (a quoted one and a Hangul one); the exit code; the real claude has the tab's console; `-p`; claude-integration off; no recursion; the npm form (`claude.cmd`); no claude on PATH (127 and one line); `haetty --version` and haetty's output, error line and exit code through the console haetty.exe; values with `%`, `"` and `&` whole; nothing typed lost after Ctrl+C while the real claude waits; the arguments of `haetty send` (`%`, `&`, a quote, Hangul, an empty one) through the console haetty.exe compared with a program started directly (a copy of the console haetty.exe whose `haetty.path` names the recording fake).
- Also: a build without `haetty-headless.exe` beside haetty.exe makes no proxy folder; a command line that cannot be used gives exit code 2 and its line on the error stream, read through pipes from haetty.exe and the proxy folder's console haetty.exe, typed in each shell's tab, and with the error stream sent to a file (check 15).
- A worker of `haetty task new` whose program is not Claude Code (a dev daemon of this build that keeps running; the command line started with its search path spelled `Path`, `PATH` or `path`, and once as from a haetty tab): the session has one PATH, the proxy folder once and first, then the command line's own entries in their order (not the daemon's), and claude run there through cmd is the proxy, which starts the real one.
- The installed claude is never started: PATH is the run directory, Windows' own folders and Git's, and the script stops (exit 3) before any shell runs if a claude outside the run directory is on it.
- Use a release or dist build: a debug haetty.exe is a console program and hides the defect this checks.
- Exit code: the number of failed checks (3: refused before running).

### `scripts/e2e/windows/proxy.ps1`

The claude proxy (stage PH, H1; written, not run on Windows yet per its header). Takes `-Exe`. A proxy folder with `claude.cmd` as the daemon writes it (`"<haetty.exe>" claude-proxy %*`), a fake real `claude.cmd` that records its arguments, and the environment a shell tab gets. Checks what needs no terminal: the real claude runs with the same arguments and its exit code comes back; `-p` passes unchanged; a missing real claude gives exit 127 and one line; cmd and PowerShell both find `claude.cmd` first. The injected `--settings` needs a terminal (stdout): a person check (§6.1, "Windows proxy"). Isolation: `test-guard.ps1` run directory. PATH is only the proxy folder, the fake real claude and Windows' own folders: with the person's PATH behind them, "no real claude" found the installed Claude Code and started it (stage W1, 2026-11-17).

### `scripts/e2e/windows/own.ps1`

Finds, holds and ends processes that the calling script started. Dot-sourced by `bridge-measure.ps1`, `daemon-crash.ps1`, `daemon-kill-shells.ps1`, `git.ps1`, `start-folder.ps1`, `test-quiet.ps1` and `tools/test-heavy.ps1`. A number alone never ends anything: Windows gives numbers out again, and a parent number stays in a process after its parent is gone, so an older process of somebody else can look like a child.

- `Hold-Process ID [SINCE] [-Path EXE]`: opens the process, keeps its handle (its number cannot be given out again while it is held), then checks on that object that it runs, started no earlier than SINCE (default: the calling script's own start) and is EXE. Windows gives no path for a process that has only just started, so with `-Path` it waits up to about 2 s for one. Nothing when a check fails or something cannot be read.
- `Hold-Listed ROW`: the same for a `Win32_Process` row, and the start time has to be the row's.
- `Hold-Children PROCESS ROWS`: the processes of ROWS whose parent number is PROCESS's and that started no earlier than it. PROCESS's handle has to be held since before ROWS were read.
- `Test-Under FILE FOLDER`, `Hold-Under FOLDER [SINCE]`: whether FILE lies below FOLDER (both made whole, a `\\?\` in front left out, compared up to and with the `\` after FOLDER, so `run2` is not in `run`; a drive's root or a path that is not whole is never a FOLDER), and the running processes whose executable does, each held by `Hold-Listed`. It throws when the process list cannot be read, so that "none" is never a guess.
- `Stop-Held PROCESSES`, `Stop-HeldTree PROCESS`: end the held objects; the second also everything below, and looks a second time for what was starting meanwhile.

### `scripts/e2e/windows/quiet.ps1`

Dot-sourced by `lib.ps1`, `daemon-crash.ps1` and `daemon-kill-shells.ps1`. `Start-Quiet WORDS CWD` starts a program (WORDS: the program, then its arguments) on the desktop `haetty-e2e-quiet-PID` of window station `WinSta0` (`QuietDesk`: `CreateDesktopW` once per script, `CreateProcessW` with `lpDesktop`) and returns its process. A window there never takes the foreground of the desktop in use and gets no input from it; its process has no `MainWindowHandle` for the caller, so callers wait by time or by `status --json`, not for the window handle. `Quiet-Line` quotes each word that is empty or holds a space or a quote.

Keys on that desktop: `Quiet-Chord PID CHORD [WAIT]` (`ctrl+shift+p`, `down`, `]`) and `Quiet-Type PID TEXT` post key messages to the one drawn window of process PID on the script's own desktop (`Quiet-Type` sends each character through `Quiet-Chord` and rejects punctuation such as `:`; use `Quiet-Keys` for text with punctuation). A thread on that desktop joins the window's input queue and sets the modifier state there, since winit reads modifiers from it. Nothing is sent to the desktop in use, and no `SendInput` runs. They throw when the process has no drawn window there, or more than one.

`Quiet-Keys PID KEYS [WAIT]` takes the words of `SendKeys` that the scripts use: `^`, `+` and `%` before a key, `{ENTER}` and the other names in `$script:QuietVk`, `{X}` for a sign, and text. Groups, unknown names and a character that is no key of the keyboard (Hangul) throw before the key is sent. `Quiet-Size PID` gives the client size of the window, 0 and 0 without one; `Quiet-Title PID` its title, empty without one.

A key counts as sent only when the window has taken it. Behind each key message a second one is posted (`WM_UPDATEUISTATE`, which only turns the window's hidden focus rectangle on or off), and the modifiers stay down until `WM_QUERYUISTATE` shows that it was handled: posted messages are handled in their order, a sent one (`WM_NULL`) before them. A window that takes no key within `$script:QuietLimitMs` (10 s) makes the call throw. The key may still arrive after that, without its modifiers, so a caller that catches the error ends the window. A window blocked for N ms at a time costs up to 4 N per key.

### `scripts/e2e/windows/real-claude-check.ps1`

Checks `real-claude.ps1` (the helper a real Claude Code run dot-sources) with a fake (Linux `real-claude-check.sh` with `trust-fake.py`'s behaviour; stage PL's lessons L5 and L6).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File real-claude-check.ps1 -Exe C:\...\haetty.exe
```

- The fake is a console program compiled here (C#, `Add-Type`; no Python), kept as `$W\share\claude\versions\$VersionName`, the way Claude Code's native Windows install names binaries (X.Y.Z, no .exe). haetty-cc's `settings::is_claude` takes `claude`, `claude.exe`, `claude.cmd`, `claude.bat` and `...\claude\versions\X.Y.Z` for Claude Code; the helper's link is for any other name.
- The fake draws 2.1.334's folder-trust question with "No, exit" selected, moves the selection on Up and Down, and on Enter either ends (exit 1, "exit" in `$W\claude.log`) or goes on to a prompt with "? for shortcuts" ("trusted" in the log; every later key logged as "late key").
- Checked: `Get-RealClaudePath` gives the versions file the name `claude.exe` (link or copy) and keeps a path already named so; the window started with that path gets haetty's `--settings`; `Confirm-RealClaudeTrust` answers Down, then Enter on Yes, and presses nothing once past the question; a second tab shows "No, exit" selected first and Enter alone ends it; a window started with the raw `versions\X.Y.Z` path, without a link, gets `--settings` too.
- The real claude is never started (`Set-HaettyClaudeGuard`; every path is in the run directory).

### `scripts/e2e/windows/real-claude.ps1`

Dot-sourced after `lib.ps1` by a script that runs a real Claude Code in a haetty window (Linux `real-claude.sh`; stage PL's lessons L5 and L6, group "real-runs"). It starts nothing itself. Needs `Initialize-HaettyGuard` (`scripts\test-guard.ps1`) for the link's folder.

- `Get-RealClaudePath PATH`: returns PATH itself when its file name is one haetty takes for Claude Code (`claude`, `claude.exe`, npm's `claude.cmd`, `claude.bat`). Anything else (the native install keeps binaries as `...\claude\versions\X.Y.Z`; haetty takes that path for Claude Code too, any other folder's file not) is given the name `claude.exe` in `$env:HAETTY_RUN\real-claude-bin`: a hard link, or a copy where no link can be made (`$script:RealClaudeLinkKind` says which). Returns the path to start.
- `Confirm-RealClaudeTrust EXE SESSION [SECONDS]`: reads the observable tab SESSION with `EXE screen SESSION` until Claude Code's folder-trust question or its prompt shows (SECONDS, default 30).
  - The question selects "No, exit" first: it presses Down, and Enter only after the screen shows the selection on "Yes, I trust this folder" (pointer U+276F before it, as in 2.1.334 on Linux; `>` is taken too in case Claude Code draws an ASCII pointer in a Windows console: not seen on a real one).
  - SendKeys' `{DOWN}` reaches the window as the keypad's Down (no extended-key flag): a haetty before stage PW4 sent nothing for it.
  - Returns `$true` when it answered Yes or the tab is already past the question (then it presses nothing); `$false` when the selection did not move (nothing is confirmed) or neither showed in time; one host line says which.
- Keys go through `lib.ps1`'s `Keys`: only into the haetty window while it is in front, and never after input from somebody else.

### `scripts/e2e/windows/real-runs.ps1`

The four real Claude Code runs PW's list owes on Windows (stage PW5, item G2), one scenario each, in a dev instance of `-Exe` in a test run folder (`scripts\test-guard.ps1`), in the run folder's working folder, with the model haiku.

```text
pwsh -NoProfile -File scripts\e2e\windows\real-runs.ps1 -Exe <haetty.exe> [-NoWindow]
pwsh -NoProfile -File scripts\e2e\windows\real-runs.ps1 -Exe <haetty.exe> -Real [-Claude <claude.exe>]
     [-Only ide,ctrlc,mcp,npm] [-MaxRuns N] [-ClaudeVersion X.Y.Z]
```

Scenarios:

- `ide`: a dev window's tab runs claude with `ide-integration = true`; the editor server's lock file `<port>.lock` is in Claude Code's ide folder (with `-Real`, looked up by that one name, nothing else there is listed or opened; with the fake also its access list: one entry, the user's); Claude Code connects (the daemon's log); the lock goes when claude ends and stays gone after the daemon ended. No edit is asked for.
- `ctrlc`: `claude --model haiku` typed in a dev window's cmd tab goes through the tab's claude proxy (the claude it starts has `--settings` in the dev run folder on its command line); Ctrl+C twice ends it, the shell's prompt is back, a line typed right after reaches the shell, no claude process of the tab is left. Ctrl+C is sent only while the screen shows Claude Code's prompt (else FAIL, nothing pressed).
- `mcp`: claude with `--mcp-config` naming `<Exe> mcp` and `--strict-mcp-config` (Claude Code's CLI reference: only the given servers load, so the person's stay out and nothing is added to their configuration). `haetty mcp` runs as claude's child (PID, start time and command line in `mcp-process.txt`); the handshake is checked indirectly (haetty mcp's written bytes against the script's own handshake with it; nothing logs it; a mismatch is FAIL before claude starts); no MCP tool call (the daemon sees no `mcp` client); it ends with claude.
- `npm`: a worker made by `haetty task new` whose worker-command is npm's `claude.cmd` (with `-Real`: installed into the run folder from the npm registry, the native claude's version, install scripts not run, npm's global folder unchanged), started as `cmd.exe /e:ON /v:OFF /d /s /c "...claude.cmd"` with `--settings`, its hooks reporting to the dev daemon (`events.log`, `haetty workers --json`), a one-line task that needs no tool, then ended.

Window steps: `ide`, `ctrlc` and `mcp` make their tab in a dev window; the folder-trust question is answered only through `real-claude.ps1`'s `Confirm-RealClaudeTrust`; a detached npm worker that asks it is shown in a window of its own (`HAETTY_ATTACH`). `-NoWindow` runs the rest (with the fake, `mcp` then runs as a detached worker).

Fake and real:

- Without `-Real` every claude is a fake built here (C#: the trust question, a prompt, Ctrl+C twice, the editor connection with the lock's token, the MCP handshake, the injected hooks); `-Claude`, when given, must be a file inside this run's folder.
- With `-Real`, `-Claude` is the person's claude.exe (default: the first claude on PATH). The run starts a copy of it from the run folder, never the person's file, and the dev window keeps the person's `USERPROFILE`, `HOME`, `APPDATA`, `LOCALAPPDATA` and `CLAUDE_CONFIG_DIR`, so Claude Code finds its own login. They are put back after `Set-HaettyClaudeGuard` (which moves them into the run folder), and a cmd.exe child must see exactly them before any claude starts, else the script refuses: RULES #150's one exception on Windows, so the dev daemon reads the person's Claude Code folder too (reads only). The script reads nothing of the real `.claude` and logs nothing typed or shown.
- Drills (fake only): `-FakeTrust` the fake asks the trust question (always in a window run); `-PermissionDrill` the fake's worker asks for permission; `-ScreenDrill` once its prompt showed, the fake shows a permission prompt on the screen with no hook (each drilled scenario starts without it).

Rules:

- Before each scenario: not started from inside Claude Code (`-Real`), screen not locked, desk idle for 120 s (waiting at most `-IdleWaitSeconds`; the script's own keys count); else that scenario is NOT-RUN.
- Every start of claude counts and nothing else starts it (no `--help` or version probe): one start per scenario, at most `-MaxRuns` (4) per run. A start whose claude never reaches its prompt (it ended, no process found, no prompt in time, trust question unanswered) fails that scenario, and no further start follows (fakes too). Readiness is the prompt on the screen or the SessionStart hook (with no known question on the screen).
- The dev instance gets no `ANTHROPIC_*` and no `CLAUDE_*` variable but `CLAUDE_CONFIG_DIR` (names are printed, never a value), and `DISABLE_AUTOUPDATER=1` and `DISABLE_UPDATES=1` (Claude Code's documented switches), so no claude of the run updates an install.
- No permission question is ever answered: seen (status attention Ask, the hook's `ask` event, or the prompt on the screen), nothing is pressed, claude is ended by its process handle, FAIL (asked for permission). No login: NOT-RUN (no login) and no further start.
- Exit code: the number of failed checks; 77 no scenario ran; 3 refused; 2 stopped. Two or three failed checks also exit 2 or 3: read the output, not the code (a refusal prints "refusing", a stop "TOTAL aborted", a run "TOTAL real-runs: N passed, M failed").

### `scripts/e2e/windows/remote-messages.ps1`

Messages between two machines through the window's link (stage R8; the Linux `remote-messages.sh`), in a window,
against the test sshd of `sshd.ps1`: the "far" machine is a second dev instance behind it (`test-r`), the "near"
one the window's own. Fake claudes on both sides.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\remote-messages.ps1 -Exe C:\...\release\haetty.exe [-GitRoot <Git for Windows>] [-NoKeys]
```

- Before the window: through a login, the remote side's `HAETTY_*` are the fixture's letter for letter (a dev
  instance on a test pipe) and its `haetty` is the copy in the fixture's bin; otherwise it refuses.
- Checks: the bridge is up and relays messages (`ssh-host.test-r.messages = both`), a worker `t1` on each machine,
  `send test-r:t1` and back with haetty's own header and the sender's machine name, a pair that is `off` at the
  receiver refused with its reason, the 31st message of the hour refused, the palette's "Stop messages from HOST" and
  "Receive messages from HOST", and after the window closed "not connected" at once; no message text in the log, no
  window of the fixture.
- `-NoKeys`: for a PC in use (the person, 2026-12-22: no waiting for an idle desk). No idle check, no key, no pointer
  move. The window is opened by a restore, not by the Hosts screen: `last.tsv` holds one tab with `host = test-r`,
  program `cmd.exe /d` (it runs on the far daemon, here Windows) and no remote session, so the window makes a session
  on test-r's daemon and the bridge comes up. The window runs on a desktop of its own (`CreateDesktopW`, `lpDesktop`):
  started on the desktop in use, even `SW_SHOWMINNOACTIVE`, it came up restored and in the foreground (2026-12-23), and
  a window on another desktop cannot take that desktop's focus. One more check: the person's foreground window is not
  haetty's. The palette's Stop and Receive (2 checks) are skipped: they need keys and have no command line.
- First run 2026-12-23 (`-NoKeys`, build of `windows/2026-12-23-check`): 16 passed, 0 failed, 3 runs of 3; the two
  palette checks and the run with keys not yet.

### `scripts/e2e/windows/remote-task.ps1`

Remote workers (`task new --host`, `wait worker --host`, `handoff --host`) end to end on Windows (Linux `remote-task.sh`; stage R7), against the test sshd of `sshd.ps1` with `HAETTY_E2E_QUIET=1` (no keys or pointer moves on the desktop in use).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\remote-task.ps1 -Exe C:\...\release\haetty.exe [-GitRoot <Git for Windows>]
```

- Uses a recording `ssh.exe` first on PATH, a compiled fake remote `claude.exe` worker (`RemoteFakeWorker`) configured via `worker-command`, and an MSYS `haetty` wrapper under the fixture's `RemoteHome\.local\bin` (which can spoof `--version` for version-mismatch checks). Everything on both sides stays inside `HAETTY_TEST_TMP` with `HAETTY_INSTANCE=dev`.
- Opens the local window on `Quiet-Desktop` via a restored `last.tsv` tab for `test-r` (no keys needed) so the bridge comes up and the local Workers view tracks remote worker states across disconnect and reconnect.
- Checks: all 37 checks from `remote-task.sh` (host without `daemon = yes` and no ssh run, missing repo / missing base commit refusals, version mismatch refusals on `task new`/`wait worker`/`handoff`, bad CLI usage, `task new --host --json` with shell metacharacters in title, brief on stdin and not in recorded ssh argv, no forwarding or `-o` options, `wait worker --host` verified/timeout 124/unknown 1, `sshd` drop and reconnect while worker keeps running, `handoff --host` `new-tab` and `new-window` refusal, permission-ask message queuing with `0` bytes delivered) plus Windows-only sshd probe, quiet-desktop foreground, listener restart, and leftover-process checks. Without Git for Windows' `sshd.exe`: SKIP, exit 0.

### `scripts/e2e/windows/remote.ps1`

Remote-daemon tabs on Windows (stage R2, design/14 §14.8-§14.9; counterpart of `scripts/e2e/remote.sh`). The remote is a second haetty instance on this machine (own pipe, state, config and home in the run folder) behind the test sshd of `sshd.ps1` (MSYS sshd.exe on 127.0.0.1, POSIX login shell) with `ssh-host.NAME.daemon = yes`; the local side is a dev instance of the same run folder.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\remote.ps1 [-Exe <haetty.exe>] [-GitRoot <Git for Windows>]
```

Without `-Window`: no window, no key, about three minutes (a build included).

- Builds the debug haetty.exe (the remote's haetty, unless `-Exe` names one; `haetty-headless.exe` beside it for the remote daemon's claude proxy) and haetty-gui's unit tests with `tools\windows-env.ps1`'s toolchain (its tools must be installed), starts the fixture, checks through a login that the remote side's `HAETTY_*` are the fixture's letter for letter and no haetty is on its PATH, and runs the unit test `app_remote::through_sshd::remote_tabs_through_the_test_sshd` with the fixture's facts in `HAETTY_TEST_REMOTE_*`: the window's own link (`bridges::Link`, the bridge command the window makes, Windows' own ssh.exe on a console without a window) and one loop that plays the window's part. The test asks this script for the fixture's part (CMD lines on its output, DONE lines on its input); each of its CHECK lines is a check here.
- In `remote.sh`'s order, as far as it goes without a window: connect; a cmd.exe tab on the remote, typed keys and its screen, the remote login's environment and folder; the drop (the connection's sshd.exe ended by PID and start time, the listener stopped): `connection lost · reconnecting`, the remote session and its program running on (seen on the remote daemon itself), a key typed during the drop never arriving; listener back: the link back by itself to the same sessions and rows; a silent drop (the connection's sshd.exe suspended): lost after 45 s by the ping; refusals that stop the retries (a changed host key, a login key no longer authorized, a remote haetty of another protocol): the line, no new connection in the listener's log for 20 s, Enter connecting again; `test-p`'s passphrase question on the link's line and the typed answer logging in; the tab set with host and remote session id and a window started again reattaching both; a host without `daemon = yes` getting no bridge.

`-Window` adds, after that, the window half, on a desktop of its own (quiet mode), so it can run while the PC is in use (about five minutes in all). It needs `-Exe`, a release haetty.exe (the window and the remote's haetty).

- The window is a dev instance of the run folder whose programs see `ProgramFiles` there and no `tailscale.exe`. Its config: `test-w` (a login that runs cmd.exe) with `daemon = yes`, `shell = cmd`, a folder with a space and no `ssh-host.test-w.command` (so `c` runs `claude` there: the remote daemon's claude proxy, which starts the remote's fake `claude.cmd`); `test-p` with `daemon = yes`; `test-n` without.
- In `remote.sh`'s order: Enter on `test-w` on the Hosts screen: the bridge connects, a cmd.exe tab of the remote daemon (no new session in the local one), host and remote session id in the tab set, typed keys, the remote login's environment; the remote tab's sidebar (R3) shows the remote's task records, tools and git changes, not this machine's; the drop: remote program running on, a key typed then dropped with a note and never arriving; listener back: tab reconnected by itself to the same session and rows; `c`: the fake claude on the remote reports through the remote's hooks and the window hears it through the bridge; the window started again reattaching the remote sessions from the tab set; `test-p`'s passphrase question on the tab's line and the typed answer logging in (answer and question in no log); `test-n`: a plain ssh tab, no bridge.
- Frames: `$W\remote-tab.ppm`, `lost.ppm`, `passphrase.ppm`; the host in the tab name is kept as a frame only, no check reads it.
- ssh's arguments (`-T`, no forwarding, no option of haetty's own), which `remote.sh` reads from its fake ssh, are checked by `remote::tests` on `bridge_command`, the function both halves connect with; Windows' own ssh.exe here logs no arguments.

`test-w` is a Windows host whose login shell is cmd.exe, as Windows' own OpenSSH server has it by default. This machine has no such server; its stand-in is a key of its own in `authorized_keys` whose forced command hands the client's command to cmd.exe (written into a `.cmd` file, run with `cmd.exe /d /c FILE`: MSYS would quote the words in its own way, which cmd does not read). Win32-OpenSSH's own form, `cmd.exe /c "WORDS"`, is run by `remote::tests::each_login_shell_starts_haetty_bridge_once_from_the_install_place_or_path`. The client config names `test-a`, `test-p`, `test-w` and `test-n` (a plain host for the window half) and keeps everything in the fixture's folder.

Exit code: the number of failed checks (with `-Window` also 77 and 2, as `lib.ps1` gives them). Without Git for Windows' sshd.exe: one SKIP line, exit 0.

### `scripts/e2e/windows/restore-cmd.ps1`

A restored `cmd` tab gets its Claude Code conversation back in the folder claude ran in
(`windows/2026-12-20-restore`, record `docs/history/2026-12-20-windows-restore.md`). The window opens twice, on
the script's own desktop; no key is sent.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File restore-cmd.ps1 -Exe C:\...\haetty.exe
```

- The run's `last.tsv` holds four `cmd.exe` tabs: one saved in `%SystemRoot%\System32` whose conversation's transcript
  lies under the project folder of another folder (`proj a`, its first `cwd` line names it), one saved in its own
  claude's folder, a plain one, and one saved in `System32` whose claude folder is gone. The window starts in
  `System32`, as from a `cmd` there, with the tab set restored.
- Checked at the first start and again after the window and its daemon ended (the second start restores what the first
  saved; the fake claudes' sessions are told their conversation by a `statusline` report as Claude Code's hooks would):
  the first conversation resumed in `proj a`, the second in its own folder, none for the gone folder, two claude starts
  in all, four tabs, the plain tab in its folder, the names and the order. When the first one is not seen, the tab's
  child processes and its screen's last lines are printed (`DIAG`).
- A build without the restore fix fails the first check at both starts.

### `scripts/e2e/windows/select.ps1`

Text selection by mouse (Linux `select.sh`; stage PX; DESIGN.md 2.1, 3.7), without the person's clipboard.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File select.ps1 -Exe C:\...\haetty.exe
```

- `haetty-headless.exe` must be beside haetty.exe (claude typed in the tab runs through the proxy).
- A cmd tab showing a file: drag, a wide character from either cell, double click (a word), triple click (the whole wrapped line), Shift+click, Alt+drag (a rectangle) are checked by the byte count haetty logs for each finished selection ("copied N bytes to Clipboard": copy-on-select's default, which on Windows goes to the clipboard since 2026-12-19, here the window's own test clipboard). Esc and typing clear a selection (the frame is the one before); a middle click pastes nothing; the grid never changes; no selected text in the log.
- A program with mouse reporting on the alternate screen (`mouseprog.exe` of `kit.ps1`, through ConPTY) gets a plain drag, not a Shift+drag, and a Shift+drag selects there. A selection inside the diff overlay of a Claude Code tab. A drag onto the tab bar scrolls into the scrollback. The system clipboard's sequence number is unchanged at the end: the window keeps its clipboard in memory (`HAETTY_TEST_CLIPBOARD`, set by `lib.ps1`).
- Left out, with a SKIP line each: Ctrl+Shift+C, Ctrl+Shift+V, OSC 52 (it would read or write the person's real clipboard; Windows has one per session), the primary selection and its middle-click paste (Windows has none: README), the selection kept while output scrolls and gone when a program rewrites its row (both observed through a copy only).

### `scripts/e2e/windows/sessions.ps1`

The session browser end to end (Linux `sessions.sh`; stage P4, record `docs/history/2026-12-02-p4.md`).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File sessions.ps1 -Exe C:\...\haetty.exe [-NoWindow] [-Count 500] [-BigMB 20]
```

- The script writes fake Claude Code transcripts (no Python: `fake-transcripts.py`'s shapes in PowerShell) into a folder shaped like `%USERPROFILE%\.claude` inside the run directory: `-Count` conversations over five projects (one with broken lines, one whose last line is still being written, one without any name, one named with `/rename`, one with an Edit result, some with subagents), one of `-BigMB` megabytes (default 20; the test folder has a size limit, `HAETTY_TEST_TMP_MAX_MB`), and what Windows adds: one project folder whose transcripts spell its path four ways (drive letter in either case, `\` or `/`, a separator at the end), a path whose parts start with the letters of JSON escapes (`\t \n \r \b \f \u`), a Hangul folder with a space, a transcript without any folder.
- First, without a window (`-NoWindow` runs this half alone: no window, no keys, no daemon, no idle desktop): `haetty sessions --json` cold and from the saved index (read by a strict JSON parser; every `project` and `transcript` compared with the path as written), counts, names, tokens, times, subagents, the saved index, the marks file, the text list with the home folder as `~`, the Claude folder found through `USERPROFILE` alone and through `CLAUDE_CONFIG_DIR` in another spelling, nothing written under the Claude folder, no daemon started. The Linux budgets (200 ms from the saved index, +10 MB) are reported: a slower Windows run prints INFO, not FAIL.
- Then a window with a cmd tab: the overlay from Ctrl+Shift+O and the palette; Enter continues a closed conversation in a new tab (`--resume ID` to the configured claude, the fake of `kit.ps1`) and then goes to that tab instead of a second one; `f` forks (`--resume ID --fork-session`); `d` shows the last Edit; `r` names, `p` pins, `h` hides (haetty's state folder only); no name or prompt in the log.
- `integration off` (two checks): a copy of `cmd.exe` named `claude.exe` in the run folder (`/k`, so no fake start is recorded) is typed into the cmd tab; the project's newest conversation must show `integration off` within 20 s (`haetty sessions --json`, a process of its own), and Enter on it in the browser must go to that tab (3 running sessions within 10 s, no new claude start).
- Not ported: mode 600 of the index file, the frame PNGs.
- The real profile and the real `%USERPROFILE%\.claude` are never read, listed or written.
- Helpers: `Set-SessionsProfile` (a profile in the run folder), `Write-Transcript` (`$Cwd` is what the records say; "" means nothing, and the project is then `$FolderCwd`, what the other transcripts of that folder say, or without any the folder's name), `Read-List` (one `haetty sessions --json`: exit code, time, peak working set, the document read by `System.Text.Json`, strict so a wrong escape is an error).

### `scripts/e2e/windows/settings.ps1`

The settings button and panel end to end (Linux `settings.sh`; stage PS, DESIGN.md 2.4 and 3.16).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File settings.ps1 -Exe C:\...\haetty.exe
```

- A shell tab whose program records every key it reads and asks for mouse reports when told to (`-Log`; once `-Flag` exists it sends `?1000h`); a Claude Code tab (fake claude) asked for a permission through the hooks. The pointer is moved (`lib.ps1`: `Move-To`, `Click-At`).
- Checks: the button over a shell tab's corner only near the pointer, gone on a key and under mouse reports; a click on the button's cell opens the panel and a click beside it does not (at the display's own scale, which is printed: run it once at 150 % too); Ctrl+, and the palette; nothing reaching the program while the panel is open; the theme preview and Esc (nothing written); a font-size change (one session resize; saved into a config file with CRLF line ends, its comment and an unknown key kept; `config.bak`); kept after a restart (the same 80x20 grid needs a wider window at 14 pt); a permission-waiting tab unchanged; the real config file untouched.
- Mouse reports need ConPTY to pass `?1000h` on: the embedded OpenConsole does, the system's older conhost does not (HANDOFF, pitfalls).
- `Frame` reads the newest frame (`HAETTY_DUMP_FRAME`, a PPM "P6 w h 255") whole, retried while the window is writing it; `Ink` counts pixels that are not the background (the top-left pixel) in the bottom-right cell's area. The PPM header has one separator after the maximum value.

### `scripts/e2e/windows/sidebar.ps1`

The sidebar and the claude proxy in a GUI tab (Linux `sidebar.sh`; stage PH, H1 and H2; DESIGN.md 13).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File sidebar.ps1 -Exe C:\...\haetty.exe
```

- `haetty-headless.exe` must be beside haetty.exe (the proxy runs it).
- A cmd tab in a wide window: `claude --model haiku` typed in it runs through the proxy folder's `claude.cmd` and `haetty-headless claude-proxy` (the fake claude records its arguments: `--settings` added, `--model` kept). Hooks in Claude Code's order (sent by the script: SessionStart, a prompt, five agents of which one nested and one in the background, a question of one agent) make it a Claude Code tab with the sidebar's Agents.
- Also: `haetty agents` lists them (a Windows path's file name as the target); the grid never changes; idle CPU with five agents running; `q` and Enter end it and the tab is a cmd tab again; the tab set keeps the conversation (no key-like value, no prompt, the tab named cmd after its program; readable by no other account) and a restart types `claude <its arguments> --resume ID` into cmd (a Hangul folder with a space), through the proxy again; `restore-claude-args = none`.
- A narrow window: the sidebar over the terminal (Ctrl+Shift+S), an agent's record (Enter). The docked sidebar from the keyboard (Ctrl+Shift+E): typed text stays out of the program, Esc gives the keyboard back.
- Not ported: zsh with `~/.local/bin` first (shell integration is not done on Windows: README), the themes' frame dumps.

### `scripts/e2e/windows/soak-verdict.ps1`

The verdict of a Windows soak series (`soak.ps1`). The Linux twin is `scripts/e2e/soak-verdict.py`: the same rule and numbers; `scripts/e2e/soak-cases` holds synthetic series that both must judge alike (`test-soak-verdict.ps1` here).

Rule (F0, 2026-11-08; the libghostty band, 2026-12-06):

- Threads last <= threads at 5 min + 3 (Windows' own pool threads); handles last <= handles at 5 min + 20; descendants and sessions: the last sample equals the first; task worktrees 0 at the end.
- Full, per session: a session is full from the first sample from which its scrollback rows no longer grow by more than max(100 rows, 1 %) over the sample it is at (samples where it is alive). A session that never grew by more than 100 rows does not count. Baseline = the latest full time over the sessions that grew. A session still growing at the last sample: no baseline (FAIL).
- Engine ghostty: libghostty keeps whole pages, so a full session's rows go up and down by a page (a sawtooth) and never settle. Such a session is judged by a band instead of growth: it FAILS only when a sample, the extra end sample included, lies more than max(100 rows, 1 %) above the band's top; it is full from the first sample that reaches the band's bottom (or from which it no longer grows). The band comes from the engine and the scrollback setting (`-Limit` bytes, the sessions' `-Grid COLSxROWS`; `Get-GhosttyBand`) when this pin of libghostty-vt has the numbers; otherwise from the run's first half (`Get-SoakEarlyBand`): per session, after its first drop of more than 100 rows, its lowest sample up to its highest sample plus the largest drop seen there. A session with no such drop in the first half is judged by growth. Every other engine (native, or none given) is judged by growth alone.
- From the baseline on, the window must be at least half the run, at most 1800 s (P1c: 300 s for a 600 s run), and the GUI's and the daemon's private working set at the last sample at most 4 MB above their values at the baseline sample.
- Operations: the counts of the run are done (200/50/20/10 at 3600 s, scaled as soak.ps1 scales them); the window and the daemon are alive at the end.
- A series without the `sessions_rows` column predates this rule: not judged, FAIL.

libghostty-vt 0.2.2 (`$script:SoakGhosttyPin`), measured with `crates/haetty-core/examples/mem.rs` (2026-12-06; `soak-verdict.py` has the same numbers): a standard page is 401 408 bytes and holds 387 rows at 120 columns; a row costs 8 bytes plus 8 per column, so the page's bytes for rows and cells lie in `SoakGhosttyGrid`.

`Get-GhosttyBand` returns `{ Band = @(bottom, top) or $null; Note }`: the scrollback rows libghostty holds once full. `Read-SoakSeries` reads numbers as ints and `sessions_rows` as a hashtable id -> rows. `Get-SoakBaseline` returns `{ Tb, Notes }`, `Tb` being the baseline seconds or `$null` when a session is still growing at the last sample or lies above its band.

### `scripts/e2e/windows/soak.ps1`

Soak v2 (T4) on Windows: the Linux `soak.sh` with the same operations (200 x open/close a tab, 50 x detach/attach, 20 x task + worker exit + worktree removal, 10 x theme change) spread over `-Dur` seconds (default 3600) around four tabs (a burst of 500 lines every 10 s, a line every 0.2 s, two idle). A sample every `-SampleS` seconds between operations: threads, handles, private working set of the GUI and the daemon, the daemon's descendant processes, sessions, task worktrees left.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File soak.ps1 -Exe C:\...\haetty.exe -Out soak.csv
```

- Keys go through SendInput (`lib.ps1`): it runs only on an idle desktop and stops at once if the haetty window loses the foreground.
- Verdict: `soak-verdict.ps1` (the rule is in `docs/code` under that file; `scripts/e2e/soak-verdict.py` is the Linux twin). In short: threads and handles near the 5-minute sample; descendants, sessions, worktrees; per session the full time; from the last full time on, at least 30 min, and the GUI's and daemon's private working set at most 4 MB above their values at that time; every operation done; alive.
- The scrollback limit is the test's alone (`-Limit`); the product default is 12 MB. With `-Limit` and `-SampleS` left out: the hour's numbers (800 000 bytes, a sample every 300 s) for `-Dur` 3600 and more, the short soak's (`scripts/e2e/soak-short.sh`: 160 000 bytes, every 30 s) for a shorter run. See `soak.sh` (`SOAK_LIMIT`), measured in DESIGN.md section 10.11.
- The worker is Claude Code's name (`claude.exe` = powershell); it prints a line and ends after 3 s.
- The verdict's engine label is `HAETTY_E2E_ENGINE`, `native` when it is not set (the default engine since 2026-12-20); `tools/overnight-soak.ps1` and `tools/windows-catchup.ps1` always set it.
- It does not use `Start-Gui` (which passes `--restore-tabs false`): the run needs the three restored tabs.
- `SbMax` is the largest scrollback of a session in rows (-1: the build does not report it); `SbList` gives `id:rows` of every session, `;` between.

### `scripts/e2e/windows/ssh.ps1`

SSH tabs and the Hosts screen on Windows (stage P6; counterpart of `scripts/e2e/ssh.sh`), against the test sshd of `sshd.ps1` (Git for Windows' sshd.exe on 127.0.0.1, everything in the run folder) with Windows' own ssh.exe and with Git's. Every ssh of the run gets `-F` (`HAETTY_SSH_CONFIG`): Windows' own ssh.exe takes `~` from the account whatever the environment says, so nothing else keeps it out of the real `%USERPROFILE%\.ssh`.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\ssh.ps1 -Exe <release haetty.exe, haetty-headless.exe beside it> [-Window] [-GitRoot <Git for Windows>]
```

Without `-Window`: no window, no key, no daemon, no idle desktop (about a minute and a half). In `ssh.sh`'s order:

1. `haetty ssh --list --json` and the text list over a config with an Include, a wildcard host and a Match, and a fake `tailscale.exe`: the Include followed, the wildcard left out, the Match applied, both aliases of the tailscale device merged with it; the arguments haetty gave `ssh -G` (`-F` first, `--` before the host); tailscale asked for nothing but `status --json`. Through Windows' ssh.exe and through Git's.
2. Which file `ssh` is, for haetty's own `ssh -G` and for a session's program `ssh`, with two recording ssh.exe in two folders of PATH (both must take the first), and what the same does with an `ssh.cmd` in the first folder and an `ssh.exe` beside haetty.exe (printed, not judged). That PATH has no tailscale.exe: the list must be the config's hosts alone, which it is not when a program of the run reaches the PC's own Tailscale.
3. `haetty ssh` with a command line that cannot be used: the usage line, exit 2, no window.
4. A session under haetty-headless whose program is the client with the arguments of `hosts::ssh_args` (`-F`, `-t`, `--`, the host, the remote command with the folder), in the ConPTY haetty ships and in Windows' own console host (a file where the shipped copy's folder would be; the `[pty]` line of `--trace` says which ran): the remote side has a terminal of the session's size, a resize reaches it, `COLORTERM`, `TERM_PROGRAM`, `TERM`, the folder with a space, the alternate screen, a 24-bit and a 256-colour cell, Hangul two cells wide, Hangul typed and edited on the remote shell's line. After the resize an Enter is typed first and the script prints whether it arrived: a program of Git for Windows, Git's ssh.exe among them, sometimes loses the first key after a resize, in both console hosts and without any ssh; and through Git's ssh.exe the resize itself sometimes does not reach the remote side. Both are printed and not judged for Git's ssh.exe; through Windows' own the resize is a check.
5. The host's command (`-l -c '...'` with quotes and a `$`) with `exit` giving 0, and `exit 3` giving 3.
6. The drop (the connection's sshd.exe ended by PID and start time, after the remote prompt was seen): the session's exit status is 255, `hosts::LOST`. A stopped listener: 255 at once.
7. No process of the run left (none whose program lies in the run's folder and none whose command line names that folder; the remote side's by the fixture's job), no key material in anything the run wrote.

Without Git for Windows' sshd.exe it says so and runs 1 to 3, then what a fake ssh can show: the exit status 255, 3 and 0 of a session whose program is `ssh`.

`-Window` adds, after 1, the window part, on a desktop of its own (quiet mode), so it can run while the PC is in use (about two minutes in all). A recording ssh.exe first on PATH hands on to Windows' own (Git's when there is no other). Checks: the Hosts screen from the palette (3 rows, both sources); Enter on `test-a` in a new tab with `ssh-host.test-a.dir`; the arguments the tab's ssh got (`-F`, `-t`, `--`, the host, the remote command; nothing that forwards); the remote side's `COLORTERM`, `TERM_PROGRAM`, `TERM` and folder on the tab's screen; a 24-bit colour in the window's frame; Hangul; the drop (the tab stays, the log says so, exit code 255); Enter reconnecting and the old session gone; `c` with `ssh-host.test-b.command`; a saved tab set starting ssh again; `haetty ssh test-a` as a window of its own (the first window and its daemon are ended and its tab sets removed before, so the new window reopens no tab of the first). Then, in that window, `f` on the Hosts screen (stage AR4H; `ssh.sh`'s last step): `test-a` picked by `/`, `f`, `LOCAL:127.0.0.1:REMOTE` typed, Enter: the tab's ssh got exactly `-F <config> -L LOCAL:127.0.0.1:REMOTE test-a`, and a page served by `python -m http.server` on 127.0.0.1:REMOTE is read through 127.0.0.1:LOCAL. With `-Window` the test sshd is started with `-LocalForward` (only `-L` is allowed; every other forwarding stays off). Without a Python (the Microsoft Store alias does not count) the forward is not run and the script says so. Not ported: OSC 52 (never touch the real clipboard) and the frame PNGs. Without the remote `-Window` adds nothing and says so.

Configs: Windows' own ssh.exe gets a config whose Include is an absolute path with a drive letter (a relative one it would look up in the account's `.ssh`); Git's gets `<home>\.ssh\config` with a relative Include (it does not follow one written with a drive letter). The session of 4 is left without a logout: Git's `/etc/bash.bash_logout` clears the screen, and the colours are read from the screen at the end.

The recording ssh.exe waits for the ssh it hands on to for `HAETTY_TEST_SSH_SECONDS` at most (900 when unset or no number), then ends it and itself with 253, which is none of the codes the checks look for (0, 3, 255). Before starting the real ssh it puts itself into a job of its own that Windows ends with its last handle, so the real ssh ends with it also when haetty ends the recording one (`ssh -G` that gave no answer in 5 s).

Isolation: `test-guard.ps1`'s run folder; a dev instance with a pipe of its own; `USERPROFILE`, `HOME`, `LOCALAPPDATA`, `APPDATA` and `ProgramFiles` in the run folder (`ProgramW6432` with it: a new 64-bit process takes its ProgramFiles from that one, so the script asks a cmd.exe what it got); PATH made of the run folder's bin and Windows' own folders. The script stops (exit 3) before anything runs when the tailscale haetty would find, or a claude or an ssh.exe on that PATH, lies outside the run folder, and every later call of haetty.exe or haetty-headless.exe is refused when, with that call's own PATH, haetty would find a tailscale outside it. Exit code: the number of failed checks (3: refused before running; with `-Window` also 77 and 2).

### `scripts/e2e/windows/sshd.ps1`

Dot-sourced by the Windows e2e scripts that need a remote: Git for Windows' sshd.exe (an MSYS program) run by the current user, never as a service. Windows has no sshd of its own on a test machine and none is installed. The caller has a run folder already (`scripts\test-guard.ps1`: `Initialize-HaettyGuard`, `Set-HaettyClaudeGuard`).

```text
$S = Start-TestSshd -Dir "$W\sshd"
try { $env:HAETTY_SSH_CONFIG = $S.Config; <ssh -F $S.Config $S.HostAlias ...> } finally { [void](Stop-TestSshd $S) }
```

Functions:

- `Start-TestSshd -Dir DIR [-HostAlias test-a] [-Passphrase TEXT] [-RemoteEnv @{}] [-AskHostKey] [-LocalForward] [-GitRoot DIR]`: `-LocalForward` sets `AllowTcpForwarding local` (and the parsed-config check expects it) for `ssh.ps1 -Window`'s forward; without it no forwarding of any kind is allowed. Makes DIR and starts the listener on 127.0.0.1 and a free high port (a clash: another port, five tries), runs the probe and returns the fixture's object; when the probe finds anything off it stops everything again and throws.
  - DIR must not exist, must lie in the run folder and must have no space in its path (the fixture writes paths into `sshd_config` and `ssh_config` and reads them from `ssh -G` unquoted); such a DIR is refused before anything is made. Hangul in the path is fine.
  - It writes a host key, a user key and, with `-Passphrase`, a second passphrase-protected key (host alias `test-p`, BatchMode no), `authorized_keys`, `sshd_config`, the listener's log and `listener.pid` (its Windows PID and start time; sshd's own PidFile holds an MSYS PID, which is no Windows PID), the client's `ssh_config` (the file for `HAETTY_SSH_CONFIG`) and `known_hosts`.
  - `-AskHostKey` leaves `known_hosts` empty and sets StrictHostKeyChecking ask (the probe uses a file of its own).
- `Stop-TestSshd $S`: the listener, every connection and every program of a login, each by PID plus start time; returns the PIDs still there when it gave up (none is the rule).
- `Stop-TestSshdConnection $S`: drops the connections (each connection's own sshd.exe); the listener stays.
- `Stop-TestSshdListener`, `Start-TestSshdListener`, `Restart-TestSshdListener`: the listener alone, on the same port; connections that are up stay up.
- `Get-TestSshdConnection`, `Get-TestSshdProcesses`.
- `Get-TestSshdWindows $S`: the visible top-level windows of the fixture's processes, as `<pid> <class>` (none is the rule); without a fixture: those of every process, to see that the desktop lists windows at all.
- `Invoke-TestSsh $S SSH ARGS [-TimeoutMs N] [-Config FILE]`; `Start-TestSsh` / `Complete-TestSshdTool` for one that runs while the test does something else: `SSH -F <config> ARGS` without a window, the client's `HOME` and `USERPROFILE` in DIR, no agent, no askpass.
- `Write-TestSshConfig $S FILE BODY`: another client config (Host blocks, an Include) and then the lines that keep it inside DIR. `Test-TestSshConfigIsolation $S HOST [-Config FILE]` is the probe's part (a) for a host of it, to run before the first connection to that host.
- `Protect-TestSshFile FILE`: one access entry, the user's, for a file an Include of such a config names and for a private key the test makes itself. Windows' own ssh.exe refuses an included file with the entries every file under `%PUBLIC%` inherits ("Bad permissions", INTERACTIVE), also under `-F`, although the file `-F` names passes with those same entries.

The object: `Dir`, `Port`, `HostAlias`, `User`, `Config`, `KnownHosts`, `UserKey`, `LockedKey`, `RemoteHome`, `RemoteBin`, `RemoteEnv`, `RemoteProgramFiles`, `Log`, `ListenerPid`, `ListenerStart`, `Tools` (`Sshd`, `GitSsh`, `WindowsSsh`, `Keygen`), `Evidence` (the probe's lines, for the caller to print) and `Facts` (`Shell`, `Tmp`).

What isolates what:

- The listener: `ListenAddress 127.0.0.1` and `AddressFamily inet`, nothing else; `sshd -T` is read before every start and the start is refused unless its only listenaddress is `127.0.0.1:<port>`; afterwards the one listening socket of that port must be 127.0.0.1 and owned by the listener's PID. No forwarding of any kind, no password login, no user rc file, no `~/.ssh/environment`, no subsystem.
- A login's home: MSYS takes it from the `HOME` of the process that asks (`db_home: env` in Git's `etc\nsswitch.conf`), so the listener is started with `HOME = DIR\rhome`: a login starts there and bash finds no startup file of the person's. StrictModes stays on: Git's mounts are `noacl`, where MSYS reports every file as the user's own with mode 644 and every folder 755.
- A login's environment: the listener is started with an environment made here, not the caller's. Of its own environment sshd on MSYS hands a login `PATH`, `PATHEXT`, `COMSPEC`, `SYSTEMROOT`, `SYSTEMDRIVE`, `WINDIR`, `PROGRAMFILES`, `ALLUSERSPROFILE`, `COMPUTERNAME`, `OS`, `CYGWIN`, `MSYSTEM` and `TZ` and nothing else (seen: a `LOCALAPPDATA`, `USERNAME` or `HAETTY_*` of the listener does not arrive). The fixture sets the first seven: PATH is `DIR\rhome\bin`, Git's `usr\bin` and `mingw64\bin` and Windows' own folders, each refused when it holds a claude or a `tailscale.exe`; ProgramFiles is the empty `DIR\pf`, so `%ProgramFiles%\Tailscale` is not the real one. That holds because the listener's environment has no `ProgramW6432`: a new 64-bit process gets its ProgramFiles from `ProgramW6432` when it is there, whatever ProgramFiles itself was given (a script that changes ProgramFiles in an environment it inherited must change `ProgramW6432` with it); the probe asks a Windows program of a login (cmd.exe) for the value it has. `SetEnv` adds `USERPROFILE`, `LOCALAPPDATA`, `APPDATA`, `TEMP`, `TMP` and `TMPDIR` in DIR and the remote instance's `HAETTY_INSTANCE=dev`, `HAETTY_SOCKET`, `HAETTY_STATE_DIR`, `HAETTY_CONFIG_DIR` and `CLAUDE_CONFIG_DIR` (`-RemoteEnv` adds or replaces); sshd reads only its first `SetEnv` line, so they are one line, and a backslash is written twice.
- The client: `ssh_config` names `IdentityFile`, `IdentitiesOnly yes`, `IdentityAgent none`, `UserKnownHostsFile` and `GlobalKnownHostsFile` in DIR; a private key file has one access entry, the user's (icacls), which Windows' own ssh.exe demands. For Windows' own ssh.exe those lines are the whole isolation: it takes `~` from the account's profile folder whatever `HOME` and `USERPROFILE` say (seen with `ssh -G`), so a test never starts it without `-F` and never with a config that lacks them (`Test-TestSshConfigIsolation` first). Git's ssh.exe takes `~` from `HOME`, then `HOMEDRIVE`+`HOMEPATH`, then `USERPROFILE`, and gets `HOME = DIR\chome` besides.
- The processes: the listener is started in a job object of this fixture (no breakaway, so MSYS keeps every program of a login in it; the job ends them all when the calling PowerShell ends, however it ends). A Windows parent PID is useless here: MSYS replaces a process on exec, so the parent of a connection's sshd.exe is a PID that is gone. The job's PID list is what `Stop-TestSshd` and `Stop-TestSshdConnection` walk, and each process is ended by its PID after its start time matched. The listener's own PID and start time are kept only while that list holds the PID: a listener that ended at once (a taken port) and whose PID another process got is not taken for it.

The probe (`Start-TestSshd`'s last step):

- (a) `ssh -G -F <config> <host>` with Windows' own ssh.exe and with Git's: identityfile, userknownhostsfile and globalknownhostsfile inside DIR, hostname 127.0.0.1, the port, identityagent none.
- (b) through a connection, in a `bash -c` shell and in a login shell: pwd, HOME, the SetEnv values letter for letter, PROGRAMFILES, every PATH folder (in DIR, Git's or Windows' own, none with a claude or a `tailscale.exe`), `command -v claude`, `command -v haetty`, `command -v tailscale`, the Claude Code folder a haetty there would read (`CLAUDE_CONFIG_DIR`, else USERPROFILE's or HOME's `.claude`; RULES #150) inside DIR, no value that names the real profile folder, no Claude Code or haetty tab marker.
- (c) the listener's socket.

A login's shell is MSYS bash (`/usr/bin/bash`): POSIX shell words work there, cmd and PowerShell words do not (only Windows' own sshd gives those shells). A login shell (`bash -l`) reads Git's `/etc/profile`, which puts `~/bin`, `/usr/local/bin`, `/usr/bin` and `/bin` before the PATH above and sets `LANG` from Windows' language. `/tmp` is MSYS's `usertemp` mount, kept in memory that every MSYS program of the user shares: it is the person's real temp folder whenever any Git Bash runs, so nothing on the remote side may name `/tmp` (`TMP`, `TEMP` and `TMPDIR` are in DIR). A login with a terminal (`ssh -t`; `-tt` when ssh's own input is no terminal, and the size is then 0 0) has an MSYS pty (`/dev/pty0`, `stty` works). A Windows program started there gets a pseudo console of MSYS's making: a conhost.exe and a cygwin-console-helper.exe join the fixture's job, and that console's `ESC [ 6 n` (it asks the terminal for the cursor) reaches the client before the program's output. None of it shows a window. Started from an elevated PowerShell the listener and every login are elevated.

### `scripts/e2e/windows/strip.ps1`

The git strip end to end (Linux `strip.sh`; stage LY1, `design/25` §25.4). The window is on the script's own desktop (`quiet.ps1`), keys and pointer messages go to it there, so it runs while the PC is in use and moves no pointer.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File strip.ps1 -Exe C:\...\haetty.exe
```

- `haetty-headless.exe` must be beside haetty.exe. A cmd tab in a fixture repository of four commits, a window of 200 columns; the checks and their letters (a) to (e) are `strip.sh`'s, with `mouseprog.exe` of `kit.ps1` in place of `select-prog.py`.
- More than on Linux: in the Git screen a commit row opened, Esc goes back to the repositories and a second Esc closes it, and the frame during the drag of the line differs from the one taken right before the drag.
- Less than on Linux: the drag goes straight to column 25; `strip.sh` goes to column 30 and comes back to 25 before the release.
- Frames in the run folder: `strip-narrow.ppm`, `strip-wide.ppm`, `strip-before-drag.ppm`, `strip-outline.ppm`.

### `scripts/e2e/windows/tabs.ps1`

Stage S2 tab features end to end (Linux `tabs.sh`): repo:branch names, rename, diff views, closed tabs reopened with `--resume` (never twice), detach and attach. Run from this folder's copy with `test-guard.ps1`:

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; powershell -ExecutionPolicy Bypass -File tabs.ps1 -Exe C:\...\haetty.exe
```

- The haetty window must stay in the foreground (keys are sent to it); a check that cannot focus it fails instead of typing elsewhere.
- Steps: (1) branch names, Claude Code's session name first (`proj:feat/x`); (2) rename with Hangul through SendInput's Unicode keys, the name is not logged; (3) diff views from an Edit hook pair on `a.txt` and an untracked file; (4) closed tabs: tab 2 with a conversation and a transcript, reopened with `--resume`, never twice (Claude Code's project key: every character that is not a letter or digit becomes `-`); (5) detach and attach.

### `scripts/e2e/windows/tailscale.ps1`

Tailscale on the Hosts screen on Windows (stage T1, design/14 §14.11; counterpart of `scripts/e2e/tailscale.sh`) and, with `-Window`, OSC 7501 marks (P-R1). No real `tailscale.exe` is ever run: the tailscale of the run is a fake console program in the run folder, and the script stops (exit 3) before any haetty call when the `tailscale.exe` haetty would find lies outside the run folder.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\tailscale.ps1 -Exe <haetty.exe> [-Window]
```

The fake is a `tailscale.exe` (a C# console program built with Windows PowerShell 5.1's `Add-Type`), not a `tailscale.cmd`: `tailnet::command()` looks only for a file named `tailscale.exe`, on PATH and in `%ProgramFiles%\Tailscale`.

- It writes one line per call to `<run>\ts\state\calls.txt` (who called: haetty, or the script for the fake's own checks; its own path; its arguments) and answers from files in that folder: `status --json` from `backend` and `exit-node` (two peers: `far`, online, an exit-node option with Tailscale SSH; `old`, offline, last seen 2026-11-30); `ping -c 1 -- HOST` with a `pong from` line; `up`, `down`, `set --exit-node=NAME` by rewriting those files, or "Access denied: prefs write access denied" on stderr and exit 1 while `access-denied` exists.
- While `service-stopped` exists every call does what Tailscale's CLI does when the Windows service is stopped (v1.106.4: `cmd/tailscale/tailscale.go`, `cli/status.go`, `cli/diag.go`): "failed to connect to local tailscaled process; is the Tailscale service running?" on stderr, nothing on stdout, exit 1. Any other call: exit 2.

Without `-Window` (no window, no key, no daemon; about half a minute), in `tailscale.sh`'s order where it applies:

1. Finding the command, through `haetty ssh --list --json` with an empty SSH config, so every row is a tailscale device: the fake on PATH; not on PATH but in `<ProgramFiles>\Tailscale\tailscale.exe`; in neither (no row, no call); a relative PATH entry that leads to the fake from haetty's folder (skipped: no row, no call). The calls say which file ran.
2. The list over the fake's states: Running with and without an exit node, Stopped, NeedsLogin (the devices in all four, as text and JSON), and the service stopped (no device; the list is the SSH config's alone). The CLI prints no state line: the line for each state is the unit test `hosts::tests::the_state_line_from_the_command_in_each_state_and_with_its_service_stopped`.
3. The fake's own answers, called by the script (what the `-Window` half relies on): ping, down, up refused and allowed, `set --exit-node`, the service stopped, a call haetty never makes.
4. haetty called nothing but `status --json`, and no call outside status, ping, up, down, set --exit-node.

`-Window` adds, on a desktop of its own (quiet mode), `tailscale.sh`'s window part:

- the state line in the log; `u` arms `tailscale down` and nothing runs before Enter; Enter runs it in one new tab; the tab's end and status read again (Stopped); `x`, Down, Enter: `set --exit-node=far`; `p`: the ping's answer and its arguments;
- then Stopped: `u`, Enter with the fake refusing: the tab's end says "not done: its tab says why (no sudo on Windows; haetty elevates nothing)", the next change is shown as `tailscale up` (no sudo), Esc runs nothing;
- then OSC 7501: a tab whose program is `ssh` (a fake ssh.exe that sends the probe and DA1, records the answer it reads with its console in VT input mode, then reports `blocked`): with `program-status = on` the probe is answered before DA1 and the tab gets the `?` mark (the record's msg not in the log); off: DA1 only, no record.

A release haetty.exe without `hosts::without_console_window` (PW5 lane b, item E12) starts `tailscale.exe` with a console window of its own: the window half then sees a console window at each status read, which can take the foreground and stop the run. The windowless half refuses a haetty.exe of the Windows GUI subsystem (a release build) for that reason, whether or not it has that fix: give it the debug haetty.exe (a console program: its children share its console, which has no window here).

Isolation: `test-guard.ps1`'s run folder; a dev instance with a pipe of its own; `USERPROFILE`, `HOME`, `LOCALAPPDATA`, `APPDATA`, `ProgramFiles`, `ProgramW6432` and `ProgramFiles(x86)` in the run folder (the script asks a cmd.exe started with each call's environment what it got); PATH made of the run folder's bin and Windows' own folders; `HAETTY_SSH_CONFIG` an empty file of the run. Every haetty call is refused unless every `tailscale.exe` it could find (each PATH entry, a relative one taken from the call's folder, and ProgramFiles as that cmd.exe saw it, which must be the run folder's) lies in the run folder; a PATH with an entry in quotes is refused too. `-WithoutIsolation inherit|remove` is the refusal's own check: no fake is built, and the three ProgramFiles variables are not set by the script (inherit) or removed (remove); the script must stop with exit 3 before it calls haetty. Exit code: the number of failed checks (3: refused before running; with `-Window` also 77 and 2).

### `scripts/e2e/windows/tailnet.ps1`

Direct tailnet tabs and fallback to SSH on Windows (stage TS; counterpart of `scripts/e2e/tailnet.sh`). Runs on a quiet desktop (`HAETTY_E2E_QUIET=1`, `Start-Quiet`), sending no keyboard or pointer input to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\tailnet.ps1 -Exe C:\...\release\haetty.exe [-Out <frames dir>] [-GitRoot <Git for Windows>]
```

- Compiles a single C# helper into four run-folder binaries (`localapi.exe`, `relay.exe`, `bin\tailscale.exe`, `bin\ssh.exe`): `localapi.exe` serves `/localapi/v0/status` and `/localapi/v0/whois` (reading `$W\whois`) over a Windows named pipe passed via `HAETTY_TEST_LOCALAPI`; `relay.exe` forwards, drops (`down`) or silently holds (`freeze`) TCP traffic from `127.0.0.7` to `127.0.0.2`; `tailscale.exe` returns `lone`, `solo`, `tsbox` (`127.0.0.2`), `viaq` (`127.0.0.7`) and `idle` (`127.0.0.9`); `ssh.exe` records non-`-G` invocations in `$W\in\*.args` and forwards to the system or Git `ssh.exe`.
- The remote daemon runs inside a kill-on-close Win32 job (`sshd.ps1`'s `HaettyTestJob`) with `tailnet-listen = on`, `tailnet-allow = kramers` and `HAETTY_TEST_TAILNET_ADDRS=127.0.0.2`; when Git for Windows' `sshd.exe` is present, `tsbox` (`daemon = yes`, `shell = cmd`) and `idle` (no daemon) also point at `sshd.ps1`'s loopback `sshd.exe`.
- Checks: every check of `tailnet.sh` — `lone` direct tailnet connection, remote shell input and environment, no local session or `ssh` run, node name without IP or login name in the remote log, tailnet IP in `last.tsv`; `solo` refusal (`stranger`), no automatic retry, immediate retry on Enter and connection once allowed; `tsbox` refusal falling back to `haetty bridge` over `ssh` and `idle` falling back to a plain `ssh` tab without `bridge` (skipped when `sshd.exe` is absent); `viaq` relay drop while `ticker.cmd` keeps running, dropped keys never replayed after automatic reconnect to the same session, 45 s silent-connection loss (`freeze`) and reconnect; window restart (`-Restore`) reconnecting `viaq` and `lone` over the tailnet and reattaching existing remote sessions. Exit code: the number of failed checks.

### `scripts/e2e/windows/test-own.ps1`

Self-test of `own.ps1` with `cmd.exe` and `ping.exe`; no haetty, no window, no input. An older process whose row carries the parent number of a held one is refused. Copies of `cmd.exe` in two folders of the test root (`run`, `run2`) show that `Hold-Under` takes the first folder's programs only.

```text
pwsh -NoProfile -File scripts\e2e\windows\test-own.ps1
```

### `scripts/e2e/windows/test-idle.ps1`

Self-test of `idle.ps1`; no input is sent, no window opened.

```text
pwsh -NoProfile -File scripts\e2e\windows\test-idle.ps1
```

Exit code: the number of failed checks.

### `scripts/e2e/windows/test-quiet.ps1`

Self-test of `quiet.ps1`'s keys, with a small window of its own (no haetty) on the script's own desktop. That window is blocked for 0, 30, 100 and 300 ms at a time, four processes at once, about 40 s.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -NoProfile -File scripts\e2e\windows\test-quiet.ps1
```

- Each: 20 times `ctrl+shift+p` and `p` in turn, all with the modifiers they were sent with; no handle left open per key. Once: chords, named keys and text in the words of `SendKeys` arrive, four that cannot be sent are refused, and a window that does not take the key within the limit makes the call fail.
- Exit code: the number of failed parts.

### `scripts/e2e/windows/test-kit.ps1`

Self-test of `kit.ps1`; no haetty, no window, no input. The processes it ends are its own sleeping children. The refusals of the quiet mode run in children of the script, with an `HW` class that only counts what would have been sent. `lib.ps1`'s `Read-Process` and `Run-Haetty` are tried on hidden Windows PowerShell children: much text on both streams, a child that never ends, one that never reads its input, a pipe that outlives its child.

```text
pwsh -NoProfile -File scripts\e2e\windows\test-kit.ps1
```

Exit code: the number of failed checks.

### `scripts/e2e/windows/test-soak-verdict.ps1`

Runs the Windows soak verdict (`soak-verdict.ps1`) on the synthetic series in `scripts/e2e/soak-cases/windows` and compares each with `expect.txt`. Also checks that sessions are judged in the order they first appear in the series, as `soak-verdict.py` judges them.

### `scripts/e2e/windows/test-sshd.ps1`

Self-test of `sshd.ps1`. No window, no key.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\test-sshd.ps1 [-Exe <haetty.exe>] [-GitRoot <Git for Windows>]
```

- Checks: the listener starts and the probe passes (its lines are printed); `listener.pid`; a command's output and exit code and a Windows program's environment through Windows' own ssh.exe and Git's; a login with a terminal (`-tt`: tty, stty, the exit code) through both, and a Windows program in such a login while no process of the fixture shows a window (the windows of all processes are counted first: a desktop that lists none would let the check pass blind); a fixture whose login would give haetty a Claude Code folder outside it is refused; the second key and its passphrase; with `-Exe`, that haetty.exe in the remote side's bin folder is the `haetty` of a login, a dev instance with no daemon; the drop (the connection's sshd.exe ended by PID: ssh ends with 255, the listener stays, the next connection works); the listener stopped (a new connection is refused with 255, the one that was up stays) and started again on the same port; `Stop-TestSshd` (no process of the fixture left, nothing listening); a PowerShell that started a fixture and is ended without stopping it (the fixture's job ends the listener).
- Without Git for Windows' sshd.exe it says so and passes nothing. Exit code: the number of failed checks.

### `scripts/e2e/windows/newtab-program.ps1`

`new-tab-program` on Windows (Linux `newtab-program.sh`; record `docs/history/2026-12-20-windows-shell.md`). Needs an idle desktop (Ctrl+Shift+T is sent). Unverified: not run on Windows yet.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File newtab-program.ps1 -Exe C:\...\haetty.exe
```

- Dot-sources `lib.ps1` and `kit.ps1`. Reads `tabs\last.tsv` (program, arguments) and the tab's screen (`haetty status --screen`). Unset: the first tab and a new tab run `powershell.exe` with `-NoLogo` and show a `PS C:\` prompt. `new-tab-program = cmd.exe`: both run cmd.exe with cmd's prompt. A saved tab set keeps the two cmd tabs after the setting became PowerShell with `-NoProfile -NoLogo`, and the next new tab follows it with those arguments. A program that is not found: the default PowerShell tab opens and the log says why. A window started as `cmd.exe /k` keeps opening cmd.exe.

### `scripts/e2e/windows/profiles.ps1`

Shell profiles on Windows (Linux `profiles.sh`; record `docs/history/2026-12-21-windows-profiles.md`). Dot-sources `lib.ps1` and `kit.ps1`; needs an idle desktop (Ctrl+Shift+digit is sent). Unverified: not run on Windows yet.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File profiles.ps1 -Exe C:\...\haetty.exe
```

- It first works out what this PC should list (cmd always; Windows PowerShell, `pwsh`, Git Bash, MSYS2, Cygwin by their files; each WSL distribution from `wsl.exe -l -q` in a job with an 8 s limit, UTF-16 decoded, `docker-desktop*` dropped), prints it and the time `wsl.exe -l -q` took, then sends Ctrl+Shift+1, 2, … for each and reads `tabs\last.tsv` (program file name and arguments) to see that the new tab runs that shell; the time of all keys is printed; the next number opens nothing. Then: a written profile named in `profile-order` is Ctrl+Shift+1; `new-tab-program` naming a profile opens its program and arguments in the first tab; a hidden `cmd` leaves the numbering; a profile whose program is missing opens the default PowerShell and the log says why.
- The expected list is written independently of the build's finders on purpose, so a finder that misses a shell, or finds one twice, fails.

### `scripts/e2e/windows/title-save.ps1`

A title that shows the running command never reaches the disk (Linux `title-save.sh`; commit 3a34d1f).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File title-save.ps1 -Exe C:\...\haetty.exe
```

- A cmd tab (cmd itself puts "<title> - <command line>" into its title while a command runs) and a Windows PowerShell tab whose prompt functions set `$Host.UI.RawUI.WindowTitle` to the typed line each run `fakeclaude --api-key=sk-ant-NEW<n> "<a prompt>"` (a program of the run directory that only sleeps). The tab set "last" starts with a line an older version saved, named `fakeclaude --api-key=sk-ant-OLD0 "old prompt"`.
- Checked at the points of the Linux script: two tabs after the start and the old name gone from `last.tsv`; the window still shows each running command; no `sk-ant-NEW` string in the state folder (`tabs\last.tsv`, `closed.tsv`, `previous.tsv` and every other file there) or the GUI log; the running cmd tab closed into `closed.tsv` without its command line; after the window is stopped (the daemon stays) and started again, no `sk-ant-OLD0` and no `sk-ant-NEW` anywhere there. The tabs' `APPDATA` and `LOCALAPPDATA` are folders of the run directory.

### `scripts/e2e/windows/update.ps1`

The in-app update end to end (Linux `update.sh`, stage PU, DESIGN.md 2.4 and 3.17). Covers what Linux cannot: Schannel with the test CA (`HAETTY_UPDATE_TEST_ROOT`), the junction `current` (form a), the Start menu shortcut through `current`, and replacing the running haetty.exe (form b).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -File update.ps1 -From C:\...\update-test [-SetupOnly]
pwsh -File update.ps1 -Old C:\...\haetty-0.90.0.exe -New C:\...\haetty-0.90.1.exe -Server C:\...\fake_release_server.exe
     [-Ca C:\...\TEST-ONLY-ca.pem] [-SetupOnly]
```

- `-From` is the folder `tools\build.ps1 -UpdateTest` prints: `haetty-0.90.0.exe`, `haetty-0.90.1.exe` (`--features update-test` builds with `HAETTY_BUILD_VERSION` 0.90.0 / 0.90.1 and `HAETTY_BUILD_COMMIT` `aaaaaaaaaaaa0000000000000000000000000000` / `bbbbbbbbbbbb0000000000000000000000000000`, the same as `update.sh`) and `fake_release_server.exe`, the TEST-ONLY HTTPS release server (`crates\haetty-update\examples`), started with this run's folder `$W\srv` as its argument and stopped through its held process handle.
- `-Ca`: the test CA the client trusts (default: the checkout's `crates\haetty-update\tests\TEST-ONLY-ca.pem`).
- Form (a): 0.90.0 as a version folder and junction, then the panel's Download and install, Restart now, 0.90.1 runs with the tab back, Roll back, 0.90.0 again; a version that ends at once (0.90.2, compiled here with Windows PowerShell 5.1: it answers `--version` correctly and ends otherwise) is rolled back by the restart's watch.
- Form (a) also has four older versions (0.89.1 to 0.89.4, `haetty.exe` a copy of `cmd.exe`) put before 0.90.0. The first try to install runs while the script holds `current` itself open without sharing (`HaettyTestHold`), so the switch's first rename (`current` to `current.old.PID`) is refused: the panel says "not installed", `current` still starts 0.90.0 and nothing is left beside it. The other way, the old junction already aside and the new one refused, so that the old one is put back, is not seen here: only the unit tests of `haetty_update::layout` pass through it; the second try of the same window installs. 0.89.1 runs meanwhile: it is left whole, 0.89.2 goes, the newest two stay (`update-keep` 2), and 0.89.1 goes with the next install after it has ended.
- Form (b): a single haetty.exe replaced while it runs; `haetty.exe.old` stays through the next start (the watched one: what Roll back and the start guard go back to) and is gone at the start after it.
- The windows run without `HAETTY_INSTANCE` (the update needs the stable instance's rules) with every folder inside the run directory: own pipe, state, config, `LOCALAPPDATA` and `APPDATA`. The real install folder and Start menu are compared before and after.
- `-SetupOnly`: everything up to the first window (no key is sent, so it runs while the desktop is in use), to check the plumbing.
- The haetty window must stay in the foreground while it runs.
- Exit code: the number of failed checks; an error of the script counts as one. A run that did not reach its end (an error, or `Keys` leaving with `exit`) keeps its run folder, also when no check had failed, and its last TOTAL line says `stopped before its end`.
- The restarted window's PID is read from the log line "restart: ... started (pid N)", never by name. Every window this run started or took over, and every daemon the log names, is held through `Hold-Process` (verifying start time and a path inside this run's folder on the held handle) and stopped through that held handle at the end, whatever way the script ends (`Keys` of `lib.ps1` leaves with `exit` when the focus is lost or somebody types); only processes whose executable lies in this run's folder are stopped.
- After that, every process whose executable lies in this run's folder is looked for by path (`Hold-Under`). One that is still there is ended by its held handle and is a failed check all the same, with its number, start time, parent, and whether `gui.log` named it. A run without a failed check then removes its folder; a folder that cannot be removed is a failed check, and TOTAL counts both.
- The Start menu shortcut is made as `install-stable.ps1` makes it, in the run's own APPDATA, naming `current\haetty.exe`. `Run-Exe` reads a program's stdout through a pipe of its own (haetty.exe is a GUI-subsystem program); one still running after 120 s is ended and counts as a failed check.

### `scripts/e2e/windows/start-folder.ps1`

The first tab's folder on Windows (Linux `start-folder.sh`; record `docs/history/2026-12-24-windows-termfolder.md`).
Runs while the PC is in use: every window is on a desktop of its own, and no key or pointer input is sent.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File start-folder.ps1 -Exe C:\...\haetty.exe
```

- Builds `bin\launch.exe` (a console program) that starts haetty on the run's own desktop and waits for it. Started
  with `CREATE_NO_WINDOW` it has a console, as a terminal's shell does ("a terminal"); with `DETACHED_PROCESS` it has
  none, as Explorer ("a shortcut"). The first tab runs `cmd.exe /d /k cd > pwd-N.txt`, which writes its folder.
- Cases: `auto` from a terminal in a folder opens there; `auto` like a shortcut opens at home; `auto` from a terminal
  in System32 opens at home; `start-folder = home` in the file wins over a terminal start; `--start-folder launch`
  wins over a shortcut-like start; a restored tab opens in its own folder.
- Exit code: the number of failed checks; the run folder stays when there is one.

### `scripts/e2e/windows/startup-tabset.ps1`

A start that stops midway, and rows that cannot open (record `docs/history/2026-12-31-startup-tabset.md`; no Linux
counterpart yet). Runs while the PC is in use: every window is on a desktop of its own; its key chords (Alt+F4 to close a
window, the close chord for a tab) are posted to its own window there, and nothing goes to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File startup-tabset.ps1 -Exe C:\...\haetty.exe
```

- Seeds `last.tsv` with `-Rows` rows (24), each `cmd.exe /d /k rem tN` in the run's `work` folder; the last argument
  is the row's mark, which `Marks` reads back from a set's file (names are recomputed, arguments are not).
- The cut: starts the window, waits for the log line `opening tabs at a`, sleeps a delay and ends the window by its
  held handle. `status --json` then gives k, the sessions that start had opened. With k = 0 the delay doubles, with
  k = all rows it is cut to a third, up to `-Tries` (6) times, each from a fresh seed and a fresh daemon. No try with
  0 < k < all is a failed check ("not measured"), never a pass.
- Checks after the cut: `last.tsv` holds all rows. Then a second start, awaited from its own `opening tabs at a` line in
  the log until the count of running sessions is the same three times 1 s apart: that count is the number of rows; `previous.tsv` holds all rows; `last.tsv`
  holds all rows.
- The lost daemon: the same seed and wait, then the daemon named in the log line `daemon N listening on` is ended
  by its held handle after a delay; k is the count of `tab N = session` lines in the log, and the delay is adjusted
  as above. Checks: `last.tsv` holds all rows; `closed.tsv` holds none; the window is still there. The window is
  then ended and started again, with a new daemon: as many sessions as rows, and `last.tsv` holds all rows.
- The silent daemon: six rows; the daemon is halted (`NtSuspendProcess` on its held handle, always resumed) a delay
  after `opening tabs at a`, until every row has either a `tab N = session` line or a `tab set: "tN":` line. With
  some but not all open: `last.tsv` holds all rows and `closed.tsv` none while it is silent; after it goes on, the
  log line `this window's start has ended` comes, `last.tsv` holds the rows that opened and `closed.tsv` the
  others, every row in exactly one. The count of running sessions after that is printed, not checked.
- Rows that cannot open: a fresh seed of four rows, the second with a folder that does not exist and the third with
  a program that does not exist: two sessions run and `last.tsv` holds the other two rows; `closed.tsv` holds the
  two, the earlier row on top; the log says that 2 tabs did not open and 2 were kept.
- Closed tabs that cannot be written: the same four rows with a folder in the place of `closed.tsv`. `last.tsv`
  keeps all four rows; with the folder removed the log line that the start has ended comes within 30 s and the two
  files are as in the case before. Once more, but after the window's second try (two `row(s) not written` lines)
  the folder is removed and the window is closed at once with Alt+F4, posted to it on its own desktop: the two
  files are as in the case before. A window that did not close is "not measured". A third time, with the folder
  removed after the second try and the window's tabs closed one by one (the close chord, posted to the window)
  until the window ends: `last.tsv` holds none of the four rows and `closed.tsv` holds the two that did not open;
  the start after it runs one session and `last.tsv` still holds none of the four.
- A first session list that does not come: six rows are started and the window is ended, so the daemon runs six
  detached sessions; the next window's daemon is halted when the log shows its `(gui) connected as` line and
  resumed when the window has logged `the daemon gave no list of its sessions` (or after 8 s). Checks: that line
  once, six running sessions, all six shown by the window (`attached`), `last.tsv` whole. Up to three tries; a
  daemon that was never silent at that moment is "not measured".
- A start without a session list: the same, but the daemon stays halted until the line is in the log twice and the
  window has ended (45 s at most). Checks: the window ended, `last.tsv` whole, the window's row in
  `last\windows.tsv` (found by its pid) with closing time 0 and the ended mark; then the next start shows six
  sessions, six run, `last.tsv` whole.
- Exit code: the number of failed checks; the run folder stays when there is one.

### `scripts/e2e/windows/firehose.ps1`

CLI responsiveness (`status --json`) under sustained stdout flood (Linux `firehose.sh`, which counts nothing; all 7
checks here are additions). Runs while the PC is in use: the window starts on a desktop of its own (`Start-Quiet`), and
no key or pointer input is sent.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File firehose.ps1 -Exe C:\...\haetty.exe
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running so the window, daemon, and flood
  helper all run from `$W\bin\` and are covered by handle-based teardown and the leftover check (`.Handle` opened
  before checking `HasExited`, `StartTime`, path, or `ParentProcessId`; terminated exclusively via `Process.Kill()`;
  known limit: a child whose daemon exited on its own before capture is neither stopped nor counted); removes any stale
  `go`, `started`, `stop`, and `stats` files before launch.
- Builds `bin\flood.exe` (a console helper with a 120 s max lifetime cap) that waits for `$W\go`, writes 4608-byte
  batches of `"firehose line with some text in it"` in a tight loop (watching `$W\stop` on a background thread so file
  checks never pace stdout), writes `$W\started` only after flushing the first 64 KB, and writes `$W\stats` on stop.
  Because the script waits for the first 64 KB of flow before sleeping 1 s (proving output is already flowing), it uses
  a 1 s warm-up rather than `firehose.sh`'s 3 s.
- Measures 20 `status --json` calls (100 ms apart) while idle and 20 calls during the flood; the latency numbers (`avg`
  and `max` milliseconds) are printed and not judged against a numeric bound (only 20/20 successful running-session
  responses are asserted). Also verifies the window stays up, total written flood output reaches at least 1 MB (a floor
  intended to catch a stalled flood rather than a slow trickle, reported in MB/s), and zero run processes remain at the
  end. No active-desktop focus check is asserted because the quiet-desktop window cannot take focus on the desktop in
  use.

### `scripts/e2e/windows/update-timing.ps1`

Startup and frame-draw timing with the background update check off versus hanging against a local listener that never
answers (Linux `update-timing.sh`, which counts nothing; all 9 checks here are additions). Runs on a quiet desktop
(`Start-Quiet`) with no keyboard or pointer input.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -File update-timing.ps1 -Exe C:\...\haetty-0.90.0.exe [-Ca C:\...\TEST-ONLY-ca.pem] [-Runs 5]
pwsh -File update-timing.ps1 -From C:\...\update-test
```

- Needs a `--features update-test` build (`tools\build.ps1 -UpdateTest` or `-Exe`); if neither `-Exe` nor `-From`
  points to a file, exits 0 with a `SKIP` line (as `update-timing.sh` does).
- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running so layout write probes never touch
  the caller's folder and `Stop-All` sweeps every process of the run.
- Unsets `HAETTY_INSTANCE` and proxy variables (`HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY`) so the update
  check runs, redirecting `LOCALAPPDATA`, `APPDATA`, state, config and socket into the run folder, and verifies zero
  leftover processes plus unchanged real install folder and Start menu shortcut at the end.
- Starts a local C# loopback listener (listening on both `127.0.0.1` and `::1`) that accepts and holds connections
  without replying while recording the held connection count, plus a C# ticker helper in the tab (instead of typing a
  line as Linux does) to trigger ~15 redraw frames without sending keys. Only the window, daemon and ticker are stopped
  between starts so the listener stays alive across all runs.
- Metric differences from `update-timing.sh`: `start ms` measures process spawn to the first `frame drawn in N us`
  trace log line (Linux uses `xdotool search --onlyvisible`), and `draw p95` over ~15 ticker frames is the slowest
  single frame in run 1. The script checks that `hanging` accepted and held at least one connection per run with zero
  `update check: failed` lines and compares the `hanging` start median directly against `off`. No active-desktop focus
  check is asserted because the quiet-desktop window cannot take focus on the desktop in use.

### `scripts/e2e/windows/regression.ps1`

Core terminal, tab, tab-set, crash-reattach, and late-joiner regression checks on Windows (the portable subset of
Linux `regression.sh` not already covered by other Windows twins). Runs while the PC is in use on a quiet desktop
(`Start-Quiet` and `Quiet-Chord`/`Quiet-Type` from `quiet.ps1`); no key or pointer input is sent to the desktop in use,
and the clipboard is never read or written.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File regression.ps1 -Exe C:\...\haetty.exe
```

- Requires `haetty-headless.exe` beside `-Exe`, copies both into `$W\bin\` before running, holds
  `[Diagnostics.Process]` handles (`$script:OwnedByPid`, opening `.Handle` before checking `HasExited`, `StartTime`,
  path, or `ParentProcessId`) for every owned GUI, daemon, headless, and live child process captured before teardown
  (disposed only after the final leftover check), and terminates exclusively through `Process.Kill()`. Known limit: a
  tab child whose daemon exited on its own before capture is neither stopped nor counted.
- Checks: raw key encoding through a C# VT probe (`a`, `Z`, `Shift+Return` kitty `\e[13;2u`, focus-in `\e[I` received
  naturally on the quiet desktop without calling any focus API, matched strictly against the probe's `GOT ` lines so
  the screen header path cannot satisfy them); tab input routing (`x2` to tab 2, `alt+1` `y1` to tab 1), first
  `ctrl+shift+w` warns only / second closes, palette `new`, config `keybind = ctrl+shift+n=new_tab`, palette `Close tab`
  first Enter warns / second closes; `last.tsv` 2 rows, restart with restore (+1 requested = 3 sessions) writing
  `previous.tsv`, `--restore-tabs false` opening 1; fake `claude.exe` with `statusline` conversation IDs (`aaaa-1111`,
  `bbbb-2222`) across GUI kill + reattach (verifying each killed GUI exited, 0 starts, 0 `--resume`,
  `reattaching session` log), explicit-program reattach (2 + 1 new), GUI + daemon kill resume (`1xaaaa-1111
  1xbbbb-2222`), and adopting a killed second GUI's orphan via palette `Attach detached sessions`; late combining mark
  (`cafe` + U+0301) and VS16 (U+2764 + U+FE0F) split across timed writes under `haetty-headless.exe` and byte-identical
  `HAETTY_DUMP_FRAME` GUI frames (split vs whole); zero leftover processes. Writes `sidebar = hide` in config so the
  narrow 80x20 grid stays uncluttered.
- Skipped (logged as `INFO`): `ctrl+shift+v` and `osc52` (shared Windows clipboard), mouse wheel report `\e[<64;`
  (not covered on Windows yet; `select.ps1` has no wheel and `settings.ps1` scrolls only the settings panel), window
  resize (covered by `windows.ps1` and `panes.ps1` on branch `windows/2026-12-27-e2e-twins-keys`), real-Claude `ctrl+c`
  (covered by `real-runs.ps1`), `ibus` Hangul IME (Linux; not covered on Windows yet), and
  `WM_CLASS`/`_NET_WM_ICON`/`install-desktop` (X11/XDG).

### `scripts/e2e/windows/windows.ps1`

Multi-window lifecycle, geometry, and session restore on Windows (Linux `windows.sh`, stage MW1). Runs while the PC is
in use on a quiet desktop (`Start-Quiet` and `Quiet-Chord`/`Quiet-Type` from `quiet.ps1`); no key or pointer input is
sent to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File windows.ps1 -Exe C:\...\haetty.exe
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running so every GUI window, daemon, and
  headless process is uniquely scoped to this run; process checks fail closed on unreadable processes, open `.Handle`
  before verifying `HasExited`, `StartTime`, executable path under `$W\` (or `$Exe`), or re-reading `ParentProcessId`,
  and hold `[Diagnostics.Process]` handles for every owned GUI, daemon, and live child process captured before teardown
  (disposed only after the final leftover check) so PID reuse cannot affect any other process. Known limit: a tab child
  whose daemon exited on its own before capture is neither stopped nor counted.
- Covers all ten sections of `windows.sh` in order: (1) Move tab to new window, `w1.tsv`/`w2.tsv`/`windows.tsv`/
  `last.tsv` mirror, (1a) GUIs killed with daemon alive, (1b) GUIs and daemon stopped (verifying a new daemon PID);
  (2) `HAETTY_ATTACH` shared session and `WM_CLOSE` per-window vs last-window close; (3) saved on missing monitor
  `HDMI-9` clamped inside the real monitor and monitor name matched against `GetMonitorInfoW`; (4) moved and resized
  window saved and restored to position and inner size; (5) working set and private bytes across three windows (`w3`);
  (6) saved at a different scale restored in cells (`100x30`, width < 3000 px); (7) old MV1 `last.tsv` with `#layout`
  split restored; (8) second start joins as `w2` without rotating `previous.tsv`; (9) two windows closed within 1 s
  reopen together while a 6 s gap reopens only `w1` and puts `w2`'s tab in `closed.tsv`; (10) maximized state
  (`ShowWindow` / `IsZoomed`) saved and restored across `WM_CLOSE`. No active-desktop focus check is asserted because
  the quiet-desktop window cannot take focus on the desktop in use.
- Three unchecked waits in Linux `windows.sh` are tightened here (left untouched in `windows.sh`): verifying the daemon
  exited and restarted with a new PID in (1b), verifying `$S2` is non-empty before `(2)` close checks, and verifying
  both windows exited before `(9)` reopen checks.

### `scripts/e2e/windows/panel.ps1`

The sidebar panel (Linux `panel.sh`; stage LY2), on the script's own desktop (`quiet.ps1`).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File panel.ps1 -Exe C:\...\haetty.exe
```

- `haetty-headless.exe` must be beside haetty.exe. `claude` typed in the cmd tab is `kit.ps1`'s fake; the script itself writes the `TodoWrite` lines to the transcript and sends the hooks and the status line.
- The checks are `panel.sh`'s: reads only on events, zero resize lines, the state file's fold and view, the workflow graph, the Diagram view's file, `sidebar-panel = off`. What the panel draws is not checked; the frames are for the eye: `shell`, `claude`, `todo-1`, `todo-2`, `graph`, `diagram`, `off` (`.ppm`, run folder).

### `scripts/e2e/windows/panes.ps1`

Pane splits, focus routing, folding, sidebar undock, attention routing, and pane layout restore on Windows (Linux
`panes.sh`, stage MV1). Runs while the PC is in use on a quiet desktop (`Start-Quiet` and `Quiet-Chord`/`Quiet-Keys`/
`Quiet-Type` from `quiet.ps1`); no key or pointer input is sent to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File panes.ps1 -Exe C:\...\haetty.exe
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running, holds `[Diagnostics.Process]`
  handles (`$script:OwnedByPid`, opening `.Handle` before checking `HasExited`, `StartTime`, path, or `ParentProcessId`)
  for every owned GUI, daemon, and live child process captured before teardown so PID reuse cannot affect any other
  process, and verifies zero owned processes and no live daemon remain at the end. Known limit: a tab child whose daemon
  exited on its own before capture is neither stopped nor counted.
- Covers sections (1), (2), and (4)–(10) of `panes.sh` plus cold restore cases (A) (unfolded side-by-side split with
  four tabs, three left and one right, verifying shared left grid, tab-row row count, rewritten `#layout` and pane
  column, and 0 resize lines), (E) (`Some(Rows)` split restore with 0 resize lines), and (F) (folded `Some(Cols)` split
  restore at 140 columns with 0 resize lines) carried over from `windows/2026-12-25-mv1`'s `db4d9433` (up to 65 checks
  including the leftover check; the docked-sidebar undock check runs only when the sidebar docks at 175 columns on the
  build): right/down splits, pane tab-row resize counts, input isolation, moving tabs across panes, closing panes,
  narrow-window folding and widening without resizing hidden panes, Claude Code permission prompt (`Ask`) in an
  unfocused pane staying silent until focused, 10 s two-pane idle CPU < 3 %, `#layout` and 12th-column restore in
  `last.tsv` (verifying the first window exited after hard `Process.Kill()` where Linux `panes.sh` sends `SIGTERM`),
  docked sidebar undocking on split at 175 columns, and cold side-by-side/rows/folded restores.
- Check (10) and cases (A)/(E)/(F) (zero resize lines on restore) require `30f18519` ("gui: on Windows the first tabs
  open after the window's first frame", on `windows/2026-12-27-git-r`); they fail on `origin/main` (`6ac00514` /
  `efac9f67`) without that commit.
- Not ported: section (3) pointer click focus checks (skipped with an `INFO` line in quiet mode) and the frame PNG
  dumps.

### `scripts/e2e/windows/panel-prog.ps1`

The program view of the panel (Linux `panel-prog.sh`; stage LY5) through ConPTY, on the script's own desktop (`quiet.ps1`).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File panel-prog.ps1 -Exe C:\...\haetty.exe
```

- The program is a console program compiled in the run folder. It writes its folder and the names in its environment to a file (Windows has no `/proc`), then draws, sleeping 1/30 s after each frame. Windows' default timer makes that about 21 frames a second, not 30: the 64 or 65 panel events in 3 s are that. The window is started with the child markers set and one mark of the script's own; the program must have that mark and none of the others.
- Every end is seen on the process itself (a handle opened when the log names its PID).
- Minimising stands in for `xterm` covering the window: Windows reports no covered window (`design/25` §25.5.6). The first window logs at `trace`, and the script counts the `panel event handled` lines, one for each frame the panel takes from the program: none may come while the window is minimised (its size on the quiet desktop is then 0), and they must go on after it. The frame file would not show this: the renderer writes none for a window without a size, whatever the panel does.
- The checks that nothing starts by itself wait until the window has read its repository state, then a fixed 3 s.
- The last `INFO` line counts the processes of the run folder that were still there after the window and the daemon had ended and that the script had to stop: 0 when every program ended with its panel.
- Windows has no SIGTERM: a program that holds the console's close event must be gone within 15 s. It was after about 5 s, where Linux ends it after 2 s.
- Not checked: a program ended before its first output outlives its panel on Windows (the hang-up is the only end there: `Target::signal` does nothing). On main `5b0ea439` that happened to all three programs the log ended with `0 snapshots taken`, and to none ended later. The checks above end a program at least a second after its start.
- Frames in the run folder: `asking.ppm`, `running.ppm`.

### `scripts/e2e/windows/settings-look.ps1`

Captures the 13 keyboard-driven settings-panel, status-row, narrow-layout, and theme PNG dumps from `HAETTY_DUMP_FRAME`
on Windows (of the 14 in Linux `settings-look.sh`). Runs while the PC is in use on a quiet desktop (`Start-Quiet`,
`Quiet-Chord`, and `Quiet-Keys` from `quiet.ps1`); no pointer input is sent and the desktop in use is untouched.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; $env:HAETTY_KEEP_RUN = "1"
pwsh -File settings-look.ps1 -Exe C:\...\haetty.exe
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running, passes `--observe-new-tabs true`
  so `haetty screen` can confirm each tab rendered before dumping, writes `ps-*.png` into `$W\out` by default (kept
  after a passing run when `HAETTY_KEEP_RUN=1` or when `HAETTY_RUN` was pre-created; an explicit `-Out` is checked with
  `Assert-HaettyPath`, which requires a path inside `$env:HAETTY_RUN`), locates `"Claude Code session id"` by name in
  `last.tsv`'s `Columns:` header line, reads CLI stdout asynchronously before bounded `WaitForExit`, holds
  `[Diagnostics.Process]` handles (`$script:OwnedByPid`, opening `.Handle` before checking `HasExited`, `StartTime`,
  path, or `ParentProcessId`) for every owned window, daemon, and child process across all six window launches, and ends
  with `exit (Get-HaettyFailed)`.
- Verifies and dumps 13 multi-colour PNGs: `ps-1-claude-gear-no-status-yet.png`, `ps-2-claude-gear-with-status.png`
  (checking `statusline` reached `last.tsv` and changed the frame), `ps-3-panel-{appearance,font,window,terminal,claude-code,advanced}.png`
  (checking `settings: opened` and `settings: closed` in `gui.log` and that each `Tab` press changed the rendered frame
  from the preceding frame), `ps-4-shell-pointer-away.png`, `ps-6-panel-narrow.png` (`46x14`, narrower than the `80x14`
  dump, also checking `settings: closed`), and `ps-7-theme-{ibm-5153-cga,ibm-5153-cga-black,haetty-classic}.png` (all
  three pairwise distinct, each checking `settings: closed`).
- Skipped (`INFO`): `ps-5-shell-pointer-at-corner.png`, because by code reading of Win32 and `winit` (not measured by
  this script) `TrackMouseEvent` posts `WM_MOUSELEAVE` when the real cursor is outside a quiet-desktop window, which
  triggers `CursorLeft` -> `gear_away(true)` and clears the hover gear before the frame dump.

### `scripts/e2e/windows/held.ps1`

MCP-created held tasks and `mcp-task-start = at-once` on Windows (Linux `held.sh`). Runs while the PC is in use on a
quiet desktop (`Start-Quiet` and `Quiet-Chord` from `quiet.ps1`); no pointer input is sent to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File held.ps1 -Exe C:\...\haetty.exe
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` (`-ErrorAction Stop`), holds
  `[Diagnostics.Process]` handles (`$script:OwnedByPid`, opening `.Handle` before checking `HasExited`, `StartTime`,
  path, or re-reading `ParentProcessId`) for every owned GUI, MCP CLI, daemon, and live child process captured before
  teardown, terminates exclusively through `Process.Kill()`, and verifies zero owned processes and no live daemon remain
  at the end. Known limit: a child whose daemon exited on its own before capture is neither stopped nor counted.
- Covers all 14 checks of `held.sh` plus the leftover check (15 checks total): `haetty mcp --tasks bot` `task_new`
  creates a `held` session with `by=bot`, no `claude` started, 1 tab; activating the held sidebar row opens a 2nd tab,
  starts fake `claude.exe` in the task worktree, and turns the session `running`; `mcp-task-start = at-once` starts a
  plain worker without user action; a missing worker binary removes the failed session while keeping window and daemon
  alive; `at-once` is ignored for `--dangerously-skip-permissions`; the fourth open task is refused (`at most 3`).
- Quiet-mode difference from `held.sh`: Linux clicks the held sidebar row at `(1100, 65)`; the Windows twin activates
  the same `sidebar_act(Hit::Worker)` path via keyboard `Ctrl+Shift+E`, `Down`, `Enter` so no pointer input is needed.
  The two PNG frame dumps are omitted.

### `scripts/e2e/windows/remote-install.ps1`

Headless Windows twin of `scripts/e2e/remote-install.sh` (installs the Linux release onto a fake remote host via
`haetty remote install`; no window, no key or pointer input, no clipboard, no contact with the real `~/.ssh` or
installed haetty).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File remote-install.ps1 -From C:\...\update-test
```

- Requires a `--features update-test` build (`-From <tools\build.ps1 -UpdateTest folder>`, or both `-Exe` pointing to
  the `0.90.1` / commit `bbbbbbbbbbbb` binary and `-Server` pointing to `fake_release_server.exe`) and Git for Windows
  `sshd.exe` + `tar.exe`; exits 0 with `SKIP` when any prerequisite is missing.
- Copies `-Exe` and `-Server` into `$W\tool\` (`-ErrorAction Stop`), starts an isolated loopback `sshd` through
  `sshd.ps1` (`HAETTY_SSH_CONFIG`, `IdentitiesOnly yes`, `IdentityAgent none`, forced remote `PATH` with fake `uname`,
  `getconf`, and `ldd`), builds a minimal ELF64 payload requiring `GLIBC_2.34` into `haetty-0.90.1-x86_64-linux.tar.gz`,
  wraps the real `ssh.exe` with a compiled `$W\bin\ssh.exe` shim that records every argument list in `$W\in\*.args`,
  holds `fake_release_server.exe` by its `.Handle` and stops it with `Process.Kill()` (zero `Stop-Process` calls), and
  verifies zero leftover processes.
- Covers 24 of the 27 checks of `remote-install.sh` plus the zero-visible-window check (`Get-TestSshdWindows`) and
  leftover check (26 checks): loopback `sshd`, glibc and plan text, folder copy, per-file sha256 match, `INSTALLED`
  fields, no `.part` leftover, no ssh command in output, no forwarding, no ssh option of haetty's own but `BatchMode` and `ConnectTimeout`, existing folder left alone
  with `is there already and stays` / `--activate` hint, plain file at `~/.local/bin/haetty` left alone, `--activate`
  replacing `~/.local/bin/haetty` (output `now points at` and release sha256 verified), `aarch64` / Windows / old
  glibc / musl refusals, EOF / letter / space cancellation, refusal before any `ssh` when `daemon = yes` is absent
  (using `unknown-host.invalid`), wrong commit and tampered manifest refusals, untouched remote daemon pipe
  (`[IO.Directory]::GetFiles('\\.\pipe\')`) and state folder, clean `~/.local`, and zero visible windows from the
  `sshd` job.
- Skips 3 checks with `INFO` lines on Windows: POSIX `chmod 555` / executable mode bits on NTFS (check 6), and the
  two `readlink` symlink checks on `~/.local/bin/haetty` (checks 8 and 12; MSYS `ln -s` copies without symlink
  privilege, and the script prints the first-install link state as `INFO`).

### `scripts/e2e/windows/remote-install-lib.ps1`

What `remote-install.ps1` and `remote-install-win.ps1` share (dot-sourced after `lib.ps1` and `sshd.ps1`): `Write-Lf`,
`Run-Tool` (a program with its input and no console window; past its time limit it is
ended with everything it started), `Clear-ReadOnlyTree`, `Remove-TreeSafe`,
`New-SshShim` (the compiled `ssh.exe` that records each argument list and passes it to the real one; with
`HAETTY_TEST_SSH_FLIP=FILE` it changes the first byte of that file on its way), `Start-ReleaseServer` and
`Stop-ReleaseServer` (by handle), and `Get-RunProcesses` (what still runs from the run folder or names it in its command
line; both scripts look at their end).

### `scripts/e2e/windows/remote-install-win.ps1`

`haetty remote install HOST [--activate]` from Windows to a Windows host (design/14 §14.15). Where the Linux
`remote-install-win.sh` plays each step in Python, this one runs haetty's own PowerShell steps: Git's `sshd.exe` from
`sshd.ps1` on 127.0.0.1, with keys made for the run, hands each command line to the real `cmd.exe` or
`powershell.exe`. No device, no password, nothing of the person's `~/.ssh` or agent.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; $env:HAETTY_E2E_QUIET = "1"
pwsh -File remote-install-win.ps1 -From C:\...\update-test
```

- It needs the same `--features update-test` build as `remote-install.ps1` (`SKIP` and exit 0 without it or without Git's
  `sshd.exe`) and copies it into the run folder. It refuses (exit 2) without `HAETTY_E2E_QUIET=1` or on the desktop
  `Default`: start it on a desktop of its own.
- **Guard on the folder.** The steps write under the host's `%LOCALAPPDATA%\Programs\haetty`, and the host is this PC.
  Before haetty runs against a host for the first time, the script asks that host for its `LOCALAPPDATA` and stops
  unless it is the run folder's. Its own check: a host that names another folder is refused, haetty is not started and
  that folder stays empty; if this check fails, nothing more is run. The names and times (two levels, no contents) of
  the installed haetty's folder are compared before and after.
- Hosts: `w-c` (cmd), `w-k` (cmd at code page 949), `w-p` (powershell), `w-a` (answers ARM64), `w-b` (the wrong folder),
  `w-n` (`daemon = no`), `w-x` and `w-y` (`shell = posix` on a cmd host).
- Checks (32): the guard; refusals before any ssh and before the plan; a letter or end of input instead of Enter; the
  files by sha256 and read-only, `INSTALLED`, `current`; the order and the form of the commands; a second run; a file
  changed on the way; another version's `current` kept, moved by `--activate`, kept while another program holds it; a
  stale `current.new.<pid>`; a real folder named `current`; a file held during the copy; the powershell login; code page
  949 and a readable Korean error (on a Windows in another language only that nothing is garbled); `shell = posix` on a
  cmd host (exit 1, the setting named); a call past its time limit leaves no program; no remote daemon; nothing else under `LOCALAPPDATA`; no window on its desktop,
  looked at every 25 ms; no process left.
- It does not show: Windows' own OpenSSH server (`docs/person-checks.md` 53), a host without `LOCALAPPDATA` (the guard does
  not let one through; the Linux e2e has it), an administrator account, or an old build of Windows.

### `scripts/e2e/windows/keypad.ps1`

Numeric keypad key encoding across Num Lock off/on and normal/DECKPAM (`ESC =`) modes on Windows (Linux `keypad.sh`).
Runs while the PC is in use on a quiet desktop (`Start-Quiet`, `Quiet-Type`, and a per-thread quiet-desktop numpad
poster); never toggles global hardware Num Lock and sends no input to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File keypad.ps1 -Exe C:\...\haetty.exe
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` (`-ErrorAction Stop`), holds
  `[Diagnostics.Process]` handles (`$script:OwnedByPid`, opening `.Handle` before checking `HasExited`, `StartTime`,
  path, or re-reading `ParentProcessId`) for every owned GUI, daemon, and live child process captured before teardown,
  terminates exclusively through `Process.Kill()`, and verifies zero owned processes and no live daemon remain at the
  end. Known limit: a child whose daemon exited on its own before capture is neither stopped nor counted.
- Covers all 46 checks of `keypad.sh` plus a read-only `GetKeyState` check for host Num Lock and Caps Lock and the
  leftover check (48 checks total): compiled C# `keypad-prog.exe` in raw VT input mode
  (`ENABLE_VIRTUAL_TERMINAL_INPUT`) records exact bytes for all 11 numpad keys across `numlock-off normal`,
  `numlock-on normal`, `numlock-on DECKPAM`, and `numlock-off DECKPAM` (requiring the closing `z` sentinel on every key
  so no check can pass on silence).
- Six more rows, "taken by the IME", have no Linux twin (54 checks total). They post a key-down whose virtual key is
  `VK_PROCESSKEY` (what Windows gives a window for a key its IME took) with the scan code of Backspace, Enter, Tab,
  Escape and a letter, and want nothing at the program; a plain Backspace (`VK_BACK`) before them wants `7f`, so the
  scan code and the poster are shown to work. On a build without the fix (`5b0ea439`) the Backspace, Enter, Tab and
  Escape rows fail with `7f`, `0d`, `09` and `1b`. No IME runs here: a posted message does not pass through one, so
  what the Microsoft Korean IME really sends stays a check on the desktop in use.
- ConPTY measurement (`HAETTY_LOG=debug` on `4b5431c`, comparing `haetty_core::engine` output in `gui.log` beside
  `keys.bin`): `KP_Down` logged `-> [1b 5b 42]` and `KP_Begin` logged `-> [1b 5b 45]` both before and after `ESC =`,
  and `keypad-prog.exe` received the exact same bytes `[1b 5b 42]` and `[1b 5b 45]` through ConPTY without rewriting
  (for `numlock-on` `KP_2` and `KP_5`, `haetty::app` logged `key <text> Press chars=1` with text redacted and
  `keys.bin` received `[32]` and `[35]` both before and after `ESC =`). `haetty_vt` does not log `app_keypad` changes,
  so the 22 post-`ESC =` checks verify byte-for-byte delivery through ConPTY with `keypad-prog.exe`'s own `ESC =`
  active rather than proving `app_keypad` toggled inside `haetty_vt`.
- Windows vs Linux difference on `KP_Begin` (numpad 5 with Num Lock off): `keypad.ps1` expects `ESC [ E`
  (`1b 5b 45`) in both normal and DECKPAM modes, whereas Linux `keypad.sh` expects nothing. `input.rs` intentionally
  maps `(KeyCode::Numpad5, NamedKey::Clear)` to `Key::NumpadBegin` (`encode.rs` sends `ESC [ E`, or `ESC O E` in
  application cursor mode); on Windows `winit` delivers `NamedKey::Clear` for `VK_CLEAR`, while on Linux `winit`
  delivers `KP_Begin` without `NamedKey::Clear`.
- Quiet-mode caveat: `QuietKeypad.SendNumpad` posts `WM_KEYDOWN`/`WM_KEYUP` with non-extended numpad scan codes
  (`0x47..0x53`), the corresponding `VK_NUMPAD*` / `VK_DOWN..VK_CLEAR`, and per-thread `SetKeyboardState(VK_NUMLOCK)`
  on the quiet window's attached input queue (zeroed in `finally`). The `GetKeyState` check runs on a console thread
  without a message loop, so it reads that thread's snapshot rather than polling hardware lock toggles; what ensures
  host Num Lock and Caps Lock stay unchanged is that `keypad.ps1` never posts `VK_NUMLOCK` or `VK_CAPITAL` and never
  calls `SendInput` or `keybd_event`. This verifies `winit` + `input::keypad_navigation` + ConPTY without altering
  hardware Num Lock; Windows' own keyboard-driver translation of hardware Num Lock stays a desktop-in-use check.

### `scripts/e2e/windows/look.ps1`

Tab-switch geometry invariance and `HAETTY_DUMP_FRAME` PNG frame capture with a restored Claude Code tab and statusline
update on Windows (Linux `look.sh`). Runs while the PC is in use on a quiet desktop (`Start-Quiet` and `Quiet-Chord`
from `quiet.ps1`); no key or pointer input is sent to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; $env:HAETTY_KEEP_RUN = "1"
pwsh -File look.ps1 -Exe C:\...\haetty.exe [-Tag win] [-Mode quiet|x11|nokeys]
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running, sanitizes `-Tag` for both the
  run folder and PNG filenames, writes PNGs into `$W\out` by default (kept after a passing run when
  `HAETTY_KEEP_RUN=1` or when `HAETTY_RUN` was pre-created by the caller; an explicit `-Out` is checked with
  `Assert-HaettyPath`, which requires a path inside `$env:HAETTY_RUN`), holds `[Diagnostics.Process]` handles
  (`$script:OwnedByPid`, opening `.Handle` before checking `HasExited`, `StartTime`, path, or `ParentProcessId`) for
  every owned GUI, daemon, and live child process captured before teardown, and verifies zero owned processes and no
  live daemon remain at the end.
- Seeds `state\tabs\last.tsv` with a fake `Claude Code` tab (`fb\claude.exe`) and opens a `70x12` window with a second
  shell-prompt tab (`bin\look-shell.exe`). The shell's session must be `70x11` and Claude's `70x10`: with two tabs the
  tab bar takes one of the window's 12 rows, and a Claude Code tab gives one more to its status line. Converts
  `HAETTY_DUMP_FRAME` (`f.ppm`) to PNG (`shell-tab`, `claude-tab-no-status-yet`, `claude-tab-with-status`,
  `shell-tab-after-switching`), pipes `statusline` JSON for the Claude session and checks session `s1` reaches
  `last.tsv` (in the column its header line calls `Claude Code session id`), and switches `Alt+1` / `Alt+2` twenty
  times (plus the closing `Alt+1`) asserting `gui.log` is non-empty, `action goto_tab:` grew by 21, the dumped tab
  frames changed across switches, and session grid sizes and `resize` log count stayed unchanged. With `-Mode nokeys`,
  dumps `start` and `claude-tab-with-status` without sending keys.

### `scripts/e2e/windows/dump-sample.ps1`

Renders the Hangul, CJK, box-drawing, symbol, and emoji font-sample window at `--font-size` (`40x6`) and writes `1x` and
`3x` PNG dumps from `HAETTY_DUMP_FRAME` on Windows (Linux `dump-sample.sh`). Runs while the PC is in use on a quiet
desktop (`Start-Quiet` from `quiet.ps1`); no key or pointer input is sent.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; $env:HAETTY_KEEP_RUN = "1"
pwsh -File dump-sample.ps1 -Exe C:\...\haetty.exe [-Pt 12]
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running, writes `$W\out\sample.png`,
  `$W\out\sample-x3.png`, and `$W\out\sample.log` by default (kept after a passing run when `HAETTY_KEEP_RUN=1` or when
  `HAETTY_RUN` was pre-created by the caller; an explicit `-Out` is checked with `Assert-HaettyPath`, which requires a
  path inside `$env:HAETTY_RUN`), holds `[Diagnostics.Process]` handles (`$script:OwnedByPid`, opening `.Handle` before
  checking `HasExited`, `StartTime`, path, or `ParentProcessId`) for every owned GUI, daemon, and live child process
  captured before teardown, and verifies zero owned processes and no live daemon remain at the end (stopping the dev
  daemon as well as the window, where `dump-sample.sh` only reaps the window).
- Waits until all three sample lines (`한글 입력 테스트 ok`, `A한B 水一。，「」ㄱㅏ 뷁`, and `─│┌┐`, `⏸`, `⚠`, `✔`, `😀`, read
  from `haetty screen` in UTF-8) reach the session screen and each of the top three text-row pixel bands
  (`[origin_y + r*cell_h, origin_y + (r+1)*cell_h)` in the `P6` `HAETTY_DUMP_FRAME` PPM, with no title row on a
  one-tab native-decorations Windows window; frame size and `cell_h` printed in an `INFO` line) holds more than one
  colour, converts the frame to `$Out.png` (`1x`) and `$Out-x3.png` (`3x` nearest-neighbor), removes `$Out.ppm`, and
  checks that `$Out.log` logged `font: primary`.

### `scripts/e2e/windows/tabwidth.ps1`

Sizing tabs by posted pointer messages and command-palette actions across single-pane and split-pane tab rows on
Windows (Linux `tabwidth.sh`, `docs/design/24-tab-widths.md` §24.6). Runs while the PC is in use on a quiet desktop
(`Start-Quiet`, `Quiet-Chord`/`Quiet-Keys`/`Quiet-Type`, and `Quiet-Move`/`Quiet-Click`/`Quiet-Drag` from `quiet.ps1`,
with process ownership from `own.ps1`); the host cursor and desktop in use are never touched.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -File tabwidth.ps1 -Exe C:\...\haetty.exe
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running, compiles a lightweight UTF-8
  echo program (`$W\bin\echo-tab.exe`) as `new-tab-program`, writes optional PNG snapshots into `$W\out` (kept after a
  passing run when `HAETTY_KEEP_RUN=1` or when `HAETTY_RUN` was pre-created; an explicit `-Out` is guarded inside
  `$env:HAETTY_RUN` via `Assert-HaettyPath`), locates the saved `width` column from `last.tsv`'s `Columns:` header line,
  reads CLI stdout asynchronously before bounded `WaitForExit`, types palette filters through `Quiet-Keys` (`VkKeyScanW`
  for `:`), holds `[Diagnostics.Process]` handles (`own.ps1` `Hold-Process` / `Hold-Children`) for every owned window,
  daemon, and tab child, and ends with `exit (Get-HaettyFailed)`.
- Derives cell dimensions `(CW, CH)`, balanced origin `(OX, OY)`, and row-0 pixel coordinate `TY` dynamically from the
  window's own `window: WxH px asked for a CCxRR grid at scale S` log line and `Quiet-Size` (refusing if `Quiet-Size`
  differs from the asked pixel size, e.g. when the monitor work area is narrower than a 200-column window at the host's
  DPI scale), and derives automatic 5-letter tab width `W1` (`alpha`, `delta`) from `status --json`'s session `pty`
  field (`13` when `pty` starts with `"conpty in-box conhost"`, `11` otherwise) — never from fixed pixels.
- Covers 28 of `tabwidth.sh`'s 31 checks in order plus the leftover check (29 checks total):
  - `(A)` `--decorations integrated` mapping to `Native` on Windows (`config.rs:40`, with row 0 acting as the window tab
    bar once multi-tab), three named tabs (`alpha`, `bravo`, `charlie`), `haetty`'s logged `pointer: ColResize` and
    `pointer: Default` cursor decisions after posted moves, gripping `alpha`'s right edge at `W1`, live frame redraw
    (`H0 != H1`) while the posted button press is held before `WM_LBUTTONUP`, dragging +6 cells and releasing 6 rows
    below row 0 (`manual W1+6`, saved in `last.tsv` width column, `pointer: Default`, tab 3 still focused), body press
    at `W1+3` now selecting wider tab 1, posted double-click resetting `alpha` to automatic and clearing the saved width
    column, `W1+3` selecting `bravo` again, palette `Tab wider` / `Tab narrower` × 2 / `Tab width: automatic`, and
    ignoring an edge click while the palette is open.
  - `(B)` and `(C)` two-pane `--decorations native` rows (`200x12`): dragging `delta`'s edge +5 cells in the right pane
    while focus stays in the left pane, double-click automatic reset, body press selecting `delta` and focusing the
    right pane, dragging `delta`'s edge +3 cells when both panes have >= 2 tabs sharing row 0 while focus stays in the
    left pane, and verifying zero tab names appear in `tab width:` log lines.
- What posted messages cannot measure (stated in the check names and `INFO` lines):
  1. The visible OS cursor glyph (`GetCursorInfo`) and OS non-client/z-order hit testing (`WM_NCHITTEST` /
     `WM_SETCURSOR`); on the quiet desktop Windows `TrackMouseEvent(TME_LEAVE)` may follow a posted `WM_MOUSEMOVE` with
     `WM_MOUSELEAVE`, which does not reset `haetty`'s `self.cursor` or active `Resize::Drag`.
  2. Real Win32 mouse capture (`SetCapture`) routing hardware cursor motion outside `hwnd` (the release 6 rows below row
     0 is posted directly to `hwnd` and tests `haetty`'s drag state machine).
  3. Three integrated-title-bar `title bar: drag_window` / `double click -> maximized` checks in `(A)` (two absence
     checks on the edge and one positive check on free title-bar space, all reported as `INFO` skips because
     `Decorations::Integrated` maps to `Native` on Windows and those log lines are never written).

### `scripts/e2e/windows/tab-programs.ps1`

The three tabs in which the window runs haetty itself, on a quiet desktop: `haetty remote install` (Enter on a host of
another version), `haetty task new --host` (the palette) and `haetty transfer --ask` (`t` on a failed transfer).

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File tab-programs.ps1 -From C:\...\update-test
```

- `-From` holds `haetty-0.90.1.exe` (`--features update-test`, commit `bbbbbbbbbbbb`), `haetty-headless.exe` and
  `fake_release_server.exe`; without them `SKIP`, exit 0. Only a windowed program shows the fault, so a debug build is
  linked with `cargo rustc -p haetty-gui --bin haetty --features update-test -- -C debug-assertions=off`.
- `ssh.exe` and `scp.exe` on the isolated `PATH` are one fake that answers by the command it is given, asks its
  password on `CONIN$`, and notes in `ran.log` which step ran and how long the password was, never what was typed.
  The script refuses to go on if another `ssh.exe` comes first or a `tailscale.exe` is found. Nothing is on the network
  except the release server on localhost.
- A tab is read with `haetty screen` (`observe-new-tabs = true`).
- In the first tab's cmd, `haetty remote check`, `handoff --host` and `wait worker --host` are typed twice: as they are,
  where the password must be asked and read in the tab, and with `< NUL`, where nothing may be asked in the tab and no
  answer taken. All three must then end by themselves with the reason and leave no ssh. The fake refuses when it is
  given BatchMode and asks otherwise. The same with `task new --brief -` from a pipe, and with the host `test-y`,
  whose fake ssh starts a second one without BatchMode that asks, as the ssh of a jump host does: `wait worker
  --timeout 5` ends after 5 s and `handoff` after 60 s, both programs with it. The first
  fake waits at most 120 s for the second, which is past both; then it ends it, notes `jump past its limit` in `ran.log`,
  and the script counts that as a failure.
- At its end the script checks that no program of its run is left, the release server included.
- The last part points `bin\haetty.path` at another program, then removes the console `haetty.exe`: the tabs must stay
  empty, start no install, take no answer and show no message box (visible windows of other processes on the quiet
  desktop are counted). A console program skips this part with `INFO`.

### `scripts/e2e/windows/tab-ctrl-c.ps1`

Ctrl+C in a tab of a daemon that the window started, on a quiet desktop. A test that starts `haetty daemon` itself does
not show the fault: only the window's way of starting it sets "ignore Ctrl+C".

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File tab-ctrl-c.ps1 -Exe C:\...\haetty.exe
```

- `haetty-headless.exe` must be beside `-Exe`. The script clears its own attribute first, so that the daemon has it only
  from its start.
- A `ping` runs in a first tab; in a second one Ctrl+C must end a `ping` in cmd and one in Windows PowerShell, while the
  first tab's `ping`, the daemon and both tabs stay. At the end no program of the run may be left.

### `scripts/e2e/windows/remote-start-refused.ps1`

Windows quiet-desktop twin of `scripts/e2e/remote-start-refused.sh` (waiting item 93, `1ae7c60c`). Runs while the PC
is in use on a quiet desktop (`HAETTY_E2E_QUIET=1`, `Start-Quiet`, `Quiet-Chord`, `Quiet-Type`); no key or pointer
input is sent to the desktop in use, and no real `~/.ssh` or installed haetty is touched.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File remote-start-refused.ps1 -Exe C:\...\haetty.exe
```

- Requires Git for Windows `sshd.exe` (`<Git>\usr\bin\sshd.exe`); exits 0 with `SKIP` when absent.
- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` (`-ErrorAction Stop`), starts an isolated
  loopback `sshd` through `sshd.ps1` (`test-r`, `dev` instance, throwaway keys, `HAETTY_SSH_CONFIG`), creates a
  minimal git repo in `rhome\repo`, and runs with `window-padding-x = 0`, `window-padding-y = 0`,
  `window-padding-balance = false`, and `HAETTY_DUMP_FRAME`.
- Provokes the refused remote tab start directly via the Windows remote daemon refusing `/bin/sh` (no product change
  and no mount namespace needed). Reads the bottom/note row from `HAETTY_DUMP_FRAME` (`P6` PPM) as a per-cell ink
  pattern (`#` / `.`) derived from `frame.w / cols` and `frame.h / rows` (zero fixed pixels), requiring a non-empty
  pattern that differs from the pre-refusal row.
- Covers the 7 portable checks (#1–#5, #8, #10, plus the "Enter triggers exactly one retry" half of #7) plus the
  zero-visible-window and leftover checks (using `own.ps1` held handles and asynchronous `ReadToEndAsync()` before
  bounded waits; outermost `try`/`catch` and `exit (Get-HaettyFailed)`).
- Skips #6, #9, and the "remote tab starts and runs a command" half of #7 with `INFO` lines because a Windows remote
  daemon unconditionally refuses `/bin/sh` today.

### `scripts/e2e/windows/record-claude.ps1`

Windowless `haetty-headless --raw-log` TUI recorder and credential/path scrubber on Windows (Linux `record-claude.sh`).
Starts no GUI window and sends no key or pointer input to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -File record-claude.ps1 -Exe C:\...\haetty.exe [-Claude C:\...\claude.exe] [-Out C:\...\out]
```

- Copies `-Exe` and `haetty-headless.exe` into `$W\bin\`, writes `$W\out\claude-{fullscreen,default}.raw` by default (an
  explicit `-Out` is guarded inside `$env:HAETTY_RUN` via `Assert-HaettyPath`), isolates `HOME`, `USERPROFILE`, and
  `CLAUDE_CONFIG_DIR` inside `$W\home`, holds `[Diagnostics.Process]` handles (`own.ps1`), reads child stdout/stderr
  asynchronously before bounded `WaitForExit`, and ends with `exit (Get-HaettyFailed)`.
- Without `-Claude` (the default for automated runs), compiles a deterministic C# fake TUI in `$W\bin\fake-claude-tui.exe`
  so the real Claude Code installation and login are never touched; with an explicit `-Claude` path, records that binary
  inside the isolated home (or prints `SKIP` and exits `0` when the path is absent).
- Drives `fullscreen` (`CLAUDE_CODE_NO_FLICKER=1`) and `default` passes at `120x36` with Hangul (`안녕`, `한글`), emoji
  (`🎉`), `/`, `?`, `Escape`, `ctrl+u`, and double `ctrl+c`, scrubs every occurrence of the made-up `ANTHROPIC_API_KEY`
  (`sk-ant-fake-not-a-real-key-FAKEKEY0000`) and `$W` (backslash and forward-slash forms) from both `.raw` files,
  verifies zero leaked bytes and strict run-folder isolation (opening no path under the real user profile), and checks
  zero leftover processes.

### `scripts/e2e/windows/real-claude-login.ps1`

Windowless unanswered worker login/trust inspection on Windows (Linux `real-claude-login.sh`). Starts no GUI window and
sends no key or pointer input to the desktop in use.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -File real-claude-login.ps1 -Exe C:\...\haetty.exe [-Claude C:\...\claude.exe] [-Secs 3]
```

- Copies `-Exe` (and `haetty-headless.exe` if beside it) into `$W\bin\` before running, isolates `HOME`, `USERPROFILE`,
  `CLAUDE_CONFIG_DIR`, `HAETTY_CONFIG_DIR`, and `HAETTY_STATE_DIR` inside `$W`, holds `[Diagnostics.Process]` handles
  (`own.ps1`) for the daemon, worker, and children, reads child stdout/stderr asynchronously before bounded
  `WaitForExit`, and ends with `exit (Get-HaettyFailed)`.
- Without `-Claude` (the default for automated runs), compiles a deterministic C# fake worker in `$W\share\claude\versions\9.9.9`
  and links it as `claude.exe` via `Get-RealClaudePath` (`real-claude.ps1`) so the real Claude Code installation and
  login are never touched; with an explicit `-Claude` path, inspects that binary inside the isolated folders (or prints
  `SKIP` and exits `0` when the path is absent).
- Starts `haetty.exe daemon` windowlessly on a dedicated pipe, runs `haetty.exe task new --title "login check"` in an
  isolated Git repository (`observe-workers = true`), waits `$Secs` without answering, verifies `screen`, `events`,
  `workers`, isolated files under `$W\claude` and `$W\home`, strict run-folder isolation of `HOME`/`USERPROFILE`/
  `CLAUDE_CONFIG_DIR` (opening no path under the real user profile), and zero leftover processes.

### `scripts/e2e/windows/measure.ps1`

Key-to-frame latency, headless session throughput, multi-tab GUI/daemon idle CPU and private memory, and incremental
typing frame-draw timings on Windows (twin of Linux `measure.sh`, printing numbers without numeric pass/fail thresholds).
Uses a quiet desktop (`Start-Quiet` and `Quiet-Chord` from `quiet.ps1`, with process handles held via `own.ps1`) so no
visible window or real desktop input is used, though a quiet CPU is required for meaningful numbers.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -NoProfile -File scripts\e2e\windows\measure.ps1 [-Profile dist|release] [-Engine ghostty|native] [-NoGhostty]
pwsh -NoProfile -File scripts\e2e\windows\measure.ps1 -Exe C:\...\haetty.exe [-Latency C:\...\latency.exe]
```

- Without `-Exe`, acquires a heavy build slot (`tools\heavy.ps1`) and builds `haetty-gui`, `haetty-headless`, and
  `haetty-daemon --example latency` for `x86_64-pc-windows-gnu` under `-Profile` (honouring `-Engine` / `ENGINE` and
  `-NoGhostty` / `NOGHOSTTY`); with `-Exe`, copies the given binaries into `$W\bin\` without invoking Cargo.
- Compiles a single C# helper (`$W\bin\measure-helper.exe`) that generates `lines`, `wrapped`, and `sgr` test payloads,
  streams files to stdout (`emit`), fills 12,000 119-character scrollback rows (`fill`), and echoes raw stdin
  (`echo-input`).
- Sections matching `measure.sh` in order: (1) `examples\latency.exe 300`; (2) `haetty-headless.exe` throughput on
  `lines`, `wrapped`, and `sgr`; (3) `SKIP` line for `examples/mem.rs` (`crates/haetty-core/examples/mem.rs` reads
  `/proc/self/status` for `RssAnon` and spawns `sh -c`); (4) `SKIP` line for `claude 1` (stays isolated from the real
  Claude Code login per RULES 150) followed by 1, 2, and 4 scrollback-filled 120x36 tabs reporting 30 s idle CPU ms,
  `PrivateMemorySize64` kB, and daemon thread count; (5) 120x36 `HAETTY_LOG=trace` typing draw median / p95 / max ms.
- Exits non-zero if a build, measurement child, or leftover-process teardown fails, or if a filled case has another
  number of sessions than tabs asked for.

### `scripts/e2e/windows/measure-panel.ps1`

Chat-input latency beside the panel's program view (Linux `measure-panel.sh`; design/25 §25.5.6), through ConPTY, on the script's own desktop (`quiet.ps1`). `measure.ps1` does not call it.

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
pwsh -File measure-panel.ps1 -Exe C:\...\haetty.exe [-Latency C:\...\latency.exe] [-Keys 300] [-DelayMs 60] [-Rounds 1] [-Strict]
```

- One round is three windows on the same build: no panel, the panel with a program that draws 30 frames a second, the panel folded; about 2 minutes. The moving picture and the echo program are one console program compiled in the run folder. It draws to a schedule, as Linux's `picture` does, with a 1 ms timer (`timeBeginPeriod`) in that program only; the table's last column is the rate it reached.
- **Frame rate on Windows:** before `windows/2026-12-29-panel-fps` (merged in batch 6), haetty's wait for the next frame ended on Windows' default timer step of 15.6 ms, taking 21.3 frames a second at 30 and 16.0 at 20 on `5b0ea439`; with `panel-fps` it takes 29.7 at 30, 19.9 at 20 and 10.0 at 10 without raising the system timer.
- Without `latency.exe` (`cargo build --release -p haetty-daemon --example latency`) beside `-Exe`, the daemon's latency is a `SKIP` line. A `-Latency` path that does not exist is an error.
- Checks that always count: at least 9 of 10 keys are timed; the confirmed program starts once; at least 10 panel events a second come from the first key to 1 s after the last; no snapshot in the baseline; no snapshot, program start or panel event while folded.
- Three numeric rules are printed as `within` or `OUTSIDE`, since other work on the PC moves them. They pass or fail the run only with `-Strict`, which needs a quiet PC and at least `-Rounds 3`; use 5 before calling a difference real.
- The key rule (p95 at most 1.00 ms over the baseline) has little room. In six rounds on a PC in use the panel added 0.61 to 1.34 ms, two of them over the limit, and one baseline was itself disturbed (9.38 ms). A folded window, with no panel program, was once 9.49 ms over its baseline. With all 30 frames taken the panel may cost more.
- The folded-CPU rule differs from Linux: it compares CPU cycles (`QueryProcessCycleTime`), at most 10 % apart, where `measure-panel.sh` compares ticks and also allows 10 of them (100 ms). CPU time is printed too, but Windows counts it in steps of about 16 ms: in those six rounds the baseline read 484 to 703 ms, and 1984 to 2237 million cycles. One of the six was outside the rule (+14 %); the medians were 2149 million for the baseline and 2057 for the folded panel.
- Keys are posted one by one on a fixed clock; "typed in ms" shows whether the pace held (18000 for 300 keys at 60 ms).
- "key to present" ends when the window has drawn the frame, not when the screen shows it.

Quiet mode (`lib.ps1`): with `HAETTY_E2E_QUIET=1`, `Start-Gui` and `kit.ps1`'s `Open-Gui` start the window on the
desktop `haetty-e2e-quiet-PID` (`Start-Quiet` of `quiet.ps1`), `Require-Idle` does not wait for an idle desktop,
input of the person does not stop the script, and `Keys` and `Palette` post their keys to that window (`Quiet-Keys`).
`Move-To`, `Click-At` and the clicks and drags of `kit.ps1` stop the script as aborted. A script that uses no pointer
sets the variable itself before it loads `lib.ps1`, so it can run while the PC is in use. A window on another desktop
has no `MainWindowHandle` for this process: the script waits for it, and asks for its size (`Client-Size`, `Set-Cells`),
through `Quiet-Size`. `Has-Window PID` says in either mode whether that process has its window.
