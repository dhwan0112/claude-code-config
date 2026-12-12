#!/usr/bin/env python3
"""Test tooling for bridge-measure.sh: rates and compression of one captured daemon -> client stream.

usage: bridge-bytes.py NAME RUN CAPTURE STATS. Prints `RUN<TAB>NAME.METRIC<TAB>VALUE` lines on standard output (what
bridge-measure.sh appends to its results) and a readable summary on standard error. The bytes after the first STEADY_FROM
seconds are the steady part (the first full frame and the program's start are not). Writes nothing.
"""
import json
import resource
import subprocess
import sys
import zlib

STEADY_FROM = 3.0
TOOLS = {"gzip1": ["gzip", "-1", "-c"], "zstd1": ["zstd", "-1", "-q", "-c"], "zstd3": ["zstd", "-3", "-q", "-c"]}


def cpu():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime + r.ru_stime


def main():
    name, run, cap, stats = sys.argv[1:5]
    st = [json.loads(line) for line in open(stats)][-1]
    data = open(cap, "rb").read()
    chunks = []
    pos = 0
    for line in open(cap + ".chunks"):
        t, n = line.split()
        chunks.append((float(t), data[pos:pos + int(n)]))
        pos += int(n)
    steady = [c for t, c in chunks if t >= STEADY_FROM]
    steady_bytes = b"".join(steady)
    out = {
        "up_bytes": st["up"],
        "down_bytes": st["down"],
        "secs": st["secs"],
        "rate_all_Bps": st["down"] / st["secs"],
        "steady_bytes": len(steady_bytes),
        "rate_steady_Bps": len(steady_bytes) / max(st["secs"] - STEADY_FROM, 1e-9),
        "chunks": len(chunks),
    }
    for tool, cmd in TOOLS.items():
        for part, blob in (("all", data), ("steady", steady_bytes)):
            if len(blob) < 1000:
                continue
            c0 = cpu()
            r = subprocess.run(cmd, input=blob, capture_output=True, check=True)
            used = cpu() - c0
            out[f"{tool}_ratio_{part}"] = len(r.stdout) / max(len(blob), 1)
            if part == "all" and len(blob) >= 1 << 20:
                out[f"{tool}_cpu_s_per_MB"] = used / (len(blob) / (1 << 20))
    for part, group in (("all", [c for _, c in chunks]), ("steady", steady)):
        total = sum(len(c) for c in group)
        if total < 1000:
            continue
        out[f"zlib1chunk_ratio_{part}"] = sum(len(zlib.compress(c, 1)) for c in group) / max(total, 1)
    for k, v in out.items():
        print(f"{run}\t{name}.{k}\t{v:.6g}")
    g = lambda k: f"{out[k]:.3f}" if k in out else "-"
    print(
        f"  {name}: {out['down_bytes']} B down in {out['secs']:.1f} s = {out['rate_all_Bps'] / 1024:.1f} KB/s "
        f"(steady {out['rate_steady_Bps'] / 1024:.1f} KB/s); ratio all/steady: gzip -1 {g('gzip1_ratio_all')}/"
        f"{g('gzip1_ratio_steady')}, zstd -1 {g('zstd1_ratio_all')}/{g('zstd1_ratio_steady')}, zstd -3 "
        f"{g('zstd3_ratio_all')}/{g('zstd3_ratio_steady')}, per-chunk zlib-1 {g('zlib1chunk_ratio_all')}/"
        f"{g('zlib1chunk_ratio_steady')}",
        file=sys.stderr,
    )


main()
