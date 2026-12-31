# A saved tab lost `-c` and `-r` from any program's arguments (2026-12-31)

Branch `windows/2026-12-31-saved-tab-args`, on `main` `a2a955ac`. Found while reading `saved_tab` for the agy
restart work; the person approved the fix and its push to this branch on 2026-12-31. Not merged: the merge is the
person's.

## What was wrong

`saved_tab` wrote every tab's arguments through `haetty_cc::resume::without_resume`, which removes Claude Code's
requests to continue or resume a conversation: `-c`, `--continue`, `-r WORD`, `--resume WORD`, `--resume=WORD`. That
is right for a `claude` tab, where `open_saved` adds `--resume ID` itself. For any other program the same words mean
something else, and they were removed too: a tab opened as `bash -c "..."` or `pwsh -c ...` was saved as `bash "..."`
and came back so from a tab set, from "Reopen a closed tab" and after a restart. The line is as old as the reattach
of sessions (`a9f5c392`, 2026-11-05) and is in every release, 0.11.0 and 0.13.0 among them (read in the tags).

A tab on another machine had the same defect (the independent read, 2026-12-31). With a POSIX shell its program is
`/bin/sh` with the arguments `-c WORDS` (`app_remote::remote_spec`); it was saved as `/bin/sh WORDS`, and
`saved_spec` uses the saved arguments when the session on that machine is gone and has to be made again. The test
of that path (`a_saved_tab_whose_session_is_gone_starts_again_where_a_new_tab_of_its_host_would`) builds its saved
tab by hand from `remote_spec`, not through the saving code, so it did not see the lost word.

## What changed

`tabsets::saved_args(program, args)` removes those words only when the program is `claude`
(`haetty_cc::settings::is_claude`); `saved_tab` calls it.

## Choices made

- **`tabsets::matched` is left as it is.** It compares a saved tab with a live session after removing the same words
  from both sides. Making it exact for other programs would be tidier, and would make a tab set saved before this
  fix, whose arguments had already lost the words, miss its live session at the first start after an update and
  open the tab a second time.
- **Nothing is repaired in files already saved.** What a tab had lost is not known any more.
- **A `-c COMMAND` tab runs its command again when it is reopened.** That follows from keeping the argument and is
  what every other program's tab does (`bash -lc`, `cmd /c` and `pwsh -Command` tabs always did); it is new for
  `bash -c` and `pwsh -c`, where the lost `-c` used to make the reopened tab something else. The changelog says so.

## With `windows/2026-12-31-agy-tab-restart`

The two branches do not change the same lines of code. When both are on `main`, a tab whose program is agy keeps
`--continue` in its saved arguments once it has been continued (today the Claude Code table removes it, by the
accident of the same spelling), so the branch that is merged second gets one more arm in `saved_args` for agy, with
a test.

## Checks (Windows 11, x86_64-pc-windows-gnu)

- Before the fix, with `saved_args` as a stub that kept the old behaviour, the new test failed (`bash -c "make -r"`
  was saved as `bash "make -r"`); 75 passed, 1 failed of the tests named `tabsets`, `resume` or `saved` in
  `haetty-cc`, `haetty-daemon` and `haetty-gui`.
- With the fix: workspace clippy `-D warnings` rc 0; build of all targets rc 0; workspace unit tests in the test
  environment 2038 passed, 0 failed (`reftest::reference_frames` among them); `haetty-pty` and `haetty-core` tests 52
  passed, 0 failed; Linux type check of `haetty-daemon` and `haetty-pty` (clippy for `x86_64-unknown-linux-gnu`) rc 0.
- `cargo fmt --check` rc 0; `check-docs.py` 0 problems; the pre-commit hook by hand before the commit.

## Not done

- No window was run; nothing run on Linux beyond the type check named above.
- No test covers the one line of `saved_tab` that calls `saved_args`: it can be put back to the old call with every
  test passing. `saved_tab` needs a whole window; the tested function is the whole decision.
- A tab on another machine was not run; that the fix reaches it is read from the code (`saved_tab` is the one place
  a tab's arguments are written, `saved_spec` the one place a remote tab's are read back).
