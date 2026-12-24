# 2026-12-25: input latency of a Control client, local socket against tailnet TCP against bridge

Branch `haetty/tv2-lat` from `haetty/tv2`. So that a regression of the remote path (the Windows PC working a Linux
session over the tailnet) can be seen: one measurement that puts the three paths side by side on one daemon. Test code
and docs only; no product code changed.

## What existed

`crates/haetty-daemon/examples/latency.rs` (`docs/code/haetty-daemon.md`): key to frame through a daemon on the local
socket, or through a relay with `--socket`; median, p95 and max. `scripts/e2e/measure.sh` measures the DESIGN §3.4
budgets of the GUI. The daemon's own `slow_input` / `latency` log lines count samples over the 16 ms budget. No
threshold check exists for any of them, so none was added here. The new test reuses the example's way of measuring (send
a key to a `cat` session of 120x36, wait for the wake-up whose snapshot has a moved cursor).

## What it is

`input_latency_local_socket_tailnet_and_bridge` in `crates/haetty-gui/tests/tailnet.rs`, `#[ignore]`d, about 20 s once
built. It uses the tailnet rig (real daemon, fake LocalAPI, listener on 127.0.0.2, peer `kramers` from 127.0.0.3) and
connects three Control clients to the one daemon, each with its own `cat` session:

- local socket: `common::connect`, the way the GUI and the CLI reach the local daemon;
- tailnet TCP on loopback: a TCP connection from 127.0.0.3 to 127.0.0.2, `TCP_NODELAY` set (as `tsway.rs` does), through
  `Client::over`; the daemon admits it through whois and logs "connected as Control through the tailnet";
- bridge: `haetty_proto::bridge::serve` in a thread, joined to the client by two OS pipes (what `haetty bridge` does
  after `ssh`, without the `ssh` process).

Each round sends one key to each path in turn (5 ms apart) and times the send to the first wake-up whose snapshot has a
moved cursor, `Client` library calls only. 50 warm-up keys, then 200 samples per path (`HAETTY_TEST_LATENCY_SAMPLES`);
an Enter every 100 keys keeps the line from wrapping. Printed per path: p50, p95, p99, max.

How to run (from `haetty/`, on kramers through the slots):

```text
CARGO_TARGET_DIR=$HOME/build/haetty-tv2l-target CARGO_BUILD_JOBS=2 HAETTY_TEST_TMP=/var/tmp/htt-tv2l \
  bash tools/heavy.sh --label latency -- cargo test -p haetty-gui --test tailnet input_latency -- --ignored --nocapture
```

## What it does not measure

- No real network: loopback adds no delay and no loss, so the tailnet path shows only the cost of the TCP framing, the
  whois-admitted connection and the code, not WireGuard, DERP or a Wi-Fi hop.
- No Windows: the Windows PC's client, its TCP stack and its pipes are not in it.
- No window, no GPU, no drawing: the clock stops when the client's snapshot has the echo, not when a frame is drawn.
- The bridge has no `ssh` process and no encryption; it measures the relay code and two pipes.
- The three paths run in one process and the daemon runs in another, on a machine that other builds share (below).

## Numbers (kramers, 2026-12-25, debug test build, 200 samples after 50 warm-up, milliseconds)

Load averages (1, 5, 15 min) from `uptime`, read inside the heavy slot just before and just after each run.

| Run | Load before / after | Path | p50 | p95 | p99 | max |
|---|---|---|---|---|---|---|
| 1 | 15.36 15.84 20.65 / 15.32 15.89 20.35 | local socket | 5.59 | 18.27 | 27.00 | 39.20 |
| 1 | | tailnet TCP | 6.47 | 18.17 | 24.70 | 36.96 |
| 1 | | bridge (pipes) | 5.53 | 18.08 | 25.80 | 26.07 |
| 2 | 15.32 15.89 20.35 / 14.27 16.04 19.99 | local socket | 4.13 | 8.60 | 26.55 | 27.77 |
| 2 | | tailnet TCP | 4.17 | 9.02 | 16.62 | 21.23 |
| 2 | | bridge (pipes) | 4.18 | 9.47 | 14.67 | 14.75 |
| 3 | 14.27 16.04 19.99 / 12.81 15.62 19.79 | local socket | 4.95 | 9.92 | 24.96 | 43.47 |
| 3 | | tailnet TCP | 5.28 | 12.05 | 25.61 | 25.84 |
| 3 | | bridge (pipes) | 5.34 | 14.46 | 27.57 | 51.78 |

Reading: the medians of the three paths are within 0.3 to 0.9 ms of each other, tailnet TCP always a little above the
local socket (0.04 to 0.9 ms); the tails differ by run more than by path, since the load of 12 to 16 on this machine
dominates p95 and above. A regression of the tailnet path shows as a p50 that moves away from the local socket's in the
same run, not as an absolute number; compare the paths within one run.

Two earlier runs, with load read outside the slot (so not tabulated), gave the same picture: p50 4.78 / 4.92 / 4.64 and
4.88 / 5.03 / 5.21 for local / tailnet / bridge, p95 13.7 / 14.2 / 14.1 and 8.1 / 8.5 / 10.6.

## Found on the way

The first version dialled the tailnet client with `rig.over`, which does not set `TCP_NODELAY` (the test helper, not
the product: `tsway.rs` and the daemon's listener both set it). Its tailnet p50 was 17.8 ms against 7.1 ms for the local
socket in that run (load about 30): Nagle's algorithm holding the small key write. The measurement now sets it, as the
product does. A client of the library that connects its own `TcpStream` must set it too; this is why the number was
checked at all.

## Choices made

- An ignored test in `tailnet.rs`, not a new example: the rig (daemon with a listener, fake LocalAPI, loopback allowed
  address) is there and an example cannot reach it. The repo's other long measurement, `handles.rs`, is an ignored test
  with the command in the `ignore` text.
- The three paths are measured in turns in one run, one sample each in each round, so a burst of load by another build
  falls on all three and the paths stay comparable; the cost is that a run says little about the absolute value.
- The bridge is in-process pipes, not `ssh`: cheap, no network and no keys, and it still runs `bridge::serve`.
- The client of the tailnet path sets `TCP_NODELAY` like `tsway.rs`; a client without it measures Nagle.
- No threshold: no existing check in the repo bounds a latency number, and at a load of 12 to 16 the p95 varies by a
  factor of two between runs, so a bound would fail by chance. A "tailnet p50 not more than local p50 + 5 ms" check
  would hold in all three runs (largest difference 0.9 ms) and could be added if a gate should catch a regression; left
  to the person since it makes the gate depend on timing.
- Debug build: the gate and the test pattern build `test`, and the paths are compared with each other; a release build
  would lower all three.
