# `haetty-agy` Step 3: worker hygiene and transcript-free end-to-end tests (Windows, 2026-12-27)

Moves NORTH-STAR points 1 (the sidebar and diffs beside the chat), 3 (many agent jobs at once) and 4 (working with
other tools). Branch `windows/agy-haetty-agy-step3`, from `windows/2026-12-27-agy-fix` `1160e2c` in dedicated worktree
`wt-agy2` (Decision 1 step 3). Protected areas are not touched; wire protocol 34 stays; nothing under `~/.gemini` is
read.

## What was carried onto `windows/2026-12-27-agy-fix`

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
   - `agy_hooks_statusline_switch_diffs_subagents_toolset_and_message_refusal_work_end_to_end`: exercises
     `haetty hook --agy-hooks` (`--print` touches nothing on disk, `--install` / `--uninstall` inside an isolated test
     home), `agy-status-line` off by default (no `--settings` added) and enabled (`--settings` added with `statusline
     --agy`), `hook --agy` `{}\n` stdout contract, `statusline --agy` model/effort/context/cost and
     `tool_confirmation_pending` → `Attention::Ask`, in-memory `edit_file` diff (`GetEdit`, `patches`) with zero
     `agy-session-*.json` files on disk, `rootConversationId` subagent tree (`invoke_subagent` result linking child role
     and worktree flag) and second top-level conversation switch in the same tab, idle-`agy` `send_message` refusal, and
     `Query::GetToolset` reading only the workspace `.agents` while ignoring `~/.gemini` and `~/.agents`.
   - `shell_proxy_for_agy_injects_settings_only_on_interactive_conversations_when_enabled`: exercises the `<run_dir>/bin/agy`
     proxy with `HAETTY_AGY_SETTINGS` unset (`agy-status-line` off) and set across interactive TTY conversations,
     non-conversation flags/subcommands (`--version`, `models`, `-p`), and non-TTY invocations.

Explicitly omitted from `47f7ad3`: `cli.rs` `haetty tokens` transcript reading and `app_sessions.rs` transcript-family
lookup, so nothing reads `agy`'s transcripts or `~/.gemini/antigravity-cli`.

## Checks

Windows, below-normal priority, 2 jobs, through `tools/heavy.ps1` (`CARGO_TARGET_DIR=haetty-pw\target-agy`,
`HAETTY_TEST_TMP=C:\Users\Public\haetty-test-agy2`):

- `cargo test -p haetty-agy`: 17 passed, 0 failed.
- `cargo test -p haetty-gui --bin haetty -- tasks::tests coord::tests`: passed, 0 failed.
- `cargo test -p haetty-gui --test agy`: 2 passed, 0 failed.
- `cargo fmt --all -- --check`, `cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings`, Linux cross
  `cargo clippy --no-default-features -p haetty-agy -p haetty-daemon -p haetty-gui --all-targets --target x86_64-unknown-linux-gnu -- -D warnings`,
  `tools/check-comments.sh`, `tools/check-protected.sh`, `tools/check-docs.py`, `tools/check-test-portability.py`, and
  `tools/stage/msg-check.sh`: clean.
- Not run: Linux full gate/tests, windowed E2E scripts (`agy.sh`, `agy.ps1`), or a live `agy` inside a haetty window.
