#!/usr/bin/env python3

import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pngio import read_png, write_png


def main():
    if len(sys.argv) != 4:
        sys.exit("usage: python3 tools/magnify.py IN.png FACTOR OUT.png\ndetails: docs/code/assets.md")
    src, factor, dst = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    w, h, rows = read_png(src)
    out = []
    for row in rows:
        big = [px for px in row for _ in range(factor)]
        out.extend([big] * factor)
    write_png(dst, w * factor, h * factor, out)


if __name__ == "__main__":
    main()
