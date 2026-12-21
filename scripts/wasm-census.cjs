const fs = require('fs');
const bytes = fs.readFileSync(process.argv[2]);
let at = 8;
const leb = () => { let value = 0; let scale = 1; let byte; do { byte = bytes[at++]; value += (byte & 0x7f) * scale; scale *= 128; } while (byte & 0x80); return value; };
const names = { 0: 'custom', 1: 'type', 2: 'import', 3: 'function', 4: 'table', 5: 'memory', 6: 'global', 7: 'export', 8: 'start', 9: 'element', 10: 'code', 11: 'data', 12: 'datacount' };
const sections = {};
let functions = 0;
let imported = 0;
let largest = [];
while (at < bytes.length) {
  const id = bytes[at++];
  const size = leb();
  const start = at;
  let name = names[id] || String(id);
  if (id === 0) { const length = leb(); name = 'custom:' + bytes.subarray(at, at + length).toString('utf8'); }
  sections[name] = (sections[name] || 0) + size;
  at = start;
  if (id === 3) functions = leb();
  if (id === 2) { const count = leb(); for (let i = 0; i < count; i++) { for (let k = 0; k < 2; k++) { const length = leb(); at += length; } const kind = bytes[at++]; if (kind === 0) { imported++; leb(); } else if (kind === 1) { at++; const flags = leb(); leb(); if (flags & 1) leb(); } else if (kind === 2) { const flags = leb(); leb(); if (flags & 1) leb(); } else if (kind === 3) { at += 2; } else if (kind === 4) { at++; leb(); } } }
  if (id === 10) { const count = leb(); const sizes = []; for (let i = 0; i < count; i++) { const body = leb(); sizes.push(body); at += body; } sizes.sort((a, b) => b - a); largest = sizes.slice(0, 3); sections.codeBodies = count; sections.codeMedianBody = sizes[Math.floor(sizes.length / 2)]; }
  at = start + size;
}
console.log(JSON.stringify({ bytes: bytes.length, functions, imported, sections, largest }));
