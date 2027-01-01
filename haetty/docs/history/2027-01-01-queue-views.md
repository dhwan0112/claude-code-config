# 2027-01-01: the work queue in the window and over MCP

Branch `windows/2027-01-01-queue-views`, on `main` `0af678ca`. Design/27 stages OQ3, OQ5 and OQ6, the parts of waiting
items 122, 124 and 127. No protocol change. One protected path: DESIGN §2, in a commit of its own, and three new
reference frames.

## Approved

Starting the three items as recommended: the coordinator's item 206, and what the screens show: its item 212. The
questions and answers are in the record `2027-01-01-north-star-sync.md` (branch `windows/2027-01-01-north-star-sync`).

The looks, the DESIGN §2 text and three reference frames: the coordinator's item 216, 2027-01-01, in its window. The
question as it was put: "216: 큐 화면을 권고대로(항목 줄은 안 1, Fleet 셈은 ㉡, `+1`은 뺌) 하고, 초안의 DESIGN §2 문장과 새 기준 화면
셋을 큐 가지에 넣어도 될까요? 다른 안을 고르시면 번호로 알려 주세요." The person's word: "승인". So:

- a line in Workers reads `◇ q5 approve? · TITLE`, with the short words (`approve?`, `can't start`, `stuck`);
- every row that Fleet counts for the queue has ◇, unless its tab asks;
- the title of Workers counts the tasks only, and reads `N queued` when there is none;
- the frames are `workers-queue`, `workers-queue-only` and `fleet-queue`. Their scenes are in `reftest.rs`; the
  Windows files were drawn on Windows. The Linux files are to be recorded on Linux, and until then `reference_frames`
  fails there for these three.
  `fleet-queue` shows the keys line of Fleet, which `windows/2027-01-01-fleet-new-tab` changes (item 219): whichever
  branch reaches `main` later has that frame recorded again.

Three more: item 221, the same day and window. The question as it was put: "221: 큐 화면에 셋(도구의 멈춤 보이기, Fleet에서 상태를
제목 앞에, Fleet에 제안한 도구 이름)을 권고대로 더하고, 그에 맞는 DESIGN §2·설계 27의 문장과 기준 화면을 큐 가지에서 바꿔도 될까요? 일부만
고르시려면 번호로 알려 주세요." The person's word: "전체 승인". So:

- a pause by a tool over MCP is listed for the person like the person's own: in Fleet `◇ queue  paused by mcp-NAME:
  REASON`, counted; in Workers `◇ queue paused`, and who and why on the hint line after a click.
  Item 222, asked apart the same day: "222: Workers의 `queue paused` 줄을 직접 건 멈춤과 stop에도 보이게 할까요? 권고는 예입니다." The
  person's word: "승인". So the line is there for a pause of the person and for a stop too;
- in Fleet the words come before the title, which may come from outside: `q5 approve? · TITLE`, `gave up · q4: TITLE`.
  The waiting line names a row without a task in the same words and adds none in brackets; a row with a task stands
  there as before, `q4: TITLE (gave up)`;
- in Fleet an item that a tool proposed says which: `q5 approve? mcp-NAME · TITLE`. Workers has no room for it.

Not approved here: the merge.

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

## What `show` and `approve` print of a brief

The person reads them before an approval, and the text may come from outside. `orch_add` first refused a brief with a
line like `--- brief ---`. A list of such lines can always be passed by (`=== brief ===`, another dash, a letter that
looks the same, `--- end of brief ---`, spaces that push text to the start of the terminal's next line), and it refused
honest lines. Now `| ` stands before every line of a brief, and a line without it is haetty's. The refusal is gone.

- haetty folds the lines itself, so that the terminal never does: to one cell less than the terminal has, or to 78 when
  the output is not a terminal. A character that is not ASCII counts as two cells, since terminals differ on some.
- Control and format characters are shown as `\u{1b}`: a brief from a file of the command line is not checked for them,
  and one that moves the cursor would write over the mark.
- Every other text from outside goes the same way: title, repository, base, the brief's path, why, task and branch in
  `show` and `approve`, and the lines of `list`, `decisions`, `run` and the brake. On Linux and macOS a file name can hold a
  line break. Too long for the terminal, they go on behind the mark. Into a pipe each stays on one line, so a pager or
  a Git Bash window without a console may fold a long one without the mark.
- `--title` and `--reason` are refused with a control character or a line break, since the window draws them too. An
  older one is harmless there: `QueueView` draws both through `tasks::plain`, which drops such characters.
- A window made narrower after the print folds the lines again, without the mark. `less` in a terminal under 78 cells
  does the same. So does a terminal narrower than 13 cells. A terminal that reorders Hebrew or Arabic text by itself
  may show such a line in another order, and U+200D is shown as text, so a joined emoji reads as its parts. Not closed.
- The MCP tools give JSON, where a line break is escaped, and give no brief at all.

## Choices made in the window

- Workers: an item without a task gets a line only when it needs the person. The words come before the title, as in a
  held worker's line, so that a title from outside cannot pass for them. A click shows the command to use.
- A task's line takes a word of the queue only when the tab cannot know it (`start refused`, `lost`, `gave up`, `no turn
  yet`). The plan said to take the queue's word always. Not done: the queue's state moves only while `haetty orch run`
  runs, so an old `running` would hide what the tab says now.
- Fleet: such an item, a pause, a stop and full slots are rows of this machine and count in "Waiting for you".
  An item whose task has a row is that row and counts once. A word from the queue that the tab contradicts does not
  count: an item `blocked` in the queue whose worker works again.
- `haetty fleet`, its JSON and the MCP tool `fleet` are unchanged.
- With `orch = off` no file of the queue is opened and both screens are as before.

## Narrower than design/27

Three points, reported to the person by the coordinator with the pictures. They are not in the question of item 216 as it
was put, so its answer does not cover them: two tools write where the read-only test was to get one new exception; `priority` is refused; with grade plan an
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
- NAME comes from the command that starts the server, so who can change that command gets another NAME's grade, as with
  `--tasks`. `orch_list` shows a registered tool the titles and folders of all items.
- At the sidebar's narrow width the title of a queue line is cut whole.
- The window learns of a change at its next look (2 s), not by an event.
