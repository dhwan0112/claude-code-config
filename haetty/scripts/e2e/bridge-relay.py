#!/usr/bin/env python3
"""Test tooling for bridge-measure.sh (stage R6, design/14 section 14.9): a relay between a client and a command.

Listens on a Unix socket; for each connection starts COMMAND (`haetty bridge`, or ssh running it) and copies bytes both
ways. DELAY_MS is added to every chunk in each direction, so a round trip gains twice as much. Counts the bytes of each
direction at the relay; with --capture, keeps the command's output (daemon to client) and the size and time of each
chunk of it in CAPTURE.chunks. One JSON line per connection goes to --stats when it ends.

usage: bridge-relay.py --listen SOCK [--delay-ms D] [--capture FILE] [--stats FILE] -- COMMAND [ARGS...]
Writes only the files it is given.
"""
import argparse
import json
import os
import queue
import socket
import subprocess
import sys
import threading
import time


def pump(read, write, delay, tally):
    q = queue.Queue()

    def reader():
        while True:
            b = read()
            if not b:
                q.put(None)
                return
            now = time.monotonic()
            tally(now, b)
            q.put((now + delay, b))

    def writer():
        while True:
            item = q.get()
            if item is None:
                return
            due, b = item
            wait = due - time.monotonic()
            if wait > 0:
                time.sleep(wait)
            try:
                write(b)
            except OSError:
                return

    r = threading.Thread(target=reader, daemon=True)
    w = threading.Thread(target=writer, daemon=True)
    r.start()
    w.start()
    return r, w


def serve(conn, a, command):
    t0 = time.monotonic()
    proc = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, bufsize=0)
    up = [0]
    down = [0]
    chunks = []
    delay = a.delay_ms / 1000.0

    def tally_up(now, b):
        up[0] += len(b)

    def tally_down(now, b):
        down[0] += len(b)
        chunks.append((now - t0, b))

    def write_proc(b):
        proc.stdin.write(b)

    def write_conn(b):
        conn.sendall(b)

    ur, uw = pump(lambda: conn.recv(65536), write_proc, delay, tally_up)
    dr, dw = pump(lambda: os.read(proc.stdout.fileno(), 65536), write_conn, delay, tally_down)
    ur.join()
    uw.join()
    try:
        proc.stdin.close()
    except OSError:
        pass
    dr.join(timeout=10)
    dw.join(timeout=10)
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.terminate()
        proc.wait(timeout=10)
    conn.close()
    secs = time.monotonic() - t0
    if a.capture:
        with open(a.capture, "ab") as f:
            f.write(b"".join(b for _, b in chunks))
        with open(a.capture + ".chunks", "a") as f:
            for t, b in chunks:
                f.write("%.4f %d\n" % (t, len(b)))
    if a.stats:
        with open(a.stats, "a") as f:
            f.write(json.dumps({"up": up[0], "down": down[0], "secs": round(secs, 3), "delay_ms": a.delay_ms}) + "\n")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--listen", required=True)
    p.add_argument("--delay-ms", type=float, default=0.0)
    p.add_argument("--capture")
    p.add_argument("--stats")
    p.add_argument("command", nargs=argparse.REMAINDER)
    a = p.parse_args()
    command = a.command[1:] if a.command[:1] == ["--"] else a.command
    if not command:
        sys.exit("bridge-relay: no command")
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    if os.path.exists(a.listen):
        os.unlink(a.listen)
    srv.bind(a.listen)
    srv.listen(8)
    while True:
        conn, _ = srv.accept()
        threading.Thread(target=serve, args=(conn, a, command), daemon=True).start()


main()
