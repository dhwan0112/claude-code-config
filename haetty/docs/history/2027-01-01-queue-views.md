# 2027-01-01: the work queue in the window and over MCP

Branch `windows/2027-01-01-queue-views`, on `main` `0af678ca`. Design/27 stages OQ3, OQ5 and OQ6, the parts of waiting
items 122, 124 and 127. No protocol change, no protected path, no reference frame.

## Approved

Starting the three items as recommended: the coordinator's item 206, and what the screens show: its item 212. The
questions and answers are in the record `2027-01-01-north-star-sync.md` (branch `windows/2027-01-01-north-star-sync`).
Not approved here: the merge, the DESIGN §2 text, the reference frames. The pictures are candidates.

For the tools that write the coordinator took three choices on the narrower side: only a repository in
`mcp-task-repos`, the brief as text and never as a path, at most 3 proposals of one NAME waiting. This is the
coordinator's provisional choice, the narrower side, reported to the person; it is not the person's answer.

## Reading without the lock

`Cell::read` was made for a command: it makes the folder, waits up to 15 s for the lock, and the store under it moves a
damaged snapshot aside. A window that looks every 2 s, or a tool from outside, must do none of that. `haetty_orch::peek`
reads the two files as they are. A compaction replaces the snapshot and then empties the journal, so a reader between
the two could miss ops; it compares time and size of both files before and after and takes the result only when they are
equal. A test lets a reader run beside a writer that compacts after every write.

## MCP: `haetty mcp --orch NAME`

`orch_list`, `orch_decisions` and `orch_wait`. Choices the recommendation left open, as the plan proposed and the
coordinator agreed: a brief's text and its file's path are not shown (the list names the fields it gives, so a new field
of the command line does not appear by itself); the ssh rule of `--tasks` holds; with `orch = off` each tool refuses. One
server takes `--tasks` or `--orch`, not both: the design does not say, and two servers can be registered.

`orch_add` and `orch_pause`:

- The three narrower choices stand in `mcporchadd.rs`: `mcptask::listed`, the brief's checks, `MAX_PROPOSALS`.
- `mcp-orch.NAME = plan` does not change what an item gets by default: it stays held and for review. It only allows `run`
  and `accept auto` to be asked for. An item of grade plan waits for the approval too.
- The design names one more exception to the read-only test (`orch_add`). There are two, since `orch_pause` writes too.
- No tool lifts a pause, approves or changes the order; a test holds the list of tools and the queue's state to that.
  `priority` is refused, because an approved item with a higher one starts before the person's own (`pick.rs`).
- `needs` takes at most 8 resources in 200 characters. The reading asked for a limit; the 8 is this branch's own number.
  The command line has no such limit.
- `orch_pause` leaves a pause that is there. The queue itself would let a pause of the same grade replace it.

## Choices made in the window

- Workers: an item without a task gets a line only when it needs the person. The words come before the title, as in a
  held worker's line, so that a title from outside cannot pass for them. A click shows the command to use.
- A task's line takes a word of the queue only when the tab cannot know it (`start refused`, `lost`, `gave up`, `no turn
  yet`). The plan said to take the queue's word always. Not done: the queue's state moves only while `haetty orch run`
  runs, so an old `running` would hide what the tab says now.
- Fleet: such an item, a pause of the person's, a stop and full slots are rows of this machine and count in "Waiting for you". An item
  whose task has a row is that row and counts once. A word from the queue that the tab contradicts does not count: an
  item `blocked` in the queue whose worker works again.
- `haetty fleet`, its JSON and the MCP tool `fleet` are unchanged.
- With `orch = off` no file of the queue is opened and both screens are as before.

## Narrower than design/27

Three points, put to the person by the coordinator (its item 216) together with the pictures; not answered when this was
written: two tools write where the read-only test was to get one new exception; `priority` is refused; with grade plan an
item is still held and for review unless asked otherwise, and the approval is needed in every grade.

RULES 181 is the rule for `--orch`. Its number may change at the merge: `windows/2026-12-27-keychain-kc2` uses 181 too.

## Checks

Windows, debug build, on a hidden desktop, on `f6cc960f`: `cargo test -p haetty-gui --tests` 1677 passed, `cargo test -p
haetty-daemon --tests` 254 passed (unit tests included), 0 failed; `cargo clippy --all-targets` without a warning in the
pre-commit hook. `cargo test -p haetty-orch` 280 passed on `74fdd834`; the crate did not change after it. No process was
left and no window was seen on the desktop in use. Only documents changed after these runs.

Not run: Linux (clippy, tests, `tests/orch_queue.rs` there, the reference frames), and a real window on both.

## Known

- `orch = off` hides the queue in the window and over MCP although `haetty orch add` works then.
- A pause by `orch_pause` is not shown in the window: `decide::paused` lists a pause of the person and a stop (design/27).
  Whether it should is asked with the pictures.
- NAME comes from the command that starts the server, so who can change that command gets another NAME's grade, as with
  `--tasks`. `orch_list` shows a registered tool the titles and folders of all items.
- At the sidebar's narrow width the title of a queue line is cut whole.
- The window learns of a change at its next look (2 s), not by an event.
