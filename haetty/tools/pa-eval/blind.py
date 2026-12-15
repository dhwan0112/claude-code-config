#!/usr/bin/env python3
import os, random, shutil, sys
from pathlib import Path
out = Path(sys.argv[1])
runs = Path(os.environ.get("PA_EVAL_ROOT", Path.home() / "build/pa-eval")) / "runs"
tasks = Path(__file__).resolve().parent / "tasks"
rng = random.Random(20261205)
key = []
for task in ["osc7", "lesson-rule"]:
    names = [f"{task}-{c}-{n}" for c in "AC" for n in "123"]
    rng.shuffle(names)
    for letter, name in zip("PQRSTU", names):
        d = out / task / letter
        d.mkdir(parents=True)
        for f in ["diff.patch", "commits.txt", "score.txt"]:
            shutil.copy(runs / name / f, d / f)
        key.append(f"{task}\t{letter}\t{name}")
    shutil.copy(tasks / f"{task}.txt", out / task / "TASK.txt")
Path(str(out) + ".key").write_text("\n".join(key) + "\n")
