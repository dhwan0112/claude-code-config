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
