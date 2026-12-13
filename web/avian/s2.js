import init, { oscraft_start as start, oscraft_step as step, oscraft_orders as recordedOrders, oscraft_tick as currentTick } from '/web/wasm-avian/bevy-avian-wasm.js';
import { WireweaveTransport } from '/web/shell/net.mjs';

const params = new URLSearchParams(location.search);
const role = params.get('role') || 'client';
const isHost = role === 'host';
const relay = params.get('relay');
const room = params.get('room');
const TOTAL = Number(params.get('ticks') || 1280);
const PEERS = Number(params.get('peers') || 2);
const COMPARED = [0, 1, 2, 3, 4];

const state = (window.__avian = { role, phase: 'boot', ticks: 0, mismatches: [], hashes: [], stats: null, errors: [], events: [], ordersSent: 0, ordersReceived: 0 });

const wasmReady = init();
const transport = new WireweaveTransport({ relay, room, namespace: 's2-witness', displayName: role });
for (const name of ['connected', 'peer-open', 'peer-close', 'peer-error', 'error', 'disconnected']) {
  transport.session.addEventListener(name, (event) => {
    let detail = '';
    try { detail = JSON.stringify(event.detail === undefined ? null : event.detail).slice(0, 140); } catch (e) { detail = '?'; }
    state.events.push(name + ' ' + detail);
  });
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const send = (message) => transport.sendAll(encoder.encode(JSON.stringify(message)));
const records = [];
const peerRecords = new Map();
const peers = new Set();
const orders = new Map();
let compared = 0;
let started = false;
let startedAt = 0;

const hex = (lo, hi) => (BigInt(hi) << 32n | BigInt(lo)).toString(16).padStart(16, '0');
const lineCount = (text) => text.split('\n').filter((line) => line.trim()).length;

const pump = () => {
  for (const [from, bytes] of transport.drain()) {
    const message = JSON.parse(decoder.decode(bytes));
    if (message.t === 'ord' && !isHost) orders.set(message.tick, message.lines);
    if (message.t === 'rec') {
      peers.add(from);
      peerRecords.set(from + ':' + message.tick, message.words);
    }
  }
};

const stepWith = (lines) => {
  const words = Array.from(step(lines));
  records.push(words);
  send({ t: 'rec', tick: words[2], words });
  state.ticks = words[2];
  state.hashes.push(hex(words[0], words[1]) + ':' + hex(words[3], words[4]));
  const stats = (state.stats ||= { queries: 0, disagreements: 0, maxAlive: 0, applied: 0, engineHash: '', queryHash: '' });
  stats.queries += words[5];
  stats.disagreements += words[6];
  stats.maxAlive = Math.max(stats.maxAlive, words[7]);
  stats.applied = words[8];
  stats.engineHash = hex(words[0], words[1]);
  stats.queryHash = hex(words[3], words[4]);
};

const allPeersAt = (tick) => peers.size >= PEERS && [...peers].every((peer) => peerRecords.has(peer + ':' + tick));

const compareReady = () => {
  while (compared < records.length && allPeersAt(compared + 1)) {
    const tick = compared + 1;
    const own = records[tick - 1];
    for (const peer of peers) {
      const other = peerRecords.get(peer + ':' + tick);
      if (COMPARED.some((i) => own[i] !== other[i])) state.mismatches.push({ tick, peer, own: own.slice(0, 5), other: other.slice(0, 5) });
    }
    compared = tick;
  }
};

const timer = () => {
  if (state.phase === 'done' || state.errors.length) return;
  pump();
  if (!started) {
    if (transport.peerKeys.size >= PEERS && Date.now() - startedAt > 2000) {
      started = true;
      state.phase = 'stepping';
    }
    return;
  }
  if (isHost) {
    while (records.length < TOTAL && (records.length === 0 || allPeersAt(records.length))) {
      const lines = recordedOrders(currentTick());
      send({ t: 'ord', tick: records.length + 1, lines });
      state.ordersSent += lineCount(lines);
      stepWith(lines);
    }
  } else {
    while (records.length < TOTAL && orders.has(records.length + 1)) {
      const lines = orders.get(records.length + 1);
      orders.delete(records.length + 1);
      state.ordersReceived += lineCount(lines);
      stepWith(lines);
    }
  }
  compareReady();
  if (records.length >= TOTAL && compared >= TOTAL) state.phase = 'done';
};

(async () => {
  await wasmReady;
  start(isHost);
  state.phase = 'wasm-ready';
  startedAt = Date.now();
  transport.connect().catch((error) => state.errors.push(String(error && error.stack ? error.stack : error)));
  state.phase = 'waiting';
  setInterval(timer, 5);
})().catch((error) => {
  state.phase = 'failed';
  state.errors.push(String(error && error.stack ? error.stack : error));
});
