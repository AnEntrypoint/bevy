import init, { start, step, push_input as pushInput } from '/web/wasm-avian/bevy-avian-wasm.js';
import { WireweaveTransport } from '/web/shell/net.mjs';

const NativePeer = window.RTCPeerConnection;
window.__rtc = [];
window.RTCPeerConnection = class extends NativePeer {
  constructor(config) {
    super(config);
    window.__rtc.push('new ' + JSON.stringify(config));
    for (const method of ['createOffer', 'createAnswer', 'setLocalDescription', 'setRemoteDescription', 'addIceCandidate']) {
      const original = this[method].bind(this);
      this[method] = (...args) => original(...args).then(
        (value) => { window.__rtc.push(method + ' ok'); return value; },
        (error) => { window.__rtc.push(method + ' FAILED ' + (error && error.message ? error.message : error)); throw error; },
      );
    }
    this.addEventListener('icecandidateerror', (e) => window.__rtc.push('icecandidateerror ' + (e.errorText || e.errorCode)));
    this.addEventListener('iceconnectionstatechange', () => window.__rtc.push('ice ' + this.iceConnectionState));
    this.addEventListener('connectionstatechange', () => window.__rtc.push('conn ' + this.connectionState));
    this.addEventListener('icegatheringstatechange', () => window.__rtc.push('gathering ' + this.iceGatheringState));
    this.addEventListener('icecandidate', (e) => window.__rtc.push('candidate ' + (e.candidate ? e.candidate.candidate.slice(0, 70) : 'end')));
  }
};

const params = new URLSearchParams(location.search);
const role = params.get('role') || 'peer';
const relay = params.get('relay');
const room = params.get('room');
const bodies = Number(params.get('bodies') || 48);
const TOTAL = Number(params.get('ticks') || 1280);
const BASE_WORDS = 11;
const INPUT_WORDS = 4;
const INPUT_PERIOD = 32;
const floatBits = (value) => new Uint32Array(new Float32Array([value]).buffer)[0];
const bitsFloat = (bits) => new Float32Array(new Uint32Array([bits]).buffer)[0];

const scheduledInputs = (who, tick) => {
  if (tick % INPUT_PERIOD !== 0) return [];
  const k = tick / INPUT_PERIOD;
  return who === 'host' ? [[(k * 7) % bodies, 0.6, 7.0, 0.2]] : [[(k * 5 + 3) % bodies, -0.5, 6.0, -0.3]];
};

const inputsOf = (words) => {
  const out = [];
  for (let i = 0; i < words[BASE_WORDS]; i++) {
    const at = BASE_WORDS + 1 + i * INPUT_WORDS;
    out.push([words[at], bitsFloat(words[at + 1]), bitsFloat(words[at + 2]), bitsFloat(words[at + 3])]);
  }
  return out;
};

const encode = (words, inputs) => {
  const flat = inputs.flatMap(([body, x, y, z]) => [body, floatBits(x), floatBits(y), floatBits(z)]);
  return new Uint8Array(Uint32Array.from([...words, inputs.length, ...flat]).buffer);
};

const state = (window.__avian = { role, phase: 'boot', ticks: 0, mismatches: [], hashes: [], stats: null, errors: [], events: [] });

const wasmReady = init();
const transport = new WireweaveTransport({ relay, room, namespace: 'avian-witness', displayName: role });
for (const name of ['state', 'connected', 'participants', 'peer-open', 'peer-close', 'peer-error', 'error', 'disconnected']) {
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

const pump = () => {
  for (const [, bytes] of transport.drain()) {
    const words = new Uint32Array(bytes.slice().buffer);
    if (words.length > BASE_WORDS) peerRecords.set(words[2], Array.from(words));
  }
};

const hashOf = (words) => (BigInt(words[1]) << 32n | BigInt(words[0])).toString(16).padStart(16, '0');

const stepOnce = () => {
  const next = records.length + 1;
  const peer = peerRecords.has(next - 1) ? inputsOf(peerRecords.get(next - 1)) : [];
  const own = scheduledInputs(role, next);
  for (const input of role === 'host' ? [...own, ...peer] : [...peer, ...own]) pushInput(...input);
  const words = Array.from(step());
  records.push(words);
  transport.sendAll(encode(words, scheduledInputs(role, next + 1)));
  state.ticks = words[2];
  state.hashes.push(hashOf(words));
  const tip = bitsFloat(words[6]);
  const stats = (state.stats ||= { maxResting: 0, maxContacts: 0, maxPairs: 0, inputsApplied: 0, fallen: 0, maxReach: 0, joints: words[4], minTip: Infinity, lastTip: tip });
  stats.maxPairs = Math.max(stats.maxPairs, words[7]);
  stats.inputsApplied = words[8];
  stats.fallen = words[9];
  stats.maxReach = Math.max(stats.maxReach, bitsFloat(words[10]));
  stats.maxResting = Math.max(stats.maxResting, words[3]);
  stats.maxContacts = Math.max(stats.maxContacts, words[5]);
  stats.minTip = Math.min(stats.minTip, tip);
  stats.lastTip = tip;
};

const compare = (tick) => {
  const own = records[tick - 1];
  const peer = peerRecords.get(tick);
  if (own[0] !== peer[0] || own[1] !== peer[1] || own[2] !== peer[2]) {
    state.mismatches.push({ tick, own: hashOf(own), peer: hashOf(peer) });
  }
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
  start(bodies);
  state.phase = 'wasm-ready';
  startedAt = Date.now();
  transport.connect().catch((error) => state.errors.push(String(error && error.stack ? error.stack : error)));
  state.phase = 'waiting';
  setInterval(timer, 5);
})().catch((error) => {
  state.phase = 'failed';
  state.errors.push(String(error && error.stack ? error.stack : error));
});
