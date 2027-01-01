# What is left for the Windows version (2026-12-17)

Asked by the person on 2026-12-17: list what is left on Windows, start what can run in parallel on `windows/*`
branches, and say what is blocked or theirs. Compiled by reading HANDOFF's PW list, STAGES "PW", person-checks,
CHANGELOG's "Windows:" lines, dev-commands and the records of PW5, TS, TM and FL, and by comparing file names;
nothing was run. State: `main` at `f579576` (the 0.10.0 candidate `04b1b9b` plus FL, SC and hook fixes).

## Who does what

- **The Windows PC's session** (branch `windows/2026-12-17-pw6`, started 2026-12-17): every `.ps1`
  (`scripts/e2e/windows/`, `tools/*.ps1`), the Windows reference frames, the soaks and all runs on Windows. Rust
  defects it finds go under "For kramers" in its record.
- **kramers** (branch `windows/2026-12-17-kr`): Rust in `crates/` only, checked by cross-compiling
  (`cargo clippy --target x86_64-pc-windows-gnu`), never run. kramers merges both branches (OPERATING "Windows").
- **The person at the Windows PC (KDH02):** section C.

## A. Code that can be written on kramers (cross-compiled only)

| Item | Where | Size | State |
|---|---|---|---|
| A hook or status-line payload with a byte order mark (PowerShell 5.1) is refused | CHANGELOG 0.10.0 known problems; input side of `haetty-cc` | small | in main since `35a9646` (`Json::parse` strips one leading U+FEFF; the Windows run of the hook is left to the Windows PC) |
| `Client::disconnect()` alone does not end a connection on Windows | CHANGELOG 0.6.0 known problems; `haetty-proto` client | small | in main since `068e3b3` (`disconnect()` shuts the writer and swaps in an ended stream; test `disconnect` module in `client.rs`; the Windows run is left to the Windows PC) |
| The tailnet listener's Windows side: LocalAPI named pipe, Wintun address | `haetty-daemon/src/tailnet/localapi.rs` (`Unsupported` stub), HANDOFF PW "TS" | large | built 2026-12-18 ([record](2026-12-18-windows-tailnet.md)), run on Windows with a fake tailscaled 2026-12-29 ([record](2026-12-29-windows-tailnet-run.md)); the real one is the person's check; the admission rules are untouched |
| `haetty remote tailnet-setup` on Windows: a Task Scheduler entry at logon | `haetty-gui/src/tailnet_setup.rs` ("not on Windows yet") | medium | built 2026-12-18 with `--uninstall`, run on Windows with a fake `schtasks` 2026-12-29 ([record](2026-12-29-windows-tailnet-run.md)) |
| A batch-file program in a network-path folder starts in `C:\Windows` | CHANGELOG 0.6.1 known problems | small–medium | investigated 2026-12-18: no fix without a lasting side effect; options in [2026-12-18-windows-batch-folder.md](2026-12-18-windows-batch-folder.md). Closed 2026-12-19: the person chose (a), leave it (decision 12 in [2026-12-19-decisions.md](2026-12-19-decisions.md)); nothing changes and the README sentence stays |
| A program started at the instant a remote tab's `ssh.exe` starts keeps the link open | CHANGELOG 0.10.0 known problems | medium | `windows/2026-12-29-sshlink-r`, not merged |
| A tab closed as its shell starts a program leaves the program and a console host (`0xC0000142`) | CHANGELOG 0.10.0 known problems; `haetty-pty` | large, needs runs on Windows | open |
| R6: the relay and the `attach` example need a named-pipe endpoint | HANDOFF PW "R6" | medium | already done by PW6 (`4b85815`, `012dc5b`: `bridge-measure.ps1` with a C# named-pipe relay; `attach` and `latency` take a pipe name); nothing left to build, see [2026-12-18-windows-r6-pipe.md](2026-12-18-windows-r6-pipe.md) |
| A Windows host as a `remote install` target ("a Windows remote: not yet (PW)") | `haetty-gui/src/remote_install.rs` | medium–large | decided 2026-12-19 (C 7): bridge-only; reopened and decided anew 2026-12-29 (item 128, `9be8a192`): built on `haetty/remote-install-win` (its Windows test's words on `windows/2026-12-29-remote-install-win-ps1`), not merged |
| The integrated title and tab look on Windows (falls back to Native) | `haetty-gui/src/config.rs` ("not on Windows yet") | medium | decided 2026-12-19 (C 8): keep Native, not built; README says `integrated` means `native` on Windows |
| Shell integration in PowerShell and cmd | `haetty-gui` shell integration, the injected environment (protected), HANDOFF PW | large | decided 2026-12-19 (C 6): say "not on Windows" now (README does: Git Bash only), build later. Read 2026-12-30: idle PowerShell and cmd tabs draw no shell-integration line in the sidebar (`sidebar.rs` `shell_lead`), and an unintegrated claude gets no line on Windows on `main` (the three lines "claude is running without", "haetty's integration", "PATH, an absolute path or an alias" are drawn on Linux only; for Windows they are on `windows/2026-12-29-win-old3-fix` and `haetty/window-claude-kind`); only `config.rs`'s `shell-integration` setting row names zsh and bash without naming Git Bash on Windows |
| Copy-on-select on Windows copies nothing (`true` has no primary selection there) | `haetty-gui` selection, README's `copy-on-select` row | small | decided 2026-12-19 (C 9): to the clipboard, as on Linux; built on `windows/2026-12-29-win-old3-fix`, not merged. README's row changes with it |
| `integration off` on Windows (the line "a claude runs under this tab's shell") by a Toolhelp snapshot on a worker thread | `haetty-gui`, `haetty-pty`, DESIGN wording, a Windows frame | a stage | decided 2026-12-19 (C 13): as proposed ([2026-12-04-pw3.md](2026-12-04-pw3.md)); on `windows/2026-12-29-win-old3-fix`, not merged |
| A tray balloon when the window is unfocused (`Shell_NotifyIconW` with `NIF_INFO`, no new crate, off with `notifications = false`) | `haetty-gui/src/app.rs` `notify` | small | decided 2026-12-19 (waiting 9 (a)): built on `windows/2026-12-29-win-old3-fix`, not merged; the person looks at it (a notification can only be seen). README's "no toast notifications" stays until then |

## B. To run on the Windows PC (its session)

- (Done 2026-12-17, `b12f275e`.) Record the 14 reference frames Linux has and Windows lacks: `fleet-list`,
  `fleet-waiting`, `fleet-as-of`,
  `fleet-folded`, `processes-list`, `processes-term`, `processes-refused`, `processes-sidebar`, `remote-tab-ts`,
  `remote-tab-refused`, `remote-tab-update`, `hosts-ts-row`, `sessions-hosts-overlay`, `workers-host`.
- The one-hour soak (`windows-catchup.ps1 -Only soak-ghostty -SoakMinutes 60`), owed for `28f3108`, `3cf5291`,
  `1d46e12`, `19e1141`; a real night of `tools/overnight-soak.ps1`.
- Twins that do not exist: `processes.ps1` (TM), a twin of `fleet.sh` (FL), `ide` (STAGES asks for it). 31 Linux
  e2e scripts have no `.ps1` of the same name; most are Linux tools (`xvfb`, `engine*`, `leftovers`, `run-all`) and
  need none. State on 2026-12-29 (`main` `ba35c06d`): `processes.ps1`, `fleet.ps1` and `ide.ps1` exist, and 14 Linux
  scripts have no `.ps1` of the same name.
  - Nothing to build:
    - `titlebar`: `Decorations::effective` makes `integrated` `native` on Windows and there are no title buttons
      (`ButtonLayout::none`), so there is nothing to hover, press or drag.
    - `scale`: it sets the scale with `WINIT_X11_SCALE_FACTOR`, which only X11 reads; on Windows winit takes the real
      display's DPI and no variable replaces it. `windows.ps1` checks cell restore across scales.
    - `claude-home`: no test but the isolated home that `measure.sh` and `regression.sh` source; `New-HaettyRun`
      (`lib.ps1`) and `Set-HaettyClaudeGuard` (`test-guard.ps1`) do that on Windows.
    - `engine`, `engine-gui`, `engine-headless`: `HAETTY_E2E_ENGINE` (`Engine-Args`); `soak-short`: `soak.ps1 -Dur 600`;
      `xvfb`: `quiet.ps1`'s own desktop; `run-all`: a runner, no test.
  - Since then `git-remote`, `panel`, `panel-prog` and `measure-panel` are merged, and `tailnet.ps1` is built and checked
    (33/0) on `windows/2026-12-30-twin-tailnet` over `haetty/tailnet-link`.
- Runs again on the tip: `tools\gate.ps1`, `sessions.ps1` (R3's empty first open, fixed in 0.9.0), `update.ps1`
  (last run on 2026-12-30 on `windows/2026-12-30-update-quiet` `2f4fa644`, not on `main`: 27 passed, 0 failed),
  `proxy-tab.ps1` in a release build, `real-runs.ps1` without `-Real`, the `-Window` halves of
  `ssh.ps1`, `tailscale.ps1` and `remote.ps1`, `bridge-measure`'s figures, TM's Processes screen in a cmd tab
  (`x` on a child, the `top` row, Esc), the TS window side to a Linux remote, R7's `--host` commands against a
  Linux remote, `handoff --to new-window`, a display scale other than 100 %.
- After kramers' fixes of section A: what each record's "For the Windows PC" list names.
- Keep the count of F1 (a silent console under heavy load, 3 of 320) and of the console inheritance race in the soak
  (decided 2026-12-19, C 12: accepted as known, no stage).

## C. The person's, at KDH02

Looking and real devices:

1. A Linux remote from a Windows window with the real ssh setup; Windows' own OpenSSH server as a remote
   (`ssh-host.NAME.shell`); a host that asks a password or OTP.
2. The real Tailscale: a device row, Enter, the `ts` mark, the refusal line, sleep and wake.
3. A real Claude Code: `real-runs.ps1 -Real` (at most the starts its text allows), the editor server, `claude` in
   cmd, PowerShell and Git Bash, a profile with `HOME` ≠ `USERPROFILE`.
4. The look: theme, the Settings button, Hangul preedit, 125 % and 150 % scale, touchpad selection, the
   side-by-side diff in real use (person-checks 24, 33, 37–39).
5. The 0.10.0 zip itself: install it (`install-stable.ps1 haetty-v0.10.0` or the in-app update), start it, open a
   tab, run Claude Code once.

Decisions (answered 2026-12-19, "전부 권고대로": each with its consequence in [2026-12-19-decisions.md](2026-12-19-decisions.md)):

6. Shell integration in PowerShell and cmd: build it, or say "not on Windows" in README and the sidebar hint.
   Decided: say "not on Windows" now, build later.
7. Is a Windows machine to become a `remote install` target, or does it stay bridge-only.
   Decided: bridge-only. Reopened 2026-12-29 (item 128): a target; section A's row.
8. The integrated title and tab look on Windows: build it, or keep Native.
   Decided: keep Native.
9. Copy-on-select on Windows: to the clipboard, or nothing.
   Decided: to the clipboard, as on Linux.
10. `haetty remote check` cannot ask for a passphrase, password or host key on Windows: keep, or give it a console.
   Decided: keep and document (README says it).
11. A Windows host behind a POSIX sshd (MSYS, Cygwin) gets no remote tabs: support, or document.
   Decided: document (README and CHANGELOG say it).
12. F1 (a silent console under heavy load, 3 of 320) and the console inheritance race: accept as known, or a stage.
   Decided: accept as known, keep the count in the soak.
13. `integration off` on Windows (HANDOFF PW "Open", a proposal).
   Decided: as proposed (a stage).

## Sources that disagree

- STAGES "PW" W5 says the editor server reads `/dev/urandom`; the code uses `BCryptGenRandom` on Windows and
  CHANGELOG 0.6.0 says it starts there. STAGES is the person's text and is left as it is.
- person-checks item 29 says `tabs.ps1` and `orchestrator.ps1` were not run; PW5's record says they ran.
- HANDOFF's PW list does not name three of CHANGELOG 0.10.0's known problems (the tab closed at start, the byte
  order mark, the POSIX sshd).
- STAGES W4 (`claude.cmd` calling a console-subsystem proxy) is not in HANDOFF's PW list; its state was not found.

## Not verified

Everything here is from reading. No Windows run, no build. The list of items was compiled by a read-only helper
and spot-checked against HANDOFF and CHANGELOG, not line by line.
