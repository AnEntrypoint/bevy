import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const [statePath] = process.argv.slice(2);
const host = JSON.parse(fs.readFileSync(statePath, 'utf8')).host;
const wasm = await import(path.join(root, 'web/wasm-duel/bevy-duel-wasm.js'));
wasm.initSync({ module: fs.readFileSync(path.join(root, 'web/wasm-duel/bevy-duel-wasm_bg.wasm')) });

const duel = wasm.Duel.live();
const byTick = new Map();
for (const row of host.orderLog) {
  const [t, player, cmd, unit, x, y, ok] = row;
  if (!byTick.has(t)) byTick.set(t, []);
  byTick.get(t).push({ player, cmd, unit, x, y, ok: ok === 1 });
}
const checkpoints = new Map(host.checkpoints);
const problems = [];
let accepted = 0;
let refused = 0;
for (let t = 0; t < host.ticks; t += 1) {
  for (const o of byTick.get(t) || []) {
    const got = duel.apply(o.unit, o.cmd, o.x, o.y);
    if (got !== o.ok) problems.push('tick ' + t + ': order on unit ' + o.unit + ' accepted ' + got + ', log says ' + o.ok);
    if (got) accepted += 1; else refused += 1;
  }
  duel.advance();
  const want = checkpoints.get(duel.tick());
  if (want !== undefined && duel.hash() !== want) problems.push('checkpoint tick ' + duel.tick() + ': ' + duel.hash() + ' vs ' + want);
}
const final = duel.hash();
if (final !== host.finalHash) problems.push('final hash ' + final + ' vs run ' + host.finalHash);
if (duel.tick() !== host.ticks) problems.push('replay stopped at tick ' + duel.tick());
for (const p of problems) console.log('PROBLEM', p);
console.log('LIVE_REPLAY', problems.length ? 'FAIL' : 'PASS', 'ticks', duel.tick(), 'orders accepted', accepted, 'refused', refused, 'final', final, 'checkpoints', checkpoints.size);
process.exit(problems.length ? 1 : 0);
