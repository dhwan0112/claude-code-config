# 2027-01-02: Post-North-Star `haetty` -> `ratty` rename survey and staged icon assets

Branch `windows/agy-ratty-icon`, on main `69948aed`.

## Context

After the North-Star stage is complete, the product name will move from `haetty`
to `ratty`. This commit changes no active `haetty` code, binary name, setting,
or embedded 0.14.x asset; it records the repository-wide rename inventory in
advance and stages the confirmed `ratty` icon source and `resvg 0.49.0` renders
under `assets/icon/ratty/`.

## Quantitative inventory (at `69948aed`, `0.14.0`, protocol `41`)

- Tracked files under the repository: `1,785` total; `1,733` paths contain
  `haetty` (`1,722` via the top-level `haetty/` folder, `95` with `haetty` in
  the basename or sub-folder name).
- Text occurrences of `haetty` (case-insensitive): `24,131` across `989` files.
- Workspace crates and binaries: `15` crates (`haetty-agy`, `haetty-bench`,
  `haetty-cc`, `haetty-codex`, `haetty-config`, `haetty-core`, `haetty-daemon`,
  `haetty-git`, `haetty-gpu`, `haetty-gui`, `haetty-headless`, `haetty-mcp`,
  `haetty-proto`, `haetty-update`, `haetty-vt`) and `2` shipped executables
  (`haetty` -> `ratty`, `haetty-headless` -> `ratty-headless`), plus `xtask` and
  `bench/engine-compare`.
- Distinct `HAETTY_*` environment variables: `193` (`94` read by Rust product or
  build code, `99` used by E2E scripts, gate checkers, and hooks).
- Reference frames: `328` `.ccrf` files (`162` Linux, `166` Windows).

## Ten-layer rename scope

1. Repository layout and `.git` plumbing: `git mv haetty ratty`, `.haetty/` ->
   `.ratty/` (`lessons.tsv`), root `README.md`, `MANIFEST.md`,
   `tools/mirror-dropbox.sh`, and `core.hooksPath` (`ratty/tools/hooks`).
2. Cargo workspace, crate names, binary names, internal `use haetty_*` imports,
   and Windows PE metadata (`build.rs` icon resource path, `OriginalFilename`,
   `ProductName`).
3. Central product identity (`crates/haetty-core/src/product.rs`,
   `crates/haetty-core/src/paths.rs`, `crates/haetty-gui/src/migrate.rs`):
   `NAME = "ratty"`, `LEGACY_DIR = "haetty"`, `APP_ID =
   "io.github.dhwan0112.ratty"`, `WM_CLASS = "ratty"`, `TERM_PROGRAM = "ratty"`,
   `SOCKET = "ratty.sock"`, `NAMED_PIPE_PREFIX = r"\\.\pipe\ratty-"`. Keep the
   historical `ccterm` deny guards intact. Note that wire magic `b"CCTM"` in
   `haetty-proto` was deliberately left unchanged during `ccterm` -> `haetty`
   and stays decoupled from the display name.
4. Runtime folders, desktop integration, and user services:
   `~/.config/ratty`, `~/.local/state/ratty`, `~/.local/opt/ratty`,
   `%APPDATA%\ratty`, `%LOCALAPPDATA%\ratty`, `%LOCALAPPDATA%\Programs\ratty`,
   `ratty.desktop`, `ratty.lnk`, `ratty-daemon.service`, and the Windows
   `ratty-daemon` scheduled task.
5. Environment variables and CLI surface: `RATTY_*` (`RATTY_INSTANCE`,
   `RATTY_SOCKET`, `RATTY_TAB_ID`, `RATTY_HOME`, `RATTY_CONFIG_DIR`,
   `RATTY_STATE_DIR`, `RATTY_OPT_DIR`, `RATTY_BIN_DIR`, `RATTY_TEST_TMP`,
   `RATTY_CLAIM`, `RATTY_BUILD_VERSION`, `RATTY_BUILD_COMMIT`), CLI help/version
   strings, and shell integration snippets (`shell/haetty.{bash,zsh}` ->
   `shell/ratty.{bash,zsh}`).
6. Agent and IDE hooks (`haetty-cc`, `haetty-codex`, `haetty-agy`,
   `haetty-mcp`): hook command lines invoking `ratty hook` / `ratty
   program-hook`, MCP server registration (`ratty mcp install`, server name
   `ratty`), and workspace `.ratty/lessons.tsv` lookup (with optional read
   fallback to `.haetty/lessons.tsv`).
7. Release, signing, and in-app updater (`haetty-update`, `tools/release.sh`,
   `tools/release-macos.sh`, `tools/install-stable.{sh,ps1}`): tag prefix
   `ratty-vX.Y.Z`, asset names `ratty-<VER>-<TARGET>.{tar.gz,zip}`, manifest
   `"name": "ratty"`, and `assets/update/ratty.pub` (reusing the existing
   Minisign Ed25519 public key).
8. Theme, icon, and reference frames: `assets/themes/ratty classic` (keeping
   `"haetty classic"` as a loader alias so migrated user `config` files produce
   no ignored-setting notice), moving `assets/icon/ratty/*` into `assets/icon/`,
   and regenerating affected Linux and Windows `.ccrf` scenes.
9. Test harness and gate checkers: `scripts/e2e/**`, `scripts/test-guard.*`,
   PowerShell helper verbs (`*-Ratty*` paired in the same commit with
   `tools/check-e2e-counters.ps1` AST checks), and dual-path (`$wt/ratty` with
   `$wt/haetty` fallback) in `tools/check-range.sh` so commit ranges crossing
   the rename commit remain checkable.
10. Documentation and external host checklist: update live manuals (`CLAUDE.md`,
    `HANDOFF.md`, `NORTH-STAR.md`, `DESIGN.md`, `design/01..30`, `RULES.md`,
    `OPERATING.md`, `SELF-HOSTING.md`, `CONNECT.md`, `STAGES.md`,
    `dev-commands.md`, `person-checks.md`, `docs/code/*.md`) while leaving
    historical records (`docs/history/*.md`, `docs/checks/*.md`, older
    `CHANGELOG.md` sections, and `haetty-v0.1.0..0.14.0` tags) untouched.

## Five hard compatibility boundaries

1. In-app updater cutover (`crates/haetty-update/src/manifest.rs`,
   `layout.rs`): installed `haetty` clients reject any `manifest.json` where
   `"name" != "haetty"` and require `opt/haetty` plus `haetty(.exe)`. Crossing
   from `haetty` to `ratty` therefore uses a one-time manual install
   (`install-stable.{sh,ps1}` locally, `ratty remote install HOST --activate`
   for remote hosts).
2. First-start state migration (`crates/haetty-gui/src/migrate.rs`): `migrate.rs`
   currently copies only `config` and `tabs/*.tsv`. Before cutover it should
   expand to copy `config_dir()/themes/*`, `state_dir()/tabs/*`,
   `tab-names.tsv`, `conversation-marks.tsv`, `ui`, and `devices` while skipping
   regenerated caches (`conversations*.idx`, `fleet-on-*.json`,
   `tailnet-found.json`, `conpty/`, `run/`, `update/`, `events.log`).
3. Hardware security key and keychain (`crates/haetty-gui/src/keychain/`):
   FIDO2/WebAuthn credentials bind to `RP_ID = "keychain.haetty.invalid"` and
   HKDF info strings `b"haetty keychain {kek,item,mac} v1"` (`"haetty-keychain
   2"` header). Renaming those domain constants cleanly to `ratty` requires a
   one-time security-key re-enrollment unless a legacy `"haetty-keychain 2"`
   read path is retained.
4. Rolling upgrade of SSH bridges vs Tailnet: Tailnet peers talk over TCP port
   `47501` using `wire::VERSION` and are binary-name agnostic, whereas SSH
   bridges invoke `ratty bridge` on the remote host (`command -v ratty >/dev/null
   && exec ratty bridge || exec haetty bridge` avoids downtime while hosts are
   upgraded).
5. Dual-platform reference frames: changing `"haetty classic"` and scene strings
   (`"Compiling haetty v0.1.0"`, `"~/projects/haetty"`) requires regenerating
   the affected frames on both Linux (`kramers`) and Windows in lockstep.

## Staged `ratty` icon (`D3-24 + R-2`)

Confirmed by the person on `2027-01-02` and staged under `assets/icon/ratty/`:

- Monochrome `#000000` body, `#2C2C30` top bar, `#F0F0F2` `>` prompt, `#909096`
  `_` cursor, `#FFFFFF` (`0.15` alpha) border, and a sharp mitered `#C8531F`
  rat-ear polyline (`/\─/\`) in the upper-right of the top bar with both outer
  endpoints and the crown bridge (`width 24`) aligned on `y=47` (`x=183..237`,
  right margin `19` on the `256x256` Windows canvas) and proportional coordinates
  on Linux and macOS.

## Checked, and not run

- Checked:
  - `resvg 0.49.0` on `kramers` rendered all ten Linux PNG sizes (`16..512` px)
    from `assets/icon/ratty/ratty.svg` and all eight Windows PNG sizes
    (`16..256` px) from `assets/icon/ratty/windows/ratty.svg`.
  - `assets/icon/tools/build_ico.py`, `rgba.py`, and `magnify.py` produced
    `ratty.ico` (`9,022` bytes), `rgba/ratty-64.rgba` (`16,384` bytes), and the
    four magnified small-size check PNGs (`16, 24, 32, 48` px).
  - Windows WPF `IconBitmapDecoder` decoded all eight entries of `ratty.ico`
    (`16, 20, 24, 32, 40, 48, 64, 256` px) as `Bgra32`.
  - `tools/check-comments.sh`, `tools/check-docs.py`, and
    `tools/check-protected.sh`.
- Not run:
  - `macos/draw.swift` (`swiftc` + `iconutil` on macOS to pack `ratty.icns`), to
    be run on the Mac at rename cutover time.
