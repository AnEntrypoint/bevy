import { deflateSync } from "node:zlib";
import { walk } from "./ast.mjs";
import { staticName } from "./rules.mjs";

const PICTURE = /\.(png|jpe?g|webp)$/, SOUND = /\.(wav|mp3|ogg|m4a|flac)$/, DATA = /norma?l|depth|height|finish|rough|metal|mask|pack|data|relief|bump|occlu|index|noise|orm$/i;
const COLOUR_MAPS = /^(basecolor|albedo|diffuse|colou?r|emissive)$/i;
const keyOf = (p) => (p.type === "Property" && !p.computed ? p.key.name ?? String(p.key.value) : null);
const plain = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

export function pictureUses(world, paths, blocks) {
  const texts = paths.map((path) => world.module(path).text), said = blocks.map((b) => JSON.stringify(b.props)), tables = new Map();
  for (const path of paths) walk(world.module(path).ast, (n) => {
    const key = keyOf(n);
    if (key === null || n.value.type !== "ObjectExpression") return;
    const parts = Object.fromEntries(n.value.properties.map((p) => [keyOf(p), p.value])), source = parts.source;
    if (source?.type !== "Literal" || typeof source.value !== "string") return;
    const all = tables.get(source.value) ?? [], format = parts.format;
    tables.set(source.value, all);
    all.push({ key, colour: !format || (format.type === "Literal" && /-srgb$/.test(format.value)) });
  });
  const sampled = new Map(), onlySampled = (key) => {
    if (!sampled.has(key)) sampled.set(key, texts.every((text) => [...text.matchAll(new RegExp(`(?<![\\w$.])${plain(key)}(?![\\w$])`, "g"))].every((m) => {
      if (/^\s*:\s*\{/.test(text.slice(m.index + key.length))) return true;
      const call = /\btextureSample\w*\(\s*$/.test(text.slice(Math.max(0, m.index - 40), m.index)), sampler = /^\s*,\s*(\w+)/.exec(text.slice(m.index + key.length))?.[1] ?? "";
      return call && sampler !== "" && !/near/i.test(sampler);
    })));
    return sampled.get(key);
  };
  return (name) => {
    if (!PICTURE.test(name.replace(/[?#].*$/, ""))) return { kind: "file", halve: false, normal: false };
    const uses = tables.get(name) ?? [], times = [...texts, ...said].reduce((sum, text) => sum + text.split(name).length - 1, 0);
    const known = uses.length > 0 && uses.length === times, colour = known && uses.every((u) => u.colour && !DATA.test(u.key));
    return { kind: colour ? "colour" : "data", halve: known && uses.every((u) => onlySampled(u.key)), normal: uses.some((u) => /norma?l/i.test(u.key)) };
  };
}
export const mapUse = (key) => ({ kind: COLOUR_MAPS.test(key) ? "colour" : "data", halve: true, normal: /^norma?l/i.test(key) });

const crcOf = (bytes) => { let c = 0xffffffff; for (const b of bytes) { c ^= b; for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0xedb88320 : c >>> 1; } return (c ^ 0xffffffff) >>> 0; };
const chunk = (type, body) => { const out = Buffer.alloc(body.length + 12); out.writeUInt32BE(body.length, 0); out.write(type, 4, "latin1"); body.copy(out, 8); out.writeUInt32BE(crcOf(out.subarray(4, body.length + 8)), body.length + 8); return out; };
export function plainPicture([r, g, b, a], side = 64) {
  const head = Buffer.alloc(13), row = Buffer.alloc(1 + side * 4);
  head.writeUInt32BE(side, 0); head.writeUInt32BE(side, 4); head.set([8, 6, 0, 0, 0], 8);
  for (let x = 0; x < side; x++) row.set([r, g, b, a], 1 + x * 4);
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(Buffer.concat(Array(side).fill(row)))), chunk("IEND", Buffer.alloc(0))]);
}
function silence() {
  const rate = 8000, count = rate / 10, out = Buffer.alloc(44 + count * 2);
  out.write("RIFF", 0); out.writeUInt32LE(36 + count * 2, 4); out.write("WAVEfmt ", 8); out.writeUInt32LE(16, 16); out.writeUInt16LE(1, 20); out.writeUInt16LE(1, 22); out.writeUInt32LE(rate, 24); out.writeUInt32LE(rate * 2, 28); out.writeUInt16LE(2, 32); out.writeUInt16LE(16, 34); out.write("data", 36); out.writeUInt32LE(count * 2, 40);
  return out;
}
function emptyModel() {
  const said = Buffer.from(JSON.stringify({ asset: { version: "2.0" }, scene: 0, scenes: [{ nodes: [0] }], nodes: [{}] })), room = Math.ceil(said.length / 4) * 4, out = Buffer.alloc(20 + room, 32);
  out.write("glTF", 0); out.writeUInt32LE(2, 4); out.writeUInt32LE(out.length, 8); out.writeUInt32LE(room, 12); out.write("JSON", 16); said.copy(out, 20);
  return out;
}
export function standIn(name, { normal } = {}) {
  const bare = name.replace(/[?#].*$/, "");
  if (PICTURE.test(bare)) return { bytes: plainPicture(normal ? [128, 128, 255, 255] : [128, 128, 128, 255]), what: normal ? "a plain picture of a flat normal" : "a plain grey picture" };
  if (SOUND.test(bare)) return { bytes: silence(), what: "a tenth of a second of silence" };
  if (/\.glb$/.test(bare)) return { bytes: emptyModel(), what: "an empty model" };
  return null;
}
