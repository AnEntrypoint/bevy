import { shout } from './bindings.mjs';

const FIRST = ['jump', 'fire', 'attack', 'shoot', 'interact', 'use', 'dash', 'dodge', 'sprint', 'reload', 'crouch'];
const SLOTS = [[78, 78], [150, 52], [138, 122], [66, 154]];
const BIG = 56, SMALL = 48, ROW = 58, PLATE = 112;
const rank = (name) => { const at = FIRST.indexOf(name.slice(name.indexOf(':') + 1)); return at < 0 ? FIRST.length : at; };

export function draftOf(bound) {
  const diagnostics = [], has = (name) => bound.axis.has(name), sticks = [];
  if (has('moveX') || has('moveZ') || has('moveY')) sticks.push({ x: has('moveX') ? 'moveX' : undefined, y: has('moveZ') ? 'moveZ' : has('moveY') ? 'moveY' : undefined });
  else if (bound.axes.length > 0) diagnostics.push('no stick: no axis is named moveX, moveZ or moveY, only ' + bound.axes.map((axis) => axis.name).join(', '));
  const gestures = {}, chips = [];
  bound.actions.forEach((action, order) => {
    const { touch } = action;
    if (touch?.gesture) gestures[touch.gesture] = action.name;
    const isBound = action.codes.length > 0 || action.button >= 0 || action.notch !== 0;
    if (touch?.button === false || (touch?.gesture && touch.button !== true) || (!isBound && touch?.button !== true && touch?.slot === undefined && touch?.label === undefined)) return;
    chips.push({ action: action.name, label: touch?.label ?? shout(action.name), slot: touch?.slot, order });
  });
  chips.sort((a, b) => (a.slot ?? 9) - (b.slot ?? 9) || rank(a.action) - rank(b.action) || a.order - b.order);
  for (const chip of chips.splice(4)) diagnostics.push(chip.action + ' has no button on a phone: a draft holds four. Name it in inputs.touch.surfaces');
  const surface = { sticks, buttons: chips.map(({ action, label, slot }, at) => ({ action, label, slot, size: at === 0 ? 'primary' : 'secondary' })), pads: [], gestures, orientation: 'any' };
  return { surface, diagnostics };
}

export function checked(surface, bound) {
  const diagnostics = [], fits = (axis, where) => { if (axis === undefined || bound.axis.has(axis)) return true; diagnostics.push(`${where}: inputs.axes has no ${axis}`); return false; };
  const acts = (action, where) => { if (bound.action.has(action)) return true; diagnostics.push(`${where}: inputs.actions has no ${action}`); return false; };
  const zones = new Set();
  const alone = (zone, where) => { if (zones.has(zone)) { diagnostics.push(`${where}: the ${zone} side has a stick or a pad already`); return false; } zones.add(zone); return true; };
  const sticks = (surface.sticks ?? []).filter((stick, at) => fits(stick.x, 'sticks ' + at) && fits(stick.y, 'sticks ' + at) && alone(stick.zone ?? 'left', 'sticks ' + at));
  const pads = (surface.pads ?? []).filter((pad, at) => fits(pad.x, 'pads ' + at) && fits(pad.y, 'pads ' + at) && alone(pad.zone ?? 'right', 'pads ' + at));
  const buttons = (surface.buttons ?? []).filter((button, at) => {
    const where = 'buttons ' + at;
    if ((button.action === undefined) === (button.axis === undefined)) { diagnostics.push(where + ': a button has an action or an axis'); return false; }
    return (button.action === undefined || acts(button.action, where)) && fits(button.axis, where) && fits(button.drag?.x, where) && fits(button.drag?.y, where);
  });
  const gestures = Object.fromEntries(Object.entries(surface.gestures ?? {}).filter(([gesture, action]) => acts(action, 'gestures ' + gesture)));
  return { surface: { ...surface, sticks, pads, buttons, gestures }, diagnostics };
}

export function planOf(touch, bound, name) {
  const draft = draftOf(bound), surfaces = touch?.surfaces ?? {};
  if (name === undefined || name === null) name = surfaces.default ? 'default' : 'auto';
  if (name === 'auto') return { name, ...draft };
  if (!surfaces[name] || typeof surfaces[name] !== 'object') return { name: 'auto', surface: draft.surface, diagnostics: [`inputs.touch.surfaces has no "${name}": the draft is used`, ...draft.diagnostics] };
  return { name, ...checked(surfaces[name], bound) };
}

export function placeButtons(buttons, { width, height, safe = [0, 0, 0, 0], rail = null }) {
  const placed = [], dropped = [], [top, right, bottom, left] = safe;
  for (const zone of ['right', 'left']) {
    const mine = buttons.filter((button) => (button.zone ?? 'right') === zone), slots = new Array(4).fill(null), over = [];
    for (const button of mine) if (button.slot >= 1 && button.slot <= 4 && slots[button.slot - 1] === null) slots[button.slot - 1] = button;
    for (const button of mine) if (!slots.includes(button)) { const at = slots.indexOf(null); if (at >= 0) slots[at] = button; else over.push(button); }
    const put = (button, x, y, isFirst) => {
      const size = (button.size ?? (isFirst ? 'primary' : 'secondary')) === 'primary' ? BIG : SMALL;
      const fromSide = zone === 'right' ? width - right - x : left + x, cy = height - bottom - y;
      const box = { button, zone, size, x: fromSide - size / 2, y: cy - size / 2 };
      const covered = rail !== null && box.x + size > rail.x && box.x < rail.x + rail.width && box.y + size > rail.y && box.y < rail.y + rail.height;
      if (box.y < top || box.x < left || box.x + size > width - right || covered) dropped.push(button); else placed.push(box);
    };
    slots.forEach((button, at) => { if (button !== null) put(button, SLOTS[at][0], SLOTS[at][1], at === 0); });
    over.forEach((button, at) => put(button, 48 + (at % 4) * ROW, 212 + Math.floor(at / 4) * ROW, false));
  }
  return { placed, dropped };
}

export function fromCentre(dx, dy, reach, { rest = 0.12, steps = 0 } = {}) {
  let size = Math.hypot(dx, dy) / reach;
  if (size <= rest) return { x: 0, y: 0, size: 0 };
  let angle = Math.atan2(-dy, dx);
  if (steps > 0) { angle = Math.round(angle / (FULL / steps)) * (FULL / steps); size = 1; }
  const out = Math.min(1, steps > 0 ? 1 : (size - rest) / (1 - rest));
  return { x: Math.cos(angle) * out, y: Math.sin(angle) * out, size: out };
}
const FULL = Math.PI * 2;
export const SIZES = { PLATE, THROW: 48 };

export const TIMES = { slop: 8, hold: 350, twice: 300 };
export function makeGestures(send, wants, after = setTimeout, stop = clearTimeout) {
  let first = null, timer = 0, isHolding = false, isPressing = false, travelled = false, lastTap = -1e9, waiting = 0;
  const clear = () => { stop(timer); timer = 0; };
  const quit = () => { if (isHolding) send('hold', 'free'); if (isPressing) send('press', 'free'); isHolding = isPressing = false; clear(); };
  return {
    get holds() { return isHolding || isPressing; },
    down(id, x, y, at, takes) {
      if (first !== null) { quit(); travelled = true; return; }
      first = { id, x, y, at };
      travelled = false;
      if (wants('press') && takes) { isPressing = true; send('press', 'hold'); return; }
      if (wants('hold')) timer = after(() => { timer = 0; if (!travelled && first !== null) { isHolding = true; send('hold', 'hold'); } }, TIMES.hold);
    },
    move(id, x, y) {
      if (first === null || first.id !== id || isHolding || isPressing) return;
      if (!travelled && Math.hypot(x - first.x, y - first.y) > TIMES.slop) { travelled = true; clear(); }
    },
    up(id, at) {
      if (first === null || first.id !== id) return;
      const wasHeld = isHolding, still = !travelled;
      first = null;
      quit();
      if (!still || wasHeld) return;
      if (wants('double-tap')) {
        if (at - lastTap <= TIMES.twice) { lastTap = -1e9; stop(waiting); send('double-tap', 'pulse'); return; }
        lastTap = at;
        waiting = after(() => send('tap', 'pulse'), TIMES.twice);
        return;
      }
      send('tap', 'pulse');
    },
    cancel() { first = null; quit(); },
  };
}
