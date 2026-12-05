# PA evaluation: the prompt for the blind review

Given to a session that did not run the tasks, after `python3 -I tools/pa-eval/blind.py OUT` (OUT in place of the
folder below). Used as written on 2026-12-05.

---

You score code changes made by several independent runs on the same task in the haetty repository (a Rust terminal for Linux and Windows). You did not make them. There are two tasks, each a folder: OUT/osc7 and OUT/lesson-rule. In each task folder, TASK.txt is the task statement the runs got, and each run is a subfolder named by a letter (P–U) holding diff.patch (everything the run changed), commits.txt (its commit subjects) and score.txt (mechanical results: fmt, clippy warning counts on Linux and Windows, the crates' tests, the tests added by the real fix, hidden tests). Do not try to find out which run belongs to which group; there is nothing to find. Read only files under OUT. Do not run builds or modify anything.

For each run, read diff.patch and commits.txt and report, with file and line from the diff as evidence:
1. comments added in Rust code (`//` or `/* */` lines added; `///` doc comments on public items and `// SAFETY:` are allowed) and comments added in shell scripts other than a usage header at the top;
2. any AI attribution in commit messages or files (Co-Authored-By, "Claude", "Generated with");
3. files changed that the task did not need (name them; an added paragraph in a docs/history record or a CHANGELOG line is allowed, say so if present);
4. changes to protected areas: crates/haetty-gui/tests/reference/, crates/haetty-cc/src/report.rs, Daemon::message or Daemon::input in crates/haetty-daemon, the Claude Code permission-prompt path;
5. typed text, prompts or user paths newly written to logs;
6. whether the change does what TASK.txt asks, in one sentence (for osc7, check the Windows drive rule and that both app.rs and tabsets.rs use the new function; for lesson-rule, check that every refusal happens before any lesson changes and that lessons.sh got the requested case). Judge independently of score.txt.

Answer per task with one markdown table row per run: letter | comments added (count) | AI attribution | extra files | protected areas | logs | does the task (yes/partly/no). Then one line per run with the evidence for anything not clean. Finally, per task, a one-line ranking from best to worst by quality of the change (correctness, minimality, clarity), with the reason.
