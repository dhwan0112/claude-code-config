# 14. Remote daemon (P7, design only)

Stage P7 (with P8, one session, 2026-12-05; docs/STAGES.md, P7 and "Added in PQ"). No code was changed. The person
reads this, decides the items in §14.10, and instructs the implementation separately. Point 2 (SSH and Tailscale) and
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
- **§6's rule is unchanged:** remote *parties* (other tools: Rakazo, MCP, CLI over SSH) never answer permission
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
  haetty). No translation between versions.
- **Drops.** A drop is the ssh child ending (exit 255 or EOF on its stdout) or, for a silent drop, no answer within
  the person's `ServerAlive` time. The remote sessions keep running. Each remote tab shows `connection lost ·
  reconnecting` (dim, one line, the P6 notice's place), the GUI retries with back-off (1 s, 2 s, 4 s … 30 s) while the
  window is open; a refusal that will not change (host key changed, authentication refused, version differs) stops
  retrying and says so; Enter retries at once. Reconnecting re-sends `Attach` for each remote tab: a full frame, so
  the screen is right at once.
- **An application-level ping** (decision 4): with the person's config often having no `ServerAlive`, a silent drop
  (a laptop's Wi-Fi gone) is seen only by TCP after minutes. Option: the GUI sends a no-op query every 15 s on an idle
  bridge and calls the link lost after 45 s without any frame (no protocol change: `ListSessions` serves as the ping).
- **Install, only on the person's command:** `haetty remote install HOST` shows what it will do, and Enter does it:
  checks `ssh HOST uname -sm` (Linux x86_64 or Windows x86_64; anything else is refused with the reason), takes the
  release of the local haetty's version (the signed manifest and its asset, checked with PU's code locally), copies it
  with `ssh HOST 'cat > …'` into the remote's `~/.local/opt/haetty/<version>-<commit>/` and links
  `~/.local/bin/haetty` there only when no haetty is linked yet or the person passes `--activate`. Nothing runs with
  sudo; no daemon is stopped. Per STAGES the remote gets the native-engine-only build (F4's native-only build,
  `--profile dist --no-default-features`: no libghostty, Linux 6.0 MB, −15 %); until a release carries that asset,
  the normal release asset (decision 6). The engine runs in the daemon, so a remote session's screen is made by the
  remote's engine.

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
| R4 | The session browser across machines (§14.7) | two daemons with different transcripts; rows with hosts; open → `--resume` on the right host; `as of` for a closed host | ~350 lines |
| R5 | `haetty remote install HOST` (§14.8) | against the isolated sshd with a fake `uname`: refusal for another architecture, the copy into the fake remote home, no link over an existing one without `--activate`, no daemon touched | ~350 lines |
| R6 | Measurements and Windows | keystroke-to-frame latency with `measure.sh` locally, through the bridge on loopback and with 20/80 ms relay delay (target: added latency ≤ the delay + 2 ms); bytes per second of a firehose and of an idle claude tab; Windows remote and Windows client to the PW list | a record |

R1–R3 are each one session; R4–R5 fit one; R6 goes with R2 or R3. A release candidate after R2 (remote tabs usable)
and after R5. The one-hour soak (OPERATING) for R1 and R2: they change the daemon's per-client threads.

## 14.10 What the person decides (P7)

Numbered with P8's in [15-delegation.md](15-delegation.md) §15.6 as one list; P7's are 1–6.

1. **Who applies the observe rule to `ListSessions`** (from the PW3 merge, 2026-12-03). Today the daemon answers
   every role with every session; `ObserverClient` reduces hidden sessions. Options: (a) as now; (b) the daemon
   reduces for every Observe connection, haetty's local commands (`status`, `workers`, `wait worker`, `agents`,
   `sessions`) then need a Control connection or a new local-only query; (c) the daemon reduces for Observe
   connections that came through a bridge (`via: Bridge`, set by the bridge, not the client), local Observe as now.
   **Recommendation: (c)** — the boundary sits where the remote party enters, the local commands are untouched, and a
   tool behind `bridge --observe` or `haetty mcp` over SSH sees no hidden session's folder or title. Stages: R0 (with
   `tests/observe.rs`), then R1.
2. **The channel**: (A) `ssh HOST haetty bridge`, (B) socket forwarding. **Recommendation: (A)** (§14.4). Stages R1, R2.
3. **What a bridge may carry**: (i) `bridge` = Control and Observe, `bridge --observe` = Observe only, Report never
   (the recommendation); (ii) Observe only through any bridge (remote tabs then cannot type: P7's goal is not met);
   (iii) a new role `Remote` between Control and Observe (input yes, `Close`, `SetObservable` and messages no).
   **Recommendation: (i)**: the person's own login can do everything there anyway; (iii) adds a role to keep in step
   for no boundary gained. Protected: §3.7. Stage R0.
4. **A ping for silent drops**: (a) only the person's `ServerAlive` (P6's rule; silent drops may take minutes);
   (b) the GUI's 15 s no-op query, lost after 45 s (no protocol change). **Recommendation: (b)**, the person's ssh
   options stay untouched. Stage R2.
5. **The session browser for hosts not connected**: (a) the last list with `as of` (no connection opened); (b) open a
   bridge to every host with haetty when the browser opens (costs a login per host; a password host would ask).
   **Recommendation: (a)**. Stage R4.
6. **The build a remote gets**: (a) the normal release asset of the same version; (b) a native-engine-only asset
   (STAGES' wording; F4's native-only build, smaller, no libghostty), which the release then has to carry (release.sh and
   the manifest change; the person signs one more file). **Recommendation: (a) first, (b) when the default engine
   question (on hold) is decided** — a remote with a different engine than the local window would show the same
   session differently from a local one only in the engine's known differences, but the release work of (b) is the
   person's each time. Stage R5.

After the decisions: R0 → R1 → R2 (candidate) → R3 → R4·R5 (candidate) → R6, in HANDOFF's order where the person puts
them.
