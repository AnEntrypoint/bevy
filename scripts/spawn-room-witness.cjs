'use strict';

const fs = require('node:fs');
const { HEADLESS } = require('./lib/browser-window.cjs');
const path = require('node:path');
const { spawn } = require('node:child_process');
const net = require('node:net');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { serve } = require('./static-serve.cjs');
const { SiteMirror } = require('./lib/site-mirror.cjs');
const { contentOfFile, sayContent } = require('./lib/picture-content.cjs');
const { CHROME_ARGS, mirrorFrames } = require('./kaggle/browser.cjs');
const { SOFTWARE_ARGS } = require('./lib/game-renderer.cjs');
const { checkAsked, watchAsked } = require('./lib/spawn-asked.cjs');
const { measureSpeed } = require('./lib/spawn-speed.cjs');
const { speedLine } = require('./lib/spawn-speed-table.cjs');

const USAGE = 'usage: spawn-room-witness.cjs <site folder or https address> <out folder> [--host-gpu=nvidia|amd|software] [--joiner-gpu=nvidia|amd|software] [--walks=keys|pointer|mover|none] [--person=<property that only the bodies of players have, else found>] [--host-way=x,z] [--joiner-way=x,z] [--pushes=<block name or property@joiner>] [--from=x,z] [--press=KeyE] [--tells=<property.field that is true while its player holds a key>@<key>] [--push-way=x,z] [--push-seconds=n] [--shares=property.field,... or, of a Spawn 6 game, <row id, player or @world>:<path>,...] [--expect=<part of a missing file or of an error that is known>,...] [--relay=own|<wss address>, own (the relay of the site itself) for an https address, else one started here] [--cache=<folder that keeps the files of an https address>] [--speed=after|only|off, one page alone measured into <out>/speed.json, after unless drawn in software] [--speed-gpu=nvidia|amd] [--names=<spawn.names beside the engine it belongs to>] [--game=<name in the tables>]';
const ICDS = { nvidia: '/usr/share/vulkan/icd.d/nvidia_icd.json', amd: '/usr/share/vulkan/icd.d/radeon_icd.json' };
const SOFTWARE_CHROME_ARGS = ['--no-sandbox', ...SOFTWARE_ARGS, '--disable-gpu-watchdog', '--disable-hang-monitor'];
const ROOM_ARGS = ['--no-proxy-server', '--force-webrtc-ip-handling-policy=default_public_and_private_interfaces', '--allow-loopback-in-peer-connection', '--disable-features=WebRtcHideLocalIpsWithMdns', '--autoplay-policy=no-user-gesture-required', '--mute-audio'];
const VIEWPORT = { width: 960, height: 540 };
const SOFTWARE_VIEWPORT = { width: 480, height: 270 };
const SOFTWARE_FRAME_MS = 60000;
const DRAWN_WITHIN_MS = Number(process.env.DRAWN_WITHIN_MS || 240000);
const MEETS_WITHIN_MS = 60000;
const AGREES_WITHIN_MS = 15000;
const RETURNS_WITHIN_MS = 90000;
const WALK_MS = 1500;
const STEER_MS = 100;
const STEER_WITHIN_MS = 25000;
const MOVED_M = 0.5;
const FALLS_M = 4;
const SAME_PLACE_M = 0.35;
const STOOD_M = 0.1;
const RETURNS_NEAR_M = 2;
const ARRIVED_M = 0.5;
const REACHES_M = 1.2;
const DRIVEN_M = 4;
const LEFT_BEHIND_M = 9;
const PRESS_EVERY_MS = 2500;
const PRESSES = 4;
const STANDS_MS = 700;
const SHOT_TRIES = 3;
const LAG_WITHIN_MS = 60000;
const MOST_LAG_MS = 1000;
const PACE_MS = 3000;
const SLOWEST_PACE = 0.8;
const RELAY_WITHIN_MS = 20000;
const DRIVES_WITHIN_MS = 15000;
const DRIVE_KEYS = ['KeyW', 'KeyS'];
const PROBLEMS_SHOWN = 12;
const KEEPS_SECONDS = 600;
const SPEEDS = ['after', 'only', 'off'];
const SAID_CHARS = 220;
const NO_FRAME = /the canvas gave no frame/;
const LISTED_AS_FILE = /^error Failed to load resource/;
const GPU_FAULT = /used in submit|while destroyed|destroyed (texture|buffer|device)|device was lost|external Instance reference|out[ _]?of[ _]?(device[ _]?)?memory|GPUValidationError|uncaptured|\[Invalid |is invalid|validation error/i;
const FAULT = /^(error|thrown|the page crashed)/;
const REFUSED_SAID = 'the site answered 403';
const OPTIONAL_FILE = /\/favicon\.ico(\?|$)/;
const HARMLESS = /^warning (Compilation log for .*warning\(s\) generated|A valid external Instance reference no longer exists)|^\w+ WebSocket connection to 'wss:\/\/[^']+' failed/s;

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const pair = (text) => {
  const numbers = text.split(',').map(Number);
  if (numbers.length !== 2 || numbers.some(Number.isNaN)) throw new Error(text + ' is not x,z. ' + USAGE);
  return numbers;
};
const along = (a, b) => (a && b ? Math.hypot(a.x - b.x, a.z - b.z) : Infinity), fell = (a, b) => (a && b ? a.y - b.y : Infinity);
const apart = (a, b) => (a && b ? Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z) : Infinity);
const round = (value) => (typeof value === 'number' ? Math.round(value * 100) / 100 : value);
const place = (at) => (at ? [at.x, at.y, at.z].map(round).join(' ') : 'nowhere');

function readArguments(args) {
  const [site, out, ...rest] = args;
  if (!site || !out) throw new Error(USAGE);
  const options = { 'host-gpu': 'nvidia', 'joiner-gpu': 'nvidia', walks: 'keys', person: '', 'host-way': '-1,0', 'joiner-way': '1,0', 'push-way': '0,-1', 'push-seconds': '4', cache: '', shares: '', expect: '', relay: '', pushes: '', from: '', press: '', tells: '', speed: '', 'speed-gpu': 'amd', names: '', game: '' };
  for (const word of rest) {
    const [, name, value] = /^--([\w-]+)=(.*)$/.exec(word) ?? [];
    if (!(name in options)) throw new Error(word + ' is unknown. ' + USAGE);
    options[name] = value;
  }
  options.speed ||= options['host-gpu'] === 'software' ? 'off' : 'after';
  if (!SPEEDS.includes(options.speed)) throw new Error('--speed=' + options.speed + ' is not ' + SPEEDS.join(', ') + '. ' + USAGE);
  return { site, out, options };
}

const inPage7 = async (person) => {
  if (globalThis.__roomView) return true;
  const load = (file) => import(new URL(file, location.href.replace(/[?#].*$/, '')).href);
  const [world, memory, players, device, gpu] = await Promise.all(['spawn/core/world.mjs', 'spawn/core/memory.mjs', 'spawn/net/players.mjs', 'spawn/device/device.mjs', 'spawn/draw/gpu.mjs'].map(load));
  const { net } = memory.state;
  if (!net) return false;
  const spot = new Float64Array(16);
  const placeOf = (thing) => (thing && world.worldPosition(thing, spot) ? { space: spot[0], x: spot[1], y: spot[2], z: spot[3], turn: spot[4] } : null);
  const things = (name) => (memory.byName.has(name) || memory.folders.has(name) ? [...world.having(name)] : []);
  const bodies = () => things('player').filter((thing) => thing.at !== undefined);
  const persons = () => {
    const all = bodies();
    for (const mark of person ? [person] : ['motion/move', 'avatar', 'physics/body']) {
      const marked = things(mark);
      const those = all.filter((thing) => marked.includes(thing));
      if (person || those.length > 0) return those;
    }
    return all;
  };
  const bodyOf = (id) => persons().find((thing) => thing.player?.id === id) ?? null;
  const mine = () => bodyOf(players.me.id);
  const find = (named, joiner) => {
    const [property, owner] = named.split('@');
    if (owner) return things(property).find((thing) => thing.player?.id === joiner) ?? null;
    for (let row = 1; row < memory.state.high; row += 1) {
      const key = memory.keyOf(row);
      if (key !== null && (key === named || key.endsWith('/' + named)) && memory.things[row] !== 0) return memory.things[row];
    }
    return null;
  };
  const view = {
    want: null,
    seconds: 0,
    clock: () => view.seconds,
    drawn: () => device.glass.drawn && !device.glass.making,
    net: () => ({ ...net.state(), me: players.me.id, number: net.me, online: net.players.here().map((player) => player.id) }),
    invite: () => net.invite(),
    people: () => Object.fromEntries(persons().map((thing) => [thing.player?.id, placeOf(thing)])),
    camera: () => placeOf(gpu.mainCamera),
    pushed: (named, joiner) => placeOf(find(named, joiner)),
    shared: (paths) => Object.fromEntries(paths.map((said) => {
      const [property, ...fields] = said.split('.');
      return [said, things(property).map((thing) => {
        const value = fields.reduce((from, field) => from?.[field], thing[property]);
        return String(thing.player?.id ?? '') + '=' + (typeof value === 'number' ? Math.round(value * 1000) / 1000 : String(value));
      }).sort()];
    })),
  };
  world.on('tick', (tick, dt) => {
    view.seconds += dt;
    if (view.want === null) return;
    const mover = mine()?.motion?.move;
    if (!mover) throw new Error('this page has no mover of its own');
    [mover.x, mover.z] = view.want;
    if (view.want[2]) view.want = null;
  });
  globalThis.__roomView = view;
  return true;
};

const inPage6 = async () => {
  if (globalThis.__roomView) return true;
  const start = await import(new URL('spawn6/page/start.mjs', location.href.replace(/[?#].*$/, '')).href);
  const kit = start.running;
  if (!kit?.rooms?.clientId) return false;
  const { world, rooms } = kit;
  const spot = new Float64Array(7);
  const round = (value) => (typeof value === 'number' ? Math.round(value * 1000) / 1000 : typeof value === 'object' ? JSON.stringify(value) : String(value));
  const placeOf = (row) => {
    if (!row) return null;
    world.poseOf(row, spot);
    return { space: row.place, x: spot[0], y: spot[1], z: spot[2], turn: 0 };
  };
  const bodyOf = (id) => world.row('player/' + id);
  const at = (row, path) => path.split('.').reduce((from, field) => from?.[field], row?.data);
  globalThis.__roomView = {
    want: null,
    clock: () => world.timeOf(bodyOf(rooms.clientId).place),
    drawn: () => kit.drawn === true,
    net: () => ({ ...rooms.state(), me: rooms.clientId, number: rooms.clientId, online: rooms.people() }),
    invite: () => rooms.invite().url,
    people: () => Object.fromEntries(rooms.people().map((id) => [id, placeOf(bodyOf(id))]).filter(([, place]) => place !== null)),
    camera: () => {
      const { position: [x, y, z], quaternion: [qx, qy, qz, qw] } = world.view;
      return { x, y, z, turn: Math.atan2(2 * (qx * qz + qw * qy), 1 - 2 * (qx * qx + qy * qy)) };
    },
    pushed: (named, joiner) => {
      const [id, owner] = named.split('@');
      if (!owner) return placeOf(world.row(id));
      for (const row of world.rows(bodyOf(joiner).place)) if (row.data.controller === 'player/' + joiner && (id === '' || row.id.startsWith(id))) return placeOf(row);
      return null;
    },
    shared: (paths) => Object.fromEntries(paths.map((said) => {
      const [, id, path] = /^([^:]*):(.*)$/.exec(said) ?? [];
      if (id === undefined) throw new Error(said + ' is not <row id, player or @world>:<path>');
      const rows = id === 'player' ? rooms.people().map(bodyOf) : [world.row(id)];
      return [said, rows.map((row) => (row?.id ?? '') + '=' + round(at(row, path))).sort()];
    })),
  };
  return true;
};

const countFrames = () => {
  const seen = { asked: 0, presented: 0 };
  globalThis.__framesSeen = seen;
  const { requestAnimationFrame: ask } = globalThis;
  globalThis.requestAnimationFrame = (work) => ask((ms) => {
    seen.asked += 1;
    work(ms);
  });
  if (typeof GPUCanvasContext === 'undefined') return;
  const { getCurrentTexture, configure } = GPUCanvasContext.prototype;
  let device = null;
  GPUCanvasContext.prototype.configure = function (given) {
    device = given.device;
    return configure.call(this, given);
  };
  seen.behind = async (withinMs) => {
    if (!device) return null;
    const began = performance.now();
    const done = await Promise.race([device.queue.onSubmittedWorkDone().then(() => true, (error) => { console.error('the graphics device was lost: ' + error.message); return true; }), new Promise((late) => setTimeout(late, withinMs, false))]);
    return done ? performance.now() - began : withinMs;
  };
  GPUCanvasContext.prototype.getCurrentTexture = function () {
    const texture = getCurrentTexture.call(this);
    seen.presented += 1;
    return texture;
  };
};

async function freePort() {
  const server = net.createServer();
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address();
  await new Promise((done) => server.close(done));
  return port;
}

async function openRelay() {
  const port = await freePort();
  const child = spawn(process.execPath, [path.join(__dirname, 'nostr-relay.cjs'), String(port)], { stdio: ['ignore', 'pipe', 'inherit'] });
  await new Promise((done, refuse) => {
    const late = setTimeout(() => refuse(new Error('the relay did not start')), RELAY_WITHIN_MS);
    child.once('exit', (code) => refuse(new Error('the relay ended with ' + code)));
    child.stdout.on('data', (said) => {
      if (!String(said).includes('NOSTR_RELAY')) return;
      clearTimeout(late);
      done();
    });
  });
  return { url: 'ws://127.0.0.1:' + port, close: () => child.kill() };
}

class Seat {
  constructor(name, gpu, out, person, look) {
    this.look = look;
    this.name = name;
    this.gpu = gpu;
    this.viewport = gpu === 'software' ? SOFTWARE_VIEWPORT : VIEWPORT;
    this.out = out;
    this.person = person;
    this.profile = path.join(out, 'profile-' + name);
    this.problems = [];
    this.files = new Map();
    this.shots = [];
    this.paces = [];
    this.held = new Set();
  }

  async open(address, more = [], { isPlain = false, before = async () => {} } = {}) {
    fs.rmSync(this.profile, { recursive: true, force: true });
    const icd = ICDS[this.gpu], isSoftware = this.gpu === 'software';
    if (!icd && !isSoftware) throw new Error(this.gpu + ' is not nvidia, amd or software');
    this.context = await chromium.launchPersistentContext(this.profile, {
      executablePath: process.env.GPU_CHROME_BIN || '/usr/bin/chromium', headless: HEADLESS, viewport: this.viewport, args: [...(isSoftware ? SOFTWARE_CHROME_ARGS : CHROME_ARGS), ...ROOM_ARGS, ...more],
      env: isSoftware ? process.env : { ...process.env, VK_ICD_FILENAMES: icd, VK_DRIVER_FILES: icd, GPU_CHROME_ICD: icd },
    });
    if (!isPlain) await mirrorFrames(this.context, this.gpu === 'software' ? { frameMs: SOFTWARE_FRAME_MS } : {});
    await this.context.addInitScript(countFrames);
    if (!isPlain && this.isAsked) await watchAsked(this.context);
    this.page = await this.context.newPage();
    await before(this.page);
    this.page.on('console', (message) => { if (['error', 'warning'].includes(message.type())) this.problems.push(message.type() + ' ' + message.text().slice(0, 500)); });
    this.page.on('pageerror', (error) => this.problems.push('thrown ' + String(error.stack ?? error).slice(0, 700)));
    const missing = (address, why) => { if (!OPTIONAL_FILE.test(address) && !address.startsWith('blob:')) this.files.set(address.replace(/[?#].*$/, ''), why); };
    this.page.on('response', (response) => { if (response.status() >= 400) missing(response.url(), response.status()); });
    this.page.on('requestfailed', (request) => {
      const why = request.failure()?.errorText ?? 'failed';
      if (why !== 'net::ERR_ABORTED' && why !== 'net::ERR_CACHE_MISS') missing(request.url(), why);
    });
    this.page.on('crash', () => this.problems.push('the page crashed'));
    const target = new URL(address);
    if (isSoftware) target.searchParams.set('software', '1');
    await this.page.goto(target.href, { waitUntil: 'domcontentloaded', timeout: 120000 });
    await this.ready();
  }

  async ready() {
    const began = Date.now();
    while (Date.now() - began < DRAWN_WITHIN_MS) {
      const is = await this.page.evaluate(this.look, this.person).catch(() => false);
      if (is && await this.ask('drawn')) {
        this.drawnMs = Date.now() - began;
        return;
      }
      await pause(500);
    }
    await this.shot('not-drawn').catch(() => null);
    throw new Error(this.name + ' drew nothing within ' + DRAWN_WITHIN_MS / 1000 + ' s: ' + (this.problems.filter((text) => !HARMLESS.test(text)).slice(-PROBLEMS_SHOWN).join(' | ') || 'no word from the page'));
  }

  ask(what, ...given) {
    return this.page.evaluate(([name, args]) => globalThis.__roomView[name](...args), [what, given]);
  }

  async reload() {
    await this.let();
    await this.page.reload({ waitUntil: 'domcontentloaded', timeout: 120000 });
    await this.ready();
  }

  async pace(name) {
    const seen = await this.page.evaluate(async (ms) => {
      const at = () => ({ ms: performance.now(), clock: globalThis.__roomView.clock(), asked: globalThis.__framesSeen.asked, presented: globalThis.__framesSeen.presented });
      const from = at();
      await new Promise((done) => setTimeout(done, ms));
      const to = at(), seconds = (to.ms - from.ms) / 1000;
      return { pace: (to.clock - from.clock) / seconds, asked: (to.asked - from.asked) / seconds, drawn: (to.presented - from.presented) / seconds };
    }, PACE_MS);
    const lag = await this.page.evaluate((withinMs) => globalThis.__framesSeen.behind?.(withinMs), LAG_WITHIN_MS) ?? 0;
    this.paces.push({ ...seen, lag });
    console.log('PACE ' + name + '-' + this.name + ' ' + seen.pace.toFixed(2) + ' game seconds a second, ' + Math.round(seen.drawn) + ' pictures and ' + Math.round(seen.asked) + ' animation frames a second, the graphics device ' + Math.round(lag) + ' ms behind');
  }

  async shot(name) {
    await this.pace(name);
    const file = path.join(this.out, name + '-' + this.name + '.png');
    const frames = () => this.page.evaluate(() => {
      const { asked, presented } = globalThis.__framesSeen;
      return { asked, presented, ms: performance.now() };
    });
    const blind = () => this.problems.filter((text) => NO_FRAME.test(text)).length;
    let content = null, isBlind = true, counts = '';
    for (let tries = 0; tries < SHOT_TRIES && isBlind; tries += 1) {
      const behind = await this.page.evaluate((withinMs) => globalThis.__framesSeen.behind?.(withinMs), LAG_WITHIN_MS);
      const [before, blindBefore] = [await frames(), blind()];
      await this.page.screenshot({ path: file, timeout: 60000 });
      const after = await frames();
      content = contentOfFile(file);
      isBlind = blind() > blindBefore;
      counts = (after.asked - before.asked) + ' animation frames and ' + (after.presented - before.presented) + ' presents in ' + Math.round(after.ms - before.ms) + ' ms, the graphics device ' + Math.round(behind ?? -1) + ' ms behind';
      if (isBlind) console.log('BLIND ' + path.basename(file) + ' ' + counts);
      if (isBlind && after.presented === before.presented) break;
    }
    if (isBlind || content.isEmpty) this.shots.push(path.basename(file) + ' ' + sayContent(content) + ' (' + counts + ')');
    this.shotCount = (this.shotCount ?? 0) + 1;
    return file;
  }

  async hold(keys) {
    for (const key of [...this.held]) if (!keys.includes(key)) {
      this.held.delete(key);
      await this.page.keyboard.up(key);
    }
    for (const key of keys) if (!this.held.has(key)) {
      this.held.add(key);
      await this.page.keyboard.down(key);
    }
  }

  async go([x, z], walks) {
    if (walks === 'pointer') {
      await this.page.mouse.move(this.viewport.width / 2, this.viewport.height / 2);
      await this.page.mouse.down();
      return;
    }
    if (walks === 'mover') {
      const long = Math.hypot(x, z) || 1;
      await this.page.evaluate((want) => { globalThis.__roomView.want = want; }, [x / long * 4, z / long * 4]);
      return;
    }
    const { turn } = await this.ask('camera');
    const forward = -(x * Math.sin(turn) + z * Math.cos(turn)), right = x * Math.cos(turn) - z * Math.sin(turn), least = 0.38 * Math.hypot(x, z);
    await this.hold([forward > least && 'KeyW', forward < -least && 'KeyS', right > least && 'KeyD', right < -least && 'KeyA'].filter(Boolean));
  }

  async let(walks) {
    if (walks === 'pointer') return this.page.mouse.up();
    if (walks === 'mover') await this.page.evaluate(() => { globalThis.__roomView.want = [0, 0, true]; });
    else await this.hold([]);
  }

  async close() {
    await this.context?.close().catch(() => null);
    this.context = null;
    fs.rmSync(this.profile, { recursive: true, force: true });
  }
}

async function until(ask, holds, withinMs) {
  const began = Date.now();
  let last = null;
  while (Date.now() - began < withinMs) {
    last = await ask();
    if (holds(last)) return { is: true, last, ms: Date.now() - began };
    await pause(250);
  }
  return { is: false, last, ms: Date.now() - began };
}

async function generationOf(site, isLive) {
  if (isLive) return process.env.SPAWN_GENERATION || '7';
  return fs.existsSync(path.join(site, 'spawn6')) ? '6' : '7';
}

async function witness({ site, out, options }) {
  fs.mkdirSync(out, { recursive: true });
  const isLive = /^https:/.test(site);
  const served = isLive ? new SiteMirror(site, options.cache || path.join(out, 'site-cache')) : await serve(path.resolve(site));
  const relay = options.relay || isLive ? null : await openRelay();
  const relayUrl = relay?.url ?? (options.relay === 'own' ? '' : options.relay);
  const onRelay = (given) => {
    const to = new URL(given);
    if (relayUrl) to.searchParams.set('relay', relayUrl);
    if (!to.searchParams.has('room')) to.searchParams.set('room', 'check-' + crypto.randomUUID().slice(0, 13));
    return to.href;
  };
  const address = onRelay(isLive ? served.site.href : served.url + '/index.html');
  const more = isLive ? await served.open() : [];
  const generation = await generationOf(isLive ? new URL('spawn-files.json', served.site.href).href : path.resolve(site), isLive);
  const look = generation === '6' ? inPage6 : inPage7;
  const host = new Seat('host', options['host-gpu'], out, options.person, look), joiner = new Seat('joiner', options['joiner-gpu'], out, options.person, look);
  host.isAsked = true;
  const results = [], pictures = [];
  const check = (name, is, said) => {
    results.push(is);
    console.log((is ? 'PASS ' : 'FAIL ') + name + ': ' + said);
  };
  const shoot = async (name, ...seats) => { for (const seat of seats) pictures.push(await seat.shot(name)); };
  let { walks } = options;
  const expected = options.expect.split(',').filter(Boolean);
  const paths = options.shares.split(',').filter(Boolean);
  const both = async (what, ...given) => Promise.all([host.ask(what, ...given), joiner.ask(what, ...given)]);

  const seesMove = async (walker, watcher, way, what) => {
    if (walks === 'none') {
      console.log('SKIP ' + what + ': no body to move');
      return;
    }
    const { me } = await walker.ask('net');
    const { me: other } = await watcher.ask('net');
    const before = await watcher.ask('people');
    await walker.go(way, walks);
    await pause(WALK_MS);
    await walker.let(walks);
    await pause(1000);
    const at = await until(async () => ({ here: await walker.ask('people'), there: await watcher.ask('people') }), ({ here, there }) => apart(here[me], there[me]) < SAME_PLACE_M, AGREES_WITHIN_MS);
    const { here, there } = at.last;
    check(what, at.is && along(before[me], there[me]) > MOVED_M && fell(before[me], there[me]) < FALLS_M && apart(before[other], there[other]) < STOOD_M + (walks === 'mover' ? 0 : SAME_PLACE_M), walker.name + ' went from ' + place(before[me]) + ' to ' + place(here[me]) + ' at home and ' + place(there[me]) + ' on the page of the ' + watcher.name + ', who stood at ' + place(before[other]) + ' and stands at ' + place(there[other]));
  };

  const judge = (seat, isMeasured = false) => {
    const refused = isLive ? [...served.refused] : [];
    const isExpected = (text) => expected.some((part) => text.includes(part)) || refused.some((rel) => text.includes(rel)) || (refused.length > 0 && text.includes(REFUSED_SAID));
    const files = [...seat.files].map(([address, why]) => why + ' ' + address);
    const said = [...new Set(seat.problems.map((text) => text.replace(/\s+/g, ' ')))].filter((text) => !HARMLESS.test(text) && !NO_FRAME.test(text));
    const gpu = said.filter((text) => GPU_FAULT.test(text) && !isExpected(text));
    const faults = said.filter((text) => FAULT.test(text) && !GPU_FAULT.test(text) && !LISTED_AS_FILE.test(text) && !isExpected(text));
    const lacking = files.filter((text) => !isExpected(text));
    const some = (list) => list.length + (list.length ? ': ' + list.slice(0, PROBLEMS_SHOWN).map((text) => text.slice(0, SAID_CHARS)).join(' | ') : '');
    if (!isMeasured) check('every picture of the ' + seat.name + ' has content', seat.shotCount > 0 && seat.shots.length === 0, seat.shots.length + ' of ' + (seat.shotCount ?? 0) + ' are empty' + (seat.shots.length ? ': ' + seat.shots.join(' | ') : ''));
    const middle = (what) => seat.paces.map((one) => one[what]).sort((a, b) => a - b)[seat.paces.length >> 1] ?? 0;
    const pace = middle('pace'), lag = middle('lag'), kept = pace.toFixed(2) + ' game seconds a second and ' + Math.round(lag) + ' ms behind in the middle of ' + seat.paces.length + ' looks';
    if (isMeasured) console.log('SEEN ' + seat.name);
    else if (seat.gpu === 'software') console.log('SKIP the ' + seat.name + ' keeps its ticks and its graphics device keeps up: drawn in software, ' + kept);
    else check('the ' + seat.name + ' keeps its ticks and its graphics device keeps up', pace >= SLOWEST_PACE && lag <= MOST_LAG_MS, kept);
    check('every file the ' + seat.name + ' asked for came', lacking.length === 0, some(lacking) + (files.length > lacking.length ? '; expected: ' + some(files.filter(isExpected)) : ''));
    check('the graphics device of the ' + seat.name + ' had no fault', gpu.length === 0, some(gpu));
    check('the page of the ' + seat.name + ' reported no error', faults.length === 0, some(faults));
    const kinds = new Map();
    for (const said of seat.problems.filter((text) => !HARMLESS.test(text)).sort()) kinds.set(said, (kinds.get(said) ?? 0) + 1);
    for (const [said, count] of [...kinds].slice(0, PROBLEMS_SHOWN)) console.log('SAID ' + seat.name + ' x' + count + ' ' + said.replace(/\s+/g, ' '));
  };

  const builds = async (seat) => {
    const drawing = await seat.page?.evaluate(() => globalThis.__spawnDrawing?.() ?? null).catch(() => null);
    if (drawing) check('the graphics device of the ' + seat.name + ' built every part it was asked to draw', drawing.lost.length === 0, drawing.lost.length + ' could not be built' + (drawing.lost.length ? ': ' + drawing.lost.slice(0, PROBLEMS_SHOWN).join(' | ') : ''));
  };

  const playRoom = async () => {
    try {
      await host.open(address, more);
      const alone = await until(() => host.ask('net'), (net) => net.wire !== 'opening', MEETS_WITHIN_MS);
      check('the host page opens a room over the relay', alone.is && alone.last.wire === 'open' && alone.last.role === 'host', JSON.stringify(alone.last) + ' drawn after ' + host.drawnMs + ' ms');
      const invite = onRelay(await host.ask('invite'));
      await joiner.open(invite, more);
      const met = await until(() => both('net'), ([a, b]) => a.players === 2 && b.players === 2 && b.role === 'guest', MEETS_WITHIN_MS);
      const [hostNet, joinerNet] = met.last;
      check('the joiner comes in by the invite link', met.is && hostNet.room === joinerNet.room && hostNet.me !== joinerNet.me, met.ms + ' ms after its page drew: ' + JSON.stringify(hostNet) + ' ' + JSON.stringify(joinerNet));
      if (!met.is) throw new Error('the two pages never met');
      const seen = await until(() => both('people'), ([a, b]) => [hostNet.me, joinerNet.me].every((id) => apart(a[id], b[id]) < SAME_PLACE_M), walks === 'none' ? 0 : AGREES_WITHIN_MS);
      const bodiless = Object.keys(seen.last[0]).length + Object.keys(seen.last[1]).length === 0;
      if (bodiless) {
        walks = 'none';
        console.log('SKIP each page has both players at the same places: this game gives its players no body; what they share is judged by --shares');
      } else check('each page has both players at the same places', seen.is, seen.last.map((people) => Object.entries(people).map(([id, at]) => id.slice(0, 6) + ' ' + place(at)).join(', ')).join(' | '));
      await shoot('1-met', host, joiner);

      await seesMove(host, joiner, pair(options['host-way']), 'the host moves by its own input on both pages');
      await seesMove(joiner, host, pair(options['joiner-way']), 'the joiner moves by its own input on both pages');
      await shoot('2-moved', host, joiner);
      await checkAsked({ page: host.page, root: isLive ? null : path.resolve(site), generation, check, name: host.name });

      const pushedOn = (seat) => seat.ask('pushed', options.pushes, joinerNet.me);
      const drives = async (from) => {
        const own = (await joiner.ask('people'))[joinerNet.me];
        for (const key of DRIVE_KEYS) {
          await joiner.hold([key]);
          const gone = await until(async () => [await pushedOn(joiner), (await joiner.ask('people'))[joinerNet.me]], ([thing, me]) => apart(from, thing) > DRIVEN_M || (apart(own, me) > DRIVEN_M && Math.hypot(thing.x - me.x, thing.z - me.z) > LEFT_BEHIND_M), DRIVES_WITHIN_MS);
          await joiner.let(walks);
          if (gone.is) break;
        }
        await pause(STANDS_MS);
      };
      if (options.pushes) {
        const began = await pushedOn(host);
        const start = options.from ? pair(options.from) : [0, 0];
        const sharesBefore = await host.ask('shared', paths);
        const goal = async () => {
          const thing = await pushedOn(joiner), me = (await joiner.ask('people'))[joinerNet.me];
          return [thing.x + start[0] - me.x, thing.z + start[1] - me.z];
        };
        let left = await goal();
        const steer = async () => {
          const steering = Date.now();
          while (Date.now() - steering < STEER_WITHIN_MS) {
            left = await goal();
            while (Math.hypot(...left) > ARRIVED_M && Date.now() - steering < STEER_WITHIN_MS) {
              await joiner.go(left, walks);
              await pause(STEER_MS);
              left = await goal();
              if (!options.press && apart(began, await pushedOn(host)) > MOVED_M) return;
            }
            await joiner.let(walks);
            if (!options.press) return;
            await pause(STANDS_MS);
            left = await goal();
            if (Math.hypot(...left) <= REACHES_M) return;
          }
        };
        for (let press = 0; press < (options.press ? PRESSES : 1); press += 1) {
          await steer();
          if (options.press) {
            await joiner.page.keyboard.press(options.press, { delay: 120 });
            await pause(PRESS_EVERY_MS);
            await drives(began);
          } else {
            await joiner.go(pair(options['push-way']), walks);
            await pause(Number(options['push-seconds']) * 1000);
            await joiner.let(walks);
          }
          if (apart(began, await pushedOn(host)) > MOVED_M) break;
        }
        await shoot('3-pushed', host, joiner);
        const at = await until(() => Promise.all([pushedOn(host), pushedOn(joiner)]), ([a, b]) => apart(a, b) < SAME_PLACE_M, AGREES_WITHIN_MS);
        check('what the joiner pushes moves on the host', at.is && apart(began, at.last[0]) > MOVED_M, options.pushes + ' went from ' + place(began) + ' to ' + place(at.last[0]) + ' on the host and ' + place(at.last[1]) + ' on the joiner; the joiner stopped ' + round(Math.hypot(...left)) + ' m from its mark');
        if (paths.length) {
          const same = await until(() => both('shared', paths), ([a, b]) => JSON.stringify(a) === JSON.stringify(b), AGREES_WITHIN_MS);
          check('the values the game shares agree and have changed', same.is && JSON.stringify(sharesBefore) !== JSON.stringify(same.last[0]), JSON.stringify(sharesBefore) + ' became ' + JSON.stringify(same.last[0]) + ' and ' + JSON.stringify(same.last[1]));
        }
      }

      if (options.tells) {
        const [said, key] = options.tells.split('@');
        const ofJoiner = (all) => all[said].find((entry) => entry.startsWith(joinerNet.me + '='));
        const rested = ofJoiner(await host.ask('shared', [said]));
        await joiner.page.mouse.move(joiner.viewport.width / 2, joiner.viewport.height / 2);
        await joiner.hold([key]);
        const held = await until(() => host.ask('shared', [said]), (all) => ofJoiner(all) !== undefined && ofJoiner(all) !== rested, AGREES_WITHIN_MS);
        await joiner.hold([]);
        const back = await until(() => host.ask('shared', [said]), (all) => ofJoiner(all) === rested, AGREES_WITHIN_MS);
        check('a key the joiner holds is seen on the page of the host', held.is && back.is && rested !== undefined, rested + ' became ' + ofJoiner(held.last) + ' while ' + key + ' was held, then ' + ofJoiner(back.last));
      }

      const beforeReload = (await host.ask('people'))[joinerNet.me];
      await joiner.reload();
      const back = await until(() => both('net'), ([a, b]) => a.players === 2 && b.players === 2 && b.role === 'guest', RETURNS_WITHIN_MS);
      const placed = await until(() => both('people'), ([a, b]) => walks === 'none' || apart(a[joinerNet.me], b[joinerNet.me]) < SAME_PLACE_M, AGREES_WITHIN_MS);
      check('the joiner reloads and is the same player', back.is && (walks === 'none' || (placed.is && apart(beforeReload, placed.last[0][joinerNet.me]) < RETURNS_NEAR_M)) && back.last[1].me === joinerNet.me && back.last[1].number === joinerNet.number, back.ms + ' ms; ' + JSON.stringify(back.last[1]) + '; it was at ' + place(beforeReload) + ' and is at ' + place(placed.last[0][joinerNet.me]) + ' on the host, ' + place(placed.last[1][joinerNet.me]) + ' at home');
      if (options.press) {
        const stood = await pushedOn(host);
        await drives(stood);
        const on = await until(() => Promise.all([pushedOn(host), pushedOn(joiner)]), ([a, b]) => apart(a, b) < SAME_PLACE_M, AGREES_WITHIN_MS);
        check('the joiner still has what it took and moves it after its reload', on.is && apart(stood, on.last[0]) > MOVED_M, options.pushes + ' went from ' + place(stood) + ' to ' + place(on.last[0]) + ' on the host and ' + place(on.last[1]) + ' on the joiner');
      } else await seesMove(joiner, host, pair(options['host-way']), 'the joiner still moves after its reload');
      await shoot('4-joiner-back', host, joiner);

      const kept = options.pushes ? await pushedOn(joiner) : null;
      const sharedKept = await joiner.ask('shared', paths);
      const reloading = host.reload();
      const over = await until(() => joiner.ask('net'), (net) => net.role === 'host', RETURNS_WITHIN_MS);
      check('the room goes on with the joiner as its host while the host reloads', over.is, over.ms + ' ms; ' + JSON.stringify(over.last));
      await reloading;
      const again = await until(() => both('net'), ([a, b]) => a.players === 2 && b.players === 2 && a.role !== 'seeking' && b.role !== 'seeking' && a.role !== b.role, RETURNS_WITHIN_MS);
      check('the host comes back into that room as the same player', again.is && again.last[0].me === hostNet.me && again.last[0].room === hostNet.room, again.ms + ' ms; ' + JSON.stringify(again.last[0]) + ' ' + JSON.stringify(again.last[1]));
      if (options.pushes) {
        const stays = await until(() => Promise.all([pushedOn(host), pushedOn(joiner)]), ([a, b]) => apart(a, b) < SAME_PLACE_M, AGREES_WITHIN_MS);
        check('what was pushed is where it was left', stays.is && apart(kept, stays.last[0]) < MOVED_M, place(kept) + ' then ' + place(stays.last[0]) + ' on the host, ' + place(stays.last[1]) + ' on the joiner');
      }
      if (paths.length) {
        const same = await until(() => both('shared', paths), ([a, b]) => JSON.stringify(a) === JSON.stringify(b), AGREES_WITHIN_MS);
        check('the shared values agree after the host came back', same.is, JSON.stringify(sharedKept) + ' then ' + JSON.stringify(same.last[0]) + ' and ' + JSON.stringify(same.last[1]));
      }
      await seesMove(host, joiner, pair(options['joiner-way']), 'the host still moves after its reload');
      await shoot('5-host-back', host, joiner);

      await host.page.close({ runBeforeUnload: false });
      const left = await until(async () => ({ net: await joiner.ask('net'), people: await joiner.ask('people') }), ({ net, people }) => net.role === 'host' && net.players === 1 && !(hostNet.me in people), RETURNS_WITHIN_MS);
      check('the host leaves for good and the joiner plays on', left.is, left.ms + ' ms; ' + JSON.stringify(left.last.net) + '; players on its page: ' + Object.keys(left.last.people).map((id) => id.slice(0, 6)).join(' '));
      await shoot('6-alone', joiner);
    } catch (error) {
      check('the witness ran to its end', false, String(error.stack ?? error));
      for (const seat of [host, joiner]) if (seat.context) pictures.push(await seat.shot('stopped').catch(() => seat.name + ' gave no picture'));
    } finally {
      for (const seat of [host, joiner]) {
        await builds(seat);
        judge(seat);
        await seat.close();
      }
    }
  };

  const measure = async () => {
    const seat = new Seat('measured', options['speed-gpu'], out, options.person, look), files = isLive ? null : await serve(path.resolve(site), { keepsSeconds: KEEPS_SECONDS });
    try {
      const speed = await measureSpeed({ seat, address: isLive ? address : onRelay(files.url + '/index.html'), more, look, root: isLive ? null : path.resolve(site), gpu: options['speed-gpu'], game: options.game || path.basename(path.resolve(site)), generation, walks, ways: [pair(options['host-way']), pair(options['joiner-way'])], names: options.names, out, withinMs: DRAWN_WITHIN_MS });
      check('the measured page draws a picture with content', speed.picture.isFull, speed.picture.colours + ' colours');
      check('the measured player still stands where it can walk', !speed.stood || fell(speed.stood, speed.stands) < FALLS_M, 'it went from ' + place(speed.stood) + ' to ' + place(speed.stands));
      console.log(speedLine(speed));
    } catch (error) {
      check('the speed of the page was measured', false, String(error.stack ?? error));
    } finally {
      await builds(seat);
      judge(seat, true);
      await seat.close();
      await files?.close();
    }
  };

  try {
    if (isLive) await served.warm();
    const listed = isLive ? '' : path.join(path.resolve(site), 'media.json');
    const list = isLive ? await served.text('media.json') : fs.existsSync(listed) ? fs.readFileSync(listed, 'utf8') : '{}';
    const standIns = JSON.parse(list).standIns?.length ?? 0;
    check('the site holds its real pictures, models and sounds', standIns === 0, standIns ? standIns + ' files are stand-ins, which draw as flat shapes, so no picture of this run shows the game' : 'no stand-in');
    if (options.speed !== 'only') await playRoom();
    if (options.speed !== 'off') await measure();
  } finally {
    await served?.close();
    relay?.close();
  }
  if (isLive) console.log('MIRROR ' + served.report());
  console.log('PICTURES ' + pictures.join(' '));
  const failed = results.filter((is) => !is).length;
  console.log('RESULT ' + (failed === 0 ? 'PASS ' : 'FAIL ') + (results.length - failed) + ' of ' + results.length);
  return failed === 0 ? 0 : 1;
}

if (require.main === module) {
  let given;
  try {
    given = readArguments(process.argv.slice(2));
  } catch (error) {
    console.error(error.message);
    process.exit(2);
  }
  witness(given).then((code) => process.exit(code));
}

module.exports = { readArguments, witness };
