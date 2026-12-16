# 2026-12-17: two Windows problems fixed from kramers (Linux)

Branch `windows/2026-12-17-kr`. Both problems were listed in the CHANGELOG as known (the BOM one in the PW record, the `disconnect()` one in `docs/history/2026-12-02-pw.md`).

## What and why

1. **Byte order mark.** `haetty hook` and `haetty statusline` send the stdin text unchanged to the daemon (`crates/haetty-cc/src/report.rs`, `run`), which parses it with `Json::parse` (`crates/haetty-daemon/src/lib.rs`, "payload is not JSON") and drops it on error. Windows PowerShell 5.1 starts piped UTF-8 text with EF BB BF, which `Json::parse` refused. Fix: `Json::parse` (`crates/haetty-cc/src/json.rs`) removes one leading U+FEFF. One place covers every caller; `report.rs` is not touched. Test: `a_leading_byte_order_mark_is_accepted`.
2. **`Client::disconnect()` on Windows.** `disconnect()` called `Stream::shutdown()` on the writer. On Windows (`transport.rs`, `Local::shutdown`) that sets the closed flag, calls `CancelIoEx` and `DisconnectNamedPipe`. `DisconnectNamedPipe` is a server-end call and does nothing on a client handle; the handle is only closed when the last `Arc<Handle>` is dropped. The writer (`Shared.writer`) holds one clone for the whole life of `Shared`, and `Shared` lives as long as the client or its reader thread, so after `disconnect()` the pipe stayed open until the `Client` was dropped. On Unix `shutdown(Both)` ends the connection by itself. Fix (`client.rs`, `disconnect`): after `shutdown()`, the writer is replaced by an already-ended `Stream::pipes(empty, sink)`. The old clone drops; the reader's cancelled read returns, the reader thread ends, its clone drops, the handle closes and the daemon reads end of file. Later sends fail with BrokenPipe on every platform. Test: `disconnect::disconnect_alone_ends_the_connection_for_the_daemon_and_later_sends_fail`.

## Choices made

- The BOM is stripped in `Json::parse`, not in `report.rs`, so the protected output rules stay untouched and the other JSON readers (MCP, transcripts) also tolerate it. Only one BOM is skipped; two are still an error.
- For `disconnect()` the handle is not closed explicitly in `Local::shutdown`: another thread may still be inside a read or write on it, and a closed handle number can be reused. Dropping the writer clone leaves the close to the last owner.
- The reasoning for item 2 comes from reading the code; the cause is not measured on Windows.

## Not verified

- Nothing was run on Windows. Windows code was only compiled and linted for `x86_64-pc-windows-gnu`.
- The disconnect test passes on Unix without the fix too (the Unix shutdown already ends the connection); it can fail before the fix only on Windows.
- Whether Windows PowerShell 5.1 really sends a BOM into the hook in the installed setup is not checked here.

## For the Windows PC

1. `cargo test -p haetty-cc a_leading_byte_order_mark_is_accepted`: passes.
2. `cargo test -p haetty-proto disconnect`: passes (fails with the old `disconnect()`; check by reverting `client.rs` if wanted).
3. `cargo test -p haetty-proto` and `cargo test -p haetty-cc`: all pass.
4. In Windows PowerShell 5.1 with a dev instance (`HAETTY_INSTANCE=dev`): pipe a hook JSON with a BOM into `haetty hook Notification` inside a tab with Claude Code integration, e.g. `[Text.Encoding]::UTF8.GetPreamble() + bytes`, and check the dev daemon log has no "payload is not JSON".
5. Run the usual Windows gate (`scripts/e2e/windows/` runner as always) and note any new failure.
