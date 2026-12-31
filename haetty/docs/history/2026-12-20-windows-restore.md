# 2026-12-20: a restored cmd tab lost its Claude Code conversation; a stray build updated itself

Branch `windows/2026-12-20-restore` from `origin/main` at `d420be3`, on the Windows PC. The person ran `haetty` in a
PowerShell whose folder was `C:\Windows\System32`. The four tab names came back, but tab 1 opened as an empty `cmd`
prompt instead of its Claude Code conversation, and the sidebar said "claude: haetty-headless.exe is missing".
Nothing of the stable install or state was changed (read only: processes, `%LOCALAPPDATA%\haetty\events.log`,
`tabs\*.tsv`, `update\*`, and a file list of the stray copy's `deps` folder); no haetty process was ended or
signalled, and nothing was started from the stray copy or its `.new` file.

| Item | Commit | Test (Windows) |
|---|---|---|
| A tab resumes in claude's folder | `acc950a` | `haetty-cc` `resume::tests::a_conversation_is_found_in_the_folder_claude_ran_in_when_the_tab_saved_another`; `haetty-gui` `tabsets::tests::a_cmd_tab_whose_claude_ran_in_another_folder_resumes_there` |
| A cargo artifact under `target-*` or in `deps` is a dev build | `8e956b1` | `haetty-update` `layout::version_tests::a_cargo_artifact_in_any_target_folder_or_in_deps_is_a_dev_build` |
| After a review: the save follows `restore-claude`; the folder is looked for only in a transcript's first MiB | the commit that adds this row | none new; `tabsets` and `haetty-update` rerun |

## Facts read

- `tabs\previous.tsv`, tab 1: name "haetty Windows 로고·아이콘 반영", folder `C:\WINDOWS\system32`, program
  `C:\WINDOWS\system32\cmd.exe`, Claude Code session `b080398c-...`, claude's arguments
  `--dangerously-skip-permissions`. Tabs 2 and 3 also have session ids, every folder is `System32`. Their transcripts
  are under `~\.claude\projects\C--Users-<user>-haetty-pw-wt-pw\` and `~\.claude\projects\C--Users-<user>\`: claude ran
  in a folder the person had `cd`'d to inside `cmd`, not in `System32` (only file names were listed).
- The window is PID 411584, image
  `%USERPROFILE%\haetty-pw\wt-pw\haetty\target-win\stable-install\x86_64-pc-windows-gnu\dist\deps\haetty-1221ca881bb7652d.exe`
  (0.10.0), parent PID 158448, started 13:33:00. 158448 was the window of the same stray copy since 2026-12-17 18:58
  (that day's record, item 1). The daemon is still PID 121304 (`Programs\haetty\current\haetty.exe`, 2026-12-17).
- `events.log`: the four sessions of 158448 closed at 13:32:44.58-.60; four `cmd.exe` sessions created at
  13:33:00.59-.91; `claude_started ... via=proxy` in the fourth at 13:34:45.
- `update\check`: written 13:32:38, `latest=0.11.0`, `note=0.11.0 available`. `update\up` 13:33:00, `name=single`. No
  `pending` file.
- In the stray copy's `deps` folder: `haetty-1221ca881bb7652d.exe` (8,131,072 bytes, written 2026-12-17 18:56:48) and
  `haetty-1221ca881bb7652d.exe.new` (8,514,048 bytes, written 13:32:41, its creation time 2026-12-17 18:56:48), no
  `.old`.

## Cause 1: a cmd tab saves where it started, and restore looked only there

- `Win::saved_tab` saved `Tab::place()`: the folder the program reported by OSC 7, else the folder the tab was started
  in. `cmd.exe` reports none, so a `cmd` tab is saved with its starting folder, here `System32` (the window had been
  started there; `config::start_folder` maps `System32` to the home folder for new tabs since `6e7d354`, but a
  restored tab keeps its saved folder).
- `Win::open_saved` types `claude --resume ID` into a restored shell tab only when
  `haetty_cc::resume::transcript_exists(saved folder, ID)`, i.e. the transcript is under
  `projects\<project key of the saved folder>`. Claude Code keys the transcript by the folder claude ran in, so the
  check failed, nothing was typed, and the tab opened as a bare `cmd` prompt in `System32`. The name came back because
  names are saved apart from the conversation.

## Fix 1

- On restore (works for tab sets saved before this fix, the person's included): `tabsets::shell_resume` asks
  `haetty_cc::resume::folder_in(projects, saved folder, id)`: the saved folder when the transcript is under its key;
  else `<id>.jsonl` in any project folder, and the folder named by the first `cwd` in that transcript whose project
  key is that project folder's name and which is a folder now (`transcript_folder`; at most the first 8 MiB, lines
  over 1 MiB skipped). The tab opens there and the resume line is typed. No transcript, or claude's folder gone: the
  tab opens in its saved folder as a plain shell, as before. A set saved by this build names claude's folder as the
  tab's folder, so when that folder is gone the tab is skipped like any tab whose folder is gone (`open_saved`'s
  rule, unchanged).
- On save: a shell tab whose claude reported its transcript (`ClaudeInfo::transcript`, from the hooks) saves claude's
  folder (`Tab::learn_claude_folder`, read once per transcript with `transcript_folder` when Claude Code's state
  changes, again only while no folder was found, the file grew and it had at most 1 MiB at the last look:
  `CLAUDE_FOLDER_TRIES`), not `place()`, while `restore-claude` is on (off: `place()` as before). The tab set's format
  is unchanged, so 0.10.0 restores such a set too.
- Not changed: a tab whose program is `claude` (it starts in its saved folder, which is claude's), remote tabs, the
  daemon, the protocol.

## Cause 2: the stray copy took itself for a single-file install and updated itself

- `haetty_update::layout::detect` called a path a cargo build only when a component exactly `target` is followed by
  `debug`, `release`, `dist` or a target triple. `target-win\stable-install\x86_64-pc-windows-gnu\dist\deps\` has no
  `target`, so the stray copy was `Form::Single`: a self-updating install.
- What happened at 13:32 (from the files above and the code; the window keeps no log): the window's update check
  found 0.11.0 (13:32:38); "Download and install" (the settings panel, a person's key only) staged 0.11.0 as `.new`
  and swapped it in (`layout::replace_single`, 13:32:41); "Restart" or "Roll back" (the only two ways to
  `restart_after_close`, both a person's key in the panel) closed the window's tabs (13:32:44), and
  `updater::restart_after_close` waited the full 15 s for the daemon, which kept running, then started the program
  from the same path (13:33:00, parent 158448). The `.new` file of 13:32:41 holding 0.11.0 under the name `.new`,
  with the old file's creation time and no `.old` left, is what `rollback_single` leaves (the new file is renamed back
  to `.new`, `.old` back to the program; NTFS gives a name reused within seconds the creation time of the file that
  had it). Which rollback ran, from the command line and 0.10.0's code (`git show haetty-v0.10.0:...`): the window's
  command line starts with `"\\?\C:\...`. A restart (`launcher` -> `product::exe_path()`, `current_exe()`, and
  158448 was started by its plain path, 2026-12-17 record) and the person's "Roll back" both start the plain path;
  only `restart_after_close`'s own rollback starts `Form::Single`'s `exe`, which `detect` canonicalised
  (`\\?\`). So the person pressed "Restart", the 0.11.0 program started and ended before its window was up (no
  `up` of its own, so `take_up` was false), `restart_after_close` rolled back and started 0.10.0: PID 411584. The
  note it wrote (`update\note`) is gone, as the window takes it at its start (`take_note`). Why 0.11.0 ended is not
  established; a fit: the 0.10.0 daemon (protocol 29) still ran after the 15 s, and a 0.11.0 window (protocol 31)
  refused by it ends at its start (`App::resumed`'s connect error). If so, the person's own 0.11.0 update would end
  the same way while that daemon runs (CHANGELOG 0.11.0 says both must be updated together).
- The PowerShell `haetty`: `Programs\haetty\current\haetty.exe` is the `haetty` on `PATH`; no window of it runs now and
  `events.log` has no session of it, so what it did is not established. The window the person saw is the stray copy's
  restart above.
- The sidebar line "claude: haetty-headless.exe is missing" is 0.10.0's check beside the window's own program; main
  reads the daemon's `<run dir>\bin\claude.exe` since `91f9a7a` (2026-12-17, item 1), so a window of main does not
  show it here.

## Fix 2

- `detect`: a folder `target` or `target-*` with `debug`, `release`, `dist` or a target triple anywhere below it
  (`cargo_build`), or a file `NAME-<16 hex digits>` in a folder `deps` (`cargo_deps_copy`), is `Form::Dev`: never
  updated. The person's stray window keeps running 0.10.0 as it is; only a build of this branch reads the new rule.

## Tests

All on the Windows PC, `tools\windows-env.ps1` loaded (`Set-HaettyBuildEnv`, target `x86_64-pc-windows-gnu`, target
dir `target-win` of this worktree), `Enter-HaettyTestEnv` with `HAETTY_TEST_TMP=C:\Users\Public\ht-rst` (the run's
own `LOCALAPPDATA`, `APPDATA`, `USERPROFILE`; no `claude` on `PATH`), each run under `tools\heavy.ps1`'s slot.

| Run | Command | Result |
|---|---|---|
| with the fix | `cargo test --target x86_64-pc-windows-gnu -p haetty-cc --lib resume`; `-p haetty-update --lib layout`; `-p haetty-gui --bin haetty tabsets` | 5, 4 and 5 passed, 0 failed |
| the old behaviour (the search in `folder_in` and the new `detect` rule taken out, tests kept) | the same | the three new tests FAILED (`folder_in` and `shell_resume` gave `None` for the person's case; `detect` gave `Single` for the `deps` copy), every other one passed |
| the crates whole | `cargo test --target x86_64-pc-windows-gnu -p haetty-cc --lib`; `-p haetty-update --lib`; `-p haetty-gui --bin haetty` | 130 passed; 21 passed; 456 passed, 2 failed, 12 ignored |
| after the review's change | `-p haetty-update` (all targets); `-p haetty-gui --bin haetty tabsets`; the dispatchrun test alone, then with `C:\Program Files\Git\usr\bin` first on `PATH` | 21 + 5 passed; 5 passed; FAILED ("program not found"), then passed |

- The two failures of `haetty-gui` are not from this change: `reftest::reference_frames` (Windows frames main does
  not have, `workers-held.ccrf` first; as in every Windows gate since 2026-12-17) and
  `dispatchrun::tests::a_runner_that_hangs_is_given_up_through_the_real_limit_and_reads_as_one_reason` (AD; it starts
  `sh -c "sleep 5"`, and the test environment's `PATH` has no `sh`: "program not found" instead of "no answer in
  0 s"; with Git's `usr\bin`, which has `sh`, first on `PATH` it passes). Neither file is touched here, and
  `origin/main` has 60 Windows frames and no `workers-held.ccrf` (`git ls-tree`); not rerun on `origin/main` itself.
- `cargo fmt --all -- --check`, `tools/check-comments.sh` (0 comments in 472 files) and `python tools/check-docs.py`
  (0 problems) passed; `tools/hooks/pre-commit` (comments, fmt, clippy `--all-targets` for `x86_64-pc-windows-gnu`
  with warnings failing, under `tools\heavy.ps1`'s slot) passed for both code commits; it no longer hangs on this PC.
- `tools\gate.ps1` was not run (20+ minutes; another agent builds on this PC meanwhile).

## Choices made

- Restore searches the project folders by id rather than trusting the saved folder: it repairs tab sets already
  saved (the person's), at the cost of one `is_file` per project folder for a shell tab whose transcript is not where
  it was saved.
- The folder comes from the transcript's own `cwd`, accepted only when its project key is the transcript's project
  folder name and it exists; Claude Code's key loses characters (`project_key`), so the name alone cannot give the
  folder.
- Save writes claude's folder into the existing `cwd` column instead of a new column: older versions read it as the
  tab's folder and resume there; `not_live` matches a tab with a session id by the id, not the folder.
- A shell tab whose claude ended and whose shell then moved elsewhere is saved in claude's folder: the restore resumes
  the conversation, as it already did, and needs that folder.
- `detect`: any `target-*` folder above a build folder, and `deps` with a hashed name, count as a cargo build; an
  install under such a path (unlikely) is refused updates with "a cargo build: not updated". `install-layout` and the
  installers do not call `detect`; `scripts\e2e\windows\update.ps1` copies its programs into its run folder, so its
  "single" case is not a cargo path.
- Save follows `restore-claude`: with it off nothing is resumed, so a tab keeps the folder it reported, as before.
- The 0.11.0-ends-at-restart finding is reported, not fixed: the restart and rollback code is the person's update
  path, and the cause is a fit only.

## Not verified

- No haetty window was started from these builds (the person's window hosts this session): the restore is shown by
  unit tests of the decision (`shell_resume`, `folder_in`), not on the screen; `Tab::learn_claude_folder` and the
  save path are not covered by a test (they need a window and a hook-reporting claude).
- The person's real transcript was read only for its first `cwd` (PowerShell, the field only): tab 1's
  `b080398c-....jsonl` has it on line 7, `%USERPROFILE%\haetty-pw\wt-pw`, whose project key is the transcript's
  folder name and which exists, so `folder_in` would open tab 1 there. Not run through haetty's own code on that
  file. Claude Code's key for folders whose key it shortens (long paths) is not handled: such a tab opens as before.
- Why the 0.11.0 program ended at 13:33:00 (a fit above), and what the PowerShell `haetty` did.
- The Linux side (not run here): see below.

## For kramers

1. The changed code is shared. On Linux a shell tab with OSC 7 (zsh, bash) now saves claude's folder while
   `restore-claude` is on, which differs from its OSC 7 folder only when the shell left claude's folder after claude
   ended; restore searches the project folders when the transcript is not under the saved folder. The new tests are
   not `cfg`-limited; clippy for Linux (`clippy-linux`) was not run here.
2. `detect`: Linux builds into `target-native` (the gate) or other `target-*` folders are now `Dev` too.
3. The hooks are not installed in this worktree: `tools/hooks/pre-commit` and `tools/stage/msg-check.sh` were run by
   hand; the pre-push checks and `tools\gate.ps1` were not run.

## 2026-12-22: the person's report again, and a window run

The person reported on 2026-12-22 that a reopened window still brings back no Claude Code conversation in its `cmd`
tabs ("대화만 안 돌아와": the tabs come back, the conversations do not). Read only, nothing changed or signalled:

- The window and its daemon are the installed 0.11.0 (`d420be3`, started that day). This branch is not in 0.11.0 nor
  on `main` (`4095b9a`).
- The person's `tabs\previous.tsv`: four `cmd.exe` tabs, every one saved with the folder `C:\WINDOWS\system32`; three
  carry a Claude Code session id. Each of the three transcripts lies under the project folder of another folder (a
  worktree, the home folder), whose first `cwd` line names that folder (the `cwd` field only was read). That is Cause 1
  exactly: 0.11.0 looks for the transcript under `System32`'s project key, finds none and types nothing.

New: `scripts/e2e/windows/restore-cmd.ps1` (no key sent; a dev instance in the run folder; `docs/code/scripts-e2e-windows.md`),
the person's case and its neighbours in one tab set: a `cmd` tab saved in `System32` whose claude ran in `proj a`, one
saved in its own claude's folder, a plain one, one whose claude folder is gone; the window started in `System32`,
checked at the first start and again after the window and its daemon ended.

| Build (release, `x86_64-pc-windows-gnu`) | Runs | First start | After the daemon ended |
|---|---|---|---|
| `main` `4095b9a` | 3 | the System32 tab: no conversation (3 of 3); the others pass | the same (3 of 3) |
| `windows/2026-12-22-check` `7d73e4e` with this branch merged (not committed; conflicts in `app.rs`, two constants side by side, and `CHANGELOG.md`, both sections kept) | 5 after the fix below | 15 of 15 checks, 5 of 5 | 15 of 15 |

- What the table's rows mean for each case the person named: a `cmd` tab whose claude ran after a `cd` elsewhere
  (row "System32 tab"): fixed by this branch, broken on `main`. In its own folder: works on both. A plain `cmd` tab:
  reopens in its folder on both. Several tabs: names, order and count come back on both. Closing the window and
  reopening after the daemon ended: as at the first start, and the tab set this branch saves names claude's folder for
  the System32 tab. A window started from a `cmd` in `System32`: the run's window starts there.
- On the way, two of the first five runs on the merged build failed at the first start only. The script's new `DIAG`
  lines showed the reason was the test: the tab's claude was running, but the fake's append to the shared
  `claude-starts.log` failed with an `IOException` (two restored tabs start their fakes about 80 ms apart). `lib.ps1`'s
  fake now tries the append again for up to a second; then 5 of 5 runs passed.
- Unit tests on the merged tree (Windows): `-p haetty-cc --lib resume` 5 passed, `-p haetty-gui --bin haetty tabsets`
  5 passed, the whole `haetty-gui` bin 509 passed and 1 failed (`reftest::reference_frames`, frames owed on `main`, not
  this branch), clippy `--workspace --all-targets` and fmt clean. `-p haetty-update --lib` alone did not compile: a
  `main` fault (AR1 took away the feature `Win32_Security` that `CreateFileW` needs), fixed on
  `windows/2026-12-22-check` (`58792dc`).

Not verified: a real Claude Code (the fakes are told their conversation by a `statusline` report); the save path with
a person typing `cd` and `claude` into a `cmd` tab (`Tab::learn_claude_folder` with real hooks); the person's own tab
set through these builds; Linux (kramers' gate, as above).

Merge: this branch's four commits and the one that adds this section, on top of `main`, together with or after
`windows/2026-12-22-check`. The conflicts are the two above, both mechanical.
