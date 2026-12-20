const fs = require('fs');
const path = require('path');

const dirs = process.argv.slice(2);
const binMhz = Number(process.env.EQUAL_CLOCK_BIN_MHZ || 15);
const records = [];
for (const dir of dirs) {
  const runs = fs.existsSync(path.join(dir, 'gpu-clocks.jsonl')) ? fs.readFileSync(path.join(dir, 'gpu-clocks.jsonl'), 'utf8').trim().split('\n').filter(Boolean).map((line) => JSON.parse(line)) : [];
  const samples = runs.flatMap((run) => run.samples.filter(([at]) => at !== null).map(([at, sm]) => ({ at, sm })));
  for (const file of fs.readdirSync(dir).filter((name) => /^passes-.*\.jsonl$/.test(name))) {
    const arm = path.basename(dir) + ':' + file.replace(/^passes-|\.jsonl$/g, '');
    for (const line of fs.readFileSync(path.join(dir, file), 'utf8').trim().split('\n').filter(Boolean)) {
      const record = JSON.parse(line);
      const inside = samples.filter((sample) => sample.at >= record.windowStartMs && sample.at <= record.windowEndMs).map((sample) => sample.sm).sort((a, b) => a - b);
      if (!inside.length) continue;
      const median = inside[Math.floor(inside.length / 2)];
      records.push({ arm, pose: record.pose, mhz: Math.round(median / binMhz) * binMhz, main: record.mainOpaqueMedianMs });
    }
  }
}
const arms = [...new Set(records.map((record) => record.arm))];
const mean = (values) => values.reduce((sum, value) => sum + value, 0) / values.length;
for (const pose of [...new Set(records.map((record) => record.pose))]) {
  const mine = records.filter((record) => record.pose === pose);
  const clocks = [...new Set(mine.map((record) => record.mhz))].sort((a, b) => a - b);
  const shared = clocks.filter((mhz) => arms.every((arm) => mine.some((record) => record.arm === arm && record.mhz === mhz)));
  console.log('POSE ' + pose + ' clocks ' + JSON.stringify(Object.fromEntries(arms.map((arm) => [arm, mine.filter((record) => record.arm === arm).map((record) => record.mhz)]))));
  if (!shared.length) {
    console.log('  UNEQUAL no clock bin holds a repeat of every arm; these arms cannot be compared at this pose');
    continue;
  }
  for (const mhz of shared) {
    const row = arms.map((arm) => {
      const at = mine.filter((record) => record.arm === arm && record.mhz === mhz);
      return arm + ' ' + mean(at.map((record) => record.main)).toFixed(3) + ' ms (n ' + at.length + ')';
    });
    console.log('  EQUAL ' + mhz + ' MHz main pass: ' + row.join(' | '));
  }
}
