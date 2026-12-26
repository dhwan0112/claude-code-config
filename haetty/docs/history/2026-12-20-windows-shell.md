# Windows: a new tab opens Windows PowerShell (2026-12-20, branch windows/2026-12-20-shell)

The person's words, 2026-12-20, verbatim: "새 탭에서 여는 기본 셸(터미널)을 설정으로 고를 수 있게 해 주세요. 엔진은 네이티브를 기본값으로 하고, Windows는 기본 셸을 powershell로 해 주세요(Windows엔 zsh가 없음). Linux·macOS는 지금처럼 사용자 로그인 셸을 기본으로 두되 설정으로 바꿀 수 있게. 공용 부분은 main에서, Windows 전용 부분은 windows/<date>-<stage> 가지로 나누고, 설정 이름·기본값·탭 복원과의 관계는 결정 기록에 남겨 주세요."

The common part (the setting `new-tab-program`, the native engine default) is on `main` (`docs/history/2026-12-20-default-shell.md`). This is
section 3 of that record, written on a Linux machine; nothing of it has run on Windows.

## What changed

- Default (`crates/haetty-gui/src/newtab.rs`): `platform_default(windows, SHELL, COMSPEC, found)` returns `powershell.exe -NoLogo` on
  Windows when `found("powershell.exe")`; otherwise `%COMSPEC%` (unset: `cmd.exe`) and a note, `new-tab-program: the default shell
  "powershell.exe" is not on the search path; X opened instead`. The Linux and macOS arm is unchanged and does no lookup. The logic is pure,
  so `newtab::tests` cover the Windows arm on Linux (PowerShell found, not found, COMSPEC unset or empty, `cmd.exe` as the setting).
- Arguments: `main.rs` `default_shell` carries the arguments into `Options::command` (they were dropped), so the first tab, `open_tab`'s fallback and
  `Run::Type` tabs get `-NoLogo` too. The note of the fallback goes to the log and the first hint, only when the window has no program of
  its own and `new-tab-program` is empty (`Options::default_note`).
- Why `powershell.exe` and not `pwsh`: Windows PowerShell 5.1 is part of every supported Windows; `pwsh` (PowerShell 7) is an install.
  A default that may not exist would fall back on most PCs. `new-tab-program = pwsh -NoLogo` chooses it.
- The setting wins: any value of `new-tab-program`, `cmd.exe` included. `new-tab-program = cmd.exe` (or the path in `%COMSPEC%`) is the old behaviour.
- Relation to tab restore (decision, as on `main`): a stored tab keeps its program. Tab sets from before this change reopen as `cmd.exe`; only
  new tabs are PowerShell. A resume line typed into a restored cmd tab is cmd's, into a PowerShell tab PowerShell's (`LineShell::of`; unchanged code).
- Scripts: `scripts/e2e/windows/kit.ps1` `Open-Gui` with an empty program adds `Cmd-Tab-Args` (`lib.ps1`: `--new-tab-program cmd.exe`), so the windows that depend on
  a cmd default (`remote.ps1`, `sidebar.ps1`, `themes.ps1`, `title-save.ps1`, `real-runs.ps1`) test what they tested. Windows started with a program of their own
  ignore the setting and are unchanged. New `newtab-program.ps1` (in `tools/windows-catchup.ps1` as `newtab-program`).
- Soak labels: `soak.ps1` labels a run without `HAETTY_E2E_ENGINE` `native`; `tools/overnight-soak.ps1` defaults to `-Engine native` and always sets the variable;
  the catch-up's `soak-ghostty` step sets `HAETTY_E2E_ENGINE=ghostty` (the `soak-native` step already set `native`).

## Reference frames

None changed. The Windows reference frames are `crates/haetty-gui/tests/reference/windows` renderings of scenes; no scene starts a shell (not checked beyond a search of the scene code for a shell default), so none depends on the default.
Not checked on Windows: any e2e snapshot that shows a tab name (a tab without a name of its own is named after its program: `cmd` before, `powershell`
now, e.g. `sidebar.ps1`'s `$cols[0] -ceq "cmd"`, which starts `cmd.exe` explicitly and is unaffected). The Windows PC and the person should look at the first run's tab names.

## The run list for the Windows PC

1. `pwsh -File scripts\e2e\windows\newtab-program.ps1 -Exe ...` (the new script; its prompt patterns `^PS X:\` and `^X:\...>` are guesses).
2. A first tab and a new tab in a default window show `PS C:\...>` quickly: ConPTY start time of PowerShell, no `-NoLogo` banner, and with the user's profile (slow profiles, execution policy).
3. `console_host` detection for a `powershell.exe` tab (the sidebar/bridge decision by program) behaves as for the PowerShell tabs of `title-save.ps1`.
4. A Claude Code resume line typed in a PowerShell tab (`LineShell::PowerShell`, `crates/haetty-cc/src/launch.rs`): `sidebar.ps1`'s restore check on a PowerShell default tab.
5. A restored tab set saved before this change (`cmd.exe` tabs) opens cmd beside new PowerShell tabs.
6. The not-found fallback: a PATH without `System32\WindowsPowerShell\v1.0` (a window started with a stripped PATH) opens cmd and shows the note.
7. `new-tab-program` as a `.cmd` file, as a path with spaces, as `pwsh -NoLogo` and as `%COMSPEC%`'s path.
8. The whole Windows catch-up (`tools\windows-catchup.ps1`) on merged `main`: every window that started without a program still starts cmd; the soak steps print the engine that ran (`verdict: engine native` and `engine ghostty`).
9. Shell integration stays Git Bash only: a PowerShell tab gets none, nothing breaks.

## Not verified

Everything on Windows: the default, ConPTY with PowerShell, the fallback, the new script, the changed scripts (they parse-check on Linux only by the gate's checks that run there),
and the soak labels. Linux: unit tests of the Windows arm, clippy for both targets.
