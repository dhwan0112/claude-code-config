# 2026-12-17: the first Windows install of 0.10.0, four defects

Branch `windows/2026-12-17-install` from `origin/main` at `2c90510`, on the Windows PC. The person installed 0.10.0
on this PC for the first time (2026-12-17 18:56, `tools\install-stable.ps1 haetty-v0.10.0`, not elevated) and opened
it from the Start menu; tabs and the prompt worked. Their list (`haetty-install-fix.txt`) named four defects, item 4
first. Every fix has a test that failed before it; nothing of the stable install was changed (only read: processes,
`%LOCALAPPDATA%\haetty\events.log`, `tabs\*.tsv`, `update\*`, the config, the Start menu shortcut, the PATH in the
registry), and no haetty process was ended.

| Item | Commit | Test (Windows, failed first, then passed) |
|---|---|---|
| 4 `--settings` after a prompt (protected area, approved for this item) | `5dfc519` | `proxy::tests::the_injected_settings_come_before_a_prompt_given_as_an_argument`; daemon `claude_reports_reach_the_client_and_gate_program_input`, `a_claude_started_by_its_versions_path_starts_and_gets_the_settings`; gui `tests/proxy.rs` `injects_the_settings_into_a_conversation_and_passes_the_rest`, `merges_the_users_settings_and_execs_the_real_claude` |
| 1 "claude: haetty-headless.exe is missing" | `91f9a7a`, and after the gate the order with the daemon's start | `app_sidebar::tests::the_proxy_is_missing_only_when_the_daemon_made_no_claude_in_its_folder`, `a_proxy_folder_the_daemon_makes_after_the_window_first_looked_is_seen` |
| 2 the first tab in `C:\WINDOWS\system32` | `6e7d354` | `config::tests::a_window_started_in_the_system_folder_opens_its_first_tab_at_home` |
| 3 the system PATH twice in a tab | `97efa79` | `config::tests::a_path_entry_given_twice_is_passed_on_once_in_its_first_place` |
| 4, follow-up: Windows fake claudes that were a copy of `powershell.exe` | `048e523`, `4ffdc9f` | gui `tests/orchestrator.rs` (failed in the gate after `5dfc519`, ok after); `lib.ps1`'s launcher compiled and started alone |
| the gate: R8's relay tests on Windows | `4b45fa0` | daemon `tests/relay.rs`, three tests (os error 32 every run, ok after) |

## 4. Claude Code 2.1.351 refuses `--settings` after a prompt

- Seen by the person: `claude "a prompt"` through haetty's proxy is refused with "Not starting: a file name may have
  added --settings. ... If you meant it, type it first."
- Cause: both places that add haetty's observing settings appended `--settings FILE` after the user's arguments:
  `haetty_cc::proxy::with_settings` (`claude` typed in a shell tab) and `Daemon::claude_args`
  (`crates/haetty-daemon/src/lib.rs`, a tab whose program is claude, and every orchestrator worker, whose task
  prompt is an argument). So every worker was refused too.
- Found on the way: with a `--` in the user's arguments the old order put haetty's `--settings` after it, where
  Claude Code reads it as text (the daemon test showed `[..., "--", "-p", "--settings", FILE]`); the integration was
  lost there even before 2.1.351.
- Fix: one function, `haetty_cc::settings::ours_first`, used by both: `--settings FILE` first, the rest in order. The
  user's own `--settings` is still taken out and merged into a file of its own (`split_user_settings`, unchanged),
  and the user's `--` and what follows stay last.
- Linux has the same code: For kramers.
- Follow-up found by the gate: test fakes made from a copy of `powershell.exe` started as `-NoProfile ... -File
  fake.ps1` refuse a leading `--settings` (PowerShell takes it for its own parameter). `tests/orchestrator.rs` and
  `scripts/e2e/windows/lib.ps1`'s `Fake-Claude` (used by `tabs.ps1`, `orchestrator.ps1`, `settings.ps1`) now use a
  compiled launcher that runs the script with every argument (`haetty_testkit::fake::named`, and the same in C#
  inside `lib.ps1`, with a six-hour limit for the waits check). A real claude is not affected.

## 1. "claude: haetty-headless.exe is missing" while the proxy worked

- Facts read: two programs, not one. `Win32_Process`: PID 121304 `...\Programs\haetty\current\haetty.exe daemon`
  (started 18:57:45; `events.log` `daemon_start pid=121304`), and PID 158448, the window (its title is this session's
  tab), whose image is `%USERPROFILE%\haetty-pw\wt-pw\haetty\target-win\stable-install\x86_64-pc-windows-gnu\dist\deps\haetty-1221ca881bb7652d.exe`,
  parent `sihost.exe`, started 18:58:24, command line the bare quoted path. `Get-Process` gives the same path. The
  installed `haetty.exe` is a copy (one link, `fsutil hardlink list`), not a link to that file.
- Why only the window: the window's check was `exe_path()` beside `haetty-headless.exe`; cargo writes
  `haetty-headless.exe` into `dist\`, not `dist\deps\`, so it failed for the deps copy. The daemon's
  `proxy_folder` made the same check on its own program (`current\`, where both files are) and passed:
  `run\bin\claude.exe` and `haetty.exe` (hard links of `haetty-headless.exe`), `haetty.path` naming `current\haetty.exe`.
- The candidates the person named: the `OnceLock` (no: the file was there the whole time); the daemon and window's
  `current_exe()` (yes, above); the junction (no: `current` is a junction to `0.10.0-04b1b9b1f1b4`, both files are
  behind it, and the daemon's path through it worked); v0.10.0 against main (no: `proxy_missing` is the same in both).
- Fix: the window asks what the daemon made, `<run dir>\bin\claude.exe` (`haetty_daemon::Config::default_for_user`'s
  run dir; `proxy_folder` fills it or removes the stale files when it cannot). The warning still shows only while the
  tab has no `claude` and the integration is on (`proxy_warning`, with its own test: the line goes once claude is
  seen in the tab).
- The order with the daemon's start (found after the gate, from a review): the daemon answers a window's `Hello`
  from the client's own thread as soon as it listens, and makes the proxy folder after that (`run_with`:
  `Listener::bind`, the accept thread, then `proxy_folder`, which reads both programs whole to compare them). A
  window that starts the daemon on a fresh install can draw before the folder is there; a cache of the first answer
  (the `OnceLock` the person named) would then keep the warning for good. `ProxySeen` keeps only "found" and looks
  again until then.
- What started the deps copy at 18:58:24 (the person's answers and the machine's own records, read only; the earlier
  text here, "the taskbar or Start's recent list tie the window's AppUserModelID to the program they last saw",
  is withdrawn, see the last point):
  - The person: they closed the first window themselves, and at 18:58:24 they started League of Legends, not
    haetty.
  - The order: the Start menu's `haetty.lnk` started `current\haetty.exe` at 18:57:45 (`UserAssist`, decoded), and
    that window started daemon 121304 (its parent, PID 310908, no longer runs). The deps copy started at
    18:58:24.87 (PID 158448, parent `sihost.exe`, the Shell Infrastructure Host of the sign-in at 15:01) and made
    its `cmd` tab at 18:58:25.03. The first window's tab was closed at 18:58:32.5; `session_closed` comes only
    from a window's `Close`, and closing a window closes its tabs (`close_window`), so the first window was still
    open when the copy started and was closed about 8 s later. Nothing in haetty restarted anything: its own
    restart paths (`updater::relaunch`, `restart_after_close`) start the program as their child, and the
    `update\up` file of 18:58:25 is the start mark every window of the "single" form writes (`mark_up`).
  - League of Legends: its Start shortcut (`League of Legends.lnk`, all users) has 6 launches; the shell keeps only
    the last time, 19:18:11, so an 18:58 launch leaves no trace there, and every Riot process running now started
    at 19:18 or later. A launch from that shortcut has `explorer.exe` as its parent; the deps copy had `sihost.exe`, so it was
    not a click on a Start shortcut. Nothing found ties the League launch to the haetty start, or rules it out.
  - The deps file was made at 18:56:48 by the stable install's own build (`dist\haetty.exe` is the same file, a
    hard link); before 18:58:24 it ran only as the installer's console commands (`--help`, `install-layout put`:
    no window, no shell). So no earlier window of that program existed for the shell to remember, and its entry
    in the Program Compatibility Assistant's store can be from its own start.
  - It is not a one-off. `UserAssist` holds a shell start of
    `C:\Users\Public\haetty-test-lpw6\gate-win\sizes\haetty.exe` (another worktree's gate copy) 3 times, the last at
    18:53:58.676, and the stable `events.log` has exactly three daemon starts today before the install: 15:11:53,
    18:48:22, 18:53:58. The gate only writes stripped copies there and never runs them (`tools/gate.ps1`, "sizes").
    Those starts ran a stray build as the stable instance (no `HAETTY_INSTANCE`), so they wrote the real stable
    state (`events.log`, `tabs`, `update\check` at 18:50:11) and restored the test tab below.
  - Windows Search indexes build and test copies of `haetty*.exe` under `C:\Users` and `C:\Users\Public` (`deps`
    files included; `Search.CollatorDSO`). Both strays were in the index before they were started: the deps copy
    from 18:56:55, the `sizes` copy from 06:50 that morning. A shell start recorded under the program's own path
    (not a `.lnk`), from `sihost.exe`, of the newest `haetty*.exe` each time fits a Start or Search result on an
    indexed file. That is a fit, not a finding: whether a search was open at 18:58:24 is not known.
  - Not established: what made the shell start the deps copy at 18:58:24. Excluded: haetty itself (it registers no
    notification, jump list or restart with the shell, and its restarts would have a haetty parent), the
    installer, a Start shortcut, the gate. The shortcut's AppUserModelID (below) is not shown to be the cause or
    the cure: a search result names a file, not an id. The person: waiting-for-person 9.
- Found on the way: the stable tab sets hold a test tab. `tabs\previous.tsv` (and so each start today, 18:48, 18:53,
  18:57:45: `session_created ... powershell.exe cwd=C:\proj`) is `powershell -File \tab.ps1 -Mode 3` in `C:\proj`,
  the shape of `soak.ps1`'s tab with an empty run folder: the 2026-11-07 incident (history/2026-11-06-07-stages-t-u-v.md,
  trial 3, fixed in `eab766f`) also wrote into the real state folder, and its first line in `events.log` is
  2026-11-07 10:45. Not changed here (the stable state is read only): waiting-for-person 9.

## 2. The first tab in `C:\WINDOWS\system32`

- Facts read: `events.log` `session_created 1a283704df5-2 program=C:\WINDOWS\system32\cmd.exe cwd=C:\WINDOWS\system32`;
  the tab set "last" holds that folder.
- Cause: a tab without a folder of its own takes the active tab's, else the window's `start_cwd`, which was
  `std::env::current_dir()`. The shortcut is right, but the window was not started by it (item 1): a program the
  shell starts that way inherits `System32`. The daemon adds no folder: the window sends every local tab's folder
  (`CreateSpec.cwd`); only without one would a session inherit the daemon's working folder (`Daemon::create`).
- Fix: `config::start_folder`: `%SystemRoot%`, its `System32` or `SysWOW64` become `%USERPROFILE%`; any other folder
  stays (`haetty` typed in a terminal keeps its folder; Linux has no `SystemRoot`). New tabs follow the active tab.
- The default shell: a tab without a program runs `%COMSPEC%`, else `cmd.exe` (`main.rs` `default_shell`; README
  lines 14 and 47-48). That is the intended default and there is no setting for it; PowerShell or Git Bash is a
  program named on the command line or in a saved tab set.
- Left as it is: a restored tab keeps its saved folder, so the person's "last" set still opens that tab in
  `System32` until it is closed.

## 3. The system PATH twice

- Facts read: the user PATH in the registry (`[Environment]::GetEnvironmentVariable("PATH","User")`) holds a copy
  of the machine PATH's entries, `C:\Python314\Scripts\` through `C:\Program Files\Cloudflare\Cloudflare WARP\`;
  Windows makes a process's PATH as Machine;User, so every program gets them twice. haetty passed it on as it came.
- Fix: `config::child_env` (the window's environment for a local tab or a worker) runs PATH through `path_once`: an
  entry seen before is dropped, the first stays in place, so what a name resolves to is unchanged. Windows compares
  without ASCII case and a trailing separator and takes the name in any case (`Path`); Unix compares exactly. Not in
  the daemon's `proxy_env` (the injected environment, protected): it starts from the PATH the window sent and puts
  the proxy folder first, as before.
- The registry was not changed; removing the copy from the user PATH is the person's (waiting-for-person).

## Gate

`tools\gate.ps1` (not elevated, logs `%PUBLIC%\haetty-test\gate-win`):

| Run | Commit | Result |
|---|---|---|
| 1 | `97efa79` | GATE fail=1 (test): `tests/orchestrator.rs` (item 4's fake, fixed `048e523`); three `tests/relay.rs` tests (os error 32, fixed `4b45fa0`); `reftest::reference_frames` (Windows frames main does not have) |
| 2 | `4b45fa0` | GATE fail=2 (test, waits): `lib.ps1`'s launcher waited without a limit (fixed `4ffdc9f`); `reftest::reference_frames` as before; `dispatchstate::tests::two_writers_at_once_lose_nothing_and_a_stale_lock_is_broken` (alone: 10 of 10 passed) |
| 3, final | `4ffdc9f` | GATE fail=1 (test), 20:30 to 20:46: 823 passed, 1 failed, `reftest::reference_frames` alone (20 frames missing, the 40 others identical) |

- `reftest::reference_frames` fails on every Windows gate of main until the owed frames arrive: 20 are missing
  (`workers-host`, `fleet-list`, `processes-*`, `remote-tab-*`, `message-log-remote`, `sidebar-narrow`, ...; HANDOFF's
  PW list). `windows/2026-12-17-pw6` adds fourteen of them (`b12f275`; its record says the gate fails without them).
  The 40 frames that exist were identical; nothing here changed a frame.
- After run 3, from a review: `ProxySeen` (item 1) and `soak.ps1`'s worker. Checked by the `haetty-gui` program's
  tests (all of them, Windows), the pre-commit checks and a PowerShell parse of `soak.ps1`, `lib.ps1` and
  `orchestrator.ps1`; not by a fourth gate run.

## For kramers

1. Item 4 is Linux too: `with_settings` and `claude_args` are shared code. kramers' stable 0.9.0 has the old order,
   so `claude "a prompt"` in a haetty tab there is refused by Claude Code 2.1.351 until a build with `5dfc519` is
   installed, and so is every orchestrator worker. The new proxy unit test runs on Linux.
2. Changed and not run here: `scripts/e2e/orchestrator.sh` line 42 (a worker's first arguments are
   `[--settings][FILE][haetty task t1: ...`; shellcheck is not installed on this PC) and
   `scripts/e2e/windows/orchestrator.ps1` (needs an idle desktop). `sidebar.sh` and `sidebar.ps1` only look for
   `--settings` anywhere and need no change.
3. The pre-commit hook does not work on the Windows PC: `tools/heavy.sh` calls `flock`, which Git Bash does not
   have, and waits (it waited 15 minutes here before it was stopped by its PID). This session ran the hook's checks
   itself instead: `tools/check-comments.sh`, `cargo fmt --all -- --check`, `cargo clippy --all-targets --target
   x86_64-pc-windows-gnu` with warnings failing, under `tools\heavy.ps1`'s slot. A proposal: `pre-commit.sh` uses
   `tools\heavy.ps1`'s slot on Windows (or skips the slot there).
4. A flake on Windows under load, not fixed here: `dispatchstate::tests::two_writers_at_once_lose_nothing_and_a_stale_lock_is_broken`
   (AD) failed twice in four full runs of the `haetty-gui` program (gate run 2, and the run after gate run 3, both
   times `commit_at` returned false at `dispatchstate.rs:513`); alone it passed 10 of 10. `commit_at` is false from
   three places, and no run here named which: `dispatchstate::lock` returns `None` on any error but `AlreadyExists`,
   and on Windows `create_new` on a lock file whose delete is still pending fails with access denied
   (`STATUS_DELETE_PENDING`), the case PW5's M1 fixed for the lessons lock (`4888237`); `save_at`'s write and
   rename; or the 3 s lock limit (`LOCK_TRIES` x 20 ms) under the gate's load. The way `4888237` was found would
   settle it: a temporary label on each step, the test alone a few hundred times under load.
5. `tests/relay.rs` (R8) had not run on Windows: its `fake_claude` rewrote a running `claude.exe` (`4b45fa0`).
6. HANDOFF's PW list was not changed here: the always-read text had 5 bytes left of its 24,000 (`tools/check-docs.py`).
   A line for it, when merging: "Install (2026-12-17): items 1-3 in a window (the sidebar line, the first tab's
   folder from Start, PATH once); the window scripts with `lib.ps1`'s new fake claude; waiting-for-person 9."
7. Item 3 is Linux too: `child_env` drops an exact repeat of a `PATH` entry there (no case folding, no trailing `/`
   rule); a tab's `PATH` with a repeat changes, what a name resolves to does not.
8. Searched for the argument order (item 4) beyond the tests that failed: `scripts` and `tools` for `--settings`
   in any quoting, reads of a fixed position (`head -1`, `tail -1`, `[0]`, `[-1]`) and Unix fakes that are a system
   program. Every other check looks for `--settings` anywhere or drops it; `coordinator.sh` line 47 matches
   `[--model][haiku]` anywhere in the line; the `rec.py` fakes put their own fixed arguments before `"$@"`;
   `sessions.sh`'s `bin2/claude` (a copy of bash) is typed by hand, not started by haetty. `soak.ps1` was the one
   Windows script that started `bin\claude.exe` with switches of its own (`-NoProfile ... -File worker.ps1`), which
   `lib.ps1`'s new launcher would have passed to `fake.ps1`; it now writes its worker as `fake.ps1`. Not run here (a
   soak needs an idle desktop).
9. Not verified anywhere: a real Claude Code 2.1.351 with the new order. A real run needs the person's approval
   (CLAUDE.md); none was approved for this list.

## After the person's answer: the shortcut's AppUserModelID

The person: take the session's recommendations for the open decisions, and leave what only they can do as a list
(waiting-for-person 9).

- `tools/windows-shortcut.ps1` (new): sets and reads `System.AppUserModel.ID` on a `.lnk` through the shell's
  property store (C# by `Add-Type`; PowerShell 7 and 5.1). `install-stable.ps1` gives `haetty.lnk` the stable
  window's id, `io.github.dhwan0112.haetty`, after it saves the shortcut. A Rust test,
  `product::tests::the_windows_installer_gives_the_start_menu_shortcut_the_stable_windows_app_id`, holds the
  installer's and its self-test's id equal to `product::APP_ID`.
- `test-install-stable.ps1` checks the id, and takes `-TargetDir`: the default cargo cache,
  `target-win\stable-install`, holds the deps copy that runs as the person's window, so the runs here built into
  `target-win\install-test` instead.
- Failing first: `test-install-stable.ps1 haetty-v0.10.0 HEAD -TargetDir ...`: 21 passed, 1 failed
  ("shortcut AppUserModelID: []"); the Rust test failed. After: 23 passed, 0 failed (the real `Programs\haetty`,
  Start menu and user PATH unchanged, its own check); the Rust test passed. The real `haetty.lnk` read afterwards:
  written 18:56:50, no id, target `current\haetty.exe`.
- Not verified: that the taskbar then relaunches through the shortcut (needs the person's install and a window).
- Corrected after the person's later answer (League of Legends at 18:58:24): `9e87e1f`'s message says the taskbar
  and Start tie a window's id to the program they last saw with it. No window of the deps program existed before
  18:58:24 (above), so that reasoning does not explain this start. The change stays for what it does: the Start
  entry and the window are one app to Windows (at 18:56:53 the shell registered `haetty.lnk` under the id
  `...\current\haetty.exe`, its path, while the window says `io.github.dhwan0112.haetty`).

## Choices made

- Item 4: `ours_first` in `haetty_cc::settings`, so the proxy and the daemon cannot differ again.
- Item 1: the window reads the daemon's folder instead of looking beside its own program; a protocol field
  ("proxy made") would be exact but is a protocol change for one line of text.
- Item 1, after the gate: keep only "found" (`ProxySeen`) rather than look on every draw; while the folder is
  missing the window looks on each sidebar draw, which is the rare case.
- Item 2: only `%SystemRoot%`, `System32` and `SysWOW64` count as "inherited", not every folder under `%SystemRoot%`.
- Item 3: dedup in the window, not in the daemon's protected `proxy_env`; Unix compares exactly (no case folding,
  no trailing-slash rule), so nothing there changes but an exact repeat.
- The shortcut's AppUserModelID: first a proposal (waiting-for-person 9); the person then said to take the
  session's recommendations, so `install-stable.ps1` sets it (above). It is not shown to be the cause of, or the
  cure for, the start at 18:58:24.
- The search index route: written as a proposal (waiting-for-person 9), not built, since the cause is not
  established.

## Not verified

- No haetty window was started from these builds (the person's stable window hosts this session), so items 1-3 are
  shown by unit tests only, not on the screen.
- What started the deps copy at 18:58:24 (item 1, above: not the person, not haetty; a search result fits).
- The shortcut's id on the person's machine and the taskbar's relaunch after it (the person's next install).
- Real Claude Code 2.1.351 (item 4).
