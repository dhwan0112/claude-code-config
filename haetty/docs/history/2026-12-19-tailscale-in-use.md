# Tailscale "in use by another account" on the Hosts screen: applied (2026-12-19)

Row D10 of [2026-12-18-proposals.md](2026-12-18-proposals.md) (source: [2026-12-06-pw5.md](2026-12-06-pw5.md) D10 and
item 9 of [2026-12-06-pw5-reports.md](2026-12-06-pw5-reports.md)); it was waiting item 13. The code was written and
tested first and held, because the Hosts screen's tailscale line is worded in
`docs/design/01-principles-and-outer.md` §2 (DESIGN §2, a protected area): "`tailscaled not running · start it: sudo
systemctl start tailscaled` when the read fails".

**Answer (2026-12-19), verbatim: "전부 권고대로"**, to a list that named 13 as "a DESIGN §2 change, approved": one dim line
in a place that already shows the state, no new colour, layout or event. Applied by this commit, with the sentence in
design/01 §2 and design/14 §14.11, the CHANGELOG line and `docs/code/haetty-gui.md`. The scope is that one line for that
one case.

## What it does

- When `tailscale status --json` fails and its error text contains "in use by" (tailscaled serves one Windows user at a
  time: "Tailscale already in use by ..."), the line reads `tailscale: in use by another account` instead of "Tailscale
  service not running · start it in an elevated prompt: net start Tailscale", which cannot help. Any other failure reads
  as before. `u` still arms nothing then.
- No reference frame changes: `reftest::reference_frames` passed with the change and no frame file changed (the frames
  show the Running state only).

## Files and functions

- `crates/haetty-gui/src/hosts.rs`: `run_within(c, limit, errors)` (stdout, exit status and, when asked, stderr;
  `output_within` calls it with `false`, so its other callers are unchanged); `status_from` reads the error text and
  sets `Tailnet::in_use` through `tailnet::in_use`. The lint test `a_program_this_crate_starts_gets_no_console_window...`
  accepts `run_within(` next to `output_within(`. Test fakes: `refusing_tailscale(dir, message)` (unix: a script via
  `haetty_testkit::executable_script`; windows: `fake::failing_exe`); `fake_tailscale(dir, None)` uses it.
- `crates/haetty-gui/src/tailnet.rs`: `Tailnet::in_use`, `in_use(error)` (lower-case contains "in use by"),
  `state_line` (the new line when the backend is empty and `in_use`).
- `crates/haetty-gui/src/hostview.rs`, `reftest.rs`: the `Tailnet` literals gain `in_use: false`.
- Test: `hosts::tests::a_service_used_by_another_account_says_so_and_a_stopped_one_still_says_not_running` (a fake that
  exits 1 with "Tailscale already in use by someone, pid 4" gives the new line; a fake with another error still says
  "not running"). Before the change it failed with left "tailscale: tailscaled not running · start it: sudo systemctl
  start tailscaled", right "tailscale: in use by another account".
- Docs, in the same commit: `docs/code/haetty-gui.md` (`tailnet.rs`: `in_use`; `hosts.rs`: `status_from` reads the error
  text), a CHANGELOG line, the proposals row to "Closed since", and the sentence in design/01 §2 ("DESIGN §2 change,
  approved").

## Checks of the commit

`cargo test -p haetty-gui --bin haetty` (the new test and the hosts and tailnet tests), `reftest::reference_frames` and
`tools/check-frames.sh` (no frame file changed), clippy Linux and `--target x86_64-pc-windows-gnu`, `cargo fmt --check`.

## Not built

Item 9 of the PW5 reports also proposed a text after a refused change (`Enter runs: tailscale up (in a new tab) · the last
one was not done: its tab says why`). That is a new DESIGN §2 text that the person did not approve; it is not written and not
built, and stays open until it is asked.

## The code

The diff is this commit's (four files of `crates/haetty-gui/src/`); the record no longer holds a copy. Before this commit
the diff was kept here, for the person's answer.
