# A key the IME took was also sent to the program on Windows (2026-12-29)

Branch `windows/2026-12-29-ime-process-key`, on `main` `ba35c06d`. Given to this session by the coordinating session.
Not merged by this session.

## The report

The person, 2026-12-29, in the coordinating session's window: "그리고 백스페이스도 조금 이상함 입력창에서. 확인 바람 ."
Their window was 0.11.0 at the time. Asked by the coordinating session whether one Backspace in the last syllable,
still being composed, takes a jamo off it and also deletes the character before it: "정확히그 증상". Which input field
was not said. The fix's push: "110 푸쉬 바람" (waiting item 110), relayed by the coordinating session.

## What was measured, and what is inferred

Measured (a dev window of `main`'s build `5b0ea439` on the quiet desktop, a program in its tab that records the bytes
it gets, key messages posted to the window; a temporary copy of `keypad.ps1`):

| posted key-down | legacy | kitty flag 1 |
|---|---|---|
| Backspace, `VK_BACK` | `7f` | `7f` |
| Backspace, `VK_BACK`, three downs (held) | `7f 7f 7f` | `7f 7f 7f` |
| `VK_PROCESSKEY` with Backspace's scan code | `7f` | `7f` |
| the same, three downs | `7f 7f 7f` | `7f 7f 7f` |
| `VK_PROCESSKEY` with Enter's scan code | `0d` | `0d` |
| `VK_PROCESSKEY` with Tab's | `09` | `09` |
| `VK_PROCESSKEY` with Escape's | `1b` | `1b 5b 32 37 75` |
| `VK_PROCESSKEY` with a letter's, with Space's | nothing | nothing |

Read in the code: winit 0.30.13 on Windows makes a `KeyEvent` of every key-down, also one whose virtual key is
`VK_PROCESSKEY` (the value Windows puts there when the IME has taken the key): physical key from the scan code,
logical key `NamedKey::Process`, no text. `Win::keyboard` held a key back with `input::ime_owns_key` only when a
composition was shown and the press had text; this one has none, went on, and `key_input` made `Key::Backspace` of
its physical key, which the encoder sends as `7f`. The guard, `input.rs`, `encode.rs` and the winit version are the
same at `haetty-v0.11.0`, `haetty-v0.13.0` and `main`; the end of `Win::keyboard` gained only `view_blocks` after
0.11.0. The guard was written and tested with ibus over XIM on Linux; the person's check of the Microsoft Korean IME
on Windows (`2026-11-19-pm.md`, item 20) was never run.

Inferred, not measured: that the Microsoft Korean IME gives the Backspace it uses inside a syllable to the window as
`VK_PROCESSKEY`. No IME can be driven on the quiet desktop (a posted message does not pass through one), and the
desktop in use is not this session's to type on. The symptom this predicts is the one the person confirmed; the cause
is closed only by their check on the fixed build (below).

## What changed

`input::ime_took` says whether a key's logical key is `NamedKey::Process`; `input::ime_owns_key` holds such a press
back whether a composition is shown or not. Nothing else changed: the Ctrl and Super exception now covers both
rules, so a marked press with Ctrl or Super is sent as on `main`, and a release is sent as before.

## Choices made

- **The mark Windows gives, not the composition state or the text.** A key the IME took has no text with or without
  a shown composition (the first jamo of a syllable is taken before any preedit exists), so only the mark tells it
  from a key that types nothing.
- **In the guard at the top of `Win::keyboard`, where the text rule is.** So such a press also no longer clears the
  selection or hides the gear by itself; the commit that follows clears the selection as on Linux, where these
  presses never arrive. Its key name for haetty's own views was `process`, which none of them binds (the settings
  panel read; the others not read to the end).
- **Every key with the mark, Enter, Tab and Escape too.** The mark says the IME used the press. Which of these the
  Korean IME ever takes (a Hanja candidate list, by guess) was not found out. By reading, an IME that wants the
  window to act on a key it was given hands it back with `WM_IME_KEYDOWN`, which winit leaves to Windows' default
  handling, and that makes an ordinary key-down of it: a second event, without the mark, which is sent.
- **Not with Ctrl or Super held.** The exception that keeps Claude Code's Ctrl+C alive during a composition stays
  for marked presses: whether an IME ever marks a Ctrl combination, and what it then does itself, is not known, so
  these are sent exactly as on `main`.
- **Presses only.** What virtual key the release of a taken key carries was not measured; releases are sent as
  before (the legacy encoding ignores them, the kitty encoding reports them only when a program asks for events).
- **Rows in `keypad.ps1`, not a script of their own.** That script already posts a virtual key with a scan code and
  reads the program's bytes; a new script would have been a copy of its 470 lines.

## Checks (Windows 11, x86_64-pc-windows-gnu)

- `cargo test -p haetty-gui --bins input::`: with the mark ignored in the working tree
  `a_key_press_the_ime_took_is_not_sent_composing_or_not` failed and the other 9 passed; as committed 10 passed.
- `keypad.ps1` with its six new rows (quiet desktop, release builds): the fix 54 passed, 0 failed; `main`'s build
  `5b0ea439` 50 passed, 4 failed (the rows of a Backspace, Enter, Tab and Escape with `VK_PROCESSKEY`: `7f`, `0d`,
  `09`, `1b` at the program), so the rows fail without the fix. No process of a run was left.
- On the tree of the commit: clippy of the workspace, all targets; `cargo test --workspace --lib --bins` 1901 passed,
  0 failed, 18 ignored; the integration tests of haetty-pty and haetty-core, 0 failed.
- Clippy of haetty-gui for `x86_64-unknown-linux-gnu` could not be run on this PC (the build script of `ring` needs
  a C compiler for Linux), so the change is not type-checked for Linux here. `NamedKey::Process` is a variant of
  winit's enum on every platform.

## Not done

- The Microsoft Korean IME itself: the person's check, on the fixed build as a dev instance:
  in a checkout of the branch `pwsh -ExecutionPolicy Bypass -File tools\dev-run.ps1` (it builds; the `version:` line
  it prints must name this branch's commit), then in the `[dev]` window, Hangul mode: (1) type two syllables and
  press Backspace once while the second is underlined: one jamo goes, the first syllable stays; (2) with the last
  syllable still underlined, Enter, an arrow key, Tab, Escape and Ctrl+C each act exactly once, not twice and not
  never; (3) Enter and Escape while a Hanja list is open.
- Linux and macOS: nothing run, not compiled either. By reading winit, X11 and Wayland never give `NamedKey::Process`.
- kitty flags above 1 (Claude Code asks for 1, or 5 without flicker, by the records): the guard is before the
  encoder, so the mode does not matter to it; not measured.
- haetty's own text fields other than the settings panel's: not read to the end.
