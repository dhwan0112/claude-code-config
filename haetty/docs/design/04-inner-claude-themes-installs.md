# haetty design: inner design: Claude Code, themes, stable installs (3.13-3.15)

> Part of the design. Index: [`../DESIGN.md`](../DESIGN.md) (section
> numbers are the same there). Text below is moved verbatim from the former `docs/DESIGN.md`.

### 3.13 Claude Code integration (milestone 3)

- Which tabs: the program's file name is `claude` (`.exe`, `.cmd`), and
  `claude-integration` is on (config or `--claude-integration false`; the
  GUI passes it in `CreateSpec`). Since stage PH also a shell tab while a
  `claude` started in it through haetty's proxy runs (§13.7): the same
  settings, from its first report to its `SessionEnd`. The daemon then adds
  `--settings <run dir>/settings-<session>.json` (0600 in the 0700 runtime
  directory; Windows `%LOCALAPPDATA%\haetty\run`), removed when the session
  ends or is closed, and at daemon start for sessions a killed daemon left.
  The GUI's tab spec never contains it, so tab sets do not save it.
- What is injected: `hooks` and `statusLine`, nothing else. Not taken from
  ccx (intentionally): its `permissions` defaults (bypassPermissions unless
  `--safe`, 39 `ask` rules for destructive git/gh), `tui`,
  `autoCompactWindow`, `CLAUDE_CODE_NO_FLICKER`/`TMUX_TRUECOLOR` — they
  change Claude Code's behaviour, which a terminal must not.
- A `--settings` the user gave (file, relative to the tab's folder, or
  inline JSON) is merged into one file: our hook entries first and the
  user's appended per event, every other key the user's, the user's
  `statusLine` dropped with a log warning (ours feeds haetty's status row).
  `~/.claude/settings.json` is never touched.
- Hooks use Claude Code's exec form (`command` = haetty's path with forward
  slashes, `args` = `["hook", EVENT]`): no shell on any platform (checked:
  their parent process is `claude`/`claude.exe`). Events: SessionStart,
  UserPromptSubmit, PreToolUse (synchronous with matcher
  `Write|Edit|MultiEdit|NotebookEdit`, and asynchronous for all tools as
  `PreToolUseAll`), PermissionRequest (synchronous: the question is in the
  daemon before Claude Code shows its dialog; no output, so the normal
  permission flow decides), PermissionDenied, PostToolUse,
  PostToolUseFailure, Notification, Stop, StopFailure, SubagentStart/Stop,
  SessionEnd; all asynchronous except those two; timeout 5 s.
  `statusLine` has no exec form (checked 2026-11-06 in the status line
  guide and the settings reference: only `type`, `command`, `padding`,
  `refreshInterval`, `hideVimModeIndicator`): `haetty statusline` runs
  through Claude Code's shell (`sh -c`; Windows Git Bash when installed,
  else PowerShell). The path must therefore be one every shell runs bare
  (`settings::shell_safe_exe`): as it is when it has no spaces or shell
  characters; on Windows otherwise its 8.3 short path
  (`C:/Users/KIMTES~1/…/haetty.exe`), and when the volume has no short
  names a copy in `%ProgramData%\haetty\<dir>-<SID>\` (refreshed when the
  executable changes; only the user's own processes run it, so another
  user replacing it would only break its status line). A quoted path runs
  in sh/Git Bash only — PowerShell rejects it (checked: parser error).
  `refreshInterval` 3 s. Side effect documented by Claude Code: with a
  custom status line it hides most footer hints ("esc to interrupt",
  "? for shortcuts"); haetty's status row shows "esc to interrupt" while
  Claude Code works.
- `haetty hook EVENT` / `haetty statusline` are dispatched first in `main`
  (no logging, config, fonts): no `HAETTY_SESSION_ID` → exit; dial the
  daemon (50 ms, never start one) → none: exit without reading stdin;
  else read stdin (≤ 16 MiB), for the edit PreToolUse copy the file
  (≤ 2 MiB, UTF-8; never credential/key/token-looking paths: `.ssh`, `.aws`,
  `.env*`, `*.pem`, `*.key`, `*token*`, `*secret*`, `.credentials.json`, …),
  send it as a `Report` client, wait for `Synced`, exit 0. Never stdout or
  stderr (UserPromptSubmit's stdout would reach the model), silent panic
  hook. Deadline for the whole process: 250 ms for the synchronous hooks
  (of which at most 150 ms for the file copy — past that the event is
  reported without it and the edit has no diff), 1 s for the others. Measured: Linux median
  2.7–3.3 ms with and without a daemon, max 4.3 ms; stdin left open: 8 ms
  without a daemon, 1.02 s (the deadline) with one. Windows (this machine):
  process start alone is ~52 ms (`hostname.exe`, `whoami.exe` medians), the
  hook 64 ms — the 50 ms target is not reachable there; the extra ~12 ms is
  loading the GUI binary's DLLs (the same with an immediate exit). Claude
  Code waits only for the synchronous ones (edit PreToolUse,
  PermissionRequest; §3.4).
  Without a daemon the hook exits without reading stdin; Claude Code passes
  hook input over a socket and ignores the resulting `EPIPE` (checked up to
  4 MB input, review B7), so stdin is not drained.
- State per session (daemon, `haetty_cc::state`): Claude Code session id,
  name, model, attention, busy, context %, rate limits, cost, lines,
  files changed, edits, last edit, subagents, prompt cache — derived
  fields only, sent to attached clients as `Claude` messages when they
  change (a status-line refresh with the same content sends nothing, so an
  idle Claude Code tab does not wake the GUI every 3 s). Edit texts stay in
  the daemon (last 20) and are sent only on `GetEdit`.
- Attention (after ccx): Stop/StopFailure and Notification `idle_prompt` →
  `Wait`; PermissionRequest and Notification `permission_prompt`,
  `elicitation_dialog`, `elicitation_url_dialog`, `agent_needs_input` →
  `Ask`. `Wait` goes when the tab is looked at, on UserPromptSubmit and
  PreToolUse. `Ask` is not cleared by looking or by PreToolUse; only by
  UserPromptSubmit, PostToolUse(Failure), PermissionDenied, Stop whose hook
  started after the one that set it (each report carries its start time;
  asynchronous hooks can arrive out of order) — the permission state fails
  closed. While `Ask`, the daemon accepts only `Human` input (§3.7).
- Edits (after ccx `apply_edit`): the synchronous PreToolUse copies the
  file; PostToolUse rebuilds the text after from the copy and the tool's
  input (Write: content; Edit: first or all occurrences; MultiEdit in
  order; NotebookEdit: path only), so the diff is exactly that edit. Diff:
  `similar` (+87 KB Linux dist; a diff crate as asked, no `delta`).
- JSON: an own parser/writer (`haetty_cc::json`, ~350 lines): standalone
  +54 KB Linux / +51 KB Windows against serde_json's +71 / +64 KB.
- The event log gets `attention` lines (event name and result) only.
- In the window (all hidden or quiet by default, nothing opens by itself):
  - Tab bar marks on *other* tabs: `●` in theme colour 3 (amber/brown) =
    Wait, `?` in colour 9 (red) = Ask (the
    only accent colours besides usage near a limit). Selecting a tab, or
    focusing the window on it, clears Wait (the GUI sends
    `ClearAttention`); Ask stays until Claude Code moves on.
  - Unfocused window and Wait/Ask: `request_user_attention` (taskbar
    flash on Windows, urgency hint on X11; always) and, on Linux,
    `notify-send` when installed, on Windows a tray balloon
    (`Shell_NotifyIconW` with `NIF_INFO`; the tray icon exists only while the
    balloon does) (`notifications = false` turns only the notification off).
    The text names
    the tab and says "waiting"/"asks you"; never session content. Windows
    toast notifications are not done (they need WinRT registration).
  - Status row (bottom row of Claude Code tabs, reserved from creation so
    Claude Code is not reflowed when the first report arrives; blank until
    there is something to show):
    `ctx  42%  5h  12%  7d  30%  $  1.23  3 files changed · Ctrl+Shift+D`,
    percentages and cost in fixed widths, greys; colour 3 ≥ 80 %, colour 9
    ≥ 95 %;
    "esc to interrupt" at the right while Claude Code works.
  - Status panel (Ctrl+Shift+S, a right column, hidden by default; the
    program is resized when it opens, and it is not shown below 40 program
    columns): only what Claude Code's own screen lacks — session id and
    name, context of size, limits with reset times (UTC: local time would
    need a time-zone dependency), cost ("API estimate" with subscription
    limits), lines, prompt cache, files and edits, last edit, subagents
    with durations, last update. Width (palette: wider/narrower, 24–80) and
    open state are kept in `<state dir>/ui`. Model and effort are left out
    (Claude Code shows them).
  - Diff view (Ctrl+Shift+D): the last edit of the active tab over its
    screen area (the program is not resized and keeps running), side by
    side from 110 columns, unified below; header `[last edit] path · +A -R
    · by agent`; keys j/k, Space/b, g/G, Esc/q, wheel. Decision: an
    overlay rather than a split, so Claude Code is never reflowed by
    looking at a diff and the full width is available for side by side.
  - Diff views vs HEAD and working tree (2026-11-06, ccx's `m` cycle): `m`
    or Tab cycles last edit → the last edited file against `HEAD` → every
    changed and untracked file of its repository (else the tab's folder's)
    against `HEAD` (changes made by Bash show here); `r` reads again,
    keeping the scroll position. `gitview.rs` runs `git` (`status
    --porcelain=v1 -z --untracked-files=all --no-renames`, one `cat-file
    --batch` for all `HEAD` blobs) with `GIT_OPTIONAL_LOCKS=0` (never
    rewrites the index while Claude Code works), no pager, no external
    diff, `CREATE_NO_WINDOW` on Windows. Limits (`gitview::Limits`): 300
    files read (more are counted, the first 300 by path shown), 2 MiB per
    file side (as for edits), 16 MiB in all, 3 s wall time for every `git`
    call together — over it the child is killed and the view says what was
    cut; each file's line diff gives up exactness after 500 ms. Credential-
    like paths are listed with "never read"; binary and over-size files
    with the reason. Measured (release, WSL2, 1 500 tracked files of 400
    lines, 1 200 changed, 300 untracked): limit 300 → collect 104 ms, diff
    43 ms, 120 301 rows; limit 1 500 → 966 files read before 16 MiB,
    collect 333 ms, diff 72 ms. Synchronous on the GUI thread (a key
    press): within the 3 s limit it stays on demand only; a background
    thread is the alternative if real repositories need more.
  - Resume: tab sets store the Claude Code session id; a restored
    Claude Code tab gets `--resume ID` when Claude Code still has the
    transcript (`<CLAUDE_CONFIG_DIR or ~/.claude>/projects/<folder with
    non-alphanumerics as ->/ID.jsonl`, existence only), with earlier
    `--resume`/`--continue` arguments removed; a conversation already open
    in a tab is not opened again.

### 3.14 Themes

- Format: Ghostty's theme files (`palette = N=COLOR`, `background`,
  `foreground`, `cursor-color`, `cursor-text`, `selection-background`,
  `selection-foreground`), read by `haetty_core::theme` with the config
  file's own line parser (`theme::lines`, shared) and libghostty-vt's colour
  parser (Ghostty's syntax: hex, X11 names). Keys a file leaves out keep
  "haetty classic"'s values (`Theme::base`: Ghostty's default 16 colours,
  `#dcdcdc` on `#1e1e1e`).
- `theme = VALUE` (config or `--theme`): a path when it contains `/` or `\`
  (relative to the config directory), else `<config dir>/themes/VALUE`, else
  a built-in theme (`assets/themes/`, embedded: "IBM 5153 CGA", "IBM 5153
  CGA (Black)", "haetty classic"); unknown → the default theme ("IBM 5153
  CGA", §2.2) and a log line. The colour keys in the config apply after the theme, in their
  order, wherever they stand.
- The two CGA files are copied unchanged (sources: `THIRD-PARTY-NOTICES.md`);
  at load, a selection background missing or equal to the foreground is
  filled in with `#4e4e4e` — built-in CGA files only.
- Where the colours go: default fg/bg, colours 0–15 and the cursor colour
  into the session's terminal (`SessionConfig::apply_theme` →
  `set_default_{fg,bg,cursor}_color`, `set_default_color_palette` with 16–255
  left as libghostty-vt's xterm cube and grey ramp), so OSC 4/10/11/12
  queries answer with them and snapshot cells carry the theme's RGB;
  `CreateSpec` carries them to the daemon (protocol version 5). Cursor text
  and selection colours are the painter's (`paint::Look`); a selected
  cell uses the theme's selection text colour only when its contrast with
  the selection background is not lower than the cell's own text colour's
  (`assets/themes/README.md`: CGA's `#141414` is 2.21:1 on `#4e4e4e`, the
  default text 5.29:1). The window's
  first frame and the Windows 11 title bar use the theme's background
  before a snapshot exists.
- `minimum-contrast` (1–21, default 1 = off; Ghostty's meaning and
  behaviour, `render::contrast`): a cell's text whose WCAG contrast with
  its background is below the value is drawn white or black, whichever
  contrasts more with that background; not for the text under a block
  cursor (cursor-text decides) nor box drawing, block elements, legacy
  computing and Powerline glyphs (Ghostty's `noMinContrast`). The default
  keeps the theme's colours as they are (IBM 5153 CGA: blue 1.85:1, bright
  black 2.21:1 on `#141414`; table in `assets/themes/README.md`). It
  applies to the program's cells only: `ui::Compose` marks every cell it
  did not take from the screen (tab bar, status row, panel, diff view,
  palette, hints) with `CellFlags::HAETTY_UI`, and the painter leaves
  those colours alone — otherwise, with CGA at 4.5, the `?` mark (4.02:1 on
  the bar) and the dim labels (3.55:1) would turn white against §2.2's
  accent and dimming rules.
- Windows 11: title bar, border and the padding take the theme's
  background (`chrome.rs`, from the first frame); checked by screen capture
  for each built-in theme and an override.
- Claude Code: its own themes draw in fixed 24-bit colours; its "Dark mode
  (ANSI colors only)" (`/theme`, saved as `"theme": "dark-ansi"` in the
  user's settings) uses palette numbers only, so it follows the theme.
  haetty does not set Claude Code's theme (§3.13: nothing but hooks and the
  status line is injected); the README tells the user.
- Changing the theme while haetty runs: the GUI reads the config file
  again when its window gets focus and the file's modification time
  changed, or on the palette action "Reload config"; a changed theme,
  colour key or `minimum-contrast` is applied at once — to haetty's own
  cells, the renderer (`Renderer::set_look`) and every open tab
  (`ClientMsg::SetTheme`, protocol version 6 → `SessionHandle::set_colors`:
  default colours, palette 0–15, cursor colour; colours a program set
  itself stay). A tab the GUI reattaches (crashed window, "Attach
  detached sessions") gets the current theme the same way, whatever it
  was started with. `SetTheme` is Control's only (role table in
  `Daemon::message`: Observe and Report are refused). Other settings
  still take effect at the next start.
- Programs see the new colours through queries made after the change;
  nothing is pushed to them. Claude Code picks its own light/dark look
  when it starts, so a running Claude Code keeps it; with its "Dark mode
  (ANSI colors only)" its palette-number colours follow at once.

### 3.15 Stable installs

- `tools/install-stable.sh` / `.ps1` build a commit or tag in a temporary
  `git worktree` with the `dist` profile (`HAETTY_BUILD_COMMIT` = that
  commit) and install it into a versioned folder that is never changed
  again (Linux `~/.local/opt/haetty/<version>/`, 0555; Windows
  `%LOCALAPPDATA%\Programs\haetty\<version>\`, read-only attribute).
  `<version>` = `<crate version>-<12-digit commit>`.
- One fixed path names the active version: Linux the symbolic link
  `~/.local/bin/haetty` (switched atomically), Windows the directory
  junction `…\haetty\current` (on the user `PATH`, behind the Start menu
  shortcut and taskbar pins). Rollback re-points it; old versions stay.
  Decision for Windows: a junction rather than a shortcut or a launcher
  executable — one path for the shell, the shortcut and pins, no second
  program to keep in step, no administrator rights.
- The installers stop nothing (CLAUDE.md: the stable instance is never
  signalled); a running stable daemon keeps its version until its windows
  are gone. `install-desktop` writes `Exec=` with the launching link
  (`install.rs::launcher_path`), so the menu entry follows the link.
- `haetty --version`: crate version, commit (`build.rs`: the installer's
  `HAETTY_BUILD_COMMIT`, else `git rev-parse`), UTC build date
  (`SOURCE_DATE_EPOCH` respected), instance.
- With `HAETTY_TEST_TMP`/`HAETTY_RUN` set (their self-tests) the installers
  refuse every path outside the test run directory before building.

### 3.16 Settings: one schema, the panel, saving
(Stage PS, 2026-11-16; the survey: [history](../history/2026-11-16-ps-settings.md).)

- **One schema.** `config::SETTINGS` (`crates/haetty-gui/src/config.rs`) is the one place a key is written: its
  type and range (`Kind`), the default as the file writes it, README's text, the panel's line, its group and when it
  applies (`When::Live` or `When::NextStart`). The parser checks every value with `Setting::check` (a file's
  `minimum-contrast` outside 1–21 is clamped as in Ghostty; the panel's `check_strict` refuses it with the range);
  `--KEY`, `haetty --help` and README's table come from the same table. A test reads files of every older shape to a
  whole `Config` (the schema rewrite changed no reading).
- **Applies while running** (the window, no new daemon message): theme and colour keys (the existing `SetTheme`
  path), `minimum-contrast`, `font-family`, `font-size`, the padding keys, `settings-button`, `notifications`,
  `token-status`, `clear-hint`, `context-window`. A font or padding change gives a new grid; the sessions get it once,
  150 ms after the last change (holding ←/→ on the font size sends one resize). A family the system lacks is
  refused before anything is written, and the old fonts stay. **Next start:** `decorations` (the window is made with
  them), `engine`, `scrollback-limit` (each session gets them when it starts), `restore-tabs`, `claude-integration`,
  `observe-new-tabs`, and the keys the panel does not show.
- **Saving** (`config_edit.rs`). A change writes only the line of its key: comments, blank lines, the order of lines,
  unknown keys and each line's end (LF or CRLF) stay. A key not in the file gets one line at the end; the default
  removes the key's lines (commented-out lines are left). With duplicates, the last line — the one the parser uses —
  changes; when another line still decides the value (`window-padding` after `window-padding-x`), a line at the end
  sets it. The new text goes to a temporary file in the same folder, is synced and renamed over the file; a symbolic
  link stays a link (its target is written); a read-only file is not written and the panel says why. Before the first
  write of a run the file is copied to `config.bak` (an existing one is kept: `config.bak.<date>`). Each write reads
  the file again: a change made elsewhere since the panel opened is kept, only the key is written, and the panel
  shows the file as it is now. A key given on the command line is shown but not changed (the command line wins).
- **Where.** Only `config::file_path()` is written: the instance's config folder (`haetty-dev/config` for
  `HAETTY_INSTANCE=dev`); a test checks that the dev instance's path is not the stable one. Logs name the key, never
  the value typed.
- **The button's glyph.** `⚙` (U+2699) is text presentation by default (not `Emoji_Presentation`), and the cell asks
  for it with VS15; the font lookup passes over colour faces for text. Linux: DejaVu Sans Mono (the first primary
  default before stage FP) has it. Since FP (2026-12-25) the first primary default is IBM Plex Mono, which lacks
  U+2699, and so does IBM Plex Sans KR: ⚙ comes from a later fallback (Noto Sans Symbols on kramers: of the faces
  `fc-list ':charset=2699'` lists, it is the first in the fallback list, before DejaVu Sans); the test
  `plex_mono_is_the_default_when_installed` checks that a text face still draws it.
  Windows: Segoe UI Symbol (single colour) comes before Segoe UI Emoji in the fallback list (unverified on Windows). When the fonts give no face for U+2699, or only a colour one, the button is `≡` (U+2261).

### 3.17 Updates and releases
(Stage PU, 2026-11-16; the measurements and choices: [history](../history/2026-11-16-pu-update.md).)

- **Releases** (`tools/release.sh`, the person runs it): the tag's commit built in a clean worktree with the dist
  profile for both targets; `haetty-<ver>-x86_64-linux.tar.gz` (ustar, owner 0, the commit's time, `gzip -n`) and
  `haetty-<ver>-x86_64-windows.zip` (fixed times), each with `haetty[.exe]`, `haetty-headless[.exe]`, `LICENSE`,
  `THIRD-PARTY-NOTICES.md`; `manifest.json` (format 1: version, commit, build date, protocol, `min_update_from`, each
  asset's file, size, sha256 and file list, the CHANGELOG section, `next_keys`) written by `haetty release-manifest`;
  `manifest.json.minisig` made by the person's minisign or rsign2 (ed25519, prehashed); `gh release create --draft`.
  Inside a Claude Code session the script stops before signing.
- **Trust.** The manifest's signature is checked first, against the public keys built in from
  `assets/update/haetty.pub` (several allowed; empty until the person makes the key: such a build finds updates and
  installs none). Then the version must be newer (a signed older manifest served again is "up to date"), and this
  version at least `min_update_from` ("manual install needed" otherwise). The asset's size and sha256 must match the
  manifest before it is opened; only the named plain files are taken out (no folders, `..`, absolute paths, links,
  devices). Nothing unverified is run or put in the install folder.
- **Key rotation (design only).** A release lists the next key in `next_keys` and is signed with the current key; a
  build that trusts the current key and sees a verified manifest with `next_keys` may trust them for later releases.
  Implemented now: the built-in key list (several keys); `next_keys` is read and not acted on.
- **Network.** One HTTPS client, ureq 3: Linux rustls on ring with the system trust store, Windows Schannel. HTTPS
  only; redirects followed by hand only to the origin's hosts (GitHub: `api.github.com`, `github.com`,
  `release-assets.githubusercontent.com`, `objects.githubusercontent.com`; `update-url`: its own host); no setting
  turns certificate checks off; `HTTPS_PROXY`/`ALL_PROXY`/`NO_PROXY` honoured. A check is one `GET` of GitHub's
  "latest release" (60 unauthenticated requests per hour per address are allowed; one a day is used) plus the
  manifest and its signature; the only header added is `User-Agent: haetty/<version>`. Logs never hold a URL's query.
- **When.** 30 s after the window opens, then once a day (two, four, eight days after failures), on the updater's own
  thread; never in a dev instance, a cargo build or a test run; off with `update-check = false`. A download starts
  only from the panel.
- **Install forms** (`haetty_update::layout`, shared with `install-stable.sh` through `haetty install-layout`):
  (a) a version folder and the link — a new read-only folder, `--version` of the new executable must name the
  release's commit, then the link switched atomically; older folders kept (`update-keep`, default 2, plus the
  rollback target and any version still running); (b) a single executable — the running file renamed to `<exe>.old`, the new one put in its place
  (restored on failure; the `.old` removed at the next start); (c) a dev instance or cargo build and (d) no write
  permission — nothing applied, the reason and the manual way shown.
- **Restart.** Installing changes nothing running: the window and the daemon keep their version. Restart now saves the
  tabs, closes the window like its close button (the sessions end; Claude Code tabs resume from the saved set), waits
  up to 30 s for the daemon's idle exit (it exits 10 s after its last session and window — no new daemon message), and
  starts the new version detached, also when the daemon still runs then: the new version says what keeps it. It does
  not wait for the daemon when the new version's protocol is this one's and something else keeps the daemon (sessions
  that are not this window's, `tailnet-listen`); it then waits up to 15 s for the programs of this window's own
  sessions to end, so that the new window does not resume a conversation whose Claude Code still runs. The new window
  uses the running daemon; its log names the build that daemon still is, and the Updates group shows a Daemon row with
  that build and what keeps the daemon (the row is there only then). With nothing else keeping it the wait for the
  daemon stays, so that the new version starts a daemon of its own. Not restarted: the new version starts with the
  next start after the daemon's idle exit. A new window that the daemon of another version refuses (protocol mismatch)
  says so and ends nothing: which daemon it is (the other installed versions are asked, newest first, through their
  own `status --json`, a subcommand and no window start; the daemon's version is the folder of its process's program,
  and where that cannot be read the text names only the version that could talk to it), what keeps it (sessions in
  windows, sessions without a window, `tailnet-listen` when it is on in the settings: a daemon since 0.10.0 then does
  not exit by itself, also where it cannot listen), and whether this start was counted.
- **Start guard.** An install writes `update/pending` in the state folder. The new version's first start as a window
  is counted there together with its process (`by=PID:START`, after the three lines that older versions read) and is
  confirmed after 20 s up. A later start of that version while the counted process still runs (the same PID and start
  time, not ended, a haetty program) is neither counted nor rolled back and writes nothing: the second window of a
  saved set, a tab moved to a new window, haetty started once more. It confirms the update like the first, once its
  own window has had its daemon for 20 s. A start that finds the counted process gone and the update unconfirmed rolls
  the link back and starts the version before, which shows why in the panel; so does a start that finds no record of
  the process or one it cannot read. A start that fails with an error (fonts, the window, the renderer, a connection
  error other than the refusal below) gives its record up before its message is shown and keeps its count, so the next
  start rolls back although that message may still be open. The count also carries its time (`at=`, seconds): more
  than 120 s after it, or with a time that lies ahead of the clock, a start is no longer beside the counted one and
  rolls back. So a start that hangs (a daemon that never answers; its window stays empty) holds the rollback off for
  two minutes and not for good; starts in those two minutes wait like the first. A start beside the counted one
  confirms after its own 20 s also when the counted process has ended meanwhile: the version has then run for 20 s.
  Restart now also watches the started process for 20 s and rolls back if it ends. Roll back in the panel points the
  link at the version before and restarts the same way. One end of a start is no failure of the new version: the
  daemon of another version refused its protocol. That start is taken back from the count (`starts` goes down by one;
  its record stays) and writes the `up` mark although no window came up, so the window that pressed Restart now, of
  any version since 0.11.0, does not roll back either. The mark therefore means "this start was no failure of the new
  version", not only "its window came up". A second end is the caller's mistake and no failure of the version: this
  call's command line named a program (`haetty PROGRAM ...`; a mistyped subcommand or `haetty list --help` is that
  too, and `haetty ssh HOST` names `ssh`), the daemon answered that it could not start it, and the window finds no
  such program with the daemon's own lookup (Windows; where it cannot be sure, and on other platforms, the start
  counts). That start is taken back from the count as well, and the window ends with exit code 1 as before. The test
  is those three facts and nothing wider: a named program that exists and cannot be started counts, a first tab that
  fails with the default shell or with the config file's program counts, and so does
  a named program that started and ended within 20 s. Nothing else writes the mark early or takes a start back: a
  start that ends before it reaches the daemon, on any other connection error, or within 20 s after its window came
  up counts as before. When the count or the mark cannot be written, the text says that a rollback may follow, and
  does not say that nothing was rolled back.
