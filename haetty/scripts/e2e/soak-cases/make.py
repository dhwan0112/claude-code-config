#!/usr/bin/env python3
"""Writes the synthetic soak series that the verdicts (soak-verdict.py, windows/soak-verdict.ps1) must judge, and
expect.txt with the verdict each one gets. Run from this folder: python3 make.py. The committed files are its output.

The hour: samples every 300 s over 3600 s (13 samples); the short soak (`short-*`, soak-short.sh): every 60 s over
600 s (11 samples), its scrollback filling within 3 min. `ghostty-*`: the slow (s) and burst (b) tabs of the three
one-hour runs on libghostty in stage R2 (2026-12-06), at their own sample times, the extra end sample included, with
their daemon's anonymous memory:
8017f64 (passed), e47b335 twice (failed on the growth rule only, ending at 725 and 736 rows on the sawtooth), and the
same sawtooth climbing by 60 rows a sample from 1804 s. expect.txt: name, verdict, the run's length in s, and for the
ghostty cases the engine, the scrollback limit and the grid (`-`: not given). Sessions: b = the burst tab (fills at 2 439 rows, as the 800 kB limit
does for its coloured lines), s = the slow tab (fills at 4 761 rows, as it does for its ticks), c = a tab that fills
and closes, w1..w12 = one-line workers, idle sessions never grow.
"""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
T = list(range(0, 3601, 300))
LIN = "t_s,gui_threads,gui_fds,gui_anon_kb,daemon_threads,daemon_fds,daemon_anon_kb,daemon_descendants,sessions,worktrees,tabs_done,detach_done,tasks_done,themes_done,scrollback_rows,sessions_rows"
WIN = "t_s,gui_threads,gui_handles,gui_private_ws_kb,daemon_threads,daemon_handles,daemon_private_ws_kb,daemon_descendants,sessions,worktrees,tabs_done,detach_done,tasks_done,themes_done,scrollback_rows,sessions_rows"
LEGACY = "t_s,gui_threads,gui_fds,gui_anon_kb,daemon_threads,daemon_fds,daemon_anon_kb,daemon_descendants,sessions,worktrees,tabs_done,detach_done,tasks_done,themes_done,scrollback_rows"


def short_sessions(t):
    """The short soak's tabs: b full at 60 s, s at 180 s (a limit that fills within 3 min, soak-short.sh)."""
    return {"b": 760 if t >= 60 else 0, "s": min(760, round(760 * t / 180))}


def sessions(t, extra=None):
    d = {"b": 2439 if t >= 300 else 0, "s": min(4761, round(4761 * t / 1200))}
    d.update(extra or {})
    return d


SHORT_OPS = (33, 8, 3, 2)


def case(name, expect, s_fn=sessions, daemon=lambda t: 20000 + 5 * min(t, 1200), ops=(200, 50, 20, 10),
         legacy=False, extra_t=None, dur=3600, ts=None, judge=""):
    rows = []
    ts = ts or (T if dur == 3600 else list(range(0, dur + 1, 60)))
    for t in ts:
        ses = s_fn(t)
        if extra_t:
            ses.update(extra_t(t))
        rows.append(dict(
            t_s=t, gui_threads=7, gui_fds=17, gui_anon_kb=8000, daemon_threads=24, daemon_fds=21,
            daemon_anon_kb=daemon(t), daemon_descendants=6, sessions=4 + sum(1 for k in ses if k.startswith("w")),
            worktrees=0,
            tabs_done=ops[0] if t == ts[-1] else 0, detach_done=ops[1] if t == ts[-1] else 0,
            tasks_done=ops[2] if t == ts[-1] else 0, themes_done=ops[3] if t == ts[-1] else 0,
            scrollback_rows=max(ses.values()) if ses else 0,
            sessions_rows=";".join(f"{k}:{v}" for k, v in ses.items())))
    return name, expect, rows, legacy, dur, judge


def r2(run, climb=False):
    """The libghostty run `run` of stage R2: (sample times, s_fn) with its slow and burst tabs' rows."""
    ts, b, s, d = R2[run]
    if climb:
        s = [v + 60 * max(0, k - 6) for k, v in enumerate(s)]
    rows = {t: {"b": b[k], "s": s[k]} for k, t in enumerate(ts)}
    mem = dict(zip(ts, d))
    return ts, lambda t: dict(rows[t]), lambda t: mem[t]


R2 = {
    "8017f64": ([0, 306, 603, 910, 1207, 1509, 1804, 2108, 2410, 2708, 3010, 3416, 3601, 3812],
                [466, 582, 585, 701, 704, 433, 436, 552, 494, 671, 399, 564, 711, 697],
                [0, 590, 373, 594, 378, 575, 739, 557, 367, 544, 356, 427, 504, 683],
                [5452, 9336, 9388, 9652, 9952, 10496, 10512, 10504, 10520, 10524, 10780, 10832, 10840, 10868]),
    "e47b335-1": ([0, 306, 603, 910, 1207, 1509, 1804, 2107, 2409, 2706, 3008, 3312, 3607, 3682],
                  [466, 582, 585, 701, 704, 433, 436, 552, 443, 671, 385, 403, 406, 507],
                  [0, 591, 377, 600, 394, 595, 377, 586, 397, 579, 395, 602, 386, 725],
                  [5480, 9716, 9764, 10120, 10076, 10448, 10384, 10384, 10420, 10544, 10848, 10848, 10856, 10868]),
    "e47b335-2": ([0, 307, 603, 910, 1207, 1510, 1804, 2108, 2410, 2707, 3010, 3313, 3608, 3684],
                  [466, 582, 585, 701, 704, 433, 436, 552, 473, 671, 397, 403, 406, 494],
                  [0, 592, 379, 602, 394, 597, 380, 590, 405, 585, 403, 610, 396, 736],
                  [5856, 9552, 9984, 10300, 10028, 10332, 10380, 10400, 10460, 10316, 10556, 10900, 10908, 10948]),
}
GHOSTTY = "ghostty 800000 120x36"
GHOSTTY_NO_GRID = "ghostty 800000 -"


def r2_case(name, expect, run, judge, climb=False):
    ts, s_fn, daemon = r2(run, climb)
    return case(name, expect, s_fn=s_fn, ts=ts, judge=judge, daemon=daemon)


def win_row(r):
    o = dict(r)
    o["gui_handles"] = 287
    o["daemon_handles"] = 191
    o["gui_private_ws_kb"] = o.pop("gui_anon_kb")
    o["daemon_private_ws_kb"] = o.pop("daemon_anon_kb")
    o.pop("gui_fds")
    o.pop("daemon_fds")
    return o


def workers(t):
    return {f"w{i}": (1 if t >= 300 * i else 0) for i in range(1, 13)}


CASES = [
    case("full-early", "PASS"),
    case("full-late", "FAIL", s_fn=lambda t: {"b": sessions(t)["b"], "s": min(4761, round(4761 * t / 2100))}),
    case("never-full", "FAIL", s_fn=lambda t: {"b": sessions(t)["b"], "s": round(t * 1.4)}),
    case("grow-after-full", "FAIL", daemon=lambda t: 20000 + 5 * min(t, 1200) + (6000 if t >= 1500 else 0)),
    case("legacy", "FAIL", legacy=True),
    case("closed-session", "PASS", extra_t=lambda t: {"c": {0: 0, 300: 2400, 600: 4761, 900: 4761, 1200: 4761}.get(t)}
         if t <= 1200 else {}),
    case("workers", "PASS", extra_t=workers),
    case("sawtooth", "PASS", s_fn=lambda t: {"b": sessions(t)["b"],
                                             "s": {0: 0, 300: 300, 600: 507, 900: 300}.get(t, 507)}),
    case("ops-short", "FAIL", ops=(199, 50, 20, 10)),
    case("no-growth", "PASS", s_fn=lambda t: {"b": 0, "s": 0}, daemon=lambda t: 20000),
    # The short soak: 600 s, the judged window at least 300 s (half the run), the counts scaled (33/8/3/2).
    case("short-full-early", "PASS", s_fn=short_sessions, daemon=lambda t: 20000 + 10 * min(t, 180), ops=SHORT_OPS,
         dur=600),
    case("short-full-late", "FAIL", s_fn=lambda t: {"b": 760 if t >= 60 else 0, "s": min(760, round(760 * t / 360))},
         ops=SHORT_OPS, dur=600),
    case("short-grow-after-full", "FAIL", s_fn=short_sessions,
         daemon=lambda t: 20000 + 10 * min(t, 180) + (6000 if t >= 420 else 0), ops=SHORT_OPS, dur=600),
    case("short-ops-short", "FAIL", s_fn=short_sessions, ops=(33, 8, 2, 2), dur=600),
    # libghostty's sawtooth (the band, 2026-12-06): the computed band, the first half's band, and growth alone.
    r2_case("ghostty-8017f64", "PASS", "8017f64", GHOSTTY),
    r2_case("ghostty-e47b335-1", "PASS", "e47b335-1", GHOSTTY),
    r2_case("ghostty-e47b335-2", "PASS", "e47b335-2", GHOSTTY),
    r2_case("ghostty-climbing", "FAIL", "e47b335-2", GHOSTTY, climb=True),
    r2_case("ghostty-early-band", "PASS", "8017f64", GHOSTTY_NO_GRID),
    r2_case("ghostty-early-climbing", "FAIL", "e47b335-2", GHOSTTY_NO_GRID, climb=True),
    r2_case("native-e47b335-1", "FAIL", "e47b335-1", "native"),
    r2_case("none-8017f64", "PASS", "8017f64", ""),
]


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", newline="\n") as f:
        f.write(text)


def main():
    expect = []
    for name, want, rows, legacy, dur, judge in CASES:
        if legacy:
            lines = [LEGACY] + [",".join(str(r[k]) for k in LEGACY.split(",")) for r in rows]
            write(os.path.join(HERE, "linux", name + ".csv"), "\n".join(lines) + "\n")
            wcols = WIN.replace(",sessions_rows", "").split(",")
            wlines = [",".join(wcols)] + [",".join(str(win_row(r).get(k, "")) for k in wcols) for r in rows]
            write(os.path.join(HERE, "windows", name + ".csv"), "\n".join(wlines) + "\n")
        else:
            cols = LIN.split(",")
            lines = [LIN] + [",".join(str(r.get(k, "")) for k in cols) for r in rows]
            write(os.path.join(HERE, "linux", name + ".csv"), "\n".join(lines) + "\n")
            wrows = [win_row(r) for r in rows]
            wcols = WIN.split(",")
            wlines = [WIN] + [",".join(str(r.get(k, "")) for k in wcols) for r in wrows]
            write(os.path.join(HERE, "windows", name + ".csv"), "\n".join(wlines) + "\n")
        expect.append(f"{name} {want} {dur} {judge}".rstrip())
    write(os.path.join(HERE, "expect.txt"), "\n".join(expect) + "\n")
    print(f"{len(CASES)} cases written")


if __name__ == "__main__":
    main()
