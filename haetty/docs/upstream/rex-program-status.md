# Rex and the Program Status Protocol (OSC 7501): what it is, what Claude Code sends, what haetty could read

Stage R0·R1's research (the person's addition of 2026-12-05, STAGES "R, T and D"). Read 2026-12-05 from Superlogical's
own pages and Anthropic's Claude Code documentation, and checked against the strings of the installed Claude Code
2.1.336 (`~/.local/share/claude/versions/2.1.336`). The pages were read through a summarising fetch: where a quote is
given it is as that tool returned it; the binary checks are direct. Nothing was implemented: the proposal at the end is
for the person.

## 1. The format

Rex (https://www.superlogical.com/rex) is Superlogical's terminal and multiplexer built on libghostty: a server keeps
each terminal's screen and history, clients (macOS, iOS/iPadOS, Windows; Linux and FreeBSD as servers only) connect
to it. It names two protocols "for any terminal"; neither is Rex-only.

**Program Status Protocol, OSC 7501** (https://www.superlogical.com/rex/docs/build/program-status.md, revision 0.4 of
2026-10-10; 0.1–0.3 before it):

- `OSC 7501 ; pairs ST`: `ESC ] 7501 ;`, then `key=value` pairs separated by `:`, ended by `ESC \` or BEL.
- Keys are lowercase; values are `[A-Za-z0-9_.,+/=-]`. Malformed pairs are skipped, unknown keys ignored, the last of
  a repeated key wins. `msg` and `title` are base64 UTF-8 and must not decode to control characters.
- `state` (required): `idle`, `working`, `done`, `blocked`, `error`, `clear`. `kind` with `blocked` only:
  `permission`, `question`, `auth`. `id` (a `/` path of up to 8 levels, parent and child records), `progress` 0–100,
  `app` (≤ 32 bytes), `title` (≤ 192), `msg` (≤ 2048 decoded). 4096 bytes per sequence, at least 64 records per terminal.
- A report replaces its whole record. `working` and `blocked` records go when the process exits or a new prompt
  starts (OSC 133 A); `done` and `error` stay.
- Detection: the program sends `OSC 7501 ; ? ST` (the page advises `CSI c` after it, so a terminal that does not answer
  is seen at once); a terminal that supports it replies with `?`, optionally the states and kinds it takes.
- Example from the page: `ESC ] 7501 ; state=working:app=brew:msg=SW5zdGFsbGluZyB1cGRhdGVz ST`.

**Program Resume Protocol, OSC 7577** (https://www.superlogical.com/rex/docs/build/program-resume.md, revisions
0.1–0.6, 2026-11-18 to 2026-12-01): the "restart command".

- `OSC 7577 ; body ST`, `:`-separated `key=value`, ending in `:mac=<64 hex>`; `pid`, `time`, `mac` required; `argv`
  (comma-joined base64 elements; the first a bare name or an absolute path) unless `clear=1`; `cwd` (base64,
  absolute) and `need` optional. No environment. The terminal must not build shell text from `argv`.
- The terminal puts a fresh random `OSC7577_TOKEN` (22–64 characters) in each terminal's environment; `mac` is
  SHA-256 of `body:token`. Parsing is strict: any malformed pair rejects the whole report. A hint only.
- The page itself says remote output cannot make a record because it lacks the token (so `cat`, a log tail and
  ssh output are safe) and that programs should not forward the token over ssh or into containers.

**Licence:** neither spec page states a licence or a copyright. Rex's own licence is not stated on the product page,
the changelog or the docs index (not found; not guessed). Third-party libraries exist (search results, not official).

## 2. Does Claude Code send it

**OSC 7501: yes.** Anthropic's documentation (https://code.claude.com/docs/en/terminal-config, "See session status in
your terminal"): a terminal that implements it shows whether each interactive session is working, waiting on the
person or done; Claude Code v2.1.295 or later (status while attached to a background session: v2.1.326);
`CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1` turns off the probe and the reports; when the terminal answers the probe,
Claude Code leaves its status glyph out of the tab title. The installed 2.1.336 has the code: the codes table
`PROGRAM_STATUS:7501`, the probe `OSC 7501 ; ?` with the log texts `probe: OSC 7501 reply` / `probe: no reply to OSC
7501 ; ?`, an encoder that writes `state`, `kind`, `progress` (working and blocked only), `title`, `msg`, the clear
form `state=clear` and `state=clear:id=…`, and reports such as `{state:"blocked",kind:"permission",msg:"trust this
folder"}` (the folder-trust question) and `blocked`/`question` for a remote agent that needs input. Counted in the
binary: `state:"blocked"` 37, `"working"` 19, `"done"` 16, `"idle"` 15, `"error"` 36, `kind:"permission"` 2,
`"question"` 1, `"auth"` 4.

**OSC 7577: no evidence.** Rex's changelog says Rex has built-in Claude Code support "while OSC 7577 gains adoption",
and its session restore for Claude Code goes through a hook that `rex skill setup` installs
(https://www.superlogical.com/rex/docs/features/session-restore.md). No Anthropic page and no string of 2.1.336 names
7577.

## 3. Through ssh, on a host with `daemon = no`

OSC 7501 is in-band output: the remote claude writes it to its PTY, sshd and ssh copy it unchanged, and it reaches the
local tab's engine as any other output. The probe needs the reply to travel back the same way: haetty's engine would
answer `OSC 7501 ; ?` on the tab's input (as it answers DA and OSC 10/11 today), and the answer reaches the remote
claude through ssh's stdin. So an SSH tab to an HPC login node (no haetty there, no hooks) could learn:

| what | from | limit |
|---|---|---|
| working / waiting / done / error / idle | `state` | only while Claude Code ≥ 2.1.295 runs in the foreground; nothing when `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1`; inside a remote tmux Claude Code asks tmux, not haetty |
| waiting for a permission answer, a question, a login | `blocked` + `kind` | a mark only: it is a sequence a remote program wrote, so it cannot be trusted for anything that changes input |
| a short text (`msg`, `title`) | base64 | shown dim, never logged (it is program text) |
| subtasks | `id` paths | at most the records the terminal keeps |

What it does not give, and hooks do: the conversation id, turns, tokens, the model, workers and background agents, the
transcript's edits (inline diff), the input hold. A tab whose program is `cat` of a file containing the sequence would
set the mark too: the mark is advisory, as the title is.

## 4. Proposal (P-R1 decided 2026-12-05: done in stage T1·P-R1; the conditions are in STAGES.md "R, T and D")

Done 2026-12-06 (stage T1·P-R1; DESIGN §2 "OSC 7501 marks"): as proposed, with the sidebar line `remote: OSC 7501
status` (the proposed text did not fit the panel); wire protocol 26 carries the record and the setting.

- **P-R1 (observe only).** The engine answers `OSC 7501 ; ?` with `?` and keeps the latest record per tab; an SSH tab
  without the remote daemon shows the tab mark from `state`/`kind` (the same marks as a hooked tab: busy, attention),
  and the sidebar line `remote: no integration (P7)` becomes `remote: status only (OSC 7501)`. Hooked tabs (local, or
  a remote-daemon tab from R2 on) keep the hooks as their source and ignore 7501 for marks, so two sources never
  disagree. No input hold, no key refused, no command run because of a sequence. Never logged beyond the state name.
  Size: osc.rs parse (≈ 60 lines) + the reply + one field in the tab's state; a frame for the mark is the existing one.
- **P-R2 (OSC 7577, show only).** Not proposed for SSH tabs: by the spec's own design remote output carries no token,
  so a remote program cannot make a record. For local tabs a record could be shown as "restart: …" for the person to
  run, but nothing emits it today (Claude Code does not); revisit when a program in use sends it.
- Answering the probe changes Claude Code's title in every tab (no glyph). haetty's tab names use the title; the
  marks then come from the record. A setting (`program-status = on|off`, default off until the person turns it on) is
  the safe start, since it changes what a running Claude Code prints.

## 5. Rex's server–client channel against design/14 (R1, R2, R6)

Rex's pages read: what-is-rex.md, linux/remote-access.md, linux/upgrading.md, automate/server-api.md, changelog (the
first 100 000 characters of 370 693).

| question | Rex | haetty, design/14 | worth changing? |
|---|---|---|---|
| transport | local Unix socket / named pipe; SSH `ssh://[USER@]HOST[:PORT][/SOCKET]` with the system `ssh` and the person's config; built-in Tailscale listener (`rex server start --tailscale`); plain HTTP or a VPN address only with `--allow-anonymous` | `ssh HOST haetty bridge` over the system `ssh` (R1); no listener of haetty's own | no: the same core choice; a listening port is what §14.4 avoided |
| authentication | "no full authentication system yet"; trust by how the caller connects; by default only the owning Tailscale user | SSH login is the boundary; the bridge checks the role (`--observe`, no Report) and marks `via: Bridge` | no |
| which socket on the remote | the URL may name the socket | the bridge finds the remote's own socket like any local client | no |
| latency | "low latency and high throughput"; the server compresses terminal data for clients that support it (changelog); no prediction or diff scheme documented | changed rows only, next frame after `NextFrame` (R6 measures) | maybe: compression of frames over a slow link, after R6's numbers (question Q2 below) |
| reconnect | sessions persist on the server; iOS shows Retry; "terminal streams that drop and reconnect no longer get stuck"; Windows keeps a disconnected host disconnected after a restart until Connect | back-off 1 s … 30 s while the window is open, `connection lost · reconnecting`, Enter retries at once (R2) | maybe: after a restart of the GUI, Rex does not reconnect by itself; design/14's tab-set restore reattaches (question Q3) |
| version mismatch | client and server need not match, either may be newer; a newer client says what the older server lacks ("this server is too old for rex client ls; it needs Rex 0.1.0 or later"); refused only when too far apart ("update the server" / "update the client"); `rex whoami` gives `api_min_revision` | exact protocol match; the bridge refuses with both versions and offers `haetty remote install` (R5) | maybe: a range of accepted versions would let a remote stay older; costs keeping old message shapes (question Q1) |

Not found on Rex's pages: the wire format of its own client–server API, how a silent drop is detected (a ping or
TCP), what is queued during an outage.

## Questions for the person (decided 2026-12-05 as recommended: items 18–21 of the R0·R1 record)

- Q1: keep the exact version match (design/14 §14.8), or later accept a range (Rex's way)?
- Q2: frame compression over a bridge: decide after R6's measurements?
- Q3: should a window that restarts reconnect remote tabs by itself (design/14's tab sets), or stay disconnected
  until the person presses Enter (Rex's Windows client)?
- Q4: P-R1 (OSC 7501 marks for SSH tabs without the remote daemon, off by default): a stage, and where in the order?
