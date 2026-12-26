# Other agent programs: what their documentation says (2026-12-21)

Stage AR2 of STAGES "PR" (research, documents only). For Codex CLI, Gemini CLI and OpenCode, what each program's own
documentation says about the five things design/18 needs: a terminal status escape (OSC 7501 above all), hooks or a
status output, session and transcript files, how permission questions are shown and who may answer them, and whether
starting it needs a login. Nothing was installed, run, signed in to or connected to; no credential was read. The pages
were read on 2026-12-21 by three page-reading agents; each fact names its page. "Not stated" means the pages read do
not say, not that the program lacks it. Long pages were read in part word for word and in part through a summary of
the rest; facts from such a summary are marked *(summary)* and are to be checked before anything is built on them.

## The table

| | Codex CLI | Gemini CLI | OpenCode |
|---|---|---|---|
| OSC 7501 | not stated | not stated | **yes, opt-in**: "Terminal result badges" (`experimental.terminal-results`); the TUI reports `done` or `error` for a session ([cli/config](https://opencode.ai/docs/cli/config)) |
| Other escapes | `tui.notification_method` `auto`, `osc9` or `bel`; `tui.terminal_title` (spinner, project) *(summary)* ([config-reference](https://learn.chatgpt.com/codex/config-file/config-reference)) | OSC 9 for system notifications, BEL as the fallback; experimental, off by default; "Action required" and "Session complete" ([notifications](https://www.geminicli.com/docs/cli/notifications/)) | window title (`terminal.title`); system notifications, mechanism not stated ([cli/config](https://opencode.ai/docs/cli/config)) |
| Hooks | PreToolUse, PermissionRequest, PostToolUse, UserPromptSubmit, Stop, SessionStart, SessionEnd and more; JSON on stdin with `session_id`, `transcript_path`, `cwd`, `hook_event_name`; exit 2 blocks *(summary)* ([hooks](https://learn.chatgpt.com/codex/hooks)); `notify` runs a command with a JSON payload when a turn completes ([notifications](https://learn.chatgpt.com/codex/notifications)) | `hooks` in `settings.json`, command type only; SessionStart, SessionEnd, BeforeAgent, AfterAgent, BeforeModel, AfterModel, BeforeToolSelection, BeforeTool, AfterTool, Notification, PreCompress; JSON on stdin with `session_id`, `transcript_path`, `cwd`, `hook_event_name`, `timestamp`; JSON on stdout may decide ([hooks reference](https://www.geminicli.com/docs/hooks/reference/)) | plugins: `ctx.event.subscribe` and hook families (tool before and after, permission evaluate) ([plugins/server](https://opencode.ai/docs/build/plugins/server/)); an HTTP API with an event stream `GET /api/event` (`permission.asked`, `permission.replied`, `session.idle`, `session.status`, ...), "volatile by contract" ([server](https://opencode.ai/docs/server/)); an in-process SDK ([sdk](https://opencode.ai/docs/sdk/)) |
| Status output | `tui.status_line`: a footer, not a feed *(summary)*; machine-readable output not read | `--output-format json` or `stream-json` (JSONL `init`, `message`, `tool_use`, `tool_result`, `error`, `result`) in headless mode ([headless](https://www.geminicli.com/docs/cli/headless)); OpenTelemetry to a local file when enabled ([telemetry](https://www.geminicli.com/docs/cli/telemetry)) | the event stream above |
| Sessions on disk | `$CODEX_HOME` (default `~/.codex`); `history.jsonl` when `history.persistence = save-all` *(summary)*; `codex resume` ([cli](https://learn.chatgpt.com/docs/codex/cli)); rollout files' place and format not stated | checkpoints as JSON under `~/.gemini/tmp/<project_hash>/checkpoints`, file snapshots in `~/.gemini/history/<project_hash>` (off by default) ([checkpointing](https://www.geminicli.com/docs/cli/checkpointing)); `--resume`, `--list-sessions`; the session file's place not stated | SQLite `~/.local/share/opencode/opencode.db` ([troubleshooting](https://opencode.ai/docs/troubleshooting/)); export of a session transcript through the API, format "object"; the database is not to be edited |
| Permission questions | `approval_policy` (`on-request`, `never`, granular), `sandbox_mode` (`read-only`, `workspace-write`, `danger-full-access`); `/permissions`; hooks may return `permissionDecision`; `approvals_reviewer = auto_review` hands them to a reviewer agent *(summary)* ([agent-approvals-security](https://learn.chatgpt.com/codex/agent-approvals-security)) | `--approval-mode` `default`, `auto_edit`, `yolo`, `plan`; trusted folders; a BeforeTool hook may deny; the Notification hook "cannot ... grant permissions" ([cli-reference](https://www.geminicli.com/docs/cli/cli-reference/), [hooks reference](https://www.geminicli.com/docs/hooks/reference/)) | rules of `allow`, `deny`, `ask` per action; replies `once`, `always`, `reject`; a plugin can reply (`ctx.permission.reply`), and *(summary)* an HTTP endpoint replies too ([permissions](https://opencode.ai/docs/permissions/), [plugins/server](https://opencode.ai/docs/build/plugins/server/)) |
| Login to start | "The first time you run Codex, choose Sign in with ChatGPT or another" method ([cli](https://learn.chatgpt.com/docs/codex/cli)); API key, access token, device login *(summary)* ([auth](https://learn.chatgpt.com/codex/auth)) | Google sign-in, a Gemini API key, or Vertex AI ([authentication](https://www.geminicli.com/docs/get-started/authentication)); the README says the CLI is now for Code Assist Standard and Enterprise licences, individuals moved to another CLI on 2026-06-18 | provider credentials by `/connect`, `opencode auth login`, environment variables or ambient cloud logins; kept in its SQLite database ([providers](https://opencode.ai/docs/cli/providers)) |

## What was not read

- Codex: the non-interactive mode page (`exec --json`), the developer commands page (resume details), the advanced
  config page's notifications section, the event names of `tui.notifications`, rollout files.
- Gemini CLI: the session-management tutorial (where sessions are kept), the policy engine page.
- OpenCode: the event payload schema and the stream's wire format, the CLI flag that resumes a session.

## Sources

The pages named in the table; read 2026-12-21. `developers.openai.com/codex` redirects (308) to `learn.chatgpt.com`.
