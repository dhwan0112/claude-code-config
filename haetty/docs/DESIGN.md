# Design: index

The design of haetty, by topic. This file is the index: one line per section, with the file that holds the text.
The text is in `docs/design/`, moved verbatim from the former single file in stage G0 (2026-11-09); section numbers
did not change, so references such as `docs/DESIGN.md §10.11` still point at the right section.

Read this index at the start of a session. Open only the file of the section you need, not all of them.
`docs/HANDOFF.md` holds the state of the code; the design holds the target, the decisions and their measurements.

Protected areas (no change without the person's review; `CLAUDE.md`): §2 (outer design), the reference frames, the
hook output rules, the IPC permission checks, and the path of Claude Code permission prompts (§3.7, §3.13).

| § | Section | In one line | File |
|---|---|---|---|
| 1 | Principles | One executable per platform, no runtime beyond system libraries; Rust except the VT core behind FFI | [01](design/01-principles-and-outer.md) |
| 2 | Outer design | What the user sees and when: nothing on screen without a job; a protected area | [01](design/01-principles-and-outer.md) |
| 2.1 | Layout | The default view is the terminal and one status line; a tab bar only from two tabs | [01](design/01-principles-and-outer.md) |
| 2.2 | Visual rules | Colours from one theme (default IBM 5153 CGA) and the other look rules | [01](design/01-principles-and-outer.md) |
| 2.3 | Checks | Outer-design checks after implementation: layout changes without input, accents on an idle screen | [01](design/01-principles-and-outer.md) |
| 2.4 | Settings button and panel | A dim ⚙ (Claude Code tabs: the status row's last column, with a dim `▐` beside it while the window is too narrow to dock the sidebar; others: near the corner only); the panel opens only from the person | [01](design/01-principles-and-outer.md) |
| 2.5 | The program's cells, the inline diff | Drawn as sent; one exception: Claude Code's edit blocks redrawn side by side when they match an edit exactly (stage PD) | [01](design/01-principles-and-outer.md) |
| 3 | Inner design | Processes, crates, pipeline, socket, protocol, identity, keys, icon, Claude Code, themes, installs | [02](design/02-inner-processes-protocol.md) |
| 3.1 | Processes | GUI, daemon and sessions, and what runs where | [02](design/02-inner-processes-protocol.md) |
| 3.2 | Crates | The crates and each one's responsibility | [02](design/02-inner-processes-protocol.md) |
| 3.3 | Rendering pipeline | From wakeup to drawn cells: snapshot or row diff, layout, rasterizing the changed cells | [02](design/02-inner-processes-protocol.md) |
| 3.4 | Budgets | Latency and memory targets per session, to be measured (`scripts/e2e/measure.sh`) | [02](design/02-inner-processes-protocol.md) |
| 3.5 | Local socket | The local endpoint: a Unix socket under the runtime directory, a named pipe on Windows | [02](design/02-inner-processes-protocol.md) |
| 3.6 | Wire format and session protocol | Frames (u32 length, postcard) and the session protocol's messages | [02](design/02-inner-processes-protocol.md) |
| 3.7 | Roles | The control, observe and report roles, and what each may send (protected) | [02](design/02-inner-processes-protocol.md) |
| 3.8 | Identity, state and event log | Session and tab ids, the saved tab set, the state directory, the event log | [03](design/03-inner-identity-keys-product.md) |
| 3.9 | Product name | The name haetty (decided 2026-11-05) and where it lives in the code | [03](design/03-inner-identity-keys-product.md) |
| 3.10 | Layout rules derived from §2 | The first grid at the monitor's scale; resize rules | [03](design/03-inner-identity-keys-product.md) |
| 3.11 | Keys | Application shortcuts use Ctrl+Shift, Ctrl+Tab and Alt+digit; plain Ctrl+letters go to the program | [03](design/03-inner-identity-keys-product.md) |
| 3.12 | Icon and desktop integration | The icon design (`assets/icon/haetty.svg`) and desktop integration per platform | [03](design/03-inner-identity-keys-product.md) |
| 3.13 | Claude Code integration (milestone 3) | Which tabs are Claude Code tabs; hooks, settings, the status line (protected: permission prompts) | [04](design/04-inner-claude-themes-installs.md) |
| 3.14 | Themes | Ghostty's theme files as the format; the bundled themes | [04](design/04-inner-claude-themes-installs.md) |
| 3.15 | Stable installs | Installing a commit or tag from a worktree; rollback; self-tests | [04](design/04-inner-claude-themes-installs.md) |
| 3.16 | Settings | One schema for every key; what applies while running; line-preserving saving | [04](design/04-inner-claude-themes-installs.md) |
| 3.17 | Updates and releases | Signed manifests, release assets, HTTPS, install forms, restart, start guard, rollback | [04](design/04-inner-claude-themes-installs.md) |
| 4 | VT engine decision | The 2026-11-04 decision, from a replay of a real Claude Code session | [05](design/05-vt-engine-decision.md) |
| 5 | Milestones | The milestones, starting with one window and one session | [06](design/06-milestones-external-orchestrator.md) |
| 6 | External integration | Integration through an outside tool's existing surfaces, no fork (the Rakazo milestone taken out by the person, 2026-12-19) | [06](design/06-milestones-external-orchestrator.md) |
| 6.1 | Observe-only interface | The read-only base for later adapters: protocol and daemon (stage V3) | [06](design/06-milestones-external-orchestrator.md) |
| 8 | Orchestrator | Milestone 4, first step: one task, one worker, reports and display | [06](design/06-milestones-external-orchestrator.md) |
| 8.1 | Task and worker | Task fields and the worker created for a task | [06](design/06-milestones-external-orchestrator.md) |
| 8.2 | Worker reports and states | Where a report comes from (the Stop hook) and the states | [06](design/06-milestones-external-orchestrator.md) |
| 8.3 | Display | Worker tab names and state glyphs | [06](design/06-milestones-external-orchestrator.md) |
| 8.4 | Safety boundary | What the orchestrator may send, and the one function that sends it (`Origin::Program`) | [06](design/06-milestones-external-orchestrator.md) |
| 8.5 | Coordinator commands | `haetty task new` (a detached worker), `haetty workers`, `haetty wait worker`, `observe-workers` (P2b) | [06](design/06-milestones-external-orchestrator.md) |
| 8.6 | Messages between sessions | `haetty send`, `ask`, `handoff`: the daemon's queue, delivered as one program paste after the turn ends (PT) | [06](design/06-milestones-external-orchestrator.md) |
| 9 | Updating the stable instance without closing the tabs | Design only: options (a), (b), (c), and a test-only prototype of (b) in one process (§9.5) | [07](design/07-stable-update.md) |
| 9.1 | (a) Old and new daemon side by side | Both daemons run; new sessions go to the new one | [07](design/07-stable-update.md) |
| 9.2 | (b) Hand the sessions to the new daemon | The old daemon passes its sessions to the new one | [07](design/07-stable-update.md) |
| 9.3 | (c) Close and resume, made smooth | Today's model, with the update as one action | [07](design/07-stable-update.md) |
| 9.4 | Recommendation | (c) now; (b) later, in stages | [07](design/07-stable-update.md) |
| 9.5 | Stage 1: a hand-over inside one process | Test-only prototype: what it proves, what it does not, what it leaves open | [07](design/07-stable-update.md) |
| 10 | A terminal engine in Rust | The goal and plan of haetty's own engine beside libghostty-vt | [08](design/08-engine-e0-e2.md) |
| 10.1 | What haetty uses of libghostty-vt today | Every use in the code: the surface the engine must cover | [08](design/08-engine-e0-e2.md) |
| 10.2 | Build it, or take a small crate | The choice, with measured sizes | [08](design/08-engine-e0-e2.md) |
| 10.3 | Memory | Memory per session: the baseline and the targets | [08](design/08-engine-e0-e2.md) |
| 10.4 | The engine boundary | The synchronous engine trait in `haetty-core` | [08](design/08-engine-e0-e2.md) |
| 10.5 | Differential tests (E1) | `haetty-vtdiff`, the dev-only tool that links both engines | [08](design/08-engine-e0-e2.md) |
| 10.6 | The core engine (E2) | The first core engine in `crates/haetty-vt`: grid, cursor, modes | [08](design/08-engine-e0-e2.md) |
| 10.7 | E3: a wider harness | Wider differential tests, the native engine as a session option, encoders, memory | [09](design/09-engine-e3.md) |
| 10.8 | E4a: rows left unmarked | The render-state defect in libghostty and the default engine's fix | [10](design/10-engine-e4.md) |
| 10.9 | E4: KNOWN or FAIL | The default's rule (no unexplained differences), margins, 8-byte cells, kitty graphics | [10](design/10-engine-e4.md) |
| 10.10 | E5: towards no unexplained differences | Approved known differences, underlines and links, throughput | [11](design/11-engine-e5.md) |
| 10.11 | F0: the soak rule | One-hour soak per engine; the night run of 2026-11-09 | [12](design/12-engine-f-stages.md) |
| 10.12 | F1: the newest Ghostty as the reference | `ghostty-main` (`e035beb`) as the vtdiff reference, 0.2.2 side by side | [12](design/12-engine-f-stages.md) |
| 10.13 | F2: following the newest Ghostty | The C0, C1 and DECRQSS changes; 744 FAILs remain | [12](design/12-engine-f-stages.md) |
| 10.14 | F3: SGR-heavy throughput | SGR throughput from 56 % to 82 % of libghostty; the changes | [12](design/12-engine-f-stages.md) |
| 10.15 | F4: native-only readiness | Native-only dist sizes, the Windows build without WSL, latency, the transition table | [12](design/12-engine-f-stages.md) |
| 13 | Sidebar, diff overlay, IDE prototype (P3) | OpenCode and Claude Code IDE research; the decisions and the plan of P3a–P3c (§2 change approved for P3's scope); §13.10 the inline diff (PD) | [13](design/13-sidebar-diff-ide.md) |
| 13.1 | Research: OpenCode | Sidebar 42 columns from > 120, its sections; the diff viewer: split from 100 columns, `n`/`p` files, `]`/`[` hunks | [13](design/13-sidebar-diff-ide.md) |
| 13.2 | Research: IDE integration | MCP over WebSocket, lock files, token header, `openDiff` answers; official versus unofficial | [13](design/13-sidebar-diff-ide.md) |
| 13.3 | Decisions: sidebar | `sidebar = auto`, from 121 columns, 42 wide, the same for every tab; narrow: an overlay; contents per tab kind | [13](design/13-sidebar-diff-ide.md) |
| 13.4 | Decisions: diff overlay | Over the terminal, side by side from 100 columns else stacked; files and hunks; `diff-after-edit` off | [13](design/13-sidebar-diff-ide.md) |
| 13.5 | Decisions: IDE prototype | Off by default; a server per session in the daemon; accept and reject only by the person's keys; Esc never accepts | [13](design/13-sidebar-diff-ide.md) |
| 13.6 | Plan | P3a sidebar, P3b diff overlay, P3c IDE prototype, one session each | [13](design/13-sidebar-diff-ide.md) |
| 13.7 | PH as built | The claude proxy in shell tabs, the sidebar with Agents, Log and Workers, the agent table and queries, All agents; measured CPU and size | [13](design/13-sidebar-diff-ide.md) |
| 13.9 | P3c: haetty as Claude Code's editor | A WebSocket server per tab in the daemon, the lock file, `CLAUDE_CODE_SSE_PORT`; an Edit or Write proposal opens the diff overlay, `a`/`d` answer as the person; `ide-integration` (off) | [13](design/13-sidebar-diff-ide.md) |
| 13.8 | PI: shell integration | zsh through `ZDOTDIR` and one `.zshenv` in the run folder, bash through `PROMPT_COMMAND`: the proxy folder first at every prompt; `shell-integration` | [13](design/13-sidebar-diff-ide.md) |
| 13.11 | PL: corrections to checks | Correction candidates from the hooks, `.haetty/lessons.tsv`, groups, the worker that encodes a group, "caught by"; `haetty lesson`, `send --wait` | [13](design/13-sidebar-diff-ide.md) |
| 14 | Remote daemon (P7, design only) | Sessions of another machine's daemon as local tabs over `ssh HOST haetty bridge`; surviving drops; a remote claude's integration; work sent to another machine; Tailscale; compute jobs; stages R0–R8, T1, J1–J5; the person's decisions 1–6, 11–17 | [14](design/14-remote-daemon.md) |
| 14.4 | The channel | `ssh HOST haetty bridge` (recommended) against socket forwarding | [14](design/14-remote-daemon.md) |
| 14.5 | Safety | SSH login as the boundary, `bridge --observe`, no Report through a bridge, the remote login's environment, no keys queued across a drop | [14](design/14-remote-daemon.md) |
| 14.10 | Sending work to another machine | `task new --host`, `handoff --host` through the remote's CLI; where worktrees, records and summaries are made; permission answers, drops, no login, hidden tabs | [14](design/14-remote-daemon.md) |
| 14.11 | Tailscale on the Hosts screen | Only the local `tailscale` command: status columns, up/down, exit node, ping; nothing of the admin console; the privilege table with sources | [14](design/14-remote-daemon.md) |
| 14.13 | Compute jobs on other machines | Independent of the R-stages: the path through jump hosts to HPC login nodes, one login reused (`ControlMaster`, OTP), rare reads, the adapter boundary; (a) seeing only, (b) starting, (c) remote daemon (own machines only), (d) not now; how far it is from the north star | [14](design/14-remote-daemon.md) |
| 15 | Scope of integration (P8, design only) | What other tools may send: (a) observe only, (b) a delegate role on PT's queue, (c) making tasks with a held start; an outside bot under each; stages D1–D3; decisions 7–10 | [15](design/15-delegation.md) |
| 16 | Coordination across machines (P10, design only) | F1 messages between machines (R8 redesigned), F2 the Fleet screen, F3 choosing a machine, TM the process screen; stages TM, FL, R8, AD; decisions 22–28 | [16](design/16-fleet.md) |
| 17 | A diff panel beside the tab, or headless Claude Code (design only) | What exists of a side-by-side diff (PD inline, P3b overlay), a docked diff panel with line numbers and syntax colours (option a, recommended), driving `claude -p` headlessly (option b: policy findings, permission paths), the DESIGN §2 sentences a build needs, draft stages DF1–DF4 and HL0 | [17](design/17-diff-panel-and-headless.md) |
| 18 | Other agent programs in haetty: the options, the decisions and what is built | What agy, OpenCode and Codex document (Gemini CLI not included) (OSC 7501, hooks, sessions, permission questions, login), what that changes for Tier 2, the options (nothing more, OSC 7501 on local tabs, hook manifests, OpenCode's event stream, scraping), the name question, what the person decided (2026-12-27), what is built | [18](design/18-other-agent-programs.md) |
| 19 | A git screen: many repositories and their hubs (design only) | What exists (the git runner, `DiffView`, the summary, `haetty merge`, task worktrees), the installed `git`/`gh`/`glab` against `gix` (+4.1 MB measured) and the hub APIs, credentials kept in the tools, stages G1–G5, decisions | [19](design/19-git-screen.md) |
| 20 | Other devices' sessions over the tailnet, panes, several windows (design only) | What exists (the TS listener, Hosts, Fleet, remote tabs of many hosts, one process per window, tab sets), findings (Observe's `Attach`, closing ends remote sessions, size fights), pairing code against the same-account rule (recommended: the rule with graded, pinned allow entries), a `View` role, discovery of own devices, Sublime-like panes, several windows and monitors, stages TV0–TV3, MV1–MV2, MW1–MW2, decisions Q1–Q15 | [20](design/20-tailnet-sessions-panes-windows.md) |
| 21 | TV4: Linux works the Windows PC's sessions (design only) | What already works (platform-neutral client, `remote_spec` with `ssh-host.NAME.shell`), what a Linux window must do for a Windows host (the start spec by the peer's `OS`, folders and separators, Claude Code on Windows, ConPTY sizes, the second Windows user, a sleeping PC, version match), what TS-W must deliver first, tests, risks, what would need DESIGN §2 approval, questions | [21](design/21-tv4-linux-works-windows-sessions.md) |
| 22 | Passwords for sudo and ssh used indirectly (design only) | The answers of 2026-12-26 to Q1–Q9: a store opened by the person's gesture (Windows Hello now, a security key later), `haetty sudo` (Claude asks, the person sees the whole command and confirms, haetty runs it on the host with the stored password after its own prompt), fills only into sudo and ssh haetty started, per-system stores and defaults from their documents, the texts and approvals an implementation needs, the person's open points D1–D7, remaining risks, stages KC0–KC6 | [22](design/22-keychain.md) |
| 24 | Tab widths (proposal) | Each tab's natural width, water-filling when the row is short, a maximum (`tab-max-width`, 12–120, default 60; 40 was the first proposal), manual widths by mouse, re-measured only on the person's acts (and, with `programs = on`, when a tab's program starts or ends); what the person decides | [24](design/24-tab-widths.md) |
| 25 | The window layout: a git strip, the chat, a split sidebar with a free panel (decided 2026-12-25) | The person's layout: a git graph strip at the left (graph only or with subjects, only while the chat keeps 80 columns), the chat at full height, the sidebar's top as today and its bottom a panel of views the person chooses (Workflow by default, To-do, Diagram, a program view from their own config); sizes and defaults, the hide order matching design/20, fold only by the person or at a tab's first frame, data sources (no change to Claude Code), the drawing budget, the animation exception proposed for §2, stages LY0–LY6, decisions Q1–Q15 | [25](design/25-layout-git-strip-panel.md) |
| 26 | More panel views, their configuration, input latency and memory (proposed 2026-12-26, not approved) | Further built-in view kinds judged against §2 (`usage`, `notes`, `tail` recommended; four rejected), one key table per kind for the person's config, the measurements M1–M4 (key-to-present split, an 8-hour RSS soak, per-view cost, idle wakeups) and candidates C1–C7, stages LY7–LY12, questions Q1–Q11 (waiting item 54) | [26](design/26-panel-views-latency-memory.md) |
| 27 | The orchestration layer (OQ1 built, off by default) | A queue of items with dependencies above `task new`, run by haetty without judgement: its place between MCP and a harness, statuses and what each holds, commands, authority grades, limits, resources and the brake, the runner and recovery, several devices, the change to design/16 §16.4, the walk-through of a commit check and the next feature, stages OQ0–OQ6, decisions 42 on | [27](design/27-orchestration-layer.md) |
| 28 | The desktops of the Linux machines in a tab: RD0 survey and measurements (design only) | kramers (GNOME 50 Wayland, GNOME Remote Desktop in software RemoteFX Progressive for lack of a VA-API driver) and pauli (Xfce X11, x11vnc with `-noxdamage`), the path to KDH02 (direct LAN, 1 ms), why it is slow, (a) RDP/VNC clients against (b) the daemon capturing over the existing link (recommended: no passwords, one protocol), encoder measurements, the questions before RD1 | [28](design/28-remote-desktops.md) |
| 29 | RD2: keyboard and mouse to a shown desktop (approved 2026-12-27) | Who may send (Control, both settings on, the arm chord), when input is refused (an open permission question or a running turn, never re-armed by itself; idle off after 10 min), key and pointer mapping (keysyms, IME text, no local chords), XTEST and the RemoteDesktop portal, what is never done, the protected areas, wire messages and tests, the residual cases accepted | [29](design/29-remote-desktop-input.md) |
| 30 | Devices in the sidebar, and moving files (DV1, DV2) | One device per line under Log with a state dot from one table (green connected, red dropped or waiting, grey off), favourites and recent devices, a click connects as the Hosts screen; send and get with rsync or scp from the Hosts screen, the Devices section, the palette and dropped files, one check and an overwrite question first, progress and cancel, no deleting option, no credentials; the space steps; the §2 sentences proposed | [24](design/30-devices-and-transfers.md) |
| 32 | Messages to tabs of other agent programs (stage AM: AM1, the header, AM2 and the checked sender built, the last not on Windows) | What haetty knows of agy, OpenCode, Codex, Cursor Agent and Grok CLI (turn end, open question, typed text, mode), why a message to them stays queued today, two rules (no message answers a question or submits the person's text), the options; recommended: refuse at once (AM1), then the person takes the message and presses Enter (AM2); what automatic delivery would need (AM3, not recommended); the header is no protection; approvals, tests, the eight choices and their answers | [32](design/32-messages-to-agent-tabs.md) |
