# Windows: shell profiles and the PowerShell default (2026-12-21, branch windows/2026-12-21-profiles)

The person's words, 2026-12-20, verbatim: "new-tab-program을 셸 프로필 기능으로 넓혀 주세요.
1. 설정 화면에서 기본 시작 셸을 목록에서 고를 수 있게 합니다(직접 입력도 유지).
2. 이미 설치된 셸·터미널을 자동으로 찾아 목록에 넣습니다. Windows: cmd, Windows PowerShell, pwsh(있으면), Git Bash, WSL2 배포판(wsl -l로 각각), MSYS2·Cygwin 등. Linux·macOS: /etc/shells와 PATH의 bash·zsh·fish 등.
3. Windows Terminal처럼 Ctrl+Shift+1, 2, 3...으로 각 프로필을 새 탭으로 엽니다. 순서와 단축키는 설정에서 바꿀 수 있게 합니다.
공용 부분은 main에, Windows 탐지(WSL·Git Bash 등)는 windows/<date>-<stage> 가지에 push만 하고 병합·설치·릴리스는 하지 않습니다."

And the earlier words (2026-12-20, `docs/history/2026-12-20-default-shell.md`): "... Windows는 기본 셸을 powershell로 해 주세요(Windows엔 zsh가 없음) ... 공용 부분은 main에서, Windows 전용 부분은 windows/<date>-<stage> 가지로 나누고 ...".

This branch supersedes `windows/2026-12-20-shell` (one commit, `c7a423f`, pushed, never merged, never run on Windows): its whole content is here, adapted to the profiles code. The old branch is left as it is; it must not be merged beside this one (both change `newtab.rs`, `main.rs` and the same docs). Its record, `docs/history/2026-12-20-windows-shell.md`, is kept as the record of its part. Common part: `docs/history/2026-12-20-shell-profiles.md` (section 5 is this branch's list). Written on a Linux machine; nothing of it has run on Windows.

## What changed

From the superseded branch (`c7a423f`, same decisions):

- Default (`newtab.rs`): `platform_default(windows, SHELL, COMSPEC, found)` returns `powershell.exe -NoLogo` on Windows when `found("powershell.exe")`, else `%COMSPEC%` (unset: `cmd.exe`) and a note naming both. Linux and macOS are unchanged. `main.rs` `default_shell` carries the arguments into `Options::command` (they were dropped), and `Options::default_note` puts the fallback note into the log and the first hint only when the window has no program of its own and `new-tab-program` is empty.
- The setting wins; `new-tab-program = cmd.exe` is the old behaviour; stored tabs keep their program (tab sets saved before reopen as `cmd.exe`).
- Scripts: `kit.ps1` `Open-Gui` without a program adds `Cmd-Tab-Args` (`lib.ps1`: `--new-tab-program cmd.exe`) so the scripts that type cmd commands (`remote.ps1`, `sidebar.ps1`, `themes.ps1`, `title-save.ps1`, `real-runs.ps1`) test what they tested. `newtab-program.ps1` is new (in `tools/windows-catchup.ps1`). Soak labels: `soak.ps1` says `native` without `HAETTY_E2E_ENGINE`; `tools/overnight-soak.ps1` defaults to `-Engine native` and always sets the variable; the catch-up's `soak-ghostty` sets `ghostty`.
- Fixed while adapting: `newtab-program.ps1` of the old branch did not dot-source `kit.ps1` (`Wait-Until`, `Log-Count`, `Script-Error` live there) and used a `Log-Lines` nobody defined; both are added.

New in this branch (profiles section 5):

1. `Facts::run(program, args, limit) -> Option<Vec<u8>>` on the trait, `System` (stdin and stderr null, stdout read on a thread and capped at 1 MiB, bounded by `limit`, killed on a timeout, `None` for a failed or killed command, `hosts::without_console_window`, the crate's helper that sets `CREATE_NO_WINDOW` when haetty has no console of its own, so no console flashes; a test of `hosts.rs` insists on it) and the test fakes. Tests: `echo`, `false`, a missing program and `sleep 30` with 300 ms on Linux; the same with `cmd /c` and `ping` on Windows (not run).
2. `shells_windows.rs`: `powershell`, `pwsh` (PATH, then `%ProgramFiles%\PowerShell\7`), `git_bash` (`%ProgramFiles%`, `%ProgramW6432%`, `%ProgramFiles(x86)%` `\Git\bin\bash.exe`, `%LocalAppData%\Programs\Git\bin\bash.exe`; `--login -i`), `wsl` (one profile `wsl-<slug>`, title `WSL: <name>`, command `<wsl.exe> -d <name>`), `login_bash` for MSYS2 and Cygwin. All pure over `Facts`; unit tests with fakes for found, missing, odd output (UTF-8, odd byte count, lone surrogate, help text, blank lines, repeats, `docker-desktop*`), a failed or timed out command, no `wsl.exe` (nothing is run), a full PC and a bare PC.
3. The default mark moves with the default: `mark_windows_default` marks `powershell` when `which("powershell.exe")` finds it (the same test as `platform_default`, so the list and the first tab agree), else `cmd`. `System::which` tries `.exe`, `.cmd`, `.bat`; `System::canonical` strips `\\?\` and `\\?\UNC\` (`strip_verbatim`) so one file is one profile.
4. `scripts/e2e/windows/profiles.ps1`, its catch-up item, README, `docs/code/*`, CHANGELOG.

## Choices made

- PowerShell is listed second (after `cmd`, as the person's list and the main branch's order have it); `profile-order` moves it. The program of the found entry is the full path under `%SystemRoot%`; the default of a first tab stays the bare `powershell.exe`.
- `wsl.exe` is run by the path it was found at (`%SystemRoot%\System32\wsl.exe`, else PATH) and the profile's command uses that path, so a PATH without `System32` still opens it.
- Git for Windows' registry key (`InstallPath`) is not read: it needs an API or a command, and the three folders cover the installer's defaults. A Git in another folder is a written profile.
- MSYS2 and Cygwin: one profile each, `bash.exe --login -i`. `MSYSTEM` is not carried. The wire is not the obstacle: `CreateSpec` (`haetty-proto`, `wire.rs`) already has `env`, so no protocol change is needed. What is missing is in the GUI: `Shell` and `TabSpec` have no environment, `Profile::words` and the config syntax (`profile.NAME.command`) have none, and the tab-set file (`tabs/last.tsv`, `closed.tsv`) stores a program and arguments only, so a restored MSYS2 tab would lose it. That is a change of a stored file format and of the profile syntax, bigger than a finder; left, as the brief allows. MSYS2 therefore starts with the environment haetty itself has; what `MSYSTEM` bash then uses was not checked. The `ucrt64` and `mingw64` shells are not offered. A written profile `profile.ucrt64.command = C:\msys64\usr\bin\env.exe MSYSTEM=UCRT64 /usr/bin/bash --login -i` should give one (`env.exe` as the carrier; not tried). Proposed follow-up: an `env` on `Shell`, `profile.NAME.env`, a column in the tab-set files.
- A filter on the output of `wsl -l -q` accepts only plain names (`[A-Za-z0-9._-]`), not only UTF-16 text: if WSL prints a help text instead of a list, nothing is listed.

## What is and is not known about WSL

- `wsl.exe -l -q` only lists. It is not known to start a distribution, install anything or open a prompt; the install prompts known to the author belong to `wsl.exe` without arguments and `wsl.exe --install`, and the code never runs those. That is knowledge, not a test: on a PC with the inbox `wsl.exe` stub and no WSL installed (Windows 10 or 11 without the feature), what `wsl -l -q` prints and returns was not seen. The code copes with the cases it can think of: the command ends non-zero (no profile), it prints a help text (no line passes the name filter), it hangs (killed at 3 s), no `wsl.exe` file (nothing is run).
- `-l -q` is not known to wake the WSL service (`wslservice`) or a virtual machine, so its cost on a cold PC is unknown; the run list asks for the time.
- The list needs `wsl.exe` to print UTF-16LE (its default; with `WSL_UTF8=1` in haetty's environment it prints UTF-8, which is read too).

## Reference frames

None changed (no frame starts a shell, as the old record found; not rechecked on Windows).

## The run list for the Windows PC

From the superseded branch:

1. `pwsh -File scripts\e2e\windows\newtab-program.ps1 -Exe ...` (its prompt patterns `^PS X:\` and `^X:\...>` are guesses; the script now loads `kit.ps1`).
2. A first tab and a new tab in a default window show `PS C:\...>` quickly: ConPTY start time of PowerShell, no `-NoLogo` banner, the user's profile (slow profiles, execution policy).
3. `console_host` detection for a `powershell.exe` tab (sidebar and bridge decision by program) behaves as for the PowerShell tabs of `title-save.ps1`.
4. A Claude Code resume line typed in a PowerShell tab (`LineShell::PowerShell`): `sidebar.ps1`'s restore check on a PowerShell default tab.
5. A restored tab set saved before this change (`cmd.exe` tabs) opens cmd beside new PowerShell tabs.
6. The not-found fallback: a PATH without `System32\WindowsPowerShell\v1.0` opens cmd and shows the note.
7. `new-tab-program` as a `.cmd` file, as a path with spaces, as `pwsh -NoLogo` and as `%COMSPEC%`'s path.
8. The whole catch-up (`tools\windows-catchup.ps1`) on merged `main`: every window that started without a program still starts cmd; the soak steps print `engine native` and `engine ghostty`.
9. Shell integration stays Git Bash only: a PowerShell tab gets none, nothing breaks.

New:

10. `pwsh -File scripts\e2e\windows\profiles.ps1 -Exe ...` on a PC with as many of these as possible, and on a PC with few: the expected list is computed by the script itself; read its first lines (what the PC should list, the time of `wsl.exe -l -q`, the time of all keys).
11. Each finder on a PC that has and one that has not that shell: Windows PowerShell (always there), `pwsh` (on PATH, only in `%ProgramFiles%\PowerShell\7`, absent), Git Bash (each of the four folders, a Git in another folder is absent), MSYS2 and Cygwin (folder present, absent), WSL.
12. WSL with zero distributions (WSL installed, none; WSL not installed with the inbox stub; no `wsl.exe` at all), one and several distributions, `docker-desktop` beside real ones, a distribution whose name has a dot or a dash, a stopped and a running distribution; no install prompt, no window, no distribution started by listing; what `wsl -l -q` printed and returned in the zero cases.
13. The time detection takes: from window start to Ctrl+Shift+N working on a PC with WSL (the window never waits more than 1.5 s for a key, and the settings screen never); the first key right after start ("still looking for shells" hint) and the settings list after it.
14. A console window flashing or not: watch the screen while the window starts and while the settings screen opens (the finder runs `wsl.exe` through `without_console_window`; also start haetty.exe from a console window and watch); the same for the sidebar of a WSL tab.
15. Ctrl+Shift+digit on a Windows layout (US; a layout whose Shift+1 is not `!`, e.g. German, and AZERTY where the unshifted digit row gives symbols: there Ctrl+Shift+& is `keybind`-able) and with an IME on (Korean: Hangul mode, Ctrl+Shift+digit reaching the window or being taken by the IME), SendKeys in the script versus a real keyboard.
16. Tabs: a WSL tab (`wsl.exe -d NAME`: working folder, title, closing, restore from a tab set, Claude Code in it), a Git Bash tab (`--login -i`, shell integration none because of the arguments), an MSYS2 tab (what `MSYSTEM` it has), a Cygwin tab.
17. Settings, Terminal, `new-tab-program`: the list shows the found shells with the `(default)` mark on PowerShell; picking one stores its name; `profile-order` and `profile.NAME.hidden` change numbering after a restart of the window.
18. `System::canonical` on a real PC: `C:\Windows\System32\cmd.exe` and the same file reached by another path make one profile (`\\?\` stripped); `System::which` for a `.cmd` or `.bat` shell on PATH.

## Not verified

Everything on Windows: the default, the finders on real PCs, `wsl.exe` output and timing, the console flash, ConPTY with each shell, the keys on a Windows layout and with an IME, `profiles.ps1` and `newtab-program.ps1` and the changed scripts (no `pwsh` on this machine, so no `.ps1` was parsed), the soak labels, `System::run`'s Windows test. Checked on Linux: unit tests of every finder with fakes, `System::run` with real commands, clippy and the build for `x86_64-pc-windows-gnu`.
