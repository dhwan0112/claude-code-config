# 19. A git screen: many repositories and their hubs (design only)

**G1 built** (2026-12-24, stage G1, [record](../history/2026-12-24-g1.md)): the person approved G1 as a DESIGN §2
change (G1's scope only) and §19.9's recommendations; fetch is left out of G1 (it needs the network: waiting item 31).
G2 to G5 are not started.

**Fetch built** (2026-12-24, stage GF, [record](../history/2026-12-24-gf.md)): the person's answer to waiting item 31
(a) and (b), "둘 다 권고대로": `f` runs `git fetch --all --prune` in a visible tab (§19.4), never in the background;
G2 starts with §19.8's G2 scope.

**G2 built** (2026-12-24, stage G2, [record](../history/2026-12-24-g2.md)): the commit graph, staging and
unstaging of files and hunks, commit and amend; branches (create, switch, rename, delete) and worktrees (list, add, remove, open a tab). G3 to G5
are not started; G3's open questions are waiting item 32.

**G3 built** (2026-12-24, stage G3, [record](../history/2026-12-24-g3.md)): the person's answer to waiting item 32
(a)–(e), as recommended: pull (`--ff-only`) and push (the current branch, nothing forced, `y` before setting an
upstream) in a tab; merge and rebase run by the screen, a conflict leaving the operation open; the conflict view with
ours and theirs side by side, a choice per conflict, `A` to abort, free editing in a tab's editor.

**G4 built** (2026-12-25, stage G4, [record](../history/2026-12-25-g4.md)): the person's approval of waiting item 33
(a) and (b) (of the earlier, closed design-20 item 33 in
[the design-20 decisions](../history/2026-12-24-design20-decisions.md): a different question): option (a) of §19.3, the
installed `gh` and `glab` and never an API from haetty; open items only, the newest 30, drafts marked; issues in the
same column on `i`; hosts other than github.com and gitlab.com named in the file-only settings `git-github-hosts` and
`git-gitlab-hosts` (gh's and glab's own host files are never read); checkout on a thread after `y`, never forced, into a
branch `hub-pr-N` or `hub-mr-N`; the list read on `H`, `i`, `s` and `r` only; no detail pane, so no `view`; create only
pull and merge requests, in a tab. The Git screen's keys line names `H: hubs`.

**G5 built** (2026-12-25, stage G5, [record](../history/2026-12-25-g5.md)): the person approved G5 as a DESIGN §2 change
with its protocol change and the frames `git-remote` and `git-remote-down`, and waiting item 34 (b) and (c) as
recommended. The query is `Query::GetGit { dir, op }` (protocol 34; G5 goes to `main` before TV2, so 33 stays
reserved for TV2's unreleased branch and is never released, and the rebased TV2 joins 34), answered by the remote machine's
daemon for the repositories listed there, to a `Control` link only; the window shows them under a header row of each
host it is already connected to (the screen never starts a connection). Choices (item 34 (b), (c)): the protocol takes
the next free number and one minor (0.13.0) carries it with TV2 (TV2 then joined 34, record `history/2026-12-24-tv2.md`); remote Git is read only (a write would run the other
machine's hooks from a network message); fetch and pull run in a new tab on that machine, push is not offered; with the
link down the rows stay, dimmed with `as of`; `GetGit` is refused to any role but `Control`. Details:
[code/haetty-daemon.md](../code/haetty-daemon.md) (`gitq.rs`), [code/haetty-gui.md](../code/haetty-gui.md)
(`gitremote.rs`). Not part of G5: the writes on a remote, a file's staged or unstaged diff there (a note says to use the
working-tree diff), hubs (G4).

**Before that, not decided** (2026-12-23). The person's words of 2026-12-23, relayed from another session: "sublime merge같은 깃 관리
시스템도 탑재되면 좋겠어", "한번에 여러 깃 관리 가능하게", "내말은 깃허브, 깃랩", "여러 저장소, 여러 헙" (a git manager like
Sublime Merge inside haetty; several repositories at once; GitHub and GitLab; many repositories, many hubs).

This is a document only: no code, protocol, setting or test changed. A new screen is a DESIGN §2 change, so nothing
here is built before the person approves a stage's scope (§19.8). Sublime Merge is a reference for which features a
git client has, nothing more: no screen, layout, icon, colour or text of it is copied. Written on the Windows PC,
branch `windows/2026-12-23-gitdesign` from `main` `80b3e02`; facts about the code were read there (paths and lines
below), sizes measured there.

## 19.1 What exists and what a git screen reuses

haetty has no Rust git library: every git call spawns the installed `git`. No code calls `gh`, `glab` or a GitHub or
GitLab API; the only GitHub access is the updater's unauthenticated releases URL (`haetty-update/src/flow.rs`).

| Piece | Where | What it does | Reused for |
|---|---|---|---|
| The git runner | `haetty-cc/src/gitview.rs` `git`, `run_git` | `git -C TOP -c core.quotepath=off --no-pager`, `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`, no console window on Windows, a deadline and an output cap that kill git | every call of the screen |
| Repository top and branch | `gitview.rs` `find_top`, `repo_branch` | the top through `.git` files (worktrees too); `repo:branch` read from `HEAD` without a process | the repository list |
| File diffs | `gitview.rs` `head`, `tree`, `base`, `read_files`; `Limits`, `looks_secret` | before and after texts of changed files, with file, size and time limits; secret-looking files skipped | the diff of the working tree and of a commit |
| The diff view | `haetty-gui/src/diffview.rs` (`DiffView`, `diff_rows` over `similar`), `syntax.rs` | split and stacked layouts, line numbers, syntax colours of ten languages | the diff pane, unchanged |
| The git summary | `gitview.rs` `summary`, `GitScope::Summary`; sidebar Files | changed files with `+`/`-` counts and the untracked count, every 10 s per shell or remote tab | a repository row's status |
| The daemon query | `haetty-proto/src/query.rs` `Query::GetGitDiff`, `GitScope`; `haetty-daemon/src/queries.rs` `git` | git work on a query worker, paths kept inside the session's repository | a remote repository (§19.6) |
| `haetty merge TASK` | `haetty-gui/src/mergecli.rs` | an allow-list of git subcommands, rebase then the gate then `merge --ff-only`, `rebase --abort` on a conflict, a `Runner` trait for tests | merge and rebase from the screen; the allow-list idea |
| Task worktrees | `haetty-gui/src/tasks.rs` `create_by`, `remove` | `worktree add -b`, `worktree remove`, `branch -d`, a lock file | the worktrees of a repository as rows; "new worktree" |
| Remote tasks | `haetty-gui/src/hostrun.rs` | the remote's own `haetty task new` over the person's ssh; a fetch is printed for the person, not run (decision 12) | the rule for network operations on another machine |

Missing: a commit log or graph, the index (staging, `apply --cached`, `commit`), branches, fetch, pull, push, a
conflict view, any hub (GitHub, GitLab), and a query that is about a repository rather than a session.

## 19.2 The features asked for, and how each would be made

| Feature | Made with | Notes |
|---|---|---|
| Many repositories with their state on one screen | `find_top`, `repo_branch`, `status --porcelain=v2 --branch -z` per repository | sources in §19.5 |
| Commit log and graph | `log --format=… --parents -z` paged (200 at a time), the graph's lanes computed in haetty from the parents | no `--graph` text parsing |
| Diff of a commit, of the index, of the working tree | `diff-tree`, `diff --cached`, the existing `head`/`tree` collection; drawn by `DiffView` | the limits and `looks_secret` stay |
| Staging and unstaging files and hunks | `add`/`restore --staged` per file; a hunk as a patch built from `diff_rows`, applied with `apply --cached` (`-R` to unstage) | lines too, later |
| Commit | `commit -F -` with the message on stdin; amend as an option | the author is git's own config |
| Branches | `for-each-ref`, `switch`, `branch -c/-m/-d`, `worktree` | a dirty tree refuses a switch, as git does |
| Fetch, pull, push | `fetch --prune`, `pull --ff-only`, `push`; §19.4 says where they run | never `--force` without the person's key on a named choice |
| Conflict resolution | `status` for the unmerged paths, `show :1:F :2:F :3:F` for the three texts, ours/theirs per hunk, `add` to mark resolved, `merge --abort` / `rebase --abort` | a three-way `DiffView` |
| GitHub pull requests and issues | `gh pr list/view/checkout/create`, `gh issue list/view` with `--json` | the person's own `gh` login |
| GitLab merge requests and issues | `glab mr list/view/checkout/create`, `glab issue list/view` (`--output json`) | the person's own `glab` login; `glab` is not installed on this PC |
| Repositories on other machines | the remote daemon runs the same calls on its machine | §19.6 |

## 19.3 How git and the hubs are reached: the options

| Option | Credentials | Size added to haetty | Remote machines | Verdict |
|---|---|---|---|---|
| (a) The installed `git`, `gh`, `glab` | never seen: git's credential helper and `gh`/`glab`'s own login do it | none in dependencies; the screen's code only | the remote daemon spawns them there | **recommended** |
| (b) `gix` (gitoxide) in process | its network layer calls git's credential helpers from haetty's process; no push | measured: **+4 113 920 bytes** stripped (§19.7) for status, revision walk and blob diff, without network; haetty 0.12.0 is 8 625 664 bytes, so about +48 % | the same | no: size, and push still needs `git` |
| (c) `git2` (libgit2, C) | credentials through callbacks inside haetty | not measured: a C library built for both targets breaks "Rust only" and the credential rule before size matters | the same | no |
| (d) GitHub and GitLab REST APIs from haetty (`ureq`) | a token haetty would have to read or keep | small (`ureq` is already in `haetty-update`) | — | no: it handles credentials |

With (a), haetty parses the tools' machine output (`--porcelain=v2 -z`, `--format` with NUL separators, `--json`) and
shows a failure's first line of stderr as it is. A tool that is missing is a line on the screen ("`glab` is not
installed: GitLab merge requests are not shown"), not an error.

## 19.4 Keeping credentials out

- haetty never runs `gh auth token`, `gh auth status --show-token`, `glab auth status -t` or `git credential fill`,
  never sets `GH_TOKEN`, `GITLAB_TOKEN` or a credential helper, and never reads `~/.git-credentials`, `hosts.yml` or a
  keychain. A check of these strings in the code is part of the first stage (RULES entry, like `looks_secret`).
- Local work (status, log, diff, staging, commit, branches, conflicts) needs no credentials.
- Background network work (an optional `fetch` every few minutes, the hub lists) runs with `GIT_TERMINAL_PROMPT=0`
  and `GCM_INTERACTIVE=never`, so the credential manager of Git for Windows never opens a window on its own. A fetch
  that would need a login shows "needs a login: fetch in a tab".
- **pull and push run in a tab**: the screen opens a new tab in the repository that runs `git push` (or `pull --ff-only`,
  `gh pr create`), so any login, passphrase or 2FA prompt appears in a terminal the person sees and answers there,
  never through haetty. The tab stays after the command ends, like any tab.
- `gh` and `glab` use the person's own login for each host (github.com, GitHub Enterprise, gitlab.com, a self-hosted
  GitLab); haetty passes `--hostname` / the repository's remote and nothing else.

## 19.5 Many repositories, many hubs

- **Which repositories:** the folders of open tabs that are in a repository, the repositories of `mcp-task-repos`, the
  task worktrees, and a new file-only setting `git-repos` (a list of folders). One row per repository top; worktrees
  under their repository.
- **Which hub:** from each remote URL: `github.com` and hosts that `gh` knows go to `gh`; `gitlab.com` and hosts that
  `glab` knows go to `glab`; anything else shows git only. A repository with remotes on both hubs shows both.
- **Cost:** status of every listed repository runs on opening the screen and when a repository's files change, not on
  a timer for repositories that are not shown; at most four git processes at a time, each with the runner's deadline.

## 19.6 Remote machines and the protocol

Today's git query belongs to a session (`GetGitDiff { session, scope }`). A repository on another machine needs a
query by folder (`GetGit { dir, op }`), answered by that machine's daemon: a protocol change, so a new minor version
(SELF-HOSTING "Releases"), and the daemon's path rule must keep it to repositories the person listed there. Local
repositories need no protocol change: the window can run `git` itself, as the lessons view does today
(`app_lessons.rs` `git_text`). So the first stage is local only, and remote repositories are a stage of their own.

## 19.7 Measurements (Windows PC, 2026-12-23)

- `gix` 0.72.1 with `default-features = false` and `status`, `revision`, `blob-diff`, `max-performance-safe`; a probe
  that discovers a repository, walks `HEAD`, counts status entries and diffs two trees; release, `strip = true`,
  thin LTO, `x86_64-pc-windows-gnu`: 4 396 032 bytes against 282 112 for the same program without `gix`, so
  **+4 113 920 bytes** (2 min 4 s build at 2 jobs). Fetch and push are not in this number.
- The tools option (a) calls, not part of haetty: `gh.exe` 2.92.0 is 40 563 000 bytes; Git for Windows 2.53 takes
  358 MB installed; `glab` is not installed here.
- haetty 0.12.0 `haetty.exe`: 8 625 664 bytes.

## 19.8 Stages and the first stage's scope

| Stage | Scope | Protocol | Size |
|---|---|---|---|
| **G1** (first) | The screen: the repository list with branch, ahead/behind, changed and untracked counts; a repository's log (no graph yet) with its refs; the diff of a commit and of the working tree in `DiffView`; refresh; fetch in the background or in a tab; open a tab in a repository. Read-only apart from fetch. | none | code only |
| G2 | Staging files and hunks, unstaging, commit and amend, the commit graph, branches (create, switch, rename, delete), worktrees | none | code only |
| G3 | Pull and push in a tab, merge and rebase with `haetty merge`'s pattern, the conflict view (three texts, ours/theirs per hunk, resolved, abort) | none | code only |
| G4 | Hubs: pull requests, merge requests and issues of the listed repositories through `gh` and `glab` (`--json`), checkout, open in the browser, create in a tab | none | code only |
| G5 | Repositories on other machines through their daemon | new query (protocol 34), next minor | code only (built 2026-12-25) |

**G1 in short:** an overlay over the window like the Hosts and Fleet overlays (greys only, their frame and keys; opened
from the palette and a key, Esc back to the tab), two columns: repositories on the left, the selected repository's log and the diff on the right. No accent
colour while idle, no layout change on events, no pop-up (DESIGN §2). Its reference frames come with it, in the
approved commit.

## 19.9 For the person to decide

1. **Approve G1 as a DESIGN §2 change** (a new overlay like Hosts and Fleet, §19.8). Recommended: yes; G2 to G5 each come back
   with their own scope.
2. **The backend:** the installed `git`, `gh`, `glab` (recommended: no new dependency, no credentials) or `gix`
   (+4.1 MB, and push still needs `git`).
3. **Pull, push and hub writes in a visible tab** (recommended: every login prompt stays the tools' own) or inside the
   screen with prompts turned off (a push that needs a login then fails with a message).
4. **Which repositories are listed:** open tabs, task repositories and worktrees, and a `git-repos` setting
   (recommended), or only the setting.
5. **Remote repositories:** a later stage with a protocol change (recommended), or in G1 (then G1 waits for a minor
   version and its protocol).
6. **GitLab checks:** `glab` is not installed on the Windows PC; G4's GitLab part is checked where it is installed, or
   the person installs it here.
