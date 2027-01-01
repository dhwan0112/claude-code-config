# `integration off` on Windows (stage WIO, 2026-12-19)

Branch `windows/2026-12-19-intoff` (at `159d43f`), written on kramers, cross-compiled only. The person decided it on
2026-12-19 ([2026-12-19-decisions.md](2026-12-19-decisions.md), choice 13, "전부 권고대로": as proposed in
[2026-12-04-pw3.md](2026-12-04-pw3.md)). The alternative of that proposal, the job's process list through the daemon, is
not taken: no protocol change.

## The Linux code, read first

- `fgproc::claude_in_foreground(shell_pid)`: `/proc/PID/stat` gives the terminal's foreground process group, then
  `/proc/<group>/cmdline` is tested by `is_claude_cmdline`. A few `/proc` reads, on the UI thread.
- Three callers: `sidebar_tick` (the active local shell tab every `FG_EVERY` = 2 s, sets `Tab.unintegrated`, which
  the sidebar model turns into the line "claude is running without haetty's integration"); `Win::tab_looks` (the
  session browser, each time its rows are built: `TabLook.unintegrated`, which `convos::items` turns into
  `Place::Unintegrated`, the state `integration off`, on the newest closed conversation of the tab's folder);
  `convos::unintegrated_sessions` (`haetty sessions`, its own process, the same state in the list and the JSON).
- Tests on Linux: `fgproc` unit tests, `sidebar` model test, `sessionview` and `convos` tests of the place;
  `scripts/e2e/sessions.sh` (two checks: the state, and Enter going to the shell tab).

## Built

- `fgproc::unintegrated_of(shells) -> Vec<bool>`: one entry per shell pid. Linux maps the old function (nothing
  changes there); Windows calls `fgwin`; other systems say no.
- `fgwalk.rs` (pure, every platform): `unintegrated_claude(procs, shell, proxy_dir, is_claude)` and `below`.
  `fgwin.rs` (Windows): the snapshot, then only the shell's descendants are opened (start time, full image path, and
  for a `node` image the command line through `NtQueryInformationProcess(ProcessCommandLineInformation)`, the call
  `haetty-daemon`'s process list already makes: the kernel copies the string, no `ReadProcessMemory`, so the npm form
  is in). Handles are closed by a guard on every path; a failed snapshot is `false` for every shell.
- `app_fg.rs`: on Windows a thread `haetty-fg` takes the snapshot once for all local shell tabs and answers with
  `SidebarEvent::Unintegrated`; `sidebar_tick` starts it every 2 s while the sidebar shows, `open_sessions` starts one;
  the browser reads the stored flag (`Tab.unintegrated`) and is rebuilt when an answer changes one. The UI thread never
  takes a snapshot. `haetty sessions` takes it itself (a CLI process, no UI thread).
- The cargo feature `Win32_System_Diagnostics_ToolHelp` is added to `haetty-gui`'s `windows-sys` (already in
  `Cargo.lock` for `haetty-daemon`; no new crate, no change to the lock file).
- `fgproc.rs`' two `cfg_attr(..., allow(dead_code))` lines became `cfg(any(target_os = "linux", test))`.
- DESIGN: the sentence is in `docs/design/13-sidebar-diff-ide.md` (the proxy bullet, where the line is described), not
  in §2: §2 only lists the state's name `integration off` in the Sessions overlay, which stays. So this is not a
  DESIGN §2 change and needed no approval wording.
- `sessions.ps1`: the SKIP line became two checks (the state, Enter to the shell tab), mirroring `sessions.sh` with a
  copy of `cmd.exe` named `claude.exe` (`/k`) in the run folder. Unrun.

## Choices made

- The shallowest claude under the shell wins; a claude below a proxy (the proxy's own `claude.exe` in
  `<run folder>\bin`, the real claude it starts, anything that one starts) is never counted, so "a claude whose parent
  is" the proxy is a case of the one rule "do not walk below the proxy". Nothing below any other haetty is excluded
  (the earlier proposal's own addition was not asked for): a dev haetty started in a tab, with its own proxy folder,
  would count as unintegrated there. Noted, not handled.
- `node` counts when the first argument that is not a flag names `@anthropic-ai/claude-code`, as Linux looks at the
  second word; `npm install -g @anthropic-ai/claude-code` does not count.
- Start times: a child older than its parent is dropped; when either time is unknown (a process that could not be
  opened) nothing is compared.
- The Windows browser state is the last scan (at most about 2 s old with the sidebar shown), refreshed when an
  answer arrives; with the sidebar hidden, the scan starts when the browser opens.

## Not knowable on Windows (documented in README and DESIGN)

Which process is in front (a claude started and sent to the background still shows); a descendant whose parent has
ended (Windows keeps the dead parent's id in the child); a claude in another console window, in `wsl.exe` or over
`ssh`; the Anthropic desktop app named `Claude.exe` under the shell would count; a claude of another haetty instance
(its proxy folder differs) under the shell counts.

## Assumptions

- `QueryFullProcessImageNameW` and `GetProcessTimes` work on a same-user process with
  `PROCESS_QUERY_LIMITED_INFORMATION` (the daemon's list relies on both).
- Toolhelp lists a process's parent id as it was at its creation, so a child of an ended parent whose id was reused
  appears below the new owner of the id; the start-time rule drops it.
- The snapshot's cost (16-25 ms, PW3's measurement) stays on a worker thread; nothing was timed here.

## What the Windows PC runs

1. `tools\gate.ps1` (it builds, runs `fgwalk`'s tests and compiles `fgwin.rs`).
2. `scripts\e2e\windows\sessions.ps1` with a window: the two new checks (the browser state `integration off` within
   20 s of typing `...\bin2\claude.exe /k` into the cmd tab; Enter on it goes to that tab). Then by hand: the sidebar
   line in a cmd, a PowerShell and a Git Bash tab; a tab with `claude` through the proxy (no line); an npm
   `claude.cmd` outside the proxy (the line); the line going away when the claude exits (within about 2 s).
3. The snapshot's timing on the PC: the `haetty-fg` thread's duration for one scan with the usual load (about 400
   processes), and the UI's frame time while a scan runs (it should not change). Add a debug line for it only if the
   numbers look wrong; none was added here.
4. Frames: no reference frame shows the line (every scene sets `unintegrated: false`), and its look is the same code as
   on Linux, so no frame was recorded or changed. A new scene would be a protected change (a frame on both
   platforms) and is the person's decision.

## For the person

Nothing is blocking. Whether the `Claude.exe` desktop app and another instance's proxy counting is acceptable is a
judgement for the first real use.

## On current main, 2026-12-29 (Windows PC)

Branch `windows/2026-12-29-intoff-r`: `main` at `f3ff0553` with this branch merged in.

- New test `fgwin::tests::a_claude_below_a_shell_is_seen_while_it_runs_and_only_for_that_shell`: two real shells, a copy
  of `cmd.exe` named `claude.exe` started below one of them. It is seen for that shell only, and no longer once it ended.
- Run on Windows: `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --lib --bins`:
  every test passed but `reftest::reference_frames`, which fails on `main` too (33 `layout-*` frames not recorded for
  Windows yet).
- Not run: `sessions.ps1` (the state in the session browser's window), the time of a snapshot in a release build, the
  npm form of Claude Code (a `node` image).
- Fixed after a review: once the last plain local shell tab was gone, `fg_scan_tick` kept returning a time in the past, so
  the window's loop did not sleep while the sidebar showed. `next_look` never returns a past time; it has a unit test.

## The first run in a window, 2026-12-29 (Windows PC)

Branch `windows/2026-12-29-win-old3-fix`, release build.

- The window never showed the state: its tabs were attached without a process id, so `fg_targets` left every tab out, no
  scan started, and Enter on the conversation started a second claude. `haetty sessions` was right, since it takes the
  id from the daemon's list. Fixed by `windows/2026-12-29-window-pid` (`attach_local` takes the id from that same list;
  no protocol change). An ended tab is not looked at and keeps no mark.
- `sessions.ps1` picked the project's newest conversation after the claude had started, when that row no longer names
  its project, and so waited on the next one. It picks it before. Three runs: 49 passed, 0 failed each. The sidebar's
  line was seen in a picture of the window.
- The loop that did not sleep (`next_look`): with both plain shells of a window ended, 99.5 % of a core without that fix
  and 0 % with it, over 15 s; with the shells running 0.7 % and 0.5 %.
- With `claude-integration = false` haetty's proxy is not on `PATH`, so a claude there counts too. The line then gives
  "claude-integration is off" as its reason (approved by the person 2026-12-29); before, it gave PATH, an absolute path
  or an alias, which was wrong there. A tab made under the other value and attached again can still get the wrong
  reason: the daemon's list does not carry the value. By reading: a claude through the proxy never counts, also
  not `-p`, `mcp` or `remote-control`, because the proxy stays its parent and nothing below the proxy is looked at.
- Not run: the npm form (a `node` image), a tab with the real Claude Code.
