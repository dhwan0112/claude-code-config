# How other tools attach to haetty

haetty gives other programs a read-only view of its tabs: a command line, an MCP server and an event log. All three
go through the same rule (DESIGN §6.1): **a tab is visible only after the person allowed observing it**, and nothing
from outside can type into a tab, make a task or answer one of Claude Code's permission questions. Stage P5,
2026-12-03.

## Consent and roles

- **Observing is per tab and off by default.** The person turns it on with the palette's "Observing: allow or stop for
  this tab", or for every new tab with `observe-new-tabs = true`. An observable tab has a dim `◦` after its number.
  The flag lives in the daemon (it survives detach and reattach; a restored tab asks again).
- **Roles** (DESIGN §3.7). Every connection says who it is: `Control` (the window), `Report` (Claude Code's hooks and
  status line), `Observe` (everything on this page). Observe can list sessions, read an observable tab's screen,
  Claude Code state and the event log; every input, create, close or settings message from it is denied by the
  daemon. The command line below and `haetty mcp` use `ObserverClient`, a client type that cannot build any other
  message (a unit test checks its source).
- **What is never there:** typed text, prompts, tool input, file contents and selected text are not in the event
  log; a tab's screen text is given only while it is observable; no credentials are read or passed on.

## The command line

The instance is chosen by `HAETTY_INSTANCE` (stable when unset); `--help` after any subcommand prints its options.

| command | what it gives |
|---|---|
| `haetty status [--json]` | the daemon and its sessions (id, folder, title, state; `--json` adds the observable flag) |
| `haetty screen [--json] SESSION` | an observable tab's screen text and state (exit 3 when it is not observable) |
| `haetty events [--follow] [--json] [--since CURSOR]` | the event log after a cursor, observable tabs only; `--follow` keeps printing |
| `haetty wait …` | one line when a condition holds: `screen SESSION --contains TEXT`, `event SESSION --stop \| --permission`, `worker ID\|any [--until STATES]`, `pid`, `file`; exit 124 on timeout, 3 when not observable |
| `haetty workers [--json]` | the orchestrator's tasks and their workers' states |
| `haetty agents [--json] [SESSION]` | the subagents of observable Claude Code tabs |
| `haetty ps [--json] [SESSION]` | the processes of the running sessions (pid, parent, cpu, memory, command line; `*` marks a process that left the session's tree); asks the daemon as Control, read only when run |
| `haetty fleet [--json]` | every machine's sessions and workers and what waits for the person (this machine live; the others from the last list the window got, `as_of` in ms); observable tabs only, no command lines; read only; `hosts[]` has `name`, `host`, `state` (`local`; `connected` for a host whose file says `connected` and is at most 75 s old, the window writes it at each change and every 30 s while the link is up, and once as not connected at a loss or exit; otherwise `as_of`), `as_of` (ms, null for `local` and `connected`), `protocol`, `workers[]` (`session`, `task`, `title`, `state`, `why`, `cwd`), `more` and `not_now` (stage AD: `a worker did not start: t7` while dispatch has put a "not now" mark on that host, else null; the plain output shows `pauli: not now (...)` after the heading); `waiting[]` names the rows that wait on `local` and `connected` machines (never an `as_of` one). `why` (a blocked worker's blocker text) is printed for this machine only, and only by this command, never from a host's file |
| `haetty fleet --self [--json]` | only this machine: 1-minute load, CPUs, available memory (null where unknown: only Linux reads them) and each task's state; what another haetty reads over one `ssh -oBatchMode=yes HOST haetty fleet --json --self` when it chooses a host |
| `haetty task new --host any:A,B\|auto [--dry-run]`, `haetty handoff --host any:A,B\|auto [--dry-run]` | choose the machine, then start there (below); no queue here (see `haetty orch`, off by default), no retry, never moved |
| `haetty orch …` | the queue that starts tasks in order (off by default; below) |
| `haetty hosts [--dispatch-again HOST]` | the daemon hosts with max-workers, priority and a "not now" mark; the second form lifts the mark |
| `haetty sessions [--json]` | Claude Code's conversations from their transcripts (open, detached, closed) |
| `haetty log [FILE] [--grep T] [--lines A:B] [--tail N]` | the logs `haetty run` saved |

A SESSION is a session id or its start. Over SSH the same commands work on the machine that runs the daemon; the
remote daemon of P7 is not built yet. `screen`, `events`, `wait` and `haetty mcp` read only the tabs that allow
observing; `status`, `workers`, `agents` and `sessions` are haetty's own local commands and list every session (a
hidden one's folder and title included in `status`): a tool that should see only what the person allowed uses the
first four (DESIGN.md §6.1; who applies the rule to the session list is decided with P7).

### Choosing the machine for a task

A coordinating session spreads work by reading `haetty fleet --json` and calling `task new` for each task. Where it
wants haetty to choose among hosts it names (`any:`), or among the hosts that said `ssh-host.NAME.dispatch = yes`
(`auto`):

```
haetty fleet --json | jq '.hosts[] | {name, workers: (.workers|length), state}'
haetty task new --host any:pauli,dirac --dry-run --title "fix parser"   # see the choice, start nothing
haetty task new --host any:pauli,dirac --title "fix parser" --brief - < brief.md
haetty wait worker any --until verified,blocked,needs_review
```

- The line `chose pauli: 1 worker, load 0.2; dirac: excluded (max-workers 2 reached)` comes first on standard error; the remote's own answer (task id, `--json`) is on standard output, so a script reads it as it reads `task new --host HOST`.
- Rank: fewest running workers, then load per CPU (one decimal; memory under 1 GiB counts as full; an unknown load, such as a Windows host's, ranks after the known ones), then `ssh-host.NAME.priority` (higher first), then the name. The same input gives the same answer.
- Left out, each with its reason: ssh that needs a question (BatchMode), a host without `daemon = yes`, the repository or the base commit missing there, another haetty version, `ssh-host.NAME.max-workers` reached, a "not now" mark.
- With no fitting host the command exits 1 and lists every reason. `task new` queues and retries nothing, never moves a task and starts nothing later; a queue is `haetty orch` (design/27, off by default: config `orch = on`), which starts work only while `haetty orch run` runs.
- A host gets a "not now" mark when a worker it was given sent no report for 10 minutes (Claude Code not logged in there, for example). Only the person lifts it: the palette's "Dispatch to HOST again" or `haetty hosts --dispatch-again HOST`.

## The queue: `haetty orch`

A queue of tasks that haetty starts in order, with dependencies and slots (stage OQ1, 2026-12-25,
`docs/design/27-orchestration-layer.md`). Built on branch `haetty/orch`, on main from the second merge batch (2026-12-28), off by default (`orch = on`). It is not an
observer surface: `haetty orch` is a local command line that writes the queue, and `haetty mcp` has no queue tool.

**Off by default.** The config file's `orch = on` turns it on; haetty reads the file and never writes it. Every
command works while it is off (adding, listing, deciding), except `haetty orch run`, which refuses with `orch is off
(config: orch = on)`, exit 2; `orch status` then shows `off`. Nothing starts unless a runner the person can see runs.

**Who is who.** A command whose environment has a non-empty `CLAUDECODE` (Claude Code's Bash tool sets
`CLAUDECODE=1`) acts as an LLM: grade plan, named `llm`, or `llm-SESSION` inside a haetty tab (`HAETTY_SESSION_ID`).
Any other command line acts as the person (grade person, named `person`). This is a cooperative separation like the
daemon's roles, not a security boundary: a program that drops the variable is the person.
- Items the person adds start by themselves, in order. Items an LLM adds wait for the person's `haetty orch approve
  qN --seen V`, V the version `haetty orch show qN` printed, and stand in `orch decisions` as `approve` until then.
  Every edit adds 1 to the version; an approve with an older version is refused (exit 1: `qN changed after version
  V: read it again with haetty orch show qN`). An edit of an approved LLM item takes the approval back, and the
  runner does not start it until the person approves the new version.
- An LLM may add, edit, cancel, skip, requeue, pause and resume its own items, accept its own `auto` items, set the
  brake and lift one of grade plan or lower, `stop` without `--close`, hold leases and run the runner. Only the
  person approves, accepts a `review` item, lifts the person's brake or any stop, and uses `stop --close`.

| command | what it does |
|---|---|
| `haetty orch add --title T [--brief FILE] [--repo DIR] [--base B\|@qN] [--after qN,qN] [--needs NAME[:N]]... [--priority N] [--accept auto\|review] [--held] [--json]` | adds an item, prints `qN`. A title is one line without control characters, and so is the `--reason` of `pause`. Defaults: the repository is the current folder's git top level, the base its current branch, no brief. `@qN` is qN's task branch and puts qN in `--after`. The brief file (at most 64 KiB) is read now and its text stored: the worker gets that text, a later change to the file does nothing. `--held`: the worker starts held, only the person's click starts claude. `--host` other than `local` is refused (`only local items in this stage`) |
| `haetty orch edit qN [the flags of add] [--run] [--json]` | changes a pending or ready item; `--after ''` and `--needs none` clear, `--run` undoes `--held` |
| `haetty orch list [--json]`, `haetty orch show qN [--json]` | every item, one line each (status, after, needs, approval, hold, task, why, and after `·` the title) and the brake; one item in full with its version and stored brief, each line of it behind `\| ` |
| `haetty orch approve qN --seen V` | the person's go for an LLM's item as of version V (from `show`); without `--seen`, exit 2; a stale V, exit 1 and nothing written. Prints what was approved: version, title, repo, base, the brief's path, size and text |
| `haetty orch cancel qN`, `skip qN`, `accept qN`, `requeue qN` | cancelled; skipped (dependents go on as if it were done); done (from blocked, needs_review, no_report or a stopped status); ready again (from a stopped status only) |
| `haetty orch pause [qN] [--reason T]`, `resume [qN]` | with an item: a hold of a pending or ready item, which does not start until resumed. Without: the brake, no new starts, running workers go on |
| `haetty orch stop [--close]` | stop-all (below) |
| `haetty orch decisions [--json]` | what waits for the person: approvals, questions, held starts, blocked, needs_review, no_report, lost, refused and given-up items, stuck dependencies, items that can never start, a brake of the person or of a tool over MCP, a stop, all open slots waiting |
| `haetty orch status [--json]` | on or off, the limits, counts by status, the brake, the runner's pid or `none` |
| `haetty orch run [--once]` | the runner (below) |
| `haetty orch wait qN\|any [--until WORDS] [--timeout S]` | one line when the item is in one of WORDS, or changes; for `any`, when an item enters WORDS (or changes) after the first look; default 110 s |
| `haetty orch log [--follow]` | the queue's own event log, `<state>/orch/events.log`: `seq`, ms, kind, item and `k=v` fields, tab-separated; ids, words and numbers only, never a title, brief, path, branch or reason |
| `haetty orch slot run NAME[:N] [--timeout S] -- COMMAND...` | waits for N units of a resource, runs COMMAND holding them, gives them back, exits with COMMAND's code |

Exit codes: 0 done, 1 refused or unknown (one line on standard error says why), 2 a bad line or `orch run` while off,
124 a time limit (`wait`, `slot run --timeout`). The store is `<state>/orch/` (`queue.json`, `journal`, the locks and
`events.log`). A damaged line in the middle of the journal refuses every write (exit 1, with the line's number) until
the person repairs or removes it; reads print the note on standard error and show what was read.

**The runner.** `haetty orch run` runs in the foreground, one per machine (a second one gets `a runner runs (pid N)`,
exit 1). Every 2 s it reads the config, the daemon's sessions and the task records, and starts what may start: the
ready, approved, not-held items, by priority, then age, within `orch-active` (3), `orch-open` (6), `orch-per-hour`
(12) and each `orch-resource.NAME` (`heavy` 2). A start is `haetty task new`'s: a task titled `qN: <title>` with its
worktree and branch, a detached worker with `HAETTY_ORCH_ITEM=qN` in its environment, held only for `--held`. It
says each start and refusal on standard output. With no daemon it waits and says so once; it never starts one. After
its own restart or the daemon's it first maps every started item to what it finds: a task without a worker is `lost`,
a start cut short before its task is ready again. A worker's word is the one `haetty workers` shows: `verified`
makes the item done (or `needs_review` with `--accept review`), and a question, a block or a missing report puts it
in the decisions. `--once` makes one look and prints a summary.

**Pause, skip, stop.**
- `orch pause` is the brake: no new start; running workers go on. `orch pause qN` holds one item that has not
  started; a started one is refused: `qN is running: haetty does not interrupt a worker; open its tab`.
- `orch skip qN`: the item will not run; if it started, the queue stops waiting for it and its worker goes on until
  the person closes it. Its dependents count it as done.
- `orch stop`: a brake with the reason `stop`; the runner exits at its next look (`stopped by orch stop`, exit 0).
  A start already under way goes back to ready. Nothing starts again until the person runs `orch resume` and a
  runner. It lists the live workers, which go on. `--close` (the person only) also closes their sessions as closing
  their tabs does: worktree, branch, task record and conversation stay, and a restored tab resumes the conversation.

**No retry.** Nothing is re-run by itself. A refused start stays `start_refused`, a vanished worker `lost`, until
someone runs `orch requeue qN`. A requeue of an item that has started `orch-max-attempts` times (3) gives `gave_up`
instead, and a further requeue needs a higher limit; the same holds when a restart would make such an item ready
again. A running item is never moved.

**JSON** (one line each):
- an item (`add`, `edit`, `show --json`; `list --json` is an array of them): `{"id","title","status","approved",
  "version","held":null|"plan"|"person","after":["q1"],"needs":[{"resource","units"}],"priority","accept","start",
  "attempts","task":null|"t7","branch":null|"task/t7-…","why","since_ms","by","grade","repo","base","brief",
  "brief_text","host","added_ms"}`;
- `decisions --json`: `[{"item":"q3"|null,"what","since_ms","action","detail"}]`; `what` is a status word, `approve`,
  `stuck_dep`, `cannot_start`, `paused` or `open_full`; `action` says what to do (`approve it: haetty orch show
  q3, then haetty orch approve q3 --seen VERSION`); `detail` is the title or the reason;
- `status --json`: `{"orch":"on"|"off","limits":{"active","open","per_hour","max_attempts","start_grace_s",
  "resources":{"heavy":2}},"counts":{"ready":1,…},"brake":null|{"grade","by","reason","stop","at_ms"},
  "runner":PID|null,"runner_runs":true|false}`.

**Resources.** An item's `--needs heavy` holds a unit of `heavy` while its worker works. Inside a worker, `haetty orch
slot run heavy -- CMD` holds one around one command; it runs at once without a second unit when its own item
already holds it. A lease left by a killed process is given back by the next `slot run` or the runner.

**What haetty never does here.** It answers no permission question, start-up or trust dialog for anyone; it never
starts a held worker (only the person's click does), sends no input as the person, adds no permission flag and
changes no Claude Code setting. It never pauses, interrupts or closes a running worker by itself, never retries by
itself, never starts an LLM's item before the person's approval, and never writes the config. Limits gate starts
only.

## Messages between machines

`haetty send HOST:TAB TEXT` and `haetty ask [--to HOST:TAB] QUESTION` reach a tab on another machine through the
window's own ssh link to it (design/16 §16.2). Nothing is sent without three things: a window on this machine that
holds the link to HOST (otherwise `HOST: not connected (no window holds its link)`), `ssh-host.HOST.messages = send
| both` here, and `ssh-host.THISNAME.messages = receive | both` on HOST, where THISNAME is this machine's
`machine-name`. The name is no stronger than the ssh login that carries it, so the receiver also limits what comes in:
30 an hour from one machine, 16 KiB, a chain no deeper than 3 machines, and nothing to a session that runs without
permission questions unless `ssh-host.THISNAME.messages-bypass = yes`. A message is program input: it waits for the
receiving session's turn like a local one, never answers a permission question, and the person stops a machine with
the palette's "Stop messages from HOST". Not in `haetty mcp`.

What the sender is told. `haetty send HOST:TAB` ends with `accepted by HOST for TAB; it may still be refused or
withdrawn there before it is delivered, and nothing here will say so`: the receiving daemon checks again when the turn
comes (a session that began to run without permission questions, a stopped machine or tab, a closed session withdraw
the message) and nothing travels back after it has said yes. Only `haetty ask` hears of a withdrawal, as its answer
never comes. A `send` or `ask` that no window carries, or that the receiver refuses at once, says why on the spot.
`HOST:TAB` in a reply is the sender's task id or session id; a send from a shell that is in no haetty session has no
address to reply to, and counts as the deepest chain (3). A worker made with `--host` is given its coordinator
(`HAETTY_COORDINATOR=MACHINE:SESSION`) only when this machine's `ssh-host.HOST.messages` is `receive` or `both`, and
its plain `haetty ask` falls back to asking the person if the coordinator refuses for a policy reason.

## MCP: `haetty mcp`

A Model Context Protocol server on standard input and output (JSON-RPC 2.0, one message per line, protocol versions
2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05; no network, no new dependency). It connects to the daemon as an
observer only and never starts one. A tab whose observing is off is in no answer, and its id gets the same answer as
an unknown id (`no observable session ID`).

| tool | arguments | gives |
|---|---|---|
| `sessions` | — | the observable tabs: id, title, folder, program name, state, window or not, Claude Code's attention, busy, turns, report status |
| `screen` | `session` | the tab's screen text and state (as `haetty screen --json`) |
| `events` | `since`, `wait` (0–600 s), `limit` (1–500, 100) | `{"events":[…],"cursor":N,"more":bool}`; with `wait` it waits for a first new event |
| `wait` | `for` (`screen`, `turn_end`, `permission`, `worker`), `session`, `text`, `worker`, `until`, `timeout` (≤ 600, 60) | `{"met":true\|false,"line":…}` |
| `workers` | — | the worker table (a task whose session is not observable is left out) |
| `agents` | `session` | the subagent tables of observable Claude Code tabs |
| `processes` | `session` (optional) | pid, parent, name, cpu, memory and the `left` flag of the observable tabs' processes; names only, never a command line |
| `fleet` | — | the same object as `haetty fleet --json`, from the observable tabs of this machine and the last lists of the others; a worker that asks shows by its attention (an ask message's text is not read); no `why`; a task whose session is not observable is left out |
| `run_log` | `name`, `grep`, `lines` (`A:B`), `tail` | without `name` the saved runs; with it the selected lines (a file name from the list, never a path) |

Every tool is marked `readOnlyHint`. Calls run in parallel (at most 16; a ping is answered during a wait), a cancelled
call's answer is dropped, an answer over 48,000 bytes is cut (Claude Code keeps results over 50,000 characters in a
file instead), and a line over 1 MiB is refused. Errors: `-32700` (not JSON), `-32600` (not a request), `-32601`
(unknown method, also Claude Code's first `server/discover` probe), `-32602` (unknown tool, bad arguments); a tool
that fails answers with `isError: true` and one line of text.

**In Claude Code.** `haetty mcp install [--scope user|local|project]` shows Claude Code's own command and runs it
after Enter; `uninstall` removes it; `--print` only shows it. The default scope is `user` (every project). The
registered program is the `haetty` on `PATH` that is this program, so the installed link keeps working after an
update; another instance registers as `haetty-NAME` with `-e HAETTY_INSTANCE=NAME`. The same commands are on the
Connections screen (palette "Connections"). By hand:

```sh
claude mcp add --scope user haetty -- ~/.local/bin/haetty mcp
claude mcp remove haetty --scope user
```

On Windows the line `--print` shows names `claude` and has this haetty.exe in double quotes, the one spelling cmd,
PowerShell and Git Bash all run as it stands (the `current` folder of the install when that is on `PATH`):

```
claude mcp add --scope user haetty -- "C:\Users\<you>\AppData\Local\Programs\haetty\current\haetty.exe" mcp
```

**Windows.** haetty.exe is a windowed program. A client that starts it with pipes (Claude Code, an editor) and a
shell's `< requests > answers` (cmd, Git Bash, PowerShell's `Start-Process -RedirectStandardInput/-Output`) get the
same bytes as on Linux: UTF-8 whatever the console's code page, one `\n` after each message, never `\r\n`; a request
may end in `\r\n`, and a byte order mark before the first request is passed over. PowerShell's own pipeline
(`… | haetty mcp`) got no line back from the windowed program; inside a haetty tab `haetty` is a console program and the
pipeline works, and PowerShell reads Hangul back only with `[Console]::OutputEncoding` set to UTF-8. Checked by
`tests/mcp_stdio.rs` and `tests/mcp_install.rs` (stage PW4).

Claude Code 2.1.334 defers MCP tools by default (tool search): only the server's name and its one-line instructions
are in the context until the model looks a tool up. With `ENABLE_TOOL_SEARCH=false` the seven tool definitions are
loaded at once: their `tools/list` answer is 2,531 bytes; the measured context size is in
[history/2026-12-03-p5.md](history/2026-12-03-p5.md).

**In other MCP clients** that start a command over stdio (OpenCode, editors): the command is `haetty` with the
argument `mcp`. OpenCode, after its current (V2) documentation, not tried here (`opencode.json`):

```json
{ "mcp": { "servers": { "haetty": { "type": "local", "command": ["haetty", "mcp"] } } } }
```

### Making tasks: `haetty mcp --tasks NAME`

The forced command decides it, not the tool. `haetty mcp --tasks NAME` (NAME: letters, digits, `.`, `-`, `_`, at most
32 characters) is the same server plus one tool, which is not listed and not callable without the flag:

| tool | arguments | gives |
|---|---|---|
| `task_new` | `repo`, `brief` (at most 16 KiB), `model` (optional) | `{"id","branch","worktree","session","state":"held","by","start"}`: the same worktree task as `haetty task new`, its record saying `by=NAME` |

- Only a repository named in `mcp-task-repos` (comma-separated absolute folders in the config file; empty: none), and
  `repo` must be exactly its top folder. A path that is not a folder, not a git repository or not listed gets the same
  answer, so a caller cannot probe the machine's paths. At most 3 tasks made from outside may be open (a record with `by`
  whose worktree still exists; removing the task closes it); the count, the id and the record are made under one lock
  file in the tasks folder, so two tools at once cannot pass the limit together. A brief of at most 16 KiB with no
  control characters except newline and tab (and no Unicode format characters such as bidi or zero-width ones) is
  taken. The checks run in the `haetty mcp` process before anything is made.
- The worker starts **held**: the session exists and the sidebar's Workers shows `– t5 held · by NAME · click to start
  · TITLE` (the hint dim, in front of the outside title), but no `claude` runs until the person's click on that line,
  or Enter on it with the sidebar focused and the row selected. The worker has the daemon's own environment, never the
  ssh login's.
- `mcp-task-start = at-once` lets the person's window start such a worker itself. It does so only when the worker
  command is the plain `claude` and its arguments have none of `--dangerously-skip-permissions`,
  `--allow-dangerously-skip-permissions`, a `--permission-mode` other than `default` or `plan`, `--settings`,
  `--allowedTools`, `--allowed-tools`; otherwise the worker stays held and the line says `at-once ignored`. **A
  permission default set in Claude Code's own settings (a `defaultMode` of bypass or auto, allow rules) is not read by
  haetty and not seen: with such a default, `at-once` runs an outside brief without questions.** Leave `at-once` off
  unless Claude Code's own settings ask.
- The tool is not read-only (`readOnlyHint` false). The server still has no way to type into a tab, answer a permission
  question or start a held worker: it uses only the observer connection and the task connection (`Role::Task`, which
  can create a held session and nothing else, not even list sessions).
- A forced command in `authorized_keys` for the key of such a tool:
  `command="/home/USER/.local/bin/haetty mcp --tasks rakazo",restrict ssh-ed25519 AAAA…` (the name after `--tasks` is
  what the task record says; use one name for each tool). `restrict` is needed (no pty, no forwarding, no
  environment: do not add `environment=` or an `AcceptEnv` beyond the default for this key's login). A key without
  `command=` and `restrict` is a full login. `haetty mcp --tasks` refuses to serve (exit 1, a line on standard error)
  when its process has an ssh marker (`SSH_CONNECTION`, `SSH_CLIENT` or `SSH_TTY`) and `HAETTY_CONFIG_DIR`,
  `HAETTY_STATE_DIR`, `HAETTY_SOCKET`, `XDG_CONFIG_HOME` or `XDG_STATE_HOME` is set, because the login then moved the
  settings or the daemon. It cannot tell a variable set by the server's own `.ssh/environment` or a `~/.pam_environment`
  from one the client sent, and it does not look at other variables (`HOME`, `PATH`): the forced command's account and
  its login files are the person's to keep clean.

### The work queue: `haetty mcp --orch NAME`

The same server plus five tools for haetty's work queue (`haetty orch`) on this machine: three read it, two change it. NAME follows the rule of
`--tasks`; one server takes one of the two flags. Without the flag the tools are not listed and not callable.

| tool | arguments | gives |
|---|---|---|
| `orch_list` | none | the items as `haetty orch list --json` prints them, without `brief`, `brief_text` and `host` |
| `orch_decisions` | none | `haetty orch decisions --json`: what waits for the person |
| `orch_wait` | `item` (`qN` or `any`), `until` (statuses, comma-separated), `timeout` (default 60 s, at most 600) | `{"met","line"}` |
| `orch_add` | `repo`, `brief`; optional `title`, `base`, `after`, `needs`, `start`, `accept` | the new item; `approved` is always `false` |
| `orch_pause` | optional `reason` (at most 200 characters) | `{"paused","by","already"}` |

- With `orch = off` each of them answers `orch is off (config: orch = on)`, reads nothing and makes nothing.
- The first three read the queue's files without its lock and change none of them.
- `orch_add` proposes: the item never starts before the person approves it (`haetty orch show qN`, then `haetty orch
  approve qN --seen V`). `repo` must be listed in `mcp-task-repos`. `brief` is text, at most 16 KiB, never a file's path;
  `haetty orch show` and `approve` put `| ` before each of its lines (a line without it is haetty's). `needs` names at most 8 resources in 200 characters.
  At most 3 items of one NAME wait for approval. The queue shows who added an item: `mcp-NAME`.
- An item is added with `start: held` and `accept: review`. `start: run` and `accept: auto` are refused unless the config
  has `mcp-orch.NAME = plan`.
- `orch_pause` stops new starts. Workers and Fleet show the pause, Fleet with NAME and the reason, and `orch_decisions`
  lists it. When the queue is paused already, it changes nothing and says who paused it. No tool
  lifts a pause, approves, accepts, edits or cancels.
- No tool changes the order: `orch_add` refuses `priority`, since an item with a higher one would start before yours once
  you approve it. `haetty orch edit qN --priority N` is yours.
- A title, a repository's path and the reason an item stopped are shown; the text of a brief and its file's path are not.
- The ssh rule of `--tasks` holds here too: it refuses to serve an ssh login that moved the settings or the daemon.

## The event log

`events.log` in the instance's state folder, one JSON object per line; `haetty events --json` and the MCP `events`
tool give the same objects:

```json
{"seq":42,"ms":1764730000000,"time":"2026-12-03T02:46:40Z","kind":"attention","session":"s3","fields":{"attention":"Ask","event":"PermissionRequest"}}
```

`seq` grows by one per line and continues across daemon restarts; the cursor of `--since` and of the MCP tool is a
`seq`. `fields` are strings. Kinds of a tab's lines include `observe` (`on` 1 or 0), `session_created`, `session_exited`,
`session_closed`, `claude_started`, `claude_ended`, `attention` (the mark and the hook event that set it),
`correction`, `lesson_caught`, `ide_proposal`, `ide_answer`, `message_sent`, `message_queued`, `message_delivered`,
`message_answered`, `message_cancelled`, `messages_receive`, `slow_input`, `latency`, `error`. Daemon-wide lines
(start, stop, health) are not shown to observers, and nothing from before a tab's consent or after it was withdrawn.

## Tools that only take HTTPS: what a bridge needs

Some clients start no local command and take only an HTTPS (Streamable HTTP or SSE) URL. Rakazo is the first one
the person uses (its server runs on another machine, pauli). Rakazo's own documentation offers a way without a bridge:
its server may start a stdio server through `ssh` when the deployment allows it (`MCP_STDIO_ENABLED=true`,
`MCP_STDIO_ALLOWED_COMMANDS=ssh`; only its admins add such a server). The command is then
`ssh … kim@<this machine's tailnet name> ~/.local/bin/haetty mcp`, ideally with a key restricted in
`authorized_keys` to exactly that command (`command="…/haetty mcp",restrict`). The research and the steps:
[history/2026-12-03-p5.md](history/2026-12-03-p5.md), "Rakazo".

If HTTPS is required instead, a bridge is not built yet; it would need:

- **One endpoint**, `POST /mcp` (Streamable HTTP: one JSON-RPC message in, its answer out; a session id is not
  needed), passing each message to a `haetty mcp` it runs and the answer back. Nothing else is served.
- **A local-only listening address** (`127.0.0.1`), never `0.0.0.0`.
- **A token:** every request carries `Authorization: Bearer <token>`; the token is random, made by the person, kept
  in a file only they can read, and never logged; a request without it gets 401 and reaches nothing.
- **Reachable only inside the tailnet:** `tailscale serve` in front of the local port gives an HTTPS name with a valid
  certificate (`https://<machine>.<tailnet>.ts.net/mcp`); never `tailscale funnel` (that is the open internet).
- **The same read-only server:** the bridge adds no tool; the observe consent and the role checks stay in the daemon.
- In Rakazo: Integrations → + → MCP server → HTTP, the URL, "Bearer token". Rakazo accepts private addresses only with
  `MCP_ALLOW_PRIVATE_ENDPOINT=true`; a tailnet HTTPS name with a public certificate may not need it (unverified).

Input from another tool (a "delegate" role) is P8's design question, not part of this page.
