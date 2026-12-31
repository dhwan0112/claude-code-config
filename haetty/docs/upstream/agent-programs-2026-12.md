# Other agent programs: what their documentation says (as of 2026-12-27)

Rewrite of the 2026-12-21 summary (stage AR2 of STAGES "PR"), documents only. It covers agy (Google Antigravity CLI),
OpenCode and Codex. Gemini CLI is not included by the person's decision of 2026-12-27; its 12-21 facts are kept in one
short section at the end. Nothing was installed, run, signed in to or connected to, and no local file or credential of
any of these programs was read.

How to read the marks:

- **confirmed**: read on the official page named, on 2026-12-27, by a page-reading agent. For agy the pages went through
  a summarizer, so a quotation there is the summarizer's, not a verbatim copy; check a fact before code depends on it
  in a way a wrong word would break. For OpenCode and Codex the wording in quotation marks was read on the page.
- **inferred**: not on any page; the reason is given. An inferred fact is a guess to test, not a fact.
- "Not stated" means the pages read do not say, not that the program lacks it.

This session did not re-read the pages for this document: it is written from the page-reading agents' notes of
2026-12-27 (`.briefs/agy-docs.md`, `.briefs/map-opencode-docs.md`, `.briefs/map-codex-docs.md`). The terms of agy
(a different kind of page, read by the session itself) are in [agy-terms-2026-12.md](agy-terms-2026-12.md).

## The table

| | agy | OpenCode | Codex |
|---|---|---|---|
| OSC 7501 | not documented (confirmed by absence on the pages read) | **yes**: `idle`, `working`, `blocked:kind=question\|permission`, `clear` with `app=opencode`, no flag shown (inferred: on by default); `done` and `error` only with `experimental.terminal-results` in `cli.json` | not stated |
| Other escapes | OSC 9;4 progress (`AGY_CLI_OSC94=on\|off`); a `notifications` setting (bell and desktop notification, default off); a `title` command | window title; system notifications, mechanism not stated | `tui.notification_method` `auto`, `osc9` or `bel`; `tui.notification_condition` `unfocused` or `always` |
| Hooks | `hooks.json`: SessionStart, PreToolUse, PostToolUse, PreInvocation, PostInvocation, Stop; JSON on stdin (camelCase); command type only | no hooks; plugins and an HTTP event stream `GET /api/event` (Basic auth) | `hooks.json` or `[hooks]`: 14 events incl. PermissionRequest and Interrupt; JSON on stdin (snake_case); on by default, each hook trusted by hash |
| Status output | `statusLine` command (stdin carries `email`, `quota`); headless `--output-format json\|stream-json`; no public event API | the event stream | `notify` (argv JSON, turn complete only) |
| Sessions on disk | transcript `~/.gemini/antigravity-cli/brain/<conversationId>/.system_generated/logs/transcript.jsonl`; conversations in SQLite (path not stated) | not re-read (12-21: SQLite `~/.local/share/opencode/opencode.db`) | `transcript_path` on hook stdin (may be null); rollout files not read |
| Permission questions | a prompt card in the TUI; PreToolUse hooks may return decisions; no hook event for the question | `permission.asked`, `form.created` on the stream; `blocked` in OSC 7501 | PermissionRequest hook runs when Codex is about to ask; hooks may allow or deny |
| Login to start | Google account, SSO, Gemini API key or ADC; credentials in the OS keyring or a file under `~/.gemini/` | provider credentials (12-21, not re-read) | ChatGPT sign-in, API key or other (12-21, not re-read) |

## agy

Pages under https://antigravity.google/, read 2026-12-27: `/docs`, `/docs/hooks?tab=cli`, `/docs/cli/using/`,
`/docs/cli/reference/`, `/docs/install/`, `/docs/getting-started/`, `/docs/cli/headless/`, `/docs/cli/conversations/`,
`/docs/cli/statusline/`, `/docs/cli/commands/title/`, `/docs/cli/hub/`, `/docs/cli/agent-view/`,
`/docs/cli/troubleshooting/`, `/docs/cli/gcli-migration/`, `/docs/settings/`, `/docs/permissions/`,
`/docs/customization-discovery/`; also https://github.com/google-gemini/gemini-cli and
https://github.com/google-antigravity/antigravity-cli.

### Install and terminal

- confirmed: the binary is `agy`; install scripts at `antigravity.google/cli/install.sh`, `.ps1`, `.cmd` put it in
  `~/.local/bin/agy` (Windows `%LOCALAPPDATA%\agy\bin`). It is a TUI in a normal terminal tab ("Alt-Screen" or "Inline"
  mode). Platforms: macOS, Linux, ChromeOS, Googlebook, Windows. https://antigravity.google/docs/getting-started/
- confirmed: `agy server` listens on 127.0.0.1 (Agent View); `agy --hub` on localhost:4400 with a token in the URL
  fragment; there is no public event API. `/docs/cli/hub/`, `/docs/cli/agent-view/`.

### Hooks

https://antigravity.google/docs/hooks?tab=cli (confirmed unless marked).

- Files: workspace `<project>/.agents/hooks.json`; global `~/.gemini/config/hooks.json`; plugin `hooks.json`. Hooks in
  `~/.gemini/antigravity-cli/settings.json` are not loaded. `/hooks` lists the loaded hooks.
- Syntax: top-level keys are hook names, each mapping event names to handlers; `"enabled": false` disables a hook.
  Tool events take `{"matcher": regex, "hooks": [handlers]}`; the other events take a handler list directly. A handler
  is `{"type": "command", "command": "...", "timeout": seconds}` (default 30); only the `command` type exists.
- Events: SessionStart, PreToolUse, PostToolUse, PreInvocation, PostInvocation, Stop. No notification and no permission
  event. (The App plugin format 1.1.0 also has UserPromptSubmit; haetty does not use that format.)
- stdin is camelCase. Common: `conversationId`, `workspacePaths`, `transcriptPath`, `artifactDirectoryPath`,
  `modelName`, `lastUserInput`, `hookEventName`, `cwd`, `rootConversationId`. PreToolUse: `toolCall{id,name,args}`,
  `stepIdx`. PostToolUse adds `result`, `error`. Pre and PostInvocation: `invocationNum`, `initialNumSteps`. Stop:
  `executionNum`, `terminationReason`, `error`, `fullyIdle`, `continuationActive`.
- Output: a decision needs exit 0 and JSON on stdout. A non-zero exit, a timeout or invalid JSON "fails open" for user
  and workspace hooks (logged, ignored). Exit 2 has no special meaning. Commands run through `sh` (Unix) or `cmd.exe`
  (Windows); no feature flag is needed.
- inferred: empty stdout with exit 0 is a no-op. The page does not spell it out; it says a PreToolUse without a decision
  allows, and an observer that prints nothing makes no decision.
- inferred: hook commands inherit agy's environment, so `HAETTY_SESSION_ID` reaches them. The page does not say; a hook
  is a child process. Test with a fake before relying on it. Measured 2026-12-28 with Antigravity CLI 1.6.4 on Windows:
  they do (`HAETTY_SESSION_ID` and `HAETTY_INSTANCE` reached hooks of a project's `.agents\hooks.json`).

### Status line, sessions, permissions, login

- confirmed (`/docs/cli/statusline/`): the `statusLine` setting runs a command; its stdin is snake_case and carries
  `agent_state` (`idle|working|tool_use|reviewing|authenticating|initializing|error`) and `tool_confirmation_pending`,
  and also `email`, `quota` and `plan_tier`, which are account data. haetty does not use it (see agy-terms).
- confirmed (`/docs/cli/using/`, `/docs/settings/`): OSC 9;4 progress is emitted (`AGY_CLI_OSC94=on|off`, skipped in
  multiplexers and unknown terminals); no plain OSC 9, OSC 777 or OSC 7501 is documented. `notifications` (default off)
  rings the bell and sends a desktop notification when approval or an answer is needed or a turn finishes.
- confirmed (`/docs/cli/conversations/`): the transcript path above (format not described); conversations in SQLite
  (path not stated); resume with `agy -c`, `agy -r ID`, `/resume`.
- confirmed (`/docs/permissions/`): `--mode accept-edits|auto|plan`; `toolPermission` `request-review` (default),
  `proceed-in-sandbox`, `always-proceed`, `strict`; a prompt card in the TUI.
- confirmed: login by Google account, SSO, Gemini API key or ADC; credentials in the OS keyring or a file under
  `~/.gemini/`. haetty reads nothing under `~/.gemini`.
- confirmed (Gemini CLI README, `/docs/cli/gcli-migration/`): free individual access moved from Gemini CLI to Antigravity
  CLI on 2026-06-18. Hooks are a different system: BeforeTool becomes PreToolUse, AfterTool becomes PostToolUse; the
  `hooks.json` is translated by hand.

### What changed since 2026-12-21

agy was not in the 12-21 summary at all (it covered Codex CLI, Gemini CLI and OpenCode). Everything above is new. It
matters because it is where Gemini CLI's free individual users went, and its hooks are documented well enough to
observe a state from outside (SessionStart, the invocation and tool events, Stop with `fullyIdle`).

### Not read

The format of `transcript.jsonl`, the SQLite path, whether hook commands inherit the environment, the behaviour of an
empty-stdout Stop hook beyond the page's silence, and any Windows-specific behaviour of the hook runner.

### `agy --help`, 2026-12-31

The person ran `agy --help` on Windows and gave the output; no session ran agy. The version is not in the output.
The flags, with the help's own words where haetty depends on them:

- Continue and resume: `--continue` "Continue the most recent conversation", `-c` "Short alias for --continue";
  `--conversation` "Resume a previous conversation by ID", `-r` "Short alias for --conversation", `--resume` "Alias
  for --conversation".
- One prompt: `--print` "Run a single prompt non-interactively and print the response", `-p` "Short alias for
  --print", `--prompt` "Alias for --print", `--print-timeout`, `--input-format`, `--output-format`, `--json-schema`,
  `--disable-slash-commands`. `--prompt-interactive` "Run an initial prompt interactively and continue the session",
  `-i` its short alias.
- Session: `--model`, `--effort` (none|low|medium|high|xhigh|max), `--mode` (accept-edits, auto, plan), `--agent`,
  `--add-dir` (repeatable), `--settings`, `--sandbox`, `--dangerously-skip-permissions` "Auto-approve all tool
  permission requests without prompting", `--log-file`.
- Projects and servers: `--project` "Project ID or project name for the current CLI session", `--new-project` "Create
  a new project for this session", `--remote-agent`, `--remote-control`, `--hub`, `--hub-port`, `--server`,
  `--no-server`.
- Subcommands: `acp`, `agent`, `agents`, `agentview`, `changelog`, `conversations` ("Manage saved conversations
  (list, clean, compact)"), `help`, `install`, `login`, `logout`, `mcp`, `mic-serve`, `models`, `plugin`, `plugins`,
  `remote-control`, `server`, `update`, `usage`. haetty runs none of them.

What the output does not say:

- Whether "the most recent conversation" of `--continue` is the most recent in the current folder, in the project or
  of all.
- Whether the ID of `--conversation` is the `conversationId` of the hooks' stdin (or `rootConversationId`).
- What agy does with an ID it does not know, and with `--continue` when there is no conversation.
- Which flags take a value: the output shows no value names. haetty's list (`AGY_VALUE_FLAGS`, and `--model`,
  `--effort`, `--mode`) is read from the descriptions; `-p`, `--print` and `--prompt` are taken as flags without a
  value, which the output neither confirms nor contradicts.

## OpenCode

### OSC 7501

- confirmed: the opt-in key is `experimental.terminal-results`, and it lives in **`cli.json`**, not `opencode.json`:
  "Set `"experimental": { "terminal-results": true }` in `cli.json`." https://opencode.ai/docs/cli/config
- confirmed: it comes from PR #71422 (merged 2026-12-15): unread successes are reported as `done` and failures as
  `error`, default off; input requests and running work take priority; interrupted sessions stay idle; focusing the
  session clears the badge; no badge appears while the session is watched in a focused terminal; the result is held
  while background jobs can still wake the session. https://github.com/anomalyco/opencode/pull/71422
- confirmed: shipped in v2.6.0 (2026-12-17). https://opencode.ai/changelog?area=terminal
- confirmed: the base status reporting is separate from the badges: `idle`, `working` and `blocked:kind=question` or
  `permission`. PR #71421 (merged 2026-12-15) shows `]7501;state=idle:app=opencode`, `]7501;state=working:app=opencode`,
  `]7501;state=blocked:kind=question:app=opencode` (ESC stripped). https://github.com/anomalyco/opencode/pull/71421
- confirmed: PR #71420 (merged 2026-12-15) adds the same to Mini: startup `idle`, `working` during a turn, a permission
  or question goes `working`, `blocked`, `working`, `idle`, exit sends `state=clear`; Mini "queried terminals for OSC 7501
  support". https://github.com/anomalyco/opencode/pull/71420
- confirmed: the TUI test PTY answers the `]7501;?` query. https://github.com/anomalyco/opencode/pull/60473
- confirmed: since #71421 each terminal reports only the root session and the tabs it has visited (issues #63134 and
  #67309: all TUIs of a shared `opencode serve --service` daemon reported identical state).
- confirmed grammar (https://iterm2.com/finalterm.html): `OSC 7501 ; key=value : key=value ... ST`, ST is BEL or
  `ESC \`. Keys are lowercase, at most 16 bytes. `state` is required: `idle|working|blocked|done|error|clear`. Optional:
  `id` (up to 8 `/`-separated segments, at most 128 bytes), `progress` (0 to 100, working or blocked), `kind`
  (`permission|question|auth`, blocked only), `app` (at most 32 bytes), `title` (base64, at most 192 bytes decoded),
  `msg` (base64, at most 2048 bytes decoded). The whole sequence at most 4096 bytes. Invalid pairs are skipped; a report
  with no valid state is ignored. Query `OSC 7501 ; ? ST`; iTerm2 replies `ESC ] 7501 ; ? ESC \`.
- inferred: the TUI emits only after the terminal answers the `?` query. No page says so; the test PTY and Mini's query
  suggest it. So haetty answers the probe (the engine does, with `program_status` set) before OpenCode sends anything.
- inferred: the base reporting is on by default, because the PRs show it with no flag and only `terminal-results` is
  called opt-in.
- not found: OpenCode's terminator byte (BEL or ST); the `id=` form OpenCode uses.

### HTTP server and event stream

- confirmed: "By default, OpenCode discovers or starts one shared background server for your user account."
  `opencode --server <url>` connects to a given server, `opencode --standalone` uses a private one.
  https://opencode.ai/docs/cli/
- confirmed: `opencode serve` runs the same server in the foreground; "By default the server listens only on localhost."
  Default ports: 49374 on macOS, Linux and WSL; 28894 on Windows. `opencode service status` prints the address;
  `opencode service set` takes `hostname`, `port`, `password`, `cors`, `env`, `remote`. https://opencode.ai/docs/cli/web
- confirmed: the server is "available by default and password-protected": Basic auth, username always `opencode`,
  password from `OPENCODE_PASSWORD` or generated at each start. `OPENCODE_SERVER_PASSWORD` and
  `OPENCODE_SERVER_USERNAME` are not on the current page. https://opencode.ai/docs/cli/web
- confirmed: `/api/event` declares a 401. https://opencode.ai/docs/openapi.json
- inferred: the stream therefore needs the password; haetty reads no password, so the client connects without one and
  stops at a 401 (hard rule of the brief). Where the background service keeps its generated password, and whether
  localhost skips auth, is not stated.
- confirmed: `GET /api/event`, `event.subscribe`: "Subscribe to native events and plugin RPC events across all server
  locations. Volatile by contract: a slow consumer overflows and fails the stream, and events during disconnection are
  missed." SSE frames have `id`, `event`, `data`; `data` is a JSON string `{id:"evt_...", created, metadata, type,
  location:{directory, workspaceID?}, data:{...}}`; `session.execution.*` also carry `durable`. Optional query `types`.
- confirmed event types: `session.status` (`status.type` `idle|busy|retry`), `session.idle`, `session.execution.started`,
  `.succeeded`, `.failed` (with `error`), `.interrupted` (`reason` `user|shutdown|superseded|inactivity`),
  `session.retry.scheduled`, `permission.asked`, `permission.replied` (`once|always|reject`), `form.created`,
  `form.replied`, `form.cancelled`. `question.asked`, `permission.updated`, `message.updated` and `session.error` do not
  appear in the current openapi.json (count 0).
- inferred: questions are now forms; this fits v2.6.1's new question UI that removed "the classic question dock
  fallback" (changelog).
- confirmed helpers: `GET /api/session/active` ("Sessions missing from the result are idle"),
  `GET /api/permission/request`, `GET /api/session/{id}/form`, `GET /api/info`. The API is an "Experimental HttpApi
  surface"; many routes "may change without compatibility guarantees".
- not found: any page saying the TUI exports the server URL, port or password to child processes. inferred: do not
  assume a child-visible URL.
- Plugins (confirmed, https://opencode.ai/docs/build/plugins/server): an `evaluate` hook to "Review permission decisions
  after configured rules are evaluated" and a way to "Subscribe to the connected server's public event stream". The
  wording "plugins can reply to permissions" of 12-21 was not found again.

### What changed since 2026-12-21

- Correction: the OSC 7501 key is in `cli.json`, not `opencode.json`.
- New: the base OSC 7501 states (`idle`, `working`, `blocked`, `clear`) are sent without the experiment, scoped per
  terminal since #71421, and Mini sends them too (#71420). Only `done` and `error` need the experiment.
- New: the `OSC 7501;?` query exists and the terminal should answer it.
- New: a shared background service is the default, on 49374 (Linux) or 28894 (Windows), with Basic auth. 4096 is only an
  example now.
- New: questions are `form.created`, `form.replied`, `form.cancelled`, not `question.asked`.
- New: `session.execution.{started,succeeded,failed,interrupted}` give explicit done, error and interrupt signals.
- Changed: the SSE frame has an `event:` field and its data is `{id, created, type, location, data}`, not
  `{type, properties}`.
- Unchanged: `GET /api/event` and its "Volatile by contract" wording; `permission.asked`, `permission.replied`,
  `session.idle`, `session.status` exist. The changelog's latest entry read is v2.6.7 (2026-12-22); the entries after
  12-21 have no OSC or event API change.

### Not read

The wire terminator byte, the `id=` form, where the shared service keeps its password, the SQLite session path (only the
12-21 note: `~/.local/share/opencode/opencode.db`), the SDK, and the sign-in flow.

## Codex

Each `developers.openai.com/codex/*` URL answers a 308 redirect to `learn.chatgpt.com` (confirmed). No page shows a
last-updated date. Hooks page: https://learn.chatgpt.com/docs/hooks (also `/codex/hooks.md`).

### Hooks (confirmed on the hooks page unless marked)

- Where: Codex "reads hooks.json files and inline [hooks] tables in config.toml". System `/etc/codex/hooks.json` or
  `%ProgramData%\OpenAI\Codex\hooks.json`; user `$CODEX_HOME/hooks.json` (default `~/.codex/hooks.json`,
  `%USERPROFILE%\.codex\hooks.json` on Windows); trusted project `.codex/hooks.json`; plugins. Both formats in one layer
  give a startup warning. "Project-local hooks load only when the project is trusted" (config-advanced).
- Syntax: three levels, event, matcher group, handlers. JSON:
  `{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"...","timeout":30}]}]}}`. Handler types `command` and
  `mcp_tool`; prompt and agent handlers are "parsed but skipped". Keys: `statusMessage`, `timeout`, `async`,
  `additionalContextLimit`, `commandWindows`.
- Events (14): SessionStart, SessionEnd, SubagentStart, UserPromptSubmit, PreModelRequest, PostModelRequest,
  PreToolUse, PermissionRequest, PostToolUse, PreCompact, PostCompact, SubagentStop, Stop, Interrupt. No Notification
  event and no error event (confirmed by absence on the hooks page and config-advanced).
- Hooks are on by default; `[features] hooks = false` turns them off; `codex_hooks` is a "deprecated alias". Non-managed
  hooks must be trusted: trust is recorded "against each hook's current hash", "new or changed hooks are marked for
  review and skipped until trusted"; the person reviews them with `/hooks`; `--dangerously-bypass-hook-trust` skips the
  check. Admins can set `allow_managed_hooks_only` (raw.githubusercontent.com/openai/codex/main/docs/config.md).
- stdin: one JSON object. Common: `session_id`, `transcript_path` (may be null), `cwd`, `hook_event_name`, `model`;
  `turn_id` on turn-scoped events; `permission_mode` on SessionStart, PreToolUse, PermissionRequest, PostToolUse,
  UserPromptSubmit, SubagentStart, SubagentStop, Stop and Interrupt. Event fields: SessionStart `source`; SessionEnd
  `reason` ("currently always other"); PostModelRequest `status` (`completed|failed|cancelled`), `error`,
  `token_usage`; SubagentStart and SubagentStop `agent_id`, `agent_type`; and the tool fields.
- stdout and exit codes: exit 0 with no output is success. Plain stdout is context for SessionStart, UserPromptSubmit and
  SubagentStart, ignored for the tool and compact events, and **invalid for Stop, SubagentStop and Interrupt**, which
  expect JSON (empty output is fine): a status hook must print nothing. Exit 2 blocks for PreToolUse, PostToolUse,
  UserPromptSubmit, SubagentStop and Stop. PermissionRequest output may be `decision.behavior` allow or deny; with no
  decision "the normal approval flow continues". SessionEnd: "If a command times out or exits with an error, Codex
  reports it as a hook failure." No general rule for other non-zero exits.
- Timeouts in seconds, default 600; SessionEnd and Interrupt default 1, maximum 3. `async: true` runs a hook in the
  background (cannot block; up to 8 per session; unfinished ones cancelled at session end). SessionEnd is always
  synchronous.
- Windows is supported (Windows paths, `commandWindows`). "Command, local-config, and plugin hooks are unsupported with
  cloud orchestration".

### Notify and TUI (confirmed, learn.chatgpt.com/docs/config-file/config-advanced and `/config-reference`)

- `notify = ["python3", "/path/to/notify.py"]` gets "a single JSON argument" (argv, not stdin); the only event is
  `agent-turn-complete`; project-local `.codex/config.toml` ignores `notify`.
- `tui.notifications` is a boolean or a list (`agent-turn-complete`, `approval-requested`); `approval-requested` is not a
  `notify` event. `tui.notification_method` `auto|osc9|bel`; `tui.notification_condition` `unfocused|always` (default
  `unfocused`).

### Reading the events as states (inferred: the docs give no such table)

- working: UserPromptSubmit, PreToolUse, PostToolUse, PreModelRequest, PreCompact, PostCompact.
- asking: PermissionRequest, "about to ask for approval" and not run for commands that need none (confirmed wording).
  If another hook auto-allows, no prompt appears, so the state is "asking" only until the next tool event (inferred).
- waiting: Stop ("fires when a chat turn stops"); Interrupt on the main thread.
- ended: SessionEnd (archive, delete, normal close, or 30 minutes idle with no client; not for subagents). A crash or
  kill probably gives none, so the tab's exit still clears the mark (inferred).
- error: no error hook. PostModelRequest with `status = failed` and a non-null `error` may be a retried attempt, so it is
  an error only if the turn then stops (inferred).
- Subagent events carry `agent_id`; a subagent never ends the main turn (inferred).

### What changed since 2026-12-21

- Hooks are on by default; the `codex_hooks` flag is a deprecated alias of `features.hooks`.
- The event list grew: SubagentStart, SubagentStop, PreModelRequest, PostModelRequest, PreCompact, PostCompact,
  Interrupt.
- Common stdin gained `model`, `turn_id`, `permission_mode`.
- SessionEnd and Interrupt time out after 1 second (maximum 3).
- Hook trust is by hash and untrusted hooks are skipped: the person trusts new hooks with `/hooks`.
- Stop, SubagentStop and Interrupt stdout must be JSON or empty.
- `tui.notification_condition` is new; `notify` gets its JSON as argv, not stdin.
- Changelog (learn.chatgpt.com/docs/changelog, first half only): 0.180.0 (2026-12-23) shows elapsed time in the TUI hook
  status after five seconds and logs slow and failed hook timings; 0.179.0 (2026-12-17) live palette notifications in
  iTerm2 and Herdr panes. No breaking hook change in the part read.
- Unchanged: exit 2 blocks, the stdin core fields, notify on turn complete, `auto`, `osc9`, `bel`.

### Not read

The second half of the changelog, the non-interactive mode (`exec --json`), rollout files, the sign-in pages, and
`openai/codex` `docs/hooks.md` (404). Nothing was run.

## Gemini CLI (not included)

Not included by the person's decision of 2026-12-27; haetty builds nothing for it. Facts of 2026-12-21, unchanged and
not re-read: hooks in `settings.json` (SessionStart, SessionEnd, BeforeAgent, AfterAgent, BeforeModel, AfterModel,
BeforeToolSelection, BeforeTool, AfterTool, Notification, PreCompress), OSC 9 or BEL notifications (experimental,
off), sessions under `~/.gemini`, and its README says free individual access moved to Antigravity CLI on 2026-06-18
(confirmed again for agy above).

## Sources

The pages named under each program, all read on 2026-12-27 by page-reading agents; Gemini CLI's by agents on 2026-12-21.
