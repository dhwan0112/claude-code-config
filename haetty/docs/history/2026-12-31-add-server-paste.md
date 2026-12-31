# 2026-12-31: "Add a server" waits for the shell's prompt

Local branch `local/2026-12-31-add-server-paste` on `61aa8131` (`windows/2026-12-31-add-server-shell`), given by the
coordinating session. Not pushed: a push needs the person's approval. No protected path and no protocol change.

## What was wrong

`run_connection` pasted right after `open_spec`. `61aa8131` gives the tab haetty's `ZDOTDIR` again, but without it (an
integration off, a shell with arguments) and without a `.zshrc`, zsh starts its first-run screen and takes the text.

Measured on Linux by the session there (zsh 5.9, bash 5.3.9), how long after the start bracketed paste is switched on:

| Shell | Bracketed paste on |
| --- | --- |
| zsh, no `.zshrc` | not while the first-run screen is there; 640 ms after `q` |
| zsh with a `.zshrc` | about 665 ms |
| bash | 18 ms |
| dash | never |

fish was not measured; that it switches bracketed paste on is taken from the design.

## Choices made

- Only zsh, bash and fish are waited for, by the program's file name. Another program may never switch it on, and would
  then never get the text it gets today.
- 5 s without it: nothing is typed, because it is not known who would read it. The command is in the status row for
  15 s instead.
- A bash with bracketed paste switched off in `.inputrc` therefore gets the hint and not the text. That is a step back
  for that setting: before, the text was typed. Kept, since haetty cannot tell it from a program that waits for keys;
  the person may decide otherwise.
- Keys typed during the wait do not cancel it: `q` in the first-run screen is the way to the prompt. If another program
  with bracketed paste is started within those 5 s, it gets the text.
- Windows is as before (`tells_its_prompt` is false there for every program): not measured there, and no fault known.
- The log says that the text was typed or not, never the text.

## Checks

Windows:

- Two new unit tests: which programs are waited for (none on Windows), and what happens at which time. `cargo test -p
  haetty-gui --tests`: 0 failed (the program's own: 1307 passed; 0 failed).
- `scripts/e2e/windows/connections.ps1` with a windowed build, so that Windows types as before: 18 passed, 0 failed.

Not run: the way itself, from the shell's first screen state to the typed text. It runs only on Linux:
`scripts/e2e/connections.sh`, the zsh cases included, was written here and only checked with `bash -n` and shellcheck.
