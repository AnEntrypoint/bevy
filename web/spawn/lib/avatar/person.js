export * from "./person.library.js";

export const clamp = (value, low = 0, high = 1) => (value < low ? low : value > high ? high : value);

export function smooth(from, to, value) {
  const t = clamp((value - from) / (to - from));
  return t * t * (3 - 2 * t);
}

export function hashOf(text) {
  let hash = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) hash = Math.imul(hash ^ text.charCodeAt(i), 0x01000193);
  return hash >>> 0;
}

export const pack8 = (bytes) => (bytes[0] | 0) + (bytes[1] | 0) * 0x100 + (bytes[2] | 0) * 0x10000;

export const unpack8 = (packed) => [packed & 255, (packed >>> 8) & 255, (packed >>> 16) & 255];
