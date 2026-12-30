## haetty-desktop

The remote desktop's picture codec (stage RD1): the wire types a daemon and a window share, the encoder that turns captured frames into updates, and the decoder that applies updates to a canvas. Pure Rust, no unsafe code, no platform code: it builds the same on Linux and Windows. It is also re-exported as `haetty_proto::desktop`. Design: `docs/design/28-remote-desktops.md`.

Pixels are shown content (RULES #11): `Pixels` prints only its length and `Canvas` only its size in `Debug`, nothing here logs or writes a picture, and the tests use synthetic pictures only.

### `crates/haetty-desktop/src/lib.rs`

Declares the modules: `apply`, `canvas`, `input`, `tiles`, `wire` are public, `motion` is the encoder's own.

- Dependencies: `lz4_flex` (block format only), `jpeg-encoder` and `zune-jpeg` (no default features), `serde`; `postcard` for tests only.

### `crates/haetty-desktop/src/wire.rs`

The types that cross the link (`ClientMsg::DesktopOpen`, `DaemonMsg::DesktopUpdate` and the others carry them; `docs/code/haetty-proto.md`).

- `TILE` is 64: tiles are 64 by 64 pixels on a grid from the top left, the last column and row are narrower. `MAX_UPDATE_BYTES` is 4 MiB: the most one `Update` may carry in encoded ops (the encoder splits above that; a reader refuses a `Pixels` above it).
- `Rect { x, y, w, h }` in canvas pixels, all `u16`. `Update { desk, seq, stamp_ms, width, height, reset, more, ops, cursor }`: `width` and `height` are the size of the whole picture after the update.
- `Op::Copy { from, to_x, to_y }` copies a rectangle of the picture as it is when the op is reached, source and destination may overlap (memmove: the result is as if the source had been copied first). `Op::Fill { rect, rgb }` is one colour (`0x00RRGGBB`). `Op::Tile { rect, codec, data }` is at most one tile.
- `Codec::Lz4`: `data` is one lz4 block (`lz4_flex::block::compress`, no size prefix) of the tile's pixels, row by row, each pixel a `u32` little endian `0x00RRGGBB` (the same packing as `Canvas::pixels`), `w * h * 4` bytes before compression. `Codec::Jpeg`: a baseline JPEG of exactly `w` by `h` pixels, quality 80, decoded to RGB.
- `CursorPos { x, y, visible }` is the pointer in canvas pixels; the pointer is not drawn into the picture.
- `Source` (`Auto`, `X11`, `Portal`) and `Opened` (`Ready`, `Refused`) are the open request and its answer.

### `crates/haetty-desktop/src/canvas.rs`

`Canvas { width, height, pixels }`: `pixels` is `0x00RRGGBB`, row by row, no padding, `width * height` long. `Canvas::new(w, h)` is black. A canvas of 0 by 0 is "nothing yet": only a `reset` update gives it a size.

### `crates/haetty-desktop/src/tiles.rs`

The encoder. `Encoder::new()` then, for every captured frame, `encode(desk, seq, stamp_ms, frame, damage, cursor) -> Vec<Update>`.

- `Frame { width, height, stride, bgrx }`: BGRx bytes, `stride` bytes per row; the fourth byte of a pixel is ignored. A frame whose size is 0 or whose buffer is shorter than `stride * (height - 1) + width * 4` gives an empty result and changes nothing.
- The encoder keeps the last frame it sent. The first frame and a frame of another size are sent whole with `reset = true` (flat tiles as `Fill`, the others lz4; never JPEG).
- Other frames are compared tile by tile with that picture. `damage` (`None` = unknown) only limits the search: tiles that touch no damage rectangle are taken as unchanged, and nothing else of `damage` is trusted. Pass `Some(&[])` to say "the same frame again": that is how a screen that stopped moving gets refined (below).
- When at least 3 tiles changed, a search for motion runs (`motion.rs`): a vertical scroll, a horizontal scroll and, when at least 8 tiles changed, any other shift (a moved window). A shift found becomes one `Op::Copy`; it is applied to the encoder's picture and the changed tiles are compared again. Up to 3 copies are looked for, and only while at least half of the changed tiles are still unexplained. The copies come first in the update and are applied in order. A search that finds nothing for 16 or more changed tiles twice in a row is not repeated for the next 2, 4, then 8 encodes, so that a video region does not pay for it every frame (a scroll that starts inside that wait is sent as tiles); an encode with fewer than 3 changed tiles ends the wait.
- What is left changed is sent as `Fill` (one colour), `Tile` lz4, or, for a tile that changed in 3 or more encodes in a row (a copy that made it equal counts as unchanged), `Tile` JPEG when the lz4 form is at least 4096 bytes and the JPEG is at most half of it (text and flat art stay lossless, video and photographs go JPEG). Changes are counted from the encode after the first frame. The encoder remembers the true pixels; a JPEG tile (and a tile a copy filled from JPEG tiles) is "lossy": the window holds an approximation.
- A lossy tile that does not change in an encode is sent again lossless in that encode, so a screen that stopped ends exact. Call `encode` again with the same frame (and `Some(&[])` as damage) after a frame that sent JPEG tiles; a daemon does this when no new frame arrives for a moment.
- Nothing changed, no lossy tile, cursor the same: an empty `Vec`. `cursor` is the pointer now (`None` = no news); it is sent when it differs from the last one sent, alone as one update without ops. In a split result only the last part carries it.
- Parts: the ops of one encode are split into updates of at most `MAX_UPDATE_BYTES` of encoded ops (a part holds at least one op). All parts have the same `seq`, `stamp_ms`, `desk`, `width`, `height`; `more` is true on all but the last, `reset` only on the first. A reader applies the parts in order and draws after the last.
- Cost, 1920 by 1200, release build, on a machine at load 20 of 8 cores (so upper bounds; `cargo test --release -p haetty-desktop bench_encoder -- --ignored --nocapture` prints them, with synthetic pictures only): an encode with nothing changed 1.9 ms (whole frame) or 0.3 ms (damage 800 by 600); one typed glyph 0.07 ms; one line of scroll of the whole screen 9.8 ms and of half the screen 5.9 ms (both include the tiles of the new line); a 640 by 360 video region changing every frame 7.5 ms; a dragged 640 by 480 window 13.6 ms.

### `crates/haetty-desktop/src/motion.rs`

The encoder's motion search (`find`): input is the encoder's picture (before this frame), the new frame's BGRx bytes, the changed tiles; output at most one `Move` (source rectangle, destination). Nothing is converted or copied first; the search reads the frame in place.

- Shifts are proposed by votes: unique hashes of the old picture's rows (per 64 pixel tile column, every 4th pixel) against the new rows for a vertical shift, of columns (per 64 row band, every 4th row) for a horizontal one, of 16 pixel row segments with sharp edges for any other shift. Row and column shifts reach 128 pixels beyond the changed area, the other shifts 192. Only the two best-voted shifts of a kind are tried.
- A shift is accepted only after comparing the pixels (blocks of 16 by 16, then the rectangle widened pixel by pixel), so a hash collision costs a missed copy at worst, never a wrong picture. Rectangles lie inside the bounding box of the changed tiles; the one that covers the most changed blocks wins and needs at least 16 of them.

### `crates/haetty-desktop/src/apply.rs`

The decoder: `Canvas::apply(&Update) -> Result<Vec<Rect>, ApplyError>`; the rectangles are what changed, in canvas pixels (the whole canvas for `reset`).

- `reset` replaces the canvas by a black one of the update's size (at most `MAX_CANVAS_PIXELS`, 2^26 pixels = 256 MiB; more is `TooLarge`, a zero side is `BadSize`). A later part of the same picture (`reset` false) must carry the canvas's size, else `Mismatch`.
- Every op is checked against the canvas first: a rectangle with a zero side or outside the canvas is `OutOfBounds`, a tile wider or taller than 64 is `BadTile`, an lz4 block that does not give exactly `w * h * 4` bytes (it is decompressed into a 16 KiB buffer, never more) is `Lz4`, a JPEG that is not `w` by `h` pixels or does not decode is `Jpeg` (the decoder is limited to `w` by `h` before it allocates).
- On an error the update is dropped half applied: the ops before the bad one stay. The caller ends the desktop (or asks for a new `reset`). It never panics and never allocates more than the canvas plus one tile for a hostile update.
- `Canvas::try_new(width, height)` is the constructor for a size that came from the other side: `None` for a zero side, more than `MAX_CANVAS_PIXELS` pixels or a failed allocation.
- `copy_rect` (crate private) is the memmove-like rectangle copy the encoder uses on its own picture, so both sides agree on overlapping copies.

### `crates/haetty-desktop/src/tests.rs`

The crate's tests, all on synthetic pictures made from a seeded hash (text-like, noise, flat and gradient areas); no real screen is ever used and nothing is written to disk.

- Encoder: the first frame is a reset and exact after decoding; flat tiles become fills; typing is small; nothing changed sends nothing; damage restricts the search; cursor-only changes; vertical and horizontal scrolls and a moved window are copies (also inside a pane); a size change resets; invalid frames give nothing; moving noise becomes JPEG and is refined to lossless when it stops, also after a scroll; a big change is split into parts that fit `MAX_UPDATE_BYTES`; an update survives postcard.
- Decoder: overlapping copies move like memmove; `apply` refuses what does not fit (sizes, rectangles, bad lz4 and JPEG tiles); a canvas of an announced size is built only inside the pixel cap (`Canvas::try_new`); random hostile and truncated updates never panic and never grow the canvas past the cap.
- `bench_encoder` is ignored: `cargo test --release -p haetty-desktop bench_encoder -- --ignored --nocapture` prints the encode cost of synthetic 1920 by 1200 scenes.

### `crates/haetty-desktop/src/input.rs`

The payloads of keyboard and mouse input to a shown desktop (stage RD2, design/29 section 29.10). They are plain structs; the wire messages that carry them (`ClientMsg::DesktopInput`, `DesktopKey`, `DesktopPointer`, `DesktopButton`, `DesktopWheel` and `DaemonMsg::DesktopInputState`) come with the protocol change.

- `Arm { desk, on }`, `Key { desk, keysym, code, down }`, `Pointer { desk, x, y, w, h }`, `Button { desk, button, down }`, `Wheel { desk, dx, dy }`. `keysym` is an X11 keysym (a character without a named keysym is `0x01000000 | code point`, `unicode_keysym`); `code` is the evdev scancode of the physical key, 0 when unknown. `x`, `y` are in the picture the sender saw and `w`, `h` its size (the receiver drops a position computed for another size). `button` is 1 left, 2 middle, 3 right, 8 back, 9 forward. `dx`, `dy` are in 1/120 of a notch, positive up and right (the Windows convention).
- Committed text and a release of everything held have no message of their own: a committed character is a `Key` down and up with its Unicode keysym and code 0, and a release is a `Key` or `Button` with `down` false for each key and button held.
- `valid()` on `Key`, `Pointer`, `Button` and `Wheel` is the bound a receiver applies before it acts: a known keysym range, `code` at most `MAX_KEY_CODE` (0x2ff), a position inside a non-empty picture, one of `BUTTONS`, at most `MAX_WHEEL` (16 notches) per event. A malformed value is refused, never a panic.
- `InputState` (`Granted`, `Waiting`, `Refused { reason }`) is the daemon's answer; `InputState::refused` makes the reason one plain line of at most `MAX_REASON` (120) characters.
- `Debug` of every payload prints only that it is a key, pointer, button or wheel event, never a keysym, a text or a coordinate (RULES #11, nothing typed is logged).
