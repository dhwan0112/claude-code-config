# 2026-12-23: `start-folder`, a window's first tab at home

The person asked on 2026-12-23 (relayed from another session, their words cited): "기본 스타팅 위치도 cd ~ 로 하게 할
수 있나 hatty 기본설정으로" (can the starting place be `cd ~`, as haetty's default setting). Branch
`windows/2026-12-23-home`, from `origin/main` `80b3e02`. kramers was preparing 0.12.1 from `main` at the time; this
branch is not meant for it (see "Version" below). Nothing was merged; the stable install and the person's windows were
only read.

Two later answers of the person's, relayed the same day: "새 탭도 홈에서" (new tabs at home too), then "둘다 옵션을
남겨. 기본 설정은 보던탭의 폴더 기준으로 가는거, 설정에서 항상 홈에서 시작으로 설정도 선택 가능하게" (keep both as
options: by default a new tab follows the tab being viewed; the settings can choose "always start at home"). The last
one is followed: `new-tab-folder` below.

## What changed

- A new setting `start-folder` (`home` / `launch`, default `home`; settings panel group Terminal, `--start-folder`,
  config file; live: read each time a tab opens without a folder of its own).
  - `home`: the home folder, `%USERPROFILE%` on Windows and `$HOME` elsewhere. An unset or empty home falls back to
    `launch`.
  - `launch`: what every version did before: the folder the window was started in, with `%SystemRoot%`, `System32`
    and `SysWOW64` replaced by `%USERPROFILE%` on Windows.
- It decides a window's first tab, and a new tab when the active tab has no folder.
- A second setting `new-tab-folder` (`active` / `home`, default `active`; panel, `--new-tab-folder`, file; live): a
  new tab opens in the active tab's folder as before, or with `home` always in the home folder. A shell profile's new
  tab (Ctrl+Shift+1 … 9) is a new tab and follows it too. Not changed under either value: tabs and conversations
  reopened from a tab set, workers in their worktree, a remote host's tabs (their session is made from their own
  folder by `create_remote`), a running session. `config::tab_folder` holds the rule and its test covers each case.
- `App::start_cwd` now computes the folder when a tab opens, from the working folder kept at start, so the setting
  applies without a restart. On Linux the home is now read too (it was Windows only before).
- The e2e scripts (Linux and Windows) start their windows with `--start-folder launch`, so they keep opening in their
  run folder as before. The Linux ones were edited without a run here (`bash -n` only); the next Linux e2e run checks
  them.

## Choices made

- **Two settings, not one.** The first tab (nothing to follow) and later tabs (the active tab to follow) differ; the
  person's last answer keeps following the active tab as the default for new tabs while the first tab's default is
  home, which one setting cannot hold.
- **Name and values.** `start-folder` with the choices `home` / `launch`, `new-tab-folder` with `active` / `home`, like the other two-word choice settings
  (`selection-esc`, `settings-button`). A path value (`start-folder = D:\work`) was left out: the person asked for home,
  and a path setting needs its own checks (missing folder, `~`, quoting); it can be added as a third form later without
  changing the meaning of the two words.
- **A start from a terminal also goes home.** `cd repo` then `haetty` (or `haetty -- claude`) now opens the first tab in
  the home folder, not in `repo`. Telling the two starts apart was looked at:
  - Windows: `haetty.exe` is a GUI program; the only sign of a terminal is a console of the parent, which haetty sees
    only by attaching to it (`AttachConsole`, as `main.rs` does for command output). A window that stays attached to its
    parent's console is tied to that console's lifetime, and a start from a haetty tab, Windows Terminal or Explorer
    each differ.
  - Linux: stdin a tty is a usable sign, but the e2e and launcher starts all redirect it.
  - One rule that does not depend on how haetty was started is easier to predict, and `--start-folder launch` keeps the
    old behaviour for one start. Ghostty instead defaults to the launch folder from a terminal and to home from a
    desktop launcher; that is the alternative if the person wants it (waiting list below).
- **Shortcuts read only.** On this PC the Start menu shortcut starts in `%USERPROFILE%` and the pinned taskbar
  shortcut targets the 0.11.0 version folder's `haetty.exe` and starts in that folder. That pin is probably why the
  first tab opened in the install folder. The pin is the stable install's and was not changed; with `start-folder =
  home` its start folder no longer matters, but it still starts 0.11.0, not `current`.

## Version

SELF-HOSTING "Releases": a patch (`0.n.m`) allows no "changed default that changes what the person sees". A first tab
that opens at home instead of the launch folder is such a change, so this goes into the next minor, 0.13.0, not a
0.12.x. With the default `launch` it would fit a 0.12.x, but then it would not do what the person asked.

## Verified here (Windows, light, the PC in use)

- `cargo test -p haetty-gui` (2 jobs, below-normal priority, the gate's test environment): 595 passed, 0 failed, 13
  ignored, the reference frames included (the new row moves none of them).
- `cargo clippy --all-targets -p haetty-gui`, `cargo fmt --check`: clean.
- `bash -n` on every edited `.sh`, the PowerShell parser on every edited `.ps1`: no errors.
- Not run: the window e2e scripts (they take focus; the person's rule of 2026-12-22), Linux.

## Waiting for the person

- Should a start from a terminal keep its folder (Ghostty's way), or does home always stay?
- The pinned taskbar shortcut starts 0.11.0; re-pinning from the Start menu entry (which targets `current`) fixes it.
