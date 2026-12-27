# Commands, environment and tools (moved from CLAUDE.md)

Moved verbatim from `CLAUDE.md` in stage G0; `CLAUDE.md` keeps the rules and points here.

## Environment

The development machine is **kramers** (Linux, from 2026-11-10; record: `docs/history/2026-11-10-kramers-dev-machine.md`).
The Windows PC checks (see "Windows-only checks" below) and, in stage PW, fixes; it has no WSL (removed 2026-11-27)
and pushes only to `windows/*` branches. The Linux gate, `tools/check-range.sh` on such a branch
and its merge into `main` are kramers' (the person, 2026-12-02). Values that differ between machines are in one place:
`tools/machine.sh` (defaults) and `tools/machines/<hostname>.env`; the stage scripts, the gate, check-range, the
night run and `tools/ghostty-ref/build.sh` source it.

| Tool | Needed for | Where (default, `tools/machine.sh`) | Install |
|---|---|---|---|
| Rust 1.90+ (rustfmt, clippy) | everything | `~/.cargo` (rustup) | rustup |
| rustup target `x86_64-pc-windows-gnu` | the Windows build and clippy | rustup | `rustup target add x86_64-pc-windows-gnu` |
| Zig **0.15.2** | libghostty-vt-sys (first build takes minutes) | `$HAETTY_ZIG_BIN/zig` = `~/.local/bin/zig` (kramers: a link to `~/opt/zig/0.15.2/zig`) | ziglang.org tarball |
| mingw-w64 (`x86_64-w64-mingw32-gcc`, `-strip`, `-objdump`) | linking the Windows build, sizes, linkage | PATH | `sudo apt install mingw-w64` |
| Xvfb, xdotool | `scripts/e2e/` (the GUI end-to-end runs, the soak) | PATH | `sudo apt install xvfb xdotool` (Xvfb without root: `scripts/e2e/README.md`) |
| ImageMagick (`import`, `compare`), xclip, xprop | `scripts/e2e/` | PATH | `sudo apt install imagemagick xclip x11-utils` |
| dbus-launch, ibus, ibus-hangul | the IME case of `scripts/e2e/regression.sh` | PATH | `sudo apt install dbus-x11 ibus-hangul` |
| python3 | tests (core), scripts | PATH | system |
| flock, unshare, setsid, timeout (util-linux, coreutils) | `tools/heavy.sh` (the slots), the e2e scripts | PATH | system |
| git, rsync | the stage scripts, the Dropbox mirror (`$HAETTY_DROPBOX`, default `~/Dropbox/claude-code-config`) | PATH | system |
| Zig **0.17.0** | `tools/ghostty-ref` only (the vtdiff reference) | `$HAETTY_ZIG_REF` = `~/.local/zig-0.17.0/zig` | ziglang.org tarball (sha256 in `tools/ghostty-ref/README.md`) |
| Ghostty source at the pin | `tools/ghostty-ref` only | `$HAETTY_WORK/ghostty-ref/ghostty` = `~/m4/ghostty-ref/ghostty` | `git fetch --depth 1 origin <pin>` |

- Optional: `GHOSTTY_SOURCE_DIR` = a Ghostty checkout at commit
  `a887df42c56f6de86c0fe6da9c4eeca37931e083` to skip the clone.
- `$HAETTY_WORK` (default `~/m4`) also holds `current-wt` (the running stage's worktree, written by `stage.sh`) and
  the VT corpus (`vtcorpus`, recorded Claude Code output; not copied to kramers yet).
- On kramers `/tmp` is a tmpfs (RAM, 15 GB): test run directories stay there (short socket paths), the night
  run's checkout and build go to `$HAETTY_NIGHT_DIR` = `~/build/haetty-overnight`.

## Building on Windows (without WSL)

haetty is built, tested and run on the Windows PC natively since stage PW (2026-12-02): PowerShell, no WSL. What the
person uses is the Windows `haetty.exe` (a native window, ConPTY, cmd / PowerShell / Git Bash tabs, the Windows
`claude`); WSL is not needed to use or to build it. Everything is installed under the user's folder; nothing changes
the system PATH or the registry.

| Tool | Version (PW) | Where | Install |
|---|---|---|---|
| rustup | 1.29 | `%USERPROFILE%\.cargo`, `%USERPROFILE%\.rustup` | rustup-init.exe (user install) |
| Rust, MSVC host, with the target `x86_64-pc-windows-gnu` | 1.99.1 | rustup | `rustup toolchain install 1.99.1-x86_64-pc-windows-msvc --profile minimal -c clippy -c rustfmt -t x86_64-pc-windows-gnu` |
| Rust, gnu host (only its self-contained gcc and ld 2.44, the linker) | 1.99.1 | rustup | `rustup toolchain install 1.99.1-x86_64-pc-windows-gnu --profile minimal` |
| Zig | **0.15.2** | `%USERPROFILE%\haetty-tools\zig-x86_64-windows-0.15.2` | the zip from ziglang.org (sha256 `3a0ed1e8…cc14cb0c`, `index.json`) |
| MinGW-w64 (WinLibs, MSVCRT, posix-seh) | GCC 16.2.0, binutils 2.47, r2 | `%USERPROFILE%\haetty-tools\mingw64` | the zip from github.com/brechtsanders/winlibs_mingw (sha256 `1b90ec73…3b440f2322`, the release's digest) |
| Visual Studio Build Tools, C++ (`link.exe`) | 2022 | system | for build scripts and proc macros of the MSVC host; installing it needs an administrator |
| Git for Windows (Git Bash) | 2.53 | system | for `tools/check-comments.sh` in the gate |

```powershell
pwsh -NoProfile -File tools\build.ps1 -Profile release,dist   # haetty.exe, haetty-headless.exe: path, size, --version
pwsh -NoProfile -File tools\gate.ps1                          # the Windows gate: ends with "GATE fail=0"
pwsh -NoProfile -File tools\gate.ps1 -Light [-Jobs 1]        # the same gate while the PC is in use: low priority, 2 (or N) jobs
pwsh -NoProfile -File tools\heavy.ps1 -Status                 # who holds the two heavy slots
```

- `-Light` changes how the gate runs, not what it checks: the gate's process and everything it starts run at
  below-normal priority (Windows hands that class on to child processes), with `CARGO_BUILD_JOBS` and
  `RUST_TEST_THREADS` set to `-Jobs` (2). The Windows PC runs its checks this way while the person uses it (the
  person, 2026-12-22: no waiting for an idle desk); if memory still runs short, `-Jobs 1`, then one step at a time.
  Window e2e scripts are not part of the gate: they take the focus and type keys, so they still need an idle desk
  (`Require-Idle`) and are reported as not run, never as passed.
- Why two toolchains: `libghostty-vt-sys` passes `-Dtarget` to Zig only when the build is a cross build (target ≠
  host). A gnu-hosted rustc building `x86_64-pc-windows-gnu` is a native build, and Ghostty's `build.zig` then picks
  the MSVC ABI: its C++ objects (simdutf) do not link with MinGW (`__std_terminate`, `type_info`). The MSVC-hosted
  rustc makes it a cross build (Zig gets `x86_64-windows-gnu`).
- Why not WinLibs' linker: its binutils 2.47 leaves Zig's weak `___chkstk_ms` (compiler_rt) undefined ("relocation
  truncated to fit … against undefined symbol `___chkstk_ms'"); the gnu toolchain's own ld 2.44 links it. WinLibs is
  used only for `dlltool` (windows-sys' raw-dylib import libraries; rust-mingw's dlltool looks for an `as.exe` beside
  itself and there is none), `strip` and `objdump`.
- Rust 1.93 (the default stable on the PC before PW) does not compile `haetty-vtdiff` (E0277 in
  `haetty-core/tests/common/vtgen.rs`); use the version kramers' gate passes with.
- `tools/windows-env.ps1` sets it up for each script (`HAETTY_TOOLS`, `HAETTY_ZIG_BIN`, `HAETTY_MINGW_BIN`,
  `HAETTY_RUST_VERSION`, `CARGO_TARGET_DIR`, default `target-win`); its header has the details. Folders holding
  another `gcc.exe` or `zig.exe` are taken off `PATH` for the build.
- `tools/heavy.ps1` without WSL: lock files `slot-1.lock`, `slot-2.lock` in `%PUBLIC%\haetty-heavy` (held open by the
  job's process; freed when it ends or dies), `heavy.log` beside them.
- The gate's native tests run with `LOCALAPPDATA` and `APPDATA` in the run directory, no `claude` outside it on `PATH`,
  and `CLAUDECODE` / `CLAUDE_CODE_*` removed (`Enter-HaettyTestEnv`, `scripts/test-guard.ps1`).
- The Linux half of the gate (Linux build and tests, `tools/check-range.sh`) needs Linux: kramers. What the Windows
  gate does for Linux since PW2: a **type check**, `cargo clippy --tests --examples --no-default-features --target
  x86_64-unknown-linux-gnu` for every crate but `haetty-vtdiff` (step "clippy linux"; `Enter-HaettyLinuxCheckEnv` in
  `tools/windows-env.ps1`). Nothing is linked or run, and the Ghostty engine (default features) is not in it: its Zig
  build for Linux unpacks symbolic links, which a Windows account without that right cannot. It needs `rustup target
  add x86_64-unknown-linux-gnu --toolchain <version>-x86_64-pc-windows-msvc`. `ring`'s build script compiles C for
  Linux through `zig cc -target x86_64-linux-gnu`; cc-rs would hand it a `--target=x86_64-unknown-linux-gnu` it
  cannot parse, so the step sets `CRATE_CC_NO_DEFAULTS=1` (a check links nothing, so the flags it drops do not
  matter).
- The TEST-ONLY HTTPS release server (`haetty-update`'s `test-support`) is rustls with ring on Windows too, so the
  Windows tests compile ring's C with WinLibs' gcc (on `PATH` already, for `as.exe`). No shipped binary has it: the
  gate's native-only step and `cargo tree -p haetty-gui -p haetty-headless -e normal` show no rustls and no ring.
  `tools\build.ps1 -UpdateTest` builds what `scripts\e2e\windows\update.ps1 -From <folder>` needs.

## Windows-only checks (the Windows PC)

The Linux machine cross-builds `x86_64-pc-windows-gnu` (the gate does: build, clippy, sizes, DLL list) but cannot
run the result. Only the Windows PC can do these:

- the native unit and integration tests (`cargo test` built for Windows: `scripts/e2e/README.md`, "Windows");
- the smoke run (`scripts/windows-smoke.ps1`) and the daemon-crash runs;
- the GUI end-to-end runs (`scripts/e2e/windows/tabs.ps1`, `orchestrator.ps1`; an idle desktop);
- the Windows soak and the night run (`tools/overnight-soak.ps1`, `docs/person-checks.md` item 30);
- the installer and dev-run self-tests (`tools/test-install-stable.ps1`, `tools/test-dev-run.ps1`,
  `tools/test-heavy.ps1`), ConPTY, the IME, DWM and HiDPI checks of `docs/person-checks.md` C.

The close race of a session's first moments (PW5, C4) has a measurement the gates build and never run:
`crates/haetty-pty/examples/close_race.rs`, run as `cargo run --release -p haetty-pty --example close_race --target
x86_64-pc-windows-gnu -- [RUNS] [DELAYS_MS] [WAIT_MS] [each]` with `tools\windows-env.ps1` loaded and
`HAETTY_TEST_TMP` set (no window, no keys; the defaults, 10 runs of 12 delays on two hosts, take about 2 min). It
starts `cmd.exe /c "ping -n 60 127.0.0.1 > nul"` on Windows' own console host and on the embedded one and closes the
session's console that long after `haetty_pty::spawn` returned, the way haetty closes a session. One row per host
and delay: `latest ms` (the latest a close came), `took ms` (the longest close call), then the closes by what they
left: `ended` (0xC000013A, nothing stays), `not started` (0xC0000142, nothing stays), `close lost` (the program
still runs), `child left` (the program ended; a program it was starting or the console host stays), `other`.
`each` adds a line per close naming every process by PID and start time. It ends what a close left through handles
it holds before the next session, says so in its last lines, and exits 1 if anything it started still runs. It
sets SEM_FAILCRITICALERRORS for itself and the session's programs, so a program that fails to start ends with
0xC0000142 instead of waiting behind a system dialog: that dialog's case is not measured, and neither is a close
that haetty-core or the daemon holds back (the PW5 record has those, measured through a daemon).

What a `std::process::Command` started in the same moment takes from `Console::start` (PW5, F1) has one too:
`cargo run --release -p haetty-pty --example console_inherit --target x86_64-pc-windows-gnu -- [race|lock|none]
[ROUNDS]` with `tools\windows-env.ps1` loaded (no window, no keys, no file; 2000 rounds take about 5 min in `race`,
30 s otherwise). The last line counts the rounds whose program's output had not ended a second after it was gone;
the exit code is 1 when there was one. `race` found 235 of 2000, `lock` and `none` 0.

Flow: code changes are made on kramers and pushed to `main`. The Windows PC pulls, builds natively ("Building on
Windows (without WSL)" above), runs the checks, and pushes the result as a document (`haetty/docs/checks/<date>-windows.md`)
and the code it changes (stage PW, the person, 2026-12-02) on a branch `windows/<date>-<stage>`, never to `main`: without WSL it has no Linux gate. kramers
fetches such a branch into its own worktree, runs the Linux gate at its tip, `tools/check-range.sh
origin/main..origin/windows/<branch>` and `scripts/e2e/run-all.sh`, puts a fixing commit after any failing one (the
branch's history is not rewritten), and merges it into `main`; protected-area commits need the person's approval as
always. Older check records stay on the `checks/windows-*` branches they were pushed to. Since P1 (2026-11-12) a tag needs the Linux results here only (P1c: the candidate check with the short soak),
and the Windows result goes into the release's CHANGELOG "Windows:" line (verified / unverified / known problems). (Automating the hand-over from `overnight-soak.ps1` is the next stage's work.)

### Windows check list ("Windows unverified")

Items a stage could not check because they need Windows; the PC works through them and records each on its
`windows/<date>-<stage>` branch. Newest last; an item goes when a check record covers it.

- `70f97a4` (#1): `Focused` and `Occluded(false)` now draw a full frame on every platform. On Windows: restore from
  minimized and switch focus a few times — the window looks as before, idle CPU stays about 0 %.
- Stage PS (settings button and panel, DESIGN §2.4, §3.16):
  - the ⚙ glyph is single-colour (Segoe UI Symbol expected, not the Segoe UI Emoji colour one; the log line
    `settings button: ⚙` at start, `≡` would mean no single-colour face);
  - at 150 % DPI a click on the ⚙ cell (bottom-right) opens the panel, a click next to it does not;
  - a config file with CRLF line ends keeps them after a change in the panel (`config.bak` beside it);
  - `scripts/e2e/windows/orchestrator.ps1` and `windows/soak.ps1` with the seven-question New task wizard (S7).
- Stage PU (updates, DESIGN §2.4, §3.17):
  - `scripts/e2e/windows/update.ps1` (written, **not run**): an update over HTTPS through Schannel with the test CA,
    and form (b): the running `haetty.exe` renamed to `haetty.exe.old`, the new one in its place, the `.old` gone at
    the next start;
  - form (a) by hand: `install-stable.ps1` a version, then update from the panel: a new version folder (read-only
    files), the junction `current` re-pointed (`haetty install-layout` makes it without a shell), the Start menu
    shortcut and the taskbar pin (through `current\haetty.exe`) start the new version; Roll back re-points it;
  - a system proxy set only in Windows' settings (not `HTTPS_PROXY`) is not used (ureq reads the environment).
- Stage PH (the claude proxy, the sidebar; DESIGN §13):
  - by hand in a dev window: `claude` typed in a cmd tab and a PowerShell tab becomes a Claude Code tab (the sidebar's
    Lead and Agents fill), its end makes it a shell tab again; the same in a Git Bash tab (the sh form, PW); leaving a
    real Claude Code there with Ctrl+C twice: does cmd ask "Terminate batch job (Y/N)?" afterwards (PW saw the next
    typed character swallowed with a fake claude)?
  - the sidebar's agent record reads `%USERPROFILE%\.claude\projects\…\subagents\agent-<id>.jsonl`.
- Stage PW (2026-12-02; record `docs/history/2026-12-02-pw.md`, "Not done, unverified"): HANDOFF's PW lines from W5
  on; the GUI scripts through `tools\windows-catchup.ps1` on an idle desktop; the editor server with a real Claude
  Code (`ide-integration = true`); `haetty send`/`ask` from cmd and PowerShell (through `haetty.cmd`: an `&` without
  spaces from PowerShell is cut, as for `claude`).
- Stage SB (2026-12-26, branch `haetty/sysbar`; record `docs/history/2026-12-26-sysbar.md`, design/23):
  - `cargo test -p haetty-gui --bin haetty sysusage::` on Windows: `this_machine_gives_a_sample` prints the real
    sample. On the Windows PC the three cards 780M, B580 and 7800 each in their own cell, in bus-address order; the Basic Render
    Driver and remote or indirect display adapters not listed; check the D3DKMT adapter type bits (0 render, 2
    software, 6 indirect, 11 compute only), each card's value against Task Manager's per-card GPU %, and the RAM %
    against Task Manager's (Total − Avail, not `dwMemoryLoad`);
  - the first sample: the Windows session measured 0.61–0.81 s for a whole first `Sampler::sample` (debug build);
    still to measure is how it splits between the D3DKMT listing (`win::listed`, on the main thread before the first
    frame since SB1) and opening the PDH query (`Query::open`, on the thread); a release build logs `sysbar: measuring
    every N ms, K cards listed in T ms`; more than a few ms for the listing favours design/23 §23.9's fallback;
  - the bar on screen (SB1, `haetty/sysbar`): the block under the docked sidebar and the last row without it, both
    sides, with Windows' rasteriser (compare `docs/look/sb-real-*`); minimise (a 0 × 0 resize) stops the reads; closing
    the window and `sysbar = off` during the first sample return at once; `haetty.exe` imports `pdh.dll` (item 72,
    checked on Linux with the cross build's imports) and runs where `pdh.dll` is present;
  - Ctrl+Shift+Enter in a PowerShell tab whose folder is not home opens a second haetty window that takes the focus,
    its tab in that folder; the same with `new-tab-folder = home` (home); from an empty pane (Ctrl+Shift+\ first) the
    last active tab's folder; closing the second window leaves the first window's tab set as it was; the chord with a
    Korean IME on.

## Short soak (candidate check, P1c)

Part of the candidate check for a tag since P1c (2026-11-12; `docs/SELF-HOSTING.md`, "Dev → stable"): the soak's
operations and verdict rule in 10 min, on the release build of the tree (`cargo build --release` first):

```sh
HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/soak-short.sh /tmp/haetty-test/short.csv
```

- The last line is `VERDICT PASS|FAIL` (exit code 0 on PASS). It takes one heavy slot and its own Xvfb, about 11 min.
- 600 s; the hour's counts scaled by 600/3600 (33 tab open/close, 8 detach/attach, 3 tasks, 2 theme changes); the
  scrollback limit 160 000 bytes, so every tab is full within about 3 min; samples every 30 s; the verdict needs
  half the run (300 s) after the full time. The reasons and the measurements: the header of
  `scripts/e2e/soak-short.sh` and `docs/history/2026-11-12-p1.md` ("P1c").
- `E2E_ENGINE=ghostty` (or `native`) with `HAETTY_BIN=scripts/e2e/engine-gui.sh` (as `run-all.sh` sets them) runs every
  session on that engine; without it the build's default, `native`, runs.

## One-hour soak (a major release's candidate only)

Only on the candidate of a major release (`0.n.0`, `X.0.0`), once; not for a patch candidate or a stage (the person,
2026-12-23; the rule: `docs/OPERATING.md`, "The one-hour soak"). Any time, no timer or night needed; about 70 min for
a 60 min soak:

```sh
systemd-inhibit --what=sleep:idle --who=haetty --why='haetty one-hour soak' \
  bash tools/overnight-soak-linux.sh night COMMIT 60 native
```

- Result: `$HAETTY_NIGHT_DIR/out/latest.txt` (first line `RESULT LINUX PASS|FAIL|NOT-RUN …`), `linux.csv`
  beside it.
- It waits for and then holds both heavy slots (nothing else heavy runs meanwhile; if other heavy work runs when it
  starts it reports NOT-RUN — start it again). The soak runs in its own Xvfb, so typing does not disturb it; a busy
  machine changes the timing, not the rule.
- kramers, read 2026-11-10: on external power the lid switch is ignored (`HandleLidSwitchExternalPower=ignore`,
  `/etc/systemd/logind.conf.d/10-lid.conf`) and GNOME does not suspend on idle (`sleep-inactive-ac-type
  'nothing'`), so a closed lid on the charger keeps running. **On battery a closed lid suspends**
  (`HandleLidSwitch=suspend`): the run then stops and its verdict is FAIL or missing — keep the charger in.
  `systemd-inhibit --what=sleep:idle` blocks an idle or requested suspend, not the lid switch.
- The engine argument (default `native`, since 2026-12-20; `ghostty` runs every session on libghostty-vt) is always passed on
  (`E2E_ENGINE`), so a run names the engine it used.
- The verdict (DESIGN.md §10.11): on `ghostty` a tab's rows go up and down by a libghostty page, so such a tab is
  judged by the band computed from the engine and the scrollback limit (352–738 rows for the soak's tabs) and fails
  only above it; on `native` by growth.

## Windows night run (moved from HANDOFF §6.1 item 30, 2026-11-10)

Like the Linux one-hour soak, only for a major release's candidate (the person, 2026-12-23); not for a patch
candidate, a stage or a Windows branch.

30. **Overnight soak v2, native engine (F0; the night run of 2026-11-09 passed, §10.11).** On the Windows PC,
    without WSL since PW3 (2026-12-03): the checkout is a Windows folder, the build is native ("Building on Windows
    (without WSL)" above), and the Linux soak is no longer part of it (the Linux one-hour run on kramers: "One-hour
    soak" above). The command, run **from a PowerShell window — not from Claude Code** (a real run started there
    refuses with exit code 2), with the checkout at the commit to test (`HEAD`, the default; the result header prints
    its hash):
    ```powershell
    pwsh -NoProfile -ExecutionPolicy Bypass -File <checkout>\haetty\tools\overnight-soak.ps1 -Engine native -GuiE2E
    ```
    `-Engine native` passes `--engine native` to every GUI (through `scripts/e2e/windows/lib.ps1`); `-Engine
    ghostty` (default) is the libghostty run.
    - Before bed, close what you do not need: nothing else heavy may run (while a heavy slot is held or a `cargo`,
      `rustc` or `zig` process runs it reports NOT-RUN: start it again). Any input of yours stops a part (counted
      as not passed); the screen stays on. It takes the build, the soak's 60 min and the GUI e2e.
    - The build: `-Commit` is checked out to `-OutDir\wt` (a git worktree, removed at the end) and built with that
      commit's `tools\build.ps1`; `haetty.exe` and `haetty-headless.exe` go to `-OutDir\bin`. The target folder is
      `-OutDir\target` (several GB, kept for the next night; `CARGO_TARGET_DIR` names another one), so the first
      night builds everything. The test scripts are the checkout's own.
    - The soak judges daemon memory with the rule of DESIGN.md section 10.11 (per session: full when its rows stop
      growing, on libghostty when they reach the band its pages hold, FAIL above that band; then at least 30 min, and
      +4 MB at most). It runs with the test-only scrollback limit of 800 kB, so
      both engines fill within the first 15 min.
    - Result: `%PUBLIC%\haetty-overnight\latest.txt`, first lines `RESULT WINDOWS|GUI-TABS|GUI-ORCHESTRATOR …`
      (a result written before PW3 starts with a `RESULT LINUX` line), then the commit and `engine: native`;
      `progress.log` and `build.log` beside it. Exit code 0 when everything asked for passed.
    - `-DryRun` does everything up to the wait for the desktop — the slots, the build, the version lines, a parse of
      the scripts it would run — and stops: no window, no keys, `RESULT WINDOWS NOT-RUN (dry run)`. It runs
      anywhere, also from Claude Code.
    - Options: `-Minutes` (default 60), `-IdleWaitMinutes`, `-Commit` (default HEAD), `-Engine`, `-OutDir`, `-GuiE2E`,
      `-DryRun`.

## Commands

```sh
cargo build --release
cargo test
cargo clippy --all-targets                   # must stay warning-free
cargo clippy --all-targets --target x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
cargo build --profile dist --target <triple>   # size-optimised, stripped
cargo fmt                                    # rustfmt.toml: max_width 120
cargo run --release -p haetty-core --example mem -- 3 67108864 10000   # anon memory per session (Linux)
```

`scripts/gate.sh` is the full gate (fmt, both targets, clippy on both, all
tests, sizes; ends with `GATE fail=0`); `tools/check-range.sh RANGE` runs the
quick gate on every commit of a range (see Commits and reference frames).
Heavy jobs — builds, the gate, check-range, end-to-end and soak runs,
fuzzing, installer self-tests — run at most **two at
a time** (on the Windows PC: Linux and Windows together). The scripts
above take a slot themselves (`tools/heavy.sh`; Windows `tools/heavy.ps1`);
run any other heavy command through `tools/heavy.sh CMD` /
`pwsh -File tools\heavy.ps1 -Label TEXT -- CMD`, and never around it.
`tools/heavy.sh --status` shows who holds the slots.
The native engine (DESIGN.md §10, the default since 2026-12-20): `crates/haetty-vt`
(pure Rust), wrapped as `haetty_core::native`; `engine = ghostty` (config, `--engine`)
chooses libghostty-vt per session, the default
feature `ghostty`; `--no-default-features` builds without it and without
Zig (the gate checks this). `cargo run -p haetty-vtdiff --release --
--corpus $HAETTY_WORK/vtcorpus --report FILE` compares the engines cell by cell
(dev only); `--encoders` compares their key/mouse/paste/focus bytes,
`--bisect NAME` finds the first differing byte and a minimal input,
`--probe 'BYTES'` shows both engines' state, `--refresh` measures the
libghostty engine's render-state refresh (DESIGN.md §10.8). A differing run is
KNOWN only if an entry of `docs/vtdiff/known-vt-differences.txt` explains it for the reference it names
(`refs`: `ghostty-main` or `ghostty-0.2.2`; pattern in the input, fields covered, identical with the entry's
`haetty_vt::Compat` switch on); everything else is FAIL. The newest Ghostty (`ghostty-main`, the default
reference) is the target. **Adding an entry is delegated to the agent** when both hold: (a) `ghostty-main`
behaves as haetty-vt does on the inputs, so the difference lies in the other reference; and (b) an ECMA-48
clause or an xterm behaviour gives the reason, cited in `basis`. Such an entry goes straight into the list with
`refs`, `basis` and `approved = <date>, delegated: (a) and (b)`, and is listed in the stage's report. If either
condition fails, or the sources disagree, the proposal goes to `docs/vtdiff/known-candidates.txt` (counted FAIL,
shown "KNOWN if approved") and the person decides. **Changing or removing an entry needs the person's
approval** (record the date and their words in `approved`). The reasoning for each entry is in
`docs/vtdiff/known.md`. Generated tables:
`--gen-width`, `--gen-keys`, `tools/gen-grapheme-table.py`,
`cargo run --release -p haetty-vt --example feed` (the engine's speed alone),
`tools/gen-x11-colors.py`.
`scripts/zig-mode.sh` shows libghostty-vt's Zig mode per profile (all
optimized); `scripts/e2e/measure.sh` measures the §3.4 budgets.
Input latency of a Control client (local socket, tailnet TCP on loopback, bridge pipes; p50/p95/p99/max):
`tools/heavy.sh -- cargo test -p haetty-gui --test tailnet input_latency -- --ignored --nocapture`
(`docs/history/2026-12-25-input-latency.md`).
End-to-end checks of the real GUI (Linux, Xvfb): `scripts/e2e/run-all.sh`,
`E2E_ENGINE=ghostty scripts/e2e/run-all.sh` for every session on libghostty-vt
(`scripts/e2e/README.md`: what each script checks, Xvfb without root, the
VT fuzz corpus); Windows: `scripts/e2e/windows/`.

Stable installs (the user runs them; `docs/DESIGN.md` §3.15, README):
`tools/install-stable.sh REF` / `tools/install-stable.ps1 REF`, rollback
with `--activate` / `-Activate`; self-tests `tools/test-install-stable.sh
REF1 REF2` / `.ps1` (test run directory only). `haetty --version` names the
commit, build date, protocol and instance.

`haetty-headless` drives any program without a window (see README), e.g.
`haetty-headless --trace -e "wait-idle 3000 60000" -e modes -- claude`.
Use it against a fake `claude`, or against a real one only in a dev instance where the stage text approves real runs.
`HAETTY_DUMP_FRAME=f.ppm haetty ...` writes every GUI frame to a file, which
is how rendering can be checked without a screen capture.

## The check-range result store (FC, 2026-12-18)

`tools/check-range.sh` keeps each code state's result in `$HAETTY_CHECK_STORE`, else `$HAETTY_WORK/check-store` (on
kramers `~/m4/check-store`; outside the repository, one file per key, nothing else reads it). Every run writes it
(`tools/stage/push.sh` too), a later run on the same machine with the same toolchain, result version (`result_version` in the script) and options reuses a
pass (`PASS (stored: …)`, and `N from the store` in the total); a fail is always built again. To see what is stored:
`grep -h '^commit=' ~/m4/check-store/*`; to clear it: `rm -r ~/m4/check-store` (the next run builds everything).
`--tip-only` (the candidate check's default, RULES #175) builds only the last commit, gives the others a stored pass or the light checks (`LIGHT`) and bisects a failing tip; without it every commit is built. `--fresh COMMIT` skips it for that commit's code state (the candidate check gives its commit); `--known-at COMMIT`
reads the known list from that commit. Contract: `docs/code/tools.md`, RULES #174.

## Long jobs (moved from CLAUDE.md, 2026-12-15)

- Long jobs: `haetty run -- COMMAND` (the full output to a log, read in parts with `haetty log`), `haetty wait …`
  instead of a `sleep` loop, `haetty screen` before an image, `haetty tokens --top 10 PATH`. Big files in parts
  (`docs/tokens/partial-reads.md`).
- The dev scripts follow the same idea in shell, because they must run on a fresh checkout before any haetty is built and
  must never call the stable one: `scripts/gate.sh` keeps its whole output in `$HAETTY_TEST_TMP/gate-last.log` and prints
  a summary (7 lines when it passes; `tools/gate-summary.sh`); read the log in parts with `grep -n`, `sed -n A,Bp`, or
  `haetty log PATH --lines A:B`. `HAETTY_GATE_VERBOSE=1` prints everything. check-range's failing lines name their
  saved output (fmt, clippy, test).
- The scripts' own polling (`heavy.sh`'s slot loop, `candidate-check.sh`'s hold and PID loops, `dev-run.sh`'s socket
  loop, `haetty_reap`) stays shell: it prints nothing, needs no binary, and the first two wait on `flock` or on two
  conditions at once, which `haetty wait` does not do. Where a script already runs a built haetty and waits for a
  file, screen or worker, use `haetty wait` (`tools/test-dev-run.sh`, `scripts/e2e/coordinator.sh`); the e2e
  scripts' remaining `sleep` loops stay.
- When moving text, `tools/check-moved-lines.py OLD NEW…` shows nothing was lost.

## Layered checks: git hooks, then the gate (2026-12-15)

| Layer | When | What | Where |
|---|---|---|---|
| 1, pre-commit | a commit that stages files under `haetty/` | `tools/check-comments.sh`; shellcheck (`-S warning -x`) on the staged `*.sh`; with a staged Rust or Cargo file, `cargo fmt --all -- --check` and `cargo clippy --all-targets` on this platform, where any warning fails | `tools/hooks/pre-commit.sh`, `tools/hooks/cargo-checks.sh` |
| 1, commit-msg | every commit | `tools/stage/msg-check.sh`: no Co-Authored-By, Claude-Session or generator line; author and committer are the configured user | `tools/hooks/commit-msg` |
| 2, pre-push | a push whose commits change `haetty/` outside documents (the hook still runs for a documents-only push: `history/2026-12-24-check-rules.md`) | `cargo build --workspace --all-targets`, then the unit tests: `cargo test --workspace --lib --bins` | `tools/hooks/pre-push.sh`, `tools/hooks/cargo-checks.sh` |
| 3 | once before the merge into `main` (`stage.sh gate`, which `finish` requires); before a tag | the gate, check-range `--tip-only` and run-all; the candidate check | `scripts/gate.sh`, `tools/check-range.sh`, `tools/candidate-check.sh` |

- Turn them on once per clone with `tools/install-hooks.sh`, which sets `core.hooksPath` to `haetty/tools/hooks` for
  every worktree of the clone. `--off` undoes it. It refuses when the clone already has hooks of its own or another
  `core.hooksPath`.
- Before a commit, stage it and run `tools/hooks/pre-commit` yourself; fix what it finds. Never `--no-verify`.
- The cargo steps take a heavy slot. During a candidate check a commit with Rust changes waits for it. Inside `c.sh`
  and `stage.sh finish` they use the slot those already hold.
- pre-commit reads the working tree, so it refuses while a tracked file under `haetty/` has unstaged changes.
- pre-push builds this checkout, so a push of another branch with `haetty/` changes is refused: push it from its own
  worktree.
- shellcheck comes from the system (`sudo apt install shellcheck`); without it a commit that stages a `*.sh` is
  refused.
- Self-test: `tools/test-hooks.sh`, in the gate.
- Windows: not run yet. Git for Windows runs the hooks with its bash.

## Test isolation (full rule)

- Test isolation (enforced in code): tests write and remove files only in
  their run directory — Rust tests through `haetty_testkit::run_dir` /
  `check` / `remove_dir_all` (a dev-dependency); shell scripts source
  `scripts/test-guard.sh` and call `haetty_guard_init HAETTY_TEST_TMP` and
  `haetty_guard PATH`; PowerShell dot-sources `scripts/test-guard.ps1`
  (`Initialize-HaettyGuard`, `Assert-HaettyPath`). An empty base variable or
  a path in the real HOME, `~/.config`, `~/.local`, `~/.claude`, XDG dirs,
  `%APPDATA%`, `%LOCALAPPDATA%` is refused
  before anything is written. Bases: Linux `/tmp/…`; Windows
  `%PUBLIC%\haetty-test` (the Windows temp folder is under `%LOCALAPPDATA%`).
  Claude Code in tests: an isolated home in the run directory and a dummy
  key only.

## Commits and reference frames (full rules)

- Commits and reference frames:
  - Each commit passes layer 1 and the tests of what it changes; a
    documents-only commit (`docs/`, `*.md`) layer 1 alone (the person,
    2026-12-24).
  - Once, right before the merge into `main`: the gate,
    `HAETTY_TEST_TMP=/tmp/haetty-test tools/check-range.sh --tip-only origin/main..HEAD`
    (Windows: `tools/check-range.ps1 origin/main..HEAD`) ending in
    "0 failing", and `scripts/e2e/run-all.sh` when code changed. A failing
    commit is fixed before the merge (the branch may still be rewritten);
    pushed history is never rewritten — a commit found failing later is
    recorded in HANDOFF.md instead.
  - `tools/known-gate-failures` lists the pushed commits known to fail on
    their own (stage T1); check-range reports them as KNOWN — only for the
    steps listed — and everything else as FAIL. **Adding, changing or
    removing an entry needs the user's approval for that entry**; never add
    a commit to make a range pass. Tag conditions use check-range "0
    failing" (KNOWN does not count; FAIL does).
  - An approved change of the outer design (DESIGN.md §2) puts the code and
    the updated reference frames into **one** commit whose message says
    "DESIGN §2 change, approved".
  - Only a reference-frame update without an intended change of the look
    (e.g. new fonts on the reference machine, a rendering fix that moves
    pixels) is a commit of its own, whose message says why the frames
    changed.
  - Update with `HAETTY_UPDATE_REFERENCE=1 cargo test reftest` (Linux) and
    the Windows test binary with `HAETTY_REFERENCE_DIR` (Windows); a rerun
    must report every frame identical on both.
