# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`.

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
18. **The IPC role checks are outside the protected-area check** (2026-12-20, `history/2026-12-20-protected-check.md`).
   - Built on your answer of 2026-12-20: `tools/check-protected.sh` and `tools/protected-paths` (RULES #176). The role
     checks (`Daemon::message`, `Daemon::input`) are in `crates/haetty-daemon/src/lib.rs`, a file of about 2400 lines;
     listing the whole file would ask the approval phrase of every daemon change, so it is not listed.
   - Recommended: a stage moves the two role checks into a file of their own (a protected-area change, so it needs
     your approval of that scope), and the list then names that file. Other options: list the whole file; leave it.
20. **Windows' default shell: Windows PowerShell or PowerShell 7** (2026-12-20, branch `windows/2026-12-20-shell`,
   not in main; `history/2026-12-20-default-shell.md`, and `history/2026-12-20-windows-shell.md` on the branch).
   - Built on your words ("Windows는 기본 셸을 powershell로"): a new tab opens `powershell.exe -NoLogo` (5.1, on
     every Windows), else `%COMSPEC%`; `new-tab-program` changes it on every platform (in main since `f8e0640`).
   - Needed: whether `pwsh` (PowerShell 7) is preferred when it is installed. Recommended: no, the person sets
     `new-tab-program = pwsh -NoLogo` on a PC that has it. Follows from "yes": the Windows default looks for `pwsh`
     first.
   - Waits for: the Windows PC to run the branch's list (nine points; nothing of it ran on Windows, and its
     PowerShell scripts were not parsed on kramers, which has no pwsh). The branch merges after that, on your word.
21. **A diff panel beside the tab, or headless Claude Code** (2026-12-21, `design/17-diff-panel-and-headless.md`).
   - Asked for by you on 2026-12-21; the side-by-side diff exists as an overlay and inside the chat, without syntax
     colours and without a panel that stays beside the tab.
   - Needed: the seven choices of design/17 §17.7. Recommended: the panel as an extension of the overlay (stages
     DF1 to DF4 of §17.6), syntax colours from a scanner written in haetty, the new settings off by default, and not
     the headless way (its subscription use is not settled by Anthropic's pages; every way to keep permission
     questions changes a protected area). The DESIGN §2 changes are approved with the stage that builds them.
22. **The outside architecture proposal** (2026-12-21, `history/2026-12-21-architecture-proposal-review.md`).
   - Needed, each on its own: whether decision 18 (exact protocol match) is relaxed for capability negotiation;
     whether decision 22 is reopened for a relay between daemons; whether decision 15 (jobs: not now) is reopened,
     and then what dirac and planck run ("planck" is in no document); whether the small `haetty-json` crate (AR1)
     is worth doing. Recommended: no to the first two, jobs only when you want them, AR1 optional.
   - The three-layer split of `haetty-cc` moves protected files and is not recommended as proposed; the `intoff`
     branch merges after the Windows PC's run, on your word, as before.
23. **Stored secrets (the proposal's keychain)** (2026-12-21, the same record, its own section).
   - Yours alone to decide: it changes "no credentials handled" in NORTH-STAR, CLAUDE.md and STAGES, and touches the
     input hold and the IPC role checks. The record lists every sentence, the risks and ways that store no secret
     (your own ssh ControlMaster or agent, the tailnet way). No stage is drafted and none is recommended.

