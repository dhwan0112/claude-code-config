# haetty design: updating the stable instance without closing the tabs (section 9)

> Part of the design. Index: [`../DESIGN.md`](../DESIGN.md) (section
> numbers are the same there). The text was moved verbatim from the former `docs/DESIGN.md`
> and corrected against the code on 2026-12-27 (§9.2, §9.4; §9.5 is new).

## 9. Updating the stable instance without closing the tabs (design only, 2026-11-07)

Written in stage V4 as design only and checked against the code on
2026-12-27. (a) and (b) are not implemented. A prototype of (b) inside one
process exists as test-only code (§9.5): it is compiled only for the daemon
crate's unit tests and is in no binary. §9.2 is corrected where the code
has moved on since V4. Today a new stable
version runs only after every stable window is closed and its daemon has
exited (§3.15). The sessions live in that daemon, so updating means ending
every program, Claude Code turns in progress included. Once haetty is
developed inside haetty, that becomes the main cost of an update.

What has to survive an update, per session: the program and its children
(a Claude Code turn may be mid-tool-call), the PTY, the screen and
scrollback, the Claude Code state (`ClaudeInfo`, attention, the injected
`--settings` file whose hook command names the old binary), the tab's place
in the window, and the observe consent (§6.1).

### 9.1 (a) Old and new daemon side by side

The old daemon keeps its sessions until they end; the new one takes new
sessions; the GUI shows the tabs of both.
- Needs per-version endpoints (`haetty/daemon-<protocol>.sock`, the pipe
  likewise): today both would want the same name. The hooks of old
  sessions run the old binary (its path is in their `--settings`), which
  dials its own version's endpoint, so old sessions keep reporting to the
  old daemon.
- The GUI must speak both protocol versions. postcard decodes enum
  variants by index and cannot skip unknown ones (§3.6), so a new GUI needs
  the old version's message types side by side — a frozen copy of
  `wire.rs` per supported old version — or a second, old GUI process for
  the old tabs, which is no longer one window.
- Risks: two daemons' state (tab sets, `last`, the closed list, tasks)
  written by both; `haetty status` and observers must ask both; the old
  daemon's bugs stay alive as long as its longest session; protocol
  compatibility becomes a permanent obligation.
- Size: large (versioned endpoints, a multi-version client, GUI routing
  per tab, status and observer merging). Protected areas: the endpoint and
  role code is untouched and the injected settings do not change.
  Moderate risk of subtle bugs, permanent cost.

### 9.2 (b) Hand the sessions to the new daemon

The new daemon starts on a temporary endpoint and the old one passes it
every session. The new daemon then takes the main endpoint and the old one
exits. The window does not survive this by itself today: it notices the
lost daemon and marks its tabs ended (`app.rs`, `mark_ended`); only tabs
of remote hosts reconnect. A reconnect to the new daemon, tab by tab, is
part of the work.
- **Linux: file descriptors.** The PTY master goes over the Unix socket
  with `SCM_RIGHTS` (plain `sendmsg`, no new dependency; `libc` is already
  used). The child stays where it is. It is not the new daemon's child, so
  `waitpid` cannot report its exit status: the new daemon watches it with
  `pidfd_open` + `poll` (Linux 5.3+) and knows *that* it ended, not the
  code. The old daemon must not exit before the handover. When it exits,
  its children are reparented to init and keep running (the PTY master is
  held by the new daemon), but exit codes of handed-over sessions become
  "unknown".

  What stage 2 must also name on Linux, from the Linux read of the stage 1
  branch (2026-12-29). Items, not a design. "Checked" means read in the
  code at main `5b0ea439`; the rest is the reader's claim from the man
  pages, not checked on a Linux machine for this text.
    - Dropping the session on the old side ends the program. Checked:
      `Session::drop` (`haetty-core/src/lib.rs`) tells the engine to shut
      down and joins it; the engine, if the child has input still unread,
      calls `hangup` (`haetty-pty/src/unix.rs`: kill the child, flush the
      terminal), and in every case its end drops the PTY master. The
      reader's claim: the last master descriptor closing hangs up the
      terminal, and the kernel sends `SIGHUP`. So the old side needs a
      detach that runs no `Drop` and no hangup. This is the Linux twin of
      the `Job::drop` note below.
    - Who knows the exit code. Checked: a wait thread started with the
      session (`child.wait()` in `haetty-core/src/lib.rs`) reaps the child
      and tells the engine. It lives in the old daemon's process, so the
      code is known as long as the old daemon lives and can pass it on; it
      is lost only once the old daemon has exited.
    - `pidfd_open(pid)` in the new daemon races with PID reuse (the
      reader's claim, `pidfd_open(2)`). The old daemon opens the pidfd
      while the child is its own and sends it in the same `SCM_RIGHTS`
      message as the master; the new daemon ends the session with
      `pidfd_send_signal`.
    - The socket (the reader's claims unless said): receive with
      `MSG_CMSG_CLOEXEC`; check `SO_PEERCRED` on the hand-over socket; the
      endpoint path must fit `sun_path`, 107 bytes (checked: nothing in
      `haetty-proto/src/transport.rs` measures it); the new daemon takes
      over the main path by `rename(2)`, and then the old `Listener::drop`
      must not unlink that path (checked: it removes the path it was bound
      to).
- **Windows: ConPTY handles.** A pseudo console is three handles inside
  the HPCON: the OpenConsole process, the "reference" handle (keeps the
  ConDrv server open) and the signal pipe. The PTY input and output pipes
  and the client process handle come on top.
  - Checked in Microsoft's source (`src/winconpty/winconpty.cpp`,
    microsoft/terminal; the vendored `conpty.dll` 1.25 exports these
    names):
    - `ConptyPackPseudoConsole(hProcess, hRef, hSignal, &hpc)` only packs
      such loose handles into a new HPCON ("for an inbound ConPTY session
      … so resizing and closing just work"; Windows Terminal's
      default-terminal handoff uses it);
    - `ConptyReparentPseudoConsole(hpc, hwnd)` only writes
      `PTY_SIGNAL_REPARENT_WINDOW` with a new owner HWND for the pseudo
      window (what `GetConsoleWindow()` returns, GH#2988). It moves nothing
      between processes.
  - So the handover is: the old daemon `DuplicateHandle`s the handles
    into the new daemon's process, and the new daemon calls
    `ConptyPackPseudoConsole` and goes on with resize and close as usual.
    This needs the side-loaded `conpty.dll` (the in-box `kernel32` has no
    Pack), which haetty ships already. Reparent is not needed (haetty's
    pseudo windows have no owner window today).
  - The client process handle gives the new daemon the exit code
    (`GetExitCodeProcess` works on any handle with query rights): unlike
    Linux, nothing is lost.
  - The handles are seven, not five: the three inside the HPCON, the two
    pipe ends on haetty's side, the program's process handle and the
    session's job object (`haetty-pty/src/win/mod.rs`). Three things
    follow from the code as it is:
    - The job has the kill-on-close limit, and `Job::drop` clears that
      limit on the shared object before closing. A handed-over session
      must be closed on the old side without clearing it, or the new side
      must set it again; and the new side must enter the job in its
      process table (`JOBS`).
    - The old daemon's reader thread must be stopped before the pipe end
      is passed, and a cancelled read must not be taken for the end of
      the output.
    - A session in Windows' own console host cannot be handed over this
      way; a first version hands over only sessions on the shipped
      `conpty.dll`.
- **The screen state is the hard part.** The PTY carries no history: the
  terminal state (grid, scrollback, modes, cursor, charsets, tab stops,
  palette changes, kitty keyboard flags) lives only in the old daemon's
  engine. Options:
  1. **Save and restore.** The own engine (§10) is the default now, and
     it has no state save: `haetty_vt::Terminal` has no `Clone`, no
     serialisation and no function that returns or accepts its state. Its
     only output is text with SGR (`haetty-vt/src/format.rs`), which
     leaves out the cursor, the modes, the tab stops, the scroll region,
     the keyboard flags, palette changes, the title, and on the alternate
     screen the primary screen and the scrollback. Replaying that text
     gives the right characters and colours for a shell's history and
     nothing else. An exact save and restore is new work in the engine.
     It can be checked with the differential tool of §10: save, restore
     into a fresh engine, compare cell by cell.
     - Ordering, so nothing is lost: the old daemon stops reading the PTY
       first and saves second; the PTY buffers in the meantime. The
       unparsed tail of the input goes with the state.
     - libghostty-vt is an optional engine now. It has a formatter
       (`Formatter`, `FormatterOptions`: VT format, with palette, modes,
       scrolling region, tab stops, pwd, keyboard modes, cursor, style,
       hyperlinks, protection, kitty keyboard, charsets) whose fidelity is
       not measured: whether it includes the scrollback and both screens
       is to be verified before a session on that engine relies on it.
  2. **Ask for a redraw.** A resize (SIGWINCH / ConPTY resize) makes
     Claude Code's fullscreen renderer draw its whole screen again. That
     covers the visible screen of full-screen programs, not a shell's
     scrollback or a program that does not redraw.
  3. Both: replay, then a resize as a safety net for full-screen programs.
- Claude Code state. The state is more than `ClaudeInfo`: four time
  fences decide whether a late event may clear a permission question, and
  working data backs the diff views (`Claude`, `haetty-cc/src/state.rs`).
  All of it goes over. Inside one process (§9.5) the whole value moves
  with the session and nothing is copied field by field. Between two
  processes it has to be written out and read back, and the fields that
  decide the permission wait must arrive exactly; `state.rs` has no export
  or import for that today.
- The `--settings` file stays where it is, but a starting daemon deletes
  every `settings-*.json` in its run dir, and the new daemon's run dir is
  the old one's on Windows always and on Unix when its socket is in the
  same folder. The new daemon must leave the files of the sessions it
  receives.
- Hooks. A hook is one short process per event that dials the default
  endpoint, waits at most 250 ms or 1 s and gives up in silence. During
  the switch the endpoint must be answered at every moment, and by the
  daemon that has the session: a report for a session a daemon does not
  have is dropped, and a `PermissionRequest` that is lost leaves program
  input unheld while a permission dialog is open. A `Hello` of another
  protocol version is refused as a whole, and the hook command names the
  executable's path, so replacing the binary in place changes the protocol
  the hooks of old sessions speak before any hand-over. (V4 assumed the
  old binary stays and only the `Hook`/`StatusLine` messages must stay
  compatible, or that the new daemon accepts the old protocol for Report
  clients only.)
- The listener. On Unix a dropped listener removes the socket path; the
  old daemon must not remove the path the new daemon listens on.
- Risks:
  - The handover window: both daemons alive, one session in neither. It
    must be short and atomic per session; a crash halfway must leave each
    session in exactly one daemon (one session at a time, acknowledged,
    rolled back on failure).
  - Lost exit codes on Linux.
  - The formatter's fidelity is not known yet.
- Size: medium to large (a handover protocol between daemons, fd and
  handle passing, replay, GUI reconnect, tests that update with sessions
  running, on both platforms).
- Protected areas: the handover is a new message family between two
  daemons of the same user. It needs its own role (a "Handover" client
  that may only send sessions, never input) — a change of the IPC role
  checks, to be reviewed. The permission-prompt path must survive intact:
  a session waiting for a permission answer keeps waiting, and only Human
  input answers it, in the new daemon as in the old.

### 9.3 (c) Close and resume, made smooth

Keep today's model, but make the update one action and lose as little as
possible.
- Palette "Update to the installed version". The GUI waits until no
  Claude Code tab is busy or asking (it knows `busy` and `attention`
  already). It then saves the tab set (`last`) with each tab's Claude Code
  session id, ends the sessions, and starts the new binary, which reopens
  the tabs. Claude Code tabs resume their conversations (`--resume`,
  already there); shells start again in their folders.
- What is lost: running shell programs and their scrollback, and a
  conversation's in-flight turn. Waiting for idle prevents the latter; a
  tab that never goes idle can be named and skipped.
- Optional: keep each tab's last screen as text (from the snapshot) and
  show it dimmed above the new prompt, so the person keeps the context.
- Risks: low; everything it uses exists. Size: small (one action, the
  wait, the restart). Protected areas: none (no input to sessions, no role
  change; `--resume` is the existing path).

### 9.4 Recommendation

1. **Now: (c).** Small, no protected area, and it removes most of the
   pain: updates happen when Claude Code is idle, and conversations come
   back.
2. **Later: (b), in stages.** Stage 1 (§9.5) is the hand-over inside one
   process. Stage 2 is the second process and needs, in this order of
   risk: no window in which a permission question is lost (an endpoint
   that is never unanswered and never answered by the wrong daemon, or
   reports forwarded by the giver); an answer for the engine's state
   (§9.2, "Save and restore"); a re-pointable event sink in shipped code;
   the hand-over messages and their role (protected); the handles on
   Windows and the descriptors on Linux, where it costs the exit codes of
   handed-over sessions; a record both sides agree on when either dies
   mid-way; the window's reconnect; a giver that goes on serving its other
   sessions while one is handed over (in stage 1 the whole giver daemon
   stands still until the receiver answers or the wait ends); and every
   kind of session stage 1 refuses, each of which a real update must move
   or must end knowingly: a held session, an ended one, a session with an
   editor server, a proxied session (every tab created with Claude
   integration whose program is not Claude Code), a session with a queued
   message or an open ask in the book, and a session the daemon is typing
   a message into. And before any handle passes, the two processes must
   prove to each other who they are; stage 1 shows nothing about that (its
   two daemons are threads of one process), and how it is done is not
   designed here.
3. **Not (a).** Speaking several protocol versions for good costs more than
   a one-time handover, and old daemons would keep old bugs alive.

### 9.5 Stage 1: a hand-over inside one process (prototype, test-only)

What exists: two daemons in one test process, and one running session that
moves from one to the other. The value that owns the session (`Sess`) is
moved; the program, the PTY, the engine thread and the screen are not
touched.

The steps: check, park the session's events, wait for the giver's own
queue to drain up to a barrier, detach the session into a parcel, offer the
parcel to the receiver, the receiver takes it out and enters it in its
table, the giver forgets.

Who has the session when a step fails:
- Up to the receiver's take, the value is in the parcel and the giver takes
  it back: the session stays with the giver.
- Between the take and the entry in the receiver's table, the receiver
  holds the value in a guard, under the parcel's lock. If the receiver
  fails there, the guard puts the value back into the parcel while the
  failure unwinds, and the giver, which sees the closed reply channel and a
  full parcel, takes it back: the session stays with the giver. A test
  injects that failure. The giver cannot look into the parcel during that
  stretch, so it never concludes "taken" while the receiver might still
  give the value back; that part holds by how the code is built (one lock
  held across the stretch) and no test tells it apart.
- From the entry in the receiver's table on, the session is the
  receiver's. A lost or late reply changes only what the giver can say.

What the giver says when it no longer has the session: "moved" only when
the receiver confirmed; "taken, not confirmed" when its wait ended and the
parcel was empty (the receiver has entered the session; the giver did not
hear that it finished); "lost or unknown" when the reply channel closed
and the parcel was empty. That last case is either a reply that was lost
after a complete adoption, or a receiver that failed after it had entered
the session, in which case the session ended with the receiver, as every
session of a daemon that fails ends today. The giver cannot tell the two
apart. A person then asks the receiver for its sessions: if it lists the
session, nothing is to be done; if the receiver is gone, the program was
ended and is started again (a Claude Code conversation is resumed).

What its tests show (unit tests in the file; all fifteen passed on
Windows on 2026-12-27 and have not been run on Linux yet, see the record
`history/2026-12-27-windows-handover-s1.md`):
- that the moved session's settings file is left by the giver, also when
  the giver ends, and is removed by the receiver at the session's end;
- that each early exit of the code, and a receiver that fails between its
  take and its entry, leaves the session in exactly one daemon;
- that a session waiting for a permission answer keeps waiting, that only
  human input answers it in the receiver as in the giver, and that a stale
  event does not clear the question after the move;
- that an event of a real session that arrives while its route is parked
  (the program's end) reaches the receiver.

What the code does and no test asserts: the rest of the bookkeeping a
daemon keeps per session outside the PTY and the engine. The giver sends
its subscribers `NoSession`, forgets the session's queries, closes the
observed range and writes `session_handed_over` with the outcome word; the
receiver clears the recent entries, opens an observed range and writes
`session_adopted`. Writing these down is what the prototype gives stage 2
here; they are read from the code, not measured.

What it does not prove: anything between two processes. No handle or
descriptor is passed, no endpoint changes hands, no engine state is saved,
no window reconnects, and "never in two daemons" holds here because one
value moves, which is not true of duplicated handles. Its failures are
early returns injected into the code, and one injected panic, not crashes
of a daemon process.

What it leaves open inside its own scope:
- A `PermissionRequest` that reaches the giver after it forgot the session
  is dropped, and the receiver, which never heard of the question, does
  not hold program input. Hooks are not forwarded from the giver to the
  receiver. A test shows this for a report that arrives after the move; one
  that arrives during it is reasoned, not tested. Closing it is the first
  item of stage 2.
- A receiver that fails after it has entered the session (see above).
- The whole giver daemon answers nobody while it waits for the receiver.

Where it is: `crates/haetty-daemon/src/handover.rs`, whose first line is
`#![cfg(test)]`, and eight lines in `lib.rs`, each under its own
`#[cfg(test)]`. No message and no role leads to it, and a test reads the
sources to keep it so. It changes no token a shipped build compiles: in a
test build a session's events go to the daemon through a sink that can be
parked and re-pointed, and in every other build through the plain sender
as before. So the tests run an event forwarder the product does not run,
and a product hand-over still needs a re-pointable sink in shipped code.
The sixteen inserted lines do move the line numbers of everything below
them in `lib.rs`, in every build: a panic location or a log record's line
from that file reads up to sixteen higher, so a shipped binary is not
byte-equal to the one before, though it runs the same code.

`haetty-cc/src/state.rs` is unchanged, by the person's decision of
2026-12-27: in stage 1 the Claude state moves by value with the session,
inside one process, and nothing exports or imports it. Stage 2 needs an
export and an import for a move between processes, and brings them as a
protected change of its own then.

Refused, not moved, in stage 1: a held session, an ended one, a session
with an editor server, a proxied session, a session with a queued message
or an open ask in the book, a session the daemon is typing a message into.
"Proxied" is the flag `launch` sets on a session created with Claude
integration whose program is not Claude Code, which includes an ordinary
shell tab; the prototype has not understood yet what such a session
depends on in its daemon, so it is refused, and it is on the stage 2 list.
