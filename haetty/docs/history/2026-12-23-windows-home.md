# 2026-12-23: `start-folder`, a window's first tab at home

The person asked on 2026-12-23 (relayed from another session, their words cited): "기본 스타팅 위치도 cd ~ 로 하게 할
수 있나 hatty 기본설정으로" (can the starting place be `cd ~`, as haetty's default setting). Branch
`windows/2026-12-23-home`, from `origin/main` `80b3e02`. kramers was preparing 0.12.1 from `main` at the time; this
branch is not meant for it (see "Version" below). Nothing was merged; the stable install and the person's windows were
only read.

## What changed

- A new setting `start-folder` (`home` / `launch`, default `home`; settings panel group Terminal, `--start-folder`,
  config file; live: read each time a tab opens without a folder of its own).
  - `home`: the home folder, `%USERPROFILE%` on Windows and `$HOME` elsewhere. An unset or empty home falls back to
    `launch`.
  - `launch`: what every version did before: the folder the window was started in, with `%SystemRoot%`, `System32`
    and `SysWOW64` replaced by `%USERPROFILE%` on Windows.
- It decides a window's first tab, and a new tab when the active tab has no folder. Not changed: a new tab opens in
  the active tab's folder; tabs and conversations reopened from a tab set keep their folders; a running session keeps
  its folder.
- `App::start_cwd` now computes the folder when a tab opens, from the working folder kept at start, so the setting
  applies without a restart. On Linux the home is now read too (it was Windows only before).
- The e2e scripts (Linux and Windows) start their windows with `--start-folder launch`, so they keep opening in their
  run folder as before. The Linux ones were edited without a run here (`bash -n` only); the next Linux e2e run checks
  them.

## Choices made

- **Name and values.** `start-folder` with the choices `home` / `launch`, like the other two-word choice settings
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

- `cargo test -p haetty-gui` (2 jobs, below-normal priority, the gate's test environment): 594 passed, 0 failed, 13
  ignored, the reference frames included (the new row moves none of them).
- `cargo clippy --all-targets -p haetty-gui`, `cargo fmt --check`: clean.
- `bash -n` on every edited `.sh`, the PowerShell parser on every edited `.ps1`: no errors.
- Not run: the window e2e scripts (they take focus; the person's rule of 2026-12-22), Linux.

## Waiting for the person

- Should a start from a terminal keep its folder (Ghostty's way), or does home always stay?
- The pinned taskbar shortcut starts 0.11.0; re-pinning from the Start menu entry (which targets `current`) fixes it.
