import sys
import numpy as np
from PIL import Image
ref = np.asarray(Image.open(sys.argv[1]).convert('RGB')).astype(np.float32)
ours = Image.open(sys.argv[2]).convert('RGB')
if ours.size != (ref.shape[1], ref.shape[0]):
    print('SIZE MISMATCH', ours.size, ref.shape[1], ref.shape[0]); sys.exit(1)
o = np.asarray(ours).astype(np.float32)
d = np.abs(ref - o)
H = ref.shape[0]
print('size', ref.shape[1], 'x', H)
print('MAE overall', d.mean().round(2), 'per-channel R G B', d.reshape(-1, 3).mean(0).round(2))
print('within 0.5 (fraction of pixels with mean abs err <= 0.5):', (d.mean(2) <= 0.5).mean().round(4))
lum = ref.mean(2)
sky = np.zeros(lum.shape, bool); sky[:int(0.30 * H)] = True
ref_terrain = (ref[..., 1] > ref[..., 2] + 15) & (ref[..., 1] > ref[..., 0]) & (lum > 30)
units = (o.mean(2) > 200) & ~sky
terrain = ref_terrain & ~sky & ~units
other = ~(sky | terrain | units)
for name, m in [('sky top 30%', sky), ('terrain', terrain), ('units (bright in ours)', units), ('other', other)]:
    if m.sum():
        print(f'{name:24s} share {m.mean()*100:5.1f}%  MAE {d[m].mean():7.2f}  channel MAE {d[m].reshape(-1,3).mean(0).round(1)}')
print('mean RGB ref sky', ref[sky].mean(0).round(1), 'ours sky', o[sky].mean(0).round(1))
print('mean RGB ref terrain', ref[terrain].mean(0).round(1), 'ours terrain', o[terrain].mean(0).round(1))
print('mean RGB ref other', ref[other].mean(0).round(1), 'ours other', o[other].mean(0).round(1))
Image.fromarray(np.clip(d * 3, 0, 255).astype(np.uint8)).save(sys.argv[3])
