import * as xstate from '/web/vendor/xstate/dist/xstate.esm.js';
import { createFSM } from '/web/vendor/wireweave/src/fsm.js';
import { createDataSession } from '/web/vendor/wireweave/src/data.js';
import { NostrAuth } from '/web/vendor/wireweave/src/auth.js';
import { RelayPool } from '/web/vendor/wireweave/src/relay-pool.js';
const NostrTools = window.NostrTools;
if (typeof NostrTools?.generateSecretKey !== 'function') throw new Error('nostr-tools v2 bundle missing generateSecretKey');
import { encodeFrame, decodeFrame, KIND, placeholderHash } from './frames.js';

const params = new URLSearchParams(location.search);
const role = params.get('role') || 'host';
const relay = params.get('relay');
const room = params.get('room') || 'witness';
const ticks = Number(params.get('ticks') || 5);

const log = { role, sent: [], received: [], peers: 0, done: false, error: null };
window.__bridge = log;

const run = async () => {
  const auth = new NostrAuth({ nostrTools: NostrTools });
  auth.generateKey();
  const pool = new RelayPool({ relays: [relay], verifyEvent: NostrTools.verifyEvent });
  pool.connect();
  const session = createDataSession({
    fsm: createFSM(xstate),
    xstate,
    relayPool: pool,
    auth,
    namespace: 'bevy-bridge-witness',
    iceServers: [],
  });
  const send = (bytes) => { session.broadcast(bytes); };
  log.peerKeys = [];
  session.addEventListener('peer-open', (event) => {
    const key = event.detail?.peerPubkey ?? 'unknown';
    if (!log.peerKeys.includes(key)) log.peerKeys.push(key);
    log.peers = log.peerKeys.length;
    send(encodeFrame(KIND.HELLO, 0, new TextEncoder().encode(role)));
  });
  session.addEventListener('data', (event) => {
    const frame = decodeFrame(new Uint8Array(event.detail.data));
    log.received.push({ kind: frame.kind, tick: frame.tick, payload: frame.payload });
  });
  session.addEventListener('error', (event) => { log.error = event.detail?.message || 'error'; });
  log.relay = [];
  pool.addEventListener('relay-status', (event) => log.relay.push('status ' + JSON.stringify(event.detail)));
  pool.addEventListener('notice', (event) => log.relay.push('notice ' + JSON.stringify(event.detail)));
  pool.addEventListener('reject', (event) => log.relay.push('reject ' + JSON.stringify(event.detail)));
  session.addEventListener('state', (event) => log.relay.push('session ' + JSON.stringify(event.detail)));
  await session.connect(room, { displayName: role });

  for (let tick = 1; tick <= ticks; tick += 1) {
    log.sent.push({ kind: KIND.HASH, tick, hash: placeholderHash(tick).toString(16) });
  }
  const sendHashes = () => {
    for (const entry of log.sent) {
      send(encodeFrame(KIND.HASH, entry.tick, new BigUint64Array([BigInt('0x' + entry.hash)]).buffer));
    }
  };
  const peerHashes = () => log.received.filter((frame) => frame.kind === KIND.HASH);
  const timer = setInterval(() => {
    sendHashes();
    if (peerHashes().length >= ticks) {
      log.done = true;
      clearInterval(timer);
    }
  }, 300);
};

run().catch((error) => { log.error = String(error); log.done = true; });
