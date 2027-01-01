# 27. The orchestration layer (OQ1 built, off by default)

**Status: stage OQ1 built on branch `haetty/orch` and merged into main with the second merge batch (2026-12-28);
off by default (config `orch = on`). This document was design/22 on its branch; 22 and 23 went to the keychain and
sysbar drafts, so it is 27 on main. The
scope change was approved by the person 2026-12-25 (waiting items 43 and 45; §27.15 Q1 and Q3). Built: the pure
modules of `crates/haetty-orch` (stage OQ0, extended in OQ1) and the `haetty orch` commands with the runner `haetty
orch run` (stage OQ1; §27.13.2). No screen and no protocol change: the candidates are in §27.13.3. Open questions:
§27.15 and waiting items 46 to 53 (44 and 54 to 57 answered 2026-12-25). The waiting item numbers in this
document are the branch's; on main the open 46 to 53 are 120 to 127.** Written 2026-12-25 on kramers,
branch `haetty/orch` from `main` `db67c44` (protocol 32). Lines of other files are cited from that commit, except
design/02, cited from this branch (OQ0 adds one row to its crate table at line 89); design/25 (design/21 on `haetty/layout` when this was written) and `workflow.rs` are
cited from branch `haetty/layout`. Other orchestration tools (Claude Code's own
mechanisms, session runners, batch runners, generic schedulers) are compared in
[history/2026-12-25-orch-research.md](../history/2026-12-25-orch-research.md), with eleven recommendations tied to
the sections here; none changes this design until the person decides.

The person's words (Korean, verbatim, with an English gloss):

- "쓰는 동안에도 다른 개발은 할 수 있잖아 개발할게 한두개가 아니잖아?" (while one thing is being written, other
  development can go on; there is more than one or two things to build).
- "그게 오케스트레이션이야." / "그걸 haetty가 관리할 수 있어야 해" (that is orchestration / haetty must be able to
  manage it).
- "haetty가 매개가 되어서 쉬지않고 agent를 굴릴 수 있게 직접 오케스트레이션을 맡은 사용자나 llm이 haetty를 만질 수
  있어야해 mcp보다 한급 위 그러나 하네스/플랫폼보다는 하나 아랫급 느낌이랄까" (haetty as the medium, so agents run
  without pause; the user or the LLM in charge of orchestration must be able to drive haetty directly; one level above
  MCP, one level below a harness or platform).
- The example: "한 세션이 커밋 검사를 기다리는 동안 다음 기능을 시작" (one session waits for its commit check while
  the next feature starts). §27.10 walks through it.

The approval (verbatim, with an English gloss):

- "설계 16의 16.4 변경을 승인합니다. 제가 등록한 작업에 한해 haetty가 차례로 자동 시작합니다. 가지 haetty/orch에서만,
  기본 꺼짐으로 만드세요." (I approve the change of design/16 §16.4. Only for tasks I registered, haetty starts them
  automatically in order. Only on branch haetty/orch, off by default.)
- The same message asked for (a summary, not the person's words): the queue, dependencies, concurrent slots, the
  next-start rule and recovery after a restart working when turned on; a person and an LLM both using it from the
  command line; no permission question answered for anyone, what the person must answer collected in the decisions
  list; pause, skip and stop-all; no endless re-run of a failed task; unit tests and a test with a fake agent, never a
  real Claude session; no merge into main; a new screen or protocol change only as candidates in this document.

OQ0 is a document plus pure modules: no screen, daemon code, protocol, setting, CLI command or reference frame
changed. The layer contradicted design/16 §16.4 as written ("not a scheduler", "no queue", "nothing starts in the
background"); with the approval those texts changed (§27.11). OQ1 adds a CLI command and config keys, still no
screen, no daemon code and no protocol change (§27.13.2).

## 27.1 The person's request and the interpretation checked

The interpretation, point by point, with what the repository says.

**(a) Judgement stays with a person or an LLM; haetty keeps execution going; no model inside haetty.** Confirmed.
- design/06:101-102: "Scope: one task → one worker; no automatic decomposition, no automatic merging".
- design/16:202: "Spreading several tasks is the coordinating session's job".
- design/01:27-28 (principle 5) and CLAUDE.md: haetty runs the user's installed `claude` and observes it.
- Correction: haetty keeps the *slots* full, not every *worker* moving. A worker at a trust or start-up dialog, or at
  a permission question, waits for the person (design/06:225-226: "the folder-trust and other start-up questions stay
  the person's"). STAGES.md:455-456: "Nobody answers permission questions: not the coordinator, not a worker, not
  haetty." Such a worker frees its active slot (§27.6) and appears in the decisions list (§27.4.3).

**(b) The same commands and the same state for a person and an LLM; MCP a thin adapter.** Partly.
- The state model and the command names are shared.
- MCP is a deliberately narrower surface. Plain `haetty mcp` reads only, over `ObserverClient` (CONNECT.md:3-5).
  `--tasks NAME` adds only `task_new`, with the held start, 3 open tasks and `mcp-task-repos` (CONNECT.md:150-180,
  `mcptask.rs:12`). A test forbids tool names with `send`, `create`, `task`, `answer`, `close` and others
  (`crates/haetty-gui/src/mcp.rs:719-737`).
- So: one state, one command set, and grades (§27.5). An MCP client is graded lower than the CLI in a tab.

**(c) What exists.** Confirmed; the list is longer than the first draft had.
- `task new` (coord.rs:221-258), `workers [--json]` (words at coord.rs:65), `wait worker ID|any [--until]`
  (coord.rs:125-202), `send`, `ask`, `handoff [--summary] [--to]`, `--host H|any:|auto`, Fleet and `fleet --json`,
  `haetty merge`, `hosts --dispatch-again`, `observe-workers`, `events --follow`, MCP `events` and `wait`.
- The held start: `CreateHeld`, and `StartHeld` only with `Origin::Human` (daemon lib.rs:1707: "StartHeld from a
  program" is denied).
- `dispatch.json`: persisted host marks and pending starts under a lock (dispatchstate.rs). This is the precedent for
  persisted orchestration state.
- The daemon's message queue, memory only (design/16:80), already delivers the next instruction when a worker is
  ready (design/06:245-251).

**(d) What is missing.** Confirmed, with nuance.
- No queue and no dependencies. `Task` has no state, dependency or priority field (haetty-proto `query.rs:181-199`).
  `parse_task` drops a record with neither worktree nor session (query.rs:293), so an item that has not started
  cannot be a `.task` file. It needs its own store (§27.7.3).
- No local worker cap. The only caps are `ssh-host.NAME.max-workers`, MCP's 3 open tasks and the daemon's 8 held
  sessions (lib.rs:84).
- Heavy-check slots exist only as development tooling (`tools/heavy.sh`, 2 slots, flock). The product cannot call it:
  "No Python, no shell scripts, no jq/flock/delta at run time" (design/01:19-20).
- A list of the person's decisions exists in part: Fleet's "Waiting for you" counts `asks` and `needs_review`
  (waiting item 3). It misses start-up dialogs, held starts, not-now marks and lost workers.
- Recovery exists in part. Task files, the event `seq` and `dispatch.json` survive a daemon restart. Sessions, held
  specs, messages and the observed ranges do not: "The daemon dies → its sessions' programs end with it"
  (design/02:65).
- No orchestrator events: no event kind carries a task or worker state, and `wait worker` polls once a second
  (coord.rs:201).

**(e) Conflicts.** Confirmed, and wider than first listed. §27.11 quotes each with the proposed wording.
- design/16 §16.4: the title "(not a scheduler)" (16:165) and the four "Not done" lines (16:192-195 before the
  approval).
- The same rule in RULES #168 (RULES.md:242), CONNECT.md:36 and :63, help.rs:154.
- These changed with the approval (§27.11), except help.rs:154, which is code and changed with OQ1 (`--host`: "no
  queue here (the queue is `haetty orch`)").
- design/02:32: "The daemon exits when it has had no session and no client for 10 s."
- design/14:511-514 (reads only while a window is visible), 14:547-549 (who may start a job), 14:793-794 and
  design/20:183, :519 (nothing in the background).
- design/01:25, principle 4: "Event-driven: no polling loops, no timers while idle".
- design/25:644: "There is no fourth source" for the Workflow view.

## 27.2 Where the layer sits

| | MCP (`haetty mcp`) | haetty's orchestration layer (this design) | The harness or platform (Claude Code, the Agent SDK, the Workflow tool) |
|---|---|---|---|
| What it is | a tool surface: one call does one thing (list, wait, `task_new`) | a durable plan and rules that run between the orchestrator's calls | the model loop, tools, permissions, sub-agents, context |
| Memory between calls | none; the caller keeps the plan in its context | the queue on disk: items, dependencies, limits, leases, the brake | the conversation |
| What runs between calls | nothing | a runner the person can see: it starts the next item when a slot, the dependencies and the brake allow | the model |
| Who decides *what* and *in which order* | the caller | the orchestrator (a person or an LLM) writes items and `after` edges | the model, the person |
| Who decides *when* | the caller | haetty, deterministically (§27.7.6) | the model |
| Judgement about the work | none | none: no model, no prompts of its own | all of it |
| haetty may change it | yes | yes | never: "Claude Code's behaviour is never changed behind the person's back" (NORTH-STAR.md:19) |

An analogy: `make -j`, a CI runner, a job scheduler. Each item is a Claude Code session in its own worktree. The
orchestrator writes the plan; haetty only keeps it moving. This is the gap NORTH-STAR.md:45 lists as not done ("a
stage run entirely through a coordinator and workers").

## 27.3 Concepts and states

### 27.3.1 Items

An **item** `qN` is one piece of work the orchestrator put on the queue. Its id is durable per machine and never
reused: `next_id` only grows (`model.rs` `State::next_id`). When it starts it becomes an ordinary haetty task `tN`
with a worktree, a branch and a worker session, made by the same code as `task new`.

| Field (`model.rs` `Spec`) | Meaning | CLI flag |
|---|---|---|
| `title` | the task title; never in an event | `--title T` |
| `brief` | the brief file's path, shown only; OQ1 reads the file at add or edit (at most 64 KiB) and stores its text as `brief_text`, which is what the worker is given; never in an event | `--brief FILE` |
| `repo` | the repository | `--repo R` (default: the current folder's top level, as `task new`) |
| `base` | a branch (`main`) or `@qN`: the branch of a dependency, resolved when the item starts; `@qN` needs qN in `after` (`queue.rs` `check_spec`) | `--base B\|@qN` |
| `host` | `local` or a named host; OQ1 takes `local` only and refuses a named host at add ("only local items in this stage"; remote is OQ4) | `--host H` |
| `after` | dependencies: items that must be `done` or `skipped` first | `--after q1,q2` |
| `needs` | resources held while the worker works (`heavy:1`) | `--needs heavy[:N]` |
| `priority` | higher first; default 0 | `--priority N` |
| `accept` | `auto`: a `verified` report with evidence is done; `review`: the person reviews | `--accept auto\|review` |
| `start` | `run`, or `held`: only the person's click starts the worker | `--held` |

Each item also records `by` (who added it), `by_grade`, `status`, `added_ms`, `since_ms`, `attempts`, the start
`token`, once started its `task`, `branch` and `host_used`, and `why` (a refusal's reason, or the cancel note)
(`model.rs` `Item`). OQ1 adds `approved` (true when the person added it; false for an add below grade person until
the person's `orch approve`) and `held` (the per-item pause of `orch pause qN`). Waiting item 56 adds `version` (1
at add, one more for every edit; `orch approve qN --seen V` approves version V only).

### 27.3.2 Statuses and what each holds

`holds_active` = Starting, Running. `holds_open` = Starting, Running, Background, Waiting. `holds_needs` = Starting,
Running, Background, Waiting(asks) (`model.rs` `Status`).

| Status | Word | Meaning | Active | Open | Needs | In the decisions list |
|---|---|---|---|---|---|---|
| Pending | `pending` | an `after` item is not done | – | – | – | only as `stuck_dep` when a dependency is cancelled or stopped |
| Ready | `ready` | every dependency done; waits for a slot | – | – | – | no (it moves by itself), except through `open_full` |
| Starting | `starting` | the runner journaled a start and is making the worker | yes | yes | yes | no |
| Running | `running` | the worker's turn is busy | yes | yes | yes | no |
| Background | `background` | the turn ended with background work in flight (a commit check); Claude Code wakes it | – | yes | yes | no |
| Waiting(asks) | `asks` | a permission question or a `haetty ask` | – | yes | yes | yes: answer it in its tab |
| Waiting(held) | `held` | a held start | – | yes | – | yes: start it |
| Waiting(no_turn_yet) | `no_turn_yet` | alive, no turn finished `start_grace_ms` after the start (a start-up or trust dialog) | – | yes | – | yes: open its tab |
| Waiting(blocked) | `blocked` | reported `STATUS: blocked` | – | yes | – | yes |
| Waiting(needs_review) | `needs_review` | reported, or verified while `accept = review` | – | yes | – | yes |
| Waiting(no_report) | `no_report` | a turn ended without a valid STATUS | – | yes | – | yes |
| Stopped(start_refused) | `start_refused` | making the worker failed | – | – | – | yes |
| Stopped(lost) | `lost` | the worker is gone without a final report | – | – | – | yes |
| Stopped(gave_up) | `gave_up` | OQ1: a requeue, or a recovery that would make it Ready again, while `attempts` ≥ `orch-max-attempts` | – | – | – | yes |
| Done | `done` | final | – | – | – | no |
| Skipped | `skipped` | OQ1, final: `orch skip`; dependents count it as done; a started worker goes on, the person closes it | – | – | – | no |
| Cancelled | `cancelled` | final | – | – | – | no |

Two flags of an item hold it back without being statuses (OQ1): `approved` false (held back as `waits for the
person's approval`, listed as `approve`) and `held` (held back as `held`, never listed).

A worker waiting for the person keeps an open slot (its worktree and its review are real costs) but frees its active
slot. A permission question keeps its resources too: the command that asked may run once it is answered.

### 27.3.3 The state diagram

Edges are labelled with what moves them: runner operations (`Starting`, `StartRefused`), observed worker words (from
`workers --json` plus `held`, `gone` and `no record`), and client operations (add, edit, cancel, skip, accept,
requeue). Pause, resume, approve and the per-item hold change no status: they gate the `Ready → Starting` edge.

```mermaid
stateDiagram-v2
    [*] --> Pending: add, a dependency not done
    [*] --> Ready: add, every dependency done
    Pending --> Ready: the last dependency is done, or edit removes the unfinished ones
    Ready --> Pending: edit adds an unfinished dependency
    Ready --> Starting: runner Starting with a fresh token, no brake
    Starting --> Ready: recovery, no linked task record
    Starting --> Stopped: StartRefused, or gone once Started is journaled, or gone in recovery
    Starting --> Running: running
    Starting --> Background: background
    Starting --> Waiting: asks, held, blocked, needs_review (verified, accept review), no_report, no_turn_yet past grace
    Starting --> Done: verified with accept auto
    Running --> Background: background
    Background --> Running: running, Claude Code woke it
    Running --> Waiting: asks, held, blocked, needs_review (or verified, accept review), no_report, no_turn_yet
    Background --> Waiting: asks, held, blocked, needs_review (or verified, accept review), no_report, no_turn_yet
    Waiting --> Running: running, the person answered, started or sent
    Waiting --> Background: background
    Running --> Done: verified with accept auto
    Background --> Done: verified with accept auto
    Waiting --> Done: verified with accept auto, or accept
    Running --> Stopped: gone or no record
    Background --> Stopped: gone or no record
    Waiting --> Stopped: gone or no record
    Stopped --> Running: the person reopened its conversation
    Stopped --> Background: background, the person reopened its conversation
    Stopped --> Waiting: the person reopened its conversation
    Stopped --> Pending: requeue, a dependency not done
    Stopped --> Ready: requeue
    Stopped --> Done: accept, or verified after the person reopened it
    Pending --> Cancelled: cancel
    Ready --> Cancelled: cancel
    Starting --> Cancelled: cancel
    Running --> Cancelled: cancel, the worker goes on
    Background --> Cancelled: cancel, the worker goes on
    Waiting --> Cancelled: cancel, the worker goes on
    Stopped --> Cancelled: cancel
    Starting --> Stopped: recovery with attempts at the maximum (gave_up)
    Stopped --> Stopped: requeue with attempts at the maximum (gave_up)
    Pending --> Skipped: skip
    Ready --> Skipped: skip
    Running --> Skipped: skip, the worker goes on
    Background --> Skipped: skip, the worker goes on
    Waiting --> Skipped: skip, the worker goes on
    Stopped --> Skipped: skip
    Done --> [*]
    Skipped --> [*]
    Cancelled --> [*]
    state Waiting {
        asks
        held
        no_turn_yet
        blocked
        needs_review
        no_report
    }
    state Stopped {
        start_refused
        lost
        gave_up
    }
```

`accept` applies only from `blocked`, `needs_review`, `no_report` and `stopped` (spec, queue.rs rules). A `verified`
report with `accept = review` becomes `needs_review`. A turn that ended without a report gives `no_report` at once,
even inside the start grace (test `a_starting_item_with_a_turn_and_no_report_waits_as_no_report_before_the_grace_ends`).
`lost` never becomes a start again without `requeue`, and `requeue` past `orch-max-attempts` gives `gave_up`.

### 27.3.4 From worker words to statuses (`reconcile::status_for`)

| What the runner reads | Item status |
|---|---|
| alive, `running` | Running |
| alive, `background` | Background |
| alive, `asks` / `held` / `blocked` / `needs_review` | Waiting(asks / held / blocked / needs_review) |
| alive, `verified` | Done with `accept = auto`, else Waiting(needs_review) |
| alive, `no_report`, turns 0 | Starting stays Starting until `since_ms + start_grace_ms`, then Waiting(no_turn_yet); a later status → Waiting(no_turn_yet) |
| alive, `no_report`, turns > 0 | Waiting(no_report) |
| a record, no live session (`gone`) | Stopped(lost); a Starting item only once `Started` is journaled; in `reconcile::recover` a Starting item becomes Stopped(lost) at once, with or without a task |
| no record | Starting: no change (the start may be in flight); any other started item: Stopped(lost); in `recover` a Starting item becomes Ready; a Stopped item stays as it is in both |

Pending, Ready and final items ignore observations. `verified` means what design/06:159-161 says: STATUS verified
with EVIDENCE that is not empty or "none".

## 27.4 Commands

### 27.4.1 The CLI (stage OQ1)

One command set, the same for the person and an LLM; the grade a command runs with is §27.5's. Every command works
while the queue is off (config `orch = off`, the default), adding, listing and deciding included, except `orch run`,
which refuses: `orch is off (config: orch = on)`, exit 2; `orch status` shows `off`. Output is text, JSON with
`--json` where listed. Exit 0 ok, 1 refused or unknown, 2 usage (or `run` while off), 124 timeout.

| Command | What it does (as built in OQ1) | Lowest grade |
|---|---|---|
| `haetty orch add --title T [--brief FILE] [--repo DIR] [--base B\|@qN] [--after q1,q2] [--needs NAME[:N]]... [--priority N] [--accept auto\|review] [--held] [--json]` | adds an item; prints `qN`, and for an item added below grade person `(waits for the person: haetty orch show qN, then haetty orch approve qN --seen VERSION)`; with `--json` the whole item (§27.4.2). Repo default: the current folder's git top level, as `task new`; base default: the repository's current branch; `@qN` adds qN to `after`; brief default: empty, else the file's text is read at once and stored. A named `--host` is refused: `only local items in this stage`. `--held` is the worker's start mode, not a hold. An item added below grade person waits for `approve` | propose (`queue::check` refuses a propose add unless start = held and accept = review; the MCP adapter sets both) |
| `haetty orch list [--json]` | every item, one line each: id, status, `after`, `needs`, `(not approved)`, `(held by G)`, task, why, and last, after `·`, the title, which may come from outside; then the brake. No counts, leases or held-back reasons: `orch status` has the counts | observe |
| `haetty orch show qN [--json]` | one item in full, with its `version` and its stored brief text between `--- brief ---` lines, each line of it behind `\| ` | observe |
| `haetty orch edit qN [the add flags]` | only while pending or ready; `--after ''` and `--needs none` clear, `--run` undoes `--held`. An edit takes back the approval of an item added below grade person; the person's own edit of such an approved item writes `approve` with it, for the version the edit makes. Every edit adds 1 to the item's `version` | plan (own items) |
| `haetty orch cancel qN` | cancelled; a started worker goes on, the person closes it | propose (own unstarted items) |
| `haetty orch skip qN` | skipped (final): it will not run, or the queue stops waiting for its started worker, which goes on; dependents count it as done | plan (own items); person (any) |
| `haetty orch approve qN --seen V` | lets an item added below grade person start, as of version V, the one `show` printed; prints what was approved: the version, title, repo, base, the brief's path, its size and its stored text. Without `--seen`: exit 2. A V that is not the item's version (it was edited since): exit 1, `qN changed after version V: read it again with haetty orch show qN`, nothing written (waiting item 56) | person |
| `haetty orch accept qN` | done, from blocked, needs_review, no_report or stopped | plan (own `auto` items); person for `review` |
| `haetty orch requeue qN` | from stopped only: pending or ready again; `gave_up` instead once `attempts` reached `orch-max-attempts`. The only retry, and explicit | plan (own items) |
| `haetty orch pause [qN] [--reason T]` | without an item the brake (default reason `paused`; the reason `stop` is refused here): no new start, running workers go on. With an item a per-item hold of a pending or ready item; for a started item it refuses: `q3 is running: haetty does not interrupt a worker; open its tab` | propose (the brake); plan (own items) |
| `haetty orch resume [qN]` | releases the brake if the caller's grade is at least the brake's (a stop: the person only); with an item, its hold | propose (a brake set at propose); plan (a brake of grade ≤ plan, own items) |
| `haetty orch stop [--close]` | stop-all: a brake with the reason `stop` at the caller's grade; only the person lifts or replaces a stop, whoever set it. The runner exits at its next look (`stopped by orch stop`, exit 0). It prints the items whose start is under way (`starting: q1`; the runner's gate puts them back to ready) and the live workers. Nothing starts again until the person runs `orch resume` and a runner. `--close` also closes the worker session of every started, not-final item (Control `Close`, the same as closing its tab: the worktree, branch, task record and conversation stay, a restore resumes it) and prints what it closed; exit 1 if closing failed | plan; `--close` person (refused under `CLAUDECODE`: `orch stop --close is the person's`) |
| `haetty orch decisions [--json]` | only what the runner cannot move by itself (§27.4.3) | observe |
| `haetty orch status [--json]` | on or off, limits, counts by status, the brake, the runner's pid (`runs (pid unknown)` when its lock is held and the pid cannot be read) or none | observe |
| `haetty orch run [--once]` | the runner, in the foreground (§27.7); one per machine (an OS lock on `orch/runner/lock`, its pid in `orch/runner/lock.pid`); refused while off, also allowed under `CLAUDECODE` (the person, 2026-12-25: waiting item 55) | plan |
| `haetty orch wait qN\|any [--until WORDS] [--timeout S]` | a look each second, default 110 s. For one item: returns when it is in a listed word (at once if it already is), or, without `--until`, when its status changes. For `any`: when an item enters a listed word after the first look (one already there is no news), or, without `--until`, when an item changes or a new one appears. Prints `qN is WORD` or `qN: A -> B`; 124 at the limit | observe |
| `haetty orch log [--follow]` | the queue's own event log (§27.4.4) | observe |
| `haetty orch slot run NAME[:N] [--timeout S] -- CMD...` | gives back the leases of ended pids first (no runner needed), waits for free units, holds a lease (its own pid, the item from `HAETTY_ORCH_ITEM` if set), runs CMD, gives the lease back, exits with CMD's code. Inside a worker whose started item holds N of NAME through its own `needs`, CMD runs at once with no lease (§27.6.3). An unknown resource or more units than exist is refused at once; 124 at `--timeout` (default none) | plan |

The store is `<state>/orch/` (`queue.json`, `journal`, `lock`, `lock.pid`, `runner/lock`, `runner/lock.pid`,
`events.log`). Every read and write goes through `haetty_orch::cell::Cell`: lock, load and replay. A write refuses
while the journal's read stopped at a damaged line (until that line is repaired or removed), checks the whole batch
with `queue::check(actor)` and `apply` on a copy, then appends each operation and its `events.log` lines; compaction
when the journal passes 1000 lines. Every read prints the load notes on standard error. The help text is `haetty orch
--help`, in `help.rs` like the other commands.

Limits are config values only (§27.6). No command changes them, and programs never write the config.

### 27.4.2 `orch list --json` and `orch status --json`

Built in OQ1 (`orchcli::item_json`, `list_json`, `status_json`). `orch list --json` is an array of items in id order,
`orch show qN --json` and `orch add --json` one item. Each prints one line; wrapped here. The example is q1 of §27.10
at 10:00:41, as the person would have added it (paths shortened with `~`):

```json
[{"id":"q1","title":"git strip","status":"starting","approved":true,"version":1,"held":null,"after":[],"needs":[],
  "priority":0,"accept":"auto","start":"run","attempts":1,"task":"t12","branch":"task/t12-git-strip","why":"",
  "since_ms":1798160440000,"by":"person","grade":"person","repo":"~/projects/claude-code-config","base":"main",
  "brief":"~/briefs/git-strip.md","brief_text":"Strip the git screen to ...","host":"local","added_ms":1798160410000}]
```

- The keys always come in this order. `version` is 1 at add and one more for every edit; `held` is `null`, `"plan"`
  or `"person"`; `task` and `branch` are `null`
  until started; `why` is empty when unused; `base` is a branch or `@qN`; `grade` is the adder's grade.
- The list is a local CLI's output and holds titles and the brief text; events never do (§27.4.4).

`orch status --json` carries what the OQ0 proposal had put around the list:

```json
{"orch":"on","limits":{"active":3,"open":6,"per_hour":12,"max_attempts":3,"start_grace_s":120,
  "resources":{"heavy":2}},"counts":{"pending":2,"ready":1,"starting":3},"brake":null,"runner":48210,
  "runner_runs":true}
```

- `counts` names only the status words that occur, in `Status::ALL` order. `brake` is `null` or
  `{"grade","by","reason","stop","at_ms"}`. `runner` is the pid or `null`; `runner_runs` is true while a runner
  holds its lock, also when its pid cannot be read.
- Not built from the OQ0 proposal: an envelope with `format`, `host` and `at_ms`; the leases; `held_back` (the
  reasons `pick::next` gives). `orch list` without `--json` shows the brake; nothing shows the held-back reasons yet.

### 27.4.3 `orch decisions --json`

Only what the runner cannot move by itself (`decide::list`). Built in OQ1 as an array (`orchcli::decisions_json`).
Each entry: `item` (null for `paused` and `open_full`), `what` (a status word, `stuck_dep`, `cannot_start`,
`approve`, `paused` or `open_full`), `since_ms`, `action` (the item's id put in place of `qN`), `detail` (the item's
title, or the text named below). The title appears because this is the local CLI's output; it never goes into an
event.

```json
[{"item":"q2","what":"asks","since_ms":1798161900000,"action":"answer it in its tab","detail":"panel"},
 {"item":"q7","what":"approve","since_ms":1798161950000,
  "action":"approve it: haetty orch show q7, then haetty orch approve q7 --seen VERSION","detail":"tokens"}]
```

| `what` | `action` |
|---|---|
| `asks` | answer it in its tab |
| `held` | start it (click or Enter) |
| `no_turn_yet` | open its tab: a start-up question? |
| `blocked` | read BLOCKERS; send, accept or cancel |
| `needs_review` | review; accept or send |
| `no_report` | read its last turn; send, accept or cancel |
| `start_refused` | fix the cause, then requeue or cancel (`detail`: the refusal, not the title) |
| `lost` | restore its tab, or requeue or cancel |
| `gave_up` | cancel, skip, or raise orch-max-attempts and requeue (OQ1; `detail`: the `why`) |
| `stuck_dep` | edit its after list or cancel (`detail`: `after q3 (cancelled)`) |
| `cannot_start` | edit its needs or base, or cancel (`detail`: an unknown resource, a need above capacity, or a base item that ended without a branch) |
| `approve` | approve it: `haetty orch show qN, then haetty orch approve qN --seen VERSION` (OQ1; an item added below grade person; `VERSION` is a word to fill from `show`) |
| `paused` | resume (a brake the person or a tool over MCP (`mcp-NAME`) set, or any stop; `detail`: `by: reason`, the reason `stop` after `orch stop`) |
| `open_full` | act on a waiting item to free a slot (`detail`: `6 of 6 open slots wait for you; 2 ready`) |

Not listed: Running, Background, Starting, Ready items waiting for an active slot, a resource or the budget, items
held with `orch pause qN`, Done, Skipped, Cancelled. Order: by `since_ms`, then item id; entries without an item last.
Some entries are the orchestrator's to move within its grade (`requeue`, `cancel`, `skip`); `asks`, `held`,
`no_turn_yet` and `approve` are only ever the person's.

The list complements Fleet's "Waiting for you"; it does not replace it. Proposal (Q8): Fleet's line counts the same
list for orchestrated items.

### 27.4.4 Events

Kinds (`events::of`, one applied operation gives zero or more events):

| Kind | Fields |
|---|---|
| `orch_added`, `orch_edited` | `after` (a count), `needs` (`heavy:1`), `priority`, `start`, `accept`; `orch_added` also `grade` (the adder's), `orch_edited` also `version` (after the edit; waiting item 56) |
| `orch_status` | from, to (status words); for every item whose status changed, dependents included |
| `orch_start` | `token`, `host`, `attempt` |
| `orch_started` | `token`, `task` |
| `orch_start_refused` | `token` |
| `orch_paused` | `grade`, `stop` (`true` for the brake of `orch stop`; the reason text is never written) |
| `orch_resumed` | `grade` |
| `orch_requeued` | `max_attempts`, `attempts` (before the requeue) (OQ1) |
| `orch_held`, `orch_unheld` | `grade` (OQ1: `orch pause qN`, `orch resume qN`) |
| `orch_approved` | `version` (the version approved; waiting item 56) (OQ1) |
| `orch_cancelled`, `orch_accepted`, `orch_skipped` | – (`orch_skipped`: OQ1) |
| `orch_lease` | `lease`, `resource`, `units`; the item column is the lease's item |
| `orch_release` | `lease`; the item column is the lease's item |

Stricter than the daemon log, whose derived fields include file paths and titles (design/03:74-76): ids, words,
counts, numbers only. Never a title, a brief, a repository path, a base branch name or a reason a person wrote. The
OQ0 tests feed a spec full of distinctive strings and check that none appears in any field. `events::line` writes
`kind`, `item` (empty when none) and `k=v` fields, tab-separated, escaped like `events.log` (`\t`, `\n`, `\r`, `\\`).

Where they are written (Q7; OQ1 builds (a), reversible):
- **(a) `<state>/orch/events.log`** (recommended, built in OQ1): the same line format as the daemon's `events.log`
  (`LogFile::write`, log_file.rs:70-81), `seq\tms\tkind\titem\tk=v...`, its own `seq`, which continues across
  restarts (read from the file's last line), written by `Cell::write` under the store lock in the process that
  journals the operation. A torn last line is ended before the next lines. Read by `haetty orch log [--follow]`. No
  protocol change.
- **(b) The daemon's `events.log`** (a candidate only; it has one writer, the daemon). A `LogEvent`'s kind is a
  String, but no client message lets a client append an
  event: the `ClientMsg` list (wire.rs) has none. That needs a new message, so a protocol bump. And Observe readers
  see only events of observable sessions (`visible()`, daemon lib.rs:606-608); orch events have no session.

The designer's notes named a kind `orch_recovered`. `model.rs` has no recovery operation; recovery is ordinary
`Observed` operations, so it shows as `orch_status` lines. A summary line (`orch_recovered` with counts) was proposed
for OQ1's runner, outside `events::of`; it is not built (the runner writes only what `Cell::write` derives).

### 27.4.5 The MCP mapping (OQ5, `haetty mcp --orch NAME`)

| Tool | CLI equivalent | Grade |
|---|---|---|
| `orch_list` | `orch list --json` | observe |
| `orch_decisions` | `orch decisions --json` | observe |
| `orch_wait` | `orch wait` (bounded by MCP's `MAX_WAIT` = 600 s, mcp.rs:17) | observe |
| `orch_add` | `orch add`, with `start = held` and `accept = review` forced at grade propose | propose; plan only with the person's config `mcp-orch.NAME = plan` |
| `orch_pause` | `orch pause` | propose |

No tool for accept or resume at grade propose (the model would allow a propose resume of a propose brake; the
adapter offers no tool for it). No tool ever answers a question. `orch_add` is not read-only, so
`the_tools_only_read_and_their_schemas_parse` (mcp.rs:719-737, "task_new is the one named exception") needs a second
named exception. The tool names contain none of the forbidden verbs.

## 27.5 Authority grades

`model::Grade`: observe < propose < plan < person. `Actor::Runner` is the runner itself; only it may journal
`Starting`, `Started`, `StartRefused` and `Observed` (spec, queue.rs).

| Grade | Default for | May | May not |
|---|---|---|---|
| observe | plain `haetty mcp`, remote observers | read the queue, the decisions, the events | anything that writes |
| propose | `haetty mcp --orch NAME` (OQ5) | add items that start held, are reviewed and wait for `approve`; cancel its own unstarted items; pause; resume a brake set at grade propose | edit, requeue, accept, approve, resume a brake set at plan or person, leases |
| plan (an LLM) | a command line run by Claude Code: `CLAUDECODE=1` in its environment (its Bash tool sets it); named `llm`, or `llm-<HAETTY_SESSION_ID>` when that is set (built as `llm-`: `:` is not allowed in a name) | add items, which wait for the person's `approve`; edit, cancel, skip, requeue, pause and resume its own items; accept its own `auto` items; pause; `stop` without `--close`; resume a brake of grade ≤ plan; take and give leases; run the runner | approve; accept a `review` item; resume the person's brake (`stop` included); `stop --close` |
| person | any other command line (no `CLAUDECODE`), named `person` | everything a client may do; its items start by themselves, in order; approve; skip any item; `stop --close` | — |

Why an LLM's items wait: the approval starts by themselves only the items the person registered ("제가 등록한 작업에
한해", only for tasks I registered). `orch approve qN --seen V` (`Op::Approve`, the person only) sets the item's `approved` when V is still its
`version`;
`pick` holds a not-approved item back (`Why::NotApproved`) and `decide` lists it as `approve`. Why propose for MCP:
it matches D1's held start (CONNECT.md:167) and the rule that an MCP client is "at most `Observe`" towards the daemon
(design/02:281-285).

How the person acts at grade person (built in OQ1; Q6's command-line part): the command line runs at grade person
when its environment has no `CLAUDECODE` (Claude Code's child marker, which haetty already knows, haetty-core
lib.rs:138), else at grade plan. This is a cooperative mark: a program can unset it (below).

**Never, at any grade**: answer a permission question or a dialog; send `Origin::Human`; add permission flags; edit
Claude Code's settings or trust records; lift a held start; interrupt a worker; close a worker, except the person's
`orch stop --close` (the same as closing the tabs; the runner never closes one); push, tag, release, touch the stable
instance. design/06 §8.4 stays unchanged (06:205-207: the orchestrator "never answers permission prompts
or dialogs"). There is no "answer for the person" feature.

Grades are the same kind of separation as roles: "a cooperative separation between processes of the same user, not
a security boundary" (design/02:260-261). The real boundaries stay the socket permissions, SSH and tailnet admission.

`by` is the adder's name: `person`, or `llm` (`llm-<HAETTY_SESSION_ID>` when that is set; OQ1 uses `-` because
`queue::check_name` refuses `:`). Any non-empty `CLAUDECODE` counts as grade plan, not only `1`. §27.10 shows it as
`coord`.

## 27.6 Limits, resources and the brake

### 27.6.1 Limits

| Config key (OQ1) | Default (range) | Counts | Why |
|---|---|---|---|
| `orch` | `off` (`off`, `on`) | — | the approval: off by default; `on` lets `orch run` start items |
| `orch-active` | 3 (1 to 64) | Starting, Running | turns in flight at once |
| `orch-open` | 6 (1 to 256) | Starting, Running, Background, Waiting | worktrees on disk and the person's review backlog |
| `ssh-host.NAME.max-workers` | as today | Starting and Running items per host (`host_used`, else the spec's host); Background and Waiting workers on that host do not count | the existing per-host cap (config.rs:72, 895); not used in OQ1 (local items only, no host limits) |
| `orch-resource.NAME` | `heavy` = 2 (0 to 64) | the units items need and leases hold | the heavy-check rule (RULES #39) |
| `orch-per-hour` | 12 (1 to 1000) | starts in any 60-minute window | the quota guard |
| `orch-start-grace` | 120 s (10 to 3600) | — | when a silent new worker counts as `no_turn_yet` |
| `orch-max-attempts` | 3 (1 to 20) | an item's `attempts` | no endless re-run: a requeue or recovery past it gives `gave_up` |

The keys are in the person's config file, read with the existing config reader (like `mcp-task-start`; "file only",
not on the settings panel or the command line), never written by haetty (`config::limits_from_config`). Every `haetty
orch` command reads them, and the runner reads them again at every look and before each start.

The host cap counts differently from F3, which counts a host's running workers (16:183) and so also its
Background and Waiting ones. Whether `pick` should count open items per host instead is for OQ4 (§27.8).

**Limits gate starts only.** haetty never pauses, interrupts or closes a running worker to honour a limit. design/15:69
already says no outside tool may "Stop a runaway session".

### 27.6.2 Why Background frees the active slot

This is the person's example. A worker that started its commit check as a Claude Code background task and ended its
turn uses no turn. The next item starts. When the check ends, Claude Code wakes the worker, and `active` may exceed
its limit for a while. That is counted and shown, never interrupted. §27.10 at 10:36 shows `active 4 of 3`.

### 27.6.3 Resources and leases

- An item's `needs` are held while `holds_needs` (Starting, Running, Background, Waiting(asks)).
- A **lease** is held by a process: `haetty orch slot run heavy -- CMD` inside a worker waits for a free unit, journals
  `Take` (pid, the item from `HAETTY_ORCH_ITEM`), runs CMD, journals `Give` when CMD exits. A lease whose pid no longer
  runs is reclaimed (`slots::reclaim`).
- A refused take names the holders: `heavy: 2 of 2 in use (q5, pid 51790 (q6))` (`slots::holders`).
- Built in OQ1: the runner puts `HAETTY_ORCH_ITEM=qN` in each worker's environment. A `slot run` whose item has
  started and holds at least N units of that resource through its own `needs` runs CMD at once without a second
  unit (`orchcli::covered`), as `heavy.sh` runs a nested call at once when `HAETTY_HEAVY_SLOT` is set (heavy.sh:45).
  So an item with `needs heavy` that runs its check under `slot run heavy` no longer counts twice.
- Built in OQ1: `slot run` gives back the leases of ended pids itself, in the same write as its take, so a killed
  holder blocks nothing while no runner runs.

**How it composes with `tools/heavy.sh`.** For haetty's own development `heavy.sh` stays the truth: its flocks also
count the Windows PC's jobs and other sessions' (RULES #39: "at most two at a time, Linux and Windows together").
haetty's counter does not replace it. A worker's check holds a haetty lease *and* goes through `heavy.sh`, which may
still wait. Slots held outside haetty's view (another worktree's session, the Windows PC) are not modelled. In other
repositories the counter is the only one.

### 27.6.4 The quota guard and the brake

- haetty reads no credentials (design/01:27), so it cannot see the real quota. The per-hour budget bounds how many
  sessions it starts; the open limit bounds the review backlog. A start that never happened still counts in the
  budget (`starts_ms` keeps it).
- **The brake**: `orch pause` (CLI; MCP at grade propose; a GUI key in OQ6) stops every new start at once. Running
  workers go on. It is durable (in the store), so a restart keeps it. Anyone writing may brake; releasing needs a grade
  at least the brake's.
- **Per-item pause** (OQ1): `orch pause qN` holds one pending or ready item (`Op::Hold`, `Op::Unhold` by `orch resume
  qN`); `pick` holds it back (`Why::Held`). A started item is never paused.
- **Stop-all** (OQ1): `orch stop` sets the brake with the reason `stop` at the caller's grade, and the runner exits
  at its next look. Only the person lifts or replaces a stop, whoever set it, so a stop is always listed as `paused`.
  Nothing starts again until the person runs `orch resume` and a runner. A start already under way meets the stop at
  the runner's gate (§27.7.4) and goes back to ready.
- Stopping running workers stays the person's act: closing their tabs, or `orch stop --close` (the person only). A
  GUI action "close all orchestrated workers" stays later (Q9).

### 27.6.5 The choice of what starts next (`pick::next`)

- Candidates: Ready items, by `priority` descending, then `added_ms`, then id.
- With a brake: no start; every candidate is held back with `paused`.
- The walk keeps running counters (active, open, per host, per resource, starts this hour). A candidate that fits
  starts, its token being `next_token + k`. One that does not is held back with the **first** failing reason in this
  order, as `pick::Why::text` words them: `waits for the person's approval` and `held` (OQ1, before every limit),
  `hourly start budget spent`, `active slots full`, `open slots full`, `host H full`, `no resource R is configured`,
  `needs N R of a capacity of C`, `R full`, `base @qN has no branch yet`. The walk **continues**: a later, smaller
  item may start (backfill).
- `@qN` is resolved to q's branch when the item starts; a dependency without a branch holds it back
  (`base @qN has no branch yet`).
- Work conservation (tested on many generated states): after the starts, no remaining Ready item could start alone.

## 27.7 The runner and recovery

### 27.7.1 Where the runner runs

| | A. Inside the daemon | **B. `haetty orch run`, a client process (recommended)** | C. A daemon feature later |
|---|---|---|---|
| Lifetime | the daemon must stay up while the queue has work, against design/02:32 | the daemon lives because a session lives: the runner's own | as A, behind a flag |
| Worktrees | the daemon runs git, against decision 11 ("the daemon stays free of `git`", design/14:372) | the same code as `task new` (`tasks::create`, then a Control `create`) | as A |
| Protocol | a message for every command: a version bump | none for local work | as A |
| Visibility | starts with no window open, against design/14:511-514 and §16.4 | a session or tab the person sees in the sidebar; closing it stops all new starts | as A |

With B, "nothing starts in the background" becomes "nothing starts unless a runner the person can see runs". OQ1
builds B (`orchrun.rs`): `haetty orch run` runs in the foreground of the terminal or tab it was started in, usually
a tab of its own started by the person or the coordinating session, and says each start, refusal and taken-back
start on standard output.
Remote items use the existing `task new --host` path (§27.8).

### 27.7.2 How the runner wakes

**Built in OQ1: a 2 s poll** (`orchrun::tick`). The runner looks every 2 s, the same order as `wait worker`'s 1 s
poll (coord.rs:201). One look:
1. Reread the config. `orch` turned off ends the runner (exit 2).
2. Read the daemon's session list as an Observe client named `orch`, the way `haetty workers` reads it
   (`coord::sessions_if_running`), and the task records (`tasks::load_all`, through `load_tasks`, query.rs:300). So
   the workers need not be observable. With no daemon the runner says `waiting for the daemon` once, still exits on a
   stop, starts nothing and never starts a daemon.
3. In one locked write as the runner: first the operations an earlier look could not journal, if they still check
   and apply; then a stop ends the runner (exit 0); then `orchrun::plan`: the adoptions of §27.7.4,
   `reconcile::recover` when it is due, `step::step`.
4. Each `Starting` it wrote is performed outside the store lock, with the gate of §27.7.4, and `Started`,
   `StartRefused` or `Observed ready` is written in its own write. A write that fails keeps the operation for the
   next look, so a start never holds its slot for ever.

Recovery is due at the runner's first look, at the first look that reaches a daemon after one that did not, and when
every orchestrated session vanished since the last look while their task records remain (a daemon restart). Each
started, not-final item maps to `Worker::{NoRecord, Gone, Alive{word, turns}}` with `haetty workers`'s words (`held`
from `SessionState::Held`). An exited session that reported `verified`, `blocked` or `needs_review` keeps that word,
so a worker that reports and exits is done, not lost; any other exited session is `Gone`. After a `start_refused`
the freed slot waits for the next look; `step` is not called again in the same look. The poll departs from
design/01:25 (principle 4) while a runner the person started runs; the person allowed that on 2026-12-25 until the
event-driven wake below is built (waiting item 44, §27.15 Q2), the later improvement (a candidate, §27.13.3).

The event-driven wake (later). design/01:25 forbids polling loops and timers while idle. The runner would sleep until
one of:
1. A daemon event on its Observe follow (`ObserverClient::follow`): attention, turn and session events. Then it reads
   the worker words once (`ListSessions` over Control, `coord::rows`) and each session's turns (`SessionInfo.turns`,
   wire.rs:186), which `no_turn_yet` needs and `coord::Row` does not carry.
2. A poke from a CLI writer after it journaled an operation: one byte on a second local endpoint of the daemon's kind
   (`haetty_proto::paths::Endpoint`), no protocol messages. Unverified: that the daemon-side listener and connect
   code can serve a second `Endpoint` (the type itself is a path newtype, paths.rs:7).
3. The earliest deadline: a Starting item's start grace, the budget window. With nothing Starting and no budget limit
   reached it sets none, so an idle runner has no timer.

A fact the designer's notes missed: an Observe follow sees only events of observable sessions (daemon
lib.rs:606-608), and `observe-workers` is off by default (config.rs:166). So with B the runner's workers must start
observable, or the runner wakes on nothing. That also makes them readable by plain `haetty mcp`. Q2 asks for both.

Each wake runs one `step::step`: observe, reclaim leases, then `pick::next`. The runner journals and applies the
operations one by one and performs each start only after its `Starting` is durable.

### 27.7.3 The store

- `<state>/orch/queue.json` (a snapshot with `"format": 2`; format 1, before waiting item 56, is read with every
  `version` 1) and `<state>/orch/journal` (append-only, one operation per
  line with its `seq`, one `write_all` and `sync_data` per line), under a writer lock `<state>/orch/lock`: an OS
  lock (`File::try_lock`), freed at once when its holder dies and never broken while it lives, with the holder's pid
  and ms in `lock.pid` (OQ0's review replaced the first design, a lock broken by age like `dispatchstate.rs`).
- Load: the snapshot, then the journal operations with `seq` above the snapshot's, replayed by `queue::replay`.
- Compaction: the snapshot to `queue.json.tmp<pid>`, sync, rename, then truncate the journal. A crash between the two
  steps is harmless: replay skips operations with `seq` ≤ the snapshot's.
- Damage: a torn last line is dropped with a note; a damaged middle line stops the read, the journal is copied to
  `journal.bad`; a damaged snapshot moves to `queue.json.bad` and the queue starts empty with a note. OQ1
  (`cell.rs`): while a damaged middle line stops the read, every write is refused with the note ("nothing is written
  to the queue until that line is repaired or removed"), because the state misses the later lines and a write would
  hand out their ids and tokens again; reads go on and print the note.
- OQ1 (`cell.rs`): one runner per machine, an OS lock (`store::lock`) on `<state>/orch/runner/lock`, its pid in
  `runner/lock.pid`; a second runner refuses ("a runner runs (pid N)"); a crashed holder frees the OS lock at once.
  The writer lock `<state>/orch/lock` is the same kind of lock and refuses with "busy (pid N)". The pid is in a file
  of its own because Windows cannot read a file another handle holds under LockFileEx.
- `load_tasks` reads only `*.task` (query.rs:305), so nothing in `<state>/orch/` or beside the records disturbs the
  task list.

### 27.7.4 The two-step start and the link to the task record

1. Journal `Starting { id, token }` and sync.
2. Make the task record and worktree (`tasks::create`), then create the worker session, with the parts of `haetty
   task new` (`orchrun::start`): the repo, the base (`@qN` resolved), the brief text stored at add or edit (the file
   is not read again), the title `qN: <title>`, no sender (`by` empty) and no coordinator, `HAETTY_ORCH_ITEM=qN` in
   the worker's environment, detached, never held unless `start = held` (then `CreateHeld`, and only the person's
   click starts it).
3. Journal `Started { task, branch }`, or `StartRefused { why }`, before the next step: an observation applied first
   would move the item out of Starting and `Started` would be refused ("is X, not starting", `queue.rs` validate),
   leaving dependents' `@qN` unknown.

Recovery finds the item's record through a link. The link must be on disk **before** the session is
created, or a crash between the session and step 3 would start a second worker. The designer proposed a key
`orch=qN:token` in `tasks/tN.task`; `parse_task` ignores unknown keys (query.rs:267-293). But the writer drops them:
`tasks::save` rewrites a record from `Task` (tasks.rs:101, `format_task` at query.rs:241), and `coord::make` calls it
when the caller has a parent session (coord.rs:363-366), which a runner in a tab has. So Q10 offers (a) a side file
`tasks/tN.orch` holding `qN token`, written after `tasks::create` and before the session (recommended: no wire type
changes), or (b) an `orch` field in `Task`, which is a wire type (`Answer::Tasks`, query.rs:54): a protocol bump.

**The link chosen for OQ1** (reversible; Q10): the task's title. The runner names every task `qN: <title>`, which
also shows the item in the sidebar and as the tab's goal. An item's task is `item.task` once `Started` is journaled;
for a Starting item without `Started` (a crash), the task record whose title starts with `qN: ` and whose
`created_ms` (query.rs:194) is at least the `Starting` time minus 5 s. `tasks::create` writes the record before the
session exists, so the link is on disk first; no side file and no wire type change. The rows below read "the link" as
that record.

| A crash after | On disk | Recovery reads | Outcome |
|---|---|---|---|
| `Starting` journaled | no record | no linked record | Ready again (`gave_up` at `orch-max-attempts`); `attempts` kept; it starts again (§27.10 at 10:47) |
| inside `tasks::create`, its lock held (OQ1) | `tasks/.lock` naming a dead pid; maybe a leftover branch or folder of the next id | no linked record | the next runner takes the dead holder's lock at once, skips the leftover id (`tasks::free_id`) and starts the item again |
| the record and worktree, before the session | a linked record, no session | gone | Lost (OQ1 journals `Started` from the record first, then `reconcile::recover` maps the gone worker to Lost) |
| the session, before `Started` | a linked record and a session | alive (if the daemon lives) | the runner journals `Started` from the record, then the normal rules |
| `Started` | all of it | alive or gone | the normal rules, or Lost |

The session row needs a step before `reconcile::recover`: the item has no `task` or `branch` yet, so the runner
journals `Started` from the linked record first (built: `orchrun::adoptions`, at every look, for a record no other
item owns). Without it a dependency's `@qN` base stays unknown. During normal running (`reconcile::observe`, not
`recover`) a Starting item without a task and a gone worker stays Starting, because its start may still be in flight.

**The gate (OQ1).** A start takes seconds (`tasks::create` waits up to 15 s for the tasks lock and runs `git worktree
add`), and a stop, pause, cancel or skip may come meanwhile. So the runner rereads the config and the queue twice:
before it makes the task, and after the task is made but before it makes the worker (`orchrun::gate`, `halt_of`). It
goes on only while `orch` is on and the item is still Starting with its token and no brake is set. A stop, a pause,
`orch` turned off or an unreadable queue gives `Observed ready` and takes back a task already made
(`tasks::remove_with_branch`); its attempt still counts. A cancel or a skip gives `StartRefused` with `cancelled
before its start` or `skipped before its start`. A worker made after the second gate is the only one a stop or cancel
can still meet; it goes on and `orch stop` lists it.

A worker the daemon refuses undoes the task and gives `StartRefused`. A create the daemon did not confirm in time
(10 s) keeps the task and journals `Started` (`session not confirmed`), so the next look decides between alive and
`lost` instead of leaving a worker nobody tracks.

### 27.7.5 No automatic retry

- `requeue` is the only retry. It is explicit and allowed only from Stopped: a live worker is never started twice.
- A Lost worker is never started again by itself: it may have done half the work, and a restored tab resumes its
  conversation (design/06:126-128). The person or the plan requeues or cancels it.
- No endless re-run (OQ1): `orch-max-attempts` (default 3). A requeue, or a recovery that would make an item Ready
  again, while its `attempts` reached it gives Stopped(gave_up) instead (`Stop::GaveUp`). A refused start is never
  retried by itself.
- A running item is never moved: that part of design/16 §16.4 is kept.

### 27.7.6 Determinism

`pick::next` is a pure function: the same state gives the same starts in the same order, whatever the order of the
items in memory (tested by shuffling). This keeps §16.4's rule "the same input gives the same answer" (16:182).

## 27.8 Several devices

- Each machine's queue is its own, in the state folder of the machine whose runner runs it.
- An item may target a host (`--host pauli`). The runner starts it with the existing `task new --host` path: "the
  worktree, the record, the briefing and the session are all the remote's" (design/14:209-210). It observes it like
  `wait worker --host`, "never reporting a state it did not read" (14:243); an unreachable host keeps the last status
  with `as of`.
- Per-host caps come from `ssh-host.NAME.max-workers`. Resources are per machine: pauli's `heavy` is pauli's.
- Reading a remote worker means an ssh per read. That runs while no window looks, against design/14:793-794 and
  design/20:183. OQ4 needs its own approval for this; it is not in OQ1 to OQ3.
- No second runner for one queue across devices. A Windows window that views kramers over the tailnet (design/20)
  reads kramers' queue as an observer. Writing from a remote window is a grade question that depends on TV2's View role
  (built on `haetty/tv2`, protocol 33; item 35 answered as recommended; not on main yet).
- Not proposed: moving items between machines' queues, a cluster-wide queue.

## 27.9 Links to other designs

| Design | What holds | What changes |
|---|---|---|
| design/16 §16.4 | the host choice (F3) and its rank; "a running task is never moved"; "no retry" for `task new` | the queue is a separate layer (§27.11). F3's fixed rank (16:182-186) is the model for `pick::next`. Side finding: the CONNECT.md draft at 16:209 uses `--until done,needs_answer`, which `coord.rs` rejects (no such words) |
| design/06 §8 | one task → one worker (an item becomes one task with one worker); no automatic decomposition or merging; §8.4 unchanged | nothing in substance; a pointer to design/27 |
| design/25 | the Workflow view keeps "no fourth source" (25:644); its steps come only from TaskCreate/TaskUpdate, TodoWrite and Workflow phases. A started item is a haetty task, so its tab's goal line already shows the title through `GoalSource::Task` (`workflow.rs:39` on `haetty/layout`; design/21:323); design/21:582 keeps haetty Tasks out of the Workflow view (haetty Tasks: "never (they are the Workers section)") | proposal: item states in the Workers section and Fleet; later a panel `Kind::Queue` (Q11) reusing `workflow::tree` for the dependency tree. Its states would need more than `workflow::Status` (needs the person, waits for a slot) |
| design/25 §25.2 | "Events never change the layout" (25:91) | a start never opens a tab: workers start detached, as `task new` does (design/06:221-223) |
| design/20 | tailnet windows read other machines' sessions | they read remote queues as observers; writing waits for TV2's View role |
| design/14 | remote tasks are made by the remote's own CLI (14:206-211); "Who may start a job" (14:547-549) | the runner widens who starts workers: Q3, answered (only the person's items and items the person approved); design/14 is not changed yet |
| design/02 | the crate name is reserved: "The orchestrator (`haetty-orch`) is milestone 4." (02:93) | the crate table has its row (added in OQ0, 02:89) |

## 27.10 The walk-through: one session waits for its commit check while the next feature starts

### 27.10.1 The setup

- Machine kramers, 2026-12-25, times in KST. `at_ms` 1798160400000 is 10:00:00.
- Limits as default: active 3, open 6, heavy 2, 12 starts an hour, start grace 120 s.
- The repository `~/projects/claude-code-config`, base `main`. Worktrees go to `~/projects/claude-code-config-tasks/`.
  The next free task id is t12.
- The coordinating LLM session `coord` runs in a haetty tab, at grade plan. Its plan has six features. q6 "tokens" is
  added so that something is ready at the moment the point of the example comes.
- Written before the approval. Under it, the config has `orch = on`, and `coord`'s items wait for the person's
  `haetty orch approve qN`: read the walk-through as if the person approved q1 to q6 before `coord`'s `orch resume`
  at 10:00:40. Tasks are titled `qN: <title>` (§27.7.4). As built in OQ1, `add --json` prints the whole item
  (§27.4.2), not the short line of §27.10.2, and `coord`'s name is `llm` or `llm-SESSION`.
- Assumed: Claude Code shows no trust dialog for the new worktrees. Unverified whether trusting the parent folder
  covers them. If not, each new worker sits silent and becomes `no_turn_yet` after 120 s, frees its active slot and
  appears in the decisions list until the person answers in its tab.

### 27.10.2 The commands

The person starts the runner in a new tab at 09:58:00:

```
haetty orch run
```

`coord` writes the plan behind its own brake, so nothing starts while the dependencies are half written:

```
haetty orch pause --reason "writing the plan"
haetty orch add --title "git strip" --brief briefs/git-strip.md --repo ~/projects/claude-code-config --base main --json
haetty orch add --title "panel" --brief briefs/panel.md --repo ~/projects/claude-code-config --base main --json
haetty orch add --title "panel keys" --brief briefs/panel-keys.md --repo ~/projects/claude-code-config --after q2 --base @q2 --json
haetty orch add --title "docs" --brief briefs/docs.md --repo ~/projects/claude-code-config --base main --json
haetty orch add --title "soak" --brief briefs/soak.md --repo ~/projects/claude-code-config --after q1 --base @q1 --needs heavy --json
haetty orch add --title "tokens" --brief briefs/tokens.md --repo ~/projects/claude-code-config --base main --json
haetty orch resume
```

Each `add --json` prints one line, for example `{"id":"q3","status":"pending"}`. Then `coord` waits in a loop and
reads the state each time it returns. A timeout of 540 s stays under the Bash tool's 10-minute limit: `coord` passes a
Bash timeout above it, or runs the wait as a background task. `orch wait` returns only for an item that enters a
listed word after the call starts (§27.4.1), so q1's `done` does not make the loop spin:

```
haetty orch wait any --until done,asks,blocked,needs_review,no_report,lost,start_refused --timeout 540
haetty orch decisions --json
haetty orch list --json
```

Inside the q1 and q6 workers, Claude Code runs the commit check as a background Bash task:

```
haetty orch slot run heavy -- tools/stage/c.sh /tmp/q1-msg.txt
```

### 27.10.3 Minute by minute

Columns: the item statuses q1 to q6; `act` = active of 3, `open` = open of 6, `heavy` = units in use of 2, `h` =
starts in the last hour of 12.

| Time | What happens | q1 | q2 | q3 | q4 | q5 | q6 | act | open | heavy | h | held_back | decisions |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 09:58:00 | the person: `haetty orch run`; the store is empty | | | | | | | 0 | 0 | 0 | 0 | | |
| 10:00:00 | `coord`: `orch pause` (grade plan) | | | | | | | 0 | 0 | 0 | 0 | | |
| 10:00:05–30 | six `orch add`; the runner wakes on each poke and starts nothing | ready | ready | pending | ready | pending | ready | 0 | 0 | 0 | 0 | q1, q2, q4, q6: `paused` | none (a plan's brake is not the person's) |
| 10:00:40 | `coord`: `orch resume`. Starts q1 (token 1), q2 (2), q4 (3): tasks t12, t13, t14 | starting | starting | pending | starting | pending | ready | 3 | 3 | 0 | 3 | q6: `active slots full` | none |
| 10:00:50 | the three workers submit their prompts | running | running | pending | running | pending | ready | 3 | 3 | 0 | 3 | q6: `active slots full` | none |
| 10:22:00 | q1 commits, runs its check under `slot run` in the background (lease 1, pid 51234) and ends its turn. **q6 starts** (token 4, t15) | background | running | pending | running | pending | starting | 3 | 4 | 1 | 4 | none | none |
| 10:22:10 | q6's prompt submitted | background | running | pending | running | pending | running | 3 | 4 | 1 | 4 | none | none |
| 10:25:00 | q2 asks a permission question. Nothing is Ready, nothing starts | background | asks | pending | running | pending | running | 2 | 4 | 1 | 4 | none | q2 `asks` |
| 10:27:00 | the person answers in q2's tab (haetty never does) | background | running | pending | running | pending | running | 3 | 4 | 1 | 4 | none | none |
| 10:28:00 | q6 commits, its check runs under `slot run` (lease 2, pid 51790); turn ends | background | running | pending | running | pending | background | 2 | 4 | 2 | 4 | none | none |
| 10:31:00 | q1's check ends: lease 1 given back. Claude Code wakes q1 | running | running | pending | running | pending | background | 3 | 4 | 1 | 4 | none | none |
| 10:34:00 | q1 reports `STATUS: verified` with EVIDENCE: done. q5 becomes ready, needs heavy 1 (1 of 2 free): **starts** (token 5, base `task/t12-git-strip`, t16) | done | running | pending | running | starting | background | 3 | 4 | 2 | 5 | none | none |
| 10:34:10 | q5's prompt submitted | done | running | pending | running | running | background | 3 | 4 | 2 | 5 | none | none |
| 10:36:00 | q6's check ends: lease 2 given back. Claude Code wakes q6. **active 4 of 3**: counted, nothing interrupted, nothing starts | done | running | pending | running | running | running | 4 | 4 | 1 | 5 | none | none |
| 10:40:00 | q4 verified: done | done | running | pending | done | running | running | 3 | 3 | 1 | 5 | none | none |
| 10:44:00 | q2 verified: done. q3 ready; base `@q2` resolves to `task/t13-panel`; the runner journals `Starting` (token 6, seq 37) | done | done | starting | done | running | running | 3 | 3 | 1 | 6 | none | none |
| 10:44:01 | **the daemon ends** before `tasks::create` ran for q3. Every session ends with it (design/02:65), the runner's and `coord`'s too | — | — | — | — | — | — | | | | | | |
| 10:46:00 | the person opens haetty: a new daemon; the tab sets reopen the tabs, `coord` resumes its conversation; the `orch` tab is a new shell | | | | | | | | | | | | |
| 10:47:00 | the person: `haetty orch run`. Recovery (§27.10.5). Then q3 starts again (token 7, attempt 2, t17) | done | done | starting | done | lost | lost | 1 | 1 | 0 | 7 | none | q5 `lost`, q6 `lost` |
| 10:47:10 | q3's prompt submitted | done | done | running | done | lost | lost | 1 | 1 | 0 | 7 | none | q5 `lost`, q6 `lost` |
| 10:50:00 | the person reopens q6's conversation: alive, no turn yet in the new session | done | done | running | done | lost | no_turn_yet | 1 | 2 | 0 | 7 | none | q5 `lost`, q6 `no_turn_yet` |
| 10:51:00 | the person types "carry on" in q6's tab | done | done | running | done | lost | running | 2 | 2 | 0 | 7 | none | q5 `lost` |
| 10:51:30 | the person types "carry on" in `coord`'s tab (a resumed conversation waits for input; the restart prompt is the person's); `coord` restarts its wait loop | done | done | running | done | lost | running | 2 | 2 | 0 | 7 | none | q5 `lost` |
| 10:52:00 | `coord` reads the decisions and runs `haetty orch requeue q5`. q5 starts (token 8, attempt 2, t18, base `task/t12-git-strip`) | done | done | running | done | starting | running | 3 | 3 | 1 | 8 | none | none |
| 10:52:10 | q5's prompt submitted | done | done | running | done | running | running | 3 | 3 | 1 | 8 | none | none |
| 11:05:00 | q6 verified: done | done | done | running | done | running | done | 2 | 2 | 1 | 5 | none | none |
| 11:20:00 | q3 verified: done | done | done | done | done | running | done | 1 | 1 | 1 | 5 | none | none |
| 11:30:00 | q5 reports `STATUS: blocked` (the soak found a fault) | done | done | done | done | blocked | done | 0 | 1 | 0 | 4 | none | q5 `blocked` |

Notes on the table:
- At 10:22 the point of the example: q1 waits for its check without a turn, so its active slot goes to q6. Without
  q6, nothing would start: q3 waits for q2 and q5 for q1, and Pending items are not candidates.
- At 10:25 a question frees an active slot too. Nothing was Ready, so nothing started.
- At 10:34, had both leases still been held, q5 would have been held back with `heavy full` and started when one was
  given back.
- At 10:36 the limit is exceeded by a wake-up, as §27.6.2 allows. `orch status` prints `active 4 of 3`.
- The `h` column counts starts in the 60 minutes before each row; the token-6 start that never happened still counts.
- The worktree of t16 stays after the requeue: cleanup is the person's (design/06:135-139).

### 27.10.4 Snapshots

`orch list --json` at 10:22:01, cut to the members that changed since 10:00:41 (§27.4.2):

```json
{
  "format": 1, "host": "kramers", "at_ms": 1798161721000, "brake": null,
  "counts": { "active": 3, "open": 4, "starts_last_hour": 4, "resources": { "heavy": 1 } },
  "items": [
    { "id": "q1", "status": "background", "since_ms": 1798161720000, "task": "t12", "branch": "task/t12-git-strip" },
    { "id": "q2", "status": "running", "since_ms": 1798160450000, "task": "t13", "branch": "task/t13-panel" },
    { "id": "q3", "status": "pending", "after": ["q2"], "base": "@q2" },
    { "id": "q4", "status": "running", "since_ms": 1798160450000, "task": "t14", "branch": "task/t14-docs" },
    { "id": "q5", "status": "pending", "after": ["q1"], "base": "@q1", "needs": [{ "resource": "heavy", "units": 1 }] },
    { "id": "q6", "status": "starting", "since_ms": 1798161720000, "attempts": 1, "task": "t15", "branch": "task/t15-tokens" }
  ],
  "held_back": [],
  "leases": [ { "lease": 1, "resource": "heavy", "units": 1, "item": "q1", "pid": 51234, "since_ms": 1798161720000 } ]
}
```

`orch decisions --json` at 10:25:01 is the example of §27.4.3: one entry, q2 `asks`, "answer it in its tab".

`orch decisions --json` at 10:47:01, after recovery:

```json
{
  "format": 1, "host": "kramers", "at_ms": 1798163221000,
  "decisions": [
    { "item": "q5", "what": "lost", "since_ms": 1798163220000,
      "action": "restore its tab, or requeue or cancel", "detail": "soak" },
    { "item": "q6", "what": "lost", "since_ms": 1798163220000,
      "action": "restore its tab, or requeue or cancel", "detail": "tokens" }
  ]
}
```

At the end, 11:30:01:

```json
{
  "format": 1, "host": "kramers", "at_ms": 1798165801000,
  "decisions": [
    { "item": "q5", "what": "blocked", "since_ms": 1798165800000,
      "action": "read BLOCKERS; send, accept or cancel", "detail": "soak" }
  ]
}
```

The final `orch list --json` items: q1 to q4 and q6 `done`; q5 `blocked`, `attempts` 2, task t18. q3 has `attempts`
2 and task t17.

### 27.10.5 The daemon restart and its recovery

At 10:44:00 the journal's last line is seq 37, `Starting` for q3 with token 6, synced before anything else. At
10:44:01 the daemon ends. The runner's PTY closes and the runner ends with it (design/02:65-68). So do the workers of
q5 and q6 and the finished sessions of q1, q2 and q4. No worktree or record for q3 exists.

At 10:47:00 the new runner:
1. Takes the OS lock on `orch/runner/lock`, which pid 48210 freed when it ended (`runner/lock.pid` still names it
   until the new runner writes its own).
2. Loads `queue.json` and the journal; the last line is whole, so there is no note.
3. Reads the task records and the new daemon's sessions, and runs `reconcile::recover`:

| Item | Before | Read | After | Why |
|---|---|---|---|---|
| q3 | starting, token 6 | no record titled `q3: ` since that `Starting` | ready, `attempts` 1 | the start never happened |
| q5 | running, t16 | the record, no live session | lost | the worker may have done half the work |
| q6 | running, t15 | the record, no live session | lost | the same |
| q1, q2, q4 | done | — | done | final items never change |
| leases | none | — | none | both were given back before the restart |

4. Runs `pick::next`: q3 is the only Ready item, active 0 of 3, so it starts with token 7, attempt 2. The base
   `@q2` resolves again to `task/t13-panel`; the new task is t17 (`task/t17-panel-keys`).

No worker was started twice: q3 had none, and q5 and q6 wait for a decision. At 10:50 the person reopens q6's
conversation (how a detached worker's conversation is best reopened after a restart, the session browser or a tab in
its worktree, is not checked). The runner finds the new session as t15's worker because `coord::task_session`
matches sessions through `Task::owns` (coord.rs:11-15, query.rs:209-215): by the task's worktree folder when the
record holds no session id, as `task new` leaves it, else by that id (design/06:133-134: "the worker tab is the tab
whose folder is the task's worktree"). It reads it alive with no turn yet in the new session, so q6 goes from `lost`
to `no_turn_yet`, then to `running` when the person types. q5 is requeued by `coord`, which added it and is at grade
plan. Its old worktree t16 stays.

### 27.10.6 The event lines

`events::line` output, tab-separated, as `events.rs` writes them: the operation's own event first, then one
`orch_status` per changed item, the operation's item first. Seq and ms are added when written (§27.4.4). Fields are
derived only: no title, brief, path, branch or reason appears.

```
orch_paused		grade=plan
orch_added	q1	after=0	needs=	priority=0	start=run	accept=auto	grade=plan
orch_added	q2	after=0	needs=	priority=0	start=run	accept=auto	grade=plan
orch_added	q3	after=1	needs=	priority=0	start=run	accept=auto	grade=plan
orch_added	q4	after=0	needs=	priority=0	start=run	accept=auto	grade=plan
orch_added	q5	after=1	needs=heavy:1	priority=0	start=run	accept=auto	grade=plan
orch_added	q6	after=0	needs=	priority=0	start=run	accept=auto	grade=plan
orch_resumed		grade=plan
orch_start	q1	token=1	host=local	attempt=1
orch_status	q1	from=ready	to=starting
orch_start	q2	token=2	host=local	attempt=1
orch_status	q2	from=ready	to=starting
orch_start	q4	token=3	host=local	attempt=1
orch_status	q4	from=ready	to=starting
orch_started	q1	token=1	task=t12
orch_started	q2	token=2	task=t13
orch_started	q4	token=3	task=t14
orch_status	q1	from=starting	to=running
orch_status	q2	from=starting	to=running
orch_status	q4	from=starting	to=running
orch_lease	q1	lease=1	resource=heavy	units=1
orch_status	q1	from=running	to=background
orch_start	q6	token=4	host=local	attempt=1
orch_status	q6	from=ready	to=starting
orch_started	q6	token=4	task=t15
orch_status	q6	from=starting	to=running
orch_status	q2	from=running	to=asks
orch_status	q2	from=asks	to=running
orch_lease	q6	lease=2	resource=heavy	units=1
orch_status	q6	from=running	to=background
orch_release	q1	lease=1
orch_status	q1	from=background	to=running
orch_status	q1	from=running	to=done
orch_status	q5	from=pending	to=ready
orch_start	q5	token=5	host=local	attempt=1
orch_status	q5	from=ready	to=starting
orch_started	q5	token=5	task=t16
orch_status	q5	from=starting	to=running
orch_release	q6	lease=2
orch_status	q6	from=background	to=running
orch_status	q4	from=running	to=done
orch_status	q2	from=running	to=done
orch_status	q3	from=pending	to=ready
orch_start	q3	token=6	host=local	attempt=1
orch_status	q3	from=ready	to=starting
orch_status	q3	from=starting	to=ready
orch_status	q5	from=running	to=lost
orch_status	q6	from=running	to=lost
orch_start	q3	token=7	host=local	attempt=2
orch_status	q3	from=ready	to=starting
orch_started	q3	token=7	task=t17
orch_status	q3	from=starting	to=running
orch_status	q6	from=lost	to=no_turn_yet
orch_status	q6	from=no_turn_yet	to=running
orch_requeued	q5
orch_status	q5	from=lost	to=ready
orch_start	q5	token=8	host=local	attempt=2
orch_status	q5	from=ready	to=starting
orch_started	q5	token=8	task=t18
orch_status	q5	from=starting	to=running
orch_status	q6	from=running	to=done
orch_status	q3	from=running	to=done
orch_status	q5	from=running	to=blocked
```

## 27.11 What changed in existing text (approved 2026-12-25)

Changed together in the approval's commit, because they say the same rule. Line numbers are those before the change.

| Where | Before (quoted) | Now |
|---|---|---|
| design/16:165 | "## 16.4 F3: choosing the machine to send to (not a scheduler)" | "## 16.4 F3: choosing the machine to send to (the queue is design/27)" |
| design/16:192-195 | "no queue: with no fitting host the command is refused with the reasons;", "no retry;", "a failed task is not moved to another host, and a running task is never moved;", "nothing starts in the background." | "`task new` has no queue: ...", "no retry: a host choice that fails is not tried again;", the moved line kept; "nothing starts in the background" replaced by a paragraph "The queue is a separate layer": `haetty orch`, branch `haetty/orch` only, off by default (`orch = on`); only the person's items start by themselves, in order; an LLM's items wait for `orch approve`; no automatic retry (`orch requeue` explicit, bounded by `orch-max-attempts`); nothing starts unless a runner the person can see runs |
| design/16:197 | "Spreading several tasks is the coordinating session's job" | adds "or puts items on the queue (design/27)" |
| RULES.md:242 (#168) | "no queue, no retry, a task is never moved, nothing runs in the background" | "`task new --host` has no queue and no retry, and a task is never moved; the queue of design/27 (`haetty orch`, branch `haetty/orch` only, off by default) starts by itself only items the person registered or approved, only while a runner the person can see runs, never retries by itself and never moves a running task"; the date list gains 2026-12-25 |
| CONNECT.md:36 | "no queue, no retry, never moved" | "no queue here (see `haetty orch`, off by default), no retry, never moved" |
| CONNECT.md:63 | "Nothing is queued or retried, a task is never moved, nothing starts later." | "`task new` queues and retries nothing, never moves a task and starts nothing later; a queue is `haetty orch` (design/27, off by default: config `orch = on`), which starts work only while `haetty orch run` runs." |

Not changed in that commit:
- help.rs:154 ("no queue, no retry, nothing moves later"): code; it changed with OQ1's code to "no queue here (the
  queue is `haetty orch`), no retry, nothing moves later".
- design/06:101-102 ("Scope: one task → one worker; no automatic decomposition, no automatic merging"): stays true;
  an item becomes one task with one worker. Its pointer to design/27 was planned for OQ1 and is not added yet; it
  goes with the merge.
- design/14:547-549 ("Who may start a job"): Q3's follow-up, not in the approval's list.

Changed after that commit: design/16:198, "items an LLM adds wait for the person's `haetty orch approve qN`", now
names `haetty orch approve qN --seen V` (V from `haetty orch show qN`), with waiting item 56; the rule is the same.

The existing tests of #168 keep passing: the host choice itself does not change.

## 27.12 Stages

| Stage | What | Needs |
|---|---|---|
| **OQ0** (this branch) | this document; `crates/haetty-orch` pure modules and tests; the simulation. No app, no daemon, no protocol | done when the tests and clippy pass |
| **OQ1** (the former OQ1 and OQ2; built on `haetty/orch`, on main from 2026-12-28) | the commands of §27.4.1 over the store and the runner `haetty orch run` (option B, the 2 s poll of §27.7.2), local only; the new model parts (approve, the per-item hold, skip, `stop`, `gave_up`, the stored brief text); the title link and the gate (§27.7.4); `orch slot run`; `orch log`; config `orch` off by default; unit tests and an end-to-end test with a fake agent (§27.13.2) | Q1 and Q3, answered 2026-12-25; branch `haetty/orch` only, no merge into main |
| OQ2 | merged into OQ1 | — |
| OQ3 | events and who reads them; Fleet's "Waiting for you" from the decisions list | Q7, Q8 |
| OQ4 | remote hosts (`--host`), per-host caps; tailnet observers | its own approval of remote reads (§27.8) |
| OQ5 | the MCP adapter (`--orch NAME`) with grades; the skill text (decision 30) | Q6 |
| OQ6 (optional) | GUI: item state words in Workers, a brake key, later a panel `Kind::Queue` | Q9, Q11; a DESIGN §2 change |

Tests never start the real `claude` (RULES #26). OQ1's end-to-end test is `crates/haetty-gui/tests/orch_queue.rs`
(as `crates/haetty-gui/tests/orchestrator.rs` and `crates/haetty-gui/tests/mcp.rs`: an isolated home, a dev
daemon, the built `haetty`), with `worker-command` set to a fake agent script that drives itself through haetty's
hooks. Unix only, because the fake is a `sh` script; Windows still builds (clippy for `x86_64-pc-windows-gnu`). Its Windows line (PW) is in
`docs/HANDOFF.md` (waiting item 57: room made by moving a finished stage's lines into its record).

## 27.13 What is built

### 27.13.1 OQ0

`crates/haetty-orch`, depending only on `haetty-json`. Pure: no clock (time is an argument), no randomness, no
threads, no network, no daemon, no protocol types. Only `store.rs` and the tests touch files, and the tests write only
under `haetty_testkit::run_dir`.

| Module | What |
|---|---|
| `model.rs` | the fixed contract: ids, grades, specs, statuses and what they hold, limits, operations, worker words |
| `queue.rs` | `check` (authority and validity), `apply`, `replay`; refuses a cycle with its path (`q3 -> q5 -> q3`) |
| `slots.rs` | `fits`, `take`, `give`, `reclaim`, `holders` |
| `pick.rs` | `next`: the deterministic choice with backfill and held-back reasons |
| `reconcile.rs` | `status_for`, `observe`, `recover` |
| `decide.rs` | `list`: only what the runner cannot move by itself |
| `events.rs` | `of`, `line`: derived fields only |
| `store.rs` | snapshot, journal, compaction, damage handling, the lock |
| `step.rs` | one runner step: observe, reclaim, pick |
| `tests/sim.rs` | the crash and walk-through simulations, written under `haetty_testkit::run_dir` |

What the tests show:
- Every authority and validity rule, the cycle path message, and that replaying a journal gives the same state.
- Work conservation and determinism (§27.6.5) over generated states.
- After any crash point, at most one live worker per item, and `lost` never becomes a start without `requeue`.
- Every decision listed is one the runner cannot change by itself, and nothing else is listed.
- No free text in any event field.
- The store's round trips, a torn last line, a damaged middle line, a damaged snapshot, a crash between compaction
  steps, two writers serialised by the lock, a stale lock broken.
- A shortened simulation of §27.10 (`tests/sim.rs`,
  `a_worker_waiting_for_its_commit_check_lets_the_next_ready_feature_start_in_the_same_step`), in ticks: q1's
  background check frees its active slot and q6 starts in the same step; q2's question frees one; q5 starts when q1 is
  done; a crash before q3's worker exists makes q3 ready and it starts once; no event shows a title, brief, path or
  branch. It differs from §27.10 (q6 needs `heavy:1` instead of a `slot run` lease, q5 has no `@q1` base, no brake, no
  lost workers, everything ends done) and checks ticks 0, 2, 3, 5 and 7, not each row.

Usage and contracts go to `docs/code/haetty-orch.md`, written with the code.

**Choices made** (reversible; recorded here):
- A crate of its own, not a module of `haetty-cc`: `haetty_cc::orch` already exists (the §8.4 send function), and
  `haetty-cc` pulls proto, core, pty and vt into every build. The name is the one design/02:93 reserved.
- The commit that adds the crate is made with a plain `git commit` with the hooks on (layer 1 by the hook, the crate's
  tests run by hand first), not with `tools/stage/c.sh`. `c.sh` runs the whole workspace suite when `Cargo.toml`
  changes (c.sh:27), against RULES #27's "the tests of what it changes". This departs from RULES #113; the person kept it
  on 2026-12-25 (Q12, waiting item 54), and RULES #113 names the exception.

### 27.13.2 OQ1

Built on branch `haetty/orch` on 2026-12-25, not merged into main. The record: `docs/history/2026-12-25-orch.md`,
"OQ1: the queue that runs". Usage: `docs/code/haetty-orch.md`, `docs/code/haetty-gui.md` (`orchcli.rs`,
`orchrun.rs`, the end-to-end test) and `docs/CONNECT.md` ("The queue: `haetty orch`").

| Where | What |
|---|---|
| `model.rs`, `queue.rs` | `Item.approved` and `Item.held`; `Status::Skipped` and `Stop::GaveUp`; `Limits.max_attempts`; the operations `Approve`, `Hold`, `Unhold`, `Skip`; `Requeue` carries `max_attempts`; the stop brake (`STOP_REASON`); `Spec.brief_text` (at most 64 KiB); `Starting` refused for an unapproved or held item |
| `pick.rs`, `decide.rs`, `reconcile.rs`, `events.rs`, `store.rs` | `Why::NotApproved` and `Why::Held`; the `approve` and `gave_up` decisions; `gave_up` on recovery; the new event kinds; the new members, read back from older files as before; `lock.pid` and `held` |
| `cell.rs` (new) | the locked read and write every caller uses, `events.log`, the runner lock |
| `crates/haetty-gui/src/orchcli.rs` (new) | every `haetty orch` command except the runner loop |
| `crates/haetty-gui/src/orchrun.rs` (new) | the runner: the look, the plan, the gate, the start |
| `config.rs`, `help.rs`, `main.rs` | the keys of §27.6.1; `haetty orch --help`; the dispatch |
| `coord.rs`, `tasks.rs` | `sessions_if_running`; the tasks lock taken over at once from an ended holder, and leftover task ids skipped (this also changes `haetty task new`, harmlessly) |
| `crates/haetty-gui/tests/orch_queue.rs` (new) | the end-to-end test with a fake agent, Unix only |

What the tests show (on pauli: 249 unit and 14 simulation tests in `haetty-orch`, 679 unit tests in the `haetty`
binary, the 9 end-to-end tests three times in a row):
- Every new operation and rule: approve, hold and unhold, skip and its dependents, the stop brake that only the person
  lifts, `gave_up` at `orch-max-attempts` on a requeue and on recovery, the held-back reasons, the decisions.
- A journal never lets an unapproved or held item start, however the caller goes round `pick`.
- A damaged middle journal line refuses every write and writes nothing; a batch with one refused operation journals
  none; a torn `events.log` line does not glue onto the next.
- The command line's parser and its JSON keys; an edit applied to the item as the write finds it; `slot run`'s
  nested rule and its reclaim of a dead holder's lease.
- End to end, with a fake `claude` that reports through the real hooks: ten items run two at a time in their order;
  the item an LLM added waits for `approve`; a held, a skipped and an asking item; no worker received a byte (haetty
  answered nothing); a runner killed by its PID comes back without a second worker; `orch run` while off; three
  failed starts give `gave_up`; a cancel and a stop during starts leave no task and no worker; a runner killed inside
  `git worktree add`; a worker that reports and exits; a dead `slot run` holder; a damaged journal.

Not built from §27.4 and §27.7: the `orch list` envelope with leases and held-back reasons (§27.4.2), the
`orch_recovered` line (§27.4.4), the event-driven wake (§27.7.2), a second `step` after a refused start in the same
look, remote items (OQ4).

`approve --seen` (waiting item 56, built after the answer of 2026-12-25; the record: `docs/history/2026-12-25-orch.md`,
"`approve --seen`"): `Item.version` is 1 at add and one more for every applied edit (a counter, which an LLM cannot
make collide as it could a content hash); `Op::Approve` carries `seen`; the queue refuses a `seen` that is not the
item's version, on write and on replay, without printing the current one; a client approve without `seen` is refused,
while an older journal line without it still replays. `orch approve qN --seen V` (exit 2 without `--seen`, exit 1 when
stale), the version in `show`, `approved_text`, the item JSON and the `orch_edited` and `orch_approved` lines; the
hints name `show` first and say `VERSION` as a word. The snapshot is format 2 (format 1 is read with every version
1), and a write compacts a missing or format-1 snapshot before it journals anything, so an earlier build, which
reads only format 1, cannot write a snapshot without versions. A model operation change; no protocol change.

### 27.13.3 Candidates for a screen or a protocol change (not built)

The approval allows these only as candidates. None is built; each needs the person's go, and a screen change is a
DESIGN §2 change with its frames.

| Candidate | Kind | Recommendation |
|---|---|---|
| The Workers section shows each queue item's word (`q3 asks`, `q5 waits for approval`) next to its task, and Fleet's "Waiting for you" counts `orch decisions` | screen | yes, first (OQ6 for Workers, OQ3 for Fleet; Q8, Q11): the person sees the queue without a terminal |
| A brake key: a palette entry "Queue: pause / resume" and a person-only "close all orchestrated workers" | screen | the palette entry with the Workers words; the close-all later, as Q9 says; `orch stop --close` covers it meanwhile |
| Orch events in the daemon's `events.log`, so `haetty events` and MCP readers see them | protocol | not now: a new `ClientMsg` and a version bump, and a rule for sessionless events and Observe readers (Q7). `<state>/orch/events.log` and `orch log` cover the local reader |
| An event-driven wake instead of the 2 s poll: an Observe follow of observable workers, a poke from CLI writers, a deadline only for a start grace or the budget | protocol, maybe | next after the merge, before OQ3 (Q2): it removes the idle poll of design/01:25. The poke needs a second local endpoint or a message; if a message, a version bump |
| A remote or tailnet queue: items with `--host`, and a tailnet window that reads (later writes) another machine's queue | protocol | OQ4 with its own approval (§27.8): reading first, through the existing `task new --host` path and an ssh per read; a window that writes needs TV2's View role and a query, a version bump |
| The item's link as a field `orch` in `Task` instead of the title | protocol | no: the title link works and needs no wire change (Q10) |

## 27.14 What is not proposed

- A model, prompts or judgement inside haetty. haetty never decides what the work is.
- Automatic retry. `requeue` is explicit, from Stopped only.
- Moving a running task, or moving items between machines' queues. A cluster-wide queue.
- Answering any permission question, start-up or trust dialog; lifting a held start; sending `Origin::Human`;
  editing Claude Code's settings or trust records; adding permission flags.
- Interrupting, pausing or closing a running worker to honour a limit.
- A runner inside the daemon (option A) now; a daemon that stays up for the queue.
- Starting work with no runner the person can see.
- Starting an item an LLM or MCP added before the person's `orch approve`.
- The queue on by default, or outside branch `haetty/orch` (no merge into main).
- Opening a tab when an item starts.
- Writing the config from a program; changing limits from the CLI or MCP.
- Queue items as steps of design/25's Workflow view.
- Pushing, tagging, releasing, merging by itself. `haetty merge` stays a separate command.
- Reading the real quota or any credential.

## 27.15 For the person to decide

What the approval of 2026-12-25 settles: Q1 and Q3 (answered below). In part: Q6's command-line grades ("a person and
an LLM both from the command line"; the MCP part stays open) and Q9's stop-all (`orch stop --close` on the command
line, the person only; the GUI action stays later). Built in OQ1 as recommended or chosen, reversible, not answered by
the person: Q4 (plus `orch-max-attempts` 3), Q5, Q7 (as `orch log`), Q10 (the folder; the link through the task title
instead of a side file). Answered 2026-12-25 as recommended ("권고대로 반영해 주세요", apply them as recommended):
Q2, Q12 to Q15 (waiting items 44, 54 to 57). Open: Q8, Q11.

**Q1. The scope change of design/16 §16.4** (waiting item 43). **Answered 2026-12-25: approved**, on branch
`haetty/orch` only and off by default (the person's words: the status line). The §27.11 texts changed in one commit;
OQ1 starts.

**Q2. Where the runner runs, and how it wakes** (waiting item 44; §27.7.1, §27.7.2). OQ1 builds B with a 2 s poll
of the session list as an Observe client (§27.7.2). **Answered 2026-12-25: the poll stands until the event-driven
wake** (a candidate, §27.13.3) is built after the merge.
- Recommended: (B) `haetty orch run` as a visible client process. Its workers start observable, so its Observe follow
  wakes it; CLI writers poke it; it sets a deadline only for a start grace or the budget window.
- Follows: B: OQ1's runner as described, no protocol change for local work; workers started by the runner are
  readable by
  plain `haetty mcp`. B with workers not observable: the runner reads `ListSessions` once a second, as `wait worker`
  does, which is a polling loop against design/01:25. A or C: a daemon that stays up, git in the daemon, a protocol
  bump; design/27 is rewritten for it.

**Q3. Starting workers without the person's command for each task** (waiting item 45; §27.5). **Answered
2026-12-25: only the person's items** ("제가 등록한 작업에 한해", only for tasks I registered) start by themselves, in
order; items added at grade plan (an LLM) or propose wait for the person's `orch approve`. This is narrower than the
recommendation below, which let plan items start at once.
- Recommended (before the answer): yes for grade plan in a local tab, within the limits the person set in the
  config; grade propose always starts held.
- Follows: yes: the runner starts plan items at once (design/14:547-549 gains "and the queue's runner, for items a
  program in a tab added"). Held for every grade: every item waits for the person's click, and "without pause" is
  lost. No: the runner is not built.

**Q4. The default limits** (waiting item 46; §27.6.1).
- Recommended: active 3, open 6, heavy 2, 12 starts an hour, start grace 120 s; keys `orch-active`, `orch-open`,
  `orch-per-hour`, `orch-resource.NAME`.
- Follows: other numbers change only the defaults in `Limits::default` and the config table.

**Q5. `accept = auto` by default for plan items** (waiting item 47; §27.3.1). Built as recommended in OQ0's model:
  `Spec::new` defaults to auto; `queue::check` refuses a propose add without accept review.
- Recommended: auto for plan (`verified` with evidence counts as done for dependencies; `haetty merge` stays a
  separate command), review for propose.
- Follows: review by default: every item stops at `needs_review` until the person accepts it, and dependents wait.

**Q6. Grades of each client** (waiting item 48; §27.5, §27.4.5). The command-line part is built in OQ1 as
recommended (the approval: a person and an LLM both from the command line); the MCP part stays open.
- Recommended: `haetty mcp --orch NAME` at grade propose, plan only by the config `mcp-orch.NAME = plan`; the CLI in
  a Claude Code session at grade plan; the CLI without `CLAUDECODE` in its environment at grade person.
- Follows: yes: OQ5 adds the five tools and a second named exception to the read-only test (mcp.rs:719-737). No MCP
  writing at all: only `orch_list`, `orch_decisions`, `orch_wait`. No person grade on the CLI: accepting a review item
  and releasing the person's brake wait for OQ6's GUI.

**Q7. Where orchestrator events are written and who reads them** (waiting item 49; §27.4.4). OQ1 builds the
recommendation, read by `haetty orch log [--follow]`.
- Recommended: `<state>/orch/events.log` with the daemon log's line format, read by Control-level CLI readers;
  Observe readers get only `orch list` (derived), not raw events.
- Follows: yes: OQ1 adds `haetty orch log [--follow]`, no protocol change. The daemon's log instead: a new client
  message and a protocol bump, and a rule for which Observe readers see sessionless events.

**Q8. The decisions list feeding Fleet's "Waiting for you"** (waiting item 50; §27.4.3).
- Recommended: yes; the line counts the same list for orchestrated items; waiting item 3's rule stays for other tabs.
- Follows: yes: OQ3 changes Fleet's count and its test. No: the list stays a command of its own.

**Q9. A person-only "close all orchestrated workers"** (waiting item 51; §27.6.4). The approval asks for stop-all:
OQ1 builds `orch stop --close` on the command line, the person only; the GUI action stays as below.
- Recommended: later, GUI only, not in OQ1 to OQ5.
- Follows: later: until then the person closes tabs one by one; the brake already stops new starts. Now: a GUI
  action with its frame, a DESIGN §2 change.

**Q10. The `<state>/orch/` folder and the link between an item and its task** (waiting item 52; §27.7.3, §27.7.4).
OQ1 uses the folder and, instead of the side file, the task title `qN: <title>` with its `created_ms` (§27.7.4): no
side file and no wire type change; reversible.
- Recommended: the folder `<state>/orch/`; the link in a side file `tasks/tN.orch`, written after `tasks::create` and
  before the worker session. The `orch=` key in `tasks/tN.task` that the design first proposed is dropped by
  `tasks::save` (tasks.rs:101), which `coord::make` calls (coord.rs:363-366).
- Follows: side file: no wire type changes. A field `orch` in `Task`: the key survives every rewrite, but `Task` is
  a wire type, so a protocol bump.

**Q11. design/25's queue panel or the Workers section** (waiting item 53; §27.9).
- Recommended: item states in the Workers section and Fleet first; a panel `Kind::Queue` only after stage LY's panel
  (`panelview::Kind` on `haetty/layout`) is on main.
- Follows: Workers first: OQ6 changes the Workers lines only. A panel now: design/25's view list and its "no fourth
  source" text change on that branch.

**Q12. The commit method of stage OQ0** (waiting item 54; §27.13). **Answered 2026-12-25: keep it** for OQ0 and
OQ1; RULES #113 gains the exception.
- Recommended, and used meanwhile: a plain `git commit` with the hooks on, the crate's tests and clippy run by hand
  first, instead of `tools/stage/c.sh`, whose whole-workspace test run on a `Cargo.toml` change (c.sh:27) goes beyond
  RULES #27's "the tests of what it changes". This departs from RULES #113.
- Follows: yes: later stages that only add a crate may do the same, and RULES #113 gains that exception. No: the
  next commit goes through `c.sh` and pays the whole-workspace run; OQ0's commit stays as made.

**Q13. `orch run` under `CLAUDECODE`** (waiting item 55; §27.4.1, §27.5). **Answered 2026-12-25: yes**, an LLM may
start the runner; the runner still starts only items the person added or approved. Built: an LLM's command line may
run the runner. It starts only items the person added or approved, never answers a question and never sends `StartHeld`.
- Recommended: keep it: the coordinating session can start the runner in its own tab, which the person sees.
- Follows: no: `orch run` refuses under `CLAUDECODE` like `stop --close`, and only the person starts runners.

**Q14. What `approve` approves** (waiting item 56; §27.4.1). **Answered 2026-12-25: bind it** (`--seen V`). Built
first (OQ1): `approve` bound to no version; the person saw what was approved (title, repo, base, the stored brief),
a later edit by the LLM took the approval back, but an edit between the person's `show` and `approve` was approved
too. **Built: `haetty orch approve qN --seen V`** (§27.13.2): V is the `version` `show` prints, 1 at add and one more
per edit; a stale V is refused (exit 1) and the item does not start until the person approves its current version.
- Recommended: bind it, `haetty orch approve qN --seen V`, where V is a version `show` prints; a model operation
  change, no protocol change.
- Follows: yes: `Op::Approve` carries the version and the queue refuses a stale one. No: as built.

**Q15. Room for OQ1's Windows line in `docs/HANDOFF.md`** (waiting item 57; §27.12). **Answered 2026-12-25: make
room** by moving a finished stage's lines into its record; the limit stays. Done: P7's and P8's order lines moved to
`docs/history/2026-12-16-d1.md`, and the PW line is in HANDOFF. The PW line for the Windows
run of `crates/haetty-gui/tests/orch_queue.rs` does not fit: the always-read files would be 24,305 bytes, over the
24,000 of `tools/check-docs.py`. The candidate line is in `docs/code/haetty-gui.md`, in that test's section.
- Recommended: move a finished stage's lines from HANDOFF to its record to make room, keep the limit.
- Follows: that, or a higher limit in `tools/check-docs.py`, or the line stays out until the merge.
