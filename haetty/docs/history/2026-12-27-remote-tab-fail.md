# 2026-12-27: a remote tab that cannot start says so (waiting item 93)

Branch `windows/2026-12-27-remote-tab-fail` from `main` `efac9f6` (the 0.13.0 candidate). The Windows check of the Git screen's remote tabs
(`windows/2026-12-27-git-remote-twin` `5f0e788`) found that a haetty daemon on Windows cannot start a remote tab's
`/bin/sh`, and that the window does not say so. The person decided that such tabs are not supported for now and that
the failure is to be shown as one.

## What was wrong

The remote daemon answers a refused start with its reason. `realize` only logged it, and the tab stayed "not live".
Its line then came from the link, which has none while it is up, so the tab said `HOST: connecting` for good, and Enter
said `not sent: HOST is not connected`. Every later tab on that host tried the refused one again without a word. The
Git screen closed as soon as the tab existed. The code is the same for a remote on any system.

## Choices made

- **The words are the existing ones.** DESIGN §2 has `HOST: <why> · Enter to retry` for a refused connection. The person
  approved it on 2026-12-27 for a refused tab start too, with Enter trying the start again. `docs/design/` is unchanged.
- **Only Enter tries again**, by the same approval. A link that was lost and came back tries every tab of the host once
  more, as it always did; the reason is forgotten when the link is lost.
- **Other keys in such a tab are dropped without a hint.** The old hint says that the host is not connected, which is
  untrue there, and a new one would be new words.
- **The Git screen asks first and makes the tab afterwards.** Its link is always up, so the answer comes at once. A
  refusal leaves the screen, with the reason on its note line, and no tab that has to be closed.

## Checks

On Windows, debug, `haetty-gui` only, 2026-12-27:
- `cargo clippy -p haetty-gui --all-targets -- -D warnings`: clean. The same crate checked for Linux
  (`--tests --no-default-features`, a type check): clean.
- `cargo test -p haetty-gui --bin haetty`: 892 passed, 3 failed, 12 ignored. The 0.13.0 candidate's own run had 888
  passed and the same three failures (`gitrepos` and `gitscreen`, Windows paths; `reference_frames`, 27 frames without
  a Windows file). 70 frames identical in both, 0 different.
- The four more are new: a daemon on 127.0.0.1 that refuses a start shows its reason in the tab's line, another tab's
  start leaves the refused one alone, Enter alone tries it again; a link that is down shows its own line; the start
  behind the Git screen's keys gives back the refusal with the host; the Git screen stays with it on its note line.

Not checked: the window itself with a remote daemon that refuses (the tests cover the tab's state and the parts the
window calls, not `realize` or `open_remote_in` in a window), the tests on Linux, the whole gate.
