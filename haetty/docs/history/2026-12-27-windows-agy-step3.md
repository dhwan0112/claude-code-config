# `haetty-agy` Step 3: worker hygiene, isolation fixes and transcript-free end-to-end tests (Windows, 2026-12-27)

Moves NORTH-STAR points 1 (the sidebar and diffs beside the chat), 3 (many agent jobs at once) and 4 (working with
other tools). Branch `windows/agy-haetty-agy-step3`, from `windows/2026-12-27-agy-fix` `1160e2c` in dedicated worktree
`wt-agy2` (Decision 1 step 3). Protected areas are not touched; wire protocol 34 stays; nothing under `~/.gemini` is
read.

## What was carried onto `windows/2026-12-27-agy-fix` (`9e18eeb`, refined after review)

1. **Orchestrator `agy` worker holding and environment hygiene (`crates/haetty-gui/src/tasks.rs`, `coord.rs`)**:
   - `tasks::at_once_allowed` returns `false` for every `agy` command regardless of arguments (plain `agy`, `--mode
     auto`, `--mode=accept-edits`, `--sandbox --mode auto`, `--mode plan`, `AGY.EXE` path), so MCP-created `agy`
     workers are always held for the person (fixing `9e18eeb`, which checked non-existent flags and allowed `--mode
     auto` and `--sandbox --mode auto`).
   - `coord::worker_env` strips `HAETTY_AGY_SETTINGS`, `HAETTY_AGY_PROXIED` and inherited `HAETTY_AGY_STATUS_LINE`
     before `coord::spec` sets `HAETTY_AGY_STATUS_LINE` from `cfg.agy_status_line`, so a child worker never inherits a
     coordinating `agy` tab's proxy state or status-line switch.
2. **Saved `agy` tab argument stripping (`crates/haetty-agy/src/resume.rs`, `crates/haetty-gui/src/app.rs`)**:
   - `haetty_agy::resume::without_resume` strips prior `--resume`, `-r`, `--conversation`, `--continue` and `-c` flags
     when saving an `agy` tab's base arguments in `app.rs` (sharing the implementation with `resume_args`).
3. **`statusLine` sends no synthetic `PermissionRequest` ask (`crates/haetty-agy/src/report.rs`)**:
   - `9e18eeb` emitted a synthetic `PermissionRequest` hook on `tool_confirmation_pending: true`, which set `asking` in
     `haetty-cc` (`state.rs`) with nothing to clear it on a `statusLine`-only tab (without hooks installed). Removed:
     `Kind::StatusLine` sends `ClientMsg::StatusLine` only, and `tests/agy.rs` verifies that a `statusLine`-only run
     with `tool_confirmation_pending: true` leaves `Attention::None`.
4. **End-to-end daemon and shell-proxy integration tests (`crates/haetty-gui/tests/agy.rs`)**:
   - `agy_hooks_statusline_switch_diffs_subagents_toolset_and_message_refusal_work_end_to_end`,
     `shell_proxy_for_agy_injects_settings_only_on_interactive_conversations_when_enabled`, and
     `agy_inside_a_claude_tab_never_alters_claude_state_and_toolset_isolates_tabs_and_home`.

Explicitly omitted from `47f7ad3`: `cli.rs` `haetty tokens` transcript reading and `app_sessions.rs` transcript-family
lookup, so nothing reads `agy`'s transcripts or `~/.gemini/antigravity-cli`.

## Four fixes from `kramers`'s review of `1160e2c` (`8ca4169`, single marker list refined)

1. **An `agy -p` run inside a Claude Code tab never alters the Claude tab's state
   (`crates/haetty-core/src/lib.rs`, `crates/haetty-proto/src/lib.rs`, `crates/haetty-gui/src/config.rs`,
   `crates/haetty-agy/src/report.rs`, `crates/haetty-daemon/src/lib.rs`, `crates/haetty-daemon/src/corrections.rs`)**:
   - `CLAUDE_CODE_ENTRYPOINT` joins `haetty_core::CHILD_MARKERS` (`[&str; 9]`, re-exported as
     `haetty_proto::CHILD_MARKERS` and used directly by `config::CHILD_MARKERS` and `haetty_agy::report::CHILD_MARKERS`,
     with unit tests asserting list equality and stripping). A haetty launched from a shell started inside Claude Code
     therefore strips `CLAUDE_CODE_ENTRYPOINT` from every spawned tab (Claude and `agy` alike), while an `agy -p`
     spawned directly by Claude Code sees the marker in `haetty-agy::report::inside_claude_code` and exits immediately
     (`{}\n` on hook stdout) without dialing the daemon.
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

## Open and unverified items (recorded, not built here)

- **Unverified**: whether `agy`'s `statusLine` `session_id` always equals the hooks' root `conversationId`
  (`translate::statusline` sets `session_id`, which updates `claude_session`).
- **Open (`s.launch_args` after proxy `agy`)**: `Sess::runs_agy` checks `reported_args(&self.launch_args).is_some()`,
  and `s.launch_args` is updated only on a proxied invocation (`roles.rs:145-150`, protected). In a shell tab that ran
  `agy` through the proxy and later starts `claude` by an explicit path skipping the proxy, `s.launch_args` keeps
  `agy`'s arguments, leaving `runs_claude` false and refusing Claude message delivery there.
- `Observe` and MCP clients still receive `agy` files, targets and patches through `GetClaude` and `GetPatches`.
- `<run_dir>/bin/agy` stays in `PATH` when `agy-status-line` is off and still reports `agy`'s conversation arguments
  (`ClaudeArgs`) so the tab is known as `agy` for message refusal, waiting notices and tab-set restore.
- The `haetty hook --agy` reporter has no separate on/off setting of its own once installed in `hooks.json`.
- `{}` as `agy`'s observe-only protojson hook output (including on early exit) comes from `agy`'s built-in hook
  contract documentation rather than a captured live `agy` window run inside haetty.
- The unit switch test in `haetty-daemon/tests/daemon.rs` on `1160e2c` is `#[cfg(windows)]` (while
  `crates/haetty-gui/tests/agy.rs` exercises `agy-status-line` off and on cross-platform, Linux execution awaits
  `kramers`).
- Whether `haetty-agy` is later re-homed onto `haetty/programs` phase 1 with a dedicated `ProgramMark` instead of
  `s.claude`, and whether at-once `agy` workers or `statusLine`-driven asks are ever enabled, await the person's
  decisions.

## Checks

Windows, below-normal priority, 2 jobs, through `tools/heavy.ps1` (`CARGO_TARGET_DIR=haetty-pw\target-agy`,
`HAETTY_TEST_TMP=C:\Users\Public\haetty-test-agy2`):

- `cargo test -p haetty-core`: unit and session tests (including `child_markers_of_a_claude_code_parent_are_not_passed_on`
  with `CLAUDE_CODE_ENTRYPOINT`) passed, 0 failed.
- `cargo test -p haetty-agy`: 18 passed, 0 failed.
- `cargo test -p haetty-daemon`: unit and integration tests passed, 0 failed.
- `cargo test -p haetty-gui --bin haetty -- tasks::tests coord::tests child_markers_are_not_passed_on worker_message_send_refuses`:
  passed, 0 failed.
- `cargo test -p haetty-gui --test agy`: 3 passed, 0 failed.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings`,
  Linux cross `cargo clippy --no-default-features -p haetty-core -p haetty-proto -p haetty-agy -p haetty-daemon -p haetty-gui --all-targets --target x86_64-unknown-linux-gnu -- -D warnings`,
  `tools/check-comments.sh`, `tools/check-protected.sh`, `tools/check-docs.py`, `tools/check-test-portability.py`, and
  `tools/stage/msg-check.sh`: clean.
- Not run: Linux full gate/tests, windowed E2E scripts (`agy.sh`, `agy.ps1`), or a live `agy` inside a haetty window.
