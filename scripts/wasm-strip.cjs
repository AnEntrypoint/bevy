const fs = require('fs');

const [input, output, ...dropNames] = process.argv.slice(2);
const dropped = new Set(dropNames);
const bytes = fs.readFileSync(input);

function leb(at) {
  let value = 0;
  let scale = 1;
  let byte;
  let next = at;
  do {
    byte = bytes[next++];
    value += (byte & 0x7f) * scale;
    scale *= 128;
  } while (byte & 0x80);
  return { value, next };
}

const sections = [];
const customs = {};
let cursor = 8;
while (cursor < bytes.length) {
  const id = bytes[cursor];
  const size = leb(cursor + 1);
  const payload = size.next;
  const end = payload + size.value;
  let name = null;
  let body = payload;
  if (id === 0) {
    const nameLength = leb(payload);
    name = bytes.subarray(nameLength.next, nameLength.next + nameLength.value).toString('utf8');
    body = nameLength.next + nameLength.value;
    customs[name] = (customs[name] || 0) + size.value;
  }
  sections.push({ start: cursor, end, name, id, body });
  cursor = end;
}

const kept = sections.filter((section) => !(section.id === 0 && (dropped.has(section.name) || section.name.startsWith('.debug'))));
const parts = [bytes.subarray(0, 8), ...kept.map((section) => bytes.subarray(section.start, section.end))];
fs.writeFileSync(output, Buffer.concat(parts));
const nameSection = sections.find((section) => section.id === 0 && section.name === 'name');
if (process.env.WASM_STRIP_SAVE_NAMES && nameSection && dropped.has('name')) fs.writeFileSync(process.env.WASM_STRIP_SAVE_NAMES, bytes.subarray(nameSection.body, nameSection.end));
console.log(JSON.stringify({ kind: 'wasm-strip', input: input, bytes: bytes.length, output_bytes: Buffer.concat(parts).length, customs, dropped: sections.filter((section) => !kept.includes(section)).map((section) => section.name) }));
