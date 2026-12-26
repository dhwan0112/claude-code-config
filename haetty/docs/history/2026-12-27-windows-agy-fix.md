# `haetty-agy`: three fixes from the review (Windows, 2026-12-27)

Moves NORTH-STAR points 1 (the sidebar and diffs beside the chat) and 3 (many agent jobs at once). Branch
`windows/2026-12-27-agy-fix`, from `windows/agy-haetty-agy` `d42e6bd`. Protected areas are not touched; protocol 34 stays.

## What was wrong and what changed

1. **A new conversation in the same tab became a subagent.** The tracker took the first `conversationId` as the root for
   good. Events are now told apart by `rootConversationId`.
2. **File contents were on disk.** `edit_bases` kept each file's earlier text in `<run_dir>/agy-session-<session>.json`.
   The file is gone, with everything else it held. The daemon already has the earlier text and the patch in memory from
   `PreToolUse`, and completes `PostToolUse` from them. The event log leaves out file names for `agy`.
3. **`agy`'s own files were read.** `transcript` and `convo` are removed, with their use in `GetTokens`,
   `ListConversations`, `AgentView`, the last message of a turn, the cache hit rate and the folder of a saved tab.

A check of `d42e6bd` by the kramers session `haetty/programs` listed six more points. Each was confirmed in the code:

4. **A message could be typed into an idle `agy`**, with Enter, and into the shell after `agy` had ended there. The daemon
   now refuses a send to a session that runs `agy` and holds a queued one until Claude Code reports from it. The
   palette's message to a worker says so, and the end of a turn notifies "agy is waiting for you".
5. **`fgproc` counted `agy` as Claude Code**, which gave a shell with `agy` and no hooks the note for a Claude Code
   without them. It is back to `claude` only.
6. File names in the event log and first prompts in `conversations.idx`: gone with points 2 and 3.
7. Three questions went to the person, whose answers came through the coordinating session:
   - "agy 연동 A = (가): hooks 파일에 블록을 넣는 명령은 두되 직접 실행할 때만 넣기." `hook --agy-hooks --install` stays as it was.
   - "B = (나): --settings를 덧붙이는 것은 별도 스위치로 두고 기본은 끄기." New setting `agy-status-line`, off by default, for `haetty agy`
     tabs, workers and the `bin/agy` proxy.
   - "agy 연동 C = (다): 도구 목록은 프로젝트의 .agents만 읽고 ~/.gemini는 읽지 않기." The scan leaves out `~/.gemini`, `~/.agents` and
     `.agent`.

A test path in `settings.rs` had the person's Windows user name; it is a neutral path now. The pushed commit `d42e6bd`
still has it and is not rewritten.

The design document moves from number 23 to 31, the person's numbering (23 is the system bar's).

## Evidence for `rootConversationId`

One real `agy -p` run in a scratch workspace whose own `.agents/hooks.json` only logged its input; `~/.gemini/config` was
not changed. The prompt started one `research` subagent that read a one-line file. All 17 inputs had
`rootConversationId`: the conversation's own ID in the 8 of the main conversation, the main conversation's ID in the 9 of
the subagent. The `PostToolUse` of `invoke_subagent` named the child in `result` before the child's `SessionStart`.
`agy`'s built-in hook guide does not list the field.

## Choices made

- **No state file instead of one without contents.** Every hook input is enough by itself, and two hooks at once can no
  longer overwrite each other's state.
- **Input without `rootConversationId` is top-level.** An older `agy` would show a subagent as the main conversation;
  guessing from a pending call is what caused the first fault.
- **A subagent's events carry no `session_id`**, so one still running in the old conversation does not switch the tab
  back.
- **A shell tab is known as `agy` from its saved arguments** (`agy` stands first), because looking for the ID under
  `brain/` is reading `agy`'s folder. An ID that `agy` does not have ends in its own error, `conversation "…" not found`.

- **The switch travels in the tab's environment** (`HAETTY_AGY_STATUS_LINE`), not in a new `CreateSpec` field: the protocol
  stays 34, for which two other branches already want the next number.
- **The proxy reports `agy`'s arguments also with the switch off**, because the refusal of messages, the notice and the
  restore know an `agy` in a shell tab by them.

## Not covered

- The installed hooks block is global: an `agy -p` that Claude Code runs in its own tab reports to that tab too and takes
  its session ID until Claude Code's next report.

- The person knows that token totals and a subagent's record go. `STATUS:` reports of `agy` workers, the cache hit rate
  and `agy` rows in the session browser go with them.
- `haetty agy` restored with an ID that was never saved would end with `agy`'s error. Whether the status line gives an ID
  before the first prompt was not checked.
- A top-level conversation still working in the background after the person started another in the same tab can take the
  tab's session ID until the next status line.
- No window was started, and the haetty hooks were not installed in the real `~/.gemini`.

## Checks

Windows, below-normal priority, 2 jobs, through `tools/heavy.ps1`, on the working tree that became this commit:

- `cargo test -p haetty-agy`: 17 passed. `-p haetty-daemon`: 110 passed. `-p haetty-headless`: 1 passed.
- `cargo test -p haetty-gui --bin haetty`: 767 passed, 3 failed, 12 ignored; `--test messages`, `proxy`, `sessions`,
  `shell`, `orchestrator`, `worker`, `remote_queries` and `permission`: 24 passed.
- The 3 failures are the same on `d42e6bd`, run in a worktree of its own: `gitrepos::tests::real_repositories_…` and
  `gitscreen::tests::a_worktree_is_added_…` (code this branch does not touch), and `reftest::reference_frames`, which
  misses the Windows references of the `git-*` and `panes-*` scenes. No existing frame differs, and none was recorded.
- `cargo clippy --all-targets -D warnings` for the four crates, `cargo fmt --check`, `check-docs.py`,
  `check-comments.sh`, `check-test-portability.py`: clean.
- Not run: Linux, any window script, a real `agy` inside haetty.
