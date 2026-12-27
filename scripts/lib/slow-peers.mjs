import fs from 'node:fs';
import { mock } from 'node:test';

const NATIVE_MS = 5;
const WIRE_MS = 20;
const LOST_AFTER_MS = 5000;
const FAILED_AFTER_MS = 30000;
const STEP_MS = 50;
const TURNS_PER_STEP = 4;
const DAY_MS = 86400000;

let day = 1.8e12;

const settle = async () => {
  for (let turn = 0; turn < TURNS_PER_STEP; turn += 1) await new Promise((resolve) => setImmediate(resolve));
};

const storage = () => {
  const kept = new Map();
  return { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, String(value)), removeItem: (key) => kept.delete(key) };
};

const nostrTools = () => {
  const source = fs.readFileSync(new URL('../../web/vendor/nostr-tools/nostr.bundle.js', import.meta.url), 'utf8');
  return new Function(source + ';return NostrTools;')();
};

const markOf = (sdp) => /a=fingerprint:sha-256 (\S+)/.exec(sdp)?.[1];

class Channel {
  constructor(link, label) {
    Object.assign(this, { link, label, readyState: 'connecting', bufferedAmount: 0 });
  }

  send(data) {
    if (this.readyState !== 'open') throw new Error('the channel is ' + this.readyState);
    const other = this.link.other?.channels.get(this.label);
    if (!this.link.page.dead && other) other.link.page.soon(() => other.onmessage?.({ data }), WIRE_MS);
  }

  become(state) {
    if (this.readyState === state || this.readyState === 'closed') return;
    this.readyState = state;
    if (state === 'open') this.onopen?.();
    if (state === 'closed') this.onclose?.();
  }

  close() {
    this.become('closed');
  }
}

class Link {
  constructor(page) {
    Object.assign(this, { page, mark: 'M' + (page.table.marks += 1), native: 'stable', signalingState: 'stable', connectionState: 'new', iceGatheringState: 'new', channels: new Map(), local: null, remote: null, other: null, closed: false, chain: Promise.resolve() });
    page.table.links.push(this);
  }

  run(work) {
    const done = this.chain.then(() => new Promise((resolve, reject) => {
      setTimeout(() => {
        let result;
        let failure = null;
        if (this.closed) return;
        try { result = work(); } catch (error) { failure = error; }
        const shown = this.native;
        this.page.soon(() => {
          if (this.closed) return;
          const moved = this.signalingState !== shown;
          this.signalingState = shown;
          if (moved) this.onState?.();
          if (failure) reject(failure); else resolve(result);
        });
      }, NATIVE_MS);
    }));
    this.chain = done.then(() => {}, () => {});
    return done;
  }

  get localDescription() {
    return this.local ? { sdp: this.local } : null;
  }

  get remoteDescription() {
    return this.remote ? { sdp: this.remote } : null;
  }

  describe(type) {
    return { type, sdp: 'v=0\r\na=fingerprint:sha-256 ' + this.mark + '\r\na=ice-ufrag:' + this.mark + '\r\n' };
  }

  createDataChannel(label) {
    const channel = new Channel(this, label);
    this.channels.set(label, channel);
    return channel;
  }

  createOffer() {
    return this.run(() => this.describe('offer'));
  }

  createAnswer() {
    return this.run(() => {
      if (this.native !== 'have-remote-offer') throw new Error('createAnswer in state ' + this.native);
      return this.describe('answer');
    });
  }

  setLocalDescription({ type, sdp }) {
    return this.run(() => {
      if (type === 'rollback') {
        if (this.native === 'stable') throw new Error('Called in wrong signalingState: stable');
        this.native = 'stable';
      } else if (type === 'offer') {
        this.native = 'have-local-offer';
      } else {
        if (this.native !== 'have-remote-offer') throw new Error('Failed to set local answer sdp: Called in wrong state: ' + this.native);
        this.native = 'stable';
        this.remote = this.offered;
      }
      if (type !== 'rollback') this.local = sdp;
      this.meet();
    });
  }

  setRemoteDescription({ type, sdp }) {
    return this.run(() => {
      if (this.connectionState !== 'new' && markOf(sdp) !== markOf(this.remote)) throw new Error('Failed to set SSL fingerprint');
      if (type === 'offer') {
        this.native = 'have-remote-offer';
        this.offered = sdp;
      } else {
        this.native = 'stable';
        this.remote = sdp;
      }
      this.meet();
    });
  }

  addEventListener(name, listener) {
    if (name === 'signalingstatechange') this.onState = listener;
  }

  async addIceCandidate() {}

  restartIce() {}

  meet() {
    if (this.other || this.native !== 'stable' || !this.remote) return;
    const other = this.page.table.links.find((link) => link.mark === markOf(this.remote));
    if (!other || other.closed || other.page.dead || other.native !== 'stable' || !other.remote || markOf(other.remote) !== this.mark) return;
    for (const [one, two] of [[this, other], [other, this]]) {
      one.other = two;
      one.page.soon(() => one.connected(), WIRE_MS);
    }
  }

  connected() {
    if (this.closed) return;
    this.connectionState = 'connected';
    this.onconnectionstatechange?.();
    for (const label of this.other.channels.keys()) {
      if (this.channels.has(label)) continue;
      const channel = this.createDataChannel(label);
      this.ondatachannel?.({ channel });
    }
    for (const channel of this.channels.values()) this.page.soon(() => channel.become('open'));
  }

  lose(state, after) {
    this.page.soon(() => {
      if (this.closed) return;
      this.connectionState = state;
      this.onconnectionstatechange?.();
    }, after);
  }

  close() {
    if (this.closed) return;
    this.closed = true;
    [this.signalingState, this.connectionState] = ['closed', 'closed'];
    const { other } = this;
    if (!other || this.page.dead) return;
    other.page.soon(() => { for (const channel of other.channels.values()) channel.become('closed'); }, WIRE_MS);
    other.lose('disconnected', LOST_AFTER_MS);
    other.lose('failed', FAILED_AFTER_MS);
  }
}

class Page {
  constructor(table, frameMs) {
    Object.assign(this, { table, frameMs, dead: false, sockets: [], errors: [] });
  }

  soon(task, afterMs = 0) {
    const ready = Date.now() + afterMs;
    const at = this.frameMs === 0 ? ready : (Math.floor(ready / this.frameMs) + 1) * this.frameMs;
    setTimeout(() => { if (!this.dead) task(); }, at - Date.now());
  }

  die() {
    this.dead = true;
    for (const socket of this.sockets) this.table.sockets.delete(socket);
    for (const link of this.table.links.filter(({ page, other }) => page === this && other)) {
      link.other.lose('disconnected', LOST_AFTER_MS);
      link.other.lose('failed', FAILED_AFTER_MS);
    }
  }
}

const matches = (event, filter) => Object.entries(filter).every(([name, wanted]) => {
  if (name === 'kinds') return wanted.includes(event.kind);
  return !name.startsWith('#') || event.tags.some(([tag, value]) => tag === name.slice(1) && wanted.includes(value));
});

const socketOf = (table, page) => class {
  constructor(url) {
    Object.assign(this, { readyState: 0, subs: new Map(), page, relay: table.relay(url) });
    table.sockets.add(this);
    page.sockets.push(this);
    page.soon(() => {
      if (this.readyState !== 0) return;
      if (this.relay.isDead) { this.lose(); return; }
      this.readyState = 1;
      this.onopen?.();
    }, this.relay.afterMs);
  }

  lose() {
    if (this.readyState === 3) return;
    this.close();
    this.onerror?.();
    this.onclose?.();
  }

  tell(message) {
    page.soon(() => { if (this.readyState === 1) this.onmessage?.({ data: JSON.stringify(message) }); }, this.relay.afterMs);
  }

  send(raw) {
    if (page.dead || this.relay.isDead) return;
    table.frames.push(raw);
    const [type, first, ...filters] = JSON.parse(raw);
    if (type === 'CLOSE') this.subs.delete(first);
    if (type === 'REQ') {
      this.subs.set(first, filters);
      for (const event of this.relay.events.values()) if (filters.some((filter) => matches(event, filter))) this.tell(['EVENT', first, event]);
      this.tell(['EOSE', first]);
    }
    if (type !== 'EVENT' || table.dropped(first)) return;
    const slot = first.pubkey + first.tags.find(([name]) => name === 'd')[1];
    if (first.created_at < (this.relay.events.get(slot)?.created_at ?? 0)) return;
    this.relay.events.set(slot, first);
    for (const socket of table.sockets) {
      if (socket.relay !== this.relay) continue;
      for (const [id, wanted] of socket.subs) if (wanted.some((filter) => matches(first, filter))) socket.tell(['EVENT', id, first]);
    }
  }

  close() {
    this.readyState = 3;
    table.sockets.delete(this);
  }
};

export class SlowTable {
  constructor(Transport, { hostOffers = false, relay = 'ws://relay', room = 'room' } = {}) {
    Object.assign(this, { Transport, named: relay, room, marks: 0, pages: [], links: [], sockets: new Set(), relays: new Map(), frames: [], dropped: () => false });
    this.tools = nostrTools();
    const [low, high] = [this.tools.generateSecretKey(), this.tools.generateSecretKey()].sort((a, b) => (this.tools.getPublicKey(a) < this.tools.getPublicKey(b) ? -1 : 1));
    this.keys = hostOffers ? { host: high, joiner: low } : { host: low, joiner: high };
    const page = { NostrTools: this.tools, sessionStorage: storage(), localStorage: storage() };
    for (const [role, key] of Object.entries(this.keys)) {
      page.sessionStorage.setItem('wireweave-seat:test:' + room + ':' + role + ':tab:zn_sk', Buffer.from(key).toString('hex'));
      page.sessionStorage.setItem('wireweave-seat:test:' + room + ':' + role + ':tab:zn_pk', this.tools.getPublicKey(key));
    }
    globalThis.window = page;
    Object.defineProperty(globalThis, 'navigator', { value: {}, configurable: true });
    globalThis.RTCSessionDescription = class { constructor(from) { Object.assign(this, from); } };
    globalThis.RTCIceCandidate = class { constructor(from) { Object.assign(this, from); } };
    mock.timers.enable({ apis: ['setTimeout', 'setInterval', 'Date'], now: (day += DAY_MS) });
  }

  relay(url) {
    if (!this.relays.has(url)) this.relays.set(url, { events: new Map(), afterMs: WIRE_MS, isDead: false });
    return this.relays.get(url);
  }

  kill(url) {
    this.relay(url).isDead = true;
    for (const socket of [...this.sockets].filter(({ relay }) => relay === this.relay(url))) socket.page.soon(() => socket.lose());
  }

  open(role, frameMs = 0) {
    const page = new Page(this, frameMs);
    globalThis.WebSocket = socketOf(this, page);
    globalThis.RTCPeerConnection = class { constructor() { return new Link(page); } };
    const Peer = globalThis.RTCPeerConnection;
    const transport = new this.Transport({ relay: this.named, room: this.room, namespace: 'test', displayName: role, portMapper: null });
    const make = transport.session.createPeerConnection;
    transport.session.createPeerConnection = (config) => {
      globalThis.RTCPeerConnection = Peer;
      return make(config);
    };
    transport.session.addEventListener('peer-error', ({ detail }) => page.errors.push(detail.stage + ': ' + detail.message));
    const opened = transport.connect();
    this.pages.push(page);
    return Object.assign(page, { transport, opened, key: this.tools.getPublicKey(this.keys[role]) });
  }

  joined(one, two) {
    return [[one, two], [two, one]].every(([from, to]) => {
      const link = from.transport.session.peers.get(to.key);
      return link?.dc?.readyState === 'open' && link.pc.other?.page === to;
    });
  }

  async run(ms) {
    for (let passed = 0; passed < ms; passed += STEP_MS) {
      mock.timers.tick(STEP_MS);
      await settle();
    }
  }

  async until(done, limitMs) {
    const began = Date.now();
    while (!done()) {
      if (Date.now() - began >= limitMs) return Infinity;
      await this.run(STEP_MS);
    }
    return (Date.now() - began) / 1000;
  }

  async end() {
    for (const page of this.pages) page.dead = true;
    let closed = false;
    Promise.allSettled(this.pages.map(({ opened, transport }) => opened.catch(() => {}).then(() => transport.session.disconnect()))).then(() => { closed = true; });
    while (!closed) await this.run(STEP_MS);
    mock.timers.reset();
  }
}
