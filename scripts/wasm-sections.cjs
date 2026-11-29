const fs = require('fs');

const bytes = fs.readFileSync(process.argv[2]);
const leb = (at) => {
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
};
const report = {};
let cursor = 8;
while (cursor < bytes.length) {
  const id = bytes[cursor];
  const size = leb(cursor + 1);
  const payload = size.next;
  if (id === 0) {
    const name = leb(payload);
    const key = 'custom:' + bytes.subarray(name.next, name.next + name.value).toString('utf8');
    report[key] = (report[key] || 0) + size.value;
  } else {
    report['section' + id] = size.value;
  }
  cursor = payload + size.value;
}
console.log('WASM_SECTIONS ' + JSON.stringify(report));
