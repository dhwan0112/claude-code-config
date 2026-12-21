# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`; 2026-12-21: items 18, 20, 21, 22 are in `history/2026-12-21-decisions.md`.

## Open

2. **Layer 3 on pauli** (2026-12-15).
   - Needed: whether haetty's full and long checks should run on pauli. haetty has no pauli CI (pauli has run tests by hand: RULES #151): the
     gate, check-range and the candidate check run on kramers through `tools/heavy.sh`.
   - Follows: "keep kramers" changes nothing. "pauli", and a stage is proposed for a runner there, with its folders
     kept apart from RAPID's and Rakazo's.
   - Decided 2026-12-16: this is answered after one release made with the check-range result store (record:
     `history/2026-12-16-faster-candidate-check-proposal.md`, "Decision"). Nothing to answer before then.
3. **Fleet: what counts as "Waiting for you"** (2026-12-16, stage FL).
   - The code has no `needs_answer` state, so the line counts tabs and workers that ask (a permission question or an
     open ask message) and workers in `needs review`. Recommended and built: keep `needs review` in the count.
   - Follows: "asks only", and `needs review` leaves the line and stays a row state.
10. **Windows: the window that opened from Start was the build's copy** (2026-12-17, `history/2026-12-17-windows-install.md`).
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
11. **The Windows tailnet listener: answered 2026-12-19, not finished** (branch `windows/2026-12-18-tn`, not in main).
   - Answer: yes to the Windows transport (LocalAPI over the named pipe) and to `haetty remote tailnet-setup
     --uninstall` (`history/2026-12-19-decisions.md`, 11).
   - Waits for: the Windows PC to run the record's list (`history/2026-12-18-windows-tailnet.md` on the branch) and to
     confirm the two pipe assumptions (the pipe needs no token; only an administrator can make it). The branch merges
     after that, not before. Then this item goes into the stage's record.
23. **Stored secrets (the proposal's keychain): not decided** (2026-12-21, `history/2026-12-21-architecture-proposal-review.md`,
   its own section; answered "as recommended" on 2026-12-21, but the review recommends nothing here: `history/2026-12-21-decisions.md`, 23).
   - Nothing is built and no stage is written. It stays yours alone: an exception changes "No credentials handled" in
     NORTH-STAR, CLAUDE.md and STAGES, and touches the input hold, the IPC role checks (the role-check file of stage RC1)
     and DESIGN §2.
   - Needed, one of three: (1) keep the rule as it stands (nothing changes; ssh's own `ControlMaster` and agent and the
     tailnet way remain); (2) the narrower way that stores no secret: decision 16 (ii) pulled forward, haetty's own ssh
     master per host started by you in a tab, with `-O check` and `BatchMode` before each read (no exception to any
     "never"; it adds `-o` options to haetty's own ssh commands); (3) open an exception, and then the wording of each
     sentence in the review's table and the protected approvals are written first, with the Windows and OTP cases settled.
   - Follows: (1) the item closes; (2) a stage is drafted; (3) a design record first.
24. **AR1 changes the binaries' size** (2026-12-21, `history/2026-12-21-ar1.md`, branch `haetty/AR1`, not merged).
   - Seen: moving `json.rs` into `haetty-json` makes the stripped binaries smaller (`haetty` -10368 bytes, `haetty.exe`
     -11776, the headless ones -5520 and -10752); STAGES AR1 stops on any size change.
   - Needed: (a) take it as it is: the branch gets design/02's row and the docs move, then merges; (b) leave AR1 (the
     branch stays unmerged). Recommended: (a), since the change only shrinks the binaries and `haetty-update` no longer
     builds `haetty-cc`.
25. **Other agent programs (Tier 2)** (2026-12-21, stage AR2, [design/18](design/18-other-agent-programs.md)).
   - Needed: (1) whether Tier 2 belongs in haetty at all, and for which programs; (2) whether scraping may ever decide a
     state; (3) whether an isolated run may check the facts marked *(summary)* (a run needs the program's login, yours).
   - Recommended: (a) nothing more now; (b) OSC 7501 marks on local tabs if you run OpenCode in haetty (it already
     reports `done` and `error`); (c) and (d) only for a program you name; scraping never decides a state.
   - Follows: "no" closes it; a named program gets a drafted stage with its protected approvals written first.

