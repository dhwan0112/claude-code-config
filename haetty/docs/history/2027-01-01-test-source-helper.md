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

## Second commit: the tests use it

Moved: the tests in `app.rs`, `asks.rs`, `forward.rs`, `hosts.rs`, `main.rs`, `mcp.rs`, `mcptask.rs`, `mergecli.rs`,
`relay.rs`, `tailnet.rs`, `transferrun.rs` and `updater.rs` of `haetty-gui`, and in `observer.rs` and `taskclient.rs` of
`haetty-proto`.

- `product` also panics at a closing brace with a comment after it. Before, the code from there to the next bare `}` was
  left out without a word (found by the independent read).
- `hosts.rs`: a function whose end is not found is a panic now. Before, the rest of the file was read.
- Not moved: the scan in `hosts.rs` for programs that are started. `windows/2027-01-01-update-no-console` changes it at
  the same place and has a function of its own that does the same (`without_test_modules`). One of the two goes when both
  are on `main`.
- Not moved: `app_desktop.rs` and `handover.rs` (they look for one place, not for product code), and `tests/messages.rs`.

Shown on Windows, unit tests of `haetty-gui` and `haetty-proto`, each state built and run once:

| State of the source files | Before | Now |
| --- | --- | --- |
| as they are (LF) | not run again | all passed |
| every file with CRLF line ends | 2 failed (`app.rs`: `an_osc_7501_record_is_a_mark_only`, `the_focus_rule_only_reads_attention`) | all passed |
| in 11 files a line with a forbidden word after the tests, which 13 tests should find | 1 of the 13 failed (`asks.rs`) | all 13 failed |

- `cargo test -p haetty-gui -p haetty-proto -p haetty-testkit --tests`: 1629 passed, 0 failed.
- clippy of `haetty-gui`, `haetty-proto` and `haetty-testkit` for `x86_64-unknown-linux-gnu`: passed.

Not run: Linux and macOS.

## Made again before the push

The two commits were first `9cfc4242` and `53b294b5`, on `bedb93d2`. The push hook refused the second:

- `haetty-daemon` `handover.rs:1203` guards that no other file names the module of the hand-over, and an example text in
  the helper's tests did. `9cfc4242` holds the same text (not run there). It had been written down as passed without a run of the tests of
  `haetty-daemon`, and the independent read, which runs nothing, could not see it. The example names another module now.
- `handover::tests::each_early_exit_before_the_take_...` timed out ("30s waiting for human-end on the screen"). The cause
  is not known.

Neither was on the remote, so both were made again, on `38730cfd`, so that no commit fails by itself. After that:
`cargo test --workspace --lib --bins`: 2265 passed, 0 failed. `cargo test -p haetty-daemon --tests`: 249 passed, 0 failed, both of these among them.
