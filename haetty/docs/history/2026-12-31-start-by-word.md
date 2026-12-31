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
- Still not sure, so counted as before: a relative path (`.\x.exe`, `sub\x`; changed on 2027-01-01, below), a root
  without a drive (`\x.exe`) and a drive without a root (`C:x`), which the daemon tries from its own current folder
  or drive; something at the path
  that is no plain file (a folder, a file without an ending); `claude` and `haetty` by any path.
- Left out on purpose: a path on another machine (`\\server\share\x.exe`). Asking for it can hold the start for as
  long as that machine does not answer, and the question has no limit of its own. It opens its window as before.
- The line for a word with a folder part is the one after `--`, `haetty: no program named 'PATH' was found`: a path
  is no mistyped subcommand.
- This is wider than what was put to the person for the first-word rule, so it stands alone as a commit.

Checked by unit tests only (the commit message has the runs). Not run: any window.

## A relative path is looked for from the tab's folder, and asked about first (the person's decision of 2027-01-01)

What was left: `haetty .\tools\nosuch.cmd` as the first start after an update. The window could not ask about it,
because the daemon looked for a relative path with a folder part from **the daemon's own current folder**
(`haetty_pty::resolve_program`: a path with a folder part is tried as written, by the process that asks), which is
wherever the first window had been started, and no window knows that folder. So the start was counted, and the next
start rolled the update back. Read in the code; put to the person as two changes together, and approved.

- **The start (Windows, `haetty-pty`).** A relative path with a folder part (`from_the_folder`: more than one part,
  and neither a drive nor a root in front) is joined to the folder the child gets, `CommandSpec.cwd`
  (`resolve_program_in`), in both ways a program is started (`spawn_child` and `Console::start`). A tab without a
  folder of its own gets the daemon's current folder, as `create_process` already gave it to the child, so that
  case is unchanged. A folder that is not there: "not found" at the lookup, where the start used to fail one step
  later; nothing started either way.
- **What stops working.** A start that only worked because the daemon's folder happened to hold the file. The case
  to know: a window that is not started from a terminal opens its first tab in the home folder (`start-folder`
  `auto`), so a shortcut with a "Start in" folder and a relative program is now looked for under the home folder
  and fails; before, it was looked for under the daemon's folder, whichever that was (how the daemon comes by its
  folder was not read for this change). The window cannot be sure there (the file is under one of the two folders), so such a start is **counted**, and as the
  first start after an update it can still roll the update back. Not solved here; a whole path in the shortcut does
  not have it.
  The same holds from a terminal with `start-folder = home`: `haetty .\tools\hello.cmd` typed in `D:\w` opens
  its first tab at home, the file is looked for under the home folder and not found, the window was not sure (the
  file is under the launch folder), and the start is counted. Only with `start-folder` `auto` or `launch` does a
  terminal start look where it was typed.
  Two more places where the folder of the lookup now moves with the tab, read in the code, not changed here: a new
  tab of a window started with a relative program asks for the same program again, and it is looked for from the
  active tab's folder (from the home folder with `new-tab-folder = home`); and a `new-tab-program` given as a
  relative path is checked by the window in the window's own folder (`newtab::program_found`) while the daemon
  starts it from the tab's folder, so the fall-back to the default shell can miss in both directions.
  A limit of the new test of the window's question: it hands the folders in. That the first tab gets no third
  folder is read in `app.rs` (`start_tabs` opens the command line's tab first, with no folder of its own, so it
  gets `start_folder`: launch or home); if that came to change, the test would not see it.
  **Put to the person afterwards and declined (item 181, 2027-01-01: "다 로 냅둬").** The proposal was to close
  these cases by letting the window send a whole path whenever the folder it was started in holds the program (as
  the daemon's own lookup finds it), on every platform or on Windows only. The person chose to leave it as it is:
  the cases above stay, and a whole path is the way round them. It is not to be proposed again without a new
  reason.
  An example, step by step: a shortcut with "Start in" `D:\w` and the target `haetty sub\x.exe`, where
  `D:\w\sub\x.exe` is there. The window is not started from a terminal, so with `start-folder` `auto` its first tab
  gets the home folder (`%USERPROFILE%`), not `D:\w`. The daemon joins the word to the folder the tab gets and
  looks for `%USERPROFILE%\sub\x.exe`: not there, `cannot start "sub\x.exe"`, the window ends with exit code 1.
  The question before the window found the file under one of its two folders (`D:\w`), so it said "not sure" and
  the start was counted. With `start-folder` set to `launch` the tab gets `D:\w` and the same shortcut starts.
- **The question before the window (`updater::named_program_missing`).** Certain for a relative path with a folder
  part when nothing is there, as written or with one of the endings of `PATHEXT`, under **every** folder the first
  tab can get: the folder the window was started in and the home folder (`first_tab_folders`; `config::start_folder`
  gives one of the two). Both, because the question is asked before the config file is read and before the window
  knows whether a terminal started it; a wrong "missing" would refuse a start that works, a wrong "not sure" costs
  a counted start. Each of the two must be a path with a drive letter that is there; a folder on another machine is
  not asked (it can hold the start), an unreadable or missing one decides nothing, and then the start is counted
  as before. Only this computer's command line asks: `haetty ssh` and remote tabs never did.
- **The same question after a failed start.** `named_program_failed` asks the same function, so it is wider by the
  same amount. It can say "missing" only where the question before the window would have, so it forgives nothing
  new except a file that went away between the two.
- **A remote host.** The program is found by the daemon of the machine that starts it, from the tab's folder there;
  a host with an older version keeps its old meaning. No protocol change.
- **Not in this change, to be decided apart:** `\x.exe` (a root without a drive) and `C:x` (a drive without a
  root) are still tried from the daemon's drive and folder and still "not sure". Linux and macOS: `exec` already
  looks from the tab's folder; nothing changed and nothing was run there.

Checked by unit tests (the commit message has the runs): the lookup in both directions with a real start of a batch
file in a pseudo-console; the question with folders handed in. Not run: any window.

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
  The window crate cannot be built for Linux on the Windows PC (a build script of a dependency needs a C compiler
  for Linux), so its Linux side was only read there. The first Linux lint of the branch then failed on an unused
  import in `updater.rs`'s test module: `named_program_mistake`, which only
  `the_one_call_takes_the_count_back_only_for_a_named_program_that_the_lookup_does_not_find` calls. That test stays
  Windows only: off Windows the lookup is not read and the rule answers "not certain", so the `TakenBack` it asserts
  cannot come there; the import went under `#[cfg(windows)]` with the two others. A scan of that test module for
  other imports and helpers that no test compiled on Linux uses found none.
- An installed update with a real `pending`: person check 45.
- The message a person sees for such a call on each platform.
