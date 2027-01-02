# 2027-01-02: git answers haetty in English

Branch `haetty/git-locale`, on `main` (`69948aed`, the tag 0.14.0). Not pushed. No protected path and no protocol number
is touched.

## How it was found

The unit tests of `haetty-gui` were run on a Linux machine with `LANG=en_US.UTF-8` and `LANGUAGE=ko` (git 2.43.0, with its
translations). Five failed, on `main` as well: two in `gitops`, two in `gitrepos`, one in `gitstrip`. git had answered in
Korean. The fault is in 0.14.0.

## What was wrong

- `gitrepos::log`, `gitremote::log_of` and the daemon's `gitq::read` know a repository without commits by git's words
  "does not have any commits". In another language the log was an error instead of empty.
- `githubs::failure_line` looks for a line that starts with "error", "fatal:", "failed" or "could not". `gh` and `glab`
  pass on what the git they start says.
- `gitview::reason` passes over lines that start with "warning:", which git translates too.
- Nothing set the locale of a git that haetty starts.

## Choices made

- One helper, `haetty_cc::english::english`, at the three places that start such a program: `gitview::git_env` (every git
  of the window, the commands and the daemon), `app_lessons::git_text` and `githubs::run`.
- `LC_MESSAGES=C`, and `LANGUAGE` taken out. Not `LC_ALL=C`: that changes the encoding too, also for the hooks of a
  commit. Not `C.UTF-8`: macOS has no such locale.
- `LC_ALL` wins over `LC_MESSAGES` (tried: git still answered in Korean), so it is taken out. Its value goes to `LANG` and
  `LC_CTYPE`, and the categories it covered are taken out, so all but the messages stays as it was.
- The words are still compared. An exit code would not do: git ends with 128 for this and for other errors.
- A test in `hosts.rs` reads the sources and fails for a `Command::new("git")` that does not go through the helper.

## What it does not change

- A git in a tab (fetch, pull, push, the person's own) and the gate command of `haetty merge` keep the person's language.
- A hook that a commit of the Git screen runs inherits the change: it sees `LC_MESSAGES=C` and no `LANGUAGE`, so its
  messages are English; its encoding stays (tried with a `pre-commit` hook: `locale charmap` said UTF-8).
- `build.rs` and the test fixture `refstrip.rs` read no words of git.

## Other machines

- The Git screen of another machine is answered by that machine's daemon, which starts git through the same `git_env`.
  It is right once that machine has this version; an older daemon there still answers in its own language.
- The checks over ssh (`hostrun.rs`) go by git's exit code and print words of their own. Nothing to change.

## Checks (Linux, `LANG=en_US.UTF-8`, `LANGUAGE=ko`, no `LC_ALL`)

- Before, on `69948aed`: the five tests, 0 passed, 5 failed.
- After: `haetty-gui` unit tests 1617 passed, 0 failed, 22 ignored; `haetty-cc` unit tests 233 passed, 0 failed;
  `haetty-daemon` unit tests 242 passed, 0 failed, 3 ignored; the test files of `haetty-cc` and `haetty-daemon` and
  gui's `merge`, `remote_git` and `remote_queries`: 0 failed.
- With `LC_ALL=ko_KR.UTF-8` as well: the `gitops`, `gitrepos`, `gitstrip`, `gitremote` and `gitpatch` tests and the new
  source test, 71 passed, 0 failed.
- The source test fails when the helper is taken out of `app_lessons.rs`.
- clippy of the whole workspace with all targets, for Linux and for `x86_64-pc-windows-gnu`: 0 warnings. fmt: clean.
- `reference_frames` was skipped: the machine does not have the fonts of the references.
- Not run: macOS, Windows (built by clippy only), the full gate, the Git screen in a window, a real `gh` or `glab`.
