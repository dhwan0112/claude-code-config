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
  open is not one of them. `end_start` puts them on the closed-tabs list (`tabsets::push_closed`, the first row on
  top), says so in the hint place (`N tab(s) did not open: kept under "Reopen a closed tab"`) and in the log, and only
  then saves. Only a start does this: "Reopen a closed tab", "Open saved tabs" and the session list call `open_saved`
  as before, and a closed tab that fails to reopen stays where it is.
- **Nothing is written when the daemon did not last through the start.** `end_start` reads `Client::is_lost`; when
  a row did not open or a running session could not be taken back it also asks the daemon for its session list
  once, because the mark that the connection is gone is set by another thread and a request that fails says so a
  moment earlier. Either way: no row goes to the closed tabs, the set is not saved, no window is dropped, `opened`
  stays false, the log says that the set stays as it was, and the hint place says for 3 s that this window does not
  save its tabs. The handler that sees the daemon's end calls `save_last` as before; the same rule now stops it
  there, and its own hint, which stays, follows when the daemon is gone.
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

Two cases can still end with a tab twice, both only when the next start comes before the program in the tab has
reported (a matter of seconds):

- a Claude Code row with a conversation id but no transcript yet: the cut start began a new conversation, which
  carries no `--resume`, so nothing ties its session to the row;
- a shell row that is reopened with `claude --resume` typed into it, in claude's folder: neither the folder nor a
  conversation id matches until claude in that shell reports.

Before this change neither could happen, because the rows that had opened were in the file with their session ids;
the price was the other N − k rows.

## The other side: a start that never ends

While a start runs nothing is saved, so a window that hangs in its start and is ended by hand leaves the set of the
run before. That is the side on which nothing is lost. What can hold a start up was read: every request to the
daemon has a limit (5 s, 10 s for one), a remote row opens as a place for its tab and connects later, and a local
row is one request. A daemon that is alive but answers nothing makes a start of N rows take up to N times that
limit; it then ends as "the daemon did not last", unsaved. A window whose start ended that way does not save its tab
set for as long as it lives, also when the daemon answers again later; the hint place says so once, for 3 s, and
the log keeps the line. So one request that a living daemon does not answer in its 5 s, at the end of a start in
which something had failed, costs that window its saving; the set of the run before is what the next start
restores. Saving again later was not chosen: the tabs that did not open then would be missing from the set with no
copy on the closed list. No case was found in which a start that goes well never reaches its save.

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

- `scripts/e2e/windows/startup-tabset.ps1` on debug builds, each window on a desktop of its own, as the dev
  instance with its own pipe and state folder, no key or pointer input:
  - the tree of `1732a6e9`: 3 passed, 8 failed. The window ended at tab 1 of 24: `last` held 1 row; the next start
    ran 1 session; `previous` held 1 row. The daemon ended at tab 2 of 24: `last` held 2 rows, and the start after
    it ran 2 sessions. The two rows that could not open were in no file.
  - this change: 11 passed, 0 failed, twice on the committed code. The window ended at tab 2 of 24: `last` held 24
    rows, the next start ran 24 sessions, `previous` and `last` held 24 rows. The daemon ended at tab 1 or 2 of 24:
    `last` held 24 rows, nothing went to the closed tabs, the window stayed, and the start after it ran 24
    sessions. The rows with a missing folder and a missing program were in the closed tabs, the first on top, and
    not in `last`.
  - a build of this change that read only `Client::is_lost`, without the question to the daemon: 11 passed, 0
    failed, three times of three. The question therefore rests on reading the client, not on a run that failed
    without it.
- Seven changes of the rule, each one alone, each failing its unit test and put back: saving during a start; the
  last row on top; the save before `opened`; a save inside `start_tabs`; the window dropped before the save; a
  failed reattach not asked about; going on after a lost daemon.
- Other scripts against the committed code, the same way: `windows.ps1` 44 passed, 0 failed (several windows of one
  set, their starts and closes); `title-save.ps1` 10 passed; `daemon-crash.ps1` 4 passed. `restore-cmd.ps1` 12
  passed, 3 failed ("after the daemon ended": claude resumed nowhere) and `start-folder.ps1` 5 passed, 1 failed (a
  start from a terminal in a folder opened at home): both fail the same checks on the tree of `1732a6e9`, so not
  from this change; why they fail here was not looked into.
- `cargo fmt --check`; clippy of `haetty-gui`, all targets, warnings as errors; the unit tests of `haetty-gui`
  (1369 passed, 21 ignored); `tools/check-docs.py`; the pre-commit hook with the files staged.

## Not checked

- Linux: no build and no run; the code is shared, the script is Windows only and has no Linux counterpart yet.
- A daemon that is alive but answers nothing at the end of a start (read only).
- A remote row that fails, a running session whose reattach fails, and a saved window that does not start: unit
  tests and reading only.
- The two cases of a tab shown twice were not produced.
- `tabs.ps1` types a Hangul character, which needs the desktop in use: not run. The integration tests of
  `haetty-gui` and the other end-to-end scripts were not run on this tree.

## Merge note

`windows/2026-12-31-agy-tab-restart` (`0e7b98ce`) changes the same functions. `start_tabs`: its
`restore_attached_agents` line stands beside the `reopen` call here. `open_saved`: its body is `reopen` here, and the
`save_last` it adds after a restored agy tab is a no-op during a start (the save at the end writes the same row) and
works as before for a reopened closed tab. Its "already open" `continue` must stay out of the rows that did not
open, as the Claude Code one does.
