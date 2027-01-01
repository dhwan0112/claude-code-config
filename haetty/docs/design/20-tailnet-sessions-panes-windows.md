# 20. Other devices' sessions over the tailnet, panes in a window, several windows (design only)

**Status: decided 2026-12-24 14:15 KST, "전부 권고대로" (all as recommended): §20.8, record [history/2026-12-24-design20-decisions.md](../history/2026-12-24-design20-decisions.md); stages in STAGES "PV". Built: MV1 (two panes, [record](../history/2026-12-24-mv1.md)).** Written 2026-12-24. The person's words, 2026-12-24 13:04 KST, relayed from another
session: "내가 haetty를 윈도우에서 띄우고 같은 테일스케일 내의 다른 해티 세션들도 볼 수 있게 (인증코드로 연동? 같은 네트워크면
바로?) 멀티세션뷰는 서브라임 텍스트 멀티뷰같이" (I start haetty on Windows and can also see the other haetty sessions on
the same Tailscale; pairing by a code, or at once when it is the same network?; the multi-session view like Sublime
Text's multi-view). Added the same day: "여러 창 띄울 수 있게 하는 방향도" (also the direction of opening several
windows), meant as several haetty windows next to the panes of one window.

The first step of the panes was approved at 13:00 KST as "two panes, saved in tab sets, one pane when the window is
narrow" ("1~3번 권고대로", stage MV1), and the font is always the IBM Plex family ("폰트는 항상 ibm plex계열로"); both
are recorded in the decisions record above (Q14, Q15).

This is a document only: no code, protocol, setting, test or reference frame changed. Every new screen element is a
DESIGN §2 change, and the role and input changes touch protected areas, so nothing here is built before the person
approves a stage's scope (§20.8). Sublime Text is a reference for which layout features an editor offers, nothing
more: no screen, icon, colour or text of it is copied. Written on kramers, branch `windows/2026-12-24-tnview` from
`main` `eba098c` (protocol 32); facts about the code were read there (paths and lines below), nothing was run against
a real tailnet.

## 20.1 What exists, and what each part reuses

| What | Where (main `eba098c`) | Reused by |
|---|---|---|
| The daemon's tailnet listener (stage TS): binds only this node's tailnet addresses, `tailnet-listen = off \| on \| observe` (default `off`), port 47501, `tailnet-allow` (empty = nobody), the admission order of design/14 §14.14.4 | `crates/haetty-daemon/src/tailnet.rs`, `tailnet/admit.rs`, `tailnet/listener.rs`; RULES #152 | Part 1 entirely: it stays the boundary |
| `Via::Tailnet { node }`, set only by the listener; one `Via::is_remote` for every rule that treats a remote client differently (Report and Task refused, Observe's reduced `ListSessions`, the daemon's environment for `Create`); tailnet input held to `Origin::Human` during a permission wait | `crates/haetty-proto/src/wire.rs:74-99`, `crates/haetty-daemon/src/lib.rs:402-440`, `roles.rs`; RULES #153, #171 | Part 1's view and input rights (§20.3.4) |
| Roles `Control \| Observe \| Report \| Task`; Observe may list, attach and read, never type | `wire.rs:66`, `roles.rs:15-40` | §20.3.4 (a new `View` role beside Observe) |
| The Hosts screen: `~/.ssh/config` hosts and every `tailscale status --json` peer in one list; Enter tries the tailnet first (2 s connect, 3 s answer, as `Role::Control`), then the ssh bridge for `ssh-host.NAME.daemon = yes`, else plain ssh; refusals shown as a line | `crates/haetty-gui/src/hosts.rs:308-409`, `app_hosts.rs:160-240`, `tsway.rs` | §20.3.2 enrolment, §20.3.3 the device list |
| The `ts` mark on a tab reached over the tailnet (`pauli ts`) | `tsway.rs:34-40`, `app.rs:300-303` | panes and windows show it unchanged |
| Remote tabs of **several hosts in one window**: one link per host, each tab uses its own host's client | `app_remote.rs:15-20, 74-91, 305-342` | Part 2 needs nothing new for "each pane another machine" |
| Reconnects: back-off 1, 2, 4, 8, 16, 30 s, silence limit 45 s, no retry after a login or host-key failure; keys are never queued across a drop | `bridges.rs:17-58`, `app_remote.rs:369-421` | §20.3.9 |
| Exact protocol match; `Refused` names both versions (`remote haetty X (protocol N), here …`) | `crates/haetty-proto/src/client.rs:930-937`, `tsway.rs:101-110`; decisions 18, 29 | §20.3.8 |
| The session browser (Ctrl+Shift+O): `Query::ListConversations` to every link that is up, ssh or tailnet | `app_sessions.rs:79-90` | §20.3.3, but see F4 |
| The Fleet screen (Ctrl+Shift+F): one section per machine, live rows through the link when it is up, else the cached list with `as of`; "Waiting for you"; the screen never opens a connection | `app_fleet.rs:81`, design/16 §16.3 | §20.3.3: the list of other devices' sessions is the Fleet screen |
| `ListSessions` → `SessionInfo`: id, program, title, cwd, state, created, cols, rows, attached, Claude session, attention, busy, turns, report, observable, messages (no host: the GUI keys by link) | `wire.rs:171` | the device list's rows |
| `GetScreen`: a text snapshot, Observe only, observable sessions only | `wire.rs:424`, `lib.rs:644` | a preview line in the device list (later) |
| `haetty remote tailnet-setup`: the systemd user unit on Linux, Enter only (RULES #154) | `crates/haetty-gui/src/tailnet_setup.rs` | §20.3.5 enrolment step |
| **Windows listener, not in main:** branch `windows/2026-12-18-tn` (`e96974c`, one commit, merge base `08863f8`, 122 commits behind main): LocalAPI over the named pipe, the bind list from status, `tailnet-setup` as a Task Scheduler entry, `--uninstall`; Linux-checked only, 13 assumptions open | `history/2026-12-18-windows-tailnet.md` on that branch; waiting-for-person 11 | §20.3.10 |
| One OS process per window; `Move tab to new window` (palette only) detaches the tab and starts `haetty gui` with `HAETTY_ATTACH=<sid>`; refused for a remote tab and for the only tab; `handoff --to new-window` likewise (refused with `--host`) | `app.rs:117-124, 571, 1662-1688`, `coord.rs:411-431`, `msgcli.rs:551-587`, `hostrun.rs:261` | Part 3 |
| A window started that way is `secondary`: it does not rotate or restore tab sets and does not save `last` | `app.rs:755-783, 1343` | Part 3, §20.5.6 |
| "Attach detached sessions" takes only sessions with `attached == 0`; the Sessions screen says "open in another window" | `app.rs:1214-1222`, `app_sessions.rs:192, 235` | Part 3's merge-back |
| Two Control clients may attach one session; frames go to each; `Resize` and `Focus` are last writer wins; input from any client goes through in arrival order | `roles.rs:55, 96-113, 278-350`, `lib.rs:785-797` | §20.5.4 |
| Tab sets: `tabs/{last,previous,saved,closed}.tsv`; columns name, folder, program, args, Claude session, active, custom, claude_args, host, remote_id, ts | `crates/haetty-gui/src/tabsets.rs:21-126` | §20.4.7, §20.5.6 |
| One composed cell grid per window: tab bar row 0, the active tab's screen at column 0, the sidebar at the right (docked from `max(121, width + 40)` columns, 42 wide), the diff dock (DF2) left of the sidebar, full-screen views over it | `ui.rs:874-1012`, `app.rs:2413-2554`, `sidebar.rs:110-120`, `app.rs:3759-3768` | Part 2: the diff dock is the nearest thing to a pane (a second area beside the program, the program's grid narrowed once by the person's act) |
| Keys: an `Action` enum, defaults, `keybind = CHORD=ACTION` in the config file; Ctrl+Shift T W P D S A O K F E G R N C V, Tab and 1–9 are taken; Alt+1–9 = go to tab | `crates/haetty-gui/src/keymap.rs:4-50, 336-386`, `config.rs:1097-1107` | §20.4.3 |
| Mouse: one hit-test for the whole window; the program is assumed at column 0; selection is tied to one session's area | `app.rs:2214-2245, 2629-2641, 3507-3626`, `app_select.rs:26-89`, `mouse_route.rs` | §20.4.8 needs a per-pane origin |
| Fonts: system fonts through fontdb; `font-family`, `font-size` (11); Linux defaults DejaVu Sans Mono, Noto Sans Mono; Windows Cascadia Mono, Consolas; a CJK fallback list; nothing bundled. FP (2026-12-25, branch `haetty/fp`): both platforms' defaults start with IBM Plex Mono and the fallback list with IBM Plex Sans KR, the lists above after them; a written `font-family` is still tried first; nothing bundled | `crates/haetty-gui/src/font.rs:9-98`, `config.rs:1151-1173` | F8 |
| Window position, size and monitor: **not saved** (size from `--cols/--rows`, 120x36) | `main.rs:447-472`; the `ui` state file holds only the sidebar's state | §20.5.7 |

## 20.2 Findings made while reading (they change the design)

- **F1. An Observe client can attach any session, observable or not** (read in the code, not run; fixed for remote
  observers by stage TV0, [record](../history/2026-12-24-tv0.md)). `roles.rs:34` allows
  `Attach`, `Detach`, `NextFrame` for every role, the `Attach` arm (`roles.rs:96-113`) has no `observable` check, and
  `push_frames` (`lib.rs:785-805`) sends to every subscriber. `GetClaude`, `GetSessionLog`, `GetRows`, `GetPatches`,
  `GetMessages` (`roles.rs:175-187`) and `GetScreen` (`lib.rs:644`) do check it, and `docs/code/haetty-daemon.md`
  ("An observe-only client gets observable sessions only") says Attach should too. So an observer, also one over
  the tailnet in `tailnet-listen = observe`, which sees a non-observable session only as its id in the reduced list,
  can still attach that id and get its screen frames. `roles.rs` is a protected area: not changed here; a small
  stage TV0 (§20.6) with a test in `tests/observe.rs` and `tests/tailnet.rs` is proposed. Found when TV0 was
  written: a **local** Observe client attaching any session is relied on (`haetty status --screen ID`, `cli.rs:70-95`,
  "for scripts and tests", used by `scripts/e2e/remote.sh`, `ssh.sh`, `regression.sh`, `connections.sh`, `tailnet.sh`
  and Windows twins). A local client runs as the same OS user and could connect as Control, so the gap is a boundary
  only for a **remote** observer (`Via::is_remote`: a bridge or the tailnet), the same condition as the reduced
  `ListSessions`. TV0 closes it there.
- **F2. Closing a window ends every session it shows, remote ones too.** `close_window` (`app.rs:3677-3686`) runs
  `close_tab` for every tab, which sends `Close` and then `Detach` (`app.rs:1492-1515`), also through a link to a
  remote daemon and for a session another window also attaches. Ctrl+Shift+W on a remote tab does the same. For the
  person's case (open kramers' Claude Code from the Windows PC, close the Windows window) that ends the session on
  kramers. §20.3.6 and §20.5.5 propose "close = detach" for sessions this window did not start alone.
- **F3. Two windows on one session fight over its size.** `Resize` is last writer wins (`roles.rs:338-342`), and each
  GUI resends whenever its own grid changes (`app.rs:1456-1469`). §20.5.4.
- **F4. A host reached only over the tailnet is invisible to the session browser and Fleet.** Both list only the local
  machine and `ssh-host.NAME.daemon = yes` hosts (`app_last.rs:68-69`, `app_fleet.rs:81`); the session browser asks a
  tailnet link but does not show its answer; continuing a closed conversation also needs `daemon = yes`
  (`app_remote.rs` `resume_remote`). `haetty fleet` and `haetty sessions` (CLI) make no network connection at all.
- **F5. There is no discovery.** Every tailnet peer is a row on the Hosts screen, but nothing knows which of them runs
  a haetty daemon until the person presses Enter (§14.14.5: "No probing in the background").
- **F6. `tailnet-listen = observe` refuses the window.** The GUI always dials as `Role::Control` (`tsway.rs`), so a
  daemon in observe mode answers `Refused`. Observe mode is usable today by tools only.
- **F7. Two windows that both restore tab sets would race** (inferred from the code, not run): only the primary window
  saves `last` (design/03: "last writer wins"), and `open_saved_remote` checks only its own tabs
  (`app_remote.rs:485-490`), so a second primary window could attach the same remote sessions again.
- **F8. IBM Plex is not in the repository.** No file names it; the font decision exists only in the person's words.
  The mockups below are cell grids, drawn by haetty in whatever `font-family` names; for the person's screen that is
  IBM Plex Mono (Latin) with a Hangul fallback of the Plex family (IBM Plex Sans KR is proportional; in haetty's grid a
  Hangul character takes two cells either way). Whether haetty names Plex as its default or bundles it is §20.8 Q14.
  State (stage FP, 2026-12-25, branch `haetty/fp`, not yet on `main`): Q14's recommended option is built: `font.rs`
  names IBM Plex Mono first among the primary defaults and IBM Plex Sans KR first in the fallback list, on Linux and
  Windows, with the lists of before after them; nothing is bundled. Record:
  [history/2026-12-25-fp.md](../history/2026-12-25-fp.md).
- **F9. Versions today.** kramers' stable is 0.11.0 (protocol 31), the Windows PC's 0.12.0 (protocol 32)
  (HANDOFF §1). With the exact-match rule they refuse each other: the person's first try from Windows to kramers'
  stable daemon would show `remote haetty 0.11.0 (protocol 31), here 0.12.0 (protocol 32)`.
- **F10. The person's main case does not wait for the Windows listener.** A Windows *window* viewing kramers and
  pauli needs only the GUI's TCP dial, which is on main (`tsway::dial`, `transport.rs:469`). The Windows *listener*
  (waiting item 11) matters only when another device wants to see the Windows PC's sessions.

## 20.3 Part 1: the sessions of the person's other devices on the tailnet

### 20.3.1 Goal and what the person sees

On the Windows PC the person opens haetty, presses Ctrl+Shift+F (or "Devices" in the palette), and sees every device
of theirs that runs haetty, each with its sessions; Enter on a session opens it in a tab (or in the focused pane,
Part 2). The screen is the Fleet screen with tailnet devices added, not a new screen.

```
 Fleet                                                     r refresh · enter open · v view only · esc back
 Waiting for you  pauli · rapid-fe (asks: Bash)
 
 this machine (winpc)                         connected · protocol 33
   ● haetty:main      claude   working        2 m
 kramers ts                                   connected · protocol 33
   ● rapid:main       claude   waiting for you  Bash(cargo xtask hook pre-commit)
   ○ ~/projects       zsh      idle
 pauli ts                                     connected · protocol 33 · view only
   ● rapid-fe         claude   asks           1 question
 dirac ts                                     haetty 0.11.0 (protocol 31) · update haetty on dirac
 planck                                       no haetty answered on the tailnet
 laptop ts                                    not allowed · on laptop: haetty tailnet allow winpc
```

Drawn in the IBM Plex family (F8); greys only, the existing Fleet frame; `●` and `○` are today's state glyphs. The
right-hand words are the only new texts: `view only`, the version line (today's text), `no haetty answered on the
tailnet`, and `not allowed · on NAME: COMMAND`.

Enter on `kramers ts · rapid:main` opens a tab `rapid:main · kramers ts`. In a view-only device's tab the keyboard
reaches nothing; the tab's line says so (§20.3.4).

### 20.3.2 Pairing by a code (A) or the same account (B)

The person's two ideas, side by side with what the code does today. "Same network" in the person's words is read as
"the same Tailscale account": a tailnet can hold several people's devices, and the listener already tells them
apart.

**What today's rule already refuses** (§14.14.4, RULES #152, at every connection, before `Hello`):
a connection not on this node's tailnet address; a peer that is one of this node's own addresses (so no local OS user
gets in through 100.x); a failed whois; a tagged node (servers, CI); a node shared in from another tailnet; a node of
another Tailscale user; a node of the person whose name is not in this machine's `tailnet-allow` (empty = nobody);
a version that differs. WireGuard encrypts the stream and authenticates the node by its key.

| Threat | Today's (B) rule | A pairing code (A) adds |
|---|---|---|
| Another person's device on the same tailnet | refused (other user) | nothing more |
| A shared-in node, a tagged server | refused | nothing more |
| A device of the person not meant to connect | refused unless its name is in `tailnet-allow` | nothing more (the code is the same consent, typed instead of written) |
| A local user of the listening machine through 100.x | refused (own address) | nothing more |
| **Another OS user on an allowed device** (a lab PC signed in to the person's Tailscale, used by others) | **not refused**: whois names the node and its Tailscale user, not the OS user | refused, if the code's secret is kept in a file only the person's OS user can read |
| A new device that takes an allowed name (an old device removed and a new one given its name; how Tailscale reuses names was not checked here) | **not refused**: `tailnet-allow` matches names | refused; but pinning the entry to the node's `StableID` (whois `Node.StableID`, §14.14.2) does the same without a code |
| Someone with the person's Tailscale login who adds a device and names it like an allowed one | not refused by name | refused; a `StableID` pin also refuses it |
| A lost device still signed in | not refused until removed | **not refused either**: its stored secret is on the lost device |
| Malware running as the person on an allowed device | not refused | not refused (it reads the secret) |

What (A) costs:
- **A stored secret.** After pairing, the window keeps a token per device and the listener a hash per client: the
  first secret haetty would create and keep. NORTH-STAR says "No credentials handled", and waiting item 23 (stored
  secrets) is open and the person's alone; even haetty's own token needs that ruling, with Windows file permissions,
  rotation and loss settled.
- A pairing screen on both sides, also for a headless listener (pauli, dirac have no window: the code would be shown
  by a command run over ssh).
- One more refusal kind and its tests; the protocol carries the token in `Hello` (protocol change).

**Recommendation: (B), today's same-account rule kept as the boundary, with three changes, and (A) not built.**
1. **Pin and grade the allow entries:** an entry names a device and carries a right, `view` or `input`; the
   listener stores the device's `StableID` beside the name at the first grant, so a renamed or re-added device does
   not match (closes rows 5 and 6 of the table without a secret).
2. **Grant without editing the config by hand:** on the listening machine, `haetty tailnet allow NAME [--input]`
   (or Enter on the device row of that machine's own Hosts screen, with a `view`/`input` choice), `haetty tailnet
   deny NAME`, `haetty tailnet list`. These run only from the person on that machine, never through the network. When
   the window is refused `not allowed`, its row shows the exact command to run on that machine (mockup above).
3. **No "all my devices" shortcut**: empty stays "nobody" (decision 33c). The listener stays `off` by default.

Why not (A): the only case (A) covers and (B) with pins does not is another OS user on an allowed device, and that is
avoided by not allowing such a device as a client (it can still be a listener: its own users cannot reach its
listener, F row 4). (A) brings the first stored secret and needs item 23's answer first. If the person does have a
shared device that must connect as a client, (A) can be added later as a second factor on top of (B), not instead
of it.

### 20.3.3 Finding the devices

Options:
- (i) **Nothing new**: the person adds `ssh-host.NAME.daemon = yes` per host (today; F4).
- (ii) **Known devices**: the devices this window reached over the tailnet once (kept in the state directory), plus
  `daemon = yes` hosts. No probing; a new device appears after the first Enter on the Hosts screen.
- (iii) **The person's own devices, asked when the screen opens**: from `tailscale status --json`, the peers that are
  online, untagged and owned by `Self.UserID`; one TCP connect to the port (2 s), `Hello` and `ListSessions`, at most 8
  at a time, **only while Fleet or the session browser is open** and on `r`. Nothing in the background, nothing to
  other people's devices.

**Recommendation: (iii)**, which changes §14.14.5's "no probing" (written to avoid noise in other people's logs:
(iii) asks only the person's own devices). A device that refuses shows why (`not allowed`, a version), one that does
not answer is listed as `no haetty answered on the tailnet` and asked again only on `r`. The listening side logs a
refused try as today (one line, node name and reason). (ii) is the fallback if the person declines.

Fleet's rule "the screen never opens a connection" (§16.3) was made so that no ssh login is started by a screen.
Tailnet connections need no login, so the rule becomes "opens no ssh connection; opens tailnet connections to the
person's own devices while it is open, and closes the ones no tab uses when it closes". The session browser gets the
same machine list (F4 fixed).

### 20.3.4 Seeing only, or typing too

**A new role `View`** for the person's window on another device, beside Observe (for tools):

| | Observe (tools, today) | View (new) | Control (today) |
|---|---|---|---|
| Which sessions | observable ones only (F1 to be fixed) | all | all |
| List, attach, frames, Claude state, sidebar data | observable only | yes | yes |
| Keys, paste, mouse reports, resize, create, close, set observable, end process | no | **no** | yes |
| Answer a permission question | no | no | only `Origin::Human` (TS-2, unchanged) |

Why a new role and not Observe: Observe means "a program reads sessions the person opened to programs"; widening it to
all sessions would widen every tool's view (`haetty mcp`, `screen`, `events`). Why not Control with the GUI simply
not sending keys: the boundary must be in the daemon, like every other role rule.

- The device's right comes from its allow entry (`view` → only `View` accepted; `input` → `Control` or `View`).
  Entries written before this change (bare names) keep today's meaning, `input`, so nothing that works today stops.
- The window asks for Control first; a `view` device answers `Refused: view only`, and the window connects again as
  View without retrying Control (one extra round trip, no new `Welcome` shape). `tailnet-listen = observe` then also
  admits View (F6 fixed), since View never types.
- On screen: a view-only tab gets a dim `view` after `ts` (`rapid-fe · pauli ts view`). A key typed there is not sent;
  the tab's line says `view only · on pauli: haetty tailnet allow winpc --input`. A permission question shows its
  attention mark as always, and the line says `asks on pauli · answer there, or allow input from this device`.
- Size: a View client never resizes the session. Its pane shows the session at the session's size, clipped at the
  right and bottom or padded with blank cells, with a dim `120x36` after the title while the sizes differ.

### 20.3.5 Defaults and the first setup

- `tailnet-listen` stays `off` on every machine (decision 33). Recommended: keep it.
- The first setup on a listening machine, in one place: `haetty remote tailnet-setup` (existing) gains a step
  "allow which device, view or input?" that writes the allow entry, shown first and run on Enter like its other steps
  (RULES #154). Machine settings (`loginctl enable-linger`) stay printed steps the person runs.
- The window side needs nothing: Tailscale running and signed in as the person.

### 20.3.6 Removing a device, a lost device

- **Remove:** `haetty tailnet deny NAME` on the listening machine (or its Hosts screen) removes the entry and closes
  that device's open connections at once (a closed connection's tabs show `refused by kramers: not allowed` and stop
  retrying).
- **Lost or stolen device**, in this order, shown in the docs and on `haetty tailnet list`'s help:
  1. Tailscale's admin console: remove the device or expire its key (the person's; haetty never touches the
     console, §14.11). This cuts it from every machine at once, also those with no haetty.
  2. On each listening machine `haetty tailnet deny NAME`; with the `StableID` pin a re-added device never matches the
     old entry anyway.
  3. Sessions it had open keep running on their machines (nothing ends a session on a drop).
- **Closing a tab is not ending the session** (F2): a tab of another device's session closes with Detach only; the
  hint says `detached · still runs on kramers`, and ending it is a separate palette action `End session on kramers`
  (Control and `input` only). §20.8 Q5.

### 20.3.7 Shared devices, other accounts

- Another person's device, a shared-in node, a tagged node: refused as today, with the reason on the row.
- A device signed in to the person's Tailscale and used by other people: recommended never to be allowed as a client
  with `input`; `view` only if at all (§20.3.2). It may listen safely.
- A machine whose Tailscale is signed in to another account: today's `tailscale: in use by another account` line on
  the Hosts screen (`history/2026-12-19-tailscale-in-use.md`); its listener does not start.
- Two Windows users on one PC: tailscaled serves the user who uses it; the other user's daemon logs `whois failed
  (tailscaled: in use by another user)` and does not listen (§14.14.6).

### 20.3.8 Different protocol versions

- The exact match stays (decisions 18, 29). The row shows today's text, `haetty 0.11.0 (protocol 31) · update haetty
  on dirac`; nothing is retried until `r`, and no session row is shown (the protocol does not promise their shape).
- The first exchange (`Hello` with magic and version, `Refused` with a reason) must stay readable across versions,
  so that the line can always be shown: a rule with a test that decodes a `Refused` of the previous protocol.
- `haetty remote install` is offered only for a device with ssh; a tailnet-only device gets the "update there" text.

### 20.3.9 When the connection drops

- Today's back-off and silence limit (§20.1). The device's section shows `as of HH:MM` and its last rows; its tabs
  keep their last frame dimmed with `connection lost · reconnecting (4 s)` on the tab's line; keys are never queued.
- A tailnet-only device has no ssh fallback; a `daemon = yes` host falls back to the bridge as today (decision 33b).
- Sleep and wake of the window machine: the links reconnect; the remote sessions ran on.

### 20.3.10 What is left of the Windows listener

Needed only for the Windows PC as a listener (F10):
1. The Windows PC runs the record's list on `windows/2026-12-18-tn` (the `cargo test` runs, `haetty status` saying
   "listening on N address(es)", Enter on the `ts` row from a Linux window and the refusals, the pipe probe as a
   non-administrator, the `tailnet-setup`/`--uninstall` cycle and any console flash or firewall prompt).
2. The two pipe assumptions of item 11: no token on the pipe; only an administrator can create a pipe under
   `ProtectedPrefix\Administrators\`.
3. A Windows twin of `tests/tailnet.rs`'s 15 cases (not built on the branch).
4. Rebase or merge onto main: the tailnet sources are untouched on main since the merge base, but `gui/src/main.rs`,
   `help.rs`, RULES, CHANGELOG, HANDOFF and both `docs/code` files changed (rough `git diff --stat`, not a trial
   merge).
5. Then this design's TV2 on Windows: the `View` role and pins are platform-neutral, the firewall and sleep checks
   are the Windows PC's.

### 20.3.11 Protected areas and protocol changes of Part 1

| Change | Protected / §2 | Protocol |
|---|---|---|
| TV0: `Attach` of a remote Observe client limited to observable sessions | IPC role checks (`roles.rs`) | none (behaviour) |
| `Role::View`, its row in `Daemon::message`, its refusal of every input in `Daemon::input` | IPC role checks; the permission-prompt path (View can never answer) | new role value, protocol 33 (34 with G5 since the rebase onto `main`) |
| Allow entries with a right and a `StableID` pin; `Refused: view only`; `deny` closing live connections | the new listener boundary (TS-3's area) | the refusal text only |
| Discovery on screen open (§20.3.3 (iii)); Fleet and session browser opening tailnet links | design/14 §14.14.5 and design/16 §16.3 rules | none |
| Close = detach for another device's session; `End session on HOST` | none protected; a behaviour change | none |
| Fleet rows of tailnet devices, `view`, `not allowed · on NAME: …`, `no haetty answered`, the view-only lines | DESIGN §2, reference frames | none |
| A `Refused` that stays decodable across versions | none | a compatibility rule |

## 20.4 Part 2: panes in one window

### 20.4.1 The model

Sublime Text's multi-view gives each pane ("group") its own tabs and offers fixed layouts (one, two to four
columns, two or three rows, a 2x2 grid); a tab moves between groups; focus moves between groups. haetty takes the
same model:
- A **layout** is column edges and row edges as fractions (`cols = 0, 0.5, 1`; `rows = 0, 1`) and a list of
  **cells**, each a rectangle on those edges. Columns, rows and the grid are all such layouts, so the first stage's
  two panes and the later grid share one model and one file format.
- Each cell is a **pane** with its own tab list and active tab. A tab (a session) lives in exactly one pane of one
  window. The tab bar of a pane shows only from two tabs in it (§2.1's rule, per pane).
- One pane has the **focus**: it gets the keyboard, the sidebar shows its active tab, the status line rules apply to
  it. Only the person's key or click moves the focus; no event does (§2.1).
- At most 4 panes (Q7).

### 20.4.2 What it looks like

Two panes side by side, each a different machine, the sidebar docked (a 250-column window):

```
 haetty:main  rapid:main · kramers ts        │ rapid-fe · pauli ts view                    │ Lead
                                             │                                             │ opus · high
 > cargo xtask hook pre-commit               │ ● Running Fe-O labels on pauli              │ Agents
   fmt ok · clippy ok · comments ok          │   step 41/388                               │ └ worker sonnet …
                                             │                                             │ Files
                                             │                                             │ Log
 ─────────────────────────────────────────────┴─────────────────────────────────────────────┤
```

- The separator is the existing dim grey line (`│`, `─`), one cell wide; no accent colour.
- Focus: the focused pane's active tab title is drawn in the normal grey and its cursor is solid; the other pane's
  title is dim and its cursor hollow. Nothing else changes (like `sidebar-focus`).
- A pane's own status line, when its tab has one (§2.1), is the pane's last row.

Narrow window (below `2 × pane-min-cols + 1` columns): one pane, the focused one, at full width; a dim `1/2` at the
right of its tab row says another pane exists:

```
 rapid:main · kramers ts                                                    1/2
 > cargo xtask hook pre-commit
```

### 20.4.3 Keys

Free today among the application chords: Ctrl+Shift B H I J L M Q U X Y Z, the arrows, `[ ] - = \`, and Alt+Shift
with digits. Proposed defaults (every one rebindable with `keybind`, every one also in the palette):

| Key | Action | Stage |
|---|---|---|
| Ctrl+Shift+\\ | split the focused pane to the right (two columns) | MV1 |
| Ctrl+Shift+- | split the focused pane down (two rows) | MV1 |
| Ctrl+Shift+←/→/↑/↓ | focus the pane in that direction | MV1 |
| Ctrl+Shift+Alt+←/→/↑/↓ | move the active tab to the pane in that direction | MV1 |
| Ctrl+Shift+X | close the pane: its tabs join the neighbouring pane (nothing closes) | MV1 |
| Ctrl+Shift+M | show the focused pane alone / back (the others keep their sessions and PTY sizes) | MV2 |
| Ctrl+Shift+Alt+= / - / 0 | widen / narrow the focused pane by one step (5 %) / equal sizes | MV2 |
| Alt+Shift+1 … 4 | one, two, three, four columns | MV2 |
| Alt+Shift+5 | 2x2 grid | MV2 |
| Alt+Shift+8 / 9 | two / three rows | MV2 |

Two cautions: Ctrl+Shift+arrows select words in some programs' own key handling (haetty takes them before the
program, as it takes every Ctrl+Shift chord); Alt+Shift is Windows' default "switch input language" hotkey when more
than one language is installed (the person types Korean): whether Alt+Shift+digit reaches haetty there is Windows
unverified, so the Alt+Shift presets come only in MV2 with a Windows check, and the palette always works.

### 20.4.4 Resizing panes and moving tabs

- **Drag a separator** with the mouse: the outline moves while dragging; each affected session gets one `Resize`
  when the button is released, not during the drag (every resize makes Claude Code redraw the whole screen, §2.1).
- Keys as above; each key press is one resize.
- **Move a tab**: the key, the palette ("Move tab to pane…"), or (MV2) dragging its label onto another pane's tab
  row. The session is not restarted; it gets one `Resize` to its new pane.
- **Split with a tab** (MV2): dragging a label onto a pane's half splits that pane there.
- An **empty pane** stays (an exiting program does not change the layout): it shows `empty · Ctrl+Shift+T new tab ·
  Ctrl+Shift+X close pane` in dim grey.

### 20.4.5 Each pane another machine

Nothing new is needed: a tab carries its host (§20.1), the links are per host per window. A pane whose host drops
shows the reconnecting line on its own tab only. "Open in pane →" on a Fleet row (Part 1) opens the session in the
pane to the right of the focused one, or splits when there is one pane.

### 20.4.6 The same session twice

Within one window a session lives in one pane (Sublime can clone a file view; a terminal session has one size and
one cursor, so a clone would show the clipping of §20.5.4 inside one window for no gain). Two windows showing one
session: §20.5.4.

### 20.4.7 Saving the layout in tab sets

- Each tab row gets a column `pane` (0, 1, …); a new header line holds the layout (`#layout cols=0,0.5,1 rows=0,1
  cells=0,0,1,1;1,0,2,1 focus=0`).
- A file without them (every file today) loads as one pane; an older haetty reading a new file must load all tabs into
  one pane: MV1 checks what today's `tabsets.rs:99-126` does with an extra column and a header line it does not know,
  and adds the test either way.
- `saved` and `previous` sets carry the layout too; "Reopen closed tab" reopens into the focused pane.

### 20.4.8 Mouse, selection, copy

- Every hit-test gets the pane's origin (`pointer_cell`, `tab_px`, the wheel, `dock_hit`, `Over::Term`'s area).
- A click into an unfocused pane only focuses it (not sent to that program), so a click never types into a pane the
  person was not looking at. The wheel scrolls the pane under the pointer without moving the focus.
- A selection never crosses a separator; copy works as today within one pane.

### 20.4.9 The sidebar and the diff panel with panes

- The sidebar follows the focused pane's tab; its width does not change with the focus.
- Not enough width for every pane at `pane-min-cols` and the docked sidebar: the sidebar undocks first (Ctrl+Shift+S
  shows it over the panes, as in a narrow window today), then the panes fold to one (§20.4.2). Q6.
- The diff panel (DF2): MV1 opens the overlay over the focused pane only when a split is shown; docking beside a pane
  is MV2.

### 20.4.10 Permission questions with panes

- The keyboard goes to the focused pane only; no key ever goes to a pane the person has not focused; the focus never
  moves by an event. A question in another pane shows its attention mark on that pane's tab label, as on a tab today.
- The daemon's rules (only `Origin::Human` answers) are unchanged; whether the GUI's choice of the target session for
  a key counts as part of the permission-prompt path is checked against `tools/protected-paths` when MV1 starts (today
  it lists `crates/haetty-cc/src/{report,state,settings,proxy}.rs` and `roles.rs`, not the GUI's key routing).

## 20.5 Part 3: several windows

### 20.5.1 What exists

One process per window (§20.1): "Move tab to new window" (palette only, local tabs only), `handoff --to new-window`.
Missing: a way back, remote tabs in a new window, per-window tab sets, positions, and safe closing (F2, F3, F7).

### 20.5.2 Keep one process per window

Recommended: keep it (winit's one window per `App`, crashes stay apart, the daemon holds the sessions anyway). The
cost of each extra window is one GUI process (font load and glyph cache); MW1 measures it and reports it.

### 20.5.3 Moving tabs and panes between windows

- **The windows must know of each other.** A window registers with the daemon under a window id (`w1`, `w2`, kept
  across restarts) in its `Hello` name; a new Control-only query `ListWindows` returns each window's id, title and
  sessions; a new message `OpenIn { window, session }` (Control, `Origin::Human` only) asks the daemon to tell that
  window to attach the session. Protocol change.
- **Tab or pane to a new window**: as today, plus remote tabs (the new window opens its own link; over the tailnet no
  login is asked; over ssh the login appears on that window's tab line, as for any remote tab).
- **Back**: "Move tab to window…" lists the other windows; "Merge window into…" moves every tab, then the window
  closes with Detach only. MW2.
- Drag a tab out of the window to make a new one: not proposed (winit gives no cross-window drag; the palette and
  keys do the same).

### 20.5.4 The same session in two windows

Options for the session's size:
- (a) last writer wins (today; the windows fight, F3);
- (b) the smallest attached Control window;
- (c) **the window where the person last focused or typed** sets the size, one `Resize` when that changes; the other
  window draws the session at that size, clipped or padded, with the dim `120x36`;
- (d) the first window owns the size until another takes it by a key.

**Recommendation: (c)**: the person's act decides, one redraw per switch, no fight. The daemon keeps each client's
wanted size and applies the one of the client whose `Focus(true)` or input came last (`Focus` exists). `Resize`
handling is in `Daemon::input` (protected). Input: both windows may type (both are the person's windows, Control,
`Origin::Human`); a View window never types.

### 20.5.5 Closing a window

Proposed (F2): a window's close sends `Close` only for local sessions that no other window attaches; every other tab
(another window's session, another device's session) is detached. The close of the last window with local sessions
is unchanged. MW1 for the local part (GUI only, using `attached` from `ListSessions`), TV1 for remote tabs.

### 20.5.6 Tab sets of several windows

- `tabs/last.tsv` becomes a window set: `tabs/last/w1.tsv`, `w2.tsv` … (each with its layout, §20.4.7) and
  `tabs/last/windows.tsv` (id, position, size in cells and pixels, monitor name, scale, maximized). The first window to
  start restores every window of the set by `coord::open_window` (the others start as today's secondary windows, so
  they never rotate or restore on their own: F7 closed).
- A single `last.tsv` of today loads as window `w1`. `saved` sets may hold several windows (Q12).

### 20.5.7 Monitors and positions

- Windows and X11: the position, size, maximized state and monitor are saved and restored; a missing monitor puts the
  window on the primary one, clamped to its visible area; a different scale restores the grid in cells, not pixels
  (the A7 rule of §3.10).
- **Wayland** (Ubuntu's default): winit 0.30.13 documents `inner_position`, `outer_position` and
  `set_outer_position` as unsupported on Wayland (`winit/src/window.rs:674, 699, 730`), so on Wayland only the size
  and the maximized state are restored and the compositor places the window. Said in the docs; no workaround.

## 20.6 Stages

Sizes are estimates in lines of Rust and tests, in the manner of §14.14.8. Each stage keeps the PQ common rules and
the gate; each new screen element comes with its reference frames in the approved commit.

| Stage | Scope | Protocol | Protected / §2 | Size | Tests | Risks |
|---|---|---|---|---|---|---|
| **TV0** | a remote Observe client's `Attach` limited to observable sessions, and its frames stopped when observing is turned off (F1; local observers unchanged) | none | `roles.rs` | ~40 | `tests/observe.rs`, `tests/tailnet.rs`: an observer attaching a non-observable session is denied, an observable one still streams | a tool that relied on the gap (none known: `haetty screen` uses `GetScreen`) |
| **MV1** (approved first step, as relayed) | the layout model, two panes as columns or rows, focus, move a tab to the other pane, close a pane, the narrow rule, the sidebar rule, tab-set columns, per-pane hit-tests | none | DESIGN §2, frames `panes-two`, `panes-rows`, `panes-narrow`, `panes-empty`, in three themes | ~1800 | Xvfb e2e: one `Resize` per person's act and none on events (the resize log); keys reach only the focused pane; a permission question in the other pane gets no key; an old tab set loads as one pane and a new one in an old reader as one pane; idle CPU ~0 %; latency unchanged | hit-test regressions (selection, inline diff, links); Claude Code redraws on every split |
| **TV1** | tailnet devices in Fleet and the session browser (known devices, (ii)); open a session from Fleet in a tab or pane; close = detach for another device's session; `End session on HOST` | none | §16.3's rule, DESIGN §2 rows and lines | ~700 | two instances over the fake LocalAPI: the device's rows, Enter opens, closing detaches (the session still runs), a refused device's line, `as of` after a drop, no ssh started | F2's behaviour change surprises the person once (the hint names it) |
| **TV2** | `Role::View`, allow entries with a right and a `StableID` pin, `haetty tailnet allow/deny/list`, the tailnet-setup step, `view` marks and lines, F6 | 33 | IPC role checks, permission path (View never answers), DESIGN §2 | ~1200 | View can list and watch every session and every input message is denied (unit and `tests/tailnet.rs`); a renamed node with the old name is refused; `deny` closes the live link; bare entries keep `input`; a `Refused` of protocol 32 is decoded | a rule that matches `Role::Control` directly and misses View (a test that walks every `ClientMsg`) |
| **TV3** | discovery (iii) while Fleet or the session browser is open | none | design/14 §14.14.5's rule | ~300 | only own, online, untagged peers are asked; none while closed; at most 8 at a time | Windows Defender Firewall logs or prompts on the listening PC (Windows unverified) |
| **MV2** | 3–4 panes, the grid, presets, drag resize, drag a tab to a pane and to a half, maximize a pane, the diff panel docked beside a pane | none | DESIGN §2, frames | ~1300 | as MV1, plus drag ends with one `Resize`; the Alt+Shift presets on the Windows PC | Alt+Shift on Windows (§20.4.3) |
| **MW1** | per-window tab sets, `windows.tsv`, positions and monitors (not Wayland), restore of every window, close sends `Close` only for local sessions no other window holds | none | none (no new element on screen) | ~700 | two windows restored with their tabs; one window's close keeps a shared session; a missing monitor; X11 position round trip; memory per extra window reported | Wayland limits; the A7 path |
| **MW2** | `ListWindows`, `OpenIn`, move a tab or pane to a window, merge a window, remote tabs in a new window, size by the last focused window (§20.5.4 (c)) | 34 (or with TV2's 33) | IPC role checks (`OpenIn` Control and Human only), `Daemon::input` for `Resize` | ~900 | two windows: one `Resize` per focus switch, no fight; `OpenIn` refused for Observe, View and Program origin; merge leaves every session running | a window that dies between `OpenIn` and its attach (the session stays detached; "Attach detached sessions" shows it) |
| **TS-W** | the Windows listener branch finished (§20.3.10), on the Windows PC | none | as approved for TS (item 11) | the branch + tests | the record's list | the two pipe assumptions |

### 20.6.1 The order proposed for STAGES

A new bundle **PV**, after G2 and before G3 (the person, Q13):

1. **TV0** (small, protected, independent; may run beside any stage).
2. **MV1**: the approved first step; no protocol, no network, gives the person two machines side by side at once
   (with today's Hosts screen Enter in each pane).
3. **TV1**: the person's main ask (from Windows, see and open kramers' and pauli's sessions), no protocol.
4. **TV2**: view and input rights, protocol 33 (34 with G5 since the rebase onto `main`, 2026-12-26); a minor version.
5. **MW1**: several windows that come back as they were.
6. **MV2**, **TV3**, **MW2**: in that order, each on the person's word after using the one before.
7. **TS-W**: on the Windows PC whenever it runs PW work; it does not block 1–6 (F10).
8. **FP** (Q14, added with the decisions): `font-family` defaults to IBM Plex Mono; beside MV1, not before it.

Releases: MV1 and TV1 fit a patch or minor of protocol 32; TV2 and MW2 change the protocol (minor). Each candidate
check as OPERATING says.

## 20.7 What is not proposed

- (A) pairing codes and any stored secret (§20.3.2; waiting item 23 stays the person's).
- An "all my devices" allow value; listening by default.
- tsnet, `tailscale serve`, anything of the Tailscale admin console (as §14.14.3, §14.11).
- Background probing; probing other people's devices.
- Cloning one session into two panes of one window; dragging tabs between windows by mouse.
- Positions on Wayland.

## 20.8 For the person to decide

**Decided 2026-12-24 14:15 KST: "전부 권고대로"** (all as recommended), each answer as in the list below, with the
person's own words for Q1 ((B)), Q5 (close = detach), Q11 (TV0 approved), Q13 (after G2, before G3, the order of
§20.6.1), Q14 ("폰트는 항상 ibm plex계열로": IBM Plex Mono as the default, today's fallback list when it is missing; changed
reference frames shown before and after and approved separately) and Q15 (approved at 13:00 KST: "1~3번 권고대로").
Record: [history/2026-12-24-design20-decisions.md](../history/2026-12-24-design20-decisions.md). The list stays as it was
asked.

1. **Q1 Pairing:** (B) the same-account rule with graded, pinned allow entries and the `allow`/`deny` commands
   (recommended), or (A) a pairing code with a stored secret (then waiting item 23 first). Follows: (B) → TV2 as
   written; (A) → a design record of the secret first.
2. **Q2 Rights:** a `View` role in the daemon (recommended) or view-only in the GUI only. Bare entries written before
   keep `input` (recommended) or become `view`.
3. **Q3 Finding devices:** (iii) ask the person's own online untagged devices while the screen is open
   (recommended), (ii) known devices only, or (i) nothing new.
4. **Q4 Fleet and the session browser open tailnet links while open** (no ssh): yes (recommended) or no.
5. **Q5 Closing a tab or window of another device's session detaches it**, ending it is `End session on HOST`
   (recommended), or closing ends it as today.
6. **Q6 Narrow windows:** the sidebar undocks before the panes fold (recommended) or the panes fold first;
   `pane-min-cols` 80 (recommended).
7. **Q7 Panes:** at most 4, in the column/row/cell model (recommended), or a free tree.
8. **Q8 Keys:** the table of §20.4.3 (recommended), with the Alt+Shift presets only after the Windows check.
9. **Q9 One session in two windows:** size by the last focused window (recommended), smallest, or today's.
10. **Q10 Windows:** one process per window kept (recommended); positions restored except on Wayland.
11. **Q11 TV0:** approve the protected fix of F1 (recommended) as a stage of its own.
12. **Q12 Saved tab sets with several windows:** yes (recommended) or `last` only.
13. **Q13 The order of §20.6.1** and whether PV goes before or after G2–G5.
14. **Q14 The font:** record "always the IBM Plex family" and choose how: `font-family = IBM Plex Mono` as the default
    with today's fallback list when it is not installed (recommended, no size change), or bundle the Plex files
    (a size increase to measure; the Korean Plex face is several MB).
15. **Q15 Record the approved first step** (two panes, tab sets, one pane when narrow) in a history record with your
    words, so that MV1 starts from a written approval.

## 20.9 TV4: Linux works the Windows PC's sessions (design, not started)

Written as its own file because this one is long:
[21-tv4-linux-works-windows-sessions.md](21-tv4-linux-works-windows-sessions.md).
It follows the plan record [history/2026-12-25-tv4-plan.md](../history/2026-12-25-tv4-plan.md); nothing is built.
