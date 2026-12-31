# 2026-12-31: refusing literal account names in home paths (item 157)

Branch `windows/2026-12-31-home-path-check`, on `main` `f20e9076`. The person approved pushing this branch on
2026-12-31 (item 157: `"승인"` to pushing the home-path check with its one-line `tools/hooks/pre-commit.sh` call;
merging to `main` waits for an independent read and a separate question).

## Why

Seven lines in six tracked documentation files on `main` had held a literal Windows home-folder path before `b136930d`
replaced them with `%USERPROFILE%`, `$env:USERPROFILE`, or `<user>`. Nothing in `tools/hooks/pre-commit.sh` checked
staged files for Windows or Linux home paths carrying a real account name, and a check must not store the machine's
own account name in the repository or print that name into hook output that may later be pasted into a log or record.

## What changed

- `tools/check-home-paths.py` scans explicit paths passed after `--` (used by `tools/hooks/pre-commit.sh` on staged
  files) or, when called without file arguments, every tracked file returned by `git ls-files -z`.
  - Patterns matched: Windows `C:\Users\<name>` and `C:/Users/<name>` (including escaped `\\` and `\\\\`), WSL
    `/mnt/<drive>/Users/<name>`, macOS `/Users/<name>`, Claude project-folder slugs `C--Users-<name>`, stripped
    `C:Users<name>AppData`, and Linux `/home/<name>` (excluding variable prefixes such as `$W/home/...` and
    `${HAETTY_RUN}/home/...`).
  - Runtime account check: also checks the committing machine's own `Path.home().name`, `USER`, and `USERNAME` after
    `Users` or `/home/`, so non-ASCII account names are caught without storing any account name in the script.
  - Redaction of the committing machine's own name: when a failure matches the committing machine's runtime account
    name (case-insensitively, whether matched by the general regex or by the runtime regex), the failure line prints
    only `FILE:LINE: home path with this machine's account name` and omits both the account name and the matched path
    snippet, so hook output never leaks the machine's account name into a terminal log or report.
  - Allowlist (`ALLOW`): Windows shared folders (`Public`, `Default`, `Default User`, `All Users`), documentation
    placeholders (`USER`, `USERNAME`, `you`), and existing unit-test dummy names (`me`, `u`, `u2`, `U`, `a`, `p`, `x`,
    `KIMTES~1`, `someone`, `user`, `meow`, `O'Neil`, `O''Neil`, `AXOLOTL_REPO`).
- `tools/hooks/pre-commit.sh`: one line calling `"${HAETTY_PYTHON:-python3}" -I tools/check-home-paths.py -- "${staged[@]}"`.
  `tools/check-protected.sh` and `tools/protected-paths` are not touched.
- `tools/test-check-home-paths.sh` (31 checks) and `tools/test-hooks.sh` (two staged-script cases, 88 checks in total).

## What the caps on the sixteen older files mean when editing them

Sixteen tracked files at `f20e9076` (four under `crates/haetty-gui/src/`, two under `docs/design/`, and ten under
`docs/history/`) already hold pre-existing Linux or Windows home paths under `kim`, `Kim`, or `kim-tasks`. Rather than
putting `kim` in the global allowlist (which would let new files introduce such paths), `EXISTING` records a per-file
`(path, name): max_count` cap for each of those sixteen files:

1. **Unrelated edits to any of the sixteen files pass** as long as the count of `kim` / `Kim` / `kim-tasks` home paths
   in that file stays at or below its recorded count and no other real account name is added.
2. **Adding even one more `kim` home path to one of those sixteen files fails** (`seen[name] > max_count`), and adding
   a `kim` home path to any other file in the repository fails at once (`max_count` is `0`).
3. **Adding any other real account name (including the committing machine's own account name) to any of the sixteen
   files fails at once**, because its cap in every file is `0`.
4. **Renaming or splitting one of the sixteen files, or copying a capped line into another file, fails** unless the
   copied path is replaced with `~`, `$HOME`, `%USERPROFILE%`, or `<user>` (or `EXISTING` is updated with the move).
5. **Removing an old literal path from one of the sixteen files passes**; lowering or removing that file's entry in
   `EXISTING` in the same commit keeps the removed occurrence from returning later.

## Checked on Windows

- `python3 -I tools/check-home-paths.py` on the tracked tree: `0` problems in `1680` files (`rc 0`).
- Planted a literal Windows home path in `docs/NORTH-STAR.md`: `check-home-paths.py` `rc 1` and
  `git -c core.hooksPath=haetty/tools/hooks commit` `rc 1` (`NOT COMMITTED`).
- `tools/test-check-home-paths.sh`: `31 passed, 0 failed` (including redaction of both ASCII and non-ASCII runtime
  account names).
- `tools/test-hooks.sh`: `88 passed, 0 failed`.
- `tools/check-comments.sh`, `tools/check-docs.py`, `tools/check-exec.sh`, and `shellcheck`: `rc 0`.
