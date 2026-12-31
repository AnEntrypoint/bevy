import assert from 'node:assert/strict';
import { test } from 'node:test';
import { optionsFrom, startRoomServer } from '../../../../scripts/room-server.mjs';
import { hostAddress } from '../../../game/host-room.mjs';
import { inviteAddress } from '../../../game/renderer.mjs';
import { roomTransport, ServerTransport } from '../../../shell/net.mjs';
import { serverAddress } from '../../../shell/server-address.mjs';
import { openWire } from '../wire.mjs';
import { roomOf, Table } from './table.mjs';

const pause = (ms) => new Promise((resolve) => { setTimeout(resolve, ms); });

async function until(done, ms = 4000) {
  const end = performance.now() + ms;
  while (!done()) {
    assert.ok(performance.now() < end, 'it did not happen in time');
    await pause(5);
  }
}

const words = (text) => new TextEncoder().encode(text);
const said = (bytes) => new TextDecoder().decode(bytes);

function listener(url, name, more = {}) {
  const wire = new ServerTransport({ server: url, room: 'r', namespace: 'test', displayName: name, ...more });
  wire.heard = [];
  wire.seen = [];
  wire.read = () => {
    wire.seen.push(...wire.takeChanges());
    wire.heard.push(...wire.drain().map(([from, bytes]) => [from, said(bytes)]));
    return wire;
  };
  return wire;
}

async function withServer(options, work) {
  const server = await startRoomServer(options);
  const wires = [];
  const open = async (name, more) => {
    const wire = listener(server.url, name, more);
    wires.push(wire);
    await wire.connect();
    return wire;
  };
  try {
    await work({ server, open, wires });
  } finally {
    for (const wire of wires) await wire.leave();
    await server.close();
  }
}

test('the server is used only when a setting names it, and WebRTC is the default', () => {
  assert.equal(serverAddress('?room=a&relay=wss%3A%2F%2Fr'), null);
  assert.equal(serverAddress('?server='), null);
  assert.equal(serverAddress('?server=ws%3A%2F%2Fh%3A1'), 'ws://h:1');
  assert.equal(serverAddress('', 'wss://site'), 'wss://site');
  const window = globalThis.window;
  globalThis.window = {};
  try {
    assert.throws(() => roomTransport({ room: 'r' }), /nostr-tools/);
    assert.ok(roomTransport({ room: 'r', server: 'ws://h:1' }) instanceof ServerTransport);
  } finally {
    globalThis.window = window;
  }
});

test('invite links keep the server, and a plain one is as before', () => {
  const hosted = new URL(hostAddress('https://g.test/net.html?server=ws%3A%2F%2Fh%3A1', 'moba', 'abc'));
  assert.equal(hosted.searchParams.get('server'), 'ws://h:1');
  assert.equal(hosted.searchParams.has('relay'), false);
  const invite = new URL(inviteAddress(hosted.href, 'moba'));
  assert.equal(invite.searchParams.get('server'), 'ws://h:1');
  assert.equal(invite.searchParams.get('room'), 'abc');
  assert.equal(new URL(hostAddress('https://g.test/net.html', 'moba', 'abc')).searchParams.has('server'), false);
});

test('a server that cannot be reached is an error that says so, with no other transport', async () => {
  const server = await startRoomServer();
  await server.close();
  const wire = listener(server.url, 'a');
  await assert.rejects(wire.connect(), /cannot reach the room server .* did not switch to WebRTC/);
  await assert.rejects(listener('https://h', 'a').connect(), /ws:\/\/ or wss:\/\//);
  await wire.leave();
});

test('a message to one goes to that one alone, and a message to all reaches the others', () => withServer({}, async ({ open }) => {
  const [a, b, c] = [await open('a'), await open('b'), await open('c')];
  await until(() => a.read().seen.length === 2 && b.read().seen.length === 2 && c.read().seen.length === 2);
  assert.ok(a.sendTo(a.idFor(b.auth.pubkey), words('for b')));
  assert.ok(a.sendUnreliable(a.idFor(c.auth.pubkey), words('loose for c')));
  assert.ok(a.sendAll(words('for all')));
  await until(() => b.read().heard.length === 2 && c.read().heard.length === 2);
  assert.deepEqual(b.heard.map(([, text]) => text), ['for b', 'for all']);
  assert.deepEqual(c.heard.map(([, text]) => text), ['loose for c', 'for all']);
  assert.equal(a.read().heard.length, 0);
}));

test('one who leaves and returns keeps its number, and a second holder of a seat replaces the first', () => withServer({}, async ({ open, server }) => {
  const [a, b] = [await open('a'), await open('b')];
  await until(() => a.read().seen.length === 1);
  const [id] = a.seen[0];
  const key = b.auth.pubkey;
  await b.leave();
  await until(() => a.read().seen.length === 2);
  await b.connect();
  await until(() => a.read().seen.length === 3);
  assert.equal(b.auth.pubkey, key);
  assert.deepEqual(a.seen, [[id, true], [id, false], [id, true]]);
  const twin = listener(server.url, 'b');
  twin.auth.token = b.auth.token;
  await twin.connect();
  await until(() => server.members() === 2 && b.socket === null);
  assert.equal(b.retry, null);
  await twin.leave();
}));

test('a lost server is tried again at the same address and the room forms again', async () => {
  const first = await startRoomServer();
  const [a, b] = [listener(first.url, 'a'), listener(first.url, 'b')];
  await a.connect();
  await b.connect();
  await until(() => a.read().seen.length === 1);
  await first.close();
  await until(() => a.read().seen.length === 2);
  assert.equal(a.sendAll(words('nobody')), false);
  const again = await startRoomServer({ port: first.port });
  await until(() => a.read().seen.length === 3 && b.number > 0, 8000);
  assert.equal(a.seen[2][0], a.seen[0][0]);
  await a.leave();
  await b.leave();
  await again.close();
});

test('the limits close the room to more players, large messages and floods', async () => {
  await withServer({ roomSize: 2 }, async ({ open }) => {
    await open('a');
    await open('b');
    await assert.rejects(open('c'), /the room on this server is full/);
  });
  await withServer({ messageBytes: 1000 }, async ({ open }) => {
    const [a, b] = [await open('a'), await open('b')];
    await until(() => b.read().seen.length === 1);
    a.sendAll(new Uint8Array(2000));
    await until(() => b.read().seen.length === 2);
    assert.equal(b.heard.length, 0);
    assert.equal(a.socket, null);
  });
  await withServer({ messagesPerSecond: 20, burstSeconds: 1 }, async ({ open, server }) => {
    const a = await open('a');
    for (let n = 0; n < 60; n += 1) a.sendAll(words('x'));
    await until(() => server.members() === 0 && a.socket === null);
    assert.equal(a.retry, null);
  });
});

test('delays the server measured rank the hosts', () => withServer({ pingMs: 20 }, async ({ open }) => {
  const [a] = [await open('a'), await open('b')];
  await until(() => a.hostRanking().length === 2);
  assert.ok(a.hostRanking().every(({ unreachable, worst }) => unreachable === 0 && worst >= 0));
}));

class ServerTable extends Table {
  browserOf(page, options) {
    const browser = super.browserOf(page, options);
    return { ...browser, wire: async ({ room, namespace }) => {
      page.wire = await openWire({ room, namespace, displayName: page.name });
      return page.wire;
    } };
  }

  async run(ms) {
    const end = this.time + ms;
    while (this.time < end) {
      await super.run(16);
      await pause(1);
    }
  }

  kill(page) {
    page.dead = true;
    page.wire.leave();
  }
}

test('converted game sessions elect a host over the server, keep private things private and elect again', async () => {
  const server = await startRoomServer({ pingMs: 100 });
  const location = globalThis.location;
  globalThis.location = { search: '?server=' + encodeURIComponent(server.url) };
  const schema = [{ name: 'player', fields: [['value', 'player']] }, { name: 'score', fields: [['label', 'text']] }];
  const blocks = [{ key: 'vault', per: true, private: true, has: { score: { label: '' }, player: {} } }];
  const own = (page, of = page) => page.net.replica.rowOf(of.net.me, 2147483648);
  const table = new ServerTable();
  const open = async (name, room) => {
    const page = await table.open(name, { schema, blocks, room });
    page.memory.set(own(page), 'player', 'value', page.net.me);
    return page;
  };
  const isGuest = (page) => page.net.state().role === 'guest' && !page.net.waits();
  try {
    const host = await open('host', null);
    await table.run(2000);
    const guest = await open('guest', roomOf(host));
    assert.notEqual(await table.until(() => isGuest(guest) && host.net.replica.links.size === 1, 30000), Infinity);
    assert.equal(host.net.isHost, true);
    guest.memory.set(own(guest), 'score', 'label', 'secretword');
    await table.run(3000);
    assert.equal(own(host, guest), -1);
    table.kill(host);
    assert.notEqual(await table.until(() => guest.net.isHost, 40000), Infinity);
    assert.equal(guest.memory.get(own(guest), 'score', 'label'), 'secretword');
  } finally {
    for (const page of table.pages) await page.wire?.leave();
    globalThis.location = location;
    await server.close();
  }
});

test('the server takes its limits from the command line', () => {
  assert.deepEqual(optionsFrom(['--port', '0', '--room-size', '8', '--host', '0.0.0.0']), { port: 0, roomSize: 8, host: '0.0.0.0' });
  assert.throws(() => optionsFrom(['--rooms', 'many']), /whole number/);
  assert.throws(() => optionsFrom(['--cert', 'a.pem']), /go together/);
});
