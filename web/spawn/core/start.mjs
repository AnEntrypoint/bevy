import * as jobs from './jobs.mjs';
import * as memory from './memory.mjs';
import { raw } from './raw.mjs';
import { run } from './run.mjs';
import * as world from './world.mjs';

const { state } = memory;
const TICK = 1 / 60;
const MOST_TICKS = 5;
export const WARM_TICKS = 120;
const FIRST = new Set(['input/input.js', 'frame/frame.js']);
const LAST = 'physics/physics.js';

const told = new Set();
let game = null;
let device = null;
let net = null;
let draw = null;
let steps = [];
let stepsAt = -1;
let warmed = 0;
let debt = 0;
let lastMs = 0;
let begun = false;
let isHeld = false;

const say = (error, where) => {
  const key = `${where}\n${error?.message ?? error}`;
  if (told.has(key)) return;
  told.add(key);
  if (device === null) console.error(where, error);
  else device.fault(error, where);
};

const isMain = (path) => /^([^/]+)\/\1\.m?js$/.test(path);

function plan() {
  stepsAt = world.world.news;
  const { modules } = world.world;
  const paths = new Map(Object.entries(game.properties).map(([name, facts]) => [facts.path, name]));
  const listed = new Map();
  for (const { path } of game.tools) listed.set(path, '');
  for (const [folder, tools] of Object.entries(game.parts ?? {})) for (const tool of tools) listed.set(tool.path ?? tool, folder);
  const next = [];
  for (const [path, { exports, facts }] of modules) {
    if (typeof exports.step !== 'function') continue;
    const library = facts.game !== true;
    const name = paths.get(path);
    const isListed = listed.has(path);
    if (!isListed && name === undefined && !(library && isMain(path))) continue;
    const each = name !== undefined && (facts.step ?? (exports.step.length >= 2 ? 'each' : 'tool')) === 'each';
    const order = library && FIRST.has(path) ? 0 : isListed ? 1 : each ? 0.5 : library && path === LAST ? 3 : 2;
    next.push({ path, step: exports.step, each: each ? memory.byName.get(name) : null, order, at: isListed ? [...listed.keys()].indexOf(path) : 0 });
  }
  steps = next.sort((a, b) => a.order - b.order || a.at - b.at || (a.path < b.path ? -1 : 1));
}

const waiting = new WeakMap();

function holds(step, thing) {
  return waiting.get(step)?.has(thing) === true;
}

function waitsOn(its, thing, said) {
  if (typeof said?.then !== 'function') return;
  let held = waiting.get(its.step);
  if (held === undefined) waiting.set(its.step, (held = new Set()));
  held.add(thing);
  const ends = () => held.delete(thing);
  said.then(ends, (error) => {
    ends();
    say(error, its.path);
  });
}

function stepOne(its, dt) {
  try {
    run.add = 0;
    if (its.each === null) {
      if (holds(its.step, null)) return;
      run.thing = null;
      run.rule = net.runs(null);
      waitsOn(its, null, its.step(dt));
      return;
    }
    for (const thing of world.havingAt(its.site ??= eachSite(its.path), its.each.name)) {
      if (holds(its.step, thing)) continue;
      run.thing = thing;
      run.rule = net.runs(thing);
      waitsOn(its, thing, its.step(thing, dt));
    }
  } catch (error) {
    state.hand = null;
    say(error, its.path);
  }
}

const eachSite = (path) => ({ path, line: 0, n: -1, asked: null, others: null, listed: false, toString: () => path });

function rest() {
  run.rule = 2;
  run.add = 0;
  run.thing = null;
}

export function tick() {
  if (stepsAt !== world.world.news) plan();
  const dt = TICK * state.scale;
  const isStill = warmed >= WARM_TICKS && device?.revealed?.() === false && !(net.players?.here?.().length > 1);
  if (!isStill) {
    warmed += 1;
    state.tick += 1;
    state.now += dt;
  }
  world.world.ticking = true;
  run.dt = dt;
  const wasHeld = isHeld || net.waits?.() === true;
  net.before();
  memory.look();
  isHeld = net.waits?.() === true;
  if (!isStill && !wasHeld && !isHeld) {
    for (const its of steps) stepOne(its, dt);
    rest();
    world.emit('tick', state.tick, dt);
    world.emit('flush', state.tick, dt);
    world.tellWatchers();
    rest();
    jobs.tick();
  }
  world.world.ticking = false;
  memory.hearEngine();
  if (isHeld || !wasHeld) net.after();
  memory.rest();
}

export function frame(ms) {
  const seconds = ms / 1000;
  const since = Math.min(0.25, Math.max(0, (ms - lastMs) / 1000));
  lastMs = ms;
  memory.look();
  debt = Math.min(debt + since, MOST_TICKS * TICK);
  const isBetween = debt < TICK - 1e-6;
  if (isBetween || debt >= 2 * TICK - 1e-6) device?.still(seconds);
  let isFirst = false;
  while (debt >= TICK - 1e-6) {
    debt -= TICK;
    if (debt < TICK - 1e-6) device?.beat(seconds);
    const wasHeld = isHeld || net.waits?.() === true;
    tick();
    if (wasHeld && !isHeld) {
      isFirst = true;
      debt = 0;
    }
  }
  if (isHeld || net.waits?.()) return device?.settle() !== false;
  const dt = since * state.scale;
  if (!isFirst) {
    if (isBetween) memory.coverEdges();
    world.zone.ours = true;
    world.emit('frame', seconds, dt);
    world.zone.ours = false;
    world.emit('draw', seconds, dt);
    world.tellWatchers();
    if (isBetween) memory.uncoverEdges();
  }
  rest();
  memory.settleLists();
  let isWhole = true;
  let why = null;
  try {
    draw?.frame(seconds, dt);
  } catch (error) {
    isWhole = false;
    why = error;
    say(error, 'the picture');
  }
  memory.hearEngine();
  return device?.settle(isWhole, why) !== false;
}

function playerChanged(number) {
  const prop = memory.byName.get('player');
  if (prop === undefined || !begun) return;
  memory.eachRow(prop, (row) => {
    if (memory.views.u[memory.address(prop.id, row)] === number) memory.told(prop, row);
  });
}

export async function lay(given, parts) {
  ({ device = null, net, draw = null } = parts);
  told.clear();
  isHeld = false;
  world.forget();
  jobs.begin({ id: given.id, database: given.database ?? null, config: { name: given.name, ...given.config }, fault: say, ...parts.jobs });
  world.world.fault = say;
  world.world.given = given;
  stepsAt = -1;
  warmed = 0;
  for (const { path, schema, dynamic = [] } of Object.values(given.properties)) {
    const unread = dynamic.filter((name) => name !== 'moment' && (schema !== undefined || dynamic.includes('schema')));
    if (unread.length > 0) throw new Error(`${path}: its ${unread.join(' and ')} cannot be read before the game runs. Write it out, so that the memory can be laid ahead of the first step`);
  }
  given = { ...given, properties: Object.fromEntries(Object.entries({ player: { path: 'lib/player.js', schema: 'player' }, ...given.properties }).filter(([, { schema }]) => schema !== undefined)) };
  game = given;
  const named = new Map(Object.entries(given.properties).map(([name, { path }]) => [path, name]));
  memory.begin(given.properties, given.types ?? {}, parts.engine);
  given.order.forEach((path, at) => world.world.files.set(path, at + 1));
  if (given.order.length > 2046) throw new Error(`the game has ${given.order.length} files: 2046 is the most`);
  world.world.onModule = (path, exports, facts) => {
    if (typeof exports.parse === 'function' && named.has(path)) device?.parses?.(named.get(path), exports.parse);
    if (exports.job !== undefined && named.has(path)) jobs.take(named.get(path), exports.job, path);
    draw?.part?.(path, exports, facts);
  };
  if (net?.create) net = await net.create(raw, { playerChanged });
  if (net === null || net === undefined) throw new Error('the page has no part that says who runs a line');
  state.net = net.replica ? net : null;
  state.players = net.players ?? null;
  net.grow?.(state.high);
}

export async function fill() {
  rest();
  const names = world.layBlocks(game.blocks ?? []);
  if (game.all) await game.all();
  else for (const path of game.order) await game.load[path]();
  rest();
  begun = true;
  if (net.me && net.self) world.layMine(game.blocks ?? [], names, net.self);
  await net.restore?.();
  rest();
}

export async function start(given, { device: page, site }) {
  const eye = new Float64Array(4);
  const [index, players, authority, drawing, gpu, looks, desk] = await Promise.all([
    import('../net/index.mjs'), import('../net/players.mjs'), import('../net/authority.mjs'), import('../draw/index.mjs'), import('../draw/gpu.mjs'), import('../device/me.mjs'), import('../net/desk.mjs'),
  ]);
  const engine = await drawing.boot(page.glass.element);
  const create = async (its, more) => {
    await looks.arrived();
    const made = await index.createNet(its, {
      game: site.id, build: site.build ?? '', isBuild: site.isBuild === true, relay: site.relay, own: looks.own, looks: { pictureOf: looks.pictureOf, figureOf: looks.figureOf },
      viewer: () => (gpu.mainCamera && world.worldPosition(gpu.mainCamera, eye) ? eye : null), emit: world.emit, ...more,
    });
    return Object.assign(Object.create(made), { runs: authority.runs, withAuthority: authority.withAuthority, get self() { return players.me; } });
  };
  await lay(given, { device: page, engine, draw: drawing, net: { create }, jobs: { id: site.id, toast: page.toast } });
  page.wire({
    having: world.having, worldPosition: world.worldPosition, filed: (thing) => memory.keyOf(world.rowOf(thing)) !== null, camera: () => gpu.mainCamera, now: () => state.now,
    changed: (name) => world.changedAt(eachSite('lib/device'), name),
  });
  await fill();
  desk.offer(net, { own: looks.own, heard: looks.heard, menu: page.menu, opens: page.opens, toast: page.toast, page: page.page, title: site.name, on: world.on });
  lastMs = performance.now();
  let isStopped = false;
  page.hidden(() => {
    if (!isStopped) isStopped = !frame(performance.now());
  });
  document.addEventListener('visibilitychange', () => net.hidden(document.visibilityState === 'hidden'));
  addEventListener('pagehide', () => {
    jobs.leave();
    net.leave();
  });
  const beat = (ms) => {
    if (isStopped) return;
    const asked = requestAnimationFrame(beat);
    if (frame(ms)) return;
    isStopped = true;
    cancelAnimationFrame(asked);
  };
  requestAnimationFrame(beat);
}
