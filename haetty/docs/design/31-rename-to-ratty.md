# 31. Renaming haetty to ratty after the north star (design only)

Set by the person on 2027-01-02: once the four points of [NORTH-STAR.md](../NORTH-STAR.md) are reached, the product
changes its name from **haetty** to **ratty**. Nothing is renamed before then. This file is the proactive audit of
every surface in the repository (`origin/main` `69948aed`, 0.14.0 candidate) so the rename runs cleanly and without
breaking self-hosting, cryptographic stores, remote bridges or release updates.

Precedent: the rename from `ccterm` to `haetty` on 2026-11-05 (`3a371870`, `0609702f`, `f0911aa1`, `f2f13a9d`; design
[§3.9](03-inner-identity-keys-product.md)). The codebase has grown roughly tenfold since then — adding the secret store,
WebAuthn, remote bridges, `remote install`, the tailnet listener and service units, MCP registration, shell
integration, macOS app bundles, and 325 binary reference frames — so several traps exist now that did not exist in
2026-11.

---

## 31.1 Central identity constants (`crates/haetty-proto/src/product.rs`)

One module already centralises most runtime names:

| Constant / function | Today (`haetty`) | Target (`ratty`) | Notes |
|---|---|---|---|
| `EXE` | `"haetty"` | `"ratty"` | Fallback when `current_exe()` is unavailable |
| `APP_ID` | `"io.github.dhwan0112.haetty"` | `"io.github.dhwan0112.ratty"` | Wayland `app_id`, X11 `WM_CLASS`, `.desktop`, hicolor icons, Windows `AppUserModelID`, macOS `CFBundleIdentifier` |
| `DISPLAY_NAME` | `"haetty"` | `"ratty"` | Window title, `.desktop` `Name`, Windows relaunch display name |
| `DIR` | `"haetty"` | `"ratty"` | Config, state, runtime socket/pipe directory name (`ratty` or `ratty-<instance>`) |
| `LEGACY_DIR` | `"ccterm"` | `"haetty"` | Point `migrate::run` at `haetty` (drop `ccterm` migration) |
| `ENV_PREFIX` | `"HAETTY_"` | `"RATTY_"` | With a one-release fallback to `HAETTY_*` that logs a rename warning once, as `CCTERM_*` did until stage K3b |
| `SESSION_ENV` | `"HAETTY_SESSION_ID"` | `"RATTY_SESSION_ID"` | Check whether hooks/children during a live transition need both or new-only (new daemon spawns new children) |
| `INSTANCE_ENV` | `"HAETTY_INSTANCE"` | `"RATTY_INSTANCE"` | Also read `HAETTY_INSTANCE` during the transition release |

---

## 31.2 Things that MUST NOT be blindly search-and-replaced (cryptographic & protocol traps)

1. **Keychain file headers and HKDF info strings (`crates/haetty-gui/src/keychain/store.rs`, protected area)**
   - `HEADER_1 = "haetty-keychain 1"`, `HEADER = "haetty-keychain 2"`, `WRAP_HEAD = "haetty-keychain 1"`.
   - `KEK_INFO = b"haetty keychain kek v1"`, `ITEM_INFO = b"haetty keychain item v1"`, `MAC_INFO = b"haetty keychain mac v1"`.
   - **Trap:** changing the HKDF `info` bytes makes every existing `keychain.txt` undecryptable even if the header is
     accepted.
   - **Rule:** either keep the v1/v2 KDF domain strings and accept `"haetty-keychain 2"` alongside a new header, or
     re-wrap on first unlock while keeping the v1 info constants for reading format 1/2 files.
2. **Windows WebAuthn relying party (`crates/haetty-gui/src/keychain/webauthn.rs`, protected area)**
   - `RP_ID = "keychain.haetty.invalid"`, `USER_ID = b"haetty-keychain"`, `CHALLENGE = "aGFldHR5LWtleWNoYWlu"` (base64
     of `haetty-keychain`).
   - **Trap:** FIDO2 / Windows Hello credentials and HMAC-secret salts are bound to `RP_ID` by the authenticator.
     Changing `RP_ID` invalidates every bound Windows Hello / security-key credential unless the user re-binds, or the
     store reads the `RP_ID` version from the file header (`haetty-keychain 2` → `keychain.haetty.invalid`,
     `ratty-keychain 3` → `keychain.ratty.invalid`).
3. **Terminal escape sequences (`crates/haetty-core/`)**
   - `OSC 7501` (`\x1b]7501;...`): numeric, name-independent — **stays `7501`**.
   - `TERM_PROGRAM = "haetty"` and `XTVERSION = concat!("haetty(", env!("CARGO_PKG_VERSION"), ")")` in
     `crates/haetty-core/src/lib.rs` (lines 28, 151) — change to `"ratty"` and `"ratty(...)"`, and update
     `crates/haetty-proto/src/bridge.rs` test expectations.
4. **Historical records (`docs/history/`, `docs/checks/`, past `CHANGELOG.md` entries, `tools/known-gate-failures`)**
   - Past history records and released changelog sections stay `haetty` (facts of their time, and `check-moved-lines.py`
     / historical commit references depend on them).

---

## 31.3 First-start migration (`crates/haetty-gui/src/migrate.rs` & `paths.rs`)

When `ccterm` became `haetty`, `migrate::run` only copied `config` and `tabs/*.tsv`. Since then `state_dir()` has grown
many durable user files. Audit of `paths::state_dir()` consumers across `crates/`:

- **Must copy (if absent in `ratty`):**
  - `config` (in `config_dir()`)
  - `tabs/*.tsv` and `tab-names.tsv` (saved tab sets and custom per-session tab names)
  - `keychain.txt` (design/22 secret store — see §31.2 trap 1 & 2!)
  - `devices` (`devicestore.rs`: favourites and recent devices)
  - `lessons.tsv` (fallback non-repo lessons in `state_dir()`)
  - `conversation-marks.tsv` (`convos.rs`: starred/marked conversations)
  - `tailnet-found.json` / tailnet allow list (the allow list lives in `config`, cached peers in `state_dir()`)
- **Can be rebuilt or left behind (ephemeral / caches / old logs):**
  - `conversations.idx`, `conversations-on-*.idx`, `fleet-on-*.json` (caches)
  - `conpty/`, `ui`, `portal-restore-token` (or copy the portal token so Wayland screen share does not re-prompt),
    `runs/`, `tasks/`, `orch/`, `transfers/`, `handoffs/`, `dispatch.json`, `update/`
- **Repository-local `.haetty/lessons.tsv` (`crates/haetty-cc/src/lessons.rs`, `panelview.rs`):**
  - Decide whether repositories move to `.ratty/lessons.tsv` with a fallback read of `.haetty/lessons.tsv` when `.ratty`
    is absent.
- **Side-by-side safety (self-hosting):**
  - Because socket/pipe (`ratty` vs `haetty`) and directories do not overlap, a running `haetty` window and daemon stay
    alive while `ratty` is installed, tested and first opened (`migrate::run` detects the old `haetty` socket/pipe and
    shows the hint without touching it).

---

## 31.4 Shell integration, Claude Code proxy, hooks, and MCP

1. **Claude Code & agent proxy (`crates/haetty-cc/src/proxy.rs`, `crates/haetty-daemon/src/lib.rs`)**
   - Proxy binary role matching (`"haetty" => Some(Role::Haetty)` → `"ratty"`, plus `claude` / `agy` / etc.).
   - Windows console helper literals: `WINDOWS_CONSOLE_EXE = "haetty-headless.exe"` → `"ratty-headless.exe"`,
     `WINDOWS_TARGET_FILE = "haetty.path"` → `"ratty.path"`, and stale-file cleanup list in `haetty-daemon/src/lib.rs`
     (lines 2099–2196: `"haetty.cmd"`, `"haetty.exe"`, `"haetty-headless.exe"`).
   - `crates/haetty-cc/src/ide.rs`: `IDE_NAME = "haetty"` → `"ratty"`.
   - `crates/haetty-cc/src/settings.rs`: hook & `statusLine` command injection uses the runtime binary path, so new
     tabs automatically inject `ratty hook <event>` and `ratty statusline`; warning messages and unit-test paths update
     to `ratty`.
2. **Shell integration (`crates/haetty-cc/src/shell.rs`, `crates/haetty-cc/src/shell/zshenv.zsh`)**
   - `ZDOTDIR_ENV = "HAETTY_ZSH_ZDOTDIR"` → `"RATTY_ZSH_ZDOTDIR"` (and inside `zshenv.zsh`).
   - `BASH_HOOK = "_haetty_path_first"` → `"_ratty_path_first"`.
   - `DIR_ENV = "HAETTY_PROXY_DIR"`, `POSIX_DIR_ENV = "HAETTY_PROXY_DIR_POSIX"`, `SETTINGS_ENV = "HAETTY_CLAUDE_SETTINGS"`,
     `PROXIED_ENV = "HAETTY_PROXIED"`, `CONSOLE_INPUT_ENV = "HAETTY_CONSOLE_INPUT"`.
3. **MCP server (`crates/haetty-gui/src/mcp.rs`, `mcptask.rs`)**
   - `serverInfo.name`: `"haetty"` → `"ratty"`.
   - `ratty mcp install`: registers `"ratty"` (or `"ratty-<instance>"`). Note: users who ran `haetty mcp install`
     earlier will still have a stale `haetty` entry in Claude Code's MCP list; `ratty mcp install` (or a migration note
     in `person-checks.md`) should remind the user to run `claude mcp remove haetty` or offer `--replace-haetty`.

---

## 31.5 Remote hosts, SSH bridge, Tailnet service, and in-app updates

1. **Remote bridge (`crates/haetty-gui/src/remote.rs`)**
   - Today's remote launch lines hardcode `~/.local/bin/haetty` / `haetty bridge` on POSIX and
     `%LOCALAPPDATA%\Programs\haetty\current\haetty.exe` / `haetty bridge` on Windows (lines 30–31, 143–156).
   - **Transition choice:** when `ratty` connects to a remote host not yet updated with `ratty remote install`, should
     it fail clearly (`"no ratty on HOST — run ratty remote install HOST"`) or fall back to `haetty bridge` if protocol
     versions match? Because a rename release will almost certainly bump or reset the greeting/version check, failing
     clearly and running `ratty remote install HOST` (which installs into `~/.local/opt/ratty` and `~/.local/bin/ratty`
     without stopping the old `haetty` daemon) is cleaner and safer.
2. **Remote installer (`crates/haetty-gui/src/remote_install.rs`, `remote_install_win.rs`)**
   - POSIX target root: `$HOME/.local/opt/ratty` and `$HOME/.local/bin/ratty`.
   - Windows target root: `%LOCALAPPDATA%\Programs\ratty` (`current\ratty.exe`, `ratty-headless.exe`).
   - Release tag lookup: `ratty-v{version}` (was `haetty-v{version}`).
3. **Tailnet background service (`crates/haetty-gui/src/tailnet_setup.rs`)**
   - Linux systemd user unit: `haetty-daemon.service` → `ratty-daemon.service` (and `ratty-daemon-<instance>.service`).
   - Windows Task Scheduler task: `haetty-daemon` → `ratty-daemon`.
   - **Trap:** if a machine still has `haetty-daemon.service` enabled and listening on the default tailnet port, the new
     `ratty-daemon.service` will contend for the same port unless `tailnet-setup` disables/notes the old `haetty-daemon`
     unit or `person-checks.md` lists stopping it.
4. **In-app update & release pipeline (`crates/haetty-update/`, `tools/release.sh`, `tools/install-stable.*`)**
   - `exact.rs` & `flow.rs`: tag prefix `haetty-v` → `ratty-v`, manifest `"name": "ratty"`, asset archive names
     `ratty-{version}-{target}.tar.gz` / `.zip`, binary entries `ratty`, `ratty-headless`, `ratty.exe`,
     `ratty-headless.exe`, write probe `.ratty-write-probe-*`.
   - `GITHUB_API` in `crates/haetty-update/src/flow.rs` (line 8): currently points to
     `repos/dhwan0112/claude-code-config/releases/latest`. If the rename coincides with moving into a standalone
     `dhwan0112/ratty` repository, update `GITHUB_API` at the same time.
   - Bridge release: if existing `haetty` installations should be able to learn about `ratty` in-app, decide whether a
     final `haetty` release or note is wanted, or whether the switch is done once via `tools/install-stable.sh` /
     `tools/install-stable.ps1` (recommended: side-by-side install, since the install root changes from
     `opt/haetty` / `Programs\haetty` to `opt/ratty` / `Programs\ratty`).

---

## 31.6 Packaging, icons, themes, and desktop integration

1. **Desktop & OS bundles**
   - Linux (`crates/haetty-gui/src/install.rs`, `tools/install-stable.sh`): installs
     `io.github.dhwan0112.ratty.desktop` and hicolor icons `io.github.dhwan0112.ratty.{png,svg}`.
   - Windows (`crates/haetty-gui/build.rs`, `src/taskbar.rs`, `tools/install-stable.ps1`, `tools/windows-shortcut.ps1`):
     links `ratty.ico` into `ratty.exe`, Start menu shortcut `ratty.lnk` with `AppUserModelID`
     `io.github.dhwan0112.ratty`, relaunch command `Programs\ratty\current\ratty.exe`.
   - macOS (`tools/macos-app.sh`): default target `~/Applications/ratty.app`, `CFBundleIdentifier`
     `io.github.dhwan0112.ratty`, `CFBundleName` / `CFBundleExecutable` / `CFBundleIconFile` `ratty`, launches
     `~/.local/bin/ratty`.
2. **Icon files (`assets/icon/` and `crates/haetty-gui/src/icon.rs`)**
   - The artwork itself (`>_` mark) has no letters and needs no redraw unless desired, but file paths (`haetty.svg`,
     `png/haetty-*.png`, `windows/haetty.svg`, `macos/haetty.icns`, `haetty.ico`, `rgba/haetty-64.rgba`) are embedded by
     `include_bytes!` / `include_str!` in `icon.rs` and `build.rs` — rename files and includes together.
3. **Built-in theme name (`assets/themes/haetty classic`, `crates/haetty-core/src/theme.rs`)**
   - Theme `"haetty classic"` → `"ratty classic"`.
   - **Compatibility:** in `Theme::builtin` / `config.rs`, accept `"haetty classic"` as an alias for `"ratty classic"`
     so a migrated `config` file with `theme = haetty classic` does not trigger an "ignored config line" warning!

---

## 31.7 Protected areas & reference frames (requires dedicated approved commits)

Check `tools/protected-paths` before committing (`RULES #176`):

1. **`docs/design/01-principles-and-outer.md` (DESIGN §2) and `crates/haetty-gui/tests/reference/`**
   - Good news from the binary inspection of all **325 `.ccrf` reference frames**: `0` frames contain the bytes
     `"haetty"` in their rendered pixels (`CCRF1` stores rasterized pixels, and the window chrome itself is not inside
     the grid), EXCEPT:
     - **34 `.ccrf` filenames** end in `-haetty-classic.ccrf` (Linux and Windows both, driven by slug `"haetty-classic"`
       in `reftest.rs`, `refpanel.rs`, `refpanes.rs`, `refstrip.rs`, `deviceslook.rs`).
     - Several scenes in `reftest.rs` render terminal or status text mentioning `"haetty"` (e.g., line 883
       `"remote haetty 0.8.0..."`, line 1020 `"~/projects/haetty"`, lines 1113/1134/1452/1772 `"Compiling haetty..."`,
       and `claude-gear-update.ccrf` / `desk-*` scenes if any UI string names `haetty`). Regenerating those scenes on
       Linux (`kramers`) and Windows (`KDH02`) will update their `.ccrf` files.
   - As in `0609702f` (2026-11-05), put the DESIGN §2 + reference-frame rename in its own commit saying
     `"DESIGN §2 change, approved"` (or `"protected area, approved"`).
2. **Other files listed in `tools/protected-paths`**
   - `crates/haetty-cc/src/report.rs`, `state.rs`, `settings.rs`, `proxy.rs`
   - `crates/haetty-daemon/src/roles.rs`, `sudo.rs`, `desktop/input.rs`, `desktop/portal_input.rs`
   - `crates/haetty-gui/src/deskinput.rs`, `sudo/`, `app_sudo.rs`, `sudocli.rs`, `keychain/`, `app_keychain.rs`
   - `tools/install-stable.sh`, `tools/install-stable.ps1`
   - Any commit touching these paths (including renaming `crates/haetty-*` to `crates/ratty-*` and updating
     `tools/protected-paths` itself!) must carry `"protected area, approved"` after the person's review.

---

## 31.8 Crates, directories, environment variables, and scripts

1. **Workspace & 17 crates (`Cargo.toml`, `crates/*`)**
   - Directory `haetty/` → `ratty/` (or repository root if extracted into its own repo; remember
     `tools/mirror-dropbox.sh` excludes `haetty/bench/engine-compare/stress.bin`).
   - Binary targets in `Cargo.toml`: `[[bin]] name = "ratty"` (`ratty-gui`) and `[[bin]] name = "ratty-headless"`
     (`ratty-headless`).
   - 17 crates: `haetty-{cc,core,daemon,desktop,gui,headless,json,orch,proto,pty,startlock,testkit,update,vt,vtdiff}`
     → `ratty-*` (Rust crate imports `haetty_*` → `ratty_*`).
   - Build-time env vars in `build.rs` / `mcp.rs`: `HAETTY_BUILD_{VERSION,COMMIT,DATE}` → `RATTY_BUILD_*`.
   - Thread names (`"haetty-*"` across `daemon`, `gui`, `cc`, `proto`), PipeWire loop/stream name (`c"haetty-desktop"`),
     and XDG portal handle tokens (`"haetty_session"`, `"haetty_create"`, `"haetty_select"`, `"haetty_start"`).
2. **Test, gate, and dev tools (`tools/`, `scripts/`)**
   - ~155 `HAETTY_*` environment variables across `crates/` (84) and `tools/` + `scripts/` (120): e.g. `HAETTY_TEST_TMP`,
     `HAETTY_HEAVY_DIR` (`/tmp/haetty-heavy` and `%PUBLIC%\haetty-heavy`), `HAETTY_CLAIM` (`.git/haetty-claim`),
     `HAETTY_PROJ`, `HAETTY_MINISIGN_KEY`, `HAETTY_SHELLCHECK`.
   - PowerShell helper function nouns (`Get-HaettyTestBase`, `Set-HaettyShortcutAppId`, `[HaettyStatusProbe]`) and
     guard functions (`haetty_guard_init`, `haetty_reap`).
   - `tools/dev-run.sh` & `tools/dev-run.ps1`: **keep `haetty` paths in the forbidden-stable list** (just as `ccterm`
     was kept in `dev-run.sh` line 24 and `dev-run.ps1` line 18) so a dev run never touches a still-running `haetty`
     stable instance either.
   - `tools/check-build-shape.sh`, `tools/check-hook-deps.sh`, `tools/check-docs.py`, `tools/hooks/*` (update top-level
     `cd "$top/haetty"` in `pre-commit.sh` / `pre-push.sh` / `protected.sh`!).

---

## 31.9 Recommended stage order when the time comes (4 commits, modelled on 2026-11-05)

1. **Decisions first (10 minutes with the person):**
   - Standalone repository (`dhwan0112/ratty`) at the same time, or rename inside `claude-code-config` first?
   - Version number: continue (`0.x` / `1.0.0` as `ratty-v1.0.0`)?
   - Keychain compatibility: keep reading `haetty-keychain 2` + `keychain.haetty.invalid` RP ID in migrated stores (recommended: yes, zero re-enrollment)?
2. **Commit 1 — User-visible product identity & migration (`protected area, approved`):**
   - `product.rs` constants (`ratty`, `io.github.dhwan0112.ratty`, `RATTY_` with `HAETTY_` fallback), `[[bin]]` names,
     `TERM_PROGRAM` / `XTVERSION`, theme alias `"haetty classic"` → `"ratty classic"`, expanded `migrate::run` +
     `tests/migrate.rs`, icons, `install-stable.*`, `macos-app.sh`, `dev-run.*`.
3. **Commit 2 — Outer design & reference frames (`DESIGN §2 change, approved`):**
   - `docs/design/01-principles-and-outer.md`, rename `-haetty-classic.ccrf` → `-ratty-classic.ccrf`, regenerate scenes
     on Linux and Windows.
4. **Commit 3 — Crates, directory, tools, and CLI/error prefixes (`protected area, approved`):**
   - `crates/haetty-*` → `crates/ratty-*`, `haetty/` → `ratty/`, `tools/protected-paths`, hooks (`cd "$top/ratty"`),
     `tools/` & `scripts/` `RATTY_*` variables, active docs (`CLAUDE.md`, `HANDOFF.md`, `NORTH-STAR.md`, `DESIGN.md`,
     `OPERATING.md`, `RULES.md`, `SELF-HOSTING.md`), leaving `docs/history/` untouched.
5. **Commit 4 — Windows twin verification & person checks:**
   - `tools/gate.ps1` and Windows reference frames on a `windows/*` branch, side-by-side migration check while the old
     `haetty` stable window is still open, `ratty remote install` to Linux and Windows hosts, `ratty mcp install`.
