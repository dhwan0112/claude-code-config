# 2026-12-31: a tab is its host and its session, not the session alone

Found by reading while item 139 was prepared. A local branch on `main` `1732a6e9`; the push waits for the person's
answer to item 146.

## A long copy in a remote tab

- Cause: `copy_in_background` always connected to this computer's daemon (`Endpoint::default_for_user`). A selection on
  the screen is taken from the window's own picture, so only one that reaches beyond the screen was lost, with one
  warning in the log and nothing on the screen.
- Fix: `copy_client` gives a remote tab the connection of its host's link. A local tab keeps a connection of its own.
- The link's connection is shared and answers one request at a time. While a long copy runs, another request of the window
  to the same host can wait for one piece of at most `ROWS_AT_ONCE` rows.
- With the link down there is nothing to ask: a hint says which host is not connected.

`a_selection_longer_than_the_screen_is_copied_from_the_daemon_of_its_tab` runs two daemons inside the test, one in the
place of the remote host with 100 lines. Before the fix the copy ended with an error, after it all 100 lines come. The
test prints numbers of lines, never the text.

## Three lookups by the session id alone

A session id is made by its daemon, so two tabs can have the same one: one daemon open under two host names, or a remote
daemon that gives an id it has seen. Three places looked for a tab by the id only and found the first.

- The selection (`Over::Term`) now names its tab by `uid`, and still its session: another session in the same tab ends
  the selection as before.
- `tools_read` gets the tab that `tab_at` found by host and session. The Connections screen remembers the tab it was
  opened for and takes only that tab's answer; before, the same folder name was enough for any host's answer.
- A worker's row carries its host, and a click goes to that host's tab. Only a row of this computer looks in
  `detached_workers`.

The host in these comparisons is the one of the link the answer came over, not one that the daemon sends. So a remote
daemon that repeats another tab's id reaches only its own tabs.

What an open Connections screen starts with comes from the tab itself or from the last answers, and those are kept by
host and folder (`last_place`).

Tests: the selection's own lookup (`selected_tab`) fails as it was before. The other three tests cover the parts that the
fix uses: `tab_of` (it compared both before too), `ConnView::answered` and the host in the worker's row and hit; each
fails when its comparison is taken out. That `tools_read` and the worker's click use them is by reading: both need a
window. `tools_read` no longer searches at all, it is given the tab.

## Left as it is

`restore_attached_widths` finds a tab by the session id too, at the start, before any remote tab is opened. A debug
assertion now says so. No unit test reaches it, because it needs a window: a debug build fails at its start if the order
changes, a release build does not check.

## Not checked

- Linux: not compiled, not run.
- A real window with a real remote host was not used.
