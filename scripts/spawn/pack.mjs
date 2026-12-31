import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { brotliCompressSync, constants } from "node:zlib";
import { sha } from "./net.mjs";

export function joined(entries) {
  const head = Buffer.from(JSON.stringify(entries.map(([path, bytes]) => [path, bytes.length]))), length = Buffer.alloc(4);
  length.writeUInt32LE(head.length);
  return Buffer.concat([length, head, ...entries.map(([, bytes]) => bytes)]);
}

function squeezed(bytes, cache) {
  const kept = join(cache, sha(bytes) + ".br");
  if (existsSync(kept)) return readFileSync(kept);
  const small = brotliCompressSync(bytes, { params: { [constants.BROTLI_PARAM_QUALITY]: 11, [constants.BROTLI_PARAM_LGWIN]: 24, [constants.BROTLI_PARAM_SIZE_HINT]: bytes.length } });
  mkdirSync(cache, { recursive: true });
  writeFileSync(kept, small);
  return small;
}

export function packOf(files, paths, cache) {
  const entries = [...paths].sort().map((path) => [path, Buffer.from(files.get(path))]);
  const groups = [["engine", entries.filter(([path]) => path.endsWith(".wasm"))], ["code", entries.filter(([path]) => !path.endsWith(".wasm"))]];
  const made = new Map(), parts = [];
  for (const [name, group] of groups) {
    if (group.length === 0) continue;
    const bytes = squeezed(joined(group), cache), at = `spawn-pack/${name}-${sha(bytes).slice(0, 12)}.br`;
    made.set(at, bytes);
    parts.push({ at, packed: bytes.length });
  }
  return { files: made, pack: { id: sha(parts.map((part) => part.at).join("\n")).slice(0, 16), parts } };
}
