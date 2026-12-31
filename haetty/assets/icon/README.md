# haetty application icon

All generated files in this directory are committed, so building haetty needs
no SVG rasterizer or other conversion tool. The tools below are only needed to
regenerate the files after a design change.

## Files

| File | What it is |
| --- | --- |
| `haetty.svg` | The master drawing (256×256 canvas). |
| `png/haetty-N.png` | Renders of `haetty.svg` at N = 16, 20, 24, 32, 40, 48, 64, 128, 256, 512 px (8-bit RGBA, transparent margins). |
| `windows/haetty.svg` | The Windows drawing: the same design as `haetty.svg`, larger on its canvas and with the background `#000000` instead of `#23140E`. |
| `windows/png/haetty-N.png` | Renders of `windows/haetty.svg` at N = 16, 20, 24, 32, 40, 48, 64, 256 px. |
| `macos/draw.swift` | Draws the macOS icon with CoreGraphics (needs Xcode's command line tools): the Windows design with a black background, on Apple's grid (an 824 px rounded square on a 1024 px canvas). `swiftc draw.swift -o draw && ./draw haetty.iconset`. |
| `macos/haetty.icns` | That output, packed with `iconutil -c icns haetty.iconset`; `tools/macos-app.sh` puts it into the app. |
| `haetty.ico` | Windows icon with the sizes 16, 20, 24, 32, 40, 48, 64, 256 (PNG-compressed entries), made from `windows/png/`. |
| `tools/pngio.py` | Minimal PNG reader/writer (Python standard library only). |
| `tools/build_ico.py` | Packs the PNGs into `haetty.ico`. |
| `tools/magnify.py` | Nearest-neighbour upscaler used for the small-size check. |
| `rgba/haetty-64.rgba` | The 64 px render as raw RGBA (64×64×4 bytes, row-major, no header): the X11 window icon, embedded so haetty needs no PNG decoder at run time. |
| `tools/rgba.py` | Writes that raw RGBA from a PNG. |
| `check/*.png` | Magnified copies of the 16/24/32/48 px renders used to review small sizes. |

The 20 and 40 px renders exist only for the `.ico` (Windows uses them at 125 %
scaling), but they are kept as `png/haetty-20.png` / `png/haetty-40.png` so the
`.ico` can be rebuilt from committed files alone.

No file is hand-adjusted. Every PNG is the unmodified resvg output; the review
of the 16, 24, 32 and 48 px renders (see "Small-size check") found the prompt
`>`, the underscore cursor and the top bar recognisable at every size.

## Source

The design is the user's own (`haetty-E-grey.svg`). The design file carried a
`<metadata><c2pa:manifest>…</c2pa:manifest></metadata>` element (a
content-credential manifest, about 7.7 KB of base64). For `haetty.svg` that
`<metadata>` element and the root tag's then unused `xmlns:c2pa`
declaration were removed; every drawing element, attribute and value is
identical to the design file. Result: 1396 bytes. Removing the declaration
(2026-11-06) changed no rendered pixel: resvg's output at all ten sizes is
byte-identical before and after, and identical to the committed PNGs.

The removal was done with:

```sh
python3 - <<'EOF'
import pathlib
src = pathlib.Path("haetty-E-grey.svg").read_bytes()
a = src.index(b"<metadata>")
b = src.index(b"</metadata>") + len(b"</metadata>")
out = src[:a] + src[b:]
out = out.replace(b' xmlns:c2pa="http://c2pa.org/manifest"', b"")
pathlib.Path("haetty.svg").write_bytes(out)
EOF
```

2026-12-01, at the person's request: the gradients were removed, and the bar
and the `>` became solid #C8531F, the background #23140E; the underscore stays
#B4B2AF. `haetty.svg` is the person's drawing as given (723 bytes); every file
below was made again from it with the commands below.

2026-12-17, at the person's request ("윈도우 로고 나머지는 냅두고 배경만 아예 검은색으로"): the Windows icon alone
gets a black background. `windows/haetty.svg` is `haetty.svg` with the one fill `#23140E` changed to `#000000`
(`sed 's/fill="#23140E"/fill="#000000"/' haetty.svg > windows/haetty.svg`); the bar, the `>`, the underscore and the
faint outline are the same. Linux keeps `haetty.svg` and `png/`: nothing of theirs changed.

2026-12-27, at the person's request ("아이콘 사이즈 조금키워 윈도우용만"): the Windows drawing fills more of its canvas.
The window is 256×224 instead of 232×184 (the full width, 12 % margins at the top and bottom together instead of 28 %),
the `>` and the underscore are 7 to 25 % larger, colours are the same. The window's edges and the bar's lower edge lie
on multiples of 16 units, so they are sharp at 16, 32 and 48 px. `windows/haetty.svg` is no longer made from
`haetty.svg` by the `sed` line above. Linux's files are unchanged.

## Tools and versions

- resvg 0.49.0 (CLI), installed with `cargo install resvg --root ~/m4/tools`
  (cargo 1.99.1, rustc 1.99.1), binary at `~/m4/tools/bin/resvg`.
- Python 3.12.3, standard library only (`struct`, `zlib`).
- Produced on WSL Ubuntu, 2026-11-05. Made again on kramers (Ubuntu 26.04)
  2026-12-01 with resvg 0.49.0 (`cargo install resvg --version 0.49.0 --locked`)
  and Python 3; that resvg rendered the previous `haetty.svg` byte-identical to
  the committed PNGs at all ten sizes before the new design was rendered.

Byte-identical PNGs need the same resvg version.

## Commands

Run from `assets/icon/`:

```sh
# 1. PNG renders
for n in 16 20 24 32 40 48 64 128 256 512; do
  resvg --width $n --height $n haetty.svg png/haetty-$n.png
done

# 2. Windows icon: its own renders, then the .ico (reads windows/png/haetty-{16,20,24,32,40,48,64,256}.png)
for n in 16 20 24 32 40 48 64 256; do
  resvg --width $n --height $n windows/haetty.svg windows/png/haetty-$n.png
done
python3 tools/build_ico.py

# 3. Raw RGBA for the X11 window icon
python3 tools/rgba.py png/haetty-64.png rgba/haetty-64.rgba

# 4. Magnified check images (nearest neighbour; 16 px x16, 24 px x12, 32 px x8, 48 px x6)
python3 tools/magnify.py png/haetty-16.png 16 check/haetty-16-rendered-x16.png
python3 tools/magnify.py png/haetty-24.png 12 check/haetty-24-rendered-x12.png
python3 tools/magnify.py png/haetty-32.png  8 check/haetty-32-rendered-x8.png
python3 tools/magnify.py png/haetty-48.png  6 check/haetty-48-rendered-x6.png
```

`tools/build_ico.py` can also be called as
`python3 tools/build_ico.py OUT.ico IN1.png IN2.png ...`. It writes an ICONDIR
(6 bytes), one 16-byte ICONDIRENTRY per image (sorted by size, planes 1,
32 bpp, width/height byte 0 for the 256 px entry) and then each PNG file
unchanged as the entry data. PNG-compressed entries are valid since Windows
Vista. The entries were checked to decode with the Windows WPF
`IconBitmapDecoder` (all eight frames, 16 to 256 px, Bgra32).

If a small size ever has to be hand-adjusted, store the adjusted file as
`png/haetty-N.png`, keep the plain resvg output as `png/rendered/haetty-N.png`,
skip that size in step 1, and rebuild the `.ico` with step 2.

## Small-size check

Each small render was magnified with nearest-neighbour scaling (pixels copied
as blocks, alpha kept) and inspected (2026-12-01, the solid design):

- 16 px (`check/haetty-16-rendered-x16.png`): the bar is one #C8531F row over
  one darker row (#4D2413); the `>` is a one-pixel staircase whose strongest
  pixels are #923F1A (contrast 2.5:1 on #23140E: the thin stroke blends with
  the background); the cursor is a four-pixel line in #908B87 (5.3:1) to the
  right of the `>`'s lower end. The bar, the `>` and the `_` are told apart by
  place and shape. Not adjusted.
- 24 px (`check/haetty-24-rendered-x12.png`) and 32 px
  (`check/haetty-32-rendered-x8.png`): the `>` reaches full #C8531F (4.0:1)
  and the cursor full #B4B2AF (8.4:1). Not adjusted.
- 48 px (`check/haetty-48-rendered-x6.png`): clean, no issues.

## Where haetty uses them

- `crates/haetty-gui/build.rs`: links `haetty.ico` into `haetty.exe` (icon
  resource 1, via mingw's `windres`); the window's small and big icons on
  Windows are loaded from that resource.
- `crates/haetty-gui/src/icon.rs`: embeds `rgba/haetty-64.rgba` (X11 window
  icon), the hicolor PNGs 16–512 and `haetty.svg` for `haetty install-desktop`.
