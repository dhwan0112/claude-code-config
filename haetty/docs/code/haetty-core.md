## haetty-core

### `crates/haetty-core/examples/mem.rs`

Memory per session, without a window (Linux: reads `/proc/self/status`).

```text
cargo run --release -p haetty-core --example mem -- [SESSIONS] [SCROLLBACK_LIMIT_BYTES] [LINES]
```

- Spawns SESSIONS sessions (120x36) one after another; each prints LINES lines of 119 characters and then waits.
- After each session it prints the process's anonymous RSS and the session's history length.
- `SessionConfig::scrollback_limit` is a byte limit, not a line count.
- Without arguments: 4 sessions, the default limit, 10 000 lines.
- `HAETTY_ENGINE=ghostty` runs the sessions on libghostty-vt (the default is haetty's own engine).
- `MEM_SCRIPT` replaces the producer with another script, `{n}` replaced by LINES (e.g. the soak's short coloured lines).

### `crates/haetty-core/src/encode.rs`

Input encoders for the native engine (DESIGN.md §10.7): keys, mouse, paste. A port of libghostty-vt's `input/key_encode.zig`, `function_keys.zig`, `kitty.zig`, `mouse_encode.zig` and `paste.zig`, so both engines send the same bytes (`haetty-vtdiff --encoders` compares them).

- `KeyOptions` carries what the terminal state says about key encoding: DECCKM (1), DECKPAM / mode 66, DECBKM (67: backspace sends BS), mode 1035, mode 1036 (Alt prefixes ESC), xterm modifyOtherKeys state 2 (`CSI > 4 ; 2 m`) and the kitty keyboard flags (bits as `KittyKeyFlags`).
- The binding modifiers (shift, ctrl, alt, super) compare like libghostty's `binding().int()`. `MODIFIERS` holds the xterm modifier codes 2 to 16, in order.
- `key`: a key as libghostty's encoder sends it, plus, as `GhosttyEngine` does, the text of a key the encoder has no sequence for.
- Modified-key rows are marked as applying only without modifyOtherKeys 2 or only with it; `modified_rows` makes `ESC [27;N;CODE~` rows.
- `kitty_mods`: shift, alt, ctrl, super, hyper, meta, caps, num, plus 1.
- `MouseOptions`: `event` is 0 none, 1 X10, 2 normal, 3 button, 4 any; `format` is 0 X10, 1 UTF-8, 2 SGR, 3 urxvt, 4 SGR pixels.
- `mouse`: `last` keeps the last reported cell; motion within one cell is not reported again.
- `paste`: control characters that could act are replaced by spaces; bracketed, or with LF as CR.

### `crates/haetty-core/src/engine.rs`

The engine thread. It owns the terminal engine (`VtEngine`; libghostty-vt's is `!Send`).

- Every byte for the child, replies to terminal queries and encoded user input alike, goes in the order it was produced through one queue to the session's PTY writer thread (`Out`). The engine never blocks on a child that does not read its input. (Stage S4: a query flood from such a child filled the PTY's input buffer, the engine blocked in `write`, and every snapshot request, the daemon's too, waited for ever.)
- The writer writes at most 4 KiB at a time and checks the stop flag between writes. Once the session ends and the terminal's queues are flushed (`PtyControl::hangup`), a blocked write completes and nothing more is written. A failed write after the session's end is expected and raises no error.
- `DATA_PER_TURN`: output chunks (each up to 64 KiB) taken between looks at the frontends' commands. Commands from frontends (snapshots, input, resizes, shutdown) come before queued output, so a busy session answers a snapshot after at most that many chunks and nobody blocks sending to it.
- `REPLY_CAP` (64 KiB): replies to terminal queries waiting for the child beyond this are dropped; a child that floods queries and does not read gets no more answers until it reads.
- `INPUT_CAP` (64 MiB): input (keys, paste, mouse) waiting for the child beyond this is dropped, with an error event.
- While the application holds synchronized output (mode 2026), a redraw waits no longer than `sync_timeout`; after the child exited, no longer than `EXIT_GRACE` for the last output.
- Typing returns the viewport to the live screen. Wheel "buttons" are reported as presses only, as xterm and Ghostty do; a release would read as a second notch to some applications.
- A resize may answer an in-band size report (mode 2048). A theme change redraws everything in the new colours.
- The exit is reported once the output is drained, or after the grace period if something else (a background grandchild) keeps the PTY open.
- On shutdown, if bytes still wait for a child that does not read, the writer thread may be blocked in `write` and hold the terminal open, so the engine sets the stop flag and gives the child its hangup directly.
- Key debug logging (`log_key_bytes`) covers only keys that do not type text (`is_shortcut_or_special`: no text, or with Ctrl/Alt/Super), so typed text never reaches a log.

### `crates/haetty-core/src/ghostty.rs`

`VtEngine` on libghostty-vt, chosen with `engine = ghostty` (not the default since 2026-12-20).

- Things libghostty callbacks produce while `vt_write` runs are queued and handed out after the call returns, never from inside a callback.
- `Refresh` sets how snapshots read the render state (DESIGN.md §10.8). libghostty's incremental update copies only rows the terminal marked dirty, and it does not mark a row when a combining mark, variation selector or ZWJ joins a cell already there (outside mode 2027), so such a row would stay stale (DESIGN.md §10.7 finding 3).
  - `Incremental`: stale rows possible; for measurements.
  - `Always`: a new render state for every snapshot, every row copied each time. The default.
  - `Joined`: a new render state only after a character that can join a drawn cell (zero width, or above U+00FF under mode 2027). Cheaper, but misses libghostty's other unmarked rows; kept for `vtdiff --refresh`.
  - `SnapStats` (`fresh`, `rows_copied`) holds the counters for choosing a `Refresh` (DESIGN.md §10.8).
- `snapshot_fresh` builds a snapshot from a new render state; `haetty-vtdiff` compares with it, sessions use `snapshot`.
- `scan_joiners` keeps the UTF-8 decoding state across `feed` calls.
- The XTVERSION string is leaked once per session: libghostty's callback must return a `&str` that outlives the call.
- `count_dropped` counts the rows dropped from the top of the scrollback since the last count. An anchor that was dropped itself (more output than the scrollback holds between two counts) makes the count jump past every row number given out before.
- A colour-scheme change is reported to applications that asked for it (mode 2031).
- A key the encoder does not map but that carries text still reaches the application.
- `set_colors` sets default fg/bg, colours 0-15 (16-255 stay libghostty-vt's: xterm's cube and grey ramp; `None` is its built-in 0-15 too) and the cursor colour.
- Clipboard: prefers `text/plain`, else the first representation.
- `alt_screen` is the screen shown, not the mode flags: 47, 1047 and 1049 can be left set while the primary screen is back.
- Row dirty flags are counted, then cleared; nothing else reads them.
- Key and mouse types are cast to libghostty's, since `keys.rs` has its numbering.

### `crates/haetty-core/src/keys.rs`

Key and mouse types with libghostty-vt 0.2.2's variants and numbering, generated by `haetty-vtdiff --gen-keys` (DESIGN.md §10.4). haetty-core owns them, so a build without libghostty (feature `native` only) has them too. Do not edit. `Key` is a physical key (W3C UI Events KeyboardEvent code); each `ALL` lists every variant in numbering order.

### `crates/haetty-core/src/lib.rs`

The haetty terminal backend. A `Session` runs one program in a pseudo-terminal and keeps a libghostty-vt terminal up to date with its output. Three threads:
- a reader thread that only moves PTY output into a channel (bounded: the reader waits);
- a waiter thread that reports the child's exit;
- the engine thread, which owns the `Terminal` (`!Send`) and the PTY writer, answers terminal queries, encodes input and produces snapshots.

A frontend talks to the engine through a cloneable, `Send` `SessionHandle` (its commands channel is unbounded: a sender never waits for a busy engine) and receives `SessionEvent`s. On `SessionEvent::Wakeup` it asks for a `Snapshot` and draws it. No libghostty object leaves the engine thread. Dropping the session sets a stop flag: the engine stops without working through queued output.

- `XTVERSION`: the version reported through XTVERSION (`CSI > q`).
- `TermColors`: the colours a theme gives the terminal itself (default foreground and background, colours 0-15, cursor); the rest of a theme (cursor text, selection) is the renderer's. `palette` `None`: libghostty-vt's built-in colours 0-15. `cursor_color` `None`: no cursor colour set (the renderer uses the foreground). An unknown colour scheme answers no colour-scheme queries.
- `DEFAULT_SCROLLBACK_LIMIT`: 12 MB, about 11 000 rows of history at 120 columns (measured with `examples/mem.rs`; about 1.1 KB per 120-column row), about 12.9 MB of anonymous memory per session.
- `SessionConfig`: `scrollback_limit` is in bytes of terminal pages (libghostty-vt's `max_scrollback`, like Ghostty's `scrollback-limit`), rounded to whole pages; how many rows fit depends on the width. `default_fg` (with `default_bg`) is what applications query with OSC 10/11 (Claude Code and others pick a light or dark palette from the answer). `palette`: OSC 4 answers them; 16-255 always stay xterm's colour cube and grey ramp. `cursor_color`: OSC 12 answers it. `sync_timeout`: longest time a redraw is held back while synchronized output (mode 2026) is set. `terminal_env`: set TERM/COLORTERM/TERM_PROGRAM and drop TMUX/TMUX_PANE and the Claude Code child markers in the child. `trace_replies`: emit `SessionEvent::Reply` for every reply sent to a query. `raw_log`: append all PTY output to this file (debugging). `engine`: the terminal engine (DESIGN.md §10.4). `program_status`: answer the Program Status Protocol's probe (`OSC 7501 ; ?`) and emit `SessionEvent::ProgramStatus`. `SessionConfig::new` uses the colours of the default theme (`theme::DEFAULT_THEME`); `apply_theme` takes colours from a theme.
- `SessionEvent::Wakeup`: the screen changed; call `SessionHandle::snapshot`. Not repeated until a snapshot has been taken. `ClipboardWrite`: an OSC 52 write from the application; the frontend decides whether to put it on the clipboard.
- `CHILD_MARKERS`: variables a Claude Code session sets to mark it as a child of another one, or that belong to that parent. A session haetty starts does not get them: Claude Code turns transcript saving off in a child ("inherited CLAUDE_CODE_CHILD_SESSION marker") and a resume then fails. The names were read from a Claude Code session's environment on 2026-11-09 (values never printed); see `docs/history/2026-11-09-k2-child-markers.md`. They are removed whatever environment haetty itself was started with.
- `TERMINAL_ENV`: the terminal's own variables in every session's environment (`None`: removed). `TMUX` and `TMUX_PANE` go because Claude Code lowers its colour depth when it sees TMUX. A value the caller gives explicitly wins, so a window passes on none of these from the terminal it was started in (`haetty-gui`'s `config::child_env`).
- The reader treats an error as the end (EIO on Linux once the child side is gone).
- `SessionHandle::paste_whole` (stage AM2, design/32): a paste only as one bracketed piece. The engine thread checks mode 2004 as it encodes and answers `Ok`, or `NotPasted` with nothing written: `NotBracketed`, `NotReading` (`INPUT_CAP` would be passed) or `Ended`. The caller waits for the answer.
- `SessionHandle::write`: raw bytes to the application, unencoded. `wheel`: forwarded as buttons 4/5 when the application tracks the mouse, otherwise scrolls the viewport; negative is up. `set_colors`: new colours while the session runs (a theme change); queries (OSC 4/10/11/12) answer with them and everything drawn in default or palette colours takes them at once; colours a program set itself (OSC 4/10/11/12, 24-bit SGR) stay. `snapshot`: the current viewport; blocks until the engine has processed everything queued before the call. `rows`: up to `count` rows from the session row `from` on (`Scrollbar::dropped`), scrollback included, after everything queued before the call.
- Windows: a console that carries no session, for a program that asks there while its standard handles are pipes.

### `crates/haetty-core/src/native.rs`

`VtEngine` on haetty's own engine (`haetty-vt`, feature `native`; DESIGN.md §10). The default engine of sessions since 2026-12-20 (`EngineKind::default_kind`).
- `set_compat` is for vtdiff's KNOWN check only (see `haetty_vt::Compat`).
- Mouse reports have no motion dedupe: `GhosttyEngine` sets the encoder's options and size before every event, and libghostty clears its last cell on both, so motion within a cell is reported there too.
- `dump` is as the libghostty engine: libghostty's formatter, whole screen, trimmed.

### `crates/haetty-core/src/osc.rs`

A side-channel scanner for OSC sequences that libghostty-vt parses but does not surface through `Terminal` callbacks: desktop notifications (OSC 9, OSC 777;notify, OSC 99), ConEmu-style progress (OSC 9;4) and the Program Status Protocol (OSC 7501, revision 0.4: the state of a program's own record, never its `msg` or `title`).

- The scanner only observes the byte stream; the same bytes still go to the terminal. It is streaming: sequences split across reads are reassembled.
- OSC 9;4 progress: `9;4;0` clear, `9;4;1;N` normal (N percent), `9;4;2;N` error, `9;4;3` indeterminate, `9;4;4;N` paused/warning.
- `ProgramStatus::from_names(state, kind, app)` takes the protocol's names of `state`, `kind` and `app`; `None` for a state it does not define. A record is the program's top-level one (without an `id`). `ProgramStatus.app` is `Option<StatusApp>`: `app=opencode` is `StatusApp::OpenCode`, any other non-empty `app` is `StatusApp::Other` (the name is not kept), no `app` is `None`. The value is matched exactly (`OpenCode` is `Other`).
- C1 OSC is ignored: it is only valid outside UTF-8 text and libghostty treats input as UTF-8. CAN and SUB abort a sequence. An ESC ] inside an unterminated OSC starts a new one.
- Other ConEmu 9;N subcommands are numeric; a notification body is never a bare small number followed by `;`.
- Kitty OSC 99 (`metadata ; payload`): only the simple, unchunked form is handled, `p=title` or `p=body` (default body). Base64 payloads (`e=1`) are not handled yet.

### `crates/haetty-core/src/theme.rs`

Colour themes in Ghostty's theme file format: `key = value` lines with `palette = N=COLOR` (N 0-15), `background`, `foreground`, `cursor-color`, `cursor-text`, `selection-background`, `selection-foreground`. Colours use Ghostty's syntax (`#rrggbb`, `rrggbb`, X11 names, ...), parsed by libghostty-vt itself. The line syntax is haetty's config file syntax: `lines` is shared by both.

- Built-in themes are the files in `assets/themes/`, embedded. A theme file sets what it lists; everything else keeps the value of "haetty classic" (Ghostty's default 16 colours, `#dcdcdc` on `#1e1e1e`; `Theme::base`). Palette entries 16-255 are never themed: they stay xterm's colour cube and grey ramp.
- `DEFAULT_THEME` is "IBM 5153 CGA", used unless the config names another.
- `SELECTION_FILLED`: the two CGA built-ins get their selection background filled in (`SELECTION_FILL`, their colour 8) when it is missing or equal to the foreground, as both files set it to the foreground and selected text would vanish wherever the selection foreground is not used. Only these; a user's file is used as written.
- `KEYS`: the keys a theme file (and the config file, on top of the theme) may set.
- `MAX_FILE`: the largest theme file read, 64 KiB (a theme is about 22 short lines).
- `Theme` fields: `cursor_color` `None` is the foreground; `cursor_text` `None` is the cell's background; with `selection_background` and `selection_foreground` both `None`, selected cells swap their colours.
- `lines` yields (line number from 1, key, value): blank lines and `#` comments skipped, spaces trimmed, one pair of double quotes around the value removed. The value may contain `=` (`palette = 1=#ff0000`, `keybind = ctrl+t=new_tab`).
- `Theme::parse` reads a theme file's text over `Theme::base`; one message per skipped line.
- `find` resolves `theme = VALUE`: a path when it contains a `/` or `\` (relative to the config directory), else a file of that name in `themes_dir` (user themes win over built-ins of the same name), else a built-in theme. `load` is `find` plus parsing.

### `crates/haetty-core/src/types.rs`

Plain, `Send` data exchanged with the engine thread. libghostty-vt objects are `!Send`, so nothing from that crate crosses the thread boundary except `Copy` enums and bitflags.

- `GridSize`: grid size plus the cell size in pixels the frontend draws with. The pixel values feed size reports (CSI 14/16/18 t), mouse pixel-to-cell conversion and the PTY's winsize. `GridSize::new` uses a nominal 9x18 cell for headless use; GUI frontends pass real metrics. `clamped` limits to 1..=`MAX_COLS` by 1..=`MAX_ROWS` (stage S4: a 65535 x 65535 resize from a client ended the engine).
- `CellFlags::HAETTY_UI`: drawn by haetty itself (tab bar, status row, panels, palette, hints), not by the program; set by the GUI when it composes the window, never by the engine. The renderer leaves these colours as they are (`minimum-contrast` applies to the program's cells only). `TAB_ACTIVE`: the active tab in haetty's tab bar; the renderer draws a thin line in the text colour along the cell's bottom edge (set by the GUI only). `PROGRAM_BAR` (stage programs): the first cell of a tab that has a program colour in the `line` variant; the renderer draws a bar of two strokes at the cell's left edge over its height in the cell's `underline_color` (set by the GUI only). `HOLLOW_CURSOR` (stage MV1): the cursor cell of a pane without the focus; the renderer draws a frame in the cursor colour around it (two cells for a wide character), as for an unfocused window (set by the GUI only).
- `Underline::from_sgr`: SGR 4:N's number (1 to 5); anything else is single. The kind applies with `CellFlags::UNDERLINE` only.
- `Cell`: `text` is the grapheme cluster as UTF-8, empty for a blank cell; `fg`/`bg` `None` mean the default colours; `underline_color` `None` takes the text's colour (SGR 59); `link` is the hyperlink's target (OSC 8) as the program sent it, and shown text is never logged. `Width::Wide` is the first cell of a double-width character, `Spacer` its second half (draw nothing).
- `Scrollbar::dropped`: rows dropped from the top of the scrollback since the session started. The row `y` of the viewport is row `dropped + offset + y` of the session, a number that stays with the row while output pushes it up.
- `Snapshot`: a complete, self-contained picture of the viewport. `cells` is row-major, `rows * cols`; `wrapped` says per viewport row that it goes on in the next one (a soft wrap), empty when the engine does not say; `seq` is an engine-side counter that increases with every snapshot. `row_text` skips wide-char spacers and trims trailing blanks; `text` is one line per row with trailing blank rows removed.
- `TextRow`: one row's text cell by cell (for selections that reach into the scrollback): each cell's text and width, and whether the row goes on in the next one. `TextRows`: rows by session number; `first` is the number of `rows[0]`, later than the one asked for when the rows before it were dropped.
- `KeyInput`: a key event in terms the libghostty key encoder understands. Frontends map their platform key codes to `Key` (physical key) plus the produced text. `consumed_mods` are modifiers already accounted for in `text` (e.g. Shift for 'A'); `unshifted` is the character the key produces without modifiers (kitty protocol); `composing` is true while an IME composition is in progress. `KeyInput::parse` takes names like `Enter`, `shift+Enter`, `ctrl+c`, `ArrowUp`, `F5`; single printable characters produce text as well.
- `MouseInput`: a mouse event at a cell position; frontends with pixel positions use `MouseInput::at_pixel`. `x` is the position in pixels relative to the grid origin; `any_pressed` says whether any button is held (drag vs plain motion). `at_cell` is the centre of the cell for the given grid metrics.
- `DumpFormat`: text dump formats (libghostty-vt formatter).

### `crates/haetty-core/src/vt.rs`

The terminal engine behind a trait (DESIGN.md §10.4): the engine thread (`engine.rs`) and the differential tool (`haetty-vtdiff`) drive an engine only through `VtEngine`. Synchronous and single-threaded: an engine object never leaves the thread that made it (libghostty-vt's is `!Send`).

- `VtInit.scrollback_limit` is in bytes (§3.4); `xtversion` is the XTVERSION answer.
- `EngineKind` (`engine =` in the config): `Ghostty` is libghostty-vt (feature `ghostty`), `Native` is haetty's own engine (`haetty-vt`). `default_kind` is `Native` in every build.
- `new_engine`: a build without libghostty runs `ghostty` sessions on the native engine and returns a warning (the second value) instead of failing.
- `VtEngine` methods: `feed` takes program output; `take_replies` gives the bytes to send to the program (query replies), in order; `take_events` gives bell, title, working directory and clipboard writes, in order; `resize` reflows soft-wrapped lines; `snapshot` (`seq` is the caller's); `set_color_scheme` appends a report for the program when it asked for them (mode 2031); `encode_key` appends nothing for unmapped keys without text; `encode_mouse` only when the program tracks the mouse; `encode_paste` brackets when the program asked; `encode_focus` only when the program asked (mode 1004); `scrollback_rows` is for comparisons; `rows` as `SessionHandle::rows`.

### `crates/haetty-core/tests/common/vtgen.rs`

VT input generators shared by the fuzz test (`tests/vtfuzz.rs`) and the differential tool (`haetty-vtdiff`, DESIGN.md §10.5): an escape-sequence grammar, a Claude-Code-like stream and mutations of a seed. Deterministic for a given seed (`Rng` is xorshift64*). Included with `#[path]`, so it has no dependencies.
- `claude_like`: what Claude Code's renderer emits (seen in recorded output): saved cursor and scroll region, bracketed paste, focus events, title, the alternate screen, SGR mouse, synchronized output, truecolor, cursor moves, box drawing, Hangul, emoji, links, kitty keyboard, queries.
- `grammar`: CSI with random parameters, OSC terminated by BEL, ST or nothing, DCS/APC/PM/SOS strings, text (ASCII, Hangul, emoji, combining marks, wide), invalid or truncated UTF-8, mode changes, big moves, queries the engine answers.
- `mutate`: flips, inserts, deletions, duplications, splices, huge numbers, truncation.

### `crates/haetty-core/tests/ghostty_refresh.rs`

libghostty's render state and characters that join a cell already drawn (DESIGN.md §10.8): a combining mark, VS16 or ZWJ in a later read than its base. The incremental render state misses such rows; the engine's snapshots must not. One test shows that the incremental state alone leaves these rows stale. Feature `ghostty` only.

### `crates/haetty-core/tests/helpers/osc7501.ps1`

Windows counterpart of the python `probe.py`'s `status`, run by Windows PowerShell 5.1 in a ConPTY. It reads the console raw (with ENABLE_VIRTUAL_TERMINAL_INPUT), sends OSC 7501's probe and DA1 (as Claude Code does) with WriteFile and ENABLE_VIRTUAL_TERMINAL_PROCESSING, prints the whole reply as `STATUS=REPLY`, then reports state=blocked (kind=permission, ended by BEL), state=working (ST), state=done (BEL) and state=clear (ST), and prints `DONE`.

### `crates/haetty-core/tests/session.rs`

End-to-end tests: a real child in a real PTY, the real libghostty-vt engine. The test programs are python3 and sh; on Windows the sh scripts have Windows PowerShell counterparts that run in a ConPTY. Of the tests with the python3 probe (Unix only, termios), OSC 7501's has a Windows one too (`helpers/osc7501.ps1`).

- Terminal query answers: DECRQM 2026, OSC 11 with the default theme's background (IBM 5153 CGA).
- OSC 7501 records reach the engine byte for byte (BEL and ST ends) and the probe's answer reaches the program ahead of DA1's. On Windows this goes through the embedded OpenConsole, the console host haetty ships; Windows' own console host passes the records too but answers DA1 itself and drops the answer (`docs/pitfalls.md`).
- Windows: a console program that reads keys (`Console.ReadKey`, as Claude Code's folder-trust question is answered) gets the keypad's navigation keys as navigation keys on both engines; a keypad digit that types nothing (Num Lock off, the physical key alone) reaches it as no key at all.
- Synchronized output: a half-drawn frame is never shown through a wakeup; an application that never ends the update does not freeze the screen. On Windows the watch is longer, as Windows PowerShell starts slower than sh, and the child sleeps past it so that a redraw at the child's end cannot count.
- Variation selectors stay in the cell text; VS16 widens the cell only with mode 2027 (libghostty-vt 0.2.2).
- Environment: an explicit `TMUX` from the caller wins over the default removal, else it is removed; `CLAUDE_CODE_CHILD_SESSION` inherited from the environment is removed in the child, and a value the caller sets itself wins.
- A background job inherits the PTY and outlives the shell. On Windows the shell is cmd and the job a `ping` on the same console.
- Themes: a theme reaches the engine (OSC 4, 10, 11, 12 and palette-coloured cells); a theme change while the session runs recolours text already on screen and changes later query answers.
- Windows helper `PS`: what every PowerShell script starts with (`w` writes its text to the console as it is, `val` gives a variable's value or `unset`; `$e`, `$a`, `$st` are ESC, BEL, ST). `sh` builds the command line (`sh -c`, or Windows PowerShell after `PS`). `config` makes a session config whose ConPTY files (Windows) go to the test run's directory, not `%LOCALAPPDATA%`.

### `crates/haetty-core/tests/vtfuzz.rs`

VT fuzzing (stage S4): deterministic random and mutated byte streams go through a real PTY into the real engine. Afterwards the session must still work (a reset and an end marker show, a resize answers): no panic, no hang.

- Seeds: the generated escape-sequence grammar, random bytes, a Claude-Code-like stream, and recorded Claude Code output when `HAETTY_VT_CORPUS` names a folder of `*.raw` files (kept outside the repository).
- On Unix `sh` and `cat` write the stream (stdin drained by a second reader unless `no_reader`; CAN and ST end any sequence or string, RIS resets everything). On Windows a Windows PowerShell script writes the bytes to the console of a ConPTY, whose own parser reads them first and passes them on (the embedded ConPTY 1.25: the query flood reaches the engine whole); nothing reads the console's input there.
- `cargo test` builds libghostty in Zig Debug mode (safety checks on, about 200x slower), so only a few small streams run. `HAETTY_VT_FUZZ=full` (with `--release`) runs 48 sessions, about 2.4 MB.
- A child that floods queries and never reads its input (`cat` of a file with `ESC [6n` in it): the replies must not stall output processing.

### `crates/haetty-core/tests/helpers/probe.py`

Terminal capability probe used by haetty's integration tests. Modes:
- `status`: sends OSC 7501's probe and DA1 (as Claude Code does), prints the whole reply as `STATUS=REPLY`, then reports
  `state=blocked` (`kind=permission`) and `state=done`.
- `queries`: sends the queries Claude Code and other TUIs use at start-up and prints each reply (escaped) on its own
  line: `NAME=REPLY`. After the first round it pushes the Kitty keyboard flags (`ESC [ > 1 u`) and queries again.
- `echo-input`: puts the tty in raw mode, enables the modes given as arguments (e.g. `1006 1003 2004 1004 kitty=1`),
  prints `READY`, then prints every byte received, escaped, one read per line, until `q`.

### `crates/haetty-core/Cargo.toml`

- `bitflags` is already in the tree (libghostty-vt, winit): the key modifier and kitty flag types.
- Feature `ghostty` (default): libghostty-vt, the engine of `engine = ghostty` (needs Zig to build). haetty's own engine (`haetty-vt`)
  is always there; without this feature it is the only one.
- Feature `native` is kept for builds that name it; the native engine needs no feature.
