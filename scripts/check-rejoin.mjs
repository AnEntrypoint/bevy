import assert from 'node:assert/strict';
import test from 'node:test';
import { WireweaveTransport } from '../web/shell/net.mjs';
import { SlowTable } from './lib/slow-peers.mjs';

const LIMIT_MS = 300000;

async function rejoin({ hostOffers = false, hostFrameMs = 0, joinerFrameMs = 0, politely = true, prepare = () => {} }) {
  const table = new SlowTable(WireweaveTransport, { hostOffers });
  try {
    const host = table.open('host');
    const before = table.open('joiner');
    assert.ok((await table.until(() => table.joined(host, before), LIMIT_MS)) < 30, 'the first page joins');
    await table.run(10000);
    host.transport.takeChanges();
    host.frameMs = hostFrameMs;
    if (politely) {
      before.transport.leave();
      await table.run(500);
    }
    before.die();
    prepare(table);
    const after = table.open('joiner', joinerFrameMs);
    const seconds = await table.until(() => table.joined(host, after), LIMIT_MS);
    await table.run(120000);
    const changes = host.transport.takeChanges();
    return { seconds, stays: table.joined(host, after), errors: host.errors, changes, peers: host.transport.peerKeys.size };
  } finally {
    table.end();
  }
}

const cases = [];
for (const hostOffers of [false, true]) {
  for (const politely of [true, false]) {
    for (const [hostFrameMs, joinerFrameMs] of [[0, 0], [1500, 0], [2500, 0], [4000, 0], [6000, 0], [2500, 2500], [4000, 2500]]) cases.push({ hostOffers, politely, hostFrameMs, joinerFrameMs });
  }
}

const named = ({ hostOffers, politely, hostFrameMs, joinerFrameMs }) => `a page that ${politely ? 'reloads' : 'vanishes'} is back: ${hostOffers ? 'host' : 'joiner'} offers, frames of ${hostFrameMs} and ${joinerFrameMs} ms`;

for (const each of cases) {
  test(named(each), async () => {
    const { seconds, stays, errors, changes, peers } = await rejoin(each);
    console.log('REJOIN ' + JSON.stringify({ ...each, seconds, stays, errors: errors.length }));
    assert.ok(seconds <= 60, 'back after ' + seconds + ' s, host errors: ' + errors.join(' | '));
    assert.ok(stays, 'the link holds');
    assert.deepEqual(errors.filter((error) => /^(answer|rollback)/.test(error)), []);
    assert.equal(peers, 1, 'one page holds the seat');
    assert.deepEqual([changes.at(0)[1], changes.at(-1)[1]], [false, true], 'the host sees the old page go and the new one come');
  });
}

test('an answer lost on the way is asked for again', async () => {
  const { seconds } = await rejoin({ prepare: (table) => {
    const until = Date.now() + 40000;
    table.dropped = ({ content }) => content.includes('"type":"answer"') && Date.now() < until;
  } });
  assert.ok(seconds < 90, 'back after ' + seconds + ' s');
});

test('nothing the replaced link had brought is read as the new link\'s', async () => {
  const table = new SlowTable(WireweaveTransport);
  try {
    const before = table.open('host');
    const joiner = table.open('joiner');
    assert.ok((await table.until(() => table.joined(before, joiner), LIMIT_MS)) < 30, 'the first page joins');
    before.transport.sendAll(new Uint8Array([1]));
    await table.run(1000);
    assert.equal(joiner.transport.inbox.length, 1, 'the old word waits for a long frame to end');
    before.transport.leave();
    await table.run(500);
    before.die();
    const after = table.open('host');
    assert.ok((await table.until(() => table.joined(after, joiner), LIMIT_MS)) < LIMIT_MS, 'the new page joins');
    after.transport.sendAll(new Uint8Array([2]));
    await table.run(1000);
    assert.deepEqual(joiner.transport.drain().map(([, bytes]) => [...bytes]), [[2]]);
  } finally {
    table.end();
  }
});
