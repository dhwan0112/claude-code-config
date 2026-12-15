## docs/upstream

### `docs/upstream/repro/03-repro.c`

Draft 03 (`docs/upstream/03-render-state-unmarked-rows.md`) on the pinned Ghostty (`e035beb`): one render state kept
across updates (the incremental path) against a fresh render state read from the same terminal. Prints, per case, the
row as the kept state has it and as a fresh state has it. Exits with 1 when a kept render state is stale.

Build, after `tools/ghostty-ref/build.sh` (`PREFIX` is its install folder, the one with `lib/` and `include/`):

```text
zig cc -std=c11 -O2 -DGHOSTTY_STATIC -I $PREFIX/include 03-repro.c $PREFIX/lib/libghostty-vt.a -o repro03
```

- The kept state is read before anything else touches the terminal.
- A consumer renders the kept state and then marks it consumed (`ghostty_render_state_clean`), as a frame renderer does,
  so each update's row dirty flags are its own.
- `join_case`: a base in one read, the mark in a later read (with an update in between, as an application that updates
  once per frame does). The cases feed U+2764, then the first two bytes of U+FE0F.
- `spacer_case` (case 2 of the draft): row 1 (0-based) holds a `spacer_head` at column 79 after an emoji wraps (U+1F600
  does not fit in column 80); the next write overwrites the emoji's first cell and the spacer goes back to narrow in the
  terminal.

### `docs/upstream/repro/show.c`

```text
show COLS ROWS BYTES
```

Writes `BYTES` to a terminal of `COLS` x `ROWS` and prints every non-blank row (0-based index), as a fresh render state
has it, with each character's column (1-based). Used for drafts 01 and 02. Blank rows print nothing.

Build, with `PREFIX` as above:

```text
zig cc -std=c11 -O2 -DGHOSTTY_STATIC -I $PREFIX/include show.c $PREFIX/lib/libghostty-vt.a -o show
```
