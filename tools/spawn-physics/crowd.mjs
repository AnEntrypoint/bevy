import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { start, main } from "../../web/spawn6/world/test/site.mjs";
import { setEngine, desk } from "../../web/spawn6/physics/engine.mjs";
import { createPhysics } from "../../web/spawn6/physics/index.mjs";

const built = resolve(process.argv[2]), glue = await import(pathToFileURL(resolve(built, "jayzee_spawn.js"))), { memory } = await glue.default({ module_or_path: readFileSync(resolve(built, "jayzee_spawn_bg.wasm")) });
setEngine(glue, memory);
const PEOPLE = 121, HOUSES = 500, WARM = 90, TICKS = 300, DT = 1 / 30;
const step = desk.engine.yard_step;
let inside = 0;
desk.engine = { ...glue, yard_step(...given) { const from = performance.now(), out = step(...given); inside += performance.now() - from; return out; } };
const hill = (x, z) => 2 * Math.sin(x / 17) + 1.5 * Math.cos(z / 13);
const rows = [
  ...Array.from({ length: HOUSES }, (_, i) => { const x = (i % 25) * 9 - 108, z = Math.floor(i / 25) * 11 - 105; return { id: `house${i}`, primitive: { kind: "box", width: 2, height: 4, depth: 2 }, physics: "static", feetPosition: { x, y: hill(x, z) - 1, z } }; }),
  ...Array.from({ length: PEOPLE }, (_, i) => { const x = (i % 11) * 4 - 22, z = Math.floor(i / 11) * 4 - 20; return { id: `man${i}`, physics: { body: "character" }, feetPosition: { x, y: hill(x, z) + 0.5, z } }; }),
];
const kit = { ports: {} }, begun = await start({ places: main(rows, { terrain: { kind: "heightmap", generator: "scripts/land.js" } }), scripts: { "scripts/land.js": { heightAt: ({ x, z }) => hill(x, z) } } }, { ports: kit.ports, joins: false }), { world } = begun;
kit.world = world;
const physics = (kit.physics = kit.ports.physics = createPhysics(kit));
physics.open();
const people = Array.from({ length: PEOPLE }, (_, i) => world.row(`man${i}`)), handles = people.map((row) => world.handle(row));

function measure(name, share, ticks = TICKS) {
  const all = [], solved = [], from0 = people.map((row) => [...world.columns.feet.subarray(row.num * 3, row.num * 3 + 3)]);
  for (let t = 0; t < WARM + ticks; t++) {
    handles.forEach((one, i) => { if (i < PEOPLE * share) { const a = i + Math.floor((t + i) / 40) * 1.3; one.velocity = { x: Math.cos(a) * 1.6, y: -2, z: Math.sin(a) * 1.6 }; } else if (t === 0) one.velocity = { x: 0, y: -2, z: 0 }; });
    inside = 0;
    const from = performance.now();
    physics.step(DT, "main");
    if (t >= WARM) { all.push(performance.now() - from); solved.push(inside); }
  }
  const at = (list, share) => [...list].sort((a, b) => a - b)[Math.min(list.length - 1, Math.floor(list.length * share))].toFixed(3);
  const went = people.filter((row, i) => Math.hypot(world.columns.feet[row.num * 3] - from0[i][0], world.columns.feet[row.num * 3 + 2] - from0[i][2]) > 0.05).length;
  console.log(`${name}: step median ${at(all, 0.5)} p99 ${at(all, 0.99)} ms, of it the engine median ${at(solved, 0.5)} p99 ${at(solved, 0.99)} ms, ${went} of ${PEOPLE} went somewhere`);
  return +at(all, 0.5);
}

const walking = measure("121 characters walk", 1), resting = measure("121 characters stand", 0);
measure("30 walk and 91 stand", 0.25);
const grounded = handles.filter((one) => one.grounded).length;
console.log(`${grounded} of ${PEOPLE} stand on the ground; ${begun.faults.length} faults`);
if (begun.faults.length > 0 || grounded < PEOPLE * 0.95 || walking > 4 || resting > 0.2) { console.log("CROWD FAIL: more than 4 ms walking or 0.2 ms standing, or people off the ground"); process.exitCode = 1; }
