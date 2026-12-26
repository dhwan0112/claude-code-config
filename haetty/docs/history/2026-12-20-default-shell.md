# The default engine is native; a setting for the shell of a new tab (2026-12-20)

The person's words, 2026-12-20, verbatim: "다음 기능 추가해 주세요: 새 탭에서 여는 기본 셸(터미널)을 설정으로 고를 수 있게 해 주세요. 엔진은 네이티브를 기본값으로 하고, Windows는 기본 셸을 powershell로 해 주세요(Windows엔 zsh가 없음). Linux·macOS는 지금처럼 사용자 로그인 셸을 기본으로 두되 설정으로 바꿀 수 있게. 공용 부분은 main에서, Windows 전용 부분은 windows/<date>-<stage> 가지로 나누고, 설정 이름·기본값·탭 복원과의 관계는 결정 기록에 남겨 주세요. stable 교체·태그·릴리스는 하지 말고, 끝나면 짧게 보고해 주세요. 커밋은 내 명의만, Co-Authored-By 없이, 코드 주석 금지."

Two changes on `main` (the common part), one commit each; the Windows part waits for a `windows/<date>-<stage>` branch.

## 1. The engine default

- `engine` is `native` by default (config, `Config::default`, `EngineKind::default_kind`, the daemon when a client names none,
  `haetty-headless`, `SessionConfig::new`). `engine = ghostty` selects libghostty-vt as before; a build without libghostty
  runs native either way (the note is unchanged).
- The settings table lists `native` first and the settings panel marks a value other than `native` with the changed dot.
  The special case that made the panel's default depend on the build is gone.
- Reference frames and `docs/design/01` are untouched. `cargo test -p haetty-core -p haetty-gui -p haetty-vt` passes with the
  new default, reference frames included: no frame differs.
- What was named `ghostty` because it was the default: `tools/candidate-check.sh` step `soak-ghostty` now sets
  `E2E_ENGINE=ghostty`; `scripts/e2e/soak.sh` labels a run without `E2E_ENGINE` `native` (its verdict applies libghostty's page
  band only to `ghostty`); `tools/overnight-soak-linux.sh` defaults to `native` and always passes the engine on.
- Coverage per engine now. Native: `run-all.sh`, the short soak (`soak-native`), the unit and integration tests (default
  engine of every test that names none), `rows.rs` and the inline-diff recordings on both engines. Ghostty: the short soak
  (`soak-ghostty`), the tests that loop over both engines (`rows.rs`, `inline_diff`, the Windows keypad test), vtdiff.
  Native has more coverage than before; ghostty has less: `run-all.sh` no longer runs on it unless `E2E_ENGINE=ghostty` is
  given, and the candidate check has no such step. Proposed, not done: a candidate-check step `run-all-ghostty`.

Not verified: `run-all.sh` and the one-hour soaks on the new default (the person's instruction limits this stage to the cheap
checks); the Windows gate on the new default.

## 2. `new-tab-program`

- Name: `new-tab-program` (the program a new tab opens). `shell` was not taken: `ssh-host.NAME.shell` (the kind of a remote's
  login shell) and `shell-integration` already read like it. The style follows `worker-command`: a program and its
  arguments, space-separated, quoted per word (`new-tab-program = pwsh -NoLogo`, `new-tab-program = "C:\Program Files\PowerShell\7\pwsh.exe"`); a
  quoted whole value is one program name, which the not-found message explains.
- Values and defaults: empty (the default on every platform) means the platform's default shell: Linux and macOS the user's login
  shell (`$SHELL`, else `/bin/sh`), exactly as before; Windows `%COMSPEC%` (unset: `cmd.exe`) on `main`, as before. The
  panel (group Terminal), the config file and `--new-tab-program` set it; `When::Live`.
- When it takes effect: at the moment a tab is opened, from the live config: the first tab of a window, Ctrl+Shift+T, the
  palette's "New tab". A change in the panel or a reloaded file affects the next new tab, no restart.
- Relation to tab restore: a tab stores the program it ran (the resolved path of `$SHELL`, or the words of the setting), and a tab set,
  the previous run's tabs and the closed list reopen that program. So no stored tab follows a later change of the setting:
  a tab opened with the default shell, one opened with the setting, a tab set, a restored window, a reattached session all keep
  what they had. A tab opened with a program of its own (ssh, a Claude Code tab, a worker, the config editor, a forked
  conversation) never read the setting. A window started as `haetty -- PROGRAM` keeps opening PROGRAM for new tabs (as before) and
  ignores the setting. A shell tab saved while `claude` ran in it is reopened as the same shell and the resume line is
  typed in the way that shell reads (`LineShell::of`: cmd, powershell, pwsh, else POSIX).
- Shell integration (bash, zsh; only without arguments) is injected by the daemon by the program's file name. A shell it does not know
  (fish, nu, pwsh) or any shell given arguments runs without it, as `$SHELL = fish` did before; nothing breaks.
- A value that cannot be used: a syntax problem (an empty first word, `""`) is refused by the setting (the panel row says why, the
  file line is logged and ignored). A program that is not a file and not on `PATH` is found out when the tab opens: the default shell
  opens instead, and the status line and the log (warn) say `new-tab-program: "X" is not a file and not on the search path; the
  default shell (…) opened instead`. No dead tab, no silence. The execute bit is not checked.
- Code: `crates/haetty-gui/src/newtab.rs` (pure `platform_default(windows, SHELL, COMSPEC)`, `choose`, `program_found`), `config.rs`,
  `app.rs` `open_tab`. Tests: `newtab::tests` (both platforms' defaults on Linux), `config::tests`, `scripts/e2e/newtab-program.sh`
  (10 checks; in `run-all.sh`).

## 3. What the Windows branch still has to do (`windows/<date>-<stage>`)

1. `newtab.rs`: the Windows arm of `platform_default` returns PowerShell (`powershell.exe -NoLogo`; `pwsh` when found is a later
   choice) instead of `%COMSPEC%`; `Shell` already carries arguments, but `main.rs` `default_shell` keeps only the program:
   it must carry the arguments into `Options::command`. Update `the_windows_default_is_comspec_or_cmd_as_before`.
2. The Windows end-to-end scripts (`scripts/e2e/windows/*.ps1`, `lib.ps1`) and `tools/windows-catchup.ps1` open tabs with
   the default shell and type `cmd` commands: give them `new-tab-program = %COMSPEC%` in their config (or adapt the commands), and
   check the Windows reference frames' tab names (frames are a protected area: a changed frame needs the person's approval).
3. `tools/overnight-soak.ps1` defaults `-Engine ghostty` and removes `HAETTY_E2E_ENGINE` for it: with the new default that run is native
   and mislabelled; always set the variable. The same for `soak.ps1`'s verdict label and the `soak-ghostty` step of the Windows catch-up.
4. Check PowerShell as a tab: ConPTY start time, the `console_host` detection, the resume line (`LineShell::PowerShell`), a tab set
   saved with `cmd.exe` opening beside new PowerShell tabs, the not-found fallback, a path with spaces and a `.cmd` shell.
5. Docs: `docs/code/tools.md` (`overnight-soak.ps1` default), README's Windows notes, `docs/code/scripts-e2e-windows.md`, CHANGELOG's
   "Windows:" line, and a Windows version of `scripts/e2e/newtab-program.sh` in `scripts/e2e/windows/`.
6. The whole Windows suite now runs on the native engine; its first run on the merged `main` is the check of §1 there.

## Not verified

Windows (everything above). macOS. `run-all.sh`, both soaks and the full gate. A real PowerShell, fish or nu as the setting.
That the new e2e script fails on the commit before the setting existed (it cannot: the key did not exist; not run).
