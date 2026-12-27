# 2026-12-27: the push check only for Rust and Cargo changes (the person's decision), documents changed, hook left as it is

The person, 2026-12-27, about 17:10 KST, to the coordinating session, which passed the words on:

> (나) Rust 소스와 Cargo 파일을 건드리지 않는 push는 2층 검사를 면제하고, 정적 검사와 바뀐 스크립트의 실행으로 대신합니다. RULES 160을 그렇게 고칩니다. main 병합 전 검사는 그대로입니다.

In English: a push that touches no Rust source and no Cargo file is exempt from layer 2; the static checks and a run of
the changed scripts take its place. The checks before a merge into `main` stay.

Why it came up: a branch that changed only Windows PowerShell scripts and documents had all its scripts run and passed,
but could not be pushed, because the PC had no memory left for the workspace build.

## Which files count

| Files | Push check |
|---|---|
| `*.rs` (`build.rs` included), `Cargo.toml`, `Cargo.lock`, `.cargo/` | yes |
| files that the build or a unit test reads: `include_str!`, `include_bytes!`, a path built from `CARGO_MANIFEST_DIR` | yes |
| documents (`docs/`, `*.md`) | no, since 2026-12-24 |
| anything else, such as scripts | no: static checks, and each changed script is run |
| a file of which this is not clear | yes |

The second row is not in the person's words. Such a file can break the build or a test without a changed Rust line, so
it is treated as not exempt. Examples: `assets/`, `tools/install-stable.ps1` and `tools/test-install-stable.ps1`
(`haetty-proto/src/product.rs`), `scripts/e2e/windows/link-sshd.ps1` (`haetty-gui/src/bridges.rs`). To find out, search
`crates/` for the file's name. Two documents are read by tests as well (`docs/RULES.md`, `docs/HANDOFF.md`); they stay
exempt as documents.

A changed script that cannot be run, for example for want of memory, has nothing in the check's place: the push waits.

## Sentences changed

RULES #160 and the layer 2 row of dev-commands "Layered checks".

## Proposed, not done: the hook

`tools/hooks/pre-push.sh` runs the check for every push that changes `haetty/`, documents included. Proposal: look at
the names in the pushed range and need the check only when one is in the first two rows of the table; for the second row
a list beside the hook, kept complete by a check in the gate that compares it with what `crates/` includes. Cases for
`tools/test-hooks.sh`: a script alone, a document alone, `build.rs`, `Cargo.lock`, a listed file, a script together with
a Rust file.
