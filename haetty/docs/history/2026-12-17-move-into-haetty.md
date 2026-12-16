# Moving haetty's development into haetty (2026-12-17)

Asked by the person on 2026-12-17 ("그렇게 해", to the offer to write this procedure): once `haetty-v0.10.0` is on
GitHub, the sessions that develop haetty are run and managed inside the stable haetty on kramers, as
[SELF-HOSTING.md](../SELF-HOSTING.md) describes. Until now the developing session has run outside haetty, as a
Claude Code remote session. This is the procedure; nothing here was run when it was written.

## 0. Before

- `haetty-v0.10.0` is pushed (`git ls-remote --tags origin haetty-v0.10.0` prints it) and its release is published.
- Nothing heavy runs: `cd ~/projects/claude-code-config/haetty && tools/heavy.sh --status`.

## 1. Install 0.10.0 as stable on kramers

Who installs (CLAUDE.md, RULES #17): the person; or a session, only after the strict check (the manifest's minisign
signature, the asset's sha256, the release commit's tests, both soaks) and the person's short confirmation for that
replacement.

The person, in a terminal on kramers:

```
cd ~/projects/claude-code-config/haetty
tools/install-stable.sh --list
tools/install-stable.sh haetty-v0.10.0
~/.local/bin/haetty --version
```

`install-stable.sh` builds the tag in its own worktree (dist profile, about 15 min), installs it read-only beside
the older versions and makes it active. The last line must say `haetty 0.10.0 (commit 04b1b9b…, instance stable)`.

Or the in-app update: in the installed haetty, the settings panel offers 0.10.0 once the release is published;
installing it there is the same install, done by the person.

A stable haetty that is open keeps running 0.9.0 (windows and daemon) until every one of its windows is closed and
its daemon has ended. Protocol 29 and 27 refuse each other, so close all stable windows, then start haetty again.
Rollback: `tools/install-stable.sh --activate 0.9.0-4abb43c82562`, close the windows, start again.

## 2. Move the developing sessions into a stable tab

A Claude Code session is files; it does not depend on where it ran.

1. Let the session that runs outside haetty reach a stop: nothing heavy running, its stage committed or its state
   written into `docs/HANDOFF.md` and `docs/waiting-for-person.md`.
2. Open the stable haetty (0.10.0). In a tab:

   ```
   cd ~/projects/claude-code-config/haetty
   claude
   ```

   The first time in this folder Claude Code asks whether it trusts the folder: **the person answers** (question 1
   of the list in §4). Then say "next stage": the session reads CLAUDE.md, HANDOFF and OPERATING and goes on from
   there. To continue the old conversation instead of a new one: `claude --resume` and pick it.
3. From then on the outside session is not used for haetty; two sessions never work in one checkout (RULES #21).
4. A changed build is tried only in a `[dev]` window started from a stable tab: `tools/dev-run.sh` in the stage
   worktree. No command goes to the stable instance from a session.

## 3. The coordinating session's first stage with workers

In the stable tab's session (the coordinator), for the first stage after the move:

1. `tools/heavy.sh --label start -- tools/stage/stage.sh start NAME "remaining work"`, then work in
   `~/projects/claude-code-config-wt/NAME/haetty`.
2. For each piece, a brief file inside the stage worktree (everything the worker must read is in its worktree or in
   the brief), then:

   ```
   cd ~/projects/claude-code-config-wt/NAME/haetty
   haetty task new --title "NAME: piece 1" --brief target/briefs/piece-1.md
   haetty workers
   ```

   The worker starts detached. The coordinator tells the person in one line which task waits to be opened.
3. **The person** clicks the worker's line in the sidebar's Workers; Claude Code asks the folder-trust question for
   the worker's new worktree and the person answers it (question 2 in §4). Only then is the task submitted.
4. The coordinator waits, never polls:

   ```
   haetty wait worker any --until verified,blocked,needs_review,asks --timeout 1800
   haetty workers
   haetty status --json
   ```

5. Between sessions: `haetty send t3 "text"` queues a message for a worker (delivered after its turn ends, never
   while it waits for a permission question); a worker asks with `haetty ask "question"`, which goes to the
   coordinator, and the coordinator answers with `haetty send t3 "answer"`.
6. One worker at a time is merged: rebase its branch on the stage branch, fast-forward, gate
   (`tools/stage/c.sh`); its worktree is removed with the palette's "Remove a task's worktree". Then
   `tools/stage/stage.sh finish`.

## 4. Where the person must answer

Nobody and nothing else answers these (CLAUDE.md, "Permission questions"):

1. The folder-trust question of the coordinator's first `claude` in `~/projects/claude-code-config/haetty`.
2. The folder-trust question of every new worker, once for each new worktree, after the person opens the worker
   from Workers. A worker nobody opened does not start its task.
3. Every permission question of the coordinator or a worker: the worker shows `? tN … · asks` in Workers and the tab
   is marked; a key the person presses in that tab is the only answer. Messages are held meanwhile.
4. A worker's `haetty ask` addressed to the person (no coordinator set, or `--to` the person): Enter on its Workers
   line, then the answer.
5. The confirmation for a session's replacement of the stable binary, each time, and the in-app update's install.
6. Tags, signing and publishing a release.

## If stable haetty does not work

Open GNOME Terminal, run `ccx`, and in a tab `cd ~/projects/claude-code-config/haetty && claude --resume`
(SELF-HOSTING, "When stable haetty does not work"). Roll back from there as in §1.

## Not verified

- None of the commands above was run for this move. The `task new`, `wait worker`, `send` and `ask` forms are the
  README's ("From a coordinating session"); PM's real use (2026-11-19) and P2b tried them on 0.4.x, not on 0.10.0.
- Whether `claude --resume` lists a conversation that began as a remote session was not tried.
