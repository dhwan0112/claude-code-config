# 31. Antigravity CLI (`agy`) integration: `haetty-agy`

Extends [18-other-agent-programs.md](18-other-agent-programs.md) on the person's request of 2026-12-27 ("just like
`haetty-cc`, let's build `haetty-agy` so the sidebar shows the same information as with Claude"). Moves NORTH-STAR
points 1 (the sidebar and diffs beside the chat), 3 (many agent jobs at once) and 4 (working with other tools), while
leaving every protected file in `tools/protected-paths` and wire protocol 34 untouched.

## 31.1 Verified surfaces of `agy` (`agy.exe`)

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
     `artifactDirectoryPath`, `modelName`, `lastUserInput`, `hookEventName`, `cwd`, and `rootConversationId`, which
     `agy`'s own hook guide does not list but every captured input has (2026-12-27): equal to `conversationId` in a
     top-level conversation, the starting conversation's ID in a subagent.
   - `PostToolUse` also has `result`; for `invoke_subagent` it names the child's `conversationId`, and it came before the
     child's first own event.
   - **Critical `stdout` contract**: unlike Claude Code (where observe-only hooks must emit 0 bytes on `stdout`), `agy`
     parses `stdout` strictly as protojson. An observe-only `agy` hook **must emit `{}`** (an empty JSON object) and
     exit `0`. User and workspace hooks fail open on error, logging the parse failure.
   - Subagents (`invoke_subagent`) run in the same environment (`HAETTY_SESSION_ID` inherited) with their own
     `conversationId` and their own `transcriptPath`.
4. **Files on disk**:
   - `agy` keeps transcripts and its conversation list under `~/.gemini/antigravity-cli`. haetty does not read them:
     Google's terms do not mention it. Whether that stays is the person's decision. This leaves out token totals, a subagent's record,
     `STATUS:` reports, the cache hit rate and `agy` rows in the session browser.
   - Customizations: `.agents/skills/*/SKILL.md`, `~/.agents/skills/*/SKILL.md`, `GEMINI.md`, `AGENTS.md`,
     `.agents/plugins/*/plugin.json`, `.agents/hooks.json`, `~/.gemini/config/hooks.json`, `mcp_config.json`.

## 31.2 Architecture: canonical translation in `crates/haetty-agy`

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
- **`--settings` has a switch of its own**: `agy-status-line`, off by default, for `haetty agy` tabs and the `bin/agy`
  proxy alike. Hooks work without it; with neither, an `agy` tab shows nothing but its program.
- **Only the project's `.agents`** goes into the Tools section of `agy` tabs, nothing under `~/.gemini`, nothing when
  a tab is opened directly in the home folder (`~/.agents`), and never on Claude Code tabs.
- **No cross-reporting into Claude Code tabs**: `haetty-agy::report` exits immediately with `{}` when any Claude Code
  child marker (`CLAUDECODE`, `CLAUDE_CODE_*`, `CLAUDE_PID`) is present in the environment, and the daemon also drops
  any `haetty_agy`-marked report arriving for a session that runs Claude Code (`Sess::runs_claude`), so an `agy -p`
  invoked by Claude Code never alters a Claude tab's `asking` state or releases a queued message.
- **Subagents and new conversations, without a state file**: `rootConversationId` tells a new top-level conversation
  from a subagent, and the result of `invoke_subagent` links a child to its call, role, model and worktree isolation.
  Child tool calls carry `agent_id` and map `Path` / `CommandLine` / `query`, so the sidebar's **Agents** section shows
  live tool names, targets, call counts and elapsed time.
- **No typing into `agy`**: messages between sessions go only to Claude Code. A send to a session that runs `agy` is
  refused (including when `Pick::Message` runs `Tab::send_worker_message` before `orch::send`), and one already queued
  waits. `agy` has no end-of-session hook, so after it ends in a shell tab the tab still looks idle and the text would
  reach the shell.
- **Memory only**: commands, file names and file contents from hooks live in the daemon's memory, never in a file or
  the event log.
- **File edits and diffs**:
  - Synchronous `PreToolUse` on `edit_file` and `write_file` snapshots `args.Path` (`PreSnapshot`) and translates:
    - `edit_file` (`Target`/`Replacement`, single or all occurrences) to canonical `Edit` (`replace_all: true` unless
      unique; `edit_file` in `agy` replaces every occurrence of `Target`), and `Edits: [{Target, Replacement}]` to
      `MultiEdit`.
    - `write_file` (`Content`, with `Append: true` resolved against the `PreSnapshot` base) to canonical `Write`.
  - At `PostToolUse` the daemon reuses the patch it made at `PreToolUse` as `structuredPatch`,
    feeding the sidebar's **Files** list, the **Diff overlay (`d`)**, the **Docked diff (`Ctrl+Shift+D`)**,
    **Inline diff**, and **Lessons** (`PersonEdit`).

## 31.3 Stages (split between `agy` and Claude Code)

- **Stage AGY1 (built on `windows/agy-haetty-agy`)**:
  - `crates/haetty-agy`: `settings`, `translate`, `report`, `proxy`, `launch`, `resume`, `toolset`, `setup`,
    with unit tests covering every module.
  - Daemon (`haetty-daemon`), headless (`haetty-headless`) and GUI (`haetty-gui`) wiring for direct `haetty agy` tabs,
    shell-tab `agy` proxy (`<run_dir>/bin/agy` and `agy.exe`), `hook --agy`, `statusline --agy`, `GetToolset`, and
    tab-set `--resume` restore.
  - Code docs (`docs/code/haetty-agy.md`), design doc, CHANGELOG and Windows history record.
- **Stage AGY2 (built on `windows/agy-haetty-agy-step3`)**:
  - Orchestrator `worker-command = agy ...` support in `tasks.rs` and `coord.rs`: `tasks::at_once_allowed` accepts
    plain `agy` (`--model`, `--effort`, `--approval-mode default|plan`) while holding bypass flags (`--yolo`,
    `--no-sandbox`, `--bypass-sandbox`, `--approval-mode` other than `default`/`plan`, `--sandbox=false`), and
    `coord::worker_env` strips `HAETTY_AGY_SETTINGS`, `HAETTY_AGY_PROXIED` and inherited `HAETTY_AGY_STATUS_LINE`
    before applying the config's `agy-status-line`.
  - `haetty_agy::resume::without_resume` strips `--resume`, `-r`, `--conversation`, `-c` and `--continue` when saving
    an `agy` tab's base arguments in `app.rs`.
  - `haetty-agy::report` forwards `tool_confirmation_pending` (`toolConfirmationPending`) on `statusLine` payloads as a
    `PermissionRequest` hook so `Attention::Ask` lights up when `agy` reports a pending confirmation.
- **Stage AGY3 (daemon/proxy E2E built on `windows/agy-haetty-agy-step3`; windowed scripts open)**:
  - End-to-end daemon/CLI integration test `crates/haetty-gui/tests/agy.rs` (fake `agy` exercising `hook --agy-hooks`
    `--print` / `--install` / `--uninstall`, `agy-status-line` default-off and enabled `--settings` injection,
    `hook --agy` `{}` stdout, `statusline --agy` with `tool_confirmation_pending`, in-memory `edit_file` diff view with
    no `agy-session-*.json` state file, `rootConversationId` top-level conversation switch and `invoke_subagent` sidebar
    tree, project-`.agents`-only `GetToolset`, idle-`agy` message-send refusal, and `bin/agy` shell proxy rules).
  - Windowed E2E scripts `scripts/e2e/agy.sh` (registered in `run-all.sh` on `kramers`) and
    `scripts/e2e/windows/agy.ps1` (quiet desktop) remain open.
- **Stage AGY4 (for Claude Code / `kramers` + person's review)**:
  - With the person's approval, add `crates/haetty-agy/src/report.rs`, `crates/haetty-agy/src/settings.rs` and
    `crates/haetty-agy/src/proxy.rs` to `tools/protected-paths` in a standalone `"protected area, approved (...)"`
    commit.
  - Run full Linux `scripts/gate.sh`, `tools/check-range.sh --tip-only`, and `scripts/e2e/run-all.sh` on `kramers`,
    and merge into `main`.
