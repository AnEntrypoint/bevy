import { createHash } from 'node:crypto';
import { cpSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';

const LEFT_ON_THE_HOST = 'slim-files.json';

const filesUnder = (root, at = root) =>
  readdirSync(at, { withFileTypes: true }).flatMap((entry) => {
    const path = join(at, entry.name);
    if (entry.isDirectory()) return filesUnder(root, path);
    return statSync(path).isFile() ? [relative(root, path)] : [];
  });

const hashOf = (bytes) => createHash('sha256').update(bytes).digest('hex');

const numberAt = (bytes, start) => {
  let value = 0;
  let scale = 1;
  let at = start;
  for (;;) {
    const byte = bytes[at++];
    value += (byte & 127) * scale;
    if (byte < 128) return [value, at];
    scale *= 128;
  }
};

export const withoutNames = (bytes) => {
  const kept = [bytes.subarray(0, 8)];
  for (let at = 8; at < bytes.length; ) {
    const [size, body] = numberAt(bytes, at + 1);
    const end = body + size;
    const [length, text] = bytes[at] === 0 ? numberAt(bytes, body) : [0, 0];
    const name = bytes[at] === 0 ? bytes.subarray(text, text + length).toString() : '';
    if (name !== 'name' && !name.startsWith('.debug')) kept.push(bytes.subarray(at, end));
    at = end;
  }
  return Buffer.concat(kept);
};

const read = (root, path) => {
  const bytes = readFileSync(join(root, path));
  return path.endsWith('.wasm') ? withoutNames(bytes) : bytes;
};

const listed = (root) => Object.fromEntries(filesUnder(root).map((path) => [path, hashOf(read(root, path))]));

const [verb, build, other, out] = process.argv.slice(2);
if (verb === 'list') {
  writeFileSync(other, JSON.stringify(listed(build)));
} else if (verb === 'cut') {
  const had = JSON.parse(readFileSync(other, 'utf8'));
  const known = new Map(Object.entries(had).map(([path, hash]) => [hash, path]));
  const files = {};
  let sent = 0;
  for (const path of filesUnder(build)) {
    const bytes = read(build, path);
    const hash = hashOf(bytes);
    files[path] = { hash, from: known.get(hash) ?? null };
    if (known.has(hash)) continue;
    mkdirSync(dirname(join(out, path)), { recursive: true });
    writeFileSync(join(out, path), bytes);
    sent += 1;
  }
  writeFileSync(join(out, LEFT_ON_THE_HOST), JSON.stringify(files));
  console.log(`SLIM ${sent} of ${Object.keys(files).length} files changed`);
} else if (verb === 'join') {
  const files = JSON.parse(readFileSync(join(build, LEFT_ON_THE_HOST), 'utf8'));
  for (const [path, { from }] of Object.entries(files)) {
    if (from === null) continue;
    mkdirSync(dirname(join(build, path)), { recursive: true });
    if (from.endsWith('.wasm')) writeFileSync(join(build, path), read(other, from));
    else cpSync(join(other, from), join(build, path));
  }
  const wrong = Object.entries(files).filter(([path, { hash }]) => hashOf(read(build, path)) !== hash);
  if (wrong.length > 0) {
    console.error(`SLIM FAIL ${wrong.length} files differ: ${wrong.slice(0, 5).map(([path]) => path)}`);
    process.exit(1);
  }
  rmSync(join(build, LEFT_ON_THE_HOST));
  console.log(`SLIM WHOLE ${Object.keys(files).length} files`);
} else {
  console.error('usage: slim-build.mjs list <build> <list.json> | cut <build> <list.json> <out> | join <out> <old build>');
  process.exit(2);
}
