import json
import sys
import numpy as np
from PIL import Image

ref = np.asarray(Image.open(sys.argv[1]).convert('RGB')).astype(np.float32)
ours_img = Image.open(sys.argv[2]).convert('RGB')
diff_out = sys.argv[3]
state_path = sys.argv[4] if len(sys.argv) > 4 else None
if ours_img.size != (ref.shape[1], ref.shape[0]):
    print('SIZE MISMATCH', ours_img.size, ref.shape[1], ref.shape[0])
    sys.exit(1)
o = np.asarray(ours_img).astype(np.float32)
d = np.abs(ref - o)
H, W = ref.shape[0], ref.shape[1]
print('size', W, 'x', H)
print('MAE overall', round(float(d.mean()), 2), 'per-channel R G B', d.reshape(-1, 3).mean(0).round(2))
sky = np.zeros((H, W), bool)
sky[:int(0.30 * H)] = True
lum = ref.mean(2)
ref_terrain = (ref[..., 1] > ref[..., 2] + 15) & (ref[..., 1] > ref[..., 0]) & (lum > 30)
units = np.zeros((H, W), bool)
boxes = []
if state_path:
    state = json.load(open(state_path))
    boxes = state.get('boxes', [])
def clamp(value, low, high):
    return min(max(value, low), high)

for entry in boxes:
    x0, y0, x1, y1 = entry['box']
    left, right = clamp(int(x0), 0, W), clamp(int(np.ceil(x1)), 0, W)
    top, bottom = clamp(int(y0), 0, H), clamp(int(np.ceil(y1)), 0, H)
    if right > left and bottom > top:
        units[top:bottom, left:right] = True
terrain = ref_terrain & ~sky & ~units
other = ~(sky | terrain | units)
source = 'projected boxes' if boxes else 'no boxes (state missing)'
BANDS = {'sky': 0.1, 'terrain': 8.0, 'units': 21.0, 'other': 8.5}
failures = []
for key, name, m in [('sky', 'sky top 30%', sky), ('terrain', 'terrain', terrain), ('units', 'units (%s, %d)' % (source, len(boxes)), units), ('other', 'other', other)]:
    if m.sum():
        mae = float(d[m].mean())
        print(f'{name:40s} share {m.mean()*100:5.1f}%  MAE {mae:7.2f}  channel MAE {d[m].reshape(-1,3).mean(0).round(1)}  band {BANDS[key]}')
        if key != 'sky' and mae > BANDS[key]:
            failures.append(f'{key} {mae:.2f} > {BANDS[key]}')
print('mean RGB ref other', ref[other].mean(0).round(1), 'ours other', o[other].mean(0).round(1))
Image.fromarray(np.clip(d * 3, 0, 255).astype(np.uint8)).save(diff_out)
print('REGION_GATE', 'PASS' if not failures else 'FAIL', '; '.join(failures) if failures else 'all regions within band')
sys.exit(0 if not failures else 1)
