#!/usr/bin/env python3

import csv
import os
import re
import sys

TOL_ROWS = 100
TOL_FRAC = 0.01
WINDOW_MAX_S = 1800
BAR_KB = 4096
OPS = [("tabs_done", 200), ("detach_done", 50), ("tasks_done", 20), ("themes_done", 10)]

GHOSTTY_PIN = "0.2.2"
GHOSTTY_PAGE = 401408
GHOSTTY_GRID = (387 * 968, 388 * 968 - 1)
CARGO_TOML = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "Cargo.toml")


def ops_expect(dur):
    f = min(1.0, dur / 3600)
    return {k: max(1, round(c * f)) for k, c in OPS}


def tol(v):
    return max(TOL_ROWS, TOL_FRAC * v)


def load(path):
    with open(path, newline="") as f:
        rd = csv.DictReader(f)
        cols = rd.fieldnames or []
        rows = []
        for r in rd:
            o = {}
            for k, v in r.items():
                if k == "sessions_rows":
                    o[k] = {}
                    for part in filter(None, (v or "").split(";")):
                        sid, _, n = part.rpartition(":")
                        o[k][sid] = int(n)
                else:
                    o[k] = int(v)
            rows.append(o)
    return cols, rows


def ghostty_pin():
    try:
        with open(CARGO_TOML) as f:
            m = re.search(r'^libghostty-vt = "=([^"]+)"', f.read(), re.M)
    except OSError:
        return None
    return m.group(1) if m else None


def ghostty_band(limit, grid):
    pin = ghostty_pin()
    if pin != GHOSTTY_PIN:
        return None, f"libghostty-vt pin {pin}, the page numbers are for {GHOSTTY_PIN}"
    m = re.fullmatch(r"(\d+)x(\d+)", grid or "")
    if not limit or not m:
        return None, "no scrollback limit or grid given"
    cols, rows = int(m.group(1)), int(m.group(2))
    per_row = 8 + 8 * cols
    r = GHOSTTY_GRID[0] // per_row
    if r != GHOSTTY_GRID[1] // per_row or r == 0:
        return None, f"rows per page at {cols} columns not known"
    need = 1 if r >= rows else -(-rows // r)
    pages = max(limit, GHOSTTY_PAGE * (need + 1)) // GHOSTTY_PAGE
    bottom, top = (pages - 1) * r + 1 - rows, pages * r - rows
    return (bottom, top), (f"libghostty-vt {pin}, {limit} bytes, {cols}x{rows}: {pages} pages of {r} rows, "
                           f"{bottom}..{top} rows")


def early_band(rows, idx, vals, dur):
    early = [v for i, v in zip(idx, vals) if rows[i]["t_s"] <= dur // 2]
    drops = [(k, early[k - 1] - early[k]) for k in range(1, len(early)) if early[k - 1] - early[k] > TOL_ROWS]
    if not drops:
        return None
    after = early[drops[0][0]:]
    return min(after), max(early) + max(d for _, d in drops)


def baseline(rows, engine=None, limit=0, grid="", dur=3600):
    ids = []
    for r in rows:
        for sid in r["sessions_rows"]:
            if sid not in ids:
                ids.append(sid)
    band, info = (None, "")
    if engine == "ghostty":
        band, info = ghostty_band(limit, grid)
    t_b, notes = 0, ["band: " + info] if info else []
    for sid in ids:
        idx = [i for i, r in enumerate(rows) if sid in r["sessions_rows"]]
        vals = [rows[i]["sessions_rows"][sid] for i in idx]
        if max(vals) - vals[0] <= TOL_ROWS:
            continue
        b = band
        if engine == "ghostty" and b is None:
            b = early_band(rows, idx, vals, dur)
            if b is not None:
                notes.append(f"{sid} band from the first half: {b[0]}..{b[1]} rows")
        if b is not None:
            over = [(rows[i]["t_s"], v) for i, v in zip(idx, vals) if v > b[1] + tol(b[1])]
            if over:
                t, v = over[0]
                return None, notes + [f"{sid} above its band at {t} s ({v} rows > {b[1]} + {round(tol(b[1]))})"]
        fill = None
        for k, i in enumerate(idx):
            if (b is not None and vals[k] >= b[0]) or all(v <= vals[k] + tol(vals[k]) for v in vals[k:]):
                fill = k
                break
        if fill == len(idx) - 1 and len(idx) > 1 and (b is None or vals[-1] < b[0]):
            return None, notes + [f"{sid} still growing at the last sample ({vals[-1]} rows)"]
        t_full = rows[idx[fill]]["t_s"]
        notes.append(f"{sid} full at {t_full} s ({vals[-1]} rows)")
        t_b = max(t_b, t_full)
    if not any(" full at " in n for n in notes):
        notes.append("no session grew by more than 100 rows")
    return t_b, notes


def verdict(cols, rows, dur, alive, engine=None, limit=0, grid=""):
    out, ok = [], True

    def check(name, cond, detail):
        nonlocal ok
        ok = ok and cond
        out.append(("PASS " if cond else "FAIL ") + name + ": " + detail)

    if not rows:
        check("series", False, "no samples")
    elif "sessions_rows" not in cols:
        check("scrollback", False, "no sessions_rows column: this series predates the rule, not judged")
    else:
        first, last = rows[0], rows[-1]
        for k in ["gui_threads", "gui_fds", "daemon_threads", "daemon_fds", "daemon_descendants", "sessions"]:
            check(k, last[k] == first[k], f"{first[k]} -> {last[k]}")
        check("worktrees", last["worktrees"] == 0, str(last["worktrees"]))
        for k, want in ops_expect(dur).items():
            check(k, last[k] == want, f"{last[k]} of {want}")
        check("alive", alive == "yes", f"alive at the end: {alive}")
        tb, notes = baseline(rows, engine, limit, grid, dur)
        if tb is None:
            out.extend("INFO " + n for n in notes[:-1])
            check("scrollback_full", False, notes[-1])
        else:
            window, need = last["t_s"] - tb, min(WINDOW_MAX_S, dur // 2)
            out.append("INFO baseline: " + "; ".join(notes) + f"; baseline {tb} s")
            check("window", window >= need, f"{window} s after the baseline (need {need})")
            base = next(r for r in rows if r["t_s"] == tb)
            check("gui_anon", last["gui_anon_kb"] <= base["gui_anon_kb"] + BAR_KB,
                  f"{base['gui_anon_kb']} kB at {tb} s -> {last['gui_anon_kb']} kB")
            check("daemon_anon", last["daemon_anon_kb"] <= base["daemon_anon_kb"] + BAR_KB,
                  f"{base['daemon_anon_kb']} kB at {tb} s -> {last['daemon_anon_kb']} kB")
    out.append("VERDICT " + ("PASS" if ok else "FAIL"))
    return out, ok


def main(argv):
    if len(argv) < 4:
        print("usage: soak-verdict.py SERIES.csv DUR ALIVE(yes|no) [ENGINE [LIMIT [COLSxROWS]]]", file=sys.stderr)
        return 2
    cols, rows = load(argv[1])
    engine = argv[4] if len(argv) > 4 else None
    limit = int(argv[5]) if len(argv) > 5 and argv[5].isdigit() else 0
    grid = argv[6] if len(argv) > 6 else ""
    out, ok = verdict(cols, rows, int(argv[2]), argv[3], engine, limit, grid)
    print("\n".join(out))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
