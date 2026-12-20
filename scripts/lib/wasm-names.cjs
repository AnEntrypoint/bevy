const fs = require('fs');

function readNames(file) {
  if (!file || !fs.existsSync(file)) return null;
  const bytes = fs.readFileSync(file);
  const names = new Map();
  let at = 0;
  const leb = () => { let value = 0; let scale = 1; let byte; do { byte = bytes[at++]; value += (byte & 0x7f) * scale; scale *= 128; } while (byte & 0x80); return value; };
  while (at < bytes.length) {
    const id = bytes[at++];
    const size = leb();
    const end = at + size;
    if (id === 1) {
      const count = leb();
      for (let i = 0; i < count; i++) { const index = leb(); const length = leb(); names.set(index, bytes.subarray(at, at + length).toString('utf8')); at += length; }
    }
    at = end;
  }
  return names;
}

function systemOf(name) {
  const at = name.lastIndexOf('(), (), ');
  if (!name.includes('FunctionSystem<') || at < 0) return null;
  let depth = 0;
  let end = at + 8;
  for (; end < name.length; end++) {
    if (name[end] === '<') depth++;
    if (name[end] === '>') { if (depth === 0) break; depth--; }
  }
  return 'system ' + name.slice(at + 8, end);
}

function shorten(name) {
  const clean = name.replace(/\[[0-9a-f]{8,16}\]/g, '').replace(/::h[0-9a-f]{16}$/, '');
  return systemOf(clean) || clean.replace(/<[^<>]*>/g, (m) => (m.length > 70 ? '<..>' : m));
}

function labeler(names) {
  return (callFrame) => {
    let name = callFrame.functionName || '(anonymous)';
    const m = /^\$?func(\d+)$|^wasm-function\[(\d+)\]$/.exec(name);
    if (m && names) name = names.get(Number(m[1] || m[2])) || name;
    return shorten(name);
  };
}

module.exports = { readNames, systemOf, shorten, labeler };
