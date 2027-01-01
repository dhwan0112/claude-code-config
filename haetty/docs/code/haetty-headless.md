## haetty-headless

### `crates/haetty-headless/src/main.rs`

`haetty-headless` runs a program in a haetty session without a window, drives it with steps and prints the final screen.

```text
haetty-headless [options] -- PROGRAM [ARGS...]
  --cols N --rows N         grid size (default 120x36)
  --script FILE             steps, one per line ('#' comments)
  -e STEP                   a step on the command line (repeatable, after --script)
  --raw-log FILE            append all PTY output bytes to FILE
  --trace                   print replies to terminal queries and events to stderr
  --dump plain|vt|html|grid|none   final output on stdout (default plain)
  --timeout SECONDS         overall limit (default 60)
  --env K=V                 extra environment variable (repeatable)
  --cwd DIR
  --theme NAME|FILE         colours: a built-in theme ("IBM 5153 CGA", ...) or a
                            Ghostty theme file (default: haetty's default theme)

Steps:
  sleep MS                  wait
  wait-text TEXT [MS]       until TEXT is on screen (default 10000 ms), else fail
  wait-title TEXT [MS]      until the window title (OSC 0/2) contains TEXT
  wait-idle MS [MAX_MS]     until no screen change for MS
  wait-exit [MS]            until the program exits
  type TEXT                 send TEXT as key presses (\n \t \e \\ escapes)
  send TEXT                 send raw bytes (same escapes), no encoding
  key SPEC                  e.g. Enter, shift+Enter, ctrl+c, ArrowDown, F5
  paste TEXT                bracketed paste if the application enabled it
  wheel up|down N COL ROW   mouse wheel at a cell
  click COL ROW             left click at a cell
  drag C1 R1 C2 R2          left button down at C1 R1, move with the button held, release at C2 R2
  focus in|out
  resize COLS ROWS
  expect TEXT               fail unless TEXT is on screen
  expect-not TEXT
  print                     print the screen to stderr
  modes                     print terminal modes to stderr
  save FILE                 write the screen text to FILE
```

- Exit status: 0 when every step passed, 1 when a step failed, 2 on usage errors.
- `drag` moves cell by cell, as a real drag reports motion.
- A character that is not ASCII (Hangul, for example) is sent as committed IME text with no key code.
- Taking a snapshot re-arms the next wakeup; `pump` takes one after handling events.

```text
haetty-headless --version
haetty-headless claude-proxy ARGS...   the claude proxy of a shell tab on Windows (`claude.cmd` in the proxy
                                       folder): a console program, so the real claude gets the tab's console
haetty-headless program-hook PROGRAM [EVENT]   observe-only hook reporter for agy (`{}\n`) and codex (alias: `agy-hook [EVENT]`)
```

### `crates/haetty-headless/src/shim.rs`

Windows only. `haetty.exe` in a shell tab's proxy folder is a link or copy of this console program.

- It runs the GUI-subsystem `haetty.exe` the folder belongs to (named in `haetty.path` beside it) with the same arguments.
- It gives the tab what a console program would: output on the tab's console, the exit code, and an end on Ctrl+C.
- A GUI-subsystem program cannot write to a console it was handed without being attached to it. Output meant for the console therefore goes through pipes this program copies; pipes and files are passed on as they are.
- A terminal as input cannot be passed on either. The program gets no input and is told so (`haetty_cc::proxy::CONSOLE_INPUT_ENV`), so the one command that asks the person (`haetty mcp install`) can read the answer from this console.

### `crates/haetty-headless/tests/shim.rs`

Windows only. Checks the proxy folder's console `haetty.exe` (this program under that name, `haetty.path` beside it) started with pipes, as a client or a shell's redirection starts it:
- the arguments, the bytes in both directions and the exit code pass through;
- the program it starts is not told of a terminal that is not there.

With this file `cargo test` builds `haetty-headless.exe`, which haetty-gui's tests of the proxy folder (`tests/mcp_stdio.rs`, `tests/mcp_install.rs`) look for beside their `haetty.exe`.
