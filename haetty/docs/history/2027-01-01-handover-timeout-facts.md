# What a hand-over test says when its wait ends (2027-01-01)

## Why

`each_early_exit_before_the_take_says_kept_and_a_clean_move_after_them_says_moved` ended once, in a pre-push run
of a tree without the start lock, with "timed out waiting for human-end on the screen" after 30 s. The message
left nothing to tell the possible causes apart. The cause of that one failure is not known.

## What changed (the test module of `handover.rs` only)

The wait for a text on the screen now ends with facts: the session's state, how many new frames came after the
first look, the width of the last frame, how many of its rows are not blank, whether `READY` is still shown,
whether `events.log` could be read, and how many errors, failed writes to the program and dropped inputs it
holds. No text of the screen is in the message: a panic's message goes into `events.log` of every daemon of the
process, and shown text must not reach a log.

## Checks (Windows)

- The text was made to appear once, in a working copy that was not committed: the write of `human-end` was taken
  out and `a_late_reply_…` run. It said: "timed out after 30s waiting for human-end on the screen: session
  Some(Running); 0 new frames after the first look, the last 50 columns wide; 1 of 8 rows not blank; READY shown:
  true; events.log read: true, errors in it: 0, failed writes to the program: 0, dropped inputs: 0".
- `cargo test -p haetty-daemon --tests`: 249 passed, 0 failed. `cargo test --workspace --lib --bins`: 2257
  passed, 0 failed.
- Not run on Linux.

## Looked at beside it: is a line typed right after a resize lost?

The first version of the probe ended its lines with `\n` and said that 20 of 105 lines were not shown, always the
same ones. A look at the screen showed that this was the probe's fault: `\n` is not Enter on Windows, the texts
went on in one row, and the probe did not find a text that was split at the end of a row.

A local probe (not committed) resized a session and typed a line 0, 10, 50 or 200 ms later, 105 lines for each
gap. With Enter (`\r`) every line was shown and given back by the program: 420 of 420 with the embedded ConPTY,
420 of 420 with it and 8 busy threads beside, 420 of 420 with the system's console host (no load). So no loss was
seen under these conditions; that does not show that there can be none.
