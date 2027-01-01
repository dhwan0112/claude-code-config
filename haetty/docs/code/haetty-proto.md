## haetty-proto

Everything the `haetty` processes share about talking to the daemon (DESIGN.md §3.5–§3.9): the product name, where sockets and state live, the wire types and framing, the local transport and a client that mirrors `haetty_core::SessionHandle`.

### `crates/haetty-proto/src/bridge.rs`

`haetty bridge [--observe]` (design/14 §14.4–§14.5), run on the remote machine by `ssh HOST haetty bridge`.

- Answers the client's `Hello` on its standard input and output, connects to that machine's daemon (starting it as the GUI does) with `via: Bridge` and its own environment, then copies frames both ways until either side ends.
- A `Hello` of another version is answered with this side's versions.
- The `Report` role is never carried; with `--observe` only `Observe` is.
- `environment()`: the bridge's own environment (the remote login's) is what sessions it creates get. The terminal's own variables of every haetty tab (a login's `TERM`, `TMUX`, a Claude Code parent's markers) never pass.
- `serve` starts the daemon only when none runs and `start` is set.
- Ending: `Refused` (the `Hello` was refused by the bridge or the daemon; the reason went to the client) or `Closed { up, down }` (bytes copied client to daemon and back).

### `crates/haetty-proto/src/client.rs`

A daemon client. `RemoteSession` has the shape of `haetty_core::Session` (the same methods plus a `Receiver<SessionEvent>`), so a frontend does not care whether the session runs in-process or in the daemon (DESIGN.md §3.1, §3.6).

- Frames arrive on a reader thread and are applied to a mirror of the screen; the first frame after the last `snapshot()` becomes a `Wakeup`. `snapshot()` returns the mirror and asks the daemon for the next frame (`NextFrame`), which is the backpressure.
- `Client::connect` returns `NotRunning` when nobody listens; `connect_with` takes a dial timeout (hooks use a short one); `connect_or_spawn` starts a detached daemon (`<exe> daemon`) when none runs; `over` says hello over a connection made elsewhere; `connect_command` speaks through a command's standard input and output (`ssh … HOST haetty bridge`, design/14 §14.4) and ends the child by its PID when the client goes.
- `is_lost` is set before the sessions' `Exited` events are sent. `heard` is when the daemon last sent anything.
- `ping` asks for the session list without waiting: its answer only shows the link is alive (design/14 §14.8, decision 4). Answers nobody waited for are dropped first.
- `query` (stage R3) sends without waiting; the answer comes to the callback set with `on_answer`, which runs on the reader thread. Before `on_answer` is set, answers wait among the replies. `ask` waits for the answer (tests and the command line).
- `end_process` (stage TM): returns the signal the daemon sent, or why it sent none; a role or origin the daemon refuses is `PermissionDenied`.
- `reporter` gives a `Reporter` that can send friction reports from anywhere (a panic hook) and never blocks on a busy connection.
- `set_observable` is Control only (DESIGN.md §6.1).
- Protocol versions of requests: `health` 12; `claude_state` and `session_log` (stage PH) 14; `rows` 19 (up to `count` rows' text from session row `from` on, scrollback included); `patches` 20; messages (stage PT) 22.
- `send_message` returns the message id or why the daemon did not take it; `cancel_message` withdraws a message not delivered yet; `set_receive(false)` is "Stop messages to this tab".
- `attach` subscribes to a session (a full frame follows, then changes); `detach` stops it. `disconnect` drops the connection at once, as if the process had died. Dropping the `Client` closes the connection.
- `RemoteSession::unreachable` is a session that cannot be reached now (a remote tab before its connection): no frame or event comes, and input goes nowhere, never kept for later.
- Every input method of `RemoteSession` takes its `Origin` (DESIGN.md §3.7): `Human` only for what a person typed or clicked (OS input events), `Program` for input haetty or a script made up (palette actions, restored tabs, automation). There is no default.
- `set_colors` is for Control clients only. `ide_answer` is taken by the daemon only from a person (`Origin::Human`). A change of `claude()` or `ide()` comes as a `Wakeup`, like a frame.
- A proxied Claude Code that ended (`info.ended`) makes the tab a shell tab again (stage PH, H1).
- `spawn_daemon` starts `<this exe> daemon` detached (DESIGN.md §3.1).
  - Linux: a new session with stdio on `/dev/null`.
  - Windows: no console, out of the caller's job object when the job allows it, and without the caller's own standard handles. Windows hands a new process every inheritable handle of its parent, so a daemon would otherwise hold the pipe a caller reads this process's output from, and the caller would wait for it to end. The inherit flag is taken off this process's own three standard handles; a child given `Stdio::inherit()` still gets them.
  - If the caller's job forbids breakaway, the daemon is started inside the job and ends with it (a warning is logged).
  - The test `a_daemon_leaves_a_job_that_allows_it_and_outlives_that_job` starts a stand-in both ways and closes the job: it lives on where leaving is allowed (the limits Win32-OpenSSH gives a login's job) and ends where it is refused.
  - A thread reaps the daemon when it ends.
- `Spawned::start_with` and the Windows start of the daemon start their program through `haetty_core::SpawnSerial::spawn_serial` (the PTY layer's start lock): a program started at the same instant as a remote tab's `ssh.exe` does not inherit that ssh's pipe ends.
- `Spawned` is a started bridge command and the tail (last 4096 bytes) of its standard error. `Spawned::over` takes a command somebody else started (Windows: the PTY layer, on a console of its own, where ssh asks its questions). `Spawned::why` gives a failed `Hello` in the remote's words: its refusal, or, when the command ended before answering, its last standard-error line (ssh's own message).
- `version_refusal` is what the bridge answers a `Hello` of another protocol version with (design/14 §14.8).
- Programs (protocol 37): the attached session's mirror keeps the last `ProgramMark` (`DaemonMsg::Program` sets it and wakes the client); `RemoteHandle::program_mark()` reads it, `DaemonMsg::ProgramActivity` (appended last, no version change; sent to Control clients only, `commands` and `files` in `Secret`) fills `RemoteHandle::program_activity()` (a `ProgramActivity`: model, mode, commands and files, `Debug` shows counts only; a cleared mark or an empty message drops it) and `seed_program_mark(mark)` sets it from a `SessionInfo` when a window reattaches (the daemon sends no `Program` on `Attach`; the list carries it).

### `crates/haetty-proto/src/deskclient.rs`

RD2 (design/29) adds two methods to `Desktop`: `send_input(msg)` sends one of the five desktop input messages on the desk's link and says whether it was sent (any other message is refused, so the handle is no general sender); `take_input_state()` returns the daemon's latest `InputState` for the desk once. The window's `deskinput.rs` is the only builder of the messages. `Client`'s reader hands `DesktopInputState` to the desk.

The window's side of a remote desktop (stage RD1, design/28; protocol 39). `Client::open_desktop(source, wake)` is non-blocking: it sends `DesktopOpen` and returns a `Desktop` in state `Opening` at once, so a UI thread never waits for the portal's dialog (the daemon may wait up to 120 s for the person). `wake` (`Arc<dyn Fn() + Send + Sync>`) is called from the client's reader thread on every state change and every completed picture; it must only wake the UI.

- `Desktop::state()` is `DesktopState::Opening`, `Open` or `Closed(reason)`; a refusal, the daemon's `DesktopClosed`, a decode error and a lost connection all end as `Closed` with a reason. `id()` is `None` until the daemon opened it; `size()` is the canvas size.
- Decoding happens on the reader thread: every `DesktopUpdate` is applied with `Canvas::apply`. A failure closes the desktop with the reason and sends `DesktopClose`. An `Update` with `more` set is one part of a picture; the picture is complete at the part without it.
- `take()` returns `Some(Taken)` once per completed picture (`seq`, `stamp_ms` of the capture, size, `full` when the whole canvas changed, the `dirty` rectangles accumulated since the last take, the latest `cursor`), else `None`. `with_canvas(|canvas| ..)` runs a closure on the canvas under its lock; the canvas does not change between `take` and `drawn` because the daemon sends nothing without a credit.
- `drawn(seq)` sends `DesktopNext`, the credit for the next picture. The window calls it after it drew the taken picture.
- Dropping a `Desktop` sends `DesktopClose` with its id. Dropped while still opening, it leaves the opening list and sends `DesktopClose { desk: "req-{req}" }`, which the daemon takes as a cancel of that request (its open and consent wait end at once and nothing is sent back).
- `DesktopOpened::Ready` with a zero size or more than `MAX_CANVAS_PIXELS` pixels closes the desktop with a reason and sends `DesktopClose`; the canvas is built with `Canvas::try_new`, never `Canvas::new`, from a size the daemon announced.
- A `View` client returns `Err("view only")` and sends nothing; a client of any other role than Control gets an error text too. Desktop messages never reach `next_reply`.
- Dirty rectangles past 512 collapse into `full`.

### `crates/haetty-proto/src/observer.rs`

The observe-only client (DESIGN.md §3.7, §6.1): what `haetty events`, `haetty screen` and later remote adapters (§6) are built on.

- The boundary is in the type, not only in the role: `ObserverClient` says `Hello` with `Role::Observe` and can then send only the `Request` variants: the event log, one observable session's screen, the session list, an observable session's processes and its Claude Code state (stage P5, for `haetty mcp`).
- It has no method that takes a `ClientMsg`, no session handle and no input, create, close or settings path; nothing a caller passes can become another message. The daemon checks the role as well, so even a hand-made Observe connection cannot type (§3.7).
- `connect` never starts a daemon. `over` is for a connection made elsewhere (a bridge: `haetty remote check`).
- `events` returns the events after `cursor` that observe-only readers may see and the cursor to continue from. `follow` then calls `each` for every later event until it returns false or the daemon goes (`Ok`: the daemon ended).
- `screen`, `processes` and `claude` give `PermissionDenied` when observing the session is off. `processes` returns the first program's id and rows without command lines (stage TM).
- `sessions`: a session whose observing is off keeps only its `id` and `observable: false` (DESIGN.md §6.1); `observable_sessions` lists only those that allow observing, whole.
- A test checks that the source names no message beyond its five requests and `Hello`.
- `taskclient.rs` is the counterpart that can create a held session (stage D1).

### `crates/haetty-proto/src/paths.rs`

Where the daemon listens and where state and configuration live (DESIGN.md §3.5, §3.8).

- `Endpoint`: a Unix socket path or a Windows pipe name; `default_for_user`.
- Linux runtime directory: `$XDG_RUNTIME_DIR/<app>`, else `/tmp/<app>-<uid>`; created 0700 and checked (a real directory, owned by the current user, no group or other permissions).
- `private_dir`: a directory only this user can read, for per-session files (the settings file of a Claude Code tab). Linux: the runtime directory; Windows: `<state dir>\run`.
- `state_dir`: Linux `$XDG_STATE_HOME/<app>` (`~/.local/state/<app>`), Windows `%LOCALAPPDATA%\<app>`. `HAETTY_STATE_DIR` overrides (tests).
- `config_dir`: Linux `$XDG_CONFIG_HOME/<app>` (`~/.config/<app>`), Windows `%APPDATA%\<app>`. `HAETTY_CONFIG_DIR` overrides (tests).
- `legacy_state_dir`, `legacy_config_dir` and `legacy_endpoint` name the former name's (`ccterm`) places for migration; each is `None` when the matching location is overridden. `legacy_endpoint` is never created here.
- Folder comparison: `windows_folder_key` is ASCII lower case, `\` for every `/`, no trailing separator, and every byte keeps its place. `same_folder_spelling` is the same text; on Windows also another case, `/` for `\`, or a trailing separator. Nothing is asked of the file system (an 8.3 short name, a link and a `\\?\` prefix are other spellings). `below_folder` returns the part of `path` below `root`, matched as `same_folder_spelling` matches.
- `osc7_folder`: the folder of an OSC 7 report (`file://host/path`, bytes escaped as `%XX`) from a session of this machine, or the text as it is when it is a plain path. On Windows a drive keeps no `/` before its letter (`file://host/C:/x` is `C:/x`; elsewhere `/C:/x` is a folder of its own), and MSYS's spelling of a drive (Git Bash's `$PWD`) is that drive: `/c/x` is `C:/x`, `/c` is `C:/`. MSYS's own folders (`/home`, `/tmp`), Cygwin's `/cygdrive/c` and WSL's `/mnt/c` stay as written. An escape that does not decode to UTF-8 leaves the path as written.
- `osc7_remote_folder`: the same for a session of another machine (a remote tab), whose platform is not known here: no MSYS drive spelling, so a Linux folder `/w/proj` stays `/w/proj`; a Windows host's `file://host/C:/x` is still `C:/x` on Windows.

### `crates/haetty-proto/src/product.rs`

The product name in one place (DESIGN.md §3.9): **haetty**, formerly the working name `ccterm`.

- A rename also touches the `[[bin]]` names in the Cargo manifests (Cargo needs literals) and the two strings that programs in a session see (`TERM_PROGRAM`, XTVERSION in `haetty-core`, which sits below this crate).
- Instance (DESIGN.md §3.9): `HAETTY_INSTANCE=dev` gives a separate socket/pipe, runtime, state and config directories, app id and window title prefix, so a development build runs beside the stable one without touching its daemon, sessions, tab sets or settings. Unset or empty is the stable instance. `instance()` is lower-cased, ASCII letters, digits and `-` only, at most 16 characters.
- Environment variables are `HAETTY_*` (`ENV_PREFIX`). The old `CCTERM_*` names are no longer read; the file migration of the former name stays (`legacy_dir`).
- `EXE` is used when the running executable's own path is unknown. `APP_ID` is the Wayland `app_id`, X11 `WM_CLASS`, `.desktop` file name and hicolor icon name; `app_id()` adds a further reverse-DNS component per instance (`...haetty.dev`). `DIR` is the directory name under the runtime, state and config directories and the prefix of the Windows pipe name (`dir()`: `haetty`, `haetty-dev`). `display_name()`: `haetty`, `haetty (dev)`. `title_prefix()`: "", "[dev] ".
- `SESSION_ENV` is set in every session's child so `haetty hook` and `haetty statusline` know which tab they belong to. `INSTANCE_ENV` is set by the daemon in every session's child so hooks reach the daemon of their own instance.
- `env_os` reads `HAETTY_<name>` (an empty value counts as set); `env` treats non-UTF-8 values as unset.
- `exe_path` is for spawning the daemon and writing hook commands; it falls back to the bare name (found on PATH), and when the file was replaced while this process runs it gives the path of the file there now. `live_path` strips Linux's ` (deleted)` suffix when a file is there again. `exe_gone` is true for an absolute path with no file: hooks written with it could not run.

### `crates/haetty-proto/src/query.rs`

The read-only queries of a daemon about the files of its own machine (stage R3, design/14 §14.6): task records, the conversation index, the toolset, git, lessons and token totals of a session.

- A window asks the daemon of each tab's machine, so a tab of another machine shows that machine's files; a local tab asks the local daemon the same way.
- Asked with `ClientMsg::Query`, answered with `DaemonMsg::Answer` (protocol 27). The work is done off the daemon's main loop and every answer is capped in size.
- `Refused` is returned for: the role, an unknown or hidden session, a path outside the session's repository, or busy.
- `ListConversations { since }`: Unix ms, 0 is all; read from the index the daemon keeps of its `~/.claude/projects`. The index travels in the text form of the state folder's `conversations.idx` (`haetty_cc::convo::Index`), which has its own version line.
- `GetLessons { known }`: `known` is the stamp of the last answer (0: none); an unchanged pair of files is answered without them (`unchanged`). `stamp` changes when either file changes.
- `ListProcesses` (stage TM, protocol 29): the session's tree plus the processes that left it carrying its marker (`left`). Only Control gets command lines (`command`, never logged). `top` is the id of the session's first program (never a target), 0 when it is gone. `start` is the start time (Linux: ticks since boot; Windows: the creation time) and with `pid` names the process for `EndProcess`.
- Git: `Head { file }` must be inside the session's repository or one Claude Code edited; `Tree { dir }` uses the session's folder when `dir` is `None`. `GitSummary::files` holds (full path, added, removed); a file's `path` is relative to the top-level folder, `/`-separated; `before`/`after` are `None` when not read and `why` says why. `changed` counts all changed files (`files` may hold fewer), `notes` says what a limit cut short.
- `Toolset` (stage P5): `servers` nearest scope first (local, project, user), a name in two scopes listed twice; `hooks` in the order first seen; `unreadable` files exist but could not be read or parsed; `root` is the git top folder, else the folder itself.
- A `Task` (DESIGN.md §8.1) is one file `tasks/<id>.task` per task in the state folder, `key=value` lines with `\`, newline and tab escaped. Blank `scope` means the whole repository; blank `model`/`effort` mean Claude Code's default. `briefing` is a copy of what the first prompt carries, beside the task record, not in the repository. `session` is set when the task has no worktree of its own (`haetty handoff` to a new tab or window). `load_tasks` returns every task of the directory by number. `is_folder` ignores a trailing separator and, on Windows, spelling differences (`same_folder_spelling`).
- Transcript and file text in answers is never logged.
- `GitScope::Base { dir, base }` (stage DF3, protocol 32): the files changed since the common commit of `base` and `HEAD`, committed or not, plus untracked files; read-only, a new scope of `GetGitDiff` (the role table is unchanged).
- `Query::GetGit { dir, op: GitOp }` and `Answer::Git { dir, op, result }` (stage G5, protocol 34; design/19 §19.6): a question by folder, not by session (`Query::session()` is `None`; `name()` is `"GetGit"`). `GitOp` is `Repos` (`dir` ignored; the window sends an empty string), `Status`, `Log`, `Changes`, `Branches`, `Worktrees`, `Tree` (the working tree's diff) and `Commit { rev, parent }`. The daemon never receives a git argument from the window: `Text` is raw output of a fixed argument list that the window's own parsers read, `Files` is `Collected` as `haetty_cc::gitview::tree` and `commit` make it, `Repos` is a list of `RepoRef { top, worktree_of }`. `result` is `Err` with git's first error line or `time limit` / `size limit`; the answer echoes `dir` and `op`. `Answer::Refused` is the policy refusal with fixed words (`not a listed repository`, `needs the control role`, `busy`), naming no folder. Both variants are appended at the end of their enums, so every earlier postcard index is unchanged; the tests pin the first byte of every older variant, the next index of `GetGit` and `Answer::Git`, and a protocol 32 `Refused` still decodes.

### `crates/haetty-proto/src/taskclient.rs`

The connection of a tool that makes tasks (stage D1, `haetty mcp --tasks`): `TaskClient` says `Hello` with `Role::Task` and can then send only `CreateHeld`.

- `create_held(spec, by)` makes a session that runs nothing until a Control connection starts it, and answers its id; a refusal (the daemon holds at most 8 waiting sessions) is an error.
- Like `ObserverClient` it has no method that takes a `ClientMsg`, no input and no start; the daemon refuses every other message from `Role::Task`, and the role is refused through a bridge or the tailnet. A test checks that the source names no message beyond `Hello` and `CreateHeld`, no `Origin` and no other role.

### `crates/haetty-proto/src/transport.rs`

Local transport (DESIGN.md §3.5): a Unix socket on Linux, a per-user named pipe on Windows. Both give a `Stream` (`Read + Write`, clonable so one thread reads while another writes) and a `Listener`. A `Stream` can also be a child's standard input and output (`ssh HOST haetty bridge`, design/14 §14.4), a TCP connection or any pair of pipes (tests).

- `NotRunning`: nobody listens (no socket/pipe, or a stale socket).
- Unix `bind`: a stale socket file (nobody answers) is removed; a live one means another daemon runs: `AddrInUse`.
- Windows `bind` creates the first pipe instance with `FILE_FLAG_FIRST_PIPE_INSTANCE`, which fails if the name exists (a daemon runs or someone squats it). `accept` waits for a client and prepares the next instance.
- Windows `owner_only` gives a file an access list of one entry, full access for the current user and nothing inherited from its folder (`D:P(A;;FA;;;<sid>)`); it fails on a volume that keeps no access lists.
- `Stream::shutdown` (or the last clone's drop) closes both directions of a TCP stream, and for `child` and `program` ends the program (`child`: by its PID; `program`: closes the input, then runs `end` once).
- `Stream::tcp_shared` reads and writes one shared socket instead of clones: on Windows a read time limit belongs to the socket's handle, so a limit set on one clone does not hold for another.
- `end_tcp` ends a socket: it shuts down both directions and, on Windows, cancels the socket's pending I/O (`CancelIoEx`), because `shutdown` there does not wake a blocked `recv`. A `tcp_shared` stream ends through it; `Stream::tcp` (the window's side) only shuts down.
- `Stream::set_write_timeout` sets the write time limit of a `tcp_shared` stream's socket; any other stream answers `Unsupported`.
- `Stream::program` is for a program somebody else started (the PTY layer, on a console of its own).

### `crates/haetty-proto/src/wire.rs`

Protocol 40 (stage RD2, design/29 section 29.10; 36 on its branch, renumbered after RD1's 39): `ClientMsg::DesktopInput(Arm)`, `DesktopKey(Key)`, `DesktopPointer(Pointer)`, `DesktopButton(Button)`, `DesktopWheel(Wheel)` and `DaemonMsg::DesktopInputState { desk, state }`, appended after the RD1 variants (the payload types are `haetty_desktop::input`). All five are for Control clients only. Protocol 35 is RD1's view and 36 is RD2's input, so a daemon of one refuses the other's Hello.

Protocol 39 (stage RD1, design/28; 35 on its branch until programs' 37 reached `main` first, and 38 is KC2's): `ClientMsg::DesktopOpen { req, source }`, `DesktopNext { desk, seq }`, `DesktopClose { desk }` and `DaemonMsg::DesktopOpened { req, opened }`, `DesktopUpdate(Update)`, `DesktopClosed { desk, reason }`, appended at the end of their enums (the types are `haetty_desktop::wire`, re-exported as `haetty_proto::desktop`); `DaemonMsg`'s three come after programs' `Program` and `ProgramActivity`. Only a Control client may send the three client messages; 37 and older refuse each other in `Hello` (`the_protocol_of_the_remote_desktop_after_programs_is_39` pins the number).

Protocol 34 with G5 (stage TV2, design/20 §20.3.4; 33 on TV2's branch before its rebase onto `main`): `Role::View`, the last variant of `Role` (postcard index 4, after `Task`). A View client lists every session, attaches, gets frames and the Claude state, and sends no input, no resize, no focus, no create, no close; the daemon decides (`roles::allowed`), and it takes a View `Hello` only through the tailnet. `RemoteHandle` of a client that said `Role::View` sends none of `write`, `key`, `mouse`, `wheel`, `paste`, `focus`, `resize`, `scroll`, `set_color_scheme`, `set_colors` or `ide_answer` (the daemon would answer `Denied`); `snapshot` still asks for the next frame.

Protocol 31 (stage D1): `Role::Task`, `SessionState::Held`, `CreateHeld { req, spec, by }` (answered `Created` or `CreateFailed`) and `StartHeld { session, origin }` (no answer; the state shows in `ListSessions`). Control may send both; `StartHeld` also needs `Origin::Human`. `Role::Task` may send only `CreateHeld` (and `Sync`). `Client::start_held` sends `StartHeld` and a `Sync` and waits for it: a `Denied` before the `Synced` is the error (a program that cannot start removes the session and answers `Denied`).

Protocol 30 (stage R8): `SendMessage` has `host` and `depth`; `SetReceive` has `session: Option` and `host: Option` (exactly one); `Relay { host, on }` and `RelayResult { id, result }` are new, and `DaemonMsg::Outgoing` carries an outgoing message to its relay. `WireMessage` has `depth` and `remote: Option<RemoteMark>`. See `docs/code/haetty-daemon.md` for what each does. `Client` has `send_remote`, `relay_in`, `relay`, `relay_result`, `on_outgoing` and `set_receive_host`; `ping` no longer drains the replies while a request waits. `relay(host, true)` and `relay_result` wait for the daemon's `Synced` (a refusal comes back as their own error, and is not left for the next request on a shared link to find); `relay(host, false)` is fire and forget. `relay_in` and the other senders share one private `post`.

Wire types and framing (DESIGN.md §3.6).

- A frame is a `u32` little-endian length followed by a postcard-encoded message. `MAX_FRAME` is 32 MiB; a bigger length closes the connection. `read_msg` gives `UnexpectedEof` at a frame boundary when the peer closed the connection.
- postcard encodes enum variants by index and a receiver cannot skip one it does not know: any new variant or field bumps `VERSION` (an older daemon refuses the newer client in `Hello`, which the GUI explains). `read_hello` reads the first frame: a `Hello` of this version, `HelloRead::Version` of another one (its fields after the version are not read), or something else.
- Text that came from the user or a program (pastes, hook payloads, file contents) is wrapped in `Secret`, whose `Debug` shows only its size. Message, screen, row, patch, link and file text is never logged; event-log lines carry derived fields only.
- Roles: `Task` is a tool that makes tasks (`TaskClient`, stage D1). `Control` is the local GUI (input and session management); `Observe` is read-only (lists and frames, never input); `Report` is for hook and status-line processes and may send only `Hook` and `StatusLine`. `View` (version 33) is the person's window on another machine's session that may only watch: the read-only set of `Control`, never input.
- `Via` (version 25; design/14 §14.5, §14.14): a client always says `Direct`; `haetty bridge` replaces it with `Bridge` and its own environment; the daemon's tailnet listener sets `Tailnet` itself (version 28). A `Hello` that claims `Tailnet` anywhere else is refused. `Via::is_remote` is the one question every rule that treats a remote client differently asks. It is the last field of `Hello`, so an older daemon still reads the version and refuses.
- `Origin` (DESIGN.md §3.7): while a session waits for a Claude Code permission answer, only `Human` input is accepted.
- `CreateSpec`: the environment is used for the child only and never written to disk (DESIGN.md §3.6). `palette` is the theme's colours 0–15 (empty: the daemon's default; 16–255 are never themed; version 5); `engine` is `ghostty` or `native` (empty: the daemon's default; DESIGN.md §10.4; version 9); `shell_integration` (version 17, DESIGN.md §13.8) and `ide_integration` (version 18, DESIGN.md §13.9) as named; `program_status` answers OSC 7501's probe (version 26).
- `SessionInfo`: `args` are as the client gave them, without what the daemon adds (e.g. `--settings`). `attached` 0 means detached. `scrollback` is rows above the screen as of the latest change (version 11). `pty` describes the PTY backend (`unix-pty`, `conpty embedded 1.25… flags=0x8`, `conpty in-box conhost flags=0x0`; version 24). `reduced` is what an observer sees of a session whose observing is off. `system_console_host` is the Windows case of DESIGN.md §2.1 (the tab's dim `†`).
- Requests with a version or role rule: `SetTheme` Control only (6); `SetObservable` Control only (8, DESIGN.md §6.1); `GetHealth` any role but Report (12); `GetClaude`, `GetSessionLog` (14); `GetRows` (19); `GetPatches` (20); `ClaudeArgs` Report only (21); `IdeAnswer` Control and `Human` only (18, DESIGN.md §13.9); `SendMessage`, `CancelMessage`, `GetMessages`, `SetReceive` Control only (22, stage PT, DESIGN.md §8.4); `Query` (27); `EndProcess` Control with `Origin::Human` only (29).
- `ReadEvents` (Observe only): events after `cursor` (a `seq`), only of sessions while they were observable; with `follow`, every later such event comes as `Events` too. `GetScreen` is answered `Denied` when the session is not observable.
- `SendMessage` is delivered as program input after the receiver's turn ends, never during a permission question. An `ask` waits for an answer: the next message sent to the asking session answers it instead of being pasted.
- `EndProcess`: the first request for a process sends the polite signal, a second within 5 s the forced one. On Windows the process is always terminated at once (`Kill`).
- `Friction` carries a kind and derived fields, never typed or shown text.
- `Snapshot`/`Frame`: `WireCell::width` is 0 narrow, 1 wide, 2 spacer; `underline` is SGR 4:N (1 to 5; protocol 10); `link` is 0 for none, else a number from 1 in its row's `WireRow::links`. `WireCursor::shape` is 0 block, 1 bar, 2 underline, 3 hollow block. `full` frames carry all rows (attach, size change); otherwise only changed rows. `modes` is the `Modes` booleans as bits in declaration order (`modes_bits`) plus the kitty flags. `scrollbar` is total, offset, length, dropped. `wrapped` lists the rows that go on in the next one, in every frame. `frame_between` sends a full frame when there is no base or the size differs.
- `WireColors` (`haetty_core::TermColors` on the wire): empty `palette` means libghostty-vt's built-in colours.
- Edit snapshots: a file as the hook found it before an edit tool ran is `New` (did not exist), `TooLarge` (over 2 MiB), `Binary` (not UTF-8) or `Skipped` (looks like a credential or key file: never read).
- `Attention` (DESIGN.md §3.13): `Wait` is Claude Code finished or idle at its prompt; `Ask` is a permission question waiting for a person. The mark goes at the answer; the program-input hold is `ClaudeInfo::asking` and does not clear at the answer (docs/history/2026-11-09-k1-attention.md).
- `ClaudeInfo` is derived from hooks and status-line JSON only; never prompts or file contents. `busy` is between UserPromptSubmit and Stop. `turns` counts Stop / StopFailure. `background` is the length of Stop's `background_tasks` when the latest turn ended, 0 again when a turn starts (version 16). `report` is cleared when a new turn starts (DESIGN.md §8.2). `patch_gen` changes whenever the session's patches do. `ended` is sent once (version 13). `Worker` fields added by version 14/15 use `#[serde(default)]`.
- `WorkerReport`: `STATUS:` … `NEXT_ACTION:` at the end of a final message; `from_transcript` when read from the transcript because the Stop hook had no final message.
- `MessageState`: `Queued` waits for the receiver's turn to end (an ask to the person only: waits for the person's answer); `Delivered` is pasted as one program paste and one Enter; `Answered`; `Cancelled` by `haetty send --cancel`, by "Stop messages to this tab", or by the asking command's end. `WireMessage::from` of `None` is the person; `to` of `None` is an ask for the person only.
- `DaemonHealth`: Linux counts threads in `/proc/self/task`, open descriptors and `RssAnon`; Windows threads, open handles and private bytes; `None` where the system did not answer. The hourly `health` line of the event log (P1c). `haetty status --json` "health" gives the current count and the largest seen since start (counted hourly, after each session start and at each `GetHealth`).
- `DaemonMsg` answers: `Denied` (the role or the session's state does not allow the message), `NoSession` (closed or never existed), `Answer` (version 27, any order), `ProcessEnd` (29). `Events::cursor` is the highest `seq` the daemon looked at.
- Conversions: `row_to_wire` gathers each row's hyperlink targets once in `links`; `wire_to_row`, `apply_frame` and `frame_between` convert and apply. Tests check that underline kinds, colours and hyperlinks survive a frame.
- Protocol 32 (stage DF3): `WirePatch.turn` and `GitScope::Base`. 31 and older refuse it in `Hello`.
- Protocol 34 (stage G5, then TV2): `Query::GetGit` and `Answer::Git`, and with TV2 `Role::View` appended to `Role`; 33 stays the number of TV2's unreleased branch before its rebase and is never released (G5 went to `main` first). 32 and older refuse it in `Hello` (the older-versions list of `hellos_of_both_versions_read_as_their_version_so_each_side_refuses_the_other` holds 32 and 33; `the_protocol_of_g5_and_tv2_is_34` pins the number). TV2 kept 34: `view_is_the_last_role_so_a_g5_peer_reads_every_older_role_alike_and_refuses_a_view_hello` checks that a G5 build reads every other role's `Hello` as before and fails to decode a View `Hello` (an error, never another role), and a window asks as View only after `view only` or the observe-mode text, which only a TV2 daemon sends.
- Protocol 37 (stage programs; 35 and 36 belong to the remote-desktop stages RD1 and RD2, and whichever merges second renumbers): `ProgramKind` (`Agy`, `OpenCode`, `Codex`; `name()` `agy`/`opencode`/`codex`, `short()` `agy`/`oc`/`cx`, `from_name()`), `ProgramState` (`Working`, `Waiting`, `Asking`, `Done`, `Error`; `word()` `working`/`waits`/`asks`/`done`/`error`, `attention()` Asking is Ask, Waiting, Done and Error are Wait, Working is None; `busy()`), `ProgramSource` (`Osc`, `Hooks`, `Events`) and `ProgramMark { program, state, source, since_ms }` describe what a tab running another agent program shows. They are appended at the ends: `SessionInfo.program_mark` and `ScreenView.program_mark` (both `Option<ProgramMark>`, `reduced()` gives `None`; the brief's name `program` was taken by the program's file name, so the field is `program_mark`), `DaemonMsg::Program { session, mark }` (the last variant; `None` clears the mark) and `WireEvent::ProgramStatus.app: Option<String>` (OSC 7501's `app=` key: `opencode` or `other`; `msg` and `title` stay dropped). The mark never touches Claude's state. 36 and older refuse it in `Hello` (the older-versions list holds 25 to 36; `the_protocol_of_programs_is_37` pins the number).
- `ProgramActivity { model, mode, commands, files }` (stage programs; not serialised itself) is the client's copy of what `DaemonMsg::ProgramActivity { session, model, mode, commands: Secret<Vec<String>>, files: Secret<Vec<String>> }` carried (the last `DaemonMsg` variant, appended; the protocol stays 37). Only Control clients are sent it; it is never part of `SessionInfo` or `ScreenView`. Its `Debug` prints the counts, not the text.
