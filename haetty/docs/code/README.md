# Code reference

The code carries no comments: no `//`, `///`, `//!` or `/* */` in Rust and C, no `#` in shell scripts and TOML, no `#`
or `<# #>` in PowerShell, no `#` and no docstring in Python. The exceptions are a shebang line, a PowerShell `#Requires` line, and a `// SAFETY:` comment directly above
an `unsafe` block. `tools/check-comments.sh` enforces this in the gate (RULES #33). What those comments used to tell a
caller, a user or a maintainer is kept here instead, one section per source file:
- the purpose of the file;
- usage of scripts, binaries and examples: command lines, options, environment variables, outputs, exit codes;
- contracts: preconditions, limits, refusals, ordering, platform differences, formats;
- the specifications and records it follows.

Why something changed is in the commit body and in `docs/history/`, not here.

A commit that adds a source file, renames one, or changes its usage or contract updates its section in the same commit.

| File | Covers |
|---|---|
| [haetty-cc.md](haetty-cc.md) | `crates/haetty-cc`: hooks, Claude Code state, transcripts, shell integration |
| [haetty-core.md](haetty-core.md) | `crates/haetty-core`: sessions, engines, keys, OSC parsing |
| [haetty-desktop.md](haetty-desktop.md) | `crates/haetty-desktop`: the remote desktop's wire types and picture canvas |
| [haetty-daemon.md](haetty-daemon.md) | `crates/haetty-daemon`: the daemon, its event log, health, processes |
| [haetty-gui.md](haetty-gui.md) | `crates/haetty-gui`: the window, its screens, the command line, the MCP server |
| [haetty-headless.md](haetty-headless.md) | `crates/haetty-headless` |
| [haetty-proto.md](haetty-proto.md) | `crates/haetty-proto`: wire format, transport, paths, bridge |
| [haetty-pty.md](haetty-pty.md) | `crates/haetty-pty`: pseudo-terminals on Unix and ConPTY on Windows |
| [haetty-startlock.md](haetty-startlock.md) | `crates/haetty-startlock`: the one lock around a program's start |
| [haetty-testkit.md](haetty-testkit.md) | `crates/haetty-testkit` |
| [haetty-json.md](haetty-json.md) | `crates/haetty-json`: the JSON reader and writer shared by `haetty-cc` and `haetty-update` |
| [haetty-orch.md](haetty-orch.md) | `crates/haetty-orch`: the orchestration layer's queue, slots, next-start choice, decisions, events and store |
| [haetty-update.md](haetty-update.md) | `crates/haetty-update`: releases, manifests, the in-app update |
| [haetty-vt.md](haetty-vt.md) | `crates/haetty-vt`: haetty's own terminal engine and its generated tables |
| [haetty-vtdiff.md](haetty-vtdiff.md) | `crates/haetty-vtdiff`: the differential tester against libghostty and the table generators |
| [scripts.md](scripts.md) | `scripts/`: the gate, the test guard, build helpers |
| [scripts-e2e.md](scripts-e2e.md) | `scripts/e2e/`: the Linux end-to-end tests |
| [scripts-e2e-windows.md](scripts-e2e-windows.md) | `scripts/e2e/windows/`: the Windows end-to-end tests |
| [tools.md](tools.md) | `tools/`: development, check, release and stage tools |
| [bench.md](bench.md) | `bench/` |
| [build.md](build.md) | `Cargo.toml`, `.cargo/config.toml`, `rustfmt.toml`: profiles, features, linking |
| [assets.md](assets.md) | `assets/icon/tools/` |
| [docs-upstream.md](docs-upstream.md) | `docs/upstream/repro/`: repro programs for upstream reports |

`tools/check-comments.sh` checks every tracked or untracked, not ignored, `.rs`, `.c`, `.h`, `.sh`, `.zsh`, `.ps1`,
`.psm1`, `.py` and `.toml` file. It reads them with `tools/comments.awk`, a lexer that skips strings, raw strings, char literals, heredocs and
here-strings; in Python a string that is a statement of its own (a docstring) counts as a comment. It prints `FILE:LINE: TEXT` for each comment and exits 1 when there is one. Its self-test is
`tools/test-check-comments.sh`, which runs in the gate.
