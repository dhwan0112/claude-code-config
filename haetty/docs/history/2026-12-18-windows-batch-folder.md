# 2026-12-18: the batch file in a network folder, and the two "started" rows

Branch `windows/2026-12-18-bat` from `main` at `007d66d`, on kramers (cross-compiled, nothing run on Windows).
Section A of [2026-12-17-windows-left.md](2026-12-17-windows-left.md), the small rows without a decision.

## 1. The two rows marked "started 2026-12-17"

Both are finished in `main`, found by `git log -S` and `git merge-base --is-ancestor`:

| Row | Commit | What the code does |
|---|---|---|
| a hook or status-line payload with a byte order mark | `35a9646` "A JSON payload with a leading byte order mark is read" | `haetty_cc::json::Json::parse` strips one leading U+FEFF (`json.rs`); a lone mark or two marks are errors; tests in `json.rs` |
| `Client::disconnect()` alone does not end a connection on Windows | `068e3b3` "Client::disconnect() ends the connection on Windows too" | `disconnect` shuts the writer and puts an ended stream in its place; test module `disconnect` in `haetty-proto/src/client.rs` (Windows pipe) |

Both came in with the kr merge `0cd5ba4` or before it. The hook's output side (`report.rs`) was not touched. The State
cells now name the commits. What stays open is the Windows run of each.

## 2. A batch-file program in a network-path folder

### Cause, with evidence

- The record of PW4 ([2026-12-05-pw4.md](2026-12-05-pw4.md), the UNC row) saw it on a Windows run: a program given
  `\\localhost\C$\...` starts there, a batch-file program starts in `C:\Windows`, "`cmd.exe` refuses a network folder
  as its own and says so in the tab". `crates/haetty-gui/tests/worker.rs` (the UNC test) asserts exactly this: the
  program behind `claude.cmd` starts in `%SystemRoot%` (or in the folder, when the person turned cmd's check off).
- The code path: `haetty-pty/src/win/mod.rs` `build_cmdline` writes every `.cmd` or `.bat` program as
  `"%ComSpec%" /e:ON /v:OFF /d /s /c "<batch> <args>"`, and `create_process` gives `CreateProcessW` the spec's folder
  unchanged as the current directory. `CreateProcessW` itself takes a network folder (the native program in the same
  test starts in it); the process that refuses is `cmd.exe`, which on start finds a UNC current directory, prints
  "UNC paths are not supported. Defaulting to Windows directory." and changes to `%SystemRoot%`. The batch file's own
  commands then run there. No other program goes through `cmd.exe`, so no other program is affected.
- `cmd.exe` also refuses `cd \\server\share` inside a running batch file, so a different command line cannot reach
  the folder either.

### What a fix would have to do, and why none is made

A side-effect-free way to give a batch file a network folder as its current folder does not exist: `cmd.exe` takes
only a drive-letter folder. The ways that do reach it:

| Option | Effect | Side effect that outlives the tab |
|---|---|---|
| a. leave it (today) | the batch file runs in `C:\Windows`, cmd's message is in the tab, README says so | none |
| b. refuse to start | a batch file with a network folder fails at start with a clear message | none; the program does not run (PW4 named it as "the other way") |
| c. `cmd /c pushd "\\server\share\dir" && call batch args & popd` | the batch file runs in the folder on a temporary drive letter | the letter and the connection stay until `popd`, so a tab killed meanwhile (the job object ends the process) leaves a mapped drive in the logon session; the exit code and the quoting rules of `build_cmdline` (RULES on batch arguments) change |
| d. the person sets cmd's `DisableUNCCheck` in the registry | cmd keeps the UNC folder | their machine's setting, not haetty's to change |

The task's rule is to stop where the only real fixes have lasting side effects, and the records never decided to map a
drive. So no production code changed. A pure helper for "does cmd refuse this folder" would be unused by (a) and is not
added; if the person picks (b), it is the one function plus the start check described below.

### Behaviour per case, today and under (b), the only option without a side effect

| Case | Today | Under (b), if chosen |
|---|---|---|
| a `.bat`/`.cmd` in a UNC folder (`\\server\share\p`) | starts in `C:\Windows` with cmd's message | refused at start with a message naming the folder |
| a mapped drive letter (`Z:\p`, mapped to a share) | a normal drive folder: cmd accepts it, starts there (the mapping belongs to the user's logon session; a daemon started from another session or elevated may not see it: assumption) | unchanged |
| a long path (over 260 characters, or `\\?\C:\...`) | `CreateProcessW` takes a long folder only through the `\\?\` form; cmd treats a `\\?\` folder as a network-style path and also falls back to Windows' folder (assumption, not run) | `\\?\UNC\...` and `\\?\C:\...` refused too, or only the first: the Windows PC decides after running it |
| a folder that no longer exists | `CreateProcessW` fails with the folder error before cmd starts: "CreateProcessW(...)" in the session's start error, for every program | unchanged, checked before the UNC rule |
| any program that is not a batch file | unchanged, starts in the folder | unchanged |

### Assumptions for the Windows PC

1. `cmd.exe` falls back to `%SystemRoot%` for a `\\?\C:\...` folder as it does for `\\server\share` (not seen; PW4 ran
   `\\localhost\C$` only).
2. A mapped drive is visible to the daemon's process (same logon session, not elevated differently).
3. No recorded case of a `DisableUNCCheck` machine other than the test's "or the folder itself" branch.

To run when (b) or another option is built: `cargo test -p haetty-gui --test worker` (the UNC test, needs
`\\localhost\C$` to be reachable) and `scripts/e2e/windows/tabs.ps1`.

## Verified

`git log -S`, `git merge-base --is-ancestor 35a9646 HEAD` and `068e3b3 HEAD` (both true); the code and test paths above
read. No Rust changed, so no cargo check ran. Not verified: everything about `cmd.exe`'s behaviour beyond what PW4's
record states; nothing ran on Windows.

## For the person

Item 12 of `docs/waiting-for-person.md`: leave it, refuse it, or map a drive.

Answered 2026-12-19: (a), leave it ("전부 권고대로", [2026-12-19-decisions.md](2026-12-19-decisions.md), 12). Nothing changes.
