# 2026-12-27: `haetty transfer` tested on Windows

Branch `windows/2026-12-27-devices-tests` from `haetty/devices` `511c351`: `tests/transfer.rs` runs on Windows too, and
docs. No product code changed. The coordinating session asked for it; the person decides on the merge.

## How

The test's sshd is the `sshd.exe` of the installed Git for Windows, as `scripts/e2e/windows/sshd.ps1` already uses it:
a process of the user on 127.0.0.1 and a free port, keys made in the run folder, a cleared environment. Nothing is
installed, no Windows service or OpenSSH server feature is used, and `ssh -G` is checked first so that no key or
known-hosts file outside the run folder can be named. The client is Windows' own `ssh.exe` and `scp.exe`.

On Unix the tests are the same, with two more lines in the client config (`IdentityAgent none`, an empty
`GlobalKnownHostsFile` of the run folder instead of `/dev/null`). **Not run on Unix after this change.**

## Measured on the Windows PC

- `511c351` itself: `cargo clippy -p haetty-gui --all-targets -D warnings` clean; `cargo test -p haetty-gui --bin haetty`
  879 passed, 13 ignored, 3 failed. The three fail on `main` too: `gitrepos` `real_repositories...`, `gitscreen`
  `a_worktree_is_added...` (fixed on `windows/2026-12-24-wincheck`) and `reftest::reference_frames` (frames without a
  Windows file).
- `tests/transfer.rs` with this change: 5 passed in each of 3 runs, 25 to 27 s. No product defect was found.
- A 600 MB folder: 0, 29, 50, 81, 100 % at 173 to 186 MB/s, then `sent 600 MB in 0:04`.
- Cancel, the path of the window's `x`: a probe that was not committed set the cancel flag during a 2 GB send and kept
  haetty alive for 12 s afterwards. In 3 of 3, scp.exe, ssh.exe and OpenConsole.exe had ended within 9 s with haetty
  still running; exit 143. A part of the file stays in the destination, as the row says.

## Found in the texts

- The code page and design/30 §30.3.3 said the PTY's job ends the tree on cancel. A job given up in order ends nothing;
  closing the pseudo-console ends scp's ssh. The code page is corrected, the design is left to its branch.
- `ssh asks for a password (BatchMode)` is only in the pictures (`deviceslook.rs`). A host that wants a password shows
  `failed: the login was refused: ... Permission denied (...)`.

## Not checked

Dropping files, `x`, `t` and the pins in a real window, a host that asks for a password, a real device, a remote
Windows shell (`cmd`, `powershell`).
