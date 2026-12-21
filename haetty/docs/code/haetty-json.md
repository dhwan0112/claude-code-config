## crates/haetty-json

haetty's small JSON reader and writer (stage AR1, 2026-12-21: moved out of `haetty-cc` so that `haetty-update` does not
build `haetty-cc`; `haetty-cc` re-exports it as `json`).

### `crates/haetty-json/src/lib.rs`

A small JSON value, parser and writer: enough for Claude Code's hook and status-line payloads and for `--settings` (`docs/DESIGN.md` §3.6: chosen over serde_json by binary size).

- Objects keep their key order; numbers are f64; nesting is limited to 128 levels.
- `get` returns the first member with that key; `at(&["a", "b"])` is `.a.b`; `set` replaces an existing member.
