# 2026-12-31: a start that an older daemon refuses is not counted against the update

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
- The whole workspace: clippy with warnings as errors, the build of all targets, unit tests 2181 passed, 0 failed.

## Not checked

- **The whole flow was not seen.** No update between two real versions was made, no refusal by a real older daemon was
  seen, and the message was never on a screen. Tests use test installs in the test folder; the stable install and its
  state were neither read nor written.
- **Linux: this change was not compiled and not run.** The two crates it touches, `haetty-update` and `haetty-gui`,
  cannot be type-checked for Linux on this Windows machine (a dependency needs a Linux C compiler), so the Linux branch
  that reads `/proc/PID/exe` has been through no compiler, and it has no test. To run on Linux:
  `cargo clippy -p haetty-update -p haetty-gui --all-targets -- -D warnings`, `cargo test -p haetty-update --lib`,
  `cargo test -p haetty-gui --bin haetty updater::`.
- The case where the count itself cannot be written has no test; the one for a mark that cannot be written has.
- `ask_status` against a real older version: its arguments and the fields it reads were checked in the tags, the call
  was not made.

## What stays as it is

- A command line with a word that is no subcommand is a window start, and it is counted (seen on Windows on 2026-12-28:
  an installed 0.13.0 went back to 0.12.2 that way). So is a window that the person closes within 20 s. Neither was
  widened here.
- Two starts within the moment before the first one's count is taken back: the second still rolls back.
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
rollback note, and `update/pending` is gone after 20 s. This item is not in `docs/person-checks.md` yet.
