import test from 'node:test';
import assert from 'node:assert/strict';
import { heavyAtOnce, makeProgram, settlePrograms, refine, sweepPrograms } from './programs.mjs';
import { desk } from './desk.mjs';

test('fewer heavy programs are made at once on a machine with little memory, and four where memory is ample or unsaid', () => {
  assert.deepEqual([0.25, 1, 2, 4, 6, 8, 16, 32, undefined].map(heavyAtOnce), [1, 1, 1, 2, 3, 4, 4, 4, 4]);
});

test('a rewritten program draws until its source as written has built, one at a time, when nothing else is being built', () => {
  const states = new Map(), asked = [], dropped = [];
  desk.engine = { draw_program: (id, state, wgsl) => { asked.push(wgsl); states.set(id, 0); }, draw_program_state: (id) => states.get(id), draw_drop: (kind, id) => dropped.push(id) };
  const first = makeProgram('s', 'short one', 'a', false, 'long one'), second = makeProgram('s', 'short two', 'b', false, 'long two');
  const before = [first.id, second.id], start = performance.now();
  refine(start);
  assert.deepEqual(asked, ['short one', 'short two']);
  for (const id of before) states.set(id, 1);
  settlePrograms();
  refine(performance.now() + 1000);
  assert.equal(asked.length, 2);
  refine(start + 60000);
  refine(start + 60001);
  assert.deepEqual(asked.slice(2), ['long one']);
  assert.equal(first.id, before[0]);
  const built = [...states.keys()].at(-1), gen = desk.gen;
  states.set(built, 1);
  refine(start + 60002);
  assert.equal(first.id, built);
  assert.ok(desk.gen > gen);
  assert.deepEqual(asked.slice(2), ['long one', 'long two']);
  states.set([...states.keys()].at(-1), 2);
  refine(start + 60003);
  assert.equal(second.id, before[1]);
  assert.equal(asked.length, 4);
  desk.frame += 4000;
  sweepPrograms(new Set());
  assert.ok([built, before[0], before[1]].every((id) => dropped.includes(id)));
});
