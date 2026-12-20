const fs = require('fs');
const args = Object.fromEntries(process.argv.slice(2).map((a) => { const [k, ...v] = a.replace(/^--/, '').split('='); return [k, v.join('=')]; }));
const profile = JSON.parse(fs.readFileSync(args.profile, 'utf8'));
const readNames = (file) => {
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
};
const names = readNames(args.names);
const systemOf = (name) => {
  const at = name.lastIndexOf('(), (), ');
  if (!name.includes('FunctionSystem<') || at < 0) return null;
  let depth = 0;
  let end = at + 8;
  for (; end < name.length; end++) {
    if (name[end] === '<') depth++;
    if (name[end] === '>') { if (depth === 0) break; depth--; }
  }
  return 'system ' + name.slice(at + 8, end);
};
const shorten = (name) => {
  const clean = name.replace(/\[[0-9a-f]{8,16}\]/g, '').replace(/::h[0-9a-f]{16}$/, '');
  return systemOf(clean) || clean.replace(/<[^<>]*>/g, (m) => (m.length > 70 ? '<..>' : m));
};
const nodes = new Map(profile.nodes.map((n) => [n.id, n]));
const parent = new Map();
for (const n of profile.nodes) for (const c of n.children || []) parent.set(c, n.id);
const label = (n) => {
  let name = n.callFrame.functionName || '(anonymous)';
  const m = /^\$?func(\d+)$|^wasm-function\[(\d+)\]$/.exec(name);
  if (m && names) name = names.get(Number(m[1] || m[2])) || name;
  return shorten(name);
};
const times = [];
let t = profile.startTime;
for (const d of profile.timeDeltas) { t += d; times.push(t); }
const end = times[times.length - 1];
const from = end - Number(args.lastSeconds || 30) * 1e6;
const self = new Map();
const inclusive = new Map();
let busy = 0;
let idle = 0;
for (let i = 1; i < profile.samples.length; i++) {
  if (times[i] < from) continue;
  const ms = (times[i] - times[i - 1]) / 1000;
  const leaf = nodes.get(profile.samples[i]);
  const leafName = label(leaf);
  if (leafName === '(idle)') { idle += ms; continue; }
  busy += ms;
  self.set(leafName, (self.get(leafName) || 0) + ms);
  const chain = [];
  for (let id = profile.samples[i]; id !== undefined; id = parent.get(id)) chain.push(label(nodes.get(id)));
  const cut = args.within ? chain.indexOf(args.within) : chain.length;
  if (cut < 0) { busy -= ms; self.set(leafName, self.get(leafName) - ms); continue; }
  const seen = new Set();
  for (const name of chain.slice(0, cut + (args.within ? 1 : 0))) {
    if (seen.has(name)) continue;
    seen.add(name);
    inclusive.set(name, (inclusive.get(name) || 0) + ms);
  }
}
const seconds = (end - from) / 1e6;
if (args.callers) {
  const callers = new Map();
  for (let i = 1; i < profile.samples.length; i++) {
    if (times[i] < from) continue;
    const ms = (times[i] - times[i - 1]) / 1000;
    let id = profile.samples[i];
    let found = false;
    const chain = [];
    for (; id !== undefined; id = parent.get(id)) {
      const name = label(nodes.get(id));
      if (found) chain.push(name);
      if (!found && name === args.callers) found = true;
      if (chain.length >= Number(args.depth || 3)) break;
    }
    if (!found) continue;
    const key = chain.join(' < ');
    callers.set(key, (callers.get(key) || 0) + ms);
  }
  console.log('CALLERS of ' + args.callers);
  for (const [key, ms] of [...callers.entries()].sort((a, b) => b[1] - a[1]).slice(0, 15)) console.log(`  ${(ms / seconds).toFixed(2).padStart(7)} ms/s  ${key.slice(0, 400)}`);
  process.exit(0);
}
const top = (map, n, filter) => [...map.entries()].filter(([name]) => !filter || new RegExp(filter).test(name)).sort((a, b) => b[1] - a[1]).slice(0, n).map(([name, ms]) => `${(ms / seconds).toFixed(2).padStart(7)} ms/s  ${name}`);
console.log(`WINDOW seconds=${seconds.toFixed(1)} busy_ms_per_s=${(busy / seconds).toFixed(1)} idle_ms_per_s=${(idle / seconds).toFixed(1)}`);
console.log('INCLUSIVE');
for (const row of top(inclusive, Number(args.top || 70), args.filter)) console.log('  ' + row);
console.log('SELF');
for (const row of top(self, Number(args.self || 40))) console.log('  ' + row);
