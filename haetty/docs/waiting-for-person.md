# Waiting for the person

What a session needs from the person, one question each: what is needed, and what follows from each answer. Work
that is not blocked goes on meanwhile. An answered question moves, with the answer verbatim, into the record of its
stage in `docs/history/`.

## Open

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
8. **Windows: eight choices before the code is written** (2026-12-17).
   - Needed: the decisions 6–13 of `history/2026-12-17-windows-left.md`, section C (PowerShell and cmd shell
     integration; Windows as a `remote install` target; the integrated look; copy-on-select; `remote check`'s
     questions; a POSIX sshd host; F1 and the inheritance race; `integration off`).
   - Recommended, for a first complete Windows version: 6 say "not on Windows" now, build later; 7 bridge-only;
     8 keep Native; 9 to the clipboard, as on Linux; 10 keep and document; 11 document; 12 accept as known and
     keep the count in the soak; 13 as proposed.
   - Follows: each "build it" becomes a line of section A for kramers; each "document" a README and CHANGELOG line.
     Nothing else in sections A and B waits for these.
9. **Windows: a notification when the window is unfocused** (2026-12-17, PW6's list of what Windows lacks).
   - Today a tab that starts waiting or asking flashes the taskbar only on Windows; Linux also shows a `notify-send`
     notification (README "Notifications"; design/04: "Windows toast notifications are not done").
   - Needed: whether Windows gets one, and which kind.
     - (a) A tray balloon (`Shell_NotifyIconW` with `NIF_INFO`), which Windows 10 and 11 show as a toast. No new
       crate (two more `windows-sys` features); haetty's tray icon is there only while the notice is. Turned off by
       `notifications = false`, as `notify-send` is. Recommended.
     - (b) A real toast (WinRT): needs an AppUserModelID and a Start menu shortcut, so `tools/install-stable.ps1` (a
       protected area) changes, and the `windows` crate.
     - (c) The taskbar flash only, as now.
   - Follows: (a) is a change in `app.rs`'s `notify` for kramers and a look by you (a notification can only be
     seen); (b) a stage of its own; (c) nothing.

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
11. **P9, the e2e scripts' polling waits: convert them to `haetty wait`?** (2026-12-18, stage P9's token item).
   - Today: `scripts/e2e/*.sh` hold 582 `sleep` calls. Most pace a GUI (`key`, `typ`, `shot`: sleeps after xdotool); the
     polling ones are `waitlog` (9 copies, a log file that must hold a text), the sshd's "Server listening" loops and
     the window-focus loops. Polling prints nothing, so it costs no tokens; `haetty wait file PATH --contains TEXT` would
     only make the intent plain and the limit explicit. Nothing here was changed: it cannot be checked without running
     the e2e scripts (a screen, xdotool, a pass of `run-all.sh`), which this stage was not allowed to do.
   - Recommended: no change now. If wanted: a stage that may run `scripts/e2e/run-all.sh` once, converts only the file
     and log waits (`waitlog`, the sshd loops) to `haetty wait file`, never the pacing sleeps.
   - Follows: "no" changes nothing. "convert" is that stage.
12. **Stage FC, a change of only the known-failure list: reuse the other candidate steps too?** (2026-12-18, stage FC).
   - Today: after a change of `tools/known-gate-failures` alone, check-range re-judges its stored results without
     building, but `tools/candidate-check.sh` runs the other steps again (run-all, the two soaks, install, release
     build: about 1 h). The adopted Decision in `history/2026-12-16-faster-candidate-check-proposal.md` covers only
     the re-judging, so the wider reuse was not built.
   - Recommended: no. The candidate is a new commit after a list change, and one hour buys a check of the commit that
     is really published.
   - Follows: "no" changes nothing. "reuse" is a small stage and widens the sentence in CLAUDE.md on what a release
     check may skip.
13. **The update's self-check can meet "Text file busy": fix it in the product?** (2026-12-18, found with the test
    race, `5c6bda8`).
   - Today: `crates/haetty-update/src/flow.rs` writes the probe of a new version, sets its mode and runs it in the
     same process. The GUI starts ssh and git from other threads, so a start in that moment can keep the file open
     for writing and the probe's start is refused (os error 26). It would show as "the new version does not start";
     a second try works. Not seen in real use, only reasoned from the test failure.
   - Recommended: yes, as a small stage: one retry on that one error, with a test. The update path is not in the
     protected list, but it replaces binaries, so it waits for the person's word.
   - Follows: "yes" is that stage. "no" leaves it; the note stays in `pitfalls.md`.
