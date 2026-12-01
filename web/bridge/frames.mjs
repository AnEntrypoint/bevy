export const KIND = Object.freeze({ HELLO: 1, ORDERS: 2, HASH: 3, SNAPSHOT: 4, DELTA: 5 });
export const PROTOCOL = 1;

export const encodeFrame = (kind, tick, payload = new Uint8Array(0)) => {
  const body = payload instanceof ArrayBuffer ? new Uint8Array(payload) : payload;
  const bytes = new Uint8Array(9 + body.byteLength);
  const view = new DataView(bytes.buffer);
  view.setUint8(0, kind);
  view.setBigUint64(1, BigInt(tick), true);
  bytes.set(body, 9);
  return bytes;
};

export const decodeFrame = (bytes) => {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const kind = view.getUint8(0);
  const tick = Number(view.getBigUint64(1, true));
  const body = bytes.subarray(9);
  const bodyView = new DataView(body.buffer, body.byteOffset, body.byteLength);
  if (kind === KIND.HELLO) {
    return { kind, tick, role: bodyView.getUint8(0), seed: bodyView.getBigUint64(1, true), protocol: bodyView.getUint32(9, true) };
  }
  if (kind === KIND.HASH) return { kind, tick, hash: bodyView.getBigUint64(0, true) };
  if (kind === KIND.SNAPSHOT || kind === KIND.DELTA) return { kind, tick, body };
  if (kind === KIND.ORDERS) {
    const count = bodyView.getUint16(0, true);
    const orders = [];
    for (let i = 0; i < count; i += 1) {
      const at = 2 + i * ORDER_BYTES;
      orders.push({ player: bodyView.getUint8(at), cmd: bodyView.getUint8(at + 1), unit: bodyView.getUint32(at + 2, true), x: bodyView.getInt32(at + 6, true), y: bodyView.getInt32(at + 10, true), aux: bodyView.getInt32(at + 14, true) });
    }
    return { kind, tick, orders };
  }
  return { kind, tick, payload: Array.from(body) };
};

export const helloFrame = (role, seed) => {
  const body = new ArrayBuffer(13);
  const view = new DataView(body);
  view.setUint8(0, role);
  view.setBigUint64(1, seed, true);
  view.setUint32(9, PROTOCOL, true);
  return encodeFrame(KIND.HELLO, 0, body);
};

export const ORDER_BYTES = 18;

export const ordersFrame = (tick, orders) => {
  const body = new ArrayBuffer(2 + orders.length * ORDER_BYTES);
  const view = new DataView(body);
  view.setUint16(0, orders.length, true);
  orders.forEach((order, i) => {
    const at = 2 + i * ORDER_BYTES;
    view.setUint8(at, order.player);
    view.setUint8(at + 1, order.cmd);
    view.setUint32(at + 2, order.unit, true);
    view.setInt32(at + 6, order.x, true);
    view.setInt32(at + 10, order.y, true);
    view.setInt32(at + 14, order.aux ?? 0, true);
  });
  return encodeFrame(KIND.ORDERS, tick, body);
};

export const hashFrame = (tick, hash) => {
  const body = new ArrayBuffer(8);
  new DataView(body).setBigUint64(0, hash, true);
  return encodeFrame(KIND.HASH, tick, body);
};

const FNV_OFFSET = 0xcbf29ce484222325n;
const FNV_PRIME = 0x100000001b3n;
const MASK = (1n << 64n) - 1n;

export const mix = (state, bytes) => {
  let hash = state;
  for (const byte of bytes) hash = ((hash ^ BigInt(byte)) * FNV_PRIME) & MASK;
  return hash;
};

export const u64bytes = (value) => {
  const out = [];
  let v = BigInt(value) & MASK;
  for (let i = 0; i < 8; i += 1) { out.push(Number(v & 0xffn)); v >>= 8n; }
  return out;
};

export const stepState = (state, tick, orders) => {
  let hash = mix(state, u64bytes(tick));
  for (const order of orders) hash = mix(hash, [order.player, order.cmd, ...u64bytes(order.arg)]);
  return hash;
};

export const initialState = (seed) => mix(FNV_OFFSET, u64bytes(seed));
