# A tab that comes back continues its agy conversation (2026-12-31)

Branch `windows/2026-12-31-agy-tab-restart`, on `windows/2026-12-28-agy-sidebar` `26291ad5` (which holds `main`
`a2a955ac`). Asked by the person on 2026-12-31: "탭 재시작은 agy도 적용되게 해주고". Not merged: the merge is the
person's.

## What was there

Every way a saved tab is opened again goes through one function, `open_saved`: the tabs restored at the start (also
after an update and after the window is started again; sessions still in the daemon are attached, only the missing
ones are opened), "Reopen a closed tab", a closed conversation picked in the sessions screen, and a tab set. For
Claude Code it does two things: a tab whose program is `claude` gets `--resume ID` when the transcript exists, and a
shell tab in which `claude` ran gets the shell and `claude ARGS --resume ID` typed into it (`restore-claude`). There
is no separate "restart this tab" action.

For agy none of this happened. A tab whose program is agy was started again with its saved arguments, which is a new
conversation; a shell tab in which agy ran came back as the shell alone, and the saved tab had no word for "agy ran
here". The window does know while it runs (`program_mark`, from agy's hooks, with `programs = on`).

## What changed

- The saved tab has one more column, the agent program: `agy` when the tab's mark said agy as it was saved, else
  empty. It follows the width column; readers take columns by position and ignore later ones (checked in the code of
  the 0.11.0 and 0.13.0 tags), so an older haetty reads such a file as before.
- `open_saved`, with `programs` on and that column set: a tab whose program is agy gets its arguments from
  `agy::resume_args`; any other program gets `agy --continue` typed into it, with `restore-claude = resume` only.
- The flags are those of the person's `agy --help` of 2026-12-31 (`docs/upstream/agent-programs-2026-12.md`).
- The tabs are saved when agy starts or ends in a tab. Before, a new program mark only redrew the window, so the
  file on disk said "agy" or not by whatever save came next (a title change, a closed tab, the window's own end); a
  window killed in between would have restored a shell without agy, or typed `agy --continue` into a tab whose agy
  had ended.

## Choices made

- **Only a tab in which agy was seen is continued.** A tab set that merely names `agy` as its program (a template,
  or saved with `programs` off) starts a new agy as before: `--continue` there would open whatever conversation was
  last, which nobody asked for. The cost: without the hook lines nothing is continued.
- **`--continue`, not the id.** The id of the conversation is in the stdin of agy's hooks, which reach the daemon,
  not the window; sending it on changes the protocol, which is a separate, approved change that waits for `main`'s
  next free number. The functions already take the id and fall back to `--continue` without one.
- **No arguments on the line typed into a shell.** The window knows the shown model and mode, not the argument
  vector, and a restore must not bring back `--dangerously-skip-permissions` from a display string. The narrower
  start is the safe side.
- **`--new-project` is dropped** when a conversation is continued: continuing must not make a project.
- **The first prompt is dropped** (`-i`, `--prompt-interactive` and its word): given again it would be sent into the
  continued conversation at every restore. Claude Code's first prompt is not kept either. A word after `-i` that
  starts with `-` stays (the independent read, 2026-12-31): the help does not say that `-i` takes a word, and
  `agy -i --sandbox "x"` coming back without `--sandbox` would be the wrong side to err on.
- **A tab with two programs is not continued.** The mark names the program that reported last, not who started
  whom. When the mark changes straight from one program to another (Codex runs agy, or agy runs Codex), the column
  stays empty until the mark is gone. It costs the person's own agy that ran Codex its continuation; it keeps
  `agy --continue` out of a shell whose agy was Codex's. It also ends the writes at each alternation: the tabs are
  saved when the column changes, and it no longer does.
- **An agy tab is saved without `-c` and `--continue`**, with `programs` on.
  `windows/2026-12-31-saved-tab-args`, merged into this branch, stopped removing Claude Code's words from other
  programs' tabs; without this arm a tab that haetty continued once would keep `--continue` in its file and open
  with it also when no agy was seen at the save (two programs in the tab, the hook lines removed, a save before
  agy's first report). It is Claude Code's rule: the word is haetty's to add. With `programs` off haetty never adds
  it, so there the person's own `agy -c` is kept. The cost: with `programs` on and no hook report at the save, the
  person's own `agy -c` tab comes back as `agy`. `--new-project` and the first prompt stay in the file; only the
  restore leaves them out.
- **A conversation the person named is kept** (`--conversation ID`, `-r ID`, `--resume ID` and the `=` forms, with
  an id that passes the strict check), by `resume_args` and by `saved_args`, where and as it was written, and no
  `--continue` is added to it (the second independent read, 2026-12-31; the first two commits removed it). On
  `main` such a tab keeps its `--conversation ID` through a save, so removing it made "without the hook lines a tab
  opens as before" untrue, turned `agy --conversation 1` into "the most recent conversation", and made two such
  tabs of one folder the same row. The order: an id haetty knows (none yet) wins and replaces what the arguments
  name; else what the person named; else `--continue` when agy was seen; else a new agy. An id that fails the check
  is dropped with its flag, as an id from a hook would be.
- **`tabsets::matched` is as it was.** The follow-up commit made it compare an agy row and its session without
  agy's words (`match_args`), for a reason that did not hold: a window pairs a row with its session by the
  session's id and gives the session the row's arguments (`app_windows::as_row`) before `matched` runs, so a row
  saved bare finds its session anyway. And it did harm: two agy rows of one folder that differ only in the
  conversation they name became equal, so with session 1 ended and session 2 running, row 1 took session 2 and
  conversation 2 was opened twice. Taken out again; the test that called `matched` with raw sessions is replaced
  by one that goes through `by_column`, with that case. Two things stay as they were and are not this branch's to
  change unasked: `adopted` compares the rows it could not pair by id with raw sessions, and there a row saved
  without `--continue` finds its session only because Claude Code's table removes that same spelling (if a save
  ever removes an id that haetty added, this is where a tab would open twice); and `-r ID` and `--resume ID` are
  Claude Code's words too, so `matched` still takes `agy -r 1` and `agy -r 2` of one folder for each other. Only
  rows written `--conversation ID` stay apart.
- **For a conversation's id** (the protocol change, approved, not in this branch): besides `--conversation ID`, the
  id is what lets an agy conversation that is already open be skipped, as Claude Code's is.
- **Print mode is left alone.** `-p`, `--print` and `--prompt` run one prompt and end; such a tab is started as it
  was saved, as before.
- **No new setting.** `restore-claude` already says whether a shell tab gets a line typed into it; a second switch
  for agy would add a row to the settings panel for the same question.
- **A tab on another machine is out.** Remote tabs take another path (`open_saved_remote`), and the sessions
  screen's list of conversations comes from Claude Code's transcripts; agy's equivalent would need agy's files,
  which haetty does not read.

## Known limits

- agy's help calls `--continue` "the most recent conversation" and does not say whether that is per folder. Two agy
  tabs of one folder continue the same conversation; whether a tab can continue a conversation of another folder is
  not known.
- What agy does with `--continue` when no conversation exists is not known. In a shell tab the shell stays either
  way; a tab whose program is agy ends with agy.
- Any program that is not agy is taken for a shell, as for `claude`: a saved tab of `cmd /c agy` would get the line
  typed into the agy it starts.
- An agy that had ended when the tab was saved is not continued (its mark is gone); Claude Code's is.
- A tab set saved while agy ran and opened while that agy is still open starts a second agy on the same
  conversation. Claude Code's path skips a conversation that is open; agy's cannot without the id. (With the id:
  the section "The conversation's id reaches the window" below.)
- An agy that a script started in a shell tab, still running at the save, is taken for the person's: hooks say
  that agy runs, not who started it. Only another agent program's mark can be seen (the choice above).
- A window that attaches again starts each tab's track anew: an agy that Codex started before the window was
  started again is from then on taken for the tab's own, if only agy reports after it. The two-program choice
  narrows the gap; it does not close it.
- Two agy tabs of one folder that name their conversations with `-r ID` or `--resume ID` can be taken for each
  other when one of them has ended and the window starts again (above); with `--conversation ID` they are not.
  (Closed with the id, below.)
- No test covers the four lines that call the tested functions (`open_saved`; in `saved_tab` the agent column and
  the call of `saved_args`; the block that takes over a mark): each can be removed or put back to the old call with
  every test passing. They need a whole window. The person's check 41 covers them: its reopening steps for
  `open_saved` and the column, its step (d) for the save where a mark is taken over (reopening a closed tab does
  not need that save: closing writes the row itself), its step (e) for the call of `saved_args`.
- A one-prompt agy typed into a shell tab and still running at the save is continued with `--continue`.

## Checks (Windows 11, x86_64-pc-windows-gnu)

- Before the change, with the new functions as stubs that kept the old behaviour: the five new tests of the saved
  tab failed (`agent_resume` twice, `agent_of`, the column's round trip, an unknown column); 114 passed, 5 failed of
  the tests named `agy`, `agent`, `conversation_id`, `tabsets` or `resume` in `haetty-cc`, `haetty-daemon` and
  `haetty-gui`. With the change: 119 passed, 0 failed. The test of the save at agy's start and end came after
  that and failed the same way with `agent_changed` as a stub
  (120 passed, 1 failed).
- Full check: workspace clippy `-D warnings` rc 0; build of all targets rc 0; workspace unit tests in the test
  environment 2067 passed, 0 failed (`reftest::reference_frames` among them); `haetty-pty` and `haetty-core` tests 52
  passed, 0 failed; Linux type check of `haetty-daemon` and `haetty-pty` (clippy for `x86_64-unknown-linux-gnu`) rc 0.
- `cargo fmt --check` rc 0; `check-docs.py` 0 problems; the pre-commit hook by hand before the commit.
- Not run: any window. `open_saved` itself has no test; what it decides for agy is in `tabsets::agent_resume`, which
  has, and the two lines that call it were read.

After the independent read (the follow-up commit, on the merge of `windows/2026-12-31-saved-tab-args`):

- Before the change, with `AgentTrack` and `agy::saved_args` as stubs that kept the old behaviour and `words`
  unchanged: five tests failed (a flag after `-i`; the agy tab's saved arguments in `haetty-cc` and in
  `haetty-gui`; the column of a tab with two programs and its saves; the running session of a row saved without
  the id); 120 passed, 5 failed of the same filter. With the change: 125 passed, 0 failed. The test of
  `with_agent` and the reshaped test of a Claude Code tab's arguments pass in both: they are new cover of
  behaviour that did not change.
- Full check on that tree: workspace clippy `-D warnings` rc 0; build of all targets rc 0; workspace unit tests in
  the test environment 2071 passed, 0 failed (`reftest::reference_frames` among them); `haetty-pty` and
  `haetty-core` tests 52 passed, 0 failed; Linux type check of `haetty-daemon` and `haetty-pty` rc 0; `cargo fmt
  --check` rc 0; `check-docs.py` 0 problems; the pre-commit hook by hand before each commit. No window was run.
- First read of the changed functions by a local model: its items were traced through the code by hand and none
  holds.

After the second independent read (the commit that keeps a named conversation and takes `match_args` out):

- Before the change four tests failed on the code as it was: the two-row case through `by_column` (row 1 took
  session 2: `[Some("s2"), None]` for `[None, Some("s2")]`), the named conversation in `resume_args` and
  `saved_args`, and the two tests of saved arguments that name one; 122 passed, 4 failed of the same filter. With
  the change 126 passed, 0 failed, after one older test of `agent_resume` that expected `-r old` to become
  `--continue` was changed to the new rule.
- Full check on that tree: workspace clippy `-D warnings` rc 0; build of all targets rc 0; workspace unit tests in
  the test environment 2072 passed, 0 failed (`reftest::reference_frames` among them); `haetty-pty` and
  `haetty-core` tests 52 passed, 0 failed; Linux type check of `haetty-daemon` and `haetty-pty` rc 0; `cargo fmt
  --check` rc 0; `check-docs.py` 0 problems; the pre-commit hook by hand before the commit. No window was run.

## The conversation's id reaches the window (2026-12-31, later the same day)

The person approved one protocol step for it (the commit "Protocol: a program's conversation in the activity and the
session list" has the wording). Three commits: the protocol, the daemon, the window.

- **Which id.** From every agy hook event `rootConversationId` when it is a valid id, else `conversationId` when it
  is. An event without one keeps what is held, except a `SessionStart`, which forgets it: a new agy whose id is not
  known must not continue the agy before it. Held in the session's activity, so it goes when the mark goes.
- **Who sees it.** `ProgramActivity` goes to Control clients attached to the session; `SessionInfo` carries it in
  the list, which `roles.rs` builds from a clone of the session's info and reduces for a remote observer of a
  session that is not observable. No line of `roles.rs` changed. `queries.rs` has its own copy of some fields
  (`claude_session` among them) and was not given this one.
- **A tab whose program is agy gets the id; a shell tab does not (the coordinator's choice, 2026-12-31).** Whether
  `agy --conversation ID` takes the hooks' id is not known. In an agy tab a wrong guess shows agy's message and ends
  the tab; typed into the person's shell it would be haetty's words failing in their shell. One constant in
  `tabsets.rs` (`SHELL_LINE_NAMES_THE_CONVERSATION`, false) is where the shell line would get the id after the
  person's check 43; a test holds the line at `agy --continue` and fails when the constant is turned.
- **The id replaces a conversation the arguments name.** `agy -r 1` may be on another conversation by the time the
  tab is saved; the hooks say which. Without an id the named one stays (as before).
- **Pairing (`tabsets::matched`).** Today's test of program, arguments and folder stays; the conversation is one
  more condition. First the rows that are on the same conversation as a session, then the others in the order of the
  rows; a row is never paired with a session on another conversation. A row with an id may take a session of no
  known conversation (its agy has ended or not reported yet), else a shell whose agy ended while the window was away
  would get a second tab. A conversation is read from arguments only when the program is agy (`ssh -r`, `grep -r`
  are not one). With no conversation on either side the result is what it was. For a tab whose program is agy the
  arguments are compared without agy's own continue and resume words (before: Claude Code's, which do not know
  `--conversation`). `as_row` gives a session paired through the session column the row's conversation too, so a row
  keeps its own session whatever that session reports now.
- **Already open.** Asked of the raw session list and the window's own tabs, with the same conditions as the restore
  itself (`programs` on, a local tab, the agent column, no Claude Code tab). A session counts when it reports the
  id, or, being an agy that has reported none yet, was started with it (a tab restored a moment ago). One that was
  started with the id and reports another now has left it, as in the pairing.
- **The id haetty adds is not saved as the person's.** The tab remembers the id it was restored with; the save
  leaves out the words that name that id or the one held now. Otherwise a tab whose agy had ended would keep
  `--conversation ID` and be continued, against the rule that an agy that had ended is not.

Of the known limits above this closes or narrows:

- Two agy tabs of one folder named with `-r ID` or `--resume ID` are not taken for each other any more (tests in
  `tabsets.rs` and `app_windows.rs`, through `by_column`, `adopted` and raw sessions).
- A tab set opened while its agy is still open does not start a second agy on that conversation, when the id is
  known.
- Two agy tabs of one folder do not continue the same conversation when each has an id. Shell tabs still do.

It leaves open:

- An `agy --conversation X` typed into a shell comes back as `agy --continue`: held open by a test until the
  person's check 43.
- A shell tab that was restored with `agy --continue` typed into it and is saved before that agy reports is saved
  as a plain shell tab, as before this section. It is not held like the agy tab below: a line typed into a shell may
  have failed, and a row that kept saying agy would type it again at every start.
- A session taken back by hand (the sidebar, the session list, the fleet) has no row beside it, so an id haetty
  added to it stays in its arguments as the person's until agy reports.
- No test covers the lines of `open_saved`, `saved_tab` and the block that takes over a mark and an activity that
  call the tested functions; they need a whole window (the person's check 43).

Checks for these three commits (Windows 11, x86_64-pc-windows-gnu; each commit's message has its own list):

- Negative stages, each failing its named tests with the file restored after: three for the daemon's commit (the
  id left out of the note; not copied to the list; not emptied with the mark), eight for the window's (a session on
  another conversation taken; no first pass; `as_row` without the conversation; the shell-line constant turned; the
  already-open check without its conditions; the column not checked on reading; the id not in the row's columns;
  the id haetty holds kept at the save).
- As written: `cargo fmt --check` rc 0; clippy `-D warnings` of the changed crates, all targets, rc 0; `haetty-proto`
  unit tests 34 passed; `haetty-cc` unit tests 236 passed at the daemon's commit and its `programs` tests 77 passed
  at the window's; `haetty-daemon` unit tests 172 and its test files `programs` 26 and `daemon` 17 passed; the
  window's whole unit suite 1385 passed, 0 failed, 21 ignored; Linux type check (clippy for
  `x86_64-unknown-linux-gnu`) of `haetty-proto`, `haetty-cc` and `haetty-daemon` rc 0; `check-docs.py` 0 problems;
  the pre-commit hook with the files staged, before each commit.
- Not run: Linux; the workspace suite and the window's integration tests on these commits; any window; any agy.

### The restored id is held until agy's first report (after the independent read, 2026-12-31)

The first push of this section had a hole wider than the limit it named. `open_saved` saves the set right after it
opens a tab, and at that moment the new agy has reported nothing: the agent column was empty, the conversation
column was empty, and the id was taken out of the arguments because haetty had added it. The row on disk was a plain
`agy`. Restoring a set and starting the window again without typing anything into that tab lost the conversation;
closing the window in that time did too. A window that took the still running session back had the same loss the
other way round: it no longer knew that the id in the session's arguments was haetty's, saved it as the person's,
and saved no agent column.

- `tabsets::AgentRestored` holds what a restore added to a tab: the id, and whether agy's first mark is still
  awaited. While it is awaited, the tab's two columns are `agy` and that id, so the row saved is the row the tab was
  restored from. A test restores a row, saves it with nothing reported, compares the two rows, and restores again.
- The first mark of a program in the tab ends the wait; from then on the reported id stands, as before. The id that
  was added stays out of the saved arguments for the tab's whole life, as before.
- A window that takes a running session back for a saved row (`restore_attached_agents`, beside the widths) holds
  the row's id the same way when the session's arguments name exactly that id. A session started on another id is
  left alone: those words are the person's.
- As first pushed, that second point never applied. The start's plan holds each paired session as its row
  (`as_row`: the row's arguments, which have no id), the function read the arguments from the plan, and its test
  handed it a session as the daemon lists it, which the real call never did. Now `app_windows::attached_agents`
  pairs with the plan and reads the arguments and the mark from the daemon's own list, and its test goes through
  `by_column`, `adopted` and `restorer_live`. With the old reading that test fails.
- A session taken back that already has a mark is not held on the row's id: it has reported, so what it reports
  stands at once, and a save before the window's first poll does not write the row's older id. The id in its
  arguments is still left out of the save.
- A tab whose agy has ended holds nothing: an agy that had ended is not continued.
- Not changed: what a restore runs, the pairing, the already-open check, and shell tabs.

- The two lists had one type, so the call in `start_tabs` could hand the plan's sessions in the place of the
  daemon's and still compile: the independent run on Windows did that and all 1388 unit tests passed, with the
  defect of the first push back in a real window. The daemon's list is now `app_windows::AsListed`, made from
  what `list_sessions` gave and from nothing else in the start; `attached_agents` and `restore_attached_agents`
  take only that for it, and it reads as a slice everywhere else. A copy that passes `&plan.live` there does not
  compile (shown once; the commit message has the error).

Checks: in the commit message. Not covered by a test: the three lines that set, end and use the hold in
`open_saved`, the poll block and `saved_tab`; the tab's own function is.

Merge note for `windows/2026-12-31-startup-tabset`: that branch asks for the first session list twice and ends the
start without one; its `live` is the value to wrap in `AsListed::new`, in the `Ok` arm. Its `reopen` call and the
line after it (`end.unopened = unopened;`) stand after the `restore_attached_agents` line, which does not change.

## Not done

- No agy was run, by any session, and nothing under the home `.gemini` was opened. The check with a real agy is the
  person's (`docs/person-checks.md`, item 41).
- Nothing run on Linux beyond the type check named above.
- With the conversation's id: no window was run and no agy; the person's check is item 43, whose point (h) is the
  window that takes its agy tabs back.

## Person check 43 (e) and (h), reworded (documents only)

(e) and (h) said "quit, start". A window that quits ends its tabs' programs, so that never made the case they are
for, a window that takes running agy sessions back. They now say: take the window's process id at its start, end
that one process by the id with the daemon left running, start the same build by its full path, and look for
`reattached 2 running session(s)` in the log. Not done: `AsListed` still derefs to a slice, so `&live` can be read
where a slice is wanted; a method in place of the deref would close that and is left for a code commit.
