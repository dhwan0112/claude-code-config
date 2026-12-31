#!/usr/bin/env python3
import collections
import sys


def pattern(text):
    return "".join("0" if c == " " else "1" for c in text)


def bounded(text):
    return "0" + pattern(text) + "0"


def read(path):
    data = open(path, "rb").read()
    parts = data.split(b"\n", 3)
    if parts[0] != b"P6" or parts[2] != b"255":
        raise ValueError("not a P6 frame")
    w, h = map(int, parts[1].split())
    px = parts[3]
    if len(px) < w * h * 3:
        raise ValueError("a frame cut short")
    return w, h, px


def rows(path, cw, ch):
    w, h, px = read(path)
    if w % cw or h % ch:
        raise ValueError(f"uneven {w}x{h} for cells of {cw}x{ch}")
    out = []
    for r in range(h // ch):
        cells = []
        for c in range(w // cw):
            seen = collections.Counter()
            for y in range(r * ch, r * ch + ch):
                i = (y * w + c * cw) * 3
                row = px[i:i + cw * 3]
                seen.update(row[k:k + 3] for k in range(0, len(row), 3))
            bg = seen.most_common(1)[0][0]
            ink = any(max(abs(a - b) for a, b in zip(p, bg)) > 60 for p in seen)
            cells.append("1" if ink else "0")
        out.append("0" + "".join(cells) + "0")
    return w // cw, h // ch, out


def main(argv):
    if argv[:1] == ["--differ"]:
        want, others = argv[1], argv[2:]
        e = bounded(want)
        if "1" not in e:
            print("the expected line is blank")
            return 1
        for o in others:
            b = bounded(o)
            if b == e or ("1" in b and (b in e or e in b)):
                print(f"same or nested cell pattern: {o!r}")
                return 1
        print(f"distinct from {len(others)} other line(s)")
        return 0
    path, cw, ch = argv[0], int(argv[1]), int(argv[2])
    try:
        cols, nrows, grid = rows(path, cw, ch)
    except (OSError, ValueError, IndexError) as e:
        print(f"unreadable: {e}")
        return 2
    if len(argv) == 3:
        print(f"grid {cols}x{nrows}")
        return 0
    missing = 0
    for spec in argv[3:]:
        how, text = spec[0], spec[1:]
        key = bounded(text) if how == "=" else "0" + pattern(text)
        found = [(r, line.find(key)) for r, line in enumerate(grid) if key in line]
        if found:
            r, c = found[-1]
            print(f"found row {r} col {c}: {text}")
        else:
            missing += 1
            print(f"missing: {text}")
    return 1 if missing else 0


sys.exit(main(sys.argv[1:]))
