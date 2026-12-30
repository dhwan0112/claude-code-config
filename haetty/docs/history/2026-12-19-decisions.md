# The person's answers to the waiting list (2026-12-19)

The person answered the open questions of [../waiting-for-person.md](../waiting-for-person.md) on 2026-12-19. The
answer, verbatim: "전부 권고대로" (all as recommended). It was given to a list that named, for each question, the
recommendation written in the item:

- 5: (a), a setting that runs a gate after the rebase and before the fast-forward;
- 4: two runs (dev instance, haiku);
- 13: a DESIGN §2 change, approved;
- 6: approved;
- 12: (a), leave it;
- 9: (a), a tray balloon;
- 11: yes to both, merge only after the Windows PC confirmed the two pipe assumptions;
- 8: the recommended eight choices;
- 10: not answered here, it still needs the person's own two checks;
- the 250 ms hook test stays as it is.

Items 2 and 3 were not asked and stay open; item 10 stays as written. Numbers in other records keep pointing at the
numbers the items had; this record is where each answered one is now.

## 4. P9, the auto-mode deny check: how many real Claude Code runs

- Question (2026-12-16): the stage text says "look with a real Claude Code, minimally" and names no number; a session
  starts the real claude only where a stage allows "N real runs".
- Answer: the recommendation, 2 runs (dev instance, haiku), in the same session as the Code Mode check (2 runs,
  already allowed), so one login serves both.
- Follows: the hook sequence is recorded and a proposal written (the input hold is a protected area, nothing is
  changed there). It is being done now, in its own commit; this record does not describe its result.
- Done 2026-12-19: [2026-12-19-auto-mode-deny.md](2026-12-19-auto-mode-deny.md). No rule has to change; nothing is
  proposed.

## 5. P9, `haetty merge TASK` (C11): how it learns the gate

- Question (2026-12-16): the stage text says "rebase, fast-forward, the gate in a slot", and haetty has no setting
  that names a gate.
- Answer: the recommendation, (a): a setting `merge-gate = COMMAND`, run in the task's worktree after the rebase and
  before the fast-forward; empty means no gate; a failed gate leaves the base branch where it was. The other options
  (after the fast-forward; no gate in the command) are not taken.
- Follows: the command is wired with the setting. It is being done now, in its own commit; this record does not
  describe its result.
- Done 2026-12-19: the command and the setting are built (`history/2026-12-16-p9.md`, C11). Open: "the gate in a
  slot" (item 14 below).

## 6. `tools/install-stable.sh`: three shellcheck findings (a protected area)

- Question (2026-12-16): review of a spelling-only change, `REF= VERSION= TRIPLE=` written as
  `REF='' VERSION='' TRIPLE=''` (SC1007); no behaviour changes.
- Answer: approved.
- Follows: the change is made in a commit of its own, "protected area, approved", with nothing else in that file. The
  pre-commit hook refused a commit that staged the file until this answer.

## 8. Windows: eight choices before the code is written

- Question (2026-12-17): decisions 6 to 13 of [2026-12-17-windows-left.md](2026-12-17-windows-left.md), section C.
- Answer: the recommended eight. What each says and what follows (the lines are in that record's sections A, B and C,
  and in README and CHANGELOG where the text is a plain statement of today's behaviour):

| C | Decided | Follows |
|---|---|---|
| 6 | Shell integration in PowerShell and cmd: say "not on Windows" now, build it later | README already says "on Windows Git Bash only" and that cmd and PowerShell get none; the sidebar hint's wording for those shells is a to-do (what it says today was not read); the build is a line of section A |
| 7 | A Windows machine as a `remote install` target: bridge-only | nothing is built; README says a Windows host is bridge-only; the refusal's wording "not yet (PW)" in `remote_install.rs` is a to-do for kramers |
| 8 | The integrated title and tab look on Windows: keep Native | nothing is built; README already says `decorations = integrated` is Linux only and means `native` on Windows |
| 9 | Copy-on-select on Windows: to the clipboard, as on Linux | a line of section A (a change in `crates/haetty-gui`, README's `copy-on-select` row now says `true` copies nothing on Windows) |
| 10 | `haetty remote check` cannot ask for a passphrase, a password or a host key on Windows: keep and document | README states it (this commit); CHANGELOG's known problems of 0.10.0 already did |
| 11 | A Windows host behind a POSIX sshd (MSYS, Cygwin) gets no remote tabs: document | README already says "not served"; CHANGELOG's known problems of 0.10.0 already did |
| 12 | F1 (a silent console under heavy load, 3 of 320) and the console inheritance race: accept as known, keep the count in the soak | no stage; a line of section B (the soak keeps the count) |
| 13 | `integration off` on Windows (the line "a claude runs under this tab's shell"), as proposed | a line of section A: a stage (Toolhelp snapshot on a worker thread, DESIGN wording, a Windows frame) |

C7 was reopened on 2026-12-29 towards the change, in the person's words "바꾸는 방향으로 설계 재고 승인":
[2026-12-29-remote-install-win.md](2026-12-29-remote-install-win.md).

## 9. Windows: a notification when the window is unfocused

- Question (2026-12-17): whether Windows gets one and which kind: (a) a tray balloon (`Shell_NotifyIconW` with
  `NIF_INFO`, no new crate, turned off by `notifications = false`); (b) a real toast (WinRT; changes the protected
  `tools/install-stable.ps1`); (c) the taskbar flash only.
- Answer: (a).
- Follows: a line of section A of [2026-12-17-windows-left.md](2026-12-17-windows-left.md): a change in `app.rs`'s
  `notify`, built later on a `windows/*` branch and looked at by the person (a notification can only be seen). It is
  not built here. README's "Windows: no toast notifications" stays true until then.

## 11. The Windows tailnet listener: the Windows transport and `tailnet-setup --uninstall`

- Question (2026-12-18, branch `windows/2026-12-18-tn`, not in main): does TS's protected-area approval cover the
  Windows transport (LocalAPI over the named pipe), and is `haetty remote tailnet-setup --uninstall` wanted.
- Answer: yes to both, with the merge to main only after the Windows PC ran the record's list and the two pipe
  assumptions held (the pipe needs no token; only an administrator can make it:
  `history/2026-12-18-windows-tailnet.md` on that branch, 13 rows).
- Follows: the item stays in the waiting list, shortened, because it is not finished: the branch merges after those
  runs, not before.

## 12. A batch-file program in a network folder starts in `C:\Windows`

- Question (2026-12-18, [2026-12-18-windows-batch-folder.md](2026-12-18-windows-batch-folder.md)): leave it, refuse it,
  or map a drive.
- Answer: (a), leave it.
- Follows: nothing changes; the README sentence stays; the row in [2026-12-17-windows-left.md](2026-12-17-windows-left.md)
  section A is closed.

## 13. The Tailscale line `tailscale: in use by another account`

- Question (2026-12-19, [2026-12-19-tailscale-in-use.md](2026-12-19-tailscale-in-use.md)): is it a DESIGN §2 change.
- Answer: yes, a DESIGN §2 change, approved: one dim line in a place that already shows the state, no new colour,
  layout or event. Only that one line for that one case; the text after a refused change is not approved and not
  built.
- Follows: the record's code and test are applied with their docs and the sentence in
  `docs/design/01-principles-and-outer.md` §2 in a commit of its own ("DESIGN §2 change, approved"); it is the commit
  that carries this paragraph's change, see [2026-12-19-tailscale-in-use.md](2026-12-19-tailscale-in-use.md).

## The 250 ms hook test

- Question: whether `permission_request_is_in_the_daemon_before_the_hook_exits`, a latency budget of 250 ms per
  synchronous hook, should be loosened because it failed 3 of 48 runs at load 60 to 90
  ([2026-12-18-f-timing-tests.md](2026-12-18-f-timing-tests.md), "Tests left alone").
- Answer: as recommended, it stays as it is.
- Follows: nothing changes. A bound that a loaded machine can break is the bound.

## 14. `haetty merge TASK`: "the gate in a slot"

- Question (2026-12-19, after C11 was built): the stage text said "rebase, fast-forward, the gate in a slot". The
  command runs the gate of `merge-gate` once, with no limit on how many gates run at the same time; the slots of
  `tools/heavy.sh` belong to this repository's development and haetty has none. Build a limit, or drop the words?
  Recommended: drop the words; who needs a limit puts a wrapper in `merge-gate`.
- Answer (the person, 2026-12-19): "14번 권고대로".
- Follows: STAGES' C11 line now reads "rebase, the gate of `merge-gate`, fast-forward". No limit is built.

## 15. Rakazo taken out of the roadmap

- Question (2026-12-19): the roadmap and goals named Rakazo as point 4's first target (NORTH-STAR, STAGES' P5 and P8
  text, DESIGN's index rows 6 and 15, design 06 §6). Keep it?
- Answer (the person, 2026-12-19): "로드맵에 라카조 연동 있던거 같은데 그건 빼."
- Follows: NORTH-STAR names no tool in point 4 and row 4 drops "the person's Rakazo steps" from its next step;
  STAGES marks the Rakazo lines "taken out by the person, 2026-12-19" (P5's research is done and stays in history, so
  the note says done instead of deleting); DESIGN's rows 6 and 15 and design 06 §6 say "an outside tool" (06 §6 says
  the milestone is taken out); design 15 says at its top that its Rakazo wording means an outside tool; design 14's
  rule names "an outside tool"; the proposals row on the HTTPS bridge no longer names it. No decision, protocol
  statement or rule changed; DESIGN §2 untouched.
- Left, and why: the records of past stages in `docs/history/` (they happened), CHANGELOG, waiting-for-person.md item 2
  (a fact about the folders on pauli), `crates/` (tests use "rakazo" as a sample name; one reference-frame scene shows
  "held · by rakazo", a protected area), design 15's body (a worked analysis of a released design, D1 is built).
- Open: `docs/CONNECT.md` has a Rakazo part (the "Tools that only take HTTPS" section and the `--tasks rakazo`
  example). It documents a released feature; whether that is roadmap is the person's call. Recommendation: keep it as
  a worked example, reworded later to "a tool" if the person wants.
