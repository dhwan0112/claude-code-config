#!/usr/bin/env python3
"""Two ways a test written on Linux breaks on Windows (PW2, RULES #140, #141), found in the Rust sources.

json-path: a path from `to_str()`, `display()` or `to_string_lossy()` put between quotes into JSON made with format!:
  a Windows path's backslashes are no JSON. Write it with `{name:?}` or build the JSON with serde_json.
shell-claude: `claude_integration` on a session whose program is a shell, with a daemon that is not
  `common::proxy_layout`'s (`haetty-headless.exe` beside it): a Windows daemon gives such a tab Claude Code's state
  only with that file beside its executable. Use a program named claude (a fake), the daemon of `proxy_layout`, or
  `#[cfg(unix)]`.

usage: tools/check-test-portability.py [ROOT]   (ROOT: the haetty folder; default this script's parent)
"""

import os
import re
import sys

ROOT = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), ".."))
PATHY = re.compile(r"\.(to_str|display|to_string_lossy)\(\)")
FN = re.compile(r"^\s*(pub(\([^)]*\))?\s+)?fn\s+(\w+)")
SHELL = re.compile(r'sleeping\(\)|spec\("sleep|platform::shell\(|shell\(|"(/bin/|/usr/bin/)?(sh|bash|zsh)"|powershell\(\)|"cmd(\.exe)?"')
CLAUDE_PROGRAM = re.compile(r"(program\s*[:=]|spec\()\s*&?(fake|claude|exe)\b|fake::named|haetty-headless\.exe|proxy_layout")


def rust_files():
    for base, dirs, files in os.walk(os.path.join(ROOT, "crates")):
        dirs[:] = [d for d in dirs if d not in ("target", "data", "reference")]
        for f in files:
            if f.endswith(".rs"):
                yield os.path.join(base, f)


def fn_start(lines, i):
    j = i
    while j >= 0:
        if FN.match(lines[j]):
            span = "\n".join(lines[j : i + 1])
            if span.count("{") > span.count("}"):
                return j
        j -= 1
    return 0


def unix_only(lines, start):
    j = start - 1
    while j >= 0 and (lines[j].strip().startswith("#[") or lines[j].strip().startswith("///")):
        if lines[j].strip() in ("#[cfg(unix)]", "#[cfg(not(windows))]"):
            return True
        j -= 1
    return False


def macro_text(lines, i):
    text, depth, started = "", 0, False
    for line in lines[i : i + 12]:
        for ch in line[line.index("format!(") if not started else 0 :]:
            text += ch
            if ch == "(":
                depth += 1
                started = True
            elif ch == ")":
                depth -= 1
                if started and depth == 0:
                    return text
        text += "\n"
    return text


def split_args(s):
    out, depth, cur, quote = [], 0, "", False
    for ch in s:
        if ch == '"' and not cur.endswith("\\"):
            quote = not quote
        if not quote:
            if ch in "([{":
                depth += 1
            elif ch in ")]}":
                depth -= 1
            elif ch == "," and depth == 0:
                out.append(cur.strip())
                cur = ""
                continue
        cur += ch
    if cur.strip():
        out.append(cur.strip())
    return out


def json_paths(path, lines, file_unix):
    found = []
    for i, line in enumerate(lines):
        if "format!(" not in line:
            continue
        text = macro_text(lines, i)
        m = re.match(r'format!\(\s*(r#*)?"', text)
        if not m:
            continue
        hashes = (m.group(1) or "r")[1:]
        body_start = m.end()
        end = text.find('"' + hashes, body_start) if hashes else re.search(r'(?<!\\)"', text[body_start:])
        end = end if hashes else (body_start + end.start() if end else -1)
        if end < 0:
            continue
        fmt, rest = text[body_start:end], text[end + 1 + len(hashes) :]
        if "{{" not in fmt:
            continue
        args = split_args(rest.strip().lstrip(",").rstrip(")"))
        positional = [a for a in args if not re.match(r"^\w+\s*=[^=]", a)]
        named = dict(a.split("=", 1) for a in args if re.match(r"^\w+\s*=[^=]", a))
        named = {k.strip(): v for k, v in named.items()}
        start = fn_start(lines, i)
        body = "\n".join(lines[start:i])
        pos = 0
        for ph in re.finditer(r'(?<!\{)\{(\w*)\}(?!\})', fmt):
            name = ph.group(1)
            quoted = fmt[ph.start() - 1 : ph.start()] == '"' and fmt[ph.end() : ph.end() + 1] == '"'
            if name == "" or name.isdigit():
                expr = positional[int(name) if name else pos] if (int(name) if name else pos) < len(positional) else ""
                pos += 0 if name else 1
            elif name in named:
                expr = named[name]
            else:
                bind = re.findall(rf"let\s+(mut\s+)?{re.escape(name)}\s*(:[^=]+)?=([^;]*);", body)
                expr = bind[-1][2] if bind else ""
            if quoted and PATHY.search(expr):
                found.append(f"{path}:{i + 1}: json-path: \"{{{name}}}\" is a path ({expr.strip()[:60]}); write {{{name or 'x'}:?}}")
    return found


def shell_claude(path, lines, file_unix):
    found = []
    if file_unix or "proxy_layout" in "\n".join(lines):
        return found
    for i, line in enumerate(lines):
        if not re.search(r"claude_integration\s*[:=]\s*true", line):
            continue
        start = fn_start(lines, i)
        if unix_only(lines, start) or "/src/" in path and "#[cfg(test)]" not in "\n".join(lines):
            continue
        body = "\n".join(lines[start : i + 1])
        if CLAUDE_PROGRAM.search(body) and not re.search(r"spec\(\"sleep", body):
            continue
        if SHELL.search(body) or re.search(r"spec\(\"", body):
            found.append(f"{path}:{i + 1}: shell-claude: claude_integration on a shell session ({FN.match(lines[start]).group(3) if FN.match(lines[start]) else '?'})")
    return found


def main():
    found = []
    for path in rust_files():
        rel = os.path.relpath(path, ROOT).replace(os.sep, "/")
        lines = open(path, encoding="utf-8").read().split("\n")
        file_unix = any(l.strip() in ("#![cfg(unix)]", "#![cfg(not(windows))]") for l in lines[:20])
        if "/tests/" in rel or "#[cfg(test)]" in "\n".join(lines):
            found += json_paths(rel, lines, file_unix)
        if "/tests/" in rel:
            found += shell_claude(rel, lines, file_unix)
    for f in found:
        print(f)
    print(f"test portability: {len(found)} found")
    return 1 if found else 0


sys.exit(main())
