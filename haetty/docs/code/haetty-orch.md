## haetty-orch

The orchestration layer's core (stage OQ0, 2026-12-25; `docs/design/22-orchestration-layer.md`): a durable queue of
tasks
with dependencies, slots, a deterministic choice of what starts next, decisions for the person, events, and recovery.
The crate is pure. It has no clock (every function takes `now` in milliseconds), no threads and no daemon. Only
`store.rs` touches files. Nothing in the app uses the crate yet. It depends on `haetty-json` only.

### `crates/haetty-orch/src/lib.rs`

Declares the public modules `decide`, `events`, `model`, `pick`, `queue`, `reconcile`, `slots`, `step` and `store`.

- Dev-dependency: `haetty-testkit` (for `crates/haetty-orch/tests/sim.rs`).
- Data flow: a caller builds ops, `queue::check` them, `store::append` them, `queue::apply` them. `step::step` proposes
  the runner's own ops. `decide::list` and `events::of` only read.

### `crates/haetty-orch/src/model.rs`

The data types and the counting queries. No rules live here except what a status counts as.

- `Ms` is `u64` milliseconds. `HOUR_MS` is 3 600 000.
- `ItemId(u32)` prints as `qN`. `ItemId::parse` takes `q` and then digits with no leading zero and a value above 0.
- `Grade` is ordered `Observe < Propose < Plan < Person`. Words: `observe`, `propose`, `plan`, `person`.
- `Actor` is `Runner` or `Client { grade, name }`. `Actor::person()` is a client of grade person named `person`.
- `Spec` is the part the sender writes: `title`, `brief`, `repo`, `base`, `host`, `after`, `needs`, `priority`,
  `accept`, `start`. `Spec::new(title)` gives base `main`, host local, no deps, no needs, priority 0, accept `auto`,
  start `run`.
- `Base` is `Branch(text)` or `After(qN)`; its text is the branch or `@qN`. `Base::parse` refuses the empty text.
- `Host` is `Local` or `Named(text)`; the text of `Local` is `local`. `Host::parse` refuses the empty text.
- `Accept` is `auto` or `review`. `StartMode` is `run` or `held`. All words round-trip through `word` and `parse`.
- `Status` has 15 words: `pending`, `ready`, `starting`, `running`, `background`, `asks`, `held`, `no_turn_yet`,
  `blocked`, `needs_review`, `no_report`, `start_refused`, `lost`, `done`, `cancelled`. `Status::ALL` lists them.
  - `Waiting(Wait)` covers `asks`, `held`, `no_turn_yet`, `blocked`, `needs_review`, `no_report`.
  - `Stopped(Stop)` covers `start_refused` and `lost`.
  - `is_final`: done, cancelled.
  - `holds_active`: starting, running.
  - `holds_open`: starting, running, background and every waiting status.
  - `holds_needs`: starting, running, background and `asks`.
  - `for_person`: every waiting and stopped status.
- `Item` is the spec plus `by`, `by_grade`, `status`, `added_ms`, `since_ms` (set by every status change),
  `attempts`, `token`, `task`, `branch`, `host_used` and `why` (free text, empty when unused).
- `State` holds `items` (in id order), `next_id`, `next_token`, `next_lease`, `brake`, `leases`, `starts_ms` and `seq`
  (the number of ops applied). `State::default()` is the empty queue.
- Queries on `State`:
  - `item`, `item_mut`, `deps_done` (true for an empty `after`).
  - `active(host)` and `open(host)` count items. With a host they count items whose `host_used`, or else spec host,
    is that host.
  - `used(resource)` adds the needs of every item that `holds_needs`, plus all lease units of that resource.
  - `starts_within_hour(now)` counts starts with `t + HOUR_MS > now`.
- `Brake` is `grade`, `by`, `reason`, `at_ms`. `Lease` is `id`, `resource`, `units`, `item`, `pid`, `since_ms`.
- `Limits` and its default: `active` 3, `open` 6, `per_hour` 12, `resources` `[("heavy", 2)]`, `hosts` empty,
  `start_grace_ms` 120 000. `capacity(resource)` and `host_cap(host)` look the names up. A host with no entry has no
  cap.
- `Op` has 13 variants with the words `add`, `edit`, `cancel`, `accept`, `requeue`, `pause`, `resume`, `starting`,
  `started`, `start_refused`, `observed`, `take`, `give`. `Op::kind`, `Op::at_ms` and `Op::item` read them. `item` is
  `None` for pause, resume and give, and the lease's item (may be none) for take.
- `Seen { id, worker }` is what the caller observed. `Worker` is `NoRecord` (the daemon has no record of the start
  token), `Gone` (the worker is dead) or `Alive { word, turns }`. `Word` is one of `running`, `verified`, `blocked`,
  `needs_review`, `no_report`, `background`, `asks`, `held`.

### `crates/haetty-orch/src/queue.rs`

The only code that changes a `State`: authority, validity and effects of every op.

- API: `check(actor, state, op)`, `apply(state, op)`, `replay(state, ops)`, `check_name(what, name)`, `NAME_MAX` (64).
- `check` is authority and then validity. It changes nothing.
- `apply` is validity and then effect, and then `seq += 1`. It never checks authority. A refused `apply` leaves the
  `State` untouched, `seq` included.
- `replay` applies each op and skips the refused ones. Notes: `skipped <kind> qN: <error>`,
  `skipped give lease N: <error>`, `skipped <kind>: <error>`.
- Callers: a client op goes `check(actor)`, `store::append`, `apply`. A runner op goes the same way with
  `Actor::Runner`.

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
- Plan may also `edit`, `requeue`, `accept` and `cancel` its own items, `resume` a brake of grade plan or lower, `take`
  and `give`. Text for a refused grade: `grade G may not <kind>`.
- Below Person, `accept` of an item with accept `review` is refused (`qN waits for the person's review`), and an `edit`
  may not turn `review` into `auto` (`qN waits for the person's review; only the person may drop it`).
- Person may do every client op.

Validity (the same for every sender).
- `add`: the id must be `q(next_id+1)`; then the spec rules below.
- Spec rules, in this order:
  - the trimmed title is not empty;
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
- `requeue`: only from a stopped status.
- `pause`: refused while a brake of a higher grade is set. An equal or lower brake is replaced.
- `resume`: needs a brake, and a grade at least the brake's.
- `starting`: the item is ready, no brake is set, the token is `next_token+1`, and the host passes `check_name`.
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
- `add`: ready or pending by deps; `next_id` moves up. `edit` replaces the spec.
- `accept` and `observed` to done: the item is done, and every pending item whose deps are now all done becomes ready.
- `cancel`: cancelled. If the item held an open slot, `why` becomes
  `cancelled while <word>: the worker goes on; close it yourself`. The crate never closes a worker.
- `requeue`: ready or pending by deps; `token`, `task`, `branch`, `host_used` and `why` are cleared; `attempts` stays.
- `starting`: status, `token`, `host_used`, `attempts + 1`, `next_token`; `starts_ms` is pruned to the last hour and
  gets
  `at_ms`.
- `started`: records `task` and `branch`; the status stays starting.
- `start_refused`: stopped (`start_refused`) with `why`.
- Cancel while starting: the runner still journals `started` or `start_refused` for that token. `started` records the
  task and branch on the cancelled item so the person can find the worker. `start_refused` sets `why` to
  `cancelled while starting; the start was refused: <why>`.
- `observed` to ready: start fields are cleared (`token`, `task`, `branch`, `host_used`), `attempts` stays, the status
  is
  recomputed. `next_token` is not rolled back.
- `pause` and `resume` set and clear the brake. `take` and `give` add and remove a lease.

### `crates/haetty-orch/src/slots.rs`

Resource accounting for needs and leases. A lease is a counted claim on a resource held by a process
(`haetty slot run`).

- API: `fits`, `take`, `give`, `reclaim`, `holders`. `pub(crate) totals` is used by `pick`.
- `fits(state, limits, needs)`: needs of one resource are added up first. A resource not in `limits` gives
  `unknown resource X`. Use counts item needs (see `holds_needs`) plus leases.
- Refusal text: `heavy: 2 of 2 in use (q3, pid 4242 (q1))`. When the resource has room but the ask is larger,
  `, N wanted`
  is appended.
- `take(state, limits, resource, units, item, pid, now)` returns `Op::Take` with lease `next_lease+1`. It refuses what
  `queue` refuses (units 0, bad name, missing item) and what does not fit. The op passes `check` for a Plan client or
  the runner with the same texts.
- `give(state, lease, now)` returns `Op::Give` or `lease N: no such lease`.
- `reclaim(state, alive, now)` returns one `Give` per lease whose pid `alive` denies, in lease order.
- `holders(state, resource)`: `qN` of items that hold needs of it, by id, then `pid P (qN)` or `pid P` by lease id.
- Limit: an item that has `needs heavy` and also runs its check under `haetty slot run heavy` counts twice. With
  heavy = 2, two such items can wait on each other's checks for ever. Use one or the other.

### `crates/haetty-orch/src/pick.rs`

The deterministic choice of what starts next. It reads and returns; it changes nothing.

- API: `candidates`, `next`, `never_starts`, `Why` with `text`, `Start`, `Choice`.
- `candidates(state)`: ready items by priority (highest first), then `added_ms`, then id.
- `next(state, limits, now)` returns `Choice { starts, held_back }`.
  - With a brake, there are no starts and every candidate is held back as `Paused`.
  - Otherwise the walk goes in candidate order and goes on after a hold (backfill). Counters (hour budget, active, open,
    per host, per resource) start from the state and grow with each chosen start.
  - Reasons are tried in this order: `Budget`, `ActiveFull`, `OpenFull`, `HostFull` (only for a host with a cap in
    `limits.hosts`), `UnknownResource`, `OverCapacity`, `Resource`, `BaseUnknown`.
  - The per-host cap counts active workers (starting or running), not open ones.
  - A `Start` has `id`, `token` (`next_token + k` for the k-th start), `host` (the spec host's text) and `base` (the
    branch, or the branch of the `After` item, which must be known).
- `Why::text`: `paused`, `active slots full`, `open slots full`, `host H full`, `R full`,
  `no resource R is configured`, `needs N R of a capacity of C`, `hourly start budget spent`,
  `base @qN has no branch yet`.
- `never_starts(state, limits, item)` is `Some` only for a ready item that can never start: an unknown resource, a need
  above capacity, or a base item that is final with no branch (or missing). Else `None`.

### `crates/haetty-orch/src/reconcile.rs`

Maps what the caller saw of each worker to `Observed` ops. Pure; the caller gathers `Seen`.

- API: `status_for(item, worker, limits, now)`, `observe(state, seen, limits, now)`, `recover(state, seen, now)`.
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
  an
  id wins; ids not in the state are ignored.
- `recover` is `observe` for the first tick after a restart, with no grace (a starting item with `no_report` and no
  turn stays starting): starting + `NoRecord` + no task gives ready (the crash came before the worker was created);
  starting + `Gone` gives `lost`. It never emits `Starting`.
- Caller: before `recover`, journal `started` from the daemon's task record, found by the item's token, for every
  starting item that has no task and whose worker exists. Otherwise the item gets no branch and a `@qN` dependent ends
  up
  listed as `cannot_start`.

### `crates/haetty-orch/src/decide.rs`

What waits for the person, as a list. Only what the person can move is listed.

- API: `list(state, limits, now)` (`now` is unused), `action_for(status)`, `Decision`, and the constants `STUCK_DEP`,
  `PAUSED`, `OPEN_FULL`, `CANNOT_START` with `STUCK_DEP_ACTION`, `PAUSED_ACTION`, `OPEN_FULL_ACTION`,
  `CANNOT_START_ACTION`.
- `Decision { item: Option<ItemId>, what, since_ms, action, detail }`. `what` is a status word or one of the constants.
- Entries:
  - every waiting or stopped item: `what` = the status word, `action` = `action_for(status)`, `detail` = the title
    (for `start_refused`, the `why`);
  - `stuck_dep`: a pending item with a direct dep that is cancelled or stopped. Detail
    `after q3 (cancelled), q4 (lost)`.
    `since_ms` is the later of the item's `since_ms` and the earliest `since_ms` of those deps;
  - `cannot_start`: a ready item for which `pick::never_starts` is `Some`. Detail is `Why::text`, or
    `base @qN: qN ended without a branch`. `since_ms` is the item's. Action: `edit its needs or base, or cancel`;
  - `paused`: only when the brake has grade person. No item. Detail `by: reason`, or `by` when the reason is empty. A
    plan
    or propose brake is not listed;
  - `open_full`: ready items exist, `open >= limits.open`, and every open item is waiting. No item. Detail
    `N of M open slots wait for you; K ready`. Action: `act on a waiting item to free a slot`.
- `action_for(status).is_some()` holds exactly when `status.for_person()`.
- Order: entries with an item by `(since_ms, id)`, then entries without an item by `(since_ms, what)`.
- Limit: an item that is ready and held back only by full slots, budget or a brake is not a decision.

### `crates/haetty-orch/src/events.rs`

The event lines the daemon's event log can take for each op. It reads two states and the op.

- API: `Event { kind, item, fields }`, `Event::field(key)`, `of(before, op, after)`, `line(event)`.
- `of` returns the op's own event first, then one `orch_status` (`from`, `to` words) for every item whose status
  changed: the op's item first, then the others by id. `observed` has no event of its own. An added item gets no
  `orch_status`.
- Kinds and fields:
  - `orch_added`: `after` (count), `needs` (`heavy:1,gpu:2`), `priority`, `start`, `accept`, `grade`;
  - `orch_edited`: the same without `grade`;
  - `orch_cancelled`, `orch_accepted`, `orch_requeued`: none;
  - `orch_paused`, `orch_resumed`: `grade`, no item;
  - `orch_start`: `token`, `host`, `attempt`;
  - `orch_started`: `token`, `task`;
  - `orch_start_refused`: `token`;
  - `orch_lease`: `lease`, `resource`, `units`, with the lease's item;
  - `orch_release`: `lease`, with the item from `before.leases` (none when the lease had none or is unknown);
  - `orch_status`: `from`, `to`.
- Line format: `kind`, TAB, the item id (empty when none), then TAB `key=value` for each field. Backslash, tab, newline
  and
  carriage return in a value become `\\`, `\t`, `\n`, `\r`. Example: `orch_paused` with no item is
  `orch_paused<TAB><TAB>grade=person`.
- Privacy: titles, briefs, repos, branches, reasons and `why` never appear. Values are ids, words, counts, numbers or
  names that pass `check_name`.

### `crates/haetty-orch/src/store.rs`

The queue directory: a snapshot, a journal of ops since the snapshot, and a lock. The only file in the crate that
touches the disk.

- Constants: `FORMAT` 1, `SNAPSHOT` `queue.json`, `JOURNAL` `journal`, `LOCK` `lock`, `SNAPSHOT_BAD` `queue.json.bad`,
  `JOURNAL_BAD` `journal.bad`, `BAD_KEPT` 100.
- API: `encode_state`, `decode_state`, `encode_op`, `decode_op`, `load`, `append`, `compact`, `lock`, `Lock`
  (`path()`; dropping it releases the lock).
- Errors are plain text: `<path>: <io error>`.

Snapshot `queue.json` (one JSON object on one line, written whole):
- `format` (1), `seq`, `next_id`, `next_token`, `next_lease`, `brake` (null or `grade`, `by`, `reason`, `at_ms`),
  `leases` (`id`, `resource`, `units`, `item` or null, `pid`, `since_ms`), `starts_ms` (list), `items`.
- Each item: `id` (`"q3"`), `spec`, `by`, `by_grade`, `status` (the word), `added_ms`, `since_ms`, `attempts`, `token`,
  `task`, `branch`, `host_used` (these four null when unset), `why`.
- `spec`: `title`, `brief`, `repo`, `base` (branch or `@qN`), `host` (`local` or a name), `after` (list of `"qN"`),
  `needs` (list of `resource`, `units`), `priority`, `accept`, `start`.
- Numbers are whole, from 0 to 2^53 (`priority` is a 32-bit signed whole number; ids, units and pid fit 32 bits).
  Unknown members are ignored. A missing required member, a wrong type or an unknown word fails with a text such as
  `items[2]: spec: missing title`.
- Decoding checks the format of the data, not the rules of the queue.

Journal `journal` (one JSON object per line, ending in a newline):
- Every line has `seq` (the `seq` the state has after the op), `op` (the kind word) and `at_ms`.
- Other members by kind: `add` `id`, `spec`, `by`, `grade`; `edit` `id`, `spec`; `cancel`, `accept`, `requeue` `id`;
  `pause` `grade`, `by`, `reason`; `resume` `grade`; `starting` `id`, `token`, `host`; `started` `id`, `token`, `task`,
  `branch`; `start_refused` `id`, `token`, `why`; `observed` `id`, `status`; `take` `lease`, `resource`, `units`, `item`
  (or null), `pid`; `give` `lease`.

`load(dir)` returns `(state, ops, notes)`:
- A missing snapshot is the empty state; a missing journal is no ops. It creates nothing.
- Journal ops with `seq` at or below the snapshot's `seq` are skipped. The rest come back in file order. `load` does not
  apply them: the caller runs `queue::replay` on the state and adds its notes to the load notes.
- `Err` leaves the files as they are: a snapshot or journal that cannot be read (an I/O error other than not found), and
  a
  snapshot whose `format` is another number than 1 (`... is in format N, which this build does not read ...`). After an
  `Err` the caller must neither compact nor append.
- A snapshot that is damaged otherwise (not UTF-8, not JSON, a member missing or wrong) is moved to `queue.json.bad`, or
  to the first free of `queue.json.bad.1` ... `.99`, or to the one that already holds the same bytes, or (when all 100
  are
  taken) over the last one. The load goes on from an empty state and says so in a note.
- Journal damage:
  - a damaged last line, or an incomplete tail without a newline (a torn write), is dropped with a note;
  - a damaged line before the last stops the read there; the lines after it are not read, a copy of the journal is
    kept as `journal.bad` (same numbering), and a note says how many lines were not read.
- Blank lines are ignored.

`append(dir, seq, op)`:
- Creates the directory. Cuts a torn tail and a damaged last line first. Writes one line, flushes it to disk, and syncs
  the
  directory when it created the file. It does not compare `seq` with anything; pass `state.seq + 1`.
- A damaged line in the middle is not removed by `append`. That is why the start-up order below ends in `compact`.

`compact(dir, state)`: writes `queue.json.tmp<pid>`, flushes it, renames it over `queue.json`, syncs the directory, then
empties the journal. A crash between the two steps is safe: the old journal lines are at or below the new `seq` and
`load` skips them. A failed write or rename returns `Err` and leaves the journal as it was.

`lock(dir, now_ms)`:
- Takes an OS lock on the `lock` file of the directory (flock on Linux, LockFileEx on Windows) and holds it as long as
  the `Lock` lives. A
  crashed holder frees it at once; a live holder is never broken. There is no staleness timeout.
- While held, the file reads `<pid> <now_ms>`. Dropping the `Lock` empties the file and unlocks; the file stays.
- Busy: `Err("busy (pid 1234)")`, or `busy (pid unknown)` when the file cannot be read or parsed (always on Windows,
  where
  a locked file cannot be read).
- It is the single-writer lock: hold it from `load` until the process stops writing, and around check, append and apply
  for any writer. Who holds it in the running app is a phase-2 decision.

Start-up order for a writer, so that damage never hides later appends:
1. `lock`
2. `load` (stop on `Err`)
3. `queue::replay`
4. `compact`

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
1. Gather `seen` for every started, non-final item: the worker found by (item, current token), `NoRecord` when none.
2. `ops = step(...)`. For each op in order: `queue::check(Actor::Runner)`, `store::append(state.seq + 1)`,
   `queue::apply`.
3. For each `Starting`, once it is durable: resolve the base (a `Base::Branch` text, or `state.item(q).branch` for
   `After(q)`, which `pick` guarantees is known), create the worker, then journal `started` (task, branch) or
   `start_refused` (why). Do not create the worker before the `Starting` line is on disk.
4. After a `start_refused`, call `step` again in the same tick. Otherwise the freed slot idles until the next tick.
5. On recovery (restart): `lock`, `load`, `replay`, journal `started` from the daemon's task record for every starting
   item without a task whose worker exists, then `reconcile::recover` (its ops are `Observed` only), then `compact`,
   then
   the normal loop.
- Client ops (add, edit, cancel, accept, requeue, pause, resume) go through `check` with the sender's `Actor`, then
  `append`, then `apply`, the same way. Time is whatever the caller passes; nothing checks that `at_ms` does not go
  back.

### `crates/haetty-orch/tests/sim.rs`

A simulation of a whole queue through the public API only: a fake world (workers with scripts), a fake person, the real
journal on disk and the loop above. Eight tests; they print nothing.

- Run directories come from `haetty_testkit::run_dir` (so `HAETTY_TEST_TMP` applies). A test takes 0.7 to 30 s, mostly
  disk flushes. One tick is 1000 ms of logical time.
- Fake worker phases: work (n ticks), check (takes a `heavy` lease with `slots::take`, gives it back or dies holding
  it),
  ask, held, verified, blocked, no_report, gone. An attempt can also be refused.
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
- The runner rules the simulation depends on are the ones listed under `step.rs`: step again after a refused start, and
  journal `started` from the daemon's record before `reconcile::recover`.
