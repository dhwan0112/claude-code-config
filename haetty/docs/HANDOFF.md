# haetty handoff

What the next session needs: the current state, order of stages, PW list, open defects, what the person
decides. Finished stages, dated progress: [history/](history/), one record per stage (CLAUDE.md lists what
else to read and when).

## 1. Current state

- **Version `haetty-v0.13.0` = `efac9f6`** (protocol 34; builds need glibc 2.35 at most): tag and GitHub release
  published by the person (2026-12-27 10:21 UTC, "Latest"; read 2026-12-29). Record:
  [history/2026-12-27-rel130.md](history/2026-12-27-rel130.md).
- **Candidate 0.14.0** (protocol 41), not tagged: [history/2027-01-01-rel140.md](history/2027-01-01-rel140.md).
- **Before it:** 0.12.3 = `dfe581e` (protocol 32; tag and release published 2026-12-26 14:16 UTC;
  [record](history/2026-12-26-rel123.md)), 0.12.2 = `3303be1`, 0.12.1 = `f5df5c2`, 0.12.0 = `fa01b30` (all 32),
  0.11.0 = `d420be3` (31).
- **Stable (as read on 2026-12-30):** kramers has **v0.13.0 (`efac9f6`)** active (`~/.local/bin/haetty` → `0.13.0-efac9f678958`, installed 2026-12-30;
  rollback `tools/install-stable.sh --activate 0.12.3-dfe581ed111b`; the 0.12.2 window and daemon of 2026-12-26 run on);
  the Windows PC has **0.13.0 (`efac9f6`)** active (`Programs\haetty\current` → `0.13.0-efac9f678958`, `0.12.2` kept).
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
- **Next:** the person's order. Now PV ([STAGES](STAGES.md) "PV"): TV0, MV1, TV1's closing part done (the rest of
  TV1 with TV2), TV2, MW1 (merged 12-27, `9b7a872`); 0.13.0's candidate `efac9f6` passed
  ([record](history/2026-12-27-rel130.md)); batches 1 and 1.5 merged 12-28 ([record](history/2026-12-27-batch1.md));
  batch 2 (layout, orch) merged 12-28 ([record](history/2026-12-28-batch2.md)); batch 3 (rcproxy, close-noresize,
  G6A) 12-29 ([record](history/2026-12-29-batch3.md)); batch 4 12-29 ([record](history/2026-12-29-batch4.md));
  batch 5 (devices, RD1; protocol 39) 12-29 ([record](history/2026-12-29-batch5.md));
  batch 6 (`panel-prog-end`, `panel-fps`, `config-ignored`, `measure-panel.ps1`) 12-30 ([record](history/2026-12-30-batch6.md));
  batch 7 (`window-claude-kind`, four Windows e2e branches) 12-31 ([record](history/2026-12-31-batch7.md));
  batch 8 (RD2, `remote install` to Windows; protocol 40) 12-31 ([record](history/2026-12-31-batch8.md));
  batch 9 (`ime-process-key`, `agy-sidebar`) 12-31 ([record](history/2026-12-31-batch9.md)); batch 10 withdrawn;
  batch 11 (`update-start-count`, `agy --continue`) 12-31 ([record](history/2026-12-31-batch11.md));
  batch 12 (`console-prompts`, `reconnect-host`, `tab-ctrl-c`, `update-layout`) 12-31 ([record](history/2026-12-31-batch12.md));
  batch 13 (the tailnet listener on Windows, tailnet links) 01-01 ([record](history/2027-01-01-batch13.md));
  batch 14 (start by word, tab sets, remote links) 01-01 ([record](history/2027-01-01-batch14.md));
  batch 15 (the window not held by a silent host, test folders and handles) 01-01 ([record](history/2027-01-01-batch15.md));
  batch 16 (the password store and `haetty sudo`, the Windows batch, macOS; protocol 41) 01-01 ([record](history/2027-01-01-batch16.md)).
  Fixes to a released version: SELF-HOSTING "Releases". Open for the person:
  [waiting-for-person.md](waiting-for-person.md), "Open".
- **Done:** to TS, D29 to F, G1–G5 ([list](history/2026-12-27-handoff-done.md)).
- **Order** (stage bundle PQ, the person's text of 2026-11-21: [STAGES.md](STAGES.md), "PQ", its common rules and
  each stage's "Added in PQ"; PD and PT are under PQ). "Next stage" is the first one below that is not done; at a
  stage's end its line moves to "Done" (`docs/OPERATING.md`).
  1.–8. **P7's and P8's implementation** (the person, 2026-12-05): all done up to D1 (2026-12-17); the full item is in
     [history/handoff-sections.md](history/handoff-sections.md). Not in the order: D2, J1–J5.
  9. **P9:** built, in 0.11.0; open: the Windows night-run items (PW), the junction case
     ([record](history/2026-12-04-pw4-merge.md)).
  10. **PW** below: moved to now by the person (2026-12-02), on the Windows PC; kramers merges its branches.
  Versions: each candidate takes the next number.
- **PW: what is left on Windows** (the Windows PC; branches `windows/<date>-<stage>`, merged by kramers).
  Merged up to batch 15 ([record](history/2027-01-01-batch15.md), protocol 40; Windows 2359 unit, 72 daemon and 167 gui integration tests).
  On batch 3's tip `02e79e63` on Windows: 1900 unit and 231 integration tests, 45 e2e scripts (1155 checks), 0 failed; not run: `soak`, `update`, `remote-install`,
  `bridge-measure`, a real claude, the scripts that need the desktop in use.
  - Reference frames: every Linux scene has its Windows frame (`tabs-console-host` is Windows' own); AM2's
    `agent-message-waiting` and `palette-take-message` (new) have neither a Linux nor a Windows frame yet.
  - **Open branches, what each waits for, and what the person checks:**
    [the list of 2026-12-29](history/2026-12-29-open-branches.md) (the 19 in work at batch 5, not every unmerged one; read the tips again).
  - Do not run haetty-pty's unit tests at `windows/2026-12-19-sshlink`, `win-old3` `9e272b10` or `sshlink-r`
    `cdb98615`: one starts programs without a bound ([pitfalls.md](pitfalls.md)). `38baf1ad` and `dfa86de0` are bounded.
  - `tailnet.ps1` is on `main` (batch 13). Twin still missing: `remote-install-win.ps1`; which scripts need none and why:
    [windows-left](history/2026-12-17-windows-left.md) section B.
  - Left: the catch-up on a build of the final tip by the person (`windows-catchup.ps1`, which refuses to start
    under Claude Code); a display scale other than 100 %; `handoff --to new-window` in a window; a real night of `tools/overnight-soak.ps1` (a major candidate only); a soak's `band:` grid against `status
    --json`'s.
  - R6: `bridge-measure.ps1` (PW6): the bridge adds 0.1 ms, the delay target holds at 20 to 80 ms; still to check: a
    real Linux remote from a Windows window, and `-Runs 3`
  - R4·R5, R7, TS: their frames are recorded (PW6); still to check from a Windows window against a real Linux
    remote: `haetty remote install`, R7's `task new --host`, `handoff --host`, `wait worker --host` and "New task on
    host…" (`ssh.exe` and a POSIX shell on the remote), TS's tailnet way with `tailnet-listen = on`
    (Enter on a device row: the tab, its `ts` mark, the refusal line, the ssh bridge after a refusal, a reopened tab
    set, sleep and wake). The remote side is built and tested with fakes; the real Tailscale and
    Task Scheduler are the person's checks ([record](history/2026-12-29-windows-tailnet-run.md)).
  - TM: checked by `processes.ps1` in a window (PW6), and since `windows/2026-12-17-wc` the rows carry command
    lines as on Linux. By hand still: in a cmd tab, `x` on a child, the `top` row, Esc.
  - R8, AD, P9: frames, Windows load and memory, `dispatch.ps1`, R8's tests on Windows: `windows/2026-12-18-parity`
    ([history/2026-12-18-parity.md](history/2026-12-18-parity.md)). Left: `tools\gate.ps1` on the tip.
  - D1: checked on Windows ([record](history/2026-12-27-windows-d1-mcp.md); `held.ps1`).
  - Real devices: a Linux remote from a Windows window (R6), Windows' own OpenSSH server, a host that asks a password
    or OTP, the real Tailscale, a real Claude Code with `HOME` ≠ `USERPROFILE`.
  - F1: a silent console under heavy load (3 of 320 loaded runs) and the console inheritance race are accepted as
    known; the soak keeps the count ([record](history/2026-12-19-decisions.md), 8).
  - Home (`d60d57e`): `start-folder.ps1` passes; no run is recorded since for its edits of `settings.ps1`, `soak.ps1` and
    `themes.ps1`.
  - G1–G5: `git.ps1` ([record](history/2026-12-27-windows-git-e2e.md)), `git-remote.ps1` (the fetch in a tab of a posix host is unverified on Windows).
  - MV1: `panes.ps1`; left: pane chords with a Korean IME.
  - TABW: checked on Windows ([record](history/2026-12-27-windows-tabwidth.md)).
  - Open: R7 to a Windows remote; J1–J3 by `ssh.exe`.
  - AR4: the Hosts screen's `f` with `ssh.exe`.

**On hold** (no point moves): the differences to the newest Ghostty (F2), the default engine, H2, slow memory growth;
since PH (2026-11-17) the terminal itself — engine, soaks, look polish, release tools — gets defect fixes only.

## Open defects

- **A7 (kramers 2026-11-06): on Wayland at a fractional scale the first window was about 1/scale of the requested
  grid** (80x24 gave 64x19 at 125 %). Fixed in V7 (DESIGN §3.10), passing on X11 (`scale.sh`). **Open risk:** the
  Wayland waiting path has not run on a compositor yet (WSLg needs an idle desktop; [person-checks.md](person-checks.md) item 32).
- winit#4746 workaround to remove once winit has the fix ([pitfalls.md](pitfalls.md)).

