# 2026-12-27: the push check only for Rust and Cargo changes (the person's decision), documents and hook changed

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
`crates/` for the file's name. Some documents are read by unit tests as well: `docs/RULES.md`,
`docs/HANDOFF.md`, `README.md` (`haetty-gui/src/config.rs`) and two lists in `docs/vtdiff/` (`haetty-vtdiff`). They stay
exempt, because the person named documents as exempt.

A changed script that cannot be run, for example for want of memory, has nothing in the check's place: the push waits.

## Sentences changed

RULES #160, the layer 2 row of dev-commands "Layered checks", and `pre-push.sh` in `docs/code/tools.md`.

## The hook

The person approved the change of the hook on 2026-12-27 (item 38), again to the coordinating session, on the condition
that `tools/test-hooks.sh` and shellcheck pass on kramers and that the change is read independently before the commit.

`tools/hooks/pre-push.sh` now looks at the names in the pushed range. Only `docs/`, `*.md`, `scripts/` and `tools/` are
exempt, and it says so in one line; `crates/`, Rust and Cargo files, the scripts in `tools/hooks/build-reads` and every
other path need the build. When git fails or no name can be read, the build runs.

Stricter than the person's words, by our own judgement: the list comes from the pushed commit; a script needs the build
when that commit has no list or an empty one; and a change of the list itself needs the build. Otherwise one push could
take a script off the list and change it.

Limits:

- Nothing enforces that the changed scripts of an exempt push were run. The hook only says so; whoever hands a branch to
  the merge gives the record of the runs with it.
- The self-test compares the list with what `crates/` names on one line with `include_str!`, `include_bytes!` or
  `CARGO_MANIFEST_DIR`. It does not see a path put together over several lines or by several `join` calls, a relative path
  without `CARGO_MANIFEST_DIR`, a folder read as a whole, a name with a space or outside ASCII, or a `path` in a
  `Cargo.toml`. A search of `crates/` by hand on 2026-12-27 found the same three files.
- A branch from before the list gets the build for a script, not for a document.
