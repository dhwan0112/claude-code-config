# 14. Remote daemon (P7, design only)

Stage P7 (with P8, one session, 2026-12-05; docs/STAGES.md, P7 and "Added in PQ"). No code was changed. The person
reads this, decides the items in §14.12, and instructs the implementation separately. Point 2 (SSH and Tailscale) and
point 3 (Claude Code, many jobs) move.

## 14.1 Goal

A tab of the local window shows a session that lives in the haetty daemon of another machine (pauli, a server, a
second laptop), reached over SSH. The session survives a drop of the connection, because its PTY and its program run
on the remote machine under the remote daemon. A Claude Code session in such a tab has the same integration as a local
one: the attention marks and the input hold, the sidebar (Agents, Log, Workers), tokens, the inline diff. The session
browser lists conversations of several machines.

What P6 has (2026-12-04): an SSH tab is a local session whose program is `ssh`. The remote shell and a remote claude run
under sshd's PTY; nothing survives a drop (the tab says `connection lost · Enter to reconnect`, Enter starts a new
login), and a remote claude has no integration (sidebar line `remote: no integration (P7)`).

## 14.2 What already fits, from the code (main `e5d8d19`)

- **One protocol for every client.** The GUI, the CLI, hooks and `haetty mcp` speak the daemon protocol (§3.6: `u32`
  length + postcard, `Hello { magic, version, role, name }`, protocol 24, 37 client messages). Nothing in it names a
  socket path or a file of the client's machine except `Create`'s command, folder and environment (below).
- **Screen transfer already suits a slow link.** A full frame on `Attach` and on a size change, else the changed rows;
  the next frame only after `NextFrame`; a slow client loses intermediate frames, never memory (§3.6). A firehose
  costs the link at most one frame per round trip.
- **Integration happens where the program runs.** Hooks and the status line are `<bin> hook <event>` processes of the
  machine that runs claude, talking to that machine's daemon as Report (§3.7). A remote claude in a remote daemon's
  session is integrated there with no change; the local GUI only has to read the result: `GetClaude` (attention,
  busy, turns, model, workers, launch args), `GetSessionLog`, `GetRows`, `GetPatches`, `GetMessages`, `IdeAnswer`.
- **The input hold is the daemon's.** While a session waits for a permission answer or a question, the daemon rejects
  input whose origin is not `Human`, whatever the role (§3.7). It holds on the remote daemon without change.
- **Sessions outlive their clients.** Detach and reattach exist (the GUI's "Attach detached sessions", `HAETTY_ATTACH`
  windows); the daemon exits only with no session and no client for 10 s.

## 14.3 What a remote tab cannot get today: the GUI's own file reads

These read the GUI's machine directly, so for a remote tab they would show the local machine's data:

| Where | What it reads | Used by |
|---|---|---|
| `convos.rs` `read_index` | `~/.claude/projects` transcripts, the state folder's `conversations.idx` | session browser (P4) |
| `tasks.rs` `load_all(tasks::dir())` | task records in the state folder | sidebar Workers, session browser, `workers` |
| `app_conn.rs` (`haetty_cc::toolset`) | `~/.claude.json`, `.mcp.json`, skills, agents, hooks of the tab's folder | Connections screen, sidebar Tools |
| `gitview.rs` | the tab folder's `.git` and files | diff overlay's git views (P3b) |
| `app_lessons.rs` (`haetty_cc::lessons`) | `.haetty/lessons.tsv` and `docs/RULES.md` of the tab's repository | Lessons section and overlay (PL) |
| `tokens.rs` | transcripts | `haetty tokens`, the token table |

Everything else the sidebar shows comes from the daemon. The implementation therefore adds read-only queries so the
remote daemon answers these for its own sessions (§14.6), rather than reading remote files over extra SSH commands.

## 14.4 The channel

Two ways to carry the protocol to the remote daemon:

**(A) `ssh HOST haetty bridge` (the base option, recommended).** The local GUI starts `ssh [the person's options] HOST
haetty bridge` and speaks the protocol over the child's stdin and stdout. On the remote machine `haetty bridge`
connects to that machine's daemon socket (starting the daemon like the GUI does, §3.1), checks the client's `Hello`
(§14.5), then copies frames both ways until either side ends.

- Needs only a login: no `AllowStreamLocalForwarding`, no `AcceptEnv`, works under `restrict` and with a forced command
  (`command="haetty bridge",restrict` in `authorized_keys` gives a key exactly this and nothing else).
- The same on a Windows remote: the bridge opens the named pipe; Windows' OpenSSH runs the command (PW item).
- One extra copy per frame on the remote side (a read and a write of a few KB); measured in R6.
- The bridge is the one place where the remote machine sees the connection, so the remote side's rules (role, the
  environment of new sessions, §14.5) are applied there and by the daemon, not by the local GUI.

**(B) Forwarding the socket (`ssh -L local.sock:$XDG_RUNTIME_DIR/haetty/daemon.sock HOST`).**

- No new remote subcommand; the local client speaks to the socket as if it were local.
- But: the remote socket's path depends on the remote login (`XDG_RUNTIME_DIR` is set by the login session; the `/tmp`
  fallback differs per uid); the daemon must already run (nothing starts it); `restrict` and
  `AllowStreamLocalForwarding no` turn it off; OpenSSH forwards Unix sockets only (a Windows remote's named pipe has no
  such forwarding — not checked further); a local socket file per host must be made private and cleaned up; and the
  remote daemon cannot tell a forwarded connection from a local one (no place for §14.5's rules).

Recommendation: (A). (B) gains nothing the bridge does not, and loses the place for the remote-side rules.

**ssh is the system's OpenSSH, as in P6**: haetty passes no `-A`, `-L`, `-R`, `-D` and no `-o` the person did not set,
handles no key or password (a password prompt is answered in a terminal: the first connection of a host runs in a
local tab so the person can answer it; later connections reuse it when the person's config has `ControlMaster`), and
its `ServerAlive*` values are the person's.

## 14.5 Safety

- **Who may connect.** SSH authentication is the boundary: whoever can run `haetty bridge` on the remote already can
  run anything as that user there. Inside the machine, roles stay what §3.7 says (a cooperative separation, not a
  security boundary).
- **Roles through the bridge.** `haetty bridge` (no option) passes `Control` and `Observe`; `haetty bridge --observe`
  refuses any `Hello` but `Observe` and is what a restricted key for another tool gets (a forced command). Report is
  never accepted through a bridge: only processes on the remote machine report. The bridge adds to the `Hello` it
  forwards a mark the client cannot set (`via: Bridge`), so the daemon knows the connection came over SSH (decision 1).
- **The input hold stays on the remote daemon.** The local GUI sends the person's keys with `Origin::Human` (they come
  from an OS input event on the local machine: the person at the local keyboard is the person); everything haetty
  makes up is `Program`, and the remote daemon refuses it during a permission wait, as locally. No input is queued
  across a drop: keys typed while the link is down are dropped with a dim note, never replayed later (a replayed key
  could reach a permission prompt that appeared meanwhile).
- **§6's rule is unchanged:** remote *parties* (other tools: an outside tool, MCP, CLI over SSH) never answer permission
  prompts. The person's own GUI over a bridge is not a remote party; another tool is at most `Observe` (`bridge
  --observe`, `haetty mcp`) or what P8 decides.
- **The environment of a new remote session** is the remote login's: `Create` from a bridge connection gets the
  bridge's own environment (the remote `ssh` login's, plus `COLORTERM=truecolor`, `TERM_PROGRAM=haetty`), never the
  local GUI's. The local environment (its `PATH`, `DISPLAY`, the person's API key setup) does not travel. Today the GUI
  sends its environment in `Create`; through a bridge the daemon ignores it (a test checks that a variable set only
  locally is absent in the remote session).
- **Logs** stay as they are: the bridge logs connect, end, refusals and byte counts, never content (`Secret` stays
  `Secret`).
- Quil (github.com/artyomsv/quil, its README and `docs/` read 2026-12-05) does the same in the main: `quil --remote
  HOST` runs `ssh -T HOST "quil --stdio"`, no port opened on the remote, SSH login as the only authentication; a
  newer remote daemon is never downgraded (the client is told to upgrade); `ServerAliveInterval=15`/`CountMax=3`
  (about 45 s for a silent drop), retries backing off from 0.5 s to 30 s, keys dropped (not queued) during an
  outage. Where haetty differs: it keeps the person's `ServerAlive` values (P6's rule), and it adds the bridge-side role
  check and the remote environment rule above (Quil's docs say nothing on either). Its MCP server has input tools
  (`send_to_pane`, `delegate_task`); haetty's stays read-only until P8's decision.

## 14.6 The integration of a remote claude in the local sidebar

1. The person opens a remote tab running claude (`c` on the Hosts screen, or `claude` typed in a remote shell tab).
   The remote daemon's session has the claude proxy folder, the injected settings path and the hooks of the
   remote's haetty, exactly as locally (PH, PI).
2. Hooks run on the remote machine and report to the remote daemon (Report role, local there).
3. The local GUI reads `GetClaude`, `GetSessionLog`, `GetPatches`, `GetMessages` over the bridge as for a local tab:
   the attention mark, Agents, Log, the inline diff, the input hold appear with no change in their code.
4. New read-only queries for what §14.3 lists, answered by the daemon of the machine that holds the files (one
   protocol version, Control and Observe alike, Observe only for an observable session):
   - `ListTasks` (task records; the sidebar's Workers and `workers` read it instead of the state folder),
   - `ListConversations { since }` (the session browser's index, kept by that daemon from its own `~/.claude/projects`),
   - `GetToolset { session }` (the Connections screen's and Tools section's counts and servers),
   - `GetGitDiff { session, scope }` (the diff overlay's git views, computed where the working tree is),
   - `GetLessons { session }` (the Lessons section),
   - the token table from the same transcripts (`GetTokens`).
   Local tabs use the same queries against the local daemon, so there is one code path; the GUI's own file reads go.
   The cost: the daemon does work the GUI did (each query on a worker thread, never the main loop; sizes capped as
   `GetRows` is).
5. The agent records of a remote session (`haetty agents`, All agents) come from `GetClaude`'s workers over the
   bridge; `haetty agents --host HOST` runs `ssh HOST haetty agents --json` (no new protocol: the CLI over SSH of §6).

## 14.7 The session browser across machines

- Each daemon keeps its machine's index (`ListConversations`). The local GUI asks the local daemon and every host
  with an open bridge; rows carry the host (dim, as in the tab bar); the key of a row is `(host, conversation id)`.
- Hosts without an open bridge: their last list is shown with `as of HH:MM` beside the host and is not refreshed (no
  SSH connection is opened just to list; decision 5 offers the alternative).
- Opening a row of host H: a new tab on H's daemon with `claude --resume ID` in that conversation's folder (P4's rule),
  through H's bridge.
- Tab sets save a remote tab as host + remote session id. Restoring tries to reattach that session first (the point of
  P7: it may still run); if the remote daemon no longer has it, the tab starts again as today (`--resume` for claude).

## 14.8 Versions, drops, install

- **Versions.** Every protocol change bumps the version (§3.6), so a remote daemon must speak exactly the local
  protocol. `haetty bridge` answers the client's `Hello` itself when the numbers differ: `Refused` with the remote's
  version and haetty version, and the local tab says `remote haetty 0.7.0 (protocol 24), here 0.8.0 (protocol 25)`
  and offers `haetty remote install HOST` (shown, Enter runs it). A remote daemon running an older version with
  sessions is never stopped by haetty (as locally: the person decides; its sessions stay reachable from an older local
  haetty). No translation between versions. *Decision 18 (2026-12-05): the exact match stays; no range of versions (Rex's way).*
- **Drops.** A drop is the ssh child ending (exit 255 or EOF on its stdout) or, for a silent drop, no answer within
  the person's `ServerAlive` time. The remote sessions keep running. Each remote tab shows `connection lost ·
  reconnecting` (dim, one line, the P6 notice's place), the GUI retries with back-off (1 s, 2 s, 4 s … 30 s) while the
  window is open; a refusal that will not change (host key changed, authentication refused, version differs) stops
  retrying and says so; Enter retries at once. Reconnecting re-sends `Attach` for each remote tab: a full frame, so
  the screen is right at once. A tab whose program has ended, before or during the drop, is never started again: when
  the daemon still lists the session as ended, the tab attaches to it and shows the last screen and the exit code;
  when the session is gone, the tab stays as it was. *Decision 20 (2026-12-05):* a window that opens again (a restored tab set) reconnects
  its remote tabs by itself, without Enter; a host whose ssh asks for a password or OTP waits on that tab's line until
  the person answers there (haetty types nothing into ssh's prompt).
- **An application-level ping** (decision 4): with the person's config often having no `ServerAlive`, a silent drop
  (a laptop's Wi-Fi gone) is seen only by TCP after minutes. Option: the GUI sends a no-op query every 15 s on an idle
  bridge and calls the link lost after 45 s without any frame (no protocol change: `ListSessions` serves as the ping).
- **Install, only on the person's command:** `haetty remote install HOST` shows what it will do, and Enter does it:
  checks `ssh HOST uname -sm` (Linux x86_64 or Windows x86_64; anything else is refused with the reason; Windows was
  then left out by decision 7, and is designed again in §14.15), takes the
  release of the local haetty's version (the signed manifest and its asset, checked with PU's code locally), copies it
  with `ssh HOST 'cat > …'` into the remote's `~/.local/opt/haetty/<version>-<commit>/` and links
  `~/.local/bin/haetty` there only when no haetty is linked yet or the person passes `--activate`. Nothing runs with
  sudo; no daemon is stopped; a host with `ssh-host.NAME.daemon = no` (§14.13.1) is refused, as it is by the bridge.
  Per STAGES the remote gets the native-engine-only build (F4's native-only build, `--profile dist
  --no-default-features`: no libghostty, Linux 6.0 MB, −15 %); until a release carries that asset, the normal release
  asset (decision 6). The engine runs in the daemon, so a remote session's screen is made by the remote's engine.

## 14.9 Implementation stages and their tests

The test base for all of them: P6's isolated sshd (`scripts/e2e/ssh.sh`: non-root, 127.0.0.1, temporary port and
keys, `known_hosts`, `HOME` of the run folder) with a **second haetty instance** behind it as "the remote"
(`HAETTY_INSTANCE=remote`, its own socket, state, config and `HOME`, the same build). A drop is the sshd connection's
process ended by its PID (as P6's e2e does); delay is a small relay in `haetty-testkit` between the ssh child and the
GUI that holds each read for a set time (no `tc`, no root).

| Stage | Content | Tests | Size (estimate) |
|---|---|---|---|
| R0 | The decisions' protected parts: `via: Bridge` in `Hello`, the role rule of decision 1, `Create`'s environment from the bridge (protocol 25) | `tests/observe.rs` additions; a local variable absent in a bridged session | ~150 lines, protected |
| R1 | `haetty bridge [--observe]`; the client's transport over a child's stdio (`haetty-proto::transport`); version refusal | in-process bridge over a pipe pair (no ssh); isolated sshd: attach, input, a 2000-row firehose, `--observe` refusing `Control`, `Report` refused, version refusal text | ~500 lines, +20–40 KB |
| R2 | Remote tabs in the GUI: a host per tab, per-host connection, `connection lost · reconnecting`, back-off, reattach; tab sets with host; Hosts screen `Enter` on a host with haetty = a remote-daemon tab (DESIGN §2 change: the notice, the host mark) | e2e `remote.sh`: a shell and a fake claude in a remote tab; drop by PID → the remote session still runs (its PID alive, its output continues); reconnect → the same rows; a key typed during the drop never arrives; tab set restore reattaches | ~900 lines, reference frames |
| R3 | The queries of §14.6 (`ListTasks`, `ListConversations`, `GetToolset`, `GetGitDiff`, `GetLessons`, `GetTokens`); the GUI's file reads replaced by them, locally too | per query a daemon test (Observe denied for a hidden session, size caps); the sidebar of a remote fake-claude tab shows the remote's task, tools and diff, not the local ones (different fixtures on both sides) | ~1000 lines |
| R4 | The session browser across machines (§14.7); the last list first, then the answer, here and for R3's sidebar sections (16-fleet §16.6) | two daemons with different transcripts; rows with hosts; open → `--resume` on the right host; `as of` for a closed host | ~350 lines |
| R5 | `haetty remote install HOST` (§14.8) | against the isolated sshd with a fake `uname`: refusal for another architecture, the copy into the fake remote home, no link over an existing one without `--activate`, no daemon touched | ~350 lines |
| R6 | Measurements and Windows | keystroke-to-frame latency with `measure.sh` locally, through the bridge on loopback and with 20/80 ms relay delay (target: added latency ≤ the delay + 2 ms); bytes per second of a firehose and of an idle claude tab; Windows remote and Windows client to the PW list | a record |

R2 done 2026-12-05 ([history/2026-12-05-r2.md](../history/2026-12-05-r2.md); what it left for later is its "Left for later"). R3 done 2026-12-06 ([history/2026-12-06-r3.md](../history/2026-12-06-r3.md); R6 not with it). R1–R3 are each one session; R4–R5 fit one; R6 goes with R2 or R3. A release candidate after R2 (remote tabs usable)
and after R5. The one-hour soak (OPERATING) for R1 and R2: they change the daemon's per-client threads.

## 14.10 Sending work to another machine (added 2026-12-05, the person's second text)

The goal: start a worker in a remote daemon from the local window or command line — `haetty task new --host HOST`,
`haetty handoff --host HOST`, and the palette ("New task on host…") — and see it in the local sidebar's Workers with the
machine's name (dim, as in the tab bar); `haetty wait worker` and the worker's report (STATUS, §8.2) work as for a
local worker.

**How it runs.** Today `task new` makes the task in the calling process: `tasks::create` runs `git worktree add`
beside the repository, writes the record and the briefing into the state folder, then creates the session through a
short Control connection (§8.5). With `--host`, the same command runs **on the remote machine**: the local haetty runs
`ssh HOST haetty task new …` with the same arguments (the brief sent on stdin, not as a path), so the worktree, the
record, the briefing and the session are all the remote's, made by the remote's own code; the local side adds nothing
but the host. Decision 11 gives the other way (a daemon message). The remote haetty must be the same version (its
`--version` is read first; otherwise §14.8's refusal and `haetty remote install`).

**Where things are made.**

| What | Where | Why |
|---|---|---|
| worktree and branch | the remote, beside the remote repository (`--repo PATH` is a remote path; default: the remote's repository of the same name as the local one's top folder, refused if absent) | the worker runs there |
| task record, briefing | the remote's state folder | the remote daemon and its hooks update the record (report, state) |
| `handoff --host`'s summary | written by the sending session into **its** machine's `<state>/handoffs/`, as today; then sent on stdin to `ssh HOST haetty handoff --summary -`, which keeps it as `<remote state>/handoffs/<task>.md` | the receiving worker's first prompt is read on its machine |
| the worker's session | the remote daemon (detached, §8.5) | it survives drops |

**The remote repository missing, or at another commit.** The remote must already have the repository and the base
commit: `ssh HOST git -C PATH cat-file -e BASE^{commit}`. If not, nothing is made and the line says what is missing
(`pauli: ~/projects/x has no commit 1a2b3c4`); decision 12 is whether haetty offers the fetch command. haetty never
pushes, copies a repository, or changes a remote's branches by itself.

**Permission answers stay with the person at the window.** The remote worker's permission questions are held by the
remote daemon (§3.7, §14.5): it refuses input whose origin is not `Human` while the session asks. The origin travels
in every input message over the bridge. `Human` is set only by the GUI's input code for a key or click from an OS
input event in a window where that remote tab is open; everything a program sends — the local orchestrator, `haetty
send`, a message, a palette action, `task new` itself — is `Program`, locally and over SSH (`ssh HOST haetty send …`
reaches the remote daemon as a local Program sender there). So no local program can answer a remote tab's question
through haetty's code. As locally, this is the cooperative rule of §3.7, not a boundary against the user's own
processes: any process of the user that can log in to HOST could open its own bridge and claim `Human`. The tests keep
it true for haetty's code: no `Origin::Human` outside the GUI's input path (the existing source tests for the
orchestrator and messages, extended to the remote paths), and a Program paste to an asking remote session refused
through a bridge with 0 bytes delivered.

**During a drop the worker keeps working.** The session, claude and its hooks are the remote's; the report lands in the
remote record. The local Workers line shows the last known state with `· host unreachable`; on reconnect `ListTasks`
(§14.6) refreshes it. `haetty wait worker ID --host HOST` waits through the bridge; on a drop it keeps waiting and
reconnecting until its `--until` time ends (exit 124 as today), never reporting a state it did not read.

**Claude not logged in on the remote.** haetty moves no credentials (NORTH-STAR conditions; CLAUDE.md). A remote claude
without a login shows its own login screen in the worker's tab; the worker never finishes a turn, so its Workers line
stays at the start-up state (today's `no_report`, "open the tab") — the person opens the tab and logs in there, as with
the folder-trust question. R7 ran one real claude (2.1.346) in an isolated HOME without credentials: it starts with its
first-run theme picker ("Let's get started", before any login screen), no hook arrived, the Workers line stayed
`no_report`, no turn, no tokens (`scripts/e2e/real-claude-login.sh`, not in run-all). The line therefore cannot say "not
logged in" from hooks; haetty does not guess from the screen either.

**Hidden tabs and the observe rule.** The local GUI's bridge is Control (the person; §14.5), so it sees every remote
worker, as `haetty workers` sees every local one. A tool on `bridge --observe` or `haetty mcp` sees remote workers only
through the observe rule of decision 1: `ListTasks` is reduced exactly like `ListSessions` (a task of a session that is
not observable is left out, as P6 does for `mcp`'s `workers`). `observe-workers` is read from the remote's config, so a
remote worker is observable only if the remote is set so.

**Asks and messages across machines.** A remote worker's `HAETTY_COORDINATOR` names a session of the remote daemon only.
A worker made with `--host` from a local coordinator has none there, so its `haetty ask` goes to the person (the
sidebar's asks line, read through `GetMessages` over the bridge) — decision 13 offers a relay.

**Stages (after R1–R3; they use the bridge and `ListTasks`).**

| Stage | Content | Tests (no real remote: a second instance behind the isolated sshd, §14.9) | Size |
|---|---|---|---|
| R7 | `task new --host`, `handoff --host` (remote CLI over SSH, brief and summary on stdin), Workers with the host, `wait worker --host`, the palette entry; the missing-repository and missing-commit refusals | fake `claude` in the "remote" instance: the worktree and record appear in the remote run folder, none locally; Workers shows `host`; the report reaches the local Workers; drop by PID during the work → the fake keeps writing, the report is there after reconnect; a Program paste to the asking remote worker through the bridge → refused, 0 bytes; no commit → nothing made, the line names the commit; a real claude once without credentials (login screen, no turn) | ~600 lines |
| R8 | Redesigned by P10 as F1 ([16-fleet.md](16-fleet.md) §16.2; decisions 22–24); before it: decision 13 (b), asks and messages relayed between daemons through the GUI's bridge | two instances, an ask from the remote worker answered by the local coordinator; the relay stops when the GUI goes | ~400 lines |

## 14.11 Tailscale on the Hosts screen (added 2026-12-05, the person's second text)

P6 reads `tailscale status --json` only. The scope proposed here is what the **local `tailscale` command** can do;
nothing that needs the admin console or an API key.

**In scope.**
- Per device: online or not, Tailscale SSH or not, last seen (`ipnstate.PeerStatus`: `Online`, `sshHostKeys`,
  `LastSeen` — "only present if offline"; pkg.go.dev, tailscale.com/ipn/ipnstate, v1.106.4. Tailscale's docs document
  only `Peer` and `Peer[].Relay` and say the JSON format is "subject to change", kb/1080).
- This machine's state from `BackendState` (`NeedsLogin`, `NeedsMachineAuth`, `Stopped`, `Starting`, `Running`; same
  source) — one dim line at the top of the Hosts screen.
- Connect and disconnect: `tailscale up`, `tailscale down`.
- Exit node: the devices that can be one (`ExitNodeOption`; `tailscale exit-node list`, kb/1080), the current one
  (`ExitNode`), choose with `tailscale set --exit-node=NAME`, none with `--exit-node=` (installed 1.104.5's `set --help`:
  "IP, base name, or auto:any …, or empty string to not use an exit node").
- `tailscale ping HOST` on a device row: the answer (direct or relayed, the time) in the row's place.

**Not done (written down so it stays so):** device approval, ACL edits, key expiry, tags and anything else of the admin
console or the API (kb/1103: exit nodes are "approved in the admin console"; key expiry on the Machines page, kb/1031;
ACLs through the console, GitOps or the API, kb/1018; API keys are made by Owner, Admin, IT admin or Network admin,
kb/1101). haetty handles no credentials (NORTH-STAR); `tailscale up` that needs a login prints Tailscale's own login
URL in the tab — the person opens it.

**Privileges (sources; "not stated" where the official docs do not say).**

| Command | Linux: root needed? | Windows: Administrator? | Sources |
|---|---|---|---|
| `status`, `status --json` | shown without `sudo` | not stated | kb/1031 (`tailscale status` without sudo); P6 runs it as the user |
| `ping HOST` | not stated | not stated | kb/1080 |
| `exit-node list` | not stated | not stated | kb/1080 |
| `up`, `down` | shown with `sudo` (`sudo tailscale up`); without root possible for the **operator**: "Unix username to allow to operate on tailscaled without sudo" | not stated; with unattended mode "the Windows account that activated it owns the Tailscale configuration … other users cannot … make configuration changes" | kb/1031; installed 1.104.5 `tailscale set --help`; tailscale.com/docs/how-to/run-unattended |
| `set --exit-node=…` | shown with `sudo`; operator as above | not stated; the docs use the tray menu | tailscale.com/docs/features/exit-nodes/use; `set --help` |
| `set --operator=$USER` (once) | needs root (it is what lifts the need) | — (Unix only) | kb/1241: `--operator` "Provide a Unix username other than root to operate tailscaled. The operator can manage Serve and Funnel port targets, but serving a file, directory, or Unix socket still requires root." |

The docs do not list which subcommands an operator may run; the CLI's own help says "without sudo" in general. haetty
does not find out by trying a change; decision 14 picks the way.

**Ways to run a command that may need elevation** (decision 14):
- (a) **Shown, Enter runs it in a new tab** (as `haetty mcp install`): the tab shows the exact command (`tailscale up`, or
  `sudo tailscale up` when the screen's last attempt said "access denied"/needs root); a `sudo` password or a Windows
  UAC prompt is answered by the person in that tab or dialog, never by haetty; the Hosts screen re-reads `status` when
  the tab's command ends.
- (b) Run directly from the screen (no tab); on a permission error show the error and the command to run elevated.
- (c) Read-only only (status, ping); change commands shown for copying.

**Linux and Windows.**
- Finding the command: Linux `tailscale` on `PATH` (P6). Windows: `tailscale.exe` on `PATH`, else
  `%ProgramFiles%\Tailscale\tailscale.exe` (the only path in the docs is that one, in the unattended-mode page's example;
  the install page names none — Windows unverified, PW list).
- The service: Linux `tailscaled`, "typically … a systemd service" (kb/1278); Windows a service named "Tailscale"
  (kb/1278, `net stop Tailscale` / `net start Tailscale`). haetty reads its state only through `tailscale status
  --json`'s `BackendState`; when the command cannot reach the daemon, the line says `tailscaled not running` (Linux) /
  `Tailscale service not running` (Windows; `tailscale: in use by another account` when another account uses the service) and shows the start command for the person (`sudo systemctl start
  tailscaled`; `net start Tailscale` in an elevated prompt) — never run by haetty. `sc query` / `systemctl is-active`
  are not needed.
- `--operator` is a Unix user name: on Windows there is no operator setting in the docs.

**Stage.**

| Stage | Content | Tests | Size |
|---|---|---|---|
| T1 | The Hosts screen's Tailscale line, online / SSH / last seen columns, `p` ping, `x` exit node (a small list), `u` up / down, per decision 14; DESIGN §2 change (the line, the columns, the keys: the person approves) | fake `tailscale` (records its arguments, answers JSON with each `BackendState`, offline peers with `LastSeen`, an "access denied" reply): the right command in the new tab, nothing run without Enter, `status` re-read after the tab ends, no admin-console command anywhere; reference frames; Windows paths to the PW list | ~450 lines |

## 14.12 What the person decides (P7)

Items 22–28 (P10: messages between machines, the Fleet screen, choosing a machine, processes) are in
[16-fleet.md](16-fleet.md) §16.7.

Numbered with P8's in [15-delegation.md](15-delegation.md) §15.6 as one list: P7's are 1–6 and 11–17, P8's 7–10.

1. *Decided 2026-12-05: (c): the daemon reduces only Observe connections that came in through a bridge.* **Who applies the observe rule to `ListSessions`** (from the PW3 merge, 2026-12-03). Today the daemon answers
   every role with every session; `ObserverClient` reduces hidden sessions. Options: (a) as now; (b) the daemon
   reduces for every Observe connection, haetty's local commands (`status`, `workers`, `wait worker`, `agents`,
   `sessions`) then need a Control connection or a new local-only query; (c) the daemon reduces for Observe
   connections that came through a bridge (`via: Bridge`, set by the bridge, not the client), local Observe as now.
   **Recommendation: (c)** — the boundary sits where the remote party enters, the local commands are untouched, and a
   tool behind `bridge --observe` or `haetty mcp` over SSH sees no hidden session's folder or title. Stages: R0 (with
   `tests/observe.rs`), then R1.
2. *Decided 2026-12-05: (A): `ssh HOST haetty bridge`.* **The channel**: (A) `ssh HOST haetty bridge`, (B) socket forwarding. **Recommendation: (A)** (§14.4). Stages R1, R2.
3. *Decided 2026-12-05: (i): `bridge` carries Control and Observe, `bridge --observe` Observe only, Report never.* **What a bridge may carry**: (i) `bridge` = Control and Observe, `bridge --observe` = Observe only, Report never
   (the recommendation); (ii) Observe only through any bridge (remote tabs then cannot type: P7's goal is not met);
   (iii) a new role `Remote` between Control and Observe (input yes, `Close`, `SetObservable` and messages no).
   **Recommendation: (i)**: the person's own login can do everything there anyway; (iii) adds a role to keep in step
   for no boundary gained. Protected: §3.7. Stage R0.
4. *Decided 2026-12-05: (b): the GUI's 15 s query, lost after 45 s without an answer.* **A ping for silent drops**: (a) only the person's `ServerAlive` (P6's rule; silent drops may take minutes);
   (b) the GUI's 15 s no-op query, lost after 45 s (no protocol change). **Recommendation: (b)**, the person's ssh
   options stay untouched. Stage R2.
5. *Decided 2026-12-05: (a): the last list with `as of`.* **The session browser for hosts not connected**: (a) the last list with `as of` (no connection opened); (b) open a
   bridge to every host with haetty when the browser opens (costs a login per host; a password host would ask).
   **Recommendation: (a)**. Stage R4.
6. *Decided 2026-12-05: (a): the normal release asset of the same version.* **The build a remote gets**: (a) the normal release asset of the same version; (b) a native-engine-only asset
   (STAGES' wording; F4's native-only build, smaller, no libghostty), which the release then has to carry (release.sh and
   the manifest change; the person signs one more file). **Recommendation: (a) first, (b) when the default engine
   question (on hold) is decided** — a remote with a different engine than the local window would show the same
   session differently from a local one only in the engine's known differences, but the release work of (b) is the
   person's each time. Stage R5.

Added with the person's second text (2026-12-05; §14.10, §14.11):

11. *Decided 2026-12-05: (a): the remote's own command line over ssh.* **How a task is made on another machine**: (a) the remote's own CLI over SSH (`ssh HOST haetty task new …`, the
    brief on stdin; no protocol change); (b) a new daemon message `CreateTask`, so the remote daemon makes the
    worktree and the record (task making moves from the CLI into the daemon, a protocol version, `git` run by the
    daemon). **Recommendation: (a)** — the same code makes local and remote tasks, and the daemon stays free of `git`.
    Stage R7.
12. *Decided 2026-12-05: (a): refuse and show the fetch command.* **The remote repository lacks the base commit**: (a) refuse, and show the fetch command for that host (`git -C PATH
    fetch`, Enter runs it in a new tab on that host, then `task new` is tried again by the person); (b) refuse with the
    line only; (c) haetty pushes or copies the commit (not proposed: haetty never pushes by itself). **Recommendation:
    (a)**. Stage R7.
13. *Decided 2026-12-05: (a): not in the first step.* **Asks and messages between machines** (a remote worker's `haetty ask` to a local coordinator): (a) not in the first
    step — the ask goes to the person through the sidebar's asks line; (b) relayed through the GUI's bridge while a
    window is connected (stage R8). **Recommendation: (a)** first, (b) after R7 has been used.
14. *Decided 2026-12-05: (a): shown, Enter runs it in a new tab; the scope of §14.11.* **Tailscale on the Hosts screen**: the scope of §14.11 (status columns, up/down, exit node, ping; nothing of the
    admin console), and how a change runs: (a) shown, Enter runs it in a new tab (a `sudo` or UAC prompt answered by the
    person there); (b) run directly, the error and the elevated command shown on failure; (c) read-only only.
    **Recommendation: (a)** — the same pattern as `haetty mcp install`, haetty never answers a password prompt, and it
    works whether or not the person set `--operator`. Stage T1 (independent of R0–R8; it can come first).

Added with the person's third and fourth texts (2026-12-05; §14.13, independent of R0–R8):

15. *Decided 2026-12-05: (d): not now; after the remote daemon has been used the person decides again, starting from (a). No J stage is in the order.* **Compute jobs on other machines, and when**: (a) seeing only (J1, J2); (b) starting jobs as well (J1–J4); (c) the
    remote daemon owns them, on `daemon = yes` hosts only (J5 after R2); **(d) not now — after P7's remote daemon is in
    use**, then decide between (a) and (b); or **not done** (haetty stays a terminal; the person keeps using `ssh`,
    `qstat`/`squeue` and `tmux` in a tab). **Recommendation: (d), then (a)** — the person says it is not urgent, the
    adapters wait for the sites' real output anyway, and (a) covers the use (Claude Code submits with its own Bash tool
    and its own permission question, then `haetty job wait` and `job log`) while haetty starts and cancels nothing and
    keeps no job records. (b) adds a submit surface that duplicates `ssh HOST qsub`; (c) helps only on the person's own
    machines. "Not done" is a fair choice: none of the four points asks for it. Files: no transfer in any option.
16. *Decided 2026-12-05: (ii), written down as the answer for when item 15 is reopened.* **Reusing one login for reads (OTP hosts)**: (i) only the person's own `ControlMaster` — on hosts without one, reads
    are off (a read must never log in); (ii) the person's own where set, otherwise haetty's own master per host, started
    only by the person in a tab, with `-o ControlMaster/ControlPath/ControlPersist` on haetty's commands and
    `-O check` + `BatchMode` before every read (§14.13.3; an exception to P6's "no `-o` the person did not set", for
    job reads only); (iii) a new connection per read (not workable with OTP; rejected). **Recommendation: (ii)**. Stage
    J1.
17. *Decided 2026-12-05: (a): default `no`; the person writes `yes` for pauli and dirac.* **`ssh-host.NAME.daemon`** (which hosts may ever run `haetty bridge` or a remote install): (a) default `no`, the
    person sets `yes` for pauli and dirac (recommended: nothing of haetty is ever started on an HPC login node by
    mistake); (b) default `yes`, `no` set for each HPC host. Stage R1 (the bridge honours it) and J1 (the Hosts mark).

Added with R0·R1 (its record's "What the person decides"; Rex research, [upstream/rex-program-status.md](../upstream/rex-program-status.md)):

18. *Decided 2026-12-05: keep the exact match.* **Versions**: the exact protocol match of §14.8, or a range (Rex's way).
19. *Decided 2026-12-05: after R6's measurements.* **Compressing frames over a bridge.**
20. *Decided 2026-12-05: reconnect by itself; a password or OTP host waits on its line.* **A window that opens again**:
    remote tabs reconnect by themselves (§14.8, "Drops") or wait for Enter (Rex's Windows client).
21. *Decided 2026-12-05: done, as stage T1·P-R1 after R2.* **P-R1**: OSC 7501 marks for SSH tabs of hosts without the
    remote daemon; the conditions are in STAGES.md "R, T and D".

After the decisions: R0 → R1 → R2 (candidate) → R3 → R4·R5 (candidate) → R6 → R7 (→ R8); T1 at any point; J-stages
as decision 15 says (independent of the R-stages); in HANDOFF's order where the person puts them.

**The order the person set (2026-12-05; P-R1 added with decision 21):** PA → R0·R1 → R2 → T1·P-R1 → R3 → R4·R5 → R6 → R7 → D1 → P9 → PW. R8, D2 and the
J stages are not in it. The common rules and the approvals given in advance: STAGES.md, "PQ", "R, T and D".

## 14.13 Compute jobs on other machines (added 2026-12-05, the person's third and fourth texts)

Separate from §14.10 (Claude Code workers) and **independent of P7's remote daemon**: nothing here waits for R0–R8 except
option (c), and (c) applies only to the person's own machines. Not urgent (the person); the order of its stages is the
person's choice (decision 15).

The use: long computations (DFT, MD, training) on research workstations, servers and HPC clusters, left running across
drops, their state and logs seen in haetty; also a Claude Code session that starts a job, waits for its end and reads
the result.

**Where it stands against the north star, plainly.** None of NORTH-STAR's four points names compute jobs. It touches
point 2 (machines reached over SSH and Tailscale) and point 3 only where a Claude Code session starts and waits for a
job. haetty is a light terminal made for Claude Code; a job manager (scheduler formats, job records, polling, file
transfer) is a different product, and every step from (a) to (c) below pulls haetty further towards it: more code to
keep (scheduler formats that differ per site and version), background work while the person is not looking, and a
second command surface beside `ssh`. The person decides whether it belongs here at all (decision 15 has "not now" and
"not done").

### 14.13.1 The person's path and its conditions (the fourth text)

- **Path**: kramers → Tailscale → pauli or dirac → an HPC login node (NUS's Atlas and Vanda, and NSCC); later possibly
  another institution's (GIST). Several `ProxyJump` steps are assumed.
- **No resident process on HPC login nodes** (assumed): option (c) is excluded there. A per-host setting
  `ssh-host.NAME.daemon = no | yes` (default **no**) says whether haetty may ever run `haetty bridge` or `haetty remote
  install` on that host; with `no` the Hosts screen shows the host as `ssh only`, and nothing but the person's own
  commands and the job reads of §14.13.4 runs there. P7's remote daemon is for the person's own machines (pauli, dirac)
  only, by `daemon = yes`.
- **Extra authentication (OTP and the like)** is assumed: haetty automates no authentication and stores nothing of it.
  A job read must therefore never start a new login: §14.13.3.
- **Reads are rare and gentle**: a long default interval (minutes), only while a window is visible, switchable off per
  host; no load on login nodes worth noticing.
- **The scheduler per host by setting** (`pbs`, `slurm`, `plain`); the sites' real output formats come from the person
  just before implementation, so the design fixes the **adapter boundary** where formats may differ (§14.13.5).

### 14.13.2 Jump hosts

- haetty's SSH tabs already follow the person's `ProxyJump`: P6's `haetty ssh` and the Hosts screen run `ssh -t -- HOST
  COMMAND` and nothing else (`hosts.rs` builds exactly `-t`, `--`, the host, the remote command; its test allows no
  option but `-t` and the test-only `-F`), so `ssh` reads `ProxyJump` from the person's config. Job reads do the same:
  `ssh [haetty's reuse options, §14.13.3] -- HOST 'COMMANDS'`, no `-J`.
- ssh_config(5) (OpenSSH 10.2 here): `ProxyJump` "Multiple proxies may be separated by comma characters and will be
  visited sequentially"; "the configuration for the destination host (either supplied via the command-line or the
  configuration file) is not generally applied to jump hosts. ~/.ssh/config should be used if specific configuration is
  required for jump hosts." So an `-o` that haetty adds applies to the last hop only; the jumps stay as the person's
  config says.
- The Hosts screen shows the chain: `ssh -G HOST` prints `proxyjump a,b` (checked here with `-J a,b`; P6 reads `ssh -G`
  already and would add this key), shown dim as `via pauli`. If a jump host is a Tailscale device that `tailscale
  status` reports offline, the row says `via pauli (offline)` before anything is tried.
- **A jump host that is down**: ssh exits 255 and prints the jump's error first, e.g. `ssh: connect to host 127.0.0.1
  port 1: Connection refused` then `Connection closed by UNKNOWN port 65535` (run here with `-J 127.0.0.1:1`). The tab
  keeps P6's `connection lost · Enter to reconnect`; a job read marks the host `unreachable (via pauli?)` when the jump
  host is known offline, else `unreachable`, and keeps the last read with its time. The last line of ssh's own error is
  shown, nothing else is guessed.

### 14.13.3 Logging in once and reusing the connection

ssh_config(5): `ControlMaster yes` listens on `ControlPath`; other sessions with `ControlMaster no` (the default) reuse
it, "but will fall back to connecting normally if the control socket does not exist, or is not listening";
`ControlPersist` keeps the master "in the background … after the initial client connection has been closed" and, with a
time, ends it after that long idle with no clients; `ControlPath` should "include at least %h, %p, and %r (or
alternatively %C) and be placed in a directory that is not writable by other users"; command-line options take
precedence over config files. `BatchMode yes` disables "user interaction such as password prompts". `ssh -O check`
checks that the master runs: without one it exits 255 with `Control socket connect(PATH): No such file or directory`
and touches no network (run here).

The design, without editing the person's ssh config:
- **If the person's config already multiplexes the host** (`ssh -G HOST` shows a `controlpath` other than `none` and
  `controlmaster` not `false`), haetty adds nothing and uses theirs.
- **Otherwise haetty's own master per host**, used only for job reads and only where the person turned reads on:
  `ControlPath=<runtime dir>/haetty/ssh/cm-%C` (the runtime folder is already 0700 and checked, §3.5; `%C` is a hash, so
  the path stays under the Unix socket length limit).
- **The login is the person's**: the master is started only from a tab — "Log in for job reads" on the host's row opens
  a tab running `ssh -o ControlMaster=yes -o ControlPersist=<ssh-host.NAME.persist, default 8h> -o ControlPath=… HOST`,
  where the person answers the password or OTP; closing the tab leaves the master in the background until its idle
  time ends or the site's sshd ends it.
- **A read never logs in**: first `ssh -O check` with that ControlPath; only if the master runs, the read runs with
  `-o ControlMaster=no -o ControlPath=… -o BatchMode=yes`. Without `-O check`, `ControlMaster=no` would fall back to a
  fresh connection — on an OTP host an authentication attempt per read (and possibly a lockout). If the check fails,
  the host's Jobs line says dim `login expired · Enter to log in` (no pop-up, no sound; §2) and reads stop until the
  person logs in again.
- `ssh -O exit` ends a master on "Log out" or when the setting is turned off; haetty lists the masters it made (its
  sockets) and never touches the person's own.
- This is the one place haetty adds `-o` to an ssh command line, and only for its own reads — an exception to P6's rule
  that the person approves (decision 16).

### 14.13.4 How often

- Default `job-host.NAME.poll = 10m`; `off` stops reads for that host (default `off` until the person sets a scheduler).
  `r` on the host's row reads once at once.
- Only while a haetty window is visible (not minimised or fully covered, as the window system tells winit) and shows
  the Jobs section or the Hosts screen, or while a `haetty job wait` runs (its own `--every`, minimum 1 minute).
- One ssh call per read and host, all commands in it (`squeue --me …; sacct …` or `qstat …`), only the person's own
  jobs (Slurm `--me`/`-u $USER`, PBS `-u $USER`). No read with every window closed.

### 14.13.5 The adapter boundary

Each scheduler is an adapter with one input (the text of one read) and one output; every place a site may differ is
inside it:

| Field | Kept as | Notes |
|---|---|---|
| job id | the site's string, opaque | `123`, `123_4` (array), `123;cluster`, `1234.server`, `1234[].server` — never parsed into a number |
| name | string | the person's or the scheduler's name only (§14.13.6) |
| state | the site's word, plus a class: `queued`, `running`, `held`, `ended`, `failed`, `unknown` | the word → class table per adapter and site; an unknown word is shown as it is, class `unknown` |
| queue / partition | string or none | |
| time left / used | the site's text, plus seconds when parsed | `1-02:03:04`, `02:03:04`, `walltime` minus used; unparsed text shown as it is |
| exit code | number or none | Slurm `ExitCode` `code:signal`, PBS `Exit_status`; none → `exit unknown` |
| output file | path or none | for `job log` |

The person's pasted examples (Atlas, Vanda, NSCC; later GIST) become the adapter's test files, one folder per site,
with user names and project codes replaced. A new site is a setting and a fixture folder, not new code, unless its
format is new.

### 14.13.6 Rules for every option

- **Per host, by setting**: `job-host.NAME.scheduler = slurm | pbs | torque | plain | none` (default `none`: nothing is
  read). Finding out what a host has is only done when the person asks: `haetty job detect HOST` runs one `ssh HOST
  'command -v sbatch squeue sacct qsub qstat systemd-run tmux'` (through the master if one runs) and prints the line to
  put in the config; it writes nothing.
- **Credentials**: SSH authentication is ssh's and the agent's. haetty reads or stores no password, OTP, key, or
  scheduler account data.
- **No command line or script in any log**: the event log and haetty's logs get host, job id, scheduler, state, exit
  code and times only — the same kind of defect as `3a34d1f` (a tab name taken from a program's title: a command line
  can hold a secret). A job is shown by the name the person gave (`--name`) or the scheduler's job name, never by its
  command.
- **Who may start a job**: only the person in a window, and a program running haetty's CLI — which includes Claude
  Code's own Bash tool, whose permission question is Claude Code's and which haetty never answers. Not `haetty mcp`,
  not an Observe connection, not a message or a delegate (P8): those never start or cancel jobs.
- **Files**: no transfer. haetty shows the `rsync -a SRC HOST:DIR` (or `scp`) command, Enter runs it in a new tab;
  another way (a `--sync DIR` that runs rsync itself) is possible but not proposed (large data, partial copies, and one
  more thing haetty would own).
- **Windows**: a Windows haetty uses `ssh.exe` exactly like `ssh` (P6); the jobs are on the Linux side. Whether
  Windows' OpenSSH supports `ControlMaster` is not checked here (PW list); without it, reads on an OTP host are off on
  Windows. A Windows remote without a scheduler is not covered (no `systemd-run`; Task Scheduler and `Start-Process`
  are out of scope).

### 14.13.7 Research (sources; nothing was connected to; the person's machines and the sites were not looked at)

| Topic | Fact | Source |
|---|---|---|
| Slurm submit | `sbatch --parsable`: only the job id, and the cluster name if present, separated by `;`; sbatch returns once the controller gave an id (the job may still be pending) | slurm.schedmd.com/sbatch.html (26.11) |
| Slurm JSON | `sacct`, `squeue`, `sinfo` "Add --json and --yaml arguments" in **21.08** (21.08.0rc2); 23.02: "New data_parser interface with v0.0.39 plugin", `--json` through `openapi/v0.0.39`; today `--json[=data_parser]` on squeue, sacct, scontrol ("not available for every command") | SchedMD/slurm NEWS and RELEASE_NOTES at tags `slurm-21-08-1-1`, `slurm-23-02-0-1` (via jsDelivr); squeue.html, sacct.html, scontrol.html |
| Slurm text | `squeue -o` with `%i` id, `%T` state, `%r` reason; `sacct --parsable2` "'\|' delimited without a '\|' at the end", fields by `--format` | squeue.html, sacct.html |
| Slurm exit code | sacct `ExitCode` = code, then after the colon the signal that ended it | sacct.html |
| Slurm after the end | squeue shows pending, running, completing by default; a finished job's record leaves slurmctld after `MinJobAge` (default 300 s); `sacct` needs accounting, and `AccountingStorageType` is unset by default (no records) | squeue.html, slurm.conf.html, sacct.html |
| Slurm cancel | `scancel`: SIGCONT, SIGTERM, after `KillWait` SIGKILL | scancel.html |
| Slurm and logout | a batch job surviving the submitting SSH session: not stated on these pages (it runs under slurmd, not the login) | — |
| PBS (OpenPBS) | `qstat -f -F json` ("Prints output in JSON format", preceded by timestamp, version, server); `-x` shows finished and moved jobs too; `qsub` prints `<sequence number>.<server name>`; job attribute `Exit_status` ("Set to zero for successful execution"); server `job_history_enable` default **False**, `job_history_duration` default two weeks | openpbs/openpbs `doc/man1/qstat.1B`, `qsub.1B`, `qdel.1B`, `pbs_job_attributes.7B`, `pbs_server_attributes.7B` (master, via jsDelivr); openpbs.org failed (TLS certificate) |
| Torque | `qstat` has no JSON; 6.1.2 has `--xml` ("Same as -a, but the output has an XML-like format"), 6.1.1 not; `-c` hides completed jobs; `keep_completed` not read | docs.adaptivecomputing.com torque 6-1-2 and 6-1-1 `qstat.htm` |
| No scheduler: systemd | `systemd-run --user --unit=NAME -p …`: "a clean and detached execution environment"; successful units are unloaded at once unless `-r`/`--remain-after-exit`; `ExecMainStatus`, `Result`, `ActiveState` are unit properties (`systemctl --user show -p …`); logs `journalctl --user-unit=NAME` | freedesktop.org systemd-run.html, systemctl.html; `org.freedesktop.systemd1(5)` (systemd 259 here) |
| Lingering | `loginctl enable-linger`: "a user manager is spawned for the user at boot and kept around after logouts"; without it the user manager and its units end after the last session | freedesktop.org loginctl.html |
| Logout and plain processes | logind `KillUserProcesses=`: when true, the session scope and everything in it is killed at logout, which "will break tools like screen(1) and tmux(1), unless they are moved out of the session scope"; the default is a build choice: Ubuntu 26.04's systemd 259 page and `/etc/systemd/logind.conf` say "no", the upstream page read by the fetch agent said yes | `man logind.conf` (systemd 259); freedesktop.org logind.conf.html |
| setsid, nohup | `setsid` runs a program in a new session (`-w` returns its status); `nohup` ignores hangup; neither records the exit status anywhere | man7.org setsid.1, nohup.1 |
| tmux | sessions survive disconnection and detach; the server ends when all sessions are killed | tmux.1 |
| SSH | `ProxyJump`, `ControlMaster`, `ControlPath`, `ControlPersist`, `BatchMode` as quoted in §14.13.2–3; `-O check`, `-O exit` | `man ssh_config`, `man ssh` (OpenSSH 10.2p1 here); man.openbsd.org/ssh_config; runs here with `-F /dev/null` (no config of the person's read) |

### 14.13.8 The options

**(a) Seeing only.** Jobs started by the person in a remote tab, or by Claude Code with its Bash tool (`ssh atlas qsub
run.pbs`), are read with the scheduler's status commands (§14.13.4–5) and shown: a **Jobs** section in the sidebar
(DESIGN §2 change) and a running-job count on the Hosts screen's row; a finished job gets its end mark. No submitting,
no cancelling.
- Read commands for a Claude Code session: `haetty jobs [--host H] [--json]` (the last read, no new ssh), `haetty job
  wait ID --host H [--until CLASSES] [--timeout T]` (exit 0, 124, 1 as `wait worker`), `haetty job log ID --host H
  [--tail N]` (the adapter's output path, `ssh HOST tail -n N PATH` through the master). A Claude Code Bash call is
  limited in time (its timeout's maximum is 600 000 ms, 10 minutes, per the Bash tool's description in Claude Code
  here; background commands are not limited), so a long wait runs as a background command.
- The end and its exit code: Slurm `ExitCode` while slurmctld still has the job (`MinJobAge`, 300 s by default) or from
  `sacct` with accounting; PBS `Exit_status` with `job_history_enable` (default off); otherwise `ended · exit unknown`
  (never guessed). `plain`: the person's `systemd-run --user` units whose name matches `job-host.NAME.units`; status
  kept only with `RemainAfterExit` or a failed unit.
- MCP: `jobs` and `job_log` as read-only tools **from what haetty last read** (no ssh on a remote party's request).
- Protected areas: none of the list; DESIGN §2 for the section and the Hosts row marks. Size about 900 lines (one
  adapter, the connection reuse, the section), about 250 per further adapter.

**(b) Starting jobs as well.** `haetty job submit --host HOST [--scheduler slurm|pbs|plain] [--name N] [--dir D] --
COMMAND…`, `haetty job list`, `job log`, `job wait`, `job cancel ID`. The record (host, folder, job id, scheduler,
name, start, end, exit code) is local (`<state>/jobs/`); the remote has only what the scheduler or systemd keeps. No
haetty on the remote (ssh only; through the master on OTP hosts — without a live master, submit says `log in first`).
- Slurm `sbatch --parsable`, PBS `qsub` (the person's script, not edited). `plain`: `systemd-run --user
  --unit=haetty-job-ID -p RemainAfterExit=yes --working-directory=D -p StandardOutput=append:D/haetty-job-ID.log …`;
  if lingering is off, the submit says the unit ends at the last logout and shows `loginctl enable-linger` for the
  person; without a user manager `setsid nohup sh -c 'COMMAND; echo $? > D/.haetty-job-ID.exit'` (the only way the
  exit status is kept). `plain` is for the person's own machines; HPC login nodes take jobs through their scheduler.
- Claude Code: `haetty job submit` from its Bash tool (Claude Code asks the person), then `job wait`; or `--notify`:
  one message to the submitting session when the job ends, through PT's queue and its rules — a new sender in a
  protected area, so its own approval.
- Size about 1 600 lines with (a); protected: only `--notify`.

**(c) The remote daemon owns the job** — only on hosts with `daemon = yes` (pauli, dirac), never on HPC login nodes.
P7's remote daemon keeps a `plain` job as a session (output kept, reattach, the end noticed at once). Needs R0–R2 and
`haetty remote install`; touches the daemon's session lifetime and the protocol. Size about 1 500 lines
after R2. For HPC jobs it adds nothing: their state still comes from the scheduler over ssh.

### 14.13.9 Stages and tests (independent of R0–R8; J5 only after R2)

No real cluster: P6's isolated sshd, with a `ProxyJump` chain of two isolated sshds (the first as "pauli"), fake
`sbatch`/`squeue`/`sacct`/`scontrol`/`qsub`/`qstat` scripts answering recorded output for each state (and, before
implementation, the person's site examples as fixtures), a keyboard-interactive login on the test sshd standing in for
an OTP prompt, and for `plain` the real `systemd-run --user` of the test's user manager with unique unit names
(`haetty-test-<pid>-N`), stopped and reset by those names at the end.

| Stage | Option | Content | Tests | Size |
|---|---|---|---|---|
| J1 | (a) | settings (`scheduler`, `poll`, `daemon`, `persist`), `job detect`, the master and its states (§14.13.3), one adapter from the person's examples, `jobs`, `job wait`, `job log`, Jobs section, Hosts marks (`ssh only`, `via …`, `login expired`) | a read with no master makes no connection (the test sshd's log has no attempt); the login in a tab, reads through the master, `login expired` when it ends; the jump chain followed and a stopped jump host shown; every state from the fixtures; `exit unknown`; no read with all windows closed or the window minimised; a command line with a fake secret never in any log; mcp makes no ssh | ~900 |
| J2 | (a) | the other adapters (Slurm/PBS/Torque/`plain`, whichever J1 did not) | fixtures per site; the real `systemd-run --user` unit read | ~250 each |
| J3 | (b) | `job submit`, `list`, `cancel`, local records, `plain` with and without lingering | submit through the jump chain and the master; `log in first` without one; cancel; a `plain` job survives the ssh connection ended by its PID; the exit file read | ~700 |
| J4 | (b) | `--notify` (protected, own approval) | `tests/messages.rs` style: one paste after the end, none during a question | ~150 |
| J5 | (c) | jobs in the remote daemon, `daemon = yes` hosts only (after R2) | two instances; a `plain` job as a session survives a drop and reattaches; refused on a `daemon = no` host (the one-hour soak only with a major release's candidate, OPERATING) | ~1 500 |

Windows: J1–J3 with `ssh.exe` to the Linux sshd of the PW machine, and whether its OpenSSH multiplexes — PW list.

## 14.14 TS: the daemon on the tailnet (added 2026-12-12, the person's decision of 2026-12-08; decision 33)

The person (2026-12-08): "Tailscale은 포함하는게 좋을 것으로 보임. 결국 많은 기기들을 tailscale로 접속하고 있기 때문에"
("Including Tailscale looks good, since in the end many machines are reached through Tailscale").

Stage **TS**. Order: R4·R5 → R6 → R7 → **TS** → TM → FL → R8 → AD. TS starts only after the person has read this
section and given TS-1…TS-4 (§14.14.9).

### 14.14.1 What changes

Today a window reaches a remote daemon only through `ssh HOST haetty bridge` (§14.4). With TS, a remote daemon can
also accept the window's connection **directly on that machine's tailnet address**. It asks the installed `tailscaled`
who the peer is (the LocalAPI `whois`) and accepts only the person's own devices. Nothing of Tailscale is built into
haetty: no Go runtime, no auth key, no login. haetty uses `tailscaled` as installed, as T1 uses the `tailscale` command
(§14.11).

What it gives:
- A Windows remote without an OpenSSH server. The Tailscale SSH *server* does not exist on Windows (§14.14.2), so
  today a Windows remote needs OpenSSH server for the bridge.
- No ssh login per host for machines already on the tailnet: no password or OTP prompt, no `ControlMaster`.
- ssh stays as it is: the fallback, and the only way for hosts without TS (HPC login nodes, hosts off the tailnet).

### 14.14.2 Research (sources; nothing was connected to; no `tailscale` or `tailscaled` command was run)

Source code: github.com/tailscale/tailscale at tag `v1.106.5` (published 2026-12-11; files read through
raw.githubusercontent.com). Docs: tailscale.com, with each page's "Last validated" date.

| Topic | Fact | Source |
|---|---|---|
| whois endpoint | `GET /localapi/v0/whois?addr=IP:PORT` (also a bare IP, or `nodekey:…`); 404 "no match for IP:port" when the address is unknown. Host header must be empty or `local-tailscaled.sock`; a request with `Referer` or `Origin` is refused | `ipn/localapi/localapi.go` (`serveWhoIsWithBackend`, `ServeHTTP`, `validHost`); `client/tailscale/apitype` (`LocalAPIHost`) |
| API stability | `Client.WhoIs` and `Client.Status`: "API maturity: this is considered a stable API". Other LocalAPI methods are unstable unless marked | `client/local/local.go` |
| whois permission | whois and status need only `PermitRead` | `localapi.go` (`serveWhoIsWithBackend`, `serveStatus`) |
| Linux: who gets `PermitRead` | `actor.Permissions`: any Unix-socket connection gets read = true; write only for root, the uid tailscaled runs as, or the operator (`IsReadonlyConn`) | `ipn/ipnserver/server.go`, `ipn/ipnauth/ipnauth.go` |
| Linux socket | Mode `0666` on platforms with peer credentials (Linux, macOS, FreeBSD, …); else `0600`. Default path `/var/run/tailscale/tailscaled.sock`; the packaged systemd unit passes `--socket=/run/tailscale/tailscaled.sock`, `RuntimeDirectoryMode=0755` | `safesocket/unixsocket.go` (`socketPermissionsForOS`); `paths/paths.go` (`DefaultTailscaledSocket`); `cmd/tailscaled/tailscaled.service` |
| Result for Linux | Any local user may query whois and status without root or operator rights | the three rows above |
| Windows pipe | `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled`. SDDL `D:P(A;;GWGR;;;BU)(A;;GWGR;;;SY)`: read and write for Built-in Users and SYSTEM | `paths/paths.go` (`WindowsProtectedPipePrefix`); `safesocket/pipe_windows.go` (`windowsSDDL`) |
| Windows: who may use it | `Permissions` gives read and write to every client that may connect. A client is refused ("Tailscale already in use by …", or "running in server mode") when its Windows user differs from the user currently using tailscaled. SYSTEM is always allowed | `server.go` (`Permissions`, `checkConnIdentityLocked`); `ipn/ipnlocal/local.go` (`CheckIPNConnectionAllowed`) |
| macOS | Standalone tailscaled: the Linux rules. The App Store and standalone GUI variants use a `sameuserproof-` token file instead. Not a haetty target | `safesocket/safesocket_darwin.go`; `server.go` |
| Response fields | `apitype.WhoIsResponse{Node *tailcfg.Node, UserProfile *tailcfg.UserProfile, CapMap}`; Node and UserProfile "never nil" on success. `Node`: `ID`, `StableID`, `Name` (FQDN with trailing dot), `User`, `Sharer`, `Addresses`, `Tags`, … `UserProfile`: `ID`, `LoginName` ("for display purposes only"), `DisplayName`, `ProfilePicURL`, `Groups` | `client/tailscale/apitype/apitype.go`; `tailcfg/tailcfg.go` |
| Which profile whois returns | The profile of `Node.User` (`cn.UserByID(n.User())`) | `ipn/ipnlocal/local.go` (`WhoIs`) |
| `Node.User` | "the user who created the node. If ACL tags are in use for the node then it doesn't reflect the ACL identity that the node is running as" | `tailcfg.go` |
| `Node.Sharer` | "if non-zero, is the user who shared this node, if different than User" | `tailcfg.go` |
| Tagged node | `Node.IsTagged()` = `len(Tags) > 0`. Docs: "Adding a tag to a device removes the associated user"; "Devices can have tags or a user account, not both"; a tagged device's identity is its tags | `tailcfg.go`; tailscale.com/kb/1068/tags (validated 2025-12-04); tailscale.com/docs/concepts/tailscale-identity (validated 2026-02-11) |
| What `User` a tagged node carries on the wire (a "tagged-devices" user or the creator) | **Not documented.** The code comment says `User` may still be the creator. So `User` alone cannot rule out a tagged node: `Tags` must be checked | `tailcfg.go` |
| My own user | `/localapi/v0/status`: `Self` (`PeerStatus`) with `UserID`, `Tags`, `TailscaleIPs`; `Status.TailscaleIPs`; `Status.User` map. Peers owned by a sharee carry `ShareeNode` | `ipn/ipnstate/ipnstate.go` |
| Kernel or userspace mode | `Status.TUN`: "whether /dev/net/tun (or equivalent kernel interface) is being used. If false, it's running in userspace mode" | `ipnstate.go` |
| Userspace mode, inbound | netstack rewrites a TCP connection to this node's Tailscale IP to `127.0.0.1:PORT` and registers the backend address with the proxy mapper, so whois of that loopback address finds the peer. The KB page says nothing about inbound connections or binding | `wgengine/netstack/netstack.go` (`acceptTCP`, `forwardTCP`); `local.go` (`WhoIs`, ProxyMapper); tailscale.com/kb/1112/userspace-networking (validated 2025-11-12) |
| Address ranges | `100.64.0.0/10` (`CGNATRange`), `fd7a:115c:a1e0::/48` (`TailscaleULARange`). "Tailscale IP addresses remain constant regardless of the device's physical location" | `net/tsaddr/tsaddr.go`; tailscale.com/kb/1015/100.x-addresses (validated 2026-01-12; IPv6 range not on that page) |
| Tailscale SSH server platforms | "only available on" Linux and "macOS open source `tailscale` + `tailscaled` CLI devices". Windows not listed | tailscale.com/kb/1193/tailscale-ssh (validated 2026-01-05) |
| …in source | `ssh/tailssh/tailssh.go`: `//go:build (linux && !android) \|\| (darwin && !ios) \|\| freebsd \|\| openbsd \|\| plan9`. No Windows | tag v1.106.5 |
| …in progress | PR #21312 "ssh/tailssh: support Tailscale SSH on Windows" (opened 2026-09-16): **open, not merged** on 2026-12-12. Issue #4697 "ssh: Windows support" (2020): open | github.com/tailscale/tailscale/pull/21312, /issues/4697 (GitHub API, 2026-12-12) |
| `serve --tcp` | "Sets up a raw TCP forwarder"; `--tls-terminated-tcp` the same with TLS ended by tailscaled; `--proxy-protocol` 1 or 2 passes the source IP and port. "Forwarding a port does not require root" | tailscale.com/kb/1242/tailscale-serve (validated 2026-01-26) |
| `serve --tcp` and identity | Docs: not documented. Source: for a loopback backend, tailscaled registers the backend connection's local address with the proxy mapper ("so a loopback backend can WhoIs it"; never for Funnel). So whois works behind `serve --tcp` too | `ipn/ipnlocal/serve.go` (TCP forwarding handler) |
| Identity headers | `Tailscale-User-Login`, `-Name`, `-Profile-Pic` are added to requests that Serve proxies to a local service. "not populated for traffic originating from tagged devices"; not for Funnel. In code: HTTP reverse proxy only; tagged nodes skipped ("2023-06-14: Not setting identity headers for tagged nodes") | tailscale.com/kb/1312/serve (validated 2026-01-20); `ipn/ipnlocal/serve.go` |
| Encryption and authentication | "When two nodes try to connect, WireGuard uses the node keys to cryptographically authenticate the nodes." Tailscale SSH: "Tailscale will authenticate and encrypt the connection over WireGuard, using Tailscale node keys" | tailscale-identity page; kb/1193 |
| Linux firewall rule | In netfilter "drop" mode, tailscaled drops traffic from `100.64.0.0/10` that does not arrive on the Tailscale interface. Depends on tailscaled's netfilter mode; haetty does not rely on it | `util/linuxfw/iptables_runner.go` (`buildExternalCGNATRules`) |
| Shields up | With "Allow incoming connections" off, the device "won't *accept* any connections over Tailscale"; `tailscale set --shields-up` | tailscale.com/docs/features/client/manage-preferences (validated 2026-01-05) |

Not documented anywhere read: the `User` of a tagged node on the wire; whether a Windows process can bind the Wintun
adapter's Tailscale IP with no firewall rule (the blog post tailscale.com/blog/windows-firewall says tailscaled adds
filtering rules for its interface, but not what reaches a user process); LocalAPI on Windows for a second Windows user
while the first is signed in, beyond the code above.

### 14.14.3 The options (decision 33)

| | (a) SSH only (today) | (b) Direct listen on the tailnet address, whois through the LocalAPI | (c) Embedded tsnet |
|---|---|---|---|
| What runs | `ssh HOST haetty bridge`, OpenSSH or Tailscale SSH | the remote daemon listens on its 100.x / fd7a: address; `tailscaled` as installed | haetty is its own tailnet node (tsnet library) |
| Windows remote | needs OpenSSH server (Tailscale SSH server: not on Windows) | no SSH server needed | no SSH server |
| Login per host | ssh's (password/OTP hosts ask) | none | none |
| Who is the peer | the ssh login | whois: node, Tailscale user, tags, sharer | tsnet's own whois |
| New boundary | none | a TCP listener reachable from the tailnet (TS-3) | a listener and a second node identity |
| Build | nothing new | ~250 lines of a LocalAPI client (HTTP over a Unix socket / named pipe) | a Go runtime in haetty (cgo or a sidecar), an auth key to keep (NORTH-STAR: haetty handles no credentials), one more device per machine in the admin console |
| Hosts without Tailscale, HPC | yes | no (ssh stays) | no |

**Recommendation: (b)**, with (a) kept as the fallback. (c) is out for the reasons in its column.

**Why not `tailscale serve --tcp` in front of the daemon.** It would work: the daemon would listen on `127.0.0.1` and
whois of the loopback peer address still names the tailnet peer (§14.14.2). But it adds a serve config in tailscaled's
state that haetty would have to write (`tailscale serve --bg`, a change of the person's tailscaled), it leaves a port
on `127.0.0.1` that every local user can also reach, and it gains nothing over a direct listen: the protocol is binary,
so the HTTP identity headers do not apply, and TLS termination is not needed (§14.14.4). Not proposed.

### 14.14.4 Conditions

**Defaults and binding.**
- Config key `tailnet-listen = off | on` (default **off**), in the remote's config. `tailnet-port` (default: decision
  33a).
- The daemon binds only to its own tailnet addresses: the `Self.TailscaleIPs` of `/localapi/v0/status` that lie in
  `100.64.0.0/10` or `fd7a:115c:a1e0::/48`. Never `0.0.0.0`, `::`, `127.0.0.1` or another interface. A test fixes it.
- It listens only when status says `BackendState = Running`, `TUN = true` and `Self.Tags` empty. Userspace networking
  (`TUN = false`) is refused with a log line: there the connection arrives on `127.0.0.1`, which every local user also
  reaches. A tagged node has no user to match, so it never listens.
- Not ready (tailscaled stopped, not logged in): no listener; status is read again every 30 s. The addresses are read
  again then too, and the listener moves if they changed.

**Who is accepted** (in this order; the first failure refuses):
1. The accepted socket's local address is one of the bound tailnet addresses. The peer address is in the tailnet
   ranges and is **not** one of this node's own addresses: a local process uses the Unix socket or pipe. Without
   this rule, any local OS user could connect to 100.x and whois would name this node's own Tailscale user.
2. `whois?addr=PEER_IP:PEER_PORT` answers 200 within 2 s with JSON that parses. Anything else is refused: socket
   missing, 403, 404, timeout, bad JSON.
3. `Node.Tags` is empty (a tagged node is refused even if `Node.User` equals mine, see §14.14.2).
4. `Node.Sharer` is zero (a node shared into the tailnet is refused).
5. `Node.User` and `UserProfile.ID` both equal `Self.UserID` from status (another user of the tailnet is refused).
6. `Node.Name` without the tailnet suffix is in `tailnet-allow` (decision 33c: empty = nobody).
7. Then the usual `Hello` within 5 s, with the exact version (decision 18; decision 29, §14.12).

At most 4 connections may wait in steps 1–7 at a time; more are closed at once.

**Logs.** One line per refusal: the peer's node name from whois (or `unknown` when whois failed) and the reason
(`tagged`, `shared`, `other user`, `not allowed`, `whois failed`, `own address`, `version`). Never the IP, the
login name, the display name or the CapMap. Accepted: `client N (name) connected as Control through the tailnet
(node)`, the bridge's line with another word.

**What "same user" means, plainly.** The boundary moves from "an ssh login as this OS user" to "any process on any
device signed in to Tailscale as the person". A device the person signed in that other people also use (a lab
workstation) lets its other OS users connect. Decision 33c addresses this.

**TLS.** Not added. WireGuard encrypts the connection end to end and authenticates the node by its node key
(§14.14.2). TLS would need a certificate to keep and adds nothing to that. What haetty adds instead: bind only to the
tailnet address, refuse its own addresses, refuse when whois fails. A residual case: with tailscaled's netfilter mode
off, a packet with a forged 100.x source could arrive on another interface. TCP still needs the reply, which goes to
the real node over WireGuard, so a connection cannot be made blind. Written down; not handled further.

**Role.**
- `Via` gets a third value, `Tailnet { node }`, set by the daemon's listener, never by the client (protocol version
  +1). Every rule that today matches `Via::Bridge` matches "remote" (`Bridge` or `Tailnet`) through one function, so
  no rule can miss the new value:
  - Control and Observe accepted; Report refused ("only processes on this machine report");
  - decision 1's Observe reduction of `ListSessions`;
  - the environment rule of §14.5: `Create` from a tailnet connection gets the **daemon's** environment (there is no
    ssh login), plus `COLORTERM`, `TERM_PROGRAM`; the client's environment is ignored.
- An `--observe` form: `tailnet-listen = observe` accepts Observe only (for a remote that should only be watched).
  Not needed by the person's case; cheap to add with the same rule. Included.
- `Origin::Human` is the window's mark, as through the bridge. It is not proof: any accepted client could set it.
  The admission above is the boundary, as SSH authentication is for the bridge.

**Permission questions.** Unchanged: only `Origin::Human` input from the GUI's input path reaches a session that
waits for a permission answer; `Program` input (a paste haetty makes, a message, a tool) is refused there. No input is
queued across a drop.

**Reconnects, versions, drops.** As §14.8 for the bridge, with the transport a TCP stream:
- back-off 1, 2, 4 … 30 s while the window is open; reattach with `Attach` for each tab; decision 20 (reconnect by
  itself on reopen);
- the version rule of decisions 18 and 29: `Refused` with the remote's versions. When the host has no ssh, the line
  says `update haetty on HOST` instead of offering `haetty remote install` (it needs ssh);
- drops: TCP end or reset, or the 15 s `ListSessions` ping unanswered for 45 s (decision 4). TCP keepalive is not
  relied on. Refusals that will not change (tagged, shared, other user, not allowed, version) stop the retries.

**Who starts the remote daemon.** The bridge starts it; a direct connection cannot. And the daemon exits after 10 s
without sessions or clients (§3.1). So with `tailnet-listen` on, the daemon does not exit when idle, and something must
start it: decision 33d.

### 14.14.5 The Hosts screen

- A device row of T1 (`tailscale status --json` peers, `Online`) whose name matches an ssh host or that has no ssh
  host: Enter tries TS first (decision 33b): a TCP connect to its first Tailscale IPv4 on the port, 2 s, then `Hello`.
  `Welcome` → a remote tab over TS. Refused or no answer → the ssh bridge as today, when the host has one.
- No probing in the background: the window connects only when the person presses Enter (or a tab set reopens, decision
  20). A port probe of every peer would be noise in other people's logs.
- The tab's host mark gets a dim `ts` after the host name. The Hosts row shows `ts` when the last connection went
  that way.
- The refusal text is shown on the tab's line (`refused by pauli: not allowed`), from the daemon's `Refused` reason.
- ssh rows, `ssh-host.NAME.daemon` (decision 17) and `haetty remote install` stay as they are.

### 14.14.6 Windows

- With TS a Windows remote works with **no OpenSSH server**: the Windows daemon binds the Wintun adapter's Tailscale
  IP and asks whois over `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled` (same HTTP).
- The pipe admits Built-in Users. tailscaled refuses a client whose Windows user differs from the user currently
  using Tailscale (§14.14.2). So the haetty daemon must run as the Windows user who uses Tailscale there. A refusal
  is logged as `whois failed (tailscaled: in use by another user)`, and nothing is listened on.
- The daemon runs while the person is signed in to Windows (started by the GUI, or by decision 33d's start at logon).
  Before sign-in there is no daemon.
- Install and update of a Windows remote without ssh: the person's in-app update on that PC (no remote install).
- Only the Windows PC can check: binding the Tailscale IP; the Windows Defender Firewall prompt or rule for
  `haetty.exe` on the Tailscale adapter (not documented, §14.14.2); the pipe from a non-elevated user; whois of a
  Linux peer; reconnect after sleep. These go to the PW list.

### 14.14.7 Tests

Base: no tailscaled. A **fake LocalAPI**: a Unix socket (Windows: a named pipe of the test's own name) that answers
`GET /localapi/v0/status` and `/localapi/v0/whois?addr=…` with fixture JSON chosen by the source IP, and 404 for an
unknown one. The socket path and the "tailnet addresses" list come from test-only variables (`HAETTY_TEST_LOCALAPI`,
`HAETTY_TEST_TAILNET_ADDRS=127.0.0.2`), read only when `HAETTY_TEST_TMP` is set. Clients bind source addresses
`127.0.0.3`… so each fixture is one kind of peer. A second haetty instance (`HAETTY_INSTANCE=remote`) is the remote.

| Case | Expected |
|---|---|
| same user (`127.0.0.3`) | `Welcome`; input reaches the shell; the tab mark `ts` (reference frame) |
| shared node (`Sharer` set) | refused, `shared`; the log line has the node name and nothing else |
| other user | refused, `other user` |
| tag-only node, with `User` equal to mine | refused, `tagged` |
| whois 404, 403, timeout, bad JSON, socket missing | refused, `whois failed` |
| peer is one of the node's own addresses | refused, `own address` |
| `tailnet-allow` set, node not in it | refused, `not allowed` |
| status `TUN = false`, or `Self.Tags` set, or not `Running` | no listener; a log line |
| listener not on other addresses | connects to `127.0.0.1:PORT` and to every non-loopback address of the machine fail; a unit test rejects `0.0.0.0`, `::` and addresses outside the two ranges in the bind list |
| `Report` over the tailnet | refused |
| `tailnet-listen = observe` | `Control` refused, `Observe` accepted |
| a `Program` paste to a session waiting for permission | refused, as through the bridge |
| `Create`'s environment | a variable set only in the client is absent in the new session |
| version | `Refused` with both versions; no retry |
| drop | the connection's TCP stream closed by the test, then the ping timeout with a relay that stops forwarding: `connection lost · reconnecting`, reattach, keys typed meanwhile never arrive |
| decision 33b | TS refused → the ssh bridge (P6's isolated sshd) is used |

**Real devices (the person only).** pauli, dirac and the Windows PC on the tailnet; kramers is the window.
1. On each remote: check in the Hosts screen that the device is not tagged and that tailscaled is in TUN mode
   (shown by haetty from status). Set `tailnet-listen = on` in the dev instance's config there; start the dev daemon.
2. From kramers: Enter on pauli → a tab with `ts`; type; run `claude` in it, see the sidebar; answer one permission
   question with a key.
3. Drop: turn kramers' Wi-Fi off for 60 s → `connection lost · reconnecting`; on → the same rows; the remote session
   ran on.
4. dirac: the same; then set `tailnet-allow` without kramers → refused, `not allowed`, on the tab and in dirac's log.
5. Windows PC: stop the OpenSSH server service if one runs. Steps 1–3. Then the firewall question of §14.14.6, and
   sleep and wake of the Windows PC with the tab open.
6. If the person has a tagged or a shared device: connect from it → refused. Otherwise this stays a fixture test.

### 14.14.8 Size (estimate)

| Part | Lines |
|---|---|
| LocalAPI client: HTTP/1.1 GET over a Unix socket and a named pipe, `status` and `whois` parsing (with `haetty_cc::json`) | ~250 |
| Admission rule (a pure function of status + whois + config) and its unit tests | ~200 |
| The daemon's tailnet listener: bind list, readiness, re-read every 30 s, accept limits, `Hello` timeout, refusal logs, no idle exit while listening | ~300 |
| `Via::Tailnet`, the "remote" function, protocol version (protected, TS-1/TS-2) | ~80 |
| GUI: TCP transport beside the ssh child, the Hosts screen's TS-first Enter, the `ts` mark, refusal lines | ~350 |
| Config keys, `haetty status` line for the listener | ~60 |
| Tests: fake LocalAPI, e2e cases above, reference frames | ~500 |
| Total | ~1700, one session; the one-hour soak (a new per-client thread kind in the daemon) |

### 14.14.9 Protected approvals (in the §16.6 format)

| Stage | Approval needed (numbered for the person) |
|---|---|
| TS | **TS-1** IPC role checks (protected: `Daemon::message`, `Daemon::input`): a new connection kind `Via::Tailnet`, set only by the daemon's listener; Control and Observe, Report never; decision 1's Observe rule and §14.5's environment rule applied to it through one "remote" function. **TS-2** The permission-prompt path (protected): input from a tailnet connection is held to `Origin::Human` during a permission wait, as for the bridge; no input queued across a drop. **TS-3** A new network listener, the first haetty port reachable from another machine (a new boundary): off by default; bound only to this node's tailnet addresses; the admission order of §14.14.4; a refused whois refuses; refusal logs with node name and reason only; the daemon stays running while it listens. **TS-4** DESIGN §2: the `ts` tab mark, the Hosts row mark, the refusal and `update haetty on HOST` lines, with reference frames. |

### 14.14.10 What the person decides

**Decided (the person, 2026-12-13): every recommendation, and TS-1…TS-4 approved.**
- 33: (b). The daemon accepts connections on its own tailnet address; ssh stays the fallback.
- 33a: a fixed default port `47501`, changed with `tailnet-port`.
- 33b: (i). TS first. A refusal, or no answer within 2 s, goes to ssh.
- 33c: (ii). Only the node names in the listening machine's `tailnet-allow`. **Empty means none**: §14.14.4 step 6
  always applies, so a listener with an empty `tailnet-allow` accepts nobody (and says so in `haetty status` and its
  log).
- 33d: (ii). Started by hand, plus a start at login. `haetty remote tailnet-setup` shows the commands and runs only on
  Enter, and only what belongs to the person's own user: the systemd user unit file and `systemctl --user enable`,
  or on Windows the Task Scheduler entry at logon. Machine settings, such as `loginctl enable-linger`, are printed as
  a step the person runs on each machine; haetty never runs them.
- TS-1, TS-2, TS-3, TS-4: approved as written in §14.14.9.
- Also decided: kramers' stable to 0.9.0 (the person installs it; a session never does), and the local branches
  `haetty/r5-agent`, `r6-agent`, `r7-agent` and `proxy-shell-old` deleted after their content was found on `main`.

33. **The way to the remote daemon over Tailscale:**
    - (a) SSH only (today's bridge, OpenSSH or Tailscale SSH); a Windows remote keeps needing OpenSSH server;
    - (b) the daemon listens on its tailnet address and accepts only the person's own untagged, unshared devices,
      checked by whois through the installed tailscaled;
    - (c) tsnet embedded in haetty.

    **Recommendation: (b)**, ssh kept as fallback. It gives Windows remotes without an SSH server and needs no
    credential; (c) brings a Go runtime and an auth key. Stage TS (~1700 lines).

    33a. **The port:** a fixed default, configurable with `tailnet-port`. Proposed `47501` (not checked against IANA's
    port registry; the person may pick another). **Recommendation:** fixed default, so the window needs no
    discovery.

    33b. **TS or ssh first when both work:** (i) TS first, ssh on refusal or no answer; (ii) ssh first, TS only for
    hosts without ssh; (iii) per host (`ssh-host.NAME.via = tailnet | ssh`). **Recommendation: (i)** — no login, and
    the fallback costs one 2 s connect at most.

    33c. **Which of the person's devices may connect:** (i) every device of the same Tailscale user; (ii) only the
    node names in `tailnet-allow` on the listening machine (empty = none). **Recommendation: (ii)** — (i) also admits
    every OS user of any shared machine signed in as the person; (ii) costs one line per remote.

    33d. **How the remote daemon is started and kept:** (i) the person starts it (the GUI there, or `haetty daemon`
    by hand); while `tailnet-listen` is on it does not exit when idle; (ii) as (i), plus a start at login the person
    installs (a systemd user unit with `loginctl enable-linger` on Linux; a Task Scheduler entry at logon on Windows),
    shown by `haetty remote tailnet-setup` and run only by Enter. **Recommendation: (ii)** — pauli and dirac have no
    window open, so (i) would mean an ssh login to start the daemon, which TS is meant to save.

## 14.15 Windows as a `remote install` target (added 2026-12-29; decision 7 reopened)

Decision 7 of 2026-12-19 kept a Windows host bridge-only: `haetty remote install` refuses it, and the person installs
haetty there by hand. On 2026-12-29 the person reopened it towards the change: "바꾸는 방향으로 설계 재고 승인"
(record: [history/2026-12-29-remote-install-win.md](../history/2026-12-29-remote-install-win.md)). This section is the
design thought through again. It is built on `haetty/remote-install-win` (from `279d87af`), as the person decided in
§14.15.9.

### 14.15.1 Which Windows host

- Windows 10 1809 (build 17763, ConPTY's floor) or later, x86_64, running Microsoft's OpenSSH server (Win32-OpenSSH),
  reached with the person's own key login, as a standard account or an administrator.
- In the local config, `ssh-host.NAME.daemon = yes` (decision 17, as for every install) and `ssh-host.NAME.shell = cmd`
  or `powershell`, which the bridge already needs for such a host.
- Not covered: a Windows host behind a POSIX sshd (MSYS, Cygwin: decision 11, not served); a Windows device reached
  only over the tailnet (§14.14.6: the in-app update on that PC); Windows on arm64 (no release asset).

### 14.15.2 What already fits (main `f3ff0553`)

- **The asset.** Every release's signed `manifest.json` lists `x86_64-windows`, `haetty-<v>-x86_64-windows.zip` with
  `haetty.exe`, `haetty-headless.exe`, `LICENSE` and `THIRD-PARTY-NOTICES.md` (`tools/release.sh`). `exact::fetch`
  takes the target as a parameter and `archive::extract` unpacks a zip, so the local download, signature, size and
  sha256 checks stay as they are; only the target changes. No release, manifest or signing change (decision 6 (a)).
- **The layout.** `install-stable.ps1` and the in-app updater use
  `%LOCALAPPDATA%\Programs\haetty\<version>-<commit12>\` with read-only files, `INSTALLED`, and a junction `current`
  (`haetty-update/src/layout.rs`: `put_version` writes `.<name>.partial` and renames it; `activate` makes
  `current.new.<pid>`, removes the old junction and renames).
- **The bridge finds it.** For `shell = cmd` and `shell = powershell` the bridge's command runs
  `%LOCALAPPDATA%\Programs\haetty\current\haetty.exe bridge` when that file exists, else `haetty` on `PATH`
  (`remote.rs`). An install into that layout needs no `PATH` change.
- **The daemon outlives the login.** `spawn_daemon` starts `haetty daemon` with `DETACHED_PROCESS`,
  `CREATE_NEW_PROCESS_GROUP` and `CREATE_BREAKAWAY_FROM_JOB`. Win32-OpenSSH puts each session's shell in a job with
  `KILL_ON_JOB_CLOSE` and `BREAKAWAY_OK` (`w32-doexec.c`, since 7.6.0.0p1), so the daemon a bridge starts leaves that
  job. Read from the source; not run against a real server.
- **One pipe per user.** `\\.\pipe\haetty-<SID>`, its DACL granting only the user's SID, with
  `PIPE_REJECT_REMOTE_CLIENTS`. Pipes have no per-session namespace, so the person's window on that PC and a daemon
  started over ssh by the same user meet on the same pipe.

### 14.15.3 What Windows' OpenSSH changes

| Topic | Linux remote today | Windows' OpenSSH | Consequence for the install |
|---|---|---|---|
| The command's shell | `sh -c` | `cmd.exe /c "<command>"` unless `HKLM\SOFTWARE\OpenSSH\DefaultShell` names PowerShell; cmd limits a line to 8191 characters | every step is `powershell -NoProfile -NonInteractive -EncodedCommand <base64 of UTF-16LE>`: the same string works under cmd and PowerShell, and haetty quotes nothing for either |
| The probe | `uname -sm` and glibc | no `uname` | a probe script prints the OS, its build, `PROCESSOR_ARCHITECTURE`, whether `LOCALAPPDATA` is set, what `current` is (absent, a junction and its target, a folder) and whether the token is elevated; no glibc check |
| Copying a file | `cat > FILE` | no `cat`; without `-t` stdin is a byte pipe, nothing translated | per file, PowerShell copies `[Console]::OpenStandardInput()` into a new `FileStream`; the sha256 (`Get-FileHash`) is compared on the local side as now; never `ssh -t` |
| Modes and the link | `chmod 555`, `ln -s`, `mv -fT` | the read-only attribute; a junction | the same steps as `layout.rs`: `.NAME.partial`, read-only files, rename; `current.new.<n>`, remove, rename |
| Paths | `$HOME/.local/...` | `%LOCALAPPDATA%` from the session's environment block | the scripts read `$env:LOCALAPPDATA` there; the local side never builds a Windows path |
| The login | the user's | key login is an S4U network logon in session 0: no outbound authentication as the user, no DPAPI | no effect on the copy; it shapes the daemon (§14.15.5) |
| Administrators | as any user | `administrators_authorized_keys`; the session has the elevated token | the copy works; a daemon started over ssh would run elevated (§14.15.5) |
| Mark of the Web | none | nothing written over ssh carries `Zone.Identifier` | no SmartScreen prompt from the copy; Defender scans as usual |

When `shell` is `posix` (the default) and the probe fails the way cmd or PowerShell fails ("is not recognized",
`CommandNotFoundException`, or Windows PowerShell 5.1's parse error on `&&`), the error names the setting: `HOST: this
looks like Windows' OpenSSH: set ssh-host.HOST.shell = cmd (or powershell)`. Any other failure of the POSIX probe
but ssh's own adds the same setting as a possibility, since a Windows in another language words its errors
differently (a Korean cmd answers in CP949). ssh's own failure is told by its words (`ssh: `, `Connection refused`,
`Permission denied`, `Host key verification failed`, `kex_`…), not by the exit code alone: cmd's `uname` failure also
exits 255 (measured on the Windows PC, 2026-12-29). PowerShell 7's "is not recognized as a name of a cmdlet" counts as
recognised too. Nothing else is tried. The exit code tells the two apart: a text recognised as Windows' is a refusal
(exit 2, the setting named); any other failure is a failure (exit 1), the setting named as a possibility. A Korean
cmd's "not recognized" is not one of the texts haetty knows, and neither is cmd's failure at `2>/dev/null` on a host
that has a `uname` of its own (Git's), so on such hosts the install ends with exit 1; the part of the reason that cmd
itself prints is in the console's code page and comes garbled under 949: no PowerShell script has started yet to ask
for UTF-8. Both are known limits of a wrong `shell` setting.

### 14.15.4 The steps

Steps 1 and 2 are today's: refused without `ssh-host.NAME.daemon = yes` or with a `RemoteCommand` (exit 2), before
any login. Then, for a host whose `shell` is `cmd` or `powershell`:

3. **Probe** (one login). Refused (exit 2) unless the OS is Windows, the architecture `AMD64`, the build at least
   17763 and `LOCALAPPDATA` set.
4. **The release** of the local haetty's exact version and commit, target `x86_64-windows`, checked locally as today.
5. **The plan**, and a bare Enter: the host, the release, the files and bytes, `into
   %LOCALAPPDATA%\Programs\haetty\NAME\`, the rule for `current`, `No elevation; no daemon on HOST is stopped; PATH,
   the Start menu and the registry are not touched.` For an elevated account one more line (§14.15.5).
6. **The copy.** The folder of that name exists: left alone, as today. Else `.NAME.partial` (a leftover one removed
   first), each file and `INSTALLED` (`source=remote-install`) through stdin, the sha256 of each compared locally,
   the files made read-only, the folder renamed to `NAME` (tried again for 2 s on access denied or a sharing violation,
   as the in-app update does: an antivirus scan may hold a new exe for a moment). Any failure removes `.NAME.partial`.
7. **The link** `current`. Absent: a junction to `NAME` (`set`). Present and no `--activate`: kept, with the
   `--activate` hint (`kept`). `--activate` and a junction: replaced by the layout's swap (`set`), its rename tried
   again for 2 s like the copy's; when it still fails, the old junction is made again (tried again for 2 s too), the
   leftover `current.new.<pid>` is removed (tried again for 2 s too), and the first error is shown. Between the removal
   of the old junction and the rename there is still a moment without `current`: a connection cut there leaves none,
   and the next install makes a new one. A `current.new.<pid>` can still remain when the connection is cut between its
   making and its removal, or when another program holds it past the retries; the link step of every later install
   first removes each `current.new.<pid>` whose process has ended. The harm is small: the version list and the removal
   of old versions skip junctions. A real folder: not touched (`notfile`, an error). A daemon already running keeps running from its own version folder: the swap never
   writes over a running exe, as with the in-app updater.

One ssh login per step, as today (about 5 plus one per file). The exit codes are today's: 0, 2 for the refusals, 1
for the rest.

### 14.15.5 What keeps the daemon on a Windows host

The install starts and registers nothing, as on Linux. The question is who starts the daemon there afterwards.

- **(a) The bridge, as today.** The first remote tab's bridge starts it; it leaves the ssh job and lives on. It runs
  in session 0 with the S4U token of a key login, so its tabs cannot authenticate outbound as the user (an https git
  remote through the Credential Manager, an SMB share) and cannot read DPAPI-protected secrets. While it runs, the
  person's own window on that PC attaches to the same daemon (one pipe), and the window's new tabs have those limits
  too. It exits 10 s after its last session and client, as now. Cost: nothing to build.
- **(b) The logon task of decision 33d** (Task Scheduler, the person's own user, interactive token; MS-TSCH lets a
  standard user register a logon trigger for themselves): the daemon runs in the person's desktop session with the
  full token while they are signed in, and the bridge finds it running. Before sign-in, (a) applies. It belongs to
  `haetty remote tailnet-setup` (built on `windows/2026-12-18-tn`, on `main` with the thirteenth merge batch); the install would only print the
  hint.
- **(c) An `HKCU\...\Run` entry**: starts at the next sign-in only, and writes to the person's registry.
- **(d) A Windows service**: needs elevation, which §14.8 rules out.

An administrator's key login carries the elevated token, so in (a) the daemon and its pipe run at high integrity.
Whether the person's medium-integrity window can then open that pipe is not documented; if it cannot, that window
cannot start its own daemon either (the pipe name is taken) until the elevated one exits. For such an account the
plan says: `HOST: this account is an administrator: a daemon started over ssh runs elevated, and a window on HOST may
not reach it while it runs.`

**Recommendation: (a)**, with its limits named in the plan's last line and in README; (b) stays with `tailnet-setup`
and the install only prints where it is. Nothing is registered by the install.

### 14.15.6 What stays

The exact version (decision 18), the `daemon = no` refusal (decision 17), no `sudo` or elevation, no daemon stopped,
no credential handled and the system's own `ssh` with the person's options only, Enter before anything is written, no
write to `PATH`, the Start menu or the registry (the settings rule), no installer (one executable per platform),
`tools/install-stable.ps1` untouched (protected), and the tab line's offer `Enter: haetty remote install HOST`
unchanged (DESIGN §2 untouched): today it is shown for a Windows host too and then fails at the probe. No protected
file changes.

### 14.15.7 Tests

- **Unit tests** (`remote_install.rs`): the probe's parsing from fixed answers; every refusal; the Windows plan text;
  for every step, that the encoded command decodes to a script naming only `$env:LOCALAPPDATA\Programs\haetty`, that
  no script contains `Start-Process`, `schtasks`, `Register-ScheduledTask`, `reg `, `Set-ItemProperty`, `-Verb RunAs`
  or `Stop-Process`, that each encoded line stays under 8191 characters, that the link step without `--activate`
  makes no swap; the parsing of the hash step's output; the hint for a cmd-style failure under `shell = posix`.
- **e2e on Linux with a fake ssh** (`scripts/e2e/remote-install-win.sh`, no login at all): a fake `ssh` first in
  `PATH` records its arguments, decodes `-EncodedCommand`, recognises each step by a marker line its script carries,
  and plays that step on a fake `LOCALAPPDATA` folder (Python, `-I`). It checks the order of the steps, the Enter
  gate, a file whose bytes are changed in transit (refused, `.NAME.partial` removed), a version folder already there
  (left alone), `current` kept / `--activate` / a real folder, `daemon = no` and an unknown host (no ssh at all), the
  refusals for `ARM64`, build 17134 and no `LOCALAPPDATA`, the posix-shell hint, and that no output names a command
  line. It cannot show that the PowerShell does what the fake plays; that is the Windows PC's.
- **The Windows PC** (the person's real check; a Windows OpenSSH server is a system install): the list in
  [history/2026-12-29-remote-install-win.md](../history/2026-12-29-remote-install-win.md), "Checks on a real Windows
  host".

### 14.15.8 Size (estimate)

About 450 lines in `remote_install.rs` (a `Remote` kind with the POSIX and the Windows command sets, the probe, the
scripts), 250 lines of unit tests, a 200-line e2e and its fake `ssh`, README and `docs/code` text. One stage on
kramers; the Windows PC adds the real checks.

### 14.15.9 What the person decides

**Decided (the person, 2026-12-29, "전부 승인"): W1 (a), W2 (i), W3 (i), W4 (i)**
([history/2026-12-29-remote-install-win.md](../history/2026-12-29-remote-install-win.md)).

W1. **What keeps the daemon on a Windows host:** (a) the bridge, as today, its limits named; (b) the logon task of
    33d, offered by the install; (c) an `HKCU` Run entry. **Recommendation: (a)**, with (b) left to `tailnet-setup`.

W2. **Where it installs:** (i) the PC's own layout, `%LOCALAPPDATA%\Programs\haetty` and `current`: the bridge finds
    it, versions sit side by side, and the in-app update on that PC updates it; `--activate` also switches what that
    PC's Start-menu shortcut launches, which the plan says; (ii) a folder of its own, such as
    `%LOCALAPPDATA%\haetty-remote`: kept apart from the PC's own install, but the bridge must look there too and the
    two drift. **Recommendation: (i).**

W3. **How a Windows host is recognised:** (i) by `ssh-host.NAME.shell = cmd | powershell`, with the hint when the
    POSIX probe fails the way cmd does; (ii) a second probe tried by itself after the POSIX one fails.
    **Recommendation: (i)**: the bridge already needs the setting, and (ii) logs in once more on every non-Windows
    failure.

W4. **An administrator account:** (i) install, with the plan's line on the elevated daemon; (ii) refuse such an
    account. **Recommendation: (i)**, until the real check of the elevated pipe says otherwise.
