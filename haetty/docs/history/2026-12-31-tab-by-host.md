# 2026-12-31: a tab is its host and its session, not the session alone

Found by reading while item 139 was prepared. A local branch on `main` `1732a6e9`; the push waits for the person's
answer to item 146.

## A long copy in a remote tab

- Cause: `copy_in_background` always connected to this computer's daemon (`Endpoint::default_for_user`). A selection on
  the screen is taken from the window's own picture, so only one that reaches beyond the screen was lost, with one
  warning in the log and nothing on the screen.
- Fix: `copy_client` gives a remote tab the connection of its host's link. A local tab keeps a connection of its own.
- With the link down there is nothing to ask: a hint says which host is not connected.

`a_selection_longer_than_the_screen_is_copied_from_the_daemon_of_its_tab` runs two daemons inside the test, one in the
place of the remote host with 100 lines. Before the fix the copy ended with an error, after it all 100 lines come. The
test prints numbers of lines, never the text.

## Not checked

- Linux: not compiled, not run.
- A real window with a real remote host was not used.
