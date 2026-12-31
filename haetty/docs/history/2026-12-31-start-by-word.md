# 2026-12-31: a word that is no program does not roll an update back

What the update fix of the same day (`2026-12-31-update-start-count.md`) left open: "a first start that is a
one-second `haetty WORD` makes the next start roll back". On 2026-12-28 a call of that kind was what set a rollback
off on a Windows machine. This record has the cause and the first part of the fix. No protocol change, no protected
path, no reference frame, and no change to the command line.

## Cause

Read in the tag `haetty-v0.13.0` and in this tree; the command line's parsing is the same in both, apart from the
subcommands added since (`orch`, `transfer`, `program-hook`).

1. A first word that is no subcommand is no error. `haetty [gui] [OPTIONS] [--] [PROGRAM [ARGS...]]` is the documented
   use: `parse_command` passes everything it does not know to `parse_args`, and there the first word that is neither
   an option nor a subcommand becomes the program of the new window, with all that follows as its arguments. So
   `haetty list --help` asks for a window that runs `list --help`, a mistyped `haetty statsu` for one that runs
   `statsu`, and a subcommand that only a newer version has is a program for an older one. `--help` and `--version`
   are haetty's own only before the program word.
2. A window start is counted at `start_guard` before anything else.
3. The daemon cannot start a program that does not exist and answers `cannot start "list": ...`. The tab that
   `start_tabs` opens for a named program fails, and the start ends: through `fatal` where the tabs open at once, with
   exit code 1 from `start_pending` where they open after the first frame (Windows, Wayland). Either way the count
   stays, its process is gone, and the next start rolls back.

## What changed

A start that ends because the program named on this call's command line could not be started is taken back from the
count (`updater::named_program_failed`, called from `start_tabs`; `state::forgive_start`, the same step as for a start
that an older daemon refused, without the `up` mark, which the window has written by then). The rule is two facts:

- this call's command line had a program word (`Options.explicit_program`), and
- the daemon's answer begins with `haetty_daemon::CANNOT_START`, which only a program that could not be started gives.

`haetty ssh HOST` sets the same mark, and its program is `ssh`. So a window for a host on a machine that has no `ssh`
program is not counted either: that call asked for a program which is not there.

Everything else about such a call is as it was: no usable window, the error in the log (and in the message where
`fatal` shows one), exit code 1.

## What is deliberately not forgiven

- The same answer without a named program: the default shell, a profile or `new-tab-program` from the config file.
  A version that cannot start those is broken for everybody, and the caller made no mistake.
- Every other error of the first tab (no answer from the daemon, a refused request, a lost connection).
- A named program that did start and ended at once, so that the only window closed within 20 s: `haetty true`, or on
  Windows `haetty help`, where `help.exe` exists. The tab's end closes the last tab and the window ends with the
  program's exit code; the count stays. Whether a window that ended in an orderly way within 20 s should count is a
  separate decision.

## The other side

A new version whose only fault is that it cannot start a program named on the command line is no longer rolled back
by such a start, for example for somebody who always starts through a shortcut `haetty claude`. A start without a
named program still counts, and Roll back in the panel is there in a window that does open. The rule could be
narrowed further (forgive only when the window itself cannot find the program either); that is not done here.

## Checked on Windows

See the commit message for the runs. The rule and the count before and after are unit tests of `haetty-gui`; a test of
`haetty-daemon` asks a running daemon to start a program that does not exist, once by path and once by name, and
reads the answer's beginning.

## Not checked

- Linux: not compiled as a whole and not run. The daemon test is not limited to Windows; that a program given by name
  and not found is an error of the start there, and not a child that ends with 127, is not confirmed by a run.
- An installed update with a real `pending`: person check 45.
- The message a person sees for such a call on each platform.
