# 2027-01-01: the read limit of the tailnet handshake ends before the reader starts

Branch `windows/2027-01-01-tsway-read-limit`, on `94398fab` (`windows/2027-01-01-pty-test-handles`), first made and
measured on `main` `bedb93d2`. No protocol change, no protected path, no reference frame. A reader of the code found it;
nobody has seen it happen in use.

## Cause

`tsway::connect_as_within` gives a host 3 s for its answer to `Hello` with a read limit on the socket. `Client::over`
reads the welcome and starts the reader thread, and only after it returned was the limit lifted. A read that waits
already keeps the limit it began with. When the reader thread reached its first read before the limit was lifted, the
connection counted as lost once the host sent nothing for 3 s, although `list_sessions` allows 5 s. The window then
showed the failure of the tailnet way and went on to ssh or to the next try.

Reader and limit use one socket (`Stream::tcp_shared`), so this is about the order alone.

## Shown on `main`

The test `an_idle_tailnet_client_does_not_drop_after_the_handshake_limit` (a limit of 100 ms), on Windows:

| Code | Failed |
|---|---|
| `bedb93d2` as it is | 0 of 200 |
| with an uncommitted sleep of 50 ms before the limit is lifted | 10 of 10 |

The order is a race that the lifting nearly always wins on an idle machine. How often it is lost under load was not
measured.

## Change

- `Client::over` lifts the read limit after the welcome and before the reader thread starts. This is in `haetty-proto`,
  because the welcome and the start of the thread are both inside that function.
- `Stream::set_read_timeout`, the twin of `set_write_timeout`: it reaches only a `tcp_shared` stream. The tailnet way of
  the window is the only caller of `Client::over` with such a stream. Pipes, local sockets and `Stream::tcp` are as
  before.
- `tsway` no longer lifts the limit itself.

A host that never answers the first list now always takes the 5 s of `list_sessions`, as it did before whenever the
race was won.

## Tests

- New, `a_shared_tcp_link_keeps_no_read_limit_after_the_welcome` in `client.rs`: a limit of 1 s, the first list is
  answered after 2 s. Nothing but `Client::over` lifts the limit there, so the test does not depend on the race.
- Without the new line in `Client::over` both this test and the one above fail.

On Windows, debug build:

| Run | Result |
|---|---|
| `haetty-gui --tests` | 1583 passed, 0 failed, 23 ignored |
| `haetty-proto --lib` | 34 passed, 0 failed |
| unit tests of the other crates | 839 passed, 1 failed, the same in two runs |
| clippy, workspace, all targets | no warning |

The table is from `bedb93d2`. The one failure there is
`win::console::tests::a_program_started_at_the_same_time_does_not_keep_the_link_open` of `haetty-pty`, which depends on
no crate changed here. On `94398fab`, which has the fix of that test, the unit tests of the workspace passed once: 2260
passed, 0 failed, 22 ignored. Linux was not run.
