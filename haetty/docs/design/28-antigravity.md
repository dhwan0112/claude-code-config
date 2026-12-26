# 28. Antigravity CLI (`agy`) integration: `haetty-agy`

Extends [18-other-agent-programs.md](18-other-agent-programs.md) on the person's request of 2026-12-27 ("just like
`haetty-cc`, let's build `haetty-agy` so the sidebar shows the same information as with Claude"). Moves NORTH-STAR
points 1 (the sidebar and diffs beside the chat), 3 (many agent jobs at once) and 4 (working with other tools), while
leaving every protected file in `tools/protected-paths` and wire protocol 34 untouched.

## 28.1 Verified surfaces of `agy` (`agy.exe`)

Measured directly against the installed `agy` CLI and its built-in customization contracts on 2026-12-27:

1. **Command line (`agy --help`)**:
   - Interactive conversation by default (`agy`, `agy -i`, `agy --model ...`, `agy --effort ...`).
   - Session-only settings override (never written to disk): `--settings <JSON-or-file>`, taking `settings.json` keys.
   - Resuming a conversation: `--resume <ID>` (aliases `-r`, `--conversation`), or `-c` / `--continue`.
   - Non-interactive / non-TUI flags: `-p`, `--print`, `--prompt`, `--hub`, `--version`, `--help`.
   - Non-conversation subcommands (first positional word): `acp`, `agent`, `agents`, `agentview`, `changelog`,
     `conversations`, `help`, `install`, `login`, `logout`, `mcp`, `mic-serve`, `models`, `plugin`, `plugins`,
     `remote-control`, `server`, `update`, `usage`.
2. **Status line (`settings.json` / `--settings` key `statusLine`)**:
   - Shape:
     ```json
     {
       "statusLine": {
         "type": "command",
         "command": "<exe> statusline --agy",
         "enabled": true,
         "padding": 0,
         "stack_with_default": false
       }
     }
     ```
   - `agy` invokes `command` at most once every 300 ms on state changes (5 s timeout; 30 consecutive failures disable
     it for the session) and pipes JSON to `stdin`:
     ```json
     {
       "cwd": "/path/to/workspace",
       "session_id": "c5d87e54-3006-41f0-9c6e-23e9f12a4379",
       "model": { "id": "Gemini Carbon (Medium)", "display_name": "Gemini Carbon (Medium)" },
       "context_window": {
         "used_percentage": 42,
         "total_input_tokens": 12500,
         "context_window_size": 524288
       },
       "cost": { "estimated": 0.0142 }
     }
     ```
3. **Lifecycle hooks (`hooks.json`)**:
   - Discovered from `.agents/hooks.json` (workspace), `~/.gemini/config/hooks.json` (user), and `<plugin>/hooks.json`
     (installed plugins). Hooks are not loaded from `settings.json`.
   - Events: `SessionStart` (flat), `PreInvocation` (flat; `invocationNum == 0` is the start of a user turn, `> 0` a
     follow-up model call after tool results), `PreToolUse` (grouped by `matcher` regex; `toolCall: { id, name, args }`),
     `PostToolUse` (grouped by `matcher`; `toolCall`, optional `error`), `PostInvocation` (flat), `Stop` (flat;
     `terminationReason`, `fullyIdle`, `continuationActive`, `error`).
   - Common `stdin` fields on every hook (camelCase protojson): `conversationId`, `workspacePaths`, `transcriptPath`,
     `artifactDirectoryPath`, `modelName`, `lastUserInput`, `hookEventName`, `cwd`.
   - **Critical `stdout` contract**: unlike Claude Code (where observe-only hooks must emit 0 bytes on `stdout`), `agy`
     parses `stdout` strictly as protojson. An observe-only `agy` hook **must emit `{}`** (an empty JSON object) and
     exit `0`. User and workspace hooks fail open on error, logging the parse failure.
   - Subagents (`invoke_subagent`) run in the same environment (`HAETTY_SESSION_ID` inherited) with their own
     `conversationId` and their own `transcriptPath`.
4. **Transcripts and customizations on disk**:
   - Conversation and subagent transcripts:
     `~/.gemini/antigravity-cli/brain/<conversationId>/.system_generated/logs/transcript.jsonl`.
   - Lines are JSON objects with `step_index`, `source`, `type` (`USER_INPUT`, `PLANNER_RESPONSE`, `GENERIC`),
     `status`, `created_at` (RFC 3339 UTC), `model`, `input_tokens`, `cache_read_tokens`, `output_tokens`, `content`,
     and `tool_calls: [{ name, args }]`. User prompts sit inside `<USER_REQUEST>...</USER_REQUEST>`.
   - Customizations: `.agents/skills/*/SKILL.md`, `~/.agents/skills/*/SKILL.md`, `GEMINI.md`, `AGENTS.md`,
     `.agents/plugins/*/plugin.json`, `.agents/hooks.json`, `~/.gemini/config/hooks.json`, `mcp_config.json`.

## 28.2 Architecture: canonical translation in `crates/haetty-agy`

Rather than duplicating `ClaudeInfo`, wire messages, or GUI views—or touching protected files (`roles.rs`,
`haetty-cc/src/{report,state,settings,proxy}.rs`)—`haetty-agy` translates `agy`'s surfaces into the daemon's existing
`Role::Report` messages (`ClientMsg::Hook`, `ClientMsg::StatusLine`, `ClientMsg::ClaudeArgs`) and read-only daemon
queries:

- **No wire protocol change**: protocol stays 34.
- **Protected boundaries preserved**:
  - `haetty-cc/src/report.rs` stays untouched (0 bytes on `stdout` for Claude Code). `haetty-agy::report` handles
    `haetty hook --agy <EVENT>` (and `haetty-headless agy-hook <EVENT>` on Windows), always writing `{}\n` on `stdout`
    and exiting `0`, even outside a haetty session or without a daemon.
  - No credential, token, API key, header or command-line secret is ever read, stored or logged; `haetty_cc::edit::looks_secret`
    and the 2 MiB snapshot cap apply unchanged to `edit_file` and `write_file`.
  - `~/.gemini/config/hooks.json` is never modified silently: `haetty hook --agy-hooks [--print | --install | --uninstall]`
    prints the exact JSON by default and writes only on explicit `--install` (with a `.bak` backup), matching the user
    settings rule in `CLAUDE.md`.
- **Per-session subagent & turn tracker (`<run_dir>/agy-session-<sid>.json`)**:
  - Records the tab's root `conversationId` on first sight. Any later hook in the same `HAETTY_SESSION_ID` carrying a
    different `conversationId` is a child subagent:
    - Parent `PreToolUse` on `invoke_subagent` queues `(call_id, TypeName, Role, Model, worktree)`.
    - Child first sight emits `SubagentStart` + synthetic parent `Agent` `PostToolUse` linking `agentId` to the parent
      call so `Agents::hook` builds the full tree with role, type, model and worktree isolation.
    - Child tool calls attach `agent_id` and map `Path` / `CommandLine` / `query` so the sidebar's **Agents** section
      shows live tool names, targets, call counts and elapsed time.
    - Child `Stop` reads the subagent's last `PLANNER_RESPONSE` (for any `STATUS:` report) and emits `SubagentStop`.
  - Pressing `Enter` on an `agy` subagent row in the sidebar opens `AgentView`, reading the subagent's
    `brain/<agent_id>/.system_generated/logs/transcript.jsonl`.
- **File edits and diffs**:
  - Synchronous `PreToolUse` on `edit_file` and `write_file` snapshots `args.Path` (`PreSnapshot`) and translates:
    - `edit_file` (`Target`/`Replacement`, single or all occurrences) to canonical `Edit` (`replace_all: true` unless
      unique; `edit_file` in `agy` replaces every occurrence of `Target`), and `Edits: [{Target, Replacement}]` to
      `MultiEdit`.
    - `write_file` (`Content`, with `Append: true` resolved against the `PreSnapshot` base) to canonical `Write`.
  - `PostToolUse` attaches `structuredPatch` computed via `haetty_cc::patch::hunks_of`, feeding the sidebar's **Files**
    list, the **Diff overlay (`d`)**, the **Docked diff (`Ctrl+Shift+D`)**, **Inline diff**, and **Lessons**
    (`PersonEdit`).

## 28.3 Stages

- **Stage AGY1 (built on `windows/agy-haetty-agy`)**:
  - `crates/haetty-agy`: `settings`, `translate`, `report`, `proxy`, `launch`, `resume`, `transcript`, `convo`,
    `toolset`, `setup`, with unit tests covering every module.
  - Daemon (`haetty-daemon`), headless (`haetty-headless`) and GUI (`haetty-gui`) wiring for direct `haetty agy` tabs,
    shell-tab `agy` proxy (`<run_dir>/bin/agy` and `agy.exe`), `hook --agy`, `statusline --agy`, `AgentView` on `agy`
    subagent transcripts, `GetTokens`, `GetToolset`, `ListConversations`, and tab-set `--resume` restore.
- **Stage AGY2 (built on `windows/agy-haetty-agy`)**:
  - Session browser (`app_sessions.rs` and `app_remote.rs`) opening/resuming `agy` rows directly with `agy --resume <ID>`
    (matching transcript family against saved tabs and `worker-command`), showing the last `write_file`/`edit_file`
    change on `d` (`haetty_agy::convo::last_change`), and showing a polite hint on `f` (`--fork-session` is Claude
    Code-only).
  - Orchestrator `worker-command = agy ...` support in `tasks.rs` and `coord.rs` (`at_once_allowed` accepts `agy` while
    refusing `--yolo`, `--no-sandbox`, `--bypass-sandbox`, `--approval-mode` other than `default`/`plan`, and
    `--sandbox=false`; `worker_env` strips `HAETTY_AGY_SETTINGS` and `HAETTY_AGY_PROXIED`).
  - `haetty tokens` (`cli.rs`) reading `agy` `transcript.jsonl` files (`haetty_agy::transcript::analyze_reader`) and
    including `brain/` in its newest-transcript lookup.
- **Stage AGY3 (built on `windows/agy-haetty-agy`)**:
  - End-to-end daemon and CLI integration suite `crates/haetty-gui/tests/agy.rs`: verifies `--agy-hooks`
    print/install/uninstall in an isolated home, daemon `--settings` injection, `hook --agy` `{}\n` stdout and exit 0,
    `statusline --agy` updating context and cost, `edit_file` diff and patch hunks, `invoke_subagent` sidebar tree,
    root `Stop` `STATUS: verified` worker reports, `GetTokens`, `GetToolset`, `ListConversations`, `haetty tokens`, and
    shell-tab `agy` proxy gating.
- **Stage AGY4 (for `kramers` + person's review before merging into `main`)**:
  - With the person's approval, add `crates/haetty-agy/src/report.rs`, `crates/haetty-agy/src/settings.rs` and
    `crates/haetty-agy/src/proxy.rs` to `tools/protected-paths` in a standalone `"protected area, approved (...)"`
    commit.
  - Run full Linux `scripts/gate.sh`, `tools/check-range.sh --tip-only`, and `scripts/e2e/run-all.sh` on `kramers`,
    and merge into `main`.
