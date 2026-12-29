# 30. Devices in the sidebar, and moving files (stage DV: DV1 devices, DV2 transfers)

**Status: proposal and build, 2026-12-27, branch `haetty/devices` from `main` `ee808c5`, not on `main`.** Record:
[history/2026-12-27-dv.md](../history/2026-12-27-dv.md). Points 1 and 2 of [NORTH-STAR](../NORTH-STAR.md) move.
Every new screen element below is a DESIGN §2 change (§30.7): the sentences are proposed here, not written into
`design/01`, and no reference frame is added or changed; the person decides from the pictures (§30.5).

The person's text, 2026-12-27 (Korean, summarised): (A) under Log in the right sidebar, the other devices and how they
are connected (connected now, on, off) at a glance, with what haetty already knows such as the number of open tabs;
favourites kept and always shown, pinned and unpinned by the person; selecting a device connects at once, reusing the
Hosts screen, the Tailscale status and the remote daemon; no stream of new ssh connections just to learn a state;
what happens when space is short. (B) sending and receiving files and folders from the Devices section and the Hosts
screen with the system's `scp` and `rsync` (rsync when both ends have it, else scp; Windows works with scp alone);
progress, cancel, done and failed, the recent folders remembered, dropping files on the window considered; asking before
anything of the same name is overwritten, no deleting option; passwords and keys stay ssh's. (C) easier several windows:
written into STAGES as a later stage, not built. Added the same day: one name per line (planck, dirac, pauli), a dot left
of the name, **green = connected, red = dropped or something there waits for the person's answer, grey = off or not
connected**, an interpretation not yet final, so easy to change.

## 30.1 What is reused (main `ee808c5`)

| What | Where | Used for |
|---|---|---|
| Links to other daemons: `Win.links`, `bridges::Link { host, state: Connecting \| Up \| Lost \| Stopped, was_up, .. }`, `asks()`, `by_ts()`, `line()` | `bridges.rs:64-180`, `app_remote.rs:93-112` | the dot and the right-hand text, no new connection |
| Tabs per host: `Tab::host_label()`, `dropped()` (ssh exit 255), `Remote { host, live, ts, view }` | `app.rs:294-340`, `app_remote.rs:15` | tab count, "lost" |
| What other machines' sessions wait for: `host_sessions` (`Attention::Ask`), local tabs' `attention()` | `app.rs:421,459`, `app_sidebar.rs:164` (`ask_hosts`, up links only, every 3 s while the sidebar shows) | red for "waits for you" |
| ssh config hosts (`hosts::config_hosts`, a file read), `hosts::read_with_tailnet()` (`ssh -G` per host and `tailscale status --json`, both local) | `hosts.rs:123,403` | the names, on/off (`Online`, `LastSeen`) |
| Connecting by the Hosts screen's rule: tailnet first, then the bridge for `ssh-host.NAME.daemon = yes`, else plain ssh | `app_hosts.rs:180` `connect`, `tsway::first` | a click on a device |
| Timed child processes, no console window, process groups, ending by the unreaped child's handle | `hosts::without_console_window`, `githubs.rs:389-416`, `remote_install.rs:325` | scp and rsync |
| ssh's failure words (`bridges::verdict`), `hosts::config_args()` (`-F` for `HAETTY_SSH_CONFIG`) | `bridges.rs:42`, `hosts.rs:15` | failure lines; tests' own ssh config |
| Plain one-off tabs (`open_spec(TabSpec { custom, plain, .. })`), as `f` (ssh -L) and `u` (tailscale) do | `app_hosts.rs:93-161` | a transfer whose ssh must ask the person |

## 30.2 A: the Devices section (DV1)

**Place.** The last section of the sidebar, under Log and above the footer, in every tab kind (Claude Code, shell,
SSH, remote), since it is about the machine set and not the tab. Its rows are taken out of Log's room first: Log
keeps "the last lines that fit" as today, Devices keeps its rows. With no device to show the section is not drawn,
so every existing frame stays as it is.

**A row.** One device per line, the name first:

```
 Devices  3
 ● planck                    2 tabs
 ● pauli              asks · 1 tab
 ● dirac                   offline
 ● kdh02                    online
```

- The dot's colour and glyph come from one table, `devices::LOOK` (§30.6), keyed by the device's state, so the
  person's final meaning is a one-line change:

| State (first match wins) | Shown | Today's table |
|---|---|---|
| `Asks`: a session there (a tab here, or a session on its up link) waits for the person's answer | `asks` | red (colour 9) |
| `Dropped`: a link lost or stopped after it was up, or an ssh tab of it ended with 255 | `lost`, or the link's short line | red (colour 9) |
| `Connected`: a link up, or a live ssh tab | `N tab(s)` (`· ts` when over the tailnet) | green (colour 2) |
| `Online`: Tailscale says online, not connected | `online` | grey (normal) |
| `Offline`: Tailscale says offline | `offline` (`· seen 12-24` when it fits) | grey (dim) |
| `Unknown`: an ssh config host Tailscale does not know, not connected | nothing | grey (dim) |

  Red uses colour 9 (the colour of the `?` a permission question already shows), not colour 1, so that "red" means
  the same thing everywhere; the table holds the palette index, so either is one change.
- The right-hand text is dim and right-aligned; a transfer to or from the device (DV2) replaces it while it runs
  (`↑ 45%`, `↓ 12%`) and for 10 s after it ends (`sent`, `send failed`).
- A favourite has no mark of its own: favourites come first, in the person's order, then the others.

**Which devices.** (1) The favourites, always. (2) Any device with a tab, a link, an ask or a transfer now. (3) The
recent ones: up to `sidebar-devices-recent` (default 3) devices this window connected to in the last 14 days, after
the others. Nothing else: the tailnet's other peers stay on the Hosts screen. A device is counted once: names are matched
as the Hosts screen matches them (`hosts::short`, lower case; a config host that is a Tailscale device is that device).

**Favourites, and the automatic suggestion (the person asked for an opinion).** Pinned and unpinned only by the person:
`p` on a selected device row (Ctrl+Shift+E, then ↑/↓), `*` on a Hosts screen row, and the palette's `Devices: pin or
unpin this tab's device`. Kept in the state directory's file `devices` (one name per line, in order; `recent NAME UNIX_SECONDS`
lines for (3)). **Opinion: suggest, do not pin.** The recent devices of (3) are the suggestion: they show without being
pinned, drop out by themselves after 14 days or when 3 newer ones push them out, and `p` makes one a favourite. Pinning
automatically would move rows by itself and keep devices the person stopped using. `sidebar-devices-recent = 0` turns
the suggestion off.

**Selecting.** A click on a device row (Enter on the selected row with the sidebar keyboard):
- the device has a tab here: that tab becomes active (the most recently used one; the panes rule of MV1 applies);
- else: connect as the Hosts screen's Enter does (tailnet first, bridge, plain ssh), in a new tab; a failure goes to
  the hint place, as any refusal does (the Hosts screen is not opened);
- Shift+click or `c`: connect and run the host's `ssh-host.NAME.command` (Hosts' `c`).

**No polling by ssh.** The section reads only what the window already has (links, tabs, `host_sessions`). The one
thing it reads itself is `tailscale status --json` (local, through tailscaled's socket; no network connection) and the
ssh config's host names (a file): once when the section is first drawn, when the Hosts screen reads them anyway, on
window focus, and at most every 60 s while the sidebar shows and the section is unfolded (`sidebar_tick`). The section runs
no ssh, not even `ssh -G` (R4: no ssh to list hosts until the person asks; changed 2026-12-29 after `remote.sh` counted
three `-G` calls at start). A config host is matched to its device by its name as written until the person opens the
Hosts screen, whose `ssh -G` answers the section then keeps; an alias whose name differs from its device's shows that
device's on/off state only from then on. No ssh connection, no tailnet dial, no ping is made for the section: a device is "connected" only when the
person connected it.

**When space is short.** In this order, each step only when the one before is not enough:
1. Log gives up its rows (it already disappears below 3 free rows).
2. The recent devices go, then the others that are neither favourites nor connected.
3. The title line alone, with the counts: `Devices 5 · 2 connected · 1 asks` (cut from the right).
4. Nothing (the footer stays).
Width: the right-hand text goes before the name is cut; a name is cut with `…`. Folding the title (a click, or ←/→)
keeps only the title line with the counts. `sidebar-devices = off` hides the section like the other `sidebar-*`
switches. The narrow overlay (Ctrl+Shift+S) shows the same section.

## 30.3 B: moving files (DV2)

**Where it starts.**
- Hosts screen: `s` sends to the selected host, `g` gets from it (the keys line names them).
- Devices section: `s` and `g` on the selected device row.
- Palette: `Files: send to a device…`, `Files: get from a device…`, `Transfers` (the list).
- Dropping files or folders on the window (Windows and X11; §30.3.5): the send form opens with them filled in.

**The form** (an overlay over the terminal like the Hosts screen, grey only; the reserved line under the head for
questions and answers):

```
 Send to pauli · rsync                                            Tab: next field · Enter: start · Esc
 from   ~/data/run-12 ~/notes.md
 to     pauli:~/runs/▏
 recent ~/runs/  ~/inbox/  /scratch/kim/
 ─
 ↑ ~/data/run-12 → pauli:~/runs/        45%  120 MB of 266 MB  21 MB/s  0:07
 ✓ ~/a.txt → dirac:~/                   sent 12 KB in 0:02
 ✗ ~/b.bin → kdh02:C:/Users/kim/        failed: Permission denied (publickey) · t: try in a tab
```

- Two fields, `from` and `to`, typed (IME and paste go to the focused field), with the recent folders of that field
  (↑/↓ while the field is empty; Tab moves between the fields and the list, so it does not step through them). A done
  row says how long it took (`sent 12 KB in 0:02`), not the time of day: the crate has no local clock yet (DV2 review,
  2026-12-27). A remote folder is remembered per host; local folders once.
  Up to 8 each, in the state file `transfers`.
- Enter starts it. Before any byte moves, one check (§30.3.2); a question about existing names goes on the reserved
  line.
- The list below shows every transfer of this window run: `↑` send, `↓` get, `✓` done, `✗` failed, `–` cancelled.
  `x` on a running one cancels it (`x` again within 3 s is not needed: it ends at once, §30.3.3). `t` on a failed
  one opens a plain tab that runs `haetty transfer … --ask` for it, where ssh can ask the person (§30.3.4); a failure a
  second try cannot change (a source that is not there) offers no `t`. Esc closes the overlay; transfers go on and show
  in the Devices row (until DV1 is merged: an end shows on the hint line while the overlay is closed).

### 30.3.1 Which tool

`transfer-tool = auto | rsync | scp` (default `auto`). `auto` takes rsync when `rsync` is on this machine's PATH, the
host's `ssh-host.NAME.shell` is `posix` and the check (§30.3.2) found `rsync` on the host's PATH; else scp. A Windows
host (shell `cmd` or `powershell`) or this machine without rsync always gets scp, so everything works with scp alone.
The form's head names the tool before Enter (`· rsync` / `· scp`), after the check.

- rsync: `rsync -a --info=progress2 --no-inc-recursive -e "ssh <-F cfg> -oBatchMode=yes" [--ignore-existing] SRC… HOST:DEST/`
  (and the mirror for get). Never `--delete` or any `--remove-*` option: the arguments are built in one function and a
  test lists them.
- scp: `scp -r -p <-F cfg> -oBatchMode=yes SRC… HOST:DEST/` (SFTP by default in OpenSSH 9; no `-O`). scp has no
  "keep existing" option, so the names the person keeps are left out of the source list (only top-level names can be
  left out; §30.3.2).

### 30.3.2 Before it starts: one check, and asking before overwriting

One `ssh -oBatchMode=yes -oConnectTimeout=8 HOST` per transfer (it is part of the transfer the person started, not a
state read): whether `DEST` is a folder, which of the top-level names to be copied exist there, and whether `rsync` is
on the host's PATH. POSIX shell on a `posix` host; `cmd`/PowerShell words on a Windows host (`if exist`, `Test-Path`).
For a get the same check runs locally with `std::fs`, and the remote names come from the same one ssh call.

- Nothing exists: it starts.
- Some exist: the reserved line asks `3 of 5 exist in pauli:~/runs (run-12/, a.txt, …) · y: replace them · n: keep
  them, copy the rest · Esc: back`. `y` replaces files of the same name (inside a folder too, rsync and scp both
  merge into an existing folder and remove nothing); `n` keeps them (rsync `--ignore-existing`; scp leaves those names
  out); Esc changes nothing. With rsync, the question also says how many files `y` would replace inside the folders (`--dry-run
  --itemize-changes` with BatchMode, counted, not shown), built in DV3: `counting what y replaces` while it runs, then
  `y replaces 14 files` or `no file in them differs`; a dry run that fails or is still running when the person answers
  changes nothing (the answer never waits for it). scp has no dry run, so its question names the top-level names only.
- `DEST` is missing: `pauli:~/runs does not exist · y: create it · Esc: back` (`mkdir -p` in the same way; nothing else
  is created).

### 30.3.3 Progress, cancel, done, failed

- The tool runs as a child of the window under a pseudo-terminal of haetty's own PTY layer (`haetty-pty`, ConPTY on
  Windows), because scp prints its meter only to a terminal; rsync's `--info=progress2` and scp's meter are parsed from
  that output (`\r`-separated). Where the PTY cannot be used, the tool runs on pipes and the row shows the elapsed time
  without a percentage (rsync's percentage still reads).
- Cancel (`x`): Linux, SIGTERM to the child's process group, SIGKILL after 3 s, then the child is waited for; Windows,
  the child is ended and closing the pseudo-console ends what is left on it (scp's ssh); the PTY's job acts only when
  haetty itself dies. Only the unreaped child is signalled (never by name, RULES #19). The row says `cancelled
  · a part of NAME may be left in DEST` when scp was running (rsync removes its temporary file on SIGTERM).
- Done: exit 0. Failed: anything else, with the first useful line (`bridges::verdict` for ssh's words, else the
  tool's last error line), never a pop-up or a sound.
- One window runs at most 2 transfers at a time (`transfer-parallel`, 1–4); more wait in the list as `waiting`.
- A transfer ends with its window: closing the window cancels the running ones (they are children of the window).

### 30.3.4 Passwords and keys

haetty never sees one. The background run uses `-oBatchMode=yes`: when the host needs a password, an OTP or a new host
key, ssh refuses at once and the row says why with `t: try in a tab`; `t` opens a plain tab that runs `haetty transfer
send|get --ask … HOST FROM… TO` with the row's paths and the answers already given: its check and the tool run
without `BatchMode`, so ssh asks the person there, existing names and a missing folder are asked about on that
terminal (the check runs again, so nothing is replaced unasked even when the first check never ran), and the tool's own
meter shows. Running "the shown command" as it is would replace names no check compared (DV2 review, 2026-12-27). Agent forwarding, keys and
`ControlMaster` stay the person's ssh config.

### 30.3.5 Dropping files on the window

winit 0.30.13 delivers `DroppedFile` on Windows (OLE, on by default) and X11 (XDND, local `file://` paths only); on
Wayland it has no drop support at all (no data-device code in its Wayland backend; kramers runs GNOME on Wayland).
- Windows, X11: files dropped on the window (one event per path, gathered for 300 ms) open the send form with `from`
  filled in and the device list to choose `to` (favourites first, `↑/↓`, Enter). Nothing is sent before Enter.
- Wayland: no drop; the form's `from` field and the palette are the way (documented fallback, RULES #3). A later winit
  or the window's own data-device code could add it.

## 30.4 What is not done

No `--delete`, `--remove-source-files` or any deleting option; no sync in the background, no watching of folders; no
storing of passwords, keys or host keys; no new ssh connection for the Devices section; no auto-pinning; no change of
the stable instance, the user's ssh config or packages.

## 30.5 The pictures

Rendered from the real drawing functions (`sidebar::draw_with`, `TransferView::draw_at`, `HostView::draw`,
`Compose::build`) in IBM Plex Mono 13 pt and the three themes, each Devices picture in both colour tables (`color`,
`grey`): the sidebar at 124 columns (sidebar 42) and 30, 20 and 15 rows (the space steps of §30.2), the transfer form's
states (choosing a device, typing, the overwrite question, running with a done and a failed row, the list alone; the
running form also at 64 columns) and the Hosts screen's keys line at 110 and 64 columns. They are candidates for the
person, not reference frames. The module is `deviceslook.rs`; the command is in the record.

## 30.6 How the code is laid out (so the layout can change easily)

- `devices.rs`: pure, no I/O: `DeviceState`, `LOOK` (state → glyph, palette index or grey level, word), `Device`
  rows from plain inputs (`Facts`), the selection of which devices show (§30.2) and the space steps; unit tests for
  each rule. Changing a colour or a word is a change of `LOOK` only.
- `devicestore.rs`: the `devices` state file (favourites, recent), read and written atomically.
- `sidebar_devices.rs`, a child module of `sidebar.rs`: draws the section from `&[Device]`; `sidebar::draw` stays as it
  is, `sidebar::draw_with(m, devices, w, h, g)` is the new entry, so every reference scene and `Model` literal is
  unchanged.
- `app_devices.rs` (`impl Win`): gathers the facts from `links`, `tabs`, `host_sessions` and the cached Tailscale and
  config read, acts on a click (`device_go`), pins.
- `transfer.rs`: pure plan and command building (tool choice, rsync and scp arguments, the check script per shell, the
  progress parsers, conflict answers); `transferrun.rs`: the child under a PTY, progress events, cancel; `transferview.rs`:
  the form and the list (`key`, `draw`); `transferstore.rs`: the recent folders; `app_transfer.rs` (`impl Win`): opening,
  keys, events, drops.
- Existing files get only hooks: an enum arm, a field, a call, a key letter.

## 30.7 The DESIGN §2 sentences proposed (not written into design/01)

1. Devices (stage DV1): the sidebar's last section, under Log, lists the person's devices one per line, name first, with
   a dot before it whose colour says the state: colour 2 connected, colour 9 dropped or waiting for the person's
   answer, grey off or not connected; a dim right-hand text (`2 tabs`, `asks`, `offline`, a transfer's progress).
   Favourites first. A click goes to the device's tab or connects as the Hosts screen's Enter. **This breaks §2.2's
   "Idle screen shows no accent colour" (a connected device is green on an idle screen) and §2.3's check: the person's
   choice.** A grey-only variant keeps the rule: `●` normal for connected, `●` colour 9 only for asks (as `?` today),
   `✗` for dropped, `·` dim for off.
   **Decided 2026-12-29 (item 86): the grey-only variant is the default (`sidebar-devices-colors = grey`), red is
   colour 9, and §2.2 stays as it is; the coloured table stays a setting (`color`). The sentence for design/01 is
   therefore the grey one.**
2. A device's dot and text change with events (a link drops); the rows do not move except when a device appears or goes
   (a new connection, a favourite pinned): the section's height changes then, Log's room with it, never the terminal's.
3. Transfers (stage DV2): the form and list over the terminal as described in §30.3, grey only; the Hosts screen's keys
   line gains `s: send · g: get`, the palette three entries.

## 30.8 Tests

- Unit tests: the state rules and the table, the device selection and its order, the space steps; the store files;
  rsync and scp arguments (no deleting option ever, `-F` passed, `BatchMode`), the check scripts per shell, both
  progress parsers on recorded output, the conflict answers.
- Integration (`tests/transfer.rs`): a test sshd of the run directory (127.0.0.1, a free port, keys and homes in the run
  folder, `Subsystem sftp internal-sftp`), temporary folders only: send and get a file and a folder with rsync and with
  scp (rsync hidden from PATH), the overwrite question's `y`, `n` and Esc, a missing destination, cancel of a large
  file, a refused login. `haetty transfer` (a CLI word used by the tests and usable by the person) drives the same code
  as the form.
- No real device, no real home, no real ssh config is touched.

## 30.9 Overlaps with other branches (read 2026-12-27)

The record lists the files and regions that `haetty/rd1`, `haetty/sysbar` (and `-ui`, `-look`, `-mon`, `-nw`) and
`haetty/layout` also change, so the merges can be planned.
