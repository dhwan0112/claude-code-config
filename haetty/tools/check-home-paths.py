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
    "NAME",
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
    "username",
    "name",
    "runner",
    "ubuntu",
    "example",
    "meow",
    "O'Neil",
    "O''Neil",
    "AXOLOTL_REPO",
    "새 이름",
}
ALLOW_CI = {"all users", "default user"}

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

WEB_EXTS = (
    ".html",
    ".htm",
    ".json",
    ".js",
    ".css",
    ".png",
    ".svg",
    ".xml",
    ".ico",
    ".php",
)

SEP = r"(?:\\\\\\\\|\\\\|\\|/)"
USERS = r"[Uu][Ss][Ee][Rr][Ss]"
HOME_W = r"[Hh][Oo][Mm][Ee]"
TOKEN = r"(?:새 이름|[Oo]'{1,2}Neil|(?:_+[^\W_]|[^\W_])(?:\w|[.~-])*)"
SLUG_TOKEN = r"(?:(?:_+[^\W_]|[^\W_])(?:\w|[.~])*)"
END = r"(?=/|[\\\'\"`\s,;):\]>|*?&#!}@=%$\u2026]|$)"
SLUG_END = r"(?=-|[\\/\'\"`\s,;):\]>|*?&#!}@=%$\u2026]|$)"
DYN_END = r"(?![^\W_])"
LINUX_HOME_PRE = (
    r"(?:(?<=^-[A-Za-z])|(?<=[\s\'\"`=:(\[,-]-[A-Za-z])"
    r"|(?<=^-isystem)|(?<=[\s\'\"`=:(\[,-]-isystem)"
    r"|(?<=:-)|(?<=/var)|(?<![A-Za-z0-9_${}-]))"
)

WIN_PAT = re.compile(
    rf"(?:[A-Za-z]:{SEP}|/(?:[Mm][Nn][Tt]|[Cc][Yy][Gg][Dd][Rr][Ii][Vv][Ee])/[A-Za-z]/|(?<![A-Za-z0-9_./-])/[A-Za-z]/){USERS}{SEP}([Aa]ll [Uu]sers|[Dd]efault [Uu]ser|{TOKEN}){END}"
    rf"|(?:file://(?:localhost)?|(?<![A-Za-z0-9_:$\\/.-]))/{USERS}/([Aa]ll [Uu]sers|[Dd]efault [Uu]ser|{TOKEN}){END}"
    rf"|(?<![A-Za-z0-9])[A-Za-z]--{USERS}-({SLUG_TOKEN}){SLUG_END}"
    rf"|(?<![A-Za-z0-9])[A-Za-z]:{USERS}({TOKEN}?)AppData"
)

LINUX_PAT = re.compile(
    rf"(?:\\\\\\\\|//|\\\\)[Ww][Ss][Ll](?:\.[Ll][Oo][Cc][Aa][Ll][Hh][Oo][Ss][Tt]|\$){SEP}[^\\/\s\'\"`]+{SEP}{HOME_W}{SEP}({TOKEN}){END}"
    rf"|(?:[Ss][Ff][Tt][Pp]|[Ss][Ss][Hh]|[Ss][Cc][Pp])://[^\\/\s\'\"`]+(?:/var)?/home/({TOKEN}){END}"
    rf"|(?:(?<=^)|(?<=[\s\'\"`=/\\:(]))-home-({SLUG_TOKEN})(?=-)"
    rf"|{LINUX_HOME_PRE}/home/({TOKEN}){END}"
)


def runtime_names():
    raw = (
        Path.home().name,
        os.environ.get("USER", ""),
        os.environ.get("USERNAME", ""),
    )
    return {
        n.strip()
        for n in raw
        if len(n.strip()) >= 2 and n.strip() not in ALLOW and n.strip().lower() not in ALLOW_CI
    } - {"root", "home"}


def runtime_patterns(names):
    if not names:
        return None, None
    alt = "|".join(re.escape(n) for n in sorted(names, key=len, reverse=True))
    win_dyn = re.compile(
        rf"(?:[A-Za-z]:{SEP}|/(?:[Mm][Nn][Tt]|[Cc][Yy][Gg][Dd][Rr][Ii][Vv][Ee])/[A-Za-z]/|(?<![A-Za-z0-9_./-])/[A-Za-z]/){USERS}{SEP}({alt}){DYN_END}"
        rf"|(?:file://(?:localhost)?|(?<![A-Za-z0-9_:$\\/.-]))/{USERS}/({alt}){DYN_END}"
        rf"|(?<![A-Za-z0-9])[A-Za-z]--{USERS}-({alt}){DYN_END}"
        rf"|(?<![A-Za-z0-9])[A-Za-z]:{USERS}({alt})AppData"
    )
    lin_dyn = re.compile(
        rf"(?:\\\\\\\\|//|\\\\)[Ww][Ss][Ll](?:\.[Ll][Oo][Cc][Aa][Ll][Hh][Oo][Ss][Tt]|\$){SEP}[^\\/\s\'\"`]+{SEP}{HOME_W}{SEP}({alt}){DYN_END}"
        rf"|(?:[Ss][Ff][Tt][Pp]|[Ss][Ss][Hh]|[Ss][Cc][Pp])://[^\\/\s\'\"`]+(?:/var)?/home/({alt}){DYN_END}"
        rf"|(?:(?<=^)|(?<=[\s\'\"`=/\\:(]))-home-({alt}){DYN_END}"
        rf"|{LINUX_HOME_PRE}/home/({alt}){DYN_END}"
    )
    return win_dyn, lin_dyn


def is_allowed(name):
    return name in ALLOW or name.lower() in ALLOW_CI


def is_web_route(line, match, name):
    after = line[match.end() : match.end() + 1]
    if after not in ("/", "\\") and name.lower().endswith(WEB_EXTS):
        return True
    return False


def rel_inside(path, base):
    try:
        return path.resolve().relative_to(base.resolve()).as_posix()
    except ValueError:
        return None


def tracked_files():
    proc = subprocess.run(
        ["git", "-C", str(ROOT), "rev-parse", "--show-toplevel"],
        capture_output=True,
        text=True,
    )
    if proc.returncode == 0 and proc.stdout.strip():
        base = Path(proc.stdout.strip())
        listed = subprocess.run(
            ["git", "-C", str(base), "ls-files", "-z"],
            capture_output=True,
            check=True,
        )
        out = []
        for item in listed.stdout.split(b"\x00"):
            if item:
                p = base / item.decode("utf-8", errors="surrogateescape")
                rel = rel_inside(p, ROOT) or item.decode("utf-8", errors="replace")
                out.append((p, rel, rel))
        return out
    out = []
    for sub in sorted(ROOT.rglob("*")):
        if not sub.is_file() or sub.is_symlink():
            continue
        rel = rel_inside(sub, ROOT) or sub.as_posix()
        parts = rel.split("/")
        if ".git" in parts or any(seg.startswith("target") for seg in parts):
            continue
        out.append((sub, rel, rel))
    return out


def target_files(args):
    cwd = Path.cwd()
    out = []
    for arg in args:
        raw = Path(arg)
        p = raw if raw.is_absolute() else cwd / raw
        if p.is_dir() and not p.is_symlink():
            for sub in sorted(p.rglob("*")):
                if sub.is_file() and not sub.is_symlink():
                    in_root = rel_inside(sub, ROOT)
                    in_cwd = rel_inside(sub, cwd)
                    in_dir = rel_inside(sub, p) or sub.name
                    parts = in_dir.split("/")
                    if ".git" in parts or any(seg.startswith("target") for seg in parts):
                        continue
                    rel = in_root or in_cwd or sub.as_posix()
                    check_rel = in_root or in_cwd or in_dir
                    out.append((sub, rel, check_rel))
        else:
            in_root = rel_inside(p, ROOT)
            in_cwd = rel_inside(p, cwd)
            rel = in_root or in_cwd or arg
            check_rel = in_root or in_cwd or (arg if not raw.is_absolute() else p.name)
            out.append((p, rel, check_rel))
    return out


def decode_text(raw):
    if raw.startswith((b"\xff\xfe", b"\xfe\xff")):
        return raw.decode("utf-16", errors="replace")
    if b"\x00" in raw:
        if len(raw) >= 4 and len(raw) % 2 == 0:
            even_zeros = raw[0::2].count(0)
            odd_zeros = raw[1::2].count(0)
            half = len(raw) // 2
            if odd_zeros * 4 >= half * 3 or (odd_zeros >= 3 and odd_zeros > even_zeros * 8):
                return raw.decode("utf-16-le", errors="replace")
            if even_zeros * 4 >= half * 3 or (even_zeros >= 3 and even_zeros > odd_zeros * 8):
                return raw.decode("utf-16-be", errors="replace")
        return None
    return raw.decode("utf-8", errors="replace")


def first_group(match):
    for idx, val in enumerate(match.groups(), 1):
        if val is not None:
            return idx, val
    return 0, ""


def collect_line_hits(line, dyn_pats):
    hits = []
    spans = set()
    for kind, pat in (("Windows", WIN_PAT), ("Linux", LINUX_PAT)):
        for m in pat.finditer(line):
            gi, raw_name = first_group(m)
            name = raw_name.rstrip(".")
            if not name or is_allowed(name):
                if name:
                    spans.add(m.start())
                continue
            if kind == "Linux" and is_web_route(line, m, name):
                spans.add(m.start())
                continue
            spans.add(m.start())
            s, e = m.span(gi)
            e -= len(raw_name) - len(name)
            hits.append((m.start(), kind, name, (s, e)))
    win_dyn, lin_dyn = dyn_pats
    for kind, pat in (("Windows", win_dyn), ("Linux", lin_dyn)):
        if pat is None:
            continue
        for m in pat.finditer(line):
            if m.start() in spans:
                continue
            gi, raw_name = first_group(m)
            name = raw_name.rstrip(".")
            if not name:
                continue
            spans.add(m.start())
            s, e = m.span(gi)
            e -= len(raw_name) - len(name)
            hits.append((m.start(), kind, name, (s, e)))
    return sorted(hits)


def mask_text(text, hits):
    if not hits:
        return text
    spans = sorted({span for _, _, _, span in hits}, reverse=True)
    out = text
    prev_start = len(text) + 1
    for s, e in spans:
        if e <= prev_start:
            out = out[:s] + "<user>" + out[e:]
            prev_start = s
    return out


def scan_file(path, rel, check_rel, dyn_pats):
    if not path.is_file() or path.is_symlink():
        return []
    problems = []
    safe_rel = mask_text(rel, collect_line_hits(rel, dyn_pats))
    for _, kind, _, _ in collect_line_hits(check_rel, dyn_pats):
        problems.append(f"{safe_rel}:0: {kind} home path with a literal account name in file path")
    text = decode_text(path.read_bytes())
    if text is None:
        return problems
    seen = Counter()
    cap_key = check_rel
    for lineno, line in enumerate(text.splitlines(), 1):
        for _, kind, name, _ in collect_line_hits(line, dyn_pats):
            seen[name] += 1
            if seen[name] > EXISTING.get((cap_key, name), 0):
                problems.append(f"{safe_rel}:{lineno}: {kind} home path with a literal account name")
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
    dyn_pats = runtime_patterns(runtime_names())
    problems = []
    checked = 0
    for path, rel, check_rel in targets:
        if path.is_file() and not path.is_symlink():
            checked += 1
            problems.extend(scan_file(path, rel, check_rel, dyn_pats))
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
