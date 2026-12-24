# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`; 2026-12-21: items 18, 20, 21, 22 are in `history/2026-12-21-decisions.md`; 24 and 25 in `history/2026-12-21-decisions-24-25.md`; 28 in `history/2026-12-23-rel121.md`; 30 in `history/2026-12-24-windows-termfolder.md`; 33 in `history/2026-12-24-design20-decisions.md`; 35 in `history/2026-12-24-mv1.md`.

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
   - Follows: (c) G4's GitLab part is checked on pauli, where glab 1.141.0 was installed on the person's request of
     2026-12-24 (item 33 (c)).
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
33. **G4 of the git screen (hubs): the approval of its frames and its open choices** (2026-12-24, the person's
   instruction of 2026-12-24 to build G4 and G5 now, `design/19-git-screen.md` §19.8; branch `haetty/G4` on top of
   `haetty/G3`).
   - Built meanwhile on the branch, with the recommendations below: `H` in the repository list opens a Hubs column (pull
     or merge requests and issues of the repository's GitHub and GitLab remotes through `gh` and `glab` `--json`, never
     an API from haetty, never an `auth` command); Enter opens the item in the browser, `C` checks out after `y`, `n`
     opens `gh pr create` / `glab mr create` in a tab.
   - Needed: (a) G4 as a DESIGN §2 change with its frames: `git-hub` new; `git-list` and `git-narrow` change (the
     repository keys line names `H: hubs`, shortened to `w: trees`, `d: diff`). The message of 2026-12-24 limits
     protected areas to what is already approved, so the branch keeps the keys line and the frames as they are and the
     DESIGN §2 entry unwritten until this is answered (recommended: yes, §19.8's G4 scope).
     (b) Open choices, built as recommended: open items only, the newest 30, drafts marked; issues in the same column
     (`i`); hosts other than github.com and gitlab.com named in two file-only settings `git-github-hosts` and
     `git-gitlab-hosts` (gh's and glab's own host files are never read); checkout on a thread after `y`; the list read
     on `H`, `i`, `s`, `r` only, never on a timer; no detail pane (no `view`); create only pull and merge requests.
     (c) A GitLab login: glab 1.141.0 is installed on pauli (`~/.local/bin/glab`, the release's checksum matched, no
     sudo; 2026-12-24). Public projects need no login: `glab mr list` and `glab issue list` with `--output json` were
     read from gitlab.com there. A private project answers `404 Not Found` without a login. No test needs a login; if
     you want a private project checked, run on pauli yourself `glab auth login --hostname gitlab.com` with a token of
     scope `read_api` (`read_repository` too for checkout); haetty and Claude never see it.
   - Follows: (a) yes: one commit with the approval phrase adds the keys line, the frames and the DESIGN §2 entry, then
     G4 merges after G3. No: G4 stays on its branch. (b) each answer changes only that part.
34. **G5 of the git screen (remote repositories): the approval of its protocol, frames and choices** (2026-12-24, the
   same instruction, `design/19-git-screen.md` §19.6, §19.8; branch `haetty/G5` on top of `haetty/G3`).
   - Built meanwhile on the branch: `Query::GetGit { dir, op }` answered by the remote machine's daemon for the
     repositories listed on that machine (its `git-repos`, `mcp-task-repos`, task repositories and live session
     folders; anything else one fixed refusal), six read-only git subcommands with the runner's limits and
     `-c core.fsmonitor=false`; the remote rows under a host header on the Git screen.
   - Needed: (a) G5 as a DESIGN §2 change with new frames `git-remote` and `git-remote-down` (existing Git frames stay
     unchanged), and the protocol bump (recommended: yes). (b) The protocol number and release: G5 takes the next free
     number when it merges (TV2 and MW2 may take 33 and 34 first); one minor release may carry them together
     (recommended); the tag and release stay yours. (c) Open choices, built as recommended: remote Git read only (writes
     run hooks on the other machine from a network message); fetch and pull in a tab on that machine, push not offered;
     hosts shown only while already connected (the screen never connects); with the link down the rows stay dimmed with
     `as of`; `GetGit` only for a `Control` link (a diff shows file contents).
   - Follows: (a) yes: G5's approval commit and its merge after G3 (and after G4 if that is ready first); no: G5 stays
     on its branch. (b), (c): each answer changes only that part.
35. **The window layout as a DESIGN §2 change: strip, split sidebar, panel** (2026-12-24, stage LY,
   `design/21-layout-git-strip-panel.md` §21.1–§21.3, §21.5.8, §21.11 Q1–Q5).
   - Started meanwhile by parallel sessions (screen-independent, stage LY0): the pure layout function, the workflow
     model, the panel view registry and the prototype scenes `lo-*.png` in `/home/kim/m4/layout-look/` (not reference
     frames). Nothing on screen changes.
   - Needed: (a) the strip, the split sidebar and the panel as a DESIGN §2 change with frames from the scenes of §21.8
     and the §2 text of §21.5.8 (recommended: yes, after looking at the PNGs). (b) defaults: `git-strip = off` and
     `sidebar-panel = off`, turned on in your config (recommended: no existing frame changes), or on by default (every
     sidebar frame changes, shown before and after). (c) keep `sidebar-min-cols` 121 and `sidebar-width` 42, so the
     strip shows from 134 columns (recommended), or 122 so the chat never has 79 (today's frames change). (d) the diff
     dock outranks the strip and keeps its threshold of 222 (recommended), or the strip counts first (dock from 234).
     (e) without the docked sidebar the status row comes back under the chat as §2.1 says (recommended), or no status
     row while the strip shows.
   - Follows: (a) yes: one commit of yours with the approval phrase adds the §2 text and the frames, then LY1 starts
     after MV1 and G3 merge; no: LY stays screen-independent. (b)–(e): each answer changes only that rule and the
     scenes are redrawn.
36. **The free panel: one view per window, and when it folds** (2026-12-24, stage LY,
   `design/21-layout-git-strip-panel.md` §21.5.1, §21.11 Q6–Q7).
   - Needed: (a) one active view per window, the built-in views showing the focused tab's data (recommended), or a view
     per tab (a tab switch would start and stop program views). (b) the fold: your fold and unfold apply to the whole
     window (`sidebar-panel-fold = folded` or `open`, Ctrl+Shift+H); in `auto` (the default) a built-in view folds at
     a tab's first frame when it has nothing to show, that tab keeps the decision, so a tab switch or pane focus
     change shows that tab's fold, and a program view is never folded by it (so a tab switch never starts or stops a
     program); no event folds or unfolds (recommended); or one `auto` decision per window at its first frame (the
     split never moves on a tab switch); or a panel that never folds by itself.
   - Follows: (a) sets where the view is kept (the ui state file either way). (b) the recommended rule means a resumed
     tab whose workflow appears after its first frame starts folded and says so on its title row, and that the split
     can move when you switch to a tab decided otherwise (scenes `lo-6-multiview` and `lo-6b-multiview-right`); the
     started `panelview.rs` holds it (`auto`, `open`, `folded`); the other answers change only `panelview.rs`'s fold
     state and the scenes `lo-5`, `lo-6` and `lo-6b`.
37. **Workflow and to-do data: a recorded run, local tabs first, the To-do source** (2026-12-24, stage LY,
   `design/21-layout-git-strip-panel.md` §21.6, §21.11 Q8–Q10).
   - Nothing of Claude Code changes: no hook, no setting; the data is read from hooks already injected and from the
     tab's transcript.
   - Needed: (a) one real Claude Code run in a dev instance that uses TodoWrite, TaskCreate/TaskUpdate and a Workflow,
     recorded with its text removed as a fixture in `crates/haetty-cc/tests/data` (recommended: the shapes of these
     tools are unverified, no fixture has them; a real run needs your approval), or build on the documented shapes and
     correct them later. (b) the GUI reads the active tab's transcript for local tabs and remote tabs show `remote: not
     shown` (recommended); remote data later through `Query::GetPlan`, a protocol bump with a number you give. (c) the
     To-do view shows Claude Code's list of the tab, and your own checklist file when a view names one (recommended),
     or only one of them.
   - Follows: (a) yes: the run is made once in a stage that names it, then LY2 is built on the fixture; no: LY2 is
     built on the documented shapes and marked unverified. (b) and (c) set only the readers.
38. **The program view and the exception to "no animations"** (2026-12-24, stage LY5,
   `design/21-layout-git-strip-panel.md` §21.5.5–§21.5.7, §21.11 Q11–Q12).
   - Needed: (a) the §2.2 wording of §21.5.8: no animations in haetty's own cells; only a program view's cells, named
     in your own config file and started by your Enter, may move, at most `panel-view.NAME.fps` (10, at most 30) times
     a second and not at all while hidden (recommended), or no program view at all; on Wayland, which reports neither
     minimising nor occlusion to winit, a minimised window keeps the capped rate (accept, recommended; or no program
     view on Wayland). (b) the program runs in a PTY owned by the window, invisible to the daemon, Fleet and MCP
     (recommended), not as a daemon session (that needs a protocol bump and `roles.rs`). (c) display only in v1: no
     keys, mouse or wheel reach it (recommended); a keys mode later would read attention like the diff dock and is
     yours to decide. (d) a new or changed command runs only
     after your Enter on a line that shows it (recommended), or every command in the config file runs at once. (e) the
     lifecycle of §21.5.5: it ends on view switch, fold, sidebar hide, window close and quit, keeps running without
     drawing while covered or minimised, and never restarts by itself (recommended).
   - Follows: (a) yes: LY5 is built after LY3 and LY4 with the latency case of §21.5.6 (not measured yet: the
     key-to-present sample is new; the baseline is LY5's own no-panel run; pass: key-to-present p95 at most 1 ms more,
     no sample above 16 ms, a folded panel equal to none) and the Windows check on a `windows/*` branch; no: the
     program view is left out and the panel has built-in views only. (b)–(e): each answer sets that part of LY5.
39. **The Diagram view's scope** (2026-12-24, stage LY4, `design/21-layout-git-strip-panel.md` §21.5.4, §21.11 Q13).
   - Needed: plain text and box-drawing art from a file your config names, drawn verbatim in greys, read on view
     switch, window focus or Enter, at most 1 MiB (recommended); later a small flowchart subset (`A[label] --> B`), or
     never; full mermaid, DOT, PlantUML and images stay out (layout engines, new dependencies, pixels).
   - Follows: the recommended answer is LY4 as written; the subset, if yes, is a stage of its own after LY3, sharing
     the big graph's layout code.
40. **Stage order, keys and your words for the record** (2026-12-24, stage LY, `design/21-layout-git-strip-panel.md`
   §21.9, §21.10, §21.11 Q14).
   - Needed: (a) the order: LY0 (screen-independent) at once, then LY1 after MV1 and G3 merge, then LY2 to LY5, LY6
     only after TV2 and G5 took their protocol numbers (recommended). (b) the keys: Ctrl+Shift+B strip on/off,
     Ctrl+Shift+[ and ] narrow and wide, Ctrl+Shift+J next panel view, Ctrl+Shift+H fold or unfold the panel in every
     tab, `+`/`-` with the sidebar focused for the panel's height (recommended; all rebindable, all in the palette;
     the bracket chords on a Korean Windows layout are unverified). Your Korean words are quoted in design/21 §21.12.
   - Follows: (a) the order goes into STAGES as bundle LY; (b) the keymap defaults.
41. **A sidebar top too short for its sections** (2026-12-25, stage LY, `design/21-layout-git-strip-panel.md` §21.11
   Q15; scenes `lo-2-121.png`, `lo-1-wide.png`).
   - Needed: with the panel open, the top part can be too short. At 121×36 Files shows its title with no rows and
     Workers and Log disappear; at 170×44 Workers shows its title with no task rows. Choose (a) the panel gives up rows
     first (shrinks toward 5, then folds) when the top would cut a section, still only inside a resize you made; (b) a
     section that cannot show a row shows its title with a dim count only, never an empty title; or (c) both
     (recommended).
   - Follows: (a) changes `outer_layout::panel_rows` and the scenes `lo-2`, `lo-1` and `lo-4` to `lo-10`; (b) is a
     `sidebar.rs` change in LY2 and changes today's frames only where a section is cut.
