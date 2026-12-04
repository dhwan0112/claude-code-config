# A program for keypad.sh: every byte it reads goes to DIR/keys.bin. It starts in the normal keypad mode (DECKPNM);
# when DIR/app appears it asks for the application keypad (DECKPAM, ESC =) and the application cursor keys stay off,
# then makes DIR/app-on; DIR/quit ends it. DIR/ready is made once its first screen is written.
# usage: python3 -I keypad-prog.py DIR
import os
import sys
import termios
import time
import tty

d = sys.argv[1]
fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
tty.setraw(fd)
os.set_blocking(fd, False)
out = sys.stdout
out.write("\x1b>\x1b[?1l" + "KEYPAD READY\r\n")
out.flush()
open(os.path.join(d, "ready"), "w").close()
app = False
try:
    with open(os.path.join(d, "keys.bin"), "ab") as log:
        while not os.path.exists(os.path.join(d, "quit")):
            try:
                b = os.read(fd, 4096)
            except BlockingIOError:
                b = b""
            if b:
                log.write(b)
                log.flush()
            if not app and os.path.exists(os.path.join(d, "app")):
                out.write("\x1b=APPLICATION KEYPAD\r\n")
                out.flush()
                app = True
                time.sleep(0.3)
                open(os.path.join(d, "app-on"), "w").close()
            time.sleep(0.02)
finally:
    out.write("\x1b>")
    out.flush()
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
