# 2026-12-31: transfers and ssh commands start under the start lock

Local branch `local/2026-12-31-spawn-serial` on `ac806fdc`, given by the coordinating session after the console tests
(`2026-12-31-console-test-spawn.md`, on its own branch). Not pushed: a push needs the person's approval.

## What was wrong

On Windows `Console::start` makes three pipe ends inheritable while it starts a connection's ssh. `transferrun.rs` (four
places) and `remote_install.rs` (two) started their programs with a plain `spawn`, which does not wait for that moment.
A transfer started then inherits the ends, and the connection's outcome comes only when the transfer ends.

Made on purpose: beside a connection attempt that is ended with Ctrl+C, two threads start 80 programs that live 90 s
through `run_cancellable`, one every 3 ms each.

| Start of the transfers | Runs | Outcome within 20 s, although the attempt's program had ended |
| --- | --- | --- |
| `spawn` | 2 | not for the first of the two console hosts, in both runs |
| `spawn_serial` | 2 | yes, both hosts, in both runs |

That is far more starts than a person makes; how often it happens in use is not known.

## Choices made

- All six places take `spawn_serial`, the lock `Console::start` takes. Each start waits for another start only, not for
  the program's run.
- Two tests. The one that always runs holds the start lock and sees that `run_cancellable` and `run_limited` wait for it;
  it needs no chance and covers these two, not the four other places. The scene above is kept as
  `many_transfers_started_beside_an_attempt_do_not_hold_its_outcome`, ignored: it is too heavy for the hooks.
- The failure in `haetty-pty` that the session of `wt-pw` found is the same inheritance, through a lock that
  `Console::start` does not take.

## The plain starts that stay

From a search of the product code, by reading. Only a program started in the window's own process while it makes a
connection can hold the pipes.

| Where | Why it stays |
| --- | --- |
| `updater.rs` `start_with_my_arguments`, `relaunch` | `haetty.exe` hands over to another version of itself and ends; no connection is made in it |
| `updater.rs` `restart_after_close` (two) | runs after the window has closed; its connections are ended by then |
| `haetty-update` `flow.rs` `run_version` | `haetty --version`: ends at once |
| `links.rs` `open_default` (`ShellExecuteW`, a clicked link on Windows) | whether the started program gets the pipe ends is not known; the call can take long, so the lock is not held around it |
| `run.rs`, `mcp.rs` `admin`, `mergecli.rs`, `orchcli.rs` `slot_run` | commands of the command line, in a process that makes no connection of the window |
| `haetty-cc` `proxy.rs`, `haetty-headless` `shim.rs` | a process of its own, which starts one program |
| `app.rs` `notify`, `titlebar.rs`, `tailnet_setup.rs`, `githubs.rs` `Tree::end` (`kill`), `haetty-proto` `client.rs` (the plain one) | Unix only; `Console::start` is Windows only |
| `refstrip.rs`, `desktop/testx.rs`, `haetty-vtdiff` | tools and tests, not in the window |

## Checks

On this PC (Windows):

- The short test on the code before: fails ("a transfer's command started inside another start's moment"); after: passes.
- The scene, ignored, on the final code: passes (once more, besides the four runs of the table).
- `cargo test -p haetty-gui --tests`: 34 groups, 1513 passed, 0 failed, 23 ignored.
- Clippy of haetty-gui with its tests for `x86_64-unknown-linux-gnu`, warnings as errors: passed.

Not checked: nothing was run on Linux, where `spawn_serial` is used for these programs now too. No real ssh or transfer
beside a real connection.
