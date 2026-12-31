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
that an older daemon refused, without the `up` mark, which the window has written by then). The rule is three facts
(two in the first commit; the third after the independent read, below):

- this call's command line had a program word (`Options.explicit_program`),
- the daemon's answer begins with `haetty_daemon::CANNOT_START`, and
- the window itself finds no such program, with the daemon's own lookup (`updater::named_program_missing`).

`haetty ssh HOST` sets the same mark, and its program is `ssh`. So a window for a host on a machine that has no `ssh`
program is not counted either: that call asked for a program which is not there.

### The third fact (after the independent read, 2026-12-31)

The first commit said that only a program that could not be started gives `CANNOT_START`. That was wrong the
dangerous way round: `launch` puts those words before every error of `Session::spawn`, so also when ConPTY cannot be
loaded, `CreatePseudoConsole` fails, the tab's folder is gone, or on Linux `openpty` fails. A new version that can
open no tab at all, started as `haetty claude` or `haetty ssh HOST`, would then never be counted, and with no window
there is no panel to press Roll back in. So the window asks one more thing before it takes the start back: does the
program exist?

- It asks with the daemon's own function (`haetty_pty::resolve_program`, made public; Windows), not with
  `newtab::program_found`, which tries `.exe`, `.cmd` and `.bat` only and would call `more.com` missing.
- It asks with the environment it sent to the daemon for that tab (`session_env`): the daemon lays that over its own
  and looks the program up in the result, so with a `PATH` and a `PATHEXT` of the window's own both look in the same
  places with the same endings.
- Only for a bare name. A name with a folder part is tried by the daemon from its own current folder, which the
  window does not know.
- Not sure means counted, as before this branch: no `PATH` or `PATHEXT` in what the window sent (the daemon would use
  its own); a `PATH` with an entry that is no whole path (`sub`, `.`, `\tools`, `C:tools`: the daemon looks from its
  own current folder, which the window does not know), or with nothing but empty entries; `PATH` and `Path`, or two
  lists of endings, with different values (the daemon takes the later one, the lookup the first); `claude` and
  `haetty` (for a tab with Claude Code's integration the daemon puts its own folder with those two programs before the
  search path); something of that name on the search path that is no plain file, such as a Store app's alias or a
  folder; and every platform but Windows, where the lookup is inside the pty library and was not read. A wrong guess
  here is one more rollback. The other wrong guess would be a version nobody can leave.
- An empty entry of the search path is passed over (a path that ends with `;`, or has `;;`). Both sides: the
  daemon's lookup joins the name to an empty entry and so looks in its own current folder, which the window does not
  know (the daemon keeps the folder of whoever started it and is not given one), so strictly the window is not sure.
  But a search path that ends with `;` is common on Windows, the user's part of it often ends that way, and it does
  on the machine where the rollback was seen: counting there would leave this change without effect exactly where it
  was needed. Passing the entry over is wrong only when three things meet: a program of that name that exists in the
  daemon's current folder and nowhere on the search path, a new version that can open no tab, and a start that names
  that program. The coordinating session decided for passing it over (2026-12-31), after the strict reading had been
  written first; the person is told with the decision on this branch. The window's own lookup leaves the empty
  entries out, so its answer does not depend on the window's current folder either.
- The lookup walks the search path once more at a start that has already failed; a slow network folder on it makes
  that end later, not differently.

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
by such a start. That held for the first commit and was too wide (above): with the third fact a version that cannot
start a program which exists is counted however it is started, and what is forgiven is only a name that leads to no
program. On Linux and macOS nothing is forgiven yet, so `haetty lisst` in the first 20 seconds still rolls back there.

## Checked on Windows

See the commit message for the runs. The rule and the count before and after are unit tests of `haetty-gui`; a test of
`haetty-daemon` asks a running daemon to start a program that does not exist, once by path and once by name, and
reads the answer's beginning.

## Not checked

- Linux: not compiled as a whole and not run. The daemon test is not limited to Windows; that a program given by name
  and not found is an error of the start there, and not a child that ends with 127, is not confirmed by a run.
- An installed update with a real `pending`: person check 45.
- The message a person sees for such a call on each platform.
