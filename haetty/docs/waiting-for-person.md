# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`; 2026-12-21: items 18, 20, 21, 22 are in `history/2026-12-21-decisions.md`; 24 and 25 in `history/2026-12-21-decisions-24-25.md`; 28 in `history/2026-12-23-rel121.md`; 30 in `history/2026-12-24-windows-termfolder.md`; 33 in `history/2026-12-24-design20-decisions.md`; 34 in `history/2026-12-24-mv1.md`.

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
26. **1.0.0: what it needs** (2026-12-22, your question "1.0.0은 언제가 기준이야").
   - Nothing in the repository set a 1.0.0 criterion. A draft checklist with each item's state at `4095b9a` is in
     `history/2026-12-22-1.0.0-criteria-draft.md` (the four points, Linux and Windows alike, update and rollback,
     compatibility promises, soaks and known problems, real use).
   - Needed: whether the list is the right one, and the five rows marked "decide" (the features that must be in 1.0, a
     written 1.x compatibility promise, the protocol's exact match within 1.x, the fields other tools may rely on, when
     ccx stops being the recovery path).
   - Follows: the list, as you change it, goes into OPERATING as the 1.0.0 rule, and its open rows become stages in
     HANDOFF's order; until then nothing holds a release.
27. **A faster candidate check for frequent releases** (2026-12-23, record `history/2026-12-22-rel12.md`, "Proposals").
   - Measured: a candidate check takes 70 to 75 min (run-all 30 to 35, soaks 20, install 5, release 4 to 6,
     check-range 7 to 10), each gated commit 8 to 12 min; the tip is built three times and run-all repeats on
     unchanged code.
   - T1 (a documents-only commit skips the build steps of the gate) is answered by the person's rule 3 of 2026-12-24
     (`history/2026-12-24-check-rules.md`; `c.sh` changed the same day). Needed: yes or no to each of T2 (the commit's own
     gate pass counts for the candidate check's tip), T3 (run-all and the soaks reuse a same-day pass of the same code),
     T4 (a merge that leaves the Linux binaries unchanged skips run-all), T5 (the install self-test installs the dry
     run's archive), and to the `tools/release.sh` refusal of a patch version whose protocol changed (RULES #177).
   - Follows: each yes is a small stage of its own that changes the named script, its self-test and RULES; each no
     changes nothing. Until then every check runs as now.
29. **Restart into a new protocol while the old daemon runs** (2026-12-23, stage REL121, `history/2026-12-23-rel121.md`).
   - Built (no decision needed): before an update the panel names what keeps the daemon up (sessions in other windows,
     sessions without a window), Download takes a second press, Restart's first press selects Later. Nothing is ended.
   - Left for you, because it changes the restart path of DESIGN §3.17: after "Restart now" (`restart_after_close`)
     the window waits 15 s for the daemon, then starts the new version anyway; with another protocol it ends at once and
     is rolled back. Also not named: a daemon kept up only by `tailnet-listen` (the session list does not show it).
   - Recommended: when the daemon still runs after 15 s and the release's protocol differs, do not start the new
     version; start the running version again with the note "the new version waits: N session(s) still run" and keep
     the update ready (no rollback, nothing ended), with a unit test of the decision. Other options: leave it (the new
     row warns before), or wait longer.
   - Follows: yes, a small stage in `updater.rs` with its test and a CHANGELOG line; no, nothing changes.
31. **The git screen after G1** (2026-12-24, stage G1, `design/19-git-screen.md`, record `history/2026-12-24-g1.md`).
   - Done: G1 approved (DESIGN §2, G1's scope) and built with §19.9's recommendations: the installed `git`, the
     repositories of tabs, tasks and `git-repos`, read only, no credential.
   - Answered 2026-12-24 12:52 KST: (a) and (b), "둘 다 권고대로" (fetch in a tab; G2 with design/19's G2 scope;
     G3 to G5 not in that answer), verbatim in `history/2026-12-24-gf.md`; fetch built in stage GF.
   - Needed: (c) where G4's GitLab part is checked (`glab` is not installed on the Windows PC). A later message of
     2026-12-24 answers it (pauli where possible, stopping at any login; not G4's start): it goes into the decision
     record after G2.
   - Follows: (c) waits for G4.
32. **G3 of the git screen: what it needs decided** (2026-12-24, stage G2, `design/19-git-screen.md` §19.8, record
   `history/2026-12-24-g2.md`; G3 not started: the person's instruction of 16:16 KST put the scope at G2).
   - G3 in design/19: pull and push in a tab, merge and rebase with `haetty merge`'s pattern, the conflict view.
   - Needed: (a) G3's scope as a DESIGN §2 change, with new frames and the Git frames' keys lines changing again
     (recommended: yes, §19.8's scope). (b) push: only the current branch to its upstream, in a tab; a branch without an
     upstream asks on the reserved line naming remote and branch (`git push -u REMOTE BRANCH`, `y` to run); never
     `--force` or `--force-with-lease` (recommended), or a forced push behind a named confirmation. (c) pull:
     `--ff-only` only (recommended, as design/19) or also `--rebase`. (d) merge and rebase of any listed repository: run
     by the screen (`merge --no-edit`, `rebase`), a conflict leaves the operation open and opens the conflict view, `A`
     aborts (recommended; `haetty merge` aborts at once and runs the gate, which stays for task worktrees only), or both
     in a tab. (e) the conflict view: ours and theirs side by side with the base on a key, ours/theirs per hunk written
     to the file, `git add` marks it resolved, free editing in a tab with the person's editor (recommended), or an editor
     inside haetty.
   - Follows: with (a) G3 starts as a stage of its own; each other answer sets that part; until then the screen keeps
     G2's scope.
36. **MV1's Windows reference frames** (2026-12-25, record `history/2026-12-25-windows-mv1.md`).
   - MV1 adds twelve pane frames (`panes-two`, `panes-rows`, `panes-narrow`, `panes-empty`, each also
     `-haetty-classic` and `-ibm-5153-cga-black`) for Linux only; the Windows reftest fails on them on `haetty/mv1`.
     Candidates were written on the Windows PC outside the repository; the 78 existing Windows frames came out
     byte-identical, so only these twelve are new.
   - Needed: your look at the twelve candidate pictures and "승인" (or what is wrong). Frames are a protected area.
   - Follows: yes, they go into `tests/reference/windows/` in a commit of their own that says "protected area,
     approved", on `windows/2026-12-25-mv1`. Also open, no answer needed now: a Windows test of the Git screen needs a
     way to open it without a key (a command line flag or an IPC request), which is kramers' code; until one exists the
     Git screen is checked on Windows by its unit tests and frames only.
