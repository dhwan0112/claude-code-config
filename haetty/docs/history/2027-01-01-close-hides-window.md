# 2027-01-01: the window goes when haetty closes, not when its process ends

After "Restart now" the old window stayed on the screen, frozen, beside the new one. An independent run in a real window
(`wt-wincheck-r`, `main` at `40d5443e`, debug build, Windows, two runs) measured from the press: the new window shown
after 10.4 s and 10.3 s, the old one gone after 30.5 s and 31.1 s. The new version was confirmed both times. The
releases 0.6.1, 0.11.0, 0.12.0 and 0.13.0 have the same order in `main.rs` (read only).

## Cause

winit's `Window::drop` on Windows only posts the message that makes the window's own procedure destroy it
(`platform_impl/windows/window.rs`, 0.30.13). `main` drops the `App` after `run_app` has returned, so no loop takes that
message, and the window stays until the process ends. After an ordinary close the process ends right away. After
"Restart now" it first waits for the daemon or for the window's programs, starts the new version and watches it for 20 s
(`restart_after_close`).

## What changed

`App::exiting`, which winit calls once when its loop ends, by whichever way, hides the window. `set_visible` acts at
once on the window's own thread. It is not destroyed earlier: hidden is enough for the person, and `drop(app)` keeps its
order.

What is on the screen after "Restart now", in the measured case. Before: the frozen old window alone for about 10 s,
then both windows for about 20 s. After: no window for about 10 s, then the new one alone. The time until the new window
is not changed.

Those 10 s, from the measured log and by reading: 0.3 s until the window had closed, then the daemon. With no session
and no client it ends itself after 10 s (`idle_exit`), and "Restart now" waits for that end, so that the new version
gets a daemon of its own version. Starting the new version is what is left, about 0.1 s, so a debug build does not
explain the time. When something else keeps the daemon (another window, a session without a window, `tailnet-listen`)
and the new version speaks the same protocol, it is not waited for, only this window's programs are, up to 15 s. With
another protocol and a daemon that is kept, the wait is the whole 30 s.

## Checked

Whether a window is on the screen is not measured by a unit test. `the_window_is_hidden_when_its_loop_ends` reads the
source; without the fix it fails. Its first text passed without the fix as well: it searched all of `app.rs` and found
the words in the test itself. It reads only the part before the tests now, and turns CRLF into LF first: the independent
reader showed that on a CRLF checkout it still found itself. Tried on copies with LF and with CRLF: it passes with the
fix and fails without it. All tests of `haetty-gui` (`cargo test -p haetty-gui --tests`, debug build) on `5f1d264a`,
before that last change of the test: 1530 passed, 0 failed.
The real check is the same window run with this change; it is not done yet. Linux: not
compiled, not run; on Wayland winit's `set_visible` does nothing.

## Does the new window come to the front

Raised by the independent reader; by reading, not seen. Windows lets a process bring its window to the front when it is
the foreground process, was started by it, or had the last input. Until this change the old process still had the
foreground when it started the new version, unless the person had gone elsewhere. Now another program comes to the front
when the window is hidden, about 10 s before that start, so only the last input can give the right, and only when the
person has touched nothing since. The old process starts the new version itself and lives on for 20 s, so it could pass
that right on with `AllowSetForegroundWindow`, as `hand_over` does; `restart_after_close` did not.

It does now, right after the start (approved by the person on 2027-01-01, item 178). Not measured; on a hidden desktop
the rules for the foreground window can differ. By reading, the new window should come to the front when nothing was
touched, and should not push another window away when that one was clicked.
`the_new_version_gets_the_right_to_come_to_the_front_as_soon_as_it_runs` reads the source for the call and its place:
on copies with LF and with CRLF it passes, and fails without the call or with the call after the 20 s watch. The other
way, hiding the old window only once the new version is started, was not taken: the frozen window would stay for 10 s.
