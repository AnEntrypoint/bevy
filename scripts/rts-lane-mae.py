import glob
import os
import sys
import numpy as np
from PIL import Image

ref_dir, cand_dir = sys.argv[1], sys.argv[2]
tol = float(sys.argv[3]) if len(sys.argv) > 3 else None
rows = []
for ref in sorted(glob.glob(os.path.join(ref_dir, 'tick-*.png'))):
    name = os.path.basename(ref)
    cand = os.path.join(cand_dir, name)
    if not os.path.exists(cand):
        rows.append((name, None))
        continue
    a = np.asarray(Image.open(ref).convert('RGB')).astype(np.float32)
    b = np.asarray(Image.open(cand).convert('RGB')).astype(np.float32)
    if a.shape != b.shape:
        rows.append((name, 'shape'))
        continue
    rows.append((name, float(np.abs(a - b).mean())))
vals = [v for _, v in rows if isinstance(v, float)]
for name, v in rows:
    print(name, 'MISSING' if v is None else v if isinstance(v, str) else f'{v:.2f}')
if vals:
    print('FRAMES', len(vals), 'MEAN', round(sum(vals) / len(vals), 2), 'MAX', round(max(vals), 2), 'MIN', round(min(vals), 2))
