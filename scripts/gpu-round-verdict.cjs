'use strict';
const fs = require('fs');
const path = require('path');

const [dir, nvidiaList, amdList] = process.argv.slice(2);
const posesFor = { nvidia: (nvidiaList || 'flight,orbit,high').split(','), amd: (amdList || 'flight,orbit').split(',') };
const scored = new Set(['high', 'low', 'shoreline']);
const hitchRows = (() => { try { return JSON.parse(fs.readFileSync(path.join(dir, 'hitch.json'), 'utf8')); } catch { return []; } })();
const summary = (() => { try { return fs.readFileSync(path.join(dir, 'summary.txt'), 'utf8'); } catch { return ''; } })();
const hidden = (() => { try { return fs.readFileSync(path.join(dir, 'hidden.txt'), 'utf8'); } catch { return ''; } })();
const runs = {};
for (const gpu of ['nvidia', 'amd']) {
  let text = '';
  try { text = fs.readFileSync(path.join(dir, 'batch-round-' + gpu + '.txt'), 'utf8'); } catch {}
  for (const line of text.split('\n')) {
    if (!line.startsWith('GATE_RUN ')) continue;
    const run = JSON.parse(line.slice('GATE_RUN '.length));
    runs[run.name] = run;
  }
}
const failures = [];
const rows = [];
for (const gpu of ['nvidia', 'amd']) {
  for (const pose of posesFor[gpu].map((p) => p.trim()).filter(Boolean)) {
    const name = 'round-' + gpu + '-' + pose;
    const run = runs[name];
    const problems = [];
    if (!run) problems.push('no GATE_RUN');
    else if (run.error) problems.push('error ' + run.error);
    else if (!run.stats) problems.push('no stats');
    if (scored.has(pose)) {
      const line = summary.split('\n').find((l) => l.startsWith('REGION round ' + gpu + ' ' + pose + ' '));
      if (!line) problems.push('no region score');
      else if (/MISSING/.test(line)) problems.push('screenshot missing');
      else if (!/ overall /.test(line) || / FAIL /.test(line)) problems.push('region score FAIL: ' + line.slice(-60));
    }
    if (pose === 'flight') {
      const row = hitchRows.find((r) => r.name === name);
      if (!row) problems.push('no hitch verdict');
      else if (row.verdict !== 'PASS') problems.push('hitch ' + row.verdict + ' (flight p99 ' + row.flightP99 + ' vs ceiling ' + row.ceiling + ')');
    }
    rows.push({ name, problems });
    if (problems.length) failures.push(name + ': ' + problems.join('; '));
  }
}
if (!/FAST_RC 0/.test(summary)) failures.push('fast capture did not exit 0');
const hiddenVerdict = (hidden.match(/REAL_HIDDEN (\{.*\})/) || [])[1];
const hiddenPass = hiddenVerdict && JSON.parse(hiddenVerdict).verdict === 'PASS';
if (!hiddenPass) failures.push('real hidden tab not PASS');
process.stdout.write(JSON.stringify({ rows, hidden: hiddenPass ? 'PASS' : 'FAIL', failures }, null, 2) + '\n');
process.exit(failures.length ? 1 : 0);
