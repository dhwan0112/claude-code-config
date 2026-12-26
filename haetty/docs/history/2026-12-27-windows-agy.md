# Stage AGY1 on Windows: `haetty-agy` crate and sidebar integration (2026-12-27)

Moves NORTH-STAR points 1 (the sidebar and side-by-side diffs beside the chat), 3 (many agent jobs at once) and 4
(working with other tools). Design: [../design/31-antigravity.md](../design/31-antigravity.md). Branch:
`windows/agy-haetty-agy` in dedicated worktree `wt-agy`, branched from `origin/main` `bec3449`.

Later the same day [2026-12-27-windows-agy-fix.md](2026-12-27-windows-agy-fix.md) removed what this record says about
`SessionTrack`, `agy-session-*.json`, `transcript`, `convo`, `AgentView`, `GetTokens` and `ListConversations`.

## Request and scope

The person asked on 2026-12-27 to run Antigravity CLI (`agy`) alongside Claude Code in haetty with the same sidebar
information, building a dedicated `haetty-agy` crate ("just like `haetty-cc`, let's make `haetty-agy`") on a separate
`windows/agy-*` branch and worktree without touching protected areas or other worktrees (`wt-kc1` left read-only), and
handing off heavy follow-up stages to Claude Code (`cc`).

## What was built (AGY1)

1. **`docs/design/31-antigravity.md` and `docs/DESIGN.md` (§31)**:
   - Documented `agy`'s verified CLI flags (`--settings`, `--resume`, `-p`/`--print`, subcommands), `statusLine`
     `stdin` JSON (`session_id`, `model`, `context_window`, `cost.estimated`), `hooks.json` protojson contract (`{}`
     required on `stdout`), subagent `conversationId` inheritance, and `brain/<id>/.system_generated/logs/transcript.jsonl`
     records.
   - Split the work into stages AGY1 (built here) and AGY2–AGY4 (handed off below).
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

## Hand-off for Claude Code / `kramers` (Stages AGY2–AGY4)

1. **AGY2 — Session Browser open & Orchestrator `worker-command = agy`**:
   - In `crates/haetty-gui/src/app_sessions.rs`, detect conversations whose `conv.path` satisfies
     `haetty_agy::resume::is_agy_transcript(&conv.path)` when pressing `Enter` to open/resume: launch `agy --resume ID`
     (with saved `agy` flags) instead of `claude --resume ID`, and show a polite hint on `f` (`--fork-session` is
     Claude Code-only).
   - In `crates/haetty-gui/src/tasks.rs` and `coord.rs`, allow `worker-command = agy ...` (`haetty_agy::settings::is_agent_program`),
     passing `--model` and `--effort` flags (`agy` uses the same two flag names).
   - In `crates/haetty-gui/src/cli.rs` (`haetty tokens`), fall back to `haetty_agy::transcript::analyze_str` when
     `haetty_agy::transcript::is_agy_jsonl` holds on an explicit path.
2. **AGY3 — Integration & Windowed E2E tests**:
   - Add `crates/haetty-gui/tests/agy.rs` testing a fake `agy` binary end to end through `haetty daemon`: shell-tab
     proxy `--settings` injection, `haetty hook --agy` `{}` stdout output and exit 0, `statusline --agy` updating model
     / effort / context / cost, `edit_file` populating `GetClaude` files + `GetEdit` + `GetPatches`, and
     `invoke_subagent` + child `conversationId` populating the `Agents` tree.
   - Add `scripts/e2e/agy.sh` (Xvfb, wired into `scripts/e2e/run-all.sh`) and `scripts/e2e/windows/agy.ps1` (quiet
     desktop).
   - Check whether `agy` exposes a live permission-prompt field in `statusLine` or local server state to set
     `Attention::Ask` and `input_held` without scraping.
3. **AGY4 — Protected-paths review & Linux merge on `kramers`**:
   - Ask the person to approve adding `crates/haetty-agy/src/report.rs`, `crates/haetty-agy/src/settings.rs` and
     `crates/haetty-agy/src/proxy.rs` to `tools/protected-paths` in a dedicated `"protected area, approved (...)"`
     commit.
   - On `kramers`: fetch `windows/agy-haetty-agy`, run `scripts/gate.sh`, `tools/check-range.sh --tip-only`, and
     `scripts/e2e/run-all.sh`, and merge into `main`.
