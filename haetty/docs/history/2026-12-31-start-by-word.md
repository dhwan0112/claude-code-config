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

### After the independent run (2026-12-31)

The independent run on Windows passed the three facts and found two things.

- **The line that puts the facts together had no test.** In `named_program_failed`, `named` in the place of
  `missing`, or `true` in the place of `named`, left all 35 tests passing, and a copy built with the first did not
  count a version that can open no tab when it was started as `cmd.exe /k`: that version was not rolled back. The
  line is now `named_program_mistake(dir, me, this, named, error, program, env)`, which a test calls with a pending
  update in a folder of its own: a named program that the lookup does not find takes the count back; one that the
  lookup finds, one that was not named, and another error leave the start counted. Each of the two swaps fails it.
  `named_program_failed` only finds the folder and the name and hands its arguments on in the order they came; a
  test reads that line.
- **A window whose first tab failed did not end at once, and was confirmed as good.** Where the tabs open after the
  first frame (Windows), `start_pending` runs inside `tick` and sets the window's end there; `about_to_wait` looked
  for an end only before the tick, so the end was seen at the next wake. With nothing else to wake the window that
  was the 20 s of the update's confirmation: the tick confirmed the update ("this version stayed up; kept") and the
  window then ended with code 1, 22 to 26 s after its start. A new version that can open no tab was so confirmed
  and never rolled back. Measured on a desktop of its own, where no event comes; on the desktop in use a pointer or
  focus event can end it sooner, which was not measured. The same code is in `1732a6e9` and in `58d86875`.
  Two changes, both: `about_to_wait` looks for the end after the tick as well, so the window ends in the same turn;
  and `update_tick` confirms only through `updater::confirms_now(at, now, quitting)`, which is false for a window
  that is ending.

Known: on a `main` that has `58d86875` but not this commit, a new version that can open no tab is still confirmed
after 20 s when nothing wakes its window.

## What is deliberately not forgiven

- The same answer without a named program: the default shell, a profile or `new-tab-program` from the config file.
  A version that cannot start those is broken for everybody, and the caller made no mistake.
- Every other error of the first tab (no answer from the daemon, a refused request, a lost connection).
- A named program that did start and ended at once with an error, so that the only window closed within 20 s with
  that program's exit code. (A window that ended in the ordinary way within 20 s was a separate decision; it is
  made below.)

## The command line asks first, and one quick ordinary end is forgiven (the person's decision of 2026-12-31)

Put to the person as three decisions, with what each costs; the answer was A1 with A2, B as it stands, C1. A2 is
the forgiving above. The rest is this commit. No protocol change, no protected path.

- **A1, asked before the window.** A window start that names a program first looks for it with the lookup the
  daemon uses and the environment a session is sent (`not_a_program`, in `main`, before the start is handed to
  another version and before it is counted). When the name certainly leads to no program, no window opens:
  `haetty: 'lisst' is no haetty subcommand and no program of that name was found`, with `did you mean 'haetty
  status'?` when a subcommand is one or two letters away (one for a word of up to four letters), and exit code 2.
  After `--` the line is `haetty: no program named 'NAME' was found`. "Certainly" is `named_program_missing`, the
  same rule as for the forgiving: a bare name, one `PATH` and one `PATHEXT`, absolute folders only, not `claude`
  or `haetty`, nothing at all under that name in the folders. Everything else opens its window as before, and A2
  stays the net under it. Off Windows the rule answers "not certain" for every name, so Linux and macOS open the
  window as before and nothing is forgiven there; that is the fallback, not a twin.
- **`haetty help [SUBCOMMAND]` and `haetty version`** are subcommands now (exit code 0), in the help table and the
  completions. Until now `help` was looked for as a program, and Windows has a `help.exe`: a window opened and
  closed. A program of that name is run with `haetty -- help`.
- **A first word that begins with `-` and is no option is an error** (`unknown option -x`, exit code 2), where it
  used to be taken as the program's name. A program's own options after its name pass as before, and so does
  `haetty -- -x`.
- **B, nothing more:** `--help` after a program's name belongs to that program. With A1 it is an error when the
  word is no program and that program's help in a window when it is.
- **C1, one quick ordinary end.** A watched start whose window ended by itself with exit code 0 before the update
  was confirmed (the person closed it, or the last tab's program ended well) gives its count back once: `pending`
  gets `quick=1` and `starts` goes back by one (`state::forgive_quick`, from `updater::quick_end`, called by `main`
  after the event loop returned). The start after it is watched again; if that one ends before it is confirmed,
  in whatever way, nothing is given back, and the start after that rolls back. One slip (`haetty true`, a window
  closed at once) no longer calls a rollback; a version that is closed at once every time goes back at its third
  start, not its second. Only the counted process's own end counts, and not a restart into another version, an
  end with another exit code (a first tab that failed, a program that ended with an error), a panic, `fatal`, or
  a kill. Versions 0.11.0 to 0.13.0 read `pending` by key and pass over a line they do not know.

What it costs, as told to the person: every width of forgiving delays the rollback of a version that is really
broken; with C1 by one start for a version that opens and is closed at once.

Checked by unit tests only (below). Not run: any window, any installed update.

## A whole path that leads nowhere is asked about too (2026-12-31, after a run in real windows)

A run of the two commits before in real windows found the rest of the same mistake: `haetty C:\some\folder\nosuch.exe`
ended within about a second, confirmed nothing and **counted once**, where a mistyped name is not counted. Two such
calls in the first 20 seconds after an update still rolled it back. That was the rule as written ("only for a bare
name", above), which called every name with a folder part "not sure". For a relative path that is right; for a whole
path it was more careful than it had to be.

- Now certain as well: a path with a drive letter and a root (`C:\...`) and a file name, when nothing is at that path,
  neither as written nor with one of the endings of `PATHEXT`. The daemon's lookup (`haetty_pty::resolve_program`)
  tries exactly that for a name with a folder part and does not use the search path, so the window needs one
  `PATHEXT` in what it sent and no `PATH`. Then the call is treated like a mistyped name: no window, exit code 2,
  not counted; and if a start fails all the same, it is forgiven by the same rule.
- Still not sure, so counted as before: a relative path (`.\x.exe`, `sub\x`), a root without a drive (`\x.exe`) and a
  drive without a root (`C:x`), which the daemon tries from its own current folder or drive; something at the path
  that is no plain file (a folder, a file without an ending); `claude` and `haetty` by any path.
- Left out on purpose: a path on another machine (`\\server\share\x.exe`). Asking for it can hold the start for as
  long as that machine does not answer, and the question has no limit of its own. It opens its window as before.
- The line for a word with a folder part is the one after `--`, `haetty: no program named 'PATH' was found`: a path
  is no mistyped subcommand.
- This is wider than what was put to the person for the first-word rule, so it stands alone as a commit.

Checked by unit tests only (the commit message has the runs). Not run: any window.

## The other side

A new version whose only fault is that it cannot start a program named on the command line is no longer rolled back
by such a start. That held for the first commit and was too wide (above): with the third fact a version that cannot
start a program which exists is counted however it is started, and what is forgiven is only a name that leads to no
program. On Linux and macOS nothing is forgiven yet, so `haetty lisst` in the first 20 seconds still rolls back there.

## Checked on Windows

See the commit message for the runs. The rule and the count before and after are unit tests of `haetty-gui`; a test of
`haetty-daemon` asks a running daemon to start a program that does not exist, once by path and once by name, and
reads the answer's beginning.

After the independent run: the unit tests named above, each shown to fail without its rule (the commit message has
the stages). No window was run for the second point by this change's author; the independent run repeats its 22 to
26 s case on the new commit.

## Not checked

- Linux: not compiled as a whole and not run. The daemon test is not limited to Windows; that a program given by name
  and not found is an error of the start there, and not a child that ends with 127, is not confirmed by a run.
- An installed update with a real `pending`: person check 45.
- The message a person sees for such a call on each platform.
