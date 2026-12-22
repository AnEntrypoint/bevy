import json
import os
import sys

import numpy as np
from PIL import Image

NOISE = 8
STRAY_PIXELS = 16
FLAT_STD = 8.0
MASKS = (("vegkinds3", "GRASS_EDGE_BUDGET", 3000), ("vegkinds6", "FAR_TREE_BUDGET", 4000))
NEEDS_MASKS = 3


def load(folder, name):
    path = os.path.join(folder, name + ".png")
    return np.asarray(Image.open(path).convert("RGB")).astype(np.int16) if os.path.exists(path) else None


def grown(mask):
    padded = np.pad(mask, 1)
    out = np.zeros_like(mask)
    for dy in range(3):
        for dx in range(3):
            out |= padded[dy:dy + mask.shape[0], dx:dx + mask.shape[1]]
    return out


def judge(folder, pose, settled):
    names = ("base_" + pose + "-" + pose, "new-" + pose)
    base, new = (load(folder, name) for name in names)
    if base is None or new is None:
        return "FAIL", "a shot is missing", False
    waiting = [name for name in names if not settled.get(name)]
    if waiting:
        return "FAIL", "never settled on one picture: " + ", ".join(waiting), False
    if min(float(base.std()), float(new.std())) < FLAT_STD:
        return "FAIL", "a flat picture (std %.1f, %.1f)" % (base.std(), new.std()), False
    if base.shape != new.shape:
        return "FAIL", "sizes differ: %s, %s" % (base.shape, new.shape), False
    change = np.abs(base - new).max(axis=2)
    over = change > NOISE
    seen = "%d px changed, %d over %d levels, most %d of %d px" % ((change > 0).sum(), over.sum(), NOISE, change.max(), change.size)
    if over.sum() <= STRAY_PIXELS and change.max() <= NOISE:
        return "PASS", seen, False
    if pose != "forest":
        return "FAIL", seen, False
    allowed = np.zeros(over.shape, dtype=bool)
    budget = 0
    for suffix, variable, default in MASKS:
        bare = load(folder, "new-forest-" + suffix)
        if bare is None or bare.shape != new.shape:
            return "FAIL", seen, True
        allowed |= grown((np.abs(new - bare).max(axis=2) > 0) | (np.abs(base - bare).max(axis=2) > 0))
        budget += int(os.environ.get(variable, default))
    outside = np.where(allowed, 0, change)
    inside = int((over & allowed).sum())
    seen += "; %d of them inside vegetation (budget %d), outside %d px over, most %d" % (inside, budget, (outside > NOISE).sum(), outside.max())
    good = (outside > NOISE).sum() <= STRAY_PIXELS and outside.max() <= NOISE and inside <= budget
    return ("PASS" if good else "FAIL"), seen, False


def main():
    folder, summary = sys.argv[1], sys.argv[2]
    settled = {}
    for line in open(summary):
        if "{" in line and line.startswith("PRESENT-FLOOR"):
            result = json.loads(line[line.index("{"):])
            settled[result["name"]] = result["ready"] and result["stable"] and not result["panic"]
    verdicts = [(pose, *judge(folder, pose, settled)) for pose in sys.argv[3:]]
    if any(masks for *_, masks in verdicts):
        return NEEDS_MASKS
    for pose, verdict, seen, _ in verdicts:
        print("IMAGES %s %s %s" % (verdict, pose, seen))
    return 0 if all(verdict == "PASS" for _, verdict, _, _ in verdicts) else 1


sys.exit(main())
