# Self-hosting: work in stable, try changes in dev

haetty is developed inside haetty. The **stable** instance (the installed
version, which hosts your Claude Code sessions) is never touched by
development. New builds run only as the **dev** instance. This page follows
the rules in `CLAUDE.md` ("Not deleted", "Autonomous work", "Judgement").

## The two instances

`HAETTY_INSTANCE=dev` gives everything its own name; nothing is shared:

| | stable | dev |
|---|---|---|
| Binary | Linux `~/.local/bin/haetty` → `~/.local/opt/haetty/<version>/`; Windows `%LOCALAPPDATA%\Programs\haetty\current\haetty.exe` | the working tree's build (Linux `target/<profile>/haetty`; Windows copied to `%LOCALAPPDATA%\haetty-dev\bin\haetty.exe`) |
| Daemon endpoint | `$XDG_RUNTIME_DIR/haetty/daemon.sock`; `\\.\pipe\haetty-<SID>` | `$XDG_RUNTIME_DIR/haetty-dev/daemon.sock`; `\\.\pipe\haetty-dev-<SID>` |
| State (tabs, tasks, logs) | `~/.local/state/haetty`; `%LOCALAPPDATA%\haetty` | `~/.local/state/haetty-dev`; `%LOCALAPPDATA%\haetty-dev` |
| Config | `~/.config/haetty`; `%APPDATA%\haetty` | `~/.config/haetty-dev`; `%APPDATA%\haetty-dev` |
| App id (dock icon, desktop file) | `io.github.dhwan0112.haetty` | `io.github.dhwan0112.haetty.dev` |
| Window title | `…` | `[dev] …` |

`haetty --version` names the instance (`instance stable` / `instance dev`).
`haetty status` talks to the stable daemon. `HAETTY_INSTANCE=dev <dev
binary> status` talks to the dev one; `dev-run` prints the dev binary's
path.

## A day

1. **Work in stable.** Open the installed haetty. Claude Code sessions run in
   its tabs. Each session works in its own git worktree on its own branch
   (`CLAUDE.md`).
2. **Try a change in dev.** In a stable tab, in the worktree:
   - Linux: `tools/dev-run.sh` (`--debug` builds faster, `--no-build` starts
     the last build);
   - Windows (a checkout on the Windows PC; no WSL there): `pwsh -ExecutionPolicy Bypass -File
     tools\dev-run.ps1` (`-Debug`, `-NoBuild`; Bypass because the scripts are unsigned).
     The dev daemon it starts is in that stable tab's job: it ends if the
     stable daemon is killed or crashes (not when the tab is closed).

   It builds the tree in a heavy-job slot and prints the dev and stable
   endpoint, state, config, app id and title side by side. It starts a
   `[dev]` window only when nothing points at the stable instance (an
   override such as `HAETTY_SOCKET`, `HAETTY_STATE_DIR`, `HAETTY_CONFIG_DIR`,
   `HAETTY_LOG_FILE` or their old `CCTERM_*` names, a path in the dev config,
   or the installed binary). `--check` / `-Check` only prints and checks.
3. **Use the dev window** for what changed: tabs, Claude Code in a dev tab,
   the palette. Its tabs and settings are its own: change
   `~/.config/haetty-dev/config`, never the stable one, for dev experiments.
4. **End the dev instance.** Close the dev window. If its daemon should go
   too: `HAETTY_INSTANCE=dev <dev binary> status --json` gives
   `daemon_pid`; stop that PID. Never stop anything by name (`pkill`, `taskkill /IM`,
   `Stop-Process -Name`): that could hit the stable daemon that hosts your
   sessions.
5. **Heavy jobs:** at most two at a time, Linux and Windows together. The
   build, gate, check-range, e2e and soak scripts take a slot themselves
   (`tools/heavy.sh --status` shows who holds them).
6. **Before the merge into main, once:** the gate (`scripts/gate.sh`),
   `tools/check-range.sh --tip-only origin/main..HEAD` ending in "0 failing"
   and `scripts/e2e/run-all.sh` (RULES #27, #28; a commit before that runs
   only the tests of what it changes, a documents-only commit layer 1 alone).

## Coordinating workers

A coordinating Claude Code session (stage P2's way; tried in PM, tools in P2b) hands each piece of a stage to a
worker and reads its report. The commands are in README, "Orchestrator", "From a coordinating session". What PM's real
use taught (its record: `docs/history/2026-11-19-pm.md`, M2):

1. **Make tasks with `haetty task new`**, in the coordinator's stage worktree (the base is its branch). Write the brief
   to a file and pass `--brief FILE`: its text goes into the worker's first prompt, so the worker reads nothing outside
   its worktree to start. The worker is detached; the person opens it (a click on its line in the sidebar's Workers)
   and answers the folder-trust question. Tell the person in one line which task waits for that.
2. **Wait, do not poll:** `haetty wait worker any --until verified,blocked,needs_review,asks --timeout 1800`, then
   `haetty workers` for the overview and `haetty status --json` for one worker's full report.
3. **A worker that `asks`** waits for the person: nobody else answers a permission question. A worker the person
   left stopped stays stopped; make a new task for the rest of its work (its branch keeps what it committed).
4. **Briefs that do not stop at a question** (with `permissions.blockReadsOutsideWorkingDirectories` or a
   classifier):
   - every file a worker must read is in its worktree or in the brief itself;
   - test output a worker must look at (a frame under `HAETTY_TEST_TMP`) is copied into the worktree first, into a
     folder git ignores (e.g. `target/look/`), or `worker-command` gets `--add-dir` for that folder;
   - say "no window and no command for the stable haetty; a dev window only through `scripts/e2e/xvfb.sh`", not "no
     haetty windows" (a classifier then refuses the e2e scripts);
   - processes by PID only: a deny rule in the person's own Claude Code settings holds it better than a brief.
5. **Merge one worker at a time:** rebase its branch on the stage branch, fast-forward, and run the tests of what it changed (the gate comes once, before main); the
   merged branch's worktree is removed with palette "Remove a task's worktree" (never `--force`).
6. **In a dev instance** a shell tab's `haetty` is the dev build (the proxy folder holds it), so `haetty task new`
   and `haetty workers` reach the dev daemon. `observe-workers = true` in the dev config lets the coordinator read the
   worker tabs (`haetty screen`).

## Windows build without WSL

The Windows build that the installer ships is cross-compiled on Linux (mingw, with libghostty and Zig; the Windows PC has no WSL). A build with
the native engine alone needs none of that:

1. **Toolchain**: Rust for MSVC (`rustup default stable-x86_64-pc-windows-msvc`), and Visual Studio 2022 Build Tools
   with the C++ tools (MSVC and the Windows SDK). Find the install with
   `"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires
   Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`.
2. **Source**: a git checkout on Windows at the commit to build. A copy without `.git` builds too, but `--version`
   then says `commit unknown`.
3. **Build**, in the checkout:
   `cargo build --profile dist --no-default-features -p haetty-gui -p haetty-headless`
   The binaries are `target\dist\haetty.exe` and `target\dist\haetty-headless.exe` (about 4.5 MB and 2.1 MB at
   `12b5546`).
4. **Check**: `target\dist\haetty.exe --version`; and
   `target\dist\haetty-headless.exe --engine native --cols 40 --rows 5 --timeout 20 --dump plain -- cmd /c echo ok`
   prints `ok`.

The installer (`tools\install-stable.ps1`) has no option for this build yet and installs the default build only. A
`ghostty` engine request in this build runs on the native engine and logs a warning.

## Dev → stable

You replace the stable binary, or a Claude session does after the strict check of CLAUDE.md (signature, asset
sha256, tests, soak) and your short confirmation for that replacement (changed 2026-12-13). The steps:

1. **Candidate.** A commit on `main` whose own build passed everything:
   - the gate;
   - `tools/check-range.sh haetty-v<previous>..<commit>` with **0 failing**
     (KNOWN entries of `tools/known-gate-failures` do not count; new entries
     need your approval);
   - `scripts/e2e/run-all.sh`;
   - the installer self-tests (Linux);
   - the short soak (`scripts/e2e/soak-short.sh`, about 10 min, verdict
     PASS; `docs/dev-commands.md`, "Short soak").

   `tools/candidate-check.sh haetty-v<previous> <commit> OUTDIR` runs them
   (with the install test and a `release.sh` dry run) one after another,
   check-range last, holding every heavy slot so nothing runs beside run-all
   (about 50 min plus check-range, which by default builds only `<commit>`
   and bisects if it fails: `--every-commit` builds each commit, 8 hours for
   0.11.0's 128; what the default does not see is in `docs/code/tools.md`,
   RULES #175); `OUTDIR/steps.txt` ends with
   `CANDIDATE <commit>: PASS`. Run it from a checkout of `<commit>` itself: it
   refuses when `tools/known-gate-failures`, `known-gate-judge.sh` or
   `check-range.sh` beside it differ from the commit's (RULES #173), and it
   gives check-range the commit's own list. check-range reuses a commit's
   stored pass (`$HAETTY_WORK/check-store`, written by every check-range run,
   the push's too) when code, toolchain, result version, options and
   machine match; the tagged commit's code state is always built fresh
   (RULES #174). Editing the three scripts no longer discards the store;
   raising `result_version` in `tools/check-range.sh` (when what a commit is
   checked for changes) does: do that before the pushes of a release, not
   between them and the check.

   **The macOS file** has a check of its own, on the Mac at the same commit: the
   whole test run and clippy, `tools/release-macos.sh` twice with separate
   build folders (`HAETTY_RELEASE_TARGET`) and the same bytes both times, and
   `--version` of both programs unpacked under `HAETTY_TEST_TMP`, as
   `HAETTY_INSTANCE=dev`. `candidate-check.sh` does not run on macOS, and
   there are no window checks and no soak there: the record says so.

   The results go into `HANDOFF.md` and the release's history record. The
   one-hour soak (`tools/overnight-soak-linux.sh night`) runs only for a
   major release (the person, 2026-12-23): once on a `0.n.0` or `X.0.0`
   candidate, after its candidate check, and a FAIL holds it; a patch
   candidate (`0.n.m`) and a stage do not run it (`docs/OPERATING.md`, "The
   one-hour soak"). The Windows checks
   (unit tests, smoke, installer self-test, `tools/overnight-soak.ps1`) do not
   hold the tag (P1, 2026-11-12: the v0.3.1 candidate's Windows night passed
   once in three runs of one build, stopped twice by the desktop's focus
   check). The
   release's CHANGELOG section ends with a "Windows:" line: verified (with
   the Windows check record in `docs/checks/`), unverified, or known problems.
2. **Your approval** of that commit. A tag needs it, unless you approved a
   tag in advance on stated conditions.
3. **Tag.** An annotated `haetty-vX.Y.Z` on that commit (crate version
   X.Y.Z). Only the tag is pushed.
4. **You install:**
   - Linux: `tools/install-stable.sh haetty-vX.Y.Z`;
   - Windows: `pwsh -File tools\install-stable.ps1 haetty-vX.Y.Z`.

   Each builds in its own worktree (dist profile), installs read-only next
   to the older versions and makes it active. A stable haetty that is open
   keeps running its old version until all its windows are closed and its
   daemon has exited; then start it again.
5. **HANDOFF.** The "**Stable:**" bullet of its "Current state" is updated only when you say
   the new version is installed.
6. **Or the in-app update** (from the first release with your key on): publish the release ("Releases"
   below); your installed haetty offers it in the settings panel — the same install, done by you in the GUI.

## Releases (stage PU)

A release is a tag, its assets and a signed `manifest.json` on GitHub; the in-app update installs only what that
signature covers (README, "Updates"; DESIGN §3.17). Everything here is yours to run, in your own terminal — never
from a Claude Code session (`tools/release.sh` stops before signing there).

**Once: the signing key.**

1. Install minisign (`sudo apt install minisign`; Windows: `scoop install minisign`) or rsign2 (`cargo install rsign2`).
2. `minisign -G -p haetty.pub -s ~/.minisign/haetty.key` — choose a strong password (the tool asks; it encrypts the
   secret key). Keep the secret key **out of the repository** and out of Dropbox; back it up offline (a USB key in a
   drawer, a password manager's file attachment). Losing it means users must install the next version by hand;
   leaking it means someone else can sign updates — then make a new key and release by hand.
3. Put the public key into the repository and commit it: `cp haetty.pub haetty/assets/update/haetty.pub`, then
   `git add haetty/assets/update/haetty.pub && git commit -m "Release key"`. Builds from then on install signed
   updates; builds before it find updates and show "install it by hand".
4. Key rotation (later): the design is in DESIGN §3.17 (`next_keys`); for now add a second key as a second
   `minisign.pub`-style block to `assets/update/haetty.pub` (every listed key is trusted).

**How often, and which number** (the person, 2026-12-22; OPERATING points here).

The person's words: "minor release도 자주 해줘. 너무 몰아서 0.n.0만 내놓잖아", "0.n.m도 좀 내놔야함". Until 1.0.0 a
version is `0.n.m`. The tag, the signing and the release stay the person's (CLAUDE.md); what a session does is prepare the
candidate and run its check ("Dev → stable" above).

- **When:** a candidate is prepared as soon as `main` holds, since the last release, one or two finished stages, a
  merged Windows branch, or a fix of a defect the person meets in use; it does not wait for a stage bundle to finish.
  The session that finishes such a stage prepares it as its next stage (`stage.sh start RELnn`), unless the person's
  order in HANDOFF says otherwise. At most one candidate waits for the person at a time: a newer one replaces an
  untagged one, and its record says so.
- **`0.n.m` (a patch):** the same protocol number (`VERSION` in `crates/haetty-proto/src/wire.rs`) as `0.n.0`, no setting
  or command removed or renamed, no changed meaning of a written setting, and the state files read as before. Such a
  version can be installed while `0.n.(m-1)` windows and daemons run, and they still talk to each other.
- **`0.n.0` (a minor):** anything else: a protocol change (the daemon and windows of the old version then refuse the new
  one, decision 18), a removed or renamed setting or command, a changed default that changes what the person sees (the
  default engine, say), a changed state format, or a large bundle of new features (a stage bundle such as "PR").
- **A protocol change on `main` ends the `0.n` line there:** the next candidate from `main` is `0.(n+1).0`. A fix that
  the released `0.n` needs before then is made on a branch `rel/0.n` from the tag, with the fix's commits cherry-picked
  and the candidate check run on that branch; such a branch is never merged back.
- **The record:** the release's history record says which rule gave the number. A stage that raises the protocol says so
  in its CHANGELOG section's heading (as DF3 did), so the next candidate's number is plain.

**Each release.** After the candidate check passed (below, "Dev → stable"):

1. Tag: `git tag -a haetty-vX.Y.Z -m "haetty X.Y.Z" <commit>` and `git push origin haetty-vX.Y.Z`.
2. `HAETTY_MINISIGN_KEY=~/.minisign/haetty.key tools/release.sh haetty-vX.Y.Z` — builds both targets in a clean
   worktree (about 15 min), writes the assets and `manifest.json` into `release-X.Y.Z/`, runs minisign (it asks for
   your password), and makes a **draft** release with `gh release create … --draft`. Add `--min-update-from V` when
   versions older than V must not update in-app (a change of the install layout, say).
   With a macOS file (from 0.14.1 on), three steps come before this one:
   - on the Mac, in a checkout that has the tag: `tools/release-macos.sh haetty-vX.Y.Z --out DIR`;
   - you carry `DIR/haetty-X.Y.Z-x86_64-macos.tar.gz` to the Linux machine yourself (no script and no session sends it)
     and compare the SHA-256 that the script printed;
   - there, add `--macos FILE` to the `tools/release.sh` line above. It refuses a file of another version or commit
     before it builds anything.
3. Look at the draft on GitHub (the four assets, five with the macOS file; the notes); then publish it there. Installed haetty finds it within
   a day (or at once with Check now).

A dry run without a tag (`tools/release.sh <commit> --out DIR`) builds and packs only: no signature, no upload.
The same commit gives the same archive bytes (`gzip -n`, fixed owners and times; checked in PU's record).

## Rollback

Older versions stay installed:

- Linux: `tools/install-stable.sh --list`, then `--activate <version>`;
- Windows: `install-stable.ps1 -List`, `-Activate <version>`.

The active link or junction moves back; close the stable windows (its daemon
exits with the last session) and start again.

## When stable haetty does not work: back to ccx

ccx (tmux; `cc-panel/README.md`) stays installed as the recovery path, and
nothing in haetty's development may remove or break it (`CLAUDE.md`).

1. Open any other terminal: GNOME Terminal or a TTY on Linux; Windows
   Terminal or `wsl.exe` on Windows.
2. Linux or WSL: `ccx` opens Claude Code in tmux. Your projects, worktrees and
   Claude Code sessions are files; they do not depend on haetty. In a ccx
   tab, `claude --resume` (or `/resume`) continues a session that ran in a
   haetty tab.
3. If the stable binary is at fault: roll back (above) from that terminal.
   If its daemon hangs, `haetty status` cannot answer. Find its PID
   without it: Linux `ss -xlpn | grep '/haetty/daemon.sock'` (the stable
   socket; not `haetty-dev`); Windows Task Manager → Details, the
   `haetty.exe` whose command line ends in `daemon` and whose path is the
   stable install. Stop that PID, then start haetty again.
4. If haetty's state is at fault (a broken tab set): move
   `~/.local/state/haetty/tabs/last.tsv` (Windows
   `%LOCALAPPDATA%\haetty\tabs\last.tsv`) aside before starting; do not
   delete it, it is needed to find the cause.
5. Tell the next development session what happened: the haetty log, the
   version (`haetty --version`), what you did. Record it in the newest file of `docs/history/`.
