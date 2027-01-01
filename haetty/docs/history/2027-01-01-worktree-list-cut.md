# A worktree list that ran out of time (2027-01-01)

Branch `local/2027-01-01-worktree-list-cut`, on `main` `bedb93d2`, a local commit. Fault 15 of the Windows coordinating
session's list (low), found while a test of `gitq` was read on a busy PC.

## What was wrong

A window's Git screen for a remote host asks that host's daemon. When `git worktree list` failed there, for whatever
reason, `Cache::worktree_paths` took it for "no worktrees" and kept that for 5 s; when the 3 s for all lists were
over, `expand` left the rest out. Nothing said so. On a busy host worktrees were missing from the list, the selected
row could move, and a question about such a worktree was refused with `not a listed repository`, which was untrue.

## What changed (`crates/haetty-daemon/src/gitq.rs` only)

- A list that failed for another reason than time is not kept: the next question asks again.
- A list that ran out of time is kept as "ran out of time" for 5 s from its end, and the next repositories are read.
- A folder that is not in a list cut by time is answered `time limit`.

## Choices made

- The answer is the git error `time limit`, the one a slow `git status` gives, and not a refusal. The window shows both
  the same way.
- Every folder a cut list does not hold gets it, one that does not exist too. Telling them apart would let the answer
  say which folders exist.
- A repository whose list fails at once (broken) is asked again at every question that needs the list. It fails fast,
  and all lists together still start only within 3 s.
- A list that ran out of time is kept, not asked for again (the first version, `d7fa8ce1`, asked again; the independent
  read found the fault). A repository that is always slow took the whole 3 s of every question, so the ones after it
  were never read, and it held one of the two query threads for 3 s each time.
- The list itself still does not say that it is cut: `GitReply::Repos` has no field for it, and a field changes the
  protocol. Left for the next protocol change: a flag there, and a line on the Git screen ("some worktrees were not
  read").

## Verified on Windows

- `a_worktree_list_that_failed_is_asked_for_again_at_the_next_question`: failed with a failed list kept.
- `a_list_that_ran_out_of_time_does_not_take_the_time_of_the_next_question`: failed with the time-out not kept ("asked for again at once").
- `a_list_cut_by_time_says_time_limit_for_every_folder_it_does_not_hold`: failed with each of the three parts taken out
  (the sign at the 3 s, the sign at git's own limit, the answer).
- `cargo test -p haetty-daemon --tests`: 182 unit tests and all integration tests passed, 0 failed.
- clippy of `haetty-daemon` for `x86_64-unknown-linux-gnu`: passed.

## Not verified

- No test was run on Linux or macOS, and no window was looked at.
- The tests in `tests/gitq.rs` that expect `not a listed repository` can now get `time limit` on a PC so busy that a
  `git worktree list` takes over 3 s. `crates/haetty-gui/tests/remote_git.rs` (lines 156 to 162) can fail there for the
  same reason.
