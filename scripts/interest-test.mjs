import { test } from 'node:test';
import assert from 'node:assert/strict';
import { visibleSet, deltaFor, applyDelta, encodeSnapshot, decodeSnapshot } from '../web/bridge/interest.mjs';

const RADIUS2 = 100 * 100;

const world = (seed, count) => {
  let s = seed;
  const next = () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s; };
  return Array.from({ length: count }, (_, id) => ({ id, x: next() % 2000 - 1000, y: next() % 2000 - 1000, hp: next() % 256, owner: id % 2 }));
};

test('a recipient never receives an entity outside its view', () => {
  const entities = world(7, 400);
  const player = { x: 0, y: 0, owner: 0 };
  const view = visibleSet(player, entities, RADIUS2);
  const delta = deltaFor(new Map(), view);
  const sent = new Set(delta.upserts.map((e) => e.id));
  for (const entity of entities) {
    const inside = entity.owner === 0 || entity.x * entity.x + entity.y * entity.y <= RADIUS2;
    assert.equal(sent.has(entity.id), inside, 'entity ' + entity.id);
  }
});

test('an applied delta reproduces the recipient view tick by tick', () => {
  let entities = world(11, 300);
  const player = { x: 0, y: 0, owner: 0 };
  let previous = visibleSet(player, entities, RADIUS2);
  const received = new Map();
  applyDelta(received, deltaFor(new Map(), previous));
  for (let tick = 1; tick <= 30; tick += 1) {
    entities = entities.map((e) => (e.id % 5 === tick % 5 ? { ...e, x: e.x + 37, hp: (e.hp + 1) % 256 } : e));
    const next = visibleSet(player, entities, RADIUS2);
    const delta = deltaFor(previous, next);
    const wire = decodeSnapshot(encodeSnapshot(tick, delta));
    assert.equal(wire.tick, tick);
    applyDelta(received, wire.delta);
    assert.deepEqual([...received.values()].sort((a, b) => a.id - b.id), [...next.values()].sort((a, b) => a.id - b.id), 'tick ' + tick);
    previous = next;
  }
});

test('an unchanged view sends an empty delta', () => {
  const entities = world(3, 50);
  const player = { x: 0, y: 0, owner: 0 };
  const view = visibleSet(player, entities, RADIUS2);
  const delta = deltaFor(view, visibleSet(player, entities, RADIUS2));
  assert.equal(delta.upserts.length + delta.removes.length, 0);
});
