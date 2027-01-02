# 32. Messages to tabs of other agent programs (stage AM)

**Status: decided 2027-01-02 (§32.10). AM1, the clearer header, AM2 and, on Linux and macOS, the checked sender
(§32.11) are built; AM3 is not planned.** The
person's decision (item 250): the design comes first, and refusing at once where a message cannot arrive is its first
stage. §32.2 to §32.5 describe `main` `69948aed`, before AM1. The sentences for DESIGN §2 in §32.8 are in `design/01`.

Everything here was read from this repository. No agent program was run, and no file of one was opened. Facts about the
programs come from [upstream/agent-programs-2026-12.md](../upstream/agent-programs-2026-12.md), its marks (confirmed,
inferred) kept.

## 32.1 The problem and the answer in short

`haetty send` and `haetty ask` reach Claude Code tabs. A message to a tab that runs agy, OpenCode, Codex, Cursor Agent or
Grok CLI is accepted and stays queued for good: `msg::deliverable` asks `orch::ready`, which needs a `ClaudeInfo`, and such a tab
has none (`Hold::Unknown`). The sender learns only "still waits".

Two rules hold for Claude Code tabs and must hold for every program:

- **R1.** A message never answers a permission question.
- **R2.** A message never submits text the person has typed.

The recommendation:

1. **AM1:** refuse at once where nothing can deliver, and say why. No protocol change.
2. **AM2:** a message to an agent tab waits for the person. The person takes it in that tab, haetty pastes it **without
   Enter**, and the person presses Enter. haetty never sends Enter to another program, so R1 and R2 hold by
   construction, for programs whose state is unknown too.
3. **AM3:** automatic delivery, only for a program whose state is reliably known and a tab the person switched on. Not
   recommended now; §32.5 says what would have to be true first.

**An earlier decision stands in the way.** §18.5 point 4 (the person, 2026-12-27) says haetty "never sends it input"
about these programs, and the README promises the same. AM1 keeps that decision. AM2 and AM3 need the person to change
it (choice 1).

## 32.2 What haetty knows about each program today

A state reaches the daemon as a `ProgramMark` (program, state, source, since) through `programs.rs`, only with
`programs = on`. The tables are in `haetty-cc/src/programs/`.

| | Claude Code (for comparison) | agy | OpenCode | Codex | Cursor Agent, Grok CLI |
|---|---|---|---|---|---|
| Source | injected hooks | OSC 7501 (agy 1.6.7, seen on macOS) or the person's hook lines | OSC 7501 (documented, not seen with a real one); event stream, which stops at a 401 | the person's hook lines, each trusted by the person in Codex | none: known only by the file name of the tab's own program, for its colour |
| Turn ended | yes | OSC idle; hook `Stop` with `fullyIdle` | OSC idle; events `succeeded`, `failed`, `interrupted` | `Stop`, final for its `turn_id`; `Interrupt` | no |
| Permission question open | yes, and held until the turn ends | **OSC only**: no hook exists for it | OSC `blocked`; events `permission.asked`, `form.created` | `PermissionRequest`, if that hook is installed and trusted, which haetty cannot see | no |
| Start-up dialogs (folder trust, login, update) | no event; "no turn finished yet" covers them | not known; agy also reports about 2 s of "working" at its start | not known | not known | no |
| Text typed and not sent | the daemon notes the person's input (`typed`) | not noted | not noted | not noted | not noted |
| Runs without permission questions | `permission_mode` in hooks, or the start arguments | start arguments, or a mode key if a hook carries one; a later change may not show | no | `permission_mode` of each hook | no |

What follows from the table:

- **No program reports typed text.** The daemon sees the person's input itself, but notes it only in tabs that have a
  Claude state (`roles.rs`, `input`). Text that a program restores into its own input line is known to nobody.
- **One merged mark is not enough for agy.** The last report wins, so a hook's "working" can replace the line's
  question. A decision about delivery would have to read the OSC source alone.
- **Codex's hooks run with `async`,** so a report can arrive late, and a missing `PermissionRequest` hook looks the same
  as no question.
- **Grok CLI runs on Node** (reported from the person's tabs, 2027-01-02), so in a shell tab the name of its process may
  not say `grok`. How its state could be read is being looked into separately; this draft counts it as unknown.
- `haetty status --json` does not print the program's state. `haetty fleet --json` does.

## 32.3 What the delivery itself needs

Delivery is one paste. The paste is a single piece of text only while the program has bracketed paste switched on
(mode 2004); otherwise the encoder turns each line end into Enter (`encode::paste`). Every message has at least two
lines, its header and its text. So a message goes only to a terminal with that mode on, and is refused otherwise. The
engine thread must check it at the moment it encodes, not the window or the daemon from an older snapshot. The same
check belongs in the Claude Code path.

Whether each program treats a paste as plain input, and what it does with an Enter that follows at once, is not known
and is for the person's checks (§32.9).

## 32.4 How R1 and R2 can be kept: the options

| Option | R1: answers no question | R2: submits no typed text | For which programs | Cost |
|---|---|---|---|---|
| (a) Refuse at once | holds: nothing is sent | holds | all | small; agents cannot be reached |
| (b) The person accepts, haetty pastes and presses Enter | rests on the person looking at the screen in that second; a question may open between the look and the Enter | the person's half line would be sent along | all | medium |
| (c) Paste without Enter, automatically | no Enter, but a dialog may still act on pasted text, and no one is looking | nothing is sent, but the text lands in the middle of what the person is typing | all | medium |
| **(d) The person accepts, haetty pastes, the person presses Enter** | holds: haetty sends no Enter; the paste goes in while the person looks at that tab, and is refused while the mark says "asks" | holds: only the person submits | all with bracketed paste | medium |
| (e) Automatic paste and Enter | only as good as the reported state | needs `typed` for agent tabs | none today; perhaps OpenCode, later others | large |

Recommended: **(a) as AM1, then (d) as AM2.** (d) is (b) and (c) together without the weak point of either. It needs
neither a reported state nor trust in one, and it puts the message under the person's eyes before an agent acts on it
(§32.6). Its price is that no agent tab works a queue while the person is away. That is the price of §32.5 not being
met, not an oversight.

A remaining risk of (d): a question that opens in the instant of the paste receives pasted text, never an Enter from
haetty. What each program's dialogs do with pasted text is a check for the person.

## 32.5 Automatic delivery: what would have to be true (AM3)

All of these, per tab:

1. The state comes from a source that reports questions in the same stream as the rest: OSC 7501 for OpenCode and agy.
   Hook marks do not count for agy. Codex does not qualify while haetty cannot see whether `PermissionRequest` reports.
2. The state is idle or done. "Error" holds the message: an error can leave a login or a dialog open.
3. At least one turn has ended since the program started, and that turn followed input to the tab. agy's "working" at
   its start is not a turn.
4. Once a question was reported, messages stay held until a later turn has ended, as with `asking` for Claude Code.
5. No input of the person since the last turn began (`typed`, extended to agent tabs).
6. The previous message has started a turn (`delivering`).
7. The terminal has bracketed paste on, and the program still runs in the tab.
8. The program is known to ask for permission. A mode that is unknown counts as "does not ask".
9. The person switched it on for this tab and this run of the program.

Conditions 1, 3 and 8 cannot be shown today for any of them: OpenCode's report has not been seen with a real
OpenCode and its mode is unknown, and agy's mode may change without a report. There is also agy's terms
([upstream/agy-terms-2026-12.md](../upstream/agy-terms-2026-12.md)): they allow the unmodified CLI in headless mode as a
tool of another harness, forbid turning the harness into a backend for an outside agent loop, and do not mention another
agent's text typed into the interactive CLI. That record justified haetty's way with "sends no input to agy". AM2, where
the person submits each message, is the smaller step; the reading is the person's.

## 32.6 Who is speaking: the header is information, not protection

Seen on 2027-01-02 between two Claude Code tabs of 0.14.0: the message arrives in the place where the person's words
arrive, and only its first line, `[haetty: message 2 from …; answer with: haetty send … "..."]`, tells them apart. The
receiving session cannot check the sender. The daemon checks that the named sender session exists; the name is the
sending command's statement, not a proof.

**Is the header enough? No.** An agent program will usually treat the text as its user's instruction. A header can lower
that chance but cannot enforce anything. What stands between a message and its effect is, in this order:

1. the person who reads it and presses Enter (AM2);
2. the program's own permission questions, if it asks them.

In a tab that runs without permission questions only the first exists. So such a tab, and every tab whose mode is
unknown, never gets an automatic delivery, whatever AM3 becomes.

**Proposed improvements:**

- **The header says what it is:** `[haetty: message 7 from t3, another session, not typed by the person; answer with:
  haetty send s1 "..."]`. A message sent by the person from the palette or a shell keeps `from the person`.
- **The text cannot pass for a header:** a line of the message that begins like haetty's own header is marked as quoted
  before it is delivered, and a closing line `[haetty: end of message 7]` shows where the message ends.
- **The receiver can look it up:** `haetty send --show ID` prints id, sender, size, time and state from the daemon's
  record. It confirms that haetty carried the message. It does not make the sender's name a proof.
- **Later, a checked sender:** the daemon could derive the sending session from the process that connected, and show a
  name that does not match as `unconfirmed`. This is a separate piece of work for Linux, macOS and Windows and no part
  of AM1 to AM3.

These serve Claude Code tabs as well (choice 7). The header of messages from other machines is quoted in DESIGN §2 and
stays as it is unless the person approves that change too.

**What the person at the receiving tab sees (AM2):** the dim `✉` on the tab, one sidebar line `messages 1 waiting ·
from t3`, and on taking it a frame with the sender, the size, the program's mode when known (`asks for permission`,
`runs without permission questions`, `mode not known`) and the first lines of the text, before anything reaches the
program. After the paste the whole text stands in the program's input line, where the person can edit or delete it.

## 32.7 The rules carried over

**Which tabs receive.**

| Tab | Today | AM1 | AM2 | AM3, if ever |
|---|---|---|---|---|
| Claude Code | delivered after its turn | same | same | same |
| agy, OpenCode, Codex | queued for good | refused, with the reason | waits for the person | automatic only where switched on |
| Cursor Agent, Grok CLI, or an agent haetty does not recognise | queued for good | refused | refused (choice 5) | never |
| Plain shell, other programs | queued for good | refused | refused | never |
| A tab waiting in `haetty ask` | the message is its answer | same, in any tab | same | same |

- **"Stop messages to this tab"** keeps its meaning in every tab: the queue is emptied, and further messages are refused
  at the sender. An agent tab starts with receiving on in AM2, because receiving there only means a `✉`. Automatic
  delivery in AM3 starts off and ends with the program.
- **`messages-bypass`** exists because "nothing then stands between the pasted text and its action". In AM2 the person
  stands there, so a message from another machine needs only `ssh-host.NAME.messages`; the frame names the machine and
  the mode. In AM3 a message from another machine is never delivered automatically to an agent tab, with or without
  `messages-bypass`.
- The limits stay: 32 KiB, 16 KiB from another machine, 30 an hour, three machines deep.

**Answering.** `haetty send` and `haetty ask` need `haetty` on the agent's `PATH` and `HAETTY_SESSION_ID`:

- A tab started by haetty gets `HAETTY_SESSION_ID` and `HAETTY_INSTANCE` always, and, with `claude-integration` on, the
  folder that holds `claude` and `haetty` first on its `PATH`. This is so for a shell tab and for a tab whose program is
  the agent itself.
- It is missing with `claude-integration = false` and in a plain tab, and on another machine reached by ssh without the
  daemon.
- Not known: whether each program passes its environment to the commands it runs (seen for agy's hooks on Windows, not
  for its shell tool), whether a login shell it starts rewrites `PATH`, and whether its sandbox lets a command reach
  haetty's socket. The header should offer the answer command only where the tab was given `haetty`; otherwise it says
  `no way to answer from this tab`.
- The program asks its own permission question for `haetty send`, as for any command. haetty suggests no rule that
  would allow it beforehand.

**`ask`.** An agent can already ask: the answer is the command's output, and nothing is pasted. An `ask` **to** an agent
tab ends with exit 1 and the reason in AM1. In AM2 it waits for a person, so it says so when it starts, and the usual
110 s will often pass (exit 124); the question then is withdrawn as today.

## 32.8 What is touched, and what needs approval

| Stage | Files | Protocol | Protected areas |
|---|---|---|---|
| AM1 | `haetty-daemon/src/lib.rs` (`send_message`, `receive_remote`), `haetty-cc/src/msg.rs` (the reasons), `haetty-gui/src/msgcli.rs`, `help.rs`, README | none: a refusal already travels as `MessageResult` with an error text | none |
| AM2 | the same, `haetty-daemon/src/programs.rs`, `haetty-core` (the checked paste), `haetty-proto/src/wire.rs`, the palette, the sidebar | **raised**: a message to take one, the message marks for tabs without a Claude state, the reason a message waits | **approval needed:** `haetty-daemon/src/roles.rs` (the new message is dispatched there, role Control only, never from a remote or observing client); DESIGN §2; two new reference frames |
| AM3 | the same, `haetty-daemon/src/opencode.rs` | raised if not already | **approval needed:** `roles.rs` (`typed` in agent tabs); DESIGN §2 for the switch |
| Header (§32.6) | `haetty-cc/src/msg.rs`, `msgcli.rs` | none, `--show` included | the header of other machines' messages is in DESIGN §2: **approval needed** only if it changes |

`report.rs`, `state.rs`, `settings.rs` and `proxy.rs` are not touched: nothing is injected into a program's
configuration, and the path of Claude Code's permission questions stays as it is. §18.7 (haetty writing hook lines)
stays not approved, and nothing here needs it.

By SELF-HOSTING "How often, and which number", AM1 and the header can go into a `0.14.x`. AM2 raises the protocol and
so belongs in the next `0.n.0`.

**Proposed for DESIGN §2 (a draft; the protected file is not changed):**

> Messages to other agent programs (stage AM2): a tab that runs agy, OpenCode or Codex and has messages waiting gets the
> same dim `✉`, and its sidebar the same `messages` line, `N waiting · from t3`. Nothing is delivered by itself. The
> command palette gets one entry in such a tab, `Take the waiting message`; it opens the palette frame with the sender,
> the size, the program's permission mode when known and the first lines of the text. Enter pastes the message into the
> program's input line and sends no Enter; Esc leaves it waiting. While the program asks a question the entry says so and
> pastes nothing. No colour, glyph, sound or layout is added. Reference frames `agent-message-waiting` and
> `palette-take-message`.

## 32.9 The stages

Each can be merged on its own. Tests use fake programs only: a small script under the program's name that prints
OSC 7501, switches mode 2004 on or off and records the bytes it receives. `haetty-daemon/tests/programs.rs` and
`haetty-gui/tests/messages.rs` already have most of this. No test starts a real agent program.

**AM1. Refuse at once.**

- A new message to a session without Claude Code is refused before it is stored: `session s4 runs agy; haetty delivers
  messages to Claude Code tabs only`, or `no Claude Code runs in session s4`. Exit 1, nothing queued, one
  `message_refused` event with ids and sizes only. Another machine's message gets the same answer through its relay.
- Not refused: a message that answers an open `haetty ask` of that tab, a Claude Code tab before its first turn, and a
  held worker that has not been started.
- Messages already queued when Claude Code ends in a shell tab stay queued, as today, and the list says why.
- `haetty send --list` names the reason per message, and `--json` gets a `reason` field: no Claude Code there, asks or
  has asked, in a turn, no turn finished yet, or "waits for the last message's turn or for text typed there". The
  command reads this from what the daemon already answers (`ListSessions`, `GetClaude`). The last two cases cannot be
  told apart without a protocol change.
- Tests: each refusal and each exception above; a refused message leaves no entry and no `✉`; an `ask` to such a tab ends
  at once; the existing Claude Code tests unchanged.
- The person checks: a send to an agy tab says why at once.

**AM2. The person takes the message.**

- Needs choices 1, 3 and 5 and the approvals in §32.8.
- Tests: no byte reaches the fake before the person's act; the paste arrives whole, in one bracketed piece, and no
  Enter follows; nothing is pasted while the fake reports a question, without mode 2004, or after the program ended; a
  second act cannot paste the same message twice; observing, view and remote clients are refused; text already in the
  input line is still there and not submitted. The two reference frames.
- The person checks, with each real program they use: the paste appears as one text in the input line; Enter sends it
  once; what an open dialog does with pasted text; the answer command works from the agent.

**AM3. Automatic delivery.** Not planned until choice 4 is taken again. Tests would cover each condition of §32.5 on its
own, with reports that arrive late, twice or not at all, and a question raised just before the delivery. The person
would check the OSC states of a real OpenCode over several turns first.

**The header** (§32.6) can go with AM1 or on its own. Tests: the exact text for each kind of sender, lines of a message
that look like a header, and the size limits with the added lines.

## 32.10 The person's choices

**Answered 2027-01-02**, in the coordinating session's window and relayed with the questions. Item 253, on choices 1 to
7: "설계 권고대로 진행바람" (go on as the design recommends). On choice 8, asked as "is it all right, under agy's terms,
that you submit with Enter a text another session sent?": "253 괜찮다고 봄" (seen as all right).

| Choice | Answer |
|---|---|
| 1 | yes, only in the form of AM2: the person takes the message and presses Enter |
| 2 | AM1 goes into the next `0.14.x` |
| 3 | paste only |
| 4 | no automatic delivery now, for no program |
| 5 | Cursor Agent and Grok CLI are refused; Grok moves up once its state is readable |
| 6 | agent tabs receive by default in AM2 |
| 7 | the clearer header for messages on this machine; other machines' header stays |
| 8 | yes: agy is part of AM2 too. Until AM2 is there, AM1's refusal applies to agy as to the others |

AM2's protected-area changes (§32.8) are asked for one by one when they come.

**As built, beyond the text above:**

- An `ask` whose receiver comes from `HAETTY_COORDINATOR` goes to the person when that tab runs no Claude Code; only a
  tab named with `--to` ends it with exit 1.
- A session that has ended refuses too. A `claude` started without haetty's settings is named as that.
- The refusal reads `no Claude Code runs in session s4 now`: in a shell tab Claude Code counts as gone between its
  `SessionEnd` and its next report (`/clear` among them), and a message in that moment is refused.
- A tab's message to itself (`haetty handoff`) is neither another session's nor the person's: its header says
  `from this tab itself, sent by a command run in it`.
- No header says `from the person`, against §32.6: a command run without `HAETTY_SESSION_ID` looks the same to the
  daemon as one typed by the person, so the header would vouch for what it was made to unmask. Such a message is
  `from a command outside haetty's tabs, sender not verified`, and the sidebar's line says `from outside the tabs`.
  Saying `sent from haetty's window` needs a checked mark of the window's connection in `Hello` or `SendMessage` (the
  protocol, and `roles.rs`, a protected file). Nothing the window sends is pasted through this queue today: it only
  answers open asks.

**AM2's approvals** (2027-01-03, in the coordinating session's window, all answered "전부 권고대로", as recommended):
item 256, one arm in `roles.rs`; 257, the paragraph in DESIGN §2; 258, AM2's and the sender check's fields together in
protocol 42; 259, the sender check is a stage of its own right after AM2; 260, in it a message that names another tab is
refused and one from a command of no tab is taken as not verified. The questions are quoted in the commits they allow.

**AM2 as built, beyond the text above:**

- The engine looks at mode 2004 when it encodes the paste (`SessionHandle::paste_whole`) and answers whether it pasted.
  The daemon marks the message delivered only then, so a refused paste leaves it waiting.
- agy's question counts from the OSC line alone, as §32.2 asks: a later hook's "working" does not close it. For the
  other two the mark's `asks` counts.
- "The program ended" is asked of the process list at the moment of taking, not of the mark, which can be some seconds
  old. An OpenCode known only by its line has no reliable process name here (ssh, a wrapper); for it a shell with no
  child counts as ended.
- The sender's `depth` goes with a taken message: what the agent sends next counts from it.
- `messages-bypass` is not asked for while an agent program runs in the tab (§32.7). If Claude Code starts there later,
  the rule applies again before a waiting message is delivered to it.
- The header says `no way to answer from this tab` when the tab was started without haetty on its `PATH`.
- The window takes only its own machine's messages. A tab of another machine shows the mark and the line, and the
  entry says where to take it.
- Claude Code that starts in a tab with waiting messages gets them as in any Claude Code tab.
- `WireMessage.sender_check` is filled by the next stage (§32.11), on Windows not yet. `VERSION` stays 41 on this branch: the change to
  42 is on the branch of the Grok stage, and the two are released together.

**Seen once and not explained:** `orch_queue`'s `the_runner_refuses_and_starts_nothing_while_orch_is_off` failed in one
whole run on macOS with "no daemon is running" (AM1, 2027-01-02). It passed 5 of 5 alone and in the whole runs after it.
The daemon's idle exit during a slow first start is a guess, not a finding.

The choices as they were put:

1. **May haetty put text into another agent program's tab at all?** This changes §18.5 point 4. Recommended: yes, only
   in the form of AM2, where the person takes the message and presses Enter. With "no", only AM1 and the header are
   built.
2. **AM1 now, in the next `0.14.x`?** Recommended: yes. It changes no protocol and needs no approval of a protected
   area.
3. **On taking a message: paste only, or paste and Enter?** Recommended: paste only.
4. **Automatic delivery (AM3)?** Recommended: not now, for no program. To be looked at again for OpenCode once its
   reports have been seen.
5. **Cursor Agent and Grok CLI, for which haetty knows no state?** Recommended: refused in AM1 and AM2. Taking a message by hand would
   work without a state, but the daemon must first recognise the program, which is a small stage of its own. Grok moves up if its
   state turns out to be readable.
6. **Do agent tabs receive by default in AM2?** Recommended: yes, since a message there only shows a `✉` until the person
   acts. From another machine: only under the existing `ssh-host.NAME.messages`, and `messages-bypass` is not asked for.
7. **The clearer header, for Claude Code tabs too?** Recommended: yes for messages on this machine. The header of other
   machines' messages changes only with a DESIGN §2 approval.
8. **Is another session's text in agy within its terms as you read them,** when you submit each message yourself?
   Recommended: take AM2 for agy only if your answer is yes; OpenCode and Codex do not depend on it, but their terms were
   not read either.

## 32.11 The checked sender (items 259 and 260)

**How.** When a client connects, the daemon asks the socket for the process at its other end (`SO_PEERCRED` on Linux,
`LOCAL_PEERPID` on macOS) and walks up its parents. The nearest running tab program in that line is the client's tab. This
is done once, as the client connects, and holds for the connection.

| The connection | It names | Result |
|---|---|---|
| comes from tab A | A | sent, `Verified`; the header is the one of §32.6 |
| comes from tab A | another tab | refused, nothing is stored or sent; also for a message to another machine |
| comes from tab A | no tab | sent, `NotVerified` |
| comes from no tab, or cannot be told | any or none | sent, `NotVerified`; a named sender gets `from t3, sender not verified, not typed by the person; …` |
| Windows, until its part is built | any | as before, no check (`sender_check` empty) |

`haetty send --show` says `checked: the command ran in that session`, or `not verified`. The name (`t3`) is the sending
command's own word in every case; only the session is checked. A message from another machine is not checked here.

**Taking a message.** `TakeMessage` is accepted only from a connection that comes from no tab and whose process runs this
haetty's own program file: the daemon's file, or the same file of another installed version, since the window is newer than
the daemon right after an update. Only the window sends `TakeMessage`; no command does. So another program that speaks the
protocol itself is refused, in a tab, after it left its tab, and outside the tabs. `message_delivered` says
`by=outside_tabs` (`by=unchecked` on Windows), not `by=person`: the daemon sees the program, not who pressed the key.

**What the person sees before taking** (item 261, 2027-01-03, "승인"): the palette's frame has `not verified` after the
sender, `from t3, not verified · 512 B · mode plan`, unless the sender was checked; then nothing is added. A message from
another machine gets it too, since its name is that machine's word, and so does every message on Windows until its check
is built.

**What it does not do.**

- It is no barrier against a program that wants to get round it. A process that leaves its tab's process tree belongs to no
  tab: what it sends is `NotVerified` and it takes nothing, unless it is haetty itself. A program of the same user that
  gets into haetty's own process or changes its installed files is not stopped. It catches a wrong name, not an attack.
- A command in `tmux` inside a tab belongs to no tab, since tmux's server is not the tab's child: `NotVerified`.
- A window started by typing `haetty` in a tab of the same daemon counts as coming from that tab: it cannot take messages
  and says why. Its other functions are as before.
- The sidebar's line does not show the check.
- A window whose version folder was deleted while it runs cannot take messages: its file can no longer be told to be
  haetty's. It is refused, not let through. An update's cleanup leaves folders in use, so this needs a deletion by hand.

**Not tested:** `TakeMessage` from a process whose program file was replaced or deleted while it runs, and from a real
window right after a real update. The path rules have unit tests (`peer.rs`, `product::live_path`).

**Left:** Windows (`GetNamedPipeClientProcessId`): `Local::peer_pid` in `transport.rs`, `sys::parent` in `procs.rs` and
`sys::exe` beside it, and `peer::CHECKED` are the places. A Windows process keeps the id of a parent that has ended, and
the id can be taken again, so the start times must be compared there.
