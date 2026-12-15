import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from pngio import read_png


def main():
    src, dst = sys.argv[1], sys.argv[2]
    w, h, rows = read_png(src)
    out = bytearray()
    for row in rows:
        for r, g, b, a in row:
            out += bytes((r, g, b, a))
    assert len(out) == w * h * 4
    os.makedirs(os.path.dirname(dst) or ".", exist_ok=True)
    with open(dst, "wb") as f:
        f.write(out)
    print(f"{dst}: {w}x{h}, {len(out)} bytes")


if __name__ == "__main__":
    main()
