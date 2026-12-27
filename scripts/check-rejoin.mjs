import assert from 'node:assert/strict';
import test from 'node:test';
import { hiddenRoom, WireweaveTransport } from '../web/shell/net.mjs';
import { warningText, watchPaths } from '../web/shell/path-warning.mjs';
import { turnServers } from '../web/shell/turn.mjs';
import { SlowTable } from './lib/slow-peers.mjs';

const LIMIT_MS = 300000;

async function rejoin({ hostOffers = false, hostFrameMs = 0, joinerFrameMs = 0, politely = true, relay, lay = () => {}, prepare = () => {} }) {
  const table = new SlowTable(WireweaveTransport, { hostOffers, relay });
  try {
    lay(table);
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
    await table.end();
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
    assert.ok(seconds <= (each.hostFrameMs >= 6000 ? 75 : 60), 'back after ' + seconds + ' s, host errors: ' + errors.join(' | '));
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
    await table.end();
  }
});

const DEFAULTS = ['wss://relay.primal.net', 'wss://nos.lol', 'wss://offchain.pub', 'wss://nostr-pub.wellorder.net', 'wss://relay.snort.social', 'wss://relay.damus.io'];
const slowed = (table, delays) => DEFAULTS.forEach((url, at) => { table.relay(url).afterMs = delays[at % delays.length]; });
const REACHES = {
  'every relay answers': () => {},
  'the first relay is dead': (table) => table.kill(DEFAULTS[0]),
  'only the last relay lives': (table) => DEFAULTS.slice(0, -1).forEach((url) => table.kill(url)),
  'the first relay is the slowest': (table) => slowed(table, [3000, 1200, 400, 90, 40, 20]),
  'the last relay is the slowest': (table) => slowed(table, [20, 40, 90, 400, 1200, 3000]),
};

for (const [name, lay] of Object.entries(REACHES)) {
  for (const hostOffers of [false, true]) {
    for (const politely of [true, false]) {
      test(`no relay is named, ${name}: a page that ${politely ? 'reloads' : 'vanishes'} is back, ${hostOffers ? 'host' : 'joiner'} offers`, async () => {
        const { seconds, stays, errors, peers } = await rejoin({ relay: null, hostOffers, politely, lay });
        console.log('RELAYS ' + JSON.stringify({ name, hostOffers, politely, seconds, stays, errors: errors.length }));
        assert.ok(seconds <= 60, 'back after ' + seconds + ' s, host errors: ' + errors.join(' | '));
        assert.ok(stays, 'the link holds');
        assert.deepEqual(errors.filter((error) => /^(answer|rollback)/.test(error)), []);
        assert.equal(peers, 1, 'one page holds the seat');
      });
    }
  }
}

test('a relay that dies in the game costs nothing, and the seat is found again without it', async () => {
  const { seconds, stays } = await rejoin({ relay: null, prepare: (table) => table.kill(DEFAULTS[0]) });
  assert.ok(seconds <= 60 && stays, 'back after ' + seconds + ' s');
  const table = new SlowTable(WireweaveTransport, { relay: null });
  try {
    const host = table.open('host');
    const joiner = table.open('joiner');
    assert.ok((await table.until(() => table.joined(host, joiner), LIMIT_MS)) < 30, 'they meet');
    await table.run(5000);
    host.transport.takeChanges();
    table.kill(DEFAULTS[0]);
    await table.run(60000);
    table.relay(DEFAULTS[0]).isDead = false;
    await table.run(120000);
    assert.ok(table.joined(host, joiner), 'the link holds');
    assert.deepEqual(host.transport.takeChanges(), []);
  } finally {
    await table.end();
  }
});

test('a named relay is the only one asked', async () => {
  const table = new SlowTable(WireweaveTransport);
  try {
    table.open('host');
    await table.run(1000);
    assert.deepEqual([...table.relays.keys()], ['ws://relay']);
  } finally {
    await table.end();
  }
});

test('the name of the room is in nothing that is sent', async () => {
  const room = 'our-secret-garden';
  const table = new SlowTable(WireweaveTransport, { room });
  try {
    const [host, joiner] = [table.open('host'), table.open('joiner')];
    assert.ok((await table.until(() => table.joined(host, joiner), LIMIT_MS)) < 30, 'they meet');
    host.transport.leave();
    await table.run(1000);
    assert.ok(table.frames.length > 4);
    assert.deepEqual(table.frames.filter((frame) => frame.includes(room)), []);
    assert.ok(table.frames.some((frame) => frame.includes(joiner.transport.session.room)), 'the hash stands in its place');
  } finally {
    await table.end();
  }
  assert.notEqual(await hiddenRoom('spawn-a', 'room'), await hiddenRoom('spawn-b', 'room'));
  assert.match(await hiddenRoom('spawn-a', 'room'), /^[0-9a-f]{64}$/);
});

test('what a relay had stored is old until that relay has told all, whatever another one has said', async () => {
  const table = new SlowTable(WireweaveTransport);
  try {
    const { transport: { pool } } = table.open('host');
    await table.run(1000);
    const heard = [];
    pool.returning = true;
    pool.subscribe('data-signals-x', [{ kinds: [30078] }], ({ content }) => heard.push(content));
    const events = Object.fromEntries(['old', 'fresh', 'late'].map((content) => [content, table.tools.finalizeEvent({ kind: 30078, created_at: 1, tags: [], content }, table.keys.joiner)]));
    const tell = (relay, name) => pool._handle(relay, JSON.stringify(name ? ['EVENT', 'data-signals-x', events[name]] : ['EOSE', 'data-signals-x']));
    tell('quick');
    tell('slow', 'old');
    assert.deepEqual(heard, [], 'the slow relay is still telling what it had');
    tell('slow', 'fresh');
    tell('quick', 'fresh');
    assert.deepEqual(heard, ['fresh'], 'the quick relay brings it as news');
    tell('slow');
    tell('slow', 'fresh');
    tell('slow', 'late');
    tell('quick', 'late');
    assert.deepEqual(heard, ['fresh', 'late']);
  } finally {
    await table.end();
  }
});

const fakePage = () => {
  const nodes = new Map();
  return {
    nodes,
    getElementById: (id) => nodes.get(id) ?? null,
    createElement: () => ({ style: {}, setAttribute() {}, remove() { nodes.delete(this.id); } }),
    body: { append: (node) => nodes.set(node.id, node) },
  };
};

const fakeSession = () => Object.assign(new EventTarget(), {
  paths: new Map(),
  participants: new Map(),
  peers: new Map(),
  iceServers: [],
  links: { routes: { turnAllowed: () => false, rounds: () => 0 } },
  peerPaths() { return [...this.paths].map(([peerPubkey, each]) => ({ peerPubkey, ...each })); },
  peerPath(peerPubkey) { return { path: 'none', why: '', ...this.paths.get(peerPubkey) }; },
  tell(type, detail) { this.dispatchEvent(new CustomEvent(type, { detail })); },
  take(peerPubkey, path, why = '') {
    this.paths.set(peerPubkey, { path, why });
    this.tell('peer-path', { peerPubkey, path, why });
  },
});

const watched = () => {
  const session = fakeSession();
  const page = fakePage();
  const said = [];
  const checks = [];
  watchPaths(session, { page, log: (text) => said.push(text), every: (check) => { checks.push(check); } });
  const text = (id) => page.nodes.get(id)?.textContent ?? '';
  return { session, said, check: () => checks.forEach((run) => run()), warning: () => text('path-warning'), quiet: () => text('path-forwarded') };
};

test('relayed traffic warns loudly, logs why direct failed once, and the warning leaves with the relay', () => {
  const { session, said, warning, quiet } = watched();
  session.take('a'.repeat(64), 'direct');
  assert.equal(warning() + quiet(), '');
  session.take('a'.repeat(64), 'turn', 'UDP to the STUN servers may be blocked here');
  session.tell('peer-path', {});
  assert.match(warning(), /WARNING: no direct connection.*1 player.*TURN relay/);
  assert.match(warning(), /Why: UDP to the STUN servers may be blocked here/);
  assert.equal(said.length, 1);
  assert.match(said[0], /direct failed: UDP to the STUN servers/);
  session.take('a'.repeat(64), 'direct');
  assert.equal(warning(), '');
});

test('forwarded traffic is shown quietly and never warns', () => {
  const { session, said, warning, quiet } = watched();
  session.take('b'.repeat(64), 'forwarded');
  assert.equal(quiet(), '1 player reached through another player');
  assert.equal(warning(), '');
  assert.deepEqual(said, []);
});

test('a player nothing can carry is warned about until a path appears or they leave', () => {
  const { session, warning } = watched();
  const key = 'c'.repeat(64);
  session.participants.set('nostr-' + key.slice(0, 12), {});
  session.paths.set(key, { path: 'none', why: 'no check got through' });
  session.tell('peer-error', { peerPubkey: key, stage: 'route', message: 'nothing could carry the traffic' });
  assert.match(warning(), /cannot connect to 1 player/);
  assert.match(warning(), /Why: no check got through/);
  session.tell('participants', {});
  assert.notEqual(warning(), '');
  session.take(key, 'direct');
  assert.equal(warning(), '');
  session.paths.set(key, { path: 'none' });
  session.tell('peer-error', { peerPubkey: key, stage: 'route', message: 'again' });
  session.participants.clear();
  session.paths.clear();
  session.tell('participants', {});
  assert.equal(warning(), '');
});

test('once the relay is tried both ends warn, and a player who never answered is not warned about', () => {
  const { session, said, check, warning } = watched();
  const [here, ghost] = ['d', 'e'].map((letter) => letter.repeat(64));
  session.links.routes.turnAllowed = () => true;
  session.peers.set(here, { pc: { remoteDescription: {} } });
  session.peers.set(ghost, { pc: { remoteDescription: null } });
  check();
  check();
  assert.match(warning(), /cannot connect to 1 player/);
  assert.equal(said.length, 1);
  session.take(here, 'turn');
  assert.match(warning(), /through a TURN relay/);
  assert.doesNotMatch(warning(), /cannot connect/);
});

test('a page offers STUN, and a TURN server only when one is configured', async () => {
  const table = new SlowTable(WireweaveTransport);
  try {
    const { transport } = table.open('host');
    await table.run(1000);
    const urls = transport.session.iceServers.flatMap(({ urls }) => urls);
    assert.ok(urls.length && urls.every((url) => url.startsWith('stun:')));
  } finally {
    await table.end();
  }
});

test('a TURN server comes from the address or the deploy, and half of one is refused aloud', () => {
  const deployed = [{ urls: ['turn:deploy.example:3478'], username: 'u', credential: 'p' }];
  const said = [];
  const warn = (text) => said.push(text);
  assert.deepEqual(turnServers('', [], warn), []);
  assert.deepEqual(turnServers('?room=1', deployed, warn), deployed);
  assert.deepEqual(turnServers('?turnserver=turn:a.example:80,turns:a.example:443&turnuser=n&turnpass=s', deployed, warn), [{ urls: ['turn:a.example:80', 'turns:a.example:443'], username: 'n', credential: 's' }]);
  assert.equal(said.length, 0);
  assert.deepEqual(turnServers('?turnserver=turn:a.example:80', deployed, warn), deployed);
  assert.deepEqual(turnServers('?turnserver=a.example&turnuser=n&turnpass=s', [], warn), []);
  assert.equal(said.length, 2);
});

test('cannot connect says whether a TURN relay server was there to try', () => {
  assert.match(warningText([], ['x'], true), /the TURN relay server did not carry it/);
  assert.match(warningText([], ['x'], false), /no other player could pass the traffic on\./);
});

test('without a TURN server a player no direct round reached is warned about on the answering side too', () => {
  const { session, check, warning } = watched();
  const key = 'f'.repeat(64);
  session.links.routes.rounds = () => 9;
  session.peers.set(key, { pc: { remoteDescription: {} } });
  check();
  assert.match(warning(), /cannot connect to 1 player.*no other player could pass the traffic on/);
});
