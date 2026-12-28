# North star

What haetty is for, set by the person on 2026-11-12. Every stage says in its report, in one line, which of the four
points it moves forward. The stage list (P0–P9) is in [HANDOFF.md](HANDOFF.md), "Next session".

## The four points

1. **UI and UX after OpenCode's full TUI IDE.** What the person liked most there: session management, the ease of
   connecting other tools, the sidebar, and the side-by-side diff seen right next to the chat.
2. **SSH and Tailscale made easy.**
3. **Optimised for Claude Code**, above all for many jobs at once (orchestration).
4. **Working with other tools.**

## Conditions that stay

- Windows and Linux both (`CLAUDE.md`, "Judgement").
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

## Where each point stands (2026-12-29)

Checked against `main` `f3ff055` (its code, [CHANGELOG.md](CHANGELOG.md), [HANDOFF.md](HANDOFF.md) and the records in
[history/](history/)), the published releases and the branches on `origin`. Four states are kept apart: **released**
(published up to `haetty-v0.13.0` = `efac9f6`, protocol 34, GitHub release of 2026-12-27, "Latest"; 0.12.3 = `dfe581e`
published 2026-12-26; HANDOFF's "Current state" still names 0.12.2 and was not updated after these), **on `main`, not
released** (CHANGELOG's "After 0.13.0" sections, protocol 37), **on a branch, not on `main`**, and **left**. For each
left item the last column says whether it can be **built now** (on Linux, with fakes: no real host, connection, key or
password), needs **the person's decision** (the item of [waiting-for-person.md](waiting-for-person.md)), or needs
**the person's real check** (a device, a window, an account). Windows is "unverified" wherever CHANGELOG says so.

| Point | Done (released) | On `main`, not released · on a branch | Left, and what it needs |
|---|---|---|---|
| 1. OpenCode-like UI | Up to 0.11.0: tabs and tab sets, reopening with `--resume`, detach and attach; the palette; the status row and panel; the diff overlay and `inline-diff`; the settings panel; selection and copy; the sidebar from the keyboard; `ide-integration`; Lessons (PL); the session browser (P4); Connections and Tools (P5); the process screen (TM); Fleet (FL). 0.12.0: the diff beside the program with syntax colours and the docked, live panel (DF1–DF3, `design/17`); the program of a new tab and shell profiles; the native engine as default. 0.12.2: the Git screen (G1), staging and commit (G2), fetch (GF), `start-folder` and `new-tab-folder`. 0.12.3: two panes (MV1), pull, push, merge, rebase and conflicts (G3). 0.13.0: several windows that come back (MW1), pull and merge requests and issues (G4) | On `main`: tab widths (TABW, design/24), IBM Plex as the default font and drawn marks (FP), the git strip and the Workflow and To-do panel (LY1, LY2, design/25), the Git screen's Windows fixes. Branch: `haetty/sysbar` (`a7114c0`, 29 commits: the system bar with CPU, RAM and GPU, design 23, ten open questions) | The sidebar's changed-file list per conversation, hunk comments in the diff overlay (L4), the editor server's `openFile`, selections and diagnostics: not staged, so **the person's decision** to stage them (no item yet). design/26's further panel views: **decision**, item 54; LY5's latency rule: **real check** on a quiet machine, item 55. FP: items 75–80 (**decision**). MW1: items 40, 41 (**decision**). Windows: the inline diff, the selection, DF4 and tab widths with a real mouse, HiDPI and a scale other than 100 % (**real check**, person-checks 38, 39) |
| 2. SSH and Tailscale | Up to 0.11.0: the Hosts screen (`~/.ssh/config` and `tailscale status`, `haetty ssh [--claude] HOST`, OSC 7501 marks); the remote daemon over `ssh HOST haetty bridge` (tabs that outlive a drop, a remote claude's state, `haetty remote install`, `--host`); the daemon on the tailnet (TS); messages between machines (R8); choosing the machine for a task (AD); a Windows host's load and memory. 0.12.0: the port forward from the Hosts screen (`f`, the exact `ssh -L` line, Enter runs it in a tab: AR4 `48e7f97`, AR4H `4095b9a`; `scripts/e2e/ssh.sh` and `windows/ssh.ps1` check it). 0.12.3: closing another device's tab detaches it (TV1's closing part). 0.13.0: other devices' sessions over the tailnet (TV1, off by default), a device that may only watch (TV2), other machines' repositories on the Git screen (G5) | On `main`: a refused remote tab says why (item 93). Branches: `haetty/devices` (`d3f9b00`, 19 commits: the sidebar's device list and moving files, DV1–DV3); `haetty/rd1` (`afe11cb`, 17) and `haetty/rd2` (`629e958`, 31): remote desktops (RD0–RD2, design/28 and 29 there); `windows/2026-12-18-tn` (`e96974c`, 1 commit, 560 behind): **the tailnet listener and `tailnet-setup` on Windows, built**; `windows/2026-12-19-sshlink` (a start lock for the `ssh.exe` link) and `-19-choices` (`remote install` to a Windows host says the bridge is the way), not merged since 2026-12-19; `windows/2026-12-24-keychain`, `-26-keychain-kc1` (a secret store, design 22 there) | Tailnet listener on Windows: built, waits for the Windows PC's run of its record and the two pipe assumptions (**real check**, item 11), then merges. Windows as a `remote install` target: **decided** bridge-only on 2026-12-19 (`history/2026-12-19-decisions.md`): building it needs the person to reopen it. Stored secrets: item 23 still reads "not decided" on `main` and on the keychain branches although those branches build a store: **the person's decision**, and the contradiction needs their word. TV4 (Linux works the Windows PC's sessions): **decision**, item 37, and waits for item 11. Four tailnet-link behaviours: **decision**, item 38 ("권고대로" makes (a)–(c) buildable with fakes). A real Windows window to a Linux remote, Windows' OpenSSH server as a remote, a password or OTP host from Windows, the real Tailscale on Windows: **real check**. Compute jobs: not now (decision 15) |
| 3. Claude Code, many jobs | Up to 0.11.0: hooks, status line and transcripts observed (no credentials); attention marks and the input hold; the orchestrator (`task new`, workers, `wait worker`, `run`, `log`, `tokens`); the harness screen; the shell integration; messages between sessions (PT); lessons (PL); `haetty mcp`; Fleet's "Waiting for you"; dispatch (AD); `--tasks` with the held start (D1); `haetty merge TASK`; the hooks and checks (NC, SC). Stored check-range results (FC; part C open) | On `main`: the queue of tasks, `haetty orch` (OQ1, off by default, design/27); the Workflow and To-do panel (LY2). Branch: `windows/2026-12-27-handover-s1` (`f16c4f3`, 2 commits: the seamless update's stage 1, design/07 brought in line with the code) | The queue's open questions: **decision**, items 120–127. Fleet's "Waiting for you": **decision**, item 3. Restart into a new protocol while the old daemon runs: **decision**, item 29. Pushing or deleting after `haetty merge TASK` (it does neither) and the auto-mode deny path (the input hold is a protected area): not staged, **decision**. The Code Mode check with a real Claude Code: **real check** |
| 4. Other tools | Up to 0.11.0: the observe-only interface (`haetty screen`, `haetty events`, per-tab permission, roles checked by the daemon); `haetty mcp` and `mcp install`; `ObserverClient`; the MCP `fleet` tool; `--tasks NAME` with `task_new`. 0.12.0: AR2, the study of other agent programs (design/18) | On `main`: the state of agy, OpenCode and Codex tabs (protocol 37, setting `programs`, default `off`; design/18 §18.5, decided 2026-12-27). Branch: `windows/2026-12-28-agy-sidebar` (`d9abe91`, 9 commits: agy's activity on Windows) | DESIGN §2 sentences P1 to P4 for the programs: **decision**, item 101. An HTTPS bridge (designed in CONNECT.md), input from another tool into a session (D2, a protected area): **decision** (D2 only on the person's word). The person's check of `--tasks` with a real tool: **real check** |
| Conditions | Linux and Windows builds in every gate; one executable per platform, system libraries only, glibc 2.35 at most (checked by the gate); signed releases and the in-app update; no comments in code, shellcheck-clean scripts, scripts end non-zero when they count a failure (RULES #180, on `haetty/e2e-exit-code` `a30aa99`, batch 4); the one-hour soak and the Windows night run only on a major candidate (0.12.2) | Branches: `windows/2026-12-19-intoff` (`integration off` on Windows) and `windows/2026-12-20-shell` (a new tab opens Windows PowerShell), 1 commit each, not merged; the batch queue of [history/2026-12-27-rel140-plan.md](history/2026-12-27-rel140-plan.md) toward 0.14.0 | Stable on kramers is 0.11.0 by HANDOFF (read 2026-12-23): moving it is **the person's** OK. Pushed commits that fail the gate (PW5's 34, P5's range) stay listed; a `tools/known-gate-failures` line is **the person's decision**. Items 2, 10, 26, 27, 31: **decision**. Windows: a real night of `overnight-soak.ps1` and a scale other than 100 %: **real check** |

## Put on hold

These do not move any of the four points directly, so they wait (HANDOFF lists them): closing the remaining
differences between the native engine and the newest Ghostty (F2), switching the default engine, splitting the big
files (H2), and checking the default engine's slow memory growth.
