# 2026-12-31: an ssh that cannot ask ends with the reason (Windows)

Branch `windows/2026-12-31-ssh-no-terminal`, on `windows/2026-12-31-console-prompts` (`23918991`). Approved by the
person on 2026-12-31 (waiting item 154: ssh in a hidden console ends with a reason instead of asking there; a push of
this branch, not a merge to `main`). No protected path is touched; `asks.rs` and the Linux path are as before.

## What was wrong

haetty started without a terminal (hook, MCP server, Claude Code's tools, a pipe as the input) has no console on
Windows, so the `ssh` of `task new`, `handoff` and `wait worker` with `--host` got a hidden one and asked there for
ever. `wait worker --timeout` was looked at only between two ssh runs.

## What changed

- `remote_install::ssh_with`: an ssh that got a hidden console gets `-oBatchMode=yes`, unless the person's own askpass
  dialog can answer.
- The first ssh of a command ends after 60 s there, for `wait worker` also when `--timeout` is over; later ones have no
  limit. The jump's ssh ends with it (a job object, `githubs::Tree`).
- One line after ssh's own says what to do. `bridges::verdict` says "or not known yet" for a host key.

## Measured with Windows' own ssh.exe (OpenSSH_for_Windows_9.5p2)

Against the test listener of `scripts/e2e/windows/sshd.ps1` (Git's sshd on 127.0.0.1, keys made for the run), each ssh
with `CREATE_NO_WINDOW`, looked at after 6 s:

| Case | Without BatchMode | With BatchMode |
| --- | --- | --- |
| key without a passphrase | not run | works (0.2 s) |
| key with a passphrase, no agent | still waiting | exit 255, "Permission denied (publickey)" (0.1 s) |
| host key not known yet, or changed | not known yet: still waiting; changed: not run | exit 255, "Host key verification failed" |
| `-J` to a jump host whose key has a passphrase | not run | still waiting: BatchMode is not handed on |
| askpass, `SSH_ASKPASS_REQUIRE=force` | the dialog answers | the dialog is not used, exit 255 |
| askpass, `prefer`, no `DISPLAY` | still waiting | not run |
| askpass, `prefer`, `DISPLAY` set | the dialog answers | not run |
| askpass without `SSH_ASKPASS_REQUIRE`, `DISPLAY` set or not | still waiting | not run |

## Where it differs from the approved design, and why

- `prefer` counts as a dialog only with `DISPLAY` set; the design had it without that condition. Without `DISPLAY` ssh
  asks on the hidden console (table above).
- With a dialog there is no 60 s limit, which the design did not say: the person may be typing, and nothing is asked
  out of sight.

## Choices made

- The limit ends the whole job also for the BatchMode probes of `--host pool`, which use the same function; before, a
  jump's ssh ran on after a probe's limit.
- An ssh is taken for hidden by what `without_console_window` returned, not by where haetty was started: that call
  decides whether anybody can see a question.
- A changed host key: haetty shows ssh's last line, not its first, which is a row of `@`.

## Script on Windows

`tab-programs.ps1`, windowed builds on a desktop of their own. The program of `23918991`: 27 passed, 10 failed, all ten
of them the new cases without a terminal. This branch: 41 passed, 0 failed.

Two faults of the script itself came out first: its fake ssh played the jump host also for `ssh -G`, which only reads
the configuration, and the jump host's name came first in the list of hosts, so the task case took it.

The script then showed a fault of this branch: without any console and without a standard error (a scheduled task, or a
tab that runs the windowed program itself) the command, which used to wait for ever, now ended in a message box, and a
box holds a scheduled task until somebody closes it. It now ends without one, as `asks::gate` does, and writes one line
without host or text to the log. Other endings there keep their box.

## After a second session read it

- A changed host key: ssh prints "REMOTE HOST IDENTIFICATION HAS CHANGED" and "Host key verification failed", and
  `bridges::verdict` looked for the second first, so a changed key read like an unknown one. The order is turned, and
  `unasked_advice` says that the key changed instead of "connect once".
- `SSH_COULD_NOT_ASK` is set only at the limit or for an ending that `unasked_line` names, and the last ssh decides: a
  "Connection refused", or a later try that works, no longer counts.

- Three new tests fail with the product of `e6e278c5` and pass now. `cargo test -p haetty-gui --tests` on Windows: one
  failure, `tailnet_setup_refuses_on_windows_with_exit_2`, which `console-prompts` had already corrected (`97893682`);
  that commit is merged here.

## 2027-01-01: a wait without a limit in the script

The Linux gate stopped at `tools/check-waits.sh`: the fake ssh of `tab-programs.ps1` waited without a limit for the one
it starts for a jump host. The Windows gate has the same step, but the check list of the trial merge did not. The fake
now waits 120 s, more than the 60 s after which `handoff` gives up, ends the other one by its handle and notes it; the
script counts such a note as a failure.

`check-waits.sh` finds nothing now. The script on a desktop of its own, with windowed programs built from the trial
merge `3b9187b0`: 42 passed, 0 failed. With the limit cut to 2 s in a copy: 39 passed, 3 failed, the new check and the
two cases with a jump host.

## Left as it is

- Without any console and output every other ending of these commands shows a box: a refusal before ssh, another haetty
  version there, an error of the command there, and a success. A scheduled task that works is held too. Older than this
  branch; whether `--host` commands should never show one is the person's to decide.
- With the person's own askpass dialog there is no limit, and `wait worker --timeout` does not end that ssh either. A
  dialog that nobody can see waits for ever.
- The second and later ssh of a command have no limit: if the other side goes silent after the first one, it does not
  end. The same if a jump host asks only then.
- If the job object cannot be made, the limit ends the first ssh but not the jump's.

## Not checked

A security key (touch, PIN) with BatchMode, and a real remote machine: `docs/person-checks.md` 47.
A password login was not measured with the real ssh.exe: the listener takes none; the script's fake ssh stands for it.
