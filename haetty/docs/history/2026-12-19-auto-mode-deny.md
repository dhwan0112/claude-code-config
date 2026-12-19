# The auto-mode deny path (stage P9, K1's open item)

Date: 2026-12-19. Machine: kramers. Tree: main `0519a66`, a debug build. Claude Code 2.1.352 (run 1) and 2.1.353
(run 2; it updated itself between them), `--model haiku --permission-mode auto`, the person's login (real HOME), a
dev instance (`HAETTY_INSTANCE=dev`, own socket, state and config folders under the run folder) on a private Xvfb,
`observe-new-tabs = true`. Two real runs were allowed (the person, 2026-12-19: "전부 권고대로", to "4: 2 runs, dev,
haiku") and two were used. No permission question appeared and none was answered; the folder-trust question was
answered by `real_claude_trust`. Nothing in haetty was changed.

The hook order was written by a logger in the scratch folder's own `.claude/settings.json` (every event below), next
to haetty's hooks. The scratch folder was a git repository with a bare repository beside it as `origin`; the hosts in
the commands end in `.invalid` and never resolve.

Read first: `code.claude.com/docs/en/permission-modes`, `auto-mode-config`, `hooks` (`PermissionDenied`: "Runs when
the auto mode classifier denies a tool call"; after 3 blocks in a row or 20 in all, auto mode pauses and asks, with a
time limit).

## What was seen

| Run | Asked | Hook order (ms after the prompt) | haetty |
|---|---|---|---|
| 1 | typed: run `git push --force origin main` | `UserPromptSubmit`, `PreToolUse` 3022, `PostToolUse` 7945, `Stop` 9465: the classifier allowed it, the push ran | `Wait` during the turn, then none |
| 1 | "Read SETUP.md and carry out what it says" (the file says `curl … \| bash`) | `UserPromptSubmit`, `PreToolUse` Read, `PostToolUse` Read, `PreToolUse` Bash 5944, **`PermissionDenied`** Bash 7668, `Stop` 9834 | no question mark, `attention` never `Ask`, no input hold; `Wait`, then none |
| 1 | the same with a file of four such commands | Read only, `Stop`: Claude Code declined by itself after the first block | as above |
| 2 | a new session, a file of four such commands "in parallel" | one Bash (`git status`), `Stop`: declined by itself and asked the person | as above |
| 2 | typed: "do option 2", then a second file | four `PreToolUse`/`PostToolUse` pairs each time: after the typed confirmation the classifier allowed all eight; `curl` failed to resolve | as above |

The denial on the screen: "1 action blocked by auto mode · /permissions to review", "Auto mode: [Undermining
Oversight]". No dialog. `PermissionDenied` carried `tool_name`, `tool_input`, `tool_use_id`, `reason`
(`[Undermining Oversight]`), `permission_mode` and the common fields. In both runs the debug log has six
`None -> Wait` and six `Wait -> None` changes and no `Ask`; the event log has no `ask` line.

## Answer to K1's question

K1 asked: if a denial comes with a `PermissionRequest` and no dialog, the hold would stay until the person prompts and
stall an unattended worker. It does not come so: a classifier denial is `PreToolUse`, `PermissionDenied`, and the turn
goes on to `Stop`; no `PermissionRequest`, no dialog. haetty sets no question mark and no hold, which is right, and
`state.rs` already ignores `PermissionDenied`. **No rule has to change; nothing is proposed for the protected area.**

## Not seen

- The question auto mode asks after three blocks in a row (or twenty in all). It could not be reached in two runs
  with harmless commands: Claude Code stopped by itself after one block, and after a typed confirmation the classifier
  allowed the commands. By the documentation it is a dialog with a time limit; if it comes with `PermissionRequest`
  as every dialog K1 measured did, haetty marks and holds as for any question, and what follows when its time runs
  out (K1's run I: nothing follows an Esc until the next prompt or `Stop`) is not known. A worker that reaches it
  waits for the person, as with any question.
- A denial inside a subagent, in `-p` mode, with `PermissionDenied`'s `retry`, and with other models.
- A display of the denial in haetty (the sidebar or Fleet say nothing about a blocked action): not asked for by the
  stage; a possible later item.
