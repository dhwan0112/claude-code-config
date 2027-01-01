# Windows as a `remote install` target: decision 7 reopened (2026-12-29)

## The reopening

- Decision 7 of [2026-12-19-decisions.md](2026-12-19-decisions.md) (§8, row C7): "A Windows machine as a `remote
  install` target: bridge-only"; nothing was built, and README says a Windows host is bridge-only.
- On 2026-12-29 the coordinating session (개발총괄) asked this session to build a Windows remote install. This session
  stopped, because that would reverse decision 7, and asked for the person's word. The coordinator then put the
  question to the person as its item 81, in these words: "결정 7을 다시 열지 여부 … 바꾸지 않음 (권고): 설계 기록과
  거절 문구 정리만 합니다. … 바꿈: haetty/remote-install-win 가지에 설계, 코드, 단위 시험, 가짜 ssh 시험을
  만듭니다(보호 영역과 실제 호스트 없이)."
- The person's answer, verbatim, typed to the coordinator and relayed here: "바꾸는 방향으로 설계 재고 승인".
- Read as: decision 7 is reopened towards the change, and the work starts with the design thought through again. The
  coordinator told the person this reading so that they can correct it.
- What follows: the design is [design/14 §14.15](../design/14-remote-daemon.md), on branch `haetty/remote-install-win`
  from main `f3ff0553`. Code, unit tests and the fake-ssh e2e follow on the same branch after the person answers its
  §14.15.9 (W1 to W4, waiting item 128). Until then README's "bridge-only" sentence and the refusal stay as they are;
  the refusal's wording is fixed separately on `windows/2026-12-19-choices` (`fddeafe2`).

## The person's answer to item 128 (W1 to W4)

- Asked by the coordinator as its item 82, with the Korean text of each option and its cost, and with its notes that
  W1 (a) may bite on a `git push` from a remote tab (no stored credentials in a key login) and that (b) can be added
  later, and that W2 (i)'s `--activate` from afar changes the Start menu's version on that PC, shown before Enter. The
  question, verbatim: "결재 82에서 W1 (a), W2 (i), W3 (i), W4 (i)로 진행하고, kramers의 programs 세션이
  `haetty/remote-install-win` 가지를 origin에 push해도 될까요?"
- The answer, verbatim, typed in the coordinator's window and relayed under the person's standing instruction:
  "전부 승인. 푸쉬도 승인".
- Decided: W1 (a), the bridge starts the daemon as today, its limits named in the plan and README; W2 (i), the PC's
  own `%LOCALAPPDATA%\Programs\haetty` and `current`; W3 (i), recognised by `ssh-host.NAME.shell = cmd | powershell`,
  with a hint when the POSIX probe fails the way cmd does; W4 (i), an administrator account is installed, with the
  plan's line on the elevated daemon. And this session pushes `haetty/remote-install-win` to origin (not main).

## Sources read for the design

- The code at `f3ff0553`: `crates/haetty-gui/src/remote_install.rs`, `remote.rs`, `bridges.rs`, `hostrun.rs`,
  `crates/haetty-update/src/{layout,exact,flow,archive,manifest}.rs`, `crates/haetty-proto/src/{client,bridge,
  transport,paths,product}.rs`, `crates/haetty-daemon/src/lib.rs` (the proxy folder, idle exit), `tools/release.sh`,
  `tools/install-stable.ps1` (read only), `scripts/e2e/remote-install.sh`, `scripts/e2e/windows/remote-install.ps1`.
- Win32-OpenSSH's source (PowerShell/openssh-portable, branch `latestw_all`): `w32-doexec.c` (the shell's command
  line, the session job with `KILL_ON_JOB_CLOSE | BREAKAWAY_OK`), `win32_usertoken_utils.c` (key login as an S4U
  network logon), `pwd.c` (DefaultShell), `contrib/win32/openssh/sshd_config` (the sftp subsystem,
  `administrators_authorized_keys`).
- Microsoft Learn: OpenSSH server configuration and key management; MS-TSCH task registration checks (a standard user
  may register a logon trigger for themselves); `TASK_LOGON_TYPE`; named pipe security and kernel object namespaces
  (pipes have no per-session namespace); the `Run` and `RunOnce` keys; the 8191-character cmd line limit.
- Win32-OpenSSH issues #1032 (breakaway) and #1195 (children killed with the session, by design).
- Nothing was connected to; no Windows host, no credential.

## What the Linux e2e does not exercise

The fake ssh plays each step's effect; it does not run PowerShell. So the 2 s retry of a rename (`Retry-Haetty`,
`Move-Haetty`) and the restore of the old `current` after a failed swap are checked only as script text by the unit
tests: the fake's `swap_fail` fails before any swap and keeps `current`, which shows the client's handling of the
failure, not the script's. Only a real Windows host runs them (check 3 below).

## Measured on the Windows PC (2026-12-29, relayed by the coordinator)

- The POSIX probe run as `cmd /d /c "uname -sm && { … }"` with a plain Windows `PATH` prints "'uname' is not
  recognized as an internal or external command, operable program or batch file." and exits 255. So exit 255 alone
  does not mean ssh's own failure; `ssh_own_failure` looks at ssh's words.

## Run on the Windows PC (2026-12-29, the person's approval of the coordinator's item 94, relayed)

The step scripts of `2304d257` ran under Windows PowerShell 5.1.26100 and PowerShell 7.7.1 by their exact
`powershell -NoProfile -NonInteractive -EncodedCommand` lines, with a test `LOCALAPPDATA` on the child process only,
no ssh in between and no activation. Every step agreed with the Rust side on both: the probe's answers, the copy
(byte for byte for an all-values file, 6 MiB of random bytes, mixed line ends, Korean text and an empty file), the
hashes read by `parse_sums`, `finish` (read-only files; a held file waited for: 1.6 s held gave exit 0, past the limit
exit 1 with the partial folder left for `discard`), exit 4 on a second `finish`, `link` without activation (`set`,
then `kept`). The person's installed folder was the same before and after (a listing only). Not run there: `link
--activate` (the swap, its retry, the restore), the product's own ssh in between, a host with messages in another
language. Found there: 5.1's CLIXML wraps an error at 120 columns into several pieces, which `clixml_error` now joins.

## The stage scripts of `caf8eb99` on the Windows PC (wt-pw, relayed by the coordinator)

Run under Windows PowerShell 5.1 and PowerShell 7 with a test folder as `LOCALAPPDATA`, no ssh, the person's installed
haetty untouched:

- `link --activate`, 10 passed on each: the first `set`, the swap, the retry while `current` was held 1.5 s, the old
  `current` kept when held to the end, the old `current` made again when the second step fails, a real folder named
  `current` left alone, a program running from the old version kept running.
- Error reading on 5.1: 10 of 14 whole (a long path, a Korean path, `+` and a space in a path, Korean and German
  messages). The four others: three were garbled because 5.1 sends its errors in the console's code page (949 on a
  Korean Windows, and in Korean without any language set) while haetty reads UTF-8, and under code page 437 a Korean
  path became `??`; one path of 217 characters was cut by the 300-character cap.
- With `[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)` at the top of a script, 949 and 437 both came
  whole, Korean included (checked with `sums`). Every script now starts with that line, inside `try`, since a process
  with no console at all was not tried. The cap is now 500 characters, and a location line split inside a module path
  (`At C:\…psm1:10` / `6 char:36`) now ends the message.
- PowerShell 7's errors read worse (a leading code line, and two garbled under 949). haetty calls `powershell`
  (Windows PowerShell 5.1), never `pwsh`, so that only matters if that changes.
- Not run there yet: `remote-install.ps1` once more, and haetty's own ssh against a fake Windows host on that PC (cmd,
  powershell, code page 949).

## After the second Windows run (2026-12-29, relayed by the coordinator)

- `13327777`: error reading on a Korean Windows 14 of 14 under Windows PowerShell 5.1 (was 10 of 14) and 14 of 14 under
  PowerShell 7 (was 1 of 13); haetty's own ssh to the fake Windows host 16 passed, 1 failed (was 15 and 2), the cause
  arriving whole in Korean.
- The one left: a cmd host deliberately set to `shell = posix` ended with exit 1, where wt-pw's test expected 2; the
  setting was named. wt-pw reproduced it under cmd directly: the fake host's `PATH` has Git's `uname`, so the probe's
  first command succeeds and cmd then fails at the `2>/dev/null` that follows, a failure that is not one of the texts
  haetty recognises as Windows' (exit 2), so the install takes the failure branch (exit 1, the setting named as a
  possibility). The code is right and the test's expectation was wrong. On a host where `uname` is not found, cmd's
  "not recognized" in English gives exit 2; in another language exit 1, and under code page 949 that text of cmd's own
  stays garbled, since no script has started yet.
- A `current.new.<pid>` could stay for good (the removals ran once, and nothing removed one later): both removals are now
  tried again for 2 s, and every link step first removes those whose process has ended.

## The Windows e2e script (2027-01-01)

`scripts/e2e/windows/remote-install-win.ps1` runs the product's own steps through a real ssh to a test sshd on
127.0.0.1 (cmd, powershell, code page 949), from wt-pw's test of 2026-12-29, with the posix case's expectation corrected
(exit 1). `remote-install.ps1` shares its helpers through `remote-install-lib.ps1`.

- On the Windows PC, on a desktop of its own, with an update-test build of `3b9187b0` (the same remote install code as
  `main` `8d784873`): `remote-install-win.ps1` 31 passed, 0 failed, twice; no window, no process left.
- With the guard on the host's folder taken out, its check failed (haetty wrote into the other folder of the run) and the
  script stopped there. A window opened on purpose was seen by the window check.
- A call past its time limit used to end only haetty, and its ssh could stay for 60 s unseen by the last check. It now
  ends with everything it started, the last check looks for programs of the run folder too, and a check of its own shows
  both (32 checks).
- `remote-install.ps1` failed 1 of 26, before this change too: since 2026-12-31 haetty adds `-oBatchMode=yes` where ssh
  could not ask, and the check allowed no option at all. It now allows `BatchMode` and `ConnectTimeout` only: 26 passed.
- Not shown by it: the list below, which stays the person's (`docs/person-checks.md` 53).

## Checks on a real Windows host

Only the Windows PC can run these, against Windows' own OpenSSH server (a system install, the person's):

1. `LOCALAPPDATA`, `USERPROFILE` and `APPDATA` are set in a non-interactive key-login session (`ssh HOST set`).
2. A file sent through stdin to `powershell -NoProfile -NonInteractive -EncodedCommand …` arrives byte for byte (a
   sha256 round trip), with DefaultShell cmd and with DefaultShell PowerShell.
3. A junction made and renamed from such a session (`current.new.<n>` to `current`), and read by the person's window.
4. A daemon started by `haetty bridge` over ssh survives the end of the ssh connection.
5. The person's own window on that PC reaches that daemon, and the reverse: a bridge reaches the daemon the window
   started.
6. The same with an administrator account: whether the window (medium integrity) can open the pipe of a daemon
   started over ssh (high integrity).
7. `haetty.exe bridge` (a GUI-subsystem exe) carries the protocol over Windows OpenSSH's stdio with `shell = cmd` and
   `shell = powershell` (README: "not yet verified against a real Windows server").
8. The first start of the copied `haetty.exe` brings no SmartScreen prompt; Defender's scan time.
