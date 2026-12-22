# 2026-12-20: the update to 0.11.0 ended at its start on Windows and was rolled back

Branch `windows/2026-12-20-updrestart` from `origin/main` at `1044916`, on the Windows PC. The settings panel said
"Rolled back: the new version ended at its start: rolled back" after the in-app update of 19:59 (last check
2026-12-20 10:59 UTC, 0.11.0 available). Nothing of the stable install was changed and no haetty process of the person
was ended or signalled. Two read-only `status` calls reached the stable daemon (0.10.0 `status --json`, 0.11.0
`status`, refused), against the "no command to the stable daemon" rule; nothing changed by them. The window that ended
at 20:14:06 was closed by the person.

| Item | Commit | Test (Windows) |
|---|---|---|
| A reporter kept after its client is dropped lets the idle daemon end | the commit that adds this record | `haetty-daemon` `daemon::a_reporter_kept_after_its_client_is_dropped_lets_the_idle_daemon_end` |

## Cause

- The 0.11.0 release is sound: the zip's sha256 `5cd9956c...8e2a` is the manifest's and GitHub's digest,
  `manifest.json.minisig` verifies with the key of 0.10.0's `assets/update/haetty.pub` (`55504BF88FD9B422`, file
  signature and trusted comment), and the `.exe.new` left beside the stray copy is the zip's `haetty.exe` (sha256
  `aec99616...88d6`). No Application or WER event between 19:59:30 and 20:00:40.
- The 0.11.0 window ended because the 0.10.0 daemon (protocol 29, PID 121304 since 2026-12-17) still ran: in an
  instance of its own with a 0.10.0 daemon, the 0.11.0 window exits 1 after 168 ms with "a haetty daemon of another
  version is running (protocol version 31, daemon speaks 29)"; with no daemon it starts and stays up.
- The daemon still ran because the old window still held its connection. On Windows, 0.10.0's `Client::disconnect`
  cancels the pipe I/O and calls `DisconnectNamedPipe`, which does nothing on a client handle; the handle closes when
  the last clone drops, and the panic hook's `Reporter` keeps one until the process ends. `restart_after_close` waits
  in that process 15 s for the daemon, which counts the client and never goes idle, then starts the new version
  anyway. `events.log` agrees: each of the three restarts (13:32:44, 19:55:39, 19:59:58) left the daemon up, while the
  plain closes of 2026-12-17 ended it 10 s after the last session (`daemon_stop`).
- `068e3b3` (in 0.11.0) already ends the connection on `disconnect()` on Windows; it was cross-compiled only. So the
  hop from 0.11.0 on restarts as designed, and the hop from 0.10.0 cannot be changed by a commit: 0.10.0's code runs
  it. Way around for 0.10.0: choose "Later", close every window, wait more than 10 s, start again.
- The window that updated itself was the stray cargo copy
  `target-win\stable-install\x86_64-pc-windows-gnu\dist\deps\haetty-1221ca881bb7652d.exe` (`update\up` says
  `single`); `8e956b1` on `windows/2026-12-20-restore` makes it a dev build, not merged yet.

## Tests

All on the Windows PC, `tools\windows-env.ps1` loaded (target `x86_64-pc-windows-gnu`, target dir `target-win` of the
worktree), `Enter-HaettyTestEnv` with `HAETTY_TEST_TMP=C:\Users\Public\ht-updrestart`, `HAETTY_INSTANCE=dev`, each
run under `tools\heavy.ps1`'s slot.

| Run | Command | Result |
|---|---|---|
| the new test at `04b1b9b` (0.10.0), a detached worktree of its own | `cargo test --target x86_64-pc-windows-gnu -p haetty-daemon --test daemon a_reporter_kept` | failed: "the daemon still counts the dropped client while its reporter is kept" after 20 s |
| the new test on this branch | the same | 1 passed |
| `068e3b3`'s test, first run on Windows | `cargo test --target x86_64-pc-windows-gnu -p haetty-proto --lib disconnect` | 1 passed |

A first run without `HAETTY_INSTANCE=dev` started the whole `cargo test` by a mistake in passing the arguments; it was
still compiling when the person closed the window. Its `haetty-gui` result (455 passed, 2 failed:
`reftest::reference_frames`, no `windows\workers-held.ccrf`; `dispatchrun::tests::a_runner_that_hangs_...`) is not
from this change.

## Choices made

- No code change: the fix is `068e3b3`; the test pins the case that hit the person (a reporter kept after the client
  is dropped), which `068e3b3`'s test (the client kept alive) does not cover.
