## haetty-daemon

### `crates/haetty-daemon/examples/attach.rs`

A client that creates one session on a daemon (or a relay in front of `haetty bridge`) and reads its frames, the way a window does, for a number of seconds (stage R6, bytes per second over a bridge).

```text
cargo run --release -p haetty-daemon --example attach -- --socket PATH --secs N -- PROGRAM [ARGS...]
```

`PS1=$ ` is set for the program. The session is closed at the end. `PATH` is a Unix socket path, or on Windows a pipe name (`\\.\pipe\NAME`): it goes unchanged into `Endpoint`, and `Client::connect` takes the same pipe transport and the same per-user pipe checks as every other client (Role::Control). On Windows the relay in front of it is the C# `relay.exe` that `scripts/e2e/windows/bridge-measure.ps1` builds; `bridge-relay.py` is the Unix relay.

### `crates/haetty-daemon/examples/latency.rs`

Key to frame latency through the daemon (DESIGN.md §3.4).

```text
cargo run --release -p haetty-daemon --example latency -- [N] [--socket PATH]
```

- Starts a daemon on a temporary socket; with `--socket PATH` it connects to the daemon or relay already listening there instead (e.g. a relay in front of `haetty bridge`).
- Runs `cat` (the PTY echoes) in a 120x36 session, then N times sends a key from a control client and waits for the frame in which the echoed character appears.
- Prints median, p95 and max. It does not include the GUI's drawing (logged separately at trace level as "frame drawn in").
- `HAETTY_ENGINE=ghostty` runs the session on libghostty-vt (the default is haetty's own engine).
- Writes only inside `haetty_testkit`'s run directory, never the real home.

### `crates/haetty-daemon/src/corrections.rs`

Correction candidates and "caught by" lines (stage PL, DESIGN.md §13): what the hooks already report, read once more for the moments the person probably corrected Claude. A candidate is a mark on the tab, never a record; the person's note is written by the GUI or `haetty lesson add`.

- `MARK_TURNS` (3): a candidate's mark goes after this many further turns.
- `MAX_READ` (512 KiB): files larger than this are not compared, so a person's edit of them is not seen.
- `names`: whether a name occurs in the text as a whole word (no letter, digit, `_`, `-`, `.` or `/` on either side).
- `caught`: the groups whose encoded lessons name a check that the text names (L4: by the name only, never a guess).

### `crates/haetty-daemon/src/desktop.rs`

The machine's desktop for a Control client (stage RD1, design/28; protocol 35). `Desks` is the registry the `Daemon` owns next to `sessions`: a desktop is never in `ListSessions`, the health counts, `occupied` or an Observe list, and its event log lines carry no session.

- `open(owner, role, req, source, tx, ev)`: refused (`DesktopOpened` with `Refused`) for any role but Control, and when two desktops are open already (`two desktops are open on this machine already`; an opening one counts). Otherwise it starts the thread `haetty-desk-{id}` and returns at once: opening may wait for the person's click, so the main loop never blocks on it. The id is `d{ms:x}-{n:x}`.
- The thread makes the source with the factory on a helper thread (`open_source`) and polls its control channel every 50 ms while it waits, so a cancel is seen at once (`Source::Auto` is the portal when a `wayland-*` socket of this user is in `$XDG_RUNTIME_DIR`, else X11 with the display named by `HAETTY_DESKTOP_DISPLAY` when that is set (a test hook: `haetty bridge` strips `DISPLAY` from a daemon it starts, and without the hook that daemon would fall back to `DISPLAY` or `:0`, the real screen), else the `DISPLAY` of the daemon, else `:0`; elsewhere than Linux it is refused with `desktops can be shown only from Linux machines`). A cancelled open drops what the helper returns later, sends nothing and frees its slot. It then waits up to 20 s for the first frame, answers `DesktopOpened` (the size of that frame; the logical size for the portal) and sends the first picture. A source error before that is the refusal's reason, with no `DesktopClosed` after it.
- Cancel while opening: the window sends `DesktopClose { desk: "req-{req}" }` for a desktop it closed before `Ready`; `close` finds the owner's desktop with that request number (any other owner, number or malformed text is ignored; real ids start with `d`).
- Credit flow: the thread holds one credit at the start. A picture is encoded with `haetty_desktop::tiles::Encoder` and all its parts sent only while it holds a credit; with none, the thread keeps no copy of the screen, only the merged damage (more than 256 rectangles means unknown, so a full diff), the newest cursor and stamp (`Pend`), and it encodes `Source::current` when the credit returns. `DesktopNext { seq }` gives the credit back only when `seq` is the last sent seq and the sender owns the desktop; any other is ignored. The write queue to a client is unbounded, so a picture is also held back while more than `MAX_QUEUED_MESSAGES` (16) messages wait in it, whatever credits arrive; a window that grants credits and does not read costs a bounded queue.
- It ends on `DesktopClose` (owner only), on the owner's `Ev::Gone` (`the window is gone`), on a source error (the error's text), on a failed send, and when the daemon ends (the control channel closes; the thread is not joined then). It sends `DesktopClosed { reason }` and `Ev::Desktop(Closed)`; the main loop joins the finished thread, so health sees no leaked thread.
- Event log: `desktop_opened` (`desk`, `kind`, `width`, `height`) and `desktop_closed` (`desk`, `reason`, `frames`, `bytes`, `duration_ms`; bytes are the tile payload sizes plus a fixed amount per operation). Never a pixel or a window title.
- Tests: a fake `FrameSource` drives credit flow, the two-desktop limit, roles, close on Gone and a failing or refusing source; `TEST_FACTORIES` (test builds, keyed by state folder) lets unit tests start a real daemon with the fake source, a Control `Client` that draws it, and a raw Observe connection that gets `Denied` for the three messages and no `Desktop*` message at all.

### `crates/haetty-daemon/src/desktop/dbus.rs`

A small D-Bus client of our own (no zbus, which brings an async runtime): the session bus over a Unix socket with the EXTERNAL handshake, file-descriptor passing, and only what the ScreenCast portal needs. Linux only.

- `Connection`: connects to `DBUS_SESSION_BUS_ADDRESS` (or `$XDG_RUNTIME_DIR/bus`), authenticates, sends `Hello`, and offers `call` (reply with a timeout), `notify` (no reply), `get_property` and `portal_request` (a portal call whose answer arrives as a `Response` signal); signals that arrive meanwhile are queued (at most 256).
- Limits against a hostile or broken peer: a message body over 1 MiB, more than 16384 header fields, an array over 64 MiB, nesting deeper than 32, more than 16 descriptors in a message or 64 queued, an authentication line over 4096 bytes, and a handshake over 5 s are errors, never a panic or an unbounded allocation.
- `Value` is the small set of D-Bus types in use (basic types, strings, object paths, variants, arrays, dictionaries, structs, file descriptors); marshalling and parsing follow the D-Bus specification and are tested against byte strings and round trips.

### `crates/haetty-daemon/src/desktop/pipewire.rs`

The PipeWire video stream of a portal session, loaded with `libloading` at run time (`libpipewire-0.3.so.0`), so the release binary needs no PipeWire at link time. Linux only.

- `process_api`: the library is loaded once per process, `pw_init` is called once right after, and the library is never unloaded, because a later load would start without `pw_init` and fail to make a thread loop; every `Stream` copies the same function pointers.
- `Stream::connect(fd, node)` builds a thread loop, a context on the portal's descriptor and a stream that offers BGRx, BGRA, RGBx and RGBA (SPA video format numbers 8, 12, 7 and 11, pinned by a test) in shared memory only (a DMA-BUF buffer ends the desktop with an error).
- `process` runs on PipeWire's loop thread: it takes every queued buffer, keeps the pixels of the newest one and merges the damage of the older ones. When the newest has no pixels (a cursor-only buffer, a corrupted one, one smaller than its picture), the merged damage is kept in `State::carry` and added to the next frame that has pixels; `None` there means unknown, so the next frame is diffed in full. A format change sets it to unknown.
- `Source::wait` returns the newest frame (damage `None` means diff everything); a cursor-only change returns the current frame with empty damage; `current` is the last frame returned.
- `publish_into(state, format, grabbed, skipped, stamp)` is the frame bookkeeping without PipeWire: a buffer with pixels becomes the pending `Captured` (its damage merged with the damage carried from buffers without pixels and with a pending picture not yet taken, whose memory is reused); a buffer without pixels only carries its damage and may update the cursor. It returns whether the waiting `wait` must wake.
- Tests: the C struct layouts, pod encoding and parsing, the format numbers, copy of padded rows and the channel swap, damage merging, that the installed library exports every function used, and `publish_into` (damage carried to the next picture, unknown damage staying unknown, a pending picture merged and its memory reused, a cursor move waking once).

### `crates/haetty-daemon/src/desktop/portal.rs`

The ScreenCast portal as a `Source` (GNOME Wayland): `CreateSession`, `SelectSources` (monitor, cursor as metadata, `persist_mode` 2 with the stored restore token), `Start`, then `OpenPipeWireRemote`, and a `pipewire::Stream` on the descriptor. Linux only.

- Token file: `state_dir/desktop-portal-token`, mode 0600, replaced atomically (written to `.tmp`, synced, renamed) with every new token, since a token is used once; read back only when it is non-empty, at most 512 bytes and printable ASCII.
- Waiting: 30 s for each call and up to 120 s for the person's consent; a refusal gives `the screen-sharing consent was not given on this machine`. The daemon's thread does not read its control channel during this wait, so `Run::open_source` runs it on a helper thread and a cancel does not wait for it.
- Closing the source closes the portal session.

### `crates/haetty-daemon/src/desktop/source.rs`

The contract between a capture source and the desktop thread. `Captured` is one frame: `width`, `height`, `stride` (bytes per row), BGRx `data`, `damage` (`None` means unknown, so diff all), `cursor` and `stamp_ms` (wall clock when captured).

- `Source::wait(timeout)`: `Ok(None)` means nothing new within the timeout, `Ok(Some(frame))` a new frame valid until the next call, `Err` ends the desktop with that text as the reason.
- `Source::current`: the last frame `wait` returned (`None` before the first), so the thread can encode the newest picture later without having copied it.

### `crates/haetty-daemon/src/desktop/x11.rs`

The X11 source: pure Rust `x11rb` `RustConnection`, MIT-SHM for the picture, DAMAGE for what changed (rectangles coalesced to at most 24) and XFixes for the cursor. Linux only.

- `open(display)`: the display named (the daemon passes `HAETTY_DESKTOP_DISPLAY`), else `DISPLAY`, else `:0` when its socket exists. Under a test (`HAETTY_TEST_TMP` set) only the named display or the private Xvfb that `scripts/e2e/xvfb.sh` exports as `HAETTY_XVFB` is used, never `DISPLAY` or `:0` (`pick_display`, test `a_test_never_falls_back_to_the_real_display`; an e2e run captured the real `:0` on 2026-12-27 before this rule); a display that does not exist is refused with a reason. Without MIT-SHM the picture is fetched in bands of at most 4 MiB.
- The first frame has damage `None`; a cursor move alone returns the current frame with empty damage.
- Tests: coalescing and clipping run everywhere; the Xvfb tests (`xvfb_capture`, `xvfb_refuses_missing_display`) are ignored and run only under `scripts/e2e/xvfb.sh`; `xvfb_capture` returns at once with a message unless `HAETTY_XVFB` equals `DISPLAY`, so it never reads a real screen.

- Desktop input (stage RD2, design/29; protocol 36): `Daemon::desktop_input(c, msg)` takes the five input messages and is the dispatch from `roles.rs`; the role, desk, setting, hold, rate and payload checks are the gate's (`desktop/input.rs`). An arm request needs the desk to be open, owned by the client and of kind `x11`; a Portal desk answers `Refused` "input works on X11 desktops only" (Wayland input waits for the kramers portal test). Answers: `DesktopInputState { Granted }`; on a refusal `Denied` (for a permission question or a working Claude, with the wording of design/29 section 29.5) and `DesktopInputState { Refused { reason } }`. The machine's `desktop-input` is read from `config_dir()/config`. The event log gets `desktop_input_refused` (the reason only) and `desktop_input` (counts of events, refusals and dropped keys, never a key or a position). A desk's close, a client's end, a refusal and the setting turning off release every key and button the desk holds. `desktop_hold_check` also notices the setting turning off, when the next client message or session event comes after at most 2 s.

### `crates/haetty-daemon/src/desktop/input.rs`

The one gate every desktop input message passes (stage RD2, design/29 sections 29.2, 29.3, 29.5, 29.8; protected area, approved: the file is listed in `tools/protected-paths`). No other module calls the injector: `no_module_but_input_calls_the_injector` reads every other source file and fails on any line that names `xtest` or `Inject` (the single `pub(crate) mod xtest;` line of `desktop.rs` excepted).

- `Gate<I: Inject>` owns an injector and one record per armed desk (the arming client, the keys and buttons it holds, a one-second message count). `handle(&Ctx, &Msg) -> Verdict` is the only way in. `Ctx` carries the client id, its role, whether the machine's `desktop-input` is on, a `Holding` and the time. Nothing is cached: the setting and the hold are read at every message.
- Order of checks for a message: the role must be `Control` (else `Denied`); `Arm` is handled on its own; any other message needs a desk armed by this same client (else `Denied`, so another window cannot type into or disarm a desk); the rate (more than `MAX_PER_SECOND`, 2000, in one second refuses with `Refusal::Rate`, reason "too many"); the setting; the hold; then the payload's own `valid()` and, for a position, the picture size against the injector's `screen()`; a malformed or stale event is `Dropped` and the desk stays armed. A refusal releases every key and button the desk holds and ends the desk, so the next message is `Denied` until the client arms again (R3: nothing re-arms by itself).
- `Arm { on: true }` is `Granted` only with the setting on and no hold; `Arm { on: false }` releases and is `Done`. `Verdict::Refused(Refusal)` carries what the daemon must answer: `Refusal::reason()` is the text for `DesktopInputState::Refused`, `Refusal::denied()` the `Denied` wording for a permission question (design/29 section 29.5) or for Claude working; the other refusals have no `Denied`.
- R1 (design/29 section 29.5): `Holding::hold()` returns `Some(Hold::Asking)` while any session of this daemon has an open permission question or was answered and its turn has not ended, and `Some(Hold::Working)` while a Claude Code turn has not ended. It is a trait with a blanket impl for closures so the check is tested without a daemon. `hold_changed(&dyn Holding)` is for the moment a session starts asking: it releases and ends every desk and returns one `Notice { desk, client, refusal }` per desk to answer. `setting_changed(false)`, `client_gone(client)` and `close_desk(desk)` do the same for the setting turning off, a client leaving and a desk closing.
- Key state: a key down is remembered by `(keysym, code)` (a second down is a repeat and passes), a key up is passed only for a key held (otherwise `Dropped`), at most `MAX_HELD` (64) keys and 64 buttons are held, and a button press for a button already held is `Dropped`. Release order is keys, latest first, then buttons.
- `Inject` is what an injector offers: `key` (returns `Ok(false)` when no keycode could be made for the keysym, counted as dropped), `motion`, `button`, `wheel` and `screen`. An injector error refuses with `Refusal::Injector` and ends the desk.
- `take_counts()` returns and clears the number of events passed, refusals and dropped keys: counts only, never a keysym or a coordinate (RULES #11). `Msg` and `Verdict` print no keysym or coordinate in `Debug`.
- `Inject::ready()` is called when a desk is armed, after the setting and the hold: an injector that cannot open (no XTEST, no display) refuses with `Refusal::Injector`. `any_armed()` says whether any desk is armed.
- `SettingFile` reads the machine's `desktop-input` from the config file by size and change time, at most every 2 s (`SETTING_EVERY`) and at once on an arm request; a missing file, one over 1 MiB or any value but `on` is off; the last `desktop-input = ...` line wins and a `#` line is skipped (`parse_setting`).
- `Display` is the injector the daemon owns: the X11 injector on Linux (opened at the first arm, on the display `x11::choose_display` picks, so under a test only a named display or the private Xvfb `HAETTY_XVFB` is ever used) and a stub that refuses elsewhere. `desktop.rs` reaches the injector only through `input::Gate<input::Display>`.

### `crates/haetty-daemon/src/desktop/testx.rs`

Test support only (`cfg(test)`, Linux): a private Xvfb started with `-displayfd` (stopped by its PID with `kill -TERM`; without an `Xvfb` binary `Server::start` returns `None` and the test prints a skip line), and an x11rb `Client` with a window that records key and button events, the pointer position and the keys down. It never reads `DISPLAY`.

### `crates/haetty-daemon/src/desktop/xtest.rs`

The X11 injector (Linux only): XTEST through x11rb's `RustConnection` (features `shm`, `damage`, `xfixes`, `xkb`, `xtest`). `Xtest::open(display)` connects to the display it is given (never to `DISPLAY` by itself), checks that the XTEST extension answers and reads the keyboard map; a missing extension or an unreachable display is an error.

- Keys: with the XKB extension (every X server haetty meets has it) the keysym is looked up in the XKB map (`GetMap`, key types and key symbols) in the group that is in effect at that key press (`GetState`), so a second layout such as `us,kr` or `us,ru` presses the key that types the keysym in that group and never the first group's key by mistake. A key with fewer groups follows its out-of-range rule (wrap, clamp or redirect). Only levels reached with no modifier or with Shift alone are pressed from the layout (Shift held around the key unless the person holds it); a level that needs AltGr or another modifier is treated as absent. First the physical key (`code + 8`, the evdev to X offset), then any keycode, then a spare keycode (all columns of the core map empty) that is bound to the keysym with `ChangeKeyboardMapping` for as long as the key is down and emptied again on release (the way `xdotool` types a character outside the layout; clients get two `MappingNotify`). A spare keycode types its keysym in every group. Both maps are read again when a `MappingNotify`, an XKB `MapNotify` or `NewKeyboardNotify` arrives (the injector selects the two XKB events). Without XKB the core map's columns 0 and 1 are used, as before.
- Decided by the person, 2026-12-27: x11rb's `xkb` feature is used (RD2 question, recommended); no new crate (the feature is part of `x11rb-protocol`).
- Pointer: `MotionNotify` with absolute root coordinates; the screen is the root window, so a position from the picture goes through unchanged. Buttons are XTEST button presses (1, 2, 3, 8, 9). The wheel adds 1/120 notch units and presses buttons 4/5 (up/down) and 6/7 (left/right) once per whole notch, at most 16 per message, keeping the remainder.
- Unit tests build XKB maps by hand: the current group is read and never the first by mistake; out-of-range groups wrap, clamp or redirect; a level that needs AltGr is not pressed. The Xvfb test sets `us,ru` with `setxkbmap -display` on its own Xvfb (skipped without `setxkbmap`), locks the second group and checks that short i is the Q key there, q goes through a spare keycode, and q is the Q key again in the first group.
- The test starts Xvfb on a free display chosen with `-displayfd`, runs an x11rb client with a window that selects key and button events, injects through `Xtest` and through a `Gate`, and stops Xvfb by its PID with `kill -TERM`. It never reads `DISPLAY`. Without an `Xvfb` binary it prints a skip line and passes.

### `crates/haetty-daemon/src/gitq.rs`

`Query::GetGit` (stage G5, protocol 34; design/19 §19.6): the git questions of a window about repositories of this machine, by folder. Everything is read only and the window never chooses a git argument.

- Role: `answer` refuses with `needs the control role` unless `job.commands` (set from `role == Role::Control` in `Daemon::query`), before it looks at the folder; an `Observe` client, and a later `View` role, get nothing, not even the list. `roles.rs`, `Daemon::message` and `Daemon::input` are not touched.
- Which repositories (`Listed { tops, worktree_of }`): the tops of `git-repos` and `mcp-task-repos`, read from `config_dir/config` on every question (`config_list`: read through `haetty_core::theme::lines` as the window reads its settings, the last line of a key wins, entries trimmed and empties dropped, the file read to 64 KiB, only those two keys), of the `repo` and `worktree` of each task record in `state_dir/tasks` (`load_tasks`), and of the folders of the daemon's live sessions (`Job.folders`); then the worktrees `git worktree list --porcelain` names for each of those. At most `MAX_REPOS` (200). A worktree entry counts only when its folder is the top of a repository itself, so a stale entry now holding another repository is not listed. A linked worktree is listed with `worktree_of` (the first entry of the list). A folder whose path is not UTF-8 is not listed.
- Path rule (`resolve`): `dir` must be absolute, at most 4096 bytes and without a `..` component; it is canonicalised (links resolved; on Windows the `\\?\` prefix is dropped so both sides agree), `gitview::find_top` gives its top, and that top must be a listed top. So a subfolder resolves to its top, and a sibling with the same prefix, a link out of a repository, a folder that does not exist, a relative path, an empty or over-long one, and any folder of an unlisted repository all give the one answer `Answer::Refused` `not a listed repository`, naming nothing. Git runs with `-C top`, never with `dir`. A question is first resolved against the lists alone; only when that fails are the worktrees added, so a listed repository costs no `git worktree list`.
- The six read subcommands: `status`, `log`, `for-each-ref` and `worktree` run through `run`, which refuses any other first word (`GATED`) and puts `-c core.fsmonitor=false` before it, so the repository's own fsmonitor program is never started; their arguments are `haetty_cc::gitargs` (`Status`, `Log` with `LOG_COUNT` 200, `Changes`, `Branches`, `Worktrees`). `Tree` and `Commit` are `gitview::tree` and `gitview::commit` with `Limits::default()` (3 s, 300 files, 2 MiB a file, 16 MiB in all), which run `status` (with the same fsmonitor guard), `rev-parse` (the HEAD check), `diff-tree` and `cat-file`; `commit` refuses a revision that is not 4 to 64 hex digits. `VIA_VIEW` names those four for the test. No `fetch`, `pull`, `push`, `clone` or `remote` is ever run and no argument comes from the window; no credential is read or set (`GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0`, output up to 1 MiB, 3 s, from `gitview`).
- Errors: git's first error line, `time limit`, `size limit` (a list over 1 MiB is an error, never a cut answer). A repository with no commits gives an empty log; git not installed gives an error text, not a panic.
- Caches: the output of `git worktree list` per top for `LISTED_FOR` (5 s, at most `MAX_REPOS` entries); expanding the worktrees stops at `EXPAND_BUDGET` (3 s); `Folders` keeps the folders of the live sessions for `FOLDERS_FOR` (2 s; `Daemon.git_folders` in `lib.rs`). A list or a state can therefore be as old as those times.
- Trust: a live session's folder is the one its program reports with OSC 7 (else the process's own), taken as given; a program in a session can name any folder with OSC 7, and that folder's repository then answers to `Control` clients. Smudge and clean filters of a repository still run under `git status`.
- Logs: the existing `query GetGit: refused (WHY)` with the fixed words and `query GetGit: N ms`; never a folder, a repository, a branch or an answer.

### `crates/haetty-daemon/src/health.rs`

The daemon's own resource counts in everyday use (P1c): one `health` line in the event log every hour (the daemon's only timer besides the idle exit), the current and largest counts for `haetty status --json`, and one `health_warning` line when threads or descriptors keep growing while the sessions and clients stay the same. The counts are the soak's (`scripts/e2e/soak.sh`): threads, descriptors, anonymous memory.

- `EVERY`: one hour.
- `RISES_TO_WARN` (3): hourly lines in a row with more threads or descriptors (and neither fewer) at the same sessions and clients before the warning, i.e. three hours of growth. One warning per run of growth; it may come again after the run breaks.
- `sample`: on Linux the listing of `/proc/self/fd` has its own descriptor open while it is read, which is not counted.
- `Health::seen` takes a count now (hourly, after a session start, for `GetHealth`); the largest values follow it. `report` answers `GetHealth`. `hourly` returns the number of hourly rises in a row when the warning is due (once per run).

### `crates/haetty-daemon/src/ide.rs`

The editor server of one session (DESIGN.md §13.5, §13.9): a WebSocket listener on 127.0.0.1 for the session's whole life, its lock file, and the proposals waiting for the person's answer. The protocol is in `haetty_cc::ide`.

- `Server::start` binds a port, writes the lock file and starts accepting. Any failure means no server; the hook-based diff stays.
- `current` is the oldest proposal still waiting.
- `open` takes a proposal from Claude Code; it returns `false` when it cannot be shown (the file is not read: the terminal answers).
- `answer` is the person's answer; `false` when that proposal is gone.
- `close` drops proposals Claude Code closed; `true` when one went.

### `crates/haetty-daemon/src/lib.rs`

The haetty daemon (DESIGN.md §3.1, §3.6-3.8): owns the sessions, serves frames and events to clients over the local socket, enforces roles.

Stage RD2 (protocol 36): `any_session_input_held()` is a read-only look at every session's Claude state: `Some(Hold::Asking)` when `Sess::input_held()` (a permission question is open, or was answered and its turn has not ended), else `Some(Hold::Working)` when `info.busy` (a turn runs). How either is computed is unchanged. The desktop input gate reads it at every message, and the daemon reads it again after every client message and session event while a desk is armed (`desktop_hold_check`), so a question that opens releases the keys at once. `msg_name` names the five input messages.

Threads and ordering:
- One thread owns all state and handles every event in order (connections, client messages, session events). Each client has a reader thread and a writer thread, each session a thread forwarding its events. No lock is held across a socket write.
- The main loop waits for events only: it wakes for the next hourly `health` line and, while no session or client is left, for the idle exit (no polling tick; P1c).
- The `claude` state of a session is a Claude Code tab with the integration. A shell tab with the `claude` proxy folder first on its `PATH` (stage PH, H1) becomes a Claude Code tab when a Claude Code started in it reports, until its `SessionEnd`; when the proxied Claude Code ends, the tab is a shell tab again and its subscribers get `ended` once.

The role check and the input rules are in `roles.rs` (stage RC1, protected).

Held sessions (stage D1, protected area, approved: R2 approval 6, design/15 §15.2 (c)):
- `Daemon::create_held` (`CreateHeld { req, spec, by }`) makes a `Sess` with `SessionState::Held`, no `Session`, no settings file, no editor server and no program; the spec waits in `Sess::held`. The event log gets `session_created` and `session_held` with the sender's name (cut to 64 characters). At most 8 sessions wait (`MAX_HELD`); one more is `CreateFailed`.
- `Daemon::start_held` (`StartHeld`) is `Role::Control` with `Origin::Human` only (the `EndProcess` pattern); a program's start is `Denied`, a session that is not held is `Denied`. It runs the same `launch` as `create` (the integration's settings file and editor server are made now, not before), sets the state to `Running` and logs `held_started`; a program that cannot start logs `held_start_failed`, removes the session as `Close` does and answers `Denied`.
- Input to a held session is stopped in `Daemon::message`, before `Daemon::input` (`held_input`): `Key`, `Paste` and `Write` are `Denied`; `Mouse`, `Wheel`, `Focus`, `Scroll` and the colours are dropped; `Resize` is kept for the start. `Sess::session` is a `Slot` that dereferences to the session of a started one and has none while held; input to any session that has no program (held, or none for any other reason) is diverted in `Daemon::message` and `Daemon::input` is not reached for it, and `deliver` pastes nothing into one.

Other protected paths, in the code's wording:
- `Daemon::end_process` (protected area, TM-1): ends one process of a session, `Role::Control` with `Origin::Human` only. The daemon reads the process again: its start time must be the one asked for and it must belong to the session's tree or carry its marker; the daemon itself and the session's first program are never a target. The first request for a process sends the polite signal (`Term`), a second within five seconds the forced one (`Kill`).
- `Daemon::ide_answer` (protected area, approved: stage P3, "accept and reject only by the person's keys"): accepts or rejects an editor proposal only from `Origin::Human`, never while it came from a program; it counts as the person's input.
- `Daemon::proxy_env` (protected area, approved: stage PH, H1): a shell tab with the integration gets the `claude` proxy folder first on `PATH` and the session's settings file, the same hooks and status line a Claude Code tab gets. A zsh started without arguments also gets haetty's startup folder, whose prompt hook keeps the proxy folder first after the person's own startup files (protected area, approved: stage PI, I1).
- `Daemon::ide_server` (protected area, approved: stage P3, the IDE prototype): the editor server of a Claude Code tab or a shell tab with the proxy, when `ide-integration` is on. Its lock file goes to the Claude Code config folder the session will use. Any failure: no server, the hook-based diff as before.
- `proxy_folder` (protected area, approved 2026-11-19: P2): `<run dir>/bin` holding `claude`. On Unix it is a link to this executable, plus `haetty`, a link to this executable, so a tab's `haetty` is the build that runs it. On Windows it is `claude.cmd` calling `haetty-headless claude-proxy` and `haetty.cmd` calling this executable (stage PH, H1; PW: not made without `haetty-headless.exe`). Remade at each daemon start, since the executable may have moved. The Windows link helper makes `dst` the console program `src`, a hard link where the volume allows one, else a copy. A `dst` with the same bytes stays (a proxied claude of an earlier daemon may be running it, and a running file cannot be removed); a different one in use stays too, with a warning.
- `Daemon::deliver` (DESIGN.md §8.4, §8.6): delivers the session's next message only as program input, one paste and one Enter, only when its turn has ended and no permission question is open or answered within the turn. `set_receive` ("Stop messages to this tab") empties the queue and refuses further messages in one step; or turns receiving on again. `after_report`: a prompt that started a turn empties the person's typed mark and ends a delivery, then the next message goes if the session is ready.

Reports and logging:
- `claude_report`: a hook or status-line report for a session updates its Claude Code state and tells the subscribers when something shown changed. The payload is never logged; the event log gets the event name and the resulting attention only. A report for a session without the integration is ignored.
- `log_line`: the event-log line a hook report adds (stage PH, H2: the sidebar's Log section): agents starting and ending, a file edited (its name only), a permission question, a turn's end, a compaction. Derived fields only: never a prompt, a command or file contents. A session keeps its latest `RECENT` (64) lines for `GetSessionLog`. `GetRows` answers at most `MAX_ROWS` (2000) rows; a longer selection asks again. Kinds and field names from the GUI are cleaned: short (200 characters), printable.
- The daemon's panic hook writes a panic to the event log as its own line; the payload is a message from our code, not session text (`install_panic_log`).
- `Daemon::event` writes an event to the log and hands it to following observers (`ReadEvents`) when they may see it. Observe-only readers see a session's events only inside the ranges (`seq` from, to) during which the person allowed observing it (DESIGN.md §6.1): not what happened before it was allowed, after it was stopped, or in a daemon run before this one. The range starts at the "observe on" line itself. `Daemon::screen` answers an observable session's screen text and state; anything else is denied.
- Queries (`Daemon::query`, stage R3): read-only questions about this machine's files. An observe-only client gets answers only for observable sessions, and its lists only what those sessions own; the work runs on the query threads.
- `GetGit` (stage G5): `Daemon::query` fills `Job.folders` (the live sessions' folders from `session_folder`, cached 2 s in `git_folders`) for a `GetGit` of a `Control` client only; every other question carries none. This is the one change in `lib.rs`; the answer is `gitq::answer`.

Setup and files:
- `Config.run_dir`: private directory for per-session files (Claude Code settings). `idle_exit`: exit after this long without sessions and clients (`None`: never). `health_every`: how often the `health` line is written (`HEALTH_EVERY`, an hour; tests use less).
- `instance_run_dir`: the directory of a daemon's per-session files is the directory of its own socket, so a test or dev instance with its own socket keeps its files apart; the stable socket's directory is the shared runtime directory. Endpoints that are not socket paths (Windows pipes) keep `shared`. (K3a: the instance's files were once written into `$XDG_RUNTIME_DIR/haetty/` whatever its socket was.)
- `Sess.settings_file` is the `--settings` file given to Claude Code; removed with the session (with the proxy's merged copies `settings-<id>-p<pid>.json` beside it). `claude_args` gives Claude Code's arguments with haetty's `--settings` file first (`settings::ours_first`), merged with the user's own `--settings`; a tab started as a subcommand (`claude remote-control`, `claude mcp list`: `haetty_cc::proxy::subcommand`) gets none and starts as given, since Claude Code refuses or ignores `--settings` before its verb. Hooks of the session reach this instance's daemon through the instance variable `product::INSTANCE_ENV`.
- Files that only this user can read are written with Unix mode 0600; on Windows the directory is in the user's profile.
- `run` binds the endpoint and serves until idle; `AddrInUse` means another daemon already runs (the caller should exit quietly). `run_with` adds the tailnet listener's settings (stage TS): `settings` is asked every 30 s, so a change of the config file reaches the running daemon; `None` means no listener. At start, settings files of sessions a killed daemon left behind are removed (this is the only daemon now). `spawn` and `spawn_with` run these on a thread (tests, embedding). `occupied`: sessions, clients, or a tailnet listener that is set (on or observe) keep the daemon from exiting when idle.
- `Via` says how a connection came (design/14 §14.5, §14.14): a remote one gets its sessions' environment from the remote side, never from the client. A `Report` client is refused through a remote way.
- Other `Sess` fields: `launch_args` are the arguments the proxy's `claude` was started with, kept for resuming it (stage PK's fix; protocol version 21). `ide` is the editor server (`ide-integration`; DESIGN.md §13.9) and its lock file goes with it. `receive` says messages are delivered to this tab (stage PT). `typed` says the person typed at the idle prompt since its last prompt was sent, so a message would join their line. `delivering` says a message was pasted and its turn has not started yet. `signals` and `mark_turns` feed the correction candidates (stage PL).
- `process_folder`: the working folder of a session's program when the session names none (Linux: `/proc/PID/cwd`).
- `Daemon` fields: `proxy_dir` (`<run dir>/bin`, `None` when it could not be made), `zsh_dir` (`<run dir>/zsh` with haetty's `.zshenv`, DESIGN.md §13.8; `None` when it could not be made, and on Windows), `health` (the hourly line, `GetHealth`), `book` (messages between sessions, stage PT, DESIGN.md §8.6), `queries` (answers to `Query` off the main loop, stage R3), `tailnet` (the listener's manager, stage TS; it stops when the daemon does).
- `spec_path`: a tab's own `PATH` among the variables its spec carries: on Windows by the name in any case (cmd, PowerShell and Explorer hand their children `Path`), elsewhere by its exact bytes.

- `Ev::Desktop(desk, DeskEv)` carries a desktop thread's `Opened` and `Closed` to the main loop (`Daemon::desktop_event`: log line, join); `Ev::Gone` also stops that client's desktops; `msg_name` names the three messages.

### `crates/haetty-daemon/src/log_file.rs`

Append-only event log (DESIGN.md §3.8): one tab-separated line per event, `seq  unix_ms  kind  session  key=value...`. Only derived fields are ever written: never environment variables, prompts, tool input or credentials. A reader continues from a `seq` cursor (`EventLog::read_from`).

- `esc`: tabs, newlines and backslashes are escaped so a line stays one record.
- `parse_line`: one log line back into its fields; `None` if it is not an event line.
- `EventLog::seq` is the last sequence number written (or found in the file); reopening a log continues the sequence. `write` appends one event and returns it (for live readers).
- `events_after`: the events with a sequence number greater than the cursor, and the highest sequence number in the file (at least the cursor). `read_from`: the lines with a sequence number greater than the cursor.

### `crates/haetty-daemon/src/messages.rs`

The daemon's messages between sessions (stage PT, DESIGN.md §8.6): the queue, asks and their answers. Delivery itself is the daemon's (`Daemon::deliver`), by the rule in `haetty_cc::msg`. Texts stay in memory only.

- `KEEP_FINISHED` (200): finished messages kept for `GetMessages`; the oldest go first.
- `asker` is the client whose `haetty ask` waits: the ask is withdrawn when it goes (`asks_of_client`).
- `Book::add` records a message. A message to a session whose ask is open (`open_ask_of`) answers that ask instead of waiting for delivery (`Added::Answered`, carrying that ask's id).
- `next_for` is the next message waiting for the session's turn to end; `queue_of` and `waiting_for` list ids (`waiting_for` includes the open ask).
- `cancel` withdraws a message not delivered yet, or an open ask, and returns the message as it was.
- `list` gives messages to or from a session, or all.
- Messages between machines (stage R8, protocol 30; protected area, approved R8-1, R8-2): a `WireMessage` carries `depth` and a `RemoteMark` (`host`, `tab`, `out`, `note`). `out` is an outgoing entry (state `Queued` until its relay answers, then `Delivered` or `Cancelled` with the reason in `note`); `!out` is a message taken from that host. `relayed` ends an outgoing entry for the relay of its host only. `lose_host` withdraws what waits on a host whose last relay went, an open ask included. `queued_from` lists what one host has queued. A message from a host answers an open ask only when the ask went to that host. `HostPolicy` (`mode`, `bypass`) and `Policy` (a closure, given to `run_full`) say what the config allows for a host; none means `off`. `load_stops` and `save_stops` keep the stopped hosts in `<state>/message-stops`; `load_hours` and `save_hours` keep the accepted-message times of each declared name in `<state>/message-hours` (written at each accepted message, read at start, entries older than an hour dropped), so a restart does not reset the count.
- `Daemon::message` arms of R8: `Relay { host, on }` (Control) registers the client as the relay of a host (a name relayed by a live client is refused with `RELAY_TAKEN` and logged, so the first registrant cannot be displaced and the second never receives text; a client relays one name); `SendMessage` with a host from a client that relays it is a message from that host (`receive_remote`: pair mode, stop flag, session and its receive flag, bypass, 16 KiB, depth, 30 an hour, in that order, every refusal one line and nothing stored), from any other client an outgoing message (`send_out`: the pair must allow sending, a relay must exist or the answer is `HOST: not connected (no window holds its link)`, then `DaemonMsg::Outgoing` goes to the first relay); `RelayResult` from the relay of the message's host ends it; `SetReceive` names a session or a host (a host: empties its queued messages in every tab, refuses until lifted; refused from a client that came through a bridge or the tailnet, so a far window cannot lift its own stop). A `SendMessage` with a host and a depth other than 0 from a client that is not that host's relay is refused: the depth is the relay's to claim. A session made with `HAETTY_COORDINATOR` naming a session here starts at that session's depth, and an answer that arrives raises the asker to the answerer's depth.
- `Daemon::deliver` checks again, just before the paste, that a message from a host is still allowed (pair, stop flag, bypass) and withdraws it if not. A session's `depth` is set when the turn a message started begins and cleared only when the person typed before the next turn. `Sess::bypass` is the latest hook's `permission_mode`, else the arguments the session was started with.

### `crates/haetty-daemon/src/procs.rs`

The processes of one session (stage TM, design/16 §16.5): read only when a client asks, never in the background.
- Linux: the tree below the session's first program through `/proc/PID/stat`, and the processes of the user that carry the session's `HAETTY_SESSION_ID` in their environment and left the tree.
- Windows: the session's job object.
- A command line is read only for the client that may see it and goes into no log.
- An end request sends `Term` for the first request on a process and `Kill` for a second within `END_WINDOW`.

### `crates/haetty-daemon/src/queries.rs`

The answers to `ClientMsg::Query` (stage R3, design/14 §14.6): the files of this machine read for a client, on a few threads of their own so the main loop never waits for a disk, a transcript or `git`. The main loop checks the role and the session and hands over what it knows of the session (`Seen`: its folder, its Claude Code and the files it edited); the answer goes straight to the client's writer.

- For an observe-only client, `visible` lists the sessions it may see; task records and conversations are filtered by them.
- `Pool::ask` hands the job to a worker (started with the first one); a full queue is answered `busy` at once. `forget` ends following a closed session's transcript.
- `roots`: the repositories a session's git questions may read are its folder's and those of the files its Claude Code edited. `inside`: a path must be absolute, without `..`, and inside one of the roots.
- `GitScope::Base` (stage DF3): `gitview::base` for a folder inside the session's repository, like `Tree`; a folder elsewhere is refused.
- `GetGit { dir, op }` (stage G5): one arm before `(_, None) => refused(q, "no session")`, `gitq::answer` with the pool's `gitq::Cache`, this machine's state and config folders and the job; it needs no session. It runs on the pool's two workers like every query; a full queue is `busy`.

### `crates/haetty-daemon/src/roles.rs`

Role check and input rules (protected area; DESIGN.md §3.7; moved here from `lib.rs` unchanged by stage RC1, the person's item 18 of 2026-12-21; the file is listed in `tools/protected-paths`, so any change of it needs the approval phrase, RULES #176). The two functions are `pub(crate)` methods of `Daemon`, called from the main loop in `lib.rs`. `Daemon::message` decides before anything is done whether the message is allowed for the client's role; a refused one is answered `DaemonMsg::Denied` with the message name and role, and logged:
- `Hello` is never allowed here (it belongs to the handshake).
- `Hook`, `StatusLine` and `ClaudeArgs` are allowed from `Role::Report` clients only (the `haetty hook` / `haetty statusline` processes), and from no other role.
- `Sync` is allowed for every role.
- Any other message from a `Report` client is refused.
- `ReadEvents` and `GetScreen` are allowed for `Role::Observe` alone (DESIGN.md §6.1), and the daemon serves only sessions the person made observable.
- Read-only requests are allowed for Control, Observe and View: `ListSessions`, `GetHealth`, `GetClaude`, `GetSessionLog`, `GetRows` (a selection's rows; stage PX, approved), `GetPatches` (the inline diff's edits; stage PD, PQ's rule for read-only queries), `Query`, `GetMessages`, `Attach`, `Detach`, `NextFrame`. An observe-only client gets observable sessions only for the queries (`GetClaude`, `GetSessionLog`, `GetRows`, `GetPatches`, `GetMessages`, `GetScreen`); through a bridge or the tailnet (`Via::is_remote`) its `ListSessions` is reduced and its `Attach` of a session that is not observable is `Denied` ("not observable"), and turning observing off ends such a client's subscription to that session (`set_observable` in `lib.rs`; stage TV0). A local observer may attach any session (`haetty status --screen`).
- `Role::Task` (stage D1, protected area, approved: R2 approval 6) is allowed `CreateHeld` and `Sync`; every other message, `ListSessions` included, is refused. The spec of its `CreateHeld` gets the daemon's own environment, as a remote `Create` does. It is refused through a bridge or the tailnet.
- `Role::View` (stage TV2, protected area; design/20 §20.3.4) is allowed the read-only set above and `Sync`, for every session whether observable or not (`ListSessions` is the full row, `Attach` and the queries are not limited to observable sessions), and nothing else: no `Key`, `Paste`, `Write`, `Mouse`, `Wheel`, `Focus`, `Resize`, `Scroll`, `SetColorScheme`, `SetTheme`, `Create`, `CreateHeld`, `StartHeld`, `Close`, `SetObservable`, `EndProcess`, `IdeAnswer`, `ClearAttention`, `SendMessage` and its relatives, `GetEdit`, `ReadEvents`, `GetScreen`. So it can never answer a permission question. It does not count in a session's `attached`, gets no `Ide` proposal, and its `Query` answers carry no command lines (`commands` is Control's). `roles::allowed(&ClientMsg, Role)` is the table, a plain function; `roles_view.rs` walks every `ClientMsg` variant (the list is checked against the enum's source, so a new message fails the test until it is classified).
- `DesktopInput`, `DesktopKey`, `DesktopPointer`, `DesktopButton` and `DesktopWheel` (stage RD2, protocol 36, design/29 section 29.2; protected area, approved) have the same explicit arm as the three below, so no role but Control gets them and a default cannot give it, and one dispatch arm sends them to `Daemon::desktop_input`.
- `DesktopOpen`, `DesktopNext` and `DesktopClose` (stage RD1, protocol 35; protected area: its commit needs the approval phrase) have explicit arms: allowed for `Role::Control`, refused for every other role, before the generic arms. `Daemon::message` dispatches them to `desktop_open`, `desktop_next` and `desktop_close` in `desktop.rs`, before the catch-all `input` arm.
- Everything else, `SetTheme` and `SetObservable` included, is `Role::Control`'s alone. Observe and View may list and watch but not type.

`Daemon::input` handles the session input messages (`Key`, `Mouse`, `Wheel`, `Paste`, `Write` carry an `Origin`; `Focus`, `Resize`, `Scroll`, `SetColorScheme`, `SetTheme` do not):
- A key a person types or answers with (a press or a repeat of a key that is not a modifier on its own), a paste, a raw write, or a mouse button press is input that can answer a permission dialog (`answers`). Mouse motion, releases, the wheel (its own message, or buttons 4 to 7), focus and resize are not an answer. A button press counts because it can pick a dialog option (the GUI forwards it while the program tracks the mouse) (K1 follow-up, P1b).
- When `Origin::Human` input that `answers` reaches the session, the permission mark goes at once and the subscribers hear of it (K1); the daemon logs an `attention` event `person_input`. The person's typing also sets `typed` (when the Claude Code session is idle), so a queued message does not join the typed line.
- While a permission dialog is open, or was answered and its turn has not ended (`Sess::input_held`), input from a program (`Origin::Program`) is refused with `Denied`, through every input method; `Origin::Human` input passes. A tool's end is not the end of the turn: program input stays refused until the turn's end (`Stop`). Messages without an `Origin` (resize and the like) are not held.
- A message for an unknown session is answered `NoSession`.
- Key and paste input start the key to screen latency clock; `LATENCY_BUDGET` is 16 ms (DESIGN.md §2.3, §3.4) and a sample over the budget is logged at most every 10 s (`slow_input`); the summary is written when the session closes. The log never holds typed text. Only what a program can answer starts the clock (`starts_clock`: a paste, a key press or repeat that is not a modifier; never a key release, which the window forwards after every press). A clock older than `KEY_WINDOW` (2 s) is stale: a new key restarts it (`Latency::start`), and a screen change that finds it older gives no sample, no `slow_input` and no count in the summary (`Latency::screen_changed`).

### `crates/haetty-daemon/src/tailnet.rs`

The daemon on the tailnet (stage TS, design/14 §14.14): the settings, what makes this node ready to listen, and the rule for who is accepted. Off by default.

- Settings: `tailnet-listen` (on: Control, View and Observe; observe: Observe and View only), `tailnet-port` (default `DEFAULT_PORT` 47501, decision 33a) and `tailnet-allow` (node names, lower case; empty accepts nobody, decision 33c). `parse_allow` reads entries separated by commas or spaces. An entry is `NAME` or `NAME=STABLEID` (item 33 (b), approved 2026-12-24): the name is lower case without a final dot, the StableID keeps its case (it is compared exactly), and `=` never occurs in a node name, so `split_entry` reads it unambiguously. An entry with an empty name, an empty StableID or a second `=` is dropped, so a mistyped pin never becomes a bare name.
- The right of an entry (stage TV2, design/20 §20.3.4): `NAME`, `NAME=STABLEID` and `NAME/input`, `NAME=STABLEID/input` are `Right::Input` (the bare entries written before keep their meaning); `NAME/view` and `NAME=STABLEID/view` are `Right::View`. The suffix after the last `/` is read first (`view` or `input`, any case); node names and StableIDs contain no `/`, so it is unambiguous, and any other suffix, a second one or an empty name drops the entry. `split_entry` returns the name and pin without the suffix, `entry_right` the right, `entry_text` writes an entry back, and `parse_allow` writes `/view` in lower case and leaves `/input` out. `admit` returns `Admitted { node, right }`; when two entries match one node the lesser right (`View < Input`) wins. `role_refusal(right, observe_only, role)` is the Hello rule: a View role is always taken (the listener already refused every node it must refuse); a `view` entry refuses any other role with `view only`; with `tailnet-listen = observe` Control (and the roles refused before) get the text `this daemon carries Observe and View only on the tailnet (tailnet-listen = observe)`. The window asks again as View after either text (`tsway::retry_as_view`). A View `Hello` through the local socket or a bridge is refused (`View is accepted only through the tailnet`): the right belongs to a device's entry, and a local client is the same OS user who could ask for Control anyway.
- `test_var`: an environment variable of the tests, read only when `HAETTY_TEST_TMP` is set. `HAETTY_TEST_TAILNET_ADDRS` (space or comma separated) puts addresses in place of the status's; `ranges_apply` is then false, so a peer need not lie in the tailnet's ranges.
- `bind_list`: the addresses a listener may bind are this node's own that lie in the tailnet's two ranges. Never `0.0.0.0`, `::`, loopback or an address of another interface.
- `readiness_of`: listening needs `tailnet-allow` not empty, `BackendState = Running`, `TUN = true` and an untagged node with an address in the tailnet's ranges. `Readiness::NotReady` carries one line, without any address or name of a peer. `readiness` is `readiness_of` with tailscaled's LocalAPI and the test override. `status_line` is `haetty status`'s line for the listener.

### `crates/haetty-daemon/src/tailnet/admit.rs`

Who a tailnet connection may be (design/14 §14.14.4, "Who is accepted", steps 1 to 6): a pure function of what tailscaled said and the settings. Step 7, the `Hello` and its version, is the listener's.

- `Reason::text` is what the `Refused` message and the log line say. A refusal carries the reason and the peer's node name when whois gave one.
- `Policy`: `bound` is the addresses the listener is bound to; `ranges` says whether the peer must lie in the tailnet's ranges (off only under the test override).
- `in_tailnet`: `100.64.0.0/10` or `fd7a:115c:a1e0::/48`.
- `admit` returns the node name (without the tailnet suffix) of the peer that connected to the local address, or why not. `whois` is asked only when step 1 holds. Step 6 (protected area, approved 2026-12-24, item 33 (b)): a bare `NAME` entry matches the short or full node name as before; a pinned `NAME=STABLEID` entry admits only a peer whose name matches and whose whois `Node.StableID` equals the pin exactly (a whois without a StableID never matches a pin). The refusal is `not allowed` either way, so a removed device's name taken by a new device is refused.

### `crates/haetty-daemon/src/tailnet/listener.rs`

The tailnet listener (design/14 §14.14.4, TS-3): bound only to this node's tailnet addresses, only while `super::readiness` says it may, moved when tailscaled's addresses change, at most `WAITING` connections in admission at once, a `Hello` within `HELLO_WITHIN`, and refusal lines with a node name and a reason only.

- `REREAD` (30 s): how often tailscaled's status and the settings are read again. `WAITING` (4): connections that may wait in admission and for their `Hello` at once. `HELLO_WITHIN` (5 s): the time a connection has for its `Hello` after admission.
- `Provider`: what the daemon asks for the listener's settings. `Handle`: the manager ends when it is dropped; `wanted` is true when the settings ask for a listener (on or observe), and the daemon then does not exit when idle.
- `Door` is a connection the listener admitted, as `client_reader` sees it until the `Hello` is read; `settled` marks the `Hello` read (or failed): no more time limit, and the place in admission is free.
- `start` starts the manager thread: it reads the settings and tailscaled's status now and every 30 s, and listens or not. The interval is `REREAD`; with `HAETTY_TEST_TMP` set, `HAETTY_TEST_TAILNET_REREAD_MS` (milliseconds) replaces it, which only the tests use.
- Deny closes live connections (TV2): each admitted connection is kept in `Shared::live` from its `Hello` until its reader ends, as an `Identity` (the node's `Whois` with name and StableID, the local and peer addresses, the role, whether the daemon observes only) and the sender of its writer thread. After every re-read `reap` judges them against the new list with `admit` itself, fed the stored `Whois`, and `role_refusal` with the entry's new right. `must_go` returns the clients to close with the text they get: `not allowed` when the node is no longer admitted (an empty list admits nobody), `view only` when the entry's right dropped to view and the role is Control or Observe; a View client stays while the entry is still listed. The text goes through the client's own writer, which closes the socket after a `Refused`, so the frames cannot interleave. Local-socket and bridge clients have no `Door` and are never touched. Only connections of a listener that is on or observe are judged; a reload that finds tailscaled not ready (and a non-empty list) leaves them as they are. A connection admitted during a re-read is judged at the next one.

### `crates/haetty-daemon/src/tailnet/localapi.rs`

A client of tailscaled's LocalAPI (design/14 §14.14.2): `GET` over its Unix socket, `status` and `whois`. Nothing of the answer is kept but the fields the admission rule reads.

- `ApiError`: `Unreachable` (no tailscaled socket could be connected to), `Http` (the answer was not 200), `Bad` (the answer was not what the API gives), `Unsupported` (a platform without the LocalAPI client).
- `Status` is this node as `status` tells it; `Whois` a peer as `whois` tells it. `Whois.name` is `Node.Name` in lower case without its final dot; `Whois.stable_id` is `Node.StableID` as given (empty when whois has none); `short_name` is the name without the tailnet's suffix.
- `parse_response` splits an HTTP/1.1 response into its status code and body (`Content-Length`, chunks or the rest up to the end).
- `socket_paths`: the test's own when `HAETTY_TEST_TMP` is set and `HAETTY_TEST_LOCALAPI` names one.
- `get`: `GET path` (with its query), returning the body of a 200 answer. A request may take a bounded time in all. The named pipe is Windows-only work (design/14 §14.14.6), not done on non-Unix.
- `status` is this node's status, without the peers; `whois` tells who an `IP:PORT` is.

### `crates/haetty-daemon/tests/daemon.rs`

Daemon integration: a real daemon on a temporary socket (a named pipe on Windows), real sessions: `sh -c` scripts on Unix, the same as Windows PowerShell scripts on Windows. The fake `claude` is a sh script or a copy of powershell.exe named claude.exe (`haetty_testkit::fake`).

- Reattach: after the client dies the program keeps printing, and frames keep coming after the reattach. Idle exit with no sessions and no clients.
- Roles: Observe may list and watch but not type (the session gets nothing); Control input works; Report clients cannot send input and Control or Observe cannot send hooks (DESIGN.md §3.7).
- Claude Code integration: a fake `claude` gets haetty's `--settings` file; hook and status-line reports from a Report client update the session's Claude Code state, which the GUI client receives; a pending permission question blocks Program input (through every input method of the client library) but not Human input; the person's answer clears the mark at once while the hold stays until the turn's end (`Stop`; a tool's end is not enough); a report for a session without the integration is ignored; the settings file goes with the session. `integrated` builds such a session: on Unix a shell tab (the proxy folder makes it one); on Windows a fake claude.exe, as a daemon there makes no proxy folder without `haetty-headless.exe` beside its executable (here the test executable).
- Settings files are the user's alone (`assert_private`): mode 0600, or on Windows one access entry (full control, not inherited).
- Friction log (DESIGN.md §3.8): a key whose screen change comes after the 16 ms budget (and within `KEY_WINDOW`, 2 s) gives `slow_input`; closing a session writes its latency summary; a GUI friction report becomes a `gui_*` line; a Report client cannot send one; no typed text in the log.
- The native installer keeps Claude Code as `.../claude/versions/X.Y.Z` (on Windows too: a program whose name has no `.exe`). A tab started with that path is a Claude Code tab: the program starts and gets haetty's `--settings`. A tab started as `claude remote-control --name N` or `claude rc` gets its arguments unchanged, while `claude --remote-control N` (the flag, a conversation) gets haetty's `--settings` first (`a_claude_tab_started_as_remote_control_gets_no_settings`).
- `SetTheme`: running sessions take the new colours; a client that attaches afterwards (a restarted GUI reattaching) gets them; Observe and Report clients are refused and change nothing.
- Unix only: the run directory follows the folder of a socket; a Windows pipe has no folder.
- A program's own exit code is what the session's client and the session list get, 255 among them: an SSH tab reads that one as its lost connection (haetty-gui's `hosts::LOST`).
- P-R1: a program's OSC 7501 record reaches an attached client as its state (the tab mark's input) only when the session was created with `program_status`; its `msg` never travels.
- Stage PW: a session names the PTY backend it runs on (protocol 24). Windows: a daemon that cannot write the ConPTY it ships (a file is where its folder would be) runs its sessions in Windows' own console host; the session says so (the tab's dim mark, `haetty status`) and its program runs.
- P1c: `GetHealth` for observe and control clients (not report); the `health` line at its interval (shortened here), with no session text in it; the idle exit without the old polling tick: not before its time after the last client leaves.
- Unix only: the arguments count only for a shell tab with the proxy folder, which a daemon on Windows makes only with `haetty-headless.exe` beside its executable (here the test executable). Windows runs the same test against a real `haetty daemon` with that file beside it: `tests/proxy.rs` of haetty-gui.

### `crates/haetty-daemon/tests/desktop.rs`

Remote desktop on a real daemon (stage RD1). `an_observe_client_is_denied_all_three_desktop_messages_on_a_real_daemon` runs anywhere on Linux. `stamps_drawn_on_an_xvfb_reach_the_client_canvas_within_a_tenth_of_a_second` is `#[ignore]` and needs a private Xvfb (it connects the daemon's X11 source to `DISPLAY`):

```text
scripts/e2e/xvfb.sh tools/heavy.sh --label rd1-integ -- cargo test -p haetty-daemon --test desktop -- --ignored --nocapture
```

- A painter draws 200 stamps at about 30 per second on the Xvfb root: 64 squares of 16 px at (64, 64), black or white, encoding a counter (32 bits) and the draw time in microseconds (low 32 bits). Squares survive the lossy tiles because the reader looks at each square's centre only.
- A Control `Client` opens `Source::X11`; on each wake it takes the picture, reads the stamp from the client's canvas, records draw-to-decoded and capture-to-decoded (`now - stamp_ms`) times and sends `drawn`. Pictures may coalesce: the test asks for increasing counters and for the last one, at least 20 seen, and p95 draw-to-decoded under 100 ms.
- It prints stamps seen, daemon frames and bytes per frame (from the `desktop_closed` event), and p50, p95 and max of both times. An Observe client on the same daemon gets `Denied` for `DesktopOpen`.
- It writes only under the run folder and draws only on the private Xvfb (it returns at once with a message unless `HAETTY_XVFB`, exported by `scripts/e2e/xvfb.sh`, equals `DISPLAY`).

### `crates/haetty-daemon/tests/gitq.rs`

`GetGit` (stage G5) against a real daemon with its own state and config folders: a repository listed in the config, one in a task record, one a live session's folder, a linked worktree, and an unlisted one, asked through a `Control` client and an `Observe` one.

- `the_path_rule_answers_a_listed_repository_and_refuses_everything_else_the_same_way`: the table of folders that answer (top, trailing separator, subfolder, worktree, task repository, session folder, a link to a listed repository) and that are refused with one answer (unlisted, same-prefix sibling, `..`, relative, empty, missing, no repository, too long, a NUL byte, a link out).
- `a_refusal_names_no_folder_and_no_repository`; `an_observer_gets_no_git_answer_for_a_listed_repository_or_for_the_list` (the role is checked before the folder); `the_repository_list_is_the_config_the_task_records_the_live_sessions_and_the_worktrees`.
- `every_read_equals_the_same_git_run_by_hand` (the arguments of `gitargs` run by the test); `the_diffs_give_files_and_a_bad_revision_is_an_error_not_a_git_argument` (`--output=x`, `HEAD`, `-p`, an 80-character id as a revision or a parent).
- `an_answer_echoes_the_question_and_leaves_the_repository_untouched`: after every op no `FETCH_HEAD`, the same refs and `HEAD`, the working files still there.
- The unit tests in `gitq.rs` cover the config lists, the six subcommands and the fsmonitor guard (`four_read_subcommands_are_gated_the_two_views_run_three_more_and_every_git_is_guarded_against_fsmonitor`, `status_changes_and_tree_never_run_the_repositorys_fsmonitor_program`), the path rule, the lists, the 1 MiB limit, the snapshot of `.git` before and after (`no_operation_writes_to_the_repository_or_fetches`), missing git, the caches and the budget, the session-folder time and a non-UTF-8 path.

### `crates/haetty-daemon/tests/ipcfuzz.rs`

IPC fuzzing (stage S4): raw connections send bad length prefixes, broken postcard, unknown messages, wrong magic or version, truncated and mutated frames. The daemon must survive and drop only that connection: a session keeps producing output to an attached client, and new clients connect and list sessions. Deterministic (fixed seed).

- The session's program takes typed control characters as plain input and never reads it (`stty -isig raw`; Windows PowerShell with `TreatControlCAsInput`). The raw connections are the Unix socket's, on Windows the named pipe's (a second thread reads, as a pipe read has no timeout).
- Cases: huge, over-the-cap (32 MiB), zero and short length prefixes; wrong magic, old and future versions (refused with a reason); random bodies as the first frame and after a valid `Hello`; unknown message kinds and truncated frames; valid messages for the live session with mutated payloads (the variant byte is kept, so no `Create` or `Close` is ever made up); extreme sizes through a proper client (refused or clamped, never a panic); a valid client still works end to end.

### `crates/haetty-daemon/tests/queries.rs`

The read-only queries of stage R3 (design/14 §14.6) against a real daemon: each answers from the daemon's own machine (its state folder, Claude Code folder, the session's repository), an observe-only client only for observable sessions, a Report client never, and a git path outside the session's repositories is refused. One test function: it sets `CLAUDE_CONFIG_DIR` for the daemon thread of this process. The fake program named claude stays 60 s (a session with `claude_integration` runs one: RULES #141).

### `crates/haetty-daemon/tests/query_paths.rs`

The git queries of stage R3 for sessions whose folder is spelled in the ways a Windows machine spells it (stage PW5, item 15): backslashes or forward slashes, a lower-case drive letter, a trailing separator, a subfolder of the repository, a folder with a space and Hangul in its name, a linked worktree. Each is answered, and a file named the other way (the GUI's spelling) is not refused as outside the repository. One test function: it sets git's and Claude Code's variables for the daemon thread of this process.
