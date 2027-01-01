# 22. Passwords for sudo and ssh used indirectly (KC1 and KC2 built)

**Stages KC1 (the store) and KC2 (`haetty sudo`, which asks and does not run yet) are built, on Windows, and on `main`
since 2027-01-01 ([record](../history/2027-01-01-batch16.md)); KC3 and later are a design, not built.** The person answered the draft's questions on 2026-12-26 (§22.11), and the follow-up points D1–D7
the same evening (§22.12). The design follows those answers. The stages are in §22.14, not in STAGES. NORTH-STAR "No credentials handled", CLAUDE.md, STAGES
"Never changed", DESIGN §2 and `roles.rs` are not changed by this document. §22.9 lists the changes they needed,
as proposals for the person to approve; those of KC1 and KC2 were made in commits with the person's approval.

Written on the Windows PC, branch `windows/2026-12-24-keychain`; first drafted 2026-12-24 for waiting item 23, rewritten
2026-12-26 after the answers. The facts about the code come from the documents named in each place. No keychain, ssh
configuration or key was opened, and nothing was installed. The operating-system facts in §22.6 come from the official
documents cited there, were read on 2026-12-26 and were not tried on any machine.

Three kinds of text are kept apart:

- **The person's answer**: decided, quoted in §22.11.
- **Approved as relayed**: the person approved Q4, Q5 and Q7 with "4,5, 7 승인", relayed without the message it
  answered. The relaying session states that the reply answered its own posts of Q4, Q5 and Q7 in the wording given
  here (§22.12, D1); the person's reply itself did not reach this document with them.
- **Proposal**: suggested by the relaying session or by this document, not approved.

## 22.1 What exists

| Part | Today | Where |
|---|---|---|
| The rule | "No credentials handled: no Claude tokens, no SSH keys, passwords or passphrases." Also CLAUDE.md "Credentials", STAGES "Never changed", RULES row 10 | NORTH-STAR "Conditions that stay"; the full list in `history/2026-12-21-architecture-proposal-review.md` "Every standing text it would change" |
| An ssh question | ssh gets a terminal of its own and no display; the remote tab's hint line shows `HOST: <ssh's question>`; what the person types goes to ssh only, never shown or kept | design/01 §2 (protected); `docs/code/haetty-gui.md` (`bridges.rs`) |
| `SSH_ASKPASS` | not used by haetty; tests unset it with `SSH_ASKPASS_REQUIRE` and `DISPLAY` | the review, "How a passphrase or password question reaches the person today" |
| sudo | nothing special: in a local tab sudo reads the tab's terminal like any program | — |
| Origin | every input message carries `Human` (from an OS input event) or `Program`; while a Claude Code permission question is open, `Program` input is refused (the input hold) | design/02 §3.7; `docs/code/haetty-daemon.md` (`roles.rs`, protected) |
| Roles | Control, Observe, Report, Task; Observe never types, Task only `CreateHeld` and `Sync`, both refused through a bridge or the tailnet. Stage KC2 adds `SudoRequest` for Control and Task and `SudoAnswer` for Control (§22.9) | `docs/code/haetty-daemon.md` (`roles.rs`) |
| Not a boundary | "Any process of that user can open the socket … and claim any role and any origin; … against the user's own processes there is none." | design/02 §3.7 |
| Not logged | typed or shown text, prompts, file contents, selected text, task command lines; user text travels as `Secret`, whose `Debug` shows only its size | CLAUDE.md; `docs/code/haetty-proto.md` |
| Login once | decision 16 (ii): haetty's own `ControlMaster` per host, started by the person in a tab, `-O check` and `BatchMode` before each read; decided 2026-12-05, not built | design/14, decision 16; §14.13.3 |

The row "Not a boundary" still decides the shape of the design. Claude Code's commands run as the same user as haetty.
What haetty can read, a command Claude runs can read too: the socket, a file, an environment variable, and on Windows
another process's memory. A stored password is therefore safe from Claude only if one of two things holds. Either the
store gives the value out only after the person's gesture, made in the operating system or on a device (Windows Hello,
Touch ID, a security key's touch). Or the value is handed only to processes that Claude's commands cannot reach.

## 22.2 What the answers ask for

- Claude never sees the value. Claude can still get a sudo command run, indirectly: it asks, the person confirms, and
  haetty runs the command (answer 1; §22.4).
- haetty stores the passwords and fills them, for convenience (answer 2). It does so with few steps: "현재 제안은 너무
  거쳐가는 단계가 많아서 불호".
- The store opens only with the person's gesture (answer 3). On Windows it opens with the person's YubiKey from the
  start; Windows Hello is used as well only if the check KC0 shows that it keeps other programs of the login out
  (D2, "유비키 하나는 있어", "네, 유비키로 진행"; §22.6).
- Both a confirming key `y` and Windows Hello are supported, chosen per operating system. Windows comes first, but
  Linux or a Mac may become the main machine later (answer 8).
- Approved as relayed:
  - sudo on kramers and pauli is filled too, with the value stored only on the Windows PC (Q4);
  - a confirmation window for using an ssh key, shown only when storing is off (Q5);
  - a fill goes only into sudo and ssh logins that haetty itself started (Q7).
- ssh key passphrases are stored too, and storing is the default. With it off, the agent keeps them (answer 6).
- Windows' own sudo keeps its UAC prompt; nothing is filled there (answer 9).

Answer 9 and Q4 together move the main case. The Windows PC has no password sudo of its own, so the sudo that matters
now is on another machine. The first draft left that case out (its §22.4 point 6); this design is built around it.

## 22.3 Threat model

| Who | What it can do | What stops it |
|---|---|---|
| Claude Code in a tab, a worker, a tool it runs (same user, the Windows PC) | run any command; open haetty's socket with any role and origin; read the user's files and environment; call the store's own interface | the store gives out the value only after the person's touch and PIN on the YubiKey, in Windows' own window (§22.6, R6); Hello only after KC0 (R1) |
| Such a program, asking haetty | send a sudo request (§22.4) | the person sees the whole command and confirms; haetty runs exactly that command; the value never returns to the asker |
| Such a program, moving where ssh goes (the Windows PC) | write `~/.ssh/config` (`HostName`, `ProxyCommand`, `UserKnownHostsFile`, `StrictHostKeyChecking no`), add a line to `known_hosts`, put an `ssh` earlier on `PATH`, set the environment haetty starts with, leave a control socket | a run starts the system's ssh by its own path, reads no configuration file, trusts only the host key sealed in the item, and takes the name, the port and the user from the item's label (§22.4 "The connection of a run", §22.6); on Windows only |
| Claude Code on kramers or pauli, in the account the item names | everything that account can do there: write its shell's start files, `~/.ssh/rc` and `authorized_keys`, which run before sudo and can print the mark and read the value; read the account's processes where `ptrace_scope` allows | nothing in haetty stops it. No item is stored for an account in which a program the person does not trust works; on such a host a separate account is used for sudo (R3, R8; the person, 2026-12-27) |
| A remote party (bridge, tailnet, MCP, `haetty send`) | send messages through the roles it is given | a request only asks; it is shown, never filled without the person (§22.4) |
| A wrong guess about the prompt | a password typed into an OTP, a host-key or a passphrase question | haetty fills only processes it started, at the prompt it set itself (sudo) or on an allow-listed line of its own ssh (§22.7) |
| A program that makes a security-key or Hello window appear | have the person approve a gesture meant for something else | haetty's own line shows what is being confirmed, just before the window; a window without that line is not haetty's (R1, R6) |
| A program that asks, withdraws and asks again | show a harmless command, end its request when the person reaches for the key (a requester that goes away ends its request), and at once put another command on the line, so that a hand already moving confirms a command nobody read | the first key window is taken back and its late answer counts for nothing; after any end without a touch that counted, the next request in that window within 10 minutes, whichever tab asks, is drawn at once, says `a new command · the key is asked in N s`, and its key window opens only after the line was seen for 5 s, doubled with each such end up to 60 s (§22.4 point 3, R10) |
| Another user of the machine | open the socket | the socket's permissions (unchanged) |
| The person's own mistake | confirm a command that was not read | the full command on the line; no key of the keyboard confirms, and Windows' security-key window opens only after the line was seen for half a second in the focused window (§22.4 point 3, §22.8) |

Out of scope, as before: a compromised operating system, a keylogger, and a same-user program reading the window
process's memory while it holds a value. The first draft kept that time to one write. A run as §22.4 has it holds
the value longer: from the key's answer, through the login (at most 60 s, `sudo_time::LOGIN`), until sudo's prompt
(at most 30 s more, `sudo_time::ASK`), so for at most 90 s (R5 says what ends it).

## 22.4 sudo: Claude asks, the person confirms, haetty runs

The way answer 1 ("Claude can run sudo indirectly") and Q7 ("only sudo that haetty started") hold together. The
mechanism is this document's design. The one-gesture-per-command flow inside it began as the relaying session's
proposal and is decided for Windows (the person, 2026-12-27: the line, the touch, the run's connection); Linux and a
Mac are open.

1. **The request.** A program, Claude included, runs `haetty sudo [--host HOST] -- COMMAND WORDS…` in a tab or on a
   host reached by a bridge. The command sends one `SudoRequest { session, host, words, cwd }` to the daemon (protocol
   38), which passes it to every window that shows that tab. The request carries no password and gets none back. Its
   answer is the command's output and exit code, or one of the other outcome words of point 8 (`refused` and
   `failed` with a reason). "The tab that asked" is a claim of the requester: any program of the login
   can name any tab. The line still holds, because it shows the host, the user and every word, and the person
   confirms that and nothing else.
2. **The line** (decided 2026-12-27, DESIGN §2). The window shows, in the hint place of the tab that asked:
   `sudo on HOST as USER: COMMAND WORDS · touch the key to run · Esc: refuse`, with ` in FOLDER` after the user when
   the request comes from a remote tab without `--host` (the command then runs in that folder). The words are shown
   exactly as they will run, quoted where needed, never cut short. A long command opens a two-line form; it is never
   shortened to an ellipsis, and a command that does not fit the two-line form is refused (the refusal table
   below). A word with a control character, a line break or a character that does not show (bidi marks, zero-width
   and other invisible characters, white space other than a space) refuses the request before any line.
   The user is the one of the stored item `sudo USER@HOST`, and the line's host word is the item's: the name ssh
   connects to, with `:PORT` when the port is not 22, as in `sudo on testhost:2222 as tester: …` (the person,
   2026-12-27). A requester is not told which items or host keys exist: see "What a refusal says, and to whom"
   below. It can still tell that an item fits, because then the request waits on the line instead of being refused
   at once.
   Nothing the tab's program or a remote host controls hides the line. Its colours are the window's theme's, not the
   tab's, which a program can set (OSC 10, 11). While the cursor stands on one of its rows neither the cursor nor a
   syllable the IME is composing there is drawn. A remote desktop's picture beside or below the tab ends above it.
   In a window too small for one whole row no line counts as shown. A remote desktop's tab never shows a line,
   whatever session a request names (R11).
3. **The gesture** (decided 2026-12-27). The person confirms with the YubiKey in Windows' own window. There is no `y`
   and no other key: Windows' window opens after the line has been seen for half a second in the focused window, and
   it is taken back when the line is no longer drawn. Esc refuses. After a request ended without a touch that
   counted (its requester went away, 2 minutes passed, Esc, Windows' window ended without an answer, or the
   request was dropped because its line did not fit the window), the next request in that window within 10
   minutes, whichever tab asks, waits longer (decided 2026-12-29, items 86, 95 and 102; R10): its line is drawn at once and says `a new command · the key is asked in N s`, and Windows' window
   opens only after that line was seen for 5 s without a break, then 10, 20, 40 and at most 60 s. Only a touch
   that counts, or 10 minutes without such an end, brings the half second back.
4. **The run** (decided 2026-12-27; written for tests only, see "The state of the run" below). After the key's answer
   the window asks the daemon for the run and starts only when the daemon grants it to this one window. It then starts
   the system's ssh as "The connection of a run" below says, with `LINE` as the remote command. `LINE` is all the
   remote login shell reads: `exec /bin/sh -c 'SCRIPT' haetty-sudo FOLDER WORD1 WORD2 …`. `SCRIPT` is one fixed text
   without a quote, a backslash or a line break; `FOLDER` (empty for none) and each word are quoted for the login
   shell with every backslash and quote written outside the single quotes, so that a POSIX shell and fish read the
   same words. The shell is `/bin/sh` and every `sudo` below is `/usr/bin/sudo`, by path: a false `sudo` earlier on
   the account's `PATH` is not run. That closes nothing else on the host (R8). `SCRIPT` does, in this order:
   - prints the mark `haetty-sudo-up:` to standard error;
   - `sudo -k`, which drops a cached credential;
   - `sudo -S -p haetty-sudo-ask: -v`, which only authenticates and runs nothing; when it fails: `sudo -k`, exit 251;
   - prints the mark `haetty-sudo-go:` to standard error;
   - `sudo -n -v`; when it fails the host keeps no time stamp: `sudo -k`, exit 253;
   - `cd -- FOLDER` when there is one; when it fails: `sudo -k`, exit 252;
   - `sudo -n -l -- WORDS…`; when it fails sudo does not allow the command: `sudo -k`, exit 254;
   - `sudo -n -- WORDS…` with its input from `/dev/null`, and keeps its exit code;
   - prints the mark `haetty-sudo-end:CODE` to standard error;
   - `sudo -k` with its own messages dropped, so that the end mark stays the last line, and exits with that code.
   The window writes the password and a newline only when it sees `haetty-sudo-ask:` on standard error after
   `haetty-sudo-up:` and before `haetty-sudo-go:`, once, and then closes the input and drops the value from memory.
   Before the first mark (a banner, a login script) and after the second (the command itself) the same text means
   nothing, so a command that prints it and reads its input gets nothing. A host where sudo asks for no password
   prints no prompt: nothing is written, and the value is dropped at the second mark.
   The exit codes 251 to 254 are haetty's own. 255 is ssh's own code for a failed connection. The outcomes are told
   apart by the marks seen, then by the code:
   - no first mark: the login did not happen. ssh's own words decide between the three sentences of "The connection
     of a run"; a login that ssh has not finished in 60 s has a sentence of its own there;
   - the first mark only: sudo did not answer in 30 s, counted from the first mark and so without the time to log
     in, or it refused;
   - both marks and no end mark: code 252, 253 or 254 names the folder, the time stamp or sudo's rule. Anything else
     means the command may have started and its end was not seen: `interrupted`. The second mark comes before the
     time stamp, the folder and sudo's rule are looked at, so "started" is not certain; the word says that haetty
     cannot rule it out;
   - the end mark as the last line of standard error: `ran`, with the mark's code, whatever ssh's own code was. The
     mark is taken out of the output. A command that prints the same mark as its own last line misreports only its
     own exit code.
   A run that passes 30 minutes is stopped and is `interrupted`. Output past 1 MiB a stream is cut and marked as cut.
   **The times, in one place:** the line waits 120 s (D7); the login 60 s; sudo's answer 30 s; the run 30 minutes.
   The daemon's two backstops are sums of these: 135 s for a request no window was granted (120 + 15), and 33
   minutes for a granted run (60 s + 30 s + 30 min + 90 s). The numbers are written once, in
   `haetty-proto/src/sudo_time.rs`.
5. **Once.** A second `haetty-sudo-ask:` before `haetty-sudo-go:` means the password was refused. The input is
   closed by then, so sudo reads its end and gives up, and the window says `the stored password was refused`. sudo
   also says nothing more when the user may not use sudo on that host, which reads the same. A wrong value is tried
   once and cannot lock the account.
6. **The value's path.** Window process → the system's `ssh` child, started by path with the arguments of "The
   connection of a run" → the network → the one host that holds the key sealed in the item → `sshd`'s session for
   the item's user → that account's login shell → `/bin/sh` → `/usr/bin/sudo`. No helper is set, no variable carries
   it, no file holds it, and the requesting program is not on the path. On the remote machine the account's own
   start files run before sudo does, so the value is safe there only from programs outside that account (R8).
7. **Without the person.** A request waits for 2 minutes, counted from its arrival, then is refused (D7, decided;
   the start decided 2026-12-27). A request from a window without focus waits until the window has focus; it is never
   confirmed unseen. The daemon ends a request no window ended after 135 s, and a granted run after 33 minutes
   (point 4, "The times").
8. **Several windows, and a run that is cut short** (the person, 2026-12-27). A window that cannot show a request
   (no line, another request waiting, no fitting item, too long) passes it on and the other windows keep it; when
   none is left the request is refused with the sentence the refusal rule below gives. Esc in one window ends the
   request in every window. Only the window the daemon granted the run to can report `ran`, `password_refused`,
   `interrupted` or `failed`. A command that started and whose end was not seen (the connection was cut, the window,
   the tab or the requester went away, the 30 minutes or the daemon's 33 passed) is recorded as `interrupted`, not
   `refused`: the command may have run.
   - **The outcome words are six** (the person, 2026-12-27; `interrupted` and `failed` are the person's additions,
     items A5 and 50). This is the one list; other sections point here.

     | Word | When | What the requester reads |
     |---|---|---|
     | `ran` | the command started and its end mark came | the command's output and exit code |
     | `refused` | the request was not confirmed, or was confirmed and nothing was tried | `haetty sudo: refused: REASON` |
     | `timed_out` | no touch in 2 minutes | `haetty sudo: refused: not confirmed in 2 minutes` |
     | `password_refused` | sudo asked a second time | `haetty sudo: the stored password was refused` |
     | `interrupted` | a granted run was cut short: the command may have started, and its end was not seen | `haetty sudo: interrupted: the command may have started and its end was not seen` |
     | `failed` | after the touch the host was tried and the login did not come about: the host cannot be reached, the login is refused or not finished in 60 s, or the host's key is not the stored one. No value was sent and no command started | `haetty sudo: failed: REASON` |

     The sixth word changed no number: it came while the branch's 38 was on no main build. On `main` the sudo request is protocol 41 (39 and 40 are the remote desktop's).
   - **A tab that is not in front.** The line is drawn only while the tab that asked is the one shown. Nothing marks
     the tab meanwhile (the mark on a tab is not built), so a request for a tab behind another waits unseen and ends
     as `not confirmed in 2 minutes` unless the person turns to that tab.
   - **A limit that stays.** The daemon passes a request to every Control client attached to the tab, and a program
     of the login can attach as one. Such a client can answer that it runs the request, be granted the run and
     report `ran` with output it made up. It gets no value and no touch from that. What it can falsify is the answer
     the requester reads and the `ran` in the event log (R9).

**What a refusal says, and to whom** (the person's decisions of 2026-12-27: item 39; items 48 and 57, which
narrow it; items 49, 54, 55, 56 and 58).

- **Before the touch, a cause that lies in the store gives the requester one sentence,** whatever the cause: `the
  request cannot be confirmed in this window` (the wording is the person's, item 49). The sentence is one constant
  (`haetty_proto::client::NO_SUDO_FIT`). The requester learns from it nothing about which items or host keys exist.
  The same sentence answers every cause that is neither in the store nor one of the six below: no tab or an unknown
  one, a tab no window shows, too many requests waiting, a tab whose own host name is no name haetty sudo takes, a
  folder that is no path of the host, a command too long for the window.
- **Six causes are decided before the store is read and keep their own sentence for the requester** (four by item
  48, the last two by item 57):
  1. *a malformed request,* judged from the request's own command words and host word and from nothing else. The
     daemon says `no command was given`, `the command is too long` (more than 256 words or 64 KiB) or `the host
     name is empty or too long` (more than 255 bytes); a window says `the command cannot be shown as it would run`
     or `the host of the request is not a name haetty sudo takes` (the word is not repeated: it failed the check
     that makes a word safe to show);
  2. *a window that is not on Windows:* `haetty sudo starts from a window on Windows only, for now`;
  3. *no system ssh:* `this machine has no system ssh`;
  4. *another request is already on the window's line:* `another sudo request is waiting in this window`;
  5. *a tab of this machine and no `--host`:* `sudo runs on Linux or a Mac; name a host with --host`;
  6. *the host is set as a Windows host:* `sudo runs on Linux or a Mac, and that host is set as a Windows host`. The
     requester's sentence does not repeat the host's name (the requester named it, and the daemon passes on fixed
     sentences only); the window's row names it.

  None of them reads the store, and the window checks them in this order before anything else: the line taken,
  the words, the host word, the machine, no host, the Windows host. So which of them a requester reads does not
  depend on what is stored. The window's seven sentences are constants beside the one sentence
  (`haetty_proto::client::SUDO_OWN`). The daemon passes a window's reason on only when it is one of those seven
  byte for byte, and only when every window that passed the request gave one of them; anything else a window says
  is replaced by the one sentence. The wording of all of them is approved (item 55; `this machine has no system
  ssh` since item 36-4).
- **Only the command line says more, and only before anything is sent:** the usage line for a call it cannot read,
  and `--host takes a host name …` for a host word that is no host name. Neither depends on anything but the words
  typed.
- **The person reads the cause in the window: the notice row** (item 54, a DESIGN §2 change with a commit of its
  own). For every cause that a window decides, the specific sentence is for the person: one dim row in the place of
  the confirmation line, in the tab that asked, right-aligned on the bottom row. It asks for nothing, opens no key
  window and takes no key. It stays until the next key in that tab, which goes on to the tab's program; a request
  that fits replaces it with the confirmation line, and a later refused request replaces its sentence. It is not
  drawn while a line or a line's result is shown, so a request that finds the line taken leaves no row. The
  sentences are in the table's fourth column and are approved as drafted (item 55).
  - **A row that does not fit** is never cut and its names are never shortened. A sentence that carries the host's
    name has a second form without it, and that form is drawn where the first does not fit: `sudo runs on Linux or a
    Mac, and that host is set as a Windows host`; `no sudo password is stored for that host`; `no sudo password is
    stored for USER on that host`; `more than one sudo user is stored for that host; name one with --host
    USER@HOST`; `no host key is stored for that host yet`. Where that does not fit either, nothing is drawn. A
    sentence without a name has one form.
  - **What the row is made from.** The host word is the request's `--host` or the tab's own name after the check
    that makes it a plain name, with `:PORT` when the port is not 22; the user is the one the request named. No word
    of the store is in a row: `no sudo password is stored for USER on HOST` repeats the request, not an item.
  - **What the row tells a program.** Nothing through haetty: the row is drawn into the window's own frame, which no
    message of the protocol carries, and the requester still reads the one sentence. A program that can read the
    screen of the person's desktop reads the row as it reads everything else there (out of scope, §22.3).
  - **A request the daemon refuses before it asks a window** shows nothing in any window (unchanged, the person,
    2026-12-27).
- **The person's own refusal keeps its three sentences** (item 56): `refused in the window` after Esc, `not
  confirmed in 2 minutes`, `not confirmed with the security key`. They tell a requester only what the waiting
  already told it: that a line was shown.
- **After the touch,** a failure is told to the requester in full. The window's line shows the sentence too, at
  the place of the result, for a failure of the connection, an item that lost its key meanwhile and a refused
  password; only `the host key of HOST is not the stored one` and `the stored password was refused` take the
  question colour (item 58). The three that come from trying the host are `failed`; the others stay `refused` (the
  list in point 8).
- **With the person, not decided:** the runner's other twelve failures after the touch (the pin file, the `%`
  path, ssh not started, the value not one line, the host not starting the request, sudo silent, sudo refusing
  without asking, the lost connection, the folder, the time stamp, sudo's rule, and a shipped build's `the run is
  not opened yet`). The line ends `· refused` for each and the requester reads the sentence; whether the line shows
  the sentence too comes up with the approval that opens the run.

| Who decides, when | Cause | The requester reads | The window shows the person (the notice row before the touch, the line after it) | Recorded as |
|---|---|---|---|---|
| the command line, before it sends | no `--`, no command word, an option it does not know | the usage line | nothing: no request exists | nothing |
| the command line, before it sends | a `--host` word that is no host name | `--host takes a host name …` and the usage line | nothing: no request exists | nothing |
| the daemon, at once | no first word; more than 256 words or 64 KiB; a host word that is empty or longer than 255 bytes | its own (cause 1): `no command was given`; `the command is too long`; `the host name is empty or too long` | nothing: no window was asked | `refused` |
| the daemon, at once | 16 requests already waiting | the one sentence | nothing: no window was asked | `refused` |
| the daemon, at once | no tab named (the command ran outside a haetty tab); a tab this daemon does not have; a tab no window shows | the one sentence | nothing: there is no window to show it in | `refused` |
| the daemon, before a run was granted | every window passed | the one sentence, or a sentence of the six causes when every window that passed gave one of them | what each window showed | `refused` |
| the daemon, before a run was granted | the windows went away; the tab closed | the one sentence | what each window showed | `refused` |
| a window program without a line | an older window, or another program attached as a window | the one sentence (it passes) | nothing | `refused` when no window is left |
| a window, before the store is read | another request is on this window's line | its own (cause 4): `another sudo request is waiting in this window` (it passes) | the other request's line; no row, because the row's place holds a line that asks for a touch | `refused` when no window is left |
| a window, before the store is read | a tab of this machine and no `--host` | its own (cause 5): `sudo runs on Linux or a Mac; name a host with --host` | the same sentence | `refused` |
| a window, before the store is read | a `--host` word that is no name, or a port that is no port | its own (cause 1): `the host of the request is not a name haetty sudo takes` | the same sentence | `refused` |
| a window, before the store is read | a tab whose own host name is no name haetty sudo takes, and no `--host` | the one sentence | `the host of this tab is not a name haetty sudo takes` | `refused` |
| a window, before the store is read | the host is set as a Windows host | its own (cause 6): `sudo runs on Linux or a Mac, and that host is set as a Windows host` | `sudo runs on Linux or a Mac, and HOST is set as a Windows host` | `refused` |
| a window, before the store is read | no `ssh.exe` in the system's OpenSSH folder; a window that is not on Windows | its own (causes 3 and 2): `this machine has no system ssh`; `haetty sudo starts from a window on Windows only, for now` | the same sentences | `refused` |
| a window, before the store is read | a command word that cannot be shown as it would run | its own (cause 1): `the command cannot be shown as it would run` | the same sentence | `refused` |
| a window, before the store is read | the folder of a remote tab cannot be shown as a path of that host | the one sentence | `the folder of the request cannot be shown as a path of that host` | `refused` |
| a window, the store | no store file, or one that cannot be read | the one sentence | `the password store has not been made` | `refused` |
| a window, the store | no sudo item for the host word | the one sentence | `no sudo password is stored for HOST` | `refused` |
| a window, the store | an item for another user than the one named | the one sentence | `no sudo password is stored for USER on HOST` | `refused` |
| a window, the store | several users for the host and none named | the one sentence | `more than one sudo user is stored for HOST; name one with --host USER@HOST` | `refused` |
| a window, the store | the item is not bound to a host key | the one sentence | `no host key is stored for HOST yet` | `refused` |
| a window, when it draws | the command does not fit the two-line form | the one sentence | `the command is too long to show`, once the window is wide enough for that sentence | `refused` |
| the person | Esc; no touch in 2 minutes; the key's window refused or closed | `refused in the window`; `not confirmed in 2 minutes`; `not confirmed with the security key` | the line with `refused` or `not confirmed in 2 minutes` | `refused`; `timed_out`; `refused` |
| after the touch, a shipped build | the run is not opened | `the run is not opened yet` | the line with `refused` | `refused` |
| after the touch, before the login | the item was unbound meanwhile | `no host key is stored for HOST yet` | the same | `refused` |
| after the touch, before the login | the host shows another key than the sealed one | `the host key of HOST is not the stored one` | the same, in the asking colour | `failed` |
| after the touch, before the login | no route, no such name, nothing listens | `HOST cannot be reached` | the same | `failed` |
| after the touch, before the login | ssh ended by itself and the login was refused: it would have had to ask (a passphrase, a password), or the server took no key | `cannot log in to HOST without a question` | the same | `failed` |
| after the touch, before the login | ssh was still at the login after 60 s: a security key that waits for its touch | `the login to HOST was not finished in 60 seconds (touch the security key when it blinks)` (approved, item 58) | the same | `failed` |
| after the touch, before the login | the pin file could not be written and held; haetty's folder has a `%` in its path | that sentence | `refused` | `refused` |
| after the login | sudo did not answer, refused without asking, the folder, the time stamp, sudo's rule, a lost connection before sudo answered | that sentence | `refused` | `refused` |
| after the login | sudo asked a second time | `the stored password was refused` | the same | `password_refused` |
| after the start | the end mark came; it came and its code could not be read; it did not come | the output and the code (1 where it was not read); `interrupted: the command may have started and its end was not seen` | `ran, exit N`; `ran, exit code not read`; `may have started; its end was not seen` | `ran`; `ran`; `interrupted` |

The sentences before the login are results of a run and are known only after the touch. Three of them are
recorded as `failed` (the person, 2026-12-27, item 50): the host cannot be reached, the login is refused or not
finished, the host's key is not the stored one. In each the host was tried, no value was sent and no command
started, so neither `refused` (nobody refused) nor `interrupted` (nothing started) says it. The other failures after
the touch stay `refused` with their sentence: the item lost its key meanwhile, the pin file, sudo that did not answer
or refused without asking, the folder, the time stamp, sudo's rule, and a shipped build's `the run is not opened
yet`. Two things the rule does not hide: a request that waits instead of being refused at once tells that an item
fits and is bound, and a request may be repeated at no cost. A request that the daemon refuses at once is shown to
nobody: the person finds it only in the event log (`sudo_request`, the host, `refused`). A program can repeat a
request that a window refuses and so keep a notice row on the screen; the row asks nothing, takes no key and is dim.

**The connection of a run** (the person's decision of 2026-12-27, for Windows; the hold on the pin file exists on
Windows only, and Linux and a Mac are open). A program of the login can change every input an ordinary `ssh` reads,
so a run reads none of them.

- **The program** is `ssh.exe` in the `OpenSSH` folder of the system directory. The directory is asked from Windows
  itself (`GetSystemDirectoryW`), not taken from a variable or from `PATH`. Without it the request is refused before
  any line. The person cannot choose another ssh for a run; that is the point. On this PC it is
  OpenSSH_for_Windows_9.5p2.
- **The arguments,** all on the command line, in this order:

  | Argument | Why | The manual [S1, S2] |
  |---|---|---|
  | `-F none` | no configuration file | "If set to "none", no configuration files will be read." |
  | `-o UserKnownHostsFile=PIN -o GlobalKnownHostsFile=PIN` | only the sealed key is known | `none` is described for the user file only, so both name the pin file |
  | `-o StrictHostKeyChecking=yes` | no key is added, another key ends the connection | "will never automatically add host keys … and refuses to connect to hosts whose host key has changed" |
  | `-o HostKeyAlgorithms=TYPE` | the server is asked for the sealed key's type only | |
  | `-o UpdateHostKeys=no -o VerifyHostKeyDNS=no -o CheckHostIP=no` | no other source of keys | |
  | `-o ControlMaster=no -o ControlPath=none` | never a shared connection; "login once" (§22.5) is not used for a run | "the string none to disable connection sharing" |
  | `-o ProxyCommand=none -o ProxyJump=none` | the connection is direct | "Setting the command to none disables this option entirely." |
  | `-o BatchMode=yes -o PasswordAuthentication=no -o KbdInteractiveAuthentication=no` | ssh itself never asks; a run fills sudo only | |
  | `-o ForwardAgent=no -o ForwardX11=no -o PermitLocalCommand=no`, `-T` | nothing else rides on the session | |
  | `-l USER -p PORT -- NAME LINE` | from the item's label; `LINE` is the line of point 4 | |

- **The pin file** is one line in the known-hosts format: `NAME TYPE KEY`, or `[NAME]:PORT TYPE KEY` for another
  port [S3]. The window makes a new folder with a random name, creates the file new, writes the line, closes it,
  opens it again for reading in a way that lets other programs read it but not write, rename, replace or delete it,
  reads it back and compares, and keeps it open until ssh has ended. Then file and folder are removed. The value in
  both options is the path in double quotes with forward slashes. A path with a `%` is refused: ssh expands `%` in
  these values, and its two options did not undo a doubled `%` alike when asked.
- **The environment** is built, not inherited. ssh gets `SystemRoot` and `ProgramData`, both made from the system
  directory, because the system's ssh ends at once without them, and `SSH_ASKPASS_REQUIRE=never`. It gets nothing
  else: no `PATH`, no `HOME` or `USERPROFILE`, no `SSH_AUTH_SOCK`, no `SSH_ASKPASS`, and not haetty's own `SSH_CONFIG`
  override.
- **Logging in** is left to ssh: the agent and the key files with the default names under `~/.ssh`. There is no
  field for a key file. It cannot change where the value goes, since the name, the port and the user are fixed and
  the server must hold the sealed key.
- **Two touches on a host with a separate sudo account** (the person, 2026-12-27). Such an account takes only an ssh
  key that is bound to the YubiKey and needs a touch at every login. A sudo there is two touches: the first opens the
  store, in Windows' own window, after the line was shown; the second is ssh's login, when the key blinks again. The
  60 s of the login cover the connection and that touch. A touch that does not come reads as `the login to HOST was
  not finished in 60 seconds (touch the security key when it blinks)` (approved by the person, item 58). A
  request for a touch that the confirmation line did not come before is not haetty's. Whether
  the system's ssh can use such a key while it may not ask anything is not verified; if it cannot, another way to
  start the run is proposed apart from this page, and the everyday key is not registered instead.
- **Before the login,** ssh's own words on standard error decide the sentence: `Host key verification failed`, a
  changed-identification warning or `no matching host key type` give `the host key of HOST is not the stored one`;
  `Permission denied` from an ssh that ended by itself gives `cannot log in to HOST without a question`; an ssh that
  is still at the login after its 60 s is stopped and gives the sentence of the block above for it, whatever it had
  printed, unless that was a sign of another key; anything else gives `HOST cannot be reached`. Nothing was written to the host in any of them.
- **A host behind another server** (`ProxyJump` or `ProxyCommand` in the person's configuration) is not supported:
  for such a host the person types the password in a tab (the person, 2026-12-27).
- **A request without `--host` in a remote tab** takes the tab's host word. The item is found by that word being the
  same text as the label's host word; nothing is looked up in the person's ssh configuration. A tab opened under a
  short name of `~/.ssh/config` finds no item, and the requester names the item with `--host`.

Asked of the system's ssh on this PC without any connection (`ssh -G`, a name that cannot exist, a made-up key): it
took every argument and printed the values as set, the user, the name and the port from `-l`, `-p` and the name, both
known-hosts options as the pin path, `stricthostkeychecking true`, `hostkeyalgorithms ssh-ed25519`, `batchmode yes`,
`updatehostkeys false`. With the built environment it found the home folder by itself, and with `-F none` it did not
read an `ssh_config` under a false `ProgramData`.

**The state of the run (2026-12-27).** A shipped build shows the line and asks the key as above, and then ends the
request as refused with `the run is not opened yet`: it starts no program. The runner (`sudo/run.rs`) is compiled for
tests only. The run opens in a commit of its own, after the binding (§22.6) and the connection above are written,
tested and read (the person, 2026-12-27). That commit also adds one check: the cancel is looked at once more
immediately before the value is written to sudo, because a cancel that arrives after the last look of today's code
cannot stop the write. What is not verified, because no test uses a real sudo, ssh or host:

- that a real sudo prints the `-p` prompt as given. With PAM, sudo shows its own prompt only when the module's prompt
  is the usual one (`passprompt_override` is off by default); a host that shows another prompt gets `sudo on that host
  did not answer in time`;
- `verifypw` other than the default `all` (it decides whether `-v` asks when some rules carry `NOPASSWD`), a
  `timestamp_type` other than the default, and csh as the login shell (the line holds no `!`, but csh is not read by
  any test);
- `sudo -n -v` and `sudo -n -l -- WORDS…` as the checks for the time stamp and for sudo's rule; they are the fake
  sudo's model of the manual's text, not a run of sudo;
- what the system's `ssh.exe` hands on to the server. A run starts that native program and never the first `ssh` on
  `PATH`, and a test gives the whole argument list to a small native program that records it and compares argument
  by argument. The fake ssh still takes its arguments from the environment, because an MSYS-built program reads
  `\\` in a Windows command line as one backslash. No connection was made with the real program;
- the connection: a login with a security-key ssh key while ssh may not ask (`BatchMode`), and whether Windows'
  window for it opens for an ssh that has no console window; that a value in double quotes with a space is taken as
  one file (`-G` prints the same either way); the words of 9.5p2 on standard error for another host key, a refused
  login and no route (the sentences are chosen from the words OpenSSH's source prints); that ssh reaches the
  Windows agent without `SSH_AUTH_SOCK`; that ssh writes nothing to standard error after the remote program has
  ended, which the end mark as the last line needs;
- the hold on the pin file was tried on this PC with a script of the same calls (write, rename, replace and delete
  by another program are refused, and so is renaming the folders above it); the test that asserts it has not run;
- anything on Linux or a Mac.

While the command runs, a credential is cached on the host for the shell that runs `SCRIPT` (sudo keys the time stamp
on the parent process when there is no terminal). The last `sudo -k` drops it only if the connection lives that long;
a run that is cut leaves it until sudo's own timeout. A host with `timestamp_timeout=0` keeps none, and the command
cannot run there this way.

Points the sudo manual did not settle, read 2026-12-26: whether `-S` reads standard input when credentials are cached
and `-k` is missing, and whether an empty `-p ''` prints nothing. The design does not rely on either. `sudo -k` always
comes first, and a password is written only after the exact prompt, between the two marks.

**The list of exact commands run without asking** (D3, decided; its rules below are this document's proposal). The person registers commands in the settings panel, word
for word: host, user and every argument. A request that matches one exactly runs without the line and without a gesture (D3, decided).
Rules:

- Refused when registering: a shell or interpreter (`sh`, `bash`, `zsh`, `fish`, `pwsh`, `python…`, `perl`, `env`
  with a command), `su`, `sudo` itself, `-i`, `-s`, `-e`/`sudoedit`, an editor or pager (`vi`, `vim`, `nano`, `less`,
  `more`), a package installer (`apt install`, `apt-get install`, `dnf install`, `pacman -S`, `pip install`, `npm -g`),
  `systemctl edit`, and any word with a shell wildcard or redirection. These give a full root shell, or can.
- Claude cannot change the list. It is edited only in the settings panel, from the person's keys, and every change
  needs the YubiKey (D3). A program of the same login can still write any file haetty keeps, so the list carries a
  check value that program cannot forge: the day's check below (D9, decided).
- The operating system's own way does the same and is stronger: a sudoers rule `NOPASSWD:` for that exact command,
  written by the person as root, which no program of the user can change. The settings panel can show the line to
  paste, for a person who prefers it; haetty's own list is what D3 decided.

This list is an explicit exception to answer 1's "sudo는 매번 직접 확인" (confirmed each time): a listed command runs
unconfirmed. The person chose it (D3).

**The day's check** (D9, decided: "네, 하루 한 번 터치"). The details below are this document's **proposal**.

- **The check value.** The list file is stored with a check value: an HMAC-SHA-256 over the file's bytes. Its key, the
  list key, comes from the YubiKey's `hmac-secret` for a salt of its own, apart from the store's key. The check value is
  not secret and sits next to the list. Without the YubiKey's touch, no program can make a value that verifies.
- **Once a day.** At the first listed request of the day, the line of §22.8 shows `check today's command list · touch
  the key`. After the touch, the window derives the list key, verifies the file and keeps two things: the list as it
  verified (parsed, in the window's memory) and the list key. If the value does not verify, the list is not used, and
  every request asks as in §22.4.
- **Where they live.** Both live only in the window process's memory, in a type without `Debug` or `Display`. They are
  never written to a file, the event log, a crash text, the clipboard or the screen snapshot; tests check this with a
  fake key (§22.10). An event says only `list_check` with the outcome (`verified`, `not_verified`, `ended`) and
  `ran_listed` with the entry's name the person gave it, never its words.
- **What ends the day** (recommended). Any of the following ends it, and the list key is cleared:
  - 04:00 local time. A fixed hour outside a working evening, so a night's work started before midnight is not cut
    off; a 24-hour clock from the touch would move later each day;
  - the end of the window process: a restart, an update or a crash. A restart of the daemon alone does not end it,
    because the window holds the key;
  - sleep or hibernation, and signing out;
  - the person's own `forget the list check` in the palette or the settings panel.
  Locking the screen (Win+L) does **not** end it. The list exists so that its commands run while the person is away,
  and Claude works on while the screen is locked. A locked screen also cannot show the touch line, so ending the day at
  lock would refuse the list exactly when it is meant to serve. The person may choose "lock ends it" in the settings
  instead (D10).
- **A changed file.** Requests are judged only against the list as it verified in memory, never against the file as it
  is now. At each request, the window compares the file's current bytes with the verified ones. If they differ, the
  file was changed outside the settings panel, so the day's check ends at once. That request and the next ones ask as
  in §22.4, until the next touch. The line says `the command list changed outside the settings · touch to check it`.
- **A change by the person.** Every change in the settings panel needs the YubiKey's touch (and PIN, by D8). The
  window writes the new list and its new check value and keeps the new list as verified. The day goes on.
- **What a program of the same login can still do** while the day's check holds:
  - prevented: running any command not on the list without the line and a touch; adding to the list or changing it
    (its value would not verify and would end the day); getting the password, the store's key or the list key (no
    message returns them); running a listed command on another host or as another user (the entry names both).
  - not prevented: having a listed command run, as often as it likes, without the person seeing it at the time. Each
    such run leaves a dim line on the tab that asked, `ran listed: NAME`, and the event above. A per-entry limit
    (for example, three runs an hour) is a choice for KC2. A program reading the window's memory while the check
    holds could take the list key (R5, out of scope); with it, the program could make a verifying list for the rest
    of the day, until 04:00 or a restart.

## 22.5 ssh: logins and keys

- **A login password** (a password host). Only ssh connections haetty starts are filled (Q7): a remote tab's line, the
  bridge's master, a job read. Their terminal belongs to haetty, which shows ssh's question on the hint line
  `HOST: <ssh's question>` (design/01 §2). For an allow-listed question (§22.7), the line adds `· touch the key to fill`. After
  the gesture, the window writes the stored password into that terminal once. An ssh started by a program in a tab is
  never filled.
- **A key passphrase** (answer 6). Stored by default too, and filled in the same way at haetty's own ssh when it asks
  `Enter passphrase for key …`. With storing off, the person's `ssh-agent` keeps the keys.
- **The key-use confirmation** (Q5, approved as relayed). With storing off, `ssh-add -c` makes the agent ask at each
  use of a key. haetty provides the confirm-only helper: `ssh-agent: use key NAME for HOST? · y / Esc`. It answers yes
  or no and never sees a secret. With storing on, the key's touch is the confirmation, and the helper is not used.
- **OTP and host keys**: never filled; every `yes/no` question goes to the person as now.
- **Login once** (decision 16 (ii)) stays: after one filled login, the master carries the day's reads, so a fill is
  needed once per host and day, not per read. A sudo run does not use it: each run logs in again (§22.4).
- **The same binding first** (2026-12-27). A login fill hands a value to a question of ssh, so it has the gap that
  §22.4's connection closes for sudo: a program of the login can move where haetty's ssh goes. KC4 is not built
  before a login fill uses the same sealed host key and the same arguments. An ssh-login item is bound to its host's
  key when it is stored, like a sudo item (§22.6).

## 22.6 The stores per operating system

What the answers want: a store that gives a value only after the person's gesture (answer 3). Read in each system's
documentation on 2026-12-26; nothing here was tried on a machine.

| | Windows (now) | macOS (later) | Linux (later) |
|---|---|---|---|
| Store | a random data key encrypts the items; the data key comes from the YubiKey's FIDO2 `hmac-secret` through Windows' own WebAuthn API (`webauthn.dll`), with a non-discoverable credential (D2). A Windows Hello key (`KeyCredentialManager`, TPM-backed) is added only if KC0 shows it keeps other programs out | the data protection keychain, items with `SecAccessControl` `.userPresence` (Touch ID or the login password at each read) | a security key: FIDO2 `hmac-secret` (a touch per use) or YubiKey PIV with touch policy "Always"; a TPM with a PIN only if a user-level tool for it is found |
| What the documents say | "the TPM generates and protects this private key"; "There is no way for the app to access the created private keys directly"; `RequestSignAsync` "Prompts the user to cryptographically sign data" [W1] | "request biometric authentication, or … fall back on the device passcode, whenever the item is later read" [M2]; biometrics "require the data protection keychain" [M1] | PIV touch "Always": "Touch is always required for operations" [L2]; `hmac-secret` output used as a key, user presence default yes in systemd's use [L3, L4] |
| Not settled by them | whether another program of the same user can open the same named key (scope "for the current user and application", "application" undefined for an unpackaged program) [W2, W3]; whether each call prompts (no statement on caching); what the prompt shows (nothing documented); the signature padding, PKCS#1 v1.5 in one page and PSS in another, so whether a signature can serve as a key is open [W1, W2]. KC0 Part A answered on this PC: another program opens the key, the prompt names no program, and the signature is stable (§22.14) | — | `systemd-creds encrypt` has no PIN option; only `systemd-cryptenroll` has `--tpm2-with-pin`, for disks [L1] |
| A condition | the YubiKey present and supporting `hmac-secret` (its model is not known yet; KC0 asks the key). The WebAuthn fields used (`pHmacSecretSaltValues` in the assertion options, `pHmacSecret` in the assertion) are those of the Windows SDK metadata as `windows-sys` 0.61.2 carries them; what Windows does with them is checked by KC0, not read in a document | "These entitlements must be authorized by a provisioning profile", in "an app-like bundle structure … not for command-line tools" [M1]: needs a signed app bundle (signing is the person's; "no installer") | a security key present; without one, see the fallback |
| Fallback | none that stores: without the YubiKey, nothing stored is opened and the person types the password. Credential Manager alone (`CredReadW`, which any program of the login reads with no prompt) is not used (D2) | the file-based keychain, which uses access lists [M1]; how it treats another program of the user was not settled by the pages read | storing off (answer 8's fallback): `y` alone stops only a mistaken fill, not a program reading the store |

With the YubiKey, the data key is the `hmac-secret` output for a fixed salt. The FIDO2 extension gives the same output
for the same credential and salt, and only after the key's touch (and its PIN, with user verification required). Any
program that knows the credential id can ask for it, but it gets it only through the person's touch and PIN on
Windows' own window (R6). For a Hello wrap, haetty would need a Hello operation that turns into a stable key: a
signature over a fixed challenge, if signatures prove deterministic, or `RequestDeriveSharedSecretAsync`, whose page
gives no description. KC0 checks both ways (§22.14). Neither is assumed here.

Default per system (answer 8, **proposal** for the details): Windows uses the YubiKey, and storing is on; Hello only
after KC0. A Mac uses Touch
ID, and storing is on only in a signed bundle. Linux with a security key uses its touch, and storing is on. Linux
without one uses `y`, and storing is off. Turning it on there shows: `stored passwords on this machine can be read by
any program of your login, Claude included`.

**The item and the file, version 2** (the person's decisions of 2026-12-27, for Windows: the amendment, and
item 51 for the mark in the item line, see below). A sudo or
ssh-login item is bound to one host public key. The key is in the item's sealed part, so it is read or changed only
after the YubiKey's touch.

- **The file.** The first line is `haetty-keychain 2`. The sealed part of an item holds a room of 256 bytes for the
  key (its type and the key, all zero for an item without one) and then the value, padded as before, so its length
  is the same with and without a key. A changed name or a changed key fails after the touch as `the store file was
  changed outside haetty, so it was not opened`. The data key's wrap keeps its version 1 associated data, so a
  version 1 wrap opens unchanged.
- **The mark in the item line** (the person's decision of 2026-12-27, item 51). An item line has one word in the
  clear more than the amendment drew: `item KIND NAME MARK NONCE SEALED`, with `MARK` either `bound` or `open`. The
  person's reason: the settings panel shows the same fact to anyone at the screen, and a program that changes the
  mark is found out after the touch.
  - *What it is for.* Whether an item has a key is otherwise known only after the touch. With the mark the window
    refuses a request for an item without a key before it shows a line or asks for a touch, and the settings panel
    shows `stored · not bound` beside such an item without opening the store.
  - *What covers it.* The file's check value covers the whole line, and the item's associated data is `MARK NAME`.
    A program that flips the mark makes the item fail after the touch as `the store file was changed outside
    haetty`; it cannot make an item without a key pass as bound.
  - *What a reader of the file learns from it.* That an item is bound, and nothing about the key. A program of the
    login learns the same without the file: a request for a bound item waits on the line, and one for an item
    without a key is refused at once.
- **The name** of a sudo or ssh-login item is `USER@HOST` or `USER@HOST:PORT`. `HOST` is the name or address ssh is
  given, as this PC resolves it by itself; a short name that exists only in `~/.ssh/config` does not work. Port 22
  is never written: `USER@HOST:22` is stored as `USER@HOST`. **One rule for a name, stricter than the independent
  read asked for:** `USER` is at most 64 characters of ASCII
  letters, digits, `.`, `-` and `_`, starting with a letter, a digit or `_`; `HOST` is ASCII letters, digits, `.`,
  `-` and `_`, starting with a letter or a digit; `HOST` with its port is at most 255 characters; `PORT` is 1 to
  65535 without a leading zero. Everything else is refused, and with it every character that means something in a
  known-hosts line (`* ? ! , # |`), in an option value of ssh (`%`, `"`), or to a shell. The same function checks a
  name when it is stored and when a request names it (`keychain::plain_name`, used by `Label::place` and by
  `sudo::target`), and one test walks one table of names through both. A name that breaks the rule is refused when
  stored, with `a sudo or ssh item is named USER@HOST or USER@HOST:PORT, in plain letters`.
  **The store takes the allow list too** (the person, 2026-12-27, item 59): a version 1 item whose name has a
  character outside the list (`+`, `~`, `=`, a letter that is not ASCII, a host that starts with `_`) cannot be
  bound; it stays readable and removable, and the panel says to remove it and add it again.
  **The one difference:** an IPv6 address is stored as `[ADDRESS]` or `[ADDRESS]:PORT`, and a request cannot name
  it yet (`--host` refuses brackets). It is on the list for the person.
- **Below the panel.** The store itself refuses a sudo or ssh item without a host key (`a sudo or ssh item is stored
  only together with its host's key`; the panel never asks for that), so an item without a key exists only
  where a version 1 file brought it. Binding an item whose name a second old item shares (`USER@HOST` and
  `USER@HOST:22` in a version 1 file) is refused with `two stored items have this name: remove one of them, then
  bind the other`.
- **The key** is the host's ED25519 key, or its ECDSA key when it has no ED25519 one. A host that offers only RSA is
  not bound, and the panel says so. Host certificates are not supported. One key is bound: the one whose fingerprint
  was shown.
- **Binding.** In the settings panel the person adds an item and types the value as in KC1, or presses `b` on a
  stored item. haetty asks the host for its key with the system's `ssh-keyscan` (by path, with the built environment
  of §22.4, no login) and shows `HOST · port N · ED25519 · SHA256:…`, the command that prints the same fingerprint
  on the host itself (`ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`), and that this is worth something only
  when read at the host's own console or in a session the person already trusts. `known_hosts` on the PC is not
  offered as proof: a program can write it. The person compares, presses Enter, and touches the key; only then is
  anything saved. Esc stores nothing. The panel does not take Enter while the window is too small to show the whole
  fingerprint. The host's name goes to `ssh-keyscan` after a `--`, so no name is read as an option.
- **What the panel says when binding fails** (approved as drafted with the panel's other new sentences, the
  person, 2026-12-27, item 55): `this machine has no system ssh-keyscan, so no host key can be asked for`;
  `the host gave no key: use a name or address this PC resolves by itself (a short name from ~/.ssh/config does not
  work), and check the port`; `the host offers only an RSA key, and haetty binds ED25519 or ECDSA only`; `this name
  cannot be bound: remove the item and add it again as USER@HOST or USER@HOST:PORT`; and the store's three of "The
  name" and "Below the panel" above.
- **Not yet run for real.** The system's `ssh-keyscan` and `ssh` have never run under the built environment: the
  tests give that environment to a fake and read what arrived. The first real run is the person's own binding
  against the test sshd on 127.0.0.1. If the emptied environment breaks the real program, the panel shows `the host
  gave no key: …` for a host that does answer (the program started and printed no key: it found no address, could
  not open a socket, or ended at once); for 127.0.0.1 with the test sshd running that means the environment, not
  the host. `this machine has no system ssh-keyscan …` means only that the file is not there or Windows did not
  start it.
- **A file of version 1** opens as before, with the touch. Its sudo and ssh-login items are kept and count as not
  bound: the panel shows `stored · not bound`, and a request for one is refused before the touch (§22.4, the refusal
  table). An item whose name breaks the rule stays readable and removable and cannot be bound. The first save
  writes version 2. A build from before the change refuses a version 2 file and leaves it as it is, and so does
  this build with a version it does not know (`the store file is from another version of haetty, so it was not
  opened`). A file is not converted back.
- **Where Claude works in the login account** (kramers, pauli; the person, 2026-12-27). The key binding closes "the
  wrong server", not "the right server and a program in the same account there" (R8). For such a host the person
  makes a separate account for sudo whose files the working account cannot write, and stores the item for that
  account. Until that account exists, no password of such an account is stored. haetty cannot check this; the
  binding page says it in two sentences. The steps for the account, its key and its sudo rule are the person's and
  are written apart from this page (`sudo-account-steps.md`, kept by the coordinating session until it has a place
  under `docs/`).
- **Linux and a Mac** have no hold of this kind on a file: a program of the login can replace the pin file. How the
  sealed key reaches ssh there is open (a candidate the manual describes is `KnownHostsCommand` with the key on the
  command line) and is decided when one of them becomes the main machine. An item for sudo on the machine itself
  has no host key and no ssh.

## 22.7 Which prompts are filled

An allow-list, and only in processes haetty started (Q7):

| Program | Filled at | Never filled |
|---|---|---|
| sudo (§22.4) | the fixed prompt `haetty-sudo-ask:` on standard error, once, between the two marks of §22.4 | anything else; a second prompt; the same text before the first mark or after the second |
| ssh login (§22.5) | `USER@HOST's password: `, the keyboard-interactive `(USER@HOST) Password: ` and `Password: `, with `HOST` and `USER` those haetty connected with | any line with `code`, `OTP`, `token`, `verification`, `Duo` or another word; every `yes/no` question; any prompt after a refusal |
| ssh key | `Enter passphrase for key 'PATH': ` with `PATH` a key the item names | another key's path |

There is no fill into a tab's own terminal for a sudo or ssh the person or a program typed. The first draft's checks of
the foreground program and the echo (with Windows' unreadable ConPTY echo, the old Q7) are no longer needed. The
matcher is a pure function with its own unit tests.

## 22.8 The confirmation

A DESIGN §2 change. For Windows the line is approved as drawn (the person, 2026-12-27: the line, no `y`, the half
second, `:PORT`, the five sentences of the amendment, the results `· may have started; its end was not seen` and
`· ran, exit code not read`, the failures of the connection at the result's place with the question colour for
another host key only, and the sentence for a login not finished in 60 seconds). The notice row for a request
refused before the touch is a second DESIGN §2 change (item 54; §22.4, "What a refusal says, and to whom"). New
reference frames are still to be recorded, and the points about `y`, Hello, Linux and a Mac below stay a draft.

- The line of §22.4 or §22.5 shows what is confirmed before any gesture: the host, the user and the whole command, or
  the ssh question.
- On Windows, the YubiKey's touch and PIN in Windows' own window are the confirmation (Hello as well only after KC0;
  Touch ID on a Mac). No `y` as well (decided 2026-12-27); Windows' window opens after the line has been seen for half
  a second. The documents do not say that Windows Hello's prompt shows what
  it is for [W1], and Windows' security-key window shows the relying party's name at most (KC0 notes what it shows), so
  haetty's line is what tells the person.
- With `y`: not Enter, which may be typed ahead for a command line. A key pressed before the line has been on screen
  for half a second does not count (answer to the old Q8, approved).
- Every run and every fill needs its own gesture. There is no "remember for this session" and no fill in a window
  without focus. Nothing comes from the palette, a script or a restored tab set. The only exception is the list of
  §22.4 (D3, decided).
- After a run, the line says `ran` (dim) with the exit code until the next key. After a refusal it says `the stored
  password was refused`.

## 22.9 What an implementation would touch, and the approvals

| Area | Why | Change, proposed here only |
|---|---|---|
| NORTH-STAR "Conditions that stay" | the store holds passwords | "No credentials handled" becomes: "No Claude tokens or SSH keys handled. sudo and ssh passwords and key passphrases only in the store of design/22, opened by the person's gesture at each use, and filled only into sudo and ssh that haetty started." |
| CLAUDE.md "Credentials" | the same | "never read, store or forward … passwords" gains "except the store of design/22, which only the window opens after the person's gesture"; Claude sessions still never read it, and tests use a test store only |
| STAGES "Never changed" | the same | the same exception, by reference to design/22 |
| RULES | a new row | "a stored password reaches only a process haetty started, after the person's gesture; it never returns through IPC" |
| DESIGN §2 (design/01) | the lines of §22.4, §22.5 and §22.8 | "DESIGN §2 change, approved", with frames |
| `roles.rs`, the IPC role checks | `SudoRequest` accepted from Control and Task, locally and through a bridge or the tailnet; it only asks. No message returns a value, and no message confirms | the protected-area phrase (RULES #176) |
| The protocol | `SudoRequest` and its answer (the output and exit code, or one of the other outcome words of §22.4 point 8), a new versioned message | the schema version rule |
| `tools/protected-paths` | the new files holding the store and the fill | the protected-area phrase |
| Dependencies | WinRT `KeyCredentialManager` through `windows-sys` or the `windows` crate; libfido2 or a CTAP2 client on Linux later | the size report (RULES 6) |

## 22.10 What must never be logged, and the tests

Never logged or recorded anywhere: the value; its length; ssh's or sudo's prompt text; the item's user name. "Anywhere"
covers the event log, crash text, a `Debug` print, the screen snapshot, `haetty events`, a frame and a test's output.

The command of a sudo request is shown text and a task command line, so it is not logged either. An event says only
`sudo_request` with the host and the outcome (one of the six words of §22.4 point 8), and
`cred_fill` with the kind and the outcome. The value lives in a type without `Debug` or `Display`, cleared after the
write, never on the clipboard.

Tests a stage would need, all in `HAETTY_TEST_TMP`. They use a fake `sudo` (prints the prompt, reads one line, checks it),
a fake `ssh` and a test store with a test gesture. Never a real sudo, host, Hello key or keychain.

- **Unit tests:**
  - the matcher, every row of §22.7 both ways;
  - nothing written before the prompt, and nothing after a second one;
  - nothing written when the prompt never comes, or comes outside the two marks;
  - the shown words equal the run words, quoting included;
  - a request through every role and through a bridge only asks;
  - no reply type carries a value;
  - the half-second rule and `y` against Enter;
  - the list's refused registrations;
  - the day's check: a list that verifies and one that does not, a file changed after the check, the 04:00 end, the
    end at a restart, sleep and sign-out, and no end at a lock (unless D10 says otherwise).
- **The path test:** a fake secret reaches only the fake sudo, and a fake list key stays in the window's memory.
  Neither appears in a log, event, crash message, frame, environment or file of the run folder.
- **The window test per platform:** a request, the line, a test gesture, the run, on a desktop of its own (Windows
  `HAETTY_E2E_QUIET=1`), and frames for the lines.
- **Later, by the person:** the real store on the Windows PC with one test item and a test host account, removed
  afterwards.

## 22.11 The answers of 2026-12-26

The questions are those of the first draft, the person's words are quoted, and the relaying session's summary is not
used in their place.

| Q | Asked | Answer |
|---|---|---|
| Q1 | C1 (sudo confirmed by you at each use) and C2 (Claude never sees or uses the value on its own) | "근데 그럼 간접적으로 sudo를 실행시킬 수 있는거지? 그렇다면 네." Also: "그냥 sudo 를 쓸 수 있게 그러나 안전하게. 편의성과 안전 둘 다 챙겨 가능하면. 난 현재 제안은 너무 거쳐가는 단계가 많아서 불호" |
| Q2 | (1) keep, (2) store nothing, (3) store and fill | "저장하고 편하게." (3) |
| Q3 | a store any program of the login can read, or one that asks at each use | "저장을 hello나 유비키 등으로 열 수 있게." With "나중에 유비키 등으로 안전하게 할 수 있게" and "지금은 hello나 키체인으로" |
| Q4 | sudo in a remote tab | approved as relayed ("4,5, 7 승인"): kramers and pauli too, the value stored only on the Windows PC |
| Q5 | the confirm-only helper for `ssh-add -c` | approved as relayed: shown only when storing is off |
| Q6 | key passphrases | "저장하는옵션도 두고, 저장 옵션을 기본옵션으로 해." |
| Q7 | Windows' unreadable ConPTY echo | approved as relayed, in the relaying session's form: only sudo and ssh logins haetty started (which makes the echo question moot, §22.7) |
| Q8 | the confirming key | `y` with the half-second rule: "승인"; then "y도 hello도 둘 다. 일단은 윈도우 기준이지만 나중에 리눅스나 맥을 메인으로 쓸 수도 있잖아" |
| Q9 | Windows' own sudo (UAC) | "승인": left as it is |

## 22.12 The follow-up points (D1–D7)

The person answered the relaying session's five recommendations on 2026-12-26 with "유비키 하나는 있어." and
"네, 유비키로 진행". The recommendations were:

1. test Hello with test keys only;
2. if Hello does not keep other programs out, store nothing on Windows until a YubiKey;
3. keep a list of commands that run without asking, each change confirmed;
4. refuse a request not confirmed in 2 minutes;
5. push this document.

The YubiKey the person has replaces "until a YubiKey" in point 2.

- **D1: Q4, Q5 and Q7** (approved as relayed): the relaying session states that "4,5, 7 승인" answered its posts of
  those three in the wording of §22.2; recorded so.
- **D2, decided: the YubiKey first.** On Windows the store opens with the YubiKey (FIDO2 `hmac-secret` through
  `webauthn.dll`, §22.6) from the start. Hello was to be added only if KC0 showed that another program of the login
  cannot use haetty's Hello key on its own. KC0 Part A showed the opposite (§22.14), so **Hello does not open the
  store**. Haetty never falls back to Credential Manager alone. Without the key, nothing stored is opened; the person
  types.
- **D3, decided: the list of exact commands, kept in haetty.** It is an explicit exception to "sudo는 매번 직접 확인"
  (Q1): a listed command runs without asking. Every change to the list needs the YubiKey (or Hello once KC0 has shown
  it safe). The refusals of §22.4 apply.
- **D4, open: a Mac** (the signed bundle with a provisioning profile). Decided later.
- **D5, decided: KC0 on the Windows PC**, with test keys only (§22.14).
- **D6, open: a security key for sudo on kramers and pauli itself.** Decided later. The documents read do not show a
  way:
  - `pam_u2f` talks to a key on the machine that runs sudo;
  - `pam_ssh_agent_auth` authenticates through a forwarded agent, but says nothing about FIDO keys [R4];
  - a community page reports that it does not work with `ed25519-sk`.
  Until then, the remote sudo of §22.4 is filled from the Windows PC's store.
- **D7, decided:** a request not confirmed within 2 minutes is refused (§22.4 point 7).
- **D8, decided 2026-12-26: PIN and touch for every use** ("네, 셋 다 진행"). Whether an assertion without
  `hmac-secret` can be a touch alone is tested at KC1's check (KC0 B8). The earlier text follows.
  **Touch alone or PIN and touch at each use.** KC0 showed that Windows asks for the PIN at every use of a
  YubiKey with a PIN, even when the request discourages it (§22.14, B6 and B7). Recommended now: (a) PIN and touch for
  every use: one a day for listed commands (D9), one per confirmed unlisted sudo. (b) A sudo touch without
  `hmac-secret` is untested and needs one more short run.
- **D9, decided: (b), one touch a day** ("네, 하루 한 번 터치"); the details are in §22.4 "The day's check". The
  choices were:
  - (a) the list signed by a YubiKey PIV slot with touch policy "Always" [L2]. haetty reads the public key from the
    key itself at each check, with no touch; a change needs a touch. It takes one PIV slot, which changes the key's
    setup.
  - (b) the list carries a check value made with a key from the YubiKey's `hmac-secret`. haetty verifies it after the
    day's first touch and keeps that key in the window's memory for the day (R5), so listed commands then run without
    a gesture.
  - (c) sudoers `NOPASSWD` lines on each host, root-owned, written by the person.
- **D10, decided 2026-12-26: no, a lock does not end the day's check** ("네, 셋 다 진행"). The question was:
  **does locking the screen end the day's check?** Recommended: no (§22.4, "What ends the day").

## 22.13 Remaining risks

- **R1. Windows Hello is no boundary between programs of one login** (KC0 Part A, §22.14). Another program opened
  haetty's test key with no prompt and signed with it after an ordinary Hello prompt that named no program. Hello
  therefore does not open the store (D2).
- **R2. The command shown is the command run, but not its effect.** A listed or confirmed command with root rights can
  still do harm. This is why the proposed list refuses shells, editors and installers.
- **R3. On the remote host,** the value passes through `sshd`'s session process of the item's user, that account's
  login shell and `sudo`. A program of the same account there can read it without `ptrace`: see R8. Against a
  program of another account, Yama mode 1 allows only an ancestor to attach ("only its descendants") [L5].
- **R4. `y` alone protects nothing against a program;** that is why storing is off on Linux without a security key.
- **R5. The window holds the value from the key's answer until sudo's prompt.** That is the login (at most 60 s,
  `sudo_time::LOGIN`) and sudo's answer (at most 30 s, `sudo_time::ASK`), so at most 90 s, where the first draft had
  one write. A same-user program reading that memory in that time is out of scope (§22.3). The value is in a type
  that overwrites its bytes when it is dropped, and it is dropped: right after the one write at sudo's prompt; at
  the second mark, when sudo asked for nothing; at every failure before the prompt (the pin file, the host's key,
  the login, each time limit, a connection that ends); and when the run is stopped, by Esc before the grant, by the
  request going away, or by the daemon's limit. When the window's process ends or is ended in that time, nothing
  overwrites the bytes; the memory goes back to the system as it is. In a shipped build of today the value is
  dropped where the store hands it over, because no run is opened.
  **Holding less** would mean asking for the touch only when sudo's prompt is there, so that the value exists for
  the one write. The touch model does not allow that as it stands: the host key that the connection is pinned to
  lies in the sealed part, which only the touch opens, and a login started before the touch would be a connection
  that any requester can start without the person. Keeping the wrapped item and its key in memory instead of the
  value gains nothing, since the key opens the item. What can be shortened without a new design is the two limits.
  Not built.
- **R6. The YubiKey's credential id is not secret.** A program of the login that has it can raise Windows' security-key
  window itself and, if the person touches and types the PIN there, get the data key. Mitigation: haetty's line comes
  first, and a security-key window without it is not haetty's. KC0's step B5 checks that no value comes without the
  touch.
- **R7. The list key stays in the window's memory for the day** (§22.4). A program that reads that memory can forge a
  list until the day ends. This is the price of one touch a day, which the person chose (D9).
- **R8. The remote account's own files run before sudo** (decided 2026-12-27). sshd starts every command "under the
  user's login shell" [S3]. That shell's start files (zsh reads `.zshenv` in every instance [S5]; bash's own under
  sshd are the writer's recollection, not read), `~/.ssh/rc` ("before starting the user's shell or command",
  `PermitUserRC` "The default is yes" [S3, S4]) and a `command=` in `authorized_keys` all belong to the account. A
  program that runs as that account can write them, and what it writes can print the mark and read the value before
  sudo runs. The paths `/bin/sh` and `/usr/bin/sudo` close only a false program on `PATH`. This is worse than typing
  by hand: the same program can set the trap and then send the request itself, with a harmless command on the line.
  The decision: (b) a separate account for sudo on a host where Claude works in the login account, and (a) until it
  exists no password of such an account is stored (§22.6). A sudo on such a host is two touches, the store's and
  the login key's (§22.4). The pin of §22.4 closes the other half, a false server.
- **R9. A Control client attached to the tab can falsify a request's answer** (§22.4 point 8). It gets no value and
  no touch; the requester may read `ran` with made-up output, and the event log may say `ran`. A program of the
  login can already write to that tab and to the requester's files, so this adds little, but an answer of `haetty
  sudo` is not proof that sudo ran.
- **R10. Cancel and replace** (found 2026-12-29 by the independent read of `69a7f80a`; way (a) of item 86 built the
  same day, `b00683fd`, and widened by item 95, `69935f77`). A requester can end its own request when the person
  reaches for the key and put another command on the line. After any end without a touch that counted, the next
  request in that window waits (§22.4 point 3), whichever tab asks, so the new command is on the screen for at
  least 5 s before a touch can count. An Esc and a key window that ended without an answer count like every other
  such end, because the window cannot tell a typed Esc from a sent one and is told only whether the key gave an
  answer; so the person's own refusal is followed by 5 s as well. A request dropped because its line does not fit
  the window counts too (item 102, `aea38fb3`): a program of the login can make haetty's window narrower from
  outside, which took a key window back and dropped the request without adding to the count. Every such drop
  counts, so a command too long for a narrow window is followed by 5 s as well. What is left:
  - Each haetty window is a process with a line and a count of its own. A program of the login that starts another
    haetty window gets a line there without a wait. Only a count kept by the daemon would close this; it is to be
    asked with the commit that opens the run.
  - A window is told that a request is gone, not why. A window in which the person did not touch counts a request
    the person confirmed in another window as ended without a touch, and waits where it need not.
  - While the run is closed in a shipped build nothing is at stake: a confirmed request ends with "the run is not
    opened yet". From the commit that opens the run, a command the person did not read could run as root.
- **R11. A request that names a desktop tab** (found 2026-12-31 by reading; never run). The window finds the tab of a
  request by two things, the session id and the link the request came over. The ids of a daemon's sessions are its
  own, but the id of a remote desktop's tab, `desktop-N`, is made by the window, and the window does not check that
  the session a request names is one the daemon has. The host's own daemon refuses a request for a session it does
  not have; a changed daemon need not. It could name `desktop-N` over its own link while that tab is shown, and the
  line would have stood under a picture which the same host draws, with Windows' key window opening half a second
  later. It would still have needed a host with a stored item and the person's PIN and touch. A desktop tab
  therefore never shows a line: such a request waits unseen and is refused after 2 minutes. A changed daemon can
  still name any ordinary tab of its own link; the line is then seen whole, as for every requester (§22.4 point 1).

## 22.14 KC0, the check, and the stages

**KC0** (D5; prepared 2026-12-26, run by the person). A test program apart from haetty's code, in a scratch folder on
the Windows PC. It uses `windows` 0.62.2 and `windows-sys` 0.61.2, already in the cargo cache, and is built offline.
It never touches a real password, an existing key or a credential, and never changes the YubiKey's PIN, settings or
stored credentials. The person runs one script, types the PIN and touches the key only in Windows' own windows, and
answers a question after each step. The result file holds only statuses, times, equalities and the answers, no value.

| Step | What runs | What it shows |
|---|---|---|
| A1 | the first program makes the Hello test key `haetty-kc0-test` and signs a fixed challenge twice | how many Hello prompts; what the prompt shows; whether two signatures are equal (a stable key) |
| A2 | a second program (a copy with another name) opens the same key and signs | whether another program of the login can open haetty's key; whether it is prompted; the same signature or not |
| A3 | the test key is deleted | — |
| B1 | a non-discoverable FIDO2 credential for `kc0.haetty.invalid`, `hmac-secret` on, user verification required | the WebAuthn API version; whether the key supports `hmac-secret`; what Windows' window shows. The credential takes no slot on the key |
| B2, B3 | the first program asks for the `hmac-secret` output for a fixed salt, twice | PIN and touch each time or not; the same output (a stable key) |
| B4 | the second program asks with the same credential id | another program gets the same value, and only with PIN and touch |
| B5 | the second program asks, and the person cancels without a touch | no value without the touch |

The result decides D2's Hello part, D8 and whether KC1 uses `hmac-secret` as written. It goes into this section and
the record.

**Part A, run by the person on 2026-12-26** (two runs, the same results; `run-*\result.txt` in the scratch folder, no
value in it):

| Step | Result |
|---|---|
| A1 create | `Success`, one Hello prompt (4.8 s and 8.3 s, the person's PIN) |
| A1 sign 1, right after | `Success` in 72 ms with no prompt: a sign right after a gesture is not asked again |
| A1 sign 2 | `Success` after a second prompt (2.5 s and 2.8 s) |
| A1 the two signatures | equal: the signature over a fixed challenge is stable, so it could serve as a key |
| A1 what the prompt showed | the person: "그냥 pin입력하라고", and in the second run "사용자본인인지확인"; no program's name, nothing about what is signed |
| A2 a second program (another file name, same login) opens the key | `Success` in 7–8 ms, no prompt |
| A2 it signs | `Success` after a Hello prompt the person could not tell apart from the first; the same signature as the first program |
| A3 | the test key deleted |

So the Hello key is bound to the login, not to the program. Any program of the login can use it with one ordinary
Hello gesture, and the prompt does not say who asks. Not checked: whether a second program signing right after
haetty's gesture is also spared the prompt, as sign 1 was.

**Part B, first runs on 2026-12-26: no result yet.**

- In the first run, B1's `WebAuthNAuthenticatorMakeCredential` waited and showed no window. The program had passed
  `GetConsoleWindow()` as the owner, and it ran in a haetty tab. Inside a ConPTY that handle is a pseudo console
  window that is never shown.
- The second run, started while the first was still waiting, failed at once: `UnknownError (0x800706ff)` after 13 ms.
- The test program then gained a visible top-level window of its own as the owner. The WebAuthn call now runs on a
  worker thread while the window's thread pumps messages, with a cancellation id and a self-cancel after 75 s. A
  check without the PIN showed WebAuthn API version 9 and a Yubico FIDO device plugged in. Part B is to be run again
  with `-Part B`.
- The WebAuthN operational log (read only) shows the order:
  - the first run's MakeCredential started and never ended until its process was stopped;
  - the second run's call failed with "a remote procedure call is already in progress on this thread"
    (`0x6FF`, RPC_S_CALL_IN_PROGRESS);
  - a third run, started from conhost with the old test program, also waited with no lasting window (the person saw
    one "짧게 떴다 없어지긴함").
  Only the test's own leftover processes were stopped, by their process id.
- A self-test without a PIN, with the new test program (it starts MakeCredential, looks at the windows after 6 s and
  cancels at 8 s), from a session's background process and from a new conhost window, each time showed:
  - Windows' security window (`CredentialUIBroker.exe`, class `Credential Dialog Xaml Host`), visible, owned by the
    test window and in front;
  - the call ending with `NotAllowedError` 384–388 ms after the cancel;
  - no test credential left.
  It was not run in a haetty tab, which would mean typing into the stable haetty. The test now also stops an earlier
  run's leftover test program at start, cancels the request on Ctrl+C, and retries once after `0x800706ff`.

**Part B, run by the person on 2026-12-26** (`run-20261226-233440`; every step ended, no test process left):

| Step | Result |
|---|---|
| B0 | WebAuthn API version 9; a Yubico FIDO device plugged in (read without a PIN) |
| B1 make the test credential | `ok` after 11.5 s with PIN and touch; 64-byte non-discoverable credential id; `hmac-secret` enabled: true. The window showed "보안키 어쩌구" (a security-key prompt; whether it named the program or `kc0.haetty.invalid` was not noted) |
| B2, B3 the first program, twice in a row | `ok` each time (9.8 s, 9.7 s), PIN and touch each time, also right after the previous use |
| B4 another program with the same credential id | `ok` (10.0 s) with PIN and touch |
| B5 another program, cancelled without a touch | `NotAllowedError`, no value |
| `hmac-secret` output in B2–B4 | **none**: the test program passed the salt in options version 5, while `pHmacSecretSaltValues` exists only from version 6 ("The following fields have been added in WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS_VERSION_6", Microsoft's `webauthn.h` [W5]), so Windows ignored it |

Fixed afterwards: the program passes version 6; without a PIN, a request with the B1 credential opened Windows' window
in front and ended 0.39 s after a cancel, so Windows accepts it. Two touch-only steps were added for D8: B6 the first
program, and B7 another program, with user verification discouraged. The authenticator's "PIN checked" flag is read
from the authenticator data. With CTAP2, `hmac-secret` gives a different output with and without the PIN, so the two
kinds are compared apart.

**The rerun, by the person on 2026-12-26** (`run-20261226-234153`, `-Part Reuse` with the B1 credential, no new
credential; every step ended, no test process left):

| Step | PIN asked | Authenticator's "PIN checked" flag | `hmac-secret` output |
|---|---|---|---|
| B2 the first program | yes, and a touch | set | 32 bytes, kept for comparison |
| B3 the same program right after | the answer was mistyped ("나"); the flag shows the PIN was checked | set | the same as B2 |
| B4 another program | yes, and a touch | set | the same as B2 |
| B5 another program, cancelled without a touch | — | — | none (`NotAllowedError`) |
| B6 the first program, user verification discouraged | **yes** (the person typed it) | set | the same as B2 |
| B7 another program, discouraged | **yes** | set | the same as B2 |

What Windows' window named was not remembered ("기억이 안").

What KC0 settled:

- **The YubiKey is fit to be the store's key.**
  - The output is stable: the same 32 bytes in five assertions, from two programs and across runs.
  - It never came without the PIN and a touch, also right after the previous use.
  - A cancel without a touch gave nothing.
  - Another program that has the credential id gets the same value after the same PIN and touch. The protection is
    therefore the PIN and the touch, not the program. That is what D2 asked for.
  - Remaining risks:
    - R6, a touch on a request the person did not make: below.
    - A program of the login that reads the store file and the credential id still needs the person's PIN and touch.
      A program that reads haetty's window memory while it is unlocked has the day's key (R5, unchanged).
    - Losing the only YubiKey loses the store (R7). The settings panel says so when the store is made. It offers a
      second key at once, or no store.
- **D8 is not possible on Windows as asked.** With a PIN set on the YubiKey, Windows asked for the PIN even when the
  request discouraged user verification (B6, B7). The authenticator then reported the PIN as checked, and the output
  was the PIN kind. So "touch alone for a confirmed sudo" cannot be had through `webauthn.dll` while the key has a
  PIN. Possible ways:
  - (a, recommended) **PIN and touch for every use.** A listed command needs one PIN and touch a day (D9). A
    confirmed unlisted sudo needs one PIN and touch each. This is the fewest steps Windows allows. It also makes R6
    harmless without a PIN.
  - (b) A confirmed sudo through an assertion *without* `hmac-secret` and with discouraged verification. KC0 did not
    test this: B6 and B7 carried the salt. Windows may ask for the PIN there too. Testing it needs one more short run
    with the same credential, and nothing else changes.
  - (c) A second credential, or the YubiKey's U2F (CTAP1) application, for the sudo touch. Windows decides which
    protocol it speaks, and a program cannot choose it, so this is not dependable.
- **A request the person did not make** (R6). Any program of the login that reads the credential id can raise the
  same Windows window. The person did not remember what it named, so it cannot be counted on to show the asker. With
  (a), a stray touch is not enough: the PIN is needed too, and a person who types the PIN only after haetty's line
  asks is safe. haetty also:
  - calls WebAuthn only right after its own line of §22.8 is on screen, never in the background;
  - names the host, user and command in that line, so a window without that line is not haetty's;
  - shows a count of the day's unlocks on the settings panel, so a use the person did not make shows there.
  The person's rule of thumb: type the PIN only when haetty's line asks.
- **D10, final recommendation: a screen lock does not end the day's check.** The list is for work that goes on while
  the person is away, and a locked screen cannot show the line anyway. A sleep, a sign-out, the end of the window
  process, 04:00 and "forget" still end it (§22.4).

**For the implementation** (KC1), from this: haetty's window passes its own top-level `HWND` to every WebAuthn call
(never a console window, which may be a hidden ConPTY one). It makes the call off the thread that runs the window's
event loop, gives each call a cancellation id, and cancels it when the line of §22.8 is dismissed or after the
wait of D7. A call from `haetty sudo` or any command line goes through the window; the command line never calls
WebAuthn itself.

**The implementation stages** (KC1 approved, built on `windows/2026-12-26-keychain-kc1` and on `main`, see
[history/2026-12-27-windows-kc1.md](../history/2026-12-27-windows-kc1.md). Its rows sit in the Advanced group, and its
pictures wait for the person's look. KC2 was approved on 2026-12-27, written on
`windows/2026-12-27-keychain-kc2` and is on `main`: the protocol message, the role check, the command line, the daemon's passing, the
line on the screen, the notice row for a request a window refuses and the request to the key. Its second part, approved the same day, binds an item to its host's
key and makes the connection of a run (§22.4, §22.6). The run stays closed in a shipped build until its own commit
(§22.4, "The state of the run"); see [history/2026-12-27-windows-kc2.md](../history/2026-12-27-windows-kc2.md). KC3
and later stages each need the person's go):

| Stage | What | Protected areas it changes | The person approves | Tests |
|---|---|---|---|---|
| KC1 | the store on Windows: the YubiKey's `hmac-secret` (PIN kind) unwraps a data key, items in one encrypted file, the settings panel makes the store, adds and removes items; nothing is filled yet | the texts of §22.9 (NORTH-STAR, CLAUDE.md, STAGES, RULES), new files into `tools/protected-paths`, the settings panel's lines (DESIGN §2) | the exception texts in their own words, the "protected area, approved" commit, the frames | unit tests with a fake authenticator (no real key), the path test, a person's check with one test item |
| KC2 | `haetty sudo`: the request, the line, the runner with the prompt and the two marks, the 2-minute refusal | the protocol (`SudoRequest`, a new versioned message), the IPC role checks in `roles.rs`, the line (DESIGN §2) | the protected-area phrase for `roles.rs` and the protocol, the frames | unit tests of every role and the bridge, the fake sudo, a quiet window test, a person's check on a test host account |
| KC2, second part | before the run opens, on Windows: the store file's version 2 with the sealed host key, binding in the settings panel, the run's own ssh arguments and pin file, the refusal rule | `keychain/` and `sudo/` (protected paths since 2026-12-27), the settings panel's lines and the line's `:PORT` (DESIGN §2) | the panel's sentences, the refusals, the protected-area phrase in each commit, opening the run | fakes only: a version 1 file fixed as bytes, a host with another key, the hold on the pin file, `ssh -G`, a native program that records its arguments |
| KC3 | the list and the day's check (D3, D9, D10) | the settings panel's list editor (DESIGN §2), the list files into `tools/protected-paths` | the frames, the refused-registration list of §22.4 | unit tests of the check, the 04:00 end, a changed file, the events |
| KC4 | ssh login and passphrase fills at haetty's own ssh | the remote tab's hint line (design/01 §2, protected), `bridges.rs` | "DESIGN §2 change, approved" with frames | the fake ssh, the allow-list matcher, the path test |
| KC5 | the `ssh-add -c` helper, for storing off | the reserved line (DESIGN §2) | the frames | unit tests, a fake agent |
| KC6 | Linux with a security key (libfido2 or a CTAP2 client) | the dependency (RULES 6, the size report) | the dependency and its size | the same tests on Linux, a person's check |
| KC7 | a Mac (D4) | the signed bundle | D4 | — |

**KC1 in detail**, for the person's go:

- New files:
  - `crates/haetty-gui/src/keychain/` with the store format, the AEAD and the key derivation;
  - an authenticator trait with a fake for tests and `webauthn.dll` on Windows;
  - the settings panel's store items.
  - `docs/code/haetty-gui.md` gets a keychain section.
- Changed files:
  - the settings panel (`app_settings.rs` and its view);
  - `crates/haetty-gui/Cargo.toml`;
  - `tools/protected-paths`, which lists the keychain files;
  - the texts of §22.9.
  - The protocol, `roles.rs`, `report.rs` and the injected settings do not change in KC1.
- Protected areas: the §22.9 texts (NORTH-STAR and CLAUDE.md credential lines, RULES); the settings panel's new
  lines (DESIGN §2, with frames); `tools/protected-paths`. Each goes in a commit of its own, marked "protected area,
  approved".
- Dependencies, no new crate in the lock:
  - `windows-sys` 0.59 (already used) gains the feature `Win32_Networking_WindowsWebServices`. Its 0.59 bindings
    have the version-6 assertion options and `pHmacSecretSaltValues`, checked in the crate's source.
  - `ring` (already in the lock through `rustls` in `haetty-update`) becomes a direct dependency of `haetty-gui`, for
    AES-256-GCM and HKDF-SHA-256.
  - The stripped size change of `haetty.exe` is measured and reported.
- On Linux and the Mac, KC1 shows the store as not available (the fallback until KC6 and KC7). A test covers that.
- Tests:
  - unit tests with the fake authenticator: the store round trip, a wrong key, a changed file, the path rules, no
    value in a log or an event;
  - a Windows test that only checks the window `HWND` handling and a cancel (no key needed; it runs quiet);
  - the person's check with one test item and the YubiKey, using a test credential made for it (never a real
    password).

Common to all stages:

- the window passes its own `HWND` and calls WebAuthn off its event-loop thread;
- no value, length, prompt or command words in a log;
- tests never touch a real key, store or host;
- the Windows checks run quiet, on their own desktop.

## Sources (read 2026-12-26)

- [W1] Microsoft, "Windows Hello" (Windows apps): https://learn.microsoft.com/en-us/windows/apps/develop/security/windows-hello
- [W2] Microsoft, `KeyCredentialManager` and `KeyCredential`:
  https://learn.microsoft.com/en-us/uwp/api/windows.security.credentials.keycredentialmanager,
  https://learn.microsoft.com/en-us/uwp/api/windows.security.credentials.keycredential
- [W3] Microsoft Q&A, "What is the security boundary of Windows Hello KeyCredentialManager credentials for desktop
  apps?" (community and AI answers, not documentation):
  https://learn.microsoft.com/en-us/answers/questions/5912130/what-is-the-security-boundary-of-windows-hello-key
- [W4] Microsoft, "Sudo for Windows": https://learn.microsoft.com/en-us/windows/advanced-settings/sudo/
- [M1] Apple, TN3137 "On Mac keychain APIs and implementations":
  https://developer.apple.com/documentation/technotes/tn3137-on-mac-keychains
- [M2] Apple, "Accessing keychain items with Face ID or Touch ID":
  https://developer.apple.com/documentation/localauthentication/accessing-keychain-items-with-face-id-or-touch-id
- [L1] systemd-creds(1) and systemd-cryptenroll(1): https://man.archlinux.org/man/systemd-creds.1.en,
  https://man.archlinux.org/man/systemd-cryptenroll.1
- [L2] Yubico, PIV extensions (touch and PIN policies): https://developers.yubico.com/PIV/Introduction/Yubico_extensions.html
- [L3] Yubico, fido2-assert(1) (`hmac-secret`): https://developers.yubico.com/libfido2/Manuals/fido2-assert.html
- [L4] OpenBSD, ssh-keygen(1) (FIDO keys, `verify-required`, `no-touch-required`): https://man.openbsd.org/ssh-keygen
- [L5] Linux kernel, Yama: https://www.kernel.org/doc/html/latest/admin-guide/LSM/Yama.html
- [W5] Microsoft, `webauthn.h`: https://raw.githubusercontent.com/microsoft/webauthn/master/webauthn.h
- [R4] pam_ssh_agent_auth(8): https://manpages.debian.org/testing/libpam-ssh-agent-auth/pam_ssh_agent_auth.8;
  pam-u2f: https://developers.yubico.com/pam-u2f/; sudo(8): https://www.sudo.ws/docs/man/sudo.man/

Read 2026-12-27, for §22.4's connection and R8 (OpenBSD's current pages; Windows' ssh is 9.5p2):

- [S1] ssh(1): https://man.openbsd.org/ssh ("If set to "none", no configuration files will be read.")
- [S2] ssh_config(5): https://man.openbsd.org/ssh_config (`StrictHostKeyChecking`: "ssh will never automatically add
  host keys to the ~/.ssh/known_hosts file, and refuses to connect to hosts whose host key has changed";
  `ControlPath`: "the string none to disable connection sharing"; `ProxyCommand`: "Setting the command to none
  disables this option entirely."; `ProxyJump`: "configuration for the destination host … is not generally applied
  to jump hosts"). Not stated there: whether `GlobalKnownHostsFile` takes `none`.
- [S3] sshd(8): https://man.openbsd.org/sshd ("All commands are run under the user's login shell as specified in the
  system password database"; `~/.ssh/rc`: "sh(1) runs it after reading the environment files but before starting the
  user's shell or command"; `command="…"`: "The command supplied by the user (if any) is ignored."; "SSH_KNOWN_HOSTS
  FILE FORMAT")
- [S4] sshd_config(5): https://man.openbsd.org/sshd_config (`PermitUserRC`: "The default is yes.";
  `PermitUserEnvironment`: "The default is no.")
- [S5] The zsh manual, 5.1 "Startup/Shutdown Files": https://zsh.sourceforge.io/Doc/Release/Files.html (`.zshenv` is
  read by every instance)
