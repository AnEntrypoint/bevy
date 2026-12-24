import { readFileSync } from "node:fs";
import { Session } from "node:inspector";
import { createRequire } from "node:module";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const { readNames, labeler } = createRequire(import.meta.url)("../../scripts/lib/wasm-names.cjs");
const built = resolve(process.argv[2]), glue = await import(pathToFileURL(resolve(built, "jayzee_spawn.js"))), { memory } = await glue.default({ module_or_path: readFileSync(resolve(built, "jayzee_spawn_bg.wasm")) });
const label = labeler(readNames(resolve(built, "jayzee_spawn.names"))), session = new Session();
session.connect();
const ask = (method, params) => new Promise((done, fail) => session.post(method, params, (error, answer) => (error ? fail(error) : done(answer))));
const numbers = (count = 256) => new Float64Array(memory.buffer, glue.yard_numbers(count), count);

function body(yard, kind, at, half) {
  numbers().set([...at, 0, 0, 0, 1]);
  const one = glue.yard_body(yard, kind);
  numbers().set([0, half[1], 0, 0, 0, 0, 1, 0.5, 0, 0, 0]);
  glue.yard_part(yard, one, glue.yard_shape(0, ...half), 0, false);
  glue.yard_weigh(yard, one, 0, 1, false);
  return one;
}

async function measure(name, place) {
  const yard = glue.yard_new(0, -9.81, 0), all = [];
  numbers().fill(0xffffffff, 0, 32);
  glue.yard_layers(yard);
  body(yard, 0, [0, -1, 0], [200, 0.5, 200]);
  for (let i = 0; i < 2000; i++) all.push(body(yard, 2, place(i), [0.5, 0.5, 0.5]));
  for (let i = 0; i < 40; i++) glue.yard_step(yard, 1 / 60, 2);
  await ask("Profiler.enable");
  await ask("Profiler.setSamplingInterval", { interval: 200 });
  await ask("Profiler.start");
  let spent = 0;
  for (let i = 0; i < 120; i++) {
    for (const one of all) glue.yard_wake(yard, one);
    const from = performance.now();
    glue.yard_step(yard, 1 / 60, 2);
    spent += performance.now() - from;
  }
  const { profile } = await ask("Profiler.stop"), nodes = new Map(profile.nodes.map((node) => [node.id, node])), self = new Map();
  profile.samples.forEach((id, i) => { const key = label(nodes.get(id).callFrame); self.set(key, (self.get(key) ?? 0) + profile.timeDeltas[i] / 1000); });
  console.log(`${name}: ${(spent / 120).toFixed(2)} ms a step`);
  for (const [key, ms] of [...self].sort((a, b) => b[1] - a[1]).slice(0, 24)) console.log(`  ${(ms / 120).toFixed(3)} ${key}`);
  glue.yard_drop(yard);
}

await measure("2000 crates awake in 400 towers", (i) => [(i % 20) * 1.5, Math.floor(i / 400), Math.floor((i % 400) / 20) * 1.5]);
await measure("2000 crates awake in one pile", (i) => [(i % 20) * 1.02, Math.floor(i / 400) * 1.01, Math.floor((i % 400) / 20) * 1.02]);
