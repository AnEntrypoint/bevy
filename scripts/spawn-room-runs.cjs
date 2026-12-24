'use strict';

const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');

const HERE = path.resolve(__dirname, '..');
const RUNS = JSON.parse(fs.readFileSync(path.join(__dirname, 'spawn-room-runs.json'), 'utf8'));
const USAGE = 'usage: spawn-room-runs.cjs <folder of the games> <out folder> [--sites=<folder with finished sites>] [game ...]';
const NOT_FETCHED = /(\S+): not in the cache, and --offline/g;
const TICKET = process.env.GATE_TICKET;

const [games, out, ...rest] = process.argv.slice(2);
if (!games || !out) {
  console.error(USAGE);
  process.exit(2);
}
const sites = rest.find((word) => word.startsWith('--sites='))?.slice(8);
const names = rest.filter((word) => !word.startsWith('--'));
const run = (command, args) => {
  const done = spawnSync(command, args, { cwd: HERE, encoding: 'utf8', maxBuffer: 1 << 28 });
  return { code: done.status, said: done.stdout + done.stderr };
};

let failed = 0;
for (const name of names.length > 0 ? names : Object.keys(RUNS)) {
  if (!(name in RUNS)) throw new Error(name + ' has no run in scripts/spawn-room-runs.json');
  const place = path.resolve(out, name);
  const site = sites ? path.join(path.resolve(sites), name) : path.join(place, 'site');
  fs.mkdirSync(place, { recursive: true });
  if (!sites) {
    const made = run('node', ['scripts/spawn/convert.mjs', path.join(path.resolve(games), name), site, '--offline']);
    fs.writeFileSync(path.join(place, 'convert.log'), made.said);
    const gaps = /^(\d+) not carried over/m.exec(made.said)?.[1];
    if (gaps) console.log(name + ' was converted with ' + gaps + ' gaps, named in ' + path.join(place, 'convert.log'));
    if (made.code !== 0 && !gaps) {
      failed += 1;
      console.log(name + ' CONVERT FAIL ' + path.join(place, 'convert.log'));
      continue;
    }
  }
  const report = path.join(site, 'CONVERSION.md');
  const absent = fs.existsSync(report) ? [...new Set([...fs.readFileSync(report, 'utf8').matchAll(NOT_FETCHED)].map(([, file]) => file.replace(/[`*]/g, '')))] : [];
  if (absent.length > 0) console.log(name + ' lacks ' + absent.length + ' files that the conversion was not allowed to fetch; their absence is expected');
  const options = { ...RUNS[name] };
  const expect = [options.expect, ...absent].filter(Boolean).join(',');
  if (expect) options.expect = expect;
  const witness = ['scripts/spawn-room-witness.cjs', site, path.join(place, 'room'), ...Object.entries(options).map(([key, value]) => '--' + key + '=' + value)];
  const seen = TICKET ? run('node', [TICKET, 'run', 'bevy-room-' + name, '--', 'timeout', '-k', '20', process.env.ROOM_TIMEOUT || '900', 'node', ...witness]) : run('node', witness);
  fs.writeFileSync(path.join(place, 'room.log'), seen.said);
  if (seen.code !== 0) failed += 1;
  console.log(name + ' ' + (/^RESULT .*$/m.exec(seen.said)?.[0] ?? 'NO RESULT, exit ' + seen.code) + ' ' + path.join(place, 'room.log'));
}
process.exit(failed === 0 ? 0 : 1);
