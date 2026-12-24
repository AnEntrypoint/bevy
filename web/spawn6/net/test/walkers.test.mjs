import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import test from 'node:test';
import { createPhysics } from '../../physics/index.mjs';
import { setEngine } from '../../physics/engine.mjs';
import { open, roomNamed, Table } from './table.mjs';

const wasm = new URL('../../../spawn/engine/spawn_bg.wasm', import.meta.url), glue = new URL('../../../spawn/engine/spawn.js', import.meta.url);
const skip = existsSync(wasm) && readFileSync(glue, 'utf8').includes('yard_strangers') ? false : 'no engine with yards in web/spawn/engine';

const walk = {
  update(ctx, dt) {
    const v = ctx.self.velocity;
    ctx.self.velocity = { x: ctx.self.state.way ?? 0, y: v.y - 24 * dt, z: 0 };
  },
};
const options = () => ({
  files: {},
  scripts: { 'scripts/walk.js': walk, 'scripts/land.js': { heightAt: () => 0 } },
  config: { player: { physics: { body: 'character' }, behavior: 'scripts/walk.js', state: {} } },
  places: { main: { config: { state: {}, worldBounds: { bottom: false }, terrain: { kind: 'heightmap', generator: 'scripts/land.js' } }, rows: [] } },
});

const seat = async (table, name, more = {}) => {
  const page = await open(table, name, { ...options(), ...more, wait: false });
  const kit = { world: page.world.world, ports: page.world.ports };
  page.world.ports.physics = createPhysics(kit);
  page.world.ports.physics.open();
  await table.until(() => page.ready || page.failed, 20000);
  if (page.failed) throw page.failed;
  return page;
};

test('two walkers start on one spot, one waits, walks and turns; nobody sinks on any page', { skip }, async () => {
  const engine = await import(glue);
  setEngine(engine, (await engine.default({ module_or_path: readFileSync(wasm) })).memory);
  const table = new Table(), host = await seat(table, 'host');
  const least = new Map(), own = (page) => page.world.row(page.id()), watch = (page) => {
    page.tick = () => {
      for (const one of table.pages) {
        const row = page.world.row(one.id());
        if (row) least.set(page.name + ' sees ' + one.name, Math.min(least.get(page.name + ' sees ' + one.name) ?? 0, page.world.feetOf(one.id())[1]));
      }
    };
  };
  watch(host);
  await table.run(2000);
  host.world.world.putTurn(own(host), { x: 0, y: 0.3826834, z: 0, w: 0.9238795 });
  await table.run(500);
  const joiner = await seat(table, 'joiner', { room: roomNamed(host) });
  watch(joiner);
  await table.run(3000);
  assert.deepEqual(host.world.faults, []);
  host.world.write(host.id(), 'state.way', 3);
  await table.run(4000);
  host.world.write(host.id(), 'state.way', 0);
  await table.run(1500);
  assert.ok(host.world.feetOf(host.id())[0] > 10, 'the host walked: ' + host.world.feetOf(host.id()));
  assert.ok(Math.abs(joiner.world.feetOf(host.id())[0] - host.world.feetOf(host.id())[0]) < 0.05, 'the joiner sees where it stands');
  assert.equal(least.size, 4);
  for (const [who, y] of least) assert.ok(y > -0.03, who + ' at ' + y);
});
