import test from 'node:test';
import assert from 'node:assert/strict';
import { PAUSES, clock, losses } from '../../device/again.mjs';
import { bringRelays } from '../wire.mjs';

function page(t, fails) {
  const scripts = [], pauses = [], lost = [], pause = clock.pause, tell = losses.tell;
  const head = { append(script) { scripts.push(script); setImmediate(() => (scripts.length > fails ? script.onload() : script.onerror())); } };
  globalThis.document = { head, createElement: () => ({ gone: false, remove() { this.gone = true; } }) };
  clock.pause = async (ms) => { pauses.push(ms); };
  losses.tell = (what) => lost.push(what);
  t.after(() => { delete globalThis.document; clock.pause = pause; losses.tell = tell; });
  return { scripts, pauses, lost };
}

test('the relay script that did not come is asked again', async (t) => {
  const { scripts, pauses, lost } = page(t, 2);
  await bringRelays();
  assert.deepEqual([scripts.map((s) => s.gone), pauses, lost], [[true, true, false], PAUSES.slice(0, 2), []]);
  assert.match(scripts[0].src, /vendor\/nostr-tools\/nostr\.bundle\.js$/);
});

test('a relay script that never comes is told as lost', async (t) => {
  const { scripts, pauses, lost } = page(t, Infinity);
  await assert.rejects(bringRelays(), TypeError);
  assert.deepEqual([scripts.length, pauses, lost.length], [PAUSES.length + 1, PAUSES, 1]);
});
