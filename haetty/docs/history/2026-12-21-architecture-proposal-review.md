# Review of the outside proposal "next architecture for haetty" (2026-12-21)

The person asked (2026-12-21) for the gist of an outside proposal ("haetty 차세대 아키텍처 개선 제안서", based on 0.11.0)
to be checked against the repository: work in progress stays as it is, reading and documents only. **The proposal's full
text was not available; only the person's five-point gist. This review checks that gist, not the proposal.** Where the
gist is too short to judge a claim, the verdict says so.

Read at `main` `c88bf3c` (0.11.0 = `d420be3`, protocol 31). Nothing was built, run or connected to; commands were
`grep`, `wc`, `git`, and `cargo tree --offline` (with `HAETTY_INSTANCE=dev`, `CARGO_TARGET_DIR=/var/tmp/htdiffd/target`).
No file was changed except this one.

## Summary

| Item | What the gist claims | Verdict | Protected areas it touches | Decisions it meets | Needs the person |
|---|---|---|---|---|---|
| P1 | Split `haetty-cc` in three layers | **Partly true.** The two facts are true (core does not depend on cc; update uses only `json::Json`). The layers do not fit the code: the "general orchestration" modules read Claude Code's hook JSON, transcripts and arguments, and `settings` and `toolset` are not placed at all | Moving `report.rs`, `state.rs`, `proxy.rs` (and `settings.rs` if moved) is a protected change; lower modules can move with no protected file edited | design/02 §3.2 ("splitting now would only move files"), NORTH-STAR "on hold" list (splitting big files) | yes (the move of protected files; whether to split at all) |
| P1 | "merge the intoff branch" | **Not now.** One commit, cross-compiled only, never run on Windows | none by itself | OPERATING "Windows", HANDOFF PW list | yes (the Windows PC's run first, then the person's word) |
| P2-A | `haetty-agents`: Tier 1 OSC 7501, Tier 2 manifests for other agent CLIs, Tier 3 cc | **Partly.** Tier 1 exists (marks only, setting `program-status`, SSH tabs without hooks). Tier 2 is a new direction: nothing in the repo knows another agent CLI; their interfaces need research | none for Tier 1/2 as marks; DESIGN §2 if the marks appear on new tab kinds | point 4's wording (tools attach to haetty, not haetty adapting to each tool); "optimised for Claude Code" | yes (scope), research first |
| P2-B | `haetty-creds`: keychain, `SSH_ASKPASS` | **A reversal of a standing rule.** Separate section below | input hold and `Origin::Human`, IPC role checks, DESIGN §2 hint line (design/01 is protected) | NORTH-STAR condition, CLAUDE.md, STAGES "Never changed", design/14 decision 20 | **THE PERSON'S DECISION** |
| P3 | `haetty-jobs` (§14.13 J1) as Fleet rows, `haetty wait job` | **Partly.** J1 exists as design, but its output is a Jobs sidebar section and Hosts marks, with `haetty job wait`; Fleet rows are a different model | DESIGN §2 (a section and marks), none of the other protected areas for J1 | decision 15 = (d) "not now"; decision 16 (ii) | yes (decision 15 is the person's to reopen) |
| P4a | Hello capability negotiation | **Collides with decision 18** (exact match) and is itself a protocol change | IPC role checks (Hello is read in the daemon's `message`), RULES 153 test of Hello | decision 18 | yes |
| P4b | tailnet daemon-to-daemon relay for one machine pair | **Collides with decision 22** (route chosen: (a) the window's bridge, (b) the daemon's own links was not chosen) | IPC role checks, RULES 152 and 153 (protected) | 22, 33, TS-1..4 | yes |
| P4c | `ssh -L` helper | **Fits** if shown and run by Enter in a tab; collides with design/14 §14.4 if haetty runs `-L` by itself | none | design/14 §14.4 ("no -A, -L, -R, -D"), decision 14's pattern | no, if the Enter pattern is used |

## P1. Three layers for `haetty-cc`

### What `crates/haetty-cc/src` is (8108 lines, 21 modules)

| Module | Lines | In-crate `use` | Other `haetty_proto` use | Claude-Code-specific? |
|---|---|---|---|---|
| agents | 322 | json, orch, settings | wire::Worker | yes: reads `tool_name` of hook JSON, Claude's subagent table |
| convo | 807 | json, resume | paths, query | yes: Claude's conversation files |
| correct | 566 | edit, json, settings | none | yes: hook-driven correction candidates |
| edit | 181 | json | wire (PreSnapshot, Secret, SnapStatus) | partly: `EDIT_TOOLS` are Claude's tool names (`edit.rs:7`); `looks_secret` and `snapshot` are general |
| gitview | 402 | edit | query (Collected, FileDiff, GitSummary) | no: `git` reads |
| ide | 529 | edit, json | none | yes: Claude Code's editor protocol |
| json | 355 | none | none | no |
| launch | 377 | none | none | yes: Claude's command-line arguments (`bypasses`, `kept`, `resume_line`) |
| lessons | 909 | orch | query (RuleCounts) | yes |
| msg | 502 | orch, json, launch | 3 | partly: the queue rules are general, `permission_mode(hook_json)` (`msg.rs:196`) and `launch::bypasses` (`msg.rs:203`) are Claude's |
| orch | 375 | json | wire (ClaudeInfo, Origin, Secret, WorkerReport), RemoteHandle | yes: `parse_report` of Claude's STATUS report from the Stop hook and the transcript tail |
| patch | 198 | edit, json | wire (PreSnapshot, WireHunk, WirePatch) | partly: hunks are general, the input is Claude's edit tools |
| proxy | 376 | json, settings, ide, launch | wire (ClientMsg, Secret) | yes: the `claude` proxy |
| report | 87 | edit, json | paths, wire, Client, Role | yes: the hook reporter (protected) |
| resume | 119 | toolset | none | yes |
| settings | 345 | json | transport, product | yes: `--settings` builder (protected) |
| shell | 100 | none | none | no (zsh and bash start files) |
| state | 589 | edit, json, agents, patch, orch, settings | wire | yes (24 mentions of claude; protected) |
| toolset | 387 | json, winpath | query (re-export) | yes: Claude's MCP tools and scopes |
| transcript | 482 | json | query (TokenTotals) | yes |
| winpath | 75 | none | `paths::windows_folder_key` | no |

`lib.rs` also re-exports `Json`, `similar` and `state::Claude`.

### The claims

- **"The core (pty/vt/core/proto) already does not depend on `haetty-cc`": true.** `crates/haetty-{pty,vt,core,proto}/Cargo.toml`
  name no `haetty-cc`; `cargo tree --offline -p haetty-pty|vt|core|proto -e normal,build | grep -c haetty-cc` gave 0 for
  each. The dependency runs the other way: `haetty-cc` depends on `haetty-proto` (`Cargo.toml:11`), which depends on
  `haetty-core`.
- **"`haetty-update` uses only `haetty_cc::json::Json`": true.** `crates/haetty-update/src/manifest.rs:1` and `flow.rs:78`
  are the only uses (grep over `src` and `tests`). It still pulls the whole of `haetty-cc`, then `haetty-proto`,
  `haetty-core` and `similar` (`cargo tree -p haetty-update`). This costs build time only: the one executable links the
  GUI, which uses `haetty-cc` anyway. It saves no bytes of the binary.
- **Who depends on `haetty-cc`:** `haetty-daemon`, `haetty-gui`, `haetty-headless`, `haetty-update` (Cargo.toml of each).
  `haetty-vtdiff`, `haetty-testkit` do not. The GUI uses 18 of the modules, the daemon 11, headless only `proxy`.
- **The three layers do not fit the code as listed.**
  - "Lower common: json, winpath, gitview, patch, edit, shell". Only `json`, `shell` and (almost) `winpath` are free
    of `haetty-proto`. `edit`, `patch` and `gitview` use wire and query types of `haetty-proto`, so a lower crate
    would depend on `haetty-proto`, not sit below it. `edit.rs` carries Claude's tool names.
  - "General orchestration: orch, msg, report, state, launch, agents, proxy". These parse Claude Code's hook JSON,
    transcripts and arguments (table above). `state` imports `settings::PRE_ALL` and `agents`, `patch`, `orch`;
    `proxy` imports `settings`, `ide::SSE_PORT_ENV` (`proxy.rs:220`) and `launch`; `agents` imports `settings::PRE_ALL`
    (`agents.rs:86`) and `orch`. With `settings` and `ide` left in the top crate, the layers would point upwards:
    a cycle, or `settings` and `ide` move too. The gist names 19 of the 21 modules; `settings` and `toolset` are not
    placed.
  - "Left in haetty-cc: convo, transcript, resume, ide, lessons, correct": `lessons` uses `orch`, `resume` uses
    `toolset`, `correct` uses `settings`: each reaches into the layer the gist wants below.

### Protected files

`tools/protected-paths` lists four files of this crate: `crates/haetty-cc/src/report.rs`, `state.rs`, `settings.rs`,
`proxy.rs`.

- Moves that the gist implies: `report.rs`, `state.rs`, `proxy.rs` (named in the orchestration layer). `settings.rs` is
  not named; if it moves, it is a fourth.
- `tools/check-protected.sh` lists a path by its name (no rename detection: `--no-renames`), so a move shows up as the old
  path deleted and the new path added; the deletion matches the list and the check flags the commit. CLAUDE.md requires
  the person's review and a commit of its own that says "protected area, approved".
- The path list would become, for example (crate name invented): `crates/haetty-orch/src/report.rs`, `…/state.rs`,
  `…/proxy.rs` instead of the three old lines. `tools/protected-paths` itself is a hit of the check (`$f = $list`), so
  its change needs the same phrase. Text naming the old paths changes with it: CLAUDE.md, RULES #23, `docs/code/haetty-cc.md`,
  `docs/code/tools.md`; older records (`docs/history/*`) name them as history and stay.
- **A way that edits no protected file:** move only the lower modules and keep the old paths alive with a re-export in
  `crates/haetty-cc/src/lib.rs` (`pub use haetty_json as json;`). `report.rs`, `state.rs`, `settings.rs`, `proxy.rs` keep
  `use crate::json::…` and the 22 uses of `haetty_cc::json` in the GUI keep compiling. `lib.rs` is not on the list. This
  holds for `json` and `shell`; for `edit`, `patch`, `gitview` it also needs `haetty-proto` below them, which it already
  is, so it works but the new crate depends on `haetty-proto`.

### What the repository says about splitting

- design/02 §3.2 (`docs/design/02-inner-processes-protocol.md:89-91`): "Rendering and UI stay in `haetty-gui` until a
  second consumer needs them (the earlier plan had `haetty-render` / `haetty-ui` crates; splitting now would only move
  files). The orchestrator (`haetty-orch`) is milestone 4." So an orchestration crate was foreseen and not built; no
  rule fixes a crate count and RULES has no row about it (`grep -n "crate" docs/RULES.md` shows only dependency-size
  and layout rows). The test the text sets is "a second consumer". `haetty-update` is a second consumer of exactly one
  module; nothing else needs a split.
- NORTH-STAR "Put on hold" (line 51-53), HANDOFF line 86 and STAGES line 34: "splitting the big files (H2)" waits because
  it moves none of the four points. (STAGES's own "H2" at line 364 is the sidebar stage, so the label "H2" in NORTH-STAR
  is stale; the on-hold item is the file-splitting one.)
- **Merging `windows/2026-12-19-intoff`:** it is one commit, `700c7ba` "Windows: a claude under a shell tab shows
  "integration off"" on `159d43f`, 20 files, `haetty-gui` files (`fgwalk.rs`, `fgwin.rs`, `fgproc.rs`, `app_fg.rs`, `convos.rs`
  and others) and none of `haetty-cc`. Its record on that branch (`docs/history/2026-12-19-windows-integration-off.md`)
  says "written on kramers, cross-compiled only" and the new check in `sessions.ps1` is "Unrun". HANDOFF line 84 lists it as
  "pushed, not merged". The standing rule is OPERATING line 66-70: the Windows PC checks a branch, kramers merges on the
  person's word. So the gist's "merge intoff" is not something to do first or together with a split; it is
  independent of the split (no shared files).

**Verdict P1: partly true; recommended only the smallest useful part** (see the stage draft "AR1": one small `haetty-json`
crate, `haetty-update` depending on it). A three-layer split is a refactor without a user-visible gain, touches
protected files unless done by re-export, and runs against design/02's reason. If the person wants it anyway, the order
by dependency is: `json` → `shell`/`winpath` → (the proto-dependent modules need a decision on whether the lower crate
may depend on `haetty-proto`) → the protected move last, with the person's review.

## P2-A. `haetty-agents`: tiers for other agent programs

### What exists

- **OSC 7501 (Program Status Protocol):** `crates/haetty-core/src/osc.rs` (`ProgramStatus`, `StatusState`, `StatusKind`),
  the tab mark (`docs/code/haetty-gui.md:35`: "for an SSH tab without hooks the program's OSC 7501 record"), the daemon's
  P-R1 path (`docs/code/haetty-daemon.md:203`: only when the session was created with `program_status`; its `msg` never
  travels), the sidebar's "remote: OSC 7501 status" line (`sidebar.rs:490`), the setting `program-status`, default `off`
  (`config.rs:674`; its text: "observation only: nothing is answered, held or run because of them"). Research and the
  format: `docs/upstream/rex-program-status.md`.
- **Per-program detection:** only Claude: `fgproc::is_claude_cmdline` (the shell tab's foreground job), `ClaudeInfo`,
  hooks. No code names Codex, Gemini CLI or OpenCode (`grep -il` over `crates/**/*.rs` found only OSC 7501 test data and
  the `47501` port).
- **The north star's point 4, "Working with other tools",** is the other direction: tools attach to haetty (Observe role,
  `haetty mcp`, `ObserverClient`, `CONNECT.md`). The Rakazo milestone was taken out on 2026-12-19 and the point stays
  (NORTH-STAR line 12; design/06 line 17).

### The claims

- **Tier 1 (OSC 7501): true that it exists, as marks only,** for SSH tabs of hosts without the daemon (stage T1·P-R1,
  decision 21). Using it for local tabs of any program would widen that scope: a change in the tab mark's rules and, if
  the mark's look changes, DESIGN §2 (protected).
- **Tier 2 (thin manifests for Codex, Gemini CLI, OpenCode; scraping as the last fallback): cannot tell from the repository.**
  Nothing documents those programs' hooks, status output or transcripts here, and this review states nothing about them
  from memory. What would have to be researched, from each program's own documentation and, where the person allows it,
  a version of it run in an isolated home: whether it emits or asks OSC 7501; whether it has hooks or a status line
  haetty could read without changing its behaviour; where it keeps session records; whether anything in its normal
  start needs a login (credentials: never read). Screen scraping is already possible as `haetty wait screen --contains`
  and `haetty screen`, which read the screen in memory and log nothing of it; a scraping *fallback that decides state*
  is new and sits uneasily with "observe only through hooks, status line, transcripts" (CLAUDE.md), which is written for
  Claude Code but is the pattern every other part follows.
- **Tier 3 (`haetty-cc`) and the name `haetty-agents`:** a name clash. `haetty-cc/src/agents.rs` and the sidebar's
  "Agents" section (design/13 §13.7) mean Claude Code's subagents. A crate by that name would need another one
  (`haetty-programs`) or a rename.
- **Conflicts:** none with decisions 1–28 for marks only. With "Optimised for Claude Code" (NORTH-STAR point 3): the
  manifests would put equal weight on programs the person did not ask for; no stage has asked for them. Messages and
  hand-over to non-Claude programs would reach protected paths (permission questions are Claude Code's; a program with
  its own prompts is outside `Ask`), so a Tier 2 stays observe-only.

**Verdict P2-A: partly true (Tier 1 exists; Tier 2 is a new direction that needs research and the person's scope
decision).**

## P3. `haetty-jobs`

### What the documents say

- design/14 §14.13 (lines 422-632) is "Compute jobs on other machines", J1 to J5. Decision 15 (design/14 line 387-ish,
  "Decided 2026-12-05: (d): not now; after the remote daemon has been used the person decides again, starting from
  (a). No J stage is in the order.") and decision 16 ("(ii), written down as the answer for when item 15 is reopened":
  the person's own `ControlMaster` where set, otherwise haetty's own master per host, started only by the person in a
  tab, `-O check` and `BatchMode` before each read). HANDOFF line 41: "Not in the order: D2, J1–J5". HANDOFF line 84 lists
  "J1–J3 by `ssh.exe`" under Windows open items.
- J1 as designed: `job-host.NAME.scheduler = slurm | pbs | torque | plain | none` (default `none`), `haetty jobs`, `haetty job wait
  ID --host H`, `haetty job log`, a **Jobs section in the sidebar** and Hosts marks (`ssh only`, `via …`, `login
  expired`), about 900 lines, tests with a test sshd, fake scheduler commands and a keyboard-interactive login standing
  in for OTP (§14.13.9). Not Fleet rows, and the command is `job wait`, not `wait job`.
- `haetty wait` today has the kinds `pid`, `file`, `screen`, `event`, `worker` (`crates/haetty-gui/src/help.rs:64`); no `job`.
- The Fleet model (design/16 §16.3): one overlay grouped by machine; rows are sessions and workers with their state;
  live reads every 2 s only while the screen is open; a machine not connected shows its last list with `as of`; the
  screen never starts a connection or a login; at most 200 rows per host; "Hosts without the daemon show only their open
  SSH tabs and those tabs' OSC 7501 marks". A job row would be a new row kind, read on a minutes-long interval through
  a master connection: it fits the "as of" display, not the "live while open" model, and it would be the first row kind
  for a host without the daemon that comes from a scheduler.
- Where J sits against the north star: design/14 line 429-438 says plainly that none of the four points names compute
  jobs and that every step "pulls haetty further towards" a different product; "not done" is a fair choice.

### Fixtures

- The documents name **pauli and dirac** as the person's own machines (`daemon = yes`; design/14 line 403, design/16
  lines 28 and 169) and **Atlas, Vanda and NSCC** as HPC login nodes (design/14 line 442). **planck appears nowhere in the
  repository** (`grep -rniw planck` over docs, scripts, tools, crates: no hit), so what it is and what scheduler it has
  cannot be told from the documents. The documents also do not say what scheduler dirac has: §14.13.8 says `plain`
  ("systemd-run --user") is for the person's own machines and (c) for pauli and dirac; the only scheduler examples
  (`qsub run.pbs` for atlas) are illustrations, and the real sites' output "comes from the person just before
  implementation" (§14.13.1).
- With the person's note that Vanda has expired and Atlas and NSCC need a VPN and a password, no real HPC fixture is
  reachable from kramers, and none is needed to start: the design's own test plan is no real cluster.
- **What a job stage can test on kramers with fakes** (house style of `scripts/e2e/*.sh`: an isolated sshd or a fake
  `ssh` that records its argument files, `unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE`, fake programs
  in a run folder, `haetty_testkit` isolation): fake `sbatch`, `squeue`, `sacct`, `qsub`, `qstat` that print recorded text
  for each state; the adapter against those texts; "a read with no master makes no connection"; `login expired`; a
  command line with a fake secret in no log; no read with all windows closed; a `plain` job as the real
  `systemd-run --user` with unique unit names; `jobs --json` and the MCP tool equal to the screen.
- **What needs the person's real machine:** the true output formats of the site's Slurm or PBS version (and whether
  `sacct` accounting is on, `MinJobAge`, JSON output availability); a real ControlMaster over a real jump chain with a
  real OTP; a Windows `ssh.exe` multiplexing (not known to work: §14.13.6); a job that really outlives a logout on that
  site. dirac or planck could supply a `plain` or scheduler fixture if the person says what runs there.

**Verdict P3: partly true.** The idea is §14.13's J1; the gist's shape (Fleet rows, `wait job`) differs from the design;
it is gated on the person reopening decision 15.

## P4. Capability negotiation, tailnet relay, `ssh -L`

### Capability negotiation (decision 18 relaxed)

- Decision 18 (design/14 §14.12 line 413): "*Decided 2026-12-05: keep the exact match.* **Versions**: the exact protocol
  match of §14.8, or a range (Rex's way)." §14.8: "Every protocol change bumps the version (§3.6), so a remote daemon
  must speak exactly the local protocol… No translation between versions."
- Code: `VERSION: u32 = 31` (`crates/haetty-proto/src/wire.rs:11`). `read_hello` reads a small `HelloHead` (magic and
  version) first; a differing version gives `HelloRead::Version(n)` (`wire.rs:894-909`), which the bridge answers with
  both versions (`bridge.rs:63`); a test keeps a Hello of version 24 readable as far as the version
  (`wire.rs:1239-1280`). So the Hello is already shaped to be read across versions up to the refusal.
- What negotiation would change in `haetty-proto`: the `Hello` message (`wire.rs:229`) gets a field for capabilities, or
  a reply message does; every client (`client.rs:99`, `observer.rs:49`, `taskclient.rs:27`, the bridge) and the daemon's
  admission change; the version must still bump once for the new shape. The daemon's role checks (`Daemon::message`,
  `lib.rs:818`, and `input`, `lib.rs:1175`) and RULES 153's `Via` handling read the Hello: protected. A relaxed match
  means an old and a new daemon talk; each pair needs tests that the older side's missing capability is refused, not
  guessed.
- **Verdict: collides with decision 18; the person's decision.** The reason the person gave then was "no translation
  between versions"; the repository's remote install (`haetty remote install`, §14.8) already makes the versions equal
  on the person's own machines.

### Tailnet relay between two daemons

- Today (design/14 §14.14, RULES 152 and 153): a daemon listens on its own tailnet address only with `tailnet-listen`
  set, accepts a connection by the order own address, whois, tagged, shared, other user, allow list (`tailnet-allow`,
  node names), logs refusals with node name and reason only; `Via::Tailnet` is set only by the listener and
  `Via::is_remote` governs Report, Observe's reduced list, and the input hold's `Origin::Human` for the connection. It
  serves **a window** (Control or Observe), not another daemon.
- Decision 22 (design/16 §16.7 line 289): "**The route of messages between machines (F1):** (a) a relay through the
  window's bridge: fails at the sender when no window holds the host's link; (b) the local daemon keeps its own links:
  works with the window closed, key or agent logins only, a new kind of process in the daemon; (c) the sender's CLI over
  ssh: one direction only in practice. **Recommendation: (a).** … (b) could follow if (a) proves too narrow." Decided
  2026-12-13 as 22 (a). Design/16 line 79-81 says of (b): "the protected IPC checks gain a daemon-to-daemon path".
- A relay over a tailnet link limited to one machine pair is a variant of (b) and would cross: the IPC role checks (a daemon
  as a client: which role? Report is refused over any remote `Via`), the listener rules 152/153, the message rules of
  design/16 §16.2 (opt-in for each pair, depth 3, rate), and the input hold. It would need a new approval in the
  §16.6 format. Not a first step; (a) has not been shown too narrow (R8 is built and published in 0.11.0).
- **Verdict: collides with decision 22 and touches protected areas; the person's decision, after the Windows PC has run
  the tailnet paths** (the `tn` branch waits for that).

### `ssh -L` helper

- design/14 §14.4 (line 78-81): "ssh is the system's OpenSSH, as in P6: haetty passes no `-A`, `-L`, `-R`, `-D` and no
  `-o` the person did not set". So a helper that makes haetty run `-L` by itself conflicts with that; a helper that shows
  the command (`ssh -L LOCAL:HOST:REMOTE NAME`) and runs it in a new tab on Enter is the pattern of decision 14 (a) and of
  `haetty mcp install`, and conflicts with nothing found. Whether a forward needs a long-lived tab or a background ssh
  is a design question: a tab holds it visibly, which is the reason to prefer it.
- **Verdict: fits as "shown, Enter runs it in a tab"; no protected area; no decision needed if so.**

## The person's decision: stored secrets (P2-B)

**This part is the person's alone. Nothing here recommends building it, and no stage is drafted for it beyond "decide".**

The gist: `haetty-creds`; setting `ssh-host.NAME.cred-store = off | os-keychain` (default `off`); Linux Secret Service and
Windows Credential Manager; `SSH_ASKPASS` with an `__askpass` entry that returns the secret once; `Origin::Human` only;
OTP prompts never filled; one automatic answer per host, then locked; a changed `known_hosts` blocks. The gist itself
says the NORTH-STAR sentence "No credentials handled" needs an exception.

### Every standing text it would change

| Where | Text |
|---|---|
| `docs/NORTH-STAR.md` "Conditions that stay" (line 20) | "No credentials handled: no Claude tokens, no SSH keys, passwords or passphrases." |
| `CLAUDE.md` "Not deleted: safety and permission boundaries", Credentials | "never read, store or forward Claude credentials, OAuth tokens, SSH keys, passwords, the release signing key or gh authentication" |
| `docs/STAGES.md:633-637` "Never changed" | "Credentials, OAuth tokens, SSH keys and passwords, the release signing key and gh auth are never read, stored or passed on." |
| `docs/RULES.md` row 10 | narrower: "Never read, store or forward Claude credentials or OAuth tokens", enforcement `none`; the broader text is in NORTH-STAR, CLAUDE.md and STAGES, so a new row would be needed for any exception |
| `docs/design/01-principles-and-outer.md` §1 item 5 (line 27) and §2 line 168 (the remote tab's hint line `HOST: <ssh's question>` "what the person types goes to ssh only, never shown or kept") | **protected file**: a change is "DESIGN §2 change, approved" |
| `docs/design/14-remote-daemon.md` lines 80, 163, 245, 290, 483, 541, 653 and decisions 20 and 16 | "handles no key or password", "a password or OTP host waits on that tab's line until the person answers there (haetty types nothing into ssh's prompt)", "haetty reads or stores no password, OTP, key, or scheduler account data", TS's "no auth key to keep" |
| `docs/code/haetty-gui.md:189` | ssh gets a terminal of its own with no display, so its question waits on the tab's line; haetty neither keeps nor logs what goes through it |
| `docs/pitfalls.md:94` | with `DISPLAY` set ssh would call `ssh-askpass` when the question has no terminal |
| every `scripts/e2e/*.sh` and `.ps1` | `unset SSH_ASKPASS SSH_ASKPASS_REQUIRE` and similar are the isolation of the tests (a stored-secret helper adds a path the isolation must keep closed) |
| `docs/CHANGELOG.md` known problems (lines 322, 538) | "Git's MSYS `ssh.exe` first on `PATH` cannot show its questions on a remote tab's line"; "a release `haetty remote check` cannot ask a passphrase, password or host-key question" |

How a passphrase or password question reaches the person today: ssh is started with a controlling terminal of its own and
no display (`docs/code/haetty-gui.md:189`; `crates/haetty-gui/src/bridges.rs`, which removes `SSH_AUTH_SOCK`,
`SSH_AGENT_PID`, `SSH_ASKPASS`, `SSH_ASKPASS_REQUIRE` and `DISPLAY` for its test runs at line 1227); the remote tab's
hint line shows `HOST: <ssh's question>` and keys go to ssh only when the person types them; `haetty remote check` runs
ssh without that line in a release build (known problem). `grep -rniI askpass` finds no use of `SSH_ASKPASS` by haetty
outside tests and docs: haetty does not use it today.

### What it would need approved

1. Each "never" sentence above (NORTH-STAR, CLAUDE.md, STAGES "Never changed"): an explicit exception with its scope.
2. Protected: the input hold and `Origin::Human` (an automatic answer is not a key the person pressed at that moment; the
   rule "only a key the person pressed in the window answers one" is written for Claude Code's permission questions, but the
   same spirit is design/14 decision 20). A new `__askpass` client and any daemon message that hands out a secret are an IPC
   path: "the IPC role checks (`Daemon::message`, `Daemon::input`)". design/01 for the hint line if the remote tab's line changes.
3. A dependency for Linux (Secret Service needs a D-Bus session and a running keyring) and Windows (Credential Manager,
   perhaps through `windows-sys` already in the tree): the size report of RULES 6 and "Rust only at run time".
4. Windows: a platform-only feature needs a working counterpart or a documented fallback (CLAUDE.md "Judgement"); the
   Windows PC would check it.

### Risks to weigh

- The secret passes through process memory and a helper process, and `SSH_ASKPASS` is an environment variable that any
  program in the tab inherits; the fixed rule "not logged: typed or shown text" has to cover the helper.
- Which prompt is which is decided from the prompt text ssh passes to the helper: a wrong guess puts a password into an OTP,
  host-key or passphrase question (the gist's lock after one answer limits the harm but also locks out a real retry).
- Hosts with OTP or a VPN (the person's own notes: Atlas and NSCC need VPN and a password): a stored password alone does
  not reach those, and repeated wrong answers can lock an account.
- A key chain unlocked at login makes every program of that login able to ask for the secret; the proposal's limit
  ("Origin::Human only") is a daemon rule, not an operating-system one.
- Exposure of the first connection: a changed host key must stop the answer; the gist says so, and it is the sort of rule
  that needs its own test.

### Narrower alternatives that store nothing in haetty

- **ssh's own multiplexing and agent, already supported by the design.** The person's `~/.ssh/config` with `ControlMaster`
  and `ControlPersist` (design/14 line 80-83: "later connections reuse it when the person's config has `ControlMaster`"),
  and `ssh-agent` or the operating system's agent (haetty passes the person's `SSH_AUTH_SOCK` through in real runs; only
  tests remove it). Login once in a tab, then every later bridge and read reuses it. Nothing to approve; the person's config
  is theirs (CLAUDE.md: shown and approved before any change).
- **Decision 16 (ii), already decided and not built:** haetty's own master per host, started only by the person in a tab,
  with `-O check` and `BatchMode` before every read (§14.13.3). It exists as design only: `ControlMaster` appears in the
  code only in tests and e2e scripts (`grep -rl ControlMaster crates scripts tools`). It could be built without the job
  stages as "log in once" for the bridge; it adds `-o` options to haetty's own ssh commands, the exception to P6's rule that
  decision 16 already granted for job reads.
- **The tailnet way (stage TS, built and published in 0.11.0):** machines on the tailnet need no ssh login at all
  (design/14 §14.14.1: "no ssh login per host for machines already on the tailnet"), which covers pauli and dirac but
  not an HPC login node.
- None of these helps a host that asks for a fresh OTP every time; only the person can answer that, by design.

### How the person could decide

Three answers are possible: (1) keep the rule as it stands (nothing changes; the narrower alternatives remain);
(2) take the narrower alternative with decision 16 (ii) pulled forward, which needs no exception to any "never"; (3) open
an exception, in which case the text of each sentence in the table, and the protected approvals of point 2, are the
things to write, and the person may want the Windows and the OTP cases settled first. No stage is drafted here; the
choice is "decide".

## Order and stage drafts

### Recommended order

1. **Nothing in the current order moves.** The Windows PC's runs of `tn`, `sshlink`, `choices`, `intoff` and `shell`
   come first and are the person's; `intoff` is merged only after its run and the person's word.
2. **design/17's stages** (DF1..DF4, HL0) in the order that file proposes, once the person has answered its §17.7.
3. **AR1** (small, no protected file, optional): `haetty-update` stops depending on `haetty-cc`.
4. **AR2** research: other agent programs' interfaces (documents only), then the person decides Tier 2.
5. **AR3** (only if the person reopens decision 15): J1 with fake schedulers.
6. **Decisions without a stage yet:** P2-B (stored secrets), P4a (capabilities), P4b (relay): each is a question to the
   person first; P4c (the `-L` helper) can be one small stage on its own.

### Draft stages (not in STAGES.md until the person decides)

The format follows `docs/STAGES.md`: title with the point it moves, content, tests, size, protected areas, what the
person decides. Sizes are rough estimates from the neighbouring stages, not measurements.

#### AR1. `haetty-update` without `haetty-cc` (point: none directly; build structure; optional)

- Content: a crate `haetty-json` holding `json.rs` (355 lines, no `use` of anything else in the crate); `haetty-cc/src/lib.rs`
  says `pub use haetty_json as json;` and keeps `pub use json::Json;`; `haetty-update` depends on `haetty-json`.
  `report.rs`, `state.rs`, `settings.rs`, `proxy.rs` are not edited.
- Tests: `cargo tree -p haetty-update | grep -c haetty-cc` is 0; the existing tests of `json` move with the file; the whole
  gate; `tools/check-build-shape.sh` sizes unchanged (the executable is the same bytes up to ordering). Add a row for the
  new crate to design/02 §3.2.
- Size: about 40 lines of manifest and documents; the 355 lines move. The workspace gains a crate (RULES 6: no new
  dependency, so no size report).
- Protected areas: none. Windows: unchanged (pure move; checked by the Windows cross build).
- The person decides: whether a build-structure change that moves no byte of the binary is worth a stage at all (design/02's
  own test is "a second consumer", and the second consumer needs one file).

#### AR2. What other agent programs offer (research, documents only; point 4)

- Content: for Codex, Gemini CLI and OpenCode (and any the person adds), from each program's official documentation: whether it
  emits or asks OSC 7501, hooks or a status output, session and transcript files, how its permission questions are shown,
  whether starting it needs a login. A table in a new `docs/upstream/` file and a design section with the options; nothing
  installed, run or connected to unless the person allows an isolated run. Name the crate or module question
  (`haetty-agents` clashes with `agents.rs` and the sidebar's Agents).
- Tests: none (documents); `tools/check-docs.py` clean.
- Size: one research record; no code.
- Protected areas: none. DESIGN §2 only when a later stage lets the marks appear on a new tab kind.
- The person decides: whether Tier 2 belongs in haetty at all (NORTH-STAR point 3 says "optimised for Claude Code"), and
  whether scraping may ever decide a state.

#### AR3. Jobs as read-only rows (J1, reopened; point 2 and 3)

- Only after the person reopens decision 15. Content: design/14 §14.13.9's J1 as written (settings, `job detect`, one adapter,
  `jobs`, `job wait`, `job log`, the Jobs section, Hosts marks), with the one change the gist asks: whether a job also
  appears as a Fleet row (design/16 §16.3), which needs `as of` rows read on the job interval and a new row kind in
  `fleet --json`.
- Fixtures: fake `sbatch`, `squeue`, `sacct`, `qsub`, `qstat` and a keyboard-interactive test sshd (§14.13.9); a real
  `systemd-run --user` unit for `plain`. The real site texts and a real master with OTP are the person's (dirac, planck or an
  HPC: say which scheduler runs there).
- Tests, size: §14.13.9 (about 900 lines for J1).
- Protected areas: none of the list; DESIGN §2 for the section and marks (approval wording in the stage).
- The person decides: reopen decision 15 or not; the scheduler of dirac and of planck; Fleet rows or a Jobs section only.

#### AR4. A port-forward helper (`ssh -L`; point 2)

- Content: the Hosts screen (or the palette) shows `ssh -L PORT:HOST:PORT NAME` for a chosen host; Enter runs it in a new
  tab, as T1's `tailscale up` and `mcp install` do; haetty adds nothing to the person's ssh arguments itself.
- Tests: `scripts/e2e/ssh.sh` style with the isolated sshd: the command shown equals the one run; no `-L` anywhere else in
  `hosts.rs` (the existing test that allows only `-t` stays); Windows: `ssh.exe`, unverified.
- Size: about 200 lines. Protected areas: none; DESIGN §2 only if a new Hosts line is shown (then the approval wording).
- The person decides: nothing, unless the person wants haetty to run it without a tab.

#### Not drafted (the person's decisions first)

- Stored secrets (P2-B): "decide" only (section above).
- Capabilities in `Hello` (decision 18) and a daemon-to-daemon relay (decision 22 variant): design questions to the person;
  if answered yes, each is a protected-area stage in the §16.6 format with its own approvals.

### Lined up with design/17

design/17 §17.6 gives DF1 (syntax colours in the diff screens), DF2 (the docked diff panel), DF3 (a live panel and more
sources), DF4 (Windows and remote checks) if option (a) is chosen, and HL0 (research on driving Claude Code headlessly,
only if (b) is to be explored). The proposed single order: the Windows PC's open branches (the person's) -> DF1 -> DF2 ->
DF3 -> DF4 (DF2 and DF3 carry DESIGN §2 and permission-path approvals of their own) -> AR1 (optional) -> AR2 (research,
documents only, can run beside any DF stage because it shares no file) -> AR4 -> AR3 (only if decision 15 is reopened).
HL0 and AR2 are both research and could be one session. DF1..DF4 work in `haetty-gui` and DESIGN §2; AR1..AR4 share
no source file with them; only `docs/STAGES.md` and `docs/HANDOFF.md`, which the coordinator edits, are common. The
gist's "driving Claude Code" idea sits in HL0, not in P1..P4.

## Not verified

- **The proposal's full text was not read.** Everything above is about the five-point gist the person wrote.
- **Anything about outside programs** (Codex, Gemini CLI, OpenCode, their hooks, OSC 7501 support, session files), about
  `ssh`'s `SSH_ASKPASS` behaviour and about Secret Service and Credential Manager: no source was read; the document says what
  would have to be researched. The OpenSSH facts used here are those already quoted in design/14 §14.13.
- **Anything about the clusters:** Atlas, Vanda, NSCC, and the machine called planck (not in the repository). What scheduler
  dirac has is not in the documents.
- **Windows:** no claim about Windows behaviour was checked; the intoff branch's behaviour on Windows is unrun.
- Line counts and dependency edges are from `wc -l`, `grep` and `cargo tree --offline` at `c88bf3c`; nothing was built, so
  that no hidden `cfg` edge exists was not tested.
- Sizes of the stage drafts are estimates.
