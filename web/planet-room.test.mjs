import assert from 'node:assert/strict';
import { test } from 'node:test';

class FakeElement {
  constructor(tagName) {
    this.tagName = tagName.toUpperCase();
    this.children = [];
    this.style = {};
    this.attributes = {};
    this.listeners = {};
    this.textContent = '';
    const classes = new Set();
    this.classList = { add: (name) => classes.add(name), remove: (name) => classes.delete(name), contains: (name) => classes.has(name) };
  }
  appendChild(child) { this.children.push(child); return child; }
  setAttribute(name, value) { this.attributes[name] = value; }
  addEventListener(name, listener) { this.listeners[name] = listener; }
  getBoundingClientRect() { return { left: 0, top: 0, width: 960, height: 600 }; }
}

const onPage = {};
const head = new FakeElement('head');
globalThis.window = globalThis;
globalThis.addEventListener = (name, listener) => { onPage[name] = listener; };
globalThis.document = { hidden: false, head, pointerLockElement: null, createElement: (tag) => new FakeElement(tag), addEventListener() {} };
const { openPlanetRoom } = await import('./planet-room.mjs');

const find = (parent, className) => parent.children.find((child) => child.className === className);
const opened = (t) => {
  t.mock.timers.enable({ apis: ['setTimeout', 'setInterval'] });
  delete globalThis.__planetLiving;
  const [stage, canvas] = [new FakeElement('div'), new FakeElement('canvas')];
  openPlanetRoom({ query: new URLSearchParams('play=1'), stage, canvas });
  const panel = stage.children[0];
  const lit = () => find(panel, 'tools').children.filter((button) => button.attributes['aria-pressed'] === 'true').map((button) => button.textContent);
  const press = (key, code) => onPage.keydown({ key, code, preventDefault() {} });
  const wheel = (deltaY, timeStamp) => canvas.listeners.wheel({ deltaY, timeStamp, preventDefault() {} });
  return { panel, lit, press, wheel, hint: find(panel, 'hint'), room: globalThis.__planetRoom, ready: () => { globalThis.__planetLiving = { ready: true, players: [] }; t.mock.timers.tick(250); } };
};

test('the tool bar lights the tool in the hand, whatever put it there', (t) => {
  const { lit, room } = opened(t);
  assert.deepEqual(lit(), ['Dig']);
  room.takeInput = () => [0, 0, 0, 0, 0, 0, 0, 1, 0, 0];
  room.hold(1);
  assert.deepEqual(lit(), ['Chop']);
  room.hold(3);
  assert.deepEqual(lit(), ['Douse']);
});

test('keys, buttons and the wheel ask for a tool', (t) => {
  const { panel, press, wheel, room } = opened(t);
  const asked = () => room.takeInput()[7];
  press('3', 'Digit3');
  assert.equal(asked(), 2);
  find(panel, 'tools').children[1].listeners.click();
  assert.equal(asked(), 1);
  wheel(100, 1000);
  assert.equal(asked(), 2);
  wheel(100, 1040);
  assert.equal(asked(), 2);
  wheel(-100, 1400);
  wheel(-100, 1800);
  wheel(-100, 2200);
  assert.equal(asked(), 3);
});

test('the help waits for the world and fades after eight seconds without a hand on the controls', (t) => {
  const { hint, room, ready } = opened(t);
  t.mock.timers.tick(30000);
  assert.equal(hint.classList.contains('gone'), false);
  ready();
  room.takeInput();
  t.mock.timers.tick(7900);
  assert.equal(hint.classList.contains('gone'), false);
  t.mock.timers.tick(200);
  assert.equal(hint.classList.contains('gone'), true);
});

test('the help fades at the first input and a later message is shown again', (t) => {
  const { hint, room, press, ready } = opened(t);
  ready();
  press('w', 'KeyW');
  room.takeInput();
  t.mock.timers.tick(1);
  assert.equal(hint.classList.contains('gone'), true);
  room.say('Nothing to dig here.');
  assert.equal(hint.classList.contains('gone'), false);
  t.mock.timers.tick(5000);
  assert.equal(hint.classList.contains('gone'), true);
});
