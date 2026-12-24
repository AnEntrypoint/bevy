'use strict';

const { spawnSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const { speedDocument, speedLine } = require('./lib/spawn-speed-table.cjs');

const HERE = path.resolve(__dirname, '..');
const RUNS = JSON.parse(fs.readFileSync(path.join(__dirname, 'spawn-room-runs.json'), 'utf8'));
const USAGE = 'usage: spawn-room-runs.cjs <folder of the games> <out folder> [--sites=<folder with finished sites>] [--speed=after|only|off] [--speed-gpu=nvidia|amd] [--names=<spawn.names>] [--base=<out folder of an earlier run>] [--table=<file, docs/SPAWN_SPEED.md when every game was measured>] [game ...]';
const NOT_FETCHED = /(\S+): not in the cache, and --offline/g;
const TICKET = process.env.GATE_TICKET;

const [games, out, ...rest] = process.argv.slice(2);
if (!games || !out) {
  console.error(USAGE);
  process.exit(2);
}
const given = (name) => rest.find((word) => word.startsWith('--' + name + '='))?.slice(name.length + 3);
const PASSED_ON = ['speed', 'speed-gpu', 'names'], KNOWN = ['sites', 'base', 'table', ...PASSED_ON];
for (const word of rest) if (word.startsWith('--') && !KNOWN.some((name) => word.startsWith('--' + name + '='))) throw new Error(word + ' is unknown. ' + USAGE);
const sites = given('sites'), base = given('base');
const names = rest.filter((word) => !word.startsWith('--'));
const run = (log, command, args) => {
  const file = fs.openSync(log, 'w');
  const done = spawnSync(command, args, { cwd: HERE, stdio: ['ignore', file, file] });
  fs.closeSync(file);
  return { code: done.status, said: fs.readFileSync(log, 'utf8') };
};

let failed = 0;
for (const name of names.length > 0 ? names : Object.keys(RUNS)) {
  if (!(name in RUNS)) throw new Error(name + ' has no run in scripts/spawn-room-runs.json');
  const place = path.resolve(out, name);
  const site = sites ? path.join(path.resolve(sites), name) : path.join(place, 'site');
  fs.mkdirSync(place, { recursive: true });
  if (!sites) {
    const made = run(path.join(place, 'convert.log'), 'node', ['scripts/spawn/convert.mjs', path.join(path.resolve(games), name), site, '--offline']);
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
  const options = { ...RUNS[name], game: name };
  for (const word of PASSED_ON) if (given(word) !== undefined) options[word] = given(word);
  const expect = [options.expect, ...absent].filter(Boolean).join(',');
  if (expect) options.expect = expect;
  const witness = ['scripts/spawn-room-witness.cjs', site, path.join(place, 'room'), ...Object.entries(options).map(([key, value]) => '--' + key + '=' + value)];
  const isLone = options.speed === 'only', log = path.join(place, isLone ? 'speed.log' : 'room.log'), measured = path.join(place, 'room/speed.json');
  if (options.speed !== 'off') fs.rmSync(measured, { force: true });
  const seen = TICKET ? run(log, 'node', [TICKET, 'run', (isLone ? 'bevy-speed-' : 'bevy-room-') + name, '--', 'timeout', '-k', '20', process.env.ROOM_TIMEOUT || '1200', 'node', ...witness]) : run(log, 'node', witness);
  if (seen.code !== 0) failed += 1;
  console.log(name + ' ' + (/^RESULT .*$/m.exec(seen.said)?.[0] ?? 'NO RESULT, exit ' + seen.code) + ' ' + log);
}
const readSpeed = (folder, name) => {
  const file = path.join(path.resolve(folder), name, 'room/speed.json');
  return fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : null;
};
const every = Object.keys(RUNS), speeds = every.map((name) => readSpeed(out, name)).filter(Boolean);
if (speeds.length > 0) {
  const bases = new Map(base ? every.map((name) => [name, readSpeed(base, name)]).filter(([, speed]) => speed) : []);
  const table = path.resolve(HERE, given('table') ?? (speeds.length === every.length ? 'docs/SPAWN_SPEED.md' : path.join(path.resolve(out), 'SPAWN_SPEED.md')));
  for (const speed of speeds) if (names.length === 0 || names.includes(speed.game)) console.log(speedLine(speed));
  fs.writeFileSync(table, speedDocument(speeds, bases));
  console.log('TABLE ' + table);
}
process.exit(failed === 0 ? 0 : 1);
