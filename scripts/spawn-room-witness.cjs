'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require(process.env.PLAYWRIGHT || 'playwright-core');
const { serve } = require('./static-serve.cjs');
const { SiteMirror } = require('./lib/site-mirror.cjs');
const { CHROME_ARGS, mirrorFrames } = require('./kaggle/browser.cjs');

const USAGE = 'usage: spawn-room-witness.cjs <site folder or https address> <out folder> [--host-gpu=nvidia|amd] [--joiner-gpu=nvidia|amd] [--walks=keys|mover|none] [--person=<property that only the bodies of players have, else found>] [--host-way=x,z] [--joiner-way=x,z] [--pushes=<block name or property@joiner>] [--from=x,z] [--press=KeyE] [--push-way=x,z] [--push-seconds=n] [--shares=property.field,... or, of a Spawn 6 game, <row id, player or @world>:<path>,...] [--cache=<folder that keeps the files of an https address>]';
const ICDS = { nvidia: '/usr/share/vulkan/icd.d/nvidia_icd.json', amd: '/usr/share/vulkan/icd.d/radeon_icd.json' };
const ROOM_ARGS = ['--no-proxy-server', '--force-webrtc-ip-handling-policy=default_public_and_private_interfaces', '--allow-loopback-in-peer-connection', '--disable-features=WebRtcHideLocalIpsWithMdns', '--autoplay-policy=no-user-gesture-required', '--mute-audio'];
const VIEWPORT = { width: 960, height: 540 };
const DRAWN_WITHIN_MS = Number(process.env.DRAWN_WITHIN_MS || 240000);
const MEETS_WITHIN_MS = 60000;
const AGREES_WITHIN_MS = 15000;
const RETURNS_WITHIN_MS = 90000;
const WALK_MS = 1500;
const STEER_MS = 100;
const STEER_WITHIN_MS = 25000;
const MOVED_M = 0.5;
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
const DRIVES_WITHIN_MS = 15000;
const DRIVE_KEYS = ['KeyW', 'KeyS'];
const PROBLEMS_SHOWN = 12;
const REFUSED_BY_MIRROR = /status of 403|the site answered 403/;
const HARMLESS = /^warning (Compilation log for .*warning\(s\) generated|A valid external Instance reference no longer exists)/s;

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const pair = (text) => {
  const numbers = text.split(',').map(Number);
  if (numbers.length !== 2 || numbers.some(Number.isNaN)) throw new Error(text + ' is not x,z. ' + USAGE);
  return numbers;
};
const apart = (a, b) => (a && b ? Math.hypot(a.x - b.x, a.y - b.y, a.z - b.z) : Infinity);
const round = (value) => (typeof value === 'number' ? Math.round(value * 100) / 100 : value);
const place = (at) => (at ? [at.x, at.y, at.z].map(round).join(' ') : 'nowhere');

function readArguments(args) {
  const [site, out, ...rest] = args;
  if (!site || !out) throw new Error(USAGE);
  const options = { 'host-gpu': 'nvidia', 'joiner-gpu': 'nvidia', walks: 'keys', person: '', 'host-way': '-1,0', 'joiner-way': '1,0', 'push-way': '0,-1', 'push-seconds': '4', cache: '', shares: '', pushes: '', from: '', press: '' };
  for (const word of rest) {
    const [, name, value] = /^--([\w-]+)=(.*)$/.exec(word) ?? [];
    if (!(name in options)) throw new Error(word + ' is unknown. ' + USAGE);
    options[name] = value;
  }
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
  world.on('tick', () => {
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

class Seat {
  constructor(name, gpu, out, person, look) {
    this.look = look;
    this.name = name;
    this.gpu = gpu;
    this.out = out;
    this.person = person;
    this.profile = path.join(out, 'profile-' + name);
    this.problems = [];
    this.held = new Set();
  }

  async open(address, more = []) {
    fs.rmSync(this.profile, { recursive: true, force: true });
    const icd = ICDS[this.gpu];
    if (!icd) throw new Error(this.gpu + ' is not nvidia or amd');
    this.context = await chromium.launchPersistentContext(this.profile, {
      executablePath: process.env.GPU_CHROME_BIN || '/usr/bin/chromium', headless: true, viewport: VIEWPORT, args: [...CHROME_ARGS, ...ROOM_ARGS, ...more],
      env: { ...process.env, VK_ICD_FILENAMES: icd, VK_DRIVER_FILES: icd, GPU_CHROME_ICD: icd },
    });
    await mirrorFrames(this.context);
    this.page = await this.context.newPage();
    this.page.on('console', (message) => { if (['error', 'warning'].includes(message.type())) this.problems.push(message.type() + ' ' + message.text().slice(0, 500)); });
    this.page.on('pageerror', (error) => this.problems.push('thrown ' + String(error.stack ?? error).slice(0, 700)));
    this.page.on('crash', () => this.problems.push('the page crashed'));
    await this.page.goto(address, { waitUntil: 'domcontentloaded', timeout: 120000 });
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
    throw new Error(this.name + ' drew nothing within ' + DRAWN_WITHIN_MS / 1000 + ' s: ' + (this.problems.slice(-PROBLEMS_SHOWN).join(' | ') || 'no word from the page'));
  }

  ask(what, ...given) {
    return this.page.evaluate(([name, args]) => globalThis.__roomView[name](...args), [what, given]);
  }

  async reload() {
    await this.let();
    await this.page.reload({ waitUntil: 'domcontentloaded', timeout: 120000 });
    await this.ready();
  }

  async shot(name) {
    const file = path.join(this.out, name + '-' + this.name + '.png');
    await this.page.screenshot({ path: file, timeout: 60000 });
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
  const address = isLive ? served.site.href : served.url + '/index.html';
  const more = isLive ? await served.open() : [];
  const generation = await generationOf(isLive ? new URL('spawn-files.json', served.site.href).href : path.resolve(site), isLive);
  const look = generation === '6' ? inPage6 : inPage7;
  const host = new Seat('host', options['host-gpu'], out, options.person, look), joiner = new Seat('joiner', options['joiner-gpu'], out, options.person, look);
  const results = [], pictures = [];
  const check = (name, is, said) => {
    results.push(is);
    console.log((is ? 'PASS ' : 'FAIL ') + name + ': ' + said);
  };
  const shoot = async (name, ...seats) => { for (const seat of seats) pictures.push(await seat.shot(name)); };
  let { walks } = options;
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
    check(what, at.is && apart(before[me], there[me]) > MOVED_M && apart(before[other], there[other]) < STOOD_M + (walks === 'mover' ? 0 : SAME_PLACE_M), walker.name + ' went from ' + place(before[me]) + ' to ' + place(here[me]) + ' at home and ' + place(there[me]) + ' on the page of the ' + watcher.name + ', who stood at ' + place(before[other]) + ' and stands at ' + place(there[other]));
  };

  try {
    if (isLive) await served.plan();
    await host.open(address, more);
    const alone = await until(() => host.ask('net'), (net) => net.wire !== 'opening', MEETS_WITHIN_MS);
    check('the host page opens a room over the relay', alone.is && alone.last.wire === 'open' && alone.last.role === 'host', JSON.stringify(alone.last) + ' drawn after ' + host.drawnMs + ' ms');
    const invite = await host.ask('invite');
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
      const kinds = new Map();
      for (const said of seat.problems.filter((text) => !HARMLESS.test(text) && !(isLive && REFUSED_BY_MIRROR.test(text))).sort()) kinds.set(said, (kinds.get(said) ?? 0) + 1);
      for (const [said, count] of [...kinds].slice(0, PROBLEMS_SHOWN)) console.log('SAID ' + seat.name + ' x' + count + ' ' + said.replace(/\s+/g, ' '));
      await seat.close();
    }
    await served?.close();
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
