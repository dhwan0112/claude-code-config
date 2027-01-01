# Unit tests that wrote outside the test folder (2027-01-01)

## What was wrong

Unit tests at seven places made their folders directly in the temporary folder of the account instead of under
`HAETTY_TEST_TMP`. Each place removed its folder when the test passed; five left it there when it failed.

Two tests opened a console on Windows without naming a folder for the bundled console files. `haetty-pty` then
uses `%LOCALAPPDATA%\haetty\conpty`, which is also where an installed haetty keeps them: the same folder, and the
same version since 0.11.0. A file is written there only when it is missing or its size differs, and another version
goes to a folder of its own. So the tests read and ran the installed copy, and wrote only if it was missing or
damaged. Whether they ever wrote there was not looked at.

## What changed (tests only)

- `convo.rs`, `lessons.rs` and `correct.rs` of `haetty-cc`, `messages.rs` of `haetty-daemon`, `lessoncli.rs` of
  `haetty-gui` (two places) and `product.rs` of `haetty-proto` take their folder from `haetty_testkit::run_dir` and
  remove it with the test kit's checked `remove_dir_all`.
- `procs.rs` of `haetty-daemon` and `tests/cmdline.rs` of `haetty-gui` give their own folder as `conpty_dir`.

## Left as it is

- `haetty-vtdiff` `main.rs`, `list()`: writes one small file `vtdiff-known-<pid>.txt` to the temporary folder, reads
  it and removes it. The crate has no test kit, and one file is not worth a new dependency.
- Six tests only name the temporary folder and make nothing there: `gitq.rs` (two) and `queries.rs` of
  `haetty-daemon`, `mergecli.rs` (two) and `panelprog.rs` of `haetty-gui`.
- Product code that uses the temporary folder: `haetty-proto` `paths.rs` (two places, when no better folder is known)
  and `haetty-gui` `tailnet_setup.rs`.
- Not tests, and without a `conpty_dir`: `haetty-headless` `main.rs` and the example `mem.rs` of `haetty-core`.

## Checks (Windows)

A list of the temporary folder before and after would not show what was made and removed again. A watcher noted each
new name there that has one of these tests' forms, and no other name.

| run | made in the temporary folder by these tests |
|---|---|
| the changed tests, before | 19 names of all seven places |
| the changed tests, after | 0 |
| unit tests of the whole workspace, after | 0 (only `vtdiff-known-*`) |

With `LOCALAPPDATA` set to an empty folder, each of the two console tests made `haetty\conpty` with its three files
there before the change, and nothing after it.

Unit tests of the four changed crates: 1863 passed, 0 failed. The first run of the whole workspace had one failure in
a file this change does not touch: `bridges::tests::on_a_console::ctrl_c_ends_the_attempt_and_a_refused_login_stops_the_retries`
(`bridges.rs:1489`, "an outcome: Timeout", 30 s). It had passed in the run of the four crates just before, and the whole
workspace run after the commit passed: 2257 passed, 0 failed. No load of another session is known for that time. The same
test with the same message is in the record `2026-12-31-console-test-spawn.md` that comes with `a54b0404`: a long-lived
program that another test of the same run starts inherits the pipe. That fix is not in this base. Nothing proves that
this one failure was the same. Not run on Linux.
