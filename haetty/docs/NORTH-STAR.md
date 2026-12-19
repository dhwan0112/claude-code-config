# North star

What haetty is for, set by the person on 2026-11-12. Every stage says in its report, in one line, which of the four
points it moves forward. The stage list (P0–P9) is in [HANDOFF.md](HANDOFF.md), "Next session".

## The four points

1. **UI and UX after OpenCode's full TUI IDE.** What the person liked most there: session management, the ease of
   connecting other tools, the sidebar, and the side-by-side diff seen right next to the chat.
2. **SSH and Tailscale made easy.**
3. **Optimised for Claude Code**, above all for many jobs at once (orchestration).
4. **Working with other tools**, Rakazo and others.

## Conditions that stay

- Windows and Linux both (`CLAUDE.md`, "Hard requirements").
- Light; standalone (one executable per platform); Rust.
- A plain look without extras (DESIGN §2).
- Claude Code's behaviour is never changed behind the person's back.
- No credentials handled: no Claude tokens, no SSH keys, passwords or passphrases.

## How the person's decisions are taken

- A rule written in the stage text is followed as written; where a choice is open, the option that serves the four
  points best is taken and the reason is recorded.
- The person is asked only for a protected-area change outside the scope they approved, and for large choices of the
  look.
- What can only be checked on Windows does not block a stage: it is marked "Windows unverified" and added to the
  Windows check list in [dev-commands.md](dev-commands.md).

## Where each point stands (2026-12-19)

Drawn from [HANDOFF.md](HANDOFF.md), [CHANGELOG.md](CHANGELOG.md) and the records in [history/](history/), at `main`
`e08c9f7`. Three states are kept apart: **released** (up to `haetty-v0.10.0`, protocol 29, published 2026-12-17),
**in `main` for the 0.11.0 candidate** (FL, R8, AD, D1, `haetty merge TASK`, P9's pieces, hooks, and the Windows merges
of 2026-12-17 and 18; protocol 31; untagged: [history/2026-12-19-rel11.md](history/2026-12-19-rel11.md)), and **left**
(the four Windows branches `tn`, `sshlink`, `choices` and `intoff`, which are not in 0.11.0). Windows is "unverified" wherever the Windows column of CHANGELOG or the PW
list in HANDOFF says so. The proposals the stages left open are gathered in
[history/2026-12-18-proposals.md](history/2026-12-18-proposals.md).

| Point | Done | Not done | Next step |
|---|---|---|---|
| 1. OpenCode-like UI | Released (0.10.0 and earlier): tabs and tab sets, reopening closed tabs with `--resume`, detach and attach, `repo:branch` names; the palette; the status row and panel; the diff overlay and the side-by-side diff in the chat (`inline-diff`); the settings panel; haetty's own selection and copy; the sidebar from the keyboard (Ctrl+Shift+E); haetty as Claude Code's editor (`ide-integration`, off by default); the Lessons section and note line (PL); the session browser (P4, Ctrl+Shift+O, `haetty sessions`), which since 0.9.0 also lists the conversations of every host with a remote daemon; the Connections screen and Tools section (P5); the process screen (TM, Ctrl+Shift+K, `haetty ps`). In `main`, in the 0.11.0 candidate: the Fleet screen (FL, Ctrl+Shift+F: every machine's sessions and workers, "Waiting for you", `haetty fleet`); P9's `selection-esc = clear \| clear-and-send` and the dim `▐` that tells a narrow window from a missing sidebar; the Hosts screen's "in use by another account" line; the Workers line `held · by NAME · click to start` (D1). Windows: reference frames recorded for FL, R8, AD, P9 and D1; the process screen and Fleet checked in a window (PW6) | The sidebar's changed-file list per conversation; hunk comments in the diff overlay (L4, a proposal); the editor server's `openFile`, selections and diagnostics; Windows unverified: the inline diff and the selection with a real mouse and touchpad (person-checks 38, 39), HiDPI, a display scale other than 100 % | the person's real-use checks 33–39; the 0.11.0 candidate (tag, signing and release are the person's) |
| 2. SSH and Tailscale | Released: the Hosts screen (`~/.ssh/config` and `tailscale status` in one list, `haetty ssh [--claude] HOST`, Tailscale's own details and actions on the person's Enter, OSC 7501 marks for tabs of hosts without a remote daemon); the remote daemon over `ssh HOST haetty bridge` (tabs that outlive a drop and the window, a remote claude's state in the sidebar, read-only queries, `haetty remote install`, work sent to another machine with `--host`); in 0.10.0 the daemon on the tailnet (TS: `tailnet-listen`, admission by the installed tailscaled, a dim `ts` on the tab) and Linux builds for glibc 2.35. In `main`, in the 0.11.0 candidate: messages between machines (R8: `haetty send HOST:TAB`, `haetty ask`, off until `ssh-host.NAME.messages` is set); choosing the machine for a task (AD: `--host any:A,B` or `auto`, `haetty hosts`, a "not now" mark); a Windows host now reports its load and memory (parity). Windows: the ssh, tailscale and remote scripts passed in a window on 2026-12-17 (PW6); R8's tests and `dispatch.ps1` passed, `remote-messages.ps1` has not run in a window | A real connection from a Windows window to a Linux remote, Windows' own OpenSSH server as a remote, a host that asks a password or OTP (no terminal for `ssh.exe` there), the real Tailscale on Windows; the tailnet listener's Windows side (named pipe, Wintun address) and `haetty remote tailnet-setup` there; Windows as a `remote install` target; compute jobs (J1–J5, decision 15: not now) | Release the above with the 0.11.0 candidate (the person tags); the Windows choices in [waiting-for-person.md](waiting-for-person.md) 8 and 9; the person's real-device checks listed in HANDOFF's PW list |
| 3. Claude Code, many jobs | Released: hooks, status line and transcripts observed (no credentials); attention marks and the input hold; the orchestrator (`haetty task new`, `workers`, `wait worker`, detached workers, STATUS reports, `haetty run`, `log`, `tokens`); the harness screen (Agents, Workers, Log, All agents, `haetty agents`); the shell integration (`claude` and `haetty` in zsh and bash tabs); messages between sessions (PT: `send`, `ask`, `handoff`, "Move tab to new window"); corrections kept as lessons (PL, `haetty lesson encode`); `haetty mcp`'s read-only tools. In `main`, in the 0.11.0 candidate: Fleet's "Waiting for you" across machines (FL), dispatch to the machine with the fewest workers (AD), `haetty mcp --tasks NAME` with the held start (D1), `haetty merge TASK` (rebase, the `merge-gate` setting, fast-forward), the git hooks and checks for comments and scripts (NC and SC: no comments in code, every tracked script clean under shellcheck). Windows: the proxy in cmd, PowerShell and Git Bash tabs is built and gated; shell integration is not on Windows for PowerShell and cmd; D1's `held.sh` and the unix-only task tests are unverified | Pushing or deleting after `haetty merge TASK` (it never does either); the auto-mode deny path (K1's open item; the input hold is a protected area, proposal only); the Code Mode check with a real Claude Code; a stage run entirely through a coordinator and workers with the P2b tools (proposed for P4, not done as such) | The release of FL, R8, AD, D1 and `haetty merge` (0.11.0); FC (the stored check-range results, adopted 2026-12-16, built after 0.10.0); the person's answers to [waiting-for-person.md](waiting-for-person.md) 3, 4 and 5 |
| 4. Other tools (Rakazo …) | Released: the observe-only interface (`haetty screen`, `haetty events`, per-tab permission, the role checked by the daemon); `haetty mcp` (stdio, read-only tools over observable tabs; Rakazo attaches it over ssh, [CONNECT.md](CONNECT.md)); `haetty mcp install`; `ObserverClient` as the one path other tools read through; the Fleet and processes tools. In `main`, in the 0.11.0 candidate: the MCP tool `fleet`, and (D1, protocol 31) `haetty mcp --tasks NAME` with `task_new`: only for repositories in `mcp-task-repos`, at most 3 open, the worker held until the person clicks (or `mcp-task-start = at-once` for a plain `claude` without a permission option). Windows: unverified (`tests/mcp.rs`'s task tests are unix only; `Role::Task` on pipes) | An HTTPS bridge for tools that take only an HTTPS URL (designed in CONNECT.md, not built: ssh makes it optional); input from another tool into a person's session (the delegate role, D2: after using D1 the person decides again; a protected area) | The person's Rakazo steps (the `authorized_keys` line, the server's `.env`), then the person's real check of `--tasks`; D2 only on the person's word |
| Conditions | Linux and Windows builds in every gate; the Windows PC develops and gates on `windows/*` branches (no WSL) and kramers merges after the Linux gate, check-range and run-all (merged up to 2026-12-18: PW to PW5, the Windows install's defects, hooks on Windows, the parity branch); one executable per platform, no UI framework, system libraries only (checked by the gate); Linux builds need glibc 2.35 at most; signed releases and the in-app update (PU, 2026-11-16); no comments in code and shellcheck-clean scripts (NC, SC); ~0 % idle CPU and a few MB per process; stable and dev instances, night and short soaks. Windows: the gate on `51a50ed` passed except one test fixed on `windows/2026-12-17-install`; the hooks run since `043163c` | Pushed commits that fail the gate stay in history and are listed in HANDOFF (PW5's 34 Linux commits, fixed after the merge; whether `tools/known-gate-failures` gets lines is the person's); Windows unverified: the catch-up on the final tip, the sixty-minute soak, a real night of `overnight-soak.ps1`; the four unmerged Windows branches (`windows/2026-12-18-tn`, `-19-sshlink`, `-19-choices`, `-19-intoff`); stable on kramers is still 0.9.0 (the person's OK is needed each time) | The 0.11.0 candidate for what is in `main` (the person's tag, signing, release); then the four Windows branches for the next version; the Windows PC's next branch `windows/<date>-pw7`; the person's decisions on the proposals ([history/2026-12-18-proposals.md](history/2026-12-18-proposals.md)) |

## Put on hold

These do not move any of the four points directly, so they wait (HANDOFF lists them): closing the remaining
differences between the native engine and the newest Ghostty (F2), switching the default engine, splitting the big
files (H2), and checking the default engine's slow memory growth.
