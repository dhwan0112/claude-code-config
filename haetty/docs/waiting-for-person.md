# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`; 2026-12-21: items 18, 20, 21, 22 are in `history/2026-12-21-decisions.md`; 24 and 25 in `history/2026-12-21-decisions-24-25.md`; 28 in `history/2026-12-23-rel121.md`; 30 in `history/2026-12-24-windows-termfolder.md`; 33 in `history/2026-12-24-design20-decisions.md`.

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
36. **`windows/2026-12-24-wincheck` after 0.12.2** (2026-12-25, stage REL122, record `history/2026-12-25-rel122.md`).
   - The branch (`0fdaeb9`, the Windows PC, 2026-12-24) fixes a Windows defect of the Git screen that 0.12.2 ships (a
     repository found through a worktree shows as `\\?\C:\...`), moves two daemon scripts to the quiet desktop and holds
     the Windows check of `728a741`; Linux binaries unchanged. Its waiting item is numbered 34, which `main` gave to G5.
     Not in the person's list for 0.12.2, so not merged.
   - Needed: merge it after the 0.12.2 tag and make 0.12.3 of it (recommended: the fix is Windows only and the candidate
     check of 0.12.2 stays valid), or merge it now and check a new 0.12.2 candidate (about 2 h more), or leave it.
   - Follows: the first, a merge stage (gate, `check-range --tip-only`, run-all) and a 0.12.3 candidate; the second, the
     same before the tag, replacing this candidate; the third, nothing.
37. **FP's version: 0.13.0 by the rule, or a 0.12.x** (2026-12-25, stage FP, record `history/2026-12-25-fp.md`;
   numbers 37–43 are this branch's, 37–42 were 35–40 before its rebase onto `main` `c8dbc43`, whose highest is
   REL122's 36; they may be renumbered on merge, as unmerged branches hold other items 35 to 41).
   - Needed: which release carries IBM Plex as the default font. SELF-HOSTING's rule makes "a changed default that
     changes what the person sees" a minor, so 0.13.0 (applied: FP's CHANGELOG section is "After 0.12.2, for 0.13.0
     (unreleased)"). The 0.12.2 section of the CHANGELOG records your "그 전은 마이너로" as releasing finished work as
     0.12.x until G1 to G5 are in, which would make FP a 0.12.x: 0.12.3, or the one after it if item 36's Windows
     fix takes 0.12.3.
   - Follows: 0.13.0: nothing changes; FP waits for the 0.13.0 line (after MV1, the 0.12.2 candidate, TV1, G3).
     0.12.x: the CHANGELOG heading and the record's version paragraph change, and FP may go into the next 0.12.x
     candidate.
38. **FP: Plex Sans KR for every missing glyph, or for Hangul only** (2026-12-25, stage FP).
   - Needed: built is (a): IBM Plex Sans KR first in the fallback list for every glyph Plex Mono lacks, so besides
     Hangul also ● ○ ≡ ★ ※ ①, CJK punctuation and fullwidth forms come from the proportional Sans KR (the frames and
     side-by-sides show it). (b): Sans KR only for Hangul, the symbols from the fonts of before.
   - Recommended: (a), your "폰트는 항상 ibm plex계열로".
   - Follows: (a): nothing changes. (b): a Hangul-only preference in `font.rs` and a fingerprint suffix, then the Linux
     frames are re-recorded again under the same font-only checks.
39. **FP: a written `font-family` keeps its Latin face, but Hangul now comes from Plex Sans KR** (2026-12-25, stage FP).
   - Needed: whether that is right. The fallback list cannot be written in the config, so `font-family = DejaVu Sans
     Mono` keeps DejaVu for Latin and gets Plex Sans KR for Hangul and missing symbols when Sans KR is installed.
   - Recommended: accept it (the family is used as written; the fallback is the Plex family as Q14 asked).
   - Follows: yes: nothing changes. No: with a written family the fallback list of before applies (a small `font.rs`
     change and a test; no frame changes, since the frames use no written family).
40. **FP: bundling Plex** (2026-12-25, stage FP).
   - Needed: whether haetty should ship Plex. Built: nothing bundled (Q14's naming option). Plex is SIL OFL 1.1 with
     the Reserved Font Name "Plex": unmodified files may be bundled with the licence text, a subset may not keep the
     name. Plex Mono's four faces are 565 080 B, Plex Sans KR's two 1 933 536 B (+15.2 % with all six, on a binary
     already over its budget). A Windows PC without Plex keeps Cascadia Mono and Malgun Gothic.
   - Recommended: no bundling.
   - Follows: no: nothing changes; Plex is installed by hand where wanted. Yes: a later minor stage bundles the
     unmodified Plex Mono faces with the OFL text in `THIRD-PARTY-NOTICES.md` (about +0.57 MB), Sans KR left to the
     system.
41. **FP: the PNGs in `docs/look` and `docs/theme` are not regenerated** (2026-12-25, stage FP).
   - Needed: whether the existing look dumps and theme pictures (DejaVu Sans Mono) should be made again in Plex. Only
     the reference frames and FP's own side-by-sides are in Plex.
   - Follows: no: they stay as dated pictures of their stages. Yes: a documents-only commit regenerates them with the
     ignored dump tests and the theme frame dumps.
42. **FP: Plex Sans KR is a per-user install on kramers** (2026-12-25, stage FP).
   - Needed: IBM Plex Sans KR is in `~/.local/share/fonts/IBMPlexSansKR/` (Version 1.003), not in a package. A run
     without it (a test `HOME`, another machine, a rebuilt home) gets another font fingerprint and passes the Linux
     reftest without comparing a frame. If Sans KR is upgraded, pixels change under the same fingerprint and the
     reftest fails instead.
   - Recommended: keep it as it is. A skip is not a failure: the reftest prints `reftest: skipped, …` and passes,
     so FP's own runs grep their output for it by hand, and a later check could make a skip fail where Plex is
     expected.
   - Follows: keep: nothing changes. A system-wide install (yours to do; sessions do not install fonts): the same
     fingerprint for every run on kramers. A required-fonts switch for the reftest: a small later stage.
43. **FP: font-caused details in the re-recorded frames** (2026-12-25, stage FP, record `history/2026-12-25-fp.md`).
   - Needed: whether any of these is unacceptable. All 76 Linux frames were re-recorded in Plex (`22c221b`) under your
     approval; none of these changes text, layout or colour, each comes from the font. Pictures, before (DejaVu Sans
     Mono) on the left, after (IBM Plex) on the right:
     - ✓ is Plex Mono's own, trimmed about 1 px at its right edge, and looks like a "V" (all 16 ✓ cells):
       `docs/look/fp-claude-sidebar.png`.
     - The git graph's ○ sits lower and no longer meets its connector line (git-list, git-log, git-narrow):
       `docs/look/fp-git-list.png`.
     - ◌ in fleet-folded looks almost like ○: `docs/look/fp-circles-zoom.png` (◌ before, ○ before, ◌ after, ○ after,
       16 times enlarged).
     - ○ is fainter: `docs/look/fp-git-list.png`, `docs/look/fp-circles-zoom.png`. □, the window button of the
       integrated title bar, is fainter and narrower (integrated-tabs, integrated-title; not among the pictures).
     - ● and ⚙ are smaller: `docs/look/fp-claude-sidebar.png`. ▸ and ▾ too (fleet-list, remote-tab-sidebar,
       sessions-overlay; not among the pictures).
     - Hangul is larger and neighbouring syllables nearly touch; none is clipped: `docs/look/fp-hangul-preedit.png`,
       `docs/look/fp-hangul-preedit-zoom.png`, `docs/look/fp-inline-diff-hangul.png`, `docs/look/fp-selection.png`.
     - Plain text in Plex, for the whole look: `docs/look/fp-settings.png`,
       `docs/look/fp-diff-syntax-haetty-classic.png`.
   - Recommended: accept them, as what the Plex family draws (Q14). The one that can change a meaning is ◌ next to ○
     in fleet: if the two must stay apart there, fix that one.
   - Follows: all acceptable: nothing changes. One is not: a later fix stage for it, for example drawing ○ ◌ □ ✓ by
     code as box drawing is drawn, or item 38's (b) (the symbols from the fonts of before), then the frames it touches
     are re-recorded again under the same font-only checks.
