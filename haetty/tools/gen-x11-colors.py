#!/usr/bin/env python3

import pathlib
import sys

src = pathlib.Path(sys.argv[1])
out = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else "crates/haetty-vt/src/x11_colors.rs")
seen = {}
for line in src.read_text(encoding="utf-8").splitlines():
    line = line.rstrip("\r")
    if not line:
        continue
    r, g, b = int(line[0:3]), int(line[4:7]), int(line[8:11])
    name = line[12:].strip(" \t")
    seen.setdefault(name.lower(), (r, g, b))
rows = "".join(f'    ("{n}", [{r}, {g}, {b}]),\n' for n, (r, g, b) in sorted(seen.items()))
out.write_text(
    f"pub const X11: &[(&str, [u8; 3])] = &[\n{rows}];\n",
    encoding="utf-8",
    newline="\n",
)
print(f"{out}: {len(seen)} names")
