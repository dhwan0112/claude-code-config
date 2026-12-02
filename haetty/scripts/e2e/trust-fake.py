import os
import sys
import tty

log = sys.argv[1]


def note(s):
    with open(log, "a", encoding="utf-8") as f:
        f.write(s + "\n")


note("args " + " ".join(sys.argv[2:]))
tty.setraw(0)
OPTS = ["No, exit", "Yes, I trust this folder and its repository"]
sel = 0


def draw():
    out = "\x1b[2J\x1b[H Accessing workspace:\r\n\r\n " + os.getcwd() + "\r\n\r\n"
    out += " Quick safety check: Is this a project you created or one you trust?\r\n\r\n"
    for i, o in enumerate(OPTS):
        out += (" ❯ " if i == sel else "   ") + o + "\r\n"
    out += "\r\n Enter to confirm · Esc to cancel\r\n"
    os.write(1, out.encode())


draw()
buf = b""
while True:
    b = os.read(0, 64)
    if not b:
        sys.exit(0)
    buf += b
    while buf:
        if buf[:3] in (b"\x1b[B", b"\x1bOB"):
            sel, buf = 1, buf[3:]
            draw()
        elif buf[:3] in (b"\x1b[A", b"\x1bOA"):
            sel, buf = 0, buf[3:]
            draw()
        elif buf[:1] in (b"\r", b"\n"):
            buf = buf[1:]
            if sel == 0:
                note("exit")
                sys.exit(1)
            note("trusted")
            os.write(1, b"\x1b[2J\x1b[H> \r\n  ? for shortcuts\r\n")
            while os.read(0, 64):
                pass
            sys.exit(0)
        elif buf[:1] == b"\x1b" and len(buf) < 3:
            break
        else:
            buf = buf[1:]
