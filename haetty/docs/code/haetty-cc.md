## haetty-cc

Claude Code integration (`docs/DESIGN.md` §3.13): the `--settings` injected into Claude Code tabs, the `hook` and `statusline` reporters, the per-session state the daemon keeps from them, edit snapshots and diffs, resume. No GUI code; used by the daemon and the GUI.

`json` is the crate `haetty-json` re-exported (`pub use haetty_json as json;`, stage AR1): [haetty-json.md](haetty-json.md).

### `crates/haetty-cc/src/agents.rs`

The agent table of a Claude Code session (stage PH, H2): every subagent, its parent, model, current tool and state, from hooks haetty already gets (measured in H0: `docs/history/2026-11-17-ph-harness.md`).

- `SubagentStart` / `SubagentStop` (`agent_id`, `agent_type`) give start and end. A second start of the same id is a resumed agent. A stop without a start is one of Claude Code's internal agents (empty type) and is ignored.
- The Agent tool's `PreToolUse` (`tool_input.isolation`) and `PostToolUse` (`tool_response.agentId`, `.status`, `.resolvedModel`) carry their own `agent_id`, which is the parent (none: the main agent). The child's start comes about 30 ms before the parent's `PostToolUse`; either may come first, and `Agents::hook` handles both orders.
- Tool hooks with an `agent_id` give the agent's current tool and its target, and the number of calls.
- `PermissionRequest` with an `agent_id`: that agent's question is open until its next tool end or stop. It is shown only while the session's own question is open.
- `SessionStart` with `source` `clear`, `resume` or `startup` empties the table.
- A failed Agent call gives one failed line named after the requested type.
- The STATUS of an agent's last message is taken from the orchestrator's report lines (`docs/DESIGN.md` §8.2).
- Limits: `KEEP_DONE` finished agents per session (running ones always stay); `MAX_CALLS` pending Agent calls, past which a call that never finishes is dropped.
- Order: `tree` lists running before finished, each parent followed by its children (depth-first).
- `target` is for the screen only: the last path part; a search pattern is shown whole.
- The Agent tool is named `Agent` (older Claude Code: `Task`).
- The table never changes the attention mark or the input hold; `state.rs` keeps those rules.
- Tests replay `tests/data/h0-*.jsonl`, the hooks of a real Claude Code 2.1.326 run, redacted.

### `crates/haetty-cc/src/convo.rs`

Claude Code's conversations as a list (stage P4): one entry per transcript `<projects>/<key>/<id>.jsonl`, with what a row of the session browser shows.

- Transcripts are only read, and only what grew since the last read (keyed by size and modification time; a file that shrank is read again from the start). Reads stop at the last complete line.
- Of the content only the names and the start of the first prompt are kept.
- The transcript format is Claude Code's internal one: every field is optional, unknown records are skipped, a line that does not parse is counted.
- `name`: what Claude Code's own picker shows first: the name from `/rename` or `-n`, else the generated title, else the start of the first prompt.
- `project`: the working directory the conversation started in, else that of its transcript folder's other conversations (`folder_project`, filled by the index, never saved), else the folder's key.
- `folder_key`: compares two spellings of one folder. A Windows path by its text (drive path `X:` then `\` or `/`, or a network path starting `\\`) is lower-cased in ASCII, `\` for every `/`, no separator at the end, so every byte keeps its place (`haetty_proto::paths::windows_folder_key`). Any other path stays as it is.
- `first_prompt`: the first line, cut short, of the first `user` record of the main conversation that is not a tool result, not meta, not a compaction summary and not wrapped in a tag (slash commands, shell commands, messages from other programs).
- `rfc3339_ms` reads `2026-12-02T10:11:12.345Z` (UTC, as Claude Code writes it).
- `last_change` (the `d` key): the last Edit or Write result in the last 32 MiB of a transcript, from `toolUseResult` with `filePath` and `originalFile` (Claude Code's own record of the file before).
- `Index::refresh(projects)` (`<claude dir>/projects`): new and grown files are read from where the last read stopped, shrunk or replaced ones from the start, gone ones dropped.
- Saved index: one line per conversation, tabs and newlines escaped, in haetty's state folder. `Index::from_text` treats a file of another version, or a broken line, as not indexed (read again). `Index::save` writes through a temporary file and a rename, so a reader never sees half of it.
- `Marks` hold what the person set in haetty (never in Claude Code's files): a name, pinned, hidden. `update` reads, changes one mark, and writes back the same way.

### `crates/haetty-cc/src/correct.rs`

Correction candidates (stage PL, L1): moments where the person probably corrected Claude, found from hook events haetty already receives.

- A candidate only makes haetty show a dim mark; nothing is recorded.
- No prompt text, command string or conversation is kept: commands only as a 64-bit hash in memory, file texts only in memory and only for edited files that do not look secret.
- `KEEP_FILES` files are kept (text after Claude's edit); files larger than `KEEP_BYTES` are not.
- `Candidate`: `file` is the absolute path as in the hook, or empty; `lines` is 1-based and inclusive; `evidence` is the `tool_use_id`, or empty.
- `patch_ranges` takes the changed ranges of an edit's `structuredPatch`; a `Write` without one counts as the whole content. `changed_lines` trims the common prefix and suffix lines; a pure deletion is the line where it happened.
- A person's edit (`PersonEdit`) is not made when the new text differs from the kept text only in trailing whitespace: spaces, tabs and `\r` at the end of a line, and empty lines at the end of the file (an editor's format-on-save). Indentation and any other changed character still count, and a real edit with whitespace changes beside it is reported. The kept text is the new one either way.

### `crates/haetty-cc/src/edit.rs`

Edits made by Claude Code's file tools (after ccx's `apply_edit`). The file is copied before the tool runs (PreToolUse, in the hook process) and the text after is rebuilt from the copy and the tool's input, so the diff shows exactly that edit even if the file changed since.

- `MAX_BYTES` (2 MiB): larger files are not copied, and edits that would exceed it are not rebuilt.
- `looks_secret`: paths haetty never reads, even when Claude Code edits them: credential, key and token files (`docs/DESIGN.md` §3.13).
- `base`: the text before as far as the snapshot tells; a new file is empty.
- `apply_edit` returns `None` when the text after cannot be known: no base, the old text is not there, notebooks.

### `crates/haetty-cc/src/gitargs.rs`

The argument lists of the Git screen's five reads (stage G5), shared so that the window's own reads (`gitrepos.rs`) and the daemon's answer to `GetGit` (`haetty-daemon`'s `gitq.rs`) run the same words and cannot drift: `LOG_COUNT` (200), `LOG_FORMAT` (unit- and record-separated fields), `STATUS` (`status --porcelain=v2 --branch -z --no-renames --untracked-files=normal --ignore-submodules=all`), `CHANGES` (`--untracked-files=all`, no `--branch`), `BRANCHES` (`for-each-ref` over `refs/heads` with a format), `WORKTREES` (`worktree list --porcelain`) and `log(count)` (`log -n COUNT --no-show-signature --no-color` and the format). The lists hold no `fetch`, `pull`, `push`, `clone`, `remote`, `--upload-pack`, `--exec` or `-c`; the daemon adds its own `-c core.fsmonitor=false` in front. Two tests: the lists are what the screen always ran, and none reaches a network or writes (`no_list_reaches_a_network_or_writes`).

### `crates/haetty-cc/src/gitview.rs`

Git for tab names, a shell tab's changes and the diff view's git views (`docs/DESIGN.md` §3.13; the daemon answers them for its sessions since stage R3).

- `repo_branch`: `repo:branch` from the files under `.git`, no process, for Claude Code tab names. The repo is the top-level folder's name; a detached `HEAD` shows its first 7 hex digits; `None` outside a repository.
- `head` / `tree`: the last edited file against `HEAD`, and every changed and untracked file of the working tree against `HEAD`.
- `git` runs as a child with a time limit (killed when over), never with optional locks (the index is not rewritten while Claude Code works), and only reads.
- Files are capped by count, size and total bytes (`Limits`: `files` read and diffed, more are counted not shown; `file_bytes` per side, as for Claude Code edits; `total_bytes` for both sides; `time` for every `git` call together). Credential-like paths are listed, never read.
- `find_top`: the nearest `dir` or parent with `.git`: a folder, or a file `gitdir: …` for linked worktrees and submodules.
- `head_blobs`: `HEAD` blobs through one `git cat-file --batch` process; `None` for paths not in `HEAD`, `Err` for blobs over the limit or not text.
- `run_git`: a git command for the orchestrator's worktrees and the Git screen; output up to 1 MiB. When git fails, the error is the first line of its stderr that is not a warning (`reason`; only warnings: the first of them). With `core.autocrlf=true` git writes a line-end warning for each changed file before the reason. haetty does not switch these warnings off: `core.safecrlf` is also the person's protection.
- `commit`: a commit's changed files (`diff-tree` against its first parent, or `--root`), both sides read from the commits through `cat-file --batch`, with `tree`'s limits; credential-like paths listed, never read; a commit id that is not 4 to 64 hex digits is refused before git runs.
- `has_head` returns `Err` when git could not tell (not found, refused, over its time).
- `summary`: a folder's git changes against HEAD (numstat; untracked files counted) and its branch, within a few seconds.
- Tests build a repository in a fresh test folder with no user or system git config, and skip when git is not installed.
- `base(dir, base, limits)` (stage DF3): `git merge-base BASE HEAD`, then `git diff --name-only` against that commit (the working tree, so committed and uncommitted work) and `git ls-files --others --exclude-standard` (new files); the blobs of that commit are the "before". `base` must be a name: non-empty, no leading `-`, no white space or control character, at most 200 bytes; no common commit is an error. The same limits and file reading as `tree` (`read_files`, also used by `tree`).
- Stage G5: `tree` runs its `status` with `-c core.fsmonitor=false`, so the repository's own fsmonitor program is not started by the diff of the working tree (a test sets a program in a repository and checks it does not run). The error text of a git failure names the subcommand through `subcommand()`, which skips leading `-c NAME=VALUE` pairs, so the daemon's guard does not show in `git status: …`.

### `crates/haetty-cc/src/ide.rs`

haetty as Claude Code's editor (`docs/DESIGN.md` §13.5, §13.9): the WebSocket handshake and frames, the JSON-RPC answers and the lock file. The protocol is unofficial, pinned to Claude Code 2.1.329. No sockets here: the daemon owns them.

- `SSE_PORT_ENV` (`CLAUDE_CODE_SSE_PORT`): the port Claude Code connects to at start. `PORT_ENV` (`HAETTY_IDE_PORT`) is a shell tab's editor port, set by the daemon; the `claude` proxy hands it to the real claude as `SSE_PORT_ENV`.
- `IDE_NAME` is the lock file's `ideName`. `MAX_BYTES` is the largest frame or proposal taken (the edit snapshot's limit).
- `lock_dir`: `$CLAUDE_CONFIG_DIR/ide`, else `~/.claude/ide`.
- `lock_json` names no workspace folder, so only the `claude` started with the port connects. `stale_lock` is a lock file haetty wrote whose daemon is gone.
- `token`: a new 128-bit token, hex.
- `accept_key`: `Sec-WebSocket-Accept` for a `Sec-WebSocket-Key` (RFC 6455 §4.2.2).
- `handshake` reads an HTTP request head up to the blank line. `Ok` with the response when it is a WebSocket upgrade with the session's token, `Err` with a refusal otherwise.
- `read_frame` reads one message, continuations joined; binary messages are skipped. `write_frame` writes one unmasked frame: a server's frames are never masked (RFC 6455 §5.1).
- `Call` is what a JSON-RPC message asks: `Reply` (send now), `Quiet` (a notification, no answer), `OpenDiff` (an edit proposal, answered later with `accepted` or `rejected`, or never), `CloseTab` (Claude Code closed a proposal, answered in the terminal), `CloseAll` (start of a user turn: close every proposal).
- `call` answers what Claude Code 2.1.329 calls (`docs/DESIGN.md` §13.9). The `close_tab` answer follows claudecode.nvim and VS Code; Claude Code ignores its text.
- `accepted`: Claude Code writes `text`; an unchanged text counts as a rejection there.

### `crates/haetty-cc/src/launch.rs`

The arguments a `claude` typed in a shell tab was started with, as far as they belong to the conversation and not to one run of it. They are kept with the tab set and given again when the conversation is resumed (`claude ARGS --resume ID`).

- Dropped: the first prompt (positional arguments, `-p`), the resume and continue requests and the session id (a new `--resume ID` replaces them), `--settings` (haetty injects its own and merges the user's), and an argument whose value looks like a key or a token (`looks_secret`).
- An argument the table does not know is kept, its value too.
- `Takes` says how Claude Code (`claude --help`, 2.1.332) reads an option's value. `DROPPED` lists options that belong to one run, dropped with their values.
- `bypasses`: the arguments turn permission checks off (`--dangerously-skip-permissions`, `--permission-mode bypassPermissions`).
- `quote`: one word for a POSIX shell, fish included: plain when safe, else in single quotes.
- `quote_windows`: one word for a line the person pastes into cmd, PowerShell or Git Bash: plain when safe in all three, else in double quotes, which the three read alike for a path with spaces, `\` or Hangul. Single quotes mean nothing to cmd; Git Bash drops a `\` outside quotes; PowerShell splits a bare `a,b` and reads a bare `@x` as a variable. A `%NAME%` is still expanded by cmd and a `$name` by the other two; Windows allows both in a file name, and no spelling is common to the three then.
- `resume_line`: the line typed into a restored shell tab, `claude ARGS --resume ID`, quoted for a POSIX shell.
- `LineShell` is the shell a restored tab's line is typed into: `Cmd` expands `%NAME%` even inside quotes; `PowerShell` is Windows PowerShell 5.1, whose way of passing arguments to a program loses a `"` inside one and a `\` at the end of one that has spaces; `Pwsh` is PowerShell 7.
- `resume_line_for`: when a saved argument cannot be typed into that shell whole (a control character anywhere), the line carries none of them; the conversation still resumes.

### `crates/haetty-cc/src/lessons.rs`

Lessons: one-line notes the person writes when they corrected the AI by hand, grouped, which a worker later turns into a check. Stored in the repository's `.haetty/lessons.tsv`; `docs/RULES.md` (rows and counts) is read and one row can be changed.

- `HEADER` is the first line of the file: `# haetty lessons 1: id, time, location, signal, note, group, state, link, evidence, incident`.
- `Lesson` fields: `time` is UTC like `2026-12-01T10:44:10Z` (`utc` converts Unix ms); `location` is `path/in/repo:12-18`, `path` or empty; `signal` is a kind name (`rejected`, `interrupted`, `person-edit`, `repeated-failure`, `re-edited`) or `note`; `link` is a RULES.md row as `#93` and/or a check name, empty when none; `evidence` is a commit hash or an edit-snapshot id, empty when none.
- `Book` keeps lessons and lines verbatim, in order. `next_id` is `L<n>` with n one above the highest numeric suffix in use. `groups` lists groups in first-seen order; a `Group`'s `name` is empty for lessons without a group, and its `link` is the first non-empty link among its lessons. `waiting` is when `encode: <group>` is shown.
- `set_state` sets every open lesson of a group (and its link when not empty) and returns how many. `move_to` returns false when the id is unknown.
- `path_for`: `<repo root>/.haetty/lessons.tsv`, else `<state_dir>/lessons.tsv`. `repo_root` is the directory holding a `.git` entry, searching `dir` and its parents.
- `rules_file`: the `docs/RULES.md` nearest to `dir`, looking up to the repository's top (a project can be a folder of it).
- `read` treats a missing file as an empty book. `update` reads under a lock, runs `f`, and writes back through a temporary file and a rename.
- RULES.md table helpers: `cell_spans` splits on `|` not preceded by a backslash; `rules_summary` counts total, `none` and `Partial` rows; `rule_row` returns the rule, enforcement and where cells of row `n`, trimmed. `set_enforcement` changes the enforcement cell of row `n` and recomputes the count and list lines of the "Rules without an enforcement" section; every other byte stays as it was. `footer` reads that section's "N of M."
- `encode_prompt` is the prompt of the worker that turns a group into a check. `check_name` is the name after `CHECK:` in a worker's ARTIFACT text, up to `;`, `, ` or the line end.

### `crates/haetty-cc/src/lib.rs`

The crate root; the overview above is its purpose.

### `crates/haetty-cc/src/msg.rs`

Messages between sessions (stage PT, `docs/DESIGN.md` §8.6): the text a receiving Claude Code gets, and the readiness rule the daemon delivers by. The daemon owns the queue; delivery is one program paste and one Enter (§8.4).

- `MAX_TEXT` (32 KiB): a longer message is refused, not cut.
- `FIRST_LINE` (60 characters): the first line of a question as the sidebar shows it, cut with `…` by `first_line`.
- `sender`: the name it gave (a task id), else its session id; "outside the tabs" when it names no session.
- `delivery_text`: one header line naming the sender, that it is another session and not the person, and how to answer; the text; a closing line `[haetty: end of message 7]`. A message that names no session is `from a command outside haetty's tabs, sender not verified`, whatever name it gave: the daemon cannot tell the window from a command (both are Control clients), and a command in a tab can leave its session out, so no header says `from the person`. A tab's message to itself (`haetty handoff`) says so and has no answer command. Control characters other than newlines are dropped, so the paste stays one paste. `quoted` puts `> ` before a line of the text that begins like haetty's header (case, white space and zero-width characters aside); `local_name` keeps brackets, `;` and newlines out of the name the sending command gave.
- `show`: the text of `haetty send --show ID` from the daemon's record: sender, receiver, size, time, state, never the text. The sender's name is what the sending command said.
- `handoff_request` is the message `haetty handoff` sends a session to itself: write the summary, then start the new session. `handoff_prompt` is the first prompt of the session a hand-over starts: the summary and the report its final message ends with.
- `Wait` says why a queued message is not delivered now: `Claude` (the orchestrator's rule, §8.4: no report yet, no turn finished, busy, or a permission question), `Delivering` (a program paste sent before has not started a turn yet), `PersonTyping` (the person typed in the tab since its last prompt; their unsent line is not mixed with a message).
- A message with `sender_check` `NotVerified` says `sender not verified` in place of `another session` (design/32, 32.11).
- `text_for(message, can_answer)` is `delivery_text` with `no way to answer from this tab` where the tab has no `haetty`. `takes_messages` lists the programs whose messages wait for the person (stage AM2); a new `ProgramKind` must be decided there. `asks_now` and `the_person_takes` are the wordings that the daemon, the window and the command line share.
- `NoClaude` (stage AM1, design/32): why a tab without Claude Code takes no message (`Program`: another agent program, `Unconnected`: `claude` started without haetty's settings, `Nothing`). `refusal` is the one wording, `is_refusal` knows it again. `waits` says for `haetty send --list` why a queued message was not delivered yet, from `SessionInfo` and `ClaudeInfo`; the daemon's `delivering` and `typed` are not in the protocol, so these two share one reason.
- Messages between machines (stage R8, design/16 §16.2): `Mode` (`off`, `receive`, `send`, `both`: one pair's `ssh-host.NAME.messages`, default `off`; `receives()`, `sends()`). `parse_address` reads `HOST:TAB` (no colon: this machine; the host part only letters, digits and `. _ @ -`). `valid_name` is the one rule for a host or machine name (letters, digits and `. _ @ -`, not first `-`, at most `NAME_MAX` 128): the address, the relay, the stop flag and `machine-name` all use it. `usable_tab` is a task or session id that can be resolved (the same letters, 40 at most). `remote_label` is `host:tab` with a usable tab, else only the host, so the header names no address that cannot be answered; `reply_tab` picks the sender's task id, else its session id, else nothing. `remote_header` is `[haetty: message from LABEL, SIZE, reply with haetty send LABEL]` (`no session to reply to` for a label with no tab); `size_label` reads `512 B` under 1 KiB, else `2.1 KiB`. `remote_text` drops control characters and refuses an empty text or more than `REMOTE_MAX` (16 KiB). `sent_depth` adds 1 to a session's depth for a machine hop and 0 for a local one; a send with no session is `MAX_DEPTH` when it crosses machines; `arrival_depth` takes a claim of 0 as 1 and refuses more than `MAX_DEPTH` (3). `Hourly` admits `REMOTE_PER_HOUR` (30) a sliding hour; `stamps` and `from_stamps` carry it to and from the daemon's file. `COORDINATOR_ENV` and `RELAY_TAKEN` are the names the daemon, the window and the command line share. `permission_mode` reads the field of a hook's JSON; `bypass` is true for `bypassPermissions` from the hook, else for the launch arguments when no hook has said. `link_dropped` and `is_link_dropped` give the one wording of a withdrawn ask. `delivery_text` of a message from another machine is the remote header and the cleaned text, no message id.
- `deliverable` is `orch::ready`, one message per turn, and nothing while the person's own unsent input may be in the prompt. A message from the session to itself is excepted (`haetty handoff` run from its own prompt).

### `crates/haetty-cc/src/orch.rs`

The orchestrator's pieces that the daemon, the GUI, the CLI and the boundary test share (`docs/DESIGN.md` §8): the worker report grammar, worker states, the readiness rule and the one function that sends text to a worker. Report texts stay in `Secret`s and are never logged.

- `MAX_FIELD` (2000): report values longer are cut. `TRANSCRIPT_TAIL` (256 KiB): transcript bytes read from the end, fallback only.
- Grammar: `key_line` reads `KEY: rest` on a line with markdown marks (`#`, `*`, `>`, `-`, spaces) around the key (ccx's `hook.sh` grammar).
- `parse_report` finds the worker report in an assistant message if it has a valid STATUS (`verified`, `blocked`, `needs_review`); the last STATUS line counts, in any case, with markdown around the value. Exactly one value is required: the template line `verified | blocked | …` is not a report.
- `WorkerState` (`docs/DESIGN.md` §8.2) is never guessed. `with_background`: a turn ended without a report while background work it started still runs; Claude Code wakes the worker when that work ends (Stop's `background_tasks`). `key` is spelled as the report's `STATUS` values (`haetty workers`). `glyph` is the tab mark (grey, in front of the title).
- `Hold` is why the orchestrator does not send now: `Unknown` (no Claude Code report at all: not started, or no integration), `NoTurnYet` (Claude Code may still show a start-up dialog, folder trust or bypass acceptance, which input could answer), `Busy` (a tool call may be about to ask), `Asking` (a permission dialog is open, or a person answered one and the turn has not ended since).
- `ready` is the readiness rule (`docs/DESIGN.md` §8.4).
- `send` sends text and Enter to a worker as a program, never as the person: one paste, one Enter, only when `ready`. The daemon refuses program input while a permission question waits, whatever `send` saw.
- `prompt` is the task prompt given to the worker as its positional argument: the briefing it reads first, and the report its final message must end with (`REPORT`, `docs/DESIGN.md` §8.2). The report's STATUS is the only part of that message haetty keeps.
- `iso_ms` reads `2026-11-06T12:34:56.789Z` as Unix ms; UTC only, else `None`. Days from civil follow Howard Hinnant's algorithm.
- `transcript_text`: fallback when the Stop hook carried no final message: the last main-chain assistant text written at or after `since_ms` (the turn's start). Only a `.jsonl` file in a `projects` folder, only its last `TRANSCRIPT_TAIL` bytes.
- `slug`: branch-name part from a title: lower-case ASCII letters and digits, `-` between words, at most 30 characters (`task` when nothing is left).

### `crates/haetty-cc/src/patch.rs`

A session's edits in the shape Claude Code draws them, for the inline diff (stage PD, `docs/DESIGN.md` §2.5): the PostToolUse `structuredPatch` of Edit and Write, and before it, while the tool waits (a permission question), the hunks of the PreToolUse snapshot against the tool input. Files that look secret are left out, as for the edit snapshot.

- `KEEP` (64) patches per session, the newest.
- `of_transcript(line)`: the edits of a Bash command in one line of the transcript (`toolUseResult.bashEditDiff`, seen with Claude Code 2.1.358; the PostToolUse hook does not carry it). One `WirePatch` per file, id `TOOL_USE_ID#N`, `turn` 0. Nothing unless `screened` is false, for a file that looks secret, for more than `MAX_LINES` (2000) lines in one file, or for a hunk with no old or no new lines (a new or a deleted file).
- `hunks_of`: three lines of context, a tab as two spaces. A new file has none (Claude Code shows its content, not a diff).
- `Span` is a range of characters, end excluded. `changed_words` gives the ranges of both texts, in characters, that a word diff marks as changed (the deeper tint of a changed line).
- `WirePatch.turn` (stage DF3): the count of `Stop` and `StopFailure` events `Patches` has seen when the edit first arrived, the same count as `ClaudeInfo.turns` (a test feeds both through `state::Claude`). A turn's edits are those with `turn` equal to `turns` while Claude Code is busy, `turns - 1` once it stopped.

### `crates/haetty-cc/src/programs.rs`

The pure tables that turn what agy, OpenCode and Codex report into a `ProgramState` (stage programs; the shared model, `docs/code/haetty-proto.md` protocol 37). No I/O, no Claude state: the daemon feeds it events and applies the `Step`.

- `Step` is `Set(ProgramState)`, `Clear` or `Keep`. `next(kind, source, prev, event, json)` dispatches: source `Osc` reads `event` as OSC 7501's state name (`json` may carry `kind`) for any program; `Hooks` goes to `agy::step` or `codex::step`; `Events` goes to `opencode::step`; any other pair is `Keep`.
- `osc_step(ProgramStatus)`: idle is Waiting, working is Working, blocked (any kind) is Asking, done is Done, error is Error, clear is Clear. `OSC_ROWS` prints it.
- `event_name(json)` reads `hook_event_name` (Codex) or `hookEventName` (agy); an empty or non-string value is `None`.
- Each program file has `ROWS`, a table of (event, condition, result) rows for the docs and a completeness test (`rows(kind, source)` picks the table). All three tables are filled in (`agy::step`, `codex::step`, `opencode::step`).
- Tests: the OSC mapping, the event name spellings, non-empty tables, `next` reaching agy's table (and not agy's for another source), `next` routing Codex hooks to the Codex table, and a source a program does not use keeping the state.

### `crates/haetty-cc/src/programs/activity.rs`

What an agy or Codex hook tells the sidebar beyond the state: model, mode, recent commands and recent files (stage programs, the person 2026-12-27 and 2026-12-28). Pure: no I/O, nothing logged, nothing written; the daemon keeps one `Tracker` per session in memory.

- `codex_note(event, json) -> Note`: `model` and `permission_mode` of any event (the payload's own fields, flattened to one line, cut at 300 characters); on `PreToolUse` and `PostToolUse` also `tool_use_id`, and by `tool_name` (case-insensitive) either the command or the files. `SHELL_TOOLS` (`bash`, `shell`, `local_shell`, `exec_command`) give `tool_input.command` (a string, or an array joined by spaces); `FILE_TOOLS` (`apply_patch`, `edit`, `write`, `multiedit`, `read`) give `tool_input.file_path`, `path`, `file`, `paths[]` and, from a patch text in `command`, `input` or `patch`, the names after `PATCH_HEADS` (`*** Add File: `, `*** Update File: `, `*** Delete File: `, `*** Move to: `). Any other tool, and every other event, gives neither. The prompt, the tool output and the last answer are never read.
- `agy_note(event, json, current, cli) -> Note`: reads `modelName` (or a string `model` field), splitting trailing effort tags (`(High)`, `-medium`, `AGY_EFFORTS`; `split_agy_model_effort`), `effort`, and explicit mode fields (`mode`, `approvalMode`, `permissionMode`, `toolPermission`, `permission_mode`), falling back to `AgyCli` (`agy_cli_from_args` over NUL-split Linux argv or `agy_cli_from_command` / `split_windows_command_words` using Windows double-quote rules; `AGY_VALUE_FLAGS`, the flags of agy that take one value, are skipped with their value, while `-p`, `--print` and `--prompt` take none: `--model`, `--effort`, `--mode`, `--dangerously-skip-permissions` from the tab's own `agy` process; an `--effort` value that is not in `AGY_EFFORTS` is dropped, the last `--effort` deciding; `--dangerously-skip-permissions` anywhere before a `--` makes the mode `dangerously-skip-permissions` whatever `--mode` says, so the wider permission is the one shown). When no explicit execution mode is set, the effort fills `mode` (`Gemini Carbon · high`) and clears (`clear_mode`) when a later untagged model carries no effort; within a run, a non-effort mode (`plan`, `accept-edits`, `auto`) is kept across hooks that omit `mode`, while `SessionStart` builds `mode` and `model` strictly from this run's hook and `AgyCli` (`clear_mode` / `clear_model`). On `PreToolUse` and `PostToolUse`, `toolCall.id` (`tool_use_id`) pairs Pre and Post, `AGY_SHELL_TOOLS` (`run_command` and the shell tool names) take `toolCall.args.CommandLine` (`commandLine`, `command`, `cmd`), and `AGY_FILE_TOOLS` (`edit_file`, `write_file`, `read_file`, `view_file`, `multi_edit`, `replace_file_content`, `multi_replace_file_content`, `apply_patch`, `edit`, `write`, `multiedit`, `read`) take `Path`, `TargetFile`, `file_path`, `path`, `file`, `Paths[]`, `paths[]` and `PATCH_HEADS`.
- `Tracker::note(Note) -> bool` (true when the view changed) keeps `KEEP` (5) commands and 5 files, newest first, a repeated one moved to the front. A tool's `Pre` and `Post` carry one `tool_use_id`; the last 16 ids are remembered so the second of them adds nothing. `view()` is the `haetty_proto::wire::ProgramActivity` that is sent.
- Tests: Codex and agy shell and file tools, patch headers, model/effort/CLI mode combinations, an `--effort` inside and outside `AGY_EFFORTS`, other tools and events, the five-newest rule with the Pre/Post pairing, the 300-character cut.

### `crates/haetty-cc/src/programs/agy.rs`

Antigravity CLI hooks (camelCase stdin, `hookEventName`). `ROWS`: SessionStart is Waiting; PreInvocation, PreToolUse, PostToolUse and PostInvocation are Working; Stop is Error when `error` is a non-empty value, else Done when `fullyIdle` is true, else Working (`continuationActive`). agy has no hook for a permission question, so Asking never comes from agy. No ended event: the tab's exit clears the mark.

- `EVENTS` lists the six documented events; `step(prev, event, json)` is the table in code. `error` counts when it is a non-empty string, array or object, `true` or a number (an empty string, `null`, `false`, `{}` and `[]` do not); `fullyIdle` counts only as the JSON boolean `true` (the string `"true"` does not). Any other event name (`UserPromptSubmit`, `Notification`, `PermissionRequest`, `SessionEnd`) is `Keep`. `prev` is not read: every row is a plain result, so a repeated state changes nothing.
- Continuing a conversation (the person 2026-12-31; flags from the person's `agy --help` of that day, `docs/upstream/agent-programs-2026-12.md`): `is_agy(program)` is true for a file name `agy`, `agy.exe` or `agy.cmd` in any case (the daemon's `is_agy_spawn` is this function). `resume_args(args, id)` takes an agy's arguments and returns them without `-c` and `--continue`, without a `-r`, `--resume` or `--conversation` that names no valid id (alone, with a word that fails `valid_conversation`, or so in the `=` form; the word after one of them is its id unless it starts with `-`), without `--new-project` and without `-i` or `--prompt-interactive` and the word after it unless that word starts with `-` (the first prompt is not sent again; a flag after `-i` stays, since the help does not say that `-i` takes a word and dropping `--sandbox` would widen what agy may do), then, by this order: with an `id` that passes `valid_conversation` (the one haetty knows; no caller has one today) every `-r`, `--resume` and `--conversation` of the arguments goes and `--conversation ID` is added; else a conversation the arguments name with a valid id stays where and as it was written (`-r ID`, `--conversation=ID`) and nothing is added; else `--continue` is added; the added words go before a `--`, and what follows `--` is not read. The value of a flag in `AGY_VALUE_FLAGS` is stepped over, so `--agent "-c"` keeps its `-c`. Arguments with `-p`, `--print` or `--prompt` (also `=` forms) come back unchanged: that agy runs one prompt and ends. `saved_args(args)` is what a tab whose program is agy is saved with: the arguments without `-c` and `--continue` and without a `-r`, `--resume` or `--conversation` that names no valid id; a named conversation with a valid id stays as written, and so does everything else, `--new-project` and the first prompt too (they are the person's, and only `resume_args` leaves them out); print mode unchanged; `saved_args(resume_args(a, None))` is `a` when `a` has no `-c`, `--continue`, `--new-project` or first prompt. A `--conversation ID` that `resume_args` added from an id of haetty's would stay in the file as if the person had named it: the work that brings that id has to take it out again at the save. `resume_line(id)` is `agy --continue` or `agy --conversation ID`, for typing into a shell. `valid_conversation(id)`: 1 to `CONVERSATION_MAX` (128) ASCII letters, digits, `-` and `_`, not starting with `-`; the id comes from a hook's stdin and would be typed into a shell, so anything else is treated as no id. Callers pass no id today. Tests: the name in each spelling; ids of each rejected shape; every earlier continue form and every resume form without a valid id removed and the other arguments kept in order; a named conversation kept in each spelling, with nothing added, and replaced only by an id of haetty's; a flag's value and the words after `--` left alone; `--new-project` and the first prompt dropped; print mode unchanged; a bad id falls back to `--continue` in both functions.
- `run_program_hook(program, event, programs_on)`: shared observe-only entry point for `haetty program-hook` and `haetty-headless program-hook` (`HOOK_PROGRAMS`: `agy`, `codex`). For `agy` it writes `{}\n` to stdout and flushes it first (waiting item 105), exiting 0 at once when `programs` is off or a Claude Code child marker (`haetty_core::CHILD_MARKERS` plus `CLAUDE_CODE_ENTRYPOINT`; `inside_claude_env`) is present, and otherwise forwarding `"agy:EVENT"` or `"codex:EVENT"` to `report::main(Kind::Hook(...))`; for `codex` and other names stdout stays empty. `config_programs_on` / `programs_on_in` parse `programs = on | off` through `haetty_core::theme::lines` (skipping one leading U+FEFF).
- Tests (fake payloads in agy's camelCase): every event in `EVENTS` has a row and a step and every row names an event in `EVENTS`; SessionStart; the four Working events from any previous state; a tool's own `error` in PostToolUse is not a program error; Stop with an error of each shape, with an empty one, `fullyIdle` true, `fullyIdle` false, absent and a string; unknown events; no payload ever gives Asking (the status line's `tool_confirmation_pending` is ignored); child-marker detection and `programs_on_in` choice matching.

### `crates/haetty-cc/src/programs/codex.rs`

Codex hooks (`hook_event_name`, snake_case stdin; rows from the Codex hooks documentation, `map-codex-docs.md` §3). `EVENTS` lists the 14 documented events; a test checks `ROWS` names exactly those.

- `ROWS`: SessionStart is Waiting, except `source = compact` (Codex fires it after an automatic compaction: Keep, and the turn's failure is not forgotten); UserPromptSubmit, PreToolUse, PostToolUse, PreModelRequest, PreCompact and PostCompact are Working (and leave Asking); PermissionRequest is Asking (it fires only when Codex is about to ask, and the next tool event ends the asking); PostModelRequest with `status = failed` stays Working but marks the turn failed; Stop is Error after a failed request in that turn, else Done; Interrupt is Waiting; SessionEnd is Clear; SubagentStart and SubagentStop are Keep, so a subagent never ends the main turn. Any other event, and a payload with no event name, is Keep.
- `CodexTurn { failed: bool, ended: Option<String> }` is the only memory: whether a main-thread model request failed in the current turn, and the `turn_id` of the last Stop. Hooks run `async`, so they can arrive in any order: after a Stop, a PreToolUse, PostToolUse, PreModelRequest, PostModelRequest, PreCompact, PostCompact or PermissionRequest with the same `turn_id` is Keep, except that a main-thread PostModelRequest with `status = failed` turns Done into Error. UserPromptSubmit, Interrupt, SessionStart and SessionEnd forget `ended`; a Stop with no `turn_id` sets none. `codex_step(&mut CodexTurn, prev, event, json) -> Step` is the real function. The daemon's `program_report` keeps one `CodexTurn` per session (the `codex_turn` field of the session record, `CodexTurn::default()` when the session is made, dropped with it) and calls `codex_step(&mut turn, prev_state, event, &json)` for each `codex:EVENT` report, then applies the `Step` as for any program. An empty `event` falls back to `hook_event_name` in the JSON. `failed` is set by a failed PostModelRequest without `agent_id` (a subagent's failure is not the main turn's) and cleared by UserPromptSubmit, Stop, Interrupt, SessionStart and SessionEnd.
- `step(prev, event, json)` is the stateless form `programs::next` calls: it uses a fresh `CodexTurn`, so it never reports Error. The daemon must call `codex_step`.
- Only the state is kept: the prompt, tool input, tool response and last assistant message in the payload are never read.
- Tests: unit tests in the file (each event alone, sequences, failure scope, subagents, unknown event, malformed JSON, `ROWS` completeness, late events of a finished turn, a late failure, compaction's SessionStart); `crates/haetty-cc/tests/codex_hooks.rs` runs the fake payloads in `tests/data/codex-hooks/` (one per event, plus `PostModelRequest-failed.json`) through the same function.

### `crates/haetty-cc/src/programs/opencode.rs`

OpenCode's event stream (option d), a pure function over one parsed event envelope `{id, created, type, location:{directory}, data:{sessionID, ...}}` (`docs/code/haetty-daemon.md`, `opencode.rs`, reads the stream). `ROWS` is the table: session.status busy or retry is Working, idle is Waiting; session.idle is Waiting (both Keep while the previous state is Done or Error, so the idle OpenCode sends after a turn does not undo the end of the turn); session.execution.started is Working, succeeded Done, failed Error, interrupted Waiting; permission.asked and form.created are Asking; permission.replied, form.replied and form.cancelled are Working.
- `event_type` and `directory` read `type` and `location.directory` (empty or not a string: none). `relevant` is true for an event name that has a row, so the daemon looks up no tab for the others (message parts and the like).
- `session_id(envelope)` is `data.sessionID`, or `data.form.sessionID` (the shape of `form.created`), non-empty. `step(prev, event, envelope)` is `Keep` unless `session_id` finds one; an unknown event, an unknown `status.type` and any other shape also give `Keep`. Only the idle rows read `prev`. `status` may be an object with `type` or a bare string. `step_of` takes the event name from the envelope's `type`.
- OpenCode's OSC 7501 (`app=opencode`) goes through `programs::osc_step`, not through here. A sub-session's events carry its own `sessionID` and the same directory; the daemon remembers the session that set the mark per tab and tells them apart (`docs/code/haetty-daemon.md`, `opencode.rs`).

### `crates/haetty-cc/src/proxy.rs`

The `claude` proxy (stage PH, H1; `docs/DESIGN.md` §3.13): `claude` typed in a shell tab becomes a Claude Code tab.

- The daemon puts its instance folder `<run dir>/bin` first on a shell tab's `PATH`, holding `claude` (Linux: a link to haetty's executable; Windows: `claude.cmd` calling `haetty-headless claude-proxy`).
- Started that way, haetty removes the folder from `PATH`, finds the real `claude` and runs it with the same arguments plus the `--settings` a Claude Code tab gets (hooks and the status line: observing only), merged with a `--settings` the user gave.
- Nothing else of Claude Code's arguments or behaviour changes, except that with `ide-integration` on the real claude also gets the tab's editor port (`CLAUDE_CODE_SSE_PORT`, `docs/DESIGN.md` §13.9).
- Without injection the arguments pass unchanged (`decide` returns a `Pass`): `Off` (`claude-integration = false`, the daemon gave no settings file), `Recursion` (already inside a proxied claude), `NotTerminal` (standard output is not a terminal), `NonInteractive` (`-p`, `--print`, `--bg`, `--version`, `--help`; `PASS_FLAGS`), `Subcommand` (`claude mcp`, `claude update` …).
- A subcommand is Claude Code's first word (`claude mcp list`, `NOT_CONVERSATION`, from `claude --help` 2.1.326 and, in 2.1.358, the verbs `--help` does not list: `remote-control` with its aliases `rc`, `remote`, `bridge`, and `accept-program`, `daemon`, `sandbox`, `project`, each found by `claude WORD --help` printing that verb's own usage; `subcommand` is the test the daemon shares); later words are the prompt or option values, so a prompt that starts with a subcommand's word after an option is a conversation. After `--` everything is the prompt.
- Unix: `exec`, so the exit code and signals are claude's own. Windows: the child's exit code. `main` never returns.
- Environment: `DIR_ENV` (`HAETTY_PROXY_DIR`) is the proxy folder, set by the daemon for a shell tab. `SETTINGS_ENV` (`HAETTY_CLAUDE_SETTINGS`) is the session's settings file (hooks and status line), set by the daemon only with `claude-integration` on. `PROXIED_ENV` (`HAETTY_PROXIED`) is set for the real claude so a `claude` started inside it passes unchanged.
- Windows: `SUBCOMMAND` is `claude-proxy`. `WINDOWS_CONSOLE_EXE` (`haetty-headless.exe`) is the console-subsystem program beside `haetty.exe` that `claude.cmd` runs: `haetty.exe` is a GUI-subsystem program in release builds, started without the tab's console, so the proxy would see no terminal and the real claude would get a console of its own (stage PW, W4). `WINDOWS_TARGET_FILE` (`haetty.path`) is the file in the proxy folder naming the `haetty.exe` that the folder's console `haetty.exe` (a link or copy of `WINDOWS_CONSOLE_EXE`) runs.
- Windows: `CONSOLE_INPUT_ENV` (`HAETTY_CONSOLE_INPUT`) is set by the proxy folder's console `haetty.exe` for the windowed `haetty.exe` it starts while its own input is the tab's terminal. A windowed program cannot be handed a terminal as its input; one that asks the person a question reads the answer from the console of the program that started it. The windowed program takes the variable out of its environment at once, so nothing it starts inherits it.
- `path_without` is `PATH` without the proxy folder. `find_real` is the first `claude` on that `PATH` that is not haetty itself; `names` are the names a `claude` has on this platform, in the shell's order.
- `with_settings`: the user's `--settings` merged into a file of its own next to the session's, else the session's file; `settings::ours_first` puts `--settings FILE` before every other argument (Claude Code 2.1.351 refuses a `--settings` after a prompt; a `--` of the user's and what follows it stay last). `write_owned` writes the file (Unix: mode 0600), then `own` makes it the user's alone (Windows: the access list the daemon gives its own files). When `own` fails (a volume that keeps no access lists) the file stays as written, with its folder's access, and the reason comes back as a warning.
- Windows: Ctrl+C and Ctrl+Break reach every process of the console. The real claude decides what they mean; the proxy must live until it ends, or the shell takes the console back while claude still reads keys. A handler routine (unlike ignoring the events) is not inherited by the child.
- `report_args` tells the tab's daemon which arguments to give again when the conversation is resumed (`crate::launch::kept`). Without a daemon it does nothing, at once.

### `crates/haetty-cc/src/report.rs`

`haetty hook EVENT` and `haetty statusline`: run by Claude Code, they forward their stdin JSON to the daemon and end. This is the observe-only reporter; these rules are a protected area.

- They never write to stdout or stderr. UserPromptSubmit's stdout would go into the model's context. The panic hook is replaced by an empty one so a panic prints nothing on stderr.
- They always exit 0 (`main` never returns; every path ends in `std::process::exit(0)`).
- They never start a daemon.
- They end within `SYNC_DEADLINE` (synchronous hooks, which Claude Code waits for) or `DEADLINE` (the others) whatever happens: stdin left open, a stuck daemon. The work runs on a thread named `haetty-report` and `main` waits for it only until the deadline.
- Without a daemon or outside a haetty session they end at once (`docs/DESIGN.md` §3.13). Outside a haetty tab (the session id from `product::env("SESSION_ID")` is missing or empty) the process exits 0 before anything else. Without a daemon, stdin is not even read: the connection is made first, with `DIAL`.
- `DEADLINE` (1000 ms) is the upper bound for the whole process when a daemon answers: asynchronous hooks and the status line, which Claude Code does not wait for.
- `SYNC_DEADLINE` (250 ms) is the bound for a synchronous hook, which Claude Code waits for (`docs/DESIGN.md` §3.4): the edit tools' PreToolUse and PermissionRequest. `is_synchronous` is true for the events `PreToolUse` and `PermissionRequest`, the hooks haetty installs as synchronous (`settings.rs`).
- `SNAPSHOT_BUDGET` (150 ms) is the most the file copy may take, within that bound. When it takes longer (a slow disk or network file system) `timed_snapshot` gives `None` and the event is reported without the snapshot, so the edit is shown without a diff. `pre_snapshot` reads the file before an edit tool changes it, here in the hook while Claude Code waits for the synchronous PreToolUse; only `PreToolUse` takes a snapshot.
- `DIAL` (50 ms) is the connect timeout: the socket is local, so it is refused or accepted at once.
- `MAX_STDIN` (16 MiB) is the largest stdin read; a Write tool's content is in it.
- After sending, the reporter waits until the daemon has handled the message (`Client::sync`, within the deadline). A synchronous hook then really orders its event before the next one, and nothing is lost on exit.

### `crates/haetty-cc/src/resume.rs`

Reopening a Claude Code conversation in a restored tab: `--resume ID` when Claude Code still has its transcript (after ccx's savetabs.sh). Only the file's existence is checked, except where claude's folder is not known (below): then only the `cwd` fields at the start of the transcript are read, nothing else.

- `claude_dir`: `CLAUDE_CONFIG_DIR`, else `~/.claude`. On Windows it is `crate::toolset::Places::of`'s folder; on Unix `CLAUDE_CONFIG_DIR`, else `HOME`'s (or without one `USERPROFILE`'s) `.claude`, an empty home value taken as given.
- `project_key`: Claude Code's project folder name; every character that is not ASCII alphanumeric becomes `-`.
- `transcript_path`: `<claude dir>/projects/<project key of cwd>/<id>.jsonl`; `None` for an id that is not a session id, or with no home folder.
- `transcript_folder`: the folder a transcript's conversation ran in: the first `cwd` in its first 8 MiB (lines over 1 MiB skipped) whose `project_key` is the transcript's project folder name and that is a folder now. `None` for a file that is not `<...>/projects/<key>/<name>.jsonl`.
- `folder_in(projects, saved, id)`: the saved folder when the transcript is under its key, else the `transcript_folder` of `<id>.jsonl` in any project folder (a shell tab such as `cmd.exe` that sends no OSC 7 saved where it started, not where its `claude` ran; 2026-12-20).
- `resume_args`: the saved arguments without an earlier resume or continue request, plus `--resume ID`. `without_resume` drops those requests (and the value of one that has a value).

### `crates/haetty-cc/src/settings.rs`

The `--settings` haetty gives Claude Code tabs (`docs/DESIGN.md` §3.13): hooks that report to the daemon (`haetty hook EVENT`, exec form: no shell) and a status line (`haetty statusline`, prints nothing).

- Only these two keys; none of ccx's behaviour-changing settings (permissions, tui, env).
- A `--settings` the user passed (file or inline JSON) is merged by `merge`: our hook entries first, the user's appended per event; every other key the user's; the user's `statusLine` is dropped with a warning (ours feeds haetty's status row). `merge` returns warnings for the log.
- `split_user_settings` removes `--settings X` / `--settings=X` from Claude Code's arguments and returns the rest and X (the last one given). `load_user` takes inline JSON (starts with `{`) or a file.
- `EDIT_MATCHER` (`Write|Edit|MultiEdit|NotebookEdit`) names the edit tools whose PreToolUse runs synchronously: the hook copies the file before the tool changes it, while Claude Code waits.
- `PRE_ALL` (`PreToolUseAll`) is PreToolUse for every tool, asynchronous: it clears a "waiting" mark and never holds Claude Code up (a process start alone is about 50 ms on Windows). The daemon ignores it for edit tools, which the synchronous entry reports.
- `EVENTS` rows are (Claude Code event, matcher, async, name passed to `haetty hook`). `PermissionRequest` is synchronous: the question is in the daemon before Claude Code shows its dialog; it prints no output, so the normal permission flow decides.
- `TIMEOUT` (5 s) is the hook timeout for Claude Code; `haetty hook` ends far sooner.
- `is_claude`: `claude`, `claude.exe`, `claude.cmd`, or the native installer's versioned executable `…/claude/versions/X.Y.Z` that the `claude` link points at.
- `exe_for_claude`: forward slashes (Windows accepts them, Git Bash needs them).
- `is_plain`: a path every shell Claude Code may use runs unquoted (`sh -c`, Git Bash, PowerShell): no spaces or shell characters; `~` only inside, as in 8.3 short names.
- `statusline_command`: the status line is run by a shell (`sh -c`, Git Bash, or PowerShell without Git Bash); Claude Code has no shell-free form for it, unlike hooks. Give it `shell_safe_exe`: a plain path is left bare, which every one of those shells runs; anything else is double-quoted, which `sh` and Git Bash run but PowerShell does not. 8.3 short paths are plain.
- `shell_safe_exe`: Windows, when the path has spaces or shell characters (an install folder or a user name with a space): its 8.3 short path (`C:/PROGRA~1/haetty/…`, `short_path`, when the volume has short names), else a copy in a folder without spaces (`%ProgramData%\haetty\<dir>-<SID>`, `space_free_copy`, refreshed through a temporary file when size or time differ; a copy in use by a running status line is kept), else the path as it is (quoted later; works with Git Bash only). Elsewhere: the path as it is.
- `ours(exe, statusline_exe)` builds haetty's settings; the status line runs `statusline_exe`.

### `crates/haetty-cc/src/shell.rs`

Shell integration (`docs/DESIGN.md` §13.8). A zsh shell tab started by haetty reads haetty's startup file first. It gives zsh back the person's own `ZDOTDIR`, reads their `.zshenv` and adds one prompt hook that keeps the `claude` proxy folder first on `PATH`; zsh then reads the person's other startup files in its own order. A bash tab gets the same hook as an exported function named in `PROMPT_COMMAND`, which bash runs before each prompt.

- `ZDOTDIR_ENV` (`HAETTY_ZSH_ZDOTDIR`) holds the person's `ZDOTDIR` while haetty's folder stands in for it; unset when they had none.
- `BASH_HOOK` (`_haetty_path_first`) is the bash hook's name, and the function as bash imports it from the environment.
- `POSIX_DIR_ENV` (`HAETTY_PROXY_DIR_POSIX`), Windows: the proxy folder as Git Bash (MSYS) writes it in `PATH` (`/c/…`), for the bash hook. `msys_path` turns `C:\a\b` into `/c/a/b`; `None` for a path without a drive letter.
- `is_zsh` / `is_bash` match a program by its file name (`zsh`, `/usr/bin/zsh`; `bash`, `/bin/bash`, Git Bash's `bash.exe`).
- `write_zsh` writes `<run_dir>/zsh/.zshenv` and returns the folder. `zsh_env` gives the variables a zsh tab gets: haetty's folder as `ZDOTDIR` and the person's own value, if any, beside it.
- `bash_env` gives the variables a bash tab gets: the hook as an exported function, run first in `PROMPT_COMMAND` (before what the environment had there already).

### `crates/haetty-cc/src/shell/zshenv.zsh`

haetty's zsh startup file (`docs/DESIGN.md` §13.8), written by haetty's daemon into its run folder for zsh tabs by `shell::write_zsh`.

### `crates/haetty-cc/src/state.rs`

What the daemon tracks per Claude Code session, from hook events and status-line JSON (`docs/DESIGN.md` §3.13). Only derived fields are kept in `ClaudeInfo`; edit texts stay here for the diff view and are never logged.

- Attention (after ccx): `Wait` when Claude Code stops or idles at its prompt, `Ask` when a permission question waits for a person's answer.
- Hooks run as separate processes, partly asynchronously, so events can arrive out of order; each carries the time its hook started (`ts_ms`).
- The mark goes at a person's answer or at a prompt or turn end that started later. The program-input hold (`ClaudeInfo::asking`, `Claude::input_held`) opens only at the evidence in `Claude::hook` (`docs/history/2026-11-09-k1-attention.md`).
- Evidence rules in `Claude::hook`: a question that started before the newest prompt, turn end or answer is over and changes nothing. A late, older request must not move the mark back in time. A question after an answer changes nothing: the hold of that answer covers it until the turn ends. The `PermissionRequest` reminder (about 6 s after the request, while the dialog is open) comes before the person's answer. Tool ends of a subagent or a parallel call are not evidence about a dialog. A prompt is sent only when no dialog waits, so it ends the question before it. A `Stop` or `StopFailure` that started after the question is the turn's end and opens the hold with or without a person's input (P1b); Claude Code cannot end the main agent's turn while its dialog waits. An Esc gives no event, so a rejected dialog still holds until the person's next prompt.
- `human_input`: a key or text a person sent while the hold is on answers the dialog; the mark goes at once and the hold opens only at the evidence `hook` takes. It returns whether the mark changed.
- `ASK` lists the notification types that mean "Claude Code asks you something". `MAX_FILES` (200) bounds `ClaudeInfo::files`, the sidebar's list (stage PH, H2): sums per file, the most recent first.
- A new turn (`UserPromptSubmit`) clears the last report. The final message (`docs/DESIGN.md` §8.2) is the hook's `last_assistant_message`, else this turn's text in the transcript. A resumed session after a restart has its last report in its transcript, not in memory (K3a).
- `statusline` returns whether anything shown changed; the update time alone does not count, so there is no redraw every refresh. `clear_wait`: the user looked at the tab; a "waiting" mark goes, a question stays.
- `patches` returns the edits for the inline diff and their generation (`ClaudeInfo::patch_gen`). `edit_by` finds a kept edit by its tool call id (stage PL: a correction's evidence); `None` once dropped.
- Tests use events recorded with Claude Code 2.1.319 (`docs/history/2026-11-09-k1-attention.md`).

### `crates/haetty-cc/src/toolset.rs`

What Claude Code has connected for a project folder (stage P5): the MCP servers of its three scopes, the skills, commands and subagents, the enabled plugins and the hook events.

- Read from Claude Code's own files, never written (adding and removing go through `claude mcp`).
- Only names, scopes and transports are kept: no command line, URL, header or environment value, which can hold keys.
- Whether a server connects cannot be known without starting it, so its state is left to `claude mcp list` (Claude Code 2.1.334 starts every approved server to check it).
- `Places::of` takes `CLAUDE_CONFIG_DIR`, `HOME` and `USERPROFILE`: `CLAUDE_CONFIG_DIR` itself with `.claude.json` inside it, else the home folder's `.claude` and `.claude.json`. The home folder on Windows is `USERPROFILE` (Claude Code's documented `~`), `HOME` only without one, an empty value counting as missing; on Unix `HOME`, else `USERPROFILE`, and none when the one taken is empty.
- `same_place`: equal as paths, or on Windows another spelling (`crate::winpath`). `project_root` is the git top folder of `dir` (a `.git` folder or file), else `dir`. `up_to` walks `dir` and its parents up to `root`.
- `skills_in` counts the `SKILL.md` files one level under a folder. `markdown_in` counts Markdown files at most `depth` folders down; with `agent`, only those whose front matter has a name and a description (Claude Code skips the others).
- `scan` reads the folder of a tab.

### `crates/haetty-cc/src/transcript.rs`

Token use of Claude Code sessions, read from their transcripts (`~/.claude/projects/**/*.jsonl`).

- An API response is written as one or more `assistant` records (one per content block), each repeating the response's `usage`, so a response is counted once, by `message.id`.
- Its usage is attributed to the tool call whose result came right before it; `NO_TOOL` when a prompt or nothing came before.
- What is kept of the content is sizes, counts, and the identifiers the report prints: a command, a path or a pattern, cut short (`TARGET_CHARS`, 120; control characters become spaces, long values end with an ellipsis; a subagent's description counts; other tools: empty). Nothing else.
- `hit_ratio`: cache read / (input + cache write + cache read). `sum` counts input, output, cache write and cache read.
- `Report::context`: the input side (input, cache read and cache write) of the latest response; 0 before one.
- `result_bytes`: a string's length, or the summed length of an array's text parts.
- `Tracker::refresh` reads the lines appended since the last call, complete lines only (a line still being written waits for its newline); a file that became shorter starts again; a file that does not exist yet counts as empty.
- `merge` adds several reports into one. `grouped` formats thousands separators (`1,234,567`). `render` gives the totals, the tools (most tokens first) and the `top` largest tool results.

### `crates/haetty-cc/src/winpath.rs`

Windows spells one path in several ways (stage PW4). Text only: nothing here asks the file system, so every function gives the same answer on Linux and can be tested there.

- `without_verbatim` drops the prefix Windows' own functions put before an absolute path (`\\?\C:\a` becomes `C:\a`, `\\?\UNC\host\share\a` becomes `\\host\share\a`). cmd cannot start a `\\?\` path and a person does not type one. Any other text stays as it is. `plain_path` is the same for a `Path`; one that is not Unicode stays as it is.
- `windows_spelling` is `haetty_proto::paths::windows_folder_key` (`\` for `/`, no separator at the end, ASCII lower case) of the path without its `\\?\` prefix: `c:/Users/u/Proj/`, `C:\users\u\proj` and `\\?\C:\Users\u\Proj` are one folder.
- `same_folder_with_or_without_prefix` says whether the path and the text name the same folder as spelled: the same text; on Windows also with another `windows_spelling`, so unlike `haetty_proto::paths::same_folder_spelling` with or without the `\\?\` prefix (a key Claude Code wrote into `.claude.json` against a tab's folder). The folders need not exist.

### `crates/haetty-cc/src/workflow.rs`

The goal and the steps of a Claude Code session, and its to-do list, for the sidebar's Workflow and To-do views
(the layout proposal; no wire type and no screen use it yet). Pure and read-only: it is given transcript lines or hook
inputs and keeps a small model in memory; it reads no file, writes nothing and logs nothing. Titles are Claude's or the
person's text: a caller that sends them anywhere wraps them in `Secret`.

- `Reader::push(line)` takes one transcript JSONL line (`read_str` a whole text). Only lines that can matter are
  parsed: a `tool_use`, a `*-title` record, the first prompt, a `tool_result` whose `"tool_use_id":` value is a call
  still waited for (one map lookup per id, not a search per waiting call); a line over 4 MiB is counted (`big_lines`) and skipped, one that does not parse is counted
  (`bad_lines`). A subagent's own lines are in `<session>/subagents/agent-*.jsonl`, not in the main transcript: only
  those records carry `agentId`. A caller that wants a subagent's to-do list and the agents it launched pushes those
  files into the same `Reader`; from the main file alone every call is the main agent's.
- `Reader::hook(input)` takes the same calls from a hook's input (`PreToolUse`, `PreToolUseAll`, `PostToolUse`,
  `PostToolUseFailure`: `tool_input`, `tool_response`, `tool_use_id`, `agent_id`), and `SessionStart` with `source` `clear`, `resume` or `startup`, which empties it (the same
  sources that empty the sidebar's workers in `agents.rs`; `compact` keeps it). A resumed session's earlier steps come
  back only from its transcript. A hook's `tool_response` and a transcript's `toolUseResult` are read the same way.
- Sources, the first one present wins (`Workflow::source`):
  1. `Tasks`: `TaskCreate` (`subject`, `description`, `activeForm`) makes a step; its id is the result's `task.id`, else
     the number in `Task #N` of the result text; until then the call's `tool_use_id`. A failed create is dropped.
     `TaskUpdate` (`taskId`, `status`, `subject`, `description`, `activeForm`, `addBlockedBy`, `addBlocks`) is applied
     when its result comes and did not fail; `status` `deleted` removes the step and every link to it; an update of an
     id never created here makes a step titled `#id`. `depends_on` is the blocked-by list, kept to ids that exist.
  2. `Todos`: the latest `TodoWrite` `todos[]` (`content`, `status`, `activeForm`), applied at the call. One list per
     agent (the record's `agentId`, or the hook's `agent_id`; none for the main agent). The main agent's list is used
     when it has items, else the latest written one; a subagent's list puts that agent in every step's `agent`.
     Ids are `todo:1`, `todo:2`, … by position. No dependencies: the data has none.
  3. `Phases`: `meta.phases` of the latest `Workflow` call's `tool_input.script`, ids `phase:1`, …, title and detail;
     status from the run's journal (below), `Unknown` until a journal line was read. A phase may also be a plain string (its title): accepted,
     but no recorded script uses that form (11 real scripts all use `{ title, detail }` objects). A call that gives no
     inline meta (only `scriptPath`, with or without `resumeFromRunId`; the module reads no file) has no phases: when
     its result comes and did not fail, it replaces the older phases with just a name, the result's `workflowName`,
     else `scriptPath`'s file stem. A failed call changes nothing. An inline meta without `name` takes `workflowName`.
  With none of the three the workflow is empty (no steps, no source), however many agents the session launched:
  agents are the sidebar's Agents section, never steps (design/25 §25.5.2).
- Phase status (stage LY2, from a real recorded run, `tests/data/workflow-real-*.jsonl`): the `Workflow` call's input
  is only `{script}`; its result line carries `toolUseResult` `{status: "async_launched", taskType: "local_workflow",
  workflowName, taskId, runId, summary, transcriptDir, scriptPath}`, and the run's progress is not in the transcript but
  in `<transcriptDir>/journal.jsonl`: `{type: "launched"}`, `{type: "started", key, agentId, label, phase}`, `{type:
  "result", key, agentId, result, …}`. `Reader::set_root(transcript)` names the folder of the tab's transcript file;
  the result's `transcriptDir` is kept only when it is an absolute path without `..` that starts with that folder
  and ends in `subagents/workflows/<runId>` (else ignored: `journal_dir()` stays `None`). `Reader::journal_line(line)`
  takes one journal line and keeps only `type`, `key` and `phase` (a `result`'s content is never looked at; a line over
  4 MiB is skipped). A phase is `Active` while it has a started key without a result, `Done` when it has started keys
  and all have results, `Pending` when nothing started under it, `Unknown` before any journal line. The end arrives in
  the transcript as a `queue-operation` line whose `content` is a `<task-notification>` with the Workflow call's
  `<tool-use-id>` and `<status>completed|failed</status>`: `run_finished()` is then true, `completed` makes every phase that
  ran `Done`, `failed` makes the running ones `Failed` (any other status is ignored). Agents of the journal never become
  steps. A `SessionStart` reset keeps the root.
- Agent links: every `Agent` (older: `Task`) call is kept as its `description` and, once its result names it, its
  `agentId` (a failed launch is dropped). A step with no exact link (a subagent's own to-do list is exact) is linked to
  the one launched agent whose description equals the step's title or `activeForm`; two or more matches give no link.
  Such a link sets `inferred`, so a screen draws it only as an inferred mark.
- Status: `pending`, `in_progress`, `completed` map to `Pending`, `Active`, `Done`; any other text is `Unknown`.
  A `Pending` step with a dependency in the list that is not `Done` becomes `Blocked` (and back).
- `Workflow::attach_workers(workers)` (the hook-made `ClaudeInfo.workers`): links steps that still have no agent to
  the one worker whose `description` equals the title or `activeForm`, the same rule, `inferred` set. It never adds,
  removes or reorders a step.
- Goal (`Reader::goal`, and `Workflow::goal`): the best of `GoalSource`, in this order: `Task` (a haetty task title),
  `CustomTitle` (`custom-title`), `Workflow` (`meta.description`, else `meta.name`), `SessionName` (the status line's
  name), `AiTitle` (`ai-title`), `Prompt` (`convo::first_prompt`). `Task` and `SessionName` are not in a transcript:
  the caller gives them with `Workflow::offer_goal`, which keeps the better source. Every text is one line, cut to
  `TITLE_CHARS` (details `DETAIL_CHARS`), control characters removed.
- `Reader::todos`: the To-do view's items: the task steps when there are any, else the chosen `TodoWrite` list.
- `tree(steps)` / `Workflow::tree`: one `Row` per step (index, depth, parent row's step). The order is topological
  (every step after the steps it depends on that are in the list) and stable: roots in list order, and a step's
  dependents right after it when they become free, so a pure tree reads parent then children. The parent is the
  dependency placed last; depth is the parent's plus one. Unknown ids and repeats are ignored; a cycle or a self link
  does not stop it: the first unplaced step in list order is placed next, as if its open links were gone.
- `Workflow::current`: the first `Active` step in tree order. `next`: the first `Pending` one; `waiting`: all of them.
  `step(id)`, `for_agent(agent_id)` (the step indexes linked to an Agents row, for marking both sides).
- `meta_of(script)`: the object literal assigned to `meta` (`meta = {…}` or `meta: {…}`) in JavaScript text, as `Json`:
  quoted or bare keys, `'`, `"` and `` ` `` strings, numbers, `true`/`false`, trailing commas and comments; a bare name
  or a call is `null` (comments inside the call are skipped), a spread is skipped; strings and comments are not
  searched; `import.meta` is not it. At most `MAX_SCRIPT` (1 MiB) and 32 levels deep; anything else is no meta. Linear
  in the script: a failed `meta` literal resumes the search where that attempt stopped, so a `meta` inside it is not
  tried again (an unclosed call or literal ends the search).
- Limits: `MAX_STEPS` (500) tasks, to-dos, phases and agent launches each; 256 calls waiting for their result, past which
  they are forgotten.
- Evidence: the agent ids, the hook path (`tests/data/h0-run1.jsonl`), the `Workflow` input and result keys and the
  task-notification records were checked against recorded runs. The `TodoWrite`, `TaskCreate` and `TaskUpdate` tests
  are synthetic: no recorded transcript here uses those tools. Confirmed from the Claude Code 2.1.358 binary only: the
  `Task #N created successfully` result text and `TodoWrite`'s `content`, `status`, `activeForm`; the
  `toolUseResult.task.id` shape and `TaskUpdate`'s result are assumptions until a run is recorded.
  The Agent hook path is tested on `tests/data/h0-run1.jsonl`, whose agent ids equal those `agents.rs` makes; the
  transcript tests build their records in the recorded shape (no fixture file of a transcript yet).
### `crates/haetty-cc/tests/codex_hooks.rs`

Runs the made-up Codex hook payloads in `tests/data/codex-hooks/` (one file per documented event, plus `PostModelRequest-failed.json`) through `codex_step`: each fixture has the common fields, the turn-scoped ones carry `turn_id` and `permission_mode` where documented, each event alone gives its row, and the sequences (prompt, tools, Stop is Done; a failed request then Stop is Error and the next turn is Done; Interrupt waits; SessionEnd clears; a subagent never makes Done; an unknown event and broken JSON keep the state) end where the table says. No real Codex runs.

### `crates/haetty-cc/tests/gitview_cases.rs`

Checks the git views (stage R3's answers to a remote tab) with what a Windows machine and odd names give them:

- names with spaces and Hangul, a rename in the index, CRLF working trees;
- a repository without a commit, a repository git refuses as owned by someone else, no git at all, and a git that does not end.

One test function: it sets `PATH` and git's own variables for this process.
