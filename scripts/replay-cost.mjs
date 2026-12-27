import fs from 'node:fs';
import { Session } from 'node:inspector/promises';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const [dir, name, history] = process.argv.slice(2);
if (!history) {
  console.error('usage: replay-cost.mjs <built web/game> <bevy-game-gl> <recorded match>');
  process.exit(2);
}
const TICKS_PER_ROUND = 4800;
const SHOWN = 45;
const game = await import(pathToFileURL(path.resolve(dir, name + '.js')).href);
const module = await WebAssembly.compile(fs.readFileSync(path.join(dir, name + '_bg.wasm')));
await game.default({ module_or_path: module });
const match = () => new game.RecordedMatch(fs.readFileSync('testdata/moba/moba.osdt'), fs.readFileSync('testdata/moba/attr_rules.txt', 'utf8'), fs.readFileSync(history));

const replay = (told) => {
  const recorded = match();
  const began = performance.now();
  let [all, ran] = [0, 0];
  do {
    const from = performance.now();
    ran = recorded.run(TICKS_PER_ROUND);
    all += ran;
    if (told && ran) console.log('WASM until minute ' + all / 960 + ': ' + ((performance.now() - from) / ran).toFixed(3) + ' ms a tick');
  } while (ran === TICKS_PER_ROUND);
  console.log('WASM REPLAYED ' + all + ' ticks in ' + ((performance.now() - began) / 1000).toFixed(2) + ' s, hash ' + recorded.hash());
};

replay(true);
const session = new Session();
session.connect();
await session.post('Profiler.enable');
await session.post('Profiler.start');
replay(false);
const { profile } = await session.post('Profiler.stop');
const own = new Map();
const took = new Map(profile.nodes.map(({ id }) => [id, 0]));
profile.samples.forEach((id, at) => took.set(id, took.get(id) + profile.timeDeltas[at]));
for (const { id, callFrame } of profile.nodes) own.set(callFrame.functionName, (own.get(callFrame.functionName) ?? 0) + took.get(id));
const whole = [...own.values()].reduce((sum, us) => sum + us, 0);
console.log('WASM SELF');
for (const [called, us] of [...own].sort((a, b) => b[1] - a[1]).slice(0, SHOWN)) console.log((us * 100 / whole).toFixed(2).padStart(6) + '%  ' + called.slice(0, 150));
