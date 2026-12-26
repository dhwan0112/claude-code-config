## haetty-agy

Antigravity CLI (`agy`) integration (`docs/design/28-antigravity.md`): `--settings` `statusLine` injection, the
`hook --agy` and `statusline --agy` reporters, canonical event translation into `haetty-cc`'s session state, transcript
token and subagent readers, conversation indexing and `.agents` toolset scanning. No GUI code; used by the daemon,
`haetty-headless` and `haetty-gui`.

`json` is `haetty-json` re-exported (`pub use haetty_json as json;`).

### `crates/haetty-agy/src/convo.rs`

`agy` conversations as rows of `haetty_cc::convo::Index` (for the session browser and `Query::ListConversations`): one
entry per `~/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript.jsonl`.

- `refresh(idx, brain_dir)`: reads only new or grown bytes per conversation (keyed by size and modification time; a
  shrunk file is reread from byte 0; gone folders are dropped), leaving Claude Code entries in `idx` untouched.
- Extracts `first_ms` and `last_ms` from `created_at` (RFC 3339 UTC), `prompt` from the first `USER_INPUT`'s
  `<USER_REQUEST>` block (80 characters at most), `cwd` from workspace headers when present, `model` and summed tokens
  (`input_tokens + output_tokens + cache_read_tokens`) once per `step_index` on `PLANNER_RESPONSE`, and `agents` from
  `invoke_subagent` tool calls.
- `last_change(transcript)`: reads the last 32 MiB of an `agy` `transcript.jsonl` to reconstruct the latest
  `write_file` or `edit_file` (`Target`/`Replacement` or `Edits`) change for the session browser's `d` diff view.

### `crates/haetty-agy/src/launch.rs`

The arguments an `agy` typed in a shell tab was started with, kept for resuming (`agy ARGS --resume ID`).

- `kept`: keeps session flags (`--model`, `--effort`, `--mode`, `--sandbox`, `--add-dir`, `--agent`, `--project`, …)
  and drops one-run flags (`--resume`, `-r`, `--conversation`, `-c`, `--continue`, `--settings`, `-p`, `--print`,
  `--prompt`, `-i`, `--prompt-interactive`, `--hub`) and values matching `haetty_cc::launch::looks_secret`.
- `resume_line` / `resume_line_for`: quotes `agy ARGS --resume ID` for POSIX shells, `cmd.exe`, Windows PowerShell 5.1
  and PowerShell 7 through `haetty_cc::launch::LineShell`.

### `crates/haetty-agy/src/lib.rs`

The crate root; re-exports `haetty_json` and the ten modules.

### `crates/haetty-agy/src/proxy.rs`

The `agy` proxy (`<run dir>/bin/agy` on Unix, `agy.exe` via `haetty-headless.exe` on Windows): `agy` typed in a shell
tab becomes an integrated agent tab.

- `SETTINGS_ENV` (`HAETTY_AGY_SETTINGS`), `PROXIED_ENV` (`HAETTY_AGY_PROXIED`), `SUBCOMMAND` (`agy-proxy`).
- `decide` passes arguments unchanged when `HAETTY_AGY_SETTINGS` is missing, already proxied, stdout is not a terminal,
  a non-interactive flag (`-p`, `--print`, `--prompt`, `--hub`, `--version`, `--help`) is present before `--`, or the
  first positional word is in `NOT_CONVERSATION` (`acp`, `agent`, `agents`, `agentview`, `changelog`, `conversations`,
  `help`, `install`, `login`, `logout`, `mcp`, `mic-serve`, `models`, `plugin`, `plugins`, `remote-control`, `server`,
  `update`, `usage`).
- `with_settings` merges any user `--settings` with the session's `agy-settings-<id>.json` into a private per-PID file
  `agy-settings-<id>-p<pid>.json` and puts `--settings FILE` first.
- `report_args` sends `ClientMsg::ClaudeArgs` (`Role::Report`) so tab sets can resume with the conversation's flags.

### `crates/haetty-agy/src/report.rs`

`haetty hook --agy EVENT` (`haetty-headless agy-hook EVENT`) and `haetty statusline --agy`
(`haetty-headless agy-statusline`).

- **Hook output rule (`finish_hook`)**: `agy` parses hook `stdout` strictly as protojson, so every `Kind::Hook` path—
  outside a haetty tab, without a daemon, on bad JSON or past the deadline—writes `{}\n` to `stdout` and exits `0`.
  `Kind::StatusLine` writes nothing to `stdout` and exits `0`.
- `panic` hook is empty (nothing written to `stderr`). Never starts a daemon.
- `SYNC_DEADLINE` (250 ms) bounds `PreToolUse` (with `SNAPSHOT_BUDGET` 150 ms for `translate::pre_snapshot` on
  `edit_file` and `write_file`); `DEADLINE` (1000 ms) bounds all other hooks and the status line.
- Per-session subagent and edit-base tracking lives in `<run_dir>/agy-session-<session>.json` (`state_file`), removed
  by the daemon when the session exits or closes and swept on daemon start.

### `crates/haetty-agy/src/resume.rs`

Paths and `--resume` helpers for `agy` conversations.

- `Places::of`: resolves `HAETTY_AGY_DIR` when set; else when `CLAUDE_CONFIG_DIR` is set (isolated test runs), places
  `.gemini` and `.agents` beside `CLAUDE_CONFIG_DIR` so tests never read the real user home; else uses `USERPROFILE` on
  Windows and `HOME` on Unix (`~/.gemini/antigravity-cli`, `~/.gemini/config`, `~/.agents`).
- `transcript_path(id)`: `<agy_dir>/brain/<id>/.system_generated/logs/transcript.jsonl` for a valid ID.
- `subagent_transcript_of(transcript, id)`: resolves a child subagent's `transcript.jsonl` in the same `brain/` root as
  its parent transcript, feeding `AgentView`.
- `without_resume` and `resume_args`: strip prior `--resume`, `-r`, `--conversation`, `--continue` and `-c` options, and
  `resume_args` appends `--resume ID`.

### `crates/haetty-agy/src/settings.rs`

The `--settings` JSON given to `agy` tabs and the `hooks.json` entry for `agy`'s lifecycle hooks.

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

Reads `agy` customizations for a tab's folder into `haetty_proto::query::Toolset` (`Query::GetToolset`):
`.agents/skills/*/SKILL.md` (and `~/.agents/skills`, `~/.gemini/config/skills`), `.agents/plugins/*/plugin.json`,
active hook event names in `hooks.json`, and MCP server names, scopes and transports from `mcp_config.json`. Never
reads command lines, URLs, headers or environment values.

### `crates/haetty-agy/src/transcript.rs`

Token usage (`Tracker`, `analyze_str`, `analyze_reader`) and `AgentView` records (`parse_agent_record`) from `agy`'s
`transcript.jsonl`.

- Counts `input_tokens`, `output_tokens` and `cache_read_tokens` once per `step_index` on `PLANNER_RESPONSE`,
  attributes responses to the preceding tool call, records `GENERIC` step byte sizes, and sets `context` to the latest
  response's `input_tokens + cache_read_tokens`.
- `parse_agent_record`: extracts the `<USER_REQUEST>` prompt, timestamped tool calls with shortened targets, failed
  `GENERIC` steps, token sums and the final response text for `haetty-gui`'s `agentview.rs`.

### `crates/haetty-agy/src/translate.rs`

Pure translation from `agy` hook and `statusLine` JSON into the canonical `Hook` events and `StatusLine` JSON consumed
by `haetty_cc::Claude`.

- `SessionTrack`: tracks `root_id` (first `conversationId`), `transcript_path`, pending `invoke_subagent` calls, active
  child `subagents` (any `conversationId != root_id`), and `edit_bases` (`(call_id, path, before)`).
- Root `PreInvocation` with `invocationNum == 0` becomes `UserPromptSubmit`; root `Stop` becomes `Stop` (or
  `StopFailure` on `terminationReason == "ERROR"`), attaching `last_assistant_message` from the tail of
  `transcript.jsonl` (so `STATUS:` worker reports parse unchanged) and `background_tasks` when `fullyIdle == false`.
- Child subagent events emit `SubagentStart` + parent `Agent` `PostToolUse` on first sight, attach `agent_id` and
  normalized `tool_input` (`file_path` / `pattern`) on tool calls, and emit `SubagentStop` on child `Stop`.
- `edit_file` (`Target`/`Replacement` or `Edits`) and `write_file` (`Content`, `Append`) translate to `Edit`,
  `MultiEdit` and `Write`, with `pre_snapshot` before the tool and `structuredPatch` hunks (`haetty_cc::patch::hunks_of`)
  on `PostToolUse` (or `PostToolUseFailure` when `error` is non-empty).
- `statusline`: splits effort levels out of `model.display_name` (such as `"Gemini Carbon (Medium)"` → model
  `"Gemini Carbon"`, effort `"medium"`), maps `cost.estimated` to `cost.total_cost_usd`, and computes
  `prompt_cache.hit_ratio` from the latest `PLANNER_RESPONSE` in `transcript.jsonl`.
