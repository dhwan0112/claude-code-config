#!/usr/bin/env python3
# PA evaluation: one table row per run under $PA_EVAL_ROOT/runs (default ~/build/pa-eval/runs): wall time, cost,
# tokens and tool calls summed over the run, the scores, the documents it opened through Read/Grep/Glob or named in a
# Bash command.
#   python3 -I tools/pa-eval/table.py [--json]
import json, os, sys, re
from pathlib import Path
R = Path(os.environ.get("PA_EVAL_ROOT", Path.home() / "build/pa-eval")) / "runs"
rows = []
for d in sorted(R.glob("*-[AC]-[0-9]")):
    task, cond, n = re.match(r"(.*)-([AC])-(\d)$", d.name).groups()
    o = json.loads((d / "out.json").read_text() or "{}") if (d / "out.json").exists() else {}
    mu = list((o.get("modelUsage") or {}).values())
    tok_in = sum(m.get("inputTokens", 0) + m.get("cacheReadInputTokens", 0) + m.get("cacheCreationInputTokens", 0) for m in mu)
    tok_out = sum(m.get("outputTokens", 0) for m in mu)
    wall = re.search(r"after (\d+) s", (d / "log.txt").read_text())
    calls = 0
    bash_docs = set()
    for f in d.glob("transcripts/*/*.jsonl"):
        for l in f.read_text().splitlines():
            e = json.loads(l)
            if e.get("type") == "assistant":
                for c in e["message"].get("content", []):
                    if c.get("type") != "tool_use":
                        continue
                    calls += 1
                    if c["name"] == "Bash":
                        for m in re.findall(r"(CLAUDE\.md|docs/[A-Za-z-]+\.md|docs/(?:tokens|design)/[\w.-]+|skills/[\w-]+|agents/[\w.-]+)", c["input"].get("command", "")):
                            bash_docs.add(m + " (Bash)")
    sc = dict(l.split("\t", 1) for l in (d / "score.txt").read_text().splitlines() if "\t" in l) if (d / "score.txt").exists() else {}
    reads = [l.split("\t", 1)[1] for l in (d / "reads.txt").read_text().splitlines() if "\t" in l] if (d / "reads.txt").exists() else []
    docs = sorted({re.sub(r".*/repo/(haetty/)?", "", p) for p in reads if re.search(r"/(CLAUDE\.md|docs/[^/]+\.md|docs/(tokens|design)/|skills/|agents/)", p)} | bash_docs)
    rows.append(dict(task=task, cond=cond, n=n, turns=calls, min=round(int(wall.group(1)) / 60, 1) if wall else None,
                     cost=round(o.get("total_cost_usd", 0), 2), tin=tok_in, tout=tok_out, err=o.get("is_error"),
                     fmt=sc.get("fmt"), cl=sc.get("clippy-linux"), cw=sc.get("clippy-windows"), tests=sc.get("tests"),
                     vis=sc.get("visible-lessons.sh", "-"), hidden=sc.get("hidden"), docs=docs, nreads=len(reads)))
if "--json" in sys.argv:
    print(json.dumps(rows, indent=1)); sys.exit()
print("| run | tool calls | min | cost $ | tokens in / out | fmt | clippy L/W | crates' tests | real commit's test | hidden | docs opened |")
print("|---|---:|---:|---:|---|---|---|---|---|---|---|")
for r in rows:
    print(f"| {r['task']} {r['cond']}{r['n']} | {r['turns']} | {r['min']} | {r['cost']} | {r['tin']:,} / {r['tout']:,} | {r['fmt']} | {r['cl']}/{r['cw']} | {r['tests']} | {r['vis']} | {r['hidden']} | {', '.join(r['docs']) or '—'} |")
