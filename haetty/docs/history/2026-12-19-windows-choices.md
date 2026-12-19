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
