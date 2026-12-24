import test from 'node:test';
import assert from 'node:assert/strict';
import { makeInput } from './input.mjs';

const made = (inputs) => { const input = makeInput({ now: () => 5 }); input.bind(inputs); return input; };
const INPUTS = { axes: { moveX: { keys: 'a/d' }, zoom: { mouse: 'wheelY' }, lookX: { mouse: 'deltaX' } }, actions: { jump: { keys: ['space'] }, next: { mouse: 'wheelUp' }, fire: { mouse: 'left' }, save: { keys: ['s'], modifiers: ['ctrl'] }, buy: {} } };

test('a press between two ticks shows for exactly one tick, its release in the next', () => {
  const input = made(INPUTS);
  input.key('Space', true); input.key('Space', false);
  let state = input.take({});
  assert.deepEqual([state.pressed.jump, state.held.jump, state.released.jump, state.pressedAt.jump], [true, true, false, 5]);
  state = input.take({});
  assert.deepEqual([state.pressed.jump, state.held.jump, state.released.jump], [false, false, true]);
  state = input.take({});
  assert.equal(state.released.jump, false);
  assert.equal(input.moved, false);
});
test('two presses in one tick are two presses', () => {
  const input = made(INPUTS);
  for (let at = 0; at < 2; at += 1) { input.key('Space', true); input.key('Space', false); }
  let presses = 0;
  for (let at = 0; at < 6; at += 1) if (input.take({}).pressed.jump) presses += 1;
  assert.equal(presses, 2);
});
test('axes follow held keys and a key tapped inside a tick', () => {
  const input = made(INPUTS);
  input.key('KeyD', true);
  assert.equal(input.take({}).axes.moveX, 1);
  input.key('KeyA', true);
  assert.equal(input.take({}).axes.moveX, 0);
  input.key('KeyD', false); input.key('KeyA', false);
  assert.equal(input.take({}).axes.moveX, 0);
  input.key('KeyD', true); input.key('KeyD', false);
  assert.equal(input.take({}).axes.moveX, 1);
  assert.equal(input.take({}).axes.moveX, 0);
});
test('the wheel is an axis and a notch', () => {
  const input = made(INPUTS);
  input.wheel(0, -100, 1000);
  const state = input.take({});
  assert.equal(state.axes.zoom, 0.5);
  assert.equal(state.pressed.next, true);
});
test('a chord wants its modifier and a plain action refuses one', () => {
  const input = made(INPUTS);
  input.key('KeyS', true, 0);
  assert.equal(input.take({}).pressed.save, false);
  input.key('KeyS', false, 0);
  input.key('KeyS', true, 2);
  assert.equal(input.take({}).pressed.save, true);
  input.key('Space', true, 2);
  assert.equal(input.take({}).pressed.jump, false);
});
test('sendAction carries its data for one tick and an unknown name is told once', () => {
  const told = [], input = makeInput({ now: () => 1, tell: (text) => told.push(text) });
  input.bind(INPUTS);
  input.act('buy', { item: 'hat' });
  let state = input.take({});
  assert.equal(state.pressed.buy, true);
  assert.deepEqual(state.actionData.buy, { item: 'hat' });
  state = input.take({});
  assert.equal(state.actionData.buy, undefined);
  input.act('nope'); input.act('nope');
  assert.equal(told.length, 1);
});
test('a shut action lets go and stays silent', () => {
  const input = made(INPUTS);
  input.key('Space', true); input.take({});
  input.shut('jump', true);
  assert.equal(input.take({}).released.jump, true);
  input.key('Space', false); input.key('Space', true);
  assert.equal(input.take({}).pressed.jump, false);
});
test('a lost window lets go of all', () => {
  const input = made(INPUTS);
  input.key('Space', true); input.key('KeyD', true); input.take({});
  input.release();
  const state = input.take({});
  assert.deepEqual([state.held.jump, state.released.jump, state.axes.moveX], [false, true, 0]);
});
test('a pad drives the stick and its buttons', () => {
  const input = made(INPUTS), pad = { axes: [1, 0, 0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false, value: 0 })) };
  pad.buttons[0] = { pressed: true, value: 1 };
  input.pad(pad);
  const state = input.take({});
  assert.equal(state.axes.moveX, 1);
  assert.equal(state.pressed.jump, true);
  assert.equal(input.surface, 'gamepad');
});
test('the state is one object and a tick allocates no new tables', () => {
  const input = made(INPUTS), first = input.take({}), { axes, pressed } = first;
  assert.equal(input.take({}), first);
  assert.equal(first.axes, axes);
  assert.equal(first.pressed, pressed);
});
