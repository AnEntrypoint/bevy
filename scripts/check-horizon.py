import json
import os
import re
import sys

import numpy as np
from PIL import Image

NOTCH_LIMIT = float(os.environ.get("HORIZON_NOTCH_MAX", "90"))
SATURATED = float(os.environ.get("HORIZON_SATURATED", "0.45"))
BAND_ROWS_LIMIT = float(os.environ.get("HORIZON_BAND_ROWS_MAX", "8"))
COLUMN_SHARE = float(os.environ.get("HORIZON_COLUMN_SHARE", "0.1"))
SKY_ROWS = 0.5
NOTCH_ROWS = 40
LUMA = np.array([0.2126, 0.7152, 0.0722])


def horizon_columns(image):
    height, width, _ = image.shape
    rows = int(height * SKY_ROWS)
    columns = []
    for x in range(width // 32, width - width // 32, 4):
        colour = np.median(image[:rows, x - 2:x + 3], axis=1)
        luma = colour @ LUMA
        steps = np.abs(np.diff(colour, axis=0)).max(axis=1)
        edges = np.nonzero(steps[4:] > 24)[0]
        if edges.size == 0:
            continue
        edge = int(edges[0]) + 4
        if edge < 12 or edge + NOTCH_ROWS + 4 >= rows:
            continue
        below = colour[edge + 1:edge + 1 + NOTCH_ROWS]
        sea = below[-8:].mean(axis=0)
        if sea[2] < sea[0] + 20:
            continue
        sky = colour[2:edge]
        top = sky.max(axis=1)
        saturated_rows = int(((top - sky.min(axis=1)) / np.maximum(top, 1) > SATURATED).sum())
        low = int(np.argmin(luma[edge - 4:edge + 1 + NOTCH_ROWS])) + edge - 4
        above_peak = luma[max(0, low - NOTCH_ROWS):low + 1].max()
        below_peak = luma[low:min(rows, low + 24)].max()
        columns.append((x, edge, float(min(above_peak, below_peak) - luma[low]), saturated_rows))
    return columns


def check(path):
    image = np.asarray(Image.open(path).convert("RGB")).astype(float)
    columns = horizon_columns(image)
    sampled = len(range(image.shape[1] // 32, image.shape[1] - image.shape[1] // 32, 4))
    if len(columns) < COLUMN_SHARE * sampled:
        return {"columns": len(columns), "judged": False}
    notches = np.array([column[2] for column in columns])
    bands = np.array([column[3] for column in columns])
    return {"columns": len(columns), "judged": True, "notch": round(float(np.median(notches)), 1), "band_rows": float(np.median(bands))}


def main():
    folder = sys.argv[1]
    pattern = re.compile(sys.argv[2] if len(sys.argv) > 2 else "pose=cruise")
    groups = {}
    for name in sorted(os.listdir(folder)):
        if name.endswith(".png") and pattern.search(name):
            groups.setdefault(re.sub(r"-\d+\.png$", "", name), []).append(name)
    failed = 0
    if not groups:
        print("HORIZON FAIL no shots")
        return 1
    for tag, names in groups.items():
        results = [(name, check(os.path.join(folder, name))) for name in names]
        judged = [(name, result) for name, result in results if result["judged"]]
        reasons = []
        if not judged:
            reasons.append("no shot shows sky meeting sea")
        for name, result in judged:
            if result["notch"] > NOTCH_LIMIT:
                reasons.append(f"{name}: a dark band {result['notch']} levels deep between sky and sea")
        band = float(np.median([result["band_rows"] for _, result in judged])) if judged else None
        if band is not None and band > BAND_ROWS_LIMIT:
            reasons.append(f"the median shot has {band:g} rows of saturated sky above the horizon")
        worst = {"notch": max((result["notch"] for _, result in judged), default=None), "median_band_rows": band}
        failed += bool(reasons)
        print(f"HORIZON {'FAIL' if reasons else 'PASS'} {tag} {json.dumps({'judged': len(judged), 'of': len(results), **worst})}" + (" " + "; ".join(reasons) if reasons else ""))
    return 1 if failed else 0


sys.exit(main())
