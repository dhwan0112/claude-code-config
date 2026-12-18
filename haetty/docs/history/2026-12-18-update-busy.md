# 2026-12-18: the update's self-check and "Text file busy"

Waiting item 13, found with the test race of `5c6bda8` (`docs/pitfalls.md`): the person decided "11-13 권장안대로"
on 2026-12-18, the recommendation: yes, a small stage, one retry on that one error, with a test.

## The path

`flow::install` makes the new version's file (`layout::put_version`, or the probe `.haetty.check` beside a single
executable: write, mode 0755) and runs it with `--version` in the same process (`flow::self_check`). The GUI starts ssh
and git from other threads; a fork between the write and the exec carries the write descriptor into the child until its
exec, and the start of the new file is refused with ETXTBSY. It would show as "the new version does not start". Not seen
in real use, reasoned from the test failure.

`layout::replace_single` (write `.new`, chmod, rename) runs nothing in this process; the file is started only after a
restart, long after the descriptor is closed. It was left alone: no path to the race.

## Choices made

- The retry is inside `self_check`, so both forms (version folder and single file) get it: up to 8 tries, 50 ms apart
  (at most 350 ms of waiting), only for `ErrorKind::ExecutableFileBusy`. Every other error ends at once; the message
  is unchanged.
- Signature, sha256 and version checks are not touched.

## Checked

- Test `the_self_check_starts_a_program_that_another_thread_still_holds_open_for_writing`: a thread holds the script
  open for writing for 120 ms. With the retry disabled it fails with `Err("the new version does not start: Text file
  busy (os error 26)")`; with it, 3 of 3 runs pass. Test `the_self_check_gives_up_...keeps_its_message` holds the file
  for the whole call and expects the old message with "os error 26".
- `cargo test -p haetty-update`: 22 + 5 passed; clippy `-D warnings` for Linux and `x86_64-pc-windows-gnu`, fmt,
  `tools/check-comments.sh`: clean.
- Not verified: Windows run of the tests (the two are unix-only), a real update.
