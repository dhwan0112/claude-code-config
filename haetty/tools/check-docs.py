#!/usr/bin/env python3

import re
import sys
from pathlib import Path

HANDOFF_MAX_LINES = 399
CLAUDE_MAX = 6600
ALWAYS_MAX = 24000
ROOT = Path(__file__).resolve().parent.parent
POINTED = ["docs/OPERATING.md", "docs/RULES.md", "docs/dev-commands.md", "docs/SELF-HOSTING.md", "docs/NORTH-STAR.md",
           "docs/DESIGN.md", "docs/CONNECT.md", "docs/pitfalls.md"]
PATH_RE = re.compile(r"`((?:\.\./)?(?:docs|tools|scripts|crates|skills|agents|assets)/[A-Za-z0-9_./-]*\.[a-z0-9]+)`")
LINK_RE = re.compile(r"\]\(([^)#\s]+)(?:#[^)]*)?\)")


RULES = "docs/RULES.md"
CELL_RE = re.compile(r"(?<!\\)\|")
COUNT_RE = re.compile(r"^Rows whose enforcement is `none`.*: (\d+) of (\d+)\.$", re.M)


def rules_count(text):
    rows = [CELL_RE.split(line) for line in text.splitlines() if line.startswith("|")]
    rows = [r for r in rows if len(r) >= 5 and r[1].strip().isdecimal()]
    want = (sum(r[3].strip().startswith("`none`") for r in rows), len(rows))
    m = COUNT_RE.search(text)
    if not m:
        return [f"{RULES} has no line \"Rows whose enforcement is `none` ...: N of M.\""]
    if (int(m[1]), int(m[2])) != want:
        return [f"{RULES} says {m[1]} of {m[2]} at its end, but its rows give {want[0]} of {want[1]}"]
    return []


def always_read(claude):
    m = re.search(r"^## Always read\n(.*?)(?=^## )", claude, re.S | re.M)
    if not m:
        return None
    return sorted(set(re.findall(r"`(docs/[A-Za-z0-9_./-]+\.md)`", m.group(1))))


def exists(base, p):
    p = p.rstrip(".,;:")
    for d in (base, ROOT, ROOT.parent):
        if (d / p).exists():
            return True
    return False


def dangling(rel):
    f = ROOT / rel
    text = f.read_text(encoding="utf-8")
    out = []
    for n, line in enumerate(text.splitlines(), 1):
        for p in LINK_RE.findall(line):
            if "://" in p or p.startswith("mailto:"):
                continue
            if not exists(f.parent, p):
                out.append(f"{rel}:{n}: link to {p}, which does not exist")
        for p in PATH_RE.findall(line):
            if any(c in p for c in "*{<") or p.endswith("/"):
                continue
            if not exists(f.parent, p):
                out.append(f"{rel}:{n}: `{p}` does not exist")
    return out


def main(argv):
    if argv[1:] == ["--rules-count"]:
        errors = rules_count(sys.stdin.buffer.read().decode("utf-8"))
        for e in errors:
            print(e)
        return 1 if errors else 0
    claude_path = ROOT / "CLAUDE.md"
    claude = claude_path.read_text(encoding="utf-8")
    always = always_read(claude)
    errors = []
    if always is None:
        errors.append("CLAUDE.md has no heading \"## Always read\" (the files every session reads)")
        always = []
    handoff = (ROOT / "docs/HANDOFF.md").read_text(encoding="utf-8").count("\n")
    if handoff > HANDOFF_MAX_LINES:
        errors.append(f"docs/HANDOFF.md has {handoff} lines (at most {HANDOFF_MAX_LINES}): move finished work to its record in docs/history/")
    size = len(claude.encode())
    if size > CLAUDE_MAX:
        errors.append(f"CLAUDE.md is {size} bytes (at most {CLAUDE_MAX}): what a check enforces goes into docs/RULES.md, not CLAUDE.md")
    total = size + sum((ROOT / p).stat().st_size for p in always if (ROOT / p).exists())
    if total > ALWAYS_MAX:
        errors.append(f"what every session reads (CLAUDE.md + {', '.join(always)}) is {total} bytes (at most {ALWAYS_MAX})")
    for p in always:
        if not (ROOT / p).exists():
            errors.append(f"CLAUDE.md \"Always read\" names {p}, which does not exist")
    for rel in ["CLAUDE.md", *always, *POINTED]:
        if (ROOT / rel).exists():
            errors.extend(dangling(rel))
    if (ROOT / RULES).exists():
        errors.extend(rules_count((ROOT / RULES).read_text(encoding="utf-8")))
    if "--list" in argv:
        print(f"always read: CLAUDE.md {size} B + {' + '.join(f'{p} {(ROOT / p).stat().st_size} B' for p in always)} = {total} B (~{total // 4} tokens)")
    for e in errors:
        print(e)
    print(f"docs: HANDOFF {handoff} lines, CLAUDE.md {size} B, always read {total} B, {len(errors)} problem(s)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
