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
  continued conversation at every restore. Claude Code's first prompt is not kept either.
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

## Not done

- No agy was run, by any session, and nothing under the home `.gemini` was opened. The check with a real agy is the
  person's (`docs/person-checks.md`, item 41).
- Nothing run on Linux beyond the type check named above.
- The conversation's id (protocol change): not in this commit.
