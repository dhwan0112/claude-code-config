# 2026-12-27: git-remote.ps1, and a Windows remote that cannot start a tab (waiting item 93)

Branch `windows/2026-12-27-git-remote-twin` from `windows/2026-12-27-quiet-keys` `ac06125`. One new script,
`scripts/e2e/windows/git-remote.ps1`, the Windows twin of `git-remote.sh` (stage G5). **Two of its 33 checks fail on
every run, because of the product, so this branch is not for a merge as it is**: the coordinating session chose to
keep the script, unweakened, as the way to reproduce the gap; it is in no list that runs several scripts. What
becomes of the product is the person's decision.

## What passes

The read-only part of G5 works on Windows through the link: the remote host and its repository and worktree in the
list, the three logs, the commit diff and the working-tree diff, nothing pushed by `P`, no fetch by the remote
daemon, the re-read after the link came back, and the four checks that no log names a host, repository, branch or
folder. 31 of 33, the same 31 in every full run: five with `haetty.exe` built from `d811edd` and the key helper of
that commit, and four on this branch's tree with the key helper of `ac06125` (the last two in the committed text).

## Waiting item 93: a remote tab cannot start when the remote daemon is a Windows program

- The window gives a remote tab the program `/bin/sh -c "cd '<folder>' && exec env ... \"$SHELL\" -l -c '<command>'"`
  (`crates/haetty-gui/src/app_remote.rs:36-66`, `remote_spec` and `remote_tab_spec`). A remote daemon that is a
  Windows program looks that name up as a Windows file (`crates/haetty-pty/src/win/mod.rs`, `resolve_program`) and
  finds none. The window's log: `remote test-r: tab 3: cannot start "/bin/sh": /bin/sh not found`.
- It is so for every remote tab of such a host, not for the Git screen's alone: the tab the hosts screen opens on
  connecting (tab 2 in the script) fails the same way.
- The set line `ssh-host.NAME.shell = cmd` is no way out for a tab in a folder: `remote_tab_spec` refuses every
  shell but a posix one ("has no posix shell for a tab in a folder").
- Design 21 §21.5 names a Windows host whose `sshd` runs a posix shell as a risk, and
  `docs/history/2026-12-25-g5.md` says "Not checked here: Windows". The script's fixture is that case: Git for
  Windows' `sshd.exe`, whose logins run MSYS bash, with `ssh-host.test-r.daemon = yes`.
- Reproduce: run `git-remote.ps1`; its FAIL line "fetch ran" quotes the log line.

**A failed start looks like a start, on any platform (read from the code, not run).** `git_remote_tab`
(`app_git.rs`) logs `git screen: remote fetch in a new tab` and closes the Git screen as soon as `open_remote_in`
returns `Ok`, and that returns once the tab's placeholder exists and the link is asked to realize it
(`app_remote.rs`, `placeholder`, `realize_or_connect`), before the remote daemon has tried to start the program. The
refusal arrives later as the warning above. Nothing in that order depends on the remote's system, so a Linux remote
whose shell cannot start (a `$SHELL` that is gone, a folder that was removed) should give the same: the screen
closed, the "in a new tab" line, and a tab that ran nothing. Not reproduced on Linux.

**The second failing check is a consequence, by inference.** "the link dropped: connection lost" is expected within
20 s of the end of the sshd's connection process. It came with the 45 s silence rule instead (`remote test-r: no
answer for 45 s`, then `connection lost`). `link_lost` has two callers: the exit of a live remote tab whose client
is gone (`app.rs`) and the silence rule (`app_remote.rs`). With no tab that can start, only the second is left.
This is read from the code and the log; it was not confirmed with a live tab, because none can start. During those
45 s, `r` on the Git screen logs `git screen: remote read, 0 refused` for a read that got no answer.

## Choices made

- **The two checks are counted as failures.** No skip, no "expected failure" mark; their FAIL lines name the cause
  (the quoted `cannot start` line; after how many seconds `connection lost` did come).
- **No second try for a key.** A draft sent `ctrl+shift+p` again when the palette did not open; that is gone. A key
  that was not delivered, a palette that did not open in 10 s and a `shift+p` that arrived as `p` each end the
  window and the run (exit 2 with a FAIL `keys` line).
- **`docs/waiting-for-person.md` is not changed here**; the merge session keeps its numbers. The item is recorded in
  this file only.

## Checked on the Windows PC

- `git-remote.ps1` on its own desktop, `haetty.exe` built from `d811edd` (this branch changes no product code
  after it): 31 passed, 2 failed, exit 2, twice in the committed text (172 and 201 s). The two FAIL lines:
  `fetch ran :: cause: the remote daemon could not start a remote tab's program (remote test-r: tab 3: cannot start
  "/bin/sh": /bin/sh not found)` and `lost :: not within 20 s ...; it came about 45 s after the drop` (44 s in the
  other run). The leftovers check passed in both.
- Before the FAIL lines named their cause: the same 31 and 2 in five full runs on `d811edd`'s key helper and two on
  `ac06125`'s. Once in those nine, on the old helper with both heavy slots busy, `shift+p` arrived as `p` and the
  run stopped (30 passed, 3 failed); not seen in the four runs on `ac06125`.
- Two early runs of the draft left a window and its daemon of the test instance running (a local variable had
  overwritten the script's stop flag; PowerShell names ignore case). They were stopped by PID after their parent,
  start time and executable path were checked; the flag has a name of its own now.
- `ide.ps1` (15 passed) and `design-2-3.ps1` (5 passed) of `windows/2026-12-27-e2e-twins-2`, copied into this tree,
  also pass on `ac06125`'s key helper; they are not part of this branch.
- No comment, no byte order mark, no parse error in the script. Not run: the stop paths (exit 2 through a key
  error), the SKIP path without Git for Windows' `sshd.exe`, anything on Linux, and the script against a remote
  that can start a tab.
