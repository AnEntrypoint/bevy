import init, { start, step } from '/web/wasm-avian/bevy-avian-wasm.js';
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
const WORDS = 7;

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
    if (words.length === WORDS) peerRecords.set(words[2], Array.from(words));
  }
};

const hashOf = (words) => (BigInt(words[1]) << 32n | BigInt(words[0])).toString(16).padStart(16, '0');

const stepOnce = () => {
  const words = Array.from(step());
  records.push(words);
  transport.sendAll(new Uint8Array(Uint32Array.from(words).buffer));
  state.ticks = words[2];
  state.hashes.push(hashOf(words));
  const tip = new Float32Array(Uint32Array.from([words[6]]).buffer)[0];
  const stats = (state.stats ||= { maxResting: 0, maxContacts: 0, joints: words[4], minTip: Infinity, lastTip: tip });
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
