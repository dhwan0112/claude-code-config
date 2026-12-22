# 2026-12-22: the Windows PC's check of main 4095b9a and the unmerged Windows branches

The person asked on 2026-12-22 for the overdue Windows checks on the Windows PC: main, AR4's `f` on the Hosts screen,
then the unmerged `windows/*` branches one by one on top of main, fixes on `windows/*` branches, this record. During
the work they reported that a reopened window still brings back no Claude Code conversation in its `cmd` tabs, so the
restore branch went first (its own record, `2026-12-20-windows-restore.md`, has that part). Branch of this record:
`windows/2026-12-22-check`, from `origin/main` `4095b9a`. Nothing was merged into `main`; the stable install, the
person's windows and daemon and their tab sets were only read. Every window run: a dev instance in a run folder of
`C:\Users\Public\haetty-test-*`, only while the desktop had been idle for 120 s or more.

## The branches (`git merge-tree` against `origin/main` `4095b9a`)

| Branch | Tip | State | Against main | Result here |
|---|---|---|---|---|
| `windows/2026-12-22-check` | this record's commit | new | clean (from main) | see "Main" below |
| `windows/2026-12-20-restore` | `a355b9f` | unmerged | conflicts: `app.rs` (two constants), `CHANGELOG.md` | passes; merge |
| `windows/2026-12-21-df4` | `baa73fb` | unmerged | clean | passes; merge (frames below) |
| `windows/2026-12-21-profiles` | `5935d72` | unmerged | conflict: `CHANGELOG.md` | passes what runs here; merge |
| `windows/2026-12-20-updrestart` | `f4c5926` | unmerged | clean | passes; merge |
| `windows/2026-12-20-icon` | `a362cef` | unmerged | conflict: `waiting-for-person.md` | not checked: another session works on it |
| `windows/2026-12-20-shell` | `c7a423f` | superseded by profiles | conflict: `CHANGELOG.md` | never merge (HANDOFF) |
| `windows/2026-12-18-tn` | `e96974c` | unmerged | conflicts: `CHANGELOG.md`, `2026-12-17-windows-left.md` | not run |
| `windows/2026-12-19-sshlink` | `3a3d166` | unmerged | conflicts: `hosts.rs`, `CHANGELOG.md`, `2026-12-17-windows-left.md` | not run |
| `windows/2026-12-19-choices` | `5bc95c9` | unmerged | conflicts: `app.rs`, `CHANGELOG.md` | not run |
| `windows/2026-12-19-intoff` | `700c7ba` | unmerged | conflicts: `CHANGELOG.md`, `HANDOFF.md` | not run |
| `windows/2026-11-17-fixes`, `-ph-fixes` | `9a20c51`, `b905c21` | unmerged, old | conflicts (frames, scripts) | not run; probably overtaken |
| `-12-02-pw` to `-12-18-parity` (13 branches) | | merged | | |

## Main (`4095b9a`) and the fixes on this branch

`tools\gate.ps1` on `4095b9a`: `GATE fail=3` (test, e2e counters, test-check-e2e-counters), 1034 s. None is a
Windows behaviour of haetty; each is fixed here except the frames:

| Finding | Fix | Commit |
|---|---|---|
| `forward::tests` (2) and `hostview::tests::f_forwards...` (AR4H) expect the line without `-F`; the Windows test environment sets `HAETTY_SSH_CONFIG`, so `-F <file>` leads | the tests put `hosts::config_args()` in front | `e552324` |
| `relay::tests`: tests side by side met each other's daemons (`\\.\pipe\haetty-test-near-<pid>` in every test) | the test folder's name in the sub-folder, so each test has pipes of its own; 7 passed in each of 5 runs | `e552324` |
| `check-e2e-counters`: `$p` (`dispatch.ps1`) and `$f` (`remote-messages.ps1`) at script scope | renamed | `e552324` |
| `cargo test -p haetty-update` alone: E0432 `CreateFileW` (AR1 took away the `Win32_Security` that `haetty-cc` brought) | the feature in `haetty-update`'s windows-sys | `58792dc` |
| `sidebar.ps1` 17 passed, 4 failed (passed 21 of 21 on 2026-12-17): a run started from a Claude Code inside a stable haetty tab inherits `HAETTY_PROXIED` and friends, and the dev proxy skips `--settings` | `Initialize-HaettyGuard` clears them; 21 of 21 after | `351ac8d` |
| `reftest::reference_frames`: 12 Windows frames owed (below) | recorded; committed after the person's approval | `616739b` |
| AR4's `f` on the Hosts screen had no Windows e2e | `ssh.ps1 -Window` step, `Start-TestSshd -LocalForward`; run in a window on this branch's build: 70 passed, 0 failed (ssh got `-F`, `-L <lp>:127.0.0.1:<rp>`, `test-a`; a page through the forward) | `7d73e4e` |

After the fixes, on this branch: the `haetty-gui` bin 508 passed, 1 failed (frames); with the frames of scratch,
every one identical. Clippy (`--workspace --all-targets`, Windows) and fmt clean.

## The Windows reference frames (protected: recorded, then committed on approval)

Recorded with `HAETTY_UPDATE_REFERENCE=1` and `HAETTY_REFERENCE_DIR` on a copy of `tests/reference` outside the
repository, then checked with the copy (70 frames identical). Exactly these 12 differ from the tree:
`workers-held` (D1), `hosts-overlay` and `hosts-ts-row` (AR4H's keys line, 649 pixels each, as on Linux),
`diff-syntax-haetty-classic`, `-ibm-5153-cga`, `-ibm-5153-cga-black` (DF1), `diff-dock`, `-stacked`, `-narrow`,
`-haetty-classic`, `-ibm-5153-cga`, `-ibm-5153-cga-black` (DF2). Against the Linux frames, cell by cell (ink and
background per 10x20 cell): 0 cells differ in each of the 12. They waited for the person's approval phrase for a
commit of their own (CLAUDE.md, protected areas); see the next section.

### Committed after the person's approval (2026-12-22)

The person approved the 12 frames ("승인", then "Windows 기준 화면 12장의 커밋을 승인합니다. 범위는 ... 그 12장뿐입니다").
Before the commit: the copy outside the tree differed from `crates/haetty-gui/tests/reference` in exactly these 12
files (`diff -rq`, nothing else), and each still differed from its Linux frame in 0 cells. Commit `616739b`
(protected area, approved), the 12 files only. After it: `reftest::reference_frames` 1 passed, 0 failed (47 s run).
`tools\gate.ps1` on `616739b`, first try: stopped, not finished. Claude Code ended it after fmt and the Windows
release build because the PC was low on memory while the person used it.

The person then asked (2026-12-22) that the Windows PC never wait for an idle desk and run its checks lightly
instead. `tools\gate.ps1 -Light` (this branch) runs the same steps with the same criteria at below-normal priority,
2 cargo jobs and 2 test threads. On `ec2831b` plus that change:

| Gate step | Result | How |
|---|---|---|
| fmt, build windows release, build native-only, clippy windows, clippy linux | passed | `-Light`; the first light run was stopped during the test build, again for low memory, after these passed |
| test (native) | passed: 924 passed, 0 failed, 13 ignored | one package at a time, 1 job, 1 test thread, the gate's test environment and judging (a scratch copy of the step); `haetty-gui` 579 passed in 642 s |
| no comments, waits, build shape, docs, self-tests, test portability, frames on both sides, test-guard self-test, worktree claim, claude guard, e2e counters, test environments, idle time, sizes, linkage | passed | `-Light -NoTest`: `GATE fail=0`, 728 s |

Not the same as one gate run: the tests ran package by package (`cargo test -p`), so features were unified per
package, not across the workspace. Window e2e scripts are no part of the gate and none ran in this light check
(they take the focus and type keys).

## Each branch

- **restore** (`a355b9f`): the person's case (cmd tabs saved in `System32`, transcripts elsewhere) is restored by
  the branch and not by main, in a window (`restore-cmd.ps1`: main 3 runs of 3 fail, the branch 5 of 5 pass); details
  in its record.
- **DF4** (`baa73fb`, merged locally onto `7d73e4e`, Rust unchanged): `diff.ps1` 30 passed, 0 failed (the five-view
  cycle, `diff-syntax = on`: 18773 -> 21060 non-grey pixels); `diff-dock.ps1` 16 passed, 0 failed (198x30 -> 98x30,
  one resize each way, window CPU 0 % and 0.31 % while polling, a change outside the hooks within one poll, the
  overlay at 200 columns); the nine DF frames above. Not run: the remote case through `ssh.exe` to a Linux host (no
  real device is reached from here), the person's look (person-checks 38, 39).
- **profiles** (`5935d72`, merged locally onto `58792dc`, `CHANGELOG.md` both sections): unit tests 43 (shells,
  newtab, profiles, `System::run` with `cmd /c` and `ping`) and the whole bin 522 passed; `newtab-program.ps1` 11 of 11;
  `profiles.ps1` 9 of 9 (this PC: cmd, powershell, pwsh; `wsl.exe -l -q` 686 ms, no distribution, no prompt; all
  profile keys 4846 ms); `title-save.ps1` 10 of 10; `sidebar.ps1` as on main (the guard fix); `restore-cmd.ps1` not run on this merge (the script is on the restore
  branch only). Not seen: Git Bash in the
  list (the test environment moves `ProgramFiles` into the run folder, so neither the script nor haetty sees Git; the
  finder's unit tests cover it), the run list's items 2-9 and 11-18 that need a person, other PCs, an IME or another
  keyboard layout, or watching the screen.
- **updrestart** (`f4c5926`, merged locally onto `351ac8d`): `daemon::a_reporter_kept_after_its_client_is_dropped_
  lets_the_idle_daemon_end` 3 runs of 3, `--test daemon` 16 passed, `haetty-proto` 23 passed.
- **icon**: a session named for it ("haetty Windows 로고") was started on this PC a minute before this one and holds
  its worktree; not touched.

## Choices made

- Trial merges onto main were made in a scratch worktree and never committed or pushed (except two local merge
  commits of clean merges, never pushed); each branch is reported against its own tip.
- The frames stay out of the tree: recording them is the Windows PC's work, committing them is the person's approval.
- The inherited variables are cleared in the guard, not in each script: every PowerShell test path passes it.

## For the person

1. Done: the 12 frames were approved and committed (`616739b`).
2. `remote-messages.ps1` (a window script: it takes the focus and types keys, so the light checks leave it out): run
   it when a window run suits you.
3. DF: the docked panel and the syntax colours with a real mouse at the display's own scale (person-checks 38, 39).
4. Profiles: Ctrl+Shift+digit with the Korean IME on; whether a console window flashes at start and on the settings
   screen; Git Bash in the list on a real profile.
5. Your own window keeps losing the conversations of `cmd` tabs until the restore branch is merged and released.

## For kramers

Merge, each after its Linux gate, check-range and run-all, on the person's word: `windows/2026-12-22-check`
(5 commits and this record), `windows/2026-12-20-restore`, `windows/2026-12-21-df4`, `windows/2026-12-21-profiles`
(not `-shell`), `windows/2026-12-20-updrestart`. Conflicts: `CHANGELOG.md` everywhere (keep both sections), `app.rs`
for restore (keep both constants). `e552324` lengthens the relay tests' Unix socket path
(`<run>/relay-two/relay-two-near/rt/daemon.sock`): check it against the 108-byte limit on Linux (not run here).
