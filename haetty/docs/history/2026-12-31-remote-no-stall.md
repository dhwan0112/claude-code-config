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

## Checked

Windows, debug build. With the lock put back in `query` its test fails, the question waits for the other one's answer;
with the log read on the caller's thread its test fails too. Both hosts in these tests are silent ones on loopback.
`Win::ask_log`, which chooses the way, needs a window; a test reads the source instead: only `read_log` calls
`session_log`, and only this computer's client is asked at once. No window was run: a stopped daemon in a real window was
not tried with this fix. Linux: not compiled, not run.

## What is left

By reading, not measured. The window's thread still asks and waits here:

| what | asks | limit |
|---|---|---|
| a new tab on a connected host, Enter on a refused tab, a link that comes up | `list_sessions`, then `create` for each waiting tab | 5 s, 10 s each |
| a tab in a remote repository's folder, from the git screen | `create` | 10 s |
| a link that comes up, with messages on | `relay` | 5 s, and the local daemon's |
| the Sessions screen | `list_sessions` for each host with a kept list | 5 s each |
| a selection whose edge is off the screen | `rows` | 10 s a row |
| the diff view | `get_edit`, `GetGitDiff`, `patches` | 5 s, 8 s, 5 s |
| the inline split | `patches` | 5 s |
| ending a process | `end_process` | 5 s |

Each of these also waits for the lock while another call holds it. A send has no limit: it blocks when the pipes to the
host are full. The local daemon is asked in the same waiting way.
