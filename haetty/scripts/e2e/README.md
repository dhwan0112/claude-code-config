# End-to-end checks

Scripts that drive the real `haetty` GUI and daemon. They need a release build (`cargo build --release`), Linux,
and an X display of their own (`xvfb.sh`), plus `xdotool`, `xclip`, `python3`, `netpbm` (`pnmtopng`), `git`.
Everything is written only in a test run directory: set `HAETTY_TEST_TMP` (e.g. `/tmp/haetty-test`; never a
folder in your home) — `scripts/test-guard.sh` refuses anything else. Each script runs a `HAETTY_INSTANCE=dev`
daemon on its own socket and stops it by PID; a stable haetty you use is never touched.

```sh
HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/run-all.sh          # everything (builds first)
HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/xvfb.sh bash scripts/e2e/tabs.sh /tmp/haetty-test/frames
```

| Script | What it checks |
|---|---|
| `regression.sh TAG` | keys, Shift+Enter, paste, wheel, focus through the GUI (probe); OSC 52; resize; Ctrl+C twice ends Claude Code (when `claude` is on PATH; isolated home, dummy key); IME preedit (ibus-hangul, when installed); tabs and palette; tab sets; reattach after a crashed window; a Hangul/emoji frame dump |
| `design-2-3.sh` | DESIGN.md §2.3: no accent colour when idle, layout unchanged by events (`E2E_ARGS`, `E2E_BANDS` for integrated decorations) |
| `themes.sh` | theme change while running (palette reload, focus reload, reattached tabs) |
| `titlebar.sh` | the integrated title row: buttons, hover, move/maximize/resize calls, close |
| `remap.sh` | a window unmapped and mapped again (minimize/restore) is painted whole, read from the X server's pixels (issue #1) |
| `tabwidth.sh` | sizing tabs by mouse (design/24 §24.6), read from the GUI log and the sessions' screens: in the integrated title bar three named tabs, the column-resize cursor over a tab's right edge and the default one on its body, a drag of 6 cells that resizes live, ends below the row, neither selects the tab nor drags the window, and makes the next tab's former column the wider tab's; a double click on the edge makes the width automatic without maximizing; the palette's Tab wider, Tab narrower and Tab width: automatic; no grip with the palette open; free title space still drags and maximizes. Then two panes without the title bar: a drag in the right pane's row while the left one has the focus keeps the focus, a double click, a press on a tab's body selects it; then with two tabs in the left pane too, so both rows share the first line, a drag in the right pane's row still grips and keeps the focus in the left pane; no tab name in a log line |
| `tabs.sh` | rename, `repo:branch` names, closed tabs with `--resume`, diff views, detach/attach |
| `title-save.sh` | a shell title that shows the running command (zsh `preexec`, a bash DEBUG trap) stays on the screen and never reaches the tab sets, the GUI log or the state folder; a line an older version saved goes at the next save |
| `start-folder.sh` | `start-folder` and `new-tab-folder` through a fake shell that logs its folder and reports another by OSC 7: by default a window's first tab opens at home (not where haetty was started), a new tab in the active tab's folder; `new-tab-folder = home` opens it at home; `--start-folder launch` and the config file's values; a saved tab set keeps each tab's folder and its tabs reopen there |
| `real-claude-check.sh` | `real-claude.sh`, the helper a real Claude Code run sources: the folder-trust question answered Down then Enter on Yes (a fake with 2.1.334's question), a `versions/X.Y.Z` claude started through a link named `claude`, and by its raw path |
| `sessions.sh` | the session browser: 500 fake transcripts and a big one (`fake-transcripts.py`, `SESS_BIG_MB`), `haetty sessions --json` cold and from the saved index (200 ms, +10 MB), Ctrl+Shift+O and the palette, Enter continues once then goes to the tab, `f` forks, `r`/`p`/`h` in haetty's state folder only, a claude without the integration found by its project |
| `git.sh` | the Git screen (palette "Git"): a tab's repository, its worktree and `git-repos` folders listed with their states, each log read once, a commit's and the working tree's diff, `t` opens a tab in the repository, `r` reads again, nothing fetched, staged or logged by name while only reading; then `f` (stage GF): a tab whose `git fetch` brings a commit pushed to the bare origin into the repository, its branch, index and working tree unchanged; then (stage G2) the changes column, a hunk staged by `]` and `s`, a file unstaged and staged, a commit with a typed subject and an amend that keeps it, a branch created, switched, deleted and one refused as unmerged, a worktree added at its computed folder and removed; then (stage G3) `P` and `p` tabs that push to and pull from the bare origin, `P` on a branch without an upstream asking `y` first and setting it, `M` with a conflict leaving the merge open, theirs taken in the conflict view, `a` and `C` making the merge commit, `R` with a conflict and `A` aborting it, all in temporary repositories and with no name in the log; then (stage G4) the Hubs column with a fake `gh` and `glab` in `$W/fakebin` (put first on `PATH`; each logs its arguments, folder and prompt-off values to `$W/hub.log`) and `HAETTY_LINK_OPENER` naming a script that writes the link to `$W/opened.log`: nothing runs before `H`; `H` on a repository with a GitHub remote lists two pull requests with the exact `gh pr list` arguments run in that repository, `i` shows the fake's exit 4 as a login need, Enter hands the first item's link to the opener, `C` on a repository with changes is refused before it asks, after `r` it asks, any other key cancels, `y` runs `gh pr checkout 7 --branch hub-pr-7` and the repository is on that branch, a checkout of #8 that fails leaves the screen and the branch as they were; a host named by `git-github-hosts` goes to `gh`, `s` goes to a GitLab remote (`glab mr list`), `i` shows its empty issues, a repository without a hub remote runs nothing, `n` opens a tab that runs `gh pr create` in the repository; a stray `GH_HOST` in the window's environment reaches no list or checkout call, no `auth` argument is ever logged, origin is untouched and the log lines name no repository, host or branch |
| `git-remote.sh` | the Git screen's remote repositories (stage G5), isolated sshd and remote haetty wrapper as `remote.sh`, the remote's `HAETTY_CONFIG_DIR` listing one repository (and a worktree of it) in `git-repos`, `ssh-host.NAME.daemon = yes` here: before the screen opens no `GetGit` is asked and no git line is logged; the palette's Git shows the local repository, the host and the remote repository with its worktree, each remote log read once (counts in the window's log), Down skips the host header, a commit's diff and the working tree's diff open, `P` shows the read-only note and nothing is pushed or changed, `f` opens a remote tab whose shell ran `git fetch --all --prune` in the repository's folder (a git wrapper on the remote logs it) and no `pull`, `push`, `clone`, `remote`, `--upload-pack` or `--exec` ran; with the sshd killed the window says the link is lost and sends no `GetGit` (the remote daemon's count is unchanged), and once the link is back the host is read again; no log line of the window or of the remote daemon names the host, repository, worktree, branch or folder. Run as `bash scripts/e2e/git-remote.sh` until its mode is 755 in the index; not yet in `run-all.sh` |
| `remote-start-refused.sh` | a remote tab whose start the remote daemon refuses (item 93): the isolated sshd of `git-remote.sh` with the remote haetty in its own mount namespace where `/bin/sh` is a non-executable test file (chmod removes the cause): the line's cell pattern matches `HOST: <why> · Enter to retry` and no other line's, other keys start nothing, a second tab leaves it alone, Enter starts it, the Git screen's `f`, `p`, `t` stay with the reason on the note line and make no tab; `/bin/sh` outside unchanged. Run as `bash scripts/e2e/remote-start-refused.sh`; not yet in `run-all.sh` |
| `processes.sh` | the Processes overlay: a shell tab with a `sleep` child; the palette and Ctrl+Shift+K open it, it lists the child, `x` sends TERM (the child ends, the next read lists one process), `x` on the top program asks nothing, Esc closes it and the window logs no processes line afterwards, no command line in a log |
| `fleet.sh` | the Fleet screen: the waiting line, `fleet --json` equal to the screen's counts, no ssh started by opening it, 0 fleet lines while closed, a host dropped shown `as_of` and not making the person wait |
| `dispatch.sh` | choosing a host (`task new --host any:A,B`): two ssh aliases to one isolated sshd with a remote haetty wrapper that answers `fleet --json --self` from a file; the rank (fewest workers, load, memory under 1 GiB, priority, name, unknown load last), max-workers, BatchMode failure, a `daemon = no` host never contacted, `--dry-run` starts nothing, no fitting host exits 1, the start and its Log line in the state file, the "not now" mark after 10 minutes (the file's clock moved back), `haetty hosts --dispatch-again` |
| `strip.sh` | the git strip (`git-strip = auto`, stage LY1): a shell tab in a fixture repository at 200 columns; Ctrl+Shift+B hides and shows it with exactly one resize line each, a new commit and new branches none (and no read without an event), Ctrl+Shift+] and [ one each (40 and 12 columns), a click reaching the program with the program's own coordinates, a click on a commit row opening the Git screen, a click on the strip sending nothing, a drag of the strip's line moving only an outline until one resize on release, the width kept in the state file; with `git-strip = off` the key changes nothing |
| `panel.sh` | the sidebar panel (`sidebar-panel = on`, stage LY2): a shell tab becomes a Claude Code tab through a fake `claude` that appends `TodoWrite` lines to its transcript and sends hooks; nothing is read for the shell tab, the transcript is read once the tab's state arrives and again after each new list, never without an event; Ctrl+Shift+H and Ctrl+Shift+J (fold, view) and new data give zero `resize session` lines and keep the grid, the choices are kept in the state file (defaults not written); with `sidebar-panel = off` the keys change nothing and nothing is read |
| `panel-prog.sh` | the program view of the panel (stage LY5): a `panel-view.video` that runs the test picture (`crates/haetty-testkit/examples/picture.rs`); nothing runs without the person's Enter, Enter on the panel line runs it, its environment has no `HAETTY_SESSION`, proxy or child marker (a window started with them set), its folder is the home folder, the state file keeps a hash and never the command; the view change, the fold, hiding the sidebar and closing the last tab each end it by pid (never by name), the confirmed hash starts it again by itself, an unmapped window keeps it running and stops the drawing, a tab switch or a tab closing does not touch it, a changed command in the config does not start without Enter (at window start and after a reload, where the old program keeps running), and a program that ignores hang-up is ended by SIGTERM after 2 s |
| `measure-panel.sh` | not part of `run-all.sh` (a measurement; `measure.sh` calls it): chat-input latency with and without the program view, three runs on one build (no panel, the panel at 30 fps, the panel folded), 300 keys at 60 ms into the echo-input probe; prints the daemon `latency` p95, the GUI's `frame drawn in` and `key to present`, GUI CPU ticks, panel snapshots and the GUI's RSS, and the pass rule of design/21 §21.5.6 |
| `ide.sh` | `ide-integration`: a fake Claude Code's Edit proposals open the diff overlay; `a`, `d`, Esc; the lock file |
| `select.sh` | text selection: drag, double and triple click, Shift+click, Alt+drag, Ctrl+Shift+C, the primary selection and middle click, the scrollback, Shift with mouse reporting, the alternate screen, the diff overlay (Xvfb's clipboard only) |
| `keypad.sh` | the keypad's bytes in a tab through the X server's Num Lock (xdotool): with Num Lock off the navigation keys (02649c6; nothing before it), with it on the digits, in the normal and the application keypad mode (DECKPAM) |
| `inline-diff.sh` | Claude Code's edit blocks redrawn side by side (a fake claude with blocks of Claude Code 2.1.330's shape and its hooks): docked sidebar, `haetty screen` unchanged, a late hook, the mark, a copy of one side, unified, narrow windows, 0 input bytes, 0 resizes |
| `orchestrator.sh` | tasks, worker tabs in worktrees, reports and states, message gating, worktree removal |
| `daemon-crash.sh` | the GUI when its daemon is killed: window, hint, tab sets kept, no orphans, restore |
| `daemon-kill-shells.sh` | SIGKILL to the daemon: nothing of a zsh and a bash tab is left (background jobs, a claude through the proxy and its child) |
| `scale.sh` | the first window at 100, 125, 150 and 200 % (`WINIT_X11_SCALE_FACTOR`): the program sees the asked 80x24, the window has the pixels asked for that grid (A7) |
| `look.sh`, `dump-sample.sh` | frame dumps for looking at by hand |
| `firehose.sh` | daemon answer time while a tab runs `yes` |
| `record-claude.sh DIR` | records Claude Code's terminal output for the VT fuzz corpus (see below) |
| `windows/*.ps1` | Windows: `tabs.ps1` (the S2 tab features), `orchestrator.ps1` (S3), `daemon-crash.ps1`, `soak.ps1`; see below |

`run-all.sh` and `scripts/gate.sh` use nothing outside the repository. A script waits for a process only through
`haetty_reap SECONDS PID…` (`scripts/test-guard.sh`; a bare `wait` fails the gate: `tools/check-waits.sh`), and each
run starts with `haetty_sweep`, which removes old kept run folders and refuses a test folder over
`HAETTY_TEST_TMP_MAX_MB`.

## Windows

Since stage PW (2026-12-02) the Windows PC builds and tests natively: `pwsh -File tools\gate.ps1` runs every test that
runs on Windows in an isolated environment (`docs/dev-commands.md`, "Building on Windows (without WSL)"), and
`scripts\e2e\windows\proxy-tab.ps1 -Exe <release haetty.exe>` checks the claude proxy in four shells. The GUI scripts
(`tabs`, `orchestrator`, `settings`, `diff`, `sidebar`, `coordinator`, `select`, `inline-diff`, `messages`,
`title-save`, `real-claude-check`, `lessons`, `sessions`, `connections`, `update`, `soak`; shared helpers in `lib.ps1`, `count.ps1` (the pass and fail counts),
`kit.ps1`, `idle.ps1`) run
one after another, each after 120 s without input, from
`pwsh -NoProfile -ExecutionPolicy Bypass -File tools\windows-catchup.ps1` (result: `%SystemDrive%\haetty-night\haetty-catchup\latest.txt`;
`-DryRun`, `-Only a,b`, `-NoBuild`). The night run, the hour of `soak` on a commit it builds itself, is
`pwsh -NoProfile -ExecutionPolicy Bypass -File tools\overnight-soak.ps1` (no WSL; result:
`%SystemDrive%\haetty-night\haetty-overnight\latest.txt`; `-DryRun`, `-GuiE2E`, `-Engine native`; `docs/dev-commands.md`, "Windows
night run"). The way below (building in WSL, copying the test executables) is the older one.

| Windows script | What it checks |
|---|---|
| `windows/profiles.ps1` | `profiles.sh` on Windows: Ctrl+Shift+1 … 9 open the shells this PC has (cmd, Windows PowerShell, pwsh, Git Bash, each WSL distribution, MSYS2, Cygwin) in list order, a written, a hidden and a missing profile, `new-tab-program` naming a profile |
| `windows/newtab-program.ps1` | `newtab-program.sh` on Windows: the default tab is Windows PowerShell (`-NoLogo`), `new-tab-program = cmd.exe` gives cmd, a saved tab set keeps its programs, a program not found opens the default and the log says why, `cmd.exe /k` as the window's program stays |
| `windows/title-save.ps1` | `title-save.sh` on Windows: cmd's own title (`<title> - <command line>`) and a PowerShell title set from the typed line stay on the window and never reach `tabs\last.tsv`, `closed.tsv`, `previous.tsv`, the state folder or the GUI log; a line an older version saved goes at the next save |
| `windows/real-claude-check.ps1` | `real-claude.ps1`, the helper a real Claude Code run dot-sources (`Get-RealClaudePath`, `Confirm-RealClaudeTrust`): a `versions\X.Y.Z` claude (no `.exe`, as the native install names it) started through a link named `claude.exe`, the folder-trust question answered Down then Enter on Yes (a compiled fake with 2.1.334's question; no Python) |
| `windows/lessons.ps1` | `lessons.sh` on Windows, and first the lessons file's lock on NTFS (48 `haetty lesson add` calls, 8 at once); `-LockOnly` runs that part alone, without a window or an idle desktop |
| `windows/sessions.ps1` | `sessions.sh` on Windows. First without a window (`-NoWindow` runs that part alone, without an idle desktop): fake transcripts written by the script itself (no Python; `-Count 500`, `-BigMB 20`) into a folder shaped like `%USERPROFILE%\.claude` in the run directory, `haetty sessions --json` cold and from the saved index read by a strict JSON parser, every `project` and `transcript` compared with the Windows path as written (one folder spelled four ways, parts that start like JSON escapes, a Hangul folder), names, tokens, subagents, marks, the text list with `~`, nothing written under the Claude folder; the Linux budgets (200 ms, +10 MB) are reported, not failed. Then the overlay in a window: Ctrl+Shift+O and the palette, Enter, `f`, `d`, `r`/`p`/`h` |
| `windows/connections.ps1` | `connections.sh` on Windows. First without a window (`-NoWindow` runs that part alone, without an idle desktop): a made-up Claude Code configuration in the run directory, the project's key in `.claude.json` spelled with `/` and a lower-case drive letter, and `haetty mcp install --print` as the one line cmd, PowerShell and Git Bash read alike (`claude`, this `haetty.exe` in double quotes), which starts nothing. Then the screen in a window: the sidebar's tool counts, Enter (`mcp get`) in a new tab of the project's folder without `--settings`, `mcp list`, `x` then Enter (`mcp remove … --scope`), haetty's own `mcp add`, "Add a server…" typed and not run, the filter, no command tab in a saved tab set, Claude Code's files untouched, no server, header or hook value in a log |
| `windows/daemon-kill-shells.ps1` | `daemon-kill-shells.sh` on Windows: a cmd, a Windows PowerShell and a Git Bash tab opened from a saved tab set (a window, but no key and no pointer input: it needs no focus), each with a background program and a `claude` that goes through the proxy to a fake real claude with a child; the daemon is ended by its PID and nothing below it, console hosts included, may run 10 s later. A second round ends the daemon while every tab starts 300 programs one after the other: none may run 8 s later (this is the round a build without the session job of `haetty-pty`'s Windows backend fails). The same without a window, in the gate: `crates/haetty-gui/tests/daemonkill.rs` |
| `windows/tab-ctrl-c.ps1` | Ctrl+C ends a `ping` in cmd and in Windows PowerShell, in a tab of the daemon the window started; another tab's `ping` and the daemon stay. On a quiet desktop |
| `windows/sshd.ps1` | Not a test: the remote of the Windows scripts, dot-sourced. Git for Windows' `sshd.exe` run by the current user (no service, nothing installed) on 127.0.0.1 and a free port, with keys, both configs, the logins' home and the remote instance's folders in the caller's run folder; `Start-TestSshd` ends with a probe and refuses to go on when a login, a config or the listener reaches outside (its header says what isolates what); the run folder's path must have no space. `Stop-TestSshdConnection` drops a connection, `Restart-TestSshdListener` restarts the listener on the same port, `Stop-TestSshd` ends everything by PID and start time. A login's shell is MSYS bash, not cmd or PowerShell |
| `windows/ssh.ps1` | `ssh.sh` on Windows, against `sshd.ps1`'s remote, through Windows' own `ssh.exe` and through Git's. Without `-Window` (about a minute and a half; no window, no idle desktop needed): `haetty ssh --list` (an Include, a wildcard host, a Match, a fake `tailscale.exe`; the commands haetty ran for it), which file `ssh` is for haetty's own `ssh -G` and for a session's program, `haetty ssh`'s usage line, two made-up homes (whose config the list is, for Windows' own `ssh.exe` and for Git's); then sessions under `haetty-headless` with `hosts::ssh_args`' arguments, in the ConPTY haetty ships and in Windows' own console host: the remote terminal's size, a resize, `COLORTERM`/`TERM_PROGRAM`/`TERM`, the alternate screen, 24-bit and 256 colours, Hangul shown and typed, the host's command, exit 3 and 0, the drop and a stopped listener (255). `-Window` adds the window's part (the catch-up run's item `ssh`): the Hosts screen from the palette, Enter in a new tab and the arguments its `ssh` got, the drop with the tab kept and Enter reconnecting, `c`, a saved tab set, `haetty ssh HOST`. Without Git for Windows' `sshd.exe`: the list, and a fake `ssh` for the exit statuses |
| `windows/tailscale.ps1` | `tailscale.sh` on Windows, with a fake `tailscale.exe` of the run (a compiled console program: haetty looks only for that name) and never the PC's own: it stops before any haetty call when a `tailscale.exe` haetty could find, or `ProgramFiles` as a started program sees it, lies outside the run folder (`-WithoutIsolation inherit|remove` shows that stop). Without `-Window` (about half a minute; the debug `haetty.exe`): the lookup on `PATH`, in `%ProgramFiles%\Tailscale`, in neither, a relative `PATH` entry skipped; `haetty ssh --list` and `--json` over Running with and without an exit node, Stopped, NeedsLogin and the service stopped; the fake's own answers; haetty called nothing but `status --json`. `-Window` adds the screen (the catch-up run's item `tailscale`): the state line, `u`, Enter in a new tab, `status` read again, `x`, `p`, a refused change shown again as `tailscale up` (no sudo on Windows), and OSC 7501 marks with `program-status` on and off |
| `windows/bridge.ps1` | `haetty bridge` through `sshd.ps1`'s remote, without a window (about two minutes; run it from `tools\windows-env.ps1`'s environment: it runs `cargo test`): the remote login's `HAETTY_*` checked first, then tests/bridge.rs `through_the_test_sshd_on_windows`: no haetty on the remote side, every byte value both ways (1 MiB each) through Windows' own `ssh.exe -T` and Git's with the console build and a windowed one as the remote `haetty`, ended by either side; a second instance served through the bridge (sessions that outlive the connection, a bridged session's environment, `--observe`, Report, protocol 24); a haetty that ends without answering; `haetty remote check` (daemon = yes; a host without it and one with a RemoteCommand: no connection; a key that asks for a passphrase nobody can see: the 30 s limit); `HAETTY_TEST_BIN` runs a release build instead; then no window and nothing left. The login shell is MSYS bash: Windows' own sshd is not covered |
| `windows/test-sshd.ps1` | The self-test of `sshd.ps1`, without a window (about 40 s; `-Exe <haetty.exe>` adds the remote side's `haetty`): the probe and five things the fixture must refuse (a folder with a space in its path among them), a command through Windows' own `ssh.exe` and through Git's, a login with a terminal through both, a Windows program in such a login while no process of the fixture shows a window, the drop (255), the listener stopped and started again, nothing left running, and a PowerShell ended without stopping its fixture |
| `windows/panel-prog.ps1` | `panel-prog.sh` on Windows, through ConPTY, on a quiet desktop: nothing runs without Enter, the program's folder and environment, no drawing while minimised, the program ends with its view, the fold, the sidebar and the window, a changed command waits for Enter, a program that holds the close event is ended |
| `windows/tab-programs.ps1` | the three tabs the window opens on haetty itself (Enter installs, a new task on a host, a transfer tried again), on a quiet desktop with a fake `ssh.exe` and `scp.exe`: the plan and the questions are on the tab's screen, Enter and a password typed there are read; `remote check`, `handoff --host` and `wait worker --host` typed in a tab ask there, and with `< NUL` they do not; and with the console `haetty.exe` missing or of another version the tabs stay empty without a message box. Needs `-From` a folder with the update-test `haetty-0.90.1.exe`, `haetty-headless.exe` and `fake_release_server.exe`; only a windowed build shows the empty tabs |
| `windows/windows.ps1` | `windows.sh` on Windows (stage MW1), on a quiet desktop (`HAETTY_E2E_QUIET=1`, `quiet.ps1`): Move tab to new window, `w1.tsv`/`w2.tsv`/`windows.tsv`/`last.tsv` mirror, GUI kill + daemon reattach, GUI + daemon restart, `HAETTY_ATTACH` shared session and `WM_CLOSE`, missing-monitor clamping, move/resize save and restore, three-window memory, cross-scale cell restore, MV1 `#layout` restore, second start non-rotation, 1 s vs 6 s close-window reopen and `closed.tsv`, maximized restore, and leftover check |
| `windows/git-remote.ps1` | `git-remote.sh` on Windows, on a quiet desktop, against `sshd.ps1`'s remote with a cmd login: the host's repository and worktree on the Git screen, their logs and diffs, nothing written or fetched there, `f` refused (no posix shell), the link lost and back, no name in a log |
| `windows/panes.ps1` | `panes.sh` on Windows (stage MV1), on a quiet desktop (`HAETTY_E2E_QUIET=1`, `quiet.ps1`; section 3 pointer clicks skipped with `INFO`): cols/rows splits and tab-row resize counts, input isolation, move tab across panes, close pane, narrow-window folding/widening without resizing hidden panes, unfocused-pane Claude permission prompt (`Ask`), 10 s idle CPU < 3 %, `#layout` restore (check 10 requires `30f18519`), docked sidebar undock at 175 columns, and leftover check |
| `windows/strip.ps1` | `strip.sh` on Windows, on a quiet desktop with its keys and pointer messages posted there: the grids and resize lines of hiding, showing, widening and dragging the git strip, reads only on events, a click reaching the program with its own coordinates, a commit row opening the Git screen, `git-strip = off` |
| `windows/panel.ps1` | `panel.sh` on Windows, on a quiet desktop: the panel reads a transcript only when the tab's state changes, folding, views, the workflow graph and file reads resize nothing, the state file keeps the choices, `sidebar-panel = off` |
| `windows/measure-panel.ps1` | `measure-panel.sh` on Windows, on a quiet desktop (a measurement, about 2 minutes a round): key-to-present, frame times, GUI CPU and snapshots without the panel, with a program that draws 30 frames a second (the window takes about 29.7 since `panel-fps`, 21 before it) and folded; the numeric rules count only with `-Strict` |

`integration off` (a `claude` running in a shell tab without haetty's integration: the sidebar's line, the browser's
state): Linux reads `/proc` (the shell's terminal foreground process group and that process's command line). Windows
has neither, so `fgwin.rs` looks at the shell's descendants (a Toolhelp snapshot on a worker thread) and the line means
"a claude runs under this tab's shell", not "in front"; `sessions.ps1` has the two checks of `sessions.sh` (written for
that stage, not run on Windows yet; `docs/history/2026-12-19-windows-integration-off.md` lists what the Windows PC runs).

The integration tests `orchestrator`, `daemoncrash` and `threads` run on Windows too. Build the test executables in
WSL and run them natively, pointing them at a Windows `haetty.exe` (the path cargo compiled into them is a WSL
path):

```sh
cargo test -p haetty-gui --target x86_64-pc-windows-gnu --no-run --test orchestrator --test daemoncrash --test threads
cargo build -p haetty-gui --target x86_64-pc-windows-gnu
# copy target/x86_64-pc-windows-gnu/debug/deps/{orchestrator,daemoncrash,threads}-*.exe and debug/haetty.exe to Windows
```

```powershell
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; $env:HAETTY_TEST_BIN = "C:\path\to\haetty.exe"
.\orchestrator.exe; .\daemoncrash.exe; .\threads.exe
```

Most GUI scripts set `HAETTY_E2E_QUIET=1` and run on a desktop of their own while the PC is in use (`quiet.ps1`). The
others (`windows/tabs.ps1`, `windows/settings.ps1`) drive a real haetty window with SendInput (`SendKeys`). The scripts
start haetty with its notices off: `--notifications false`, which `Start-Quiet` adds, or `notifications = false` in the test
settings where the option does not reach (`haetty ssh`, a restart after an update, a window that haetty opens for a moved
tab). `windows/settings.ps1`, `windows/soak.ps1` and the second window of `windows/themes.ps1` do not yet.
After a run, `windows/terminal-starts.ps1 -Since <its start>` reads the Windows log for starts of Windows Terminal, which a
console program started without a console brings up even from a hidden desktop: exit 0 none, 1 found, 2 not known (the log
no longer reaches back that far). It only reads, without administrator rights. Copy
`scripts/test-guard.ps1` and `scripts/e2e/windows/` keeping that layout, then run with pwsh (they are UTF-8):

```powershell
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"; pwsh -File scripts\e2e\windows\tabs.ps1 -Exe C:\path\to\haetty.exe
```

SendInput types into whatever window is in front, so those only run on a desktop nobody is using: they
SKIP (exit 77) unless there was no keyboard or mouse input for 120 s, and they stop at once (exit 2) when the
haetty window is not in the foreground — they never keep typing elsewhere. Do not use the computer while they run.
The fake Claude Code they use is `powershell.exe` copied as `claude.exe` (the integration applies to programs of
that name) running a script that logs its folder and arguments and records each key it reads.

## Xvfb without root

`xvfb.sh` uses `Xvfb` from PATH when `/tmp/.X11-unix` is writable. Without root (e.g. WSL without the package),
unpack the Debian/Ubuntu packages into a folder and point `HAETTY_XROOT` at it:

```sh
mkdir -p ~/xroot/debs && cd ~/xroot/debs
apt-get download xvfb x11-xkb-utils xkb-data xserver-common libxfont2 libfontenc1 libxkbfile1 xfonts-base
for d in *.deb; do dpkg -x "$d" ..; done
export HAETTY_XROOT=~/xroot
```

Then `xvfb.sh` runs Xvfb inside a private mount namespace (`unshare -rm`: `xkbcomp` overlaid on `/usr/bin`,
a writable `/tmp/.X11-unix`); it needs unprivileged user namespaces.

## The VT fuzz corpus

`cargo test -p haetty-core --test vtfuzz` (part of the gate) fuzzes the engine with generated escape-sequence
streams, random bytes and mutations of a built-in Claude-Code-like stream — no files needed. The long run
(`HAETTY_VT_FUZZ=full cargo test --release -p haetty-core --test vtfuzz`) also mutates recorded Claude Code
output when `HAETTY_VT_CORPUS` names a folder of `*.raw` files. The corpus stays outside the repository
(recorded output of another program). To make one:

```sh
HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/record-claude.sh /path/outside/the/repo
```

It starts Claude Code under `haetty-headless --raw-log` with an isolated `HOME` and `CLAUDE_CONFIG_DIR` in the
test run directory (onboarding done, the project trusted), a dummy `sk-ant-api03-AAAA…` key, and
`CLAUDE_CODE_*` / `CLAUDECODE` / `CLAUDE_*SESSION*` removed; it types text and opens menus but submits nothing, so
no API call is made. It records the fullscreen and the classic renderer, then replaces the dummy key and the run
path in the files with filler of the same length.

Every script here takes one of the two heavy-job slots (`tools/heavy.sh`,
through `lib.sh` and `xvfb.sh`; Windows through `windows/lib.ps1`) and waits
while both are in use; nested calls share the caller's slot.
