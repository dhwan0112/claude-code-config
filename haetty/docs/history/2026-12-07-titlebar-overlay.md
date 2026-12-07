# Fix: the integrated title bar's buttons with the settings panel open (2026-12-07)

The person found this on kramers (Wayland, `decorations = integrated`). While the settings panel was open, the title
bar's minimize, maximize and close buttons did nothing. They asked for a fix of its own before P10, verbatim (the
main part):

> 결함: Wayland(통합 제목 표시줄)에서 설정 화면이 열려 있으면 제목 표시줄의 최소화, 최대화, 닫기 버튼이 동작하지
> 않는다(내가 kramers에서 확인했다). 원인: app.rs의 WindowEvent::MouseInput 처리에서 Released 쪽이 "if
> win.settings_panel.is_some() { … return; }"을 "if b == Left && win.pressed_button.is_some() { title_release … }"보다
> 먼저 본다. … 4ff04b1(2026-11-16, PS)부터다.

## The cause

1. A press checks `title_press` first, so a press on a button sets `pressed_button`.
2. The release checked the settings panel before `pressed_button` and returned. The button never acted, and
   `pressed_button` stayed set. A later left release would then have been taken as that button's release.
3. The pointer must still be over the same button for that stale release to act, so it rarely shows.

This has been so since `4ff04b1` (PS, 2026-11-16).

## Every overlay, press and release (before the fix)

| Overlay | Press: title bar first? | Release: title button first? |
|---|---|---|
| Settings panel | yes (`title_press` is the first check) | **no**: the panel's branch returned first |
| Diff | yes | yes (the overlay has no release branch) |
| Session browser | yes | yes |
| Hosts | yes | yes |
| Connections | yes | yes |
| Lessons | yes | yes |
| Agent records | yes | yes |
| Palette | yes | yes |

There is no Processes overlay.

## The fix

- `mouse_route.rs` decides where a release goes, in this order:
  1. a title-bar button armed by the press;
  2. a link, the settings button or the sidebar armed by the press;
  3. a selection drag;
  4. a middle-button selection;
  5. the settings panel;
  6. the program.
- `app.rs` follows that order.
- Every left release clears the link, settings-button and sidebar flags. A left release with `pressed_button` set
  always goes to the button (`title_release` takes it), so no flag outlives its release.
- The order of a press is unchanged; the title bar was already first.

## Verified

- Unit tests (`mouse_route`, 2 passed):
  - with each of the 9 overlay states and every other flag armed, a left release with a title button armed goes to
    the button;
  - the settings panel keeps other releases from the program;
  - a right release never acts on the title bar.
- e2e `scripts/e2e/titlebar.sh` under `xvfb.sh`:
  - New step: `fake-wm.py` acts as a fake window manager that only listens. It uses libX11 through ctypes, with
    nothing to install. It sets `_NET_WM_STATE` from the client messages, and on `WM_CHANGE_STATE` Iconic it unmaps
    the window and sets `WM_STATE` Iconic.
  - Three overlays are checked: the settings panel (Ctrl+,), the session browser (Ctrl+Shift+O) and the palette
    (Ctrl+Shift+P). With each one open:
    - maximize must give `_NET_WM_STATE_MAXIMIZED_HORZ` (`xprop`);
    - maximize again must remove it;
    - minimize must unmap the window with `WM_STATE` Iconic (`xwininfo`, `xprop`);
    - close must end the window.
  - Run with the binary from before the fix (`1c13f89`): `TOTAL titlerun: 22 passed, 3 failed`. The 3 failures are
    the settings panel's maximize, minimize and close. The session browser and the palette passed.
  - Run with the fix: `TOTAL titlerun: 27 passed, 0 failed`. This includes the checks that the settings panel and
    the session browser really opened.
  - `titlebar.sh` was already part of `run-all.sh`.
- Windows: not affected. `Decorations::effective` makes `integrated` mean `native` on Windows (design/03), so the
  title bar is the system's.

## Found on the way: e2e scripts and the real home

- The first run of the new step opened the session browser with this machine's real `HOME`. `titlebar.sh` did not
  set `HOME`.
  - The dev daemon then read the real `~/.claude/projects` to list the conversations, in R3's `ListConversations`.
    It read only, and wrote its index into the run folder's state.
  - `titlebar.sh` now sets `HOME` and `CLAUDE_CONFIG_DIR` to its run folder.
- 22 other scripts under `scripts/e2e/` also set no `HOME` (listed with `grep -L 'HOME='`). Any of them that shows a
  sidebar or the session browser reads the real `~/.claude.json`, `~/.claude/skills` or `~/.claude/projects`. Since
  R3 the dev daemon does these reads; before R3 the GUI did.
  - This is the second time in two sessions; R3's `remote.sh` was the first.
  - The enforcement is the next commit (RULES #150).
    - `tools/check-e2e-home.sh` runs in the gate, with the self-test `tools/test-check-e2e-home.sh` (5 cases).
    - The 12 scripts that run haetty with the real `HOME` now call `haetty_claude_isolated` (`lib.sh`). It sets
      `CLAUDE_CONFIG_DIR` to the run folder and keeps `HOME`, so the user's fonts stay as before for the frames and
      screenshots.
