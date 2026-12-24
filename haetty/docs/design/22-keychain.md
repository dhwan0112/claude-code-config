# 22. Passwords for sudo and ssh used indirectly (design only, a draft)

**A draft proposal, nothing decided.** Waiting item 23 stays open, and its three answers are unchanged: (1) keep the rule
as it stands, (2) the narrower way that stores no secret, (3) open an exception. Nothing here is built, and no stage is
written into STAGES. NORTH-STAR "No credentials handled", CLAUDE.md, STAGES "Never changed", DESIGN §2 and `roles.rs`
are not changed by this document.

The draft was asked for in another session's note of 2026-12-24 (waiting 23, "sudo and ssh, documents only"). That note
also sets two conditions; they are the note's words, not yet the person's, and the person confirms or changes them
with the decision (§22.10, Q1):

- C1: every use of a sudo password is confirmed by the person at that moment;
- C2: Claude (a Claude Code tab, a worker, any agent) never sees the value and never makes it be used on its own.

Written on the Windows PC, branch `windows/2026-12-24-keychain` from `main` `728a741`. Facts about the code are from
the documents named in each place; no code was read for secrets, no keychain, ssh configuration or key was opened, and
the operating-system facts in §22.6 were not checked on any machine.

## 22.1 What exists

| Part | Today | Where |
|---|---|---|
| The rule | "No credentials handled: no Claude tokens, no SSH keys, passwords or passphrases." Also CLAUDE.md "Credentials", STAGES "Never changed", RULES row 10 | NORTH-STAR "Conditions that stay"; the full list in the review's table, `history/2026-12-21-architecture-proposal-review.md` "Every standing text it would change" |
| An ssh question | ssh gets a terminal of its own and no display; the remote tab's hint line shows `HOST: <ssh's question>`; what the person types goes to ssh only, never shown or kept | design/01 §2 (protected); `docs/code/haetty-gui.md` (`bridges.rs`) |
| `SSH_ASKPASS` | not used by haetty; tests unset it with `SSH_ASKPASS_REQUIRE` and `DISPLAY` | the review, "How a passphrase or password question reaches the person today" |
| sudo | nothing special: in a local tab sudo reads the tab's terminal like any program | — |
| Origin | every input message carries `Human` (from an OS input event) or `Program`; while a Claude Code permission question is open, `Program` input is refused (the input hold) | design/02 §3.7; `docs/code/haetty-daemon.md` (`roles.rs`, protected) |
| Roles | Control, Observe, Report, Task; Observe never types, Task only `CreateHeld` and `Sync`, both refused through a bridge or the tailnet | `docs/code/haetty-daemon.md` (`roles.rs`) |
| Not a boundary | "Any process of that user can open the socket … and claim any role and any origin; … against the user's own processes there is none." | design/02 §3.7 |
| Not logged | typed or shown text, prompts, file contents, selected text, task command lines; user text travels as `Secret`, whose `Debug` shows only its size | CLAUDE.md; `docs/code/haetty-proto.md` |
| Login once | decision 16 (ii): haetty's own `ControlMaster` per host, started by the person in a tab, `-O check` and `BatchMode` before each read; decided 2026-12-05, not built | design/14, decision 16; §14.13.3 |

The row "Not a boundary" decides most of this draft. Claude Code's commands run as the same user as haetty. Whatever
haetty can read, a command Claude runs can read too: the socket, the keychain, an environment variable, a file. It can
also read, on Windows, another process's memory of the same user. C2 therefore cannot rest on haetty's roles. It holds
only where the value is in no place a program of that user reaches, or where the operating system or a device asks the
person at each use.

## 22.2 Threat model

| Who | What it can do | What stops it |
|---|---|---|
| Claude Code in a tab, a worker, a tool it runs (same user) | run any command; open haetty's socket with any role and origin; read the user's files and environment; call the keychain's own tools (`secret-tool`, a PowerShell `CredRead`) | nothing in haetty; only a value that is not stored, or a store that asks the person at each use (§22.5) |
| Such a program, through haetty | send `Write` or `Key` with `Origin::Human`; start `ssh` or `sudo -A` and wait for a helper to answer | per design: no IPC message returns a value, no helper is set in any tab's environment, a fill happens only on a key event of the window (§22.4) — cooperative, like every role |
| A remote party (bridge, tailnet, MCP, `haetty send`) | send messages through the roles they are given | the role checks: no remote message can start a fill (§22.4) |
| A wrong guess about the prompt | a password typed into an OTP, a host-key or a passphrase question, or into a program that shows it | an allow-list of prompts, the foreground program and the terminal's echo (§22.7), one fill per prompt |
| Another user of the machine | open the socket | the socket's permissions (unchanged) |
| The person's own mistake (Enter pressed ahead) | confirm a fill that was not looked at | a key that is not Enter, and a key pressed before the confirmation was on screen does not count (§22.8) |

Out of scope: a program of the same user that reads another process's memory (ptrace on Linux is limited by Yama's
default to descendants, Windows lets a same-user process read another's memory), a compromised operating system, and a
keylogger. No design that holds the value in a process of the user is proof against the first one; the designs below
shorten the time the value is held.

## 22.3 The options for sudo and ssh

Item 23's three answers, mapped onto the two cases. Each cell says what the person does and what C1 and C2 become.

| | (1) keep the rule | (2) store nothing in haetty | (3) open an exception: haetty stores and fills |
|---|---|---|---|
| ssh, password host | the person types at the hint line each time; their own `ControlMaster` in `~/.ssh/config` makes it once per host | decision 16 (ii) pulled forward: haetty's own master per host, started by the person in a tab, then reused; C2 holds (nothing stored) | a stored password filled on the person's key at ssh's prompt (§22.4); C2 holds only as "haetty offers no path" (§22.1) |
| ssh, key with a passphrase | `ssh-agent`, the person's `ssh-add` | the same, plus a confirm-only helper for `ssh-add -c` (§22.5): the agent asks the person in haetty's window at each use and the helper returns yes or no, never a secret | a stored passphrase filled the same way; adds nothing over the agent |
| ssh, OTP host | the person types each code | the master of (2) keeps one login for the day | never filled (§22.7) |
| sudo, Linux | the person types; sudo's own timestamp keeps it for a while | a per-use device: `pam_u2f` (a security key's touch) or `pam_fprintd` (a fingerprint), the person's own system settings; haetty changes nothing | a stored password filled on the person's key at sudo's prompt in a shell tab the person started; C1 holds by the key; C2 as in the cell above |
| sudo, Windows | Windows' own `sudo` asks through UAC on the secure desktop, with no password typed into the terminal | the same: nothing to fill | nothing to fill: the secure desktop is out of reach of programs by design, and haetty does not reach into it |
| What changes | nothing | haetty's ssh commands get `-o` options (already granted for job reads by decision 16); the helper of §22.5 | the "never" sentences, DESIGN §2, the input rules, `roles.rs` (§22.9) |

## 22.4 Option (3) in detail: a fill on the person's key

If the person opens an exception, this is the narrowest form found. It is a proposal for the decision, not a choice.

1. **Store.** One item per kind, host and user (`sudo` on this machine, or `ssh` to `HOST` as `USER`) in the
   operating system's store (§22.6). Items are added and removed only in the settings panel's own entry field, from the
   person's keys. No CLI command and no IPC message adds, reads or prints a value. `haetty creds` would only list
   the items' names and remove one by name.
2. **Who reads it.** Only the window process. It reads an item after the person's confirming key (§22.8) and drops it
   right after the write. The daemon never keeps a value: it passes one `Write` to one session's terminal, as `Secret`,
   and logs none of it.
3. **Where it goes.** Only into the terminal of the tab the person is looking at. No `SSH_ASKPASS`, `SUDO_ASKPASS` or
   similar variable is set in any tab, so a program in the tab has no helper to call. A command run by Claude Code has
   no terminal of the tab, so sudo or ssh started by it cannot reach a fill.
4. **When it is offered.** All of these at once, checked by the daemon, which owns the terminals:
   - the tab is a plain shell tab or a remote tab's ssh line. It is not a Claude Code tab, not a worker's tab, and not
     a tab a program made (`Origin::Program` start);
   - the terminal's foreground program is the system's `sudo` or `ssh`, judged by the operating system's view of the
     process and not by the screen (Linux: the foreground process group's executable; Windows: the console's process
     list and the image path);
   - on Linux the terminal's echo is off (sudo and ssh turn it off for a password); on Windows the echo state of a
     ConPTY is not readable from outside, so the image check stands alone (Q7);
   - the last line matches the allow-list of §22.7;
   - for ssh, the host-key question was not on this line: a yes/no question is never answered, and a changed host key
     stops the connection as now.
5. **Once.** One fill per prompt. If the same program asks again (a wrong or changed password), the line says the stored
   one was refused and the person types; nothing is filled again until the program ends. This keeps a wrong value from
   locking an account.
6. **Remote tabs.** For a remote tab, the value goes only to the local ssh of the bridge's line. A sudo prompt inside a
   remote tab would carry the value over the bridge to another machine's terminal. That is not in this draft (Q4).

## 22.5 Ways that keep the value out of haetty (option (2) and the person's own settings)

- **Login once per host** (decision 16 (ii)): the person logs in once in a tab; later bridges and reads reuse the master
  with `-O check` and `BatchMode`, and never log in on their own. This covers password and OTP hosts for a day, and
  stores nothing.
- **The agent asks at each use** (`ssh-add -c`): OpenSSH's agent then asks for a confirmation through its askpass
  program each time a key is used. haetty could provide a confirm-only helper. It shows `ssh-agent: use key NAME for
  HOST? y / n` on the window's reserved line and answers yes only on the person's `y`. It never sees a passphrase. A
  program that calls the helper itself gains nothing, because the answer is yes or no, and only the agent acts on
  it. The helper is set only in the agent's environment, which the person starts; no tab gets it.
- **A device at each use:** a FIDO key for ssh (`ed25519-sk`: a touch per use) and `pam_u2f` or a fingerprint for sudo.
  They are the person's own system settings; haetty only documents them. No program can touch the key.
- **Windows sudo:** UAC's consent on the secure desktop.

These are the only ways found in which C2 holds as a boundary and not as a promise.

## 22.6 The stores, as design facts

Not checked on any machine; to be read in each system's documentation before a stage.

| | Windows | Linux |
|---|---|---|
| Store | Credential Manager, a generic credential (`CredWriteW`, `CredReadW`, `CredDeleteW` in `advapi32`, reachable through `windows-sys`, already in the tree); encrypted with DPAPI under the user's logon | Secret Service over D-Bus (`org.freedesktop.secrets`: GNOME Keyring, KWallet); needs a session bus and an unlocked collection, often missing on a server or over ssh. Or the kernel keyring (`keyctl`, the user or session keyring): system calls only, in memory, gone at reboot |
| Who can read an item | any process of the same user, without a prompt | Secret Service: any process of the same session once the collection is unlocked; kernel keyring: processes with the key's permissions, usually the same user |
| A prompt at each use | not for a generic credential; Windows Hello can guard a key with the person's PIN or face at each use (`KeyCredentialManager`, or NCrypt with a UI policy), which could wrap the stored value | no common one; a collection can be locked again, which prompts on the next unlock, not at each use |
| Size and dependencies | none new | Secret Service needs a D-Bus client (RULES 6, the size report; "Rust only at run time"); the kernel keyring needs none |

Whatever the store, any program of the user can read it unless the store asks the person at each use. Only the Windows
Hello wrap above does that, and it exists on Windows only. A platform-only feature needs a counterpart or a written
fallback on the other platform (CLAUDE.md "Judgement"). On Linux the fallback would be (2).

## 22.7 How the prompt is told

An allow-list, never a deny-list. Anything that does not match is not offered.

| Program | Offered for | Never offered for |
|---|---|---|
| sudo | sudo's default prompt in the English locale, `[sudo] password for USER: `, with `USER` the tab's user | a changed `passprompt`, a translated prompt, `sudo -S` (reads a pipe), any prompt after a refusal |
| ssh | `USER@HOST's password: `, the keyboard-interactive `(USER@HOST) Password: ` and `Password: `, with `HOST` the tab's host | `Enter passphrase for key …` under option (3) (the agent covers keys; Q6); any line with `code`, `OTP`, `token`, `verification`, `Duo` or another word; every `yes/no` question; any prompt after a refusal |

A program can print a line that looks like a prompt. The checks of §22.4 point 4 (the foreground program, the echo and
the tab) make printing it alone useless. The matcher is a pure function with its own unit tests.

## 22.8 The confirmation at each use

A DESIGN §2 change, so it needs the person's approval and new reference frames; the text below is a draft.

- The window's reserved line, while that tab is active and the window has focus:
  `sudo asks for USER's password · y fills the stored one · Esc: type it yourself` (ssh: `HOST asks for USER's
  password · …`).
- `y`, not Enter: an Enter typed ahead for the command line must not confirm. A key that was pressed before the line
  had been on screen for half a second does not count.
- Every fill needs its own `y`: no "remember for this session", no fill without the line, no fill in a window without
  focus, no fill from the palette, a script, a restored tab set or any `Origin::Program` source.
- After the fill, the line says `filled` dim until the prompt goes. After a refusal it says `the stored password was
  refused · type it`.
- The remote tab's hint line `HOST: <ssh's question>` (design/01 §2) gains the same choice. That line is protected too.

## 22.9 What an implementation would touch, and the approvals

| Area | Why | Approval |
|---|---|---|
| NORTH-STAR "Conditions that stay", CLAUDE.md "Credentials", STAGES "Never changed", a new RULES row | option (3) stores passwords | the person's explicit exception with its scope, in their own words (all three), before any code |
| DESIGN §2 (design/01): the reserved line of §22.8, the remote tab's hint line | new text on screen | "DESIGN §2 change, approved", with frames |
| The input rules and `Origin::Human` (`roles.rs`) | a fill is a new kind of person's input that is not a key the program sees as typed | the protected-area phrase (RULES #176) |
| The IPC role checks (`roles.rs`) | the fill's `Write` and its refusals for Observe, Task, Report, a bridge and the tailnet | the same |
| `tools/protected-paths` | if a new file holds the fill decision | the same |
| `scripts/e2e/*`'s isolation | `SSH_ASKPASS` and the new helper unset; a test store in `HAETTY_TEST_TMP` | none (tests), reviewed with the stage |
| Dependencies (RULES 6) | a D-Bus client on Linux for Secret Service | the size report |

Option (2) touches less. The `-o` options already granted by decision 16, and the confirm-only helper, need no change
to any "never" sentence. Its line on the reserved line is a DESIGN §2 change.

## 22.10 What must never be logged, and the tests a stage would need

Never logged or recorded, anywhere (event log, crash text, a `Debug` print, the screen snapshot, `haetty events`, a
reference frame, a test's output):

- the value;
- its length;
- the prompt's text (it is shown text);
- the item's user name.

An event line may carry only `cred_fill` with the kind (`sudo`, `ssh`) and the outcome (`filled`, `refused`,
`not_offered`, `timed_out`). The value lives in a type without `Debug` or `Display`, cleared after the write, and is
never put on the clipboard.

Tests a later stage would need. Every one runs in `HAETTY_TEST_TMP`, with a fake `sudo` and a fake `ssh` (a test
program that turns echo off and prints the prompt) and a test store. Never a real sudo, a real host or the real
keychain.

- **Unit tests:**
  - the prompt matcher's allow-list, every row of §22.7 both ways;
  - one fill per prompt, and the lock after a refusal;
  - not offered when the foreground program is not the fake sudo or ssh, when echo is on, in a Claude Code tab, in
    a worker's tab, or with no focus;
  - refused from `Origin::Program`, from Observe, Task and Report, through a bridge and through the tailnet;
  - no reply type of the protocol carries a stored value;
  - the half-second rule and `y` against Enter.
- **The log test:** a fake secret appears in no log, event, crash message or frame (the pattern of the review's line on
  fake secrets in logs).
- **The environment test:** no tab's environment has `SSH_ASKPASS`, `SUDO_ASKPASS` or the helper's path.
- **A window test per platform:** the fill into the fake program, on its own desktop (Windows `HAETTY_E2E_QUIET=1`), and
  frames for the lines of §22.8.
- **Later:** a check by the person with the real store and a real host, one item, removed afterwards.

## 22.11 For the person to decide

- Q1. The conditions C1 (sudo confirmed by you at each use) and C2 (Claude never sees or uses the value on its own):
  are they yours, as worded?
- Q2. Item 23's answer, (1), (2) or (3); unchanged by this draft.
- Q3. If (3): is a store that any program of your login can read acceptable (Credential Manager, Secret Service, the
  kernel keyring), knowing C2 then holds only as "haetty offers no path"? Or only a store that asks you at each use
  (Windows Hello), with Linux left at (2)?
- Q4. sudo inside a remote tab (the value would cross the bridge to the other machine): in scope or not?
- Q5. The confirm-only helper for `ssh-add -c` (§22.5): wanted as a small stage under (2), with its line on the
  reserved line as a DESIGN §2 change?
- Q6. Key passphrases under (3): left to the agent (as drafted) or filled too?
- Q7. Windows: the ConPTY echo state cannot be read, so the fill there rests on the foreground image and the prompt.
  Is that enough, or is Windows left at (1) and (2) for ssh?
- Q8. The confirming key: `y` with the half-second rule (as drafted), or another key?
- Q9. Windows' own sudo (UAC): left as the operating system's, with nothing filled (as drafted)?

Follows: the answers go into a decision record. (2) can then become a stage of its own. (3) needs the texts and approvals
of §22.9 written first.
