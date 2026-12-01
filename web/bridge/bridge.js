import * as xstate from '/web/vendor/xstate/dist/xstate.esm.js';
import { createFSM } from '/web/vendor/wireweave/src/fsm.js';
import { createDataSession } from '/web/vendor/wireweave/src/data.js';
import { NostrAuth } from '/web/vendor/wireweave/src/auth.js';
import { RelayPool } from '/web/vendor/wireweave/src/relay-pool.js';
import { KIND, PROTOCOL, decodeFrame, encodeFrame, helloFrame, hashFrame } from './frames.mjs';
import { visibleSet, deltaFor, applyDelta, encodeSnapshot, decodeSnapshot } from './interest.mjs';
import init, { Duel } from '/web/wasm-duel/bevy-duel-wasm.js';

const NostrTools = window.NostrTools;
if (typeof NostrTools?.generateSecretKey !== 'function') throw new Error('nostr-tools v2 bundle missing generateSecretKey');

const params = new URLSearchParams(location.search);
const role = params.get('role') || 'host';
const relay = params.get('relay');
const room = params.get('room') || 'witness';
const ticks = Number(params.get('ticks') || 1280);
const seedParam = BigInt(params.get('seed') || '20261130');
const VIEW_PLAYER = 1;
const FULL_EVERY = 20;
const HOST_START_MS = 3000;
const FNV_OFFSET = 0xcbf29ce484222325n;
const FNV_PRIME = 0x100000001b3n;
const U64 = (1n << 64n) - 1n;

const fnvString = (hash, text) => {
  let h = hash;
  for (const byte of new TextEncoder().encode(text)) h = ((h ^ BigInt(byte)) * FNV_PRIME) & U64;
  return h;
};

const viewHash = (view) => {
  let hash = FNV_OFFSET;
  for (const e of [...view.values()].sort((a, b) => a.id - b.id)) {
    hash = fnvString(hash, [e.id, e.x, e.y, e.hp, e.owner].join(',') + ';');
  }
  return hash.toString(16);
};

const toView = (json) => new Map(JSON.parse(json).map(([id, x, y, hp, owner]) => [id, { id, x, y, hp, owner }]));

const log = {
  role, ticks, tick: 0, peers: 0, peerKeys: [], done: false, error: null,
  oracleRows: 0, oracleMismatches: 0, hashMismatches: 0, viewMismatches: 0,
  digest: null, lastHash: null, fullFrames: 0, deltaFrames: 0, clientTick: 0,
};
window.__bridge = log;

const run = async () => {
  await init();
  const oracle = new Map();
  const table = await (await fetch('/testdata/duel-routes/duel-routes.hashes')).text();
  for (const line of table.split('\n')) {
    const [tick, hash] = line.trim().split(/\s+/);
    if (tick !== undefined && hash !== undefined) oracle.set(Number(tick), hash);
  }
  log.oracleRows = oracle.size;

  const duel = new Duel();
  const auth = new NostrAuth({ nostrTools: NostrTools });
  auth.generateKey();
  const pool = new RelayPool({ relays: [relay], verifyEvent: NostrTools.verifyEvent });
  pool.connect();
  const session = createDataSession({
    fsm: createFSM(xstate), xstate, relayPool: pool, auth,
    namespace: 'bevy-bridge-witness', iceServers: [],
  });
  const send = (bytes) => session.broadcast(bytes);
  let clientKey = null;
  let hostStarted = false;
  let hostDigest = FNV_OFFSET;
  let hostView = new Map();
  let clientView = new Map();
  let clientOwnView = null;
  const pendingHashes = new Map();

  const checkAgainstOracle = (tick, hash, who) => {
    const want = oracle.get(tick);
    if (want !== undefined && want !== hash) {
      log.oracleMismatches += 1;
      if (log.oracleFirst === undefined) log.oracleFirst = who + ':' + tick;
    }
  };

  const hostRun = async () => {
    if (hostStarted) return;
    hostStarted = true;
    for (let t = 1; t <= ticks; t += 1) {
      duel.step();
      const hash = duel.hash();
      log.tick = duel.tick();
      log.lastHash = hash;
      hostDigest = fnvString(hostDigest, hash + ';');
      checkAgainstOracle(t, hash, 'host');
      const view = toView(duel.view(VIEW_PLAYER));
      const full = (t - 1) % FULL_EVERY === 0;
      const delta = full ? deltaFor(new Map(), view) : deltaFor(hostView, view);
      const payload = encodeSnapshot(t, delta);
      if (clientKey) session.send(clientKey, encodeFrame(full ? KIND.SNAPSHOT : KIND.DELTA, t, payload));
      if (full) log.fullFrames += 1; else log.deltaFrames += 1;
      hostView = view;
      log.hostViewHash = viewHash(view);
      send(hashFrame(t, BigInt('0x' + hash)));
      if (t % 64 === 0) await new Promise((resolve) => setTimeout(resolve, 0));
    }
    log.digest = hostDigest.toString(16);
    log.done = true;
  };

  const clientStepTo = (t) => {
    while (duel.tick() < t) {
      duel.step();
      const c = duel.tick();
      const hash = duel.hash();
      checkAgainstOracle(c, hash, 'client');
      clientOwnView = toView(duel.view(VIEW_PLAYER));
      log.clientTick = c;
      log.clientLastHash = hash;
      if (pendingHashes.has(c)) {
        if (pendingHashes.get(c) !== hash) log.hashMismatches += 1;
        pendingHashes.delete(c);
      }
    }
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
    if (frame.kind === KIND.HELLO) {
      if (frame.protocol !== PROTOCOL) { log.error = 'protocol mismatch ' + frame.protocol; return; }
      if (role === 'host') {
        log.peerRole = frame.role;
        setTimeout(hostRun, HOST_START_MS);
      }
    } else if (frame.kind === KIND.SNAPSHOT || frame.kind === KIND.DELTA) {
      const snap = decodeSnapshot(frame.body);
      if (snap.tick !== frame.tick) { log.error = 'snapshot tick mismatch'; return; }
      clientStepTo(frame.tick);
      if (frame.kind === KIND.SNAPSHOT) clientView = new Map();
      applyDelta(clientView, snap.delta);
      if (clientOwnView && viewHash(clientView) !== viewHash(clientOwnView)) log.viewMismatches += 1;
    } else if (frame.kind === KIND.HASH) {
      if (role === 'client') {
        const hash = frame.hash.toString(16).padStart(16, '0');
        if (duel.tick() >= frame.tick) {
          if (log.clientTick !== frame.tick || log.clientLastHash !== hash) log.hashMismatches += 1;
        } else {
          pendingHashes.set(frame.tick, hash);
          clientStepTo(frame.tick);
        }
        if (frame.tick >= ticks) log.done = true;
      }
    }
  });
  session.addEventListener('error', (event) => { log.error = event.detail?.message || 'error'; });
  await session.connect(room, { displayName: role });
};

run().catch((error) => { log.error = String(error); log.done = true; });
