# 2026-12-31: a start does not wait without end for a daemon that does not answer

Found while reading for the update start count (`docs/history/2026-12-31-update-start-count.md`), and built on top of
that branch, on `windows/2026-12-31-hello-limit`. No protocol change: the messages and the protocol number are the same,
only how long a client waits for the first answer. No protected path, no reference frame.

## Cause

A client's first message is `Hello`, and the daemon answers `Welcome` or `Refused`. Reaching the daemon has a limit (2 s;
50 ms for the hooks) and so has every later request (`wait_reply`), but the read of that first answer had none. A daemon
process that holds the pipe or socket and does not answer, because it hangs or is stopped, kept the client waiting for as
long as it stayed like that.

- A window is made before the daemon is asked, so it stayed empty.
- For the first start after an update this start was counted, never confirmed and never ended. The start count's 120 s
  were its only end, and every start in that time waited in the same way.
- A `haetty` subcommand that asks the daemon did not return.

## What changed

- `haetty-proto` `client.rs`: `first_answer(stream, limit)` reads the answer to `Hello`. `hello_limit(role)` is 30 s
  (`HELLO_LIMIT`) for Control, Observe, Task and View and none for Report.
- `bridge.rs`: the bridge on another machine is a fourth reader of that answer, from that machine's daemon. It now reads
  it with the same `hello_limit(role)` (it carries Control and Observe only) and answers a timeout with `Refused` and
  the timeout's text, like its other refusals.
- The limit is passed where the connection is made on this machine: `Client::connect`, `connect_with`,
  `connect_or_spawn`, `ObserverClient::connect`, `TaskClient::connect`. `over` of the three clients, which takes a
  connection made elsewhere (the ssh bridge, the tailnet, tests), passes none.
- How the wait ends: a clone of the stream goes to a thread that waits for the limit or for the answer. When the limit
  passes it shuts the stream, which ends the read. Whether the answer came in time is decided by one compare-and-swap
  between the two, not by what the ended read returned. So an answer that arrives at the limit is either a connection
  that works or a timeout. The thread is joined before the function returns, so no clone of the stream outlives the
  wait and nothing delays the close of a connection later.
- The error is `ConnectError::Io` of kind `TimedOut`. Its text names the process at the other end where the system
  tells it (`Stream::peer_pid`: the pipe's server on Windows, the socket's peer on Linux), says that nothing was ended
  and what to do: try again, and end that `haetty daemon` process if it stays like this (its sessions end with it).
  haetty ends nothing itself.
- For a window nothing else had to change: a connection error other than the refusal by an older daemon already ends
  the start through `fatal`, which gives the start's record up and keeps its count. The next start rolls back.

## Why 30 seconds

- The daemon writes `Welcome` on the connection's own thread as soon as it has read `Hello`, before its main loop
  hears of the client (`haetty-daemon` `lib.rs`). A daemon whose main loop is busy still answers.
- What cannot be told apart from a daemon that never answers: one that is stopped (suspended, under a debugger) or a
  machine that stands still for longer than the limit. For the first start after an update that is a rollback of a good
  version, the kind of harm the start count was made against. Only a longer limit lowers that risk. 30 s of an empty
  window were chosen over 10 s for that reason.
- 30 s is below the start count's 120 s, which stays as the end for a start that hangs in another way.
- 30 s is above the 20 s for which "Restart now" watches the process it started. So the rollback of a version whose
  daemon does not answer comes at the next start and not from the window that restarted.

## Why not the hooks

- Claude Code's hooks and the API proxy connect with `connect_with` and `Role::Report`, from two protected files. A
  limit there changes what a hook does while a daemon does not answer, so it is a decision of its own and not part of
  this change. `limit_for` in `client.rs` is where it would be set.
- Held by tests: the role's value; with one short limit given to the same code a Control client ends and a Report client
  waits on until the listener drops the connection; the two hook files' only call is `connect_with` with `Role::Report`;
  and without a limit `first_answer` does nothing but the read.

## The hooks, measured (2026-12-31, after the push)

The question whether the hook role should get a short limit of its own was put to the person as "so that Claude
Code's hooks do not wait without end when the daemon has stopped", and approved in those words. Measured before
anything was written, that does not happen, so nothing was changed: `hello_limit(Role::Report)` stays `None` and no
protected file is touched.

- A hook already ends by itself. `report::main` hands its work to a thread, waits for it at most its own time (250 ms
  for `PreToolUse` and `PermissionRequest`, 1000 ms for the rest) and then ends with code 0 whether the thread is done
  or not.
- Measured on Windows with a debug build of the window's program run as `hook EVENT`, with `HAETTY_INSTANCE=dev` and
  `HAETTY_SOCKET` naming a pipe of the test's own whose listener takes the connection and never answers, three runs
  each: `PreToolUse` 285 and 293 ms (the first run, 2157 ms, is the first load of the 200 MB debug program),
  `PermissionRequest` 293 to 309 ms, `Stop` 1036 to 1047 ms; each with exit code 0 and nothing on stdout or stderr.
  With nobody listening: 31 and 34 ms.
- A limit of 250 ms or more would change nothing a hook does. A shorter one would drop the report of a daemon that is
  slow and alive, which is the behaviour the protected area is there for. So the item is closed as not applicable.
- **Open, and a decision of its own:** the proxy's `report_args` calls the same connection (`connect_with`,
  `Role::Report`, name `claude-proxy`) with no time of its own around it, before it starts claude. With a daemon that
  takes the connection and does not answer, `claude` typed in a haetty tab would not start. Read from the code and
  held by the unit test of the role's wait; the proxy was not run, because running it starts the real claude. A limit
  for the role in `limit_for` would end that wait and would touch no protected file, but its effect is on the start
  of claude and not on a hook, which is not what was approved. It waited for the person's answer, which came the
  same day: the next section.

## The proxy's report has a limit of 1 s (2026-12-31, protected area, approved)

The person approved, as a question of its own, a limit of about 1 s on the connection that `claude` typed in a tab
makes to the daemon before it starts claude. The commit before this section's is that change and nothing else, in
`crates/haetty-cc/src/proxy.rs` alone.

- `report_args` hands its report to a thread (`report_within`) and goes on when the thread is done or after
  `REPORT_LIMIT`, 1 s, whichever comes first. The report itself (`report_to`) is the code as it was: dial 50 ms,
  `Hello` as `Role::Report` named `claude-proxy`, the arguments, a `sync` of at most 500 ms. The 1 s is around all
  of it.
- Why not a limit for the role in `limit_for`: that would put the watcher thread and the second handle of
  `first_answer` into every hook's connection, on a daemon that answers too. A hook is not touched this way:
  `report.rs`, the role's wait and every other role's limit are as they were.
- Why 1 s: a daemon that answers is expected to do so well inside it (how long a busy daemon takes was not
  measured), and the report then ends before the limit. With a daemon that takes the connection and is silent,
  claude starts 1 s later than usual in place of never. Half a
  second would drop the report of a daemon that is alive and slow for that long; the 30 s of the other roles
  would leave a person who typed `claude` in front of nothing for half a minute.
- What is lost at the limit: on Linux the proxy becomes claude (`exec`), the thread ends with it and that one report
  is not made; the tab's claude then has no arguments noted for a later restart of the tab. On Windows the proxy
  stays as claude's parent, so the thread stays too: when the daemon answers later, the report still goes out,
  late. Both are held by the tests as far as a test can: the late report by a test, the `exec` by reading.
- claude starts whatever the report did: `report_args` returns nothing, and none of the three functions ends the
  process.

Known, found by the independent read after the push (2026-12-31), and not told to the person when the limit was
approved: the arguments of that report are also what the daemon judges by whether a claude runs without permission
questions, for messages from another machine (`Sess::bypass`, used by `remote_refusal`), as long as no hook of the
session has told it a `permission_mode`. When the report is not made (Linux) or is late (Windows, until the daemon
answers), a `claude --dangerously-skip-permissions` typed in a shell tab is judged by the shell's arguments until a
hook tells the mode.
- What that changes, by reading: a message from another machine that should be refused at once with the line about
  `messages-bypass` is taken and waits. It is not pasted: a paste needs a turn that ended, the `Stop` hook that ends
  a turn carries the mode (6 of 6 in the recorded run `haetty-cc/tests/data/h0-run1.jsonl`; `SessionStart` and
  `SessionEnd` carry none), and the daemon notes the mode of a hook before it counts the turn. The message is then
  withdrawn as `bypass`. A hook that is lost to its own limit changes nothing in the daemon, neither the turn count
  nor the mode.
- Not known: whether a `StopFailure` payload carries the mode (none in the recorded run). A first turn that ends
  that way, with its `UserPromptSubmit` lost too, would leave a turn counted and no mode.
- Also changed while the report is missing: the sidebar's `bypass permissions` word for that claude.
- Seen on the way and not from this change: the mode of an earlier claude in the same tab stays after it ended, so
  a second claude is judged by the first one's mode until its own first hook with a mode, whether or not the report
  arrived.
- Closing this in the daemon (a mode that is not known yet counts as "without questions") is proposed to the
  coordinating session and is not in this branch.

Checked on Windows: in the commit message. No proxy was run, because a proxy that runs starts the real claude; the
window run is person check 48.

## Other machines

- Over ssh this side's first answer comes from the bridge, after the login on the other machine and the bridge's start.
  That wait has no limit and gets none here: the login may ask for a passphrase, and the attempt stays "connecting"
  until it is answered or given up (`bridges.rs`: `Link` has no time limit for an attempt).
- What is bounded is the bridge's own wait for its daemon, which is a connection on that machine. After 30 s the bridge
  sends `Refused` with the timeout's text. The window shows a refusal from the other side as `remote: …`
  (`remote_refusal`), and `verdict` in `bridges.rs` stops a link on a text with `remote: ` and shows it as said, without
  a retry. Read in the source, not run over a real ssh.
- After the independent read (2026-12-31): the bridge's message carried the daemon's process number as the local one
  does, and at the window it read `remote: the daemon (process 1234) … end that process`: a number of the other
  machine, shown on this one, where it may name any process. The bridge now asks with `Asked::ByBridge`, and its text
  says `on that machine`, `its process there: N, which is no process of this machine`; the window puts its own name
  for the host in (`name_machine`), in `Link::failed` and in `haetty remote check`. Nothing new is logged: the text
  goes where the refusal went before. A window without this change shows the bridge's words as sent ("on that
  machine"), which is still right.
- A link stopped by this refusal is not tried again by itself, also after that machine's daemon has recovered: the
  person presses Enter on its line. That is how every `remote: ` refusal is treated; a retry for this one alone is
  not made here.
- `task new --host`, `handoff --host` and `wait worker --host` do not go through a bridge: ssh runs haetty on the
  other machine, that haetty asks its own daemon, and `hostrun::relay` showed what it wrote on its error output as it
  was, so "the daemon (process N) did not answer" appeared here with a number of that machine and no host. `relay`
  now puts `HOST: ` before what a failed remote command said on its error output. The output and the exit code are
  untouched (a `wait` that timed out answers on its output with 124, and that line stays as it is). Found by the
  second read, in the source; not run over a real ssh.
- The two mixed pairs: a bridge with this change and a window without it get the same result, since the refusal is an
  ordinary `Refused` message that every version shows that way. A bridge without this change and a window with it stay
  as they were: the bridge waits without end and the attempt stays "connecting".
- `haetty remote check` started without a window of its own (Windows) gives up after its own 30 s
  (`WITHOUT_WINDOW_FOR`), which with the login's time comes before the bridge's refusal; its message is the one it had.
- The tailnet connection reads the first answer with its own limit of 3 s (`tsway.rs`). Not changed.

## Checked on Windows

- Without the rule (the thread does not shut the stream when the limit has passed) the test of a listener that never
  answers fails: "the wait for the answer has no end".
- As written: `cargo fmt --check`, clippy of the workspace with all targets and warnings as errors, the 43 tests of
  `haetty-proto` (10 new), all nine test files of `haetty-daemon` (65 tests, 1 new), the window's test files `bridge`,
  `mcp`, `messages`, `observe`, `permission` and `wait` (44 tests), the workspace's unit tests (2194 passed, 0 failed),
  pre-commit.
- The new tests, in `haetty-proto` `client.rs` (`hello`):
  - a listener that takes the connection, reads `Hello` and never answers: with a limit of 0.6 s the wait is not over
    after half of it, ends with `TimedOut` and the text with this process's number, and the listener's own read ends;
  - an answer in time: the call returns, and after the limit has passed a message still reaches the listener;
  - an observing client and a task client connected with the real 30 s and dropped: the listener sees the end at once,
    so nothing of the wait holds the connection;
  - 24 rounds in which the answer is written exactly when the limit passes: each is a connection whose next message
    arrives, or a timeout whose connection the listener sees ended;
  - every role but Report has the limit, and it is 30 s;
  - the role rule with one short limit (0.6 s) given to the code `connect_with` runs: a Control client ends with
    `TimedOut`, a Report client beside it still waits three limits later and ends when the listener drops the
    connection, with an error that is no timeout;
  - the source: without a limit `first_answer` returns the read before anything else, the three `connect` paths pass
    `hello_limit`, the three `over` pass none, and the two hook files' only call is `connect_with` with `Role::Report`.
- In `bridge.rs`: a bridge whose daemon takes the connection and never answers ends after its limit (0.5 s in the
  test) with `Refused` and the timeout's text, the client's side reads exactly that message, `remote_refusal` makes
  `remote: the daemon …` of it, and the listener's own read ends. The source holds that `serve` gives `hello_limit`.
- The rule that the compare-and-swap decides and not the read: a stream whose read waits three limits and then gives
  a whole `Welcome` is a timeout. With the read's result deciding instead, this test fails.
- The 24 rounds with an answer written at the limit passed five times also with the read's result deciding. They do
  not hold that rule; they hold that neither outcome leaves a connection half open.
- In `haetty-daemon` `tests/daemon.rs`: a connection that writes `Hello`, is shut and dropped without reading the
  answer does not keep a daemon with a 2 s idle exit from ending.

## Not checked

- Linux: `haetty-proto` and `haetty-daemon` were type-checked for the Linux target from Windows (clippy, warnings as
  errors); nothing ran. The read of the socket's peer has not run anywhere.
- The window's other test files (`tailnet` and the rest) did not run on this change.
- A real daemon that hangs was not made. The tests use a listener that takes the connection, reads `Hello` and does
  not answer.
- The whole path in a window (the message box after 30 s, and the rollback at the start after it) was not run. It is
  person check 44.
- A bridge over a real ssh was not run with a daemon that does not answer; the tests call the bridge's function with
  a listener of their own.

## What stays as it is

- A silent daemon of the version before: the client finds the daemon by its endpoint and cannot tell from a
  connection that never answers whose version it is. So the new version's start fails and is counted, and the next
  start goes back, as it did before this change for any failed start. A possible later step, not made here: ask
  whether the process behind the connection is an older daemon (`daemon_older(pid)`) and not count that start.

- A version rolled back to shows this message only if it has this change. An older one waits without end as before.
- A start that hangs in another way than on the daemon's first answer still holds the rollback off for 120 s.
- A daemon that answers the greeting and then stops answering is not this case: every later request has its own limit.
