#!/usr/bin/env python3

import os
import re
import sys

ROOT = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), ".."))
PATHY = re.compile(r"\.(to_str|display|to_string_lossy)\(\)")
FN = re.compile(r"^\s*(pub(\([^)]*\))?\s+)?fn\s+(\w+)")
SHELL = re.compile(r'sleeping\(\)|spec\("sleep|platform::shell\(|shell\(|"(/bin/|/usr/bin/)?(sh|bash|zsh)"|powershell\(\)|"cmd(\.exe)?"')
BESIDE = "beside::ran_beside_console("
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


def is_test(lines, start):
    j = start - 1
    while j >= 0 and lines[j].strip().startswith("#["):
        if lines[j].strip() == "#[test]":
            return True
        j -= 1
    return False


def on_windows(lines, a, b):
    kept, j = [], a
    while j <= b:
        if lines[j].strip() in ("#[cfg(unix)]", "#[cfg(not(windows))]") and j < b:
            end = fn_end(lines, j + 1) if "{" in lines[j + 1] else j + 1
            j = min(end, b) + 1
            continue
        kept.append(lines[j])
        j += 1
    return "\n".join(kept)


def names_one(text, names):
    return any(re.search(rf"\b{re.escape(n)}\b", text) for n in names)


def begins_in_a_copy(lines, name, a, b, helpers):
    text = "\n".join(lines[a : b + 1])
    body = text[text.index("{") + 1 :] if "{" in text else ""
    called = "|".join(re.escape(h) for h in sorted(helpers | {"ran_beside_console"}))
    form = rf'\s*if\s+(?:\w+::)*(?:{called})\(\s*"{re.escape(name)}"\s*(?:,(?:[^(){{}}]|\([^(){{}}]*\))*)?\)\s*\{{\s*return;\s*\}}'
    return re.match(form, body) is not None


def outside_a_copy(lines, start):
    fns = [(FN.match(l).group(3), j, fn_end(lines, j)) for j, l in enumerate(lines) if FN.match(l)]
    copies = {name for name, a, b in fns if BESIDE in "\n".join(lines[a : b + 1])}
    if not copies:
        return None
    helpers = {name for name, a, b in fns if name in copies and not is_test(lines, a)}
    reach = {FN.match(lines[start]).group(3)}
    grown = True
    while grown:
        grown = False
        for name, a, b in fns:
            if name not in reach and names_one(on_windows(lines, a + 1, b), reach):
                reach.add(name)
                grown = True
    tests = [(name, a, b) for name, a, b in fns if name in reach and is_test(lines, a) and not unix_only(lines, a)]
    if not tests:
        return None
    return sorted(name for name, a, b in tests if not begins_in_a_copy(lines, name, a, b, helpers))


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
            name = FN.match(lines[start]).group(3) if FN.match(lines[start]) else "?"
            outside = outside_a_copy(lines, start) if FN.match(lines[start]) else None
            if outside == []:
                continue
            rest = f"; not run beside a console: {', '.join(outside)}" if outside else ""
            found.append(f"{path}:{i + 1}: shell-claude: claude_integration on a shell session ({name}){rest}")
    return found


LOGIN_SHELL = re.compile(r'Command::new\(\s*"(script|bash|zsh|fish|/bin/bash|/usr/bin/bash|/bin/zsh|/usr/bin/zsh|/usr/bin/fish)"\s*\)')


def fn_end(lines, start):
    depth, seen = 0, False
    for j in range(start, len(lines)):
        depth += lines[j].count("{") - lines[j].count("}")
        seen = seen or "{" in lines[j]
        if seen and depth <= 0:
            return j
    return len(lines) - 1


def shell_home(path, lines):
    found = []
    in_test = "/tests/" in path
    for i, line in enumerate(lines):
        if not LOGIN_SHELL.search(line):
            continue
        if not in_test and "#[cfg(test)]" not in "\n".join(lines[:i]):
            continue
        start = fn_start(lines, i)
        body = "\n".join(lines[start : fn_end(lines, start) + 1])
        if "isolated(" in body:
            continue
        name = FN.match(lines[start]).group(3) if FN.match(lines[start]) else "?"
        found.append(f"{path}:{i + 1}: shell-home: a shell started without haetty_testkit::isolated ({name})")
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
        if "/tests/" in rel or "#[cfg(test)]" in "\n".join(lines):
            found += shell_home(rel, lines)
    for f in found:
        print(f)
    print(f"test portability: {len(found)} found")
    return 1 if found else 0


sys.exit(main())
