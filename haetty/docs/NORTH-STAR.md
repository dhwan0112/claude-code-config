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

## Where each point stands (2026-11-12)

Drawn from HANDOFF, the README, DESIGN and the history records up to `cd2e0e7`.

| Point | Done | Not done | Next step |
|---|---|---|---|
| 1. OpenCode-like UI | Tabs and tab sets; closed tabs reopen with `--resume` (one at a time); detach and attach; `repo:branch` tab names and renames; palette (Ctrl+Shift+P); status row (context, 5h/7d, cost) and a status panel on the right (Ctrl+Shift+S, opening it resizes the program); a diff overlay over the terminal (Ctrl+Shift+D or a click on a file in the sidebar: last edit, against `HEAD`, working tree; files and hunks; side by side from 100 columns, else top and bottom; PM 2026-11-19); a settings panel (Ctrl+, the dim ⚙ or the palette: every setting in groups, saved line by line, most applied at once; PS 2026-11-16); **PL (2026-12-01): the sidebar's Lessons section, the note line (Ctrl+Shift+N), the Lessons overlay, a read-only view of a hand-over's summary**; **P4 (2026-12-02): the session browser (Ctrl+Shift+O, the palette, the sidebar's top line): every Claude Code conversation by project from the transcripts, open/detached/closed/integration off, continue, fork, name, pin, hide, last change; `haetty sessions`**; **P5 (2026-12-03): the Connections screen (palette): Claude Code's MCP servers by scope, skills, subagents, hooks, each row with Claude Code's own command run on Enter; the sidebar's Tools section** | A sidebar shown from the start; changed-file list per conversation; diff opened from a file list, moving between files and hunks | P3: research done 2026-11-17; P3a (in PH) and P3b (PM) done; the sidebar from the keyboard (Ctrl+Shift+E, PI 2026-11-20); haetty as Claude Code's editor: an Edit or Write proposal in the diff overlay, `a`/`d` (`ide-integration`, off; P3c 2026-11-20); haetty's own text selection and copy (drag, words, lines, rectangles, the scrollback, the primary selection; PX 2026-11-21); the side-by-side diff in the chat: Claude Code's edit blocks redrawn side by side in place when they match an edit the hooks reported (`inline-diff`, PD 2026-11-22; P3b's overlay stays as a separate screen); P4 done 2026-12-02; P5 done 2026-12-03 (connections) |
| 2. SSH and Tailscale | Nothing in haetty: a shell tab can run `ssh` by hand. DESIGN §6 names Tailscale only as the reach of a later MCP adapter | Host list from `~/.ssh/config` and `tailscale status`; "SSH: connect"; truecolor over SSH; reconnect on drop; remote daemon | P6: hosts and connect through the system OpenSSH; P7: remote daemon design |
| 3. Claude Code, many jobs | Hooks, status line and transcripts observed (no credentials); attention marks and the input hold (K1, P1b); orchestrator: tasks, workers in worktrees, STATUS reports; `haetty run`, `log`, `wait`, `tokens`; observe-only interface; **PH (2026-11-17): `claude` typed in a shell tab is a Claude Code tab (proxy, resume on restore); the sidebar's Agents (every subagent: parent, model, tool, background, worktree, fork, question, STATUS), Workers, Log; an agent's record; All agents (Ctrl+Shift+A); `haetty agents`** | Tried for real in PM (2026-11-19): a coordinator and six workers built P3b; three were stopped by permission questions or the classifier, every task took the person ~14 keys, the coordinator polled `status --json` (list in history/2026-11-19-pm.md); Windows proxy unverified. **P2b (2026-11-19): `haetty task new` (a detached worker, opened with one click in Workers), `haetty workers`, `haetty wait worker`, the `◌ background` state, `observe-workers`; a real Haiku worker went no_report → running → background → verified**. **PI (2026-11-20): the shell integration — in zsh and bash tabs `claude` and `haetty` are haetty's even when `.zshrc` puts `~/.local/bin` first**. **PT (2026-11-30): sessions message each other — `haetty send` (delivered after the receiver's turn, never during a permission question), `haetty ask` (a worker waits for the coordinator's or the person's answer), `haetty handoff` (a summary, a new session, its report by `wait worker`), "Move tab to new window"** **PL (2026-12-01): a correction (a rejected edit, an Esc, a changed line, a command failing twice, three edits of the same lines) leaves a dim mark; a one-line note keeps it with its group in `.haetty/lessons.tsv`; a group noted twice is handed to a worker that makes its check (`haetty lesson encode`), a verified report marks it encoded; "caught by" when the check fails later; `haetty send --wait`** **PW merge (2026-12-02): the real-run pitfalls (Claude Code's folder-trust question, the versioned claude path) are a helper and a check without a real claude** | A stage run through a coordinator and workers with the P2b tools (the person answers trust and permission questions only), proposed for P4 |
| 4. Other tools (Rakazo …) | Observe-only interface: `haetty screen`, `haetty events`, per-tab observing permission, observe role checked by the daemon (V3, DESIGN §6.1); **P5 (2026-12-03): `haetty mcp` (stdio, seven read-only tools over observable tabs; a real Claude Code attached it), `haetty mcp install`, [CONNECT.md](CONNECT.md); Rakazo can attach it over ssh (its own documented stdio route), the steps are the person's** | An HTTPS bridge (designed in CONNECT.md, not built: Rakazo's ssh route makes it optional); any input from another tool (delegation) | P8: delegation design (with P5's Rakazo research) |
| Conditions | Linux and Windows builds in every gate; **PW (2026-12-02, the Windows PC, branch `windows/2026-12-02-pw`): built and gated on Windows itself without WSL (GATE fail=0), the claude proxy in cmd, PowerShell and Git Bash tabs, every reference frame for Windows; merged into `main` by kramers the same day after the Linux gate, check-range and run-all; Windows work now runs beside the Linux stages on its own branches**; **the PW merge: a tab's saved name never holds the title a program set (a command line with a key in it), test folders cannot fill `/tmp` again and no script waits without a limit (gate checks)**; **PW2 (2026-12-02, the Windows PC, branch `windows/2026-12-03-pw2`): the Windows gate also type-checks the Linux code (clippy for `x86_64-unknown-linux-gnu`, without the Ghostty engine), sweeps its test folder and fails on a wait without a limit in a `.ps1`; the update tests' HTTPS release server runs on Windows (rustls, tests only); merged by kramers 2026-12-03, whose gate now fails on the two ways a Linux test broke the Windows gate (a path in JSON, Claude Code's integration on a plain shell session), and a SIGKILL to the daemon leaves no process of a Linux shell tab (run-all)**; **PW3 (2026-12-03, the Windows PC, branch `windows/2026-12-04-pw3`): a session's programs end with a killed daemon on Windows too (a job object per session), a tab in Windows' own console host is marked (protocol 24); merged by kramers the same day (0.6.1 candidate), whose gate now fails a new reference scene without a Windows frame or a PW line, and whose check-range runs the portability step per commit**; one executable; ~0 % idle CPU and a few MB per process; stable/dev instances; night runs | A tag since v0.2.0: v0.3.0 and v0.3.1 were held by the Windows night run's focus check (an environment problem) | P1a (2026-11-12): tag rule without the Windows night as a blocker, done; P1c: **v0.3.2 tagged** (2026-11-16); PU: signed releases (`tools/release.sh`) and the in-app update (one daily GET, signature-checked, rollback), +2 MB measured in U0 |

## Put on hold

These do not move any of the four points directly, so they wait (HANDOFF lists them): closing the remaining
differences between the native engine and the newest Ghostty (F2), switching the default engine, splitting the big
files (H2), and checking the default engine's slow memory growth.
