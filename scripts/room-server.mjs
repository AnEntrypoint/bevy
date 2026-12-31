#!/usr/bin/env node
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createServer as plainServer } from 'node:http';
import { createServer as secureServer } from 'node:https';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

export const LIMITS = {
  roomSize: 64,
  rooms: 256,
  connections: 1024,
  messageBytes: 1048576,
  messagesPerSecond: 2000,
  bytesPerSecond: 4194304,
  burstSeconds: 4,
  looseQueueBytes: 262144,
  queueBytes: 16777216,
  helloMs: 5000,
  pingMs: 5000,
  silentMs: 20000,
};

const HEX = /^[0-9a-f]{64}$/;
const HANDSHAKE_GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';
const HELLO_BYTES_MAX = 1024;
const CONTROL_BYTES_MAX = 125;
const CLOSE_WAIT_MS = 1000;
const HEAD_BYTES = 5;
const CONTINUES = 0, TEXT = 1, BINARY = 2, CLOSE = 8, PING = 9, PONG = 10;
const UNRELIABLE = 1;
const EVERYONE = 0;

function framed(opcode, payload) {
  const length = payload.length;
  const extra = length < 126 ? 0 : length < 65536 ? 2 : 8;
  const out = Buffer.allocUnsafe(2 + extra + length);
  out[0] = 0x80 | opcode;
  out[1] = extra === 0 ? length : extra === 2 ? 126 : 127;
  if (extra === 2) out.writeUInt16BE(length, 2);
  if (extra === 8) out.writeBigUInt64BE(BigInt(length), 2);
  payload.copy(out, 2 + extra);
  return out;
}

class Connection {
  constructor(socket, limits, hooks) {
    Object.assign(this, { socket, limits, hooks });
    this.chunks = [];
    this.size = 0;
    this.parts = [];
    this.partBytes = 0;
    this.partKind = null;
    this.messages = limits.messagesPerSecond * limits.burstSeconds;
    this.bytes = limits.bytesPerSecond * limits.burstSeconds;
    this.filledAt = performance.now();
    this.heardAt = this.filledAt;
    this.delay = null;
    this.room = null;
    this.gone = false;
  }

  send(opcode, payload) {
    if (!this.gone) this.socket.write(framed(opcode, payload));
  }

  say(told) {
    this.send(TEXT, Buffer.from(JSON.stringify(told)));
  }

  close(code) {
    if (this.gone) return;
    const reason = Buffer.alloc(2);
    reason.writeUInt16BE(code);
    this.send(CLOSE, reason);
    this.drop();
    this.socket.end();
    setTimeout(() => this.socket.destroy(), CLOSE_WAIT_MS).unref();
  }

  drop() {
    if (this.gone) return;
    this.gone = true;
    this.chunks = [];
    this.parts = [];
    this.hooks.left(this);
  }

  within(bytes) {
    const { limits } = this;
    const now = performance.now();
    const seconds = (now - this.filledAt) / 1000;
    this.filledAt = now;
    this.messages = Math.min(limits.messagesPerSecond * limits.burstSeconds, this.messages + seconds * limits.messagesPerSecond) - 1;
    this.bytes = Math.min(limits.bytesPerSecond * limits.burstSeconds, this.bytes + seconds * limits.bytesPerSecond) - bytes;
    return this.messages >= 0 && this.bytes >= 0;
  }

  whole(count) {
    if (this.chunks[0].length < count) this.chunks = [Buffer.concat(this.chunks)];
    return this.chunks[0];
  }

  feed(chunk) {
    if (this.gone) return;
    this.chunks.push(chunk);
    this.size += chunk.length;
    this.heardAt = performance.now();
    while (!this.gone && this.size >= 2 && this.frame());
  }

  frame() {
    let head = this.whole(2);
    const short = head[1] & 0x7f;
    const headBytes = 2 + (short === 126 ? 2 : short === 127 ? 8 : 0) + 4;
    if (this.size < headBytes) return false;
    head = this.whole(headBytes);
    const opcode = head[0] & 0x0f, last = (head[0] & 0x80) !== 0;
    if ((head[0] & 0x70) !== 0 || (head[1] & 0x80) === 0) return this.close(1002);
    const length = short === 126 ? head.readUInt16BE(2) : short === 127 ? Number(head.readBigUInt64BE(2)) : short;
    const most = this.room ? this.limits.messageBytes : HELLO_BYTES_MAX;
    if (opcode >= CLOSE ? length > CONTROL_BYTES_MAX || !last : length + this.partBytes > most) return this.close(opcode >= CLOSE ? 1002 : 1009);
    if (this.size < headBytes + length) return false;
    const all = this.whole(headBytes + length);
    const payload = Buffer.from(all.subarray(headBytes, headBytes + length));
    const mask = all.subarray(headBytes - 4, headBytes);
    for (let i = 0; i < payload.length; i += 1) payload[i] ^= mask[i & 3];
    this.size -= headBytes + length;
    if (all.length > headBytes + length) this.chunks[0] = all.subarray(headBytes + length);
    else this.chunks.shift();
    if (!this.within(headBytes + length)) return this.close(4003);
    this.take(opcode, last, payload);
    return true;
  }

  take(opcode, last, payload) {
    if (opcode === CLOSE) this.close(1000);
    else if (opcode === PING) this.send(PONG, payload);
    else if (opcode === PONG) {
      if (payload.length === 8) this.delay = Math.max(0, Math.round(performance.now() - payload.readDoubleBE(0)));
    } else if (opcode === TEXT || opcode === BINARY) {
      if (this.partKind !== null) this.close(1002);
      else if (last) this.hooks.message(this, opcode, payload);
      else {
        this.partKind = opcode;
        this.parts = [payload];
        this.partBytes = payload.length;
      }
    } else if (opcode === CONTINUES && this.partKind !== null) {
      this.parts.push(payload);
      this.partBytes += payload.length;
      if (!last) return;
      const kind = this.partKind, message = Buffer.concat(this.parts);
      this.partKind = null;
      this.parts = [];
      this.partBytes = 0;
      this.hooks.message(this, kind, message);
    } else this.close(1002);
  }
}

export async function startRoomServer({ port = 0, host = '127.0.0.1', cert = null, key = null, ...more } = {}) {
  const limits = { ...LIMITS, ...more };
  const rooms = new Map();
  const connections = new Set();

  const tell = (room, told, but = null) => {
    for (const member of room.members.values()) if (member !== but) member.say(told);
  };

  const left = (connection) => {
    const { room } = connection;
    if (!room || room.members.get(connection.number) !== connection) return;
    room.members.delete(connection.number);
    if (room.members.size === 0) rooms.delete(room.name);
    else tell(room, { t: 'leave', n: connection.number });
  };

  const join = (connection, payload) => {
    let hello;
    try {
      hello = JSON.parse(payload);
    } catch {
      return connection.close(4000);
    }
    if (hello?.t !== 'hello' || hello.v !== 1 || !HEX.test(hello.room) || !HEX.test(hello.token)) return connection.close(4000);
    const id = createHash('sha256').update(hello.token).digest('hex');
    for (const member of rooms.get(hello.room)?.members.values() ?? []) if (member.id === id) member.close(4002);
    const known = rooms.get(hello.room);
    if (known ? known.members.size >= limits.roomSize : rooms.size >= limits.rooms) return connection.close(4001);
    const room = known ?? { name: hello.room, members: new Map(), next: 1 };
    rooms.set(room.name, room);
    Object.assign(connection, { room, id, number: room.next });
    room.next += 1;
    const peers = [...room.members.values()].map((member) => ({ n: member.number, id: member.id }));
    room.members.set(connection.number, connection);
    connection.say({ t: 'welcome', you: id, number: connection.number, peers });
    tell(room, { t: 'join', n: connection.number, id }, connection);
    connection.send(PING, stamp());
  };

  const relay = (connection, payload) => {
    if (payload.length < HEAD_BYTES) return connection.close(4000);
    const loose = payload[0] === UNRELIABLE;
    const target = payload.readUInt32LE(1);
    const forwarded = Buffer.from(payload.subarray(HEAD_BYTES - 4));
    forwarded.writeUInt32LE(connection.number, 0);
    const frame = framed(BINARY, forwarded);
    const to = target === EVERYONE ? connection.room.members.values() : [connection.room.members.get(target)];
    for (const member of [...to]) {
      if (!member || member === connection || member.gone) continue;
      if (loose && member.socket.writableLength > limits.looseQueueBytes) continue;
      if (member.socket.writableLength > limits.queueBytes) member.close(1013);
      else member.socket.write(frame);
    }
  };

  const message = (connection, opcode, payload) => {
    if (!connection.room && opcode === TEXT) join(connection, payload);
    else if (connection.room && opcode === BINARY) relay(connection, payload);
    else connection.close(4000);
  };

  const stamp = () => {
    const bytes = Buffer.alloc(8);
    bytes.writeDoubleBE(performance.now());
    return bytes;
  };

  const answer = (request, response) => {
    response.writeHead(426, { 'content-type': 'text/plain' });
    response.end('This is a room server. Open a game with server=ws://this-address in its link.\n');
  };
  const server = cert && key ? secureServer({ cert: readFileSync(cert), key: readFileSync(key) }, answer) : plainServer(answer);

  server.on('upgrade', (request, socket, head) => {
    socket.on('error', () => socket.destroy());
    const nonce = request.headers['sec-websocket-key'];
    if (!nonce || request.headers.upgrade?.toLowerCase() !== 'websocket' || request.headers['sec-websocket-version'] !== '13') return socket.end('HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n');
    if (connections.size >= limits.connections) return socket.end('HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\n\r\n');
    const accept = createHash('sha1').update(nonce + HANDSHAKE_GUID).digest('base64');
    socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
    socket.setNoDelay(true);
    const connection = new Connection(socket, limits, { message, left });
    connections.add(connection);
    const waiting = setTimeout(() => { if (!connection.room) connection.close(4000); }, limits.helloMs);
    socket.on('data', (chunk) => connection.feed(chunk));
    socket.on('end', () => socket.destroy());
    socket.on('close', () => {
      clearTimeout(waiting);
      connection.drop();
      connections.delete(connection);
    });
    if (head.length) connection.feed(head);
  });

  const beat = setInterval(() => {
    const now = performance.now();
    for (const connection of connections) {
      if (now - connection.heardAt > limits.silentMs) connection.socket.destroy();
      else if (connection.room) connection.send(PING, stamp());
    }
    for (const room of rooms.values()) tell(room, { t: 'delays', ms: [...room.members.values()].filter((member) => member.delay !== null).map((member) => [member.number, member.delay]) });
  }, limits.pingMs);

  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(port, host, resolve);
  });
  const bound = server.address().port;

  return {
    port: bound,
    url: `${cert && key ? 'wss' : 'ws'}://${host.includes(':') ? `[${host}]` : host}:${bound}`,
    members: () => [...rooms.values()].reduce((count, room) => count + room.members.size, 0),
    close: () => new Promise((resolve) => {
      clearInterval(beat);
      for (const connection of connections) connection.socket.destroy();
      server.close(() => resolve());
      server.closeAllConnections();
    }),
  };
}

const FLAGS = {
  port: 'port',
  host: 'host',
  cert: 'cert',
  key: 'key',
  'room-size': 'roomSize',
  rooms: 'rooms',
  connections: 'connections',
  'message-bytes': 'messageBytes',
  'messages-per-second': 'messagesPerSecond',
  'bytes-per-second': 'bytesPerSecond',
};
const WORDS = new Set(['host', 'cert', 'key']);

export function optionsFrom(args) {
  const { values } = parseArgs({ args, options: Object.fromEntries(Object.keys(FLAGS).map((flag) => [flag, { type: 'string' }])) });
  const options = { port: 8787 };
  for (const [flag, text] of Object.entries(values)) {
    const name = FLAGS[flag];
    if (WORDS.has(name)) options[name] = text;
    else {
      const number = Number(text);
      if (!Number.isInteger(number) || number < (name === 'port' ? 0 : 1)) throw new Error(`--${flag} needs a whole number, not "${text}"`);
      options[name] = number;
    }
  }
  if (Boolean(options.cert) !== Boolean(options.key)) throw new Error('--cert and --key go together');
  return options;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const server = await startRoomServer(optionsFrom(process.argv.slice(2)));
  console.log(`room server listening on ${server.url}`);
}
