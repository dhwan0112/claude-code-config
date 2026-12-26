## haetty-desktop

The remote desktop's shared types (stage RD1): the wire types a daemon and a window share and the picture canvas a window draws. Pure Rust, no unsafe code, no platform code: it builds the same on Linux and Windows. Design: `docs/design/22-remote-desktops.md`. The tile encoder and decoder come in a later RD1 commit.

Pixels are shown content (RULES #11): `Pixels` and `Canvas` print only their size in `Debug`, and nothing here logs or writes a picture.

### `crates/haetty-desktop/src/lib.rs`

Declares the public modules `canvas` and `wire`.

- Dependencies: `serde`.

### `crates/haetty-desktop/src/wire.rs`

The types that will cross the link.

- `TILE` is 64: tiles are 64 by 64 pixels on a grid from the top left, the last column and row are narrower. `MAX_UPDATE_BYTES` is 4 MiB: the most one `Update` may carry in encoded ops (a reader refuses a `Pixels` above it).
- `Rect { x, y, w, h }` in canvas pixels, all `u16`. `Update { desk, seq, stamp_ms, width, height, reset, more, ops, cursor }`: `width` and `height` are the size of the whole picture after the update.
- `Op::Copy { from, to_x, to_y }`, `Op::Fill { rect, rgb }` (`0x00RRGGBB`), `Op::Tile { rect, codec, data }` (at most one tile; `Codec::Lz4` or `Codec::Jpeg`).
- `CursorPos { x, y, visible }` is the pointer in canvas pixels; the pointer is not drawn into the picture.
- `Source` (`Auto`, `X11`, `Portal`) and `Opened` (`Ready`, `Refused`) are the open request and its answer.

### `crates/haetty-desktop/src/canvas.rs`

`Canvas { width, height, pixels }`: `pixels` is `0x00RRGGBB`, row by row, no padding, `width * height` long. `Canvas::new(w, h)` is black. `Debug` prints the size and the pixel count, never the pixels.
