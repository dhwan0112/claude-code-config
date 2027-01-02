# 18. Other agent programs in haetty: the options, the decisions and what is built

Stage AR2 of STAGES "PR" (§18.1 to §18.4 are the 2026-12-21 options; §18.5 onward are the 2026-12-27 decisions and what
follows), from the review's P2-A ([history/2026-12-21-architecture-proposal-review.md](../history/2026-12-21-architecture-proposal-review.md))
and the facts in [upstream/agent-programs-2026-12.md](../upstream/agent-programs-2026-12.md). §18.1 to §18.4 are the
options as they were put to the person; §18.5 records the person's decisions (Tier 2 belongs in haetty, scraping never
decides a state) and §18.6 says what is built.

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

## 18.5 Decided 2026-12-27

The person's choices, which close §18.4 and pick among §18.2's options:

1. Tier 2 belongs in haetty: **agy first**, then **OpenCode** and **Codex**.
2. **No Gemini CLI** (its free individual users moved to agy; [upstream/agent-programs-2026-12.md](../upstream/agent-programs-2026-12.md)).
3. **No scraping** (option (e)): a screen read never decides a state.
4. **Read only:** haetty never answers another program's permission question, never sends it input, never relays a
   model, never reads or moves its login tokens or passwords.
   **Changed 2027-01-02** (item 253, "설계 권고대로 진행바람"; for agy "253 괜찮다고 봄"): another session's message may be
   put into the input line of such a program, only when the person takes it there, as a paste without Enter; the person
   submits it (design/32, stage AM2, not built yet). No automatic delivery. The rest of this point stands.
5. **Default off,** turned on by a setting (`programs`).
6. **The person adds the hook lines by hand** to their own program config; haetty does not write them. Installing,
   signing in to and running the programs is the person's too.
7. **Injection is not approved:** a settings injection per program (option (c) as first described) stays a protected
   area; §18.7 is only a proposal.

The reading of agy's terms behind point 4 and the rows not built for it is in [upstream/agy-terms-2026-12.md](../upstream/agy-terms-2026-12.md).

## 18.6 What is built

An outline; the code is being written on branch `haetty/programs` and this section follows what is there, not the other
way round. Details go to `docs/code/` when the code lands.

- **One shared model** in the wire protocol: the program (agy, OpenCode, Codex), a state (working, waits, asks, done,
  error), where it came from (OSC 7501, hooks, events) and since when, on the session info and the screen view, and a
  message to subscribers. OSC 7501's `app=` key is kept so the program can be told.
- **Pure tables** in `crates/haetty-cc/src/programs.rs` and one file per program: an event, a condition, a result (set a
  state, clear, or keep). agy's and the OSC 7501 mapping first; Codex's and OpenCode's after.
- **The hook command** `haetty program-hook PROGRAM [EVENT]`: observe only, exit 0 always, reusing the existing
  report path; with `programs` not `on` it reports nothing. Its only output is the line `{}` for agy, which agy's hook
  contract expects on standard output, written and flushed before anything else; for Codex it prints nothing.
- **What is read for agy's sidebar lines:** from each hook's JSON the model (`modelName`, or a string `model`), the
  effort (`effort`, or the tag at the end of the model name), an execution mode (`mode`, `approvalMode`,
  `permissionMode`, `toolPermission`, `permission_mode`), and on `PreToolUse` and `PostToolUse` the tool's name and call
  id, the command line of the shell tools and the paths of the file tools (patch bodies for their file headers only).
  Once per run of agy (at its first hook and at `SessionStart`) the daemon also reads the arguments of the tab's own
  `agy` process, found by name in the tab's process tree, for `--model`, `--effort`, `--mode` and
  `--dangerously-skip-permissions`; nothing else of them is kept. The README's table has the full key list.
- **The daemon** keeps the mark per tab, apart from Claude Code's state: it never touches the Claude state, the input
  hold or an answer; the tab's exit clears it, and so does the program's own exit while the tab stays (a check of the
  tab's process names every 2 s, only while a hooks or events mark exists; no environment is read).
- **The setting `programs`** (`off` by default); the tab, the sidebar and the fleet show the mark; `haetty wait event`
  accepts a program session. Notifications stay Claude Code's only in this phase.
- **Phase 2:** Codex's hook table, OpenCode's event stream (a client of `127.0.0.1` only, no password, stops at a 401),
  settings `opencode-events` and `opencode-port`.
- **Not built:** the status line of agy, transcripts, OSC 9;4 (agy-terms), scraping, any write of the programs' config.

## 18.7 Proposal: haetty writes the hook lines itself (not approved)

Nothing here is built, and it needs the person's approval (§18.5 point 7) because it is a settings injection.

**What would change.** A new module, for example `crates/haetty-gui/src/program_setup.rs` (not in `haetty-cc`: the
module `settings.rs` there is protected and this must not touch it), with a command `haetty program-setup agy|codex`.
It would work as `haetty remote tailnet-setup` does:

1. Print the plan: the file, the exact lines that would be added, whether the file exists, the backup name.
2. Wait for a bare Enter to go ahead; anything else cancels and nothing is written.
3. Back the file up (`hooks.json.bak`), merge the lines into the existing JSON without touching the person's other
   hooks, and write it. Running it twice changes nothing.
4. For Codex, print that the person still has to review the new hooks with `/hooks` (trust is by hash; the hook is
   skipped until trusted) and that haetty cannot do that step.

Files: Codex `~/.codex/hooks.json` (`%USERPROFILE%\.codex\hooks.json` on Windows), agy `~/.gemini/config/hooks.json`.
It would still read nothing else under `~/.codex` or `~/.gemini`: only the one hooks file it merges into, and only after
the Enter. That is a change of the rule in the brief ("do not read `~/.codex`, `~/.gemini`") for this one command, so it
is part of what the person would approve.

**The paths to add to `tools/protected-paths`** (one per line, as the file does):

```
crates/haetty-gui/src/program_setup.rs
crates/haetty-gui/tests/program_setup.rs
```

**A sample of what would be written for agy** (`~/.gemini/config/hooks.json`; the hook name `haetty` is ours; the
command is the absolute path of this haetty):

```json
{
  "haetty": {
    "SessionStart": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook agy", "timeout": 5}],
    "PreInvocation": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook agy", "timeout": 5}],
    "PreToolUse": [{"matcher": ".*", "hooks": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook agy", "timeout": 5}]}],
    "PostToolUse": [{"matcher": ".*", "hooks": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook agy", "timeout": 5}]}],
    "PostInvocation": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook agy", "timeout": 5}],
    "Stop": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook agy", "timeout": 5}]
  }
}
```

**A sample for Codex** (`~/.codex/hooks.json`; `async: true` everywhere but SessionEnd, which is always synchronous and
times out after 1 second; only some of the 14 events shown):

```json
{
  "hooks": {
    "SessionStart": [{"hooks": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook codex", "async": true}]}],
    "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook codex", "async": true}]}],
    "PermissionRequest": [{"hooks": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook codex", "async": true}]}],
    "PostToolUse": [{"hooks": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook codex", "async": true}]}],
    "Stop": [{"hooks": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook codex", "async": true}]}],
    "SessionEnd": [{"hooks": [{"type": "command", "command": "/home/USER/.local/bin/haetty program-hook codex"}]}]
  }
}
```

**Risks to weigh.** The hook name `haetty` and the merge could collide with a name of the person's own (the plan would
say so and stop). A new haetty path (an update) would need a rewrite; Codex would then mark the changed hook as
untrusted until reviewed again. On Windows the command quoting for `cmd.exe` and the `commandWindows` key are unverified.
That agy needs the `{}` the command prints is inferred from the upstream doc: its behaviour with empty stdout is not
confirmed (printing `{}` was allowed on 2026-12-27, waiting item 105; whether agy needs it is left for a check with a real agy). The environment inheritance is inferred too.

**Recommendation.** Keep §18.5 point 6: the person's own lines, shown in the README. Approve §18.7 only if copying the
lines by hand proves a burden.

