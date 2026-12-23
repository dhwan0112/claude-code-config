# 2026-12-23: some bold Hangul nearly invisible on Windows (synthetic bold)

The person reported, with a screenshot of their 0.12.0 window on the Windows PC: "이런식으로 글자가 부분부분 깨짐".
In Claude Code's bold Korean text a few letters were dark and thin, almost invisible, while their neighbours were
fine: 드 (each time it was bold), 관, 프, 걸, 받. The same letters in regular weight were fine. A new graphics card had
been fitted the same day, minutes before the window started. Branch: `windows/2026-12-23-bold` from the 0.12.0
candidate `fa01b30`.

## Cause

haetty draws text on the CPU (`render/paint.rs`, swash and zeno). For bold text in a face without its own bold, here
Hangul from the Windows fallback Malgun Gothic Regular, it emboldens the outline (`Render::embolden(px / 28)`). For some
Malgun Gothic outlines the emboldening shrinks the glyph instead of growing it.

Ink (sum of the alpha mask) of the regular and the bold raster, 11 pt at scale 1 (14.67 px), as haetty resolves them:

| Letter | Regular | Bold (synthetic) |
|---|---|---|
| 드 | 9851 | 908 |
| 관 | 13797 | 898 |
| 프 | 11640 | 988 |
| 걸 | 15000 | 1276 |
| 받 | 14468 | 972 |
| 라 (fine) | 12689 | 27002 |
| 그 (fine) | 8626 | 18428 |

The same five lose ink at every scale tried (1, 1.25, 1.5, 1.75, 2), except 프 at 1.75. With swash directly on
`malgun.ttf`: emboldened without hinting they lose it too (드 679 of 9228), so it is the emboldening, not the hinting;
`malgunbd.ttf` draws all five (드 10324).

Not the cause, by the evidence:
- the graphics card: the glyphs are made on the CPU, the same with no window at all;
- a stored cell attribute: the probe has no terminal, only the glyph;
- 0.12.0: `rasterize` is the same in 0.11.0 (`d420be3`); the defect is old, bold Hangul just shows it.

A dev window on a desktop of its own (no focus taken, no key sent), printing the reported sentences bold, regular, dim
and bold+dim (`HAETTY_DUMP_FRAME`): with the build of `fa01b30` the five letters are nearly invisible in the bold and
the bold+dim lines, as in the person's screenshot; regular and dim are fine.

## Fix

When a synthetic bold mask has less ink than the regular mask of the same glyph, haetty draws the regular mask twice,
the second copy `round(px / 14)` (at least 1) pixels to the right (`double_strike`). A glyph whose emboldening works
is drawn as before, so the reference frames do not change. The frame with the fix shows every letter; the five
repaired ones are a little lighter than their emboldened neighbours.

Test: `render::paint::tests::synthetic_bold_never_has_less_ink_than_regular`, which resolves 19 Hangul letters through
the system's own fallback at 11 pt, scales 1 to 2, and requires bold ink ≥ regular ink: on this PC it checks 90
synthetic bold glyphs, fails without the fix ("드 at scale 1: bold ink 908 < regular 9851") and passes with it. On a
system without a Hangul fallback it checks nothing.

Checked (Windows): `haetty-gui` 594 passed, 0 failed, 13 ignored (the reference frames included, unchanged); clippy
`-p haetty-gui --all-targets` and fmt clean. Not run here: the Linux tests (Noto Sans CJK KR is the fallback there; the
new test runs in kramers' gate).

## Choices made

- A double strike, not Malgun Gothic Bold: using the fallback family's real bold face for every bold Hangul would
  change all bold Korean text on both platforms, and the reference frames with it. That is a change of look for the
  person to decide. This fix touches only glyphs that were broken. No protocol, setting or state file changes, so it
  can go into a 0.12.x.
- Not in `docs/CHANGELOG.md`: the 0.12.0 section is the candidate's; the line belongs to the release that takes this.

## For the person

- Until a release with this fix: the broken letters show only in bold Hangul drawn by the synthetic bold. A
  `font-family` that is monospaced, has Hangul and has its own bold face would avoid it, because no synthetic bold is
  needed then; none such is installed on this PC, and this was not tried.
- Whether bold Korean should use Malgun Gothic Bold (heavier glyphs that match each other) instead of the
  synthetic bold: your choice.
