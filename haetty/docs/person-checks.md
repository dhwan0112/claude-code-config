# The person's manual checks

What automation could not show, for the person to run (CLAUDE.md "Read when the stage points to it"). Moved from
HANDOFF §6.1 in stage PA (2026-12-05); a stage that adds a check adds it here. Item numbers 18–23, 28 and 31 are not used (moved or removed); numbers are not reused.


The re-check list of 0.3.1 and the results table (kramers 2026-11-06 and 2026-11-09, files in [`docs/checks/`](checks/)):
[history/2026-12-03-pw3-merge.md](history/2026-12-03-pw3-merge.md), "Moved from HANDOFF".

What automation could not show: real keyboards, IMEs, displays, desktops,
and a logged-in Claude Code (the tests use a fake key, so Claude Code never
answers, edits or asks for permission). "Real account" = Claude Code logged
in. Commands below assume `haetty` is on `PATH` (or run it by its path);
for a build beside your stable one use `HAETTY_INSTANCE=dev /path/to/build/haetty …` (always by the build's own path, never bare `haetty` from `PATH`, which starts the installed binary).

#### A. Linux, no real account needed (a shell, `vim`/`less`, or Claude Code's start screen)

1. [kramers 2026-11-09: pass] **Name and icon.** `haetty install-desktop`, then on GNOME/KDE: the
   launcher shows "haetty" with the new icon (window with an orange bar,
   grey `❯_`); a started window is matched to it in the dock (X11 and
   Wayland session: `WM_CLASS`/`app_id` = `io.github.dhwan0112.haetty`);
   the icon at the smallest sizes (top bar, Alt+Tab, a 16/24 px panel) —
   `❯`, cursor and orange bar still recognisable.
2. [kramers 2026-11-09: not applicable (no ccTerm settings on kramers)] **Migration from ccterm** (only if you used ccterm): the first `haetty`
   start shows "settings and tab sets copied from ccterm"; your
   `~/.config/ccterm/config` settings apply; the palette's "Open the
   previous run's tabs" offers your old tabs; the ccterm files are still
   there. With a `ccterm` window still open: the hint says a ccterm daemon
   is running, and that window keeps working.
3. [kramers 2026-11-09: pass] **Old variable names**: `CCTERM_LOG=info haetty` still logs, with one
   line asking to rename it to `HAETTY_LOG`.
4. [kramers 2026-11-09: pass] **Hangul IME**: ibus or fcitx5 under native Wayland
   (`zwp_text_input_v3`) and under X11 (XIM): composition inline at the
   cursor, commit on Space/Enter, Hangul typed into the palette (Ctrl+Shift+P).
5. [kramers 2026-11-09: pass] **Keys and tabs** with a real keyboard: Ctrl+Shift+T/W (W twice),
   Ctrl+Tab / Ctrl+Shift+Tab, Alt+1..9, Ctrl+Shift+P, Ctrl+Shift+V,
   Shift+Insert; the tab bar and hints legible on your display.
6. [kramers 2026-11-09: pass] **Mouse**: a wheel notch = one step in a full-screen program; touchpad
   scrolling smooth enough.
7. [kramers 2026-11-09: FAIL, still in 0.2.0] **Window**: drag the edge to resize (padding while dragging); HiDPI
   150–200 % on Wayland and moving between monitors of different scale;
   dark title bar on GNOME/KDE X11 (`_GTK_THEME_VARIANT`) and the dark
   adwaita decorations on Wayland.
8. [kramers 2026-11-09: pass] **Clipboard** with a real clipboard manager on X11 and Wayland: copy in
   the terminal, paste elsewhere; paste a large text (bracketed paste).
9. [kramers 2026-11-09: pass] **Fonts**: `--font` with a few families; Hangul next to Latin (size and
   baseline), the symbols ⏸ ⚠ ✔ ● (judged from frame dumps only so far).
10. [kramers 2026-11-09: pass] **Reattach** without Claude Code: open two tabs with shells, `kill -9`
    the haetty window (or let it crash), start `haetty` again from the
    launcher — both shells come back as they were (same history), nothing
    restarted; a second window killed → palette "Attach detached sessions"
    takes its tabs.

25. [kramers 2026-11-09: pass on Wayland; X11 and 200 % pending] **Integrated title bar on GNOME** (Wayland session, `decorations`
    unset = auto): one colour from the title row to the bottom (no `#303030`
    bar); the window buttons where GNOME puts them (Ubuntu: minimize,
    maximize, close on the right; change it in Tweaks → Window Titlebars and
    restart haetty); drag empty title space to move, double-click to
    maximize/restore, drag each edge and corner to resize — also at 200 %
    scale; buttons dim, brighter under the pointer, no colour on ×; the
    window's corners and shadow (mutter's, not haetty's: record what you
    see); a right click on the title row does nothing. X11 session: the
    system title bar again (auto = native), dark.

26. [kramers 2026-11-09: pass] **Tab features with a real Claude Code** (stage S2): in a git
    repository a new Claude Code tab is named `repo:branch` until Claude
    Code names the session; `git checkout` elsewhere renames it within a
    few seconds; Ctrl+Shift+R with Korean typed through the IME (fcitx5 /
    ibus) renames the tab and the name survives closing and reopening the
    window; close a Claude Code tab after a few turns, "Reopen a closed tab"
    resumes the same conversation (the earlier messages are there); choose
    it twice quickly — only one tab; "Detach tab", then "Attach detached
    sessions" (also from a second window); Ctrl+Shift+D, `m`, `m` in a real
    repository — the working tree view lists what Claude Code changed with
    Bash too, and returns within a moment.

27. [kramers 2026-11-09: pass] **Orchestrator with a real Claude Code** (stage S3; follow README
    "Orchestrator: tasks and workers" — steps 1–5 and the safety boundary
    are written for exactly this check): palette "New task"
    in a real repository — the worktree appears beside it on
    `task/t1-…`; the worker tab shows Claude Code's folder-trust question
    and the task is submitted only after you answer it (a positional prompt
    with haetty's `--settings` after it must reach Claude Code as the first
    prompt); with your bypass setting on or off, the worker asks or does not
    ask as your own Claude Code does; the final message ends with the report
    and the tab turns `✓` / `✗` / `◇`; "Message the worker" while it asks
    for a permission is refused with a hint, and after the turn it arrives
    as one message; `haetty status --json` shows the report; close the
    tab, "Remove a task's worktree" removes it (and refuses while there are
    uncommitted files); restore the tab set — the worker resumes without
    getting the task again.


29. [kramers 2026-11-09: not run] **Windows GUI end-to-end runs** (`tabs.ps1`, `orchestrator.ps1`; need
    a desktop nobody uses): at night with item 30's `-GuiE2E` (`RESULT
    GUI-TABS` / `GUI-ORCHESTRATOR`), or by hand (`pwsh -ExecutionPolicy
    Bypass -File scripts\e2e\windows\tabs.ps1 -Exe <haetty.exe>`). The old
    `63822de` failed GUI-TABS (the Hangul rename fix is `6a67b22`); `main` passed 14/14 and 17/17 (V6).

30. **Night runs.** Windows PC: `tools/overnight-soak.ps1` from a PowerShell window (the command, the rules and
    the result file: `docs/dev-commands.md`, "Windows night run"). kramers: the short soak is in the candidate check;
    the one-hour soak and the Windows night run only for a major release's candidate (2026-12-23; `docs/dev-commands.md`,
    "Short soak", "One-hour soak").


32. [kramers 2026-11-09: open: the 2026-11-09 run was on 0.2.0 and failed (see 7)] **A7 again on kramers** (fixed after `b442fff`): Wayland, lid closed,
    the external monitor at 125 % (then 100 % and 200 %):
    - `haetty --cols 80 --rows 24 bash -c 'sleep 3; tput cols; tput lines;
      sleep 2'` prints 80 and 24;
    - with `HAETTY_LOG=debug` the log has `scale 1.25: keeping the 80x24
      grid` and `opening tabs at a 80x24 grid`, and no `grid 64x19`;
    - moving the window between monitors of different scales keeps 80x24;
      Windows likewise at 125 %/150 %.
33. [new, PS 2026-11-16] **Settings button and panel** (DESIGN §2.4): with a real mouse, the shell tab's ⚙ appears
    near the bottom-right corner and goes when you type; a Claude Code tab's ⚙ is in its status row; a click, Ctrl+,
    and the palette open the panel; at 150–200 % the click hits the ⚙ cell; a font family typed with the Hangul IME is
    applied or refused with a reason; your config keeps its comments (`config.bak` beside it). Windows: the same.
34. [new, PU 2026-11-16] **Releases and updates** (SELF-HOSTING "Releases"): the minisign key and `haetty.pub` commit;
    a tag, `tools/release.sh` in your terminal, the draft checked and published; an installed haetty updates from the
    panel (Restart now brings the tabs back, Roll back returns). Windows: the Windows check list.
35. [new, PH 2026-11-17] **Agents in real work**: a Claude Code session that starts five or more subagents (some
    nested, some in the background): the sidebar's Agents follow (parent, model, tool, `◌`/`●`, `✓` and STATUS),
    a click opens an agent's record, Ctrl+Shift+A lists every tab's agents; idle CPU and keys stay quick while they
    run; `claude` typed in your zsh tab becomes a Claude Code tab (from PI also when your `.zshrc` puts `~/.local/bin`
    first on PATH: the shell integration). Windows: `claude` in cmd, PowerShell
    and Git Bash tabs (the Windows check list).
36. [new, PI 2026-11-20] **Shell integration and the sidebar's keyboard**: in your own zsh, `claude` and `haetty` typed
    in a new tab are haetty's (`whence -p claude` → the runtime folder's `bin`); your prompt and startup files behave
    as before; Ctrl+Shift+E, ↑/↓, Enter, Esc in the docked sidebar; nothing typed meanwhile reaches the program.

#### B. Linux with a real account (Claude Code logged in)

11. [kramers 2026-11-09: pass] **Ctrl+C twice** right after Claude Code starts, a few times (rare
    misses were seen only within the first seconds, §3).
12. [kramers 2026-11-09: FAIL; fixed in K1, re-check in K4] **Attention marks**: in a background tab, a permission prompt shows the
    red `?` *already when the dialog appears* (the hook is synchronous; no
    noticeable delay before the dialog); Stop shows the amber dot;
    selecting the tab clears amber; answering clears `?`.
13. [kramers 2026-11-09: pass] **Unfocused window**: when Claude Code finishes or asks, the window gets
    the urgency hint and a desktop notification (`notify-send`; off with
    `notifications = false`), with no session text in it.
14. [kramers 2026-11-09: pass] **Status row and panel**: context %, 5h/7d limits, cost match Claude
    Code's `/status`; "esc to interrupt" while it works; Ctrl+Shift+S panel
    (reset times, subagents with durations, last edit).
15. [kramers 2026-11-09: pass] **Edits and diff**: after an Edit or Write by Claude Code, "N files
    changed · Ctrl+Shift+D"; Ctrl+Shift+D shows exactly that edit (side by
    side at ≥ 110 columns); a multi-MB Write shows no hook error, with and
    without the daemon running.
16. [kramers 2026-11-09: pass] **Permission prompt and the palette**: while Claude Code asks, the
    palette's "Paste" is refused with a hint; Ctrl+Shift+V typed by you
    goes through.
17. [kramers 2026-11-09: pass; the reboot case pending] **Resume and reattach**: kill the window during a long Claude Code turn
    and start haetty again → the same conversation continues in its tab
    (not restarted, no second `--resume`); after a reboot (daemon gone) the
    tabs reopen and each Claude Code tab resumes its conversation once.
37. [new, P3c 2026-11-20] **haetty as the editor** (`ide-integration = true`, new tabs): an Edit or Write Claude Code
    asks about opens the diff overlay; `a` makes Claude Code write it, `d` rejects it, Esc leaves the question in the
    terminal; answering in the terminal closes the overlay.
38. [new, PX 2026-11-21] **Selecting with a real mouse** and touchpad (HiDPI): drag, double/triple click, Shift+click,
    Alt+drag; middle-click into another Wayland window (PRIMARY checked on Xvfb only). The update part (0.4.1 from the
    settings panel's Updates) was done by the person 2026-11-22.
39. [new, PD 2026-11-22] **Edit blocks side by side** in real use (docked sidebar, HiDPI): blocks redrawn, a click on
    `⇄` turns one back, the palette's "Toggle inline diff layout" (record, "For the person").
40. [new, MV1 2026-12-24] **Two panes in real use** (record `history/2026-12-24-mv1.md`): Ctrl+Shift+\\, a Claude Code
    tab in each pane; while one asks a permission question in the unfocused pane, type in the focused one: no key
    reaches the question, and Ctrl+Shift+arrow then answering works. Narrow the window: the sidebar goes first, then
    one pane with `1/2`; Claude Code redraws once per act, not on every event. Real mouse: a click into the other pane
    only focuses it, a selection stays inside its pane, the wheel scrolls the pane under the pointer.

#### C. Windows 11 (and 10 where noted)

Items 18–23 (name and icon, migration, the Korean IME, keys and HiDPI, a real account, the status line without
Git Bash) moved for stage PW to [history/2026-11-19-pm.md](history/2026-11-19-pm.md), "Moved from HANDOFF".

24. [kramers 2026-11-09: not run (Windows)] **Theme** (Linux and Windows): IBM 5153 CGA on your display — text
    `#cecece` on `#141414`, colour 3 brown, blue dark; the title bar
    (Windows 11), padding, tab bar and status row in the same greys; the
    waiting mark brown, the question mark red. `theme = haetty classic`
    brings the old look back; a Ghostty theme file in the themes folder
    works by its name (for a `HAETTY_INSTANCE=dev` build the folder is
    `~/.config/haetty-dev/themes`, Windows `%APPDATA%\haetty-dev\themes`);
    `minimum-contrast = 3` makes dark blue text white.
    In Claude Code, `/theme` → "Dark mode (ANSI colors only)": its screen
    then uses the theme's colours.
41. [new, 2026-12-31: not run] **A tab that comes back continues agy** (a `HAETTY_INSTANCE=dev` build of `main`
    `0ad09186` or newer, record `history/2026-12-31-agy-tab-restart.md`, `programs = on`, agy's hook lines from the
    README in place; start every window in this item by the build's own full path with `HAETTY_INSTANCE=dev`: in
    PowerShell `$env:HAETTY_INSTANCE = "dev"; & "<the build's folder>\haetty.exe"`, in sh
    `HAETTY_INSTANCE=dev <the build's folder>/haetty`, never the bare word `haetty`, which is the installed one and,
    with an update pending there, can roll the install back). In a
    shell tab of folder A start `agy`, say one thing and wait for the answer (the tab bar shows `agy`). Close
    the tab (the close key twice), then "Reopen a closed tab": the shell opens and `agy --continue` is typed
    into it; agy shows the conversation from before. Then the same with a tab whose program is agy (the
    dev build started by its own full path with `HAETTY_INSTANCE=dev` and `agy` as its program): it comes back as agy with that conversation. What no session
    could check, to note down: (a) start agy in folder B, say one thing, leave it, then reopen the closed tab
    of folder A: does it continue A's conversation or B's; (b) with `restore-claude = shell` only the shell
    opens; (c) with `programs = off` both tabs open as before, a new agy and a bare shell; (d) the save at
    agy's start and end: in a shell tab start `agy` and touch nothing else; once the tab bar shows `agy`, the
    tab's row in the dev instance's `tabs/last.tsv` (the window's file in `tabs/last/` with more than one
    window) ends with `agy`, and after agy is quit it ends without it (that can take about four seconds:
    the daemon looks twice, two seconds apart, before it drops the mark); (e) after the tab whose program is agy
    has come back, its row there has no `--continue` among its arguments; (f) if Codex is set up with its hook
    lines: a shell tab in which Codex started agy has no `agy` at the end of its row and comes back as a bare
    shell.

42. [new, 2026-12-31] **An update that a second window or an older daemon does not roll back** (Windows and Linux;
    record `history/2026-12-31-update-start-count.md`; only after a release, on the installed haetty, by the person;
    it can roll the install back). The new version must have that change. (a) Within the first 20
    s after the new version's window has appeared, start haetty once more: a second window opens, the panel shows no
    rollback note, and `update/pending` in the state folder is gone 20 s later. (b) With two installed versions of
    different protocols: keep a second window open and restart from the first. The first press of "Restart now" names
    the other window's session and selects "Later"; choose "Restart now" again. Expected: after the wait (30 s when
    the window that restarts has the change, 15 s from 0.13.0 or older) a message that names the older version and "1
    session(s) in open windows", says that nothing was ended and that the start was not counted. Close the second
    window, wait 10 s, start haetty: the new version opens and the panel shows no rollback note. (c) With two versions
    of the same protocol and a second window open: "Restart now" starts the new version without the 30 s wait, its
    Claude Code tabs come back, and Settings → Updates in the new window has a Daemon row that names the older build
    and the other window's session. Which version must have the change: the version that is started for (a), for the
    message and the uncounted start in (b) and for the Daemon row in (c); the window that presses "Restart now" for
    the 30 s in (b) and for the restart without a wait in (c). From 0.13.0 or older that window waits 15 s in both,
    which is no failure.

Numbers in use on branches that are not on `main`: 43 agy's conversation id (`windows/2026-12-31-agy-tab-restart`), 44 a
daemon that does not answer and 48 `claude` in a tab meanwhile (`windows/2026-12-31-hello-limit`), 49 Hangul and a
waiting `haetty sudo` (`windows/2026-12-27-keychain-kc2`), 50 on `windows/2026-12-31-deliver-check`. A new check takes 51
or higher.

45. [new, 2026-12-31] **A word that is no program does not roll an update back** (Windows; on Linux the window
    opens, the start is still counted and `starts` stays 1; record `history/2026-12-31-start-by-word.md`). Three
    parts.
    (a) With a build of that change, never the installed program: in PowerShell `$env:HAETTY_INSTANCE = "dev"; &
    "<the build's folder>\haetty.exe" lisst --help`, a word that is neither a subcommand nor a program. Expected:
    no window at all, the line `haetty: 'lisst' is no haetty subcommand and no program of that name was found`,
    and exit code 2 at once. `statu` in its place adds `did you mean 'haetty status'?`; `help` and `version`
    print the help and the version with exit code 0; `-x` says `unknown option -x`. A whole path that leads to
    nothing (`C:\nothing-qz\x.exe`) opens no window either: `haetty: no program named 'C:\nothing-qz\x.exe' was
    found`, exit code 2. A relative path with a folder part that leads to nothing (`.\nothing\x.exe`), typed in a folder on a drive
    with a letter, opens no window either (the same line, exit code 2); `\nothing-qz\x.exe` still opens a window
    that closes with exit code 1 within a few seconds. In a folder that has `tools\hello.cmd`, `.\tools\hello.cmd`
    opens a tab that runs it, whatever folder the first window of that daemon was started in (with `start-folder`
    `auto` or `launch`; with `start-folder = home` the tab opens at home and the file is looked for there, so this
    part fails unless the home folder has the file). The bare word `haetty` is the installed one and must not be used for this part.
    (b) Only after a release, on the installed haetty, by the person; it can roll the install back. Install an
    update and, as the first start of the new version, run the installed haetty from a terminal with such a
    word. Expected: no window, exit code 2, and `update/pending` in the state folder still there with
    `starts=0`. Then start it normally: the new version opens, the panel shows no rollback note, and `pending`
    is gone 20 s later.
    (c) Only after a release, as (b). Install an update, start the new version and close its window within 20 s:
    `pending` has `starts=0` and `quick=1`. Start again and close within 20 s again: `starts=1`. The third start
    goes back to the version before. Closing only once and leaving the second start open for 20 s instead:
    `pending` is gone and nothing goes back.

46. [new, 2026-12-31] **One computer under two host names** (Windows window; record `history/2026-12-31-tab-by-host.md`).
    Use a haetty built from the source, started by its whole path with `HAETTY_INSTANCE=dev`, so that the installed one is
    not touched. PowerShell: `$env:HAETTY_INSTANCE = 'dev'; & '<folder of the build>\haetty.exe'`.
    Needs: one other computer with the same haetty build, two `Host` names for it in the ssh config, and
    `ssh-host.NAME.daemon = yes` for both names in the dev config (`%APPDATA%\haetty-dev\config`). A Claude Code session
    runs there in a haetty tab.
    (a) Hosts screen: open a tab under each name. Fleet (Ctrl+Shift+F): open that running session from the first name's
    row, then from the second name's. The two tabs now show the same session.
    (b) Select text in the second tab: the marked cells are in that tab only. Scroll up, select more than a screen, copy:
    the pasted text is complete.
    (c) Open the Connections screen in each of the two tabs: each fills, and names its own host's tools.
    (d) With a worker running there, click its row under each name: the tab of that name comes to the front.

47. [new, 2026-12-31: not run] **An ssh that cannot ask** (a `HAETTY_INSTANCE=dev` release build of
    `windows/2026-12-31-ssh-no-terminal`; record `history/2026-12-31-ssh-no-terminal.md`). HOST needs haetty of the same
    version and commit; with another one the lines below log in and then end with a text about the version. A handoff
    that works opens a real tab on HOST.
    - Start its window from PowerShell with that build's own file by its full path: `$env:HAETTY_INSTANCE = "dev"; &
      "<the build's folder>\haetty.exe"`. In a PowerShell tab of that window, in a folder without a `haetty.exe`:
      `$h = (Get-Command haetty).Source; $h; Get-Content (Join-Path (Split-Path $h) haetty.path)`. The first line must
      be a file in the dev build's run folder, the second this build's `haetty.exe`: a dev daemon that was running
      before may name another build. If either is not so, stop here. That first file is the console program which lets
      ssh ask in the tab; the build's own path would not.
    - With a HOST that asks for a password or a passphrase: `haetty handoff --summary FILE --to new-tab --host HOST`
      asks in the tab, and `cmd /c "haetty handoff --summary FILE --to new-tab --host HOST < NUL"` ends within seconds
      and says to use ssh-agent or a tab.
    - If you log in with a security key: the `< NUL` line with a key that only wants a touch (expected: it works after
      the touch) and with one that wants a PIN (expected: refused with that text). Note down what happens.
49. [new, KC2 2026-12-31: not run] **Hangul and a waiting `haetty sudo`** (Windows, a `HAETTY_INSTANCE=dev` build of
    `windows/2026-12-27-keychain-kc2`; the Microsoft Korean IME: whether it takes Esc for itself has not been measured).
    - Start its window from PowerShell with that build's own file by its full path: `$env:HAETTY_INSTANCE = "dev"; &
      "<the build's folder>\haetty.exe"`. In a PowerShell tab of that window, in a folder without a `haetty.exe`:
      `$h = (Get-Command haetty).Source; $h; Get-Content (Join-Path (Split-Path $h) haetty.path)`. The first line must
      be a file in the dev build's run folder, the second this build's `haetty.exe`; if either is not so, stop here.
      `haetty` in this item is that first file.
    - With the last syllable still underlined and the line `Esc: refuse` on the tab, press Esc once: the line says
      `refused` and Windows' security-key window does not open. Then type Hangul while the finished line is still there:
      it goes away with the first key. Without such a line, one Backspace in a syllable takes one jamo and nothing
      before it.

50. [new, 2026-12-31: not run] **A message is not pasted into a shell after its claude ended** (Windows, Linux and macOS; a
    `HAETTY_INSTANCE=dev` build that has the change; record `history/2026-12-31-deliver-check.md`). The tests use a
    stand-in that is proxy and claude in one process, so this checks the real proxy and the real Claude Code. In a
    shell tab, start `claude`. Answer every permission question yourself, in the window.
    (a) After one finished turn, send that tab a message from another tab: it is pasted when the next turn ends, and
    the sidebar keeps showing the claude for a minute.
    (b) A claude that ended without its end hook: within four seconds "Message the worker" for that tab says "not
    sent: claude is not running in that tab" (the hint stays about three seconds). After about four seconds the
    sidebar shows no claude there, and "Message the worker" then says "not now: claude is not running in that tab, or
    has not reported to haetty yet"; a message sent to the tab stays queued, and `haetty events` has a
    `message_waits` line with `not_running`.
    (c) Start `claude` again in the same tab: the queued message is pasted after its first finished turn.
    (d) `/clear`, then one turn, then a message: it is pasted. The same after `/resume`. (What Claude Code sends
    there was read in its documentation, not measured.)
    (e) Linux and macOS: a claude that job control stopped gets no message while it is stopped; after it is continued and one
    turn has finished, the message is pasted.
    (f) Windows: end only the proxy (the parent of `claude`) and leave the claude: the message waits. Write down
    whether the sidebar loses the claude.
    (g) A claude started with `--dangerously-skip-permissions`, ended, and a plain `claude` started in the same tab:
    a message from another machine is delivered after the new claude's first finished turn and is not refused for the
    mode of the one before.
    (h) Linux: start tmux in the tab and `claude` inside it; after one finished turn send the tab a message: it is
    pasted into claude's pane with its Enter, and `haetty events` has `message_delivered` with `via` `tmux`. Send
    another while the pane is in copy mode (prefix, `[`): it waits (`message_waits`, `pane_not_ready`). It does not
    go in the moment you leave copy mode, but at that claude's next hook or when another message comes. With tmux's
    command prompt open (prefix, `:`) a message goes into the pane and not into the prompt. A tmux that was started
    outside haetty and only attached in the tab: the message waits (`process_unknown`). A second `claude` in another
    pane of the same tmux: messages for the tab wait (`process_unknown`) and neither pane gets anything.
    (i) A second claude in a tab while the first lives (Linux: beside one that job control stopped; Windows: in a
    window of its own beside the first): after a finished turn, a message sent to the tab waits (`message_waits`,
    `process_unknown`) and nothing is typed. After both have ended and one claude is started anew, the message goes
    in after its first finished turn.
    (j) A claude started from a tab into a window or a terminal of its own (Windows; Linux, there also from a tmux
    pane of the tab), also by a starter that ends at once: after a finished turn in it, a message sent to the tab
    waits (`message_waits`, `other_terminal`). Not measured on Windows: a window of Windows Terminal that took the
    console over; the rule was measured with consoles without a window.
    (k) A claude started in a shell tab for one printed answer, with the short options for continue and print written
    together: it answers and ends as outside haetty, the window shows no claude for the tab while it runs, and a
    message sent to the tab at that time is not typed into the shell. Started with the option for continue alone, it
    still becomes a claude of the tab.
    (l) Windows, Git Bash as the tab's shell, a claude started by a script or by a second shell of the tab: a message
    sent to the tab after a finished turn arrives. Not measured with Git Bash itself (the stand-in's starter was
    PowerShell).

# Messages between machines (R8)

  - With a real Claude Code started with `--dangerously-skip-permissions` on a machine whose config lists the other
    one as `messages = both`: send it a message from the other machine; it must be refused with the line naming
    `messages-bypass`, and delivered after `ssh-host.NAME.messages-bypass = yes`. Check the same after switching the
    mode with Shift+Tab (the hook's `permission_mode` is what the daemon trusts). No fixture has seen a real
    `bypassPermissions` payload yet.
  - Bypass switched on (Shift+Tab) in an idle session in which no hook has fired since is not seen until the next
    hook (the daemon knows the mode only from hooks and the launch flags): a message accepted in that gap is
    withdrawn at delivery only if a hook has told the daemon by then. Check what Claude Code sends at the switch.

