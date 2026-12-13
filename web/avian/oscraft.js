import init, { oscraft_start as oscraftStart, oscraft_step as oscraftStep, oscraft_orders as oscraftOrders, oscraft_tick as oscraftTick } from '/web/wasm-avian/bevy-avian-wasm.js';
import { WireweaveTransport } from '/web/shell/net.mjs';

const params = new URLSearchParams(location.search);
const role = params.get('role') || 'peer';
const relay = params.get('relay');
const room = params.get('room');
const TOTAL = Number(params.get('ticks') || 1280);
const WORDS = 9;
const COMPARED = [0, 1, 2, 3, 4];

const state = (window.__avian = { role, phase: 'boot', ticks: 0, mismatches: [], hashes: [], stats: null, errors: [], events: [] });
window.__rtc = [];

const wasmReady = init();
const transport = new WireweaveTransport({ relay, room, namespace: 'oscraft-avian-witness', displayName: role });
for (const name of ['connected', 'peer-open', 'peer-close', 'peer-error', 'error', 'disconnected']) {
  transport.session.addEventListener(name, (event) => {
    let detail = '';
    try { detail = JSON.stringify(event.detail === undefined ? null : event.detail).slice(0, 140); } catch (e) { detail = '?'; }
    state.events.push(name + ' ' + detail);
  });
}

const records = [];
const peerRecords = new Map();
let started = false;
let startedAt = 0;

const hex = (lo, hi) => (BigInt(hi) << 32n | BigInt(lo)).toString(16).padStart(16, '0');

const pump = () => {
  for (const [, bytes] of transport.drain()) {
    const words = new Uint32Array(bytes.slice().buffer);
    if (words.length === WORDS) peerRecords.set(words[2], Array.from(words));
  }
};

const stepOnce = () => {
  const words = Array.from(oscraftStep(oscraftOrders(oscraftTick())));
  records.push(words);
  transport.sendAll(new Uint8Array(Uint32Array.from(words).buffer));
  state.ticks = words[2];
  state.hashes.push(hex(words[0], words[1]) + ':' + hex(words[3], words[4]));
  const stats = (state.stats ||= { queries: 0, disagreements: 0, maxAlive: 0, engineHash: '', queryHash: '' });
  stats.queries += words[5];
  stats.disagreements += words[6];
  stats.maxAlive = Math.max(stats.maxAlive, words[7]);
  stats.engineHash = hex(words[0], words[1]);
  stats.queryHash = hex(words[3], words[4]);
};

const compare = (tick) => {
  const own = records[tick - 1];
  const peer = peerRecords.get(tick);
  if (COMPARED.some((i) => own[i] !== peer[i])) state.mismatches.push({ tick, own: own.slice(0, 5), peer: peer.slice(0, 5) });
};

const timer = () => {
  if (state.phase === 'done' || state.errors.length) return;
  pump();
  if (!started) {
    if (transport.peerKeys.size > 0 && Date.now() - startedAt > 2000) {
      started = true;
      state.phase = 'stepping';
      stepOnce();
    }
    return;
  }
  while (records.length < TOTAL && peerRecords.has(records.length)) {
    compare(records.length);
    stepOnce();
  }
  if (records.length >= TOTAL && peerRecords.has(TOTAL)) {
    compare(TOTAL);
    state.phase = 'done';
  }
};

(async () => {
  await wasmReady;
  oscraftStart(true);
  state.phase = 'wasm-ready';
  startedAt = Date.now();
  transport.connect().catch((error) => state.errors.push(String(error && error.stack ? error.stack : error)));
  state.phase = 'waiting';
  setInterval(timer, 5);
})().catch((error) => {
  state.phase = 'failed';
  state.errors.push(String(error && error.stack ? error.stack : error));
});
