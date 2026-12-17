# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`.

## Open

1. **Tag, sign and publish 0.10.0** (2026-12-16).
   - The candidate is `04b1b9b`, the tip of the branch `rel/0.10.0` (`main` at `55845b7` plus the named-test lines
     approved on 2026-12-16; record: `docs/history/2026-12-16-rel7.md` on that branch).
   - Seventh candidate check, ended 2026-12-16 22:22: **FAIL: check-range** (`/var/tmp/haetty-cand/c7.out`).
     run-all, both soaks, the soak verdict, install and release: exit 0. check-range `haetty-v0.9.0..04b1b9b`:
     215 commits, 4 failing, 35 known.
   - The 4 (`ffaece0`, `7cb9273`, `7f27c97`, `b2132f4`; two builds, the other two have the same code) fail only
     `a_second_request_within_five_seconds_kills_what_ignored_the_first_and_a_plain_child_ends_at_once`
     ("SIGKILL ends it", `tests/procs.rs:221`): the process-end test whose cause `55845b7` fixed. All four have
     their approved line in `rel/0.10.0`'s `tools/known-gate-failures`.
   - Why they still counted: the session started the check from the main checkout, so check-range read `main`'s
     list, which lacks the 35 lines approved for `rel/0.10.0`. The session's mistake, not a defect of the candidate.
     Judged with the candidate's own list (`known_unlisted`, same stored test output): all 4 are KNOWN, which gives
     0 failing, 39 known. The other 211 results do not depend on the 35 lines (`main`'s list is a subset).
   - Decided 2026-12-16 ("재판정 인정"): the re-judged result, 0 failing and 39 known, is the check-range result for
     this release (record: `history/2026-12-16-rel7-rejudge.md`). Nothing else is open before the tag.
   - 2026-12-17: the tag `haetty-v0.10.0` exists locally (annotated, object `60e58d8`, commit `04b1b9b`) and
     `release-0.10.0/` holds the built and signed assets (01:57). The tag's push was refused by the pre-push hook
     twice over: it compared the tag object with HEAD (fixed in `533281f`), and its build got git's hook variables
     (fixed in `f579576`). A dry-run push with the fixed hooks passed (build, 570 unit tests, "new tag").
   - Yours, in your own terminal (the tag's own checkout has the old hooks, so the fixed ones are named):

     ```
     cd ~/projects/claude-code-config
     git worktree add --detach /tmp/haetty-tag haetty-v0.10.0
     cd /tmp/haetty-tag
     git -c core.hooksPath=/home/kim/projects/claude-code-config/haetty/tools/hooks push origin haetty-v0.10.0
     git ls-remote --tags origin 'haetty-v0.10.0*'
     cd ~/projects/claude-code-config
     git worktree remove /tmp/haetty-tag
     ```

     `ls-remote` must print two lines (`refs/tags/haetty-v0.10.0` and `refs/tags/haetty-v0.10.0^{}` = `04b1b9b`).
     Then the draft, from the files already signed:

     ```
     cd ~/projects/claude-code-config/haetty/release-0.10.0
     gh release create haetty-v0.10.0 haetty-0.10.0-x86_64-linux.tar.gz haetty-0.10.0-x86_64-windows.zip manifest.json manifest.json.minisig --draft --title "haetty 0.10.0" --notes-file notes.md
     ```

     or built and signed again (about 15 min): `cd ~/projects/claude-code-config/haetty && mv release-0.10.0
     release-0.10.0.first && HAETTY_MINISIGN_KEY=~/.minisign/haetty.key tools/release.sh haetty-v0.10.0`.
     Look at the draft on GitHub (four assets, the notes), then publish it. After that: the move into haetty,
     `history/2026-12-17-move-into-haetty.md`.
2. **Layer 3 on pauli** (2026-12-15).
   - Needed: whether haetty's full and long checks should run on pauli. haetty's documents name no pauli CI: the
     gate, check-range and the candidate check run on kramers through `tools/heavy.sh`.
   - Follows: "keep kramers" changes nothing. "pauli", and a stage is proposed for a runner there, with its folders
     kept apart from RAPID's and Rakazo's.
   - Decided 2026-12-16: this is answered after one release made with the check-range result store (record:
     `history/2026-12-16-faster-candidate-check-proposal.md`, "Decision"). Nothing to answer before then.
3. **Fleet: what counts as "Waiting for you"** (2026-12-16, stage FL).
   - The code has no `needs_answer` state, so the line counts tabs and workers that ask (a permission question or an
     open ask message) and workers in `needs review`. Recommended and built: keep `needs review` in the count.
   - Follows: "asks only", and `needs review` leaves the line and stays a row state.
4. **P9, the auto-mode deny check: how many real Claude Code runs** (2026-12-16).
   - Needed: the stage text says "look with a real Claude Code, minimally" and gives no number. A session starts the
     real claude only where a stage allows "N real runs".
   - Recommended: 2 (dev instance, haiku), in the same session as the Code Mode check (2 runs, already allowed), so
     one login serves both.
   - Follows: with a number, the hook sequence is recorded and a proposal written (the input hold is a protected
     area, nothing is changed). Without one, the item stays open.
5. **P9, `haetty merge TASK` (C11): how it learns the gate** (2026-12-16).
   - Needed: the stage text says "rebase, fast-forward, the gate in a slot", but haetty has no setting that names a
     gate.
   - Recommended: a setting `merge-gate = COMMAND`, run in the task's worktree after the rebase and before the
     fast-forward; empty means no gate. A failed gate then leaves the base branch where it was.
   - Other options: run it after the fast-forward; or no gate in the command (it prints the next step).
   - Follows: the pure part (the plan of steps, with tests) is being written now; the command is wired after this.
6. **`tools/install-stable.sh`: three shellcheck findings** (2026-12-16, a protected area).
   - Needed: review of a spelling-only change, `REF= VERSION= TRIPLE=` written as `REF='' VERSION='' TRIPLE=''`
     (SC1007). No behaviour changes.
   - Follows: until then the pre-commit hook refuses a commit that stages this file.
7. **D1: who starts a held worker under `mcp-task-start = at-once`** (2026-12-16).
    - Needed: the tool's own connection cannot start a session (by design), so the build lets the person's open
      window send the start, marked as the person's, because of the setting and without a click. With no window open
      the worker stays held. It is never done when the worker command bypasses permission questions.
    - Recommended: accept it (the setting is the person's own, written in their config), and keep `held` the default.
    - Other option: drop `at-once`; every outside task then waits for the click.
    - Also for information: the limit of 3 counts tasks the person has not removed yet, and two tool processes
      started in the same instant could both pass the count (the daemon holds at most 8 waiting workers).
    - Found in review (2026-12-16): haetty sees only the worker's command line. A permission default written in
      Claude Code's own settings is not seen, so with `at-once` and such a default an outside brief would run without
      any question. The build now starts at once only for the plain claude command without permission flags, and the
      setting's help says this limit. If that is not enough, the other option above (no `at-once`) is the safe one.
8. **Windows: eight choices before the code is written** (2026-12-17).
   - Needed: the decisions 6–13 of `history/2026-12-17-windows-left.md`, section C (PowerShell and cmd shell
     integration; Windows as a `remote install` target; the integrated look; copy-on-select; `remote check`'s
     questions; a POSIX sshd host; F1 and the inheritance race; `integration off`).
   - Recommended, for a first complete Windows version: 6 say "not on Windows" now, build later; 7 bridge-only;
     8 keep Native; 9 to the clipboard, as on Linux; 10 keep and document; 11 document; 12 accept as known and
     keep the count in the soak; 13 as proposed.
   - Follows: each "build it" becomes a line of section A for kramers; each "document" a README and CHANGELOG line.
     Nothing else in sections A and B waits for these.
9. **Windows: the window that opened from Start was the build's copy** (2026-12-17, `history/2026-12-17-windows-install.md`).
   - Seen: on 2026-12-17 the open haetty window (PID 158448) runs
     `wt-pw\haetty\target-win\stable-install\x86_64-pc-windows-gnu\dist\deps\haetty-1221ca881bb7652d.exe`. Windows'
     own launch records show the Start menu's `haetty.lnk` started `current\haetty.exe` at 18:57:45 (that window
     started the daemon; you closed it about 8 s after the copy appeared), and the shell (`sihost.exe`) started the
     deps copy at 18:58:24, not through the shortcut and not by you.
     That copy is why the sidebar warned and the first tab opened in `System32` (both fixed for any start).
   - Decided (the person: "the session's recommendations"): `install-stable.ps1` gives `haetty.lnk` the window's
     AppUserModelID `io.github.dhwan0112.haetty` (`tools/windows-shortcut.ps1`; `-Prefix` self-test 23 of 23). Your
     shortcut gets it at your next `install-stable.ps1` run from a checkout that has it; the installed one was not
     changed.
   - Yours only, nothing here does them:
     1. Answered (2026-12-17): you closed the first window yourself, and at 18:58:24 you started League of Legends,
        not haetty. What started the copy is not established (the record lists what is excluded); a Start or Search
        result on the indexed build file fits. Two checks only you can make:
        - Today at 15:11, 18:48 and 18:53 (before the install) the shell started another worktree's gate copy,
          `C:\Users\Public\haetty-test-lpw6\gate-win\sizes\haetty.exe`, as the stable haetty. Did you open haetty
          then by typing "haetty" in Start or Search?
        - Type "haetty" in Start now, and read the path of each result ("Open file location"). Follows: a build or
          test copy among them means Search can start one as haetty (proposal 5 below); only `haetty.lnk` means
          that route is closed.
     2. After that next install: close the deps-copy window (while it runs, a build into `target-win\stable-install`
        cannot replace its file), open haetty from the Start menu, and in PowerShell
        `Get-Process haetty | Select-Object Id, Path`. Expected: `current\haetty.exe`. A taskbar pin made before:
        unpin it and pin again from the new window.
     3. Your user PATH (registry) repeats the machine PATH from `C:\Python314\Scripts\` to `Cloudflare WARP\`.
        haetty's tabs now get each entry once; other programs still get them twice. Removing the copy (System
        Properties → Environment Variables) is your choice.
     4. The stable tab sets: `%LOCALAPPDATA%\haetty\tabs\previous.tsv` holds a test tab from the 2026-11-07 soak
        incident (`powershell -File \tab.ps1 -Mode 3` in `C:\proj`), restored at each start today; `last.tsv` holds
        two `cmd` tabs in `System32`. Close those tabs in the window, or delete the two files while haetty is closed.
        `C:\proj` from that incident still exists.
     5. A decision, if check 1 shows build copies in Start: (a) yours: exclude `C:\Users\denny\haetty-pw` and
        `C:\Users\Public\haetty-test*` from Windows Search (Settings → Privacy & security → Searching Windows →
        Excluded folders); (b) a tool change on a Windows branch: the build and test folders get the "not content
        indexed" attribute when they are made, checked first on this PC that the index then drops them. Recommended:
        (a) at once, and (b) so every Windows machine and every new folder is covered. Other option: leave it.
