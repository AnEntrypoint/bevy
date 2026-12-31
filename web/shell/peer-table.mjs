export async function hiddenRoom(namespace, room) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(JSON.stringify([namespace, room])));
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
}

export class PeerTable {
  constructor() {
    this.inbox = [];
    this.changes = [];
    this.peerKeys = new Map();
    this.numbers = new Map();
    this.keys = new Map();
  }

  forget(id) {
    this.inbox = this.inbox.filter(([from]) => from !== id);
  }

  opened(key) {
    const id = this.idFor(key);
    this.forget(id);
    this.peerKeys.set(key, id);
    this.changes.push([id, true]);
  }

  closed(key) {
    const id = this.peerKeys.get(key);
    if (id === undefined) return;
    this.forget(id);
    this.changes.push([id, false]);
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
