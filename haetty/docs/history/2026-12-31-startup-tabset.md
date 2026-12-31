# 2026-12-31: a start that stops midway does not shorten the tab set

A window whose start ended after some of its tabs (a kill, a crash, the power) came back the next time with only
those tabs, and the start after that had no copy of the others left. In 0.11.0, 0.12.2, 0.13.0 and on `main`
(`1732a6e9`), by reading and by the run below. Branch `windows/2026-12-31-startup-tabset`; no protocol change, no
change to a tab set's file format.

## Cause

- A window writes its rows of the tab set `last` each time a tab opens (`push_tab` → `save_last`). During a start
  that is every restored tab in turn: after the k-th of N tabs the file holds k rows.
- The start before any tab opens (`tabsets::start`, `rotate_in`) copies `last` to `previous` and gives the windows of
  `last` to this process. So a start that ends at tab k leaves `last` with k rows and `previous` with N. The next
  start reads the k rows, restores k tabs and copies those k rows over `previous`: the other N − k rows are in no file.
- A row that could not open (its folder is gone, its program does not start, its host has no
  `ssh-host.NAME.daemon = yes` any more) was passed over with a line in the log. The save at the end of the start
  no longer held it, and the start after that removed it from `previous` too.
- A daemon lost while the tabs opened made every later row fail in that way, and the save at the end wrote the k rows
  that had opened.
- A saved window that could not be started as a window of its own has its tabs opened in the first window. Its file
  left the set before any of those tabs had opened, so a start that ended there had lost that window's rows.

## What changed

- **A window does not write its rows while its start runs.** `save_last` asks `app_windows::saves_now(opened,
  shutting_down, daemon_lost)`; `opened` becomes true in `Win::end_start`, the last step of `start_tabs`, just before
  the one save of the start. Until then the files are as `rotate_in` left them: all the rows of the run before. After
  the start nothing changes: every opened, closed, renamed or moved tab is saved as before.
- **A row that cannot open goes to the closed tabs.** `Win::reopen` (what `open_saved` runs) returns the rows it could
  not open beside the count. A row that is passed over because its conversation or its remote session is already
  open is not one of them. The end of the start puts them on the closed-tabs list (`tabsets::push_closed`, the first
  row on top), says so in the hint place (`N tab(s) did not open: kept under "Reopen a closed tab"`; with more than
  the list's 20, `the first 20 kept`) and in the log, and only then saves. Only a start does this: "Reopen a closed
  tab", "Open saved tabs" and the session list call `open_saved` as before, and a closed tab that fails to reopen
  stays where it is.
- **Nothing is written while the daemon does not answer; the start ends when it does** (the second commit, below).
  `Win::end_start` reads `Client::is_lost`; when a row did not open or a running session could not be taken back it
  also asks the daemon for its session list once, because the mark that the connection is gone is set by another
  thread and a request that fails says so a moment earlier. Without an answer no row goes to the closed tabs, the
  set is not saved, no window is dropped and `opened` stays false. The handler that sees the daemon's end calls
  `save_last` as before; the same rule now stops it there.
- **A saved window that did not start leaves the set after the save**, not before: `start_plan` puts its id in
  `StartPlan::drops`, and `end_start` drops those after the first window has saved the tabs it took over. A saved
  window with no tabs is still dropped at once; it has no row to lose.
- `Win::open_saved_remote` returns `Reopened` (`Opened`, `AlreadyOpen`, `Failed`) in place of a bool that could not
  tell the last two apart.

## What a start that was cut leaves, and what the next one does

The files hold the N rows of the run before, with that run's session ids, which name no session now. The daemon holds
the k sessions the cut start had opened, attached to no window. The next start gives each of them to the row it fits
(`tabsets::matched`: the same Claude Code conversation, else the same program, arguments and folder) and opens the
other rows. In the run below that is N sessions, not N + k.

Four kinds of row can end with a tab twice after a cut start, because nothing ties the session the cut start had
opened to its row. The first text of this record said two, and "only for some seconds"; the independent read
corrected both:

- a Claude Code row with a conversation id but no transcript: the cut start began a new conversation, whose id is
  another one, so the row does not fit its session also after claude has reported;
- a shell row with a conversation id that is not resumed (`restore-claude = shell` and the like), and one that is
  reopened with `claude --resume` typed into it in claude's folder, until claude in that shell reports;
- a row whose folder column is empty: the session has the folder it was started in, the row has none;
- a shell whose profile changes the folder when it starts: the session reports that folder, the row has the other.

Each of them is one tab more, never a row less. Before this change none could happen, because the rows that had
opened were in the file with their session ids; the price was the other N − k rows.

Known and left as they are: after a cut, a Claude Code tab of a second window that has not reported yet can be
given to the first window, since the pairing goes window by window; and a start that ends with an error marks the
window as closed by the person, as it did before this change.

## The other side: a start that never ends

While a start runs nothing is saved, so a window that hangs in its start and is ended by hand leaves the set of the
run before. That is the side on which nothing is lost. What can hold a start up was read: every request to the
daemon has a limit (5 s, 10 s for one), a remote row opens as a place for its tab and connects later, and a local
row is one request. A daemon that is alive but answers nothing makes a start of N rows take up to N times that
limit. No case was found in which a start that goes well never reaches its save.

The first commit left a window whose start had ended without an answer unsaved for as long as it lived, with a hint
of 3 s. The coordinating session did not accept that: a person can work in that window for hours. The second commit
ends the start later instead.

## The second commit: after the independent read

- **A start the daemon did not answer ends when the daemon answers again.** The window keeps what the end of the
  start needs (`WinState::unended`: the rows that did not open, the rows of sessions that could not be taken back,
  the windows to drop). `Win::end_tick` asks the daemon every 10 s with a request that waits 300 ms (`Client::sync`);
  when it answers, `end_later` asks for the session list and `finish_start` does the whole end at once: the rows to
  the closed tabs, `opened`, the save, the drops. `close_window` tries the same once before its save
  (`end_before_close`). `finish_start` does nothing at all when the window would not save (it is shutting down, or
  the daemon is marked as gone), so no row goes to the closed tabs and no window is dropped without the save beside
  it. Until the start has ended the hint place keeps the line that this window does not save its tabs (another hint
  shows for its 3 s and the line comes back), and every save that is passed over writes a log line. A daemon that
  is gone ends the waiting: nothing is written, as before.
- **One session list that does not come is not an empty daemon.** `start_tabs` began with
  `list_sessions().unwrap_or_default()`: when only that request failed and the daemon answered the next ones, every
  running session looked absent, so a running Claude Code row was passed over as "already open" and left the set
  without a word, and a shell row opened twice. In 0.11.0 to `main` as well; rare. Now the list is asked twice
  (`asked_twice`, a log line for each that did not come). A start that gets none opens nothing and ends as a daemon
  that is lost: the window's row is marked as ended (it comes back at the next start, where a start that ends with
  any other error marks it as closed by the person), `daemon_lost` is set so that nothing is written on the way
  out, and the window ends with the error, since a window cannot stay without a tab. Before, such a start went on
  with no sessions, failed row by row and ended with the same error some N × 5 s later. `reopen` asks twice too,
  and without a list opens nothing and hands every row back as not opened.
- **No save when the closed tabs cannot be written.** A row whose `push_closed` failed was logged and then left the
  set with the save. Now `keep_closed` stops at the first row that cannot be written and the start stays unended
  with the rows still to keep; it ends when they can be written. The hint place says so.
- **The row of a session that ended just before it was taken back** was in neither list: its row counted as running,
  the reattach failed, and the save had no tab for it. `StartEnd::refuse` holds that row with the session's id, and
  at the end `ended_rows` puts it with the rows that did not open when the daemon's list no longer has the session
  running. A session that still runs stays under "Attach detached sessions"; its row is not kept, since reopening
  it would start the program twice.
- The hint counts what is really kept: the list holds 20, and `kept_closed` takes the first 20 rows. With a daemon
  that went silent every row that got no answer is such a row, so of a set of more than 20 the rest is only in
  `previous`, until the start after the next.
- A unit test reads `reopen` for the three places that hand a row back and for the skips ("already open" is none of
  them), so a new skip from another branch has to be decided there.

What was measured with a daemon that is halted and goes on: of 6 rows, 1 tab had opened and 5 requests got no
answer; the set stayed whole while the daemon was silent; after it went on the start ended, the 5 rows were in the
closed tabs and the set held the 1 tab. The daemon then ran 6 sessions: it had carried out the 5 requests the window
had given up on. Those sessions are attached to no tab; the next start takes them back as sessions without a row.
So a row can then be in the closed tabs while its program runs. This is so on `main` too (there the 5 rows were in
no file). Taking such a session back at the late end, in place of keeping its row, is not done here.

## The third commit: after the second independent read

- **A window that ends with its last tab ends its start first.** That way out (`about_to_wait`, `window_quits`)
  does not pass `close_window`, so a start that had not ended stayed so: the set of the run before was left whole
  and the next start opened all of it again, the tabs the person had just closed by hand included.
  `end_before_close` now runs there too.
- **No window is dropped after a save that failed.** `save_window` and `save_last` say whether the set was
  written. When it was not and there are windows to drop, the start stays unended with those windows (the hint
  place says that the set could not be written) and tries again as above. Before, their rows were in no file until
  the next save.
- Known, and left: a start without a session list ends the window; the window closes after about 10 s with nothing
  on screen; the reason is in the log. (Longer when nothing wakes the window, because an end decided in a tick is
  seen at the next wake; that is older and is not changed here.)

## The fourth commit: after the independent run of the third

The independent run passed the third commit (24 of 24; a set of two windows whose first file is held while the
second window cannot start keeps its 2 + 1 rows, and is written whole once the file is let go) and found one gap.

- **Closed while the set still could not be written, the window came back without its own tabs.** With the file
  still held, closing the window wrote the time of closing into its own row only. The window it still had to drop,
  whose tabs were open in it, kept a row that reads as open, so the next start took that row alone: one row of
  three, the other two to the closed tabs. Now a window that is closed by the person while its start has not ended
  writes the same time into the rows of the windows it still holds (`tabsets::close_with`; `Win::close_held`, from
  `close_row`), so they read as closed together and all come back. It does so only after its own row is written as
  closed: if that write is refused or fails, the other rows stay as they are, and both come back as open rows, as
  before. A row that a living process of another window owns is left alone. A window that ended without being
  closed writes no time, as before, and both stay open rows.
  Checked by a unit test on files (`close_with`: the rows that come back before and after) and by a test that
  reads the source for the call from `close_row`. Not run in a window by this change: the independent run's
  scenario (the first window's file held, the second window unable to start, the window closed) is not in
  `startup-tabset.ps1`.
- **A save that can never work was tried again every 10 s.** When the window's own row belongs to another process,
  `save_window` refuses for good; the end of the start then said so every 10 s, in the log and on the screen. Now
  that case says it once (`tab set last: this window no longer saves`) and is not tried again.
- For the record, not changed here: in the independent run a start without a session list closed its window after
  29.9 s. The second list had failed after 10.2 s; where the other 20 s go was not measured. The change on
  `windows/2026-12-31-start-by-word` that looks for a window's end after the tick as well may be what shortens it.

## Choices made

- Not saved during the start, rather than saved with all planned rows and the session ids filled in as they open.
  The second keeps the exact pairing after a cut, but writes a file per tab that mixes rows that run with rows that
  were only planned, and every reader of `last` would have to know the difference. The independent read recommended
  the first.
- The closed-tabs list holds 20. A start in which more rows fail than that (a drive that is not there) keeps the
  first 20 there and pushes out what the person had closed by hand; `previous` holds the whole set until the start
  after. Before the change all of those rows were gone from `last` at once.
- A running session whose reattach fails is not put on the closed list: the session is still there under "Attach
  detached sessions", and reopening its row would start the program a second time.

## Checked on Windows

All on debug builds, each window on a desktop of its own, as the dev instance with its own pipe and state folder.
Nothing went to the desktop in use; the one key chord of the script (Alt+F4) is posted to its own window.

The first commit (11 checks then):

- `scripts/e2e/windows/startup-tabset.ps1`: the tree of `1732a6e9` 3 passed, 8 failed; the first commit 11 passed,
  twice. A build of it that read only `Client::is_lost`, without the question to the daemon: 11 passed, three
  times of three, so that question rests on reading the client and on its unit test, not on a run that failed
  without it.
- Seven changes of the rule, each one alone, each failing its unit test and put back.

The second commit (20 checks):

- `startup-tabset.ps1` on this code: 20 passed, 0 failed, twice. The window ended at tab 2 of 24: `last` held 24
  rows, the next start ran 24 sessions, `previous` and `last` held 24 rows. The daemon ended at tab 2 of 24: `last`
  held 24 rows, nothing in the closed tabs, the window stayed, the start after it ran 24 sessions. The daemon
  halted with 1 of 6 tabs open: the set whole and the closed tabs empty while it was silent; after it went on the
  start ended, 1 row in the set and 5 in the closed tabs. With closed tabs that could not be written the set kept
  its four rows, and ended as it should once they could, by the wait and by a close of the window. With the daemon
  silent at the second window's first request: one list that did not come in the log, 6 sessions, all 6 shown.
- The same script on the tree of `1732a6e9`: 4 passed, 16 failed. Beyond the first commit's eight: the halted
  daemon left `last` with the 1 tab that had opened; the silent first list ended with 12 sessions for 6 rows.
- On the first commit: 12 passed, 8 failed, the eight being what this commit adds (the late end, the closed tabs
  that cannot be written, the close, the first list: 12 sessions for 6 rows there too) and one log line whose
  wording changed.
- Two builds of this code with one line taken out, each failing one check and no other: without
  `end_before_close` in `close_window`, the window closed with all four rows in the set and none in the closed
  tabs (19 passed, 1 failed); with the list asked once, the window ended and showed none of the 6 sessions (19
  passed, 1 failed).
- Nineteen changes of the rule, each one alone, each failing its unit test and put back: saving during a start;
  the last row on top; more said to be kept than the list holds; the mark believed without asking; a late end
  without an answer; the list asked once (the helper, and its use in `start_tabs`); writing past a closed tab that
  failed; the row of an ended session not kept; the save before `opened`; a save inside `start_tabs`; the window
  dropped before the save; a save with the closed tabs unwritten; a save with the daemon silent; a start without a
  list not marked as ended; a late end that writes when the window will not save; no end before the close; the
  row of a failed reattach not held; an "already open" row counted as not opened.
- Other scripts against this code, the same way: `windows.ps1` 44 passed, 0 failed; `title-save.ps1` 10 passed;
  `daemon-crash.ps1` 4 passed. `restore-cmd.ps1` 12 passed, 3 failed ("after the daemon ended": claude resumed
  nowhere) and `start-folder.ps1` 5 passed, 1 failed (a start from a terminal in a folder opened at home): both
  fail the same checks on the tree of `1732a6e9` built the same way, so not from this change; why is looked into
  separately.
- `cargo fmt --check`; clippy of `haetty-gui`, all targets, warnings as errors; the unit tests of `haetty-gui`
  (1375 passed, 21 ignored); `tools/check-docs.py`; the pre-commit hook with the files staged.

The third commit (24 checks):

- `startup-tabset.ps1` on this code: 24 passed, 0 failed. New: a window whose start had not ended (closed tabs
  that cannot be written) and whose two tabs are closed one by one leaves no row of the old set in it, the two
  rows that did not open are in the closed tabs, and the start after it opens one new tab; a start without a
  session list (above). On the second commit: 22 passed, 2 failed: the set still held all four rows and the start
  after it ran the two old tabs again.
- Two changes of the rule, each alone, each failing its unit test and put back: no end before a window ends with
  its last tab; a drop after a save that failed.
- `windows.ps1` 44 passed, 0 failed; `daemon-crash.ps1` 4 passed. fmt, clippy of `haetty-gui`, the unit tests
  (1375 passed, 21 ignored), `tools/check-docs.py`, the six script checkers, the pre-commit hook with the files
  staged.

## Not checked

- Linux: no build and no run; the code is shared, the script is Windows only and has no Linux counterpart yet.
- A remote row that fails and a saved window that does not start: unit tests and reading only.
- A session that ends between the plan and the reattach, in a real window: `ended_rows` and `StartEnd::refuse` have
  a unit test; no run produced it.
- A start without a session list was run (the third commit's script): both requests unanswered, the window
  ended, the set whole, the window's row with no closing time and marked as ended, and the start after it showed
  the 6 sessions, none twice. Not measured: how long the window takes to end.
- Rules that rest on a unit test that reads the source, not on a run that failed without them: no write by a late
  end when the window would not save; `daemon_lost` before the error of a start without a list; the row of a
  failed reattach handed to `StartEnd::refuse`; no drop after a save that failed.
- Two background runs of these checks were stopped by the PC when memory ran short; one had a source file changed
  for its stage, which was put back from the kept copy and compared, and the stages were run again one at a time.
- The late end by the 10 s tick after a silent daemon was run; the late end by a close after a silent daemon was
  not (the close was run for the closed tabs that cannot be written; the code path is the same from `end_later`).
- More than 20 rows without an answer.
- The four kinds of a tab shown twice were not produced.
- `tabs.ps1` types a Hangul character, which needs the desktop in use: not run. The integration tests of
  `haetty-gui` and the other end-to-end scripts were not run on this tree.

## Later

- A start that fails shows the person nothing: for a start without a session list the window is gone after about
  10 s. What a start that cannot go on shows on the screen is the same question as for a window that cannot open
  its first tab, which is open for the person with the `haetty WORD` change; to be done with it, not here.
- From the second independent read: when one window ended by a start without a session list and another window
  of the set is closed in the ordinary way afterwards, the next start opens only the ended window, and the tabs
  of the window that was closed go to the closed tabs (20 at most). That is today's rule for a window that ended
  abnormally; whether it is right for this case is not decided.
- From the same read: a window that is closed while `closed.tsv` can never be written leaves the tabs opened
  after its start in no file. One way: save the rows that could not be moved together with the tabs of that
  moment into the set.

## Merge note

`windows/2026-12-31-agy-tab-restart` (`0e7b98ce`) changes the same functions. `start_tabs`: its
`restore_attached_agents` line stands beside the `reopen` call here, which is now followed by
`end.unopened = unopened;`. `open_saved`: its body is `reopen` here, and the `save_last` it adds after a restored
agy tab is a no-op during a start (the save at the end writes the same row) and works as before for a reopened
closed tab. Its "already open" `continue` must stay out of the rows that did not open, as the Claude Code one does:
the unit test `a_row_passed_over_as_already_open_is_not_one_that_did_not_open` counts three `continue` in `reopen`
and will fail on the fourth, to be raised to four only with that `continue` before any `unopened.push`. The first
session list of `start_tabs` is now `live` out of `asked_twice`; a function of that branch that takes the list as
the daemon gave it takes this one.
