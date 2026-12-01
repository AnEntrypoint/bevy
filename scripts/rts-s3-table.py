import json
import os
import sys

out_dir = os.environ.get('RTS_OUT', '/workspace/tmp/bevy/next/s3/capture')
doc = 'docs/S3_RENDER_TABLE.md'
begin, end = '<!-- S3-TICKS:BEGIN -->', '<!-- S3-TICKS:END -->'
lanes = ['4.5', '12.5']
sections = []
ok = True
for lane in lanes:
    path = os.path.join(out_dir, f'check-{lane}.json')
    if not os.path.exists(path):
        print('MISSING', path)
        ok = False
        continue
    check = json.load(open(path))
    rows = check['rows']
    maes = [r['mae'] for r in rows if r['mae'] is not None]
    lines = [f'### Lane {lane}', '', f'Ticks checked: {len(rows)} of 21. Tolerance (mean absolute error, 0-255): {check["tolerance"]}. Verdict: {"PASS" if check["pass"] else "FAIL"}.', '',
             '| Tick | MAE | Sim tick | Hash = oracle | Alive | All units | In lane |', '|---|---|---|---|---|---|---|']
    for r in rows:
        hash_cell = 'yes' if r['hash_ok'] else ('start state, see note' if r['tick'] == 0 else 'no')
        lines.append(f"| {r['tick']} | {r['mae']} | {r['sim_ticks']} | {hash_cell} | {r['alive']} | {r['all_units']} | {r['in_lane']} |")
    if maes:
        lines += ['', f'Mean MAE {sum(maes) / len(maes):.2f}, max {max(maes):.2f} at tick {max(rows, key=lambda r: r["mae"] or 0)["tick"]}, min {min(maes):.2f}.']
    if check['fails']:
        lines += ['', 'Failures:'] + [f'- {f}' for f in check['fails']]
        ok = ok and check['pass']
    else:
        ok = ok and check['pass']
    sections.append('\n'.join(lines))
text = open(doc).read()
if begin in text and end in text:
    head, rest = text.split(begin, 1)
    _, tail = rest.split(end, 1)
else:
    raise SystemExit('S3 table markers missing in ' + doc)
body = begin + '\n\n' + '\n\n'.join(sections) + '\n\n' + end
open(doc, 'w').write(head + body + tail)
print('S3_TABLE', 'PASS' if ok else 'FAIL', 'written', doc)
sys.exit(0 if ok else 1)
