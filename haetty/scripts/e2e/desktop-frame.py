#!/usr/bin/env python3
import sys


def read_ppm(path):
    with open(path, "rb") as f:
        data = f.read()
    parts = data.split(None, 4)
    if parts[0] != b"P6":
        raise SystemExit("not a P6 file")
    w, h = int(parts[1]), int(parts[2])
    start = len(data) - w * h * 3
    return w, h, data, start


def main():
    path = sys.argv[1]
    want = tuple(int(v) for v in sys.argv[2:5])
    step = int(sys.argv[5]) if len(sys.argv) > 5 else 6
    w, h, data, start = read_ppm(path)
    hit = total = 0
    xs, ys = [], []
    for y in range(0, h, step):
        row = start + y * w * 3
        for x in range(0, w, step):
            o = row + x * 3
            total += 1
            if (data[o], data[o + 1], data[o + 2]) == want:
                hit += 1
                xs.append(x)
                ys.append(y)
    if not hit:
        print(f"0 {total} -1 -1 -1 -1 {w} {h}")
        return
    print(f"{hit} {total} {min(xs)} {max(xs)} {min(ys)} {max(ys)} {w} {h}")


main()
