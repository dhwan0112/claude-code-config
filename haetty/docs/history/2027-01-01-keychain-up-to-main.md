# 2027-01-01: the secret store's branch brought up to `main`

`windows/2026-12-27-keychain-kc2` (`6e51f44a`) took `main` `0af678ca` (the fifteenth batch) in the merge commit
`ff3c8a39`. Nothing goes to `main` by this, and the protocol number stays 41: both are asked of the person apart.

## The request

Asked in the coordinating session's window, with four other items: "결재 207: 키체인을 main에 맞춰 다시 검사하는 병합
준비를 시작할까요? 권고는 예입니다." The person: "전부 권고대로".

## What the merge commit holds

Five conflicts, each settled by keeping both sides:

| File | Kept |
|---|---|
| `crates/haetty-gui/src/app.rs` | `mod app_sudo` and `mod app_tabat`; the list of the next wake-up times has main's `paste` and `ended` and the branch's `sudo` |
| `crates/haetty-proto/src/client.rs` | the three `Sudo*` arms, then main's arm for `Created` and `CreateFailed` |
| `docs/CHANGELOG.md` | the branch's section first, then main's |
| `docs/person-checks.md` | main's checks 41 to 47, then the branch's 49 |
| `docs/pitfalls.md` | both sides' lines, in two places |

Two places that git merged without a conflict were wrong. The independent read of the two tips found them, and both are
changed inside the merge commit; its message, written before, does not name them:

- `crates/haetty-proto/src/client.rs`, `Client::sudo`: it still took its request number from the value the lock held.
  On `main` that lock holds nothing and the number comes from `next_number()`, so the merged code did not compile. It
  now takes the lock and calls `next_number()`, as `ask` and `end_process` do.
- `crates/haetty-gui/src/hosts.rs`, the test `a_program_haetty_starts_gets_no_console_window_or_has_a_reason_here`,
  new on `main`: it reads every source file for a program started without one of the helpers it knows. The branch
  hides its programs with its own `keychain::scan::hidden` (`CREATE_NO_WINDOW`), a name the test does not know. Five
  lines were added to its `not_hidden` list with their reasons: `keychain/scan.rs` `scan`, `sudo/run.rs` `system_ssh`,
  and three functions of `sudo/run.rs` that exist for tests only. The behaviour was right and is unchanged.

## Protected paths

`tools/check-protected.sh` passes a merge commit as "judged through its own commits", so this was counted by hand: in
the merged tree every path of `tools/protected-paths`, and `crates/haetty-proto/src/wire.rs`,
`tools/check-protected.sh` and `crates/haetty-daemon/src/tailnet/listener.rs`, equals one of the two parents byte for
byte. `main` changed none of them after `1732a6e9`, the commit the two sides share. The files under `keychain/` and
`sudo/` are the branch's.

## The independent read

Another session read both tips and then the merge commit, by reading only (no build, no test, no window, no real
security key). Its question: do the 226 commits that `main` gained open a way to answer the sudo line without the
person, to show a stored value or a request's content, or to draw over the line?

- Nothing found. What a connected control client can see of a request is what design/22 already says (R9): the
  request's content, never the value and never the touch.
- The rule of the console-window test, replayed on the merged code: 25 functions and 25 list entries, the same ones.
- The merge commit: all five files keep both sides, and the only other changes are the two above.

## Verified, and how

On the Windows PC, a debug build of `ff3c8a39` in a build folder of its own, on a desktop that is not shown, with the
test root outside the home folder. Fake sudo and a fake authenticator only.

- The commit hook: comments 0 in 693 files, shellcheck of the 8 scripts the merge brings, `cargo fmt --check`, clippy of
  all targets with warnings as errors.
- `cargo test --workspace --lib --bins`: 2486 passed, 0 failed, 23 ignored.
- `haetty-daemon`, the test files `sudo`, `sudo_roles`, `daemon`, `ipcfuzz`, `relay` and `queries`: 45 passed, 0 failed.
- `haetty-gui`, the test files `permission`, `observe`, `tailnet` and `messages`: 60 passed, 0 failed, 1 ignored (a
  measurement).
- No window of the run was seen on the desktop in use.

## Not done

- Linux: not compiled, not run.
- The other test files of `haetty-daemon` and `haetty-gui`, every window script, and the frames of the store's screens.
- A real security key, a real sudo, the person's checks of the store (person-checks 49 and the ones before it).
- `windows/2026-12-31-agy-tab-restart` also takes protocol 41. Whichever of the two reaches `main` second needs 42.
- A branch not on `main` (`haetty/macos-gui-2`) adds a row for the settings button below a tab. By reading, the sudo
  line is drawn last on the bottom row of the whole window and so covers that row; nothing was run with both.
