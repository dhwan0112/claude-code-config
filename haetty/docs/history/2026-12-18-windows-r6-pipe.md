# 2026-12-18: R6's relay and `attach` on Windows (the item was already done)

Asked: windows-left section A, "R6: the relay and the `attach` example need a named-pipe endpoint", on branch
`windows/2026-12-18-r6` from `main` at `007d66d`, cross-compiled on kramers.

## What was missing

Nothing in the code. The item came from R6's record ([2026-12-12-r6.md](2026-12-12-r6.md), "The Windows part"), written
when the relay was `scripts/e2e/bridge-relay.py` (Unix sockets, Python). Since then:
- `crates/haetty-daemon/examples/attach.rs` has no `cfg`: `--socket PATH` goes into `Endpoint(PATH)`, which on Windows
  is a pipe name (`\\.\pipe\NAME`, as `Endpoint::default_for_user` builds it), and `Client::connect(&ep, Role::Control,
  "attach")` uses the same transport as every client. `latency.rs` has `cfg(unix)`/`cfg(windows)` only for its own
  daemon's endpoint and takes `--socket` the same way.
- `scripts/e2e/windows/bridge-measure.ps1` (PW6, `4b85815`, `012dc5b`, in `main`) builds a C# relay (`relay.exe`,
  `NamedPipeServerStream`, delay, byte counts, capture) that starts `haetty bridge`; it ran on the Windows PC and gave
  R6's figures ([2026-12-17-pw6.md](2026-12-17-pw6.md)).
- `crates/haetty-daemon/tests/relay.rs` (R8's relay tests) has Windows branches through the testkit
  (`endpoint_path`, `os`, `shell`, `fake::named`); its os error 32 was fixed in `4b45fa0` (`windows/2026-12-17-install`,
  in `main`).

## What was built

No code, no script. The records were corrected: the State cell of windows-left, the `attach` page in
`docs/code/haetty-daemon.md` (the endpoint on Windows) and CHANGELOG.

## How the role checks are reached

The relay and `attach` do not choose a role or a pipe security: they call `Client::connect` with `Role::Control`, the
daemon's pipe has its per-user descriptor, and `Daemon::message`/`Daemon::input` judge the client as for any other.
No protected file was touched.

## Assumptions

- `4b85815`'s figures and `4b45fa0`'s fix, as the records of PW6 and install state them, were seen in a window.

## What the Windows PC must run

Nothing new. Still open from PW6: `bridge-measure.ps1 -Runs 3` (D = 10 ms missed in one pass) and a real Linux remote.

## What was not built

A Python-free relay for Unix, or a relay inside haetty: not asked; the C# relay is test tooling only.
