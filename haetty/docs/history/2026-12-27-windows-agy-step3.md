# `haetty-agy` Step 3: worker hygiene, isolation fixes and transcript-free end-to-end tests (Windows, 2026-12-27)

Moves NORTH-STAR points 1 (the sidebar and diffs beside the chat), 3 (many agent jobs at once) and 4 (working with
other tools). Branch `windows/agy-haetty-agy-step3`, from `windows/2026-12-27-agy-fix` `1160e2c` in dedicated worktree
`wt-agy2` (Decision 1 step 3). Protected areas are not touched; wire protocol 34 stays; nothing under `~/.gemini` is
read.

## What was carried onto `windows/2026-12-27-agy-fix` (`9e18eeb`)

1. **Orchestrator `agy` worker checks and environment hygiene (`crates/haetty-gui/src/tasks.rs`, `coord.rs`)**:
   - `tasks::at_once_allowed` accepts plain `agy` (`agy`, `/usr/local/bin/agy`, `AGY.EXE`) alongside `claude`, while
     keeping workers held when `agy` bypass flags (`--yolo`, `--no-sandbox`, `--bypass-sandbox`, `--approval-mode`
     other than `default` or `plan`, `--sandbox=false`/`off`/`none`/`0`) or `--settings` are present.
   - `coord::worker_env` strips `HAETTY_AGY_SETTINGS`, `HAETTY_AGY_PROXIED` and inherited `HAETTY_AGY_STATUS_LINE`
     before `coord::spec` sets `HAETTY_AGY_STATUS_LINE` from `cfg.agy_status_line`, so a child worker never inherits a
     coordinating `agy` tab's proxy state or status-line switch.
2. **Saved `agy` tab argument stripping (`crates/haetty-agy/src/resume.rs`, `crates/haetty-gui/src/app.rs`)**:
   - `haetty_agy::resume::without_resume` strips prior `--resume`, `-r`, `--conversation`, `--continue` and `-c` flags
     when saving an `agy` tab's base arguments in `app.rs` (sharing the implementation with `resume_args`).
3. **Pending confirmation signal on `statusLine` (`crates/haetty-agy/src/report.rs`)**:
   - When a `statusLine` JSON payload carries `"tool_confirmation_pending": true` (or `"toolConfirmationPending":
     true`), `haetty-agy::report` sends a `PermissionRequest` hook marked `haetty_agy` after `ClientMsg::StatusLine` so
     the session enters `Attention::Ask`.
4. **End-to-end daemon and shell-proxy integration tests (`crates/haetty-gui/tests/agy.rs`)**:
   - `agy_hooks_statusline_switch_diffs_subagents_toolset_and_message_refusal_work_end_to_end` and
     `shell_proxy_for_agy_injects_settings_only_on_interactive_conversations_when_enabled`.

Explicitly omitted from `47f7ad3`: `cli.rs` `haetty tokens` transcript reading and `app_sessions.rs` transcript-family
lookup, so nothing reads `agy`'s transcripts or `~/.gemini/antigravity-cli`.

## Four fixes from `kramers`'s review of `1160e2c`

1. **An `agy -p` run inside a Claude Code tab never alters the Claude tab's state
   (`crates/haetty-agy/src/report.rs`, `crates/haetty-daemon/src/lib.rs`, `crates/haetty-daemon/src/corrections.rs`)**:
   - `haetty-agy::report::inside_claude_code` checks Claude Code child-environment markers (`CLAUDECODE`,
     `CLAUDE_CODE_ENTRYPOINT`, `CLAUDE_CODE_*`, `CLAUDE_PID`; stripped by `haetty-core` at tab spawn, present when
     Claude Code spawns a subprocess) and exits immediately (`{}\n` on hook stdout) without dialing the daemon.
   - Defense in depth in the daemon: `Sess::runs_claude` (`!self.runs_agy() && (settings::is_claude(&self.info.program)
     || self.claude.is_some())`) causes `claude_report`, `note_mode` and `corrections` to drop any `haetty_agy`-marked
     payload before touching `s.claude`. Verified end-to-end in `tests/agy.rs` with a fake `agy` inside a `claude` tab
     whose `PermissionRequest` (`Attention::Ask`) is open with a queued message waiting (both with `CLAUDECODE=1` and
     without): `Attention::Ask` stays set, `claude_session` and model stay Claude's, and the queued message stays
     `Queued` instead of being pasted into Claude's permission card.
2. **`Pick::Message` re-checks `runs_agy` before `orch::send` (`crates/haetty-gui/src/app.rs`)**:
   - `Tab::send_worker_message` refuses direct and proxied `agy` tabs before calling `orch::send`, closing the gap
     where a shell worker tab could enter `agy` after the message palette opened. Covered by unit test
     `worker_message_send_refuses_an_agy_tab_even_after_the_palette_opened`.
3. **A tab opened in the home folder does not read `~/.agents` (`crates/haetty-agy/src/toolset.rs`)**:
   - `merge_into` / `merge_into_with_home` skips any directory matching the user's home folder (`HOME` / `USERPROFILE`
     via `haetty_proto::paths::same_folder_spelling`), so opening an `agy` tab directly in `~` never scans `~/.agents`.
     Covered by unit test in `toolset.rs` and end-to-end daemon test in `tests/agy.rs`.
4. **`agy` `.agents` counts belong to `agy` tabs only (`crates/haetty-daemon/src/queries.rs`, `lib.rs`)**:
   - `queries::Seen` carries `agy: s.runs_agy()`, and `toolset_of` scans `.agents` only for `agy` sessions and never
     adds `.agents` counts to Claude Code tabs' `Tools` line. Covered end-to-end in `tests/agy.rs`.

## Open items (recorded, not built here)

- `Observe` and MCP clients still receive `agy` files, targets and patches through `GetClaude` and `GetPatches`.
- `<run_dir>/bin/agy` stays in `PATH` when `agy-status-line` is off and still reports `agy`'s conversation arguments
  (`ClaudeArgs`) so the tab is known as `agy` for message refusal, waiting notices and tab-set restore.
- The `haetty hook --agy` reporter has no separate on/off setting of its own once installed in `hooks.json`.
- `{}` as `agy`'s observe-only protojson hook output comes from `agy`'s built-in hook contract documentation rather
  than a captured transcript of a live `agy` window run inside haetty.
- The unit switch test in `haetty-daemon/tests/daemon.rs` on `1160e2c` is `#[cfg(windows)]` (while
  `crates/haetty-gui/tests/agy.rs` exercises `agy-status-line` off and on cross-platform, Linux execution awaits
  `kramers`).
- Whether `haetty-agy` is later re-homed onto `haetty/programs` phase 1 with a dedicated program mark instead of
  `s.claude` awaits the person's decision.

## Checks

Windows, below-normal priority, 2 jobs, through `tools/heavy.ps1` (`CARGO_TARGET_DIR=haetty-pw\target-agy`,
`HAETTY_TEST_TMP=C:\Users\Public\haetty-test-agy2`):

- `cargo test -p haetty-agy`: 18 passed, 0 failed.
- `cargo test -p haetty-daemon`: unit and integration tests passed.
- `cargo test -p haetty-gui --bin haetty -- tasks::tests coord::tests worker_message_send_refuses`: passed, 0 failed.
- `cargo test -p haetty-gui --test agy`: 3 passed, 0 failed.
- `cargo fmt --all -- --check`, `cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings`, Linux cross
  `cargo clippy --no-default-features -p haetty-agy -p haetty-daemon -p haetty-gui --all-targets --target x86_64-unknown-linux-gnu -- -D warnings`,
  `tools/check-comments.sh`, `tools/check-protected.sh`, `tools/check-docs.py`, `tools/check-test-portability.py`, and
  `tools/stage/msg-check.sh`: clean.
- Not run: Linux full gate/tests, windowed E2E scripts (`agy.sh`, `agy.ps1`), or a live `agy` inside a haetty window.
