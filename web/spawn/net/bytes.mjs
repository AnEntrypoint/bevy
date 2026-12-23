const encoder = new TextEncoder();
const decoder = new TextDecoder();
const TWO32 = 4294967296;

export class Writer {
  constructor(size = 2048) {
    this.bytes = new Uint8Array(size);
    this.view = new DataView(this.bytes.buffer);
    this.at = 0;
  }

  room(more) {
    if (this.at + more <= this.bytes.length) return;
    const grown = new Uint8Array(Math.max(this.bytes.length * 2, this.at + more));
    grown.set(this.bytes.subarray(0, this.at));
    this.bytes = grown;
    this.view = new DataView(grown.buffer);
  }

  reset() {
    this.at = 0;
    return this;
  }

  u8(value) {
    this.room(1);
    this.bytes[this.at++] = value;
  }

  u32(value) {
    this.room(4);
    this.view.setUint32(this.at, value, true);
    this.at += 4;
  }

  f32(value) {
    this.room(4);
    this.view.setFloat32(this.at, value, true);
    this.at += 4;
  }

  f64(value) {
    this.room(8);
    this.view.setFloat64(this.at, value, true);
    this.at += 8;
  }

  uint(value) {
    this.room(8);
    let rest = value;
    while (rest >= 128) {
      this.bytes[this.at++] = (rest % 128) | 128;
      rest = Math.floor(rest / 128);
    }
    this.bytes[this.at++] = rest;
  }

  int(value) {
    this.uint(value < 0 ? -value * 2 - 1 : value * 2);
  }

  text(value) {
    this.blob(encoder.encode(value));
  }

  blob(bytes) {
    this.uint(bytes.length);
    this.raw(bytes);
  }

  raw(bytes) {
    this.room(bytes.length);
    this.bytes.set(bytes, this.at);
    this.at += bytes.length;
  }

  done() {
    return this.bytes.slice(0, this.at);
  }
}

export class Reader {
  constructor(bytes) {
    this.bytes = bytes;
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    this.at = 0;
  }

  get left() {
    return this.bytes.length - this.at;
  }

  u8() {
    if (this.at >= this.bytes.length) throw new RangeError('a packet ends early');
    return this.bytes[this.at++];
  }

  u32() {
    const value = this.view.getUint32(this.at, true);
    this.at += 4;
    return value;
  }

  f32() {
    const value = this.view.getFloat32(this.at, true);
    this.at += 4;
    return value;
  }

  f64() {
    const value = this.view.getFloat64(this.at, true);
    this.at += 8;
    return value;
  }

  uint() {
    let value = 0;
    let scale = 1;
    for (;;) {
      const byte = this.u8();
      value += (byte & 127) * scale;
      if (byte < 128) return value;
      scale *= 128;
      if (scale > 2 ** 53) throw new RangeError('a number in a packet is too long');
    }
  }

  int() {
    const value = this.uint();
    return value % 2 === 1 ? -(value + 1) / 2 : value / 2;
  }

  raw(length) {
    if (length > this.left) throw new RangeError('a packet ends early');
    const out = this.bytes.subarray(this.at, this.at + length);
    this.at += length;
    return out;
  }

  blob() {
    return this.raw(this.uint());
  }

  text() {
    return decoder.decode(this.blob());
  }
}

export const mix = (hash, value) => {
  let h = Math.imul(hash ^ value, 0x5bd1e995);
  h ^= h >>> 15;
  return Math.imul(h, 0x27d4eb2d) >>> 0;
};

export const hashText = (text) => {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i += 1) h = Math.imul(h ^ text.charCodeAt(i), 0x01000193);
  return mix(h >>> 0, text.length);
};

const float = new Float64Array(1);
const words = new Uint32Array(float.buffer);
export const hashNumber = (hash, value) => {
  float[0] = value === 0 ? 0 : value;
  return mix(mix(hash, words[0]), words[1]);
};

export const randomId = () => {
  const out = new Uint32Array(1);
  do crypto.getRandomValues(out); while (out[0] === 0 || out[0] >= TWO32 - 1);
  return out[0];
};
