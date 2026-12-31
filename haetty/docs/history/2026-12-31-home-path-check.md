# 2026-12-31: refusing literal account names in home paths (item 157)

Branch `windows/2026-12-31-home-path-check`, on `main` `f20e9076`. The person approved pushing this branch on
2026-12-31 (item 157: `"승인"` to pushing the home-path check with its one-line `tools/hooks/pre-commit.sh` call;
merging to `main` waits for an independent read and a separate question).

## Why

Seven lines in six tracked documentation files on `main` had held a literal Windows home-folder path before `b136930d`
replaced them with `%USERPROFILE%`, `$env:USERPROFILE`, or `<user>`. Nothing in `tools/hooks/pre-commit.sh` checked
staged files for Windows or Linux home paths carrying a real account name, and a check must neither store a machine's
account name in the repository nor print any matched account name into hook output that may later be pasted into a log
or record.

## What changed

- `tools/check-home-paths.py` scans explicit paths passed after `--` (used by `tools/hooks/pre-commit.sh` on staged
  files) or, when called without file arguments, every tracked file returned by `git ls-files -z` (falling back to
  walking `haetty/` when run in an exported tree without `.git`).
  - Patterns matched:
    - Windows, Git Bash, Cygwin, WSL and macOS `Users` paths (case-insensitive `Users`): `C:\Users\<name>`,
      `C:/Users/<name>`, `C:\USERS\<name>` (including escaped `\\` and `\\\\`), `/c/Users/<name>`,
      `/cygdrive/c/Users/<name>`, `/mnt/c/Users/<name>`, `/Users/<name>`, `file:///Users/<name>`, Claude project slugs
      `C--Users-<name>`, and stripped `C:Users<name>AppData`.
    - Linux and WSL `home` paths: `/home/<name>`, `/var/home/<name>`, `file:///home/<name>`, `sftp://…/home/<name>`
      (`ssh://`, `scp://`), Claude project slugs `-home-<name>-`, `-I/home/<name>`, `-L/home/<name>`, `-isystem/home/<name>`,
      short flags `-[A-Za-z]/home/<name>`, `//wsl.localhost/<distro>/home/<name>`, and `\\wsl$\<distro>\home\<name>`
      (excluding shell-variable prefixes such as `$W/home/...` and `${HAETTY_RUN}/home/...`, and single-segment web
      files such as `/home/index.html` while still refusing `/home/<name>/...`), followed by path separators, quotes,
      whitespace, or punctuation including `]`, `>`, `|`, `*`, `?`, `#`, `&`, `!`, `}`, `@`, `=`, `%`, `$`, and `…`.
    - Unicode and leading-underscore account tokens (`(?:_+[^\W_]|[^\W_])(?:\w|[.~-])*`) so Hangul and other non-ASCII
      account names are caught on any machine, plus a runtime check (`(?![^\W_])` end boundary) against the committing
      machine's own `Path.home().name`, `USER`, and `USERNAME` (catching names with spaces as well) and UTF-16LE/BE
      decoding with or without a byte-order mark (including mostly-Hangul text).
    - Repository-relative and cwd-relative file paths are checked alongside file contents, and any matched account name
      in a printed file path is masked to `<user>`.
  - Zero account-name output: every refusal prints only `FILE:LINE: Windows|Linux home path with a literal account
    name` (with any account name inside `FILE` itself replaced by `<user>`) and never prints the matched account name
    or path snippet, so hook output pasted into logs or records cannot leak any account name.
  - Allowlist (`ALLOW`, after stripping trailing `.` so `/home/USER.` at the end of a sentence and single-quoted
    `'/home/u'`, `'C:\Users\me'`, and `/home/you's` pass): Windows shared folders (`Public`, `Default`, `Default User`,
    `All Users`), placeholders (`USER`, `USERNAME`, `NAME`, `you`, `user`, `username`, `name`, `runner`, `ubuntu`,
    `example`), and existing unit-test dummy names (`me`, `u`, `u2`, `U`, `a`, `p`, `x`, `KIMTES~1`, `someone`,
    `meow`, `O'Neil`, `O''Neil`, `AXOLOTL_REPO`, `새 이름`).
- `tools/hooks/pre-commit.sh`: one line calling `"${HAETTY_PYTHON:-python3}" -I tools/check-home-paths.py -- "${staged[@]}"`.
  `tools/check-protected.sh` and `tools/protected-paths` are not touched.
- `tools/test-check-home-paths.sh` (59 checks) and `tools/test-hooks.sh` (two staged-script cases, 88 checks in total).

## What the caps on the sixteen older files mean when editing them

Sixteen tracked files at `f20e9076` (four under `crates/haetty-gui/src/`, two under `docs/design/`, and ten under
`docs/history/`) already hold pre-existing Linux or Windows home paths under `kim`, `Kim`, or `kim-tasks`. Rather than
putting `kim` in the global allowlist (which would let new files introduce such paths), `EXISTING` records a per-file
`(path, name): max_count` cap for each of those sixteen files:

1. **Unrelated edits to any of the sixteen files pass** as long as the count of `kim` / `Kim` / `kim-tasks` home paths
   in that file stays at or below its recorded count and no other real account name is added.
2. **Adding even one more `kim` home path to one of those sixteen files fails** (`seen[name] > max_count`; if added
   above an existing occurrence, the occurrence past the cap is the line reported), and adding a `kim` home path to any
   other file in the repository fails at once (`max_count` is `0`).
3. **Adding any other real account name (including the committing machine's own account name) to any of the sixteen
   files fails at once**, because its cap in every file is `0`.
4. **Renaming or splitting one of the sixteen files, or copying a capped line into another file, fails** unless the
   copied path is replaced with `~`, `$HOME`, `%USERPROFILE%`, or `<user>` (or `EXISTING` is updated with the move).
5. **Removing an old literal path from one of the sixteen files passes**; lowering or removing that file's entry in
   `EXISTING` in the same commit keeps the removed occurrence from returning later.

## Checked on Windows

- `python3 -I tools/check-home-paths.py` on the tracked tree (`f20e9076` + this branch, and `origin/haetty/merge-1231e`
  `9d895e0e`): `0` problems (`rc 0`).
- Planted a literal Windows home path in `docs/NORTH-STAR.md`: `check-home-paths.py` `rc 1` and
  `git -c core.hooksPath=haetty/tools/hooks commit` `rc 1` (`NOT COMMITTED`).
- `tools/test-check-home-paths.sh`: `59 passed, 0 failed` (covering `/c/Users/...`, `/cygdrive/c/Users/...`,
  `file:///Users/...`, `C:\USERS\...`, WSL `//wsl.localhost/...` and `\\wsl$\...`, `/var/home/...`, `sftp://.../home/...`,
  `-home-<name>-`, `_<name>`, `-I/home/...`, `-isystem/home/...`, `-p/home/...`, individual `]`, `>`, `|`, `*`, `!`,
  `}`, `@`, `=`, `%`, `$`, `…` delimiters, `GET /home/<name>/...` vs `GET /home/index.html`, Hangul names without
  `USER` set, BOM and BOM-less UTF-16 files, single-quoted `'/home/u'` and `'C:\Users\me'`, `/home/USER.`,
  `/home/you's`, `/home/runner`, `/home/ubuntu`, `/home/NAME`, `/home/username`, exported trees without `.git`,
  file-path `<user>` masking, and zero account-name output).
- `tools/test-hooks.sh`: `88 passed, 0 failed`.
- `tools/check-comments.sh`, `tools/check-docs.py`, `tools/check-exec.sh`, and `shellcheck`: `rc 0`.
