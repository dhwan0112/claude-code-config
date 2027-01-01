# 2026-12-31: the Git screen with `core.autocrlf=true`

Branch `windows/2026-12-31-git-autocrlf`, on `main` (`f20e9076`). The person approved a push of this branch on
2026-12-31 (waiting item 156), not a merge to `main`. No protected path is touched.

## How it was found

The pre-push hook ran the unit tests outside the isolated test environment, so three `gitops` tests read the PC's system
git config, which has `core.autocrlf=true` (the default of Git for Windows), and failed. An independent read of the
three failures found that one of them, and a rule in `gitpatch`, are faults of the product.

## What was wrong

- `haetty_cc::gitview::git_env` gave the first line of git's stderr as the reason. Run with git 2.53 on Windows, a merge
  over a changed LF file writes first `warning: in the working copy of 'f', LF will be replaced by CRLF the next time Git
  touches it`, then `error: Your local changes to the following files would be overwritten by merge:`. Only the first
  4096 bytes were read, so many warnings would have hidden the reason even from a better choice of line.
- `gitpatch::refusal` refused to stage one hunk of every working file with a `\r`, to keep its line ends from changing in
  the index. With `core.autocrlf=true` git stores LF whatever haetty does.

## Choices made

- The reason is the first line that is no warning. Warnings are not switched off with `core.safecrlf=false`: that would
  also switch off the person's own protection (`core.safecrlf=true`).
- Whether git stores LF is asked of git (`hash-object` with and without its conversion), not worked out from the
  settings: attributes, `core.eol` and filters count too. If the two hashes differ, or git fails, the hunk is refused as
  before.
- It is asked with `hash-object -w`: without `-w` git does not look at `core.safecrlf`, so with `core.safecrlf=true` one
  hunk was taken of a file that `git add` refuses. A second session found it by trying git 2.53. The price is one unused
  object in the repository, which `git add` of the file would have written too.
- The three tests that failed set `core.autocrlf=false` in their own repository, since they compare whole files. The
  warning has a test of its own with `true`. git itself changes line ends when it refuses a merge: it puts the local
  changes away (`git stash create`) and back, and writes them with CRLF under `core.autocrlf=true`. Seen with git alone.

## Checks (Windows)

- The new tests set `core.autocrlf` in their own repository. With the two fixes taken out, the three that need them fail
  (the merge's reason; one hunk with `true`, `input` and `text=auto`); with them `haetty-gui` has 1369 passed, 0 failed
  and `haetty-cc` 224 passed, 0 failed, in the isolated test environment.
- The three tests that first failed are run by the pre-push hook, which reads the PC's own `core.autocrlf=true`.
- Not run: the Git screen in a window, and Linux.

## Left as it is

- A file with LF only, under `core.autocrlf=true` and `core.safecrlf=true`: `git add` refuses it, but haetty asks git only
  about files with a CR, so one hunk of it is staged. By reading, older than this branch; the working file is not
  changed. Found by the second reader, who tried `git add`.
- A file that was never changed can be shown with "Only its line ends differ from HEAD." when it is compared with HEAD
  under `core.autocrlf=true`. Not urgent; not changed here.
- The pre-push hook still runs the tests outside the isolated test environment.

## 2027-01-01: git settings from outside no longer reach the tests

- A trial merge that held this branch failed in three `gitpatch` tests (`one_hunk_of_a_crlf_file_...`,
  `one_hunk_is_refused_where_safecrlf_...`, `mixed_line_ends_...`). Its checks ran as for `git -c core.autocrlf=false
  push`: git hands that value on in `GIT_CONFIG_PARAMETERS`, and it wins over the `core.autocrlf` that the tests set in
  their own repository. Made again on this branch: the same three, at the same lines.
- The product's git is started inside the test process and inherits its environment, so it is not enough to change the
  git that the tests start themselves. `haetty_testkit` takes `GIT_CONFIG_PARAMETERS`, `GIT_CONFIG_COUNT`, `_KEY_n` and
  `_VALUE_n` out of the process at the first `run_dir`. The count goes before its keys and values: a git started by
  another thread in between would stop at a count whose key is missing.
- The limit: only tests do this. The product's git is not changed, since a person may give settings that way.
- A new test of the test kit starts itself with each of the two forms; it fails without the change.
- `gitpatch::` and `gitops::`: 30 passed with the setting given from outside, 30 passed without.
- All tests with the setting given from outside: `haetty-testkit`, `haetty-cc` and `haetty-daemon` 484 passed, 0 failed, 17 groups;
  `haetty-gui` 1488 passed, 0 failed, 34 groups. Not run: Linux and macOS.
- A setting given with `-c` does not reach these tests any more, so a tree whose tests need `core.autocrlf=false` from
  outside has to set it in the test's own repository, as the `gitops` tests here do.
- The commits of this branch with code were pushed without that setting; `f7e7f6e4` was pushed with it, but has only
  documents, so the hook ran no test.
