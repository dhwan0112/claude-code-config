#!/usr/bin/env python3
import base64
import hashlib
import json
import os
import re
import shutil
import sys

PREFIX = "powershell -NoProfile -NonInteractive -EncodedCommand "
STATE = os.environ["FAKE_WIN_STATE"]


def conf():
    with open(os.path.join(STATE, "conf.json"), encoding="utf-8") as f:
        return json.load(f)


def record(args, step):
    os.makedirs(os.path.join(STATE, "in"), exist_ok=True)
    n = len(os.listdir(os.path.join(STATE, "in")))
    with open(os.path.join(STATE, "in", f"{n:04d}.json"), "w", encoding="utf-8") as f:
        json.dump({"args": args, "step": step}, f)


def one(pattern, text):
    m = re.search(pattern, text)
    if not m:
        sys.stderr.write(f"fake: no match for {pattern}\n")
        sys.exit(126)
    return m.group(1)


def words(text):
    return re.findall(r"'([^']*)'", one(r"@\(([^)]*)\)", text))


def out(line):
    sys.stdout.write(line + "\r\n")


def clear(p):
    if os.path.lexists(p):
        for base, dirs, files in os.walk(p):
            os.chmod(base, 0o755)
            for f in files:
                os.chmod(os.path.join(base, f), 0o644)
        shutil.rmtree(p)


CLIXML = (
    '#< CLIXML\r\n<Objs Version="1.1.0.1" xmlns="http://schemas.microsoft.com/powershell/2004/04">'
    '<S S="Error">Access to the path &apos;haetty&apos; is denied._x000D__x000A_</S>'
    '<S S="Error">At line:12 char:1_x000D__x000A_</S></Objs>'
)

PS51 = (
    "At line:1 char:11\r\n+ uname -sm && { getconf GNU_LIBC_VERSION 2>/dev/null || ldd --vers ...\r\n"
    "+           ~~\r\nThe token '&&' is not a valid statement separator in this version.\r\n"
    "    + CategoryInfo          : ParserError: (:) [], ParentContainsErrorRecordException\r\n"
    "    + FullyQualifiedErrorId : InvalidEndOfLine\r\n"
)

KO_CLIXML = (
    '#< CLIXML\r\n<Objs Version="1.1.0.1" xmlns="http://schemas.microsoft.com/powershell/2004/04">'
    '<S S="Error">\'C:\\Users\\\uae40\\haetty\' \uacbd\ub85c\uc5d0 \ub300\ud55c \uc561\uc138\uc2a4\uac00 \uac70\ubd80\ub418\uc5c8\uc2b5\ub2c8\ub2e4._x000D__x000A_</S>'
    '<S S="Error">\uc704\uce58 \uc904:12 \ubb38\uc790:1_x000D__x000A_</S></Objs>'
)

KO = "'uname'\uc740(\ub294) \ub0b4\ubd80 \ub610\ub294 \uc678\ubd80 \uba85\ub839, \uc2e4\ud589\ud560 \uc218 \uc788\ub294 \ud504\ub85c\uadf8\ub7a8, \ub610\ub294\r\n\ubc30\uce58 \ud30c\uc77c\uc774 \uc544\ub2d9\ub2c8\ub2e4.\r\n"


def play(step, script, c):
    if not c.get("localappdata", True):
        sys.exit(3)
    if c.get("clixml_on") == step:
        sys.stderr.write(CLIXML)
        sys.exit(1)
    if c.get("ko_err_on") == step:
        enc = "utf-8" if "[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)" in script else "cp949"
        sys.stderr.buffer.write(KO_CLIXML.encode(enc))
        sys.exit(1)
    root = os.path.join(STATE, "LocalAppData", "Programs", "haetty")
    if step == "exists":
        name = one(r"Join-Path \$root '([^']+)'\) -PathType Container", script)
        sys.exit(0 if os.path.isdir(os.path.join(root, name)) and not os.path.islink(os.path.join(root, name)) else 1)
    if step in ("prepare", "put", "sums", "finish", "discard"):
        part = os.path.join(root, "." + one(r"Join-Path \$root '\.([^']+)\.partial'", script) + ".partial")
    if step == "prepare":
        os.makedirs(root, exist_ok=True)
        clear(part)
        os.mkdir(part)
    elif step == "put":
        name = one(r"\$f = Join-Path \$p '([^']+)'", script)
        data = sys.stdin.buffer.read()
        if name == c.get("flip") and data:
            data = data[:-1] + bytes([data[-1] ^ 1])
        with open(os.path.join(part, name), "wb") as f:
            f.write(data)
    elif step == "sums":
        for n in words(script):
            with open(os.path.join(part, n), "rb") as f:
                out(hashlib.sha256(f.read()).hexdigest() + "  " + n)
    elif step == "finish":
        for n in words(script):
            os.chmod(os.path.join(part, n), 0o444)
        name = one(r"\$d = Join-Path \$root '([^']+)'", script)
        if os.path.lexists(os.path.join(root, name)):
            sys.exit(4)
        os.rename(part, os.path.join(root, name))
    elif step == "discard":
        clear(part)
    elif step == "link":
        if "-Filter 'current.new.*'" in script and os.path.isdir(root):
            for entry in os.listdir(root):
                if entry.startswith("current.new.") and entry[12:].isdigit():
                    try:
                        os.kill(int(entry[12:]), 0)
                    except (ProcessLookupError, OverflowError, ValueError):
                        os.unlink(os.path.join(root, entry))
                    except PermissionError:
                        pass
        name = one(r"\$d = Join-Path \$root '([^']+)'", script)
        cur = os.path.join(root, "current")
        if not os.path.lexists(cur):
            os.symlink(name, cur)
            out("set")
        elif "('current.new.' + $PID)" not in script:
            out("kept")
        elif not os.path.islink(cur):
            out("notfile")
        elif c.get("swap_fail"):
            sys.stderr.write("Access to the path 'current.new.1' is denied.\r\n")
            sys.exit(1)
        else:
            tmp = cur + ".new.1"
            os.symlink(name, tmp)
            os.unlink(cur)
            os.rename(tmp, cur)
            out("set")
    else:
        sys.stderr.write(f"fake: unknown step {step}\n")
        sys.exit(127)


def probe(c):
    root = os.path.join(STATE, "LocalAppData", "Programs", "haetty")
    cur = os.path.join(root, "current")
    if os.path.islink(cur):
        current = "junction " + os.path.basename(os.readlink(cur))
    elif os.path.isdir(cur):
        current = "folder"
    else:
        current = "none"
    out("os=" + c.get("os", "Win32NT"))
    out("build=" + str(c.get("build", 22631)))
    out("arch=" + c.get("arch", "AMD64"))
    out("localappdata=" + ("1" if c.get("localappdata", True) else "0"))
    out("current=" + current)
    out("elevated=" + ("1" if c.get("elevated", False) else "0"))


def main(args):
    c = conf()
    if c.get("ssh_down") and "-G" not in args:
        record(args, "down")
        sys.stderr.write("ssh: connect to host 127.0.0.1 port 22: Connection refused\r\n")
        sys.exit(255)
    if "-G" in args:
        record(args, "resolve")
        out("hostname 127.0.0.1")
        return
    cmd = args[args.index("--") + 2] if "--" in args else ""
    if not cmd.startswith(PREFIX):
        record(args, "posix")
        if c.get("cmd_shell"):
            sys.stderr.write("'uname' is not recognized as an internal or external command,\r\n")
            sys.exit(1)
        if c.get("ps51"):
            sys.stderr.write(PS51)
            sys.exit(1)
        if c.get("ko_cmd"):
            sys.stderr.buffer.write(KO.encode("cp949"))
            sys.exit(255)
        sys.stderr.write("fake: not a PowerShell step\n")
        sys.exit(127)
    script = base64.b64decode(cmd[len(PREFIX):]).decode("utf-16-le")
    step = one(r"^\$haettyStep = '([a-z]+)'", script)
    record(args, step)
    if step == "probe":
        probe(c)
        return
    play(step, script, c)


main(sys.argv[1:])
