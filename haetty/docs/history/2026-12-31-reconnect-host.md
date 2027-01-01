# 2026-12-31: a remote tab whose program ended (item 151)

Three faults of `main` `1732a6e9`, found by an independent reader. The first two were then seen in a run by another
session (Windows debug build, two daemons on one PC); the third is by reading, with a test. Branch
`windows/2026-12-31-reconnect-host`, on that commit; the person approved its push on 2026-12-31 (item 151).

## Causes

1. **255 in a remote tab.** `Tab::dropped` took the exit code 255 of a remote tab for a lost connection without looking
   at the program. A remote tab has no `ssh` of its own: its link reports a loss itself. A remote shell that ends with 255
   is ordinary (`ssh` fails with 255, then `exit`). Enter then called `reconnect`, which starts the tab's program with
   the local daemon and did not ask whether the tab was remote. For a cmd or PowerShell host that gives a shell on this
   computer where the remote one was; the tab's host was gone from the tab bar and from the tab set.
2. **A program run twice.** After a drop, `realize` counted only `Running` sessions as there. A session that had ended
   but was still in the host's list was "no session there any more", and its program was started again.
3. **No answer taken for "no sessions".** `realize_or_connect` read a session list that did not come within 5 s as an
   empty one. With the link up, opening a saved remote tab or Enter on a refused one then started a program beside the
   running one. A link that comes up is not affected: it is up only once its list has come. In 0.13.0 too.

## What changed

- `LocalSsh` holds what `reconnect` starts. Its one constructor, `LocalSsh::dropped`, gives nothing for a remote tab.
  `Tab::dropped` (the hint, Enter, Devices, the log line) is the same question. A local tab whose `ssh` ended with 255
  is as before, and so is a remote tab whose link is lost: "connection lost, reconnecting", Enter retries at once.
- `back` decides what a remote tab does when its link is up, `bring_back` does it; `realize` calls that for each tab.

| the host's list | the tab | what happens |
|---|---|---|
| running or held | any | attach, also when the tab was marked ended |
| ended | any | attach, the exit code from the list |
| not there | was running | start again (design/14 14.7) |
| not there | ended, or `plain` | stays ended, no start |

- `listed` asks for the list; without an answer it starts nothing and refuses the host's waiting tabs with "no answer to
  the session list", so that Enter asks again.
- The tab of a remote Pull or Fetch is `plain`, as the local one is. So it is not saved in the tab set either, and gets no
  Claude integration. The git screen's remote shell tab is not `plain`.
- No protocol change. An attach to an ended session gives its last screen but no `Exited` event; the code is in the list.

An ended tab is not written to the tab set at the next save. That is the rule for every tab and stays: the host of an
ended remote tab remains on the tab until it is closed, not in the tab set.

## Not changed

The script of `ssh-host.NAME.command` can still run a second time: when it ends during a drop, and its session is gone
from the host's list before the connection is back (a haetty window was opened on that host, or its daemon or the machine
started again). The tab was running when the link went, so the third row of the table applies.

`open_saved` reads an unanswered list of the local daemon as empty in the same way. By reading.

A local tab: the tab set is not saved when a program ends, so after a forced end of haetty the program of a tab that had
already ended can run again at the next start. By reading.

## Checked on Windows, debug builds

Unit tests. `ends_with_255…` builds tabs and asks `Tab::dropped` and `LocalSsh::dropped`; it runs no daemon. Those
of `back_tests` run `bring_back`, the function `realize` calls, against an in-process daemon and really drop and renew
the connection. The window's own `reconnect` and `realize` need a window; `remote.ps1 -Window` covers those with
two daemons, a test sshd and real keys.

| taken out | what fails |
|---|---|
| the remote check in `LocalSsh::dropped` | `ends_with_255…`: the program to start here is given |
| the line's rule alone (255 in a remote tab is "lost") | `ends_with_255…` |
| "ended in the list is not started" | `a_remote_program_that_ended_is_shown…` |
| "a tab that has ended is not started" | `only_a_shell_whose_session_is_gone_while_it_ran…` |
| "a `plain` tab is not started" | the same test, its `plain` row |
| "no list, no start" | `a_session_list_without_an_answer…`: a second program is started |

`remote.ps1 -Window`, with `exit 255` typed in a remote cmd tab, Enter, then a real drop:

| the program | result |
|---|---|
| before both fixes (the script without its drop step) | 54 passed, 3 failed: "connection dropped" in the log, a new session in the local daemon, the tab's host gone from the tab set |
| the first fix only | 56 passed, 2 failed: started again after the drop, 4 sessions there, then 5 |
| both | 58 passed, 0 failed |

The check of the host in the tab set was replaced by the drop step: an ended tab is not in the tab set anyway.
`held.ps1`: 15 passed, 0 failed. These two ran on `0367cec5`, before the third fix. The whole workspace: clippy with warnings as errors and the build of all targets clean,
unit tests 2178 passed, 0 failed at `0367cec5`, 2179 with the third fix. Not compiled and not run on Linux.

To do: an `exit 255` step in the Linux `remote.sh`.
