# haetty design: milestones, external integration and the observe-only interface, the orchestrator (sections 5, 6, 8)

> Part of the design. Index: [`../DESIGN.md`](../DESIGN.md) (section
> numbers are the same there). Text below is moved verbatim from the former `docs/DESIGN.md`.

## 5. Milestones

1. GUI, one window one session (`docs/history/2026-11-04-05-milestone-1.md`), with this document's theme,
   padding and decoration rules.
2. Daemon split, IPC, tabs, saved/restored tab sets, `install-desktop`.
3. Claude Code adapter: hook/status-line subcommands, status panel, diff
   pane, attention states.
4. Orchestrator: tasks, worker tabs, worktrees, worker reports.

## 6. External integration (very long term): an outside tool

(The Rakazo milestone was taken out of the roadmap by the person, 2026-12-19; the text below says "an outside tool" where it
named it, and no step of it is planned for a named tool.)

The outside tool stays unmodified (no fork). Integration goes through surfaces it
already has:
1. CLI with stable JSON output (`<bin> status --json`, `<bin> run --task ... --json`),
   callable by the tool's bots over SSH.
2. An MCP adapter (separate feature or binary, not in the main executable)
   speaking to the daemon socket, registered in the tool as an HTTPS MCP server
   reachable only over Tailscale, token-protected, read-only by default.
3. Optional push of events into the tool's chats through its client API, only once
   that API is stable.

Constraints on current work: the daemon API is a typed, versioned
command/event schema shared by GUI, CLI and MCP; sessions, workers and tasks
have durable ids; orchestrator events go to an append-only log readable from a
cursor. Remote parties never approve Claude Code permission prompts; approvals
stay with a human.

### 6.1 Observe-only interface (first step, 2026-11-07; no network)

The local base the later adapters (CLI over SSH, MCP) stand on. Written with
the code (stage V3); the role table change is a protected-area change,
approved for this scope.

- **Consent per session, off by default.** A session is observable only
  after the person allowed it: palette "Observing: allow or stop for this
  tab", or `observe-new-tabs = true` for new tabs. The flag lives in the
  daemon (`SessionInfo.observable`, `SetObservable`, Control only), so it
  survives detach and reattach; tab sets do not store it (a restored tab
  is a new session and asks again).
- **Display.** One dim glyph `◦` after the tab number (`ui::tab_bar`), in
  the dim grey on every tab, active or not — never an accent colour
  (§2.2); no hint stays on screen. With nothing observable the screen is
  unchanged (the reference frames do not move).
- **What an observer sees.**
  - `GetScreen` (`haetty screen [--json] SESSION`): the visible screen
    text and the state — title, folder, program, size, cursor, and for
    Claude Code tabs the attention mark, busy, turns, name, model and the
    report's STATUS. Denied for a session that is not observable. The text
    travels as `Secret` (never logged).
  - `ReadEvents { cursor, follow }` (`haetty events [--follow] [--json]
    [--since CURSOR]`): `events.log` lines after the cursor, only events of
    a session written while it was observable. The daemon keeps per session
    the `seq` ranges of consent (from the "observe on" line to the "observe
    off" line). Nothing from before consent, after it was withdrawn, or from
    an earlier daemon run (those ranges are not kept across a restart; the
    sequence and the cursor continue). Daemon-wide lines (start, stop,
    friction) are never shown. With `follow` each new visible event is sent
    as it is written. The log holds derived fields only (§3.8): no typed
    text, prompts, tool input or screen contents.
- **Roles.** `ReadEvents` and `GetScreen` are Observe's alone (Control and
  Report are denied); `SetObservable` is Control's; every input or session
  message from Observe stays denied (§3.7, unchanged), and the permission
  rule for Program input is untouched.
- **Client type.** `haetty_proto::ObserverClient` is the observe-only
  client of §3.7's rule for remote adapters: it says `Hello` as Observe and
  can only build `ReadEvents`, `GetScreen`, `ListSessions` and (stage P5,
  protected area, approved) `GetClaude`. It has no
  method taking a `ClientMsg`, no session handle and no input. A unit test
  checks its source for exactly those message names. Its session list
  (protected area, approved 2026-12-03 before P6) reduces a session whose
  observing is off to its `id` and `observable: false`, the other fields
  empty; `observable_sessions` leaves such sessions out. The daemon itself
  still answers `ListSessions` with every session to every role: haetty's
  local commands (`status`, `workers`, `wait worker`, `agents`, `sessions`)
  read the whole list through the full client as Observe. Whether the
  daemon should apply the rule (with P7, where a remote client's role is the
  boundary) is the person's decision in P7's design.
  `haetty events` / `haetty screen` use it. The older `haetty status
  --screen` (local scripts and tests) still reads any session through the
  full client's Observe `Attach`; adapters must not use it.
- Protocol version 8. Tests: `crates/haetty-gui/tests/observe.rs` (real
  daemon and CLI).
- **`haetty mcp` (stage P5).** The first adapter: an MCP server on standard
  input and output, read-only tools over `ObserverClient` alone (a unit test
  checks its source names no other client, role or message). A session that
  is not observable is in no answer and its id is answered like an unknown
  one (from `observable_sessions`; mcp has no filter of its own). Tests: `crates/haetty-gui/tests/mcp.rs`. How tools attach:
  [CONNECT.md](../CONNECT.md).

## 8. Orchestrator (milestone 4, first step)

(Numbered 8 as asked when it was commissioned; 7 is unused.) Written
2026-11-06 before the code (stage S3). Scope: one task → one worker; no
automatic decomposition, no automatic merging, no MCP / outside tool (§6).

### 8.1 Task and worker

- A task: id (`t1`, `t2`, … per instance), title, description (one line
  in the first step), repository (the git top level), base branch. Created
  in the palette ("New task": title, description, then repository and base,
  prefilled from the active tab's folder and its current branch).
- haetty makes the worktree with git commands only (`gitview.rs`'s
  time-limited runner): `git worktree add -b task/<id>-<slug> <path>
  <base>`, path `<repository's parent>/<repository>-tasks/<id>-<slug>` —
  beside the repository, never inside it, so the repository's content and
  ignore files are not touched. Refused when the branch or the path exists,
  the base is not a commit, or the folder is not a repository.
- The worker is Claude Code in a new tab in that worktree. Program: config
  `worker-command` (default `claude`); arguments: none of haetty's beyond
  the task prompt — no permission flags, so the permission mode is what
  the person's own Claude Code settings say (bypass included or not).
- The task text reaches Claude Code as its positional prompt argument
  (`claude "<prompt>"`), not as typed input: Claude Code itself submits it
  after its own start-up dialogs (folder trust, the one-time bypass
  acceptance), which only the person answers. Hooks from settings can run
  before the trust dialog is answered (Claude Code permissions docs, "What
  runs before you trust a folder"), so a hook report is not a sign that
  input would be safe. The prompt is not stored as the tab's arguments: tab
  sets, the closed list and re-attach strip it, so restoring a worker
  resumes its conversation without submitting the task again.
- The prompt asks for ccx's worker report at the end of the final message
  (`agents/worker-*.md`): `STATUS: verified | blocked | needs_review`,
  `ARTIFACT:`, `EVIDENCE:` (each check actually run), `BLOCKERS:`,
  `NEXT_ACTION:`.
- Tasks are files `tasks/<id>.task` in the state directory (key = value,
  escaped); the worker tab is the tab whose folder is the task's worktree.
- Cleanup only on the person's command (palette "Remove a task's
  worktree"): `git worktree remove <path>` without `--force` (a worktree
  with changes or untracked files is refused, with git's reason), then the
  task file goes; the branch stays (its commits are the result). Never
  `git branch -D`.

### 8.2 Worker reports and states

- Source: the Stop hook's `last_assistant_message` (Claude Code hooks
  docs: the transcript "may not yet include the current turn's most recent
  messages when a hook fires"), parsed in the daemon (`haetty-cc`, not in
  the hook process: `report.rs`'s rules are unchanged). Fallback when that
  field is missing: the transcript (`transcript_path` only if it is a
  `.jsonl` file in a `projects` folder; its last 256 KiB), the last
  main-chain (`isSidechain` false) assistant text whose timestamp is not
  before the turn's UserPromptSubmit. The report is cleared at
  UserPromptSubmit, so it always belongs to the latest turn.
- Grammar (ccx's `hook.sh`): `STATUS` on its own line, markdown marks
  (`#`, `*`, `>`, `-`, spaces) allowed around the key, value one of
  `verified`, `blocked`, `needs_review` (any case); the last such line
  counts. The other four keys take the rest of their line and the lines up
  to the next key, at most 2 000 characters each.
- States, never guessed:
  - running — the worker is between UserPromptSubmit and Stop (`busy`);
  - verified — STATUS verified with an EVIDENCE that is not empty or
    "none" (verified without evidence is needs review: it cannot be
    checked);
  - blocked, needs review — as reported;
  - no report — anything else: no turn finished yet, a final message
    without a valid STATUS, the program exited without one;
  - background (stage P2b) — no report, and the turn's Stop listed
    background work in flight (`background_tasks`: shells, agents,
    monitors; Claude Code 2.1.327's hook schema), so Claude Code wakes
    the worker again; protocol 16 carries the count (`background`).
- Report texts are carried as `Secret` (never in logs, debug output or
  the event log); the event log gets the state only.
- Wire: `ClaudeInfo` and `SessionInfo` get `turns` (Stops seen), `report`
  and (`SessionInfo`) `busy`; protocol version 7.

### 8.3 Display

- Worker tab name: a state glyph and the task title (an own name replaces
  the title, not the glyph): `…` running, `✓` verified, `✗` blocked, `◇`
  needs review, `–` no report. Grey like the rest of the name: the existing
  attention marks (amber "turn finished", red `?` question) already call
  the person; a second colour channel would compete with them (§2.2).
  `◌` background (P2b), the sidebar's mark of background agents.
- Status panel: a WORKERS section — one line per task (glyph, id, title,
  state) and, for the active worker, its BLOCKERS / NEXT_ACTION first
  lines.
- `haetty status --json`: `workers`, one object per task (id, title,
  repository, base, branch, worktree, session, state and the report's five
  fields).

- Tokens (`token-status`, off by default; stage G1b): with it on, the status panel's first line is the active tab's
  tokens, and each worker's entry in WORKERS has its own (`crates/haetty-gui/src/tokens.rs`). The totals come from the
  session's Claude Code transcript, read by a background thread every 2 seconds, only what was appended. Nothing is
  shown until a transcript has been read. With the setting off the panel is as before (the reference frames do not
  change), and no thread runs.

### 8.4 Safety boundary (protected area, approved for this scope)

- Everything the orchestrator sends to a worker is `Origin::Program`;
  the function that sends (`haetty_cc::orch::send`) has no origin
  parameter, and the daemon refuses Program input while the session waits
  for a permission answer (§3.7, unchanged).
- The orchestrator sends only when the worker is ready: at least one turn
  finished (`turns` > 0: past every start-up dialog), not busy (no tool
  call can be asking), no question waiting. Otherwise it holds and says
  why. It sends a message as one paste plus one Enter, never key by key.
- The orchestrator never answers permission prompts or dialogs, never
  edits Claude Code's settings or trust records, and adds no permission
  flags; bypass follows the person's settings.
- A cargo integration test (`tests/orchestrator.rs`, real daemon, a fake
  `claude` recording every byte it reads) checks: before any turn → held,
  0 bytes; a permission question → held and a raw Program paste refused, 0
  bytes; after the answer and a Stop → delivered; busy → held; and that
  the orchestrator source contains no `Origin::Human`.

### 8.5 Coordinator commands (stage P2b, 2026-11-19)

From PM's real use (`docs/history/2026-11-19-pm.md`, M2: a task took the person ~14 key actions; the coordinator
polled `status --json`). Commands for a coordinating Claude Code session, in `crates/haetty-gui/src/coord.rs`:

- `haetty task new`: the same task as the palette's (`tasks::create`, the same briefing and prompt; `--brief FILE`
  is the description), and its worker session created by a short Control connection with the GUI's spec (theme,
  scrollback, engine, integration, saving mode from the config). The session is **detached**: §2's "events never
  change the layout" holds, the person opens it — a click on its Workers line (the sidebar re-reads the task
  records and the detached task sessions every 3 s while it shows Workers) or "Attach detached sessions". Nothing is
  made when no daemon runs. The worker's environment is the command's without Claude Code's child markers and without
  the coordinator tab's proxy variables and folder. No input is sent; the folder-trust and other start-up questions
  stay the person's (§8.1, §8.4 unchanged).
- `haetty workers [--json]`: per task the state as one word, the report's spelling (`needs_review`, `no_report`,
  `background`), and `asks` while the worker's attention is Ask; `status --json` keeps its display words.
- `haetty wait worker ID|any [--until STATES]`: an observe-only connection, once a second; the first look is the
  baseline (a task made later starts its own). Exit 0, 124, 1 (unknown task, no daemon).
- `observe-workers` (default off): worker tabs start observable, from the palette or `task new`.
- Protected, approved 2026-11-19 (P13, P2): the hooks' executable is the file now at the daemon's path when it was
  replaced in place (`product::live_path`), and a session gets no integration when it is gone; the proxy folder also
  holds `haetty` (Unix; Windows in PW).

### 8.6 Messages between sessions (stage PT, 2026-11-30)

Protected area, approved (the person's text of 2026-11-21, STAGES "PT"): a queued message through which haetty
delivers text to a session, within §8.4.

- **The queue is the daemon's** (`haetty-daemon/src/messages.rs`, protocol 22): `SendMessage`, `CancelMessage`,
  `SetReceive` (Control only), `GetMessages` (read-only, on `GetClaude`'s line: Control always, Observe only for an
  observable session). Texts stay in the daemon's memory; the event log gets `message_sent`, `message_queued`,
  `message_delivered`, `message_answered`, `message_cancelled`, `message_refused` and `messages_receive` with ids, sessions and
  sizes only.
- **Only tabs with Claude Code take a new message** (stage AM1, design/32): any other tab refuses it before it is
  stored, unless it answers the tab's open ask. A worker that is held takes it.
- **Delivery** (`Daemon::deliver`, rule `haetty_cc::msg::deliverable`): one program paste (a header naming the sender
  and how to answer, the text, control characters dropped, and a closing line: design/32 §32.6) and one Enter, only when §8.4's `ready` holds (a turn
  finished, not busy, no permission question open or answered within the turn) and the daemon's own input hold is
  open; one message per turn (the next waits until the turn the previous one started has begun); and not while the
  person has typed at the idle prompt since their last prompt (their unsent line is not mixed with a message; a
  session's message to itself excepted). It is tried after every hook and status line, on send and on receive-again.
  No path answers a permission question: the daemon never writes while `asking`, whatever a client saw.
- **Asks**: `haetty ask` is a message with `ask` set; the next message sent to the asking session answers it (stored,
  not pasted) and the command prints it. The receiver is `--to`, else `HAETTY_COORDINATOR` (set in a worker made by
  `haetty task new` or `haetty handoff`: the session that made it), else the person alone (the sidebar's asks line).
  The ask is withdrawn when its command ends (time limit: exit 124) or its connection goes.
- **"Stop messages to this tab"** (palette): the queue emptied and further messages refused in one step;
  "Receive messages in this tab" undoes it. Default: receive.
- **Between machines** (stage R8, protocol 30): `haetty send HOST:TAB` and `haetty ask` through the window's link, judged by the receiving daemon (pair policy, 30 an hour, 16 KiB, depth 3, stop flag, bypass) and delivered by the same rule as above; design/16 §16.2, [history/2026-12-16-r8.md](../history/2026-12-16-r8.md).
- **`haetty handoff`**: without `--summary`, a message to the session itself (delivered when its turn ends) asks it to
  write the summary (done, left, files, end condition) to `<state>/handoffs/<session>-<ms>.md` and run `haetty
  handoff --summary FILE`. With it: a task record without a worktree (`session=`, `parent=`), the summary kept as
  `<state>/handoffs/<task>.md`, and a new detached session (`worker-command`, `--model`) whose first prompt is the
  summary and §8.2's report; `--to worktree` makes a normal task instead; `--to new-window` also opens a window for
  it. The original waits for its report with `haetty wait worker ID`; the sidebar marks a task whose parent is the
  tab with `↳`.
- **Windows**: "Move tab to new window" detaches the tab and starts this executable with `HAETTY_ATTACH=<session>`: a
  window that attaches only that session and never rotates or writes the tab sets (the first window keeps them). Two
  windows of one daemon share its sessions; "Attach detached sessions" brings a tab into an existing window.
- Not in `haetty mcp` (P5): what external tools may send is the person's decision in P8.
- Tests: `tests/messages.rs` (a real daemon, fake `claude`s recording every byte: 0 bytes before a turn and during a
  question, one whole paste and Enter after, one per turn, cancel, the person's typing, Stop messages, Observe cannot
  send, an ask answered without a paste, withdrawn when its client goes; no `Origin::Human` in the message code);
  `scripts/e2e/messages.sh` (35 checks under Xvfb).
