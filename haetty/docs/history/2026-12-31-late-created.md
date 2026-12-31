# A session the daemon makes after the client stopped waiting for it (2026-12-31)

Branch `windows/2026-12-31-late-created`, on `1732a6e9`. One file of code, `crates/haetty-proto/src/client.rs`. No
protocol change: no new message, no changed message, the version number as it was.

## Cause

- `Client::create` and `Client::create_held` send the request and wait 10 s for `Created` or `CreateFailed` with their
  request number. After 10 s they return "no answer from the daemon".
- The daemon knows nothing of that. A daemon that was only slow, or was halted and goes on later, carries the request
  out and answers `Created`. The client's reader handed that answer to the queue of replies, where the next wait for
  anything else read it, saw that it was not what it waited for, and dropped it.
- The session then ran in the daemon with no window that knew its id: no tab, no row in a tab set, and nothing that
  would ever close it.
- Seen in a window: the script of the tab set's start (`scripts/e2e/windows/startup-tabset.ps1` on
  `windows/2026-12-31-startup-tabset`) halts the daemon while a window opens six tabs and lets it go on after the
  window has given up on the rest. Its line "after the daemon went on" read "6 sessions run for 1 tabs" in every
  run, on every build from the tree of `1732a6e9` to that branch's tip.
- Not this: the twelve sessions for six rows in that branch's record. There the first session list did not come,
  the window took that for no sessions and made six new tabs, which it held, beside the six that ran on.

## What changed

- The client remembers the request numbers of creations it stopped waiting for (`Shared::given_up`). When the reader
  gets `Created` with such a number it takes the number out, sends `Close` for that session and hands nothing on;
  `CreateFailed` with such a number only takes the number out. Every other `Created` and `CreateFailed` goes to the
  queue of replies as before, so a caller that sends its own request and reads the answer itself sees no difference.
- The step from "still waiting" to "given up" has no gap. `gave_up` holds the list's lock, looks through the replies
  that are already queued, and returns an answer it finds there as the creation's answer (the session is then made
  and returned, a little late, in place of an error); only without one does it note the number. The reader takes the
  same lock before it decides, so an answer is either in the queue before the note or sees the note.
- Both ways to make a session wait through one function, `created(req, limit)`, with `CREATE_LIMIT` (10 s, as before).
- A warning in the log names the session id that was closed. No typed or shown text is in it.

## Known

- At most `GIVEN_UP_MAX` (64) numbers are remembered, the newest. With more creations than that given up on one
  connection and still unanswered, the oldest answer is handed on as before and its session stays.
- The note lives in the client. If the client's process ends, or its connection does, before the late answer comes,
  the daemon still makes the session and nobody closes it. Ending that needs the daemon to know that the asker is
  gone, which is a change on the daemon's side and not part of this.
- A wait that ended for another reason (the connection's `Denied` for some other request) is noted too: the creation
  may still be carried out. A number whose answer never comes stays in the list until 64 newer ones push it out.
- `TaskClient::create_held` has no limit of its own and is not changed.
- `Close` ends the session as closing its tab would. The program the late session started has run until then.
- Only a Control connection is answered `Created` (the daemon's role table lets no other role create), and it may
  close, so the `Close` is not refused. The reader thread sends it itself; it already sent before this change (a
  shared desktop's frames are asked for from it).

## Checked on Windows

See the commit message for the runs. The tests stand in for the daemon with a listener of their own that answers
`Hello` and then says what the test tells it to.

In a window (debug build of this commit, dev instance, a desktop of its own, the script named above run from its
branch's work tree): the daemon halted 120 ms after the window began to open six tabs, one tab open, five creations
given up; after the daemon went on, "1 sessions run for 1 tabs". The same script on the tree of `1732a6e9`: 6 for 1.
The script's other checks fail on this build as on `1732a6e9`; they are that branch's own subject.

## Not checked

- Linux: not compiled and not run.
- A real daemon that answers late was not made in a unit test: the daemon answers a creation at once. The window run
  above is the only run with a real daemon, once.
- A window that has ended before the daemon goes on (the known case above) was not run.

## Merge note

`windows/2026-12-31-startup-tabset` keeps the row of a tab whose creation got no answer, and its record names
"taking such a session back at the late end" as a later step. This change closes such a session instead. The two
do not meet in code (that branch does not touch the client), and no run has had both; if the session is to be
taken back one day, this is the place that would hand it on in place of closing it.

`windows/2026-12-31-hello-limit` moves the making of `Shared` in the same file into `greet`. If both are merged, the
new field `given_up` must be in the one place that is left.
