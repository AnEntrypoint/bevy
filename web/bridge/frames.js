export const KIND = Object.freeze({ HELLO: 1, ORDERS: 2, HASH: 3, SNAPSHOT: 4 });

export const encodeFrame = (kind, tick, payload = new Uint8Array(0)) => {
  const bytes = new Uint8Array(9 + payload.byteLength);
  const view = new DataView(bytes.buffer);
  view.setUint8(0, kind);
  view.setBigUint64(1, BigInt(tick), true);
  bytes.set(new Uint8Array(payload.buffer ?? payload, payload.byteOffset ?? 0, payload.byteLength), 9);
  return bytes;
};

export const decodeFrame = (bytes) => {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const kind = view.getUint8(0);
  const tick = Number(view.getBigUint64(1, true));
  const payload = bytes.subarray(9);
  if (kind === KIND.HASH) return { kind, tick, payload: view.getBigUint64(9, true).toString(16) };
  if (kind === KIND.HELLO) return { kind, tick, payload: new TextDecoder().decode(payload) };
  return { kind, tick, payload: Array.from(payload) };
};

const FNV_OFFSET = 0xcbf29ce484222325n;
const FNV_PRIME = 0x100000001b3n;
const MASK = (1n << 64n) - 1n;

export const placeholderHash = (tick) => {
  let hash = FNV_OFFSET;
  for (const byte of [tick & 0xff, (tick >> 8) & 0xff, (tick >> 16) & 0xff, (tick >> 24) & 0xff]) {
    hash = ((hash ^ BigInt(byte)) * FNV_PRIME) & MASK;
  }
  return hash;
};
