# 2026-12-27: the event wait's test needed `haetty-headless.exe` on Windows

Branch `windows/2026-12-27-wait-fake` from `origin/main` `ee808c5`; one test file changed. The coordinating session
asked for the cause and then for this fix; the person decides on the merge.

## Cause

`tests/wait.rs a_turn_end_and_a_permission_ask_end_the_event_waits` failed on Windows with exit code 1, "has no Claude
Code integration". The product is not at fault. The test's fake claude was `cmd` on Windows. A tab whose program is not
named `claude` gets the integration through the daemon's claude proxy folder, and on Windows that folder is made only
when `haetty-headless.exe` lies beside `haetty.exe`. `cargo test -p haetty-gui` does not build `haetty-headless`, so
the test failed in every target folder where nothing else had built it. On Linux the fake is a script named `claude`.

The commit that brought the test to Windows (`aafa755`, 2026-12-17) says its fake is a `claude.exe` from
`haetty_testkit::fake`; the code it added was `cmd`. It records a pass; that `haetty-headless.exe` was in that target
folder is likely but cannot be checked any more.

## Fix

The Windows `fake_claude` is a `bin\claude.exe` from `haetty_testkit::fake::named`, as in
`haetty-daemon/tests/relay.rs`. The Linux fake is unchanged.

## Measured on the Windows PC (`ee808c5`, this test alone, three runs each)

| `haetty-headless.exe` beside `haetty.exe` | before | after |
|---|---|---|
| not there | 3 of 3 failed | 3 of 3 passed |
| built with `cargo build -p haetty-headless` | 3 of 3 passed | 3 of 3 passed |
| deleted again | 3 of 3 failed | the whole of `tests/wait.rs` once: 4 passed |

`cargo clippy -p haetty-gui --tests -D warnings` clean. Not run: the other `haetty-gui` tests, and this change on Linux.
