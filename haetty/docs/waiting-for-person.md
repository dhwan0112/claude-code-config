# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`; 2026-12-21: items 18, 20, 21, 22 are in `history/2026-12-21-decisions.md`; 24 and 25 in `history/2026-12-21-decisions-24-25.md`; 28 in `history/2026-12-23-rel121.md`; 30 in `history/2026-12-24-windows-termfolder.md`; the earlier 33 (design 20) in `history/2026-12-24-design20-decisions.md`; 32 in `history/2026-12-24-g3.md`; the later 33 (G4) in `history/2026-12-25-g4.md`; 34 in `history/2026-12-25-g5.md`; 35 (MV1) in `history/2026-12-24-mv1.md`; TV1's 33 in `history/2026-12-24-tv1.md`; TV2's 35, 39 and 61 in `history/2026-12-24-tv2.md`; 42 in `history/2026-12-24-mw1.md`.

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
36. **`windows/2026-12-24-wincheck` after 0.12.2** (2026-12-25, stage REL122, record `history/2026-12-25-rel122.md`).
   - The branch (`0fdaeb9`, the Windows PC, 2026-12-24) fixes a Windows defect of the Git screen that 0.12.2 ships (a
     repository found through a worktree shows as `\\?\C:\...`), moves two daemon scripts to the quiet desktop and holds
     the Windows check of `728a741`; Linux binaries unchanged. Its waiting item is numbered 34, which `main` gave to G5.
     Not in the person's list for 0.12.2, so not merged.
   - Needed: merge it after the 0.12.2 tag and make 0.12.3 of it (recommended: the fix is Windows only and the candidate
     check of 0.12.2 stays valid), or merge it now and check a new 0.12.2 candidate (about 2 h more), or leave it.
   - Follows: the first, a merge stage (gate, `check-range --tip-only`, run-all) and a 0.12.3 candidate; the second, the
     same before the tag, replacing this candidate; the third, nothing.
   - 2026-12-26 (stage REL123): the 0.12.3 candidate is `main` `2bde57b` without this branch, as its request named, so
     the first answer now means a later 0.12.x; the branch also holds the first-tabs start fix and the dispatch lock fix
     for Windows (CHANGELOG 0.12.3, "Known problems").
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
62. **The system bar: the picture of (나) on the screen** (2026-12-26; answered in part 2026-12-27, record
   `history/2026-12-26-sysbar.md`, "2026-12-27"; design/23 §23.4, §23.18, §23.6).
   - Answered 2026-12-27: the layout is (나) (`sb-na-right-cc-sidebar`), not the recommended (가1): on the right
     beside the docked sidebar a block at the sidebar's bottom, without the docked sidebar and on the left (가1)'s last
     row. It is drawn so on `haetty/sysbar`, ahead of the approval; pictures of the real window in `docs/look/sb-real-*`
     (design/23 §23.6) and all 132 in `/home/kim/m4/sysbar-look/`.
   - Needed: your approval of a real-window picture, or another candidate.
   - Follows: approved, the DESIGN §2 text of §23.14 and the reference frames of §23.15 in your own "DESIGN §2 change,
     approved" commit, then the merge into `main`; another candidate, only the placement module
     `crates/haetty-gui/src/sysbar_place.rs` (an `At` arm), its tests and the pictures change (design/23 §23.19).
63. **The system bar: one line or two** (2026-12-26, design/23 §23.7): decided by 62's answer (나), 2026-12-27.
   - The block beside the docked sidebar has two lines (CPU and RAM, then the cards), more when the cards need them;
     the (가1) row without the sidebar has one line, and a second row only when one row cannot hold every card at the
     narrowest rung. Nothing to answer unless you want the (가1) row in two lines too.
64. **The system bar: on by default** (2026-12-26, design/23 §23.12).
   - Needed: confirm `sysbar = on` as the default, as you asked. With (나) it costs no row beside the docked sidebar
     (the sidebar's footer moves up by the block's rows) and one row of every session without it.
   - Recommended: on (your request).
   - Follows: on, nothing to change; off, the bar shows only after `sysbar = on`.
65. **The system bar: the default side** (2026-12-26, your change of the same day; design/23 §23.12).
   - Needed: confirm `sysbar-position = right` as the default (as you asked), with `left` as the other value, applied
     while running.
   - Recommended: right.
   - Follows: right, as built; left, only the default changes.
66. **The system bar: a card plugged in or removed** (2026-12-26, design/23 §23.9; `sb-ga1-*-hot-*.png`).
   - Needed: the cells frozen until your next act (a removed card shows `--`, a new one appears after a resize, a
     setting change or a restart), or a new card shown at once at the bar's outer end (moving only the hint place's
     bound).
   - Recommended: frozen until the next act (nothing moves on an event).
   - Follows: frozen, as built in `Slots`; at once, `Slots` follows the measurement's card list.
67. **The system bar: which machine** (2026-12-26, design/23 §23.10).
   - Needed: whether the bar always shows the machine the window runs on, or later the active remote tab's host.
   - Recommended: this machine; the remote host needs a daemon query, which is a protocol change, and ssh tabs without
     a daemon cannot give the values.
   - Follows: this machine, nothing more; the remote host, a stage of its own with a protocol change.
68. **The system bar: the narrowest windows** (2026-12-26, design/23 §23.8; `sb-ga1-*-ladder-*.png`,
   `sb-real-*-ladder-48-*`, `sb-real-*-six-w40-*`).
   - Needed: what yields on the (가1) row when the window cannot hold the bar's values-only form and a 24-column hint
     place (under 52 columns with five cells): the hint place (a hint is drawn over the row above while it shows), the
     bar (it vanishes while a hint shows), or a second reserved row. A card is never cut: when one row cannot hold
     every card at the narrowest rung, the bar takes a second row (your rule of 2026-12-27).
   - Recommended: the hint place yields.
   - Follows: as drawn; otherwise `Bar::yielded` is read the other way.
69. **The system bar on Wayland while hidden** (2026-12-26, design/23 §23.11).
   - Needed: winit reports neither occlusion nor minimising on Wayland, so the sampler keeps reading at its interval
     while the window is covered or minimised there; keep that, or pause it on focus loss on Wayland only.
   - Recommended: keep sampling (about one small read per second); pausing on focus loss would make the bar show `--`
     each time the window regains focus.
   - Follows: keep, nothing to change; pause, a Wayland-only rule in SB1.
70. **The system bar: display-only adapters** (2026-12-26, design/23 §23.3; the measurement survey's open decision 1).
   - Needed: whether physical adapters that only drive a display (a server's BMC adapter such as ast or mgag200, the
     Windows Basic Display Adapter on a card without its driver) get a cell.
   - Recommended: excluded, as virtual adapters are.
   - Follows: excluded, in the measurement module's filter; included, they show with their names (often `--`).
71. **The system bar: the card order** (2026-12-26, design/23 §23.3; the measurement survey's open decision 2).
   - Needed: the cards in PCI address order (the same after every restart) or discrete cards first.
   - Recommended: PCI address order.
   - Follows: PCI order, as the measurement module sorts; discrete first, one sort key more.
72. **The system bar: `pdh.dll` in the build-shape gate: answered 2026-12-27, approved** (record
   `history/2026-12-26-sysbar.md`, "2026-12-27"; design/23 §23.13).
   - Done in the commit that draws the bar: `pdh` added to `dll_ok` in `tools/check-build-shape.sh`, two self-tests
     in `tools/test-check-docs.sh`; no other library or rule changed. The Windows release `haetty.exe` imports
     `pdh.dll` and nothing else new; `haetty-headless.exe` is unchanged.
73. **The system bar: the mark for two cards of one name** (2026-12-26, record `history/2026-12-26-sysbar.md`).
   - Needed: whether two cards of one model show as `7800#1` and `7800#2` (6 characters, PCI order) or with another
     mark.
   - Recommended: `#1`, `#2`.
   - Follows: as built in `sysusage::number_duplicates`; another mark changes that function and the cell width the bar
     reserves.
74. **The new window's focus on Wayland and X11** (2026-12-26, record `history/2026-12-26-sysbar.md`).
   - Needed: whether to add activation tokens later, so the window Ctrl+Shift+Enter opens always takes the focus
     (without one, Wayland may open it unfocused, as Move tab to new window can); a Wayland session to check on.
   - Recommended: later, as a phase of its own; not needed for the key to work.
   - Follows: yes, the parent asks for a token on the key, starts the child when it arrives or after a short timeout
     and hands it on in the child's environment; no, nothing changes.
75. **The system bar when another feature collapses the sidebar** (2026-12-27, design/23 §23.17, §23.20; record
   `history/2026-12-26-sysbar.md`, "2026-12-27"; `sb-real-right-collapsed-*`).
   - Needed: `haetty/programs` collapses the sidebar by itself when there is nothing to fill it. With (나) that moves
     the bar from the sidebar's block to the window's last row and takes one row from every session, without your act;
     the terminal size would then change on an event, which your rule of 2026-12-27 excludes.
   - Recommended: `haetty/programs` decides the collapse only at your acts (opening a tab, switching tabs, the
     window's start, a resize), never when a program ends or a list empties.
   - Follows: as recommended, `haetty/programs` reads its "nothing to fill" state at those acts only and then calls
     `relayout()` and `sysbar.freeze()` like Ctrl+Shift+S (design/23 §23.20); if the collapse may follow events, the
     session's size changes then too, against the rule, or the collapsed sidebar keeps its columns blank (no size
     change, but an empty strip).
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
