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

## Put onto `haetty/fp` (branch `windows/2026-12-27-hangul-fp`)

`2cbf881` was cherry-picked onto `haetty/fp` (`a8309ac`), not merged: a merge also brings the conflicts between
`main` and `haetty/fp`, which belong to `haetty/fp-r` on kramers. Conflicts and what was chosen:

| File | Chosen |
|---|---|
| `font.rs`, fallback list | `fp`'s `FALLBACK_DEFAULTS`, which begins with IBM Plex Sans KR; this change's own Plex list and `is_ibm_plex` are dropped as doubles |
| `font.rs`, opening a fallback | this change's: a real Bold fallback face is opened where one is installed |
| `font.rs`, face weight | `fp`'s `info` in place of `face_weight` |
| `font.rs`, test `hangul_comes_from_plex_sans_kr` | accepts a real KR Bold (weight 600 or more, not synthetic), else the synthetic one |
| `render/paint.rs` | git had kept two tests named `fallback_hangul_stays_inside_its_span`; the wider one stays |
| `CHANGELOG.md`, `code/haetty-gui.md` | both texts, joined |

Where IBM Plex Sans KR Bold is installed, bold Hangul is drawn with it now, so the Linux frames `fp` recorded with
bold Hangul may differ. Not checked here: this PC draws no Linux frames.

Checked on Windows: `cargo test -p haetty-gui --bins -- font render reftest`, 51 passed, 0 failed, 10 ignored.

## Defect: a real Bold could be drawn smaller, and then lighter, than Regular (fixed below)

`synthetic_bold_never_has_less_ink_than_regular` was reported to fail on Linux with NanumGothic Regular and Bold ("드"
at scale 1: 10393 against 10630, `synthetic false`) and to pass on `main`, which opens no real Bold fallback. Measured
on Windows with NanumGothic from Google Fonts and a temporary test (not committed): 61 syllables, five primary fonts
(DejaVu Sans Mono, Consolas, Cascadia Mono, Courier New, Lucida Console), 9, 10, 11, 12 and 14 pt, scales 1.0 to 2.0,
125 combinations.

- At one pixel size Bold never had less ink than Regular: 0 syllables in 125 combinations.
- As drawn, at least one syllable was lighter in Bold in 19 of 125, at worst 0.837 of Regular's ink ("Consolas" 10 pt,
  scale 1: 31 of 61 syllables; "드" 7879 at 13.33 px against 6681 at 11.44 px).
- `face_scale` fits each face to the cell by itself (its tallest syllables must stay inside). Bold's strokes reach
  further, so its scale is often smaller; at small sizes hinting then gives the same stroke width on a smaller glyph.

So the test shows something a person can see: bold Hangul smaller and lighter than the text around it. The test is
not changed, and it can fail where such a font pair is installed. The Linux numbers themselves were not reproduced
here (another primary font or font version); that they have the same cause is an inference.

The other ways looked at: one size for both faces, the smaller of the two, would also shrink Regular; keeping Regular's
size for the real Bold lets it be cut at the cell's edge.

## Fix: emboldened Regular where the real Bold would be smaller and lighter

The person's decision of 2026-12-27: where the real Bold would come out both smaller than Regular and with less ink,
Regular is emboldened instead; everywhere else the real Bold stays. `Painter::resolve_fit` compares, glyph by glyph,
the size each face is fitted at and the ink drawn at it. It applies to every wide glyph of a fallback family that has
both faces, so to ideographs and kana too.

- The first rule asked only for "smaller" (`d587b59`). With IBM Plex Sans KR, whose real Bold is never lighter but 0.3
  to 7 % smaller in many combinations (the default pair at 11 pt, scale 1, among them), it gave up a heavier, even Bold
  for an emboldened Regular that looked thinner in a drawn comparison. The person narrowed it the same day.
- Emboldening the outline alone did not keep the size: it grows the glyph by about a pixel, which then no longer fits
  and is shrunk again (down to 0.83 of Regular). Such a glyph is drawn at Regular's size and struck twice.
- Shrinking a glyph to make room for the second strike made 15 syllables lighter than Regular (IBM Plex Mono with IBM
  Plex Sans KR, 12 pt, scale 2, under the first rule), so the second strike only takes the columns the two cells still
  have (`strike_in_span`).

Measured on Windows with temporary tests (not committed), the same 61 syllables, sizes and scales as above:

| Fonts | Combinations | Lighter than Regular, before | After | Any glyph replaced | Outside the cells, after |
|---|---|---|---|---|---|
| NanumGothic, five primary fonts | 125 | 19 | 0 | 19 | 0 |
| IBM Plex Sans KR, five primary fonts | 125 | 0 | 0 | 0 | 0 |

Left as it is by that choice: a NanumGothic Bold that is smaller but not lighter stays smaller (at worst 0.847 of
Regular, Lucida Console 10 pt, scale 1), and one line can mix both kinds of glyph (Consolas 10 pt, scale 1: 31 of 61
syllables emboldened).

`synthetic_bold_never_has_less_ink_than_regular` keeps its criterion; only its `GlyphKey` literal names the new field.
New test: `real_bold_hangul_gives_way_to_emboldened_regular_only_where_it_would_be_smaller_and_lighter` (which face is
drawn, and at Regular's size). It uses the installed fonts; with this PC's IBM Plex pair it only sees the real Bold
kept, and the replacement itself was checked by the measurement above. No Linux frame was drawn or recorded.

## Put onto `haetty/fp-r2` (branch `windows/2026-12-27-hangul-fp-r`)

The three commits of `windows/2026-12-27-hangul-fp` (`ed17be2`, `d587b59`, `74d01da`) were cherry-picked onto
`haetty/fp-r2` (`15ccdb6`), with `0828e3f`, the record of the Windows check of `haetty/fp`. The only conflict was in
`CHANGELOG.md`, where both texts stay. The change to the two source files is line for line the one of `74d01da`.

Windows, the unit tests of `haetty-gui`: 945 passed, 4 failed. All bold Hangul tests passed. The same four fail on
`15ccdb6` without this change:

| Test | On `15ccdb6` |
|---|---|
| `reftest::reference_frames` | the same frames differ, by the same number of pixels: this change moves no Windows frame drawn with Cascadia Mono and Malgun Gothic |
| `dispatchrun`, a runner that hangs | "program not found" in place of "no answer in 0 s" |
| `gitrepos`, real repositories | a path with the `\\?\` prefix against one without |
| `gitscreen`, a worktree is added and removed | the same assertion, `gitscreen.rs:3242` |

`tools/check-docs.py` reports one problem that `15ccdb6` has too: the always-read files are 24140 bytes, 24000 allowed.
Not run: the whole gate, and anything on Linux.
