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
- 5 s without it, in zsh: nothing is typed, because its first-run screen would take it. The command is in the status
  row for 15 s instead.
- 5 s without it, in bash or fish: the text is typed as before. Neither has a first-run screen, and a bash whose
  `.inputrc` switches bracketed paste off never tells its prompt. The first commit of this branch (`5d00a8ca`) gave the
  hint there too, which made that setting worse than before; the coordinating session decided against it. What is left
  is that the text comes 5 s later in such a bash.
- Keys typed during the wait do not cancel it: `q` in the first-run screen is the way to the prompt. If another program
  with bracketed paste is started within those 5 s, it gets the text.
- Windows is as before (`tells_its_prompt` is false there for every program): not measured there, and no fault known.
- The log says that the text was typed or not, never the text.

## Checks

Windows:

- Two new unit tests: which programs are waited for (none on Windows), and what happens at which time. `cargo test -p
  haetty-gui --tests`: 0 failed (the program's own: 1307 passed; 0 failed).
- `scripts/e2e/windows/connections.ps1` with a windowed build, so that Windows types as before: 18 passed, 0 failed.
- After the second commit (bash and fish at the limit): `cargo test -p haetty-gui --bins`, 1307 passed; 0 failed. The rest
  was not run again: that commit changes nothing on Windows.

Not run: the way itself, from the shell's first screen state to the typed text. It runs only on Linux:
`scripts/e2e/connections.sh`, the zsh cases included, was written here and only checked with `bash -n` and shellcheck.

## The zsh cases had not run

On Linux `067ebcf8` gave 16 passed, 0 failed, but the zsh cases were skipped with "this zsh has no first-run screen", and
so they were with the code before (`61aa8131`). That zsh (5.9) has the screen. By reading, not confirmed: the second
window used the daemon of the first part, whose `HOME` and shell integration were the first part's, so the shell never
saw the empty `HOME`.

`connections.sh` now ends the first daemon and gives the zsh part its own socket and state folder, so its daemon starts
with the empty `HOME`. It skips only without zsh or without the `zsh-newuser-install` function; if the function is there
and the screen does not come, that is a FAIL.

Expected, not run: with the code of `61aa8131` the new cases FAIL; with `067ebcf8` they PASS. Here only `bash -n` and
shellcheck were run, for the script needs Linux.
