# Stages P0–P9 (the person's instruction of 2026-11-12)

The person's full instruction, in English, kept so that a session after `/clear` has every detail. The four points and
the conditions are in [NORTH-STAR.md](NORTH-STAR.md); the state of each stage is in [HANDOFF.md](HANDOFF.md), "Next
session". Approved protected-area scopes are quoted here exactly as given; anything beyond them is proposed, not done.

## How stages run

- When a stage is finished and recorded, go on to the next stage in the same session; stop at 40 % of the context (the
  person, 2026-12-20; `docs/OPERATING.md`), with the next stage written into HANDOFF; after `/clear` the person says
  "next stage". A long stage is split into sessions (research / implementation / test) with the remaining work in HANDOFF.
- `tools/stage/`, the heavy slots; each commit its related tests, the gate, check-range and run-all once before the
  merge into main (2026-12-24); then push and the Dropbox mirror. Commits carry the
  person's git identity, no AI mark. A new dependency: report the dist size change.
- Never touch the stable haetty on this machine, its daemon or `~/.local/opt/haetty`. Tests only in dev instances and
  test run directories. Installing or replacing stable is the person's job. The person's config files: show the change,
  get approval, back up, then edit.
- Protected areas (outer design §2, hook output rules, role and permission checks, the permission-prompt path): only
  what the person approved below, in a separate commit whose message says "protected area, approved" and the scope.
  If the scope must be exceeded: propose and stop.
- Fewer approval round trips: where the criterion is written below, follow it; where a choice is needed, take the
  option closest to the four points and record why. Ask the person only for protected-area changes outside the scope
  and for large choices of the look.
- Windows-only checks do not block: mark "Windows unverified" and add them to the Windows check list in
  `docs/dev-commands.md`.
- Report at the end of each stage, short: the point(s) moved, what was done, the evidence (commands and results,
  frame-dump paths), what stays Windows unverified, what the next stage needs, what the person must do. A stage that
  changed the look always gives frame-dump paths.

## P0. Direction (docs; may continue into the next stage)

- `docs/NORTH-STAR.md`: the points and conditions on one page; pointed to from the top of `CLAUDE.md` and HANDOFF.
- A status table per point (done, not done, next step) drawn from the records, in the same file.
- HANDOFF's stage list becomes P0–P9. Put on hold, with the reason (does not move a point directly): closing the
  differences between the new engine and the newest Ghostty, switching the default engine, splitting big files,
  checking the default engine's slow memory growth.
- The two issue fixes of 2026-11-11: an Xvfb regression test for `70f97a4` (repaint after hide and show), a unit test
  of the setting-string parsing for `cd2e0e7` (Xfce buttons) if there is none. DESIGN §2's button-layout wording
  becomes "follows the desktop's window-button layout setting (GNOME: button-layout, Xfce: xfwm4's button_layout,
  otherwise right)" (protected area, approved with this wording). Record in CHANGELOG and HANDOFF. Check and report
  what the `auto` decorations rule picks on Xfce (X11) and whether its reason is written in DESIGN accordingly.
- OPERATING.md gets an issue procedure: one issue is one stage; record the reproduction conditions and the environment
  checked; a regression test where possible; `Fixes #N` in the commit message; one CHANGELOG line.

## P1. Unblock releases

- New tag rule (CLAUDE.md and HANDOFF): tag when the full Linux candidate check passes, kramers' Linux night run
  PASSes, and check-range reports 0 failing. The Windows night run does not block the tag; CHANGELOG records
  "Windows: verified / unverified / known problems". Reason: the v0.3.1 candidate's Windows night passed once in three
  runs of the same build; twice it stopped at the window focus check (`checks/windows-2026-11-11`) — an environment
  problem was blocking the tag.
- Find and fix the cause of the flaky test check-range caught (`closed_sessions_leave_no_threads`,
  `crates/haetty-gui/tests/threads.rs`, at `780b991`; record on `checks/windows-2026-11-11`). Do not cover it with
  retries; if the cause is the test's timing, make the test deterministic.
- K1 follow-up (protected area, approved for this scope): a Stop or StopFailure that started after the question
  releases the input hold without the person's input. A mouse button press (not motion, not the wheel) counts as the
  person's input and clears the mark. Add both cases to `crates/haetty-gui/tests/permission.rs`. The auto-mode deny
  path stays an open item.
- The v0.3.2 candidate with the above: version, CHANGELOG, every candidate check possible on this machine. Prepare the
  first Linux night run here (`tools/overnight-soak-linux.sh night`): how to schedule it, and keeping the machine awake
  with the lid closed. When the person says "예약해" (schedule it), schedule it for that night. When the new rule holds,
  create `haetty-v0.3.2` and push the tag only (approved in advance).
- HANDOFF §6.1, what to look at again after the person installs it on kramers: item 7 (scale), item 12 (marks and
  hold), inherited variables, tab names kept, the title bar on X11 and Xfce, restore from minimized.

## P2. Working inside haetty (point 3; after the person installs v0.3.2)

- As `docs/SELF-HOSTING.md` and OPERATING.md say: a coordinating session makes each stage an orchestrator task, hands
  it to a worker and reads only its STATUS report. Try it for real with two small stages (one docs change, one code
  change); workers are interactive tabs. Compare with the one-session way by `haetty tokens` (responses, mean context
  per response, total).
- Write down every inconvenience: making a task, noticing a waiting worker, jumping to the worker that waited longest,
  reading reports, cleaning up worktrees. Fix what can be fixed (add a key that goes to the longest-waiting worker);
  leave large ones as input for P3 and later.
- From then on stages may run this way (coordinating session + one worker per stage), so the coordinating session can
  hand on the next stage without the person saying "next stage". But a worker job that changes a protected area is
  reported to the person, with its scope, by the coordinating session before the merge.

## P3. Sidebar and side-by-side diff (point 1; DESIGN §2 change approved for the scope below)

Research first: what OpenCode's sidebar shows and in what order, what happens in a narrow terminal, how it shows diffs
— from the official docs and screenshots.

- Sidebar: from a set window width up, shown on the right from the moment a tab opens (the threshold and the sidebar
  width from the research, changeable in the config). Narrow: hidden, a key shows it as an overlay. A tab's terminal
  size never changes because of an event (only when the person resizes the window).
- Contents, Claude Code tab: session name; context use, cost, usage limits; the files changed in this conversation
  (lines added/removed); connected MCP servers (filled in P5); the workers. Shell tab: working directory, git branch and
  a change summary. SSH tab: the host (P6).
- Look: no boxes or borders, spacing and dim text; section titles one step brighter; accent colours only for state;
  between sidebar and terminal a 1 px low-contrast line. Idle screen: still no accent. The existing status panel and
  status row merge into the sidebar; only when the sidebar is hidden, today's one line.
- Side-by-side diff (overlay): choose a changed file in the sidebar, or a key; drawn over the terminal without resizing
  it. Narrow: top and bottom. Move between files and between hunks; close. The kinds of view (last edit, against
  HEAD, working tree) stay as now. Opening it right after an edit: a setting, off by default. It replaces today's diff
  view.
- IDE integration, research and prototype (optional, off by default): research Claude Code's editor-integration protocol
  (MCP over WebSocket, the lock files in `~/.claude/ide/`, the auth token, the environment variables) from the docs of
  public implementations, separating what the official docs say from what rests on reverse engineering. Only when
  enabled, haetty acts as the editor: when Claude Code proposes an edit, show the overlay diff and take accept or
  reject. 127.0.0.1 only, a new token per session, no heavy dependencies. Protected: accept and reject only by the
  person's keys, consistent with the permission-wait mark and the input-hold rules. README says the protocol is
  unofficial and may break, and that enabling it changes the editing flow; if the connection fails, silently fall back
  to the hook-based diff.
- The reference frames in the same commit ("DESIGN §2 change, approved"). Frame dumps (wide window, narrow window, diff
  overlay, shell tab) in `docs/look/`, paths in the report: the person will look and adjust.

## P4. Session management (point 1)

Research: OpenCode's session features (list, switch, names, child sessions, revert …) and what Claude Code offers
(transcript location and format, resume, the fork option, session names), from official docs and real behaviour.

- Session browser: a list opened from the palette (one overlay). Grouped by project; each row: name, last activity,
  branch, total tokens, state (open, detached, closed). Filter by typing. Choosing one goes to its open tab or resumes it
  in a new tab. No duplicate resume of one conversation (as now).
- Transcripts are read only. No message bodies shown: the name and the start of the first user message at most. Index
  so that large transcripts stay fast; record the measurements.
- Fork (the current conversation as a branch in a new tab); name, pin, hide (recorded in haetty's state folder only).
- `haetty sessions --json` (observe only).

### Added in PQ (2026-11-21)

Approved: DESIGN §2 change (the session browser overlay, the sidebar's Sessions line). A read-only query added to the
protocol.
- Ways to open it: palette "Sessions", one key (chosen from the conflict table), a click on the sidebar's top line.
- One row of the list: name, project (repository:branch), last activity, state (open / detached / closed), model,
  token total, number of agents. Grouped by project, most recent first inside a group. Typing filters.
- What is done here: Enter goes to the open tab or continues a closed conversation in a new tab with `--resume`. `f`
  forks (only if confirmed as Claude Code's official way; otherwise left out and recorded), `r` renames, `p` pins, `h`
  hides, `d` shows that conversation's last change in the diff screen. One conversation is never continued in two
  tabs at once (the current rule).
- Close today's hole: a claude started outside the proxy (another claude first on PATH, an alias, an absolute path) is
  also found through its transcript file and shown in the list as "integration off".
- Workers' and subagents' conversations are shown folded under their parent (the same source as PH's agent table).
- Transcript files are only read. Bodies are not shown (the name and the start of the first user message at most).
  The index is refreshed by file size and modification time; measure opening time and memory on large transcripts
  (hundreds of MB) (budget: first display within 200 ms with 500 conversations, index memory +10 MB at most; if not
  met, the numbers and the reason).
- `haetty sessions [--json]` (Observe; for a session with observing off, only whether it is open).
- Tests: a set of fake transcript files (a large one, broken lines, one in progress, one without a name), the Xvfb e2e
  `sessions.sh`, reference frames.
- Stop when: the transcript format differs between the documentation and measurement so that more than half the list
  cannot be built.
- At the end, a release candidate (0.5.0).

## P5. Connecting tools (points 1 and 4)

Research: how OpenCode attaches MCP servers and other tools; Claude Code's MCP commands and scopes (user, project,
local); how their state can be known.

- A connections screen (overlay) and a sidebar section: the MCP servers registered for the current tab's project, their
  scope, their state as far as it can be known. Adding and removing never edits config files directly: haetty runs
  Claude Code's official commands, showing the command first and running it on Enter.
- haetty's own MCP server: `haetty mcp` (stdio, no network, written by hand). Tools mostly read: session list, the screen
  of sessions that allow observing, following events, waiting for a condition, reading part of a saved run log. No tool
  that sends input (P8, separately).
- `haetty mcp install`: shows and runs the official command that registers haetty in Claude Code (scope choice; removal
  too).
- Protected area (approved for this scope): the MCP server connects with the Observe role only, and sessions whose
  observing is off are invisible.
- One page on how other tools attach to haetty. For tools that only take HTTPS (Rakazo …; the name taken out by the person, 2026-12-19, the item is done): only what a bridge would
  need, written down.

### Added in PQ (2026-11-21)

Approved: DESIGN §2 change (the Connections overlay, the sidebar's Tools section). Protected area: up to `haetty mcp`
connecting with the Observe role only and sessions with observing off being invisible. Up to two real claude runs (a
one-sentence task that checks the MCP server is attached, haiku).
- The Connections screen: the MCP servers registered for the current tab's project (scope user / project / local,
  state), the number of skill and subagent definitions, the number of hooks (names only; contents not shown). If a
  state cannot be known, it says "unknown" (no guessing).
- Adding and removing never edit config files directly. Claude Code's official command is shown on screen first, and
  Enter runs it in a new tab.
- `haetty mcp` (stdio, no network, JSON-RPC written by hand; no new dependency). Tools are read-only: session list, the
  screen text of sessions that allow observing, following events, waiting for a condition, the worker table, the
  agent table, part of a saved run log. No tool that sends input, no tool that makes tasks (after P8's decision). Tool
  descriptions short; measure and write down the tokens the tool list takes in Claude Code's context.
- `haetty mcp install` / `uninstall`: show the official registration command, Enter runs it (scope choice).
- (Taken out by the person, 2026-12-19; the research was done in P5 and stays in history.) The connection with Rakazo (point 4's first step): research, from Rakazo's official docs and repository, whether
  Rakazo as an MCP client can attach `haetty mcp`. If stdio works, write a configuration example in the docs; if it
  only takes HTTPS, write as design only what a bridge needs (local-only address, token, open only inside Tailscale).
  Do not connect to or install anything on Rakazo or pauli. Write in the report, as a sequence of commands, what the
  person must do on Rakazo's side.
- One page "how other tools attach to haetty" (`docs/CONNECT.md`): the command line (status, events, screen, wait,
  workers, agents, sessions), MCP, the event log's format, roles and observe permission.
- Tests: the test attaches to the MCP server as a client and checks every tool (sessions with observing off
  invisible, no input tool, bad requests), fuzzing, the Xvfb e2e `connections.sh`.
- At the end, a release candidate (0.6.0).

## P6. SSH and Tailscale (point 2)

Principles: the connection is the system's OpenSSH. haetty has no SSH implementation, never handles or stores keys,
passwords or passphrases, and only reads `~/.ssh/config`. It never turns on agent forwarding by itself. tailscale: read
only queries.

- Two sources for the host list: `~/.ssh/config` (with `Include`, without wildcard hosts, values resolved with
  `ssh -G`) and `tailscale status --json` (only when installed: names, online, Tailscale SSH where it can be known).
- Palette "SSH: connect" and `haetty ssh HOST`: connect in a new tab; the host in dim text in the tab name and sidebar.
- `COLORTERM=truecolor` and `TERM_PROGRAM=haetty` reach the remote shell (prefer ways that need no remote server
  setting). Check 24-bit colour with a connection to localhost.
- On a drop the tab stays: "connection lost · Enter to reconnect". When a tab set is restored, a connection tab
  reconnects once.
- Per-host settings: `ssh-host.<name>.dir`, `ssh-host.<name>.command`.
- Tests: an isolated test sshd (temporary port, temporary keys). The person's real `~/.ssh` and `known_hosts` are
  neither read nor written by tests.

### Added in PQ (2026-11-21)

Approved: DESIGN §2 change (the Hosts overlay, the host shown in the tab name and sidebar, the drop notice line).
- The principles as in the original: only the system's OpenSSH. No keys, passwords or passphrases handled.
  `~/.ssh/config` only read. Agent forwarding never turned on by haetty. tailscale: read-only queries only.
- The Hosts screen: the hosts of `~/.ssh/config` and the devices of `tailscale status` in one list (the same machine
  merged into one row; online or not, Tailscale SSH or not). Typing filters. Enter connects in a new tab, `c` is a
  connection that runs claude on that host at once (`ssh-host.<name>.command` if set).
- Make clear how much of haetty works in a remote tab: the terminal, text selection and OSC 52 work. A remote claude
  has no integration (hooks, sidebar) — one line in the sidebar, "remote: no integration (P7)". Even if haetty is
  installed on the remote, this stage does not attach to it.
- Environment: how `COLORTERM` and `TERM_PROGRAM` reach the remote shell (prefer ways that need no remote sshd
  setting), the `TERM` fallback on a remote without the terminfo entry. Check 24-bit colour and Hangul width with a
  connection to localhost.
- Drops: the tab stays, "connection lost · Enter to reconnect". When a tab set is restored, one reconnect. ServerAlive
  values follow the person's ssh config; haetty does not override them.
- `haetty ssh HOST`, palette "SSH: connect", settings `ssh-host.<name>.dir` / `.command`.
- The person's machines (reference only; never connected to): kramers and pauli are linked by Tailscale and the Rakazo
  server runs on pauli. Tests only with an isolated sshd (temporary port, temporary keys, temporary known_hosts), and
  tailscale with fake status output. The real connection check is left as an item for the person.
- Tests: `ssh -G` resolution (Include, wildcard exclusion, Match), merging the two sources, drop and reconnect,
  restore, the Xvfb e2e `ssh.sh`.
- At the end, a release candidate (0.7.0).

## P7. Remote daemon design (points 2 and 3; docs only)

- Goal: attach to the haetty daemon on a remote machine over SSH and use its sessions as tabs of the local window;
  sessions survive a drop; the remote Claude Code integration (attention marks, sidebar, tokens, workers) shows as it
  does locally. The session browser lists across machines.
- Channel: the daemon protocol over the stdio of `ssh HOST haetty bridge` as the base option, compared with socket
  forwarding. Version mismatch; a plan to measure latency and traffic; detecting drops and reconnecting. Remote install
  only on the person's command (`haetty remote install HOST`, a build with the new engine only).
- Safety: the input hold during a permission wait is decided on the remote daemon; the Origin travels in the protocol;
  roles only for connections that passed SSH authentication. Note Quil's remote approach
  (github.com/artyomsv/quil) for comparison.
- Write the implementation stages and the test method, then stop. Implementation after the person reads the design.

### Added in PQ (2026-11-21): P7 and P8 in one session, docs only

No code is changed. The output is two design documents (`docs/design/`) and a list of what the person decides.
- P7: the original items + the facts checked in P6 (passing the environment, drop detection). The path by which a
  remote claude's integration shows in the local sidebar, the path for reading the remote's agent records, how the
  session browser merges several machines, different protocol versions, remote install (only by the person's
  command), splitting the implementation into stages with each stage's test method, the expected size.
- P8: the original items + the result of P5's Rakazo research (under P8, "Added in PQ"; the Rakazo part taken out by the person, 2026-12-19; done).
- At the end, "What the person decides", numbered: each item with the options, the recommendation and the
  implementation stages that would follow the decision. After this session "next stage" goes to P9 (P7's and P8's
  implementation is instructed separately after the person decides).

## P8. Scope of integration (point 4; docs only)

- A design for a "delegate" role, through which another tool (e.g. a bot; Rakazo named here before, taken out by the person, 2026-12-19) sends input to a session the person
  chose: delegation switched on per session by the person; its scope (text input only, never an answer to a
  permission prompt, …); a mark on the tab and in the sidebar while delegated; a record; cut off at once. Side by side
  with the observe-only option, with pros and cons. Base option: once switched on, no per-action approval inside its
  scope. A protected area: the person decides.

### Added in PQ (2026-11-21)

Done in the same session as P7 (under P7, "Added in PQ"). The original items + the result of P5's Rakazo research (taken out by the person, 2026-12-19; done, so history stays).
The options side by side: (a) observe only (now), (b) a delegate role (switched on per session by the person, text
input only, never an answer to a permission question, shown on the tab and in the sidebar, recorded, cut off at once),
(c) only making tasks allowed (`haetty task new` as an MCP tool). For each option, the risks and, with concrete
examples, what a Rakazo bot would really become able to do (taken out by the person, 2026-12-19: read it as "an outside bot").

## P9. Remaining tidy-up (small stages, any order)

- The token tools in the dev scripts: long output the `haetty run` way, polling waits replaced by `haetty wait`.
  Compare the number of screen lines one gate run prints, before and after.
  Done 2026-12-18 ([history/2026-12-18-token-tools.md](history/2026-12-18-token-tools.md)): the gate prints 7 lines instead
  of 112; the polling waits stay shell, the e2e ones stay too.
- Windows results and failure kinds: when `overnight-soak.ps1` ends, push a result summary to a `windows/<date>-<stage>` branch (decision of 2026-12-20);
  at start check that the haetty window really came to the foreground, else "NOT-RUN (foreground)" (record the
  foreground window's program name, the time without input, the way it was started). Code changed here, Windows
  unverified.
- The auto-mode deny path (K1's open item): look with a real Claude Code, minimally. If the rules must change, propose
  only.

### Added in PQ (2026-11-21)

- Of the original's three items, the Windows night-run item moves to PW (not done here).
- C11 merge helper: `haetty merge TASK` (rebase, the gate of `merge-gate`, fast-forward) — on a conflict it stops and says
  so in one line. It never pushes to main.
- P19 queued message to a busy worker: a protected area (§8.4), so not implemented; only a proposal is written
  (delivered when the turn ends, `Origin::Program`, not delivered during a permission wait, cancel, display). If the
  person approves, it is instructed separately.
- Gather into one table what the stages so far wrote as "left as a proposal" (source record, one-line summary, rough
  size, recommendation). Remove from HANDOFF's list of the person's checks (§6.1) the items automatic tests already
  replace.
- Rewrite NORTH-STAR's "Where each point stands" table to the current state.
- Changed by the person (2026-11-21): the P19 proposal above is replaced by stage PT (under PQ), which implements
  the queued message within its approved scope.

### Added by the person (2026-11-22)

- Code Mode check. In a real session with Claude Code's experimental Code Mode on
  (`CLAUDE_CODE_EXPERIMENTAL_CODE_MODE=1`, official docs code.claude.com/docs/en/code-mode), see whether haetty shows it
  right: how the REPL tool and the tool calls inside it appear in the sidebar's Log and Agents; the Files count and
  the diff of edits; the permission-wait mark and the input hold; the display when auto mode reviews code unit by unit;
  the 10-minute limit and running in the background; whether PD's side-by-side diff works on the blocks of `edit()`
  calls; `--resume` restore (a Code Mode session reopens only with the variable on). At most 2 real claude runs (dev
  instance, haiku). What is wrong is fixed; in a protected area only proposed. haetty never turns the variable on
  itself.
  Done 2026-12-18 ([history/2026-12-18-code-mode.md](history/2026-12-18-code-mode.md)): two runs; hooks, Log, Files,
  the question's mark and the side-by-side diff work unchanged; a reopened tab resumes without the variable and
  Claude Code then leaves Code Mode; nothing to fix. Not checked: auto mode, the ten-minute limit, background.
- Esc with a selection. Now, with a selection, Esc only clears it and does not reach the program, so the first Esc
  meant to stop Claude Code is lost. A setting `selection-esc = clear | clear-and-send` (default unchanged: `clear`),
  and a table of what other terminals do.
- The width at which the sidebar docks (121 columns): when the window is a little too narrow, let the person see it
  (that it switched to the overlapping way because the window is narrow: a dim mark in the tab bar or beside the
  gear). After a restart the window size changed and the sidebar looked gone (2026-11-22).

## PH. The harness screen (points 3 and 1; the person's instruction of 2026-11-17)

Change of direction: from this stage on, the terminal itself (engine, soaks, look polish, release tools) gets defect
fixes only ("On hold" in HANDOFF). P3a (sidebar) is part of this stage; DESIGN §13.3's decisions stand, the Agents
section grows. One session to the end, no check-ins; if the session limit hits, commit what is done in the order
H1 → H2 → H3 and write the point to continue from into HANDOFF.

Approved in advance:
- DESIGN §2 change: §13.3's sidebar and H2's Agents and Log sections; code and reference frames in one commit.
- Protected "settings haetty injects": H1's proxy injecting the **same** observing settings (hooks, status line) as a
  Claude Code tab. The injected content itself does not grow. Separate commit, "protected area, approved".
- Protocol 12 → 13 or more (ClaudeInfo fields). In the role table: a read-only query on the same line as ListSessions.
- Real Claude Code: for H0, the person's real login (not an isolated HOME), at most two short runs (a one-sentence task
  that starts subagents, model haiku). Every other test replays the recorded hook input.

H0. Measurement (before code; a new file in docs/history/): record the hook input haetty gets in a real run (input text
and file contents removed; field names and formats only): SubagentStart, SubagentStop, PreToolUse / PostToolUse inside
a subagent, TaskCreated, TaskCompleted, WorktreeCreate, WorktreeRemove, Stop. Check where agent_id and agent_type come,
whether a field names the parent agent (else a rule from the order of the Agent tool's PreToolUse and SubagentStart),
whether background runs and forks (/subtask) can be told apart, where model and effort come from. The subagent
transcript `~/.claude/projects/{project}/{sessionId}/subagents/agent-{agentId}.jsonl`: model, token use, which line
holds the last message, when the file is written (the docs say asynchronously, possibly late). Whether the status-line
JSON has effort, model or agent fields. "advisor" in the official docs (sub-agents, CLI reference, model settings): if
present, its observable signals; if not, "not in the docs", not built. A table: item shown / source (hook, transcript,
status line) / official doc basis. No item without a source; no progress %.

H1. `claude` typed in a shell tab becomes a Claude Code tab (proxy). Every tab haetty opens gets an instance folder
(under the runtime directory) first on PATH, holding a proxy named `claude` (Linux: a link to the haetty executable;
Windows: decide after looking at claude.cmd / claude.exe; no new executable shipped). The proxy removes its folder from
PATH, finds the real claude and execs it with the same arguments plus the Claude Code tab's `--settings` (the merge
rule when the user gave `--settings`), passing the tab's session variables; stdio, exit code and signals pass through.
No injection when: claude-integration = false; non-interactive (-p/--print …); stdout not a terminal; already through
the proxy (recursion); a non-conversation subcommand (claude mcp, update, doctor …, the list from `claude --help`). Real
claude not found: the shell's "command not found" exit code and one line. The tab becomes a Claude Code tab at its
first SessionStart (attention marks, sidebar contents, tab names, permission mark and input hold) and returns to a
shell tab when claude ends — without a terminal size change (docked sidebar stays; narrow: no status row reserved, state
only via the sidebar overlay and the tab bar). Tab sets save the claude session id and folder; a restore opens the shell
and runs `claude --resume <id>` there without asking (setting restore-claude = resume | shell, default resume); this
closes HANDOFF P4's "hand-started claude restored as zsh". If the tab's foreground process is claude without reports:
one sidebar line "claude is running without haetty's integration" with likely reasons (PATH, absolute path, alias);
never read or change the user's shell files. claude inside ssh: out of scope (P6), no line. Tests: a fake claude for
arguments, exit code, signals, recursion, non-interactive pass-through, --settings merge, claude-integration=false; Xvfb
e2e: claude in a shell tab → marks and sidebar → back to shell → resume after restart; one case in tests/permission.rs
that the permission mark and input hold work the same for a proxied claude.

H2. Sidebar (§13.3 1–8 as decided, plus): a Lead line at the top (session name, model and effort when sourced, context
%, 5h/7d limits, cost). Agents section (replaces §13.3's Subagents): header "Agents  2 running · 1 done"; one line per
agent: state glyph (● running, ✓ done, ✗ failed, ◌ waiting in the background), agent_type, short model, elapsed time,
and the current tool and target while running (file names cut on the left), or tool calls and tokens when done (when
sourced); nesting by indent and └; worktree isolation and fork as dim tags; running first, the last 6 finished, the
rest "+ 12 earlier". Click or Enter in the overlay list: the agent's record in a read-only overlay (prompt first line,
tool calls with times, last message, errors; shown on screen, never logged; the file read off the UI thread, tail only;
before the file exists, what the hooks gave). Colours: grey only; only an agent waiting for permission gets a colour-9
?; no blinking; elapsed time redrawn each second for that line only (idle CPU budget). Workers section: orchestrator
tasks plus the number of agents in each worker tab; a click goes to that tab. Log section (bottom, the remaining
height): this tab's recent events one per line (time, who, what): agent start/end, edited files, permission questions
and answers, turn ends, compaction; from the daemon's event log, no new store. Sections fold (title click, ←/→ in the
overlay list), kept in the ui state file. A Sidebar group in the settings panel (sidebar, sidebar-width,
sidebar-min-cols, sections on/off). `haetty agents [--json] [TAB]` (Observe-allowed sessions only; the table on
screen). Data: an agent table in haetty-cc's state machine (agent_id → type, parent, start/end, current tool, call
count, state), limits per session (200 finished agents) and rules for /clear and resume; tool events still never
release the permission mark or input hold (state.rs's tests keep passing). Tests: replay of H0's real hook order
(nesting, three parallel, background, failure, another agent's tool finishing during a permission question, arrivals
out of order); layout (events never change the grid); renderer (idle screen grey only, no accent while agents run);
Xvfb e2e sidebar.sh; idle CPU and key-to-screen latency measured with 5 agents running. Frame dumps docs/look/ph-*:
wide Claude tab (0, 3 and nested agents), narrow overlay, agent record view, shell tab, three themes.

H3. Remake the ccx difference table and fill it: cc-panel/README.md's panel.py sections (sess, model, ctx, workers,
limits, cost, keys …) and hook.sh's agentpre/agentpost/substart/substop, line by line against haetty, in the history
record: same / different (why) / missing. Add the missing ones that do not change Claude Code's behaviour; leave out
those that do (permission defaults, ask rules, tui settings, autoCompactWindow) as "left out on purpose". One thing only
haetty can do: a whole-window view of the agents of all tabs (palette "All agents": grouped by tab, longest-waiting
first, Enter goes there); it replaces P2's "key to the longest-waiting worker".

H4. Docs: README "Claude Code in haetty" (what happens when claude is typed in a shell, what is injected and what not,
how to turn it off, the sidebar sections, haetty agents); DESIGN §2 and §13, NORTH-STAR point 3's row, HANDOFF (≤ 400
lines, next: P2 in real use), CHANGELOG (unreleased), §6.1 person checks (5+ agents in real work, Windows proxy).
Windows: build, clippy, unit tests required; the proxy (claude.cmd resolution order, PowerShell and cmd, Git Bash)
marked unverified, with windows/ scripts and check items. Commits per step, each gated, check-range 0 failing before a
push. No tag.

Keep: no command or write to the stable instance, daemon or install folder; dev and test processes only. Hooks and
status line observe-only (no output, exit 0); the proxy changes nothing of Claude Code's arguments and behaviour but
the added --settings; no path where haetty answers a permission question. No credentials or OAuth tokens read; the
user's shell files and ~/.claude/settings.json untouched; no typed text, prompts or file contents in logs. Commits:
the person's git identity, no AI mark. Two heavy jobs at a time.

Stop when: a protected-area change beyond the scope above is needed; H0 shows the docs and reality differ so that half
of the Agents section cannot be built (report the table and wait); on Windows the proxy cannot work in principle
because of how claude is installed (finish Linux and report).

Report: H0's table, results and evidence per step, the ccx table, the commit list, sizes and idle CPU before and after,
what is unverified, choices and alternatives, what the person decides from the frame dumps.

## PM. 0.4.0 candidate, P2 in real use, P3b (points 3 and 1; the person's revised text of 2026-11-19)

Policy (the person, 2026-11-19): Windows checks and fixes happen once, after all other stages, in **PW** (below).
Until then no stage waits for a Windows result or does Windows-only work; written into HANDOFF "Next session" and
OPERATING. Kept: the gate's `x86_64-pc-windows-gnu` build and clippy (fix what fails). Not done: merging `windows/*`
branches, handling `checks/windows-*`, `#[cfg(windows)]` defect fixes, writing or changing `.ps1` scripts, Windows
reference frames, porting tests to Windows. A new feature that needs Windows gets the least that builds (a fallback or
one line "not supported on Windows yet") and one line in PW's list. The three branches (`checks/windows-2026-11-17`,
`windows/2026-11-17-fixes`, `windows/2026-11-17-ph-fixes`) are neither deleted nor merged: HANDOFF's PW line names
them and where the list "Not fixed here" is. CLAUDE.md's "No platform-only feature without a working counterpart" line
stays, with one line under it: Windows counterparts are checked and fixed in PW (2026-11-19).

One session to the end. If the session limit hits: push what is done in the order M1 → M2 → M3 and write the point to
continue from into HANDOFF. No tag, signature, release publication or stable install.

M1. 0.4.0 candidate (Linux)
- CHANGELOG 0.4.0: PH (the claude proxy in shell tabs, the sidebar, All agents, `haetty agents`). The Windows line as
  it is: "unverified; known problems: the claude proxy in shell tabs does not work in release builds; the panel cannot
  install an update (the fix is on `windows/2026-11-17-fixes`, not merged)". The 0.3.3 section gets the line about
  the update install too.
- After the version 0.4.0 commit, the whole Linux candidate check: the gate, run-all, the short soak on both engines
  (task failures 0), the installer's own test, `update.sh`, `settings.sh`, `sidebar.sh`, `check-range
  haetty-v0.3.3..<commit>`. check-range and the install test run without a display, with the session display variables
  removed, and the stable processes' PIDs and start times are compared before and after.
- `tools/release.sh <commit> --out DIR` as a dry run: check the assets and the manifest (the Windows zip: only that it
  is made).
- HANDOFF's "Stable" line (v0.2.0) and commit `9c9a2ae` (v0.3.2 is stable) disagree: read the install folder's
  `INSTALLED` files (no command to stable) and correct it.
- The report gives the person's commands with exact hashes: tag → `release.sh` → publish the draft →
  `install-stable.sh`. If the candidate check fails and the cause is not found within an hour, stop (no M2).

M2. P2 in real use (in a dev instance, because stable has no PH)
- In a haetty started by `tools/dev-run.sh`: one coordinating session and workers do M3's work for real. Coordinator
  sonnet, workers haiku or sonnet; the work is split over two or more workers.
- Write down every inconvenience: what the sidebar does not show, the hands it takes to get to a worker, missed
  permission questions, wrong displays, the commands the coordinator used to learn the workers' state and their
  tokens. Each with how to reproduce it and a proposed fix. This list sets the order of the next stages.
- Fix in this stage what takes under an hour and is not a protected area.
- `haetty tokens`: "one session" against "coordinator + workers" (a past stage of the same size may serve; write down
  the comparison's limits).
- Each worker's result passes the gate on its own worktree branch, then goes into main one at a time.
- Nobody answers permission questions: not the coordinator, not a worker, not haetty. A worker stopped because no
  person is there stays stopped and is recorded.

M3. P3b diff overlay (M2's work; DESIGN §13.4; the §2 change is already approved)
- All of §13.4's 1–6: drawn as an overlay (terminal size unchanged), side by side (100 columns or more) and top and
  bottom, the sidebar's Files as the file list and a click opens, the keys (n/p, ]/[, j/k, v, m/Tab, r, Esc/q), the
  settings `diff-view`, `diff-split-cols`, `diff-after-edit` (default off), their settings-panel items.
- Close to seeing it inside the chat's flow: right after an edit, Enter or one click on that file's line in the sidebar
  opens it, and closing leaves the terminal exactly as it was.
- Tests: unit (layout, hunk moves, the switch by width), renderer (idle screen grey only; diff colours only while the
  overlay is open), Xvfb e2e `diff.sh`, reference frames and `docs/look/p3b-*` dumps (side by side, top and bottom, a
  narrow window, three themes). Code and reference frames in one commit, "DESIGN §2 change, approved".
- P3c (IDE prototype) is not part of this stage.

Keep: no command or write to the stable instance, daemon, install folder or config; processes of dev and tests only,
by PID or their own socket. Tests and scripts never start the installed claude (M2's real use is the exception, only
inside the dev instance's tabs). Protected areas (hook output rules, the role checks of `Daemon::message` /
`Daemon::input`, the permission-prompt path, the injected settings) are not touched; if one becomes necessary, stop
and report. No credentials, signing keys or gh auth read or changed; no typed text in logs. The terminal itself
(engine, soaks, release tools) gets defect fixes only. New code carries no comments (except behaviour an external
spec forces, SAFETY, doc comments of public items, script usage headers); the why goes into the commit body, without a
per-file list. A mistake made a second time is stopped by a check, but a tool larger than the work itself is only
proposed. Commits: the person's git identity, no AI mark; each passes the gate on its own; check-range 0 failing
before a push; two heavy jobs at a time.

Report: the candidate check table and the person's commands, M2's inconvenience list (fixed and left) and the token
comparison, M3's frame dump list, what is unverified, the Windows items moved to PW, the proposed next stages.

## PI. Shell integration, sidebar keys, a new 0.4.0 candidate (points 3 and 1; the person's text of 2026-11-20)

PW policy unchanged. One session to the end, no intermediate check-ins. If the session limit hits: push what is done in
the order I1 → I2 → I3 and write the point to continue from into HANDOFF. No tag, signature, release publication or
stable install.

Approved in advance:
- Protected area "the proxy path and what haetty injects": up to I1's shell integration. The content of the observing
  settings haetty injects, the hook output rules, the role checks and the permission-prompt path do not change. A
  commit of its own, "protected area, approved".
- DESIGN §2 change: I2's sidebar focus mark. Code and reference frames in one commit.

I1. Shell integration (closes P1 and P2 of PM's list)
- Problem: the person's .zshrc puts ~/.opencode/bin and ~/.local/bin first on PATH, so `claude` and `haetty` typed in a
  tab are not the proxy folder's.
- Research first (a table in the record): how Ghostty's and kitty's shell integration get into zsh, bash and fish
  (zsh: ZDOTDIR switch, restoring the original and reading the user's .zshenv; bash: passing through environment
  variables and its limits; fish: vendor_conf.d in XDG_DATA_DIRS) and each one's known problems; confirmed in the
  official docs and source, sources named. No code copied (licences: Ghostty MIT, kitty GPL — read kitty's scripts for
  the method only).
- zsh (required): when haetty starts zsh, ZDOTDIR points at an integration folder inside the instance's run folder and
  the original value goes in a separate variable. The folder's .zshenv restores ZDOTDIR, reads the user's .zshenv, then
  sets one precmd hook that puts the proxy folder back first on PATH. At each prompt the hook only checks "is the proxy
  folder first" and moves it if not (no duplicate entries). zsh reads the user's other startup files (.zprofile, .zshrc,
  .zlogin) in their own order. The integration file is built into the executable and written into the run folder at
  start. It is a setting the user's shell reads, not a shell script haetty runs: DESIGN gets one line on its relation
  to "No shell at run time".
- bash (if possible): the simplest method from the research that changes none of the user's files. If none, skip it
  and give the sidebar's hint a line for bash.
- fish and other shells: not done. The sidebar's "without haetty's integration" lines stay.
- Setting: shell-integration = auto | off (default auto); off = today's behaviour. In the settings panel's Claude Code
  group. With claude-integration = false the integration does not step in either.
- No integration when: the user's shell command has arguments (the login-shell choice cannot be changed), the shell is
  not zsh, inside ssh. Worker tabs and `haetty task new` sessions run claude directly as now: not affected.
- The user's shell files are neither read nor changed (only zsh reads them). Test cases: a user who already uses
  ZDOTDIR, no .zshenv, a .zshenv that rewrites the whole PATH, frameworks that remove precmd hooks (oh-my-zsh,
  powerlevel10k's instant prompt).
- Tests: an isolated HOME with per-case .zshenv/.zshrc and a real zsh (fail, not skip, when zsh is missing). With a
  fake claude: "claude typed in a tab goes through the proxy", "which haetty is the running build", "the proxy folder is
  on PATH once", "off does not step in", "the user's ZDOTDIR and startup file order are unchanged (each file read once,
  in the original order)". One more set in the Xvfb e2e sidebar.sh, "the user's .zshrc puts ~/.local/bin first":
  typing claude fills the sidebar's Lead and Agents.
- Start-up time: zsh's time to the first prompt with and without the integration (budget: +5 ms at most).

I2. The sidebar from the keyboard (C14 of PM's list)
- One key that gives the docked sidebar the focus (default Ctrl+Shift+E; update the clash table §3.11). While it has
  the focus: ↑/↓ move between lines, ←/→ fold sections, Enter does the line's action (Files → open the diff, Agents →
  the record, Workers → go to that tab or open a detached worker), Esc gives the focus back to the terminal. Nothing
  reaches the program while the sidebar has the focus.
- The focus mark is only a › before the selected line and the normal text colour for the title. No accent colour.
- tests/permission.rs gets one case: giving the sidebar the focus and back in a tab that waits for a permission
  answer leaves the Ask mark and the input hold as they were (a check, no code change).
- The path match between the sidebar and the diff overlay goes from a tail match to the full path (last line of PM's
  list).

I3. A new 0.4.0 candidate
- 98a9b71 was not tagged and P3b, P2b and this stage came after it. The version stays 0.4.0; CHANGELOG's 0.4.0
  section gets the diff overlay, the coordinator tools (task new, workers, wait worker), the shell integration and the
  sidebar key. The Windows line as it is (unverified, known problems, no shell integration on Windows).
- The stage's last commit gets the full Linux candidate check: gate, run-all, the short soak on both engines (task
  failures 0), the install tool's own test, check-range haetty-v0.3.3..<commit>, and a release.sh <commit> --out DIR
  dry run. Without a display and with the session variables cleared, as in PM. The stable process's PID and start time
  checked before and after.
- Write down which profile the gate's stripped size (Linux haetty 12.9 MB) and the budget table's dist size (≤ 12 MB)
  are measured on, and measure the dist size again. Over budget: report the cause per crate (no reduction work).
- The report names the commands for the person with the exact hash: tag → release.sh → publish the draft →
  install-stable.sh → close every window and start again.

Keep: no command or write to the stable instance, daemon, install folder or config; processes of dev and tests only,
by PID or their own socket. Tests and scripts never start the installed real claude; tests use an isolated HOME and
never read the user's real shell files. No credentials, signing keys or gh auth. No typed text in logs. The terminal
itself (engine, soaks, release tools): defect fixes only. No Windows-only work (one line each in PW's list). No
comments in new code (except external-spec behaviour, SAFETY, public doc comments, script usage headers); the why goes
into the commit body, without a per-file list. The user's git identity, no AI marks; each commit gates on its own;
check-range 0 failing before a push; two heavy jobs at a time.

Stop when: zsh's integration cannot work without changing the user's startup-file order (report the research table
and wait); a protected change beyond the scope above is needed; the candidate check fails and the cause is not found
within an hour.

Report: the research table and the choice, each part's result and evidence, start-up time before and after, the dist
size, the candidate check table and the commands for the person, what is unverified, the lines added to PW's list, the
next stage proposed.

## PQ. All the remaining work: PK → P4 → P5 → P6 → P7·P8 → P9 → PW (the person's text of 2026-11-21)

The person pastes this text once. The session that received it does (a) register it in the repository and (b) finish
the first stage, PK. After that, each time the person says only "next stage", the session does the next one in the
order below.

Before starting
- PX (text selection and copy) was handed to another session separately. If HANDOFF has "In progress: stage px" or
  the branch or worktree `haetty/px` is alive, this session does only (a), in its own worktree, and starts (b) after PX
  is in main. Two sessions never use the same checkout. If PX has not started yet, PX goes to the front of this order
  (its text is not in STAGES, so the session reports and asks the person for it).
- At registration (2026-11-21) PX had not started: no `haetty/px` branch or worktree, no in-progress line. PX was put
  first in HANDOFF's order and (b) was not started. The person's note for PX, sent to the same session just before
  this text: "X5 (the release.sh defect) is done in 5e35b67, so it is skipped. The candidate version is 0.4.1 and it
  includes P3c." PK's three skill texts were written at registration (`skills/*/SKILL.md`, sha256 as below), since
  this text is pasted only once.

(a) Registration
- The "Common rules" of this text and the text of each stage go into `docs/STAGES.md` under "PQ" (in English, without
  changing the meaning; the existing P4–P9 sections are not deleted, only "Added in PQ" is appended under each). The
  "skill texts" at the very end are not copied into STAGES (writing them as files is enough).
- HANDOFF "Next session": the order becomes the order below. The line "Next (proposed): P4 … the P2 way" is deleted.
  At the end of each stage its line moves to "Done"; that is how the next session knows its turn.
- OPERATING gets: "When the person says 'next stage', do the first stage in HANDOFF's order that is not done. A
  proposal to change the order goes into the report; the session does not change the order itself."

Order
1. PK: three working rules (skills) and the rule–enforcement table
2. P4: session browser
3. P5: tool connections screen and `haetty mcp`
4. P6: SSH and Tailscale
5. P7·P8: remote daemon design, delegation scope design (docs only, one session)
6. P9: the remaining tidy-up + a proposal for P19 (a queued message to a busy worker) + C11 (merge helper)
7. PW: Windows catch-up (last)

A release candidate after each of P4, P5 and P6 ("Release" below).

Changes to the order (the person, 2026-11-21, after the text above): "PD, the side-by-side diff inside the chat" goes
after PX and before PK; "PT, messages between sessions" goes after PK and before P4; P9's proposal for P19 is replaced
by PT. The order is now PX → PD → PK → PT → P4 → P5 → P6 → P7·P8 → P9 → PW. PD and PT also end with a release
candidate (the version is the next number at that time). Changed by the person (2026-11-30): PL goes after PT and before P4
(section "PL" below PT; its text came 2026-12-01). Changed by the person (2026-12-02): **PW goes now** (its state: HANDOFF's PW list), on the
Windows PC, which merges, fixes and checks itself (no more "kramers does W-a, the Windows PC only checks"); the rest
(PL, P4, P5, P6, P7·P8, P9) stays with kramers in the same order. The text: "PW", "The person's text of 2026-12-02".
Changed by the person later the same day: the Windows PC has no WSL (removed 2026-11-27), so it pushes only to
`windows/*` branches; the Linux gate, check-range and the merge into `main` are kramers'. Old branches
(`windows/2026-11-17-fixes`, `windows/2026-11-17-ph-fixes`, `checks/windows-*`) are kept. Set by the person (2026-12-05, after
P7·P8's decisions): PA → R0·R1 → R2 → T1·P-R1 → R3 → R4·R5 → R6 → R7 → D1 → P9 → PW (section "R, T and D" below PA). Set by the person (2026-12-21): RC1 → DF1 → DF2 → DF3 → DF4 → AR1 (optional) → AR2 → AR4 (section "PR").

### Common rules (every stage)

- A stage runs to its end in one go. No asking for confirmation midway. Where a criterion is written, follow it; where a
  choice is needed, take the option closest to the four points and write it under "Choices and alternatives". Stop only
  in a stage's "Stop when" cases and the ones written here. If the session limit is hit, push what is finished and
  write in HANDOFF where to continue; the stage continues at the next "next stage".
- How the work is done: the stage session does it itself. Research that can be split and independent implementation
  go to Claude Code subagents (haiku or sonnet; subagents do not wait for the person's answer). haetty's
  coordinating session + worker tabs (the P2 way) needs the person to answer every worker's trust and permission
  question, so it is used only in a session where the person has said they are present.
- Research from official documentation and real behaviour, with sources written down. Facts about Claude Code are
  checked against the installed version's documentation, `--help` and the strings of its executable; a feature that
  relies on undocumented behaviour is off by default.
- Approved in advance: the DESIGN §2 changes written in each stage (code and reference frames in one commit, "DESIGN §2
  change, approved") and protected-area changes within the written scope (a separate commit, "protected area,
  approved" and the scope). Beyond that scope: propose and stop. Adding a read-only query to the role table is
  approved in every stage, but only under the same rule as the existing line "Control always, Observe only for
  sessions that allow observing".
- Never changed: hooks and the status line are observe-only (no output, exit 0). haetty, its command line, its MCP
  server and remote clients never answer Claude Code's permission questions (only a key the person pressed in the
  window is an answer). Credentials, OAuth tokens, SSH keys and passwords, the release signing key and gh auth are
  never read, stored or passed on, except the passwords and passphrases in haetty's store of design/22. Always run the claude the user installed, with its arguments unchanged (except the
  observing `--settings`). No typed text, prompts, file contents or selected text in logs.
- Stable: no command to and no write into this machine's stable haetty, its daemon, `~/.local/opt/haetty` or the
  stable config, except the replacement CLAUDE.md allows (the person, 2026-12-13: after the strict check and the
  person's short confirmation). Applying updates, tagging, signing and publishing releases are the person's.
  A Claude session never creates, uploads to or deletes a GitHub release, drafts included (`gh release`: only `view`
  and `list`; 2026-11-22).
  Processes: only dev and test ones, by PID or their own socket (never killed by name).
- Tests: only under an isolated HOME and `HAETTY_TEST_TMP`. Tests never start the installed real claude (only where a
  stage allows "N real runs": inside a dev instance's tab, with haiku). Folders a test made are removed by the test
  (read-only ones included). The person's real `~/.ssh`, `known_hosts`, clipboard, `~/.claude/settings.json` and shell
  config are neither read nor written.
- The terminal itself (engine, soaks, look polishing, release tools): defect fixes only.
- Windows: no Windows-only work before PW. The gate's Windows build and clippy stay. A new feature gets the least that
  builds on Windows (a fallback or "not supported on Windows yet") and one line in HANDOFF's PW list.
- Code: no comments in new or changed code (except external-spec behaviour, SAFETY, public items' doc comments, script
  usage headers). Why it changed goes into the commit body and `docs/history/`, the body without a per-file list. A
  mistake made the second time is blocked by a check, not by text; a tool that would grow bigger than the work itself
  is not built but written as a proposal. (After PK, the three skills are the basis of this line.)
- Commits: the user's git identity, no AI mark and no Co-authored-by. Each commit passes layer 1 and the tests of what
  it changes (documents only: layer 1); the gate, `tools/check-range.sh --tip-only origin/main..HEAD` 0 failing and
  run-all once before the merge into main; nobody waits for a running check (the person, 2026-12-24). No lines added to known-gate-failures (propose if
  needed). Past history is not rewritten. At most two heavy jobs at a time.
- No new dependency by default. If one is really needed, measure the dist size before and after; over +1 MB for the
  two targets together, do not add it and report. The dist budget is 12 MB Linux, 10 MB Windows.
- The look (DESIGN §2): events do not change the layout. No accent colour on an idle screen. No pop-ups, sounds or
  animations. A new screen uses the same frame and keys as the existing overlays (palette, settings panel, diff):
  ↑/↓, Enter, Esc, / search. Each new screen leaves dumps in `docs/look/` (wide window, narrow window, three themes).
- The report at the end of a stage (short): the points moved, what was done, the evidence (commands and results, dump
  paths), what is unverified, the lines added to PW's list, choices and alternatives, what the person must do (commands
  ready to paste as they are, without placeholders).

### Release (at the end of each of P4, P5, P6)

- Raise the version (0.5.0 after P4, 0.6.0 after P5, 0.7.0 after P6; if PX has already used 0.4.1, from the one after
  it). CHANGELOG gets the stage and the fixes in between, and the Windows line (unverified, known problems).
- The whole Linux candidate check: the gate, run-all, the short soak on both engines (task failures 0), the install
  tool's own test, check-range <previous tag>..<commit>, a `release.sh <commit> --out DIR` dry run. What runs without
  a display and with the session marker variables cleared is as in PM and PI. The stable processes' PID and start time
  checked before and after.
- The report gives the commands for the person with the exact hash (including
  `HAETTY_MINISIGN_KEY=~/.minisign/haetty.key`): tag → release.sh → publish the draft. Installing is done from the
  settings panel's Updates (possible since 0.4.0). That install is the first one from a real release, so the report
  also says where the person looks if it fails (log paths) and gives the manual install command.
- If the candidate check fails and the cause is not found within an hour, no tag commands: report the investigation.
- Changed by the person (2026-11-22), for every stage's release: after the person tags, runs release.sh and publishes,
  the next session starts by downloading `releases/latest/download/manifest.json` (read only), checks the published
  version, and writes HANDOFF's version line as it is. It never guesses "draft".
- A Claude session never creates, uploads to or deletes a GitHub release, drafts included; of `gh release` it uses
  only `view` and `list` (the person, 2026-11-22; CLAUDE.md).

### PX. Text selection and copy (the person's text of 2026-11-21; dragging to copy does not work in a plain shell)

Number 1 in HANDOFF's order. This text is PX's body: it goes into `docs/STAGES.md` under PQ as "PX" (in English,
without changing the meaning), then the stage starts. PQ's common rules apply.

An exception to "the terminal itself: defect fixes only": a missing feature that blocks daily use, so it is made in
this stage. The Windows rule (PW) stays. Go through to the end in one session without asking for confirmation midway.
No tag, signature, release publication or stable install.

First: if the branch and worktree `haetty/p41` (started 2026-11-21 19:40 as "0.4.1 candidate") are still there,
check their state. That session started with only one line and without this body. If it has useful commits (the
version raise, CHANGELOG), use them at this stage's end (X6); if not, remove the worktree and the branch. The
candidate check runs once, after this stage's feature is in.

Approved scope (approved in advance)
- DESIGN §2 change: drawing the selected area (with the existing selection-background / selection-foreground rule).
  Code and reference frames in one commit.
- Protocol: one read-only query that reads the text of a range including the scrollback. In the role table it goes
  on the same line as the existing screen read (the query `haetty screen` uses): Control always, Observe only for
  sessions that allow observing. No other role check changes. A separate commit, "protected area, approved".
- The permission-prompt path, the hooks and the injected settings are not touched.

X0. Research (before code; tables in the record)
- The state now: the scope of the README line "No own text selection yet", how the mouse reaches a program that
  reports the mouse, the OSC 52 path, the paste path, where the selection colour rule (9625bbd) is used, whether
  copypasta supports CLIPBOARD and PRIMARY on X11 and on Wayland.
- What the two engines (libghostty-vt, haetty-vt) give: the marking of lines joined by a soft wrap, the cell
  information of wide characters, stable coordinates of scrollback rows. Decide whether the selection lives in the
  engine or in the GUI and write why. Default: the GUI holds the selection state (it differs per window) and gets the
  text through the query.
- A table, from the official docs, of the selection behaviour of Ghostty, kitty, WezTerm and Windows Terminal (word
  boundary characters, the range of a triple click, wrapped lines, trailing blanks, the rectangle-selection key, the
  bypass key while the mouse is reported, whether a selection is copied at once). Defaults follow Ghostty; where they
  do not, write why.

X1. Selection
- Drag: selection by cell. A wide character (Hangul, emoji) is selected with both its cells. A combining character
  with its cell.
- Double click: a word. The boundary characters are the setting `selection-word-chars` (default from X0's table).
  Triple click: the line (the whole logical line joined by soft wraps). A drag after a double or triple click extends
  by word or by line.
- Shift+click: extends the selection's end to that cell.
- Alt+drag (or the key decided in X0): rectangle selection.
- Dragging out of the screen scrolls into the scrollback and extends. A selection can also start inside the
  scrollback. When new output pushes the screen, the selection points at the same text. When selected rows leave
  through the scrollback limit, the selection shrinks by them or goes (it never points at the wrong text).
- While a program has mouse reporting on: the mouse goes to the program as now. A drag with Shift held becomes
  haetty's selection (that drag does not reach the program).
- On the alternate screen (vim, Claude Code's full-screen renderer) Shift+drag selection works too. When the screen is
  redrawn and the selected cells' content changes, the selection goes.
- What clears the selection: a click outside it, a key (setting `selection-clear-on-typing`, default true), a change
  of the selected area's content, Esc.
- A drag over the sidebar, the tab bar or an overlay (diff, an agent's record, the settings panel) is not a terminal
  selection. Text inside the diff and agent-record screens can be selected and copied the same way (read-only
  screens are where people copy from most). Not the settings panel.

X2. Copy and paste
- Copy: Ctrl+Shift+C (if it already does something else, decide from the conflict table §3.11), palette "Copy".
  Setting `copy-on-select = false | true | clipboard` (Ghostty's meaning; the Linux default is true, into PRIMARY).
  With no selection Ctrl+Shift+C does nothing (it is not sent to the program).
- The copied text: lines joined by a soft wrap are joined without a newline. Trailing fill blanks of a line are left
  out. A rectangle selection: a newline per row. The second cell of a wide character makes no character. Tab
  characters: a tab if the engine keeps it, else spaces (record which).
- PRIMARY (X11 and Wayland): a selection goes into PRIMARY, and a middle click pastes PRIMARY (Shift+middle click
  while the program reports the mouse). If copypasta does not support one side, that side does CLIPBOARD only and it
  is recorded. No new dependency.
- Paste stays the existing path (bracketed paste mode, the handling during a permission wait). Confirm with the
  existing cases of `tests/permission.rs` that the selection feature does not change the paste path's permission
  handling or Origin.
- Copying a large selection (tens of thousands of scrollback rows) does not block the UI thread. A limit (a constant,
  no setting, e.g. 16 MiB); over it, one line in the status row says so.
- No selected text in logs.

X3. Drawing (DESIGN §2)
- The selected area is drawn with the theme's selection-background and the existing text-colour rule (9625bbd). No
  new accent colour. A selection comes only from the person's input, so the "idle screen grey only" check stays 5/5,
  measured with no selection.
- While selecting, the grid size and the bytes going to the program do not change.
- A rectangle selection and a normal one look different on screen (by their shape).

X4. Tests
- Unit: coordinates → range (word, line, rectangle, starting on either cell of a wide character), range → text
  (joined lines, trailing blanks, Hangul and emoji, combining characters, empty lines, a range across the screen and
  the scrollback), following when output pushes, leaving through the limit. The same table on both engines.
- Daemon: the new query's roles (Observe refused for a session with observing off), a request out of range, a large
  range.
- Xvfb e2e `scripts/e2e/select.sh`: in a zsh tab drag → Ctrl+Shift+C → the clipboard content matches; double and
  triple click, Shift+click, rectangle, dragging into the scrollback, copy-on-select and PRIMARY, middle-click paste;
  in a (test) program that reports the mouse, a drag goes to the program and a Shift+drag becomes a selection; vim's
  alternate screen; a selection inside the diff screen; 0 resize log lines while selecting. Into run-all.
- Regression: the wheel, OSC 52, paste, link click (Ctrl+click), tab and sidebar clicks as before.
- Wayland: check PRIMARY and CLIPBOARD with wl-paste in this machine's real session type if possible (on a test
  display only; the person's real clipboard is never touched), else an item for the person.
- Key-to-screen latency and idle CPU with a large selection present.

X5. (skipped) release.sh's two defects were finished in 5e35b67.

X6. Docs and finishing
- README: a selection and copy section (a table of mouse actions, the keys, the three settings, Shift in programs that
  use the mouse); the line "No own text selection yet" deleted. Items in the settings panel's Terminal group.
- DESIGN §2 and §3, CHANGELOG, HANDOFF (the PX line of the order to Done), NORTH-STAR, `docs/look/px-*` dumps (a
  normal selection, a rectangle, a line with Hangul, inside the diff screen, three themes), §6.1 items for the person
  (dragging with a real mouse, a touchpad, HiDPI, PRIMARY on Wayland).
- Commits by unit of work, each passing the gate; before a push check-range 0 failing.
- At the end run the 0.4.1 candidate check (P3c included; gate, run-all, the short soak on both engines, check-range
  haetty-v0.4.0..<commit>, a release.sh dry run) and report the person's commands with the exact hash (including
  `HAETTY_MINISIGN_KEY=~/.minisign/haetty.key`). If the 0.4.0 release is published, write as an item for the person
  the procedure to check that "install 0.4.1 from the settings panel's Updates" works with a real release.

Keep
- No command to and no write into the stable instance, daemon, install folder or config. Processes: only dev and test
  ones, by PID or their own socket. Tests in an isolated HOME; the installed real claude is never started.
- Tests never touch the person's real clipboard (only Xvfb's).
- Credentials, signing keys and gh auth are neither read nor changed.
- No comments in new code (except external-spec behaviour, SAFETY, public items' doc comments, script usage headers).
  Why it changed goes into the commit body, without a per-file list.
- Commits: the user's git identity, no AI mark. At most two heavy jobs at a time. No Windows-only work; one line in
  PW's list (on Windows it builds, and selection uses CLIPBOARD only, the least behaviour).

Stop when
- One of the two engines cannot give soft-wrapped lines or stable scrollback coordinates, so the engine structure
  would have to change a lot (report the research and wait).
- A protected-area change beyond the scope above is needed.

Report
- The research tables and the choice, each part's result and evidence, latency and CPU before and after, size before
  and after, the candidate check table and the person's commands, what is unverified, the lines added to PW's list.

### PD. Claude Code's edit blocks redrawn side by side in place (point 1; the person's text of 2026-11-21)

Background (the person): the "side-by-side diff" asked for from the start was not a separate screen (P3b's overlay)
but the edit block Claude Code draws inside the conversation (red and green, one above the other) seen side by side,
as OpenCode does.

Go through to the end in one session without asking for confirmation midway. PQ's common rules apply.

Approved
- DESIGN §2 change: haetty redraws part of the program's screen (the lines of an edit block). Until now the rule was
  "the program's cells are drawn as they are", so §2 gets this exception and its condition (the matching rule
  below). Code and reference frames in one commit.
- Up to three real claude runs (a dev instance's tab, haiku): to record an edit block's real output together with the
  hook input at that time. In the recordings, prompts and file contents come from a test repository only.
- Protected areas are not touched. Neither the hooks' content nor their output rule changes. Only the edit information
  already received is used (the PreToolUse snapshot and PostToolUse of Edit, Write, MultiEdit, NotebookEdit).

D0. Research and measurement (before code)
- How OpenCode draws an edit inside the conversation side by side: the width threshold, line numbers, long lines
  (cut / wrapped), context lines, new and deleted files, colours. Checked in the official repository and docs; screen
  examples recorded.
- Collect every shape of the edit block Claude Code draws, in the installed version: the normal screen and the
  full-screen renderer (`CLAUDE_CODE_NO_FLICKER=1`); Edit / MultiEdit / Write (new file) / NotebookEdit; the block
  inside a permission question and the block after it ran; a block folded because it is long ("… +N lines (ctrl+o to
  expand)"); the block inside the Ctrl+O transcript view; wrapped long lines; tab characters; Hangul and wide
  characters; a narrow window; the block an `edit()` call of Code Mode leaves. A table of each case's header line,
  line-number column, marker characters, background colours, indentation.
- Whether Claude Code has a side-by-side diff setting for the terminal: checked in the installed version's settings
  documentation, `/config` and the executable's strings. If it has one, this stage becomes "point to that setting in
  the settings panel and the docs", and the implementation below is not done (report and stop).
- Match rate: with the real output and hook input collected above, measure what % of "find the block and match it
  line by line" succeeds. At least 50 edit blocks (the three real runs + saved Claude Code output recordings). Under
  90 %: do not implement; stop with the table of the failed cases.

D1. Finding and matching (the condition that must pass before anything is drawn)
- Block candidates: in the screen (scrollback included), a group of lines under a header line that have the
  line-number column and the background colour.
- Matching: the deleted, inserted and context lines of a candidate must match one of that tab's edit records exactly,
  line by line (wrapped long lines joined before comparing, trailing spaces by the screen's rule). If no edit matches,
  or more than one does, nothing is touched. A block only partly on screen (cut by scrolling, folded) is handled only
  for its visible part, and only when that part matches contiguously.
- Matching uses only the values haetty received through hooks and the screen's cells. Files are not read again.
- Results are cached by a hash of the line contents. If the screen did not change, nothing is computed again. Time per
  frame has a cap (for example 1 ms); over it, that frame is drawn as it was.
- Files that look secret (the existing edit snapshot's exclusion rule) are not handled.

D2. Redrawing
- Draw only inside the range of lines the block took. The number of lines, the terminal size, the bytes the program
  receives and the snapshot's content do not change (resize log 0 lines, program input 0 bytes, checked by e2e).
- Layout: before on the left, after on the right, a dim vertical line in the middle. Line numbers on both sides.
  Changed lines paired on the same row; a line on one side only leaves the other side empty. Context lines the same on
  both sides. The changed part inside a line gets a deeper background (by word; by line only if that is too costly).
- One logical line is one screen row. A line wider than the half width is not wrapped but cut with … at the end. That
  way the rows needed never exceed the original block's rows. Rows left over are blanked with the body background.
- Colours: the theme's diff colours (based on colours 2 and 1, as the overlay uses now) and dim grey. No new colours.
- At the right end of the block's header line one dim mark (for example "⇄"): it means haetty redrew this block.
  Clicking it, or a chosen key over the block, turns only that block back to its original shape.
- Width: only when the program area is at least `inline-diff-min-cols` (default 110) columns. The same threshold when
  a docked sidebar makes it narrower. Below it, as it was.
- A new file (Write) and a full deletion have nothing to split, so they stay as they were.
- A block inside a permission question is redrawn by the same rules, but the question's option lines and the borders
  above and below them are never covered. While redrawn, the permission-wait mark and the input hold stay as they
  are (one case added to `tests/permission.rs`; no code change, a check only).
- Text selection (PX): selecting and copying over a redrawn block gives the text of the side seen on screen (dragging
  on the left gives the before, on the right the after; line numbers and the vertical line are not copied; a cut line
  gives the whole line). If PX is not in main yet, this item is postponed until after PX, with one line written.
- Clicking the block's file name opens P3b's overlay on that file (to see a large change wide).

D3. Setting and turning it off
- `inline-diff = split | unified` (default split: the feature the person asked for). The settings panel's Claude Code
  group, palette "Toggle inline diff layout". With unified nothing is redrawn.
- The README says clearly: this is haetty redrawing on the screen, Claude Code's behaviour and output do not change;
  when matching fails the original shape shows; if Claude Code changes the block's shape, the original shape may show
  for a while.
- The text `haetty screen` and Observe clients read is the original screen (only the window's picture is redrawn).

D4. Tests
- Replay test: replay the real output and hook input collected in D0 as they are, and check for each block "match
  succeeds → redrawn" and "match fails → untouched". The set goes into the repository (test repository content only)
  so it can be run again when the Claude Code version changes. How to build the set is written in the docs.
- Counter-examples: a screen one character different from the edit record, two edits with the same content, a block
  partly visible, a hook that arrives late (drawn as it was first, redrawn after it arrives), a shell tab where another
  program happened to print similar lines (no edit record, so untouched), both engines.
- Renderer: reference frames (normal, in-line highlight, cut long line, Hangul, folded block, inside a permission
  question); the idle-screen grey-only check stays 5/5 (diff colours only while a block is on screen).
- Xvfb e2e `inline-diff.sh`: a fake claude prints blocks of the real shape and the hooks; the side-by-side layout
  checked in the window's frame; the mark clicked back to the original; the unified setting; a narrow window; 0
  resize lines; 0 input bytes.
- Performance: in a long conversation with many edit blocks (scrollback full), key-to-screen latency and idle CPU
  before and after.
- One real claude run (within the approved three): two edits asked for in a dev instance, checked with frame dumps.

D5. Docs and finishing
- DESIGN §2's exception and condition, "as built" in §13, README, CHANGELOG, HANDOFF, NORTH-STAR (point 1's
  "side-by-side diff in the chat" is filled by this stage; P3b is written as "a separate screen").
- `docs/look/pd-*`: the same edit's original shape and side-by-side shape next to each other, in-line highlight, a
  long line, inside a permission question, with a docked sidebar, the narrow case left as it was, three themes.
- At the end, the candidate check and the commands for the person (the version is the next number at that time).
- PW's list: Windows reference frames, the Windows version of `inline-diff.sh`.

Stop when
- Claude Code has an official setting that does the same.
- D0's match rate is under 90 %.
- In the full-screen renderer the block's range of lines cannot be known reliably (report a plan that supports the
  normal screen only, with its limits, and wait).

### PK. Three working rules and the rule–enforcement table

Follow the PK text below as it is (the skill texts and their sha256 were given with it). Added:
- `.ps1` files are not changed; they go into PW's list.
- Item 4's first kind gets the check "did the tests remove by themselves the folders they left in `/tmp` and
  `HAETTY_TEST_TMP` (read-only ones included)". On 2026-11-20 `/tmp` was 80 % full and the gate failed.
- release.sh's executable bit and notes path were finished in 5e35b67. What is left is one thing: the gate checks the
  executable bit of the scripts the user runs directly.
- `agents/worker-readonly.md` has the person's uncommitted change. Do not touch it. If the Dropbox mirror is skipped
  because of it, only mention it in the report.

The PK text (the person's, followed as it is):

Stage PK: put three working rules into the repository and apply them by default (a short session; product code is not
changed).

If another stage (PM etc.) is in progress, start after that session ends. Two sessions never edit CLAUDE.md in the same
checkout at the same time. Go through to the end in one session without asking for confirmation midway. If it does
not finish, do only 1–3 and leave 4–5 as proposals.

Approved scope (approved in advance)
- Making the three new skill folders under the repository's `skills/` and registering them in MANIFEST.md's Skills
  section.
- Copying those three folders under this machine's `~/.claude/skills/` (MANIFEST.md "Apply on another computer": a
  copy, not a symbolic link). Before copying, back up `~/.claude/skills` with the date appended.
  `~/.claude/skills/synced/` is only read, never touched. `~/.claude/settings.json` and `agents/` are not changed.
- Putting the content of 2 and 3 below into `haetty/CLAUDE.md`.

1. Writing the skill files
- Write each of the three blocks of the "skill texts" exactly to these paths. A block is from the line after
  "<<<FILE path" to the line before "FILE>>>"; the two marker lines are not in the file. UTF-8, LF line ends, ending
  with one newline after the last line. Do not edit, translate or re-wrap the content.
  `skills/no-comments/SKILL.md`, `skills/encode-in-structure/SKILL.md`, `skills/change-trail/SKILL.md`
- After writing, check with sha256sum. If it differs from the values below, write again. If it still differs after
  three tries, stop and report which line differs (do not change the content to match the value).
  ```
  081dcf985ee508b32073972fc3a42caf5474c8d46c0b208b9aaa171aa88c7d8b  skills/no-comments/SKILL.md
  c3a9dbb190002010ba13f40d70fbec8c7ce62e0b1405dced68315058e5fc14c0  skills/encode-in-structure/SKILL.md
  50d51aace04a9c065993d952a815453d74dab825fc1dffe697bcab371983c0b0  skills/change-trail/SKILL.md
  ```
  (Done at registration, commit 7eab7a0: all three equal on the first write. PK checks them again.)
- Each folder gets a SOURCE.md in the form of the existing skills: source "the skills the user gave on 2026-11-17
  (.skill files), the same names as the claude.ai account's skills", date and machine; under Local modifications
  "the version refined in the 2026-11-17 review: no-comments 4 places, encode-in-structure 3 places (a proportionality
  section added), change-trail 2 places".
- In MANIFEST.md's Skills section, add the three names under a sub-heading distinct from the existing list (their
  source is not pstack-claude, so they are not mixed into that paragraph). If the sections' habit of md5 lines also
  applies to skills, follow it.
- If `~/.claude/skills/synced/` has a skill with the same name, compare whether the content is the same and only
  report (if the same name is in two places, check with claude's skill list which one is used and write it down). Do
  not delete or change them.
- Before copying into `~/.claude/skills/`, check whether other claude processes are running (MANIFEST's Notes); if so,
  write that in the report and go on with the copy.
- The worker definitions in `agents/` are not changed (per MANIFEST, workers can only use skills preloaded for them).
  Whether to preload no-comments into the workers that may write is only a proposal.

2. Three lines in `haetty/CLAUDE.md` "Working rules"
- No comments in new or changed code (only no-comments' "comments that stay" exceptions). Existing comments are dealt
  with only when that line is changed. No repository-wide clean-up. Comments in protected areas are neither deleted nor
  moved.
- Why it changed goes into the commit body and `docs/history/` (change-trail). No per-file change list in the body.
  "Checked:" and the unverified items are written as now. The decision log's place is the "Choices made" section in
  `docs/history/` (no `docs/decisions.tsv`).
- When the same mistake or instruction comes up twice, make it an enforcement, not text (encode-in-structure). An
  incident that cannot be undone or that touched stable or the real environment is enough once. A tool that would
  grow bigger than the work itself is not built but written in the report as a proposal.
The three skills' check runs once at the end of a stage, on that stage's diff only. CLAUDE.md's line "Code, comments,
docs and commit messages in English" stays as it is.

3. The rule–enforcement table
- Move the rules of CLAUDE.md, HANDOFF §3 and §4, OPERATING and dev-commands one line each into a table: rule /
  enforcement / where. Write the enforcement as it really is (test-guard, check-range, known-gate-failures, the gate,
  deny rules, types, release.sh's session check, none).
- If the table makes CLAUDE.md too long, put it in `docs/RULES.md` and point to it with one line in CLAUDE.md.
- For a rule that already has an enforcement, shorten its prose to one line. The rule's content does not change. When
  moving lines, check with `tools/check-moved-lines.py` that no line went missing.
- Report the number and the list of the "none" rows.

4. Encode only the two kinds that have already happened twice or more (each with the smallest means)
- Tests that touched the real environment, stable or the installed real claude (writing into the real
  `~/.local/share`, trying to connect to the stable daemon, ten test daemons left running, the real Claude Code started
  six times on Windows): as run-all's last check, "no haetty process started by the tests is left" and "the stable
  processes' PID and start time are the same before and after". test-guard checks that when a test script calls
  claude, there is no claude outside the test folder on PATH (`.sh` and `.ps1` both; `.ps1` cannot be run here, so
  marked Windows unverified).
- Stale tests reported as passing (the wizard that grew to seven questions, the soak that counted attempts as
  successes): check that an e2e script ends as a failure when it cannot confirm "the result of what it did", and find
  and fix the places that count only attempts.
- For each, reproduce the past mistake, confirm the check fails, and write the method in the commit body.

5. A comment check applied only to newly added lines
- Put into the gate a script that counts ordinary comments (`//`) on Rust lines added against origin/main. Allowed:
  SAFETY, lines with a link, lines naming a specification or an external program (the list is a table inside the
  script). Doc comments (`///`, `//!`) are not counted.
- Until 2026-12-19 it only lists them as a warning, not a failure. Existing comments are not touched.
- The script's error text names the alternatives: express it with a name or type, move it to the commit body, encode
  it as a check if it is a constraint.

6. Finishing
- A record in `docs/history/`, HANDOFF updated (400 lines or fewer), the repository root's MANIFEST.md updated. Commits
  split by unit of work, each passing the gate. Before a push check-range 0 failing. The Dropbox mirror updated with
  the existing script.
- Report: the sha256 result of the three files, the comparison with synced/, the "none" list of the table, item 4's
  reproduction and how the failure was confirmed, item 5's current number of warnings, what was not done.

Keep
- Product code (`crates/`) is not changed except test code strictly needed for 4 and 5.
- No command to and no write into the stable instance, daemon, install folder or config. Processes: only dev and test
  ones, by PID or their own socket.
- Protected areas are not touched. If it becomes necessary, stop and report.
- Commits: the user's git identity, no AI mark and no Co-authored-by. Past history is not rewritten.

### PT. Messages and hand-over between sessions (point 3; the person's text of 2026-11-21)

Approved (protected area §8.4's delivery path, up to this scope): a queued message through which haetty delivers text
to a session. Only as `Origin::Program`, only after the receiving session's turn has ended, never while it waits for a
permission question. No path that becomes an answer to a permission question is made. DESIGN §2 change (the message
marks on the tab and in the sidebar, the inbox line).
- `haetty send SESSION|WORKER "text" [--file F]`: queued and delivered at the end of the next turn. Cancel
  (`haetty send --cancel ID`), list what is waiting. One line each in the sender's and the receiver's Log (the body is
  not kept in log files; it shows only on screen).
- `haetty ask "question"`: a worker asks the coordinating session or the person and waits for the answer (time limit,
  exit code). The sidebar's Workers line shows "t3 asks" and the question's first line. The answer goes by
  `haetty send`, or the person writes it with Enter on that line.
- `haetty handoff [--to new-tab|new-window|worktree] [--model M]`: has the current session write a hand-over summary
  (what was done, what is left, the files involved, the end condition) and starts a new session with that summary as
  its first prompt. The summary stays as a file that can be opened from the sidebar. The original session and the new
  one show as parent and child in the sidebar. The new session's report is received by the original with
  `wait worker`.
- `send` and `ask` also work between two equal tabs (not only coordinator and worker). The receiving tab sees in its
  own sidebar who sent it. Each tab can turn on "do not receive messages"; the default is receive.
- The window: moving a tab to another window (palette "Move tab to new window", attaching a detached tab to an existing
  window). Two windows share the view of one daemon's sessions.
- Cutting off: "Stop messages to this tab" in the sidebar or palette empties the queue and blocks it in one step.
- Tests: no delivery during a permission wait (0 bytes received by the program), arrival at the turn's end in one
  piece, cancel, do-not-receive, the Observe role cannot send, the Xvfb e2e `messages.sh`, up to two real claude runs
  (haiku: one tab asks another and continues with the answer).
- These tools are not put into `haetty mcp` (P5) (what external tools may send is decided by the person in P8).
- At the end, a release candidate.

### PL. A path from hand corrections to checks (points 3 and 1; the person's text of 2026-12-01)

The person's order change of 2026-11-30 put PL after PT and before P4; its text came on 2026-12-01 (the person's
words, in English, meaning unchanged).

Background: when the person keeps correcting the AI's output by hand, line by line, that experience has to become a
lint rule or a CI failure (the encode-in-structure skill, `docs/RULES.md`). haetty already receives the signals of the
moment of correction, so it makes sure that moment is not lost, and hands the work of turning it into a rule to a
worker. PQ's common rules apply. The stage runs to the end in one session and asks for no confirmation midway.

Approved:
- DESIGN §2 change: the sidebar's Lessons section and the correction-candidate mark (one dim character), the note input
  line, the Lessons overlay. Code and reference frames in one commit.
- Real claude up to 3 runs (dev instance, haiku): 2 to check the flow in which L3's worker receives the evidence and
  makes a check, and 1 for the real check PT could not do: "one tab asks another (`haetty ask`), gets the answer and
  carries on".
- Protected areas are not touched. What is handed to the worker goes by PT's handoff path as it is.
- Hooks: only what is received now is used. The hooks' content and output rules are not changed.

L0. Research (before code)
- A table of the signals received now that could be "correction candidates": an edit proposal rejected (`d` in the
  diff overlay; how a rejection at a permission question appears in the hooks), a turn cut with Esc (the next
  UserPromptSubmit without a Stop), a line Claude wrote that the person changed (the file changed after the edit
  snapshot without a tool call), the same Bash command failing repeatedly (PostToolUse's exit code; command strings
  compared only as hashes), the same range of the same file edited again three times or more in one conversation. For
  each signal: its source, how it can be a false positive, and whether it is in the code now.
- From the past stage records (`docs/history/`), pick the cases written down as "the same mistake twice", and divide
  them into those the signals above would have caught and those they would not. Write that the kinds that cannot be
  caught are left to the person's notes.
- Check that the format of `docs/RULES.md` can be read by a machine and one line of it changed (the table's columns,
  the "none" notation). If not, tidy the format (without changing the content).

L1. Keeping a correction
- When a candidate appears, one dim mark beside that tab's line in the sidebar. Nothing is recorded automatically.
- One key (chosen from the conflict table), the palette's "Note a correction", and the command line `haetty lesson add
  "text"`: they take a one-line note. If there is a candidate its evidence is attached; without one the note alone
  works.
- Stored in the repository's `.haetty/lessons.tsv` (tab-separated, one per line: id, time, file and line range within
  the repository, signal kind, the person's note, group name, state open | encoded | dropped, the linked `RULES.md`
  line number or check name). Outside a repository: haetty's state folder. Whether it goes into `.gitignore` or is
  committed is the person's choice (default: committed; written in the README).
- Only the person's note and the location are stored. Prompts, conversations, file contents and command strings are not
  stored. The diff that is the evidence is pointed to only by a commit hash or an edit snapshot's id (when the
  snapshot is gone it shows as "no evidence").
- Files that look secret are not made candidates (the existing exclusion rule).

L2. Telling at the second time
- Groups: when leaving a note the person picks an existing group name or writes a new one (a list filtered as they
  type). haetty never groups by itself.
- When a group has two or more open, the sidebar's Lessons section gets a line "encode: <group>". One marked by the
  person as an incident that cannot be undone or that touched the real environment makes it appear with one alone.
- The Lessons section (one summary line on top + a list that folds): `RULES.md`'s number of rules, how many are
  enforced, the number of "none", the number of open corrections, the groups waiting to be encoded. The numbers are
  read from the files, never made up.
- The Lessons overlay: a list by group; on each line Enter opens the evidence (the diff overlay), `e` makes a rule
  (L3), `x` drops it, `m` moves it to another group.
- Command line: `haetty lesson list [--json]`, `haetty lesson show ID`.

L3. Handing the making of a rule to a worker
- `e` in the Lessons overlay, or `haetty lesson encode <group>`: starts a worker in a new worktree by PT's handoff. Its
  first prompt is a summary haetty writes: the group's notes, where the evidence is, the related lines of `RULES.md`,
  and the instruction — "Follow the encode-in-structure skill. Choose the smallest means of enforcement (structure or
  types > lint > test > CI). First show the new check failing by reproducing the past mistake, then show it passing on
  the current code. Change that line of RULES.md. Do not build a tool that grows bigger than the work; report it as a
  proposal. Do not touch protected areas."
- The summary stays as a file and can be opened from the sidebar. Since PT's record says "the summary file cannot be
  opened from the sidebar", PT's proposal (a "summary" line under a handed-over task in Workers, a read-only view) is
  built in this stage. `haetty send --wait` (returns when delivered) goes in too.
- When the worker's report (STATUS format) is verified, that group's lines become encoded and get the check's name.
  When it is blocked or needs review they stay open and the reason shows. Putting it into main is done as now, after
  the person or a coordinating session has passed it through the gate (`haetty merge` if there is one).
- When the worker stops at a permission question it is left stopped. haetty does not answer.
- When the person made a check directly without a worker: `haetty lesson encoded <group> --by <check name>`.

L4. Showing when a check caught something
- When the gate or a test fails and the failed check's name is linked to a group in `lessons.tsv`, one line "caught by
  <group>" in the sidebar's Log. The link is made only by the check name matching (no guessing).
- This stage goes only this far. Comments on hunks in the diff overlay (sending a comment to Claude while also keeping
  it as a correction) are decided after seeing use, so they are written only as a proposal.

L5. Tests and docs
- Unit: tsv read and write (notes with tabs and newlines, broken lines, two windows writing at once), changing one line
  of `RULES.md` (the other lines byte for byte the same), signal → candidate (a replay test of each signal and its
  false-positive cases).
- Xvfb e2e `lessons.sh`: with a fake claude make a rejection and a repeated failure → mark → note → the encode line at
  the second → `e` starts a worker (a fake worker reports verified) → the switch to encoded and the `RULES.md` line
  changed. Put into run-all.
- Real claude (within the approved 3 runs): carry L3 through to the end with one open case of this repository, and
  check that the check made fails on the past mistake. Write the result in the record (whether it was useful, what the
  summary lacked). And check PT's ask/answer round once with a real model.
- README "Lessons", `docs/RULES.md`'s head on its relation to `lessons.tsv`, DESIGN §2 and §13, HANDOFF (the order's PL
  line to Done), NORTH-STAR, CHANGELOG, `docs/look/pl-*` dumps (wide window, narrow window, three themes; together with
  the narrow-window and other-theme dumps of the message marks that PT could not leave).
- At the end the release candidate check and the commands the person runs (exact hashes, `HAETTY_MINISIGN_KEY`
  included). At the start, read `releases/latest/download/manifest.json` and correct HANDOFF's version line to the
  facts (0.4.3 was tagged and published by the person on 2026-11-30).
- PW's list: Windows reference frames, a Windows version of `lessons.sh`.

Stop conditions:
- When rejections or cut turns cannot be known from the hooks, so that half or more of the candidate signals cannot be
  made (report that it goes on with notes only, and continue with L1's automatic candidates left out; do not stop).
- When a protected-area change beyond the scope above is needed.

The stages P4–P9 and PW: their PQ text is under each section, "Added in PQ".

### PA. Turn the text agents read into checks, and measure whether the text that stays earns its place (the person's text of 2026-12-05)

Registered during P7·P8 (2026-12-05), to run after it: HANDOFF's order P7·P8 → PA → P9 → PW. The person's original
(Korean) is in [history/2026-12-05-p78.md](history/2026-12-05-p78.md), "The person's second text".

Follows PQ's common rules. Runs to the end in one session without asking for intermediate confirmation. Follows the
encode-in-structure skill. Waits are by PID; the candidate check runs only through `tools/candidate-check.sh`.

Scope: every text a session is set to read — `haetty/CLAUDE.md`, `docs/HANDOFF.md`, `OPERATING.md`, `RULES.md`,
`dev-commands.md`, `SELF-HOSTING.md`, `NORTH-STAR.md`, `DESIGN.md`, `CONNECT.md`, `docs/tokens/`, `docs/design/`, and the
repository's `skills/` and `agents/`. The records (`docs/history/`, `STAGES.md`, `CHANGELOG.md`, `docs/checks/`,
`docs/look/`) are not in scope: they are neither deleted nor edited. Whether they can be taken out of "what is read at
session start" is looked at, though. `README.md` is a document for users and not in scope (its generated tables stay as
they are).

**A1. The list (before any code, as tables in the record)**
- For each file above: bytes and lines, and when a session actually reads it (always at the start; when a stage points
  to it; when a skill is invoked; pointed to by nothing). The total that CLAUDE.md's "Read at session start" pulls in,
  in bytes and approximate tokens.
- Classify by sentence or rule:
  (a) what the code, types or a script's usage already say → delete;
  (b) what can be enforced by machine → move into a check and delete the text;
  (c) what needs judgement → a candidate to keep, short;
  (d) safety and permission boundaries → enforce where possible, but the text stays ("Not deleted" below).
- Look again at every `none` row of RULES.md: (b), (c) or (d)? Record the number of `none` rows now and after.

**A2. Move and delete**
- Move (b) to the smallest means of enforcement (structure and types > lint > test > gate step). For each, first show
  the new check failing on a reproduction of the past mistake, then passing on the current code. No tool that grows
  larger than the work itself: such a tool is written down as a proposal.
- The text of a moved rule is deleted; only its RULES.md row stays (the rule in one line, the means, where).
- CLAUDE.md keeps only what no check catches. Its target size is set from A1's results and written in the record, and
  the gate keeps the limit (like HANDOFF's 400-line limit).
- HANDOFF: clear away the descriptions of finished stages and the traces of what has already been moved to records.
  Keep only what the next session needs to work (current state, the order, the PW list, what the person decides).
- Shrink "what is read at session start": split what is always read from what is read only when a stage points to it.

**Not deleted (whatever the score)**
- Lines on: credentials, signing keys and gh authentication; the stable instance and its install folder; not
  answering permission questions; tags, signing and releases; protected areas; the number of real claude runs; the
  user's settings files; test isolation; what is not logged; commit identity. These lines may be gathered in one place
  and rewritten shorter, but their meaning is not reduced. Where rewritten, before and after go side by side in the
  record.
- The bodies of the three skills (no-comments, encode-in-structure, change-trail) must stay identical to the ones in the
  person's account: not edited; a needed fix is written down as a proposal.

**A3. Measure whether the remaining text earns its place**
Approved: up to 12 real claude runs (a dev instance, an isolated HOME and worktree; the person's real settings and
conversation history are not read). The model is the one used for normal work; record which it was.
- Pick 2 tasks from this repository's real past work: one defect fix (one with a reproduction test), one small feature
  (one with an e2e). Each starts from the commit just before that work, and is scored by the tests and gate added then,
  plus hidden extra tests (kept where the running session cannot see them).
- Two conditions: A (all the text after the clean-up), C (a minimal CLAUDE.md with only the safety lines; no skills and
  no other documents). 3 runs per condition per task, in a clean worktree, the same commit apart from the text.
- Before running, write in the record: what is measured (gate pass, hidden tests passed, rule violations, time and
  tokens), and which results would lead to deleting what. Verdict rule: only a document with which A was not better than
  C in all 3 runs is written down as "does not earn its place". A weaker difference is written down as "undecided" and
  not deleted (3 runs per condition cannot tell small differences apart).
- In each run, count which files were actually opened, from the hooks' Read records (paths only, no contents). Tabulate
  the documents never opened.
- Scoring looks only at the diff and the test results (branch names, hashes and condition marks hidden). The scoring is
  done by a session other than the one that ran.

**A4. Report and clean-up**
- Tables: size per document before and after, the moved rules and their checks, the number of `none` rows before and
  after, documents never opened, score and tokens per condition, verdicts.
- Deleted are only what was judged "does not earn its place", and (a). "Undecided" documents and documents never opened
  are not deleted; they go into "What the person decides".
- A failure that recurs in the evaluation becomes a test or a lint, not new text.
- The evaluation tools (task definitions, hidden tests, run scripts) stay under `tools/` so they can be run again. How
  to run them is written only in the scripts' usage headers.
- At the end the gate and check-range. If product code changed: the version goes up, `tools/candidate-check.sh`, and
  the commands for the person to run with the exact hash. If only documents and checks changed, the version stays.
- What concerns Windows (the same checks on the `.ps1` side, gate steps) goes into the PW list.

**Stop when**
- The clean-up is possible only by reducing the meaning of something under "Not deleted".
- 12 real runs cannot carry even one task to the end (then skip A3, do A1, A2 and A4's tables, and report).

### R, T and D: the implementation of P7 and P8 (the person's text of 2026-12-05)

The person decided items 1–17 of design/14 §14.12 and design/15 §15.6 (each item carries its "Decided 2026-12-05"
there) and set the order. The person's original (Korean) is in
[history/2026-12-05-p78.md](history/2026-12-05-p78.md), "The person's decisions and order".

**Order** (HANDOFF "Next session"; T1·P-R1 since decision 21; TM, FL, R8, AD since P10, 2026-12-07): PA → R0·R1 → R2 → T1·P-R1 → R3 →
R4·R5 → R6 → R7 → TS → TM → FL → R8 → AD → D1 → P9 → PW. TM, FL, R8 (redesigned) and AD: [design/16](design/16-fleet.md); TM
only after the person's decisions 22–28 and approvals TM-1, TM-2. R4 also shows the last list first (§16.6).
- Each stage's content, tests and size are its line in design/14 §14.9–§14.11 and design/15 §15.5; they are not
  copied here.
  - R0, R1, R2, R3, R4, R5, R6: [design/14](design/14-remote-daemon.md) §14.9's table.
  - R7: §14.10 (work sent to another machine; decisions 11–13).
  - T1: §14.11 (Tailscale on the Hosts screen; decision 14).
  - P-R1: [upstream/rex-program-status.md](upstream/rex-program-status.md) §4 and the conditions below (decision 21).
  - D1: [design/15](design/15-delegation.md) §15.5 (decisions 7, 8, 10).
- R0·R1 are one session. R2 is one session and ends with a release candidate (0.8.0). T1 and P-R1 are one session (T1·P-R1). R4·R5 are one
  session and end with a candidate. R6 may go with R3. D2 and the J stages are not in the order.
- When R2 ends, its record's "For the person" lists, numbered, the protected-area approvals R3 and the stages after it
  and D1 need. The person gave them (2026-12-06).

**P-R1 and decisions 18–21 (the person, 2026-12-05, before R2; the original in
[history/2026-12-05-r0-r1.md](history/2026-12-05-r0-r1.md), "What the person decides").** 18: the exact version match
stays. 19: compression is decided after R6's measurements. 20: a window that opens again reconnects its remote tabs
by itself; a host that asks for a password or OTP waits on its line. 21: P-R1 (OSC 7501 marks) is done, with T1 in
one session. Its conditions:
- Observation only. The setting is off by default.
- Not used for the input hold.
- haetty runs no command because of a sequence in remote output.
- `msg`'s content goes into no log and no event record.
- The tab mark uses the shape of the existing marks and no new accent colour.

**Added to R0·R1's research (the person, 2026-12-05, during PA; before any code; into the record and
`docs/upstream/`).** Read Superlogical's Rex (https://www.superlogical.com/rex) and the protocol they say they
published, from the official pages and documents:
- The real format of the protocol by which a program tells the terminal its state (working, waiting, done) and a
  restart command: whether it is an escape sequence, its number, its fields; whether it is public and under which
  licence; whether Claude Code emits it.
- If the format passes through ssh as it is: whether haetty can read that state in an SSH tab of a host with
  `daemon = no` (an HPC login node) and use it for the tab's mark; the range and the limits of what is learned
  without hooks. Not implemented: written as a proposal. What is accepted is observation only; haetty never runs a
  command because of a sequence a remote program sent (a restart command is shown only, and the person runs it).
- Where Rex's server–client channel (latency, reconnecting, version mismatch) makes a different choice from
  design/14's R1, R2 and R6: a table. The design is not changed; what might be worth changing goes to "What the
  person decides".

**Common (every R, T and D stage)**
- PQ's common rules. One session runs to the end and asks for no confirmation midway. Waits are by PID; a candidate
  check only through `tools/candidate-check.sh`.
- None of the person's machines is connected to: not pauli, not dirac, no device of the tailnet, no HPC. The "remote"
  of a test is only design/14 §14.9's (an isolated sshd and a second haetty instance with an isolated HOME). Tests do
  not read the real `~/.ssh` or the real tailscale state (a fake `tailscale` script). A check on a real machine is
  written as "for the person to check": the command and what must be seen.
- haetty takes no part in ssh's authentication: it never reads, stores or types a password, key or OTP. It never
  edits the user's ssh config files.
- The remote install (`haetty remote install`) is a product feature that runs only when the person commands it; a
  session runs it only against the test's fake remote.
- A test fixes that no bridge and no install is ever started on a host whose `ssh-host.NAME.daemon` is not `yes`.
- Permission questions: in a remote tab too, only a key the person pressed in the window is an answer. The remote
  daemon decides the input hold and the Origin travels in the protocol. That a program behind a bridge, `haetty mcp`
  and an observing connection cannot answer is checked in every stage with cases in `tests/permission.rs` and
  `tests/observe.rs`.
- Command lines, prompts, task scripts and the contents of remote paths are not written to logs or the event record.
- A stage that changes the daemon's per-connection threads (R1, R2) ends with the one-hour soak.
- No Windows-only work: it goes into the PW list. A new scene follows RULES #142.

**Approved in advance (beyond this scope: stop and report)**
- R0 (protected area, IPC): `Hello`'s `via: Bridge` (set by the bridge, not the client), decision 1's role rule,
  the environment of a `Create` that came through a bridge, protocol 25. Each a separate commit "protected area,
  approved". A version-mismatch test that it and 0.7.x refuse each other.
- R1 (protected area, §3.7): the role limits of `haetty bridge` and `bridge --observe` (decision 3),
  `ssh-host.NAME.daemon` (decision 17).
- R2: the DESIGN §2 change (the connection-lost notice, the host mark on tabs and in the sidebar, `Enter` on the Hosts
  screen); code and reference frames in one commit. Up to 2 real claude runs (dev instance, haiku, in a tab behind the
  fake remote): whether a remote tab's sidebar follows through the real hooks.
- T1·P-R1: the DESIGN §2 change (the Hosts screen's Tailscale columns and actions, decision 14; P-R1's tab mark in
  the existing marks' shape, no new accent colour, decision 21). haetty answers no `sudo`
  or UAC question; a changing command is shown and Enter runs it in a new tab. `tailscale` runs only as a fake in
  tests.
- No other protected area is touched (the hooks' content and output rules, the injected settings, the delegated
  input path, the permission-prompt path).

## PR. The decisions of 2026-12-21: RC1 → DF1 → DF2 → DF3 → DF4 → AR1 (optional) → AR2 → AR4

The person's words are in [history/2026-12-21-decisions.md](history/2026-12-21-decisions.md) (items 18, 21, 22 are
the source of these stages: "전부 권고대로"). Drafts: [design/17](design/17-diff-panel-and-headless.md) §17.5–17.6 for DF1 to DF4,
[history/2026-12-21-architecture-proposal-review.md](history/2026-12-21-architecture-proposal-review.md)
for AR1, AR2 and AR4. PQ's common rules apply to each stage. Not staged, by the person's answers: HL0 (headless Claude
Code is not adopted), AR3 (decision 15 stays), the three-layer split of `haetty-cc`, capability negotiation (decision
18 stays), a relay between daemons (decision 22 stays), stored secrets (item 23 is open).

**Order** (HANDOFF "Next session"): RC1 → DF1 → DF2 → DF3 → DF4 → AR1 (optional) → AR2 → AR4. RC1 is first because it
is small, changes no behaviour and puts the role checks under the protected-area check before DF3 touches the daemon's
query handling. AR2 is documents only and may run in a session beside any other stage (it shares no file). DF4 is the
Windows PC's, on a `windows/<date>-df4` branch; the stages after it do not wait for it. An optional stage is not started
by "next stage": the person names it.

### RC1. The IPC role checks in a file of their own (protected area; the person's approval 18, 2026-12-21)

Scope
- Move `Daemon::message` and `Daemon::input` (now in `crates/haetty-daemon/src/lib.rs`) into a new file of the same
  crate (for example `crates/haetty-daemon/src/roles.rs`) as they are: same bodies, same names, same behaviour;
  visibility only as far as the move needs (`pub(crate)` or module-private, no public item of the crate changes).
- Add that file to `tools/protected-paths`. Update `docs/code/haetty-daemon.md`, `docs/code/tools.md` and the sentence of
  RULES #176 (and CLAUDE.md's list text only if the person agrees: CLAUDE.md names the checks, not a file) in a separate
  commit.

Approved (the person, 2026-12-21, item 18: "권고한 IPC 역할 검사 방식대로")
- One commit of its own with the move and the new line in `tools/protected-paths` and nothing else, whose message says
  "protected area, approved (the person, 2026-12-21: item 18, move of the IPC role checks, behaviour unchanged)".
- Everything else is not approved: any change of what a role may do, a changed message or error text, a changed order of
  checks, any other edit of the daemon.

Tests: the tests that pin the role checks (`tests/permission.rs`, `tests/observe.rs`, the daemon's role tests, RULES 152
and 153's tests) pass unchanged, with no edit to a test file; `tools/test-check-protected.sh` gets a case for the new
path (a change to the file without the phrase is refused); `tools/check-protected.sh` on the move commit passes with the
phrase; the gate; check-range 0 failing. A diff of the two function bodies before and after shows only the move.

Stop when: the move needs a body to change, a signature to change or a role table row to change (propose and stop); a
pinning test needs an edit; `lib.rs` loses or gains any logic other than the two functions' removal and a `mod`.

### DF1. Syntax colours in the diff screens (point 1)

Content: design/17 §17.6 "DF1" as written (the scanner in `haetty-gui` with the single entry `colour_of`; ten language
families by extension; the setting `diff-syntax = on | off`, default `off`; the measurement of a crate on a branch; the
inline form not changed).

Approved (the person, 2026-12-21, item 21: "좌우 diff 패널안", recommendations of §17.7 as written)
- The scanner written in haetty, and the measurement of a crate beside it on a branch that is not merged.
- The DESIGN §2 change of §17.5 items 1 and 3 with the reference frames (the frames of the three themes with colours
  on; the existing `diff*` and `inline-diff*` frames stay byte-identical with the setting off), in one commit whose
  message says "DESIGN §2 change, approved (the person, 2026-12-21: item 21, syntax colours in the diff screens)".
- Not approved: a crate in the build (the numbers go to the person first; PQ's rule: over +1 MB for the two targets, not
  added); syntax colours in the inline form (§17.5 item 4, a separate answer); the default `on`.

Tests, stop conditions: design/17 §17.6 "DF1". The Windows twin is written for the Windows PC (PW line).

### DF2. The docked diff panel (point 1)

Content: design/17 §17.6 "DF2" as written (`diff-dock = auto | off`, default `off`; the same `DiffView` docked; the
program's grid narrows exactly as for the sidebar; `focus_diff`).

Approved (the person, 2026-12-21, item 21)
- The DESIGN §2 change of §17.5 items 2 and 5, with the new frames `diff-dock`, `diff-dock-stacked`, `diff-dock-narrow`
  and a panel beside the sidebar in three themes, one commit: "DESIGN §2 change, approved (the person, 2026-12-21: item
  21, the docked diff panel)".
- The permission rule (§17.7 item 4, the first way; §17.5 item 6): the focused panel reads attention and `asking` and
  gives the keyboard back to the program while a permission question is asked. A protected-area commit of its own,
  message "protected area, approved (the person, 2026-12-21: item 21, the docked panel gives the keyboard back while a
  question is asked)", limited to reading attention for the focus rule.
- Not approved: any change to the attention state, the input hold, the hooks, the roles or the permission-prompt path
  beyond that read. If the rule cannot be built as a read, the stage falls back to the second way of §17.7 item 4 (the
  panel never takes the keyboard: mouse only, no `focus_diff`), which needs no approval, and says so.

Tests, stop conditions: design/17 §17.6 "DF2" (the `tests/permission.rs` cases, the resize log, idle CPU and latency).

### DF3. A live panel and more sources (points 1 and 3)

Content, tests, stop conditions: design/17 §17.6 "DF3" as written.

Approved: no protected area. A read-only protocol addition for "since the task's base" (a field on `GetGitDiff`) is
reported with its protocol number. A new query variant with a new row in the role table (now the file RC1 made) is
approved only under PQ's rule for read-only queries, in a commit of its own with the phrase "protected area, approved
(the person, 2026-12-21: item 21, a read-only query)"; anything that changes what a role may do stops the stage.

### DF4. Windows and remote checks (points 1 and 2)

Content: design/17 §17.6 "DF4". Done on the Windows PC's branch `windows/<date>-df4`; kramers merges after the Windows
PC's run and the Linux gate, on the person's word. Approved: no protected area. Stop: a frame differs beyond the
approved change (recorded with a difference image, not updated).

### AR1. `haetty-update` without `haetty-cc` (optional; build structure)

Content: a crate `haetty-json` holding `json.rs`; `haetty-cc/src/lib.rs` says `pub use haetty_json as json;` and keeps
`pub use json::Json;`; `haetty-update` depends on `haetty-json`; a row in design/02 §3.2. `report.rs`, `state.rs`,
`settings.rs` and `proxy.rs` are not edited.

Approved (the person, 2026-12-21, item 22: "optional", staged as the review drafts it): the stage itself, when the
person names it. No protected area, no new dependency.

Tests: `cargo tree -p haetty-update | grep -c haetty-cc` is 0; the tests of `json` move with the file; `tools/check-build-shape.sh`
sizes unchanged; the gate; the Windows cross build. Stop when: a protected file would have to be edited, or the
executable's size changes.

### AR2. What other agent programs offer (research, documents only; point 4)

Content: review "AR2": for Codex, Gemini CLI and OpenCode (and any the person adds), from each program's official
documentation: OSC 7501, hooks or a status output, session and transcript files, how its permission questions are shown,
whether starting it needs a login. A table in a new `docs/upstream/` file and a design section with the options; the
crate or module name question (`haetty-agents` clashes with `agents.rs` and the sidebar's Agents).

Approved: documents only; nothing installed, run or connected to; no isolated run (the person has not allowed one);
credentials never read. Tests: `tools/check-docs.py` clean. The person decides afterwards whether Tier 2 belongs in
haetty and whether scraping may ever decide a state. Stop when: a source would need a login or a run.

### AR4. A port-forward helper (`ssh -L`; point 2)

Content: review "AR4": the Hosts screen (or the palette) shows `ssh -L PORT:HOST:PORT NAME` for a chosen host; Enter runs
it in a new tab, as `tailscale up` and `mcp install` do; haetty adds nothing to the person's ssh arguments itself.

Approved (the person, 2026-12-21, item 22): the helper in that form; no protected area. DESIGN §2 is not approved: if the
built form needs a sentence of §2 changed, propose it and stop. Tests: `scripts/e2e/ssh.sh` style with the isolated sshd
(the command shown equals the one run; no `-L` anywhere else in `hosts.rs`; the existing test that allows only `-t`
stays); Windows: `ssh.exe`, unverified (PW line). Size about 200 lines.

## DV. Devices in the sidebar and moving files: DV1 → DV2 (the person's text of 2026-12-27); MW3 later

The person's text, 2026-12-27 (Korean, summarised in [design/30](design/30-devices-and-transfers.md), the start):
the other devices' connection state under the sidebar's Log, favourites, connecting by a click; sending and getting
files and folders with the system's `scp` and `rsync`; and, for later only, easier several windows. Built on
`haetty/devices` without stopping for the pictures; the merge into `main`, the DESIGN §2 sentences
(design/30 §30.7), reference frames and any protected-area change are the person's after the pictures.

### DV1. The Devices section (points 1 and 2)

design/30 §30.2: one device per line, a dot whose colour comes from one table (green connected, red dropped or waiting
for the person's answer, grey off or not connected; the person's first reading, kept easy to change), favourites
pinned by the person, the recent devices suggested and not pinned, a click goes to the device's tab or connects as the
Hosts screen's Enter, no ssh connection made for the section, the space steps when the sidebar is short.

### DV2. Moving files (point 2)

design/30 §30.3: the send and get form from the Hosts screen (`s`, `g`), the Devices section and the palette; rsync
when both ends have it, else scp (Windows with scp alone); one check before the start, asking before anything of the
same name is replaced; progress, cancel, done, failed; the recent folders; dropped files on Windows and X11 (Wayland:
the form's field, winit has no drop there); never a deleting option; passwords and keys stay ssh's (`BatchMode`, and a
tab where ssh may ask).

### DV3. The rsync count of what a replace overwrites (design/30 §30.3.2)

The step §30.3.2 left for after DV2, needing no decision: when rsync is the tool and a name that exists is a folder,
a dry run with BatchMode counts the files `y` would replace, and the question says so, in the window and in
`haetty transfer --ask`. The answer never waits for it. Also: a question too wide for its keys keeps the question in
view (the keys are on the last row). Assigned by the coordinating session on 2026-12-27 after the person's
"모든 세션이 동시에" instruction.

### MW3 (later, not started): several windows made easier

The person, 2026-12-27: "여러 창을 더 간편하게 띄우고 다루는 기능" (opening and handling several windows more easily), to be
written down for later and not built now. Starting points: design/20 §20.5 (one process per window, moving tabs and
panes between windows, tab sets of several windows, monitors and positions) and MW1–MW2 of PV; `haetty/sysbar-nw`'s
`NewWindow` action (Ctrl+Shift+Enter, not on `main`). Open for the person when it starts: a window list in the palette
or the sidebar, moving a tab to another open window, saving and restoring the windows' places, one key to tile them.
Not started until the person says so.

## PV. Other devices' sessions, panes, several windows: TV0 → MV1 → TV1 → TV2 → MW1 → MV2 → TV3 → MW2 (the person's decisions of 2026-12-24)

The person's words are in [history/2026-12-24-design20-decisions.md](history/2026-12-24-design20-decisions.md) ("전부
권고대로", 14:15 KST; MV1's scope "1~3번 권고대로", 13:00 KST). Design: [design/20](design/20-tailnet-sessions-panes-windows.md),
whose §20.6 holds each stage's scope, size, tests and risks. PQ's common rules apply to each stage.

**Order** (HANDOFF "Next session"): after G2, before G3. TV0 → MV1 → TV1 → TV2 → MW1 → MV2 → TV3 → MW2. Beside them:
FP (the font, any time, not before MV1) and TS-W (the Windows listener branch, on the Windows PC). MV2, TV3 and MW2
start on the person's word after using the stage before. Later: TV4 (Linux works the Windows PC's sessions), after TS-W.

**Approved for every PV stage:** the choices of design/20 §20.8 (Q1–Q15). **Not approved by them:** a stage's DESIGN §2
sentences and new reference frames (except MV1's, within Q15's scope), any change of an existing reference frame (shown
before and after, Q14's rule), and any protected-area or protocol change other than TV0's. Each stage proposes these
when it starts and stops for the person's approval.

### TV0. Remote observers attach only observable sessions (protected area; the person's Q11, 2026-12-24)

Scope
- design/20 F1: an Observe client through a bridge or the tailnet (`Via::is_remote`) that sends `Attach` for a session
  that is not observable gets `Denied` ("not observable"), as `GetScreen`, `GetClaude`, `GetRows` and the others do;
  an observable session still streams. A local Observe client is unchanged (`haetty status --screen` and the e2e
  scripts rely on it; it runs as the same OS user).
- When the person turns observing off for a session, the remote observers attached to it stop getting its frames.
- In `crates/haetty-daemon/src/roles.rs` (protected: a commit of its own whose message carries "protected area,
  approved (the person, 2026-12-24: Q11, …)") and, for the second point, `set_observable` in `lib.rs`.
- No protocol change (an existing reply, `Denied`), no new message, no change to any other role rule. If the fix needs
  more than this, stop and ask.

Tests: a regression test through a bridge (`--observe`) and through the tailnet (`tailnet-listen = observe`, the fake
LocalAPI): a non-observable session is denied and sends no frame; an observable one streams; turning observing off
stops the frames; a local observer still attaches. Each commit: the hooks and the touched crates' tests. After G2 is on
`main`: rebase, then once on the tip `stage.sh gate`, `check-range --tip-only` and run-all, then the merge.

### MV1. Two panes (point 1; the person's Q15, 2026-12-24)

Content: design/20 §20.4 for two panes (columns or rows), focus, moving a tab to the other pane, closing a pane, the
narrow rule (`pane-min-cols = 80`; the sidebar undocks first), tab-set columns, per-pane hit-tests, the keys of
§20.4.3 marked MV1. Approved: that scope and its new frames (`panes-two`, `panes-rows`, `panes-narrow`, `panes-empty`);
the DESIGN §2 sentences are written first and shown with the frames in the approved commit. Tests and risks: §20.6.

### TV1, TV2, MW1, MV2, TV3, MW2, FP, TS-W

Content, protocol and approvals still needed: design/20 §20.6 and §20.6.1. TV2 (protocol 33 on its branch; G5 went to `main` first with 34 on
2026-12-26, so 33 is never released, and the rebased TV2 (`haetty/tv2-r`) joins 34: its only wire change, `Role::View`, is
appended after `Task` and only a TV2 daemon's texts make a window send it; record `history/2026-12-24-tv2.md`) and MW2 (protocol 34 in the plan,
or with TV2's; G5 took 34 on 2026-12-25, so MW2 takes the next free number) need their protected approvals when they start (the IPC role checks, the permission path, `Daemon::input`
for `Resize`). FP: `font-family` defaults to IBM Plex Mono with today's fallback list; kramers has Plex installed, so
every Linux reference frame changes: the before and after frames go to the person first. As built (2026-12-25, branch
`haetty/fp`, [record](history/2026-12-25-fp.md)): IBM Plex Mono first in the primary defaults and IBM Plex Sans KR first
in the fallback list (for Hangul and every other glyph Plex Mono lacks), on Linux and Windows; a written `font-family`
is used as written, still tried first; the person approved re-recording the frames when only the font changes them
(2026-12-25).

### TV4 (later, not started): Linux works the Windows PC's sessions

The person, 2026-12-25: "나중에는 내가 반대로도 할 수 있게" (the reverse of TV1–TV2). After TS-W is merged (waiting item
11: the Windows PC's run of its list) and TV2 is on `main`: a Linux window finds the Windows PC, opens, types in and
answers its sessions under the same allow entries and rights. What is missing, the checks and the order:
[history/2026-12-25-tv4-plan.md](history/2026-12-25-tv4-plan.md). Not started until the person says so.

## RD. The desktops of the person's Linux machines in a tab: RD0 → RD1 → RD2 → RD3 (point 2; the person's text of 2026-12-26)

**Problem** (the person, 2026-12-26): from the Windows PC, the remote desktops of the Linux laptops are too slow, each
machine needs a different program, and each opens a window of its own.

**Goal:** a haetty tab or a pane of a split (MV1) shows the desktop of kramers (Ubuntu 26.04) or pauli (Xubuntu) and
lets the person work on it. Choosing a machine on the Hosts screen opens it; nothing opens on an event.

**Constraints**
- RULES #5: no webview, no wgpu, no general UI framework; the desktop is drawn by haetty's own renderer.
- One executable per platform: nothing to install beside haetty on the viewing side; on the machine shown, at most
  what the chosen way needs and RD0 names.
- No credentials handled (NORTH-STAR, "Conditions that stay"): haetty never asks for, stores or passes a password,
  a key or a token of a remote desktop server; a login is that server's own or the machine's.
- RULES #3: viewing from Linux works too, or a fallback is written down and tested before RD1 is merged.
- Input to another machine's desktop (keyboard, mouse, clipboard) is a **new protected area**: nothing of it is built
  before the person approves its rules (who may send input, from which role and link, how it is seen and stopped).

**RD0. Survey and measurements (documents only; done 2026-12-27 on `haetty/rd0`: [design/28](design/28-remote-desktops.md), waiting items 62–65).** A record in `docs/history/` and a design file in `docs/design/`;
no code, nothing installed or turned on on either machine without the person's word, the measurements read only.
- For each of kramers and pauli: the session type (Wayland or X11, the desktop and its version), the remote desktop
  servers present and on, and why today's remote desktop is slow (codec, resolution, scaling, the path: tailnet
  direct or relayed, bandwidth, CPU on both ends).
- Two candidates, compared on latency (input to screen), bandwidth for a still and a moving desktop, CPU on both
  ends, the executable's size added, Windows and Linux viewing, Wayland and X11, and what each needs on the machine
  shown:
  - (a) a Rust RDP or VNC client in haetty that attaches to a remote desktop server already on the machine (its
    crates checked against RULES #5, the licence list and one executable);
  - (b) the haetty daemon there captures the screen itself (PipeWire's screen cast portal on Wayland, the X server
    on X11) and sends it over the existing tailnet or bridge link (a protocol change).
- One recommendation with its reasons, the size and risks of RD1–RD3, the protocol number it would need, and the
  questions for the person in `waiting-for-person.md`.

**RD1. View only.** The chosen way in a tab and in a pane, opened from the Hosts screen; no input reaches the machine.
**RD2. Keyboard and mouse** (only after the protected-area approval above). **RD3. Clipboard, resizing, several
machines at once.** RD1 starts only after the person approves RD0's result; each stage brings its DESIGN §2 sentences
and new reference frames to the person first.

**Order:** after the PV stages already decided (TV1 … MW2, FP, TS-W), before PW. Whether RD comes earlier is the
person's choice.

## PW. Windows catch-up (last)

After all other stages. Inputs: the branches `checks/windows-2026-11-17` (its record's "For kramers": the fixes
branch table, the merge conflicts and their resolution, "Not fixed here"), `windows/2026-11-17-fixes`,
`windows/2026-11-17-ph-fixes`; the Windows check list in `docs/dev-commands.md`; PW's list in HANDOFF "Next session".

### Added in PQ (2026-11-21)

Superseded by the person on 2026-12-02 (the Windows PC does PW itself: "PW", "The person's text of 2026-12-02"); kept as given. The work of two machines. When the order reaches PW, the kramers session does only W-a below and stops. W-b needs a
text the person gives the Windows PC, so W-a's report lists "what the Windows PC checks" and the person writes it.

W-a (kramers)
- Review `windows/2026-11-17-fixes` and `windows/2026-11-17-ph-fixes` and bring them into main (conflict resolution:
  the "For kramers" table in the `checks/windows-2026-11-17` record; main has changed a lot since, so each commit is
  looked at again). For a commit not taken, write the reason.
- That record's "Not fixed here" items: `layout::list` never returning the staging folder or `current` as a version
  (by type), assertions that depend on the font, the ConPTY files in the instance folder, processes left behind,
  `install-stable.ps1` using install-layout.
- The Windows proxy (protected area, approved): a release build's `haetty.exe` is a GUI-subsystem program, so the
  proxy called by `claude.cmd` comes up without the tab's console. `claude.cmd` calls the console-subsystem
  `haetty-headless.exe claude-proxy` instead (the decision logic shares the one piece of code there is now). If that
  does not work, a small console executable. The AttachConsole way is not taken.
- The lines piled up in HANDOFF's PW list, one by one: make it work on Windows (the shell integration only if there is
  a way that does not change the PowerShell profile), or write "not done on Windows" in the README. The editor
  server's random source, the selection's CLIPBOARD, `haetty.cmd`, the list of reference frames.
- Move to Windows those Unix-only tests that can be moved (priority: permission, daemon, update's case table, ide,
  sessions, mcp).
- In `scripts/e2e/windows/`, write the Windows versions of the Linux e2e scripts made meanwhile (diff, sidebar,
  coordinator, select, sessions, connections, ssh, ide). Build PATH from the test folders only, so the installed real
  claude is never started, and have the script check that itself. They cannot be run here, so marked "written, not
  run".
- At the end, report the list for the Windows PC to check (scripts, order, expected time, what the person looks at by
  hand).

### The person's text of 2026-12-02 (PW on the Windows PC, in one go)

Registered in English by the Windows PC's session, meaning unchanged. Where it differs from "Added in PQ" above, this
text holds.

Order change: PW is done now. The split "kramers does W-a, the Windows PC only checks" goes: the Windows PC's session
merges, fixes and checks, and puts the work into `main`. HANDOFF's order and PW line, PQ here and `dev-commands.md`
("The Windows PC only checks") say so. The rest (PL, P4, P5, P6, P7·P8, P9) is kramers' as before.

The goal: haetty that runs on Windows as it is (`haetty.exe`, a native window, ConPTY, cmd, PowerShell and Git Bash
tabs, the claude installed on Windows) — not haetty used inside WSL, and no WSL needed to use haetty. On this PC WSL was
only the build machine; every check of this stage runs a `haetty.exe` started on Windows. WSL is used only for (1) the
build and (2) the Linux half of the gate before `main`; behaviour in a WSL tab is not checked.

No asking midway. If one session is not enough: W0, then W1 → W9 in order, as far as done into `main`, and HANDOFF's PW
line says where to go on; the next session starts there on "PW 이어서" ("PW, continue"). PQ's common rules apply,
except "no Windows-only work before PW".

Read first: `CLAUDE.md`, HANDOFF (the PW lines), RULES, OPERATING, dev-commands ("Windows-only checks", the Windows
check list), the record of `checks/windows-2026-11-17` ("For kramers", "Not fixed here", D3), the 2026-11-10 handover.
The record starts with this PC's facts: Windows build, display scale, PowerShell 5 and 7, Git Bash, WSL
distributions, the installed stable haetty's version (read its `INSTALLED`; do not run it).

Into `main` (allowed to this PC for this stage only): work in a worktree on `haetty/pw` (the checkout where it is);
before each merge rebase on `origin/main` and pass both the Linux half of the gate (in WSL: Linux build and tests) and
the Windows half (on this PC: build, clippy, native tests); the Linux half only shows that Linux is not broken.
`tools/check-range.sh origin/main..HEAD` 0 failing. If the Linux half cannot run in WSL (display, tools), do not merge:
push `windows/2026-12-02-pw` and report. PL is in progress on kramers (`haetty/pl`, not pushed): do not touch it;
conflicts are kramers' to rebase. To keep them few, HANDOFF and CHANGELOG get only PW's line and the Windows lines; no
version bump (kramers makes the next candidate). One fix per commit; the body has the reproduction, the result after,
"Checked:" (what ran where, Linux and Windows each) and what is unverified; no per-file list.

Approved in advance:
- Protected area "the proxy path and what haetty injects": the fix that lets the proxy use the tab's console on
  Windows (W4) and Windows argument quoting. Not changed: the content of the injected observing settings, the hook
  output rules, the role checks, the permission-prompt path. Separate commits, "protected area, approved".
- Reference frames: Windows versions of looks kramers already approved. The Linux frames and DESIGN §2 do not change;
  what looks different only on Windows is recorded with a difference image, not fixed.
- Common code: the items of W3 and the least needed to fix a Windows defect; such a commit needs the Linux half of the
  gate.
- No new dependency; more features of the `windows-sys` already used are fine (size before and after).

W0. Build on Windows without WSL (first): a way to build `haetty.exe` and `haetty-headless.exe` from PowerShell without
WSL: rustup (`x86_64-pc-windows-gnu`), MinGW-w64 (MSYS2 or WinLibs), Zig 0.15.2. Find the tools, versions, PATH and
install commands, build once end to end and run the tests with that build. Install under the user's folder only (no
system PATH or registry change); record what went where; if a tool needs administrator rights, do not install it, write
the command in the report. `tools\build.ps1` (build) and `tools\gate.ps1` (the Windows gate: build, clippy, native
tests, sizes, DLL list), the same checks as the Windows part of `scripts/gate.sh`. Compare an exe cross-built in WSL
with the native one by the tests, sizes and DLL lists; explain differences. `dev-commands.md` gets "Building on Windows
(without WSL)". If it does not work within 1.5 hours (tools), record the research, build in WSL as before and go on
with W1; checks run the exe on Windows either way.

W1. Catch up: `git fetch`, the newest `origin/main` (hash in the record). Leftovers (local changes, old night-run
output, `C:\Users\Public\haetty-*`, old worktrees) are listed, not removed. The Windows build (release and dist): both
executables' sizes, imported DLLs (system only), `--version`. All native unit and integration tests,
`windows-smoke.ps1`, `daemon-crash.ps1`, test-guard's self-test, `test-install-stable.ps1`, `test-dev-run.ps1`,
`test-heavy.ps1`. Each failure reproduced and its cause written (they lead into W2–W5).

W2. Bring in `windows/2026-11-17-fixes` (11 commits) and `windows/2026-11-17-ph-fixes` (4) one commit at a time onto
today's `main`; since `main` changed a lot, ask for each: still needed? the same problem in another shape? Conflicts as
the record's "For kramers" table says (`claude-panel.ccrf` and `workers.ccrf`: the deletion; the stale `settings.ccrf`
removed). A commit not taken gets its reason. Above all: the panel's install failing with "access denied", the prune
after a rollback removing `current`, test builds not reading the test CA.

W3. That record's "Not fixed here": `layout::list` never returns the staging folder (`.`…) or the link `current` as a
version; make what `Updater::rollback_target` and `prune` rely on a type (one that holds version folders only); a test
reproducing the old mistake (`current` removed) fails before and passes after. `minimum_contrast_leaves_haettys_own_
cells_alone`: assert "the ⚙ cell is greys only" (no font-dependent pixel count). `haetty-pty` writing ConPTY into the
real `%LOCALAPPDATA%\haetty\conpty` for every instance: dev and test instances use their own folder; the test isolation
refuses that path too. The `wait` integration test leaving `ping` and `OpenConsole.exe`; `install-stable.ps1` not using
`haetty install-layout`. Small items (`haetty-headless --version`, the stdout panic in PowerShell, localhost's 2 s)
only those done within an hour.

W4. The proxy on Windows (protected area, approved). Cause (D3): a release `haetty.exe` is a GUI-subsystem program, so
the proxy `claude.cmd` calls starts without the tab's console: no settings injected, the real claude in a console
window of its own. Way: `claude.cmd` calls a console-subsystem executable; first try a `claude-proxy` subcommand of the
already shipped `haetty-headless.exe`; if size or dependencies forbid it, a small console executable. Not the
AttachConsole way (standard handles and Ctrl+C uncertain). Both share today's decision code (no copy). Also `haetty.cmd`
in the proxy folder (P2b: `haetty` in a tab is the running build). Installed as a single executable without
`haetty-headless.exe` beside it: no proxy folder, one line in the sidebar. The restore line (PK): `claude <saved
arguments> --resume ID` quoted by cmd's and by PowerShell's rules (spaces, quotes, Hangul, `%` and `^`), chosen by the
tab's shell. Checks in cmd, PowerShell 5.1, pwsh 7 and Git Bash: injection, arguments and exit code, `-p`, no
recursion, `claude-integration = false`, Ctrl+C, a Hangul argument — as `scripts/e2e/windows/proxy-tab.ps1`, which
never starts the installed claude: PATH from the test folders only, and it checks itself that no claude of the
person's is on PATH, else stops. Checked with a release build (a debug build is a console program and hides it).

W5. PW's list in HANDOFF, line by line: make it work on Windows and check it, or write "not done on Windows" in the
README with the reason; a result table per line. PM/P3b: the diff overlay, `diff.sh`'s Windows version. P2b: `task
new`, `workers`, `wait worker`, a click on a detached worker, `coordinator.sh`'s Windows version; decide what the
`(deleted)` path means where Windows locks a running executable. PI: shell integration; PowerShell only if there is a
way that leaves the person's profile alone (research `-NoExit -Command` fixing PATH and its side effects; cmd's AutoRun
is not used); otherwise "not done on Windows" and the sidebar's hint says the right thing on Windows. Check the existing
integration in Git Bash and MSYS zsh/bash. The sidebar's keyboard (Ctrl+Shift+E) and the `›` mark, the full-path match
with Windows paths. P3c: the editor server: the token's random source is `/dev/urandom`: use the OS random of
`windows-sys`; the lock file's place and permissions (Windows' 0600: readable by the user only), 127.0.0.1 only; move
`tests/ide.rs` to Windows. PX: selection and copy: CLIPBOARD works? what `copy-on-select = true` does on Windows (no
PRIMARY: like clipboard, or nothing; README); the middle click; `select.sh`'s Windows version. PD: the side-by-side diff
in the chat: the replay test on Windows; Claude Code's edit blocks through ConPTY the same as on Linux? (if not, the
match fails: measure with the fake claude); `inline-diff.sh`'s Windows version. PK: `test-guard.ps1`'s run folder
removal and "no real claude" check (the same meaning as the `.sh`). PT: `haetty send`, `ask`, `handoff`, a tab to a new
window (`HAETTY_ATTACH`, a second GUI process), `handoff --to new-window`; send/ask quoting in cmd and PowerShell; move
`tests/messages.rs`. And every remaining line of `dev-commands.md`'s Windows check list (`70f97a4`'s full frame,
`update.ps1`, `proxy.ps1`, the reference frames, the system proxy of Windows' settings not used, …).

W6. Unix-only tests to Windows, in this order: permission, daemon (with the health line; a test-only interval knob on
both platforms), update's case table, ide, messages, shell (the parts that apply), rows, orchestrator. What cannot
move: a table with reasons. Moved tests pass on this PC.

W7. GUI e2e: what needs focus and input (tabs, orchestrator, settings, update, diff, sidebar, coordinator, select,
inline-diff, messages, ide — the Windows versions) keeps the scripts' guard (120 s without input before, stop on any
other input). If the person is using the PC, do not wait: NOT-RUN (foreground). `tools\windows-catchup.ps1` runs
today's scripts in order (a summary table at the end; PASS/FAIL/NOT-RUN per item; the logs of failures; the result in
`C:\Users\Public\haetty-catchup\latest.txt`); one run from a PowerShell window when the person is away. If the desk is
empty before the session ends (120 s without input) the session runs it once, else a dry run. The 2026-11-10 night run
stopping at its first focus check: DIAG lines in `lib.ps1` (the foreground window before, why SetForegroundWindow
failed, screen lock and display off), reproduced interactively and from Task Scheduler; a script cause is fixed there, a
cause in `haetty.exe`'s window activation under `#[cfg(windows)]`. A 10-minute soak on both engines (tasks really made
and removed, task failures 0).

W8. Windows reference frames: a Windows version of every scene of today's Linux frames (`HAETTY_UPDATE_REFERENCE=1`,
`HAETTY_REFERENCE_DIR`; a rerun all identical). Difference images against the old frames show "no difference beyond the
approved changes"; an unexplained difference is recorded, not updated. If the new icon is in `main` (PL's icon
commit): dumps of the exe resource, the window's small and large icons and the taskbar at 16, 24, 32 px; otherwise
skipped.

W9. Installing and releasing on Windows: in an isolated prefix: two versions with `install-stable.ps1`, the junction
switch, rollback, the Start menu shortcut (isolated only); the real `%LOCALAPPDATA%\Programs\haetty` and Start menu
untouched (mtimes before and after). The panel's update: a local fake release server and the test CA: the download
through Schannel, signature and hash checks, the install (form a: the junction; form b: replacing the running exe and
removing `haetty.exe.old`), Restart now and the tabs back, Roll back, the automatic recovery from a version that dies
within 20 s; `update.ps1` to the end. The published release's Windows zip (`releases/latest`): download (read only),
unpack, run and `--version` in an isolated folder, the signature check; of `gh release` only `view` and `list`.
CHANGELOG's unreleased section gets the Windows lines item by item: verified / unverified / known problems; the 0.4.x
sections' "Windows: unverified" stay (facts of their time).

End: `docs/history/2026-12-02-pw.md` (summary table: item / result / one line of evidence; sizes before and after;
choices and alternatives; unverified); this PC's check record in `docs/checks/`; the confirmed lines leave
`dev-commands.md`'s Windows check list; HANDOFF's PW line moves to Done, with an empty new list "PW2" for the Windows
lines later stages add; NORTH-STAR's status line for "Windows and Linux both". The old branches
`windows/2026-11-17-fixes`, `windows/2026-11-17-ph-fixes`, `checks/windows-*` stay; deleting them is a proposal in
the report. The report (short): what was done and the evidence, the commits in `main` and not, the per-line table of
PW's list, what is "not done on Windows" and why, what is unverified, what kramers must know (common code changed, files
that will conflict in the rebase), what the person does (one command for when they are away, a 10-minute list of
checks only a person can do, the command that installs the stable version on this PC).

Keep: no command to and no write into this PC's stable haetty, its daemon, its install folder or config (installing,
replacing, applying updates are the person's); dev and test processes only, by PID or their own pipe (never `taskkill
/IM haetty.exe` or `Stop-Process -Name haetty`). Tests and scripts never start the installed claude (fake claude and
isolated HOME only; on 2026-11-17 a test script started the real Claude Code six times). Tests only under
`HAETTY_TEST_TMP` and isolated profile folders; the real `%APPDATA%`, `%LOCALAPPDATA%`, Start menu, taskbar pins and
existing scheduled tasks are not changed (a diagnostic task made is removed and recorded); folders a test made are
removed by it. No keys into the window the person uses; any input detected stops a GUI test at once. Credentials, the
release signing key and gh auth are neither read nor changed; no GitHub release created, uploaded or deleted; no tag.
Hooks and the status line observe only; haetty never answers Claude Code's permission questions; no typed text,
prompts or file contents in logs. No comments in new code (except external-spec behaviour, SAFETY, public items' doc
comments, script usage headers); a mistake made twice is blocked by a check, but a tool bigger than the work is a
proposal. At most two heavy jobs at a time, WSL and Windows together (`tools/heavy.ps1`); long runs not in Claude Code's
background shell but in a window of their own, their result read from a file. PowerShell 5 reads UTF-8 without BOM as
ANSI: run scripts with pwsh or give them a BOM. Commits with the person's git identity (Kim Donghwan), no AI mark or
Co-authored-by; past history not rewritten; no line added to known-gate-failures (propose if needed).

Stop when: the Windows build itself fails (record the error and stop); in W4 both console-executable ways are
impossible in principle; a protected-area or protocol change beyond the scope above is needed (only that item becomes a
proposal and the rest goes on; more than three such items: stop); merging into `main` meets conflicts with PL's large
changes that cannot be solved within an hour (push `windows/2026-12-02-pw` and report).

### The person's text of 2026-12-02, after the merge ("PW 이어서", the session of `windows/2026-12-03-pw2`)

Registered in English by the Windows PC's session, meaning unchanged.

PW, continue. Take `origin/main` and work on the new branch `windows/2026-12-03-pw2` (nothing is pushed to `main`).
The work is "For the Windows PC" of `docs/history/2026-12-02-pw-merge.md` and HANDOFF's PW list as they stand, from
the top. W9's test server by that record's proposal (native-tls). The rules are the same as last time.

Changed in the session, by the person's answer to a question: the test server is rustls on Windows too, in test
builds only. The proposal did not work as written (the test key is EC, native-tls imports RSA keys only there), and
a Schannel server keeps its private key in the real profile's key store, which the test rule forbids
(`docs/history/2026-12-02-pw2.md`, "W9").
