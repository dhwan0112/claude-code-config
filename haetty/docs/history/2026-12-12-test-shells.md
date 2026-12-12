# The proxy tests started the real Claude Code on pauli (2026-12-12)

The person's report of 2026-12-12 (verbatim):

> pauli(Ubuntu 24.04, 로그인 셸 zsh)에서 게이트가 test 단계에서 1시간 40분 멈췄습니다. crates/haetty-gui/tests/proxy.rs의 두 테스트(injects_the_settings_into_a_conversation_and_passes_the_rest, merges_the_users_settings_and_execs_the_real_claude)가 `script -qec "claude …"`를 쓰는데, script가 $SHELL(zsh)로 명령을 실행하고 테스트가 HOME을 격리하지 않아 실제 ~/.zshenv가 ~/.local/bin을 PATH 맨 앞에 넣었습니다. 그 결과 가짜 claude 대신 설치된 실제 Claude Code 2.1.346이 두 개 떠서 입력을 기다렸습니다. "테스트는 설치된 실제 claude를 띄우지 않는다" 규칙이 사용자 셸 설정에 따라 깨지는 결함입니다. pauli 세션은 SHELL=/bin/sh로 바꾼 로컬 커밋 896ca89만 만들고 push하지 않았으니, 여기서 직접 고쳐 주세요.
> (the requirements: SHELL fixed and HOME, PATH isolated in proxy.rs and every test that reaches claude through script or a shell; a check that enforces it, the rule table updated; its own commit, the reason in the commit body and here, no code comments; no test that connects to a real machine; gate and check-range before the push. The seven run-all failures on pauli seen only on the native engine: whether they have the same cause.)

## The cause

- `Setup::claude` (Unix, `tty`) ran `script -qec "claude ARGS" /dev/null` with the test's `PATH` (the proxy folder, the
  fake's folder, `/usr/bin:/bin`) but the test process's own `HOME` and `SHELL`.
- `script` runs its command with `$SHELL -c`. On pauli that is zsh, and zsh reads `$ZDOTDIR/.zshenv` (or
  `$HOME/.zshenv`) for every shell, including `-c`. The person's `.zshenv` put `~/.local/bin` first, so `claude` was
  the installed Claude Code, not the proxy.
- `output()` had no time limit, and the real Claude Code waited for input.
- On kramers (`SHELL` is zsh too) it did not show, because kramers' `.zshenv` does not change `PATH`. The same test
  depended on the person's start files on every machine.

## What changed

- `haetty_testkit::isolated(&mut Command, dir)`. It sets:
  - `HOME`, `ZDOTDIR` and `XDG_CONFIG_HOME` to `dir/home` (Windows: `USERPROFILE` as well);
  - `CLAUDE_CONFIG_DIR` to `dir/claude-config`;
  - `SHELL=/bin/sh` (Unix);
  - and it removes `ENV` and `BASH_ENV`.
- `haetty_testkit::output_within(child, limit, what)` waits at most `limit`. When the limit passes, it kills the
  program and fails the test, naming the likely cause.
- `tests/proxy.rs` uses both for the `script` run (60 s). The direct start of the proxy in
  `merges_the_users_settings_and_execs_the_real_claude` gets `isolated` too.
- `tests/completions.rs` runs bash through `isolated` (`BASH_ENV` and the real `HOME` otherwise reach it).
- **The check (RULES #151):** `tools/check-test-portability.py` has a third rule, `shell-home`. In a `tests/` file or
  in `#[cfg(test)]` code, `Command::new` of `script`, bash, zsh or fish in a function without `isolated(` fails the
  gate and check-range (step `portability`).
  - It found exactly the three starts above at `16fcf47`.
  - The self-test (`tools/test-check-test-portability.sh`) has four new cases. Two are found: `script` as in the old
    `proxy.rs`, and bash in a `#[cfg(test)]` module. Two pass: `script` with `isolated`, and the program's own shell
    code outside tests.
  - `sh` is not in the rule: `sh -c` reads no start file (dash, and bash as `sh`).
  - Daemon sessions that run a shell with integration (`tests/shell.rs`) already give it a `HOME` of the run.
- pauli's local commit `896ca89` (`SHELL=/bin/sh` only) is not needed after this, and nothing of it was taken. It was
  never pushed. `HOME` and `ZDOTDIR` matter too: zsh is not the only shell that reads them, and `script` is not the
  only way in.

## The seven run-all failures on pauli seen only on the native engine

Not the same cause, by reading; pauli's logs were not seen here.
- No e2e script runs `script(1)`.
- `scripts/e2e/lib.sh` gives every script a `HOME` of its run, and the guard drops every `PATH` folder that holds a
  claude (RULES #150, `haetty_guard_claude`).
- A cause in the start files would also show on the libghostty engine. `E2E_ENGINE=native` changes only the engine
  (`scripts/e2e/engine.sh`).
- Their run folders on pauli (kept by the guard on a failure) are what would tell.

## Verified

- pauli's case on kramers. A `HOME` of the run (`/tmp/htps/evil`) holds a `.zshenv` that puts a folder first on
  `PATH`, and that folder holds a `claude` that writes its pid and sleeps. The tests ran with `SHELL=zsh`:
  - the old `proxy.rs` (`timeout 60 cargo test -p haetty-gui --test proxy`) started that claude twice (two pids
    written, as pauli's two Claude Code) and hung (exit 124). Both were stopped by their pids;
  - the new `proxy.rs`, the same way: 3 passed in 0.21 s, and no claude started.
- `python3 -I tools/check-test-portability.py`: 0 found after the change. On the old `proxy.rs` and `completions.rs`
  it finds 3.
- `tools/test-check-test-portability.sh`: 10 passed, 0 failed.
- The `cargo test` runs and the gate are in the commit's own gate run. check-range runs before the push.
- Not verified: a run on pauli itself. No test connects to a real machine.
