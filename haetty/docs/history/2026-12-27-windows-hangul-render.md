# 2026-12-27: bold Hangul partial-Jamo collapse and IBM Plex Sans KR pairing

The person shared a screenshot of their 0.12.2 window on the Windows PC ("글자 렌더링이 조금 불안정해보이…", "렌더링 개선
먼저 해주고, 아니면 폰트를 haetty의 폰트에 맞게 변경해주던"). In blue bold Korean prompt lines, syllables whose total ink
did not drop below regular still had collapsed, paper-thin Jamo strokes next to doubly thickened neighbours (`소`, `느`,
`폴`, `줄`, `말`, `만`, `내`, `인`, `키`, `니`, `읽`, `기`, `별`, `거`). Branch: `windows/agy-hangul-render` from
`origin/main` `bec3449` in dedicated worktree `wt-render`.

## Cause

Three separate gaps combined on `main`:

1. `font.rs` opened only `(Weight::NORMAL, FdStyle::Normal)` faces for fallback families (`FALLBACK_DEFAULTS` and
   lazily scanned system faces) and forced `synth_bold: style.bold, synth_italic: style.italic`, ignoring installed
   real Bold faces (`malgunbd.ttf` for Malgun Gothic, `IBMPlexSansKR-Bold.ttf` for IBM Plex Sans KR,
   `NotoSansKR-Bold.ttf`, `NanumGothicBold.ttf`).
2. `render/paint.rs` (`b05eb92`, 2026-12-23) checked only `ink_sum(&img.data) < ink_sum(&plain.data)` after
   `Render::embolden(px / 28)`. When `zeno::embolden` reverses/erodes one Jamo contour in a multi-contour Hangul
   syllable (such as `ㅅ` in `소` or `ㅡ` in `느`) while thickening the remaining Jamo contours, the glyph's total alpha
   sum still exceeds `plain`, so `double_strike` never triggered.
3. `wide_fallback_fit` on `main` measured `ink(..., bold = false)` even for synthetically emboldened glyphs (fixed on
   `origin/haetty/fp` in `6e90b15`), and choosing `font-family = IBM Plex Mono` on `main` still fell back to
   `Malgun Gothic` instead of `IBM Plex Sans KR` because stage `FP` (`0bcdd45`) has not merged onto `main` yet.

## Fix

- `crates/haetty-gui/src/font.rs`:
  - `Fallback` tracks `[Option<usize>; 4]` styled slots per fallback family and opens real Bold, Italic and BoldItalic
    faces lazily on demand (`weight >= 600` for bold, `style != Normal` for italic). For `bold + italic` on CJK
    families that ship Regular and Bold without an Italic file, the real Bold face is used with synthetic italic skew
    (`synth_bold: false, synth_italic: true`).
  - When the chosen primary family starts with `IBM Plex` (`is_ibm_plex`, e.g. `font-family = IBM Plex Mono` or
    `--font "IBM Plex Mono"`), `"IBM Plex Sans KR"` is placed ahead of `FALLBACK_DEFAULTS`, giving stage `FP`'s font
    pairing immediately without altering `Fonts::load(None)`'s default fingerprint or any committed reference frame.
- `crates/haetty-gui/src/render/paint.rs`:
  - Adopts `6e90b15`'s exact `ink(..., bold)` / `fit(..., bold)` / `wide_fallback_fit(..., bold)` signature and
    `(face, glyph, span, synth_bold)` cache key so bold wide-fallback glyphs fit and centre on their drawn ink (and so
    merging with `origin/haetty/fp` aligns cleanly).
  - Replaces `ink_sum(&img.data) < ink_sum(&plain.data)` with `embolden_collapsed(&plain, &img)`, which checks both
    total ink and 3×3-aligned lost stroke alpha (`lost * 20 > plain_sum`, allowing 1 px hinting shift in any direction
    so hinted primary faces such as Cascadia Mono stay untouched while partial-Jamo contour erosion in single-weight
    fallback fonts falls back to `double_strike`).

## Verification (Windows PC)

- `font::tests`: 3 passed (`fallback_order_by_presentation`,
  `bold_fallback_uses_installed_bold_face_without_changing_regular`,
  `ibm_plex_primary_pairs_with_ibm_plex_sans_kr_when_installed`).
- `render::paint::tests`: 19 passed (`Cascadia Mono -> 690 Hangul glyphs inside their spans`,
  `IBM Plex Mono -> 690 Hangul glyphs inside their spans` across 11, 13 and 14 pt × scales 1.0–2.0 × regular & bold;
  `305 forced synthetic bold glyphs checked` across 61 syllables × 5 scales).
- `reftest::reference_frames`: all 64 committed Windows `.ccrf` reference frames are pixel-for-pixel `identical` (only
  the 24 unrecorded `git-*` and `panes-*` scenes listed in `HANDOFF.md`'s PW list are absent, unchanged from
  `origin/main`).
- Visual comparison PNG rendered offscreen at 13 pt (96 dpi) for the reported Korean prompt lines in both
  `Cascadia Mono + Malgun Gothic (Regular & Bold)` and `IBM Plex Mono + IBM Plex Sans KR (Regular & Bold)`: uniform
  stroke weights across every Jamo and syllable.
- Protected paths (`tools/check-protected.sh`), comment check (`tools/check-comments.sh`), docs check
  (`tools/check-docs.py`), portability check (`tools/check-test-portability.py`), `cargo fmt --check`, and `clippy` on
  both `x86_64-pc-windows-gnu` and `x86_64-unknown-linux-gnu`: clean.

## Overlap note for `kramers` (`origin/haetty/fp`)

- The `fit` / `wide_fallback_fit` / `ink` change in `render/paint.rs` uses the identical signature and cache key as
  `6e90b15` on `origin/haetty/fp`.
- When `0bcdd45` (`FP`) merges onto `main` and puts `"IBM Plex Mono"` and `"IBM Plex Sans KR"` at the head of
  `PRIMARY_DEFAULTS` and `FALLBACK_DEFAULTS`, `is_ibm_plex` is a harmless no-op deduplicated by `push_fallback`, while
  `Fallback`'s lazy Bold/Italic face resolution upgrades `FP` so bold Korean uses `IBMPlexSansKR-Bold` instead of
  synthetic emboldening.
