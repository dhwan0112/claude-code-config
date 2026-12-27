# 2026-12-20: Windows, "the haetty logo is not on the taskbar"

Branch `windows/2026-12-20-icon` from `origin/main` at `d420be3`, on the Windows PC. The person's report: the taskbar
shows a generic terminal icon (a black background with `>_`) instead of the haetty logo. Checked: the exe's icon
resource, the Start menu shortcut, the window's icons, the AppUserModelIDs and what the taskbar itself shows. Nothing of
the stable install was changed (read only: processes, windows, the Start menu shortcut, `%LOCALAPPDATA%\haetty\update`
and `events.log`, the user PATH); no haetty process of the person's was signalled.

## Facts

- Installed: `%LOCALAPPDATA%\Programs\haetty\current` is a junction to `0.10.0-04b1b9b1f1b4` (0.10.0). Its
  `haetty.exe` has icon group 1, the drawing with the warm background `#23140E`. The black Windows background
  (`262067c`, 2026-12-17 18:59) came after 0.10.0 and is in main (0.11.0).
- The open window (PID 411584, started 13:33:00) is not the installed program but
  `wt-pw\haetty\target-win\stable-install\x86_64-pc-windows-gnu\dist\deps\haetty-1221ca881bb7652d.exe` (0.10.0, the
  installer's build cache; waiting-for-person 10).
- `haetty.lnk` in the Start menu: target `current\haetty.exe`, IconLocation `,0` (the target's icon), no
  `System.AppUserModel.ID` (written 2026-12-17 18:56:50 by the 0.10.0 installer; main's installer sets it since
  `9e87e1f`). Nothing of haetty is pinned.
- The window: `WM_GETICON` big, small and small2 return the haetty icon; the process sets the explicit AppUserModelID
  `io.github.dhwan0112.haetty`.
- Visible top-level windows (EnumWindows with their processes, 13:40): one haetty window and its hidden winit
  helper; no WindowsTerminal, conhost or OpenConsole window. The daemon's four `OpenConsole.exe` are ConPTY hosts
  (`--headless`).
- The taskbar (UI Automation on `Shell_TrayWnd` and `Shell_SecondaryTrayWnd`, then a screen capture of each button,
  13:42): the haetty window's button has AppId `io.github.dhwan0112.haetty`, the name
  `haetty-1221ca881bb7652d.exe` and the 0.10.0 haetty icon (warm background, orange bar and `>`, grey `_`). The one
  grey `>_` on the taskbar is the pinned, not running Windows Terminal ("터미널", AppId
  `Microsoft.WindowsTerminal_8wekyb3d8bbwe!App`).
- The shell's image of `haetty.lnk` and of `current\haetty.exe` (IShellItemImageFactory, 48 px): the 0.10.0 haetty
  icon.
- A dev window of main (`d420be3`, release build in `target-win\icon`, copied to its own folder,
  `HAETTY_INSTANCE=dev` with its own pipe, state and config folders, `--restore-tabs false -- cmd.exe /k`): button
  AppId `io.github.dhwan0112.haetty.dev`, the black haetty icon, the name `haetty.exe`. Stopped by its PIDs (window,
  daemon, OpenConsole).
- Seen on the way, for the restore report (branch of its own): `deps\haetty-1221ca881bb7652d.exe.new` (8 514 048
  bytes) was written at 13:32:41; `%LOCALAPPDATA%\haetty\update\check` says `latest=0.11.0` and `update\up` says
  `name=single`; `events.log` shows the four sessions closed at 13:32:44 and four `cmd.exe` sessions in
  `C:\WINDOWS\system32` created at 13:33:00; the window's parent process had already exited. Not touched.

## Cause

Not reproduced: at the time of the check the haetty button showed the haetty icon. Best fit, not established: the
button seen was the 0.10.0 window started from the build copy, with the 0.10.0 drawing (a `>_` on a nearly black
background) and a file name for its label, because no shortcut carries the window's id and the exe had no version
resource; or the pinned Windows Terminal next to it. The question is waiting-for-person 91.

What haetty lacked, shown on the taskbar: with no shortcut carrying the window's AppUserModelID (the installed 0.10.0
shortcut, every dev instance, every build copy), the shell names the button after the exe's `FileDescription`, and
haetty.exe had no version resource, so the button read `haetty.exe` or `haetty-<hash>.exe`. Also: `build.rs` only
warns when `windres` is missing, and nothing checked that the built exe has its icon.

## Fix

- `crates/haetty-gui/build.rs`: the resource script gets a `VERSIONINFO` beside `1 ICON`: `FileDescription` and
  `ProductName` `haetty`, `OriginalFilename` `haetty.exe`, `FileVersion` and `ProductVersion` the build's version
  (`HAETTY_BUILD_VERSION`). It also reruns when `WINDRES` changes. Size: the release `haetty.exe` grew by 512 bytes.
- `crates/haetty-gui/tests/exe_resources.rs` (Windows): the built `haetty.exe` (`CARGO_BIN_EXE_haetty`) has icon
  group 1 and those version strings; the test binary itself serves as the exe without them.

## Tests

| Command (Windows, `tools\windows-env.ps1`, `CARGO_TARGET_DIR=target-win\icon`) | Result |
|---|---|
| `cargo test --target x86_64-pc-windows-gnu -p haetty-gui --test exe_resources`, before the fix | 1 passed, 1 failed (`FileDescription`: `None`, expected `haetty`) |
| the same, after | 2 passed |
| the same with `WINDRES=windres-missing` | build warning "gets no icon resource"; 1 failed (icon group 1 missing, line 79) |
| `tools/hooks/pre-commit` (comments, `cargo fmt --check`, clippy `--all-targets` for `x86_64-pc-windows-gnu` with warnings failing, through `tools\heavy.ps1`'s slot) | passed (it did not hang on this PC) |
| `cargo test --target x86_64-pc-windows-gnu -p haetty-gui --bins` | 456 passed, 1 failed: `reftest::reference_frames` (`windows\workers-held.ccrf` missing; it fails on every Windows run of main until the owed frames arrive, 2026-12-17 record) |
| dev window before (main) and after (this branch), UI Automation on the taskbar | button name `haetty.exe`, then `haetty`; the black haetty icon both times; `(Get-Item haetty.exe).VersionInfo`: FileDescription and ProductName `haetty`, versions `0.11.0` |

## Choices made

- The version resource rather than the window's relaunch properties (`PKEY_AppUserModel_RelaunchCommand`,
  `RelaunchIconResource`, `RelaunchDisplayNameResource`): the button's icon was right in every check, so a property
  store on the window would fix nothing shown; the name was wrong and the resource fixes it for every copy of the exe.
  The relaunch properties stay a proposal for pinning a window whose id has no shortcut (a dev instance).
- The shortcut's `IconLocation` stays `,0`: the shell drew the haetty icon for it, and the explicit
  `current\haetty.exe,0` would be the same file.
- A Rust test of the built exe rather than a check in `install-stable.ps1`: it runs in every Windows gate and catches
  a build without `windres` for any use of the exe, not only an install.
- `kind = "raw-dylib"` for `version.dll` in the test: the toolchain's self-contained mingw has no `libversion.a`.
- No CHANGELOG line: 0.11.0's section is the candidate's; this branch belongs under its "Not in this version" when it
  is merged.

## Not verified

- What the person saw: which button, when, and which logo they expected (waiting-for-person 91).
- The taskbar after a reinstall from this branch or main: the shortcut with the id, the button named from the
  shortcut, the black icon on the Start menu entry. Nothing was installed here.
- The Windows icon cache after the junction moves to a version with a different icon (the shell drew 0.10.0's for
  `current\haetty.exe`; whether it redraws after an update was not tried).
- The Linux cross-build (kramers' gate) with the new resource script: if its `windres` refused the `VERSIONINFO`,
  `build.rs` would only warn and the exe would lose its icon too, and `tests/exe_resources.rs` runs on Windows only.
- `tools\gate.ps1` was not run; `tools/test-install-stable.ps1` was not run (no installer change); the other crates'
  tests were not run (only `haetty-gui`'s build script changed).

## For the person

1. Reinstall with the installer of main (or of this branch once merged): `tools\install-stable.ps1` writes
   `haetty.lnk` with the window's id, and 0.11.0's exe has the black icon. 0.10.0 has the warm background, not the
   black one.
2. Close the build-copy window (`deps\haetty-1221ca881bb7652d.exe`) and open haetty from the Start menu; check
   `Get-Process haetty | Select-Object Id, Path` gives `current\haetty.exe`.
3. Look at the taskbar button: expected the black haetty icon (orange bar and `>`, grey `_`) and the name `haetty`
   on hover.

## 2026-12-27: `main` merged in

The branch was 146 commits behind and never merged. `origin/main` (`bec3449`) was merged into it, not rebased. Conflicts:
`docs/pitfalls.md` (both sides kept) and `docs/waiting-for-person.md`. The question is now item 91 (75 until 2026-12-27,
a number the merges of `haetty/fp` use): `main` had used 16
for another decision, and the open branches use numbers up to 74. `main` still wrote the icon without a version resource,
so the fix was still missing there. The CHANGELOG line that "Choices made" left out is now under 0.13.0.

Read on the installed 0.12.2 (`3303be1`; processes, files, the taskbar by UI Automation; nothing sent to it):

- `current\haetty.exe` has no `FileDescription`, `ProductName` or `FileVersion`, as expected without this branch.
- `haetty.lnk` is still the one of 2026-12-17 18:56:50, without an AppUserModelID: the updates since did not rewrite it.
- The taskbar button has the AppId `io.github.dhwan0112.haetty` and the name `haetty`, and is pinned. Where the name
  comes from was not established (the pin is the likely source). The icon's picture was not captured this time.

Checks of the merged tree (Windows PC in use, `tools\gate.ps1 -Light`, `CARGO_TARGET_DIR=target-win\icon`; the gate's
first lines name `a362cef`, the branch's tip before the merge commit, since it ran on the uncommitted merge):
`GATE fail=1 (test)`. Every other step passed (both builds, clippy for Windows and Linux, comments, build shape, docs,
frames, self-tests, sizes, linkage). `tests/exe_resources.rs`: 2 passed. Five tests failed, none in a file this branch
changes; the same tests were not run on `main` alone:

| Test | Seen |
|---|---|
| `gitrepos::tests::real_repositories_their_worktree_and_a_folder_that_is_not_one` | a `\\?\` prefix; fixed on `windows/2026-12-24-wincheck`, not merged |
| `gitscreen::tests::a_worktree_is_added_at_the_computed_path_and_removed_after_a_confirmation` | the path separator; fixed on the same branch |
| `reftest::reference_frames` | the Windows frames HANDOFF's PW list owes |
| `dispatchrun::tests::a_runner_that_hangs_is_given_up_through_the_real_limit_and_reads_as_one_reason` | it starts `sh`, which was not on the gate's PATH |
| `tests/remote_git.rs` `each_daemon_answers_git_only_for_its_own_listed_repository_over_the_bridge` | the daemon lists no repository; looked into on `windows/2026-12-27-git` |

Still not verified: the Linux cross-build with the new resource script, and the taskbar after an install of this build.
