# A remote host that stops answering, and the window's thread (2026-12-31)

An independent run saw a real window take no keys for more than 10 s while the daemon of a remote host was stopped. An
independent reader found the two causes that need nothing from the person, and the list below.

## What waited

- Every `Client` has one lock, `request`. A call that waits for an answer holds it for its whole time limit. `query` only
  sends, but took the same lock. Every 3 s the sidebar sends `ListTasks` to each connected host from the window's thread,
  and a second thread asks the same host for its sessions (up to 5 s). So the window waited up to 5 s for that thread,
  also with a local tab in front.
- With a remote tab in front and the log section of the sidebar on, the window's thread asked the host for the session's
  log every 5 s and waited up to 5 s.

Together up to 10 s at a time, until the link is dropped after 45 s without a sign of the host.

## What changed

- `query` takes its number from an atomic counter and sends, without the lock. The other calls take their numbers from the
  same counter, so no two are the same. A message is still written whole: `Shared::send` holds the writer's own lock.
- The log of a remote tab is read on a thread (`read_log`) and comes back as the event `SessionLog`. One read runs at a
  time for a host and session (`log_reading`); without an answer the log that is shown stays. The answer finds its tab by
  host and session. The log of a tab of this computer is still read at once.

### A new tab on a connected host

Enter on a new tab asked for the session list (5 s) and then for each waiting tab's session (10 s each), on the window's
thread. An independent run in a real window (`wt-wincheck-r`, with the host's daemon halted) showed it: with the two
changes above a local tab took its keys within 2 s, and opening a tab on that host still held the window for over 10 s.

- `realize` now only gathers what each waiting tab needs (`Wanted`) and gives it to a thread (`open_in_background`). The
  thread asks for the list when there is none, then starts what has to be started, one tab after another, and each comes
  back as the event `TabOpened`. The window attaches the session when it takes that event: the events of a session that
  no tab has yet are dropped, and one lost first frame would leave the tab empty. The rules for a session that ended or
  is gone (`back`) are unchanged.
- Meanwhile the tab says `HOST: opening the tab`, and a key typed there is not sent, with a hint. At the limit the tab
  shows the failure and "Enter to retry", as before.
- Each start has a number (`Tab::opening`). A lost link ends the start. An event for a tab that is closed or has another
  number is not taken, and a session that was made for it is closed on the host. The close is sent on a thread
  (`Openings::undo`) that waits for a `Sync` after it, up to 5 s: when the closed tab was the host's last one, the
  thread holds the last handle on the link, and ssh ends with that handle, possibly before it has passed the close on.
- Closing haetty in that time would have left the session that the host was making without a tab and without anyone who
  closes it. The window closes at once, and the process stays until the host has answered, at most 11 s, and only when a
  tab was opening (`Openings::end`). A session that was made is closed on the host, with a `Sync` after it, so that the
  request has arrived before the link's program ends. An answer that the window had not taken yet is handled the same way, within the same 11 s.
  "Restart now" does not wait for this: it runs on a thread beside `restart_after_close`, which starts the new version and
  then watches it for 20 s in the same old process anyway. The thread holds only the connection to that host, none of this
  computer's daemon, its socket or its locks (by reading). Until it ends, the new version can find the old connection still
  holding the name for relayed messages on that host; the relay then tries again, as it does for any other client.
- In `f8960616` the closed window stayed on the screen, frozen, for that time: 3.3 s, 4.2 s and, with two tabs, 11.1 s
  in a real window (`wt-wincheck-r`). It is older than this branch, seen after "Restart now" too, and is fixed on a
  branch of its own, `2027-01-01-close-hides-window`, which this one takes in by a merge.
- The git screen's tab in a remote folder starts the same way. A refusal is now shown in that tab, not in the git screen,
  which is closed by then.

This is on `windows/2026-12-31-reconnect-host` (`6cf279bf`), merged into this branch, because that one changed the same
functions.

Choices made: closing a remote tab leaves its session running on the host, but one that was made for a tab closed before
it opened is closed, since nobody saw it.

## Checked

Windows, debug build. With the lock put back in `query` its test fails, the question waits for the other one's answer;
with the log read on the caller's thread its test fails too. Both hosts in these tests are silent ones on loopback.
`Win::ask_log`, which chooses the way, needs a window; a test reads the source instead: only `read_log` calls
`session_log`, and only this computer's client is asked at once. No window was run: a stopped daemon in a real window was
not tried with this fix. Linux: not compiled, not run.

For the new tab: `a_new_tab_on_a_host_that_does_not_answer_leaves_a_local_tab_usable` starts a tab on a silent host and
types into a shell of a real local daemon meanwhile; with the questions asked on the caller's thread it fails. A start
that is no longer wanted is undone in `a_session_made_for_a_tab_that_is_gone_is_closed_and_a_found_one_runs_on`. A
session that the host makes while haetty ends is closed in
`a_session_made_while_haetty_ends_is_closed_before_the_process_does`, once late and once already in the queue. That a
session is attached only then: `a_new_session_is_attached_only_when_its_tab_takes_it`. A closed tab's session is closed
also when its tab was the last user of the link: `a_session_is_closed_though_its_tab_was_the_last_one_of_its_host`;
without the wait for the `Sync` it fails. The source is read here too: only the thread's functions ask for the list or a
new session. The event's way into the window (`tab_opened`) needs a window and has no unit test.

In a real window (`wt-wincheck-r`), with `965ba9d1` before and `f8960616` after: Enter for a new tab on a halted host
held the window for 15.1 s before and 0.1 s after; closing haetty while a tab opened left one session on the host
before, none after; two tabs opened one after the other failed after 5.1 s and 20.1 s.

## What is left

By reading, not measured. The window's thread still asks and waits here:

| what | asks | limit |
|---|---|---|
| a link that comes up, with messages on | `relay` | 5 s, and the local daemon's |
| the Sessions screen | `list_sessions` for each host with a kept list | 5 s each |
| a selection whose edge is off the screen | `rows` | 10 s a row |
| the diff view | `get_edit`, `GetGitDiff`, `patches` | 5 s, 8 s, 5 s |
| the inline split | `patches` | 5 s |
| ending a process | `end_process` | 5 s |

Each of these also waits for the lock while another call holds it. A send has no limit: it blocks when the pipes to the
host are full. The local daemon is asked in the same waiting way.

A session that the host makes after the 10 s stays there without a tab; `windows/2026-12-31-late-created` (`48208011`),
which is not in this branch, closes it while haetty runs. When haetty ends and the host answers later than that, nobody
closes the session: that needs the daemon to know that the asker is gone (that branch's record says the same). It was so
before this change too.

Two tabs opened one after the other on a halted host can leave two sessions when haetty is closed meanwhile: the second
start waits for the first one's answer and can be sent after the first gave up, also when the window is closed by then.
For the same reason the second tab's failure is shown later than after 10 s. Found by the independent reader (SB).

## For the merge

By the independent reader, against `main` at `40d5443e`: conflicts in `main.rs` (keep both: the `openings` thread, and
`restart_after_close(r)` as `main` has it), `docs/code/haetty-gui.md` and `docs/person-checks.md`.

Merged on 2027-01-01, with `main` at `40d5443e` under it, as `local/2027-01-01-close-hides-window`: these three and the
changelog, both sides kept. With that branch the window is hidden as soon as haetty is closed, so the process that
stays to close a session has no window. That was not seen in a real window yet.
