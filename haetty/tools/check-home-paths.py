#!/usr/bin/env python3

from collections import Counter
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent

ALLOW = {
    "Public",
    "Default",
    "Default User",
    "All Users",
    "USER",
    "USERNAME",
    "you",
    "me",
    "u",
    "u2",
    "U",
    "a",
    "p",
    "x",
    "KIMTES~1",
    "someone",
    "user",
    "meow",
    "O'Neil",
    "O''Neil",
    "AXOLOTL_REPO",
}

EXISTING = {
    ("crates/haetty-gui/src/reftest.rs", "kim"): 11,
    ("crates/haetty-gui/src/remote_install.rs", "kim"): 1,
    ("crates/haetty-gui/src/transfer.rs", "Kim"): 2,
    ("crates/haetty-gui/src/transfer.rs", "kim"): 10,
    ("crates/haetty-gui/src/transferview.rs", "kim"): 2,
    ("docs/design/25-layout-git-strip-panel.md", "kim"): 1,
    ("docs/design/30-devices-and-transfers.md", "kim"): 1,
    ("docs/history/2026-11-19-pm.md", "kim"): 3,
    ("docs/history/2026-11-20-pi.md", "kim"): 2,
    ("docs/history/2026-11-21-px.md", "kim"): 3,
    ("docs/history/2026-11-22-pd.md", "kim"): 3,
    ("docs/history/2026-12-03-p5.md", "kim"): 1,
    ("docs/history/2026-12-14-rel10.md", "kim"): 3,
    ("docs/history/2026-12-24-mw1.md", "kim"): 1,
    ("docs/history/2026-12-25-ly.md", "kim"): 1,
    ("docs/history/2026-12-25-rel122.md", "kim"): 1,
    ("docs/history/2026-12-25-rel122.md", "kim-tasks"): 1,
    ("docs/history/2026-12-27-dv.md", "kim"): 2,
}

SEP = r"(?:\\\\\\\\|\\\\|\\|/)"
END = r"(?=/|[\\\'\"`\s,;):]|$)"
PAT = re.compile(
    rf"(?:[A-Za-z]:{SEP}|/mnt/[a-z]/)[Uu]sers{SEP}(All Users|Default User|[A-Za-z0-9][A-Za-z0-9._'~-]*)"
    rf"|(?<![A-Za-z0-9_:$\\/.-])/Users/(All Users|Default User|[A-Za-z0-9][A-Za-z0-9._'~-]*){END}"
    rf"|(?<![A-Za-z0-9])[A-Za-z]--[Uu]sers-([A-Za-z0-9][A-Za-z0-9._'~]*?)(?=-|[\\/\'\"`\s,;):]|$)"
    rf"|(?<![A-Za-z0-9])[A-Za-z]:[Uu]sers([A-Za-z0-9][A-Za-z0-9._'~-]*?)AppData"
    rf"|(?<![A-Za-z0-9_${{}}-])/home/([A-Za-z0-9][A-Za-z0-9._'~-]*){END}"
)


def runtime_names():
    raw = (
        Path.home().name,
        os.environ.get("USER", ""),
        os.environ.get("USERNAME", ""),
    )
    return {n.strip() for n in raw if len(n.strip()) >= 2} - ALLOW - {"root", "home"}


def runtime_pattern(names):
    if not names:
        return None
    alt = "|".join(re.escape(n) for n in sorted(names, key=len, reverse=True))
    return re.compile(
        rf"(?:[A-Za-z]:{SEP}|/mnt/[a-z]/)[Uu]sers{SEP}({alt}){END}"
        rf"|(?<![A-Za-z0-9_:$\\/.-])/Users/({alt}){END}"
        rf"|(?<![A-Za-z0-9])[A-Za-z]--[Uu]sers-({alt})(?=-|[\\/\'\"`\s,;):]|$)"
        rf"|(?<![A-Za-z0-9])[A-Za-z]:[Uu]sers({alt})AppData"
        rf"|(?<![A-Za-z0-9_${{}}-])/home/({alt}){END}"
    )


def tracked_files():
    proc = subprocess.run(
        ["git", "-C", str(ROOT), "rev-parse", "--show-toplevel"],
        capture_output=True,
        text=True,
    )
    base = Path(proc.stdout.strip()) if proc.returncode == 0 and proc.stdout.strip() else ROOT
    listed = subprocess.run(
        ["git", "-C", str(base), "ls-files", "-z"],
        capture_output=True,
        check=True,
    )
    out = []
    for item in listed.stdout.split(b"\x00"):
        if item:
            p = base / item.decode("utf-8", errors="surrogateescape")
            out.append((p, label_for(p, item.decode("utf-8", errors="replace"))))
    return out


def label_for(path, fallback):
    try:
        return path.resolve().relative_to(ROOT).as_posix()
    except ValueError:
        return fallback


def target_files(args):
    cwd = Path.cwd()
    out = []
    for arg in args:
        p = Path(arg) if Path(arg).is_absolute() else cwd / arg
        if p.is_dir() and not p.is_symlink():
            for sub in sorted(p.rglob("*")):
                if sub.is_file() and not sub.is_symlink():
                    out.append((sub, label_for(sub, sub.as_posix())))
        else:
            out.append((p, label_for(p, arg)))
    return out


def scan_file(path, rel, dyn_pat, own_lower):
    if not path.is_file() or path.is_symlink():
        return []
    raw = path.read_bytes()
    if b"\x00" in raw:
        return []
    text = raw.decode("utf-8", errors="replace")
    seen = Counter()
    problems = []
    for lineno, line in enumerate(text.splitlines(), 1):
        hits = []
        for m in PAT.finditer(line):
            name = next(g for g in m.groups() if g is not None)
            if name not in ALLOW:
                hits.append((m.start(), name, m.group(0)))
        if dyn_pat is not None:
            spans = {pos for pos, _, _ in hits}
            for m in dyn_pat.finditer(line):
                if m.start() not in spans:
                    name = next(g for g in m.groups() if g is not None)
                    hits.append((m.start(), name, m.group(0)))
        for _, name, snippet in sorted(hits):
            seen[name] += 1
            if seen[name] > EXISTING.get((rel, name), 0):
                if name.lower() in own_lower:
                    problems.append(f"{rel}:{lineno}: home path with this machine's account name")
                else:
                    problems.append(f"{rel}:{lineno}: home path with account name '{name}': {snippet}")
    return problems


def main(argv):
    args = list(argv[1:])
    explicit = False
    if "--" in args:
        idx = args.index("--")
        opts, paths = args[:idx], args[idx + 1 :]
        explicit = True
    else:
        opts = [a for a in args if a.startswith("-")]
        paths = [a for a in args if not a.startswith("-")]
        explicit = bool(paths)
    if opts:
        print(f"usage: {argv[0]} [-- FILE...]", file=sys.stderr)
        return 2
    targets = target_files(paths) if explicit else tracked_files()
    names = runtime_names()
    own_lower = {n.lower() for n in names}
    dyn_pat = runtime_pattern(names)
    problems = []
    checked = 0
    for path, rel in targets:
        if path.is_file() and not path.is_symlink():
            checked += 1
            problems.extend(scan_file(path, rel, dyn_pat, own_lower))
    for line in problems[:50]:
        print(line)
    if len(problems) > 50:
        print(f"... and {len(problems) - 50} more")
    if problems:
        print(
            f"home paths: {len(problems)} problem(s) in {checked} file(s): "
            "replace literal account names with ~, $HOME, %USERPROFILE%, or <user>"
        )
        return 1
    print(f"home paths: 0 in {checked} file(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
