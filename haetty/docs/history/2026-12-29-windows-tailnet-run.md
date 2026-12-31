# The Windows tailnet listener on current main, run with fakes (2026-12-29)

Branch `windows/2026-12-29-tn-r`: `main` at `f3ff0553` with `windows/2026-12-18-tn` (`e96974c8`, 560 commits behind)
merged in. What that commit built and its 13 assumptions: [2026-12-18-windows-tailnet.md](2026-12-18-windows-tailnet.md).

No real Tailscale, tailscaled pipe, Task Scheduler entry, firewall setting, device or credential was used: a fake
LocalAPI on a named pipe of the test's own, a fake `schtasks`, and loopback addresses.

## Approval

The commit is marked "protected area: listener transport". The person said yes on 2026-12-19 to the Windows transport and
to `--uninstall` ([2026-12-19-decisions.md](2026-12-19-decisions.md), 11), with a condition: main only after the Windows
PC ran the list and the two pipe assumptions held. No file of `tools/protected-paths` is changed, nor `admit.rs`,
`listener.rs`, `wire.rs` or `roles.rs`.

- Assumption 10 (only an administrator can make the pipe): **holds.** Not elevated, creating a pipe under
  `ProtectedPrefix\Administrators\` was refused (`0x80070005`); a pipe of a plain name could be made.
- Assumption 3 (the pipe needs no token): **open.** Only the real tailscaled can answer it: step 1 below.

## What changed besides the merge

- **The device question on Windows.** `main` got it for Linux after the branch was written (RULES #154, waiting item 39).
  `run_task` now asks it after `/Run`, through the same `device_step`; the plan says so.
- **`tests/tailnet.rs` runs on Windows** (it was Linux only, and the branch's record had it as "not written"): the same
  tests, not a copy. The fake LocalAPI is a named pipe there, the clients bind their source address through WinSock, and
  the session programs have a PowerShell form of the same script. A dev-dependency feature
  (`Win32_Networking_WinSock`) for tests only; the lock file is unchanged.
- `tests/tailnet_setup.rs` lost its test that Windows refuses the command.

## Results on the Windows PC

`x86_64-pc-windows-gnu`, debug, `-j 2`, two test threads:

| Command | Result |
|---|---|
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo test -p haetty-daemon --lib tailnet` | 47 passed (the pipe tests among them) |
| `cargo test -p haetty-gui --test tailnet_setup_windows` | 5 passed |
| `cargo test -p haetty-gui --test tailnet --no-fail-fast` | before the fix below 35 passed, **1 failed**; with it 36 passed; 1 ignored (the measurement) |
| `cargo test -p haetty-gui --bin haetty -- tailnet hosts:: help::` | 63 passed, 1 ignored |

`tailnet_setup_windows.rs` had never run: its fake `schtasks` copied the argument after `/TN`'s, not the file; fixed.

### The failure was a defect of the listener on Windows, fixed

`the_daemon_stays_while_the_listener_is_set_and_the_hello_has_five_seconds`: a connection of an admitted node that sends
no `Hello` was never closed, so four of them held every waiting place (RULES #152: "a `Hello` within 5 s"). Nobody gets in
through it: only a node that passed the allow list reaches this point, and it then blocked the others.

Cause, measured with a program of 20 lines: `listener.rs` set the read time limit on one clone of the socket
(`sock.set_read_timeout(HELLO_WITHIN)`) and the `Hello` was read from another. On Linux clones share the limit; on Windows
the clone's limit stays `None` and its read was still blocked after 4 s, while the original's ended after 0.7 s.

The door and the stream now share one socket (`Arc<TcpStream>`, `Stream::tcp_shared`) instead of two clones. The admitted
nodes, the order of the checks, the limits and the texts are unchanged. `listener.rs` is the protected listener: the
person approved the change on 2026-12-29 (item 83), in a commit of its own.

On Linux (the kramers machine, `2742a425`) every test of `tests/tailnet.rs` failed at its start: the fake LocalAPI now
binds with `haetty_proto`'s `Listener`, one code for the socket and the named pipe, and on Unix that refuses a folder
that is not 0700. The fake's socket moved into the run's `rt` folder, which `endpoint()` makes 0700. The Linux run of that
change is still to come.

## The person's checks, in order

With a dev build (`$env:HAETTY_INSTANCE = 'dev'`), never the installed one. Steps 1 to 3 need this PC and one Linux
machine in the same tailnet; stop at the first step that does not do what it says and copy its line here.

1. **The pipe answers (assumptions 2 to 4, 7 to 9).** In the dev config: `tailnet-listen = on`. Run
   `haetty tailnet allow NAME` for the Linux machine, start the dev window, then `haetty status`. Expected:
   `tailnet listener: listening on N address(es), port P, 1 node(s) allowed`. "not listening: tailscaled is not
   reachable" means the pipe refused this user. This step is the condition for the merge. Note whether the firewall
   asked; allow it for private networks only if you want step 2.
2. **From the Linux window to this PC.** On the Hosts screen, Enter on this PC's row: a tab with the `ts` mark, typing
   works, a close and reopen of the window finds the same session.
3. **Refusals.** `haetty tailnet deny NAME`: the open tab ends within 30 s, a new Enter says `not allowed`. Allow it
   again with `--view`: the tab shows the screen and takes no key.
4. **Start at logon (assumptions 11 to 13).** `haetty remote tailnet-setup`: read the plan, Enter, answer or skip the
   device question. Sign out and in: `haetty status` answers. Note whether a console flashed. Then `haetty remote
   tailnet-setup --uninstall`, Enter.
5. **From this PC to the Linux machine.** Enter on its row in the Hosts screen: the `ts` tab, a refusal's line, the ssh
   bridge after a refusal, a reopened tab set, sleep and wake.

## Choices made

- A merge, not a rewrite: the approved commit stays in the history as it was approved.
- One test file for both platforms: a separate Windows twin would drift from the admission rules it checks.
- No `scripts/e2e/windows/tailnet.ps1`: the listener is covered by the real daemon in `tests/tailnet.rs`; what the Linux
  script adds is the window's side, which step 5 looks at.

## Not verified

The real tailscaled, the bind to the Wintun address, the firewall prompt, the real Task Scheduler and a real device: the
list above. Linux was not run here: `tests/tailnet.rs` changed for both platforms and needs one run on kramers.
