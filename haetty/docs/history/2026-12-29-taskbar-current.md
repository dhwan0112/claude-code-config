# 2026-12-29: an old taskbar pin opens the newest version (item 106)

The person's taskbar icon opened 0.11.0 after the update to 0.13.0. Nothing had been rolled back: the pin's target was
`...\Programs\haetty\0.11.0-d420be317e76\haetty.exe`, and an update changes `current`, never a pin. The person approved
the two changes below ("106 승인", relayed by the coordinating session).

## Cause

- The Start menu shortcut on that PC was made before the installer gave it an AppUserModelID, and an in-app update does
  not touch it. The window had the ID only on its process.
- By Microsoft's documentation a window without relaunch properties is pinned as the program that runs. That program was
  the version's own folder.

## What changed

- `updater::hand_over`: an older version's program starts `current\haetty.exe` in its place when `current` is newer.
- `taskbar.rs`: the window carries the relaunch command, name, icon and ID, so that a pin made from it holds `current`.

## Choices made

- **The older version stays while the running daemon accepts its protocol.** Not in the approved wording. Handing over
  then could swap a window with its tabs for "old daemon still running", because another protocol is refused. The daemon
  ends 10 s after the last window when no session is left; the next start is handed over. Limit: when both versions speak
  the same protocol a hand-over would do no harm, and the older version stays all the same, for as long as a window or a
  detached session keeps the daemon up.
- **An unclear answer keeps the older version.** Only "no daemon" and a refusal of the protocol version hand over. A busy
  pipe, a denied access or a broken answer may hide a daemon with the person's tabs.
- **Plain paths.** `layout::detect` resolves the executable, so an installed form holds `\\?\C:\...`. Whether the taskbar
  takes such a path is not known; the window and the hand-over use the plain spelling. The first version of this branch
  missed it because its tests made the form by hand (found by the reader).
- **A start asked by another haetty window is not handed over.** That window writes the new process's pid into the tab
  set; a process that ends at once would leave a dead pid there.
- **A start from a terminal is not handed over.** Whoever names a version's own file there wants that version.
- The same version with another commit is not "newer": the commit says nothing about the order.
- `relaunch` is not used: it ends with 0 even when nothing started. `hand_over` goes on with this version then.
- The Start menu shortcut and `install-stable.ps1` are untouched (a separate question to the person).

## Checked

- `updater::` and `taskbar::` tests on Windows: with the new behaviour switched off 5 of the 11 fail (three of the hand-over,
  two of the window properties); as committed 11 pass.
- The properties are set on a real window that is never shown, read back, and gone after the drop.
- After the first reading: the plain path and the unclear answers each have a test that fails without its fix (2 of 12
  fail). The window test takes its form from `layout::detect` in a test installation.
- At `547c5d3d`, whole workspace on Windows: clippy with warnings as errors and the build of all targets clean, unit tests
  1906 passed, 0 failed.
- `git merge-tree` with batch 5 `85749648`: the code merges by itself; `docs/CHANGELOG.md` conflicts at its top, where both
  add an entry (keep both). The merged tree was not built.

## Not checked

- A real pin: that Windows takes `current\haetty.exe` from the window, and the correction by hand in the README. Both
  need the person's taskbar.
- Linux: nothing was built or tested there. `update.ps1` was not run (it puts windows on the desktop in use).
- The hand-over between two real programs, and that the new window comes to the front. A dev instance never has the
  versioned form, and tests start no stable instance.

## Found on the way, not changed

- `start_guard` after a rollback on Windows starts `current` itself, a folder, not `current\haetty.exe`, and then ends:
  read in the code, not run. Fixed after this branch: `2026-12-29-rollback-start.md`. The rollback by `restart_after_close` uses `launcher` and is not affected.
