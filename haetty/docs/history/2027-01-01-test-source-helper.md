# One way for tests to read product code (2027-01-01)

Branch `local/2027-01-01-test-source-helper`, on `38730cfd` (the start lock). Tests and the test kit only.

## Why

Several tests read source files and look only at product code. Most of them cut the file at its first `#[cfg(test)]`.
Two faults come from that:

- A checkout with CRLF line ends does not match a pattern with `\n` in it, so the whole file counts as product code (or
  none of it does).
- Code after the first test module is not read at all, and nothing says so. In the scan for programs that are started
  this left out 93 lines of `cli.rs`, 8 of `app_remote.rs`, 3 of `inline_diff.rs` and 2 of `outer_layout.rs`. Read by
  hand, none of them starts a program.

## What changed

`haetty_testkit::source` with `product` and `product_of` (`docs/code/haetty-testkit.md`) and its own tests. No other test
uses it yet: moving them is the next commit.

## Choices made

- Test modules are replaced by empty lines and not cut out, so the line numbers a test reports stay true.
- It looks at whole lines at column 0 and does not parse Rust: `rustfmt` keeps the closing brace of a module there. A
  module without one is a panic, not a file read to its end.
- Single items under `#[cfg(test)]` stay. Leaving them out needs a parser, and a test that trips over one says so.

## Verified on Windows

- `cargo test -p haetty-testkit --tests`: 12 passed, 0 failed, six of them the helper's own.

Not run: Linux and macOS.
