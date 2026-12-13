# haetty handoff

What the next session needs: the current state, the order of stages, the PW list, open defects and what the person
decides. Finished stages and dated progress are in [history/](history/), one record per stage (CLAUDE.md lists what
else to read and when).

> **In progress:** stage TM (branch `haetty/TM`, worktree `~/projects/claude-code-config-wt/TM`). Remaining: design/16 section 16.5 (decisions 27a, 28a; TM-1, TM-2 approved 2026-12-13): ListProcesses and EndProcess (protected TM-1), the process tree plus the HAETTY_SESSION_ID marker, the Processes overlay and sidebar line (DESIGN section 2, TM-2, reference frames), haetty ps, the read-only MCP tool; stop at its end (FL, R8, AD not approved)

## 1. Current state

- **Version** **`haetty-v0.9.0` = `4abb43c`** (protocol 27, published by the person 2026-12-12; its draft made by
  this session at the person's request, the signature theirs: [history/2026-12-12-r4r5.md](history/2026-12-12-r4r5.md)).
  It needs glibc 2.43: not pauli. Builds after B29 (2026-12-13) need 2.35 at most (design/16 item 29). `main` after it: the PW5 merge, RULES #151, R6, R7.
- **Stable:** kramers has **v0.9.0 (`4abb43c`)**: `~/.local/opt/haetty/0.9.0-4abb43c82562`, replaced by the session
  2026-12-13 after the strict check and the person's confirmation (rollback: `tools/install-stable.sh --activate
  0.8.0-e47b335eb44c`). The windows open then, and their daemon, stay 0.8.0 until all are closed
  ([history/2026-12-13-d29.md](history/2026-12-13-d29.md)).
- **Pushed commits that fail the gate:** PW5's branch, 34 commits on Linux (merged 2026-12-12; fixed by `16fcf47`,
  `fb5bda1`, `d40df6d`; list: [history/2026-12-12-pw5-merge.md](history/2026-12-12-pw5-merge.md)). Earlier: P5's `149fe21`..`4ccbd00` (0.6.0 included), step "tests that would break on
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
- **Done:** every stage up to TS, then D29 (fixes after TS: remote install checks glibc, `wait worker --host`
  checks the version, the tailnet test flake; 2026-12-13), B29 (Linux builds for glibc 2.35, 2026-12-13) (TS 2026-12-13, protocol 28; R6·R7 2026-12-12; R4·R5 2026-12-12, 0.9.0 candidate `4abb43c`; P10 2026-12-07 design only:
  [design/16](design/16-fleet.md)); each has its record in [history/](history/). R2's record "For the person" numbers approvals 1–6 (given 2026-12-06; 1–2 used by R3).
- **Order** (stage bundle PQ, the person's text of 2026-11-21: [STAGES.md](STAGES.md), "PQ", its common rules and
  each stage's "Added in PQ"; PD and PT are under PQ). "Next stage" is the first one below that is not done; at a
  stage's end its line moves to "Done" (`docs/OPERATING.md`).
  1.–8. **P7's and P8's implementation** (the person, 2026-12-05): R0·R1, R2, T1·P-R1, R3, R4·R5, R6, R7, TS (done) →
     **TM** (next) → **FL** → **R8** → **AD** (P10,
     design/16; 22–28, TM-1·2 and item 29's build decided 2026-12-13; FL needs FL-1·2, R8 R8-1…3, AD AD-1; 30–32
     design only) → **D1**. Content, tests,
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
  `windows/2026-12-02-pw` to `-06-pw5` are merged (pw5 `fb0cdd4` on 2026-12-12); the next branch is `windows/<date>-pw6`.
  Details, commands and decisions: [history/2026-12-06-pw5.md](history/2026-12-06-pw5.md).
  - **The one-hour soak** (`windows-catchup.ps1 -Only soak-ghostty -SoakMinutes 60`): owed for the session job
    object (`28f3108`), `3cf5291`, the batch-file command line (`1d46e12`) and a remote tab's `ssh.exe` console
    (`19e1141`).
  - Never run in a window: the `-Window` halves of `ssh.ps1`, `tailscale.ps1` (OSC 7501 through ConPTY) and
    `remote.ps1`; `real-runs.ps1` (the editor server, Ctrl+C in a proxied tab, `haetty mcp`, an npm `claude.cmd`
    worker; `-Real` is the person's decision); the catch-up on a build of the final tip; a display scale other than
    100 %; `handoff --to new-window`'s own flag; a real night of `tools/overnight-soak.ps1`; a soak's `band:`
    grid against `status --json`'s.
  - The session browser's empty first open (R3; `sessions.ps1`'s `open`): fixed by R4 (0.9.0); run `-Only sessions` again.
  - R4·R5 (2026-12-12): reference frame `sessions-hosts-overlay` (new); `haetty remote install` from a Windows window
    (its ssh now without a console window, as `remote check`'s: no passphrase question there).
  - R6 (2026-12-12): `scripts/e2e/bridge-measure.sh`'s figures from Windows (a Windows remote, a Windows client) into
    its record; its relay and `attach` example need a named-pipe endpoint there.
  - R7 (2026-12-12): reference frame `workers-host` (new); `task new --host`, `handoff --host`, `wait worker --host`
    and "New task on host…" use `ssh.exe` and a POSIX shell on the remote only: check them against a Linux remote.
  - TS (2026-12-13, window side): reference frames `remote-tab-ts`, `remote-tab-refused`, `remote-tab-update`,
    `hosts-ts-row` (new). The window's tailnet way is plain TCP and builds here; check it from a Windows window to a
    Linux remote with `tailnet-listen = on` (Enter on a device row: the tab, its `ts` mark, the refusal line, the
    ssh bridge after a refusal, a reopened tab set, sleep and wake). The remote side's listener, its LocalAPI named
    pipe, the Wintun address, the firewall prompt and the Task Scheduler entry are the daemon side's PW items
    ([history/2026-12-13-ts.md](history/2026-12-13-ts.md)).
  - TM (2026-12-14): reference frames `processes-list`, `processes-term`, `processes-refused`, `processes-sidebar`
    (new). In a cmd tab, Ctrl+Shift+K lists the session's job processes. `x` on a child shows `NAME (PID) ended at
    once (TerminateProcess)` and it is gone at the next read; `x` on the `top` row sends nothing. The last line says
    every process in the job is listed. Esc closes, and nothing is read afterwards. Also: `procs.rs`'s job-object reader,
    `haetty ps`, a Windows twin of `scripts/e2e/processes.sh`.
  - Real devices: a Linux remote from a Windows window (R6), Windows' own OpenSSH server as a remote
    (`ssh-host.NAME.shell`), a host that asks a password or OTP, the real Tailscale, a real Claude Code with `HOME` ≠
    `USERPROFILE`.
  - F1: a silent console under heavy load (3 of 320 loaded runs) is open; the inheritance race in item 14's
    console (and the bridges tests' 1 of 20 loaded) waits for a decision.
  - Open: `integration off` on Windows (a proposal); R7 to a Windows remote; J1–J3 by `ssh.exe`.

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

