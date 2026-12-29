# 2026-12-27: seamless update, stage 1 (a hand-over inside one process, test-only prototype)

Branch `windows/2026-12-27-handover-s1`, from `main` `efac9f67`. Written on the Windows PC. Design: design/07 §9.5
(new) and the corrections to §9.2 and §9.4. Code notes: `docs/code/haetty-daemon.md`, `handover.rs`.

North star: point 3 (optimised for Claude Code, many jobs at once): an update that does not end the running
sessions. This stage builds no product feature; it is a prototype that says what such an update needs.

Where it runs: only inside the unit tests of the daemon crate. That is narrower than what the person approved for
the stage ("dev instance only"): no haetty instance, dev or stable, contains or runs any of it.

## The person's words

- Item 29: "끊김 없는 업데이트는 1단계 시제품까지, 후보 검사 뒤 새 가지에서 합니다. design/07도 맞춥니다. 2단계는
  따로 올려 주세요."
- Item 30: "haetty-cc/src/state.rs의 내보내기·들이기 함수와 시험 전용 통로를 넣습니다. state.rs 변경은 보호 영역
  단독 커밋으로 하고 roles.rs는 건드리지 않습니다. 이 커밋은 main 병합 전에 제가 바뀐 부분을 직접 보겠습니다."
- The condition the prototype is held to: even if it fails midway, the session stays in exactly one of the two
  daemons.

## What was built

- `crates/haetty-daemon/src/handover.rs` (new; first line `#![cfg(test)]`): a re-pointable event sink for test
  builds (`Route`), a door registry (a test's way into a daemon's event loop), the hand-over steps, injected faults,
  fourteen unit tests (fifteen since `67d0b48b`).
- `crates/haetty-daemon/src/lib.rs`: sixteen inserted lines, eight one-line items each under its own
  `#[cfg(test)]`. No existing line changed.
- Documents: design/07 (§9 note, §9.2, §9.4 item 2, new §9.5), the index lines in `docs/DESIGN.md`,
  `docs/code/haetty-daemon.md`, two lines in `docs/pitfalls.md`. The question for the person about stage 2 (what
  it must decide first) is not in `docs/waiting-for-person.md` on this branch: waiting items are numbered at the
  merge, and its text is kept for the merge by the Windows coordinating session.

Not touched: `roles.rs`, `wire.rs`, `state.rs` and every other path of `tools/protected-paths`; `haetty-core`,
`haetty-pty`, `haetty-proto`, `haetty-gui`. No new dependency.

No token a shipped build compiles changed. The sixteen inserted lines do move the line numbers of everything below
them in `lib.rs`, in every build, shipped ones included: a panic location or a log record's line number from that
file reads up to sixteen higher, so the binary is not byte-equal to the one before, though it runs the same code.

## What the prototype is, and is not

Two daemons started with `haetty_daemon::spawn` in one test process. One running session moves from the giver to
the receiver: the value that owns it (`Sess`) changes tables. The program, the PTY, the engine thread and the screen
are not touched.

The order: check, park the session's event route, a barrier through the giver's own queue, detach into a parcel,
offer, the receiver takes the value out and enters it in its table, the giver forgets.

It is not a hand-over between processes. No handle or descriptor is passed, no endpoint changes hands, no engine
state is saved, no window reconnects. "Never in two daemons" holds because one value moves, which is not true of
duplicated handles. The faults of the tests are early returns injected into the code, and one injected panic, in
one process; they are not crashes of a daemon.

## Where the session is after each fault

One row per fault. "Word" is `Outcome::word`, which the tests assert on the outcome the giver reports. The code
also writes it into the giver's `session_handed_over` line (no line for `kept`); no test reads that log line.

| Fault | What it stands for | Where the session is afterwards | Word | Test |
|---|---|---|---|---|
| none | a clean hand-over | the receiver | `moved` | `each_early_exit_before_the_take_says_kept_and_a_clean_move_after_them_says_moved` (last step) |
| `AfterPark` | the giver gives up at the barrier | the giver | `kept` | the same test |
| `AfterDetach` | the giver gives up with the value in the parcel | the giver | `kept` | the same test |
| `ReceiverRefuses` | the receiver says no before it touches the parcel | the giver | `kept` | the same test |
| `ReceiverSilent` | the receiver drops the offer unanswered; the giver sees the reply channel close (a hang-up, not a timeout) | the giver | `kept` | the same test |
| a shut door | the offer cannot be sent | the giver | `kept` | the same test |
| `ReceiverLate` | the receiver is held before its take; the giver's wait is ended; the receiver is then released and finds the parcel empty | the giver | `kept` | the same test |
| `ReceiverPanics` | the receiver fails after its take and before its insert | the giver (the guard puts the value back; the receiver's daemon has ended in the panic) | `kept` | `a_receiver_that_fails_after_the_take_gives_the_session_back_and_the_giver_says_kept` |
| `ReplyLost` | the receiver adopts and drops its reply | the receiver | `lost or unknown` | `a_lost_reply_leaves_the_session_with_the_receiver_and_the_giver_says_lost_or_unknown` |
| `ReplyLate` | the receiver adopts and holds its reply; the giver's wait is ended | the receiver | `taken, not confirmed` | `a_late_reply_leaves_the_session_with_the_receiver_and_the_giver_says_taken_not_confirmed` |
| `ReceiverLate`, released while the giver still waits | a slow receiver; the program ends meanwhile | the receiver, which records the exit that waited in the parked route | `moved` | `an_exit_that_happens_while_the_route_is_parked_reaches_the_receiver` |
| an id the giver does not have | | nowhere (there is no such session) | `no such session` | `what_stage_one_does_not_move_is_refused_and_stays` |
| a refused session | section "Refusals" | the giver | `kept` | section "Refusals" |

`lost or unknown` is reached by one injected fault, `ReplyLost`, and there the session is with the receiver. The
same words are what the giver would say when a receiver fails after it has entered the session in its table; that
is not injected (see residual 2).

Outside the table: the giver itself failing while the value is in the parcel. In one process the parcel then ends
with its last holder: the receiver if it still holds the offer, which adopts as usual, and nobody otherwise, in
which case the session ends with the giver as every session of a failing daemon does. Between processes this is
the case stage 2 must design for.

Three branches of the code that no test reaches and no path leads to: the two `Kept(NoSession)` returns in `give`
after its own check has passed (the route or the session missing from the giver's tables in the same step that
just found the session), and `lost or unknown` after a receiver's `Refused` or `Gone` with an empty parcel (a
receiver refuses before it touches the parcel, and says `Gone` only when the giver has already taken the value
back and no longer listens).

The watcher of the three tests that move a session with a client looking on asks through the two daemons' own
event loops, and in the stretch it would most like to see, both loops stand still. It shows what a client can
see of the two daemons before, between and after the steps, not the inside of a step.

## The receiver's take, and why a failure there keeps the session

The first text took the value out of the parcel in a statement of its own and inserted it into the receiver's table
next; a failure between the two would have unwound with the value on the receiver's stack and ended the session in
neither daemon. That was the one exception to the person's condition, and it is closed:

- The receiver locks the parcel, takes the value into a guard (`Taken`), and moves it out of the guard only in the
  statement before `sessions.insert`. The guard's `Drop` writes a value it still holds back into the parcel, through
  the lock it borrows (no second lock, nothing in it can fail).
- The parcel's lock is held from the take until the insert has returned. Without that the giver, whose wait ends
  in that stretch, would read the parcel as empty, say `taken, not confirmed` and forget the session, and a
  receiver failing a moment later would put the value back into a parcel nobody looks at again. With it the giver
  waits at the lock and then sees either a full parcel (it takes the session back: `kept`) or an empty one, which
  now means the receiver has entered the session. This part holds by construction and is not measured: the test
  with the injected panic passes with or without the lock held across the stretch, and a test that told the two
  apart would have to be defined by timing.
- A panic under the lock poisons it; both sides take every lock through `locked`, which recovers a poisoned mutex,
  so the giver reads the parcel all the same. The test with the injected panic runs exactly this path.
- Between leaving the guard and the return of the insert there is the move of the value and `HashMap::insert` with
  room reserved beforehand and the key made beforehand: no call that can unwind. A failed allocation aborts the
  process, both daemons with it, which one process cannot model.

## Named residuals (inside stage 1's own scope)

1. **A question that arrives during or after the switch is lost, and input is then not held.** A
   `PermissionRequest` reported to the giver after it forgot the session is dropped (`claude_report`: a report for
   an id the daemon does not have changes nothing), and the receiver, which never heard of the question, does not
   hold program input. Stage 1 does not forward reports from the giver to the receiver. The last step of
   `a_question_keeps_waiting_through_the_move_and_only_the_person_answers_it` shows it for a report that arrives
   after the move; one that arrives during the move is reasoned, not tested. First on the stage 2 list.
2. **A receiver that fails after it has entered the session takes the session with it.** From the insert on the
   session is the receiver's; a daemon that fails ends its sessions, today as then. The giver gets no confirmation
   and says `lost or unknown` (or `taken, not confirmed` when its wait had ended first). What a person does then:
   ask the receiver for its sessions; if it lists the session nothing is to be done; if the receiver is gone, the
   program was ended and is started again (a Claude Code conversation is resumed). Not injected as a fault: it is
   the failure of an owner, not of the hand-over's bookkeeping.
3. **The tests run a forwarder the product does not run.** `Route` exists in test builds only; the product's
   forwarder holds a bare sender. What the tests show about events across a hand-over they show about `Route`.
4. **The whole giver stands still while it waits.** Between the detach and the outcome the giver's event loop
   handles nothing, for any of its sessions or clients. In the tests that is milliseconds, or as long as a held
   receiver is held.
5. **Where a moved program's hooks would dial: not exercised, and not safe to exercise as the tests stand.** A
   hook is a short process that dials `Endpoint::default_for_user()`: the `HAETTY_SOCKET` of its environment if
   there is one, else the default endpoint of its instance. `launch` gives a session only `HAETTY_SESSION_ID` and
   `HAETTY_INSTANCE`; the rest of the environment is the daemon's own. In the product that is the daemon's
   endpoint before and after a move, so every report after a move reaches the giver and is dropped, the turn's end
   included, and the receiver goes on holding program input after an answered question (design/07 §9.2, "Hooks";
   part of the first stage 2 decision).
   **In the tests it is not the giver.** The two daemons of a test listen on endpoints in the test folder, which
   no session's environment names. A hook started by a session of these tests would dial whatever `HAETTY_SOCKET`
   the cargo shell inherited, or the instance's default endpoint; run from a tab of the stable haetty, that is
   the stable daemon. Its command would be `exe_path()`, which in a test is the test binary itself. None of this
   happens today, for one reason only: the fake `claude` runs no hook. Every report in the tests is sent by hand:
   the question to the giver's endpoint before the move (helper `asking`); in
   `a_question_keeps_waiting_through_the_move_and_only_the_person_answers_it` both `Stop` reports to the
   receiver's endpoint and the last `PermissionRequest` to the giver's, where it is dropped; in
   `an_answered_question_keeps_program_input_out_after_the_move_until_the_turn_ends` the `Stop` to the
   receiver's endpoint.
   **The condition for any future test that lets a program run hooks:** the session's `spec.env` names the test
   endpoint's socket (`HAETTY_SOCKET`) and an isolated `HOME` and `XDG_RUNTIME_DIR`, and the hook command is a
   real haetty binary built for the test, not the test binary. Without all three the test must not exist: this
   is the path by which a test could reach the stable daemon.
6. **The other programs' reports, on main since the merge of 2026-12-29.** Main now marks Codex, agy and OpenCode
   sessions (the programs line). Read in the code at `5b0ea439`, not tested by the prototype, whose sessions are
   Claude Code's or plain shells. Codex and agy report through the same `Hook` message as Claude Code, to the
   endpoint their environment names (`claude_report` passes a report whose name has a colon to `program_report`):
   after a move they reach the giver and are lost exactly as Claude's are (residual 5). OpenCode is different:
   its mark comes from an event stream the daemon itself reads (`run_programs`' provider) and from the session's
   own screen events. The screen events follow the session's route to the receiver; the stream is each daemon's
   own, so the receiver marks the session only if it reads a stream itself, and the daemons of the tests read
   none. The periodic look at a marked session's processes (`watch_programs`) runs over the daemon's own table and
   so goes with the session. The fields these use (`opencode_session`, `codex_turn`, `activity`, the mark in
   `info`) are in the session value and move with it.
7. **Order of events across a real move is measured for one event only.** With a real session the test lets the
   program end while its route is parked and shows that the exit, which waited in the buffer, is recorded by the
   receiver. The order of several parked events is measured on `Route` alone, with plain events; a real session
   gives at most one wakeup until the daemon has taken its snapshot, and no second kind of event could be produced
   on both platforms without input through the giver, which stands still.

## Refusals: each with its test, or what a test would need

| Refusal | Test |
|---|---|
| no such session | `what_stage_one_does_not_move_is_refused_and_stays`: an id the giver does not have; word `no such session` |
| held | the same test: a session made with `create_held` |
| ended | the same test: a real session whose program has exited |
| a queued message | the same test: a message sent to a session that is asking, which stays queued |
| a hand-over already under way | `a_second_ask_for_a_session_already_being_handed_over_is_refused_and_leaves_nothing_parked`: two asks for one session are queued while the giver stands still in another hand-over; the first parks, the second is refused, and a clean move afterwards shows nothing stayed parked |
| a hand-over to the giver itself | `a_hand_over_to_the_giver_itself_is_refused_at_once_and_leaves_nothing_parked`: the ask names the giver's own door; refused before anything is parked and before the wait could end, and a clean move follows |
| proxied | `a_proxied_session_an_editor_server_and_a_delivery_are_each_refused_by_their_flag`: the check on the flag, on a session value built without a program |
| an editor server | the same test: a session value that holds a real `ide::Server` whose lock file lies in the test folder |
| `delivering` | the same test: the check on the flag |

The last three are tests of the check, not of such a session going through a daemon. What an end-to-end test would
need: for **proxied**, a session created with Claude integration and a program that is not Claude Code, which the
daemon starts with its proxy folder on the path; nothing stands in the way of writing it, it was left out because
the refusal exists precisely because that kind of session is not understood yet. For an **editor server**, a
session created with `ide_integration`, whose server writes its lock file under the session's `CLAUDE_CONFIG_DIR`
or home; a unit test does not run with an isolated home, so the test would have to pass `CLAUDE_CONFIG_DIR` in the
session's own environment, and a mistake there writes into the real `~/.claude/ide`. For **`delivering`**, a
session whose turn has ended, a message for it, and a hand-over asked in the moment between the daemon's paste and
the program's echo; the flag is set for milliseconds and no gate exists in shipped code to hold it there.

A delivered open ask addressed to a session is refused by the same condition as a queued message and has no test
of its own: it needs two Claude sessions with ended turns and a delivered ask between them.

**Proxied, in one sentence:** the prototype has not understood yet what a proxied session depends on in its
daemon, so it refuses it, and it is on the stage 2 list. The flag is set by `launch` on a session created with
Claude integration whose program is not Claude Code, which includes an ordinary shell tab.

## Known, not fixed in stage 1

From the second independent read (the devices session, 2026-12-29). None of them is reached by a test or by
anything outside the tests.

- **Crossing hand-overs stall.** Two daemons that hand a session to each other at the same moment each wait
  inside their own loop for the other's, until both waits end; both then take their session back and say `kept`.
  A hand-over to oneself, the one-daemon form of it, is refused at once since `67d0b48b`. For stage 2: the giver
  must go on serving its loop while it waits, or the two sides must agree on an order.
- **`Door::drop` removes its entry by path only.** A daemon that ends after another one has opened a door on
  the same endpoint path removes the newer entry. The entry's sender should be compared with `same_channel`.
- **`create` can later take an adopted session's id.** A new id is the time in milliseconds and the daemon's own
  counter (`new_id`); nothing looks whether the table already holds it. `adopt` refuses an id that is present,
  `create` does not avoid one. A clash needs the same millisecond and count in two daemons, so it is unlikely,
  not excluded.
- **The source test is brittle.** It counts every line of `lib.rs` that names `routes` or `routed`, so an
  unrelated line with such a name fails it, and its walk of `crates/` follows symlinked directories.

## Choices made

- **No change to shipped code.** The first shape made the forwarder's sink re-pointable in every build (a mutex
  lock per session event). Changed on review: the sink is selected by cfg, one shadowing line under `#[cfg(test)]`
  in `launch`; the forwarder reads only `tx.send(ev).is_err()`, which `Route::send` answers as `Sender::send` does,
  so the thread's body is the same tokens. `Route::send` is not signature-equal to `Sender::send`: it returns the
  unit error `Closed`, not `SendError<Ev>`, because clippy's `result_large_err` refuses the 216-byte error and
  nothing reads the event back. Cost: residual 3.
- **`state.rs` is not touched: the person's decision of 2026-12-27.** Item 30 asked for an export and import pair
  in `haetty-cc/src/state.rs` and a test-only passage. Building the prototype showed that inside one process the
  Claude state moves by value with the rest of the session, and no test of the daemon fails whether the pair
  exists; the choice went back to the person, who decided: `state.rs` stays as it is in stage 1, and the export and
  import functions are put off to stage 2. What follows: stage 1 has no protected commit; stage 2 needs the pair
  for a move between processes (bytes, not a value) and brings it as a protected change of its own then
  (the stage 2 question kept for the merge). `adopt` is written so that the pair is one added line.
- **Unit tests inside the crate, not a file in `tests/`.** A file in `tests/` never sees `#[cfg(test)]` items, and
  the hand-over must not exist outside test builds.
- **One function leaves the parked state.** `Route::point` sets the receiver and flushes under one lock; there is
  no separate unpark, so a route cannot be unparked while it points at the old owner.
- **The receiver's take is guarded and under the parcel's lock** (section above). This replaces "take in a
  statement of its own" on the receiver's side; the giver's take is still a statement of its own.
- **The giver has three words when it no longer has the session.** "moved" only on the receiver's confirmation;
  "taken, not confirmed" when the wait ended and the parcel was empty; "lost or unknown" when the reply channel
  closed and the parcel was empty. `Kept(NoSession)` says "no such session", not "kept".
- **Poisoned locks are recovered** (`locked`), so a panic of one daemon cannot take the other and all its sessions
  with it at the next lock.
- **Refused, not moved:** the table above. The condition for the book is its own: `open_ask_of` looks only at the
  asker and `waiting_for` only at queued messages.
- **The giver closes the observed range; the receiver opens one.** `drop_session` leaves a closed session's range
  open; the giver closes it at its `session_handed_over` line because the id lives on elsewhere. The receiver
  clears `recent`, whose entries carry the giver's log sequence numbers.
- **No case is defined by a time limit.** The receiver blocks at a gate until the test releases it, and the
  giver's wait is ended by the test after the test has seen where the receiver is (`ReceiverLate`: paused before
  its take; `ReplyLate`: adopted). The gate (40 s) and the wait (45 s) have limits only so that nothing blocks for
  ever; both are longer than every wait of a test (30 s), so a wrong step fails at the test's own wait, with its
  message, and no gate opens silently before it.
- **The per-fault check uses a resize and its frame,** not a human-origin write, because a human write answers the
  question and the next fault would start from another state. The human write is in the permission test.
- **"A refused write did not reach the program" is not a timed look.** A refusal is read as the daemon's `Denied`
  reply. That nothing of it reached the program is looked at once, after a later line that did reach it is on the
  screen (`robot-after` after the turn's end, or a human line at the end of a fault test): input reaches the
  program in the order the daemon wrote it, so an earlier write that got through would stand above that line. The
  look reads the eight visible rows.
- **The watcher cannot pass in silence.** It returns its count of answers; the tests require answers from both
  daemons before and after the move.
- **The process-wide panic hook is the daemon's own** (`install_panic_log`, called by `run_full`); `handover.rs`
  adds none and changes none. Its tests are the first in this crate's unit-test binary to start daemons, so from now
  on a panic in that binary also appends a `panic` line to the logs of the daemons it started; what a failing test
  prints is unchanged (`docs/pitfalls.md`).

## What was verified, and how

On the Windows PC, target `x86_64-pc-windows-gnu`, in this worktree with a target folder of its own, two jobs,
`CARGO_INCREMENTAL=0`, the test folder under `HAETTY_TEST_TMP` (`tools/windows-env.ps1`, `Enter-HaettyTestEnv`).
The checks ran on the working tree on top of `efac9f67`, before the commits.

| Command | Result |
|---|---|
| `cargo fmt --check -p haetty-daemon` | rc 0 |
| `cargo check -p haetty-daemon --tests -j 2` | rc 0, no warning (run before the `Closed` error type and the 40 s and 45 s limits went in; clippy and both test runs below are on the final text) |
| `cargo clippy -p haetty-daemon --tests -j 2 -- -D warnings` | first run rc 101: `result_large_err` on `Route::send` (fixed by the unit error `Closed`, no `allow`); second run rc 0, no warning; `duplicated_attributes` did not fire on `#[cfg(test)] mod handover;` with `#![cfg(test)]` |
| `cargo test -p haetty-daemon --lib -j 2 handover -- --test-threads=1` | rc 0: 14 passed, 0 failed, 89 filtered out, 12.56 s; again on the final text, after the look for refused input was made independent of time: rc 0, 14 passed, 0 failed, 14.85 s |
| `cargo test -p haetty-daemon --lib -j 2` | rc 0: 103 passed (the 14 and the 89 others), 0 failed, 7.72 s; again on the final text: rc 0, 103 passed, 0 failed, 9.45 s |
| `tools/hooks/pre-commit.sh`, by hand (the hooks are not installed on this PC), `CARGO_BUILD_JOBS=2` | rc 0 in 96 s: comments 0 in 519 files, `cargo fmt --all -- --check` clean, `cargo clippy --all-targets` of the workspace clean |
| `tools/stage/msg-check.sh` on both messages; `tools/check-protected.sh` on the prototype's commit | rc 0; "none of 2 changed file(s) is listed" |
| `bash tools/check-comments.sh` | comments: 0 in 519 files |
| `python tools/check-docs.py` | 0 problems |
| `python tools/check-test-portability.py` | 0 found |

The counts above are on the branch's first base, `efac9f67` (`258fdb2c`): 103 daemon unit tests, the 14 and 89
others. After the merge of main `5b0ea439` (merge commit `cad325a1`, 2026-12-29) the same commands on Windows:
clippy `-p haetty-daemon --all-targets -- -D warnings` rc 0; the daemon's unit tests 136 passed, 0 failed (the 14
and 122 of main's); `cargo build --workspace --all-targets` rc 0; `cargo test --workspace --lib --bins
--no-fail-fast` 1913 passed, 1 failed, 18 ignored. The one failure is a wavering test of main, in a crate the
branch does not touch: `tasks::tests::creators_in_parallel_get_distinct_ids_and_the_limit_holds`
(`crates/haetty-gui/src/tasks.rs:425`, `called Result::unwrap() on an Err value: "another task is being made: try
again"`); run alone five more times it passed four times and failed once. In the merge `run_full` became a
wrapper: the door and the panic hook are now in `run_gated`.

After the second read one more commit to the module, `67d0b48b` (no screen text in a test's panic message; a
hand-over to oneself is refused at once, with its test): clippy `-p haetty-daemon --all-targets -- -D warnings`
rc 0, the daemon's unit tests 137 passed, 0 failed (15 hand-over tests and 122 of main's), the pre-commit by hand
rc 0. The workspace build and the whole unit-test run were not repeated for it; the change is inside the
test-only module.

All fourteen tests of the first text passed at their first run, and so did the fifteenth; none was changed to
make it pass. After the independent read one
helper changed (`program_write_is_denied` and the look after a later line, "Choices made"); the two test commands
ran again on that text and are the second results above.

The pre-commit refuses to run while a tracked file has unstaged changes, so it ran once with all seven files of
both commits staged: that run saw the tree of the documents' commit, whose Rust files are exactly those of the
prototype's commit. The documents were then unstaged for the prototype's commit, and the hook ran again (no Rust
staged: the comment check) for the documents' commit.

## Not verified

- **Linux: nothing was run.** The Unix halves of the test programs (`sh` scripts, the `#[cfg(unix)]` fake
  `claude`) have never been executed, and `cargo check` was not run for a Linux target. kramers runs the four
  commands above before any merge.
- **The 89 other unit tests against `efac9f67` without the change** were not run here as a baseline; they pass
  with it.
- `tools/hooks/pre-push.sh` (the workspace build and all unit tests) has not run when this is written; the push
  waits for it.
- The tests of other crates: the change touches the daemon crate only, and `Ev`, `Daemon` and the inserted items
  are private to it; not run before the pre-push.
- Repeated runs: each test command ran once. No test is defined by a time limit, but they start real programs and
  wait for them, so one pass does not show that none of them ever wavers.
- By construction, not measured: that the giver cannot read the parcel while the receiver is between its take and
  its entry (section "The receiver's take"). Reasoned, not tested: a `PermissionRequest` that reaches the giver
  during the move (residual 1); a delivered open ask addressed to the session; the three flag refusals end to end.
- What the code does with the per-session bookkeeping and no test asserts: the `NoSession` sent to the giver's
  subscribers, `queries.forget`, the closed and the opened observed range, the cleared `recent`, and the two log
  lines `session_handed_over` (with its word) and `session_adopted`. Only the settings file is measured.
- The daemon crate's integration tests in `tests/` were not run (they cannot see the test-only items; the 16
  inserted lines are absent from the build they link).
- A real program's hooks across a move (residual 5): the tests report by hand, to the receiver's endpoint after the
  move; a hook of the moved program would dial the giver's.
- Nothing between two processes, as the stage says.
