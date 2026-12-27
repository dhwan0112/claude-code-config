# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`; 2026-12-21: items 18, 20, 21, 22 are in `history/2026-12-21-decisions.md`; 24 and 25 in `history/2026-12-21-decisions-24-25.md`; 28 in `history/2026-12-23-rel121.md`; 30 in `history/2026-12-24-windows-termfolder.md`; the earlier 33 (design 20) in `history/2026-12-24-design20-decisions.md`; 32 in `history/2026-12-24-g3.md`; the later 33 (G4) in `history/2026-12-25-g4.md`; 34 in `history/2026-12-25-g5.md`; 35 (MV1) in `history/2026-12-24-mv1.md`; TV1's 33 in `history/2026-12-24-tv1.md`; TV2's 35, 39 and 61 in `history/2026-12-24-tv2.md`; 42 in `history/2026-12-24-mw1.md`; 56–60 (tab widths) in `history/2026-12-26-tabwidth.md`; 100 and 102 to 108 in `history/2026-12-27-programs.md`; stage LY's answered items (numbered 35 to 41, then 36 to 42 on its branch) in `history/2026-12-25-ly.md`; stage OQ1's answered 43 to 45 and 54 to 57 (its branch's numbers) in `history/2026-12-25-orch.md`, and its open 46 to 53 are 120 to 127 here; 81 (the Windows frames) in `history/2026-12-28-batch2.md`.
stage in `docs/history/`; 2026-12-21: items 18, 20, 21, 22 are in `history/2026-12-21-decisions.md`; 24 and 25 in `history/2026-12-21-decisions-24-25.md`; 28 in `history/2026-12-23-rel121.md`; 30 in `history/2026-12-24-windows-termfolder.md`; the earlier 33 (design 20) in `history/2026-12-24-design20-decisions.md`; 32 in `history/2026-12-24-g3.md`; the later 33 (G4) in `history/2026-12-25-g4.md`; 34 in `history/2026-12-25-g5.md`; 35 (MV1) in `history/2026-12-24-mv1.md`; TV1's 33 in `history/2026-12-24-tv1.md`; TV2's 35, 39 and 61 in `history/2026-12-24-tv2.md`; RD0's 62–65 in `history/2026-12-27-rd-decisions.md`.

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
   - Also: stage TV4 (Linux works the Windows PC's sessions, later, not started) waits for the same run
     (`history/2026-12-25-tv4-plan.md`).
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
   - Follows: (c) G4's GitLab part was checked on pauli, where glab 1.141.0 was installed on the person's request of
     2026-12-24 (`history/2026-12-25-g4.md`, "Real checks").
37. **TV4 (Linux works the Windows PC's sessions): six choices** (2026-12-25, numbered 36 on `haetty/tv2`, chosen overnight from your list,
   `design/21-tv4-linux-works-windows-sessions.md` §21.7, record `history/2026-12-25-tv4-prep.md`). Not started.
   - Needed, each with the recommendation: (1) TS-W and TV4 as two stages (two); (2) a Windows host without an
     `ssh-host.NAME.shell` line (PowerShell by the peer's OS, a written line wins); (3) an OS mark on the device row
     (no); (4) a hint for the second Windows user's or a sleeping PC's missing listener (no new text now); (5) Claude
     Code's observing settings on a daemon-started Windows session (check on the Windows PC first); (6) a posix-shell
     Windows host (`shell = posix` is enough).
   - Also: a key in Fleet or the session browser for a new session on a found device (today only the hosts view,
     `history/2026-12-25-windows-controls-linux.md`); it would need DESIGN §2 text. Recommended: one line in Fleet's
     hint row with `n`, proposed with its frame when you say yes.
   - Follows: "권고대로" sets (1)–(6) as recommended; TV4 still waits for TS-W (item 11) and for TV2 on `main`.
38. **Tailnet links: four small behaviours found overnight** (2026-12-25, numbered 37 on `haetty/tv2`, records `history/2026-12-25-tailnet-drop-tests.md`
   and `history/2026-12-24-tv2.md` "deny closes live connections"). Nothing was changed; each is a small change with
   its test.
   - (a) A daemon that welcomes and then closes at once is tried again every 1 s, because a welcome resets the back
     off (`bridges.rs` `Link::connected`). Recommended: reset only after the link stayed up 10 s.
   - (b) A client that keeps its socket open and never reads is never dropped by the daemon (no write or idle
     timeout). Recommended: end a tailnet client whose writer has been blocked for 60 s; local clients as now.
   - (c) Changing `tailnet-listen` from `on` to `observe` or `off` leaves open tailnet connections until they end.
     Recommended: the re-read closes them by the same rule as `deny`.
   - (d) A re-read that finds tailscaled not ready leaves open connections as they are. Recommended: keep it so
     (the list cannot be judged without the status; a stopped tailscaled ends the links anyway).
   - Follows: "권고대로" makes (a)–(c) one small part of TV2 or the stage after it, and (d) stays.
40. **MW1: does a window closed while others stay open come back at the next start?** (2026-12-25, stage MW1, record
   `history/2026-12-24-mw1.md`, branch `haetty/mw1`).
   - Seen: MW1 restores every window that crashed, was killed, lost its daemon or restarted for an update. For a window
     the person closes, design/20 gives no rule.
   - Needed: no, unless it closed within 5 s of the others (closing all windows, a logout), its tabs going to "Reopen a
     closed tab" (recommended, built); or every closed window comes back; or only the last one closed.
   - Follows: the first, nothing; another answer changes `tabsets::restorable` and case 9 of `windows.sh`.
41. **MW1: closing one tab whose session another window also shows** (2026-12-25, stage MW1, record
   `history/2026-12-24-mw1.md`).
   - Seen: closing a window only detaches a session another window still shows (design/20 §20.5). Closing one tab
     (Ctrl+Shift+W) still ends the session, as today, also when another window shows it.
   - Needed: detach it, with the hint "still open in another window" (recommended), or keep ending it.
   - Follows: detach: a small follow-up in `close_tab` reusing `app_windows::close_plan`; keep: nothing.
74. **FP's version: 0.13.0 by the rule, or a 0.12.x** (2026-12-25, stage FP, numbered 37 on `haetty/fp`, record `history/2026-12-25-fp.md`;
   renumbered 74 to 80 when FP was moved onto MW1 on 2026-12-27, after the other branches' numbers).
   - Needed: which release carries IBM Plex as the default font. SELF-HOSTING's rule makes "a changed default that
     changes what the person sees" a minor, so 0.13.0 (applied: FP's CHANGELOG section is "After 0.12.2, for 0.13.0
     (unreleased)"). The 0.12.2 section of the CHANGELOG records your "그 전은 마이너로" as releasing finished work as
     0.12.x until G1 to G5 are in, which would make FP a 0.12.x: 0.12.3, or the one after it if item 36's Windows
     fix takes 0.12.3.
   - Follows: 0.13.0: nothing changes; FP waits for the 0.13.0 line (after MV1, the 0.12.2 candidate, TV1, G3).
     0.12.x: the CHANGELOG heading and the record's version paragraph change, and FP may go into the next 0.12.x
     candidate.
   - 2026-12-27: FP lands after the 0.13.0 candidate (`main` with TV2 and MW1), so it is in a later release; which one
     comes next after 0.13.0 is the person's (the table `history/2026-12-27-rel140-plan.md` on `haetty/rel130`).
75. **FP: Plex Sans KR for every missing glyph, or for Hangul only** (2026-12-25, stage FP, numbered 38 on `haetty/fp`).
   - Needed: built is (a): IBM Plex Sans KR first in the fallback list for every glyph Plex Mono lacks, so besides
     Hangul also ● ○ ≡ ★ ※ ①, CJK punctuation and fullwidth forms come from the proportional Sans KR (the frames and
     side-by-sides show it). (b): Sans KR only for Hangul, the symbols from the fonts of before.
   - Recommended: (a), your "폰트는 항상 ibm plex계열로".
   - Follows: (a): nothing changes. (b): a Hangul-only preference in `font.rs` and a fingerprint suffix, then the Linux
     frames are re-recorded again under the same font-only checks.
76. **FP: a written `font-family` keeps its Latin face, but Hangul now comes from Plex Sans KR** (2026-12-25, stage FP, numbered 39 on `haetty/fp`).
   - Needed: whether that is right. The fallback list cannot be written in the config, so `font-family = DejaVu Sans
     Mono` keeps DejaVu for Latin and gets Plex Sans KR for Hangul and missing symbols when Sans KR is installed.
   - Recommended: accept it (the family is used as written; the fallback is the Plex family as Q14 asked).
   - Follows: yes: nothing changes. No: with a written family the fallback list of before applies (a small `font.rs`
     change and a test; no frame changes, since the frames use no written family).
77. **FP: bundling Plex** (2026-12-25, stage FP, numbered 40 on `haetty/fp`).
   - Needed: whether haetty should ship Plex. Built: nothing bundled (Q14's naming option). Plex is SIL OFL 1.1 with
     the Reserved Font Name "Plex": unmodified files may be bundled with the licence text, a subset may not keep the
     name. Plex Mono's four faces are 565 080 B, Plex Sans KR's two 1 933 536 B (+15.2 % with all six, on a binary
     already over its budget). A Windows PC without Plex keeps Cascadia Mono and Malgun Gothic.
   - Recommended: no bundling.
   - Follows: no: nothing changes; Plex is installed by hand where wanted. Yes: a later minor stage bundles the
     unmodified Plex Mono faces with the OFL text in `THIRD-PARTY-NOTICES.md` (about +0.57 MB), Sans KR left to the
     system.
78. **FP: the PNGs in `docs/look` and `docs/theme` are not regenerated** (2026-12-25, stage FP, numbered 41 on `haetty/fp`).
   - Needed: whether the existing look dumps and theme pictures (DejaVu Sans Mono) should be made again in Plex. Only
     the reference frames and FP's own side-by-sides are in Plex.
   - Follows: no: they stay as dated pictures of their stages. Yes: a documents-only commit regenerates them with the
     ignored dump tests and the theme frame dumps.
79. **FP: Plex Sans KR is a per-user install on kramers** (2026-12-25, stage FP, numbered 42 on `haetty/fp`).
   - Needed: IBM Plex Sans KR is in `~/.local/share/fonts/IBMPlexSansKR/` (Version 1.003), not in a package. A run
     without it (a test `HOME`, another machine, a rebuilt home) gets another font fingerprint and passes the Linux
     reftest without comparing a frame. If Sans KR is upgraded, pixels change under the same fingerprint and the
     reftest fails instead.
   - Recommended: keep it as it is. A skip is not a failure: the reftest prints `reftest: skipped, …` and passes,
     so FP's own runs grep their output for it by hand, and a later check could make a skip fail where Plex is
     expected.
   - Follows: keep: nothing changes. A system-wide install (yours to do; sessions do not install fonts): the same
     fingerprint for every run on kramers. A required-fonts switch for the reftest: a small later stage.
80. **FP: font-caused details in the re-recorded frames** (2026-12-25, stage FP, numbered 43 on `haetty/fp`, record `history/2026-12-25-fp.md`).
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
   - 2026-12-26: the person chose (가), the drawn marks (`e1abb4b`, record `history/2026-12-26-fp-draw.md`), for ○ ◌ ● □ ▸ ▾ ⚙
     and ✓; the other details listed here (Hangul size, plain text in Plex) have no answer yet.
54. **design/26: more views for the free panel, how they are configured, latency and memory work** (2026-12-26, stage
   LY, `design/26-panel-views-latency-memory.md`, proposed; nothing built).
   - Needed: the answers to §26.5's Q1 to Q11. In short, recommended: (Q1) add the kinds `usage`, `notes` and `tail`,
     reject Git status, Processes, MCP servers and Agent tree; (Q2) `usage` draws block glyphs in the normal grey and
     the existing 80 % / 95 % accent only where a value reaches it; (Q3) one key table per kind, a key of another kind
     refused, file only; (Q4) an error is one dim line in the panel plus a palette list; (Q5) the usage history is
     kept in memory only; (Q6) the 8-hour memory soak on a lab machine you name; (Q7) after measuring, pause the
     sidebar's repeating timers while the window is unfocused or occluded (LY5 found they keep running); (Q8) LY7
     (measure) and LY8 (the key table) first; (Q9) any absolute or `~/` path, regular files only; (Q10) the tail view
     shows only the last lines; (Q11) a small markdown subset, links as plain text.
   - Follows: each answer changes only its part; an approval of Q1 and Q2 is also the DESIGN §2 change for the new
     kinds' frames (candidates named in §26.4: `panel-view-error`, `panel-notes`, `panel-notes-wrapped`,
     `panel-tail`, `panel-tail-empty`, `panel-file-missing`, `panel-usage`, `panel-usage-80`, `panel-usage-none`),
     none of which exists yet; they would be drawn as candidates first. Until answered, LY7 (measurement only, no
     behaviour or screen change) may be built on the branch.
55. **LY5's latency rule needs a quiet machine** (2026-12-26, `history/2026-12-25-ly.md`, "LY5 latency").
   - Needed: a time when kramers is quiet (no other session building; load under 2), or another machine. The panel
     at 30 fps passed design/25's rule on five-round medians (key-to-present p95 26.95 ms against 28.83 ms without a
     panel), but the runs were made at load 3 to 8, where two runs that are equal by construction differ by more than
     1 ms. The command waits for the load by itself: `HAETTY_MEASURE_LOAD=2 scripts/e2e/xvfb.sh bash
     scripts/e2e/measure-panel.sh 300 60 5` (about 15 minutes, light: one GUI under Xvfb).
   - Follows: "run it when quiet", and a session runs it then and records the numbers; a failure means column-span
     damage (§25.5.6's optional step, design/26 C4) before the branch merges. "Accept the medians": the record stays
     as it is.

101. **DESIGN §2 sentences P1 to P4** (2026-12-27, stage programs; text in the record, "Proposed DESIGN §2 text").
   - P1/P2: the colour mark is the one colour an idle screen may show when `program-colour = dot | line`. Pictures:
     `program-colour-window-{off,dot,line}-ibm-5153-cga.png` and `program-colour-window-compare.png`.
   - P3/P4: `sidebar-fold-empty = on` folds a tab's sidebar only at your acts (tab activation, window open).
   - Follows: yes adds the sentences to `docs/design/01-principles-and-outer.md` (protected); no keeps both settings off
     by default as now, and they stay outside §2 until answered.
   - Relayed answer (결재 11): yes, line mark only; the protected commit waits for your word in this session.
120. **The queue's default limits** (2026-12-25, stage OQ0, numbered 46 on `haetty/orch`, `design/27-orchestration-layer.md` §27.6.1).
   - Needed: the defaults. Recommended and built as recommended in OQ0's `Limits::default`: active 3, open 6, `heavy`
     2, 12 starts an hour, a start grace of 120 s; config keys `orch-active`, `orch-open`, `orch-per-hour`,
     `orch-resource.NAME` (OQ1).
   - Follows: (a) yes: nothing changes. (b) other numbers: only the defaults and the config table change.
   - OQ1: built as recommended, the keys in the config file (file only), plus `orch-start-grace` (120 s) and
     `orch-max-attempts` (3), and `orch` itself (off). Open as before.
121. **`accept = auto` by default for items a plan adds** (2026-12-25, stage OQ0, numbered 47 on `haetty/orch`, `design/27-orchestration-layer.md`
   §27.3.1).
   - Needed: whether a `verified` report with evidence counts as done for dependencies. Recommended: auto for plan
     items, review for propose items; `haetty merge` stays a separate command. Built as recommended in OQ0's model:
     `Spec::new` defaults to auto; `queue::check` refuses a propose add without accept review.
   - Follows: (a) yes: nothing changes. (b) review by default: every item stops at `needs_review` until the person
     accepts it, and its dependents wait.
   - OQ1: unchanged, built as recommended (`haetty orch add` defaults to `--accept auto`).
122. **The grade of each client** (2026-12-25, stage OQ0, numbered 48 on `haetty/orch`, `design/27-orchestration-layer.md` §27.5, §27.4.5).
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
123. **Where orchestrator events are written and who reads them** (2026-12-25, stage OQ0, numbered 49 on `haetty/orch`,
   `design/27-orchestration-layer.md` §27.4.4).
   - Needed: the place and the readers. Recommended: `<state>/orch/events.log`, the daemon log's line format with its
     own `seq`, read by `haetty orch log [--follow]` at Control level; Observe readers get only `orch list`
     (derived), not raw events. The fields are derived only (built as recommended in OQ0's `events.rs`).
   - OQ1: built as recommended: `<state>/orch/events.log`, written with each journaled operation and read from the
     file by `haetty orch log [--follow]`. The daemon's log is a candidate only (design/27 §27.13.3). Open as
     before.
   - Follows: (a) yes: OQ3 needs no protocol change. (b) the daemon's `events.log`: a new client message (no
     `ClientMsg` appends an event today), a protocol bump, and a rule for sessionless events and Observe readers.
124. **The decisions list feeding Fleet's "Waiting for you"** (2026-12-25, stage OQ0, numbered 50 on `haetty/orch`, `design/27-orchestration-layer.md`
   §27.4.3).
   - Needed: whether Fleet's line counts the queue's decisions. Recommended: yes, for orchestrated items; waiting item
     3's rule stays for other tabs.
   - Follows: (a) yes: OQ3 changes Fleet's count and its test. (b) no: `haetty orch decisions` stays a command of its
     own.
   - OQ1: unchanged and open; `haetty orch decisions` is built as a command of its own.
125. **A person-only "close all orchestrated workers"** (2026-12-25, stage OQ0, numbered 51 on `haetty/orch`, `design/27-orchestration-layer.md`
   §27.6.4).
   - Needed: whether and when. Recommended: later, as a GUI action only, not in OQ1 to OQ5; the brake already stops
     every new start.
   - Follows: (a) later: the person closes tabs one by one meanwhile. (b) now: a GUI action with its frame, a DESIGN §2
     change.
   - OQ1: the approval asked for stop-all, so `haetty orch stop --close` is built on the command line, the person only
     (refused under `CLAUDECODE`); it closes the live workers' sessions as closing their tabs does. The GUI action
     stays open as asked here.
126. **The `<state>/orch/` folder and the link between an item and its task** (2026-12-25, stage OQ0, numbered 52 on `haetty/orch`,
   `design/27-orchestration-layer.md` §27.7.3, §27.7.4).
   - Needed: where the queue lives and how a start is linked to its task record. Recommended: `<state>/orch/`
     (`queue.json`, `journal`, `lock`, a runner lock), and the link in a side file `tasks/tN.orch` written after
     `tasks::create` and before the worker session. The first proposal, a key `orch=` in `tasks/tN.task`, is dropped
     when `tasks::save` rewrites the record (tasks.rs:101), which `coord::make` does for a caller with a parent
     session (coord.rs:363-366).
   - Follows: (a) the side file: no wire type changes; OQ2 writes it. (b) a field `orch` in `Task`: it survives every
     rewrite, but `Task` is a wire type (`Answer::Tasks`), so a protocol bump.
   - OQ1: the folder is built (`queue.json`, `journal`, `lock` and `lock.pid`, `runner/lock` and `runner/lock.pid`,
     `events.log`). The link is neither: the runner names every task `qN: <title>` and finds a crashed start's task by
     that title and its `created_ms` (design/27 §27.7.4): no side file, no wire change. Still needed: whether the
     title link stands. Recommended: yes. Follows: no: the side file of (a) is added.
127. **The queue on screen: the Workers section, or a panel of design/25** (2026-12-25, stage OQ0, numbered 53 on `haetty/orch`,
   `design/27-orchestration-layer.md` §27.9).
   - Needed: where item states are shown. Recommended: the Workers section and Fleet first; a panel `Kind::Queue`
     (reusing `workflow::tree`) only after stage LY's panel (`panelview::Kind` on `haetty/layout`) is on main.
     design/25's Workflow view keeps "no fourth source".
   - Follows: (a) Workers first: OQ6 changes the Workers lines only. (b) a panel now: design/25's view list and its "no
     fourth source" text change on that branch.
   - OQ1: unchanged; no screen. The task title `qN: <title>` already shows the item in the sidebar. design/27
     §27.13.3 lists the screen candidates (the Workers words, a brake key) with recommendations.

62. **Remote desktops: which way** (2026-12-27, stage RD0, `design/22-remote-desktops.md` §22.4, §22.9 item 1, record
   `history/2026-12-26-rd0.md`; branch `haetty/rd0`, not on `main`; numbered after 61, which another branch uses).
   - Needed: (b) the haetty daemon on kramers and pauli captures the screen and sends it over the existing tailnet or
     bridge link (recommended: no RDP or VNC password in haetty, one protocol for both machines, no SSH tunnel), or
     (a) an RDP client (IronRDP) and a VNC client in haetty, attached to GNOME Remote Desktop and x11vnc, which need
     those servers' passwords.
   - Follows: (b): RD1 is designed as a new session kind on the link (items 63–65). (a): NORTH-STAR's "no
     credentials" condition needs an exception the person words, then RD1 adds the two clients.
63. **Remote desktops: a protocol change for RD1** (2026-12-27, stage RD0, design/22 §22.9 item 2).
   - Needed: yes to a new session kind on the link in RD1, taking the next free protocol number when it merges.
   - Follows: yes: RD1 brings its messages for review with its scope. No: (b) cannot be built.
64. **Remote desktops: the Wayland consent on kramers** (2026-12-27, stage RD0, design/22 §22.9 item 3).
   - Needed: haetty keeps the ScreenCast portal's restore token in its state directory, so the portal asks once
     (recommended), or the portal asks at every opening.
   - Follows: either way the person answers the portal's dialog on kramers once in RD1's first test.
65. **Remote desktops: codecs in RD1** (2026-12-27, stage RD0, design/22 §22.5, §22.9 item 4).
   - Needed: lossless changed tiles, a copy-rectangle message and JPEG for moving tiles, no H.264 (recommended:
     software H.264 of the whole screen took 60–260 ms a frame on kramers' CPU); or OpenH264 built from source
     (+660 KiB, BSD-2; Cisco's patent cover applies only to its own separately downloaded binary).
   - Follows: the first: RD1 without H.264, a hardware encoder later. The second: the person judges the patent
     question first.
   - Also asked (no answer needed before RD1, design/22 §22.9 items 5–7): pauli's haetty daemon is 0.4.1 and needs
     the new version; the quick wins on the machines (a VA-API driver on kramers, x11vnc without `-noxdamage` on
     pauli), each a change the person makes; RD's place after the PV stages or earlier.
89. **May a View connection watch a desktop?** (2026-12-27; asked as 68 in the conversation).
   - Needed: yes or no. RD1 lets only Control open, receive and close desktops (the approved `roles.rs` arms).
   - Follows: no (recommended) keeps it so; yes needs another `roles.rs` change, approved separately.
90. **`scripts/e2e/desktop.sh` in `run-all.sh`** (2026-12-27; asked as 69).
   - Needed: whether the RD1 window test (Xvfb, a fake desktop, latency from the frame's stamp) joins the full window
     tests; it takes about a minute.
   - Follows: yes, and you add the line (run-all is yours); no, and it runs by hand before the merge.
92. **MW1: a window start that cannot take the tab-set lock** (2026-12-27, found on Windows on `main` `9b7a872`, record
   `history/2026-12-24-mw1.md`; number from the Windows board's range).
   - Seen: `start()` (`tabsets.rs:839`) goes on without the lock when `lock()` fails after its 15 s wait. With
     `restore: false` the saved `last` set is removed and w1 is reserved under the holder, with no log line; two such
     starts with `restore: true` both restore w1 and one window stops saving. Needs a holder stalled 15 s; not seen in
     use.
   - Needed: whether, on that error, the window logs a warning and opens as a plain window that touches neither `last`
     nor the rows and does not save (recommended), or another behaviour.
   - Follows: recommended: a fix with both cases as regression tests (the lock wait shortened in tests), written on
     kramers in `haetty/mw1-start-lock-r` from `main` and merged as usual. Separate from `windows/2026-12-27-mw1-lock`.
