# The hand-over tests' look for a leaked input could not see one (2027-01-01)

## What was wrong

`nothing_refused_came_before(marker)` counts the rows that show a refused write, paste or key. A row that also
held the marker was left out of the count, because one marker (`robot-after`) itself begins with `robot-`. The
tests ended their lines with `\n`, which on Windows is not Enter: the console showed the text and went on in the
same row. So a refused text that had reached the program would have stood in the marker's row and not been
counted.

No refused text was ever seen to reach a program in the product; the check could only not have seen it. That
each write, paste and key is refused is looked at separately (`refused("Write")` and its like).

## What changed (the test module of `handover.rs` only)

- The marker is taken out of the row before `robot-` is looked for, so the marker's row counts too.
- The tests end their lines with `\r`, what Enter sends: 15 places.

## Checks (Windows)

An input was let through on purpose, in working copies that were not committed: a write with the person's origin
just before the marker is written. All 15 tests of `handover::` ran each time.

| let through | before `human-end` or `robot-after` | old check | new check |
|---|---|---|---|
| `robot-leak\n` | `human-end` | 15 passed | 4 failed |
| `robot-leak\r` | `human-end` | not run on all 15 | 4 failed |
| `robot-leak\n` | `robot-after` | 15 passed | 2 failed |
| `x` | `robot-after` | 15 passed | 2 failed |

Each failure is at the count in `nothing_refused_came_before`. With nothing let through all 15 pass.

These are all the tests that use the check, and each of them fails when something is let through:

- with `human-end` (4): `each_early_exit_before_the_take_…`, `a_lost_reply_…`, `a_late_reply_…`,
  `a_receiver_that_fails_after_the_take_…`;
- with `robot-after` (2): `a_question_keeps_waiting_…`, `an_answered_question_keeps_…`.

The other nine write none of these texts. What the six say about who owns the session, the question's state and
the refusals is unchanged; an accepted line is now also given back by the program.

On the tree of this commit, once: `cargo test -p haetty-daemon --tests` 249 passed, 0 failed; `cargo test
--workspace --lib --bins` 2257 passed, 0 failed.

## The marker renamed

The marker `robot-after` began like the refused texts. A screen read while the program's second copy of that line
was half drawn would show `robot-af`, which is not the marker, and would be counted as a leak: a false alarm, not
a miss. It was only thought of, not seen. The marker is now `turn-after`, and the look for `robot-` has no
exception any more, so nothing is taken out of a row. The four rows of the table were run again with it: the same
tests fail (4, 4, 2, 2), and with nothing let through all 15 pass.

On the tree of this commit, once: `cargo test -p haetty-daemon --tests` 249 passed, 0 failed. `cargo test --workspace
--lib --bins --no-fail-fast` 2256 passed, 1 failed: `haetty-pty`'s
`win::console::tests::a_program_started_at_the_same_time_does_not_keep_the_link_open` (`console.rs:431`), a crate
this change does not touch, while another session's load test
(8 busy processes, in rounds) was under way on the same machine. It was not run again.

The module is built and run on Linux too, and was not run there. Its stand-in there is `cat` on a terminal whose
mode the test does not change; a terminal in its usual mode turns `\r` into `\n` (ICRNL). In raw mode it would
not.
