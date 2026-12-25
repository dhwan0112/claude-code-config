# 16. Coordination across machines: messages, the Fleet screen, choosing a machine, processes (P10)

Stage P10 (the person's text of 2026-12-07; the original in [history/2026-12-07-p10.md](../history/2026-12-07-p10.md)).
This is a document only: no code, protocol or test changed. It designs the three pieces of coordination across
machines that design/14 leaves out (F1 messages, F2 the Fleet screen, F3 choosing a machine), and the process screen
(TM). The decisions are at the end, numbered from 22 after design/14 §14.12's 21.

## 16.1 What exists and what is in the order

| Piece | State | Where | What it gives across machines |
|---|---|---|---|
| R0·R1: `via: Bridge`, `haetty bridge`, `ssh-host.NAME.daemon` | done (protocol 25) | design/14 §14.4–§14.5 | the channel to a remote daemon; Control and Observe, Report never |
| R2: remote tabs | done (0.8.0 candidate) | §14.8 | a tab of another machine's daemon, drop and reconnect |
| R3: read-only queries | done (protocol 27) | §14.6 | tasks, conversations, tools, git, lessons, tokens of the machine that holds them |
| R4·R5: session browser across hosts, `haetty remote install` | in the order (next) | §14.7, §14.8 | conversations of every host (`as of` for hosts not connected); the same version on a remote |
| R6: measurements | in the order | §14.9 | latency, bandwidth, the compression decision (19) |
| R7: `task new --host`, `handoff --host`, `wait worker --host` | in the order | §14.10 | a worker started on another machine and followed here |
| D1: `haetty mcp --tasks`, held start | in the order | design/15 §15.5 | a coordinator Claude Code making tasks (local) |
| R8: asks and messages between daemons | not in the order (decision 13 (a)) | §14.10 | redesigned here as F1 |
| PT: `send`, `ask`, `answer`, `handoff` | done (local only) | design/06 §8.6 | messages between sessions of one daemon |
| Coordination tools: `task new`, `workers`, `wait worker` | done (local; R7 adds `--host`) | design/06 §8.2–§8.5 | |
| `haetty mcp` | done (read-only tools: sessions, screen, events, wait, workers, agents, run_log) | CONNECT.md | a Claude Code session reads observable tabs of its own machine |

**Three kinds of machine and what each can do.**

| Machine | How haetty reaches it | Possible | Not possible |
|---|---|---|---|
| The person's own, `ssh-host.NAME.daemon = yes` (pauli, dirac) | `ssh HOST haetty bridge` (R1), the remote's CLI over ssh (R7) | remote tabs, sidebar, workers, (F1) messages, (F2) live rows, (F3) a candidate | anything while no login without a question is possible (a host that asks for a password or OTP waits for the person) |
| An SSH host without the daemon (an HPC login node) | an SSH tab (P6) | the tab, OSC 7501 marks (P-R1) | messages, workers, dispatch, Fleet rows beyond its open tabs' marks |
| A Windows remote | needs an OpenSSH server on Windows; then as the first kind if `daemon = yes` | the same as the first kind once Windows' bridge works (PW) | **Tailscale SSH cannot serve it**: "Tailscale SSH's server component is only available on: Linux; macOS open source `tailscale` + `tailscaled` CLI devices" ([tailscale.com/kb/1193](https://tailscale.com/kb/1193/tailscale-ssh), last validated 2026-01-05; Windows can only connect as a client) |

**Rex, for comparison** (official pages only; read 2026-12-07 through a summarising fetch).
- What it says it does. The home page says: "Agents can start other agents, watch them and send them messages, on
  any host." Its commands are `rex run` (a command in a new pane, "on any host"), `rex send` (input to a terminal),
  `rex capture` (a screen) and `rex events` (a stream of everything the server does).
- Its boundary is the connection itself. The Remote Access page says: "A connection to a server can do anything that
  server can, including starting programs as its account."
  - By default only the machine's owning Tailscale user may connect.
  - The opt-ins are `--tailscale-allow-tailnet-members` and `--tailnet-allow-identified`.
  - Plain HTTP needs `--allow-anonymous`, after which "every connection then has full access".
- Not found on the pages read: an approval for each action, or a limit on which machine's agent may message which.
- haetty differs on three points:
  - permission questions are answered only by the person's key, with Origin travelling in the protocol;
  - messages are opt-in for each pair of machines;
  - the receiving daemon judges every delivery.

## 16.2 F1: messages between machines (R8 redesigned)

Built 2026-12-16 (stage R8, protocol 30): [history/2026-12-16-r8.md](../history/2026-12-16-r8.md). Where the build differs from the text below (outgoing messages are pushed to the relay, not read with `GetMessages`; the registration, result and push messages), the record's "IPC beyond the wording of the approval" lists each.

**Address.** `HOST:TAB`, where TAB is a task id (`t3`), a session id or its start, as `haetty send` takes today.
- `kramers:` or no host means this machine.
- HOST is an `ssh-host` name or an ssh alias with `daemon = yes`.
- `HAETTY_COORDINATOR` in a worker made with `--host` becomes `HOST:SESSION` of the coordinator, so `haetty ask` from
  that worker can reach its coordinator.

**Path.** Three routes are possible; decision 22 chooses.
- (a) **A relay through the local window's bridge.** The local GUI already holds one link per host (R2).
  - A message from kramers to pauli goes in through that link.
  - A message from pauli to kramers is read by the GUI from the remote daemon's outgoing list (`GetMessages`, R3's
    line), and the GUI hands it to the local daemon.
  - Both directions use the one ssh connection the person already opened.
  - With no window holding the host's link, the send fails at once with `pauli: not connected (no window holds its
    link)`.
- (b) **The local daemon keeps its own links.** The daemon starts and owns the ssh process, so the route works with
  the window closed.
  - Only hosts that log in without a question are reachable.
  - It is a new kind of process in the daemon, and the protected IPC checks gain a daemon-to-daemon path.
- (c) **The sender's CLI runs `ssh HOST haetty send …`** with `BatchMode=yes`.
  - This needs no protocol, but it works in one direction only.
  - A worker on pauli usually cannot ssh back to a laptop behind NAT.
  - Every send opens a new ssh connection.

**Delivery.**
- At most once, in order for each pair of machines.
- It is not stored on the way. A message that cannot be delivered now returns to the sender as a failure, with the
  reason: not connected, refused by the receiver, over the limit, or the receiving tab stopped receiving.
- The receiving daemon queues it exactly as a local message (§8.6). It is then delivered at the next ready turn,
  one per turn, never while the person typed at the prompt.
- The queue lives in the receiving daemon's memory, as today, so if that daemon ends the message is gone.
- An `ask` whose link drops is withdrawn: the asking command ends with exit 124 and the reason.

**Boundaries.** These are the existing rules; nothing new is allowed.
- A message is input of origin `Program`, on the receiving machine too.
- The receiving daemon alone decides delivery, with §8.4's `ready` and its input hold. It never writes while the
  session asks, and no message is ever the answer to a permission question.
- The relay carries `Origin::Program` only. The GUI's relay code has no path that sets `Human` (a source test, as
  for the orchestrator).

**Spreading.** One machine's session output becomes another machine's session input. Wrong or manipulated text can
therefore cross machines, and the person runs Claude Code with `--dangerously-skip-permissions`, so no permission
question stops a pasted instruction. The design answers with the following (decisions 23 and 24):
- **Off for each pair by default**: `ssh-host.NAME.messages = off | receive | send | both`. It is read on both
  machines, and each side applies its own line: pauli's config says what pauli accepts from kramers.
- **Limits for each pair**, defaults proposed in decision 23:
  - 30 messages an hour;
  - 16 KiB per message, after control characters are dropped;
  - a chain depth of 3. A message carries a hop count. A session that received a remote message at depth d sends at
    depth d+1 until its next prompt from the person, and depth 4 is refused at the receiver.
- **A mark that is not the person's.** The pasted header is haetty's own line, as in §8.6, with the sending machine
  and tab: `[haetty: message from pauli:t3, 2.1 KiB, reply with haetty send pauli:t3]`.
  - The Log line in the sidebar says `message from pauli:t3 · 2.1 KiB`: the sender, the size and the depth, never
    the content.
  - The tab shows the existing mail mark, so no new colour is added.
- **One key stops a machine.** The palette's "Stop messages from HOST" empties that host's queued messages in every
  tab and refuses further ones until "Receive messages from HOST". The receiving daemon keeps this flag (a
  `SetReceive` with a host), so it holds for every route.
- **To a session that runs without permission questions** (`permission_mode` `bypassPermissions` read from its
  hooks): remote messages are refused unless `ssh-host.NAME.messages-bypass = yes` (decision 24).
- Hosts without the daemon (HPC) are never addressed. `HOST:` of a `daemon = no` host is refused before anything is
  run.

**Size**: R8 ~700 lines, protected. Tests: two instances behind the isolated sshd.
- both directions through the GUI's link;
- the window closed → the sender's failure;
- off by default → refused;
- each limit;
- depth 4 refused;
- an asking session gets 0 bytes;
- `bypassPermissions` refused;
- "Stop messages from HOST".

## 16.3 F2: the Fleet screen

**One overlay** (DESIGN §2 change), grouped by machine.
- At the top, one line: **"Waiting for you"**. It collects, from every machine, the tabs that ask (permission or
  question), the asks addressed to the person, and the workers in `needs_answer`. It names the machine and the tab,
  and Enter goes there.
- For each machine:
  - a heading with the name, `connected` or `as of HH:MM`, and the protocol version;
  - one row per session or worker: state (working, waiting for you, done, blocked and why, from §8.2's states), the
    question's first line (the same text the sidebar shows, already shown to the person), and the worker's task
    title;
  - a process summary (TM's query), only while the screen is open.
- Hosts without the daemon show only their open SSH tabs and those tabs' OSC 7501 marks.

**Freshness.**
- A connected host is live: R3's queries through the existing link.
- A host that is not connected shows the last list it gave, with `as of` (decision 5).
- The screen never opens a connection, and never tries to log in to a host that would ask for a password or OTP.

**Keys.**
- Enter goes to the row's tab. When no tab is open, it opens that host's tab: an R2 tab, for which the person's login
  questions wait on the tab's line as today.
- `s` shows the worker's summary, and `z` folds a machine.
- Changes follow TM's rules: ending a process is the person's key only.

**Cost.**
- Reads happen only while the screen is open: every 2 s for the visible machines, one query at a time for each host,
  and at most 200 rows for each host.
- While it is closed the cost is 0.

**For tools.**
- `haetty fleet --json` (read-only): the same rows. Hosts not connected come from the last list, `as of` included.
- `haetty mcp` gets a read-only `fleet` tool. Observe rules apply: through a bridge, decision 1's reduced view.
- A coordinating Claude Code session reads the whole state with these.

**Size**: FL ~800 lines, DESIGN §2. Tests: Xvfb with two instances:
- the waiting line;
- `as of` after a drop;
- no ssh started by opening the screen;
- `fleet --json` equal to the screen;
- 0 queries while it is closed.

## 16.4 F3: choosing the machine to send to (the queue is design/22)

**Forms.**
- `task new --host auto`
- `task new --host any:pauli,dirac`
- the same on `handoff`
- `--dry-run` chooses and prints, and starts nothing

**Candidates.** A host with `daemon = yes` and `ssh-host.NAME.dispatch = yes`; with `any:` only the listed hosts.

**Excluded**, each with a one-line reason:
- it cannot be connected without a question: `BatchMode` fails, or the window's link waits on a question;
- the repository or the base commit is missing (decision 12);
- `ssh-host.NAME.max-workers` is reached;
- the version is not the same (decision 18);
- the person's "not now" mark is set (below).

**Rank.** A fixed and explainable rule: the same input gives the same answer.
1. The fewest running workers.
2. Then the lowest load: a 1-minute load average divided by CPUs, and available memory under 1 GiB counts as full.
3. Then `ssh-host.NAME.priority` (default 0, higher first).
4. Then the name.

**Shown before the start.** For example, on the command line and in the sidebar Log:
`chose pauli: 1 worker, load 0.2; dirac: excluded (max-workers 2 reached); hpc1: not a dispatch host`.

**Not done** (written down so it stays so):
- `task new` has no queue: with no fitting host the command is refused with the reasons;
- no retry: a host choice that fails is not tried again;
- a failed task is not moved to another host, and a running task is never moved.

**The queue is a separate layer** (design/22, approved by the person 2026-12-25 for branch `haetty/orch` only):
`haetty orch`, off by default (config `orch = on` turns it on). Only items the person registered start by themselves,
in order; items an LLM adds wait for the person's `haetty orch approve qN --seen V` (V from `haetty orch show qN`).
No automatic retry: `orch requeue` is explicit and bounded by `orch-max-attempts`. Nothing starts unless a runner
the person can see (`haetty orch run`) runs. A running task is never moved there either.

Spreading several tasks is the coordinating session's job: it reads `haetty fleet --json` and calls `task new`
several times, or puts items on the queue (design/22). A draft for CONNECT.md:

```
haetty fleet --json | jq '.hosts[] | {name, workers: (.workers|length), state}'
haetty task new --host any:pauli,dirac --dry-run --title "fix parser"   # see the choice
haetty task new --host any:pauli,dirac --title "fix parser" --brief - < brief.md
haetty wait worker any --until done,needs_answer
```

**A Claude Code that is not logged in there.** haetty cannot know this: it reads no credentials.
- The worker shows its login screen and never reports. The worker's line stays at `no_report` ("open the tab"), as
  in §14.10.
- After 10 minutes without a report, the host gets a **"not now" mark** for dispatch. The command line and Fleet
  show `pauli: not now (a worker did not start: t7)`.
- The person lifts the mark with the palette ("Dispatch to HOST again") or `haetty hosts --dispatch-again HOST`.
- haetty never lifts it by itself.

**Its cost.**
- Choosing reads each candidate's load: one query through a connected link, or one `ssh HOST haetty fleet --json
  --self` with `BatchMode` for a host not connected.
- There is one new config key per host (`dispatch`, `max-workers`, `priority`). It needs no dependency and no
  background thread.
- It adds surface that the person must trust to choose well. Decision 25 also offers "only `any:`" and "not done".

**Size**: AD ~500 lines (`task new` only; no protected area beyond the Log line and the palette, DESIGN §2).

## 16.5 TM: the process screen (a stage)

**Scope.**
- Only the processes of haetty's sessions: not an OS task manager.
- `ListProcesses` (read-only): Control and Observe.
  - Observe gets only observable sessions.
  - Through a bridge, Observe gets decision 1's reduced list.
  - Only Control gets the full command line.
- `EndProcess`: Control and `Origin::Human` only.
  - The daemon checks again that the pid and its start time belong to that session's tree.
  - The daemon itself and the session's top program are never a target.
- A Processes overlay and one sidebar line.
- `haetty ps`.
- A read-only MCP tool, with program names only.
- Nothing is read while the screen is closed. Command lines go into no log or event record.
- Argus (github.com/Ray-lea/Argus, AGPL) is used for the screen's layout only: no code, strings or icons are taken.

**Counting a session's processes on Linux without cgroups** (decision 27):
- **The tree** from the session's pid through `/proc/PID/stat`'s ppid. This misses a process that left with `setsid`
  and was reparented to init.
- **The session marker**: every session's environment has `HAETTY_SESSION_ID` (`product::SESSION_ENV`).
  - Scanning `/proc/*/environ` of the user's own processes finds the escaped ones, but not a process that cleared its
    environment.
  - It costs one read of each of the user's processes per refresh, only while the screen is open.
- **A subreaper** (`PR_SET_CHILD_SUBREAPER` on the daemon). Orphans then reparent to the daemon, so the tree is
  complete. But the daemon must then reap children it did not start, which changes its process handling (protected).
- **cgroups through `systemd-run --user --scope`**. This is complete, but needs systemd and a dependency for each
  session. It is not proposed.

**Windows**: each session's programs already run in its job object (`haetty-pty`'s `CreateJobObjectW`).
`QueryInformationJobObject` with `JobObjectBasicProcessIdList` lists them all, and `windows-sys` already has it, so
no new dependency is needed (PW checks it).

**Size**: TM ~900 lines.
- Tests:
  - a tree with a `setsid` child (found by the marker);
  - Observe denied for a hidden session;
  - `EndProcess` refused for `Program`, for the top program, and for a pid of another session or a reused pid (the
    start time);
  - no reads while the screen is closed.
- Protected approvals TM-1, TM-2 below.

## 16.6 Order and the protected approvals each stage needs

**Order** (the person, 2026-12-07; **TS** added 2026-12-12 from the person's decision of 2026-12-08): R4·R5 → R6 →
R7 → **TS** (design/14 §14.14) → **TM** → **FL** (F2) → **R8** (F1) → **AD** (F3) → D1 → P9 → PW. TS and TM each start
only after the person has read their design and given their approvals (TS-1…TS-4 in design/14 §14.14.9).

| Stage | Approval needed (numbered for the person) |
|---|---|
| TM | **TM-1** IPC (protected: `Daemon::message`, `Daemon::input`): `ListProcesses` read-only on the query line, `EndProcess` Control and Human only. **TM-2** DESIGN §2: the Processes overlay and the sidebar line, with reference frames. |
| FL | **FL-1** DESIGN §2: the Fleet overlay and its waiting line, with reference frames. **FL-2** `haetty mcp`'s `fleet` tool (read-only; decision 1's view through a bridge). |
| R8 | **R8-1** IPC (protected): messages through the bridge with a host and a depth; `SetReceive` with a host. **R8-2** The permission-prompt path (protected): remote messages refused to an asking session (as today) and, by decision 24, to a `bypassPermissions` session. **R8-3** DESIGN §2: the message header, the Log line, the palette's "Stop messages from HOST". |
| AD | **AD-1** DESIGN §2: the Log line and the palette entry "Dispatch to HOST again". |

**R4 gets one more condition** (the person, 2026-12-07). It is a regression of R3, found on the Windows side.
- The problem: R3 made the session browser's first screen empty, because the saved list now waits for the daemon's
  answer. R3 changed the Workers, Tools, Lessons and git lines and the diff the same way: they are empty at first.
- The fix in R4: show the last list received first, and replace it when the answer comes. This is the same way as
  decision 5.

## 16.7 What the person decides (P10)

Numbered after design/14 §14.12's 21.

22. **The route of messages between machines (F1):**
    - (a) a relay through the window's bridge: fails at the sender when no window holds the host's link;
    - (b) the local daemon keeps its own links: works with the window closed, key or agent logins only, a new kind of
      process in the daemon;
    - (c) the sender's CLI over ssh: one direction only in practice.

    **Recommendation: (a).** Both directions use the link the person opened, and nothing runs ssh by itself. (b)
    could follow if (a) proves too narrow. Stage R8 (~700 lines).
23. **Defaults for each pair of machines:**
    - (a) `messages = off`, 30 an hour, 16 KiB, depth 3, the mark, the Log line and "Stop messages from HOST" (all of
      §16.2);
    - (b) the same without the depth limit;
    - (c) receive only, as a first step: `send` comes later.

    **Recommendation: (a).** The depth limit is what stops a loop between two machines. Stage R8.
24. **Messages to a session that runs without permission questions:**
    - (a) refused unless `ssh-host.NAME.messages-bypass = yes`;
    - (b) allowed, with the mark only;
    - (c) never allowed.

    **Recommendation: (a).** Under `--dangerously-skip-permissions` nothing stands between a pasted text and its
    action, so the person opts in for each machine. Stage R8 (protected, R8-2).
25. **Choosing a machine (F3):**
    - (a) `auto` and `any:` with §16.4's rule and the "not now" mark;
    - (b) `any:` only: the person always names the candidates;
    - (c) not done: the coordinator picks with `fleet --json` and `--host`.

    **Recommendation: (b) first, then (a).** (b) has every rule of (a) except the `dispatch` key, and the person
    always sees the list. Stage AD (~500 lines; (b) ~400).
26. **The Fleet screen (F2):**
    - (a) the overlay, `haetty fleet --json` and the MCP tool;
    - (b) `fleet --json` and the MCP tool only (no DESIGN §2 change);
    - (c) not done.

    **Recommendation: (a).** The waiting line is the point the person asked for. Stage FL (~800 lines).
27. **How TM counts a session's processes on Linux:**
    - (a) the tree plus the `HAETTY_SESSION_ID` marker;
    - (b) (a) plus a subreaper;
    - (c) cgroups through systemd.

    **Recommendation: (a).** It needs no change to the daemon's process handling. A process that clears its
    environment and escapes with `setsid` is the only one missed, and the screen says that "processes that left the
    session are not listed". Stage TM.
28. **How `EndProcess` ends a process:**
    - (a) `SIGTERM`, then on a second key within 5 s `SIGKILL` (Windows: `TerminateProcess` at once, the only form
      there);
    - (b) `SIGKILL` at once.

    **Recommendation: (a).** Stage TM.

**Decided 2026-12-13** (the person, 21:28 KST, all as recommended):
- 22 (a);
- 23 (a);
- 24 (a);
- 25 (b) first, then (a);
- 26 (a);
- 27 (a);
- 28 (a).

Approvals:
- TM-1 and TM-2 are given.
- FL-1·2, R8-1…3 and AD-1 were given on 2026-12-14 (the person, before stage FL).

Added 2026-12-12 (the person's decisions of 2026-12-08, given to this session on 2026-12-12). These are design items
only: nothing is decided or built yet. Each becomes a stage only when the person says so.

29. **Version compatibility (decision 18 looked at again).**
    - **Today:** decision 18 keeps the exact protocol match. Every protocol change refuses the other version, so
      kramers, pauli and the Windows PC must move together (R5's `haetty remote install` and the update).
    - **The item:** a `Hello` that carries a list of features (named capabilities, e.g. `query`, `bridge-env`,
      `lessons-stamp`) next to the protocol number. A client and a daemon of nearby versions then work with what
      both have, and a missing feature is greyed out in place of a refusal.
    - **Decisions for it:** the oldest version still accepted (a range or N back), which messages may never change
      shape, and the tests (an old and a new build against each other in the gate).
    - **The binary's glibc** (found 2026-12-08 on pauli: Ubuntu 24.04, glibc 2.39). The published 0.8.0 does not run
      there: `GLIBC_2.43` not found.
      - The release is built on kramers (Ubuntu 26.04, glibc 2.43).
      - The 0.9.0 candidate's own build needs `GLIBC_2.43` for one symbol only: `acosf@GLIBC_2.43` (libm; `objdump -T
        target/release/haetty`, 2026-12-12). All other symbols are at 2.39 or older.
      - The ways:
        - (a) a build against an older glibc (a container or a sysroot of Ubuntu 22.04/24.04, or
          `cargo-zigbuild`'s `x86_64-unknown-linux-gnu.2.35` with the Zig already used for libghostty);
        - (b) a static musl build;
        - (c) find and avoid the one `acosf` call so the floor drops to 2.39 (fragile: the next new symbol
          raises it again).
      - Whatever is chosen, a gate check that prints the binary's highest `GLIBC_` version and fails above the
        floor (`tools/check-build-shape.sh` already checks the PE imports on Windows).
      - `haetty remote install` should then read the host's `ldd --version` and refuse a host below the floor before
        copying (R5 does not check it today).
      - Done in D29 (2026-12-13) without a floor: `remote install` reads the release binary's highest `GLIBC_`
        need from its ELF version table and the host's `getconf GNU_LIBC_VERSION` (or `ldd --version`), and refuses a
        host below that need before the plan's Enter. The build way (a)–(c) and the gate's floor wait for the person.
    - **Decided 2026-12-13** (the person, 21:28 KST), for the binary's glibc only:
      - Way (a): a Zig build against an older glibc (`x86_64-linux-gnu.2.35`).
      - Floor 2.35: the gate fails when the binary's highest `GLIBC_` need is above it.
      - If 2.35 cannot be met, the reason is recorded and 2.39 is used.
      - The feature list in `Hello` (the first part of this item) is not decided.
30. **`haetty skill install`.**
    - **What it does:** a command that writes a Claude Code skill (`SKILL.md` plus its references) teaching Claude
      haetty's own commands: `task new`, `handoff`, `wait`, `workers`, `ask`, `send`, `events`, `screen`,
      `tokens`.
    - **Where:** into the person's `~/.claude/skills/haetty/` or a project's `.claude/skills/haetty/`.
    - **The conditions it meets:**
      - CLAUDE.md's rule on the user's Claude Code files: it shows what it writes and asks for Enter, with a backup
        of an older copy.
      - The skill's text is generated from `help.rs`, so it never drifts from the commands.
      - It is versioned, and `haetty update` says when the installed skill is older.
      - It is the same on Windows.
    - **Decisions for it:** user or project scope by default; whether `haetty mcp` (P5) makes it unneeded for tools
      that speak MCP.
31. **`haetty events --json` and F2.**
    - **Today:** `haetty events [--follow] [--json] [--since CURSOR]` prints the event log of observable tabs, one
      JSON object per line.
    - **The item:** make that JSON a documented, versioned format for other tools, with its fields listed and
      tested, and new fields only added. Then decide whether the Fleet screen (F2, design/16 §16.3, decision 26)
      reads its live rows from the same stream of each host (`events --follow --json` through the bridge or the
      remote's CLI) or from a query of its own.
    - **The trade-off:** one stream for haetty and for other tools, against a query shaped for the screen.
    - **Decisions for it:** the format's stability promise, and F2's source.
32. **Splitting the screen.**
    - **The item:** two (or more) tabs shown side by side or one above the other in one window. For example, a
      coordinator and its worker, or a local and a remote tab.
    - **What it touches:** DESIGN §2 (the outer design: "events never change the layout"; a split is the person's
      own act, never opened by an event), the sidebar (whose tab it follows), keys (moving between panes; Claude Code
      keeps its keys), the reference frames, resizing (each pane its own PTY size), and selection and copy across
      panes.
    - **Decisions for it:**
      - the shapes allowed (two panes only, or a tree);
      - whether a split is saved in tab sets;
      - the narrow-window rule: below which width a split shows one pane.
