# 2026-12-19: the Windows choices that kramers could build

Branch `windows/2026-12-19-choices`, at main `159d43f`, built on kramers (Linux) for the Windows PC's session. It is
not merged. Three steps, each a commit of its own on the Windows PC's side; sources: the person's decisions of
2026-12-19 ([2026-12-19-decisions.md](2026-12-19-decisions.md)) and the rows of section A in
[2026-12-17-windows-left.md](2026-12-17-windows-left.md).

## Step 1: the refusal of a Windows host (C 7, bridge-only)

- Built: `refusal` in `crates/haetty-gui/src/remote_install.rs` says
  `HOST: a Windows host is reached by the bridge only: nothing is installed` (it said `a Windows remote: not yet (PW)`).
  The neighbours read `HOST: {uname}: only Linux x86_64 is installed` and `HOST: ...: nothing is installed`; this
  one ends the same way.
- Tests: the unit test `refusal` in `remote_install.rs` and the line in `scripts/e2e/remote-install.sh` (Linux only).
- README quoted the refusal as "refuses any other host"; it now quotes the new text.
- Windows PC: nothing to run; the text is shared code.

## Step 2: copy-on-select to the clipboard on Windows (C 9)

- Linux today: `true` (default) puts a finished selection into the primary selection; `clipboard` into the primary
  selection and the clipboard; `false` nowhere (`select_release` in `app_select.rs`, README's row). Windows had no
  primary selection, so `true` copied nothing and `clipboard` copied to the clipboard only.
- Reading taken: "as on Linux" means that wherever Linux copies to the primary selection, Windows copies to the
  clipboard. So `true` and `clipboard` both end in the clipboard on Windows (for `clipboard` that is what it did
  already), `false` copies nothing. The middle-click paste stays absent on Windows. The other reading, `true` as
  "clipboard only" on Linux too, would change Linux and was not asked for.
- Built: `select_target(mode, has_primary) -> Option<Target>` (pure) and the constant `HAS_PRIMARY`
  (`cfg!(not(windows))`) in `crates/haetty-gui/src/app_select.rs`; `select_release` calls it. Three unit tests run on
  Linux for both values of `has_primary`. README's two places (the text under the selection table and the settings
  row) say it.
- Consequence the person accepted with C 9: every finished mouse selection replaces what the clipboard holds on
  Windows. `copy-on-select = false` stops it.
- `scripts/e2e/windows/select.ps1` expected `copied N bytes to Primary` and an unchanged clipboard sequence number; it
  now expects `Clipboard` and a changed sequence number, saves the clipboard's text at the start and puts it back at
  the end (text only; another clipboard format is lost). Not run.
- Windows PC: run `scripts\e2e\windows\select.ps1` (expect every line OK, the last one now "sequence number changed");
  by hand: drag over some text in a Windows window and paste elsewhere (Ctrl+V): the dragged text arrives; with
  `copy-on-select = false` it does not.

## Step 3: a tray balloon when the window is unfocused (waiting 9 (a))

- Linux today: the attention code in `app.rs` sets the taskbar or urgency hint when the window is unfocused and a
  tab goes to Wait or Ask, and, with `notifications` on, runs `notify-send` with the title `<product> — <tab>` and the
  body "Claude Code asks you something" or "Claude Code is waiting for you" for 8 s.
- Built: `crates/haetty-gui/src/balloon.rs`. Pure and shared: `notice(notifications, focused, now, tab)` (the same
  triggers and texts; `app.rs` no longer builds them, and Linux's `notify-send` takes its title and body from it, so
  the Linux text is the same function's), `fit` (Win32's fixed UTF-16 fields) and `Lifetime` (when the icon is added,
  renewed, due and cleared). Windows only: `Tray`, `Shell_NotifyIconW` with `NIM_ADD` (icon and tip), `NIM_MODIFY` with
  `NIF_INFO`, `NIM_DELETE`. The attention state, the input hold and the permission-prompt path are not touched:
  `notice` only reads the attention it is given.
- Removal of the icon on every path: the 8 s tick (`Win::tick` wakes for it), `WindowEvent::Focused(true)`, `Drop` of
  `Tray` (field `tray` is first in `Win`, so it goes before the window), and `notifications = false` never shows one.
  Another notice while one is shown renews the balloon and the 8 s. A failed add or modify is logged at debug level
  and leaves no icon.
- Assumptions (not verified on Windows): a balloon from `NIF_INFO` shows on the current Windows (it is shown as a toast
  by Windows 10 and 11, with the icon's own name); `NIIF_RESPECT_QUIET_TIME` keeps it away during Focus Assist; the
  embedded icon resource 1 (`build.rs`) loads with `LoadIconW(GetModuleHandleW(null), 1)`; with no callback message
  (winit owns the window procedure) Windows still shows the balloon and a click on it does nothing; `NIM_DELETE` right
  after a balloon removes it at once.
- DESIGN section 2 ("an OS notification only when the window is unfocused") is unchanged and holds: nothing is shown
  while the window has focus, no sound, no animation of ours.
- Not a toast notification (WinRT, needs an app registration): README says so.

### What the Windows PC runs

1. `cargo clippy --all-targets -- -D warnings` for `haetty-gui` on Windows and `cargo test -p haetty-gui`
   (the `balloon` tests are platform-neutral).
2. `scripts\e2e\windows\select.ps1` (step 2). The existing e2e scripts that put the window out of focus must still pass;
   with `notifications` on they now add a tray icon while a balloon is shown: if one of them counts windows or
   processes, note it.

### What the person looks at (a notification can only be seen)

1. Start a dev or release haetty on Windows with `notifications = true` (the default); open a Claude Code tab.
2. Give the tab a prompt that makes Claude Code stop and wait (a short question), then click another window so haetty
   is not focused before Claude Code answers.
3. Expected: the taskbar button of haetty flashes (as before); a balloon or toast appears near the notification area
   with the title `haetty — <tab name>` (the product name, a dash, the tab's name) and the text
   "Claude Code is waiting for you" (or "Claude Code asks you something" when it asks a permission question). A small
   haetty icon is in the notification area (possibly in the overflow) while the notice is on screen, and no text of
   the session is anywhere in it.
4. Expected end: about 8 s later the icon is gone; or earlier, when you click haetty's window to focus it. While
   haetty is focused no notice comes at all.
5. Set `notifications = false` (settings panel or config) and repeat: the taskbar flashes, nothing else appears, no
   icon.
6. Close the window while the balloon is up: the icon must go with it. A ghost icon that stays until the mouse passes
   over it is a failure of step 3; say so.
7. If nothing appears: look at Windows' Focus Assist (do not disturb) and "Notifications" settings first, then at the
   log (`tray balloon: NIM_ADD failed` at debug level).

## On current main, 2026-12-29 (Windows PC)

Branch `windows/2026-12-29-choices-r`: `main` at `f3ff0553` with this branch's three commits merged in.

- `main` had gained a second notice, `program_noticed` (an agent program ends its turn). It goes through the same
  `Notice` (`Notice::of`), so it shows as a balloon on Windows, as it already runs `notify-send` on Linux.
- Run on Windows: `cargo clippy --workspace --all-targets -- -D warnings` clean; `cargo test --workspace --lib --bins`:
  every test passed but `reftest::reference_frames`, which fails on `main` too: only the `layout-*` frames, not recorded
  for Windows yet, are missing.
- Windows has one clipboard for all desktops of a session, so a script that drags over text (`select.ps1`,
  `inline-diff.ps1`) would overwrite the person's clipboard, on a hidden desktop as well. `HAETTY_TEST_CLIPBOARD=memory`
  (read only with `HAETTY_TEST_TMP`) keeps a test window's clipboard in its own memory; `lib.ps1` sets it for every
  script, and `select.ps1` now checks that the system clipboard's sequence number did not change.
- `remote-install.ps1` expected the old refusal of a Windows host; it expects the new one.
- Not run: the balloon (it can only be seen); `select.ps1`, `inline-diff.ps1` and `remote-install.ps1` after these
  changes.
- Step 1: the person reopened C 7 on 2026-12-29 (Windows as a `remote install` target), so its text may change again.
