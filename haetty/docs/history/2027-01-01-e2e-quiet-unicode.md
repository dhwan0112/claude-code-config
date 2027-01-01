# quiet.ps1: a character the keyboard does not have (2027-01-01)

Branch `windows/2027-01-01-e2e-quiet-unicode`, on `windows/2027-01-01-test-root-false-home` `b11d786f`. Two Windows
scripts and documents only. No Rust, no protected file.

## What was seen

`sidebar.ps1` in quiet mode, once, with a release build of the fifteenth trial merge (`b20913aa`; `quiet.ps1`, `lib.ps1`
and `sidebar.ps1` are the same files there and on `b11d786f`), stopped at its twelfth check with
`quiet.ps1: '한' is no key of this keyboard`: the script types a folder name with Hangul into the tab. `Quiet-Keys` turned
each character into a key of the keyboard layout and threw for one that has none. No record of a pass of `sidebar.ps1`
in quiet mode was found.

## What was read and measured

- winit 0.30.13, `platform_impl/windows/keyboard.rs`: a `WM_CHAR` that comes with no key-down before it is dropped
  ("probably IME"). On a key-down the library peeks at the next keyboard message; when that is a `WM_CHAR`, it collects
  the characters that follow into the text of one key event. Several in a row are collected, so a pair of surrogates
  may come as two.
- A message-only window of a scratch program (nothing shown): a posted key-down of `VK_PACKET` (0xE7) makes
  `TranslateMessage` add a `WM_CHAR` whose character is 0, whatever the upper bits of `wParam` carry. So that key
  would put a NUL into the text. Key-downs of 0xE8, 0xFF, 0x07, 0x87, 0xFC and 0x00 make no `WM_CHAR`.
- The haetty window uses the text of a key event for a tab's input, and holds a key back for the input method only
  when its logical key is `Process`. This path gives no such key.

## What changed

- `Quiet-Read` gives a character without a key as its UTF-16 code units (one, or the two halves of a pair) instead of
  throwing. A modifier before one, and half a pair alone, throw.
- `QuietKeys.Text` posts, for one such character, the key-down of 0xE8, one `WM_CHAR` per unit and the key-up, then
  waits for the window as `Taken` does for a key.
- The window keeps the character only if the `WM_CHAR` lies in the queue when it takes the key-down. Two posts are two
  calls, and the window can take the first between them; the character would then be lost without an error. So the
  window's thread is held while the messages of one character are posted: `SuspendThread`, then `GetThreadContext`
  until it answers, because `SuspendThread` only asks and returns before the thread stands; `ResumeThread` in a
  `finally`. Nothing is called in between but `PostMessageW`, which needs nothing from the held thread. A script that
  is killed between the two calls leaves that window with its thread held. Nothing ends the window then (`Start-Quiet`
  is a plain `CreateProcessW`): it stays, as every window of a killed script does, until it is ended by its process
  id. The self-test cannot show this case.
- Only a living process that `Start-Quiet` started in the same script gets such a character (`$script:QuietOwn`, the
  process object kept with its handle); any other process id throws before anything is held.
- The path of a character the keyboard has is not touched. `Quiet-Type` takes letters and digits as before.
- `sidebar.ps1` is not changed.

## The loss without the hold, measured

A scratch program outside the repository: a message-only window with a `GetMessage` loop whose window procedure peeks,
on the key-down of 0xE8, whether a `WM_CHAR` is the next keyboard message, as winit does. 5,000 characters, each as
three posts, twice with and twice without the hold (16 processors, nothing else heavy running):

| | `WM_CHAR` not yet in the queue at the key-down |
|---|---|
| not held | 7 of 5,000 and 1 of 5,000 |
| thread held | 0 of 5,000 and 0 of 5,000 |

In the haetty window each of those eight would be a character lost without an error. Not measured: the same under
load, and in the haetty window itself.

## The self-test

`test-quiet.ps1` held the check that Hangul is refused. It now sends `a`, two Hangul characters, `b`, a pair of
surrogates and `c`, and expects the seven code units in order and, at each of the three empty keys, a `WM_CHAR` already
in the queue (its window peeks on that key-down, as winit does). That peek shows the order of the posts, not the hold:
the stand-in handles its messages between sleeps of a millisecond, so it would find the `WM_CHAR` there without the
hold too. Refused now: a modifier before such a character, half a
pair before a plain letter, half a pair alone, and such a character for a process that `Start-Quiet` did not start.

The first run of the new check failed with `2 drawn windows of process N on the quiet desktop`. The stand-in window
wrote every `WM_CHAR` to a text file as one character; for half a pair the write throws in .NET Framework, and the
unhandled exception in a window procedure opens the framework's error dialog: a second window of that process, on the
script's own desktop, not on the one in use. The units before the pair had arrived. The stand-in now writes the unit
first and leaves half a pair out of the text file; with that change alone the check passed on the next run. A script
whose own window throws will show the same "2 drawn windows".

## Runs

All on a hidden desktop with a release build of `b20913aa`, its script tree with only `quiet.ps1` and `test-quiet.ps1`
of this branch laid over it, a watch of the desktop in use and `terminal-starts.ps1` after each: no window seen, no
start of Windows Terminal, no program left.

| script | result | before the change |
|---|---|---|
| `test-quiet.ps1`, the stand-in window as it was | 9 passed, 1 failed (the new check: `2 drawn windows`) | |
| `test-quiet.ps1`, the stand-in mended | 10 passed, 0 failed | the check for Hangul was "refused" |
| `test-quiet.ps1` as committed (the refused ones named by their code points) | 10 passed, 0 failed | |
| `sidebar.ps1`, quiet mode | 21 passed, 0 failed | stopped at its twelfth check |
| `messages.ps1`, quiet mode | 36 passed, 0 failed | 36 passed, 0 failed |

`sidebar.ps1`'s check "the tab set keeps claude's arguments" reads the saved tab set for the folder name with Hangul,
so it shows that the characters reached the tab and the program in it. `messages.ps1` sends only characters the
keyboard has; its numbers did not change.

## What these runs do not show

- One run of `sidebar.ps1` and one of the committed self-test say nothing about a fault that comes rarely.
- A pair of surrogates reached the self-test's stand-in only. No run sent one to a haetty window; `sidebar.ps1` sends
  two Hangul characters.
- `tabs.ps1` types one Hangul character into a tab's name (its line 20). It is the only other script that sends a
  character without a key through these functions, and it was not run: it is not among the scripts run while the PC
  is in use.
- No script that passed in quiet mode before sent such a character, since each would have stopped at the refusal. So
  no passing quiet run changes its meaning. No script watches composed input (an input method) through this path; the
  characters come as finished text, not as a composition.
- A keyboard layout that has a key for a character keeps sending it as that key, so the same script can take the two
  paths on two PCs.
