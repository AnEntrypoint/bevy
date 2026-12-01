import * as xstate from '/web/vendor/xstate/dist/xstate.esm.js';
import { createFSM } from '/web/vendor/wireweave/src/fsm.js';
import { createDataSession } from '/web/vendor/wireweave/src/data.js';
import { NostrAuth } from '/web/vendor/wireweave/src/auth.js';
import { RelayPool } from '/web/vendor/wireweave/src/relay-pool.js';

export class WireweaveTransport {
  constructor({ relay, room, namespace = 'bevy-shell', displayName = 'player' }) {
    if (typeof window.NostrTools?.generateSecretKey !== 'function') throw new Error('nostr-tools v2 bundle missing');
    this.room = room;
    this.displayName = displayName;
    this.inbox = [];
    this.peerKeys = new Map();
    this.nextId = 1;
    this.auth = new NostrAuth({ nostrTools: window.NostrTools });
    this.auth.generateKey();
    this.pool = new RelayPool({ relays: [relay], verifyEvent: window.NostrTools.verifyEvent });
    this.session = createDataSession({ fsm: createFSM(xstate), xstate, relayPool: this.pool, auth: this.auth, namespace, iceServers: [] });
    this.session.addEventListener('data', (event) => {
      const key = event.detail?.peerPubkey;
      this.inbox.push([this.idFor(key), new Uint8Array(event.detail.data)]);
    });
    this.session.addEventListener('peer-open', (event) => this.idFor(event.detail?.peerPubkey));
    this.session.addEventListener('peer-close', (event) => this.peerKeys.delete(event.detail?.peerPubkey));
  }

  idFor(key) {
    if (key === undefined) return 0;
    if (!this.peerKeys.has(key)) this.peerKeys.set(key, this.nextId++);
    return this.peerKeys.get(key);
  }

  keyFor(id) {
    for (const [key, value] of this.peerKeys) if (value === id) return key;
    return undefined;
  }

  connect() {
    this.pool.connect();
    return this.session.connect(this.room, { displayName: this.displayName });
  }

  sendAll(bytes) {
    return this.session.broadcast(bytes);
  }

  sendTo(peer, bytes) {
    const key = this.keyFor(peer);
    return key === undefined ? false : this.session.send(key, bytes);
  }

  drain() {
    const out = this.inbox;
    this.inbox = [];
    return out;
  }
}
