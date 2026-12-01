import * as xstate from '/web/vendor/xstate/dist/xstate.esm.js';
import { createFSM } from '/web/vendor/wireweave/src/fsm.js';
import { createDataSession } from '/web/vendor/wireweave/src/data.js';
import { NostrAuth } from '/web/vendor/wireweave/src/auth.js';
import { RelayPool } from '/web/vendor/wireweave/src/relay-pool.js';
import { KIND, PROTOCOL, decodeFrame, encodeFrame, helloFrame, hashFrame, ordersFrame } from './frames.mjs';
import { deltaFor, applyDelta, encodeSnapshot, decodeSnapshot } from './interest.mjs';
import init, { Duel } from '/web/wasm-duel/bevy-duel-wasm.js';

const NostrTools = window.NostrTools;
if (typeof NostrTools?.generateSecretKey !== 'function') throw new Error('nostr-tools v2 bundle missing generateSecretKey');

const params = new URLSearchParams(location.search);
const role = params.get('role') || 'host';
const relay = params.get('relay');
const room = params.get('room') || 'witness';
const ticks = Number(params.get('ticks') || 1280);
const pace = Number(params.get('pace') || 0);
const expect = Number(params.get('expect') || 0);
const SEATS = Number(params.get('seats') || 2);
const SCENARIO = params.get('scenario') || 'duel';
const ORACLE_PATH = SCENARIO === 'stress' ? '/testdata/stress-routes/stress-routes.hashes' : '/testdata/duel-routes/duel-routes.hashes';
const live = params.get('live') === '1';
const ORDER_EVERY = 40;
const HOST_HELLO_ROLE = 2;
const ONE = 65536;
const seedParam = BigInt(params.get('seed') || '20261130');
const MY_PLAYER = role === 'host' ? 0 : Number(params.get('player') ?? 1);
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
  role, ticks, player: role === 'host' ? 0 : MY_PLAYER, tick: 0, peers: 0, peerKeys: [], done: false, error: null,
  oracleRows: 0, oracleMismatches: 0, hashMismatches: 0, viewMismatches: 0,
  digest: null, lastHash: null, fullFrames: 0, deltaFrames: 0, clientTick: 0,
  viewDigest: null, otherViewDigest: null, viewsDiffer: 0, joins: 0, joinTick: null,
  clientViewDigest: null, clientViewCount: 0,
};
window.__bridge = log;

const run = async () => {
  await init();
  const oracle = new Map();
  const table = await (await fetch(ORACLE_PATH)).text();
  for (const line of table.split('\n')) {
    const [tick, hash] = line.trim().split(/\s+/);
    if (tick !== undefined && hash !== undefined) oracle.set(Number(tick), hash);
  }
  log.oracleRows = oracle.size;

  const duel = live ? Duel.live() : (SCENARIO === 'stress' ? Duel.stress() : new Duel());
  const auth = new NostrAuth({ nostrTools: NostrTools });
  auth.generateKey();
  const pool = new RelayPool({ relays: [relay], verifyEvent: NostrTools.verifyEvent });
  pool.connect();
  const session = createDataSession({
    fsm: createFSM(xstate), xstate, relayPool: pool, auth,
    namespace: 'bevy-bridge-witness', iceServers: [],
  });
  Object.defineProperty(log, 'dc', { enumerable: true, get: () => [...session.peers.entries()].map(([k, p]) => [k.slice(0, 6), p.dc?.readyState ?? 'none', p.dcUnreliable?.readyState ?? 'none']) });
  const send = (bytes) => session.broadcast(bytes);
  const peers = new Map();
  let hostStarted = false;
  let hostDigest = FNV_OFFSET;
  let peerViewDigest = FNV_OFFSET;
  let ownViewDigest = FNV_OFFSET;
  const pendingHashes = new Map();

  const checkAgainstOracle = (tick, hash, who) => {
    const want = oracle.get(tick);
    if (want !== undefined && want !== hash) {
      log.oracleMismatches += 1;
      if (log.oracleFirst === undefined) log.oracleFirst = who + ':' + tick;
    }
  };

  const liveQueue = [];
  let hostKey = null;
  const liveHostRun = async () => {
    if (hostStarted) return;
    hostStarted = true;
    log.live = true;
    log.tickMsTotal = 0;
    log.tickMsMax = 0;
    log.applied = 0;
    log.refusedOwner = 0;
    log.refusedSim = 0;
    log.orderLog = [];
    log.checkpoints = [];
    for (let t = 1; t <= ticks; t += 1) {
      const started = performance.now();
      const batch = liveQueue.splice(0);
      const attempted = [];
      for (const o of batch) {
        if (duel.owner(o.unit) !== o.player) { log.refusedOwner += 1; continue; }
        attempted.push(o);
        const ok = duel.apply(o.unit, o.cmd, o.x, o.y);
        if (ok) log.applied += 1;
        else log.refusedSim += 1;
        log.orderLog.push([duel.tick(), o.player, o.cmd, o.unit, o.x, o.y, ok ? 1 : 0]);
      }
      const at = duel.tick();
      duel.advance();
      send(ordersFrame(at, attempted));
      const hash = duel.hash();
      log.tick = duel.tick();
      log.lastHash = hash;
      log.finalHash = hash;
      if (log.tick % 64 === 0) log.checkpoints.push([log.tick, hash]);
      hostDigest = fnvString(hostDigest, hash + ';');
      const hashBytes = hashFrame(duel.tick(), BigInt('0x' + hash));
      send(hashBytes);
      const spent = performance.now() - started;
      log.tickMsTotal += spent;
      if (spent > log.tickMsMax) log.tickMsMax = spent;
      if (pace > 0) await new Promise((resolve) => setTimeout(resolve, pace));
      else if (t % 64 === 0) await new Promise((resolve) => setTimeout(resolve, 0));
    }
    log.digest = hostDigest.toString(16);
    log.done = true;
  };

  const hostRun = async () => {
    if (hostStarted) return;
    hostStarted = true;
    log.tickMsTotal = 0;
    log.tickMsMax = 0;
    log.tickHist = new Array(65).fill(0);
    let prevViews = Array.from({ length: SEATS }, () => new Map());
    for (let t = 1; t <= ticks; t += 1) {
      const started = performance.now();
      duel.step();
      const stepSpent = performance.now() - started;
      const hs = performance.now();
      const hash = duel.hash();
      log.tick = duel.tick();
      log.lastHash = hash;
      hostDigest = fnvString(hostDigest, hash + ';');
      checkAgainstOracle(t, hash, 'host');
      const hashSpent = performance.now() - hs;
      log.hashMsTotal = (log.hashMsTotal || 0) + hashSpent;
      if (hashSpent > 5) log.hashOver5 = (log.hashOver5 || 0) + 1;
      if (hashSpent > 15) log.hashOver15 = (log.hashOver15 || 0) + 1;
      const tv = performance.now();
      const views = Array.from({ length: SEATS }, (_, p) => toView(duel.view(p)));
      const hashes = views.map(viewHash);
      const h0 = hashes[0];
      const h1 = hashes[1];
      const viewSpent = performance.now() - tv;
      const tp = performance.now();
      let encSpent = 0;
      let sendSpent = 0;
      let anyFull = false;
      if (h0 !== h1) log.viewsDiffer += 1;
      ownViewDigest = fnvString(ownViewDigest, h0 + ';');
      peerViewDigest = fnvString(peerViewDigest, h1 + ';');
      const frames = views.map(() => new Map());
      const frameFor = (player, full) => {
        const kind = full ? 'full' : 'delta';
        if (!frames[player].has(kind)) {
          const te = performance.now();
          const view = views[player];
          const delta = full ? deltaFor(new Map(), view) : deltaFor(prevViews[player], view);
          frames[player].set(kind, encodeFrame(full ? KIND.SNAPSHOT : KIND.DELTA, t, encodeSnapshot(t, delta)));
          encSpent += performance.now() - te;
        }
        return frames[player].get(kind);
      };
      for (const peer of peers.values()) {
        if (peer.player === undefined) continue;
        peer.digest = fnvString(peer.digest, hashes[peer.player] + ';');
        peer.count += 1;
        const full = peer.needFull || (t - 1) % FULL_EVERY === 0;
        const frameBytes = frameFor(peer.player, full);
        const ts = performance.now();
        session.send(peer.key, frameBytes);
        sendSpent += performance.now() - ts;
        peer.bytes += frameBytes.byteLength;
        if (full) { peer.needFull = false; peer.fulls += 1; anyFull = true; } else peer.deltas += 1;
      }
      prevViews = views;
      const peerSpent = performance.now() - tp;
      const hashBytes = hashFrame(t, BigInt('0x' + hash));
      const bc = performance.now();
      send(hashBytes);
      const bcastSpent = performance.now() - bc;
      for (const peer of peers.values()) peer.hashBytes += hashBytes.byteLength;
      const spent = performance.now() - started;
      log.tickMsTotal += spent;
      log.tickHist[Math.min(64, Math.floor(spent))] += 1;
      if (spent > log.tickMsMax) {
        log.tickMsMax = spent;
        log.tickMsMaxDetail = { t, total: +spent.toFixed(3), step: +stepSpent.toFixed(3), hash: +hashSpent.toFixed(3), broadcast: +bcastSpent.toFixed(3), view: +viewSpent.toFixed(3), peerLoop: +peerSpent.toFixed(3), encode: +encSpent.toFixed(3), send: +sendSpent.toFixed(3), fullFrames: anyFull, peers: peers.size };
      }
      if (pace > 0) await new Promise((resolve) => setTimeout(resolve, pace));
      else if (t % 64 === 0) await new Promise((resolve) => setTimeout(resolve, 0));
    }
    const firstPeer = [...peers.values()][0];
    log.viewDigest = firstPeer ? firstPeer.digest.toString(16) : null;
    log.viewCount = firstPeer ? firstPeer.count : 0;
    log.peerDigests = [...log.closed, ...[...peers.values()].map((p) => ({ player: p.player, count: p.count, digest: p.digest.toString(16), bytes: p.bytes + p.hashBytes }))];
    log.otherViewDigest = ownViewDigest.toString(16);
    log.digest = hostDigest.toString(16);
    log.fullFrames = [...peers.values()].reduce((n, p) => n + p.fulls, 0);
    log.deltaFrames = [...peers.values()].reduce((n, p) => n + p.deltas, 0);
    log.done = true;
  };

  let clientView = new Map();
  let clientOwnView = null;
  let clientDigest = FNV_OFFSET;
  let clientCount = 0;
  const clientStepTo = (t) => {
    while (duel.tick() < t) {
      duel.step();
      const c = duel.tick();
      const hash = duel.hash();
      checkAgainstOracle(c, hash, 'client');
      clientOwnView = toView(duel.view(MY_PLAYER));
      log.clientTick = c;
      log.clientLastHash = hash;
      if (pendingHashes.has(c)) {
        if (pendingHashes.get(c) !== hash) log.hashMismatches += 1;
        pendingHashes.delete(c);
      }
    }
  };

  const addPeer = (key) => {
    if (!peers.has(key)) {
      peers.set(key, { key, player: undefined, needFull: true, fulls: 0, deltas: 0, digest: FNV_OFFSET, count: 0, bytes: 0, hashBytes: 0 });
      log.joins += 1;
    }
    log.peerKeys = [...peers.keys()];
    log.peers = peers.size;
    return peers.get(key);
  };

  session.addEventListener('peer-open', (event) => {
    addPeer(event.detail?.peerPubkey ?? 'unknown');
    send(helloFrame(role === 'host' ? HOST_HELLO_ROLE : MY_PLAYER, seedParam));
  });

  log.closed = [];
  session.addEventListener('peer-close', (event) => {
    const key = event.detail?.peerPubkey;
    const peer = peers.get(key);
    if (!peer) return;
    log.closed.push({ player: peer.player, count: peer.count, digest: peer.digest.toString(16), dropped: true });
    peers.delete(key);
    log.peers = peers.size;
  });

  const advanceClient = () => {
    duel.advance();
    const c = duel.tick();
    const hash = duel.hash();
    log.clientTick = c;
    log.clientLastHash = hash;
    if (pendingHashes.has(c)) {
      if (pendingHashes.get(c) !== hash) log.hashMismatches += 1;
      pendingHashes.delete(c);
    }
    if (hostKey && c % ORDER_EVERY === 0 && c < ticks - ORDER_EVERY) {
      const own = Array.from(duel.units(MY_PLAYER));
      if (own.length) {
        const n = c / ORDER_EVERY;
        const unit = own[n % own.length];
        const [x, y] = duel.position(unit);
        const dx = (n % 2 === 0 ? 2 : -2) * ONE;
        session.send(hostKey, ordersFrame(0, [{ player: MY_PLAYER, cmd: 0, unit, x: x + dx, y }]));
        log.ordersSent = (log.ordersSent || 0) + 1;
      }
    }
    if (hostKey && c === 100 && MY_PLAYER === 1) {
      const enemy = Array.from(duel.units(0));
      if (enemy.length) {
        const [x, y] = duel.position(enemy[0]);
        session.send(hostKey, ordersFrame(0, [{ player: MY_PLAYER, cmd: 0, unit: enemy[0], x, y }]));
        log.enemyOrdersSent = 1;
      }
    }
  };

  const handleLive = (event, frame) => {
    const key = event.detail?.peerPubkey;
    if (frame.kind === KIND.HELLO) {
      if (role === 'client' && frame.role === HOST_HELLO_ROLE) hostKey = key;
      return false;
    }
    if (frame.kind === KIND.ORDERS) {
      if (role === 'host') {
        const peer = peers.get(key);
        for (const o of frame.orders) liveQueue.push({ ...o, player: peer?.player ?? -1 });
        return true;
      }
      if (hostKey === null) hostKey = key;
      if (key !== hostKey) return true;
      if (!gotFrames) { gotFrames = true; clearInterval(helloTimer); }
      while (duel.tick() < frame.tick) advanceClient();
      for (const o of frame.orders) {
        if (duel.apply(o.unit, o.cmd, o.x, o.y)) log.clientApplied = (log.clientApplied || 0) + 1;
        else log.clientRefused = (log.clientRefused || 0) + 1;
      }
      advanceClient();
      return true;
    }
    if (frame.kind === KIND.HASH) {
      if (role === 'client') {
        const hash = frame.hash.toString(16).padStart(16, '0');
        if (duel.tick() >= frame.tick) {
          if (log.clientTick !== frame.tick || log.clientLastHash !== hash) {
            log.hashMismatches += 1;
            if (log.firstMismatch === undefined) log.firstMismatch = frame.tick;
          }
        } else {
          pendingHashes.set(frame.tick, hash);
        }
        if (frame.tick >= ticks && log.clientTick >= ticks) log.done = true;
      }
      return true;
    }
    return false;
  };

  session.addEventListener('data', (event) => { try {
    const frame = decodeFrame(new Uint8Array(event.detail.data));
    log.framesIn = (log.framesIn || 0) + 1;
    log.lastFrameKind = frame.kind;
    log.lastFrameTick = frame.tick;
    log.lastFrameAt = Date.now();
    if (live && handleLive(event, frame)) return;
    if (frame.kind === KIND.HELLO) {
      if (frame.protocol !== PROTOCOL) { log.error = 'protocol mismatch ' + frame.protocol; return; }
      if (role === 'host') {
        const helloKey = (event.detail?.peerPubkey ?? 'unknown').slice(0, 6);
        log.helloSeen = log.helloSeen || {};
        log.helloSeen[helloKey] = (log.helloSeen[helloKey] || 0) + 1;
        const peer = peers.get(event.detail?.peerPubkey) ?? addPeer(event.detail?.peerPubkey ?? 'unknown');
        peer.player = frame.role < SEATS ? frame.role : 0;
        log.peerRole = frame.role;
        const seated = [...peers.values()].filter((p) => p.player !== undefined).length;
        if (!hostStarted && seated >= expect) setTimeout(live ? liveHostRun : hostRun, expect ? 0 : HOST_START_MS);
      }
    } else if (frame.kind === KIND.SNAPSHOT || frame.kind === KIND.DELTA) {
      const snap = decodeSnapshot(frame.body);
      if (snap.tick !== frame.tick) { log.error = 'snapshot tick mismatch'; return; }
      if (!gotFrames) { gotFrames = true; clearInterval(helloTimer); }
      clientStepTo(frame.tick);
      if (frame.kind === KIND.SNAPSHOT) { clientView = new Map(); log.clientFulls = (log.clientFulls || 0) + 1; }
      applyDelta(clientView, snap.delta);
      const h = viewHash(clientView);
      clientDigest = fnvString(clientDigest, h + ';');
      clientCount += 1;
      if (clientOwnView && h !== viewHash(clientOwnView)) log.viewMismatches += 1;
      log.clientViewDigest = clientDigest.toString(16);
      log.clientViewCount = clientCount;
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
  } catch (e) { log.error = 'data: ' + (e.stack || e); } });
  session.addEventListener('error', (event) => { log.error = event.detail?.message || 'error'; });
  let gotFrames = false;
  const helloTimer = role === 'host' ? null : setInterval(() => { if (!gotFrames) send(helloFrame(MY_PLAYER, seedParam)); }, 1000);
  await session.connect(room, { displayName: role });
};

run().catch((error) => { log.error = String(error); log.done = true; });
