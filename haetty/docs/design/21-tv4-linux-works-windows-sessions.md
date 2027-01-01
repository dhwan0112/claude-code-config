# 21. TV4: Linux works the Windows PC's sessions (design)

**Status: design only, written 2026-12-25 on `haetty/tv4-prep` (from `haetty/tv2` `54b4b2f`).** On 2027-01-01 TS-W's listener
(`windows/2026-12-29-tn-r`, `haetty/tailnet-link`) is on `main`, so the Windows daemon needs nothing new; what is left is
on the window's side. Starting with a fake device is approved; the merge waits for a real Tailscale run (the coordinator's
item 204, [record](../history/2027-01-01-north-star-sync.md)).
Stage TV4 of STAGES "PV"; the plan record is [history/2026-12-25-tv4-plan.md](../history/2026-12-25-tv4-plan.md), the
person's words are in it ("나중에는 내가 반대로도 할 수 있게"). This file answers the plan's item 6: what a Linux window
does with a Windows host. It is also the text design/20 §20.9 points to. Read from the source on 2026-12-25; the
Windows side was not run, and the listener branch `windows/2026-12-18-tn` (TS-W) was read only with `git show`.

## 21.1 What already works in this direction

- The client is platform-neutral: `tsway::dial` is a plain TCP connect, the `ts` mark, the Fleet rows (TV1) and the
  View role (TV2) do not look at the host's OS.
- The remote start spec already knows Windows hosts. `remote_spec` in `crates/haetty-gui/src/app_remote.rs` turns
  `ssh-host.NAME.shell` (`RemoteShell::Posix | Cmd | PowerShell`, `config.rs`) into `/bin/sh -c ...`,
  `cmd.exe /d [/c CMD]` or `powershell.exe -NoLogo [-Command CMD]` with the folder as `TabSpec.cwd`. This was built for
  ssh hosts with Windows' own OpenSSH server (`app_remote_sshd.rs` tests it against a fake `cmd` and `powershell`).
- A tab set restores a Windows host's tab from the saved program and arguments (`saved_spec`), with the folder from
  `ssh-host.NAME.dir` for the non-Posix shells.

## 21.2 What a Linux window must do differently for a Windows host

1. **The start spec of a new session (the main gap).** The spec depends only on `ssh-host.NAME.shell`, and the default
   is `Posix`. A Windows PC found by discovery (TV3) or listed by Fleet has no `ssh-host.NAME` line, so a new tab on it
   asks the Windows daemon to run `/bin/sh -c ...`, which does not exist there. Two other spots hard-code the Posix
   spec: `resume_remote` (continue a conversation on a host, `app_remote.rs`) and the tailnet-way open
   (`open_remote_ts` calls `remote_spec` with the config only). Rule proposed: the host's OS chooses the shell when
   the person did not set `ssh-host.NAME.shell` in the file; a set line always wins (an MSYS or Git-bash `sshd` on
   Windows is a real case of "Windows, but posix"). That needs the config to tell "unset" from `posix`
   (`SshHost.shell: Option<RemoteShell>`, or one more bool), so it is not a pure function alone.
2. **Which program on Windows.** PowerShell (`powershell.exe -NoLogo`, in every Windows 10/11) is the proposed default
   and `cmd` stays available by the setting. `pwsh` is not assumed. The remote daemon (Windows) runs the program
   through its own ConPTY backend, so no haetty change is needed on that side.
3. **The host's OS.** `tailscale status --json` has, for every `Peer`, an `OS` string (`"windows"`, `"linux"`,
   `"macOS"`, `"iOS"`, `"android"`, ...; it can be empty for a peer that never reported, and the value is the peer's
   own claim, so it chooses only a default and never a permission). Today `tsfind::Peer` is `{ name, addr }` and
   `hosts::Device` has no OS. TV4 adds the field in `hosts::device` and carries it through `hosts::Host` to
   `open_remote`, `open_remote_ts` and `resume_remote`. Case-insensitive match on `windows`; anything else, empty
   included, gives today's Posix spec byte for byte. Tests must prove that for Linux.
4. **Working folder and separators.** `SessionInfo.cwd` of a Windows daemon is `C:\Users\x\work` or `C:/Users/...`
   (whatever its ConPTY backend reports). The tab and sidebar code already splits on both `/` and `\` (`ui.rs`,
   `sidebar.rs`, `shells.rs`), so a name is taken right. Not decided here: whether a path shown in full (not a basename)
   is changed; the proposal is no, show what the host says. `ssh-host.NAME.dir` for a Windows host is a Windows path
   and is passed unchanged as `TabSpec.cwd`, never through the Posix `cd` quoting of `hosts::remote_command`.
   Resuming a Claude conversation by `cwd` on a Windows host must use the shell spec of point 1.
5. **Claude Code on Windows.** `claude` there is `claude.exe` (native) or an npm `claude.cmd`. A `cmd.exe /c claude`
   or PowerShell `-Command claude` finds both through PATH, and the daemon side's `build_cmdline` already routes batch
   files through `cmd.exe /e:ON /v:OFF /d /s /c` (`docs/code/haetty-pty.md`). The Windows window's proxy folder makes
   `claude` run `haetty claude-proxy` for sessions started in a haetty shell tab; a session the Linux window starts
   with `-Command claude` is started by the daemon, not from that proxy, so whether the observing `--settings` reach it
   is the Windows PC's to check (listed in 21.4). `ssh-host.NAME.command` may name `claude.cmd` explicitly.
6. **Sizes.** ConPTY keeps one size for the pseudo console and the Windows daemon resizes it when the attached window
   sends `Resize`; some programs repaint in the old size until they see it. The same-session-in-two-windows rule
   (design/20 Q9, size by the last focused window) holds as on Linux. To check on the Windows PC: a Linux window
   resizing a Windows session repaints Claude Code once, with no repeated `Resize`; a wide Hangul line keeps its
   width (the ConPTY flag in `docs/pitfalls.md`).
7. **The second Windows user.** tailscaled serves one user; the other user's daemon logs `whois failed (tailscaled: in
   use by another user)` and does not listen (§20.3.7). A Linux window sees the device row `no haetty answered on the
   tailnet` (TV1's text, unchanged) and cannot know why. Proposal: nothing new on screen; the cause is in the Windows
   daemon's log and in `haetty status` there. A hint text would be new §2 text (21.6).
8. **A sleeping PC.** An offline peer is skipped by discovery (`Online` false) and the Fleet row shows its last rows
   `as of HH:MM` (§20.3.9). Waking is out of scope: no Wake-on-LAN, no magic packet (the same "no probing" rule as
   §20.7). A PC that sleeps mid-session drops the link; the Windows sessions keep running only while the daemon
   process runs, which Windows' sleep suspends: on reconnect the row shows the sessions as they are, and the
   connection-lost line of §20.3.9 covers the gap.
9. **Version match.** The exact rule stays (§20.3.8). After TS-W the Windows PC and the Linux machine must be built
   from the same protocol (F9: 32 today, 33 with TV2). A Windows PC on an older build gives the `update haetty on
   NAME` row; `haetty remote install` is for ssh targets and is not offered for a tailnet-only Windows device.
10. **What is not different.** Admission (same account, allow entries with rights, StableID pins), the View and Control
    roles, the permission-question path (only a key in the window answers), close = detach.

## 21.3 What TS-W must deliver first

From the plan record and §20.3.10: (a) the LocalAPI over the named pipe (`localapi.rs`, `tailnet/pipe.rs`) run on
Windows with the pipe probe as a non-administrator refused; (b) `haetty status` there says `listening on N
address(es)` and a user process can bind the Wintun address; (c) `tailnet-setup` and `--uninstall` as a Task Scheduler
logon task, with its RULES text; (d) a Windows twin of `tests/tailnet.rs`; (e) the rebase onto `main` after TV2 (one
rebase, `tailnet_setup.rs` by hand). TV4 was to start only when (a) and (b) had passed on the real
Windows PC; since 2027-01-01 that run is the condition of its merge, not of its start. The code of
21.2 points 1 to 4 does not need TS-W to be written and unit-tested on Linux.

## 21.4 Tests

Linux side (no Windows needed):
- `tsfind` / `hosts`: a `status --json` with `"OS":"windows"`, `"Windows"`, `"linux"`, `"macOS"`, an empty and an
  absent `OS` gives the OS field; unknown values are kept as text and never read as Windows.
- A pure choice (host OS, configured shell or none) to `RemoteShell`; table test: unset + windows = PowerShell; unset
  + anything else = Posix; set always wins, for every OS. A test that the spec for every non-Windows OS equals
  today's `remote_spec` output byte for byte (the existing three `remote_spec` tests stay unchanged).
- `resume_remote` for a Windows host builds a PowerShell spec with the folder as `cwd`, for a Linux host today's
  `/bin/sh -c` words.
- A fake Windows peer for the end-to-end shape: `scripts/e2e/tailnet.sh` and `tests/tailnet.rs` already run two
  daemons over a fake LocalAPI; a fake peer entry with `"OS":"windows"` and a fake daemon answering `ListSessions` with
  `cwd` `C:\work\x` and program `powershell.exe` checks that the rows and the tab show `x` and that a new tab sends the
  PowerShell spec (the fake daemon records the `TabSpec` it receives).
- A tab set saved with a Windows host's tab restores with the same spec.

Windows PC runs (to put in the person's list): the stage's checks 1 to 8 of the plan record, plus: new tab on the
Linux window's Windows device row with no `ssh-host` line opens PowerShell; Claude Code starts in it
(`claude.exe` and an npm `claude.cmd` install); resize from the Linux window; a second Windows user's refusal line;
the PC asleep then awake; `view`-only right shows `view` and refuses typing.

## 21.5 Risks

- The OS field is wrong or empty (it is the peer's own report; old clients may omit it): it is only a default, a
  `shell` line wins, empty is Posix as today.
- A Windows host whose `sshd` runs a posix shell (MSYS, Git-bash): the set-line rule; the OS is not guessed when a
  line exists.
- Claude Code's observing settings may not reach a daemon-started session on Windows (the proxy is made for the
  window's shell tabs): listed for the Windows PC; if it fails, a note in the stage record, no workaround in TV4.
- ConPTY output differences (repaints, width flags): the Windows PC's list; no Linux-side fix expected.
- TS-W is on `main`, but no real Tailscale has been tried with it (waiting item 11), so TV4's merge waits (21.3).

## 21.6 What TV4 needs approved on screen (DESIGN §2): none decided here

The proposal adds no sentence: the OS only changes the program a new tab starts and nothing on screen. Items that
would need §2 approval if the person wants them: (a) a mark or word for the host's OS on the device row; (b) a hint
for the second Windows user (21.2 point 7) or the sleeping PC; (c) a different line for a Windows device that answers
`no haetty answered` because the daemon does not listen; (d) a changed full-path display (21.2 point 4).
Reference frames of the Fleet rows would change in (a) to (c) only.

## 21.7 For the person to decide

1. **TS-W and TV4 as one stage or two.** Recommended: two (as the plan record chose); TV4 starts when TS-W's (a) and
   (b) passed.
2. **Default shell for a Windows host with no `ssh-host` line.** Recommended: PowerShell by the host's OS, and a
   written `ssh-host.NAME.shell` always wins. Alternative: no default, the person must set the line (a new tab on an
   unconfigured Windows device then fails with a text that is new §2 text).
3. **An OS word or mark on the device row.** Recommended: no (§21.6 (a)); the host name already says which it is.
4. **A hint for the second Windows user's and a sleeping PC's missing listener.** Recommended: no new text now; the
   Windows PC's log and `haetty status` say it.
5. **Claude Code's observing settings on a daemon-started session in Windows.** Recommended: check on the Windows
   PC first; decide from the result.
6. **A write-in for a posix-shell Windows host (MSYS).** Recommended: `ssh-host.NAME.shell = posix` is enough.

## 21.8 Decided 2026-12-29: all six as recommended

The person approved all six on 2026-12-29: "전부 승인", typed in the coordinator's window in answer to the coordinator's report that ended with its open items 84, 86 and 87 to 94 (the coordinator's numbers; 88, TV4's choices, is waiting item 37 here).

1. TS-W and TV4 are two stages; TV4 starts when TS-W's (a) and (b) have passed.
2. A Windows host with no `ssh-host.NAME.shell` line gets PowerShell, judged by the host's OS; a written line always wins.
3. No OS word or mark on the device row.
4. No new text for the second Windows user's or a sleeping PC's missing listener; the Windows PC's log and `haetty
   status` say it.
5. Claude Code's observing settings on a daemon-started Windows session: checked on the Windows PC first, decided
   from the result.
6. A posix-shell Windows host (MSYS) is set with `ssh-host.NAME.shell = posix`.

Point 1's order was changed on 2027-01-01 (21.3). The seventh question of the same item, a key for a new session on a
found device, was not part of this answer; starting it was approved on 2027-01-01 (waiting item 37).
