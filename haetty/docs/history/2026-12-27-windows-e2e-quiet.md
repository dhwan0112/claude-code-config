# 2026-12-27: key-only e2e scripts move to a desktop of their own

Branch `windows/2026-12-27-e2e-quiet`: `windows/2026-12-27-quiet-keys` `ac06125` with `windows/2026-12-27-kit-stop`
`54a332a` merged in, then the helper, then one commit per script. The scripts used to need an idle PC, because their keys
went to the desktop in use.

## Choices made

- **`Keys` itself posts in quiet mode**, in the words the scripts already use, so a script moves with one line and its
  checks stay as they are.
- **The size of the window is real there too.** `Set-Cells` ran only on the desktop in use; without it `diff-dock.ps1`
  would have compared frames over a width of 0 pixels and passed.
- **Hangul is refused.** A posted `VK_PACKET` key brings no character. `tabs.ps1` types a Hangul name and stays as it is.
- **Scripts that need the pointer stay as they are**: `coordinator`, `diff`, `inline-diff`, `links`, `remap`, `select`,
  `settings`; and `themes`, whose two windows take the focus from each other.

## Checks (Windows PC in use, one heavy slot, three scripts at a time)

| Script | Result on its own desktop |
|---|---|
| `test-quiet.ps1` | 4 parts passed, 0 failed |
| `processes.ps1` | 12 passed, 0 failed |
| `orchestrator.ps1` | 17 passed, 0 failed |
| `restore-cmd.ps1` | 15 passed, 0 failed |
| `diff-dock.ps1` | 16 passed, 0 failed |
| `connections.ps1` | 18 passed, 0 failed |

No process was left. The variable was set for the run from outside; each script now sets the same value itself. The haetty
under test is a debug build of `main` `acd11a9` with the Git branch. The whole gate was not run.

## Six more scripts, one at a time

| Script | Result on its own desktop |
|---|---|
| `messages.ps1` | 36 passed, 0 failed |
| `sessions.ps1` | 47 passed, 0 failed |
| `lessons.ps1` | 27 passed, 0 failed |
| `title-save.ps1` | 10 passed, 0 failed |
| `profiles.ps1` | 9 passed, 0 failed |
| `newtab-program.ps1` | 11 passed, 0 failed |

Each script set the variable itself, and no process was left. The haetty under test is a debug build of this branch at
`6533345`.

- `title-save.ps1` failed two checks at first: a window on another desktop gives this process no `MainWindowTitle`.
  `Quiet-Title` reads it on that desktop; then the script passed, and `test-quiet.ps1` again (4 parts).
- `messages.ps1` looks for its second window with `Has-Window`, since the window handle is empty there too.
- `sidebar.ps1` stays on the desktop in use: it types a folder name with Hangul, and stopped there after 11 checks.
  Leaving the Hangul out would weaken the check.
- Not moved yet: `fleet`, `remote`, `remote-messages`, `ssh`, `tailscale`, `update`. `real-claude-check` waits for a word
  of its own from the person.

## The scripts with a remote side (branch `windows/2026-12-27-e2e-quiet-2`)

Approved by the person, with the condition that the code that ends processes was read first. That reading found
`Stop-Gui`'s end of a daemon by its id alone; `53cd211` corrects it, and these runs had the correction.

| Script | Result on its own desktop |
|---|---|
| `remote-messages.ps1` | 17 passed, 0 failed |
| `fleet.ps1` | 32 passed, 0 failed |
| `tailscale.ps1 -Window` | 52 passed, 0 failed |
| `remote.ps1 -Window` | 53 passed, 0 failed |
| `ssh.ps1 -Window` | 70 passed, 0 failed (second run) |

One at a time; no process was left. No other machine was reached: the remote side is the test sshd on 127.0.0.1, and
the tailscale is a fake. The haetty under test is a debug build of `6533345`.

`ssh.ps1 -Window` followed: 70 passed, 0 failed, 115 s, no process left. Its first run had 69 passed and 1 failed, in a
part without a window. With Git's ssh.exe the check of the host's command typed `exit` as soon as the command's text was
on the screen, before the shell that follows it had shown its prompt, and the session did not end in 20 s. The check now
waits for the prompt. One run each way; with Windows' ssh.exe it passed both times.
