# haetty handoff

What the next session needs: the current state, order of stages, PW list, open defects, what the person
decides. Finished stages, dated progress: [history/](history/), one record per stage (CLAUDE.md lists what
else to read and when).

## 1. Current state

- **Version `haetty-v0.12.2` = `3303be1`** (protocol 32 as 0.12.1 = `f5df5c2`, 0.12.0 = `fa01b30`; 0.11.0 = `d420be3`,
  protocol 31; builds need glibc 2.35 at most): tag and GitHub release published by the person (2026-12-25 10:33 UTC,
  "Latest"; read 2026-12-26). Record: [history/2026-12-25-rel122.md](history/2026-12-25-rel122.md).
- **Candidate 0.12.3 = `dfe581e`** (protocol 32; MV1, G3, TV1's closing part; the person's 0.12.x exception): check
  PASS 2026-12-26; tag, release, stable are the person's ([history/2026-12-26-rel123.md](history/2026-12-26-rel123.md)).
- **Stable:** kramers has **v0.11.0 (`d420be3`)** active (`~/.local/bin/haetty` → `0.11.0-d420be317e76`, no
  `0.12.0-*` folder, read 2026-12-23); the Windows PC has 0.12.0 active (`history/2026-12-23-windows-check.md`). Rollback:
  `tools/install-stable.sh --activate 0.9.0-4abb43c82562`. The 0.8.0 window and daemon of 2026-12-07 run on.
- **Pushed commits that fail the gate:** PW5's 34 Linux commits ([record](history/2026-12-12-pw5-merge.md)); P5's
  `149fe21`..`4ccbd00` (fixed `84572a0`; RULES #143).
- **Development machine: kramers** (ThinkPad T480, Ubuntu 26.04, 8 threads, 29 GB; from 2026-11-10). Per-machine
  values: `tools/machine.sh`. The stable haetty here is the person's: no command goes to it.

## Next session

Each stage report names the point(s) of [NORTH-STAR.md](NORTH-STAR.md) it moves; the person's text is in
[STAGES.md](STAGES.md) (the stage at hand only). Roles: kramers (Linux) develops and alone merges into `main`; the Windows PC develops and checks on `windows/<date>-<stage>` branches it pushes (no WSL there), and kramers
runs the Linux gate, check-range and `run-all` on such a branch and merges it, never rewriting history (the
person, 2026-12-02; OPERATING "Windows"). After
`/clear` the person says "next stage".

Stages:
- **Next:** the person's order. Git screen G1–G5 done ([G3](history/2026-12-24-g3.md) links G1, G2; [G4](history/2026-12-25-g4.md),
  [G5](history/2026-12-25-g5.md), both merged 2026-12-26). `main` is protocol 34 (G5; 33 kept for TV2's branch, never
  released), so its next version is 0.13.0; 0.12.x fixes go on a branch `rel/0.12` from `haetty-v0.12.3` (or the
  candidate `dfe581e`) by cherry-pick, never merged back (SELF-HOSTING "Releases"). Now PV ([STAGES](STAGES.md) "PV"):
  TV0, MV1, TV1's closing part done (the rest of TV1 with TV2), TV2, MW1 (merged 12-27, `9b7a872`; Windows
  checked there); 0.13.0's candidate `efac9f6` passed ([record](history/2026-12-27-rel130.md)); batches
  1 and 1.5 merged 12-28 ([record](history/2026-12-27-batch1.md)). Open for the person: 2, 3, 10, 11, 23, 26, 27, 29, 31, 37, 38.
- **Done:** every stage up to TS, then D29 (remote install's glibc check, `wait worker --host`'s version
  check), B29 (Linux builds for glibc 2.35), TM (protocol 29), REL10 (0.10.0, published 2026-12-17), NC (no comments in code, hooks off), D1 ([record](history/2026-12-16-d1.md)), FC (store; C open: [record](history/2026-12-18-fc.md)), F (timing tests: [record](history/2026-12-18-f-timing-tests.md)).
- **Order** (stage bundle PQ, the person's text of 2026-11-21: [STAGES.md](STAGES.md), "PQ", its common rules and
  each stage's "Added in PQ"; PD and PT are under PQ). "Next stage" is the first one below that is not done; at a
  stage's end its line moves to "Done" (`docs/OPERATING.md`).
  1.–8. **P7's and P8's implementation** (the person, 2026-12-05): all done up to D1 (2026-12-17); the full item is in
     [history/handoff-sections.md](history/handoff-sections.md). Not in the order: D2, J1–J5.
  9. **P9:** its pieces are built and in 0.11.0 (`haetty merge`, `selection-esc`, the narrow-sidebar mark, the Code Mode
     check). Open: the Windows night-run items go to PW;
     the junction case: [record](history/2026-12-04-pw4-merge.md).
  10. **PW** below: moved to now by the person (2026-12-02), on the Windows PC; kramers merges its branches.
  Versions: each candidate takes the next number.
- **PW: what is left on Windows** (the Windows PC; branches `windows/<date>-<stage>`, merged by kramers).
  `windows/2026-12-02-pw` to `-06-pw5` are merged. PW6 (2026-12-17) pushed
  `windows/2026-12-17-pw6` and `windows/2026-12-17-wc` (Rust catch-up); the next is `windows/<date>-pw7`. Record:
  [history/2026-12-17-pw6.md](history/2026-12-17-pw6.md).
  - Left: the catch-up on a build of the final tip by the person (`windows-catchup.ps1`, which refuses to start
    under Claude Code); a display scale other than 100 %; `handoff --to new-window` in a window; a real night of `tools/overnight-soak.ps1` (a major candidate only); a soak's `band:` grid against `status
    --json`'s.
  - R6: `bridge-measure.ps1` (PW6): the bridge adds 0.1 ms, the delay target holds at 20 to 80 ms; still to check: a
    real Linux remote from a Windows window, and `-Runs 3`
  - R4·R5, R7, TS: their frames are recorded (PW6); still to check from a Windows window against a real Linux
    remote: `haetty remote install`, R7's `task new --host`, `handoff --host`, `wait worker --host` and "New task on
    host…" (`ssh.exe` and a POSIX shell on the remote), TS's tailnet way with `tailnet-listen = on`
    (Enter on a device row: the tab, its `ts` mark, the refusal line, the ssh bridge after a refusal, a reopened tab
    set, sleep and wake). The remote side's listener, LocalAPI pipe, Wintun address, firewall prompt
    and Task Scheduler entry are kramers' items ([history/2026-12-13-ts.md](history/2026-12-13-ts.md)).
  - TM: checked by `processes.ps1` in a window (PW6), and since `windows/2026-12-17-wc` the rows carry command
    lines as on Linux. By hand still: in a cmd tab, `x` on a child, the `top` row, Esc.
  - R8, AD, P9: frames, Windows load and memory, `dispatch.ps1`, R8's tests on Windows: `windows/2026-12-18-parity`
    ([history/2026-12-18-parity.md](history/2026-12-18-parity.md)). Left: the gate on the tip (`tests/relay.rs` needs `windows/2026-12-17-install`).
  - TV1, TV2 (new): `fleet-tailnet`, `remote-tab-view`, `remote-tab-view-hint`.
  - D1: frame `workers-held`; unverified: `tests/mcp.rs` task tests (unix only), `held.sh`, `Role::Task` on pipes.
  - Real devices: a Linux remote from a Windows window (R6), Windows' own OpenSSH server, a host that asks a password
    or OTP, the real Tailscale, a real Claude Code with `HOME` ≠ `USERPROFILE`.
  - F1: a silent console under heavy load (3 of 320 loaded runs) is open; item 14's inheritance race waits for a
    decision.
  - Home (`d60d57e`): a Windows twin of `start-folder.sh`; the nine `.ps1` edits only parsed.
  - G1–G5: frames `git-list`, `git-log`, `git-commit`, `git-narrow`, `git-changes`, `git-hunk`, `git-branches`, `git-conflicts`, `git-conflict`, `git-hub`, `git-remote`, `git-remote-down`; `git-remote.sh`'s twin (`git.sh`'s is `git.ps1`, [record](history/2026-12-27-windows-git-e2e.md)).
  - MV1 (new): `panes-two`, `panes-two-haetty-classic`, `panes-two-ibm-5153-cga-black`, `panes-rows`, `panes-rows-haetty-classic`, `panes-rows-ibm-5153-cga-black`, `panes-narrow`, `panes-narrow-haetty-classic`, `panes-narrow-ibm-5153-cga-black`, `panes-empty`, `panes-empty-haetty-classic`, `panes-empty-ibm-5153-cga-black`; a twin of `panes.sh`; pane chords with Korean IME.
  - TABW: grips, cursor, Hangul widths (history/2026-12-26-tabwidth.md).
  - LY3, LY4 (also `panel.sh`): `layout-panel-diagram`, `layout-panel-diagram-haetty-classic`, `layout-panel-diagram-ibm-5153-cga-black`, `layout-panel-todo-file`, `layout-panel-todo-file-haetty-classic`, `layout-panel-todo-file-ibm-5153-cga-black`, `layout-graph`, `layout-graph-haetty-classic`, `layout-graph-ibm-5153-cga-black`.
  - LY1–LY5 (twins of `strip.sh`, `panel.sh`, `panel-prog.sh`): `layout-strip-narrow`, `layout-strip-narrow-haetty-classic`, `layout-strip-narrow-ibm-5153-cga-black`, `layout-strip-wide`, `layout-strip-wide-haetty-classic`, `layout-strip-wide-ibm-5153-cga-black`, `layout-panel-workflow`, `layout-panel-workflow-haetty-classic`, `layout-panel-workflow-ibm-5153-cga-black`, `layout-panel-todo`, `layout-panel-todo-haetty-classic`, `layout-panel-todo-ibm-5153-cga-black`, `layout-panel-folded`, `layout-panel-folded-haetty-classic`, `layout-panel-folded-ibm-5153-cga-black`, `layout-panel-short`, `layout-panel-short-haetty-classic`, `layout-panel-short-ibm-5153-cga-black`, `layout-panel-diagram`, `layout-panel-diagram-haetty-classic`, `layout-panel-diagram-ibm-5153-cga-black`, `layout-panel-todo-file`, `layout-panel-todo-file-haetty-classic`, `layout-panel-todo-file-ibm-5153-cga-black`, `layout-graph`, `layout-graph-haetty-classic`, `layout-graph-ibm-5153-cga-black`, `layout-panel-program`, `layout-panel-program-haetty-classic`, `layout-panel-program-ibm-5153-cga-black`, `layout-panel-program-confirm`, `layout-panel-program-confirm-haetty-classic`, `layout-panel-program-confirm-ibm-5153-cga-black`.
  - Open: `integration off` on Windows (branch `windows/2026-12-19-intoff`, pushed, not merged); R7 to a Windows remote; J1–J3 by `ssh.exe`.
  - 2026-12-22 ([record](history/2026-12-22-windows-check.md)): Windows gate `-Light` (dev-commands); 0.12.0's Windows check: [record](history/2026-12-23-windows-check.md).
  - LY1 (new): `layout-strip-narrow`, `layout-strip-narrow-haetty-classic`, `layout-strip-narrow-ibm-5153-cga-black`, `layout-strip-wide`, `layout-strip-wide-haetty-classic`, `layout-strip-wide-ibm-5153-cga-black`; a twin of `strip.sh`.
  - LY2: `layout-panel-workflow`, `layout-panel-workflow-haetty-classic`, `layout-panel-workflow-ibm-5153-cga-black`, `layout-panel-todo`, `layout-panel-todo-haetty-classic`, `layout-panel-todo-ibm-5153-cga-black`, `layout-panel-folded`, `layout-panel-folded-haetty-classic`, `layout-panel-folded-ibm-5153-cga-black`, `layout-panel-short`, `layout-panel-short-haetty-classic`, `layout-panel-short-ibm-5153-cga-black`; a twin of `panel.sh`.
  - DF1: reference frames `diff-syntax-haetty-classic`, `diff-syntax-ibm-5153-cga`, `diff-syntax-ibm-5153-cga-black`
    (new); `diff.ps1` with a coloured file.
  - DF2: reference frames `diff-dock`, `diff-dock-stacked`, `diff-dock-narrow`, `diff-dock-haetty-classic`,
    `diff-dock-ibm-5153-cga`, `diff-dock-ibm-5153-cga-black` (new); `diff-dock.ps1` with DF3's live tree.
  - AR4: the Hosts screen's `f` with `ssh.exe`; frames `hosts-overlay`, `hosts-ts-row` changed (keys line).
  - FP: 42 Windows frames to re-record, the 12 tab-row ones among them (item 81,
    [list](history/2026-12-26-fp-draw.md#windows-items)).

**On hold** (no point moves): the differences to the newest Ghostty (F2), the default engine, H2, slow memory growth;
since PH (2026-11-17) the terminal itself — engine, soaks, look polish, release tools — gets defect fixes only.

## Open defects

- **A7 (kramers 2026-11-06): on Wayland at a fractional scale the first window was about 1/scale of the requested
  grid** (80x24 gave 64x19 at 125 %). Fixed in V7 (DESIGN §3.10), passing on X11 (`scale.sh`). **Open risk:** the
  Wayland waiting path has not run on a compositor yet (WSLg needs an idle desktop; [person-checks.md](person-checks.md) item 32).
- winit#4746 workaround to remove once winit has the fix ([pitfalls.md](pitfalls.md)).

