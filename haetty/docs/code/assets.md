## assets

### `assets/icon/tools/build_ico.py`

Packs PNG files into one Windows `.ico` (Python standard library only).

```text
python3 tools/build_ico.py                          (from assets/icon/)
    reads windows/png/haetty-{16,20,24,32,40,48,64,256}.png, writes haetty.ico
python3 tools/build_ico.py OUT.ico IN1.png IN2.png ...
    explicit output and inputs
```

- Each entry is stored as the PNG file itself (PNG-compressed icon entries are valid since Windows Vista).
- Layout: `ICONDIR` (6 bytes), one `ICONDIRENTRY` (16 bytes) per image, then the image data. Width and height bytes of 0
  mean 256. An entry is: width, height, colour count, reserved, planes (1), bit count (32), data size, offset.

### `assets/icon/tools/magnify.py`

```text
python3 tools/magnify.py IN.png FACTOR OUT.png
```

Nearest-neighbour upscaler for the small-size check images. Every source pixel becomes a `FACTOR` x `FACTOR` block;
colours and alpha are copied unchanged (no smoothing, no background), so the result shows exactly what the small icon
contains.

### `assets/icon/tools/pngio.py`

Minimal PNG reader and writer (Python standard library only). It reads 8-bit non-interlaced PNGs of colour type 6 (RGBA)
or 2 (RGB), which covers resvg's output, and writes 8-bit RGBA PNGs. `png_size` returns (width, height, bit depth, colour
type) from the IHDR chunk; `read_png` returns (width, height, rows) with `rows[y]` a list of (r, g, b, a).

### `assets/icon/tools/rgba.py`

```text
python3 tools/rgba.py png/haetty-64.png rgba/haetty-64.rgba
```

Writes the raw RGBA (row-major, 4 bytes per pixel, no header) of a PNG, for the X11 window icon: haetty embeds it so it
needs no PNG decoder at run time.
