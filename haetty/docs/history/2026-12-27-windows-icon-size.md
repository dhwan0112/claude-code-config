# 2026-12-27: a larger Windows icon

The person, asked about the taskbar icon (waiting item 91): "아이콘 사이즈 조금키워 윈도우용만" (make the icon a little
larger, Windows only).

## What changed

- `assets/icon/windows/haetty.svg`: the window is 256×224 on the 256 canvas instead of 232×184; the `>` and the
  underscore grow with it. Colours, the order of the parts and the faint outline are as before.
- `assets/icon/windows/png/*` and `assets/icon/haetty.ico` made again with the commands in `assets/icon/README.md`.
- Linux: `haetty.svg`, `png/`, `rgba/` and `check/` are unchanged. `haetty.ico` is linked into `haetty.exe` only.

## Choices made

- The old drawing was 91 % of the canvas wide, so scaling it alone gains at most 10 % (256×208 was drawn too). The
  height had room: the chosen drawing covers 34 % more area and is a little less wide for its height (1.14 to 1, was
  1.26 to 1).
- Edges sit on whole pixels at 16, 32 and 48 px; the old top edge fell between pixels at 16 and 32 px. At 24 px the
  window's top edge still falls between two.

## Checked

- resvg 0.49.0 on Windows rendered the previous drawing byte-identical to all eight committed PNGs before the change.
- Looked at on a dark background at 16, 24, 32, 48 and 64 px, magnified and at real size, beside the old icon.
- `haetty.ico`: eight entries, 16 to 256 px, each byte-identical to its PNG in `windows/png/`, 8-bit RGBA (a script with
  the same checks as `icon.rs`'s test, which is not built on Windows; that test was not run). `haetty-gui` builds and
  links with it.
- Not checked: the taskbar itself with a build that holds the new icon. Waiting item 91 stays open until then.
