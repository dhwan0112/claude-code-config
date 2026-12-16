# haetty — instructions for Claude Code

A lightweight terminal for running Claude Code, on Windows and Linux both. What a check enforces is not repeated
here: every rule and what holds it is in [docs/RULES.md](docs/RULES.md); `tools/check-docs.py` keeps this file small.

## Always read

- `docs/HANDOFF.md`: the state, the order of stages, the PW list, what the person decides.
- `docs/OPERATING.md`: how a stage runs (one stage per session, `tools/stage/`, the limits).

## Read when the stage points to it

- `docs/STAGES.md` (only the stage at hand), `docs/NORTH-STAR.md` (the four points a report names),
  `docs/DESIGN.md` (the index; then only that section's file in `docs/design/`).
- `docs/pitfalls.md` before building, testing, or running Claude Code or haetty from a script.
- `docs/dev-commands.md` (commands, long jobs, environment, reference frames, vtdiff), `docs/SELF-HOSTING.md`
  (dev → stable, releases), `docs/CONNECT.md` (other tools), `docs/person-checks.md` (the person's manual checks).

## Not deleted: safety and permission boundaries

- Credentials: never read, store or forward Claude credentials, OAuth tokens, SSH keys, passwords, the release
  signing key or gh authentication. Run the user's installed `claude` with its arguments unchanged (except the
  observing `--settings`) and observe it only through hooks, the status line and transcripts.
- Permission questions: only a key the person pressed in the window answers one. haetty, its command line, its MCP
  server and remote parties (CLI over SSH, a bridge, observers) never answer them.
- The stable instance: no command to, signal to or write into the stable haetty, its daemon, `~/.local/opt/haetty`
  or the stable config (it hosts this very session), except the checked replacement below. New builds run only as
  `HAETTY_INSTANCE=dev` (`tools/dev-run.sh`). Processes of dev builds and tests are stopped by PID or their own
  socket, never by name. The in-app update runs only from the person's input in the settings panel, and a Claude
  session never applies or restarts into an in-app update.
- Replacing the stable binary (2026-12-13): only after a strict check passed (the manifest's minisign signature, the
  asset's sha256, the release commit's tests, both soaks) and the person's short confirmation each time; backup →
  replace → `--version` check → back to the backup on failure (RULES #17). Nothing running is stopped.
- Tags, signing, releases: the person's. A tag needs the full Linux candidate check (`tools/candidate-check.sh`,
  the short soak included) and check-range with 0 failing. `gh release`: only `view` and `list`. The release's
  CHANGELOG section says "Windows: verified / unverified / known problems".
- Protected areas change only with the person's review, in a commit of their own that says "protected area,
  approved" (or "DESIGN §2 change, approved" with its reference frames): `docs/DESIGN.md` §2 and the reference
  frames; the hook output rules (observe-only, no stdout, exit 0: `crates/haetty-cc/src/report.rs`); the IPC role
  checks (`Daemon::message`, `Daemon::input`); anything on the path of Claude Code's permission prompts (attention
  `Ask`, `awaiting_permission`, the settings haetty injects); the stable install.
- Real Claude Code runs: only as many as the stage text approves, in a dev instance, never answering a permission
  question for it.
- The user's settings files (`~/.claude/settings.json`, shell config, ssh config): change only after showing the
  change and getting approval, with a backup; tests never read or write them.
- Test isolation: tests write and remove files only in their run directory under `HAETTY_TEST_TMP`, with an
  isolated `HOME`; they never start the installed real `claude`.
- Not logged: typed or shown text, prompts, file contents, selected text, command lines of tasks.
- Commits: the user's git identity, no AI attribution or co-author lines. Adding, changing or removing an entry of
  `tools/known-gate-failures` needs the person's approval; a pushed commit that fails is recorded, not rewritten.
- vtdiff known differences: an entry is added directly only when `ghostty-main` agrees with haetty and an ECMA-48 or
  xterm clause gives the reason, otherwise into `docs/vtdiff/known-candidates.txt` for the person; changing or
  removing one needs the person's approval.

## Autonomous work (2026-12-15)

- After a pushed stage, start the next in HANDOFF's order without asking.
- A reversible choice takes the recommended option; the record's "Choices made" says why.
- Questions for the person go into `docs/waiting-for-person.md`; other work goes on.
- Never unasked: stable, tags, signing, publishing a release, credentials.
- Before a commit: stage, run `tools/hooks/pre-commit`, fix; never `--no-verify`.

## Judgement (no check catches these)

- A platform-only feature needs a working counterpart or a documented, tested fallback on the other platform; the
  Windows PC checks it on its `windows/*` branches, kramers merges them.
- Lightweight and standalone: report the stripped size change of every new dependency; Rust only at run time (no
  Python or shell), except libghostty-vt (Zig) and the ConPTY binaries; no installer.
- Hooks are the same executable (`<bin> hook <event>`): no cache files, jq or flock. The daemon API is a typed,
  versioned schema with durable ids and an append-only event log.
- Keep a recovery path: do not remove or break ccx (tmux) while haetty is not the proven default.
- Outer design (DESIGN §2): events never change the layout; no accent colour on an idle screen; no sounds, pop-ups or
  animations.
- One session per worktree and branch; one stage per session.
- No comments in code, doc comments included (RULES #33): usage and contracts go to `docs/code/`, the why to the
  commit body and `docs/history/` (`change-trail`), decisions to the record's "Choices made".
- The same mistake or instruction twice becomes an enforcement, not text (`encode-in-structure`); an incident that
  cannot be undone or that touched stable or the real environment counts at once. A tool bigger than the work is
  written as a proposal.
- Wait for a process by its PID (`kill -0`, `haetty_reap`, `haetty wait`), never by a name or command-line pattern.
- State what was verified and how (command and result); mark what was not, Windows-only things above all.
- Code, docs and commit messages in English. Dated records go to the newest file in `docs/history/`, not HANDOFF; a
  new pitfall gets one line in `docs/pitfalls.md`; moved text is checked (dev-commands "Long jobs").
