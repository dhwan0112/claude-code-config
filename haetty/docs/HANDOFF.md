# haetty handoff

What the next session needs: the current state, the order of stages, the PW list, open defects and what the person
decides. Finished stages and dated progress are in [history/](history/), one record per stage (CLAUDE.md lists what
else to read and when).

> **In progress:** stage r4r5 (branch `haetty/r4r5`, worktree `~/projects/claude-code-config-wt/r4r5`; resume point 2026-12-12 after the 16:10 disconnect). On the branch: R4 `e14574d`, R5 `cbccbb2`, release 0.9.0 `2224662`, then a test-guard fix (run-all failed once: the guard dropped `~/.local/bin`, so zig was gone for remote-install.sh's test build). Next: `tools/candidate-check.sh haetty-v0.8.0 HEAD`, the record `docs/history/2026-12-12-r4r5.md`, a merge into `main`; merge `windows/2026-12-06-pw5` (`fb0cdd4`); docs only: R7 → TS → TM, TS design (decision 33), items 29–32; then R6 (`haetty/r6-agent`) and R7 (`haetty/r7-agent`), both uncommitted work; stop after R7.

## 1. Current state

- **0.8.0 candidate = `e47b335`** (R0·R1 and R2, protocol 25; candidate check passed 2026-12-06; the one-hour soak's
  verdict FAIL twice on `scrollback_full` alone — the end sample on libghostty's sawtooth, memory flat; the person
  then set the band rule (`441fa0d`), under which both series pass as `soak-cases`; record
  [history/2026-12-05-r2.md](history/2026-12-05-r2.md)); not tagged: the person tags and runs `release.sh`. `main`
  after it: T1·P-R1 (protocol 26), R3 (protocol 27).
- **Version** **`haetty-v0.7.1` = `2077427`** (protocol 24, published 2026-12-04); older ones: the R4·R5 record,
  "Moved from HANDOFF".
- **Stable (installed by the user):** kramers has **v0.6.0 (`f5cb1c3`)**, installed and running (seen read-only
  2026-12-03 at P6's start: `~/.local/bin/haetty` → `0.6.0-f5cb1c39499f`, the daemon is that binary). Older versions stay
  for rollback. This line changes only when the user installs another.
- **Pushed commits that fail the gate:** P5's `149fe21`..`4ccbd00` (0.6.0 included), step "tests that would break on
  Windows" (`toolset.rs`; fixed `84572a0`); check-range did not run that step then (RULES #143 since `3d03df0`).
- **Development machine: kramers** (ThinkPad T480, Ubuntu 26.04, 8 threads, 29 GB; from 2026-11-10). Per-machine
  values: `tools/machine.sh`. The stable haetty installed here is the person's: no command goes to it.

## Next session

Every stage report names the point(s) of [NORTH-STAR.md](NORTH-STAR.md) it moves; the person's stage text is in
[STAGES.md](STAGES.md) (the stage at hand only). Roles: kramers (Linux) develops and is the only one that merges into
`main`; the Windows PC develops and checks on `windows/<date>-<stage>` branches it pushes (no WSL there), and kramers
runs the Linux gate, check-range and `run-all` on such a branch and merges it, never rewriting its history (the
person, 2026-12-02; OPERATING "Windows": a Linux stage does no Windows-only work and adds a PW line for it). After
`/clear` the person says "next stage".

Stages:
- **Done:** every stage up to P10 (2026-12-07, design only: [design/16](design/16-fleet.md)); each has its record in
  [history/](history/). R2's record "For the person" numbers approvals 1–6 (given 2026-12-06; 1–2 used by R3).
- **Order** (stage bundle PQ, the person's text of 2026-11-21: [STAGES.md](STAGES.md), "PQ", its common rules and
  each stage's "Added in PQ"; PD and PT are under PQ). "Next stage" is the first one below that is not done; at a
  stage's end its line moves to "Done" (`docs/OPERATING.md`).
  1.–8. **P7's and P8's implementation** (the person, 2026-12-05): R0·R1, R2, T1·P-R1, R3 (done) →
     **R4·R5** (next; candidate; items 3–4 approved; R4 shows the last list first) →
     **R6** → **R7** → **TS** (design/14 §14.14, decision 33) → **TM** → **FL** → **R8** → **AD** (P10,
     design/16; TM after 22–28, TM-1·2; 29–32 design only) → **D1**. Content, tests,
     size: design/14 §14.9–§14.11, design/15 §15.5; common rules and approvals: STAGES "PQ", "R, T and D". Not in
     the order: D2, J1–J5.
  9. **P9** tidy-up (token tools, the auto-mode deny path), C11 (merge helper); P19 is done by PT; added 2026-11-22:
     the Code Mode check, `selection-esc`, a mark when the sidebar overlaps for want of width. The Windows
     night-run items (`NOT-RUN (foreground)`, the hand-over) go to PW. Added 2026-12-04 (PW4 merge): behind the
     install's junction a running haetty names the junction path for itself (a new window, the hook commands and
     `haetty.path` are then the new version against the old daemon): a second function for the running file.
  10. **PW** below: moved to now by the person (2026-12-02), on the Windows PC; kramers merges its branches.
  Versions: each candidate takes the next number then (PQ's 0.5.0–0.7.0 for P4–P6 predate PD and PT).
- **PW: what is left on Windows** (the Windows PC; its branches `windows/<date>-<stage>`, merged by kramers).
  `windows/2026-12-02-pw` to `-05-pw4` are merged (last `e4f074e`); the next branch is **`windows/2026-12-06-pw5`** on the new `main` (its brief: "For the Windows PC" in
  [history/2026-12-04-pw4-merge.md](history/2026-12-04-pw4-merge.md); first `proxy_env`'s `PATH`, then the frames).
  - **Open first:** haetty-pty's `a_session_s_program_starts_in_its_job_and_the_closed_console_ends_it` fails on the
    PC from a new console window, `main`'s code too (PW4's record); it stays in the gate.
  - **Owed on an empty desk** (PW4's record, "For the person: what to run"): `coordinator`, `real-claude`, `update`
    again; the two ten-minute soaks with the short soak's numbers, and on `8ba1dcc`'s build; `connections` (never
    run); a window that is not elevated; a display scale other than 100 %.
  - **The one-hour soak** (`windows-catchup.ps1 -Only soak-ghostty -SoakMinutes 60`): owed for the session job
    object (`28f3108`), `3cf5291` and the batch-file command line (`1d46e12`).
  - PW4 merge (2026-12-04): `proxy_env`'s `PATH` on Windows (`3fc42a0`); which `.claude` — one order for haetty,
    `CLAUDE_CONFIG_DIR` then `USERPROFILE` as documented (`fa69d0f` on the PC); `test-guard.ps1` counts a hard link
    once; the `TestDaemon` end, OSC 7 from PowerShell, the worker note there.
  - Left from earlier stages: the second window of `handoff --to new-window` and `messages.ps1` (PT); a real Claude
    Code with the editor server, with Ctrl+C in a proxied tab, starting `haetty mcp`, as an npm `claude.cmd` worker;
    the night-run items from P9 (`tools/overnight-soak.ps1` needs no WSL: its dry run passed, no real night yet);
    `integration off` on Windows (a proposal). Decided 2026-12-03: the session job's rows 9 and 10 stay.
  - P7·P8 (2026-12-05, design): `haetty bridge` with Windows' OpenSSH and the named pipe; a Windows GUI to a Linux
    remote (R6); `tailscale.exe`'s path and the "Tailscale" service (T1); R7 to a Windows remote; J1–J3 by ssh.exe.
  - R0·R1 (2026-12-05): `haetty bridge` on a Windows remote (the named pipe through `Stream`, `haetty.exe`'s standard
    handles under Windows' OpenSSH, a remote command for PowerShell/cmd: today's is POSIX shell words);
    `tests/bridge.rs` is unix-only (an in-process part with `cmd /c`, the sshd part with Windows' `sshd`); `haetty
    remote check` through `ssh.exe`.
  - PA (2026-12-05): `tools/gate.ps1` has no counterpart of the gate's two new steps (`tools/check-docs.py`,
    `tools/check-build-shape.sh`: PE imports against Windows' own DLLs, `Cargo.lock` deny list).
  - R2 (2026-12-05): reference frames `remote-tab-lost`, `remote-tab-asks` (new); ssh's questions on a remote tab's
    line (a terminal for `ssh.exe` there: today none, so a password host cannot log in from a Windows window).
  - T1·P-R1 (2026-12-06): reference frames `hosts-overlay` (now with the Tailscale line), `hosts-exit-node`,
    `ssh-tab-status` (new); `tailscale.exe` found on `PATH` or in `%ProgramFiles%\Tailscale` and the "Tailscale
    service not running" line; a change runs without `sudo` there and a UAC prompt is the person's (nothing elevated
    by haetty); `tailscale.sh`'s counterpart; OSC 7501 in an SSH tab through `ssh.exe` and ConPTY.
  - R3: reference frame `remote-tab-sidebar` (new).
  - The soak verdict's libghostty band (2026-12-06, before T1·P-R1; DESIGN §10.11): `soak-verdict.ps1`'s band and
    `soak.ps1` passing engine, limit and grid were written on kramers and never run (no `pwsh`): run
    `pwsh -File scripts/e2e/windows/test-soak-verdict.ps1` (want `mismatches: 0`, 22 cases), then a short soak and
    check that its verdict prints `band: libghostty-vt 0.2.2 …` with the grid `status --json` gives there.
  - P6 (2026-12-03): reference frames `hosts-overlay`, `ssh-tab-lost` (new); SSH tabs with Windows' own `ssh.exe`
    (`-t` through ConPTY, its exit code 255 on a drop, `haetty ssh`), `ssh.sh`'s counterpart.

**On hold** (no point moves): the differences to the newest Ghostty (F2), the default engine, H2, slow memory growth;
since PH (2026-11-17) the terminal itself — engine, soaks, look polish, release tools — gets defect fixes only.

## Open defects

- **A7 (kramers 2026-11-06): on Wayland at a fractional scale the first window was about 1/scale of the requested
  grid** (`--cols 80 --rows 24` gave 64x19 at 125 %). Fix in V7 (DESIGN §3.10), passing on X11 (`scale.sh`).
  **Open risk:** the Wayland waiting path has not run on a compositor yet (WSLg needs an idle desktop; [person-checks.md](person-checks.md) item 32).
- winit#4746 workaround to remove once winit has the fix ([pitfalls.md](pitfalls.md)).
- A test daemon can outlive an abnormally ended test run: a `threads` test daemon ran 12 h with its folder gone
  (found in V5); 10 daemons of the `ime` e2e runs of 2026-11-16 16:05 still ran on 2026-11-17 (stopped by PID).
  Tests should stop their daemon in a guard that runs on panic too.

