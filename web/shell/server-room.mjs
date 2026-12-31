import { claimKey } from './seat-key.mjs';
import { hiddenRoom, PeerTable } from './peer-table.mjs';
import { showRoomError, showTransport } from './room-label.mjs';

const BACKLOG_MAX_BYTES = 32768;
const CONNECT_WITHIN_MS = 10000;
const RETRY_MS = [500, 1000, 2000, 4000, 8000];
const HEAD_BYTES = 5;
const SOURCE_BYTES = 4;
const RELIABLE = 0;
const UNRELIABLE = 1;
const EVERYONE = 0;
const OPEN = 1;

export const REFUSALS = {
  1009: 'a message was larger than the room server allows',
  4000: 'the room server did not understand this page; both need the same version',
  4001: 'the room on this server is full',
  4002: 'another page took this seat in the room',
  4003: 'this page sent more than the room server allows',
};

const hexOf = (bytes) => [...bytes].map((byte) => byte.toString(16).padStart(2, '0')).join('');

class SeatToken extends EventTarget {
  constructor() {
    super();
    this.storage = null;
    this.token = '';
    this.pubkey = '';
  }

  loadFromStorage() {
    const token = this.storage?.getItem('zn_sk');
    if (!/^[0-9a-f]{64}$/.test(token ?? '')) return false;
    this.token = token;
    return true;
  }

  generateKey() {
    this.token = hexOf(crypto.getRandomValues(new Uint8Array(32)));
    this.storage?.setItem('zn_sk', this.token);
  }

  isLoggedIn() {
    return this.token !== '';
  }
}

export class ServerTransport extends PeerTable {
  constructor({ server, room, namespace = 'bevy-shell', displayName = 'player', page = globalThis.document, Socket = globalThis.WebSocket }) {
    super();
    Object.assign(this, { server, room, namespace, displayName, page, Socket });
    this.auth = new SeatToken();
    this.auth.generateKey();
    this.session = new EventTarget();
    this.theirs = new Map();
    this.ours = new Map();
    this.delays = new Map();
    this.socket = null;
    this.number = 0;
    this.seat = null;
    this.tries = 0;
    this.retry = null;
    this.left = false;
  }

  tell(type, detail) {
    this.session.dispatchEvent(new CustomEvent(type, { detail }));
  }

  async connect() {
    this.left = false;
    if (!/^wss?:\/\/[^/]/i.test(this.server)) return this.refuse('the room server address must start with ws:// or wss://');
    showTransport(this.page, 'Room: WebSocket server ' + this.server);
    this.seat = await claimKey(this.auth, `server-seat:${this.namespace}:${this.room}:${this.displayName}`);
    this.hidden = await hiddenRoom(this.namespace, this.room);
    return new Promise((resolve, reject) => this.dial({ resolve, reject }));
  }

  refuse(why) {
    const message = why + '. The page did not switch to WebRTC.';
    showRoomError(this.page, message[0].toUpperCase() + message.slice(1) + ' Reload to try again.');
    this.tell('error', { message });
    return Promise.reject(new Error(message));
  }

  dial(first) {
    let socket;
    try {
      socket = new this.Socket(this.server);
    } catch (error) {
      this.refuse(`cannot reach the room server ${this.server} (${error.message})`).catch(first?.reject ?? (() => {}));
      return;
    }
    socket.binaryType = 'arraybuffer';
    this.socket = socket;
    let waiting = first;
    let over = false;
    const ended = (code) => {
      if (over) return;
      over = true;
      clearTimeout(timer);
      if (this.socket === socket) this.dropped(code, waiting);
    };
    const timer = setTimeout(() => {
      socket.close();
      ended(1006);
    }, CONNECT_WITHIN_MS);
    socket.onopen = () => socket.send(JSON.stringify({ t: 'hello', v: 1, room: this.hidden, token: this.auth.token }));
    socket.onmessage = ({ data }) => {
      if (this.socket !== socket) return;
      if (typeof data !== 'string') {
        this.take(new Uint8Array(data));
        return;
      }
      if (this.hear(JSON.parse(data)) !== 'welcome') return;
      clearTimeout(timer);
      this.tries = 0;
      showRoomError(this.page, '');
      this.tell('connected', { server: this.server });
      waiting?.resolve();
      waiting = null;
    };
    socket.onclose = ({ code }) => ended(code);
    socket.onerror = () => ended(1006);
  }

  dropped(code, waiting) {
    this.socket = null;
    this.number = 0;
    for (const key of [...this.peerKeys.keys()]) this.gone(key);
    this.theirs.clear();
    this.ours.clear();
    this.delays.clear();
    if (this.left) {
      waiting?.reject(new Error('left the room before the server answered'));
      return;
    }
    const refusal = REFUSALS[code];
    if (waiting) {
      this.refuse(refusal ?? `cannot reach the room server ${this.server}`).catch(waiting.reject);
      return;
    }
    if (refusal) {
      this.refuse(refusal).catch(() => {});
      return;
    }
    showRoomError(this.page, `Lost the room server ${this.server}. Trying again.`);
    this.tell('peer-error', { stage: 'server', message: 'lost the room server' });
    this.retry = setTimeout(() => this.dial(null), RETRY_MS[Math.min(this.tries, RETRY_MS.length - 1)]);
    this.tries += 1;
  }

  hear(told) {
    if (told.t === 'welcome') {
      this.number = told.number;
      this.auth.pubkey = told.you;
      for (const peer of told.peers) this.met(peer);
    } else if (told.t === 'join') {
      this.met(told);
    } else if (told.t === 'leave') {
      const key = this.theirs.get(told.n);
      if (key !== undefined) this.gone(key);
    } else if (told.t === 'delays') {
      this.delays = new Map(told.ms);
    }
    return told.t;
  }

  met({ n, id }) {
    if (this.ours.has(id)) this.gone(id);
    this.theirs.set(n, id);
    this.ours.set(id, n);
    this.opened(id);
    this.tell('peer-open', { peerPubkey: id });
  }

  gone(key) {
    this.theirs.delete(this.ours.get(key));
    this.ours.delete(key);
    this.closed(key);
    this.tell('peer-close', { peerPubkey: key });
  }

  take(frame) {
    if (frame.length < SOURCE_BYTES) return;
    const key = this.theirs.get(new DataView(frame.buffer, frame.byteOffset).getUint32(0, true));
    if (key !== undefined) this.inbox.push([this.idFor(key), frame.slice(SOURCE_BYTES)]);
  }

  post(number, kind, bytes) {
    if (this.socket?.readyState !== OPEN || !this.number) return false;
    const body = ArrayBuffer.isView(bytes) ? new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength) : new Uint8Array(bytes);
    const frame = new Uint8Array(HEAD_BYTES + body.length);
    frame[0] = kind;
    new DataView(frame.buffer).setUint32(1, number, true);
    frame.set(body, HEAD_BYTES);
    this.socket.send(frame);
    return true;
  }

  sendAll(bytes) {
    return this.post(EVERYONE, RELIABLE, bytes);
  }

  sendTo(peer, bytes) {
    const number = this.ours.get(this.keyFor(peer));
    return number === undefined ? false : this.post(number, RELIABLE, bytes);
  }

  sendUnreliable(peer, bytes) {
    const number = this.ours.get(this.keyFor(peer));
    if (number === undefined || this.socket?.bufferedAmount > BACKLOG_MAX_BYTES) return false;
    return this.post(number, UNRELIABLE, bytes);
  }

  backlog() {
    return this.peerKeys.size ? this.socket?.bufferedAmount ?? 0 : 0;
  }

  hostRanking() {
    const everyone = [[0, this.number], ...[...this.peerKeys].map(([key, id]) => [id, this.ours.get(key)])];
    const known = everyone.filter(([, number]) => this.delays.has(number));
    return known.map(([peer, number]) => ({
      peer,
      unreachable: 0,
      worst: this.delays.get(number) + Math.max(0, ...known.filter(([, other]) => other !== number).map(([, other]) => this.delays.get(other))),
    }));
  }

  leave() {
    this.left = true;
    clearTimeout(this.retry);
    const socket = this.socket;
    if (socket) {
      socket.close(1000);
      this.dropped(1000, null);
    }
    this.seat?.leave();
    showTransport(this.page, '');
    showRoomError(this.page, '');
    return Promise.resolve();
  }
}
