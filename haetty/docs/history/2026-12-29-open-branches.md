# 2026-12-29: the open branches, and what the person checks

State when batch 5 went into `main` (`85749648`, protocol 39). The tips were read from origin; what each branch waits
for is the coordinating session's word of that evening (22:05 and after). "Decision N" is that session's number, not one of
`waiting-for-person.md`'s. Every merge into `main` waits for the person's word unless the table says that it was given.

## Branches

None of them is on `main`. **The list is not complete:** it holds the branches in work on 2026-12-29. Origin has about 90
branches that are not merged; most are replaced or older, and their state was not looked up. All but the three marked change Rust. "Read" is an independent reading of the diff.

| Branch | Tip | What it does | What it waits for |
|---|---|---|---|
| `windows/2026-12-29-panel-prog-end` | `23f631d3` | A panel program and everything it started end with it; nothing may leave its job (decision 104) | the next batch; read, passed |
| `windows/2026-12-29-panel-fps` | `797a4ab4` | Windows takes 29.7 frames a second of a program view set to 30, before about 21 (decision 109) | a Linux check; then the next batch (merge approved); read, passed |
| `windows/2026-12-29-twin-panel-prog` (document only) | `85a23822` | One document line; its script is on `main` | the next batch; read, passed |
| `windows/2026-12-29-twin-measure-panel` (script and documents) | `4d6ec09d` | The Windows twin of `measure-panel.sh`; its text about 21 frames is out of date once `panel-fps` is in | the next batch; read, passed |
| `windows/2026-12-29-config-ignored` | `d4e73546` | A config line that haetty ignores is named in the window; `on` and `off` count for yes/no settings (decision 107) | on Linux clippy and the unit tests pass, `sessions.sh` gives 23 passed, 2 failed: whether the notice at the window's start takes the first key is being looked into, and `main` is not asked before that; read, passed |
| `windows/2026-12-29-ime-process-key` | `87be6a75` | A key that the Windows IME took is not sent to the tab's program as well (decision 110) | the person's check with the real Korean IME (below) before `main`; read, passed; passes on Linux, where the old rule stays |
| `windows/2026-12-29-taskbar-current` | `0ea2eb11` | A taskbar pin into an old version's folder opens the newest version (decision 106). Only for pins of a version after 0.13.0, and not while a daemon runs that the old version can use | the person's word; read, passed. To go out in the same release as decision 115, the start after an automatic rollback, which is prepared on top of it and not pushed |
| `haetty/window-claude-kind` | `bdf7efb4` | The window tells a tab with the integration, a tab made without it on purpose (no note, no mark) and a claude outside it apart (decisions 103, 108) | a joined branch with the next one: they conflict in 10 files; then four Windows points on the joined branch |
| `windows/2026-12-29-win-old3-fix` | `703dfca4` | `integration off`, the tray balloon, `copy-on-select`, the start lock; the sidebar names `claude-integration` as the reason (decision 101) | the same joined branch; the person looks at the balloon (below); read, passed |
| `haetty/tailnet-link` | `d469d00e` | The tailnet listener with its Windows side (holds `tn-r` `cbdeb918`); `tailnet-listen = off` closes every open tailnet connection and `observe` those that control (decision 98); a link that drops at once is tried again more slowly; a client that stops reading is closed after 60 s | two gaps in the listener: decisions 111 and 112, asked, not answered; the person's step 1 (below) |
| `haetty/remote-install-win` | `13327777` | `haetty remote install` to a Windows machine (holds `remote-install-win-ps1` `cb5f8b93`) | two small corrections (a held `current.new.*` can stay; an outdated line in CHANGELOG), then the person's word; read, passed. A real Windows server is not checked (below) |
| `haetty/orch-store-test-fair` | `8825f819` | A store test with two writers waits by the clock | the person's word: decision 113, asked, not answered; read and run on Windows, passed |
| `haetty/gate-tests-fair` | `056472c8` | Three tests that failed under load wait by the clock | one more change to its `gitview` test; read and run on Windows, passed |
| `windows/2026-12-27-keychain-kc2` | `6618ab6b` | The key store (KC1) and its use for a remote sudo, each confirmed with the security key (KC2) | the person's own checks only |
| `haetty/rd2-r` | `bd518ad3` | RD2, the second stage of the remote desktops (protocol 40) | its session puts it on `main` `85749648` again; then a Windows run, a reading and the person's word |
| `haetty/sysbar` | `a7114c0f` | The status line at the bottom right: CPU, memory, GPU; and a key that opens a new window (holds `sb`, `sysbar-e2e`, `sysbar-away`); 29 commits ahead of `main` | its session is off and goes on only when the person types there; `main` was never asked |
| `haetty/north-star-1229` (documents only) | `60bde609` | NORTH-STAR's status table brought up to `main`; TV4's six choices (decision 88) | corrections after its reading, then the person's word |
| `windows/2026-12-28-agy-sidebar` | `b0c50fcf` | The sidebar shows the model, mode, recent commands and files of an agy tab | a reading (none found for this tip), the person's check with a real agy (below) and the person's word; conflicts with `main` in `docs/code/haetty-gui.md` |
| `windows/2026-12-29-sshlink-r` | `38baf1ad` | The start lock alone: a program started beside a remote tab's `ssh.exe` does not keep its link open | nothing of its own once `win-old3-fix` is in, which has the same change; the person's check with a real remote tab (below) |

Two more changes are not on origin: the start after a rollback (decision 115) and a fix of `remote-install.sh`, which
hung for three hours fetching zig's dependencies into an empty cache (decision 114). Both are asked, not answered.

## What the person checks

Each needs the person's own screen, keyboard, account or machine. Use a dev build (`HAETTY_INSTANCE=dev`) unless the
line says otherwise. The full steps are in the record on the branch.

1. **Korean IME** (`ime-process-key`, before its merge). Type two syllables and press Backspace while the second is
   underlined: one letter part goes and the first syllable stays. With a syllable still underlined, Enter, an arrow, Tab,
   Escape and Ctrl+C each act exactly once. Enter and Escape with a Hanja list open.
2. **The 0.11.0 pin on the taskbar.** By hand, with the installed haetty (not tried yet): right-click the icon, right-click
   "haetty" in the list, Properties, Target `%LOCALAPPDATA%\Programs\haetty\current\haetty.exe`. Do not pin the window
   that the old pin opened, and keep the 0.11.0 folder while the pin points into it.
3. **A new pin** (`taskbar-current`, once a version with it is installed). Pin a running window; its target should be
   `current\haetty.exe`.
4. **The tray balloon** (`win-old3-fix`). With another window in front, let Claude Code finish or ask: a notice near the
   clock for about 8 s, no text of the session in it, and no icon left after haetty closes.
5. **The tailnet listener** (`tailnet-link`; step 1 is its record's condition for the merge). `tailnet-listen = on`,
   `haetty tailnet allow NAME`, start the window, `haetty status`: the listener is listening. Then a tab from the Linux
   machine, a refusal, the start at logon, and a tab the other way.
6. **The key store** (`keychain-kc2`). The guided check with a real security key, and the confirm line in a real window.
7. **A real Windows server** (`remote-install-win`). An install through Windows' own OpenSSH server, with a normal and
   with an administrator account; the daemon it starts outlives the connection and the window there reaches it; the copied
   program starts without a SmartScreen prompt.
8. **The larger taskbar icon** (on `main`, not in 0.13.0): is its size right?
9. **The catch-up** on a build of the final tip (`windows-catchup.ps1`, from a normal PowerShell window).
10. **A real agy** (`agy-sidebar`). First, in the dev config `programs = on` (it is off by default), and the hook block of
    the branch's README ("agy") in `~/.gemini/config/hooks.json`, merged with what is there, each command with the
    absolute path of the dev build's `haetty.exe`: 0.13.0 has no `program-hook`. Then run agy in a tab of the dev window:
    its `/hooks` lists them; the tab shows a state at all (whether agy's hooks get the tab's environment is not known, and
    without it nothing shows); the sidebar's model, mode, recent commands and files are right. Afterwards take the block
    out again.
11. **A remote tab opened while hosts are probed** (`win-old3-fix`, which covers `sshlink-r`; once is enough). The fault is
    a race at the opening: a program that the window itself starts at that moment (a probe, another tab's bridge) keeps
    the link open. Open a remote tab while the Hosts screen probes, then end that tab's `ssh.exe`: the link ends within a
    second.

## Not checked

The table repeats what the branches' records, their readers and the coordinating session say. For this record nothing was
built or run.
