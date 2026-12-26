# 2026-12-20: a mechanical check of the protected areas

## The decision

The person, on 2026-12-20: "18: CLAUDE.md 목록으로 보호 영역 경계 검사(GATE 단계+가벼운 검사) 만들기".

Before it, the boundary was text only: CLAUDE.md names the protected areas and the approval phrase, RULES #23 was
`none`, and the light checks of `check-range --tip-only` printed `protected area: not checked, no script does it`.

## What was built

- `tools/protected-paths`: the paths, one per line, derived from CLAUDE.md's list only.
- `tools/check-protected.sh COMMIT` and `--message MSGFILE` (usage and rules in `docs/code/tools.md`).
- `tools/stage/c.sh` runs the message mode before the gate's long steps; `tools/check-range.sh` runs it for every
  commit of a range, in the light and in the full path.
- `tools/test-check-protected.sh` (31 checks) in the gate's self-test loop; `tools/test-check-range-tip.sh` has two
  more checks and the new LIGHT text.

## What is listed, and the evidence

| CLAUDE.md area | Listed path | Why this path |
| --- | --- | --- |
| DESIGN §2 | `docs/design/01-principles-and-outer.md` | `docs/DESIGN.md` is only the index; §2 (2.1 to 2.5) is in design/01 |
| reference frames | `crates/haetty-gui/tests/reference/` | the `.ccrf` files `tools/check-frames.sh` reads |
| hook output rules | `crates/haetty-cc/src/report.rs` | named by CLAUDE.md |
| IPC role checks | none | `fn message` and `fn input` are in `crates/haetty-daemon/src/lib.rs` only, a file of 2376 lines: see below |
| attention `Ask`, input hold | `crates/haetty-cc/src/state.rs` | `Attention::Ask` transitions and `input_held` |
| settings haetty injects | `crates/haetty-cc/src/settings.rs`, `proxy.rs` | `ours`, `merge`, `ours_first`; `with_settings` puts `--settings` first |
| stable install | `tools/install-stable.sh`, `tools/install-stable.ps1` | named by RULES |

Also protected by the script itself: the list and the script (a change to either needs the phrase; a commit that
deletes the list is such a change).

Not listed because the path or the part is not certain: `docs/DESIGN.md` (the index; a section 2 summary is not in it),
`crates/haetty-cc/src/launch.rs` (parses Claude Code's permission flags, injects nothing), `crates/haetty-gui/src/tasks.rs`
(`at_once_allowed`, RULES #172), the Rust code of `awaiting_permission` (the name appears only in CLAUDE.md and a record,
in no source file), `crates/haetty-daemon/src/lib.rs` (the IPC role checks `fn message` near line 818 and `fn input` near line 1175, and the
hook handling near line 2171: listing the whole file would ask the phrase of every daemon change, which widens the
protected area beyond the person's list; a narrower form is the person's to choose, `docs/waiting-for-person.md` 18), RULES rows 152 and 153, `tools/known-gate-failures` (its approval is a different phrase, "(approved)").

## What it does not cover

- It sees paths, not meaning: a change to a protected function in a file not listed is not seen. The IPC role checks
  are the named area this leaves out.
- An approval phrase is not verified against any message of the person; anyone who writes it passes.
- A commit of its own (CLAUDE.md) is not checked: a protected change with other files passes with the phrase.
- A commit whose tree has no list is not judged, so history before this commit is not failed.

## What it would have caught

A dry classification of `haetty-v0.10.0..HEAD` with this list, 120 commits that change `haetty/` (merges left out): 15
touch a listed path; 10 carry a phrase of the checked form; 1 has "protected area, approved" without a reason in
parentheses (`5dfc519`); 4 have neither: `b12f275` and `f7bc34e` (Windows reference frames of approved looks),
`9e87e1f` (`tools/install-stable.ps1`) and `f5eaeb1` (the latency clock in `crates/haetty-daemon/src/lib.rs`, a file
that was in the list of that dry run and is not in the list as committed).
