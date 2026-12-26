# Stages AGY1–AGY3 on Windows: `haetty-agy` crate and full `agy` integration (2026-12-27)

Moves NORTH-STAR points 1 (the sidebar and side-by-side diffs beside the chat), 3 (many agent jobs at once) and 4
(working with other tools). Design: [../design/28-antigravity.md](../design/28-antigravity.md). Branch:
`windows/agy-haetty-agy` in dedicated worktree `wt-agy`, branched from `origin/main` `bec3449`.

## Request and scope

The person asked on 2026-12-27 to run Antigravity CLI (`agy`) alongside Claude Code in haetty with the same sidebar
information, building a dedicated `haetty-agy` crate ("just like `haetty-cc`, let's make `haetty-agy`") on a separate
`windows/agy-*` branch and worktree without touching protected areas or other worktrees (`wt-kc1` left read-only), and
handing off heavy follow-up stages to Claude Code (`cc`).

## What was built (AGY1)

1. **`docs/design/28-antigravity.md` and `docs/DESIGN.md` (§28)**:
   - Numbered §28 (`28-antigravity.md`) so it does not collide with `21`–`27` reserved across `kramers`'s `0.14.0`
     branch table (`tabwidth`, `layout`, `orch`, `rd1`, `sysbar`, and `keychain`).
   - Documented `agy`'s verified CLI flags (`--settings`, `--resume`, `-p`/`--print`, subcommands), `statusLine`
     `stdin` JSON (`session_id`, `model`, `context_window`, `cost.estimated`), `hooks.json` protojson contract (`{}`
     required on `stdout`), subagent `conversationId` inheritance, and `brain/<id>/.system_generated/logs/transcript.jsonl`
     records.
2. **`crates/haetty-agy` (`docs/code/haetty-agy.md`)**:
   - `settings`: `is_agy`, `is_agent_program`, `statusLine` `--settings` JSON builder and merger, `hooks.json`
     `"haetty"` block builder/merger/remover, Windows `haetty-headless.exe` preference for hook commands.
   - `translate`: `SessionTrack` (`root_id`, `transcript_path`, pending `invoke_subagent` calls, child subagents,
     `edit_bases`), canonical translation of `SessionStart`, `PreInvocation` (`invocationNum == 0` →
     `UserPromptSubmit`), `PreToolUse` / `PostToolUse` (`edit_file` → `Edit`/`MultiEdit`, `write_file` → `Write` with
     `PreSnapshot` and `structuredPatch` hunks, `invoke_subagent` + child `conversationId`s → `SubagentStart` /
     `Agent` / `SubagentStop`), `Stop` (`last_assistant_message` tail read for `STATUS:` reports, `fullyIdle`
     background flag), and `statusline` (`cost.estimated`, model/effort split, transcript cache hit ratio).
   - `report`: `haetty hook --agy EVENT` / `haetty-headless agy-hook EVENT` (always printing `{}\n` on `stdout`, exit
     `0`, 250 ms sync / 1000 ms deadline, never starting a daemon) and `statusline --agy`.
   - `proxy`, `launch`, `resume`: shell-tab `agy` proxy, argument filtering for `--resume`, `Places` isolation (honours
     `HAETTY_AGY_DIR` and isolates beside `CLAUDE_CONFIG_DIR` in tests so real `~/.gemini` and `~/.agents` are never
     read during haetty test runs), subagent transcript lookup.
   - `transcript`, `convo`, `toolset`, `setup`: `agy` `transcript.jsonl` token `Tracker` and `AgentView` record parser,
     incremental `brain/` conversation indexer, `.agents` skills/plugins/hooks/MCP name scanner, and
     `haetty hook --agy-hooks [--print | --install | --uninstall]`.
3. **Daemon, headless and GUI wiring**:
   - `haetty-daemon`: direct `haetty agy` `--settings` injection (`agy_args`), shell-tab `agy` / `agy.exe` proxy binary
     in `<run_dir>/bin` (`HAETTY_AGY_SETTINGS`), cleanup of `agy-settings-*.json` and `agy-session-*.json`, and
     `queries.rs` integration for `ListConversations`, `GetToolset` and `GetTokens`.
   - `haetty-headless` and `haetty-gui`: `agy` `argv0` and `agy-proxy` dispatch, `hook --agy` / `hook --agy-hooks` /
     `statusline --agy`, integrated tab layout/status-row reservation, `AgentView` support for `agy` subagent
     transcripts, `convos.rs` refresh, `fgproc.rs` foreground check, and `tabsets.rs` `agy --resume` restore.

## Choices made

- **Canonical translation instead of wire or protected-area edits**: translating `agy` hooks and status-line JSON into
  the daemon's existing `Role::Report` messages keeps wire protocol 34 unchanged and leaves all nine entries in
  `tools/protected-paths` (`roles.rs`, `haetty-cc/src/{report,state,settings,proxy}.rs`, `DESIGN §2`, reference frames,
  installers) completely untouched.
- **`agy` is not added to `SUBCOMMANDS`**: keeping `"agy"` out of `haetty-gui`'s reserved subcommand table allows
  `haetty agy` to open a window running `agy`, matching `haetty claude`; hook setup lives under
  `haetty hook --agy-hooks`.
- **No automatic write to `~/.gemini/config/hooks.json`**: `agy` loads `statusLine` from `--settings` per session,
  whereas lifecycle hooks come from `hooks.json`. Following `CLAUDE.md`'s user-settings rule, `--agy-hooks` prints by
  default and writes only on explicit `--install` with a `.bak` backup.
- **Test isolation**: when `CLAUDE_CONFIG_DIR` is set (as in `crates/haetty-daemon/tests/queries.rs`), `haetty_agy::resume::Places`
  anchors `.gemini` and `.agents` under `CLAUDE_CONFIG_DIR`'s parent folder rather than `USERPROFILE`/`HOME`, so
  existing tests see deterministic empty directories unless they populate them.

## What was built (AGY2 & AGY3)

4. **AGY2 — Session Browser, `worker-command = agy`, and `haetty tokens`**:
   - `app_sessions.rs` and `app_remote.rs`: pressing `Enter` on an `agy` conversation opens `agy --resume <ID>` (matching
     the transcript's agent family against closed tabs and `worker-command` so Claude Code conversations still open
     `claude` even when `worker-command = agy`, and vice versa); `d` reconstructs the last `write_file` / `edit_file`
     diff via `haetty_agy::convo::last_change`; `f` explains that `agy` has no `--fork-session` flag.
   - `tasks.rs` and `coord.rs`: `at_once_allowed` accepts `agy` while refusing `--yolo`, `--no-sandbox`,
     `--bypass-sandbox`, `--approval-mode` other than `default`/`plan`, and `--sandbox=false`; `worker_env` strips
     `HAETTY_AGY_SETTINGS` and `HAETTY_AGY_PROXIED`.
   - `cli.rs` and `haetty_agy::transcript::analyze_reader`: `haetty tokens` analyzes `agy` `transcript.jsonl` files and
     includes `brain/` in its newest-transcript lookup.
5. **AGY3 — End-to-end integration tests (`crates/haetty-gui/tests/agy.rs`)**:
   - Exercises `--agy-hooks` (`--print`, `--install`, `--uninstall`), daemon `--settings` injection, `hook --agy`
     exiting `0` with `{}\n` on `stdout`, `statusline --agy`, `edit_file` diff and patch hunks, `invoke_subagent` +
     child `conversationId` sidebar tree, root `Stop` `STATUS: verified` worker reports, `GetTokens`, `GetToolset`,
     `ListConversations`, `haetty tokens`, and shell-tab `agy` proxy gating against a real `haetty daemon`.

## Remaining before merge (`AGY4`, for `kramers` + person's review)

- Ask the person to approve adding `crates/haetty-agy/src/report.rs`, `crates/haetty-agy/src/settings.rs` and
  `crates/haetty-agy/src/proxy.rs` to `tools/protected-paths` in a standalone `"protected area, approved (...)"`
  commit.
- On `kramers`: fetch `windows/agy-haetty-agy`, run `scripts/gate.sh`, `tools/check-range.sh --tip-only`, and
  `scripts/e2e/run-all.sh`, and merge into `main`.
