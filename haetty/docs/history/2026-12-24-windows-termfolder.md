# 2026-12-24: a start from a terminal keeps its folder (`start-folder = auto`)

Waiting item 30 (record `2026-12-23-windows-home.md`): should a start from a terminal keep that folder? The person's
answer, 2026-12-23, relayed from another session to the post that named this choice with the recommendation "keep
it": "둘 다 권고대로" (both as recommended). Branch `windows/2026-12-24-termfolder`, from `origin/main` `c411d2e`.
Nothing was merged; the stable install and the person's windows were not touched; the git screen (kramers' G1) was not
touched.

## What changed

- `start-folder` gets a third value, `auto`, the new default: a window's first tab opens in the folder haetty was
  started in when a terminal started it (`cd repo`, then `haetty`), and at home otherwise (Start menu, taskbar,
  desktop, a file manager, another program without a console). `home` and `launch` keep their meaning.
- How a terminal is told apart (`main.rs` `started_from_terminal`, once at start, `Options.from_terminal`):
  - Windows, the GUI build (no console of its own): `AttachConsole(ATTACH_PARENT_PROCESS)` succeeds only when the
    parent has a console, as a shell in Windows Terminal, conhost or a haetty tab has, and Explorer has not. The
    console is released at once (`FreeConsole`), before any tab starts, so no child inherits it.
  - Windows, a console build (debug): its console counts as a terminal's when another process shares it
    (`GetConsoleProcessList` > 1); a console made for haetty alone (a double click) does not.
  - Linux: a terminal on stdin, stdout or stderr. A desktop launcher's start has none.
- Not changed: `new-tab-folder` (default `active`, a new tab follows the active tab), its `home` choice, the folders of
  restored tabs and conversations, workers, remote tabs.

## Choices made

- **A written value wins over `auto`.** `start-folder = home` in the file or `--start-folder home` opens at home even
  from a terminal; `launch` keeps the launch folder even from a shortcut. Only `auto` guesses, so the person can always
  say what they want and get it; the guess is never stronger than their own words.
- **Three values, one setting**, not a second switch: `home` / `launch` keep the meaning they had on `main`, and the
  new behaviour is the default, which is what the person chose.
- **Windows' sign is the parent's console, not the parent's name.** A list of shell names (`cmd`, `pwsh`, `bash`, …)
  misses shells and launchers; any program started from a console window has one, and Explorer and the Start menu do
  not.
- **The System32 rule stays** under `launch` and `auto`: a start from a terminal in the Windows folder or System32 (a
  shell opened as administrator, a `Win+R` `cmd`) opens at home.

## Checks (Windows PC, light, the PC in use)

- `cargo test -p haetty-gui` (2 jobs, below-normal priority, the gate's test environment): 603 passed, 0 failed, 13 ignored.
- `cargo clippy --all-targets -p haetty-gui`, `cargo fmt --check`: clean.
- `scripts/e2e/windows/start-folder.ps1` (new) against the branch's release build: 6 passed, 0 failed. Every window ran
  on a desktop of its own; no key or pointer input was sent. A terminal start is a launcher with a console
  (`CREATE_NO_WINDOW`), a shortcut-like start one without (`DETACHED_PROCESS`).
- `scripts/e2e/windows/restore-cmd.ps1` with `HAETTY_E2E_QUIET=1` (new: windows on their own desktop, no idle desktop
  needed, any key or pointer call stops the script): 15 passed, 0 failed. This is the first real run of the
  `--start-folder launch` arguments the home branch put into `kit.ps1`'s `Open-Gui` (its `-Restore` branch).
- Not run: the other Windows scripts edited on the home branch. `lib.ps1`'s `Start-Gui` runs only in scripts that send
  keys; `newtab-program.ps1`, `profiles.ps1`, `settings.ps1`, `themes.ps1`, `soak.ps1` send keys; `daemon-crash.ps1`
  and `daemon-kill-shells.ps1` start their window on the desktop in use with `Start-Process` and do not use `lib.ps1`.
  Linux: not run here (kramers).
- No one-hour soak (the rule of 2026-12-23).

## Merged on kramers (2026-12-24)

Merge `e960d13` into `main` after G1 (`2daec88`), in the worktree `WTF`. Conflict: `docs/waiting-for-person.md`, where
main had rewritten item 30 (answered, being built) and added 31; item 30 goes as this branch does, 31 stays. Reviewed:
`started_from_terminal` (its one comment is the `// SAFETY:` form the comment check allows), `StartFolder`, the tests,
the Windows scripts; no protected path. The Linux e2e windows start with stdin from `/dev/null` and output to a file,
so they are not "from a terminal" and `start-folder.sh`'s default case still opens at home.

Checked on Linux (`HAETTY_TEST_TMP=/tmp/ht-g1`, through `tools/heavy.sh`):
- `scripts/gate.sh` on the merge before its commit (`tools/stage/c.sh`): 19 steps, `GATE fail=0`; `cargo test` 968
  passed, 0 failed, 12 ignored; self-tests 420 passed; `haetty` 16 203 760 bytes stripped (+320 against G1).
- `tools/check-range.sh origin/main..e960d13`: `d8bfc94` and `e960d13` built, 0 failing.
- `scripts/e2e/run-all.sh` at `e960d13`: 44 scripts, 0 with a failure; `startfolder` 7 of 7, `gitrun` 19 of 19,
  `leftovers` 3 of 3.
- Not run on Linux: `start-folder.ps1` and the `HAETTY_E2E_QUIET` paths (Windows only); a real start of haetty from
  a terminal on Linux (`auto`'s Linux side is covered by `StartFolder::at_home`'s unit test, not by a window run); the
  one-hour soak (the person: none).

