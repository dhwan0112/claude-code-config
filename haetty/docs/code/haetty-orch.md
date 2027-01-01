## haetty-orch

The orchestration layer's core (stage OQ0, extended in stage OQ1, 2026-12-25; `docs/design/27-orchestration-layer.md`):
a durable queue of tasks with dependencies, slots, a deterministic choice of what starts next, decisions for the
person, events, and recovery. The model has no clock (every function takes `now` in milliseconds), no threads and no
daemon. Two files touch the disk: `store.rs` (snapshot, journal and locks) and `cell.rs` (the locked read and write
every caller goes through, and `events.log`). `haetty-gui` uses the crate for `haetty orch` (`orchcli.rs` and
`orchrun.rs`, stage OQ1). It depends on `haetty-json` only.

What OQ1 added, module by module below:
- `model.rs`: `Item.approved`, `Item.held`, `Spec.brief_text` with `BRIEF_MAX`, `Status::Skipped`, `Stop::GaveUp`,
  `Limits.max_attempts`, `STOP_REASON` and `Brake::is_stop`, the ops `Approve`, `Hold`, `Unhold`, `Skip`, and
  `max_attempts` on `Requeue`.
- `queue.rs`: their authority, validity and effects; `Starting` refused for an unapproved or held item; an edit
  takes back the approval of an item added below grade person.
- `pick.rs` (`Why::NotApproved`, `Why::Held`), `decide.rs` (`approve`, `gave_up`), `reconcile.rs` (`gave_up` on
  recovery), `events.rs` (the new kinds and fields), `store.rs` (the new members, `lock.pid`, `held`).
- `cell.rs`, new: the locked read and write, `events.log`, the runner lock.

What `approve --seen` added (waiting item 56): `Item.version` (1 at add, +1 per applied edit, saturating),
`Op::Approve.seen` (`Option<u64>`), the stale-version refusal in `queue.rs`, the `seen` and `version` members in
`store.rs`, the snapshot format 2 (format 1 still read, its versions as 1) with `store::read` and `Loaded::current`,
the compaction of an older snapshot before `cell::Cell::write` journals anything, `version=` on `orch_edited` and
`orch_approved`, and `queue::approve_hint`.

### `crates/haetty-orch/src/lib.rs`

Declares the public modules `cell`, `decide`, `events`, `model`, `pick`, `queue`, `reconcile`, `slots`, `step` and
`store`.

- Dev-dependency: `haetty-testkit` (for `crates/haetty-orch/tests/sim.rs`).
- Data flow: a caller builds ops inside `cell::Cell::write`, which checks, applies and appends them under the store
  lock. `step::step` proposes the runner's own ops. `decide::list` and `events::of` only read.

### `crates/haetty-orch/src/cell.rs`

The file-access layer over `store.rs`: one queue folder, read and written under its lock.

- Constants: `EVENTS` `events.log`, `RUNNER` `runner` (the runner lock's folder), `COMPACT_AFTER` 1000 journal lines,
  `LOCK_TRIES` 300 and `LOCK_PAUSE` 50 ms (15 s in all, then `the queue is locked: <why>`), `RUNNER_TRIES` 5.
- `Cell::open(dir)` creates the folder. `dir()` returns it.
- `read(now)` takes the lock, loads and replays, and returns `Snapshot { state, notes }`: the load and replay notes, for
  the caller to show (the CLI prints them on stderr).
- `write(actor, now, make)` (tests: `the_first_write_leaves_a_snapshot_in_this_builds_format_and_journals_its_ops`,
  `a_snapshot_an_older_build_wrote_is_rewritten_before_a_write_so_that_build_cannot_drop_the_versions`):
  - takes the lock, loads and replays;
  - refuses with the load note when the journal read stopped at a damaged line before its end (`store::READ_STOPPED`):
    the lines after it are not in the state, so a write would hand out ids and tokens a second time. The text ends in
    `nothing is written to the queue until that line is repaired or removed`. The journal is kept as `journal.bad`;
  - calls `make(&state)` for the ops, so they are worked out from the state under the lock;
  - checks and applies the whole batch on a copy first (`queue::check` with `actor`, then `queue::apply`); one refused
    op refuses the batch and nothing is written;
  - when the batch is not empty and the snapshot is missing or older than `store::FORMAT` (`store::Loaded::current`
    false), compacts the state as it was before the batch, so the queue holds a format-2 snapshot before any op of
    this build is journaled. An earlier build reads only format 1 and refuses that snapshot, so it cannot compact the
    queue into a snapshot without `version` (which would read back as version 1 and let an old `--seen` match
    again); a runner of an earlier build stops writing there. A failed compaction returns `Err` with nothing
    appended;
  - then appends each op to the journal and its event lines to `events.log`; if an append fails, the events of the ops
    already appended are still written and the error is returned;
  - compacts when the journal holds more than `COMPACT_AFTER` lines, and returns the new state.
- `events.log`: one line per event, `seq<TAB>ms<TAB>events::line`, written under the store lock. `seq` continues from
  the last line (read from the last 4 KiB). A torn last line is ended with a newline before the next lines.
- `runner_lock(now)` takes `store::lock` on `<dir>/runner` (tried `RUNNER_TRIES` times, 50 ms apart, so a status probe
  does not refuse a starting runner), or `a runner runs: busy (pid N)`. `runner()` probes it with `store::held`:
  `None` when no runner holds it, `Some(pid)` (the pid may be unknown) when one does.

### `crates/haetty-orch/src/model.rs`

The data types and the counting queries. No rules live here except what a status counts as.

- `Ms` is `u64` milliseconds. `HOUR_MS` is 3 600 000.
- `ItemId(u32)` prints as `qN`. `ItemId::parse` takes `q` and then digits with no leading zero and a value above 0.
- `Grade` is ordered `Observe < Propose < Plan < Person`. Words: `observe`, `propose`, `plan`, `person`.
- `Actor` is `Runner` or `Client { grade, name }`. `Actor::person()` is a client of grade person named `person`.
- `Spec` is the part the sender writes: `title`, `brief` (the brief file's path, shown only), `brief_text` (the
  brief's text as read at add or edit; this is what a worker is given), `repo`, `base`, `host`, `after`, `needs`,
  `priority`, `accept`, `start`. `Spec::new(title)` gives no brief, base `main`, host local, no deps, no needs,
  priority 0, accept `auto`, start `run`. `BRIEF_MAX` is 64 KiB.
- `Base` is `Branch(text)` or `After(qN)`; its text is the branch or `@qN`. `Base::parse` refuses the empty text.
- `Host` is `Local` or `Named(text)`; the text of `Local` is `local`. `Host::parse` refuses the empty text.
- `Accept` is `auto` or `review`. `StartMode` is `run` or `held`. All words round-trip through `word` and `parse`.
- `Status` has 17 words: `pending`, `ready`, `starting`, `running`, `background`, `asks`, `held`, `no_turn_yet`,
  `blocked`, `needs_review`, `no_report`, `start_refused`, `lost`, `gave_up`, `done`, `cancelled`, `skipped`.
  `Status::ALL` lists them.
  - `Waiting(Wait)` covers `asks`, `held`, `no_turn_yet`, `blocked`, `needs_review`, `no_report`.
  - `Stopped(Stop)` covers `start_refused`, `lost` and `gave_up`.
  - `is_final`: done, cancelled, skipped. `satisfies_deps`: done, skipped (`State::deps_done` uses it).
  - `holds_active`: starting, running.
  - `holds_open`: starting, running, background and every waiting status.
  - `holds_needs`: starting, running, background and `asks`.
  - `for_person`: every waiting and stopped status.
- `Item` is the spec plus `by`, `by_grade`, `status`, `added_ms`, `since_ms` (set by every status change),
  `attempts`, `token`, `task`, `branch`, `host_used`, `why` (free text, empty when unused), `approved` (true for an
  item the person added or approved), `held` (`None`, or the grade that held it back) and `version` (1 at add, one
  more for every applied edit, saturating at `u64::MAX`; no other op changes it).
- `State` holds `items` (in id order), `next_id`, `next_token`, `next_lease`, `brake`, `leases`, `starts_ms` and `seq`
  (the number of ops applied). `State::default()` is the empty queue.
- Queries on `State`:
  - `item`, `item_mut`, `deps_done` (true for an empty `after`).
  - `active(host)` and `open(host)` count items. With a host they count items whose `host_used`, or else spec host,
    is that host.
  - `used(resource)` adds the needs of every item that `holds_needs`, plus all lease units of that resource.
  - `starts_within_hour(now)` counts starts with `t + HOUR_MS > now`.
- `Brake` is `grade`, `by`, `reason`, `at_ms`. `Brake::is_stop()` is true when the reason is exactly `STOP_REASON`
  (`stop`, the brake of `haetty orch stop`). `Lease` is `id`, `resource`, `units`, `item`, `pid`, `since_ms`.
- `Limits` and its default: `active` 3, `open` 6, `per_hour` 12, `max_attempts` 3, `resources` `[("heavy", 2)]`,
  `hosts` empty, `start_grace_ms` 120 000. `capacity(resource)` and `host_cap(host)` look the names up. A host with no
  entry has no cap.
- `Op` has 17 variants with the words `add`, `edit`, `cancel`, `accept`, `requeue` (it carries `max_attempts`),
  `approve` (it carries `seen`, the version the person read, `None` only in journal lines written before it), `hold`,
  `unhold` (both carry the sender's grade), `skip`, `pause`, `resume`, `starting`, `started`,
  `start_refused`, `observed`, `take`, `give`. `Op::kind`, `Op::at_ms` and `Op::item` read them. `item` is `None` for
  pause, resume and give, and the lease's item (may be none) for take.
- `Seen { id, worker }` is what the caller observed. `Worker` is `NoRecord` (the daemon has no record of the start
  token), `Gone` (the worker is dead) or `Alive { word, turns }`. `Word` is one of `running`, `verified`, `blocked`,
  `needs_review`, `no_report`, `background`, `asks`, `held`.

### `crates/haetty-orch/src/queue.rs`

The only code that changes a `State`: authority, validity and effects of every op.

- API: `check(actor, state, op)`, `apply(state, op)`, `replay(state, ops)`, `check_name(what, name)`, `NAME_MAX` (64),
  `approve_hint(id)` (`haetty orch show qN, then haetty orch approve qN --seen VERSION`, with the literal word
  `VERSION` so the person reads `show` first; the CLI's hints and the `starting` refusal use it).
- `check` is authority and then validity. It changes nothing.
- `apply` is validity and then effect, and then `seq += 1`. It never checks authority. A refused `apply` leaves the
  `State` untouched, `seq` included.
- `replay` applies each op and skips the refused ones. Notes: `skipped <kind> qN: <error>`,
  `skipped give lease N: <error>`, `skipped <kind>: <error>`.
- Callers: every op goes through `cell::Cell::write`: `check(actor)` and `apply` on a copy for the whole batch, then
  `store::append` for each op. A runner op goes the same way with `Actor::Runner`.

Authority.
- The runner may send `starting`, `started`, `start_refused`, `observed`, `take`, `give`. Anything else is refused with
  `the runner may not <kind>`.
- A client may never send the first four: `<kind> is sent by the runner only`.
- Grade observe may do nothing: `grade observe may not <kind>`.
- `Add` and `Pause` must carry the sender's own name and grade; `Resume` must carry its grade.
  Text: `an add by NAME must carry by NAME and grade G` (`a pause by ...`, `a resume by ... must carry grade G`).
- "Own" means `item.by == name` and `item.by_grade <= grade`. Person owns everything.
  Texts: `qN was added by X, not by NAME`, `qN was added with grade G; grade H may not change it`.
- Propose may `add` (only with start `held` and accept `review`), `cancel` its own pending or ready items, and `pause`.
  Texts: `grade propose may add only items with start held and accept review`,
  `grade propose may cancel only items that have not started; qN is W`.
- Plan may also `edit`, `requeue`, `accept`, `skip`, `hold`, `unhold` and `cancel` its own items, `resume` a brake of
  grade plan or lower (never a stop), `take` and `give`. Text for a refused grade: `grade G may not <kind>`.
- `approve` is the person's only, and needs `seen`: without it, `approve needs the version you saw: haetty orch
  approve qN --seen V, V from haetty orch show qN`. That is authority, so a replay of an older line without `seen`
  still applies.
- Below Person, `accept` of an item with accept `review` is refused (`qN waits for the person's review`), and an `edit`
  may not turn `review` into `auto` (`qN waits for the person's review; only the person may drop it`).
- Person may do every client op.

Validity (the same for every sender).
- `add`: the id must be `q(next_id+1)`; then the spec rules below.
- Spec rules, in this order:
  - the trimmed title is not empty;
  - `brief_text` is at most `BRIEF_MAX` bytes: `the brief is longer than 64 KiB`;
  - per `after` entry: not the item itself, not listed twice, must exist;
  - base: a branch is not empty and does not start with `@`;
  - host: `local` is kept for `Host::Local`; a named host passes `check_name`;
  - `Base::After(q)` needs `q` in `after`;
  - every need passes `check_name` and has units above 0;
  - no cycle in `after`: `after creates a cycle: q3 -> q5 -> q3` (the shortest path).
- `check_name`: 1 to 64 bytes of ASCII letters, digits, `.`, `_`, `-`. It applies to resources (needs and leases), named
  hosts, the host of `starting` and the task of `started`. Titles, briefs, repos, branches and reasons are free text.
- `edit`: only while pending or ready. The status is recomputed (ready when all deps are done, else pending).
- `cancel`: not on a final item. Dependents of a cancelled item stay pending.
- `accept`: only from `blocked`, `needs_review`, `no_report` or any stopped status.
- `requeue`: only from a stopped status. From `gave_up` while `attempts >= max_attempts`:
  `qN gave up after N attempts: raise orch-max-attempts above N to requeue it`.
- `approve`: not on a final item, not on an approved one; a `seen` that is not the item's version is refused with
  `qN changed after version V: read it again with haetty orch show qN`, V being the stale `seen`. The current
  version is not printed, so nobody approves again from the refusal without reading the item. `seen` `None` passes.
- `hold`: only pending or ready (`qN is W: haetty does not interrupt a worker; open its tab`, `qN is W: it will not
  start`); a hold of an equal or higher grade is already there. `unhold`: the item is held, by a grade no higher than
  the sender's.
- `skip`: not on a final item (a `gave_up` item may be skipped).
- `pause`: refused while a brake of a higher grade is set, and below person over a stop. An equal or lower brake is
  replaced.
- `resume`: needs a brake, and a grade at least the brake's; a stop only by the person.
- `starting`: the item is ready, approved (`qN waits for the person's approval: haetty orch show qN, then haetty
  orch approve qN --seen VERSION`, the text of `approve_hint(qN)` after the colon) and not held
  (`qN is held with grade G: haetty orch resume qN`), no brake is set, the token is `next_token+1`, and the host
  passes `check_name`. These hold for a replay too, so no caller can start an unapproved or held item by going round
  `pick`.
- `started` and `start_refused`: the item is starting (or was cancelled while starting) and holds that token. A second
  `started` is refused (`already has its task recorded`).
- `observed`:
  - refused on a final item, and on a pending or ready item (no worker);
  - never to pending, starting or cancelled;
  - to ready only from starting;
  - to running, background, a waiting status, a stopped status or done from any started, non-final status;
  - the status the item already has is accepted and keeps `since_ms`.
- `take`: lease id `next_lease+1`, a resource name that passes `check_name`, units above 0, an existing item if one is
  given. Capacity is not checked here (see `slots`).
- `give`: the lease must exist.

Effects.
- A status change sets `since_ms` to the op's `at_ms`. An unchanged status keeps it.
- `add`: ready or pending by deps; `next_id` moves up; `approved` is true only for grade person; `version` 1. `edit`
  replaces the spec, adds 1 to `version`, and takes the approval back from an item added below grade person (whoever
  edits it; the CLI sends `approve` again, with the version after the edit, after the person's own edit of an
  approved item; `cell::Cell::write` checks a batch in order on a copy, so that `approve` meets the edited item).
- `approve` sets `approved`; `hold` and `unhold` set and clear `held`.
- `skip`: skipped; dependents are released as for done. A started item keeps its worker
  (`skipped while <word>: the worker goes on; close it yourself`).
- `accept` and `observed` to done: the item is done, and every pending item whose deps are now all done becomes ready.
- `cancel`: cancelled. If the item held an open slot, `why` becomes
  `cancelled while <word>: the worker goes on; close it yourself`, or for a starting item
  `cancelled while starting: the runner does not make a worker it has not made yet; one already made goes on` (skip
  the same with `skipped`). The crate never closes a worker.
- `requeue`: ready or pending by deps; `token`, `task`, `branch`, `host_used` and `why` are cleared; `attempts` stays.
  With `attempts >= max_attempts` it is `gave_up` instead (`gave up after N attempts (orch-max-attempts = M)`), task and
  branch kept.
- `starting`: status, `token`, `host_used`, `attempts + 1`, `next_token`; `starts_ms` is pruned to the last hour and
  gets `at_ms`.
- `started`: records `task` and `branch`; the status stays starting.
- `start_refused`: stopped (`start_refused`) with `why`.
- Cancel while starting: the runner still journals `started` or `start_refused` for that token. `started` records the
  task and branch on the cancelled item so the person can find the worker. `start_refused` sets `why` to
  `cancelled while starting; the start was refused: <why>`.
- `observed` to ready: start fields are cleared (`token`, `task`, `branch`, `host_used`), `attempts` stays, the status
  is recomputed. `next_token` is not rolled back.
- `pause` and `resume` set and clear the brake. `take` and `give` add and remove a lease.

Tests of the version (waiting item 56): the version is 1 at add, one more per edit and unchanged by every other op
(saturating at the top); an approve with the shown version approves and a stale one is refused on write and on
replay, and the item cannot be journaled as starting; an edit by the LLM between the person's show and approve
refuses the old version and the refusal does not print the new one; a client approve without `seen` is refused while
an old journal line without it replays; the person's edit with its approve, checked in order on a copy, keeps the
item approved; an approved plan item edited by the LLM is not picked until approved with the new version. The
generated journals of `replay_of_generated_journals_reproduces_the_state` add a third of their items at grade plan
and send approves with the version, a stale one or none, and still replay to the same state.

### `crates/haetty-orch/src/slots.rs`

Resource accounting for needs and leases. A lease is a counted claim on a resource held by a process
(`haetty orch slot run`).

- API: `fits`, `take`, `give`, `reclaim`, `holders`. `pub(crate) totals` is used by `pick`.
- `fits(state, limits, needs)`: needs of one resource are added up first. A resource not in `limits` gives
  `unknown resource X`. Use counts item needs (see `holds_needs`) plus leases.
- Refusal text: `heavy: 2 of 2 in use (q3, pid 4242 (q1))`. When the resource has room but the ask is larger,
  `, N wanted` is appended.
- `take(state, limits, resource, units, item, pid, now)` returns `Op::Take` with lease `next_lease+1`. It refuses what
  `queue` refuses (units 0, bad name, missing item) and what does not fit. The op passes `check` for a Plan client or
  the runner with the same texts.
- `give(state, lease, now)` returns `Op::Give` or `lease N: no such lease`.
- `reclaim(state, alive, now)` returns one `Give` per lease whose pid `alive` denies, in lease order.
- `holders(state, resource)`: `qN` of items that hold needs of it, by id, then `pid P (qN)` or `pid P` by lease id.
- Limit: in this crate, an item that has `needs heavy` and also holds a lease of `heavy` counts twice. With heavy =
  2, two such items could wait on each other's checks for ever. The CLI avoids it: `haetty orch slot run` inside a
  worker (`HAETTY_ORCH_ITEM`) whose started item already holds the units through its needs takes no lease
  (`orchcli::covered` in `haetty-gui`). `slots::reclaim` is also called by `slot run` itself, before each take.

### `crates/haetty-orch/src/pick.rs`

The deterministic choice of what starts next. It reads and returns; it changes nothing.

- API: `candidates`, `next`, `never_starts`, `Why` with `text`, `Start`, `Choice`.
- `candidates(state)`: ready items by priority (highest first), then `added_ms`, then id.
- `next(state, limits, now)` returns `Choice { starts, held_back }`.
  - With a brake, there are no starts and every candidate is held back as `Paused`.
  - Otherwise the walk goes in candidate order and goes on after a hold (backfill). Counters (hour budget, active, open,
    per host, per resource) start from the state and grow with each chosen start.
  - Reasons are tried in this order: `NotApproved`, `Held` (both before every limit; the walk goes on past them),
    `Budget`, `ActiveFull`, `OpenFull`, `HostFull` (only for a host with a cap in `limits.hosts`), `UnknownResource`,
    `OverCapacity`, `Resource`, `BaseUnknown`.
  - The per-host cap counts active workers (starting or running), not open ones.
  - A `Start` has `id`, `token` (`next_token + k` for the k-th start), `host` (the spec host's text) and `base` (the
    branch, or the branch of the `After` item, which must be known).
- `Why::text`: `waits for the person's approval`, `held`, `paused`, `active slots full`, `open slots full`,
  `host H full`, `R full`, `no resource R is configured`, `needs N R of a capacity of C`, `hourly start budget spent`,
  `base @qN has no branch yet`.
- `never_starts(state, limits, item)` is `Some` only for a ready item that can never start: an unknown resource, a need
  above capacity, or a base item that is final with no branch (or missing). Else `None`.

### `crates/haetty-orch/src/reconcile.rs`

Maps what the caller saw of each worker to `Observed` ops. Pure; the caller gathers `Seen`.

- API: `status_for(item, worker, limits, now)`, `observe(state, seen, limits, now)`,
  `recover(state, seen, limits, now)`.
- `status_for` returns `None` when nothing changes, including when the target equals the current status. Pending,
  ready, done and cancelled items never change.
- A live worker maps by its word: `running`, `background`, `asks`, `held`, `blocked`, `needs_review` to the same status;
  `verified` to done when accept is `auto`, else `needs_review`; `no_report` to `no_report` when `turns > 0`, else
  `no_turn_yet`.
- A starting item with `no_report` and no turn stays starting until `now >= since_ms + start_grace_ms`.
- `Gone` or `NoRecord` give `lost`, with two exceptions: a stopped item stays as it is, and a starting item without a
  task stays starting (the runner is still creating the worker; it journals `started` or `start_refused` next). A
  starting item with a task becomes `lost`. `observe` has no timeout for the stay-starting case.
- A stopped item with a live worker maps by the normal rules (a restored tab leaves `lost`).
- `observe` and `recover` return one `Observed` per changed item, in id order, with `at_ms = now`. The first `Seen` of
  an id wins; ids not in the state are ignored.
- `recover` is `observe` for the first tick after a restart, with no grace (a starting item with `no_report` and no
  turn stays starting): starting + `NoRecord` + no task gives ready (the crash came before the worker was created),
  or `gave_up` when `attempts >= limits.max_attempts`; starting + `Gone` gives `lost`. It never emits `Starting`.
  Skipped items are never observed.
- Caller: before `recover`, journal `started` from the task record for every starting item that has no task and whose
  record exists. Otherwise the item gets no branch and a `@qN` dependent ends up listed as `cannot_start`. The OQ1
  runner finds the record by its title `qN: ...` and its `created_ms` (`orchrun::adoptions`), at every look.

### `crates/haetty-orch/src/decide.rs`

What waits for the person, as a list. Only what the person can move is listed.

- API: `list(state, limits, now)` (`now` is unused), `action_for(status)`, `Decision`, and the constants `STUCK_DEP`,
  `PAUSED`, `OPEN_FULL`, `CANNOT_START`, `APPROVE` with `STUCK_DEP_ACTION`, `PAUSED_ACTION`, `OPEN_FULL_ACTION`,
  `CANNOT_START_ACTION`, `APPROVE_ACTION` (`approve it: haetty orch show qN, then haetty orch approve qN --seen VERSION`; the CLI puts the
  item id in place of every `qN`; `VERSION` stays a word, so the person reads `show` first).
- `Decision { item: Option<ItemId>, what, since_ms, action, detail }`. `what` is a status word or one of the constants.
- Entries:
  - every waiting or stopped item: `what` = the status word, `action` = `action_for(status)`, `detail` = the title
    (for `start_refused` and `gave_up`, the `why`; `gave_up`'s action is
    `cancel, skip, or raise orch-max-attempts and requeue`);
  - `approve`: every item that is not final and not approved. `since_ms` = `added_ms`, detail = the title. It may sit
    next to a `stuck_dep` entry for the same item. Held items are never listed;
  - `stuck_dep`: a pending item with a direct dep that is cancelled or stopped (a skipped dep counts as done). Detail
    `after q3 (cancelled), q4 (lost)`.
    `since_ms` is the later of the item's `since_ms` and the earliest `since_ms` of those deps;
  - `cannot_start`: a ready item for which `pick::never_starts` is `Some`. Detail is `Why::text`, or
    `base @qN: qN ended without a branch`. `since_ms` is the item's. Action: `edit its needs or base, or cancel`;
  - `paused`: when the brake has grade person, is a stop (only the person lifts a stop, whoever set it), or was set by a
    tool over MCP (`by` begins with `OUTSIDE`, `mcp-`; item 221). No item.
    Detail `by: reason`, or `by` when the reason is empty. A plan brake of the command line is not listed;
  - `open_full`: ready items exist, `open >= limits.open`, and every open item is waiting. No item. Detail
    `N of M open slots wait for you; K ready`. Action: `act on a waiting item to free a slot`.
- `action_for(status).is_some()` holds exactly when `status.for_person()`.
- Order: entries with an item by `(since_ms, id)`, then entries without an item by `(since_ms, what)`.
- Limit: an item that is ready and held back only by full slots, budget or a brake is not a decision.

### `crates/haetty-orch/src/events.rs`

The event lines of each op, for `<dir>/events.log` (written by `cell::Cell::write`, read by `haetty orch log`; the
daemon's own event log does not get them). It reads two states and the op.

- API: `Event { kind, item, fields }`, `Event::field(key)`, `of(before, op, after)`, `line(event)`.
- `of` returns the op's own event first, then one `orch_status` (`from`, `to` words) for every item whose status
  changed: the op's item first, then the others by id. `observed` has no event of its own. An added item gets no
  `orch_status`.
- Kinds and fields:
  - `orch_added`: `after` (count), `needs` (`heavy:1,gpu:2`), `priority`, `start`, `accept`, `grade`;
  - `orch_edited`: the same without `grade`, then `version` (the item's version after the edit);
  - `orch_approved`: `version` (the op's `seen`; for an old line without it, the item's version);
  - `orch_cancelled`, `orch_accepted`, `orch_skipped`: none;
  - `orch_requeued`: `max_attempts`, `attempts` (before the requeue);
  - `orch_held`, `orch_unheld`: `grade`;
  - `orch_paused`: `grade`, `stop` (`true` or `false`; the reason text is never written), no item;
  - `orch_resumed`: `grade`, no item;
  - `orch_start`: `token`, `host`, `attempt`;
  - `orch_started`: `token`, `task`;
  - `orch_start_refused`: `token`;
  - `orch_lease`: `lease`, `resource`, `units`, with the lease's item;
  - `orch_release`: `lease`, with the item from `before.leases` (none when the lease had none or is unknown);
  - `orch_status`: `from`, `to`.
- Line format: `kind`, TAB, the item id (empty when none), then TAB `key=value` for each field. Backslash, tab, newline
  and carriage return in a value become `\\`, `\t`, `\n`, `\r`. Example: the `orch_paused` of `haetty orch stop`
  is `orch_paused<TAB><TAB>grade=person<TAB>stop=true`. `cell.rs` puts `seq<TAB>ms<TAB>` in front.
- Privacy: titles, briefs, repos, branches, reasons and `why` never appear. Values are ids, words, counts, numbers or
  names that pass `check_name`.

### `crates/haetty-orch/src/peek.rs`

Reading the queue for someone who only looks (the window, `haetty mcp --orch`): no lock, no folder made, no file moved.

- `read(dir)`: the state; a folder that does not exist is an empty queue. Tries `TRIES` (20) times, `PAUSE` (10 ms)
  apart. `once(dir)`: one try, `None` when the files changed meanwhile (the window's own thread uses this). `Fault::NotRead` is a
  file that could not be opened, `Fault::Damaged` one whose content is wrong.
- `mark(dir)`: time and size of the snapshot and the journal. Equal before and after a read means that no compaction came
  between the two files.
- A torn end or a damaged last line of the journal is left out, as in `store::read`. Any other damage is an error, where
  `store::read` goes on with what came before it and keeps a copy.

### `crates/haetty-orch/src/store.rs`

The queue directory: a snapshot, a journal of ops since the snapshot, and a lock. With `cell.rs`, the only file in the
crate that writes to the disk (`peek.rs` only reads); callers use `cell.rs`, not these functions.

- Constants: `FORMAT` 2 (the format written; 2 since waiting item 56, for `version`), `FIRST_FORMAT` 1 (the oldest
  format read), `SNAPSHOT` `queue.json`, `JOURNAL` `journal`, `LOCK` `lock`, `HOLDER` `lock.pid`,
  `READ_STOPPED` (the words of the note for a read that stopped at a damaged line), `SNAPSHOT_BAD` `queue.json.bad`,
  `JOURNAL_BAD` `journal.bad`, `BAD_KEPT` 100.
- API: `encode_state`, `decode_state`, `encode_op`, `decode_op`, `read`, `Loaded`, `load`, `append`, `compact`, `lock`, `held`, `Lock`
  (`path()`; dropping it releases the lock).
- Errors are plain text: `<path>: <io error>`.

Snapshot `queue.json` (one JSON object on one line, written whole):
- `format` (2; 1 is read too), `seq`, `next_id`, `next_token`, `next_lease`, `brake` (null or `grade`, `by`, `reason`, `at_ms`),
  `leases` (`id`, `resource`, `units`, `item` or null, `pid`, `since_ms`), `starts_ms` (list), `items`.
- Each item: `id` (`"q3"`), `spec`, `by`, `by_grade`, `status` (the word), `added_ms`, `since_ms`, `attempts`, `token`,
  `task`, `branch`, `host_used` (these four null when unset), `why`, `approved` (missing reads as true), `held` (null
  or a grade word; missing reads as null), `version` (a whole number, required in format 2; in format 1 missing or
  null reads as 1; anything that is not a number is refused like the other members).
- `spec`: `title`, `brief`, `brief_text` (missing reads as empty), `repo`, `base` (branch or `@qN`), `host` (`local`
  or a name), `after` (list of `"qN"`), `needs` (list of `resource`, `units`), `priority`, `accept`, `start`.
- Numbers are whole, from 0 to 2^53 (`priority` is a 32-bit signed whole number; ids, units and pid fit 32 bits).
  Unknown members are ignored. A missing required member, a wrong type or an unknown word fails with a text such as
  `items[2]: spec: missing title`.
- Decoding checks the format of the data, not the rules of the queue.

Journal `journal` (one JSON object per line, ending in a newline):
- Every line has `seq` (the `seq` the state has after the op), `op` (the kind word) and `at_ms`.
- Other members by kind: `add` `id`, `spec`, `by`, `grade`; `edit` `id`, `spec`; `cancel`, `accept`, `skip` `id`;
  `approve` `id` and `seen` (written only when present; a line without it, written before waiting item 56 was built,
  reads as `seen` `None`, which a replay applies); `requeue` `id`, `max_attempts` (a line without it reads as no limit, which is what it did when written);
  `hold`, `unhold` `id`, `grade`;
  `pause` `grade`, `by`, `reason`; `resume` `grade`; `starting` `id`, `token`, `host`; `started` `id`, `token`, `task`,
  `branch`; `start_refused` `id`, `token`, `why`; `observed` `id`, `status`; `take` `lease`, `resource`, `units`, `item`
  (or null), `pid`; `give` `lease`.

`read(dir)` returns `Loaded { state, ops, notes, current }`; `current` is true when the snapshot was read and is in
`FORMAT` (false when it is missing, in format 1, or moved aside as damaged); `cell::Cell::write` uses it (test:
`a_format_1_snapshot_loads_and_counts_as_not_current_while_this_format_does`). `load(dir)` is `read` without
`current` and returns `(state, ops, notes)`:
- A missing snapshot is the empty state; a missing journal is no ops. It creates nothing.
- Journal ops with `seq` at or below the snapshot's `seq` are skipped. The rest come back in file order. `load` does not
  apply them: the caller runs `queue::replay` on the state and adds its notes to the load notes.
- `Err` leaves the files as they are: a snapshot or journal that cannot be read (an I/O error other than not found),
  and a snapshot whose `format` is a number outside 1 to 2 (`... is in format N, which this build does not read ...`).
  After an `Err` the caller must neither compact nor append.
- A snapshot that is damaged otherwise (not UTF-8, not JSON, a member missing or wrong) is moved to `queue.json.bad`, or
  to the first free of `queue.json.bad.1` ... `.99`, or to the one that already holds the same bytes, or (when all 100
  are taken) over the last one. The load goes on from an empty state and says so in a note.
- Journal damage:
  - a damaged last line, or an incomplete tail without a newline (a torn write), is dropped with a note;
  - a damaged line before the last stops the read there; the lines after it are not read, a copy of the journal is
    kept as `journal.bad` (same numbering), and a note says how many lines were not read. The note contains
    `READ_STOPPED`, and `cell::Cell::write` refuses every write while it is there.
- Blank lines are ignored.

`append(dir, seq, op)`:
- Creates the directory. Cuts a torn tail and a damaged last line first. Writes one line, flushes it to disk, and syncs
  the directory when it created the file. It does not compare `seq` with anything; pass `state.seq + 1`.
- A damaged line in the middle is not removed by `append`. That is why the start-up order below ends in `compact`.

`compact(dir, state)`: writes `queue.json.tmp<pid>`, flushes it, renames it over `queue.json`, syncs the directory, then
empties the journal. A crash between the two steps is safe: the old journal lines are at or below the new `seq` and
`load` skips them. A failed write or rename returns `Err` and leaves the journal as it was.

`lock(dir, now_ms)`:
- Takes an OS lock on the `lock` file of the directory (flock on Linux, LockFileEx on Windows) and holds it as long as
  the `Lock` lives. A crashed holder frees it at once; a live holder is never broken. There is no staleness timeout.
- While held, the separate file `lock.pid` reads `<pid> <now_ms>`; the locked file itself is never read, because on
  Windows another handle cannot read a file under LockFileEx. Dropping the `Lock` empties `lock.pid` and then unlocks;
  both files stay.
- Busy: `Err("busy (pid 1234)")`, or `busy (pid unknown)` when `lock.pid` cannot be read or parsed (for a moment, right
  after another holder took the lock).
- `held(dir)` probes the lock without keeping it: `None` when nobody holds it (it takes and drops it at once),
  `Some(pid)` when someone does (`Some(None)` when the pid cannot be read). A `lock.pid` left by a crashed holder is no
  holder.
- It is the single-writer lock: hold it from `load` until the process stops writing, and around check, append and apply
  for any writer. In the app `cell::Cell` holds it for each read and write, and for the runner's own lock in
  `<dir>/runner`.

Start-up order for a writer, so that damage never hides later appends:
1. `lock`
2. `load` (stop on `Err`)
3. `queue::replay`
4. `compact`

`cell.rs` takes the other way out: it never compacts past a damaged middle line, it refuses every write while the
load note says the read stopped there (`READ_STOPPED`), until the person repairs or removes the line.

Windows:
- Syncing the directory after a rename or the creation of the journal does nothing there (`File::open` on a directory
  fails), so the durability of the rename itself is weaker than on Linux.
- Renaming over `queue.json` fails while another process has the file open without delete sharing. `compact` then
  returns `Err` and leaves the journal; retry at the next compaction.

### `crates/haetty-orch/src/step.rs`

One runner tick as a list of ops: what the runner proposes now. Pure.

- API: `step(state, limits, seen, alive, now) -> Vec<Op>`. `alive(pid)` says whether a lease holder still runs.
- It works on a scratch clone of `state`, in this order:
  1. `reconcile::observe`, each op applied to the scratch copy;
  2. `slots::reclaim` on the result, applied;
  3. `pick::next` on the result, each start turned into `Op::Starting { id, token, host, at_ms: now }` and applied.
- The ops come back in that order: `Observed` by id, then `Give` by lease id, then `Starting` in pick order. Every
  returned op applies cleanly, in order, to `state`. An op that the queue refuses is left out; a refused `Starting`
  drops
  the rest. This should never happen.
- Because each op is applied before the next stage:
  - an observation that frees an active slot (background, waiting, done) lets a ready item start in the same step;
  - an observation to done releases dependents, which can start in the same step;
  - a reclaimed lease frees its resource for a start in the same step;
  - with a brake set, observations and reclaims still come but nothing starts.
- `step` does not create workers, does not write files and does not journal.

The caller's loop, once per tick:
1. Gather `seen` for every started, non-final item: the worker of its task record, `NoRecord` when there is no record
   (the OQ1 runner: `orchrun::seen`).
2. `ops = step(...)`. For each op in order: `queue::check(Actor::Runner)`, `store::append(state.seq + 1)`,
   `queue::apply`.
3. For each `Starting`, once it is durable: resolve the base (a `Base::Branch` text, or `state.item(q).branch` for
   `After(q)`, which `pick` guarantees is known), create the worker, then journal `started` (task, branch) or
   `start_refused` (why). Do not create the worker before the `Starting` line is on disk.
4. After a `start_refused`, call `step` again in the same tick. Otherwise the freed slot idles until the next tick.
   The OQ1 runner does not: its slot waits for the next look, 2 s later.
5. On recovery (restart): `lock`, `load`, `replay`, journal `started` from the task record for every starting item
   without a task whose record exists, then `reconcile::recover` (its ops are `Observed` only), then the normal loop.
   `cell::Cell::write` compacts once the journal passes 1000 lines.
- Client ops (add, edit, cancel, accept, requeue, approve, hold, unhold, skip, pause, resume, take, give) go through
  `check` with the sender's `Actor`, then `apply` and `append`, the same way (`cell::Cell::write`). Time is whatever
  the caller passes; nothing checks that `at_ms` does not go back.

### `crates/haetty-orch/tests/sim.rs`

A simulation of a whole queue through the public API only: a fake world (workers with scripts), a fake person, the real
journal on disk and the loop above. Fourteen tests; they print nothing. Items an LLM (grade plan) adds are approved by
the fake person (with the version it reads, `seen`) at tick 0 unless a plan says otherwise, so the first eight scenarios behave as in OQ0.

- Run directories come from `haetty_testkit::run_dir` (so `HAETTY_TEST_TMP` applies). A test takes 0.7 to 30 s, mostly
  disk flushes. One tick is 1000 ms of logical time.
- Fake worker phases: work (n ticks), check (takes a `heavy` lease with `slots::take`, gives it back or dies holding
  it), ask, held, verified, blocked, no_report, gone. An attempt can also be refused.
- Fake person: answers asks and starts held items after a delay, accepts `needs_review` and `no_report` items after 2
  ticks, requeues stopped items after 2 ticks, cancels blocked items after 3 ticks, pauses and resumes on request.
- Checked after every tick:
  - at most one live worker per item;
  - with a brake: no starts, every candidate held back as `Paused`, and `decide::list` has `paused`;
  - without a brake and with a free active slot: no ready item could start alone, `pick::next` on the post-step state
    gives no start, and every held-back reason matches the state (budget spent, open full, resource does not fit, base
    unknown; `ActiveFull`, `Paused` and `HostFull` fail the test);
  - at every `Starting`: all deps are done, active, open, the hourly budget and each resource are within limits, and
    the item has started at most 1 + requeues + recovery-readied times.
- Checked at the end of a run: the journal replays to exactly the in-memory state with no notes and `seq` equals the
  journal length; every item is done, cancelled or listed by `decide::list`; workers created per item are at most
  1 + requeues.
- Tests:
  - `ten_items_keep_every_free_active_slot_busy_and_end_done_or_cancelled`: ten items (a chain with `@q1` base, a
    diamond with heavy needs, asks, held, blocked, refused, lost, no_report, a dying lease holder). All end done except
    the cancelled one; every status word is seen; one step starts an item right after an observation freed its slot; one
    starts a later item past a held one (backfill); the dead pid's lease is given back.
  - `the_same_run_twice_writes_the_same_journal`: journal bytes, final state and trace are identical across two runs.
  - `a_crash_before_the_worker_is_created_makes_the_item_ready_and_it_starts_once`: recovery gives exactly
    `Observed ready`; the item starts again once.
  - `a_crash_after_the_worker_is_created_keeps_that_worker_and_records_its_task_on_recovery`: no second worker; the
    `@qN` dependent gets the right base.
  - `a_worker_lost_during_the_crash_ends_lost_until_the_person_requeues_it`.
  - `crashes_after_any_journal_line_or_between_ticks_end_like_the_run_without_them`: crashes after chosen runner journal
    lines and at chosen ticks, alone and combined.
  - `a_brake_stops_every_start_until_resume_while_running_workers_go_on`: no `Starting` while paused; running workers
    advance and are observed; starts resume at the resume tick.
  - `a_worker_waiting_for_its_commit_check_lets_the_next_ready_feature_start_in_the_same_step`: a six-item walk with
    limits per hour 12; asserts the ops of chosen ticks, the lease holders, the held-back reasons, a crash before the
    worker is created, and that the event lines show no title, brief, repo, `main` or task branch.
  - `an_item_the_llm_added_waits_for_the_persons_approval_and_is_listed_until_then`.
  - `a_skip_releases_its_dependents_at_once_and_the_skipped_worker_goes_on`.
  - `a_hold_keeps_one_item_back_while_the_rest_of_the_queue_moves`.
  - `an_item_whose_worker_is_lost_three_times_gives_up_and_never_starts_a_fourth_time` (it ends with a skip).
  - `a_third_start_cut_short_by_a_crash_gives_up_on_recovery_instead_of_starting_again`.
  - `a_stop_holds_every_start_until_the_person_resumes_and_the_plan_cannot_lift_it`.
- The runner rules the simulation depends on are the ones listed under `step.rs`: step again after a refused start, and
  journal `started` from the daemon's record before `reconcile::recover`.
