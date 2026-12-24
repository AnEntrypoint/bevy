import { createPage } from './page/index.mjs';
import { createWorld } from './world/world.mjs';
import { createDraw } from './draw/index.mjs';
import { createPhysics } from './physics/index.mjs';
import { createRooms } from './net/index.mjs';

export const PARTS = { createPage, createWorld, createDraw, createPhysics, createRooms };
export const MOST_TICKS = 5, LONGEST_WAIT = 75000, MOST_FAILS = 90, SLOW_PICTURE = 1000;

export function makeClock(tick, most = MOST_TICKS) {
  let owed = 0, last = null;
  return {
    due(ms) {
      if (last !== null) owed += Math.max(0, ms - last) / 1000;
      last = ms;
      let ticks = Math.floor(owed / tick + 1e-6);
      owed = Math.max(0, owed - ticks * tick);
      if (ticks > most) ticks = most;
      return ticks;
    },
    get alpha() { return Math.min(1, owed / tick); },
  };
}

function hiddenTimer(every, run) {
  const address = URL.createObjectURL(new Blob([`setInterval(() => postMessage(0), ${every});`], { type: 'text/javascript' })), worker = new Worker(address);
  URL.revokeObjectURL(address);
  worker.onmessage = run;
  return () => worker.terminate();
}

export async function start(game, { canvas, site = {}, parts = PARTS }) {
  if (parts === PARTS && navigator.gpu === undefined) throw Object.assign(new Error('this browser has no WebGPU'), { name: 'NoGraphics' });
  const ports = {}, kit = { game, site, canvas, ports, page: null, world: null, draw: null, physics: null, rooms: null, drawn: false, frames: 0, ticks: 0, longest: 0 };
  const page = (kit.page = parts.createPage(kit)), world = (kit.world = parts.createWorld(game, ports)), draw = (kit.draw = parts.createDraw(kit)), physics = (kit.physics = parts.createPhysics(kit)), rooms = (kit.rooms = parts.createRooms(kit));
  ports.page = page.ports;
  ports.draw ??= draw;
  ports.physics ??= physics;
  ports.rooms ??= rooms;
  page.begin();
  page.say('Building the world');
  await world.load();
  await Promise.all([physics.ready?.(), (async () => { page.say('Opening the room'); await rooms.ready?.(); })()]);
  page.say('Building the world');
  await draw.ready?.();
  world.begin();
  rooms.frame?.(performance.now());
  page.laid();

  const clock = makeClock(world.tickSeconds ?? 1 / 30);
  const opened = performance.now();
  let last = opened, stopTimer = null, asked = 0, ended = false, fails = 0;
  function ticks(ms) {
    for (let due = clock.due(ms); due > 0; due -= 1) { page.beforeStep(rooms.clientId); world.step(); kit.ticks += 1; }
  }
  function settle(ms) {
    const { done = 1, of = 1 } = draw.progress ?? {};
    if (kit.frames > 1 && ((done >= of && page.waits !== true) || ms - opened > LONGEST_WAIT)) { kit.drawn = true; page.shown(); } else if (of > 1 && ms - opened > SLOW_PICTURE) page.say(`Preparing the picture: ${done} of ${of}`);
  }
  function frame(ms) {
    if (ended) return;
    asked = requestAnimationFrame(frame);
    try { turn(ms); fails = 0; } catch (error) {
      page.fault?.({ message: String(error?.message ?? error), error });
      if ((fails += 1) === MOST_FAILS) { kit.stop(); page.broken?.(); }
    }
  }
  function turn(ms) {
    const dt = Math.min(0.1, Math.max(0, (ms - last) / 1000));
    if (kit.drawn) kit.longest = Math.max(kit.longest, Math.round(ms - last));
    last = ms;
    page.frame(ms);
    rooms.frame?.(ms);
    ticks(ms);
    world.frame(dt, clock.alpha);
    draw.frame(dt, clock.alpha);
    page.paint(ms);
    rooms.sent?.(ms);
    kit.frames += 1;
    if (!kit.drawn) settle(ms);
  }
  function unseen() {
    const ms = performance.now();
    rooms.frame?.(ms);
    ticks(ms);
    rooms.sent?.(ms);
  }
  function seen() {
    const isHidden = document.visibilityState === 'hidden';
    rooms.hidden?.(isHidden);
    if (isHidden && stopTimer === null) { cancelAnimationFrame(asked); stopTimer = hiddenTimer(Math.round((world.tickSeconds ?? 1 / 30) * 1000), unseen); }
    if (!isHidden && stopTimer !== null) { stopTimer(); stopTimer = null; asked = requestAnimationFrame(frame); }
  }
  document.addEventListener('visibilitychange', seen);
  addEventListener('pagehide', (event) => { rooms.leave?.(); if (!event.persisted) kit.stop(); });
  addEventListener('pageshow', (event) => { if (event.persisted) location.reload(); });
  kit.stop = () => { if (ended) return; ended = true; cancelAnimationFrame(asked); stopTimer?.(); page.stop(); draw.end?.(); physics.end?.(); };
  asked = requestAnimationFrame(frame);
  if (document.visibilityState === 'hidden') seen();
  return kit;
}
