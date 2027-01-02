# ratty application icon (staged for the post-North-Star rename)

These files stage the confirmed `ratty` application icon (`D3-24 + R-2`) ahead
of the post-North-Star `haetty` -> `ratty` rename. Active `haetty` builds still
embed `assets/icon/haetty.*`; at rename time these files replace them as
`assets/icon/ratty.*`.

## Design specification (`D3-24 + R-2`)

- Palette:
  - Window body: `#000000`
  - Top bar: `#2C2C30`
  - Prompt `>`: `#F0F0F2`
  - Cursor `_`: `#909096`
  - Outer border stroke: `#FFFFFF` at `0.15` opacity
  - Rat-ear motif inside the upper-right of the top bar: `#C8531F` (the original
    `haetty` orange, kept solely on the ear silhouette)
- Geometry (Windows `256x256` canvas, window `0,16` `256x224` `rx=20`, top bar
  height `36`, bar bottom `y=52`):
  - Single connected mitered polyline (`stroke-width="4"`,
    `stroke-linecap="round"`, `stroke-linejoin="miter"`,
    `stroke-miterlimit="8"`):
    `points="183,47 190.5,27 198,47 222,47 229.5,27 237,47"`
  - Both outer ear endpoints (`x=183`, `x=237`) and the horizontal crown bridge
    (`x=198..222`, width `24`) lie on the same baseline `y=47`, preserving a
    dark-grey margin above `y=52` and a right margin of `19` (`256 - 237`).
- Linux master (`256x256` canvas, window `12,36` `232x184` `rx=18`, top bar
  height `32`, bar bottom `y=68`):
  - Proportional polyline (`stroke-width="3.6"`):
    `points="178,63.5 184.75,45.8 191.5,63.5 213.5,63.5 220.25,45.8 227,63.5"`
- macOS (`1024x1024` canvas, `824x824` rounded square at `100,100` `rx=185`,
  top bar height `120`):
  - CoreGraphics mitered path (`lineWidth=13`, `miterLimit=8`):
    `(626,204) -> (650,140) -> (674,204) -> (752,204) -> (776,140) -> (800,204)`

## Files

| File | What it is |
| --- | --- |
| `ratty.svg` | Linux master drawing (`256x256` canvas, transparent margins). |
| `png/ratty-N.png` | Unmodified `resvg 0.49.0` renders of `ratty.svg` at `N = 16, 20, 24, 32, 40, 48, 64, 128, 256, 512` px. |
| `windows/ratty.svg` | Windows master drawing (`256x256` canvas, `256x224` window). |
| `windows/png/ratty-N.png` | Unmodified `resvg 0.49.0` renders of `windows/ratty.svg` at `N = 16, 20, 24, 32, 40, 48, 64, 256` px. |
| `ratty.ico` | Windows multi-size icon (`16, 20, 24, 32, 40, 48, 64, 256` px PNG entries), packed with `../tools/build_ico.py`. |
| `rgba/ratty-64.rgba` | Raw `64x64x4` RGBA (`16384` bytes, row-major, no header) for the X11 window icon, written with `../tools/rgba.py`. |
| `check/*.png` | Nearest-neighbour magnified renders (`16x16`, `24x12`, `32x8`, `48x6`) from `../tools/magnify.py`. |
| `macos/draw.swift` | CoreGraphics generator for `ratty.iconset` (`swiftc draw.swift -o draw && ./draw ratty.iconset && iconutil -c icns ratty.iconset`). |

## Reproduction commands

Run from `assets/icon/`:

```sh
for n in 16 20 24 32 40 48 64 128 256 512; do
  resvg --width $n --height $n ratty/ratty.svg ratty/png/ratty-$n.png
done

for n in 16 20 24 32 40 48 64 256; do
  resvg --width $n --height $n ratty/windows/ratty.svg ratty/windows/png/ratty-$n.png
done

python3 tools/build_ico.py ratty/ratty.ico \
  ratty/windows/png/ratty-16.png \
  ratty/windows/png/ratty-20.png \
  ratty/windows/png/ratty-24.png \
  ratty/windows/png/ratty-32.png \
  ratty/windows/png/ratty-40.png \
  ratty/windows/png/ratty-48.png \
  ratty/windows/png/ratty-64.png \
  ratty/windows/png/ratty-256.png

python3 tools/rgba.py ratty/png/ratty-64.png ratty/rgba/ratty-64.rgba

python3 tools/magnify.py ratty/png/ratty-16.png 16 ratty/check/ratty-16-rendered-x16.png
python3 tools/magnify.py ratty/png/ratty-24.png 12 ratty/check/ratty-24-rendered-x12.png
python3 tools/magnify.py ratty/png/ratty-32.png  8 ratty/check/ratty-32-rendered-x8.png
python3 tools/magnify.py ratty/png/ratty-48.png  6 ratty/check/ratty-48-rendered-x6.png
```

## Small-size check

Rendered on `kramers` with `resvg 0.49.0` (`2027-01-02`) and inspected without
hand adjustment:

- `16 px` (`check/ratty-16-rendered-x16.png`): monochrome `#F0F0F2` `>` and
  `#909096` `_` stand at high contrast against `#000000`; the `#2C2C30` top bar
  carries two warm `#C8531F` accent pixels on the upper right.
- `24 px` (`check/ratty-24-rendered-x12.png`) and `32 px`
  (`check/ratty-32-rendered-x8.png`): both `#C8531F` ear peaks and the flat
  crown bar between them resolve cleanly inside the `#2C2C30` top bar.
- `48 px` (`check/ratty-48-rendered-x6.png`): sharp mitered ear tips with clear
  dark-grey bottom margin above the window body.
- `ratty.ico`: all eight PNG entries (`16, 20, 24, 32, 40, 48, 64, 256` px)
  verified to decode as `Bgra32` with Windows WPF `IconBitmapDecoder`.
