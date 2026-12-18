# The tailnet listener and `tailnet-setup` on Windows (2026-12-18)

Branch `windows/2026-12-18-tn`, from `main` at `1efd0c0`. Two rows of [windows-left](2026-12-17-windows-left.md) section A.
Written on kramers (Linux) and checked there and by cross-compiling (`x86_64-pc-windows-gnu`); **nothing ran on
Windows**, and no Tailscale, tailscaled or tailnet was touched (the Windows pipe tests use a fake on a pipe of their own
name, the setup tests a fake `schtasks`). The Windows PC's session runs it; kramers merges on the person's word.

Protected area: the tailnet listener (RULES #152, #153, TS-3). `admit.rs` and `listener.rs` are not changed (not one
line); `localapi.rs` (how the evidence is fetched) and `tailnet.rs` (one message text) are. The person should say that
TS's approval covers the Windows transport before this is merged.

## What was built

1. **The LocalAPI over Tailscale's named pipe** (`crates/haetty-daemon/src/tailnet/pipe.rs`, new, Windows only;
   `localapi.rs`).
   - `request`, `parse_response` and `finish` are shared with the Unix path; the request is byte for byte the Unix one
     (`Host: local-tailscaled.sock`, no `Referer`, `Origin`, `Authorization`). `exchange` reads an answer until it is
     complete (length or last chunk), the pipe closes or 1 MiB, and runs on any stream, so it is unit-tested on Linux.
   - `pipe::get_from` dials the pipe with the daemon's own transport (`haetty_proto::transport::dial`), and a watcher
     thread cancels the pipe's I/O at 2 s (`Stream::shutdown`), so a silent pipe is `Timeout`, as on Unix.
   - The default pipe is `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled`; `HAETTY_TEST_LOCALAPI` (only
     with `HAETTY_TEST_TMP`) names another for tests, as on Unix.
   - The same evidence feeds the same checks: `status` gives `BackendState`, `TUN`, `Self.UserID`, `Self.Tags`,
     `TailscaleIPs`; `whois?addr=PEER_IP:PEER_PORT` of the TCP peer gives `Node`/`UserProfile`. `bind_list` still takes
     the addresses from `status` that lie in `100.64.0.0/10` or `fd7a:115c:a1e0::/48`; these are the Wintun adapter's,
     so no adapter is enumerated (a second source of addresses would only add a way to disagree).
   - The `#[cfg_attr(not(unix), allow(dead_code))]` lines of `localapi.rs` are gone: the items are used on both
     platforms now.
   - `ApiError::Unsupported` stays for a platform that is neither Unix nor Windows; its text is "not on this platform".
2. **`haetty remote tailnet-setup` on Windows** (`crates/haetty-gui/src/tailnet_setup.rs`; `main.rs`, `help.rs`).
   - A Task Scheduler task `haetty-daemon` (`haetty-daemon-NAME` for an instance): logon trigger and principal of this
     user's SID, `LeastPrivilege`, `InteractiveToken`, `IgnoreNew`, no time limit, restart three times a minute apart,
     action `haetty.exe daemon`. A named instance goes through `cmd.exe /d /s /c "set HAETTY_INSTANCE=NAME&& "EXE" daemon"`
     because a task has no environment; a path with `% " ^ ! & | < >` is refused then.
   - The plan (task, definition, the two `schtasks` lines, "No elevation") is shown first; only a bare Enter writes the
     definition (UTF-16 with a byte order mark, a new file in the temp folder, removed afterwards even on failure) and
     runs `schtasks /Create /TN NAME /XML FILE /F` and `schtasks /Run /TN NAME`. An existing task of the name is read
     first (`/Query /XML`) and its definition kept as `NAME.task.bak.xml` in the state folder.
   - `--uninstall`: shows and, on Enter, runs `schtasks /Delete /TN NAME /F`; no task, nothing to do; a running daemon
     is not stopped. On Linux the flag prints the two manual steps and exits 2 (the Linux unit has no uninstall; not
     added, the rule #154 text is about the unit).
   - Printed, never run: the config lines, "the daemon must run as the Windows user who uses Tailscale", the firewall
     prompt. No firewall, `netsh`, elevation or config-file change.
   - `schtasks` is `%SystemRoot%\System32\schtasks.exe`; tests name another with `HAETTY_TEST_SCHTASKS` (only with
     `HAETTY_TEST_TMP`).

## Assumptions about Tailscale and Windows (each with its source)

| # | Assumption | Source |
|---|---|---|
| 1 | The LocalAPI pipe is `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled` | design/14 §14.14.2 (`paths/paths.go` of v1.106.5, read by the TS session); **not re-read here, no network used** |
| 2 | Its SDDL gives Built-in Users and SYSTEM read and write, so a non-elevated user may open it | design/14 §14.14.2 (`safesocket/pipe_windows.go`); unchecked on a device |
| 3 | **No token, password or `Authorization` header is needed on the pipe** (a client may connect, then gets read and write) | design/14 §14.14.2 "Windows: who may use it" (`Permissions`). The records say nothing about a LocalAPI password on Windows; the macOS `sameuserproof` token is a different platform. **Unchecked: the Windows PC must see a 200 from `status`.** If the pipe asks for one, the code gets 401/403, which is an error, the listener is "not ready", and nothing is admitted; haetty reads no credential for it |
| 4 | tailscaled refuses a client whose Windows user differs from the user using Tailscale; how that shows (an HTTP error or a closed pipe) is not recorded | §14.14.2, §14.14.6. Both shapes are errors here (`Http(code)`, or `Unreachable("closed without an answer")`); the line says "not listening: tailscaled is not reachable (...)" |
| 5 | `status` and `whois` are the same endpoints and fields on Windows; the Host header rule is platform independent | §14.14.2 (`localapi.go`); no Windows-specific difference recorded |
| 6 | The answer's framing on the pipe (Content-Length, chunked or close) is unknown | not recorded; `exchange` handles the three and stops at a complete one |
| 7 | `Self.TailscaleIPs` lists the Wintun adapter's addresses, so the bind list needs no adapter read | design/14 §14.14.6 "binds the Wintun adapter's Tailscale IP"; unchecked |
| 8 | A user process can bind that address (and with what firewall rule or prompt) | §14.14.2 "Not documented anywhere read"; **unchecked** |
| 9 | `TUN` is true on Windows (Wintun), so readiness is not refused as userspace networking | not recorded; unchecked |
| 10 | Only an administrator can create a pipe under `ProtectedPrefix\Administrators\`, so a local program cannot stand in for tailscaled and feed a false `whois`. The listener's evidence comes from this pipe, as from a root-owned socket on Linux | **not in any repo record**; general Windows knowledge of mine. Unchecked, and it matters |
| 11 | `schtasks /Create /XML` accepts this UTF-16 file and a logon trigger of one's own SID without elevation; `/Query /XML` exits non-zero for a missing task; `/Run` starts it in the user's session | **no record**; general knowledge. Unchecked |
| 12 | The task's `haetty.exe daemon` (a windowed program) starts with no console, as `spawn_daemon` starts it; a dev instance's `cmd.exe` wrapper may flash one | `crates/haetty-proto/src/client.rs` `spawn_daemon`; unchecked |
| 13 | The XML's element order and names (`Settings`, `RestartOnFailure`, `Principal` ...) are what the Task Scheduler schema takes | **no record**; unchecked |

## What the Windows PC must run

1. `cargo test -p haetty-daemon --lib tailnet` (the four `pipe::tests` need a pipe of their own name; nothing else).
2. `cargo test -p haetty-gui --test tailnet_setup_windows` and `--bin haetty -- tailnet_setup`.
3. With the real Tailscale signed in as the person, a dev instance, `tailnet-listen = on`, `tailnet-allow = NODE`:
   `haetty status` must say "listening on N address(es)"; if it says "not listening: tailscaled ...", the line is the
   answer to assumptions 2 to 4 (copy it into the record). Then from the Linux window: Enter on the device row (the
   `ts` mark), and the refusal lines (an unlisted node, a shared or tagged node) as the Linux e2e does.
4. Assumption 10: as a non-elevated user, try to create `\\.\pipe\ProtectedPrefix\Administrators\haetty-probe`
   (`[System.IO.Pipes.NamedPipeServerStream]::new('ProtectedPrefix\Administrators\haetty-probe')` in PowerShell); it
   must be refused. If it is not, **do not rely on the pipe**: say so to the person (the evidence would not be
   trustworthy).
5. `haetty remote tailnet-setup` (dev instance): the plan, Enter, `schtasks /Query /TN haetty-daemon-dev`, a sign-out
   and in (the daemon starts), `--uninstall`. Record whether a console flashed and whether the firewall asked.
6. Not built: the Windows end-to-end twin of `tests/tailnet.rs` (the 15 tests against a real daemon). It needs a
   client that binds a source address (`127.0.0.3` ...) before connecting; Linux does it with `libc`. A Windows version
   needs WinSock calls (`bind` before `connect`) in the gui crate's test code. No PowerShell twin was added: the Linux
   tailnet e2e (`scripts/e2e/tailnet.sh`) has none today and this stage did not write one.

## Choices made

- The Windows path reuses `haetty_proto::transport::dial` and `Stream::shutdown` rather than new Win32 code: its
  overlapped I/O and cancel are already used by every Windows client of the daemon.
- The bind list is not taken from an adapter (assumption 7): same evidence, one source.
- XML import, not `schtasks /Create /SC ONLOGON /TR`: that form wants elevation for "any user's logon", has a 261
  character limit for the command, and cannot set the time limit and restarts.
- `--uninstall` only on Windows: Linux's unit is the person's to remove, and RULES #154 says what the Linux command
  writes.
- `exchange` stops at a complete answer instead of waiting for the pipe to close (assumption 6), so a tailscaled that
  keeps the pipe open costs no 2 s.

## Not verified

Everything on Windows, and all of the table's "unchecked". Checked on Linux: the shared parsing, `exchange` on an
in-memory stream, the setup flow against a fake `schtasks` script, and that the Windows target compiles and passes
clippy (see the commit message for the commands and results).
