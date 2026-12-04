import json, sys
import numpy as np
from PIL import Image
img = np.asarray(Image.open(sys.argv[1]).convert('RGB')).astype(int)
points = json.load(open(sys.argv[2]))
out = []
for p in points:
    x, y = int(round(p['x'])), int(round(p['y']))
    patch = img[max(0, y - 2):y + 3, max(0, x - 2):x + 3].reshape(-1, 3)
    want = np.array(p['rgb'])
    near = np.abs(patch - want).sum(axis=1) < 60
    out.append({'id': p['id'], 'x': x, 'y': y, 'matched': bool(near.any()), 'pixel': [int(v) for v in img[y, x]] if 0 <= y < img.shape[0] and 0 <= x < img.shape[1] else None})
print(json.dumps(out))
