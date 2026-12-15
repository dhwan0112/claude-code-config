## bench

### `bench/engine-compare/src/bin/alacritty.rs`

- The fifth argument is the lines of scrollback history (`scrolling_history`), default 10 000.

### `bench/engine-compare/src/bin/ghostty.rs`

- The fifth argument is `max_scrollback`, a limit in bytes, default 11 000 000. That keeps about 10 200 rows of 120 columns, comparable to the alacritty binary's 10 000 lines.

### `bench/engine-compare/make_stress.py`

Writes the 16.9 MB synthetic stream used in `docs/DESIGN.md` §4 to `stress.bin`.
