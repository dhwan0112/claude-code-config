# haetty handoff

What the next session needs: the current state, order of stages, PW list, open defects, what the person
decides. Finished stages, dated progress: [history/](history/), one record per stage (CLAUDE.md lists what
else to read and when).

## 1. Current state

- **Version `haetty-v0.12.0` = `fa01b30`** (protocol 32; before it 0.11.0 = `d420be3`, protocol 31; builds need glibc
  2.35 at most): tag and GitHub release published by the person (2026-12-23 03:12 UTC, "Latest", four assets; read
  2026-12-23). Record: [history/2026-12-22-rel12.md](history/2026-12-22-rel12.md).
- **Candidate 0.12.1 = `f5df5c2`** (protocol 32 as 0.12.0; `CANDIDATE … PASS` and the native 1 h soak PASS, 2026-12-23): tag, release, stable are the
  person's, commands in [history/2026-12-23-rel121.md](history/2026-12-23-rel121.md).
- **After 0.12.1** ([WHOME](history/2026-12-23-whome.md)): `start-folder` (default `auto`, `e960d13`) and the Git screen (G1, GF), so the next
  candidate is **0.13.0**, a major: its one-hour soak follows its candidate check (soak rule `9f03755`).
- **Stable:** kramers has **v0.11.0 (`d420be3`)** active (`~/.local/bin/haetty` → `0.11.0-d420be317e76`, no
  `0.12.0-*` folder, read 2026-12-23); the Windows PC has 0.12.0 active (`history/2026-12-23-windows-check.md`). Rollback:
  `tools/install-stable.sh --activate 0.9.0-4abb43c82562`. The 0.8.0 window and daemon of 2026-12-07 still run.
- **Pushed commits that fail the gate:** PW5's 34 Linux commits ([record](history/2026-12-12-pw5-merge.md)); P5's
  `149fe21`..`4ccbd00` (fixed `84572a0`; RULES #143).
- **Development machine: kramers** (ThinkPad T480, Ubuntu 26.04, 8 threads, 29 GB; from 2026-11-10). Per-machine
  values: `tools/machine.sh`. The stable haetty installed here is the person's: no command goes to it.

## Next session

Each stage report names the point(s) of [NORTH-STAR.md](NORTH-STAR.md) it moves; the person's text is in
[STAGES.md](STAGES.md) (the stage at hand only). Roles: kramers (Linux) develops and alone merges into `main`; the Windows PC develops and checks on `windows/<date>-<stage>` branches it pushes (no WSL there), and kramers
runs the Linux gate, check-range and `run-all` on such a branch and merges it, never rewriting its history (the
person, 2026-12-02; OPERATING "Windows": a Linux stage does no Windows-only work, adds a PW line). After
`/clear` the person says "next stage".

Stages:
- **Next:** the person's order. G1, GF (fetch) and G2 (staging, commit, graph, branches, worktrees) done 2026-12-24
  ([G1](history/2026-12-24-g1.md), [GF](history/2026-12-24-gf.md), [G2](history/2026-12-24-g2.md)); G3–G5 wait for item 32. After G2 comes PV (TV0 → MV1 → TV1 → TV2 → MW1 → …, [STAGES](STAGES.md) "PV", decided 2026-12-24), then G3. MV1 (two panes) is built on branch `haetty/mv1`
  ([record](history/2026-12-24-mv1.md)), merged after TV0; the next PV stage is TV1. Open for the person: 2, 3, 10, 11, 23, 26, 27, 29, 31, 32, 34.
- **Done:** every stage up to TS, then D29 (remote install's glibc check, `wait worker --host`'s version
  check; 2026-12-13), B29 (Linux builds for glibc 2.35), TM (protocol 29, 2026-12-14), REL10 (0.10.0, published 2026-12-17), NC (no comments in code, hooks off; 2026-12-16), D1 (2026-12-17; [record](history/2026-12-16-d1.md)), FC (2026-12-18, store; C open: [record](history/2026-12-18-fc.md)), F (timing tests: [record](history/2026-12-18-f-timing-tests.md)); each has its record in [history/](history/).
- **Order** (stage bundle PQ, the person's text of 2026-11-21: [STAGES.md](STAGES.md), "PQ", its common rules and
  each stage's "Added in PQ"; PD and PT are under PQ). "Next stage" is the first one below that is not done; at a
  stage's end its line moves to "Done" (`docs/OPERATING.md`).
  1.–8. **P7's and P8's implementation** (the person, 2026-12-05): R0·R1, R2, T1·P-R1, R3, R4·R5, R6, R7, TS, TM
     (done) → FL (done 2026-12-16) → R8, AD (done 2026-12-17; records [R8](history/2026-12-16-r8.md),
     [AD](history/2026-12-16-ad.md); FL-1·2, R8-1…3 and AD-1 (2026-12-14) given) → D1 (done 2026-12-17; design/16
     22–28, TM-1·2, item 29's build decided 2026-12-13; 30–32 design only). Content, tests, size: design/14 §14.9–§14.11,
     design/15 §15.5; common rules and approvals: STAGES "PQ", "R, T and D". Not in the order: D2, J1–J5.
  9. **P9:** its pieces are built and in 0.11.0 (`haetty merge`, `selection-esc`, the narrow-sidebar mark, the Code Mode
     check). Open: the Windows
     night-run items (`NOT-RUN (foreground)`, the hand-over) go to PW. Added 2026-12-04 (PW4 merge): behind the
     install's junction a running haetty names the junction path for itself (a new window, the hook commands and
     `haetty.path` are then the new version against the old daemon): a second function for the running file.
  10. **PW** below: moved to now by the person (2026-12-02), on the Windows PC; kramers merges its branches.
  Versions: each candidate takes the next number (PQ's 0.5.0–0.7.0 for P4–P6 predate PD and PT).
- **PW: what is left on Windows** (the Windows PC; branches `windows/<date>-<stage>`, merged by kramers).
  `windows/2026-12-02-pw` to `-06-pw5` are merged (pw5 `fb0cdd4` on 2026-12-12). PW6 (2026-12-17) pushed
  `windows/2026-12-17-pw6` (the fourteen frames, the twins `processes`, `fleet`, `links`, `themes`, `remap`,
  `leftovers`, `bridge-measure`, script fixes) and `windows/2026-12-17-wc` (the Rust catch-up, with pw6 merged in;
  GATE fail=0, 715 tests at `6085e05`); the next branch is `windows/<date>-pw7`. Details, results and the gap list:
  [history/2026-12-17-pw6.md](history/2026-12-17-pw6.md).
  - Ran in a window on 2026-12-17 (build of `4b6872b`): the list and what did not run are in the PW6 record.
  - Left: the catch-up on a build of the final tip by the person (`windows-catchup.ps1`, which refuses to start
    under Claude Code); a display scale other than 100 %; `handoff --to new-window` in a window (Linux has no window
    check of it either); a real night of `tools/overnight-soak.ps1` (a major candidate only); a soak's `band:` grid against `status
    --json`'s.
  - R6: `bridge-measure.ps1` (PW6): the bridge adds 0.1 ms, the delay target holds at 20 to 80 ms; still to check: a
    real Linux remote from a Windows window, and `-Runs 3`
  - R4·R5, R7, TS: their frames are recorded (PW6); still to check from a Windows window against a real Linux
    remote: `haetty remote install`, R7's `task new --host`, `handoff --host`, `wait worker --host` and "New task on
    host…" (they use `ssh.exe` and a POSIX shell on the remote only), TS's tailnet way with `tailnet-listen = on`
    (Enter on a device row: the tab, its `ts` mark, the refusal line, the ssh bridge after a refusal, a reopened tab
    set, sleep and wake). The remote side's listener, its LocalAPI named pipe, the Wintun address, the firewall
    prompt and the Task Scheduler entry are kramers' items ([history/2026-12-13-ts.md](history/2026-12-13-ts.md)).
  - TM: checked by `processes.ps1` in a window (PW6), and since `windows/2026-12-17-wc` the rows carry command
    lines as on Linux. By hand still: in a cmd tab, `x` on a child, the `top` row, Esc.
  - R8, AD, P9: frames, Windows load and memory, `dispatch.ps1`, R8's tests on Windows: `windows/2026-12-18-parity`
    ([history/2026-12-18-parity.md](history/2026-12-18-parity.md)). Left: `remote-messages.ps1`'s first window run, the gate on the tip (`tests/relay.rs` needs `windows/2026-12-17-install`).
  - D1: frame `workers-held`; unverified: `tests/mcp.rs` task tests (unix only), `held.sh`, `Role::Task` on pipes.
  - Real devices: a Linux remote from a Windows window (R6), Windows' own OpenSSH server, a host that asks a password
    or OTP, the real Tailscale, a real Claude Code with `HOME` ≠ `USERPROFILE`.
  - F1: a silent console under heavy load (3 of 320 loaded runs) is open; the inheritance race in item 14's
    console (and the bridges tests' 1 of 20 loaded) waits for a decision.
  - Home (`d60d57e`): a Windows twin of `start-folder.sh`; the nine `.ps1` edits only parsed.
  - G1, GF, G2: frames `git-list`, `git-log`, `git-commit`, `git-narrow`, `git-changes`, `git-hunk`, `git-branches`; a twin of `git.sh` (`git.exe` in a tab; staging, commit, CRLF, worktree paths).
  - MV1: reference frames `panes-two`, `panes-two-haetty-classic`, `panes-two-ibm-5153-cga-black`, `panes-rows`,
    `panes-rows-haetty-classic`, `panes-rows-ibm-5153-cga-black`, `panes-narrow`, `panes-narrow-haetty-classic`,
    `panes-narrow-ibm-5153-cga-black`, `panes-empty`, `panes-empty-haetty-classic`, `panes-empty-ibm-5153-cga-black`
    (new); a twin of `panes.sh`; whether Ctrl+Shift+arrows, Ctrl+Shift+Alt+arrows, Ctrl+Shift+\ and Ctrl+Shift+-
    reach haetty on the person's keyboard with the Korean IME on.
  - Open: `integration off` on Windows (branch `windows/2026-12-19-intoff`, pushed, not merged); `windows/2026-12-20-shell` never (profiles merged); R7 to a Windows remote; J1–J3 by `ssh.exe`.
  - 2026-12-22 ([record](history/2026-12-22-windows-check.md)): restore, check, DF4, profiles, updrestart merged; Windows gate `-Light` (dev-commands); 0.12.0's Windows check: [record](history/2026-12-23-windows-check.md).
  - DF1: reference frames `diff-syntax-haetty-classic`, `diff-syntax-ibm-5153-cga`, `diff-syntax-ibm-5153-cga-black`
    (new); `diff.ps1` with a coloured file.
  - DF2: reference frames `diff-dock`, `diff-dock-stacked`, `diff-dock-narrow`, `diff-dock-haetty-classic`,
    `diff-dock-ibm-5153-cga`, `diff-dock-ibm-5153-cga-black` (new); `diff-dock.ps1` with DF3's live tree.
  - AR4: the Hosts screen's `f` with `ssh.exe`; frames `hosts-overlay`, `hosts-ts-row` changed (keys line).

**On hold** (no point moves): the differences to the newest Ghostty (F2), the default engine, H2, slow memory growth;
since PH (2026-11-17) the terminal itself — engine, soaks, look polish, release tools — gets defect fixes only.

## Open defects

- **A7 (kramers 2026-11-06): on Wayland at a fractional scale the first window was about 1/scale of the requested
  grid** (`--cols 80 --rows 24` gave 64x19 at 125 %). Fix in V7 (DESIGN §3.10), passing on X11 (`scale.sh`).
  **Open risk:** the Wayland waiting path has not run on a compositor yet (WSLg needs an idle desktop; [person-checks.md](person-checks.md) item 32).
- winit#4746 workaround to remove once winit has the fix ([pitfalls.md](pitfalls.md)).

