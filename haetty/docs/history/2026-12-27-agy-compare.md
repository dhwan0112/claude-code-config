# agy support: branch A (`origin/windows/agy-haetty-agy`, d42e6bd6) against branch B (`haetty/programs`, 4ad9c7a1 + work in progress)

Written 2026-12-27, read only (no checkout, no cargo). Paths are relative to `haetty/`. "A:" = the file as on
`origin/windows/agy-haetty-agy`; "A-daemon" = `crates/haetty-daemon/src/lib.rs` on A; "B:" = the PROGRAMS worktree as
it is now (committed and uncommitted). Line numbers on `main` are the same as on the merge base `bec3449d` for files
neither branch touched. C = CONFIRMED (read in code or docs), I = INFERRED.

The person's lines quoted below are from the session's briefs (kept outside the repository; the person's words are also in [2026-12-27-programs.md](2026-12-27-programs.md)):
"haetty only reads: it never answers another program's permission question, never sends input, never relays a model,
never reads or moves login tokens or passwords", "The person adds hook lines to their own program config by hand;
haetty never writes or injects them (that injection is a protected area, not approved)", "No screen reading, no
session files, no login data; commands and file names are only shown, never logged or written to a file".

## 1. What A does

| Part | What A does | Where | |
|---|---|---|---|
| State | Translates agy hooks into Claude Code hook events (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PreToolUseAll`, `PostToolUse(Failure)`, `Stop`/`StopFailure`, `SubagentStart/Stop`) and sends them as `ClientMsg::Hook` with `Role::Report`; the daemon feeds them to `haetty_cc::Claude::hook`. A direct `haetty agy` tab gets `claude: Some(Claude::default())`; a shell tab that runs agy through the proxy gets one from the proxy branch of `claude_report`. | A:`crates/haetty-agy/src/translate.rs:326-560`, A:`.../report.rs:74-108`, A-daemon `:1614`, `:953-958` | C |
| Sidebar | Everything Claude's sidebar shows comes from `ClaudeInfo` (busy, turns, files, workers, model/effort/context/cost from the status line). Git line: `refresh_git` now also runs for agy tabs. | A:`crates/haetty-gui/src/app.rs:279`, A:`app_sidebar.rs:589` | C |
| Diff | `PreToolUse` on `edit_file`/`write_file`: pre-edit snapshot in the hook process (`haetty_cc::edit::snapshot`), translated to `Edit`/`MultiEdit`/`Write`; `PostToolUse` computes `structuredPatch` with `haetty_cc::patch::hunks_of` from the saved base. | A:`translate.rs:192-236`, `:416-444`, `:480-516`; A:`report.rs:91,110-120` | C |
| Subagents | The first `conversationId` seen in a haetty session is the root; any other id is a child subagent (queued `invoke_subagent` calls give role, type, model, worktree). Child `Stop` reads the child's transcript tail for the last planner text. | A:`translate.rs:266-324`, `:333-352`, `:384-415`, `:545-556` | C |
| Tokens | `GetTokens` falls back to an agy `transcript.jsonl` tracker when no Claude transcript exists; the status line adds a cache-hit ratio read from the transcript tail. | A:`crates/haetty-daemon/src/queries.rs:366-375`, A:`translate.rs:595-631`, A:`transcript.rs:158-226` | C |
| Tools section | `toolset_of` adds agy's counts (project `.agents/`/`.agent/` skills, plugins, hooks.json, mcp_config.json; `~/.agents/skills`, `~/.gemini/config/{skills,plugins,hooks.json,mcp_config.json}`, `~/.gemini/antigravity-cli/mcp_config.json`) to every tab's Tools section, Claude tabs included. | A:`queries.rs:229-237`, A:`toolset.rs:93-119` | C |
| Conversations index | Scans `~/.gemini/antigravity-cli/brain/*/.system_generated/logs/transcript.jsonl` into `conversations.idx` (first 80 chars of the user's prompt, cwd, model, tokens, subagent count), in the daemon and in the GUI's session browser. | A:`convo.rs:41-140`, A:`queries.rs:185-191`, A:`crates/haetty-gui/src/convos.rs:23-29` | C |
| Resume | Tab sets restore an agy tab with `--resume ID` when `brain/ID/.../transcript.jsonl` exists; a shell tab gets an `agy --resume ID` line; launch args are filtered (`--settings`, `--resume`, `-p`, secrets dropped). | A:`app.rs:1278-1324`, A:`tabsets.rs:214-224`, A:`launch.rs:31-113`, A:`resume.rs:164-182` | C |
| Proxy | Daemon links `<run_dir>/bin/agy` (Windows: `agy.exe` hard link to `haetty-headless.exe`) beside `claude` and puts it first in every integrated shell tab's PATH; it execs the real agy with `--settings <run_dir>/agy-settings-<sid>.json` prepended when stdout is a terminal and the call is interactive; sends kept args as `ClaudeArgs`. | A-daemon `:1471-1524`, `:1937-1956`; A:`proxy.rs:47-69`, `:146-197`, `:214-224` | C |
| Settings injection | Direct `haetty agy`: `agy_args` writes `agy-settings-<id>.json` with haetty's `statusLine` (`<exe> statusline --agy`, `stack_with_default: false`) merged over the person's `--settings`; the person's own `statusLine` is dropped with a warning. No separate setting: on whenever Claude integration is on. | A-daemon `:1447-1469`; A:`settings.rs:54-80` | C |
| Hook install | `haetty hook --agy-hooks [--print\|--install\|--uninstall]`: reads `~/.gemini/config/hooks.json`, prints or writes it with a `"haetty"` block (SessionStart, PreInvocation, Stop, PreToolUse/PostToolUse with matcher `.*`; no PostInvocation), `.bak` backup; refuses inside a test environment without overrides. | A:`setup.rs:16-93`, A:`settings.rs:7-8,95-127`, A:`crates/haetty-gui/src/main.rs:843-850` | C |
| Report path | `haetty hook --agy EVENT` / `haetty statusline --agy` → `haetty_agy::report::main`: reads stdin (16 MiB cap), loads and rewrites `<run_dir>/agy-session-<sid>.json` on every hook, sends translated messages, then always writes `{}\n` to stdout and exits 0 (also without a session or daemon). | A:`report.rs:31-38,53-108`, A:`main.rs:840-855` | C |
| Windows headless | `haetty-headless` dispatches argv0 `agy` and `agy-proxy` to the proxy, `agy-hook EVENT` and `agy-statusline` to the reporter; on Windows the hook command prefers `haetty-headless.exe agy-hook` when it sits beside the exe. `statusline_command` always writes `statusline --agy`, which headless does not handle (I: harmless while the status-line exe is `haetty.exe`). | A:`crates/haetty-headless/src/main.rs:404-419`, A:`settings.rs:29-52` | C / I |
| Other GUI | `fgproc::is_claude_cmdline` now says true for `agy`/`agy.exe`; `is_integrated` true for agy; AgentView parses agy subagent transcripts. | A:`fgproc.rs:12`, A:`app.rs:1186`, A:`agentview.rs:24-56` | C |
| Docs | `docs/design/23-antigravity.md` (claims "Measured directly against the installed agy CLI": `{}` stdout rule at `:57-59`, status-line stdin at `:36-46` listing no email/quota), `docs/code/haetty-agy.md`, `docs/history/2026-12-27-windows-agy.md` ("Windows: unit and library tests verified; Linux gate, E2E ... remain", CHANGELOG). Only unit tests; no daemon or GUI integration test (AGY3 deferred). | A docs | C |

## 2. What B does for agy

- Wire, protocol 34 → 35: `ProgramKind {Agy, OpenCode, Codex}`, `ProgramState {Working, Waiting, Asking, Done, Error}`,
  `ProgramSource {Osc, Hooks, Events}`, `ProgramMark {program, state, source, since_ms}`; `SessionInfo.program_mark`,
  `ScreenView.program_mark`, `DaemonMsg::Program` (B:`crates/haetty-proto/src/wire.rs:11,193,437,506-590,906`). C
- State table (pure, `const` rows + `step`): SessionStart → Waiting; Pre/PostInvocation, Pre/PostToolUse → Working;
  Stop → Error (non-empty `error`) / Done (`fullyIdle`) / Working; agy never Asking (test `agy_never_asks`)
  (B:`crates/haetty-cc/src/programs/agy.rs:5-43,131-142`; dispatcher `programs.rs:27-66`). C
- Hook command `haetty program-hook PROGRAM [EVENT]`: only `agy`/`codex`, exits 0 silently unless `programs = on`
  (default off), else `haetty_cc::report::main(Kind::Hook("agy:EVENT"))` — nothing on stdout or stderr, exit 0
  (B:`crates/haetty-gui/src/main.rs:820-836,854`; `crates/haetty-cc/src/report.rs:31-48`; config B:`config.rs:817-821,2034`). C
- Daemon: `claude_report` sends any `what` with `:` to `program_report` before anything Claude-related (no
  `Claude::default()`, no proxy branch); `program_report` resets `hook_mode` for a non-Claude tab, reads only the event
  name, `error` and `fullyIdle`, and stores nothing but the mark; every change → `s.info.program_mark`, log event
  `program` (program/state/source only), `DaemonMsg::Program`; cleared on exit
  (B:`crates/haetty-daemon/src/lib.rs:944-947,794-796`; `programs.rs:20-41,57-88`). C
- Shared consumers: `Tab::program_mark()` (only when the tab has no Claude), `Tab::mark()` uses it, `Tab::asking()`
  still reads only `claude.asking` (pinned by a source test) (B:`app.rs:296-321,4229,4288`); tab label `agy ` before
  the name (B:`ui.rs:191,246`); sidebar lead line `agy · working · hooks` (B:`sidebar.rs:107,501`); Fleet maps the mark
  (B:`fleetview.rs:105-112,163-168`); `haetty wait event --stop/--permission` accepts a program session
  (B:`wait.rs:295-310`). Notifications stay Claude-only (B:`app.rs:292-294`, `README.md:835-837`). C
- README tells the person which lines to add to `~/.gemini/config/hooks.json` by hand (B:`README.md:839-873`). Its
  tool-event matcher is `"*"` (B:`README.md:852-853`); agy documents the matcher as a regex (`agy-docs.md:7`) and A
  uses `".*"`: `"*"` is not a valid regex, so PreToolUse/PostToolUse may never fire or the block may be refused. I
- Tests: `crates/haetty-daemon/tests/programs.rs` (sequence, bad JSON, never Claude attention/asking, bypass
  unchanged, OSC, exit, Claude tab keeps its state), `crates/haetty-gui/tests/program_hook.rs` (prints nothing, exit 0,
  gated), all with `haetty_testkit::run_dir` + `isolated` (B:`tests/program_hook.rs:19-37`). C

## 3. Aspect by aspect

| Aspect | A | B | Better, why |
|---|---|---|---|
| State model | agy becomes a `haetty_cc::Claude`. Attention: `Stop` → `Wait` (A:`translate.rs:735-741` asserts it). Ask/asking come only from `PermissionRequest`/`Notification` (`crates/haetty-cc/src/state.rs:129-145`), which A never emits, so `Tab::asking()` (`app.rs:305-307`) and the daemon's input hold (`lib.rs:244-246`) are never set for agy (C). But because a ClaudeInfo exists: (a) message delivery pastes text and Enter into the agy tab when it is idle after a turn (`deliver` A-daemon `:1361-1391` → `msg::deliverable` `crates/haetty-cc/src/msg.rs:279-288` → `orch::ready` `orch.rs:152-164`; `receive: true` by default A-daemon `:1648`) (C); (b) `orch::send` from MCP/coord tasks types into it (`orch.rs:166-171`) (C); (c) desktop notification "Claude Code is waiting for you" at agy's turn end (`app.rs:2481-2522`) (C); (d) Fleet, `haetty wait` and the session browser treat it as Claude (I). A Program-origin write is never held while agy shows its permission card (C, same as any shell tab). Permission answering itself: no code path in A (C). | `ProgramMark`, never `Claude`; `Tab::asking()`, input hold, notifications, `deliverable` untouched (`deliverable(None)` → `Hold::Unknown`, so nothing is delivered into an agy tab) (C). | **B**: A feeds automatic input into agy (the person: "never sends input") and mislabels notifications; B cannot. |
| Hook stdout | Always `{}\n`, "agy's strict protojson hook contract", said to be measured on Windows (A:`report.rs:31-38`, design 23 `:57-59`). | Nothing on stdout (`report.rs:31-48`). agy docs: a decision needs exit 0 + JSON on stdout; non-zero exit, timeout or invalid JSON fail open for user/workspace hooks (logged, ignored); empty stdout not spelled out (`agy-docs.md:11`). So B's hook still reports (the daemon message is sent before exit) and agy goes on; at worst agy logs a parse failure per hook (I). Whether agy ever disables a hook after repeated failures: not documented (I). | **Open**: both observe only. `{}` carries no decision, so it answers nothing. Check one real agy run (A's claim against the docs), then decide; a second hook output rule is a protected-area change (CLAUDE.md "the hook output rules"), so `{}` needs the person's approval. |
| Wire protocol | 34, no change (C). | 35 (C); no pushed branch is at 35 yet (`for-each-ref` scan: all ≤ 34). | B for the frame; A stays compatible. One bump for both in one release. |
| Protected paths | No file of `tools/protected-paths` changed (C, list matched against `git diff --name-only bec3449d`). But it adds a second injected-settings path, a second hook output rule, writes into the shared runtime directory and drives the attention state for agy — all protected areas by CLAUDE.md / RULES #23, in files the list does not name; A itself proposes protecting them later (design 23 `:132-135`). | No protected path changed (C, same check over committed + uncommitted files). Touches the hook path only in `claude_report` (unprotected) and leaves `note_mode` (roles.rs) unchanged, undoing its `hook_mode` for non-Claude tabs (C). | **B**. A passes the path check but not its meaning. |
| hooks.json install | `--install`/`--uninstall` write the person's `~/.gemini/config/hooks.json` (with `.bak`); even `--print` reads it to merge (A:`setup.rs:31-79`). | The person copies the lines from the README; haetty writes nothing (C). | **B**: the person's line "haetty never writes or injects them". |
| `--settings` injection | Every `haetty agy` tab and every agy typed in an integrated shell tab gets `--settings` with haetty's statusLine, without an opt-in; the person's own statusLine is replaced (A-daemon `:1447-1503`, A:`settings.rs:67-80`). | None. | **B**: "no auto-injection"; the status line is not among the customizations the terms name (`agy-terms-notes.md:5`), and it carries personal data. |
| `<run_dir>/bin/agy` proxy | A haetty binary named agy first in PATH, exec'ing the real agy with extra arguments (A:`proxy.rs:146-197`). The agy binary itself is unmodified (C); the terms forbid "modifying or bypassing the runtime" (`agy-terms-notes.md:3`); a wrapper adding a supported flag is probably not that (I), but it is not "the official CLI runs unmodified in a tab" as the person means it. | None: the person runs agy themselves. | **B**. |
| statusLine personal data | The hook process reads the whole stdin (A:`report.rs:79-81`), which includes `email`, `quota`, `plan_tier` (`agy-docs.md:14`); `translate::statusline` keeps only session_id, model/effort, context_window, cost (A:`translate.rs:580-598`). Not kept, not logged, not forwarded (C). A's design doc does not mention these fields (design 23 `:36-46`). | Not used at all (C, B:`README.md:866-868`). | **B**: cleanest; A acceptable only if the status line is approved. |
| transcript.jsonl and brain/ | Read for subagent last message, cache ratio, tokens, AgentView, conversation index (incl. prompts written into `conversations.idx`), resume folder and existence checks (§1). | None (C, B:`README.md:870-873`). | **B**; fix (3) removes A's transcript reads. |
| Pre-edit contents on disk | `edit_bases.before` (up to 32 files, each up to the 2 MiB snapshot cap) saved in `<run_dir>/agy-session-<sid>.json` (0600) on every hook (A:`translate.rs:416-432,151-160`, A:`report.rs:92-94`); removed at exit, close and daemon start (A-daemon `:791,1753,310`). Concurrent hooks (parent and subagents) read-modify-write the same file: lost updates possible (I). | Nothing stored (C). | **B**; fix (2). Better still: keep A's `SessionTrack` in daemon memory (see §5). |
| Commands / file names to logs, files, MCP | Event log line `edit` with the file's base name for every agy edit (A-daemon `:1910-1911` via `:972-983`) (C). `ClaudeInfo` (files with paths, workers with targets: file base names and the first 80 chars of a subagent's `CommandLine`/`query`, A:`translate.rs:253-264` → `crates/haetty-cc/src/agents.rs:18-30`) goes to every subscriber (A-daemon `:1413-1420`) and to Observe/View clients through `GetClaude`/`GetPatches` (`crates/haetty-daemon/src/roles.rs:21-34,236-241`), i.e. remote CLI and MCP (C for the role table; I for what each MCP tool prints). Tab sets keep agy's flags (secrets dropped) like Claude's (C). Hook JSON on the wire is `Secret` (C). | Nothing: only program/state/source in the event log (B:`programs.rs:82`), the mark in `SessionInfo` (C). | **B**. The UI-BRIEF plan (Control-only `ProgramActivity`) is where A's files/commands must go. |
| Tests isolation | Unit tests only; `setup` test in `run_dir`. Isolation rests on `Places` taking `CLAUDE_CONFIG_DIR`'s parent as home (A:`resume.rs:45-55`) — also in production, so a person with a custom `CLAUDE_CONFIG_DIR` gets the wrong agy folder (C). `setup::run` refuses in tests without overrides (A:`setup.rs:82-87`) (C). | Daemon and GUI tests in `run_dir` with isolated HOME; no real program started (C). | **B**. |
| Windows tab naming | No change to `ui::tab_name`; an agy typed in PowerShell keeps PowerShell's path title (I). Direct `haetty agy` tabs are named from the program (I). | `agy ` label before the name when a mark exists (B:`ui.rs:246`) (C); the full name fix is planned (UI-BRIEF:60-66), not written yet (C). | **B**, partly. |
| Sidebar richness | Files, diffs, subagent tree, model/effort/context/cost, git line (C). | State and time only for agy by role split (UI-BRIEF:21-33) (C). | **A**: the reason A is the base for agy. |
| Opt-in | None: on with Claude integration (A-daemon `:1471-1476`). | `programs = off` default (C). | **B**. |

## 4. Rule findings in A, ranked

| # | Finding | Where | Rule / line | Fix branch covers? |
|---|---|---|---|---|
| 1 | haetty itself types into agy: queued messages are pasted with Enter into an idle agy tab, and `orch::send` (MCP/coord) works on it, because the agy tab carries a ClaudeInfo whose `asking` can never be true. | A-daemon `:1361-1391`, `:1614`, `:953-958`; `msg.rs:279-288`; `orch.rs:152-171` | "never sends input", "no automatic input"; RULES #14 spirit (agy's permission card is not detected, so nothing holds) | No |
| 2 | Writes the person's `~/.gemini/config/hooks.json` (`--install`/`--uninstall`) and reads it (`--print`). | A:`setup.rs:31-93`, A:`main.rs:843-850` | "haetty never writes or injects them (protected area, not approved)"; CLAUDE.md user settings files | No |
| 3 | Injects `--settings` (statusLine) into every agy run in integrated tabs through a PATH proxy and `agy_args`, with no opt-in; replaces the person's statusLine. New injected-settings and runtime-directory code outside the protected list. | A-daemon `:1447-1503`, `:1937-1956`; A:`proxy.rs:146-197`; A:`settings.rs:54-80` | "no auto-injection", "official CLI unmodified"; CLAUDE.md protected "the settings haetty injects", RULES #23 "shared runtime directory" | No |
| 4 | Reads agy session files (`transcript.jsonl`, `brain/` index) and writes the person's prompts (80 chars) into `conversations.idx`. | A:`translate.rs:540-551,595-648`; A:`convo.rs:41-140`; A:`queries.rs:185-191,366-375`; A:`agentview.rs:24-56`; A:`resume.rs:128-162`; A:`tabsets.rs:214-224`; A:`app.rs:266,1319` | "no session files"; CLAUDE.md "Not logged: ... prompts" | Yes (3), if it also drops the `brain/` index, `transcript_folder`, `transcript_exists` and AgentView — say so in the fix |
| 5 | File names (and subagent command prefixes) reach the event log, every subscriber, Observe/View (`GetClaude`, `GetPatches`), hence remote CLI and MCP. | A-daemon `:1910-1911`, `:1413-1420`; `roles.rs:21-34`; A:`translate.rs:253-264` | "commands and file names are only shown, never logged or written to a file"; UI-BRIEF:83-88 Control only | No |
| 6 | Pre-edit file contents saved to `<run_dir>/agy-session-<sid>.json`, rewritten on every hook (race). | A:`translate.rs:416-432,151-160`; A:`report.rs:92-94` | "never ... written to a file"; RULES #12 ("no cache files" for hooks; the check only scans `haetty-cc`) | Yes (2); the race remains while the file exists |
| 7 | A second hook output rule (`{}` on stdout) outside the protected `report.rs`. | A:`report.rs:31-38` | CLAUDE.md protected "hook output rules" | No (needs a real-agy check and the person's approval) |
| 8 | Reads `~/.gemini/config/*` and `~/.gemini/antigravity-cli/mcp_config.json` (MCP configs often hold keys; only names are kept) and mixes agy counts into Claude tabs' Tools line. | A:`toolset.rs:93-119`; A:`queries.rs:229-237` | DESIGN-BRIEF:70-71 ("Do not read ... `~/.gemini`"), `agy-docs.md:17` ("avoid ~/.gemini entirely"); UI-BRIEF:89-91 | No |
| 9 | agy notifications say "Claude Code ..."; `fgproc` calls agy Claude, so the session browser's "Claude without integration" logic and B's colour mark would see agy as Claude. | `app.rs:2516-2521`; A:`fgproc.rs:12`; A:`convos.rs:98` | correctness; UI-BRIEF:46-52 | No |
| 10 | A new conversation in the same tab becomes a subagent: the root id is fixed at first sight (`root_id` replaced only on a `SessionStart` with the same id) and the track file lives until the tab ends. agy's `rootConversationId` (`agy-docs.md:10`) is not read. | A:`translate.rs:333-352` | correctness | Yes (1); suggest using `rootConversationId` |
| 11 | `Places` uses `CLAUDE_CONFIG_DIR`'s parent as home in production. | A:`resume.rs:45-55` | correctness, test isolation by side effect | No |
| 12 | Design number 23 is taken by `origin/haetty/sysbar` (`docs/design/23-sysbar.md`, DESIGN row 23). | `git ls-tree` per branch | doc numbering | No |
| 13 | Only unit tests; Linux not built or gated; no integration test of the hook, proxy or sidebar. | A history `:63-88` | RULES #27, #22 | No (AGY3/AGY4) |

## 5. Merge proposal (after `windows/2026-12-27-agy-fix` is pushed)

Keep from A:
- crate `haetty-agy` with `translate` (edit/write → Edit/MultiEdit/Write + structuredPatch, `invoke_subagent` →
  subagent tree, generic tool targets), `launch::kept` and `resume_args` (resume by the hook's `conversationId`, no
  `brain/` existence check), `is_agy`, the pre-edit snapshot in the hook process, `refresh_git` for agy tabs.
- Drop or park for the person: `setup --install/--uninstall` (keep at most `--print` of haetty's block alone, without
  reading the person's file); proxy `<run_dir>/bin/agy`, `agy_args`, the statusLine path and `statusline --agy`
  (record in `waiting-for-person.md`: status line wanted? it carries email/quota); `toolset` `~/.gemini` reads;
  `fgproc` agy match; `transcript`/`convo`/AgentView agy parts (fix 3).

Keep from B: `ProgramKind/State/Source/Mark`, protocol 35, `programs = off|on`, `program_report` before anything
Claude, `programs/agy.rs` as the one agy state table, all shared consumers (tab mark, label, sidebar lead, Fleet,
`haetty wait`), Codex and OpenCode tables, the tests.

How A's state becomes a ProgramMark (source Hooks):
- An agy tab never gets `s.claude`. Its state is `programs::agy::step` → `apply_program` (B, unchanged), so tab mark,
  sidebar header, Fleet and `haetty wait` read only `SessionInfo.program_mark`/`ScreenView.program_mark`. B's
  `Tab::program_mark()` returns None whenever `claude.is_some()` (B:`app.rs:296-298`), so this is required, not
  optional.
- A's activity (files, patches, workers, model) goes into a separate per-session slot, e.g. `Sess.program_activity`
  holding a `haetty_cc::Claude` used only as a reducer for files/patches/workers, never read by `input_held`,
  `deliverable`, `attention_changed`, `note_mode` or Fleet's Claude rows; sent only to Control clients as
  `DaemonMsg::ProgramActivity` (UI-BRIEF:83-88), not through `GetClaude`/`GetPatches` for Observe, not into the event
  log (no `log_line` for it). I: this is the smallest change that keeps A's sidebar and diff without A's findings 1, 5, 9.
- Move `translate::hook` into the daemon: `program_report` calls it on the raw agy JSON with a `SessionTrack` kept in
  daemon memory per session, so `agy-session-<sid>.json` disappears (finding 6 and its race) (I).

Entry point: `haetty program-hook agy [EVENT]` survives (gated by `programs = on`, PROGRAM checked). It needs agy's
edit snapshot, which `haetty_cc::report::main` takes only for a Claude-shaped `PreToolUse` (`report.rs:61,80-89`), and
`report.rs` is protected: so `program-hook agy` calls `haetty_agy::report::main` (A's reporter, minus the state file,
sending the raw JSON plus the snapshot as `agy:EVENT`). Stdout: empty unless one real agy run shows `{}` is needed; if
it is, the `{}` rule is a protected-area commit with the person's words. `haetty hook --agy` is dropped (or kept one
release as an alias for the Windows testers who already added it; I). Windows: `haetty-headless program-hook agy` in
place of `agy-hook`, if the GUI-subsystem `haetty.exe` misbehaves under `cmd.exe` (I, A's reason for headless is not
written down). Fix B's README matcher `"*"` → `".*"`.

`programs/agy.rs`: keep, as the state table the daemon calls for the mark; A's translate never decides state.

Order:
1. Push `windows/2026-12-27-agy-fix` on A (fixes 1-3).
2. Finish and merge B phase 1 (protocol 35) into `main` after its gate; it touches no agy activity.
3. New branch from `main`: bring in `haetty-agy` (A + fix), rewired as above; remove the parts listed under "drop";
   add integration tests (fake agy payloads through `program-hook`, Observe gets no activity, event log has no file
   name, no paste into an agy tab, no file in the run dir).
4. Then UI-BRIEF's program sidebar template fills its agy slots from `ProgramActivity`.

Expected conflicts when A is brought onto B (both edit them): `crates/haetty-gui/src/main.rs` (the `hook`/`statusline`
match, A `:821-855` against B `:820-856`: certain), `crates/haetty-daemon/src/lib.rs` (session exit A `:788-791`
against B `:791-796`; `Sess` init A `:1639` against B `:1630`), `crates/haetty-gui/src/app.rs` (Tab fns A `:249-279`
against B `:293-321`; restore A `:1272-1324` near B `:1221-1229`), `app_sidebar.rs`, `convos.rs`, `tabsets.rs` (B adds
`program_mark: None` literals), `Cargo.lock`, `docs/CHANGELOG.md`, `docs/DESIGN.md`.

Protocol: A needs none; it rides on B's 35. A `ProgramActivity` message added before the release stays inside 35. If
`haetty/sysbar`, `haetty/rd1` or `windows/2026-12-26-keychain-kc1` (all at 34 now) bump first, the later merge takes the
next number and updates the two version tests.

Design numbers: `main` has 01-20. Pushed unmerged branches already use 21 (`haetty/layout`, `haetty/tabwidth`,
`haetty/tv2*`, `haetty/rd1`, `windows/2026-12-25-layout`), 22 (`haetty/layout`, `haetty/orch`, `haetty/rd0`,
`haetty/rd1`, `windows/2026-12-2*-keychain*`) and 23 (`haetty/sysbar`, and A). B's §18.5-18.7 collide with nothing (18
has §18.1-18.4 on `main` and in B today). Recommendation: fold A's design 23 into 18 (§18.8 "agy integration") and
drop the DESIGN row 23 A adds.

## 6. Overlapping files (against merge base `bec3449d`)

- A (33 files): `Cargo.lock`, `Cargo.toml`, `crates/haetty-agy/**` (12), `crates/haetty-daemon/{Cargo.toml,src/lib.rs,src/queries.rs}`,
  `crates/haetty-gui/{Cargo.toml,src/agentview.rs,app.rs,app_sidebar.rs,convos.rs,fgproc.rs,main.rs,tabsets.rs}`,
  `crates/haetty-headless/{Cargo.toml,src/main.rs}`, `docs/{CHANGELOG.md,DESIGN.md,code/haetty-agy.md,design/23-antigravity.md,history/2026-12-27-windows-agy.md}`,
  `tools/windows-env.ps1`.
- B (committed 4ad9c7a1 + `git status --short`, 45 files): see `git -C .../PROGRAMS status --short`; new untracked:
  `crates/haetty-daemon/src/programs.rs`, `crates/haetty-daemon/tests/programs.rs`, `crates/haetty-gui/tests/program_hook.rs`.
- Both: `Cargo.lock`, `crates/haetty-daemon/src/lib.rs`, `crates/haetty-gui/src/app.rs`, `crates/haetty-gui/src/app_sidebar.rs`,
  `crates/haetty-gui/src/convos.rs`, `crates/haetty-gui/src/main.rs`, `crates/haetty-gui/src/tabsets.rs`, `docs/CHANGELOG.md`.
- Neither touches a path of `tools/protected-paths`.

## 7. Fix branch 1160e2c4 (checked 2026-12-27) and merge proposal

Read only, no cargo. "F:" = the file on `origin/windows/2026-12-27-agy-fix` (1160e2c4, one commit on d42e6bd6), read
with `git show` / `git diff d42e6bd6 F`. "F-daemon" = F:`crates/haetty-daemon/src/lib.rs`, "F-app" =
F:`crates/haetty-gui/src/app.rs`. B is now `haetty/programs` 265f38b0 (2 commits on `bec3449d`, clean tree) plus
`stash@{0}` "programs-rest" (06:04): the daemon `programs.rs`, `program-hook`, README, sidebar, Fleet, `wait`, config
and their tests sit in that stash, not in a commit. B's §18.5–18.7 are on the local branch `haetty/programs-docs`
(7a454d8b), not in B. C = CONFIRMED, I = INFERRED.

### 7.1 Every finding of §3–§4 against 1160e2c4

| Finding | Status in 1160e2c4 | Where on F, how checked | |
|---|---|---|---|
| §4-1 Message delivery pastes into agy tabs | **Fixed for the daemon queue and the palette.** An agy tab still gets `s.claude`: a direct `haetty agy` tab gets `Claude::default()` even with the status-line switch off (F-daemon `:1626-1628`, new), a shell tab gets one from the proxy branch of `claude_report` (`:957-963`). What now stops input: `Sess::runs_agy()` = `s.agy` (set from the latest report's `haetty_agy` mark, `:975`) or the tab's program is agy (`:255-257`). `send_message` refuses a send to such a session (`:1044-1046`); `deliver` returns early for it (`:1373`), so queued and relayed messages stay Queued. GUI: `Action::MessageWorker` refuses in an agy tab (F-app `:2195-2196`, `Tab::runs_agy` `:250-253` = program agy or `launch_args` starting with `agy` from the proxy). Tests: F:`tests/relay.rs:368` (queued stays Queued, direct send refused, delivered after a Claude report), no test for the palette path. | diff + read of each site | C |
| §3 (b) `orch::send` | **Mostly fixed.** Its one caller, `Pick::Message` (F-app `:3113`), is reached only through the gated `MessageWorker` prompt; it does not re-check `runs_agy` when the text is sent (a shell tab that starts agy while the prompt is open would pass). | read F-app `:2190-2200`, `:3110-3125`; `git grep orch::send` | C / I |
| §3 (c) "Claude Code is waiting" notice | **Changed:** the notice still fires at an agy turn end, now worded "agy is waiting for you" (F-app `:2514-2515`). B keeps notifications Claude-only. Not covered by the person's answers. | diff | C |
| §4-2 hooks.json `--install/--uninstall` | **Changed per answer A (가):** unchanged code, written only when the person runs `haetty hook --agy-hooks --install` (F:`setup.rs:31-93`, dispatch F:`crates/haetty-gui/src/main.rs:842-849`); no other caller (`git grep setup::run`). `--print` still reads `~/.gemini/config/hooks.json` to merge (F:`setup.rs:32-41`). | read + grep | C |
| §4-3 `--settings` via `bin/agy` proxy | **Changed per answer B (나):** new setting `agy-status-line`, default false (F:`config.rs` row after `claude-integration`); it travels as `HAETTY_AGY_STATUS_LINE=1` in the tab's env (F:`settings.rs:11-22`, set in F-app `:1408`, `app_remote.rs`, `coord.rs:388`); `agy_args` and the proxy file need it (F-daemon `:1456-1460`, `:1497-1516`; F:`proxy.rs:155,161`). **Still open:** `<run_dir>/bin/agy` is still linked and first in every integrated shell tab's PATH with the switch off (F-daemon `:1953-1972`), still execs the real agy and still reports agy's kept arguments (F:`proxy.rs:157-160,207-217`); the record says that is for the refusal, the notice and the restore. Test `an_agy_tab_gets_a_settings_file_only_with_its_own_switch` is `#[cfg(windows)]` (F:`tests/daemon.rs:903-905`). | diff + read | C |
| §4-5 File names in the event log | **Fixed for the event log:** `edit` lines carry no `file` for marked events (F-daemon `:1923-1925`), `correction` lines leave `file` empty (F:`corrections.rs:62-63`). | diff | C |
| §4-5 Targets reaching Observe/MCP via GetClaude/GetPatches | **Still open.** `roles.rs` is unchanged against `bec3449d` (`git diff --quiet`); `GetClaude`/`GetPatches` are allowed to Observe for an observable session (F:`roles.rs:182-191,235-255`); `push_claude` sends the whole `ClaudeInfo` (files, workers with targets, first 80 chars of `CommandLine`/`query` via `generic_tool_input`, F:`translate.rs:155-166`) to every subscriber (F-daemon `:1422-1428`). | diff + read | C |
| §4-8 toolset reading `~/.gemini` | **Changed per answer C (다):** `merge_into` reads only `.agents/{skills,plugins,hooks.json,mcp_config.json}` from the tab's folder up to the project root (F:`toolset.rs:92-105`); no `~/.gemini`, no `.agent`. Remaining: (a) still merged into every tab's Tools line, Claude tabs included (F:`queries.rs:222`); (b) with no `.git` the root is the folder itself (F:`haetty-cc/src/toolset.rs:42-44`), so a tab opened in `~` reads `~/.agents` — not `~/.gemini`, so answer C holds, but the record's "leaves out `~/.agents`" does not. | read | C |
| §4-9 `fgproc` counting agy as Claude | **Fixed:** `claude`/`claude.exe` only, with a test (F:`fgproc.rs:12,43`); the session browser's "Claude without integration" filter skips agy by program (F:`convos.rs:91`). | diff | C |
| §4-4 `brain/` index with 80-char prompts | **Fixed:** `convo.rs` deleted, both refresh calls removed (F:`queries.rs` `conversations`, F:`convos.rs:19-22`). Rows written into a tester's `conversations.idx` by d42e6bd6 may stay there until the index drops them (I). | diff | C / I |
| §4-10 subagent misdetection | **Fixed:** `Speaker::of` uses `rootConversationId` (F:`translate.rs:15-26`); a child's events carry `agent_id` and no `session_id` (`:28-35`); test `a_second_top_level_conversation_is_a_new_session_not_a_subagent` (`:339-354`). Evidence: one real `agy -p` run with a workspace hook, recorded in the history file. | read | C |
| §4-6 pre-edit contents on disk | **Fixed:** no state file; `report::run` keeps nothing (F:`report.rs:60-88`); the two `remove_file(state_file)` calls are gone; the daemon completes `PostToolUse` from the patch it holds (F:`translate.rs:50-66`, called at F-daemon `:976`, F:`corrections.rs:48`). The snapshot still goes over the wire as `PreSnapshot`, in memory only. The race is gone with the file. | diff | C |
| §3 transcript reads | **Fixed (removed):** `transcript.rs`, `tokens_of` fallback, AgentView parsing, `learn_claude_folder`, `transcript_exists` gone; restore checks only `valid_id` (F-app `:1324`) and shell tabs by saved args (F:`tabsets.rs:214-222`). Whether transcripts are read at all is still with the person. | diff, `git grep brain\|transcript_path` | C |
| §4-7 `{}` hook stdout rule | **Still open:** unchanged (F:`report.rs:30-37`; design 31 `:61-63`). The record's real run used a hook that only logged its input; it does not say whether that hook printed `{}` or nothing, so there is no new evidence for the rule (I). | read | C / I |
| §4-11 `CLAUDE_CONFIG_DIR` parent as home | **Still open**, now only for the hooks path: `config_dir_of` (F:`resume.rs:11-29`) → `--install` writes beside a custom `CLAUDE_CONFIG_DIR`'s parent. | read | C |
| §4-12 design number | **Fixed:** `31-antigravity.md`, DESIGN row 31; line 3 says it extends 18. | diff | C |
| §4-13 tests | **Still open:** Windows only; Linux not built, no window script, no real agy inside haetty (record "Checks"). | record | C |
| §3 Hook entry not gated | **Still open:** `haetty hook --agy EVENT` reports whenever `HAETTY_SESSION_ID` is set, with no setting (F:`main.rs:841`); B's `program-hook` needs `programs = on`. | read | C |
| Tab sets keep agy's flags | **Unchanged:** saved as `claude_args` with `agy` first (F:`launch.rs:103-113`), secrets dropped, like Claude's. | read | C |

### 7.2 New problems in 1160e2c4 (every changed hunk read)

1. **A nested agy writes over a Claude tab's state.** The record notes that a globally installed hooks block makes an
   `agy -p` run by Claude Code report into Claude's tab. On F that report goes into the tab's Claude state:
   `claude_report` applies any marked event to whatever `s.claude` exists (F-daemon `:964-979`); agy's `SessionStart`
   takes `claude_session`, its `Stop` sets `busy = false`, `turns += 1`, attention Wait and clears `asking` when later
   than the ask (F:`haetty-cc/src/state.rs:156-175`). While `s.agy` is true nothing is delivered, but the next Claude
   report (a status line is enough) sets `s.agy = false` (`:975`) and `deliver` runs (`after_report`). If Claude Code was
   in a permission card when the background `agy -p` stopped, `asking` is now false and a queued message could be
   pasted with Enter into that card. C for each step; I that the sequence happens (needs a backgrounded `agy -p` that
   ends during a permission card, hooks installed by the person). B's routing cannot do this: `program_report` never
   touches `s.claude`.
2. **`s.agy` is a last-report flag, not a tab fact.** Any Claude report clears it, any agy report sets it (`:975`); a Claude
   tab briefly refuses messages ("runs agy") after a nested agy report (C). A shell tab whose agy has no hooks and whose
   earlier Claude ended without `SessionEnd` keeps a stale Claude state and `s.agy = false`; the daemon does not look at
   the proxy's `agy` arguments (`launch_args`) the GUI uses (I, low).
3. `HAETTY_AGY_STATUS_LINE` is set into every tab's child environment (F-app `:1408`, all programs), harmless but visible
   to every program; a `CreateSpec` from another client carrying it turns the status line on (I, low).
4. The direct `haetty agy` tab now always gets `Claude::default()` (F-daemon `:1626-1628`) — deliberate, but it is the
   opposite of B's "an agy tab never gets `s.claude`" (C).
5. The only test of the new switch is Windows-only (C). Nothing else new: no protected path touched (C,
   `tools/protected-paths` against `git diff --name-only bec3449d F`), no `haetty-proto` change (C), the `// SAFETY:`
   line in F:`proxy.rs:201` was already in d42e6bd6 and the record says `check-comments.sh` passed (I: allowed form).

### 7.3 Merge proposal into the common frame

**Order (recommended: B first).**
1. B finishes phase 1 (commit the stash, protocol renumbered to **37** per the person's numbering — `wire.rs:11` is 35
   today — fix the README matcher `"*"` → `".*"`), passes its gate and merges to `main`. It touches no agy activity.
2. A new branch from that `main`, e.g. `haetty/agy`, brings in `crates/haetty-agy` from F and rewires it as below; A's
   two branches are not merged as they are.
3. Then UI-BRIEF's program sidebar fills its agy slots from `ProgramActivity`.

Cost of B first: A's daemon and GUI wiring (~15 call sites in `lib.rs`, 9 in `app.rs`) is rewritten, not merged; one
more Windows run of the new branch. Cost of A first: `main` would carry agy-as-Claude (7.2-1, Observe exposure, the
unapproved `{}` rule) and B would have to undo `Claude::default()` for agy tabs, `Sess.agy` and the notice; A also has
never been built on Linux (AGY4). Neither order needs a protocol bump for A (C: no `haetty-proto` change).

**What stays.** From A (+fix): `haetty-agy`'s `translate` (edit/write → Edit/MultiEdit/Write + patch from daemon memory,
`invoke_subagent` → worker tree by `rootConversationId`, generic tool targets), `report::timed_snapshot`, `launch::kept`,
`resume_args`, `settings` (`ours`, `merge`, `hook_block` with `".*"`), `setup` (person-run only, answer A), `toolset`
(project `.agents` only, answer C; shown on agy tabs only, not merged into Claude tabs' line — UI-BRIEF:90-92), `proxy`
only while `agy-status-line` is on, `refresh_git` for agy tabs, `is_agy`. Dropped: `Sess.agy`, `Tab::runs_agy` (replaced
by the mark), `Claude::default()` for agy tabs, `complete`'s call in `claude_report`/`corrections`, the agy branch of
`log_line`. From B: `ProgramKind/State/Source/Mark`, `programs = off|on`, `program_report` before anything Claude,
`programs/agy.rs` as the one agy state table (keep; A's translate never decides state), all shared consumers (tab mark,
label, sidebar lead, Fleet, `haetty wait`), Codex/OpenCode, its tests, `program-colour`, `sidebar-fold-empty`.

**agy state becomes B's ProgramMark (source Hooks).** The reporter sends agy's raw JSON as `ClientMsg::Hook { event:
"agy:EVENT", snapshot }`; `claude_report` diverts it to `program_report` (B, stash `programs.rs:20-41`), which runs
`programs::agy::step` → `apply_program` → `SessionInfo.program_mark`/`DaemonMsg::Program`. Tab mark, sidebar header,
Fleet and `haetty wait` read only that. An agy tab never gets `s.claude` (required: B's `Tab::program_mark()` is None
while `claude.is_some()`, stash `app.rs:296-298`). Input: `deliverable(None)` → `Hold::Unknown`, so nothing is ever
delivered or `orch::send`-ed into an agy tab without any agy-specific check (C, `msg.rs:279-280`, `orch.rs:152-153`);
keep F's `send_message` refusal, keyed on `program_mark.program == Agy || is_agy(program)`, for a clear error.

**Sidebar/diff data: a Control-only activity slot, not `s.claude`.** In the same `program_report`, for kind Agy, call
`haetty_agy::translate::hook` on the raw JSON and feed the outputs into `Sess.program_activity: Option<Claude>`, used
only as a reducer (files, patches, workers, model from the status line) and never read by `input_held`, `deliverable`,
`attention_changed`, `note_mode`, notifications or Fleet's Claude rows. Push it as `DaemonMsg::ProgramActivity` (B's
planned message, UI-BRIEF:83-88, extended with patches and workers) only to subscribed Control clients, from `lib.rs`
(no new request, so `roles.rs` — protected — stays untouched); no `log_line`, no `GetClaude`/`GetPatches` for it. The
GUI keeps it per tab and the Files list, diff overlay `d`, docked diff and inline diff read it when the tab has no
Claude (I: the diff views now read `tab.claude` only; this is the largest GUI change). This also closes 7.2-1/2 and
§4-5's Observe exposure.

**One hook entry point:** `haetty program-hook agy [EVENT]` (B), gated by `programs = on`, calling a trimmed
`haetty_agy::report::main` (stdin cap, edit snapshot, raw JSON as `agy:EVENT`; no translation in the hook process).
`haetty_cc::report` stays untouched (protected). Stdout: empty, unless the person approves `{}` after one real agy run
with an empty-stdout hook — then `{}` lands in a "protected area, approved" commit and `crates/haetty-agy/src/report.rs`
goes into `tools/protected-paths`. Windows: `haetty-headless program-hook agy` replaces `agy-hook`. `hook --agy` and
`agy-hook` stay one release as aliases for Windows testers who installed d42e6bd6's block (I); `--agy-hooks
--print/--install` writes the `program-hook agy` lines. `statusline --agy` stays, behind `agy-status-line`.

**Settings.** `programs` (B, off) is the master switch for agy; `agy-status-line` (A, off) needs `programs = on` and
`claude-integration` (for the proxy folder); link `bin/agy` only when it is on (proposal, 7.4-4). `program-colour` and
`sidebar-fold-empty` (B, off) need nothing from A; an agy tab with hooks off and no status line has an empty sidebar and
folds when `sidebar-fold-empty = on`. Notifications for agy (7.4-3) would read the mark (Done/Waiting), not attention.

**Protocol.** A: none (C). B: 37 (renumber from 35; second to merge renumbers). `ProgramActivity` is appended inside
the same number while unreleased.

**Docs.** Keep `design/31-antigravity.md`, rewrite §31.2 for mark + activity slot + `program-hook`, drop "No wire
protocol change" (the branch rides on 37) and the "no typing" paragraph's `runs_agy` wording. 18 gets no number change;
§18.5–18.7 (on `haetty/programs-docs`) link to 31, and §18.7 "haetty writes the hook lines itself (not approved)" records
answer A (a person-run `--install` only). DESIGN row 31 from F; one CHANGELOG entry per branch; `docs/code/haetty-agy.md`
rewritten for the trimmed reporter.

**Expected conflicts** (`git diff --name-only bec3449d F` against B's committed diff + stash; B still changing, so
re-run before the merge). 12 shared files:

| File | Resolution |
|---|---|
| `Cargo.lock` | regenerate |
| `README.md` | keep both rows; B's agy section uses `program-hook agy` and `".*"`; A's `agy-status-line` row says it needs `programs = on` |
| `crates/haetty-daemon/src/lib.rs` | B's `:` divert first in `claude_report`; drop F's `*agy`/`complete` lines (`:964-976`), `Sess.agy`, the agy `log_line` arm; keep F's `agy_args`/proxy switch; `deliver` drops `runs_agy` |
| `crates/haetty-daemon/tests/daemon.rs` | keep both (B's change is `app: None` literals); make F's switch test portable |
| `crates/haetty-gui/src/app.rs` | `Tab::runs_agy` → mark; B's `program_mark` refresh block beside F's notice; `session_env` keeps `set_status_line` |
| `crates/haetty-gui/src/app_sidebar.rs` | F's "no record" note goes; B's program lead stays |
| `crates/haetty-gui/src/config.rs` | both settings, adjacent rows; merge test literals |
| `crates/haetty-gui/src/convos.rs` | F's removal + B's `program_mark: None` literal; no overlap in lines |
| `crates/haetty-gui/src/coord.rs` | F's `set_status_line` + B's test literal |
| `crates/haetty-gui/src/main.rs` | one dispatch: `program-hook` (B) + `hook --agy`/`--agy-hooks`/`statusline --agy` (F) in the same match — certain conflict |
| `crates/haetty-gui/src/tabsets.rs` | F's `agy_shell_resume` + test, B's literal |
| `docs/CHANGELOG.md` | both entries |

Not shared but coupled: F's `tests/relay.rs` (rewrite to send `agy:` events), `haetty-headless/src/main.rs`
(`program-hook`), `queries.rs` (toolset only on agy tabs), B's `fleetview.rs`/`wait.rs`/`sidebar.rs` (read the mark,
nothing to change).

### 7.4 What still needs the person

1. Transcripts: read agy's transcripts at all (tokens, subagent record, `STATUS:`, cache ratio, session-browser rows), or stay as F has it (none)?
2. Merge order: B phase 1 first, then a rewired `haetty/agy` branch (recommended), or A first?
3. Notifications at an agy turn end ("agy is waiting for you"): wanted, behind `programs = on`?
4. `bin/agy` proxy with `agy-status-line` off: drop it (recommended; shell-tab restore then has no saved agy flags) or keep it for the flags?
5. `{}` on agy hook stdout: approve as a protected-area rule after one real agy run with an empty-stdout hook, or keep stdout empty?
6. agy files, commands and diffs only to the person's own windows (Control), not to observers or MCP (recommended per UI-BRIEF) — confirm.
7. `hook --agy` / `agy-hook` kept one release as aliases for the Windows testers, then removed?

## 8. Step 3 review (origin/windows/agy-haetty-agy-step3 8ca4169d on 1160e2c4), read only, 2026-12-27

Nothing built or run; read with `git diff 1160e2c4 8ca4169d` and `git show`.

Must fix:
1. `tasks::at_once_allowed` checks Gemini CLI's flags, not agy's. `--yolo`, `--approval-mode`, `--no-sandbox`,
   `--bypass-sandbox` are not in agy's own option table (`haetty-agy/src/launch.rs` OPTIONS: `--mode` One,
   `--sandbox` None, `--dangerously-skip-permissions` None). So `agy --mode auto` and `agy --mode accept-edits` pass,
   and `--sandbox` (a switch) swallows the next argument as its value: `agy --sandbox --mode auto` passes and `auto` is
   never looked at. Path: `mcptask.rs:135` and `app.rs:1708` (`mcp_task_at_once`), so an MCP caller can start an
   auto-approving agy worker without the person's yes. Fix: allow-list for agy (only `--model`, `--effort`, `--mode
   plan`, `--mode default` if it exists, `--sandbox`), refuse everything else; tests for `--mode auto`,
   `--mode=accept-edits`, `--sandbox --mode auto`.
2. Two marker lists. `report.rs` CLAUDE_ENV_MARKERS has `CLAUDE_CODE_ENTRYPOINT`; `haetty_core::CHILD_MARKERS`
   (stripped from every tab at spawn, core lib.rs:138) does not. A haetty started from a shell that Claude Code made
   (dev builds run by an agent, or the person starting haetty from a Claude tab of another terminal) passes
   `CLAUDE_CODE_ENTRYPOINT` into every tab, and every agy tab then reports nothing. Fix: one list in haetty-proto used
   by both, with `CLAUDE_CODE_ENTRYPOINT` added to the strip list; a test that the two agree.
3. statusLine asks never clear by themselves. The synthetic `PermissionRequest` sets `asking` (haetty-cc state.rs
   :129-136); only a later PreToolUse/UserPromptSubmit/Stop hook clears it (:100-110, :168-175); a statusLine with
   `tool_confirmation_pending: false` clears nothing. With the statusLine switch on and the hooks.json block not
   installed (allowed by A and B separately), the tab stays "asks" and holds input until the tab ends. Fix: send the
   clear (or nothing at all) when pending goes false, or only send the ask when the hooks block is known installed; a
   test with statusLine only. Also unverified: that statusLine `session_id` equals the hooks' root `conversationId`
   (`statusline` overwrites `claude_session` from it).

Answer to the coordinator's `runs_claude` question: layer 1 closes the `agy -p` case on its own, because every tab is
spawned with CHILD_MARKERS removed and Claude Code sets `CLAUDECODE` for its tool shells, so an agy started by Claude
carries it and an agy started by the person does not. The daemon guard's window (a shell tab whose Claude has not
reported yet) is practically shut: Claude's SessionStart arrives before it can run any tool; with no Claude hooks at
all there is no Claude state to break. One real gap: `runs_agy` now also reads `s.launch_args`, which only a proxied
run updates (roles.rs:145-150). A shell tab that ran `agy` through the proxy and later runs `claude` by a path that
skips the proxy keeps agy's args: `runs_claude` is false (guard off) and Claude message delivery in that tab is
refused. Minor; reset `launch_args` when the foreground program exits, or prefer `s.claude` reports newer than the
args.

Questions for the person (not bugs):
- `tool_confirmation_pending` from statusLine: B approved the switch; whether its value may drive "asks" was not asked
  (the statusLine input also carries email, quota and plan tier; only the boolean is used).
- `{}` on hook stdout (§7.4 question 5) is now printed on the early exit too; still no real-run evidence.
- agy at-once MCP workers: an MCP task starts agy with the task text as its prompt without the person confirming.
  Whether that counts as "자동 입력" under the agy guard line is the person's call.

Carry-over to the ProgramMark plan (§7): `at_once_allowed` is pure (program, args) and `coord::worker_env` is env
hygiene; both carry over unchanged once (1) is fixed. `send_worker_message`'s refusal stays. Nothing else in step 3
needs to change for the plan; `Seen.agy` and `toolset_of(folder, agy)` match it.

Fine as built: HOME skip in `merge_into` (also covers a dotfiles git repo at HOME), `Seen.agy` keeping `.agents`
counts off Claude tabs and Claude's toolset off agy tabs, the `corrections`/`note_mode` guards, the JSON parse moved
before the proxy branch, `without_resume` for agy restore, the worker env drop list.
