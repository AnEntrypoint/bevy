import * as xstate from '/web/vendor/xstate/dist/xstate.esm.js';
import { createFSM } from '/web/vendor/wireweave/src/fsm.js';
import { createDataSession } from '/web/vendor/wireweave/src/data.js';
import { NostrAuth } from '/web/vendor/wireweave/src/auth.js';
import { RelayPool } from '/web/vendor/wireweave/src/relay-pool.js';
import { KIND, PROTOCOL, decodeFrame, encodeFrame, helloFrame, ordersFrame, hashFrame, initialState, stepState } from './frames.mjs';
import { visibleSet, deltaFor, applyDelta, encodeSnapshot, decodeSnapshot } from './interest.mjs';

const ENTITY_COUNT = 60;
const RADIUS2 = 600 * 600;
const FULL_EVERY = 20;
const FNV_OFFSET = 0xcbf29ce484222325n;
const FNV_PRIME = 0x100000001b3n;
const U64 = (1n << 64n) - 1n;

const worldAt = (state) => Array.from({ length: ENTITY_COUNT }, (_, id) => {
  let h = state ^ BigInt(id + 1);
  h = (h * FNV_PRIME) & U64;
  const x = Number(h & 0x7ffn) - 1024;
  const y = Number((h >> 11n) & 0x7ffn) - 1024;
  const hp = Number((h >> 22n) & 0xffn);
  return { id, x, y, hp, owner: id % 2 };
});

const viewHash = (view) => {
  let hash = FNV_OFFSET;
  const bytes = [];
  for (const e of [...view.values()].sort((a, b) => a.id - b.id)) {
    const b = new DataView(new ArrayBuffer(12));
    b.setUint32(0, e.id, true); b.setInt32(4, e.x, true); b.setInt32(8, e.y, true);
    bytes.push(...new Uint8Array(b.buffer), e.hp, e.owner);
  }
  for (const byte of bytes) hash = ((hash ^ BigInt(byte)) * FNV_PRIME) & U64;
  return hash.toString(16);
};

const NostrTools = window.NostrTools;
if (typeof NostrTools?.generateSecretKey !== 'function') throw new Error('nostr-tools v2 bundle missing generateSecretKey');

const params = new URLSearchParams(location.search);
const role = params.get('role') || 'host';
const relay = params.get('relay');
const room = params.get('room') || 'witness';
const ticks = Number(params.get('ticks') || 5);
const seedParam = BigInt(params.get('seed') || '20261130');
const ORDER_TICK = 3;
const TICK_MS = 120;

const log = {
  role, seed: null, peers: 0, peerKeys: [], handshake: null,
  sent: [], received: [], ordersAt: {}, mismatches: [], done: false, error: null, relay: [],
};
window.__bridge = log;

const orderLog = (tick, orders) => { log.ordersAt[tick] = orders; };

const run = async () => {
  const auth = new NostrAuth({ nostrTools: NostrTools });
  auth.generateKey();
  const pool = new RelayPool({ relays: [relay], verifyEvent: NostrTools.verifyEvent });
  pool.connect();
  const session = createDataSession({
    fsm: createFSM(xstate), xstate, relayPool: pool, auth,
    namespace: 'bevy-bridge-witness', iceServers: [],
  });
  const send = (bytes) => session.broadcast(bytes);
  let state = null;
  let hostStarted = false;
  let peerHello = null;
  const pendingHashes = new Map();
  const pendingOrders = new Map();
  let applied = 0;
  let hostView = new Map();
  let clientView = new Map();
  let clientKey = null;
  log.viewHashes = {};
  log.viewIds = {};

  const startHostTicks = async () => {
    if (hostStarted) return;
    hostStarted = true;
    log.ordersAt[ORDER_TICK] = log.ordersAt[ORDER_TICK] || [];
    for (let tick = 1; tick <= ticks; tick += 1) {
      const orders = log.ordersAt[tick] || [];
      state = stepState(state, tick, orders);
      send(ordersFrame(tick, orders));
      const view = visibleSet({ x: 0, y: 0, owner: 1 }, worldAt(state), RADIUS2);
      const full = (tick - 1) % FULL_EVERY === 0;
      const delta = full ? deltaFor(new Map(), view) : deltaFor(hostView, view);
      const payload = encodeSnapshot(tick, delta);
      if (clientKey) session.send(clientKey, encodeFrame(full ? KIND.SNAPSHOT : KIND.DELTA, tick, payload));
      hostView = view;
      log.viewHashes[tick] = viewHash(view);
      log.viewIds[tick] = [...view.keys()].sort((a, b) => a - b);
      send(hashFrame(tick, state));
      log.sent.push({ kind: KIND.HASH, tick, hash: state.toString(16) });
      await new Promise((resolve) => setTimeout(resolve, TICK_MS));
    }
    log.done = true;
  };

  const clientCheck = (tick) => {
    const orders = pendingOrders.get(tick) || [];
    state = stepState(state, tick, orders);
    const peer = pendingHashes.get(tick);
    if (peer === undefined || peer !== state) log.mismatches.push({ tick, own: state.toString(16), peer: peer === undefined ? null : peer.toString(16) });
    send(hashFrame(tick, state));
    log.sent.push({ kind: KIND.HASH, tick, hash: state.toString(16) });
    if (tick >= ticks) log.done = true;
  };

  session.addEventListener('peer-open', (event) => {
    const key = event.detail?.peerPubkey ?? 'unknown';
    if (!log.peerKeys.includes(key)) log.peerKeys.push(key);
    log.peers = log.peerKeys.length;
    if (log.peerKeys.length === 1) {
      clientKey = key;
      send(helloFrame(role === 'host' ? 0 : 1, seedParam));
    }
  });

  session.addEventListener('data', (event) => {
    const frame = decodeFrame(new Uint8Array(event.detail.data));
    log.received.push({ kind: frame.kind, tick: frame.tick });
    if (frame.kind === KIND.HELLO) {
      peerHello = frame;
      if (frame.protocol !== PROTOCOL) { log.error = 'protocol mismatch ' + frame.protocol; return; }
      if (role === 'client') {
        state = initialState(frame.seed);
        log.seed = frame.seed.toString();
        log.handshake = 'client adopted host seed';
        send(ordersFrame(ORDER_TICK, [{ player: 1, cmd: 1, arg: 42 }]));
      } else {
        log.seed = seedParam.toString();
        log.handshake = 'host received client hello';
        if (frame.role !== 1) log.error = 'peer is not a client';
        state = initialState(seedParam);
        log.handshakePeerRole = frame.role;
        setTimeout(startHostTicks, 3000);
      }
    } else if (frame.kind === KIND.ORDERS) {
      pendingOrders.set(frame.tick, frame.orders);
      if (role === 'host' && frame.tick === ORDER_TICK && frame.orders.length) {
        log.ordersAt[frame.tick] = frame.orders;
        startHostTicks();
      }
      if (role === 'client') log.ordersAt[frame.tick] = frame.orders;
    } else if (frame.kind === KIND.SNAPSHOT || frame.kind === KIND.DELTA) {
      const snap = decodeSnapshot(frame.body);
      if (snap.tick !== frame.tick) { log.error = 'snapshot tick mismatch'; return; }
      if (frame.kind === KIND.SNAPSHOT) clientView = new Map();
      applyDelta(clientView, snap.delta);
      log.viewHashes[frame.tick] = viewHash(clientView);
      log.viewIds[frame.tick] = [...clientView.keys()].sort((a, b) => a - b);
    } else if (frame.kind === KIND.HASH) {
      pendingHashes.set(frame.tick, frame.hash);
      if (role === 'client' && state !== null && frame.tick === (log.sent.length + 1)) clientCheck(frame.tick);
      log.received[log.received.length - 1].hash = frame.hash.toString(16);
    }
  });
  session.addEventListener('error', (event) => { log.error = event.detail?.message || 'error'; });
  pool.addEventListener('relay-status', (event) => log.relay.push('status ' + JSON.stringify(event.detail)));
  pool.addEventListener('notice', (event) => log.relay.push('notice ' + JSON.stringify(event.detail)));
  await session.connect(room, { displayName: role });
};

run().catch((error) => { log.error = String(error); log.done = true; });
