#!/usr/bin/env python3
"""Test tooling for bridge-measure.sh: the median and the range over the passes of every figure in the results file.

usage: bridge-summary.py RESULTS (lines `RUN<TAB>NAME<TAB>VALUE`). Writes nothing.
"""
import statistics
import sys


def main():
    order = []
    vals = {}
    for line in open(sys.argv[1]):
        _, k, v = line.rstrip("\n").split("\t")
        if k not in vals:
            order.append(k)
            vals[k] = []
        vals[k].append(float(v))
    for k in order:
        v = vals[k]
        print(f"{k:44s} {statistics.median(v):>14.6g}  [{min(v):.6g} - {max(v):.6g}]  n={len(v)}")


main()
