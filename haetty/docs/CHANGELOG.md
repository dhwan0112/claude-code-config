# Changelog

## After 0.14.0, on `windows/2027-01-01-deliver-rules`, not on `main` yet: a message waits when its claude is gone

**Fixed: a message for a tab is no longer pasted into the shell after the `claude` in that tab ended.** It concerns a
shell tab in which you started `claude` yourself; a tab whose program is `claude` closes with it, as before.
- A waiting message is pasted only while that claude is seen running, and only after it finished a turn. When the claude
  ended, even without telling haetty, the message stays queued and nothing is typed into the shell. After about four
  seconds the window shows no claude in that tab.
- "Message the worker" and "Paste" from the palette in those seconds: the window says "not sent: claude is not running
  in that tab". The paste key works as before. After those seconds "Message the worker" says "not now: claude is not
  running in that tab, or has not reported to haetty yet" (it said only "the worker has not reported to haetty yet").
- A `claude` started again in the same tab gets the queued messages after its first finished turn. It is not judged by
  the permission mode of the one before, and `/clear` and `/resume` do not interrupt delivery.
- Linux: while the claude is stopped with Ctrl+Z, or not in front of its terminal, its messages wait.
- `haetty events` has a new line kind, `message_waits`, with the reason a message cannot go in yet.
- Linux: a `claude` inside a tmux that you started in the tab gets its messages too. haetty gives the text to that
  pane through tmux itself, so it arrives whichever pane or window tmux shows and while tmux's own prompt or a menu is
  open; it waits while the pane is in copy mode or `synchronize-panes` is on. When tmux does not answer within 0.2
  seconds the message counts as delivered and is not sent a second time (`haetty events`: `via=tmux sure=no`).
- **A tab with two claudes gets no messages.** When a second `claude` is started in a tab while the first still lives
  (in another pane of its tmux, after Ctrl+Z, or in a window of its own from the tab's shell; Linux and Windows),
  messages for that tab wait and nothing is typed: haetty cannot tell which of the two ended its turn. After one of
  them ended, the other gets messages again only once it is started anew. A claude that another claude starts does
  not count. The window does not say so; `haetty events` has a `message_waits` line with `process_unknown`.
- **A claude in a window of its own gets no messages.** When `claude` is started from a tab into another terminal (a
  window of its own on Windows, a terminal emulator started from the tab's shell on Linux and macOS), its messages wait.
  The cost: a claude inside a program that makes a terminal of its own in the tab (`script`, `expect`, an editor's
  terminal) waits too, where it got its messages before. `haetty events`: `message_waits` with `other_terminal`.
  Windows: a claude started through a script or a second shell whose starter has ended (Git Bash does this) is still
  taken for one in the tab when Windows names the tab's console host as its own; one on a console of its own waits,
  also when its starter has ended, and so does one that Windows says has no console.
- **A claude started for one printed answer gets no messages**, also when its short options are written together:
  they wait. `haetty events`: `message_waits` with `print_mode`. And `claude -cp` and `claude -pc` are now started
  like `claude -p`: as they are, without haetty's hooks and status line, so the window shows no claude for them.
- Limits: a `claude` inside a tmux that was started outside the tab and only attached there gets no messages (they
  wait); if the daemon was too busy to hear a claude start, that claude gets none until it is started again. macOS: a
  `claude` inside a tmux gets no messages (they wait), also in a tmux that was started in the tab. Linux and
  macOS: a `claude` whose starter has ended gets none either.

## 0.14.0 (2027-01-01, candidate): other agent programs, a remote desktop in a tab, tab widths, a task queue, IBM Plex, macOS

**Protocol 41** (`VERSION` in `crates/haetty-proto/src/wire.rs`; 0.13.0 speaks 34). **The number is the rule's**
(SELF-HOSTING "How often, and which number"): a protocol change ends the `0.13` line. This is `main` after
`haetty-v0.13.0`. Record `docs/history/2027-01-01-rel140.md`.

**Before you update:**
- A window or command of 0.14.0 and a daemon of 0.13.0 or older refuse each other, both ways. Update every machine whose
  daemon your windows reach, together with the windows.
- **You see it at once:** IBM Plex Mono is the default font where it is installed, and each tab is as wide as its name
  needs. A `font-family` you wrote is used as before.
- **Changed meaning:** `sidebar = hide` now only says that a window starts without the sidebar, and Ctrl+Shift+S shows it
  beside the terminal. `settings-button = always` keeps a row for the ⚙. On Windows `copy-on-select = true` copies to
  the clipboard.
- Off until you turn them on: `programs`, `orch`, `git-strip`, `sidebar-panel`, `desktop-input`, `program-colour`.
- `haetty sudo` asks and does not run a command yet.
- **Back to 0.13.0:** its daemon must start anew too. Tab sets open there without widths, agent programs and the sidebar
  per tab; the new settings are named as unknown and skipped.

**Windows: partly verified** (one PC, Windows 11, at `0790fd29`, whose product code is this version's but for the version
number): fmt and clippy of the whole workspace with exit code 0; unit tests 2512 passed, 0 failed, 23 ignored; daemon
test files 83 passed, 0 failed; gui test files 170 passed, 0 failed, 2 ignored; `reference_frames` compared (Cascadia
Mono, no skip): 163 scenes identical, 0 different; the eleven static checkers exit code 0; release builds of the two
programs and the update pair; twelve window scripts in quiet mode on a desktop of their own, 288 checks passed, 0
failed. **Not run on Windows:** `select`, `inline-diff`, `keypad`, `tabs`, `settings`, `soak`, `themes`, the
real-claude, remote, ssh and tailscale scripts, `bridge`, `ide`, an installed build, the in-app update applied for
real, the hour-long run.

**macOS: no release file.** It builds from source; 18 tests of `haetty sudo`'s test tools fail there, as the macOS
session reported.

### Which tabs have the sidebar, and a ⚙ that stays

**Changed: with `sidebar = hide`, Ctrl+Shift+S (⇧⌘S) shows the sidebar beside the terminal**, which takes the smaller
width, and no longer over it. `hide` now means that a window starts without the sidebar. A window narrower than
`sidebar-min-cols` has it over the terminal as before. With `sidebar-fold-empty = on` the key does the same in a folded tab.

**New: choose the tabs that have the sidebar** (settings, Sidebar; all on by default): by program with
`sidebar-on-claude`, `-agy`, `-opencode`, `-codex`, `-grok`, `-shell`, and one by one with `sidebar-key = tab`. A tab's
program is looked at when you switch to the tab, not when it starts. In a split window all tabs have the width of the
active one.

**Changed: `settings-button = always` shows the ⚙ all the time**, on a row of its own at the bottom of tabs without a
status row. Before, it showed only while the pointer was in the window. The default, `auto`, is as before.

### A Bash command's edits side by side

**Edit blocks of files that a Bash command changed are now side by side too.** Claude Code draws them like its own
edits, but does not report them through its hooks, so haetty left them one above the other. haetty now takes such an
edit from the tab's own transcript file, and only that. The block can change its shape a moment after it appears. In a
remote tab, and for edits that Claude Code did not record, it stays as drawn. README "Edit blocks side by side".

### Shortcuts with the Command key on macOS

**New, macOS only:** haetty has the Mac's shortcuts (⌘T, ⌘W, ⌘C, ⌘V, ⌘1 … ⌘9, ⌘D, ⌘,; README "Command keys on macOS").
`mac-keys = control`, also in the settings under Terminal, brings the Ctrl+Shift keys of Linux and Windows back.
`keybind` lines apply on top of either.

**New, with `programs = on`:** agy 1.6.7 is recognised from its own OSC 7501 report (`app=antigravity`), so an agy tab
shows its name and state and comes back on its conversation without hook lines in agy's config. A tab is now wide
enough for the program's short name and for the waiting mark beside it
(in a full bar the other tabs get narrower), also when the program starts later in a tab that was open. The short name
is left out when the tab's name is the same word. Shared code; tried with a
real agy on macOS only. An agy turn shorter than five seconds gives no notice when the last
report before its end came this way, also with agy's hooks set up, where the hooks alone used to give one; an agy in WSL, on
another machine or started under another name is not recognised.

**Changed, all platforms:** a `keybind` line with an unknown action is reported and leaves the key as it was; it used to
take the key's default away. An OSC 7501 `clear` that names agy no longer clears an OpenCode mark. The time beside a
program's state goes on when a hook and OSC 7501 report the same state.

**Fixed, macOS:** a window closed while maximized came back smaller than its content, which cut off the sidebar and
the last lines; it now comes back maximized.

**Fixed, macOS:** with a Korean input source the letter shortcuts did nothing, and a Ctrl+letter could reach the program
as the Hangul on the key.

**Fixed, macOS:** an update would have taken the Linux file, failed its check and left that version in the list, where
"Roll back to" could choose it, after which haetty would not start. No release has a file for macOS: an update now says so and downloads
nothing.

**Fixed, macOS:** ⌘Q ended haetty without closing its tabs; it now does what the window's close button does.

### No console window from `orch slot run` and `mcp install`

**Fixed (Windows): in a tab, `haetty orch slot run R -- COMMAND` started COMMAND in a new console window**, also when
Claude Code ran it. `haetty mcp install` and `uninstall` did the same for `claude` when Enter came from a pipe or a file.
In a tab the program now runs on the tab's console; where there is no console with a window to share, it gets no window.
In a tab Ctrl+C now reaches haetty and the program at once; what they leave running is ended by the job as before.
Found by reading the code, not measured before the fix. Record `docs/history/2027-01-01-no-console-children.md`.

### Programs that stayed after a closed tab

No protocol change, no screen. Windows only. Record `docs/history/2027-01-01-close-ends-what-stayed.md`.
- **Fixed: a program that was just starting when its tab was closed stayed for good, without a window.** It is now ended
  once 6 s have gone by in which nothing on that tab finished. Windows still gives each program its own time to finish.
- **What a program starts while it finishes (a clean-up, a hook at the end of a session) has those 6 s too.** Such a
  program missed the close as well; before, it ran to its own end. One with a window of its own, or without a console, is
  left alone.

### The long Windows runs write to `C:\haetty-night`

Scripts only. `tools\overnight-soak.ps1` and `tools\windows-catchup.ps1` keep their output in
`%SystemDrive%\haetty-night\haetty-overnight` and `...\haetty-catchup` by default, not in `%PUBLIC%`, and refuse an
`-OutDir` in `%SystemDrive%\Users` or `%PUBLIC%`. Old output stays where it is. Record
`docs/history/2027-01-01-night-out-dir.md`.

### A password store and `haetty sudo` (stages KC1, KC2; protocol 41)

**New, Windows only: the password store** (design/22, stage KC1,
the person 2026-12-26).
- Settings → Advanced: "Make the store", "Add a password" and "Delete the store". sudo and ssh passwords and key
  passphrases are kept in one encrypted file. It opens only with the YubiKey's PIN and touch, through Windows' own
  security window.
- Nothing is filled into sudo or ssh yet; that comes in KC2 and KC4.
- On Linux and the Mac the row says "not on this system yet".

**New, Windows only: `haetty sudo`, which asks and does not run yet**
(design/22, stage KC2, the person 2026-12-27; protocol 41).
- `haetty sudo [--host HOST] -- COMMAND WORDS…` asks the window that shows the tab to run one command with sudo on a
  host. The request carries no password and gets none back.
- The window shows the command on the tab's bottom line, word for word as it would run:
  `sudo on HOST as USER: COMMAND · touch the key to run · Esc: refuse`. No key of the keyboard confirms. After half a
  second Windows' security-key window opens; Esc refuses; without an answer the request is refused after 2 minutes.
- Nothing hides that line: its colours are the theme's, whatever colours the tab's program sets; the cursor and a
  Hangul syllable being composed on its rows are not drawn until it is gone; a remote desktop in a pane beside or
  below the tab gives up the line's rows; a desktop tab never shows a line.
- In this version the request ends after the key's answer with `haetty sudo: refused: the run is not opened yet`.
  No command is run: the way from the window to the remote sudo is still under review (design/22 §22.13).
- A host needs a stored item `sudo USER@HOST` (Settings, the password store of KC1). Without one that fits, the
  request is refused at once, and the tab's bottom line says why in one dim row until the next key.
- A sudo or ssh item is now bound to its host's key (Windows). Adding one asks the host for its key and shows the
  fingerprint to compare before the YubiKey's touch; `b` on a stored item binds it. The name is `USER@HOST` or
  `USER@HOST:PORT`, with the name or address ssh is given: a short name from `~/.ssh/config` does not work.
- The store file is version 2 after its next save. An older haetty does not open it and leaves it as it is. Items
  stored before read `stored · not bound`, and a request for one is refused until it is bound.
- A request that is refused before the touch for a cause in the password store reads the same to the program that
  asked, whatever the cause: `the request cannot be confirmed in this window`. Six causes that do not depend on
  the store are told as they are: a malformed request, a window that is not on Windows, a machine without the
  system's ssh, another request already waiting, a tab of this machine without `--host`, a host that is set as a
  Windows host.
- The window shows the person the cause of a refusal before the touch: one dim sentence in the place of the
  confirmation line, in the tab that asked (`no sudo password is stored for HOST`, `no host key is stored for HOST
  yet` and so on). It asks nothing and the next key takes it away. Where the sentence does not fit the window it is
  shown without the host's name (`… for that host`), never cut.
- A name with `+`, `~`, `=` or a letter outside ASCII cannot be bound to a host key: remove the item and add it
  again under a plain name.
- `haetty sudo` can end with `failed`: the host was tried after the touch and could not be reached, gave no login,
  or showed another key than the stored one. Nothing was sent and nothing ran.
- Holding Esc down does one thing only: once an Esc was taken (it closed a panel, cleared a selection or refused a
  request), its repeats are dropped until it is let go. On `main` they do not reach the tab's program either, but they
  can close the next panel (by reading).
- Protocol 41: a haetty with this and a daemon of another version refuse each other, as with every protocol
  change.

### A slow first answer over the tailnet

No protocol change, no screen. Record `docs/history/2027-01-01-tsway-read-limit.md`.
- **The 3 s limit for a tailnet host's welcome can no longer cut the answer after it:** the first list of sessions has
  its own 5 s. Found by reading the code and shown with a planted delay; nobody has reported a lost connection.

### A remote host that stops answering holds the window less

**Fixed: while a connected remote host did not answer, the window took no keys for seconds, again and again, with
nothing done by the person** (seen in a real window; the cause found by reading). The sidebar's questions to every host
waited for another question's answer, also with a local tab in front, and the log of a remote tab was asked for on the
window's own thread. Both no longer wait. Opening a tab on such a host does not hold the window either: the tab says
`HOST: opening the tab` until the host answers or 10 seconds are over. When haetty is closed in that time, the window
closes at once and the process stays for up to 11 seconds, to close the session that the host was making. The Sessions
screen and the diff view can still wait. Record `docs/history/2026-12-31-remote-no-stall.md`.

### The old window after Restart now

**Fixed: after "Restart now" the old window stayed on the screen, frozen, until its process ended**: about 10 seconds
alone and then about 20 seconds beside the new window. It now goes at once. The new window comes as late as before,
about 10 seconds later in the measured case, and nothing is shown until then. Every other way of closing haetty hides
the window at once too. On Windows haetty also lets the new window come to the front, unless another program was used
in the meantime. Seen in a real window before the fix; the fix itself is not yet seen in one. Record
`docs/history/2027-01-01-close-hides-window.md`.

### A remote connection's ssh is ended by its process, not its number

**Fixed (Linux, macOS):** when a remote connection failed or was lost, haetty sent an end signal to the number of its ssh
after that ssh had ended and been waited for. Another program could have that number by then. haetty now ends the
process it holds, and does nothing when it has ended. Found by reading; no case of it is known.

### "Add a server" waits for the shell's prompt (Linux)

**Fixed (Linux):** "Add a server…" typed its command as soon as the tab was open. When zsh then showed its first-run
screen (a home without a `.zshrc`, and `claude-integration` or `shell-integration` off, or a shell with arguments), that
screen took the letters as its answers. haetty now waits until zsh, bash or fish is at its prompt. If zsh shows none
within 5 seconds, nothing is typed and the status row shows the command for 15 seconds. Leave the first-run screen
within the 5 seconds and the command is typed. Other shells, and Windows, are as before.

**Known:** in a bash with `set enable-bracketed-paste off` in `.inputrc`, the command is typed 5 seconds later than
before, since that bash never tells its prompt.

### A long copy in a remote tab, and tabs of two hosts

**Fixed: in a remote tab a selection longer than the screen was not copied** (found by reading): the rows beyond the
screen were asked of this computer's daemon, which does not have that session. They now come from the tab's own host.
Such a copy takes at most 30 seconds, and takes no rows from the host that it did not ask for. When nothing is copied
(the host is not connected, the connection is lost, no answer in time, the host no longer has the rows), haetty says so
and leaves the clipboard alone. When only some of the rows are left, in any tab, those are copied and haetty says that it
is a part.

**Fixed: two tabs whose hosts give the same session id were taken for one** (found by reading; it happens when one
computer is open under two host names): a selection in the second tab was treated as the first one's, the tools read
for one tab went to the other, and a click on a worker in the sidebar opened the first. The Connections screen also took
an answer from another host when only the folder had the same name. Record `docs/history/2026-12-31-tab-by-host.md`.

### The Git screen with `core.autocrlf=true`

Git for Windows sets `core.autocrlf=true` unless you choose otherwise when you install it. With it:

- **Fixed:** one hunk of a file with CRLF line ends can be staged. It was always refused with "CRLF in the file: stage
  the whole file: Space", although git stores such a file with LF anyway. Where git would store the CRLF
  (`core.autocrlf=false`), where the index holds CRLF, and where your `core.safecrlf=true` makes git refuse such a file, it
  is still refused.
- **Fixed:** a merge, a rebase or another git command that is refused shows git's reason. If git first warned about line
  ends ("LF will be replaced by CRLF"), only that warning was shown.

### A command that nobody can see ends without a message box (Windows)

**Fixed, Windows release builds:** a haetty command without a console and with no output redirected shows what it has to
say in a message box. In a scheduled task that runs whether you are logged on or not, or in a service, nobody can see or
close that box, and the command never ended, not even after a success. It now ends there with its exit code, and the log
file says so if `HAETTY_LOG_FILE` names one. A task that runs only when you are logged on still shows the box; redirect
its output to a file to avoid it. Tested on a hidden window station, not with a real task or service.

### An ssh that cannot ask ends with the reason (Windows)

**Fixed, Windows:** `haetty task new`, `handoff` and `wait worker` with `--host`, started where no terminal is (a hook,
an MCP server, Claude Code's tools, a brief through a pipe), waited for ever when `ssh` wanted a password, a passphrase
or a yes to a new host key: it asked in a console nobody sees. Now `ssh` gets `BatchMode` there and ends, and haetty
says what to do: a key in ssh-agent, the shell of a haetty tab, or `ssh HOST` once in a tab. The same for `remote
install` with its input handed over and its output redirected. A jump host's `ssh` can still ask there, so the first
`ssh` of each command ends after 60 seconds, and for `wait worker` when `--timeout` is over. In a tab `ssh` asks as
before. If `SSH_ASKPASS` is set with `SSH_ASKPASS_REQUIRE=force`, or `prefer` and `DISPLAY`, your own dialog is still
used. When `ssh` could not ask and there is no console and no output at all (a scheduled task), the command ends without a
message box, and the log file says so if `HAETTY_LOG_FILE` names one.

**Changed:** a host that only takes a password can be used with these commands from a tab only; without a terminal they
waited for ever before. A remote link that stops at the host key says "the host key changed" when it did, and else "the
host key is not the known one, or not known yet" (also on Linux; nothing else changes there). A changed key was named
like an unknown one before.

### A start that stops midway keeps the tab set

**Fixed: a window whose start ended after some of its tabs came back with only those tabs, and the start after that
had no copy of the others** (record `docs/history/2026-12-31-startup-tabset.md`). In 0.11.0, 0.12.2 and 0.13.0 too.
No protocol change; the files of a tab set are as they were.
- A window wrote the tab set `last` each time a tab opened, also while it restored the tabs of the run before. A
  start that ended at the third of twelve tabs (a kill, a crash, the power) left three rows; the next start restored
  three and copied those three over `previous`.
- **Now a window writes nothing while its start runs.** The one save of a start is at its end; until then the files
  hold the rows of the run before. After the start, every opened, closed, renamed or moved tab is saved as before.
- **A tab that cannot open is kept**: a row whose folder is gone, whose program does not start or whose host is no
  longer set up goes to the closed tabs (the first on top), and the hint place says `N tab(s) did not open: kept
  under "Reopen a closed tab"`. Before, it was passed over with a line in the log and was gone after the next start.
  A row passed over because its conversation is already open is not one of these. The list holds 20.
- **A daemon lost while the tabs open changes no file**: no save, no row to the closed tabs; the next start has the
  whole set of the run before. Before, the tabs that had opened were saved as the set.
- **A daemon that stops answering while the tabs open**: the window saves nothing and says so in the hint place for
  as long as that lasts; when the daemon answers again (asked every 10 s, and once when the window is closed) the
  start ends then: the rows that did not open go to the closed tabs and the window saves from there on. The same
  when the closed tabs cannot be written: no save until they can.
- **Fixed: a session list that did not come at the start was read as "no sessions"** (in 0.11.0 to 0.13.0 too): a
  running Claude Code tab could leave the set without a word and a shell tab could open twice. The window now asks
  twice; without a list it opens nothing, changes no file, and ends as it does for a daemon that is lost, so the
  next start has the whole set.
- A tab whose session ended just before the window took it back is kept in the closed tabs; before, it was in no
  list. The hint says `the first 20 kept` when more rows failed than the list holds.
- A saved window that cannot start as a window of its own, whose tabs open in the first window, leaves the set only
  after the first window has saved them.
- After a start that was cut, the daemon still runs the sessions that start had opened; the next start gives each to
  its row and opens the rest. Four kinds of row can then show a tab twice (a Claude Code row without a transcript,
  a shell row whose conversation is not resumed, a row without a folder, a shell whose profile changes folder); the
  record names them. One tab more, never a row less.
- A window that is closed while its set could not be written yet comes back with all its tabs: the windows whose
  tabs it had taken over are closed with it. A save that another process's row refuses is said once, not every
  10 s.
- `scripts/e2e/windows/startup-tabset.ps1`, new: ends a window, ends the daemon, halts the daemon and lets it go
  on, each partway through a start; rows that cannot open; closed tabs that cannot be written, with the wait and
  with a close of the window; a first session list that does not come. 24 checks pass; on `1732a6e9` 16 of the first 20 fail. The record has the runs.
- A window that ends because its last tab was closed ends an unfinished start first, as a closed window does; a
  window of the set whose tabs opened in the first window leaves the set only after a save that succeeded.
- Known: when the daemon gives no session list at a start, the window closes after about 10 s with nothing on
  screen; the reason is in the log. The next start has the whole set.
- Not checked: Linux (the code is shared; no Linux run), a remote row, a saved window that does not start.

### A word that is no program does not roll an update back

**Fixed: a call like `haetty list --help` in the first 20 seconds after an update made the next start go back to the
version before** (record `docs/history/2026-12-31-start-by-word.md`). No protocol change. The command line changes
in three places, the first three points:
- **Changed (Windows): a first word that is neither a subcommand nor a program opens no window.** `haetty lisst`
  says `'lisst' is no haetty subcommand and no program of that name was found`, names a subcommand one or two
  letters away, and ends with exit code 2. On Linux and macOS the window opens and closes as before.
  The same for a whole path with a drive letter that leads to nothing (`haetty C:\tools\nosuch.exe`: `no program
  named 'C:\tools\nosuch.exe' was found`), and for a relative path with a folder part (`.\tools\nosuch.cmd`,
  `sub\nosuch`) when nothing is there under the folder the window is started in nor under your home folder, the two
  folders the first tab can start in. A path on another machine, `\x.exe` and `C:x` open the window as before, and
  a start that fails there is counted.
- **Changed (Windows): a program given as a relative path with a folder part is looked for from the folder its tab
  starts in.** It used to be looked for from the folder the daemon had been started in, whatever the tab's folder
  was, so `haetty .\tools\x.cmd` worked or failed depending on where the daemon had been started.
  **A start that only worked because the daemon's folder happened to hold the file no longer starts.** Cases to
  know, all with a relative program:
  - The first tab opens in your home folder when the window was not started from a terminal (`start-folder`
    `auto`), and always with `start-folder = home`. The program is then looked for under the home folder, not
    under the folder the window was started in: a shortcut's "Start in" folder, or, with `start-folder = home`,
    the folder you typed `haetty .\tools\x.cmd` in. Give the whole path there. Such a start that fails is counted.
  - A new tab of a window started with such a program looks for it again, from the active tab's folder (from the
    home folder with `new-tab-folder = home`), and fails where the file is not under that folder.
  - A `new-tab-program` given as a relative path is checked by the window in the window's own folder and started
    by the daemon from the tab's folder, so the fall-back to the default shell can miss: the tab fails to start
    where the window found the file, or the default shell opens where the tab's folder has the file.

  A bare name (the search path) and a whole path are found as before; `\x.exe` and `C:x` are still tried from the
  daemon's folder and drive.
- **New: `haetty help [SUBCOMMAND]` and `haetty version`.** A program called `help` or `version` is run with
  `haetty -- help`.
- **Changed: a first word that begins with `-` and is no option is an error** (`unknown option -x`, exit code 2); it
  used to be taken as a program's name.
- **Changed: one window that ends in the ordinary way before an update is confirmed no longer rolls the update
  back.** The first such end (the window closed, or the last tab's program ended with exit code 0, within 20 s) is
  forgiven once for an update; after a second quick end the next start goes back.
- A first word that is no subcommand is the program to run in the new window (`haetty [OPTIONS] [PROGRAM [ARGS...]]`),
  and what follows it are that program's arguments. A mistyped subcommand, `haetty list --help`, or a subcommand that
  only a newer version has is therefore a window start. No such program exists, the daemon answers `cannot start
  "list": ...`, and the start ends with exit code 1. That start was counted as a failed start of the new version.
- **Now a start that ends because the program named on this call's command line does not exist is taken back from
  the count** (Windows). It is the caller's mistake and says nothing about the version. The rule is three facts,
  narrow on purpose: this call named a program; the daemon answered that it could not start it; and the window, with
  the same lookup the daemon uses and the search path it sent, finds no such program itself. The third fact is
  there because the daemon gives that answer for every failure to start a tab's program (the console could not be
  made, the folder is gone), and a new version that can open no tab at all must stay counted, also when it is
  started as `haetty claude`.
- Where the window cannot be sure, the start is counted as before: on Linux and macOS (the lookup there was not read),
  for `\x.exe`, `C:x` and a path on another machine, for a relative path when one of the two folders has no drive
  letter or is not there or the file is under one of them, for `claude` and `haetty` (the daemon looks in one more folder, which holds those
  two), when the window has no search path of its own to send or that path has an entry that is no whole path (the
  daemon looks from its own folder there; an empty entry, as in a path that ends with `;`, is passed over), and when
  something of that name is there that is no plain file (a Store app's alias, a folder). A wrong guess on that side
  costs one more rollback, never a version that cannot be left.
- **Fixed: a new version that can open no tab was kept as good** (Windows; in 0.11.0 to 0.13.0 and on `main` too). A
  window whose first tab failed ended only at its next wake, which with nothing else going on was the update's
  20 s mark: it confirmed the update and then ended. Now the window ends in the same turn, and a window that is
  ending confirms nothing, so the start stays counted and the next start goes back.
- The line that joins the three facts has a test of its own; before, two of its arguments could be swapped with all
  tests passing.
- **What counts as before:** a first tab that fails with the default shell or with the program the config file names;
  every other error of a start; and a named program that did start and ended at once, so that the window closed
  within 20 seconds (`haetty true`; on Windows `haetty help`, because `help.exe` exists). That last case is not part
  of this change.
- A new version that cannot start a program which does exist is rolled back as before, however it is started.

### No session left behind by a late answer

**Fixed: a tab that could not be opened in 10 s could leave its session running with no tab** (record
`docs/history/2026-12-31-late-created.md`). No protocol change.
- A window waits 10 s for the daemon to make a session. A daemon that was slow or halted made it afterwards all the
  same, and the answer was dropped: the session ran on in the daemon, in no window. In a window that opened six
  tabs while its daemon was halted: six sessions for one tab before, one for one now.
- Now the window remembers what it stopped waiting for and closes such a session when its answer comes. An answer
  that comes just as the wait ends is taken as the answer.
- Known: the 64 newest are remembered; a window that has ended before the answer comes closes nothing.

### Tailnet links that misbehave (waiting item 38)

The person's answer of 2026-12-29 ("전부 승인", the coordinator's item 87: (a) to (c) as recommended; (d) stays as it
is; (c) the person's item 98 of the same day, a protected change of the listener). No protocol change, no screen.
Record `docs/history/2026-12-30-tailnet-link.md`.
- **A daemon that welcomes the window and closes at once is no longer tried every second:** the waits grow 1, 2, 4,
  8, 16, 30 s with each such drop, and start over after a link stayed up 10 s (or on Enter).
- **A tailnet client that stops reading is closed:** when the daemon's writes to it stay blocked for 60 s, the
  connection ends and its sessions run on for everyone else. Local clients and the ssh bridge are as before.
- **Turning `tailnet-listen` down closes what it no longer allows:** `off` closes every open tailnet connection ("the
  tailnet listener is off on this daemon"), `observe` closes Control connections and keeps Observe and View — also when
  the listener is not ready (`tailscaled` unreachable or no bound address). Local connections are untouched. Like
  `haetty tailnet deny`, this happens at the daemon's next re-read of its settings: up to 30 s after the file changes
  for an open connection, and up to about 60 s for one that was being made at that moment (it is closed at the re-read
  after). Once a live connection is refused, its further input is ignored at once and the socket is shut down within
  5 s even if the client does not read. On Windows this also holds for a client that sends nothing more: closing a
  socket does not wake a read that waits there, so the daemon cancels it (the 60 s write limit above gains the same).

### The tailnet listener and `tailnet-setup` on Windows (stage WTN)

No protocol change, no screen, no new crate in the binary. Records `docs/history/2026-12-18-windows-tailnet.md` and
`docs/history/2026-12-29-windows-tailnet-run.md`.
- **A Windows machine can be the remote side:** with `tailnet-listen` set its daemon asks the installed Tailscale over
  the named pipe `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled` the same two questions as over the
  Unix socket (`status`, `whois`) and applies the same admission rules (RULES #152, #153). It binds the tailnet
  addresses `status` names; no token, password or file is read. A pipe that does not answer in 2 s, answers with an
  error or closes is "not ready".
- **`haetty remote tailnet-setup` on Windows:** shows a Task Scheduler task that starts `haetty daemon` at this user's
  logon (no elevation, no password), on a bare Enter imports it with `schtasks /Create /XML` and starts it, then asks
  the same device question as on Linux. `--uninstall` shows and, on Enter, deletes that task (Windows; on Linux it names
  the two manual steps). The firewall and the Windows user are the person's steps, printed, never run.
- A connection of an allowed node that sends no greeting is closed after 5 s on Windows too.
- Known problems: tested with a fake tailscaled and a fake `schtasks` only; the real ones are the person's checks, listed
  in the second record. A dev instance's task starts through `cmd.exe`, which may flash a console.

### A remote tab whose program ended

**Fixed: when a remote tab's program ended with exit code 255, Enter opened a shell on this computer in its place, so
what you typed next ran here.** 255 is now an end like any other code: the tab stays with `[exited 255]`, or, when it is
the window's only tab, the window closes. It does not say "connection lost", and Devices no longer calls that host lost.

**Fixed: after a dropped connection came back, a remote tab whose program had already ended ran it again, a finished
`git pull` included.** The tab now shows the last screen and the exit code, also when the program ended during the drop.
A remote shell that was still running starts again only when the host no longer has its session, as before; a remote Pull
or Fetch tab never does, and like a local one it is not kept in the tab set.

**Fixed: a host that did not answer the question for its sessions within 5 seconds counted as a host without sessions**,
so opening a saved remote tab, or Enter on a refused one, could start a second program beside the running one. The tab
now says `HOST: no answer to the session list · Enter to retry`.

**Known:** the script of `ssh-host.NAME.command` can still run a second time when it ends during a drop and its session
is gone from the host's list before the connection is back (haetty opened a window on that host, or its daemon or the
machine started again). Record `docs/history/2026-12-31-reconnect-host.md`.

### Commands that ask are answered on Windows

**Fixed, Windows release builds:** `haetty remote install`, `haetty tailnet allow` and `deny` show their plan and take
the Enter in the shell of a haetty tab; there they were always cancelled. Started from a PowerShell or cmd outside
haetty, where the plan was not shown and no answer could be read, these and `haetty mcp install` refuse at once and
say so; an Enter handed over through a pipe no longer agrees to a plan that had nowhere to appear (no output, or
`> NUL`). A plan that goes to a file or a pipe is still agreed to that way, as on Linux. `haetty tailnet list` prints
there. The tabs that haetty opens for itself ("Enter installs" on a host, a transfer tried again, a task on another
host) show their output and take answers; they were empty. In a tab `ssh` can ask for a password for `haetty remote
install`, `remote check`, `transfer --ask`, `task new`, `handoff` and `wait worker` with `--host`; it asked in a
console nobody saw. `remote check` then waits for the answer; its limit of 30 seconds is only for a start without a
terminal. An Enter typed before a question is not taken as its answer.

Since when, read in the tags 0.11.0, 0.12.2 and 0.13.0: `remote install` to a Linux host and `mcp install` in all
three, `tailnet allow` and `deny` since 0.13.0; older versions were not read. `mcp install` was answered in a tab's
shell in all three.

**Changed (Windows release builds, outside a tab and without an input):** these commands end with 2, also where they had
nothing to ask: `tailnet allow NAME` for a name that is already allowed ended with 0. Without any console they end
without a message box. `haetty transfer --ask` stops at a question that nobody can answer there (exit 3, nothing
copied, no folder made); a transfer without a question runs as before.

**Known problems (Windows):**
- A password that `ssh` asks for in a shell outside haetty (`haetty transfer`, `haetty remote install` with an input
  handed over) is read from the same console as that shell, which does not wait. Run it in a tab.
- `haetty remote check` in a tab has no time limit any more: when the other side takes the connection and never
  answers, it waits until you end it.
- From a Windows PowerShell outside haetty, an Enter handed over through a pipe with `> $null` changes nothing, and no
  reason is shown.
- While the daemon is still another version than the window, or its console `haetty.exe` is missing, the tabs above
  stay empty as before.
- A release build has not been run with this yet; a debug build linked as a windowed program was.

### Ctrl+C ends a program in a tab (Windows)

**Fixed: in a cmd or PowerShell tab Ctrl+C did not end a running program** (`ping -t`, a build, a server). haetty's
daemon was started with Windows' "ignore Ctrl+C" switched on, and every program of its tabs inherited that. In every
version with a daemon (read in 0.11.0, 0.12.2 and 0.13.0). A program that reads the key itself, such as Claude Code or
an editor, was not touched, and neither was Git Bash, which switches it off for what it starts.
- Only tabs of a daemon started by the new version have the fix: a daemon that is running already keeps the old state,
  and its tabs with it, until it ends.
- cmd now asks "Terminate batch job (Y/N)?" after Ctrl+C in a batch file, as in any other terminal.
- A program started with `start /b` in cmd still does not end with Ctrl+C: cmd itself switches it off for that program
  (`start /?` says so).
- Known: haetty has no key that sends Ctrl+Break to a tab.
- Record `docs/history/2026-12-31-tab-ctrl-c.md`.

### Old versions are removed only when nothing runs them

**Fixed: three gaps in how an update switches and removes version folders** (item 139, found by reading; in 0.13.0 and
before). Installs with version folders only. Record `docs/history/2026-12-31-update-layout.md`.
- **A version that still runs is no longer removed.** After several updates the clean-up could delete the folder of a
  version whose daemon or window was still running: on Linux its new sessions then had no Claude Code integration, on
  Windows part of the folder went and the rest still counted as an installed version. It now stays whole and goes with
  a later update.
- **Windows: a switch that fails leaves `current` on the version before.** `current` was removed before the new one was
  in place, so a refused rename left none, and a second try in the same window was refused as well.
- **The version a failed update goes back to is no longer removed** by the install that names it, nor by
  `haetty install-layout prune` typed by hand.

**Known problem, not changed:** when a switch fails on Windows and putting the old `current` back fails as well, there
is no `current` (only `current.old.PID`) and haetty does not repair it. By hand, in the versions folder:
`<version>\haetty.exe install-layout activate <version> --opt <versions folder>`.

### A restored tab continues its agy conversation

**New, with `programs = on`: a tab that comes back continues agy's conversation**, as a Claude Code tab does (the
person 2026-12-31). It holds wherever a saved tab is opened again: the tabs restored at the start, after an update
and after the window is started again, "Reopen a closed tab" and a tab set.
- A tab whose program is `agy` starts as `agy ARGS --continue`: the arguments it was started with, without an earlier
  `-c` or `--continue`, without `--new-project` and without its first
  prompt (`-i`, `--prompt-interactive` and the word after it, unless that word starts with `-`), which is not sent
  again. An agy started for one prompt (`-p`, `--print`,
  `--prompt`) is started as it was.
- A conversation you named yourself (`--conversation ID`, `-r ID`, `--resume ID`, with an id of letters, digits,
  `-` and `_`) stays in the tab's arguments as you gave it, and nothing is added to it: the tab comes back on that
  conversation, whether haetty saw agy in it or not.
- With `programs = on` a tab whose program is `agy` is saved without `-c` and `--continue`, as a Claude Code tab is
  saved without its own: haetty adds `--continue` again when it saw agy in the tab, and a tab in which it did not
  starts agy without it. With `programs = off` the tab's arguments are saved as they are.
- A shell tab in which agy ran gets the shell and the line `agy --continue` typed into it, with
  `restore-claude = resume` (the default); `restore-claude = shell` opens the shell only. The line carries no other
  argument, so a restore never brings back `--dangerously-skip-permissions` or a mode.
- It applies only to a tab in which haetty saw agy running through agy's hooks when the tab was saved; the tabs are
  saved when agy starts or ends in one. A tab in which another agent program (Codex, OpenCode) reported during the
  same run is not continued: the hooks do not say which started which. With
  `programs = off`, without the hook lines, for a tab on another machine and for an agy that had ended, a tab opens
  as before.
- Known limit: `--continue` is "the most recent conversation" in agy's own words, and its help does not say whether
  that is the most recent in the folder or of all. Two agy tabs of one folder continue the same conversation. The
  conversation's id is not used yet: it reaches the daemon in agy's hooks but not the window. Without the id two
  more things cannot be told: a tab set saved while agy ran and opened while that agy is still open starts a second
  agy on the same conversation (a Claude Code conversation that is already open is skipped), and an agy that a
  script started in a shell tab and that still runs when the tab is saved is taken for yours, so the shell gets
  `agy --continue`.
- The tab set file has one more column after the width (`agy` or empty); an older haetty ignores it. The file's
  first line, a `#` comment that names the columns, names the new one also with `programs = off`; readers skip it.
- Not checked with a real agy: no session runs agy. The person's check is in `docs/person-checks.md`.

### A saved tab keeps its program's own arguments

**Fixed: a tab whose program is not Claude Code lost some of its arguments when it was saved**: `-c`, `--continue`,
`-r WORD`, `--resume WORD` and `--resume=WORD`. A tab opened as `bash -c "..."` or `pwsh -c ...` came back from a tab
set, from "Reopen a closed tab" or after a restart as `bash "..."`. These are Claude Code's requests to continue or
resume a conversation; they were taken out of every program's arguments (since 2026-11-05, in every release) and are
now taken out only when the tab's program is `claude`. A tab set saved before this keeps what it had lost.

- What you will see: a tab opened as `bash -c "COMMAND"` or `pwsh -c COMMAND` now runs COMMAND again when it comes
  back, as a tab of any other program runs its program again (`bash -lc` and `cmd /c` tabs already did). Before, the
  command did not run: the shell got it without `-c`.
- A tab on another machine with a POSIX shell is started there as `/bin/sh -c WORDS` and was saved without the `-c`
  in the same way; when its session on that machine was gone and had to be made again, the shell got WORDS as a
  file to run. Fixed by the same change.

### An update is not rolled back by a second window or by an older daemon's refusal

**Fixed: two ways in which an update rolled itself back although the new version was fine** (the person's request of
2026-12-31; record `docs/history/2026-12-31-update-start-count.md`). No protocol change.
- **A second start of the new version while its first window still runs** rolled back: the second window of a saved
  set (since 0.13.0, which starts those windows itself), a tab moved to a new window, or haetty started once more
  within 20 seconds. The first start is now counted with its process, and a start beside a running counted one is
  neither counted nor rolled back.
- **A start that the daemon of the version before refused** was counted as a failed one, so the next start went back.
  That happened when the daemon was still running at the restart, kept by a session in another window, a session
  without a window or `tailnet-listen` being on. That start is no longer counted. Its message names the version of the
  daemon that still runs, what keeps it, that nothing was ended and when to start again.
- **Restart now waits up to 30 seconds for the daemon** (it was 15). It does not wait for the daemon when the new
  version speaks the same protocol and something else keeps the daemon; it then waits up to 15 seconds for this
  window's own programs to end, the new window uses that daemon, and the Updates group shows a **Daemon** row with the
  build the daemon still is and what keeps it. The Updates group's **Still running** row and the first press of
  Restart now also name `tailnet-listen` when it is on: the daemon does not exit by itself then.
- A new version that really cannot start is rolled back as before: at the next start after its counted start has ended
  unconfirmed, already while its error message is still open, and two minutes after a first start that never came up
  and never ended.
- **A rollback that fails is told** (found by reading; it was silent), after "Restart now" and at the start of a new
  version that did not stay up: the reason goes to the log, and the note in the settings panel says that it failed and
  which row below it goes back by hand, without a path of this computer. The note's label is now "Last update"; it was
  "Rolled back", also when the rollback had failed. A failed rollback by hand no longer shows a path either, and a single
  executable rolled back by hand is not put back once more when that version ends at its start. Record
  `docs/history/2026-12-31-rollback-failure.md`.
- This reaches you when the new version has this change, also from 0.11.0. For an update to 0.13.0 or older, the README's
  "Updating from 0.11.0, 0.12.x or 0.13.0" has the order by hand.

**Known problems, not changed:**
- A first start that ends within 20 seconds for another reason still counts as a failed one, and the start after it
  rolls back: a command line with a word that is no subcommand (it is a window start that ends at once), or the only
  window closed by the person within 20 seconds. Neither does harm when it comes after a first window of the new
  version that still runs.
- A new version that hangs at its start (a daemon that never answers; its window stays empty): starts in the two minutes
  after the first one wait in the same way; a start after that rolls back. Before this change the second start rolled
  back at once.
- With `tailnet-listen` on, an update to another protocol cannot start until the setting is `off`; haetty says so and
  does not change it.

**Windows: checked** by unit tests in test installs. **Linux: not compiled, not run.** An update between two real
versions was not seen.

### Backspace inside a Hangul syllable (Windows)

**Fixed: a key the IME took was also sent to the program** (the person's report of 2026-12-29: "백스페이스도 조금 이상함
입력창에서"; asked whether one Backspace in the syllable being composed takes a jamo off it and also deletes the
character before it: "정확히그 증상"). On Windows a key press that the IME uses for itself reaches the window marked as
such and without text; haetty held back only keys with text during a composition, so it sent the Backspace on to the
program as well. A key press with that mark is no longer sent to the tab's program; Enter, Tab and Escape with the mark
are held back the same way, and one with Ctrl or Super held is sent as before. Measured with posted key messages; that the Microsoft Korean IME marks its Backspace this
way is read from Windows' and winit's behaviour and is the person's to confirm on the fixed build. The same since
0.11.0 at least (by reading). Linux gives no such key (by reading). Record `docs/history/2026-12-29-ime-process-key.md`.

### On Windows the window comes back after a rollback

**Fixed: when a new version did not stay up for 20 seconds, haetty went back to the version before it and then opened no
window** (Windows, installs with version folders; item 115, found by reading). It tried to start the folder `current`;
it now starts `current\haetty.exe`. A program that cannot be started is written to the log and haetty ends with 1, not
0. Record `docs/history/2026-12-29-rollback-start.md`.

### An old taskbar pin opens the newest version

Windows only (item 106; the person's 0.11.0 pin). Record `docs/history/2026-12-29-taskbar-current.md`.
- A haetty started from an older version's folder starts `current\haetty.exe` in its place. Not after a rollback, from
  a terminal, from another haetty window, or while a daemon runs, or may run, that the older version can
  use (a session left without a window keeps one up).
- A window tells Windows to pin `current\haetty.exe`, not the running version's folder.
- Pins of 0.13.0 and older versions are corrected by hand once: README, "A pin that opens an old version".

### `haetty remote install` to a Windows host

No protocol change, no screen, no protected file. Design `design/14-remote-daemon.md` §14.15; record
`docs/history/2026-12-29-remote-install-win.md` (decision 7 reopened on 2026-12-29, the person's answers W1 to W4).

**New: a Windows host as a `remote install` target.**
- For a host with Windows' own OpenSSH and `ssh-host.NAME.shell = cmd` or `powershell` (and, as for every install,
  `ssh-host.NAME.daemon = yes`): Windows 10 1809 or later on x86_64. The release's signed `x86_64-windows` zip goes
  into `%LOCALAPPDATA%\Programs\haetty\<version>-<commit>\` (read-only files, `INSTALLED`), the layout the in-app
  updater and the bridge already use; `current` is set only when there is none, or with `--activate`.
- Each step is one `powershell -EncodedCommand` line, so it works whether that OpenSSH runs commands through `cmd.exe`
  or PowerShell; the files go through standard input and their sha256 is checked here.
- Nothing is elevated, started, registered or stopped there, and `PATH`, the Start menu and the registry stay as
  they are. The plan says what a daemon started over ssh lacks (Windows credentials), and on an administrator
  account that it runs elevated.

- A rename on the host is tried again for 2 s when another program (an antivirus scan) holds the file, and a failed
  `--activate` swap puts the old `current` back. A PowerShell error that arrives as CLIXML is shown as its text.

**Changed.**
- With `shell = posix` on a host that answers like cmd or PowerShell (Windows PowerShell 5.1 included), the install
  stops and names the setting; any other failure of that probe but ssh's own names the setting as a possibility.
- A Windows answer to `uname -sm` (a POSIX sshd on Windows: MSYS, Cygwin) is refused as not served, no longer as
  "not yet (PW)".

Windows: the step scripts ran under Windows PowerShell 5.1 and PowerShell 7 on the Windows PC, and haetty's own ssh path
ran against a fake Windows host there (Git's sshd with cmd and PowerShell logins, code page 949 included); the record
has the numbers. Unverified: a host with Windows' own OpenSSH server, an administrator account, the daemon started
after an install, the UTF-8 line in a process with no console, and a cmd host set to `shell = posix` under code page
949, whose cmd error stays garbled (no script has started yet).

### Dispatch marks are not lost without a word

**Fixed: `haetty dispatch` no longer drops its marks silently** (the coordinator's item 105 of 2026-12-29). When the
state file `dispatch.json` could not be written (its lock busy for 3 s, or a write error), the run's "started" marks
were dropped and the exit code did not say so. It now prints `haetty dispatch: the dispatch marks were not saved: …`
on standard error and exits 1. A script sees the same standard output as before; only the exit code and that line
are new.
- The lock file `dispatch.lock` names its holder's process id: a lock left by a `haetty dispatch` stopped with
  Ctrl+C or a window that was killed is taken over at once instead of after 30 s. A lock of an older haetty keeps
  the 30 s rule, and old and new versions still wait for each other.
- In the window, "dispatch to HOST is on again" says `HOST: the dispatch marks are busy, try again` when the file
  was busy, instead of `HOST: no mark to lift`; `haetty hosts --dispatch-again HOST` says so and exits 1.

### A shell tab with a claude outside haetty's integration says so again

**Fixed (Linux):** the sidebar's line "claude is running without haetty's integration" and the tab's Claude mark never
came for a `claude` started in a shell tab past haetty's proxy. A window's tabs were attached without their shell's
process id, so the check had nothing to look at. A local tab now takes the id from the daemon's session list; a remote
tab still has none (the id belongs to the other machine). No protocol change. Windows needs the
same id for its own check.

**Changed with it (the person's item 103):** the window reads the foreground claude's command line before it says
anything. A claude whose arguments start with haetty's own `--settings` file is integrated and only waiting for its
first report: no line (before, the line showed for a moment at every start). A command the proxy leaves without
haetty's settings on purpose (`remote-control`, `mcp`, `update`, `-p` and the rest of the proxy's list) gets the dim
note "claude <command>: haetty's integration is left out for this command" and keeps a shell tab's look, instead of a
cause about `PATH` that was wrong for it. A tab made without the integration on purpose (the Connections, Git
and Hosts screens' command tabs) says nothing about a claude in it (the person's item 108); the shell that "Add a
server" opens is not one of them but an ordinary shell tab. Any other claude keeps the three lines. The command line is read on Linux; on Windows, where the proxy stays the parent of what it starts and the
window never looks under it, only a claude outside the proxy is seen, so integrated and bare ones get no line there.

### The window names an ignored config line; `on` and `off` for booleans

- A line of the config file that haetty ignores was only logged. The window now names it in the bottom row, without its
  value: `config line 12 ignored: claude-integration`, with others `· 2 more` (the person's DESIGN §2 change, item 107 of
  2026-12-29). It shows at the start, when the list of such lines has changed, at every "Reload config" and when the
  settings panel opens.
- Boolean settings also take `on` and `off`: `claude-integration = off` was ignored and left the integration on. Settings
  with their own words (`shell-integration = auto | off`) are unchanged.

### The panel's program view keeps its rate on Windows

**Fixed: on Windows a program view drew fewer frames than `panel-view.NAME.fps` asks for**, about 21 a second at 30 and
16 at 20: each wait for the next frame ended about 13 ms late. It now draws 29.7 at 30, 19.9 at 20 and 10.0 at 10. No
setting changes, and no system timer is raised. The window's CPU with an open program view goes from about 1.2 to 1.3 % of
one core at 10 (the default) and from 2.4 to 3.2 % at 30; folded, minimised and without the panel it stays as it was, and
so do the daemon's CPU and the time from a key to the screen.

### A panel program ended in its first moments no longer stays (Windows)

**Fixed (Windows): a panel program ended right after its start could stay behind for good**, with its console host,
also after the window had closed (seen 2026-12-29 on a build of `5b0ea439`: 2 of 16 when the panel was folded as the
start showed in the log, 1 of 24 when shown and folded at once, none of 304 folded 0.1 s later). Windows' pseudo
console ends the programs that are connected to it at the moment it closes; a program that is still connecting then
misses the close and nothing ends it. A panel program's console is now followed after its close: what still runs of
the program and of what it started 4 s later (the two waits of the end steps) is ended through the program's job. A
program that obeys the close ends as fast as before, and one that had ended by itself keeps what it started. What a
panel program started and left running is ended with it, a haetty daemon of another instance among it. Tabs are
unchanged: a tab closed in its first moments can still leave its program (measured 2026-12-07, not fixed then).
Record `docs/history/2026-12-29-panel-prog-end.md`.

### A Linux machine's desktop in a tab, view only (protocol 39)

**New: the desktop of a Linux machine in a tab, view only** (stage RD1, design/28; the person's decisions 62 to 65 of
2026-12-27, record `docs/history/2026-12-27-rd1.md`). With `ssh-host.NAME.desktop = yes` (file only, default `no`) the
Hosts screen has a `desktop` row under the host; Enter opens that machine's screen in a tab. No key and no mouse is
sent to it. The daemon there captures the screen itself (X11; Wayland through the screen-sharing portal, where the
person at that machine consents once) and sends changed tiles (lz4), moved areas and, for moving parts, JPEG. Only a
Control connection may open a desktop; View is refused (waiting item 89). At most two desktops per daemon.
- Protocol 39: 35 on its branch; programs' 37 reached `main` first and 38 was KC2's on its branch (now 41). 38 and older refuse it.
- Checks: `scripts/e2e/desktop.sh` joins `run-all.sh` (waiting item 90).
- Windows: a desktop tab against a Windows machine shows the daemon's refusal; the window side is unverified there.
- Input to that desktop (stage RD2, off by default, protocol 40, branch `haetty/rd2-r`) goes off, held keys released, when the sidebar, the docked diff, the transfer form, the workflow graph or an empty pane takes the keyboard.

### `claude remote-control` in a haetty tab (rcproxy)

**Fixed: `claude remote-control` stopped in a haetty tab** with "--settings before remote-control is not carried over" (the person's report from KDH02, 2026-12-26, branch `haetty/rcproxy`): haetty no longer puts its `--settings` before `remote-control` and its aliases `rc`, `remote`, `bridge`, nor before `accept-program`, `daemon`, `sandbox`, `project`, in a shell tab (the proxy) or in a tab started as `claude remote-control`; `claude --remote-control NAME` is a conversation and keeps haetty's settings.

### A faster Git screen after files' times change (candidate G6A)

When a local repository's status takes a second or more, the Git screen refreshes git's index once (`git update-index
-q --refresh`, the write a plain `git status` does), so the next reads stop re-hashing files whose content did not
change. Nothing visible changes; remote repositories are never written. Record `docs/history/2026-12-26-g6a.md`.

### A tray balloon on Windows when the window is unfocused (2026-12-19)

- When a tab starts waiting or asking while the window is not focused, Windows shows a balloon from a notification-area
  icon with the texts of the Linux notification (`<product> — <tab>`, "Claude Code is waiting for you" or "Claude Code
  asks you something"); the taskbar flash stays. The icon exists only while the balloon does: it is removed after 8 s,
  when the window is focused again and when haetty ends. `notifications = false` turns it off, as it does
  `notify-send`. No new crate (`windows-sys` features only; `Cargo.lock` is unchanged). The person decided on
  2026-12-19 (waiting 9 (a)). The notice of an agent program that ends its turn (`agy is waiting for you`) uses the
  same balloon. The text and the icon's lifetime are tested on Windows; the balloon itself can only be seen and is the
  person's check (`docs/history/2026-12-19-windows-choices.md`).

### Copy-on-select copies to the clipboard on Windows (2026-12-19)

- On Windows `copy-on-select = true` (the default) now copies a finished mouse selection to the clipboard; it copied
  nothing, because Windows has no primary selection. `clipboard` copies to the clipboard as before, `false` copies
  nothing until Ctrl+Shift+C. Linux is unchanged. The person decided on 2026-12-19 (C 9): to the clipboard, as on Linux.
  Each finished selection replaces what the clipboard holds. A middle click still pastes nothing on Windows. The
  decision is a pure function, tested on Windows too; test
  scripts keep their windows' clipboard in memory, so they never write the person's.

### `remote install` to a Windows host says what holds (2026-12-19)

- `haetty remote install HOST` to a Windows host (`uname` MINGW, MSYS, Cygwin, Windows) says
  `HOST: a Windows host is reached by the bridge only: nothing is installed`; it said `a Windows remote: not yet (PW)`,
  which read as if it were coming. The person decided on 2026-12-19 (C 7) that a Windows host stays bridge-only. The
  refusal is as before (before the plan, nothing copied). The person reopened C 7 on 2026-12-29, so this text
  may change again with the new design.

### A program started beside a remote tab's `ssh.exe` no longer keeps its link open (2026-12-19)

- Windows. `Console::start` makes the three ends of ssh's pipes inheritable for the moment between its `SetHandleInformation` and its `CreateProcessW`. A `std::process::Command` spawn on another thread of the window in that moment (a host probe, a link, the daemon start, another tab's bridge) got those ends too and kept the link's standard output and error from ending until it ended itself (measured 235 of 2,000 rounds with `examples/console_inherit.rs`). `Console::start` and the window's own starts (`Spawned::start_with`, the daemon start, the Hosts probes, links, new windows, the updater's start, git, `gh` and the shell search) now take one process-wide lock (`haetty_pty::starting`, `SpawnSerial::spawn_serial`) for that moment. Tested on Windows (`a_program_started_at_the_same_time_does_not_keep_the_link_open`, `a_console_start_waits_for_a_start_that_is_under_way`); a real remote tab is not. Unix: unchanged.

### `integration off` on Windows (2026-12-19)

- A `claude` that runs under a shell tab without haetty's integration (an absolute path, an alias, another `claude`
  first on PATH) now gets the sidebar line "claude is running without haetty's integration" and the session browser's
  state `integration off` on Windows too. On Windows the line means "a claude runs under this tab's shell", not "in
  front": a Toolhelp snapshot of the shell's descendants on a worker thread (nothing on the UI thread, no protocol
  change, no new crate), the image path through the same test as everywhere, the npm form by the command line of the
  `node`. haetty's own proxy and what it started never count. Not seen: a claude in another console window, in
  `wsl.exe` or over `ssh`, or below a process that has ended. Linux unchanged. The decision's tests
  pass on Windows, one of them on real processes. `sessions.ps1` passes
  (49 of 49, three times).
- With `claude-integration = false` that line gives "claude-integration is off" as the reason, not "PATH, an absolute
  path or an alias" (Linux and Windows).

### A queue of tasks, `haetty orch` (stage OQ1, off by default)

No protocol change, no screen. Records `docs/history/2026-12-25-orch.md` and design/27 (design/22 on its branch);
the open questions are waiting items 120 to 127.

**New: `haetty orch`, a queue that starts registered tasks in order** (the person's approval of 2026-12-25: only the
person's items start by themselves, built on `haetty/orch` and off by default).
- `haetty orch add|list|show|edit|cancel|skip|approve|accept|requeue|pause|resume|stop [--close]|decisions|status|
  run [--once]|wait|log [--follow]|slot run`: items with dependencies, slots and resources, a brake, and a runner
  `haetty orch run` in the foreground, one per machine, that looks every 2 s and starts an item with the code of
  `task new`. Every command but the runner's starts works while it is off.
- New settings, in your own config file only: **`orch`** (`off` / `on`, default `off`), `orch-active` (3),
  `orch-open` (6), `orch-per-hour` (12), `orch-max-attempts` (3), `orch-start-grace` (120 s) and `orch-resource.NAME`.
- A command run inside a Claude Code session acts at grade plan: its items wait for the person's
  `haetty orch approve qN --seen V`, and an item changed after its approval waits again. haetty answers no
  permission question or dialog for anyone and adds no permission flag.
- The queue lives in `<state>/orch/` (`queue.json`, a journal, `events.log`); a damaged middle journal line refuses
  every write until the person looks.

**Changed with the queue off too: `haetty task new` and the task lock.**
- A task lock whose holder has ended is taken over at once instead of after a minute.
- A task id whose `task/tN-*` branch or `tN-*` folder is left over is skipped (up to 100 ids).
- On Windows, a lock file being deleted while a new task is made is waited on as busy (up to 1 s), not refused
  (`windows/2026-12-27-tasks-lock`).
- An old lock that cannot be removed (a read-only folder) no longer spins: it ends in "another task is being made:
  try again" after the usual wait.

### The window layout's git strip and sidebar panel (stage LY)

No protocol change; both new settings are off by default, so no existing frame changes. Records
`docs/history/2026-12-25-ly.md`, design/25 and design/26 (proposed).

**New: a Workflow and To-do panel at the bottom of the sidebar** (stage LY2, the person's approval of design/25 and
DESIGN §2.1 of 2026-12-25; off by default; waiting item 42, answer (c)).
- New setting **`sidebar-panel`** (`off` / `on`, default `off`; with `off` every frame is as before). With `on` the
  bottom of the docked sidebar is a panel under a dim split row (`sidebar-panel-rows`, 14 rows by default, 5 at least):
  **Workflow** (the active tab's goal and steps, from its task list, to-do list or Workflow phases) or **To-do** (Claude
  Code's own list). A running Workflow's phases show `●`, `✓` and `✗` from the run's journal while the view is open.
  Ctrl+Shift+J goes to the next view, Ctrl+Shift+H folds or opens the panel in every tab, `+`/`-` with the sidebar focused
  or a drag of the split row change its height; a click on its title folds it. Under `auto` a tab's first frame decides
  once whether its panel is folded (nothing to show) or open; nothing else folds, opens or resizes it, and it never
  resizes a terminal. Views are registered with `panel-view.NAME.*` and `panel-view-order` in your own config file only.
- It reads the tab's transcript on a thread, only the new bytes, when the tab's Claude Code state changes, on a tab
  switch and on window focus; never on a timer; remote tabs say `remote: not shown`. Nothing of it is logged.
- A window too short for the sidebar and the panel makes the panel give up rows first (down to 5, then its title row
  alone). With the panel off too, a sidebar section that has a title but no room for a row keeps its title with a dim
  count, and Workers and Log keep their title while one fits.

**New: a git strip on the left of the window** (stage LY1, the person's approval of design/25 and DESIGN §2.1 of 2026-12-25;
off by default). Record `docs/history/2026-12-25-ly.md`.
- New setting **`git-strip`** (`off` / `auto`, default `off`; with `off` nothing changes). With `auto` a strip of the
  git log's graph of the active tab's repository runs down the left edge: 12 columns of graph, or 20 to 60 with the short
  id, subject and refs. Ctrl+Shift+B shows or hides it, Ctrl+Shift+[ selects the narrow width and Ctrl+Shift+] the wide
  one, a drag of its line sets the width (the outline moves, one resize on release); all are in the palette and
  rebindable, and while `git-strip = off` they only say so. Your choice is kept in the `ui` state file.
- It shows only while the chat keeps 80 columns (two panes side by side: 161) and the sidebar is docked or hidden by you,
  never while a narrow window undocked the sidebar; the diff dock has the room first. A commit, a new branch or tab
  output never resizes anything: the programs get one resize for each act of yours.
- It reads `git log` (read only, no network) when it appears, on a tab switch or pane focus change, when the tab's folder
  changes, when a Claude Code turn ends, on window focus, and at most once in 10 seconds; never while hidden, never on a
  timer. A click on a commit row opens the Git screen on that repository (the commit is not selected there yet).

### The states of other agent programs (protocol 37)

**New: the state of agy, OpenCode and Codex tabs** (the person 2026-12-27; protocol 37, after 35 and 36 kept for the remote-desktop stages; setting `programs`, default `off`).
- With `programs = on`, a tab running one of these programs shows its state (`working`, `waits`, `asks`, `done`,
  `error`): the short name (`agy`, `oc`, `cx`) dim before the tab's name in the tab bar, the `●` and `?` marks on the
  tabs not in front, a lead line in the sidebar (`codex · asks · 2m 10s`), a row in `haetty fleet`, its JSON (`program`)
  and the MCP `fleet` tool (asking rows are in "Waiting for you"), and `haetty wait event SESSION --stop|--permission`.
  New tabs answer OSC 7501's probe when it is on.
- agy: `haetty program-hook agy` is the command for agy's hooks (SessionStart, PreInvocation, PostInvocation,
  PreToolUse, PostToolUse, Stop), which you add to your project's `.agents/hooks.json` (or to the global
  `~/.gemini/config/hooks.json`) yourself (README, "Other agent programs"); haetty never writes it. agy has no hook for a permission question, so an agy tab never asks. `haetty
  program-hook PROGRAM [EVENT]` takes `agy` (printing `{}` on stdout, waiting item 105; one-release aliases `haetty
  hook --agy`, `haetty-headless program-hook`, `haetty-headless agy-hook`) and `codex`
  (printing nothing), always exits 0 and reports nothing unless `programs = on` (and for `agy`, no Claude Code child
  marker is set). OpenCode's OSC 7501 records (`app=opencode`) are stored for tabs that are not Claude Code tabs.
- The daemon keeps the state in `SessionInfo.program_mark` and `ScreenView.program_mark` (kept in the list for a
  window that attaches later) and sends `DaemonMsg::Program`; each change is a `program` line in the event log. It
  never touches Claude Code's state, its attention, its input hold or the delivery of messages (a program's
  `permission_mode` is not the tab's). Nothing is answered, sent or relayed to another program, and no login, token or
  password is read.
- Codex: `haetty program-hook codex` is the command for Codex's hooks (SessionStart to SessionEnd, 14 events), added
  by you to `~/.codex/hooks.json` (README). A permission request is `asks`; a failed model request in a turn makes that
  turn's Stop `error`, else `done`; Interrupt is `waits`; SessionEnd clears the state.
- A mark from hooks or from OpenCode's event stream now also ends when the program that set it is no longer running
  in the tab (agy has no end hook, a killed Codex sends no SessionEnd, OpenCode's stream can drop): while a tab has
  such a mark the daemon checks every 2 s the process names in that tab's own process tree and clears the mark after
  two checks in a row without it (the person, 2026-12-27, waiting item 108). No process environment is read.
- OpenCode: with `opencode-events = on` (file only, default off; `opencode-port`, 49374 or 28894 on Windows) the daemon
  reads OpenCode's event stream on 127.0.0.1 only, sends no password (a 401 stops it until the next start) and marks the
  one tab that runs `opencode` in the folder the event names. OSC 7501 keeps working without it.
- Order and scope: Codex's hooks run `async`, so a tool or model event that reaches haetty after the turn's `Stop` (same
  `turn_id`) no longer makes the tab work again, and a failed model request that arrives late still turns `done` into
  `error`; a Codex `SessionStart` after a compaction keeps the state. OpenCode's sub-sessions do not end or restart
  the tab's turn (their questions still show), a question (`form.created`) now asks, and the idle OpenCode sends after
  a turn keeps `done` or `error`. A program's hook never changes the bypass judgement of messages (also in a Claude tab)
  and stores no mark in a tab that runs Claude Code. With `programs = off` the daemon stores no mark whichever source
  reports, so Fleet and `haetty wait` agree with the tab bar; `opencode-events` also needs `programs = on`.
- Notifications for these tabs (the taskbar flash and `notify-send`): an agy tab whose turn ends (its mark goes from
  working to done, waits or error) gives "agy is waiting for you" while the window is not focused (the person, waiting
  item 106 (3)); Codex and OpenCode tabs give none.
- Program sidebar (the person 2026-12-27): a tab running agy, OpenCode, Codex or Grok gets one sidebar template: the
  header `codex · working · 2m 10s` (program, state, time in the state; no timer of its own), a `model` line (model and
  mode), the last five `commands` and five `files` (newest first, cut to the width) and the tab's Git branch and changed
  files from the reader haetty already runs for the folder. A field with no data is not drawn. OpenCode shows state,
  time and Git only; Grok and Cursor are recognised by name only. agy fills model, mode, commands and files from
  its hooks (the README's table "What the sidebar shows per program" lists every field read) and, for `--model`,
  `--effort`, `--mode` and `--dangerously-skip-permissions`, from the arguments of the tab's own `agy` process, read
  once per run of agy (an `--effort` that is not one of agy's levels is not shown; with `--mode` and
  `--dangerously-skip-permissions` both given, `dangerously-skip-permissions` is shown in either order: before, the
  mode alone was shown and the wider permission was hidden); Codex fills model (`model`), mode
  (`permission_mode`), commands (`tool_input.command` of the shell tool) and files (paths of the edit tools and
  `apply_patch`) from its hooks, kept in the daemon's memory per session (five of each), sent only to your own windows
  as `DaemonMsg::ProgramActivity` (appended last, protocol stays 37), dropped when the session ends or the mark clears,
  and never in `SessionInfo`, the event log, the daemon log, a state file, Fleet's host file or MCP.
- New setting `sidebar-fold-empty = off | on` (default `off`, applied at once): with `on` the sidebar of a program tab
  with no field at all folds so the terminal is wider; decided only when you switch to the tab or a window opens, never by
  an event in the tab you are in (DESIGN §2 "events never change the layout"; recorded as a §2 question).
- The sidebar's `Tools … connections` section reads Claude Code's own folders; it is now drawn only on Claude Code tabs
  and plain shells, and those folders are not read for an agy, OpenCode, Codex or Grok tab. README: the table "What the
  sidebar shows per program".
- Tab colour (the person 2026-12-27; setting `program-colour = off | dot | line`, default `off`, applied at once): a colour at the left of each tab names its program: orange Claude Code, blue agy, green Codex, violet OpenCode (candidate A; B magenta is in the table), white Grok and Cursor's CLI, a dark grey on a light theme. A shell tab has none. `dot` is a `•` before the tab number, `line` a 2 px bar at the tab's left edge that takes no width. The state marks and badges stay as they are and a narrow tab keeps the colour before its name is cut. A program is known by Claude Code's state, its program mark or its file name; the colours are one table (`programcolour.rs`), each at least 3:1 on its backgrounds (tested). With the setting off every tab bar is as before. The DESIGN §2 sentences about accent colours wait for the person.
- Tab names: a tab of agy, OpenCode, Codex or Grok whose title is empty, a shell's path or an `.exe` path is named `agy`, `opencode`, `codex` or `grok`; a title that is the absolute path of an `.exe` (or `...\X.exe - Y`, Windows PowerShell's title under agy 1.6.4 on 0.12.2 read `C:\WINDOWS\System3…`) now falls back to the program's name for every tab. The README gives agy's own `title` setting and a PowerShell `$PROFILE` wrapper as options of your own; haetty reads neither.

### IBM Plex as the default font, drawn marks (stage FP)

No protocol change. A changed default that you see, so under SELF-HOSTING "How often, and which number" the release
that carries it is a minor (`0.n.0`). Records
`docs/history/2026-12-25-fp.md`, `docs/history/2026-12-26-fp-draw.md`.

**Changed: IBM Plex Mono is the default font** (stage FP, the person's Q14 of 2026-12-24: "폰트는 항상 ibm plex계열로").
- With no `font-family` written, haetty uses IBM Plex Mono when it is installed, on Linux and Windows; without it, the
  defaults of before (Linux DejaVu Sans Mono, Noto Sans Mono, …; Windows Cascadia Mono, Consolas, …).
- Characters the main font lacks come first from IBM Plex Sans KR when it is installed: Hangul, and also symbols such
  as ≡ ★ ※ ①, CJK punctuation and fullwidth forms. The fallback list of before follows it.
- A written `font-family` is used as written and tried first, as before. Its Hangul and missing symbols now also come
  from IBM Plex Sans KR when that is installed.
- Plex Mono's line is taller than DejaVu Sans Mono's, so the same rows and columns make a taller window: at the 11 pt
  default a cell is 9×19 px instead of 9×17, at 13 pt 10×23 instead of 10×20; the width is unchanged.
- Nothing is bundled: Plex comes from your system (Debian/Ubuntu `fonts-ibm-plex` has Plex Mono but not Plex Sans KR).
  A machine with neither face looks exactly as before.

**Changed: ○ ◌ ● □ ▸ ▾ ⚙ are drawn in the cell, ✓ fits it** (the person's choice (가) of 2026-12-26). Plex Mono lacks
these marks; they are now drawn like box drawing, on the cell's own frame: ○ a ring that meets ─ on both sides, ● a
disc, ◌ the ring in eight dashes, □ a square outline, ▸ ▾ filled triangles, ⚙ eight teeth around a hole. ✓ is centred
on its ink and shrunk only where it is wider than the cell. Only a one-cell mark in text presentation is drawn.

**Fixed: bold Hangul from a fallback font stays inside its row.** Synthetic bold could draw it one pixel above the
cell; such glyphs are now drawn slightly smaller where needed.

**Fixed: bold Hangul uses the installed Bold face** (`windows/agy-hangul-render`, 2026-12-27; record
`docs/history/2026-12-27-windows-hangul-render.md`).
- Fallback font families (`Malgun Gothic`, `IBM Plex Sans KR`, `Noto Sans CJK KR`, `NanumGothic`, and faces discovered
  lazily) now open their installed Bold and Italic faces on demand instead of synthesizing bold from the regular outline
  (for bold+italic, a family with a Bold face and no Italic face skews the real Bold face). Single-weight faces that
  still need synthetic bold check 3×3-aligned stroke loss (`embolden_collapsed`) in addition to total ink, catching
  partial-Jamo contour collapse (such as `소`, `느`, `폴`, `줄`, `말`, `만`, `내`, `인`, `키`, `니`, `거` in
  `malgun.ttf`), and `wide_fallback_fit` fits and centres bold glyphs on their drawn ink so bold Hangul stays inside its
  two-cell span.
- Where the real Bold would come out smaller and lighter than Regular (each face is fitted to the cells by itself), the
  Regular face is emboldened at its own size instead, so bold Hangul is no longer lighter than the text around it.

Linux reference frames: all re-recorded in Plex and then for the drawn marks, under the person's approval of a
font-only re-record (2026-12-25); the frames `main` gained after FP's base are re-recorded the same way before FP
lands. Windows: unverified; the 33 Windows frames the drawn marks change are not re-recorded (waiting item 81).

### Wincheck and the Git screen's Windows fixes (`windows/2026-12-27-git-r`)

**Fixed on Windows: the Git screen showed a repository's folder as `\\?\C:\...`** when it was found through one of
its worktrees (a tab, a task or `git-repos` in the worktree): the main repository kept the long path form Windows
gives a resolved folder, in its header and for `t`'s new tab. It is now written the usual way
(`windows/2026-12-24-wincheck`).

**Fixed on Windows: every tab opened at the start was resized twice.** Right after the window was made at the asked
size, it first reported another size (1424x714 px on the Windows PC), so the first tab, or every restored tab, was
resized to that grid and back before its program had drawn. The first tabs now open after the window's first frame,
as on Wayland (`windows/2026-12-24-wincheck`; the same change is on `windows/2026-12-25-mv1`). The first tab opens
about 300 ms after the first frame, and keys typed in between are dropped (the person knows and approved it,
2026-12-27; waiting item 94 closes with it).

**Fixed on Windows: a dispatch mark or pending task could be lost** when two haetty processes wrote `dispatch.json`
at the same moment: creating the lock file while the other writer deleted it gave "access denied", which ended the
write instead of waiting for the lock (`windows/2026-12-24-wincheck`).

**Fixed: a config file saved with a UTF-8 byte-order mark keeps its first line.** Editors and commands on Windows that
start a UTF-8 file with U+FEFF (Notepad, Windows PowerShell 5.1's `Set-Content -Encoding utf8`) no longer lose line 1
as `unknown setting "\u{feff}…"` (`windows/2026-12-28-config-bom`).

**Checks:**
- `scripts/e2e/windows/daemon-crash.ps1` and `daemon-kill-shells.ps1` open their window on a desktop of their own too
  (`quiet.ps1`), so they run while the PC is in use.

### A refused remote tab says why (waiting item 93)

**Fixed: a remote tab whose program cannot start says so** (waiting item 93, 2026-12-27; record
`docs/history/2026-12-27-remote-tab-fail.md`). The tab said `HOST: connecting` for good although the host was connected.
- It now shows the reason the remote daemon gave, `HOST: cannot start … · Enter to retry`, and Enter tries again.
  Opening another tab on that host no longer tries it again without a word.
- On the Git screen `f`, `p` and `t` keep the screen open when the tab cannot start, with the reason on the note line.
- A remote daemon on Windows still cannot run a remote tab's `/bin/sh`: such tabs are not supported for now.

### Tab widths (stage TABW)

**New: tab widths** (stage TABW, the person 2026-12-26: "세 가지 다 만들어줘", build all three; design/24). Record
`docs/history/2026-12-26-tabwidth.md`. The look of the tab row is a DESIGN §2 change, approved by the person on 2026-12-26 (waiting items
56–60), with its reference frames recorded.
- Automatic width: each tab is as wide as its number, marks, name, host and `/clear` need (a wide character such as
  Hangul counts two cells), and the rest of the row stays empty. When the row is short the widest tabs give way
  first, so short names stay whole; below 6 cells a tab, the tabs past the row's end are cut off as before. Two panes
  lay out each pane's row over its own width. A host that does not fit whole shows at least three letters and `…`,
  or gives its room to the name. A name with combining marks or other zero-width characters (a decomposed Hangul or
  accented path) is cut with `…` before the tab's edge like any other; before, such characters counted no cell when
  a text was cut, so it ran over the tab's last cell, here and in the other cut texts (settings, git screen, lists).
- Widths change only on your acts: opening, closing or moving a tab, a split, a resize, a rename, the observe toggle,
  a new maximum, a width you set; switching tabs only widens. A program's new title or a mark never moves a tab (the
  name is cut with `…` until your next act).
- New setting **`tab-max-width`**: the widest an automatic tab grows, 12–120 columns, default 60. In the settings
  panel (Window), the config file and on the command line (`--tab-max-width 80`), applied at once. A value outside
  12–120 is refused: the settings panel names the range, the file skips the line and the command line ends, both with
  `invalid value "200" for tab-max-width`. "Reload config" reports a changed `tab-max-width` as a change.
- Mouse: drag a tab's right edge (its last blank cell and the next tab's first; the pointer becomes a column-resize
  arrow) to give the tab a width of its own, live while you drag, from 6 columns to the whole row; double-click the
  edge to make it automatic again. In the integrated title bar, in each pane's tab row, for local and remote tabs
  alike; not while the palette, the settings panel or another screen over the terminal is open. A press on the edge
  does not select the tab or move the window; the window's edges and the free title space keep their resize, drag and
  double-click. A width of your own may pass the maximum and gives way last when the row is short.
- Palette: "Tab wider", "Tab narrower" (4 columns a step) and "Tab width: automatic" for the active tab (`tab_wider`,
  `tab_narrower`, `tab_width_auto`; no default key, like "Sidebar wider").
- A width set by a drag, a double click or a palette step is saved at once (found by the Windows live check).
- Tab sets keep a tab's width set by hand (empty: automatic) as a 14th column, restored with the set; the 13th is the
  window file's `session` column (MW1), empty in the other files. A tab without a manual width writes the same
  columns as before. 0.12.3 and older read such a file as before and ignore both; an older haetty that saves the set
  again drops the widths.

**Windows: unverified:** the whole feature; the tab row, the title bar's hit test and the mouse resize on Windows.

## 0.13.0 (2026-12-27; published 2026-12-27): several windows, the Git screen's G4 and G5, TV1's discovery, TV2's View role

**Protocol 34** (`VERSION` in `crates/haetty-proto/src/wire.rs`; 0.12.3 speaks 32). **The number is the rule's**
(SELF-HOSTING "How often, and which number"): a protocol change ends the `0.12` line, so this is `0.13.0`; the
person's 0.12.x exception of 2026-12-25 (0.13.0 once G1 to G5 of the Git screen are all on `main`) ends here too,
since G4 and G5 are on `main`. 33 stays the number of TV2's unreleased branch and is never released (TV2 joined 34
when it was rebased onto G5, record `docs/history/2026-12-24-tv2.md`). This is `main` after `haetty-v0.12.3`: G4, G5,
the rest of TV1, TV2 and MW1. Record `docs/history/2026-12-27-rel130.md`.

**New: several windows that come back as they were** (stage MW1, design/20 §20.5, the person's Q1 to Q15 of
2026-12-24). Record `docs/history/2026-12-24-mw1.md`.
- Each window ("Move tab to new window", `haetty handoff --to new-window` while a window is open, or `haetty` started
  while a window is open) has an id (`w1`, `w2`, ...) and keeps its own tabs, split and place in the tab set. The first
  `haetty` started while none of its windows runs brings back every window with its tabs; one started while windows
  run opens one more window, or takes back a window that crashed, lost its daemon or was restarted by an update.
- A window you close while others stay open is not brought back (its tabs go to "Reopen a closed tab"); windows closed
  within 5 s of each other (closing them all, logging out) all come back. Closing a window only detaches a session
  that another window still shows.
- Position, monitor and maximized state come back on X11 and Windows, clamped onto a monitor that is still there; on a
  monitor of another scale the window gets its grid in cells. `--cols`/`--rows` win over the saved size. On Wayland
  only the size in cells and the maximized state come back.
- "Save tabs" saves every open window; opening such a set opens its first window here and each other one as a new
  window. No protocol change, no new setting.
- Tab set files: `tabs/SET.tsv` stays the first window's tabs plus a `#windows w1,w2` line, each window has
  `tabs/SET/wN.tsv` (a 13th column `session`) and `tabs/SET/windows.tsv` holds the windows' places; files written
  before read as one window `w1`, and an older haetty opens the first window of a new set.

**New: pull requests, merge requests and issues on the Git screen** (stage G4, the person 2026-12-25, the later waiting item 33).
- `H` in the repository list opens the Hubs column: the open pull requests of the repository's GitHub remote (through
  your `gh`) or merge requests of its GitLab remote (through your `glab`), at most 30, drafts marked; `i` switches to
  its issues, `s` to the next hub remote, `r` reads again. Nothing is read until one of these keys is pressed. Enter
  opens the item in the browser (only a link on that hub). `C` checks a pull or merge request out into `hub-pr-N` or
  `hub-mr-N` after `y`, never forced and not while the repository has changes. `n` opens a tab running `gh pr create`
  or `glab mr create`. haetty never reads gh's or glab's configuration or login and runs no `auth` command; a missing
  tool or login is a line on the screen.
- github.com and gitlab.com are known; other hosts are named in the new file-only settings **`git-github-hosts`** and
  **`git-gitlab-hosts`** (comma-separated). The repositories' keys line now names `H: hubs`. No protocol change.

**New: repositories of other machines on the Git screen** (stage G5, the person 2026-12-25, waiting item 34; protocol 34).
- A machine you are already connected to with `ssh-host.NAME.daemon = yes` shows under its name, below the local
  repositories, the repositories **listed on that machine** (its `git-repos` and `mcp-task-repos`, its task
  repositories and the folders of its live sessions), each with its branch and counts. Enter shows the log, `c` the
  changes, `b` the branches, `w` the worktrees, `d` the working tree's diff, Enter on a commit its diff. The Git screen
  never opens a connection, and a machine's repositories are read through its haetty daemon, not by ssh.
- Read only: staging, commit, branches, merge, rebase and push answer `HOST: read only here · t: open a tab there`.
  `f` and `p` open a tab on that machine in the repository that runs `git fetch --all --prune` or `git pull --ff-only`
  (a login is git's own there), `t` opens a shell tab there.
- With the link down the rows stay, dimmed, with `as of` before their state, and nothing is asked until the link is up
  again, when the machine is read once more. Only a `Control` link is answered; a daemon of another protocol shows the
  version line as the machine's header (**update haetty on that machine** to 0.13, protocol 34).
- The daemon answers only for the repositories listed there and runs only git's read subcommands, with `-c
  core.fsmonitor=false` (RULES #179); no setting is new.

**Protocol 34** (0.12.x speaks 32; G5 adds `GetGit`, TV2 the role `View`). A window or command of this section and a 0.12.x daemon
refuse each other, both ways (decision 18: the versions match exactly), so update every machine whose daemon your
windows reach together with the windows.

**New: your other devices' sessions over the tailnet** (stage TV1, design/20; off by default).
- `tailnet-discover = on` (file only, default `off`): while Fleet or the session browser is open, your own online,
  untagged Tailscale devices that run haetty are asked once each (at most 8 at a time) and shown as machines with their
  sessions; Enter opens one as a tab with the `ts` mark. Nothing is asked in the background, nothing over ssh, no other
  person's device. `haetty fleet --json` lists the devices that refused or did not answer, with the reason.
- `haetty tailnet allow NAME [--view | --input]`, `deny NAME`, `list` change this machine's `tailnet-allow` after Enter
  (applied by the daemon within 30 s).

**New: a device that may only watch** (stage TV2, design/20; waiting item 35, the person 2026-12-25). Record
`docs/history/2026-12-24-tv2.md`.
- Each `tailnet-allow` entry carries a right: the suffix **`/view`** (`NAME/view`, `NAME=STABLEID/view`) lets the
  device only watch; no suffix or `/input` also lets it type, so every entry written before keeps its meaning. An
  entry with any other suffix is dropped. When two entries match one device, the lesser right wins.
- The new role **`View`** is accepted only through the tailnet (on the local socket or through a bridge it is refused
  with `View is accepted only through the tailnet`). A View client lists every session in full, observable or not,
  attaches any of them and gets its frames, rows, patches, Claude state, messages and session log, and `Query` answers
  without command lines. It never types, pastes, clicks, scrolls, resizes, creates, closes or ends a session, never
  answers a permission question, never changes observing or sends messages, and never reads the event log or a
  screen (`ReadEvents`, `GetScreen`). It is not counted in a session's `attached` and gets no IDE proposal.
- A `/view` entry admits only `View`: a Control or Observe connection of that device is refused with `view only`. An
  input entry admits Control, Observe and View. `tailnet-listen = observe` now admits Observe and View and refuses
  Control with `this daemon carries Observe and View only on the tailnet (tailnet-listen = observe)`.
- The window asks as Control first and, after `view only` or that observe-mode text, once more as View (never a third
  time). Such a tab shows **`HOST ts view`** (dim), sends no keys, IME text, pastes, mouse reports, focus, resize or
  scroll, and draws the session at its own size, clipped at the right and bottom or padded with blank cells. A typed
  key, a paste or **End session on host** shows `view only · on HOST: haetty tailnet allow THIS --input`, with this
  device's Tailscale name for THIS when the window has read it; the tab and its session stay.
- `haetty tailnet allow NAME` takes **`--view`** or **`--input`**, before or after the name; none means `--input`. A
  name already in the list gets the new right and keeps its pin (an unpinned one is pinned when `tailscale status`
  lists the device). `haetty tailnet list` shows each entry's right (`view` or `input`). `deny` and `list` take no
  flag, and a NAME with `/`, `=` or `,` is refused.
- `haetty remote tailnet-setup`, after the unit steps, asks **which device may connect** (one node name as Tailscale
  shows it; empty skips the step) and then **what it may do**: a bare Enter, `input` or `i` gives input, `view` or `v`
  view, any other answer writes nothing and exits 1. It then goes on as `haetty tailnet allow NAME --input` or
  `--view` would: it shows the `tailnet-allow` line it would write (pinned to the device's StableID when `tailscale
  status` lists it, keeping an existing pin when it does not, otherwise with the unpinned warning) and writes it only
  after Enter at that prompt. A device already allowed with that right is left as it is and nothing is asked; a name
  that is ambiguous or pinned to another StableID exits 1. The command itself takes no `--view` or `--input`.
- `haetty tailnet deny NAME` also ends that device's open connections within 30 s (the daemon re-reads the list every
  30 s and closes what the new list no longer admits, also a Control or Observe connection of a device whose entry
  became `/view`); a View connection of such a device stays. Local and bridge connections are never touched.

**Fixed (Windows): an MCP task is made again.** `task_new` (MCP) failed at `git worktree add` on Windows every time:
the repository path kept the `\\?\` prefix of a canonical Windows path (`windows/2026-12-27-d1-mcp`, merged
2026-12-27 as `acd11a9`; `tests/mcp.rs`'s task tests now run on Windows too; Linux 14 passed).

**Not in this version** (the person, 2026-12-27: tab widths, the fonts, the layout and orchestration go to 0.14.0).
Manual tab widths (`haetty/tabwidth-r`), IBM Plex as the default font and the drawn marks (`haetty/fp-r2`), the new
layout (`haetty/layout-r`), orchestration (`haetty/orch-r`), program state (`haetty/programs`), the reconnecting proxy,
the remote desktop in a tab (`haetty/rd1`), four panes (`haetty/mv2-r`), the system bar (`haetty/sysbar`), a window
close without resizes (`haetty/close-noresize`), G6A; TV2's follow-up (waiting item 38) and TV4 (waiting item 37). Fixes
approved on 2026-12-27 that land with the first batch after this candidate: a window start that cannot take the tab-set
lock (waiting item 92), the Windows tab-set and task locks, the updater's detached starts on Windows, the larger
Windows icon, the commit hooks' protected-area check, and Windows ports of tests. Windows branches not merged:
`windows/2026-12-27-git-r` (wincheck and the Git screen's Windows fixes, at wincheck's turn), the keychain branches and
the older ones 0.12.3 named.

**Linux: verified** (kramers): each stage's checks in its record (G4, G5, TV1, TV2, MW1: the gate, check-range and
run-all on each merged tip); the candidate check follows (record `docs/history/2026-12-27-rel130.md`). **No one-hour
soak** for this `0.n.0` candidate: the person skipped it for 0.13.0 only (2026-12-27; OPERATING asks for one); the
10-minute soaks of the candidate check run.

**Windows: partly verified** (the Windows PC, relayed 2026-12-27): `main` at `9b7a872` (TV2 and MW1) builds, clippy
passes, the unit and integration tests pass but for three known failures (`dispatchrun`, `gitrepos`, `gitscreen`), and
the 70 Windows reference frames are equal; MW1's window checks pass (a second window by "Move tab to new window",
maximised and restored positions across a restart, about 27 MB working set per further window); the MCP fix passed on
Windows on its branch. Not checked on Windows: a build of the candidate commit itself, G4's hubs column with `gh.exe` and
`glab.exe`, G5 and TV1/TV2 with a Windows machine on either side, several monitors and a scale change, the in-app update
from 0.12.3. The list: `docs/history/2026-12-27-rel130.md`, "Windows".

**Known problems:**
- *Windows, carried from 0.12.3:* the first tabs' two resizes right after the window opens, the dispatch lock, the
  reference frame test (27 scenes without a Windows frame: TV2's three, twelve `git-*`, twelve `panes-*`): recorded on
  the Windows branches above, not in this version.
- *Several windows:* a window start that cannot take the tab-set lock within 15 s (another process stalled inside a
  save) goes on without it, and can remove the saved set or give two windows one id (found on Windows; not seen in
  use). Fixed after this candidate (waiting item 92).
- *Updating:* protocol 34: a 0.13.0 window or command and a 0.12.x daemon refuse each other both ways (decision 18).
  Update every machine whose daemon your windows reach, G5's remote repositories and TV1's devices included.
- *Rolling back to 0.12.3:* the daemon must exit too (protocol 32 there). `tailnet-discover`, `git-github-hosts` and
  `git-gitlab-hosts`, once written, are reported as unknown and skipped. A pinned (`NAME=STABLEID`) or `/view`
  `tailnet-allow` entry is compared there as a whole name and admits nobody (`tailnet/admit.rs` at
  `haetty-v0.12.3`): such a device is refused until the entry is a bare name again. A tab set of several windows opens
  only its first window.
- *Carried from 0.12.3:* every known problem listed there that is not fixed above stands.

## 0.12.3 (2026-12-26; published 2026-12-26): two panes, the Git screen's G3, detached remote tabs; a 0.12.x by the person's decision

**Protocol 32, the same as 0.12.2** (`VERSION` in `crates/haetty-proto/src/wire.rs` is 32 at `haetty-v0.12.2` and
here; neither `haetty-proto` nor `haetty-daemon` has a change since `haetty-v0.12.2`). **The number is the person's
0.12.x exception**, the one 0.12.2 was cut under (2026-12-25, record `docs/history/2026-12-25-rel122.md`): 0.13.0 comes
when G1 to G5 of the Git screen are all on `main`, and until then what is finished goes out as 0.12.x; G4 and G5 are
not on `main`. Under SELF-HOSTING "Releases" alone, default chords that haetty now takes before the program
(Ctrl+Shift+\, Ctrl+Shift+-, Ctrl+Shift+arrows, Ctrl+Shift+Alt+arrows, Ctrl+Shift+X) are a changed default you see,
and two panes with G3 a bundle of features, so the rule would give 0.13.0; the rule itself is unchanged. What a patch
promises holds: no setting or command is removed or renamed (one setting, `pane-min-cols`, and twelve actions are
added), no written setting changes its meaning, and 0.12.2's state files read as before (a tab set without the pane
column opens as one pane). 0.12.3 windows, commands and hooks talk to a running 0.12.2 daemon and the other way round,
so it installs while 0.12.2 runs. This is `main` after `haetty-v0.12.2` up to `2bde57b`: MV1 (two panes, left out of
0.12.2 by the person's choice "MV1 없이 지금 (권장)"), G3 and TV1's closing part. Records
`docs/history/2026-12-26-rel123.md`, `docs/history/2026-12-24-mv1.md`, `docs/history/2026-12-24-g3.md`,
`docs/history/2026-12-25-tv1-close.md`.

**New: two panes in one window** (stage MV1, the person's Q6–Q8 and Q15 of 2026-12-24; design/20 §20.4; DESIGN §2
change approved within Q15). Record `docs/history/2026-12-24-mv1.md`.
- Ctrl+Shift+\ splits the window into two panes side by side, Ctrl+Shift+- one above the other; the new pane starts
  empty and has the focus (Ctrl+Shift+T opens a tab in it). Each pane has its own tabs and its own tab row from two
  tabs. Ctrl+Shift+arrows moves the focus, Ctrl+Shift+Alt+arrows moves the active tab to the other pane, Ctrl+Shift+X
  closes the focused pane and its tabs join the other one (no tab closes). All are in the palette and rebindable.
- Keys, paste and mouse reports go to the focused pane only; a click into the other pane only focuses it. The wheel
  scrolls the pane under the pointer. The unfocused pane's tab row is dim and its cursor hollow.
- Narrow windows: the docked sidebar undocks first (Ctrl+Shift+S shows it over the panes); below
  `2 × pane-min-cols + 1` columns (new setting **`pane-min-cols`**, default 80) only the focused pane shows, with
  `1/2` or `2/2` at the end of its tab row, and the other pane's programs keep their size.
- A program gets one resize for each act of yours that changes its area, never on an event. The layout is saved in
  tab sets (a twelfth column and a `#layout` line); a haetty before this opens such a set as one pane.

**New: pull, push, merge, rebase and conflicts on the Git screen** (stage G3, the person 2026-12-24, waiting item
32).
- `p` opens a tab that runs `git pull --ff-only`, `P` one that pushes the current branch to its upstream; a branch
  without an upstream asks `y` first and pushes with `-u`. Nothing is ever forced; a login is git's own in that tab.
- In the branches column `M` merges the selected branch into the current one and `R` rebases onto it, after `y`. A
  conflict leaves the merge or rebase open and lists the files in conflict (`x` lists them later): Enter shows a file's
  conflicts with ours and theirs side by side, `o`/`t` take a side, `b` shows the common base, `a` marks the file
  resolved, `e` opens your editor in a tab; `C` continues, `A` aborts after `y`. A file changed since the view read it
  is never overwritten.

**Changed: closing another device's tab detaches it** (stage TV1's closing part, design/20 Q5 and waiting item 33
(d), the person 2026-12-24). Ctrl+Shift+W, a tab's close and the window's close send only a detach for a remote tab,
with the hint `detached · still runs on HOST`, and ask nothing first; the session keeps running there and the session
list attaches it again. The palette action **End session on host** (no default key) ends it. A detached remote tab is
not put on the reopen list. Local tabs close as before. No protocol, setting or state-file change. Record
`docs/history/2026-12-25-tv1-close.md`.

**Not in this version.** Several windows (MW1), TV2 (protocol 33) and the rest of TV1 (`tailnet-discover`, the
`NAME=STABLEID` form of `tailnet-allow`, `tailnet-found.json`; with TV2 for 0.13.0), the Git screen's G4 and G5 (for
0.13.0), all on their branches. Windows branches not merged: `windows/2026-12-24-wincheck` (the fixes under "Known
problems", the seven Windows Git frames, the quiet daemon scripts; waiting item 36), `windows/2026-12-25-mv1` (MV1's
Windows check, `panes.ps1`, the twelve Windows pane frame candidates), `windows/2026-12-25-layout`,
`windows/2026-12-24-keychain` (design 22, a draft); as 0.12.2 named: `windows/2026-12-18-tn`, `-19-sshlink`,
`-19-choices`, `-19-intoff`, `-20-icon`; never `windows/2026-12-20-shell`. A restart that waits for the old daemon
(waiting item 29).

**Linux: verified** (kramers): each stage's checks in its record (MV1, G3, TV1's closing part: the gate, check-range
and run-all on each merged tip); the candidate check follows (record `docs/history/2026-12-26-rel123.md`).

**Windows: verified** (the Windows PC, 2026-12-25, on MV1's branch before G3 and TV1's closing part, not on this
commit; record `docs/history/2026-12-25-windows-mv1.md` on `windows/2026-12-25-mv1`): `haetty/mv1` `55cd9b7` builds in
release, `cargo test -p haetty-gui` 714 passed and 3 failed (the two Git tests that `windows/2026-12-24-wincheck` fixes
and the reference frame test, below), `panes.ps1` 24 passed with that branch's start fix (21 passed, 3 failed without
it).

**Windows: unverified:** a Windows build and test run of this commit itself; G3 (pull, push, merge, rebase and the
conflict view with `git.exe`, CRLF conflicts; no Windows twin of `git.sh`); the pane chords with the Korean IME, and the
pane cases that need keys (no twin of `panes.sh`); closing a remote tab and End session on host from a Windows window;
the in-app update from 0.12.2; everything 0.12.2 listed as unverified. The list: `docs/history/2026-12-26-rel123.md`,
"Windows".

**Known problems:**
- *Windows, found after 0.12.2:* right after the window opens, winit delivers the size of another grid and then the
  asked one, so the first tabs (or the restored tabs of a two-pane set) get two resizes before their program has drawn;
  fixed on `windows/2026-12-25-mv1` and `windows/2026-12-24-wincheck`, not in this version.
- *Windows, found after 0.12.2:* two haetty processes writing `dispatch.json` at once can lose one change while the
  lock file is being deleted (about once in 200 runs of the two-writer test under load); fixed on
  `windows/2026-12-24-wincheck`, not in this version.
- *Windows:* the reference frame test fails for nine Git frames (0.12.2's seven, whose Windows frames are on
  `windows/2026-12-24-wincheck`, and G3's `git-conflicts`, `git-conflict`) and MV1's twelve pane frames, which exist for
  Linux only in this version (MV1's Windows candidates wait for the person's approval).
- *Windows, carried from 0.12.2:* the Git screen shows a repository found through one of its worktrees as `\\?\C:\...`;
  fixed on `windows/2026-12-24-wincheck`, not in this version.
- *Rolling back to 0.12.2:* `pane-min-cols`, once written, is reported there as unknown and skipped, and a two-pane tab
  set opens as one pane; a `keybind` to a new action is skipped the same way.
- *Carried from 0.12.2:* every known problem listed there stands.

## 0.12.2 (2026-12-25; published 2026-12-25): a 0.12.x by the person's decision, not the 0.13.0 of the rule

**Protocol 32, the same as 0.12.1** (`VERSION` in `crates/haetty-proto/src/wire.rs` is unchanged, `haetty-proto` has
no change since `haetty-v0.12.1`). **The number is an exception the person made** (2026-12-25): under SELF-HOSTING
"Releases" a changed default that you see (`start-folder` `auto`) and a new screen with a bundle of features (the Git
screen) make a `0.n.0`, so the rule gives 0.13.0; the person decided "깃 내용 완료되면 다음 릴리즈로 끊을거야" / "G5까지
전부" / "그 전은 마이너로": 0.13.0 comes when G1 to G5 of the Git screen are all in, and until then what is finished goes
out as 0.12.x. The rule itself is unchanged. What a patch promises still holds: no setting or command is removed or
renamed, no written setting changes its meaning, and the state files read as before. 0.12.2 windows, commands and
hooks talk to a running 0.12.1 daemon and the other way round, so it installs while 0.12.1 runs. This is `main` after
`haetty-v0.12.1`: where a tab starts, the Git screen (G1, GF, G2) and a fix for remote observers (TV0). Records
`docs/history/2026-12-25-rel122.md`, `docs/history/2026-12-23-windows-home.md`, `docs/history/2026-12-23-whome.md`,
`docs/history/2026-12-24-g1.md`.

**Fixed: a remote observer saw sessions you had not opened to observers** (stage TV0, the person's Q11 of 2026-12-24;
design/20 F1). Through `haetty bridge --observe` or `tailnet-listen = observe`, an observer listed such a session only
by its id but could still attach that id and receive its screen. Now that attach is refused (`not observable`), and
turning observing off for a session stops its frames to remote observers at once. Local observers (`haetty status
--screen`) are unchanged. No protocol change.

**New: the Git screen** (stage G1, the person 2026-12-24; design/19; DESIGN §2 change approved for G1).
- The palette's **Git** (action `git`, no default key) lists the git repositories of your open tabs, of tasks and
  their worktrees, of `mcp-task-repos` and of the new file-only setting **`git-repos`** (folders, separated by
  commas): each with its branch, `↑`/`↓` against its upstream and its changed, unmerged and untracked counts, a
  worktree under its repository. The right side shows the selected repository's newest 200 commits with their refs.
- Enter on a commit shows its diff against its first parent, `d` the working tree's diff (the diff view's drawing,
  `v` for the layout, `n`/`p` between files), `t` opens a new tab in the repository, `r` reads again.
- Read only: the installed `git`, at most four calls at a time and only while the screen is open. No fetch on its own
  (`f` below), no commit, no login; nothing asks git, `gh` or `glab` for a credential (RULES #178,
  checked by a test).

**New: staging and committing on the Git screen** (stage G2, the person 2026-12-24, waiting item 31 (b)).
- The log draws the commit graph (one row per commit, dim grey).
- `c` shows the selected repository's changes in two groups, staged and not staged. Space stages or unstages a file,
  `+`/`-` all files; Enter shows a file's diff, where `]`/`[` select a hunk and `s`/`u` stage or unstage it.
- `c` there commits with a one-line message typed on the screen (`git commit -F -`, hooks run), `a` amends the last
  commit (an unchanged subject keeps the whole message). Nothing is forced, reset or discarded.
- `b` lists the local branches: Enter switches, `n` creates and switches, `m` renames, `D` deletes a merged branch
  after `y`. `w` lists the worktrees: Enter adds one to the list, `t` opens a tab there, `n` adds a worktree for a new
  branch beside the repository (`NAME-wt/BRANCH`), `D` removes one that has no changes, after `y`.

**New: fetch from the Git screen** (stage GF, the person 2026-12-24, waiting item 31 (a)).
- `f` on the Git screen opens a new tab in the selected repository that runs `git fetch --all --prune` and closes the
  screen; a login, passphrase or 2FA prompt is git's own in that tab. Nothing is fetched in the background.

**New: `start-folder` and `new-tab-folder`** (`479e28f`, `3f0b5e7`, merge `d60d57e`; the person, 2026-12-23).
- `start-folder` (`auto` / `home` / `launch`, default **`auto`**): a window's first tab opens in your home folder
  (`$HOME`, `%USERPROFILE%` on Windows) when haetty was started from the Start menu, the taskbar, the desktop or a
  file manager, and in the terminal's folder when a terminal started it (`cd repo`, then `haetty`; the person's
  answer to waiting item 30, 2026-12-23: as recommended). `home` always opens at home, `launch` (or
  `--start-folder launch` for one start) always where haetty was started, as every version before did; a written
  value wins over `auto`. **Changed default.** A terminal is told apart by the parent's console on Windows
  (`AttachConsole` to the parent, at once released) and by a terminal on stdin, stdout or stderr on Linux
  (`windows/2026-12-24-termfolder`).
- `new-tab-folder` (`active` / `home`, default `active`): a new tab (Ctrl+Shift+T, a profile's Ctrl+Shift+1 … 9, the
  palette) opens in the active tab's folder as before, or with `home` always at home.
- Tabs with a folder of their own keep it under both: tabs reopened from a tab set, workers in their worktree, a
  remote host's tabs. Both settings are in the settings panel (Terminal), the config file and the command line, and
  apply to the next tab without a restart.

**Checks** (no change in behaviour).
- `scripts/e2e/start-folder.sh` (`0969852`): the first, new and restored tabs' folders in a real window, in
  `run-all.sh`.
- `scripts/e2e/windows/start-folder.ps1`: the same first-tab cases on Windows, with a start from a terminal and one
  like a shortcut, on a desktop of its own (no key, no focus). `HAETTY_E2E_QUIET=1` runs any Windows script that sends
  no keys or pointer input that way.
- The one-hour soak and the Windows night run now run only on a major release's candidate (`0.n.0`, `X.0.0`), once,
  after its candidate check; not for a patch or a stage (`02e9c5a`, merge `9f03755`; the person, 2026-12-23).
- The soak's window starts in its repository again (`--start-folder launch`; under `auto` its first tab opened in
  `$HOME` and no task was made), and the checks that failed under load on kramers wait for the state they read instead
  of a fixed sleep (`synchronized_output_holds_wakeups`, `select.sh`'s drags, `sidebar.sh`'s zsh case, `sessions.sh`'s
  warm budget as the best of three reads, `settings.sh`'s font size; record `docs/history/2026-12-25-rel122.md`).

**Not in this version.** Two panes in one window (MV1: not yet on `main` when this candidate was made; the person,
2026-12-25: without it); `windows/2026-12-24-wincheck` (the Windows fix under "Known problems", the quiet daemon
scripts) and `windows/2026-12-24-keychain` (design 21, a draft), both of 2026-12-24 and not merged; as 0.12.1 named:
`windows/2026-12-18-tn`, `-19-sshlink`, `-19-choices`, `-19-intoff`, `-20-icon`; never `windows/2026-12-20-shell`. The
Git screen's G3 to G5, TV1, TV2 (on their branches). A restart that waits for the old daemon (waiting item 29).

**Linux: verified** (kramers): each stage's checks in its record (WHOME, G1, GF, G2, TV0); the candidate check
(record `docs/history/2026-12-25-rel122.md`).

**Windows: verified** (the Windows PC, 2026-12-24, `main` `728a741`, whose crates equal this version's but the version
number; record `docs/history/2026-12-24-windows-check.md` on `windows/2026-12-24-wincheck`): release build,
`haetty-cc` 132 and `haetty-daemon` 86 passed, `haetty-gui` 658 passed and 4 failed (below), `start-folder.ps1` 6
passed on a desktop of its own.

**Windows: unverified:** a Windows build and test run of this commit itself; the Git screen's writes with `git.exe` (no
twin of `git.sh`); `start-folder` from the real Start menu and taskbar; TV0 with a Windows observer; the in-app update
from 0.12.1; the window scripts that type keys; everything 0.12.1 listed as unverified. The list:
`docs/history/2026-12-25-rel122.md`, "Windows".

**Known problems:**
- *Windows, new:* the Git screen shows a repository found through one of its worktrees as `\\?\C:\...` (its header and
  `t`'s new tab); fixed on `windows/2026-12-24-wincheck`, not in this version.
- *Windows, new:* the reference frame test fails for the seven Git frames, which exist for Linux only (frames need the
  person's approval).
- *Rolling back to 0.12.1:* the new settings, once written, are reported there as unknown and skipped.
- *Carried from 0.12.1:* every known problem listed there stands.

## 0.12.1 (2026-12-23; published 2026-12-23)

**Protocol 32, the same as 0.12.0** (`VERSION` in `crates/haetty-proto/src/wire.rs` is unchanged): a patch under
SELF-HOSTING "Releases". No setting or command is removed or renamed, no written setting changes its meaning, and the
state files read as before. 0.12.1 windows, commands and hooks talk to a running 0.12.0 daemon and the other way round,
so it installs while 0.12.0 runs; the 0.11.0 or older daemons still refuse it (protocol 31 and lower). This is `main`
after `haetty-v0.12.0`: the bold Hangul fix, the update's "Still running" row, two Windows branches and a stage-tool
fix (record `docs/history/2026-12-23-rel121.md`).

**Fixed: bold Hangul nearly invisible** (`windows/2026-12-23-bold` `b05eb92`, merge `2cd2f1a`; the person's report of
2026-12-23, a 0.12.0 window on Windows).
- For a face without its own bold haetty emboldens the outline; for some Malgun Gothic Regular glyphs (드, 관, 프, 걸,
  받) that shrank the ink to a tenth (드 at 11 pt: 9851 regular, 908 bold). When the emboldened glyph has less ink than
  the regular one, haetty now draws the regular glyph twice, `round(px / 14)` pixels apart. Every other glyph is drawn as
  before; the reference frames are unchanged on Linux and Windows. Not in this version: Malgun Gothic Bold for bold
  Hangul (the person, 2026-12-23).

**New: the update names what still runs** (`c60154c`).
- When the release speaks another daemon protocol, the Updates group shows a **Still running** row before you
  download: the sessions open in other windows and those without a window (detached workers, held or ended tabs),
  which keep this daemon up so that the new version would be refused and rolled back. **Download and install** then
  takes a second press, and **Restart now**'s first press names them and selects **Later**. Nothing is ended. With the
  same protocol (as from 0.12.0 to 0.12.1) nothing is shown: the new windows talk to the running daemon.

**On Windows** (the Windows PC's branches merged on 2026-12-23; records `docs/history/2026-12-22-windows-check.md`,
`docs/history/2026-12-23-windows-check.md`):
- `tools\gate.ps1 -Light [-Jobs N]` (`f41bce1`, merge `705f6ee`; the same change as `50e3b29`): the same gate at
  below-normal priority with N cargo jobs and test threads, for a PC in use;
- `scripts\e2e\windows\remote-messages.ps1 -NoKeys` (`d879a37`, merge of `windows/2026-12-23-check`): the tab opened
  by a restore and the window on a desktop of its own, so the person's focus is kept.

**Build and tools** (no change in behaviour).
- `tools/stage/stage.sh start` prints the gate lines and "STAGE NOT STARTED" when the gate fails (before, `set -e`
  ended it silently; `c08a8cf`).

**Not in this version.** As 0.12.0 named them: `windows/2026-12-18-tn`, `-19-sshlink`, `-19-choices`, `-19-intoff`,
`-20-icon`; never `windows/2026-12-20-shell`. A restart that waits for the old daemon instead of starting the new
version into a refusal (waiting item 29).

**Linux: verified** (kramers, 2026-12-23): the bold test (90 synthetic bold glyphs, bold ink never below regular) and
the reference frames (all identical) at `2cd2f1a`; the gate on each commit; the candidate check (record).

**Windows: verified** (Windows 11, the Windows PC, 2026-12-23):
- the 0.12.0 candidate `fa01b30`: `gate.ps1 -Light -NoTest` `GATE fail=0`; tests per package 924 passed, 0 failed;
  0.12.0 installed and active there;
- the bold fix: `haetty-gui` 594 passed, 0 failed (frames included); the new test fails without the fix and passes
  with it; a dev window shows the five letters in bold and bold dim;
- `remote-messages.ps1 -NoKeys`: 16 passed, 0 failed, 3 runs of 3 (the palette's two checks skipped: keys only).

**Windows: unverified:**
- a Windows gate on the 0.12.1 commit itself; the "Still running" row in a Windows window;
- the 33 window scripts that type keys (last run on 2026-12-22's builds), and everything 0.12.0 listed as unverified.

**Known problems:**
- *All platforms, new:* a restart into another protocol while other windows or detached sessions run still ends in a
  rollback; it is now named before the update starts. A daemon kept up only by `tailnet-listen` is not named.
- *Windows, new:* the repaired bold glyphs are a little lighter than their neighbours.
- *Carried from 0.12.0:* every known problem listed there stands.

## 0.12.0 (2026-12-22; published 2026-12-23)

**Protocol 32** (DF3 raised it from 31: read-only additions, `GitScope::Base` and `WirePatch.turn`). A 0.11.0 daemon and
0.12.0 windows and commands refuse each other with both versions (decision 18: the exact match stays): a 0.12.0 window
opens only after every window of the running 0.11.0 daemon is closed and that daemon has exited, and every machine that
runs a remote daemon is updated together with the windows. The in-app update from 0.11.0 restarts into 0.12.0 only
when the 0.11.0 daemon has ended: a detached worker or another window keeps it, the new window is refused and the update
rolls back, as Windows' update from 0.10.0 did on 2026-12-20 (record on `windows/2026-12-20-updrestart`); close every
window and end the workers first. This is `main` with nothing taken out: the stages RC1, DF1, DF2, DF3, AR1, AR2, AR4
and AR4H, the native engine as the default, `new-tab-program` and shell profiles, the protected-area check (records in
`docs/history/`, 2026-12-20 and 2026-12-21), and five Windows branches the Windows PC checked on 2026-12-22 and the
person had merged (restore, check, DF4, profiles, updrestart: `docs/history/2026-12-22-windows-check.md`). The person
asked for a 0.11.1 first; it is 0.12.0 because the protocol changed (SELF-HOSTING "Releases"; record
`docs/history/2026-12-22-rel12.md`).

**Not in this version.** These branches of the Windows PC are pushed and not merged; what passes its check goes to a
0.12.x:
- `windows/2026-12-18-tn` (the tailnet listener and `haetty remote tailnet-setup` on Windows), `windows/2026-12-19-sshlink`
  (a start lock for the `ssh.exe` link), `windows/2026-12-19-choices` (copy-on-select, a tray balloon, `remote install`'s
  wording) and `windows/2026-12-19-intoff` (`integration off` on Windows): named by 0.11.0, not checked since;
- `windows/2026-12-20-icon` (a version resource that names the taskbar button): another session works on it;
- `f41bce1` on `windows/2026-12-22-check` (`tools\gate.ps1 -Light`), pushed after the approved frames;
- never: `windows/2026-12-20-shell` (superseded by profiles) and the old `windows/2026-11-17-fixes`, `-ph-fixes`.

**Changed: the native engine is the default** (`dba1d67`, 2026-12-20).
- `engine` defaults to `native` (haetty's own `haetty-vt`) in the config, the daemon, `haetty-headless` and the tests;
  `engine = ghostty`, `--engine ghostty` or `HAETTY_ENGINE=ghostty` still selects libghostty-vt. The settings panel marks
  `ghostty` as the changed value. Both short soaks still run, each naming its engine; `scripts/e2e/soak.sh`,
  `tools/overnight-soak-linux.sh` and the Windows soak scripts default to `native`. Reference frames are unchanged.

**New: the diff beside the program** (STAGES "PR", design/17; DESIGN §2 changes, approved by the person 2026-12-21, item 21).
- **Syntax colours** (DF1, `4742026`): `diff-syntax = on | off` (default `off`; settings panel, config, `--diff-syntax`)
  colours keywords, strings, numbers, comments and type names of Rust, C and C++, Python, JavaScript and TypeScript,
  shell, JSON, TOML and YAML, Markdown, Go and Java in the diff overlay, only while it is open. A scanner of haetty's own,
  no new dependency (a highlighting crate measured +5.81 MB and was not added).
- **The docked panel** (DF2, `713ebcc`, `24d7c14`; also a protected area, approved): `diff-dock = auto | off` (default
  `off`) docks the diff beside the program when the window leaves the program 80 columns; the program's grid narrows once
  on opening and once on closing, no event moves it. `focus_diff` (Ctrl+Shift+G) gives the panel the keyboard; while
  Claude Code asks a permission question the keyboard goes back to the program at once. A narrower window gets the
  overlay as before.
- **A live panel and two more views** (DF3, `d119ae5`, protocol 32): the docked diff refreshes when Claude Code edits and
  every 3 s without stalling the window, keeping the shown file and the scroll; `m` also offers "this turn" (the edits
  since the last prompt) and, in a task's worker, "since base" (everything since the task's base branch). Files changed
  outside Claude Code's edit tools are marked "not seen by the hooks".

**New: the program of a new tab, and shell profiles** (2026-12-20).
- **`new-tab-program = PROGRAM [ARGS…]`** (`f8e0640`; settings panel, config, `--new-tab-program`) chooses what a new tab
  and a window's first tab open. Empty is the platform's default: the login shell on Linux and macOS as before, Windows
  PowerShell on Windows (below). Open, restored and
  reattached tabs keep their program; a program that is not found opens the default shell and says so. Shell integration
  still injects only into a bash or zsh started without arguments.
- **Shell profiles** (`1fba4c8`): haetty finds the installed shells (Linux and macOS: the login shell, `/etc/shells`, and
  common shells on `PATH`; Windows: below) and adds `profile.NAME.command`, `.title`, `.hidden` and
  `profile-order` from the config. Ctrl+Shift+1 … Ctrl+Shift+9 (`profile:N`, rebindable) open profile N in a new tab, and
  no longer reach the program in the tab. `new-tab-program` is a list of the profiles in the settings panel.

**New: a port forward from the Hosts screen** (AR4 `48e7f97`, AR4H `4095b9a`; DESIGN §2 change, approved 2026-12-21).
- `f` on a host row: type a port (or `LOCAL:HOST:REMOTE`), the last row shows the exact `ssh -L …` line, Enter runs it in
  a new tab. haetty adds nothing to the command. The palette action of AR4 is gone again.

**On Windows** (the Windows PC's branches merged on 2026-12-22; records `docs/history/2026-12-20-windows-restore.md`,
`2026-12-21-windows-profiles.md`, `2026-12-21-windows-df4.md`, `2026-12-20-windows-updrestart.md`,
`2026-12-22-windows-check.md`).
- **A restored `cmd` tab gets its Claude Code conversation back** (restore): a shell tab whose `claude` ran in another
  folder than the tab's own (a `cmd` tab reports no folder; the person's were saved in `System32`) now saves claude's
  folder, with `restore-claude` on; a restored tab whose conversation is not under its saved folder finds the
  transcript by its id in Claude Code's project folders (only a transcript's first MiB is read) and opens there with
  `claude --resume` typed. Tab sets saved by older versions are restored the new way too. Shared code: Linux too.
- **A stray build never updates itself** (restore): a haetty started from a cargo build under a `target-*` folder or
  from a `deps` folder is a dev build and offers no update (on Windows one had downloaded 0.11.0 over itself).
- **Shell profiles on Windows, PowerShell by default** (profiles): the list also finds Windows PowerShell, `pwsh`, Git
  Bash, each WSL distribution (`wsl.exe -l -q`, one `wsl-NAME` each), MSYS2 and Cygwin; a new tab's default is
  `powershell.exe -NoLogo`, else `%COMSPEC%`, else `cmd.exe` with a note; `new-tab-program = cmd.exe` gives the old
  behaviour, and tabs saved earlier keep their program. It supersedes `windows/2026-12-20-shell`.
- **The Windows gate on main's code** (check): the forward and Hosts tests expect `-F` when the test environment sets
  it, the relay tests' daemons get pipes of their own (on Linux their socket paths stay as before, `01977c8`, so a
  32-character `HAETTY_TEST_TMP` still fits), two e2e script variables are renamed, `haetty-update` builds alone on
  Windows, and `test-guard.ps1` drops the variables of the haetty tab a run starts from. `ssh.ps1 -Window` checks the
  Hosts screen's `f` through a test sshd.
- **DF1 to DF3 in a window** (DF4): `diff.ps1` with the five views and `diff-syntax = on`, the new `diff-dock.ps1`;
  the 12 Windows reference frames of D1, DF1, DF2 and AR4H are in the tree (`616739b`, protected area, approved by the
  person on 2026-12-22).
- **The update that rolled back** (updrestart): a daemon test for its cause, a reporter kept after its client is
  dropped; the fix, `068e3b3`, is in 0.11.0. From 0.10.0 on Windows: choose "Later", close every window, wait 10 s,
  start again.

**Build and tools** (no change in behaviour).
- `haetty-json` is a crate of its own, re-exported by `haetty-cc`; `haetty-update` no longer builds `haetty-cc` (AR1,
  `e1d31aa`): the stripped binaries are 5 to 12 KB smaller (accepted by the person, item 24).
- The IPC role checks live in `crates/haetty-daemon/src/roles.rs` (RC1, `69aa7f3`), unchanged, and `tools/protected-paths`
  lists that file.
- `tools/check-protected.sh` (`1044916`, RULES #176) refuses a commit that changes a protected path without "protected
  area, approved (…)" or "DESIGN §2 change, approved (…)": in `tools/stage/c.sh` before the gate, and in check-range for
  every commit of a range.
- Documents only: the audit of the instruction documents (2026-12-20); design/17 and the review of an outside
  architecture proposal; the person's decisions 18, 20 to 22, 24 and 25; AR2's study of Codex CLI, Gemini CLI and
  OpenCode (`docs/upstream/agent-programs-2026-12.md`, design/18); the release rule of this version (SELF-HOSTING
  "Releases", RULES #177) and the 1.0.0 criteria draft (`docs/history/2026-12-22-1.0.0-criteria-draft.md`).

**Windows: verified** (Windows 11, the Windows PC, 2026-12-22, on the branches as merged; record
`docs/history/2026-12-22-windows-check.md`):
- `tools\gate.ps1` on main `4095b9a` found three failing steps, all fixed on `windows/2026-12-22-check`; after the
  fixes the `haetty-gui` bin passed but for the frames, and `reftest::reference_frames` passed after `616739b`;
- in a window: `restore-cmd.ps1` 5 of 5 (main 0 of 3), `diff.ps1` 30 passed, `diff-dock.ps1` 16 passed,
  `newtab-program.ps1` 11 of 11, `profiles.ps1` 9 of 9, `title-save.ps1` 10 of 10, `sidebar.ps1` 21 of 21,
  `ssh.ps1 -Window` 70 passed;
- tests: the updrestart daemon test 3 of 3, the relay tests 7 in each of 5 runs, the 43 unit tests of the profiles.

**Windows: unverified:**
- a full Windows gate on a commit of this version (the run on `616739b` was stopped for low memory after fmt and the
  release build passed); the native engine in a Windows soak or a night;
- `remote-messages.ps1` in a window; DF's remote case through `ssh.exe` to a Linux host; Git Bash in the profile list on
  a real profile, Ctrl+Shift+digit with the Korean IME, a console window flashing at start (the person's checks); the
  docked diff and colours with a real mouse at the display's own scale (person-checks 38, 39);
- everything 0.11.0 listed as unverified on Windows that the Windows PC has not run since.

**Known problems:**
- *All platforms, new:* a turn interrupted without a Stop event merges with the next one in the "this turn" view (DF3);
  Ctrl+Shift+1 … 9 no longer reach the program in a tab (rebind or unbind `profile:N` with `keybind`).
- *Windows, new:* none found by the checks of 2026-12-22.
- *Carried from 0.11.0:* every known problem listed there, Windows and all platforms, stands; the Windows items fixed on
  the unmerged branches above are not fixed in this version.

## 0.11.0 (2026-12-19; published 2026-12-20)

**Protocol 31** (R8 raised it from 29 to 30, D1 from 30 to 31; FL, AD and the rest left it where it was). A 0.10.x daemon
and 0.11.0 windows and commands refuse each other with both versions, so update every machine that runs a remote
daemon together with the windows. This is `main` at `d420be3` (the tag `haetty-v0.11.0`; the section was first written at `e08c9f7`), with nothing taken out, and what the first candidate check asked for
(the release script and the tab test under "Tooling and tests", the candidate check of the last commit only). Stages: FL, R8, AD,
D1, the pieces of P9, `haetty merge TASK`, FC, F, SC and NC's tools, and the Windows PC's work merged since 0.10.0
(records in `docs/history/`, 2026-12-16 to 2026-12-19). `haetty --version` now prints the protocol, so a remote's
build is judged at a glance.

**Not in this version.** Four branches of the Windows PC are pushed and not merged; their content goes to the next
version:
- `windows/2026-12-18-tn`: the tailnet listener and `haetty remote tailnet-setup` on Windows (LocalAPI over the named
  pipe, `--uninstall`);
- `windows/2026-12-19-sshlink`: one start lock, so that a program started beside a remote tab's `ssh.exe` no longer
  holds its link open;
- `windows/2026-12-19-choices`: copy-on-select to the clipboard on Windows, a tray balloon when the window is
  unfocused, and the wording of `haetty remote install` to a Windows host (the bridge is the way);
- `windows/2026-12-19-intoff`: `integration off` for a claude running under a shell tab on Windows.

**New: the Fleet screen** (FL, 2026-12-16).
- **The screen:** Ctrl+Shift+F or the palette's "Fleet". One list for this machine, every host with
  `ssh-host.NAME.daemon = yes` and the SSH tabs of hosts without the daemon: each session or worker with its state,
  title, why it is blocked, the first line of its question and, once read, its process count.
- **"Waiting for you":** the top line names the machine and the tab of whatever asks (a permission question, an ask
  addressed to you) or needs review; Enter goes there, `w` moves to the next. A machine that is not connected shows
  its last list with `as of HH:MM UTC` and does not make you wait.
- **Reads only while open:** every 2 s, one question at a time for each machine, at most 200 rows for each; closed, it
  asks nothing. It never opens a connection. No new message in the protocol (still 29 then).
- **`haetty fleet [--json]` and the MCP tool `fleet`** (read only): the same rows, observable tabs only, no command
  lines. Other machines come from the last list the window got, with `as_of`; the window keeps them in
  `fleet-on-HOST.json` in its state folder.

**New: messages between machines** (R8, protocol 30; design/16 §16.2, decisions 22 to 24).
- `haetty send HOST:TAB TEXT` and `haetty ask [--to HOST:TAB]` go through the window's ssh link, in both directions;
  with no window holding the link the answer is `HOST: not connected (no window holds its link)`. `haetty task new
  --host` and `handoff --host` give the worker `HAETTY_COORDINATOR=MACHINE:SESSION`.
- Off for every pair until `ssh-host.NAME.messages = receive | send | both`; `machine-name` names this machine to the
  others. The receiver limits what comes in: 30 an hour, 16 KiB, depth 3, the per-host stop, and
  `ssh-host.NAME.messages-bypass = yes` for a session that runs without permission questions.
- A message from another machine is pasted behind `[haetty: message from pauli:t3, 2.1 KiB, reply with haetty send
  pauli:t3]`; the sidebar Log says `message from pauli:t3 · 2.1 KiB`; the palette has "Stop messages from HOST" and
  "Receive messages from HOST". A held message waits for the turn, also while a permission question is open.

**New: choosing the machine for a task** (AD, 2026-12-16; no new message, protocol still 30).
- **`haetty task new --host any:pauli,dirac`** and the same on `handoff`: haetty asks each listed host (one
  `ssh -oBatchMode=yes` each, one after another, 8 s to connect), chooses by a fixed rule (fewest running workers,
  then load per CPU with memory under 1 GiB counting as full, then `ssh-host.NAME.priority`, then the name) and starts
  there. The line `chose pauli: 1 worker, load 0.2; dirac: excluded (max-workers 2 reached)` is printed before the
  start. `--dry-run` prints it and starts nothing.
- **Left out, with the reason:** a host that asks a question over ssh, one without `daemon = yes`, a repository or base
  commit that is missing, another haetty version, `ssh-host.NAME.max-workers` reached, a "not now" mark. With no
  fitting host the command exits 1 and lists them. No queue, no retry, a task is never moved, nothing runs in the
  background.
- **`--host auto`** with `ssh-host.NAME.dispatch = yes`: the same rule over the hosts that said yes. New file-only keys
  `ssh-host.NAME.max-workers`, `priority` and `dispatch`; a host named `auto` or `any` in the config is refused.
- **"Not now":** a worker a dispatch started that sends no report for 10 minutes puts a mark on its host (judged at the
  next choice and while the Fleet screen is open, never in the background). Only you lift it: the palette's "Dispatch to
  HOST again" or `haetty hosts --dispatch-again HOST`. `haetty hosts` lists the daemon hosts and their marks.
- **Fleet screen and sidebar Log:** a marked host shows `pauli: not now (a worker did not start: t7)` after its
  heading, dim; `haetty fleet` prints it and `fleet --json` has `not_now` for each host. A start from a tab leaves one
  line in the Log, `chose pauli: 1 worker, load 0.2`.
- **`haetty fleet --self`** prints this machine's load, CPUs, available memory and tasks (what a choosing haetty reads).

**New: tasks made from outside** (D1, 2026-12-17, protocol 31). Update every machine that runs a remote daemon together
with the windows.
- `haetty mcp --tasks NAME` adds the tool `task_new { repo, brief, model? }`: the same worktree task as `haetty task new`,
  only for repositories in the new setting `mcp-task-repos`, at most 3 open at a time, a brief of at most 16 KiB, the
  record saying `by=NAME`. Without the flag the tool does not exist.
- The worker starts held: no `claude` runs until your click on the Workers line `held · by NAME · click to start`
  (dim, before the outside title) or Enter on it. `mcp-task-start = at-once` starts it from your window without the
  click, but only for the plain `claude` with no permission option on its command line; a permission default in
  Claude Code's own settings is not seen, so with one `at-once` runs an outside brief without questions.
- `haetty mcp --tasks` refuses a brief with control characters, gives one refusal text for every repository it will
  not take, counts and numbers tasks under one lock file, and is not served when an ssh login moved its settings.
- New daemon messages `CreateHeld` and `StartHeld`; a new connection role for the task tool that can only create a held
  session (with the daemon's own environment); starting needs the person's own connection.

**New: `haetty merge TASK`** (2026-12-19).
- It rebases a finished task's branch onto its base branch, runs the new setting `merge-gate` in the task's worktree (a
  program and arguments, quoted like `worker-command`, no shell; empty runs nothing), and then fast-forwards the base. A
  failed gate leaves the base where it was and says where the task's branch stands. A rebase conflict is aborted and
  changes nothing. It refuses a dirty base checkout or task worktree, a worker that is still running and an unknown
  task; it never pushes, forces, or deletes a branch or worktree.
- Its helper (P9's C11, 2026-12-16) was in the tree first, not in the command table until the gate's name was decided.

**P9** (2026-12-16).
- **`selection-esc = clear | clear-and-send`** (default `clear`, unchanged). With `clear-and-send` an Esc pressed while
  text is selected clears the selection and also reaches the program, so one press stops Claude Code. A live setting,
  also in the settings panel and as `--selection-esc`.
- **A dim mark when the sidebar cannot dock** (DESIGN §2 change, approved in PQ). With the sidebar set to dock but the
  window narrower than `sidebar-min-cols` (121 columns), a Claude Code tab's status row shows a dim `▐` beside the
  settings button, so a sidebar that only opens over the terminal is not mistaken for a missing one. It depends only
  on the window width and the settings; reference frame `sidebar-narrow`.

**Fixes.**
- **haetty's `--settings` now comes before Claude Code's other arguments** (Windows and Linux). Claude Code 2.1.351
  refuses a `--settings` after a prompt, so `claude "a prompt"` typed in a haetty tab, and every orchestrator worker,
  did not start. A `--` of the user's and what follows it stay last (before, haetty's `--settings` went after it and
  was read as text). The user's own `--settings` is still merged.
- **A tab's `PATH` gets each entry once, in its first place** (Windows: without ASCII case and a trailing `\`).
- **The key to screen clock no longer starts from a key release or a modifier** (the window forwards a release after
  every press, and nothing answers it): an idle tab logged `slow_input` of 16 and 38 seconds, and the next real key was
  measured from the stale start. A clock older than 2 s gives no sample, no `slow_input` and no count in the
  per-session summary; a key after it restarts the clock. The 16 ms budget and real slow samples are unchanged.
- **The palette's Close tab** on a tab with a running program shows its own hint, "Close tab again, or Ctrl+Shift+W,
  closes this tab" (the key route keeps "Ctrl+Shift+W again closes this tab"); running the entry again within 3 s closes,
  as the key does. A running tab never closes on one action. No reference frame shows either hint.
  `scripts/e2e/regression.sh` covers both Enters.
- **A format-on-save is not a person's edit:** the lesson signal "the person changed Claude's line" no longer fires when
  the file differs from Claude's text only in trailing whitespace (spaces, tabs, `\r` at a line's end, empty lines at
  the file's end). A real edit still counts, with or without whitespace changes beside it. No change to the look.
- **The Hosts screen's tailscale line** says `tailscale: in use by another account` when `tailscale status` fails with
  an "in use by" error (tailscaled serves one Windows user at a time); it said "service not running" and a start
  command that cannot help. Any other failure reads as before. It is a DESIGN section 2 change, approved by the person
  on 2026-12-19; no reference frame changes.
- **The update's self-check** (`haetty-update`, `flow::self_check`, `--version` of the probe or the new version folder)
  tries the start up to 8 times, 50 ms apart, when the start is refused with "Text file busy" (os error 26,
  `ErrorKind::ExecutableFileBusy`; another thread's fork held the file open for writing) (U13). No other error is
  retried; the message "the new version does not start: ..." is unchanged. What the update verifies is not changed.
- **A leading UTF-8 byte order mark in a hook or status-line payload is accepted** (Windows PowerShell 5.1 writes one):
  `Json::parse` skips one leading U+FEFF, so the daemon no longer drops such a payload as "not JSON".
- **`Client::disconnect()` alone now ends the connection on Windows.** It replaces the client's writer stream with a
  closed one, so the pipe handle is closed once the reader thread has ended (before, the writer kept it open until
  the client was dropped).
- **`haetty --version` prints the protocol:** `haetty 0.11.0 (commit C, built D, protocol 31, instance stable)`. The
  instance is still the last item, so the stable installer's check, the remote version check and the dispatch probe
  read the line as before; `fleet --json --self`'s `version` string carries the same text. `status` is unchanged.

**On Windows** (the Windows PC's branches merged since 0.10.0; records `docs/history/2026-12-17-pw6.md`,
`2026-12-17-windows-install.md`, `2026-12-17-windows-kr.md`, `2026-12-18-parity.md`).
- **The first install's defects:**
  - the sidebar no longer says "claude: haetty-headless.exe is missing" while the proxy works: it now looks at the
    daemon's proxy folder instead of beside the window's own program;
  - a window started in the system folder opens its first tab in the home folder (`%USERPROFILE%`), not
    `C:\Windows\System32`;
  - the Start menu shortcut carries the window's AppUserModelID (`install-stable.ps1`), so the taskbar and Start tie a
    haetty window to the shortcut and not to another program they saw with the same id.
- **The icon** of `haetty.exe` and its window has a black background (`#000000`, was `#23140E`); the bar, the `>` and
  the underscore are as before. Linux's icon is unchanged.
- **Processes show command lines.** The Processes screen and `haetty ps` give a window that controls the tab each
  process's command line, as on Linux (cut at 4096 characters; never to an observing client, never logged). Until now
  Windows showed the name only.
- **`haetty wait pid` holds the process from the start of the wait**, so a process ID reused during the wait no longer
  makes it run to its timeout. The same holds for the updater's wait for the old daemon. A process that may not be
  opened (another user's, an elevated one) is still looked up by ID (README "Known limits"). Linux: unchanged in
  behaviour (`PidWatch` falls back to the old check).
- **A Windows host reports its load and available memory to a choosing haetty** (`haetty fleet --self`, AD). The load
  is the number of busy CPUs over one second (Windows has no load average; two `GetSystemTimes` readings), the memory
  is the available physical memory. Before, both were unknown and a Windows host ranked after every host of equal
  workers. `haetty fleet --self` on Windows takes one second longer.
- **Reference frames and scripts:** the fourteen frames Windows lacked (PW6) and, for R8, AD, P9 and D1,
  `message-log-remote`, `palette-message-hosts`, `dispatch-log`, `dispatch-palette`, `fleet-not-now`, `sidebar-narrow`
  and `workers-held`; the twins `processes`, `fleet`, `links`, `themes`, `remap`, `leftovers` and `bridge-measure`
  (PW6), `dispatch.ps1` (choosing a host through a real sshd on Windows, the probe through `ssh.exe -oBatchMode=yes`)
  and `remote-messages.ps1`. Tests that ran on Unix only now also run on Windows: `haetty wait` for an event,
  `haetty mcp install`, and the process list (`tests/procs_windows.rs`). R8's stops file is replaced in place, the
  Windows machine name is the computer's name in lower case, and a 2.1 KiB remote message gets 20 s in
  `tests/messages.rs` (5 s ran out on a loaded Windows machine).
- **R6's named-pipe endpoint was already there:** the relay and the `attach` example already speak to the daemon over
  its named pipe on Windows (PW6, `bridge-measure.ps1`); the old "needs a named-pipe endpoint" item is closed in the
  records (`docs/history/2026-12-18-windows-r6-pipe.md`). On Windows the bridge adds 0.1 ms, the delay target held at
  20, 40 and 80 ms and missed at 10 ms in one of two passes; the idle loads match Linux (decision 19 holds).
- **The Windows choices are decided** (`docs/history/2026-12-19-decisions.md`; documents only, no code changed): a
  Windows host stays bridge-only for `remote install`, the integrated look stays Linux only, `haetty remote check`
  keeps not asking a passphrase, a password or a host key where haetty has no console, and README now says the first
  and the last in plain words. The other choices (copy-on-select to the clipboard, `integration off`, a tray balloon,
  shell integration for PowerShell and cmd) are lines of `docs/history/2026-12-17-windows-left.md` section A; the first
  three are on the branches named under "Not in this version", the shell integration is not built.
- **The git hooks run in Git Bash** (tools only): `tools/heavy.sh` takes a Windows slot through `heavy.ps1` where `flock`
  is missing, and `cargo-checks.sh` builds for the gnu target there; a commit no longer waits forever in pre-commit.

**Tooling and tests** (no change to the program).
- **Timing tests:** `haetty_testkit::wait_for` / `wait_until` wait for an event with a long limit and write the time
  waited to the test's output. The re-attach test no longer relies on how fast a shell loop prints (it failed 96 of 96
  runs at load 60 to 90 and passes now), the tailnet tests take their port with a reservation on `127.0.0.77` instead
  of bind-and-drop and ask again when the daemon's four admission slots are busy, and about 60 five to fifteen second
  limits on events are 30 s. The latency budget of the hook (250 ms) is left as it is. Record:
  `docs/history/2026-12-18-f-timing-tests.md`.
- **FC, a faster candidate check:** `tools/candidate-check.sh` judges a commit with that commit's own scripts: it
  refuses to start (exit 2) when `tools/known-gate-failures`, `known-gate-judge.sh` or `check-range.sh` beside it differ
  from the candidate's, runs every step in the tree it checks (it used to run in `$HAETTY_PROJ`, the main checkout or
  the `current-wt` folder), and gives check-range `--known-at COMMIT --fresh COMMIT`. This ends the mistake of 0.10.0's
  seventh check (RULES #173). `tools/check-range.sh` has a result store (`$HAETTY_WORK/check-store`): a commit whose
  code state, toolchain, scripts, options and machine match a stored pass is not built again (`PASS (stored: …)`); a
  stored fail is never believed, and `--fresh COMMIT` builds that commit's code state although it is stored. A change
  of the known list re-judges stored results instead of rebuilding them (RULES #174). New self-test
  `tools/test-check-range-store.sh` (in the gate); `tools/test-candidate-check.sh` reproduces the 2026-12-16 mistake
  (also under hostile `HAETTY_PROJ` and git variables). `haetty_testkit::executable_script` makes a test's fake program
  without this process holding it open for writing; the flake "Text file busy" (ETXTBSY) in `hosts::tests` and sibling
  tests is gone.
- **P9, the dev scripts' output:** `scripts/gate.sh` keeps its whole output in `$HAETTY_TEST_TMP/gate-last.log` and
  prints a summary. A passing run of 2026-12-18 printed 112 lines, 8415 bytes; it now prints 7 lines, 491 bytes. A
  failing step is shown with its first lines and its `GATE STEP FAILED` line; `GATE fail=N` is still the last line.
  `HAETTY_GATE_VERBOSE=1` prints everything. New `tools/gate-summary.sh` and its self-test
  `tools/test-gate-summary.sh` (in the gate). `tools/stage/c.sh` shows the gate's summary (a passing gate: 8 lines
  instead of 25) and leaves `gate-last.log` to the gate. `tools/check-range.sh`: a failing fmt or clippy step names its
  saved output, as a failing test did. Not changed: the polling loops in the scripts (shell, silent, no binary
  needed), the e2e scripts' `sleep`s and `tools/gate.ps1` (`docs/history/2026-12-18-token-tools.md`).
- **Checks the gate and the stage scripts lacked:**
  - The Linux test guard's self-test shows that a file with several hard links counts once against
    `HAETTY_TEST_TMP_MAX_MB` and that a copy counts again (RULES #138). The guard itself did not change: `du` has
    always counted a file once, and the Windows guard counts by file id since `37be45f`.
  - The gate checks that the hook code stays plain (RULES #12): `tools/check-hook-deps.sh` fails on `jq`, `flock` or a
    cache file or folder in `crates/haetty-cc/src/`; it passes on the sources as they are.
  - The gate's self-test loop now also runs `tools/test-check-test-portability.sh` and `tools/test-check-frames.sh`
    (RULES #140 to #142); both unset the inherited `GIT_*`, `HAETTY_*` run and limit variables at their top. The Linux
    gate has no step for `tools/check-frames.sh`: the cargo test `reftest::every_scene_has_a_windows_frame_or_a_line_in_pw`
    is the same rule, and `tools\gate.ps1` runs the script because that test is Unix only. No reference frame changed.
  - `tools/release.sh` refuses, before it builds or creates anything, a version whose CHANGELOG section has no
    "Windows: verified / unverified / known problems" line (RULES #46); the candidate check's dry run stops on it too.
    Every release section since 0.3.2 has the line. `tools/test-release.sh` (12 cases, a stub `cargo`) is in the gate.
    That check read a section as empty when the CHANGELOG went on for more than a pipe holds after it (the
    cut ended early and the broken pipe counted as a failure), so the first dry run of 0.11.0 was refused; the
    cut now reads to the end, and a case with 300 KiB of older sections is in the self-test.
  - `scripts/e2e/tabs.sh` gives the Hangul letter of its rename check a keycode of its own before it types:
    in the first candidate check the letter was lost once (`xdotool type` maps such a letter for an instant);
    the script alone passed 6 of 6 before the change, so the cause is likely, not shown.
  - `tools/stage/msg-check.sh` (the stage commit and the `commit-msg` hook) checks an issue stage's commit: on a branch
    `haetty/issue-N` the message must end with `Fixes #N` and the top section of `docs/CHANGELOG.md` must have a line
    with `(#N)` (RULES #119, #120). The signal is the branch name that `stage.sh start issue-N` already makes; other
    branches are not checked.
  - The self-tests of `check-waits`, `check-comments`, `hooks` and `gate-summary` unset the inherited `GIT_*` variables
    (`git rev-parse --local-env-vars`), `HAETTY_PROJ`, `HAETTY_HEAVY_SLOT` and `HAETTY_GATE_INNER` before the guard
    starts: a caller's `GIT_DIR` or `GIT_WORK_TREE` made all of `check-waits` and `check-comments` fail, and
    `GIT_OBJECT_DIRECTORY` broke `hooks` and `gate-summary` too.
  - **The result store's key no longer holds the hashes of `tools/check-range.sh`, `known-gate-judge.sh` and
    `scripts/test-guard.sh`** (the person, 2026-12-19: "간소화"): any edit of those scripts threw every stored result
    away, and the 0.11.0 candidate check built 128 commits again. The key holds a result version
    (`result_version` in `tools/check-range.sh`) instead, which is raised by hand when what a commit is checked for
    changes (`docs/code/tools.md`). Stores made before this change simply miss, once. Record:
    `docs/history/2026-12-19-candidate-check-tip-only.md`.
  - **The candidate check builds the tip only** (the person, 2026-12-19: "커밋을 하나하나 보지 말고 검사 돌려서 문제가
    되는 부분만 확인할 수 있게 못하나"): `tools/check-range.sh --tip-only` gives the last commit of the range the full
    checks, fresh, and every other commit its stored pass or only the light checks, printed `LIGHT` and never PASS: the
    message rules of `tools/stage/msg-check.sh` (author, no AI co-author line) and `tools/check-comments.sh` of that
    commit's own tree. If the tip fails, a bisection with the full checks names the first commit of the range that
    fails the step (at most log2 N + 3 probes, each printed and stored; "NOT MONOTONIC" instead of a loop). The total
    line counts built, stored and light commits apart. `tools/candidate-check.sh` uses it by default; `--every-commit`
    is the old way (8 hours for 0.11.0's 128 commits). Lost: a middle commit that does not build or fails a test is
    found only through a failing tip or by `push.sh`'s own check; no check of the protected-area boundary exists
    (RULES #175). `stage.sh finish`, `push.sh` and the pre-push hook still check every commit they push. New self-test
    `tools/test-check-range-tip.sh` (in the gate).

**Windows: verified:** on Windows 11, by the Windows PC and since 0.10.0 only, in the branches merged into `main`:
- the gate on `51a50ed` (all but R8's `tests/relay.rs`, fixed on `windows/2026-12-17-install`, and one wait of
  `tests/messages.rs`), and on `6085e05` (GATE fail=0, 715 tests);
- in a window on 2026-12-17 (build of `4b6872b`, PW6, `docs/history/2026-12-17-pw6.md`): the window halves of `ssh.ps1`,
  `tailscale.ps1` (OSC 7501 marks through ConPTY) and `remote.ps1`; `real-runs.ps1` without `-Real` (the editor server,
  Ctrl+C in a proxied tab, `haetty mcp`, an npm `claude.cmd` worker); `sessions.ps1`; `update.ps1`; `processes.ps1`
  (TM); `fleet.ps1` (FL, 32 of 32, a remote over the test sshd) and the four `fleet-*` reference frames; the fake Claude
  Code runs and the new reference frames; the two ten-minute soaks;
- `dispatch.ps1` 37 of 37, R8's tests and the new Windows tests, and `tools/test-hooks.sh` in Git Bash (44 of 44);
- the first install's defects by unit and integration tests on the Windows PC (not in a window).

**Windows: unverified:**
- everything that said so above and that the list does not name: `haetty merge TASK` (the integration tests run on Unix
  only), the "in use by another account" line (a fake `tailscale.exe`, cross-compiled only), `haetty --version`'s
  protocol (cross-compiled only), the whitespace rule of the lesson signal, the BOM and `Client::disconnect()` fixes
  (cross-compiled only), the black icon (read back from the `.ico`, not looked at on a Windows desktop), the Start
  menu shortcut's AppUserModelID in use, the changed timing waits and the update's retry (they compile there, clippy 0;
  not run);
- D1: the e2e `held.sh`, the Workers line, the unix-only task tests and the connection role over pipes; R8's relay
  over named pipes in a window (`remote-messages.ps1` has not run in a window);
- the Windows catch-up (processes with command lines, `wait pid`) on a build of the final tip
  (`windows-catchup.ps1`); the gate on the final tip; `processes.ps1` on the catch-up build (the screen saver held the
  desk); the sixty-minute soak and a real night of `tools/overnight-soak.ps1`; a display scale other than 100 %;
  `handoff --to new-window` in a window;
- R7's `--host` commands, `haetty remote install` and TS's tailnet way from a Windows window against a real Linux
  remote; TM by hand in a cmd tab (`x` on a child, the `top` row, Esc);
- real devices: a Linux remote from a Windows window, Windows' own OpenSSH server as a remote, a host that asks a
  password or OTP, the real Tailscale, a real Claude Code with `HOME` and `USERPROFILE` apart.

Not in this version, so neither merged nor run by kramers: the four branches named at the top.

**Known problems:**
- *Windows, carried from 0.10.0 (checked against `docs/history/2026-12-17-windows-left.md` and README on 2026-12-19):*
  - a tab closed as soon as it opens, or while its shell is starting a program (a Git Bash tab in its first half
    second, a window closed right after it restored its tabs), can leave a program and its console host behind without
    a window, or show a system "Application Error (0xc0000142)" dialog (measured, not fixed);
  - a silent console under heavy load (F1: 3 of 320 loaded runs) and the console inheritance race are accepted as known
    (the person, 2026-12-19); the soak keeps their count;
  - under Windows' own console host OSC 7501's probe goes unanswered (OSC 7501 records pass; haetty's own console host
    answers);
  - Git's MSYS `ssh.exe` first on `PATH` cannot show its questions on a remote tab's line;
  - a release `haetty remote check` cannot ask a passphrase, password or host-key question (kept, README says so);
  - a Windows host behind a POSIX sshd (MSYS, Cygwin) gets no remote tabs (README says "not served");
  - a program that the window starts at the instant a remote tab's `ssh.exe` starts can keep that tab's link from
    ending until the program ends (measured with `examples/console_inherit.rs`); its fix is on `windows/2026-12-19-sshlink`,
    which is not in this version.
- *Windows, new:*
  - the tailnet listener and `haetty remote tailnet-setup` are still not on Windows (branch `windows/2026-12-18-tn`,
    not in this version);
  - a program that sends an OSC 7501 record in the first milliseconds, before any client attached, keeps no mark until
    it sends one again (the daemon does not replay a session's last record to a later client; a product note of PW6);
  - a process that may not be opened (another user's, an elevated one) is still looked up by ID, so an ID reused during
    `haetty wait pid` makes that wait run to its timeout;
  - on Windows `copy-on-select = true` copies nothing, there is no tray balloon (only the taskbar flash; no toast), and a
    claude under a shell tab shows no `integration off` line; the first, the balloon and the line are on branches not in
    this version.
- *All platforms, new:*
  - `mcp-task-start = at-once` runs an outside brief without questions when the person's permission default sits in
    Claude Code's own settings, which haetty does not see (D1).

## 0.10.0 (2026-12-14; published 2026-12-17)

**Protocol 29** (TS raised it to 28, TM to 29). A 0.9.x daemon and 0.10.0 windows and commands refuse each other
with both versions, so update every machine that runs a remote daemon. Stages: PW5's Windows work, R6, R7, TS, D29,
B29 and TM (records in `docs/history/`, 2026-12-06 to 2026-12-14; details in the "In 0.10.0" sections below).

**Linux: glibc 2.35 or newer** (B29). The Linux binaries are linked for glibc 2.35, so they start on Ubuntu 22.04
and 24.04 (0.9.0 needed 2.43). The gate and `release.sh` fail a binary that needs more. `haetty remote install HOST`
reads the host's glibc and refuses a host older than the binary needs, before anything is copied (D29).

**New: the daemon on the tailnet** (TS).
- **Settings:** `tailnet-listen = on | observe` (off by default), `tailnet-port` (47501), `tailnet-allow`.
- **Who is admitted:** the installed tailscaled is asked who the peer is. Only your own untagged, unshared devices
  named in `tailnet-allow` are admitted, and a refusal names its reason.
- **In the window:** Enter on a Tailscale device of the Hosts screen tries the tailnet first, then the ssh bridge. The
  tab has a dim `ts`.
- **`haetty remote tailnet-setup`** installs a systemd user unit on Enter. `loginctl enable-linger` is yours to run.

**New: the process screen** (TM).
- Ctrl+Shift+K or the palette's "Processes" lists the focused session's processes. Processes that left the tree are
  found by the session's id.
- `x` ends the selected one: TERM, and `x` again within 5 s sends KILL. The daemon checks it is that session's and
  never its own program.
- A sidebar line `processes N`, `haetty ps [--json]` and a read-only MCP tool `processes`. Nothing is read while the
  overlay is closed.

**New: remote work** (R7). `haetty task new --host HOST`, `handoff --host` and `wait worker --host` run the remote's
own haetty over your ssh, after a version check. Workers lists every connected machine's tasks, and the palette has
"New task on host…". R6 measured the bridge: under 2 ms added per key, 2–4 KB/s for an idle tab.

**New on Windows** (PW5).
- `haetty bridge` runs on Windows, so a Windows machine can be a remote.
- `ssh-host.NAME.shell = posix | cmd | powershell`.
- A remote tab's ssh questions are answered on its line.
- No console windows for ssh, tailscale and git helpers.
- Claude Code's folder is taken from `CLAUDE_CONFIG_DIR`, then `USERPROFILE`, then `HOME`.

**Fixes and tests.** Tests that start shells get a home of their run, and no test can start the installed Claude
Code. Two flaky tests were fixed (the tailnet refusals test's inherited socket, the process-end test), and an end
request for a process that has ended but is not reaped yet is refused.

**Windows: verified:** PW5's items on Windows 11 (the gate, `ssh.ps1`, `tailscale.ps1`, `remote.ps1`, `bridge.ps1`
and the others listed below). **Unverified:**
- the window halves of PW5;
- R7's `--host` from a Windows window;
- TS's tailnet way from a Windows window (the listener is not on Windows yet);
- TM's job-object listing and `TerminateProcess`;
- the new reference frames (`remote-tab-ts`, `remote-tab-refused`, `remote-tab-update`, `hosts-ts-row`,
  `processes-*`, `workers-host`).

**Known problems:** PW5's Windows list below (a tab closed while its shell starts can leave a console host behind; the
OSC 7501 probe under Windows' own console host).

## In 0.10.0: TM, the process screen (2026-12-14)

**Protocol 29:** a 0.9.0 or TS window and a TM daemon refuse each other with both versions.

**New:**
- **The Processes overlay** (Ctrl+Shift+K, the palette's "Processes", or the sidebar line) lists the focused session's
  processes:
  - name, pid, cpu, memory, and the command line for a Control window;
  - processes that left the tree are still found by the session's `HAETTY_SESSION_ID`.
- **Ending a process:** `x` sends TERM, and `x` again within 5 s sends KILL. The daemon checks again that the process
  is that session's (start time, tree or marker), never the session's own program or the daemon, and only for the
  person's key.
- **The sidebar line:** `processes N` after the overlay was opened. Nothing is read while the overlay is closed.
- **`haetty ps [--json] [SESSION]`**, and a read-only MCP tool `processes` (program names only).
- Command lines go into no log or event record.

**Windows:** unverified. It lists the session's job object and ends with `TerminateProcess`; it builds and is
clippy-clean, but was not run (PW). Known problems: none.

## In 0.10.0: B29, Linux builds for glibc 2.35 (2026-12-13)

- **The Linux binaries need glibc 2.35 at most** (was 2.43), so they start on Ubuntu 22.04 and 24.04, pauli
  included.
  - They are linked with Zig's cc for `x86_64-linux-gnu.2.35` (`tools/zig-cc-glibc.sh`, `.cargo/config.toml`).
  - `acosf` now binds to its old version.
  - Rust's `pidfd_*` stay weak and unversioned.
  - `libgcc_s` is no longer needed.
- The gate and `release.sh` fail a Linux binary that needs more than 2.35.
- `haetty remote install` (D29) still checks each host against what the binary needs.

**Windows:** not affected (the Windows build is unchanged). Known problems: none.

## In 0.10.0: D29, fixes (2026-12-13)

- **`haetty remote install HOST`** now checks the host's glibc before the plan's Enter.
  - It reads the highest `GLIBC_` version the release's `haetty` needs from the ELF file itself, and asks the host
    (`getconf GNU_LIBC_VERSION`, or `ldd --version`) in the same ssh round as `uname -sm`.
  - The plan has a `glibc:` line.
  - A host below what the binary needs, or one without glibc, is refused with both versions and exit 1, and nothing
    is copied. 0.9.0 needs 2.43, so pauli (2.39) is now refused, not given a binary that cannot start.
  - The release is downloaded before the plan, since its bytes are read first. Nothing goes to the host before Enter.
- **`haetty wait worker ID --host HOST`** checks the remote's version first, as `task new --host` and
  `handoff --host` do.
- **Tests and tools:**
  - The tailnet refusals test no longer fails when the tests run in parallel: its socket was inherited by the
    children of parallel tests.
  - `push.sh` mirrors a clean copy of `HEAD` when the main checkout has uncommitted files.
  - `stage.sh start` stops when its gate fails.

**Windows:** unverified. The glibc reader is plain byte parsing and builds for Windows (clippy, `x86_64-pc-windows-gnu`),
but `remote install` from a Windows window was not run. Known problems: none.

## In 0.10.0: TS, the daemon on the tailnet (2026-12-13)

**Protocol 28** (TS): a 0.9.0 daemon and a TS window or command refuse each other with both versions. Stage TS
(`docs/history/2026-12-13-ts.md`, design/14 §14.14, decision 33).

**New:** a remote daemon can accept the window directly on its tailnet address, with no ssh login.
- **Remote config:** `tailnet-listen = off | on | observe` (default off), `tailnet-port` (default 47501),
  `tailnet-allow` (node names; empty = nobody).
- **Who is admitted:** the installed tailscaled is asked who the peer is (LocalAPI whois). Only the person's own
  untagged, unshared devices named in `tailnet-allow` are admitted. Report is never admitted, and a session made from
  the tailnet gets the daemon's environment.
- **Where it listens:** only on its own tailnet addresses, and only with tailscaled running in TUN mode on an
  untagged node.
- **In the window:** Enter on a Tailscale device row of the Hosts screen tries the tailnet first (2 s), then the ssh
  bridge. Such a tab has a dim `ts` after its host. A refusal shows as `refused by HOST: REASON`, and a host without
  ssh shows `update haetty on HOST`.
- **`haetty remote tailnet-setup`:** shows the systemd user unit that starts the daemon at login and installs it on
  Enter. `loginctl enable-linger` is printed for the person to run. `haetty status` has a line for the listener.

**Tools:** `c.sh` refuses a commit message with a second-author trailer or another author (RULES #43). A session may
replace the stable binary only after the strict check and the person's confirmation (CLAUDE.md, RULES #17).

**Windows:** verified: nothing (Linux only). Unverified: the window's tailnet way from a Windows window (it builds).
Not on Windows yet: the listener (LocalAPI named pipe, Wintun address, firewall) and `tailnet-setup`'s Task
Scheduler entry. Known problems: none.

## In 0.10.0: R6, R7 and test shells (2026-12-12)

Not in the 0.9.0 candidate (`4abb43c`). Protocol 27 then.

**New:** `haetty task new --host HOST`, `haetty handoff --host HOST` and `haetty wait worker ID --host HOST` run the
remote's own `haetty` over the person's ssh (refused before anything runs when the host has no daemon entry, another
version, or no repository or base commit there). The local sidebar's Workers lists the tasks of every connected
machine after this machine's own; the palette has "New task on host…" (DESIGN §2 change, approved; frame
`workers-host`). R7: `docs/history/2026-12-12-r7.md`.

**Measured (R6):** key to frame through `haetty bridge` adds the link's delay and under 2 ms (median, loopback and an
isolated sshd); an idle tab needs 2–4 KB/s. No compression in the protocol: ssh's `Compression yes` covers a slow link
(decision 19's recommendation, the person's to decide). `docs/history/2026-12-12-r6.md`.

**Tests:** a test that starts `script`, bash, zsh or fish gives it a home of its run and `SHELL=/bin/sh`, and
`tests/proxy.rs` ends its run after 60 s: on a machine whose `.zshenv` put the installed claude first, two tests had
started the real Claude Code (RULES #151, `docs/history/2026-12-12-test-shells.md`).

**Windows:** verified: nothing of R6 or R7 on Windows (Linux only). Unverified: `--host` and "New task on host…"
from a Windows window, R6's figures there (PW lines). Known problems: none.

## In 0.10.0: Windows work (branch `windows/2026-12-06-pw5`, merged 2026-12-12)

The Windows PC's fifth session (`docs/history/2026-12-06-pw5.md`), on `main` at `6682981` with `8503d51` merged;
merged by kramers after the 0.9.0 candidate (`4abb43c`), so not in 0.9.0; the next version carries it. Checked on Windows 11 (build 26300) with haetty built natively there.
Protocol 27, unchanged.

**New on Windows:** `haetty bridge` runs on Windows (over the daemon's named pipe), so a Windows machine can be a
remote of another window; `ssh-host.NAME.shell = posix | cmd | powershell` says which shell a host's login runs
(Windows' own OpenSSH server runs `cmd.exe` unless its `DefaultShell` says otherwise; default `posix`). Remote-daemon
tabs open from a Windows window. A remote tab's `ssh.exe` gets a console of its own without a window: its questions
(a password, a key's passphrase, a host key) appear on the tab's line and are answered there, and a given-up attempt
is ended by its handle. `tailscale.exe` is found on `PATH` or in `%ProgramFiles%\Tailscale`, and a stopped service
says "Tailscale service not running"; a change runs without `sudo`.

**Fixes (Linux and Windows; found on Windows, not run on Linux):** haetty takes Claude Code's folder from
`CLAUDE_CONFIG_DIR`, else `USERPROFILE`, and `HOME` only without one (on Windows it read `HOME` first, so a `HOME`
set for Git or MSYS pointed it at another folder than Claude Code's). The Hosts list reads the configuration of the
ssh that will be started. A lessons lock whose old file Windows is still deleting is no longer taken for a stale
lock.

**Fixes (Windows):** a release `haetty.exe` no longer opens a console window for `ssh -G`, `tailscale` and `haetty
remote check`'s ssh (the remote check gives up after 30 s and says so). The git views of a tab (R3's queries) work
with Windows paths. A Git Bash tab's `/c/...` folder (OSC 7) is read as `C:\...`; a remote tab keeps its spelling.
The lessons view's `git show` and `haetty run` open no console window either.

**Windows, verified:** the gate (fail=0 as an administrator and not, 595 tests each); without a
window: SSH tabs against a test sshd through Windows' own `ssh.exe` and Git's (`ssh.ps1` 50 of 50), Tailscale with
a fake `tailscale.exe` (`tailscale.ps1` 26 of 26), remote-daemon tabs (`remote.ps1` 23 of 23), the bridge
(`bridge.ps1` 4 of 4, a megabyte each way), ssh's questions (100 attempts per host leave nothing), OSC 7501 records
through both console hosts (20 of 20, as an administrator and not), the claude proxy's `PATH` (`proxy-tab.ps1` 104 of
104); in a window that is not elevated, on the branch's base: `focus-probe`, `tabs`, `orchestrator`, `settings`,
`diff`, `sidebar`, `coordinator`, `select`, `inline-diff`, `messages`, `title-save`, `real-claude`, `lessons`,
`kill-shells`, `update`, the two ten-minute soaks; elevated: `connections` (18 of 18, its first run).

**Windows, unverified:** every window half added here (the Hosts screen with SSH tabs, Tailscale and OSC 7501 marks
through ConPTY, remote-daemon tabs); the four real Claude Code runs (the editor server, Ctrl+C in a proxied tab,
`haetty mcp`, an npm `claude.cmd` worker); the one-hour soak (the session job object, the install lock, the
batch-file command line, a remote tab's `ssh.exe` console); a real night's soak; a display scale other than 100 %;
real devices: a Linux remote from a Windows window, Windows' own OpenSSH server as a remote, a host that asks a
password or OTP, the real Tailscale, a real Claude Code with `HOME` and `USERPROFILE` apart.

**Windows, known problems:** a tab closed as soon as it opens, or while its shell is starting a program (a Git Bash
tab in its first half second, a window closed right after it restored its tabs), can leave a program and its console
host behind without a window, or show a system "Application Error (0xc0000142)" dialog (measured, not fixed). Under Windows' own console host OSC 7501's probe goes unanswered (OSC 7501 records pass; haetty's own console
host answers). Git's MSYS `ssh.exe` first on `PATH` cannot show its questions on a remote tab's line. A release
`haetty remote check` cannot ask a passphrase, password or host-key question. A Windows host behind a POSIX sshd
(MSYS, Cygwin) gets no remote tabs. A hook or statusline payload with a byte order mark (Windows PowerShell 5.1) is
refused. A program that the window starts at the instant a remote tab's `ssh.exe` starts can keep that tab's
link from ending until the program ends (measured with `examples/console_inherit.rs`; since 2026-12-19 the window's starts are serialised, not yet run on Windows).

## 0.9.0 (2026-12-12, candidate)

**Protocol 27** (T1·P-R1 raised it to 26, R3 to 27): a 0.8.x daemon and 0.9.0 windows and commands refuse each
other with both versions. Stages T1·P-R1 (`docs/history/2026-12-06-t1-pr1.md`), R3
(`docs/history/2026-12-06-r3.md`) and R4·R5 (`docs/history/2026-12-12-r4r5.md`).

**New in T1·P-R1:** Tailscale on the Hosts screen (devices online, Tailscale SSH, last seen, this machine's state,
up and down, the exit node, `tailscale ping`; each run in a new tab on the person's Enter); OSC 7501 marks for SSH
tabs of hosts without the remote daemon. The soak's `scrollback_full` is judged by a band on libghostty.

**New in R3:** the remote daemon answers read-only queries (task records, conversations, tools, git views, lessons,
tokens) on two worker threads; a remote tab's Workers, Tools, Lessons, git lines and the diff's git views are the
remote machine's.

**New in R4:** the session browser lists the conversations of every host with `ssh-host.NAME.daemon = yes` that
answered once, beside this machine's: grouped by host and folder, the host dim; a host whose link is not up shows its
last list `as of HH:MM UTC` and no ssh is run to list it. Enter on a host's row selects its tab, attaches its detached
session or continues it there with `claude --resume ID` (`f` forks there). The first screen of the browser is the
last list received, replaced by the daemon's answer (R3 had made it empty until then); a tab's Tools, git line and
Lessons show the last answer for the same machine and folder until its own comes. A tab whose host runs another
haetty version says so with `Enter: haetty remote install HOST`; Enter opens a local tab running that command.

**New in R5:** `haetty remote install HOST [--activate]`: this haetty's own release (exact version and commit; the
signed manifest checked with the update's keys; the `x86_64-linux` asset's size and sha256) copied over ssh into the
host's `~/.local/opt/haetty/<version>-<commit>/` after the person's Enter, sha256 checked there; `~/.local/bin/haetty`
linked only when none is there or with `--activate`. Only hosts with `daemon = yes` and `uname -sm` = `Linux x86_64`;
no sudo; no daemon stopped (the person restarts it).

**Windows, unverified:** the browser's host rows and the install offer in a Windows window (reference frame
`sessions-hosts-overlay` not made there yet); `haetty remote install` from a Windows window (it installs the Linux
asset on a Linux host; not run); a Windows remote is refused (`a Windows remote: not yet (PW)`).

## 0.8.0 (2026-12-05, candidate)

**Protocol 25** (R0): a 0.8.0 daemon and 0.7.x windows and commands refuse each other with both versions (checked
with the published 0.7.1). Stages R0·R1 (`docs/history/2026-12-05-r0-r1.md`) and R2 (`docs/history/2026-12-05-r2.md`):
the remote daemon, usable from the window.

**New in R2, remote tabs:** on the Hosts screen a host with `ssh-host.NAME.daemon = yes` opens a tab of that host's
haetty daemon (Enter; `c` runs the host's command there) through one `ssh HOST haetty bridge` per host. The session
lives on the remote and outlives the connection and the window: a drop keeps the tab and its screen with `connection
lost · reconnecting` in the hint place, the tab reconnects by itself (1 s … 30 s back-off; a silent drop is seen
within 45 s), keys typed meanwhile are not sent, Enter retries at once; a refusal that will not change (host key,
refused login, another version) stops until Enter. A window started again reconnects its remote tabs from the tab
set and reattaches their sessions. ssh's password, OTP, passphrase or host-key question waits on the tab's line and
the answer is typed there (never shown or logged). A Claude Code in a remote tab reports through the remote's hooks;
the sidebar shows its lead, agents and Log. The host is dim after the tab's name and leads the sidebar.
**Not yet for remote tabs:** the git lines, Tools, Lessons, Workers and the diff's git views (R3), moving or
detaching the tab, copying a selection beyond the screen, `--resume` of a remote conversation whose session is gone.

**New:** `haetty bridge [--observe]`, what `ssh HOST haetty bridge` runs on a remote machine: the daemon protocol on
standard input and output, sessions that live on the remote and outlive the connection, the remote login's
environment for new sessions (never the local one), Report never carried, `--observe` Observe only; a client of
another version is answered with both versions. `ssh-host.NAME.daemon = yes|no` (default `no`): nothing of haetty is
started on a host without `yes`. `haetty remote check HOST`: the remote daemon's protocol and sessions through the
bridge. An Observe connection through a bridge sees hidden sessions as their id only.

**Fixes (Linux and Windows):** a window started inside tmux (or another terminal) gave its tabs and workers that
terminal's `TERM` and `TMUX` (and `COLORTERM`, `TERM_PROGRAM`), which won over haetty's own: an SSH tab's remote shell
got `TERM=tmux-256color` and Claude Code lowered its colours on seeing `TMUX`; now every tab gets `TERM=xterm-256color`
and no `TMUX` whatever the window was started from (since 0.1; found by 0.8.0's first candidate check, run in tmux).

**Windows, unverified:** the bridge over the named pipe and under Windows' OpenSSH; the remote command is POSIX shell
words (a Windows or fish login shell on the remote is not served yet); remote tabs in a Windows window (reference
frames `remote-tab-lost`, `remote-tab-asks` not made there yet; ssh's questions cannot be answered on a remote tab's
line: no terminal for `ssh.exe`, so only key and agent logins work).

## 0.7.1 (2026-12-04, candidate)

The Windows work of `windows/2026-12-05-pw4` merged after 0.7.0 (the next section) and the Linux work of its merge
(`docs/history/2026-12-04-pw4-merge.md`); checked on Linux under the P1c rule. **Protocol 24, unchanged**: a 0.7.0
daemon and 0.7.1 windows and commands work together.

**Checked on Linux now** (the branch only type-checked it there): the keypad with Num Lock off sends the navigation
keys in a tab on X11 (`scripts/e2e/keypad.sh`, both engines; 0.7.0 sent nothing for them), Num Lock on sends the
digits in the normal and the application keypad mode as before; the keypad's 5 with Num Lock off still sends
nothing on Linux (winit gives that key no name).

**Fixes (Linux and Windows):** a tab's folder reported by OSC 7 has its `%XX` escapes decoded (a folder with a space
or Hangul, as Ubuntu's shell startup reports it, was used escaped); on Windows `file://host/C:/x` is `C:/x` (was
`/C:/x`). `worker-command` quoted as a whole (`"claude --model opus"`) still names one program, and starting a worker
(`haetty task new`, `haetty handoff`, the palette's "New task") now says so in one line with the way to write it.
The integration tests end their daemon and its sessions when a test fails (one was left running).

**Fixes (Windows):** a worker whose program is not Claude Code, started from cmd or PowerShell (which hand it
`Path`), keeps its own `Path` behind the proxy folder (the daemon looked for `PATH` only; protected area, approved).

**Windows, unverified:** everything of this section (the Windows PC's list: the record's "For the Windows PC").

## In 0.7.1: Windows work after 0.6.1 (branch `windows/2026-12-05-pw4`)

The Windows PC's fourth session (`docs/history/2026-12-05-pw4.md`), on `main` at `1774cb3`; kramers merges it and
gives it a version. Checked on Windows 11 (build 26300) with haetty built natively there. Protocol 24, unchanged.

**Fixes (Linux and Windows; found on Windows, not run on Linux):** the keypad's arrows, Home, End, Page Up, Page
Down, Insert and Delete work in a tab with Num Lock off (they typed nothing; the overlays were not affected).
`worker-command` in the config file is read as written, so `worker-command = "C:\Program Files\nodejs\claude.cmd"`
alone, or a line whose last word is quoted too, names that program (the line syntax took the first and the last
quote off and the path was split at its space); **a value quoted as a whole (`worker-command = "claude --model
opus"`) is one word now and does not start.** `haetty mcp` no longer exits at the end of its input before a
running call's answer is written. The Connections screen counts the user's hooks once when the project is the
home folder.

**Fixes (Windows):** a worker of `haetty task new` started from cmd or PowerShell no longer keeps the coordinator
tab's `claude` proxy first on its `Path`. A batch file as a tab's or a worker's program (npm's `claude.cmd`) gets
every argument whole: `&`, `|`, `<`, `>`, `%` and quotes no longer break its line, and the prompt of `task new`
and `handoff` is no longer cut at its first line break (its line breaks arrive as spaces: a batch file's line
cannot hold one). A command that starts the daemon no longer leaves the reader of its output waiting until the
daemon ends. A task is found by its worktree, the diff view shortens a file's path, and the Connections screen
finds a project's local servers in `.claude.json`, however the folder is spelled (drive-letter case, `\` or `/`, a
separator at the end; for `.claude.json` also a `\\?\` prefix); a network folder in several spellings is one
project in the session browser. `haetty mcp install` prints a line cmd, PowerShell and Git Bash all run (the path
in double quotes, no `\\?\`), and its question can be answered in a tab. `haetty mcp` passes over a byte order mark
before the first request (PowerShell sends one).

**Windows, verified:** the gate (GATE fail=0, 507 native tests, as an administrator and not, at the last code
commit; a later run failed one PTY test of the last stage that depends on how it is started: the record); last night's catch-up in a window, elevated, on the branch before
this one: `focus-probe`, `tabs`, `orchestrator`, `settings`, `diff`, `sidebar`, `select`, `inline-diff`,
`messages`, `title-save`, `lessons`, `sessions`, `kill-shells` passed, and of the panel's update every line of the
versioned install (check over HTTPS, download, install, Restart now, the tab back, confirmation, Roll back, a
version that ends at once rolled back by itself); without a window: 3000 sessions opened and closed leave the
daemon's handles (167 → 171) and job objects (0 → 0) where they were; `haetty mcp` gives the same bytes through
pipes, cmd, both PowerShells and Git Bash under code pages 949 and 65001 (UTF-8, one `\n` a line, a Hangul folder
intact); `haetty handoff --to x` and eleven other refused command lines exit 2 through `haetty.exe` and the proxy
folder's console `haetty.exe` (`proxy-tab.ps1` 83 of 83); a Claude Code named by its `…\claude\versions\X.Y.Z`
path starts and gets its settings; the reference frames `connections-overlay` and `tools-sidebar`.

**Windows, unverified:** the one-hour soak (the session job object, the ConPTY install lock, the batch-file
command line); in a window: `coordinator`, `real-claude` and the single-file update after their fixes, the
ten-minute soaks with the short soak's numbers, `connections.ps1` (new), a real keyboard's keypad; a run that is
not elevated; a real Claude Code (starting `haetty mcp`, an npm `claude.cmd` as a worker, the folder it reads its
configuration from when `HOME` and `USERPROFILE` differ).

**Windows, known problems:** a batch-file program whose folder is a network path starts in `C:\Windows`
(`cmd.exe` refuses such a folder as its own and says so in the tab). Behind the install's junction a running
haetty names the junction path for itself, so after an install without a restart a new window and the hook
commands are the new version against the old daemon. PowerShell's own pipeline into the windowed `haetty.exe`
(`… | haetty mcp`) gets no line back; inside a haetty tab, or with redirected files, it works.

## 0.7.0 (2026-12-04)

Stage P6 (`docs/history/2026-12-04-p6.md`); checked on Linux under the P1c rule. **Protocol 24, unchanged**: a 0.6.1
daemon and 0.7.0 windows and commands work together (a running 0.6.1 daemon may stay; new windows use it).

- SSH and Tailscale (README, "SSH and Tailscale"): the Hosts screen (palette `SSH: connect`) lists the hosts of
  `~/.ssh/config` and the devices of `tailscale status` in one list; Enter connects in a new tab with the system's
  `ssh`, `c` runs Claude Code there; `haetty ssh [--claude] HOST`, `haetty ssh --list [--json]`; settings
  `ssh-host.NAME.dir` and `ssh-host.NAME.command`. The remote shell gets `COLORTERM` and `TERM_PROGRAM` without a
  server setting. An SSH tab shows its host dim in the tab bar and the sidebar; a dropped connection keeps its tab
  with "connection lost · Enter to reconnect".
- Observe-only adapters (`haetty_proto::ObserverClient`, so `haetty mcp`): a session whose observing is off is listed
  as its id alone (`observable: false`, every other field empty); before, the list carried its folder, arguments,
  title and PTY. haetty's own commands still see every session. `haetty mcp`'s `workers` lists a task only while its
  worker's session is observable (before, a task whose session had gone was listed as ended).
- Windows: unverified. It builds and lints; SSH tabs with Windows' `ssh.exe`, the drop code through ConPTY and the
  Windows reference frames `hosts-overlay`, `ssh-tab-lost` are on the PW list (the Windows gate fails on the two
  frames until the Windows PC adds them). The daemon's private files now use the shared `owner_only` (same access
  list as before; to be run there).

## 0.6.1 (2026-12-03)

The Windows work of `windows/2026-12-04-pw3` merged after 0.6.0 (the next section), and the Linux fixes of its merge
(`docs/history/2026-12-03-pw3-merge.md`); checked on Linux under the P1c rule.

**Protocol 24** (0.6.0 speaks 23): every session names its PTY backend (`SessionInfo.pty`; `haetty status --json`
gives `"pty"` for each session, `"unix-pty"` on Linux). A 0.6.0 window or command and a 0.6.1 daemon refuse each
other with "a haetty daemon of another version is running (protocol version 24, daemon speaks 23)" (checked both
ways with the published 0.6.0); after updating, close haetty's windows so the old daemon exits (10 s), or end it.

**Fixes (Linux and Windows):** a command line that cannot be used (`haetty handoff --to elsewhere`, a missing value,
`haetty task` alone) exits 2 instead of 0; the usage text is the same, and `--help` still exits 0.
`worker-command` keeps a word in double or single quotes whole, so a worker program in a folder with a space can be
named (`"/opt/my tools/claude" --model opus`). The session browser puts a conversation whose transcript names no
folder into the project of the other conversations of its transcript folder, not into a group of its own. A window
opened by `haetty handoff --to new-window`, and `haetty mcp install`'s registration, name the executable's path also
after it was replaced in place (no `… (deleted)`). The "daemon of another version" message lost a run of spaces.
On Linux the session browser shortens folders under `HOME` only (the branch had it try `USERPROFILE` too).

**Development:** the Linux gate fails when a reference scene has no Windows frame and HANDOFF's PW list does not
name it (RULES #142; 0.4.5 and 0.5.0 failed the Windows gate for that); `tools/check-range.sh` runs the gate's test
portability step for each new commit (RULES #143), after P5's toolset test failed that step on `main` (fixed).

**Windows:** what the next section says (verified, unverified, known problems); the Linux fixes above are unverified
on Windows.

## In 0.6.1: Windows work after 0.5.0 (branch `windows/2026-12-04-pw3`)

The Windows PC's third session (`docs/history/2026-12-04-pw3.md`), on `main` after the PW2 merge; merged by kramers
after 0.6.0 (`6105d60`).
Checked on Windows 11 (build 26300) with haetty built natively there. **Protocol 24** (a session names its PTY
backend).

**Fixes (Windows):** a daemon that is killed or crashes no longer leaves programs of its tabs running: every
session's programs are in a job object that ends with the daemon (before, a program that was just starting when the
daemon died stayed behind with its console host; seen with Git Bash, cmd and PowerShell tabs). A tab that is closed
and a daemon that exits by itself end what they ended before. `haetty handoff --to new-window` no longer keeps the
command that called it waiting until the new window closes, and its request names the summary file so that Git Bash
reads the same file. The session browser shows one project for a Windows folder in any spelling (drive-letter case,
`\` or `/`, a separator at the end) and shortens the home folder in each of them.

**Changes (Windows):** a tab whose session runs in Windows' own console host, because the ConPTY haetty ships could
not be written or loaded, has a dim `†` after its number in the tab bar, and `haetty status` names the host under
such a session (`status --json`: `pty` for every session, on Linux too). The settings file the claude proxy writes
when `claude --settings X` is typed in a shell tab is the user's alone, like the daemon's own files.

**Windows, verified:** the gate (GATE fail=0, 450 native tests, as an administrator and not; the published 0.5.0
fails one Windows test, the missing reference frame `sessions-overlay`, added here); a real daemon with cmd, Windows
PowerShell and Git Bash tabs ended by its PID, also while the tabs start programs: nothing left
(`tests/daemonkill.rs`, `daemon-kill-shells.ps1` 12 of 12; the unfixed build fails both); the session browser's
`haetty sessions --json` over 508 fake transcripts with Windows paths (`sessions.ps1 -NoWindow`, 31 of 31: 16–18 ms
from the saved index); `proxy-tab.ps1` 71 of 71; the dim mark seen once in a window.

**Windows, unverified:** the one-hour soak the job object asks for (a PTY-layer change); everything that sends keys
to a window (`tools/windows-catchup.ps1`: the session browser's overlay, the panel's update, `orchestrator`,
`settings`, `sidebar`, the soaks); a second window from `handoff --to new-window`.

**Windows, known problems:** with the job, a daemon of another instance started from a tab (`tools\dev-run.ps1` in
a stable tab) ends when that tab's daemon is killed, and so does a program with a window of its own started from an
open tab (the person's decision, the record's "For the person"). `integration off` does not show in the session
browser on Windows.

**Development tools (Windows):** `tools\gate.ps1` runs `tools/check-test-portability.py` where a Python runs;
`tools\overnight-soak.ps1` runs without WSL (the Windows soak only, `-DryRun`); `scripts/e2e/windows/sessions.ps1`
and `daemon-kill-shells.ps1`, both in `tools\windows-catchup.ps1`.

## 0.6.0 (2026-12-03, candidate)

Stage P5 (since 0.5.0), with the Windows work of `windows/2026-12-03-pw2` merged after 0.5.0 (the next section); the
candidate is checked on Linux under the P1c rule (`docs/history/2026-12-03-p5.md`).

**haetty as an MCP server (stage P5):** `haetty mcp` is a Model Context Protocol server on standard input and output
for Claude Code and other tools, read-only: `sessions`, `screen`, `events`, `wait`, `workers`, `agents`, `run_log`.
It sees only the tabs that allow observing (a hidden tab's id is answered like an unknown one), connects to the daemon
as an observer and never starts one; nothing it does types into a tab, makes a task or answers a permission question.
`haetty mcp install [--scope user|local|project]` shows Claude Code's own `claude mcp add` and runs it after Enter;
`uninstall` removes it. How other tools attach, the event log's format and what an HTTPS-only tool would need:
`docs/CONNECT.md`.

**Connections (stage P5):** the palette's `Connections` shows what Claude Code has connected for the tab's project —
MCP servers by scope (state "unknown" until checked), skills, commands, subagents, plugins, hook events by name —
read from Claude Code's files, never written. Each row's Enter runs Claude Code's own command in a new tab (`claude mcp
get`, `list`, `remove … --scope` after `x`, haetty's own registration); "Add a server…" types `claude mcp add` in a
shell tab for you to finish. The sidebar's Tools section lists the servers when something is connected.

**Windows:** unverified (`haetty mcp` with piped standard input and output from the windowed executable, `mcp install`
finding `claude.exe`, the Connections screen; no Windows reference frames for `connections-overlay` and
`tools-sidebar` yet). Known problems: those of the next section.

## In 0.6.0: Windows work after 0.4.5 (branch `windows/2026-12-03-pw2`)

The Windows PC's session after the PW merge (`docs/history/2026-12-02-pw2.md`); no change of what haetty does for
its user. Checked on Windows 11 (build 26300) with haetty built natively there. Merged into `main` by kramers on
2026-12-03 (`docs/history/2026-12-03-pw2-merge.md`): the Linux gate, check-range and run-all on the merge.

**Fixes (Windows):** sessions that start at the same moment in one process no longer overwrite each other's copy
of the embedded ConPTY files (a half-written `OpenConsole.exe` or `conpty.dll`: "CreatePseudoConsole failed …
0x80070020", or a session silently running in Windows' own console host); the daemon starts its sessions one after
the other, so it showed in the engine's tests, 7 of 25 runs.

**Windows, verified:** the gate is green again on the merged `main` (0.4.5 itself fails four of its Windows tests:
two tests put a Windows path into JSON unescaped, one started a session without Claude Code's state, and stage PL's
three scenes had no Windows reference frames; nothing in the product); the update tests use the real HTTPS client
(Schannel with the test CA) against the TEST-ONLY release server, which now runs on Windows (rustls, in test builds
only: no shipped binary holds it, sizes and DLLs as before); `update.ps1 -SetupOnly` (a version folder and junction,
`update --check` over HTTPS finds the newer release); `haetty send` typed in a cmd, pwsh 7 or Git Bash tab passes
`%`, `&`, a quote, Hangul and an empty argument whole (`proxy-tab.ps1`, 71 checks); the lessons file's lock on NTFS
(48 of 48 notes from 8 writers at once, six rounds); the test files that were Unix only run on Windows now
(`ipcfuzz`, `instances`, `migrate`, `proxy`, `shell`'s bash half with Git Bash, `session`, `vtfuzz`: the gate's
native tests went from 392 to 413); the published 0.4.5 zip (sha256, signature, `--version`,
DLLs) and `proxy-tab.ps1` with its two executables, 71 of 71.

**Windows, unverified:** everything that needs a window, none of it run in this session (the desktop was in use):
the panel's update with Restart now and Roll back (`update.ps1`, now without WSL), the new `title-save.ps1`,
`real-claude-check.ps1` and `lessons.ps1`, `sidebar.ps1`'s saved name `cmd`, `orchestrator`, `settings`,
`focus-probe`, the soaks (one run of `tools/windows-catchup.ps1` covers them).

**Windows, known problems:** a daemon that is killed or crashes can leave a session's programs and their console
host running (seen with a Git Bash tab's `bash.exe`; closing the tab the normal way leaves nothing; Linux leaves
nothing, `scripts/e2e/daemon-kill-shells.sh`). Windows
PowerShell 5.1 splits an argument that holds a double quote before any program sees it (`haetty send 'say "hi"'`):
use pwsh 7 or cmd for such a message.

**Development tools (Windows):** `scripts/test-guard.ps1` sweeps old run folders at each start and refuses a full
test folder, as on Linux (`Invoke-HaettySweep`; an owner counts as alive only when its process started before the
folder was made); `Wait-HaettyProcess` and `tools/check-waits.sh`, which now reads `*.ps1` too, leave no wait
without a time limit; the Windows GUI scripts remove their run folder at their end (all but `daemon-crash.ps1`);
`tools/gate.ps1` type-checks the Linux code (clippy for `x86_64-unknown-linux-gnu`: tests and examples, then the
shipped graph; without the Ghostty engine); `tools/build.ps1 -UpdateTest`; the update tests' server also listens on
::1 (the five tests: 60 s before, 6 s now).

**Development tools (Linux, the merge):** the gate's step `tools/check-test-portability.py` fails on the two ways a
test written on Linux broke the Windows gate (a path put into JSON unescaped; Claude Code's integration on a plain
shell session in a daemon without `haetty-headless` beside it); `scripts/e2e/daemon-kill-shells.sh` in run-all (a
SIGKILL to the daemon leaves no process of a zsh or bash tab, nor of a `claude` started there through the proxy).

## 0.5.0 (2026-12-02, candidate)

Stage P4 (since 0.4.5); the candidate is checked on Linux under the P1c rule (`docs/history/2026-12-02-p4.md`).

**Sessions (stage P4):** a session browser over the terminal — the palette's `Sessions`, Ctrl+Shift+O, or a click on
the sidebar's top line — lists every Claude Code conversation from its transcript, grouped by project, newest first:
name, branch, last activity, state (open, detached, closed, integration off), model, tokens, subagents. Enter goes to
the conversation's tab or continues it in a new tab (never in two at once); `f` forks it with Claude Code's
`--fork-session`; `d` shows its last file change in the diff overlay; `r`, `p`, `h` name, pin and hide it in haetty's
state folder only; `/` filters. `haetty sessions [--json]` lists the same (observe only). Transcripts are only read,
by what grew since the last read; no message body is shown or kept (the start of the first prompt names an untitled
one). A claude started outside the proxy is found by its project and shown as `integration off`.

**Claude Code tabs:** a tab started with the native installer's versioned executable (`…/claude/versions/X.Y.Z`, the
file the `claude` link points at) gets haetty's integration like `claude` (protected area, approved).

**Windows:** unverified (the session browser builds; transcripts under `%USERPROFILE%\.claude`; `integration off`
needs `/proc` and is never shown there).

## 0.4.5 (2026-12-02, candidate)

Stage PW's Windows work (the Windows PC, branch `windows/2026-12-02-pw`, merged into `main` by kramers) and the Linux
fixes after the merge (since 0.4.4); the candidate is checked on Linux under the P1c rule
(`docs/history/2026-12-02-pw-merge.md`; the Windows work: `docs/history/2026-12-02-pw.md`).

**Fixes:** a tab's name in the tab sets (last, previous, closed, saved sets) is the person's name, Claude Code's
session name, `repo:branch` or the program's name, never the title the program sets: a shell that shows the running
command in its title (cmd, a zsh `preexec`, a bash DEBUG trap or PS0) wrote that command line, keys and prompts
included, to disk. What the window shows is unchanged; a line an older version saved leaves `last` at the next save
and the other sets as they are rewritten (`closed` keeps an old entry until it is reopened or pushed out). `haetty
lesson encoded --rule N` changes nothing when the RULES.md row cannot be found (it marked the lessons encoded first).

**Development tools:** each test run starts by removing old leftovers in `HAETTY_TEST_TMP` (kept failed runs after
24 hours once their owner ended; a test process's `haetty-test-<pid>-*` folder an hour after it ended) and refuses to
start when the folder holds more than `HAETTY_TEST_TMP_MAX_MB` (4096); the gate does the same first; no script waits
for a process without a limit (`haetty_reap`; the gate's `tools/check-waits.sh`). `scripts/e2e/real-claude.sh` answers
Claude Code's folder-trust question and starts a versioned claude through a link named `claude` for real runs,
checked by `real-claude-check.sh` without a real claude; `title-save.sh` checks the tab names above.

Windows, as the Windows PC checked it on Windows 11 (build 26300) with haetty built natively there:

**Windows, verified** (native build, this PC): the build without WSL (`tools/build.ps1`, `tools/gate.ps1`; system
DLLs only; the gate's native tests all pass, now with `permission`, `daemon`, `update`, `ide` and `messages` on
Windows too); `claude` typed in a cmd, PowerShell 5.1, pwsh 7 or Git Bash tab gets haetty's integration with a release
build (`claude.exe` in the tab's proxy folder, a link or copy of `haetty-headless.exe`; `proxy-tab.ps1`, 67 checks:
values with `%`, `&` and `"` whole, Git Bash's shell integration against a `.bashrc` that puts the real claude
first); `haetty` in a tab is the running build with its output, exit code and Ctrl+C (`haetty.exe` of the proxy
folder); the restored `claude … --resume` line is quoted for cmd, PowerShell 5.1 and pwsh; a cmd tab's saved name
no longer keeps the command line cmd puts into its title (its first fix; the general rule above is unverified there); the update layout lists version folders only (the
junction `current` and a staging folder are never pruned or rolled back to) and the panel's install retries the
rename while a reader holds the folder; a single-file update also replaces `haetty-headless.exe` (unit test); the
embedded ConPTY of a dev or test instance goes into its own folder; the editor server starts on Windows (OS random,
the process check, a lock file only the user can read, also as a non-administrator; `tests/ide.rs` end to end with a
fake claude); full paths match with Windows spelling; every reference frame has a Windows version; `install-stable.ps1`
builds natively and installs both executables with `haetty install-layout`; the published 0.4.3 Windows zip (sha256,
signature, `--version`, DLLs); GUI scripts run one by one on an idle desktop: `tabs`, `diff`, `coordinator`,
`select`, `inline-diff` (Claude Code's edit blocks through ConPTY matched as on Linux), `messages`; the Windows GUI
scripts' idle check (it was wrong after any sleep).

**Windows, unverified:** the panel's update with Restart now and Roll back (`update.ps1` needs a Windows release
server), `orchestrator`, `settings`, `sidebar` (after its fixes) and the soaks in one catch-up run, anything at a
display scale other than 100 % or from a non-elevated window, a real Claude Code (the editor server, Ctrl+C twice in a
proxied tab), test builds trusting the test CA through Schannel (checked on 2026-11-17), the Unix-only tests not ported
(`shell.rs`, `session.rs`, `vtfuzz.rs`, `ipcfuzz.rs`, `instances.rs`, `migrate.rs`, `proxy.rs`).

**Windows, known problems:** no shell integration in cmd and PowerShell (README); `copy-on-select = true` copies
nothing on Windows; a restored line in cmd or PowerShell 5.1 carries no saved arguments when one of them holds `%`
(cmd) or `"`; `Client::disconnect()` alone does not end a connection on Windows (dropping the client does; haetty
drops it); `test-guard.ps1` has neither the sweep nor the size limit, and the `.ps1` scripts no `haetty_reap`
(the PW list).

## 0.4.4 (2026-12-01, candidate)

Stage PL's path from hand corrections to checks, and the new icon (since 0.4.3); the candidate is checked on Linux
under the P1c rule (`docs/history/2026-12-01-pl.md`).

**Lessons** (stage PL; README "Lessons"; DESIGN §2.1, §13.11): when the person corrects Claude Code by hand — a
rejected edit at its permission question, a turn cut with Esc, a line Claude wrote changed by the person, the same
command failing twice, the same lines edited three times — haetty sees it in the hooks it already receives and puts a
dim `✎` on the tab's first line in the sidebar (protocol 23: `ClaudeInfo.correction`; nothing is recorded by itself).
Ctrl+Shift+N, the palette's "Note a correction" or the mark opens a note line: the note, then its group (Tab: an
incident). Notes are kept in the repository's `.haetty/lessons.tsv` with the place, the kind and, as evidence, only an
edit snapshot's id or a commit. The sidebar's Lessons section counts `docs/RULES.md`'s rules and shows `encode: <group>`
for a group noted twice (or once as an incident); the Lessons overlay lists the notes (Enter: evidence, `e`: encode, `x`:
drop, `m`: move). `e` or `haetty lesson encode GROUP` starts a worker in a new worktree with a summary of the group;
its verified report naming `CHECK: <name>` turns the group encoded. `haetty lesson add|list|show|drop|move|encode|
encoded`; `encoded --rule N` changes a `none` row of `docs/RULES.md`. A later failure that names the check: "caught by
<group>" in the sidebar's Log.

**Also:** `haetty send --wait` (returns when the message is delivered; 124 after the time limit). A handed-over or
encoding task shows a `summary` line in Workers that opens its summary read-only (PT's proposal). **The icon**: no
gradients; the bar and `>` #C8531F on #23140E, the underscore #B4B2AF (the person's drawing).

**Development tools:** `tools/stage/push.sh` refuses to push commits that name an AI co-author or generator (RULES
#43; made by the first real encode worker, `tools/test-push-attribution.sh`); the lessons tests compare
`docs/RULES.md`'s rows with its own footer.

**Fixes:** the lessons look for the nearest `docs/RULES.md` from the tab's folder up to the repository's top (a
project in a folder of its repository, as haetty is here).

**Windows:** unverified for this commit; its build and clippy pass for `x86_64-pc-windows-gnu` (the gate). Not run on
Windows: `lessons.sh` (Unix only), the `lessons-*` reference frames (Linux only), the lessons file's lock on NTFS, and
everything 0.4.3 lists.

## 0.4.3 (2026-11-30, candidate)

Stage PT's messages and hand-over between sessions (since 0.4.2); the candidate is checked on Linux under the P1c
rule (`docs/history/2026-11-30-pt.md`).

**Messages between sessions** (stage PT; README "Messages between sessions"; DESIGN §8.6): `haetty send`, `haetty
ask`, `haetty handoff`. The daemon queues a message and delivers it as one program paste and one Enter when the
receiving tab's turn has ended — never during a permission question, never into the person's unsent line, one per
turn (protocol 22: `SendMessage`, `CancelMessage`, `SetReceive`, `GetMessages`). An ask waits for the next message
sent to the asking tab, which is stored as its answer (never pasted). A worker made by `haetty task new` or `haetty
handoff` knows its coordinator (`HAETTY_COORDINATOR`). `haetty handoff` has the tab write a hand-over summary, then
starts a new session with it, recorded as a task with a parent (`haetty wait worker`). Marks: a dim `✉` on a tab with
messages waiting, the sidebar's `messages` line, Workers' `asks` line with an answer prompt, `↳` for a tab's own
tasks. Palette: "Stop messages to this tab", "Receive messages in this tab", "Move tab to new window" (a second window
for one session; it never writes the tab sets).

**Fixes:** main's gate failed on "exec bits" since PK (two scripts' mode never reached git; bfa3659); the palette's
"message" chose "Stop messages to this tab" before "Message the worker" (found by the candidate check's
`orchestrator.sh`; the two message actions now come after it).

**Windows:** unverified for this commit; its build and clippy pass for `x86_64-pc-windows-gnu` (the gate). Not run on
Windows: `tests/messages.rs` and `messages.sh` (Unix only), "Move tab to new window", and everything 0.4.2 lists.

## 0.4.2 (2026-11-22, candidate)

Stage PD's side-by-side diff in the chat (since 0.4.1); the candidate is checked on Linux under the P1c rule
(`docs/history/2026-11-22-pd.md`).

**Claude Code's edit blocks side by side** (stage PD; README "Edit blocks side by side"; DESIGN §2.5): when the
program area is at least `inline-diff-min-cols` (110) columns wide, a docked sidebar counted, haetty redraws the red
and green edit block Claude Code draws in the conversation (and inside its permission question) side by side in the
same place: before left, after right, line numbers on both sides, changed words in a deeper tint, long lines cut with
`…`, a dim `⇄` on the block's header row (a click turns that block back; a click on the file's name opens the diff
overlay). Only a block whose every visible row matches one edit the hooks reported is redrawn; the program, its
output, the terminal's size and what `haetty screen` reads do not change. `inline-diff = split | unified` (default
split), the palette's "Toggle inline diff layout". A selection over the block copies the side of the drag. The
daemon keeps each session's newest 64 edits in Claude Code's shape (protocol 20, `GetPatches`, read-only).

**Fixes:** the ide test's wrong token is always wrong (1a74f43, in 0.4.1's check). e2e scripts clear the markers of
the haetty tab they run in (0.4.1).

**Windows:** unverified for this commit; its build and clippy pass for `x86_64-pc-windows-gnu` (the gate). Not run on
Windows: the inline diff (`inline-diff.sh` is Linux only; no Windows reference frames `inline-diff*`), and everything
0.4.1 lists.

## 0.4.1 (2026-11-21, candidate)

Stage PX's text selection and copy, and stage P3c's editor connection (both since 0.4.0); the candidate is checked on
Linux under the P1c rule (`docs/history/2026-11-21-px.md`).

**Text selection and copy** (stage PX; README "Selecting and copying"): haetty selects text itself. A drag selects
cells (a wide character always whole), a double click a word, a triple click the whole soft-wrapped line, Shift+click
extends, Alt+drag selects a rectangle, and a drag past the terminal's top or bottom scrolls into the scrollback.
Ctrl+Shift+C (palette "Copy") copies to the clipboard; `copy-on-select = true` (default) also puts a finished
selection into the primary selection, which a middle click pastes. A selection keeps its text while new output pushes
it up; Esc, typing (`selection-clear-on-typing`), a click outside it or the program rewriting it clear it. Programs
that use the mouse get it as before; Shift+drag selects over them. The diff overlay and an agent's record can be
selected too. `selection-word-chars` sets the word ends. Selections beyond the screen are read in the background, at
most 16 MiB. Protocol 19 (`GetRows`, read-only).

**haetty as Claude Code's editor** (stage P3c; `ide-integration = true`, off by default; Linux): Claude Code can show
its Edit and Write proposals in an editor over a local connection, as VS Code's extension does. With the setting, each
new Claude Code tab (and `claude` typed in a shell tab) gets haetty as that editor: a WebSocket server on `127.0.0.1`
with a new token and a lock file that names no folder. When Claude Code asks whether to make an edit, the diff
overlay opens on the proposal; `a` accepts and `d` rejects, as the person's own input (the permission mark goes, the
input hold stays until the turn ends), Esc leaves the question in the terminal. Claude Code writes the file, never
haetty. The protocol is unofficial and may break with any Claude Code release (checked with 2.1.329); if the
connection fails nothing changes. Protocol 18. `tools/release.sh` is executable again, and inside a Claude Code session
it leaves the release notes beside the assets for the printed `gh` command.

**Windows:** unverified for this commit; its build and clippy pass for `x86_64-pc-windows-gnu` (the gate). Not run on
Windows: text selection and copy (`select.sh` is Linux only; Windows has no primary selection, so `copy-on-select =
true` copies nothing and a middle click pastes nothing there). Not on Windows at all: the editor server (the setting
does nothing there yet). Known problems as in 0.4.0: the claude proxy does not work with release builds and the
settings panel cannot install an update (stage PW).

## 0.4.0 (2026-11-20)

Stage PH's harness screen (`claude` typed in a shell tab becomes a Claude Code tab, the sidebar with a conversation's
agents, All agents, `haetty agents`; `docs/history/2026-11-17-ph-harness.md`), and after it the diff overlay (PM), the
coordinator commands (P2b), the shell integration and the sidebar's keyboard (PI). The first 0.4.0 candidate, `98a9b71`
(2026-11-19), was never tagged; the candidate is now stage PI's last commit, checked on Linux under the P1c rule
(`docs/history/2026-11-20-pi.md`, "I3"). The person tagged it `haetty-v0.4.0` on 2026-11-20, built the release and
installed it.

**Windows:** unverified for this commit; its build and clippy pass for `x86_64-pc-windows-gnu` (the gate). Not run on
Windows: the claude proxy, the sidebar, the diff overlay, the coordinator commands and the sidebar's keyboard (stage PW;
`diff.sh`, `coordinator.sh` and `sidebar.sh` are Linux only). Not on Windows at all: the shell integration (the
daemon makes no startup folder there) and `haetty` in the proxy folder. Known problems: the claude proxy in shell tabs
does not work with release builds (`haetty.exe` is a GUI-subsystem program, so the proxy has no console: no
`--settings` is added and the real claude opens in a console of its own; Windows record `checks/windows-2026-11-17`,
D3); the settings panel cannot install an update (the version folder's rename is refused while the panel reads the
folder, and the junction `current` is listed as a version; the fixes are on `windows/2026-11-17-fixes`, not merged).
Both wait for stage PW.

### Added

- `claude` typed in a shell tab becomes a Claude Code tab: a proxy folder first on every tab's `PATH` runs your real
  `claude` with your arguments and the same observing `--settings` a Claude Code tab gets (not for `-p`, `--bg`,
  subcommands such as `mcp`/`update`, output that is not a terminal); the tab is a shell tab again when it ends; a
  restored tab set resumes its conversation in the shell (`restore-claude`, default `resume`). Fixes the hand-started
  claude restored as a bare shell. Stage PH, `docs/history/2026-11-17-ph-harness.md`. **Windows:** unverified.
- The sidebar (replaces the status panel; DESIGN §2 change, approved): on the right from 121 columns (`sidebar`,
  `sidebar-width`, `sidebar-min-cols`, Sidebar group), over the terminal in a narrower window (Ctrl+Shift+S); Lead,
  Agents (every subagent with its parent, model, current tool, background/worktree/fork, question, STATUS), Files,
  Workers, Log; an agent's record view. Same for every tab: no resize on events.
- All agents (palette, Ctrl+Shift+A) and `haetty agents [--json] [SESSION]`.
- Protocol 15: the agent table, changed files, effort, `GetClaude` / `GetSessionLog` (read-only).
- The shell integration (PI; protected area, approved; README "Claude Code integration"; DESIGN §13.8): a zsh or bash
  tab started without arguments keeps the proxy folder first on `PATH` after your own startup files put
  `~/.local/bin` (or anything else) before it, so `claude` and `haetty` typed in it are haetty's. zsh through a
  `ZDOTDIR` folder in the runtime folder whose `.zshenv` gives `ZDOTDIR` back and reads yours, bash through
  `PROMPT_COMMAND`; one prompt hook, never a second copy on `PATH`; your files are read by your shell only, in its own
  order. `shell-integration = auto | off` (Claude Code group). Protocol 17. Linux only.
- The sidebar from the keyboard (PI; DESIGN §2 change, approved): Ctrl+Shift+E gives the docked sidebar the keyboard
  (↑/↓, ←/→ fold, Enter acts as a click, Esc gives it back); nothing typed reaches the program meanwhile; a `›` marks
  the line, also over a narrow window (which no longer underlines it).
- The diff overlay (P3b; DESIGN §2 change, approved; README "Diff overlay"; DESIGN §13.4): over the terminal area,
  the terminal never resized and closing gives back the exact screen; side by side from `diff-split-cols` (100)
  columns, else top and bottom (`diff-view`, `v`); a click on a file in the sidebar's Files opens it (Enter in the
  sidebar over a narrow window), the sidebar marks the shown file; `n`/`p` files, `]`/`[` hunks, `m` last edit / vs
  HEAD / working tree; `diff-after-edit` (off by default) opens it on an edit. Settings `diff-view`,
  `diff-split-cols`, `diff-after-edit` in the Sidebar group. Stage PM, `docs/history/2026-11-19-pm.md`.
  **Windows:** unverified.
- Coordinator commands (P2b; README "Orchestrator", "From a coordinating session"; DESIGN §8.5): `haetty task new`
  makes a task and its worker without a window change (the worker is detached; a click on its line in the sidebar's
  Workers opens it), `haetty workers` (one line per task, the states as one word), `haetty wait worker ID|any
  [--until …]`; setting `observe-workers`; worker state `◌ background` (a turn ended while background work runs;
  Stop's `background_tasks`). Protocol 16. `haetty task …` and `haetty workers` are subcommands now (a program of
  that name runs with `haetty -- task`). **Windows:** unverified.
- In a shell tab `haetty` is the build that runs the tab: the proxy folder holds it beside `claude` (Linux; protected
  area, approved: P2).

### Changed

- The status panel's `ui` keys (`status-panel`, `status-panel-width`) are no longer read; the sidebar shows by default.
- Since PH the terminal itself (engine, soaks, look polish, release tools) gets defect fixes only.

### Fixed

- A worker started by the orchestrator stopped at once on a permission question when Claude Code blocks reads
  outside its folders: the first prompt pointed at a briefing file in haetty's state folder. The prompt now carries
  the briefing (`018f906`).
- The sidebar's tokens line read "tokens   tokens …"; the gate failed inside a dev instance's tab (an install test
  read `HAETTY_INSTANCE`) (`e431c41`).
- The sidebar's Workers listed a worker waiting on a permission question as running: it shows `?` and "asks"
  (`77c5325`).
- After the daemon's executable was replaced in place, new Claude Code tabs never reported: their hooks called
  `…/haetty (deleted)`. The daemon now uses the file at its path, and starts a session without the integration when
  none is there (protected area, approved: P13).
- The sidebar's mark on the shown file and the diff overlay's place in its list matched paths by their tail, so the
  same relative path in two worktrees counted as one file: both use full paths now (PI).

## 0.3.3 (2026-11-17, tagged 2026-11-17)

The settings button and panel (stage PS) and signed releases with the in-app update (stage PU), with the person's
release key (`assets/update/haetty.pub`, `29c490a`). 0.3.2 has neither, so 0.3.3 is installed by hand
(`tools/install-stable.sh haetty-v0.3.3`); the in-app update works from 0.3.3 on, once a release is published
(SELF-HOSTING "Releases"). The tag `haetty-v0.3.3` goes on the release commit under the P1c rule (the Linux candidate
check with the short soak, `tools/check-range.sh haetty-v0.3.2..` with 0 failing; `29c490a` is KNOWN, approved
2026-11-17). Tagged on `ca70269` after that check passed (`docs/history/2026-11-17-v0.3.3.md`).

**Windows:** unverified for this commit. Its build and clippy pass for `x86_64-pc-windows-gnu` (the gate). Not run on
Windows: the settings panel, the updater and the installer layout (the Windows check list in `docs/dev-commands.md`);
the Windows reference frames still need making on the PC.
Known problem found later (Windows record `checks/windows-2026-11-17`, B3): on Windows 0.3.3 cannot install an
update from the settings panel ("access denied" on the version folder's rename; `prune` after a rollback can remove the
junction `current`). Update a Windows install with `tools/install-stable.ps1` until stage PW merges the fixes.

### Added

- Settings: one schema for every key (`config::SETTINGS`: type, range, default, group, when it applies); the parser,
  `haetty --help` and README's table come from it. New keys `font-family` (the config file's `--font`), `font-size`
  and `settings-button`. Existing config files read as before (a test pins every older key, the `window-padding`
  family and the refused values). Stage PS, `docs/history/2026-11-16-ps-settings.md`.
- The settings button and the settings panel (DESIGN §2.4, approved; README "Settings"): a dim ⚙ in a Claude Code
  tab's status row (other tabs: over the bottom-right cell while the pointer is near, gone on a key; never under
  mouse reports), Ctrl+, (`settings`) and the palette's "Settings". Groups (Appearance, Font, Window, Terminal, Claude
  Code, Advanced), ↑/↓, Tab, Space, ←/→, Enter, `/` search, `r` default, Esc; mouse clicks and the wheel; a theme
  list that previews and Esc that restores. Saving changes only the key's line (comments, order, unknown keys,
  LF/CRLF kept; temporary file and rename; links kept; read-only refused; one `config.bak` per run; a file changed
  elsewhere is read again). Applied at once: theme and colours, `minimum-contrast`, `font-family`, `font-size`, the
  padding, `settings-button`, `notifications`, `token-status`, `clear-hint`, `context-window` (a font or padding
  change resizes the sessions once, 150 ms after the last step); the rest shows "next start". No new dependency.
  **Windows:** unverified (build and clippy pass; the Windows check list in `docs/dev-commands.md`).

- Releases and the in-app update (stage PU; README "Updates", SELF-HOSTING "Releases", DESIGN §2.4, §3.17):
  `tools/release.sh` builds a tag's assets reproducibly, writes `manifest.json` and leaves signing (minisign, your
  key) and the draft upload to you; haetty checks once a day (one GET; User-Agent `haetty/<version>` only), verifies
  the signature, version, size and SHA-256, installs a new version folder (or replaces a single executable) from the
  settings panel's Updates group, restarts with the tabs back, rolls back by itself when the new version does not
  stay up, and on request. `haetty update --check`. New dependencies: ureq 3 (rustls/ring with the system trust store
  on Linux, Schannel on Windows) and minisign-verify. `install-stable.sh` uses the same layout code
  (`haetty install-layout`). **Windows:** unverified (build, clippy and tests pass; Windows check list).

### Changed

- Ctrl+, is now haetty's (the settings); before, it reached the program. `keybind = ctrl+,=unbind` gives it back.
- "Reload config" (and a config file changed while the window was in the background) now applies every setting that
  applies while running, not only the colours. The Linux reference frames are made with kramers' fonts (the old
  ones were made with fewer fallback fonts and were skipped there).

### Fixed

- End-to-end checks on kramers (stage PS, S7): `orchestrator.sh` answered three of the New task wizard's seven
  questions since G5 (4 of 21 → 21 of 21); `soak.sh` had the same sequence and counted attempts as done, so the
  soaks made no task since G5 — a task now counts only when it was made and removed; regression `ime`: ibus-hangul
  1.5.5 starts in Latin mode, the test's own ibus now gets a private GSettings keyfile with Hangul mode (and no
  longer writes into the real `~/.config/ibus`) (29 of 30 → 30 of 30). The Windows twins got the same wizard keys
  (not run).
- The release-key test of `haetty-update` expected an empty key slot and failed once the person's key was in
  (`29c490a`); it now checks that the slot holds readable minisign keys (`6296de2`).

## 0.3.2 (2026-11-12, tagged 2026-11-16)

The first release after 0.2.0: it also carries the untagged candidates 0.3.0 and 0.3.1 (their sections below). The
tag `haetty-v0.3.2` goes on the release commit `622d629` under the release rule of P1c (the Linux candidate check
with the short soak, `tools/check-range.sh haetty-v0.2.0..` with 0 failing). Tagged 2026-11-16 after the person's decision: 26
old commits that fail with the leak P1a fixed are listed in `tools/known-gate-failures`, and two end-to-end scripts
that fail on kramers with 0.3.1 alike (`orchestrator.sh`, `ime`) do not hold the tag (`docs/history/2026-11-12-p1.md`,
"v0.3.2").

**Windows:** unverified for this commit. Its build and clippy pass for `x86_64-pc-windows-gnu` (the gate). Not run on
Windows: the changes since 0.3.1 below (the K1 follow-up and the health counts are platform-independent code; the
PTY fix of P1a is Linux-only code; #1's redraw on `Focused` / `Occluded(false)` is on the Windows check list).
Known problems from the 0.3.1 candidate (`1163a0a`, `checks/windows-2026-11-11`): the Windows night run passed once
in three runs, twice stopped at the desktop's focus check (cause open); the Windows orchestrator end-to-end run
failed (no task worktree).

### Added

- **The daemon records its own health** (P1c): once an hour an event-log line with its threads, descriptors
  (Windows: handles), anonymous memory (Windows: private bytes), sessions and clients; a `health_warning` line when
  threads or descriptors grew three hours in a row at the same sessions and clients. `haetty status --json` has
  `"health"`: the counts now and the largest since the start (protocol 12). The daemon no longer wakes every 500 ms:
  it waits for events, the hourly line and, when idle, its exit time.

### Changed

- **Release rule** (P1c): a tag needs the Linux candidate check with the short soak (`scripts/e2e/soak-short.sh`,
  10 min, the soak's operations and rule) and check-range with 0 failing. The one-hour soak is a stage's own check
  when it changes the PTY layer, the daemon's session lifetime or the engine's memory structure (`docs/OPERATING.md`).

### Fixed

- **An X11 window is painted whole after it is restored from minimized** (#1, `70f97a4`): a redraw the system asks for
  (Expose) and a map draw a full frame. Regression test: `scripts/e2e/remap.sh` (Xvfb; fails without the fix).
- **The integrated title row on Xfce shows the buttons xfwm4's `button_layout` names** (#2, `cd2e0e7`), not GNOME's
  unused `button-layout`. Unit test: `titlebar::tests::button_layouts_parse_like_xfwm`.
- **A closed session no longer leaks its PTY writer on Linux** when its child never read its input (P1a): the writer
  and its drop waited forever on a full input queue (portable-pty's writer types `"\n"` + EOF on drop). The master
  is non-blocking now and a closed session's reader and writer return; the child gets the terminal's hangup. Fixes the
  flaky `closed_sessions_leave_no_threads`. Tests: `haetty-pty` `unix::tests` (fail without the fix).
- **A turn's end releases the program-input hold without the person's key** (P1b, K1 follow-up; protected area,
  approved): a `Stop` or `StopFailure` that started after the permission question opens it — an unattended worker
  whose dialog was answered outside haetty no longer stays held until the next prompt. **A mouse button press answers
  a dialog** like a key (the mark goes); motion, releases and the wheel do not. A rejection (Esc, no event) still holds
  until the person's next prompt; the auto-mode denial path stays open. Tests: `tests/permission.rs`
  `turn_end_releases_the_hold_and_a_mouse_press_answers` (fails without either half), `haetty-cc` `state::tests`.

## 0.3.1 (candidate, 2026-11-09)

The tag `haetty-v0.3.1` is set on this release commit only after its night run passes on both platforms and both
engines, and the kramers re-check list in `docs/HANDOFF.md` section 6.1 is done.

### Fixed

- **The permission mark (`?`) clears when the person answers.** The program-input hold opens at the end of the turn, or
  at the person's next prompt after a rejection (Esc gives no event). Program input is refused while a permission dialog
  is open or was answered and its turn has not ended. The hook order was recorded with Claude Code 2.1.319
  (`docs/history/2026-11-09-k1-attention.md`).
- **Child markers of a Claude Code session are not passed on.** A session haetty starts does not inherit `CLAUDECODE`
  and the other child markers, also when the daemon was started from inside Claude Code: transcript saving stays on and
  `--resume` works (K2, K2b).
- **A killed daemon is reaped by its window**, not left as a zombie (K3a).
- **A test or dev instance keeps its per-session settings beside its own socket**, not in the shared runtime directory
  (K3a; the injected settings path, for review).
- **A resumed session shows the report of its transcript** after a restart: the worker mark no longer waits for the next
  turn (K3a).
- **A tab keeps its own name** across a detach and an attach, also when another window takes the session (K3b).

### Removed

- The former environment names `CCTERM_*` are no longer read; `HAETTY_*` is the only prefix. The file migration of the
  former name (config, tab sets, a running old daemon) stays for this version.

### Changed

- The stage scripts are in the repository (`tools/stage/`); `docs/OPERATING.md` describes one stage per session; the
  project settings deny reads of the build folders (`.claude/settings.json`).

## 0.3.0 (candidate, 2026-11-09)

The tag `haetty-v0.3.0` is set on this release commit only after its night run passes on both platforms and both
engines (`docs/DESIGN.md` section 10.16).

### Added

- **Native terminal engine.** haetty's own engine (`haetty-vt`) is chosen per tab with `engine = "native"` in the
  config. `ghostty` (libghostty-vt) stays the default.
- **Builds without libghostty.** `cargo build --no-default-features` needs no Zig; every tab then runs on the native
  engine. A `ghostty` tab in such a build runs on the native engine and logs a warning.
- **Observing a tab (read-only).** A tab can be made observable from the palette ("Observing: allow or stop for this
  tab") or for every new tab with `observe-new-tabs = true`. `haetty events` and `haetty screen` read an observable
  tab; they cannot write to it.
- **Underline kinds and colour, and OSC 8 hyperlinks.**
- **Generated help and completions.** The CLI help and the shell completions come from one table; the README's config
  table is generated from the code.

### Changed

- The default engine reads every snapshot from a new render state. A combining mark, a variation selector or a ZWJ that
  joins a character drawn in an earlier read is drawn at once (it stayed blank until the row changed). The copy costs
  about 90 µs per snapshot, against 86 µs before.

### Fixed

- The first window opens at its monitor's scale, and the grid is kept on every scale change.
- Windows: Hangul typed into "Rename tab" reached the shell; it now goes into the rename.
- Native engine: C0 controls 0x10 to 0x1F do nothing in the ground state; C1 bytes and the DECRQSS replies for SGR,
  DECSTBM, DECSCUSR and DECSLRM follow the newest Ghostty.

### Performance

- Native engine: runs of printable ASCII are written directly; SGR parameters are parsed in one pass. Session
  throughput of the native engine against libghostty (five runs each, quiet machine, `e5c-tput.sh`): lines 117 %,
  wrapped 132 %, SGR 80 %.
- Dist builds without libghostty are smaller: `haetty` 15 % (Linux) and 23 % (Windows, mingw) smaller;
  `haetty-headless` 49 % and 38 % smaller.

### Build and install

- Windows build without WSL (MSVC, native engine only), described in `docs/SELF-HOSTING.md`.
- The installer still builds the default build in WSL (libghostty and Zig); it has no native-only option yet.

### Known gaps

- The native engine still differs from the newest Ghostty in 744 of 2066 `haetty-vtdiff` runs: kitty graphics
  replies, XTWINOPS size reports, other replies, and some text cases (`docs/vtdiff/2026-11-09-f2.md`).
- Native key-to-frame latency is 0.13 ms above libghostty at the median (budget 16 ms).
- A `ghostty` tab in a build without libghostty records its fallback in the log only; `haetty-headless` shows nothing
  of it without `--trace`.
