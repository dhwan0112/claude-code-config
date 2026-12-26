# 18. Other agent programs in haetty: the options (design only)

Stage AR2 of STAGES "PR", from the review's P2-A ([history/2026-12-21-architecture-proposal-review.md](../history/2026-12-21-architecture-proposal-review.md))
and the facts in [upstream/agent-programs-2026-12.md](../upstream/agent-programs-2026-12.md). Nothing is built; the
person decides whether "Tier 2" belongs in haetty at all (NORTH-STAR point 3 says "optimised for Claude Code") and
whether scraping may ever decide a state.

## 18.1 What the facts change

- **OSC 7501 is not Claude Code's alone any more:** OpenCode documents it as an opt-in result badge (`done`, `error`).
  haetty already reads OSC 7501 as marks only, for SSH tabs of hosts without the daemon (setting `program-status`,
  default `off`; stage T1·P-R1). An OpenCode with the badge on would already show its `done` and `error` there, with
  nothing built. Codex and Gemini CLI document no OSC 7501.
- **Two of the three have hooks shaped like Claude Code's:** Codex (PreToolUse, PermissionRequest, PostToolUse,
  UserPromptSubmit, Stop, SessionStart, SessionEnd; `session_id`, `transcript_path`, `cwd` on stdin) and Gemini CLI
  (BeforeTool, AfterTool, Notification, SessionStart, SessionEnd; the same three fields). A thin manifest per program
  (which events mean busy, waiting, asking; where the transcript is) could feed the same state haetty keeps for Claude
  Code. Both need the program's own config to name haetty's hook command: for Claude Code that is the injected
  `--settings` (a protected area); for these it would be a new injection of the same kind, or the person's own config.
- **OpenCode is observed differently:** an HTTP event stream and plugins rather than hooks, and its permission questions
  can be answered from outside (a plugin reply, an API endpoint). haetty would only read; nothing of the reply side is
  for haetty (CLAUDE.md: only a key the person pressed answers a question).
- **Gemini CLI's own scope narrowed:** its README says it is now for Code Assist Standard and Enterprise licences; the
  person's use of it is not known here.

## 18.2 The options

| Option | What haetty does | Protected areas | Cost |
|---|---|---|---|
| (a) Nothing more | OSC 7501 marks on SSH tabs, as now; OpenCode's badge already shows there | none | none |
| (b) OSC 7501 on local tabs | the `program-status` marks for a local tab running any program that reports OSC 7501 (OpenCode today) | the tab mark's rules; DESIGN §2 if the mark's look changes | small: the path exists |
| (c) Hook manifests (Codex, Gemini CLI) | a `[program]` manifest: events to states, the transcript path; the hook command is haetty's `hook` for that program; observe only | a new settings injection per program (like `settings.rs`); the input hold and `Ask` stay Claude Code's | a stage per program; the injection needs the person's approval |
| (d) OpenCode's event stream | a read-only client of `GET /api/event` for a tab running OpenCode | none if only read; the person decides whether haetty may connect to another program's local server | a stage; the stream is "volatile by contract" |
| (e) Scraping that decides a state | the screen read (as `haetty wait screen`) decides busy or asking | conflicts with "observe only through hooks, status line, transcripts" | not recommended |

Recommended, as a reversible order: (a) now; (b) if the person runs OpenCode in haetty, since it reads what OpenCode
already reports; (c) and (d) only for a program the person names; (e) not.

## 18.3 The name

`haetty-agents` clashes with `crates/haetty-cc/src/agents.rs` and the sidebar's Agents (Claude Code's subagents). If a
crate is ever made: `haetty-programs` (the review's alternative). A module inside `haetty-cc` would need the crate's
name to stop saying "cc": not recommended. No crate is made now.

## 18.4 What the person decides

1. Whether Tier 2 (options (b) to (d)) belongs in haetty at all. Follows: "no" closes it; "yes" picks the programs.
2. Whether scraping may ever decide a state (option (e)). Recommended: no.
3. Whether an isolated run of a program may check the facts marked *(summary)* (nothing has run; a run needs its login,
   which is the person's).
