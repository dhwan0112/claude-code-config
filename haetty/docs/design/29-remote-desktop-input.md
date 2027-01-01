# 29. Keyboard and mouse to a shown desktop (RD2)

**Status: approved by the person on 2026-12-27, all thirteen questions of §29.12 as recommended** (their words in
[history/2026-12-27-rd2.md](../history/2026-12-27-rd2.md)). Written on `haetty/rd1` beside RD1 as a proposal; built on
`haetty/rd2` and on `main` with the eighth merge batch ([record](../history/2026-12-31-batch8.md)), off by default. The approval covers the protected areas of §29.9 and nothing beyond them: a change outside that list stops
and asks first. The DESIGN §2 sentences and frames of §29.6 are still shown to the person before they are registered.
Stage text: [STAGES.md](../STAGES.md) "RD". Predecessor: [design/28](28-remote-desktops.md) (RD0, the way (b), RD1
view only); the decisions before RD1: [history/2026-12-27-rd-decisions.md](../history/2026-12-27-rd-decisions.md).

Numbering: this was written as design 23, beside RD0 (now design 28); the person's numbering table of 2026-12-27 makes it design 29 (the table: 22 keychain, 23 system bar, 24 tab width, 25 and 26 layout, 27 orch, 28 and 29 remote desktops and input, 30 device list, 31 agy).

What RD2 is: while a desktop is shown in a tab or a pane (RD1), the person can turn on "input" for that desk and then
type and move the mouse in it. Keys and pointer events travel the existing link to the daemon on the machine shown,
which injects them into that machine's desktop (X11: XTEST; Wayland/GNOME: the RemoteDesktop portal). RD2 adds no
clipboard (RD3), no resizing of the remote screen (RD3), no touch, no pen, no gamepad.

## 29.1 What exists (read 2026-12-27 in the worktree of `haetty/rd1`, read only)

| What | Where | RD2 uses it as |
|---|---|---|
| Roles `Control, Observe, Report, Task, View`; `allowed(m, role)` ends with `(_, Observe \| View) => false, (_, Control) => true`, so a new `ClientMsg` that is in no earlier arm is Control-only without an edit | `crates/haetty-daemon/src/roles.rs:10-37` (protected) | the base of §29.2; an explicit arm is still proposed (§29.9) |
| `Daemon::message` ends in a catch-all that sends any other message to `Daemon::input`, which returns silently for a variant it does not know | `roles.rs:274-285` | a new Desktop input variant would be allowed for Control and do nothing until an arm is added |
| The input hold: `Sess::input_held()` is `Claude::input_held()`, true while `info.asking` (a permission dialog is open, or was answered and its turn has not ended); a `Program`-origin write is refused while it holds, a `Human` one is not | `crates/haetty-daemon/src/lib.rs:245`, `crates/haetty-cc/src/state.rs:53`, `roles.rs:320-326` (protected) | the signal of §29.5; RD2 only reads it |
| Origins of input: `Origin::Human` and `Origin::Program`; RULES #14 (remote parties never answer permission prompts), #153 (tailnet input held to `Human` during a permission wait), #164 (a message from another machine is program input only), #172 (the daemon cannot tell the person's click from the window's own act, so the window is where the rule lives) | `docs/RULES.md` | the window-side rule of §29.4 |
| Tailnet rights: an allow entry carries `view` or `input`; `Right::View` admits only `Role::View`, `Right::Input` admits Control or View; `tailnet-listen = observe` admits Observe and View only | `crates/haetty-daemon/src/tailnet.rs:131-145`, `tailnet/listener.rs`; design/20 §20.3.4 | §29.2 |
| `haetty bridge --observe` forces `Role::Observe`; a bridge copies bytes both ways so new messages pass unchanged | `crates/haetty-proto/src/bridge.rs:53-121` | §29.2 |
| RD1 (design/22, `docs/history/2026-12-27-rd-decisions.md`): `DesktopOpen`, `DesktopNext`, `DesktopClose`, `DesktopOpened`, `DesktopUpdate`, `DesktopClosed` (protocol 35); ScreenCast-only portal session with `persist_mode = 2`, token in `state_dir/desktop-portal-token`; X11 through x11rb | the brief and `crates/haetty-desktop` | RD2 adds to them |
| Free Ctrl+Shift letters: used are T W P C V D S R E O K F X (close pane), digits; DESIGN §3.11's table | `docs/design/03-inner-identity-keys-product.md` §3.11 | §29.4 proposes `Ctrl+Shift+I`, to be re-checked when built |

## 29.2 Who may send input

1. **Only `Role::Control`.** `Observe`, `View`, `Report` and `Task` never send a Desktop input message and never receive
   a Desktop input answer. Today's `allowed()` already gives that by default (§29.1); RD2 adds the explicit arm so
   that the denial does not depend on a default that a later edit of the Control arm could change, and a test walks
   every message (the `roles_view.rs` walk) so that no future role gets it by accident.
2. **Over the tailnet only from an `/input` entry.** `Right::Input` admits Control; `Right::View` admits only View, so a
   `view` device cannot even connect as Control, and a View connection is denied every Desktop message (it may not
   even `DesktopOpen`, RD1). `tailnet-listen = observe` admits no Control. RD2 changes none of this; a test over the
   tailnet (the pattern of `tests/tailnet.rs`) shows: a `view` device's Control `Hello` is refused, so no input;
   an `input` device may.
3. **Never through `bridge --observe`.** That bridge forces Observe, which gets `Denied` for every Desktop message.
   A test through `serve(.., observe = true)` covers it (the pattern of `tests/bridge.rs`).
4. **No origin field.** The existing input messages carry `Origin` because a program may send them; a Desktop input
   message is only ever the person's key. So the window has exactly one place that builds one, fed only by the window
   system's own key and mouse events (not synthetic ones), never by the relay, the command line, the MCP server or
   an agent. A source test pins that (the pattern of `relay::tests::the_relay_has_no_path_that_types_as_the_person`):
   the constructor of Desktop input messages is called from one function, and no `haetty` subcommand and no MCP
   tool has a way to name it. `haetty` the command line gets no `desktop-key` command.
5. **A local process of the shown machine** (an agent in a haetty session there) can speak the protocol as Control over
   the local socket or its own `haetty bridge`. It cannot send a Desktop message with any effect while a permission
   question of its machine is open (§29.5), and without `desktop-input = on` (§29.7) none at all.

## 29.3 When input is allowed (the window's side)

Input is **off** when a desk opens. It is on only while all of these hold, checked by the window for every event it
would send:

1. The person armed it for this desk with a key in the window: `Ctrl+Shift+I` (toggle; the second press disarms),
   proposed because Ctrl+Shift is the window's shortcut family (§3.11) and the letter is free; or a click on the
   dim `input` word of the pane's strip (§29.6). Arming is never done by an event, a program, a message or a setting.
2. The desktop pane has the window's keyboard focus (the window is focused, this tab is the active tab, this pane is
   the focused pane) and the event is a real key or mouse event of the window, after the person pressed the arm
   chord in this window during this focus (the person pressed a key in that window).
3. The event is not one of the window's own shortcuts. The window keeps its shortcuts first, as for every tab: the
   Ctrl+Shift family, Ctrl+Tab, Ctrl+PageUp/PageDown, Alt+1..9, Ctrl+, , the palette, the keybind table. They are
   never sent to the remote desktop. So the remote desktop cannot receive those chords and cannot get the system's
   (Windows key, Alt+Tab, Ctrl+Alt+Del), which the window system keeps; this is said in the help line. Plain Ctrl+letter chords do go to the desktop.
4. The link is a Control link of a host whose `ssh-host.NAME.desktop-input` is `yes` (§29.7).
5. The daemon has answered `Granted` for this desk (§29.5, §29.8) and has not answered `Refused` since.

**Disarmed at once, with no automatic re-arming**, when: the window loses the focus; the tab or pane stops being the
focused one; the desk's link drops or reconnects; the daemon answers `Refused`; the setting of (4) turns off. Before
disarming the window sends a release for every key and button it holds down. Coming back always needs the arm chord
again. Reason: the person who looks away and returns types into the wrong place; a stuck key on a remote machine is
worse than one more chord. (Question 5 asks whether to relax the focus rule.)

Rate: pointer motion is coalesced in the window to the latest position at most 125 times a second; keys, buttons and
wheel are never dropped or merged. The daemon refuses more than 2000 input messages in a second from one client with
`Refused { reason: "too many" }` and disarms (a runaway client must not be a keyboard flood).

## 29.4 What travels, and how the keys and the pointer are mapped

### 29.4.1 Keys

`DesktopKey { desk, keysym: u32, code: u16, down: bool }`. `keysym` is an X11 keysym of what the person means
(`0x01000000 | codepoint` for a character without a named keysym, the X11 rule for Unicode keysyms); `code` is the
physical key as an evdev scancode (0 when unknown). Both are sent because the two machines have different layouts
(the person's Windows PC and Linux laptops, a Korean layout and IME among them): a shortcut such as Ctrl+C should be
the physical key, while typed text should be the character.

X11 on the machine shown (XTEST, `x11rb::protocol::xtest::fake_input`, event types KeyPress, KeyRelease,
ButtonPress, ButtonRelease, MotionNotify; the XTEST extension is checked at open and absent means `Refused`):
- On open the daemon reads the server's keyboard map (`GetKeyboardMapping` over `min_keycode..max_keycode`) and,
  through XKB, the current group and the layout's levels. The core protocol's four columns hold only two groups of two
  levels; a layout with a second group (`us,kr` and similar) or a third level is only visible through XKB, so the
  daemon reads the map with XKB `GetMap` and the group with `GetState`. A core-only lookup would press the wrong key
  when the group is not the first (the "XKB group issue"); the design therefore never trusts column 0 of the core map.
- Order: (a) if `code + 8` (the evdev-to-X offset) gives the same keysym as `keysym` in the current group, press that
  keycode (exact physical behaviour); else (b) search the current group's levels for `keysym` and press its keycode,
  holding Shift or the level's modifier around it; else (c) bind the keysym temporarily to a spare keycode with
  `ChangeKeyboardMapping`, press it, and restore the entry afterwards (the way `xdotool` types characters, which is
  what a Hangul syllable or an emoji needs; the server tells clients with `MappingNotify`, a visible but harmless
  flicker for them); else (d) drop it and count it. A modifier pressed by the person (Shift, Ctrl, Alt, Super) is sent
  as its own key event, so (b)'s extra Shift never fights it: the daemon tracks the modifiers it holds and releases
  only its own.
- The daemon records every key it pressed and not released, and releases all of them when the client disarms, the
  link drops, the desk closes, the daemon refuses, or the setting turns off (§29.8). No key can stay stuck because a
  window crashed.

Wayland/GNOME on the machine shown (RemoteDesktop portal): `NotifyKeyboardKeysym(session, {}, keysym, state)`;
the compositor maps the keysym with its own keymap, so (a)–(d) above are the compositor's problem. For a physical
shortcut the daemon calls `NotifyKeyboardKeycode` with the evdev `code` when `code != 0` and the person's key is a
modifier or a chord member (Ctrl, Alt, Super held), and `NotifyKeyboardKeysym` otherwise. Whether Mutter's keysym path
picks the right group for a Korean layout on kramers is not documented and is one of the portal test's checks
(§29.10).

IME: Windows' IME composes Hangul on the viewing side. RD2 sends the committed text only: each committed character as
a Unicode keysym, down then up; no composition state, no preedit string, and the Hangul/Hanja keys are sent as keys
(`Hangul` 0xff31) for a machine that has its own IME. (Question 7.)

### 29.4.2 Pointer: from the scaled pane to the remote screen

The pane draws the received picture (`Canvas`, `width × height` in the stream's coordinates) scaled by `s` into the
pane's rectangle of the window, centred with an empty border (RD1: "scaled to fit"). The two measures that matter on
kramers: the monitor is 1920×1080 pixels at scale 1.25, and the ScreenCast stream reports its **logical** size,
1536×864 (design/22, the RD1 probe). The picture, the stream and the portal's pointer API all use the **logical**
space, so no 1.25 appears in the mapping:

```
x_remote = floor((x_window - pane_x - border_x) / s)      0 <= x_remote < width
y_remote = floor((y_window - pane_y - border_y) / s)      0 <= y_remote < height
```

- `x_window`, `y_window` are the window's physical pixels (the viewer's own HiDPI factor, for example Windows at 150 %,
  is already inside `s`, which is pane physical pixels per remote logical pixel).
- A position in the border or outside the pane is **not sent** (and not clamped), so a click on the margin does
  nothing remote. A drag that leaves the pane keeps the button grab in the window and sends the last inside
  position; the release is sent.
- `DesktopPointer { desk, x: u16, y: u16, w: u16, h: u16 }`: `w` and `h` are the picture size the position was computed
  against. The daemon compares them with the size of its current capture; a mismatch (the remote resolution or scale
  changed meanwhile) drops the event, which is better than a click in the wrong place. The next `Update` with
  `reset` brings the new size.
- Wayland: `NotifyPointerMotionAbsolute(session, {}, stream_node, x, y)`, `x` and `y` in the stream's logical space
  (the portal documents the "logical_size stream property"), so `(x_remote, y_remote)` goes through unchanged:
  on kramers 0..1535 and 0..863, the fractional scale is the compositor's.
- X11 (pauli): XTEST `MotionNotify` with `rootX, rootY` absolute in the root window's pixels, and the capture is the
  root window, so again the same numbers (1920×1200, window scaling 1). If the capture were a sub-rectangle of a
  multi-monitor root, the daemon adds the monitor's origin; RD1 captures the whole root, so this is zero.
- Wheel: `DesktopWheel { desk, dx: i16, dy: i16 }` in 1/120 notch units (the Windows and winit convention); X11
  turns whole notches into button 4/5/6/7 presses and releases (RULES #60: one press per notch, no release read as a
  second notch, as with the terminal wheel); the portal gets `NotifyPointerAxisDiscrete` for whole notches and
  `NotifyPointerAxis` for finer steps.
- Buttons: `DesktopButton { desk, button: u8, down: bool }`, 1 left, 2 middle, 3 right, 8 back, 9 forward; X11 buttons
  1..3, 8, 9; the portal gets Linux evdev codes (BTN_LEFT 0x110 and so on).
- The viewer's own cursor stays the operating system's, so the pointer the person moves is never late; RD1's drawn
  remote cursor shows where the remote cursor is. (If both disturb, a later choice; not an RD2 blocker.)

## 29.5 The permission question: the risk, and the rule

haetty never answers a permission question of Claude Code; only a key the person pressed in the window answers one
(CLAUDE.md "Not deleted"; RULES #14, #153). The desktop path is the first way keys reach another machine without going
through a terminal session, so it can bypass every check the daemon has for sessions (`Origin`, `input_held`).
Concretely, the cases:

| Case | What happens without a rule | Rule |
|---|---|---|
| **A. A session of the shown machine's daemon asks**, and its haetty window is on the desktop shown (the most common: kramers' own window with a Claude Code tab) | The pane shows the prompt. The person (or anything holding a Control link) sends `y`/`Enter`/a click through XTEST or the portal; the window of kramers gets it as a real key and answers. The daemon of kramers never saw an `Origin`, so `input_held` and #153 do not apply. | **R1** below |
| **B. An agent on the shown machine sends the Desktop input itself** (a Claude Code session there runs a program that speaks the protocol as Control over the local socket or a bridge, and types the answer to its own question) | A self-approval: the agent's own question is open, and the daemon is the keyboard. This is the worst case, because it needs no person at all. | **R1** (the question is open in that very daemon; the refusal is in the daemon) and **R2** |
| **C. A session of another daemon on the same machine asks** (the dev instance injects while the stable instance's session asks; haetty's own `HAETTY_INSTANCE=dev` next to the stable one that hosts this very session) | R1 sees only its own sessions | **R4** (residual, stated) and Question 3 |
| **D. A haetty window on the shown machine shows a remote session that asks on a third machine** (kramers' window attached to pauli's session; the question is pauli's) | kramers' daemon does not know pauli's question | **R4** (residual, stated) |
| **E. Claude Code outside haetty** (a plain terminal) | haetty does not know | out of scope: haetty never observes it (design/01) |
| **F. Type-ahead**: the person presses keys while a question opens | Keys in flight answer it | **R3** |

**R1 (the rule).** The daemon of the machine shown refuses every Desktop input message (key, pointer, button, wheel;
motion and wheel included, for simplicity: a hovered, scrolled or clicked prompt must not matter) while **any of its own
sessions has `input_held()`**, that is, from the moment a Claude Code permission dialog opens until the turn that
followed its answer has ended, the same span the program-origin refusal already uses. The refusal is
`DaemonMsg::Denied { what: "desktop key while a permission dialog is open or was answered and its turn has not ended" }`
(the existing wording pattern) plus `DesktopInputState { Refused }`, an event-log line `desktop_input_refused`
with the session id and no content, and the daemon releases every key it holds (§29.4.1).
- Check, in the daemon, in the one function that every Desktop input message passes before it reaches the injector:
  `any_session_input_held()` over the `sessions` map, read on the daemon's own thread (the input path is the owner
  thread, `Daemon::message`), at each message, no cache; it is also run when a session's `asking` turns true, which
  triggers the release and the `Refused` state at once even if no key is in flight.
- The refusal is not a Claude Code decision and answers nothing: it only withholds the person's input from the
  desktop.

**R2 (no way for a program to send).** Per §29.2 (4): one window function builds the messages; no origin claim exists
to forge; the daemon accepts Desktop input only from `Role::Control` and only when its machine's `desktop-input` is
`on` (§29.7) and the desk is armed. Together with R1 an agent cannot answer its own question with the daemon, and cannot
use a persisted portal consent as a keyboard: it would need the machine's setting on, a Control link, and no question
open in the machine's daemon, and it would act while its own sessions are running, not asking.

**R3 (type-ahead and re-arming).** When R1 refuses, the window disarms (§29.3) and does **not** re-arm when the question
ends; the person arms again with the chord. So keys typed before and during the question cannot arrive after it; and the
answer to a question is given where the question's own tab is (a haetty tab of that session, where `Origin::Human` and
the existing rules apply), not through the desktop.

**R4 (residual, accepted by the person on 2026-12-27, Question 3; stated, not solved).** RD2 does not stop a
permission question of another haetty instance on the same machine (case C) or of a remote session shown in a window
on the shown machine (case D), nor case E. Cases C and D, and E, are not covered: the daemon cannot know them. What covers
them is that the person arms input knowingly, sees the pane (the prompt is on the shown screen) and chooses; and that
the people who can send are exactly the Control links of the owner's own tailnet devices with an `/input` entry, the
same trust that lets them type `y` into a session today (RULES #153 holds input to `Human`, not to a different
person). If the person wants more, two further options exist, both costing more: (i) the window of the shown machine
reports "a tab of mine asks" to its local daemon through a new message, which the daemon adds to R1's check (covers D,
needs a new protected message and each window's honesty); (ii) refuse while a haetty window of the shown machine has the
focus (X11: `_NET_ACTIVE_WINDOW`; Wayland: not knowable from outside the compositor, so it fails on kramers).
Recommendation: R1..R3 now, R4 stated, (i) only if the person asks. Question 3.

Why not (ii) as the main rule: on Wayland the daemon cannot read which window has the focus, and kramers is the Wayland
machine; a rule that works on one of the two machines is not a rule. Why not refuse the whole desktop whenever haetty
runs there: haetty runs on both machines all the time.

## 29.6 How it is shown (DESIGN §2 terms; new element, so a DESIGN §2 change and frames first)

Everything dim, no accent colour, no sound, no new glyph the font may lack (IBM Plex only):
- **Tab title**: while armed, the tab gets the dim word `input` after its title (the pattern of the dim `✉`, `◦`,
  `✎` marks, but a word, so it needs no glyph); not armed: nothing, as today.
- **The pane's bottom strip** (a row the desk reserves, blank until it has something to say, DESIGN §3.10's style):
  disarmed with input available: `view · Ctrl+Shift+I to type`; armed: `input on · Ctrl+Shift+I to stop`; refused:
  `input off · a session asks here` or `input off · desktop-input is off on kramers` or
  `input off · waiting for consent on kramers`; no portal grant: `input off · no consent on kramers`.
  All in the dim grey; the focused-pane marks of §2.1 (solid cursor, title) are unchanged.
- While armed the pane has a one-cell dim frame line on its edge (the separator's own dim line), so a glance at the
  window tells which pane types into a machine. No accent unless the person decides: Question 8 asks whether armed
  should use the accent colour; recommendation no.
- A permission question of a haetty session keeps its own mark as always; nothing here changes the attention marks.
- The tab of a desk whose host has `desktop-input = no` shows no input line at all, only `view`.
- DESIGN §2 sentences and three-theme reference frames for the armed, refused and consent-waiting strips come to the
  person first, as for RD1; registered only after approval ("DESIGN §2 change, approved").

## 29.7 How it is turned off

| Level | How | Who | Default |
|---|---|---|---|
| This desk | `Ctrl+Shift+I` again, and every automatic disarming of §29.3 | the person in the window | off at open |
| This host, on the viewing machine | `ssh-host.NAME.desktop-input = yes\|no` in the viewing window's config, file only, like `ssh-host.NAME.daemon`; `no` hides the arm chord and the strip's offer | the person on the viewing side | `no` |
| The shown machine | the daemon's `desktop-input = on\|off` (file only; read by the daemon, re-read at most every 2 s by the file's change time, and on each arm request, so turning it `off` takes effect within seconds: release all keys, answer `Refused`, close the input part of the session; the capture goes on) | **only the machine's owner**, by editing that machine's own config; no message changes it, no window, no CLI over the link, no MCP tool | `off` |
| The portal, on GNOME | the screen-sharing indicator in GNOME's top bar: Stop ends the session (and the portal's `Closed` signal is handled by dropping input and the capture; the restore token is deleted so a new start asks again); Settings (the portal's permission store) can remove the grant (a restore that fails asks again) | the person at the shown machine | — |
| X11 (pauli) | no portal and no indicator; `desktop-input = off`, or ending haetty's daemon there, are the switches | the owner | — |

Both settings must be on for input: viewer's `ssh-host.NAME.desktop-input = yes` and the machine's own
`desktop-input = on`. A forgotten remote setting therefore never gives a window input to a machine whose owner did not
say so, and the owner's `off` wins over any window.

## 29.8 The portal on Wayland/GNOME: one session for the picture and the input

RD1's session is ScreenCast only. RD2 needs one session that carries both, because absolute pointer motion is given relative to a
ScreenCast stream of that same session:
the portal's RemoteDesktop interface documents that a RemoteDesktop session can be passed to the ScreenCast
`SelectSources` and `OpenPipeWireRemote`, **and that persistence of a combined session is managed exclusively through
RemoteDesktop's `SelectDevices` (`persist_mode`, `restore_token`); the ScreenCast `SelectSources` persistence options
must not be used with a RemoteDesktop session.** What follows:

1. **Call sequence of a combined session**: `RemoteDesktop.CreateSession` → `RemoteDesktop.SelectDevices(types = 3
   (keyboard and pointer, not touch), persist_mode = 2, restore_token = the stored one)` →
   `ScreenCast.SelectSources(session, types = 1 monitor, cursor_mode = 4 metadata)` with **no** persist options →
   `RemoteDesktop.Start` (the one dialog; the result carries `devices`, `streams` and a new `restore_token`) →
   `ScreenCast.OpenPipeWireRemote` (the fd of RD1) → `NotifyPointerMotionAbsolute`, `NotifyPointerButton`,
   `NotifyPointerAxis*`, `NotifyKeyboardKeysym/Keycode` with `stream = the node id of Start's streams`.
2. **One consent for both**: the person answers one dialog on kramers. GNOME's dialog (read in
   `xdg-desktop-portal-gnome`'s `remotedesktopdialog.ui` and `.c`, 2026-12-27): title **"Remote Desktop"**, buttons
   **"Cancel"** and **"Share"**, a heading **"An app wants to remotely control your computer and share your screen.
   Choose what you'd like to share."** (with the app's name instead of "An app" when the caller has a known application
   id; a plain process started by systemd or a shell has none, so the dialog does not name haetty), a switch
   **"Allow Remote Interaction"** (input is granted only when it is on), a check box **"Remember This Selection"**
   (shown when the request asked for persistence; the person must tick it, or the restore token is not kept), and
   "Allow Clipboard Access" (hidden unless the clipboard was asked, which RD2 does not do). The wording is GNOME 50's
   source as of `main`; kramers' installed version was not compared, and the person reads the real dialog at the
   first run (§29.10).
3. **Restore token semantics**: single-use; each `Start` returns a new token that replaces the old (RD1 already writes
   it atomically, mode 0600). A token from RD1's ScreenCast-only session does **not** restore a combined session (a
   different kind of session), so **the first RD2 start asks once more at kramers** (the person clicks Share with the
   switch and the box on). After that, restores are silent. If a restore fails (a monitor gone, the grant removed) the
   portal asks as normal; the daemon then shows `input off · waiting for consent on kramers` in the pane (the dialog is
   on the shown screen, visible in the pane, but the person cannot click it from there; the person goes to kramers once).
4. **When the combined session is made**: only when `desktop-input = on` on that machine. Then the daemon opens the
   combined session for every Wayland desk on its first `DesktopOpen` instead of RD1's ScreenCast-only one, so the
   stream and the input never come from two sessions. With `desktop-input = off` it keeps RD1's session and the token
   file of RD1 untouched (`desktop-portal-token`); the combined token is a second file, `desktop-portal-input-token`,
   so that switching the setting back and forth does not lose either grant.
5. **Not granted** (Cancel, the switch off, the token gone, the dialog times out after 120 s): the daemon falls back
   to RD1's ScreenCast-only session, so the desk stays a working view-only desk, and answers
   `DesktopInputState { Refused { reason: "no consent" } }` to an arm request. Input never starts a consent dialog
   by itself while `desktop-input = off`.
6. **EIS and libei or D-Bus Notify\***: the interface offers `ConnectToEIS` (a unix socket, the EI protocol, libei on the
   client; marked as recommended in the portal documentation) or the `Notify*` D-Bus methods. They cannot be mixed
   in a session. RD2 uses the D-Bus `Notify*` methods through haetty's own small D-Bus client (RD1 brief: no zbus, no
   libdbus, no dev headers installed), because libei has no run-time library on the machines (RULES #7 lets only libc,
   libm, libgcc_s, ld-linux, libdl, libpthread, librt be linked, so libei would have to be dlopen'ed, and the EI
   protocol is a stateful binary protocol with device regions, big for the gain). The `Notify*` path is
   documented and works in Mutter as far as known; the portal test (§29.10) is what proves it on kramers. If it fails
   on kramers, Question 9's fallback applies.
7. **X11 needs no portal**: XTEST on the display RD1's X11 source opened; no dialog; the owner's `desktop-input = on` is
   the only consent, which is why the X11 case relies more on §29.5 and §29.7.

## 29.9 What is never done, and the protected areas that change

Never in RD2:
- No clipboard (RD3). The portal's `clipboard_enabled` is not requested; the dialog's clipboard switch stays hidden.
- No input to a haetty session through the desktop path as a shortcut around the session's own input path, which keeps
  its origin rules: the pane is a picture of a desktop; sessions are typed to in their own tabs.
- No answer to a permission question (R1..R3, §29.5); haetty never answers one.
- No key or pointer from a program, a command, the MCP server, the relay, a message from another machine (RULES #164),
  a script or a test of the real session; no input without the arm chord of this desk in this window; no input over
  a View or Observe link, or through `bridge --observe`.
- No logging of typed text, keys or pointer positions (RULES #11 and CLAUDE.md "Not logged": the event log gets
  `desktop_input` with only the counts per minute and the refusals' reasons, never a keysym or a coordinate); no key
  names in `Debug` output (`DesktopKey` prints only that it is a key event).
- No change to the settings haetty injects into Claude Code (`crates/haetty-cc/src/settings.rs`: none), none to the hook
  output rules (`report.rs`), none to the attention state or `asking`: RD2 reads `input_held` and changes nothing in
  how it is computed.

Protected areas that change (CLAUDE.md "Protected areas", RULES #23, #176; each commit says "protected area, approved
(REASON)" after the person's review, in a commit of its own):

| Path | What changes | Why it is protected |
|---|---|---|
| `crates/haetty-daemon/src/roles.rs` (listed in `tools/protected-paths`) | `allowed()` gets explicit arms: the Desktop input variants are `Control` only, all other roles denied; `Daemon::message` gets arms that send them to the desktop input module before the catch-all `input =>` arm (which would otherwise ignore them); the refusal of §29.5 R1 is called from there | the IPC role checks (`Daemon::message`) |
| `crates/haetty-daemon/src/desktop/input.rs` (new) | the one function every input message passes: setting check, `Control`, armed desk, R1's check, key-state tracking and release, the rate limit, the XTEST injector call; a unit test that no other module calls the injector | the input hold and the permission-question path |
| `crates/haetty-daemon/src/desktop/portal_input.rs` (new) | the RemoteDesktop session, `SelectDevices`, the `Notify*` calls, the second token file, the `Closed` handling | the portal consent |
| `crates/haetty-daemon/src/lib.rs` (not listed) | the read-only `any_session_input_held()` and the new `Ev` arm; the part that reads `input_held` is flagged in the commit message, `Sess::input_held` itself is unchanged | the hold is read here; flagged, not newly listed |
| `crates/haetty-gui/src/deskinput.rs` (new) | the only builder of Desktop input messages; arm and disarm; the check that the event is real and not a shortcut; the pointer mapping; release on disarm | the window is where "a key the person pressed" is decided (RULES #172) |
| `docs/DESIGN.md` §2 and `docs/design/01-principles-and-outer.md`, `crates/haetty-gui/tests/reference/**` | the `input` word, the strip, the armed frame line and their frames | DESIGN §2 and reference frames; "DESIGN §2 change, approved" |

**Additions proposed to `tools/protected-paths`** (a separate protected-area commit, `tools/check-protected.sh` lists
itself): `crates/haetty-daemon/src/desktop/input.rs`, `crates/haetty-daemon/src/desktop/portal_input.rs`,
`crates/haetty-gui/src/deskinput.rs`. Also proposed (the person's file, so a proposal only): one sentence in
CLAUDE.md's protected-area list ("desktop input: who may send it and what stops it"), and a RULES row for the rules of
§29.2 and §29.5 with its enforcement (the tests of §29.10).

Not changed: `crates/haetty-cc/src/report.rs`, `state.rs`, `settings.rs`, `proxy.rs` (no edit), the stable install
files, the shared runtime directory (the new token file is in the state directory, as RD1's).

## 29.10 Wire messages, and tests

**Messages**, appended at the **end** of `ClientMsg` and `DaemonMsg` (postcard variant indices); the protocol number is
the next free one at the merge (35 if RD1 takes it, 36 if RD1 is already merged; nothing claims 36 today):

| Message | Fields | Role |
|---|---|---|
| `ClientMsg::DesktopInput { desk, on: bool }` | arm or disarm | Control only; on `on = true` the daemon checks the setting, the grant and R1, then answers |
| `ClientMsg::DesktopKey { desk, keysym: u32, code: u16, down: bool }` | one key event | Control only, after arm |
| `ClientMsg::DesktopPointer { desk, x: u16, y: u16, w: u16, h: u16 }` | absolute position in the picture, with the picture size it was computed for | Control only |
| `ClientMsg::DesktopButton { desk, button: u8, down: bool }` | buttons 1, 2, 3, 8, 9 | Control only |
| `ClientMsg::DesktopWheel { desk, dx: i16, dy: i16 }` | in 1/120 of a notch | Control only |
| `DaemonMsg::DesktopInputState { desk, state }` with `state` one of `Granted`, `Waiting` (a consent dialog is open on the shown machine), `Refused { reason }` | the answer to `DesktopInput` and every later change (R1, setting off, portal closed, rate) | sent only to the Control client that holds the desk |

`reader_loop` needs its own arm for `DesktopInputState` (design/22's trap: an unknown `DaemonMsg` falls into the replies
queue). `msg_name` and the `roles_view.rs` walk list the five new `ClientMsg` variants. A View, Observe, Report
or Task client gets `Denied`. Version tests: the two in `wire.rs` that list the versions, the View-last test,
`ipcfuzz.rs`.

**Tests** (nothing in them touches the real display, portal, `~/.config/haetty*`, the stable instance or the real
`claude`; `HAETTY_TEST_TMP=/tmp/rd2-…`, isolated `HOME`, a dev instance):
1. **Fake X server with XTEST**: Xvfb on a private display number in the run directory (it has XTEST and XKB). A test client
   (x11rb) opens a window on it, selects KeyPress, KeyRelease, ButtonPress, ButtonRelease, MotionNotify and Wheel
   buttons, and the daemon's X11 source and injector inject through a window-less desk. Checks: a letter, a shifted
   letter, a modifier chord, a key not in the layout (spare keycode, and the keymap is restored afterwards), a second
   group (`setxkbmap us,kr` with `-option grp:…` set by the test, group switched, then keys), a wheel notch (one press), a
   release after disarm (nothing stays down), pointer positions in the corners, and a size mismatch dropped. The keysym
   mapping and the pointer mapping also have pure unit tests: the letterbox formula for a stream of 1536×864 in
   panes of several sizes and window scales (1.0, 1.25, 1.5, 2.0), clamping, the border not sent.
2. **Role and rule tests**: every role through every Desktop message (walk), over the local socket, a bridge, a
   bridge `--observe` and the tailnet (`view` entry, `input` entry, `observe` listener); the source test that the
   Desktop messages are built in one window function and that no command line or MCP tool names them; the setting
   matrix (both on, one off, `off` while armed releases within 2 s).
3. **The permission rule**: with the existing fake-Claude permission harness (`tests/permission.rs`): a session asks, a
   Desktop key is `Denied` and the fake X server sees nothing; the held keys are released at the moment it asks; the
   question is answered by the person's key in the session, the turn ends, a Desktop key is refused until the client
   arms again (R3) and then accepted; two sessions, one asks (still refused); the `Program` path remains refused as
   today.
4. **Window tests** (headless window, recorded input): disarmed by focus loss, tab switch, pane switch, link
   loss; shortcuts never forwarded; the arm chord; the strip text; frames for DESIGN §2 after approval.
5. **The portal test the person runs once** (kramers, a dev instance, `HAETTY_INSTANCE=dev`, never the stable one;
   cheap, not a heavy run): an `#[ignore]` test in `crates/haetty-daemon/tests/` started by hand through
   `tools/heavy.sh` as `cargo test -p haetty-daemon --test desktop_portal_input -- --ignored --nocapture`, which
   (1) with `desktop-input = on` in the dev config makes the combined session; the person clicks **Share** once
   with the switch and the box on and copies the dialog's real wording into the record; (2) sends "haetty rd2 test"
   and a backspace run into a text editor window the person has opened with an empty file, moves the pointer to the
   corners of the stream (the mapping with scale 1.25) and clicks a harmless button the person pointed out; (3) asks the
   person to confirm what appeared; (4) ends and restarts, and shows that the second start has no dialog (one
   token); (5) the person stops the sharing in GNOME's indicator and the test shows that input ends, the token is
   dropped and a new start asks again; (6) types a Hangul syllable and an uppercase letter to check the keysym path
   on the Korean layout. The test prints keysyms only for its own text, writes nothing to disk but its run folder
   and the dev token file, and never types anywhere without the person's "go".
6. **Not testable without the person**: GNOME's dialog wording on kramers' version and the indicator; the Windows
   side's key events (IME commit, the Windows key, Alt+Tab) on KDH02 ("Windows unverified" per RULES #121, added to the
   Windows check list).

## 29.11 Size and risks

- Size: about 1200 lines (daemon 500 with the XKB mapping; portal input 250; window 300; wire and roles 150) plus tests
  of about the same size; no new dependency (x11rb's `xtest` and `xkb` features are in the same crate RD1 uses; the
  D-Bus client is RD1's). Size effect on the binary: x11rb's two features, a few tens of KiB; not measured.
- Risks: (1) Mutter's keysym path on the Korean layout (the portal test); (2) the first consent needs the person at kramers
  once; (3) R4's residual cases; (4) a key is lost when the viewer's window system keeps it (Windows key, Alt+Tab);
  (5) XKB on pauli's layout was not read (`setxkbmap -query` not run: a read-only check of the person to do);
  (6) the one-session change means RD1's token cannot be reused, so one more click.
- Not run or read in this session: no portal call, no key sent, no X server touched; kramers' and pauli's layouts, the
  GNOME indicator's wording and the Mutter source were not read.

## 29.12 Questions for the person (answered 2026-12-27: all as recommended)

The person's answer, item by item, is in [history/2026-12-27-rd2.md](../history/2026-12-27-rd2.md). Question 9 stays
open until the portal input test on kramers; Question 12's sentences are proposals only.

1. **Approve RD2 as a protected-area change?** Needed: a yes or no to §29.9's list (roles.rs arms, the input module,
   the portal input module, the window's one builder, `tools/protected-paths` additions, DESIGN §2). Recommendation: yes,
   after reading §29.2, §29.5 and §29.7. Follows: no input code is written before the answer; with a yes, the commits
   say "protected area, approved (...)" with your words, and the strip's frames come to you first.
2. **The permission rule (R1 and R3):** refuse all desktop input on the shown machine while any of its sessions has an
   open permission question or its turn has not ended, and never re-arm by itself? Recommendation: yes. Follows:
   `desktop/input.rs` implements R1, tests of §29.10 (3); with a no or a looser rule I write the rule you choose and the
   test, and say the risk in the commit.
3. **The residual cases (R4):** accept that a permission question of another instance on the same machine, or of a
   remote session shown in a window on the shown machine, is not covered? Recommendation: accept now; add the
   window-reports-an-open-question message (option (i)) only if you want it. Follows: with option (i), one more protected
   message and a window rule.
4. **The two settings:** viewer `ssh-host.NAME.desktop-input = no` by default, and the shown machine's
   `desktop-input = off` by default, set only by its owner in that machine's file? Recommendation: yes; you set both on
   kramers and pauli yourself when you want input. Follows: nothing is on for you until you edit the two files (I do not
   edit your config files).
5. **Arming and disarming:** `Ctrl+Shift+I` toggles; every focus, tab, pane or link change disarms and needs the chord
   again. Alternative: keep armed across a window focus change. Recommendation: the strict version (§29.3). Follows:
   the chord's clash check against DESIGN §3.11 when built; a different letter if you prefer.
6. **How it is shown:** a dim `input` word on the tab, a dim strip text and a dim frame line, no accent colour.
   Recommendation: yes. Follows: DESIGN §2 sentences and three-theme frames (IBM Plex) shown to you before they are
   registered.
7. **Keys and the Korean keyboard:** send the keysym and the physical code, the committed IME text as Unicode
   keysyms, no preedit; Windows' own chords (Windows key, Alt+Tab) stay with Windows and haetty's Ctrl+Shift chords
   stay with haetty. Recommendation: yes. Follows: the portal and Xvfb tests of Hangul; Ctrl+Shift chords cannot go to
   the remote desktop (if you want one, a "send next key" prefix is a later choice).
8. **Accent colour for "armed":** none (recommended) or one. Follows: the armed frame's colour in the frames.
9. **If the portal's `Notify*` calls do not work on kramers** (the portal test fails): fall back to `ConnectToEIS` with an
   EI client of our own (about 600 more lines, dlopen-free but a new binary protocol), or leave kramers view-only and
   give input on X11 (pauli) only. Recommendation: look at the test's result first; then pick the second unless input
   on kramers matters most. Follows: the stage splits (RD2a X11, RD2b Wayland).
10. **The one more click at kramers:** the combined session cannot reuse RD1's token, so after RD2 is installed you press
    Share once on kramers with "Allow Remote Interaction" and "Remember This Selection" on. Acceptable?
    Recommendation: yes (it is the portal's rule, §29.8). Follows: a line in the start commands.
11. **The protocol number:** the next free at merge (§29.10); RD1's 35 and RD2's 36 if both merge in that order, or one
    number if they merge together. Recommendation: separate numbers (a dev window can still test RD1 alone). Follows:
    version tests renamed at the merge.
12. **CLAUDE.md and RULES:** may I propose one sentence in CLAUDE.md's protected areas and a RULES row for desktop input?
    (They are your files; I only propose, you or your approval commit.) Recommendation: yes. Follows: the text is in
    the RD2 commit message and handoff.
13. **Auto-off after idle:** disarm after 10 minutes without a key or a click in the pane (recommended: a keyboard left
    on in a remote desktop is a risk), or never. Follows: one timer in the window and the strip text `input off · idle`.

## 29.13 Sources

Read in this session (2026-12-27):
- xdg-desktop-portal RemoteDesktop (version 2): https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html
  (`CreateSession`, `SelectDevices` with `types`, `persist_mode`, `restore_token`; `Start` results `devices`, `streams`,
  `restore_token`, `clipboard_enabled`; `NotifyPointerMotionAbsolute(session, options, stream, x, y)` in "the streams
  logical coordinate space"; `NotifyPointerButton` with evdev codes; `NotifyPointerAxis`, `NotifyPointerAxisDiscrete`;
  `NotifyKeyboardKeycode`, `NotifyKeyboardKeysym`; `ConnectToEIS`, once per session, after `Start`, and no `Notify*`
  after it; "persistence for combined remote desktop and screen cast sessions is managed exclusively through this
  portal").
- GNOME's consent dialog: https://github.com/GNOME/xdg-desktop-portal-gnome/blob/main/src/remotedesktopdialog.ui and
  https://github.com/GNOME/xdg-desktop-portal-gnome/blob/main/src/remotedesktopdialog.c (the heading, the "Allow Remote
  Interaction" switch, "Remember This Selection", "Share" and "Cancel").
- ScreenCast portal (`persist_mode`, single-use `restore_token`, `OpenPipeWireRemote`, the stream's `logical_size`/`size`
  properties): https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html (read for
  design/22; the `logical_size` property is cited by the RemoteDesktop page above).
- design/22 §22.8 (window identifiers, an empty parent window), the RD1 probe (1536×864 logical on kramers).

Named from knowledge of the specifications, not fetched in this session (to be read again when the code is written):
- XTEST extension: https://www.x.org/releases/X11R7.7/doc/xextproto/xtest.html (`FakeInput`: event types 2 to 6, absolute
  motion with `rootX`, `rootY`); x11rb's `protocol::xtest` and `protocol::xkb`: https://docs.rs/x11rb/latest/x11rb/protocol/xtest/index.html,
  https://docs.rs/x11rb/latest/x11rb/protocol/xkb/index.html.
- X11 core protocol (`GetKeyboardMapping`, `ChangeKeyboardMapping`, `MappingNotify`, keysym encoding of Unicode as
  `0x01000000 + code point`): https://www.x.org/releases/X11R7.7/doc/xproto/x11protocol.html.
- XKB protocol (groups, levels, `GetMap`, `GetState`): https://www.x.org/releases/current/doc/kbproto/xkbproto.html.
- libei and the EI protocol (not used by this design; the alternative in §29.8 (6)): https://gitlab.freedesktop.org/libinput/libei.
- Linux evdev button and key codes (`linux/input-event-codes.h`): https://github.com/torvalds/linux/blob/master/include/uapi/linux/input-event-codes.h.
- Why `xdotool` binds a spare keycode for characters outside the layout (the method of §29.4.1 (c), implemented from
  the protocol, no code taken): https://github.com/jordansissel/xdotool.
