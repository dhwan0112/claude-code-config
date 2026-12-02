# usage: python3 -I fake-transcripts.py PROJECTS-DIR COUNT BIG-MB BASE
# Fake Claude Code transcripts for the session browser (stage P4): COUNT conversations over five projects, each with a
# generated title, a first prompt, assistant responses with usage and a few subagents; plus one of BIG-MB megabytes,
# one with broken lines, one in progress (its last line unfinished), one without any name, one named with /rename
# and one with an Edit result.
# The conversations ran in BASE/alpha … BASE/epsilon and BASE/big. Ids are fixed (uuid5 of the index) so a run can
# name them; the big one's id is printed.
import json
import os
import sys
import uuid

root, count, big_mb, base = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
NS = uuid.UUID("6f0c2a5e-0000-4000-8000-000000000000")


def cid(i):
    return str(uuid.uuid5(NS, str(i)))


def ts(i, k):
    return "2026-11-%02dT%02d:%02d:%02d.000Z" % (1 + i % 28, (i // 28) % 24, k // 60 % 60, k % 60)


def rec(kind, i, k, cwd, **more):
    r = {"type": kind, "timestamp": ts(i, k), "sessionId": cid(i), "cwd": cwd, "gitBranch": "main", "isSidechain": False}
    r.update(more)
    return json.dumps(r)


def conversation(i, cwd, title=True, prompt=True, responses=6):
    lines = [json.dumps({"type": "mode", "mode": "normal", "sessionId": cid(i)})]
    if prompt:
        lines.append(rec("user", i, 0, cwd, message={"role": "user", "content": "task %d: make the parser faster" % i}))
    for k in range(responses):
        lines.append(
            rec(
                "assistant",
                i,
                k + 1,
                cwd,
                message={
                    "id": "msg_%d_%d" % (i, k),
                    "model": "claude-sonnet-5-5" if i % 3 else "claude-opus-5-5",
                    "usage": {"input_tokens": 10, "output_tokens": 100, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 890},
                },
            )
        )
    if title:
        lines.append(json.dumps({"type": "ai-title", "aiTitle": "Conversation %d" % i, "sessionId": cid(i)}))
    return lines


def write(i, project, lines, tail=""):
    d = os.path.join(root, project)
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, cid(i) + ".jsonl"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n" + tail)


projects = [base + "/" + n for n in ("alpha", "beta", "gamma", "delta", "epsilon")]
for i in range(count):
    cwd = projects[i % len(projects)]
    key = "".join(c if c.isalnum() else "-" for c in cwd)
    lines = conversation(i, cwd)
    tail = ""
    if i == 1:
        lines.insert(2, "{broken")
        lines.insert(4, '{"type":"user", "message":')
    if i == 2:
        tail = '{"type":"custom-title","customTitle":"unfinis'
    if i == 3:
        lines = conversation(i, cwd, title=False, prompt=False)
    if i == 4:
        lines.append(json.dumps({"type": "custom-title", "customTitle": "Renamed by /rename", "sessionId": cid(i)}))
    if i == 6:
        edit = {"filePath": cwd + "/a.py", "originalFile": "a = 1\nb = 2\n", "oldString": "a = 1", "newString": "a = 3", "replaceAll": False}
        lines.append(rec("user", i, 50, cwd, toolUseResult=edit, message={"content": [{"type": "tool_result", "content": "ok"}]}))
    if i % 50 == 5:
        sub = os.path.join(root, key, cid(i), "subagents")
        os.makedirs(sub, exist_ok=True)
        for a in range(2):
            open(os.path.join(sub, "agent-a%d.jsonl" % a), "w").write("{}\n")
            open(os.path.join(sub, "agent-a%d.meta.json" % a), "w").write('{"agentType":"Explore"}')
    write(i, key, lines, tail)

if big_mb > 0:
    i = count
    cwd = base + "/big"
    lines = conversation(i, cwd, responses=0)
    pad = "x" * 8000
    key = "".join(c if c.isalnum() else "-" for c in cwd)
    os.makedirs(os.path.join(root, key), exist_ok=True)
    with open(os.path.join(root, key, cid(i) + ".jsonl"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
        size, k = 0, 0
        while size < big_mb * 1024 * 1024:
            k += 1
            a = rec("assistant", i, k % 3600, cwd, message={"id": "big_%d" % k, "model": "claude-opus-5-5", "usage": {"input_tokens": 1, "output_tokens": 1}})
            b = rec("user", i, k % 3600, cwd, toolUseResult={}, message={"content": [{"type": "tool_result", "content": pad}]})
            f.write(a + "\n" + b + "\n")
            size += len(a) + len(b) + 2
    print(cid(i))
