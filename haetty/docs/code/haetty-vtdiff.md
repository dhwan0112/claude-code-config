## haetty-vtdiff

Differential test tool: the same bytes go into libghostty-vt (the reference) and haetty's own engine, and the two are compared cell by cell (DESIGN.md §10.5).

### `crates/haetty-vtdiff/src/main.rs`

```text
cargo run -p haetty-vtdiff --release -- [--corpus DIR] [--fuzz N] [--chunk BYTES] [--report FILE]
```

- Inputs: the recorded corpus (every file in `DIR`), synthetic load, vttest-like scenarios aimed at hidden state, scenarios with resizes, and `N` seeded fuzz streams (default 20).
- Each input runs twice: cut at fixed chunk boundaries (`--chunk`, default 4096 bytes), and cut at random points (a parser state at a chunk edge).
- After every chunk both engines are fed. They are compared every `--every` bytes (default 1024), after each resize and at the end: grid size, every cell (text, width, fg, bg, flags, underline kind and colour), cursor, modes, title, pwd, scrollback rows, and the reply bytes. Replies are compared once; each checkpoint compares what came since. The scrollback limit is large enough that neither engine drops rows: their byte accounting differs on purpose (DESIGN.md §10.3), and eviction is tested on its own.
- The first difference of an input is printed with the input offset, row, column, field, both values and the last bytes fed. The summary gives the match rate per field and per input category. Exit status is 1 when anything differs.
- Other options of the main run: `--ref ghostty-main|ghostty-0.2.2` (the reference; anything else exits 2), `--outcomes FILE`, `--known FILE` and `--candidates FILE` (known-difference lists, defaults `docs/vtdiff/known-vt-differences.txt` and `docs/vtdiff/known-candidates.txt`; format in `docs/vtdiff/known.md`).
- At the end of every run the screen dumps (`dump`: plain, VT, HTML) of both engines are compared too. The report counts identical dumps per format, for all runs and for runs whose screens were identical throughout; the FAIL accounting does not count them. A dump difference is given a cause from `CAUSES` (underline style or colour, hyperlink, other); the first two are state haetty-vt does not keep, recognised by what the reference dump has around the first difference.

Development aids:

```text
--probe 'BYTES' [COLS ROWS]  both engines' state after BYTES (`\e`, `\xNN`, `\\`), and what differs
--bisect NAME                the named input byte by byte: the first byte after which they differ,
                             and a minimal input that still differs (delta debugging)
--bisect-dump NAME           the shortest prefix of the named input whose dumps differ, minimised
--diverge NAME               where the named input's engines first part, hidden state included (their
                             answers to state queries before each ESC), minimised under that
--gen-width FILE             writes `haetty-vt`'s width tables from libghostty-vt
--gen-keys FILE              writes haetty-core's key and mouse types (`keys.rs`) from libghostty-vt
--encoders [--report FILE]   key, mouse, paste and focus encoding of both engines, compared
--refresh                    the libghostty engine's render-state refresh modes: stale rows, rows copied, time
--colors                     colour and palette-entry parsing (themes, OSC) against libghostty-vt's
--dump NAME [BYTES]          the named input's bytes (escaped), resizes marked
```

- The single-reference tools (`--probe`, `--diverge`, `--bisect`, `--bisect-dump`) use the reference set by `--ref` (read before anything else), `ghostty-main` otherwise.
- `--probe` escapes: `\e`, `\r`, `\n`, `\t`, `\xNN` and `\\`. `<resize CxR>` in the input resizes both engines there. Environment: `VTDIFF_COMPAT=name,…` runs haetty-vt with those `haetty_vt::Compat` switches; `VTDIFF_SPLIT=1` feeds one byte per write, as `--bisect` does, and `VTDIFF_SPLIT=snap` also takes a snapshot after each.
- `--refresh` compares libghostty-vt's render state read three ways (`Refresh` in haetty-core's `ghostty.rs`): a snapshot after every read against a render state built fresh for that snapshot; rows copied and time per snapshot. Reads are 4096 bytes, then random 1–64 bytes. `VTDIFF_STALE=1` prints the first stale place per input with `Refresh::Joined`.
- `--colors` compares colour specifications and palette entries parsed by haetty (`haetty_vt::color`, what themes and OSC use) and by libghostty-vt's `RgbColor::parse` / `Palette::parse_palette_entry`: every X11 name in several spellings, the hex, `rgb:` and `rgbi:` forms, junk, and every value of every built-in theme file.
- `--encoders` compares what each engine sends for keys, mouse, paste and focus, byte for byte (DESIGN.md §10.7). Both engines get the same modes first (fed as escape sequences), then the same inputs: keys in the legacy modes and with every kitty flag set, every mouse reporting mode and format, paste and focus.
- `--gen-keys` writes haetty-core's key and mouse types with the same variants and numbering as libghostty-vt's, so the wire format and the conversions in `ghostty.rs` stay plain casts (DESIGN.md §10.4).
- `--gen-width` writes the width libghostty-vt gives every code point as the range tables of `haetty-vt` (DESIGN.md §10.2). Each character is written after an `a` on a cleared line; the cursor then says its width (column 1: zero, 2: one, 3: two). Under mode 2027 libghostty asks Unicode's `emoji_vs_base`, not `Extended_Pictographic` (`graphemeWidthEffect`), so that mode has a table of its own.
- `--diverge` feeds the input up to its first visible difference, then cuts it before each ESC and asks both engines about their state (`state_probe`): the first cut where the answers differ is where the states parted. It then minimises the input up to there. `state_probe` queries cursor, DECRQSS for the pen, margins, cursor style and protection, DECRQM for the modes, the saved cursor and tab stops, then prints (pen, charset, wrap, insert mode). Every query starts with ESC, so a prefix is cut only before an ESC of the input and the parser goes on as it would have.
- `--bisect-dump` is for differences the screen fields do not show (e.g. links in the scrollback): binary search over prefixes, then minimised.

Known differences (`docs/vtdiff/known.md`):

- An entry is a behaviour where haetty-vt follows the specification and libghostty does not. It names CSI finals (with a required first parameter and a DEC private mode that must also be set somewhere in the input), or `DECRST N` patterns, the `Compat` switch that makes haetty-vt behave as libghostty does, and the reference it explains (`refs = ghostty-main`, `ghostty-0.2.2` or `both`). Only entries that name the reference in use apply.
- A differing run is explained by a list when an entry's pattern occurs in the input, its fields cover every field that differed, and with its switches on haetty-vt then matches libghostty throughout.
- Verdict: a known behaviour is `Known`; the same input with an unrelated difference (haetty-vt's self-test break) is `Fail`; an entry missing from the approved list leaves its difference `Fail`. Tests also check that every list in `docs/vtdiff` reads and the approved one has approvals.

Input generators:

- `fuzz` uses the fuzz test's generators (`crates/haetty-core/tests/common/vtgen.rs`); `fuzz2` is the second mix, covering private modes (69 with DECSLRM, DESIGN.md §10.9), non-ASCII text (wide, combining, variation selectors, ZWJ, flags), SGR colon forms and extended colours, OSC colours, DCS/APC strings, kitty keyboard and the other replies, edits across wide characters, long lines, resizes in between.
- `decor` (E5b) covers underline kinds and colours (SGR 4:x, 21, 24, 58, 59, 0) and OSC 8 hyperlinks in the forms libghostty's parser treats differently, and what may keep or drop a link. It is a category of its own so that the others keep their streams. Likewise `kitty_gfx` is drawn from its own generator so the rest of `fuzz2`'s stream stays as it was.
- `joiners` (DESIGN.md §10.8): inputs where a joining character arrives in a later read than its base; the reads are the `Step::Bytes` themselves. The `spacer-head` case is not a joiner: libghostty's printCell turns the row above's spacer head back into a blank without marking that row.
- `minimize` is delta debugging: it drops ever smaller pieces while the engines still differ.

### `crates/haetty-vtdiff/src/refs.rs`

The reference engines of vtdiff and how the differential names them.

- `ghostty-main` (`RefKind::Main`, the default from F1): the newest Ghostty, pinned in `tools/ghostty-ref`. It runs as a helper process (`ghostty-ref`, a C program on the static libghostty-vt of the pin) that speaks the line protocol in `tools/ghostty-ref/README.md`. Because the helper is a separate process, the 0.2.2 crate and the newest libghostty-vt never link into one binary (both are named `ghostty-vt`). The helper's binary is `HAETTY_GHOSTTY_REF`, else `target-ghostty-ref/ghostty-ref` in the haetty folder (`helper_path`).
- `ghostty-0.2.2` (`RefKind::Old`, E0–E5): libghostty-vt 0.2.2 in this process, through haetty-core's `GhosttyEngine`. Kept for the side-by-side report; it is no longer the target.
- Both are `Ref`: the `VtEngine` calls of the differential, and `fresh`, a snapshot read through a new render state (haetty-core's `GhosttyEngine::snapshot_fresh`), which the differential compares at every checkpoint.
- `ProcRef` protocol facts: text fields are hex of UTF-8, or `-` for none; invalid UTF-8 is replaced (as haetty's mapping does for hyperlink targets, `String::from_utf8_lossy` in `cell_link`), except title and working directory, which haetty's mapping takes only when valid UTF-8, else empty. Colour fields are six hex digits (RRGGBB) or `-`. A cell token is `flags:width:fg:bg:ul:ulk:ulc:text:link`. An empty dump is answered `dump` alone (the reply line is trimmed).
- `ProcRef::new` gives the helper the settings of `init` (size, cells, scrollback); colours and the XTVERSION answer are the helper's constants, which equal the ones vtdiff's `init()` sets.
- The differential does not compare events (the helper sends none) or row reads (the helper has no such command).
