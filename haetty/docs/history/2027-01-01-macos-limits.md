# What haetty does not do or check on macOS (2027-01-01)

Branch `haetty/macos-gui-2`. How each part works is in the commit messages and [docs/code](../code/); the traps are in
[pitfalls](pitfalls.md). This is the list of limits alone.

## Missing

- No desktop notification. `App::notify` does nothing on macOS; the README's `notifications` line names Linux and
  Windows only.
- No release has a file for macOS, so an update in the app ends with "no asset". A Mac build comes from
  `tools/install-stable.sh`.

## Not recognised

- A program that writes a title without a space over its arguments: `macproc::args` takes only a first argument with a
  space that is not the program's name for a title. If such a title goes on into the environment, the rest can still be
  shown as arguments in the process list.

## Not tested

- `crates/haetty-gui/tests/tailnet.rs` is off on macOS: the tests dial from 127.0.0.3, which a Mac does not have
  without setup. The tailnet way is not tested there.
- The scripts in `scripts/e2e` need X11 and do not run on macOS. Windows were looked at by hand.
- The pictures of the reference scenes were not compared on macOS, only their character grids.
- Only x86_64 on macOS 15 was built and run; arm64 was not.
- macOS has no `flock`, which the git hooks need (`tools/heavy.sh` takes its slot with it and runs nothing without),
  and its `grep` has no `-P`, which two checks of `tools/test-heavy.sh` need.
