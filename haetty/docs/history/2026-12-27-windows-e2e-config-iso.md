# Windows e2e config folder isolation (twin of `haetty/e2e-config-iso`)

Date: 2026-12-27
Branch: `windows/2026-12-27-e2e-config-iso-win` (from `origin/main` `efac9f67`)

## Audit of `scripts/e2e/windows/*.ps1` on `main`

On Windows (`crates/haetty-proto/src/paths.rs`), `paths::config_dir()` reads `HAETTY_CONFIG_DIR` first and otherwise
falls back to `%APPDATA%\<haetty|haetty-dev>` (`paths::state_dir()` likewise reads `HAETTY_STATE_DIR` first and
otherwise `%LOCALAPPDATA%\<haetty|haetty-dev>`).

All 51 files under `scripts/e2e/windows/` on `main` were audited:

- 30 scripts use `lib.ps1`'s `New-HaettyRun`, which sets `HAETTY_CONFIG_DIR = "$w\cfg"`, `HAETTY_STATE_DIR = "$w\state"`,
  and calls `Set-HaettyClaudeGuard` (`APPDATA` and `LOCALAPPDATA` under `$run\profile\AppData`).
- 10 scripts call `Set-HaettyClaudeGuard` directly and also set `HAETTY_CONFIG_DIR` on their own lines inside `$W`.
- 4 scripts call `Set-HaettyClaudeGuard` and invoke `cargo test` or `sshd.ps1` (`HAETTY_CONFIG_DIR = "$Dir\rcfg"`).
- 7 helper/self-test files start no `haetty.exe` and are listed in `$NoGuard` (or dot-sourced after `New-HaettyRun`).

None of the 51 scripts on `main` read the real config folder in clean shells, while two gaps existed in the Windows
guard and static gate:

1. **`scripts/test-guard.ps1` (`Set-HaettyRunEnv` and `Get-HaettyRunEnvRefusal`)**: `tools/check-test-env.ps1` accepts a
   script guarded by `Set-HaettyClaudeGuard` or `Enter-HaettyTestEnv` without `New-HaettyRun`, relying on `APPDATA` and
   `LOCALAPPDATA` being redirected into `$run`. However, `Set-HaettyRunEnv` stripped `CLAUDE_CONFIG_DIR` and
   `XDG_CONFIG_HOME` when outside `$run` while leaving an inherited `HAETTY_CONFIG_DIR`, `HAETTY_STATE_DIR`, or
   `XDG_STATE_HOME` untouched, and `Get-HaettyRunEnvRefusal` did not refuse them when outside `$run`.
2. **`tools/check-test-env.ps1`**: static checking caught scripts lacking the guard and unpaired `USERPROFILE`/`HOME` or
   `ProgramFiles`/`ProgramW6432` changes, but did not refuse a guarded script, child `ProcessStartInfo`, or hashtable
   that restored `HAETTY_CONFIG_DIR`, `HAETTY_STATE_DIR`, `APPDATA`, `LOCALAPPDATA`, `USERPROFILE`, `HOME`,
   `CLAUDE_CONFIG_DIR`, `XDG_CONFIG_HOME`, or `XDG_STATE_HOME` from `HAETTY_REAL_*` (`real-runs.ps1`'s `$script:Person`
   hashtable for `-Real` being the one documented RULES #150 exception, while `New-HaettyRun` keeps `HAETTY_CONFIG_DIR`
   and `HAETTY_STATE_DIR` inside `$W`), nor removing `APPDATA` or `LOCALAPPDATA` without `HAETTY_CONFIG_DIR` or
   `HAETTY_STATE_DIR` (which makes `paths.rs` fall back to `std::env::temp_dir()` outside the run folder).

## Changes

- `scripts/test-guard.ps1`: added `HAETTY_CONFIG_DIR`, `HAETTY_STATE_DIR`, and `XDG_STATE_HOME` to
  `Get-HaettyRunEnvNames`, `Set-HaettyRunEnv` (removing values outside `$run` while preserving values inside `$run`),
  and `Get-HaettyRunEnvRefusal` (refusing values outside `$run`).
- `scripts/test-guard-selftest.ps1`: verified in both `powershell.exe` and `pwsh.exe` that outer `HAETTY_CONFIG_DIR`,
  `HAETTY_STATE_DIR`, and `XDG_STATE_HOME` values are stripped so child folders stay inside `$run`, values inside `$run`
  are preserved, and `appdata-outside`, `haetty-config-outside`, `haetty-state-outside`, `xdg-config-outside`, and
  `xdg-state-outside` are all refused by `Assert-HaettyRunEnv`.
- `tools/check-test-env.ps1` and `tools/test-check-test-env.ps1`: added static checks and self-tests refusing
  assignments from `HAETTY_REAL_*` to config/state/profile variables (with `$RealExempt` for `real-runs.ps1`'s
  `script:Person` and stale-exemption enforcement) and refusing `APPDATA`/`LOCALAPPDATA` removal without
  `HAETTY_CONFIG_DIR`/`HAETTY_STATE_DIR`.

## Verification

- `scripts/test-guard-selftest.ps1`: PASS (0 failed, both `powershell.exe` and `pwsh.exe`).
- `tools/test-check-test-env.ps1`: PASS (0 failed, repository scan 0 findings).
- `tools/check-comments.sh`, `tools/check-protected.sh`, `tools/check-docs.py`, `tools/hooks/pre-commit.sh`,
  `tools/stage/msg-check.sh`: all PASS; 0 UTF-8 BOM, LF line endings.

## Review follow-up

- `tools/check-test-env.ps1`: inspects every assignment to a name in a script, child environment, or hashtable rather
  than only the first, so a safe first assignment followed by a later assignment from `HAETTY_REAL_*` is refused at the
  later line, and recursively unpacks `ArrayLiteralAst`, `ArrayExpressionAst` (`@( )`), and parenthesised array lists in
  `Remove-Item` and `Set-Item`/`New-Item` arguments.
- `tools/test-check-test-env.ps1`: 54 passed, 0 failed (71 repository `.ps1` files, 0 findings).
