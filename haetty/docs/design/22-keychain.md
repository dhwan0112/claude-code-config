# 22. Passwords for sudo and ssh used indirectly (design only)

**A design, not built.** The person answered the draft's questions on 2026-12-26 (§22.11), and the follow-up points D1–D7
the same evening (§22.12). The design follows those answers. Nothing is built and no stage is written into STAGES. NORTH-STAR "No credentials handled", CLAUDE.md, STAGES
"Never changed", DESIGN §2 and `roles.rs` are not changed by this document. §22.9 lists the changes they would need,
as proposals for the person to approve.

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
| Roles | Control, Observe, Report, Task; Observe never types, Task only `CreateHeld` and `Sync`, both refused through a bridge or the tailnet | `docs/code/haetty-daemon.md` (`roles.rs`) |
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
| Claude Code on kramers or pauli (same user there) | the same there; read the remote user's processes where `ptrace_scope` allows | the value goes only from the Windows PC's ssh into the remote `sudo`'s standard input; it is never in a file, variable or helper on that machine (R3) |
| A remote party (bridge, tailnet, MCP, `haetty send`) | send messages through the roles it is given | a request only asks; it is shown, never filled without the person (§22.4) |
| A wrong guess about the prompt | a password typed into an OTP, a host-key or a passphrase question | haetty fills only processes it started, at the prompt it set itself (sudo) or on an allow-listed line of its own ssh (§22.7) |
| A program that makes a security-key or Hello window appear | have the person approve a gesture meant for something else | haetty's own line shows what is being confirmed, just before the window; a window without that line is not haetty's (R1, R6) |
| Another user of the machine | open the socket | the socket's permissions (unchanged) |
| The person's own mistake | confirm a command that was not read | the full command on the line; `y` never Enter, and a key pressed in the first half second does not count (§22.8) |

Out of scope, as before: a compromised operating system, a keylogger, and a same-user program reading the window
process's memory while it holds a value. The design keeps that time to one write.

## 22.4 sudo: Claude asks, the person confirms, haetty runs

The way answer 1 ("Claude can run sudo indirectly") and Q7 ("only sudo that haetty started") hold together. The
mechanism is this document's design; the one-gesture-per-command flow inside it is the relaying session's **proposal**.

1. **The request.** A program, Claude included, runs `haetty sudo [--host HOST] -- COMMAND WORDS…` in a tab or on a
   host reached by a bridge. The command sends one `SudoRequest { host, words, cwd }` to the daemon, which passes it to
   the window. The request carries no password and gets none back. Its answer is the command's output and exit code.
2. **The line.** The window shows, on the reserved line of the tab that asked:
   `sudo on HOST as USER: COMMAND WORDS · touch the key to run · Esc: refuse`. The words are shown exactly as they will run,
   quoted where needed, never cut short. A long command opens a two-line form; it is never shortened to an ellipsis.
3. **The gesture.** The person confirms with the YubiKey in Windows' own window (Windows, the default; Hello as well
   only after KC0), Touch ID (a Mac) or `y` (§22.8). **Proposal:** with a key or Hello there is no `y` as well, one
   gesture per command.
4. **The run.** After the gesture, the window opens the stored item and starts the command itself:
   - on another host, `ssh HOST sudo -S -k -p MARK -- WORDS…` through the bridge's master connection, each word quoted
     for the remote shell;
   - on the local machine, if it is Linux or a Mac, `sudo -S -k -p MARK -- WORDS…`.
   `MARK` is a fixed prompt that only haetty uses, such as `haetty-sudo:`. The window waits for exactly `MARK` on the
   process's standard error and only then writes the password and a newline to its standard input. If `MARK` does not
   come (a `NOPASSWD` rule, a cached timestamp, another prompt), nothing is written and the input is closed.
   `-k` makes sudo ignore cached credentials. The sudo manual: "`sudo` will prompt for a password (if one is required by
   the security policy) and will not update the user's cached credentials".
   After the write, haetty closes the command's standard input, and the output goes back to the request.
5. **Once.** A second `MARK` means the password was refused. The window then writes nothing more, stops the process and
   says `the stored password was refused`. A wrong value cannot lock the account.
6. **The value's path.** Window process → its own `ssh` child → the network → the remote `sudo`. No helper is set, no
   variable carries it, no file holds it, and the requesting program is not on the path. On the remote machine, only
   `sshd`'s session process and `sudo` see it.
7. **Without the person.** A request waits for 2 minutes on the line, then is refused (D7, decided). A request from a
   window without focus waits until the window has focus; it is never confirmed unseen.

Points the sudo manual did not settle, read 2026-12-26: whether `-S` reads standard input when credentials are cached
and `-k` is missing, and whether an empty `-p ''` prints nothing. The design does not rely on either. `-k` is always
given, and a password is written only after the exact `MARK`.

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
  needed once per host and day, not per read.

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

## 22.7 Which prompts are filled

An allow-list, and only in processes haetty started (Q7):

| Program | Filled at | Never filled |
|---|---|---|
| sudo (§22.4) | the fixed `MARK` on standard error, once | anything else; a second `MARK` |
| ssh login (§22.5) | `USER@HOST's password: `, the keyboard-interactive `(USER@HOST) Password: ` and `Password: `, with `HOST` and `USER` those haetty connected with | any line with `code`, `OTP`, `token`, `verification`, `Duo` or another word; every `yes/no` question; any prompt after a refusal |
| ssh key | `Enter passphrase for key 'PATH': ` with `PATH` a key the item names | another key's path |

There is no fill into a tab's own terminal for a sudo or ssh the person or a program typed. The first draft's checks of
the foreground program and the echo (with Windows' unreadable ConPTY echo, the old Q7) are no longer needed. The
matcher is a pure function with its own unit tests.

## 22.8 The confirmation

A DESIGN §2 change, so it needs the person's approval and new reference frames; the text below is a draft.

- The line of §22.4 or §22.5 shows what is confirmed before any gesture: the host, the user and the whole command, or
  the ssh question.
- On Windows, the YubiKey's touch and PIN in Windows' own window are the confirmation (Hello as well only after KC0;
  Touch ID on a Mac). **Proposal:** no `y` as well. The documents do not say that Windows Hello's prompt shows what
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
| The protocol | `SudoRequest` and its answer (output, exit code, `refused`), a new versioned message | the schema version rule |
| `tools/protected-paths` | the new files holding the store and the fill | the protected-area phrase |
| Dependencies | WinRT `KeyCredentialManager` through `windows-sys` or the `windows` crate; libfido2 or a CTAP2 client on Linux later | the size report (RULES 6) |

## 22.10 What must never be logged, and the tests

Never logged or recorded anywhere: the value; its length; ssh's or sudo's prompt text; the item's user name. "Anywhere"
covers the event log, crash text, a `Debug` print, the screen snapshot, `haetty events`, a frame and a test's output.

The command of a sudo request is shown text and a task command line, so it is not logged either. An event says only
`sudo_request` with the host and the outcome (`ran`, `refused`, `timed_out`, `password_refused`), and
`cred_fill` with the kind and the outcome. The value lives in a type without `Debug` or `Display`, cleared after the
write, never on the clipboard.

Tests a stage would need, all in `HAETTY_TEST_TMP`. They use a fake `sudo` (prints `MARK`, reads one line, checks it),
a fake `ssh` and a test store with a test gesture. Never a real sudo, host, Hello key or keychain.

- **Unit tests:**
  - the matcher, every row of §22.7 both ways;
  - nothing written before `MARK`, and nothing after a second one;
  - nothing written when `MARK` never comes;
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
- **R3. On the remote host,** the value passes through `sshd`'s session process of that user. Where `ptrace_scope` is 0,
  a program of that user there could read it. Yama mode 1 allows only an ancestor to attach ("only its descendants")
  [L5]. Claude's shell is not an ancestor of `sshd`'s session process.
- **R4. `y` alone protects nothing against a program;** that is why storing is off on Linux without a security key.
- **R5. The window holds the value for one write.** A same-user program reading that memory at that moment is out of
  scope (§22.3).
- **R6. The YubiKey's credential id is not secret.** A program of the login that has it can raise Windows' security-key
  window itself and, if the person touches and types the PIN there, get the data key. Mitigation: haetty's line comes
  first, and a security-key window without it is not haetty's. KC0's step B5 checks that no value comes without the
  touch.
- **R7. The list key stays in the window's memory for the day** (§22.4). A program that reads that memory can forge a
  list until the day ends. This is the price of one touch a day, which the person chose (D9).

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

**The implementation stages** (KC1 approved and built on `windows/2026-12-26-keychain-kc1`, see
[history/2026-12-27-windows-kc1.md](../history/2026-12-27-windows-kc1.md). Its rows sit in the Advanced group, and its
pictures wait for the person's look. KC2 and later stages each need the person's go):

| Stage | What | Protected areas it changes | The person approves | Tests |
|---|---|---|---|---|
| KC1 | the store on Windows: the YubiKey's `hmac-secret` (PIN kind) unwraps a data key, items in one encrypted file, the settings panel makes the store, adds and removes items; nothing is filled yet | the texts of §22.9 (NORTH-STAR, CLAUDE.md, STAGES, RULES), new files into `tools/protected-paths`, the settings panel's lines (DESIGN §2) | the exception texts in their own words, the "protected area, approved" commit, the frames | unit tests with a fake authenticator (no real key), the path test, a person's check with one test item |
| KC2 | `haetty sudo`: the request, the line, the runner with `MARK`, the 2-minute refusal | the protocol (`SudoRequest`, a new versioned message), the IPC role checks in `roles.rs`, the line (DESIGN §2) | the protected-area phrase for `roles.rs` and the protocol, the frames | unit tests of every role and the bridge, the fake sudo, a quiet window test, a person's check on a test host account |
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
