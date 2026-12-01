import glob
import json
import os
import sys
import numpy as np
from PIL import Image

ref_dir, cand_dir, oracle_path, out_path = sys.argv[1:5]
tol = float(sys.argv[5])
oracle = {}
for line in open(oracle_path):
    parts = line.split()
    if len(parts) == 2:
        oracle[int(parts[0])] = parts[1]
rows = []
fails = []
for ref in sorted(glob.glob(os.path.join(ref_dir, 'tick-*.png'))):
    name = os.path.basename(ref)
    tick = int(name[5:9])
    row = {'tick': tick, 'mae': None, 'sim_ticks': None, 'hash': None, 'hash_ok': None, 'alive': None, 'all_units': None, 'in_lane': None}
    rows.append(row)
    cand = os.path.join(cand_dir, name)
    if not os.path.exists(cand):
        fails.append(f'tick {tick}: frame missing')
        continue
    a = np.asarray(Image.open(ref).convert('RGB')).astype(np.float32)
    b = np.asarray(Image.open(cand).convert('RGB')).astype(np.float32)
    if a.shape != b.shape:
        fails.append(f'tick {tick}: shape {a.shape} vs {b.shape}')
        continue
    row['mae'] = round(float(np.abs(a - b).mean()), 3)
    if row['mae'] > tol:
        fails.append(f'tick {tick}: MAE {row["mae"]} over {tol}')
    state_path = os.path.join(cand_dir, f'tick-{tick:04d}.json')
    if not os.path.exists(state_path):
        fails.append(f'tick {tick}: state missing')
        continue
    st = json.load(open(state_path))
    row['sim_ticks'] = st.get('sim_ticks')
    row['hash'] = st.get('hash')
    row['alive'] = st.get('alive')
    row['all_units'] = st.get('all_units')
    row['in_lane'] = st.get('in_lane')
    want = oracle.get(row['sim_ticks'])
    row['hash_ok'] = want is not None and want == row['hash']
    if not row['hash_ok'] and tick > 0:
        fails.append(f'tick {tick}: state hash {row["hash"]} at sim tick {row["sim_ticks"]} differs from oracle {want}')
    if row['sim_ticks'] != tick:
        fails.append(f'tick {tick}: sim stepped to {row["sim_ticks"]}')
expected = len(range(0, 1281, 64))
if len(rows) != expected:
    fails.append(f'{len(rows)} of {expected} ticks present')
json.dump({'tolerance': tol, 'rows': rows, 'fails': fails, 'pass': not fails}, open(out_path, 'w'), indent=1)
for r in rows:
    print(f"tick {r['tick']:4d} mae {r['mae']} sim {r['sim_ticks']} hash_ok {r['hash_ok']} alive {r['alive']} all {r['all_units']} lane {r['in_lane']}")
for f in fails:
    print('FAIL', f)
print('LANE_CHECK', 'PASS' if not fails else 'FAIL', 'ticks', len(rows), 'tolerance', tol)
sys.exit(0 if not fails else 1)
