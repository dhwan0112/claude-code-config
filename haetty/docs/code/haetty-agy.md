## haetty-agy

Antigravity CLI (`agy`) integration (`docs/design/31-antigravity.md`): `--settings` `statusLine` injection, the
`hook --agy` and `statusline --agy` reporters, canonical event translation into `haetty-cc`'s session state, and
`.agents` toolset scanning. No GUI code; used by the daemon, `haetty-headless` and `haetty-gui`.

Nothing in the crate opens a file under `~/.gemini/antigravity-cli` (`agy`'s transcripts and conversation list), and
nothing it learns from a hook is written to disk.

`json` is `haetty-json` re-exported (`pub use haetty_json as json;`).

### `crates/haetty-agy/src/launch.rs`

The arguments an `agy` typed in a shell tab was started with, kept for resuming (`agy ARGS --resume ID`).

- `kept`: keeps session flags (`--model`, `--effort`, `--mode`, `--sandbox`, `--add-dir`, `--agent`, `--project`, …)
  and drops one-run flags (`--resume`, `-r`, `--conversation`, `-c`, `--continue`, `--settings`, `-p`, `--print`,
  `--prompt`, `-i`, `--prompt-interactive`, `--hub`) and values matching `haetty_cc::launch::looks_secret`.
- `reported` puts `agy` before the kept arguments; `reported_args` gives them back and is `None` for `claude`'s, which
  never start with a program name. A saved shell tab is resumed as `agy` on this mark alone.
- `resume_line` / `resume_line_for`: quotes `agy ARGS --resume ID` for POSIX shells, `cmd.exe`, Windows PowerShell 5.1
  and PowerShell 7 through `haetty_cc::launch::LineShell`.

### `crates/haetty-agy/src/lib.rs`

The crate root; re-exports `haetty_json` and the eight modules.

### `crates/haetty-agy/src/proxy.rs`

The `agy` proxy (`<run dir>/bin/agy` on Unix, `agy.exe` via `haetty-headless.exe` on Windows): `agy` typed in a shell
tab becomes an integrated agent tab.

- `SETTINGS_ENV` (`HAETTY_AGY_SETTINGS`), `PROXIED_ENV` (`HAETTY_AGY_PROXIED`), `SUBCOMMAND` (`agy-proxy`).
- `decide` tells a conversation from other runs: not one when already proxied, stdout is not a terminal,
  a non-interactive flag (`-p`, `--print`, `--prompt`, `--hub`, `--version`, `--help`) is present before `--`, or the
  first positional word is in `NOT_CONVERSATION` (`acp`, `agent`, `agents`, `agentview`, `changelog`, `conversations`,
  `help`, `install`, `login`, `logout`, `mcp`, `mic-serve`, `models`, `plugin`, `plugins`, `remote-control`, `server`,
  `update`, `usage`).
- `HAETTY_AGY_SETTINGS` is empty unless `agy-status-line` is on; the arguments then pass unchanged.
- `with_settings` merges any user `--settings` with the session's `agy-settings-<id>.json` into a private per-PID file
  `agy-settings-<id>-p<pid>.json` and puts `--settings FILE` first.
- `report_args` sends `ClientMsg::ClaudeArgs` (`Role::Report`) for a conversation, with or without the
  status line, so tab sets can resume with its flags and the tab is known as `agy`.

### `crates/haetty-agy/src/report.rs`

`haetty hook --agy EVENT` (`haetty-headless agy-hook EVENT`) and `haetty statusline --agy`
(`haetty-headless agy-statusline`).

- **Hook output rule (`finish_hook`)**: `agy` parses hook `stdout` strictly as protojson, so every `Kind::Hook` path—
  outside a haetty tab, without a daemon, on bad JSON or past the deadline—writes `{}\n` to `stdout` and exits `0`.
  `Kind::StatusLine` writes nothing to `stdout` and exits `0`.
- `panic` hook is empty (nothing written to `stderr`). Never starts a daemon.
- `SYNC_DEADLINE` (250 ms) bounds `PreToolUse` (with `SNAPSHOT_BUDGET` 150 ms for `translate::snapshot_for` on
  `edit_file` and `write_file`); `DEADLINE` (1000 ms) bounds all other hooks and the status line.
- `inside_claude_code`: checks the shared `haetty_proto::CHILD_MARKERS` list (`report::CHILD_MARKERS`, stripped at tab
  spawn by `haetty-core` and `config::child_env`, including `CLAUDE_CODE_ENTRYPOINT`) and exits immediately (writing
  `{}\n` for hooks) when any marker is non-empty, so an `agy -p` run inside a Claude Code tab sends nothing to the
  daemon (the daemon also refuses `haetty_agy` payloads on `Sess::runs_claude` sessions).
- `Kind::StatusLine` sends `ClientMsg::StatusLine` only and never emits a synthetic `PermissionRequest` ask (a
  status-line-only tab has no hook to clear `asking`).
- Keeps no state between two hooks: each event is translated from its own input. The daemon still sweeps
  `<run_dir>/agy-session-*.json` at its start, which builds before 2026-12-27's fix wrote.

### `crates/haetty-agy/src/resume.rs`

The hooks folder and `--resume` helpers for `agy` conversations.

- `config_dir`: the folder of `agy`'s `hooks.json`, used by `setup.rs` only: `config` beside `HAETTY_AGY_DIR` when set;
  else `.gemini/config` beside `CLAUDE_CONFIG_DIR` (isolated test runs); else `~/.gemini/config` (`USERPROFILE` on
  Windows, `HOME` on Unix).
- `without_resume`: strips prior `--resume`, `-r`, `--conversation`, `--continue` and `-c` options when saving an `agy`
  tab's base arguments.
- `resume_args`: calls `without_resume` and appends `--resume ID`.

### `crates/haetty-agy/src/settings.rs`

The `--settings` JSON given to `agy` tabs and the `hooks.json` entry for `agy`'s lifecycle hooks.

- `STATUS_LINE_ENV` (`HAETTY_AGY_STATUS_LINE`): the `agy-status-line` setting (off by default) on its way to the daemon,
  in `CreateSpec.env`, so the protocol stays. `set_status_line` drops an inherited value and sets it only when the
  setting is on; `wants_status_line` is the daemon's check before it writes `agy-settings-<id>.json`.
- `is_agy`: matches `agy`, `agy.exe`, `agy.cmd`, `agy.bat`. `is_agent_program`: `is_claude || is_agy`.
- `ours(statusline_exe)`: sets `statusLine` (`type: "command"`, `command: "<exe> statusline --agy"`, `enabled: true`,
  `padding: 0`, `stack_with_default: false`).
- `merge`: keeps every user `--settings` key except `statusLine` (which returns a warning).
- `preferred_hook_exe`: on Windows prefers `haetty-headless.exe` beside `haetty.exe` (console subsystem) for hook
  commands (`agy-hook EVENT`); elsewhere `<haetty> hook --agy EVENT`.
- `hook_block`, `merge_hooks`, `remove_hooks`: build, insert or remove the `"haetty"` block in `hooks.json`
  (`SessionStart`, `PreInvocation`, `Stop` flat; `PreToolUse`, `PostToolUse` grouped under `matcher: ".*"`) without
  disturbing any other named hook.

### `crates/haetty-agy/src/setup.rs`

`haetty hook --agy-hooks [--print | --install | --uninstall]`.

- `--print` (default) outputs the merged `~/.gemini/config/hooks.json` without touching disk.
- `--install` backs up an existing `hooks.json` to `hooks.json.bak` and writes the merged file atomically.
- `--uninstall` backs up `hooks.json` and removes only the `"haetty"` key.
- Refuses to touch a real `~/.gemini/config` when `HAETTY_TEST_TMP` or `HAETTY_RUN` is set without an isolated
  `HAETTY_AGY_DIR` or `CLAUDE_CONFIG_DIR`.

### `crates/haetty-agy/src/toolset.rs`

Reads `agy` customizations for an `agy` tab's folder into `haetty_proto::query::Toolset` (`Query::GetToolset`):
`.agents/skills/*/SKILL.md`, `.agents/plugins/*/plugin.json`, active hook event names in `.agents/hooks.json`, and MCP
server names and transports from `.agents/mcp_config.json`, from the tab's folder up to the project's root, skipping
any directory matching the user's home folder (`HOME` / `USERPROFILE`) so opening a tab in `~` never reads `~/.agents`.
Reads nothing under `~/.gemini`, and is never merged into non-`agy` tabs. Keeps no command lines, URLs, headers or
environment values.

### `crates/haetty-agy/src/translate.rs`

Pure translation from `agy` hook and `statusLine` JSON into the canonical `Hook` events and `StatusLine` JSON consumed
by `haetty_cc::Claude`.

- `Speaker`: who an event is from. `conversationId == rootConversationId` is a top-level conversation, so a second one
  in the same tab is a new session; a different `rootConversationId` makes it a subagent. Input without
  `rootConversationId` counts as top-level.
- Only top-level events carry `session_id`; a subagent's carry `agent_id`, so a late event of an old conversation's
  subagent does not switch the tab back.
- Root `PreInvocation` with `invocationNum == 0` becomes `UserPromptSubmit`; root `Stop` becomes `Stop` (or
  `StopFailure` on `terminationReason == "ERROR"`), with `background_tasks` when `fullyIdle == false`. No event has a
  `transcript_path` or `last_assistant_message`, so `STATUS:` reports of `agy` workers are not shown.
- `invoke_subagent`: `PreToolUse` becomes the `Agent` call; `PostToolUse` reads each `conversationId` in `result` and
  emits `SubagentStart` and the `Agent` result that links the child to its caller. A child's `SessionStart` or first
  `PreInvocation` of a turn is `SubagentStart`, its `Stop` is `SubagentStop`.
- `edit_file` (`Target`/`Replacement` or `Edits`) and `write_file` (`Content`, `Append`) translate to `Edit`,
  `MultiEdit` and `Write`. `snapshot_for` reads the file before the tool, and after an appending `write_file`, whose
  input has only the added part.
- `complete(event, json, claude)` runs in the daemon and fills what the reporter cannot know from what the daemon holds
  in memory: the subagent's kind, and `structuredPatch` from the patch made at `PreToolUse`. It touches only events
  marked `haetty_agy` (`is_ours`); for those the daemon's event log leaves out the file name.
- `statusline`: splits effort levels out of `model.display_name` (such as `"Gemini Carbon (Medium)"` → model
  `"Gemini Carbon"`, effort `"medium"`) and maps `cost.estimated` to `cost.total_cost_usd`.
