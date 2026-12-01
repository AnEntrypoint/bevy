import glob
import json
import os
import sys
import numpy as np
from PIL import Image

ref_dir, cand_dir, out_path = sys.argv[1:4]
sky = np.array([29, 37, 44], dtype=np.float32)
rows = []
for state in sorted(glob.glob(os.path.join(cand_dir, 'tick-*.json'))):
    tick = int(os.path.basename(state)[5:9])
    st = json.load(open(state))
    ref = np.asarray(Image.open(os.path.join(ref_dir, f'tick-{tick:04d}.png')).convert('RGB')).astype(np.float32)
    cand = np.asarray(Image.open(os.path.join(cand_dir, f'tick-{tick:04d}.png')).convert('RGB')).astype(np.float32)
    mask = np.zeros(ref.shape[:2], dtype=bool)
    for box in st['boxes']:
        x0, y0, x1, y1 = [int(round(v)) for v in box['box']]
        mask[max(0, y0):max(0, y1), max(0, x0):max(0, x1)] = True
    flat_ground = np.array([67, 72, 12], dtype=np.float32)
    m = mask & (np.abs(cand - sky).sum(-1) > 30) & (np.abs(cand - flat_ground).sum(-1) > 40)
    per = []
    for box in st['boxes']:
        x0, y0, x1, y1 = [int(round(v)) for v in box['box']]
        bm = np.zeros(ref.shape[:2], dtype=bool)
        bm[max(0, y0):max(0, y1), max(0, x0):max(0, x1)] = True
        bm = bm & m
        if bm.sum():
            per.append({'model': box['model'], 'px': int(bm.sum()), 'ref_mean': [round(float(v), 1) for v in ref[bm].mean(0)], 'cand_mean': [round(float(v), 1) for v in cand[bm].mean(0)]})
    px = int(m.sum())
    mae = float(np.abs(ref - cand)[m].mean()) if px else None
    rows.append({'tick': tick, 'unit_px': px, 'unit_mae': round(mae, 3) if mae is not None else None,
                 'ref_mean': [round(float(v), 1) for v in ref[m].mean(0)] if px else None,
                 'cand_mean': [round(float(v), 1) for v in cand[m].mean(0)] if px else None, 'per_model': per})
json.dump(rows, open(out_path, 'w'), indent=1)
ok = [r for r in rows if r['unit_mae'] is not None]
print('UNITS ticks', len(rows), 'mean unit MAE', round(sum(r['unit_mae'] for r in ok) / len(ok), 2) if ok else None)
print('ref interior mean', ok[0]['ref_mean'] if ok else None, 'cand interior mean', ok[0]['cand_mean'] if ok else None)
