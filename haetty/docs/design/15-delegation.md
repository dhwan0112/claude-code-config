# 15. Scope of integration: what other tools may send (P8, design only)

Stage P8 (with P7, one session, 2026-12-05; docs/STAGES.md, P8 and "Added in PQ"). No code was changed. Point 4 (other
tools) moves; Rakazo, named here before, was taken out by the person on 2026-12-19: where this file says Rakazo it means an outside tool. The roles and the input hold are protected areas: the person decides (§15.6).

## 15.1 Where it stands

- Other tools reach haetty through `haetty mcp` (P5: stdio, seven read-only tools over `ObserverClient`) and the
  read-only commands (`events`, `screen`, `wait`; CONNECT.md). They see only sessions the person made observable
  (§6.1). Nothing they can call sends input, makes a session or a task, or sends a message.
- Rakazo's route (P5's research, github.com/elie222/rakazo v0.13.0): Rakazo is an MCP client in its server stack on
  pauli; stdio servers are off by default (`MCP_STDIO_ENABLED`, an exact allowlist, admins only) and its own docs say to
  reach another machine by allowlisting `ssh`. So the route is an `authorized_keys` line on kramers with a forced
  command (`command="…/haetty mcp",restrict`) for the key in Rakazo's container. The key can run that command and
  nothing else; whatever `haetty mcp` offers is exactly what a Rakazo bot can do here.
- Inside haetty there already is a path that sends text to a session safely: the message queue (§8.6, PT). A message is
  one program paste and one Enter, delivered only when the session is ready (a turn finished, not busy, no question
  open or answered within the turn), one per turn, never while the person has typed at the idle prompt, with a header
  naming the sender; control characters are dropped; the daemon never writes while a permission question is open,
  whatever a client saw. Today only a Control client may send one.
- A Claude Code session's permission mode is known to the daemon: hook payloads carry `permission_mode` (seen as
  `auto` in every hook of the recorded runs `haetty-cc/tests/data/h0-run1.jsonl`), and the launch arguments are kept
  since PK (`haetty_cc::launch::bypasses` recognises `--dangerously-skip-permissions` and `--permission-mode
  bypassPermissions`).

## 15.2 The options

**(a) Observe only (now).** `haetty mcp` stays read-only.

**(b) A delegate role.** The person switches delegation on for one session (palette "Delegation: allow for this tab",
off by default, not saved: a restored tab is a new session and asks again, like observing). A tool started as `haetty
mcp --delegate NAME` (the forced command decides it, not the tool) gets one more tool, `send_text { session, text }`,
which is a message of §8.6 with the sender `NAME (delegate)`:
- scope: text only — one paste and one Enter, delivered when the session is ready; no keys (no Esc, no Ctrl+C, no
  arrows), no answer to a permission question or a dialog (the daemon's hold refuses `Program` input then, and the queue
  does not deliver while a question is open), no new session or tab, no close, no observing change, no messages to
  sessions not delegated (an unknown id and a non-delegated one get the same answer);
- base option (STAGES): once switched on, no per-message approval inside the scope;
- limits: 4 KiB per text, one delivery per turn (as now), at most 8 waiting texts per session;
- mark: a dim glyph after the tab number while delegated (beside `◦`), and the sidebar's lead line `delegated:
  NAME` (DESIGN §2 change: the person approves the look);
- record: the event log's existing message lines with the sender's name and sizes (never the text, §3.8), plus
  `delegate_on`, `delegate_off`;
- cut off at once: "Delegation: stop for this tab" (palette, and a click on the sidebar line) empties that sender's
  waiting texts and refuses further ones in the same step; closing the tab or the daemon ending ends it too.
- Protected parts: a delegate connection type (like `ObserverClient`: it can build only the observe queries and
  `SendMessage` to a delegated session; a unit test checks its source), the daemon's role check for it, the flag
  `SessionInfo.delegated` (set by Control only). Origin of everything it sends: `Program`.

**(c) Making tasks only.** `haetty mcp --tasks` (forced command again) adds `task_new { repo, brief, model? }`: the same
task as `haetty task new` (a worktree, a detached worker whose first prompt is the brief and §8.2's report) and
`task_list`/`wait` are already readable. Nothing is sent to an existing session. Limits: only repositories the person
listed (`mcp-task-repos = path, path`); at most 3 open tasks made from outside; a brief of at most 16 KiB; the task
record says `by=NAME`. A worker made from outside **starts held**: its session exists and the sidebar's Workers line
shows it, but claude is started only when the person opens the tab (one click), unless the person set
`mcp-task-start = at-once`.

## 15.3 What a Rakazo bot could really do

The bot sits in a chat on pauli; the person (or anyone the chat lets talk to the bot) writes to it.

| Situation | (a) observe only | (b) delegate | (c) tasks only |
|---|---|---|---|
| "How are my jobs?" | lists workers and their states, reads the screen of observable tabs, answers in the chat | the same | the same |
| "Tell me when worker 3 is done" | `wait` until it ends, then a chat message | the same | the same |
| "Tab 2: also run clippy before you finish" (person on the phone) | cannot | queued, pasted into tab 2 when its turn ends, if tab 2 is delegated | cannot; can start a new task with that brief |
| "Fix issue #12 in claude-code-config" | cannot | only by texting a delegated session that then does it | `task_new` in a listed repo; the worker waits until the person opens it (held), then works in its own worktree and reports |
| Claude asks "Allow `rm -rf build`?" | sees the question (attention mark, screen) | cannot answer it (refused while asking; nothing is delivered) | cannot answer it |
| Stop a runaway session | cannot | cannot (no Esc or Ctrl+C) | cannot |
| Read a secret printed in an observable tab | **yes** (it goes to Rakazo's server and its model provider) | yes | yes |

## 15.4 Risks

- **All options: what the bot reads leaves the machine.** Screen text, run logs and worker states of observable tabs
  go to Rakazo's server, its database and the model provider it uses. The per-tab observing switch is the only control;
  it is the same for all three options.
- **(b): text into a session that does not ask before acting is a command line for whoever steers the bot.** In a
  session with bypass permissions (or an auto mode that approves by itself) the delegated text makes claude run what it
  says — anyone who can write to the bot, any text the bot read and followed (a prompt hidden in a web page, an issue,
  a screen it observed), or whoever controls pauli's Rakazo server can then run commands on kramers with the person's
  rights. In a session that asks, every tool call still waits for the person, and (b) is about as risky as the person
  pasting the bot's text. Mitigation: delegation is refused for a session whose launch arguments or last hook
  `permission_mode` say `bypassPermissions` (and, decision 9, `auto`), and switched off when a later hook shows such a
  mode; the sidebar line says why.
- **(b): mixed input.** The queue already keeps a delegated text out of a line the person is typing and away from a
  turn in progress; a text can still arrive between two of the person's prompts and change what claude does next. The
  header (`[haetty: message 7 from rakazo (delegate)]`) makes it visible in the conversation.
- **(c): the same command-line risk, one step removed.** The brief becomes a worker's prompt; a worker in a bypass
  setup would act on it. Held start makes the person's click the approval point; without it (`at-once`) the risk is
  (b)'s. Also disk and quota: worktrees and Claude Code turns the person did not start — the 3-task limit bounds it.
- **(c): repositories.** A brief can name any path; the listed repositories, checked by the daemon's task code (not the
  tool), keep it inside them.
- **All: the key.** The forced command is the boundary; a key without it would be a full login (P7's `haetty bridge`
  would then give Control). CONNECT.md's line must keep `restrict` and the command.

## 15.5 Implementation stages (after the decision)

| Stage | For | Content | Tests |
|---|---|---|---|
| D1 | (c) | `haetty mcp --tasks`: `task_new`, `mcp-task-repos`, the 3-task limit, `by=`, held start (a session state the sidebar shows; one click starts claude), `mcp-task-start` | `tests/mcp.rs`: no tool without the flag, a repo not listed refused, the fourth task refused, the held worker runs no claude (a fake `claude` records no start) until a Control `Attach`+start; e2e: the Workers line and the click |
| D2 | (b) | the delegate connection type, `SessionInfo.delegated`, palette and sidebar, `haetty mcp --delegate NAME` with `send_text`, the bypass refusal, the event lines (DESIGN §2: the glyph and the lead line) | `tests/messages.rs` style with fake `claude`s: 0 bytes to a non-delegated session, 0 bytes during a question, one paste per turn, cut-off empties the queue, refused in bypass (args and hook mode), no `Origin::Human` in the code; the type's source test; e2e: glyph, line, stop |
| D3 | both | CONNECT.md: the `authorized_keys` lines for each flag, what the person sets in Rakazo; the person's real Rakazo check written as steps | the person's check |

D1 and D2 are one session each; a release candidate after either.

## 15.6 What the person decides (P8)

Continuing P7's list ([14-remote-daemon.md](14-remote-daemon.md) §14.12, items 1–6 and 11–17).

7. *Decided 2026-12-05: (c) first (D1); (b) the person decides again after using (c).* **What other tools may do**: (a) observe only; (b) a delegate role; (c) making tasks only; or (c) then (b).
   **Recommendation: (c) first (D1), (b) later only if the person still wants it after using (c) (D2).** (c) gives the
   bot the use that moves points 3 and 4 most — "start this job" from a chat — with a natural point where the person
   approves (the held start) and nothing typed into a session the person is using; (b)'s value (steering a running
   session from the phone) carries the largest risk (§15.4) and needs the bypass refusal to be safe, which in the
   person's usual bypass sessions means (b) would mostly be refused anyway.
8. *Decided 2026-12-05: (a): held until the person opens the tab.* **(c)'s held start**: (a) held until the person opens the tab (recommended); (b) at once. Stage D1.
9. *Decided 2026-12-05: (b): `bypassPermissions` and `auto` both refused.* **(b)'s refusal by permission mode**: (a) refuse `bypassPermissions` only; (b) refuse `bypassPermissions` and
   `auto`; (c) no refusal, a warning line only. **Recommendation: (b)** — `auto` also approves without the person.
   Stage D2.
10. *Decided 2026-12-05: the proposed look as it is: a dim `»` after the tab number; `delegated: NAME` and `held · click to start` in the dim grey.* **The marks' look** (DESIGN §2): the delegated tab's glyph and the sidebar's lead line (b), the held worker's line
    (c). Proposed: a dim `»` after the tab number; `delegated: NAME` and `held · click to start` in the dim grey. The
    person chooses or approves. Stages D1, D2.

After the decisions "next stage" stays P9 (HANDOFF's order); the R- and D-stages go where the person puts them.

**The order the person set (2026-12-05):** D1 after R7 and before P9 (design/14 §14.12's end); D2 is not in it.
