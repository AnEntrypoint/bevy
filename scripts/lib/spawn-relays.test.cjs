'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { EventEmitter } = require('node:events');
const { judgeRelays, watchRelays } = require('./spawn-relays.cjs');

const refused = (relay) => "error WebSocket connection to '" + relay + "' failed: Error during WebSocket handshake: Unexpected response code: 503";
const seen = (relays) => {
  const page = new EventEmitter(), heard = watchRelays(page);
  for (const [address, isAnswering] of relays) {
    const socket = Object.assign(new EventEmitter(), { url: () => address });
    page.emit('websocket', socket);
    if (isAnswering) socket.emit('framereceived', {});
  }
  return heard;
};

test('one refusing relay is a warning while another answers', () => {
  const judged = judgeRelays([refused('wss://bad.example/'), 'thrown Error: broken'], seen([['wss://bad.example', false], ['wss://good.example', true]]));
  assert.deepEqual(judged, { faults: ['thrown Error: broken'], warnings: [refused('wss://bad.example/')] });
});

test('relays that all stay silent fail the check', () => {
  const judged = judgeRelays([refused('wss://bad.example/')], seen([['wss://bad.example', false], ['wss://mute.example', false]]));
  assert.deepEqual(judged.warnings, []);
  assert.equal(judged.faults.length, 2);
  assert.match(judged.faults[1], /^no relay answered: wss:\/\/bad\.example\/ wss:\/\/mute\.example\/$/);
});

test('a page that asks no relay has nothing to judge', () => {
  assert.deepEqual(judgeRelays([], seen([])), { faults: [], warnings: [] });
});
