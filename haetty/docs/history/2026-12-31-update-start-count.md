# 2026-12-31: an update is not rolled back by a second window or by an older daemon's refusal

The person's request of 2026-12-31: "0.11.0으로 자꾸  롤백되는거도 해결해주고". An installed haetty kept going back to
0.11.0 after an update. This is the fix in the product, on `windows/2026-12-31-update-start-count`, on top of the eighth
batch. The push to that branch is part of the request; the merge into `main` is asked separately. No protocol change, no
protected path, no reference frame.

## Cause

Read in the tags `haetty-v0.11.0` and `haetty-v0.13.0` and in this tree. `haetty-update`'s `state.rs` is the same in all
three.

1. An install writes `update/pending` (`new`, `previous`, `starts=0`). Every start of the new version as a window adds
   one at `start_guard`, before anything else is done. Staying up for 20 s removes the file. A start that finds
   `starts` at 1 rolls back at once.
2. "Restart now" waited 15 s for the daemon and then started the new version whether the daemon had ended or not. The
   daemon ends 10 s after it has no session and no client, and never while `tailnet-listen` is not `off` (from 0.10.0
   on, also on Windows, where those versions could not listen: the setting alone keeps it). Sessions in other windows
   and sessions without a window keep it too.
3. A daemon of another protocol refuses the new window. The window showed a message and ended. That start had been
   counted, so the person's next start rolled the update back. In 0.11.0 to 0.13.0 on Windows the rollback then opened
   no window (`2026-12-29-rollback-start.md`).
4. The window that pressed "Restart now" rolls back by itself as well when the started version ends within 20 s without
   the `up` mark.
5. The message named the first other installed version, which need not be the daemon's, with the number of all its
   sessions.
6. Found by a second reader of the first commit: every window process of the new version runs `start_guard`. Since
   0.13.0 a start that restores a saved set with two or more windows starts the other windows itself, as new processes
   of the same program. The second one finds `starts` at 1 and rolls back, although the first window is healthy. The
   same holds for a tab moved to a new window and for haetty started once more within 20 s. This was read in the
   source and not seen in a run: with a saved set of two or more windows it alone would roll an update to 0.13.0 or
   later back at its first start. Whether it is what happened to the person's install was not looked at (its log and
   state were not read).

## What changed

- `state::forgive_start(dir, me)` takes one counted start of the pending version back. `state::mark_up` returns the
  write's result.
- `updater::connect_failure`, the only caller of `refused_start`: when the window's first connection is refused with
  "protocol version …", the start is taken back and the `up` mark is written, before the message is shown. The mark now
  means "this start was no failure of the new version"; it used to mean only "its window came up". That is what stops
  the waiting window of item 4, in every version since 0.11.0.
- The text names the daemon's version, how many sessions are in open windows and how many have no window,
  `tailnet-listen` when it is on, that nothing was ended, and whether the start was counted. When the count or the mark
  could not be written it says that a rollback may follow, and does not say that nothing was rolled back.
- `older_daemon` asks the other installed versions, newest first, through their own `status --json` (3 s each) until one
  answers with a daemon PID, and takes the daemon's version from the folder of that process's program
  (`fgwin::image_of_pid`, `/proc/PID/exe`). Where the program cannot be read the text says only which version could
  talk to it.
- "Restart now" waits up to 30 s for the daemon's end (it was 15 s) and then starts the new version in any case. When
  the daemon still runs, the new version's start is where the reason is said; there is one place for that text.
- The settings panel's "Still running" row and the first press of "Restart now" also name `tailnet-listen` when it is
  on.

Second commit, for item 6 and three smaller points:

- `pending` gets one more line, `by=PID:START`, the process whose start was counted. `state::begin_start` takes this
  process and a test for "still runs" from its caller. While the counted process runs, another start of that version
  is `Start::Beside`: not counted, not rolled back, nothing written; it confirms the update like the first once its
  own window has had its daemon for 20 s. A start rolls back only when the counted process is gone and the update is
  unconfirmed, or when there is no record of it, the record cannot be read, or it names this process itself.
- "Still runs" (`updater::is_running`): the same PID, the same start time, not ended, and a program with this
  program's file name. The last part tells a reused PID apart after a reboot, where Linux start times begin again.
- A start that fails with an error gives its record up before its message is shown (`fatal` calls
  `updater::start_failed`, `state::fail_start`) and keeps its count. Without that a version that cannot start would
  stay "running" for as long as its message box is open. The two ends are kept apart: a refusal takes the count back
  and leaves the record, a failure removes the record and leaves the count, and a forgiven start is not failed as
  well. A panic shows no message: its hook reports and prints. On the window's thread it ends the process, so the
  next start rolls back; on another thread the window stays up (read in the source, not run).
- Older versions and this file: 0.11.0 to 0.13.0 read `new=` from it by line and ignore lines they do not know. They
  rewrite it only when they are the pending version themselves, and then no `by=` line is in it. The three older lines
  stay first and unchanged.
- Two starts at nearly the same moment: a start beside the counted one writes nothing, so it cannot bring back a
  `pending` that the first has just confirmed away. Two starts that both read `starts=0` both count; the later write
  stays, both run, nothing rolls back. Each write has a temporary file of its own.
- "Restart now" does not wait when the new version's protocol is this one's and something else keeps the daemon
  (`updater::restart_wait`); with nothing keeping it, it waits as before so that the new version starts its own
  daemon. A window that finds a daemon of another installed version's build writes one warning to the log.
- In the refusal the `up` mark is written whenever `pending` names this version, also when its count was never
  written.

Third commit, after the second reader's read of the second:

- A start that hangs: the window's connection waits for the daemon's answer without a limit, so with a new version
  whose daemon never answers every later start was `Beside` and waited too, and nothing rolled back until the person
  ended the first process (before the second commit the second start rolled back). `pending` now also carries the time
  of the count (`at=`, seconds since 1970, in the file and not the file's own time, which a copy or a restore
  changes). A start more than 120 s after it (`state::BESIDE_FOR`) is not beside the counted one and rolls back; so
  does one that finds the time ahead of its clock (a clock that went back is not trusted, like a record that cannot be
  read) or missing. A start that works is confirmed after 20 s and never comes near the limit. Starts within the two
  minutes still wait like the first.
- "Restart now" without a wait for the daemon started the new version while the daemon was still ending this window's
  sessions (closing them is asked and not waited for), so the new window could resume a conversation whose Claude Code
  had not ended; before, the wait for the daemon covered that. It now waits up to 15 s for the programs of this
  window's own sessions (their PIDs, read from the daemon's list before the window closes; sessions that another
  window also shows are not closed and not waited for). The PID is the program the session started; a program that it
  started in turn is not watched (on Windows that program can be a `cmd` that runs a `.cmd`). The daemon hangs a
  closed session's program up at once and ends what that program started 4 s later (`docs/code/haetty-gui.md`, read
  there and not run here), which the 15 s cover.
- The daemon of an older build: the Updates group shows a Daemon row with that build and what keeps the daemon, from
  the same list as the Still running row. The row exists only in that case, so the settings panel's reference frame is
  as it was.
- A start beside the counted one confirms the update after its own 20 s also when the counted process has ended
  meanwhile. That is kept: the version has then run for 20 s in a window with its daemon.

Counting only after the window has reached its daemon was compared and not taken: fonts, the window, the renderer and
the start of the version's own daemon all come before that, so a new version that fails there would never be rolled
back. A refusal of the protocol version can only come from another version's daemon, so taking it back hides no failure
of the new version.

## Which program runs what

The count and the rollback at a start run in the program that is being started. So the uncounted refusal, the text and
the daemon's name reach everyone who updates to a version with this change, from 0.11.0 too. The 30 s wait runs in the
window where "Restart now" is pressed, so it helps from the first update made from a version with this change. An
update whose new version is 0.13.0 or older gets none of it: the README's "Updating from 0.11.0, 0.12.x or 0.13.0" has
the order by hand, with the removal of the stable install's `update/pending`.

The later commits divide the same way. In the program that is being started: a start beside a running counted one, the
two-minute limit, the record given up by a failed start, and the Daemon row. In the window where "Restart now" is
pressed: the restart without a wait for the daemon and its wait for this window's own programs. So the first update
from 0.13.0 or older to a version with this change shows the first group and still waits 15 s for the daemon, as that
older window always did.

## Checked on Windows

- `haetty-update`: with `forgive_start` as a stub that takes nothing back, 1 of 23 tests fails; as written 23 pass.
- `haetty-gui`, `updater::`: with the refusal not taken back and only the first other version asked (the behaviour
  before), 4 of 20 fail; as written 21 pass.
  - a refused start is watched again, three times in a row, and the `up` mark is there each time;
  - every other end still rolls back at the second start: a start that never reached the daemon, a daemon that is not
    running, another refusal, a remote error, three kinds of I/O error, and a window that came up and ended inside 20 s;
  - a mark that cannot be written gives the text that a rollback may follow;
  - with three versions installed, the one that answers and the folder of the daemon's program are named, the link and
    the running version are never asked;
  - a real program started through the `current` junction of a test install, with the junction moved to another version
    afterwards: Windows names the version folder it was started from, so the daemon's version is found in the usual
    case of an install with version folders;
  - the sources are read: `mark_up` is called only where the window is made and in the refusal, only a window start
    reaches `start_guard`, and the window's code has no exit of its own. Between `start_guard` and the connection a
    start ends only by a failure (fonts, the event loop, the window, the renderer, the daemon's address); no start is
    handed to a window that is already open.
- `status --json` is a subcommand in every released version, 0.1.0 to 0.13.0 (read in the 25 tags), and
  `STATUS_ARGS` parses as that subcommand here. Asking an older version is therefore no window start and is not counted.
  Its output has `daemon_pid` and, for each session, `attached` in 0.10.0, 0.11.0 and 0.13.0 (read).
- Second commit: with the rule for a start beside a running counted one taken out, 1 of 27 `haetty-update` tests
  fails (a second window, haetty started once more); as written 27 pass, and `updater::` 29. They hold: a
  start beside a living counted start is not rolled back and writes nothing; the counted start gone, no record, an
  unreadable record, a file as older versions wrote it and a process vouching for itself all roll back; a failed
  start rolls back at the next start while it still runs; a window confirms only after its daemon answered (read
  in the sources); on Windows an ended process whose handle is still held is not "running", and a running program
  that is not haetty is not either; a second process of the test program itself, asked from outside, is
  "running" and makes the start `Beside`, and after it ended (its handle still held) the start rolls back.
- The whole workspace, after the second commit: clippy with warnings as errors, the build of all targets, unit tests
  2193 passed, 0 failed.
- Third commit, on the merge of the eighth batch `af81ff86` (the figures above are from a local trial merge of the
  same batch, on which the first two commits were written): with the 120 s limit taken out, 2 of 28 `haetty-update`
  tests fail; as written 28 pass, `updater::` 30, and the 5 tests of `haetty-update`'s integration test, which calls
  `begin_start` too. They hold: a start beside a counted one that runs is `Beside` 120 s after the count and rolls
  back at 121 s; a count ahead of the clock or without a time rolls back; a restart that does not wait for the daemon
  sees a running program of its window as running and an ended one as ended (a second process of the test program),
  and takes only this window's sessions that no other window shows; the Daemon row is the last row and moves no other.
- The whole workspace on `af81ff86` with all four commits: clippy with warnings as errors, the build of all targets,
  unit tests 2184 passed, 0 failed. `reftest::reference_frames` passes with the frames as they were.

## Not checked

- **The whole flow was not seen.** No update between two real versions was made, no refusal by a real older daemon was
  seen, and the message was never on a screen. Tests use test installs in the test folder; the stable install and its
  state were neither read nor written.
- **Linux: this change was not compiled and not run.** The two crates it touches, `haetty-update` and `haetty-gui`,
  cannot be type-checked for Linux on this Windows machine (a dependency needs a Linux C compiler), so the Linux branch
  that reads `/proc/PID/exe` has been through no compiler, and it has no test; neither have the second commit's
  Linux lines (a process's start time from `/proc/PID/stat`, the " (deleted)" program name), whose two tests are
  written for Linux as well. To run on Linux:
  `cargo clippy -p haetty-update -p haetty-gui --all-targets -- -D warnings`, `cargo test -p haetty-update --lib --test update`,
  `cargo test -p haetty-gui --bin haetty updater::`. Three `updater::` tests are written for Linux as well and start
  a second process: `this_process_is_running_and_one_with_another_start_time_or_another_program_is_not`,
  `the_counted_process_is_asked_for_from_another_process_while_it_runs_and_after_it_ended` and
  `a_restart_that_does_not_wait_for_the_daemon_waits_for_this_windows_programs`.
- The case where the count itself cannot be written has no test; the one for a mark that cannot be written has.
- `ask_status` against a real older version: its arguments and the fields it reads were checked in the tags, the call
  was not made.

## What stays as it is

- A command line with a word that is no subcommand is a window start that ends at once, and it is counted (seen on
  Windows on 2026-12-28: an installed 0.13.0 went back to 0.12.2 that way). So is the only window when the person
  closes it within 20 s. The start after either still rolls back. The second commit closes them only when they come
  after a first window of the new version that still runs.
- A process of the new version that hangs at its start (its window stays empty: the window is made before the daemon is
  asked) holds the rollback off for two minutes (third commit); starts in that time wait in the same way.
- The counted process ends early while a second window, not yet 20 s old, runs on: a third start in that moment rolls
  back.
- When "Restart now" does not wait for the daemon, the daemon stays the older build until it has exited. The log and
  the Updates group's Daemon row say so; nothing ends it.
- Asking the older daemon connects to it, which restarts its 10 s. The text says to wait that long.
- A program connected to the daemon without a session cannot be seen from the new version. The text names it as a
  possibility only.
- With `tailnet-listen` on the daemon never ends by itself, so an update to another protocol needs it set to `off`
  first. This is now said before the restart and in the refusal; it is not done for the person.
- The new version offers no way to end an older daemon's sessions that have no window.

## For the person to check

With two installed versions of different protocols, the newer one with this change: keep a second window open and
restart from the first. The first press of "Restart now" names the other window's session and selects "Later"; choose
"Restart now" again. Expected: after the wait (30 s when the window that restarts has this change, 15 s from 0.13.0 or
older) a message that names the older version and "1 session(s) in open windows", says that nothing was ended and that
the start was not counted. Close the second window, wait 10 s, start haetty: the new version opens, the panel shows no
rollback note, and `update/pending` is gone after 20 s. For the second commit: within the first 20 s after the new
version's window has appeared, start haetty once more; a second window opens and nothing is rolled back. For the
third: with the same protocol and a second window open, "Restart now" does not wait 30 s and the new window's Updates
group shows a Daemon row. All are item 42 in `docs/person-checks.md` (41 is taken on another branch).
