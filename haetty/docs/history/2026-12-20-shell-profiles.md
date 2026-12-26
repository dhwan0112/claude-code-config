# Shell profiles: `new-tab-program` becomes a list, found shells, Ctrl+Shift+digit (2026-12-20)

The person's words, 2026-12-20, verbatim: "new-tab-program을 셸 프로필 기능으로 넓혀 주세요.
1. 설정 화면에서 기본 시작 셸을 목록에서 고를 수 있게 합니다(직접 입력도 유지).
2. 이미 설치된 셸·터미널을 자동으로 찾아 목록에 넣습니다. Windows: cmd, Windows PowerShell, pwsh(있으면), Git Bash, WSL2 배포판(wsl -l로 각각), MSYS2·Cygwin 등. Linux·macOS: /etc/shells와 PATH의 bash·zsh·fish 등.
3. Windows Terminal처럼 Ctrl+Shift+1, 2, 3...으로 각 프로필을 새 탭으로 엽니다. 순서와 단축키는 설정에서 바꿀 수 있게 합니다.
공용 부분은 main에, Windows 탐지(WSL·Git Bash 등)는 windows/<date>-<stage> 가지에 push만 하고 병합·설치·릴리스는 하지 않습니다. 단축키가 기존 키와 겹치면 고르기 전에 알려 주세요. 커밋은 사용자 명의로만, Co-Authored-By 없이, 코드 주석 금지, GATE를 거칩니다."

The common part, for `main`. The Windows finders wait for a `windows/<date>-<stage>` branch (section 5). Built on `docs/history/2026-12-20-default-shell.md`.

## 1. The config syntax

A profile is a name and a program with arguments (the words of `new-tab-program`: space-separated, quoted per word).

```
profile.NAME.command = PROGRAM [ARGS…]
profile.NAME.title = shown name
profile.NAME.hidden = true
profile-order = NAME, NAME, …
```

- Style: `ssh-host.NAME.x` (a name, then the field; the name is everything before the last dot, so `ubuntu-22.04` is a name). Names are `[A-Za-z0-9._-]`, stored lower case; a later line changes the same profile; the first line of a name fixes its place among the written profiles. All four keys are file only (`panel: false`, `cli: false`), `When::Live`.
- `command` adds a profile. With a name that a found profile has (`bash`, `zsh`, `cmd`), it replaces the found program (the profile keeps the found one's default mark). `title` and `hidden` apply to written and found profiles; a line for a name that is neither written (no `command`) nor found on this machine does nothing (the file can be shared between machines). An empty `command`, an empty first word, a bad bool or a bad name is refused with its reason (the line is logged and ignored).
- Order: the names of `profile-order` first, in that order (unknown names skipped, repeats ignored), then the written profiles in file order, then the found ones in detection order. That order is the numbering; hidden profiles are removed from it and from the list.

## 2. Precedence with `new-tab-program`

- Unset: the platform default, exactly as before (login shell, `%COMSPEC%` on Windows main).
- A value of one word that is a profile name (case-insensitive, hidden ones too) opens that profile: its program and arguments. Anything else is a program line as before, even when it is the name of a program on `PATH`. So `new-tab-program = bash` opens the found `bash` profile (the same file as before), and a written `profile.bash.command` changes what `new-tab-program = bash` opens. Reason: the settings list stores the profile's name, which survives a changed path.
- The panel row (Settings, Terminal, `new-tab-program`) is a list: the first entry is the platform default (empty), then the profiles in numbering order with their number, name, program and a `(default)` mark. Typing a program (with arguments) and Enter uses the typed text as typed, as the font and theme lists do; a typed text that matches an entry's name picks that entry. The row's line, the group and the shown value are unchanged, so no reference frame changes. The other three keys have no panel row.

## 3. Keys

- Actions `profile:1` … `profile:9` (`Action::OpenProfile(n)`), default chords Ctrl+Shift+1 … Ctrl+Shift+9, rebindable and unbindable with `keybind`, in the palette as "New tab with shell profile N", README keys table and DESIGN §3 key table (`docs/design/03`, not protected).
- Checked in `keymap.rs`, `app.rs` `chord_of` and winit 0.30.13: no default chord uses Ctrl+Shift+digit (Alt+1…9 go to tab N; Ctrl+Tab, Ctrl+PageUp/Down, Ctrl+Shift+letters). Matching uses `key_without_modifiers`, which is the key at level 1 of the layout (X11: `first_keysym_by_level`; Windows: `layout.get_key(NO_MODS …)`; macOS: the modifier-less character), so Shift+1 is `1`, not `!`, on layouts where Shift+1 gives `!` (US, Korean, German …). Not matched: a layout whose unshifted digit row is not digits (French AZERTY gives `&é"'(-è_çà`): there Ctrl+Shift+1 is not `profile:1`, and Alt+1 is already not `goto_tab:1`; `keybind = ctrl+shift+&=profile:1` binds it there. Not run on Windows, macOS or a non-US layout.
- What a bound Ctrl+Shift+digit takes from programs: haetty consumes the chord before the program (design/03 for the other Ctrl+Shift chords). A program that asked for the kitty keyboard protocol would have received Ctrl+Shift+1 as an own key; it no longer does. Legacy encoding: not checked what a terminal would have sent. Claude Code's own bindings (design/03: Ctrl+Shift+- only) do not use digits. `keybind = ctrl+shift+1=unbind` gives a key back.
- Desktop or IME shortcuts on these chords: nothing in the repository's pitfalls or records mentions one (the only IME notes, `2026-11-12-p1.md`, are about preedit). Not checked on GNOME, KDE, ibus or fcitx5.
- A number without a profile does nothing but a hint: "profile N: there is none (K found; Settings, new-tab-program, lists them in order)", or "still looking for shells" when the first detection has not finished within 1.5 s.

## 4. Detection

- Core: `shells::detect(os, facts)`, pure over `Facts` (`env`, `read`, `is_file`, `canonical`, `which`). Tests (Linux, macOS and the Windows cmd arm) run on Linux with a fake.
- Linux and macOS: `$SHELL` first (the login shell, marked `default`), then `bash zsh fish nu pwsh dash ksh tcsh xonsh elvish` found on `PATH`, then the lines of `/etc/shells`. A path that is no file, and `nologin`, `false`, `true`, `git-shell`, `screen`, `tmux` (Debian can list the last two), are skipped. One entry for each canonical file (`/bin/zsh` and `/usr/bin/zsh` that are one file make one profile named as first met; `$SHELL` as written wins); two different files with one name become `name`, `name-2`. The program is the path as found, no arguments, so haetty's shell integration (bash, zsh by file name, no arguments) still applies. macOS reads the same sources; not run on macOS.
- Windows on main: `cmd` (`%COMSPEC%`, blank or unset: `cmd.exe`; title "Command Prompt"; marked `default`, as `platform_default` still returns it) and the hook below.
- When: `Finder::start()` at window start on its own thread; again when the settings screen opens (`refresh`, skipped while a run is going); the window never waits for it except where a result is needed: a profile key or a `new-tab-program` of one profile-like word waits at most 1.5 s for the first result (Linux: microseconds), the settings screen and its draw never wait. Linux and macOS run no command. No command runs on main at all; the Windows finders run commands and each needs a time limit (section 5, `Facts::run`). `tools/check-waits.sh` scans scripts only; the thread and condition variable here have a `wait_timeout`.
- Not found, the fallback, restore: as the default-shell record says. A profile whose program is missing opens the default shell with the note `profile NAME: "X" is not a file …` (status line and log, `newtab::choose_for`). A tab stores the program it ran, so tab sets, previous-run restore, the closed list and reattach keep what they had; no profile is looked up on restore. Shell integration is by the program's file name, bash and zsh without arguments only; `pwsh`, `fish`, `nu` and any profile with arguments run without it. A window started as `haetty -- PROGRAM` keeps opening PROGRAM for `new-tab-program` and Ctrl+Shift+T; the profile keys still open profiles.

## 5. What the Windows branch must add (`windows/<date>-<stage>`)

1. `shells_windows.rs`: fill `pub fn windows_extra(facts: &dyn Facts) -> Vec<Found>`; `shells::detect` calls it after `cmd` and makes the names unique.
2. `Facts::run(&self, program: &str, args: &[&str], limit: Duration) -> Option<Vec<u8>>`: add it to the trait and to `System`, and to the test fake (`None`). Not on main, because an unused trait method fails clippy with warnings denied there. A version that was written and tested on Linux (spawn with null stdin and stderr, stdout read on a thread, `recv_timeout(limit)`, `kill` and `wait` on a timeout, `None` for a failed or killed command):

   ```rust
   fn run(&self, program: &str, args: &[&str], limit: Duration) -> Option<Vec<u8>> {
       use std::io::Read;
       let mut child = std::process::Command::new(program)
           .args(args)
           .stdin(std::process::Stdio::null())
           .stdout(std::process::Stdio::piped())
           .stderr(std::process::Stdio::null())
           .spawn()
           .ok()?;
       let mut out = child.stdout.take()?;
       let (tx, rx) = std::sync::mpsc::channel();
       std::thread::spawn(move || {
           let mut bytes = vec![];
           let _ = out.read_to_end(&mut bytes);
           let _ = tx.send(bytes);
       });
       match rx.recv_timeout(limit) {
           Ok(bytes) => child.wait().ok().filter(|s| s.success()).map(|_| bytes),
           Err(_) => {
               let _ = child.kill();
               let _ = child.wait();
               None
           }
       }
   }
   ```
   It needs `CREATE_NO_WINDOW` (`CommandExt::creation_flags(0x0800_0000)`) on Windows so no console flashes, and a test with `cmd /c` or `powershell` for the timeout (the Linux test used `echo`, `false`, `sleep 30` with 200 ms: `Some(b"hi\n")`, `None`, `None` within 10 s; not kept on main with the method).
3. Windows PowerShell: `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`, name `powershell`, args `-NoLogo`.
4. `pwsh`: `facts.which("pwsh")` then `%ProgramFiles%\PowerShell\7\pwsh.exe`; name `pwsh`, args `-NoLogo`.
5. Git Bash: `%ProgramFiles%\Git\bin\bash.exe` (and `%ProgramFiles(x86)%`, `%LocalAppData%\Programs\Git`), the registry's Git for Windows `InstallPath` if read without a command; name `git-bash`, args `--login -i` (no shell integration with arguments: accepted).
6. Each WSL distribution through `wsl.exe -l -q` (`Facts::run`, 3 s limit, output is UTF-16LE: decode, drop NULs/BOMs and the `docker-desktop*` helper distributions); name `wsl-<slug(distro)>`, title `WSL: <distro>`, command `wsl.exe -d <distro>`; no `wsl.exe` or a failing command gives none.
7. MSYS2 (`C:\msys64\usr\bin\bash.exe --login -i`, and its `ucrt64`/`mingw64` shells with `MSYSTEM`), Cygwin (`C:\cygwin64\bin\bash.exe --login -i`); a program with environment needs `MSYSTEM=…` which `Shell` cannot carry yet: either `env` in the argument line or a `Shell` field.
8. `platform_default` (newtab.rs): PowerShell instead of `%COMSPEC%` as the default-shell record's section 3 says, and then `windows_cmd` stops being `default` and the PowerShell `Found` is (`detect` marks the platform default; the test `windows_lists_cmd_from_comspec_and_the_hook_adds_nothing_on_main` and `the_windows_default_is_comspec_or_cmd_as_before` change with it).
9. Windows facts: `System::which` tries `.exe` only (add `.cmd` and `.bat` as `program_found` does); `canonical` returns `\\?\` paths: strip the prefix before comparing.
10. Windows scripts: `scripts/e2e/windows/profiles.ps1` (a version of `scripts/e2e/profiles.sh`), the Windows e2e scripts that type `cmd` commands into the first tab and set `new-tab-program` (default-shell record, section 3, item 2) need no further change for profiles; check the keys with the Windows layout's Shift+digit (AZERTY and the US layout), `docs/code/scripts-e2e-windows.md`, README's Windows notes, CHANGELOG's "Windows:" line.

## Choices made

- Names, not ids with display titles, are the list entries and `new-tab-program` values: shortest, readable in the file, stable across a changed path. Titles are for display only (the settings list shows number, name, program).
- `profile-order` is one comma list (like `mcp-task-repos`), not a number on each profile: one line shows the order and moving one profile is one edit.
- One file-only table of four keys, no panel rows: the panel's reference frames and DESIGN §2 stay as they are. Adding, hiding and ordering profiles in the panel is not built.
- `new-tab-program` as a list `Kind::Shell`, the font list's pattern, instead of a second setting: one place to pick, typing stays.
- A missing program of a profile key opens the default shell with a note, as the default-shell record does for `new-tab-program`; the alternative (no tab, a hint) is stricter for an explicit key press. Reversible.
- Detection thread plus bounded wait instead of detecting synchronously: the Windows finders will run `wsl.exe`, which can take seconds.
- `Facts::run` stays off main (clippy denies the unused method).

## Not verified

Windows, macOS, a non-US layout (Ctrl+Shift+digit matching is read from winit's source and the e2e on a US layout under Xvfb), desktop and IME shortcuts on these chords, the kitty protocol users' view, `run-all.sh`, the soaks, the full gate (only the checks the task named were run). Detection on a real macOS or a machine with fish, nu or pwsh (fakes only; Linux here has the real `/etc/shells`: the unit test uses fakes, the e2e finds a fake `fish` on `PATH`).

## The e2e suite before the push (2026-12-21)

`scripts/e2e/run-all.sh` ran three times on the commit before it was pushed. First run: `remote-install.sh` failed at
its own first step (the test build left no executable; no build output was kept); alone it passed 27 of 27 and the
same build passed by hand. Second run: `inline-diff.sh` failed 5 of 18 (late hook, copy, mark, split again,
undocked); alone it passed 18 of 18 three times in a row. Third run: no script with a failure, and the commit was
pushed. `profiles.sh` passed 14 of 14 in all three. The cause of the two single failures was not found; the two
commits before this one passed the same suite at the first run, so this change is not ruled out as the cause.

