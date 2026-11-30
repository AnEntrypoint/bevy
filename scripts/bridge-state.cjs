const fs = require('fs');
const out = process.argv[2];
const lines = fs.readFileSync(out + '/last-poll.txt', 'utf8').split('\n');
const raw = fs.readFileSync(out + '/console-raw.txt', 'utf8');
const parse = (line, tag) => {
  const at = line.indexOf(tag);
  if (at < 0) return { missing: true, raw: line.slice(0, 300) };
  const text = line.slice(at + tag.length).trim();
  try { return JSON.parse(text); } catch (error) { return { parseError: String(error.message), raw: text.slice(0, 300) }; }
};
const host = parse(lines.find((l) => l.includes('BRIDGE_host')) || '', 'BRIDGE_host ');
const client = parse(lines.find((l) => l.includes('BRIDGE_client')) || '', 'BRIDGE_client ');
const logs = (raw.match(/LOGS (.*)/) || [])[1] || raw.slice(0, 2000);
fs.writeFileSync(out + '/state.json', JSON.stringify({ host, client, logs }, null, 1));
console.log('STATE_WRITTEN', out + '/state.json');
