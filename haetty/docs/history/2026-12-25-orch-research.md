# 2026-12-25: orchestration tools compared, for design/22

Work chosen on the branch while the person slept ("다른 오케스트레이션 도구를 조사해 비교하고 권고를 정리하세요",
message of 2026-12-25). It is input to [design/22](../design/22-orchestration-layer.md), not a decision: every
recommendation below that changes design/22 is listed there or in `docs/waiting-for-person.md` before it is built.

## How the research was done

One research agent, web only (WebSearch and WebFetch), on 2026-12-25; nothing downloaded or run. Pages that could not
be fetched are marked "(from memory, unverified)" in the report. The report follows unchanged.

## What it found that design/22 keeps

- Several runners answer or skip permission prompts on purpose (claude-squad `--autoyes`, `uzi auto`, vibe-kanban's
  default profile, OpenHands headless). design/22 §22.5 keeps the opposite: haetty answers nothing, and its start
  command carries no permission flag.
- The schedulers that retry by default (Temporal activities, Nomad's `restart`) assume idempotent work; an agent's
  run edits a worktree and is not. design/22 §22.7.5 keeps no automatic retry, with `max_attempts` on requeues
  (report, recommendation 6).

---

## Report: Orchestration tools for many coding-agent sessions: a comparison for haetty design/22

Written 2026-12-25 for `docs/design/22-orchestration-layer.md` (branch `haetty/orch`), mainly §22.2 (where the layer
sits) and §22.3 (items and statuses). Sources were read with WebSearch and WebFetch on 2026-12-25. They are listed at
the end and cited inline as [S1], [S2] and so on. A claim marked **(from memory, unverified)** comes from prior
knowledge because the page could not be fetched (gnu.org returned nothing) or was silent on the point.

What haetty must keep (design/22 §22.1, §22.5, design/01): no model inside haetty; nobody answers permission questions
(not the coordinator, not a worker, not haetty); Rust only at run time; lightweight; nothing runs in the background
that the person cannot see; Claude Code's behaviour is never changed behind the person's back.

### 1. The tools, one by one

The questions asked of each tool: what it schedules; dependencies; concurrency limits; resources; retries; how it
handles a human decision (above all permission prompts); durability and recovery after a restart; who decides (a
person or an LLM); interface.

#### 1.1 Claude Code's own mechanisms

**Subagents (Agent tool)** [S1]
- Schedules: worker contexts inside one session. Claude starts them, and by default they start in the background.
- Dependencies: none declared. The parent model sequences them turn by turn.
- Limits: 64 concurrent on machines with more than 4 GB of memory, else 32 (`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`).
  They nest at most three layers deep (`CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`).
- Resources: no resource model. Optional `isolation: worktree`.
- Retries: none. Claude resumes a subagent with `SendMessage`, and it keeps its history.
- Human decisions: a background subagent "surfaces the prompt in your main session and names the subagent that is
  asking". A grant that lasts beyond one call applies to the whole session [S1].
- Durability: transcripts are kept under `~/.claude/projects/.../subagents/`. Work in flight ends with the session.
- Who decides: the LLM.
- Interface: a tool call; `/tasks`; `@name`.

**Background bash and agent view (`claude --bg`, `claude agents`)** [S2][S3]
- Schedules: whole background sessions, plus `claude --bg --exec CMD` shell jobs that involve no model.
- Dependencies: none.
- Limits: no cap is documented. "Each session uses your subscription quota independently". When memory stays low,
  the supervisor stops idle sessions [S3].
- Resources: memory only, informally.
- Retries: none. After a reboot, sessions that were active within 48 hours show as failed and can be restarted from
  their saved conversation [S3].
- Human decisions: the states are Working, Needs input, Idle, Completed, Failed and Stopped. A reply from the peek
  panel does not answer a permission prompt or another dialog; the person must attach to the session [S3]. A dispatched
  session's mode cannot be more permissive than the session it was dispatched from. `bypassPermissions` needs the
  bypass disclaimer accepted on record [S3].
- Durability: a **supervisor** background service keeps sessions running after the terminal closes. Session state
  persists on disk through updates and supervisor restarts. A shutdown stops running sessions [S3].
- Who decides: the person dispatches.
- Interface: CLI and a TUI; the desktop app.

**Agent teams (experimental)** [S4]
- Schedules: teammates, which are full sessions, under a lead.
- Dependencies: a shared task list with pending, in progress and completed states. A task "can also depend on other
  tasks and shows as blocked" until they complete. Claude Code unblocks dependents automatically. Teammates self-claim
  the next unassigned, unblocked task.
- Limits: no hard limit. The docs advise 3 to 5 teammates.
- Retries: none.
- Human decisions: teammate permission prompts appear in the lead session for the person. A `SendMessage` from
  another agent "can't answer a permission prompt on your behalf" [S4]. Teammates inherit the lead's mode, including
  bypass.
- Durability: weak. After the lead exits and resumes, in-process teammates are left stopped. "Task status can lag:
  teammates sometimes fail to mark tasks as completed, which blocks dependent tasks" [S4].
- Who decides: the lead LLM.
- Interface: in-process panels, or tmux and iTerm2 split panes.

**Dynamic workflows (the Workflow tool)** [S5]
- Schedules: subagents from a JavaScript script that Claude writes; the runtime runs it in the background.
- Dependencies: code order (`await`, `pipeline()`, `parallel()`), not a declared graph.
- Limits: 16 concurrent agents by default (fewer with few CPUs, `CLAUDE_CODE_WORKFLOW_MAX_CONCURRENT_AGENTS` 1 to 256),
  1,000 `agent()` calls per run and 4,096 items per `parallel()` or `pipeline()` call. A run with more than 25 agents
  or 1.5 M projected tokens shows an advisory "Large workflow" warning that does not pause it.
- Retries: an agent whose output stalls restarts from the same prompt, at most 5 times. The docs add: "Files the
  stalled attempt already changed stay changed." At a usage limit the run pauses, starts no new agents and continues
  after the reset, at most twice.
- Human decisions: "No mid-run user input"; for sign-off between stages, run each stage as its own workflow. The
  person approves the launch, depending on the mode. In auto mode the script's prompts do not count as the person's
  requests. A run pauses on its own only for agent permission prompts and for a usage-limit wait.
- Durability: resumable within the same session by replay, where completed agents return their saved results. To
  make the replay deterministic, `Date.now()` and `Math.random()` throw inside the script. A run does not continue on
  its own after the session exits; Claude must relaunch it.
- Who decides: the script that Claude wrote holds the plan.
- Interface: the Workflow tool; `/workflows` (pause, stop, restart an agent).

**Hooks** [S6]
- Events that matter for orchestration: `SessionStart`, `SessionEnd`, `Stop`, `StopFailure`, `SubagentStart`,
  `SubagentStop`, `PermissionRequest`, `Notification`, `TaskCreated`, `TaskCompleted` and `TeammateIdle`.
- `Notification` matchers include `permission_prompt`, `idle_prompt`, `agent_needs_input`, `agent_completed` and
  `quota_auto_resume_*`.
- A `PermissionRequest` hook *can* answer a permission dialog with `behavior: allow`. That is exactly the power haetty
  forbids itself.

**Agent SDK** [S7]
- Permission evaluation order: hooks, deny rules, ask rules, the mode, allow rules, then the `canUseTool` callback.
- In `default` mode, a call that needs approval is denied unless something approves it. `dontAsk` turns every prompt
  into a denial.
- An SDK host *is* the approver. That is the harness level in §22.2's table, one level above haetty.

#### 1.2 Third-party session runners

**claude-squad (`cs`)** [S8]
- Schedules: Claude Code, Aider and other sessions, each in its own tmux session and git worktree.
- Dependencies, limits, resources, retries: none.
- Human decisions: the person attaches to answer. **`-y`/`--autoyes` is "[experimental] If enabled, all instances
  will automatically accept prompts for claude code & aider"** [S8].
- Durability: the README shows a stored instance list (`cs reset` clears it). Whether tmux sessions survive a reboot
  is not documented; they do not (from memory, unverified).
- Who decides: the person.
- Interface: a TUI; `~/.claude-squad/config.json`.

**uzi** [S9][S10]
- Schedules: N agents on one prompt (`--agents claude:2,codex:1`), each with a worktree, a branch, a tmux session and
  a dev-server port.
- Dependencies, limits, retries: none.
- Human decisions: **`uzi auto` "Auto-presses Enter for trust prompts" and "Handles continuation confirmations"**. The
  basic-workflow page goes further: "automatically presses Enter to confirm all tool calls" [S10].
- Other commands: `uzi checkpoint` rebases an agent's work into the current branch, `uzi broadcast` sends one message
  to all agents, and `uzi kill all` deletes the worktrees and the branches.
- Durability: `~/.local/share/uzi` and `uzi.yaml`.
- Who decides: the person.
- Interface: a Go CLI.

**ccx, ccmux, cctmux, workmux, Tmux-Orchestrator** [S11][S12][S13]
- ccx (a Rust crate): `ccx start "<prompt>"`, `status`, `list`, `stop`; background Claude Code sessions in tmux, plus
  a Claude Code plugin [S11].
- ccmux: a TUI sidebar that highlights sessions where Claude needs attention [S12].
- workmux: one worktree per tmux window [S12].
- None of these declares dependencies, limits or resources.
- Tmux-Orchestrator [S13] has an LLM orchestrator, project managers and engineers. They message each other with
  `send-claude-message.sh`, a script that types into tmux windows, and schedule their own check-ins with
  `schedule_with_note.sh <minutes> "<note>"`. A rule tells them to commit every 30 minutes. Work "continues even when
  you close your laptop" because tmux persists the sessions. Nothing is modelled after a reboot.
- Who decides: the LLM.

**Conductor (macOS app)** [S14][S15]
- Schedules: "workspaces", each with its own branch, git worktree, run environment and shared context folder. Setup
  and run scripts run per workspace, with a per-workspace port range (`CONDUCTOR_PORT`).
- Agents: Claude Code, Codex, Cursor and OpenCode.
- Dependencies, limits, retries: none documented. Third-party reviews warn that 5 agents use 5 times the tokens [S14].
- Human decisions: "Agents run directly on your system without sandboxing" with the user's permissions. A Plan Mode
  shows the plan for approval [S15]. The docs do not say whether Claude's own permission mode is bypassed.
- Durability: the local app is not described. Cloud: "Files and chat history survive sleep; running processes
  don't."
- Interface: a GUI; a beta API; a hosted MCP server whose tools "include write actions such as creating workspaces,
  sending prompts, canceling sessions, and archiving workspaces" [S15].
- Closed source.

**vibe-kanban (BloopAI)** [S16][S17]
- Schedules: kanban issues, each run as a workspace (branch, terminal, dev server, worktree). Agents run in parallel or
  in sequence.
- Agents: 10 or more, including Claude Code, Codex and Gemini CLI.
- Review: diff review, inline comments sent to the agent, PR creation.
- Human decisions: **the DEFAULT Claude Code profile is `{"dangerously_skip_permissions": true}`**. A separate PLAN
  profile sets `plan: true` [S17].
- Durability: a local database.
- Interface: a web GUI (`npx vibe-kanban`) and MCP settings.
- Status: "Vibe Kanban is sunsetting" [S16].

**Crystal (Stravu), now Nimbalyst** [S18][S19]
- Schedules: sessions, each an isolated git worktree, with every iteration committed; "Rebase to main" squashes a
  session's commits.
- Durability: a data directory, `~/.crystal`.
- Interface: an Electron desktop app.
- Status: deprecated. The last release was v0.3.5 in February 2026; its successor is Nimbalyst [S19].
- The README says nothing about permission handling.

**Sculptor (Imbue)** [S20][S21]
- Schedules: agents, each in its own Docker container with a branch created by Sculptor. "Pairing Mode" mirrors a
  container into the person's IDE.
- Deleting an agent removes its container and branch, and unmerged work is lost [S21].
- Human decisions: the docs found do not say whether Claude runs in bypass mode inside the container. It is common
  practice to treat the container as the reason to skip prompts (from memory, unverified).
- Interface: a desktop GUI.

#### 1.3 Batch runners for agents

**SWE-agent `run-batch`** [S22][S23]
- `--num_workers N` and `--random_delay_multiplier` stagger the starts (default 0.3) to ease Docker load.
- Instance filters (`--instances.slice`, `shuffle`).
- Writes `preds.json`; an interrupted run may leave it incomplete (`sweagent merge-preds`).
- `redo_existing` defaults to false, so a rerun skips instances that already have a trajectory. That is recovery by
  the presence of output [S23].
- There is no human in the loop: one Docker sandbox per instance.

**OpenHands evaluation and headless mode** [S24][S25]
- Headless mode "always runs in always-approve mode"; `--llm-approve` is not available there [S25].
- In the SDK the confirmation policy (`NeverConfirm`, `ConfirmRisky` with a security analyzer) is separate from the
  analyzer [S25].
- The legacy evaluation harness gives each instance `max_iterations` and a **fake user**, `codeact_user_response`:
  "Please continue working on the task on whatever approach you think is suitable" [S24].
- `prepare_dataset(dataset, output_file, n)` drops instances already in `output.jsonl` on a rerun (from memory, partly
  verified: the function signature is in [S24], the skip logic was not shown).

#### 1.4 Generic job schedulers as analogues

**`make -j N`** (from memory, unverified)
- A DAG from prerequisites; at most N jobs.
- The **jobserver** passes tokens to child makes so that nested makes share one limit (`MAKEFLAGS`, a pipe or fifo of
  tokens).
- No retry. `-k` goes on after errors. No durability, except that targets already up to date are skipped: recovery by
  the presence of output.

**GNU parallel** (from memory, unverified; gnu.org did not respond)
- `--jobs N`, `--load`, `--memfree` and `--delay` gate starts.
- `--joblog FILE` records each job's sequence number, host, start, run time, exit value and command. `--resume` skips
  jobs already in the joblog, and `--resume-failed` reruns the ones that failed. `--retries N` is opt-in.
- `--halt soon,fail=1` stops new starts after a failure, and `--halt now` kills the running jobs.
- `sem` is a counting semaphore across separate invocations.

**Kubernetes Jobs** [S26]
- `parallelism`, `completions` and `backoffLimit` (6 by default, from memory).
- `backoffLimitPerIndex`, `maxFailedIndexes` and `activeDeadlineSeconds` (which takes precedence over `backoffLimit`),
  `suspend` (which deletes the active Pods) and `ttlSecondsAfterFinished`.
- `podFailurePolicy` sorts failures into `FailJob`, `Ignore` (do not count, replace) or `Count`.
- Explicitly: "the same program may sometimes be started twice", so applications must handle "temporary files,
  locks, incomplete output". The controller decides; the person writes the spec.

**Nomad batch jobs** [S27]
- `restart` retries in place first; `reschedule` then moves the allocation to another node, preferring "a node that
  was not used by a previous allocation".
- The batch default is 1 attempt in 24 h with a constant 5 s delay.

**GitHub Actions concurrency groups** [S28]
- "at most one running job or workflow in a concurrency group at any time".
- By default a new pending run replaces and cancels the older pending one. `queue: max` lets up to 100 wait.
  `cancel-in-progress: true` cancels the running one.

**Temporal** [S29]
- Durable workflow history with replay.
- Activities retry by default: initial interval 1 s, coefficient 2.0, maximum interval 100 times the initial,
  unlimited attempts, no non-retryable errors.
- Workflows do not retry by default. Activities are expected to be idempotent.

**Taskwarrior** [S30] (urgency coefficients from memory, unverified)
- `depends:` builds a graph. The `ready` report shows "Pending, unblocked, scheduled tasks", and the `blocked` and
  `blocking` reports show the rest.
- Urgency raises tasks that block others (`urgency.blocking.coefficient` 8.0) and lowers blocked ones (`-5.0`).
- There is no runner; a person works the list.

**Celery canvas** [S31]
- A chain is sequential; a group runs in parallel. A **chord** is a group whose callback runs "only after all of the
  tasks in a group have finished".
- If a header task fails, the callback fails with `ChordError` while the other header tasks still run. Chords need a
  result backend.
- Task retry is opt-in per task (`autoretry_for`, from memory).

### 2. Comparison table

"Person-only" means the tool leaves permission prompts to a person. "Auto-yes" means it can answer them, or bypass
them, by itself.

| Tool | Unit scheduled | Dependencies | Concurrency limit | Resources | Retries | Permission prompts | Survives restart | Who decides | Interface |
|---|---|---|---|---|---|---|---|---|---|
| CC subagents | context in one session | none (model order) | 64/32 | – | none; resume by SendMessage | surfaced to the person in the main session | transcripts; work in flight lost | LLM | tool, `/tasks` |
| CC agent view | background session | none | none documented; memory pressure stops idle ones | memory | restart from conversation after reboot | person must attach; mode ≤ parent | supervisor; on-disk state; reboot → failed | person | CLI, TUI |
| CC agent teams | teammate session | task list with blocked tasks | advice 3 to 5 | – | none | to the lead's person; messages cannot answer | weak | lead LLM | panels, tmux |
| CC Workflow | subagent from a script | code order | 16 (1 to 256), 1,000 per run | CPU | stall restart ×5; usage-limit pause | pauses for prompts; no mid-run input | replay in the same session | script (LLM-written) | tool, `/workflows` |
| Agent SDK | query | host code | host | host | host | host is the approver (`canUseTool`) | host | host | library |
| claude-squad | tmux + worktree session | none | none | – | none | person; **`--autoyes`** | stored list; tmux | person | TUI |
| uzi | N agents per prompt | none | none | ports | none | **`uzi auto` presses Enter** | data dir | person | CLI |
| ccx / ccmux / workmux | tmux session | none | none | – | none | person (attach) | tmux | person | CLI, TUI |
| Tmux-Orchestrator | tmux windows | LLM-made | none | – | none | not addressed | tmux | LLM | shell scripts |
| Conductor | workspace | none | none | ports | none | unsandboxed; plan approval | cloud: files and chats | person | GUI, API, MCP (write) |
| vibe-kanban | kanban workspace | sequence option | not documented | dev servers | not documented | **DEFAULT skips permissions** | DB | person | web, MCP |
| Crystal | worktree session | none | none | – | none | not documented | data dir | person | desktop (deprecated) |
| Sculptor | container agent | none | Docker | containers | none | not documented (container) | containers | person | desktop |
| SWE-agent batch | instance | none | `num_workers` | Docker | skip existing on rerun | none (no human) | output presence | config | CLI |
| OpenHands eval | instance | none | `num_workers` | sandbox | skip finished (memory) | **always-approve; fake user** | `output.jsonl` | config | CLI, SDK |
| make -j | target | DAG | `-j N`, jobserver | tokens | none | – | up-to-date targets | person (Makefile) | CLI |
| GNU parallel | command | none | `--jobs`, load, memfree | `sem` | opt-in `--retries` | – | `--joblog` + `--resume` | person | CLI |
| K8s Job | Pod | none (one Job) | `parallelism` | requests and limits | `backoffLimit`, failure policy | – | controller; may start twice | controller | YAML, API |
| Nomad batch | allocation | none | quotas | CPU, memory | restart, then reschedule | – | server state | scheduler | HCL, CLI |
| GH concurrency | job, run | `needs:` | 1 running per group | runners | re-run by hand | environments (person) | GitHub | person | YAML |
| Temporal | workflow, activity | code | worker slots | task queues | activities: unlimited backoff | signals | durable history | code | SDK |
| Taskwarrior | task | `depends` | – | – | – | – | file | person | CLI |
| Celery chord | task | header, then callback | worker concurrency | queues | opt-in | – | result backend | code | Python |

What the table shows:
- No session runner except haetty's design and agent teams declares **dependencies**.
- None has a **resource** model beyond ports or containers.
- None has a **start budget**.
- Several runners **answer or bypass permission prompts by design**: claude-squad, uzi, vibe-kanban, OpenHands
  headless. That is the line haetty must not cross.
- Claude Code's own agent view, subagents and teams all route prompts to a person, and agent teams state that an
  agent's message cannot answer for the person. This matches §22.5.

### 3. Recommendations for haetty

Each recommendation names the section of design/22 it applies to, and each keeps haetty's rules: no answering
permission prompts, Rust only at run time, lightweight, no background work the person cannot see.

1. **Keep the "never" list and add a negative test for the auto-yes family (§22.5, §22.3.1).**
   - Adopt from Claude Code: the agent teams rule that a message "can't answer a permission prompt on your behalf",
     and agent view's rule that a reply from the peek panel does not answer a dialog [S3][S4].
   - Avoid claude-squad's `--autoyes`, `uzi auto`, vibe-kanban's DEFAULT `dangerously_skip_permissions` and OpenHands'
     always-approve and fake user [S8][S10][S17][S24][S25].
   - Concretely: `Spec` gets no permission-mode, model-flag or extra-argument field. Add an OQ0 test that the
     runner's start command line never contains `--dangerously-skip-permissions`, `--permission-mode`,
     `--allowedTools` or `--settings`.
   - Add a test that no code path writes into a worker's PTY except the ordinary `send` with a non-human origin. No
     "continue" nudge either: that is OpenHands' fake user under another name.
   - If a permission mode is ever proposed, take agent view's cap: never more permissive than the session that added
     the item [S3]. Put that in §22.15 rather than building it.

2. **Treat `asks` as "attach to answer", the same as agent view's Needs input, and mirror its grouping
   (§22.3.2, §22.4.3).**
   - Agent view groups rows as Needs input, Ready for review, Working and Completed [S3]. haetty's `decisions` list is
     the same idea with finer causes.
   - Keep the finer `what` words, but word `asks` and `no_turn_yet` as "attach to its tab" (agent view's verb).
   - Propose the order `asks`, `no_turn_yet`, `held`, then the review kinds. A permission question blocks a held
     resource (§22.3.2: `holds_needs` includes asks), so it costs the most while it waits.

3. **Observe Claude Code and never install hooks into it (§22.7.2).**
   - `Notification` matchers such as `permission_prompt` and `agent_needs_input`, and `Stop` and `SessionEnd`, would
     be tempting wake sources [S6]. But adding them means editing the person's Claude Code settings, against
     NORTH-STAR.md:19.
   - A `PermissionRequest` hook can approve, so even a "read-only" hook installer is a footgun.
   - Keep §22.7.2's daemon Observe follow and the poke. If the person already has such hooks, haetty may read their
     effects but never write the hooks.

4. **Keep "limits gate starts only" and the active/open split; add Workflow-style advisories, not caps
   (§22.6.1, §22.6.4).**
   - GitHub concurrency groups [S28] and Kubernetes `parallelism` [S26] gate starts. Kubernetes `suspend` and
     GitHub `cancel-in-progress` kill running work; haetty must not copy those (design/15:69).
   - The defaults (3 active, 6 open) are right for whole interactive sessions. Workflow's 16 and the subagent cap of
     64 [S1][S5] are for lightweight subagents, not for worktrees the person must review.
   - Adopt the Workflow "Large workflow" idea [S5] as an advisory line in `orch list` and `orch status`. For example,
     "8 items queued, about 8 sessions' quota", shown when the ready and pending items exceed `orch-per-hour`. It
     changes nothing.

5. **Add an observed usage-limit hold-back reason, not an automatic brake (§22.6.4, §22.6.5).**
   - Workflow pauses new starts while any agent waits at a usage limit and continues after the reset [S5]. haetty
     cannot read the quota (design/01:27), but it can observe that a worker is waiting at Claude Code's usage-limit
     screen (or its `quota_auto_resume_*` state, if the observation layer exposes one).
   - Propose a `pick::Why` reason "a worker waits for the usage limit". It is derived from observation each step and
     never journaled as a brake, so it clears itself and needs nobody's grade. It stops the runner from starting
     sessions straight into a limit.
   - This is new. Put it in §22.15 as a question, since it needs a reliable observed word.

6. **Keep "no automatic retry", and cite the evidence (§22.7.5).**
   - Every scheduler that retries assumes idempotent work: Temporal activities by default [S29], Kubernetes
     `backoffLimit` (which warns that a program "may sometimes be started twice") [S26], Nomad reschedule [S27], GNU
     parallel `--retries`.
   - A coding session is not idempotent. The Workflow docs say so of their own stall restarts: "Files the stalled
     attempt already changed stay changed" [S5].
   - So `requeue` stays explicit and allowed only from Stopped. Adopt two cheap things:
     - Kubernetes `podFailurePolicy`'s idea of *classifying* a failure (`start_refused` and `lost` are that), shown in
       `decisions`, never acted on automatically.
     - Workflow's visible attempt marker: `orch list` and `decisions` show "attempt 2" when `attempts > 1`.

7. **Make the journal the joblog; recover from the token link, not from the presence of output (§22.7.3,
   §22.7.4, §22.4.4).**
   - SWE-agent's `redo_existing=false` [S23], OpenHands' finished-instance filter, `make`'s up-to-date targets and GNU
     parallel's `--resume` all recover by checking the output. For a session the "output" (a branch, a worktree) can
     exist half-done, so haetty's two-step start with the `qN:token` link written *before* the session (Q10, side file
     `tasks/tN.orch`) is the stronger design. Keep it.
   - Adopt GNU parallel's joblog *shape*: `orch events` already carries `seq`, item, attempt and token. Add the
     elapsed time and the final status word on `orch_status` lines to `done`, `cancelled` and `lost`, so that one
     `orch events` read answers "what ran, how long, how did it end" with ids and numbers only (§22.4.4's rule).

8. **Keep the runner a visible foreground process; do not copy agent view's hidden supervisor (§22.7.1, §22.8).**
   - Claude Code's supervisor keeps sessions running after the terminal closes and restarts them [S3].
     Tmux-Orchestrator's agents schedule their own wake-ups with background sleeps [S13]. Both run work the person
     cannot see, against design/14:511-514 and §16.4.
   - Option B (`haetty orch run` in a named tab) is the right choice. Adopt agent view's *recovery wording* instead:
     after a reboot, an orchestrated worker that was running shows as `lost` with "restore its tab", like agent view's
     "failed, restartable from its conversation". Never self-start it.
   - No self-scheduled check-ins: the runner's only timers are §22.7.2's deadlines.

9. **Dependencies: keep `after` plus `accept`, show stuck states, and add a deterministic critical-path tie-break
   (§22.3.1, §22.6.5).**
   - Agent teams auto-unblock dependents when a teammate marks its task complete, and list as a limitation that
     "teammates sometimes fail to mark tasks as completed, which blocks dependent tasks" [S4].
   - haetty's Done needs a `verified` report with evidence, or the person's or plan's `accept`. Waiting(no_report) and
     `stuck_dep` make the stall visible instead of silent. Keep that.
   - Celery's chord semantics (the callback fails when a header fails [S31]) match §22.3.3, where a cancelled or
     stopped dependency leaves dependents Pending with `stuck_dep`. Keep that; never auto-cancel dependents.
   - Taskwarrior raises tasks that block others [S30]. Propose an optional, still pure, tie-break in `pick::next`:
     among equal `priority`, prefer the item with more transitive dependents, then `added_ms`, then id. It shortens the
     critical path (q2 before q6 in §22.10) without a model. It is reversible and testable with the existing
     shuffled-state determinism test.

10. **Stay one level above MCP and below the harness; let a worker run a Workflow, and never expose "send prompt"
    over MCP (§22.2, §22.4.5).**
    - The Workflow tool [S5] is the harness-level answer for fan-out *inside* one session. Its "no mid-run user
      input" rule is why it does not cover the person's example: an item that waits for its commit check, a review,
      a question.
    - Write in §22.2 that an item may itself run a Workflow, and that haetty does not model `agent()` calls. The
      Workflow view of design/21 already shows them.
    - Conductor's hosted MCP offers "sending prompts, canceling sessions" as write tools [S15]. haetty's MCP adapter
      at grade propose (held start, review accept, no send or answer tools) is deliberately narrower. Keep the
      `the_tools_only_read_and_their_schemas_parse` test with its one more named exception (`orch_add`) and nothing
      else.

11. **Never delete a worktree or a branch as a side effect (§22.4.1 `cancel`, §22.7.4).**
    - Agent view's delete removes the worktree "including uncommitted changes" [S3], `uzi kill all` removes the
      branches [S10], and Sculptor's delete loses unmerged work [S21].
    - haetty's `cancel` already lets a started worker go on, and §22.7.4 leaves an unlinked worktree for the person.
      State in §22.4.1 that no `orch` command removes a worktree, a branch or a task record. Clean-up stays the
      person's, through the existing `haetty merge` and task tools.

What not to adopt at all:
- A container per item (Sculptor): heavy, and a Docker dependency.
- A kanban web GUI (vibe-kanban, which is sunsetting anyway).
- Cross-machine queues or rescheduling to another node (Nomad): §22.8 already rules that out.
- Temporal-style durable code replay: the pure `pick` and the journal replay already give determinism at a fraction
  of the weight.
- LLM-written orchestration scripts executed by haetty: that is the harness's job.

### 4. Sources (all accessed 2026-12-25)

- [S1] Claude Code docs, subagents: https://code.claude.com/docs/en/sub-agents.md
- [S2] Claude Code docs, run agents in parallel (overview): https://code.claude.com/docs/en/agents.md
- [S3] Claude Code docs, agent view: https://code.claude.com/docs/en/agent-view.md
- [S4] Claude Code docs, agent teams: https://code.claude.com/docs/en/agent-teams.md
- [S5] Claude Code docs, dynamic workflows: https://code.claude.com/docs/en/workflows.md
- [S6] Claude Code docs, hooks: https://code.claude.com/docs/en/hooks.md (and https://code.claude.com/docs/en/hooks-guide)
- [S7] Claude Agent SDK, permissions: https://code.claude.com/docs/en/agent-sdk/permissions.md
- [S8] claude-squad README: https://raw.githubusercontent.com/smtg-ai/claude-squad/main/README.md
- [S9] uzi docs: https://www.mintlify.com/devflowinc/uzi/introduction ; https://pkg.go.dev/github.com/devflowinc/uzi@v0.0.2
- [S10] uzi repository: https://github.com/devflowinc/uzi
- [S11] ccx crate README: https://docs.rs/crate/ccx/0.1.1/source/README.md
- [S12] ccmux README: https://raw.githubusercontent.com/epilande/ccmux/v1.3.2/README.md ; workmux: https://github.com/raine/workmux
- [S13] Tmux-Orchestrator: https://github.com/Jedward23/Tmux-Orchestrator
- [S14] Conductor reviews: https://thenewstack.io/a-hands-on-review-of-conductor-an-ai-parallel-runner-app/ ; https://www.morphllm.com/conductor-ai-coding
- [S15] Conductor docs (full text): https://www.conductor.build/llms-full.txt
- [S16] vibe-kanban README: https://raw.githubusercontent.com/BloopAI/vibe-kanban/main/README.md
- [S17] vibe-kanban agent configurations: https://www.vibekanban.com/docs/configuration-customisation/agent-configurations.md
- [S18] Crystal README v0.3.4: https://raw.githubusercontent.com/stravu/crystal/v0.3.4/README.md
- [S19] Crystal repository (deprecation): https://github.com/stravu/crystal
- [S20] Sculptor: https://imbue.com/sculptor/ ; https://github.com/imbue-ai/sculptor
- [S21] Sculptor docs, agents and containers: https://docs.imbue.com/core-concepts/core-concepts/agents ; https://docs.imbue.com/features/containers
- [S22] SWE-agent batch mode: https://swe-agent.com/latest/usage/batch_mode/
- [S23] SWE-agent RunBatchConfig (`redo_existing`), mirror: https://lblankl.github.io/SWE-MiniSandbox/guide/api/sweagent/batch-run
- [S24] OpenHands evaluation harness (legacy): https://docs.openhands.dev/openhands/usage/developers/evaluation-harness.md
- [S25] OpenHands headless mode and SDK security: https://docs.openhands.dev/openhands/usage/cli/headless.md ; https://docs.openhands.dev/sdk/guides/security
- [S26] Kubernetes Jobs: https://kubernetes.io/docs/concepts/workloads/controllers/job/
- [S27] Nomad reschedule block: https://developer.hashicorp.com/nomad/docs/job-specification/reschedule
- [S28] GitHub Actions concurrency: https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency
- [S29] Temporal retry policies: https://docs.temporal.io/encyclopedia/retry-policies
- [S30] Taskwarrior commands: https://taskwarrior.org/docs/commands/
- [S31] Celery canvas: https://docs.celeryq.dev/en/stable/userguide/canvas.html
- GNU make jobserver and GNU parallel (`--joblog`, `--resume`, `sem`): https://www.gnu.org/software/parallel/man.html
  (did not respond on 2026-12-25; the content above is from memory, unverified)
