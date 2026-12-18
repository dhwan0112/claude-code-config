# haetty handoff

What the next session needs: the current state, order of stages, PW list, open defects, what the person
decides. Finished stages, dated progress: [history/](history/), one record per stage (CLAUDE.md lists what
else to read and when).

## 1. Current state

- **Version `haetty-v0.10.0` = `04b1b9b`** (protocol 29, published by the person 2026-12-17:
  [history/2026-12-16-rel7-rejudge.md](history/2026-12-16-rel7-rejudge.md)). Its builds need glibc 2.35 at most
  (design/16 item 29). `main` after it: FL, SC, R8, AD, P9, D1 (protocol 31).
- **Stable:** kramers has **v0.9.0 (`4abb43c`)**: `~/.local/opt/haetty/0.9.0-4abb43c82562`, replaced by the session
  2026-12-13 after the strict check and the person's OK (rollback: `tools/install-stable.sh --activate
  0.8.0-e47b335eb44c`). The windows open then and their daemon stay 0.8.0 until all close
  ([history/2026-12-13-d29.md](history/2026-12-13-d29.md)).
- **Pushed commits that fail the gate:** PW5's branch, 34 Linux commits (merged 2026-12-12; fixed by `16fcf47`,
  `fb5bda1`, `d40df6d`; list: [history/2026-12-12-pw5-merge.md](history/2026-12-12-pw5-merge.md)). Earlier: P5's `149fe21`..`4ccbd00` (0.6.0 included), step "tests that would break on
  Windows" (`toolset.rs`; fixed `84572a0`); check-range skipped it then (RULES #143 since `3d03df0`).
- **Development machine: kramers** (ThinkPad T480, Ubuntu 26.04, 8 threads, 29 GB; from 2026-11-10). Per-machine
  values: `tools/machine.sh`. The stable haetty installed here is the person's: no command goes to it.

## Next session

Each stage report names the point(s) of [NORTH-STAR.md](NORTH-STAR.md) it moves; the person's text is in
[STAGES.md](STAGES.md) (the stage at hand only). Roles: kramers (Linux) develops and alone merges into `main`; the Windows PC develops and checks on `windows/<date>-<stage>` branches it pushes (no WSL there), and kramers
runs the Linux gate, check-range and `run-all` on such a branch and merges it, never rewriting its history (the
person, 2026-12-02; OPERATING "Windows": a Linux stage does no Windows-only work, adds a PW line). After
`/clear` the person says "next stage".

Stages:
- **Done:** every stage up to TS, then D29 (remote install's glibc check, `wait worker --host`'s version
  check; 2026-12-13), B29 (Linux builds for glibc 2.35), TM (protocol 29, 2026-12-14), REL10 (0.10.0, published 2026-12-17), NC (no comments in code, hooks off; 2026-12-16), D1 (2026-12-17; [record](history/2026-12-16-d1.md)), FC (2026-12-18, store; C open: [record](history/2026-12-18-fc.md)), F (timing tests: [record](history/2026-12-18-f-timing-tests.md)) (TS 2026-12-13, protocol 28; R6·R7 and R4·R5 2026-12-12, 0.9.0 candidate `4abb43c`; P10 2026-12-07 design only:
  [design/16](design/16-fleet.md)); each has its record in [history/](history/). R2's record "For the person" numbers approvals 1–6 (given 2026-12-06; 1–2 used by R3).
- **Order** (stage bundle PQ, the person's text of 2026-11-21: [STAGES.md](STAGES.md), "PQ", its common rules and
  each stage's "Added in PQ"; PD and PT are under PQ). "Next stage" is the first one below that is not done; at a
  stage's end its line moves to "Done" (`docs/OPERATING.md`).
  1.–8. **P7's and P8's implementation** (the person, 2026-12-05): R0·R1, R2, T1·P-R1, R3, R4·R5, R6, R7, TS, TM
     (done) → FL (done 2026-12-16) → R8, AD (done 2026-12-17; records [R8](history/2026-12-16-r8.md),
     [AD](history/2026-12-16-ad.md); FL-1·2, R8-1…3 and AD-1 (2026-12-14) given) → D1 (done 2026-12-17; design/16
     22–28, TM-1·2, item 29's build decided 2026-12-13; 30–32 design only). Content, tests, size: design/14 §14.9–§14.11,
     design/15 §15.5; common rules and approvals: STAGES "PQ", "R, T and D". Not in the order: D2, J1–J5.
  9. **P9, next:** the auto-mode deny path (waiting 4), C11's wiring (waiting 5)
     (`selection-esc`, the narrow-sidebar mark, the Code Mode check are done). The Windows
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
  - Ran in a window on 2026-12-17 (build of `4b6872b`), all passing after script fixes: the `-Window` halves of
    `ssh.ps1`, `tailscale.ps1` (OSC 7501 through ConPTY) and `remote.ps1`; `real-runs.ps1` without `-Real` (the
    editor server, Ctrl+C in a proxied tab, `haetty mcp`, an npm `claude.cmd` worker); `sessions.ps1` (R3's first
    open); `update.ps1`; `processes.ps1` (TM) and `fleet.ps1` (FL); the two ten-minute soaks. The sixty-minute soak and `processes.ps1` on the wc build did not
    run: the screen saver held the desk (no window can come to the front then)
  - Left: the catch-up on a build of the final tip by the person (`windows-catchup.ps1`, which refuses to start
    under Claude Code); a display scale other than 100 %; `handoff --to new-window` in a window (Linux has no window
    check of it either); a real night of `tools/overnight-soak.ps1`; a soak's `band:` grid against `status
    --json`'s.
  - R6: `bridge-measure.ps1` (PW6) gives R6's figures on Windows: the bridge adds 0.1 ms, the delay target holds at
    20, 40 and 80 ms and missed at 10 ms in one of two passes; the idle loads match Linux (decision 19 holds); still to
    check: a real Linux remote from a Windows window, and `-Runs 3`
  - R4·R5, R7, TS: their frames are recorded (PW6); still to check from a Windows window against a real Linux
    remote: `haetty remote install`, R7's `task new --host`, `handoff --host`, `wait worker --host` and "New task on
    host…" (they use `ssh.exe` and a POSIX shell on the remote only), TS's tailnet way with `tailnet-listen = on`
    (Enter on a device row: the tab, its `ts` mark, the refusal line, the ssh bridge after a refusal, a reopened tab
    set, sleep and wake). The remote side's listener, its LocalAPI named pipe, the Wintun address, the firewall
    prompt and the Task Scheduler entry are kramers' items ([history/2026-12-13-ts.md](history/2026-12-13-ts.md)).
  - TM: checked by `processes.ps1` in a window (PW6), and since `windows/2026-12-17-wc` the rows carry command
    lines as on Linux. By hand still: in a cmd tab, `x` on a child, the `top` row, Esc.
  - Decisions: `waiting-for-person.md` items 8 (eight Windows choices) and 9 (a notification when unfocused).
  - R8, AD, P9: frames, Windows load and memory, `dispatch.ps1`, R8's tests on Windows: `windows/2026-12-18-parity`
    ([history/2026-12-18-parity.md](history/2026-12-18-parity.md)). Left: `remote-messages.ps1`'s first window run, the gate on the tip (`tests/relay.rs` needs `windows/2026-12-17-install`).
  - D1: frame `workers-held`; unverified: `tests/mcp.rs` task tests (unix only), `held.sh`, `Role::Task` on pipes.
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
  Tests should stop their daemon in a guard that also runs on panic.

