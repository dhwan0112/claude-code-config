# 2027-01-01: work sent to a Windows host is refused with its reason

Branch `windows/2027-01-01-host-shell-refusal`, on `main` `8d784873`. No protocol change, no protected path, no
reference frame. Found by reading the code; nobody has reported it. North star, points 2 and 3.

## Cause

`hostrun.rs` writes every remote command in POSIX words (`h="$HOME/.local/bin/haetty"; …`, `exec env -u DISPLAY`) and
never looked at `ssh-host.NAME.shell`. The bridge of a remote tab (`remote::remote_bridge_in`) and `remote install` do.
So `task new`, `handoff` and `wait worker` with `--host` sent those words to `cmd.exe` or PowerShell too, and the choice
of a host (`--host any:…`, `auto`) probed it with them.

## Shown on `main`

`tests/host_shell.rs` runs the program with a stand-in `ssh` on `PATH`, which notes its arguments and answers nothing.
With `hostrun.rs` as on `main`:

- `a_host_set_as_windows_is_refused_before_ssh_on_every_way_to_send_work` fails for all eight cases (two shells, four
  ways): each time ssh was started with the POSIX words. What a person then reads is "no haetty answered
  `haetty --version` there (not installed, …)" with the advice to install it, which is not the reason.
- `a_host_with_a_posix_shell_or_none_set_is_still_asked_over_ssh` passes.

What a real Windows host answers to those words was not tried.

## Change

`hostrun::allowed_with`, which all four ways pass, refuses a host whose `shell` is `cmd` or `powershell`. It does so
after the check of `daemon = yes`, whose line stays the first one a person sees, and before `ssh -G`. One line names
the setting. A host that is Windows but has no `shell` setting is not recognised here: it is asked as before.

Sending work in the words of `cmd.exe` or PowerShell was not built. A title, a model name or a path that someone else
wrote would have to be quoted safely for both, and the checks for the repository and the version written again.

## Checks

On Windows, debug build, with the change:

- `tests/host_shell.rs`: 2 passed.
- `cargo test -p haetty-gui --tests`: 1778 passed, 0 failed.

Not run: Linux and macOS; a real Windows host; a real window (nothing here is drawn).
