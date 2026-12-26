# 22. Passwords for sudo and ssh used indirectly (design only)

**A design, not built.** The person answered the draft's questions on 2026-12-26 (§22.11). The design now follows those
answers. Nothing is built and no stage is written into STAGES. NORTH-STAR "No credentials handled", CLAUDE.md, STAGES
"Never changed", DESIGN §2 and `roles.rs` are not changed by this document. §22.9 lists the changes they would need,
as proposals for the person to approve.

Written on the Windows PC, branch `windows/2026-12-24-keychain`; first drafted 2026-12-24 for waiting item 23, rewritten
2026-12-26 after the answers. The facts about the code come from the documents named in each place. No keychain, ssh
configuration or key was opened, and nothing was installed. The operating-system facts in §22.6 come from the official
documents cited there, were read on 2026-12-26 and were not tried on any machine.

Three kinds of text are kept apart:

- **The person's answer**: decided, quoted in §22.11.
- **Approved as relayed**: the person approved Q4, Q5 and Q7 with "4,5, 7 승인", relayed without the message it
  answered. The wording here is the relaying session's. The person confirms it (§22.12, D1).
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
- The store opens only with the person's gesture: Windows Hello or the keychain now, a security key (YubiKey) later
  (answer 3; §22.5, §22.6).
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
| Claude Code in a tab, a worker, a tool it runs (same user, the Windows PC) | run any command; open haetty's socket with any role and origin; read the user's files and environment; call the store's own interface | the store gives out the value only after a gesture of the person in the operating system (§22.6); unverified on Windows (§22.6, R1) |
| Such a program, asking haetty | send a sudo request (§22.4) | the person sees the whole command and confirms; haetty runs exactly that command; the value never returns to the asker |
| Claude Code on kramers or pauli (same user there) | the same there; read the remote user's processes where `ptrace_scope` allows | the value goes only from the Windows PC's ssh into the remote `sudo`'s standard input; it is never in a file, variable or helper on that machine (R3) |
| A remote party (bridge, tailnet, MCP, `haetty send`) | send messages through the roles it is given | a request only asks; it is shown, never filled without the person (§22.4) |
| A wrong guess about the prompt | a password typed into an OTP, a host-key or a passphrase question | haetty fills only processes it started, at the prompt it set itself (sudo) or on an allow-listed line of its own ssh (§22.7) |
| A program that makes a Hello prompt appear | have the person approve a gesture meant for something else | haetty's own line shows what is being confirmed, just before Hello; a Hello prompt without that line is not haetty's (R1) |
| Another user of the machine | open the socket | the socket's permissions (unchanged) |
| The person's own mistake | confirm a command that was not read | the full command on the line; `y` never Enter, and a key pressed in the first half second does not count (§22.8) |

Out of scope, as before: a compromised operating system, a keylogger, and a same-user program reading the window
process's memory while it holds a value. The design keeps that time to one write.

## 22.4 sudo: Claude asks, the person confirms, haetty runs

The way answer 1 ("Claude can run sudo indirectly") and Q7 ("only sudo that haetty started") hold together. The
mechanism is this document's design; the one-Hello-per-command flow inside it is the relaying session's **proposal**.

1. **The request.** A program, Claude included, runs `haetty sudo [--host HOST] -- COMMAND WORDS…` in a tab or on a
   host reached by a bridge. The command sends one `SudoRequest { host, words, cwd }` to the daemon, which passes it to
   the window. The request carries no password and gets none back. Its answer is the command's output and exit code.
2. **The line.** The window shows, on the reserved line of the tab that asked:
   `sudo on HOST as USER: COMMAND WORDS · Hello to run · Esc: refuse`. The words are shown exactly as they will run,
   quoted where needed, never cut short. A long command opens a two-line form; it is never shortened to an ellipsis.
3. **The gesture.** The person confirms with Windows Hello (Windows, the default), Touch ID (a Mac) or `y` (§22.8).
   **Proposal:** with Hello there is no `y` as well, one gesture per command.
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
7. **Without the person.** A request waits for 2 minutes on the line (**proposal**), then is refused. A request from a
   window without focus waits until the window has focus; it is never confirmed unseen.

Points the sudo manual did not settle, read 2026-12-26: whether `-S` reads standard input when credentials are cached
and `-k` is missing, and whether an empty `-p ''` prints nothing. The design does not rely on either. `-k` is always
given, and a password is written only after the exact `MARK`.

**Proposal: a list of exact commands run without asking.** The person registers commands in the settings panel, word
for word: host, user and every argument. A request that matches one exactly runs without the line and without Hello.
Rules:

- Refused when registering: a shell or interpreter (`sh`, `bash`, `zsh`, `fish`, `pwsh`, `python…`, `perl`, `env`
  with a command), `su`, `sudo` itself, `-i`, `-s`, `-e`/`sudoedit`, an editor or pager (`vi`, `vim`, `nano`, `less`,
  `more`), a package installer (`apt install`, `apt-get install`, `dnf install`, `pacman -S`, `pip install`, `npm -g`),
  `systemctl edit`, and any word with a shell wildcard or redirection. These give a full root shell, or can.
- Claude cannot change the list. The list is kept inside the store (§22.5), so changing it needs the person's gesture,
  and it is edited only in the settings panel, from the person's keys. No file holds a copy that haetty trusts.
- The operating system's own way does the same and is stronger: a sudoers rule `NOPASSWD:` for that exact command,
  written by the person as root, which no program of the user can change. The settings panel can show the line to
  paste. Which one to use is D3.

This list conflicts with answer 1's "sudo는 매번 직접 확인" (confirmed each time): a listed command runs unconfirmed.
The person decides (D3).

## 22.5 ssh: logins and keys

- **A login password** (a password host). Only ssh connections haetty starts are filled (Q7): a remote tab's line, the
  bridge's master, a job read. Their terminal belongs to haetty, which shows ssh's question on the hint line
  `HOST: <ssh's question>` (design/01 §2). For an allow-listed question (§22.7), the line adds `· Hello to fill`. After
  the gesture, the window writes the stored password into that terminal once. An ssh started by a program in a tab is
  never filled.
- **A key passphrase** (answer 6). Stored by default too, and filled in the same way at haetty's own ssh when it asks
  `Enter passphrase for key …`. With storing off, the person's `ssh-agent` keeps the keys.
- **The key-use confirmation** (Q5, approved as relayed). With storing off, `ssh-add -c` makes the agent ask at each
  use of a key. haetty provides the confirm-only helper: `ssh-agent: use key NAME for HOST? · y / Esc`. It answers yes
  or no and never sees a secret. With storing on, the Hello gesture is the confirmation, and the helper is not used.
- **OTP and host keys**: never filled; every `yes/no` question goes to the person as now.
- **Login once** (decision 16 (ii)) stays: after one filled login, the master carries the day's reads, so a fill is
  needed once per host and day, not per read.

## 22.6 The stores per operating system

What the answers want: a store that gives a value only after the person's gesture (answer 3). Read in each system's
documentation on 2026-12-26; nothing here was tried on a machine.

| | Windows (now) | macOS (later) | Linux (later) |
|---|---|---|---|
| Store | a random data key encrypts the items; the data key is unwrapped only through a Windows Hello key (`KeyCredentialManager`, TPM-backed) | the data protection keychain, items with `SecAccessControl` `.userPresence` (Touch ID or the login password at each read) | a security key: FIDO2 `hmac-secret` (a touch per use) or YubiKey PIV with touch policy "Always"; a TPM with a PIN only if a user-level tool for it is found |
| What the documents say | "the TPM generates and protects this private key"; "There is no way for the app to access the created private keys directly"; `RequestSignAsync` "Prompts the user to cryptographically sign data" [W1] | "request biometric authentication, or … fall back on the device passcode, whenever the item is later read" [M2]; biometrics "require the data protection keychain" [M1] | PIV touch "Always": "Touch is always required for operations" [L2]; `hmac-secret` output used as a key, user presence default yes in systemd's use [L3, L4] |
| Not settled by them | whether another program of the same user can open the same named key (scope "for the current user and application", "application" undefined for an unpackaged program) [W2, W3]; whether each call prompts (no statement on caching); what the prompt shows (nothing documented); the signature padding, PKCS#1 v1.5 in one page and PSS in another, so whether a signature can serve as a key is open [W1, W2] | — | `systemd-creds encrypt` has no PIN option; only `systemd-cryptenroll` has `--tpm2-with-pin`, for disks [L1] |
| A condition | none known; to be checked on the Windows PC first (D5) | "These entitlements must be authorized by a provisioning profile", in "an app-like bundle structure … not for command-line tools" [M1]: needs a signed app bundle (signing is the person's; "no installer") | a security key present; without one, see the fallback |
| Fallback | Credential Manager (`CredReadW`): any program of the user reads it with no prompt; only if the person accepts that (D2) | the file-based keychain, which uses access lists [M1]; how it treats another program of the user was not settled by the pages read | storing off (answer 8's fallback): `y` alone stops only a mistaken fill, not a program reading the store |

For the wrap on Windows, haetty needs a Hello operation that turns into the data key. That operation is either a
signature over a fixed challenge, if signatures prove deterministic, or `RequestDeriveSharedSecretAsync`, whose page
gives no description. Which one works is a check before any stage (D5). It is not assumed here.

Default per system (answer 8, **proposal** for the details): Windows uses Hello, and storing is on. A Mac uses Touch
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
- With Windows Hello or Touch ID, the operating system's prompt is the confirmation (**proposal**: no `y` as well).
  The documents do not say that Windows Hello's prompt shows what it is for [W1], so haetty's line is what tells the
  person.
- With `y`: not Enter, which may be typed ahead for a command line. A key pressed before the line has been on screen
  for half a second does not count (answer to the old Q8, approved).
- Every run and every fill needs its own gesture. There is no "remember for this session" and no fill in a window
  without focus. Nothing comes from the palette, a script or a restored tab set. The only exception is the proposed list
  of §22.4.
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
  - with the proposed list, the refused registrations.
- **The path test:** a fake secret reaches only the fake sudo. It appears in no log, event, crash message, frame,
  environment or file of the run folder.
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

## 22.12 Left for the person

- **D1.** "4,5, 7 승인" reached this document without the message it answered. Are Q4, Q5 and Q7 as written in §22.2
  and §22.11 what you approved?
- **D2.** "지금은 hello나 키체인으로": if the Windows Hello wrap proves not to keep other programs of your login out (D5),
  is the plain Credential Manager acceptable? Any program of your login, Claude included, could read it without a
  prompt. The other choice is storing off on Windows until a security key.
- **D3.** The proposed list of exact commands that run without asking conflicts with "sudo는 매번 직접 확인" (Q1).
  Choose one: no list; haetty's list, kept in the store; or sudoers `NOPASSWD` rules on each host, written by you.
- **D4.** A Mac: the Touch ID store needs a signed app bundle with a provisioning profile, which needs an Apple developer
  account. Is that acceptable later, or does a Mac start with storing off?
- **D5.** Before any stage, a check on the Windows PC in a dev instance, with a test item and no real password:
  - whether a second program of the same login can open haetty's Hello key and unwrap the data key;
  - whether each use prompts;
  - what the prompt shows;
  - which operation gives a stable key.
  It writes only a test key, which is removed afterwards. Do you allow it when the stage comes?
- **D6.** Later, a security key for sudo on kramers and pauli itself. The documents read do not show a way:
  - `pam_u2f` talks to a key on the machine that runs sudo;
  - `pam_ssh_agent_auth` authenticates through a forwarded agent, but says nothing about FIDO keys [R4].
  A community page reports that it does not work with `ed25519-sk`. Until then, the remote sudo of §22.4 is filled
  from the Windows PC's store.
- **D7.** The 2-minute wait for a request, and refusing it after (§22.4 point 7): accepted?

## 22.13 Remaining risks

- **R1. Windows Hello as a boundary is not shown by the documents** (§22.6). If another program of the login can
  open the key, it could raise a Hello prompt of its own at a moment the person expects haetty's. Mitigation: haetty's
  line comes first, and a Hello prompt without it is not haetty's. The check of D5 decides.
- **R2. The command shown is the command run, but not its effect.** A listed or confirmed command with root rights can
  still do harm. This is why the proposed list refuses shells, editors and installers.
- **R3. On the remote host,** the value passes through `sshd`'s session process of that user. Where `ptrace_scope` is 0,
  a program of that user there could read it. Yama mode 1 allows only an ancestor to attach ("only its descendants")
  [L5]. Claude's shell is not an ancestor of `sshd`'s session process.
- **R4. `y` alone protects nothing against a program;** that is why storing is off on Linux without a security key.
- **R5. The window holds the value for one write.** A same-user program reading that memory at that moment is out of
  scope (§22.3).

## 22.14 Stages, if approved

KC0 (D5's check, by the person's leave) → KC1 the store on Windows with the test store and the settings panel's items
→ KC2 `haetty sudo` with the line, the runner and the fake sudo → KC3 ssh login and passphrase fills at haetty's own
ssh → KC4 the `ssh-add -c` helper for storing off → KC5 Linux with a security key → KC6 a Mac (D4). KC1 and KC2 need
the §22.9 approvals first. Each stage has the tests of §22.10.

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
- [R4] pam_ssh_agent_auth(8): https://manpages.debian.org/testing/libpam-ssh-agent-auth/pam_ssh_agent_auth.8;
  pam-u2f: https://developers.yubico.com/pam-u2f/; sudo(8): https://www.sudo.ws/docs/man/sudo.man/
