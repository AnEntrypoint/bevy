import { WireweaveTransport } from '/web/shell/net.mjs';

const NativePeer = window.RTCPeerConnection;
window.__rtc = [];
window.RTCPeerConnection = class extends NativePeer {
  constructor(config) {
    super(config);
    window.__rtc.push('new ' + JSON.stringify(config));
    this.addEventListener('icecandidateerror', (e) => window.__rtc.push('icecandidateerror ' + (e.errorText || e.errorCode)));
    this.addEventListener('iceconnectionstatechange', () => window.__rtc.push('ice ' + this.iceConnectionState));
    this.addEventListener('connectionstatechange', () => window.__rtc.push('conn ' + this.connectionState));
    this.addEventListener('signalingstatechange', () => window.__rtc.push('signaling ' + this.signalingState));
    this.addEventListener('icegatheringstatechange', () => window.__rtc.push('gathering ' + this.iceGatheringState));
    this.addEventListener('icecandidate', (e) => window.__rtc.push('candidate ' + (e.candidate ? e.candidate.candidate.slice(0, 60) : 'end')));
  }
};
const params = new URLSearchParams(location.search);
const role = params.get('role');
const relay = params.get('relay');
const room = params.get('room');
const STATE = 0xf0;
const MAX_SEATS = 10;
const TICK_MS = 1000 / 16;
const state = (window.__lobby = { role, phase: 'boot', seats: [], mode: 0, drafting: false, started: false, isServer: false, outbox: [], errors: [], adapter: null });

const wasmModule = await WebAssembly.compileStreaming(fetch('/web/lobby/lobby.wasm'));
const imports = {};
for (const entry of WebAssembly.Module.imports(wasmModule)) {
  if (entry.kind !== 'function') throw new Error('unsupported wasm import ' + entry.module + '.' + entry.name);
  imports[entry.module] = imports[entry.module] || {};
  imports[entry.module][entry.name] = () => {};
}
const instance = await WebAssembly.instantiate(wasmModule, imports);
const ex = instance.exports;
const view = (ptr, len) => new Uint8Array(ex.memory.buffer, ptr, len);
const readOut = (len) => view(ex.out_ptr(), len).slice();
const writeIn = (bytes) => {
  const ptr = ex.alloc(bytes.length);
  view(ptr, bytes.length).set(bytes);
  return ptr;
};
const lastError = () => new TextDecoder().decode(readOut(ex.lobby_last_error()));
const lobby = ex.lobby_new(role === 'host' ? 1 : 0);

const adapterInfo = async () => {
  const adapter = await navigator.gpu?.requestAdapter();
  const info = adapter ? adapter.info : null;
  return info ? { vendor: info.vendor, architecture: info.architecture, device: info.device } : null;
};

const publish = () => {
  const seats = [];
  for (let i = 0; i < MAX_SEATS; i++) seats.push({ kind: ex.lobby_seat_kind(lobby, i), peer: ex.lobby_seat_peer(lobby, i) });
  state.seats = seats;
  state.mode = ex.lobby_mode(lobby);
  state.drafting = ex.lobby_drafting(lobby) === 1;
  state.started = ex.lobby_started(lobby) === 1;
  state.isServer = ex.lobby_is_server(lobby) === 1;
};

const transport = new WireweaveTransport({ relay, room, namespace: 'lobby-witness', displayName: role });
state.events = [];
for (const name of ['state', 'connected', 'participants', 'peer-open', 'peer-close', 'peer-error', 'error', 'disconnected']) {
  transport.session.addEventListener(name, (event) => {
    let detail = '';
    try { detail = JSON.stringify(event.detail === undefined ? null : event.detail).slice(0, 160); } catch (e) { detail = '?'; }
    state.events.push(name + ' ' + detail);
  });
}

const broadcastState = () => {
  const frame = readOut(ex.lobby_encode(lobby));
  const message = new Uint8Array(frame.length + 1);
  message[0] = STATE;
  message.set(frame, 1);
  transport.sendAll(message);
};

const script = [
  [0, 1],
  [2, 0],
  [3, 9],
  [1, 2],
  [4, 0],
  [4, 0],
];
let step = 0;
let drafted = false;

const joinerStep = () => {
  if (step >= script.length) return;
  drafted = drafted || state.drafting;
  if (step === script.length - 1 && (state.drafting || !drafted)) return;
  const [kind, arg] = script[step];
  step += 1;
  ex.lobby_act(lobby, 0, kind, arg);
  const queued = readOut(ex.lobby_take_outbox(lobby));
  let at = 0;
  while (at < queued.length) {
    const len = queued[at];
    const action = queued.slice(at + 1, at + 1 + len);
    transport.sendAll(action);
    state.outbox.push(Array.from(action));
    at += 1 + len;
  }
};

const pump = () => {
  for (const [from, bytes] of transport.drain()) {
    if (role === 'host') {
      const ptr = writeIn(bytes);
      const code = ex.lobby_receive(lobby, from, ptr, bytes.length);
      ex.dealloc(ptr, bytes.length);
      if (code !== 0) state.errors.push(lastError());
      publish();
      broadcastState();
    } else if (bytes[0] === STATE) {
      const body = bytes.slice(1);
      const ptr = writeIn(body);
      const code = ex.lobby_adopt(lobby, ptr, body.length);
      ex.dealloc(ptr, body.length);
      if (code !== 0) state.errors.push(lastError());
      publish();
      if (step < script.length) joinerStep();
    }
  }
};

window.__act = (from, kind, arg) => {
  const code = ex.lobby_act(lobby, from, kind, arg);
  if (code !== 0) state.errors.push(lastError());
  publish();
  if (role === 'host') broadcastState();
  return code;
};

(async () => {
  state.adapter = await adapterInfo();
  if (role === 'host') ex.lobby_mark_ready(lobby);
  publish();
  transport.connect().catch((error) => state.errors.push(String(error && error.stack ? error.stack : error)));
  state.phase = role === 'host' ? 'serving' : 'joining';
  const opened = performance.now();
  let ticks = 0;
  setInterval(() => {
    pump();
    if (role === 'host') {
      for (; ticks < Math.floor((performance.now() - opened) / TICK_MS); ticks += 1) ex.lobby_tick(lobby);
      publish();
      broadcastState();
    }
  }, 250);
})().catch((error) => {
  state.phase = 'failed';
  state.errors.push(String(error && error.stack ? error.stack : error));
});
