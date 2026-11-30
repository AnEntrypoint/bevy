import * as xstate from '/web/vendor/xstate/dist/xstate.esm.js';
import { createFSM } from '/web/vendor/wireweave/src/fsm.js';
import { createDataSession } from '/web/vendor/wireweave/src/data.js';
import { NostrAuth } from '/web/vendor/wireweave/src/auth.js';
import { RelayPool } from '/web/vendor/wireweave/src/relay-pool.js';
import { KIND, PROTOCOL, decodeFrame, helloFrame, ordersFrame, hashFrame, initialState, stepState } from './frames.mjs';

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

  const startHostTicks = async () => {
    if (hostStarted) return;
    hostStarted = true;
    log.ordersAt[ORDER_TICK] = log.ordersAt[ORDER_TICK] || [];
    for (let tick = 1; tick <= ticks; tick += 1) {
      const orders = log.ordersAt[tick] || [];
      state = stepState(state, tick, orders);
      send(ordersFrame(tick, orders));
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
