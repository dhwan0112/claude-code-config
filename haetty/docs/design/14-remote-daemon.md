# 14. Remote daemon (P7, design only)

Stage P7 writes this document (docs/STAGES.md, P7 and "Added in PQ"). Until then it holds what earlier stages left for
P7's list of decisions.

## What the person decides

1. **Who applies the observe rule to `ListSessions`** (left from the PW3 merge, 2026-12-03; option (a) done before P6).
   Today the daemon answers `ListSessions` with every session and every field to every role, and
   `haetty_proto::ObserverClient` reduces a session whose observing is off to its `id` and `observable: false`
   (§6.1, "Client type"). A client that dials the socket itself as Observe still gets everything; on one machine that is
   the user's own process (§3.7: roles are a cooperative separation there). A remote client is not.
   - (b) The daemon applies the rule: `ListSessions` from an Observe client gives the reduced form. haetty's local
     commands (`status`, `workers`, `wait worker`, `agents`, `sessions`) then need another way to the whole list: a
     Control connection (more power than they need) or a new local-only query (a protocol number). Touches
     `Daemon::message` (the IPC role checks, protected), §3.7 and §6.1, `tests/observe.rs`, the five commands.
   - Or the rule stays in the client type, and a remote connection (P7's bridge) gets its own role whose
     `ListSessions` the daemon reduces, leaving the local Observe as it is.
   - Recommendation (PW3 merge): (b) with P7, in whichever form P7's bridge gives a remote client its role.
   - Found in P6: CONNECT.md lists `haetty status`, `workers`, `agents` and `sessions` among the commands other tools
     run over SSH; they are the local commands above and show hidden sessions (`status`: folder and title). P6 says so
     in CONNECT.md and fixes by a test that no path for other tools (`mcp`, `wait`, `events`, `screen`) uses the full
     client, and that only `cli.rs`, `convos.rs` and `coord.rs` connect as Observe through it (`hosts.rs`,
     `every_path_out_of_this_machine_reads_the_daemon_through_the_observer`).
