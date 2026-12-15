## Build configuration

### `Cargo.toml`

- Engine features: `ghostty` (the default) is each crate's own and forwards down, so `--no-default-features` leaves
  libghostty out (DESIGN.md §10.4). For that reason the workspace dependencies on `haetty-core`, `haetty-proto`,
  `haetty-daemon` and `haetty-cc` set `default-features = false`.
- `libghostty-vt` is pinned with `=0.2.2`.
- `profile.release` keeps debug info (`debug = 1`) for profiling and size analysis (cargo bloat).
- `profile.dist` is the size-optimised build for shipping: `cargo build --profile dist [--target ...]`. It inherits
  `release` with `opt-level = "s"`, thin LTO, one codegen unit, no debug info and `strip`.
- Zig optimize mode of the engine: `libghostty-vt-sys` picks it from its build script's environment: `DEBUG=true` (any
  debug info) gives Debug; else `OPT_LEVEL` `s` or `z` gives ReleaseSmall; else ReleaseFast.
  - `profile.release.package.libghostty-vt-sys` and `profile.dev.package.libghostty-vt-sys` turn debug info off for that
    crate. Without these two overrides `release` and `dev`/`test` (the gate's `cargo test`) built the engine in Zig
    Debug, 200-300x slower than `dist` (T3; `scripts/zig-mode.sh` reports the mode per profile).
  - Result: `dist` builds ReleaseSmall (what the installers ship); `release` and `dev`/`test` build ReleaseFast. haetty's
    own crates keep their debug info.

### `.cargo/config.toml`

`x86_64-unknown-linux-gnu` links with `tools/zig-cc-glibc.sh`, so a Linux release runs on an older glibc
(`HAETTY_GLIBC` picks the version; see the section of that script in `tools.md`).

### `rustfmt.toml`

`max_width = 120` and `use_small_heuristics = "Max"`.
