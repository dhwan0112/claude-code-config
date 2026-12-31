# 2026-12-31: "Add a server" is an ordinary shell tab again

`scripts/e2e/connections.sh` failed on Linux in the tenth batch ("add typed": zsh's first-run screen instead of the
command). Given by the coordinating session; branch `local/2026-12-31-add-server-shell` on `9c041c33`.

## Cause (by reading; the failure was seen on Linux by the merging session)

`b641c46a` made the shell tab of "Add a server" `TabSpec.plain`, to agree with README and CHANGELOG. `plain` makes the
window ask for a session without `claude_integration`, and the daemon's `proxy_env` then gives none of its variables,
`ZDOTDIR` among them. In a home without a `.zshrc` zsh starts `zsh-newuser-install`, which takes the pasted text.

## Choice made

The code goes back, and the documents follow it. The design (01, Connections) says "without haetty's integration and
never saved in a tab set" of the commands Enter runs, and calls "Add a server" a shell tab with the command typed. The
sentence that listed it among the tabs without integration came with `bdf7efb4` and was wrong when written: the tab had
the integration then. A tab with `plain` but with the shell integration (the other way) would be a third kind of tab
that nothing asks for.

So a `claude` typed in that tab has haetty's integration, the tab is saved in a tab set, and a `claude` started there by
an absolute path gets the note, as in any shell tab. The other corrections of `b641c46a` in README and
`docs/code/haetty-gui.md` stay.

## Other places

None: `run_connection` is the only code that types into a tab it has just opened. Every other `plain` tab runs its
command itself (Enter's commands, Git, Hosts, transfer) or is a desktop.

## Later (not tried, an item of its own)

In a home without a `.zshrc` zsh's first-run screen can still take the command where the shell gets no `ZDOTDIR`, as in
every version: `claude-integration = off`, `shell-integration = off`, or a shell with arguments
(`new-tab-program = zsh -l`). Proposed by the session that read this fix: for zsh, paste once the tab's screen state has
`bracketed_paste` on; when it is still off after about 5 s, paste nothing and show the command in the hint. No protocol
change.

## Checks

Windows, debug build:

- `add_a_server_types_into_a_shell_that_has_haettys_integration` (on every platform: what the window asks the daemon for
  the tab) fails with the tab `plain` and passes now. The window's unit tests: 1305 passed, 0 failed, 21 ignored.
- Not run: `scripts/e2e/connections.sh` with zsh, where the fault showed (Linux), and its Windows twin.
