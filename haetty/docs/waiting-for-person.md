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

