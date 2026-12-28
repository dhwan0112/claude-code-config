# 2026-12-27: Windows check of `haetty/fp` (`a8309ac`)

Windows check of `origin/haetty/fp` (`a8309ac`, IBM Plex Mono + IBM Plex Sans KR default, drawn symbols `○ ◌ ● □ ▸ ▾ ⚙`, and fitted `✓`), covering the five Windows items of [2026-12-26-fp-draw.md](2026-12-26-fp-draw.md#windows-items) and the merge overlap with `origin/windows/agy-hangul-render` (`2cbf881`) and `origin/haetty/tabwidth` (`700fae9`).

North star: the person's own screen, confirming IBM Plex Mono + IBM Plex Sans KR, drawn symbols, and fitted `✓` work on Windows with no merge-blocking defect.

No product code and no reference frames under `crates/haetty-gui/tests/reference/` were changed in this commit. Candidate frames, glyph dumps, and logs were written only to `scratch\fp`.

## Verdict

- **No merge-blocking defect on Windows.** Every FP font, drawn-shape, symbol-fit, and Hangul-span test passes on Windows under both real per-user fonts (`IBM Plex Mono` + `IBM Plex Sans KR`) and the isolated test environment (`Cascadia Mono` + `Malgun Gothic`).
- **One count correction to [2026-12-26-fp-draw.md](2026-12-26-fp-draw.md#windows-items) item 1:** 34 existing Windows reference frames change on `Cascadia Mono` (not 33) because the `#[cfg(windows)]`-only scene `tabs-console-host` also holds `●`.
- **One operational finding for `tools\gate.ps1` (`Enter-HaettyTestEnv`):** per-user fonts installed under `%LOCALAPPDATA%\Microsoft\Windows\Fonts` are hidden when `LOCALAPPDATA` is redirected into a test run directory.

## Environment and commands run

- Machine: KDH02 (Windows), native toolchain `1.99.1-x86_64-pc-windows-msvc` with linker from `1.99.1-x86_64-pc-windows-gnu`, Zig `0.15.2`, `CARGO_TARGET_DIR=haetty-pw\target-fp`, `HAETTY_TEST_TMP=C:\Users\Public\haetty-test-fp`, `CARGO_BUILD_JOBS=2`, `RUST_TEST_THREADS=2`, `BelowNormal` priority, run through `tools\heavy.ps1 -Label fp-win-check`.
- Installed Plex fonts on this PC: `IBMPlexMono-*.{otf,ttf}` and `IBMPlexSansKR-*.ttf` in `%LOCALAPPDATA%\Microsoft\Windows\Fonts` (per-user folder, not `C:\Windows\Fonts`).
- Build: `cargo test --no-run --no-default-features -p haetty-gui --bin haetty --target x86_64-pc-windows-gnu` (succeeded in 1m 42s).

### Real user fonts visible (`%LOCALAPPDATA%\Microsoft\Windows\Fonts`)

Font fingerprint:
`primary "IBM Plex Mono" (bold true, italic true), fallback [IBM Plex Sans KR, Malgun Gothic, Segoe UI Symbol, Segoe UI, Cambria Math, MS Gothic, Segoe UI Emoji]`

- `font::tests --nocapture`: **6 passed, 0 failed** (none skipped: `plex_heads_both_default_lists`, `plex_mono_is_the_default_when_installed`, `without_plex_the_old_lists_apply`, `a_written_family_wins_over_plex`, `hangul_comes_from_plex_sans_kr`, `fallback_order_by_presentation`).
- `render::shapes::tests --nocapture`: **6 passed, 0 failed**.
- `render::paint::tests --nocapture`: **19 passed, 0 failed** (`264 Hangul glyphs inside their spans`, `90 synthetic bold glyphs checked`, `symbols_stay_inside_their_cell_at_every_size_and_scale` passed, `wide_fallback_hangul_fills_two_cells` passed).
- `reftest:: --nocapture` against committed Windows frames: **5 passed, 0 failed, 10 ignored** (`reference_frames` skipped because committed `windows/fonts.txt` is `Cascadia Mono`).
- Candidate Windows frames in IBM Plex written to `scratch\fp\ref-plex\reference\windows` (`HAETTY_UPDATE_REFERENCE=1 HAETTY_REFERENCE_DIR=...`): 77 frames written; rerun without `HAETTY_UPDATE_REFERENCE` reported **77 of 77 identical**.
- `reftest::dump_scene_grids --ignored` -> `scratch\fp\grids` (77 grids).
- `reftest::update_glyph_dumps --ignored` -> `scratch\fp\glyphs-plex` (`13 pt x1` cell `10x23`, identical to Linux across all 12 `pt × scale` pairs).

### Isolated test environment (`Enter-HaettyTestEnv`, `LOCALAPPDATA` redirected)

Font fingerprint:
`primary "Cascadia Mono" (bold false, italic false), fallback [Malgun Gothic, Segoe UI Symbol, Segoe UI, Cambria Math, MS Gothic, Segoe UI Emoji]`

- `font::tests --nocapture`: **6 passed, 0 failed** (the three Plex assertions skip cleanly because per-user Plex fonts are not visible under the redirected `LOCALAPPDATA`).
- `render::paint::tests::symbols_stay_inside_their_cell_at_every_size_and_scale --nocapture`: **1 passed, 0 failed**.
- `reftest::reference_frames --nocapture` against committed `windows/` frames: 36 identical, 1 within tolerance (`integrated-title`, 56 px, max channel delta 46), 33 failed on symbol cells, 7 missing `git-*` frames.
- Candidate Cascadia Mono frames written to `scratch\fp\ref-isolated\reference\windows` (77 frames) and glyph dumps to `scratch\fp\glyphs-isolated`.
- Full `haetty-gui` unit tests (`--skip reftest::reference_frames`): **600 passed, 3 failed, 14 ignored**. All 3 failures are pre-existing Windows failures unrelated to FP:
  - `gitrepos::tests::real_repositories_their_worktree_and_a_folder_that_is_not_one` (`\\?\` canonicalize prefix on Windows)
  - `gitscreen::tests::a_worktree_is_added_at_the_computed_path_and_removed_after_a_confirmation` (mixed path separators)
  - `dispatchrun::tests::a_runner_that_hangs_is_given_up_through_the_real_limit_and_reads_as_one_reason` (`Excluded("program not found")` vs `Excluded("no answer in 0 s")`)

## Windows items 1–5

### Item 1: Reference frames and cell-by-cell checks

1. **Committed Windows (`Cascadia Mono`, 70 frames) vs `scratch\fp\ref-isolated` (`Cascadia Mono` + `Symbols::DRAW`, 77 frames):**
   - **36 identical, 0 size changes, 0 padding diffs, 0 non-mark cell diffs, 34 mark-only diffs.**
   - Every differing pixel across all 34 scenes falls inside a cell holding one of `○ ◌ ● □ ▸ ▾ ⚙ ✓`.
   - **Correction to [2026-12-26-fp-draw.md](2026-12-26-fp-draw.md#windows-items):** the 33-frame list derived from the 36 Linux scenes omitted the `#[cfg(windows)]`-only scene **`tabs-console-host`** (1 cell `●`, 41 px, max channel delta 122). The true count of existing committed Windows frames changed by drawn symbols is **34** (the 33 listed plus `tabs-console-host`), plus 7 `git-*` scenes not yet committed under `windows/` (3 of which — `git-list`, `git-log`, `git-narrow` — contain marks).
   - Note: `integrated-title` (`□`, 56 px, max channel delta 46) stays within `reftest`'s tolerance (`0.05 %`, delta `<= 48`) on Cascadia Mono, though its `□` cell does change and should still be re-recorded with the other 33 when approved.
2. **Committed Linux (`IBM Plex Mono`, 76 frames) vs `scratch\fp\ref-plex` (Windows `IBM Plex Mono`, 77 frames):**
   - **76 of 76 identical pixel dimensions** (`10×23` cells at 13 pt × 1), **0 background or padding mismatches**, **0 ink-presence cell mismatches** across all 76 scenes.
   - Sub-cell raster differences on Latin text occur because `%LOCALAPPDATA%\Microsoft\Windows\Fonts` contains both `IBMPlexMono-*.otf` and `IBMPlexMono-*.ttf`, and `fontdb` opens the `.otf` (CFF) face before the `.ttf` face.
3. **`Enter-HaettyTestEnv` / `tools\gate.ps1` finding:**
   - `scripts/test-guard.ps1` redirects `LOCALAPPDATA` into the test run directory, so `fontdb::Database::load_system_fonts()` cannot see per-user fonts in `%LOCALAPPDATA%\Microsoft\Windows\Fonts` during `tools\gate.ps1`.
   - If Windows reference frames are recorded in `IBM Plex Mono` using real `LOCALAPPDATA`, `tools\gate.ps1` will silently skip `reftest::reference_frames` unless IBM Plex is installed system-wide in `C:\Windows\Fonts` or `HAETTY_FONT_DIR` is supplied. Conversely, if Windows reference frames remain `Cascadia Mono`, the 34 existing symbol frames need approval and re-recording for `Symbols::DRAW`.

### Items 2, 3, 4, and 5: Shapes, stroke widths, connectors, and `✓`

Measured directly from the rendered `scratch\fp\glyphs-{plex,isolated}\draw\glyphs-*.png` frames (`11, 13, 14 pt` × `1.0, 1.25, 1.5, 2.0`) and visually checked on the 4× zooms (`glyphs-13pt-x{1.25,1.5}-zoom.png`, `scene-git-log.png`, `scene-claude-sidebar.png`):

| Font | `pt × scale` | Cell | `─` thickness | `○` stroke | `○` left/right touch | Fitted `✓` ink x (margins L/R) |
|---|---|---|---|---|---|---|
| IBM Plex Mono | 11 × 1.0 | 9×19 | 1 px | 1 px | 186 / 186 | `0..9` (0/0) |
| IBM Plex Mono | 11 × 1.25 | 11×24 | 1 px | 1 px | 186 / 186 | `0..11` (0/0) |
| IBM Plex Mono | 11 × 1.5 | 13×29 | 1 px | 1 px | 186 / 186 | `0..13` (0/0) |
| IBM Plex Mono | 11 × 2.0 | 18×38 | 2 px | 2 px | 186 / 186 | `1..18` (1/0) |
| IBM Plex Mono | 13 × 1.0 | 10×23 | 1 px | 1 px | 186 / 186 | `0..10` (0/0) |
| IBM Plex Mono | 13 × 1.25 | 13×28 | 1 px | 1 px | 186 / 186 | `1..13` (1/0) |
| IBM Plex Mono | 13 × 1.5 | 16×34 | 2 px | 2 px | 186 / 186 | `1..16` (1/0) |
| IBM Plex Mono | 13 × 2.0 | 21×45 | 2 px | 2 px | 186 / 186 | `1..21` (1/0) |
| IBM Plex Mono | 14 × 1.0 | 11×24 | 1 px | 1 px | 186 / 186 | `0..11` (0/0) |
| IBM Plex Mono | 14 × 1.25 | 14×30 | 1 px | 1 px | 186 / 186 | `1..14` (1/0) |
| IBM Plex Mono | 14 × 1.5 | 17×36 | 2 px | 2 px | 186 / 186 | `1..17` (1/0) |
| IBM Plex Mono | 14 × 2.0 | 22×49 | 2 px | 2 px | 186 / 186 | `0..22` (0/0) |
| Cascadia Mono | 11 × 1.0 | 9×17 | 1 px | 1 px | 186 / 186 | `0..9` (0/0) |
| Cascadia Mono | 11 × 1.25 | 11×21 | 1 px | 1 px | 186 / 186 | `1..10` (1/1) |
| Cascadia Mono | 11 × 1.5 | 13×26 | 1 px | 1 px | 186 / 186 | `1..13` (1/0) |
| Cascadia Mono | 11 × 2.0 | 17×34 | 1 px | 1 px | 186 / 186 | `1..16` (1/1) |
| Cascadia Mono | 13 × 1.0 | 10×20 | 1 px | 1 px | 186 / 186 | `1..10` (1/0) |
| Cascadia Mono | 13 × 1.25 | 13×25 | 1 px | 1 px | 186 / 186 | `1..13` (1/0) |
| Cascadia Mono | 13 × 1.5 | 15×30 | 1 px | 1 px | 186 / 186 | `1..15` (1/0) |
| Cascadia Mono | 13 × 2.0 | 20×40 | 2 px | 2 px | 186 / 186 | `1..19` (1/1) |
| Cascadia Mono | 14 × 1.0 | 11×22 | 1 px | 1 px | 186 / 186 | `1..11` (1/0) |
| Cascadia Mono | 14 × 1.25 | 14×27 | 1 px | 1 px | 186 / 186 | `1..13` (1/1) |
| Cascadia Mono | 14 × 1.5 | 16×33 | 1 px | 1 px | 186 / 186 | `1..16` (1/0) |
| Cascadia Mono | 14 × 2.0 | 22×43 | 2 px | 2 px | 186 / 186 | `2..21` (2/1) |

- **Item 4 (`stroke_size`):** `○` stroke thickness matches `─` box-drawing line thickness in 12 of 12 combinations on both IBM Plex Mono and Cascadia Mono, and touches `─` at full ink (`186/186`) on both left and right edges at every size.
- **Item 5 (which face draws `✓`):** With real user fonts, **`IBM Plex Mono`** draws `✓`; unfitted it clips at 4 of 12 sizes (`11 pt ×1.5`, `13 pt ×1`, `14 pt ×1`, `14 pt ×2`, matching Linux), and `symbol_fit` keeps it inside the cell with margins within 1 px (`0/0` or `1/0`) at all 12 sizes. Under the isolated test environment, **`Cascadia Mono`** draws `✓` and never clips unfitted; `symbol_fit` keeps margins within 1 px at all 12 sizes.

## Merge overlap with other branches (`git merge-tree --write-tree`)

- **`origin/haetty/fp` (`a8309ac`) vs `origin/windows/agy-hangul-render` (`2cbf881`):**
  - `crates/haetty-gui/src/font.rs`: **text conflict** (`FALLBACK_DEFAULTS` / `from_lists` vs `Vec<Fallback>` lazy 4-slot Bold/Italic). Semantic test conflict as well: FP's `hangul_comes_from_plex_sans_kr` asserts `synth_bold == true` and `b.face == r.face` for bold `'한'`, which will fail once real `IBMPlexSansKR-Bold.ttf` is opened (`synth_bold == false`, `b.face != r.face`).
  - `crates/haetty-gui/src/render/paint.rs`: **auto-merges without text conflict** (both share `6e90b15`'s `(face, glyph, span, synth_bold)` fit key; compile and test check needed after merge).
- **`origin/haetty/fp` (`a8309ac`) vs `origin/haetty/tabwidth` (`700fae9`):**
  - `font.rs` and `render/paint.rs`: **no conflict** (`font.rs` untouched by tabwidth; `render/paint.rs` auto-merges cleanly).

## Not verified

- A live dev window (`HAETTY_INSTANCE=dev`) on Windows (no window opened while the desktop is in use).
- DPI scale `1.75` (`update_glyph_dumps` covers `1.0, 1.25, 1.5, 2.0`).
- Default-feature (`ghostty` / `libghostty-vt`) Windows build of `haetty/fp` (`--no-default-features` was used so the check stayed fast and focused on font/rendering).
- Linux gate and `tools/check-range.sh` (kramers' side).
