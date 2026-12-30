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
- **An agy tab is saved without the words that continue** (`-c`, `--continue`, `-r`, `--resume`, `--conversation`
  and its id), with `programs` on. `windows/2026-12-31-saved-tab-args`, merged into this branch, stopped removing
  Claude Code's words from other programs' tabs; without this arm a tab that haetty continued once would keep
  `--continue` in its file and open with it also when no agy was seen at the save (two programs in the tab, the
  hook lines removed, a save before agy's first report). It is Claude Code's rule: the words are haetty's to add.
  With `programs` off haetty never adds them, so there the person's own `agy -c` is kept. The cost: with `programs`
  on and no hook report at the save, the person's own `agy -c` tab comes back as `agy`. `--new-project` and the
  first prompt stay in the file; only the restore leaves them out.
- **A saved tab and its running session are compared without agy's words too** (`match_args` in
  `tabsets::matched`). `matched` removed Claude Code's words from both sides, which by the same spelling covered
  `--continue` and `-r ID`, not `--conversation ID`: an `agy --conversation ID` tab, saved without the id by the
  arm above, would have missed its running session after the window started again and opened a second time. Both
  sides go through `agy::saved_args` when the program is agy, with `programs` on or off.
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
  conversation. Claude Code's path skips a conversation that is open; agy's cannot without the id.
- An agy that a script started in a shell tab, still running at the save, is taken for the person's: hooks say
  that agy runs, not who started it. Only another agent program's mark can be seen (the choice above).
- A window that attaches again starts each tab's track anew: an agy that Codex started before the window was
  started again is from then on taken for the tab's own, if only agy reports after it. The two-program choice
  narrows the gap; it does not close it.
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

## Not done

- No agy was run, by any session, and nothing under the home `.gemini` was opened. The check with a real agy is the
  person's (`docs/person-checks.md`, item 41).
- Nothing run on Linux beyond the type check named above.
- The conversation's id (protocol change): not in this commit.
