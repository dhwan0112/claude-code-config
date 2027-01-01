## scripts

### `scripts/dist-sizes.sh`

Prints the `dist` sizes (what the installers ship) and the stripped release sizes of haetty, for both targets. Runs in a heavy-job slot: at most two heavy jobs at once (`tools/heavy.sh`).

### `scripts/gate.sh`

The full gate (`CLAUDE.md`): fmt, build for both targets, clippy clean on both, all tests; then stripped sizes and linkage.

- Run it in the haetty folder of any checkout. It runs in a heavy-job slot (`tools/heavy.sh`) and sources `tools/machine.sh`.
- Prints `GATE fail=0` when everything passed, and `GATE STEP FAILED: …` for each step that did not.
- What it prints is short (7 lines when it passes, about 22 when two steps fail), and its whole output is kept in `$HAETTY_TEST_TMP/gate-last.log`: the script runs itself again (`HAETTY_GATE_INNER=1`) through `tools/gate-summary.sh --run`, which writes every line of the steps to that log and prints the summary (`docs/code/tools.md`, `tools/gate-summary.sh`). `HAETTY_GATE_VERBOSE=1` prints the whole output as before. The exit status is the steps' own.
- `HAETTY_TEST_TMP` (default `/tmp/haetty-test`) is the base for test run folders. Tests put Unix sockets under it (`<base>/haetty-test-<pid>-<ns>/<test>/rt/haetty/daemon.sock`), and a long base overflows the 108-byte socket path limit (`path must be shorter than SUN_LEN`). The gate refuses a base longer than 32 characters.
- The native-only build (`DESIGN.md §10.4`) has no libghostty in the graph and builds with no Zig on PATH. It is linked by the system `cc` (the Zig linker of `.cargo/config.toml` needs Zig), so its glibc floor is not checked. It has its own target directory, so the default build's cache stays as it is.
- Clippy runs once per target and is judged on its own output (a second run could replay cached warnings or not). Our crates' sources are touched first so every warning is reported, not only fresh ones.
- The self-test loop (the step "the wait, candidate, docs, … checks catch their old mistakes") runs `tools/test-NAME.sh` for `check-waits`, `candidate-check`, `check-range-store`, `check-range-tip`, `check-docs`, `msg-check`, `known-gate-judge`, `check-comments`, `hooks`, `gate-summary`, `check-hook-deps`, `check-test-portability`, `check-frames` and `release`, and fails the gate on the first `FAIL`. The Linux gate runs `tools/check-test-portability.py` as a step, and has no step for `tools/check-frames.sh`: `reftest::every_scene_has_a_windows_frame_or_a_line_in_pw` (a `cargo test`, Unix only) is the same rule on the scenes of the build, and `tools\gate.ps1` runs the script because that test does not exist there.
- Test result: a failing test prints `FAILED` / `panicked`, a compile error `error[...]` or `error:`. The check greps a here-string, not a pipe: under `pipefail` an early `grep -q` match would end the pipe's `echo` with SIGPIPE and turn the result.

### `scripts/mem-peak.sh`

```text
scripts/mem-peak.sh LABEL CMD [ARGS]
```

Runs `CMD` in a heavy-job slot and reports its memory peaks, sampled every second:

- `tree`: the summed RSS of `CMD` and all its descendants (the job itself). Shared pages are counted per process, so it is an upper bound.
- `system`: `MemTotal - MemAvailable` (what cannot be given back; page cache does not count), its value before the job and its peak during it.

Output is one line `MEMPEAK LABEL: …` at the end; the samples go to `$HAETTY_MEMPEAK_LOG` if set.

### `scripts/record-edits/drive.sh`

```text
. drive.sh NAME
```

Sourced from bash to drive a `host.sh` window. Afterwards: `typ TEXT`, `key KEYS`, `scr [ROWS]`, `shot NAME`.

### `scripts/record-edits/host.sh`

```text
host.sh NAME COLS ROWS
```

Runs inside `scripts/e2e/xvfb.sh`. A dev instance window over a fresh test repository (`scripts/record-edits/mkrepo.py`), for recording a real Claude Code's edit blocks (stage PD's replay set; see `scripts/record-edits/README.md`). It is kept until `$W/stop` exists; `drive.sh` drives it.

### `scripts/test-guard-selftest.ps1`

```text
powershell -ExecutionPolicy Bypass -File scripts\test-guard-selftest.ps1
```

Self-test of `scripts/test-guard.ps1` under both Windows PowerShell 5.1 (`powershell.exe`, what `windows-smoke.ps1` is run with) and PowerShell 7 (`pwsh`). `tools\gate.ps1` runs it with `pwsh`; each child script is handed on as `-EncodedCommand`, because Windows PowerShell 5.1 passes a `-Command` text on without its double quotes, and a child's line on the error stream must not stop this script.

It writes only in `haetty-test-<its PID>-guard-selftest` in the test folder (`Get-HaettyTestBase`) and removes it. The folder is its own (two self-tests at once do not remove each other's files) and is named like a test process's folder, so the sweep takes what a stopped run left.

Each base must be refused or accepted as stated, also with a `\\?\` or `\\.\` in front. The real home, `%APPDATA%`, `%LOCALAPPDATA%`, `%PUBLIC%` and `C:\Users` are never an input: each child gets false ones inside the self-test's folder (`HAETTY_REAL_*` and the plain variables, in the child only). Refusals are asked of `Assert-HaettyTestBase`, which makes nothing; the three that go through `Initialize-HaettyGuard` have `New-HaettyTestFolder` replaced by one that throws. So a broken guard leaves nothing in the real home. It checks:

- the sweep: a kept run with an ended owner (a read-only file inside), one whose owner's PID now belongs to a younger process, and an ended test process's folder go; a live owner's and fresh ones stay;
- a base over `HAETTY_TEST_TMP_MAX_MB` refuses; a file with three more hard links counts once (600000 bytes stay under a limit of 1 MB), a copy of it with a link of its own counts a second time (over it); a size that cannot be measured (`Add-Type` builds nothing, no handler on the stack) stops the script and does not count as empty;
- the output folder of the long runs (`Get-HaettyOutDir`): the default, a full and a relative `-OutDir`, and four below the false users' and public folders, which are refused; nothing is made;
- `Wait-HaettyProcess` returns an ended process's exit code and kills one past its limit (137);
- the whole environment (`Set-HaettyRunEnv`, `Assert-HaettyRunEnv`): `ProgramFiles` moved alone is refused (a child takes it from `ProgramW6432`) and `Set-HaettyClaudeGuard` repairs it, dropping a PATH folder with a `tailscale.exe` outside the run. With `USERPROFILE`, `HOME` and `CLAUDE_CONFIG_DIR` outside before the guard, the Claude Code folder a child takes after it is inside the run (`CLAUDE_CONFIG_DIR`, else `USERPROFILE`'s, else `HOME`'s `.claude`: haetty's order; `RULES #150`);
- from the complete environment, each half is refused again: `ProgramW6432`, `ProgramFiles(x86)`, `CommonProgramW6432`, `HOMEDRIVE`+`HOMEPATH`, `USERPROFILE`, `HOME`, `LOCALAPPDATA` outside; a `tailscale.exe` or `haetty.exe` on PATH outside; no `HAETTY_SSH_CONFIG`, `GIT_CONFIG_GLOBAL` or `GIT_CONFIG_SYSTEM`; `SSH_AUTH_SOCK` set; `CLAUDE_CONFIG_DIR` outside; `PSModulePath` with a folder of the real profile. `NUL` and `GIT_CONFIG_NOSYSTEM` pass;
- `Restore-HaettyEnv` removes what was unset;
- `ssh -G` with Windows' and Git's `ssh.exe` and the guard's `HAETTY_SSH_CONFIG` names an identity and known_hosts files inside the run and no agent.

### `scripts/test-guard.ps1`

Test isolation for PowerShell scripts. Dot-source it, then:

```text
Initialize-HaettyGuard -Name HAETTY_TEST_TMP   # the NAME of the environment variable holding the base
Assert-HaettyPath $path                        # before writing or removing $path
Set-HaettyClaudeGuard                          # no claude outside the run directory on PATH; markers removed
Complete-HaettyRun $rc                         # at the end: the run directory goes when $rc is 0
Wait-HaettyProcess -Seconds 20 $proc           # the only wait for a process: its exit code, or 137 after a kill
```

Same rules as `scripts/test-guard.sh` and `crates/haetty-testkit` (`RULES #138`, `#139`).

- `Initialize-HaettyGuard` throws when the variable is unset, empty or not a fully qualified path (a relative base, or `C:foo`, lands in the current folder), or when the base is, or is inside, the real `%USERPROFILE%`, `~\.config`, `~\.local`, `~\.claude`, `%APPDATA%` or `%LOCALAPPDATA%`; so `%TEMP%` is refused. A base in `%SystemDrive%\Users` or `%PUBLIC%` is refused too: Windows Search adds a rule for every git repository there (`docs/pitfalls.md`). It creates the run directory `$env:HAETTY_RUN` (`base\haetty-run.<random>`); nested scripts share the run directory of the outer one.
- `Get-HaettyTestBase` is the one place of the PowerShell default: `HAETTY_TEST_TMP` when set, else `%SystemDrive%\haetty-test`, after the same checks. It creates nothing. A folder that cannot be made is an error that names it (`New-HaettyTestFolder`, with .NET's `CreateDirectory`: `New-Item -Force` reports success for a folder below a file and makes none); no other folder is tried.
- `Get-HaettyOutDir $given $leaf` is the output folder of the two long runs (`tools\overnight-soak.ps1`, `tools\windows-catchup.ps1`): `-OutDir` when given (a relative one from the current folder), else `%SystemDrive%\haetty-night\<leaf>`. One in `%SystemDrive%\Users` or `%PUBLIC%` is refused, for the same reason as a test folder there: the night run keeps a checkout and a build in it. It creates nothing.
- After those checks `Initialize-HaettyGuard` removes the variables a haetty tab gives the programs in it (`Clear-HaettyInherited`: `HAETTY_SESSION_ID`, `HAETTY_PROXY_DIR`, `HAETTY_PROXIED`, `HAETTY_CLAUDE_SETTINGS`, `HAETTY_IDE_PORT`; what `scripts/e2e/lib.sh` unsets on Linux) and Claude Code's (`CLAUDECODE`, `CLAUDE_CODE_*`). A script started from a Claude Code that runs in a stable haetty tab got them otherwise, and the dev proxy, seeing `HAETTY_PROXIED`, passed the fake claude on without `--settings` (2026-12-22: `sidebar.ps1` failed 4 checks).
- The real directories are taken once, before a test points `USERPROFILE`, `HOME`, `APPDATA` or `LOCALAPPDATA` into its run directory, and exported (`HAETTY_REAL_*`) so nested scripts protect the same real ones. Only the guard's self-tests give false ones, to their own children; no other script changes `HAETTY_REAL_*`.
- `Test-HaettyAbsolute` accepts a drive-qualified (`C:\...`) or UNC (`\\server\share`) path. It does not use `[IO.Path]::IsPathFullyQualified`: Windows PowerShell 5.1 (.NET Framework) lacks it, and there the failed call let a relative base through (stage S4).
- `Assert-HaettyPath` throws for every path outside the run directory.
- Sweep: `Initialize-HaettyGuard` first runs `Invoke-HaettySweep` on the base. A kept run folder (`haetty-run.*`) older than `HAETTY_KEEP_HOURS` (24) goes once its owner ended (the PID in its `.owner` file; a process that started after the folder was made is another one with a reused PID). A test process's `haetty-test-<pid>-*` folder goes an hour after that process ended. Then it throws while the base holds `HAETTY_TEST_TMP_MAX_MB` (4096) or more. The base counts whole: with the default, `%SystemDrive%\haetty-test`, the folders other sessions keep below it count too, and a run can be refused because of theirs. `Get-HaettyTreeBytes` counts a file with several hard links once, by its volume and file id, as `du` does; a size that cannot be measured refuses too.
- `Wait-HaettyProcess` waits at most `-Seconds` for each process (a Process object, or a PID held through `Hold-Process`: a PID older than the calling script is refused and returns 0 without waiting), kills the ones still running through the held handle and says so.
- `Complete-HaettyRun` removes the run directory (read-only files included) when the script ends well and is the one that made it. A failed run keeps it and says where; `HAETTY_KEEP_RUN=1` keeps every run.
- `Set-HaettyClaudeGuard` drops every PATH folder outside the run directory that holds a claude (`claude.exe`, `.cmd`, `.bat`, `.ps1` or npm's extensionless file), removes `CLAUDECODE`, `CLAUDE_CODE_*` and `CLAUDE_*SESSION*`, and throws when a claude outside the run directory is still found.
- `Set-HaettyClaudeGuard` then calls `Set-HaettyRunEnv`. Windows refills one variable from another (a 64-bit child's `ProgramFiles` from `ProgramW6432`, `CommonProgramFiles` from `CommonProgramW6432`; a 32-bit child's from the (x86) ones), and Git, ssh and PowerShell each take the profile from a different variable, so the whole family moves at once. Every variable of `Get-HaettyRunEnvNames` that is not already inside the run directory gets a folder of it:
  - the ProgramFiles family (empty folders; `HAETTY_REAL_PROGRAMFILES` keeps the real one for finding Git);
  - `USERPROFILE`, `HOME`, `HOMEDRIVE` with `HOMEPATH` (one profile tree, its `AppData\Local` and `AppData\Roaming` as `LOCALAPPDATA` and `APPDATA`);
  - `HAETTY_SSH_CONFIG` (a config whose `Host *` names an identity, known_hosts files and no agent in the run directory);
  - `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_SYSTEM` (empty files; `NUL` is taken as well).
  - `SSH_AUTH_SOCK`, `SSH_AGENT_PID`, `CLAUDE_CONFIG_DIR` and `XDG_CONFIG_HOME` outside the run are removed; PATH loses the folders outside the run directory and `CARGO_TARGET_DIR` that hold a tailscale or a `haetty.exe`; `PSModulePath` loses those in the real profile (Windows PowerShell would load modules from the person's Documents).
  - `CARGO_HOME`, `RUSTUP_HOME`, `HAETTY_TOOLS` and `ZIG_GLOBAL_CACHE_DIR` are pinned first to the real ones (`HAETTY_REAL_*`), which the toolchain needs.
- `Assert-HaettyRunEnv` then starts `cmd.exe` (64-bit, and 32-bit where Windows has it) and throws unless what that child sees passes `Get-HaettyRunEnvRefusal`. `Save-HaettyEnv` and `Restore-HaettyEnv` keep and put back the family (an unset variable is removed again, not left empty).
- `TEMP` and `TMP` stay the real ones on purpose: nothing the guard keeps tests away from (the ssh configuration and keys, `~\.claude`, Tailscale, git's configuration) is read through them. What lands there is the toolchain's scratch, unit tests' own files named with their PID, and haetty's state and config folders when a test removes `LOCALAPPDATA` or `APPDATA` without `HAETTY_STATE_DIR` or `HAETTY_CONFIG_DIR` (`%TEMP%\haetty-dev` and the like, not the installed haetty's `%LOCALAPPDATA%\haetty`).
- `Stop-HaettyDaemon $Exe` stops the daemon this run started: holds the PID that `<exe> status --json` reports for this run's own pipe through `Hold-Process` (checking start time and binary path on the held handle before ending it). `$env:HAETTY_SOCKET` must be set and name a pipe with `-test` or the run's id in it, so the stable instance's pipe is never used. Never by process name.

### `scripts/test-guard.sh`

Test isolation for shell scripts (Linux, WSL, Git Bash). Source it, then:

```text
haetty_guard_init HAETTY_TEST_TMP    # the NAME of the variable holding the base directory
haetty_guard "$path"                 # before writing or removing $path
```

Same rules as `crates/haetty-testkit` and `scripts/test-guard.ps1`. The real home is the one at the time the file is sourced (`HAETTY_REAL_HOME`, if set, wins), so source it before a script points `HOME` at a test home.

- `haetty_guard_init VARNAME` refuses (exit 3) when the variable is unset, empty or not an absolute path (a relative base lands in the current folder, e.g. the repository; `C:/…` counts only in Git Bash), or when the base or the run directory it creates there is, or is inside, the real `HOME`, `~/.config`, `~/.local`, `~/.claude`, `$XDG_{CONFIG,DATA,STATE}_HOME`, `%APPDATA%` or `%LOCALAPPDATA%` (Git Bash). In Git Bash a base in `%SystemDrive%\Users` or `%PUBLIC%` is refused too, as in `test-guard.ps1` (`_haetty_indexed`; elsewhere it names nothing). It creates the run directory `$HAETTY_RUN` (`base/haetty-run.XXXXXX`) and exports it; a `$HAETTY_RUN` already inside the base is reused (nested scripts).
- The real directories are taken once, before a test points `HOME`, `XDG_*` or `APPDATA` into its run directory, and exported, so nested scripts protect the same real ones. Under WSL the Windows profile is a real home too.
- `haetty_guard PATH` refuses every path outside `$HAETTY_RUN`.
- `_haetty_norm`: absolute, normalised (`.` and `..` resolved lexically), no trailing slash; the path need not exist. In Git Bash it compares Windows paths, lower-cased (`C:/users/…`), via `cygpath -m -a`, not `cygpath -u`, which maps the Windows temp folder to `/tmp` and so hides `%LOCALAPPDATA%\Temp`.
- `_haetty_inside PATH DIR`: whether `PATH` is, or is inside, `DIR`.
- `_haetty_cleanup`: the run directory goes (read-only folders included) when the script that made it ends well. A failed run keeps it for a look and says where; `HAETTY_KEEP_RUN=1` keeps every run.
- `haetty_sweep BASE`: removes a kept `haetty-run.*` folder older than `HAETTY_KEEP_HOURS` (24) whose owner PID (its `.owner` file) is gone, and a `haetty-test-<pid>-*` folder an hour after that PID ended (off Linux and macOS, by age only: 24 hours). On macOS `ps` says whether the owner runs; where `ps` cannot run (a sandboxed shell), no folder with an owner goes. In Git Bash the `.owner` file holds the shell's Windows number, which `Invoke-HaettySweep` reads too; the owner counts as running when Git Bash or Windows (`ps -W`, asked once per sweep) has its number, and when Windows cannot be asked no folder with an owner goes. Returns 1, refusing, while the base holds `HAETTY_TEST_TMP_MAX_MB` (4096) MB or more. The size is `du`'s: a file with several hard links counts once (`scripts/test-guard.ps1` does the same by file id); a copy counts again. The self-test has both cases.
- `haetty_reap SECONDS PID...`: waits at most `SECONDS` for each PID, says so and kills (`KILL`) one still running, and returns the exit status of the last one waited for.
- `haetty_guard_claude`: a test never starts the installed claude. Every PATH folder outside the run directory that holds a `claude` is dropped, then checked (a script that needs a claude puts a fake one in its run directory). A `zig` found only in a dropped folder stays reachable through a link in the run directory (a test build of libghostty needs it).
- `haetty_stop_daemon BIN [SIGNAL]` (default `TERM`): stops the daemon this run started, by the PID that `BIN status --json` reports for this run's own socket (`HAETTY_SOCKET`, `CCTERM_SOCKET` or `XDG_RUNTIME_DIR` inside `$HAETTY_RUN`; anything else is refused, it could be the stable instance's). Never by name: no `pkill` or `killall` (`CLAUDE.md`: the stable instance is never signalled).

### `scripts/windows-smoke.ps1`

```text
$env:HAETTY_TEST_TMP = "$env:SystemDrive\haetty-test"
powershell -ExecutionPolicy Bypass -File windows-smoke.ps1
```

The haetty Windows smoke test. Copy it with `test-guard.ps1` next to `haetty-headless.exe` and run it. Each check prints PASS/FAIL; the full screen of a failed check is shown. It runs in a heavy-job slot, Linux and Windows together (`tools/heavy.ps1`).

- Isolation (`test-guard.ps1`): files are written only in a fresh run directory under `$env:HAETTY_TEST_TMP` (refused when unset, empty, or inside your profile, `%APPDATA%` or `%LOCALAPPDATA%`). Claude Code runs there with its own home and a dummy API key, never with your account or `~\.claude`.
- Checks: which ConPTY host is used (expect `conpty embedded 1.25...`); plain output, wide characters and exit code; typing into an interactive shell; resize reaching the child; Claude Code if installed (fullscreen renderer, modes and keys) in an isolated home with onboarding done and the project trusted.
- Claude Code on Windows keys projects with forward slashes; the trust entry is written in both forms.

### `scripts/zig-mode.sh`

```text
HAETTY_TEST_TMP=/tmp/haetty-test scripts/zig-mode.sh [PROFILE...]   (default: dev test release dist)
```

Reports which Zig optimize mode `libghostty-vt-sys` builds with, per cargo profile, from the zig command itself: a `zig` shim first on PATH logs its arguments and runs the real zig. Each profile builds `libghostty-vt-sys` afresh in its own target directory under `$HAETTY_RUN`; the Ghostty checkout is reused through `GHOSTTY_SOURCE_DIR` (no network). Takes a few minutes per profile. It runs in a heavy-job slot (`tools/heavy.sh`).

### `scripts/record-edits/mkrepo.py`

```text
mkrepo.py DIR HOOKLOG
```

Stage PD: makes the test repository for the real Claude Code recordings (synthetic content only).

### `scripts/record-edits/pack.py`

```text
pack.py SRC DST COLS ROWS RENDERER
```

Stage PD: puts one recording into the replay set: the raw output and its timing, and the edit tools' hook input reduced
to what the inline diff uses, with personal strings replaced by filler of the same length.
