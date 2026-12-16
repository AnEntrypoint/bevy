'use strict';
const fs = require('fs');
const files = process.argv.slice(2);
const round = (v) => Math.round(v * 100) / 100;
const rows = [];
for (const file of files) {
  for (const line of fs.readFileSync(file, 'utf8').split('\n')) {
    if (!line.startsWith('GATE_RUN ')) continue;
    const run = JSON.parse(line.slice('GATE_RUN '.length));
    if (run.error || !run.stats) { rows.push({ name: run.name || file, verdict: 'NO_STATS', error: run.error || 'missing' }); continue; }
    const idleP99 = run.stats.idle.p99;
    const ceiling = Math.min(idleP99 + 1.0, 2.0 * idleP99);
    const flightP99 = run.stats.flight.p99;
    const flightMax = run.stats.flight.max;
    rows.push({
      name: run.name,
      idleP99: round(idleP99), ceiling: round(ceiling),
      flightP99: round(flightP99), flightMax: round(flightMax),
      flightP99UnderCeiling: flightP99 <= ceiling,
      overTwiceIdleP99: run.stats.overTwiceIdleP99,
      verdict: flightP99 <= ceiling ? 'PASS' : 'OVER',
    });
  }
}
process.stdout.write(JSON.stringify(rows, null, 2) + '\n');
