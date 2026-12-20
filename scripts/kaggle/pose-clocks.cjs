const fs = require('fs');
const path = require('path');

const [dir] = process.argv.slice(2);
const runs = fs.existsSync(path.join(dir, 'gpu-clocks.jsonl')) ? fs.readFileSync(path.join(dir, 'gpu-clocks.jsonl'), 'utf8').trim().split('\n').filter(Boolean).map((line) => JSON.parse(line)) : [];
const samples = runs.flatMap((run) => run.samples.filter(([at]) => at !== null).map(([at, sm, mem, reasons]) => ({ at, sm, mem, reasons })));
const results = fs.existsSync(path.join(dir, 'results.json')) ? JSON.parse(fs.readFileSync(path.join(dir, 'results.json'), 'utf8')) : {};
console.log('CLOCK-LOCK ' + JSON.stringify(results.clockLock || null));
for (const file of fs.readdirSync(dir).filter((name) => /^passes-.*\.jsonl$/.test(name))) {
  for (const line of fs.readFileSync(path.join(dir, file), 'utf8').trim().split('\n').filter(Boolean)) {
    const record = JSON.parse(line);
    const inside = samples.filter((sample) => sample.at >= record.windowStartMs && sample.at <= record.windowEndMs).map((sample) => sample.sm).sort((a, b) => a - b);
    const sm = inside.length ? { n: inside.length, min: inside[0], median: inside[Math.floor(inside.length / 2)], max: inside[inside.length - 1] } : null;
    console.log('POSE-CLOCK ' + JSON.stringify({ file, pose: record.pose, mainMs: +(record.mainOpaqueMedianMs || 0).toFixed(3), settledAfter: record.settledAfterFrames, sm }));
  }
}
