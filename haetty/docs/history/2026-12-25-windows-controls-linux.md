# 2026-12-25: can the Windows window work the sessions of a Linux device over the tailnet (Control)?

Branch `haetty/tv2-ctl`, from `haetty/tv2` d9bb485. Question: a tailnet Control client, as the Windows window is,
against a Linux daemon: type, answer a permission question, open a session, close it, resize. Windows itself was not
run: every check below ran on kramers (Linux) with a TCP client from an allowed loopback address standing for the
Windows node. Nothing in `roles.rs`, `admit.rs`, DESIGN §2 or the reference frames was changed.

## Table

Test names: T1 = `a_control_client_over_the_tailnet_types_answers_creates_resizes_and_closes` (new),
T2 = `over_the_tailnet_only_the_person_s_input_answers_a_permission_question`,
T3 = `a_session_made_over_the_tailnet_gets_the_daemon_s_environment_not_the_client_s`.
Role check: `allowed()` roles.rs:35 gives a Control client every message not listed above that line.

| action | protocol path | tested by | result on Linux | Windows-only, not verified |
|---|---|---|---|---|
| type | `Write`, `Paste`, `Key`; roles.rs:286 | T1 | works: shell read `GOT-AAABBBC` | key mapping, IME |
| answer | `Write`/`Mouse`, Human origin; roles.rs:286 | T2 | works: Human answers, Program held | origin of the key |
| open | `Create`; daemon env (roles.rs `Create`) | T1, T3 | works: in `ListSessions` | hosts-view start |
| close | `Close`; tab close = `Detach` | T1, `app.rs` unit | works: Detach keeps, Close ends | key to action |
| resize | `Resize`; `relayout` app.rs:1485 | T1 | works: `stty size` is `11 57` | cell grid on Windows |

Detail: `End session on host` (app.rs:1553, action `end_session` keymap.rs:130) sends `Close`; closing a remote tab
only detaches (`close_ends_session(true)` is false). A View client's `Resize`, `Create` and `Close` are denied
(`a_view_client_lists_every_session_attaches_and_gets_frames_but_its_input_reaches_nothing`). The new test also
asserts the daemon log has no `denied` line and no tailnet refusal.

## Does not work / not verified

- No refusal or missing path was found for the five actions on the daemon side. Nothing needed widening.
- Opening a NEW session on a tailnet-found device: the GUI has a way, it is the hosts view (`open_hosts`,
  app_hosts.rs:15). Its rows include every tailnet device that `tailscale status` lists as `Source::Tailscale`
  (hosts.rs:386) even without any `ssh-host` entry; Enter or `c` runs `connect` (app_hosts.rs:180), which dials the
  device's first IPv4 on the tailnet port when it is online (`tsway::first` tsway.rs:143), then `open_remote_ts`
  (app_remote.rs:133) puts a placeholder tab on it and `realize` calls `create_remote` (app_remote.rs:346) for the
  new session. Not found: any key in the fleet or session browser (tsfind.rs devices, `tailnet-discover`) that
  starts a new session; Enter there goes to an existing session (fleetview.rs:647, sessionview.rs:489). A new
  session needs the hosts view, and that does not depend on `tailnet-discover`. The path from the hosts row to
  `Create` is not covered by a test (it needs a real `App` and a window); only the daemon half is.
- The remote start spec of a device without `ssh-host` is the default `Posix` one (`remote_spec` app_remote.rs:33,
  `sh -c cd.. exec "$SHELL" -l`); that suits a Linux host. A Windows host would need `ssh-host.NAME.shell`.
- A device that is offline in `tailscale status`, or has no IPv4, takes the plain ssh path, not the tailnet.
- The whole Windows side (winit, ConPTY, the window, `cfg(windows)` code) was not run here. The GUI-side unit test of
  `relayout` for a Control remote tab was skipped: it needs an `App` with a window and a link, which the bin tests
  do not build; the daemon half (Resize accepted from Control, refused from View) is tested.
- The test shell receives `Key` text through the daemon's key encoder with `key: 0`; real key codes from the
  Windows keyboard were not exercised.

## Choices made

- One daemon-side test in the existing rig rather than a mock window: it uses the library `Client` that the window
  uses (`Client::over` with `Role::Control`) so the same messages travel, plus one raw stream for `Key`.
- A WINCH trap in the shell instead of polling `stty size`: the size is read by the shell itself after the change.
- No GUI change: the hosts view already offers the new-session path, so there was nothing small to add, and any
  new key or entry would need on-screen text (DESIGN §2).
