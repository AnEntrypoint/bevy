import json, statistics, sys
rows = json.load(open(sys.argv[1]))
v = [r['unit_mae'] for r in rows if r['unit_mae'] is not None]
print('ticks', len(rows), 'mean unit MAE', round(statistics.mean(v), 2), 'min', min(v), 'max', max(v))
r = [x for x in rows if x['tick'] == 64][0]
print('tick 64', r['unit_mae'])
for m in r.get('per_model', []):
    print('  ', m['model'], 'px', m['px'], 'reference', m['ref_mean'], 'ours', m['cand_mean'])
