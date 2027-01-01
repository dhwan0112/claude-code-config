# A message reaches a claude inside tmux (2027-01-01)

On `windows/2027-01-01-deliver-rules`. The person chose on 2027-01-01, of three forms (give the text to the pane
through a tmux buffer; let a claude inside tmux wait as before; type through the tab and write the limit down), the
first, after a report that named the wider time gap to a permission question and that a call which runs into its time
limit is not sent again. Not merged: the merge is the person's.

## What was there

`alive.rs` kept a claude's process only when it was in the tab's process tree. A claude inside tmux is a child of the
tmux server, which left that tree, so its messages waited for ever (`process_unknown`).

## The form that was stopped before any code

Typing the message into the tab when tmux's client shows the claude's pane. Measured on tmux 3.6: the command prompt,
`display-menu` and `display-popup` cannot be told from the usual state, neither by `list-clients` nor by any of the
146 format variables. Typed through the client, the prompt takes the first line, a menu takes letters as its
shortcuts, and a popup with a shell ran the third line of a message while the pane got nothing.

## What changed

- `haetty-daemon` `tmux.rs` (new), `alive.rs`, `lib.rs`, `procs.rs`: see `docs/code/haetty-daemon.md`, the `tmux.rs`
  paragraphs. In short: at its start report a claude whose process is not in the tab's tree is taken as "inside tmux"
  when its environment has the tab's marker and well-formed `TMUX` and `TMUX_PANE`, its parents lead to that server
  and the socket is the user's; the watch then looks from the server; `deliver` gives such a claude its message by
  one call of the server's own executable, with the text on the child's standard input.
- `docs/CONNECT.md`: the reasons `pane_not_ready` and `tmux_failed` of `message_waits`, the fields `via`, `sure`,
  `end`, `answer` of `message_delivered`, the kind `tmux_buffer_unsure`. The wire types and the protocol number are
  unchanged; no file of a protected area is touched; no dependency is added.

## Measured on tmux 3.6 (Linux, a test server, argument array, emptied environment, text on standard input)

- The one call `load-buffer -b NAME - ; if-shell -F -t %N FORMAT THEN ELSE` with the words of `tmux::paste_words`:
  usual state exit code 0, answer `pasted`, the pane's program got `ESC[200~`, the text with its line feeds as they
  are, `ESC[201~` and a carriage return. Copy mode, `synchronize-panes` on, a dead pane: exit code 0, answer
  `busy`, nothing in the pane. A pane that does not exist: also exit code 0 and `busy`. No buffer was left in any of
  these, and other panes of the window got nothing.
- With the command prompt, a menu or a popup open, and in a pane that is not shown, the text reached the pane's
  program; the prompt, the menu and the popup got nothing. This was measured with the earlier form of three
  commands without `if-shell`, not with the one call; it is on the list for Linux below.
- 100 calls of 200 bytes: median 5.7 ms, ninetieth percentile 7.5 ms, longest 12.2 ms (load 2.6). An earlier form
  without `if-shell`, under load 16.75: median 17.7 ms, ninetieth percentile 29.7 ms, longest 74.1 ms.
- Standard input closed with nothing written: exit code 1, no answer, nothing in the pane (no Enter either), no
  buffer. The child killed while the text was being written: nothing in the pane, no buffer.
- Started through `/proc/<server pid>/exe`: the same answers.
- No format variable tells whether a pane asked for bracketed paste, so `-r` is always given: for a pane that asked,
  as Claude Code does, the bytes are those the tab gets today. A pane that did not ask was measured without `-r`
  only (line feeds became carriage returns, as in the tab today); with `-r` its line feeds stay, by tmux's manual.
- While 100 calls ran, the server's children were listed from `/proc` and no shell was among them (a child that
  lived very briefly could have been missed; no system-call trace was taken).

## Choices made

- **The words are fixed and nothing of a message is among them.** The buffer name is made of the daemon's pid and
  the message's id; the pane id is kept from the start report. Both are checked for their signs before every call.
- **The answer decides only after a clean end.** `pasted` with exit code 0 is the only sure delivery.
- **What cannot be known is not sent again.** The time limit, an end by a signal, and exit code 0 with an unknown
  answer count as delivered with `sure=no`: a second paste of the same message, and again at every hook, is worse
  than one that may be missing. Another exit code means a command failed, and tmux runs nothing after a command that
  failed: the message waits and is tried again.
- **The time limit stays at 200 ms** and the call runs inside the daemon's loop: the measured calls are far below
  it, and the loop already bears a health sample of about 77 ms.
- **One word for a pane that cannot take it** (`pane_not_ready`): a mode, synchronized panes, a dead pane and a pane
  that is gone answer alike, and the measured words are used unchanged.
- **An empty text is never sent**, and the two threads that serve the child's input and output are made before the
  child: an Enter without its text would send what the person was typing.
- **The server's own executable, not a search path.** Not started when the server's start time differs from the one
  kept, or when its file was removed from the disk while it runs (the link's target ends in ` (deleted)`).
- **A program's input into such a tab is judged as before this change** (`program_input_refused` does not count a
  claude inside tmux as known): the role checks are a protected area, and this change leaves their outcome alone.
- **The hook fence and the watch do hold for a claude kept inside tmux**, as for one in the tab: a late `Stop` of the
  claude before is not counted for the new one, and a claude that ended is forgotten. Both are on the safe side and
  are what "known" means for delivery; before this change neither held for these tabs.
- **A claude is kept only alone, in the tab and in its tmux, on every system.** All claudes of a tab report to the
  tab's one record and a hook does not say which of them sent it, so with two that live a message could go to one of
  them on the other's end of turn, also while the first shows a permission question. Found for two panes of a tmux in
  the review of this change's first commit, before it was pushed; the independent reading then showed the same for
  two claudes in a tab without tmux, on Windows too, and on `main` wherever two claudes share a tab. Asked on
  2027-01-01 whether to build, on this branch, a fix that stops message delivery in a tab with two or more living
  claudes on Linux, Windows and macOS, the person answered yes. The question as it was put, a session's name left
  out, and the answer: "214: 한 탭에 살아 있는 claude가 둘 이상이면 Linux·Windows·macOS 모두에서 그 탭의 메시지 전달을 멈추는 고침을, [...] tmux 가지
  위에 만들기 시작할까요? 권고는 예입니다." "예". Now every start report adds its process to a list (pid and start time), those that
  are surely gone are dropped, and the reporter is kept only when no other is left; else nothing is kept and the
  messages wait. What cannot be read counts as living; a start report without a pid makes the tab keep no claude
  again; the one that is left after the other ended is not kept again by itself, because the record may hold the
  other's state.
- **After the child ended by itself its answer is waited for up to the rest of the limit**, not 50 ms: the output is
  at its end then, and a `busy` read late would have counted as an unsure delivery of a message that never went in.

## Limits

- Measured on tmux 3.6 only. A version that prints its answer differently loses a message once, seen only as
  `sure=no` in the event log.
- The gap between the daemon's last look at the claude's state and the arrival of the bytes is the length of the call
  instead of a write into the tab. The Enter after a message would take the marked answer of a permission question
  that appeared in that gap. The gap was there before, bounded by how late a hook arrives; it is wider now by some
  milliseconds, at most by the limit.
- For the length of the call a tmux buffer holds the message's text; other clients of the same user could read it,
  as they can read the pane.
- `TMUX` and `TMUX_PANE` are believed as the reporting process has them.
- A tmux started outside the tab and only attached in it: the message waits as before. A tmux inside a tmux is
  followed to the inner server and the inner pane by reading of the code; not tried.
- If a second claude is started in a tab while the first still lives (in another pane of its tmux, after Ctrl+Z, or
  in a window of its own from the tab's shell), messages for that tab are not delivered and wait (`process_unknown`).
  After one of them ended, the other gets messages again only once it is started anew. The window does not show this:
  the reason is a `message_waits` line of `haetty events`, and "Message the worker" says "not now: claude is not
  running in that tab, or has not reported to haetty yet".
- A claude that another claude starts does not count as a second one: it inherits `HAETTY_PROXIED=1`, so it sends no
  start report and no hooks, and the first goes on getting messages.
- A tab that once got a start report without a process id keeps no claude again, until it is closed.
- Only claudes whose start report arrived are counted. The report is best effort (the proxy gives up after 50 ms and
  says nothing), so a claude whose report was lost is not counted while its hooks still reach the tab's record; a
  second claude is then kept as if alone. Telling whose hook it is belongs to the hook path, a protected area, and
  was not touched.
- macOS: a `claude` inside a tmux gets no message, also in a tmux that was started in the tab: `tmux.rs` is for Linux.
  The rest of this branch works there since "The macOS part" (the last section).
- Linux and macOS: a claude whose starter has ended is not below the tab's program any more, so its messages wait
  (`process_unknown`).
- Windows: the process that is watched is haetty's proxy in front of the real claude. When only the proxy is ended by
  force, the claude counts as ended while it still lives.
- A claude in another terminal program inside the pane (an editor's terminal) was kept at this point, and the text
  went to that program. Since the rule of the tab's terminal (further down) it is not kept: its terminal is not the
  one of the pane's first process, and the tab's messages wait with `other_terminal`.
- `tmux::run` is named "Linux only" in the list `not_hidden` of `haetty-gui` `hosts.rs` (programs that may start
  without the no-console flag): on Windows only the unit tests reach it. A later way to a pane on Windows makes that
  line false.
- An unsure delivery (`sure=no`) that did not go in leaves the tab marked as delivering: its later messages wait
  until a turn of that claude starts.
- A message also reaches a claude whose pane or window is not shown, and one whose tmux is detached.
- A message sent to an idle claude whose pane is in copy mode does not go in the moment you leave copy mode: it goes
  at that claude's next hook or when another message comes, as every waiting message is tried again. No timer was
  added.
- The daemon's loop stands still for the call: about 250 ms at most for the paste (the 200 ms limit and 50 ms for an
  answer read after it) and as much for the one `delete-buffer` that follows only a failed or an unsure call, about
  500 ms together; the start of the child and taking the end of one that was killed come on top and have no limit.
  After a failed call (`tmux_failed`) the message is tried again at every hook and every status line of that claude,
  each try for up to that long.
- A program's paste or write into the tab (not a message) still goes through the tab to whatever tmux shows.

## Not read, not shown

- The default terminal engine's paste encoder is a library's (`libghostty_vt::paste::encode`); its source was not
  read. The bytes a tab gets today were read from the other engine's code (`haetty-core` `encode.rs`) and seen in the
  tmux probes.
- Whether Claude Code takes the bracketed text from tmux exactly as from the tab was not checked with a real claude.
- On Windows nothing of the tmux path can run: the build, the linter for the Linux target and the unit tests of the
  plain functions ran there. The Linux tests and the check on a real tmux are named below.

## Runs

On Windows, 2027-01-01, on a desktop that is not shown, on the tree of this change's last commit (`main` merged in,
the rule for every claude of a tab included):

| what | result |
|---|---|
| `cargo fmt --all -- --check` | exit code 0 |
| `cargo clippy -p haetty-daemon --all-targets -- -D warnings` (Windows target) | exit code 0 |
| `cargo clippy --target x86_64-unknown-linux-gnu -p haetty-proto -p haetty-cc -p haetty-daemon --no-default-features --lib --tests -- -D warnings` | exit code 0: the Linux-only code and its test compile |
| `cargo test -p haetty-daemon --lib -- tmux:: alive:: procs:: handover::` | 45 passed, 0 failed |
| `cargo test --workspace --lib --bins --no-fail-fast` | 2383 passed, 0 failed, 22 ignored |
| `cargo test -p haetty-daemon --test '*' --no-fail-fast` | 91 passed, 0 failed (ten files; `deliver_check.rs` 14) |
| `cargo test -p haetty-gui --test messages --no-fail-fast` | 4 passed, 0 failed |
| the eleven static checkers | ten exit code 0; `check-e2e-counters.ps1` as before this change (5 lines about `tab-ctrl-c.ps1`) |

Earlier trees of this change: the two commits before the merge, 2264 unit tests passed and 0 failed, daemon test
files 88 and 0. The merged tree failed one unit test at first (2379 passed, 1 failed): `main`'s test that reads every
place where a program is started met this branch's `tmux::run`; with the one line in its list (see the merge commit)
2380 passed and 0 failed. The first commit's run of the daemon's test files left one `OpenConsole.exe` of a test
behind (stopped by its PID); the later runs left none.

The unit tests of `tmux.rs` that run on Windows: the reading of `TMUX` and `TMUX_PANE` (two good forms, nineteen
refused ones); the built words against the measured array, letter for letter; the table of answers; the text check
and that every text `delivery_text` makes passes it; a stand-in child that answers what it got on its input, one that
ends with code 3, an answer longer than the limit, a program that does not exist, and a child that never reads 4 MiB
and is ended at a limit of 0.3 s. Of `alive.rs`: the table of "kept only alone", a start report without a pid, the
table of what is kept, and the "surely gone" reading of the test's own process with its start time and of a real
child (runs, ended and still held, nothing at its pid). One test is Linux only and did not run here: the "inside
tmux" decision with children of the test (marker, server above the process, socket) with the server's executable
link.

`deliver_check.rs` has a test with two stand-in claudes that live in one tab, one behind the other: the message
waits (`process_unknown`), it still waits after one of them ended, and a third that starts alone gets it after its
first finished turn. Run once with the rule for a claude in the tab switched off in the work copy, it failed at its
first check (the message was delivered); the file was put back and is the committed one.

Not run here: every test on Linux, and a real tmux. To do on Linux: `cargo test -p haetty-daemon --lib -- tmux::`; on
tmux 3.6 a message to a claude in a pane (`message_delivered` with `via=tmux`), in copy mode and with
`synchronize-panes` (`message_waits`, `pane_not_ready`, nothing in the pane), with the prompt, a menu and a popup
open (the text goes into the pane), two claudes in two panes (`process_unknown`, nothing in either pane; also with a
permission question open in one of them), a tmux inside a tmux, a server that was stopped and runs on, the claude
stopped with Ctrl+Z (`not_running`), the server killed, a tmux only attached in the tab (`process_unknown`), and the
tmux file removed while its server runs (`tmux_failed`).

## After the reading of the pushed branch: a claude on another terminal

The reading of this branch looked at a claude started from a tab into a terminal of its own: a window of its own on
Windows, a terminal emulator started from the tab's shell on Linux, and inside tmux a terminal emulator started from
a pane, which carries the pane's `TMUX_PANE`. Such a claude is a process of the tab and reports to the tab's record,
but it does not read the tab's terminal, so the tab's messages are not for it.

What changed: a reporter is kept only when it reads the tab's terminal (`procs::on_terminal_of`), or for a claude
inside tmux the terminal of its pane's first process (`procs::on_terminal_below`). One that does not is not kept,
counts as another reporter of the tab (its hooks reach the tab's record), and the tab's messages wait with the new
reason `other_terminal`.

Choices made:

- Linux compares controlling terminals (`tty_nr` of `/proc/<pid>/stat`): the claude's with the one of the tab's
  program; inside tmux with the one of the pane's first process below the server, because a tmux server has no
  terminal of its own. What cannot be read is not the tab's terminal. A program without a
  controlling terminal is not counted as reading the tab's terminal (rows in the table test; not run on Linux).
- Windows cannot ask which console a process is attached to without attaching to it. Measured on this PC with two
  children that had no window (`CreateNoWindow`): a process that got a console of its own has a `conhost.exe` as its
  child; one that shares its parent's console has none. So the rule walks from the reporter up to the tab's program
  and says "not the tab's" when a process on the way, the tab's program left out, has a console host as a child. The
  tab's own console host is a child of the daemon and is never on that way.
- A pid that was given again must not stop an ordinary tab: a console host counts only when it is not older than the
  process it hangs below, and a parent is followed only when it is not younger than its child. A parent that is not
  in the list, or whose start time cannot be read, ends the walk as "not the tab's".
- A second way was seen and not taken: a helper that attaches to the tab's console and lists the processes on it. It
  tells every case apart, but it starts a process at every start report, and for as long as it is attached the tab's
  Ctrl+C reaches it too.
- The reason is a new value of `why` in a `message_waits` line, as `pane_not_ready` was: a word in the event log, no
  change of the protocol.

Limits:

- A claude inside a program of the tab that makes a terminal of its own (`script`, `expect`, an editor's terminal)
  waits now, where before the text was typed into the tab and reached it through that program. This was accepted for
  now as the side that delivers less; it is put to the person with the merge.
- Windows, not measured: a visible window of its own where Windows Terminal is the default terminal. A new console
  window was not opened for a measurement, because on this PC that is what may put a window over the person's work.
  If the first console host hands the console over and ends, the rule misses that claude and it is taken for one in
  the tab, as before this change. The person's check (j) looks at it once.
- Windows: a claude whose parent ended before the report (a launcher that did not wait) is not kept.
- Inside tmux, a claude that is the pane's own first process is compared with itself and is always the pane's.

Runs for this part, on Windows (one PC, a desktop of its own, no window): fmt and clippy of the daemon for Windows
and for the Linux target with exit code 0; `cargo test -p haetty-daemon --lib -- tmux:: alive:: procs:: handover::`
48 passed, 0 failed; `deliver_check.rs` 15 passed, 0 failed. The two new tests of that file can fail: with the rule
made to answer yes always, the other-terminal test failed and the through-a-shell test passed; with the rule made to
answer no always, both failed; with the file put back, both passed. Not run: anything on Linux (the `tty_nr` rule as
code, and the `setsid` stand-in, have run nowhere yet; the table of the rule runs on every system), a real tmux,
macOS.

## After the reading of the pushed branch: a claude that prints one answer

By reading, not tried with a real claude: `claude -p` and `--print` were never given haetty's settings (the proxy
passes them on as they are), so they send no start report and no hook. But the proxy compares whole words, and Claude
Code's option reader takes short options written together: a run with continue and print written as one word got the
settings and reported like a claude that stays, though it ends right after its one turn. Such a run is not a claude
to keep for messages.

What changed here (the proxy's own decision is the next commit, a protected file): `haetty_cc::launch::print` reads
the words before `--` and answers yes, maybe or no; `alive.rs` reads the reporter's own words and keeps no claude
for yes or maybe (`print_mode`), while the reporter stays on the tab's list.

Choices made:

- One function for both users, beside the option table it reads (`launch.rs`), so the proxy and the daemon cannot
  come apart.
- Three answers, because the two users pay differently for a wrong yes. The proxy takes only a sure yes (all letters
  are `p` or known to take no value): a wrong yes there switches haetty's observing off. The daemon also takes maybe:
  a wrong maybe there makes messages wait.
- The daemon reads the process's own words and not the ones in the start report: the report's words are stored after
  the place that decides (in a protected file), and the report leaves out a group whose value looks like a secret.
- Words that cannot be read keep the claude as before. Refusing then would stop every ordinary tab on a system where
  the words of a process cannot be read.
- The integration test needs `-cp` among the stand-in's words, and the stand-in is the test program itself: the word
  is given as the value of the harness's `--skip`, which skips tests whose name holds `-cp` (there is none).

Runs for this part, on Windows (one PC, a desktop of its own, no window): fmt and clippy of the daemon and of
`haetty-cc` for Windows and for the Linux target with exit code 0; `cargo test -p haetty-daemon --lib -- tmux::
alive:: procs:: handover::` 49 passed, 0 failed; `cargo test -p haetty-cc --lib -- launch:: proxy::` 13 passed, 0
failed; `deliver_check.rs` 16 passed, 0 failed. The new test of that file can fail: with the print rule switched off
it failed, with the file put back it passed. Not run: anything on Linux, a real `claude -cp`.

## After the reading of the pushed branch: the proxy tells a print run written together (protected area)

`crates/haetty-cc/src/proxy.rs` is a protected file. The question as it was put to the person, a session's name left
out, and the answer (typed in the coordinator's window, 2027-01-01): "217: 보호 파일 `haetty-cc/src/proxy.rs`의 print
모드 판정이 붙여 쓴 짧은 옵션(`-cp` 등)도 알아보도록, [...] tmux 가지에 승인 커밋 하나로 고쳐도 될까요? 권고는 예입니다."
"승인".

What changed: `decide` also passes the arguments on unchanged when `launch::print` says a sure yes for a word
(`-cp`, `-pc`): such a claude gets no settings from haetty, sends no start report and no hook, exactly as
`claude -p` always did. A group with a letter the table does not know is left as it was. Nothing else in the file
changed, and no expectation of an existing test. The window's own reading of a foreground `claude` (`fgproc.rs`)
calls `decide` and so names such a run by its word, as it names `-p`.

Not tried: a real `claude -cp`. That Claude Code reads short options written together is taken from how its option
reader is known to work, not from a run.

The cost of the unsure ones stays with the daemon's rule of the part before: a word that is one dash and only letters
with a `p` among them, and not a sure print run, reads as maybe there, also when it is the value of another option
(`--append-system-prompt -please`). The proxy leaves such a claude as it was, and the daemon makes that tab's
messages wait with `print_mode`.

Runs on the tree with all four parts after the reading, on Windows (one PC, a desktop of its own, no window, no
program left): fmt and clippy of the daemon and of `haetty-cc` for Windows and for the Linux target with exit code 0;
`cargo test -p haetty-cc --lib -- launch:: proxy::` 14 passed, 0 failed; `cargo test --workspace --lib --bins
--no-fail-fast` 2389 passed, 0 failed, 22 ignored; `cargo test -p haetty-daemon --test '*' --no-fail-fast` 94 passed,
0 failed (`deliver_check.rs` 16); `cargo test -p haetty-gui --test messages --no-fail-fast` 4 passed, 0 failed. Not
run: anything on Linux, a real tmux, macOS, a real claude.

## After the second reading: a claude whose starter has ended (Windows)

The second reading of the branch found a fault of the rule of the tab's terminal, on Windows only. A claude started
in a tab through a program that has already ended when the claude reports was judged to be on another terminal: the
rule walks from the claude up to the tab's program, and the way was cut. Git Bash does this: an MSYS shell that
starts an MSYS program leaves it with a parent that is gone, so a claude started from a script, or from a second bash
started in the tab's bash, was not kept. Its messages waited for as long as it lived. Nothing was lost and nothing
was typed in a wrong place, and a claude typed directly into the tab's Git Bash was never affected.

What changed (`same_console` in `procs.rs`): when the way up is cut (the parent is not in the process list, the
parent's start is later than the child's, or it cannot be read), the claude counts as on the tab's console if it is
one of the programs of the tab's job object and no program of that job is a console host (`conhost.exe`,
`OpenConsole.exe`). If the job holds any console host, or the job cannot be listed, it is not the tab's: the side
that delivers less.

Why this tells the cases apart, measured on one Windows 11 PC, on a desktop of its own, without a window: a program
whose starter ended is still in the tab's job; the console host of a program that got a console of its own (started
with `CreateNoWindow`) is a program of the tab's job; the tab's own console host is a child of the daemon and is not
in the job.

How it was measured: two tests in `deliver_check.rs`. A stand-in claude started through a PowerShell that ends first
gets its message. The same stand-in, while another program of the tab has a console of its own, gets none, and the
event log shows `other_terminal` once. With the rule as it was before, the first test failed; with a rule that does
not look for console hosts, the second failed; with the file put back, both passed. A table test covers the rule on
every system.

Limits:

- While any program of the tab has a console of its own, a claude whose starter ended waits: it cannot be told from
  one on that other console.
- Not measured: Git Bash itself (the stand-in's starter was PowerShell), a visible console window, Windows Terminal
  as the default terminal. The person's check (l) looks at Git Bash once.
- Linux is unchanged: it compares controlling terminals and does not walk parents.

Runs for this part and the smaller things below, on Windows (one PC, a desktop of its own, no window, no program
left): fmt and clippy of the daemon and of `haetty-cc` for Windows and for the Linux target with exit code 0; `cargo
test -p haetty-daemon --lib -- tmux:: alive:: procs:: handover::` 49 passed, 0 failed; `cargo test -p haetty-cc --lib
-- launch:: proxy::` 14 passed, 0 failed; `deliver_check.rs` 18 passed, 0 failed. Not run: anything on Linux.

The rule of this section (a program of the tab's job, and no console host in that job) was replaced before the branch
went further: see "After the third reading" at the end.

## After the second reading: smaller things

- `launch::print` leaves out the word after an option that always takes one value: `--append-system-prompt -please`
  no longer reads as maybe, so an ordinary claude with such a value is kept and gets its messages. Only the daemon's
  rule sees this; the proxy's `decide` asks about one word at a time and is unchanged.
- Not changed, known: when a sure print word stands as the value of another option (`--append-system-prompt -cp`),
  the proxy's `decide` takes the run for a print run, as it always took `--model -p`. Reading the words by their
  place in `decide` is outside what item 217 allowed.
- Not changed, known, from reading: when the tab's own program is an editor, Windows keeps a claude in that editor's
  terminal as before, because the rule leaves the tab's own program out when it looks for a console host on the way;
  Linux does not keep it (its terminal is not the tab's).

## After the third reading: the console of a claude whose starter has ended is asked directly (Windows)

The third reading found a doubt in the rule for a cut way up. Where Windows Terminal is the default terminal, a
program that gets a window of its own may have its first console host hand the console over to Windows Terminal and
end; then no console host of that program is in the tab's job. For a claude started so by a starter that ends at once
(a cut way up, a program of the tab's job) the programs of the job then say nothing about its console, and the rule
concluded from them. This was found by reading; it was not measured, because it needs a visible window of Windows
Terminal.

What changed (`same_console` and `console_of` in `procs.rs`): for a cut way up the rule no longer concludes anything
from the programs of the job. It asks Windows for the console host of the claude and of the tab's program
(`NtQueryInformationProcess`, information class 49, `ProcessConsoleHostProcess`: the id of the console host with a
bit that says the process has a console) and takes the claude for the tab's only when both values can be read, both
carry that bit, and they are the same; it must still be a program of the tab's job. The tab's console host lives as
long as the tab, so another console's host cannot have its id. When in doubt the claude is not kept and its messages
wait.

What was measured, on one Windows 11 PC, without a window. By a script outside the repository: a child on its
starter's console is told the same value as its starter; a child started with a console of its own (`CreateNoWindow`)
is told another value, the id of the `conhost.exe` below it; a program without a console is told a value without the
bit; a starter that made a console and has ended can still be opened by its id while that console lives, so the rule
for a whole way reaches it and sees its console host. A cut way on another console therefore needs a program between
that has ended.

By `deliver_check.rs`, with a stand-in claude in a tab of the daemon: started through a PowerShell that ends first,
it gets its message; the same while another program of the tab has a console of its own, it gets its message too (the
rule before made it wait); on a console of its own, with the program between it and that console's starter ended, it
gets none, and the event log shows `other_terminal` once. With a rule that takes no claude with a cut way, the first
two tests failed; with a rule that takes every claude of the job with a cut way, the third failed; with the file put
back, all three passed. The third test was built three times: as long as the ended starter was the console's own, the
rule for a whole way refused the claude first and the test passed whatever the new rule said.

Limits:

- `ProcessConsoleHostProcess` is in the headers of the Windows driver kit, not in the documentation of the Windows
  API. On a Windows that answers differently (no value, or no console bit) a claude whose starter has ended waits, as
  before this branch's second reading; nothing is typed in a wrong place.
- Not measured: a visible window of Windows Terminal that took a console over (the person's check (j)), and Git Bash
  itself (the stand-in's starter was PowerShell; the person's check (l)).
- A whole way up to the tab's program still decides as before, without this question.
- The list of a job's programs holds at most 1024 ids. The rule now only asks whether the claude is in it, so a list
  that is cut can only make a claude wait.

Runs for this part, on Windows (one PC, a desktop of its own, no window, no program left): fmt and clippy of the
daemon and of `haetty-cc` for Windows and for the Linux target with exit code 0; `cargo test -p haetty-daemon --lib
-- tmux:: alive:: procs:: handover::` 50 passed, 0 failed; `cargo test -p haetty-cc --lib -- launch:: proxy::` 14
passed, 0 failed; `deliver_check.rs` 19 passed, 0 failed. Not run: anything on Linux.

## After the fourth reading: a whole way asks the same question (Windows)

The fourth reading found the same doubt on a whole way. Where Windows Terminal is the default terminal and a claude
is started into a window of its own from a shell of the tab that stays, no console host may hang below it once the
first one has handed the console over; the way up to the tab's program is whole, and the rule for a whole way did not
ask which console the claude reads. It would have been taken for a claude of the tab. Found by reading, not measured
(it needs a visible window of Windows Terminal).

What changed (`same_console`): when the way reaches the tab's program, the two values of the section before are read
too. When both can be read and differ, the claude is not the tab's and its messages wait. When one cannot be read,
the way decides alone, as before.

How it was measured, on one Windows 11 PC, without a window: the test of a claude on another terminal than the tab's
(a child with a console of its own, its shell alive) is the case. With the rule made blind for console hosts below a
process, as if the host had gone, that test still passed: the new question refused the claude. With that and the new
question taken out, it failed. With the file put back, it passed. The other tests of `deliver_check.rs` (a claude
typed into the tab, one started through another shell, one whose starter ended) passed unchanged: their values are
the same as the tab's. tmux is not a case on Windows, and Linux does not use this rule.

Limits:

- A Windows that told every program the same value with the console bit would make the question empty: every claude
  of the job with a cut way would be kept, and a whole way would decide alone. Not seen; on the one PC the values
  differed by console.
- Still not measured: a visible window of Windows Terminal, and Git Bash itself.
- From reading, not measured: the line above about a tab whose own program is an editor changes with this. When that
  program has a console and makes a terminal inside itself, a claude in that terminal is told another console than
  the tab's program and is no longer kept; when the tab's program has no console, its value cannot be read and the
  claude is kept as before.
- The person's checks and the CHANGELOG name these cases and what is right in them; they do not spell out the steps.

Runs for this part, on Windows (one PC, a desktop of its own, no window, no program left): fmt and clippy of the
daemon and of `haetty-cc` for Windows and for the Linux target with exit code 0; `cargo test -p haetty-daemon --lib
-- tmux:: alive:: procs:: handover::` 50 passed, 0 failed; `cargo test -p haetty-cc --lib -- launch:: proxy::` 14
passed, 0 failed; `deliver_check.rs` 19 passed, 0 failed. Not run: anything on Linux.

## After the fifth reading: a claude that Windows says has no console (Windows)

The fifth reading found one thing left open. The question of the two sections before had two answers, a console or
nothing, and "nothing" stood both for a value that could not be read and for a value that says the process has no
console. A claude without a console does not read the tab's terminal.

What changed (`same_console`, `a_console` and `console_of` in `procs.rs`): the question has three answers. A value
with the console bit and a host names a console; a value without the bit says the process has no console; a call that
fails, or a value with the bit and without a host, is not read. A claude that is read as having no console, while the
tab's program is read with one, is not the tab's, on a whole way and on a cut way, and its messages wait. What is not
read decides as before: on a whole way the way decides alone, on a cut way the claude is not kept.

Choices made:

- Nothing is concluded when the tab's program itself is read as having no console. The daemon starts a tab's program
  on a console, so such a reading says that the values of that Windows cannot be trusted; the way then decides alone,
  as before. A Windows that told no program a console bit would otherwise stop every tab.
- A value with the console bit and without a host (1 or 3) stays "not read": the reading named only values without
  the bit.

How it was checked: by the table of the rule only, which runs on every system. It got rows for a whole way and for a
cut way with a claude read as having no console, and rows for a tab's program read so. With the new answer taken out,
the table test failed; with the file put back, it passed. No stand-in without a console ran in a tab: that is not
measured.

Limits:

- The line of the section before about a tab whose own program has no console holds in other words: that program is
  now read as having no console, nothing is concluded, and a claude in it is kept as before.
- With this part the documents were gone through once more, as the last limit of the section before says: the
  person's checks (b), (e), (i) and (k) of item 50, two entries of the CHANGELOG and three paragraphs of this record
  name a case and what is right in it, and three failure texts of `deliver_check.rs` name what is expected.

Runs for this part, on Windows (one PC, a desktop of its own, no window, no program left): fmt and clippy of the
daemon and of `haetty-cc` for Windows and for the Linux target with exit code 0; `cargo test -p haetty-daemon --lib
-- tmux:: alive:: procs:: handover::` 50 passed, 0 failed; `cargo test -p haetty-cc --lib -- launch:: proxy::` 14
passed, 0 failed; `cargo test -p haetty-daemon --test '*' --no-fail-fast` 97 passed, 0 failed; `cargo test -p
haetty-gui --test messages --no-fail-fast` 4 passed, 0 failed. A whole run of `deliver_check.rs` counts 20: the 19
tests of the parts before and the stand-in's own entry, which the filtered runs leave out. Not run: anything on
Linux, a real tmux, macOS, a real claude.

## Merge of main 55309a0c (the sixteenth batch and macOS)

Five files had conflicts, each settled by keeping both sides: the daemon's wait (`lib.rs`: main's deadline of a
`haetty sudo` request and this branch's watch of claudes), the two callbacks of a client (`client.rs`), the tests of
`procs.rs`, the CHANGELOG and the code page of `haetty-proto`.

One thing was not a conflict and would not have compiled: main has a process reader for macOS now, a module of its
own, and the four functions this branch calls are not in it (`surely_gone`, `on_terminal`, `set_aside`, `in_tree`).
They were added there with the answers a system without a reader gives: nothing is surely gone, nothing is on the
tab's terminal. So macOS does what "Limits" above says, and its messages wait. Main's reader could answer all four; that
needs a Mac to build and run it, and a start report with the process's id there.

Not compiled and not run: macOS. The tests of `deliver_check.rs` that expect a message to arrive have no answer for
macOS yet.

## The macOS part

Branch `haetty/macos-deliver-rules`, on `ecd405bb`. The four functions and the peer's process id have real answers on
macOS now, so "Merge of main" above describes the state before it.

- The peer: `LOCAL_PEERPID` on the connection. The kernel gives it only while the other end is connected (`ENOTCONN`
  after it ended); the daemon reads it before it answers the greeting, which the other end waits for.
- A process: `proc_pidinfo` through `haetty_pty::macproc::info`, which now also tells the process group, the group in
  front of the terminal, the controlling terminal and whether the process is stopped. No new dependency.
- No controlling terminal is `0xffffffff` there and handed on as 0, so the rule and its table are the ones of Linux.
- `surely_gone`: only when the kernel says there is no such process (one not waited for yet included) or the start
  time differs. Another user's process cannot be read and counts as not known.
- `set_aside` came in the same commit as the process id: without it a stopped claude would count as one in front.

Measured on macOS 15, x86_64, with the stand-in claude of `deliver_check.rs`. Before this part 4 of its 18 tests
passed, with it 17. The one left expected a claude whose starter has ended to get its message, which is the rule of
Windows alone: on Linux and macOS such a claude is not in the list of the tab's processes and its messages wait. That
test is for Windows now, and one for Linux and macOS says that they wait. Not run: Linux, a real claude, arm64.

## Merge of main d2006c44 (the 0.14.0 candidate)

One conflict, in the CHANGELOG: this branch's section stands above the one of 0.14.0, which does not hold it. From
reading, not from a run: at `ecd405bb` the test of a claude whose starter has ended would have failed on Linux, as it
did on macOS; `ea75875c` settles it for both. Still not run: Linux, a real tmux, a real claude.
