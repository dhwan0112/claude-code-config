# 2026-12-31: a tab is its host and its session, not the session alone

Found by reading while item 139 was prepared. Branch `windows/2026-12-31-tab-by-host`, on `main` `1732a6e9`; the person
approved its push on 2026-12-31 (item 146).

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

### What a host may answer

Found by an independent reader: with the rows coming from a remote host, the copy trusted the answers. A host that sent
the same place again and again kept the copy running and its memory growing. Now:

| the host | the copy | without the check |
|---|---|---|
| sends rows from before the place asked for | ends | runs until the time limit |
| sends more rows than asked for | ends | takes them |
| sends row numbers that cannot be added | ends | goes round until the time limit |
| sends blank rows without an end | stops at 16 Mi rows and says it was cut | runs until the time limit |
| answers slowly | ends after 30 s in all | goes on as long as the host does |
| closes the connection | "the connection to HOST was lost" | "took too long" |

Each row is a test with a made-up host inside the test, shown failing with its check taken out. Each piece becomes text as
it comes, so the rows are not kept. `a_copy_in_pieces_is_the_text_of_the_whole…` compares it with the text made in one
go, also when the scrollback has dropped the first rows. There a rectangle now starts at its own column; before, it
started at column 0.

An answer to `GetRows` has no number. One that came after its copy had given up stayed in the shared connection, and the
next copy of that session took it for its own (found by the same reader). `rows_within` now sends a `Sync` before each
question, under the same lock, and takes rows only after the answers to all `Sync`s the client has sent; the daemon
handles one client's messages one after another and answers both on the same channel (by reading: `roles.rs`,
`Daemon::message`).

`Synced` has no number either, so a late one was taken by the next `Sync`. The client now counts the `Sync`s it has sent
and the answers it has taken, and `sync`, `confirmed` (`set_relay`, `relay_result`) and `start_held` wait until none is
missing. So these three also change, outside a copy: after a `Sync` that timed out, they wait for their own answer within
the same time limits as before. No protocol change.

`Client::wait_reply` also ends when other messages keep coming past its time. Each of the three calls and this end has a
test that fails without the change.

Rows that are gone (an empty first answer, or one that starts after the selection) gave an empty text, which emptied the
clipboard; for an empty first answer with a hint about the first 16 MiB, which came with the limits above. Now nothing is
copied and a hint says so.

When only some of the rows are left, those are copied. That had the hint about the first 16 MiB when the end of the
selection was gone, which was not true, and no hint when its start or its middle was gone. Now `rows_as_text` says which
it is (`Part`), and the hint is "copied only a part: HOST no longer has all the selected rows". A local tab's copy says
the same with "haetty's daemon". `rows_that_go_in_the_middle_of_a_copy_are_told_apart_from_a_copy_cut_at_its_limit`.

### The wait beside a long copy

Measured on Windows on one computer: a daemon inside the test, 100,000 lines of 73 characters, `list_sessions` asked every
5 ms on the same connection while the copy ran, three copies each. The measuring test is not kept.

| build | the whole copy | one piece of 2000 rows, median | the longest wait of the other request | the same request alone, longest |
|---|---|---|---|---|
| release | 1.2 to 1.3 s | 26 ms | 24 ms | 0.1 ms |
| debug | 4.3 to 4.5 s | 78 ms | 93 ms | 0.3 ms |

So the piece stays as it is. A real network was not measured. Calculated: a cell is about 3 bytes on the wire, so such a
piece is about 0.4 MB and takes about 0.3 s at 10 Mbit/s, and the other request waits that long. The whole selection above
would take about 17 s there. A copy near `COPY_LIMIT` over a slow link can therefore reach the 30 s, and then nothing is
copied.

### Choices made

- The hint of a partial copy is wider than what the independent reader asked for (rows that go in the middle of a copy):
  it also comes when the start of the selection is gone, where a part was copied without a word before.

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
fails when its comparison is taken out.

`tools_read` and the worker's click need a window, so types hold them (`app_tabat.rs`): `tools_read` takes a `TabAt`,
which only `tab_of(tabs, host, session)` makes, and a worker's hit is a `WorkerAt` whose host and session cannot be read
apart. The old calls put back do not compile.

## Left as it is

`restore_attached_widths` finds a tab by the session id too, at the start, before any remote tab is opened. A debug
assertion now says so. No unit test reaches it, because it needs a window: a debug build fails at its start if the order
changes, a release build does not check.

The same kind, not urgent, by reading: when a link is down these ask the local daemon about a remote tab, or look by the
id alone. `app.rs` `reattach` and `attach_detached`, `app_sidebar.rs` (the detached worker), `app_select.rs` (the first and
last cells of a selection that starts beyond the screen).

## Not checked

- Linux: not compiled, not run.
- A real window with a real remote host was not used: person check 46.
- `remote.ps1 -Window` (53 passed, 0 failed) and `held.ps1` (15 passed, 0 failed) ran on `86638fb4`, after its push: before
  the change for late answers.
- `select.ps1` was not run: it needs the pointer of the desktop in use.
