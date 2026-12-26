## haetty-vt

### `crates/haetty-vt/examples/feed.rs`

Feeding speed of `haetty-vt` alone, for the cases of `scripts/e2e/measure.sh`: plain lines, long wrapped lines, SGR-heavy.

```text
cargo run --release -p haetty-vt --example feed [CASE]
```

- `CASE` is `lines`, `wrapped` or `sgr`; any other name runs the SGR-heavy data. No argument runs all three.
- Input is fed in reads of 64 KiB to an 80x24 terminal with a 10 000 000 byte scrollback limit.
- Each case is run three times and the best time is kept.

### `crates/haetty-vt/src/color.rs`

Colour specifications as libghostty-vt reads them (`RGB.parse` in `terminal/color.zig`). OSC 4/10/11/12 and the theme files use the same syntax.

- `#rgb`, `#rrggbb`, `#rrrgggbbb`, `#rrrrggggbbbb`.
- `rgb` and `rrggbb` without `#`.
- `rgb:R/G/B`, 1-4 hex digits each; a component is scaled to a byte, truncating (as libghostty).
- `rgbi:R/G/B`, each 0.0-1.0.
- The X11 colour names (`x11_colors.rs`).
- `parse_palette_entry` reads a palette entry in Ghostty's config syntax, `N=COLOR`, with N 0-255 in decimal or with a `0x`, `0o` or `0b` prefix.

### `crates/haetty-vt/src/format.rs`

Screen dumps as plain text, VT sequences or HTML, byte for byte as libghostty-vt's formatter (`formatter.zig`) writes them with the options haetty's libghostty engine uses.

- The whole active screen, scrollback and rows; no extras (no palette, modes, cursor); no unwrapping; palette colours as indexes.
- `Format::Vt` writes SGR sequences with `\r\n` between rows. `Format::Html` writes inline styles in `<div>`s with `\n` between rows.
- `Terminal::format(kind, trim)`: `trim` drops trailing spaces from plain text rows.
- Underline kinds and colours are in VT and HTML dumps. Hyperlinks are in HTML only (`<a href>`, after the style's `<div>`, closed when the link changes); the VT dump has no OSC 8 for cells, as in libghostty.
- Not dumped, because `haetty-vt` does not keep them: the rows libghostty keeps above the alternate screen after `CSI 22 J` (hidden there, but dumped by libghostty).
- Output is written one page of libghostty's page list at a time (`rows_per_page`): each page starts in the default style, in HTML has its own wrapper, and closes its own `<a>`. A row costs 64 bits of metadata and 64 per cell against `GRID_BITS`; a width too wide for a standard page gets the standard 215 rows.
- Blank rows and cells are written only when text follows them, and that state is kept from page to page (libghostty's trailing state). A hyperlink is not style (libghostty's `hasStyling`).
- Scrollback lines keep no trailing blanks; past their end a cell is blank.
- Before a new row the style goes back to the default so that no background runs into the next row.
- HTML escapes the five special characters as entities and everything outside ASCII as a numeric entity; an `href` is written byte by byte, each as a character.
- Expected bytes in the tests are libghostty-vt 0.2.2's, taken with `haetty-vtdiff --probe`. The tests check:
  - blank rows and cells, trailing spaces, background-only cells;
  - every attribute, RGB and palette colours, a style kept across cells;
  - underline kinds and colours, and hyperlinks (HTML only);
  - HTML escapes, wide characters, clusters, the scrollback dumped too;
  - the alternate screen alone;
  - 215 columns, where a page holds 217 rows and HTML wraps each page.

### `crates/haetty-vt/src/grapheme.rs`

Grapheme cluster breaks for mode 2027 (DESIGN.md §10.7): uucode's `computeGraphemeBreak` (UAX #29 with GB9c and an emoji modifier tailoring), which libghostty-vt uses, on the classes in `grapheme_table.rs`.

- `breaks(a, b, state)` is called in order along a cluster, keeping `state`.
- Rules implemented: GB3-GB5, GB6-GB8 (Hangul), GB9, GB9a, GB9b, GB9c (Indic conjuncts), GB11 (emoji ZWJ and modifier sequences), GB12 and GB13 (regional indicator pairs).

### `crates/haetty-vt/src/grapheme_table.rs`

Generated. It holds `CLASSES`, the grapheme cluster break class of every code point that is not `Other`, as `(first, last, class)` ranges. Classes are numbered 0 Other, 1 Control, 2 Prepend, 3 CR, 4 LF, 5 RegionalIndicator, 6 SpacingMark, 7 L, 8 V, 9 T, 10 LV, 11 LVT, 12 Zwj, 13 Zwnj, 14 ExtendedPictographic, 15 EmojiModifierBase, 16 EmojiModifier, 17 InCBExtend, 18 InCBLinker, 19 InCBConsonant.

The classes are those uucode 0.2.0 (Unicode 17.0, the data libghostty-vt 0.2.2 builds with) derives. Written by `tools/gen-grapheme-table.py`; do not edit by hand.

```text
tools/gen-grapheme-table.py UCD_DIR [OUT]
```

`UCD_DIR` is the `ucd/` folder of the uucode package in Zig's cache. `OUT` defaults to this file's path. See DESIGN.md §10.7.

### `crates/haetty-vt/src/kitty.rs`

Kitty graphics protocol commands (`ESC _ G ... ESC \`), ported from libghostty (`src/terminal/kitty/graphics_*.zig`): parsing, the replies, the images and placements of each screen, deletion, and the cursor movement after a placement.

- Images are never drawn; only metadata is kept (ids, numbers, sizes, placements).
- As libghostty-vt (the `lib` build): only the direct medium (`t=d`) loads; files and shared memory are refused and never read. There is no PNG decoder, so a complete PNG answers "unsupported format".
- Animation commands (`a=f`, `a=a`, `a=c`) are parsed, not done. `Delete::Frames` deletes nothing, as in libghostty.
- Limits, as libghostty unless noted:
  - `MAX_DIMENSION` 10 000 for an image's width or height;
  - `MAX_SIZE` 400 MiB of data one image may hold while loading, and the most a zlib payload may inflate to;
  - `MAX_PAYLOAD` 65 MiB of payload bytes in one command (APC handler);
  - storage limit `LIMIT_START` 10 000 000 bytes for a new terminal, `LIMIT_RESET` 320 000 000 after a full reset (libghostty resets to its own, higher default);
  - automatic image ids start at `FIRST_AUTO_ID`, half-way through the range;
  - not in libghostty: `MAX_FEEDS` line feeds after a placement, so a huge `r=` cannot stall the terminal.
- Parsing:
  - `parse` returns `None` where libghostty drops a command without a reply (bad syntax, bad value, bad base64, too much data).
  - A key or value is a single non-digit character (its code) or a number; `z`, `H` and `V` are signed. One too long for its 11-byte buffer is dropped, with everything up to the data.
  - `parse_int` follows Zig's `std.fmt.parseInt` (base 10): optional sign, digits with `_` between them, within the range.
  - `base64` follows libghostty's (simdutf, forgiving): ASCII whitespace is skipped, padding is optional but checked when there, a single last character is an error, extra bits in the last character are not.
  - `m` counts only for the direct medium.
- Replies: nothing without an image id or number, nor while chunks are still coming, nor for an image whose id the terminal gave (`implicit`). An error reply names the last chunk's id only. A later chunk without `q` keeps the first chunk's; one with it sets it for the rest.
- Zlib: `inflated_len` takes a stream as libghostty's decoder (Zig's `std.compress.flate`) does. The header's method must be deflate with a window of at most 32 KiB (check bits and dictionary flag are not looked at); four bytes of Adler-32 must follow the data (their value is not checked); anything after is ignored. `None` means it does not inflate. A match reaching back before the start of the output is refused, as libghostty does.
- Storage: each screen has its own `Storage`. `top_row` is the absolute row of the screen's top line, so a placement keeps its absolute row and moves up with the text, as libghostty's pins do. On eviction the oldest images go, unused ones first.
- Placements and rows: after IND at the region's bottom the placements in the region move up a row, except on the screen's first row where they go to the first column; after SU only those of the alternate screen's full-screen region move, and not off the first row. When the scrollback is erased, placements in it go to the screen's top left. ED 2, ED 22, entering 1049 and leaving 1047 erase the screen's placements and the images they leave unused.
- Cursor after a placement: it goes to the image's last row (line feeds scroll as IND does), one column after its right edge, unless `C=1`.
- `Delete::Range` follows libghostty's test `id >= first or id <= last`, so every placement goes.
- Tests take expected bytes from libghostty-vt via `haetty-vtdiff --probe`, on a 20x4 screen. They check:
  - whitespace in the payload is skipped; CAN ends the string and it runs; SOS and PM strings are read as APC ones;
  - chunked transfers: an error names the last chunk's id, a query between chunks is its own command, each screen has its own load;
  - deletion and placement rows moving with the text;
  - the storage limit (two 6 MB images pass the 10 MB limit).

### `crates/haetty-vt/src/lib.rs`

haetty's own terminal engine in pure Rust (DESIGN.md §10). It knows nothing of haetty's sessions or wire types: `haetty-core` wraps it in its engine trait (feature `native`), and `haetty-vtdiff` compares it with libghostty-vt, the reference for every behaviour here. Where a name or note says "as libghostty", the behaviour was read off libghostty-vt 0.2.2 with `haetty-vtdiff --probe`.

Scope is stage E2: screen, cursor and the usual operations, SGR and colours, scroll regions, the alternate screen, wide characters, modes, replies to queries. Encoders and the rest are stage E3.

- Cells: a `Cell` is 8 bytes and `Copy` (DESIGN.md §10.3, §10.9). `content` is 0 for empty, below 0x110000 for that character alone, with the top bit set an index of a grapheme cluster in the terminal's table (`Terminal::text`). `style` is a number in the terminal's style table (`Terminal::style`); 0 is the default style. `Style::link` is a number in the link table (`Terminal::link`); 0 is none.
- Style table (DESIGN.md §10.9): the table only grows, and `Terminal::compact_styles` rebuilds it from the styles still in use once it reaches `COMPACT_AT`, so it stays bounded; hyperlinks are rebuilt the same way, keeping those of the kept styles, the pens and the saved cursors. A full table (65 535 styles) gives the erased form instead. Id 0 is always the default style and its erased form.
- Hyperlinks: the pen's link is set by OSC 8 only; SGR 0, DECRC and DECSC keep it (it is not part of the style in libghostty). A change of screen ends it. A link without an `id=` gets an implicit id of its own, so two links to one target stay two. OSC 8 parameters are `key=value` pairs between colons, read up to the first without `=`; an empty URI ends the link unless an id was given. The pen's link is renewed when the cursor goes to another dump page and on a resize (`renew_link`), so HTML dumps show `</a><a ...>`.
- Input: `Terminal::feed` runs a scanner (`Scanner`, `Pre`) in front of vte 0.15. It sees what vte does not tell: APC strings (answered in order with the replies around them), whether a CSI had parameter bytes, the exact parameter count as libghostty counts it (`CSI s` has none, `CSI 0 s` and `CSI ; s` one, `CSI 5 ; B` one; vte says 1, 1, 2, 2), and raw C1 bytes. Runs of printable ASCII of `ASCII_RUN` or more skip vte (`print_ascii`).
- vte 0.15 loses a character when a call completes the character the last one ended in and goes on to another character and the start of one more; so the bytes that complete it go to vte on their own first.
- Scanner and string rules, as libghostty (a VT500 parser): inside an escape or CSI sequence a C1 byte acts as its 7-bit form; the same in SOS/PM/APC strings, not in OSC. In a DCS string bytes from 0x80 are payload (the newest Ghostty's `dcs_passthrough`) and are not given to vte. CAN and SUB cancel CSI and APC; ESC starts over. SOS and PM are read as APC. APC bytes from 0xA0 up are not part of it. `OSC_KEEP` (1 MiB) of an OSC payload is kept; vte alone would split at 16 parameters. Strings other than kitty commands keep `KEEP` (4096) bytes; a kitty command is kept whole up to libghostty's limit, past it it is void.
- C1 controls: a raw C1 byte is invalid UTF-8 and prints as U+FFFD; one decoded from UTF-8 is ignored as in the newest Ghostty (0.2.2 printed it). C0 controls with no action (0x10-0x1F) do nothing, as in xterm and the newest Ghostty (0.2.2 printed them).
- Sequence parameters: a sequence with more parameters than it takes is ignored whole; colons are for SGR only; an explicit 0 does nothing for IL, DL, DCH, SU, SD and CBT, and moves nothing for HPR and VPR; TBC needs its parameter. SGR is parsed from the raw parameter bytes (`csi_raw`), because libghostty tells an empty field from a 0 (`48:5:` is void, `38:2::R:G:B` is not). `4:N` picks the underline kind (unknown is single); colon colour forms are `38:5:N`, `38:2:R:G:B`, `38:2:ID:R:G:B`; an empty last group is no parameter.
- Modes: DECRQM answers 1 set, 2 reset, 0 not recognised (private modes only). `OTHER_MODES` are modes libghostty answers DECRQM for that haetty-vt only keeps, with their defaults. XTSAVE and XTRESTORE cover the modes DECRQM knows; a mode never saved restores to its default. Only `CSI > 4 ; 2 m` turns modifyOtherKeys 2 on. Kitty keyboard flags above 31 make the whole push or set void. DECSLRM needs mode 69 (DECLRMM); `CSI s` with no parameters is DECSC only without it. Mouse reporting keeps one event value and one format value, the last mode set wins (`mouse_event`: 0 none, 1 X10, 2 normal, 3 button, 4 any; format 0 X10, 1 UTF-8, 2 SGR, 3 urxvt, 4 SGR pixels). Resize ends synchronized output; in-band resize reports come with resizes only.
- Replies: DECRQSS (`DCS $ q ... ST`) answers `1` for SGR, DECSTBM, DECSCUSR and DECSLRM (the last only with margins on), `0` for anything else, as the newest Ghostty; a request of three bytes or more is answered by nothing. Other DCS strings are not answered. DECID is answered as DA1 with `CSI ? 62;1;6;22;52 c`.
- Scrollback: its limit is in bytes (`sb_bytes`, as Ghostty's `scrollback-limit`; DESIGN.md §10.3); the oldest lines go while it is over (`dropped` counts them). A hard line end loses its trailing blanks when it goes there. Rows are copied to their own size rather than shrunk in place, which kept about three times the limit with short lines. Rows with kitty placements are not trimmed in a resize.
- Resize (`Terminal::resize`, libghostty's `PageList.resize`): with wider columns lines reflow first and rows change after, with narrower ones the other way round; reflow happens only on the primary screen and only while autowrap is on. The cursor and the saved cursor follow their cells; one that ends in the scrollback goes to the top left. The alternate screen is not reflowed and has no scrollback. Fewer rows trim blank lines at the bottom (not the cursor's); more rows pull the scrollback down only with the cursor on the last row.
- Wide characters and wrap: a wide character that does not fit in the last column leaves a spacer head there and goes to the next row (an empty cell at a right margin). Printing over half a wide character clears the other half. Printing stops at the right margin unless the cursor is already right of it. With autowrap off there is no pending wrap (xterm); libghostty sets it anyway (`Compat::PENDING_WRAP_WITHOUT_AUTOWRAP`). Insert and delete lines drop soft wraps of shifted rows; a row only cleared keeps its flags.
- Mode 2027: a character that does not start a new grapheme cluster joins the cell before the cursor, which becomes wide (VS16, a part with width of its own) or narrow (VS15); a zero-width character that starts a cluster is dropped when 2027 is off. A variation selector is kept only after a base that has one.
- Alternate screen (47, 1047, 1049, as libghostty's `switchScreenMode`, itself from xterm's `charproc.c`): 1047 erases the alternate screen on the way out; 1049 saves the cursor and erases on the way in (also when already there) and restores on the way out; each erase is an ED 2 with the alternate screen's own cursor; the cursor is copied across when the screen changes. The shape is not part of what DECSC saves.
- Erasing: ED 22 scrolls the rows down to the last one with content into the scrollback, then clears the screen. ED 3 and unknown ED modes keep a pending wrap. ISO protection (SPA, last set) makes ECH and EL leave protected cells; DECSCA protection only spares selective erasure (DECSEL). `protected_mode` never goes back to 0.
- Dirty tracking: `Terminal::take_dirty` says which viewport rows changed since the last call, as libghostty's render state; every row after a resize, a screen switch, a viewport scroll or new colours.
- Tab stops: TBC 0 clears the stop (ECMA-48 §8.3.154); libghostty toggles it (`Compat::TBC_TOGGLE`). CTC (ECMA-48 §8.3.17): 0 or none sets a stop at the cursor, 2 clears it, 5 clears all, anything else is ignored; DECST8C (`CSI ? 5 W`) resets them.
- `Compat`: libghostty behaviours haetty-vt does not follow (it follows ECMA-48 and xterm), each switchable for vtdiff's KNOWN check only (`docs/vtdiff/known.md`); with the switch on, a difference the entry explains must vanish. Nothing else sets them (`Terminal::set_compat`). The switches are `TBC_TOGGLE`, `ORIGIN_COLUMN_MOVES_ROW` (under origin mode CHA, HPA and HPR also move the cursor down by the region's top), `ORIGIN_ROW_MOVES_COLUMN` (VPA and VPR also move right by the left margin, VPR also down by the region's top), `PENDING_WRAP_WITHOUT_AUTOWRAP` and `SELFTEST_BREAK` (vtdiff's self-test: CUF moves one column too far).
- `Colors::palette` is `None` for libghostty's built-in colours 0-15 (`DEFAULT_16`); `palette256` adds xterm's 6x6x6 cube and grey ramp. `Colors::dark` of `None` means unknown.
- Tests check: the style table stays bounded under 200 000 distinct colours while on-screen cells keep theirs; OSC 8 id and pair handling; links kept by SGR 0 and DECRC, dropped by erasing, absent on a new alternate screen; CTC and DECST8C; a character split across inputs followed by an ASCII one (vte 0.15 alone would lose it); SGR 4:x, 21, 24, 58, 59; random escape-heavy input with resizes and viewport scrolls, with no panic and the screen whole.

### `crates/haetty-vt/src/width.rs`

Cell width of a character (DESIGN.md §10.2). The tables are generated from libghostty-vt (`width_table.rs`), so the two engines agree by construction.

- `width` is 0, 1 or 2 cells.
- `vs_base` says a variation selector (U+FE0E, U+FE0F) can follow the character; `vs_base_2027` is the same under mode 2027, where libghostty asks Unicode's `emoji_vs_base`.

### `crates/haetty-vt/src/width_table.rs`

Generated. It holds the cell widths as libghostty-vt 0.2.2 gives them, as inclusive `(first, last)` code point ranges:

- `ZERO`: code points that take no cell of their own;
- `WIDE`: code points that take two cells;
- `VS_BASE`: code points a variation selector (U+FE0E, U+FE0F) can follow; after others it is dropped;
- `VS_BASE_2027`: the same under mode 2027 (grapheme clustering).

Written by `haetty-vtdiff --gen-width FILE`, which writes every code point after an `a` on a cleared line and reads its width from the cursor (DESIGN.md §10.2). It needs the libghostty-vt reference engine. Do not edit by hand.

```text
haetty-vtdiff --gen-width FILE
```

### `crates/haetty-vt/src/x11_colors.rs`

Generated. It holds `X11`, the X11 colour names (rgb.txt as libghostty-vt 0.2.2 has it) with their RGB values, in lower case and sorted. Written by `tools/gen-x11-colors.py`; do not edit by hand.

```text
tools/gen-x11-colors.py RGB_TXT [OUT]
```

`RGB_TXT` is libghostty-vt's `src/terminal/res/rgb.txt` (in the `libghostty-vt-sys` build output, `out/ghostty-src/`). `OUT` defaults to this file's path. Names are matched ignoring ASCII case, as libghostty does (DESIGN.md §10.7).

### `crates/haetty-vt/Cargo.toml`

`miniz_oxide`: zlib inflate for kitty graphics payloads (`o=z`); pure Rust, no allocation.
