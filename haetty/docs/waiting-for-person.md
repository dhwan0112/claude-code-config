# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`; 2026-12-21: items 18, 20, 21, 22 are in `history/2026-12-21-decisions.md`; 24 and 25 in `history/2026-12-21-decisions-24-25.md`; 28 in `history/2026-12-23-rel121.md`; 30 in `history/2026-12-24-windows-termfolder.md`; 33 in `history/2026-12-24-design20-decisions.md`; 35 in `history/2026-12-24-mv1.md`; 43 and 45 in `history/2026-12-25-orch.md`.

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
44. **Where the queue's runner runs, and how it wakes** (2026-12-25, stage OQ0, `design/22-orchestration-layer.md`
   §22.7.1, §22.7.2).
   - Needed: the runner's placement. Recommended: (B) `haetty orch run`, a client process in a tab the person sees;
     the workers it starts are observable, so its Observe follow wakes it (an Observe reader sees only observable
     sessions' events, daemon lib.rs:606-608; `observe-workers` is off by default); CLI writers poke it; it sets a
     timer only for a start grace or the per-hour window. Other options: (A) inside the daemon, (C) a daemon feature
     later.
   - Follows: (a) B: OQ2 as in §22.7, no protocol change for local work; the runner's workers are readable by plain
     `haetty mcp`. (b) B with workers not observable: the runner reads the session list once a second, a polling
     loop against design/01:25. (c) A or C: a daemon that stays up, git in the daemon, a protocol bump; design/22 is
     rewritten for it.
   - OQ1 (2026-12-25): B is built, with (b)'s poll: `haetty orch run` runs in the foreground and reads the session
     list as an Observe client every 2 s, so its workers need not be observable (design/22 §22.7.2). Still needed:
     whether this departure from design/01:25 stands until the event-driven wake (a candidate, design/22 §22.13.3).
     Recommended: yes, until the wake is built after the merge. Follows: no: the wake comes before OQ1 is used.
46. **The queue's default limits** (2026-12-25, stage OQ0, `design/22-orchestration-layer.md` §22.6.1).
   - Needed: the defaults. Recommended and built as recommended in OQ0's `Limits::default`: active 3, open 6, `heavy`
     2, 12 starts an hour, a start grace of 120 s; config keys `orch-active`, `orch-open`, `orch-per-hour`,
     `orch-resource.NAME` (OQ1).
   - Follows: (a) yes: nothing changes. (b) other numbers: only the defaults and the config table change.
   - OQ1: built as recommended, the keys in the config file (file only), plus `orch-start-grace` (120 s) and
     `orch-max-attempts` (3), and `orch` itself (off). Open as before.
47. **`accept = auto` by default for items a plan adds** (2026-12-25, stage OQ0, `design/22-orchestration-layer.md`
   §22.3.1).
   - Needed: whether a `verified` report with evidence counts as done for dependencies. Recommended: auto for plan
     items, review for propose items; `haetty merge` stays a separate command. Built as recommended in OQ0's model:
     `Spec::new` defaults to auto; `queue::check` refuses a propose add without accept review.
   - Follows: (a) yes: nothing changes. (b) review by default: every item stops at `needs_review` until the person
     accepts it, and its dependents wait.
   - OQ1: unchanged, built as recommended (`haetty orch add` defaults to `--accept auto`).
48. **The grade of each client** (2026-12-25, stage OQ0, `design/22-orchestration-layer.md` §22.5, §22.4.5).
   - Needed: who acts at which grade. Recommended: `haetty mcp --orch NAME` at grade propose, plan only with the
     config `mcp-orch.NAME = plan`; the CLI inside a Claude Code session (`CLAUDECODE` set) at grade plan; the CLI
     without it at grade person (a cooperative mark, like the roles). The grade rules themselves are built as
     recommended in OQ0's `queue::check`: propose may add held, reviewed items, cancel its own unstarted items, pause,
     and resume a brake set at grade propose (the MCP adapter offers no resume tool); plan may also resume a brake of
     grade plan or lower.
   - Follows: (a) yes: OQ5 adds `orch_list`, `orch_decisions`, `orch_wait`, `orch_add`, `orch_pause` and a second named
     exception to the read-only test (mcp.rs:719-737). (b) no MCP writing: only the three reading tools. (c) no person
     grade on the CLI: accepting a review item and releasing the person's brake wait for OQ6's GUI.
   - OQ1: the command-line part is built as recommended (the approval asked for a person and an LLM on the command
     line): a non-empty `CLAUDECODE` gives grade plan, named `llm` or `llm-SESSION`; any other command line is the
     person. The MCP part stays open (OQ5).
49. **Where orchestrator events are written and who reads them** (2026-12-25, stage OQ0,
   `design/22-orchestration-layer.md` §22.4.4).
   - Needed: the place and the readers. Recommended: `<state>/orch/events.log`, the daemon log's line format with its
     own `seq`, read by `haetty orch log [--follow]` at Control level; Observe readers get only `orch list`
     (derived), not raw events. The fields are derived only (built as recommended in OQ0's `events.rs`).
   - OQ1: built as recommended: `<state>/orch/events.log`, written with each journaled operation and read from the
     file by `haetty orch log [--follow]`. The daemon's log is a candidate only (design/22 §22.13.3). Open as
     before.
   - Follows: (a) yes: OQ3 needs no protocol change. (b) the daemon's `events.log`: a new client message (no
     `ClientMsg` appends an event today), a protocol bump, and a rule for sessionless events and Observe readers.
50. **The decisions list feeding Fleet's "Waiting for you"** (2026-12-25, stage OQ0, `design/22-orchestration-layer.md`
   §22.4.3).
   - Needed: whether Fleet's line counts the queue's decisions. Recommended: yes, for orchestrated items; waiting item
     3's rule stays for other tabs.
   - Follows: (a) yes: OQ3 changes Fleet's count and its test. (b) no: `haetty orch decisions` stays a command of its
     own.
   - OQ1: unchanged and open; `haetty orch decisions` is built as a command of its own.
51. **A person-only "close all orchestrated workers"** (2026-12-25, stage OQ0, `design/22-orchestration-layer.md`
   §22.6.4).
   - Needed: whether and when. Recommended: later, as a GUI action only, not in OQ1 to OQ5; the brake already stops
     every new start.
   - Follows: (a) later: the person closes tabs one by one meanwhile. (b) now: a GUI action with its frame, a DESIGN §2
     change.
   - OQ1: the approval asked for stop-all, so `haetty orch stop --close` is built on the command line, the person only
     (refused under `CLAUDECODE`); it closes the live workers' sessions as closing their tabs does. The GUI action
     stays open as asked here.
52. **The `<state>/orch/` folder and the link between an item and its task** (2026-12-25, stage OQ0,
   `design/22-orchestration-layer.md` §22.7.3, §22.7.4).
   - Needed: where the queue lives and how a start is linked to its task record. Recommended: `<state>/orch/`
     (`queue.json`, `journal`, `lock`, a runner lock), and the link in a side file `tasks/tN.orch` written after
     `tasks::create` and before the worker session. The first proposal, a key `orch=` in `tasks/tN.task`, is dropped
     when `tasks::save` rewrites the record (tasks.rs:101), which `coord::make` does for a caller with a parent
     session (coord.rs:363-366).
   - Follows: (a) the side file: no wire type changes; OQ2 writes it. (b) a field `orch` in `Task`: it survives every
     rewrite, but `Task` is a wire type (`Answer::Tasks`), so a protocol bump.
   - OQ1: the folder is built (`queue.json`, `journal`, `lock` and `lock.pid`, `runner/lock` and `runner/lock.pid`,
     `events.log`). The link is neither: the runner names every task `qN: <title>` and finds a crashed start's task by
     that title and its `created_ms` (design/22 §22.7.4): no side file, no wire change. Still needed: whether the
     title link stands. Recommended: yes. Follows: no: the side file of (a) is added.
53. **The queue on screen: the Workers section, or a panel of design/21** (2026-12-25, stage OQ0,
   `design/22-orchestration-layer.md` §22.9).
   - Needed: where item states are shown. Recommended: the Workers section and Fleet first; a panel `Kind::Queue`
     (reusing `workflow::tree`) only after stage LY's panel (`panelview::Kind` on `haetty/layout`) is on main.
     design/21's Workflow view keeps "no fourth source".
   - Follows: (a) Workers first: OQ6 changes the Workers lines only. (b) a panel now: design/21's view list and its "no
     fourth source" text change on that branch.
   - OQ1: unchanged; no screen. The task title `qN: <title>` already shows the item in the sidebar. design/22
     §22.13.3 lists the screen candidates (the Workers words, a brake key) with recommendations.
54. **The commit method of stage OQ0** (2026-12-25, stage OQ0, `design/22-orchestration-layer.md` §22.13, §22.15
   Q12).
   - Needed: whether OQ0's crate may be committed with a plain `git commit` with the hooks on (the crate's tests and
     clippy run by hand first) instead of `tools/stage/c.sh`, a departure from RULES #113. `c.sh` runs the whole
     workspace suite when `Cargo.toml` changes (c.sh:27), beyond RULES #27's "the tests of what it changes".
     Recommended, and used meanwhile: the plain commit.
   - Follows: (a) yes: later stages that only add a crate may do the same, and RULES #113 gains that exception. (b)
     no: the next commit goes through `c.sh` and pays the whole-workspace run; OQ0's commit stays as made.
   - OQ1: committed the same way (hooks on; its tests run by hand on pauli, `docs/history/2026-12-25-orch.md`, "OQ1:
     the queue that runs"). It changes app code too, so (b) would mean one `c.sh` run on the branch before a merge.
55. **`haetty orch run` under `CLAUDECODE`** (2026-12-25, stage OQ1, `design/22-orchestration-layer.md` §22.4.1,
   §22.15 Q13).
   - Built: a command line run by Claude Code may start the runner. The runner starts only items the person added or
     approved, answers no question and never starts a held worker.
   - Needed: whether an LLM may run the runner. Recommended: yes, so the coordinating session can start it in a tab
     the person sees.
   - Follows: (a) yes: nothing changes. (b) no: `orch run` refuses under `CLAUDECODE`, like `orch stop --close`, and
     only the person starts a runner.
56. **What `haetty orch approve` approves** (2026-12-25, stage OQ1, `design/22-orchestration-layer.md` §22.4.1,
   §22.15 Q14).
   - Built: `approve qN` prints what it approved (title, repository, base, the brief's path, size and stored text) and
     binds to no version. An edit by the LLM after the approval takes it back, but an edit between the person's
     `show` and `approve` is approved too.
   - Needed: whether to bind the approval to what the person saw. Recommended: yes, `approve qN --seen V` with a
     version that `show` prints; a model change, no protocol change.
   - Follows: (a) yes: a stage changes `Op::Approve` and `show`, and the queue refuses a stale approval. (b) no: as
     built.
57. **Room in `docs/HANDOFF.md` for OQ1's Windows line** (2026-12-25, stage OQ1, `design/22-orchestration-layer.md`
   §22.12, §22.15 Q15).
   - Built: the end-to-end test is Unix only (its fake agent is a `sh` script). The PW line for a Windows run does
     not fit: with it the always-read files are 24,305 bytes, over the 24,000 that `tools/check-docs.py` allows. The
     line is kept in `docs/code/haetty-gui.md`, in the section of `crates/haetty-gui/tests/orch_queue.rs`.
   - Needed: where the room comes from. Recommended: move a finished stage's lines out of HANDOFF into its record and
     keep the limit.
   - Follows: (a) that: the line goes into HANDOFF with OQ1's commit. (b) a higher limit in `tools/check-docs.py`. (c)
     the line stays out of HANDOFF until the merge.
