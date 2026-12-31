# The update's self-check starts the new version without a console (2027-01-01)

Branch `windows/2027-01-01-update-no-console`, on `main` `bedb93d2`. No protocol change, no screen, no protected file.

## What was seen

On Windows a console program that a program without a console starts gets a console of its own, unless the start says
`CREATE_NO_WINDOW`. With the default terminal left to Windows, that console is Windows Terminal. The update script's
stand-in for a version that ends at once was a console program, and haetty started it from a hidden desktop. The
Windows log `Microsoft-Windows-AppModel-Runtime/Admin` has four starts of Windows Terminal, about 0.6 s each, at the
times of two runs with that stand-in. That its window was drawn on the desktop in use is likely and was not seen by
anyone who measured it.

haetty starts a new version in two places:

- `haetty-update/src/flow.rs`, `run_version`: `--version` of the version just installed, with its output read. It had no
  flag. It has one now.
- `haetty-gui/src/updater.rs`, `restart_after_close`: the new version itself, after "Restart now". It stays as it is. A
  released `haetty.exe` is a program with a window, not a console program: Windows gives it no console and ignores
  `CREATE_NO_WINDOW` for it, so the flag would change nothing for a real version. Only a stand-in that is a console
  program gets a console there, and the script's stand-in is built without one
  (`windows/2027-01-01-e2e-quiet-notify`).

A person who updates sees no difference: the real new version never brought up a console.

## Why the test did not find it

`hosts.rs` has a test that every program haetty starts goes through `without_console_window` or is named with a reason.
It read `haetty-gui` only, two folders of it, and each file only up to its first test module. It now reads the `src` of
every crate but `haetty-testkit` (used by tests only), with all folders under it, and leaves out each test module up to
its closing brace, with Windows line ends too. The six starts it newly meets that carry no flag are named with their
reasons. A reason is given for a file and a function, not for a whole file: a new start in another function of the same
file fails the test; a second start inside a named function does not.

## Proposals, nothing changed

- `haetty orch slot run` (`orchcli.rs`, `slot_run`) and the `claude mcp` commands (`mcp.rs`, `admin`) start their
  program without a flag, on the console of the command line. When their output is redirected, haetty does not attach
  to its parent's console, so by reading the program could get a console of its own. Not measured.
- A debug build of haetty is a console program (`main.rs`, first line). Started by a parent without a console, as in
  the "a shortcut" cases of `start-folder.ps1`, it gets a console. The scripts are for release builds; a script could
  refuse a debug build.
