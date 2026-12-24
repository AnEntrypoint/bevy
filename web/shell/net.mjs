import * as xstate from '../vendor/xstate/dist/xstate.esm.js';
import { createFSM } from '../vendor/wireweave/src/fsm.js';
import { createDataSession } from '../vendor/wireweave/src/data.js';
import { NostrAuth } from '../vendor/wireweave/src/auth.js';
import { RelayPool } from '../vendor/wireweave/src/relay-pool.js';
import { PeerLinks } from './peer-links.mjs';
import { claimKey } from './seat-key.mjs';

const BACKLOG_MAX_BYTES = 32768;
const SIGNALS = 'data-signals-';

class RoomPool extends RelayPool {
  constructor(options) {
    super(options);
    this.speaking = null;
    this.storedOnly = new Map();
    this.addEventListener('relay-status', ({ detail }) => {
      if (detail.status === 'connected') for (const each of this.storedOnly.values()) each.caughtUp.delete(detail.url);
    });
  }

  _handle(url, raw) {
    this.speaking = url;
    try { super._handle(url, raw); } finally { this.speaking = null; }
  }

  subscribe(subId, filters, listener, onEose) {
    const onEvent = this.links.guard(subId, listener);
    if (!this.returning || !subId.startsWith(SIGNALS)) return super.subscribe(subId, filters, onEvent, onEose);
    const caughtUp = new Set();
    const met = new Set();
    const stale = new Set();
    this.storedOnly.set(subId, { caughtUp });
    const id = super.subscribe(subId, filters, (event) => {
      const isStored = !caughtUp.has(this.speaking);
      if (isStored && (!met.has(this.speaking) || stale.has(event.id))) {
        stale.add(event.id);
        this.subs.get(id)?.seen.delete(event.id);
        return;
      }
      onEvent(event);
    }, (url) => {
      caughtUp.add(url);
      met.add(url);
      onEose?.(url);
    });
    return id;
  }

  unsubscribe(subId) {
    this.storedOnly.delete(subId);
    super.unsubscribe(subId);
  }
}

export async function hiddenRoom(namespace, room) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(JSON.stringify([namespace, room])));
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
}

export class WireweaveTransport {
  constructor({ relay = null, room, namespace = 'bevy-shell', displayName = 'player' }) {
    if (typeof window.NostrTools?.generateSecretKey !== 'function') throw new Error('nostr-tools v2 bundle missing');
    this.room = room;
    this.namespace = namespace;
    this.displayName = displayName;
    this.inbox = [];
    this.changes = [];
    this.peerKeys = new Map();
    this.numbers = new Map();
    this.keys = new Map();
    this.seat = null;
    this.auth = new NostrAuth({ nostrTools: window.NostrTools });
    this.auth.generateKey();
    this.pool = new RoomPool({ ...(relay && { relays: [relay].flat() }), verifyEvent: window.NostrTools.verifyEvent });
    this.session = createDataSession({ fsm: createFSM(xstate), xstate, relayPool: this.pool, auth: this.auth, namespace, iceServers: [] });
    this.pool.links = new PeerLinks(this.session);
    this.session.addEventListener('data', ({ detail }) => {
      this.inbox.push([this.idFor(detail.peerPubkey), new Uint8Array(detail.data)]);
    });
    this.session.addEventListener('peer-open', ({ detail }) => {
      if (!detail.unreliable) this.opened(detail.peerPubkey);
    });
    this.session.addEventListener('peer-close', ({ detail }) => {
      if (!detail.unreliable) this.closed(detail.peerPubkey);
    });
    this.session.addEventListener('peer-closed', ({ detail }) => this.closed(detail.peerPubkey));
  }

  forget(id) {
    this.inbox = this.inbox.filter(([from]) => from !== id);
  }

  opened(key) {
    const id = this.idFor(key);
    this.forget(id);
    if (this.peerKeys.has(key)) this.changes.push([id, false]);
    this.peerKeys.set(key, id);
    this.changes.push([id, true]);
  }

  closed(key) {
    if (!this.peerKeys.has(key) || this.session.peers.get(key)?.dc?.readyState === 'open') return;
    this.forget(this.peerKeys.get(key));
    this.changes.push([this.peerKeys.get(key), false]);
    this.peerKeys.delete(key);
  }

  idFor(key) {
    if (key === undefined) return 0;
    if (!this.numbers.has(key)) {
      const id = this.numbers.size + 1;
      this.numbers.set(key, id);
      this.keys.set(id, key);
    }
    return this.numbers.get(key);
  }

  keyFor(id) {
    return this.keys.get(id);
  }

  async connect() {
    this.seat = await claimKey(this.auth, `wireweave-seat:${this.namespace}:${this.room}:${this.displayName}`);
    this.pool.returning = this.seat.returning;
    this.pool.connect();
    return this.session.connect(await hiddenRoom(this.namespace, this.room), { displayName: this.displayName });
  }

  leave() {
    this.seat?.leave();
    return this.session.disconnect();
  }

  sendAll(bytes) {
    return this.session.broadcast(bytes);
  }

  sendTo(peer, bytes) {
    const key = this.keyFor(peer);
    return key === undefined ? false : this.session.send(key, bytes);
  }

  sendUnreliable(peer, bytes) {
    const key = this.keyFor(peer);
    const link = key === undefined ? undefined : this.session.peers.get(key);
    const loose = link?.dcUnreliable?.readyState === 'open' ? link.dcUnreliable : null;
    const channel = loose ?? link?.dc;
    if (!channel || channel.bufferedAmount > BACKLOG_MAX_BYTES) return false;
    return loose ? this.session.sendUnreliable(key, bytes) : this.session.send(key, bytes);
  }

  takeChanges() {
    const out = this.changes;
    this.changes = [];
    return out;
  }

  drain() {
    const out = this.inbox;
    this.inbox = [];
    return out;
  }
}
